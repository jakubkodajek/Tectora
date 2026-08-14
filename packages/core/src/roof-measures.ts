/* Bill of quantities derived from the roof skeleton.
 *
 * Edge kinds are NOT given as input, they are derived from the geometry — so
 * the result does not depend on how the skeleton was produced (see
 * docs/web/ENGINE.md §3.3):
 *
 *   ridge  — both ends are interior skeleton nodes
 *   hip    — one end is a convex footprint corner
 *   valley — one end is a reflex (inward) footprint corner
 *   eave   — a horizontal footprint edge that is not a gable
 *   rake   — an edge of a roof face above a gable footprint edge
 *
 * Lengths are measured in 3D, i.e. along the actual roof slope.
 */

import { cross, signedArea, sub, type Point } from './geom2d.ts';
import { realignForReverse, type EdgeType } from './footprint.ts';
import { foldGables } from './gable.ts';
import { calculateDormer, sumDormers, type Dormer, type DormerTotals } from './dormer.ts';
import { intersectionArea } from './polygon-clip.ts';
import { buildRoofFaces, type RoofFace } from './roof-faces.ts';
import { skeletonize, type SkeletonGraph } from './straight-skeleton.ts';

export type SegmentKind = 'ridge' | 'hip' | 'valley' | 'rake';

export type ClassifiedSegment = {
  kind: SegmentKind;
  a: readonly [number, number, number];
  b: readonly [number, number, number];
  lengthM: number;
};

export type RoofMeasures = {
  /** True sloped roof area [m²]. */
  totalAreaM2: number;
  /** Plan projection [m²]. */
  planAreaM2: number;
  ridgeLengthM: number;
  hipLengthM: number;
  hipCount: number;
  valleyLengthM: number;
  valleyCount: number;
  /** Total length of eave edges [m]. Gable edges are not counted. */
  eavesPerimeterM: number;
  /** Total rake (verge) length [m]. */
  rakeLengthM: number;
  /** Rake length broken down per gable. */
  rakesByEdge: { edgeIndex: number; lengthM: number }[];
  /** Ridge height above the eave [m]. */
  apexHeightM: number;
  faces: RoofFace[];
  segments: ClassifiedSegment[];
  /**
   * Dormers sitting on the roof, if any.
   *
   * They are part of the roof, not a calculation beside it: their area is
   * already in `totalAreaM2`, the area they hid is already deducted, and the
   * valleys where they meet the host are already in `valleyLengthM`. This
   * field is the breakdown, not an extra to be added on.
   */
  dormers?: DormerTotals;
};

export class MeasureError extends Error {}

const rad = (d: number) => (d * Math.PI) / 180;
const keyOf = (p: Point): string => `${p[0].toFixed(6)},${p[1].toFixed(6)}`;

const len3 = (
  a: readonly [number, number, number],
  b: readonly [number, number, number],
): number => Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);

/**
 * Computes the full bill of quantities.
 *
 * @param polygon  roof outline (at the eave) in CCW order
 * @param pitchDeg pitch [°]
 * @param edgeTypes kind of every footprint edge; defaults to all eaves
 */
/**
 * Drops vertices that sit on the straight line between their neighbours.
 *
 * A point in the middle of a wall is not a corner, and the straight skeleton
 * has no bisector to give it — but it emitted one anyway, and the
 * classification counted it. A rectangle with one redundant point down the
 * south side came back with FIVE hips instead of four and 4.9 m of extra hip
 * to buy. The area was right, which is what made it invisible: only the
 * lengths were wrong, and lengths are what ridge cap and flashing are sold by.
 *
 * They arrive easily — a stray click, a template converted to a drawing, a
 * survey typed in run by run.
 *
 * A vertex is only dropped when the two edges meeting at it AGREE: same kind,
 * same pitch. When they differ, the user drew a distinction there and it is
 * not this function's business to overrule it, however geometrically odd it
 * is.
 */
