// The findings panel's reads and acts (plan check-session, design 7; fix-b1
// K6, TEST-004): the job's check is read on open, on `check-changed`, with
// every read of the history and as the answer of each of the user's acts.
// Only the newest answer is shown (audit 2026-11-24 ERR-1902: reads answer
// out of order); a refused act is said and the check read again; one act
// runs at a time. Kept apart from the editor so these rules have tests.

import { sequence } from "./latest";

export interface CheckFlowDeps<S> {
  /** Reads the job's check (`api.checkStatus`). */
  read: () => Promise<S>;
  /** False once the view is gone: no answer is shown then. */
  alive: () => boolean;
  /** The newest answer: shown, and the read error cleared. */
  show: (s: S) => void;
  /** The newest read failed. */
  failed: (e: unknown) => void;
  /** One of the user's acts was refused: say it (a toast). */
  refused: (e: unknown) => void;
  /** An act is with the core (true) or done (false). */
  busy: (b: boolean) => void;
}

export interface CheckFlow<S> {
  read: () => Promise<void>;
  act: (run: () => Promise<S>) => Promise<void>;
  /** Drops every answer still on its way (the view closed). */
  bump: () => void;
}

export function createCheckFlow<S>(d: CheckFlowDeps<S>): CheckFlow<S> {
  const reads = sequence();
  let busy = false;
  async function read() {
    const k = reads.next();
    try {
      const s = await d.read();
      if (!d.alive() || !reads.current(k)) return;
      d.show(s);
    } catch (e) {
      if (!d.alive() || !reads.current(k)) return;
      d.failed(e);
    }
  }
  async function act(run: () => Promise<S>) {
    if (busy) return;
    busy = true;
    d.busy(true);
    const k = reads.next();
    try {
      const s = await run();
      if (d.alive() && reads.current(k)) d.show(s);
    } catch (e) {
      if (d.alive()) {
        d.refused(e);
        void read();
      }
    } finally {
      busy = false;
      d.busy(false);
    }
  }
  return { read, act, bump: () => reads.bump() };
}

/**
 * What the plan marks and the banner's findings line are drawn from: the
 * last good read, or nothing while the newest read failed, as the panel then
 * shows no rows either (fix-b1 K6, ARCH-003).
 */
export function vouched<S>(state: S | null, error: unknown): S | null {
  return error ? null : state;
}

/** The longest a timer waits (`setTimeout` takes a 32-bit delay). */
const MAX_TIMER_MS = 2 ** 31 - 1;

/**
 * How long until the panel reads the check again because its open check
 * expires (`open.expires_ms`, from the core): a second after it, at least a
 * second from now; null without an open check (fix-m1 ERR-002: expiry is
 * worked out when the check is read and writes nothing, so no event comes).
 */
export function rereadAtExpiry(status: { open: { expires_ms: number } | null } | null, now: number): number | null {
  const at = status?.open?.expires_ms;
  if (typeof at !== "number" || !Number.isFinite(at)) return null;
  return Math.min(MAX_TIMER_MS, Math.max(1000, at - now + 1000));
}
