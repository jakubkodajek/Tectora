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
   * The area of each building is its OWN measurement — the one that honours
   * gables, courtyards, a different pitch per edge and any dormers on it.
   *
   * Occlusion cannot come from there, because no building knows what stands
   * next to it. `calculateDesign` works that out, but only for plain roofs at
   * one pitch, so taking its total outright would throw all of the above away:
   * a 12 × 8 roof with one side steepened to 60° measures 128.5 m² and came
   * back from here as 117.2 — the uniform-pitch answer — on the number
   * material is ordered from.
   *
   * So the design pass supplies the FRACTION each building keeps, not its
   * area. Both of its figures are computed at one pitch, so the cosine
   * cancels and the ratio is a plan-area ratio: exact when nothing overlaps
   * (the common case, ratio 1), and an approximation only where one roof
   * genuinely sits over another — there it assumes the hidden part is as
   * steep as the building's average, which is as close as anything short of
   * clipping the real faces gets.
   */
  const measuredOf = (i: number): number => {
    const o = each[i];
    return o.ok === true ? o.measures.totalAreaM2 : 0;
  };
  const goodIndices = buildings.map((_, i) => i).filter((i) => each[i].ok === true);

  let kept = goodIndices.map(() => 1);
  if (goodIndices.length > 1) {
    try {
      const design = calculateDesign(
        goodIndices.map((i) => ({
          name: buildings[i].name,
          footprint: buildings[i].points,
          pitchDeg: buildings[i].pitchDeg,
          eaveHeightM: buildings[i].eaveHeightM,
        })),
      );
      kept = design.buildings.map((b) =>
        b.grossAreaM2 > 0 ? b.netAreaM2 / b.grossAreaM2 : 1,
      );
    } catch {
      // A design the engine refuses still has usable per-building numbers;
      // a total without occlusion beats no total at all.
      kept = goodIndices.map(() => 1);
    }
  }

  let totalAreaM2 = 0;
  let occludedM2 = 0;
  goodIndices.forEach((i, k) => {
    const full = measuredOf(i);
    totalAreaM2 += full * kept[k];
    occludedM2 += full * (1 - kept[k]);
  });

  const sum = (pick: (m: RoofMeasures) => number): number =>
    each.reduce((s, o) => s + (o.ok === true ? pick(o.measures) : 0), 0);

  return {
    each,
    // No dormer term here on purpose: `measures.totalAreaM2` already carries
    // what its dormers add or take away.
    roofAreaM2: totalAreaM2,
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
