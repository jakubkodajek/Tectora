import { describe, expect, it } from "vitest";
import { DICTS, i18n } from "./i18n.svelte";
import { areaListShown, areaRows, failedParts, hasRoofWarning, joinedWith, objectCounts, offRoofWarning, resultWarnings, roofState, warningText } from "./results";
import type { CalcResult, Project, RoofWarning } from "./types";
import { num } from "./format";

const part = (name: string, joined_with?: number[]) => ({
  name,
  geometry: { faces: [], lines: [], gables: [], joined_with },
  quantities: {} as CalcResult["parts"][number]["quantities"],
});

describe("joinedWith", () => {
  it("takes the joins from the calculation, not from the plan", () => {
    // Two buildings 0.8 m apart with 0.5 m overhangs: the plan guess called
    // them joined, the calculation does not join them (ARCH-008).
    const apart = { parts: [part("A"), part("B")] } as unknown as CalcResult;
    expect(joinedWith(apart)).toEqual([[], []]);
    const joined = { parts: [part("A", [1]), part("B", [0])] } as unknown as CalcResult;
    expect(joinedWith(joined)).toEqual([[1], [0]]);
    expect(joinedWith(null)).toEqual([]);
  });
});

describe("areaRows", () => {
  it("lists the hand-drawn faces after the parts, and the rows add up to the total (UX-009)", () => {
    i18n.locale = "cs";
    const withArea = (name: string, roof_area: number) => ({ ...part(name), quantities: { roof_area } as CalcResult["parts"][number]["quantities"] });
    const result = {
      parts: [withArea("Hlavní", 152.73), withArea("Křídlo", 20.5)],
      manual_faces: [
        { label: "Stříška", pitch_deg: 60, area: 6 },
        { label: "", pitch_deg: 0, area: 8 },
      ],
      totals: { roof_area: 187.23 },
    } as unknown as CalcResult;
    const rows = areaRows(result);
    expect(rows.map((r) => r.name)).toEqual(["Hlavní", "Křídlo", "Stříška", "Plocha 2"]);
    expect(rows.map((r) => r.manual)).toEqual([false, false, true, true]);
    const sum = rows.reduce((s, r) => s + r.area, 0);
    expect(sum).toBeCloseTo(result.totals.roof_area, 9);
    // One part and one face: two rows, so the list is shown.
    const one = { parts: [withArea("A", 10)], manual_faces: [{ label: "", pitch_deg: 30, area: 2 }], totals: { roof_area: 12 } } as unknown as CalcResult;
    expect(areaRows(one).length).toBe(2);
    // Older results without the field: the parts only.
    const old = { parts: [withArea("A", 10)], totals: { roof_area: 10 } } as unknown as CalcResult;
    expect(areaRows(old).map((r) => r.name)).toEqual(["A"]);
    expect(areaRows(null)).toEqual([]);
  });
});