function usefulVertices(
  points: readonly Point[],
  order: readonly number[],
  edgeTypes: readonly EdgeType[] | undefined,
  perEdge: readonly { pitchDeg?: number; eaveHeightM?: number }[] | undefined,
  ringStart: number,
): { points: Point[]; order: number[] } {
  const n = points.length;
  if (n < 4) return { points: [...points], order: [...order] };

  // Absolute, in metres²: the cross product of two edge vectors is twice the
  // area of the triangle they span, so this is "within a square millimetre of
  // being straight" for edges of any length.
  const STRAIGHT = 1e-6;

  const sameEdge = (a: number, b: number): boolean => {
    const typeA = edgeTypes?.[ringStart + a] ?? 'eave';
    const typeB = edgeTypes?.[ringStart + b] ?? 'eave';
    if (typeA !== typeB) return false;
    const pitchA = perEdge?.[ringStart + a]?.pitchDeg;
    const pitchB = perEdge?.[ringStart + b]?.pitchDeg;
    if (pitchA !== pitchB) return false;
    const eaveA = perEdge?.[ringStart + a]?.eaveHeightM;
    const eaveB = perEdge?.[ringStart + b]?.eaveHeightM;
    return eaveA === eaveB;
  };

  const keptPoints: Point[] = [];
  const keptOrder: number[] = [];
  for (let i = 0; i < n; i++) {
    const prev = points[(i - 1 + n) % n];
    const here = points[i];
    const next = points[(i + 1) % n];
    const cross =
      (here[0] - prev[0]) * (next[1] - here[1]) -
      (here[1] - prev[1]) * (next[0] - here[0]);

    /*
     * A point sitting ON its neighbour also has a zero cross product, and
     * dropping it here would be wrong twice over: BOTH copies look redundant,
     * so the corner disappears altogether — a rectangle with a double-clicked
     * corner measured as a triangle, half the roof, silently. Zero-length
     * edges are left alone and refused further down, with a sentence that
     * tells the user which point to delete.
     */
    const inLen = Math.hypot(here[0] - prev[0], here[1] - prev[1]);
    const outLen = Math.hypot(next[0] - here[0], next[1] - here[1]);
    if (inLen < 1e-9 || outLen < 1e-9) {
      keptPoints.push(here);
      keptOrder.push(order[i]);
      continue;
    }

    // The edge arriving at this vertex is the previous one; the edge leaving
    // is this one. Removing the vertex merges them, so they have to agree.
    const redundant =
      Math.abs(cross) < STRAIGHT && sameEdge(order[(i - 1 + n) % n], order[i]);
    if (redundant) continue;

    keptPoints.push(here);
    keptOrder.push(order[i]);
  }

  // Never reduce a ring below a triangle: a shape that collapses that far was
  // degenerate to begin with, and the engine says so in its own words.
  return keptPoints.length >= 3
    ? { points: keptPoints, order: keptOrder }
    : { points: [...points], order: [...order] };
}

