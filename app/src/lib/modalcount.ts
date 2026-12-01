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
};

const stack: OpenModal[] = [];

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
  }) as OpenModal;
  release.top = () => !released && stack[stack.length - 1] === release;
  release.coveredBy = (el) => {
    const i = stack.indexOf(release);
    return !!el && i >= 0 && stack.slice(i + 1).some((m) => !!m.element?.()?.contains(el));
  };
  stack.push(release);
  return release;
}
