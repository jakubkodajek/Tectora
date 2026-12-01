import { describe, expect, it } from "vitest";
import { stepMemory, stepStart, stepTarget, stepWall, wallStepKey, type StepField, type StepMemory } from "./wallstep";

const wall = { start: { x: 0, y: 0 }, pitch_deg: 30, eave_height: 3, overhang: 0.5 };
const project = { parts: [{ name: "A", edges: [wall, wall, wall, wall] }, { name: "B", edges: [wall, wall, wall] }] } as never;

describe("stepWall (UX-006)", () => {
  it("steps through the walls of all buildings and wraps around", () => {
    expect(stepWall(project, { part: 0, edge: 0 }, 1)).toEqual({ part: 0, edge: 1 });
    expect(stepWall(project, { part: 0, edge: 3 }, 1)).toEqual({ part: 1, edge: 0 });
    expect(stepWall(project, { part: 1, edge: 2 }, 1)).toEqual({ part: 0, edge: 0 });
    expect(stepWall(project, { part: 0, edge: 0 }, -1)).toEqual({ part: 1, edge: 2 });
  });
  it("starts at the first wall (next) or the last (previous) with nothing selected", () => {
    expect(stepWall(project, null, 1)).toEqual({ part: 0, edge: 0 });
    expect(stepWall(project, null, -1)).toEqual({ part: 1, edge: 2 });
    expect(stepWall({ parts: [] } as never, null, 1)).toBeNull();
  });
});

describe("wallStepKey", () => {
  const k = (key: string, mods: Partial<KeyboardEvent> = {}) => ({ key, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, ...mods });
  it("PageDown / PageUp step everywhere", () => {
    expect(wallStepKey(k("PageDown"), false)).toBe(1);
    expect(wallStepKey(k("PageUp"), true)).toBe(-1);
  });
  it("Alt+arrows step outside text fields, Shift+Enter inside them", () => {
    expect(wallStepKey(k("ArrowRight", { altKey: true }), false)).toBe(1);
    expect(wallStepKey(k("ArrowLeft", { altKey: true }), false)).toBe(-1);
    expect(wallStepKey(k("ArrowRight", { altKey: true }), true)).toBe(0);
    expect(wallStepKey(k("Enter", { shiftKey: true }), true)).toBe(1);
    expect(wallStepKey(k("Enter", { shiftKey: true }), false)).toBe(0);
    expect(wallStepKey(k("Enter"), true)).toBe(0);
    expect(wallStepKey(k("ArrowRight"), false)).toBe(0);
    expect(wallStepKey(k("PageDown", { ctrlKey: true }), false)).toBe(0);
  });
});

// The first row of the wall bar on an eave wall and on a gable wall.
const eave: StepField[] = [
  { key: "Sklon|0", disabled: false },
  { key: "Výška budovy|0", disabled: false },
  { key: "Přesah|0", disabled: false },
];
const gable: StepField[] = [
  { key: "Sklon|0", disabled: true },
  { key: "Výška budovy|0", disabled: false },
  { key: "Přesah|0", disabled: false },
];

/** One step from the focused field `key` (at `at`) onto `next`, as the bar does it. */
function step(mem: StepMemory | null, key: string, at: number, next: StepField[]) {
  const start = stepStart(mem, key, at);
  const target = stepTarget(next, start);
  return { focus: next[target.index]?.key, mem: stepMemory(next, start, target) };
}

describe("wall stepping keeps the field the user started from (UX-2401)", () => {
  it("eave, gable, eave: the pitch takes the focus back after the gable's stand-in", () => {
    const a = step(null, "Sklon|0", 0, gable);
    expect(a.focus).toBe("Výška budovy|0");
    expect(a.mem).toEqual({ key: "Sklon|0", at: 0, standIn: "Výška budovy|0" });
    const b = step(a.mem, a.focus!, 1, eave);
    expect(b.focus).toBe("Sklon|0");
    expect(b.mem).toBeNull();
  });

  it("two gables in a row keep the start", () => {
    const a = step(null, "Sklon|0", 0, gable);
    const b = step(a.mem, a.focus!, 1, gable);
    expect(b.focus).toBe("Výška budovy|0");
    expect(b.mem?.key).toBe("Sklon|0");
    const c = step(b.mem, b.focus!, 1, eave);
    expect(c.focus).toBe("Sklon|0");
  });

  it("a step from another field than the stand-in starts from that field", () => {
    const a = step(null, "Sklon|0", 0, gable);
    // The user moved on to Overhang (Tab) before the next step.
    const b = step(a.mem, "Přesah|0", 2, eave);
    expect(b.focus).toBe("Přesah|0");
  });

  it("with no memory (cleared by typing or a pointer press) the stand-in is the start", () => {
    const b = step(null, "Výška budovy|0", 1, eave);
    expect(b.focus).toBe("Výška budovy|0");
    expect(b.mem).toBeNull();
  });

  it("an enabled field on every wall needs no memory", () => {
    expect(step(null, "Přesah|0", 2, gable)).toEqual({ focus: "Přesah|0", mem: null });
  });

  it("a field without a label is found by its place; nothing enabled focuses nothing", () => {
    expect(stepTarget([{ key: "#0", disabled: false }], { key: "#0", at: 0 })).toEqual({ index: 0, standIn: false });
    expect(stepTarget([{ key: "a|0", disabled: true }], { key: "a|0", at: 0 })).toEqual({ index: -1, standIn: false });
    expect(stepMemory([{ key: "a|0", disabled: true }], { key: "a|0", at: 0 }, { index: -1, standIn: false })).toBeNull();
  });
});
