// Audit round 23, half B: the refusals of the on-roof rule by name (ARCH-2201, UX-2201, UX-2204).
import { describe, expect, it } from "vitest";
import { describeError, offRoofFromDetail, offRoofReason, towerRefusal } from "./errors";
import { i18n, t } from "./i18n.svelte";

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
