import { describe, expect, it } from "vitest";
import { adoptLists } from "./adopt";
import type { Project } from "./types";

const square = (x: number) => ({ corners: [{ x, y: 0 }, { x: x + 1, y: 0 }, { x: x + 1, y: 1 }, { x, y: 1 }], height: 0 });

describe("adoptLists", () => {
  // Review ERR-001: the core's answer after Delete building leaves out the
  // lists the delete emptied (the file format skips empty lists).
  it("empties a list the core's answer leaves out", () => {
    const project = {
      parts: [{ name: "A", edges: [] }, { name: "B", edges: [] }],
      dormers: [],
      chimneys: [],
      windows: [{ x: 1, y: 1, width: 1, height: 1 }],
      roof_openings: [square(19)],
      manual_lines: [{ a: [0, 0, 0], b: [1, 0, 0], code: "M", label: "" }],
      manual_faces: [{ points: [], pitch_deg: 30, label: "" }],
      towers: [{ center: { x: 0, y: 0 } }],
    } as unknown as Project;
    const answer = { parts: [{ name: "A", edges: [] }], dormers: [], chimneys: [], windows: [] } as unknown as Project;
    adoptLists(project, answer);
    expect(project.parts).toHaveLength(1);
    expect(project.windows).toEqual([]);
    expect(project.roof_openings).toEqual([]);
    expect(project.manual_lines).toEqual([]);
    expect(project.manual_faces).toEqual([]);
    expect(project.towers).toEqual([]);
  });

  it("takes every list the answer has", () => {
    const project = { parts: [], dormers: [], chimneys: [], windows: [] } as unknown as Project;
    const answer = { parts: [], dormers: [], chimneys: [square(0)], windows: [], roof_openings: [square(2)] } as unknown as Project;
    adoptLists(project, answer);
    expect(project.chimneys).toEqual([square(0)]);
    expect(project.roof_openings).toEqual([square(2)]);
  });
});
