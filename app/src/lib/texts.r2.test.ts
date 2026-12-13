// Review 2026-12-13 r2: wording of notices and hints in all four languages.
import { describe, expect, it } from "vitest";
import { DICTS, i18n, t } from "./i18n.svelte";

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
