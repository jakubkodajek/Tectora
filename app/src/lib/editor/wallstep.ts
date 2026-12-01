// Stepping through the walls of all buildings, like the previous / next
// buttons of the wall bar, also by keyboard: PageDown / PageUp and Alt+→ /
// Alt+← anywhere in the editor, PageDown / PageUp and Shift+Enter inside a
// wall bar field after it has stored its value (review UX-006).

import type { Project, Selection } from "../core/types";

/** The wall `d` steps from `selection` over the walls of all buildings, wrapping around; null when there are none. */
export function stepWall(project: Pick<Project, "parts">, selection: Selection, d: number): Selection {
  const all: { part: number; edge: number }[] = project.parts.flatMap((p, pi) => p.edges.map((_, ei) => ({ part: pi, edge: ei })));
  if (all.length === 0) return null;
  const cur = selection ? all.findIndex((s) => s.part === selection.part && s.edge === selection.edge) : -1;
  // Nothing selected yet: the first step forward is the first wall, back the last.
  if (cur < 0) return all[d > 0 ? 0 : all.length - 1];
  return all[(((cur + d) % all.length) + all.length) % all.length];
}

/**
 * The step a key asks for (+1 next wall, -1 previous), or 0. `inField`: the
 * key was pressed in a text field, where Alt+arrows move the caret by word
 * (macOS) and stay with the field; there Shift+Enter goes on to the next wall.
 */
export function wallStepKey(e: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">, inField: boolean): number {
  if (e.ctrlKey || e.metaKey) return 0;
  if (e.key === "PageDown") return 1;
  if (e.key === "PageUp") return -1;
  if (inField) return e.key === "Enter" && e.shiftKey && !e.altKey ? 1 : 0;
  if (e.altKey && !e.shiftKey && e.key === "ArrowRight") return 1;
  if (e.altKey && !e.shiftKey && e.key === "ArrowLeft") return -1;
  return 0;
}

// Which field of the wall bar takes the focus after PageDown / PageUp /
// Shift+Enter stepped to another wall (review UX-006, audit r25 UX-2401).
//
// The field is found by its label key (`RoofDefBar.fieldKey`). When that
// field is disabled on the next wall (the pitch on a gable), the first
// enabled field stands in, but the start field is remembered: on the next
// wall where it is enabled again it takes the focus back, so "pitch, next
// wall, pitch" over a gable never types the pitch into Building height.
// Typing in the stand-in, or a pointer press on any field, makes that field
// the new start (the bar clears the memory then).

/** A field of the bar as the step sees it. */
export interface StepField {
  key: string;
  disabled: boolean;
}

/** The field the user started from, and the stand-in focused in its place. */
export interface StepMemory {
  key: string;
  at: number;
  standIn: string;
}

/**
 * The field a step starts from: the remembered start while the focus is
 * still on its stand-in, else the focused field itself.
 */
export function stepStart(mem: StepMemory | null, focusedKey: string, at: number): { key: string; at: number } {
  if (mem && mem.standIn === focusedKey) return { key: mem.key, at: mem.at };
  return { key: focusedKey, at };
}

/**
 * The field to focus on the new wall for start field `start`: that field
 * when it is there and enabled, else the first enabled field as its
 * stand-in (`index` -1 when none is enabled). A key `#n` (a field without a
 * label) is found by its place.
 */
export function stepTarget(fields: StepField[], start: { key: string; at: number }): { index: number; standIn: boolean } {
  let i = fields.findIndex((f) => f.key === start.key);
  if (i < 0 && start.key.startsWith("#") && start.at >= 0 && start.at < fields.length) i = start.at;
  if (i >= 0 && !fields[i].disabled) return { index: i, standIn: false };
  const j = fields.findIndex((f) => !f.disabled);
  return { index: j, standIn: j >= 0 };
}

/** What to remember after a step: the start while a stand-in has the focus, nothing otherwise. */
export function stepMemory(fields: StepField[], start: { key: string; at: number }, target: { index: number; standIn: boolean }): StepMemory | null {
  if (!target.standIn || target.index < 0) return null;
  return { key: start.key, at: start.at, standIn: fields[target.index].key };
}
