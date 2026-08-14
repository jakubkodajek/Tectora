/* The inputs nobody designs for.
 *
 * The engine's contract is narrow and worth stating: given a footprint it
 * accepts, every number it returns is right; given one it cannot handle, it
 * REFUSES and says why. What it must never do is return a plausible wrong
 * number, because a roofer orders material from these and nothing downstream
 * will notice.
 *
 * So each of these asserts one of two things — a specific correct answer, or
 * a refusal that explains itself. "Whatever it does today" is not an
 * assertion, and a test that pins that down is worse than no test.
 *
 * Several of these were written by poking at the engine and finding out it
 * was wrong. The duplicate-point one especially: a corner clicked twice used
 * to measure as half a roof.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { measureRoof } from '../src/roof-measures.ts';
import { summariseProject } from '../src/project-totals.ts';
import { calculateDesign } from '../src/design.ts';
import type { Point } from '../src/geom2d.ts';
import type { BuildingData } from '../src/project-data.ts';
import type { Dormer } from '../src/dormer.ts';

const RECT = (w: number, h: number): Point[] => [
  [0, 0],
  [w, 0],
  [w, h],
  [0, h],
];

/** Runs the engine and reports which of the two contracts it honoured. */
function attempt(fn: () => { totalAreaM2: number }):
  | { ok: true; area: number }
  | { ok: false; why: string } {
  try {
    return { ok: true, area: fn().totalAreaM2 };
  } catch (e) {
    return { ok: false, why: (e as Error).message };
  }
}

const near = (got: number, want: number, tol = 1e-6, what = '') =>
  assert.ok(
    Math.abs(got - want) <= tol,
    `${what} expected ${want}, got ${got}`,
  );

/** A refusal has to be a sentence, not a shrug. */
const refusesWith = (r: ReturnType<typeof attempt>, needle: RegExp): void => {
  assert.equal(r.ok, false, 'expected a refusal');
  if (r.ok === false) {
    assert.ok(
      needle.test(r.why),
      `refusal should mention ${needle}, said: ${r.why}`,
    );
    assert.ok(r.why.length > 15, 'a refusal explains itself');
  }
};

describe('outlines the engine must refuse', () => {
  it('a point clicked twice', () => {
    // The editor's snap makes this easy, and it used to measure as HALF a
    // roof: both copies looked like a redundant collinear vertex, so the
    // corner vanished and a rectangle came back as a triangle.
    const r = attempt(() => measureRoof([[0, 0], [0, 0], [12, 0], [12, 8], [0, 8]], 35));
    refusesWith(r, /zero length/i);
  });

  it('an outline that crosses itself', () => {
    const r = attempt(() => measureRoof([[0, 0], [10, 10], [10, 0], [0, 10]], 35));
    assert.equal(r.ok, false);
  });

  it('points on one straight line', () => {
    const r = attempt(() => measureRoof([[0, 0], [5, 0], [10, 0]], 35));
    assert.equal(r.ok, false);
  });

  it('fewer than three points', () => {
    refusesWith(attempt(() => measureRoof([[0, 0], [10, 0]], 35)), /at least 3|three/i);
  });

  it('a pitch at or past vertical', () => {
    refusesWith(attempt(() => measureRoof(RECT(12, 8), 90)), /[Pp]itch/);
    refusesWith(attempt(() => measureRoof(RECT(12, 8), 0)), /[Pp]itch/);
  });

  it('more edge types than points', () => {
    refusesWith(
      attempt(() => measureRoof(RECT(12, 8), 35, ['eave', 'eave'])),
      /edge types/i,
    );
  });
});