describe("warningText", () => {
  const kinds: RoofWarning[] = [
    { kind: "cut_exceeds_face", value: 27.34, edges: [0] },
    { kind: "dormer_off_roof", value: 0, dormer: 1 },
    { kind: "not_calculated_by_core", value: 0 },
    { kind: "window_off_roof", value: 0, item: 0 },
    { kind: "chimney_off_roof", value: 0, item: 2 },
    { kind: "opening_off_roof", value: 0, item: 1 },
  ];
  it("names the window, chimney or opening left out, numbered from 1", () => {
    i18n.locale = "en";
    expect(warningText(kinds[3])).toContain("Roof window 1 ");
    expect(warningText(kinds[4])).toContain("Chimney 3 ");
    expect(warningText(kinds[5])).toContain("Opening 2 ");
    i18n.locale = "cs";
    expect(warningText(kinds[3])).toContain("Střešní okno 1 ");
  });
  it("says what Tectora did where the standard calculation stops: cm, m and walls from 1 (TEST-007)", () => {
    const merged: RoofWarning = { kind: "merged_planes", value: 0.0225, edges: [0, 2] };
    const over: RoofWarning = { kind: "plane_over_wall", value: 2.0977, edges: [0, 2] };
    const wing: RoofWarning = { kind: "wing_joined", value: 0, edges: [0, 1, 7] };
    i18n.locale = "cs";
    expect(warningText(merged)).toContain("stěn 1 a 3");
    expect(warningText(merged)).toContain("2,25 cm");
    expect(warningText(over)).toContain("stěny 1");
    expect(warningText(over)).toContain("stěny 3");
    expect(warningText(over)).toContain("2,10 m");
    expect(warningText(wing)).toContain("1, 2, 8");
    i18n.locale = "en";
    expect(warningText(merged)).toContain("walls 1 and 3");
    expect(warningText(merged)).toContain("2.25 cm");
    expect(warningText(wing)).toContain("walls 1, 2, 8");
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      for (const w of [merged, over, wing, { kind: "not_calculated_by_core", value: 0 } as RoofWarning]) {
        const text = warningText(w);
        expect(text, `${locale} ${w.kind}`).not.toContain("{");
        expect(text, `${locale} ${w.kind}`).not.toMatch(/dacad|res\.warn/i);
        expect(text.length, `${locale} ${w.kind}`).toBeGreaterThan(30);
      }
    }
  });

  it("names the lowered gables from 1 and the eave they were calculated at (Vacková garage, 2026-11-29)", () => {
    const g: RoofWarning = { kind: "gables_lowered", value: 2.52, edges: [0, 1, 3] };
    i18n.locale = "cs";
    expect(warningText(g)).toContain("1, 2, 4");
    expect(warningText(g)).toContain("2,52 m");
    i18n.locale = "en";
    expect(warningText(g)).toContain("walls 1, 2, 4");
    expect(warningText(g)).toContain("2.52 m");
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      const text = warningText(g);
      expect(text, locale).not.toContain("{");
      expect(text, locale).not.toMatch(/dacad|res\.warn/i);
    }
  });

  it("names the dormer partly beside its building from 1 with the width along its front, never as a height (MODEL-020)", () => {
    const w: RoofWarning = { kind: "dormer_beside_building", value: 0.6, dormer: 1 };
    i18n.locale = "cs";
    expect(warningText(w)).toContain("Vikýř 2");
    expect(warningText(w)).toContain("0,60 m");
    i18n.locale = "en";
    expect(warningText(w)).toContain("Dormer 2");
    expect(warningText(w)).toContain("0.60 m");
    expect(warningText(w)).not.toMatch(/above|pitch/);
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      const text = warningText(w);
      expect(text, locale).not.toContain("{");
      expect(text, locale).not.toMatch(/dacad|res\.warn/i);
    }
    i18n.locale = "cs";
  });

  it("names the walls taken without their overhang from 1, one wall in the singular, a dormer's by its dormer (MODEL-024)", () => {
    const two: RoofWarning = { kind: "overhang_left_out", value: 0.5, edges: [2, 5] };
    const one: RoofWarning = { kind: "overhang_left_out", value: 0.45, edges: [3] };
    const dormer: RoofWarning = { kind: "overhang_left_out", value: 0.3, dormer: 1 };
    i18n.locale = "cs";
    expect(warningText(two)).toContain("Stěny 3, 6");
    expect(warningText(two)).toContain("0,50 m");
    expect(warningText(one)).toContain("Stěna 4");
    expect(warningText(one)).toContain("0,45 m");
    expect(warningText(dormer)).toContain("Vikýř 2");
    i18n.locale = "en";
    expect(warningText(two)).toContain("Walls 3, 6");
    expect(warningText(one)).toContain("Wall 4");
    expect(warningText(one)).toContain("0.45 m");
    expect(warningText(dormer)).toContain("Dormer 2");
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      for (const w of [two, one, dormer]) {
        const text = warningText(w);
        expect(text, locale).not.toContain("{");
        expect(text, locale).not.toMatch(/dacad|res\.warn/i);
      }
    }
    i18n.locale = "cs";
  });

  it("has every new warning in all four languages", () => {
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      for (const w of kinds) expect(DICTS[locale][`res.warn.${w.kind}`], `${locale} ${w.kind}`).toBeTruthy();
      expect(DICTS[locale]["opening.tooLarge"], locale).toBeTruthy();
    }
  });
  it("fills in the values", () => {
    i18n.locale = "en";
    expect(warningText(kinds[0])).toContain("27.34");
    expect(warningText(kinds[1])).toContain("Dormer 2");
    expect(warningText(kinds[2])).not.toMatch(/DACAD|core/i);
  });
});

