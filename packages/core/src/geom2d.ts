/* Planar geometry over (x, y) pairs.
   Ported from src/tectora/core/geom2d.py — same functions, same EPS. */

export type Point = readonly [number, number];

export const EPS = 1e-9;

export const sub = (a: Point, b: Point): Point => [a[0] - b[0], a[1] - b[1]];
export const add = (a: Point, b: Point): Point => [a[0] + b[0], a[1] + b[1]];
export const scale = (a: Point, s: number): Point => [a[0] * s, a[1] * s];
export const dot = (a: Point, b: Point): number => a[0] * b[0] + a[1] * b[1];
export const cross = (a: Point, b: Point): number => a[0] * b[1] - a[1] * b[0];
export const length = (a: Point): number => Math.sqrt(a[0] * a[0] + a[1] * a[1]);

export function normalize(a: Point): Point {
  const n = length(a);
  if (n < EPS) throw new Error(`Cannot normalize a zero vector: ${a}`);
  return [a[0] / n, a[1] / n];
}

/** Signed area of triangle a-b-c. >0 left (CCW), <0 right, 0 collinear. */
export function orientation(a: Point, b: Point, c: Point): number {
  const val = cross(sub(b, a), sub(c, a));
  return Math.abs(val) < EPS ? 0 : val;
}

/** Inward (left) normal of an edge direction in a CCW polygon: (dx,dy) → (−dy,dx). */
export const inwardNormal = (d: Point): Point => [-d[1], d[0]];

/** Signed polygon area (shoelace). Positive means CCW. */
export function signedArea(pts: readonly Point[]): number {
  const n = pts.length;
  let s = 0;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % n];
    s += a[0] * b[1] - b[0] * a[1];
  }
  return s / 2;
}

/** Distance from a point to the infinite line a–b. */
export function distPointToLine(p: Point, a: Point, b: Point): number {
  const ab = sub(b, a);
  const abLen = length(ab);
  if (abLen < EPS) return length(sub(p, a));
  return Math.abs(cross(ab, sub(p, a))) / abLen;
}

/** Distance from a point to the segment a–b (not to the line). */
export function distPointToSegment(p: Point, a: Point, b: Point): number {
  const ab = sub(b, a);
  const len2 = dot(ab, ab);
  if (len2 < EPS * EPS) return length(sub(p, a));
  let t = dot(sub(p, a), ab) / len2;
  t = Math.max(0, Math.min(1, t));
  return length(sub(p, [a[0] + t * ab[0], a[1] + t * ab[1]]));
}

/** Intersection of two infinite lines, or null when they are parallel. */
export function lineIntersection(
  p1: Point,
  d1: Point,
  p2: Point,
  d2: Point,
): Point | null {
  const denom = cross(d1, d2);
  if (Math.abs(denom) < EPS) return null;
  const t = cross(sub(p2, p1), d2) / denom;
  return [p1[0] + t * d1[0], p1[1] + t * d1[1]];
}

/** Is the point inside the polygon? Ray casting test. */
export function pointInPolygon(p: Point, poly: readonly Point[]): boolean {
  let inside = false;
  const n = poly.length;
  for (let i = 0, j = n - 1; i < n; j = i++) {
    const [xi, yi] = poly[i];
    const [xj, yj] = poly[j];
    const hits = yi > p[1] !== yj > p[1];
    if (hits && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi) {
      inside = !inside;
    }
  }
  return inside;
}
