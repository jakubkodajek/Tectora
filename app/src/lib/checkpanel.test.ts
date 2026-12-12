// The findings panel of the AI tab and its plan marks (plan
// target/work/check-session/plan.md, design 7 and 8, AC 16; decisions
// "PR B"). No check logic here: states, target states, marks and counts come
// from the core (`get_check` / the app's `check_status`, the same struct).
//
// The helper module `checkpanel.ts` is expected to export (assumed API):
//   panelState(status: CheckStatus | null, error?: unknown) -> {
//     hidden: boolean;            // nothing to show (no check, no unsure value)
//     kind: "none" | "open" | "fix" | "handed_over" | "passed" | "incomplete" | "failed";
//     lines: string[];            // the header's sentences, in order
//     round: string | null;       // `ck.round` while findings are to fix
//     canEnd: boolean;            // End check (open check)
//     canAllow: boolean;          // Allow another fix round (handed over)
//     code: string | null;        // the core's code when the read failed
//   }
//   findingRows(status, project?) -> FindingRow[] (archived findings left out), each {
//     id, key, severity (label), text, target, drawing, values, state, recheck,
//     decision: "confirmed" | "dismissed" | null, decisionText, notes: string[],
//     open, select: { part, wall } | { object } | null }
//   unsureRows(status) -> { reading, key, label, value, note, confirmed }[]
//   checkMarks(status) -> { key, at: [x, y], label, kind: "finding" | "unsure", gone, finding?, reading? }[]
//   historyRows(activity, events) -> ({ kind: "entry", item, index } | { kind: "event", event, key })[]
//   eventText(event, status) -> string
// and reviewbanner.ts:
//   findingsLine(status) -> string | null (the banner's "Findings of the check: n")
import { beforeEach, describe, expect, it } from "vitest";
import { checkItemRef, checkMarks, spreadMarks, eventText, findingRows, historyRows, panelState, unsureRows } from "./checkpanel";
import { findingsLine } from "./reviewbanner";
import { DICTS, i18n, t } from "./i18n.svelte";
import { num } from "./format";

// Loose on purpose: fixtures in the shape of `get_check`, typed by the module under test.
type Any = any;

/** A finding as `get_check` gives it (flattened `Finding` + `target_state`, `open`, `mark`). */
const finding = (over: Any = {}): Any => ({
  id: 4,
  check: 1,
  ts_ms: 1_000,
  actor: "Claude (check)",
  source: "checker",
  checklist: "overhang",
  about: null,
  severity: "error",
  summary: "Přesah stěny 3 je na výkresu 0,80 m, v návrhu 0,50 m.",
  detail: "",
  target: { part: 0, wall: 2, was: { wall: [[10, 0], [10, 8]] } },
  drawing: { file: "roofplan.pdf", page: 0, at_sheet_mm: [100.4, 205.2] },
  expected: 0.8,
  actual: 0.5,
  unit: "m",
  decision: null,
  recheck: null,
  archived: false,
  unfinished_check: false,
  target_state: "same",
  open: true,
  mark: { part: 0, wall: 2, at: [10, 4] },
  ...over,
});

const unsure = (over: Any = {}): Any => ({
  reading: 9,
  kind: "overhang",
  value: 0.5,
  text: "0,50",
  note: "behind the gutter",
  part: 0,
  wall: 1,
  confirmed: false,
  mark: { part: 0, wall: 1, at: [5, 0] },
  ...over,
});

const cycle = (over: Any = {}): Any => ({ checks: 0, fix_rounds: 2, fix_rounds_used: 0, fix_rounds_left: 2, handed_over: false, ...over });

/** A `CheckStatus` (`get_check`) of a job never checked; `over` sets fields. */
const status = (over: Any = {}): any => ({
  id: "job",
  state: "none",
  open: null,
  design_changed: false,
  cycle: cycle(),
  next: "none",
  findings_open: 0,
  findings: [],
  unsure: [],
  last_check: null,
  events: [],
  file: "ok",
  notice: null,
  ...over,
});

const lastCheck = (end: string): Any => ({ seq: 1, actor: "Claude (check)", end, ended_ms: 5_000, summary: "", design_changed: false });

const has = (key: string) => Object.hasOwn(DICTS.cs, key);
/** The text of `key` before its first placeholder. */
const lead = (key: string) => t(key, { who: "\u0000", time: "\u0000", n: "\u0000" }).split("\u0000")[0];

beforeEach(() => {
  i18n.locale = "cs";
});

