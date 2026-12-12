// The owner asked for a visible "being sent" state of a bug report and a
// clear outcome (report-send-indicator): a sticky toast with a running line
// while the background send runs (ERR-2101), replaced by the outcome; a
// report that could not go now is a warning with its reason.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const outbox = vi.hoisted(() => ({
  answer: { sendable: true, counts: { waiting: 0, failed: 0, local: 0 }, reports: [] as unknown[] } as unknown,
  fail: false,
  calls: 0,
}));
vi.mock("./api", () => ({
  api: {
    bugReportOutbox: async () => {
      outbox.calls += 1;
      if (outbox.fail) throw new Error("io");
      return outbox.answer;
    },
  },
}));

import { DICTS, i18n, setLocale, t } from "./i18n.svelte";
import { reportToast, sendFacts, sendingToast, settleReports, type OutboxEntry, type PendingReport } from "./bugreport";
import { fileSize } from "./format";
import { dismiss, dismissKey, notify, toasts } from "./notify.svelte";
import { report } from "./report.svelte";
import { refreshOutbox, watchPending } from "./reportqueue";

const LOCALES = ["cs", "sk", "en", "de"] as const;
const original = i18n.locale;

const row = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({
  file_name: "r.zip",
  state: "waiting",
  created_ms: 1,
  job_id: null,
  last_error: null,
  ...over,
});

function clearToasts() {
  for (const x of [...toasts]) dismiss(x.id);
}

/** The app's answer: the queued rows and the names in the sent log (the proof of a send). */
function queue(rows: OutboxEntry[], sent: string[] = []) {
  outbox.answer = { sendable: true, counts: { waiting: rows.length, failed: 0, local: 0 }, reports: rows, sent };
}

beforeEach(() => {
  clearToasts();
  report.pending = [];
  report.queue = [];
  outbox.fail = false;
  outbox.calls = 0;
  queue([]);
});

afterEach(() => {
  vi.useRealTimers();
  setLocale(original);
  clearToasts();
  report.pending = [];
});

describe("sendFacts", () => {
  it("tells the size and the time the send took", () => {
    setLocale("en");
    expect(sendFacts(4404019, 8200)).toBe(`${fileSize(4404019)} · 8 s`);
    expect(sendFacts(2048)).toBe(fileSize(2048));
    expect(sendFacts(undefined, 3000)).toBe("3 s");
  });

  it("never says 0 s, and leaves out what is not known or not a number", () => {
    expect(sendFacts(undefined, 10)).toBe("1 s");
    expect(sendFacts(undefined)).toBe("");
    expect(sendFacts(0, -5)).toBe("");
    expect(sendFacts(Number.NaN, Number.POSITIVE_INFINITY)).toBe("");
    expect(sendFacts(-1, Number.NaN)).toBe("");
  });
});

describe("the toast while a report is on its way", () => {
  const pending: PendingReport = { file_name: "tectora-report-1.zip", left_out: [{ part: "files", reason: "too_large" }], size: 3 * 1048576, started_ms: 1 };

  it("is sticky, keyed to the report and has a running line, in every language", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const s = sendingToast(pending);
      expect(s.kind).toBe("info");
      expect(s.title).toBe(t("report.sending"));
      expect(s.title).toBe(DICTS[l]["report.sending"]);
      expect(s.title).not.toMatch(/^report\./);
      expect(s.key).toBe("report:tectora-report-1.zip");
      expect(s.sticky).toBe(true);
      expect(s.progress).toBe(true);
      const lines = s.message.split("\n");
      expect(lines[0]).toBe(fileSize(3 * 1048576));
      expect(lines).toContain(t("report.sendingBackground"));
      expect(s.message).toContain(t("report.leftOut", { what: `${t("report.part.files")}: ${t("report.left.too_large")}` }));
      expect(`${s.title}${s.message}`).not.toMatch(/DACAD|COIN/);
    }
  });

  it("has no empty line when size and left-out parts are not known", () => {
    setLocale("en");
    const s = sendingToast({ file_name: "x.zip", left_out: [] });
    expect(s.message).toBe(t("report.sendingBackground"));
  });

  it("shows with its running line and goes by its key, other toasts stay", () => {
    setLocale("en");
    notify(sendingToast(pending));
    notify({ kind: "info", title: "other", key: "report:other.zip" });
    notify({ kind: "info", title: "unkeyed" });
    const shown = toasts.find((x) => x.key === "report:tectora-report-1.zip");
    expect(shown?.progress).toBe(true);
    expect(shown?.sticky).toBe(true);
    dismissKey("report:tectora-report-1.zip");
    expect(toasts.map((x) => x.title)).toEqual(["other", "unkeyed"]);
    dismissKey("report:nothing");
    expect(toasts.length).toBe(2);
  });

  it("dismissKey takes every toast with that key", () => {
    notify({ kind: "info", title: "a", key: "k" });
    notify({ kind: "warning", title: "b", key: "k" });
    dismissKey("k");
    expect(toasts.length).toBe(0);
  });
});

