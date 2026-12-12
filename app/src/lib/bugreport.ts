// Helpers of the bug report (crates/tectora-core/src/bugreport.rs): the
// request the core takes, the size caps the core enforces (so a report is
// never refused for a picture), and the plan as a standalone SVG file.
import { fileSize } from "./format";
import { t } from "./i18n.svelte";
import { actorName } from "./live.svelte";
import { recentActions, recentNotices } from "./reportlog";

export const MAX_DESCRIPTION = 5000;
/** The core's cap for the 3D picture, bytes. */
export const MAX_PNG = 8 * 1024 * 1024;
/** Longest side of a picture that had to be scaled down, px. */
export const PNG_SIDE = 2000;
/** Most elements of the plan the standalone SVG is built from. */
export const MAX_PLAN_NODES = 6000;

export interface Include {
  job: boolean;
  customer: boolean;
  files: boolean;
  history: boolean;
  snapshot: boolean;
  log: boolean;
}

export interface UiState {
  locale: string;
  theme: string;
  screen: string;
  layout: string;
  window: number[];
  webgl: boolean;
}

/** A part of the report the UI could not take, with a reason code of the core (`bugreport::REASONS`). */
export interface LeftOut {
  part: string;
  reason: string;
}

export interface ReportInput {
  description: string;
  jobId: string | null;
  include: Include;
  planSvg: string | null;
  modelPng: Uint8Array | null;
  editorProject: string | null;
  ui: UiState;
  /** What the UI could not picture (the core copies only the plan and the 3D picture). */
  leftOut?: LeftOut[];
  /** The optional name of the reporter, remembered on this computer. */
  reporterName?: string;
}

/** The request of the core's `bugreport::Request`. */
export interface ReportRequest {
  description: string;
  job_id: string | null;
  include: Include;
  source: "app";
  reporter: string;
  local_stamp: string;
  client: { ui: UiState; actions: unknown[]; notices: unknown[]; left_out: LeftOut[]; user_name?: string };
  editor_project: string | null;
  plan_svg: string | null;
  model_png: number[] | null;
}

const two = (n: number) => String(n).padStart(2, "0");

/** `YYYYMMDD-HHMMSS` in the user's local time, for the file name. */
export function reportStamp(d: Date = new Date()): string {
  return `${d.getFullYear()}${two(d.getMonth() + 1)}${two(d.getDate())}-${two(d.getHours())}${two(d.getMinutes())}${two(d.getSeconds())}`;
}

export function buildRequest(i: ReportInput): ReportRequest {
  const hasJob = !!i.jobId;
  const include: Include = {
    job: hasJob && i.include.job,
    customer: hasJob && i.include.customer,
    files: hasJob && i.include.files,
    history: hasJob && i.include.history,
    snapshot: i.include.snapshot,
    log: i.include.log,
  };
  return {
    description: i.description.length > MAX_DESCRIPTION ? i.description.slice(0, MAX_DESCRIPTION) : i.description,
    job_id: hasJob ? i.jobId : null,
    include,
    source: "app",
    reporter: "user",
    local_stamp: reportStamp(),
    // Steps and notices are part of the technical record.
    client: {
      ui: i.ui,
      actions: include.log ? recentActions() : [],
      notices: include.log ? recentNotices() : [],
      left_out: include.snapshot ? (i.leftOut ?? []) : [],
      ...(cleanReporterName(i.reporterName ?? "") ? { user_name: cleanReporterName(i.reporterName ?? "") } : {}),
    },
    editor_project: hasJob && include.job ? i.editorProject : null,
    plan_svg: include.snapshot ? i.planSvg : null,
    model_png: include.snapshot && i.modelPng ? Array.from(i.modelPng) : null,
  };
}

/**
 * A picture within the core's cap: as it is when it fits, else scaled down
 * by `rescale` (at most [`PNG_SIDE`] px on the long side), else dropped.
 */
