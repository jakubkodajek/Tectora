// The roof check in the Results tab (plan target/work/roof-check/plan.md,
// "App", AC 11): rows from the core's `roof_check` answer, grouped (calc,
// drawing, evidence, job), warnings first, `ok` rows folded, numbers in the
// UI's formats, texts from the translations, and the "design changed since
// the check" flag. No check logic here: the statuses come from the core.
//
// The helper module `roofcheck.ts` is expected to export:
//   checkGroups(check) -> { group, shown: CheckItem[], ok: CheckItem[] }[]
//     groups in the order calc, drawing, evidence, process (empty ones left
//     out); `shown` holds warnings, then cannot_check items, each in the
//     answer's order; `ok` the folded ok items.
//   countLine(check) -> the `chk.counts` line.
//   itemText(item) -> the row's sentence.
//   isStale(ranWith, now) -> whether the project changed since the run.
import { beforeEach, describe, expect, it } from "vitest";
import { attachedSheets, checkGroups, countLine, isStale, itemText } from "./roofcheck";
import { DICTS, i18n, t } from "./i18n.svelte";
import type { Project, RoofWarning } from "./types";
import { emptyProject } from "./types";
import { warningText } from "./results";
import { lineName } from "./linecodes";

type Item = Record<string, any>;

const item = (code: string, group: string, status: string, rest: Item = {}): Item => ({ code, group, status, ...rest });

/** An answer as `check_roof` / the app command gives it. */
function answer(items: Item[]): any {
  const n = (s: string) => items.filter((i) => i.status === s).length;
  return {
    id: "job",
    status: n("warning") ? "warning" : n("cannot_check") ? "cannot_check" : "ok",
    counts: { ok: n("ok"), warning: n("warning"), cannot_check: n("cannot_check"), unsure: items.filter((i) => i.unsure).length },
    checked: { calculation: true, evidence: true, sheets: [] },
    design_digest: "0123456789abcdef",
    items,
    truncated: false,
  };
}

const reading = (status: string, rest: Item = {}) =>
  item("evidence_reading", "evidence", status, {
    detail: "eave_height",
    target: { reading: 7, part: 0, wall: 2, sheet: 1 },
    expected: 5.81,
    actual: 5.6,
    difference: -0.21,
    tolerance: 0.02,
    unit: "m",
    unsure: false,
    ...rest,
  });

beforeEach(() => {
  i18n.locale = "en";
});

describe("grouping and order", () => {
  const items = [
    reading("ok", { target: { reading: 1 } }),
    item("evidence_missing", "evidence", "cannot_check", { reason: "no_evidence" }),
    item("calc_notice", "calc", "ok", { detail: "half_hip_above_ridge" }),
    item("outline_on_drawing", "drawing", "cannot_check", { reason: "drawing_not_read_here" }),
    reading("warning", { target: { reading: 2 } }),
    item("calc_warning", "calc", "warning", { detail: "merged_walls", target: { part: 0, walls: [3, 4] }, actual: 0 }),
    item("notes_empty", "process", "warning"),
    reading("warning", { target: { reading: 3 } }),
  ];

  it("lists the groups in a fixed order: calculation, drawing, evidence, job", () => {
    expect(checkGroups(answer(items)).map((g: any) => g.group)).toEqual(["calc", "drawing", "evidence", "process"]);
  });

  it("leaves out a group with no items", () => {
    const only = [item("calc_warning", "calc", "warning", { detail: "merged_walls", target: { part: 0, walls: [0, 1] } })];
    expect(checkGroups(answer(only)).map((g: any) => g.group)).toEqual(["calc"]);
  });

  it("shows warnings first, then what cannot be checked, each in the answer's order", () => {
    const ev = checkGroups(answer(items)).find((g: any) => g.group === "evidence");
    expect(ev.shown.map((i: Item) => [i.status, i.target?.reading ?? null])).toEqual([
      ["warning", 2],
      ["warning", 3],
      ["cannot_check", null],
    ]);
  });

  it("folds the ok items behind a count", () => {
    const groups = checkGroups(answer(items));
    const calc = groups.find((g: any) => g.group === "calc");
    expect(calc.shown.map((i: Item) => i.code)).toEqual(["calc_warning"]);
    expect(calc.ok.map((i: Item) => i.code)).toEqual(["calc_notice"]);
    const ev = groups.find((g: any) => g.group === "evidence");
    expect(ev.ok).toHaveLength(1);
    for (const g of groups) for (const i of g.shown) expect(i.status).not.toBe("ok");
  });

  it("keeps every item: shown and folded add up to the answer", () => {
    const groups = checkGroups(answer(items));
    expect(groups.reduce((n: number, g: any) => n + g.shown.length + g.ok.length, 0)).toBe(items.length);
  });
});

