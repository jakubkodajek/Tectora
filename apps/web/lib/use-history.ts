'use client';

/* Undo and redo.
 *
 * The one rule that shapes this: **dragging a point is a single step**, not a
 * step per pixel. Otherwise Ctrl+Z becomes useless — the user presses it and
 * the point crawls back a fraction of a millimetre.
 *
 * So there are two ways to change the state. `commit` starts a new step;
 * `replace` overwrites the step in progress. A drag commits once, on the first
 * movement, and replaces from then on.
 */

import { useCallback, useRef, useState } from 'react';

/** How far back one can go. Deep enough for a work session, bounded for memory. */
const LIMIT = 100;

export type History<T> = {
  state: T;
  /** Starts a new undo step. */
  commit: (next: T) => void;
  /** Overwrites the current step — used while a drag is in flight. */
  replace: (next: T) => void;
  /** Throws away the whole history and starts over from `next`. */
  reset: (next: T) => void;
  undo: () => void;
  redo: () => void;
  canUndo: boolean;
  canRedo: boolean;
};

export function useHistory<T>(initial: T): History<T> {
  const [past, setPast] = useState<T[]>([]);
  const [present, setPresent] = useState<T>(initial);
  const [future, setFuture] = useState<T[]>([]);

  // Read inside callbacks without making them depend on the value.
  /*
   * The three stacks, mirrored into refs. `undo` and `redo` are stable
   * callbacks — they have to be, or every keystroke would rebuild the
   * shortcut listener — so they cannot close over the state; and reading it
   * from inside an updater is what made StrictMode duplicate the history.
   */
  const presentRef = useRef(present);
  presentRef.current = present;
  const pastRef = useRef(past);
  pastRef.current = past;
  const futureRef = useRef(future);
  futureRef.current = future;

  const commit = useCallback((next: T) => {
    setPast((p) => [...p, presentRef.current].slice(-LIMIT));
    setPresent(next);
    // A new change abandons whatever was undone — the usual editor behaviour.
    setFuture([]);
  }, []);

  const replace = useCallback((next: T) => {
    setPresent(next);
  }, []);

  const reset = useCallback((next: T) => {
    setPast([]);
    setPresent(next);
    setFuture([]);
  }, []);

  /*
   * Read the ref, then set all three stacks — rather than setting two of them
   * from inside the third's updater.
   *
   * React may call an updater more than once for the same click (StrictMode
   * does it deliberately, to surface exactly this), and the nested setters
   * ran again with it: one undo pushed two entries onto the redo stack. The
   * refs already hold the current value, so nothing needs to be read from
   * inside an updater at all.
   */
  const undo = useCallback(() => {
    const p = pastRef.current;
    if (p.length === 0) return;
    setFuture((f) => [presentRef.current, ...f]);
    setPresent(p[p.length - 1]);
    setPast(p.slice(0, -1));
  }, []);

  const redo = useCallback(() => {
    const f = futureRef.current;
    if (f.length === 0) return;
    const [next, ...rest] = f;
    setPast((p) => [...p, presentRef.current]);
    setPresent(next);
    setFuture(rest);
  }, []);

  return {
    state: present,
    commit,
    replace,
    reset,
    undo,
    redo,
    canUndo: past.length > 0,
    canRedo: future.length > 0,
  };
}
