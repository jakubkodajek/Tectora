// The bug report outbox as the UI keeps it: counts for the indicator, the
// rows of the list and whether this build can send at all. Read from the app
// at start and again whenever it says the queue changed. The outcome of a
// report the dialog handed to the background send is told from here: the
// dialog closes at once and does not wait for the network (ERR-2101).
import { api } from "../core/api";
import { reportToast, settleReports } from "./bugreport";
import { liveReports } from "../review/live.svelte";
import { notify } from "../state/notify.svelte";
import { report, setOutboxCounts } from "./report.svelte";

/** Reads the queue; a failure leaves what is shown as it is (the queue is never a notice). */
export async function refreshOutbox(): Promise<void> {
  try {
    const o = await api.bugReportOutbox();
    report.sendable = o.sendable === true;
    liveReports.sendable = report.sendable;
    setOutboxCounts(o.counts);
    report.queue = Array.isArray(o.reports) ? o.reports : [];
  } catch {
    // Offline-first: nothing to tell.
    return;
  }
  if (!report.pending.length) return;
  const { done, still } = settleReports(report.pending, report.queue);
  report.pending = still;
  for (const r of done) {
    const plan = reportToast(r);
    notify({ kind: plan.kind, title: plan.title, message: plan.message, key: `report:${r.file_name}` });
  }
}