describe("texts and numbers", () => {
  it("says the counts in one line", () => {
    const a = answer([reading("ok"), reading("ok"), reading("warning"), item("evidence_missing", "evidence", "cannot_check", { reason: "no_evidence" })]);
    expect(countLine(a)).toBe(t("chk.counts", { ok: 2, w: 1, c: 1 }));
    expect(countLine(a)).toBe("2 ok · 1 to look at · 1 cannot be checked");
  });

  it("names a reading, the drawing's and the calculation's value and the difference in metres", () => {
    const s = itemText(reading("warning"));
    expect(s.startsWith(`${t("chk.what.eave_height")}:`)).toBe(true);
    expect(s).toContain("5.81\u00a0m"); // UI-003: no-break space
    expect(s).toContain("5.60\u00a0m"); // UI-003: no-break space
    expect(s).toContain("0.21\u00a0m"); // UI-003: no-break space
  });

  it("writes numbers the Czech way in Czech", () => {
    i18n.locale = "cs";
    const s = itemText(reading("warning"));
    expect(s).toContain("5,81\u00a0m"); // UI-003: no-break space
    expect(s).toContain("5,60\u00a0m"); // UI-003: no-break space
    expect(s).toContain("0,21\u00a0m"); // UI-003: no-break space
  });

  it("writes areas in m² with two decimals", () => {
    const s = itemText(reading("warning", { detail: "roof_area", target: { reading: 1 }, expected: 184.2, actual: 183.9, difference: -0.3, tolerance: 1.84, unit: "m2" }));
    expect(s.startsWith(`${t("chk.what.roof_area")}:`)).toBe(true);
    expect(s).toContain("184.20\u00a0m²"); // UI-003: no-break space
    expect(s).toContain("183.90\u00a0m²"); // UI-003: no-break space
  });

  it("numbers walls from 1 in a reading's name", () => {
    const s = itemText(reading("warning", { detail: "pitch", target: { reading: 2, part: 0, wall: 0 }, expected: 40, actual: 35, difference: -5, tolerance: 0.1, unit: "deg" }));
    expect(s.startsWith(`${t("chk.what.pitch", { n: 1 })}:`)).toBe(true);
  });

  it("gives a wall's share on the drawing in whole percent", () => {
    const s = itemText(item("outline_on_drawing", "drawing", "ok", { target: { part: 0, wall: 2, sheet: 0 }, actual: 0.97, threshold: 0.5, on: "eave", unit: "share" }));
    expect(s).toBe(t("chk.item.outline_on_drawing", { n: 3, v: 97 }));
    expect(s).toBe("Wall 3: 97\u00a0% of its length lies on a drawn line."); // UI-003: no-break space
  });

  it("reuses the Results tab's warning text for a calculation warning", () => {
    const s = itemText(item("calc_warning", "calc", "warning", { detail: "merged_walls", target: { part: 0, walls: [3, 4] }, actual: 0 }));
    expect(s).toBe(t("res.warn.merged_walls", { a: 4, b: 5 }));
  });

  it("says why an item cannot be checked", () => {
    expect(itemText(item("outline_on_drawing", "drawing", "cannot_check", { reason: "drawing_not_read_here" }))).toContain(t("chk.reason.drawing_not_read_here"));
    expect(itemText(item("drawing_not_checked", "drawing", "cannot_check", { reason: "drawing_not_read_here" }))).toContain(t("chk.reason.drawing_not_read_here"));
    expect(itemText(reading("cannot_check", { reason: "target_missing", actual: undefined, difference: undefined }))).toContain(t("chk.reason.target_missing"));
    expect(itemText(item("evidence_missing", "evidence", "cannot_check", { reason: "no_evidence" }))).toBe(t("chk.item.evidence_missing"));
  });

  it("names the job's own items", () => {
    expect(itemText(item("notes_empty", "process", "warning"))).toBe(t("chk.item.notes_empty"));
    expect(itemText(item("job_data_missing", "process", "warning"))).toBe(t("chk.item.job_data_missing"));
    expect(itemText(item("sheet_not_attached", "process", "warning", { target: { sheet: 1 }, file: "rez.pdf" }))).toBe(t("chk.item.sheet_not_attached", { file: "rez.pdf" }));
  });

  it("never shows a raw code or an unfilled placeholder in any language", () => {
    const items = [
      reading("warning"),
      item("outline_on_drawing", "drawing", "warning", { target: { part: 0, wall: 1, sheet: 0 }, actual: 0.12, threshold: 0.5, on: "wall", unit: "share" }),
      item("roof_lines_on_drawing", "drawing", "warning", { detail: "hip", target: { sheet: 0 }, actual: 0.71, threshold: 0.5, lines: 4, below: 1 }),
      item("roof_line_on_drawing", "drawing", "warning", { detail: "hip", target: { part: 0, sheet: 0 }, actual: 0.12, threshold: 0.5, a: [0, 0], b: [4.1, 4.1], length: 5.8 }),
      item("calc_error", "calc", "warning", { detail: "not_closed", target: { part: 0 } }),
      item("sheet_not_attached", "process", "warning", { target: { sheet: 1 }, file: "rez.pdf" }),
    ];
    for (const l of ["cs", "sk", "en", "de"] as const) {
      i18n.locale = l;
      for (const i of items) {
        const s = itemText(i);
        expect(s, `${l} ${i.code}`).not.toMatch(/\{\w+\}/);
        expect(s, `${l} ${i.code}`).not.toContain(i.code);
        expect(s.length, `${l} ${i.code}`).toBeGreaterThan(5);
      }
    }
  });
});

