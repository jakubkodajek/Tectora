// The findings panel of the AI tab and its plan marks (plan check-session,
// design 7): the core's check status (`check_status`, the same struct as MCP
// `get_check`) as the panel's header, rows and marks. No check logic here:
// states, target states, positions and counts come from the core. AI texts
// (the checker's sentences, notes) are kept as plain text; the component
// renders them as text, never as markup.

import { num } from "./format";
import { DICTS, i18n, numberLocale, t } from "./i18n.svelte";
import { actorLabel } from "./live.svelte";
import { relativeTime, roundTo } from "./format";
import { partLabel } from "./partname";
import type { ActivityItem, CheckEvent, CheckFinding, CheckMark, CheckSessionStatus, CheckUnsure, Project } from "./types";
import type { ItemKind, ItemRef } from "./items";

/** What the panel's header shows. */
export interface PanelState {
  /** Nothing to show: no check, no unsure value, no notice. */
  hidden: boolean;
  kind: "none" | "open" | "fix" | "handed_over" | "passed" | "incomplete" | "failed";
  /** The class of the header's status mark: `kind`, except a pass of a check that was not independent, which gets the neutral mark (ADR 0012). */
  mark: PanelState["kind"];
  /** The header's sentences, in order. */
  lines: string[];
  /** `ck.round` while findings are to fix or handed over. */
  round: string | null;
  /** End check (an open check). */
  canEnd: boolean;
  /** Allow another fix round (handed over). */
  canAllow: boolean;
  /** The core's code when the read failed (or the check file could not be read). */
  code: string | null;
}

/** Where a row's press goes in the plan. */
export type RowSelect = { part: number; wall: number } | { object: { kind: string; index: number } } | null;

export interface FindingRow {
  id: number;
  key: string;
  /** The severity's word. */
  severity: string;
  severityCode: string;
  /** The checklist item it belongs to, in words. */
  item: string;
  /** The checker's sentence as is, or Tectora's own words for a derived finding. */
  text: string;
  /** What it points at (building, wall, object, value, sheet); empty for the job as a whole. */
  target: string;
  /** `file p.N @x,y`, monospace; null without a drawing. */
  drawing: string | null;
  /** "drawing e · design a"; null without both values. */
  values: string | null;
  /** Where the target stands now (changed, gone); null when it is as it was. */
  state: string | null;
  /** The re-check's answer; null before one. */
  recheck: string | null;
  decision: "confirmed" | "dismissed" | null;
  decisionText: string | null;
  notes: string[];
  open: boolean;
  select: RowSelect;
}

export interface UnsureRow {
  reading: number;
  key: string;
  label: string;
  value: string;
  note: string;
  confirmed: boolean;
}

export interface PlanCheckMark {
  key: string;
  at: [number, number];
  label: string;
  /** `more`: the `+n` ring for the marks a spot has beyond three (fix-b1 K7). */
  kind: "finding" | "unsure" | "more";
  /** The target is no longer in the job: drawn dashed at its old place. */
  gone: boolean;
  finding?: number;
  reading?: number;
}

export type HistoryRow = { kind: "entry"; item: ActivityItem; index: number } | { kind: "event"; event: CheckEvent; key: string };

/** Whether the current language (or Czech, the fallback) has `key`. */
const has = (key: string) => Object.hasOwn(DICTS[i18n.locale], key) || Object.hasOwn(DICTS.cs, key);
const fin = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const idx = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;
/** A wall or building number as the editor shows it (from 1). */
const nth = (v: unknown) => (idx(v) ? v + 1 : 1);
const NBSP = " ";

/** A value in its unit: metres, square metres, degrees, a plain count. */
function inUnit(v: number, unit: string | null | undefined): string {
  if (unit === "m2") return `${num(v)}${NBSP}m²`;
  if (unit === "deg") return `${num(v)}°`;
  if (unit === "count") return String(Math.round(v));
  if (unit === "m") return `${num(v)}${NBSP}m`;
  return num(v);
}

/** The unit of a reading's kind (core `roofcheck::evidence::unit_and_tolerance`). */
function readingUnit(kind: string): "m" | "m2" | "deg" {
  if (kind === "pitch") return "deg";
  if (kind === "roof_area" || kind === "plan_area" || kind === "area_by_pitch") return "m2";
  return "m";
}

