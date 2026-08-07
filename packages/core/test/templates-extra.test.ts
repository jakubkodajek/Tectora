/* The eight roof templates beyond the basic four.
 *
 * Every expected number here is derived on paper from the shape itself, not
 * taken from a previous run. Where a template degenerates into one we already
 * had — a half-hip with a zero-depth hip is a gable — the two are compared
 * against each other, which is a stronger check than either alone.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate, InvalidSpecError } from '../src/index.ts';

const TOL = 0.001; // 0.1 %

/** For limits: the value only has to get small, not vanish. */
function nearlyZero(got: number, what: string, tol = 0.01): void {
  assert.ok(
    Math.abs(got) < tol,
    `${what}: expected something close to 0, got ${got.toFixed(6)}`,
  );
}

function near(got: number, want: number, what: string): void {
  const d =
    Math.abs(want) < 1e-9
      ? Math.abs(got) < 1e-6
        ? 0
        : Infinity
      : Math.abs(got - want) / Math.abs(want);
  assert.ok(
    d <= TOL,
    `${what}: expected ${want.toFixed(6)}, got ${got.toFixed(6)} ` +
      `(off by ${(100 * d).toFixed(5)} %)`,
  );
}

const rad = (d: number) => (d * Math.PI) / 180;

describe('flat roof', () => {
  it('is one plane over the whole footprint', () => {
    const r = calculate({ type: 'flat', lengthM: 20, widthM: 12, pitchDeg: 3 });
    near(r.totalAreaM2, (20 * 12) / Math.cos(rad(3)), 'area');
    near(r.eavesPerimeterM, 2 * (20 + 12), 'eaves');
    // A parapet all round, so no rake and nothing to ridge.
    near(r.rakeLeftM, 0, 'rake');
    near(r.ridgeLengthM, 0, 'ridge');
    assert.equal(r.hipCount, 0);
  });
});

describe('butterfly roof', () => {
  it('has the same area as a gable of the same size', () => {
    const b = calculate({ type: 'butterfly', lengthM: 16, widthM: 10, pitchDeg: 20 });
    const g = calculate({ type: 'gable', lengthM: 16, widthM: 10, pitchDeg: 20 });
    // Both are two planes over the same plan — only the direction differs.
    near(b.totalAreaM2, g.totalAreaM2, 'area');
    near(b.rakeLeftM, g.rakeLeftM, 'rake');
  });

  it('drains into a valley instead of over a ridge', () => {
    const r = calculate({ type: 'butterfly', lengthM: 16, widthM: 10, pitchDeg: 20 });
    near(r.ridgeLengthM, 0, 'ridge');
    near(r.valleyLengthM, 16, 'valley');
    assert.equal(r.valleyCount, 1);
    near(r.apexHeightM, 5 * Math.tan(rad(20)), 'height of the outer edge');
  });
});

describe('half-hip', () => {
  const base = { type: 'half_hip' as const, lengthM: 16, widthM: 10, pitchDeg: 40 };

  it('is a gable when the hip is shallow, and a hip when it is deep', () => {
    const gable = calculate({ ...base, type: 'gable' });
    const hip = calculate({ ...base, type: 'hip' });

    const nearlyGable = calculate({ ...base, halfHipDepthM: 0.001 });
    const nearlyHip = calculate({ ...base, halfHipDepthM: 4.999 });

    near(nearlyGable.rakeLeftM, gable.rakeLeftM, 'rake tends to the gable');
    near(nearlyGable.ridgeLengthM, gable.ridgeLengthM, 'ridge tends to the gable');
    // A hip has no rake at all; at d just short of W/2 it is merely tiny.
    nearlyZero(nearlyHip.rakeLeftM, 'rake tends to the hip');
    near(nearlyHip.ridgeLengthM, hip.ridgeLengthM, 'ridge tends to the hip');
  });

  it('matches the geometry worked out by hand', () => {
    const d = 2;
    const r = calculate({ ...base, halfHipDepthM: d });

    // The plan is unchanged, so the area is the plan over the cosine.
    near(r.totalAreaM2, (16 * 10) / Math.cos(rad(40)), 'area');
    near(r.ridgeLengthM, 16 - 2 * d, 'ridge');
    // Two rake segments per end, each (W/2 − d) long in plan.
    near(r.rakeLeftM, (10 - 2 * d) / Math.cos(rad(40)), 'rake');
    // The long sides plus the hip's own eave, 2d at each end.
    near(r.eavesPerimeterM, 2 * 16 + 4 * d, 'eaves');
    assert.equal(r.hipCount, 4);
    near(r.hipLengthM, 4 * Math.hypot(d, d, d * Math.tan(rad(40))), 'hips');
    near(r.apexHeightM, 5 * Math.tan(rad(40)), 'ridge height');
  });

  it('refuses a hip deeper than half the width', () => {
    assert.throws(() => calculate({ ...base, halfHipDepthM: 6 }), InvalidSpecError);
    assert.throws(() => calculate({ ...base, halfHipDepthM: 0 }), InvalidSpecError);
  });
});

