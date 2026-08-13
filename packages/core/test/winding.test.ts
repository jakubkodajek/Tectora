/* The direction the outline was drawn in must not change the roof.
 *
 * The editor appends points exactly as they are clicked and never normalises
 * the winding, so half of all footprints arrive clockwise. `measureRoof` turns
 * those round before skeletonizing — and used to leave the edge types and the
 * per-edge pitches on their old indices while doing it, which quietly moved
 * every gable and every steepened side to a different wall. Nothing threw: the
 * roof was still self-consistent, just not the one that was drawn.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { measureRoof } from '../src/roof-measures.ts';
import { realignForReverse, reversedEdgeIndex } from '../src/footprint.ts';
import type { Point } from '../src/geom2d.ts';

const RECT: Point[] = [[0, 0], [12, 0], [12, 8], [0, 8]];
const L: Point[] = [[0, 0], [12, 0], [12, 6], [6, 6], [6, 10], [0, 10]];

/** Same physical edge, seen from the other traversal. */
const mirrored = (n: number, i: number): number => reversedEdgeIndex(n, i);

describe('the permutation itself', () => {
  it('sends every edge to the segment it actually is', () => {
    // Edge j of the reversed ring is original edge n-2-j, walked backwards.
    const types = ['a', 'b', 'c', 'd', 'e'];
    assert.deepEqual(realignForReverse(types), ['d', 'c', 'b', 'a', 'e']);
  });

  it('is its own inverse, which is what makes it safe to apply once', () => {
    for (const n of [3, 4, 5, 8, 13]) {
      for (let i = 0; i < n; i++) {
        assert.equal(mirrored(n, mirrored(n, i)), i, `n=${n} i=${i}`);
      }
    }
  });
});

describe('a footprint drawn the other way round', () => {
  const bothWays = (
    pts: Point[],
    edge: number,
    build: (n: number, at: number) => { types?: string[]; perEdge?: { pitchDeg: number }[] },
  ) => {
    const n = pts.length;
    const cw = [...pts].reverse() as Point[];
    const a = build(n, edge);
    const b = build(n, mirrored(n, edge));
    const run = (p: Point[], x: ReturnType<typeof build>) =>
      measureRoof(
        p,
        35,
        x.types as never,
        [],
        x.perEdge as never,
      );
    return [run(pts, a), run(cw, b)] as const;
  };

  it('gives the same area when one side is steepened', () => {
    const [a, b] = bothWays(L, 0, (n, at) => ({
      perEdge: Array.from({ length: n }, (_, i) => ({ pitchDeg: i === at ? 60 : 35 })),
    }));
    assert.ok(
      Math.abs(a.totalAreaM2 - b.totalAreaM2) < 1e-9,
      `area ${a.totalAreaM2} vs ${b.totalAreaM2}`,
    );
    assert.ok(
      Math.abs(a.apexHeightM - b.apexHeightM) < 1e-9,
      `ridge height ${a.apexHeightM} vs ${b.apexHeightM}`,
    );
  });

  it('puts the gable on the same wall', () => {
    const [a, b] = bothWays(RECT, 1, (n, at) => ({
      types: Array.from({ length: n }, (_, i) => (i === at ? 'gable' : 'eave')),
    }));
    assert.ok(Math.abs(a.totalAreaM2 - b.totalAreaM2) < 1e-9);
    assert.ok(Math.abs(a.rakeLengthM - b.rakeLengthM) < 1e-9, 'rake length');
    assert.ok(a.rakeLengthM > 0, 'there is a gable at all');
  });

  it('refuses an impossible gable from either direction', () => {
    // Edge 0 of the L is the long south wall: its face has four vertices, so
    // it cannot be a gable. The refusal must not depend on which way round
    // the outline was drawn.
    const refuses = (pts: Point[], at: number): boolean => {
      const types = Array.from({ length: pts.length }, (_, i) =>
        i === at ? 'gable' : 'eave',
      );
      try {
        measureRoof(pts, 35, types as never);
        return false;
      } catch {
        return true;
      }
    };
    assert.equal(refuses(L, 0), true);
    assert.equal(refuses([...L].reverse() as Point[], mirrored(L.length, 0)), true);
  });
});