export async function fitPng(
  png: Uint8Array,
  rescale: (maxSide: number) => Promise<Uint8Array | null>,
): Promise<Uint8Array | null> {
  if (png.length <= MAX_PNG) return png;
  try {
    const smaller = await rescale(PNG_SIDE);
    return smaller && smaller.length <= MAX_PNG ? smaller : null;
  } catch {
    return null;
  }
}

/** A PNG scaled to at most `maxSide` px on its long side, through a canvas. */
export async function rescalePng(png: Uint8Array, maxSide: number): Promise<Uint8Array | null> {
  const bitmap = await createImageBitmap(new Blob([png as BlobPart], { type: "image/png" }));
  const k = Math.min(1, maxSide / Math.max(bitmap.width, bitmap.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bitmap.width * k));
  canvas.height = Math.max(1, Math.round(bitmap.height * k));
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((res) => canvas.toBlob(res, "image/png"));
  return blob ? new Uint8Array(await blob.arrayBuffer()) : null;
}

/**
 * The plan as a file that opens on its own: `xmlns` present and every
 * `var(--token)` replaced by the value `resolve` gives (else the variable's
 * own fallback, else `none`).
 */
export function standalonePlanSvg(svg: string, resolve: (name: string) => string): string {
  let out = svg.replace(/var\(\s*(--[\w-]+)\s*(?:,\s*([^()]*(?:\([^()]*\)[^()]*)*))?\)/g, (_m, name: string, fallback?: string) => {
    const v = resolve(name).trim();
    return v || (fallback ?? "").trim() || "none";
  });
  if (!/^\s*<svg[^>]*\sxmlns=/.test(out)) out = out.replace(/^\s*<svg/, '<svg xmlns="http://www.w3.org/2000/svg"');
  return out.trimStart();
}

const INLINED = [
  "fill",
  "fill-opacity",
  "stroke",
  "stroke-width",
  "stroke-opacity",
  "stroke-dasharray",
  "stroke-linecap",
  "stroke-linejoin",
  "opacity",
  "font-family",
  "font-size",
  "font-weight",
  "text-anchor",
  "visibility",
  "display",
] as const;

/**
 * The plan view's SVG as the user sees it, as a standalone file: the
 * computed look of every element is written into its `style`, theme
 * variables are resolved. Null when the plan has more than
 * [`MAX_PLAN_NODES`] elements (the core's own preview is in the report
 * anyway).
 */
export function serializePlan(svg: SVGSVGElement): string | null {
  const from = [svg, ...svg.querySelectorAll("*")];
  if (from.length > MAX_PLAN_NODES) return null;
  const copy = svg.cloneNode(true) as SVGSVGElement;
  const to = [copy, ...copy.querySelectorAll("*")];
  from.forEach((el, i) => {
    const cs = getComputedStyle(el);
    const style = INLINED.map((p) => `${p}:${cs.getPropertyValue(p)}`).join(";");
    to[i]?.setAttribute("style", style);
  });
  const box = svg.getBoundingClientRect();
  if (!copy.getAttribute("viewBox") && box.width > 0) copy.setAttribute("viewBox", `0 0 ${Math.round(box.width)} ${Math.round(box.height)}`);
  const root = getComputedStyle(document.documentElement);
  return standalonePlanSvg(copy.outerHTML, (name) => root.getPropertyValue(name));
}

const PARTS = ["files", "history", "log", "plan", "model", "preview", "editor_project", "job"];
const REASONS = ["too_large", "too_many", "unreadable", "unavailable", "invalid", "failed", "timeout", "too_many_nodes", "no_webgl"];

/**
 * A line for what the report left out, in the user's language: the part and
 * why. An entry of an older core (a plain string) gives the part it names;
 * an unknown reason gives the part alone.
 */
export function leftOutText(e: LeftOut | string): string {
  if (typeof e === "string") {
    const part = PARTS.find((p) => e.includes(p)) ?? "job";
    return `${t(`report.part.${part}`)}: ${t("report.left.failed")}`;
  }
  const part = PARTS.includes(e.part) ? t(`report.part.${e.part}`) : e.part;
  return REASONS.includes(e.reason) ? `${part}: ${t(`report.left.${e.reason}`)}` : part;
}


