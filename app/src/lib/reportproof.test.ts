// Review 2026-12-12 of PR #79 (target/review/2026-12-12-e839d81): "sent" is
// told only from proof of a send (the sent log), a report a run decided not
// to try carries a reason the UI tells at once, and a row read as "being
// sent" is read again until it is not. The reproducers of errors.md
// (tests/ui/err.test.ts) turned around into guards.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const outbox = vi.hoisted(() => ({
  fail: false,
  answer: { sendable: true, counts: { waiting: 0, failed: 0, local: 0 }, reports: [] as unknown[], sent: [] as string[] } as unknown,
  calls: 0,
  /** When set, each call waits for its own gate (to answer out of order). */
  gates: null as null | Array<{ answer: unknown; open: () => void }>,
}));
vi.mock("./api", () => ({
  api: {
    bugReportOutbox: async () => {
      outbox.calls += 1;
      if (outbox.fail) throw { code: "io", detail: "outbox: not a folder" };
      if (outbox.gates) {
        const answer = outbox.answer;
        await new Promise<void>((open) => outbox.gates!.push({ answer, open }));
        return answer;
      }
      return outbox.answer;
    },
  },
}));

import { DICTS, setLocale, t } from "./i18n.svelte";
import { outboxRowText, reportSending, reportToast, sendNowRows, sendNowToast, sendingToast, type OutboxEntry, type PendingReport } from "./bugreport";
import { dismiss, notify, toasts } from "./notify.svelte";
import { report } from "./report.svelte";
import { openReportList, refreshOutbox } from "./reportqueue";

const LOCALES = ["cs", "sk", "en", "de"] as const;
const row = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({ file_name: "r.zip", state: "waiting", created_ms: 1, job_id: null, last_error: null, ...over });
const queue = (rows: OutboxEntry[], sent: string[] = []) => (outbox.answer = { sendable: true, counts: { waiting: rows.length, failed: 0, local: 0 }, reports: rows, sent });
function handOver(file: string): PendingReport {
  const p: PendingReport = { file_name: file, left_out: [], size: 2048, started_ms: Date.now() };
  report.pending = [...report.pending, p];
  notify(sendingToast(p));
  return p;
}

beforeEach(() => {
  vi.useFakeTimers();
  setLocale("en");
  for (const x of [...toasts]) dismiss(x.id);
  report.pending = [];
  report.queue = [];
  report.listOpen = false;
  report.listStatus = null;
  outbox.calls = 0;
  outbox.gates = null;
  outbox.fail = false;
  queue([]);
});
afterEach(async () => {
  // Let a poll still armed read an empty queue and stop.
  outbox.fail = false;
  outbox.gates = null;
  queue([]);
  report.pending = [];
  report.queue = [];
  await vi.advanceTimersByTimeAsync(5000);
  vi.useRealTimers();
  report.listOpen = false;
  for (const x of [...toasts]) dismiss(x.id);
});

describe("ERR-003: a report that is only gone from the queue", () => {
  it("is never told 'Report sent', but a warning that it was not confirmed", async () => {
    handOver("r.zip");
    queue([], []);
    await vi.advanceTimersByTimeAsync(3000);
    await refreshOutbox();
    expect(report.pending).toEqual([]);
    const told = toasts.find((x) => x.key === "report:r.zip");
    expect(told?.title).toBe(t("report.gone"));
    expect(told?.kind).toBe("warning");
    expect(told?.progress).toBeFalsy();
    expect(toasts.some((x) => x.title === t("report.sent"))).toBe(false);
    // No size and seconds of a send that is not known to have happened.
    expect(told?.message).not.toMatch(/\d+ s\b/);
  });

  it("is told 'Report sent' when the sent log has it", async () => {
    handOver("r.zip");
    queue([], ["r.zip"]);
    await refreshOutbox();
    expect(toasts.find((x) => x.key === "report:r.zip")?.title).toBe(t("report.sent"));
  });

  it("reads an answer without the sent list as no proof", async () => {
    handOver("r.zip");
    outbox.answer = { sendable: true, counts: { waiting: 0, failed: 0, local: 0 }, reports: [] };
    await refreshOutbox();
    expect(toasts.find((x) => x.key === "report:r.zip")?.title).toBe(t("report.gone"));
  });

  it("has its texts in every language, without the thanks", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const plan = reportToast({ state: "gone", file_name: "x.zip", size: 1, left_out: [] });
      expect(plan.kind).toBe("warning");
      expect(plan.title).toBe(DICTS[l]["report.gone"]);
      expect(plan.message).toBe(DICTS[l]["report.goneHint"]);
      expect(plan.title).not.toBe(DICTS[l]["report.sent"]);
      expect(`${plan.title}${plan.message}`).not.toMatch(/report\.|DACAD|COIN/);
    }
  });
});

describe("ERR-001: a report parked behind another one's failure", () => {
  it("ends 'Sending the report…' at once with the reason the core recorded", async () => {
    handOver("new.zip");
    // What the core lists after the pass now: the parked report carries the code.
    queue([row({ file_name: "old.zip", last_error: "rate_limited" }), row({ file_name: "new.zip", last_error: "rate_limited" })]);
    await refreshOutbox();
    expect(report.pending).toEqual([]);
    const told = toasts.find((x) => x.key === "report:new.zip");
    expect(told?.title).toBe(t("report.queued"));
    expect(told?.kind).toBe("warning");
    expect(told?.progress).toBeFalsy();
    expect(told?.message?.split("\n")[0]).toBe(`${t("report.err.rate_limited")} (rate_limited)`);
    expect(reportSending(report.pending, report.queue)).toBe(false);
    const text = outboxRowText(report.queue[1], { sendable: true });
    expect(text.error?.code).toBe("rate_limited");
  });
});