describe("the panel's state from the core's status", () => {
  it("is hidden with no status, and for a job never checked without unsure values", () => {
    expect(panelState(null).hidden).toBe(true);
    expect(panelState(status()).hidden).toBe(true);
  });

  it("shows for unsure values alone (they come from the evidence, no check needed)", () => {
    const p = panelState(status({ unsure: [unsure()] }));
    expect(p.hidden).toBe(false);
    expect(p.kind).toBe("none");
    expect(p.canEnd).toBe(false);
    expect(p.canAllow).toBe(false);
  });

  it("says a check is running, by whom in the role's words, and offers End check", () => {
    expect(has("ck.open")).toBe(true);
    const p = panelState(
      status({
        state: "open",
        next: "wait",
        open: { seq: 1, round: 1, actor: "Claude (check)", summary: "", started_ms: 1_000, last_call_ms: 2_000, idle_ms: 0, expires_ms: 9_000 },
      }),
    );
    expect(p.hidden).toBe(false);
    expect(p.kind).toBe("open");
    expect(p.canEnd).toBe(true);
    expect(p.canAllow).toBe(false);
    expect(p.lines[0].startsWith(lead("ck.open")), p.lines[0]).toBe(true);
    expect(p.lines[0]).toContain(t("ai.role.check", { who: "Claude" }));
    expect(p.lines.join(" ")).not.toContain("(check)");
  });

  it("names the round of a cycle with findings to fix: check n, fix rounds used of max", () => {
    expect(has("ck.round")).toBe(true);
    const p = panelState(
      status({ state: "fix", next: "fix_and_recheck", findings_open: 1, findings: [finding()], cycle: cycle({ checks: 1, fix_rounds_used: 1, fix_rounds_left: 1 }) }),
    );
    expect(p.kind).toBe("fix");
    expect(p.round).toBe(t("ck.round", { n: 1, used: 1, max: 2 }));
    expect(p.canEnd).toBe(false);
    expect(p.canAllow).toBe(false);
  });

  it("hands over with its line and Allow another round", () => {
    expect(has("ck.handedOver")).toBe(true);
    const p = panelState(
      status({ state: "handed_over", next: "hand_to_user", findings_open: 1, findings: [finding()], cycle: cycle({ checks: 3, fix_rounds_used: 2, fix_rounds_left: 0, handed_over: true }) }),
    );
    expect(p.kind).toBe("handed_over");
    expect(p.lines).toContain(t("ck.handedOver"));
    expect(p.canAllow).toBe(true);
    expect(p.canEnd).toBe(false);
  });

  it("says a passed check found nothing", () => {
    expect(has("ck.passed")).toBe(true);
    const p = panelState(status({ state: "passed", last_check: { ...lastCheck("finished"), result: { passed: true } } }));
    expect(p.hidden).toBe(false);
    expect(p.kind).toBe("passed");
    expect(p.lines).toContain(t("ck.passed"));
  });

  it("says the job changed since a check that found nothing, and does not call it passed (fix-m1 BUG-2)", () => {
    expect(has("ck.changedSincePass")).toBe(true);
    const p = panelState(status({ state: "none", next: "check_again", design_changed: true, last_check: { ...lastCheck("finished"), result: { passed: true } } }));
    expect(p.hidden).toBe(false);
    expect(p.kind).toBe("none");
    expect(p.lines).toContain(t("ck.changedSincePass"));
    expect(p.lines).not.toContain(t("ck.passed"));
  });

  it("asks for a new check when no pass stands although the job did not change (fix-m2)", () => {
    // A later cancelled or expired check doubted the pass, or an Undo of Revert all
    // brought a roof back without its findings: the core answers `next: check_again`.
    expect(has("ck.checkAgain")).toBe(true);
    const p = panelState(status({ state: "none", next: "check_again", design_changed: false, last_check: { ...lastCheck("finished"), result: { passed: true } } }));
    expect(p.hidden).toBe(false);
    expect(p.kind).toBe("none");
    expect(p.lines).toEqual([t("ck.checkAgain")]);
    // Not said twice with the changed-job line, and not without the core's answer.
    const changed = panelState(status({ state: "none", next: "check_again", design_changed: true, last_check: { ...lastCheck("finished"), result: { passed: true } } }));
    expect(changed.lines).not.toContain(t("ck.checkAgain"));
    expect(panelState(status({ state: "none", next: "none" })).hidden).toBe(true);
  });

  it("says why a check could not pass when the job has no roof plan or no readings (fix-m1 BUG-4)", () => {
    expect(has("ck.missing.roof_plan")).toBe(true);
    expect(has("ck.missing.readings")).toBe(true);
    const p = panelState(
      status({ state: "incomplete", next: "check_again", last_check: { ...lastCheck("finished"), result: { passed: false, incomplete: true, missing_evidence: ["roof_plan", "readings"] } } }),
    );
    expect(p.lines).toEqual(expect.arrayContaining([t("ck.incomplete"), t("ck.missing.roof_plan"), t("ck.missing.readings")]));
  });

  it("says an incomplete check did not pass (its own key, fix-r1 F4)", () => {
    expect(has("ck.incomplete")).toBe(true);
    const p = panelState(status({ state: "incomplete", next: "check_again", last_check: { ...lastCheck("finished"), result: { passed: false, incomplete: true } } }));
    expect(p.kind).toBe("incomplete");
    expect(p.lines).toContain(t("ck.incomplete"));
  });

  it("says the last check was ended before it finished, or not finished", () => {
    for (const [end, key] of [
      ["cancelled", "ck.cancelled"],
      ["expired", "ck.expired"],
    ]) {
      expect(has(key)).toBe(true);
      const p = panelState(status({ last_check: lastCheck(end) }));
      expect(p.hidden, end).toBe(false);
      expect(p.lines, end).toContain(t(key));
    }
    // A finished one does not say so.
    const p = panelState(status({ state: "passed", last_check: lastCheck("finished") }));
    expect(p.lines).not.toContain(t("ck.cancelled"));
    expect(p.lines).not.toContain(t("ck.expired"));
  });

  it("says the job changed since the check started", () => {
    const p = panelState(status({ state: "open", design_changed: true, open: { seq: 1, round: 1, actor: "Claude (check)", summary: "", started_ms: 0, last_call_ms: 0, idle_ms: 0, expires_ms: 1 } }));
    expect(p.lines).toContain(t("ck.changed"));
  });

  it("shows a failed read with the core's code, never hidden", () => {
    expect(has("ck.failed")).toBe(true);
    const p = panelState(null, { code: "io", detail: "permission denied" });
    expect(p.hidden).toBe(false);
    expect(p.kind).toBe("failed");
    expect(p.lines).toEqual([t("ck.failed")]);
    expect(p.code).toBe("io");
  });

  it("keeps the notice of a check state that could not be updated after the user's act (decisions PR B 1)", () => {
    expect(has("ck.notReset")).toBe(true);
    const reverted = panelState(
      status({ state: "open", notice: { act: "reverted", ts_ms: 9_000 }, open: { seq: 1, round: 1, actor: "Claude (check)", summary: "", started_ms: 0, last_call_ms: 0, idle_ms: 0, expires_ms: 1 } }),
    );
    expect(reverted.lines).toContain(t("ck.notReset"));
    // The repair from the panel is End check.
    expect(reverted.canEnd).toBe(true);
    const accepted = panelState(status({ notice: { act: "accepted", ts_ms: 9_000 } }));
    expect(accepted.hidden).toBe(false);
    expect(accepted.lines).toContain(t("ck.notReset"));
  });

  it("offers End check for any lasting notice, also without an open check (fix-b1 K1, TEST-010)", () => {
    for (const act of ["reverted", "accepted", "saved"]) {
      const p = panelState(status({ state: "fix", notice: { act, at_ms: 9_000 } }));
      expect(p.canEnd, act).toBe(true);
      expect(p.lines).toContain(t("ck.notReset"));
    }
    expect(panelState(status({ state: "fix" })).canEnd).toBe(false);
  });
});

