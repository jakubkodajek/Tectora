/* Straight skeleton of a simple polygon — wavefront simulation.
 *
 * Design decisions correctness rests on:
 *
 * 1. A wavefront vertex is the intersection of TWO OFFSET LINES of the
 *    original edges, not a point extrapolated along a bisector. Its position
 *    at time t is therefore exactly `p0 + t · v`, where `p0` is the
 *    intersection of the original lines and `v` solves `⟨v, n_left⟩ = 1`,
 *    `⟨v, n_right⟩ = 1`. No error accumulates.
 *
 * 2. Event times are solved analytically, not by searching for the
 *    intersection of moving points.
 *
 * 3. The active zone of an edge in a split event is tested at the moment the
 *    event is PROCESSED, against the current state of the ring, and endpoints
 *    are accepted. Rejecting them is exactly what broke axis-aligned
 *    footprints.
 *
 * Verified against polyskel on thousands of random polygons plus invariants
 * that need no reference at all — see test/skeleton-*.test.ts.
 */

import {
  EPS,
  cross,
  dot,
  length,
  signedArea,
  sub,
  type Point,
} from './geom2d.ts';
import { checkSkeleton } from './skeleton-check.ts';

export class RoofGenerationError extends Error {}

/** Tolerance for geometric comparisons in metres. Inputs are building dimensions. */
const GEOM_EPS = 1e-9;
/**
 * Tolerance for merging coincident nodes: 0.1 mm.
 *
 * On rotated footprints rounding error accumulates to ~10⁻⁵ m, so one node
 * computed along two paths comes out as two. That breaks vertex degrees and
 * graph connectivity. At the same time 0.1 mm is ten times below the accuracy
 * the specification requires (NFR-4: 1 mm), so nothing real gets merged —
 * two distinct roof nodes are never closer than a tenth of a millimetre.
 */
const MERGE_EPS = 1e-4;

/* ---------------------------------------------------------------------- Edge */

type Edge = {
  /** Start vertex of the original edge. */
  origin: Point;
  /** Unit direction of the edge. */
  dir: Point;
  /** Unit inward normal (left of the direction, the polygon is CCW). */
  normal: Point;
  /**
   * Multiplicative weight: how far the wavefront advances horizontally per
   * unit of the parameter. At unit weight the parameter is exactly the
   * horizontal distance from the edge. When parametrized by height it is
   * cot(pitch) — a shallower roof spreads faster.
   */
  speed: number;
  /**
   * Additive weight: the parameter value at which the edge starts moving.
   * When parametrized by height it is the eave height above ground.
   */
  startAt: number;
};

/** Weights of a single edge. The defaults give a classic unweighted skeleton. */
export type EdgeWeight = {
  /** Wavefront propagation speed. Must be positive. */
  speed?: number;
  /** When the edge starts moving. */
  startAt?: number;
};

/** Signed distance the wavefront of an edge has reached at parameter h. */
const reachAt = (e: Edge, h: number): number => (h - e.startAt) * e.speed;

/** Signed distance of a point from the edge line. Positive means inward. */
const signedDist = (p: Point, e: Edge): number => dot(sub(p, e.origin), e.normal);

/* -------------------------------------------------------------------- Vertex */

class WVertex {
  /** Position at time `t0` (intersection of both edges' original lines). */
  p0: Point;
  /** Velocity: displacement per unit of time. */
  vel: Point;
  /** Time the vertex was born. */
  t0: number;
  left: Edge;
  right: Edge;
  prev: WVertex = this;
  next: WVertex = this;
  active = true;
  /** The vertex is reflex (interior angle > 180°). */
  isReflex: boolean;
  /** Parallel edges → the vertex never moves meaningfully. */
  degenerate: boolean;
  /**
   * Which original ring the vertex came from (0 = outline, 1… = holes).
   * Wavefronts of TWO DIFFERENT rings are meant to meet and merge; two pieces
   * of the SAME ring, once split, never meet again, so looking for events
   * between them makes no sense — it would only produce nonsense.
   */
  ringId = 0;

