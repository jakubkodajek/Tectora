// App-wide notifications (toasts). Errors stay until closed or for a while
// longer than info messages, repeat errors are merged, and every error
// keeps its original text under "Details".

import { describeError, describeRefusal, type Action, type RefusedAction } from "./errors";
import { t } from "./i18n.svelte";
import type { Project } from "./types";

import { logNotice } from "./reportlog";

export interface Toast {
  id: number;
  kind: "info" | "warning" | "error";
  /** Machine code shown small (e.g. permission_denied). */
  code?: string;
  title: string;
  message?: string;
  detail?: string;
  /** How many times the same message came in. */
  count: number;
  /** One button that does what the message offers (e.g. "Open"); the toast closes after it. */
  action?: { label: string; run: () => unknown };
  /**
   * What the toast is about when its text may repeat for another thing
   * (the trash entry of a deleted job): toasts merge only with the same
   * key, so each keeps its own action (audit 2026-11-23 ERR-1403).
   */
  key?: string;
  /**
   * Stays until closed or taken away by the code that raised it, with no
   * timer: a notice about something still to happen (another program's
   * file the next save replaces, audit 2026-11-23 UX-1504).
   */
  sticky?: boolean;
  /**
   * Something is still on its way (a bug report being sent): a thin
   * running line under the text, until the code that raised the toast
   * takes it away. Use with `sticky`.
   */
  progress?: boolean;
}

export const toasts = $state<Toast[]>([]);

const timers = new Map<number, ReturnType<typeof setTimeout>>();
let next = 1;
const MAX = 4;
const LIFETIME = { info: 4000, warning: 9000, error: 12000 };

function schedule(id: number, kind: Toast["kind"]) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  if (toasts.find((t) => t.id === id)?.sticky) return;
  timers.set(
    id,
    setTimeout(() => dismiss(id), LIFETIME[kind]),
  );
}

export function dismiss(id: number) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

/** Takes away every toast about `key` (a progress toast whose outcome came). */
export function dismissKey(key: string) {
  for (const toast of toasts.filter((x) => x.key === key)) dismiss(toast.id);
}

/** Keeps a toast open while the pointer is over it. */
export function hold(id: number, on: boolean) {
  const toast = toasts.find((t) => t.id === id);
  if (!toast) return;
  if (on) {
    clearTimeout(timers.get(id));
    timers.delete(id);
  } else {
    schedule(id, toast.kind);
  }
}

export function notify(t: Omit<Toast, "id" | "count">): number {
  const same = toasts.find((x) => x.kind === t.kind && x.title === t.title && x.message === t.message && x.key === t.key);
  if (same) {
    same.count += 1;
    same.detail = t.detail ?? same.detail;
    same.action = t.action ?? same.action;
    schedule(same.id, same.kind);
    return same.id;
  }
  const id = next++;
  logNotice({ kind: t.kind, code: t.code, title: t.title, detail: t.detail ?? t.message });
  toasts.push({ ...t, id, count: 1 });
  while (toasts.length > MAX) dismiss(toasts[0].id);
  schedule(id, t.kind);
  return id;
}

export const info = (title: string) => notify({ kind: "info", title });

/**
 * Shows a translated error for anything thrown by `action`. `job`: the
 * job's name, put in the title (a notice that may outlive its editor).
 */
export function notifyError(e: unknown, action?: Action, job?: string): number {
  const d = describeError(e, action);
  console.error(`[tectora] ${action ?? "error"}:`, e);
  return notify({
    // `busy`: another writer held the job, nothing was done (the action can be pressed again);
    // `busy_edits` / `busy_open` / `left_before_action`: the editor's own press gave up, nothing was done.
    kind: ["watcher", "settings_unreadable", "busy", "busy_edits", "busy_open", "left_before_action"].includes(d.code) ? "warning" : "error",
    code: d.code,
    title: job ? t("err.ofJob", { name: job, title: d.title }) : d.title,
    message: d.message,
    detail: d.detail,
  });
}

/** The key of the lasting notice about a damaged settings file. */
const SETTINGS_DAMAGED = "settings_unreadable";

/**
 * A damaged settings file (at start or while the app runs, ERR-401): a
 * lasting warning with its own title and a button to Settings, which shows
 * the folder in use and where the file goes (UX-302); it stays until
 * Settings is opened or the file reads again (`settingsRepaired`).
 */
export function notifySettingsDamaged(e: unknown, openSettings: () => void): number {
  const d = describeError(e);
  return notify({
    kind: "warning",
    code: d.code,
    title: t("settings.damaged.title"),
    message: t("err.settings_unreadable"),
    detail: d.detail,
    sticky: true,
    key: SETTINGS_DAMAGED,
    action: { label: t("settings.damaged.open"), run: openSettings },
  });
}

/**
 * A settings write that failed (an AI's file or folder request answered):
 * a damaged file is the lasting notice of [`notifySettingsDamaged`], as
 * Settings and the start say it (review r4); anything else a settings error.
 */
export function notifySettingsError(e: unknown, openSettings: () => void): number {
  return describeError(e).code === "settings_unreadable" ? notifySettingsDamaged(e, openSettings) : notifyError(e, "settings");
}

/** Takes away the notice of `notifySettingsDamaged`: Settings was opened or the file reads again. */
export function settingsRepaired() {
  dismissKey(SETTINGS_DAMAGED);
}

/**
 * Shows a warning the core gave with its code (e.g. `result_dropped`):
 * the translated message under `title`, the original under "Details".
 * Not logged as an error: nothing failed.
 */
export function notifyWarning(e: unknown, title: string): number {
  const d = describeError(e);
  return notify({ kind: "warning", code: d.code, title, message: d.message, detail: d.detail });
}

/**
 * Shows a value the core refused as a refusal with the core's reason in the
 * user's language (not as a failed calculation, review ERR-003) and returns
 * that reason for the field; null when `e` is not a refusal.
 */
export function notifyRefusal(e: unknown, action: RefusedAction, project?: Pick<Project, "towers"> | null): string | null {
  const d = describeRefusal(e, action, project);
  if (!d) return null;
  notify({ kind: "error", code: d.code, title: d.title, message: d.message, detail: d.detail });
  return d.message;
}
