/* Are the numbers right?
 *
 * Every other test in this suite checks that the engine behaves the way the
 * engine was written to behave. That is worth having, but it cannot catch a
 * mistake made consistently — if the area were computed wrong in one place
 * and the test read the same wrong idea, both would agree forever.
 *
 * So nothing here is compared against the engine. Four independent sources of
 * truth, in rough order of how much they are worth:
 *
 *   1. ARITHMETIC. A rectangle's roof at pitch θ is L·W/cos θ, its ridge is
 *      L−W, its hips are (W/2)·√(2+tan²θ). Worked out on paper, from the
 *      geometry, with the engine not consulted.
 *   2. TWO PATHS. The templates compute from closed-form formulas; the editor
 *      computes from a straight skeleton. Different code, no shared line. On
 *      the shapes both can express they must agree — and if they do, both
 *      being wrong in the same way is close to impossible.
 *   3. CONSERVATION. Every square metre of ground lies under exactly one
 *      face. If the faces overlap or leave a gap, the total is wrong, and
 *      this is what notices.
 *   4. SYMMETRY. Scaling a roof by k multiplies areas by k² and lengths by k;
 *      rotating or moving it changes nothing at all. These hold for reasons
 *      that have nothing to do with how the code is written.
 *
 * A roofer orders material from these numbers. Nothing downstream checks
 * them, so this is where it happens.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate } from '../src/index.ts';
import { measureRoof } from '../src/roof-measures.ts';
import { signedArea, type Point } from '../src/geom2d.ts';

const rad = (deg: number): number => (deg * Math.PI) / 180;

/** Relative comparison: a 180 000 m² roof cannot be held to an absolute 1e-9. */
const same = (got: number, want: number, what: string, tol = 1e-9): void =>
  assert.ok(
    Math.abs(got - want) <= tol * Math.max(1, Math.abs(want)),
    `${what}: got ${got}, expected ${want} (difference ${Math.abs(got - want)})`,
  );

const RECT = (L: number, W: number): Point[] => [
  [0, 0],
  [L, 0],
  [L, W],
  [0, W],
];

const SHAPES: Record<string, Point[]> = {
  rectangle: RECT(12, 8),
  L: [[0, 0], [12, 0], [12, 6], [6, 6], [6, 10], [0, 10]],
  U: [[0, 0], [14, 0], [14, 10], [10, 10], [10, 4], [4, 4], [4, 10], [0, 10]],
  T: [[0, 0], [15, 0], [15, 5], [10, 5], [10, 12], [5, 12], [5, 5], [0, 5]],
  cross: [
    [4, 0], [8, 0], [8, 4], [12, 4], [12, 8], [8, 8],
    [8, 12], [4, 12], [4, 8], [0, 8], [0, 4], [4, 4],
  ],
  triangle: [[0, 0], [14, 0], [7, 9]],
  pentagon: [[0, 0], [10, 0], [13, 7], [5, 12], [-3, 7]],
  sliver: RECT(40, 3),
};

/* ------------------------------------------------------- 1. arithmetic */

describe('a hip roof, against the formulas on paper', () => {
  const CASES: [number, number, number][] = [
    [12, 8, 35],
    [16, 10, 22],
    [20, 6, 45],
    [9, 9, 30],
    [30, 12, 60],
    [7, 5, 12],
  ];

  for (const [L, W, pitch] of CASES) {
    it(`${L} × ${W} m at ${pitch}°`, () => {
      const m = measureRoof(RECT(L, W), pitch);
      const cos = Math.cos(rad(pitch));
      const tan = Math.tan(rad(pitch));
      const short = Math.min(L, W);

      same(m.planAreaM2, L * W, 'plan area');
      same(m.totalAreaM2, (L * W) / cos, 'roof area');
      // Both slopes climb from their eave at the same rate, so they meet over
      // the middle and the ridge is as long as the difference of the sides.
      same(m.ridgeLengthM, Math.abs(L - W), 'ridge');
      // Each hip runs the diagonal of a (W/2 × W/2) square and climbs
      // (W/2)·tanθ over it.
      same(m.hipLengthM, 4 * (short / 2) * Math.sqrt(2 + tan * tan), 'hip length');
      assert.equal(m.hipCount, 4, 'four hips');
      same(m.eavesPerimeterM, 2 * (L + W), 'eave');
      same(m.apexHeightM, (short / 2) * tan, 'ridge height');
      assert.equal(m.valleyCount, 0, 'a rectangle has no valley');
      same(m.rakeLengthM, 0, 'and no rake');
    });
  }
});

