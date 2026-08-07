/* Polygon clipping — needed for occlusion of a lower roof by a taller building.
 *
 * An occluding footprint may be any simple polygon, including non-convex
 * ones. Sutherland–Hodgman can only clip against a convex region, so the
 * occluder is first decomposed into triangles (ear clipping) and clipped
 * against each one separately. The triangles do not overlap and cover the
 * whole shape, so the sum of partial intersections is exactly the full
 * intersection — nothing gets counted twice.
 */

import { signedArea, type Point } from './geom2d.ts';

const EPS_AREA = 1e-12;

export class TriangulationError extends Error {}

/* ------------------------------------------------------- triangulace ------ */

const cross3 = (a: Point, b: Point, c: Point): number =>
  (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);

/**
 * Does the point lie STRICTLY inside triangle a-b-c (given CCW)?
 *
 * The boundary is deliberately excluded. A vertex lying exactly on an ear's
 * edge does not block that ear — and treating it as an obstacle would leave
 * shapes with collinear points without any valid ear, so the decomposition
 * would never finish.
 */
function pointInTriangle(p: Point, a: Point, b: Point, c: Point): boolean {
  return (
    cross3(a, b, p) > EPS_AREA &&
    cross3(b, c, p) > EPS_AREA &&
    cross3(c, a, p) > EPS_AREA
  );
}

/**
 * Decomposes a simple polygon into triangles by ear clipping.
 * The input need be neither convex nor wound in a particular direction.
 */
export function triangulate(polygon: readonly Point[]): [Point, Point, Point][] {
  if (polygon.length < 3) return [];

  // Ear clipping operates on CCW winding.
  const pts: Point[] = signedArea(polygon) < 0
    ? [...polygon].reverse().map(([x, y]) => [x, y])
    : polygon.map(([x, y]) => [x, y]);

  const idx = pts.map((_, i) => i);
  const out: [Point, Point, Point][] = [];
  let guard = 0;

  while (idx.length > 3) {
    if (++guard > 10 * polygon.length + 100) {
      // Degenerate shape — return what we managed. The caller verifies the
      // result against the known area, so nothing is lost silently.
      break;
    }
    let clipped = false;
    for (let i = 0; i < idx.length; i++) {
      const ia = idx[(i - 1 + idx.length) % idx.length];
      const ib = idx[i];
      const ic = idx[(i + 1) % idx.length];
      const a = pts[ia];
      const b = pts[ib];
      const c = pts[ic];

      // An ear must be a convex corner.
      if (cross3(a, b, c) <= EPS_AREA) continue;

      // And no other vertex may lie inside it.
      let blocked = false;
      for (const j of idx) {
        if (j === ia || j === ib || j === ic) continue;
        if (pointInTriangle(pts[j], a, b, c)) {
          blocked = true;
          break;
        }
      }
      if (blocked) continue;

      out.push([a, b, c]);
      idx.splice(i, 1);
      clipped = true;
      break;
    }
    if (!clipped) break; // no ear found — degenerate
  }

  if (idx.length === 3) {
    out.push([pts[idx[0]], pts[idx[1]], pts[idx[2]]]);
  }

  // Self-check: the triangles must cover the original shape exactly. An
  // incomplete decomposition would silently remove area — precisely the kind
  // of bug that makes a roofer order too little material.
  const want = Math.abs(signedArea(pts));
  const got = out.reduce((s, t) => s + Math.abs(cross3(t[0], t[1], t[2])) / 2, 0);
  if (Math.abs(got - want) > 1e-9 * Math.max(1, want)) {
    throw new TriangulationError(
      `The triangulation is incomplete: covered ${got.toFixed(9)} m² ` +
        `z ${want.toFixed(9)} m².`,
    );
  }

  return out;
}


/* ------------------------------------------- clipping by a convex region -- */

/**
 * Sutherland–Hodgman: clips `subject` by the convex region `clip` (both CCW).
 * The subject may be non-convex; the result is its intersection with the region.
 */