// ------------------------------------------------------------ sending

/** What the core returns for a finished report (`ReportResult` in the app). */
export interface ReportResult {
  /**
   * `sending` (queued, being sent in the background: the dialog does not
   * wait for the network, ERR-2101), `sent`, `waiting` (could not go now,
   * sent later by itself), `failed` (refused for good), `local` (this build
   * cannot send), `saved` (Save as) or `gone` (no longer in the queue and
   * not in the sent log: never told as sent, ERR-003 of review 2026-12-12).
   */
  state: "sending" | "sent" | "waiting" | "failed" | "local" | "saved" | "gone";
  /** The code of the refusal when `state` is `failed`. */
  last_error?: string;
  file_name: string;
  size: number;
  left_out: LeftOut[];
  issue_url?: string;
  path?: string;
}

export interface ToastPlan {
  kind: "info" | "warning" | "error";
  title: string;
  message: string;
  closeDialog: boolean;
  clearDraft: boolean;
  /** Save as: the file the toast offers to show in its folder. */
  showPath?: string;
}

/** What to tell the user about a finished report. No issue link ever: colleagues have no access to it. */
export function reportToast(r: ReportResult): ToastPlan {
  const left = r.left_out.length ? t("report.leftOut", { what: r.left_out.map(leftOutText).join(", ") }) : "";
  if (r.state === "saved") {
    return {
      kind: "info",
      title: t("report.done"),
      message: [r.file_name, t("report.passOn"), left].filter(Boolean).join("\n"),
      closeDialog: true,
      clearDraft: true,
      showPath: r.path,
    };
  }
  if (r.state === "failed") {
    const code = r.last_error ?? "";
    const why = code && KNOWN_ERRORS.includes(code) ? `${t(`report.err.${code}`)} (${code})` : code;
    return {
      kind: "error",
      title: t("report.failed"),
      message: [why, t("report.failedHint", { saveAs: t("report.saveAs") }), left].filter(Boolean).join("\n"),
      closeDialog: true,
      clearDraft: true,
    };
  }
  if (r.state === "gone") {
    // Left the queue without a line in the sent log (removed from outside,
    // a folder that dropped): no thanks, and what to do (ERR-003).
    return { kind: "warning", title: t("report.gone"), message: [t("report.goneHint"), left].filter(Boolean).join("\n"), closeDialog: true, clearDraft: false };
  }
  if (r.state === "waiting") {
    // Not sent: told apart from a sent report at a glance, with the reason when a try gave one.
    const code = r.last_error ?? "";
    const why = code && KNOWN_ERRORS.includes(code) ? `${t(`report.err.${code}`)} (${code})` : code;
    return { kind: "warning", title: t("report.queued"), message: [why, left].filter(Boolean).join("\n"), closeDialog: true, clearDraft: true };
  }
  const title = r.state === "sent" ? t("report.sent") : r.state === "sending" ? t("report.sendingBackground") : t("report.sendOff");
  return { kind: "info", title, message: left, closeDialog: true, clearDraft: true };
}

/** "4,2 MB · 8 s": how big a report is and, once it went, how long it took; empty when nothing is known. */
export function sendFacts(size: number | undefined, elapsedMs?: number): string {
  const parts: string[] = [];
  if (typeof size === "number" && Number.isFinite(size) && size > 0) parts.push(fileSize(size));
  if (typeof elapsedMs === "number" && Number.isFinite(elapsedMs) && elapsedMs >= 0) parts.push(`${Math.max(1, Math.round(elapsedMs / 1000))} s`);
  return parts.join(" · ");
}

/**
 * The toast while a report the dialog handed over is on its way: it stays,
 * with a running line, until the outcome replaces it (reportqueue.ts).
 */
