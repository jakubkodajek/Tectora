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
  const presentRef = useRef(present);
  presentRef.current = present;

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

  const undo = useCallback(() => {
    setPast((p) => {
      if (p.length === 0) return p;
      const previous = p[p.length - 1];
      setFuture((f) => [presentRef.current, ...f]);
      setPresent(previous);
      return p.slice(0, -1);
    });
  }, []);

  const redo = useCallback(() => {
    setFuture((f) => {
      if (f.length === 0) return f;
      const [next, ...rest] = f;
      setPast((p) => [...p, presentRef.current]);
      setPresent(next);
      return rest;
    });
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