describe("finding rows", () => {
  it("show the checker's sentence as is, the severity, the wall, the drawing and both values", () => {
    const [r] = findingRows(status({ state: "fix", findings: [finding()] }));
    expect(r.id).toBe(4);
    expect(r.text).toBe(finding().summary);
    expect(r.severity).toBe(t("ck.sev.error"));
    expect(r.target).toContain(t("def.wall", { n: 3 }));
    // Monospace drawing reference: page from 1, sheet position in whole mm.
    expect(r.drawing).toBe("roofplan.pdf p.1 @100,205");
    expect(r.values).toContain(num(0.8));
    expect(r.values).toContain(num(0.5));
    expect(r.state).toBeNull();
    expect(r.decision).toBeNull();
    expect(r.select).toEqual({ part: 0, wall: 2 });
  });

  it("show the unit of each value: degrees, square metres, a plain count", () => {
    const deg = findingRows(status({ findings: [finding({ expected: 35, actual: 40, unit: "deg" })] }))[0].values;
    expect(deg).toContain("°");
    const m2 = findingRows(status({ findings: [finding({ expected: 120, actual: 118, unit: "m2" })] }))[0].values;
    expect(m2).toContain("m²");
    const count = findingRows(status({ findings: [finding({ expected: 3, actual: 2, unit: "count" })] }))[0].values;
    expect(count).not.toMatch(/\d\s?m\b|m²|°/);
    expect(findingRows(status({ findings: [finding({ expected: null, actual: null, unit: null })] }))[0].values).toBeNull();
  });

  it("show where a target stands now: changed since the finding, no longer in the design", () => {
    const rows = findingRows(
      status({
        findings: [finding({ id: 1, target_state: "changed" }), finding({ id: 2, target_state: "gone" }), finding({ id: 3, target_state: "none", target: { was: {} }, mark: null })],
      }),
    );
    expect(rows.map((r: Any) => r.state)).toEqual([t("ck.state.changed"), t("ck.state.gone"), null]);
    expect(rows[2].select).toBeNull();
  });

  it("show the re-check's answer", () => {
    const rows = findingRows(
      status({
        findings: [finding({ id: 1, recheck: { check: 2, resolved: true, note: "" } }), finding({ id: 2, recheck: { check: 2, resolved: false, note: "" } })],
      }),
    );
    expect(rows[0].recheck).toBe(t("ck.resolved", { n: 2 }));
    expect(rows[1].recheck).toBe(t("ck.stillOpen", { n: 2 }));
  });

  it("show the user's decision and its word", () => {
    const rows = findingRows(
      status({
        findings: [finding({ id: 1, decision: { decision: "confirmed", ts_ms: 1 } }), finding({ id: 2, decision: { decision: "dismissed", ts_ms: 1 }, open: false })],
      }),
    );
    expect(rows.map((r: Any) => r.decision)).toEqual(["confirmed", "dismissed"]);
    expect(rows[0].decisionText).toBe(t("ck.confirmed"));
    expect(rows[1].decisionText).toBe(t("ck.dismissed"));
  });

  it("note a finding of an unfinished check and one Tectora found", () => {
    const rows = findingRows(
      status({ findings: [finding({ id: 1, unfinished_check: true }), finding({ id: 2, source: "server", code: "count_mismatch", about: "dormers", unit: "count", expected: 2, actual: 1 })] }),
    );
    expect(rows[0].notes).toContain(t("ck.unfinished"));
    expect(rows[1].notes).toContain(t("ck.fromServer"));
  });

  it("leave out the findings of an ended cycle (archived)", () => {
    const rows = findingRows(status({ findings: [finding({ id: 1, archived: true, open: false }), finding({ id: 2 })] }));
    expect(rows.map((r: Any) => r.id)).toEqual([2]);
  });

  it("select an object's row as that object", () => {
    const [r] = findingRows(status({ findings: [finding({ target: { object: { kind: "chimney", index: 0 }, was: { object_at: [3, 2] } }, mark: { object: { kind: "chimney", index: 0 }, at: [3, 2] } })] }));
    expect(r.select).toEqual({ object: { kind: "chimney", index: 0 } });
    expect(r.target).toContain(t("opening.chimney"));
  });

  it("name a hand-drawn line or face by its kind and select it (review: the long line notice showed a bare number)", () => {
    for (const loc of ["cs", "sk", "en", "de"] as const) {
      i18n.locale = loc;
      const [line, face] = findingRows(
        status({
          findings: [
            finding({ id: 1, target: { object: { kind: "manual_line", index: 1 }, was: {} }, mark: null }),
            finding({ id: 2, target: { object: { kind: "manual_face", index: 0 }, was: {} }, mark: null }),
          ],
        }),
      );
      expect(line.target, loc).toBe(t("ck.obj.manualLine", { n: 2 }));
      expect(face.target, loc).toBe(t("ck.obj.manualFace", { n: 1 }));
      expect(line.target, loc).not.toBe("2");
    }
    expect(checkItemRef({ kind: "manual_line", index: 1 })).toEqual({ kind: "line", index: 1 });
    expect(checkItemRef({ kind: "manual_face", index: 0 })).toEqual({ kind: "face", index: 0 });
    expect(checkItemRef({ kind: "opening", index: 2 })).toEqual({ kind: "hole", index: 2 });
    expect(checkItemRef({ kind: "chimney", index: 0 })).toEqual({ kind: "chimney", index: 0 });
    expect(checkItemRef({ kind: "wall", index: 0 })).toBeNull();
    expect(checkItemRef({ kind: "manual_line", index: -1 })).toBeNull();
  });

  it("keep an AI's text as plain text, markup and all (rendered as text, never as HTML)", () => {
    const summary = '<img src=x onerror="alert(1)"> <b>bold</b>';
    const [r] = findingRows(status({ findings: [finding({ summary })] }));
    expect(r.text).toBe(summary);
  });
});

