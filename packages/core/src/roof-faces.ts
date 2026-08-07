/* Splitting the roof skeleton into individual planes.
 *
 * Approach: build a planar subdivision from the footprint edges and skeleton
 * arcs, then trace its interior faces by walking half-edges. Every footprint
 * edge yields exactly one roof face — the region swept by its wavefront.
 *
 * Tracing from the graph is more reliable than following the simulation:
 * it does not depend on the order events happened in, and it can be verified
 * directly — the plan projections of all faces must sum to the footprint area.
 */

import { signedArea, type Point } from './geom2d.ts';
import type { SkeletonGraph } from './straight-skeleton.ts';

export type RoofFace = {
  /** Index of the footprint edge that created this face. */
  edgeIndex: number;
  /** Face boundary in plan, counter-clockwise. */
  outline: Point[];
  /** Plan projection of the area [m²]. */
  planAreaM2: number;
  /** Pitch of the face [°]. */
  pitchDeg: number;
  /** True sloped area [m²] = projection ÷ cos(pitch). */
  areaM2: number;
  /**
   * Face boundary in 3D, in the same order as `outline`.
   * Filled in by the measurement step — only there is each point's height known.
   */
  outline3D?: readonly (readonly [number, number, number])[];
};

export class FaceBuildError extends Error {}

/** Coordinates rounded into a key — after dedupe the skeleton is consistent. */
const key = (p: Point): string => `${p[0].toFixed(6)},${p[1].toFixed(6)}`;

type HalfEdge = {
  from: string;
  to: string;
  angle: number;
  /** Index of the footprint edge, if this half-edge lies on the boundary. */
  boundaryEdge: number | null;
  visited: boolean;
  twin: HalfEdge;
};

/**
 * Builds the roof faces.
 *
 * @param polygon footprint in CCW order
 * @param skeleton skeleton from `skeletonize`
 * @param pitchDeg roof pitch in degrees
 */