describe("ARCH-002: a row read as 'being sent'", () => {
  it("is read again while it says so, though nothing is pending", async () => {
    // Another program (the MCP server) uploads it while the app reads.
    queue([row({ sending: true })]);
    await refreshOutbox();
    expect(reportSending(report.pending, report.queue)).toBe(true);
    // That send fails: no event reaches the app.
    queue([row({ last_error: "offline" })]);
    await vi.advanceTimersByTimeAsync(5000);
    expect(outbox.calls).toBe(2);
    expect(reportSending(report.pending, report.queue)).toBe(false);
    const text = outboxRowText(report.queue[0], { sendable: true });
    expect(text.sending).toBe(false);
    expect(text.error?.code).toBe("offline");
    expect(sendNowRows(report.queue)).toBe(1);
    // Nothing on its way any more: no more reads.
    await vi.advanceTimersByTimeAsync(20000);
    expect(outbox.calls).toBe(2);
  });

  it("an older answer never replaces a newer one", async () => {
    outbox.gates = [];
    handOver("r.zip");
    queue([row({ sending: true })]); // read A, taken while the upload runs
    const a = refreshOutbox();
    queue([], ["r.zip"]); // read B, taken after it was sent
    const b = refreshOutbox();
    await vi.advanceTimersByTimeAsync(0);
    outbox.gates[1].open();
    await b;
    expect(toasts.map((x) => x.title)).toContain(t("report.sent"));
    outbox.gates[0].open();
    await a;
    outbox.gates = null;
    expect(report.queue).toEqual([]);
    expect(reportSending(report.pending, report.queue)).toBe(false);
    expect(toasts.filter((x) => x.title === t("report.sent"))).toHaveLength(1);
  });

  it("is read again when the list opens", async () => {
    queue([row({ sending: true })]);
    await refreshOutbox();
    queue([row()]);
    report.listStatus = { kind: "info", title: "old", message: "" };
    const before = outbox.calls;
    await openReportList();
    expect(report.listOpen).toBe(true);
    expect(report.listStatus).toBeNull();
    expect(outbox.calls).toBe(before + 1);
    expect(report.queue[0].sending).toBeUndefined();
  });
});

describe("ARCH-001 / TEST-006: what Send now did not reach", () => {
  it("tells the ones that go by themselves apart from the ones that wait for the next Send now", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const p = sendNowToast({ sent: 1, waiting: 3, failed: 1, not_started: 1, not_tried: 2 });
      expect(p.kind).toBe("info");
      expect(p.title).toBe(t("report.outbox.sentNow", { count: 1 }));
      expect(p.message.split("\n")).toEqual([t("report.outbox.notStarted", { count: 1 }), t("report.outbox.notTried", { count: 2 })]);
      expect(DICTS[l]["report.outbox.notTried"]).toBeTruthy();
    }
  });

  it("is no error when only untried ones were left", () => {
    const p = sendNowToast({ sent: 0, waiting: 1, failed: 0, not_tried: 1 });
    expect(p.kind).toBe("info");
    expect(p.title).toBe(t("report.outbox.notTried", { count: 1 }));
    expect(`${p.title}${p.message}`).not.toContain(t("report.sendNow.none"));
  });

  it("counts only whole numbers from the app", () => {
    for (const n of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, "2"] as unknown[]) {
      const p = sendNowToast({ sent: 0, waiting: 1, failed: 0, not_started: n as number });
      const all = `${p.title}\n${p.message}`;
      expect(all).not.toMatch(/-1|1\.5|NaN|Infinity/);
      if (n === 1.5) expect(p.title).toBe(t("report.outbox.notStarted", { count: 1 }));
      else expect(all).not.toContain(t("report.outbox.notStarted", { count: 2 }));
    }
  });
});

describe("fix79 note 3: a queue that cannot be read", () => {
  it("ends the sending sign at once with a warning that the report stays saved, in every language", async () => {
    for (const l of LOCALES) {
      setLocale(l);
      for (const x of [...toasts]) dismiss(x.id);
      handOver("r.zip");
      outbox.fail = true;
      await refreshOutbox();
      expect(report.pending).toEqual([]);
      expect(reportSending(report.pending, report.queue)).toBe(false);
      expect(toasts.some((x) => x.progress)).toBe(false);
      const told = toasts.find((x) => x.title === DICTS[l]["report.readFailed"]);
      expect(told?.kind).toBe("warning");
      expect(told?.message).toBe(DICTS[l]["report.readFailedHint"]);
      expect(toasts.some((x) => x.title === DICTS[l]["report.sent"] || x.title === DICTS[l]["report.gone"])).toBe(false);
      outbox.fail = false;
    }
  });

  it("is told in the open list's status line, not over its buttons", async () => {
    report.listOpen = true;
    handOver("r.zip");
    outbox.fail = true;
    await refreshOutbox();
    expect(report.pending).toEqual([]);
    expect(toasts.filter((x) => x.title === t("report.readFailed"))).toHaveLength(0);
    expect(report.listStatus?.title).toBe(t("report.readFailed"));
  });

  it("says nothing when no report was on its way, and keeps what was shown", async () => {
    queue([row()]);
    await refreshOutbox();
    outbox.fail = true;
    await refreshOutbox();
    expect(toasts).toHaveLength(0);
    expect(report.queue).toHaveLength(1);
  });
});
