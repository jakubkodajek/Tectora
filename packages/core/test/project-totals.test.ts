/* Adding a project up.
 *
 * This function is the one the editor shows and the one the MCP server caches
 * for the listing. If it were wrong, the two would still agree with each
 * other — which is exactly why it needs tests of its own rather than a
 * comparison between the callers.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { measureRoof } from '../src/roof-measures.ts';
import { measureBuilding, summariseProject } from '../src/project-totals.ts';
import type { BuildingData } from '../src/project-data.ts';

const near = (got: number, want: number, tol = 1e-6, what = '') =>
  assert.ok(
    Math.abs(got - want) <= tol,
    `${what} expected ${want}, got ${got} (difference ${Math.abs(got - want)})`,
  );

/** A plain rectangular hip roof. */
const rect = (
  w: number,
  h: number,
  extra: Partial<BuildingData> = {},
): BuildingData => ({
  points: [
    [0, 0],
    [w, 0],
    [w, h],
    [0, h],
  ],
  edgeTypes: ['eave', 'eave', 'eave', 'eave'],
  pitchDeg: 35,
  wallHeightM: 2.5,
  eaveHeightM: 0,
  ...extra,
});

describe('a project of one building', () => {
  it('totals what measureRoof says for that building', () => {
    const b = rect(12, 8);
    const one = measureRoof(b.points, b.pitchDeg, b.edgeTypes);
    const t = summariseProject([b]);

    near(t.roofAreaM2, one.totalAreaM2, 1e-6, 'roof area');
    near(t.ridgeM, one.ridgeLengthM, 1e-6, 'ridge');
    near(t.eavesM, one.eavesPerimeterM, 1e-6, 'eave');
    assert.equal(t.hipCount, one.hipCount);
    assert.equal(t.failed.length, 0);
  });

  it('an outline that is not closed yet is neither counted nor an error', () => {
    const open: BuildingData = { ...rect(12, 8), points: [[0, 0]], edgeTypes: [] };
    const t = summariseProject([open]);

    assert.equal(t.each[0].ok, null);
    assert.deepEqual(t.failed, []);
    assert.equal(t.roofAreaM2, 0);
  });

  it('a shape the engine refuses is reported, not thrown', () => {
    // A bow-tie: the outline crosses itself.
    const crossed: BuildingData = {
      ...rect(10, 10),
      points: [
        [0, 0],
        [10, 10],
        [10, 0],
        [0, 10],
      ],
    };
    const t = summariseProject([crossed]);

    assert.deepEqual(t.failed, [0]);
    assert.equal(t.each[0].ok, false);
    if (t.each[0].ok === false) {
      assert.ok(t.each[0].error.message.length > 10, 'the refusal explains itself');
    }
  });
});

describe('a project of several buildings', () => {
  it('sums the lengths across all of them', () => {
    const a = rect(12, 8);
    const b = { ...rect(6, 6), points: rect(6, 6).points.map(([x, y]) => [x + 30, y] as [number, number]) };

    const t = summariseProject([a, b]);
    const ma = measureRoof(a.points, a.pitchDeg, a.edgeTypes);
    const mb = measureRoof(b.points, b.pitchDeg, b.edgeTypes);

    near(t.eavesM, ma.eavesPerimeterM + mb.eavesPerimeterM, 1e-6, 'eave');
    near(t.ridgeM, ma.ridgeLengthM + mb.ridgeLengthM, 1e-6, 'ridge');
  });

  it('a building that fails leaves the others in the total', () => {
    const good = rect(12, 8);
    const bad: BuildingData = {
      ...rect(10, 10),
      points: [
        [0, 0],
        [10, 10],
        [10, 0],
        [0, 10],
      ],
    };

    const t = summariseProject([good, bad]);
    assert.deepEqual(t.failed, [1]);
    assert.ok(t.roofAreaM2 > 0, 'the good building is still counted');
  });

  it('an overlapped roof is smaller than the naive sum, and says how much', () => {
    // A low building standing under a taller one: the part underneath is not
    // roofed twice.
    const tall = rect(14, 10, { eaveHeightM: 6 });
    const low: BuildingData = {
      ...rect(10, 8, { eaveHeightM: 2.5 }),
      points: [
        [4, 2],
        [14, 2],
        [14, 10],
        [4, 10],
      ],
    };

    const t = summariseProject([tall, low]);
    const naive =
      measureRoof(tall.points, tall.pitchDeg, tall.edgeTypes).totalAreaM2 +
      measureRoof(low.points, low.pitchDeg, low.edgeTypes).totalAreaM2;

    assert.ok(t.roofAreaM2 < naive, 'the shaded part is not counted twice');
    assert.ok(t.occludedM2 > 0, 'and the loss is reported rather than silent');
  });

  it('the ridge height is measured from the ground, not from the eave', () => {
    // A bungalow with a steep roof against a tall house with a shallow one:
    // whichever ridge is actually higher above the ground has to win.
    const bungalow = rect(10, 10, { pitchDeg: 60, eaveHeightM: 0 });
    const house: BuildingData = {
      ...rect(8, 8, { pitchDeg: 20, eaveHeightM: 9 }),
      points: [
        [40, 0],
        [48, 0],
        [48, 8],
        [40, 8],
      ],
    };

    const t = summariseProject([bungalow, house]);
    const houseApex =
      measureRoof(house.points, house.pitchDeg, house.edgeTypes).apexHeightM + 9;

    near(t.apexHeightM, houseApex, 1e-6, 'ridge height above ground');
  });
});

