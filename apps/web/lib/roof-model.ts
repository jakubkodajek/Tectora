/* The project as triangles.
 *
 * Everything the 3D view draws is worked out here, in plain numbers: roof
 * faces, the walls under them, the gable walls, and where the whole thing
 * sits. Nothing in this file knows about Three.js or React — which is the
 * point. WebGL cannot be tested in a headless run, so the part that can go
 * wrong lives where a test can reach it, and the renderer is left with
 * nothing to decide.
 *
 * Coordinates match the engine: x and y in the plan, z up, metres throughout.
 * The engine measures each building from its own eave, so a building standing
 * higher is simply lifted by its eave height — that is what makes a garage
 * next to a house look like a garage next to a house.
 */

import type { RoofMeasures } from '@tectora/core';

export type V3 = readonly [number, number, number];

/** One building, as the editor holds it. */
export type ModelInput = {
  measures: RoofMeasures;
  /** Footprint in plan — tells a wall edge from an inner edge. */
  footprint: readonly (readonly [number, number])[];
  /** Wall height below the eave [m]. */
  wallHeightM: number;
  /** Height of the eave above the ground [m]. */
  eaveHeightM: number;
};

export type SceneModel = {
  /** Roof triangles, flattened as x,y,z,x,y,z… — ready for a BufferAttribute. */
  roof: number[];
  /** Wall triangles, same layout. Gable walls are in here too. */
  walls: number[];
  /** Edges to draw over the surfaces, in the same legend as the 2D view. */
  edges: { kind: 'ridge' | 'hip' | 'valley' | 'rake'; a: V3; b: V3 }[];
  /** Centre of the whole project in plan, so the camera can orbit it. */
  centre: readonly [number, number];
  /** Largest horizontal dimension [m] — the camera distance follows from it. */
  spanM: number;
  /** Lowest and highest point [m], for the ground plane and the light. */
  minZ: number;
  maxZ: number;
};

const EPS = 1e-6;

/** Distance from p to the segment a–b, in plan. */
function distanceToSegment(
  p: readonly [number, number],
  a: readonly [number, number],
  b: readonly [number, number],
): number {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const len2 = dx * dx + dy * dy;
  if (len2 < EPS) return Math.hypot(p[0] - a[0], p[1] - a[1]);
  let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2;
  t = Math.max(0, Math.min(1, t));
  return Math.hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
}

/**
 * Does this roof edge stand above the outside wall?
 *
 * Asked of the midpoint as well as the ends: two vertices can each sit on the
 * footprint while the edge between them cuts across the inside of the roof,
 * and walling that off would put a wall through the middle of the house.
 */
function onFootprint(
  a: V3,
  b: V3,
  footprint: readonly (readonly [number, number])[],
  tolerance: number,
): boolean {
  const mid: readonly [number, number] = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const points: readonly (readonly [number, number])[] = [[a[0], a[1]], [b[0], b[1]], mid];

  for (let i = 0; i < footprint.length; i++) {
    const p = footprint[i];
    const q = footprint[(i + 1) % footprint.length];
    if (points.every((pt) => distanceToSegment(pt, p, q) <= tolerance)) return true;
  }
  return false;
}

const cross2 = (
  o: readonly [number, number],
  a: readonly [number, number],
  b: readonly [number, number],
): number => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);

const signedArea = (poly: readonly V3[]): number => {
  let sum = 0;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    sum += a[0] * b[1] - b[0] * a[1];
  }
  return sum / 2;
};

/**
 * Ear clipping, in plan.
 *
 * A roof face is planar and never vertical, so its height is a function of
 * where you stand — triangulating the plan view and lifting the result gives
 * the same triangles as doing it in 3D, with none of the trouble. Skeleton
 * faces are frequently not convex, so a fan from one vertex would fold over
 * itself; this does not.
 */