describe("findings Tectora derived: words from the code and the numbers, never the English summary", () => {
  const reading = finding({
    id: 7,
    source: "server",
    actor: "tectora",
    code: "reading_mismatch",
    checklist: "readings",
    severity: "warning",
    summary: "reading_mismatch: reading 7 (eave_height) is 5.6 in the job, the checker read 5.81 at its sheet position (tolerance 0.02).",
    target: { reading: 7, was: { reading: { kind: "eave_height", value: 5.6, text: "+5,600", part: 0, wall: 0 } } },
    drawing: null,
    expected: 5.81,
    actual: 5.6,
    unit: "m",
    mark: { part: 0, wall: 0, at: [5, 0] },
  });
  const count = finding({
    id: 8,
    source: "server",
    code: "count_mismatch",
    about: "dormers",
    checklist: "counts",
    severity: "warning",
    summary: "count_mismatch: the checker counted 2 dormers on the roof plan, the job has 1.",
    target: { was: {} },
    drawing: null,
    expected: 2,
    actual: 1,
    unit: "count",
    mark: null,
  });
  const scale = finding({
    id: 9,
    source: "server",
    code: "scale_mismatch",
    checklist: "scale",
    severity: "warning",
    summary: "scale_mismatch: the checker measured the roof plan at 1:50.0, 1:50.0, the evidence registers 1:100.",
    target: { sheet: 0, was: { sheet: { file: "roofplan.pdf", page: 0 } } },
    drawing: null,
    expected: 100,
    actual: 50,
    unit: null,
    mark: null,
  });

  it("has a text for each derived code in every language", () => {
    for (const loc of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
      for (const code of ["reading_mismatch", "count_mismatch", "scale_mismatch"]) {
        expect(Object.hasOwn(DICTS[loc], `ck.derived.${code}`), `${loc} ck.derived.${code}`).toBe(true);
      }
    }
  });

  for (const loc of ["cs", "sk", "en", "de"] as const) {
    it(`words a reading mismatch with what was read and both values (${loc})`, () => {
      i18n.locale = loc;
      const [r] = findingRows(status({ findings: [reading] }));
      expect(r.text).not.toBe(reading.summary);
      expect(r.text).not.toContain("reading_mismatch");
      expect(r.text).not.toContain("the checker");
      expect(r.text).toContain(t("chk.what.eave_height"));
      expect(r.text).toContain(num(5.81));
      expect(r.text).toContain(num(5.6));
    });

    it(`words a count mismatch with its numbers (${loc})`, () => {
      i18n.locale = loc;
      const [r] = findingRows(status({ findings: [count] }));
      expect(r.text).not.toBe(count.summary);
      expect(r.text).not.toContain("count_mismatch");
      expect(r.text).not.toContain("dormers on the roof plan");
      expect(r.text).toMatch(/2/);
      expect(r.text).toMatch(/1/);
    });

    it(`words a scale mismatch with both scales (${loc})`, () => {
      i18n.locale = loc;
      const [r] = findingRows(status({ findings: [scale] }));
      expect(r.text).not.toBe(scale.summary);
      expect(r.text).not.toContain("scale_mismatch");
      expect(r.text).toContain("100");
      expect(r.text).toContain("50");
    });
  }

  it("never shows the English summary or the raw code of a derived code it does not know", () => {
    const [r] = findingRows(status({ findings: [finding({ source: "server", code: "future_mismatch", summary: "future_mismatch: something in English." })] }));
    expect(r.text).not.toContain("future_mismatch");
    expect(r.text).not.toContain("something in English");
    expect(r.text.trim()).not.toBe("");
  });
});