export function clipByConvex(
  subject: readonly Point[],
  clip: readonly Point[],
): Point[] {
  let output: Point[] = subject.map(([x, y]) => [x, y]);
  const m = clip.length;

  for (let i = 0; i < m && output.length > 0; i++) {
    const a = clip[i];
    const b = clip[(i + 1) % m];
    const input = output;
    output = [];

    // Inside = to the left of the oriented edge a→b.
    const inside = (p: Point): boolean => cross3(a, b, p) >= -EPS_AREA;
    const intersect = (p: Point, q: Point): Point => {
      const d1 = cross3(a, b, p);
      const d2 = cross3(a, b, q);
      const denom = d1 - d2;
      if (Math.abs(denom) < EPS_AREA) return [q[0], q[1]];
      const t = d1 / denom;
      return [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
    };

    for (let j = 0; j < input.length; j++) {
      const cur = input[j];
      const prev = input[(j - 1 + input.length) % input.length];
      const curIn = inside(cur);
      const prevIn = inside(prev);
      if (curIn) {
        if (!prevIn) output.push(intersect(prev, cur));
        output.push(cur);
      } else if (prevIn) {
        output.push(intersect(prev, cur));
      }
    }
  }

  return output;
}

/* --------------------------------------------------- intersection area --- */

/**
 * Area of the intersection of two simple polygons [m²].
 *
 * `clipper` is decomposed into triangles; they do not overlap, so the partial
 * areas can be summed without any risk of double counting.
 */
export function intersectionArea(
  subject: readonly Point[],
  clipper: readonly Point[],
): number {
  if (subject.length < 3 || clipper.length < 3) return 0;
  let total = 0;
  for (const tri of triangulate(clipper)) {
    const piece = clipByConvex(subject, tri);
    if (piece.length >= 3) total += Math.abs(signedArea(piece));
  }
  return total;
}

/**
 * Area of the part of `subject` covered by NONE of the `occluders` [m²].
 *
 * Occluders may overlap each other, so their intersections cannot simply be
 * subtracted — that would double count. Instead the subject is decomposed
 * into triangles and, for each one, what the first occluder covers is removed
 * recursively; the remainder is processed the same way with the next ones.
 */
export function visibleArea(
  subject: readonly Point[],
  occluders: readonly (readonly Point[])[],
): number {
  const total = Math.abs(signedArea(subject));
  if (occluders.length === 0) return total;

  // The union of the occlusions is evaluated per subject triangle: for each
  // one we determine what the occluders cover, summing over the partition
  // that the successive clipping produces.
  let visible = 0;
  for (const tri of triangulate(subject)) {
    visible += visibleAreaOfConvex(tri, occluders, 0);
  }
  return visible;
}

/** Visible area of a convex piece after subtracting occluders from index `k` on. */
function visibleAreaOfConvex(
  piece: readonly Point[],
  occluders: readonly (readonly Point[])[],
  k: number,
): number {
  if (piece.length < 3) return 0;
  if (k >= occluders.length) return Math.abs(signedArea(piece));

  const occ = occluders[k];
  if (occ.length < 3) return visibleAreaOfConvex(piece, occluders, k + 1);

  const pieceArea = Math.abs(signedArea(piece));
  const covered = intersectionArea(piece, occ);

  // The occluder missed the piece — move on to the next one.
  if (covered <= EPS_AREA) return visibleAreaOfConvex(piece, occluders, k + 1);
  // The occluder covered the whole piece — nothing remains.
  if (covered >= pieceArea - EPS_AREA) return 0;

  // Partial overlap: the piece is cut into disjoint parts lying OUTSIDE the
  // occluder, and each of them continues with the remaining occluders.
  // Subtracting just the area would not do — the remainder still has to be
  // tested against the others.
  let visible = 0;
  const outsideParts = subtractConvexParts(piece, occ);
  for (const part of outsideParts) {
    visible += visibleAreaOfConvex(part, occluders, k + 1);
  }
  return visible;
}

/**
 * Difference of a convex piece and a simple polygon, as a list of convex parts.
 *
 * Works through the half-planes of the occluder's triangles: the piece is
 * clipped outside each triangle edge, which yields disjoint parts lying
 * outside that triangle. This is repeated for every triangle in turn.
 */
function subtractConvexParts(
  piece: readonly Point[],
  occ: readonly Point[],
): Point[][] {
  let parts: Point[][] = [piece.map(([x, y]) => [x, y])];

  for (const tri of triangulate(occ)) {
    const next: Point[][] = [];
    for (const part of parts) {
      next.push(...subtractTriangle(part, tri));
    }
    parts = next;
    if (parts.length === 0) break;
  }
  return parts;
}

/** Parts of a convex piece lying OUTSIDE a triangle, as disjoint convex pieces. */
function subtractTriangle(
  piece: readonly Point[],
  tri: readonly [Point, Point, Point],
): Point[][] {
  // Outside the triangle = outside at least one of its three half-planes.
  // Disjoint decomposition: outside edge 1; inside 1 and outside 2; inside 1
  // and 2 and outside 3.
  const out: Point[][] = [];
  let remaining: Point[] = piece.map(([x, y]) => [x, y]);

  for (let i = 0; i < 3; i++) {
    const a = tri[i];
    const b = tri[(i + 1) % 3];
    const outside = clipByHalfPlane(remaining, a, b, false);
    if (outside.length >= 3) out.push(outside);
    remaining = clipByHalfPlane(remaining, a, b, true);
    if (remaining.length < 3) break;
  }
  return out;
}

/** Clips a polygon by the half-plane left (`keepLeft`) or right of line a→b. */
function clipByHalfPlane(
  poly: readonly Point[],
  a: Point,
  b: Point,
  keepLeft: boolean,
): Point[] {
  const inside = (p: Point): boolean => {
    const s = cross3(a, b, p);
    return keepLeft ? s >= -EPS_AREA : s <= EPS_AREA;
  };
  const intersect = (p: Point, q: Point): Point => {
    const d1 = cross3(a, b, p);
    const d2 = cross3(a, b, q);
    const denom = d1 - d2;
    if (Math.abs(denom) < EPS_AREA) return [q[0], q[1]];
    const t = d1 / denom;
    return [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
  };

  const out: Point[] = [];
  for (let i = 0; i < poly.length; i++) {
    const cur = poly[i];
    const prev = poly[(i - 1 + poly.length) % poly.length];
    const ci = inside(cur);
    const pi = inside(prev);
    if (ci) {
      if (!pi) out.push(intersect(prev, cur));
      out.push(cur);
    } else if (pi) {
      out.push(intersect(prev, cur));
    }
  }
  return out;
}
