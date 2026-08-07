'use client';

/* Loading and saving a project from the editor.
 *
 * Two rules shaped this:
 *
 * 1. **Losing work is the worst outcome.** So it autosaves, and a failed save
 *    is visible rather than swallowed — the user must never believe something
 *    is stored when it is not.
 * 2. **A version per mouse move would bury the history.** `updateProject`
 *    records a version whenever `data` changes, so geometry is only sent once
 *    it has settled, and a rename sends the name alone.
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import {
  parseProjectData,
  PROJECT_DATA_VERSION,
  type BuildingData,
  type ProjectData,
  type ProjectResult,
} from '@tectora/core';
import { getProjectAction, saveProjectAction } from '@/lib/actions';
import type { ServerErrorCode } from './server-errors';

/** How long the geometry must sit still before it is written. */
const AUTOSAVE_DELAY_MS = 2000;

export type SaveState =
  | { kind: 'idle' }
  | { kind: 'dirty' }
  | { kind: 'saving' }
  | { kind: 'saved'; at: Date }
  | { kind: 'error'; code: ServerErrorCode };

export type ProjectMeta = {
  id: string | null;
  name: string;
  note: string;
  location: string;
  /** Coordinates, when the location came from the suggestions. */
  lat?: number | null;
  lon?: number | null;
};

const EMPTY_META: ProjectMeta = { id: null, name: '', note: '', location: '' };

/** The project's own totals, in the shape the listing reads. */
export type Totals = {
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
};

export const toProjectResult = (t: Totals): ProjectResult => ({
  roofAreaM2: t.totalAreaM2,
  planAreaM2: t.planAreaM2,
  ridgeM: t.ridgeM,
  hipCount: t.hipCount,
  hipM: t.hipM,
  valleyCount: t.valleyCount,
  valleyM: t.valleyM,
  eavesM: t.eavesM,
  rakeM: t.rakeM,
  apexHeightM: t.apexHeightM,
});

export function useProject(projectId: string | null) {
  const [meta, setMeta] = useState<ProjectMeta>(EMPTY_META);
  const [loadedAll, setLoadedAll] = useState<BuildingData[] | null>(null);
  const [loading, setLoading] = useState(Boolean(projectId));
  const [loadError, setLoadError] = useState<ServerErrorCode | null>(null);
  const [save, setSave] = useState<SaveState>({ kind: 'idle' });

  /* --- loading ---------------------------------------------------------- */

  useEffect(() => {
    if (!projectId) {
      setLoadedAll(null);
      setMeta(EMPTY_META);
      setLoading(false);
      return;
    }

    let live = true;
    setLoading(true);
    setLoadError(null);

    getProjectAction(projectId).then((r) => {
      if (!live) return;
      if (!r.ok) {
        setLoadError(r.error);
        setLoading(false);
        return;
      }
      const p = r.data;
      setMeta({
        id: p.id,
        name: p.name,
        note: p.note ?? '',
        location: p.locationName ?? '',
        lat: p.lat,
        lon: p.lon,
      });
      setLoadedAll(parseProjectData(p.data).buildings);
      setLoading(false);
    });

    return () => {
      live = false;
    };
  }, [projectId]);

  /* --- saving ----------------------------------------------------------- */

  // Held in a ref so the debounce timer always writes the newest state without
  // being re-created on every keystroke.
  const pending = useRef<{
    buildings: BuildingData[];
    totals: Totals | null;
  } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const metaRef = useRef(meta);
  metaRef.current = meta;

  const writeNow = useCallback(async (): Promise<boolean> => {
    const payload = pending.current;
    if (!payload) return true;
    pending.current = null;
    if (timer.current) clearTimeout(timer.current);

    setSave({ kind: 'saving' });
    const m = metaRef.current;
    const r = await saveProjectAction({
      ...(m.id ? { id: m.id } : {}),
      name: m.name.trim() || 'Bez názvu',
      note: m.note,
      locationName: m.location.trim() || null,
      lat: m.lat ?? null,
      lon: m.lon ?? null,
      data: { version: PROJECT_DATA_VERSION, buildings: payload.buildings } as ProjectData,
      result: payload.totals ? toProjectResult(payload.totals) : null,
    });

    if (!r.ok) {
      setSave({ kind: 'error', code: r.error });
      // The payload goes back so the next attempt still has it.
      pending.current = payload;
      return false;
    }

    // A new project has just been given an id; keep it for later saves.
    if (!metaRef.current.id) setMeta((v) => ({ ...v, id: r.data.id }));
    setSave({ kind: 'saved', at: new Date() });
    return true;
  }, []);

  /** Queues a save. The geometry is written once it has stopped changing. */
  const queue = useCallback(
    (buildings: BuildingData[], totals: Totals | null) => {
      pending.current = { buildings, totals };
      setSave({ kind: 'dirty' });
      if (timer.current) clearTimeout(timer.current);
      timer.current = setTimeout(() => void writeNow(), AUTOSAVE_DELAY_MS);
    },
    [writeNow],
  );

  /** Renames without touching the geometry, so no version is recorded. */
  const rename = useCallback(async (name: string) => {
    setMeta((v) => ({ ...v, name }));
    const id = metaRef.current.id;
    if (!id) return;
    setSave({ kind: 'saving' });
    const r = await saveProjectAction({ id, name: name.trim() || 'Bez názvu' });
    setSave(
      r.ok ? { kind: 'saved', at: new Date() } : { kind: 'error', code: r.error },
    );
  }, []);

  // A pending save must not be lost by navigating away.
  useEffect(() => {
    const onLeave = (e: BeforeUnloadEvent) => {
      if (pending.current) e.preventDefault();
    };
    window.addEventListener('beforeunload', onLeave);
    return () => {
      window.removeEventListener('beforeunload', onLeave);
      if (timer.current) clearTimeout(timer.current);
    };
  }, []);

  return { meta, setMeta, loadedAll, loading, loadError, save, queue, writeNow, rename };
}