  constructor(left: Edge, right: Edge, t0: number, fallback?: Point) {
    this.left = left;
    this.right = right;
    this.t0 = t0;

    const solved = solveVertex(left, right);
    if (solved !== null) {
      this.degenerate = false;
      this.p0 = solved.p0;
      this.vel = solved.vel;
    } else if (fallback !== undefined && dot(left.normal, right.normal) > 0) {
      // Both edges lie on the same line and point inward the same way — the
      // wavefront is straight here and the "vertex" merely slides along it
      // perpendicularly inward. Its position along that line cannot be
      // derived from the edges; it follows from continuity: the vertex was
      // born at `fallback` at time `t0`.
      //
      // This case arises whenever a wing of a rectilinear footprint closes,
      // i.e. on practically every L, T, U or ⊢ shaped building. Missing it
      // shifts the node along the ridge by metres.
      this.degenerate = false;
      this.vel = [left.normal[0] * left.speed, left.normal[1] * left.speed];
      this.p0 = [fallback[0] - t0 * this.vel[0], fallback[1] - t0 * this.vel[1]];
    } else {
      // The edges face each other — the wavefronts collide, the vertex does not move.
      this.degenerate = true;
      this.p0 = fallback ?? [0, 0];
      this.vel = [0, 0];
    }
    this.isReflex = cross(left.dir, right.dir) < -GEOM_EPS;
  }

  /** Position of the vertex at time t. */
  at(t: number): Point {
    return [this.p0[0] + t * this.vel[0], this.p0[1] + t * this.vel[1]];
  }
}

/**
 * Intersection of both edges' original lines, plus the vertex velocity.
 *
 * System for the position at time t:
 *   ⟨P, n_L⟩ = ⟨o_L, n_L⟩ + t
 *   ⟨P, n_R⟩ = ⟨o_R, n_R⟩ + t
 * The solution is affine in t: P(t) = p0 + t·vel, where p0 solves the system
 * for t = 0 and vel solves it with right-hand side (1, 1).
 */
function solveVertex(
  left: Edge,
  right: Edge,
): { p0: Point; vel: Point } | null {
  const [a1, b1] = left.normal;
  const [a2, b2] = right.normal;
  const det = a1 * b2 - a2 * b1;
  // Parallel edges — the lines never intersect.
  if (Math.abs(det) < 1e-12) return null;

  // The right-hand side is affine in h:
  //   ⟨P, n⟩ = ⟨o, n⟩ + (h − startAt)·speed
  // so the constant part yields p0 and the part proportional to h yields the
  // vertex velocity.
  const c1 = dot(left.origin, left.normal) - left.startAt * left.speed;
  const c2 = dot(right.origin, right.normal) - right.startAt * right.speed;
  const s1 = left.speed;
  const s2 = right.speed;

  const p0: Point = [(c1 * b2 - c2 * b1) / det, (a1 * c2 - a2 * c1) / det];
  const vel: Point = [(s1 * b2 - s2 * b1) / det, (a1 * s2 - a2 * s1) / det];
  return { p0, vel };
}

/* ---------------------------------------------------------------------- Heap */

type EventKind = 'edge' | 'split';

type SkeletonEvent = {
  t: number;
  kind: EventKind;
  seq: number;
  point: Point;
  /** Edge event: the left vertex. Split event: the reflex vertex. */
  v: WVertex;
  /** Edge event: the right vertex. Split event: the edge being hit. */
  u: WVertex | null;
  edge: Edge | null;
};

class EventQueue {
  private items: SkeletonEvent[] = [];

  get size(): number {
    return this.items.length;
  }

  private static before(x: SkeletonEvent, y: SkeletonEvent): boolean {
    if (Math.abs(x.t - y.t) > 1e-12) return x.t < y.t;
    // On a tie, edge events win — an edge collapse is the simpler operation
    // and the split event then invalidates itself.
    if (x.kind !== y.kind) return x.kind === 'edge';
    return x.seq < y.seq;
  }

