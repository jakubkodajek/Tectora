import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate, InvalidSpecError, type RoofSpec } from '../src/index.ts';

const close = (a: number, b: number, tol = 1e-9) =>
  assert.ok(
    Math.abs(a - b) <= tol,
    `expected ${b}, got ${a} (difference ${Math.abs(a - b)})`,
  );

/** The sloped area over a rectangle is always footprint ÷ cos(pitch). */
const projected = (L: number, W: number, pitch: number) =>
  (L * W) / Math.cos((pitch * Math.PI) / 180);

describe('gable roof', () => {
  // Acceptance criterion 1 from docs/specifikace.md §12.
  const spec: RoofSpec = { type: 'gable', lengthM: 12, widthM: 8, pitchDeg: 35 };

  it('the ridge is as long as the footprint', () => {
    close(calculate(spec).ridgeLengthM, 12);
  });

  it('the eave is the sum of both long sides', () => {
    close(calculate(spec).eavesPerimeterM, 24);
  });

  it('has neither hips nor valleys', () => {
    const r = calculate(spec);
    assert.equal(r.hipCount, 0);
    assert.equal(r.valleyCount, 0);
    close(r.hipLengthM, 0);
  });

  it('rakes are equal on a symmetric roof', () => {
    const r = calculate(spec);
    close(r.rakeLeftM, r.rakeRightM);
  });

  it('the area equals the footprint divided by cos(pitch)', () => {
    close(calculate(spec).totalAreaM2, projected(12, 8, 35), 1e-9);
  });

  it('the asymmetric variant matches the sum of its faces', () => {
    const asym = calculate({ ...spec, pitchBackDeg: 20 });
    close(asym.totalAreaM2, asym.faces[0].areaM2 + asym.faces[1].areaM2);
    // A shallower back slope → a lower ridge than the symmetric case.
    assert.ok(asym.apexHeightM < calculate(spec).apexHeightM);
  });
});

describe('hip roof', () => {
  // Acceptance criterion 2.
  const spec: RoofSpec = { type: 'hip', lengthM: 12, widthM: 8, pitchDeg: 35 };

  it('has four hips', () => {
    assert.equal(calculate(spec).hipCount, 4);
  });

  it('the ridge is shorter by the footprint width', () => {
    close(calculate(spec).ridgeLengthM, 4);
  });

  it('has no gables', () => {
    const r = calculate(spec);
    close(r.rakeLeftM, 0);
    close(r.rakeRightM, 0);
  });

  it('the eave runs around the whole footprint', () => {
    close(calculate(spec).eavesPerimeterM, 40);
  });

  it('the area equals the footprint divided by cos(pitch)', () => {
    close(calculate(spec).totalAreaM2, projected(12, 8, 35), 1e-9);
  });

  it('same area as a gable roof at the same pitch', () => {
    const gable = calculate({ type: 'gable', lengthM: 12, widthM: 8, pitchDeg: 35 });
    close(calculate(spec).totalAreaM2, gable.totalAreaM2, 1e-9);
  });
});

describe('pyramid roof', () => {
  // Acceptance criterion 3.
  const spec: RoofSpec = { type: 'pyramid', lengthM: 8, widthM: 8, pitchDeg: 35 };

  it('has four hips and no ridge', () => {
    const r = calculate(spec);
    assert.equal(r.hipCount, 4);
    close(r.ridgeLengthM, 0);
  });

  it('the area equals the footprint divided by cos(pitch)', () => {
    close(calculate(spec).totalAreaM2, projected(8, 8, 35), 1e-9);
  });

  it('rejects a non-square footprint', () => {
    assert.throws(
      () => calculate({ ...spec, lengthM: 10 }),
      InvalidSpecError,
    );
  });
});

describe('shed roof', () => {
  // Acceptance criterion 5.
  const spec: RoofSpec = { type: 'shed', lengthM: 12, widthM: 8, pitchDeg: 35 };

  it('has one face and no ridge, hip or valley', () => {
    const r = calculate(spec);
    assert.equal(r.faces.length, 1);
    close(r.ridgeLengthM, 0);
    assert.equal(r.hipCount, 0);
    assert.equal(r.valleyCount, 0);
  });

  it('the area equals the footprint divided by cos(pitch)', () => {
    close(calculate(spec).totalAreaM2, projected(12, 8, 35), 1e-9);
  });
});

describe('eave overhang', () => {
  it('enlarges the roof on every side', () => {
    const plain = calculate({ type: 'gable', lengthM: 12, widthM: 8, pitchDeg: 35 });
    const s = calculate({
      type: 'gable',
      lengthM: 12,
      widthM: 8,
      pitchDeg: 35,
      eaveOverhangM: 0.5,
    });
    // 12 → 13, 8 → 9
    close(s.ridgeLengthM, 13);
    close(s.eavesPerimeterM, 26);
    assert.ok(s.totalAreaM2 > plain.totalAreaM2);
  });
});

describe('kontrola vstupu', () => {
  const base: RoofSpec = { type: 'gable', lengthM: 12, widthM: 8, pitchDeg: 35 };

  it('rejects a zero dimension', () => {
    assert.throws(() => calculate({ ...base, widthM: 0 }), InvalidSpecError);
  });

  it('rejects a pitch out of range', () => {
    assert.throws(() => calculate({ ...base, pitchDeg: 0 }), InvalidSpecError);
    assert.throws(() => calculate({ ...base, pitchDeg: 90 }), InvalidSpecError);
  });

  it('rejects a negative overhang', () => {
    assert.throws(() => calculate({ ...base, eaveOverhangM: -1 }), InvalidSpecError);
  });
});

describe('determinismus', () => {
  it('the same input always yields the same output', () => {
    const spec: RoofSpec = { type: 'hip', lengthM: 14.37, widthM: 9.11, pitchDeg: 42 };
    assert.deepEqual(calculate(spec), calculate(spec));
  });
});

describe('monotonicity in pitch', () => {
  it('a steeper roof never has a smaller area', () => {
    let prev = 0;
    for (let pitch = 5; pitch <= 85; pitch += 5) {
      const area = calculate({
        type: 'gable',
        lengthM: 12,
        widthM: 8,
        pitchDeg: pitch,
      }).totalAreaM2;
      assert.ok(area >= prev, `pitch ${pitch}° reduced the area`);
      prev = area;
    }
  });
});
