// How many dialogs (Modal.svelte) are open now. The editor's prepare phase
// of Revert / the put-back waits while one is (round 13 design A); a count
// that leaks above 0 would refuse every later press until a restart
// (TEST-1301), so each opening gets its own release, which counts once.

let open = 0;

/** How many dialogs are open now. */
export function openModals(): number {
  return open;
}

/**
 * A dialog is open: a window-level key handler outside the dialogs leaves
 * every key to it, so nothing behind the dialog acts on a key pressed in
 * it (toolbar check 2026-12-12 U2: Enter on a dialog's Cancel saved the
 * footprint being drawn behind it). `gate.scan.test.ts` checks that every
 * window-level key listener asks it or says why it need not.
 */
export function dialogOpen(): boolean {
  return open > 0;
}

/**
 * One open dialog: calling it counts the dialog closed (once however often
 * it is called). The open dialogs form a stack (audit r25 UI-2402): only
 * the top one takes keys (Escape, Tab), and a dialog takes the focus unless
 * it is in a dialog stacked above it.
 */
export type OpenModal = (() => void) & {
  /** This dialog is the topmost open one. */
  top: () => boolean;
  /** `el` lies in a dialog stacked above this one. */
  coveredBy: (el: Element | null) => boolean;
  /** The dialog's element, set by the dialog once it is on the page. */
  element?: () => HTMLElement | undefined;
  /**
   * The dialog's place in the stack (0 the lowest, -1 once closed): it is
   * painted by it, so a dialog opened later lies over the earlier ones
   * whatever their order on the page (audit r26 UI-2502).
   */
  depth: () => number;
};

const stack: OpenModal[] = [];
const listeners = new Set<() => void>();

/** Calls `f` whenever a dialog opens or closes (the depths may have changed); returns the unsubscribe. */
export function onStackChange(f: () => void): () => void {
  listeners.add(f);
  return () => {
    listeners.delete(f);
  };
}

function changed() {
  for (const f of [...listeners]) f();
}

/** Counts one dialog as open, on top of the others; the returned release counts it closed. */
export function modalOpened(): OpenModal {
  open++;
  let released = false;
  const release = (() => {
    if (released) return;
    released = true;
    open--;
    const i = stack.indexOf(release);
    if (i >= 0) stack.splice(i, 1);
    changed();
  }) as OpenModal;
  release.top = () => !released && stack[stack.length - 1] === release;
  release.coveredBy = (el) => {
    const i = stack.indexOf(release);
    return !!el && i >= 0 && stack.slice(i + 1).some((m) => !!m.element?.()?.contains(el));
  };
  release.depth = () => stack.indexOf(release);
  stack.push(release);
  changed();
  return release;
}
