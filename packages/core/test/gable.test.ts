/* Gables. The reference is again the exact gable-roof formula — an
   independent derivation, so agreement proves something. Tolerance 0.1 %. */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate } from '../src/index.ts';
import { GableNotSupportedError } from '../src/gable.ts';
import { measureRoof } from '../src/roof-measures.ts';
import type { EdgeType } from '../src/footprint.ts';
import type { Point } from '../src/geom2d.ts';

const TOL = 0.001;

function near(got: number, want: number, what: string): void {
  const d = Math.abs(want) < 1e-9
    ? (Math.abs(got) < 1e-6 ? 0 : Infinity)
    : Math.abs(got - want) / Math.abs(want);
  assert.ok(
    d <= TOL,
    `${what}: vzorec ${want.toFixed(6)}, osnova ${got.toFixed(6)} ` +
      `(deviation ${(100 * d).toFixed(5)} %)`,
  );
}

/** Rectangle L × W; edges 1 and 3 are the short sides. */
const RECT = (L: number, W: number): Point[] => [[0, 0], [L, 0], [L, W], [0, W]];
/** Gables on both short sides = a classic gable roof. */
const GABLE_ENDS: EdgeType[] = ['eave', 'gable', 'eave', 'gable'];

describe('gable roof — folded skeleton against the exact formula', () => {
  for (const [L, W, pitch] of [
    [12, 8, 35], [20, 9, 25], [15, 15, 45], [30, 11, 17], [9.4, 6.3, 52],
  ] as const) {
    it(`${L} × ${W} m @ ${pitch}°`, () => {
      const exact = calculate({ type: 'gable', lengthM: L, widthM: W, pitchDeg: pitch });
      const m = measureRoof(RECT(L, W), pitch, GABLE_ENDS);

      near(m.totalAreaM2, exact.totalAreaM2, 'area');
      near(m.ridgeLengthM, exact.ridgeLengthM, 'ridge');
      near(m.eavesPerimeterM, exact.eavesPerimeterM, 'eave');
      near(m.apexHeightM, exact.apexHeightM, 'ridge height');
      near(m.rakeLengthM, exact.rakeLeftM + exact.rakeRightM, 'rakes');

      assert.equal(m.hipCount, 0, 'a gable roof has no hips');
      assert.equal(m.valleyCount, 0, 'a gable roof has no valleys');
      assert.ok(m.hipLengthM < 1e-9, 'zero hip length');
    });
  }

  it('after folding the ridge spans the whole building', () => {
    const m = measureRoof(RECT(12, 8), 35, GABLE_ENDS);
    near(m.ridgeLengthM, 12, 'ridge');
  });

  it('the eave loses the gable edges', () => {
    const m = measureRoof(RECT(12, 8), 35, GABLE_ENDS);
    near(m.eavesPerimeterM, 24, 'eave'); // only the two long sides
  });

  it('folding does not change the roof area', () => {
    const hip = measureRoof(RECT(12, 8), 35);
    const gable = measureRoof(RECT(12, 8), 35, GABLE_ENDS);
    near(gable.totalAreaM2, hip.totalAreaM2, 'area');
    near(gable.planAreaM2, hip.planAreaM2, 'projection');
  });

  it('rakes broken down per gable', () => {
    const m = measureRoof(RECT(12, 8), 35, GABLE_ENDS);
    assert.equal(m.rakesByEdge.length, 2, 'two gables');
    // A symmetric roof → both gables identical.
    near(m.rakesByEdge[0].lengthM, m.rakesByEdge[1].lengthM, 'gables against each other');
    near(
      m.rakesByEdge[0].lengthM + m.rakesByEdge[1].lengthM,
      m.rakeLengthM,
      'sum of the breakdown',
    );
  });
});

describe('half-hip — one gable, one hip', () => {
  it('has two hips and one gable', () => {
    const m = measureRoof(RECT(12, 8), 35, ['eave', 'gable', 'eave', 'eave']);
    assert.equal(m.hipCount, 2, 'a hip at the other end');
    assert.equal(m.rakesByEdge.length, 1, 'one gable');
    assert.ok(m.rakeLengthM > 0);
    // Folding does not change the area.
    near(m.totalAreaM2, measureRoof(RECT(12, 8), 35).totalAreaM2, 'area');
  });
});

describe('gable on an L shape', () => {
  const L: Point[] = [[0, 0], [14, 0], [14, 6], [7, 6], [7, 11], [0, 11]];

  it('the end of a wing can be folded', () => {
    // Edge 1: (14,0)→(14,6) is the end of the shorter wing.
    const types: EdgeType[] = ['eave', 'gable', 'eave', 'eave', 'eave', 'eave'];
    const m = measureRoof(L, 35, types);
    assert.ok(m.rakeLengthM > 0, 'rakes were created');
    assert.equal(m.valleyCount, 1, 'the valley remained');
    near(m.totalAreaM2, measureRoof(L, 35).totalAreaM2, 'area is unchanged');
  });

  it('a gable in the middle of a long wall is rejected', () => {
    // Edge 0: (0,0)→(14,0) is a long side; the face above it is not a triangle.
    const types: EdgeType[] = ['gable', 'eave', 'eave', 'eave', 'eave', 'eave'];
    assert.throws(
      () => measureRoof(L, 35, types),
      GableNotSupportedError,
      'a gable mid-wall must be rejected',
    );
  });
});

describe('self-check after folding', () => {
  it('the faces still cover the whole footprint', () => {
    for (const pitch of [15, 35, 60]) {
      const m = measureRoof(RECT(12, 8), pitch, GABLE_ENDS);
      near(m.planAreaM2, 96, 'projection');
      assert.equal(m.faces.length, 2, 'a gable roof has two faces');
    }
  });

  it('every skeleton arc is classified and the lengths add up', () => {
    const m = measureRoof(RECT(12, 8), 35, GABLE_ENDS);
    const sum = m.ridgeLengthM + m.hipLengthM + m.valleyLengthM + m.rakeLengthM;
    const fromSegments = m.segments.reduce((s, x) => s + x.lengthM, 0);
    near(sum, fromSegments, 'sum of lengths');
  });
});
