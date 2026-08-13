/* Building footprint as a polygon with typed edges.
   Ported from src/tectora/core/footprint.py. */

import { EPS, cross, signedArea, type Point } from './geom2d.ts';

export type EdgeType = 'eave' | 'gable';

export type Footprint = {
  /** Vertices in counter-clockwise order (CCW). */
  readonly vertices: readonly Point[];
  /** Type of the edge between vertices[i] and vertices[i+1]. */
  readonly edgeTypes: readonly EdgeType[];
};

export class InvalidFootprintError extends Error {}

function segmentsIntersect(a: Point, b: Point, c: Point, d: Point): boolean {
  const orient = (p: Point, q: Point, r: Point): number => {
    const v = (q[1] - p[1]) * (r[0] - q[0]) - (q[0] - p[0]) * (r[1] - q[1]);
    return Math.abs(v) < 1e-12 ? 0 : v > 0 ? 1 : -1;
  };
  const o1 = orient(a, b, c);
  const o2 = orient(a, b, d);
  const o3 = orient(c, d, a);
  const o4 = orient(c, d, b);
  return o1 !== o2 && o3 !== o4;
}

/** Is the polygon free of self-intersections? */
export function isSimplePolygon(pts: readonly Point[]): boolean {
  const n = pts.length;
  for (let i = 0; i < n; i++) {
    for (let j = i + 1; j < n; j++) {
      if (j === i || (j + 1) % n === i || (i + 1) % n === j) continue;
      if (segmentsIntersect(pts[i], pts[(i + 1) % n], pts[j], pts[(j + 1) % n])) {
        return false;
      }
    }
  }
  return true;
}

/**
 * Drops vertices that lie (within tolerance) on the straight line between
 * their neighbours.
 *
 * Such a point does not change the outline, but it breaks corner counting in
 * the straight skeleton — a 180° angle is neither convex nor reflex, so the
 * structural check fails and the roof gets rejected. The merged edge keeps
 * the type of whichever vertex survived.
 */
export function dropCollinearVertices(
  vertices: readonly Point[],
  edgeTypes: readonly EdgeType[],
  tol = 1e-7,
): { vertices: Point[]; edgeTypes: EdgeType[] } {
  const n = vertices.length;
  if (n <= 3) return { vertices: [...vertices], edgeTypes: [...edgeTypes] };

  const keepV: Point[] = [];
  const keepE: EdgeType[] = [];
  for (let i = 0; i < n; i++) {
    const prev = vertices[(i - 1 + n) % n];
    const cur = vertices[i];
    const next = vertices[(i + 1) % n];
    const a: Point = [cur[0] - prev[0], cur[1] - prev[1]];
    const b: Point = [next[0] - cur[0], next[1] - cur[1]];
    const c = cross(a, b);
    const la = Math.hypot(a[0], a[1]);
    const lb = Math.hypot(b[0], b[1]);
    // Collinear or zero-length edge → drop the vertex.
    if (la <= tol || lb <= tol || Math.abs(c) <= tol * la * lb) continue;
    keepV.push(cur);
    keepE.push(edgeTypes[i] ?? 'eave');
  }
  if (keepV.length < 3) return { vertices: [...vertices], edgeTypes: [...edgeTypes] };
  return { vertices: keepV, edgeTypes: keepE };
}

/**
 * Where edge `j` of a reversed ring came from in the original one.
 *
 * Reversing the vertices re-indexes the edges, because edge i runs from
 * vertex i to vertex i+1: the reversed ring's edge j is the original ring's
 * edge `n - 2 - j`, walked the other way. Anything held PER EDGE — the edge
 * types, a pitch per edge — has to be carried round by the same permutation,
 * or it ends up describing a different wall. Nothing catches that afterwards:
 * the geometry stays self-consistent, it is just the wrong roof.
 */
export const reversedEdgeIndex = (n: number, j: number): number =>
  (((n - 2 - j) % n) + n) % n;

/** Applies that permutation to anything held one-per-edge. */
export const realignForReverse = <T>(values: readonly T[]): T[] =>
  Array.from({ length: values.length }, (_, j) =>
    values[reversedEdgeIndex(values.length, j)],
  );

/**
 * Builds a validated footprint. Winding is normalized to CCW; when the
 * polygon is reversed, the edge-type array is realigned so every type stays
 * with its own segment.
 */
export function makeFootprint(
  vertices: readonly Point[],
  edgeTypes: readonly EdgeType[],
): Footprint {
  const pts: Point[] = vertices.map(([x, y]) => [Number(x), Number(y)]);

  if (pts.length < 3) {
    throw new InvalidFootprintError('A footprint needs at least 3 points.');
  }
  if (edgeTypes.length !== pts.length) {
    throw new InvalidFootprintError(
      'The number of edge types must match the number of points.',
    );
  }
  if (!isSimplePolygon(pts)) {
    throw new InvalidFootprintError('The outline intersects itself.');
  }

  const area = signedArea(pts);
  if (Math.abs(area) < EPS) {
    throw new InvalidFootprintError('The footprint has zero area.');
  }

  if (area < 0) {
    return {
      vertices: [...pts].reverse(),
      edgeTypes: realignForReverse(edgeTypes),
    };
  }

  return { vertices: pts, edgeTypes: [...edgeTypes] };
}

export const edgeVector = (fp: Footprint, i: number): Point => {
  const a = fp.vertices[i];
  const b = fp.vertices[(i + 1) % fp.vertices.length];
  return [b[0] - a[0], b[1] - a[1]];
};

export const edgeLength = (fp: Footprint, i: number): number => {
  const [dx, dy] = edgeVector(fp, i);
  return Math.hypot(dx, dy);
};