/** What a reading is a value of ("Přesah stěny 2", "Plocha se sklonem 35°"). */
function readingLabel(kind: string, wall: unknown, pitch?: unknown): string {
  // An area by pitch is named by its pitch group when the core gives it (fix-b1 K4); else the group's word.
  if (kind === "area_by_pitch") {
    // As the Results tab writes it (`roofcheck.ts`).
    const p = fin(pitch) ? new Intl.NumberFormat(numberLocale(), { maximumFractionDigits: 2 }).format(roundTo(pitch, 2)) : null;
    return p === null ? t("ck.item.readings") : t("chk.what.area_by_pitch", { p });
  }
  if (!has(`chk.what.${kind}`)) return t("ck.item.readings");
  return t(`chk.what.${kind}`, { n: nth(wall), p: "" });
}

/** A scale as 1:n. */
const scale = (v: number) => `1:${new Intl.NumberFormat(numberLocale(), { maximumFractionDigits: 1 }).format(roundTo(v, 1))}`;

/** The panel's header from the core's status; `error` when the read failed. */
export function panelState(status: CheckSessionStatus | null, error?: unknown): PanelState {
  const none: PanelState = { hidden: true, kind: "none", mark: "none", lines: [], round: null, canEnd: false, canAllow: false, code: null };
  if (error !== undefined && error !== null) {
    const code = typeof (error as { code?: unknown })?.code === "string" ? (error as { code: string }).code : null;
    return { ...none, hidden: false, kind: "failed", mark: "failed", lines: [t("ck.failed")], code };
  }
  if (!status) return none;
  const lines: string[] = [];
  const state = status.state;
  const kind: PanelState["kind"] = ["open", "fix", "handed_over", "passed", "incomplete"].includes(state) ? (state as PanelState["kind"]) : "none";
  let round: string | null = null;
  if (kind === "open" && status.open) {
    lines.push(t("ck.open", { who: actorLabel(String(status.open.actor ?? "")), time: relativeTime(fin(status.open.started_ms) ? status.open.started_ms : Date.now()) }));
    if (status.design_changed) lines.push(t("ck.changed"));
  }
  const c = status.cycle;
  if ((kind === "fix" || kind === "handed_over") && c) round = t("ck.round", { n: c.checks, used: c.fix_rounds_used, max: c.fix_rounds });
  if (kind === "handed_over") lines.push(t("ck.handedOver"));
  if (kind === "passed") lines.push(t("ck.passed"));
  // The chat that built the roof checked it itself (as its checker declared, core `independent`).
  const notIndependent = status.independent === false;
  if (notIndependent && kind !== "none") lines.push(t("ck.notIndependent"));
  // A check that found nothing, but the job changed since: not passed any more (core, fix-m1 BUG-2).
  if (kind === "none" && !status.open && status.design_changed) lines.push(t("ck.changedSincePass"));
  // No pass stands although the job did not change: a later check that was cancelled or expired
  // doubted it, or an Undo of Revert all brought a roof back without its findings (fix-m2).
  if (kind === "none" && !status.open && !status.design_changed && status.next === "check_again") lines.push(t("ck.checkAgain"));
  if (kind === "incomplete") {
    lines.push(t("ck.incomplete"));
    // What the job's evidence lacked, as the core recorded it (fix-m1 BUG-4).
    for (const m of status.last_check?.result?.missing_evidence ?? []) if (m === "roof_plan" || m === "readings") lines.push(t(`ck.missing.${m}`));
  }
  const end = status.last_check?.end;
  if (kind !== "open" && end === "cancelled") lines.push(t("ck.cancelled"));
  if (kind !== "open" && end === "expired") lines.push(t("ck.expired"));
  if (status.notice) lines.push(t("ck.notReset"));
  // A check file the system could not read, or of a newer Tectora: it reads as no check, said so.
  const badFile = status.file === "damaged" || status.file === "newer" || status.file === "unreadable";
  if (badFile) lines.push(t("ck.failed"));
  const shown = lines.length > 0 || round !== null || status.unsure.length > 0 || status.findings.some((f) => !f.archived);
  return {
    hidden: kind === "none" && !shown,
    kind,
    mark: kind === "passed" && notIndependent ? "none" : kind,
    lines,
    round,
    // End check also applies the lost act a lasting notice names (its repair, fix-b1 K1).
    canEnd: kind === "open" || status.notice != null,
    canAllow: kind === "handed_over",
    code: badFile ? status.file : null,
  };
}