  push(e: SkeletonEvent): void {
    const a = this.items;
    a.push(e);
    let i = a.length - 1;
    while (i > 0) {
      const parent = (i - 1) >> 1;
      if (!EventQueue.before(a[i], a[parent])) break;
      [a[i], a[parent]] = [a[parent], a[i]];
      i = parent;
    }
  }

  pop(): SkeletonEvent | undefined {
    const a = this.items;
    if (a.length === 0) return undefined;
    const top = a[0];
    const last = a.pop()!;
    if (a.length > 0) {
      a[0] = last;
      let i = 0;
      for (;;) {
        const l = 2 * i + 1;
        const r = l + 1;
        let best = i;
        if (l < a.length && EventQueue.before(a[l], a[best])) best = l;
        if (r < a.length && EventQueue.before(a[r], a[best])) best = r;
        if (best === i) break;
        [a[i], a[best]] = [a[best], a[i]];
        i = best;
      }
    }
    return top;
  }
}

/* -------------------------------------------------------------------- Output */

export type SkeletonNode = { x: number; y: number; t: number };
export type SkeletonArc = { a: Point; b: Point };
export type SkeletonGraph = { nodes: SkeletonNode[]; arcs: SkeletonArc[] };

/* -------------------------------------------------------------------- Events */

/**
 * Edge event for adjacent vertices v → u sharing an edge.
 * Both move affinely, so it is enough to solve when they coincide.
 */
function edgeEvent(v: WVertex, u: WVertex): { t: number; p: Point } | null {
  // A degenerate vertex (two opposite parallel edges) stands still, but its
  // neighbour keeps approaching — so an event CAN still happen. Excluding
  // such a pair stalls the simulation there and leaves the skeleton
  // unfinished. The position check below verifies they really coincide.
  if (v.degenerate && u.degenerate) return null;

  const d: Point = sub(v.vel, u.vel);
  const dd = dot(d, d);
  if (dd < 1e-18) return null; // parallel motion — the edge never collapses

  const t = dot(sub(u.p0, v.p0), d) / dd;

  // The event must not precede the birth of either vertex.
  const lo = Math.max(v.t0, u.t0);
  if (t < lo - GEOM_EPS) return null;

  const pv = v.at(t);
  const pu = u.at(t);
  // The points must actually meet; otherwise the lines merely pass by.
  if (length(sub(pv, pu)) > 1e-6) return null;

  return { t: Math.max(t, lo), p: pv };
}

/**
 * Split event of a reflex vertex against edge e.
 *
 * At any time the vertex is equidistant from both of its own edges, namely t.
 * We look for the time it is equally far from e as well:
 *   ⟨p0 + t·vel − o_e, n_e⟩ = t   ⇒   t = d0 / (1 − ⟨vel, n_e⟩)
 */
function splitEvent(v: WVertex, e: Edge): { t: number; p: Point } | null {
  if (v.degenerate) return null;

  // We look for the h at which the vertex sits exactly on edge e's wavefront:
  //   ⟨p0 + h·vel − o_e, n_e⟩ = (h − startAt_e)·speed_e
  const denom = e.speed - dot(v.vel, e.normal);
  if (Math.abs(denom) < GEOM_EPS) return null; // motion parallel to the edge

  const d0 = signedDist(v.p0, e);
  const t = (d0 + e.startAt * e.speed) / denom;

  if (t < v.t0 + GEOM_EPS) return null; // in the past, or zero offset
  return { t, p: v.at(t) };
}

/* --------------------------------------------------------------- skeletonize */

/**
 * Straight skeleton of a simple polygon.
 *
 * The input is expected without a repeated last point. Winding is normalized
 * to CCW, so the input order does not matter.
 */
