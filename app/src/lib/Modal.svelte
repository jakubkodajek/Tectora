<script lang="ts">
  // A dialog over the app: takes the focus (its first field, else the dialog
  // itself), keeps Tab / Shift+Tab inside, closes with Escape or a press on
  // the backdrop and gives the focus back to what had it before.
  import { onMount, tick, type Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";
  import { shownNow } from "./dblclick";
  import { anyWriterOpen } from "./dragsession";
  import { modalOpened, onStackChange, type OpenModal } from "./modalcount";

  let {
    title,
    width = 560,
    onclose,
    children,
    footer,
    top = false,
  }: {
    title: string;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    /** Keep the dialog's top in place while its content grows (a dialog that adds rows under its buttons, audit r3 UI-003). */
    top?: boolean;
  } = $props();

  let dialog: HTMLDivElement | undefined = $state();
  // A double click on the button that opened the dialog: its second press
  // lands on the backdrop and must not close the dialog again (UI-304).
  const secondPress = shownNow();

  const FOCUSABLE =
    'a[href], button:not(:disabled), input:not(:disabled):not([type="hidden"]), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

  function focusables(): HTMLElement[] {
    if (!dialog) return [];
    return [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.offsetParent !== null || el === document.activeElement);
  }

  /** This dialog's place among the open ones: only the top one takes keys (audit r25 UI-2402). */
  let stacked: OpenModal | null = null;
  /**
   * The dialog's place in the stack: its backdrop is painted at 50 + depth,
   * so one opened later (an AI's folder request over Settings) lies on top
   * whatever the order on the page, under the toasts and the AI settings
   * card (100) (audit r26 UI-2502).
   */
  let depth = $state(0);

  onMount(() => {
    const closed = modalOpened();
    stacked = closed;
    closed.element = () => dialog;
    const sync = () => (depth = Math.max(0, closed.depth()));
    sync();
    const unstack = onStackChange(sync);
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const take = () => {
      if (!dialog?.isConnected || dialog.contains(document.activeElement)) return;
      // Not from a dialog opened over this one meanwhile; a dialog opened
      // over another (an AI's folder request over New job) does take it.
      if (closed.coveredBy(document.activeElement)) return;
      // The body's first control when it is a field to type in (New job:
      // the name), else the dialog itself, so Tab starts at the top.
      const body = dialog.querySelector(".body");
      const first = focusables().find((el) => body?.contains(el));
      const typing = first?.matches('input:not([type="radio"]):not([type="checkbox"]):not([type="button"]), textarea, select');
      (typing ? first! : dialog).focus({ preventScroll: true });
    };
    tick().then(() => {
      take();
      // A dialog opened by a press on the plan (a double click on a dormer):
      // the press's own focus lands on what was pressed after this tick, so
      // the dialog takes it again once the press is over (audit r24 UI-2304).
      requestAnimationFrame(take);
    });
    return () => {
      closed();
      unstack();
      // Back to the opener when it is still on the page (not when another
      // dialog or the editor took the focus meanwhile).
      const now = document.activeElement;
      if (opener?.isConnected && (!now || now === document.body || dialog?.contains(now))) opener.focus({ preventScroll: true });
    };
  });

  function onkeydown(e: KeyboardEvent) {
    // A window listener: no key closes or moves in a dialog while a writer
    // of the job is out (round 12, fix design 1).
    if (anyWriterOpen()) return;
    // A dialog under another one leaves the keys to the top one: one Escape
    // closes one dialog, and Tab stays in the one on top.
    if (stacked && !stacked.top()) return;
    if (e.key === "Escape") {
      onclose();
      return;
    }
    if (e.key !== "Tab" || !dialog) return;
    const items = focusables();
    if (!items.length) {
      e.preventDefault();
      dialog.focus();
      return;
    }
    const first = items[0];
    const last = items[items.length - 1];
    const active = document.activeElement;
    if (!dialog.contains(active)) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    } else if (e.shiftKey && (active === first || active === dialog)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && active === last) {
      e.preventDefault();
      first.focus();
    }
  }

  /**
   * The browser's text undo is one stack for the whole page: Ctrl/Cmd+Z in
   * a dialog undid the last typing in a field behind it (the wall bar's
   * pitch), and that field stored the old value as a new edit once the
   * dialog closed (toolbar check 2026-12-12 U3). An undo or redo of the
   * text of anything outside the top dialog is refused; the dialog's own
   * fields keep their text undo.
   */
  function onbeforeinput(e: InputEvent) {
    if (e.inputType !== "historyUndo" && e.inputType !== "historyRedo") return;
    if (stacked && !stacked.top()) return;
    if (dialog && e.target instanceof Node && dialog.contains(e.target)) return;
    e.preventDefault();
  }
</script>

<svelte:window {onkeydown} onbeforeinputcapture={onbeforeinput} />

<div class="backdrop" class:top style="z-index: {50 + Math.min(depth, 49)}" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && !secondPress(e) && onclose()}>
  <div class="modal" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={dialog} style="width:min({width}px, calc(100vw - 32px))">
    <header>
      <h2>{title}</h2>
      <button class="icon-btn" onclick={onclose} aria-label={t("common.close")}><Icon name="x" /></button>
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: var(--backdrop);
    backdrop-filter: blur(2px);
  }
  .backdrop.top {
    place-items: start center;
    padding-top: 24px;
  }
  .modal {
    outline: none;
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-radius: 14px;
    box-shadow: var(--shadow-lg);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 14px 6px 20px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 650;
  }
  .body {
    padding: 8px 20px 18px;
    overflow: auto;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
    padding: 14px 20px;
    border-top: 1px solid var(--border);
  }
  @media (max-height: 560px) {
    .modal {
      max-height: calc(100vh - 16px);
    }
    .backdrop.top {
      padding-top: 8px;
    }
    header {
      padding-top: 8px;
    }
    footer {
      padding: 10px 20px;
    }
  }
</style>
