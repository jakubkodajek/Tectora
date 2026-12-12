// The editor's error bar for a roof stopped by a gable in line with an eave
// (review 2026-12-12 MATH-003): the core's `gable_in_line` warning names the
// walls; the bar says so and "Show" selects the gable wall.
import { describe, expect, it } from "vitest";
import { blamedWalls, describeCalcError } from "./errors";
import { DICTS, i18n, type Locale } from "./i18n.svelte";
import { emptyProject, type CalcError, type CalcResult, type RoofWarning } from "./types";

const cut: CalcError = { kind: "cut", message: "x" };

/** A result of `n` buildings; `geo[i]` gives building i its error and warnings. */
function result(n: number, geo: Record<number, { error?: CalcError; warnings?: RoofWarning[] }>): CalcResult {
  return {
    parts: Array.from({ length: n }, (_, i) => ({
      name: `P${i}`,
      geometry: { faces: [], lines: [], gables: [], ...(geo[i] ?? {}) },
      quantities: {} as never,
    })),
    totals: {} as never,
    codes: {},
    problems: [],
  } as CalcResult;
}

const inLine: RoofWarning = { kind: "gable_in_line", value: 0, edges: [3, 4] };

describe("walls the core blames for a stopped roof", () => {
  it("takes them from the building that carries the warning", () => {
    // One error stops every roof; only the failing building carries the warning.
    const r = result(2, { 0: { error: { ...cut, parts: [1] } }, 1: { error: { ...cut, parts: [1] }, warnings: [inLine] } });
    expect(blamedWalls(r)).toEqual({ part: 1, gable: 3, eave: 4 });
  });

  it("is none without the warning, or without an error", () => {
    expect(blamedWalls(null)).toBeNull();
    expect(blamedWalls(result(1, { 0: { error: cut } }))).toBeNull();
    expect(blamedWalls(result(1, { 0: { warnings: [inLine] } }))).toBeNull();
    expect(blamedWalls(result(1, { 0: { error: cut, warnings: [{ kind: "gable_in_line", value: 0, edges: [2] }] } }))).toBeNull();
  });
});

describe("the error bar of a gable in line with an eave", () => {
  it("names both walls, from 1, instead of the general hint", () => {
    for (const l of ["cs", "sk", "en", "de"] as Locale[]) {
      i18n.locale = l;
      const d = describeCalcError(cut, undefined, { part: 0, gable: 3, eave: 4 });
      expect(d.hint, l).toBe(DICTS[l]["res.warn.gable_in_line"].replace("{a}", "4").replace("{b}", "5"));
      expect(d.hint, l).not.toContain(DICTS[l]["calc.hint.cut"]);
      expect(d.code).toBe("cut");
    }
  });

  it("shows the gable wall", () => {
    i18n.locale = "en";
    expect(describeCalcError(cut, undefined, { part: 0, gable: 3, eave: 4 }).show).toEqual({ part: 0, edge: 3 });
    const p = emptyProject("x");
    const walls = [{}, {}, {}, {}, {}];
    p.parts = [
      { name: "Main", edges: walls },
      { name: "Garage", edges: walls },
    ] as never;
    const d = describeCalcError({ ...cut, parts: [1] }, p, { part: 1, gable: 2, eave: 1 });
    expect(d.show).toEqual({ part: 1, edge: 2 });
    // A wall the project no longer has (a stale result) is not selected.
    expect(describeCalcError({ ...cut, parts: [1] }, p, { part: 1, gable: 7, eave: 1 }).show).toEqual({ part: 1, edge: 0 });
    // Several buildings: the others still wait for this one.
    expect(d.hint).toContain(DICTS.en["calc.hint.othersWait"]);
    expect(d.hint.startsWith(DICTS.en["res.warn.gable_in_line"].replace("{a}", "3").replace("{b}", "2"))).toBe(true);
  });

  it("keeps the general hint and wall 1 of the failing building otherwise", () => {
    i18n.locale = "en";
    expect(describeCalcError(cut).hint).toBe(DICTS.en["calc.hint.cut"]);
    expect(describeCalcError(cut).show).toBeNull();
    const p = emptyProject("x");
    p.parts = [
      { name: "Main", edges: [] },
      { name: "Garage", edges: [] },
    ] as never;
    expect(describeCalcError({ ...cut, parts: [1] }, p).show).toEqual({ part: 1, edge: 0 });
    // A building index the project does not have is not shown.
    expect(describeCalcError({ ...cut, parts: [5] }, p).show).toBeNull();
  });
});
