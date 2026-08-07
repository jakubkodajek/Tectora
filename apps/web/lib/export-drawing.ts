/* The plan, as a drawing.
 *
 * A spreadsheet says how much; a drawing says where. On site the second
 * question comes straight after the first — which of those two ridges is the
 * nine-metre one — and a table cannot answer it.
 *
 * The geometry is worked out once, here, and both exports use it: the SVG
 * writes it out as paths, the PDF draws the same lines with its own
 * primitives. Two drawings that disagreed about the same roof would be worse
 * than one.
 *
 * Everything is in metres until the very last step, where it is scaled to fit
 * the page. The scale is reported, because a drawing whose scale nobody knows
 * is a picture.
 */

import type { ClassifiedSegment, RoofMeasures } from '@tectora/core';

export type DrawingBuilding = {
  name: string;
  measures: RoofMeasures;
  footprint: readonly (readonly [number, number])[];
};

export type Line = {
  kind: ClassifiedSegment['kind'] | 'outline';
  /** Page coordinates, y already flipped so north is up. */
  a: readonly [number, number];
  b: readonly [number, number];
};

export type Label = {
  text: string;
  at: readonly [number, number];
};

export type Drawing = {
  widthPt: number;
  heightPt: number;
  lines: Line[];
  labels: Label[];
  /** Page points per metre — what the scale bar and the caption report. */
  scale: number;
};

/** Colours by edge kind, matching the legend on screen. */
export const LINE_COLOUR: Record<Line['kind'], string> = {
  ridge: '#e11d48',
  hip: '#9333ea',
  valley: '#0d9488',
  rake: '#ea580c',
  outline: '#64748b',
};

export const LINE_WIDTH: Record<Line['kind'], number> = {
  ridge: 1.8,
  hip: 1.4,
  valley: 1.4,
  rake: 1.4,
  outline: 1,
};

/**
 * Lays the buildings out on a page of the given size.
 *
 * @param widthPt, @param heightPt  the drawing area, in PDF points
 * @param margin  space left around the drawing, in the same units
 */
export function layOut(
  buildings: readonly DrawingBuilding[],
  widthPt: number,
  heightPt: number,
  margin = 24,
): Drawing {
  const lines: Line[] = [];
  const labels: Label[] = [];

  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;

  for (const b of buildings) {
    for (const p of b.footprint) {
      minX = Math.min(minX, p[0]);
      maxX = Math.max(maxX, p[0]);
      minY = Math.min(minY, p[1]);
      maxY = Math.max(maxY, p[1]);
    }
  }

  if (!Number.isFinite(minX)) {
    return { widthPt, heightPt, lines, labels, scale: 1 };
  }

  const spanX = Math.max(maxX - minX, 0.001);
  const spanY = Math.max(maxY - minY, 0.001);
  const scale = Math.min(
    (widthPt - 2 * margin) / spanX,
    (heightPt - 2 * margin) / spanY,
  );

  // Centred in the drawing area, and with y flipped: on a plan, north is up.
  const offsetX = (widthPt - spanX * scale) / 2;
  const offsetY = (heightPt - spanY * scale) / 2;
  const put = (p: readonly [number, number]): readonly [number, number] => [
    offsetX + (p[0] - minX) * scale,
    heightPt - offsetY - (p[1] - minY) * scale,
  ];

  for (const b of buildings) {
    for (let i = 0; i < b.footprint.length; i++) {
      const a = b.footprint[i];
      const c = b.footprint[(i + 1) % b.footprint.length];
      lines.push({ kind: 'outline', a: put(a), b: put(c) });
    }

    for (const s of b.measures.segments) {
      lines.push({
        kind: s.kind,
        a: put([s.a[0], s.a[1]]),
        b: put([s.b[0], s.b[1]]),
      });
    }

    // The name sits above the building it names, not in a key elsewhere.
    const cx = b.footprint.reduce((sum, p) => sum + p[0], 0) / b.footprint.length;
    const top = Math.max(...b.footprint.map((p) => p[1]));
    const at = put([cx, top]);
    labels.push({ text: b.name, at: [at[0], at[1] - 6] });
  }

  return { widthPt, heightPt, lines, labels, scale };
}

const round = (v: number): string => v.toFixed(2);

const escapeXml = (s: string): string =>
  s.replace(/[&<>"']/g, (c) =>
    c === '&' ? '&amp;'
      : c === '<' ? '&lt;'
        : c === '>' ? '&gt;'
          : c === '"' ? '&quot;'
            : '&apos;',
  );

/**
 * The drawing as an SVG document.
 *
 * Vector, so it can be enlarged on a site printer without turning to mush,
 * and plain enough that any drawing program will open it.
 */
export function buildSvg(
  buildings: readonly DrawingBuilding[],
  title: string,
  widthPt = 842,
  heightPt = 595,
): string {
  const d = layOut(buildings, widthPt, heightPt - 46);

  const paths = d.lines
    .map(
      (l) =>
        `<line x1="${round(l.a[0])}" y1="${round(l.a[1] + 30)}" ` +
        `x2="${round(l.b[0])}" y2="${round(l.b[1] + 30)}" ` +
        `stroke="${LINE_COLOUR[l.kind]}" stroke-width="${LINE_WIDTH[l.kind]}" ` +
        `stroke-linecap="round"/>`,
    )
    .join('\n    ');

  const names = d.labels
    .map(
      (l) =>
        `<text x="${round(l.at[0])}" y="${round(l.at[1] + 30)}" ` +
        `text-anchor="middle" font-family="sans-serif" font-size="11" ` +
        `fill="#0f172a">${escapeXml(l.text)}</text>`,
    )
    .join('\n    ');

  // A scale bar beats a printed ratio: a photocopier changes the ratio and
  // says nothing, but it changes the bar too.
  const barMetres = niceBarLength(d.scale, widthPt);
  const barPt = barMetres * d.scale;

  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="${widthPt}" height="${heightPt}" viewBox="0 0 ${widthPt} ${heightPt}">
  <rect width="${widthPt}" height="${heightPt}" fill="#ffffff"/>
  <text x="24" y="24" font-family="sans-serif" font-size="14" font-weight="600" fill="#0f172a">${escapeXml(title)}</text>
  <g>
    ${paths}
  </g>
  <g>
    ${names}
  </g>
  <g>
    <line x1="24" y1="${heightPt - 16}" x2="${round(24 + barPt)}" y2="${heightPt - 16}" stroke="#0f172a" stroke-width="1.5"/>
    <line x1="24" y1="${heightPt - 20}" x2="24" y2="${heightPt - 12}" stroke="#0f172a" stroke-width="1.5"/>
    <line x1="${round(24 + barPt)}" y1="${heightPt - 20}" x2="${round(24 + barPt)}" y2="${heightPt - 12}" stroke="#0f172a" stroke-width="1.5"/>
    <text x="${round(28 + barPt)}" y="${heightPt - 12}" font-family="sans-serif" font-size="10" fill="#334155">${barMetres} m</text>
  </g>
</svg>
`;
}

/** A round number of metres that comes out a sensible length on the page. */
export function niceBarLength(scale: number, widthPt: number): number {
  const target = (widthPt - 48) / 5;
  const candidates = [1, 2, 5, 10, 20, 50, 100];
  let best = candidates[0];
  for (const c of candidates) {
    if (Math.abs(c * scale - target) < Math.abs(best * scale - target)) best = c;
  }
  return best;
}
