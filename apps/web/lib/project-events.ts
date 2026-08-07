/* Telling an open browser tab that a project has changed underneath it.
 *
 * The scenario this exists for: a roofer has a project open, asks Claude to
 * adjust it, and the page redraws itself within half a second. Without this
 * they would be looking at stale numbers and never know.
 *
 * Deliberately in-process and deliberately lossy. A missed notification costs
 * a stale tab until the next change, which is a small price; a durable message
 * queue for this would be a lot of machinery for a redraw. On several server
 * instances a listener only hears about writes handled by its own instance —
 * when that starts to matter, this is the seam to put a real bus behind.
 */

export type ProjectEvent = {
  projectId: string;
  /** Whether the change came from an AI, so the tab can say so. */
  viaMcp: boolean;
  at: number;
};

type Listener = (e: ProjectEvent) => void;

/** Listeners per project, so a write only wakes the tabs that care. */
const listeners = new Map<string, Set<Listener>>();

export function subscribe(projectId: string, fn: Listener): () => void {
  const set = listeners.get(projectId) ?? new Set<Listener>();
  set.add(fn);
  listeners.set(projectId, set);

  return () => {
    set.delete(fn);
    if (set.size === 0) listeners.delete(projectId);
  };
}

export function publish(e: ProjectEvent): void {
  for (const fn of listeners.get(e.projectId) ?? []) {
    // One broken listener must not stop the others from hearing about it.
    try {
      fn(e);
    } catch {
      // Nothing sensible to do; the tab will catch up on its next change.
    }
  }
}

/** How many tabs are listening — used by the tests, and handy in a log. */
export const listenerCount = (projectId: string): number =>
  listeners.get(projectId)?.size ?? 0;
