/* Occlusion by a taller roof. The reference values can be worked out on
   paper, so this test needs no implementation as a model. */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculateDesign, type Building } from '../src/design.ts';
import { intersectionArea, triangulate, visibleArea } from '../src/polygon-clip.ts';
import type { Point } from '../src/geom2d.ts';

const near = (got: number, want: number, tol = 1e-6, what = '') =>
  assert.ok(
    Math.abs(got - want) <= tol,
    `${what} expected ${want}, got ${got} (difference ${Math.abs(got - want)})`,
  );

const SQ = (x: number, y: number, w: number, h: number): Point[] => [
  [x, y], [x + w, y], [x + w, y + h], [x, y + h],
];

describe('polygon clipping', () => {
  it('the triangles cover the whole shape', () => {
    const L: Point[] = [[0, 0], [14, 0], [14, 6], [7, 6], [7, 11], [0, 11]];
    const sum = triangulate(L).reduce(
      (s, t) => s + Math.abs((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) -
                             (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])) / 2, 0);
    near(sum, 119, 1e-9, 'L-shape area');
  });

  it('intersection of two squares', () => {
    near(intersectionArea(SQ(0, 0, 10, 10), SQ(5, 5, 10, 10)), 25, 1e-9);
  });

  it('intersection with a non-convex shape', () => {
    const L: Point[] = [[0, 0], [10, 0], [10, 4], [4, 4], [4, 10], [0, 10]];
    // The square 0..4 × 0..4 lies entirely inside the L.
    near(intersectionArea(SQ(0, 0, 4, 4), L), 16, 1e-9);
  });

  it('visible area with a single occluder', () => {
    near(visibleArea(SQ(0, 0, 10, 10), [SQ(0, 0, 4, 10)]), 60, 1e-9);
  });

  it('two overlapping occluders are not counted twice', () => {
    // Strips 0..6 and 4..10 overlap in 4..6. Together they cover the whole square.
    near(visibleArea(SQ(0, 0, 10, 10), [SQ(0, 0, 6, 10), SQ(4, 0, 6, 10)]), 0, 1e-9);
  });

  it('an occluder in the middle cuts a hole', () => {
    near(visibleArea(SQ(0, 0, 10, 10), [SQ(3, 3, 4, 4)]), 100 - 16, 1e-9);
  });
});

describe('a project with several buildings', () => {
  it('without overlap the areas simply add up', () => {
    const b: Building[] = [
      { name: 'A', footprint: SQ(0, 0, 12, 8), pitchDeg: 35, eaveHeightM: 3 },
      { name: 'B', footprint: SQ(20, 0, 12, 8), pitchDeg: 35, eaveHeightM: 3 },
    ];
    const d = calculateDesign(b);
    near(d.occludedAreaM2, 0, 1e-9, 'occlusion');
    near(d.totalAreaM2, d.grossAreaM2, 1e-9, 'sum');
  });

  it('a taller roof over a lower one — only the taller counts', () => {
    // A lower hall 20 × 10 with a 6 × 6 tower inside it at a higher eave.
    const hall = SQ(0, 0, 20, 10);
    const tower = SQ(7, 2, 6, 6);
    const d = calculateDesign([
      { name: 'hala', footprint: hall, pitchDeg: 30, eaveHeightM: 3 },
      { name: 'tower', footprint: tower, pitchDeg: 30, eaveHeightM: 7 },
    ]);

    const cos30 = Math.cos((30 * Math.PI) / 180);
    const hallRes = d.buildings.find((x) => x.name === 'hala')!;
    const towerRes = d.buildings.find((x) => x.name === 'tower')!;

    // The tower is occluded by nothing — it is the highest.
    near(towerRes.occludedAreaM2, 0, 1e-6, 'tower occlusion');
    near(towerRes.netAreaM2, 36 / cos30, 1e-6, 'tower area');

    // The hall loses exactly the tower's footprint, converted by the pitch.
    near(hallRes.occludedAreaM2, 36 / cos30, 1e-6, 'hall occlusion');
    near(hallRes.netAreaM2, (200 - 36) / cos30, 1e-6, 'net hall area');

    // Project total = the whole hall, because the tower only replaced its part.
    near(d.totalAreaM2, 200 / cos30, 1e-6, 'project area');
  });

  it('partial overlap at the edge', () => {
    // The annex overlaps the hall only halfway.
    const hall = SQ(0, 0, 10, 10);
    const annex = SQ(8, 0, 6, 10); // overlap 8..10 → 20 m²
    const d = calculateDesign([
      { name: 'hala', footprint: hall, pitchDeg: 45, eaveHeightM: 3 },
      { name: 'annex', footprint: annex, pitchDeg: 45, eaveHeightM: 5 },
    ]);
    const cos45 = Math.cos(Math.PI / 4);
    const hallRes = d.buildings.find((x) => x.name === 'hala')!;
    near(hallRes.occludedAreaM2, 20 / cos45, 1e-6, 'occluded part of the hall');
    near(hallRes.netAreaM2, 80 / cos45, 1e-6, 'net hall area');
  });

  it('equal eave heights do not occlude', () => {
    const d = calculateDesign([
      { name: 'A', footprint: SQ(0, 0, 10, 10), pitchDeg: 35, eaveHeightM: 3 },
      { name: 'B', footprint: SQ(5, 0, 10, 10), pitchDeg: 35, eaveHeightM: 3 },
    ]);
    near(d.occludedAreaM2, 0, 1e-9, 'occlusion');
  });

  it('three levels stacked', () => {
    // Each storey smaller and higher — only the highest counts in an overlap.
    const d = calculateDesign([
      { name: 'ground', footprint: SQ(0, 0, 12, 12), pitchDeg: 30, eaveHeightM: 3 },
      { name: 'storey', footprint: SQ(2, 2, 8, 8), pitchDeg: 30, eaveHeightM: 6 },
      { name: 'turret', footprint: SQ(4, 4, 4, 4), pitchDeg: 30, eaveHeightM: 9 },
    ]);
    const cos30 = Math.cos((30 * Math.PI) / 180);
    const g = (n: string) => d.buildings.find((x) => x.name === n)!;

    near(g('turret').netAreaM2, 16 / cos30, 1e-6, 'turret');
    near(g('storey').netAreaM2, (64 - 16) / cos30, 1e-6, 'storey without the turret');
    near(g('ground').netAreaM2, (144 - 64) / cos30, 1e-6, 'ground without the storey');
    // The sum must equal the ground footprint exactly — nothing missing, nothing extra.
    near(d.totalAreaM2, 144 / cos30, 1e-6, 'celkem');
  });

  it('ridge height grows with eave height', () => {
    const d = calculateDesign([
      { name: 'low', footprint: SQ(0, 0, 12, 8), pitchDeg: 45, eaveHeightM: 3 },
      { name: 'high', footprint: SQ(30, 0, 12, 8), pitchDeg: 45, eaveHeightM: 6 },
    ]);
    const g = (n: string) => d.buildings.find((x) => x.name === n)!;
    // A 12 × 8 gable roof @ 45° has its ridge 4 m above the eave.
    near(g('low').ridgeHeightM, 3 + 4, 1e-6, 'ridge of the low one');
    near(g('high').ridgeHeightM, 6 + 4, 1e-6, 'ridge of the high one');
  });
});