/** Tectora's own words for a finding it derived, from its code and numbers (never the English summary). */
function derivedText(f: CheckFinding): string {
  const e = fin(f.expected) ? f.expected : null;
  const a = fin(f.actual) ? f.actual : null;
  const dash = "–";
  switch (f.code) {
    case "reading_mismatch": {
      const r = f.target?.was?.reading;
      const kind = String(r?.kind ?? "");
      const unit = f.unit ?? readingUnit(kind);
      return t("ck.derived.reading_mismatch", { what: readingLabel(kind, r?.wall), e: e === null ? dash : inUnit(e, unit), a: a === null ? dash : inUnit(a, unit) });
    }
    case "count_mismatch": {
      const what = f.about && has(`ck.count.${f.about}`) ? t(`ck.count.${f.about}`) : t("ck.item.counts");
      return t("ck.derived.count_mismatch", { what, e: e === null ? dash : String(Math.round(e)), a: a === null ? dash : String(Math.round(a)) });
    }
    case "scale_mismatch":
      return t("ck.derived.scale_mismatch", { e: e === null ? dash : scale(e), a: a === null ? dash : scale(a) });
    default:
      return t("ck.derived.other");
  }
}

/** The editor's object a check target names (core kinds: `opening` is a roof opening, `manual_line` / `manual_face` the hand-drawn ones); null for a kind the plan cannot select. */
export function checkItemRef(o: { kind: string; index: number }): ItemRef | null {
  const kind = ({ dormer: "dormer", chimney: "chimney", window: "window", opening: "hole", roof_opening: "hole", tower: "tower", manual_line: "line", manual_face: "face" } as Record<string, ItemKind>)[o.kind];
  return kind && Number.isInteger(o.index) && o.index >= 0 ? { kind, index: o.index } : null;
}

/** The name of an object a finding points at ("Komín 1", "Vikýř 2"). */
function objectLabel(o: { kind: string; index: number }): string {
  const n = nth(o.index);
  switch (o.kind) {
    case "dormer":
      return t("dormer.n", { n });
    case "tower":
      return t("tower.n", { n });
    case "chimney":
      return `${t("opening.chimney")} ${n}`;
    case "window":
      return `${t("opening.window")} ${n}`;
    case "opening":
      return `${t("opening.hole")} ${n}`;
    // A hand-drawn line or face (the long line notice, `unusual_line_length`).
    case "manual_line":
      return t("ck.obj.manualLine", { n });
    case "manual_face":
      return t("ck.obj.manualFace", { n });
    default:
      return String(n);
  }
}

/** What a finding points at, as the editor names it. */
function targetLabel(f: CheckFinding, project: Project | null): string {
  const tg = f.target ?? {};
  if (tg.object && typeof tg.object === "object") return objectLabel(tg.object);
  if (idx(tg.reading)) {
    const r = tg.was?.reading;
    return r ? readingLabel(String(r.kind ?? ""), r.wall) : t("ck.item.readings");
  }
  if (idx(tg.wall)) {
    const wall = t("def.wall", { n: nth(tg.wall) });
    const many = (project?.parts?.length ?? 0) > 1 || (idx(tg.part) && tg.part > 0);
    return many && idx(tg.part) ? `${partLabel(project?.parts?.[tg.part]?.name, tg.part)} · ${wall}` : wall;
  }
  if (idx(tg.part)) return partLabel(project?.parts?.[tg.part]?.name, tg.part);
  if (idx(tg.sheet)) {
    const s = tg.was?.sheet;
    return s ? `${s.file} p.${nth(s.page)}` : t("ck.item.scale");
  }
  return "";
}

/** `file p.N @x,y`: page from 1, sheet position in whole mm. */
function drawingRef(d: CheckFinding["drawing"]): string | null {
  if (!d || typeof d.file !== "string" || !d.file) return null;
  const page = `${d.file} p.${nth(d.page)}`;
  const at = d.at_sheet_mm;
  return Array.isArray(at) && fin(at[0]) && fin(at[1]) ? `${page} @${Math.round(at[0])},${Math.round(at[1])}` : page;
}

/** Where a row's press goes: the wall or object it points at; null for the job as a whole or a target no longer in the job. */
function selectOf(f: CheckFinding): RowSelect {
  if (f.target_state === "gone") return null;
  const tg = f.target ?? {};
  if (tg.object && typeof tg.object === "object" && idx(tg.object.index)) return { object: { kind: tg.object.kind, index: tg.object.index } };
  if (idx(tg.part) && idx(tg.wall)) return { part: tg.part, wall: tg.wall };
  const m = f.mark;
  if (m && idx(m.part) && idx(m.wall)) return { part: m.part, wall: m.wall };
  return null;
}

