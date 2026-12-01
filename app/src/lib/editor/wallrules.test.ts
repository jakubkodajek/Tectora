import { describe, expect, it } from "vitest";
import { DICTS, i18n } from "../i18n/index.svelte";
import { parseWallRefusal, wallRefusalOf, wallRuleText } from "./wallrules";

describe("the core's wall-rule refusals in the app (audit r25 HUNT-2402, ERR-2403)", () => {
  it("reads the core's refusal texts", () => {
    expect(parseWallRefusal("edge 0: break_below_eave: pitch break lies below the eave")).toEqual({ owner: "part", index: 0, edge: 0, code: "break_below_eave" });
    expect(parseWallRefusal("part 1, edge 2: break_on_gable: pitch breaks apply …")).toEqual({ owner: "part", index: 1, edge: 2, code: "break_on_gable" });
    expect(parseWallRefusal("design `x` was changed …: dormer 0, edge 1: half_hip_below_eave: …")).toEqual({ owner: "dormer", index: 0, edge: 1, code: "half_hip_below_eave" });
    expect(parseWallRefusal("edge 0: pitch_range: …")).toBeNull();
    expect(parseWallRefusal("Tower 1 would stand over chimney 1")).toBeNull();
  });

  it("takes an object, a text or nothing as the answer", () => {
    expect(wallRefusalOf(null)).toBeNull();
    expect(wallRefusalOf(undefined)).toBeNull();
    expect(wallRefusalOf({ owner: "part", index: 0, edge: 3, code: "break_duplicate" })).toEqual({ owner: "part", index: 0, edge: 3, code: "break_duplicate" });
    expect(wallRefusalOf({ code: "refused", message: "edge 1: break_below_half_hip: …" })?.code).toBe("break_below_half_hip");
    expect(wallRefusalOf({ code: "out_of_range", detail: "edge 2: break_below_eave: …" })?.edge).toBe(2);
    expect(wallRefusalOf({ code: "nope" })).toBeNull();
    expect(parseWallRefusal("edge 0: toString: x")).toBeNull();
  });

  it("names the building and the wall in every language, without a raw code", () => {
    const p = { parts: [{ name: "Dům", edges: [] }, { name: "Garáž", edges: [] }] } as never;
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      for (const code of ["break_on_gable", "break_below_eave", "break_duplicate", "half_hip_below_eave", "break_below_half_hip"]) {
        const text = wallRuleText({ owner: "part", index: 1, edge: 2, code }, p);
        expect(text, `${locale} ${code}`).toContain("„Garáž“");
        expect(text, `${locale} ${code}`).toContain(" 3: ");
        expect(text, `${locale} ${code}`).not.toMatch(/_|wallrule|prob\./);
      }
    }
    i18n.locale = "cs";
  });
});
