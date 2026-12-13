// The roof check in the Results tab (ADR 0010): the core's `roof_check`
// answer as rows, grouped, warnings first, with their sentences. No check
// logic here: every status, number and tolerance comes from the core
// (`tectora_core::roofcheck`, the same answer as MCP `check_roof`).

import { num, roundTo } from "./format";
import { DICTS, i18n, numberLocale, t } from "./i18n.svelte";
import { lineName } from "./linecodes";
import { describeProblem } from "./errors";
import { warningText } from "./results";
import { isDefaultPartName } from "./partname";
import type { Attachment, CheckGroup, CheckItem, Problem, Project, RoofCheck, RoofWarning } from "./types";

/** The groups in the order the section lists them. */
export const GROUPS: CheckGroup[] = ["calc", "drawing", "evidence", "process"];

/** One group of rows: warnings, then what cannot be checked (`shown`); the ok rows folded (`ok`). */
export interface CheckRows {
  group: CheckGroup;
  shown: CheckItem[];
  ok: CheckItem[];
}

/**
 * The answer's items by group, in the order of {@link GROUPS}; empty groups
 * left out. Typed loosely for callers that look a group up by name (the
 * group may be missing); the component reads it as {@link CheckRows}.
 */
export function checkGroups(check: RoofCheck): any {
  return rowsOf(check);
}

/** {@link checkGroups}, typed. */
export function rowsOf(check: RoofCheck): CheckRows[] {
  const items = Array.isArray(check?.items) ? check.items : [];
  return GROUPS.map((group) => {
    const of = items.filter((i) => i.group === group);
    return {
      group,
      shown: [...of.filter((i) => i.status === "warning"), ...of.filter((i) => i.status === "cannot_check")],
      ok: of.filter((i) => i.status === "ok"),
    };
  }).filter((g) => g.shown.length + g.ok.length > 0);
}

/** The count line of an answer. */
export function countLine(check: RoofCheck): string {
  const c = check.counts;
  return t("chk.counts", { ok: c.ok, w: c.warning, c: c.cannot_check });
}

/** Whether the current language has `key` (else a fallback sentence is used, never a raw key). */
const has = (key: string) => Object.hasOwn(DICTS[i18n.locale], key) || Object.hasOwn(DICTS.cs, key);

const fin = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
/** A wall or building number as the editor shows it (from 1). */
const nth = (v: unknown) => (Number.isInteger(v) && (v as number) >= 0 ? (v as number) + 1 : 1);
const pct = (v: unknown) => (fin(v) ? Math.round(v * 100) : 0);

/** Joins a number and its unit so a line never breaks between them. */
const NBSP = "\u00a0";

/** A value in its unit (`m`, `m2`, `deg`), two decimals in the UI's number format. */
function value(v: number, unit: string | undefined): string {
  if (unit === "m2") return `${num(v)}${NBSP}m²`;
  if (unit === "deg") return `${num(v)}°`;
  return `${num(v)}${NBSP}m`;
}

/** A difference with its sign (+0,20 m / −0,21 m). */
function signed(v: number, unit: string | undefined): string {
  const s = value(Math.abs(v), unit);
  return Math.abs(v) < 0.005 ? s : `${v > 0 ? "+" : "−"}${s}`;
}

/** The line kind's name (ridge, hip, valley) by its line code. */
function kindName(detail: string | undefined): string {
  const code = detail === "ridge" ? "F" : detail === "hip" ? "G" : detail === "valley" ? "K" : "";
  return code ? lineName(code) : t("line.other");
}

/** What a reading is a value of ("Výška okapu", "Sklon stěny 3"). */
function what(item: CheckItem): string {
  const key = `chk.what.${item.detail ?? ""}`;
  if (!has(key)) return t("chk.group.evidence");
  const p = fin(item.pitch_deg) ? new Intl.NumberFormat(numberLocale(), { maximumFractionDigits: 2 }).format(roundTo(item.pitch_deg, 2)) : "";
  return t(key, { n: nth(item.target?.wall), p });
}

/** Why an item cannot be checked. */
function reasonText(item: CheckItem): string {
  const key = `chk.reason.${item.reason ?? ""}`;
  const file = item.file ?? "";
  return has(key) ? t(key, { file }).replace(/\s{2,}/g, " ") : t("chk.status.cannot_check");
}

/**
 * The core's warning as the Results tab words it (`res.warn.*`), from a check item: the warning the item carries
 * (ERR-002), else rebuilt from its target (an answer from an older core).
 */
function asWarning(item: CheckItem): RoofWarning {
  if (item.warning && typeof item.warning === "object" && item.warning.kind === item.detail) return item.warning;
  const o = item.target?.object;
  return {
    kind: (item.detail ?? "") as RoofWarning["kind"],
    value: fin(item.actual) ? item.actual : 0,
    edges: item.target?.walls ?? [],
    dormer: o?.kind === "dormer" ? o.index : undefined,
    face: o?.kind === "manual_face" ? o.index : undefined,
    towers: o?.kind === "tower" ? [o.index] : undefined,
    item: o && !["dormer", "manual_face", "tower"].includes(o.kind) ? o.index : undefined,
  } as RoofWarning;
}

/** A building's name for a sentence: its own name, else its number. */
function buildingName(part: number | undefined, project: Project | null): string {
  const name = project?.parts?.[part ?? -1]?.name;
  return name && !isDefaultPartName(name) ? name : String(nth(part));
}