export function skeletonize(
  polygon: readonly Point[],
  /** Inner rings — courtyards, atria, light wells. Winding is normalized. */
  holes: readonly (readonly Point[])[] = [],
  /**
   * Edge weights — pitch and eave height per individual edge.
   * Without them a classic unweighted skeleton is computed.
   */
  weights: readonly EdgeWeight[] = [],
): SkeletonGraph {
  const sg = skeletonizeUnchecked(polygon, holes, weights);

  // Self-check after every computation (ENGINE.md §3.4). When the result does
  // not match the definition, the engine returns an ERROR, not a wrong
  // number. Better for the app to say "we cannot do this shape" than for a
  // roofer to order material based on nonsense.
  const violations = checkSkeleton(
    sg, normalized(polygon), 1e-5, holes.map((h) => normalizedHole(h)), weights,
  );
  if (violations.length > 0) {
    throw new RoofGenerationError(
      `The roof skeleton failed its check: ${violations[0].rule} — ${violations[0].detail}`,
    );
  }
  return sg;
}

/** Winding normalization to CCW — must match the one inside the simulation. */
function normalized(polygon: readonly Point[]): Point[] {
  return signedArea(polygon) < 0
    ? [...polygon].reverse().map(([x, y]) => [x, y] as Point)
    : polygon.map(([x, y]) => [x, y] as Point);
}

/**
 * A hole is wound clockwise. Material then lies to the left of every edge
 * just as it does for the outer outline, so the rest of the algorithm needs
 * to know nothing about holes at all.
 */
function normalizedHole(hole: readonly Point[]): Point[] {
  return signedArea(hole) > 0
    ? [...hole].reverse().map(([x, y]) => [x, y] as Point)
    : hole.map(([x, y]) => [x, y] as Point);
}