export function measureRoof(
  polygon: readonly Point[],
  pitchDeg: number,
  edgeTypes?: readonly EdgeType[],
  /** Inner rings — courtyards, atria. Their edges are eaves too. */
  holes: readonly (readonly Point[])[] = [],
  /**
   * Weighted mode: pitch and eave height per INDIVIDUAL edge.
   *
   * When given, the skeleton parameter stops being horizontal distance and
   * becomes the HEIGHT above ground — otherwise faces with different pitches
   * could never meet on a shared ridge. A shallower edge propagates faster
   * (speed = cotangent of the pitch); an edge with a higher eave starts later.
   */
  perEdge?: readonly { pitchDeg?: number; eaveHeightM?: number }[],
  /** Dormers on the roof. Each names the face it stands on. */
  dormers: readonly Dormer[] = [],
): RoofMeasures {
  /*
   * Every ring is turned the way the skeleton needs it — the outline
   * counter-clockwise, the holes clockwise — so that the material always lies
   * to the left of an edge.
   *
   * Reversing a ring RE-INDEXES its edges, and anything the caller gave per
   * edge has to travel with them. `where[i]` records which of the caller's
   * indices the edge now at position i came from, so the edge types and the
   * per-edge pitches can be read through it. Skipping that does not throw:
   * the roof stays self-consistent, it is simply the wrong one, with the
   * steep side facing the wrong way.
   */
  const rings: { points: readonly Point[]; reverse: boolean }[] = [
    { points: polygon, reverse: signedArea(polygon) < 0 },
    ...holes.map((h) => ({ points: h, reverse: signedArea(h) > 0 })),
  ];

  /*
   * What the CALLER counted. Redundant vertices are dropped below, so the
   * ring the skeleton sees can be shorter than the one that arrived — and
   * `edgeTypes` was written against the one that arrived. Checking the
   * shortened count would reject perfectly good input.
   */
  const givenN = rings.reduce((total, r) => total + r.points.length, 0);
  if (edgeTypes && edgeTypes.length !== givenN) {
    throw new MeasureError(
      'The number of edge types does not match the number of footprint points.',
    );
  }

  const normalised: Point[][] = [];
  const where: number[] = [];
  let ringStart = 0;
  for (const ring of rings) {
    const size = ring.points.length;
    const order = ring.reverse
      ? realignForReverse(Array.from({ length: size }, (_, i) => i))
      : Array.from({ length: size }, (_, i) => i);
    const pts = ring.reverse
      ? [...ring.points].reverse().map(([x, y]) => [x, y] as Point)
      : ring.points.map(([x, y]) => [x, y] as Point);

    const kept = usefulVertices(pts, order, edgeTypes, perEdge, ringStart);
    normalised.push(kept.points);
    where.push(...kept.order.map((i) => ringStart + i));
    ringStart += size;
  }

  const [poly, ...holeRings] = normalised;
  const allPoints: Point[] = normalised.flat();

  const n = allPoints.length;
  const types: EdgeType[] = edgeTypes
    ? where.map((src) => edgeTypes[src])
    : Array.from({ length: n }, () => 'eave' as EdgeType);

  const weighted = perEdge !== undefined;
  const pitchByEdge = weighted
    ? where.map((src) => perEdge![src]?.pitchDeg ?? pitchDeg)
    : [];
  if (weighted) {
    // Different eave heights on ADJACENT edges mean a vertical step in the
    // eave line. That has to be modelled as an abutment to a wall, not as an
    // eave — otherwise the faces would not agree with the outline. Better to
    // say so up front.
    for (let i = 0; i < n; i++) {
      const a = perEdge![where[i]]?.eaveHeightM ?? 0;
      const b = perEdge![where[(i + 1) % n]]?.eaveHeightM ?? 0;
      if (Math.abs(a - b) > 1e-9) {
        throw new MeasureError(
          `Edges ${i} and ${(i + 1) % n} have different eave heights (${a} and ${b} m). ` +
            'A step in the eave line is not supported yet — either give every ' +
            'edge the same height, or mark the higher one as a gable.',
        );
      }
    }
  }

  const weights = weighted
    ? pitchByEdge.map((deg, i) => {
        if (!(deg > 0 && deg < 90)) {
          throw new MeasureError(
            `Pitch of edge ${i} must be between 1° and 89°, got ${deg}°.`,
          );
        }
        return {
          speed: 1 / Math.tan(rad(deg)),
          startAt: perEdge![where[i]]?.eaveHeightM ?? 0,
        };
      })
    : [];

  const raw = skeletonize(poly, holeRings, weights);
  const rawFaces = buildRoofFaces(
    poly, raw, pitchDeg, [], new Map(), holeRings, pitchByEdge,
  );

  // Gables are folded on top of the finished skeleton — the apex of the
  // triangular face moves perpendicularly onto the gable edge and the face
  // disappears.
  const folded = foldGables(allPoints, types, raw, rawFaces);
  const faces =
    folded.gableEdges.length === 0
      ? rawFaces
      : buildRoofFaces(
          poly, folded.skeleton, pitchDeg,
          folded.gableEdges, folded.splitPoints, holeRings, pitchByEdge,
        );

  const base = measureFromSkeleton(
    allPoints, types, pitchDeg, folded.skeleton, faces, folded.splitPoints,
    [poly.length, ...holeRings.map((h) => h.length)], weighted,
  );

  return dormers.length === 0 ? base : withDormers(base, poly, dormers);
}

