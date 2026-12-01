// Objects that an edit would put off the roof, into a tower's shaft or under
// a tower (the core's rule, edit::onroof): the check, its wording and its
// notices.
import { api } from "../core/api";
import { offRoofReason, toAppError, transformRefusal } from "../core/errors";
import type { Project } from "../core/types";
import { t } from "../i18n/index.svelte";
import { notify, notifyRefusal } from "../state/notify.svelte";

export type OffRoof = { kind: "window" | "chimney" | "roof_opening" | "dormer"; index: number; off_area: number; tower?: number; by_tower?: boolean };
/** Says in the user's language that `off` would lie off the roof, a dormer in a tower's shaft, or a tower over an object (core edit::onroof). */
export function notifyOffRoof(off: OffRoof) {
  // Titled like the dialogs: a dormer beside a tower is on the roof (r23 UX-2204).
  const title = off.by_tower ? t("tower.overObject.title") : off.kind === "dormer" ? t("dormer.refusedTitle") : t("opening.offRoof.title");
  notify({ kind: "error", code: off.by_tower ? "tower_over_object" : "object_off_roof", title, message: offRoofText(off) });
}
/** Why `off` was refused, in the user's language. */
export function offRoofText(off: OffRoof): string {
  return offRoofReason(off);
}
/**
 * The window, chimney or opening that the edit from `before` to `next`
 * puts (partly) off the roof, or null (Jakub 2026-11-28: objects stay on
 * the roof; the core's rule, as every save and MCP write checks it). A
 * check that fails lets the edit through: the save checks again and says
 * why it refused.
 */
export async function offRoof(before: Project, next: Project): Promise<OffRoof | null> {
  try {
    return await api.objectOffRoof(before, next);
  } catch {
    return null;
  }
}
/** Where the windows, chimneys and openings of `p` lie (and its dormers beside towers): an edit that leaves it as it was needs no off-roof check. */
// Dormers too where the job has towers: a dormer must not run into a shaft (r22 UX-2102).
// Towers' shafts too where the job has objects: a tower must not stand over one (r23 UX-2201).
export const objectPlan = (p: Project) => {
  const objects = !!(p.windows?.length || p.chimneys.length || p.roof_openings?.length || p.dormers.length);
  const shafts = objects ? (p.towers ?? []).map((w) => [w.center, w.rotation_deg ?? 0, w.shape, w.width, w.depth ?? null, w.sides ?? null, w.corner_radius ?? 0]) : [];
  return JSON.stringify([p.windows ?? [], p.chimneys.map((c) => c.corners), (p.roof_openings ?? []).map((c) => c.corners), p.towers?.length ? p.dormers : [], shafts]);
};
/** Throws `{ offRoof }` when `next` puts an object off the roof, a dormer into a shaft or a tower over an object that `before` did not (core edit::onroof). */
export async function refuseOffRoof(before: Project, next: Project) {
  if (objectPlan(next) === objectPlan(before)) return;
  const off = await offRoof(before, next);
  if (off) throw { offRoof: off };
}

/** Why a move, turn or copy of a building was refused, in the user's language; null for another failure. */
export function transformWhy(e: unknown): { text: string; detail: string | null } | null {
  const off = (e as { offRoof?: OffRoof } | null)?.offRoof;
  if (off) return { text: offRoofText(off), detail: null };
  return transformRefusal(e);
}

/** A refused move, turn or copy as a toast titled as one (the drag and Duplicate have no dialog); false for another failure. */
export function notifyTransformRefusal(e: unknown): boolean {
  const off = (e as { offRoof?: OffRoof } | null)?.offRoof;
  if (off) {
    notifyOffRoof(off);
    return true;
  }
  if (notifyRefusal(e, "transform")) return true;
  const why = transformRefusal(e);
  if (!why) return false;
  const err = toAppError(e);
  notify({ kind: "error", code: err.code, title: t("refuse.title.transform"), message: why.text, detail: err.detail });
  return true;
}
