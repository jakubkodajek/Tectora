// The bug report outbox as the UI keeps it: counts for the indicator, the
// rows of the list and whether this build can send at all. Read from the app
// at start and again whenever it says the queue changed. The outcome of a
// report the dialog handed to the background send is told from here: the
// dialog closes at once and does not wait for the network (ERR-2101).
import { api } from "./api";
import { reportToast, sendFacts, settleReports } from "./bugreport";
import { liveReports } from "./live.svelte";
import { dismissKey, notify } from "./notify.svelte";
import { report, setOutboxCounts } from "./report.svelte";

/** Reads the queue; a failure leaves what is shown as it is (the queue is never a notice). */
export async function refreshOutbox(): Promise<void> {
  // Only reports handed over before this read can be settled by it: a read
  // that began earlier does not list a newer report yet, which must not
  // pass for sent.
  const asked = new Set(report.pending.map((p) => p.file_name));
  try {
    const o = await api.bugReportOutbox();
    report.sendable = o.sendable === true;
    liveReports.sendable = report.sendable;
    setOutboxCounts(o.counts);
    report.queue = Array.isArray(o.reports) ? o.reports : [];
  } catch {
    // Offline-first: nothing to tell; a report on its way is read again later.
    watchPending();
    return;
  }
  if (!report.pending.length) return;
  const started = new Map(report.pending.map((p) => [p.file_name, p.started_ms]));
  const { done, still } = settleReports(
    report.pending.filter((p) => asked.has(p.file_name)),
    report.queue,
  );
  report.pending = [...still, ...report.pending.filter((p) => !asked.has(p.file_name))];
  for (const r of done) {
    const plan = reportToast(r);
    const key = `report:${r.file_name}`;
    // The outcome takes the place of the running "Sending…" toast.
    dismissKey(key);
    // The open report list shows it in its row: never a toast over the
    // list's buttons (UI-2102, UI-2202).
    if (report.listOpen) continue;
    const s = started.get(r.file_name);
    const facts = r.state === "sent" ? sendFacts(r.size, typeof s === "number" ? Date.now() - s : undefined) : "";
    notify({ kind: plan.kind, title: plan.title, message: [facts, plan.message].filter(Boolean).join("\n"), key });
  }
  watchPending();
}

/** How often the queue is read again while a handed-over report is on its way, ms. */
const PENDING_POLL = 5000;
let poll: ReturnType<typeof setTimeout> | null = null;

/**
 * Reads the queue again now and then while a report is on its way: the
 * app's `report-outbox` event tells the outcome, and this makes sure the
 * running "Sending…" line never stays for good when an event was missed.
 */
export function watchPending(): void {
  if (poll || !report.pending.length) return;
  poll = setTimeout(() => {
    poll = null;
    refreshOutbox();
  }, PENDING_POLL);
}
