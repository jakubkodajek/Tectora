/* The bill of quantities as a spreadsheet.
 *
 * A roofer does not stop at our numbers — they price them, add waste, and send
 * them on. So the export is a working sheet, not a picture of one: numbers are
 * numbers, not text, and the per-building rows sum with a real formula rather
 * than a value we computed and pasted.
 */

import ExcelJS from 'exceljs';
import type { BuildingData } from '@tectora/core';

export type ExportBuilding = {
  name: string;
  roofAreaM2: number;
  planAreaM2: number;
  ridgeM: number;
  hipCount: number;
  hipM: number;
  valleyCount: number;
  valleyM: number;
  eavesM: number;
  rakeM: number;
  apexHeightM: number;
  /** Why this building has no numbers, when it has none. */
  failedReason?: string;
};

export type ExportInput = {
  projectName: string;
  location: string | null;
  note: string;
  buildings: ExportBuilding[];
  occludedM2: number;
};

const M2 = '#,##0.00" m²"';
const M = '#,##0.00" m"';
const NUM = '#,##0';

/** Every quantity, in the order a take-off is usually read. */
const COLUMNS: { header: string; key: keyof ExportBuilding; format: string }[] = [
  { header: 'Plocha střechy', key: 'roofAreaM2', format: M2 },
  { header: 'Půdorysná plocha', key: 'planAreaM2', format: M2 },
  { header: 'Hřeben', key: 'ridgeM', format: M },
  { header: 'Nároží ks', key: 'hipCount', format: NUM },
  { header: 'Nároží', key: 'hipM', format: M },
  { header: 'Úžlabí ks', key: 'valleyCount', format: NUM },
  { header: 'Úžlabí', key: 'valleyM', format: M },
  { header: 'Okap', key: 'eavesM', format: M },
  { header: 'Krajové hrany', key: 'rakeM', format: M },
  { header: 'Výška hřebene', key: 'apexHeightM', format: M },
];

