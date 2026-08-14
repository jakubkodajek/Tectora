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
  EMPTY_BUILDING,
  parseProjectData,
  PROJECT_DATA_VERSION,
  type BuildingData,
  type ProjectData,
  type ProjectResult,
} from '@tectora/core';
import { getProjectAction, saveProjectAction } from '@/lib/actions';
import { markOwnWrite } from '@/lib/own-writes';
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

/*
 * The totals the editor holds and the result the listing stores used to be
 * two shapes with a converter between them. They are one shape now: the
 * engine's `summariseProject` returns exactly what gets persisted, so the
 * converter had nothing left to convert.
 */
export type Totals = ProjectResult;

/** The ten numbers the column is for, and nothing that came with them. */
const onlyTotals = (t: Totals): ProjectResult => ({
  roofAreaM2: t.roofAreaM2,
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

/**
 * @param untitled What an unnamed project is saved as. It comes from the
 *   caller because it is PERSISTED — an English user's untitled project
 *   should not be called "Bez názvu" for ever after — and the hook has no
 *   business reaching for the dictionary itself.
 */
export function useProject(projectId: string | null, untitled = 'Bez názvu') {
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
        failedToLoad.current = true;
        setLoading(false);
        return;
      }
      failedToLoad.current = false;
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

  /*
   * Two separate questions, which used to be one.
   *
   * `latest` is WHAT to write — the newest geometry, kept in a ref so the
   * debounce timer always sees it without being rebuilt on every keystroke.
   * `dirty` is WHETHER anything needs writing.
   *
   * They were the same ref before, and so changing only the name, the note or
   * the location never saved: those do not touch the geometry, nothing was
   * queued, and `writeNow` returned early — reporting success. The Save button
   * and Ctrl+S both did nothing, quietly.
   */
  const latest = useRef<{
    buildings: BuildingData[];
    totals: Totals | null;
  } | null>(null);
  const dirty = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const metaRef = useRef(meta);
  metaRef.current = meta;
  /** Read by `writeNow`, which is a callback and cannot see the state. */
  const failedToLoad = useRef(false);
  const untitledRef = useRef(untitled);
  untitledRef.current = untitled;

  const writeNow = useCallback(async (): Promise<boolean> => {
    /*
     * A project we were asked to open and could not is not a blank canvas to
     * start drawing on. Writing anything now would take the create branch —
     * there is no id — and quietly fork a SECOND project while the one the
     * user asked for sits untouched behind whatever went wrong.
     */
    if (failedToLoad.current) return false;
    if (!dirty.current) return true;
    const payload = latest.current;
    dirty.current = false;
    if (timer.current) clearTimeout(timer.current);

    setSave({ kind: 'saving' });
    // Marked before AND after: the event is published while the request is in
    // flight, and the echo can land either side of it settling.
    markOwnWrite();
    const m = metaRef.current;
    const r = await saveProjectAction({
      ...(m.id ? { id: m.id } : {}),
      name: m.name.trim() || untitledRef.current,
      note: m.note,
      locationName: m.location.trim() || null,
      lat: m.lat ?? null,
      lon: m.lon ?? null,
      // A project whose geometry was never queued is one where only the name
      // or the location was typed. It still deserves to be saved.
      data: {
        version: PROJECT_DATA_VERSION,
        buildings: payload?.buildings ?? [{ ...EMPTY_BUILDING }],
      } as ProjectData,
      // Narrowed here, on purpose. `ProjectTotals` is a superset of
      // `ProjectResult` — it also carries `each[].measures`, with every face's
      // 3D outline and every classified segment — and TypeScript accepts the
      // superset happily. So a trivial two-building project wrote about 4 kB
      // where 240 bytes were meant, on every two-second autosave, into a
      // column the listing reads in full. The MCP server already narrowed;
      // this side did not.
      result: payload?.totals ? onlyTotals(payload.totals) : null,
    });

    if (!r.ok) {
      setSave({ kind: 'error', code: r.error });
      // Still unsaved, so the next attempt tries again.
      dirty.current = true;
      return false;
    }

    markOwnWrite();
    // A new project has just been given an id; keep it for later saves.
    if (!metaRef.current.id) setMeta((v) => ({ ...v, id: r.data.id }));
    setSave({ kind: 'saved', at: new Date() });
    return true;
  }, []);

  const debounce = useCallback(() => {
    dirty.current = true;
    setSave({ kind: 'dirty' });
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => void writeNow(), AUTOSAVE_DELAY_MS);
  }, [writeNow]);

  /** Queues a save. The geometry is written once it has stopped changing. */
  const queue = useCallback(
    (buildings: BuildingData[], totals: Totals | null) => {
      latest.current = { buildings, totals };
      debounce();
    },
    [debounce],
  );

  /*
   * The name, the note and the location live in this hook, so it can notice
   * them changing itself rather than asking the editor to remember to say so.
   * Skipped while the project is still arriving, or the freshly loaded values
   * would be written straight back.
   */
  const firstMeta = useRef(true);
  useEffect(() => {
    if (loading) return;
    if (firstMeta.current) {
      firstMeta.current = false;
      return;
    }
    debounce();
  }, [meta.name, meta.note, meta.location, meta.lat, meta.lon, loading, debounce]);

  /** Renames without touching the geometry, so no version is recorded. */
  const rename = useCallback(async (name: string) => {
    setMeta((v) => ({ ...v, name }));
    const id = metaRef.current.id;
    if (!id) return;
    setSave({ kind: 'saving' });
    markOwnWrite();
    const r = await saveProjectAction({ id, name: name.trim() || untitledRef.current });
    markOwnWrite();
    setSave(
      r.ok ? { kind: 'saved', at: new Date() } : { kind: 'error', code: r.error },
    );
  }, []);

  // A pending save must not be lost by navigating away.
  useEffect(() => {
    const onLeave = (e: BeforeUnloadEvent) => {
      if (dirty.current) e.preventDefault();
    };
    window.addEventListener('beforeunload', onLeave);
    return () => {
      window.removeEventListener('beforeunload', onLeave);
      if (timer.current) clearTimeout(timer.current);
    };
  }, []);

  return { meta, setMeta, loadedAll, loading, loadError, save, queue, writeNow, rename };
}
