/* Weighted skeleton — pitch and eave height per individual edge.
 *
 * For a rectangle the reference values can be derived on paper, so this test
 * needs no implementation as a model.
 *
 * Asymmetric gable roof L × W: the front face has pitch α, the back one β.
 * The ridge sits where both reach the same height:
 *     y·tan α = (W − y)·tan β   ⇒   y = W·tan β / (tan α + tan β)
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate } from '../src/index.ts';
import { measureRoof } from '../src/roof-measures.ts';
import type { EdgeType } from '../src/footprint.ts';
import type { Point } from '../src/geom2d.ts';

const TOL = 0.001; // 0.1 %

function near(got: number, want: number, what: string): void {
  const d = Math.abs(want) < 1e-9
    ? (Math.abs(got) < 1e-6 ? 0 : Infinity)
    : Math.abs(got - want) / Math.abs(want);
  assert.ok(
    d <= TOL,
    `${what}: expected ${want.toFixed(6)}, got ${got.toFixed(6)} ` +
      `(deviation ${(100 * d).toFixed(5)} %)`,
  );
}

const rad = (d: number) => (d * Math.PI) / 180;
/** Rectangle; edge 0 is the front (y=0), edge 2 the back (y=W). */
const RECT = (L: number, W: number): Point[] => [[0, 0], [L, 0], [L, W], [0, W]];
const GABLE_ENDS: EdgeType[] = ['eave', 'gable', 'eave', 'gable'];

describe('without weights the result is identical to before', () => {
  it('gable roof 12 × 8 @ 35°', () => {
    const plain = measureRoof(RECT(12, 8), 35, GABLE_ENDS);
    const weighted = measureRoof(RECT(12, 8), 35, GABLE_ENDS, [], [
      { pitchDeg: 35 }, { pitchDeg: 35 }, { pitchDeg: 35 }, { pitchDeg: 35 },
    ]);
    near(weighted.totalAreaM2, plain.totalAreaM2, 'area');
    near(weighted.ridgeLengthM, plain.ridgeLengthM, 'ridge');
    near(weighted.apexHeightM, plain.apexHeightM, 'ridge height');
    near(weighted.eavesPerimeterM, plain.eavesPerimeterM, 'eave');
  });
});

describe('asymmetric gable roof — a different pitch on each side', () => {
  for (const [L, W, a, b] of [
    [12, 8, 35, 20], [12, 8, 45, 30], [20, 9, 25, 50], [15, 10, 40, 15],
  ] as const) {
    it(`${L} × ${W} m, front ${a}°, back ${b}°`, () => {
      // The engine's exact formula for an asymmetric gable roof.
      const exact = calculate({
        type: 'gable', lengthM: L, widthM: W, pitchDeg: a, pitchBackDeg: b,
      });

      const m = measureRoof(RECT(L, W), a, GABLE_ENDS, [], [
        { pitchDeg: a },   // front (y = 0)
        { pitchDeg: a },   // gable — the pitch is irrelevant, the edge is folded
        { pitchDeg: b },   // back (y = W)
        { pitchDeg: a },   // gable
      ]);

      near(m.totalAreaM2, exact.totalAreaM2, 'area');
      near(m.apexHeightM, exact.apexHeightM, 'ridge height');
      near(m.ridgeLengthM, exact.ridgeLengthM, 'ridge');
      near(m.eavesPerimeterM, exact.eavesPerimeterM, 'eave');
      assert.equal(m.hipCount, 0, 'a gable roof has no hips');
    });
  }

  it('the ridge shifts toward the steeper side', () => {
    const steepFront = measureRoof(RECT(12, 8), 60, GABLE_ENDS, [], [
      { pitchDeg: 60 }, { pitchDeg: 60 }, { pitchDeg: 20 }, { pitchDeg: 60 },
    ]);
    // y_ridge = W·tan20 / (tan60 + tan20) — closer to the front side.
    const yRidge = (8 * Math.tan(rad(20))) / (Math.tan(rad(60)) + Math.tan(rad(20)));
    near(steepFront.apexHeightM, yRidge * Math.tan(rad(60)), 'ridge height');
    assert.ok(yRidge < 4, 'the ridge is closer to the steeper side');
  });
});

