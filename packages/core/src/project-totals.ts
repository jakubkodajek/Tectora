/* Adding up a project of several buildings.
 *
 * This used to live inside the editor's React hook. It cannot stay there: the
 * MCP server saves projects too, and the figure it caches for the listing has
 * to be the figure the editor shows. Two implementations of "what is the
 * total roof area" would disagree the first time either changed — and they
 * would disagree about the number a roofer orders material from.
 *
 * So the arithmetic lives here, beside the engine, as a plain function of the
 * stored shape. The hook calls it; the MCP server calls it; they cannot drift.
 */

import { calculateDesign } from './design.ts';
import { measureRoof } from './roof-measures.ts';
import type { RoofMeasures } from './roof-measures.ts';
import type { BuildingData, ProjectResult } from './project-data.ts';

/** One building's result — or why there is none. */
export type BuildingOutcome =
  | { ok: true; measures: RoofMeasures }
  /** The engine refused it. `error` is the raw message, for the caller to map. */
  | { ok: false; error: Error }
  /** Nothing to compute: the outline is not closed yet. */
  | { ok: null };

export type ProjectTotals = ProjectResult & {
  /** Per building, in the same order as the input. */
  each: BuildingOutcome[];
  /** Roof area hidden underneath a taller building [m²]. */
  occludedM2: number;
  /** Indices of the buildings that did not compute. Left out of the totals. */
  failed: number[];
};

/*
 * A half-drawn outline is not a roof. `closed` is absent on everything stored
 * before the field existed and on everything the MCP writes, and all of that
 * is finished work — so absent means closed, and only an explicit false is
 * treated as still being drawn.
 */
const isClosed = (b: BuildingData): boolean =>
  b.points.length >= 3 && b.closed !== false;

/** Measures one building, dormers and per-edge pitches included. */
export function measureBuilding(b: BuildingData): BuildingOutcome {
  if (!isClosed(b)) return { ok: null };
  try {
    // Per-edge pitches are only passed when at least one edge actually
    // differs, so the ordinary roof keeps the plain, unweighted skeleton.
    const perEdge = b.edgePitches?.some((p) => p != null)
      ? b.points.map((_, i) => ({ pitchDeg: b.edgePitches?.[i] ?? b.pitchDeg }))
      : undefined;
    return {
      ok: true,
      measures: measureRoof(
        b.points,
        b.pitchDeg,
        b.edgeTypes,
        [],
        perEdge,
        b.dormers ?? [],
      ),
    };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e : new Error(String(e)) };
  }
}

export function summariseProject(
  buildings: readonly BuildingData[],
): ProjectTotals {
  const each = buildings.map(measureBuilding);
  const failed = each.flatMap((o, i) => (o.ok === false ? [i] : []));
  const good = buildings.filter((_, i) => each[i].ok === true);

  /*
   * Occlusion is a property of the design, not of any one building, so it is
   * computed over the whole set rather than summed. A design the engine
   * refuses falls back to a plain sum — a number without occlusion beats no
   * number at all, and the per-building results are still right.
   */
  let occludedM2 = 0;
  let totalAreaM2 = 0;
  if (good.length > 0) {
    try {
      const design = calculateDesign(
        good.map((b) => ({
          name: b.name,
          footprint: b.points,
          pitchDeg: b.pitchDeg,
          eaveHeightM: b.eaveHeightM,
        })),
      );
      totalAreaM2 = design.totalAreaM2;
      occludedM2 = design.occludedAreaM2;
    } catch {
      totalAreaM2 = each.reduce(
        (s, o) => s + (o.ok === true ? o.measures.totalAreaM2 : 0),
        0,
      );
    }
  }

  const sum = (pick: (m: RoofMeasures) => number): number =>
    each.reduce((s, o) => s + (o.ok === true ? pick(o.measures) : 0), 0);

  return {
    each,
    // Occlusion is only resolved for the plain roofs, so what the dormers add
    // is put back on top of the design total.
    roofAreaM2: totalAreaM2 + sum((m) => m.dormers?.netAreaM2 ?? 0),
    planAreaM2: sum((m) => m.planAreaM2),
    ridgeM: sum((m) => m.ridgeLengthM),
    hipCount: sum((m) => m.hipCount),
    hipM: sum((m) => m.hipLengthM),
    valleyCount: sum((m) => m.valleyCount),
    valleyM: sum((m) => m.valleyLengthM),
    eavesM: sum((m) => m.eavesPerimeterM),
    rakeM: sum((m) => m.rakeLengthM),
    // The tallest ridge in the project stands above the ground, not above its
    // own eave — a dormer on a bungalow is not taller than a two-storey house.
    apexHeightM: Math.max(
      0,
      ...each.map((o, i) =>
        o.ok === true ? o.measures.apexHeightM + buildings[i].eaveHeightM : 0,
      ),
    ),
    occludedM2,
    failed,
  };
}
