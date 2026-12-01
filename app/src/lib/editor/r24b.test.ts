// Audit round 24, half B: unit guards (UX-2304).
import { describe, expect, it } from "vitest";
import { describeFigure } from "../review/changes";
import { i18n, t } from "../i18n/index.svelte";
import { emptyProject } from "../core/types";

describe("the review's figures of a side the core did not calculate (UX-2304)", () => {
  it("a building not calculated before reads — for every figure, also with a tower's area and lines", () => {
    const p = emptyProject("x");
    for (const l of ["cs", "sk", "en", "de"] as const) {
      i18n.locale = l;
      const before = { stored: true, current: false };
      const area = describeFigure({ key: "roof_area", stored: 16.22, current: 242.65 }, p, before);
      expect(area).toContain("— →");
      expect(area).not.toMatch(/16[,.]22|\+226/);
      const ridge = describeFigure({ key: "line:F", stored: 0, current: 23.21 }, p, before);
      expect(ridge).toContain("— →");
      expect(ridge).not.toMatch(/0[,.]00|\+23/);
      // Now not calculated: the figures of now read —.
      expect(describeFigure({ key: "roof_area", stored: 242.65, current: 16.22 }, p, { stored: false, current: true })).toMatch(/→ —$/);
    }
    i18n.locale = "en";
    // Both sides calculated: a difference as before.
    expect(describeFigure({ key: "roof_area", stored: 182.4, current: 195.12 }, p, { stored: false, current: false })).toContain("(+12.72)");
    // Without the roof state (before it is known) a 0 still says it.
    expect(describeFigure({ key: "roof_area", stored: 0, current: 230.5 }, p)).toContain("— →");
    i18n.locale = "cs";
  });

  it("the review banner passes the core's roof state of both sides", async () => {
    const files = import.meta.glob(["./Editor.svelte"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
    const editor = files["./Editor.svelte"];
    expect(editor).toContain("describeFigure(d, project, reviewUncalculated)");
    expect(editor).toMatch(/reviewUncalculated = \$derived\(\{ stored: uncalculated\(beforeResult\), current: uncalculated\(result\) \}\)/);
  });
});

import { resultWarnings } from "./results";
import type { CalcResult } from "../core/types";

describe("the fallback line beside a break above the ridge (UX-2305)", () => {
  const result = { parts: [{ name: "A", geometry: { warnings: [{ kind: "not_calculated_by_core", value: 0 }] } }] } as unknown as CalcResult;
  it("says the roof went without the break, in every language, only for a building with such a break", () => {
    for (const l of ["cs", "sk", "en", "de"] as const) {
      i18n.locale = l;
      const plain = resultWarnings(result)[0].text;
      const brk = resultWarnings(result, new Set([0]))[0].text;
      expect(brk).not.toBe(plain);
      expect(resultWarnings(result, new Set([1]))[0].text).toBe(plain);
    }
    i18n.locale = "en";
    expect(resultWarnings(result, new Set([0]))[0].text).toMatch(/without the pitch break above the ridge/);
    expect(resultWarnings(result, new Set([0]))[0].text).not.toMatch(/check the roof/);
    i18n.locale = "cs";
  });
});

import { outboxRowText, type OutboxEntry } from "../report/bugreport";

describe("a held AI report's description (ARCH-2302)", () => {
  const long = "The roof area on the south side looks about two square metres too small compared with the drawing; please check it. Customer Jan Novák, Hlavní 12, Brno.";
  const row = (o: Partial<OutboxEntry>): OutboxEntry => ({ file_name: "r.zip", state: "held", source: "mcp", reporter: "claude-ai", created_ms: 0, job_id: "j", last_error: null, ...o });
  it("shows the core's cut start with its mark and offers the whole text before Send", () => {
    i18n.locale = "en";
    const cut = long.slice(0, 119) + "…";
    const r = outboxRowText(row({ description: cut, full_description: long }));
    expect(r.description).toContain("…");
    expect(r.full).toContain("Hlavní 12, Brno.");
    expect(r.full).toBe(t("ai.quoted", { s: long }));
  });
  it("offers nothing more when the start is the whole text, for the colleague's own rows, and with an older core", () => {
    expect(outboxRowText(row({ description: "short", full_description: "short" })).full).toBeNull();
    expect(outboxRowText(row({ state: "waiting", source: "app", reporter: "user", description: "x…", full_description: long })).full).toBeNull();
    expect(outboxRowText(row({ description: long.slice(0, 120) })).full).toBeNull();
  });
  it("names the toggle in every language", async () => {
    const { DICTS } = await import("../i18n/index.svelte");
    for (const l of ["cs", "sk", "en", "de"] as const) {
      expect(DICTS[l]["report.outbox.descriptionAll"], l).toBeTruthy();
      expect(DICTS[l]["report.outbox.descriptionLess"], l).toBeTruthy();
    }
  });
});

describe("a held row never claims the customer without the job (r24 TEST-2308 O6 / V2)", () => {
  it("names the customer only together with the job", () => {
    i18n.locale = "en";
    const base: OutboxEntry = { file_name: "r.zip", state: "held", source: "mcp", reporter: "claude-ai", created_ms: 0, job_id: "j", last_error: null };
    const alone = outboxRowText({ ...base, includes: ["customer"] }).includes ?? "";
    expect(alone).not.toContain(t("report.outbox.inc.customer"));
    expect(alone).toContain(t("report.outbox.inc.none"));
    const both = outboxRowText({ ...base, includes: ["job", "customer"] }).includes ?? "";
    expect(both).toContain(t("report.outbox.inc.customer"));
    i18n.locale = "cs";
  });
});