describe('dutch gable', () => {
  const base = { type: 'dutch_gable' as const, lengthM: 16, widthM: 10, pitchDeg: 35 };

  it('matches the geometry worked out by hand', () => {
    const dd = 2;
    const r = calculate({ ...base, dutchGableDepthM: dd });

    near(r.totalAreaM2, (16 * 10) / Math.cos(rad(35)), 'area');
    near(r.ridgeLengthM, 16 - 2 * dd, 'ridge');
    near(r.rakeLeftM, (10 - 2 * dd) / Math.cos(rad(35)), 'rake');
    // Hipped down to the eave all round.
    near(r.eavesPerimeterM, 2 * (16 + 10), 'eaves');
    assert.equal(r.hipCount, 4);
  });

  it('tends to a hip as the gable shrinks', () => {
    const hip = calculate({ ...base, type: 'hip' });
    const nearlyHip = calculate({ ...base, dutchGableDepthM: 4.999 });
    near(nearlyHip.ridgeLengthM, hip.ridgeLengthM, 'ridge');
    nearlyZero(nearlyHip.rakeLeftM, 'rake');
    near(nearlyHip.totalAreaM2, hip.totalAreaM2, 'area');
  });

  it('differs from a half-hip of the same depth', () => {
    const half = calculate({ ...base, type: 'half_hip', halfHipDepthM: 2 });
    const dutch = calculate({ ...base, dutchGableDepthM: 2 });
    // Same rake, but the half-hip is gabled at the bottom so its eave is shorter.
    near(dutch.rakeLeftM, half.rakeLeftM, 'rake is the same');
    assert.ok(dutch.eavesPerimeterM > half.eavesPerimeterM, 'the eave is not');
  });
});

describe('mansard', () => {
  const base = {
    type: 'mansard' as const,
    lengthM: 18,
    widthM: 12,
    pitchDeg: 70,
    upperPitchDeg: 25,
    lowerRunM: 3,
  };

  it('matches the geometry worked out by hand', () => {
    const r = calculate(base);
    const innerL = 18 - 6;
    const innerW = 12 - 6;

    const lower = (18 * 12 - innerL * innerW) / Math.cos(rad(70));
    const upper = (innerL * innerW) / Math.cos(rad(25));
    near(r.totalAreaM2, lower + upper, 'area');

    // The upper roof is an ordinary hip over the inner rectangle.
    near(r.ridgeLengthM, innerL - innerW, 'ridge');
    assert.equal(r.hipCount, 8, 'four below the break and four above');
    near(r.eavesPerimeterM, 2 * (18 + 12), 'eaves');
    near(r.breakLineM!, 2 * (innerL + innerW), 'break line');
    near(
      r.apexHeightM,
      3 * Math.tan(rad(70)) + (innerW / 2) * Math.tan(rad(25)),
      'height',
    );
  });

  it('insists the upper roof is the shallower one', () => {
    assert.throws(
      () => calculate({ ...base, upperPitchDeg: 75 }),
      InvalidSpecError,
    );
  });

  it('refuses a lower band wider than half the roof', () => {
    assert.throws(() => calculate({ ...base, lowerRunM: 7 }), InvalidSpecError);
  });
});