describe("stale check", () => {
  const job = (): Project => ({
    ...emptyProject("x"),
    parts: [
      {
        name: "Dům",
        edges: [
          { start: { x: 0, y: 0 }, pitch_deg: 40, eave_height: 3, overhang: 0.5 },
          { start: { x: 10, y: 0 }, pitch_deg: 40, eave_height: 3, overhang: 0.5 },
          { start: { x: 10, y: 8 }, pitch_deg: 40, eave_height: 3, overhang: 0.5 },
        ],
      } as any,
    ],
  });

  it("is not stale before any run or for the project it ran with", () => {
    expect(isStale(null, job())).toBe(false);
    expect(isStale(job(), job())).toBe(false);
  });

  it("is stale once a wall is edited", () => {
    const now = job();
    now.parts[0].edges[1].pitch_deg = 35;
    expect(isStale(job(), now)).toBe(true);
  });
});

describe("translations of the roof check", () => {
  const keys = [
    "chk.title", "chk.run", "chk.running", "chk.stale", "chk.counts", "chk.unsureCount", "chk.showOk",
    "chk.status.ok", "chk.status.warning", "chk.status.cannot_check",
    "chk.group.calc", "chk.group.drawing", "chk.group.evidence", "chk.group.process",
    "chk.item.calc_error", "chk.item.calc_ok", "chk.item.outline_on_drawing", "chk.item.roof_lines_on_drawing",
    "chk.item.roof_line_on_drawing", "chk.item.evidence_reading", "chk.item.evidence_missing",
    "chk.item.sheet_not_attached", "chk.item.job_data_missing", "chk.item.notes_empty",
    "chk.unsure", "chk.on.wall", "chk.on.eave",
    "chk.what.roof_area", "chk.what.plan_area", "chk.what.area_by_pitch", "chk.what.ridge_height", "chk.what.eave_height",
    "chk.what.pitch", "chk.what.overhang", "chk.what.wall_length", "chk.what.extent_x", "chk.what.extent_y",
    "chk.reason.no_sheet", "chk.reason.drawing_not_read_here", "chk.reason.sheet_unreadable", "chk.reason.no_vector_lines",
    "chk.reason.target_missing", "chk.reason.not_calculated", "chk.reason.no_pitch_group", "chk.reason.roof_off_sheet",
    "chg.evidence", "chg.evidenceOff",
  ];

  it("has every key of the plan in all four languages", () => {
    for (const l of ["cs", "sk", "en", "de"] as const) {
      const missing = keys.filter((k) => !(DICTS[l] as Record<string, string>)[k]);
      expect(missing, l).toEqual([]);
    }
  });
});