describe('a gable roof, against the formulas on paper', () => {
  const CASES: [number, number, number][] = [
    [12, 8, 35],
    [16, 10, 22],
    [20, 6, 45],
    [24, 11, 55],
  ];

  for (const [L, W, pitch] of CASES) {
    it(`${L} × ${W} m at ${pitch}°`, () => {
      // Gables on the two short ends; the long sides stay eaves.
      const m = measureRoof(RECT(L, W), pitch, ['eave', 'gable', 'eave', 'gable']);
      const cos = Math.cos(rad(pitch));

      same(m.totalAreaM2, (L * W) / cos, 'roof area');
      // The ridge runs the whole length, because nothing cuts it short.
      same(m.ridgeLengthM, L, 'ridge');
      same(m.eavesPerimeterM, 2 * L, 'eave — the gable ends carry none');
      // Each gable's two rakes climb the half-width at the roof's pitch, and
      // there are two gables. `measureRoof` reports the total; the templates
      // report it split left and right, which is why the two are added below.
      same(m.rakeLengthM, (2 * W) / cos, 'rake');
      same(m.apexHeightM, (W / 2) * Math.tan(rad(pitch)), 'ridge height');
      assert.equal(m.hipCount, 0, 'a gable roof has no hips');
    });
  }
});

/* --------------------------------------------------------- 2. two paths */

describe('the templates and the skeleton, which share no code', () => {
  const CASES: [number, number, number][] = [
    [12, 8, 35],
    [16, 10, 22],
    [20, 6, 45],
    [14, 14, 30],
    [24, 9, 50],
    [8, 5, 15],
  ];

  for (const [L, W, pitch] of CASES) {
    it(`agree on a hip roof ${L} × ${W} at ${pitch}°`, () => {
      const formula = calculate({ type: 'hip', lengthM: L, widthM: W, pitchDeg: pitch });
      const drawn = measureRoof(RECT(L, W), pitch);

      same(drawn.totalAreaM2, formula.totalAreaM2, 'roof area', 1e-6);
      same(drawn.ridgeLengthM, formula.ridgeLengthM, 'ridge', 1e-6);
      same(drawn.hipLengthM, formula.hipLengthM, 'hip length', 1e-6);
      same(drawn.eavesPerimeterM, formula.eavesPerimeterM, 'eave', 1e-6);
      same(drawn.apexHeightM, formula.apexHeightM, 'ridge height', 1e-6);
    });

    it(`agree on a gable roof ${L} × ${W} at ${pitch}°`, () => {
      const formula = calculate({ type: 'gable', lengthM: L, widthM: W, pitchDeg: pitch });
      const drawn = measureRoof(RECT(L, W), pitch, ['eave', 'gable', 'eave', 'gable']);

      same(drawn.totalAreaM2, formula.totalAreaM2, 'roof area', 1e-6);
      same(drawn.ridgeLengthM, formula.ridgeLengthM, 'ridge', 1e-6);
      same(
        drawn.rakeLengthM,
        formula.rakeLeftM + formula.rakeRightM,
        'rake',
        1e-6,
      );
      same(drawn.eavesPerimeterM, formula.eavesPerimeterM, 'eave', 1e-6);
    });

    it(`agree on a pyramid ${L} × ${L} at ${pitch}°`, () => {
      const formula = calculate({ type: 'pyramid', lengthM: L, widthM: L, pitchDeg: pitch });
      const drawn = measureRoof(RECT(L, L), pitch);

      same(drawn.totalAreaM2, formula.totalAreaM2, 'roof area', 1e-6);
      same(drawn.hipLengthM, formula.hipLengthM, 'hip length', 1e-6);
      same(drawn.apexHeightM, formula.apexHeightM, 'ridge height', 1e-6);
    });
  }
});

/* ------------------------------------------------------ 3. conservation */