describe("a report that could not go now", () => {
  it("is a warning with the reason and its code, in every language", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const p = reportToast({ state: "waiting", file_name: "x.zip", size: 1, left_out: [], last_error: "offline" });
      expect(p.kind).toBe("warning");
      expect(p.title).toBe(t("report.queued"));
      expect(p.message.split("\n")[0]).toBe(`${t("report.err.offline")} (offline)`);
      expect(p.closeDialog).toBe(true);
      expect(p.clearDraft).toBe(true);
    }
  });

  it("shows an unknown code as it is and no reason line when none is given", () => {
    setLocale("en");
    expect(reportToast({ state: "waiting", file_name: "x.zip", size: 1, left_out: [], last_error: "weird" }).message).toBe("weird");
    expect(reportToast({ state: "waiting", file_name: "x.zip", size: 1, left_out: [] }).message).toBe("");
  });
});

describe("settleReports", () => {
  it("carries the reason of a waiting report and falls back to the size the dialog knew", () => {
    const pending: PendingReport[] = [
      { file_name: "a.zip", left_out: [], size: 500 },
      { file_name: "b.zip", left_out: [], size: 700 },
      { file_name: "c.zip", left_out: [] },
    ];
    const { done, still } = settleReports(pending, [row({ file_name: "b.zip", last_error: "server", size: 800 } as Partial<OutboxEntry>)], ["a.zip", "c.zip"]);
    expect(still).toEqual([]);
    expect(done.map((d) => [d.file_name, d.state, d.last_error, d.size])).toEqual([
      ["a.zip", "sent", undefined, 500],
      ["b.zip", "waiting", "server", 800],
      ["c.zip", "sent", undefined, 0],
    ]);
  });

  // ERR-003 / TEST-008 of review 2026-12-12: absence from the queue is no proof.
  it("a report in neither list is not told as sent", () => {
    const pending: PendingReport[] = [{ file_name: "a.zip", left_out: [], size: 500 }];
    expect(settleReports(pending, [], []).done.map((d) => d.state)).toEqual(["gone"]);
    expect(settleReports(pending, [], ["other.zip"]).done.map((d) => d.state)).toEqual(["gone"]);
    expect(settleReports(pending, [], ["a.zip"]).done.map((d) => d.state)).toEqual(["sent"]);
  });
});