/** The rows of the findings of the current cycle (the archived ones of an ended cycle are left out). */
export function findingRows(status: CheckSessionStatus | null, project: Project | null = null): FindingRow[] {
  const findings = Array.isArray(status?.findings) ? status.findings : [];
  const key = keyer();
  return findings
    .filter((f) => !f.archived)
    .map((f) => {
      const unit = f.unit ?? null;
      const values = fin(f.expected) && fin(f.actual) ? t("ck.values", { e: inUnit(f.expected, unit), a: inUnit(f.actual, unit) }) : null;
      const decision = f.decision?.decision === "confirmed" || f.decision?.decision === "dismissed" ? f.decision.decision : null;
      const notes: string[] = [];
      if (f.unfinished_check) notes.push(t("ck.unfinished"));
      if (f.source === "server") notes.push(t("ck.fromServer"));
      const sev = ["error", "warning", "note"].includes(f.severity) ? f.severity : "note";
      return {
        id: f.id,
        key: key(`f${f.id}`),
        severity: t(`ck.sev.${sev}`),
        severityCode: sev,
        item: has(`ck.item.${f.checklist}`) ? t(`ck.item.${f.checklist}`) : "",
        text: f.source === "server" ? derivedText(f) : String(f.summary ?? ""),
        target: targetLabel(f, project),
        drawing: drawingRef(f.drawing),
        values,
        state: f.target_state === "changed" ? t("ck.state.changed") : f.target_state === "gone" ? t("ck.state.gone") : null,
        recheck: f.recheck ? t(f.recheck.resolved ? "ck.resolved" : "ck.stillOpen", { n: f.recheck.check }) : null,
        decision,
        decisionText: decision ? t(`ck.${decision}`) : null,
        notes,
        open: !!f.open,
        select: selectOf(f),
      };
    });
}

/** The rows of the readings the builder marked unsure. */
export function unsureRows(status: CheckSessionStatus | null): UnsureRow[] {
  const unsure: CheckUnsure[] = Array.isArray(status?.unsure) ? status.unsure : [];
  const key = keyer();
  return unsure.map((u) => ({
    reading: u.reading,
    key: key(`u${u.reading}`),
    label: readingLabel(String(u.kind ?? ""), u.wall, u.pitch_deg),
    value: fin(u.value) ? inUnit(u.value, readingUnit(String(u.kind ?? ""))) : String(u.text ?? ""),
    note: String(u.note ?? ""),
    confirmed: !!u.confirmed,
  }));
}

/**
 * Keys for a keyed list: the id's own key, with `#n` added only to a repeat,
 * so a list the core repeats an id in never throws (fix-b1 K3) and rows keep
 * their key when others come and go.
 */
function keyer(): (base: string) => string {
  const seen = new Map<string, number>();
  return (base) => {
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    return n === 0 ? base : `${base}#${n}`;
  };
}

const placed = (m: CheckMark | null | undefined): m is CheckMark => !!m && Array.isArray(m.at) && fin(m.at[0]) && fin(m.at[1]);

/**
 * The plan's marks: open findings (confirmed or undecided) with their number, unsure
 * values not yet confirmed with `?`, a target no longer in the job dashed at
 * its old place. Dismissed and archived findings, job-level ones and a
 * position that is not a number are not drawn.
 */
export function checkMarks(status: CheckSessionStatus | null): PlanCheckMark[] {
  if (!status) return [];
  const out: PlanCheckMark[] = [];
  const key = keyer();
  for (const f of Array.isArray(status.findings) ? status.findings : []) {
    const decision = f.decision?.decision ?? null;
    // Only what the builder is to fix is marked: the core's `open` (not resolved by a re-check, not
    // dismissed, not of an unfinished or the running check); a confirmation alone marks nothing (fix-b1 K7, BUG-207).
    if (f.archived || decision === "dismissed" || !f.open || !placed(f.mark)) continue;
    out.push({ key: key(`f${f.id}`), at: [f.mark.at[0], f.mark.at[1]], label: String(f.id), kind: "finding", gone: f.target_state === "gone", finding: f.id });
  }
  for (const u of Array.isArray(status.unsure) ? status.unsure : []) {
    if (u.confirmed || !placed(u.mark)) continue;
    out.push({ key: key(`u${u.reading}`), at: [u.mark.at[0], u.mark.at[1]], label: "?", kind: "unsure", gone: false, reading: u.reading });
  }
  return out;
}