/** Simulation without the final check — for tests and diagnostics. */
export function skeletonizeUnchecked(
  polygon: readonly Point[],
  holes: readonly (readonly Point[])[] = [],
  /**
   * Edge weights in order [outline…, hole1…, hole2…]. An empty array means a
   * classic unweighted skeleton, i.e. exactly the same result as before.
   */
  weights: readonly EdgeWeight[] = [],
): SkeletonGraph {
  if (polygon.length < 3) {
    throw new RoofGenerationError('A polygon needs at least 3 vertices.');
  }
  for (const h of holes) {
    if (h.length < 3) {
      throw new RoofGenerationError('A hole needs at least 3 vertices.');
    }
  }

  // Outer outline CCW, holes CW → material is always to the left of an edge.
  const outer: Point[] = normalized(polygon);
  const rings: Point[][] = [outer, ...holes.map((h) => normalizedHole(h))];
  const poly: Point[] = rings.flat();

  const n = poly.length;

  /* --- edges --- */
  const edges: Edge[] = [];
  const ringOf: number[] = [];
  for (let r = 0; r < rings.length; r++) {
    for (let k = 0; k < rings[r].length; k++) ringOf.push(r);
  }
  let base = 0;
  const ringStart: number[] = [];
  for (const ring of rings) {
    ringStart.push(base);
    base += ring.length;
  }
  const nextIndex = (i: number): number => {
    const r = ringOf[i];
    const start = ringStart[r];
    const size = rings[r].length;
    return start + ((i - start + 1) % size);
  };
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[nextIndex(i)];
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const len = Math.hypot(dx, dy);
    if (len < GEOM_EPS) {
      throw new RoofGenerationError(`Edge ${i} has zero length.`);
    }
    const dir: Point = [dx / len, dy / len];
    const w = weights[i] ?? {};
    const speed = w.speed ?? 1;
    const startAt = w.startAt ?? 0;
    if (!(speed > 0)) {
      throw new RoofGenerationError(
        `Edge ${i} has a non-positive propagation speed (${speed}).`,
      );
    }
    edges.push({ origin: a, dir, normal: [-dir[1], dir[0]], speed, startAt });
  }

  /* --- initial rings (outer outline + each hole separately) --- */
  const prevIndex = (i: number): number => {
    const r = ringOf[i];
    const st = ringStart[r];
    const size = rings[r].length;
    return st + ((i - st - 1 + size) % size);
  };

  const start: WVertex[] = [];
  for (let i = 0; i < n; i++) {
    const eL = edges[prevIndex(i)];
    const eR = edges[i];
    // The vertex is born when the later of the two edges starts. Unweighted that is zero.
    const born = Math.max(eL.startAt, eR.startAt);
    const v = new WVertex(eL, eR, born, poly[i]);
    // Unweighted, the lines intersect exactly at the original vertex — snap
    // to it so rounding does not accumulate. With weights the vertex is NOT
    // there at time 0, so snap only when the position actually matches.
    const at0 = v.at(born);
    if (Math.abs(at0[0] - poly[i][0]) < 1e-9 && Math.abs(at0[1] - poly[i][1]) < 1e-9) {
      v.p0 = [poly[i][0] - born * v.vel[0], poly[i][1] - born * v.vel[1]];
    }
    v.ringId = ringOf[i];
    start.push(v);
  }
  for (let i = 0; i < n; i++) {
    start[i].prev = start[prevIndex(i)];
    start[i].next = start[nextIndex(i)];
  }

  const sg: SkeletonGraph = { nodes: [], arcs: [] };
  const queue = new EventQueue();
  let seq = 0;
  // Registry of every vertex — used at the end to find rings that no event
  // managed to close.
  const all: WVertex[] = [...start];
  const register = (w: WVertex): void => {
    all.push(w);
  };
  /** Active vertices across all rings — needed for split events. */
  const allActive = (): WVertex[] => all.filter((w) => w.active);

  const pushEdge = (v: WVertex, u: WVertex): void => {
    const r = edgeEvent(v, u);
    if (r === null) return;
    queue.push({ t: r.t, kind: 'edge', seq: seq++, point: r.p, v, u, edge: null });
  };

  /**
   * Split events of a reflex vertex against every non-adjacent edge.
   *
   * The search spans ALL rings, not just its own. When the wavefront reaches
   * an edge of another ring (typically a hole), the two rings MERGE instead —
   * but the relinking is exactly the same operation as a split.
   */
  const pushSplits = (v: WVertex): void => {
    if (!v.isReflex || v.degenerate) return;
    const own = ring(v);
    const foreign = allActive().filter((w) => w.ringId !== v.ringId);
    for (const w of [...own, ...foreign]) {
      const e = w.right;
      if (e === v.left || e === v.right) continue;
      const r = splitEvent(v, e);
      if (r === null) continue;
      queue.push({ t: r.t, kind: 'split', seq: seq++, point: r.p, v, u: null, edge: e });
    }
  };

  /** Every still-active vertex across all rings. */

  for (const v of start) pushEdge(v, v.next);
  for (const v of start) pushSplits(v);

  const maxIter = 100 * n * n + 1000;
  let iterations = 0;

  for (;;) {
    const ev = queue.pop();
    if (ev === undefined) break;

    if (++iterations > maxIter) {
      throw new RoofGenerationError(
        `The wavefront simulation exceeded ${maxIter} steps.`,
      );
    }

    if (ev.kind === 'edge') {
      handleEdgeEvent(ev, sg, pushEdge, pushSplits, register);
    } else {
      handleSplitEvent(ev, sg, pushEdge, pushSplits, register, allActive);
    }
  }

  // Leftover rings: these appear when all of their vertices become
  // degenerate (two opposite parallel edges) and no further event is
  // generated. Typically both ends of the ridge of a rectilinear wing —
  // without this cleanup the ridge is missing and the skeleton is disconnected.
  for (const w of all) {
    if (!w.active) continue;
    const members = ring(w).filter((m) => m.active);
    // A leftover ring is closed by a path between its vertices. On
    // rectilinear wings that is a genuine ridge (a T shape has no ridge at all
    // without it); on a stalled simulation it has no geometric meaning.
    // The two cannot be told apart reliably in advance, so we rely on the
    // final self-check in `skeletonize` to reject a faulty result.
    const t = Math.max(...members.map((m) => m.t0));
    closeRing(sg, w, t);
  }

  return dedupe(sg, poly);
}

