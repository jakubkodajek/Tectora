<script lang="ts" module>
  export type MenuEntry =
    | { sep: true }
    | {
        label: string;
        icon?: string;
        hint?: string;
        /** A line under the label that says what the entry does (a toolbar button's menu). */
        desc?: string;
        /** A tool that is on or off: the entry is a menuitemcheckbox with this state. */
        checked?: boolean;
        danger?: boolean;
        disabled?: boolean;
        action: () => void;
      };
  export interface MenuState {
    x: number;
    y: number;
    title?: string;
    /** The menu's name for assistive tech when it has no title (a toolbar button's menu). */
    label?: string;
    /**
     * The button that opened the menu (a menu button): a press on it is left
     * to the button (it closes the menu), and the focus goes back to it when
     * the menu closes by Escape or runs an entry.
     */
    anchor?: HTMLElement;
    entries: MenuEntry[];
  }
  /** Menus on the page so far: ids of their entries' labels stay apart. */
  let menus = 0;
</script>

<script lang="ts">
  // Right-click menu of the plan and the 3D view, and the menu of a toolbar
  // menu button (`anchor`): a small list at the pointer or under the button,
  // closed by a click outside, Escape, Tab, scrolling or losing focus. It is
  // fixed to the window, so the toolbar's sideways scroll does not clip it.
  import { tick } from "svelte";
  import { anyWriterOpen } from "./dragsession";
  import Icon from "./Icon.svelte";

  let { menu = $bindable() }: { menu: MenuState | null } = $props();

  let el: HTMLDivElement | undefined = $state();
  let pos = $state({ x: 0, y: 0 });

  $effect(() => {
    if (!menu) return;
    const m = menu;
    pos = { x: m.x, y: m.y };
    // Keep the menu inside the window.
    tick().then(() => {
      if (!el || menu !== m) return;
      const r = el.getBoundingClientRect();
      pos = {
        x: Math.max(4, Math.min(m.x, window.innerWidth - r.width - 4)),
        y: Math.max(4, Math.min(m.y, window.innerHeight - r.height - 4)),
      };
      el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    });
  });

  function close() {
    menu = null;
  }

  /** Closes the menu and gives the focus back to the button that opened it. */
  function closeToAnchor() {
    const anchor = menu?.anchor;
    close();
    if (anchor?.isConnected) anchor.focus({ preventScroll: true });
  }

  function run(e: Extract<MenuEntry, { action: () => void }>) {
    // A click runs no entry while a writer of the job is out: the menu may
    // have been opened before the call went out (round 13 design A, ERR-1201).
    if (e.disabled || anyWriterOpen()) return;
    closeToAnchor();
    e.action();
  }

  const uid = `ctxmenu-${++menus}`;
  /** Ids for the label and description of each entry (aria-labelledby / -describedby). */
  const entryId = (i: number, part: "label" | "desc") => `${uid}-${i}-${part}`;

  function onkeydown(ev: KeyboardEvent) {
    // Capture phase, before the editor's refusal: no key runs a menu entry
    // while a writer of the job is out (round 12, fix design 1).
    if (!menu || !el || anyWriterOpen()) return;
    if (ev.key === "Escape") {
      ev.preventDefault();
      ev.stopPropagation();
      closeToAnchor();
      return;
    }
    // Tab leaves the menu: it closes with the focus back on the button that
    // opened it, and the browser's own Tab moves on from there (Tab to the
    // next control, Shift+Tab to the one before). Without that the focused
    // entry went with the menu and Tab started at the page's top (UI-002).
    if (ev.key === "Tab") {
      closeToAnchor();
      return;
    }
    if (ev.key === "Delete" || ev.key === "Backspace" || (ev.key.length === 1 && ev.key !== " ") || ev.ctrlKey || ev.metaKey) {
      // Any other command (Delete, Ctrl+Z, …) acts on the editor; the menu would be stale.
      close();
      return;
    }
    if (!ev.key.startsWith("Arrow")) return;
    // The arrows walk the menu only: not also the editor's nudge of the
    // selected object behind it (audit UI-001); left and right do nothing.
    ev.preventDefault();
    ev.stopPropagation();
    if (ev.key !== "ArrowDown" && ev.key !== "ArrowUp") return;
    const items = [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = ev.key === "ArrowDown" ? (i + 1) % items.length : (i - 1 + items.length) % items.length;
    items[next]?.focus();
  }

  function onpointerdown(ev: PointerEvent) {
    // A press on the button that opened the menu is the button's: its click closes the menu.
    if (menu?.anchor?.contains(ev.target as Node)) return;
    if (menu && el && !el.contains(ev.target as Node)) close();
  }
</script>

<svelte:window onkeydowncapture={onkeydown} onpointerdowncapture={onpointerdown} onblur={close} onresize={close} onwheel={() => menu && close()} />

{#if menu}
  <div class="menu" class:described={menu.entries.some((e) => "desc" in e && e.desc)} role="menu" tabindex="-1" aria-label={menu.title ?? menu.label} bind:this={el} style="left:{pos.x}px;top:{pos.y}px" oncontextmenu={(e) => e.preventDefault()}>
    {#if menu.title}<div class="title">{menu.title}</div>{/if}
    {#each menu.entries as e, i}
      {#if "sep" in e}
        <div class="sep" role="separator"></div>
      {:else if e.desc}
        <button
          role={e.checked === undefined ? "menuitem" : "menuitemcheckbox"}
          aria-checked={e.checked}
          aria-labelledby={entryId(i, "label")}
          aria-describedby={entryId(i, "desc")}
          class:danger={e.danger}
          class:checked={e.checked}
          disabled={e.disabled}
          onclick={() => run(e)}
        >
          <span class="ic">{#if e.icon}<Icon name={e.icon} size={15} />{/if}</span>
          <span class="text">
            <span class="label" id={entryId(i, "label")}>{e.label}</span>
            <span class="desc" id={entryId(i, "desc")}>{e.desc}</span>
          </span>
          {#if e.hint}<kbd>{e.hint}</kbd>{/if}
        </button>
      {:else}
        <button role={e.checked === undefined ? "menuitem" : "menuitemcheckbox"} aria-checked={e.checked} class:danger={e.danger} class:checked={e.checked} disabled={e.disabled} onclick={() => run(e)}>
          <span class="ic">{#if e.icon}<Icon name={e.icon} size={15} />{/if}</span>
          <span class="label">{e.label}</span>
          {#if e.hint}<kbd>{e.hint}</kbd>{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 50;
    min-width: 210px;
    max-width: 320px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: var(--shadow-lg);
    font-size: 13px;
  }
  .title {
    padding: 5px 9px 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 9px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--surface-2);
    outline: none;
  }
  /* A ring the keyboard user sees (>= 3:1), not only the 1.1:1 shade (UI-001 r1). */
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  button:disabled {
    color: var(--text-3);
    cursor: default;
  }
  button.danger:not(:disabled) {
    color: var(--danger);
  }
  .ic {
    display: inline-flex;
    width: 15px;
    color: var(--text-2);
  }
  .danger .ic {
    color: var(--danger);
  }
  .label {
    flex: 1;
    white-space: nowrap;
  }
  kbd {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 11px;
    color: var(--text-3);
  }
  /* Entries with a description: label over a wrapped line of what it does.
     A set width: a menu opened near the window's right edge would shrink to
     the room right of its left edge before it is moved inside the window. */
  .menu.described {
    width: min(320px, calc(100vw - 8px));
    max-width: none;
  }
  .described button {
    align-items: flex-start;
  }
  .described .ic {
    padding-top: 1px;
  }
  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .desc {
    font-size: 11.5px;
    line-height: 1.35;
    color: var(--text-2);
    white-space: normal;
  }
  /* The tool that is on: its icon and label in the accent, as the pressed toolbar button. */
  button.checked:not(:disabled) .label,
  button.checked .ic {
    color: var(--accent);
    font-weight: 600;
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }
</style>