describe('different eave heights', () => {
  it('raising every eave lifts the whole ridge by the same amount', () => {
    const base = measureRoof(RECT(12, 8), 35, GABLE_ENDS, [], [
      { pitchDeg: 35 }, { pitchDeg: 35 }, { pitchDeg: 35 }, { pitchDeg: 35 },
    ]);
    const raised = measureRoof(RECT(12, 8), 35, GABLE_ENDS, [], [
      { pitchDeg: 35, eaveHeightM: 2 },
      { pitchDeg: 35, eaveHeightM: 2 },
      { pitchDeg: 35, eaveHeightM: 2 },
      { pitchDeg: 35, eaveHeightM: 2 },
    ]);
    near(raised.apexHeightM, base.apexHeightM + 2, 'ridge height');
    // The roof geometry does not change, the whole thing just moves up.
    near(raised.totalAreaM2, base.totalAreaM2, 'area');
    near(raised.ridgeLengthM, base.ridgeLengthM, 'ridge');
  });

  it('different eave heights on adjacent edges are refused honestly', () => {
    // A step in the eave line has to be modelled as an abutment to a wall.
    // Until that is supported, the engine says so instead of returning a
    // wrong number.
    assert.throws(
      () =>
        measureRoof(RECT(12, 8), 35, GABLE_ENDS, [], [
          { pitchDeg: 35, eaveHeightM: 0 },
          { pitchDeg: 35 },
          { pitchDeg: 35, eaveHeightM: 1.5 },
          { pitchDeg: 35 },
        ]),
      /different eave heights/i,
    );
  });
});

describe('a very steep opposite side', () => {
  it('the ridge travels almost to the back edge', () => {
    // No gables, just four eaves — we watch where the ridge ends up.
    const m = measureRoof(RECT(12, 8), 30, undefined, [], [
      { pitchDeg: 30 }, { pitchDeg: 30 }, { pitchDeg: 80 }, { pitchDeg: 30 },
    ]);
    // Front and back would only meet at y = 7.26. But both SHORT sides (also
    // 30°) get there first and meet at x = 6. The apex is therefore at
    // 6·tan30, not 7.26·tan30 — the building length is what decides here.
    const yBack = (8 * Math.tan(rad(80))) / (Math.tan(rad(30)) + Math.tan(rad(80)));
    assert.ok(yBack > 7, 'the opposite faces would only meet near the back edge');
    near(m.apexHeightM, 6 * Math.tan(rad(30)), 'ridge height');
  });
});

describe('weighted hip roof', () => {
  it('shallower hips SHORTEN the ridge', () => {
    const uniform = measureRoof(RECT(14, 8), 35);
    const shallowHips = measureRoof(RECT(14, 8), 35, undefined, [], [
      { pitchDeg: 35 }, { pitchDeg: 20 }, { pitchDeg: 35 }, { pitchDeg: 20 },
    ]);
    // Per unit of HEIGHT a shallower hip advances farther horizontally, so it
    // eats more of the ridge. The intuition "shallower = longer ridge" is the
    // wrong way round.
    assert.ok(
      shallowHips.ridgeLengthM < uniform.ridgeLengthM,
      `ridge ${shallowHips.ridgeLengthM.toFixed(2)} should be shorter than ${uniform.ridgeLengthM.toFixed(2)}`,
    );
    assert.equal(shallowHips.hipCount, 4, 'still four hips');
    // The footprint does not change.
    near(shallowHips.planAreaM2, 14 * 8, 'projection');
  });

  it('the area is the sum of the faces, each at its own pitch', () => {
    const m = measureRoof(RECT(14, 8), 35, undefined, [], [
      { pitchDeg: 35 }, { pitchDeg: 20 }, { pitchDeg: 35 }, { pitchDeg: 20 },
    ]);
    const sum = m.faces.reduce(
      (s, f) => s + f.planAreaM2 / Math.cos(rad(f.pitchDeg)), 0,
    );
    near(m.totalAreaM2, sum, 'area');
    // And that area must exceed the projection, but stay below what it would
    // be if every face were steep.
    assert.ok(m.totalAreaM2 > m.planAreaM2);
    assert.ok(m.totalAreaM2 < m.planAreaM2 / Math.cos(rad(35)));
  });
});