describe("warningText for every kind", () => {
  // A Record over the union: `npm run check` fails when types.ts gains a kind
  // this list lacks (the core test ui_texts.rs ties types.ts to check/mod.rs).
  const every: Record<RoofWarning["kind"], RoofWarning> = {
    outside_outline: { kind: "outside_outline", value: 0.31 },
    overlapping_faces: { kind: "overlapping_faces", value: 1.25 },
    area_mismatch: { kind: "area_mismatch", value: 0.034 },
    merged_walls: { kind: "merged_walls", value: 0, edges: [1, 2] },
    plane_over_wall: { kind: "plane_over_wall", value: 2.1, edges: [0, 2] },
    merged_planes: { kind: "merged_planes", value: 0.02, edges: [0, 2] },
    wing_joined: { kind: "wing_joined", value: 0, edges: [0, 1] },
    gables_lowered: { kind: "gables_lowered", value: 2.52, edges: [0, 1, 3] },
    dormer_not_calculated: { kind: "dormer_not_calculated", value: 0, dormer: 1 },
    covered: { kind: "covered", value: 0 },
    cut_exceeds_face: { kind: "cut_exceeds_face", value: 3.5, edges: [0] },
    dormer_off_roof: { kind: "dormer_off_roof", value: 0, dormer: 0 },
    window_off_roof: { kind: "window_off_roof", value: 0, item: 0 },
    chimney_off_roof: { kind: "chimney_off_roof", value: 0, item: 0 },
    opening_off_roof: { kind: "opening_off_roof", value: 0, item: 0 },
    not_calculated_by_core: { kind: "not_calculated_by_core", value: 0 },
    doubled_line: { kind: "doubled_line", value: 0.82 },
    far_from_origin: { kind: "far_from_origin", value: 30010 },
    no_roof_area: { kind: "no_roof_area", value: 0 },
    objects_overlap: { kind: "objects_overlap", value: 2 },
    dormer_above_roof: { kind: "dormer_above_roof", value: 9.65 },
    inside_another: { kind: "inside_another", value: 0 },
    merged_materials: { kind: "merged_materials", value: 0, edges: [0, 1] },
    hidden_under_neighbour: { kind: "hidden_under_neighbour", value: 2.4 },
    uncovered_plan: { kind: "uncovered_plan", value: 15.3 },
    manual_face_crosses: { kind: "manual_face_crosses", value: 0, face: 1 },
    manual_faces_overlap: { kind: "manual_faces_overlap", value: 36, face: 0, other_face: 2 },
    manual_face_over_roof: { kind: "manual_face_over_roof", value: 8.25, face: 1 },
    tower_base_below_roof: { kind: "tower_base_below_roof", value: 1.2, towers: [0] },
    tower_eave_below_roof: { kind: "tower_eave_below_roof", value: 1.2, towers: [0] },
    line_length_negative: { kind: "line_length_negative", value: -0.006, code: "F" },
    retries_skipped: { kind: "retries_skipped", value: 0 },
    break_on_gable: { kind: "break_on_gable", value: 0, edges: [1, 3] },
    no_eave_wall: { kind: "no_eave_wall", value: 0 },
    manual_face_too_few_corners: { kind: "manual_face_too_few_corners", value: 2, face: 1 },
    break_below_half_hip: { kind: "break_below_half_hip", value: 0, edges: [1, 3] },
    gable_in_line: { kind: "gable_in_line", value: 0, edges: [3, 4] },
    overhang_left_out: { kind: "overhang_left_out", value: 0.5, edges: [2, 5] },
    dormer_beside_building: { kind: "dormer_beside_building", value: 0.6, dormer: 1 },
  };
  it("gives a filled-in sentence for all 39 kinds in all four languages (TEST-003)", () => {
    expect(Object.keys(every)).toHaveLength(39);
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      for (const w of Object.values(every)) {
        expect(DICTS[locale][`res.warn.${w.kind}`], `${locale} ${w.kind}`).toBeTruthy();
        const text = warningText(w);
        expect(text, `${locale} ${w.kind}`).not.toContain("{");
        expect(text, `${locale} ${w.kind}`).not.toMatch(/dacad|res\.warn/i);
        expect(text.length, `${locale} ${w.kind}`).toBeGreaterThan(20);
      }
    }
    i18n.locale = "cs";
  });
  it("names the gable walls with a break and the face with too few corners (audit r24)", () => {
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      expect(warningText(every.break_on_gable), locale).toContain("2, 4");
      expect(warningText(every.break_below_half_hip), locale).toContain("2, 4");
      const few = warningText(every.manual_face_too_few_corners);
      expect(few, locale).toContain(" 2 ");
      expect(few, locale).toContain("(2)");
    }
    i18n.locale = "cs";
  });
  it("names one gable wall with a break in the singular (audit r25 UX-2406)", () => {
    const one: RoofWarning = { kind: "break_on_gable", value: 0, edges: [1] };
    const want = { cs: "Štít na stěně 2 ", sk: "Štít na stene 2 ", en: "The gable on wall 2 ", de: "Der Giebel an Wand 2 " };
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      expect(warningText(one), locale).toContain(want[locale]);
      expect(warningText(every.break_on_gable), locale).not.toContain(want[locale].trim());
    }
    i18n.locale = "cs";
  });
  it("names the hand-drawn face whose outline crosses itself by its number (HUNT-1801)", () => {
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      expect(warningText(every.manual_face_crosses), locale).toContain(" 2 ");
    }
    i18n.locale = "cs";
  });
  it("names both hand-drawn faces lying on each other and the shared area (HUNT-2002)", () => {
    for (const locale of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      i18n.locale = locale;
      const both = warningText(every.manual_faces_overlap);
      expect(both, locale).toMatch(/ 1 .* 3 /);
      expect(both, locale).toContain("36");
      const over = warningText(every.manual_face_over_roof);
      expect(over, locale).toContain(" 2 ");
      expect(over, locale).toMatch(/8[,.]25/);
    }
    i18n.locale = "cs";
  });
  it("puts the value into the sentences that report one", () => {
    i18n.locale = "en";
    expect(warningText(every.outside_outline)).toContain("0.31");
    expect(warningText(every.overlapping_faces)).toContain("1.25");
    expect(warningText(every.area_mismatch)).toContain("3.4");
    expect(warningText(every.merged_walls)).toMatch(/2\b[\s\S]*3\b/);
    expect(warningText(every.merged_materials)).toMatch(/1\b[\s\S]*2\b/);
    expect(warningText(every.gable_in_line)).toMatch(/4\b[\s\S]*5\b/);
    i18n.locale = "cs";
  });
});

