<script lang="ts">
  import { pendingRetryMs } from "./lib/format";
  import { sequence } from "./lib/latest";
  import { onMount } from "svelte";
  import AiConnect from "./lib/AiConnect.svelte";
  import Editor from "./lib/Editor.svelte";
  import Home from "./lib/Home.svelte";
  import SettingsDialog from "./lib/SettingsDialog.svelte";
  import ReportDialog from "./lib/ReportDialog.svelte";
  import ReportOutbox from "./lib/ReportOutbox.svelte";
  import { refreshOutbox } from "./lib/reportqueue";
  import { report } from "./lib/report.svelte";
  import Toasts from "./lib/Toasts.svelte";
  import { api, onAppWarning, onLiveStatus, onOpenFailed, onOpenProject, onProjectsChanged, onReportOutbox, onSettingsChanged } from "./lib/api";
  import { startOpening } from "./lib/startup";
  import { anyWriterOpen } from "./lib/dragsession";
  import { t } from "./lib/i18n.svelte";
  import { actorName, live } from "./lib/live.svelte";
  import { info, notify, notifyError, notifySettingsDamaged, settingsRepaired } from "./lib/notify.svelte";
  import { isBenignError } from "./lib/inflight";
  import { app as appSettings, applySettings, loadSettings, prefs } from "./lib/settings.svelte";
  import FolderRequest from "./lib/FolderRequest.svelte";
  import FileRequest from "./lib/FileRequest.svelte";
  import AiSettingsChange from "./lib/AiSettingsChange.svelte";
  import { openAiChange } from "./lib/settingschange";
  import { hasUnsaved, isBusy, mayLeave } from "./lib/leave";
  import type { BrokenFile, ExampleInfo, LiveStatus, ProjectSummary } from "./lib/types";

  let openId = $state<string | null>(null);
  let projects = $state<ProjectSummary[]>([]);
  let broken = $state<BrokenFile[]>([]);
  let foreign = $state<BrokenFile[]>([]);
  let examples = $state<ExampleInfo[]>([]);
  let dir = $state("");
  let connect = $state(false);
  let settingsOpen = $state(false);

  let pendingTimer: ReturnType<typeof setTimeout> | undefined;
  let pendingTries = 0;

  /** Only the newest listing is shown: two file events in a row can answer out of order (audit 2026-11-24 ERR-1904). */
  const listings = sequence();
  async function refresh() {
    const k = listings.next();
    try {
      const lib = await api.listProjects();
      if (!listings.current(k)) return;
      projects = lib.projects;
      broken = lib.broken;
      foreign = lib.foreign ?? [];
      // A roof over the listing's time budget comes without figures: ask
      // again until they are there (ARCH-001).
      clearTimeout(pendingTimer);
      const pending = lib.projects.some((p) => p.figures_pending);
      const wait = pendingRetryMs(pending, pendingTries);
      pendingTries = pending ? pendingTries + 1 : 0;
      if (wait !== null) pendingTimer = setTimeout(refresh, wait);
    } catch (e) {
      if (listings.current(k)) notifyError(e, "list");
    }
  }

  /** Reads the settings again; an answer older than a newer read or a settings event is dropped. */
  const settingsReads = sequence();
  async function rereadSettings() {
    const k = settingsReads.next();
    const v = await api.getSettings();
    if (settingsReads.current(k)) applySettings(v);
  }

  /**
   * Newest status follow mode has seen. Only statuses written after the app
   * started are followed; the start-up read must not mark a status that is
   * still on its way as an event as seen (a race that kept the app from
   * following under load).
   */
  let followSeen = 0;
  const startedAt = Date.now();

  /**
   * Follow mode: open the job the AI agent saved or asked to show. Reading
   * or calculating a job never switches; while the user draws, places an
   * object, types or has a dialog open, a toast offers to open it instead
   * (UX-001).
   */
  function onLive(s: LiveStatus) {
    const fresh = s.ts_ms > followSeen;
    followSeen = Math.max(followSeen, s.ts_ms);
    if (!live.status || s.ts_ms >= live.status.ts_ms) live.status = s;
    live.now = Date.now();
    if (!fresh || !s.follow || !s.project_id || !prefs.followAi || s.project_id === openId) return;
    const next = s.project_id;
    const who = actorName(s.actor);
    if (isBusy()) {
      notify({
        kind: "info",
        title: t("ai.followOffer", { who }),
        action: { label: t("ai.followOpen"), run: () => openJob(next) },
      });
      return;
    }
    // Follow mode never drops edits that could not be saved; the user stays.
    mayLeave("quiet").then((ok) => {
      if (!ok || openId === next) return;
      openId = next;
      info(t("ai.followed", { who }));
    });
  }

  /** Opens another job (or the library, with null) once the open one may be left. */
  async function openJob(id: string | null) {
    if (id === openId || !(await mayLeave())) return;
    openId = id;
    if (id === null) refresh();
  }

  /** Last resort: anything that slipped through still reaches the user. */
  function onUnexpected(e: unknown) {
    // Browser noise, not a failure (UI-019).
    if (isBenignError(e)) return;
    notifyError(e);
  }

  /** The projects folder changed: reload the library from the new one. The
   * open job belongs to the old folder, so the editor closes (ERR-019). */
  async function libraryChanged() {
    const d = await api.projectsDir().catch(() => dir);
    if (dir && d !== dir) openId = null;
    dir = d;
    refresh();
  }

  async function closeGuard(): Promise<() => void> {
    if ((window as unknown as { __TECTORA_PREVIEW__?: boolean }).__TECTORA_PREVIEW__) {
      // Browser preview: a page unload cannot wait for a save, only warn.
      const onUnload = (e: BeforeUnloadEvent) => {
        if (hasUnsaved()) e.preventDefault();
      };
      window.addEventListener("beforeunload", onUnload);
      return () => window.removeEventListener("beforeunload", onUnload);
    }
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      return await getCurrentWindow().onCloseRequested(async (e) => {
        if (!(await mayLeave())) e.preventDefault();
      });
    } catch {
      return () => {};
    }
  }

  onMount(() => {
    const onError = (e: ErrorEvent) => onUnexpected(e.error ?? e.message);
    const onRejection = (e: PromiseRejectionEvent) => onUnexpected(e.reason);
    window.addEventListener("error", onError);
    window.addEventListener("unhandledrejection", onRejection);
    loadSettings().catch(() => {});
    refresh();
    api.listExamples().then((x) => (examples = x), (e) => notifyError(e, "list"));
    api.projectsDir().then((d) => (dir = d), () => {});
    api.liveStatus().then(
      (s) => {
        if (!s) return;
        if (!live.status || s.ts_ms > live.status.ts_ms) live.status = s;
        if (s.ts_ms < startedAt) followSeen = Math.max(followSeen, s.ts_ms);
      },
      () => {},
    );
    // A damaged settings file is a lasting notice with a way to Settings (UX-302).
    const warn = (w: { code: string }) => (w.code === "settings_unreadable" ? notifySettingsDamaged(w, () => (settingsOpen = true)) : notifyError(w));
    api.startupWarnings().then(
      (ws) => ws.forEach(warn),
      () => {},
    );
    // The same found while running: the folder stays (ERR-401).
    const unWarn = onAppWarning(warn);
    // New or changed designs from the CLI / AI agents appear immediately.
    const un = onProjectsChanged(() => refresh());
    const unLive = onLiveStatus(onLive);
    // Settings changed outside this window (e.g. by an AI agent over MCP).
    // The folder has switched already, so there is nothing to ask: the
    // editor closes and says so (`err.library_changed`, ERR-1105). The ways
    // out that can still ask go through `mayLeave` (HUNT-1201).
    const unSettings = onSettingsChanged((v) => {
      const moved = v.effective.projects_dir !== dir;
      if (!v.effective.settings_error) settingsRepaired();
      settingsReads.bump();
      applySettings(v);
      if (moved) libraryChanged();
    });
    // The bug reports that wait to be sent: read now and when the app says the
    // queue changed (sent, queued, discarded). Never a notice.
    refreshOutbox();
    const unOutbox = onReportOutbox(() => refreshOutbox());
    // A .tectora / .tectorajob file opened from the system (double-click).
    const openFile = (id: string) => {
      refresh();
      openJob(id);
    };
    // Closing the window: the open job is saved first, and edits that cannot
    // be saved are only dropped when the user says so.
    const unClose = closeGuard();
    // Listens for files opened from the system and takes the ones that came
    // in before the window listened, in that order (startup.ts; a failure is
    // told like a failed import, ERR-006).
    const opening = startOpening({
      onOpenProject,
      onOpenFailed,
      takePendingOpen: () => api.takePendingOpen(),
      takeOpenErrors: () => api.takeOpenErrors(),
      open: openFile,
      failed: (e) => notifyError(e, "import"),
    });
    const tick = setInterval(() => (live.now = Date.now()), 5000);
    return () => {
      un.then((f) => f());
      unLive.then((f) => f());
      unSettings.then((f) => f());
      unWarn.then((f) => f());
      unOutbox.then((f) => f());
      opening.stop();
      unClose.then((f) => f());
      clearInterval(tick);
      window.removeEventListener("error", onError);
      window.removeEventListener("unhandledrejection", onRejection);
    };
  });
