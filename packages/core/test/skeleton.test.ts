/* Straight skeleton — correctness.
 *
 * The reference is NOT some third-party implementation. Both that were
 * available in the desktop version got non-convex shapes wrong:
 *
 *   - `core/straight_skeleton.py` (in-house): on a U shape it returns node
 *     (2.593, 2.593), which is only 1.407 from edge x=4 — yet it should be
 *     equidistant from all three edges.
 *   - `core/_vendor/polyskel.py` (production): on a ⊢ shape it returns node
 *     (2.25, 9.00) instead of (2.25, 8.11).
 *
 * The tests therefore rest on the DEFINITION of the straight skeleton and on
 * hand-computed values, not on agreement with foreign code.
 */
import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { skeletonize, RoofGenerationError } from '../src/straight-skeleton.ts';
import { checkSkeleton } from '../src/skeleton-check.ts';
import type { Point } from '../src/geom2d.ts';

const TOL = 1e-4;

const hasNode = (
  sg: { nodes: { x: number; y: number; t: number }[] },
  x: number,
  y: number,
  t: number,
): boolean =>
  sg.nodes.some(
    (n) => Math.abs(n.x - x) < TOL && Math.abs(n.y - y) < TOL && Math.abs(n.t - t) < TOL,
  );

const SHAPES: Record<string, Point[]> = {
  rectangle: [[0, 0], [12, 0], [12, 8], [0, 8]],
  square: [[0, 0], [8, 0], [8, 8], [0, 8]],
  pentagon: [[0, 0], [10, 0], [12, 6], [5, 10], [-2, 6]],
  L: [[0, 0], [14, 0], [14, 6], [7, 6], [7, 11], [0, 11]],
  T: [[0, 0], [15, 0], [15, 5], [10, 5], [10, 12], [5, 12], [5, 5], [0, 5]],
  U: [[0, 0], [16, 0], [16, 10], [12, 10], [12, 4], [4, 4], [4, 10], [0, 10]],
  '⊢': [[0, 0], [4.5, 0], [4.5, 6.75], [24.74, 6.75], [24.74, 9.47], [4.5, 9.47], [4.5, 18.32], [0, 18.32]],
  cross: [[4, 0], [8, 0], [8, 4], [12, 4], [12, 8], [8, 8], [8, 12], [4, 12], [4, 8], [0, 8], [0, 4], [4, 4]],
};

describe('satisfies the straight-skeleton definition', () => {
  for (const [name, poly] of Object.entries(SHAPES)) {
    it(name, () => {
      const violations = checkSkeleton(skeletonize(poly), poly, 1e-5);
      assert.deepEqual(
        violations.map((v) => `${v.rule}: ${v.detail}`),
        [],
      );
    });
  }
});

describe('hand-verified values', () => {
  it('a 12 × 8 rectangle has its ridge on the axis at height 4', () => {
    const sg = skeletonize(SHAPES['rectangle']);
    assert.equal(sg.nodes.length, 2);
    assert.ok(hasNode(sg, 4, 4, 4));
    assert.ok(hasNode(sg, 8, 4, 4));
  });

  it('an 8 × 8 square has a single apex in the middle', () => {
    const sg = skeletonize(SHAPES['square']);
    assert.equal(sg.nodes.length, 1);
    assert.ok(hasNode(sg, 4, 4, 4));
  });

  it('U shape: the node in an arm is equidistant from all three edges', () => {
    // The left arm is the strip x ∈ [0, 4]; the only point equidistant from
    // x=0, x=4 and y=0 is (2, 2). The in-house Python implementation returned
    // (2.593, 2.593), i.e. only 1.407 from x=4.
    const sg = skeletonize(SHAPES['U']);
    assert.ok(hasNode(sg, 2, 2, 2), 'missing node (2, 2) with t = 2');
    assert.ok(hasNode(sg, 14, 2, 2), 'missing node (14, 2) with t = 2');
  });

  it('⊢ shape: the arm ridge ends on the strip axis', () => {
    // Valleys from both reflex vertices meet at (3.14, 8.11) at time 1.36.
    // From there the vertex slides between two collinear edges x = 4.5 to the
    // left at speed 1 and reaches the strip axis (x = 2.25) at time 2.25.
    // Polyskel returns (2.25, 9.00) here — off by 0.89 m.
    const sg = skeletonize(SHAPES['⊢']);
    assert.ok(hasNode(sg, 3.14, 8.11, 1.36), 'missing valley meeting point');
    assert.ok(hasNode(sg, 2.25, 8.11, 2.25), 'missing ridge end on the strip axis');
    assert.ok(!hasNode(sg, 2.25, 9.0, 2.25), 'node in the wrong place (polyskel bug)');
  });

  it('T shape: the ridge of the bottom strip has three nodes', () => {
    const sg = skeletonize(SHAPES['T']);
    assert.ok(hasNode(sg, 2.5, 2.5, 2.5), 'missing left hip');
    assert.ok(hasNode(sg, 12.5, 2.5, 2.5), 'missing right hip');
    assert.ok(hasNode(sg, 7.5, 2.5, 2.5), 'missing stem junction');
    assert.ok(hasNode(sg, 7.5, 9.5, 2.5), 'missing stem apex');
  });

  it('a cross has its apex in the middle', () => {
    const sg = skeletonize(SHAPES['cross']);
    assert.ok(hasNode(sg, 6, 6, 2));
  });
});

describe('vlastnosti', () => {
  it('is deterministic', () => {
    for (const poly of Object.values(SHAPES)) {
      assert.deepEqual(skeletonize(poly), skeletonize(poly));
    }
  });

  it('does not depend on the winding direction', () => {
    const cw = [...SHAPES['L']].reverse();
    const a = skeletonize(SHAPES['L']);
    const b = skeletonize(cw);
    assert.equal(a.nodes.length, b.nodes.length);
    for (const n of a.nodes) assert.ok(hasNode(b, n.x, n.y, n.t));
  });

  it('does not depend on translation', () => {
    const moved = SHAPES['T'].map(([x, y]) => [x + 137.5, y - 42.25] as Point);
    const a = skeletonize(SHAPES['T']);
    const b = skeletonize(moved);
    assert.equal(a.nodes.length, b.nodes.length);
    for (const n of a.nodes) assert.ok(hasNode(b, n.x + 137.5, n.y - 42.25, n.t));
  });

  it('rejects a polygon with fewer than three vertices', () => {
    assert.throws(() => skeletonize([[0, 0], [1, 1]]), RoofGenerationError);
  });

  it('rejects a zero-length edge', () => {
    assert.throws(
      () => skeletonize([[0, 0], [0, 0], [4, 0], [4, 4]]),
      RoofGenerationError,
    );
  });
});

describe('sebekontrola', () => {
  it('on an uncomputable shape it errors instead of returning a wrong number', () => {
    // A thin rotated zigzag from the generator that the simulation cannot do.
    // What matters is that the engine KNOWS it — see ENGINE.md §3.4.
    const zigzag: Point[] = [
      [3.5104, 5.7654], [4.8365, 7.9435], [0.9502, 10.3097], [4.0705, 15.4345],
      [2.0035, 16.693], [-1.1168, 11.5682], [-3.2863, 12.8891], [-4.6125, 10.7111],
      [-2.443, 9.3902], [-5.9533, 3.6248], [-3.8863, 2.3662], [-0.376, 8.1316],
    ];
    assert.throws(() => skeletonize(zigzag), RoofGenerationError);
  });
});
