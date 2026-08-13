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
  EMPTY_BUILDING,
  summariseProject,
  type BuildingData,
  type ProjectTotals as CoreTotals,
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

/**
 * The engine's totals, with one difference: the engine hands back the raw
 * error it caught, and the interface needs a kind it can look a sentence up
 * by. Everything else is passed straight through.
 */
export type ProjectTotals = Omit<CoreTotals, 'each'> & {
  each: BuildingOutcome[];
};

/*
 * Absent means closed: everything stored before the flag existed, and
 * everything the MCP server writes, is a finished roof. Only the editor ever
 * sets it false, and only while the outline is still being clicked out.
 */
const closed = (b: BuildingData): boolean => b.points.length >= 3 && b.closed !== false;

/** Turns one building into the shape the canvas draws and edits. */
export const toCanvasState = (b: BuildingData): CanvasState => ({
  points: b.points as CanvasState['points'],
  edgeTypes: [...b.edgeTypes],
  closed: closed(b),
  ...(b.edgePitches ? { edgePitches: [...b.edgePitches] } : {}),
  ...(b.dormers ? { dormers: [...b.dormers] } : {}),
});

export function useBuildings(history: History<BuildingsState>) {
  const { buildings, active } = history.state;

  const totals = useMemo((): ProjectTotals => {
    // The arithmetic lives in the engine, so the figure here and the figure
    // the MCP server caches for the listing are the same figure.
    const core = summariseProject(buildings);
    return {
      ...core,
      each: core.each.map((o) =>
        o.ok === false
          ? { ok: false as const, reason: explainEngineError(o.error).kind }
          : o,
      ),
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