/**
 * The sentence of one row. `project` names the buildings and problems, when
 * given. Any item shape is taken (an answer from an older or newer core):
 * missing fields give a plain sentence, never a raw code.
 */
export function itemText(raw: Partial<CheckItem>, project: Project | null = null): string {
  const item = { code: "", group: "calc", status: "cannot_check", ...raw } as CheckItem;
  const tg = item.target ?? {};
  switch (item.code) {
    case "calc_ok":
      return t("chk.item.calc_ok");
    case "calc_error":
      return t("chk.item.calc_error", { name: buildingName(tg.part, project) });
    case "calc_warning":
    case "calc_notice": {
      const s = has(`res.warn.${item.detail ?? ""}`) ? warningText(asWarning(item)) : "";
      return s && !s.includes("{") ? s : t(`chk.status.${item.status}`);
    }
    case "input_notice": {
      const key = `res.warn.${item.detail ?? ""}`;
      if (!has(key)) return t("chk.status.ok");
      // As the Results tab (`plausible.ts` `inputWarnings`): wall and break from 1.
      const k = Number.isInteger(item.break) && (item.break as number) >= 0 ? (item.break as number) + 1 : "";
      // A hand-drawn line's notice is numbered by the line, not a wall (toolbar check U9).
      const n = item.detail === "unusual_line_length" ? nth(tg.object?.index) : nth(tg.wall);
      return t(key, { n, k, v: fin(item.actual) ? num(item.actual) : "" }).replace(/\s{2,}/g, " ");
    }
    case "model_problem": {
      const kind = tg.object?.kind;
      const p: Problem = {
        item: (tg.object ? (kind === "opening" ? "opening" : kind) : "part") as Problem["item"],
        index: tg.object ? tg.object.index : (tg.part ?? 0),
        edge: tg.wall,
        code: item.detail ?? "",
      } as Problem;
      if (!has(`prob.${p.code}`)) return t("chk.status.warning");
      return describeProblem(p, project ?? ({ parts: [] } as unknown as Project));
    }
    case "not_calculated": {
      // Why, in the words the app uses for the core's error code (ERR-003);
      // the row shows the code itself beside it.
      const why = item.detail && has(`err.${item.detail}`) ? ` ${t(`err.${item.detail}`)}` : "";
      return `${reasonText({ ...item, reason: "not_calculated" })}${why}`;
    }
    case "outline_on_drawing":
      if (item.status === "cannot_check") return reasonText(item);
      return t("chk.item.outline_on_drawing", { n: nth(tg.wall), v: pct(item.actual) });
    case "roof_lines_on_drawing":
      if (item.status === "cannot_check") return reasonText(item);
      return t("chk.item.roof_lines_on_drawing", { kind: kindName(item.detail), v: pct(item.actual), below: item.below ?? 0, lines: item.lines ?? 0 });
    case "roof_line_on_drawing":
      return t("chk.item.roof_line_on_drawing", { kind: kindName(item.detail), len: fin(item.length) ? num(item.length) : "", v: pct(item.actual) });
    case "evidence_reading": {
      if (item.status === "cannot_check" || !fin(item.expected) || !fin(item.actual) || !fin(item.difference)) return `${what(item)}: ${reasonText(item)}`;
      return t("chk.item.evidence_reading", {
        what: what(item),
        e: value(item.expected, item.unit),
        a: value(item.actual, item.unit),
        d: signed(item.difference, item.unit),
      });
    }
    case "evidence_missing":
      return t("chk.item.evidence_missing");
    case "sheet_not_attached":
      return t("chk.item.sheet_not_attached", { file: item.file ?? "" });
    case "job_data_missing":
      return t("chk.item.job_data_missing");
    case "notes_empty":
      return t("chk.item.notes_empty");
    default:
      return item.status === "cannot_check" ? reasonText(item) : t(`chk.status.${item.status}`);
  }
}

/**
 * What the check reads of a job: the calculation's input, the whole
 * evidence (every reading and sheet field), the notes and the job's
 * number, customer and address. Not the name, the status or the stored
 * result, which the check does not read.
 */
function checked(p: Project): string {
  const { name: _n, notes, job, result_snapshot: _r, evidence, ...input } = p;
  return JSON.stringify([input, evidence ?? null, notes ?? "", job?.number ?? "", job?.customer ?? "", job?.address ?? ""]);
}

/**
 * Which of the evidence's sheets are attached to the job, as the check reads it (names composed, NFC, as the core
 * compares them): the other input of the check besides the project (ERR-001). A file the evidence does not name
 * does not count.
 */
export function attachedSheets(p: Project | null, files: Attachment[]): string {
  const names = new Set(files.map((f) => String(f?.name ?? "").normalize("NFC")));
  const sheets = Array.isArray(p?.evidence?.sheets) ? p.evidence.sheets : [];
  return JSON.stringify(sheets.map((s) => names.has(String(s?.file ?? "").normalize("NFC"))));
}

/**
 * Whether `now` differs from the project the check `ranWith` (null: no check yet) in what the check reads; with
 * `filesRan` / `filesNow` ({@link attachedSheets} when the check ran and now; null when a listing failed) also
 * whether a drawing of the evidence was attached or removed since.
 */
export function isStale(ranWith: Project | null, now: Project | null, filesRan: string | null = null, filesNow: string | null = null): boolean {
  if (!ranWith || !now) return false;
  if (checked(ranWith) !== checked(now)) return true;
  return filesRan !== null && filesNow !== null && filesRan !== filesNow;
}
