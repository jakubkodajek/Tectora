<script lang="ts">
  // The findings panel of the AI tab (plan check-session, design 7): the
  // state of the job's independent check, its findings with the user's
  // answers, the unsure values from the drawing, End check and Allow another
  // fix round. Everything shown comes from the core's status (`check_status`,
  // MCP `get_check`); the editor reads it and runs the user's acts. Minimal
  // and technical: small status marks on a neutral surface, codes and
  // drawing references in monospace. An AI's sentences are shown as text.
  import { t } from "./i18n.svelte";
  import { pressKeepingFocus } from "./press";
  import { findingRows, panelState, unsureRows, type RowSelect } from "./checkpanel";
  import type { CheckSessionStatus, Project } from "./types";

  let {
    status,
    error = null,
    project,
    busy = false,
    ondecide,
    onconfirm,
    onend,
    onallow,
    onselect,
    onhover,
  }: {
    status: CheckSessionStatus | null;
    /** The read failed: the core's error (its `code` is shown). */
    error?: unknown;
    project: Project;
    /** One of the user's acts is with the core: the buttons wait for it. */
    busy?: boolean;
    ondecide: (finding: number, decision: "confirmed" | "dismissed" | null) => void | Promise<void>;
    onconfirm: (reading: number, confirmed: boolean) => void | Promise<void>;
    onend: () => void | Promise<void>;
    onallow: () => void | Promise<void>;
    /** Selects a row's wall or object in the plan. */
    onselect: (s: NonNullable<RowSelect>) => void;
    /** A row is under the pointer or has the focus (its mark is highlighted), or none (null). */
    onhover?: (key: string | null) => void;
  } = $props();

  const head = $derived(panelState(status, error ?? undefined));
  const rows = $derived(findingRows(status, project));
  const unsure = $derived(unsureRows(status));
  const headId = `ck-head-${Math.random().toString(36).slice(2)}`;
  let box: HTMLElement | undefined = $state();

  /** Runs one of the user's acts; from the keyboard the focus stays in the panel when its button goes. */
  const press = (run: () => void | Promise<void>) => {
    if (busy) return;
    void pressKeepingFocus(run, () => box);
  };
</script>

