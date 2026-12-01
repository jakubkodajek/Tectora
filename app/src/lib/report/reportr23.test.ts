// Round 23 (audit 2026-11-30): what a held AI report shows before its Send
// (ARCH-2204), Send now leaves held reports to their rows (owner decision
// 4), a damaged report beside a sent one (ERR-2201), a claim another process
// holds (ERR-2203), a build that cannot send (UX-2208) and one row's Send
// answering in the singular (errors' note).
import { afterEach, describe, expect, it } from "vitest";
import { DICTS, i18n, setLocale, t } from "../i18n/index.svelte";
import { heldByAi, outboxRowText, sendNowRows, sendNowToast, type OutboxEntry } from "./bugreport";
import { liveReports, liveText } from "../review/live.svelte";

const original = i18n.locale;
afterEach(() => {
  setLocale(original);
  liveReports.sendable = null;
});

const LOCALES = ["cs", "sk", "en", "de"] as const;
const NEW_KEYS = [
  "report.outbox.sendOneFailed",
  "report.outbox.includes",
  "report.outbox.inc.job",
  "report.outbox.inc.customer",
  "report.outbox.inc.files",
  "report.outbox.inc.none",
  "report.state.heldLocal",
  "report.outbox.heldHintLocal",
  "ai.live.bug_report_local",
  "report.outbox.discardAi",
  "report.outbox.discardAiAsk",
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
});

describe("a held row shows what the colleague consents to (ARCH-2204)", () => {
  it("quotes the AI's description and names the customer data and the drawings", () => {
    setLocale("en");
    const r = outboxRowText(
      row({ state: "held", source: "mcp", reporter: "claude", description: "Customer Jan Novák, phone 777", includes: ["job", "customer", "files", "history", "log"], drawings: 2 }),
    );
    expect(r.description).toBe(t("ai.quoted", { s: "Customer Jan Novák, phone 777" }));
    expect(r.includes).toBe(
      t("report.outbox.includes", { parts: [t("report.outbox.inc.job"), t("report.outbox.inc.customer"), t("report.outbox.inc.files", { count: 2 })].join(", ") }),
    );
  });

  it("says when a report holds only the technical record, and shows nothing for an older row", () => {
    setLocale("cs");
    const r = outboxRowText(row({ state: "held", source: "mcp", includes: ["log"], drawings: 0, description: "" }));
    expect(r.includes).toBe(t("report.outbox.includes", { parts: t("report.outbox.inc.none") }));
    expect(r.description).toBeNull();
    expect(outboxRowText(row()).includes).toBeNull();
  });
});

describe("Send now sends only the colleague's own reports (owner decision 4)", () => {
  it("leaves held and damaged reports to their rows", () => {
    expect(sendNowRows([row({ state: "held" })])).toBe(0);
    expect(sendNowRows([row({ state: "held" }), row({ state: "failed", last_error: "unreadable" })])).toBe(0);
    expect(sendNowRows([row({ state: "held" }), row(), row({ state: "local" })])).toBe(2);
  });

  it("finds the reports an AI prepared for 'Discard the AI's reports'", () => {
    const rows = [row({ file_name: "a", state: "held", source: "mcp" }), row({ file_name: "b" }), row({ file_name: "c", state: "local", source: "app" })];
    expect(heldByAi(rows).map((r) => r.file_name)).toEqual(["a"]);
    expect(heldByAi([row({ file_name: "d", state: "failed", source: "mcp" })])).toEqual([]);
  });
});

describe("Send now's answer (ERR-2201, ERR-2203)", () => {
  it("never says nothing was sent after a report went", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const p = sendNowToast({ sent: 1, waiting: 0, failed: 1, last_error: "unreadable" });
      const all = `${p.title}\n${p.message}`;
      expect(all).toContain(t("report.outbox.sentNow", { count: 1 }));
      expect(all).toContain(t("report.err.unreadable"));
      expect(all).not.toContain(t("report.sendNow.none"));
      expect(p.kind).toBe("info");
    }
  });

  it("names a report another process is sending as busy, never 'discard it'", () => {
    setLocale("en");
    const p = sendNowToast({ sent: 0, waiting: 1, failed: 0, last_error: "busy" });
    const all = `${p.title}\n${p.message}`;
    expect(all).toContain(t("report.err.busy"));
    expect(all).not.toContain(t("report.sendNow.none"));
  });

  it("answers one row's Send in the singular", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const failed = sendNowToast({ sent: 0, waiting: 1, failed: 0, last_error: "server" }, { one: true });
      expect(failed.title).toBe(t("report.outbox.sendOneFailed", { code: "server" }));
      const sent = sendNowToast({ sent: 1, waiting: 0, failed: 0 }, { one: true });
      expect(sent.title).toBe(t("report.sent"));
    }
  });
});

describe("a build that cannot send (UX-2208)", () => {
  it("tells to save a held report as a file, in the row and in the live status", () => {
    for (const l of LOCALES) {
      setLocale(l);
      const r = outboxRowText(row({ state: "held", source: "mcp" }), { sendable: false });
      expect(r.state).toBe(t("report.state.heldLocal"));
      expect(r.hint).toBe(t("report.outbox.heldHintLocal"));
      expect(outboxRowText(row({ state: "held", source: "mcp" }), { sendable: true }).hint).toBe(t("report.outbox.heldHint"));
      const s = { ts_ms: 0, actor: "claude", message: "x", project_id: null, kind: "bug_report" };
      liveReports.sendable = false;
      expect(liveText(s as never)).toBe(DICTS[l]["ai.live.bug_report_local"]);
      liveReports.sendable = true;
      expect(liveText(s as never)).toBe(DICTS[l]["ai.live.bug_report"]);
    }
  });
});