/** Variant for callers that already computed the skeleton and the faces. */
export function measureFromSkeleton(
  poly: readonly Point[],
  types: readonly EdgeType[],
  pitchDeg: number,
  skeleton: SkeletonGraph,
  faces: RoofFace[],
  /** Apexes of folded gables; the boundary edge splits there into rakes. */
  splitPoints: ReadonlyMap<number, Point> = new Map(),
  /** Sizes of the individual rings: [outline, hole1, …]. */
  ringSizes: readonly number[] = [poly.length],
  /**
   * In weighted mode the skeleton parameter is already the height, so it is
   * not multiplied by the tangent. Unweighted, it is horizontal distance from
   * the eave.
   */
  heightIsParameter = false,
): RoofMeasures {
  const n = poly.length;
  const slope = heightIsParameter ? 1 : Math.tan(rad(pitchDeg));

  // A neighbour is ALWAYS looked up within the same ring — otherwise the last
  // outline point would join the first hole point and produce nonsense edges.
  const ringOf: number[] = [];
  const ringStart: number[] = [];
  let acc = 0;
  for (let r = 0; r < ringSizes.length; r++) {
    ringStart.push(acc);
    for (let k = 0; k < ringSizes[r]; k++) ringOf.push(r);
    acc += ringSizes[r];
  }
  const nextOf = (i: number): number => {
    const r = ringOf[i];
    return ringStart[r] + ((i - ringStart[r] + 1) % ringSizes[r]);
  };
  const prevOf = (i: number): number => {
    const r = ringOf[i];
    const sz = ringSizes[r];
    return ringStart[r] + ((i - ringStart[r] - 1 + sz) % sz);
  };

  /* --- height of every skeleton point ---------------------------------- */

  const tAt = new Map<string, number>();
  for (const p of poly) tAt.set(keyOf(p), 0); // corners sit on the eave
  for (const nd of skeleton.nodes) {
    const k = keyOf([nd.x, nd.y]);
    // Corners stay at zero even if the skeleton lists them again.
    if (!tAt.has(k)) tAt.set(k, nd.t);
  }

  const lift = (p: Point): readonly [number, number, number] => {
    const t = tAt.get(keyOf(p));
    if (t === undefined) {
      throw new MeasureError(
        `Skeleton point [${p[0]}, ${p[1]}] has no offset height.`,
      );
    }
    return [p[0], p[1], t * slope];
  };

  /* --- which corners are reflex ---------------------------------------- */

  const cornerKeys = new Set(poly.map(keyOf));
  const reflexKeys = new Set<string>();
  for (let i = 0; i < n; i++) {
    const prev = poly[prevOf(i)];
    const cur = poly[i];
    const next = poly[nextOf(i)];
    // Material lies left of every edge (outline CCW, holes CW), so the same
    // test works for the outline and for the holes.
    if (cross(sub(cur, prev), sub(next, cur)) < -1e-9) reflexKeys.add(keyOf(cur));
  }

  /* --- arc classification ---------------------------------------------- */

  const segments: ClassifiedSegment[] = [];
  let ridgeLengthM = 0;
  let hipLengthM = 0;
  let valleyLengthM = 0;
  let rakeLengthM = 0;
  const hipCorners = new Set<string>();
  const valleyCorners = new Set<string>();

  for (const arc of skeleton.arcs) {
    const ka = keyOf(arc.a);
    const kb = keyOf(arc.b);
    const a3 = lift(arc.a);
    const b3 = lift(arc.b);
    const l = len3(a3, b3);
    if (l < 1e-9) continue;

    const aCorner = cornerKeys.has(ka);
    const bCorner = cornerKeys.has(kb);
    let kind: SegmentKind;
    if (!aCorner && !bCorner) {
      // Both ends are interior nodes — the ridge part of the skeleton.
      kind = 'ridge';
    } else {
      const cornerKey = aCorner ? ka : kb;
      if (reflexKeys.has(cornerKey)) {
        kind = 'valley';
        valleyCorners.add(cornerKey);
      } else {
        kind = 'hip';
        hipCorners.add(cornerKey);
      }
    }

    if (kind === 'ridge') ridgeLengthM += l;
    else if (kind === 'hip') hipLengthM += l;
    else if (kind === 'valley') valleyLengthM += l;
    else rakeLengthM += l;

    segments.push({ kind, a: a3, b: b3, lengthM: l });
  }

  /* --- eaves and rakes -------------------------------------------------- */

  let eavesPerimeterM = 0;
  const gableEdges: number[] = [];
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[nextOf(i)];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (types[i] === 'gable') gableEdges.push(i);
    else eavesPerimeterM += len;
  }

  // A rake is the slanted edge of a gable wall. In plan it lies on the gable
  // edge; in 3D it rises from the corner (z = 0) to the gable apex. Left and
  // right cannot be told apart on a general shape, so the sum per gable is
  // reported — which is what professional take-offs do as well.
  const rakesByEdge: { edgeIndex: number; lengthM: number }[] = [];
  for (const i of gableEdges) {
    const m = splitPoints.get(i);
    if (!m) continue;
    const a = poly[i];
    const b = poly[nextOf(i)];
    const l = len3(lift(a), lift(m)) + len3(lift(b), lift(m));
    rakesByEdge.push({ edgeIndex: i, lengthM: l });
    rakeLengthM += l;
    segments.push({ kind: 'rake', a: lift(a), b: lift(m), lengthM: len3(lift(a), lift(m)) });
    segments.push({ kind: 'rake', a: lift(b), b: lift(m), lengthM: len3(lift(b), lift(m)) });
  }

  /* --- summary ---------------------------------------------------------- */

  // Faces also get a 3D boundary — the 3D view and the wall computation need it.
  for (const f of faces) {
    f.outline3D = f.outline.map((p) => lift(p));
  }

  const planAreaM2 = faces.reduce((s, f) => s + f.planAreaM2, 0);
  const totalAreaM2 = faces.reduce((s, f) => s + f.areaM2, 0);
  const apexHeightM = Math.max(0, ...skeleton.nodes.map((nd) => nd.t * slope));

  return {
    totalAreaM2,
    planAreaM2,
    ridgeLengthM,
    hipLengthM,
    hipCount: hipCorners.size,
    valleyLengthM,
    valleyCount: valleyCorners.size,
    eavesPerimeterM,
    rakeLengthM,
    rakesByEdge,
    apexHeightM,
    faces,
    segments,
  };
}


