<script lang="ts">
  // Export of a finished roof: the plan sheet (dimensions, areas, pitches)
  // as PDF, PNG or image on the clipboard, and the text list that the price
  // sheet in Excel reads, with a copy button. Both come from
  // tectora_core::export, so the MCP tools export_plan and export_list give
  // the same output.
  import { roundTo } from "./format";
  import { save } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { safeFileName } from "./filename";
  import Icon from "./Icon.svelte";
  import { api, type ListSummary } from "./api";
  import { exportPreview, stampNow } from "./exportlist";
  import { sequence } from "./latest";
  import { numberLocale, t } from "./i18n.svelte";
  import { lineName, lineNames } from "./linecodes";
  import { materialName } from "./materials";
  import { notify, notifyError } from "./notify.svelte";
  import type { Project } from "./types";

  let { project, title, onclose }: { project: Project; title: string; onclose: () => void } = $props();

  const stamp = stampNow();
  let list = $state("");
  let svg = $state("");
  /** The list as numbers, shown translated; `list` stays the price sheet's text (UX-003). */
  let summary = $state<ListSummary | null>(null);
  let failed = $state(false);
  /**
   * A preview of the job as it is now is out: what is shown is the job
   * before the last change, greyed, and Copy, PNG and PDF wait for the
   * answer, so they never hand on a roof the job no longer has (audit r24
   * ERR-2303).
   */
  let pending = $state(true);
  let copied = $state<"list" | "image" | null>(null);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;

  /**
   * The preview follows the job live (an AI save while the dialog is open):
   * only the newest preview's answer is shown, so a slow answer of the old
   * job never replaces the new one (audit 2026-11-24 ERR-1902).
   */
  const previews = sequence();
  $effect(() => {
    const k = previews.next();
    pending = true;
    exportPreview($state.snapshot(project) as Project, title, stamp)
      .then((r) => {
        if (!previews.current(k)) return;
        list = r.list;
        svg = r.svg;
        summary = r.summary ?? null;
        failed = false;
        pending = false;
      })
      .catch((e) => {
        if (!previews.current(k)) return;
        // The list and plan of the roof before are no longer the job's: they
        // go, so Copy, PNG and PDF cannot hand them on (r23 ERR-2202).
        list = "";
        svg = "";
        summary = null;
        failed = true;
        pending = false;
        notifyError(e, "export");
      });
    return () => clearTimeout(copiedTimer);
  });
  $effect(() => () => previews.bump());

  /** A length or area with the list's decimals, in the UI language. */
  const fix = (v: number) =>
    new Intl.NumberFormat(numberLocale(), { minimumFractionDigits: summary?.decimals ?? 3, maximumFractionDigits: summary?.decimals ?? 3 }).format(
      Math.abs(v) < 5e-7 ? 0 : roundTo(v, summary?.decimals ?? 3),
    );
  const deg = (v: number) => `${new Intl.NumberFormat(numberLocale(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(roundTo(v, 2))}°`;

  const svgUrl = $derived(svg ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}` : "");
  const baseName = $derived(safeFileName(project.name || title, "roof"));

  function flash(what: "list" | "image") {
    copied = what;
    clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => (copied = null), 1800);
  }

  async function copyList() {
    if (pending) return;
    try {
      await navigator.clipboard.writeText(list);
      flash("list");
    } catch (e) {
      notifyError(e, "export");
    }
  }

  /** The sheet as PNG at 2× its A4 size in points (about 1684 × 1190 px). */
  async function png(): Promise<Blob> {
    const img = new Image();
    img.src = svgUrl;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(img.naturalWidth * 2);
    canvas.height = Math.round(img.naturalHeight * 2);
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("canvas 2d context unavailable");
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    return new Promise((ok, err) => canvas.toBlob((b) => (b ? ok(b) : err(new Error("PNG encoding failed"))), "image/png"));
  }

  async function copyImage() {
    if (pending) return;
    try {
      // The ClipboardItem gets the promise so Safari (WKWebView) keeps the
      // user gesture while the PNG is rendered.
      await navigator.clipboard.write([new ClipboardItem({ "image/png": png() })]);
      flash("image");
    } catch (e) {
      notifyError(e, "export");
    }
  }

  async function savePng() {
    if (pending) return;
    const path = await save({ defaultPath: `${baseName}.png`, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!path) return;
    try {
      const bytes = new Uint8Array(await (await png()).arrayBuffer());
      await api.savePng(path, Array.from(bytes));
      notify({ kind: "info", title: t("export.saved"), message: path });
    } catch (e) {
      notifyError(e, "export");
    }
  }

  async function savePdf() {
    if (pending) return;
    const path = await save({ defaultPath: `${baseName}.pdf`, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (!path) return;
    try {
      await api.exportPlanFile($state.snapshot(project) as Project, stamp, path, lineNames());
      notify({ kind: "info", title: t("export.saved"), message: path });
    } catch (e) {
      notifyError(e, "export");
    }
  }
</script>

<Modal title={t("export.title")} width={980} {onclose}>
  <!-- The text for the Excel price sheet is the main use: first, with the primary button (UX-004). -->
  <section class="list" class:pending={pending && !!list} aria-busy={pending}>
    <div class="head">
      <h3>{t("export.list")}{#if pending && list}<small class="stale" role="status" data-testid="export-stale">{t("res.calculating")}</small>{/if}</h3>
      <button class="btn sm primary" disabled={!list || pending} onclick={copyList} title={t("export.copyListHint")}>
        <Icon name={copied === "list" ? "check" : "copy"} size={14} />{copied === "list" ? t("export.copied") : t("export.copyList")}
      </button>
    </div>
    <p class="muted">{t("export.listHint")}</p>
    {#if summary}
      <!-- What the copied text says, in the UI language; the text itself
           keeps the price sheet's words (UX-003). -->
      <div class="sum" data-testid="export-summary">
        <div>
          <table>
            <caption>{t("export.sumFaces")}</caption>
            <thead>
              <tr><th>{t("export.colFace")}</th><th class="v">{t("export.colPitch")}</th><th class="v">{t("export.colArea")}</th><th class="v">{t("export.colDeducted")}</th><th class="v">{t("export.colRafter")}</th></tr>
            </thead>
            <tbody>
              {#each summary.faces as f}
                <tr>
                  <td class="mono">{f.name}</td>
                  <td class="v">{deg(f.pitch)}</td>
                  <td class="v">{fix(f.area)} m²</td>
                  <td class="v">{f.deducted > 5e-7 ? `−${fix(f.deducted)} m²` : ""}</td>
                  <td class="v">{f.rafter != null ? `${fix(f.rafter)} m` : ""}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          {#if summary.windows.length}
            <table>
              <caption>{t("export.sumWindows")}</caption>
              <tbody>
                {#each summary.windows as w}
                  <tr><td class="mono">{w.face}</td><td class="v">{fix(w.width)} × {fix(w.height)} m</td></tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>
        <div>
          {#if summary.wall_area != null || summary.materials.length}
            <table>
              <caption>{t("export.sumAreas")}</caption>
              <tbody>
                {#if summary.wall_area != null}<tr><td>{t("export.wallArea")}</td><td class="v">{fix(summary.wall_area)} m²</td></tr>{/if}
                {#each summary.materials as mat}
                  <tr><td>{materialName(project, mat.material)}</td><td class="v">{fix(mat.area)} m²</td></tr>
                {/each}
              </tbody>
            </table>
          {/if}
          <table>
            <caption>{t("export.sumLines")}</caption>
            <tbody>
              {#each summary.lines as l}
                <tr><td class="mono code">{l.code}</td><td>{lineName(l.code)}</td><td class="v">{fix(l.length)} m</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    {/if}
    <details class="raw" open={!summary}>
      <summary>{t("export.rawText")}</summary>
      <p class="muted">{t("export.rawNote")}</p>
      <pre data-testid="export-list">{list}</pre>
    </details>
  </section>

  <section class="sheet" class:pending={pending && !!svg} aria-busy={pending}>
    <div class="head">
      <h3>{t("export.plan")}</h3>
      <div class="actions">
        <button class="btn sm" disabled={!svg || pending} onclick={copyImage} title={t("export.copyImageHint")}>
          <Icon name={copied === "image" ? "check" : "copy"} size={14} />{copied === "image" ? t("export.copied") : t("export.copyImage")}
        </button>
        <button class="btn sm" disabled={!svg || pending} onclick={savePng}><Icon name="download" size={14} />PNG</button>
        <button class="btn sm" disabled={!svg || pending} onclick={savePdf}><Icon name="download" size={14} />PDF</button>
      </div>
    </div>
    <div class="paper">
      {#if svgUrl}
        <img src={svgUrl} alt={t("export.plan")} />
      {:else}
        <span class="muted">{failed ? t("export.failed") : "…"}</span>
      {/if}
    </div>
  </section>

  {#snippet footer()}
    <button class="btn" onclick={onclose}>{t("common.close")}</button>
  {/snippet}
</Modal>

<style>
  /* The job before the last change while its preview is out (ERR-2303). */
  .pending .sum,
  .pending pre,
  .pending .paper {
    opacity: 0.6;
  }
  .stale {
    margin-left: 10px;
    color: var(--text-2);
    font-size: 12px;
    font-weight: 600;
  }
  section + section {
    margin-top: 18px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 8px;
  }
  h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .btn :global(svg) {
    margin-right: 4px;
  }
  .paper {
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-2);
    padding: 8px;
    display: grid;
    place-items: center;
    min-height: 200px;
  }
  .paper img {
    width: 100%;
    height: auto;
    display: block;
    box-shadow: var(--shadow);
  }
  .muted {
    color: var(--text-2);
    font-size: 12px;
    margin: 0 0 6px;
  }
  .sum {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    gap: 8px 20px;
    max-height: 260px;
    overflow: auto;
    padding: 4px 2px;
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }
  @media (max-width: 760px) {
    .sum {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  caption {
    text-align: left;
    padding: 8px 0 4px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-2);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
  }
  th {
    font-weight: 500;
    font-size: 11.5px;
    color: var(--text-2);
    text-align: left;
    padding: 2px 6px 4px 0;
    white-space: nowrap;
  }
  td {
    padding: 3px 6px 3px 0;
    border-bottom: 1px solid var(--border);
  }
  .v {
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .mono {
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11.5px;
  }
  .code {
    width: 36px;
    font-weight: 700;
  }
  .raw {
    margin-top: 10px;
  }
  .raw summary {
    cursor: pointer;
    font-size: 12px;
    color: var(--text-2);
    margin-bottom: 6px;
  }
  .raw summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  pre {
    margin: 0;
    max-height: 260px;
    overflow: auto;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--text);
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11.5px;
    line-height: 1.45;
    white-space: pre;
  }
</style>