export async function buildWorkbook(input: ExportInput): Promise<ArrayBuffer> {
  const wb = new ExcelJS.Workbook();
  wb.creator = 'Tectora';
  wb.created = new Date();

  const ws = wb.addWorksheet('Výkaz', {
    views: [{ state: 'frozen', ySplit: 6 }],
  });

  ws.mergeCells('A1:C1');
  ws.getCell('A1').value = input.projectName || 'Bez názvu';
  ws.getCell('A1').font = { size: 16, bold: true };

  ws.getCell('A2').value = 'Lokalita';
  ws.getCell('B2').value = input.location ?? '—';
  ws.getCell('A3').value = 'Poznámka';
  ws.getCell('B3').value = input.note || '—';
  ws.getCell('A4').value = 'Vytvořeno';
  ws.getCell('B4').value = new Date();
  ws.getCell('B4').numFmt = 'dd.mm.yyyy hh:mm';

  const headerRow = 6;
  ws.getRow(headerRow).values = ['Budova', ...COLUMNS.map((c) => c.header)];
  ws.getRow(headerRow).font = { bold: true };
  ws.getRow(headerRow).alignment = { vertical: 'middle', wrapText: true };

  const good = input.buildings.filter((b) => !b.failedReason);
  good.forEach((b, i) => {
    const row = ws.getRow(headerRow + 1 + i);
    row.getCell(1).value = b.name;
    COLUMNS.forEach((c, j) => {
      const cell = row.getCell(2 + j);
      cell.value = b[c.key] as number;
      cell.numFmt = c.format;
    });
  });

  // The total is a formula, not a number we worked out and typed in: whoever
  // edits a row downstream gets a total that still adds up.
  const first = headerRow + 1;
  const last = headerRow + good.length;
  const totalRow = ws.getRow(last + 1);
  totalRow.getCell(1).value = 'Celkem';
  totalRow.font = { bold: true };
  /*
   * The roof-area total is the one column that is not a plain sum: what one
   * roof hides under another is in neither building's row, so the deduction
   * is subtracted from the sum. It stays a FORMULA pointing at the cell that
   * holds the figure, so editing a row — or the deduction itself — still
   * gives a total that adds up. A typed-in number would go stale the first
   * time anyone touched the sheet, which is the whole reason these are
   * formulas.
   */
  const occludedRow = last + 2;
  const hasOcclusion = input.occludedM2 > 0.005;

  COLUMNS.forEach((c, j) => {
    const letter = String.fromCharCode(66 + j);
    const cell = totalRow.getCell(2 + j);
    const sum = `SUM(${letter}${first}:${letter}${last})`;
    cell.value =
      good.length === 0
        ? 0
        : {
            formula:
              c.key === 'roofAreaM2' && hasOcclusion ? `${sum}-B${occludedRow}` : sum,
            date1904: false,
          };
    cell.numFmt = c.format;
  });
  // Ridge height does not add up — the tallest one is what matters.
  const apexCol = String.fromCharCode(66 + COLUMNS.length - 1);
  if (good.length > 0) {
    totalRow.getCell(1 + COLUMNS.length).value = {
      formula: `MAX(${apexCol}${first}:${apexCol}${last})`,
      date1904: false,
    };
  }

  if (hasOcclusion) {
    // Its own row, one below the total, because the total's formula points at
    // it — and because a roofer should be able to see where the deduction is
    // rather than take it on trust.
    const note = ws.getRow(occludedRow);
    note.getCell(1).value = 'Zastíněno vyšší střechou';
    note.getCell(2).value = input.occludedM2;
    note.getCell(2).numFmt = M2;
    ws.getRow(occludedRow + 1).getCell(1).value =
      'Plocha pod vyšší střechou je od součtu odečtená — v celkové ploše je jen jednou.';
  }

  // A building that would not compute is named rather than quietly dropped.
  const failed = input.buildings.filter((b) => b.failedReason);
  if (failed.length > 0) {
    const start = last + (input.occludedM2 > 0.005 ? 6 : 3);
    ws.getRow(start).getCell(1).value = 'Nespočítané budovy';
    ws.getRow(start).font = { bold: true };
    failed.forEach((b, i) => {
      ws.getRow(start + 1 + i).getCell(1).value = b.name;
      ws.getRow(start + 1 + i).getCell(2).value = b.failedReason ?? '';
    });
  }

  ws.getColumn(1).width = 26;
  for (let i = 0; i < COLUMNS.length; i++) ws.getColumn(2 + i).width = 15;

  return (await wb.xlsx.writeBuffer()) as ArrayBuffer;
}

/** The project as a `.tectora` file — the geometry, not just the numbers. */
export function buildProjectFile(
  projectName: string,
  buildings: BuildingData[],
): string {
  return JSON.stringify(
    {
      format: 'tectora',
      version: 1,
      exportedAt: new Date().toISOString(),
      name: projectName,
      buildings,
    },
    null,
    2,
  );
}

/**
 * Makes a cell safe to open in a spreadsheet.
 *
 * A building called `=cmd|'/c calc'!A1` is a formula the moment Excel opens
 * the file, not a name — and the roofer opening it has no reason to suspect
 * the take-off they asked for. Prefixing a quote is what OWASP recommends and
 * what every spreadsheet honours: the cell shows the text and evaluates
 * nothing. The separator and the quote are escaped in the same pass, since
 * both are ways out of a cell.
 */
const csvCell = (value: string): string => {
  const risky = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
  return `"${risky.replace(/"/g, '""')}"`;
};

/** The take-off as CSV, for whoever would rather not open a spreadsheet. */
export function buildCsv(input: ExportInput): string {
  const cz = (n: number) => n.toFixed(2).replace('.', ',');
  const head = ['Budova', ...COLUMNS.map((c) => c.header)];
  const rows = input.buildings
    .filter((b) => !b.failedReason)
    .map((b) => [
      b.name,
      ...COLUMNS.map((c) =>
        c.format === '#,##0' ? String(b[c.key]) : cz(b[c.key] as number),
      ),
    ]);

  // Semicolons and a BOM: that is what a Czech Excel opens without a dialogue.
  return (
    '﻿' +
    [head, ...rows]
      .map((r) => r.map((v) => csvCell(String(v))).join(';'))
      .join('\r\n')
  );
}
