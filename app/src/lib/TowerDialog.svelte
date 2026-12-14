<script lang="ts">
  // The tower dialog: a preset profile to start from, the shaft's plan
  // shape and the roof's tiers, with a section sketch and the areas from
  // the core (`tower_preview`). OK stores it through `set_tower` (the MCP
  // tool of the same name); nothing of the roof is calculated here.
  import { onMount, tick } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { api } from "./api";
  import { toAppError, towerRefusal, type DialogRefusal } from "./errors";
  import { m, m2, roundTo } from "./format";
  import { numberLocale, t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import { materialIds, materialName } from "./materials";
  import { notifyError } from "./notify.svelte";
  import { numeric } from "./numeric.svelte";
  import { towerSection } from "./towers";
  import { maxOf } from "./extent";
  import { TOWER_PRESETS, type Project, type Tower, type TowerPresetKind, type TowerPreview, type TowerShape } from "./types";

  let {
    project,
    tower = $bindable(),
    blocked = $bindable(null),
    blockedDetail = $bindable(null),
    typing = $bindable(null),
    track = (p) => p,
  }: {
    project: Project;
    tower: Tower;
    /** Why OK cannot store the tower now (the core refused it), else null. */
    blocked?: string | null;
    /** The core's code and text under `blocked`, when we have no reason of our own for it. */
    blockedDetail?: string | null;
    /** A field holds text it refuses ("Šířka: Povolený rozsah …"): OK must not take the old value (audit ERR-003). */
    typing?: string | null;
    /** Registers a call to the core the dialog makes for a field (a pitch's rise), so OK waits for it. */
    track?: <T>(p: Promise<T>) => Promise<T>;
  } = $props();

  /** At most this many tiers (core `tower::MAX_TIERS`). */
  const MAX_TIERS = 24;
  const SHAPES: TowerShape[] = ["rectangle", "polygon", "circle"];
  /** Core problem codes about one tier: the dialog finds which by asking the core for the tiers up to it. */
  const TIER_CODES = ["tower_tier_size", "tower_flat_bulge", "tower_bulge"];

  let preview = $state<TowerPreview | null>(null);
  /** The preview is of an earlier tower (the core refused the one now in the fields): drawn grey, no figures. */
  let stale = $state(false);
  /** The tier the core's refusal is about (index from 0), else null. */
  let badTier = $state<number | null>(null);
  /** Bumped when rows are added, removed or moved, so the tier fields are made anew for their rows. */
  let rev = $state(0);
  let seq = 0;
  let presetBusy = $state(false);
  /** Why the last preset was not used (the tower stays as it was). */
  let presetWhy = $state<DialogRefusal | null>(null);
  /** A tower as JSON with each tier's optional keys filled in, so a field put back (Escape) compares equal (audit r3 UI-006). */
  const norm = (x: Tower) => JSON.stringify({ ...x, tiers: x.tiers.map((k) => ({ rise: k.rise, top_width: k.top_width, bulge: k.bulge ?? 0, material: k.material ?? 2 })) });
  const tiersOf = (x: Tower) => JSON.stringify(x.tiers.map((k) => ({ rise: k.rise, top_width: k.top_width, bulge: k.bulge ?? 0, material: k.material ?? 2 })));
  /** The tower as the dialog opened it: closing asks when anything differs from it (UX-011). */
  const opened = norm($state.snapshot(tower) as Tower);
  /** The tiers as opened or as the last preset gave them: a preset asks before dropping other tiers (audit UX-004, r3 UI-006). */
  let baseTiers = tiersOf($state.snapshot(tower) as Tower);
  /** Whether any value differs from the tower the dialog opened with (name, shape, sizes, tiers, …). */
  export function changed(): boolean {
    return norm($state.snapshot(tower) as Tower) !== opened;
  }
  let asking = false;
  let table = $state<HTMLDivElement | undefined>();
  let root = $state<HTMLDivElement | undefined>();
  // Opened by a double click on the tower in the plan, the plan's tower kept
  // the focus: it goes to the dialog's first field, so Tab starts there (towers audit r2, @ui 1).
  onMount(() => {
    const id = setTimeout(() => {
      if (root && !root.closest("[role=dialog]")?.contains(document.activeElement)) root.querySelector<HTMLInputElement>("input")?.focus({ preventScroll: true });
    }, 0);
    return () => clearTimeout(id);
  });

  /** Fields whose typed text cannot be used: their label and the field's reason. */
  const invalid = new SvelteMap<string, { label: string; why: string }>();
  /**
   * Values the core refused after they were typed (a tier's pitch): the
   * field shows the tier's real value again, so OK may store the tower; the
   * reason stays as a note until the next edit (audit r3 ERR-002, UX-003).
   */
  const notes = new SvelteMap<string, { label: string; why: string }>();
  const validity = (id: string, label: string) => (why: string | null, later?: boolean) => {
    if (why === null) {
      invalid.delete(id);
      notes.delete(id);
    } else if (later) {
      invalid.delete(id);
      notes.set(id, { label, why });
    } else {
      notes.delete(id);
      invalid.set(id, { label, why });
    }
  };
  $effect(() => {
    const first = [...invalid.values()][0];
    typing = first ? t("num.fixValue", { why: `${first.label}: ${first.why}` }) : null;
  });

  const capital = (s: string) => s.charAt(0).toLocaleUpperCase() + s.slice(1);

  /**
   * Which tier a tier problem is about: the first tier count whose tower the
   * core refuses with the same code (a tier's profile depends only on the
   * tiers below it). Null when it cannot be told, or a newer tower is asked.
   */
  async function firstBadTier(snap: Tower, code: string, mine: number): Promise<number | null> {
    for (let k = 1; k <= snap.tiers.length; k++) {
      if (mine !== seq) return null;
      try {
        await api.towerPreview({ ...snap, tiers: snap.tiers.slice(0, k) });
      } catch (e) {
        const err = toAppError(e);
        if (err.code !== "refused") return null;
        return err.detail?.includes(`(${code})`) ? k - 1 : null;
      }
    }
    return null;
  }

  $effect(() => {
    const snap = $state.snapshot(tower) as Tower;
    const mine = ++seq;
    api
      .towerPreview(snap)
      .then((p) => {
        if (mine !== seq) return;
        preview = p;
        stale = false;
        badTier = null;
        blocked = null;
        blockedDetail = null;
      })
      .catch(async (e) => {
        if (mine !== seq) return;
        stale = preview !== null;
        const r = towerRefusal(e);
        if (!r) {
          // Not the user's value: a failure of the core, with its code (audit ERR-004).
          badTier = null;
          blocked = t("tower.previewFailed");
          const err = toAppError(e);
          blockedDetail = `${err.code}: ${err.detail ?? ""}`;
          notifyError(e, "calc");
          return;
        }
        const code = TIER_CODES.find((c) => toAppError(e).detail?.includes(`(${c})`));
        const tier = code && snap.tiers.length > 1 ? await firstBadTier(snap, code, mine) : code ? 0 : null;
        if (mine !== seq) return;
        badTier = tier;
        // The tier the reason is about, so the roofer finds the row (audit UX-005).
        blocked = tier !== null ? `${t("tower.tierN", { n: tier + 1 })}: ${r.text}` : capital(r.text);
        blockedDetail = r.detail;
      });
  });

  function set(patch: Partial<Tower>) {
    presetWhy = null;
    notes.clear();
    tower = { ...tower, ...patch };
  }
  function setTier(i: number, patch: Partial<Tower["tiers"][number]>) {
    presetWhy = null;
    notes.clear();
    tower.tiers[i] = { ...tower.tiers[i], ...patch };
  }
  /** What a tier's rise is worked out from: the shaft and every tier's sizes (not names, materials or position). */
  const geometry = (x: Tower) =>
    JSON.stringify([x.shape ?? "rectangle", x.width, x.depth ?? null, x.sides ?? null, x.corner_radius ?? 0, x.overhang ?? 0, x.tiers.map((k) => [k.rise, k.top_width, k.bulge ?? 0])]);
  /**
   * A typed pitch of tier `i`: the core works out the rise that gives it
   * (`tower_tier_rise`, MCP `set_tower` a tier's `pitch_deg`); the widths
   * stay. A pitch no rise gives is refused with the core's reason (UX-010).
   */
  function setPitch(i: number, pitch: number): Promise<string | undefined> {
    const snap = $state.snapshot(tower) as Tower;
    // The answer belongs to this tier of this tower: when a tier was moved,
    // added or removed, or a size typed meanwhile, the rise is for another
    // tower and is dropped with a note (audit r3 ERR-001).
    const asked = { rev, geometry: geometry(snap) };
    const below = i > 0 ? (snap.tiers[i - 1]?.top_width ?? 0) : snap.width;
    const narrows = below > (snap.tiers[i]?.top_width ?? 0);
    return track(
      api.towerTierRise(snap, i, pitch).then(
        (rise) => {
          if (rev !== asked.rev || geometry($state.snapshot(tower) as Tower) !== asked.geometry || !tower.tiers[i]) return t("tower.pitchStale");
          setTier(i, { rise });
          return undefined;
        },
        (e) => {
          const r = towerRefusal(e);
          if (!r) {
            notifyError(e, "calc");
            return t("tower.previewFailed");
          }
          // Said for the tier at hand: which way it leans and the pitches it takes (UX-003).
          if (/\(tower_tier_pitch\)/.test(toAppError(e).detail ?? "")) {
            if (narrows && pitch >= 90) return t("tower.pitchNarrows");
            if (!narrows && pitch <= 90) return t("tower.pitchWidens");
          }
          return r.text;
        },
      ),
    );
  }
  /** Width at the bottom of tier `i`: the top of the tier below, or the shaft's width. */
  const bottomWidth = (i: number) => (i > 0 ? tower.tiers[i - 1].top_width : tower.width);
  function addTier() {
    if (tower.tiers.length >= MAX_TIERS) return;
    const n = tower.tiers.length;
    const last = tower.tiers[n - 1];
    const round = (v: number) => Math.round(v * 100) / 100;
    if (last && last.top_width === 0) {
      // The top tier ends in a point: it now ends at half its bottom width,
      // and the new tier above makes the point. No tier becomes vertical
      // (audit UX-010) [no source: editor choice, a start to edit].
      const b = bottomWidth(n - 1);
      last.top_width = round(b / 2);
      tower.tiers.push({ rise: round(Math.max(last.rise / 2, 0.1)), top_width: 0, material: last.material ?? 2 });
    } else {
      // A new pointed tier on the flat top, a third of the shaft's width high.
      tower.tiers.push({ rise: round(Math.max(tower.width / 3, 0.1)), top_width: 0, material: last?.material ?? 2 });
    }
    rebuilt();
  }
  function rebuilt() {
    notes.clear();
    rev++;
  }
  /** Focuses the button `act` of tier `i` after the rows were made anew, else another enabled one of its row (audit UI-003). */
  async function focusTier(i: number, act: string) {
    await tick();
    const row = table?.querySelector<HTMLElement>(`[data-tier="${i}"]`);
    if (!row) return;
    const order = [act, "up", "down", "remove"];
    for (const a of order) {
      const b = row.querySelector<HTMLButtonElement>(`button[data-act="${a}"]`);
      if (b && !b.disabled) {
        b.focus();
        return;
      }
    }
    // The only tier left has no enabled button: its first field (audit r3 UI-004).
    row.querySelector<HTMLInputElement>("input")?.focus();
  }
  function removeTier(i: number, e: MouseEvent) {
    // The second click of a double click lands on the row that slid under
    // the pointer: it must not remove that tier too (audit UI-004).
    if (e.detail >= 2) return;
    if (tower.tiers.length <= 1) return;
    tower.tiers.splice(i, 1);
    rebuilt();
    // The row shown in its place (top first): the tier below, or the new lowest.
    void focusTier(Math.max(0, i - 1), "remove");
  }
  function moveTier(i: number, d: -1 | 1) {
    const j = i + d;
    if (j < 0 || j >= tower.tiers.length) return;
    const [x] = tower.tiers.splice(i, 1);
    tower.tiers.splice(j, 0, x);
    rebuilt();
    void focusTier(j, d > 0 ? "up" : "down");
  }

  async function usePreset(kind: TowerPresetKind) {
    if (presetBusy || asking) return;
    presetBusy = true;
    try {
      if (tiersOf($state.snapshot(tower) as Tower) !== baseTiers) {
        asking = true;
        try {
          // Tauri's dialog plugin makes confirm asynchronous: always await it.
          if (!(await confirm(t("tower.confirmPreset")))) return;
        } finally {
          asking = false;
        }
      }
      const p = await api.towerPreset(kind, { ...tower.center }, tower.width, tower.base_height);
      tower = { ...p, label: tower.label, rotation_deg: tower.rotation_deg, ...(tower.overhang ? { overhang: tower.overhang } : {}) };
      baseTiers = tiersOf($state.snapshot(tower) as Tower);
      presetWhy = null;
      rebuilt();
    } catch (e) {
      // A preset the core refuses leaves the tower as it was, which OK can
      // still store: a note, not a block, cleared by the next edit (audit ERR-004).
      const r = towerRefusal(e);
      if (!r) {
        notifyError(e, "calc");
        return;
      }
      presetWhy = { text: capital(r.text), detail: r.detail };
    } finally {
      presetBusy = false;
    }
  }

  /**
   * Whether the dialog may close now (Escape, Cancel, the close button, a
   * press beside it): asks first when the user changed anything (audit
   * UX-004, UX-011).
   */
  export async function mayClose(): Promise<boolean> {
    if (asking) return false;
    if (!changed()) return true;
    asking = true;
    try {
      // Tauri's dialog plugin makes confirm asynchronous: always await it.
      return await confirm(t("tower.confirmDiscard"));
    } finally {
      asking = false;
    }
  }

  const deg = (v: number) => `${new Intl.NumberFormat(numberLocale(), { maximumFractionDigits: 1 }).format(roundTo(v, 1))}°`;
  /** A tier's pitch for the table: over 90° it leans outward, said in words (audit UX-006). */
  const pitchText = (r: TowerPreview["result"]["tiers"][number]) => {
    if (r.kind === "wall") return "90°";
    const a = deg(r.pitch_deg);
    return r.depth_sides ? `${a} / ${deg(r.depth_sides.pitch_deg)}` : a;
  };
  const leaning = $derived(!stale && (preview?.result.tiers ?? []).some((x) => x.kind === "roof" && (x.pitch_deg > 90 || (x.depth_sides?.pitch_deg ?? 0) > 90)));

  /** The section sketch: the profile's half-widths over the heights, mirrored, with the shaft below. */
  const sketch = $derived.by(() => {
    const pts = towerSection(tower, preview?.result ?? null);
    if (pts.length < 2) return null;
    const W = 200;
    const H = 220;
    const pad = 12;
    const base = pts[0].z;
    const shaft = Math.max(0.5, (pts[pts.length - 1].z - base) * 0.2);
    const zMin = base - shaft;
    const zMax = maxOf(pts, (p) => p.z);
    const half = Math.max(maxOf(pts, (p) => p.half), 0.01);
    const k = Math.min((W / 2 - pad) / half, (H - 2 * pad) / Math.max(zMax - zMin, 0.01));
    const X = (x: number) => W / 2 + x * k;
    const Y = (z: number) => H - pad - (z - zMin) * k;
    const right = pts.map((p) => `${X(p.half).toFixed(1)},${Y(p.z).toFixed(1)}`);
    const left = [...pts].reverse().map((p) => `${X(-p.half).toFixed(1)},${Y(p.z).toFixed(1)}`);
    const b = pts[0].half;
    // Tier boundaries: a level line at every tier's top.
    const levels = (preview?.result.tiers ?? []).map((x) => {
      const top = pts.find((p) => Math.abs(p.z - x.top_height) < 1e-6);
      const h = top?.half ?? 0;
      return h > 1e-6 ? `M${X(-h).toFixed(1)},${Y(x.top_height).toFixed(1)}H${X(h).toFixed(1)}` : "";
    });
    return {
      W,
      H,
      roof: `M${right.join("L")}L${left.join("L")}`,
      shaft: `M${X(-b).toFixed(1)},${Y(zMin).toFixed(1)}V${Y(base).toFixed(1)}M${X(b).toFixed(1)},${Y(zMin).toFixed(1)}V${Y(base).toFixed(1)}`,
      levels: levels.join(""),
      axis: `M${X(0)},${pad}V${H - pad}`,
    };
  });
  const shape = $derived(tower.shape ?? "rectangle");
</script>

<div class="dlg" bind:this={root}>
  <h4 class="cap" id="tower-presets-cap">{t("tower.presets")}</h4>
  <div class="presets" role="group" aria-labelledby="tower-presets-cap">
    {#each TOWER_PRESETS as k}
      <button class="preset" disabled={presetBusy} onclick={() => usePreset(k)} data-testid="tower-preset-{k}">
        {t(`tower.preset.${k}`)}
      </button>
    {/each}
  </div>
  <p class="hint">{t("tower.presetHint")}</p>
  {#if presetWhy}
    <p class="note" role="status" data-testid="tower-preset-refused"><i></i><span>{presetWhy.text}{#if presetWhy.detail}<code>{presetWhy.detail}</code>{/if}</span></p>
  {/if}

  <div class="body">
    <!-- Grouped as the object dialogs: what the shaft is, its roof, where it stands. -->
    <div class="groups">
      <label class="name"><span>{t("tower.label")}</span>
        <input type="text" value={tower.label ?? ""} maxlength="200" oninput={(e) => set({ label: (e.target as HTMLInputElement).value })} />
      </label>
      <section class="obj-grp" role="group" aria-labelledby="tower-grp-shaft">
        <h4 class="obj-cap" id="tower-grp-shaft">{t("tower.grpShaft")}</h4>
        <div class="fields">
          <label><span>{t("tower.shape")}</span>
            <select value={shape} onchange={(e) => set({ shape: (e.target as HTMLSelectElement).value as TowerShape })}>
              {#each SHAPES as s}<option value={s}>{t(`tower.shape.${s}`)}</option>{/each}
            </select>
          </label>
          <!-- What the width measures: the shaft's outer size at its foot, where the tower roof starts (no overhang) (UX-001). -->
          <label title={t(shape === "circle" ? "tower.diameterHint" : "tower.widthHint")}><span>{t(shape === "circle" ? "tower.diameter" : "tower.width")}</span>
            <div class="unit"><input type="text" aria-label={t(shape === "circle" ? "tower.diameter" : "tower.width")} use:numeric={{ value: tower.width, step: 0.1, min: 0.1, max: 100, live: true, onchange: (v) => set({ width: v }), onvalidity: validity("width", t(shape === "circle" ? "tower.diameter" : "tower.width")) }} /><em>m</em></div>
          </label>
          {#if shape === "rectangle"}
            <label><span>{t("tower.depth")}</span>
              <div class="unit"><input type="text" use:numeric={{ value: tower.depth ?? tower.width, step: 0.1, min: 0.1, max: 100, live: true, onchange: (v) => set({ depth: v }), onvalidity: validity("depth", t("tower.depth")) }} /><em>m</em></div>
            </label>
          {/if}
          {#if shape === "polygon"}
            <label><span>{t("tower.sides")}</span>
              <div class="unit"><input type="text" use:numeric={{ value: tower.sides ?? 8, step: 1, integer: true, min: 3, max: 64, live: true, onchange: (v) => set({ sides: Math.round(v) }), onvalidity: validity("sides", t("tower.sides")) }} /></div>
            </label>
          {/if}
          {#if shape !== "circle"}
            <label><span>{t("tower.cornerRadius")}</span>
              <div class="unit"><input type="text" use:numeric={{ value: tower.corner_radius ?? 0, step: 0.05, min: 0, max: 50, live: true, onchange: (v) => set({ corner_radius: v }), onvalidity: validity("corner", t("tower.cornerRadius")) }} /><em>m</em></div>
            </label>
          {/if}
        </div>
      </section>
      <section class="obj-grp" role="group" aria-labelledby="tower-grp-roof">
        <h4 class="obj-cap" id="tower-grp-roof">{t("tower.grpRoof")}</h4>
        <div class="fields">
          <label class="tall"><span>{t("tower.baseHeight")}</span>
            <div class="unit"><input type="text" use:numeric={{ value: tower.base_height, step: 0.1, min: 0, max: 1000, live: true, onchange: (v) => set({ base_height: v }), onvalidity: validity("base", t("tower.baseHeight")) }} /><em>m</em></div>
          </label>
          <!-- The tower roof's own eave beyond the shaft, as a wall's overhang (core `Tower::overhang`, UX-001). -->
          <label title={t("tower.overhangHint")}><span>{t("edge.overhang")}</span>
            <div class="unit"><input type="text" aria-label={t("tower.overhang")} use:numeric={{ value: tower.overhang ?? 0, step: 0.05, min: 0, max: 10, live: true, onchange: (v) => set({ overhang: v }), onvalidity: validity("overhang", t("edge.overhang")) }} /><em>m</em></div>
          </label>
        </div>
      </section>
      <section class="obj-grp" role="group" aria-labelledby="tower-grp-plan">
        <h4 class="obj-cap" id="tower-grp-plan">{t("place.plan")}</h4>
        <div class="fields">
          <label><span>{t("tower.centerX")}</span>
            <div class="unit"><input type="text" use:numeric={{ value: tower.center.x, step: 0.05, spinner: false, live: true, onchange: (v) => set({ center: { ...tower.center, x: v } }), onvalidity: validity("cx", t("tower.centerX")) }} /><em>m</em></div>
          </label>
          <label><span>{t("tower.centerY")}</span>
            <div class="unit"><input type="text" use:numeric={{ value: tower.center.y, step: 0.05, spinner: false, live: true, onchange: (v) => set({ center: { ...tower.center, y: v } }), onvalidity: validity("cy", t("tower.centerY")) }} /><em>m</em></div>
          </label>
          <label><span>{t("tower.rotation")}</span>
            <div class="unit"><input type="text" use:numeric={{ value: tower.rotation_deg ?? 0, step: 5, min: -360, max: 360, live: true, onchange: (v) => set({ rotation_deg: v }), onvalidity: validity("rotation", t("tower.rotation")) }} /><em>°</em></div>
          </label>
        </div>
      </section>
    </div>

    <figure class="view">
      <figcaption>{t("tower.preview")}</figcaption>
      {#if sketch}
        <svg viewBox="0 0 {sketch.W} {sketch.H}" aria-hidden="true" class:stale>
          <path class="axis" d={sketch.axis} />
          <path class="shaft" d={sketch.shaft} />
          <path class="levels" d={sketch.levels} />
          <path class="roof" d={sketch.roof} />
        </svg>
      {:else}
        <div class="empty"></div>
      {/if}
      {#if preview && !stale}
        <dl class="facts" data-testid="tower-facts">
          <div><dt>{t("tower.roofArea")}</dt><dd>{m2(preview.roof_area)}</dd></div>
          {#if preview.wall_area >= 0.005}<div><dt>{t("tower.wallArea")}</dt><dd>{m2(preview.wall_area)}</dd></div>{/if}
          <div><dt>{t("tower.topHeight")}</dt><dd>{m(preview.result.top_height)}</dd></div>
        </dl>
      {/if}
    </figure>
  </div>

  <div class="tiers-head">
    <h4 class="cap">{t("tower.tiers")}</h4>
    <button class="btn sm" disabled={tower.tiers.length >= MAX_TIERS} title={tower.tiers.length >= MAX_TIERS ? capital(t("prob.tower_tiers")) : undefined} onclick={addTier}><Icon name="plus" size={15} />{t("tower.addTier")}</button>
  </div>
  <p class="hint">{t("tower.bulgeHint")}</p>
  {#key rev}
    <div class="tiers" role="table" aria-label={t("tower.tiers")} bind:this={table}>
      <div class="tr th" role="row">
        <span role="columnheader">#</span>
        <span role="columnheader">{t("tower.rise")}</span>
        <span role="columnheader">{t("tower.topWidth")}</span>
        <span role="columnheader">{t("tower.bulge")}</span>
        <span role="columnheader">{t("edge.material")}</span>
        <span role="columnheader">{t("tower.pitch")}</span>
        <span role="columnheader"></span>
      </div>
      <!-- Top tier first, as the tower is seen (Results and the breakdown list them the same way). -->
      {#each tower.tiers.map((x, i) => ({ x, i })).reverse() as { x, i } (i)}
        {@const r = stale ? undefined : preview?.result.tiers[i]}
        {@const lean = !!r && r.kind === "roof" && (r.pitch_deg > 90 || (r.depth_sides?.pitch_deg ?? 0) > 90)}
        <div class="tr" class:bad={badTier === i} role="row" data-testid="tower-tier" data-tier={i}>
          <span class="no" role="cell">{i + 1}</span>
          <span role="cell"><span class="unit"><input type="text" aria-label="{t('tower.tierN', { n: i + 1 })}: {t('tower.rise')}" use:numeric={{ value: x.rise, step: 0.1, min: 0, max: 100, live: true, onchange: (v) => setTier(i, { rise: v }), onvalidity: validity(`t${i}.rise`, `${t("tower.tierN", { n: i + 1 })}, ${t("tower.rise")}`) }} /><em>m</em></span></span>
          <span role="cell"><span class="unit"><input type="text" aria-label="{t('tower.tierN', { n: i + 1 })}: {t('tower.topWidth')}" use:numeric={{ value: x.top_width, step: 0.1, min: 0, max: 200, live: true, onchange: (v) => setTier(i, { top_width: v }), onvalidity: validity(`t${i}.top`, `${t("tower.tierN", { n: i + 1 })}, ${t("tower.topWidth")}`) }} /><em>m</em></span></span>
          <span role="cell"><span class="unit"><input type="text" aria-label="{t('tower.tierN', { n: i + 1 })}: {t('tower.bulge')}" use:numeric={{ value: x.bulge ?? 0, step: 0.05, min: -100, max: 100, live: true, onchange: (v) => setTier(i, { bulge: v }), onvalidity: validity(`t${i}.bulge`, `${t("tower.tierN", { n: i + 1 })}, ${t("tower.bulge")}`) }} /><em>m</em></span></span>
          <span role="cell">
            <select aria-label="{t('tower.tierN', { n: i + 1 })}: {t('edge.material')}" value={x.material ?? 2} onchange={(e) => setTier(i, { material: +(e.target as HTMLSelectElement).value })}>
              {#each materialIds(project) as mt}<option value={mt}>{materialName(project, mt)}</option>{/each}
            </select>
          </span>
          {#if r && r.kind === "roof" && x.top_width !== bottomWidth(i)}
            <!-- A tier that narrows or widens: its pitch sets the rise (UX-010); a rectangle's other sides' pitch follows. -->
            <span role="cell" class="pitch" title={lean ? t("tower.pitchHint") : t("tower.pitchEdit")}>
              <span class="unit"><input type="text" data-testid="tower-tier-pitch" aria-label="{t('tower.tierN', { n: i + 1 })}: {t('tower.pitch')}" use:numeric={{ value: +r.pitch_deg.toFixed(1), step: 1, min: 0.1, max: 179.9, spinner: false, release: true, onchange: (v) => setPitch(i, v), onvalidity: validity(`t${i}.pitch`, `${t("tower.tierN", { n: i + 1 })}, ${t("tower.pitch")}`) }} /><em>°</em></span>
              {#if r.depth_sides}<span class="ro second" data-testid="tower-tier-pitch2">/ {deg(r.depth_sides.pitch_deg)}</span>{/if}
            </span>
          {:else}
            <span class="ro" role="cell" title={lean ? t("tower.pitchHint") : r?.kind === "wall" ? t("tower.kind.wall") : undefined}>{r ? pitchText(r) : "—"}</span>
          {/if}
          <span class="acts" role="cell">
            <button class="icon-btn" data-act="up" title={t("tower.tierUp", { n: i + 1 })} aria-label={t("tower.tierUp", { n: i + 1 })} disabled={i >= tower.tiers.length - 1} onclick={() => moveTier(i, 1)}><Icon name="up" size={15} /></button>
            <button class="icon-btn" data-act="down" title={t("tower.tierDown", { n: i + 1 })} aria-label={t("tower.tierDown", { n: i + 1 })} disabled={i === 0} onclick={() => moveTier(i, -1)}><Icon name="down" size={15} /></button>
            <button class="icon-btn" data-act="remove" title={t("tower.removeTier", { n: i + 1 })} aria-label={t("tower.removeTier", { n: i + 1 })} disabled={tower.tiers.length <= 1} onclick={(e) => removeTier(i, e)}><Icon name="trash" size={15} /></button>
          </span>
        </div>
      {/each}
    </div>
  {/key}
  {#each [...notes.values()] as n}
    <p class="note" role="status" data-testid="tower-field-note"><i></i><span>{n.label}: {n.why}</span></p>
  {/each}
  {#if leaning}<p class="hint" data-testid="tower-pitch-hint">{t("tower.pitchHint")}</p>{/if}
</div>

<style>
  .dlg {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 6px;
  }
  .preset {
    padding: 7px 4px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    color: var(--text);
    font-size: 12px;
    line-height: 1.2;
    cursor: pointer;
  }
  .preset:hover {
    border-color: var(--accent);
  }
  .preset:focus-visible,
  .icon-btn:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-2);
  }
  .body {
    display: grid;
    grid-template-columns: 1fr 220px;
    gap: 16px;
  }
  .groups {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .name input {
    width: 100%;
  }
  /* Each group keeps its own fields together: a new plan shape reflows only
     the shaft's fields. */
  /* Fields level at their boxes when a long caption takes two lines (app.css, field rows). */
  .fields {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px 12px;
  }
  .fields label {
    width: 124px;
  }
  .fields label.tall {
    width: 260px;
  }
  /* The presets' and tiers' heads: the same caption as the groups (.obj-cap). */
  .cap {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-3);
  }
  label span {
    display: block;
    margin-bottom: 3px;
    font-size: 11.5px;
    color: var(--text-2);
  }
  .fields input,
  .fields select {
    width: 100%;
  }
  select {
    height: 34px;
  }
  .unit {
    position: relative;
    display: block;
  }
  .unit input {
    width: 100%;
    padding-right: 24px;
    font-variant-numeric: tabular-nums;
  }
  .unit em {
    position: absolute;
    right: 8px;
    top: 8px;
    font-style: normal;
    color: var(--text-3);
    font-size: 13px;
  }
  .view {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  figcaption {
    font-size: 11.5px;
    color: var(--text-2);
  }
  svg,
  .empty {
    width: 100%;
    height: 190px;
    background: var(--plan-fill);
    border-radius: 6px;
  }
  .roof {
    fill: color-mix(in srgb, var(--accent) 12%, transparent);
    stroke: var(--accent);
    stroke-width: 1.6;
    stroke-linejoin: round;
  }
  .shaft {
    stroke: var(--text-2);
    stroke-width: 1.4;
  }
  .levels {
    stroke: var(--text-3);
    stroke-width: 1;
  }
  .axis {
    stroke: var(--text-3);
    stroke-dasharray: 3 3;
  }
  .facts {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12.5px;
  }
  .facts div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .facts dt {
    color: var(--text-2);
  }
  .facts dd {
    margin: 0;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .tiers-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
  }
  .btn.sm {
    height: 30px;
    padding: 0 10px;
    font-size: 12.5px;
  }
  .tiers {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 260px;
    overflow-y: auto;
  }
  .tr {
    display: grid;
    grid-template-columns: 24px repeat(3, minmax(78px, 1fr)) minmax(100px, 1.3fr) minmax(72px, 0.9fr) 96px;
    gap: 6px;
    align-items: center;
  }
  .tr select {
    width: 100%;
  }
  .tr.bad .no {
    color: var(--danger);
    font-weight: 600;
  }
  .tr.bad {
    box-shadow: inset 2px 0 0 var(--danger);
  }
  .stale {
    opacity: 0.45;
    filter: grayscale(1);
  }
  .th {
    font-size: 11.5px;
    color: var(--text-2);
  }
  /* The editable pitch over the full cell, a rectangle's second pitch on its
     own line under it, so neither is cut nor spills onto the buttons (audit r3 UI-002). */
  .pitch {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 1px;
    min-width: 0;
  }
  .pitch .unit input {
    padding-right: 16px;
  }
  .pitch .unit em {
    right: 6px;
  }
  .pitch .second {
    font-size: 11px;
    white-space: nowrap;
  }
  .no,
  .ro {
    font-variant-numeric: tabular-nums;
    font-size: 12.5px;
    color: var(--text-2);
  }
  .acts {
    display: flex;
    gap: 2px;
  }
  /* A tier row's move and remove buttons: as tall as the row's fields,
     bottoms on one line (review UI-003). */
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--control-h);
    height: var(--control-h);
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
  }
  .icon-btn:hover:not(:disabled) {
    border-color: var(--border);
  }
  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 12.5px;
    color: var(--text-2);
  }
  .note code {
    display: block;
    margin-top: 2px;
    font: 11.5px/1.4 ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    color: var(--text-3);
    overflow-wrap: anywhere;
  }
  .note i {
    width: 8px;
    height: 8px;
    flex: none;
    background: var(--danger);
  }
  @media (max-width: 760px) {
    .presets {
      grid-template-columns: repeat(3, 1fr);
    }
    /* At 600 px the tier fields drop their ▲▼ (the arrow keys still step)
       and the columns narrow, so every value stays readable; the dialog
       body scrolls, not the table (audit UI-005). */
    .tiers {
      max-height: none;
      overflow: visible;
    }
    .tr {
      grid-template-columns: 18px repeat(3, minmax(54px, 1fr)) minmax(76px, 1fr) minmax(76px, 0.9fr) 94px;
      gap: 4px;
    }
    .tiers :global(.num-spin) {
      display: none;
    }
    .tiers .unit input {
      padding-right: 20px !important;
    }
    .tiers .pitch .unit input {
      padding-right: 14px !important;
      padding-left: 6px;
    }
    .tiers .unit em {
      right: 6px;
    }
    .body {
      grid-template-columns: 1fr;
    }
  }
</style>