/* ------------------------------------------------------------------ Handlers */

/**
 * Closes a leftover ring: links the remaining vertices with arcs and retires them.
 *
 * For a two-vertex ring that is the ridge between them — an entirely common
 * case on rectilinear wings that must not be discarded.
 */
function closeRing(sg: SkeletonGraph, start: WVertex, t: number): void {
  const members = ring(start).filter((w) => w.active);
  if (members.length === 0) return;

  const positions = members.map((w) => w.at(t));
  for (let i = 0; i < members.length; i++) {
    // Link the remaining vertices into a PATH, not a cycle. A closing arc
    // would create a loop, and the skeleton must stay a tree. If the ring
    // really collapses to a single point, every arc is zero-length and gets
    // dropped anyway.
    if (i + 1 < members.length) {
      const a = positions[i];
      const b = positions[i + 1];
      if (length(sub(a, b)) > 1e-9) {
        sg.arcs.push({ a, b });
        sg.nodes.push({ x: a[0], y: a[1], t });
        sg.nodes.push({ x: b[0], y: b[1], t });
      }
    }
    // Arc from where the vertex was born to its current position.
    const born = members[i].at(members[i].t0);
    if (length(sub(born, positions[i])) > 1e-9) {
      sg.arcs.push({ a: born, b: positions[i] });
    }
    members[i].active = false;
  }
}

/** Are the edges parallel and facing each other? Then their waves collide. */
function parallelOpposing(a: Edge, b: Edge): boolean {
  return (
    Math.abs(cross(a.normal, b.normal)) < 1e-9 && dot(a.normal, b.normal) < 0
  );
}

function ring(v: WVertex): WVertex[] {
  const out: WVertex[] = [v];
  let w = v.next;
  let guard = 0;
  while (w !== v) {
    out.push(w);
    w = w.next;
    if (++guard > 100_000) break;
  }
  return out;
}

function ringLength(v: WVertex): number {
  let count = 1;
  let w = v.next;
  let guard = 0;
  while (w !== v) {
    count++;
    w = w.next;
    if (++guard > 100_000) break;
  }
  return count;
}

function handleEdgeEvent(
  ev: SkeletonEvent,
  sg: SkeletonGraph,
  pushEdge: (v: WVertex, u: WVertex) => void,
  pushSplits: (v: WVertex) => void,
  register: (v: WVertex) => void,
): void {
  const v = ev.v;
  const u = ev.u!;

  // Stale event: the vertices are no longer active or no longer adjacent.
  if (!v.active || !u.active || v.next !== u) return;

  const size = ringLength(v);

  if (size <= 3) {
    // The rest of the ring converges into a single vertex.
    sg.nodes.push({ x: ev.point[0], y: ev.point[1], t: ev.t });
    for (const w of ring(v)) {
      sg.arcs.push({ a: w.at(Math.max(w.t0, 0)), b: ev.point });
      w.active = false;
    }
    return;
  }

  // Merge v and u into a new vertex.
  sg.nodes.push({ x: ev.point[0], y: ev.point[1], t: ev.t });
  sg.arcs.push({ a: v.at(v.t0), b: ev.point });
  sg.arcs.push({ a: u.at(u.t0), b: ev.point });

  let left = v;
  let right = u;
  let point = ev.point;
  left.active = false;
  right.active = false;

  // If the merge leaves two parallel edges facing each other, their
  // wavefronts have met and both vanish. The merge must then continue into
  // the neighbours — at the same time. This happens whenever a wing of a
  // rectilinear footprint closes; without it the simulation stalls there and
  // the ridge ends up in the wrong place.
  while (parallelOpposing(left.left, right.right)) {
    const nl = left.prev;
    const nr = right.next;
    if (nl === nr || !nl.active || !nr.active || nl === right || nr === left) break;

    // Extending is only allowed when the neighbours really do meet at this time.
    // Without this condition the loop would also swallow vertices of an ordinary final collapse.
    const pl = nl.at(ev.t);
    const pr = nr.at(ev.t);
    if (length(sub(pl, pr)) > 1e-6) break;

    const meeting = pl;
    sg.nodes.push({ x: meeting[0], y: meeting[1], t: ev.t });
    sg.arcs.push({ a: point, b: meeting }); // ridge between the two ends
    sg.arcs.push({ a: nl.at(nl.t0), b: meeting });
    sg.arcs.push({ a: nr.at(nr.t0), b: meeting });

    nl.active = false;
    nr.active = false;
    left = nl;
    right = nr;
    point = meeting;
  }

  const m = new WVertex(left.left, right.right, ev.t, point);
  register(m);
  m.prev = left.prev;
  m.next = right.next;
  left.prev.next = m;
  right.next.prev = m;

  pushEdge(m.prev, m);
  pushEdge(m, m.next);
  if (m.isReflex) pushSplits(m);
}