export function triangulate(polygon: readonly V3[]): V3[][] {
  if (polygon.length < 3) return [];

  // Work counter-clockwise, whichever way the caller wound it.
  const ring = signedArea(polygon) < 0 ? [...polygon].reverse() : [...polygon];
  const indices = ring.map((_, i) => i);
  const out: V3[][] = [];

  let guard = indices.length * indices.length;
  while (indices.length > 3 && guard-- > 0) {
    let clipped = false;

    for (let k = 0; k < indices.length; k++) {
      const prev = ring[indices[(k - 1 + indices.length) % indices.length]];
      const curr = ring[indices[k]];
      const next = ring[indices[(k + 1) % indices.length]];

      const p: readonly [number, number] = [prev[0], prev[1]];
      const c: readonly [number, number] = [curr[0], curr[1]];
      const n: readonly [number, number] = [next[0], next[1]];

      // Reflex corners are not ears.
      if (cross2(p, c, n) <= EPS) continue;

      // Nor is a corner with another vertex inside the triangle it would cut.
      const contains = indices.some((idx) => {
        const v = ring[idx];
        if (v === prev || v === curr || v === next) return false;
        const pt: readonly [number, number] = [v[0], v[1]];
        return (
          cross2(p, c, pt) >= -EPS && cross2(c, n, pt) >= -EPS && cross2(n, p, pt) >= -EPS
        );
      });
      if (contains) continue;

      out.push([prev, curr, next]);
      indices.splice(k, 1);
      clipped = true;
      break;
    }

    // Nothing was clippable — a degenerate outline. Stop rather than spin.
    if (!clipped) break;
  }

  if (indices.length === 3) {
    out.push([ring[indices[0]], ring[indices[1]], ring[indices[2]]]);
  }
  return out;
}

const push = (into: number[], tri: readonly V3[]): void => {
  for (const p of tri) into.push(p[0], p[1], p[2]);
};

/**
 * Turns the buildings into the triangles the view draws.
 *
 * Buildings that did not compute are simply absent — the editor says so
 * elsewhere, and a half-drawn roof would be worse than a missing one.
 */
export function buildScene(buildings: readonly ModelInput[]): SceneModel | null {
  const roof: number[] = [];
  const walls: number[] = [];
  const edges: SceneModel['edges'] = [];

  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  let minZ = Infinity;
  let maxZ = -Infinity;

  const see = (p: V3): void => {
    minX = Math.min(minX, p[0]);
    maxX = Math.max(maxX, p[0]);
    minY = Math.min(minY, p[1]);
    maxY = Math.max(maxY, p[1]);
    minZ = Math.min(minZ, p[2]);
    maxZ = Math.max(maxZ, p[2]);
  };

  for (const b of buildings) {
    const lift = b.eaveHeightM;
    const base = lift - b.wallHeightM;
    // A vertex is "on the wall" if it is within a millimetre of it. Tighter
    // than that and floating point decides where the house has walls.
    const tolerance = 1e-3;

    for (const face of b.measures.faces) {
      const outline = face.outline3D;
      if (!outline || outline.length < 3) continue;

      const lifted: V3[] = outline.map((p) => [p[0], p[1], p[2] + lift]);
      lifted.forEach(see);

      for (const tri of triangulate(lifted)) push(roof, tri);

      // Walls, from the same loop: every boundary edge of a face that stands
      // above the footprint gets a vertical panel down to the base. Under an
      // eave that is a rectangle, under a gable a triangle or a trapezoid —
      // one rule, both cases, and no separate notion of a "gable wall".
      for (let i = 0; i < lifted.length; i++) {
        const a = lifted[i];
        const c = lifted[(i + 1) % lifted.length];
        if (!onFootprint(a, c, b.footprint, tolerance)) continue;

        const aDown: V3 = [a[0], a[1], base];
        const cDown: V3 = [c[0], c[1], base];
        push(walls, [a, c, cDown]);
        push(walls, [a, cDown, aDown]);
        see(aDown);
      }
    }

    for (const s of b.measures.segments) {
      edges.push({
        kind: s.kind,
        a: [s.a[0], s.a[1], s.a[2] + lift],
        b: [s.b[0], s.b[1], s.b[2] + lift],
      });
    }
  }

  if (roof.length === 0) return null;

  return {
    roof,
    walls,
    edges,
    centre: [(minX + maxX) / 2, (minY + maxY) / 2],
    spanM: Math.max(maxX - minX, maxY - minY, 1),
    minZ: Number.isFinite(minZ) ? minZ : 0,
    maxZ: Number.isFinite(maxZ) ? maxZ : 0,
  };
}