// ================================================== fix round 1 (roof-check)
//
// Regression tests of the verified review findings
// (target/work/roof-check/fix-r1.md, contract in fix-r1-tests.md).

describe("stale check follows everything the check reads (ERR-001, TEST-002)", () => {
  // Supersedes decision 5 of target/work/roof-check/decisions.md: the core
  // reads every reading's value and target, the sheets' fit, the notes and
  // the job data, so a change to any of them makes the old answer stale.
  const job = (): Project => {
    const p: any = {
      ...emptyProject("x"),
      parts: [
        {
          name: "Dům",
          edges: [
            { start: { x: 0, y: 0 }, pitch_deg: 40, eave_height: 3, overhang: 0.5 },
            { start: { x: 10, y: 0 }, pitch_deg: 40, eave_height: 3, overhang: 0.5 },
            { start: { x: 10, y: 8 }, pitch_deg: 40, eave_height: 3, overhang: 0.5 },
          ],
        },
      ],
      evidence: {
        sheets: [{ file: "plan.pdf", page: 0, role: "roof_plan", title: "", scale: 100, origin_sheet_mm: [50, 200] }],
        readings: [{ id: 1, kind: "eave_height", value: 3.5, text: "+3,500", part: 0, wall: 0, sheet: 0, unsure: false, note: "" }],
      },
    };
    return p as Project;
  };
  const changed: [string, (p: any) => void][] = [
    ["a reading's value", (p) => (p.evidence.readings[0].value = 3.0)],
    ["a reading marked unsure", (p) => (p.evidence.readings[0].unsure = true)],
    ["a reading's wall", (p) => (p.evidence.readings[0].wall = 1)],
    ["a reading's part", (p) => (p.evidence.readings[0].part = 1)],
    ["a reading's kind", (p) => (p.evidence.readings[0].kind = "ridge_height")],
    ["a sheet's scale", (p) => (p.evidence.sheets[0].scale = 50)],
    ["a sheet's origin", (p) => (p.evidence.sheets[0].origin_sheet_mm = [60, 200])],
    ["a sheet's file", (p) => (p.evidence.sheets[0].file = "other.pdf")],
    ["the notes", (p) => (p.notes = "Checked with the customer.")],
    ["the job number", (p) => (p.job.number = "Z-1")],
    ["the customer", (p) => (p.job.customer = "Novák")],
    ["the address", (p) => (p.job.address = "Brno")],
    ["the evidence removed", (p) => (p.evidence = null)],
  ];
  for (const [what, change] of changed) {
    it(`is stale once ${what} changes`, () => {
      const now: any = job();
      change(now);
      expect(isStale(job(), now)).toBe(true);
    });
  }

  it("is not stale for the job's name or a stored result alone", () => {
    const now: any = job();
    now.name = "Renamed";
    now.result_snapshot = { stored_ms: 1 };
    expect(isStale(job(), now)).toBe(false);
  });
});

describe("a roof that is not calculated says why (ERR-003)", () => {
  for (const code of ["too_complex", "out_of_range", "too_many"]) {
    it(`words ${code} with the error text the app uses for it`, () => {
      for (const l of ["cs", "en"] as const) {
        i18n.locale = l;
        const s = itemText(item("not_calculated", "calc", "cannot_check", { reason: "not_calculated", detail: code }));
        expect(s, l).toContain(t(`err.${code}`));
      }
    });
  }

  it("tells an internal failure from a roof too complex", () => {
    const a = itemText(item("not_calculated", "calc", "cannot_check", { reason: "not_calculated", detail: "too_complex" }));
    const b = itemText(item("not_calculated", "calc", "cannot_check", { reason: "not_calculated", detail: "internal" }));
    expect(a).not.toBe(b);
  });
});