</script>

<svelte:window
  onkeydown={(e) => {
    // Cmd+, / Ctrl+, opens the settings, as in most desktop apps.
    if ((e.metaKey || e.ctrlKey) && e.key === ",") {
      e.preventDefault();
      // Not while a writer of the job is out (a drag, Revert or the offer
      // put-back): every key is refused then, this one too (HUNT-702,
      // HUNT-1103; this listener runs before the editor's).
      if (anyWriterOpen()) return;
      settingsOpen = true;
    }
  }}
/>

{#if openId}
  {#key openId}
    <Editor
      id={openId}
      onback={() => openJob(null)}
      onconnect={() => (connect = true)}
    />
  {/key}
{:else}
  <Home
    {projects}
    {examples}
    {dir}
    onopen={(id) => (openId = id)}
    onchanged={refresh}
    {broken}
    {foreign}
    onconnect={() => (connect = true)}
    onsettings={() => (settingsOpen = true)}
  />
{/if}

{#if appSettings.view?.settings.folder_request}
  <FolderRequest
    request={appSettings.view.settings.folder_request}
    jobOpen={!!openId}
    onsettings={() => (settingsOpen = true)}
    onanswered={async (moved) => {
      await rereadSettings();
      if (moved) libraryChanged();
    }}
  />
{/if}
{#if appSettings.view?.settings.file_request && !appSettings.view.settings.folder_request}
  <FileRequest
    request={appSettings.view.settings.file_request}
    onanswered={rereadSettings}
    onsettings={() => (settingsOpen = true)}
  />
{/if}
<!-- The card waits while a folder or file request holds the screen: one AI decision at a time (UI-210). -->
{#if openAiChange(appSettings.view?.settings) && !appSettings.view?.settings.folder_request && !appSettings.view?.settings.file_request}
  {@const change = openAiChange(appSettings.view?.settings)!}
  {#key change.id}
    <AiSettingsChange {change} settings={appSettings.view?.settings ?? null} onanswered={applySettings} />
  {/key}
{/if}
{#if settingsOpen}
  <SettingsDialog onclose={() => (settingsOpen = false)} onlibrarychanged={libraryChanged} />
{/if}

{#if report.capture}
  <ReportDialog capture={report.capture} />
{/if}
{#if report.listOpen}
  <ReportOutbox />
{/if}

{#if connect}
  <AiConnect onclose={() => (connect = false)} />
{/if}

<Toasts />