describe("unsure values", () => {
  it("show what was read, the value, the note and whether the user confirmed it", () => {
    const rows = unsureRows(status({ unsure: [unsure(), unsure({ reading: 10, kind: "pitch", value: 35, wall: 0, confirmed: true, note: "" })] }));
    expect(rows.map((r: Any) => r.reading)).toEqual([9, 10]);
    expect(rows[0].label).toBe(t("chk.what.overhang", { n: 2 }));
    expect(rows[0].value).toContain(num(0.5));
    expect(rows[0].note).toBe("behind the gutter");
    expect(rows[0].confirmed).toBe(false);
    expect(rows[1].label).toBe(t("chk.what.pitch", { n: 1 }));
    expect(rows[1].value).toContain("°");
    expect(rows[1].confirmed).toBe(true);
    expect(new Set(rows.map((r: Any) => r.key)).size).toBe(2);
  });
});

describe("plan marks", () => {
  const s = status({
    findings: [
      finding({ id: 1, mark: { part: 0, wall: 0, at: [1, 2] } }),
      finding({ id: 2, decision: { decision: "confirmed", ts_ms: 1 }, mark: { part: 0, wall: 1, at: [3, 4] } }),
      finding({ id: 3, decision: { decision: "dismissed", ts_ms: 1 }, open: false, mark: { part: 0, wall: 2, at: [5, 6] } }),
      finding({ id: 4, archived: true, open: false, mark: { part: 0, wall: 3, at: [7, 7] } }),
      finding({ id: 5, target_state: "gone", mark: { part: 0, wall: 9, at: [7, 8] } }),
      finding({ id: 6, target_state: "none", target: { was: {} }, mark: null }),
      finding({ id: 7, mark: { part: 0, wall: 0, at: [Number.NaN, 0] } }),
    ],
    unsure: [unsure({ mark: { part: 0, wall: 1, at: [9, 10] } })],
  });

  it("draws open and confirmed findings with their number, unsure values with ?, and a gone target dashed", () => {
    const marks = checkMarks(s);
    const byKey = (pred: (m: Any) => boolean) => marks.filter(pred);
    expect(byKey((m) => m.kind === "finding").map((m) => m.finding)).toEqual([1, 2, 5]);
    expect(marks.find((m: Any) => m.finding === 1)).toMatchObject({ at: [1, 2], label: "1", gone: false });
    expect(marks.find((m: Any) => m.finding === 2)).toMatchObject({ at: [3, 4], label: "2", gone: false });
    expect(marks.find((m: Any) => m.finding === 5)).toMatchObject({ at: [7, 8], gone: true });
    const u = byKey((m) => m.kind === "unsure");
    expect(u).toHaveLength(1);
    expect(u[0]).toMatchObject({ reading: 9, at: [9, 10], label: "?", gone: false });
    expect(new Set(marks.map((m: Any) => m.key)).size).toBe(marks.length);
  });

  it("does not draw dismissed or archived findings, a job-level finding or a position that is not a number", () => {
    const ids = checkMarks(s)
      .filter((m: Any) => m.kind === "finding")
      .map((m: Any) => m.finding);
    for (const n of [3, 4, 6, 7]) expect(ids).not.toContain(n);
  });

  it("draws nothing without a status", () => {
    expect(checkMarks(null)).toEqual([]);
  });
});

describe("history rows: check events between the change-log entries, for drawing only", () => {
  const entry = (ts: number) => ({ ts_ms: ts, actor: "claude", summary: `step ${ts}`, changes: [] }) as Any;
  const event = (ts: number, kind = "check_started") => ({ ts_ms: ts, actor: "Claude (check)", kind, check: 1, summary: "" });

  it("merges by time, newest first, and leaves the entries and their order as they are", () => {
    const activity = [entry(300), entry(200), entry(100)];
    const events = [event(50), event(150), event(250, "check_finished"), event(350, "check_cancelled")];
    const rows = historyRows(activity, events);
    expect(rows.map((r: Any) => (r.kind === "entry" ? `a${r.item.ts_ms}` : `e${r.event.ts_ms}`))).toEqual(["e350", "a300", "e250", "a200", "e150", "a100", "e50"]);
    const entries = rows.filter((r: Any) => r.kind === "entry");
    // Keys, `latest` and the undo mapping stay computed on `activity` alone:
    // each entry row carries its index there and the very item.
    expect(entries.map((r: Any) => r.index)).toEqual([0, 1, 2]);
    entries.forEach((r: Any, i: number) => expect(r.item).toBe(activity[i]));
    expect(activity.map((a) => a.ts_ms)).toEqual([300, 200, 100]);
  });

  it("gives every event row a key of its own that no entry key (`ts:n`) can be", () => {
    const rows = historyRows([entry(100)], [event(100), event(100, "check_finished"), event(200)]);
    const keys = rows.filter((r: Any) => r.kind === "event").map((r: Any) => r.key);
    expect(new Set(keys).size).toBe(3);
    for (const k of keys) expect(k).not.toMatch(/^\d+:\d+$/);
  });

  it("is the activity alone without events, and the events alone without activity", () => {
    const activity = [entry(2), entry(1)];
    expect(historyRows(activity, []).map((r: Any) => r.kind)).toEqual(["entry", "entry"]);
    expect(historyRows([], [event(1), event(2)]).map((r: Any) => r.event.ts_ms)).toEqual([2, 1]);
  });

  it("words each event kind in the user's language, with the findings of a finished check", () => {
    const s = status({ findings: [finding({ id: 1, check: 1 }), finding({ id: 2, check: 1 }), finding({ id: 3, check: 2 })] });
    expect(eventText(event(1, "check_finished"), s)).toBe(t("ck.ev.check_finished", { n: 2 }));
    for (const kind of ["check_started", "check_finished", "check_cancelled", "check_expired", "accepted", "reverted_all", "round_allowed", "user_edited"]) {
      for (const loc of Object.keys(DICTS) as (keyof typeof DICTS)[]) {
        expect(Object.hasOwn(DICTS[loc], `ck.ev.${kind}`), `${loc} ck.ev.${kind}`).toBe(true);
      }
      const text = eventText(event(1, kind), s);
      expect(text).not.toBe(kind);
      expect(text).not.toContain("ck.ev.");
    }
  });
});

