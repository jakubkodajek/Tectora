<script lang="ts">
  // DACAD's "roof definition" toolbar: the selected wall's roof parameters in
  // one row, with previous/next wall buttons, docked under the views.
  import Icon from "./Icon.svelte";
  import { freshBar } from "./dblclick";
  import { t } from "./i18n.svelte";
  import { radiogroup } from "./tabs";
  import type { CalcResult, EdgeDef, PitchBreak, Project, Selection } from "./types";
  import { HALF_HIP_PITCH, aboveRidge, breakDefault, breakDefaultPitch, halfHipDefault, isUnusual, ridgeOf } from "./plausible";
  import { num } from "./format";
  import { GABLE_PITCH, buildingHeight as heightOf, isGable, isMarker } from "./types";
  import { materialIds, materialName } from "./materials";
  import { numeric } from "./numeric.svelte";
  import { OVERHANG, WALL_HEIGHT, levelFloor, within } from "./limits";
  import { hscroll } from "./hscroll";
  import { partLabel } from "./partname";
  import { prefs, presets, savePrefs } from "./settings.svelte";
  import { tick } from "svelte";
  import { stepMemory, stepStart, stepTarget, stepWall, wallStepKey, type StepMemory } from "./wallstep";
  import { eavePitchFor, gablePatch, halfHipOffPatch, rememberEavePitch } from "./walltype";

  let {
    project,
    selection = $bindable(),
    onchange,
    onapplyall,
    onlength,
    onpoint,
    ondelete,
    onmarker,
    onround,
    oncalc,
    onheight,
    onarc,
    onarcmenu,
    inarc = false,
    arccorner = false,
    result = null,
    ondraw,
    onstandard,
  }: {
    project: Project;
    /** The roof as calculated, for the ridge height a half-hip or break must stay below (UX-003). */
    result?: CalcResult | null;
    /** An empty job: start drawing a footprint, or open the standard roofs (UX-004). */
    ondraw?: () => void;
    onstandard?: () => void;
    selection: Selection;
    /**
     * Stores a change of the wall; a promise resolves to the reason when the
     * core refused it (the wall rules). A function works the change out from
     * the wall as it is at the edit's turn, after the edits before it (a
     * break, the half-hip: audit r26 ERR-2501); an empty result is no edit.
     */
    onchange: (patch: Partial<EdgeDef> | ((wall: EdgeDef) => Partial<EdgeDef>)) => unknown;
    /** Applies the selected wall's values to all walls; `pressAt` is when the button was pressed (`performance.now()`). */
    onapplyall: (patch: Partial<EdgeDef>, pressAt?: number) => void;
    onlength: (len: number) => void;
    /** Moves the wall's start point to typed coordinates (DACAD: Punkt verschieben). */
    onpoint?: (x: number, y: number) => void;
    ondelete: () => void;
    onmarker: () => void;
    /** Opens the round-roof helper; absent when the wall has no opposite wall. */
    onround?: () => void;
    /** Opens the pitch / eave / overhang calculations for the wall. */
    oncalc?: () => void;
    /** Sets the eave height of every wall of the selected building at once. */
    onheight?: (h: number) => unknown;
    /** Curved walls (UX-002): bend this wall, make it a semicircular end, or round the corner at its start. */
    onarc?: (op: "bend" | "apse" | "round" | "straighten" | "unround" | "radius") => void;
    /** Opens the curved-wall actions as a menu at `at` (the "Arc" button beside More, audit r3 UX-005). */
    onarcmenu?: (at: { x: number; y: number }) => void;
    /** The selected wall belongs to an arc (core `edit::arcs::arc_run`): "Straighten the arc" is offered (UX-007). */
    inarc?: boolean;
    /** That arc is a rounded corner (core `rounded_corner`): "Remove the rounding" and "Change the radius" instead (audit r3 UX-004). */
    arccorner?: boolean;
  } = $props();

  const part = $derived(selection ? project.parts[selection.part] : null);
  const edge = $derived(part && selection ? part.edges[selection.edge] : null);
  /** The wall the fields edit now: a field reused for the next one forgets the one before (UI-403). */
  const wallKey = $derived(selection ? `${selection.part}:${selection.edge}` : "");
  const partName = $derived(part && selection ? partLabel(part.name, selection.part) : "");
  const length = $derived.by(() => {
    if (!part || !selection || !edge) return 0;
    const next = part.edges[(selection.edge + 1) % part.edges.length];
    return Math.hypot(next.start.x - edge.start.x, next.start.y - edge.start.y);
  });
  const gable = $derived(!!edge && isGable(edge));
  const marker = $derived(!!edge && isMarker(edge));
  const realWalls = $derived(part ? part.edges.filter((e) => !isMarker(e)).length : 0);
  const directionDeg = $derived(edge?.direction_rad != null ? +(((edge.direction_rad * 180) / Math.PI + 360) % 360).toFixed(2) : 0);
  const breaks = $derived(edge?.breaks ?? []);
  /**
   * Changes whenever the wall's half-hip or breaks were stored: a level's
   * pitch refused by the wall rule (at the eave) is no longer marked once
   * another level field fixed it (round 4 UX-301).
   */
  const levelsStored = $derived(JSON.stringify([edge?.half_hip ?? null, edge?.breaks ?? []]));
  /** The building's height (top of its walls); the eave of each wall is its own value and may be lower. */
  const buildingHeight = $derived(part ? heightOf(part) : null);
  /** A flat roof ignores the walls' pitch and eave / gable: those fields are off and say why (UX-009). */
  const flat = $derived(!!project.flat_roof);
  /** A pitch over 90° makes a plane leaning out: said next to the field, not only in a tooltip (UX-010). */
  const leaning = $derived(!!edge && !isGable(edge) && edge.pitch_deg > GABLE_PITCH);
  /** The highest point of this building's calculated roof, m (UX-003). */
  const ridge = $derived(selection ? ridgeOf(result, selection.part) : null);
  const halfHipHigh = $derived(!!edge?.half_hip && aboveRidge(edge.half_hip.height, ridge));
  /** Values allowed but unusually large: a decimal comma may be lost (UX-009). */
  const unusualOverhang = $derived(!!edge && isUnusual("overhang", edge.overhang));
  const unusualEave = $derived(!!edge && isUnusual("height", edge.eave_height));
  const unusualHeight = $derived(isUnusual("height", buildingHeight));
  const unusualLength = $derived(isUnusual("length", length));

  /** Stores a wall value inside `b`, else refuses it with the range (UX-001). */
  function bounded(b: { min: number; max: number }, patch: (v: number) => Partial<EdgeDef>) {
    return (v: number) => {
      const ok = within(v, b);
      if (ok !== true) return ok;
      return onchange(patch(v)) ?? true;
    };
  }

  /**
   * The first row holds what a roofer sets on every wall (eave or gable,
   * pitch, building height, overhang); the rest, this wall's own eave
   * height first, is in the "More" row, opened
   * per user (UX-008).
   */
  const moreOpen = $derived(!!prefs.wallMore);
  function toggleMore() {
    prefs.wallMore = !prefs.wallMore;
    savePrefs();
  }
  /**
   * The wall's material counts on its roof face: an eave, a clad gable and
   * a gable's half-hip (the core takes the half-hip's material from its
   * wall), so the bar shows it for each of them (audit r25 UX-2402).
   */
  const covered = $derived(!!edge && (!gable || !!edge.clad || !!edge.half_hip));
  /** What the selected wall has set in the "More" row, so a closed row hides nothing silently. */
  const moreSet = $derived.by(() => {
    if (!edge || marker) return [] as string[];
    const out: string[] = [];
    // An eave set lower or higher than the building is said on the button.
    if (onheight && buildingHeight !== null && Math.abs(edge.eave_height - buildingHeight) > 1e-9) out.push(t("edge.eaveHeight"));
    if (gable && edge.clad) out.push(t("edge.clad"));
    if (gable && edge.half_hip) out.push(t("edge.halfHip"));
    if (!gable && edge.priority) out.push(t("edge.priority"));
    // Breaks on a plain gable (a file or an AI save) are said too, so they can be found and removed (UX-2301).
    if (breaks.length) out.push(`${t("edge.breaks")} (${breaks.length})`);
    if (covered && (edge.material ?? 1) !== 1) out.push(`${t("edge.material")}: ${materialName(project, edge.material ?? 1)}`);
    return out;
  });
  const moreTitle = $derived(moreSet.length ? `${t("bar.moreHint")}\n${t("bar.moreSet", { list: moreSet.join(", ") })}` : t("bar.moreHint"));

  /** Steps through all walls of all parts, like DACAD's NEXT/PREV buttons. */
  function step(d: number) {
    const next = stepWall(project, selection, d);
    if (next) selection = next;
  }

  let barEl = $state<HTMLDivElement>();
  // The keys are named as on the keyboard; macOS labels Alt as ⌥.
  const alt = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent) ? "⌥" : "Alt+";

  /**
   * PageDown / PageUp (and Shift+Enter) in a field of the bar: the field
   * stores its value on the wall it was typed for, the bar steps to the
   * next wall and the same field takes the focus again, so "pitch, next
   * wall, pitch" needs no mouse (review UX-006). Keys on the bar's buttons
   * step too; the editor handles them everywhere else.
   */
  $effect(() => {
    const el = barEl;
    if (!el) return;
    el.addEventListener("keydown", onbarkey);
    return () => el.removeEventListener("keydown", onbarkey);
  });

  async function onbarkey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const field = el instanceof HTMLInputElement && el.type === "text" ? el : null;
    const d = wallStepKey(e, field !== null || el instanceof HTMLSelectElement);
    if (!d) return;
    e.preventDefault();
    e.stopPropagation();
    const fields = barEl ? [...barEl.querySelectorAll<HTMLInputElement>("input.num-input")] : [];
    const at = field ? fields.indexOf(field) : -1;
    // The same field on the next wall is found by its label (and which of
    // the fields with that label it was), not by position: an eave wall
    // shows more fields than a gable one (review UI-001).
    // A stand-in focused on a wall where the start field was disabled keeps
    // that start (`wallstep.ts`, audit r25 UX-2401).
    const start = field ? stepStart(stepMem, fieldKey(fields, field), at) : null;
    stepMem = null;
    // Blurring commits the typed value before the selection changes.
    if (field) field.blur();
    step(d);
    if (!start) return;
    await tick();
    const now = barEl ? [...barEl.querySelectorAll<HTMLInputElement>("input.num-input")] : [];
    const seen = now.map((f) => ({ key: fieldKey(now, f), disabled: f.disabled }));
    const to = stepTarget(seen, start);
    const target = to.index >= 0 ? now[to.index] : undefined;
    target?.focus();
    target?.select();
    stepMem = target ? stepMemory(seen, start, to) : null;
  }

  /** The field a wall step started from while a stand-in has the focus; typing or a pointer press forgets it. */
  let stepMem: StepMemory | null = null;
  $effect(() => {
    const el = barEl;
    if (!el) return;
    const forget = () => (stepMem = null);
    el.addEventListener("input", forget);
    el.addEventListener("pointerdown", forget);
    return () => {
      el.removeEventListener("input", forget);
      el.removeEventListener("pointerdown", forget);
    };
  });

  /** A field's label text (without its marks) and its place among fields with that label. */
  function fieldKey(all: HTMLInputElement[], f: HTMLInputElement): string {
    const name = (el: HTMLInputElement) => {
      const span = el.closest("label")?.querySelector("span");
      return (span?.firstChild?.textContent ?? el.getAttribute("aria-label") ?? "").trim();
    };
    const n = name(f);
    if (!n) return `#${all.indexOf(f)}`;
    return `${n}|${all.filter((x) => name(x) === n).indexOf(f)}`;
  }

  function setDirection(deg: number) {
    onchange({ direction_rad: (((deg % 360) + 360) % 360) * (Math.PI / 180) });
  }

  /**
   * A pitch for an eave plane: under 90°. The field's range ends at 90°, so
   * a pitch over 90° (a plane leaning out) is refused as a typo with the
   * range, as in the core's `edit::check_eave_pitch`; one already in a file
   * keeps its mark (UX-010).
   */
  function setPitch(v: number): boolean | string {
    // 90° is a gable, chosen with the Eave / Gable switch.
    if (Math.abs(v - GABLE_PITCH) <= 0.001) return t("edge.pitch90");
    if (!(v > 0 && v < GABLE_PITCH)) return false;
    onchange({ pitch_deg: v });
    return true;
  }

  /** Break `i` changed, on the wall's breaks as they are at the edit's turn: a height typed just before stays (audit r26 ERR-2501). */
  function setBreak(i: number, patch: Partial<PitchBreak>) {
    return onchange((w) => {
      const bs = w.breaks ?? [];
      return i < bs.length ? { breaks: bs.map((b, j) => (j === i ? { ...b, ...patch } : { ...b })) } : {};
    });
  }

  /** Removes break `i` of the wall as it is at the edit's turn. */
  function removeBreak(i: number) {
    return onchange((w) => {
      const bs = w.breaks ?? [];
      return i < bs.length ? { breaks: bs.filter((_, j) => j !== i).map((x) => ({ ...x })) } : {};
    });
  }

  /** The half-hip's height or pitch, on the wall's half-hip as it is at the edit's turn. */
  function setHalfHip(patch: Partial<NonNullable<EdgeDef["half_hip"]>>) {
    return onchange((w) => (w.half_hip ? { half_hip: { ...w.half_hip, ...patch } } : {}));
  }

  /** The lowest height a break may have: the eave, on a gable with a half-hip the half-hip (owner decision 2 of audit r25). */
  const breakFloor = $derived(edge ? Math.max(levelFloor(edge.eave_height), gable && edge.half_hip ? edge.half_hip.height : -Infinity) : 0);

  function addBreak() {
    if (!edge) return;
    const atRidge = ridge;
    // Worked out on the wall as it is at the edit's turn: a break height
    // typed just before is the one the new break goes above (audit r26 ERR-2501).
    onchange((w) => {
      // On a gable the half-hip is the first plane: a new break starts above
      // it, never below (audit r25 UX-2403, owner decision 2).
      const hh = isGable(w) ? w.half_hip : null;
      const bs = w.breaks ?? [];
      const floor = Math.max(w.eave_height, hh ? hh.height : -Infinity);
      const top = bs.reduce((h, b) => Math.max(h, b.height), floor);
      const last = bs.length ? bs[bs.length - 1].pitch_deg : (hh?.pitch_deg ?? w.pitch_deg);
      return { breaks: [...bs.map((b) => ({ ...b })), { height: breakDefault(top, atRidge), pitch_deg: breakDefaultPitch(last) }] };
    });
  }

  /** When "Height and overhang to all" was pressed: a refusal of the eave typed just before that came after it stops it (audit r26 HUNT-2502). */
  let heightAllDown: number | null = null;

  function setType(toGable: boolean) {
    if (!edge || toGable === gable) return;
    if (!selection || !part) return;
    if (toGable) {
      rememberEavePitch(selection.part, edge);
      onchange(gablePatch());
    } else {
      onchange({ pitch_deg: eaveFallback(), half_hip: null });
    }
  }

  /** The pitch for a gable turned back into an eave (`walltype.ts`, one rule with the context menu and MCP). */
  function eaveFallback(): number {
    if (!selection || !part || !edge) return presets.pitch_deg;
    return eavePitchFor(selection.part, part.edges, selection.edge, presets.pitch_deg);
  }
