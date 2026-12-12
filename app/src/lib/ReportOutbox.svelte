<script lang="ts">
  // The reports that wait to be sent: when they were made, which job, what
  // keeps them (a code in monospace, with a text when it is a known one).
  // Send now tries the colleague's own, each row can be saved as a file or
  // discarded (after asking). A report an AI prepared waits here for the
  // colleague's Send on its row, which shows its description and what it
  // holds (round 22 and 23, owner decision 4); "Discard the AI's reports"
  // removes them all after one question. Opened from the count beside the
  // report button or from the AI's notice; the toasts about these reports
  // go when it opens, and the outcome of a Send while it is open is a status
  // line in its footer, never a toast over its buttons (UI-2102, UI-2202).
  import { save } from "@tauri-apps/plugin-dialog";
  import Modal from "./Modal.svelte";
  import { api } from "./api";
  import { heldByAi, outboxRowText, reportToast, sendNowRows, sendNowToast, type OutboxEntry, type ToastPlan } from "./bugreport";
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { i18n, t } from "./i18n.svelte";
  import { dismiss, notify, notifyError, toasts } from "./notify.svelte";
  import { report } from "./report.svelte";
  import { refreshOutbox } from "./reportqueue";

  let busy = $state(false);
  /** The held rows whose whole description is open, by file name (a set: the names are data, ARCH-1301). */
  const whole = new SvelteSet<string>();
  const rows = $derived(report.queue.map((e) => ({ e, text: outboxRowText(e, { sendable: report.sendable }) })));
  // A damaged report can only be saved or discarded: it does not offer Send
  // now (ERR-2102); an AI's report goes only by its row's Send.
  const canSend = $derived(report.sendable === true && sendNowRows(report.queue) > 0);
  const aiRows = $derived(heldByAi(report.queue));
  /** The outcome of the last Send while the list is open (UI-2202), or of a handed-over report that left it (ERR-004). */
  const status = $derived(report.listStatus);
  let list: HTMLUListElement | undefined = $state();

  /** The toasts about reports (the dialog's outcome, a refusal, Send now) would cover this list's buttons. */
  const REPORT_TITLES = ["report.sent", "report.queued", "report.failed", "report.sendingBackground"];
  onMount(() => {
    const titles = REPORT_TITLES.map((k) => t(k));
    for (const toast of [...toasts]) {
      if (toast.key?.startsWith("report:") || titles.includes(toast.title)) dismiss(toast.id);
    }
  });

  // The list closes by itself when nothing is left.
  $effect(() => {
    if (report.listOpen && report.queue.length === 0 && report.outbox.waiting + report.outbox.failed + report.outbox.local === 0) {
      report.listOpen = false;
      // The count that opened the list is gone: the focus goes to the report button.
      tick().then(() => document.querySelector<HTMLElement>(".report-btn")?.focus());
    }
  });

  const close = () => {
    if (!busy) report.listOpen = false;
  };

  const when = (ms: number) => (ms > 0 ? new Date(ms).toLocaleString(i18n.locale) : "");

  /**
   * After a row left (sent or discarded) the focus goes to the first button
   * of the row now in its place, else of the row before, else to the list's
   * Close (UI-2205).
   */
  async function focusAfter(index: number) {
    await tick();
    const items = list ? [...list.querySelectorAll<HTMLElement>(":scope > li")] : [];
    const row = items[Math.min(index, items.length - 1)];
    const target = row?.querySelector<HTMLElement>(".actions button") ?? list?.closest(".modal")?.querySelector<HTMLElement>("header button");
    target?.focus({ preventScroll: true });
  }

  const indexOf = (e: OutboxEntry) => report.queue.findIndex((r) => r.file_name === e.file_name);

  /** A Send's outcome: in the footer while the list stays, a toast when the list closes because nothing is left. */
  function tell(plan: ToastPlan | null) {
    if (!plan) return;
    if (report.queue.length > 0) report.listStatus = { kind: plan.kind, title: plan.title, message: plan.message };
    else notify({ kind: plan.kind, title: plan.title, message: plan.message });
  }

  async function sendNow() {
    if (busy) return;
    busy = true;
    report.listStatus = null;
    let plan: ToastPlan | null = null;
    try {
      plan = sendNowToast(await api.sendBugReports());
    } catch (e) {
      notifyError(e, "report");
    } finally {
      busy = false;
      await refreshOutbox();
      tell(plan);
    }
  }

  /** A row's Send: this one report, also one an AI prepared. */
  async function sendOne(e: OutboxEntry) {
    if (busy) return;
    busy = true;
    report.listStatus = null;
    const at = indexOf(e);
    let plan: ToastPlan | null = null;
    try {
      plan = sendNowToast(await api.sendBugReports(e.file_name), { one: true });
    } catch (err) {
      notifyError(err, "report");
    } finally {
      busy = false;
      await refreshOutbox();
      tell(plan);
      if (!report.queue.some((r) => r.file_name === e.file_name)) await focusAfter(at);
    }
  }

  /** "Discard the AI's reports": every held report after one question. */
  async function discardAi() {
    if (busy) return;
    const names = aiRows.map((r) => r.file_name);
    if (!names.length) return;
    busy = true;
    report.listStatus = null;
    try {
      // Under Tauri's dialog plugin confirm is async: always awaited.
      if (!(await window.confirm(t("report.outbox.discardAiAsk", { count: names.length })))) return;
      for (const name of names) await api.discardBugReport(name);
    } catch (err) {
      notifyError(err, "reportDiscard");
    } finally {
      busy = false;
      await refreshOutbox();
      await focusAfter(0);
    }
  }

  async function saveAs(e: OutboxEntry) {
    if (busy) return;
    busy = true;
    try {
      const chosen = await save({ defaultPath: e.file_name, filters: [{ name: "ZIP", extensions: ["zip"] }] });
      if (typeof chosen !== "string") return;
      const saved = await api.saveQueuedBugReport(e.file_name, chosen);
      const plan = reportToast(saved);
      const showPath = plan.showPath;
      if (showPath) {
        notify({
          kind: plan.kind,
          title: plan.title,
          message: plan.message,
          sticky: true,
          action: { label: t("report.show"), run: () => api.showBugReport(showPath).catch((e) => notifyError(e, "reportShow")) },
        });
      } else {
        notify({ kind: plan.kind, title: plan.title, message: plan.message, sticky: true });
      }
    } catch (err) {
      notifyError(err, "reportSave");
    } finally {
      busy = false;
    }
  }

  async function discard(e: OutboxEntry) {
    if (busy) return;
    // Busy before the question, so a second press does not ask again.
    busy = true;
    const at = indexOf(e);
    let gone = false;
    try {
      // Under Tauri's dialog plugin confirm is async: always awaited.
      if (!(await window.confirm(t("report.outbox.discardAsk")))) return;
      await api.discardBugReport(e.file_name);
      gone = true;
      // Not "sent" when it leaves the list.
      report.pending = report.pending.filter((p) => p.file_name !== e.file_name);
    } catch (err) {
      notifyError(err, "reportDiscard");
    } finally {
      busy = false;
      await refreshOutbox();
      if (gone) await focusAfter(at);
    }
  }
