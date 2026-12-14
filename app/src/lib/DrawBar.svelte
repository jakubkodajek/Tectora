<script lang="ts">
  // Footprint entry like DACAD's point-entry bar: type a wall length and
  // press an arrow (button or keyboard) to add the next corner.
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";
  import { hscroll } from "./hscroll";
  import { t } from "./i18n.svelte";
  import { notifyError } from "./notify.svelte";
  import { EAVE_HEIGHT, OVERHANG, PRESET_PITCH } from "./limits";
  import { commitField, numeric, parseNumber } from "./numeric.svelte";
  import { presets, setPreset } from "./settings.svelte";
  import { describeError } from "./errors";
  import { anyWriterOpen } from "./dragsession";
  import { dialogOpen } from "./modalcount";
  import { MAX_ANGLE, angledStep, lengthKey, type Step } from "./drawstep";
  import { drawCloseKeys, drawUndoKeys, zoomKey } from "./keys";

  let {
    count,
    prev = null,
    onstep,
    onundo,
    onclose,
    oncancel,
    onzoom,
  }: {
    count: number;
    /** The last wall drawn, for an angle measured from it. */
    prev?: Step | null;
    onstep: (dx: number, dy: number) => void;
    onundo: () => void;
    onclose: () => void;
    /** Stops drawing; `ask`: a key did it, so ask first when corners would be lost. */
    oncancel: (ask?: boolean) => void;
    /** Zooms the plan by a factor: `-` / `+` pressed in the length field (a length is never negative, review r2); false when there is no plan to zoom. */
    onzoom?: (factor: number) => boolean;
  } = $props();

  /** The wall length, m: a number field like every other (comma or dot, spaces). */
  let length = $state(5);
  /** Longest wall the field takes, m [no source: far beyond any building, inside the core's ±100 km]. */
  const MAX_LENGTH = 10000;
  let lengthInput = $state<HTMLInputElement>();
  /** The typed direction, degrees (0° = right, 90° = up, anticlockwise), or the turn from the last wall (review UX-007). */
  let angle = $state(0);
  let angleInput = $state<HTMLInputElement>();
  /** The angle is a turn from the previous wall instead of a direction on the plan. */
  let relative = $state(false);
  /**
   * A length or an angle was typed (or stepped) since the last wall: Enter in
   * either field then adds that wall; with nothing typed it closes the
   * footprint (owner decision 4 of audit r24, UX-2303). A new corner from any
   * source (an arrow, a click, Undo) starts afresh. Kept per field: Escape
   * in a field, or a refused entry the field restores, takes back only that
   * field's typing (audit r25 HUNT-2408).
   */
  const typing = { length: false, angle: false };
  /**
   * The length field holds the last wall's length, untouched since that wall
   * was added from it: Backspace there removes the last corner, as on the
   * plan (review r2 UX-102, owner decision 3 of UX-1902).
   */
  let lengthFresh = false;
  let typed = false;
  $effect(() => {
    void count;
    typed = false;
  });
  // Escape in a field with typing is the field's own key (it restores the
  // value and stops there): heard on the field itself.
  $effect(() => {
    const pairs = [
      [lengthInput, "length"],
      [angleInput, "angle"],
    ] as const;
    const offs = pairs.map(([el, f]) => {
      if (!el) return () => {};
      const k = (e: KeyboardEvent) => e.key === "Escape" && typedIn(f, false);
      el.addEventListener("keydown", k);
      return () => el.removeEventListener("keydown", k);
    });
    return () => offs.forEach((off) => off());
  });
  /** Field `f` was typed in (`true`) or its typing was taken back. */
  function typedIn(f: "length" | "angle", on: boolean) {
    if (typed === false) typing.length = typing.angle = false;
    typing[f] = on;
    typed = typing.length || typing.angle;
  }

  const DIRS: { key: string; dx: number; dy: number; rot: number; name: string }[] = [
    { key: "ArrowLeft", dx: -1, dy: 0, rot: 180, name: "draw.dirLeft" },
    { key: "ArrowUp", dx: 0, dy: 1, rot: -90, name: "draw.dirUp" },
    { key: "ArrowRight", dx: 1, dy: 0, rot: 0, name: "draw.dirRight" },
    { key: "ArrowDown", dx: 0, dy: -1, rot: 90, name: "draw.dirDown" },
    { key: "", dx: -Math.SQRT1_2, dy: Math.SQRT1_2, rot: -135, name: "draw.dirUpLeft" },
    { key: "", dx: Math.SQRT1_2, dy: Math.SQRT1_2, rot: -45, name: "draw.dirUpRight" },
    { key: "", dx: -Math.SQRT1_2, dy: -Math.SQRT1_2, rot: 135, name: "draw.dirDownLeft" },
    { key: "", dx: Math.SQRT1_2, dy: -Math.SQRT1_2, rot: 45, name: "draw.dirDownRight" },
  ];

  /** The length to draw: the typed text when it is a valid length, else null (the field says why). */
  function typedLength(): number | null {
    if (!lengthInput) return length;
    // A refused entry stays marked for a moment after the field restored
    // it: drawing the restored length then would add a wall nobody typed.
    if (lengthInput.getAttribute("aria-invalid") === "true") return null;
    const v = parseNumber(lengthInput.value);
    return v !== null && v >= 0.01 && v <= MAX_LENGTH ? v : null;
  }

  function go(dx: number, dy: number) {
    // The typed text is stored as Enter stores it, so the field holds no
    // typing after the wall (Ctrl+Z then removes a corner, UX-102), and a
    // refused one says why beside the field (UX-101).
    if (lengthInput) commitField(lengthInput);
    const l = typedLength();
    if (l === null) return;
    length = l;
    typed = false;
    onstep(+(dx * l).toFixed(3), +(dy * l).toFixed(3));
    selectLength();
  }

  /**
   * After a wall: a length field that has the focus selects its text, so the
   * next length typed replaces the last instead of being appended to it
   * ("10,5" then "8" drew 10,58 m, review UX-001 r1).
   */
  function selectLength() {
    lengthFresh = true;
    void tick().then(() => {
      if (lengthInput && document.activeElement === lengthInput) lengthInput.select();
    });
  }

  /**
   * A digit or decimal separator typed outside any field while drawing goes
   * into the length field, replacing its text: the bar's hint says "type the
   * length and press the arrow", and the typing was lost on the plan (review
   * UX-001 r1). `-` stays the plan's zoom key (a length is never negative).
   */
  function routeToLength(e: KeyboardEvent): boolean {
    const target = e.target as HTMLElement | null;
    const inField = !!target?.closest?.("input, textarea, select, [contenteditable='true'], [contenteditable='']");
    if (!lengthInput || !lengthKey(e, inField)) return false;
    e.preventDefault();
    lengthInput.focus({ preventScroll: true });
    lengthInput.value = e.key;
    lengthInput.setSelectionRange(1, 1);
    // The field's own typing: it marks the text as typed and checks it.
    lengthInput.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }

  /** The angle to draw: the typed text when valid, else null (the field says why). */
  function typedAngle(): number | null {
    if (!angleInput) return angle;
    if (angleInput.getAttribute("aria-invalid") === "true") return null;
    const v = parseNumber(angleInput.value);
    return v !== null && Math.abs(v) <= MAX_ANGLE ? v : null;
  }

  /** Adds a wall of the typed length in the typed angle (Enter in the angle field, or its button). */
  function goAngle() {
    if (lengthInput) commitField(lengthInput);
    if (angleInput) commitField(angleInput);
    const l = typedLength();
    const a = typedAngle();
    if (l === null || a === null || count === 0) return;
    const s = angledStep(l, a, relative ? prev : null);
    if (!s) return;
    length = l;
    angle = a;
    typed = false;
    onstep(s.dx, s.dy);
    selectLength();
  }

  /** Enter in the length or angle field: the typed wall, else close from 3 points. */
  function enter() {
    // A refused entry is still marked: neither a wall nor closing (the field says why).
    if (lengthInput?.getAttribute("aria-invalid") === "true" || angleInput?.getAttribute("aria-invalid") === "true") return;
    if (typed && count > 0) goAngle();
    else if (count >= 3) onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    // A window listener, outside the editor's refusal: no key acts on the
    // footprint while a writer of the job is out (a drag, Revert, the offer
    // put-back), or the answer would throw the building away (ERR-1101).
    if (anyWriterOpen()) return;
    // A dialog is open: its keys (Enter on its Cancel, Escape, Backspace in
    // its fields) are its own, never a corner or the end of the footprint
    // being drawn behind it (toolbar check U2).
    if (dialogOpen()) return;
    if (routeToLength(e)) return;
    const d = DIRS.find((d) => d.key && d.key === e.key);
    const inLength = !!lengthInput && e.target === lengthInput;
    if (angleInput && e.target === angleInput) {
      // The angle field's own number keys stay (arrows step it); Enter adds
      // the typed wall in that angle (or closes when nothing was typed since
      // the last wall), Escape only undoes the typing.
      if (e.key === "Enter") {
        e.preventDefault();
        enter();
      } else if (e.key === "Escape") {
        e.preventDefault();
        typedIn("angle", false);
        angleInput.blur();
      }
      return;
    }
    // The preset fields keep their own keys (Enter stores, arrows step).
    if (!inLength && (e.target as HTMLElement).classList?.contains("num-input")) return;
    if (inLength && zoomKey(e) && onzoom?.(zoomKey(e)!)) {
      // A length is never negative: - and + stay the plan's zoom keys (review
      // r2); where there is no plan to zoom (3D only) the key is the field's.
      e.preventDefault();
      return;
    }
    const plainKey = !e.ctrlKey && !e.metaKey && !e.altKey;
    const empty = !!lengthInput && lengthInput.value.trim() === "";
    if (inLength && count > 0 && e.key === "Backspace" && plainKey && (empty || (lengthFresh && !lengthInput!.hasAttribute("data-typing")))) {
      // The last corner goes, as Backspace does on the plan (UX-102); with
      // no typing, Ctrl+Z is the editor's and does the same, and on text
      // the user emptied it is the field's own undo. One corner per press:
      // a held key's repeats remove none (code review CODE-001).
      e.preventDefault();
      if (!e.repeat) onundo();
      return;
    }
    if (inLength && e.key === "Escape") {
      // Escape in the length field only undoes the typing (the field
      // restores the last length); it never throws the footprint away.
      e.preventDefault();
      typedIn("length", false);
      lengthInput!.blur();
      return;
    }
    if (d && count > 0) {
      e.preventDefault();
      go(d.dx, d.dy);
    } else if (inLength && e.key === "Enter") {
      e.preventDefault();
      enter();
    } else if ((e.key === "Enter" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "i")) && count >= 3) {
      e.preventDefault();
      onclose();
    } else if (e.key === "Backspace" && (e.target as HTMLElement).tagName !== "INPUT") {
      e.preventDefault();
      onundo();
    } else if (e.key === "Escape") {
      oncancel(true);
    }
  }

  /** The same defaults as in Settings, stored in the settings file first;
   *  a refusal stays on the field and is reported as a settings error. */
  async function preset(v: number, key: "pitch_deg" | "eave_height" | "overhang"): Promise<true | string> {
    try {
      await setPreset(key, v);
      return true;
    } catch (e) {
      notifyError(e, "settings");
      return describeError(e, "settings").message;
    }
  }
  /** The title's line under it: how to go on. */
  const hint = $derived(count === 0 ? t("draw.start") : t("draw.points", { n: count }));
