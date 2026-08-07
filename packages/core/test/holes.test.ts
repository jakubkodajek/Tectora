/* Holes in the footprint — an inner courtyard, atrium or light well.
 *
 * For a rectangular courtyard the reference values can be worked out on
 * paper, so this test needs no implementation as a model.
 *
 * A 20 × 20 square with an 8 × 8 hole in the middle: the material is a 6 m
 * wide frame. The wavefront runs inward from the outline and outward from the
 * hole; they meet halfway, i.e. 3 m from each — the skeleton is a square ring
 * (3,3)–(17,17) with t = 3.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { measureRoof } from '../src/roof-measures.ts';
import { skeletonize } from '../src/straight-skeleton.ts';
import type { Point } from '../src/geom2d.ts';

const TOL = 0.001; // 0,1 %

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

const OUTER: Point[] = [[0, 0], [20, 0], [20, 20], [0, 20]];
const HOLE: Point[] = [[6, 6], [14, 6], [14, 14], [6, 14]];

describe('skeleton with a hole', () => {
  const sg = skeletonize(OUTER, [HOLE]);

  it('forms a ring of four nodes', () => {
    assert.equal(sg.nodes.length, 4);
  });

  it('the nodes sit halfway between the outline and the hole', () => {
    for (const [x, y] of [[3, 3], [17, 3], [17, 17], [3, 17]]) {
      const hit = sg.nodes.find(
        (n) => Math.abs(n.x - x) < 1e-6 && Math.abs(n.y - y) < 1e-6,
      );
      assert.ok(hit, `missing node [${x}, ${y}]`);
      near(hit.t, 3, `offset height of node [${x}, ${y}]`);
    }
  });

  it('has one arc more than a tree — a hole adds a cycle', () => {
    // 4 nodes + 8 corners = 12 points; a tree would have 11 arcs, with a hole 12.
    assert.equal(sg.arcs.length, 12);
  });
});

describe('quantities of a roof with a courtyard', () => {
  const pitch = 35;
  const m = measureRoof(OUTER, pitch, undefined, [HOLE]);
  const cos = Math.cos((pitch * Math.PI) / 180);

  it('the footprint is the outline minus the hole', () => {
    near(m.planAreaM2, 400 - 64, 'footprint');
  });

  it('the area is the footprint divided by cos(pitch)', () => {
    near(m.totalAreaM2, 336 / cos, 'area');
  });

  it('the ridge runs around the whole courtyard', () => {
    // A 14 × 14 ring → 56 m perimeter, all of it horizontal.
    near(m.ridgeLengthM, 56, 'ridge');
  });

  it('the eave is the perimeter of both outline and hole — water runs into the courtyard too', () => {
    near(m.eavesPerimeterM, 80 + 32, 'eave');
  });

  it('outline corners give hips, hole corners give valleys', () => {
    assert.equal(m.hipCount, 4, 'hips');
    assert.equal(m.valleyCount, 4, 'valleys');
    // Both kinds of rafter are symmetric here, so equally long.
    near(m.valleyLengthM, m.hipLengthM, 'hip and valley lengths');
  });

  it('every edge has its own roof face', () => {
    assert.equal(m.faces.length, 8, '4 outer + 4 around the courtyard');
  });

  it('ridge height matches the distance from the eave', () => {
    near(m.apexHeightM, 3 * Math.tan((pitch * Math.PI) / 180), 'height');
  });
});

describe('off-centre courtyard', () => {
  // An asymmetric case — anything relying on symmetry would break here.
  const outer: Point[] = [[0, 0], [24, 0], [24, 14], [0, 14]];
  const hole: Point[] = [[4, 4], [12, 4], [12, 10], [4, 10]];

  it('computes and the area checks out', () => {
    for (const pitch of [20, 35, 55]) {
      const m = measureRoof(outer, pitch, undefined, [hole]);
      const cos = Math.cos((pitch * Math.PI) / 180);
      near(m.planAreaM2, 24 * 14 - 8 * 6, 'footprint');
      near(m.totalAreaM2, (24 * 14 - 8 * 6) / cos, 'area');
      assert.equal(m.hipCount, 4);
      assert.equal(m.valleyCount, 4);
    }
  });
});

describe('two holes', () => {
  const outer: Point[] = [[0, 0], [40, 0], [40, 20], [0, 20]];
  const h1: Point[] = [[5, 6], [13, 6], [13, 14], [5, 14]];
  const h2: Point[] = [[27, 6], [35, 6], [35, 14], [27, 14]];

  it('both are taken into account', () => {
    const m = measureRoof(outer, 30, undefined, [h1, h2]);
    near(m.planAreaM2, 800 - 64 - 64, 'footprint');
    near(m.eavesPerimeterM, 120 + 32 + 32, 'eave');
    assert.equal(m.valleyCount, 8, 'four corners per hole');
  });
});