export function buildRoofFaces(
  polygon: readonly Point[],
  skeleton: SkeletonGraph,
  pitchDeg: number,
  /** Edges expected to have no face — typically folded gables. */
  skipEdges: readonly number[] = [],
  /** Points where a boundary edge splits (apex of a folded gable). */
  splitPoints: ReadonlyMap<number, Point> = new Map(),
  /** Inner rings — courtyards. Their interior is not roof. */
  holes: readonly (readonly Point[])[] = [],
  /** Pitch of each edge [°]. When absent, `pitchDeg` applies to all. */
  pitchByEdge: readonly number[] = [],
): RoofFace[] {
  if (!(pitchDeg > 0 && pitchDeg < 90)) {
    throw new FaceBuildError(`Pitch must be between 1° and 89°, got ${pitchDeg}°.`);
  }

  const n = polygon.length;
  // Hole edges are indexed after the outline edges.
  const ringsAll: readonly Point[][] = [
    polygon.map(([x, y]) => [x, y] as Point),
    ...holes.map((h) => h.map(([x, y]) => [x, y] as Point)),
  ];
  const holeKeySets = holes.map((h) => new Set(h.map((p) => key(p))));
  const points = new Map<string, Point>();
  const outgoing = new Map<string, HalfEdge[]>();

  const addPoint = (p: Point): string => {
    const k = key(p);
    if (!points.has(k)) {
      points.set(k, p);
      outgoing.set(k, []);
    }
    return k;
  };

  const addSegment = (a: Point, b: Point, boundaryEdge: number | null): void => {
    const ka = addPoint(a);
    const kb = addPoint(b);
    if (ka === kb) return;
    const ab = { from: ka, to: kb, boundaryEdge, visited: false } as Partial<HalfEdge>;
    const ba = { from: kb, to: ka, boundaryEdge: null, visited: false } as Partial<HalfEdge>;
    ab.angle = Math.atan2(b[1] - a[1], b[0] - a[0]);
    ba.angle = Math.atan2(a[1] - b[1], a[0] - b[0]);
    ab.twin = ba as HalfEdge;
    ba.twin = ab as HalfEdge;
    outgoing.get(ka)!.push(ab as HalfEdge);
    outgoing.get(kb)!.push(ba as HalfEdge);
  };

  // Boundary: every footprint edge carries its own index. A gable edge splits
  // at the point the apex folded onto — it becomes two rake edges.
  let edgeIdx = 0;
  for (const ring of ringsAll) {
    for (let i = 0; i < ring.length; i++) {
      const a = ring[i];
      const b = ring[(i + 1) % ring.length];
      const split = splitPoints.get(edgeIdx);
      if (split) {
        addSegment(a, split, edgeIdx);
        addSegment(split, b, edgeIdx);
      } else {
        addSegment(a, b, edgeIdx);
      }
      edgeIdx++;
    }
  }
  const totalEdges = edgeIdx;
  // The skeleton inside.
  for (const arc of skeleton.arcs) {
    addSegment(arc.a, arc.b, null);
  }

  // Sort half-edges around every node by angle.
  for (const list of outgoing.values()) {
    list.sort((x, y) => x.angle - y.angle);
  }

  /** Next half-edge when walking the face on the left. */
  const nextHalfEdge = (h: HalfEdge): HalfEdge => {
    const list = outgoing.get(h.to)!;
    const back = h.twin;
    const idx = list.indexOf(back);
    // One step clockwise from the return half-edge.
    return list[(idx - 1 + list.length) % list.length];
  };

  const skipSet = new Set(skipEdges);
  const faces: RoofFace[] = [];

  for (const list of outgoing.values()) {
    for (const start of list) {
      if (start.visited) continue;

      // Trace one cycle.
      const cycle: HalfEdge[] = [];
      let h = start;
      let guard = 0;
      do {
        h.visited = true;
        cycle.push(h);
        h = nextHalfEdge(h);
        if (++guard > 100_000) {
          throw new FaceBuildError('Face tracing did not terminate.');
        }
      } while (h !== start);

      const outline = cycle.map((e) => points.get(e.from)!);
      const area = signedArea(outline);

      // The outer face is walked clockwise → negative. Skip it.
      if (area <= 0) continue;

      // The interior of a hole is a positive cycle too, but it is not roof.
      const cycleKeys = new Set(cycle.map((e) => e.from));
      if (holeKeySets.some((hk) =>
        hk.size === cycleKeys.size && [...hk].every((k) => cycleKeys.has(k))
      )) {
        continue;
      }

      // A face must grow from exactly one EAVE edge. It may touch several
      // folded gable edges — those are its rake edges.
      const onBoundary = cycle.filter((e) => e.boundaryEdge !== null);
      const fromEave = onBoundary.filter((e) => !skipSet.has(e.boundaryEdge!));
      if (fromEave.length !== 1) {
        throw new FaceBuildError(
          `A face does not grow from exactly one eave edge (it has ${fromEave.length}). ` +
            'The skeleton for this shape is not usable.',
        );
      }

      const ei = fromEave[0].boundaryEdge!;
      // Every face is converted using ITS OWN pitch — in a weighted skeleton
      // the pitch differs from edge to edge.
      const facePitch = pitchByEdge[ei] ?? pitchDeg;
      faces.push({
        edgeIndex: ei,
        outline,
        planAreaM2: area,
        pitchDeg: facePitch,
        areaM2: area / Math.cos((facePitch * Math.PI) / 180),
      });
    }
  }

  /* --- self-check ------------------------------------------------------ */

  const expected = totalEdges - skipEdges.length;
  if (faces.length !== expected) {
    throw new FaceBuildError(
      `Expected ${expected} roof faces, produced ${faces.length}.`,
    );
  }

  const covered = faces.reduce((s, f) => s + f.planAreaM2, 0);
  const total =
    Math.abs(signedArea(polygon)) -
    holes.reduce((s, h) => s + Math.abs(signedArea(h)), 0);
  // The faces must cover the footprint exactly, with no gap and no overlap.
  if (Math.abs(covered - total) > 1e-6 * Math.max(1, total)) {
    throw new FaceBuildError(
      `Faces do not cover the footprint: sum ${covered.toFixed(6)} m², ` +
        `footprint ${total.toFixed(6)} m².`,
    );
  }

  const seen = new Set(faces.map((f) => f.edgeIndex));
  if (seen.size !== expected) {
    throw new FaceBuildError('Some footprint edge has no roof face.');
  }
  for (const i of skipEdges) {
    if (seen.has(i)) {
      throw new FaceBuildError(
        `A roof face remained over folded gable edge ${i}.`,
      );
    }
  }

  return faces;
}
