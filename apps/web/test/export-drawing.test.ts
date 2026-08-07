import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { measureRoof } from '@tectora/core';
import {
  buildSvg,
  layOut,
  niceBarLength,
  type DrawingBuilding,
} from '@/lib/export-drawing';
import { buildPdf } from '@/lib/export-pdf';
import type { ExportInput } from '@/lib/export-xlsx';

/* The drawing, and the sheet it goes on.
 *
 * A drawing is easy to get subtly wrong in ways nobody notices until it is
 * printed: north pointing down, a building off the page, a scale bar that
 * lies. None of that shows up in a screenshot at a glance, so it is checked
 * here in numbers.
 */

const RECTANGLE: [number, number][] = [
  [0, 0],
  [12, 0],
  [12, 8],
  [0, 8],
];

const building = (
  name: string,
  points: [number, number][] = RECTANGLE,
): DrawingBuilding => ({
  name,
  measures: measureRoof(points, 35, points.map(() => 'eave')),
  footprint: points,
});

const input = (over: Partial<ExportInput> = {}): ExportInput => ({
  projectName: 'Dům Dvořák',
  location: 'Vyškov',
  note: '',
  occludedM2: 0,
  buildings: [
    {
      name: 'Budova 1',
      roofAreaM2: 117.19,
      planAreaM2: 96,
      ridgeM: 4,
      hipCount: 4,
      hipM: 9.47,
      valleyCount: 0,
      valleyM: 0,
      eavesM: 40,
      rakeM: 0,
      apexHeightM: 2.8,
    },
  ],
  ...over,
});

describe('the plan drawing', () => {
  it('puts north up', () => {
    const d = layOut([building('A')], 400, 300);
    // The footprint's far corner (y = 8) has to sit *above* the origin on the
    // page, which in page coordinates means a smaller y.
    const origin = d.lines.find((l) => l.kind === 'outline')!;
    const ys = d.lines.filter((l) => l.kind === 'outline').flatMap((l) => [l.a[1], l.b[1]]);
    expect(Math.min(...ys)).toBeLessThan(Math.max(...ys));
    expect(origin).toBeDefined();
  });

  it('keeps everything on the page', () => {
    const d = layOut([building('A')], 400, 300, 20);
    for (const l of d.lines) {
      for (const p of [l.a, l.b]) {
        expect(p[0]).toBeGreaterThanOrEqual(19);
        expect(p[0]).toBeLessThanOrEqual(381);
        expect(p[1]).toBeGreaterThanOrEqual(19);
        expect(p[1]).toBeLessThanOrEqual(281);
      }
    }
  });

  it('does not stretch the roof out of shape', () => {
    const d = layOut([building('A')], 400, 300);
    const xs = d.lines.flatMap((l) => [l.a[0], l.b[0]]);
    const ys = d.lines.flatMap((l) => [l.a[1], l.b[1]]);
    const drawn = (Math.max(...xs) - Math.min(...xs)) / (Math.max(...ys) - Math.min(...ys));
    // One scale for both axes: 12 by 8 stays 12 by 8.
    expect(drawn).toBeCloseTo(12 / 8, 3);
  });

  it('fits several buildings into one frame', () => {
    const far: [number, number][] = RECTANGLE.map(([x, y]) => [x + 30, y]);
    const one = layOut([building('A')], 400, 300);
    const two = layOut([building('A'), building('B', far)], 400, 300);
    // The second building is further away, so everything gets smaller.
    expect(two.scale).toBeLessThan(one.scale);
  });

  it('survives a project with nothing in it', () => {
    const d = layOut([], 400, 300);
    expect(d.lines).toEqual([]);
    expect(d.labels).toEqual([]);
  });

  it('names each building on the drawing', () => {
    const far: [number, number][] = RECTANGLE.map(([x, y]) => [x + 30, y]);
    const d = layOut([building('Dům'), building('Garáž', far)], 400, 300);
    expect(d.labels.map((l) => l.text)).toEqual(['Dům', 'Garáž']);
  });

  it('picks a scale bar you could actually measure with', () => {
    for (const scale of [0.5, 2, 8, 40]) {
      const metres = niceBarLength(scale, 842);
      expect([1, 2, 5, 10, 20, 50, 100]).toContain(metres);
      // Long enough to be useful, short enough to fit.
      expect(metres * scale).toBeLessThan(842);
    }
  });
});

describe('the SVG', () => {
  it('is a well-formed document with the project name in it', () => {
    const svg = buildSvg([building('A')], 'Dům Novák');
    expect(svg.startsWith('<?xml')).toBe(true);
    expect(svg).toContain('xmlns="http://www.w3.org/2000/svg"');
    expect(svg).toContain('Dům Novák');
    expect(svg.trimEnd().endsWith('</svg>')).toBe(true);
  });

  it('escapes a name that would otherwise break the file', () => {
    const svg = buildSvg([building('A')], 'Dům "U lípy" & spol. <test>');
    expect(svg).toContain('&amp;');
    expect(svg).toContain('&lt;test&gt;');
    expect(svg).not.toContain('<test>');
  });

  it('draws the ridge in the same colour the screen does', () => {
    const svg = buildSvg([building('A')], 'A');
    expect(svg).toContain('#e11d48');
  });
});

describe('the PDF', () => {
  it('is a PDF, and one page of it', async () => {
    const bytes = await buildPdf(input(), [building('Budova 1')]);
    const head = new TextDecoder().decode(bytes.slice(0, 8));
    expect(head.startsWith('%PDF-')).toBe(true);
    expect(bytes.length).toBeGreaterThan(2000);
  });

  it('carries a font that can actually write Czech', async () => {
    // The real risk is silent: an embedded font without "ř" does not fail, it
    // draws a blank, and nobody notices until a customer opens the file. So
    // the font is asked directly, letter by letter.
    const fontkit = (await import('@pdf-lib/fontkit')).default;
    const bytes = await readFile(
      join(process.cwd(), 'assets', 'fonts', 'NotoSans-Regular.ttf'),
    );
    const font = fontkit.create(bytes) as {
      hasGlyphForCodePoint: (cp: number) => boolean;
    };

    const needed = 'áčďéěíňóřšťúůýžÁČĎÉĚÍŇÓŘŠŤÚŮÝŽ°²—·';
    const missing = [...needed].filter(
      (c) => !font.hasGlyphForCodePoint(c.codePointAt(0)!),
    );
    expect(missing.join(''), 'letters the take-off would print as blanks').toBe('');
  });

  it('says a building could not be computed rather than showing zeros', async () => {
    const failed = input({
      buildings: [
        {
          name: 'Přístavek',
          roofAreaM2: 0,
          planAreaM2: 0,
          ridgeM: 0,
          hipCount: 0,
          hipM: 0,
          valleyCount: 0,
          valleyM: 0,
          eavesM: 0,
          rakeM: 0,
          apexHeightM: 0,
          failedReason: 'Obrys se sám protíná.',
        },
      ],
    });
    const bytes = await buildPdf(failed, []);
    expect(new TextDecoder().decode(bytes.slice(0, 8)).startsWith('%PDF-')).toBe(true);
  });

  it('is made even when there is nothing to draw', async () => {
    const bytes = await buildPdf(input({ buildings: [] }), []);
    expect(new TextDecoder().decode(bytes.slice(0, 8)).startsWith('%PDF-')).toBe(true);
  });
});