function handleSplitEvent(
  ev: SkeletonEvent,
  sg: SkeletonGraph,
  pushEdge: (v: WVertex, u: WVertex) => void,
  pushSplits: (v: WVertex) => void,
  register: (v: WVertex) => void,
  /** Active vertices across all rings — the edge may live in another one. */
  allActive: () => WVertex[],
): void {
  const v = ev.v;
  const e = ev.edge!;
  if (!v.active) return;

  // Look in the OWN ring first — there this is a split, and that is the
  // common case. Only if the edge is not there do we search the other rings;
  // there the very same relinking MERGES the rings instead, which is exactly
  // what happens when the wavefronts of the outline and a hole meet.
  let x: WVertex | null = null;
  for (const w of ring(v)) {
    if (w.right === e && w.active) {
      x = w;
      break;
    }
  }
  // Fallback search in FOREIGN rings only. Two pieces of the SAME ring never
  // meet again after a split, so joining them back would be nonsense.
  for (const w of x === null ? allActive() : []) {
    if (w.right === e && w.active && w.ringId !== v.ringId) {
      x = w;
      break;
    }
  }
  // The edge is no longer in this ring — the event is stale.
  if (x === null) return;
  const y = x.next;
  if (!y.active || y.left !== e) return;
  // Adjacent edges cannot be split.
  if (x === v || y === v) return;

  // Active zone: the point must lie within the edge's current span.
  // Endpoints ARE accepted — on axis-aligned footprints the split event lands
  // on them exactly, and rejecting them breaks L, T and U shapes.
  const px = x.at(ev.t);
  const py = y.at(ev.t);
  const segment = sub(py, px);
  const segLen2 = dot(segment, segment);
  if (segLen2 < 1e-18) return;
  const s = dot(sub(ev.point, px), segment) / segLen2;
  const tol = 1e-6;
  if (s < -tol || s > 1 + tol) return;

  sg.nodes.push({ x: ev.point[0], y: ev.point[1], t: ev.t });
  sg.arcs.push({ a: v.at(v.t0), b: ev.point });

  const prevV = v.prev;
  const nextV = v.next;

  // The ring splits in two. B1 gets the reflex vertex's left edge and the
  // split edge; B2 gets the split edge and the reflex vertex's right edge.
  const b1 = new WVertex(v.left, e, ev.t, ev.point);
  const b2 = new WVertex(e, v.right, ev.t, ev.point);
  // After a merge both rings form one wavefront — unify their origin so no
  // further cross-ring events are looked for between them.
  const mergedId = Math.min(v.ringId, x.ringId);
  b1.ringId = mergedId;
  b2.ringId = mergedId;
  if (v.ringId !== x.ringId) {
    for (const w of [...ring(v), ...ring(x)]) w.ringId = mergedId;
  }
  register(b1);
  register(b2);

  b1.prev = prevV;
  b1.next = y;
  prevV.next = b1;
  y.prev = b1;

  b2.prev = x;
  b2.next = nextV;
  x.next = b2;
  nextV.prev = b2;

  v.active = false;

  // Close a two-vertex ring right away — but ONLY AFTER emitting the arc
  // between them. Those two points are the ends of a ridge: on a rectilinear
  // wing this is exactly how one is formed. Without it the ridge is missing
  // entirely and the skeleton falls apart into disconnected pieces.
  for (const b of [b1, b2]) {
    if (!b.active) continue;
    if (ringLength(b) < 3) {
      closeRing(sg, b, ev.t);
      continue;
    }
    pushEdge(b.prev, b);
    pushEdge(b, b.next);
  }

  for (const b of [b1, b2]) {
    if (!b.active) continue;
    for (const w of ring(b)) if (w.isReflex) pushSplits(w);
  }
}

