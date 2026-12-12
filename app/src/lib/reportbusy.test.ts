// A report that is being uploaded right now (UI-301, UI-303 of
// target/work/bug-report-verify/ui.md): Send now does not count it, so the
// list does not offer Send now for a report already on its way; a `busy`
// answer is a neutral note, never "could not be sent"; and the count beside
// the report button says the reports are being sent when all of them are.
import { afterEach, describe, expect, it } from "vitest";
import { DICTS, i18n, setLocale, t } from "./i18n.svelte";
import { sendNowRows, sendNowToast, type OutboxEntry } from "./bugreport";
import { outboxIndicator, report, setOutboxCounts } from "./report.svelte";

const LOCALES = ["cs", "sk", "en", "de"] as const;
const original = i18n.locale;
afterEach(() => {
  setLocale(original);
  setOutboxCounts({ waiting: 0, failed: 0, local: 0 });
  report.queue = [];
});

const row = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({
  file_name: "r.zip",
  state: "waiting",
  created_ms: 1,
  job_id: null,
  last_error: null,
  ...over,
});

describe("Send now leaves out the reports on their way (UI-301)", () => {
  it("counts no row that is being sent", () => {
    expect(sendNowRows([row({ sending: true })])).toBe(0);
    expect(sendNowRows([row({ state: "failed", last_error: "server", sending: true })])).toBe(0);
    expect(sendNowRows([row({ file_name: "a", sending: true }), row({ file_name: "b" })])).toBe(1);
    expect(sendNowRows([row({ sending: false })])).toBe(1);
  });
});

describe("a busy answer is no failure (UI-301)", () => {
  it("says the report is being sent, neutral, in every language", () => {
    for (const l of LOCALES) {
      setLocale(l);
      for (const one of [false, true]) {
        const p = sendNowToast({ sent: 0, waiting: 1, failed: 0, last_error: "busy" }, { one });
        expect(p.kind, `${l} one=${one}`).toBe("info");
        expect(p.title).toBe(t("report.sending"));
        expect(p.message).toBe(t("report.err.busy"));
        const all = `${p.title}\n${p.message}`;
        expect(all).not.toContain(t("report.outbox.sendNowFailed", { code: "busy" }));
        expect(all).not.toContain(t("report.outbox.sendOneFailed", { code: "busy" }));
        expect(all).not.toContain(t("report.sendNow.none"));
      }
    }
  });

  it("keeps what went first when another report was busy", () => {
    setLocale("en");
    const p = sendNowToast({ sent: 2, waiting: 1, failed: 0, last_error: "busy" });
    expect(p.kind).toBe("info");
    expect(p.title).toBe(t("report.outbox.sentNow", { count: 2 }));
    expect(p.message).toBe(t("report.err.busy"));
  });

  it("still calls another code a failure", () => {
    setLocale("en");
    const p = sendNowToast({ sent: 0, waiting: 1, failed: 0, last_error: "offline" });
    expect(p.kind).toBe("error");
    expect(p.title).toBe(t("report.outbox.sendNowFailed", { code: "offline" }));
  });
});

describe("the count beside the report button while a send runs (UI-303)", () => {
  it("says the reports are being sent when every counted one is", () => {
    for (const l of LOCALES) {
      setLocale(l);
      setOutboxCounts({ waiting: 1, failed: 0, local: 0 });
      report.queue = [row({ sending: true })];
      const i = outboxIndicator();
      expect(i.visible).toBe(true);
      expect(i.count).toBe(1);
      expect(i.label).toBe(t("report.outbox.countSending", { count: 1 }));
      expect(i.label).not.toBe(t("report.outbox.count", { count: 1 }));
    }
  });

  it("keeps the waiting label while some wait and some are being sent", () => {
    setLocale("en");
    setOutboxCounts({ waiting: 2, failed: 0, local: 0 });
    report.queue = [row({ file_name: "a", sending: true }), row({ file_name: "b" })];
    expect(outboxIndicator().label).toBe(t("report.outbox.count", { count: 2 }));
  });

  it("keeps the waiting label when nothing is being sent", () => {
    setLocale("en");
    setOutboxCounts({ waiting: 1, failed: 0, local: 0 });
    report.queue = [row()];
    expect(outboxIndicator().label).toBe(t("report.outbox.count", { count: 1 }));
  });

  it("says being sent also for a failed report that is tried again right now", () => {
    setLocale("en");
    setOutboxCounts({ waiting: 0, failed: 1, local: 0 });
    report.queue = [row({ state: "failed", last_error: "server", sending: true })];
    expect(outboxIndicator().label).toBe(t("report.outbox.countSending", { count: 1 }));
  });

  it("has the new text in all four languages, with no DACAD term", () => {
    for (const l of LOCALES) {
      const v = DICTS[l]["report.outbox.countSending"];
      expect(v, l).toBeTruthy();
      expect(v).toContain("{count}");
      expect(v).not.toMatch(/DACAD|COIN/);
    }
  });
});