describe("the review banner's findings line", () => {
  it("counts the open findings of the check, and says nothing without any", () => {
    expect(findingsLine(status({ state: "fix", findings_open: 3 }))).toBe(t("review.findings", { n: 3 }));
    expect(findingsLine(status({ state: "fix", findings_open: 0 }))).toBeNull();
    expect(findingsLine(null)).toBeNull();
  });
});

describe("translations of the findings panel (plan design 8, PR B)", () => {
  /** Key -> its placeholders (sorted), as the plan's table gives them. */
  const KEYS: Record<string, string[]> = {
    "ck.title": [],
    "ck.open": ["time", "who"],
    "ck.end": [],
    "ck.round": ["max", "n", "used"],
    "ck.passed": [],
    "ck.handedOver": [],
    "ck.allowRound": [],
    "ck.cancelled": [],
    "ck.expired": [],
    "ck.changed": [],
    "ck.changedSincePass": [],
    "ck.checkAgain": [],
    "ck.missing.roof_plan": [],
    "ck.missing.readings": [],
    "ck.findings": ["n"],
    "ck.none": [],
    "ck.sev.error": [],
    "ck.sev.warning": [],
    "ck.sev.note": [],
    "ck.confirm": [],
    "ck.dismiss": [],
    "ck.undo": [],
    "ck.confirmed": [],
    "ck.dismissed": [],
    "ck.resolved": ["n"],
    "ck.stillOpen": ["n"],
    "ck.state.changed": [],
    "ck.state.gone": [],
    "ck.unfinished": [],
    "ck.fromServer": [],
    "ck.values": ["a", "e"],
    "ck.unsure": ["n"],
    "ck.unsureConfirm": [],
    "ck.item.scale": [],
    "ck.item.outline": [],
    "ck.item.eave_heights": [],
    "ck.item.overhang": [],
    "ck.item.roof_form": [],
    "ck.item.counts": [],
    "ck.item.readings": [],
    "ck.item.roof_check": [],
    "ck.ev.check_started": [],
    "ck.ev.check_finished": ["n"],
    "ck.ev.check_cancelled": [],
    "ck.ev.check_expired": [],
    "ck.ev.round_allowed": [],
    "ck.failed": [],
    "review.findings": ["n"],
    // Beyond the plan's table: states and events PR A added (fix-r1 F4,
    // the user's Accept / Revert all / own save as events) and the lasting
    // notice of decisions "PR B" (1).
    "ck.incomplete": [],
    "ck.notReset": [],
    "ck.ev.accepted": [],
    "ck.ev.reverted_all": [],
    "ck.ev.user_edited": [],
    // fix-b1 K8 (UI-004): row buttons named with their finding or value.
    "ck.aria.finding": ["act", "n"],
    "ck.aria.reading": ["act", "what"],
  };
  const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

  it("has every key in all four languages with the plan's placeholders", () => {
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      for (const [k, want] of Object.entries(KEYS)) {
        if (!Object.hasOwn(dict, k)) bad.push(`${loc}: ${k} missing`);
        else if (placeholders(dict[k]).join() !== want.join()) bad.push(`${loc}: ${k} has {${placeholders(dict[k]).join(", ")}}`);
      }
    }
    expect(bad).toEqual([]);
  });

  it("uses one term for the check session, apart from the roof check of the Results tab", () => {
    expect(DICTS.cs["ck.title"]).toBe("Kontrola");
    for (const [loc, dict] of Object.entries(DICTS)) {
      expect(dict["ck.title"], loc).not.toBe(dict["chk.title"]);
    }
  });
});

