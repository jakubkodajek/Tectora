// The bug report outbox as the UI keeps it: counts for the indicator, the
// rows of the list and whether this build can send at all. Read from the app
// at start and again whenever it says the queue changed. The outcome of a
// report the dialog handed to the background send is told from here: the
// dialog closes at once and does not wait for the network (ERR-2101).
import { api } from "./api";
import { reportToast, sendFacts, settleReports } from "./bugreport";
import { liveReports } from "./live.svelte";
import { t } from "./i18n.svelte";
import { dismissKey, notify } from "./notify.svelte";
import { report, setOutboxCounts } from "./report.svelte";

/** Reads started so far, and the newest whose answer was taken: an older answer never replaces a newer one (ARCH-002 of review 2026-12-12). */
let started = 0;
let applied = 0;

/** Reads the queue; a failure leaves what is shown as it is (the queue is never a notice). */
export async function refreshOutbox(): Promise<void> {
  const mine = ++started;
  // Only reports handed over before this read can be settled by it: a read
  // that began earlier does not list a newer report yet, which must not
  // pass for sent.
  const asked = new Set(report.pending.map((p) => p.file_name));
  let sent: string[];
  try {
    const o = await api.bugReportOutbox();
    // A newer read answered first: this one is stale (it could put back a
    // row "being sent" that has gone since).
    if (mine < applied) return;
    applied = mine;
    report.sendable = o.sendable === true;
    liveReports.sendable = report.sendable;
    setOutboxCounts(o.counts);
    report.queue = Array.isArray(o.reports) ? o.reports : [];
    // The proof of a send: the names in the sent log (ERR-003).
    sent = Array.isArray(o.sent) ? o.sent.filter((n): n is string => typeof n === "string") : [];
  } catch {
    // A newer read answered meanwhile: that one counts.
    if (mine < applied) return;
    // The queue cannot be read (the command refuses an unreadable outbox,
    // never answers it empty): a report on its way can be told neither
    // sent nor not sent. Its running sign ends with that, never runs on
    // for as long as the folder stays unreadable (review fix79, note 3).
    readFailed(asked);
    watchPending();
    return;
  }
  if (report.pending.length) settle(asked, sent);
  watchPending();
}

/** Tells the outcome of the handed-over reports this read can settle. */
function settle(asked: Set<string>, sent: string[]): void {
  const begun = new Map(report.pending.map((p) => [p.file_name, p.started_ms]));
  const { done, still } = settleReports(
    report.pending.filter((p) => asked.has(p.file_name)),
    report.queue,
    sent,
  );
  report.pending = [...still, ...report.pending.filter((p) => !asked.has(p.file_name))];
  for (const r of done) {
    const plan = reportToast(r);
    const key = `report:${r.file_name}`;
    // The outcome takes the place of the running "Sending…" toast.
    dismissKey(key);
    const s = begun.get(r.file_name);
    const facts = r.state === "sent" ? sendFacts(r.size, typeof s === "number" ? Date.now() - s : undefined) : "";
    const message = [facts, plan.message].filter(Boolean).join("\n");
    if (report.listOpen) {
      // A waiting or failed report stays in the open list, whose row shows
      // why. A sent or gone one has no row left: the list's status line
      // says it while rows remain, never a toast over the list's buttons
      // (UI-2102, UI-2202); a toast when the list closes because nothing
      // is left (ERR-004 of review 2026-12-12).
      if (r.state !== "sent" && r.state !== "gone") continue;
      if (report.queue.length > 0) {
        report.listStatus = { kind: plan.kind, title: plan.title, message };
        continue;
      }
    }
    notify({ kind: plan.kind, title: plan.title, message, key });
  }
}

/** Ends the running sign of the handed-over reports a failed read was asked about, with one warning. */
function readFailed(asked: Set<string>): void {
  const ended = report.pending.filter((p) => asked.has(p.file_name));
  if (!ended.length) return;
  report.pending = report.pending.filter((p) => !asked.has(p.file_name));
  for (const p of ended) dismissKey(`report:${p.file_name}`);
  const title = t("report.readFailed");
  const message = t("report.readFailedHint");
  // Never a toast over the open list's buttons (UI-2102, UI-2202).
  if (report.listOpen) report.listStatus = { kind: "warning", title, message };
  else notify({ kind: "warning", title, message, key: "report:read" });
}

/** Opens the list of waiting reports and reads the queue for it, so no row shows a state read long ago (ARCH-002). */
export function openReportList(): Promise<void> {
  report.listStatus = null;
  report.listOpen = true;
  return refreshOutbox();
}

/** How often the queue is read again while a report is on its way, ms. */
const PENDING_POLL = 5000;
let poll: ReturnType<typeof setTimeout> | null = null;

/** Whether the queue must be read again: a handed-over report is on its way, or a row says it is being sent. */
function onItsWay(): boolean {
  return report.pending.length > 0 || report.queue.some((r) => r.sending === true);
}

/**
 * Reads the queue again now and then while a report is on its way: the
 * app's `report-outbox` event tells the outcome, and this makes sure the
 * running "Sending…" line never stays for good when an event was missed,
 * also for an upload another program started (ARCH-002 of review
 * 2026-12-12: the MCP server's send tells the app nothing).
 */
export function watchPending(): void {
  if (poll || !onItsWay()) return;
  poll = setTimeout(() => {
    poll = null;
    refreshOutbox();
  }, PENDING_POLL);
}