describe('gambrel', () => {
  const base = {
    type: 'gambrel' as const,
    lengthM: 18,
    widthM: 12,
    pitchDeg: 65,
    upperPitchDeg: 30,
    lowerRunM: 3,
  };

  it('matches the geometry worked out by hand', () => {
    const r = calculate(base);
    const innerW = 12 - 6;

    near(
      r.totalAreaM2,
      (2 * 18 * 3) / Math.cos(rad(65)) + (18 * innerW) / Math.cos(rad(30)),
      'area',
    );
    // Gabled at the ends, so the ridge runs the whole length and there are no hips.
    near(r.ridgeLengthM, 18, 'ridge');
    assert.equal(r.hipCount, 0);
    near(r.eavesPerimeterM, 2 * 18, 'eaves');
    near(
      r.rakeLeftM,
      (2 * 3) / Math.cos(rad(65)) + innerW / Math.cos(rad(30)),
      'rake',
    );
    near(r.breakLineM!, 2 * 18, 'break line');
  });

  it('covers more than a plain gable of the same height would', () => {
    const g = calculate(base);
    // A gambrel buys headroom by using a steeper lower band, so for the same
    // footprint it always has more material than a single-pitch gable at the
    // shallower angle.
    const plain = calculate({
      type: 'gable',
      lengthM: 18,
      widthM: 12,
      pitchDeg: 30,
    });
    assert.ok(g.totalAreaM2 > plain.totalAreaM2);
  });
});

describe('sawtooth', () => {
  const base = { type: 'sawtooth' as const, lengthM: 30, widthM: 24, pitchDeg: 25 };

  it('covers the same plan however many bays it has', () => {
    const three = calculate({ ...base, bayCount: 3 });
    const six = calculate({ ...base, bayCount: 6 });
    near(three.totalAreaM2, (30 * 24) / Math.cos(rad(25)), 'area, three bays');
    near(six.totalAreaM2, three.totalAreaM2, 'area does not depend on the count');
  });

  it('has one gutter between every pair of bays', () => {
    const r = calculate({ ...base, bayCount: 4 });
    assert.equal(r.valleyCount, 3);
    near(r.valleyLengthM, 3 * 30, 'gutters');
    assert.equal(r.faces.length, 4);
  });

  it('reports the glazing, which is the point of the shape', () => {
    const n = 4;
    const r = calculate({ ...base, bayCount: n });
    const bay = 24 / n;
    near(r.verticalFaceAreaM2!, n * 30 * bay * Math.tan(rad(25)), 'glazing');
    // More bays, same total glazing — the rise per bay falls as the count grows.
    const other = calculate({ ...base, bayCount: 8 });
    near(other.verticalFaceAreaM2!, r.verticalFaceAreaM2!, 'glazing is invariant');
  });

  it('refuses fewer than two bays', () => {
    assert.throws(() => calculate({ ...base, bayCount: 1 }), InvalidSpecError);
    assert.throws(() => calculate({ ...base, bayCount: 2.5 }), InvalidSpecError);
  });
});