export function sendingToast(p: PendingReport): { kind: "info"; title: string; message: string; key: string; sticky: true; progress: true } {
  const left = p.left_out.length ? t("report.leftOut", { what: p.left_out.map(leftOutText).join(", ") }) : "";
  return {
    kind: "info",
    title: t("report.sending"),
    message: [sendFacts(p.size), t("report.sendingBackground"), left].filter(Boolean).join("\n"),
    key: `report:${p.file_name}`,
    sticky: true,
    progress: true,
  };
}

/** What a failed report asks of the dialog: it stays and keeps the text; `hint` is an extra line for codes that need one. */
export function reportFailure(code: string): { closeDialog: false; clearDraft: false; hint: string | null } {
  const hint = code === "too_large" ? t("report.tooLargeHint") : code === "outbox_full" ? t("report.err.outbox_full") : null;
  return { closeDialog: false, clearDraft: false, hint };
}

/** The dialog's buttons: Send first when this build can send, else Save as alone. */
export function dialogLayout(sendable: boolean): { infoKey: string; primary: "send" | "saveAs"; secondary: "saveAs" | null } {
  return sendable
    ? { infoKey: "report.sendInfo", primary: "send", secondary: "saveAs" }
    : { infoKey: "report.sendOff", primary: "saveAs", secondary: null };
}

export const MAX_REPORTER_NAME = 80;
const NAME_KEY = "tectora.reporterName";

/** Control and bidi characters removed, trimmed, cut at [`MAX_REPORTER_NAME`]. */
export function cleanReporterName(name: string): string {
  // eslint-disable-next-line no-control-regex
  const kept = name.replace(/[\u0000-\u001F\u007F-\u009F\u200B-\u200F\u2028-\u202E\u2060-\u206F\uFEFF]/g, "");
  return Array.from(kept.trim()).slice(0, MAX_REPORTER_NAME).join("").trim();
}

interface NameStorage {
  getItem(k: string): string | null;
  setItem(k: string, v: string): void;
  removeItem(k: string): void;
}

/** The name remembered on this computer; empty when none or when the storage fails. */
export function loadReporterName(storage: NameStorage): string {
  try {
    return cleanReporterName(storage.getItem(NAME_KEY) ?? "");
  } catch {
    return "";
  }
}

export function saveReporterName(storage: NameStorage, name: string): void {
  try {
    const n = cleanReporterName(name);
    if (n) storage.setItem(NAME_KEY, n);
    else storage.removeItem(NAME_KEY);
  } catch {
    // A storage that refuses: the name is simply not remembered.
  }
}

/** A queued report as the outbox list gets it. */
export interface OutboxEntry {
  file_name: string;
  /** `waiting`, `failed`, `local` or `held` (an AI prepared it; it waits for the colleague's Send). */
  state: string;
  /** `app` or `mcp`. */
  source?: string;
  /** `user`, or the AI client's name. */
  reporter?: string;
  created_ms: number;
  job_id: string | null;
  job_name?: string | null;
  last_error: string | null;
  size?: number;
  /** The start of the report's description on one line (120 characters, ending in "…" when cut; from the core). */
  description?: string;
  /** A held report's whole description (lines kept, at most 5000 characters), to expand before its Send (r24 ARCH-2302). */
  full_description?: string;
  /** The parts the report holds (`job`, `customer`, `files`, `history`, `snapshot`, `log`). */
  includes?: string[];
  /** How many attached drawings are inside. */
  drawings?: number;
  /** Its upload runs right now (a live claim in the core: this window, the background drain, another window or the MCP server). */
  sending?: boolean;
}

export const KNOWN_ERRORS = ["offline", "rate_limited", "bad_key", "server", "outbox_full", "relay_auth", "bad_answer", "bad_request", "too_large", "io", "unreadable", "busy"];

/**
 * What Send now (or, with `one`, one row's Send) tells: how many went, and
 * why the others did not. "Nothing was sent ... discard it" only when
 * nothing went and nothing else explains it (ERR-2201, ERR-2203).
 */
