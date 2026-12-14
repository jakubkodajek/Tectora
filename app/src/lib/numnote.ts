// The reason a number field refused a value, shown as a short line of text
// beside the field for as long as the field is marked (review UX-002 r1: the
// reason was only in a hover tooltip, which nobody sees while typing and
// which does not exist on touch). One place for every `use:numeric` field
// whose host shows no reason of its own (`onvalidity`).
//
// The note is a fixed element on the page's body, placed under the field
// (above it near the window's bottom edge), so a bar or a dialog that clips
// its overflow does not cut it. Minimal and technical (AGENTS.md): neutral
// surface, a small status mark, monospace text.

import { onStackChange, openModals } from "./modalcount";

let seq = 0;

export interface FieldNote {
  /** Shows `why` beside the field, or replaces the text shown. */
  show(why: string): void;
  /** Takes the note away. */
  hide(): void;
}

/** Gap between the field and its note, px. */
const GAP = 3;

export function fieldNote(input: HTMLInputElement): FieldNote {
  const id = `num-why-${++seq}`;
  let el: HTMLDivElement | null = null;
  let frame = 0;
  /** Stops listening for dialogs; set while the note is shown. */
  let unlisten: (() => void) | null = null;

  function describedBy(on: boolean) {
    const ids = (input.getAttribute("aria-describedby") ?? "").split(/\s+/).filter((x) => x && x !== id);
    if (on) ids.push(id);
    if (ids.length) input.setAttribute("aria-describedby", ids.join(" "));
    else input.removeAttribute("aria-describedby");
  }

  /** Follows the field while the note is shown (a bar that scrolls, a dialog that moves). */
  function place() {
    if (!el) return;
    if (!input.isConnected) {
      hide();
      return;
    }
    const r = input.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) el.style.visibility = "hidden";
    else {
      el.style.visibility = "";
      const h = el.offsetHeight;
      const below = r.bottom + GAP + h <= window.innerHeight;
      el.style.top = `${below ? r.bottom + GAP : Math.max(0, r.top - GAP - h)}px`;
      el.style.left = `${Math.max(2, Math.min(r.left, window.innerWidth - el.offsetWidth - 2))}px`;
    }
    frame = requestAnimationFrame(place);
  }

  function show(why: string) {
    // No page (unit tests run the action on a stand-in input): nothing to show.
    if (typeof document === "undefined") return;
    if (!el) {
      el = document.createElement("div");
      el.className = "num-why";
      el.id = id;
      el.setAttribute("role", "status");
      el.dataset.testid = "num-why";
      document.body.appendChild(el);
      describedBy(true);
      // A dialog opened over the field later covers the field, not its
      // note: the note goes (review r1).
      const below = openModals();
      unlisten = onStackChange(() => openModals() > below && hide());
    }
    el.textContent = why;
    cancelAnimationFrame(frame);
    place();
  }

  function hide() {
    if (!el) return;
    cancelAnimationFrame(frame);
    unlisten?.();
    unlisten = null;
    el.remove();
    el = null;
    describedBy(false);
  }

  return { show, hide };
}
