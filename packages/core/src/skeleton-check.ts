/* Correctness checks for the skeleton that need no reference implementation.
 *
 * MIND the difference between a straight skeleton and a medial axis: the
 * straight-skeleton wavefront has MITRED joints at convex vertices, not round
 * ones. A wavefront point is therefore at distance t from its edge's LINE,
 * but it may be farther from that edge's SEGMENT (measured to the corner).
 * The identity "t = distance to nearest segment" only holds for convex
 * polygons, where both definitions coincide.
 *
 * The universally valid condition we rely on: a skeleton node is born where
 * at least THREE wavefronts meet, so it sits at exactly distance t from the
 * lines of at least three edges.
 */

import {
  distPointToLine,
  distPointToSegment,
  pointInPolygon,
  signedArea,
  type Point,
} from './geom2d.ts';
import type { SkeletonGraph } from './straight-skeleton.ts';

export type Violation = { rule: string; detail: string };

/** Distance from a point to the nearest polygon edge (segment). */
export function distanceToBoundary(p: Point, poly: readonly Point[]): number {
  let best = Infinity;
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const d = distPointToSegment(p, poly[i], poly[(i + 1) % n]);
    if (d < best) best = d;
  }
  return best;
}

/** How many edges have their LINE at exactly distance `t` from the point. */
export function edgesAtDistance(
  p: Point,
  poly: readonly Point[],
  t: number,
  tol: number,
): number {
  let count = 0;
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    if (Math.abs(distPointToLine(p, poly[i], poly[(i + 1) % n]) - t) < tol) count++;
  }
  return count;
}

/** Is the polygon convex? For convex shapes the skeleton equals the medial axis. */
export function isConvex(poly: readonly Point[]): boolean {
  const n = poly.length;
  const ccw = signedArea(poly) > 0;
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    const c = poly[(i + 2) % n];
    const z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
    if (ccw ? z < -1e-9 : z > 1e-9) return false;
  }
  return true;
}