describe("the outcome replaces the running toast", () => {
  const handOver = (file: string, started = Date.now()) => {
    const p: PendingReport = { file_name: file, left_out: [], size: 2048, started_ms: started };
    report.pending = [...report.pending, p];
    notify(sendingToast(p));
  };

  it("swaps the running toast for the sent toast, with the size and the time", async () => {
    vi.useFakeTimers({ now: 1_800_000_000_000 });
    setLocale("en");
    handOver("s.zip", 1_800_000_000_000 - 4000);
    expect(toasts.filter((x) => x.progress).length).toBe(1);
    queue([], ["s.zip"]);
    await refreshOutbox();
    expect(report.pending).toEqual([]);
    expect(toasts.length).toBe(1);
    const sent = toasts[0];
    expect(sent.progress).toBeFalsy();
    expect(sent.key).toBe("report:s.zip");
    expect(sent.title).toBe(t("report.sent"));
    expect(sent.message?.split("\n")[0]).toBe(`${fileSize(2048)} · 4 s`);
  });

  it("swaps it for a warning with the reason when the try did not go", async () => {
    setLocale("en");
    handOver("w.zip");
    queue([row({ file_name: "w.zip", last_error: "offline" })]);
    await refreshOutbox();
    expect(toasts.length).toBe(1);
    expect(toasts[0].kind).toBe("warning");
    expect(toasts[0].title).toBe(t("report.queued"));
    // The reason first: no size and seconds of a send that did not happen (TEST-006).
    expect(toasts[0].message?.split("\n")[0]).toBe(`${t("report.err.offline")} (offline)`);
    expect(toasts[0].progress).toBeFalsy();
  });

  it("keeps the running toast while the report is still on its way, and reads again until it is told", async () => {
    vi.useFakeTimers();
    setLocale("en");
    handOver("p.zip");
    queue([row({ file_name: "p.zip" })]);
    await refreshOutbox();
    expect(report.pending.length).toBe(1);
    expect(toasts.filter((x) => x.progress).length).toBe(1);
    const before = outbox.calls;
    // The event was missed: the poll reads the queue again.
    queue([], ["p.zip"]);
    await vi.advanceTimersByTimeAsync(5000);
    expect(outbox.calls).toBe(before + 1);
    expect(report.pending).toEqual([]);
    expect(toasts.filter((x) => x.progress).length).toBe(0);
    expect(toasts[0].title).toBe(t("report.sent"));
    // Nothing on its way: no more reads.
    await vi.advanceTimersByTimeAsync(20000);
    expect(outbox.calls).toBe(before + 1);
  });

  // Review 2026-12-12-fix79 (note 3): a failed read ends the running toast
  // at once with a warning (it used to run on until a read succeeded).
  it("ends the running toast after a failed read, so it never stays for good", async () => {
    vi.useFakeTimers();
    setLocale("en");
    handOver("f.zip");
    outbox.fail = true;
    await refreshOutbox();
    expect(report.pending).toEqual([]);
    expect(toasts.filter((x) => x.progress).length).toBe(0);
    expect(toasts.map((x) => x.title)).toEqual([t("report.readFailed")]);
    outbox.fail = false;
  });

  it("starts one poll at a time", async () => {
    vi.useFakeTimers();
    handOver("one.zip");
    queue([row({ file_name: "one.zip" })]);
    watchPending();
    watchPending();
    watchPending();
    const before = outbox.calls;
    await vi.advanceTimersByTimeAsync(5000);
    expect(outbox.calls).toBe(before + 1);
    report.pending = [];
    await vi.advanceTimersByTimeAsync(5000);
  });

  it("does not take a report handed over during an older read for sent", async () => {
    setLocale("en");
    let release: () => void = () => {};
    const gate = new Promise<void>((r) => (release = r));
    const { api } = await import("./api");
    const orig = api.bugReportOutbox;
    // A read that began before the report was handed over and answers after.
    (api as { bugReportOutbox: () => Promise<unknown> }).bugReportOutbox = async () => {
      await gate;
      return { sendable: true, counts: { waiting: 0, failed: 0, local: 0 }, reports: [] };
    };
    const older = refreshOutbox();
    (api as { bugReportOutbox: unknown }).bugReportOutbox = orig;
    handOver("late.zip");
    release();
    await older;
    expect(report.pending.map((p) => p.file_name)).toEqual(["late.zip"]);
    expect(toasts.filter((x) => x.progress).length).toBe(1);
    expect(toasts.some((x) => x.title === t("report.sent"))).toBe(false);
  });
});
