// A report being uploaded right now (report-send-fixes, BUG-1 and BUG-3 of
// target/work/bug-report-verify/core.md): the list's row says "being sent"
// while the core sees a live claim (`sending: true`), the top-bar button's
// running line is on for it too, a pending report stays pending while its
// row is being sent (even with the code of an earlier try), and Send now
// tells the reports its time did not reach without calling them failed.
import { afterEach, describe, expect, it } from "vitest";
import { DICTS, i18n, setLocale, t } from "./i18n.svelte";
import { outboxRowText, reportSending, sendNowToast, settleReports, type OutboxEntry } from "./bugreport";

const original = i18n.locale;
afterEach(() => setLocale(original));

const LOCALES = ["cs", "sk", "en", "de"] as const;

const row = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({
  file_name: "r.zip",
  state: "waiting",
  created_ms: 1,
  job_id: null,
  last_error: null,
  ...over,
});

describe("texts", () => {
  it("has the new texts in all four languages, with no DACAD term", () => {
    for (const k of ["report.state.sending", "report.outbox.notStarted"]) {
      for (const l of LOCALES) {
        const v = DICTS[l][k];
        expect(v, `${l} ${k}`).toBeTruthy();
        expect(v).not.toMatch(/DACAD|COIN/);
      }
    }
    expect(DICTS.cs["report.state.sending"]).toBe("odesílá se");
    expect(DICTS.sk["report.state.sending"]).toBe("odosiela sa");
    expect(DICTS.en["report.state.sending"]).toBe("being sent");
    expect(DICTS.de["report.state.sending"]).toBe("wird gesendet");
  });
});

describe("a row being sent", () => {
  it("says it is being sent, in every language, and not the code of an earlier try", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const r = outboxRowText(row({ sending: true, last_error: "offline" }));
      expect(r.state).toBe(t("report.state.sending"));
      expect(r.sending).toBe(true);
      expect(r.error).toBeNull();
    }
  });

  it("says so also for a held report whose row's Send runs", () => {
    setLocale("en");
    const r = outboxRowText(row({ state: "held", source: "mcp", reporter: "Claude", sending: true }));
    expect(r.state).toBe("being sent");
    expect(r.madeBy).not.toBeNull();
  });

  it("is an ordinary row without the flag (an older app) or with it false", () => {
    setLocale("en");
    for (const e of [row({ last_error: "offline" }), row({ last_error: "offline", sending: false })]) {
      const r = outboxRowText(e);
      expect(r.state).toBe(t("report.state.waiting"));
      expect(r.sending).toBe(false);
      expect(r.error?.code).toBe("offline");
    }
  });
});

describe("the top-bar button's running line", () => {
  it("is on for a report the dialog handed over or for any row being sent", () => {
    expect(reportSending([], [])).toBe(false);
    expect(reportSending([], [row(), row({ file_name: "b.zip", sending: false })])).toBe(false);
    expect(reportSending([{ file_name: "a.zip", left_out: [] }], [])).toBe(true);
    // Sent by the background drain, Send now or the MCP server: no pending report of this window.
    expect(reportSending([], [row(), row({ file_name: "b.zip", sending: true })])).toBe(true);
    // Only `true` counts (the list is data from the app).
    expect(reportSending([], [row({ sending: "yes" as unknown as boolean })])).toBe(false);
  });
});

describe("settling a report the dialog handed over", () => {
  it("keeps it pending while its row is being sent, even with the code of an earlier try", () => {
    const pending = [
      { file_name: "a.zip", left_out: [] },
      { file_name: "b.zip", left_out: [] },
    ];
    const queue = [
      row({ file_name: "a.zip", state: "waiting", last_error: "offline", sending: true }),
      row({ file_name: "b.zip", state: "waiting", last_error: "offline" }),
    ];
    const { done, still } = settleReports(pending, queue, []);
    expect(still.map((p) => p.file_name)).toEqual(["a.zip"]);
    expect(done.map((d) => [d.file_name, d.state, d.last_error])).toEqual([["b.zip", "waiting", "offline"]]);
  });

  it("keeps a failed row that is being sent again pending too", () => {
    const { done, still } = settleReports([{ file_name: "a.zip", left_out: [] }], [row({ file_name: "a.zip", state: "failed", last_error: "server", sending: true })], []);
    expect(done).toEqual([]);
    expect(still).toHaveLength(1);
  });
});

describe("Send now when its time did not reach every report", () => {
  it("tells how many go later, without a failure code or 'nothing was sent'", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const p = sendNowToast({ sent: 1, waiting: 2, failed: 0, not_started: 2 });
      expect(p.kind).toBe("info");
      expect(p.title).toBe(t("report.outbox.sentNow", { count: 1 }));
      expect(p.message).toBe(t("report.outbox.notStarted", { count: 2 }));
      expect(p.message).not.toContain("offline");
      expect(`${p.title}${p.message}`).not.toContain(t("report.sendNow.none"));
    }
  });

  it("is no error when none was reached yet", () => {
    setLocale("en");
    const p = sendNowToast({ sent: 0, waiting: 1, failed: 0, not_started: 1 });
    expect(p.kind).toBe("info");
    expect(p.title).toBe(t("report.outbox.notStarted", { count: 1 }));
    expect(p.message).toBe("");
  });

  it("is unchanged without the field (an older app)", () => {
    setLocale("en");
    const p = sendNowToast({ sent: 0, waiting: 1, failed: 0 });
    expect(p.kind).toBe("error");
    expect(p.title).toBe(t("report.sendNow.none"));
  });
});