describe("keys (fix-b1 K3, BUG-204)", () => {
  it("stay unique when the core's list repeats an id, so the panel and the plan never throw", () => {
    const st = status({
      state: "fix",
      findings: [finding(), finding(), finding({ id: 5 })],
      unsure: [unsure(), unsure()],
    });
    const uniq = (keys: string[]) => new Set(keys).size === keys.length;
    expect(uniq(findingRows(st).map((r) => r.key))).toBe(true);
    expect(uniq(unsureRows(st).map((r) => r.key))).toBe(true);
    const marks = checkMarks(st).map((m) => m.key);
    expect(marks.length).toBeGreaterThan(2);
    expect(uniq(marks)).toBe(true);
    // A key without a repeat stays the id's own (rows keep their place).
    expect(findingRows(st).map((r) => r.key)).toContain("f5");
  });
});

describe("unsure area by pitch (fix-b1 K4, BUG-203)", () => {
  it("names its pitch group, so the user confirms the value they see", () => {
    const [r] = unsureRows(status({ unsure: [unsure({ kind: "area_by_pitch", value: 40, pitch_deg: 35, wall: undefined, part: undefined })] }));
    expect(r.label).toBe(t("chk.what.area_by_pitch", { p: "35" }));
    const [g] = unsureRows(status({ unsure: [unsure({ kind: "area_by_pitch", value: 40, wall: undefined, part: undefined })] }));
    expect(g.label).toBe(t("ck.item.readings"));
  });
});

describe("marks stay readable (fix-b1 K7, UI-001, BUG-207)", () => {
  it("draw no mark for a confirmed finding a re-check resolved", () => {
    const st = status({
      state: "fix",
      findings: [
        finding({ id: 1, decision: { decision: "confirmed", ts_ms: 1 }, open: false, recheck: { check: 2, resolved: true, note: "" }, mark: { part: 0, wall: 0, at: [1, 2] } }),
        finding({ id: 2, decision: { decision: "confirmed", ts_ms: 1 }, open: false, unfinished_check: true, mark: { part: 0, wall: 1, at: [3, 4] } }),
      ],
    });
    expect(checkMarks(st)).toEqual([]);
  });

  const mark = (n: number, at: [number, number] = [0, 0]) => ({ key: `f${n}`, at, label: String(n), kind: "finding" as const, gone: false, finding: n });

  it("put at most three rings on one spot: two and one +n", () => {
    const five = [1, 2, 3, 4, 5].map((n) => ({ m: mark(n), x: 100, y: 100 }));
    const out = spreadMarks(five, 800, 600);
    expect(out.map((r) => r.m.label)).toEqual(["1", "2", "+3"]);
    expect(out[2].hidden).toEqual(["f3", "f4", "f5"]);
    const three = spreadMarks([1, 2, 3].map((n) => ({ m: mark(n), x: 100, y: 100 })), 800, 600);
    expect(three.map((r) => r.m.label)).toEqual(["1", "2", "3"]);
    expect(new Set(three.map((r) => r.x)).size).toBe(3);
  });

  it("keep rings on the plan, also at its right and left edge", () => {
    for (const x of [795, 2, 400]) {
      const out = spreadMarks([1, 2, 3, 4].map((n) => ({ m: mark(n), x, y: 300 })), 800, 600);
      for (const r of out) {
        expect(r.x - 12, `${x}`).toBeGreaterThanOrEqual(0);
        expect(r.x + 12, `${x}`).toBeLessThanOrEqual(800);
      }
      expect(new Set(out.map((r) => r.x)).size).toBe(out.length);
    }
  });

  it("leave a mark of a spot off the plan where it is (panned away)", () => {
    const [r] = spreadMarks([{ m: mark(1), x: -300, y: 50 }], 800, 600);
    expect(r.x).toBe(-300);
  });
});