describe("roofState (ERRU-003)", () => {
  const failing = (name: string) => ({ ...part(name), geometry: { ...part(name).geometry, error: { kind: "open_faces" } } });
  it("is partial when only some buildings have no roof, so the others keep their figures", () => {
    const r = { parts: [part("A"), failing("B")] } as unknown as CalcResult;
    expect(roofState(r)).toBe("partial");
    expect(failedParts(r)).toEqual([1]);
  });
  it("is none when no building has a roof, ok when all have one", () => {
    expect(roofState({ parts: [failing("A")] } as unknown as CalcResult)).toBe("none");
    expect(roofState({ parts: [part("A"), part("B")] } as unknown as CalcResult)).toBe("ok");
    expect(roofState(null)).toBe("ok");
  });
  it("counts a building left out for its input as without roof (ERR-001, UI-004)", () => {
    // A pitch of 1° or a doubled corner: the core leaves the part out, so
    // it has no error, only problems, and its zeros are no figures.
    const left = { parts: [part("A"), part("B")], problems: [{ item: "part", index: 1, edge: 0, code: "pitch_range" }] };
    expect(roofState(left as unknown as CalcResult)).toBe("partial");
    expect(failedParts(left as unknown as CalcResult)).toEqual([1]);
    const alone = { parts: [part("A")], problems: [{ item: "part", index: 0, code: "too_few_edges" }] };
    expect(roofState(alone as unknown as CalcResult)).toBe("none");
    // A refused chimney leaves no building without its roof.
    const chimney = { parts: [part("A")], problems: [{ item: "chimney", index: 0, code: "bad_size" }] };
    expect(roofState(chimney as unknown as CalcResult)).toBe("ok");
  });
});