</script>

<div class="bar" class:more-open={moreOpen} role="toolbar" aria-label={t("def.title")} bind:this={barEl} use:freshBar
  data-item={selection && part ? `${t("def.wall", { n: selection.edge + 1 })}${project.parts.length > 1 ? ` · ${partName}` : ""}` : undefined}>
  <!-- More sits beside the scrolled strip, not on it: at 600 px it never lies over a field (UI-1901). -->
  <div class="line">
  <div class="row field-row" use:hscroll>
    <div class="nav">
      <button class="icon-btn" onclick={() => step(-1)} title="{t('def.prev')} (PageUp, {alt}←)" aria-label={t("def.prev")}><Icon name="left" /></button>
      <div class="which">
        {#if selection && part}
          <strong>{t("def.wall", { n: selection.edge + 1 })}</strong>
          <span>{t("def.of", { n: part.edges.length })}{project.parts.length > 1 ? ` · ${partName}` : ""}</span>
        {:else}
          <strong>{t("def.title")}</strong>
          <span>{t("def.none")}</span>
        {/if}
      </div>
      <button class="icon-btn" onclick={() => step(1)} title="{t('def.next')} (PageDown, {alt}→, Shift+Enter)" aria-label={t("def.next")}><Icon name="right" /></button>
    </div>

    {#if edge && part}
      {#if marker}
        <div class="kind field-note" title={t("edge.markerHint")}>{t("edge.marker")}</div>
        <label>
          <span>{t("edge.direction")}</span>
          <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: directionDeg, step: 1, onchange: setDirection }} /><em>°</em></div>
        </label>
        <button class="icon-btn" onclick={() => setDirection(directionDeg + 180)} title={t("edge.flip")} aria-label={t("edge.flip")}><Icon name="refresh" /></button>
      {:else}
        <div class="seg" class:off={flat} role="radiogroup" use:radiogroup aria-label={t("edge.type")} title={flat ? t("edge.flatOff") : undefined}>
          <button class:on={!gable} role="radio" aria-checked={!gable} disabled={flat} onclick={() => setType(false)}>{t("edge.eave")}</button>
          <button class:on={gable} role="radio" aria-checked={gable} disabled={flat} onclick={() => setType(true)}>{t("edge.gable")}</button>
        </div>
        <label class:off={gable || flat} title={flat ? t("edge.flatOff") : leaning ? t("edge.leaningHint") : undefined}>
          <span>{t("edge.pitch")}{#if leaning && !flat}<b class="mark" data-testid="pitch-leaning"><i></i>{t("edge.leaning")}</b>{/if}</span>
          <div class="unit"><input type="text" disabled={gable || flat} aria-describedby={flat ? "def-flat-note" : undefined}
            use:numeric={{ key: wallKey, value: gable ? null : edge.pitch_deg, step: 1, min: 2, max: 90, onchange: setPitch }} /><em>°</em></div>
        </label>
        {#if flat}<p class="flat-note field-note" id="def-flat-note" data-testid="flat-note"><i></i>{t("edge.flatOff")}</p>{/if}
      {/if}
      {#if onheight}
        <label class="wrap" title={unusualHeight ? t("edge.unusualHint", { v: num(buildingHeight ?? 0) }) : t("edge.buildingHeightHint", { name: partName })}>
          <span>{t("edge.buildingHeight")}{#if unusualHeight}<b class="mark" data-testid="unusual-height"><i></i>{t("edge.unusual")}</b>{/if}</span>
          <div class="unit"><input type="text" data-testid="building-height"
            use:numeric={{ key: wallKey, value: buildingHeight, step: 0.05, min: WALL_HEIGHT.min, max: WALL_HEIGHT.max, onchange: onheight }} /><em>m</em></div>
        </label>
      {/if}
      {#if !onheight}
        <label title={unusualEave ? t("edge.unusualHint", { v: num(edge.eave_height) }) : undefined}>
          <span>{t("edge.eaveHeight")}{#if unusualEave}<b class="mark" data-testid="unusual-eave"><i></i>{t("edge.unusual")}</b>{/if}</span>
          <div class="unit"><input type="text" data-testid="eave-height" use:numeric={{ key: wallKey, value: edge.eave_height, step: 0.05, min: WALL_HEIGHT.min, max: WALL_HEIGHT.max, onchange: bounded(WALL_HEIGHT, (v) => ({ eave_height: v })) }} /><em>m</em></div>
        </label>
      {/if}
      <label title={unusualOverhang ? t("edge.unusualHint", { v: num(edge.overhang) }) : undefined}>
        <span>{t("edge.overhang")}{#if unusualOverhang}<b class="mark" data-testid="unusual-overhang"><i></i>{t("edge.unusual")}</b>{/if}</span>
        <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: edge.overhang, step: 0.05, min: OVERHANG.min, max: OVERHANG.max, onchange: bounded(OVERHANG, (v) => ({ overhang: v })) }} /><em>m</em></div>
      </label>
    {:else}
      {#if project.parts.length === 0}
        <!-- An empty job: no wall to pick, so say how to start (UX-004). -->
        <!-- The two ways to start come first, so both stay in the bar at 600 px;
             the tip after them wraps instead of running out of the bar (UI-303). -->
        {#if ondraw}<button class="btn sm" onclick={ondraw}><Icon name="draw" size={15} />{t("tool.draw")}</button>{/if}
        {#if onstandard}<button class="btn sm" onclick={onstandard}><Icon name="house" size={15} />{t("tool.standard")}</button>{/if}
        <p class="tip empty" data-testid="empty-tip">{t("editor.empty")}</p>
      {:else}
        <p class="tip" data-testid="def-tip">{t("editor.tip")}</p>
      {/if}
    {/if}
  </div>
    {#if edge && part}
      {#if onarcmenu && !marker}
        <!-- The curved-wall actions in reach at every width, not at the end of the More row (audit r3 UX-005). -->
        <button class="btn sm side-btn" data-testid="def-arc-menu" aria-haspopup="menu" title={t("arc.menuHint")} aria-label={t("arc.menu")}
          onclick={(e) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); onarcmenu({ x: r.left, y: r.bottom + 4 }); }}>
          <Icon name="arc" size={15} /><span class="side-label">{t("arc.menu")}</span>
        </button>
      {/if}
      <button class="btn sm more-btn" class:on={moreOpen} data-testid="def-more" aria-expanded={moreOpen} aria-controls="def-more-row"
      aria-describedby={moreSet.length ? "def-more-set" : undefined}
      title={moreTitle} onclick={toggleMore}>
      {t("bar.more")}
      {#if moreSet.length}<b class="count" data-testid="def-more-count">{moreSet.length}</b><span class="sr-only" id="def-more-set">{t("bar.moreSet", { list: moreSet.join(", ") })}</span>{/if}
    </button>
    {/if}
  </div>

  {#if edge && part && moreOpen}
    <!-- More: the wall's detailed settings in groups that say what they are
         for, in a roofer's order: the roof at this wall, the wall and its
         covering with the copy-to-all buttons, then helpers. Every field
         applies at once (undo takes it back), as in the first row. -->
    <!-- Delete corner sits in its own column beside the first row's strip,
         as More sits beside the bar's first row: it never lies over a
         break, Add break or a tabbed-to field (audit r25 UI-2401). The two
         lower rows take the panel's whole width, so they fit at 1360x860
         in every language (review UI-001). A low window shows all of it as
         one sideways strip with Delete corner at its end. -->
    <div class="more panel" id="def-more-row" use:hscroll>
     <div class="scroll roofrow" data-testid="def-more-scroll" use:hscroll>
      <div class="prow">
        {#if onheight}
          <section class="obj-grp" role="group" aria-labelledby="def-grp-eave">
            <span class="obj-cap" id="def-grp-eave">{t("edge.grpEave")}</span>
            <div class="fields">
              <!-- This wall's eave: it may lie below the building height (an eave
                   with overhang) or above it; the main row keeps one row at
                   960x540 (review UI-003). -->
              <label title={unusualEave ? t("edge.unusualHint", { v: num(edge.eave_height) }) : undefined}>
                <span title={t("edge.eaveHeightHint")}>{t("edge.eaveHeight")}{#if unusualEave}<b class="mark" data-testid="unusual-eave"><i></i>{t("edge.unusual")}</b>{/if}</span>
                <div class="unit"><input type="text" data-testid="eave-height" aria-describedby="def-eave-note" use:numeric={{ key: wallKey, value: edge.eave_height, step: 0.05, min: WALL_HEIGHT.min, max: WALL_HEIGHT.max, onchange: bounded(WALL_HEIGHT, (v) => ({ eave_height: v })) }} /><em>m</em></div>
              </label>
              <!-- Said on screen, not only in the tooltip: this is the eave the roof
                   is calculated from, the value the defaults set (UX-008). -->
              <p class="eave-note field-note" id="def-eave-note" data-testid="eave-note">{t("edge.eaveHeightNote")}</p>
            </div>
          </section>
        {/if}
        {#if !marker}
          <section class="obj-grp grow" role="group" aria-labelledby="def-grp-roof">
            <span class="obj-cap" id="def-grp-roof">{t("edge.grpRoof")}</span>
            <div class="fields">
              {#if gable}
                <label class="check">
                  <input type="checkbox" checked={!!edge.half_hip}
                    onchange={(e) => onchange((e.target as HTMLInputElement).checked ? { half_hip: { height: halfHipDefault(edge, ridge), pitch_deg: HALF_HIP_PITCH } } : halfHipOffPatch())} />
                  {t("edge.halfHip")}
                </label>
                {#if edge.half_hip}
                  <label title={halfHipHigh ? t("edge.halfHipAboveRidgeHint", { v: num(ridge ?? 0) }) : undefined}>
                    <span title={t("edge.halfHipHeightHint")}>{t("edge.halfHipHeight")}{#if halfHipHigh}<b class="mark" data-testid="halfhip-above-ridge"><i></i>{t("edge.aboveRidge")}</b>{/if}</span>
                    <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: edge.half_hip.height, step: 0.05, min: levelFloor(edge.eave_height), max: WALL_HEIGHT.max, accepted: levelsStored, onchange: (v) => setHalfHip({ height: v }) }} /><em>m</em></div>
                  </label>
                  <label>
                    <span>{t("edge.halfHipPitch")}</span>
                    <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: edge.half_hip.pitch_deg, step: 1, min: 2, max: 89.9, accepted: levelsStored, onchange: (v) => setHalfHip({ pitch_deg: v }) }} /><em>°</em></div>
                  </label>
                {/if}
              {/if}
              {#if !gable}
                <label class="check" title={t("edge.priorityHint")}>
                  <input type="checkbox" checked={!!edge.priority}
                    onchange={(e) => onchange({ priority: (e.target as HTMLInputElement).checked ? 1 : 0 })} />
                  {t("edge.priority")}
                </label>
              {/if}
              <!-- A plain gable shows breaks it still has (from a file or an AI
                   save) so they can be removed, but offers none (UX-2301). -->
              {#if !gable || edge.half_hip || breaks.length}
                {#each breaks as b, i}
                  <div class="break">
                    <label title={aboveRidge(b.height, ridge) ? t("edge.breakAboveRidgeHint", { v: num(ridge ?? 0) }) : undefined}>
                      <span>{t("edge.breakHeight", { n: i + 1 })}{#if aboveRidge(b.height, ridge)}<b class="mark" data-testid="break-above-ridge"><i></i>{t("edge.aboveRidge")}</b>{/if}</span>
                      <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: b.height, step: 0.05, min: breakFloor, max: WALL_HEIGHT.max, accepted: levelsStored, onchange: (v) => setBreak(i, { height: v }) }} /><em>m</em></div>
                    </label>
                    <label>
                      <span>{t("edge.breakPitch")}</span>
                      <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: b.pitch_deg, step: 1, min: 2, max: 90, accepted: levelsStored, onchange: (v) => setBreak(i, { pitch_deg: v }) }} /><em>°</em></div>
                    </label>
                    <!-- A double click removes one break, not the next one sliding under the pointer (class 1b, r23 UI-2206). -->
                    <button class="icon-btn" onclick={(e) => e.detail < 2 && removeBreak(i)}
                      title={t("edge.removeBreak")} aria-label={t("edge.removeBreak")}><Icon name="x" /></button>
                  </div>
                {/each}
                {#if !gable || edge.half_hip}
                  <button class="btn sm" onclick={addBreak} title={t("edge.addBreakHint")}><Icon name="plus" /> {t("edge.addBreak")}</button>
                {/if}
              {/if}
            </div>
          </section>
        {/if}
      </div>
     </div>
      <div class="del" data-testid="def-delete-corner">
        <button class="btn sm ghost danger" disabled={!marker && realWalls <= 3} onclick={ondelete}
          title={marker ? t("edge.deleteMarker") : t("edge.deleteVertexHint")}><Icon name="trash" size={15} />{marker ? t("edge.deleteMarker") : t("edge.deleteVertex")}</button>
      </div>
     <div class="scroll rest" data-testid="def-more-rest" use:hscroll>
      <div class="prow">
        <section class="obj-grp" role="group" aria-labelledby="def-grp-wall">
          <span class="obj-cap" id="def-grp-wall">{t("edge.grpWall")}</span>
          <div class="fields">
            {#if !marker}
              <label title={unusualLength ? t("edge.unusualHint", { v: num(length) }) : t("edge.lengthHint")}>
                <span>{t("edge.length")}{#if unusualLength}<b class="mark" data-testid="unusual-length"><i></i>{t("edge.unusual")}</b>{/if}</span>
                <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: length, digits: 2, step: 0.05, min: 0.01, onchange: onlength }} /><em>m</em></div>
              </label>
            {/if}
            {#if onpoint}
              <label class="xy" title={t("edge.startHint")}>
                <span>{t("edge.startX")}</span>
                <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: edge.start.x, step: 0.05, onchange: (v) => onpoint(v, edge.start.y) }} /><em>m</em></div>
              </label>
              <label class="xy" title={t("edge.startHint")}>
                <span>{t("edge.startY")}</span>
                <div class="unit"><input type="text" use:numeric={{ key: wallKey, value: edge.start.y, step: 0.05, onchange: (v) => onpoint(edge.start.x, v) }} /><em>m</em></div>
              </label>
            {/if}
          </div>
        </section>
        {#if !marker}
          <section class="obj-grp" role="group" aria-labelledby="def-grp-cover">
            <span class="obj-cap" id="def-grp-cover">{t("edge.grpCover")}</span>
            <div class="fields">
              {#if gable}
                <label class="check" title={t("edge.cladHint")}>
                  <input type="checkbox" checked={!!edge.clad}
                    onchange={(e) => onchange({ clad: (e.target as HTMLInputElement).checked })} />
                  {t("edge.clad")}
                </label>
              {/if}
              {#if covered}
                <label title={t("edge.materialHint")}>
                  <span>{t("edge.material")}</span>
                  <select value={edge.material ?? 1}
                    onchange={(e) => onchange({ material: +(e.target as HTMLSelectElement).value })}>
                    {#each materialIds(project) as m}
                      <option value={m}>{materialName(project, m)}</option>
                    {/each}
                  </select>
                </label>
              {/if}
            </div>
          </section>
        {/if}
          <section class="obj-grp" role="group" aria-labelledby="def-grp-all">
            <span class="obj-cap" id="def-grp-all">{t("edge.grpAll")}</span>
            <div class="fields">
              {#if !gable && !marker}
                <button class="btn sm" disabled={flat} onclick={() => onapplyall({ pitch_deg: edge.pitch_deg })} title={flat ? t("edge.flatOff") : t("edge.pitchAllHint")}>{t("edge.pitchAll")}</button>
              {/if}
              <button class="btn sm" onpointerdown={() => (heightAllDown = performance.now())}
                onclick={(e) => { const at = e.detail > 0 && heightAllDown !== null ? heightAllDown : performance.now(); heightAllDown = null; onapplyall({ eave_height: edge.eave_height, overhang: edge.overhang }, at); }} title={t("edge.heightAllHint")}>{t("edge.heightAll")}</button>
              {#if covered}
                <button class="btn sm" onclick={() => onapplyall({ material: edge.material ?? 1 })} title={t("edge.materialAllHint")}>{t("edge.materialAll")}</button>
              {/if}
            </div>
          </section>
      </div>
      <div class="prow">
        {#if !marker}
          <section class="obj-grp" role="group" aria-labelledby="def-grp-tools">
            <span class="obj-cap" id="def-grp-tools">{t("edge.grpTools")}</span>
            <div class="fields">
              {#if oncalc && !marker && !gable}
                <button class="btn sm" onclick={oncalc} title={t("calc.buttonHint")}>{t("calc.button")}</button>
              {/if}
              {#if onround && !marker}
                <button class="btn sm" onclick={onround} title={t("round.hint")}>{t("round.button")}</button>
              {/if}
              {#if !marker}
                <button class="btn sm" onclick={onmarker} title={t("edge.addMarkerHint")}>{t("edge.addMarker")}</button>
              {/if}
            </div>
          </section>
        {/if}
        {#if onarc && !marker}
          <section class="obj-grp" role="group" aria-labelledby="def-grp-arc">
            <span class="obj-cap" id="def-grp-arc">{t("edge.grpArc")}</span>
            <div class="fields" data-testid="def-arcs">
              <!-- A double click's second press must not run the action again on the arc just made (UX-004). -->
              <button class="btn sm" onclick={(e) => e.detail < 2 && onarc("bend")}>{t("arc.bend")}</button>
              <button class="btn sm" onclick={(e) => e.detail < 2 && onarc("apse")}>{t("arc.apse")}</button>
              <button class="btn sm" onclick={(e) => e.detail < 2 && onarc("round")} title={t("arc.roundBarHint")}>{t("arc.roundStart")}</button>
              {#if inarc && arccorner}
                <button class="btn sm" data-testid="arc-unround" onclick={(e) => e.detail < 2 && onarc("unround")} title={t("arc.unroundHint")}>{t("arc.unround")}</button>
                <button class="btn sm" data-testid="arc-radius" onclick={(e) => e.detail < 2 && onarc("radius")}>{t("arc.changeRadius")}</button>
              {:else if inarc}
                <button class="btn sm" data-testid="arc-straighten" onclick={(e) => e.detail < 2 && onarc("straighten")} title={t("arc.straightenHint")}>{t("arc.straighten")}</button>
              {/if}
            </div>
          </section>
        {/if}
      </div>
     </div>
    </div>
  {:else if moreOpen}
    <div class="more panel empty" data-testid="def-more-empty" aria-hidden="true"></div>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px 10px;
    background: var(--surface);
    border-top: 1px solid var(--border);
    min-height: 70px;
    min-width: 0;
  }
  /* One line each: a narrow window scrolls the row sideways instead of
     wrapping it, so the bar stays at most two rows high (UI-008). */
  .row {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    overflow-x: auto;
    padding-bottom: 2px;
  }
  .row > :global(*) {
    flex-shrink: 0;
  }
  /* More: captioned groups in three rows (a roofer's order: roof at this
     wall, the wall and its covering, helpers). Nothing wraps and every row
     has one fixed height, so the panel is as tall for an eave as for a
     gable wall and stepping walls never moves the plan (UI-011, review
     UI-003); what does not fit scrolls sideways. The first row scrolls on
     its own beside Delete corner; the two lower rows scroll together over
     the panel's whole width (review UI-001: beside Delete corner the
     "to all" row was cut at 1360x860 in every language). */
  .panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    column-gap: 12px;
    row-gap: 14px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .panel > .scroll {
    min-width: 0;
    overflow-x: auto;
  }
  .panel > .roofrow {
    grid-column: 1;
    grid-row: 1;
  }
  .panel > .rest {
    grid-column: 1 / -1;
    grid-row: 2;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  /* A row is as wide as what it holds (at least the scrolled area). The
     groups sit 24 px apart: at 32 px the Slovak second row of an eave wall
     ran 5 px past the panel at 1360x860 (audit r24 UI-2301). */
  .prow {
    display: flex;
    flex-wrap: nowrap;
    /* Groups as high as the row, their fields at the foot (app.css, field
       rows): captions on one line, every control on the next. */
    align-items: stretch;
    gap: 24px;
    height: 78px;
    flex: none;
    width: max-content;
    min-width: 100%;
  }
  .rest > .prow:last-child {
    height: 58px;
  }
  .panel .obj-grp,
  .del {
    flex: none;
  }
  .panel .fields {
    flex-wrap: nowrap;
    gap: 10px;
  }
  .panel label,
  .panel .btn {
    white-space: nowrap;
  }
  /* More open with no wall chosen: the panel's room stays reserved, so the
     click that chooses a wall does not shrink the plan under the pointer
     and a double click still lands on the wall (review UI-002). */
  .more-open .line {
    min-height: 56px;
  }
  .panel.empty {
    height: calc(78px + 78px + 58px + 28px + 10px);
    overflow: hidden;
    color: var(--text-2);
    font-size: 13px;
  }
  .panel .unit input {
    width: 92px;
  }
  /* Delete's column: as high as the first row, the button at its foot,
     in line with the first row's fields (audit r25 UI-2401). */
  .del {
    grid-column: 2;
    grid-row: 1;
    height: 78px;
    display: flex;
    align-items: flex-end;
  }
  /* A long custom material name does not widen the row (UI-2301). */
  .panel select {
    max-width: 12em;
  }
  /* Low window (960x540, 600x420, and up to 740 px high, where the bar's
     room is under the three rows' 337 px: at 900x700 the last row was cut
     through its buttons, review UI-004): the same groups as one captioned
     strip that scrolls sideways, so the plan keeps its height. */
  @media (max-height: 740px) {
    .panel {
      display: flex;
      flex-wrap: nowrap;
      align-items: stretch;
      gap: 28px;
      overflow-x: auto;
      padding-bottom: 2px;
    }
    /* One strip: the rows' groups side by side, Delete corner at its end. */
    .panel > .scroll,
    .prow {
      display: contents;
    }
    .del {
      order: 1;
      height: auto;
    }
    .panel.empty {
      height: 76px;
    }
  }
  /* Very low window (600x420): the bar may take only a third of the
     height, so the strip drops its captions to show whole fields
     (review UI-005). */
  @media (max-height: 520px) {
    .panel .obj-grp .obj-cap {
      display: none;
    }
    .panel.empty {
      height: 52px;
    }
  }
  /* The first row and More: the row scrolls, More stays beside it at the
     end, never over a field (UI-1901). */
  .line {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    min-width: 0;
  }
  .line > .row {
    flex: 1 1 auto;
    min-width: 0;
  }
  /* The arc menu and More sit side by side right of the row, as direct
     children of the line (UI-1901 reads More's parent). */
  .line > .row + .side-btn,
  .line > .row + .more-btn {
    margin-left: auto;
  }
  .line > .side-btn + .more-btn {
    margin-left: -4px;
  }
  /* Level with the fields of the row beside them: the row keeps 2 px
     under its fields for the scrollbar. */
  .more-btn,
  .side-btn {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 2px;
  }
  /* Where the wall bar's first row is tight (960x540 and smaller, UI-1901)
     the arc actions stay in More and in the wall's context menu. */
  @media (max-width: 1200px) {
    .side-btn {
      display: none;
    }
  }
  .more-btn.on {
    background: var(--accent-soft);
    border-color: var(--accent-soft);
  }
  .count {
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 11.5px;
    font-weight: 700;
    line-height: 18px;
    text-align: center;
  }
  .more-btn.on .count {
    background: var(--surface);
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 10px;
    border-right: 1px solid var(--border);
    align-self: stretch;
  }
  .which {
    display: flex;
    flex-direction: column;
    min-width: 64px;
    line-height: 1.25;
  }
  .which strong {
    font-size: 14px;
  }
  .which span {
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .seg {
    display: flex;
    padding: 3px;
    border-radius: 9px;
    background: var(--surface-2);
  }
  .seg button {
    height: 28px;
    padding: 0 12px;
    border: none;
    border-radius: 7px;
    background: transparent;
    font-weight: 500;
    color: var(--text-2);
  }
  .seg button.on {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }
  .eave-note {
    max-width: 180px;
    font-size: 11.5px;
    line-height: 1.25;
    color: var(--text-2);
    white-space: normal;
  }
  label span {
    display: block;
    margin-bottom: 3px;
    font-size: 11.5px;
    color: var(--text-2);
    white-space: nowrap;
  }
  /* A long label wraps within its field, so the first row stays one line. */
  label.wrap span {
    width: 84px;
    white-space: normal;
    line-height: 1.2;
  }
  label.off,
  .seg.off {
    opacity: 0.4;
  }
  /* Status marks: a small dot and a word, no tinted panel (AGENTS.md). */
  .mark {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 6px;
    font-weight: 600;
    color: var(--text);
  }
  .mark i,
  .flat-note i {
    width: 6px;
    height: 6px;
    border-radius: 1px;
    background: var(--ai);
    flex: none;
  }
  .flat-note i {
    background: var(--text-3);
  }
  .flat-note {
    gap: 6px;
    max-width: 220px;
    font-size: 12px;
    line-height: 1.25;
    color: var(--text-2);
  }
  .unit {
    position: relative;
    /* As wide as the field, so the unit stays at its right edge under a wider label (UX-010 mark). */
    width: max-content;
  }
  .unit input {
    width: 84px;
    padding-right: 24px;
    padding-left: 8px;
  }
  .unit em {
    position: absolute;
    right: 9px;
    top: 8px;
    font-style: normal;
    color: var(--text-3);
    font-size: 13px;
  }
  .check {
    flex-shrink: 0;
  }
  .check input {
    width: auto;
  }
  .kind {
    font-weight: 600;
    white-space: nowrap;
  }
  .break {
    display: flex;
    align-items: flex-end;
    gap: 6px;
  }
  .btn.sm {
    height: var(--control-h);
    padding: 0 10px;
    font-size: 13px;
    white-space: nowrap;
  }
  .danger {
    color: var(--danger);
  }
  .tip {
    align-self: center;
    margin: 0;
    font-size: 13px;
    color: var(--text-2);
  }
  /* A tip (the empty job's, and the one with no wall selected) takes the
     room that is left and wraps in it, never cut mid-word in the strip
     (UI-303, audit 2026-11-24 UI-2001). */
  .row > .tip {
    flex: 1 1 0;
    min-width: 120px;
    line-height: 1.25;
  }
</style>
