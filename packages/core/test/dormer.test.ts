/* Dormers. The reference values can be worked out on paper. */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculateDormer, DormerError, sumDormers, type Dormer } from '../src/dormer.ts';
import { measureRoof } from '../src/roof-measures.ts';
import type { Point } from '../src/geom2d.ts';

const TOL = 0.001;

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

/** Gable roof 16 × 10 @ 40°; the host face is the front one (edge 0). */
const HOUSE: Point[] = [[0, 0], [16, 0], [16, 10], [0, 10]];
const measures = measureRoof(HOUSE, 40, ['eave', 'gable', 'eave', 'gable']);
const host = measures.faces.find((f) => f.edgeIndex === 0)!;

/** The front face's eave runs from (0,0) to (16,0); up the slope is +y. */
const EAVE_ORIGIN: Point = [0, 0];
const EAVE_DIR: Point = [1, 0];
const UP_DIR: Point = [0, 1];

const make = (over: Partial<Dormer> = {}): Dormer => ({
  kind: 'gable',
  faceIndex: 0,
  alongM: 5,
  widthM: 3,
  depthM: 2,
  pitchDeg: 35,
  frontHeightM: 1.2,
  ...over,
});

const run = (d: Dormer) => calculateDormer(d, host, EAVE_ORIGIN, EAVE_DIR, UP_DIR);

describe('dormer footprint', () => {
  it('is a rectangle width × depth', () => {
    near(run(make()).footprintAreaM2, 3 * 2, 'footprint');
  });

  it('sits where it is offset along the eave', () => {
    const r = run(make({ alongM: 9, widthM: 4 }));
    const xs = r.footprint.map((p) => p[0]);
    near(Math.min(...xs), 9, 'left edge');
    near(Math.max(...xs), 13, 'right edge');
  });
});

describe('dormer roof area', () => {
  it('is the footprint divided by cos of its pitch', () => {
    for (const pitch of [20, 35, 55]) {
      const r = run(make({ pitchDeg: pitch }));
      near(r.roofAreaM2, (3 * 2) / Math.cos(rad(pitch)), `pitch ${pitch}°`);
    }
  });

  it('a dormer removes exactly its own footprint from the host face', () => {
    const r = run(make());
    // The host face has a pitch of 40°.
    near(r.hostRemovedAreaM2, (3 * 2) / Math.cos(rad(40)), 'removed area');
  });

  it('a steeper dormer adds more than it removed', () => {
    // A dormer steeper than the host face → a net gain.
    const steep = run(make({ pitchDeg: 60 }));
    assert.ok(steep.roofAreaM2 > steep.hostRemovedAreaM2);
    // A shallower one removes more than it adds.
    const shallow = run(make({ pitchDeg: 15 }));
    assert.ok(shallow.roofAreaM2 < shallow.hostRemovedAreaM2);
  });
});

describe('dormer kinds', () => {
  it('a shed dormer has neither ridge nor hips', () => {
    const r = run(make({ kind: 'shed' }));
    near(r.ridgeLengthM, 0, 'ridge');
    near(r.hipLengthM, 0, 'hips');
    assert.ok(r.valleyLengthM > 0, 'valleys along the cheeks');
  });

  it('a gable dormer has a ridge as long as its depth', () => {
    const r = run(make({ kind: 'gable', depthM: 2.5 }));
    near(r.ridgeLengthM, 2.5, 'ridge');
    near(r.hipLengthM, 0, 'hips');
  });

  it('a hipped dormer has a shorter ridge and two hips', () => {
    const gabled = run(make({ kind: 'gable', widthM: 3, depthM: 2.5 }));
    const hipped = run(make({ kind: 'hip', widthM: 3, depthM: 2.5 }));
    assert.ok(hipped.ridgeLengthM < gabled.ridgeLengthM, 'shorter ridge');
    assert.ok(hipped.hipLengthM > 0, 'has hips');
    near(hipped.ridgeLengthM, 2.5 - 1.5, 'ridge');
  });

  it('a half-hipped dormer sits between gabled and hipped', () => {
    const g = run(make({ kind: 'gable', widthM: 3, depthM: 2.5 }));
    const h = run(make({ kind: 'hip', widthM: 3, depthM: 2.5 }));
    const hh = run(make({ kind: 'half_hip', widthM: 3, depthM: 2.5 }));
    assert.ok(hh.ridgeLengthM < g.ridgeLengthM && hh.ridgeLengthM > h.ridgeLengthM);
  });

  it('a triangular dormer has no vertical front', () => {
    const r = run(make({ kind: 'triangular' }));
    near(r.wallAreaM2, 0, 'walls');
    near(r.ridgeLengthM, 0, 'ridge');
  });

  it('every kind has a non-zero valley — it has to meet the host somewhere', () => {
    for (const kind of ['shed', 'gable', 'hip', 'half_hip', 'triangular'] as const) {
      assert.ok(run(make({ kind })).valleyLengthM > 0, `${kind} has no valley`);
    }
  });
});

describe('input validation', () => {
  it('rejects zero dimensions', () => {
    assert.throws(() => run(make({ widthM: 0 })), DormerError);
    assert.throws(() => run(make({ depthM: 0 })), DormerError);
    assert.throws(() => run(make({ frontHeightM: 0 })), DormerError);
  });

  it('rejects a pitch out of range', () => {
    assert.throws(() => run(make({ pitchDeg: 0 })), DormerError);
    assert.throws(() => run(make({ pitchDeg: 90 })), DormerError);
  });

  it('rejects a dormer that sticks out beyond the face', () => {
    // The face only reaches halfway across the house; a deep dormer leaves it.
    assert.throws(() => run(make({ depthM: 20 })), DormerError);
    // And likewise a dormer offset past the eave.
    assert.throws(() => run(make({ alongM: 30 })), DormerError);
  });
});

describe('totals across several dormers', () => {
  it('sums gains, losses and lengths', () => {
    const a = run(make({ alongM: 2 }));
    const b = run(make({ alongM: 8, kind: 'shed' }));
    const t = sumDormers([a, b]);

    assert.equal(t.count, 2);
    near(t.addedAreaM2, a.roofAreaM2 + b.roofAreaM2, 'added');
    near(t.removedAreaM2, a.hostRemovedAreaM2 + b.hostRemovedAreaM2, 'removed');
    near(t.netAreaM2, t.addedAreaM2 - t.removedAreaM2, 'net difference');
    near(t.valleyLengthM, a.valleyLengthM + b.valleyLengthM, 'valleys');
  });

  it('with no dormers every total is zero', () => {
    const t = sumDormers([]);
    assert.equal(t.count, 0);
    near(t.netAreaM2, 0, 'net difference');
  });
});