describe('every square metre of ground is under exactly one face', () => {
  /*
   * The check that catches a face decomposition with a gap or an overlap in
   * it — which is precisely how a wrong area would arise without anything
   * else noticing. Both are invisible in the total unless it is compared
   * against the footprint the faces came from.
   */
  for (const [name, poly] of Object.entries(SHAPES)) {
    for (const pitch of [20, 35, 60]) {
      it(`${name} at ${pitch}°`, () => {
        const m = measureRoof(poly, pitch);
        const footprint = Math.abs(signedArea(poly));

        const fromOutlines = m.faces.reduce(
          (s, f) => s + Math.abs(signedArea(f.outline)),
          0,
        );
        same(fromOutlines, footprint, 'face outlines cover the plan', 1e-9);

        const fromPlanArea = m.faces.reduce((s, f) => s + f.planAreaM2, 0);
        same(fromPlanArea, footprint, 'face plan areas cover the plan', 1e-9);

        same(m.planAreaM2, footprint, 'the reported plan area', 1e-9);

        const sloped = m.faces.reduce((s, f) => s + f.areaM2, 0);
        same(sloped, m.totalAreaM2, 'faces add up to the total', 1e-9);

        // With one pitch throughout, the whole roof is the plan over cos.
        same(m.totalAreaM2, footprint / Math.cos(rad(pitch)), 'plan ÷ cos', 1e-9);
      });
    }
  }
});

describe('conservation still holds when the pitch varies by edge', () => {
  const SETS: number[][] = [
    [60, 35, 35, 35],
    [50, 20, 70, 30],
    [45, 45, 45, 45],
    [10, 80, 10, 80],
  ];

  for (const pitches of SETS) {
    it(`[${pitches.join(', ')}]`, () => {
      const poly = RECT(12, 8);
      const m = measureRoof(
        poly,
        35,
        undefined,
        [],
        poly.map((_, i) => ({ pitchDeg: pitches[i] })),
      );

      same(
        m.faces.reduce((s, f) => s + f.planAreaM2, 0),
        Math.abs(signedArea(poly)),
        'the faces still cover the plan exactly',
        1e-9,
      );
      // Each face over its own cosine — the general form of plan ÷ cos.
      same(
        m.totalAreaM2,
        m.faces.reduce((s, f) => s + f.planAreaM2 / Math.cos(rad(f.pitchDeg)), 0),
        'each face over its own pitch',
        1e-9,
      );
    });
  }

  it('a uniform pitch given per edge equals the same pitch given once', () => {
    // The weighted skeleton is a different algorithm; where the two overlap
    // they have to give the same roof.
    const poly = SHAPES.L;
    for (const pitch of [22, 35, 55]) {
      const plain = measureRoof(poly, pitch);
      const weighted = measureRoof(
        poly,
        pitch,
        undefined,
        [],
        poly.map(() => ({ pitchDeg: pitch })),
      );
      same(weighted.totalAreaM2, plain.totalAreaM2, `area at ${pitch}°`, 1e-6);
      same(weighted.ridgeLengthM, plain.ridgeLengthM, `ridge at ${pitch}°`, 1e-6);
      same(weighted.apexHeightM, plain.apexHeightM, `height at ${pitch}°`, 1e-6);
    }
  });
});

describe('a courtyard is subtracted, not ignored', () => {
  for (const pitch of [25, 40, 55]) {
    it(`at ${pitch}°`, () => {
      const outer = RECT(20, 14);
      const hole: Point[] = [[6, 5], [6, 9], [12, 9], [12, 5]];
      const m = measureRoof(outer, pitch, undefined, [hole]);
      const net = Math.abs(signedArea(outer)) - Math.abs(signedArea(hole));

      same(m.planAreaM2, net, 'plan area is the ring', 1e-9);
      same(m.totalAreaM2, net / Math.cos(rad(pitch)), 'roof area is the ring ÷ cos', 1e-9);
    });
  }
});

describe('a dormer adds exactly what it adds', () => {
  const host = RECT(14, 10);

  for (const dormerPitch of [30, 45, 60]) {
    it(`at ${dormerPitch}° on a 35° roof`, () => {
      const dormer = {
        kind: 'gable' as const,
        faceIndex: 0,
        alongM: 4,
        widthM: 2.5,
        depthM: 1.8,
        pitchDeg: dormerPitch,
        frontHeightM: 1,
      };
      const plain = measureRoof(host, 35);
      const withOne = measureRoof(host, 35, undefined, [], undefined, [dormer]);
      const totals = withOne.dormers;
      assert.ok(totals, 'the dormer was counted');

      same(
        totals.netAreaM2,
        totals.addedAreaM2 - totals.removedAreaM2,
        'net is what was added less what was replaced',
        1e-9,
      );
      same(
        withOne.totalAreaM2,
        plain.totalAreaM2 + totals.netAreaM2,
        'and that is the difference the roof shows',
        1e-9,
      );
    });
  }
});

/* ---------------------------------------------------------- 4. symmetry */