describe('outlines that are awkward but honest', () => {
  it('a triangle is a roof', () => {
    const r = attempt(() => measureRoof([[0, 0], [10, 0], [5, 8]], 35));
    assert.equal(r.ok, true);
  });

  it('the shallowest and the steepest pitch both work', () => {
    const shallow = measureRoof(RECT(12, 8), 1);
    const steep = measureRoof(RECT(12, 8), 89);
    // 96 m² of plan, divided by cos — the one relationship that must hold at
    // any pitch, and the one that breaks first if degrees and radians mix.
    near(shallow.totalAreaM2, 96 / Math.cos((1 * Math.PI) / 180), 1e-4, 'at 1°');
    near(steep.totalAreaM2, 96 / Math.cos((89 * Math.PI) / 180), 1e-3, 'at 89°');
  });

  it('a roof measured in centimetres and one in hundreds of metres', () => {
    near(measureRoof(RECT(0.5, 0.4), 35).planAreaM2, 0.2, 1e-9, 'tiny');
    near(measureRoof(RECT(500, 300), 35).planAreaM2, 150_000, 1e-6, 'huge');
  });

  it('an extreme aspect ratio', () => {
    // A 200 × 1 m lean-to: the skeleton degenerates towards a line.
    const m = measureRoof(RECT(200, 1), 35);
    near(m.planAreaM2, 200, 1e-6, 'plan area');
    assert.ok(m.ridgeLengthM > 190, 'nearly all ridge');
  });

  it('coordinates a long way from the origin', () => {
    // Survey coordinates are often in the millions. Everything here works on
    // differences, so the answer must not move.
    const far: Point[] = [
      [1e6, 1e6],
      [1e6 + 12, 1e6],
      [1e6 + 12, 1e6 + 8],
      [1e6, 1e6 + 8],
    ];
    near(measureRoof(far, 35).totalAreaM2, measureRoof(RECT(12, 8), 35).totalAreaM2, 1e-6);
  });

  it('a redundant point down a wall changes nothing', () => {
    const plain = measureRoof(RECT(12, 8), 35);
    const extra = measureRoof([[0, 0], [6, 0], [12, 0], [12, 8], [0, 8]], 35);
    near(extra.totalAreaM2, plain.totalAreaM2, 1e-9, 'area');
    near(extra.hipLengthM, plain.hipLengthM, 1e-9, 'hip length');
    assert.equal(extra.hipCount, plain.hipCount);
  });

  it('L, U and cross plans all compute', () => {
    const shapes: [string, Point[]][] = [
      ['L', [[0, 0], [12, 0], [12, 6], [6, 6], [6, 10], [0, 10]]],
      ['U', [[0, 0], [14, 0], [14, 10], [10, 10], [10, 4], [4, 4], [4, 10], [0, 10]]],
      ['cross', [
        [4, 0], [8, 0], [8, 4], [12, 4], [12, 8], [8, 8],
        [8, 12], [4, 12], [4, 8], [0, 8], [0, 4], [4, 4],
      ]],
    ];
    for (const [name, pts] of shapes) {
      const r = attempt(() => measureRoof(pts, 35));
      assert.equal(r.ok, true, `${name} should compute`);
      if (r.ok) assert.ok(r.area > 0, `${name} has area`);
    }
  });

  it('a concave plan has valleys and a convex one does not', () => {
    const convex = measureRoof(RECT(12, 8), 35);
    const L = measureRoof([[0, 0], [12, 0], [12, 6], [6, 6], [6, 10], [0, 10]], 35);
    assert.equal(convex.valleyCount, 0, 'a rectangle has no valley');
    assert.ok(L.valleyCount > 0, 'an inside corner makes a valley');
  });
});

describe('numbers that must never come back', () => {
  const SHAPES: [string, Point[]][] = [
    ['rectangle', RECT(12, 8)],
    ['triangle', [[0, 0], [10, 0], [5, 8]]],
    ['L', [[0, 0], [12, 0], [12, 6], [6, 6], [6, 10], [0, 10]]],
    ['sliver', RECT(60, 2)],
    ['tiny', RECT(0.4, 0.3)],
  ];

  for (const [name, pts] of SHAPES) {
    for (const pitch of [1, 15, 35, 60, 89]) {
      it(`${name} at ${pitch}° is finite and non-negative`, () => {
        const m = measureRoof(pts, pitch);
        for (const [key, value] of Object.entries(m)) {
          if (typeof value !== 'number') continue;
          assert.ok(Number.isFinite(value), `${key} is ${value}`);
          assert.ok(value >= -1e-9, `${key} is negative: ${value}`);
        }
      });
    }
  }

  it('the roof is never smaller than the plan it covers', () => {
    for (const [name, pts] of SHAPES) {
      for (const pitch of [1, 35, 89]) {
        const m = measureRoof(pts, pitch);
        assert.ok(
          m.totalAreaM2 >= m.planAreaM2 - 1e-9,
          `${name} at ${pitch}°: ${m.totalAreaM2} < ${m.planAreaM2}`,
        );
      }
    }
  });

  it('a steeper roof is always a bigger roof', () => {
    for (const [name, pts] of SHAPES) {
      let previous = 0;
      for (const pitch of [5, 20, 35, 50, 70]) {
        const area = measureRoof(pts, pitch).totalAreaM2;
        assert.ok(area > previous, `${name}: ${pitch}° gave ${area} after ${previous}`);
        previous = area;
      }
    }
  });
});