/**
 * The AI tab's history with the check's events between the change-log
 * entries by time, newest first, for drawing only: the entries keep their
 * order and their index in `activity` (keys, the latest entry and the undo
 * mapping stay computed on `activity` alone).
 */
export function historyRows(activity: ActivityItem[], events: CheckEvent[]): HistoryRow[] {
  const evs = (Array.isArray(events) ? events : [])
    .map((event, i) => ({ event, key: `ev-${i}-${event.kind}-${event.ts_ms}` }))
    .filter((e) => fin(e.event.ts_ms))
    .sort((a, b) => b.event.ts_ms - a.event.ts_ms);
  const out: HistoryRow[] = [];
  let j = 0;
  activity.forEach((item, index) => {
    while (j < evs.length && evs[j].event.ts_ms > item.ts_ms) out.push({ kind: "event", ...evs[j++] });
    out.push({ kind: "entry", item, index });
  });
  while (j < evs.length) out.push({ kind: "event", ...evs[j++] });
  return out;
}

/** The modes a check may have been run in (core `CheckMode`). */
const MODES = ["subagent", "same_chat", "other_chat"];

/** An event in the user's words; a finished check with its findings; a check's start and finish end with how it was run, when known. */
export function eventText(event: CheckEvent, status: CheckSessionStatus | null): string {
  const key = `ck.ev.${event.kind}`;
  if (!has(key)) return t("ck.title");
  const mode = typeof event.mode === "string" && MODES.includes(event.mode) ? ` · ${t(`ck.mode.${event.mode}`)}` : "";
  if (event.kind === "check_finished") {
    const n = (status?.findings ?? []).filter((f) => event.check != null && f.check === event.check).length;
    return t(key, { n }) + mode;
  }
  return event.kind === "check_started" ? t(key) + mode : t(key);
}

/** A mark on screen: where its ring is drawn, px; a `+n` ring names the marks it stands for. */
export interface ShownMark {
  m: PlanCheckMark;
  x: number;
  y: number;
  /** The keys of the marks a `+n` ring stands for. */
  hidden?: string[];
}

/** Rings at one spot before the rest become one `+n` ring. */
const MARKS_PER_SPOT = 3;
/** Gap between the rings of one spot, px. */
const MARK_STEP = 22;
/** Room a ring needs from the plan's edge, px (its largest radius and the stroke). */
const MARK_ROOM = 13;

/**
 * The check marks on screen (fix-b1 K7, UI-001): marks that fall on one spot
 * (4 px) side by side, at most three rings (beyond that two and one `+n`
 * ring), and every ring of a spot on the plan kept inside the plan's
 * `width` (the row moves left at the right edge). A spot off the plan (the
 * view panned away) stays where it is.
 */
export function spreadMarks(points: { m: PlanCheckMark; x: number; y: number }[], width: number, height: number): ShownMark[] {
  const spots = new Map<string, { m: PlanCheckMark; x: number; y: number }[]>();
  for (const p of points) {
    const spot = `${Math.round(p.x / 4)}:${Math.round(p.y / 4)}`;
    const list = spots.get(spot);
    if (list) list.push(p);
    else spots.set(spot, [p]);
  }
  const out: ShownMark[] = [];
  for (const list of spots.values()) {
    const { x, y } = list[0];
    const rings: ShownMark[] =
      list.length <= MARKS_PER_SPOT
        ? list.map((p) => ({ m: p.m, x, y }))
        : [
            ...list.slice(0, MARKS_PER_SPOT - 1).map((p) => ({ m: p.m, x, y })),
            {
              m: { key: `more:${list[0].m.key}`, at: list[0].m.at, label: `+${list.length - (MARKS_PER_SPOT - 1)}`, kind: "more", gone: false },
              x,
              y,
              hidden: list.slice(MARKS_PER_SPOT - 1).map((p) => p.m.key),
            },
          ];
    const onPlan = x >= 0 && x <= width && y >= 0 && y <= height;
    const row = (rings.length - 1) * MARK_STEP;
    const start = onPlan ? Math.max(MARK_ROOM, Math.min(x, width - MARK_ROOM - row)) : x;
    rings.forEach((r, k) => out.push({ ...r, x: start + k * MARK_STEP }));
  }
  return out;
}