</script>

<Modal title={t("report.outbox.title")} width={600} onclose={close}>
  <ul class="rows" bind:this={list}>
    {#each rows as { e, text } (e.file_name)}
      <li>
        <div class="main">
          <span class="job">{text.job}</span>
          <span class="when">{when(e.created_ms)}</span>
        </div>
        <div class="state">
          <span data-testid={text.sending ? "report-row-sending" : undefined}>{text.state}</span>
          {#if text.madeBy}<span>{text.madeBy}</span>{/if}
          {#if text.error}
            <code>{text.error.code}</code>{#if text.error.text}<span class="why">{text.error.text}</span>{/if}
          {/if}
        </div>
        {#if e.state === "held"}
          {#if text.full && whole.has(e.file_name)}
            <p class="desc full" data-testid="report-desc-full">{text.full}</p>
          {:else if text.description}<p class="desc">{text.description}</p>{/if}
          {#if text.full}
            <!-- The row shows the description's start with "…"; the whole of it
                 can be read before this row's Send (owner decision 6 of audit r24, ARCH-2302). -->
            <button class="link desc-toggle" aria-expanded={whole.has(e.file_name)} onclick={() => (whole.has(e.file_name) ? whole.delete(e.file_name) : whole.add(e.file_name))}>
              {whole.has(e.file_name) ? t("report.outbox.descriptionLess") : t("report.outbox.descriptionAll")}
            </button>
          {/if}
          {#if text.includes}<p class="held">{text.includes}</p>{/if}
          {#if text.hint}<p class="held">{text.hint}</p>{/if}
        {/if}
        {#if text.sending}
          <!-- Its upload runs right now: the toast's thin running line (BUG-3 of the send review). -->
          <div class="progress" role="progressbar" aria-label={text.state}><span></span></div>
        {/if}
        <div class="actions">
          <!-- A report on its way cannot be sent again or discarded (the core answers `busy`); Save as stays. -->
          {#if e.state === "held" && report.sendable === true}
            <button class="btn" aria-disabled={busy || text.sending} onclick={() => !text.sending && sendOne(e)}>{t("report.outbox.send")}</button>
          {/if}
          <button class="btn ghost" aria-disabled={busy} onclick={() => saveAs(e)}>{t("report.outbox.saveAs")}</button>
          <button class="btn ghost" aria-disabled={busy || text.sending} onclick={() => !text.sending && discard(e)}>{t("report.outbox.discard")}</button>
        </div>
      </li>
    {/each}
  </ul>

  {#snippet footer()}
    <!-- Always there, so assistive tech announces what is put in it (ERR-004). -->
    <p class="status" class:idle={!status} role="status" aria-live="polite">
      {#if status}
        <span class="mark" class:err={status.kind === "error"} aria-hidden="true"></span>
        <span>{status.title}</span>{#if status.message}<span class="why">{status.message}</span>{/if}
      {/if}
    </p>
    {#if aiRows.length > 0}
      <button class="btn ghost" aria-disabled={busy} onclick={discardAi}>{t("report.outbox.discardAi")}</button>
    {/if}
    {#if canSend}
      <button class="btn primary" aria-disabled={busy} aria-busy={busy} onclick={sendNow}>{busy ? t("report.sending") : t("report.outbox.sendNow")}</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 2px 12px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border);
  }
  .main {
    display: flex;
    gap: 10px;
    align-items: baseline;
    min-width: 0;
  }
  .job {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .when,
  .state {
    color: var(--text-2);
    font-size: 12.5px;
  }
  .state {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: baseline;
  }
  code {
    font: 12px/1.4 ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  }
  .held {
    grid-column: 1;
    margin: 0;
    color: var(--text-2);
    font-size: 12px;
  }
  .desc {
    grid-column: 1;
    margin: 0;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .desc.full {
    white-space: pre-wrap;
    max-height: 16em;
    overflow-y: auto;
  }
  .desc-toggle {
    grid-column: 1;
    justify-self: start;
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .desc-toggle:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .status {
    flex: 1 1 100%;
    margin: 0;
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    align-items: baseline;
    font-size: 12.5px;
    color: var(--text-2);
    white-space: pre-line;
  }
  .status.idle {
    flex: 0 0 0;
    overflow: hidden;
  }
  .status .mark {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-2);
    flex: none;
    align-self: center;
  }
  .status .mark.err {
    background: var(--danger);
  }
  /* A thin running line, as the toast's: indeterminate, the relay tells no byte progress. */
  .progress {
    grid-column: 1;
    position: relative;
    height: 2px;
    margin: 4px 0 0;
    overflow: hidden;
    border-radius: 1px;
    background: var(--surface-2);
  }
  .progress span {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 35%;
    border-radius: 1px;
    background: var(--accent);
    animation: row-run 1.3s ease-in-out infinite;
  }
  @keyframes row-run {
    from {
      left: -35%;
    }
    to {
      left: 100%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .progress span {
      left: 0;
      width: 100%;
      opacity: 0.45;
      animation: none;
    }
  }
  .actions {
    grid-row: 1 / span 5;
    grid-column: 2;
    display: flex;
    gap: 4px;
    align-items: center;
  }
</style>
