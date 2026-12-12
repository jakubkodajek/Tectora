// "Delete building" asks what goes with the building, then the core deletes
// it as the job is at that moment. An outside save (an AI over MCP) while
// the question is open can put objects onto the building: the delete must
// then not remove more than the question named (review ERR-003). These
// helpers say what a question named and whether the core's answer removes
// the same; the editor asks again when it does not.
import type { PartRemoval } from "./api";
import { deletePartQuestion, towerNames } from "./errors";
import { t } from "./i18n.svelte";
import type { Project } from "./types";

/** What a Delete building question names: the counts of each kind and the towers by name. */
export interface Named {
  dormers: number;
  windows: number;
  chimneys: number;
  roof_openings: number;
  towers: string;
}

/** What the question for removal `r` names, with the towers named as in `project` (the job the indices are of). */
export function named(r: PartRemoval, project?: Pick<Project, "towers"> | null): Named {
  return {
    dormers: r.dormers.length,
    windows: r.windows.length,
    chimneys: r.chimneys.length,
    roof_openings: r.roof_openings.length,
    towers: towerNames(r.towers, project),
  };
}

/** The removal the core answered names what the question named: the same counts of each kind and the same towers. */
export function sameNamed(asked: Named, now: Named): boolean {
  return asked.dormers === now.dormers && asked.windows === now.windows && asked.chimneys === now.chimneys && asked.roof_openings === now.roof_openings && asked.towers === now.towers;
}

/** The whole question: `deletePartQuestion`'s, with a note under it when the objects were judged by the plan (a job too complex to calculate). */
export function deleteQuestion(name: string, r: PartRemoval, byPlan: boolean, project?: Pick<Project, "towers"> | null): string {
  const q = deletePartQuestion(name, r, project);
  return byPlan ? `${q}\n\n${t("editor.objectsByPlan")}` : q;
}
