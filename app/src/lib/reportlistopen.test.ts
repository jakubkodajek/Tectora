// report-send-fixes: an outcome of a report the dialog handed over that
// arrives while the report list is open is not a toast over the list's
// buttons (the rule of UI-2102 / UI-2202): the list's row shows it. The
// running toast still goes, and the report is no longer pending.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const outbox = vi.hoisted(() => ({ answer: null as unknown }));
vi.mock("./api", () => ({ api: { bugReportOutbox: async () => outbox.answer } }));

import { sendingToast, type OutboxEntry, type PendingReport } from "./bugreport";
import { dismiss, notify, toasts } from "./notify.svelte";
import { report } from "./report.svelte";
import { refreshOutbox } from "./reportqueue";

const row = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({ file_name: "w.zip", state: "waiting", created_ms: 1, job_id: null, last_error: null, ...over });

function handOver(file: string) {
  const p: PendingReport = { file_name: file, left_out: [], size: 2048, started_ms: Date.now() };
  report.pending = [...report.pending, p];
  notify(sendingToast(p));
}

beforeEach(() => {
  for (const x of [...toasts]) dismiss(x.id);
  report.pending = [];
  report.queue = [];
});
afterEach(() => {
  report.listOpen = false;
  report.pending = [];
  for (const x of [...toasts]) dismiss(x.id);
});

describe("an outcome while the report list is open", () => {
  it("is shown by the list's row, not by a toast over its buttons", async () => {
    report.listOpen = true;
    handOver("w.zip");
    handOver("s.zip");
    outbox.answer = { sendable: true, counts: { waiting: 1, failed: 0, local: 0 }, reports: [row({ last_error: "offline" })] };
    await refreshOutbox();
    expect(report.pending).toEqual([]);
    expect(toasts).toEqual([]);
  });

  it("is a toast as before when the list is closed", async () => {
    report.listOpen = false;
    handOver("w.zip");
    outbox.answer = { sendable: true, counts: { waiting: 1, failed: 0, local: 0 }, reports: [row({ last_error: "offline" })] };
    await refreshOutbox();
    expect(toasts.map((x) => x.key)).toEqual(["report:w.zip"]);
  });
});
