/* The take-off export.
 *
 * The spreadsheet is checked by reading it back with the same library that
 * wrote it — a file nobody opens is a file nobody knows is broken. What
 * matters most is that quantities land as numbers, that the total is a live
 * formula, and that a building which would not compute is named rather than
 * quietly dropped.
 */

import ExcelJS from 'exceljs';
import { describe, expect, it } from 'vitest';
import {
  buildCsv,
  buildProjectFile,
  buildWorkbook,
  type ExportBuilding,
  type ExportInput,
} from '@/lib/export-xlsx';

const building = (over: Partial<ExportBuilding> = {}): ExportBuilding => ({
  name: 'Dům',
  roofAreaM2: 117.194,
  planAreaM2: 96,
  ridgeM: 12,
  hipCount: 0,
  hipM: 0,
  valleyCount: 0,
  valleyM: 0,
  eavesM: 24,
  rakeM: 19.53,
  apexHeightM: 2.8,
  ...over,
});

const input = (over: Partial<ExportInput> = {}): ExportInput => ({
  projectName: 'Dům Novák',
  location: 'Brno',
  note: 'zadní strana mírnější',
  buildings: [building()],
  occludedM2: 0,
  ...over,
});

async function read(buf: ArrayBuffer) {
  const wb = new ExcelJS.Workbook();
  await wb.xlsx.load(buf);
  return wb.getWorksheet('Výkaz')!;
}

describe('the spreadsheet', () => {
  it('opens, and carries the project on it', async () => {
    const ws = await read(await buildWorkbook(input()));
    expect(ws.getCell('A1').value).toBe('Dům Novák');
    expect(ws.getCell('B2').value).toBe('Brno');
    expect(ws.getCell('B3').value).toBe('zadní strana mírnější');
  });

  it('writes quantities as numbers, not text', async () => {
    const ws = await read(await buildWorkbook(input()));
    const area = ws.getRow(7).getCell(2);
    expect(typeof area.value, 'a roofer has to be able to price it').toBe('number');
    expect(area.value).toBeCloseTo(117.194, 3);
    expect(area.numFmt).toContain('m²');
  });

  it('totals with a formula, so the sheet still adds up after an edit', async () => {
    const ws = await read(
      await buildWorkbook(input({ buildings: [building(), building({ name: 'Garáž' })] })),
    );
    const total = ws.getRow(9).getCell(2).value as { formula?: string };
    expect(total.formula, 'not a pasted number').toBe('SUM(B7:B8)');
  });

  it('names a building it could not compute instead of dropping it', async () => {
    const ws = await read(
      await buildWorkbook(
        input({
          buildings: [
            building(),
            building({ name: 'Přístavek', failedReason: 'Obrys se sám protíná.' }),
          ],
        }),
      ),
    );

    const text = JSON.stringify(
      ws.getSheetValues().map((r) => (Array.isArray(r) ? r.map(String) : String(r))),
    );
    expect(text).toContain('Přístavek');
    expect(text).toContain('protíná');
  });

  it('mentions the area hidden under a taller roof', async () => {
    const ws = await read(await buildWorkbook(input({ occludedM2: 12.5 })));
    const text = JSON.stringify(ws.getSheetValues());
    expect(text).toContain('Zastíněno');
  });

  /** The total row, found by its label — its position moves with the data. */
  const totalRowOf = (ws: ExcelJS.Worksheet): ExcelJS.Row => {
    for (let r = 1; r <= ws.rowCount; r++) {
      if (String(ws.getRow(r).getCell(1).value) === 'Celkem') return ws.getRow(r);
    }
    throw new Error('no total row');
  };

  it('takes the hidden area OFF the total, and keeps the total a formula', async () => {
    /*
     * The sheet used to total a plain SUM of the rows and then print a note
     * saying the shaded part was already deducted. It was not: a two-building
     * project came out 27 % high, and the note made it look checked.
     *
     * The total has to stay a formula — that is the point of a spreadsheet —
     * so it subtracts the cell the deduction lives in rather than being a
     * number someone typed, which would go stale the first time a row is
     * edited.
     */
    const ws = await read(await buildWorkbook(input({ occludedM2: 12.5 })));
    const roofArea = totalRowOf(ws).getCell(2).value as { formula?: string };

    expect(roofArea.formula).toBeTruthy();
    expect(roofArea.formula).toMatch(/^SUM\(B\d+:B\d+\)-B\d+$/);

    // And the cell it points at really holds the deduction.
    const cited = Number(/-B(\d+)$/.exec(roofArea.formula!)![1]);
    expect(ws.getRow(cited).getCell(2).value).toBe(12.5);
    expect(String(ws.getRow(cited).getCell(1).value)).toContain('Zastíněno');
  });

  it('leaves the other columns as plain sums — only the area is reduced', async () => {
    // Occlusion hides roof, not ridge or eave: those are still whole.
    const ws = await read(await buildWorkbook(input({ occludedM2: 12.5 })));
    const ridge = totalRowOf(ws).getCell(4).value as { formula?: string };
    expect(ridge.formula).toMatch(/^SUM\(/);
    expect(ridge.formula).not.toContain('-');
  });

  it('with nothing hidden, the total is the plain sum again', async () => {
    const ws = await read(await buildWorkbook(input({ occludedM2: 0 })));
    const roofArea = totalRowOf(ws).getCell(2).value as { formula?: string };
    expect(roofArea.formula).toMatch(/^SUM\(B\d+:B\d+\)$/);
  });

  it('copes with a project where nothing computed', async () => {
    const ws = await read(
      await buildWorkbook(
        input({ buildings: [building({ failedReason: 'Nedokončený půdorys' })] }),
      ),
    );
    // No rows to sum, so the total is a plain zero rather than a broken formula.
    expect(ws.getRow(7).getCell(2).value).toBe(0);
  });
});

describe('the CSV', () => {
  it('opens in a Czech Excel without a dialogue', () => {
    const csv = buildCsv(input());
    expect(csv.startsWith('﻿'), 'byte order mark').toBe(true);
    expect(csv.split('\r\n')[0]).toContain(';');
    // Decimal comma, because that is what the spreadsheet expects here.
    expect(csv).toContain('117,19');
  });

  it('leaves out the buildings that did not compute', () => {
    const csv = buildCsv(
      input({ buildings: [building(), building({ name: 'Zlomený', failedReason: 'x' })] }),
    );
    expect(csv).not.toContain('Zlomený');
  });

  it('escapes a quote in a name rather than breaking the row', () => {
    const csv = buildCsv(input({ buildings: [building({ name: 'Dům "U lípy"' })] }));
    expect(csv).toContain('""U lípy""');
    expect(csv.split('\r\n')).toHaveLength(2);
  });
});

describe('the project file', () => {
  it('carries the geometry, not just the numbers', () => {
    const json = JSON.parse(
      buildProjectFile('Dům Novák', [
        {
          points: [
            [0, 0],
            [12, 0],
            [12, 8],
            [0, 8],
          ],
          edgeTypes: ['eave', 'gable', 'eave', 'gable'],
          pitchDeg: 35,
          wallHeightM: 2.5,
          eaveHeightM: 0,
        },
      ]),
    );

    expect(json.format).toBe('tectora');
    expect(json.name).toBe('Dům Novák');
    expect(json.buildings[0].points).toHaveLength(4);
    expect(json.buildings[0].pitchDeg).toBe(35);
  });
});