/* ------------------------------------------------------------- dormers */

/**
 * Folds dormers into the roof they stand on.
 *
 * A dormer is not a separate roof. It adds its own area, takes away the part
 * of the host face it covers, and creates valleys where the two meet. All
 * three go into the totals here, so a caller can never accidentally report the
 * roof without them or count them twice.
 */
function withDormers(
  base: RoofMeasures,
  polygon: readonly Point[],
  dormers: readonly Dormer[],
): RoofMeasures {
  const n = polygon.length;

  const results = dormers.map((d) => {
    const host = base.faces.find((f) => f.edgeIndex === d.faceIndex);
    if (!host) {
      throw new MeasureError(
        `Dormer sits on face ${d.faceIndex}, but the roof has no such face.`,
      );
    }

    // The dormer is placed in the host face's own frame: along its eave edge,
    // and up the slope from it.
    const a = polygon[d.faceIndex];
    const b = polygon[(d.faceIndex + 1) % n];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (len < 1e-9) {
      throw new MeasureError(`Face ${d.faceIndex} has a zero-length eave.`);
    }
    const along: Point = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
    // Up-slope is the inward normal: the material lies to the left of every
    // edge, because the outline runs counter-clockwise.
    const up: Point = [-along[1], along[0]];

    return calculateDormer(d, host, a, along, up);
  });

  /*
   * Two dormers cannot stand in the same place on a roof.
   *
   * Each is folded into the host face on its own — its own roof added, its own
   * patch of slope removed — so a pair that overlaps removes the shared piece
   * twice and bills two full dormers over one hole. The figures stay
   * plausible: nothing is negative, nothing throws, the take-off simply asks
   * for material that will not fit. Refusing is the engine's job here, the
   * same as it is for an outline that crosses itself.
   */
  for (let i = 0; i < results.length; i++) {
    for (let j = i + 1; j < results.length; j++) {
      if (dormers[i].faceIndex !== dormers[j].faceIndex) continue;
      const shared = intersectionArea(results[i].footprint, results[j].footprint);
      // A millimetre of overlap is two dormers drawn side by side, not two on
      // top of each other.
      if (shared > 1e-6) {
        throw new MeasureError(
          `Dormers ${i + 1} and ${j + 1} overlap on face ${dormers[i].faceIndex} ` +
            `(${shared.toFixed(2)} m² in common). Move one along the eave.`,
        );
      }
    }
  }

  const totals = sumDormers(results);

  return {
    ...base,
    totalAreaM2: base.totalAreaM2 + totals.netAreaM2,
    valleyLengthM: base.valleyLengthM + totals.valleyLengthM,
    valleyCount: base.valleyCount + 2 * totals.count,
    ridgeLengthM: base.ridgeLengthM + totals.ridgeLengthM,
    hipLengthM: base.hipLengthM + totals.hipLengthM,
    hipCount: base.hipCount + totals.items.filter((d) => d.hipLengthM > 0).length * 2,
    eavesPerimeterM: base.eavesPerimeterM + totals.eaveLengthM,
    dormers: totals,
  };
}
