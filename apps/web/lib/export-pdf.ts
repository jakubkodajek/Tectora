/* The take-off, as something to hand over.
 *
 * The spreadsheet is for working with; this is for giving to the customer.
 * One A4 landscape page: who it is for, what it comes to, and a drawing of
 * the plan so the numbers can be argued with rather than merely believed.
 *
 * The numbers themselves are not computed here. They arrive already worked
 * out by the same code the spreadsheet uses, because a PDF that disagreed
 * with the XLSX about the same roof would destroy trust in both.
 */

import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import fontkit from '@pdf-lib/fontkit';
import { PDFDocument, rgb, type PDFFont, type PDFPage } from 'pdf-lib';
import {
  buildSvg,
  layOut,
  LINE_COLOUR,
  LINE_WIDTH,
  niceBarLength,
  type DrawingBuilding,
} from './export-drawing';
import type { ExportInput } from './export-xlsx';

export { buildSvg };

const A4_LANDSCAPE: [number, number] = [842, 595];

const INK = rgb(0.06, 0.09, 0.16);
const MUTED = rgb(0.35, 0.4, 0.47);
const RULE = rgb(0.85, 0.87, 0.9);

/** #rrggbb to what pdf-lib wants, so both exports name colours once. */
function hex(value: string) {
  const n = Number.parseInt(value.slice(1), 16);
  return rgb(((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255);
}

/**
 * The font.
 *
 * The fourteen fonts every PDF reader already has cannot write Czech — their
 * encoding has no "ě", "ř" or "ů" — so a roofer called "Dvořák" would come
 * out as "Dvoák". Noto Sans is carried in the repository for that one reason.
 *
 * Embedded whole, not subset. The subset pdf-lib produces renders as blanks
 * in some readers, and a file that opens fine here and is empty on the
 * customer's machine is worse than a file that is a quarter of a megabyte.
 */
async function loadFont(doc: PDFDocument): Promise<PDFFont> {
  doc.registerFontkit(fontkit);
  const bytes = await readFile(
    join(process.cwd(), 'assets', 'fonts', 'NotoSans-Regular.ttf'),
  );
  return doc.embedFont(bytes, { subset: false });
}

const num = (v: number, decimals = 2): string =>
  v.toFixed(decimals).replace('.', ',');

type Column = {
  header: string;
  width: number;
  value: (b: ExportInput['buildings'][number]) => string;
  /** Numbers are set right so the decimal points line up down the column. */
  right?: boolean;
};

const COLUMNS: Column[] = [
  { header: 'Budova', width: 96, value: (b) => b.name },
  { header: 'Plocha (m²)', width: 62, value: (b) => num(b.roofAreaM2), right: true },
  { header: 'Půdorys (m²)', width: 62, value: (b) => num(b.planAreaM2), right: true },
  { header: 'Hřeben (m)', width: 56, value: (b) => num(b.ridgeM), right: true },
  { header: 'Nároží (m)', width: 56, value: (b) => num(b.hipM), right: true },
  { header: 'Úžlabí (m)', width: 56, value: (b) => num(b.valleyM), right: true },
  { header: 'Okap (m)', width: 52, value: (b) => num(b.eavesM), right: true },
  { header: 'Krajové (m)', width: 58, value: (b) => num(b.rakeM), right: true },
  { header: 'Hřeben (v m)', width: 62, value: (b) => num(b.apexHeightM), right: true },
];

const TABLE_WIDTH = COLUMNS.reduce((s, c) => s + c.width, 0);

function drawText(
  page: PDFPage,
  text: string,
  x: number,
  y: number,
  font: PDFFont,
  size: number,
  colour = INK,
): void {
  page.drawText(text, { x, y, size, font, color: colour });
}

/** Builds the one-page sheet. Returns the PDF bytes. */
export async function buildPdf(
  input: ExportInput,
  drawing: readonly DrawingBuilding[],
): Promise<Uint8Array> {
  const doc = await PDFDocument.create();
  const font = await loadFont(doc);
  const page = doc.addPage(A4_LANDSCAPE);
  const [width, height] = A4_LANDSCAPE;

  /* --- heading ---------------------------------------------------------- */

  drawText(page, input.projectName || 'Zakázka', 40, height - 52, font, 18);

  const subtitle = [input.location, input.note].filter(Boolean).join(' · ');
  if (subtitle) drawText(page, subtitle, 40, height - 70, font, 10, MUTED);

  /* --- the quantities --------------------------------------------------- */

  let y = height - 104;
  let x = 40;
  for (const c of COLUMNS) {
    const at = c.right ? x + c.width - 4 - font.widthOfTextAtSize(c.header, 8) : x;
    drawText(page, c.header, at, y, font, 8, MUTED);
    x += c.width;
  }

  y -= 6;
  page.drawLine({
    start: { x: 40, y },
    end: { x: 40 + TABLE_WIDTH, y },
    thickness: 0.8,
    color: RULE,
  });

  const totals = {
    roofAreaM2: 0,
    planAreaM2: 0,
    ridgeM: 0,
    hipM: 0,
    valleyM: 0,
    eavesM: 0,
    rakeM: 0,
  };

  for (const b of input.buildings) {
    y -= 16;
    x = 40;
    for (const c of COLUMNS) {
      // A building that did not compute says so instead of showing zeros.
      const text = b.failedReason && c !== COLUMNS[0] ? '—' : c.value(b);
      const at = c.right ? x + c.width - 4 - font.widthOfTextAtSize(text, 9) : x;
      drawText(page, text, at, y, font, 9, b.failedReason ? MUTED : INK);
      x += c.width;
    }
    if (b.failedReason) {
      y -= 11;
      drawText(page, b.failedReason, 40, y, font, 7.5, MUTED);
      continue;
    }
    totals.roofAreaM2 += b.roofAreaM2;
    totals.planAreaM2 += b.planAreaM2;
    totals.ridgeM += b.ridgeM;
    totals.hipM += b.hipM;
    totals.valleyM += b.valleyM;
    totals.eavesM += b.eavesM;
    totals.rakeM += b.rakeM;
  }

  y -= 8;
  page.drawLine({
    start: { x: 40, y },
    end: { x: 40 + TABLE_WIDTH, y },
    thickness: 0.8,
    color: RULE,
  });

  y -= 16;
  x = 40;
  // The ridge height is a height, not a quantity: the tallest one, not the sum.
  const highest = input.buildings.reduce(
    (max, b) => (b.failedReason ? max : Math.max(max, b.apexHeightM)),
    0,
  );
  /*
   * The rows carry each building's own full area; what one roof hides under
   * another belongs to neither of them, so it comes off here. It used to be
   * printed as a footnote saying it had been deducted while the total was a
   * plain sum — the line was true about the intent and false about the number.
   */
  const netRoofAreaM2 = totals.roofAreaM2 - input.occludedM2;
  const summary: string[] = [
    'Celkem',
    num(netRoofAreaM2),
    num(totals.planAreaM2),
    num(totals.ridgeM),
    num(totals.hipM),
    num(totals.valleyM),
    num(totals.eavesM),
    num(totals.rakeM),
    num(highest),
  ];
  COLUMNS.forEach((c, i) => {
    const text = summary[i];
    const at = c.right ? x + c.width - 4 - font.widthOfTextAtSize(text, 9.5) : x;
    drawText(page, text, at, y, font, 9.5);
    x += c.width;
  });

  if (input.occludedM2 > 0) {
    y -= 16;
    drawText(
      page,
      `Z toho zastíněno vyšší střechou: ${num(input.occludedM2)} m² (v celkové ploše již odečteno)`,
      40,
      y,
      font,
      8,
      MUTED,
    );
  }

  /* --- the plan --------------------------------------------------------- */

  // Below the table and across the whole page: squeezed into a column beside
  // the quantities the plan is too small to read a roof off.
  const areaX = 40;
  const areaW = width - 80;
  const top = y - 24;
  const areaH = top - 56;
  const plan = layOut(drawing, areaW, areaH, 10);
  const put = (p: readonly [number, number]) => ({
    x: areaX + p[0],
    y: top - p[1],
  });

  for (const line of plan.lines) {
    page.drawLine({
      start: put(line.a),
      end: put(line.b),
      thickness: LINE_WIDTH[line.kind],
      color: hex(LINE_COLOUR[line.kind]),
    });
  }

  for (const label of plan.labels) {
    const at = put(label.at);
    const w = font.widthOfTextAtSize(label.text, 8);
    drawText(page, label.text, at.x - w / 2, at.y, font, 8, MUTED);
  }

  if (plan.lines.length > 0) {
    // A scale bar rather than a ratio: a photocopier changes the ratio
    // silently, and changes the bar honestly.
    const barMetres = niceBarLength(plan.scale, areaW);
    const barPt = barMetres * plan.scale;
    const barY = 46;
    page.drawLine({
      start: { x: width - 40 - barPt - 40, y: barY },
      end: { x: width - 40 - 40, y: barY },
      thickness: 1.2,
      color: INK,
    });
    drawText(page, `${barMetres} m`, width - 74, barY - 3, font, 8, MUTED);
  }

  /* --- footer ----------------------------------------------------------- */

  drawText(page, 'Tectora', 40, 34, font, 8, MUTED);
  drawText(
    page,
    'Výkaz je podklad pro nabídku, ne prováděcí dokumentace.',
    40,
    22,
    font,
    7.5,
    MUTED,
  );

  return doc.save();
}
