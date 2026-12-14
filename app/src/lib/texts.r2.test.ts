// Review 2026-12-13 r2: wording of notices and hints in all four languages.
import { describe, expect, it } from "vitest";
import { DICTS, i18n, t } from "./i18n.svelte";
import { hasRoofWarning, resultWarnings, warningText } from "./results";
import type { CalcResult, RoofWarning } from "./types";
import { AT_EAVE } from "./limits";

const LOCALES = Object.keys(DICTS) as (keyof typeof DICTS)[];
const each = (f: (l: keyof typeof DICTS) => void) => {
  for (const l of LOCALES) {
    i18n.locale = l;
    f(l);
  }
  i18n.locale = "cs";
};

describe("a half-hip or break above the ridge (UI-106)", () => {
  // The field's hint says what Results say: no effect, or a distorted roof.
  const said = { cs: "nemá vliv nebo střechu zkreslí", sk: "nemá vplyv alebo strechu skreslí", en: "no effect or distorts the roof", de: "keine Wirkung oder verzerrt das Dach" };
  it("hints that it has no effect or distorts the roof, in every language", () =>
    each((l) => {
      for (const k of ["edge.halfHipAboveRidgeHint", "edge.breakAboveRidgeHint"]) {
        expect(t(k, { v: "7,20" }), `${l} ${k}`).toContain(said[l]);
        expect(t(k, { v: "7,20" }), `${l} ${k}`).not.toMatch(/does not change|nemění|nemení|ändert das Dach daher nicht/);
      }
    }));
});

describe("a level at the eave (UX-104)", () => {
  const cm = { cs: "2,5 cm", sk: "2,5 cm", en: "2.5 cm", de: "2,5 cm" };
  it("says the level must be at least 2.5 cm above the eave, in every language", () =>
    each((l) => {
      for (const k of ["wall.rule.break_below_eave", "wall.rule.half_hip_below_eave"]) expect(t(k), `${l} ${k}`).toContain(cm[l]);
      expect(warningText({ kind: "stacked_at_eave", value: 0, edges: [1, 3] }), l).toContain(cm[l]);
    }));
  it("bounds the fields by the core's limit", async () => {
    // The module names are built at run time: the UI has no Node type definitions.
    const fs: { readFileSync(p: URL, enc: "utf8"): string } = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const rules = fs.readFileSync(new URL("../../../crates/tectora-core/src/edit/wallrules.rs", import.meta.url), "utf8");
    expect(Number(rules.match(/pub const AT_EAVE: f64 = ([\d.]+);/)?.[1])).toBe(AT_EAVE);
  });
});

describe("one wall at the eave (UX-106)", () => {
  const one = { cs: /^Stěna 2 má /, sk: /^Stena 2 má /, en: /^Wall 2 has /, de: /^Die Wand 2 hat / };
  it("names one wall in the singular, several in the plural", () =>
    each((l) => {
      expect(warningText({ kind: "stacked_at_eave", value: 0, edges: [1] }), l).toMatch(one[l]);
      expect(warningText({ kind: "stacked_at_eave", value: 0, edges: [1, 3] }), l).toContain("2, 4");
      expect(warningText({ kind: "stacked_at_eave", value: 0, edges: [1, 3] }), l).not.toMatch(one[l]);
    }));
});

describe("a corrected join (UX-103)", () => {
  const w: RoofWarning = { kind: "join_corrected", value: 2, code: "OL" };
  const result = { parts: [{ name: "A", geometry: { faces: [], lines: [], gables: [], warnings: [w] } }] } as unknown as CalcResult;
  it("is a notice: no orange mark on the Results tab, listed as a notice", () => {
    expect(hasRoofWarning(result)).toBe(false);
    expect(resultWarnings(result).map((x) => x.notice)).toEqual([true]);
  });
  const already = { cs: "už jsou opravená", sk: "už opravené", en: "already corrected", de: "bereits korrigiert" };
  it("says the figures are already corrected, without jargon, in every language", () =>
    each((l) => {
      const s = warningText(w);
      expect(s, l).toContain(already[l]);
      expect(s, l).toContain("2,00".replace(",", l === "en" ? "." : ","));
      expect(s, l).not.toMatch(/standard|štandard|Standard/);
      expect(t("res.notice.title"), l).not.toBe("res.notice.title");
    }));
});

describe("the lowest level above the eave the fields take (code review CODE-002)", () => {
  it("is a value in mm the core takes, for every whole-cm eave up to 10 m", async () => {
    const { levelFloor } = await import("./limits");
    for (let cm = 0; cm <= 1000; cm++) {
      const eave = cm / 100;
      const min = levelFloor(eave);
      // What the field names in its range is what the user types.
      const typed = Number(min.toFixed(3));
      expect(typed, `eave ${eave}`).toBeGreaterThanOrEqual(min);
      // wallrules::at_eave: less than AT_EAVE - 1e-9 above the eave is at the eave.
      expect(typed - eave, `eave ${eave}`).toBeGreaterThanOrEqual(AT_EAVE - 1e-9);
      expect(typed - eave, `eave ${eave}`).toBeLessThan(AT_EAVE + 0.001);
    }
  });
});