// auto-check (plan target/work/auto-check/plan.md, decision 4, AC 13 and 15):
// `get_check` gives `independent` (true for a check by a subagent or another
// chat, false for one by the chat that built the roof, absent when not
// stated) and each event of a kept check its `mode`. Assumed API beyond the
// one above: `PanelState.mark` is the class of the header's status mark
// (the `kind` except a not-independent pass, which gets a neutral mark);
// `eventText` ends a check's started / finished row with its mode label.
describe("a check that was not independent (auto-check)", () => {
  const states: Any[] = [
    {
      state: "open",
      next: "wait",
      open: { seq: 1, round: 1, actor: "Claude (check)", summary: "", started_ms: 1_000, last_call_ms: 2_000, idle_ms: 0, expires_ms: 9_000 },
    },
    { state: "fix", next: "fix_and_recheck", findings_open: 1, findings: [finding()], cycle: cycle({ checks: 1, fix_rounds_used: 1, fix_rounds_left: 1 }) },
    { state: "handed_over", next: "hand_to_user", findings_open: 1, findings: [finding()], cycle: cycle({ checks: 3, fix_rounds_used: 2, fix_rounds_left: 0, handed_over: true }) },
    { state: "passed", last_check: { ...lastCheck("finished"), result: { passed: true } } },
    { state: "incomplete", next: "check_again", last_check: { ...lastCheck("finished"), result: { passed: false, incomplete: true } } },
  ];

  it("says so in the header in every state", () => {
    expect(has("ck.notIndependent")).toBe(true);
    for (const over of states) {
      const p = panelState(status({ ...over, independent: false }));
      expect(p.lines, over.state).toContain(t("ck.notIndependent"));
    }
  });

  it("does not say it for an independent check or one whose way is not stated", () => {
    for (const over of states) {
      for (const independent of [true, undefined]) {
        const p = panelState(status({ ...over, ...(independent === undefined ? {} : { independent }) }));
        expect(p.lines, `${over.state} ${independent}`).not.toContain(t("ck.notIndependent"));
      }
    }
  });

  it("gives a not-independent pass the neutral mark, never the passed mark", () => {
    const passed = { state: "passed", last_check: { ...lastCheck("finished"), result: { passed: true } } };
    const own = panelState(status({ ...passed, independent: false }));
    expect(own.kind).toBe("passed");
    expect(own.mark).not.toBe("passed");
    expect(own.lines).toContain(t("ck.notIndependent"));
    expect(panelState(status({ ...passed, independent: true })).mark).toBe("passed");
    expect(panelState(status(passed)).mark).toBe("passed");
    // Every other state keeps its own mark.
    for (const over of states.filter((s) => s.state !== "passed")) {
      expect(panelState(status({ ...over, independent: false })).mark, over.state).toBe(over.state);
    }
  });

  it("ends a check's started and finished rows in the history with its mode", () => {
    const s = status({ findings: [finding({ id: 1, check: 1 })] });
    for (const mode of ["subagent", "same_chat", "other_chat"]) {
      expect(has(`ck.mode.${mode}`), mode).toBe(true);
      for (const kind of ["check_started", "check_finished"]) {
        const ev: Any = { ts_ms: 1, actor: "Claude (check)", kind, check: 1, summary: "", mode };
        const plain = eventText({ ...ev, mode: undefined }, s);
        const text = eventText(ev, s);
        expect(text.startsWith(plain), `${kind} ${mode}: ${text}`).toBe(true);
        expect(text.endsWith(t(`ck.mode.${mode}`)), `${kind} ${mode}: ${text}`).toBe(true);
      }
    }
    // No label without a mode, and none for a mode word it does not know.
    const ev: Any = { ts_ms: 1, actor: "Claude (check)", kind: "check_started", check: 1, summary: "" };
    expect(eventText(ev, s)).toBe(t("ck.ev.check_started"));
    expect(eventText({ ...ev, mode: "telepathy" }, s)).toBe(t("ck.ev.check_started"));
  });

  it("has its texts in all four languages, the same chat named as not independent", () => {
    const keys = ["ck.notIndependent", "ck.mode.subagent", "ck.mode.same_chat", "ck.mode.other_chat"];
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      for (const k of keys) {
        if (!Object.hasOwn(dict, k)) bad.push(`${loc}: ${k} missing`);
        else if (/\{\w+\}/.test(dict[k])) bad.push(`${loc}: ${k} has a placeholder`);
        else if (/dacad|coin/i.test(dict[k])) bad.push(`${loc}: ${k} names the reference program`);
      }
      // The four mode words differ from one another.
      const words = keys.slice(1).map((k) => dict[k]);
      if (new Set(words).size !== words.length) bad.push(`${loc}: two modes read the same`);
    }
    expect(bad).toEqual([]);
    i18n.locale = "en";
    expect(t("ck.notIndependent")).toMatch(/not an independent check/);
  });

  // fix-r2 A8 (TEST-005): each language says the same-chat check is not
  // independent (Czech is the default language).
  it("says in every language that a check by the chat that built the roof is not independent", () => {
    const want: Record<string, RegExp> = {
      cs: /: není to nezávislá kontrola\.$/,
      sk: /: nie je to nezávislá kontrola\.$/,
      en: /: it is not an independent check\.$/,
      de: /: keine unabhängige Prüfung\.$/,
    };
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      const re = want[loc];
      if (!re) bad.push(`${loc}: no expected pattern`);
      else if (!re.test(dict["ck.notIndependent"] ?? "")) bad.push(`${loc}: ${dict["ck.notIndependent"]}`);
    }
    expect(bad).toEqual([]);
  });

  // fix-r1 F6 (ARCH-001) and F7 (UI-003): the mode is what the AI
  // reported, never shown as verified fact; the not-independent line reads
  // right under "a check is running" as well as after it ended.
  it("words the mode as what the AI reported, in a sentence that fits an open and a finished check", () => {
    const want: Record<string, [string, RegExp, RegExp]> = {
      cs: ["podle AI: ", /^Podle AI /, /provedl|udělal/],
      sk: ["podľa AI: ", /^Podľa AI /, /urobil|vykonal/],
      en: ["reported by the AI: ", /^By the AI's own report/, /\bwas made\b|\bmade by\b/],
      de: ["laut KI: ", /^Laut KI /, /\bhat\b[^:]*\bgemacht\b/],
    };
    const bad: string[] = [];
    for (const [loc, dict] of Object.entries(DICTS)) {
      const [prefix, start, past] = want[loc];
      for (const mode of ["subagent", "same_chat", "other_chat"]) {
        if (!dict[`ck.mode.${mode}`]?.startsWith(prefix)) bad.push(`${loc}: ck.mode.${mode} is not worded as reported: ${dict[`ck.mode.${mode}`]}`);
      }
      if (!start.test(dict["ck.notIndependent"])) bad.push(`${loc}: ck.notIndependent is not worded as reported`);
      if (past.test(dict["ck.notIndependent"])) bad.push(`${loc}: ck.notIndependent is in the past tense`);
    }
    expect(bad).toEqual([]);
    i18n.locale = "en";
    expect(t("ck.mode.subagent")).toBe("reported by the AI: separate agent");
    i18n.locale = "de";
    expect(t("ck.mode.subagent")).toBe("laut KI: separater Agent");
  });
});
