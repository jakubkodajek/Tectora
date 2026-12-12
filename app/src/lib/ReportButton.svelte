<script lang="ts">
  // The top-bar button of the bug report: icon and label, the label hidden
  // at the compact breakpoint (the icon keeps the name for screen readers).
  // While a report is being sent, a thin running line under it.
  // Beside it a small count of the reports that wait to be sent (nothing
  // when none wait); it opens their list.
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";
  import { reportSending } from "./bugreport";
  import { openReport, outboxIndicator, report } from "./report.svelte";

  const waiting = $derived(outboxIndicator());
  /**
   * A report the dialog handed over is on its way, or a queued one is being
   * uploaded right now (also by the background drain or the MCP server): a
   * thin running line under the button, which stays usable.
   */
  const sending = $derived(reportSending(report.pending, report.queue));
</script>

<span class="wrap">
  <button class="report-btn" class:sending aria-busy={report.busy || sending} disabled={report.busy} onclick={openReport} title={sending ? t("report.sending") : t("report.button")} aria-label={t("report.button")}>
    <Icon name="bug" size={16} /><span class="label">{t("report.button")}</span>
    {#if sending}<span class="run" aria-hidden="true"></span>{/if}
  </button>
  {#if waiting.visible}
    <button class="count" onclick={() => (report.listOpen = true)} title={waiting.label} aria-label={waiting.label}>{waiting.count}</button>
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
    height: 30px;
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
    overflow: hidden;
  }
  .run {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: linear-gradient(90deg, transparent, var(--accent), transparent) no-repeat;
    background-size: 40% 100%;
    animation: run 1.2s linear infinite;
  }
  @keyframes run {
    from {
      background-position: -60% 0;
    }
    to {
      background-position: 160% 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .run {
      animation: none;
      background: var(--accent);
      opacity: 0.5;
    }
  }
  .report-btn:disabled {
    opacity: 0.6;
    cursor: progress;
  }
  .report-btn:hover:not(:disabled) {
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
  }
</style>