describe("an empty job shows no zero figures (UX-011)", () => {
  it("is empty with no building and no hand-drawn face", async () => {
    const { emptyRoof } = await import("./results");
    const base = { parts: [], totals: {}, codes: {}, problems: [] } as unknown as CalcResult;
    expect(emptyRoof(null)).toBe(true);
    expect(emptyRoof(base)).toBe(true);
    expect(emptyRoof({ ...base, manual_faces: [{ label: "1", pitch_deg: 30, area: 4 }] })).toBe(false);
    expect(emptyRoof({ ...base, parts: [{}] } as unknown as CalcResult)).toBe(false);
  });
});

describe("no result for a job with buildings is not an empty job (UX-101)", () => {
  it("says the calculation runs or failed, not that there is no building", async () => {
    const { missingResult } = await import("./results");
    const built = { parts: [{}], manual_faces: [] } as never;
    const empty = { parts: [], manual_faces: [] } as never;
    const fail = { code: "too_complex", title: "x", message: "too complex", detail: "" };
    expect(missingResult(built, null, null)).toBe("calculating");
    expect(missingResult(built, null, fail)).toBe("failed");
    expect(missingResult(empty, null, fail)).toBe("empty");
    expect(missingResult(empty, null, null)).toBe("empty");
    const r = { parts: [{}], totals: {}, codes: {}, problems: [] } as unknown as CalcResult;
    expect(missingResult(built, r, null)).toBeNull();
    // Without the job, the result decides as before.
    expect(missingResult(null, null, null)).toBe("empty");
  });
});

describe("a roof of hand-drawn faces only (UX-302)", () => {
  it("is a job with a face and no building", async () => {
    const { isFacesOnly } = await import("./results");
    expect(isFacesOnly({ parts: [], manual_faces: [{ points: [], pitch_deg: 30 }] })).toBe(true);
    expect(isFacesOnly({ parts: [{ name: "A", edges: [] }], manual_faces: [{ points: [], pitch_deg: 30 }] })).toBe(false);
    expect(isFacesOnly({ parts: [] })).toBe(false);
    expect(isFacesOnly(null)).toBe(false);
  });

  it("lists no line rows of zero, and every row for a building", async () => {
    const { lineRowsShown } = await import("./results");
    const rows = [{ code: "T", value: 0 }, { code: "F", value: 0.004 }, { code: "O", value: 6 }];
    expect(lineRowsShown(rows, true).map((r) => r.code)).toEqual(["O"]);
    expect(lineRowsShown(rows, false)).toHaveLength(3);
  });
});