{#if !head.hidden}
  <section class="ck" aria-labelledby={headId} aria-busy={busy} tabindex="-1" bind:this={box} data-state={head.kind}>
    <div class="head">
      <i class="mark {head.kind}" aria-hidden="true"></i>
      <h4 id={headId}>{t("ck.title")}</h4>
      {#if head.round}<span class="round">{head.round}</span>{/if}
    </div>
    {#each head.lines as line}
      <p class="line">{line}</p>
    {/each}
    {#if head.code}<p class="line"><code>{head.code}</code></p>{/if}
    {#if head.canEnd || head.canAllow}
      <div class="acts">
        {#if head.canEnd}
          <button class="btn sm" aria-disabled={busy} onclick={() => press(onend)}>{t("ck.end")}</button>
        {/if}
        {#if head.canAllow}
          <button class="btn sm" aria-disabled={busy} onclick={() => press(onallow)}>{t("ck.allowRound")}</button>
        {/if}
      </div>
    {/if}

    {#if head.kind !== "failed"}
      {#if rows.length || (head.kind !== "none" && head.kind !== "open")}
        <h5>{t("ck.findings", { n: rows.length })}</h5>
      {/if}
      {#if rows.length}
        <ul class="rows">
          {#each rows as r (r.key)}
            <li
              class="row"
              class:settled={!r.open && !r.decision}
              data-finding={r.id}
              data-decision={r.decision ?? ""}
              onpointerenter={() => onhover?.(r.key)}
              onpointerleave={() => onhover?.(null)}
              onfocusin={() => onhover?.(r.key)}
              onfocusout={() => onhover?.(null)}
            >
              <div class="meta">
                <i class="mark sev {r.severityCode}" aria-hidden="true"></i>
                <code>#{r.id}</code>
                <span>{r.severity}</span>
                {#if r.item}<span class="item">{r.item}</span>{/if}
              </div>
              <p class="txt">{r.text}</p>
              {#if r.target}
                <div class="where">
                  {#if r.select}
                    {@const sel = r.select}
                    <button class="link" data-action="select" onclick={() => onselect(sel)}>{r.target}</button>
                  {:else}
                    <span>{r.target}</span>
                  {/if}
                  {#if r.state}<small class="state">{r.state}</small>{/if}
                </div>
              {/if}
              {#if r.drawing}<code class="ref">{r.drawing}</code>{/if}
              {#if r.values}<span class="values">{r.values}</span>{/if}
              {#if r.recheck || r.notes.length}
                <small class="notes">{[r.recheck, ...r.notes].filter(Boolean).join(" · ")}</small>
              {/if}
              <div class="acts">
                {#if r.decision}
                  <span class="decided">{r.decisionText}</span>
                  <button class="btn sm ghost" aria-disabled={busy} onclick={() => press(() => ondecide(r.id, null))}>{t("ck.undo")}</button>
                {:else}
                  <button class="btn sm" aria-disabled={busy} onclick={() => press(() => ondecide(r.id, "confirmed"))}>{t("ck.confirm")}</button>
                  <button class="btn sm ghost" aria-disabled={busy} onclick={() => press(() => ondecide(r.id, "dismissed"))}>{t("ck.dismiss")}</button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      {:else if head.kind !== "none" && head.kind !== "open"}
        <p class="sub">{t("ck.none")}</p>
      {/if}

      {#if unsure.length}
        <h5>{t("ck.unsure", { n: unsure.length })}</h5>
        <ul class="rows">
          {#each unsure as u (u.key)}
            <li
              class="row"
              data-unsure={u.reading}
              data-confirmed={String(u.confirmed)}
              onpointerenter={() => onhover?.(u.key)}
              onpointerleave={() => onhover?.(null)}
              onfocusin={() => onhover?.(u.key)}
              onfocusout={() => onhover?.(null)}
            >
              <div class="meta">
                <i class="mark unsure" class:ok={u.confirmed} aria-hidden="true"></i>
                <span>{u.label}</span>
                <span class="values">{u.value}</span>
              </div>
              {#if u.note}<p class="txt sub">{u.note}</p>{/if}
              <div class="acts">
                {#if u.confirmed}
                  <span class="decided">{t("ck.confirmed")}</span>
                  <button class="btn sm ghost" aria-disabled={busy} onclick={() => press(() => onconfirm(u.reading, false))}>{t("ck.undo")}</button>
                {:else}
                  <button class="btn sm" aria-disabled={busy} onclick={() => press(() => onconfirm(u.reading, true))}>{t("ck.unsureConfirm")}</button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </section>
{/if}

<style>
  .ck {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 12.5px;
    min-width: 0;
  }
  .ck:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 8px;
  }
  h4 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-3);
  }
  .round {
    margin-left: auto;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  h5 {
    margin: 6px 0 0;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-2);
  }
  p {
    margin: 0;
  }
  .line,
  .txt {
    overflow-wrap: anywhere;
  }
  .sub {
    color: var(--text-2);
  }
  code {
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11.5px;
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 6px 0 2px;
    border-top: 1px solid var(--border);
    min-width: 0;
  }
  .row.settled .txt {
    color: var(--text-2);
  }
  .meta,
  .where {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    color: var(--text-2);
    min-width: 0;
  }
  .item {
    color: var(--text-3);
  }
  .values {
    font-variant-numeric: tabular-nums;
    color: var(--text-2);
  }
  .notes,
  .state,
  .decided {
    color: var(--text-2);
    font-size: 12px;
  }
  .decided {
    font-weight: 600;
  }
  .mark {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--text-3);
  }
  .mark.open,
  .mark.fix,
  .mark.handed_over,
  .mark.incomplete,
  .mark.sev.error,
  .mark.sev.warning,
  .mark.unsure {
    background: var(--ai);
  }
  .mark.passed,
  .mark.unsure.ok {
    background: var(--ok);
  }
  .mark.failed {
    background: var(--danger);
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
    overflow-wrap: anywhere;
  }
  .link:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  /* A label that wraps (German) makes the button taller, never runs over its border. */
  .btn.sm {
    height: auto;
    min-height: 26px;
    padding: 3px 9px;
    font-size: 12.5px;
    line-height: 1.3;
    white-space: normal;
    text-align: left;
  }
  .btn[aria-disabled="true"] {
    opacity: 0.6;
    cursor: default;
  }
</style>
