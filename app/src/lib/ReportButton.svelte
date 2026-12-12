<script lang="ts">
  // The top-bar button of the bug report: icon and label, the label hidden
  // at the compact breakpoint (the icon keeps the name for screen readers).
  // While a report is being sent, a thin running line inside it.
  // Beside it a small count of the reports that wait to be sent (nothing
  // when none wait); it opens their list.
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";
  import { reportSending } from "./bugreport";
  import { openReport, outboxIndicator, report } from "./report.svelte";
  import { openReportList } from "./reportqueue";

  const waiting = $derived(outboxIndicator());
  /**
   * A report the dialog handed over is on its way, or a queued one is being
   * uploaded right now (also by the background drain or the MCP server): a
   * thin running line inside the button, which stays usable.
   */
  const sending = $derived(reportSending(report.pending, report.queue));
</script>

<span class="wrap">
  <!-- aria-disabled, not disabled, while the pictures are taken: a disabled
       button drops the focus, and the dialog could not give it back (UI-302). -->
  <button class="report-btn" class:sending aria-busy={report.busy || sending} aria-disabled={report.busy} onclick={() => !report.busy && openReport()} title={sending ? t("report.sending") : t("report.button")} aria-label={t("report.button")}>
    <Icon name="bug" size={16} /><span class="label">{t("report.button")}</span>
    {#if sending}<span class="run" aria-hidden="true"></span>{/if}
  </button>
  {#if waiting.visible}
    <button class="count" onclick={() => openReportList()} title={waiting.label} aria-label={waiting.label}>{waiting.count}</button>
  {/if}
</span>

<style>
  .wrap {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .report-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--control-h);
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--surface);
    color: var(--text-2);
    font-size: 12.5px;
    white-space: nowrap;
    cursor: pointer;
  }
  .report-btn {
    position: relative;
  }
  /*
   * A thin running line inside the pill, inset from its rounded ends so no
   * corner cuts it (UI-304); the toast's look: a faint track and a moving
   * accent segment.
   */
  .run {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 3px;
    height: 2px;
    overflow: hidden;
    border-radius: 1px;
    background: var(--surface-2);
    pointer-events: none;
  }
  .run::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    width: 35%;
    border-radius: 1px;
    background: var(--accent);
    animation: btn-run 1.3s ease-in-out infinite;
  }
  @keyframes btn-run {
    from {
      left: -35%;
    }
    to {
      left: 100%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .run::after {
      left: 0;
      width: 100%;
      opacity: 0.45;
      animation: none;
    }
  }
  .report-btn[aria-disabled="true"] {
    opacity: 0.6;
    cursor: progress;
  }
  .report-btn:hover:not([aria-disabled="true"]) {
    background: var(--surface-2);
    color: var(--text);
  }
  /* A neutral number, not a badge: no colour fill. */
  .count {
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--surface);
    color: var(--text-2);
    font: 12px/1 ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    cursor: pointer;
  }
  .count:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  @media (max-width: 1100px) {
    .label {
      display: none;
    }
    .report-btn {
      padding: 0 9px;
    }
    /* Clear of the 15 px round ends at its height, as long as the icon. */
    .run {
      left: 7px;
      right: 7px;
    }
  }
</style>
