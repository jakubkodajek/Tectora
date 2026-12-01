// Audit round 24, half B: unit guards (UX-2304).
import { describe, expect, it } from "vitest";
import { describeFigure } from "./changes";
import { i18n } from "./i18n.svelte";
import { emptyProject } from "./types";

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