</script>

<svelte:window {onkeydown} />

<div class="bar field-row" role="toolbar" aria-label={t("draw.title")}>
  <div class="title">
    <strong>{t("draw.title")}</strong>
    <!-- The whole hint in its tooltip: a low window cuts it to one line. -->
    <span title={hint}>{hint}</span>
  </div>
  <!-- The fields: in a low window one strip that scrolls sideways under
       the title and the buttons, so no line is cut (review UI-004). -->
  <div class="inputs" use:hscroll>
  <label>
    <span>{t("draw.length")}</span>
    <div class="unit"><input type="text" bind:this={lengthInput} onpointerdown={() => (lengthFresh = false)} onfocus={() => (lengthFresh = false)} use:numeric={{ value: length, digits: 2, step: 0.5, min: 0.01, max: MAX_LENGTH, spinner: false, arrows: false, ontyping: () => ((lengthFresh = false), typedIn("length", true)), onvalidity: (why) => why !== null && typedIn("length", false), note: true, onchange: (v) => (length = v) }} /><em>m</em></div>
  </label>
  <div class="angle">
    <label title={t("draw.angleHint")}>
      <span>{t("draw.angle")}</span>
      <div class="unit"><input type="text" bind:this={angleInput} data-testid="draw-angle" use:numeric={{ value: angle, step: 15, min: -MAX_ANGLE, max: MAX_ANGLE, ontyping: () => typedIn("angle", true), onvalidity: (why) => why !== null && typedIn("angle", false), note: true, onchange: (v) => (angle = v) }} /><em>°</em></div>
    </label>
    <button class="icon-btn go" data-testid="draw-angle-go" disabled={count === 0} onclick={goAngle} title={t("draw.angleGo")} aria-label={t("draw.angleGo")}>
      <svg width="16" height="16" viewBox="0 0 24 24" style="transform:rotate({-angle}deg)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 12h15M13 6l6 6-6 6" /></svg>
    </button>
    <label class="check" title={t("draw.relativeHint")}>
      <input type="checkbox" bind:checked={relative} data-testid="draw-relative" />{t("draw.relative")}
    </label>
  </div>
  <div class="arrows" role="group" aria-label={t("draw.direction")}>
    {#each DIRS as d}
      <button class="icon-btn" disabled={count === 0} onclick={() => go(d.dx, d.dy)} title={t(d.name)} aria-label={t(d.name)}>
        <svg width="16" height="16" viewBox="0 0 24 24" style="transform:rotate({d.rot}deg)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 12h15M13 6l6 6-6 6" /></svg>
      </button>
    {/each}
  </div>
  <!-- App-wide defaults, said as such: a value typed here applies to every
       later building and job (Settings › New roofs), not only this one (UX-002). -->
  <div class="presets" role="group" aria-labelledby="draw-presets-lbl" aria-describedby="draw-presets-note" title={t("draw.presetsHint")}>
    <span class="lbl" id="draw-presets-lbl">{t("draw.presets")}<small id="draw-presets-note" data-testid="draw-presets-note">{t("draw.presetsNote")}</small></span>
    <label><span>{t("edge.pitch")}</span><div class="unit"><input type="text" use:numeric={{ value: presets.pitch_deg, step: 1, min: PRESET_PITCH.min, max: PRESET_PITCH.max, onchange: (v) => preset(v, "pitch_deg") }} /><em>°</em></div></label>
    <label title={t("edge.eaveHeightPresetHint")}><span>{t("edge.eaveHeight")}</span><div class="unit"><input type="text" use:numeric={{ value: presets.eave_height, step: 0.05, min: EAVE_HEIGHT.min, max: EAVE_HEIGHT.max, onchange: (v) => preset(v, "eave_height") }} /><em>m</em></div></label>
    <label><span>{t("edge.overhang")}</span><div class="unit"><input type="text" use:numeric={{ value: presets.overhang, step: 0.05, min: OVERHANG.min, max: OVERHANG.max, onchange: (v) => preset(v, "overhang") }} /><em>m</em></div></label>
  </div>
  </div>
  <div class="actions">
    <button class="btn sm undo" disabled={count === 0} onclick={onundo} aria-label={t("draw.undo")} title={t("draw.undoHint", { keys: drawUndoKeys() })}><Icon name="undo" size={15} /><span class="txt">{t("draw.undo")}</span></button>
    <button class="btn sm" onclick={() => oncancel(false)}>{t("draw.cancel")}</button>
    <button class="btn sm primary" data-testid="draw-close" disabled={count < 3} onclick={onclose} title={t("draw.closeHint", { keys: drawCloseKeys() })}><Icon name="check" size={15} /><span class="txt">{t("draw.close")}</span></button>
  </div>
</div>

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px 14px;
    padding: 10px 14px 12px;
    background: color-mix(in srgb, var(--accent) 5%, var(--surface));
    border-top: 2px solid var(--accent);
    min-height: 70px;
    overflow-x: auto;
  }
  .title {
    display: flex;
    flex-direction: column;
    align-self: center;
    min-width: 110px;
    max-width: 150px;
    line-height: 1.3;
  }
  .title span {
    font-size: 12px;
    color: var(--text-2);
  }
  label span,
  .lbl {
    display: block;
    margin-bottom: 3px;
    font-size: 11.5px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .unit {
    position: relative;
  }
  .unit input {
    width: 84px;
    padding-right: 24px;
  }
  .unit em {
    position: absolute;
    right: 9px;
    top: 8px;
    font-style: normal;
    color: var(--text-3);
    font-size: 13px;
  }
  .angle {
    display: flex;
    align-items: flex-end;
    gap: 6px;
  }
  .angle .unit input {
    width: 76px;
  }
  .angle .go {
    width: var(--control-h);
    height: var(--control-h);
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .angle .check {
    display: flex;
    align-items: center;
    gap: 5px;
    height: var(--control-h);
    font-size: 12px;
    color: var(--text-2);
    white-space: nowrap;
  }
  /* The direction buttons as tall as the fields beside them: the lower
     row's bottoms on the fields' line (review UI-003). */
  .arrows {
    display: grid;
    grid-template-columns: repeat(4, var(--control-h));
    gap: 2px;
  }
  .arrows .icon-btn {
    width: var(--control-h);
    height: var(--control-h);
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .presets {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding-left: 14px;
    border-left: 1px solid var(--border);
  }
  .presets .lbl {
    align-self: center;
    margin: 0;
    font-weight: 600;
  }
  .presets .lbl small {
    display: block;
    max-width: 130px;
    margin-top: 2px;
    font-weight: 400;
    font-size: 11px;
    line-height: 1.2;
    white-space: normal;
    color: var(--text-2);
  }
  .presets .unit input {
    width: 76px;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
  /* The fields sit in the bar's own line wrapping, as before. */
  .inputs {
    display: contents;
  }
  /* A low window (600x420: the bar has a third of the height): the title
     and the buttons on one line, the fields under them in one strip that
     scrolls sideways, the direction buttons in one row. Two lines that
     fit, instead of four of which the last two were cut (review UI-004);
     the finish button stays in sight. */
  @media (max-height: 640px) {
    .bar {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      align-items: end;
      gap: 8px 14px;
      padding: 8px 14px 8px;
      overflow: hidden;
    }
    .title {
      grid-row: 1;
      min-width: 0;
      max-width: none;
    }
    .title strong,
    .title span {
      overflow: hidden;
      white-space: nowrap;
      text-overflow: ellipsis;
    }
    .actions {
      grid-row: 1;
      grid-column: 2;
    }
    .inputs {
      grid-row: 2;
      grid-column: 1 / -1;
      display: flex;
      flex-wrap: nowrap;
      align-items: flex-end;
      gap: 10px 14px;
      min-width: 0;
      overflow-x: auto;
      padding-bottom: 2px;
    }
    .inputs > :global(*) {
      flex-shrink: 0;
    }
    .arrows {
      grid-template-columns: repeat(8, var(--control-h));
    }
  }
  .btn.sm {
    height: var(--control-h);
    padding: 0 12px;
    font-size: 13px;
    white-space: nowrap;
  }
  .actions .btn.primary {
    min-width: 0;
  }
  .btn .txt {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* A narrow window: "Remove last point" is its icon (its name stays the
     button's label and tooltip), so the German / Slovak finish button fits
     (sweep 2026-11-15). */
  @media (max-width: 760px) {
    .undo .txt {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip: rect(0 0 0 0);
    }
    .undo {
      padding: 0 9px;
    }
  }
</style>