describe('turret', () => {
  it('is a pyramid when it has four sides', () => {
    const t = calculate({ type: 'turret', lengthM: 10, widthM: 10, pitchDeg: 50, sides: 4 });
    // A four-sided turret inscribed in a circle of diameter 10 has a side of
    // 10/√2, so it is a pyramid on that smaller square.
    const side = 10 / Math.SQRT2;
    const p = calculate({ type: 'pyramid', lengthM: side, widthM: side, pitchDeg: 50 });
    near(t.totalAreaM2, p.totalAreaM2, 'area');
    near(t.apexHeightM, p.apexHeightM, 'height');
    assert.equal(t.hipCount, 4);
  });

  it('approaches a cone as the sides multiply', () => {
    const R = 5;
    const many = calculate({
      type: 'turret',
      lengthM: 10,
      widthM: 10,
      pitchDeg: 45,
      sides: 360,
    });
    // A cone of base radius R and pitch θ: plan πR², slant area πR²/cos θ.
    near(many.totalAreaM2, (Math.PI * R * R) / Math.cos(rad(45)), 'area');
    near(many.eavesPerimeterM, 2 * Math.PI * R, 'perimeter');
    near(many.apexHeightM, R * Math.tan(rad(45)), 'height');
  });

  it('matches the geometry of a hexagon worked out by hand', () => {
    const r = calculate({ type: 'turret', lengthM: 12, widthM: 12, pitchDeg: 60, sides: 6 });
    const R = 6;
    // A regular hexagon inscribed in a circle has a side equal to the radius.
    near(r.eavesPerimeterM, 6 * R, 'perimeter');
    near(r.totalAreaM2, ((3 * Math.sqrt(3)) / 2) * R * R / Math.cos(rad(60)), 'area');
    near(r.apexHeightM, R * Math.cos(Math.PI / 6) * Math.tan(rad(60)), 'height');
    assert.equal(r.hipCount, 6);
  });

  it('refuses fewer than three sides', () => {
    assert.throws(
      () => calculate({ type: 'turret', lengthM: 10, widthM: 10, pitchDeg: 45, sides: 2 }),
      InvalidSpecError,
    );
  });
});

describe('every template', () => {
  const specs = [
    { type: 'shed', lengthM: 12, widthM: 8, pitchDeg: 25 },
    { type: 'gable', lengthM: 12, widthM: 8, pitchDeg: 35 },
    { type: 'hip', lengthM: 12, widthM: 8, pitchDeg: 35 },
    { type: 'pyramid', lengthM: 8, widthM: 8, pitchDeg: 40 },
    { type: 'flat', lengthM: 12, widthM: 8, pitchDeg: 3 },
    { type: 'butterfly', lengthM: 12, widthM: 8, pitchDeg: 20 },
    { type: 'half_hip', lengthM: 12, widthM: 8, pitchDeg: 40, halfHipDepthM: 1.5 },
    { type: 'dutch_gable', lengthM: 12, widthM: 8, pitchDeg: 35, dutchGableDepthM: 1.5 },
    { type: 'mansard', lengthM: 12, widthM: 8, pitchDeg: 70, upperPitchDeg: 25, lowerRunM: 2 },
    { type: 'gambrel', lengthM: 12, widthM: 8, pitchDeg: 65, upperPitchDeg: 30, lowerRunM: 2 },
    { type: 'sawtooth', lengthM: 12, widthM: 8, pitchDeg: 25, bayCount: 4 },
    { type: 'turret', lengthM: 8, widthM: 8, pitchDeg: 45, sides: 8 },
  ] as const;

  it('covers all twelve shapes the gallery offers', () => {
    assert.equal(specs.length, 12);
  });

  for (const spec of specs) {
    it(`${spec.type} returns a usable result`, () => {
      const r = calculate(spec);

      assert.ok(r.totalAreaM2 > 0, 'area is positive');
      assert.ok(Number.isFinite(r.totalAreaM2), 'area is a real number');
      assert.ok(r.apexHeightM > 0, 'the roof has height');
      assert.ok(r.faces.length > 0, 'it has faces');

      // No quantity may come out negative or unset.
      for (const [k, v] of Object.entries(r)) {
        if (typeof v === 'number') {
          assert.ok(Number.isFinite(v) && v >= 0, `${k} is ${v}`);
        }
      }

      // The faces must add up to the total.
      const sum = r.faces.reduce((s, f) => s + f.areaM2, 0);
      near(sum, r.totalAreaM2, `${spec.type}: faces add up`);
    });
  }
});
