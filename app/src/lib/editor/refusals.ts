// Edits and saves the core refused: which refusals an Undo frees, the notice
// for an edit dropped during a core action, and why a merge with an outside
// save would be refused.
import { api } from "../core/api";
import { toAppError } from "../core/errors";
import type { Project } from "../core/types";
import { t } from "../i18n/index.svelte";
import { notify } from "../state/notify.svelte";
import { offRoof, offRoofText } from "./offroof";
import { wallRefusalOf, wallRuleText, type WallRefusal } from "./wallrules";

/**
 * A save the core refused for an edit's own sake (an object off the roof,
 * a tower over an object, a wall rule): Undo of that edit frees the save,
 * so the status bar offers it beside Try again (audit r25 ERR-2403).
 */
export function undoFrees(e: unknown): boolean {
  const err = toAppError(e);
  const text = `${err.code} ${err.detail ?? ""}`;
  return /\b(tower_over_object|object_off_roof|wall_rule)\b/.test(text) || wallRefusalOf(err) !== null || /would stand over/.test(text);
}
/** An edit that reached the job while Revert or the put-back was out was dropped (`CoreAction.foreign`): said once, neutrally. */
export function refusedDuringAction() {
  notify({ kind: "warning", title: t("editor.notMade"), message: t("editor.refusedDuringAction") });
}
/**
 * Why the job merged from the user's unsaved edits and an outside save
 * would be refused by the save (the core's object rule against the
 * outside version, `object_off_roof`, and its wall rules), in the user's
 * language; null when it may be adopted. A check that fails lets the
 * merge through: the save checks again (audit r25 ERR-2403).
 */
export async function mergeRefusal(outside: Project, merged: Project): Promise<string | null> {
  const [off, wall] = await Promise.all([offRoof(outside, merged), checkWalls(outside, merged)]);
  if (off) return offRoofText(off);
  if (wall) return `${wallRuleText(wall, merged)}.`;
  return null;
}
/** The core's wall rules for the edit from `before` to `next`: the wall it would newly break, or null; a failed check is null (the save checks again). */
export async function checkWalls(before: Project, next: Project): Promise<WallRefusal | null> {
  try {
    return wallRefusalOf(await api.checkWallRules(before, next));
  } catch (e) {
    return wallRefusalOf(e);
  }
}
/** Owner decision 5 of audit r25: the outside version was kept, the user's unsaved edit was not made. */
export function mergeNotMade(why: string) {
  notify({ kind: "warning", code: "merge_refused", title: t("merge.notMade.title"), message: t("merge.notMade.message", { reason: why }) });
}
