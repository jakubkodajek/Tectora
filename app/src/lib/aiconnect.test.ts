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

const sources = import.meta.glob(["./AiConnect.svelte", "./types.ts"], {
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
    // The button is the primary Fix for a missing or outdated checker.
    expect(view).toMatch(/"missing"/);
    expect(view).toMatch(/"outdated"/);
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
    expect(view).toMatch(/checker_problem/);
    expect(view).toMatch(/t\("conn\.checker\.failed"\)/);
  });
});
