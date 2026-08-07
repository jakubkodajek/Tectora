'use client';

/* A project of several buildings.
 *
 * The engine has always been able to compute a design of several buildings,
 * including one roof shading another. What was missing was somewhere for the
 * editor to keep them.
 *
 * The rule that shapes this: **one building is active, the rest are context.**
 * Every tool acts on the active one; the others are drawn dimmed so the user
 * can see how they fit together without editing them by accident.
 */

import { useCallback, useMemo } from 'react';
import {
  calculateDesign,
  EMPTY_BUILDING,
  measureRoof,
  type BuildingData,
  type DesignResult,
  type RoofMeasures,
} from '@tectora/core';
import { explainEngineError, type EngineErrorKind } from '@/lib/engine-errors';
import type { CanvasState } from '@/components/editor/roof-canvas';
import type { History } from '@/lib/use-history';

export type BuildingsState = {
  buildings: BuildingData[];
  /** Index of the building every tool acts on. */
  active: number;
};

export const ONE_BUILDING: BuildingsState = {
  buildings: [{ ...EMPTY_BUILDING }],
  active: 0,
};

/** What a single building came out as — or why it did not. */
export type BuildingOutcome =
  | { ok: true; measures: RoofMeasures }
  | { ok: false; reason: EngineErrorKind }
  | { ok: null };

export type ProjectTotals = {
  /** Per building, in the same order. */
  each: BuildingOutcome[];
  /** Sum over the buildings that computed, with occlusion resolved. */
  totalAreaM2: number;
  planAreaM2: number;
  ridgeM: number;
  hipCount: number;
  hipM: number;
  valleyCount: number;
  valleyM: number;
  eavesM: number;
  rakeM: number;
  apexHeightM: number;
  /** Area hidden under a taller roof — reported so it is not a silent loss. */
  occludedM2: number;
  /** Buildings that did not compute, by index. Left out of the totals. */
  failed: number[];
};

const closed = (b: BuildingData): boolean => b.points.length >= 3;

/** Turns one building into the shape the canvas draws and edits. */
export const toCanvasState = (b: BuildingData): CanvasState => ({
  points: b.points as CanvasState['points'],
  edgeTypes: [...b.edgeTypes],
  closed: closed(b),
  ...(b.edgePitches ? { edgePitches: [...b.edgePitches] } : {}),
  ...(b.dormers ? { dormers: [...b.dormers] } : {}),
});

function measureOne(b: BuildingData): BuildingOutcome {
  if (!closed(b)) return { ok: null };
  try {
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
    return { ok: false, reason: explainEngineError(e).kind };
  }
}

export function useBuildings(history: History<BuildingsState>) {
  const { buildings, active } = history.state;

  const totals = useMemo((): ProjectTotals => {
    const each = buildings.map(measureOne);
    const failed = each.flatMap((o, i) => (o.ok === false ? [i] : []));

    const good = buildings.filter((_, i) => each[i].ok === true);

    // Occlusion only matters between buildings, so it is computed over the
    // whole design rather than summed per building. A design that the engine
    // refuses falls back to a plain sum — better a number without occlusion
    // than no number at all.
    let occludedM2 = 0;
    let totalAreaM2 = 0;
    if (good.length > 0) {
      let design: DesignResult | null = null;
      try {
        design = calculateDesign(
          good.map((b, i) => ({
            name: b.name,
            footprint: b.points,
            pitchDeg: b.pitchDeg,
            eaveHeightM: b.eaveHeightM,
          })),
        );
      } catch {
        design = null;
      }
      if (design) {
        totalAreaM2 = design.totalAreaM2;
        occludedM2 = design.occludedAreaM2;
      } else {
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
      // Occlusion is only resolved for the plain roofs; dormers and per-edge
      // pitches live in the individual results, so their difference is added on.
      totalAreaM2:
        totalAreaM2 +
        sum((m) => m.dormers?.netAreaM2 ?? 0),
      planAreaM2: sum((m) => m.planAreaM2),
      ridgeM: sum((m) => m.ridgeLengthM),
      hipCount: sum((m) => m.hipCount),
      hipM: sum((m) => m.hipLengthM),
      valleyCount: sum((m) => m.valleyCount),
      valleyM: sum((m) => m.valleyLengthM),
      eavesM: sum((m) => m.eavesPerimeterM),
      rakeM: sum((m) => m.rakeLengthM),
      apexHeightM: Math.max(
        0,
        ...each.map((o, i) =>
          o.ok === true ? o.measures.apexHeightM + buildings[i].eaveHeightM : 0,
        ),
      ),
      occludedM2,
      failed,
    };
  }, [buildings]);

  const setActive = useCallback(
    (index: number) => {
      if (index < 0 || index >= buildings.length) return;
      history.commit({ ...history.state, active: index });
    },
    [buildings.length, history],
  );

  /** Applies a change to the active building. */
  const updateActive = useCallback(
    (patch: Partial<BuildingData>, commit = true) => {
      const next = buildings.map((b, i) => (i === active ? { ...b, ...patch } : b));
      const state = { ...history.state, buildings: next };
      if (commit) history.commit(state);
      else history.replace(state);
    },
    [active, buildings, history],
  );

  const add = useCallback(() => {
    history.commit({
      buildings: [...buildings, { ...EMPTY_BUILDING }],
      active: buildings.length,
    });
  }, [buildings, history]);

  const remove = useCallback(
    (index: number) => {
      // A project always has at least one building; removing the last one
      // empties it instead of leaving nothing to draw on.
      if (buildings.length === 1) {
        history.commit({ buildings: [{ ...EMPTY_BUILDING }], active: 0 });
        return;
      }
      const next = buildings.filter((_, i) => i !== index);
      history.commit({
        buildings: next,
        active: Math.min(active, next.length - 1),
      });
    },
    [active, buildings, history],
  );

  const rename = useCallback(
    (index: number, name: string) => {
      history.commit({
        ...history.state,
        buildings: buildings.map((b, i) => (i === index ? { ...b, name } : b)),
      });
    },
    [buildings, history],
  );

  return { buildings, active, totals, setActive, updateActive, add, remove, rename };
}
