// A double click opens what its first press selected (review UI-008): the
// first click can open a detail pane that narrows the list, so the rows move
// and the second press lands on another row. The row of the first press is
// remembered and the double click goes to it.

/** How long after the first press a double click still belongs to it, ms. */
export const DOUBLE_CLICK_MS = 800;

export function firstPress<T>() {
  let first: { id: T; at: number } | null = null;
  return {
    /** A press on `id`; `count` is the event's click count (`MouseEvent.detail`). */
    press(id: T, count: number, at = performance.now()) {
      if (count <= 1) first = { id, at };
    },
    /** What a double click reported on `id` opens: the first press's row when it was just now. */
    target(id: T, at = performance.now()): T {
      const f = first;
      first = null;
      return f && at - f.at >= 0 && at - f.at <= DOUBLE_CLICK_MS ? f.id : id;
    },
  };
}

/** How long a button that replaced another under the pointer ignores presses, ms. */
export const FRESH_BUTTON_MS = 500;

/**
 * Whether a press on a destructive button must be ignored: the button
 * appeared under the pointer just now (the second click of a double click on
 * the button it replaced, UI-103), or the press is itself a double click's
 * second click (`count` = `MouseEvent.detail`).
 */
export function pressTooSoon(shownAt: number, count: number, at = performance.now()): boolean {
  return count >= 2 || at - shownAt < FRESH_BUTTON_MS;
}

/** How far a press may be from the one that swapped the bar and still count as its double click, px. */
export const SAME_SPOT_PX = 8;

export interface Press {
  x: number;
  y: number;
  at: number;
}

/**
 * Whether `press` is the second press of a double click whose first press
 * (`origin`) swapped the bar shown at `shownAt`: it comes within
 * FRESH_BUTTON_MS of the swap, at the same spot (UI-208). A press elsewhere
 * on the new bar, or a later one, is the user's own.
 */
export function secondPressOnFresh(origin: Press | null, shownAt: number, press: Press): boolean {
  if (!origin || shownAt - origin.at > FRESH_BUTTON_MS) return false;
  if (press.at - shownAt >= FRESH_BUTTON_MS) return false;
  return Math.hypot(press.x - origin.x, press.y - origin.y) <= SAME_SPOT_PX;
}

let lastPress: Press | null = null;
if (typeof window !== "undefined") {
  window.addEventListener("pointerdown", (e) => (lastPress = { x: e.clientX, y: e.clientY, at: performance.now() }), true);
}

/**
 * For anything that appears under the pointer (a bar in place of another, a
 * dialog's backdrop over the button that opened it): call it when the thing
 * is shown; the function it returns tells whether a press is the second
 * press of the double click that made it appear (UI-208, UI-304).
 */
export function shownNow(): (e: { clientX: number; clientY: number }) => boolean {
  const origin = lastPress;
  const shownAt = performance.now();
  return (e) => secondPressOnFresh(origin, shownAt, { x: e.clientX, y: e.clientY, at: performance.now() });
}

/**
 * For a bar that appears in place of another one: a click on any of its
 * buttons, radios or selects that is the second press of the double click
 * that made it appear is ignored (the first click closed a face and the new
 * bar has "Make it a building" where "Close face" was, UI-208). Keyboard
 * presses (`detail` 0) and presses elsewhere go through.
 */
export function freshBar(node: HTMLElement) {
  const second = shownNow();
  const onclick = (e: MouseEvent) => {
    if (e.detail === 0) return;
    const hit = (e.target as Element | null)?.closest?.("button, select, [role=radio], [role=checkbox], input[type=checkbox], input[type=radio]");
    if (!hit || !node.contains(hit)) return;
    if (second(e)) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  };
  node.addEventListener("click", onclick, true);
  return {
    destroy() {
      node.removeEventListener("click", onclick, true);
    },
  };
}

/**
 * For one button that takes the place of another in the same spot (a
 * finding's Undo where Confirm / Dismiss were, ERR-001): a press that is a
 * double click's second click (`detail` >= 2), or the second press of the
 * double click whose first press made this button appear, is ignored, so a
 * double click answers once. Keyboard presses (`detail` 0) go through.
 */
export function freshButton(node: HTMLElement) {
  const second = shownNow();
  const onclick = (e: MouseEvent) => {
    if (e.detail === 0) return;
    if (e.detail >= 2 || second(e)) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  };
  node.addEventListener("click", onclick, true);
  return {
    destroy() {
      node.removeEventListener("click", onclick, true);
    },
  };
}