describe("numbers keep their unit on the same line (UI-003)", () => {
  const rows = [
    reading("warning"),
    reading("warning", { detail: "roof_area", target: { reading: 1 }, expected: 184.2, actual: 183.9, difference: -0.3, tolerance: 1.84, unit: "m2" }),
    item("outline_on_drawing", "drawing", "ok", { target: { part: 0, wall: 2, sheet: 0 }, actual: 0.97, threshold: 0.5, on: "eave", unit: "share" }),
    item("roof_lines_on_drawing", "drawing", "warning", { detail: "hip", target: { sheet: 0 }, actual: 0.71, threshold: 0.5, lines: 4, below: 1 }),
    item("roof_line_on_drawing", "drawing", "warning", { detail: "hip", target: { part: 0, sheet: 0 }, actual: 0.12, threshold: 0.5, a: [0, 0], b: [4.1, 4.1], length: 5.8 }),
  ];
  for (const l of ["cs", "sk", "en", "de"] as const) {
    it(`joins a number and its unit with a no-break space in ${l}`, () => {
      i18n.locale = l;
      for (const r of rows) {
        const s = itemText(r);
        expect(s, `${l} ${r.code}: ${s}`).not.toMatch(/\d[ \t]+(m²|m\b|%)/);
      }
    });
  }
});

// ======================================== release-0.13.0 review, round 3
//
// ERR-002: a calculation warning's row says what the Results tab says, for
// every warning kind (the core embeds the warning in the item as `calc`
// gives it). TEST-002: whole sentences of the rows.

const LOCALES = ["cs", "sk", "en", "de"] as const;
const NBSP = "\u00a0";