describe("texts fixed in the round-4 wording group (UX-302)", () => {
  const sources = import.meta.glob(["./Results.svelte", "./AiPanel.svelte"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
  it("the calculation steps' intro names the dormers the face rows deduct", () => {
    for (const [lang, word] of [["cs", "vikýře"], ["sk", "vikiere"], ["en", "dormers"], ["de", "Gauben"]] as const) expect(DICTS[lang]["bd.intro"]).toContain(word);
  });
  it("the doubled-lines hint names no cause the job may not have", () => {
    for (const [lang, word] of [["cs", "různou výškou"], ["sk", "rôznou výškou"], ["en", "different eave heights"], ["de", "unterschiedlicher Traufhöhe"]] as const)
      expect(DICTS[lang]["res.warn.doubled_line"]).not.toContain(word);
  });
  it("the AI tab's settings history has one colon, as the card", () => {
    expect(sources["./AiPanel.svelte"]).not.toContain("{rowLabel(r)}:");
  });
  it("the figure of a recalculation on its way is --text-2 on the hero (UI-305)", () => {
    expect(sources["./Results.svelte"]).toMatch(/\.results\.pending \.hero strong \{\s*color: var\(--text-2\);/);
  });
});

describe("an object placed on no roof face (audit 2026-11-23 UX-1401)", () => {
  const warned = (...warnings: RoofWarning[][]) =>
    ({ parts: warnings.map((w, i) => ({ ...part(`P${i}`), geometry: { ...part(`P${i}`).geometry, warnings: w } })) }) as unknown as CalcResult;
  it("finds the core's off-roof warning of the placed item in any building, nothing else", () => {
    const r = warned([{ kind: "chimney_off_roof", value: 0, item: 0 }], [{ kind: "window_off_roof", value: 0, item: 2 }]);
    expect(offRoofWarning(r, "window", 2)?.kind).toBe("window_off_roof");
    expect(offRoofWarning(r, "window", 1)).toBeNull();
    expect(offRoofWarning(r, "chimney", 0)?.kind).toBe("chimney_off_roof");
    expect(offRoofWarning(r, "opening", 0)).toBeNull();
    expect(offRoofWarning(warned([{ kind: "opening_off_roof", value: 0, item: 3 }]), "opening", 3)?.item).toBe(3);
    expect(offRoofWarning(null, "window", 0)).toBeNull();
  });
  it("marks the Results tab for a warning, not for a notice of the core", () => {
    expect(hasRoofWarning(warned([{ kind: "window_off_roof", value: 0, item: 0 }]))).toBe(true);
    expect(hasRoofWarning(warned([], [{ kind: "overlapping_faces", value: 1 }]))).toBe(true);
    for (const kind of ["plane_over_wall", "merged_planes", "wing_joined", "gables_lowered", "far_from_origin", "overhang_left_out"] as const) {
      expect(hasRoofWarning(warned([{ kind, value: 1 }])), kind).toBe(false);
    }
    expect(hasRoofWarning(warned([]))).toBe(false);
    expect(hasRoofWarning(null)).toBe(false);
  });
});

describe("objectCounts (audit 2026-11-23 UX-1503)", () => {
  const win = (x: number) => ({ x, y: 0, width: 0.78, height: 1.18 });
  const sq = { corners: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }], height: 1 };
  const job = { windows: [win(1), win(2)], chimneys: [sq, sq], roof_openings: [sq], dormers: [] } as unknown as Project;
  const result = (warnings: RoofWarning[]) =>
    ({ parts: [{ ...part("A"), geometry: { ...part("A").geometry, warnings } }] }) as unknown as CalcResult;
  it("takes what the core reported off the roof out of the counts on the roof", () => {
    const c = objectCounts(job, result([{ kind: "window_off_roof", value: 0, item: 1 }, { kind: "opening_off_roof", value: 0, item: 0 }]));
    expect(c.windows).toEqual([win(1)]);
    expect([c.chimneys, c.holes, c.dormers]).toEqual([2, 0, 0]);
    expect(c.off).toEqual({ windows: 1, chimneys: 0, holes: 1, dormers: 0 });
    i18n.locale = "en";
    expect(DICTS.en["res.obj.windows"].replace("{n}", String(c.windows.length))).toBe("Roof windows: 1");
    expect(DICTS.en["res.offRoof"].replace("{n}", String(c.off.windows))).toBe("off the roof: 1");
    for (const l of ["cs", "sk", "en", "de"] as const) expect(DICTS[l]["res.offRoof"], l).toContain("{n}");
  });
  it("counts everything on the roof without a result, and ignores an index the job does not have", () => {
    expect(objectCounts(job, null).off).toEqual({ windows: 0, chimneys: 0, holes: 0, dormers: 0 });
    expect(objectCounts(job, result([{ kind: "chimney_off_roof", value: 0, item: 7 }])).chimneys).toBe(2);
  });
  it("counts a chimney, an opening and a dormer off the roof apart, each by its own index (TEST-1607)", () => {
    const withDormers = { ...job, dormers: [{}, {}] } as unknown as Project;
    const c = objectCounts(
      withDormers,
      result([
        { kind: "chimney_off_roof", value: 0, item: 1 },
        { kind: "opening_off_roof", value: 0, item: 0 },
        { kind: "dormer_off_roof", value: 0, dormer: 1 },
        // A dormer warning names its dormer, not an item: an `item` alone is no dormer.
        { kind: "dormer_off_roof", value: 0, item: 0 },
      ]),
    );
    expect([c.chimneys, c.holes, c.dormers]).toEqual([1, 0, 1]);
    expect(c.off).toEqual({ windows: 0, chimneys: 1, holes: 1, dormers: 1 });
    expect(c.windows).toEqual([win(1), win(2)]);
  });

  it("counts a dormer the calculation left out apart from one off the roof (audit r25 UX-2405)", () => {
    const withDormers = { ...job, dormers: [{}, {}, {}] } as unknown as Project;
    const c = objectCounts(
      withDormers,
      result([
        { kind: "dormer_not_calculated", value: 0, dormer: 0 },
        { kind: "dormer_off_roof", value: 0, dormer: 2 },
      ]),
    );
    expect(c.dormers).toBe(1);
    expect(c.off.dormers).toBe(1);
    expect(c.uncalculated).toBe(1);
  });
});

describe("a job of hand-drawn faces only (audit 2026-11-24 UX-1904, ERR-1901)", () => {
  const facesOnly = {
    parts: [],
    manual_faces: [{ label: "", pitch_deg: 30, area: 27.71 }],
    totals: { roof_area: 27.71 },
    codes: {},
    warnings: [{ kind: "manual_face_crosses", value: 0, face: 0 }],
  } as unknown as CalcResult;

  it("lists its one face under the areas, and a building's single row stays unlisted", () => {
    i18n.locale = "en";
    expect(areaListShown(areaRows(facesOnly), true)).toBe(true);
    const one = { parts: [{ ...part("A"), quantities: { roof_area: 10 } }], manual_faces: [] } as unknown as CalcResult;
    expect(areaListShown(areaRows(one), false)).toBe(false);
    expect(areaListShown([], true)).toBe(false);
  });

  it("shows the warnings that belong to no building, with no building name", () => {
    i18n.locale = "en";
    const w = resultWarnings(facesOnly);
    expect(w).toHaveLength(1);
    expect(w[0].part).toBeNull();
    expect(w[0].text).toContain(" 1 ");
    expect(resultWarnings(null)).toEqual([]);
  });

  it("marks the Results tab for a warning that belongs to no building, not for a notice (UI-2002)", () => {
    expect(hasRoofWarning(facesOnly)).toBe(true);
    const overlap = { ...facesOnly, warnings: [{ kind: "manual_faces_overlap", value: 36, face: 0, other_face: 1 }] } as unknown as CalcResult;
    expect(hasRoofWarning(overlap)).toBe(true);
    const notice = { ...facesOnly, warnings: [{ kind: "far_from_origin", value: 3000 }] } as unknown as CalcResult;
    expect(hasRoofWarning(notice)).toBe(false);
    expect(hasRoofWarning({ ...facesOnly, warnings: undefined } as unknown as CalcResult)).toBe(false);
  });
});

describe("line_length_negative (r22 MATH-2104)", () => {
  it("names the line code with its name and the negative total", () => {
    i18n.locale = "cs";
    const text = warningText({ kind: "line_length_negative", value: -0.006, code: "F" });
    expect(text).toContain("F Hřebeny");
    expect(text).toContain(num(-0.006));
    i18n.locale = "en";
    expect(warningText({ kind: "line_length_negative", value: -0.006, code: "G" })).toContain("G ");
    i18n.locale = "cs";
  });
});
