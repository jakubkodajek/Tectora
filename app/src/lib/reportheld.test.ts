// Round 22 (audit 2026-11-30): the report dialog does not wait for the
// network (ERR-2101), an AI's report waits for the colleague (ARCH-2101,
// UX-2103), Send now never says "(?)" (ERR-2102).
import { afterEach, describe, expect, it } from "vitest";
import { DICTS, i18n, setLocale, t } from "./i18n.svelte";
import { outboxRowText, reportToast, sendableRows, sendNowToast, settleReports, type OutboxEntry } from "./bugreport";
import { liveText } from "./live.svelte";

const original = i18n.locale;
afterEach(() => setLocale(original));

const LOCALES = ["cs", "sk", "en", "de"] as const;
const NEW_KEYS = [
  "ai.live.bug_report",
  "report.sendingBackground",
  "report.state.held",
  "report.outbox.madeBy",
  "report.outbox.send",
  "report.outbox.heldHint",
  "report.sendNow.none",
];

const row = (over: Partial<OutboxEntry> = {}): OutboxEntry => ({
  file_name: "tectora-report-20261130-101500-app.zip",
  state: "waiting",
  created_ms: 1,
  job_id: null,
  last_error: null,
  ...over,
});

describe("texts", () => {
  it("has every new text in all four languages, with no DACAD term", () => {
    for (const l of LOCALES) {
      for (const k of NEW_KEYS) {
        expect(DICTS[l][k], `${l} ${k}`).toBeTruthy();
        expect(DICTS[l][k], `${l} ${k}`).not.toMatch(/DACAD|COIN/);
      }
    }
  });

  it("names what a left-out customer still covers: the change history and the file names", () => {
    setLocale("en");
    expect(t("report.inc.customerHint")).toMatch(/change history/);
    expect(t("report.inc.customerHint")).toMatch(/file names/);
  });
});

describe("the dialog hands the report to the background send (ERR-2101)", () => {
  it("closes and says the report is being sent, in every language", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const p = reportToast({ state: "sending", file_name: "x.zip", size: 1, left_out: [] });
      expect(p.kind).toBe("info");
      expect(p.title).toBe(t("report.sendingBackground"));
      expect(p.closeDialog).toBe(true);
      expect(p.clearDraft).toBe(true);
    }
  });

  it("tells the outcome once the queue shows it: sent, refused for good, or waiting after a try", () => {
    const pending = [
      { file_name: "a.zip", left_out: [] },
      { file_name: "b.zip", left_out: [{ part: "files", reason: "too_large" }] },
      { file_name: "c.zip", left_out: [] },
      { file_name: "d.zip", left_out: [] },
    ];
    const queue = [
      row({ file_name: "b.zip", state: "failed", last_error: "bad_key" }),
      row({ file_name: "c.zip", state: "waiting", last_error: "offline" }),
      row({ file_name: "d.zip", state: "waiting", last_error: null }),
    ];
    // "sent" only with the proof of the sent log (ERR-003 of review 2026-12-12).
    const { done, still } = settleReports(pending, queue, ["a.zip"]);
    expect(done.map((d) => [d.file_name, d.state, d.last_error])).toEqual([
      ["a.zip", "sent", undefined],
      ["b.zip", "failed", "bad_key"],
      // The reason of the try comes with it, to show why it did not go (report-send-indicator).
      ["c.zip", "waiting", "offline"],
    ]);
    expect(done[1].left_out).toEqual([{ part: "files", reason: "too_large" }]);
    expect(still.map((s) => s.file_name)).toEqual(["d.zip"]);
    setLocale("en");
    expect(reportToast(done[0]).title).toBe(t("report.sent"));
    expect(reportToast(done[1]).title).toBe(t("report.failed"));
    expect(reportToast(done[2]).title).toBe(t("report.queued"));
  });
});

describe("Send now (ERR-2102)", () => {
  it("never says (?) and points to Save as or Discard when nothing went", () => {
    for (const l of LOCALES) {
      setLocale(l);
      for (const r of [
        { sent: 0, waiting: 0, failed: 1 },
        { sent: 0, waiting: 1, failed: 0 },
        { sent: 0, waiting: 0, failed: 1, last_error: "unreadable" },
      ]) {
        const p = sendNowToast(r);
        const all = `${p.title}\n${p.message}`;
        expect(all, `${l} ${JSON.stringify(r)}`).not.toContain("(?)");
        expect(all, `${l} ${JSON.stringify(r)}`).toContain(t("report.sendNow.none"));
        expect(p.kind).toBe("error");
      }
    }
  });

  it("is not offered for reports that can only be saved or discarded", () => {
    expect(sendableRows([row({ state: "failed", last_error: "unreadable" })])).toBe(0);
    expect(sendableRows([row({ state: "failed", last_error: "unreadable" }), row({ state: "held" })])).toBe(1);
    expect(sendableRows([row({ state: "failed", last_error: "bad_key" })])).toBe(1);
  });
});

describe("a report an AI prepared (ARCH-2101, UX-2103)", () => {
  it("is listed as waiting for the colleague, with the AI's name", () => {
    setLocale("en");
    const r = outboxRowText(row({ state: "held", source: "mcp", reporter: "claude-ai" }));
    expect(r.state).toBe(t("report.state.held"));
    expect(r.madeBy).toBe(t("report.outbox.madeBy", { client: "Claude" }));
    expect(outboxRowText(row({ source: "app", reporter: "user" })).madeBy).toBeNull();
    // A name an AI client chose is cleaned like a typed one.
    expect(outboxRowText(row({ state: "held", source: "mcp", reporter: "Bot‮evil" })).madeBy).not.toContain("‮");
  });

  it("says in the live status that a bug report waits, in every language", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const s = { ts_ms: 0, actor: "claude", message: "Bug report waiting for the user's Send: x", project_id: null, kind: "bug_report" };
      expect(liveText(s as never)).toBe(DICTS[l]["ai.live.bug_report"]);
    }
  });

  it("never shows a sentence about a name with the name missing", () => {
    setLocale("cs");
    const s = { ts_ms: 0, actor: "claude", message: "Bug report (local): AI hlásí chybu", project_id: "a", kind: "exported" };
    expect(liveText(s as never)).toBe("Bug report (local): AI hlásí chybu");
    expect(liveText({ ...s, name: "plan.pdf" } as never)).toBe(t("ai.live.exported", { name: "plan.pdf" }));
  });
});
