/* Skeleton-derived quantities are compared against the EXACT template formulas.
 *
 * These are two independently derived routes — a closed-form formula and a
 * wavefront simulation — so agreement means something. Required tolerance: 0.1 %.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate } from '../src/index.ts';
import { measureRoof } from '../src/roof-measures.ts';
import type { Point } from '../src/geom2d.ts';

/** Relative deviation, with zeros handled. */
function relDiff(got: number, want: number): number {
  if (Math.abs(want) < 1e-9) return Math.abs(got) < 1e-6 ? 0 : Infinity;
  return Math.abs(got - want) / Math.abs(want);
}

const TOL = 0.001; // 0,1 %

function near(got: number, want: number, what: string): void {
  const d = relDiff(got, want);
  assert.ok(
    d <= TOL,
    `${what}: vzorec ${want.toFixed(6)}, osnova ${got.toFixed(6)} ` +
      `(deviation ${(100 * d).toFixed(4)} %)`,
  );
}

const RECT = (L: number, W: number): Point[] => [
  [0, 0], [L, 0], [L, W], [0, W],
];

describe('hip roof — skeleton against the exact formula', () => {
  for (const [L, W, pitch] of [
    [12, 8, 35], [20, 9, 25], [15, 15, 45], [30, 11, 17], [9.4, 6.3, 52],
  ] as const) {
    it(`${L} × ${W} m @ ${pitch}°`, () => {
      const exact = calculate({ type: 'hip', lengthM: L, widthM: W, pitchDeg: pitch });
      const m = measureRoof(RECT(L, W), pitch);

      near(m.totalAreaM2, exact.totalAreaM2, 'area');
      near(m.ridgeLengthM, exact.ridgeLengthM, 'ridge');
      near(m.hipLengthM, exact.hipLengthM, 'hip');
      near(m.eavesPerimeterM, exact.eavesPerimeterM, 'eave');
      near(m.apexHeightM, exact.apexHeightM, 'ridge height');
      assert.equal(m.hipCount, exact.hipCount, 'hip count');
      assert.equal(m.valleyCount, 0, 'a hip roof has no valleys');
    });
  }
});

describe('pyramid roof — skeleton against the exact formula', () => {
  for (const [S, pitch] of [[8, 35], [12, 30], [6.5, 48]] as const) {
    it(`${S} × ${S} m @ ${pitch}°`, () => {
      const exact = calculate({ type: 'pyramid', lengthM: S, widthM: S, pitchDeg: pitch });
      const m = measureRoof(RECT(S, S), pitch);

      near(m.totalAreaM2, exact.totalAreaM2, 'area');
      near(m.hipLengthM, exact.hipLengthM, 'hip');
      near(m.eavesPerimeterM, exact.eavesPerimeterM, 'eave');
      near(m.apexHeightM, exact.apexHeightM, 'ridge height');
      assert.equal(m.hipCount, 4, 'four hips');
      assert.ok(m.ridgeLengthM < 1e-6, 'a pyramid roof has no ridge');
    });
  }
});

describe('valleys on non-convex shapes', () => {
  const L: Point[] = [[0, 0], [14, 0], [14, 6], [7, 6], [7, 11], [0, 11]];
  const T: Point[] = [[0, 0], [15, 0], [15, 5], [10, 5], [10, 12], [5, 12], [5, 5], [0, 5]];
  const U: Point[] = [[0, 0], [16, 0], [16, 10], [12, 10], [12, 4], [4, 4], [4, 10], [0, 10]];

  it('an L shape has one valley and five hips', () => {
    const m = measureRoof(L, 35);
    assert.equal(m.valleyCount, 1, 'valleys');
    assert.equal(m.hipCount, 5, 'hips');
    assert.ok(m.valleyLengthM > 0, 'the valley has non-zero length');
  });

  it('a T shape has two valleys and six hips', () => {
    const m = measureRoof(T, 35);
    assert.equal(m.valleyCount, 2);
    assert.equal(m.hipCount, 6);
  });

  it('a U shape has two valleys and six hips', () => {
    const m = measureRoof(U, 35);
    assert.equal(m.valleyCount, 2);
    assert.equal(m.hipCount, 6);
  });

  it('hip and valley counts match the footprint corners', () => {
    for (const poly of [L, T, U]) {
      const m = measureRoof(poly, 35);
      assert.equal(
        m.hipCount + m.valleyCount,
        poly.length,
        'exactly one rafter leaves every corner',
      );
    }
  });

  it('the area is the footprint divided by cos(pitch)', () => {
    for (const poly of [L, T, U]) {
      for (const pitch of [15, 35, 60]) {
        const m = measureRoof(poly, pitch);
        near(
          m.totalAreaM2,
          m.planAreaM2 / Math.cos((pitch * Math.PI) / 180),
          'area',
        );
      }
    }
  });
});

describe('properties of the quantities', () => {
  it('the eave is the whole perimeter when there are no gables', () => {
    const m = measureRoof(RECT(12, 8), 35);
    near(m.eavesPerimeterM, 2 * 12 + 2 * 8, 'eave');
  });

  it('pitch does not change the plan projection', () => {
    const a = measureRoof(RECT(12, 8), 20);
    const b = measureRoof(RECT(12, 8), 60);
    near(b.planAreaM2, a.planAreaM2, 'projection');
    assert.ok(b.totalAreaM2 > a.totalAreaM2, 'steeper has a larger area');
  });

  it('hip lengths grow with pitch', () => {
    const a = measureRoof(RECT(12, 8), 20);
    const b = measureRoof(RECT(12, 8), 60);
    assert.ok(b.hipLengthM > a.hipLengthM);
    // The ridge is horizontal, so it does not depend on pitch.
    near(b.ridgeLengthM, a.ridgeLengthM, 'ridge');
  });

  it('every skeleton arc was classified', () => {
    const m = measureRoof(
      [[0, 0], [14, 0], [14, 6], [7, 6], [7, 11], [0, 11]],
      35,
    );
    const sum = m.ridgeLengthM + m.hipLengthM + m.valleyLengthM;
    const fromSegments = m.segments.reduce((s, x) => s + x.lengthM, 0);
    near(sum, fromSegments, 'sum of lengths');
  });
});
