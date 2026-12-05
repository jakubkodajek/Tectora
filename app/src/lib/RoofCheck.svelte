<script lang="ts" module>
  import type { Project, RoofCheck } from "./types";
  import type { Described } from "./errors";

  /** The last check of a job and the project it ran on, kept by the editor while the Results tab is closed. */
  export interface CheckState {
    answer: RoofCheck | null;
    ranWith: Project | null;
    /** Which drawings of the evidence were attached when the check ran (`attachedSheets`); null when unknown. */
    filesRan: string | null;
    running: boolean;
    error: Described | null;
  }

  export const noCheck = (): CheckState => ({ answer: null, ranWith: null, filesRan: null, running: false, error: null });
</script>

<script lang="ts">
  // The roof check in the Results tab (ADR 0010): run on demand, the core's
  // answer (`roof_check`, the same as MCP `check_roof`) grouped with
  // warnings first and the ok items folded. Minimal and technical: small
  // status marks on a neutral surface, numbers in the rows' sentences.
  import { api } from "./api";
  import { describeError } from "./errors";
  import { t } from "./i18n.svelte";
  import { attachedSheets, countLine, isStale, itemText, rowsOf } from "./roofcheck";
  import { sequence } from "./latest";
  import type { Attachment, CheckItem, CheckTarget } from "./types";

  let {
    id,
    project,
    check = $bindable(noCheck()),
    onselect,
  }: {
    id: string;
    project: Project;
    check?: CheckState;
    /** Selects a wall (or the first wall of a building) in the plan. */
    onselect?: (part: number, edge: number) => void;
  } = $props();

  let showOk = $state(false);
  const groups = $derived(check.answer ? rowsOf(check.answer) : []);
  const okCount = $derived(groups.reduce((n, g) => n + g.ok.length, 0));
  /** The job's files as listed last (null: not listed yet or the listing failed). */
  let files = $state<Attachment[] | null>(null);
  // The answer stays marked stale while a new check runs (ERR-001): the mark
  // goes when the new answer is in.
  const stale = $derived(
    isStale(check.ranWith, project, check.filesRan, files === null ? null : attachedSheets(project, files)),
  );
  const headId = `chk-head-${Math.random().toString(36).slice(2)}`;

  /** Only the newest listing counts, and only for this job. */
  const reads = sequence();
  async function listFiles(): Promise<Attachment[] | null> {
    const k = reads.next();
    const of = id;
    let listed: Attachment[] | null = null;
    try {
      listed = await api.listAttachments(of);
    } catch {
      // A failed listing is no change: the check itself says why it could not read the files.
      listed = null;
    }
    if (reads.current(k) && of === id) files = listed;
    return listed;
  }

  // The attachments are the check's other input (ERR-001): they change
  // outside the project (the files panel, the AI, the file manager), so they
  // are listed again while an answer is shown, every few seconds and when the
  // window gets the focus.
  $effect(() => {
    if (!check.answer) return;
    void listFiles();
    const timer = setInterval(() => void listFiles(), 2000);
    const onFocus = () => void listFiles();
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  });

  async function run() {
    if (check.running) return;
    const ran = $state.snapshot(project) as Project;
    check = { ...check, running: true, error: null };
    try {
      const listed = await listFiles();
      const answer = await api.roofCheck(id, ran);
      check = { answer, ranWith: ran, filesRan: listed === null ? null : attachedSheets(ran, listed), running: false, error: null };
    } catch (e) {
      check = { ...check, running: false, error: describeError(e) };
    }
  }

  /** The wall a row points at, when the plan has it. */
  function wallOf(target: CheckTarget | undefined): [number, number] | null {
    const part = target?.part;
    if (part === undefined || !project.parts[part]) return null;
    const wall = target?.wall ?? target?.walls?.[0] ?? 0;
    return project.parts[part].edges[wall] ? [part, wall] : null;
  }
</script>