export function sendNowToast(
  r: { sent: number; waiting: number; failed: number; last_error?: string; not_started?: number; not_tried?: number },
  opts: { one?: boolean } = {},
): ToastPlan {
  const parts: string[] = [];
  if (r.sent > 0) parts.push(opts.one ? t("report.sent") : t("report.outbox.sentNow", { count: r.sent }));
  const whole = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? Math.min(Math.max(0, Math.floor(v)), 99999) : 0);
  // The run's time did not reach them: no failure. The ones the background
  // drain sends by itself go within seconds (report-send-fixes, BUG-1); the
  // others (refused, kept here only, waiting out a wait) only with the next
  // Send now (ARCH-001 of review 2026-12-12).
  const later = whole(r.not_started);
  const untried = whole(r.not_tried);
  if (later > 0) parts.push(t("report.outbox.notStarted", { count: later }));
  if (untried > 0) parts.push(t("report.outbox.notTried", { count: untried }));
  const code = r.last_error ?? "";
  if (code === "busy") {
    // Another send has the report right now: no failure, it goes with that
    // send; a neutral note, never "could not be sent" (UI-301).
    if (parts.length === 0) parts.push(t("report.sending"));
    parts.push(t("report.err.busy"));
  } else if (code) {
    parts.push(t(opts.one ? "report.outbox.sendOneFailed" : "report.outbox.sendNowFailed", { code }));
    if (KNOWN_ERRORS.includes(code)) parts.push(t(`report.err.${code}`));
    // A damaged report can only be saved or discarded (ERR-2102).
    if (code === "unreadable" && r.sent === 0) parts.push(t("report.sendNow.none"));
  } else if (r.sent === 0 && later === 0 && untried === 0) {
    // Nothing went and no reason was given: never a bare "(?)" (ERR-2102).
    parts.push(t("report.sendNow.none"));
  }
  return {
    kind: r.sent === 0 && code !== "busy" && (code !== "" || later + untried === 0) ? "error" : "info",
    title: parts[0],
    message: parts.slice(1).join("\n"),
    closeDialog: false,
    clearDraft: false,
  };
}

/** What a report holds, for the colleague before a held report's Send (ARCH-2204); null for a row without the list (older app). */
function includesText(e: OutboxEntry): string | null {
  if (!Array.isArray(e.includes)) return null;
  const has = (k: string) => e.includes!.includes(k);
  const parts: string[] = [];
  if (has("job")) parts.push(t("report.outbox.inc.job"));
  if (has("job") && has("customer")) parts.push(t("report.outbox.inc.customer"));
  const n = typeof e.drawings === "number" && Number.isFinite(e.drawings) ? Math.max(0, Math.floor(e.drawings)) : 0;
  if (n > 0) parts.push(t("report.outbox.inc.files", { count: n }));
  return t("report.outbox.includes", { parts: parts.length ? parts.join(", ") : t("report.outbox.inc.none") });
}

/**
 * The texts of one row of the outbox list. `sendable: false` (a build that
 * cannot send): a held report is "kept here", to be saved as a file
 * (UX-2208).
 */