describe("a calculation warning's row says what the Results tab says (ERR-002)", () => {
  // A Record over the union: `npm run check` fails when a kind is missing.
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
    dormer_off_roof: { kind: "dormer_off_roof", value: 0, dormer: 2 },
    window_off_roof: { kind: "window_off_roof", value: 0, item: 1 },
    chimney_off_roof: { kind: "chimney_off_roof", value: 0, item: 3 },
    opening_off_roof: { kind: "opening_off_roof", value: 0, item: 0 },
    chimney_too_small: { kind: "chimney_too_small", value: 0, item: 1 },
    opening_too_small: { kind: "opening_too_small", value: 0, item: 0 },
    not_calculated_by_core: { kind: "not_calculated_by_core", value: 0 },
    doubled_line: { kind: "doubled_line", value: 0.82 },
    far_from_origin: { kind: "far_from_origin", value: 30010 },
    no_roof_area: { kind: "no_roof_area", value: 0, towers: [0, 2] },
    objects_overlap: { kind: "objects_overlap", value: 2 },
    dormer_above_roof: { kind: "dormer_above_roof", value: 9.65 },
    inside_another: { kind: "inside_another", value: 0 },
    merged_materials: { kind: "merged_materials", value: 0, edges: [0, 1] },
    hidden_under_neighbour: { kind: "hidden_under_neighbour", value: 2.4 },
    uncovered_plan: { kind: "uncovered_plan", value: 15.3 },
    manual_face_crosses: { kind: "manual_face_crosses", value: 0, face: 1 },
    manual_faces_overlap: { kind: "manual_faces_overlap", value: 8, face: 1, other_face: 2 },
    manual_face_over_roof: { kind: "manual_face_over_roof", value: 8.25, face: 1 },
    tower_base_below_roof: { kind: "tower_base_below_roof", value: 1.2, towers: [0, 2] },
    tower_eave_below_roof: { kind: "tower_eave_below_roof", value: 1.2, towers: [1] },
    line_length_negative: { kind: "line_length_negative", value: -0.006, code: "F" },
    retries_skipped: { kind: "retries_skipped", value: 0 },
    break_on_gable: { kind: "break_on_gable", value: 0, edges: [1, 3] },
    no_eave_wall: { kind: "no_eave_wall", value: 0 },
    manual_face_too_few_corners: { kind: "manual_face_too_few_corners", value: 2, face: 1 },
    break_below_half_hip: { kind: "break_below_half_hip", value: 0, edges: [1, 3] },
    gable_in_line: { kind: "gable_in_line", value: 0, edges: [3, 4] },
    join_corrected: { kind: "join_corrected", value: 2.47, code: "OL, OR" },
    roof_open_top: { kind: "roof_open_top", value: 70.3 },
    stacked_at_eave: { kind: "stacked_at_eave", value: 0, edges: [1, 3] },
  };
  const notices = new Set(["join_corrected", "plane_over_wall", "merged_planes", "wing_joined", "gables_lowered", "far_from_origin", "manual_face_over_roof"]);
  /** The item the core makes of `w` (`roofcheck/calc.rs` `warning_item`). */
  const asItem = (w: RoofWarning): Item => {
    const object =
      w.dormer !== undefined
        ? { kind: "dormer", index: w.dormer }
        : w.item !== undefined
          ? { kind: w.kind.split("_")[0], index: w.item }
          : w.face !== undefined
            ? { kind: "manual_face", index: w.face }
            : w.towers?.length
              ? { kind: "tower", index: w.towers[0] }
              : undefined;
    const notice = notices.has(w.kind);
    return item(notice ? "calc_notice" : "calc_warning", "calc", notice ? "ok" : "warning", {
      detail: w.kind,
      actual: w.value,
      target: { part: 0, ...(w.edges?.length ? { walls: w.edges } : {}), ...(object ? { object } : {}) },
      warning: w,
    });
  };
  for (const l of LOCALES) {
    it(`gives the Results sentence for every kind in ${l}`, () => {
      i18n.locale = l;
      for (const w of Object.values(every)) {
        expect(itemText(asItem(w)), `${l} ${w.kind}`).toBe(warningText(w));
      }
    });
  }

  it("names both overlapping faces, the line code and every tower", () => {
    expect(itemText(asItem(every.manual_faces_overlap))).toContain("2 and 3");
    expect(itemText(asItem(every.line_length_negative))).toContain(`F ${lineName("F")}`);
    expect(itemText(asItem(every.tower_base_below_roof))).toContain(`${t("tower.n", { n: 1 })}, ${t("tower.n", { n: 3 })}`);
  });

  // The input notices, as the Results tab words them (`plausible.ts`
  // `inputWarnings`); the building height has its own sentence.
  const inputs: [Item, string, Record<string, string | number>][] = [
    [{ detail: "unusual_overhang", target: { part: 0, wall: 1 }, actual: 12.5 }, "res.warn.unusual_overhang", { n: 2, v: "12.50" }],
    [{ detail: "unusual_height", target: { part: 0, wall: 0 }, actual: 300 }, "res.warn.unusual_height", { n: 1, v: "300.00" }],
    [{ detail: "unusual_length", target: { part: 0, wall: 3 }, actual: 450 }, "res.warn.unusual_length", { n: 4, v: "450.00" }],
    [{ detail: "half_hip_above_ridge", target: { part: 0, wall: 1 }, actual: 6.36 }, "res.warn.half_hip_above_ridge", { n: 2, v: "6.36" }],
    [{ detail: "break_above_ridge", target: { part: 0, wall: 0 }, actual: 5.92, break: 1 }, "res.warn.break_above_ridge", { n: 1, k: 2, v: "5.92" }],
    [{ detail: "unusual_building_height", target: { part: 0 }, actual: 300 }, "res.warn.unusual_building_height", { v: "300.00" }],
    // A hand-drawn line: its number comes from the object, not a wall (toolbar check U9).
    [{ detail: "unusual_line_length", target: { object: { kind: "manual_line", index: 2 } }, actual: 450 }, "res.warn.unusual_line_length", { n: 3, v: "450.00" }],
  ];
  for (const [rest, key, args] of inputs) {
    it(`words the input notice ${rest.detail} as the Results tab`, () => {
      for (const l of LOCALES) {
        i18n.locale = l;
        expect(DICTS[l][key as keyof (typeof DICTS)[typeof l]], `${l} ${key}`).toBeTruthy();
        const want = t(key, { ...args, v: l === "en" ? args.v : String(args.v).replace(".", ",") });
        expect(itemText(item("input_notice", "calc", "ok", rest)), l).toBe(want);
      }
    });
  }
});