/* ----------------------------------------------------------------- Cleanup */

/**
 * Merges coincident nodes, drops zero-length and duplicate arcs.
 * Points lying on an original vertex are snapped exactly onto it.
 */
function dedupe(sg: SkeletonGraph, poly: readonly Point[]): SkeletonGraph {
  const reps: Point[] = [];

  const canon = (p: Point): Point => {
    for (const ov of poly) {
      if (Math.abs(p[0] - ov[0]) < MERGE_EPS && Math.abs(p[1] - ov[1]) < MERGE_EPS) {
        return ov;
      }
    }
    for (const r of reps) {
      if (Math.abs(p[0] - r[0]) < MERGE_EPS && Math.abs(p[1] - r[1]) < MERGE_EPS) {
        return r;
      }
    }
    const rp: Point = [p[0], p[1]];
    reps.push(rp);
    return rp;
  };

  const out: SkeletonGraph = { nodes: [], arcs: [] };

  const seenNode = new Map<string, number>();
  for (const nd of sg.nodes) {
    const c = canon([nd.x, nd.y]);
    const key = `${c[0].toFixed(6)},${c[1].toFixed(6)}`;
    const prior = seenNode.get(key);
    if (prior !== undefined) {
      // Same location, keep the smallest time — a node is born as soon as the wave reaches it.
      if (nd.t < out.nodes[prior].t) out.nodes[prior].t = nd.t;
      continue;
    }
    seenNode.set(key, out.nodes.length);
    out.nodes.push({ x: c[0], y: c[1], t: nd.t });
  }

  // Points where the skeleton may branch: nodes and footprint corners.
  const junctions: Point[] = [...out.nodes.map((n) => [n.x, n.y] as Point), ...poly];

  const seenArc = new Set<string>();
  const emit = (a: Point, b: Point): void => {
    if (Math.abs(a[0] - b[0]) < MERGE_EPS && Math.abs(a[1] - b[1]) < MERGE_EPS) return;
    const ka = `${a[0].toFixed(6)},${a[1].toFixed(6)}`;
    const kb = `${b[0].toFixed(6)},${b[1].toFixed(6)}`;
    const key = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
    if (seenArc.has(key)) return;
    seenArc.add(key);
    out.arcs.push({ a, b });
  };

  for (const arc of sg.arcs) {
    const a = canon(arc.a);
    const b = canon(arc.b);

    // A node lying inside an arc must SPLIT that arc, otherwise it would have
    // degree 2 and the graph would not be a proper tree. This happens on
    // straight ridges, where the ridge passes through a node without turning.
    const ab = sub(b, a);
    const len2 = dot(ab, ab);
    const inside: { s: number; p: Point }[] = [];
    if (len2 > MERGE_EPS) {
      for (const j of junctions) {
        const s = dot(sub(j, a), ab) / len2;
        if (s <= 1e-9 || s >= 1 - 1e-9) continue;
        const foot: Point = [a[0] + s * ab[0], a[1] + s * ab[1]];
        if (length(sub(j, foot)) > 1e-7) continue; // not on the arc
        inside.push({ s, p: canon(j) });
      }
    }

    if (inside.length === 0) {
      emit(a, b);
      continue;
    }
    inside.sort((x, y) => x.s - y.s);
    let cur = a;
    for (const { p } of inside) {
      emit(cur, p);
      cur = p;
    }
    emit(cur, b);
  }

  return out;
}

export { EPS };