export function checkSkeleton(
  sg: SkeletonGraph,
  poly: readonly Point[],
  tol = 1e-6,
  /** Inner rings — a node must not lie in a hole, and a hole is a boundary too. */
  holes: readonly (readonly Point[])[] = [],
  /**
   * Edge weights. In a weighted skeleton a node is not compared against plain
   * distance but against the REACH of each wavefront — an edge with a
   * different pitch propagates at a different speed.
   */
  weights: readonly { speed?: number; startAt?: number }[] = [],
): Violation[] {
  const bad: Violation[] = [];
  // With holes the shape can no longer be convex, so the medial-axis identity
  // does not hold.
  const convex = holes.length === 0 && weights.length === 0 && isConvex(poly);

  /** All rings together form the boundary of the material. */
  const rings: readonly (readonly Point[])[] = [poly, ...holes];
  /** Inside the material = inside the outline and in no hole. */
  const inMaterial = (p: Point): boolean =>
    pointInPolygon(p, poly) && !holes.some((h) => pointInPolygon(p, h));
  const distToAny = (p: Point): number =>
    Math.min(...rings.map((r) => distanceToBoundary(p, r)));
  /**
   * How many wavefronts met at this point. Without weights that is the number
   * of edges at distance t; with weights each edge is compared against its own
   * reach, (h − startAt)·speed.
   */
  const meetingCount = (p: Point, h: number, eps: number): number => {
    if (weights.length === 0) {
      return rings.reduce((s, r) => s + edgesAtDistance(p, r, h, eps), 0);
    }
    let count = 0;
    let idx = 0;
    for (const ring of rings) {
      for (let i = 0; i < ring.length; i++) {
        const w = weights[idx] ?? {};
        const reach = (h - (w.startAt ?? 0)) * (w.speed ?? 1);
        const d = distPointToLine(p, ring[i], ring[(i + 1) % ring.length]);
        if (Math.abs(d - reach) < eps) count++;
        idx++;
      }
    }
    return count;
  };

  for (const nd of sg.nodes) {
    const p: Point = [nd.x, nd.y];
    const label = `[${nd.x.toFixed(4)}, ${nd.y.toFixed(4)}]`;

    // 1. The node lies inside the polygon.
    if (!inMaterial(p) && distToAny(p) > tol) {
      bad.push({ rule: 'node inside polygon', detail: `${label} lies outside` });
      continue;
    }

    // 2. The offset time is positive.
    if (nd.t <= -tol) {
      bad.push({ rule: 'positive offset time', detail: `${label} has t=${nd.t}` });
      continue;
    }

    // 3. The node is where at least three wavefronts meet.
    //    This very test exposed the bug in the original implementation on a
    //    U shape: its node had only two edges at the required distance.
    const meeting = meetingCount(p, nd.t, Math.max(tol, 1e-6));
    if (meeting < 3) {
      bad.push({
        rule: 'node is a meeting of ≥ 3 wavefronts',
        detail: `${label} t=${nd.t.toFixed(6)} has only ${meeting} edges at that distance`,
      });
      continue;
    }

    // 4. No edge may be closer than where the wave reached — it would have
    //    arrived earlier. For convex shapes this must hold for segments too.
    if (convex) {
      const d = distToAny(p);
      if (Math.abs(d - nd.t) > Math.max(tol, 1e-6)) {
        bad.push({
          rule: 'convex: t = distance to boundary',
          detail: `${label} t=${nd.t.toFixed(6)}, boundary ${d.toFixed(6)}`,
        });
      }
    }
  }

  // 5. Arcs run inside the polygon.
  for (const arc of sg.arcs) {
    const mid: Point = [(arc.a[0] + arc.b[0]) / 2, (arc.a[1] + arc.b[1]) / 2];
    if (!inMaterial(mid) && distToAny(mid) > tol) {
      bad.push({
        rule: 'arc inside polygon',
        detail: `midpoint [${mid[0].toFixed(4)}, ${mid[1].toFixed(4)}] lies outside`,
      });
    }
  }

  /* --- Graph shape checks ---
   *
   * The straight skeleton of a simple polygon without holes is a TREE:
   * connected, acyclic, and its leaves are exactly the footprint vertices.
   * This check guards COMPLETENESS — that no node or arc is missing.
   * Validating individual nodes alone would not catch a missing branch.
   */
  // When ADJACENT edges have different eave heights there is a vertical step
  // between them, and the footprint corner does not lie on the wavefront at
  // the moment it is born. Checks that assume a rafter from every corner
  // therefore do not apply.
  const stepped =
    weights.length > 0 &&
    rings.some((ring, r) => {
      const base = rings.slice(0, r).reduce((s, x) => s + x.length, 0);
      return ring.some((_, i) => {
        const a = weights[base + i] ?? {};
        const b = weights[base + ((i + 1) % ring.length)] ?? {};
        return Math.abs((a.startAt ?? 0) - (b.startAt ?? 0)) > 1e-9;
      });
    });

  const key = (p: readonly number[]) => `${p[0].toFixed(5)},${p[1].toFixed(5)}`;
  const degree = new Map<string, number>();
  for (const arc of sg.arcs) {
    for (const p of [arc.a, arc.b]) {
      degree.set(key(p), (degree.get(key(p)) ?? 0) + 1);
    }
  }

  // 6. Exactly one rafter leaves every footprint corner.
  for (const v of stepped ? [] : rings.flat()) {
    const d = degree.get(key(v)) ?? 0;
    if (d === 0) {
      bad.push({
        rule: 'every corner emits an arc',
        detail: `vertex [${v[0]}, ${v[1]}] is not connected`,
      });
    } else if (d > 1) {
      bad.push({
        rule: 'corner is a leaf of the tree',
        detail: `vertex [${v[0]}, ${v[1]}] has degree ${d}, expected 1`,
      });
    }
  }

  // 7. An interior node has degree at least 3 — at least three planes meet there.
  // HOLE corners are footprint corners too, not interior skeleton nodes.
  const polyKeys = new Set(rings.flat().map(key));
  for (const [k, d] of stepped ? [] : degree) {
    if (polyKeys.has(k)) continue;
    if (d < 3) {
      bad.push({
        rule: 'interior node has degree ≥ 3',
        detail: `node ${k} has degree ${d}`,
      });
    }
  }

  // 8. The graph is connected. Without holes it is a tree (arcs = nodes − 1);
  //    every hole adds exactly one cycle, hence one extra arc.
  if (sg.arcs.length > 0) {
    const adj = new Map<string, string[]>();
    for (const arc of sg.arcs) {
      const ka = key(arc.a);
      const kb = key(arc.b);
      (adj.get(ka) ?? adj.set(ka, []).get(ka)!).push(kb);
      (adj.get(kb) ?? adj.set(kb, []).get(kb)!).push(ka);
    }
    const seen = new Set<string>();
    const stack = [adj.keys().next().value as string];
    while (stack.length > 0) {
      const k = stack.pop()!;
      if (seen.has(k)) continue;
      seen.add(k);
      for (const nb of adj.get(k) ?? []) if (!seen.has(nb)) stack.push(nb);
    }
    if (seen.size !== adj.size) {
      bad.push({
        rule: 'skeleton is connected',
        detail: `reached ${seen.size} of ${adj.size} points`,
      });
    }
    const expectedArcs = adj.size - 1 + holes.length;
    if (!stepped && sg.arcs.length !== expectedArcs) {
      bad.push({
        rule: holes.length === 0 ? 'skeleton is a tree' : 'skeleton has one cycle per hole',
        detail:
          `${sg.arcs.length} arcs over ${adj.size} points ` +
          `(expected ${expectedArcs}${holes.length ? `, holes ${holes.length}` : ''})`,
      });
    }
  }

  return bad;
}