describe('the answer does not depend on where or how big', () => {
  const base = SHAPES.L;
  const reference = measureRoof(base, 35);

  for (const k of [0.25, 2, 10, 100]) {
    it(`scaled by ${k}: areas by k², lengths by k`, () => {
      const m = measureRoof(base.map(([x, y]) => [x * k, y * k] as Point), 35);
      same(m.totalAreaM2, reference.totalAreaM2 * k * k, 'roof area');
      same(m.planAreaM2, reference.planAreaM2 * k * k, 'plan area');
      same(m.ridgeLengthM, reference.ridgeLengthM * k, 'ridge');
      same(m.hipLengthM, reference.hipLengthM * k, 'hip');
      same(m.valleyLengthM, reference.valleyLengthM * k, 'valley');
      same(m.eavesPerimeterM, reference.eavesPerimeterM * k, 'eave');
      same(m.apexHeightM, reference.apexHeightM * k, 'height');
    });
  }

  for (const deg of [7, 30, 90, 137, 180, 270]) {
    it(`rotated by ${deg}°: nothing changes`, () => {
      const a = rad(deg);
      const m = measureRoof(
        base.map(([x, y]) => [
          x * Math.cos(a) - y * Math.sin(a),
          x * Math.sin(a) + y * Math.cos(a),
        ] as Point),
        35,
      );
      same(m.totalAreaM2, reference.totalAreaM2, 'roof area');
      same(m.ridgeLengthM, reference.ridgeLengthM, 'ridge');
      same(m.hipLengthM, reference.hipLengthM, 'hip');
      same(m.valleyLengthM, reference.valleyLengthM, 'valley');
      same(m.apexHeightM, reference.apexHeightM, 'height');
      assert.equal(m.hipCount, reference.hipCount, 'hip count');
      assert.equal(m.valleyCount, reference.valleyCount, 'valley count');
    });
  }

  it('moved a long way from the origin: nothing changes', () => {
    // Survey coordinates run into the millions, and everything here works on
    // differences — but only if it really does.
    for (const shift of [1_000, 1e6]) {
      const m = measureRoof(base.map(([x, y]) => [x + shift, y + shift] as Point), 35);
      same(m.totalAreaM2, reference.totalAreaM2, `area at +${shift}`, 1e-6);
      same(m.hipLengthM, reference.hipLengthM, `hip at +${shift}`, 1e-6);
    }
  });

  it('mirrored: a roof and its reflection carry the same material', () => {
    const mirrored = base.map(([x, y]) => [-x, y] as Point);
    const m = measureRoof(mirrored, 35);
    same(m.totalAreaM2, reference.totalAreaM2, 'roof area');
    same(m.hipLengthM, reference.hipLengthM, 'hip');
    same(m.valleyLengthM, reference.valleyLengthM, 'valley');
  });
});

describe('quantities move the way they physically must', () => {
  it('a steeper roof is a bigger roof, at every shape', () => {
    for (const [name, poly] of Object.entries(SHAPES)) {
      let previous = 0;
      for (const pitch of [5, 15, 30, 45, 60, 75]) {
        const area = measureRoof(poly, pitch).totalAreaM2;
        assert.ok(area > previous, `${name}: ${pitch}° gave ${area} after ${previous}`);
        previous = area;
      }
    }
  });

  it('the plan area does not care about the pitch', () => {
    for (const [name, poly] of Object.entries(SHAPES)) {
      const flat = measureRoof(poly, 1).planAreaM2;
      for (const pitch of [30, 60, 85]) {
        same(measureRoof(poly, pitch).planAreaM2, flat, `${name} at ${pitch}°`);
      }
    }
  });

  it('the eave is the perimeter, whenever every edge is an eave', () => {
    for (const [name, poly] of Object.entries(SHAPES)) {
      let perimeter = 0;
      for (let i = 0; i < poly.length; i++) {
        const a = poly[i];
        const b = poly[(i + 1) % poly.length];
        perimeter += Math.hypot(b[0] - a[0], b[1] - a[1]);
      }
      same(measureRoof(poly, 35).eavesPerimeterM, perimeter, `${name}`);
    }
  });

  it('a roof is never smaller than the ground it covers', () => {
    for (const [name, poly] of Object.entries(SHAPES)) {
      for (const pitch of [1, 35, 89]) {
        const m = measureRoof(poly, pitch);
        assert.ok(
          m.totalAreaM2 >= m.planAreaM2 - 1e-9,
          `${name} at ${pitch}°: ${m.totalAreaM2} < ${m.planAreaM2}`,
        );
      }
    }
  });
});
