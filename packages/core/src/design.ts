/* A project = several buildings. This module handles what an individual
 * building cannot know: when one roof stands above another, the area beneath
 * the taller one must not be counted.
 *
 * This is what professional tools do; without it, houses with a taller
 * extension, a tower or a storey above the garage come out overstated.
 */

import { signedArea, type Point } from './geom2d.ts';
import { visibleArea } from './polygon-clip.ts';
import { buildRoofFaces, type RoofFace } from './roof-faces.ts';
import { skeletonize } from './straight-skeleton.ts';

export type Building = {
  /** Name for the take-off. */
  name?: string;
  /** Roof outline (at the eave), CCW or CW — it gets normalized. */
  footprint: Point[];
  /** Pitch [°]. */
  pitchDeg: number;
  /** Eave height above ground [m]. Decides which roof sits higher. */
  eaveHeightM: number;
};

export type BuildingResult = {
  name: string;
  /** Faces at FULL area, ignoring occlusion. */
  faces: RoofFace[];
  /** Full roof area [m²]. */
  grossAreaM2: number;
  /** Area after subtracting the parts under taller roofs [m²]. */
  netAreaM2: number;
  /** How much area occlusion removed [m²]. */
  occludedAreaM2: number;
  /** Ridge height above ground [m]. */
  ridgeHeightM: number;
};

export type DesignResult = {
  buildings: BuildingResult[];
  /** Sum of full areas — what you would get ignoring occlusion. */
  grossAreaM2: number;
  /** True roof area of the whole project [m²]. */
  totalAreaM2: number;
  /** How much would be over-counted without handling occlusion [m²]. */
  occludedAreaM2: number;
};

export class DesignError extends Error {}

const rad = (deg: number) => (deg * Math.PI) / 180;

/** Highest skeleton point above the eave — from the footprint and the pitch. */
function apexAboveEave(faces: RoofFace[], polygon: Point[], pitchDeg: number): number {
  // Ridge height = greatest distance of an interior point from the eave ×
  // tan(pitch). Taken from the faces: the face vertex farthest from its own
  // footprint edge.
  let maxT = 0;
  const n = polygon.length;
  for (const f of faces) {
    const a = polygon[f.edgeIndex];
    const b = polygon[(f.edgeIndex + 1) % n];
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const len = Math.hypot(dx, dy);
    if (len < 1e-12) continue;
    for (const p of f.outline) {
      const d = Math.abs((p[0] - a[0]) * dy - (p[1] - a[1]) * dx) / len;
      if (d > maxT) maxT = d;
    }
  }
  return maxT * Math.tan(rad(pitchDeg));
}

/**
 * Computes the whole project including occlusion.
 *
 * Rule: a building is occluded by every building with a HIGHER eave. In an
 * overlap only the taller one counts — the lower roof is not physically
 * there, it ends against the taller one's wall.
 *
 * Buildings with the same eave height do not occlude each other; those should
 * be modelled as one footprint, not as two overlapping bodies.
 */
export function calculateDesign(buildings: readonly Building[]): DesignResult {
  if (buildings.length === 0) {
    throw new DesignError('The project contains no buildings.');
  }

  // Pre-compute the faces of every building.
  const prepared = buildings.map((b, i) => {
    const poly: Point[] =
      signedArea(b.footprint) < 0
        ? [...b.footprint].reverse().map(([x, y]) => [x, y] as Point)
        : b.footprint.map(([x, y]) => [x, y] as Point);

    const faces = buildRoofFaces(poly, skeletonize(poly), b.pitchDeg);
    return {
      name: b.name ?? `Building ${i + 1}`,
      polygon: poly,
      faces,
      eaveHeightM: b.eaveHeightM,
      pitchDeg: b.pitchDeg,
    };
  });

  const results: BuildingResult[] = prepared.map((p) => {
    // Only buildings with a higher eave occlude.
    const occluders = prepared
      .filter((q) => q !== p && q.eaveHeightM > p.eaveHeightM + 1e-9)
      .map((q) => q.polygon);

    const cos = Math.cos(rad(p.pitchDeg));
    let grossPlan = 0;
    let netPlan = 0;
    for (const f of p.faces) {
      grossPlan += f.planAreaM2;
      netPlan += occluders.length === 0
        ? f.planAreaM2
        : visibleArea(f.outline, occluders);
    }

    const gross = grossPlan / cos;
    const net = netPlan / cos;

    return {
      name: p.name,
      faces: p.faces,
      grossAreaM2: gross,
      netAreaM2: net,
      occludedAreaM2: gross - net,
      ridgeHeightM: p.eaveHeightM + apexAboveEave(p.faces, p.polygon, p.pitchDeg),
    };
  });

  const grossAreaM2 = results.reduce((s, r) => s + r.grossAreaM2, 0);
  const totalAreaM2 = results.reduce((s, r) => s + r.netAreaM2, 0);

  return {
    buildings: results,
    grossAreaM2,
    totalAreaM2,
    occludedAreaM2: grossAreaM2 - totalAreaM2,
  };
}