describe("whole sentences of the rows (TEST-002)", () => {
  it("says a reading's difference with its sign", () => {
    expect(itemText(reading("warning"))).toBe(
      t("chk.item.evidence_reading", { what: t("chk.what.eave_height", { n: 3 }), e: `5.81${NBSP}m`, a: `5.60${NBSP}m`, d: `−0.21${NBSP}m` }),
    );
    expect(itemText(reading("warning", { expected: 5.6, actual: 5.81, difference: 0.21 }))).toBe(
      t("chk.item.evidence_reading", { what: t("chk.what.eave_height", { n: 3 }), e: `5.60${NBSP}m`, a: `5.81${NBSP}m`, d: `+0.21${NBSP}m` }),
    );
  });

  it("gives a pitch in degrees", () => {
    const s = itemText(reading("warning", { detail: "pitch", target: { reading: 2, part: 0, wall: 0 }, expected: 40, actual: 35, difference: -5, tolerance: 0.1, unit: "deg" }));
    expect(s).toBe(t("chk.item.evidence_reading", { what: t("chk.what.pitch", { n: 1 }), e: "40.00°", a: "35.00°", d: "−5.00°" }));
  });

  it("names the line kind and the counts of a roof-lines row", () => {
    for (const [detail, code] of [["ridge", "F"], ["hip", "G"], ["valley", "K"]]) {
      const s = itemText(item("roof_lines_on_drawing", "drawing", "warning", { detail, target: { sheet: 0 }, actual: 0.71, threshold: 0.5, lines: 4, below: 1 }));
      expect(s, detail).toBe(t("chk.item.roof_lines_on_drawing", { kind: lineName(code), v: 71, below: 1, lines: 4 }));
    }
  });

  it("names the dormer and the towers of a warning, and the building of an error", () => {
    const dormer = item("calc_warning", "calc", "warning", { detail: "dormer_off_roof", target: { part: 0, object: { kind: "dormer", index: 1 } }, actual: 0 });
    expect(itemText(dormer)).toBe(t("res.warn.dormer_off_roof", { n: 2 }));
    const tower = item("calc_warning", "calc", "warning", { detail: "tower_eave_below_roof", target: { part: 0, object: { kind: "tower", index: 2 } }, actual: 1.2 });
    expect(itemText(tower)).toBe(t("res.warn.tower_eave_below_roof", { name: t("tower.n", { n: 3 }), v: "1.20" }));
    expect(itemText(item("calc_error", "calc", "warning", { detail: "unclosed", target: { part: 1 } }))).toBe(t("chk.item.calc_error", { name: "2" }));
  });

  it("says why the job's files or an evidence over its limits were not read", () => {
    for (const l of LOCALES) {
      i18n.locale = l;
      expect(itemText(item("files_not_listed", "process", "cannot_check", { reason: "files_unreadable" })), l).toBe(t("chk.reason.files_unreadable"));
      expect(itemText(item("evidence_over_limit", "evidence", "cannot_check", { reason: "evidence_over_limit" })), l).toBe(t("chk.reason.evidence_over_limit"));
      expect(itemText(item("drawing_not_checked", "drawing", "cannot_check", { reason: "files_unreadable" })), l).toBe(t("chk.reason.files_unreadable"));
      expect(t("chk.reason.files_unreadable"), l).not.toContain("chk.");
      expect(t("chk.reason.evidence_over_limit"), l).not.toContain("chk.");
    }
  });
});

describe("stale check follows the attached drawings the check read (ERR-001)", () => {
  const job = (): any => ({
    ...emptyProject("x"),
    evidence: {
      sheets: [{ file: "plan.pdf", page: 0, role: "roof_plan", title: "", scale: 100, origin_sheet_mm: [50, 200] }],
      readings: [],
    },
  });
  const file = (name: string) => ({ name, size: 1000, modified_ms: 1 });

  it("is stale once a drawing of the evidence is removed or attached", () => {
    const p = job();
    const with_ = attachedSheets(p, [file("plan.pdf")]);
    const without = attachedSheets(p, []);
    expect(isStale(p, p, with_, without)).toBe(true);
    expect(isStale(p, p, without, with_)).toBe(true);
  });

  it("is not stale for a file the evidence does not name, or a listing that failed", () => {
    const p = job();
    const before = attachedSheets(p, [file("plan.pdf")]);
    expect(isStale(p, p, before, attachedSheets(p, [file("plan.pdf"), file("photo.jpg")]))).toBe(false);
    expect(isStale(p, p, before, null)).toBe(false);
    expect(isStale(p, p, null, attachedSheets(p, []))).toBe(false);
  });

  it("matches a decomposed file name as the core does (NFC)", () => {
    const p = job();
    p.evidence.sheets[0].file = "p\u016fdorys.pdf";
    expect(attachedSheets(p, [file("pu\u030adorys.pdf")])).toBe(attachedSheets(p, [file("p\u016fdorys.pdf")]));
  });
});
