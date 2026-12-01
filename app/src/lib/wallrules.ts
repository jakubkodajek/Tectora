// The core's wall write rules as the app shows them (audit r25 design a):
// a write that would newly put a pitch break on a plain gable, a break or a
// half-hip below the eave, two breaks at one height or a break at or below
// the half-hip is refused, by the core (`edit::wallrules`), for the bar's
// "apply to all", the merge with an outside save and every save. The rule
// is the core's; this file only reads its answer and words it.

import { t } from "./i18n.svelte";
import { isDefaultPartName } from "./partname";
import type { Project } from "./types";

/** The wall a write refused and the rule it would break (core `WallRefusal`). */
export interface WallRefusal {
  owner: "part" | "dormer";
  index: number;
  edge: number;
  code: string;
}

/** The rule codes the core judges, with the key of their words in the app. */
const REASON = new Map<string, string>([
  ["break_on_gable", "wallrule.break_on_gable"],
  ["break_below_eave", "prob.break_below_eave"],
  ["break_duplicate", "prob.break_duplicate"],
  ["half_hip_below_eave", "prob.half_hip_below_eave"],
  ["break_below_half_hip", "wallrule.break_below_half_hip"],
]);

/** True for a rule code of the core's wall rules. */
export const isWallRule = (code: string) => REASON.has(code);

/**
 * Reads the core's refusal text (`edge 0: break_below_eave: …`,
 * `part 1, edge 2: …`, `dormer 0, edge 1: …`, also inside a longer
 * message), or null when the text is no wall-rule refusal.
 */
export function parseWallRefusal(text: string): WallRefusal | null {
  const m = /(?:(part|dormer) (\d+), )?edge (\d+): ([a-z_]+):/.exec(text);
  if (!m || !isWallRule(m[4])) return null;
  return { owner: m[1] === "dormer" ? "dormer" : "part", index: m[2] ? Number(m[2]) : 0, edge: Number(m[3]), code: m[4] };
}

/** An answer of the core's wall check (an object, the refusal text, or nothing) as a refusal or null. */
export function wallRefusalOf(answer: unknown): WallRefusal | null {
  if (answer == null) return null;
  if (typeof answer === "string") return parseWallRefusal(answer);
  if (answer instanceof Error) return parseWallRefusal(answer.message);
  const a = answer as Partial<WallRefusal> & { message?: unknown; detail?: unknown };
  if (typeof a.code === "string" && isWallRule(a.code) && Number.isInteger(a.edge)) {
    return { owner: a.owner === "dormer" ? "dormer" : "part", index: Number.isInteger(a.index) ? (a.index as number) : 0, edge: a.edge as number, code: a.code };
  }
  if (typeof a.detail === "string") return parseWallRefusal(a.detail);
  if (typeof a.message === "string") return parseWallRefusal(a.message);
  return null;
}

/** "Building 1, wall 2: a pitch break lies below the eave", in the user's language. */
export function wallRuleText(r: WallRefusal, project: Pick<Project, "parts"> | null): string {
  let where = t(r.owner === "dormer" ? "prob.item.dormer" : "prob.item.part", { n: r.index + 1 });
  if (r.owner === "part" && (project?.parts.length ?? 0) > 1) {
    const name = project?.parts[r.index]?.name;
    if (name && !isDefaultPartName(name)) where += ` „${name}“`;
  }
  where += `, ${t("prob.edge", { n: r.edge + 1 })}`;
  return `${where}: ${t(REASON.get(r.code) ?? "wallrule.other")}`;
}
