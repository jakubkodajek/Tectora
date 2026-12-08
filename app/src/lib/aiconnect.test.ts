// Connect AI's checker agent line (plan target/work/auto-check/plan.md,
// decision 1, AC 14 and 15): `ai_assistants` gives each installed app
// `checker: { state, file }` with state `missing`, `current`, `outdated` or
// `foreign`; the row shows "Checker agent: <state>", the file in the
// button's tooltip with the others, and the row's button is the primary
// Fix when the entry is connected but the checker is missing or outdated.
// The repo has no component harness for vitest: the texts are checked here,
// the wiring by a source scan, the behaviour by app/e2e/mcp.e2e.ts.
import { beforeEach, describe, expect, it } from "vitest";
import { DICTS, i18n, t } from "./i18n.svelte";
import { afterConnect, checkerKept, checkerMark, connectButton } from "./aiconnect";
import type { AiAssistant, AiCheckerState } from "./types";

const sources = import.meta.glob(["./AiConnect.svelte", "./aiconnect.ts", "./types.ts"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const src = (f: string) => sources[f] ?? "";

const STATES = ["current", "missing", "outdated", "foreign"] as const;
const KEYS = ["conn.checker", ...STATES.map((s) => `conn.checker.${s}`)];

beforeEach(() => {
  i18n.locale = "cs";
});

describe("the checker agent line of Connect AI (auto-check)", () => {
  it("has its texts in all four languages, without placeholders or the reference program", () => {
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      for (const k of KEYS) {
        if (!Object.hasOwn(dict, k)) bad.push(`${loc}: ${k} missing`);
        else if (/\{\w+\}/.test(dict[k])) bad.push(`${loc}: ${k} has a placeholder`);
        else if (/dacad|coin/i.test(dict[k])) bad.push(`${loc}: ${k} names the reference program`);
      }
      const words = STATES.map((s) => dict[`conn.checker.${s}`]);
      if (new Set(words).size !== words.length) bad.push(`${loc}: two checker states read the same`);
    }
    expect(bad).toEqual([]);
  });

  it("words the states as the plan does in English", () => {
    i18n.locale = "en";
    expect(t("conn.checker")).toBe("Checker agent");
    expect(t("conn.checker.current")).toBe("installed");
    expect(t("conn.checker.missing")).toBe("missing");
    expect(t("conn.checker.outdated")).toBe("needs update");
    expect(t("conn.checker.foreign")).toMatch(/your own file/);
  });

  // fix-r1 F7 (UI-002): natural Czech for an outdated checker.
  it("says in Czech that the checker needs updating", () => {
    expect(t("conn.checker.outdated")).toBe("je potřeba aktualizovat");
  });

  it("types the list with the checker of each installed app", () => {
    const types = src("./types.ts");
    const at = types.indexOf("export interface AiAssistant ");
    expect(at, "AiAssistant").toBeGreaterThan(-1);
    const block = types.slice(at, types.indexOf("\n}", at));
    expect(block).toMatch(/\bchecker\??:/);
    for (const s of STATES) expect(types, s).toContain(`"${s}"`);
  });

  it("shows the checker's state per app and offers Fix when it is missing or outdated", () => {
    const view = src("./AiConnect.svelte");
    expect(view).toMatch(/app\.checker/);
    expect(view).toMatch(/conn\.checker\.\$\{/);
    expect(view).toMatch(/t\("conn\.checker"\)/);
    // The checker's file is in the tooltip with the configuration files.
    expect(view).toMatch(/checker[^\n]*\.file/);
    // The button is the primary Fix for a missing or outdated checker
    // (the choice lives in aiconnect.ts since fix-r1, table-tested below).
    const helper = src("./aiconnect.ts");
    expect(helper).toMatch(/"missing"/);
    expect(helper).toMatch(/"outdated"/);
    expect(view).toMatch(/connectButton\(app\)\.primary/);
  });

  // fix-r1 F1 (ERR-001): the entry was written, the checker file was not:
  // the restart hint stays and a technical line with the file is beside it.
  it("says the connection was saved when only the checker file failed, in all four languages", () => {
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      const text = dict["conn.checker.failed"];
      if (!text) bad.push(`${loc}: conn.checker.failed missing`);
      else if (/dacad|coin/i.test(text)) bad.push(`${loc}: names the reference program`);
      else if (text === dict["err.ai_config_io"]) bad.push(`${loc}: reads as the settings file error`);
    }
    expect(bad).toEqual([]);
    i18n.locale = "en";
    expect(t("conn.checker.failed")).toMatch(/^The connection was saved, but the checker agent file could not be written/);
    const view = src("./AiConnect.svelte");
    expect(view).toMatch(/afterConnect\(id, await api\.connectAiAssistant\(id\)\)/);
    expect(src("./aiconnect.ts")).toMatch(/checker_problem/);
    expect(view).toMatch(/t\("conn\.checker\.failed"\)/);
  });

  // fix-r2 A6 (ERR-002): the write can fail for any cause (no rights, a
  // file where the folder should be, a full disk); the system's message
  // beside the text names it, so the text names none.
  it("words a failed checker file without guessing its cause, in all four languages", () => {
    const expected: Record<string, string> = {
      cs: "Připojení se uložilo, ale soubor kontrolního agenta se nepodařilo zapsat. Soubor a důvod podle systému:",
      sk: "Pripojenie sa uložilo, ale súbor kontrolného agenta sa nepodarilo zapísať. Súbor a dôvod podľa systému:",
      en: "The connection was saved, but the checker agent file could not be written. The file and the system's reason:",
      de: "Die Verbindung wurde gespeichert, aber die Datei des Prüf-Agenten konnte nicht geschrieben werden. Datei und Grund laut System:",
    };
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      const text = dict["conn.checker.failed"] ?? "";
      if (text !== expected[loc]) bad.push(`${loc}: ${text}`);
      if (/práva|rights|Zugriffsrechte|prístupov/i.test(text)) bad.push(`${loc}: names access rights`);
    }
    expect(bad).toEqual([]);
  });

  // fix-r1 F2 (ERR-002): a file Tectora keeps shows its path and the next
  // step; `unreadable` has its own text.
  it("words a kept checker file with its own texts and a next step naming the button", () => {
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      for (const k of ["conn.checker.unreadable", "conn.checker.keep"]) {
        if (!dict[k]) bad.push(`${loc}: ${k} missing`);
        else if (/dacad|coin/i.test(dict[k])) bad.push(`${loc}: ${k} names the reference program`);
      }
      if (!dict["conn.checker.keep"]?.includes("{button}")) bad.push(`${loc}: keep names no button`);
      if (dict["conn.checker.unreadable"] === dict["conn.checker.foreign"]) bad.push(`${loc}: unreadable reads as foreign`);
    }
    expect(bad).toEqual([]);
    i18n.locale = "en";
    expect(t("conn.checker.keep", { button: t("conn.reconnect") })).toBe(
      "Tectora does not change this file. To use Tectora's checker, rename or delete it and press “Connect again”.",
    );
    const view = src("./AiConnect.svelte");
    expect(view).toMatch(/checkerKept\(app\)/);
    expect(view).toMatch(/<code class="path">\{app\.checker\.file\}<\/code>/);
  });
});

