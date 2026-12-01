// What is drawn in a job.
import type { Project } from "../core/types";

/** Whether anything is drawn that Clear would remove. */
export function hasDrawing(p: Project | null): boolean {
  if (!p) return false;
  return [p.parts, p.dormers, p.chimneys, p.windows, p.roof_openings, p.manual_lines, p.manual_faces, p.towers].some((l) => (l?.length ?? 0) > 0);
}
