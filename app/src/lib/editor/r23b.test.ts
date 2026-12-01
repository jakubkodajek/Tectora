// Audit round 23, half B: the refusals of the on-roof rule by name (ARCH-2201, UX-2201, UX-2204).
import { describe, expect, it } from "vitest";
import { describeError, offRoofFromDetail, offRoofReason, towerRefusal } from "../core/errors";
import { i18n, t } from "../i18n/index.svelte";

describe("on-roof refusals (r23 ARCH-2201, UX-2201, UX-2204)", () => {
  it("a save refused for a dormer in a shaft names the dormer and the tower, not windows", () => {
    i18n.locale = "en";
    const d = describeError(
      { code: "out_of_range", detail: "object_off_roof: dormer 0 would run 2.21 m² into the shaft of tower 1; a dormer must stay clear of a tower's shaft: move it or make it narrower" },
      "save",
    );
    expect(d.message).toBe(t("opening.dormerInShaft", { n: 1, a: "2.21", tower: 2 }));
    expect(d.message).not.toBe(t("err.object_off_roof"));
  });
  it("a tower over an object is named in the save and beside the tower dialog's OK", () => {
    i18n.locale = "cs";
    const detail = "tower_over_object: tower 0 would stand over chimney 2 (0.36 m²); move the tower or the object";
    expect(offRoofFromDetail(detail)).toEqual({ kind: "chimney", index: 2, off_area: 0.36, tower: 0, by_tower: true });
    const want = t("tower.overObject", { tower: 1, what: t("tower.over.chimney"), n: 3, a: "0,36" });
    expect(describeError({ code: "out_of_range", detail }, "save").message).toBe(want);
    expect(towerRefusal({ code: "tower_over_object", detail })?.text).toBe(want);
  });
  it("an overlap under 0.005 m² says touches, not 0,00 m²", () => {
    i18n.locale = "cs";
    const touch = offRoofReason({ kind: "dormer", index: 0, off_area: 0.0004, tower: 1 });
    expect(touch).toBe(t("opening.dormerTouchesShaft", { n: 1, tower: 2 }));
    expect(touch).not.toMatch(/0,00/);
    expect(offRoofReason({ kind: "window", index: 0, off_area: 0.002, tower: 0, by_tower: true })).toBe(
      t("tower.overObjectTouch", { tower: 1, what: t("tower.over.window"), n: 1 }),
    );
  });
});

import { groupTotal } from "./results";
import { SUB_CODES } from "../core/linecodes";

describe("Results rows of several codes (r23 MATH-2203)", () => {
  it("the O row is OL + OR as rounded per code, not the raw sum rounded", () => {
    // chim_mixed: raw OL = OR = 10.2846; every other listing gives 10.28 each.
    const codes: { [k: string]: number } = { OL: 10.28, OR: 10.28 };
    expect(groupTotal(SUB_CODES.O, (c) => codes[c], 20.5692)).toBe(20.56);
    expect(groupTotal(SUB_CODES.W, (c) => codes[c], 1.234)).toBe(1.234);
    const w: { [k: string]: number } = { WV: 2.6, WS: 1.15, WH: 0.1 };
    expect(groupTotal(SUB_CODES.W, (c) => w[c], 3.8549)).toBe(3.85);
  });
});

import { shownName } from "./results";

describe("long names in Results (r23 HUNT-2203)", () => {
  it("cuts a name past 80 characters with an ellipsis and keeps a short one", () => {
    const long = "W".repeat(200);
    expect(Array.from(shownName(long))).toHaveLength(80);
    expect(shownName(long).endsWith("…")).toBe(true);
    expect(shownName("Věž 1")).toBe("Věž 1");
    expect(shownName("ř".repeat(80))).toBe("ř".repeat(80));
  });
});

import { describeChange, describeFigure } from "../review/changes";
import { emptyProject } from "../core/types";

describe("the review's change lines (r23 UX-2202, UX-2203)", () => {
  it("an AI's pitch break is named with its height and pitch", () => {
    i18n.locale = "en";
    const p = emptyProject("x");
    const c = (after: unknown) => describeChange({ kind: "modified", field: "breaks", edge: 0, before: [], after } as never, p);
    expect(c([{ height: 4.2, pitch_deg: 25 }])).toBe("Wall 1: pitch break at 4.20 m at 25°");
    expect(c([{ height: 4.2, pitch_deg: 25 }, { height: 5.1, pitch_deg: 15 }])).toBe("Wall 1: pitch breaks at 4.20 m at 25°; 5.10 m at 15°");
    expect(c([])).toBe("Wall 1: pitch breaks removed");
    expect(c(null)).toBe("Wall 1: pitch breaks removed");
    expect(c("broken")).toBe("Wall 1: pitch breaks changed");
    for (const l of ["cs", "sk", "de"] as const) {
      i18n.locale = l;
      expect(c([{ height: 4.2, pitch_deg: 25 }])).toMatch(/4,20 m.*25°/);
    }
  });
  it("a roof that was not calculated before reads — , not 0,00 and a difference", () => {
    i18n.locale = "de";
    const p = emptyProject("x");
    const area = describeFigure({ key: "roof_area", stored: 0, current: 230.5 }, p);
    expect(area).toContain("— →");
    expect(area).not.toMatch(/0,00|\+230/);
    expect(describeFigure({ key: "ridge_height", stored: 0, current: 5.94 }, p)).not.toContain("0,00");
    expect(describeFigure({ key: "roof_area", stored: 182.4, current: 195.12 }, p)).toContain("(+12,72)");
  });
});

import { boxMeetsRings } from "../plan/planlabels";

describe("labels and towers (r23 TEST guard, vitest mutant V01)", () => {
  const ring = [{ x: 40, y: 40 }, { x: 60, y: 40 }, { x: 60, y: 60 }, { x: 40, y: 60 }];
  it("a tall label box that crosses a tower's side without a corner inside meets it", () => {
    expect(boxMeetsRings({ x0: 30, y0: 30, x1: 45, y1: 70 }, [ring])).toBe(true);
  });
});
