/* Gables — folding the skeleton over a gable edge.
 *
 * Over an eave edge the roof slopes down. Over a GABLE edge a vertical wall
 * rises instead and the roof ends on top of it. Geometrically that means the
 * apex of the triangular face over that edge moves perpendicularly ONTO it:
 * the face disappears and its area is taken over by the two neighbours.
 *
 * The slanted edges this creates (from both gable corners to the moved apex)
 * are RAKE edges — that is where verge tiles and barge boards go.
 *
 * Only an edge whose face is triangular can be folded, i.e. the end of a
 * wing. In the middle of a long wall a gable makes no sense and is rejected.
 */

import { dot, sub, type Point } from './geom2d.ts';
import type { EdgeType } from './footprint.ts';
import type { RoofFace } from './roof-faces.ts';
import type { SkeletonGraph } from './straight-skeleton.ts';

export class GableNotSupportedError extends Error {}

export type FoldedSkeleton = {
  skeleton: SkeletonGraph;
  /** Indices of footprint edges folded into a gable. */
  gableEdges: number[];
  /**
   * Where the apex moved for each gable edge. The boundary edge splits at
   * that point into two rake edges — which is why it is not a skeleton arc.
   */
  splitPoints: Map<number, Point>;
};

const keyOf = (p: Point): string => `${p[0].toFixed(6)},${p[1].toFixed(6)}`;
const pairKey = (a: Point, b: Point): string => {
  const ka = keyOf(a);
  const kb = keyOf(b);
  return ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
};

/** Foot of the perpendicular from point p onto the line a–b. */
function perpFoot(p: Point, a: Point, b: Point): Point {
  const ab = sub(b, a);
  const len2 = dot(ab, ab);
  if (len2 < 1e-18) return [a[0], a[1]];
  const t = dot(sub(p, a), ab) / len2;
  return [a[0] + t * ab[0], a[1] + t * ab[1]];
}

/**
 * Folds every edge marked as a gable.
 *
 * @throws GableNotSupportedError when the edge is not the end of a wing
 */
export function foldGables(
  polygon: readonly Point[],
  edgeTypes: readonly EdgeType[],
  skeleton: SkeletonGraph,
  faces: readonly RoofFace[],
): FoldedSkeleton {
  const n = polygon.length;
  const gableEdges: number[] = [];
  for (let i = 0; i < n; i++) if (edgeTypes[i] === 'gable') gableEdges.push(i);

  if (gableEdges.length === 0) {
    return { skeleton, gableEdges: [], splitPoints: new Map() };
  }

  // Apex → where it moves. One apex may belong to several gables: on a square
  // the hipped skeleton is a single point where all four faces converge.
  const remap = new Map<string, Point[]>();
  const apexOfEdge = new Map<number, string>();
  const splitPoints = new Map<number, Point>();
  const movedT = new Map<string, number>();
  const apexT = new Map<string, number>();

  for (const i of gableEdges) {
    const a = polygon[i];
    const b = polygon[(i + 1) % n];
    const face = faces.find((f) => f.edgeIndex === i);

    if (!face) {
      throw new GableNotSupportedError(
        `There is no roof face over edge ${i}, so it cannot become a gable.`,
      );
    }
    if (face.outline.length !== 3) {
      throw new GableNotSupportedError(
        `A gable is not possible here — the face over edge ${i} has ` +
          `${face.outline.length} vertices, and gables are only supported at ` +
          'the end of a wing (a triangular face).',
      );
    }

    const ka = keyOf(a);
    const kb = keyOf(b);
    const apex = face.outline.find((p) => keyOf(p) !== ka && keyOf(p) !== kb);
    if (!apex) {
      throw new GableNotSupportedError(`Could not read the face over edge ${i}.`);
    }

    const apexKey = keyOf(apex);
    const m = perpFoot(apex, a, b);

    const group = remap.get(apexKey) ?? [];
    if (group.length >= 2) {
      throw new GableNotSupportedError(
        'More than two gables converge on one apex — that shape is not supported yet.',
      );
    }
    group.push(m);
    remap.set(apexKey, group);
    apexOfEdge.set(i, apexKey);

    // The apex keeps its height — a gable is vertical, the ridge does not drop.
    const nodeT = skeleton.nodes.find((nd) => keyOf([nd.x, nd.y]) === apexKey);
    apexT.set(apexKey, nodeT?.t ?? 0);
    movedT.set(keyOf(m), nodeT?.t ?? 0);

    splitPoints.set(i, m);
  }

  /** Where a point moves; for a shared apex the nearer target wins. */
  const moveToward = (p: Point, toward: Point): Point => {
    const targets = remap.get(keyOf(p));
    if (!targets) return p;
    if (targets.length === 1) return targets[0];
    let best = targets[0];
    let bestD = Infinity;
    for (const t of targets) {
      const d = (t[0] - toward[0]) ** 2 + (t[1] - toward[1]) ** 2;
      if (d < bestD) {
        bestD = d;
        best = t;
      }
    }
    return best;
  };

  const folded: SkeletonGraph = { nodes: [], arcs: [] };
  for (const nd of skeleton.nodes) {
    const targets = remap.get(keyOf([nd.x, nd.y]));
    if (!targets) {
      folded.nodes.push(nd);
      continue;
    }
    // A shared apex splits into as many nodes as there are gables meeting there.
    for (const t of targets) {
      folded.nodes.push({ x: t[0], y: t[1], t: movedT.get(keyOf(t)) ?? nd.t });
    }
  }

  // Arcs that end up lying ON the gable edge after folding are dropped from
  // the skeleton — they became rake edges, i.e. part of the footprint
  // boundary. Left in, they would overlay the boundary edge twice and break
  // face tracing.
  const onGableEdge = (a: Point, b: Point): boolean => {
    for (const [i, m] of splitPoints) {
      const p0 = polygon[i];
      const p1 = polygon[(i + 1) % n];
      const km = keyOf(m);
      const ends = new Set([keyOf(p0), keyOf(p1), km]);
      if (ends.has(keyOf(a)) && ends.has(keyOf(b)) &&
          (keyOf(a) === km || keyOf(b) === km)) {
        return true;
      }
    }
    return false;
  };

  const seen = new Set<string>();

  // A shared apex split into two — a ridge appears between them. On a square
  // with gables at both ends this is exactly the ridge the hipped variant
  // does not have.
  for (const targets of remap.values()) {
    if (targets.length !== 2) continue;
    const [m1, m2] = targets;
    if (Math.abs(m1[0] - m2[0]) < 1e-9 && Math.abs(m1[1] - m2[1]) < 1e-9) continue;
    const k = pairKey(m1, m2);
    if (seen.has(k)) continue;
    seen.add(k);
    folded.arcs.push({ a: m1, b: m2 });
  }

  for (const arc of skeleton.arcs) {
    const a = moveToward(arc.a, arc.b);
    const b = moveToward(arc.b, arc.a);
    // An arc that collapsed to a point during folding ceases to exist.
    if (Math.abs(a[0] - b[0]) < 1e-9 && Math.abs(a[1] - b[1]) < 1e-9) continue;
    if (onGableEdge(a, b)) continue;
    const k = pairKey(a, b);
    if (seen.has(k)) continue;
    seen.add(k);
    folded.arcs.push({ a, b });
  }

  return { skeleton: folded, gableEdges, splitPoints };
}
