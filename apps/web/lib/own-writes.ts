/* Which changes to this project were made by this tab.
 *
 * Every write is published to the project's event stream, and this tab is
 * subscribed to it — so its own autosave comes straight back as "someone
 * changed this project elsewhere". Every two seconds, while drawing.
 *
 * `useLiveProject` was written expecting this: it holds a `Date.now() <
 * ownWriteUntil` guard. Nothing ever set the value, so the guard never fired
 * and the banner interrupted the person who caused it.
 *
 * Module scope, not React state, because the two sides are different hooks
 * that never meet: `useProject` does the writing, `useLiveProject` does the
 * listening, and threading a callback between them through the editor would
 * make the editor responsible for a correctness detail neither of them shows
 * it. A module variable is per-tab, which is exactly the scope of the
 * question being asked.
 */

/**
 * How long after a write its own echo may still arrive.
 *
 * The event is published when the write commits and delivered over SSE within
 * milliseconds, so this only has to cover the request itself plus slack. Too
 * short and the banner comes back; too long and a colleague's change during
 * the window is missed — which is why it is seconds, not minutes.
 */
const ECHO_WINDOW_MS = 5000;

let quietUntil = 0;

/** Called around a write by this tab. */
export function markOwnWrite(): void {
  quietUntil = Date.now() + ECHO_WINDOW_MS;
}

/** Whether a change arriving now is most likely this tab's own. */
export function isOwnWrite(): boolean {
  return Date.now() < quietUntil;
}

/** Tests only: forget any recent write. */
export function resetOwnWrites(): void {
  quietUntil = 0;
}
