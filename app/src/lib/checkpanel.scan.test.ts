// Source scans of the findings panel and its wiring (plan
// target/work/check-session/plan.md, design 7; decisions "PR B"). The repo
// has no component harness for vitest; the behaviour is covered by
// app/e2e/check-panel.e2e.ts. Register new code here instead of renaming it
// past the scan (lesson 2026-11-28).
import { describe, expect, it } from "vitest";

const sources = import.meta.glob(["./CheckPanel.svelte", "./checkpanel.ts", "./AiPanel.svelte", "./PlanView.svelte", "./Editor.svelte", "./api.ts"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const src = (f: string) => sources[f] ?? "";

describe("the findings panel", () => {
  it("exists as CheckPanel.svelte with its pure helper checkpanel.ts", () => {
    expect(src("./CheckPanel.svelte").length, "CheckPanel.svelte").toBeGreaterThan(0);
    expect(src("./checkpanel.ts").length, "checkpanel.ts").toBeGreaterThan(0);
  });

  it("renders AI texts (finding summaries, notes) as plain text, never as HTML", () => {
    for (const f of ["./CheckPanel.svelte", "./checkpanel.ts", "./AiPanel.svelte", "./PlanView.svelte"]) {
      expect(src(f), f).not.toMatch(/\{@html/);
      expect(src(f), f).not.toMatch(/innerHTML|outerHTML|insertAdjacentHTML/);
    }
  });

  it("is mounted in the AI tab, and the plan takes its marks as a prop", () => {
    expect(src("./AiPanel.svelte")).toMatch(/<CheckPanel\b/);
    expect(src("./PlanView.svelte")).toMatch(/\bcheckMarks\b/);
    expect(src("./Editor.svelte")).toMatch(/\bcheckMarks\b/);
  });

  it("has the five calls in api.ts with the commands' argument names", () => {
    const api = src("./api.ts");
    expect(api).toMatch(/invoke<[^>]*>\(\s*"check_status",\s*\{\s*id\s*\}\s*\)/);
    expect(api).toMatch(/invoke<[^>]*>\(\s*"decide_finding",\s*\{\s*id,\s*finding,\s*decision\s*\}\s*\)/);
    expect(api).toMatch(/invoke<[^>]*>\(\s*"confirm_unsure",\s*\{\s*id,\s*reading,\s*confirmed\s*\}\s*\)/);
    expect(api).toMatch(/invoke<[^>]*>\(\s*"end_check",\s*\{\s*id\s*\}\s*\)/);
    expect(api).toMatch(/invoke<[^>]*>\(\s*"allow_fix_round",\s*\{\s*id\s*\}\s*\)/);
    expect(api).toMatch(/export function onCheckChanged\(/);
  });
});