describe('dormers', () => {
  const withDormer = (pitchDeg: number): BuildingData => ({
    ...rect(14, 10),
    dormers: [
      {
        kind: 'gable',
        faceIndex: 0,
        alongM: 4,
        widthM: 2,
        depthM: 1.6,
        pitchDeg,
        frontHeightM: 1,
      },
    ],
  });

  it('bring valleys, which is material either way', () => {
    const a = summariseProject([rect(14, 10)]);
    const b = summariseProject([withDormer(35)]);

    assert.equal(b.failed.length, 0, 'the dormer fits on the face');
    assert.ok(
      b.valleyM > a.valleyM,
      `a dormer cuts valleys into the roof (${a.valleyM} → ${b.valleyM})`,
    );
  });

  it('at the roof\'s own pitch, they add exactly what they remove', () => {
    // Worth pinning down, because it is the result that looks like a bug:
    // a gable dormer at the host pitch replaces a piece of slope with an
    // equally steep piece of the same plan area, so the AREA does not move.
    // The valleys and the flashing do — which is why the count above matters
    // and this number does not.
    const plain = summariseProject([rect(14, 10)]);
    const same = summariseProject([withDormer(35)]);

    near(same.roofAreaM2, plain.roofAreaM2, 1e-9, 'net area at the same pitch');
  });

  it('a steeper dormer adds area, a shallower one takes it away', () => {
    const plain = summariseProject([rect(14, 10)]).roofAreaM2;

    assert.ok(
      summariseProject([withDormer(55)]).roofAreaM2 > plain,
      'a steeper dormer roof covers more than the slope it replaced',
    );
    assert.ok(
      summariseProject([withDormer(20)]).roofAreaM2 < plain,
      'a shallower one covers less',
    );
  });
});

describe('what a building actually is', () => {
  /*
   * The total used to come straight from `calculateDesign`, which only knows
   * a footprint, one pitch and an eave height. Everything else a building can
   * carry — a steeper side, a gable, a courtyard — was silently dropped on
   * the way into the figure the roofer orders from. These tests set the
   * things the old ones never did, which is why none of them caught it.
   */
  it('a steepened side counts, instead of being averaged away', () => {
    const b: BuildingData = { ...rect(12, 8), edgePitches: [60, null, null, null] };
    const own = measureBuilding(b);
    assert.equal(own.ok, true);

    const t = summariseProject([b]);
    if (own.ok === true) {
      near(t.roofAreaM2, own.measures.totalAreaM2, 1e-9, 'per-edge pitch in the total');
    }
    // And it is genuinely more than the uniform-pitch answer, so the test
    // would fail again if the design total ever came back.
    assert.ok(t.roofAreaM2 > 96 / Math.cos((35 * Math.PI) / 180) + 1);
  });

  it('a gable counts', () => {
    const b: BuildingData = {
      ...rect(12, 8),
      edgeTypes: ['eave', 'gable', 'eave', 'gable'],
    };
    const own = measureBuilding(b);
    const t = summariseProject([b]);
    if (own.ok === true) {
      near(t.roofAreaM2, own.measures.totalAreaM2, 1e-9, 'gable in the total');
      assert.ok(t.rakeM > 0, 'and its rake is in the take-off');
    }
  });

  it('a dormer is counted once, not twice', () => {
    // `measures.totalAreaM2` already carries what a dormer adds; the total
    // used to add it a second time on top of the design figure.
    const b: BuildingData = {
      ...rect(14, 10),
      dormers: [
        { kind: 'gable', faceIndex: 0, alongM: 4, widthM: 2, depthM: 1.6, pitchDeg: 55, frontHeightM: 1 },
      ],
    };
    const own = measureBuilding(b);
    const t = summariseProject([b]);
    if (own.ok === true) {
      near(t.roofAreaM2, own.measures.totalAreaM2, 1e-9, 'dormer counted once');
    }
  });

  it('one building never loses area to occlusion', () => {
    const t = summariseProject([rect(12, 8)]);
    assert.equal(t.occludedM2, 0);
  });
});