describe('a project of buildings', () => {
  const at = (x: number, w = 10, h = 8): BuildingData => ({
    points: [[x, 0], [x + w, 0], [x + w, h], [x, h]],
    edgeTypes: ['eave', 'eave', 'eave', 'eave'],
    pitchDeg: 35,
    wallHeightM: 2.5,
    eaveHeightM: 0,
  });

  it('an empty project is zero, not an error', () => {
    const t = summariseProject([]);
    assert.equal(t.roofAreaM2, 0);
    assert.deepEqual(t.failed, []);
    assert.deepEqual(t.each, []);
  });

  it('every building broken still gives a total of zero', () => {
    const bad: BuildingData = {
      ...at(0),
      points: [[0, 0], [10, 10], [10, 0], [0, 10]],
    };
    const t = summariseProject([bad, bad]);
    assert.deepEqual(t.failed, [0, 1]);
    assert.equal(t.roofAreaM2, 0);
  });

  it('fifty buildings add up', () => {
    const many = Array.from({ length: 50 }, (_, i) => at(i * 20));
    const t = summariseProject(many);
    const one = measureRoof(at(0).points, 35).totalAreaM2;
    near(t.roofAreaM2, 50 * one, 1e-6, 'fifty separate roofs');
    assert.equal(t.occludedM2, 0, 'none of them overlap');
  });

  it('two buildings at the same height do not shade each other', () => {
    // Same eave height means they are one structure drawn twice, not one over
    // the other — the design pass says so and the total must not shrink.
    const a = at(0);
    const b = { ...at(5), eaveHeightM: 0 };
    const t = summariseProject([a, b]);
    assert.equal(t.occludedM2, 0);
  });

  it('a building entirely under a taller one loses all of its roof', () => {
    const tall: BuildingData = { ...at(0, 30, 20), eaveHeightM: 8 };
    const small: BuildingData = {
      ...at(0, 6, 5),
      points: [[5, 5], [11, 5], [11, 10], [5, 10]],
      eaveHeightM: 2,
    };
    const t = summariseProject([tall, small]);
    const alone = measureRoof(tall.points, 35).totalAreaM2;
    near(t.roofAreaM2, alone, 1e-6, 'only the tall roof counts');
    assert.ok(t.occludedM2 > 0, 'and the loss is reported');
  });

  it('the design refuses an empty set rather than returning zero', () => {
    assert.throws(() => calculateDesign([]));
  });
});

describe('dormers at their limits', () => {
  const host = RECT(14, 10);
  const d = (over: Partial<Dormer> = {}): Dormer => ({
    kind: 'gable',
    faceIndex: 0,
    alongM: 4,
    widthM: 2,
    depthM: 1.6,
    pitchDeg: 45,
    frontHeightM: 1,
    ...over,
  });

  it('one that does not fit on its face is refused', () => {
    // Far past the end of a 14 m eave.
    const r = attempt(() => measureRoof(host, 35, undefined, [], undefined, [d({ alongM: 20 })]));
    assert.equal(r.ok, false);
  });

  it('one on a face that does not exist is refused', () => {
    const r = attempt(() => measureRoof(host, 35, undefined, [], undefined, [d({ faceIndex: 99 })]));
    refusesWith(r, /face/i);
  });

  it('two in the same place are refused', () => {
    const r = attempt(() =>
      measureRoof(host, 35, undefined, [], undefined, [d(), d()]),
    );
    refusesWith(r, /overlap/i);
  });

  it('two side by side are fine', () => {
    const r = attempt(() =>
      measureRoof(host, 35, undefined, [], undefined, [d({ alongM: 2 }), d({ alongM: 8 })]),
    );
    assert.equal(r.ok, true);
  });

  it('a zero-width one is refused rather than counted as nothing', () => {
    const r = attempt(() => measureRoof(host, 35, undefined, [], undefined, [d({ widthM: 0 })]));
    assert.equal(r.ok, false);
  });

  it('every kind computes on the same face', () => {
    for (const kind of ['shed', 'gable', 'hip', 'half_hip', 'triangular'] as const) {
      const r = attempt(() =>
        measureRoof(host, 35, undefined, [], undefined, [d({ kind })]),
      );
      assert.equal(r.ok, true, `${kind} should compute`);
    }
  });
});