export function outboxRowText(
  e: OutboxEntry,
  opts: { sendable?: boolean | null } = {},
): {
  job: string;
  state: string;
  error: { code: string; text: string | null } | null;
  /** "by Claude" for a report an AI prepared, else null. */
  madeBy: string | null;
  /** The description's start, quoted like an AI's summary; null when empty. */
  description: string | null;
  /**
   * A held report's whole description, quoted, when the row shows only its
   * start: the colleague can read all of it before the row's Send (owner
   * decision 6 of audit r24, ARCH-2302); else null.
   */
  full: string | null;
  /** "Contains: the job, …"; null when the app did not say. */
  includes: string | null;
  /** The hint under a held row, else null. */
  hint: string | null;
  /** Its upload runs right now: the row shows "being sent" with a running line. */
  sending: boolean;
} {
  const sending = e.sending === true;
  const local = opts.sendable === false && e.state === "held";
  const state = sending
    ? t("report.state.sending")
    : local
      ? t("report.state.heldLocal")
      : ["waiting", "failed", "local", "held"].includes(e.state)
        ? t(`report.state.${e.state}`)
        : e.state;
  // The code of an earlier try is no reason while the report is on its way.
  const code = sending ? null : e.last_error;
  const ai = e.source === "mcp" || e.state === "held";
  const description = typeof e.description === "string" && e.description.trim() ? t("ai.quoted", { s: e.description.trim() }) : null;
  const whole = e.state === "held" && typeof e.full_description === "string" ? e.full_description.trim() : "";
  const full = whole && whole !== (e.description ?? "").trim() ? t("ai.quoted", { s: whole }) : null;
  return {
    job: e.job_name || e.job_id || t("report.outbox.noJob"),
    state,
    error: code ? { code, text: KNOWN_ERRORS.includes(code) ? t(`report.err.${code}`) : null } : null,
    madeBy: ai ? t("report.outbox.madeBy", { client: actorName(cleanReporterName(e.reporter ?? "")) }) : null,
    description,
    full,
    includes: includesText(e),
    hint: e.state === "held" ? t(local ? "report.outbox.heldHintLocal" : "report.outbox.heldHint") : null,
    sending,
  };
}

/**
 * Whether the top-bar button shows its running line: a report the dialog
 * handed over is on its way, or any queued report is being uploaded right
 * now (by the background drain, Send now, another window or the MCP
 * server).
 */
export function reportSending(pending: PendingReport[], queue: OutboxEntry[]): boolean {
  return pending.length > 0 || queue.some((r) => r.sending === true);
}

/** Whether Send now has anything it can try: a damaged report can only be saved or discarded. */
export function sendableRows(rows: OutboxEntry[]): number {
  return rows.filter((r) => !(r.state === "failed" && r.last_error === "unreadable")).length;
}

/**
 * The reports Send now sends: the colleague's own; an AI's held report only
 * by its row's Send (owner decision 4, round 23); one being uploaded right
 * now is already on its way (UI-301).
 */
export function sendNowRows(rows: OutboxEntry[]): number {
  return sendableRows(rows.filter((r) => r.state !== "held" && r.sending !== true));
}

/** The reports an AI prepared that still wait for the colleague, for "Discard the AI's reports". */
export function heldByAi(rows: OutboxEntry[]): OutboxEntry[] {
  return rows.filter((r) => r.state === "held");
}

/** A report the dialog queued for the background send, until its outcome is told. */
export interface PendingReport {
  file_name: string;
  left_out: LeftOut[];
  /** The report's size, bytes. */
  size?: number;
  /** When it was handed over (Date.now()), to tell how long the send took. */
  started_ms?: number;
}

/**
 * What became of the reports the dialog handed to the background send,
 * read from the queue the app lists and the names in its sent log: sent
 * only when the sent log has it; gone from the queue without that proof is
 * `gone`, never sent (ERR-003 of review 2026-12-12); failed for good; or
 * tried (or parked behind another's failure) and waiting again with the
 * reason. The others, and any whose row is being sent right now, are
 * still on their way (ERR-2101).
 */
export function settleReports(pending: PendingReport[], queue: OutboxEntry[], sent: readonly string[]): { done: ReportResult[]; still: PendingReport[] } {
  const done: ReportResult[] = [];
  const still: PendingReport[] = [];
  for (const p of pending) {
    const row = queue.find((r) => r.file_name === p.file_name);
    const base = { file_name: p.file_name, size: row?.size ?? p.size ?? 0, left_out: p.left_out };
    if (!row) done.push({ ...base, state: sent.includes(p.file_name) ? "sent" : "gone" });
    // On its way right now: an earlier try's code is no outcome yet.
    else if (row.sending === true) still.push(p);
    else if (row.state === "failed") done.push({ ...base, state: "failed", last_error: row.last_error ?? undefined });
    else if (row.state === "waiting" && row.last_error) done.push({ ...base, state: "waiting", last_error: row.last_error });
    else still.push(p);
  }
  return { done, still };
}