// fix-r1 T3 (TEST-003): every entry state x checker state gives one button
// and one mark; a checker the row asks to Fix gets the danger mark (UI-001).
describe("Connect AI's row for every entry and checker state", () => {
  const ENTRY = ["not_connected", "connected", "outdated"] as const;
  const CHECKER: (AiCheckerState | null)[] = ["missing", "current", "outdated", "foreign", "unreadable", null];
  const row = (state: AiAssistant["state"], checker: AiCheckerState | null): AiAssistant => ({
    id: "codex",
    name: "Codex",
    state,
    files: ["/h/.codex/config.toml"],
    checker: checker ? { state: checker, file: "/h/.codex/agents/tectora-roof-checker.toml" } : null,
  });
  // [entry, checker] -> [label, primary, mark, kept]
  const want: Record<string, [string, boolean, string, boolean]> = {
    "not_connected/missing": ["conn.connect", true, "none", false],
    "not_connected/current": ["conn.connect", true, "ok", false],
    "not_connected/outdated": ["conn.connect", true, "bad", false],
    "not_connected/foreign": ["conn.connect", true, "none", true],
    "not_connected/unreadable": ["conn.connect", true, "none", true],
    "not_connected/null": ["conn.connect", true, "none", false],
    "connected/missing": ["conn.fix", true, "bad", false],
    "connected/current": ["conn.reconnect", false, "ok", false],
    "connected/outdated": ["conn.fix", true, "bad", false],
    "connected/foreign": ["conn.reconnect", false, "none", true],
    "connected/unreadable": ["conn.reconnect", false, "none", true],
    "connected/null": ["conn.reconnect", false, "none", false],
    "outdated/missing": ["conn.fix", true, "bad", false],
    "outdated/current": ["conn.fix", true, "ok", false],
    "outdated/outdated": ["conn.fix", true, "bad", false],
    "outdated/foreign": ["conn.fix", true, "none", true],
    "outdated/unreadable": ["conn.fix", true, "none", true],
    "outdated/null": ["conn.fix", true, "none", false],
  };
  for (const e of ENTRY) {
    for (const c of CHECKER) {
      it(`${e} entry, ${c ?? "no"} checker`, () => {
        const a = row(e, c);
        const b = connectButton(a);
        expect([b.label, b.primary, checkerMark(a), checkerKept(a)]).toEqual(want[`${e}/${c}`]);
      });
    }
  }

  it("an agent error after Connect keeps the restart hint and adds the checker's failure", () => {
    const ok = afterConnect("codex", { change: "added" });
    expect(ok).toEqual({ done: "codex", agentFailed: null });
    const failed = afterConnect("codex", {
      change: "unchanged",
      checker_problem: { code: "ai_agent_io", file: "/h/.codex/agents/tectora-roof-checker.toml", detail: "/h/.codex/agents: File exists" },
    });
    expect(failed.done).toBe("codex");
    expect(failed.agentFailed).toEqual({ id: "codex", file: "/h/.codex/agents/tectora-roof-checker.toml", detail: "/h/.codex/agents: File exists" });
    // The list right after reads the checker missing: the row asks to Fix
    // it, with the danger mark, and the next press reports again.
    const after = row("connected", "missing");
    expect(connectButton(after)).toEqual({ label: "conn.fix", primary: true });
    expect(checkerMark(after)).toBe("bad");
  });
});
