// How often and how long the editor tries and waits (saves, calculations,
// history reads, the Revert and put-back press).

/** Outside saves merged in a row before a save gives up (`save_conflict`). */
export const SAVE_TRIES = 5;
/** How long a calculation runs before it is marked as pending, ms [no source: editor choice]. */
export const PENDING_MS = 250;
/** How long after a failed read of history or review it is tried once more, ms. */
export const ACTIVITY_RETRY_MS = 1500;
/**
 * How long (ms) a press of Revert or the put-back waits for the edits
 * made before it to be answered by the core and saved: the core's own
 * wait for the job's lock (store/mod.rs `action_wait`). Past it the press
 * gives up with `busy` and changes nothing (ERR-1102).
 */
export const PREPARE_MS = 3000;
/**
 * The budget of this press. Only the dev build (the E2E run) reads a
 * longer one a test set on `window.__e2e.prepareMs`, for the tests whose
 * steps inside the budget are wall-clock (TEST-1306); a release build
 * always waits PREPARE_MS.
 */
export const prepareMs = (): number => (import.meta.env.DEV && Number((globalThis as { __e2e?: { prepareMs?: unknown } }).__e2e?.prepareMs)) || PREPARE_MS;
