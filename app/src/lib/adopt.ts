// Taking over the job the core returns for an edit of the buildings and the
// things on them (Delete building, Replace, the transform dialog, a dragged
// building). The answer is the file format, which leaves an empty list out:
// a list the answer does not have is empty, never "keep the one we had"
// (review ERR-001: the job's only roof opening stayed after Delete building).
import type { Project } from "./types";

/** Puts the buildings and every list of objects of `next` into `project`; a missing list is empty. */
export function adoptLists(project: Project, next: Project): void {
  project.parts = next.parts ?? [];
  project.dormers = next.dormers ?? [];
  project.chimneys = next.chimneys ?? [];
  project.windows = next.windows ?? [];
  project.roof_openings = next.roof_openings ?? [];
  project.manual_lines = next.manual_lines ?? [];
  project.manual_faces = next.manual_faces ?? [];
  project.towers = next.towers ?? [];
}