{#snippet row(item: CheckItem)}
  {@const at = wallOf(item.target)}
  <li class="row" data-status={item.status} data-code={item.code}>
    <i class="mark {item.status}" title={t(`chk.status.${item.status}`)}></i>
    <span class="txt">
      {#if at && onselect}
        <button class="link" onclick={() => onselect?.(at[0], at[1])}>{itemText(item, project)}</button>
      {:else}
        {itemText(item, project)}
      {/if}
      {#if (item.code === "not_calculated" || item.code === "calc_error") && item.detail}<code class="detail">{item.detail}</code>{/if}
      {#if item.on && item.status !== "cannot_check"}<small>{t(`chk.on.${item.on}`)}</small>{/if}
      {#if item.unsure}<small class="unsure">{t("chk.unsure")}</small>{/if}
    </span>
    <span class="sr">{t(`chk.status.${item.status}`)}</span>
  </li>
{/snippet}

<section class="check" aria-labelledby={headId}>
  <div class="head">
    <h4 id={headId}>{t("chk.title")}</h4>
    <!-- aria-disabled, not disabled: a disabled button drops the keyboard focus to the page (UI-002); run() ignores presses while running. -->
    <button class="btn sm" onclick={run} aria-disabled={check.running} aria-busy={check.running}>{check.running ? t("chk.running") : t("chk.run")}</button>
  </div>
  {#if !check.answer && !check.error}
    <p class="hint">{t("chk.hint")}</p>
  {/if}
  {#if check.error}
    <p class="error" role="alert"><i class="mark warning"></i><span>{t("chk.failed")} {check.error.message}</span>{#if check.error.code}<code>{check.error.code}</code>{/if}</p>
    {#if check.error.detail}<p class="error-detail"><code>{check.error.detail}</code></p>{/if}
  {/if}
  {#if check.answer}
    {#if stale}<p class="stale" role="status"><i class="mark cannot_check"></i>{t("chk.stale")}</p>{/if}
    <p class="counts" role="status">{countLine(check.answer)}</p>
    {#if check.answer.counts.unsure > 0}<p class="sub">{t("chk.unsureCount", { n: check.answer.counts.unsure })}</p>{/if}
    {#if check.answer.truncated}<p class="sub">{t("chk.truncated")}</p>{/if}
    {#each groups as g (g.group)}
      {#if g.shown.length > 0 || (showOk && g.ok.length > 0)}
      <div class="group" data-group={g.group}>
        <h5>{t(`chk.group.${g.group}`)}</h5>
        <ul>
          {#each g.shown as item}{@render row(item)}{/each}
          {#if showOk}{#each g.ok as item}{@render row(item)}{/each}{/if}
        </ul>
      </div>
      {/if}
    {/each}
    {#if okCount > 0}
      <button class="btn sm ghost" aria-expanded={showOk} onclick={() => (showOk = !showOk)}>{showOk ? t("chk.hideOk") : t("chk.showOk", { n: okCount })}</button>
    {/if}
  {/if}
</section>

<style>
  .check {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    font-size: 12.5px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  h4 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-3);
  }
  h5 {
    margin: 6px 0 2px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-2);
  }
  p {
    margin: 0;
  }
  .hint,
  .sub {
    color: var(--text-2);
  }
  .counts {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .stale,
  .error {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .error code,
  .error-detail code,
  .txt code.detail {
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11.5px;
    color: var(--text-2);
  }
  .error-detail {
    padding-left: 16px;
    overflow-wrap: anywhere;
  }
  .txt code.detail {
    margin-left: 6px;
  }
  .btn[aria-disabled="true"] {
    opacity: 0.6;
    cursor: default;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* Positioned so the screen-reader text stays inside the dock's scroll box. */
  .row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 3px 0;
  }
  .row .mark {
    margin-top: 0.4em;
  }
  .txt {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .txt small {
    margin-left: 6px;
    color: var(--text-2);
  }
  .txt small.unsure {
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11px;
  }
  .mark {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--text-3);
  }
  .mark.warning {
    background: var(--ai);
  }
  .mark.ok {
    background: var(--ok);
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    text-decoration: underline dotted var(--text-3);
    text-underline-offset: 2px;
  }
  .link:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
