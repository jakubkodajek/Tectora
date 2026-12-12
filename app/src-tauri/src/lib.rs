//! Tectora desktop app: Tauri commands over `tectora-core` plus a watcher
//! that tells the UI when project files change on disk (CLI, MCP, AI agents).

/// Prints to stderr and writes the line to the app log, which a bug report
/// carries (a GUI app has no console to read).
macro_rules! log_err {
    ($($arg:tt)*) => {{
        let message = format!($($arg)*);
        eprintln!("{message}");
        tectora_core::applog::line("ERROR", &message);
    }};
}

mod error;
mod updates;

use std::path::PathBuf;
use std::sync::{Mutex, RwLock, RwLockReadGuard};
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tectora_core::examples::{StandardRoof, standard_roof};
use tectora_core::settings::{self, Settings};
use tectora_core::store::{self, BrokenFile, LiveStatus, Store, USER_ACTOR, card_outlines};
use tectora_core::{
    Project, assistants, bugreport, bundle, checksession, commands, examples, snapshot,
};

use error::{AppError, guard};

struct AppState {
    /// Replaced when the projects folder is changed in the settings.
    store: RwLock<Store>,
    /// Keeps the file watcher alive; replaced together with the store.
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// A job opened from a file (double-click) before the UI asked for it.
    pending_open: Mutex<Option<String>>,
    /// Files that did not open before the UI asked (start-up arguments);
    /// later ones go to the UI as `open-failed` events.
    open_errors: Mutex<Vec<AppError>>,
    /// Why the folder watcher could not start (AI and CLI edits then do not
    /// show up live).
    watcher_error: Mutex<Option<String>>,
    /// Example jobs seeded on this first start (example id, job id), until
    /// the UI names them in its language (`name_seeded_examples`).
    seeded: Mutex<Vec<(String, String)>>,
    /// The bug report file saved last (Save as may name it anything):
    /// "Show in folder" reveals only this one.
    last_report: Mutex<Option<PathBuf>>,
    /// Reports waiting to be sent (shared with the MCP server).
    outbox: tectora_core::outbox::Outbox,
    /// Where reports are sent; `None` = this build cannot send.
    relay: Option<tectora_mcp::reports::Config>,
    /// One drain at a time.
    drain_lock: Mutex<()>,
    /// Wakes the background drain: a report the dialog queued is sent at
    /// once without the command waiting for the network (ERR-2101).
    drain_wake: Mutex<std::sync::mpsc::Sender<()>>,
}

impl AppState {
    fn store(&self) -> RwLockReadGuard<'_, Store> {
        self.store.read().unwrap_or_else(|e| e.into_inner())
    }
}

type CmdResult<T> = Result<T, AppError>;

#[derive(Serialize)]
struct ExampleInfo {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    outlines: Vec<Vec<[f64; 2]>>,
    lines: Vec<[[f64; 2]; 2]>,
}

#[tauri::command]
fn projects_dir(state: State<AppState>) -> String {
    state.store().dir.display().to_string()
}

#[derive(Serialize)]
struct Library {
    projects: Vec<store::ProjectSummary>,
    /// Project files in the folder that could not be read.
    broken: Vec<BrokenFile>,
    /// What in the library's own folders blocks work, with its `kind`
    /// (UX-601, ARCH-701).
    foreign: Vec<store::ForeignItem>,
}

/// Runs off the main thread: summarising computes every roof, and the
/// window must stay responsive while it does.
#[tauri::command(async)]
fn list_projects(state: State<AppState>) -> CmdResult<Library> {
    guard(|| {
        let (projects, broken) = state.store().scan()?;
        let foreign = state.store().foreign_entries();
        Ok(Library {
            projects,
            broken,
            foreign,
        })
    })
}

/// Problems found at startup that the user should know about: a damaged
/// settings file (the defaults, so another jobs folder, are in use, ERR-005)
/// and a folder watcher that could not start.
#[tauri::command]
fn startup_warnings(state: State<AppState>) -> Vec<AppError> {
    let settings = Settings::load_checked()
        .1
        .map(|d| AppError::new("settings_unreadable").detail(d));
    settings
        .into_iter()
        .chain(
            state
                .watcher_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .map(|d| AppError::new("watcher").detail(d.clone())),
        )
        .collect()
}

/// Recorded changes of a project, newest first, as the core maps them
/// (`Store::activity_items`: the engine's recalculation with its figures
/// old -> new).
#[tauri::command(async)]
fn project_activity(state: State<AppState>, id: String) -> Vec<store::ActivityItem> {
    state.store().activity_items(&id)
}

/// The engine's recalculation the job's stored result is, if it still is
/// one (`Store::recalculation`): the result card's "recalculated" line and
/// the history's "put the offer's figures back" show for this alone
/// (audit 2026-11-22 ERR-802, ARCH-802).
#[tauri::command(async)]
fn result_recalculation(state: State<AppState>, id: String) -> Option<store::Recalculation> {
    state.store().recalculation(&id)
}

/// Puts the offer's own stored result back in place of the engine's
/// recalculation logged at `entry_ts_ms`, and nothing else
/// (`Store::restore_offer_result`; `revert_stale` when the stored result
/// is no longer that recalculation).
#[tauri::command(async)]
fn restore_offer_result(
    state: State<AppState>,
    id: String,
    entry_ts_ms: u64,
) -> CmdResult<Project> {
    guard(|| {
        Ok(state
            .store()
            .restore_offer_result(&id, entry_ts_ms, USER_ACTOR, None)?)
    })
}

/// Undoes the latest recorded change. `expect_ts`: the entry the button
/// was drawn on; when another change is the latest by now nothing is
/// undone (`revert_stale`, audit 2026-11-22 ERR-801). Answers as Revert
/// all, with `repaired` when it wrote over a file another program had
/// made unreadable (audit 2026-11-23 ERR-1502).
#[tauri::command(async)]
fn revert_last_change(
    state: State<AppState>,
    id: String,
    expect_ts: Option<u64>,
) -> CmdResult<store::RevertedChanges> {
    guard(|| {
        Ok(state
            .store()
            .revert_last_reported(&id, USER_ACTOR, None, expect_ts)?)
    })
}

/// Undoes the change recorded at `ts_ms` and everything after it, with
/// the number of entries undone (Revert all, audit 2026-11-23 ERR-1002).
/// `seen_ts`: the newest entry the editor has applied (its Undo over an
/// AI's save); `revert_stale` when a newer one is there (ERR-1704).
/// `review`: the banner's Revert all of the review starting at `ts_ms`
/// (its `since_ts_ms`), which writes the review's baseline and answers
/// `revert_stale` when that review is not open any more (ADR 0007,
/// audit 2026-11-24 ERR-1905).
#[tauri::command(async)]
fn revert_changes(
    state: State<AppState>,
    id: String,
    ts_ms: u64,
    seen_ts: Option<u64>,
    review: Option<bool>,
) -> CmdResult<store::RevertedChanges> {
    guard(|| {
        let store = state.store();
        Ok(if review == Some(true) {
            store.revert_review(&id, ts_ms, USER_ACTOR, None)?
        } else {
            store.revert_to_counted_seen(&id, ts_ms, seen_ts, USER_ACTOR, None)?
        })
    })
}

/// Takes back the review revert logged at `revert_ts` (the editor's Undo
/// and Redo of a review's Revert), itself a logged revert, so the review
/// reads it (audit 2026-11-24 UX-1601). `seen_ts`: the newest entry the
/// editor has applied; `revert_stale` when the log ends at another one
/// (ARCH-1703, design B).
#[tauri::command(async)]
fn take_back_revert(
    state: State<AppState>,
    id: String,
    revert_ts: u64,
    seen_ts: u64,
) -> CmdResult<store::RevertedChanges> {
    guard(|| {
        Ok(state
            .store()
            .take_back_revert(&id, revert_ts, seen_ts, USER_ACTOR)?)
    })
}

/// The AI changes of `id` waiting for review, with the version before them
/// and what they did to the figures. Async like every command below that
/// calculates a roof or copies files: a command without it runs on the
/// window's main thread and freezes the window meanwhile (ARCH-003).
#[tauri::command(async)]
fn review_status(state: State<AppState>, id: String) -> CmdResult<Option<store::ReviewStatus>> {
    guard(|| Ok(state.store().review_status(&id)?))
}

/// Accepts every change of `id` recorded at or before `ts_ms`. Off the
/// main thread: it takes the job's lock (`busy` after a short wait,
/// audit 2026-11-23 ARCH-1001).
#[tauri::command(async)]
fn accept_changes(state: State<AppState>, id: String, ts_ms: u64) -> CmdResult<u64> {
    guard(|| Ok(state.store().mark_reviewed(&id, ts_ms)?))
}

#[tauri::command]
fn live_status(state: State<AppState>) -> Option<LiveStatus> {
    state.store().live()
}

/// How to start the MCP server: this executable with the `mcp` argument.
#[tauri::command]
fn mcp_command() -> Value {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "tectora-app".into());
    json!({ "command": exe, "args": [assistants::MCP_ARG] })
}

/// The command AI apps start Tectora's MCP server with.
fn server_command() -> assistants::ServerCommand {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("tectora-app"));
    assistants::ServerCommand::new(&exe)
}

/// The AI apps Tectora can connect itself to, and whether each is connected.
#[tauri::command]
fn ai_assistants() -> Vec<assistants::AssistantInfo> {
    assistants::list(&server_command())
}

/// Adds Tectora's MCP server to an AI app's configuration (the Connect AI
/// dialog's one-click Connect), keeping everything else in the file. The
/// checker agent file's failure comes beside the entry's change
/// (`checker_problem`), never instead of it.
#[tauri::command]
fn connect_ai_assistant(id: assistants::Assistant) -> CmdResult<assistants::Connected> {
    guard(|| {
        id.connect(&server_command())
            .map_err(|e| AppError::new(e.code()).detail(e.to_string()))
    })
}

/// Off the main thread: a job file can be large and its lock can be held
/// by another process's save (audit 2026-11-22 HUNT-703). The stored
/// result is recalculated before, by `refresh_stored_result`.
#[tauri::command(async)]
fn load_project(state: State<AppState>, id: String) -> CmdResult<Project> {
    guard(|| Ok(state.store().load(&id)?))
}

/// What reading the job left out of it, for the editor to say when it
/// opens the job: a stored result with an impossible time (HUNT-802).
/// Empty when the job cannot be read; `load_project` says why.
#[tauri::command(async)]
fn load_warnings(state: State<AppState>, id: String) -> Vec<AppError> {
    state
        .store()
        .load_warnings(&id)
        .map(|ws| {
            ws.into_iter()
                .map(|w| AppError::new(w.code).detail(w.detail))
                .collect()
        })
        .unwrap_or_default()
}

/// Recalculates the job's stored result where an older engine stored it
/// (Jakub's decision 2026-11-21; the change log keeps the old figures),
/// before the editor loads the job. Returns the change-log entry (its time
/// and summary) when it did. Off the main thread: it calculates the roof
/// under the job's lock (HUNT-703), which it takes only when a
/// recalculation is due and waits for a few seconds at most (ERR-803). An
/// error leaves the stored result as it was and is only logged: the job
/// still opens.
#[tauri::command(async)]
fn refresh_stored_result(state: State<AppState>, id: String) -> Option<store::RefreshedEntry> {
    let r = guard(|| Ok(state.store().refresh_entry(&id)?));
    r.unwrap_or_else(|e| {
        log_err!(
            "tectora: stored result of {id} not recalculated: {} {}",
            e.code,
            e.detail.as_deref().unwrap_or_default()
        );
        None
    })
}

/// Off the main thread: it takes the job's lock, which another program
/// may hold while it saves (audit 2026-11-23 ARCH-1001).
#[tauri::command(async)]
fn save_project(
    state: State<AppState>,
    id: Option<String>,
    project: Project,
    restored: Option<commands::RestoredObjects>,
) -> CmdResult<String> {
    guard(|| {
        let before = id.as_deref().and_then(|i| state.store().load(i).ok());
        commands::check_write_restoring(before.as_ref(), &project, &restored.unwrap_or_default())?;
        Ok(state.store().save(id, &project)?)
    })
}

/// Saves the editor's edits only if the file still holds `base`, the
/// version the editor last read or wrote (`Store::save_checked`); otherwise
/// answers `conflict` with the current file, for the editor to merge its
/// edits onto and save again, so an AI save in between is never lost.
#[tauri::command(async)]
fn save_project_checked(
    state: State<AppState>,
    id: String,
    project: Project,
    base: Project,
    restored: Option<commands::RestoredObjects>,
) -> CmdResult<tectora_core::store::CheckedSave> {
    guard(|| {
        commands::check_write_restoring(Some(&base), &project, &restored.unwrap_or_default())?;
        Ok(state.store().save_checked(&id, &project, &base)?)
    })
}

/// The project as the store writes and reads it (defaults, nulls and empty
/// lists dropped), without touching the file. The editor compares file
/// changes with this to tell its own saves from external edits.
#[tauri::command]
fn normalize_project(project: Project) -> Project {
    project
}

/// Moves the job to the library's trash (`Store::delete`); returns the
/// trash entry, which `restore_deleted` (the library's Trash, the toast's
/// Restore) and the MCP `restore_project` tool bring back.
#[tauri::command(async)]
fn delete_project(
    state: State<AppState>,
    id: String,
) -> CmdResult<tectora_core::store::TrashEntry> {
    guard(|| {
        Ok(state
            .store()
            .delete(&id, USER_ACTOR, "Deleted in the app")?)
    })
}

/// Jobs and files in the library's trash, newest first (`Store::trash`, the
/// MCP tool `list_deleted`).
#[tauri::command(async)]
fn list_deleted(state: State<AppState>) -> CmdResult<Vec<tectora_core::store::TrashEntry>> {
    guard(|| Ok(state.store().trash()))
}

/// Brings trash entry `entry` back (`Store::restore`, the MCP tool
/// `restore_project`); returns the job's id, a new one when the old id was
/// taken meanwhile. An entry that is not in the trash is `not_found`.
#[tauri::command(async)]
fn restore_deleted(state: State<AppState>, entry: String) -> CmdResult<String> {
    guard(|| Ok(state.store().restore(&entry)?))
}

/// Gives the example jobs seeded on this first start the names `names`
/// (example id to name, in the UI's language), so a German first start does
/// not list Czech names (UX-012). Only jobs seeded in this run whose name
/// is still the built-in one are renamed; the list is used once.
#[tauri::command(async)]
fn name_seeded_examples(
    state: State<AppState>,
    names: std::collections::HashMap<String, String>,
) -> CmdResult<usize> {
    let seeded = std::mem::take(&mut *state.seeded.lock().unwrap_or_else(|e| e.into_inner()));
    guard(|| Ok(examples::rename_seeded(&state.store(), &seeded, &names)?))
}

/// A copy is a new variant: draft, no stored result, the same files. With
/// `job` it starts a new job for another customer from a past roof.
#[tauri::command(async)]
fn duplicate_project(
    state: State<AppState>,
    id: String,
    name: String,
    job: Option<tectora_core::JobInfo>,
    with_files: Option<bool>,
) -> CmdResult<String> {
    guard(|| {
        tectora_core::edit::check_job_name(&name)
            .map_err(|d| AppError::new("out_of_range").detail(d))?;
        let mut project = state.store().load(&id)?;
        tectora_core::library::prepare_copy(&mut project, &name, job);
        // A refused copy leaves no new job (ARCH-602).
        Ok(state
            .store()
            .copy_job(&id, &project, with_files.unwrap_or(true), None)?)
    })
}

#[tauri::command]
fn list_attachments(state: State<AppState>, id: String) -> Vec<store::Attachment> {
    state.store().attachments(&id)
}

#[tauri::command(async)]
fn attach_files(state: State<AppState>, id: String, paths: Vec<String>) -> CmdResult<Vec<String>> {
    guard(|| {
        Ok(paths
            .iter()
            .map(|p| state.store().attach_file(&id, &PathBuf::from(p)))
            .collect::<Result<_, _>>()?)
    })
}

#[tauri::command(async)]
fn remove_attachment(state: State<AppState>, id: String, name: String) -> CmdResult<()> {
    guard(|| {
        state
            .store()
            .remove_attachment(&id, &name, USER_ACTOR, "Removed in the app")?;
        Ok(())
    })
}

/// Opens an attached file in the system's default app; returns false when
/// the file's type is not one that opens directly (`Store::opens_directly`)
/// and its folder was shown instead, so a program that came in a received
/// bundle is never run by one click.
#[tauri::command]
fn open_attachment(
    app: tauri::AppHandle,
    state: State<AppState>,
    id: String,
    name: String,
) -> CmdResult<bool> {
    guard(|| {
        let path = state.store().attachment_path(&id, &name)?;
        if !Store::opens_directly(&name) {
            let dir = path.parent().unwrap_or(&path).to_path_buf();
            show_folder(&dir).map_err(|e| AppError::new("open_failed").detail(e))?;
            return Ok(false);
        }
        app.opener()
            .open_path(path.display().to_string(), None::<&str>)
            .map_err(|e| AppError::new("open_failed").detail(e.to_string()))?;
        Ok(true)
    })
}

/// Shows a folder in Finder / Explorer (the file manager on Linux).
fn show_folder(dir: &std::path::Path) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Async: the preview in the bundle runs the roof kernel.
#[tauri::command(async)]
fn export_job(state: State<AppState>, id: String, path: String) -> CmdResult<()> {
    // A name typed without the ending gets it: never the job file itself
    // or a file of another type (HUNTIO-002).
    let dest = bundle::with_extension(&PathBuf::from(path));
    guard(|| Ok(bundle::export(&state.store(), &id, &dest).map(|_| ())?))
}

/// The text list for the price sheet and the plan sheet (SVG) of the open
/// project, for the export dialog.
/// `line_names` (code → name in the UI language) label the sheet's line
/// codes; `summary` is the list as numbers for the dialog to show
/// translated, while `list` stays the price sheet's text.
#[tauri::command(async)]
fn export_preview(
    project: Project,
    title: String,
    stamp: String,
    line_names: Option<std::collections::BTreeMap<String, String>>,
) -> CmdResult<Value> {
    guard(|| {
        let names = line_names.unwrap_or_default();
        Ok(commands::export_preview(&project, title, stamp, &names)?)
    })
}

/// Writes the plan sheet to `path` (from the save dialog) as PDF or SVG,
/// by its extension.
#[tauri::command(async)]
fn export_plan_file(
    project: Project,
    stamp: String,
    path: String,
    line_names: Option<std::collections::BTreeMap<String, String>>,
) -> CmdResult<()> {
    guard(|| {
        let path = PathBuf::from(path);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let names = line_names.unwrap_or_default();
        let bytes = tectora_core::export::checked_sheet_file_named(&project, &stamp, &ext, &names)
            .map_err(|d| AppError::new("out_of_range").detail(d))?;
        std::fs::write(&path, bytes)
            .map_err(|e| AppError::new("io").detail(format!("{}: {e}", path.display())))?;
        Ok(())
    })
}

/// Writes the PNG the export dialog rendered to `path` (from the save dialog).
#[tauri::command(async)]
fn save_png(path: String, bytes: Vec<u8>) -> CmdResult<()> {
    guard(|| {
        let path = PathBuf::from(path);
        let png = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if !png || !bytes.starts_with(b"\x89PNG") || bytes.len() > 64 << 20 {
            return Err(AppError::new("invalid_input").detail("not a PNG image"));
        }
        std::fs::write(&path, bytes)
            .map_err(|e| AppError::new("io").detail(format!("{}: {e}", path.display())))?;
        Ok(())
    })
}

#[tauri::command(async)]
fn import_job(state: State<AppState>, path: String) -> CmdResult<bundle::Imported> {
    guard(|| {
        Ok(bundle::open_path_named(
            &state.store(),
            &PathBuf::from(path),
        )?)
    })
}

/// The current result, to store as the job's result. Async and guarded like
/// `calc`: it runs the whole roof kernel (ERR-008).
#[tauri::command(async)]
fn take_snapshot(project: Project) -> CmdResult<snapshot::ResultSnapshot> {
    guard(|| Ok(commands::take_snapshot(&project)?))
}

/// The roof check of the editor's `project` (`tectora_core::commands::roof_check`)
/// with the files attached to job `id`: the calculation, the evidence the AI
/// recorded and the job's facts. The app reads no drawing, so the drawing
/// items answer "cannot be checked" (ADR 0010). Async: it calculates the
/// whole roof; the check itself never fails (a job too complex is an item).
#[tauri::command(async)]
fn roof_check(state: State<AppState>, id: String, project: Project) -> Value {
    // `None` when the job's files cannot be listed: the check says so
    // instead of calling the sheets "not attached" (ERR-003).
    let attachments = state.store().try_attachments(&id).ok();
    commands::roof_check_listed(&project, attachments.as_deref())
}

/// The state of job `id`'s check for the AI tab's findings panel and the
/// plan marks (`Store::check_status`, what `get_check` answers). Async: it
/// loads the job to resolve the findings' targets.
#[tauri::command(async)]
fn check_status(state: State<AppState>, id: String) -> CmdResult<checksession::CheckStatus> {
    guard(|| Ok(state.store().check_status(&id)?))
}

/// The user's answer to finding `finding` of job `id`: `"confirmed"`,
/// `"dismissed"`, or null to take it back (`Store::decide_finding`; the
/// job's lock briefly, `busy` behind another writer).
#[tauri::command(async)]
fn decide_finding(
    state: State<AppState>,
    id: String,
    finding: u32,
    decision: Option<checksession::DecisionKind>,
) -> CmdResult<checksession::CheckStatus> {
    guard(|| Ok(state.store().decide_finding(&id, finding, decision)?))
}

/// The user confirms the unsure reading `reading` of job `id` as it is, or
/// takes the confirmation back (`Store::confirm_unsure`).
#[tauri::command(async)]
fn confirm_unsure(
    state: State<AppState>,
    id: String,
    reading: u32,
    confirmed: bool,
) -> CmdResult<checksession::CheckStatus> {
    guard(|| Ok(state.store().confirm_unsure(&id, reading, confirmed)?))
}

/// The user's End check of job `id` (`Store::end_check`): the open check
/// is cancelled as the user's; a lost act the lasting notice names is applied.
#[tauri::command(async)]
fn end_check(state: State<AppState>, id: String) -> CmdResult<checksession::CheckStatus> {
    guard(|| Ok(state.store().end_check(&id)?))
}

/// The user allows one more fix round of job `id`'s handed-over check
/// cycle (`Store::allow_fix_round`).
#[tauri::command(async)]
fn allow_fix_round(state: State<AppState>, id: String) -> CmdResult<checksession::CheckStatus> {
    guard(|| Ok(state.store().allow_fix_round(&id)?))
}

/// The job opened from a file at start-up, once.
#[tauri::command]
fn take_pending_open(state: State<AppState>) -> Option<String> {
    state.pending_open.lock().ok()?.take()
}

/// Files that did not open, each once: the UI takes them when it starts
/// and on every `open-failed` event, so none is lost or shown twice.
#[tauri::command]
fn take_open_errors(state: State<AppState>) -> Vec<AppError> {
    state
        .open_errors
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

// Tauri passes each command argument separately from the UI's object.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
fn create_standard(
    state: State<AppState>,
    name: String,
    kind: StandardRoof,
    length: f64,
    width: f64,
    pitch_deg: f64,
    eave_height: f64,
    overhang: f64,
) -> CmdResult<String> {
    guard(|| {
        commands::check_standard_roof(
            Some(&name),
            length,
            width,
            pitch_deg,
            eave_height,
            overhang,
        )?;
        let mut project = Project::new(name);
        project.parts.push(standard_roof(
            kind,
            length,
            width,
            pitch_deg,
            eave_height,
            overhang,
        ));
        Ok(state.store().save(None, &project)?)
    })
}

/// A standard roof part for the "standard roof" dialog in the editor.
#[tauri::command]
fn standard_part(
    kind: StandardRoof,
    length: f64,
    width: f64,
    pitch_deg: f64,
    eave_height: f64,
    overhang: f64,
) -> CmdResult<tectora_core::RoofPart> {
    guard(|| {
        commands::check_standard_roof(None, length, width, pitch_deg, eave_height, overhang)?;
        Ok(standard_roof(
            kind,
            length,
            width,
            pitch_deg,
            eave_height,
            overhang,
        ))
    })
}

#[tauri::command(async)]
fn list_examples() -> Vec<ExampleInfo> {
    examples::EXAMPLES
        .iter()
        .map(|e| ExampleInfo {
            id: e.id,
            name: e.name,
            description: e.description,
            outlines: card_outlines(&e.project()),
            lines: store::roof_lines(&e.project()),
        })
        .collect()
}

#[tauri::command(async)]
fn create_from_example(
    state: State<AppState>,
    example_id: String,
    name: Option<String>,
) -> CmdResult<String> {
    guard(|| {
        let example = examples::find(&example_id)
            .ok_or_else(|| AppError::new("unknown_example").detail(example_id.clone()))?;
        let mut project = example.project();
        if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
            project.name = name;
        }
        Ok(state.store().save(None, &project)?)
    })
}

#[tauri::command(async)]
fn new_project(state: State<AppState>, name: String) -> CmdResult<String> {
    guard(|| {
        tectora_core::edit::check_job_name(&name)
            .map_err(|d| AppError::new("out_of_range").detail(d))?;
        let mut project = examples::find("gable").expect("built-in example").project();
        project.name = name;
        Ok(state.store().save(None, &project)?)
    })
}

/// Roof geometry and quantities for every part, plus totals, what kept
/// parts from being calculated, and the stored result's status.
///
/// Runs off the main thread so a slow roof never freezes the window, and
/// reports out-of-range input (`out_of_range`) or a kernel panic
/// (`internal`) as an error instead of crashing the app (a panic on the
/// main thread aborts it). The body is `tectora_core::commands::calc`,
/// shared with the browser preview and tested there.
#[tauri::command(async)]
fn calc(project: Project) -> CmdResult<Value> {
    guard(|| Ok(commands::calc(&project)?))
}

/// How every face area and line length was calculated, step by step
/// (`tectora_core::breakdown`), with the same guards as `calc`.
#[tauri::command(async)]
fn calc_breakdown(project: Project) -> CmdResult<Value> {
    guard(|| Ok(commands::calc_breakdown(&project)?))
}

/// The first roof window larger than what is left of its face
/// (`tectora_core::edit::check_windows`), or null; the editor refuses such
/// a window, as MCP `set_openings` does.
#[tauri::command(async)]
fn check_windows(project: Project) -> CmdResult<Value> {
    guard(|| Ok(commands::check_windows(&project)?))
}

/// The first window, chimney or roof opening the edit from `before` to
/// `project` puts off the roof (`tectora_core::commands::object_off_roof`),
/// or null; the editor refuses such an edit, as every save and MCP write does.
#[tauri::command(async)]
fn object_off_roof(before: Project, project: Project) -> CmdResult<Value> {
    guard(|| Ok(commands::object_off_roof(&before, &project)?))
}

/// The first wall rule the edit from `before` to `project` newly breaks
/// (`tectora_core::commands::check_wall_rules`: a pitch break on a plain
/// gable, below the eave or the half-hip, two at one height, a half-hip
/// below the eave), as `{owner, index, edge, code}`, or null; the wall
/// bar's "apply to all" refuses such an edit, as every save and MCP write
/// does (audit r25 HUNT-2402).
#[tauri::command(async)]
fn check_wall_rules(before: Project, project: Project) -> CmdResult<Value> {
    guard(|| Ok(commands::check_wall_rules(&before, &project)?))
}

/// The roof under dormer `index` for the dormer dialog
/// (`tectora_core::commands::dormer_host`), or null off the roof.
#[tauri::command(async)]
fn dormer_host(project: Project, index: usize) -> CmdResult<Value> {
    guard(|| Ok(commands::dormer_host(&project, index)?))
}

/// Whether dormer `index` can be stored as it is
/// (`tectora_core::commands::check_dormer`): the dormer bar and dialog ask
/// before they store a pitch or eave height (MATH-001, MATH-003).
/// With `before` (the job as it is) a dormer's overlap with a tower's shaft
/// that the job already had is no refusal (audit r23 HUNT-2202).
#[tauri::command(async)]
fn check_dormer(project: Project, index: usize, before: Option<Project>) -> CmdResult<()> {
    guard(|| {
        Ok(commands::check_dormer_edit(
            before.as_ref(),
            &project,
            index,
        )?)
    })
}

/// What the calculation dialog needs to know about wall `edge` of part `part`
/// (`tectora_core::commands::roof_helper_context`): the facing wall, span,
/// parallel walls and, when asked, the roof's corner points.
#[tauri::command(async)]
fn roof_helper_context(
    project: Project,
    part: usize,
    edge: usize,
    with_points: bool,
) -> CmdResult<Value> {
    guard(|| {
        Ok(commands::roof_helper_context(
            &project,
            part,
            edge,
            with_points,
        )?)
    })
}

/// The calculation dialog's live figures for the values typed so far
/// (`tectora_core::commands::roof_helper_preview`, the MCP tool roof_helper
/// without `apply`). Nothing is changed; no solution is `refused`.
#[tauri::command(async)]
fn roof_helper_preview(
    project: Project,
    part: usize,
    edge: usize,
    request: tectora_core::edit::helper::HelperRequest,
) -> CmdResult<Value> {
    guard(|| {
        Ok(commands::roof_helper_preview(
            &project, part, edge, &request,
        )?)
    })
}

/// The calculation dialog's OK: the project with the helper's values applied
/// (`tectora_core::commands::roof_helper_apply`, the MCP tool roof_helper
/// with `apply`).
#[tauri::command(async)]
fn roof_helper_apply(
    project: Project,
    part: usize,
    edge: usize,
    request: tectora_core::edit::helper::HelperRequest,
) -> CmdResult<Project> {
    guard(|| Ok(commands::roof_helper_apply(&project, part, edge, &request)?))
}

/// The round-roof dialog's arc for the typed values and the values it gives
/// both walls (`tectora_core::commands::round_arc`); out of range is `refused`.
#[tauri::command]
fn round_arc(input: tectora_core::edit::round::ArcInput) -> CmdResult<Value> {
    guard(|| Ok(commands::round_arc(&input)?))
}

/// Shape operations of the object bar and the plan tools: reshape a chimney or
/// opening to a new box, a chimney from a rectangle, the area of a hand-drawn
/// face (`tectora_core::commands::item_geometry`, the operations behind the
/// MCP tools `update_opening` and `set_openings`).
#[tauri::command]
fn item_geometry(request: commands::GeometryRequest) -> CmdResult<Value> {
    guard(|| Ok(commands::item_geometry(&request)?))
}

/// The tower dialog's OK: tower `index` replaced or `tower` added
/// (`tectora_core::commands::set_tower`, the MCP tool set_tower). Returns
/// `{project, index}`.
#[tauri::command(async)]
fn set_tower(
    project: Project,
    index: Option<usize>,
    tower: tectora_core::tower::Tower,
) -> CmdResult<Value> {
    guard(|| Ok(commands::set_tower(&project, index, tower)?))
}

/// A new tower from a preset (`tectora_core::commands::tower_preset`).
#[tauri::command]
fn tower_preset(
    kind: tectora_core::edit::towers::TowerPreset,
    center: tectora_core::geom::Point2,
    width: f64,
    base_height: f64,
) -> CmdResult<tectora_core::tower::Tower> {
    guard(|| Ok(commands::tower_preset(kind, center, width, base_height)?))
}

/// The tower dialog's preview: the roof of the tower being edited
/// (`tectora_core::commands::tower_preview`).
#[tauri::command]
fn tower_preview(tower: tectora_core::tower::Tower) -> CmdResult<Value> {
    guard(|| Ok(commands::tower_preview(&tower)?))
}

/// The plan's "Round corner" and "Bend wall into an arc"
/// (`tectora_core::commands::arc_edit`, the MCP tool edit_walls' operations
/// round_corner and bend_wall).
#[tauri::command(async)]
fn arc_edit(project: Project, part: usize, edit: commands::ArcEdit) -> CmdResult<Project> {
    guard(|| Ok(commands::arc_edit(&project, part, edit)?))
}

/// The editor's "Delete building": part `part` and the towers standing on
/// it removed (`tectora_core::commands::delete_part`, the MCP tool
/// delete_items of a part). Returns `{project, towers_removed}`.
#[tauri::command(async)]
fn delete_part(project: Project, part: usize) -> CmdResult<Value> {
    guard(|| Ok(commands::delete_part(&project, part)?))
}

/// The standard roof's "Replace the selected building": part `part`
/// replaced by `new`, the towers left on no building removed
/// (`tectora_core::commands::replace_part`, the MCP tool
/// create_standard_roof with replace_part). Returns `{project, towers_removed}`.
#[tauri::command(async)]
fn replace_part(
    project: Project,
    part: usize,
    new: tectora_core::model::RoofPart,
) -> CmdResult<Value> {
    guard(|| Ok(commands::replace_part(&project, part, new)?))
}

/// The transform dialog's OK and "Duplicate part": part `part` moved,
/// rotated, mirrored or copied with what lies on it
/// (`tectora_core::commands::transform_part`, the MCP tool transform_part).
/// Returns `{project, parts}`.
#[tauri::command(async)]
fn transform_part(
    project: Project,
    part: usize,
    map: tectora_core::edit::transform::PlanMap,
    copies: u32,
) -> CmdResult<Value> {
    guard(|| Ok(commands::transform_part(&project, part, map, copies)?))
}

/// The transform dialog's wall shift (`tectora_core::commands::offset_wall`).
#[tauri::command(async)]
fn offset_wall(project: Project, part: usize, edge: usize, dist: f64) -> CmdResult<Project> {
    guard(|| Ok(commands::offset_wall(&project, part, edge, dist)?))
}

/// The editor's "Make it a building": hand-drawn face `index` replaced by a
/// part of the same outline (`tectora_core::edit::face_to_part`, the MCP
/// tool's operation).
#[tauri::command]
fn face_to_part(
    mut project: Project,
    index: usize,
    name: String,
    pitch_deg: f64,
    eave_height: f64,
    overhang: f64,
) -> CmdResult<Project> {
    tectora_core::edit::face_to_part(&mut project, index, &name, pitch_deg, eave_height, overhang)
        .map_err(|d| AppError::new("refused").detail(d))?;
    Ok(project)
}

/// Where a dormer, chimney, roof window or opening sits on its roof face
/// (`tectora_core::edit::position::placement`): the dormer window asks it
/// for the dormer being edited. Calculates the roof, so bounded and guarded
/// like `calc` (`tectora_core::commands::item_placement`, HUNT-2001).
#[tauri::command(async)]
fn item_placement(
    project: Project,
    kind: tectora_core::edit::transform::ItemKind,
    index: usize,
) -> CmdResult<Option<tectora_core::edit::position::Placement>> {
    let it = tectora_core::edit::transform::ItemRef { kind, index };
    guard(|| Ok(commands::item_placement(&project, it)?))
}

/// The editor's dimension fields of a dormer, chimney, roof window or
/// opening: moves it to `from_eave` (along the slope) and `from_left` or
/// `from_right` on its roof face (`tectora_core::edit::position::place`, the
/// MCP tool place_item). Calculates the roof, so off the main thread,
/// bounded and guarded like `calc` (`tectora_core::commands::place_item`,
/// HUNT-2001).
#[tauri::command(async)]
fn place_item(
    project: Project,
    kind: tectora_core::edit::transform::ItemKind,
    index: usize,
    from_eave: Option<f64>,
    from_left: Option<f64>,
    from_right: Option<f64>,
) -> CmdResult<Project> {
    let it = tectora_core::edit::transform::ItemRef { kind, index };
    guard(|| {
        Ok(commands::place_item(
            &project, it, from_eave, from_left, from_right,
        )?)
    })
}

/// The editor's "Building height": part `part` at `height` (top of the
/// walls), its roof (eaves, breaks, half-hips) and the objects on it moved
/// by the change (`tectora_core::edit::height::set_part_height`, the MCP
/// tool's operation).
#[tauri::command]
fn set_part_height(mut project: Project, part: usize, height: f64) -> CmdResult<Project> {
    guard(|| {
        project
            .check_input()
            .map_err(|e| AppError::new(e.code).detail(e.message))?;
        tectora_core::edit::height::set_part_height(&mut project, part, height)
            .map_err(|d| AppError::new("refused").detail(d))?;
        Ok(project)
    })
}

/// Settings plus the folders in use (see `Settings::describe`).
#[tauri::command]
fn get_settings() -> Value {
    Settings::load().describe()
}

/// Applies a partial update (same keys as the MCP `update_settings` tool),
/// saves it and switches the library when the projects folder changed.
/// Errors are codes the UI translates (`settings.err.<code>`).
#[tauri::command]
fn update_settings(app: tauri::AppHandle, patch: Value) -> Result<Value, String> {
    // Read, changed and written under the settings lock: an AI client's
    // change saved at the same moment is not lost (TEST-307).
    let (_, next) = Settings::update(|s| s.patched(&patch)).map_err(|e| e.code().to_string())?;
    switch_library(&app, &next).map_err(|_| "not_writable".to_string())?;
    Ok(next.describe())
}

/// The user's answer to a folder change an AI client asked for
/// (`Settings::folder_request`, ARCH-052): `allow` moves the folders.
#[tauri::command]
fn answer_folder_request(
    app: tauri::AppHandle,
    changes: serde_json::Map<String, Value>,
    allow: bool,
) -> Result<Value, String> {
    // `changes` is what the dialog showed; a request replaced meanwhile is
    // not answered (ARCH-005).
    let (_, next) = Settings::update(|s| s.answer_folder_request(&changes, allow))
        .map_err(|e| e.code().to_string())?;
    switch_library(&app, &next).map_err(|_| "not_writable".to_string())?;
    Ok(next.describe())
}

/// The user's answer to a file outside the job folders an AI client asked
/// to read (`Settings::file_request`, ARCH-002): `allow` lets AI clients
/// read that one file.
#[tauri::command]
fn answer_file_request(path: std::path::PathBuf, allow: bool) -> Result<Value, String> {
    // `path` is what the dialog showed; a request replaced meanwhile is not
    // answered (ARCH-005).
    let (_, next) = Settings::update(|s| Ok(s.answer_file_request(&path, allow)))
        .map_err(|e| e.code().to_string())?;
    Ok(next.describe())
}

/// The user's answer to a settings change an AI client made
/// (`Settings::ai_changes`, UX-003): `revert` puts the previous values back,
/// otherwise it is accepted. A change answered meanwhile is left alone.
#[tauri::command]
fn answer_ai_change(id: u64, revert: bool) -> Result<Value, String> {
    let (_, next) =
        Settings::update(|s| s.answer_ai_change(id, revert)).map_err(|e| e.code().to_string())?;
    Ok(next.describe())
}

/// What a finished bug report is, for the UI's notice. `state`: `sending`
/// (queued, the background drain sends it now), `local` (this build cannot
/// send) or `saved` (Save as, with `path`); the list answers the rest.
#[derive(Serialize)]
struct ReportResult {
    state: &'static str,
    file_name: String,
    size: u64,
    left_out: Vec<bugreport::LeftOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    issue_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    /// The code of the refusal when `state` is `failed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_error: Option<String>,
}

/// The state the UI is told: `sent`, `local`, `failed`, else `waiting`.
fn result_state(state: &str) -> &'static str {
    match state {
        "sent" => "sent",
        "local" => "local",
        "failed" => "failed",
        _ => "waiting",
    }
}

/// The queue's counts for the indicator; also pushed as `report-outbox`.
fn push_outbox(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let _ = app.emit("report-outbox", state.outbox.counts());
}

/// Makes a bug report. With `path` (Save as) the ZIP is written there;
/// without it the report is queued and the background drain is woken to
/// send it (when this build has a relay): the command answers as soon as
/// the report is safe in the outbox and never waits for the network
/// (ERR-2101). Off the main thread: it calculates the job and copies the
/// drawings.
#[tauri::command(async)]
fn create_bug_report(
    app: tauri::AppHandle,
    state: State<AppState>,
    request: bugreport::Request,
    path: Option<String>,
) -> CmdResult<ReportResult> {
    guard(|| {
        if let Some(p) = path {
            let made = bugreport::create(
                &state.store(),
                &request,
                &bugreport::Dest::File(PathBuf::from(p)),
            )?;
            tectora_core::applog::line("INFO", "bug report saved as a file");
            *state.last_report.lock().unwrap_or_else(|e| e.into_inner()) = Some(made.path.clone());
            return Ok(ReportResult {
                state: "saved",
                file_name: made.file_name,
                size: made.size,
                left_out: made.manifest.left_out,
                issue_url: None,
                path: Some(made.path.display().to_string()),
                last_error: None,
            });
        }
        // The library is only read while the report is built, not while it
        // is sent.
        let queued = state
            .outbox
            .enqueue(&state.store(), &request, state.relay.is_none())?;
        let sending = state.relay.is_some() && queued.state == "waiting";
        if sending {
            let _ = state
                .drain_wake
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send(());
        }
        push_outbox(&app);
        Ok(ReportResult {
            state: if sending {
                "sending"
            } else {
                result_state(&queued.state)
            },
            file_name: queued.file_name,
            size: queued.size,
            left_out: queued.left_out,
            issue_url: None,
            path: None,
            last_error: None,
        })
    })
}

/// The default file name of a bug report for the Save as dialog.
#[tauri::command]
fn bug_report_name(job_name: Option<String>, stamp: String) -> String {
    bugreport::file_name(job_name.as_deref(), &stamp)
}

/// Shows a report saved with Save as in Finder / Explorer. Only the file
/// just saved is revealed.
#[tauri::command(async)]
fn show_bug_report(app: tauri::AppHandle, state: State<AppState>, path: String) -> CmdResult<()> {
    guard(|| {
        let path = PathBuf::from(path);
        let last = state
            .last_report
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if last.as_ref() != Some(&path) || !path.is_absolute() || !path.is_file() {
            return Err(AppError::new("invalid_input").detail("not a bug report file"));
        }
        app.opener()
            .reveal_item_in_dir(&path)
            .map_err(|e| AppError::new("open_failed").detail(e.to_string()))
    })
}

/// The reports that wait (or failed, or are kept here only), the counts for
/// the indicator and whether this build can send at all.
#[tauri::command(async)]
fn bug_report_outbox(state: State<AppState>) -> CmdResult<Value> {
    guard(|| {
        let waiting: Vec<_> = state
            .outbox
            .list(100)?
            .reports
            .into_iter()
            .filter(|r| r.state != "sent")
            .collect();
        Ok(serde_json::json!({
            "sendable": state.relay.is_some(),
            "counts": state.outbox.counts(),
            "reports": waiting,
        }))
    })
}

/// What one Send now or background pass may take in all.
const SEND_NOW_BUDGET: std::time::Duration = std::time::Duration::from_secs(120);

/// The colleague's Send: the colleague's own reports that wait ("Send
/// now"), or the one report `name` (a row's Send). A report an AI prepared
/// (`held`) is sent only by its row's Send (owner decision 4, round 23).
/// Without a relay nothing is sent.
#[tauri::command(async)]
fn send_bug_reports(
    app: tauri::AppHandle,
    state: State<AppState>,
    name: Option<String>,
) -> CmdResult<Value> {
    guard(|| {
        let result = match &state.relay {
            Some(cfg) => {
                let _one_at_a_time = match state.drain_lock.try_lock() {
                    Ok(g) => g,
                    Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
                    Err(std::sync::TryLockError::WouldBlock) => {
                        return Err(AppError::new("busy"));
                    }
                };
                // The list shows a report as being sent once its upload
                // starts, not only after it.
                let announce = |_: &str| push_outbox(&app);
                match name.as_deref() {
                    Some(one) => tectora_mcp::reports::send_confirmed_announced(
                        &state.outbox,
                        cfg,
                        Some(one),
                        tectora_mcp::reports::APP_TIMEOUTS,
                        Some(SEND_NOW_BUDGET),
                        Some(&announce),
                    ),
                    None => tectora_mcp::reports::drain_announced(
                        &state.outbox,
                        cfg,
                        true,
                        tectora_mcp::reports::APP_TIMEOUTS,
                        Some(SEND_NOW_BUDGET),
                        Some(&announce),
                    ),
                }
            }
            None => {
                let c = state.outbox.counts();
                tectora_core::outbox::DrainResult {
                    sent: 0,
                    waiting: c.waiting,
                    failed: c.failed,
                    last_error: None,
                    held: state.outbox.held(),
                    unreadable: 0,
                    not_started: 0,
                }
            }
        };
        push_outbox(&app);
        let mut out = serde_json::json!({
            "sent": result.sent, "waiting": result.waiting, "failed": result.failed,
            "held": result.held, "unreadable": result.unreadable,
        });
        if let Some(code) = result.last_error {
            out["last_error"] = serde_json::json!(code);
        }
        // The run's time did not reach them: not a failure, they go with
        // the background drain's next pass.
        if result.not_started > 0 {
            out["not_started"] = serde_json::json!(result.not_started);
        }
        Ok(out)
    })
}

/// Save as of a queued report: copies it to the file the user chose. The
/// report stays queued.
#[tauri::command(async)]
fn save_queued_bug_report(
    state: State<AppState>,
    name: String,
    path: String,
) -> CmdResult<ReportResult> {
    guard(|| {
        let dest = PathBuf::from(&path);
        state.outbox.export(&name, &dest)?;
        let size = std::fs::metadata(&dest).map_or(0, |m| m.len());
        *state.last_report.lock().unwrap_or_else(|e| e.into_inner()) = Some(dest);
        Ok(ReportResult {
            state: "saved",
            file_name: name,
            size,
            left_out: Vec::new(),
            issue_url: None,
            path: Some(path),
            last_error: None,
        })
    })
}

/// Removes a queued report that was not sent (the UI asked first).
#[tauri::command(async)]
fn discard_bug_report(
    app: tauri::AppHandle,
    state: State<AppState>,
    name: String,
) -> CmdResult<()> {
    guard(|| {
        state.outbox.discard(&name)?;
        push_outbox(&app);
        Ok(())
    })
}

/// Sends due reports in the background: 10 seconds after the start (or
/// at once when woken by a new report), then every minute while something
/// waits (the outbox's own backoff decides which are due), and at once
/// whenever the dialog queues a report. While Send now holds the drain lock
/// (or a pass ran out of time) the next pass follows within seconds
/// (`reports::locked_pass`), so a fresh report goes right after it. Never
/// on the main thread, never a notice when the network is off. A report an
/// AI prepared is never sent here; a `bad_key` refusal of an older version
/// is (ARCH-2104).
fn start_report_drain(app: tauri::AppHandle, wake: std::sync::mpsc::Receiver<()>) {
    let spawned = std::thread::Builder::new()
        .name("tectora-report-drain".into())
        .spawn(move || {
            let wait = |d: std::time::Duration| match wake.recv_timeout(d) {
                Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                // No sender any more: a plain timer, never a busy loop.
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(d),
            };
            wait(std::time::Duration::from_secs(10));
            let mut last = None;
            loop {
                let mut next = tectora_mcp::reports::DRAIN_EVERY;
                // One pass; a panic in it is logged and the thread goes on.
                let pass = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let state = app.state::<AppState>();
                    let counts = state.outbox.counts();
                    let mut ran = false;
                    if let Some(cfg) = &state.relay
                        && counts.waiting + counts.failed > 0
                    {
                        // The list shows a report as being sent once its
                        // upload starts.
                        let announce = |_: &str| push_outbox(&app);
                        // A busy lock (Send now) runs nothing and comes back
                        // in seconds; a poisoned one is taken over.
                        let (r, wait_next) =
                            tectora_mcp::reports::locked_pass(&state.drain_lock, || {
                                tectora_mcp::reports::drain_announced(
                                    &state.outbox,
                                    cfg,
                                    false,
                                    tectora_mcp::reports::APP_TIMEOUTS,
                                    Some(SEND_NOW_BUDGET),
                                    Some(&announce),
                                )
                            });
                        next = wait_next;
                        ran = r.is_some_and(|r| r.sent > 0 || r.last_error.is_some());
                    }
                    // Also after an attempt that left the counts as they
                    // were (still waiting, now with a reason): the UI tells
                    // the outcome of the report it handed over.
                    let counts = state.outbox.counts();
                    if ran || last != Some(counts) {
                        last = Some(counts);
                        let _ = app.emit("report-outbox", counts);
                    }
                }));
                if pass.is_err() {
                    tectora_core::applog::line("ERROR", "the report drain pass panicked");
                    // Never a quick retry after a panic.
                    next = tectora_mcp::reports::DRAIN_EVERY;
                }
                wait(next);
            }
        });
    if let Err(e) = spawned {
        tectora_core::applog::line(
            "ERROR",
            &format!("the report drain thread did not start: {e}"),
        );
    }
}

/// Opens one of the configured folders in Finder / Explorer.
#[tauri::command]
fn open_folder(which: String) -> Result<(), String> {
    let s = Settings::load();
    let dir = match which.as_str() {
        "projects" => s.projects_dir(),
        "drawings" => s.drawings_dir(),
        "settings" => settings::config_dir(),
        _ => return Err("invalid_value".into()),
    };
    std::fs::create_dir_all(&dir).map_err(|_| "not_writable".to_string())?;
    show_folder(&dir).map_err(|_| "io".to_string())
}

/// Points the app at the projects folder from `settings` if it differs from
/// the current one: new store, new watcher, and the UI reloads the library.
fn switch_library(app: &tauri::AppHandle, settings: &Settings) -> std::io::Result<()> {
    let dir = settings.projects_dir();
    let state = app.state::<AppState>();
    if state.store().dir == dir {
        return Ok(());
    }
    let next = Store::new(dir.clone())?;
    *state.store.write().unwrap_or_else(|e| e.into_inner()) = next;
    set_watcher(app, dir);
    let _ = app.emit("projects-changed", Vec::<String>::new());
    Ok(())
}

/// Starts watching `dir`, replacing the previous watcher, and records why
/// it failed if it did (shown by `startup_warnings`).
fn set_watcher(app: &tauri::AppHandle, dir: PathBuf) {
    let state = app.state::<AppState>();
    let (watcher, error) = match start_watcher(app, dir) {
        Ok(w) => (Some(w), None),
        Err(e) => {
            log_err!("tectora: cannot watch the project folder: {e}");
            (None, Some(e.to_string()))
        }
    };
    *state.watcher.lock().unwrap_or_else(|e| e.into_inner()) = watcher;
    *state
        .watcher_error
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = error;
}

fn start_watcher(
    app: &tauri::AppHandle,
    dir: PathBuf,
) -> notify::Result<notify::RecommendedWatcher> {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    watcher.watch(&dir, RecursiveMode::NonRecursive)?;
    let activity = dir.join(store::ACTIVITY_DIR);
    std::fs::create_dir_all(&activity).map_err(notify::Error::io)?;
    watcher.watch(&activity, RecursiveMode::NonRecursive)?;
    // Settings changed by the MCP server or another app window.
    let config = settings::config_dir();
    if std::fs::create_dir_all(&config).is_ok() && config != dir {
        let _ = watcher.watch(&config, RecursiveMode::NonRecursive);
    }
    std::thread::spawn(move || {
        // Debounce bursts (atomic save = create + rename) into one UI event.
        while let Ok(first) = rx.recv() {
            let mut ids: Vec<String> = Vec::new();
            // Jobs whose check file (or its lasting notice) changed: the
            // findings panel reads their check again.
            let mut checks: Vec<String> = Vec::new();
            let mut live = false;
            let mut settings_changed = false;
            let mut collect = |res: notify::Result<notify::Event>| {
                if let Ok(event) = res {
                    for p in event.paths {
                        let name = p.file_name().and_then(|n| n.to_str());
                        if name == Some(store::LIVE_FILE) {
                            live = true;
                        } else if name == Some(settings::SETTINGS_FILE) {
                            settings_changed = true;
                        } else if let Some(id) = name.and_then(|n| {
                            n.strip_suffix(".check.json")
                                .or_else(|| n.strip_suffix(".check.notice.json"))
                        }) {
                            if !checks.iter().any(|i| i == id) {
                                checks.push(id.to_string());
                            }
                        } else if p.extension().and_then(|e| e.to_str()) == Some(store::EXTENSION)
                            && let Some(id) = p.file_stem().and_then(|s| s.to_str())
                            && !ids.iter().any(|i| i == id)
                        {
                            ids.push(id.to_string());
                        }
                    }
                }
            };
            collect(first);
            while let Ok(more) = rx.recv_timeout(Duration::from_millis(150)) {
                collect(more);
            }
            if !ids.is_empty() {
                let _ = handle.emit("projects-changed", ids);
            }
            if !checks.is_empty() {
                let _ = handle.emit("check-changed", checks);
            }
            if settings_changed {
                let s = Settings::load();
                let _ = handle.emit("settings-changed", s.describe());
                // May replace this watcher; this thread then ends on its own.
                let _ = switch_library(&handle, &s);
            }
            if live && let Some(status) = handle.state::<AppState>().store().live() {
                let _ = handle.emit("live-status", status);
            }
        }
    });
    Ok(watcher)
}

/// Opens files given on the command line or by the OS (double-click on a
/// `.tectora` or `.tectorajob` file): each becomes a library job, the last
/// one is shown.
///
/// On its own thread: importing a received bundle can take a while, and
/// this runs from the event loop (macOS file open, a second launch), which
/// must never wait for it (audit 2026-11-22 HUNT-401).
fn open_files(app: &tauri::AppHandle, paths: impl IntoIterator<Item = PathBuf>) {
    let paths: Vec<PathBuf> = paths.into_iter().collect();
    if paths.is_empty() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || open_files_now(&app, paths));
}

/// [`open_files`] on the calling thread.
fn open_files_now(app: &tauri::AppHandle, paths: Vec<PathBuf>) {
    let state = app.state::<AppState>();
    let opened = bundle::open_paths(&state.store(), paths);
    // A file that does not open is told to the user like a failed import
    // (ERR-006), not only written to stderr, which a GUI app has none of.
    for (p, e) in opened.failed {
        log_err!("open {}: {e}", p.display());
        let err = AppError::from(e);
        if let Ok(mut queued) = state.open_errors.lock() {
            queued.push(err.clone());
        }
        let _ = app.emit("open-failed", err);
    }
    if let Some(id) = opened.last {
        if let Ok(mut pending) = state.pending_open.lock() {
            *pending = Some(id.clone());
        }
        let _ = app.emit("open-project", id);
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
}

/// Command-line arguments that name Tectora files.
fn file_args(args: impl IntoIterator<Item = String>) -> Vec<PathBuf> {
    args.into_iter()
        .map(PathBuf::from)
        .filter(|p| {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            (ext == store::EXTENSION || ext == bundle::EXTENSION) && p.is_file()
        })
        .collect()
}

/// The id of Tectora's own Quit item (macOS, see [`app_menu`]).
const QUIT_ID: &str = "tectora-quit";

/// Tauri's default menu, except that on macOS Quit (Cmd+Q) is Tectora's own
/// item: the predefined one ends the app through `terminate:` without any
/// close request, so the window's guard for unsaved edits never ran
/// (ERR-022; traced in tao 0.37, which sends only `LoopDestroyed`).
fn app_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<tauri::menu::Menu<R>> {
    let menu = tauri::menu::Menu::default(app)?;
    #[cfg(target_os = "macos")]
    let items = menu.items()?;
    #[cfg(target_os = "macos")]
    if let Some(app_menu) = items.first().and_then(|m| m.as_submenu()) {
        // The app submenu ends with the predefined Quit.
        let n = app_menu.items()?.len();
        if n > 0 {
            app_menu.remove_at(n - 1)?;
            let name = app.package_info().name.clone();
            app_menu.append(&tauri::menu::MenuItem::with_id(
                app,
                QUIT_ID,
                format!("Quit {name}"),
                true,
                Some("CmdOrCtrl+Q"),
            )?)?;
        }
    }
    Ok(menu)
}

/// Quit as a window close: the window's close-requested guard saves or asks
/// first, then the last closed window ends the app.
fn quit_through_close_guard<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let windows = app.webview_windows();
    if windows.is_empty() {
        app.exit(0);
    }
    for w in windows.values() {
        let _ = w.close();
    }
}

pub fn run() {
    tectora_core::applog::init("app");
    tectora_core::applog::install_panic_hook();
    let app = tauri::Builder::default()
        // A second launch (double-click while the app runs) hands its files
        // to this instance instead of opening another window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            open_files(app, file_args(argv.into_iter().skip(1)));
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .menu(app_menu)
        .on_menu_event(|app, event| {
            if event.id() == QUIT_ID {
                quit_through_close_guard(app);
            }
        })
        .setup(|app| {
            // Same folder as `tectora mcp`, so AI edits show up here.
            // A chosen folder that is gone (e.g. an unplugged network drive)
            // falls back to Documents/Tectora instead of failing to start.
            let mut dir = store::default_dir();
            let store = match Store::new(dir.clone()) {
                Ok(s) => s,
                Err(first) => {
                    dir = settings::builtin_projects_dir();
                    match Store::new(dir.clone()) {
                        Ok(s) => s,
                        Err(e) => {
                            use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                            app.dialog()
                                .message(format!(
                                    "Tectora cannot open its project folder:\n{}\n\n{first}\n{e}\n\n\
                                     Set TECTORA_PROJECTS_DIR to a folder you can write to.",
                                    dir.display()
                                ))
                                .title("Tectora")
                                .kind(MessageDialogKind::Error)
                                .blocking_show();
                            return Err(e.into());
                        }
                    }
                }
            };
            // The jobs seeded now, by example id: the UI names them in its
            // language once it knows it (`name_seeded_examples`, UX-012).
            let mut seeded: Vec<(String, String)> = Vec::new();
            // First run: seed the library with a couple of examples. Not
            // when the settings are damaged: the folder is then the default
            // one, not the user's (ERR-005).
            if store.list().is_empty() && Settings::load_checked().1.is_none() {
                for id in ["gable", "l-shape"] {
                    if let Some(ex) = examples::find(id)
                        && let Ok(job) = store.save(None, &ex.project())
                    {
                        seeded.push((id.to_string(), job));
                    }
                }
            }
            let (wake_tx, wake_rx) = std::sync::mpsc::channel();
            app.manage(AppState {
                store: RwLock::new(store),
                watcher: Mutex::new(None),
                pending_open: Mutex::new(None),
                open_errors: Mutex::new(Vec::new()),
                watcher_error: Mutex::new(None),
                seeded: Mutex::new(seeded),
                last_report: Mutex::new(None),
                outbox: tectora_core::outbox::Outbox::open_default(),
                relay: tectora_mcp::reports::Config::baked(),
                drain_lock: Mutex::new(()),
                drain_wake: Mutex::new(wake_tx),
            });
            start_report_drain(app.handle().clone(), wake_rx);
            set_watcher(app.handle(), dir);
            open_files(app.handle(), file_args(std::env::args().skip(1)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            projects_dir,
            list_projects,
            startup_warnings,
            take_open_errors,
            load_project,
            load_warnings,
            refresh_stored_result,
            save_project,
            save_project_checked,
            normalize_project,
            delete_project,
            list_deleted,
            restore_deleted,
            name_seeded_examples,
            duplicate_project,
            project_activity,
            result_recalculation,
            restore_offer_result,
            revert_last_change,
            revert_changes,
            take_back_revert,
            review_status,
            accept_changes,
            live_status,
            mcp_command,
            ai_assistants,
            connect_ai_assistant,
            create_standard,
            standard_part,
            list_examples,
            create_from_example,
            new_project,
            calc,
            calc_breakdown,
            check_windows,
            object_off_roof,
            check_wall_rules,
            dormer_host,
            check_dormer,
            roof_helper_context,
            roof_helper_preview,
            roof_helper_apply,
            round_arc,
            item_geometry,
            transform_part,
            offset_wall,
            set_tower,
            tower_preset,
            tower_preview,
            arc_edit,
            delete_part,
            replace_part,
            face_to_part,
            set_part_height,
            place_item,
            item_placement,
            list_attachments,
            attach_files,
            remove_attachment,
            open_attachment,
            export_job,
            export_preview,
            export_plan_file,
            save_png,
            import_job,
            take_snapshot,
            roof_check,
            check_status,
            decide_finding,
            confirm_unsure,
            end_check,
            allow_fix_round,
            take_pending_open,
            get_settings,
            update_settings,
            answer_folder_request,
            answer_file_request,
            answer_ai_change,
            open_folder,
            create_bug_report,
            bug_report_name,
            show_bug_report,
            bug_report_outbox,
            send_bug_reports,
            save_queued_bug_report,
            discard_bug_report,
            updates::update_check,
            updates::update_install
        ])
        .build(tauri::generate_context!())
        .expect("error while building Tectora");
    app.run(|_app, _event| {
        // macOS hands double-clicked files to a running app as an event.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = _event {
            open_files(_app, urls.into_iter().filter_map(|u| u.to_file_path().ok()));
        }
    });
}

#[cfg(test)]
mod tests {
    /// Commands that calculate a roof (twice for `review_status`) or read and
    /// copy whole files must not run on the window's main thread (ARCH-003).
    #[test]
    fn slow_commands_run_off_the_main_thread() {
        let src = include_str!("lib.rs");
        for name in [
            "list_projects",
            "load_project",
            "refresh_stored_result",
            "project_activity",
            "result_recalculation",
            "restore_offer_result",
            "review_status",
            "revert_last_change",
            "revert_changes",
            "take_back_revert",
            "accept_changes",
            "save_project",
            "duplicate_project",
            "delete_project",
            "attach_files",
            "remove_attachment",
            "import_job",
            "export_job",
            "list_examples",
            "calc",
            "calc_breakdown",
            "take_snapshot",
            "dormer_host",
            "check_dormer",
            "roof_check",
            // The findings panel's read loads the job (plan check-session, PR B).
            "check_status",
            // Its acts wait for the job's lock (fix-b1 TEST-008).
            "decide_finding",
            "confirm_unsure",
            "end_check",
            "allow_fix_round",
        ] {
            assert!(
                src.contains(&format!("#[tauri::command(async)]\nfn {name}(")),
                "`{name}` must be #[tauri::command(async)]"
            );
        }
    }

    /// The name of the function a line declares (`fn`, `pub fn`, `async
    /// fn`, … at the start of the line), if it declares one.
    fn declared_fn(line: &str) -> Option<&str> {
        let mut rest = line.trim_start();
        for q in ["pub(crate) ", "pub ", "async "] {
            rest = rest.strip_prefix(q).unwrap_or(rest);
        }
        let name = rest.strip_prefix("fn ")?;
        name.split(['(', '<']).next().filter(|n| !n.is_empty())
    }

    /// Each function of `src` declared at the start of a line, with the
    /// lines of its attribute block (doc comments and attributes above
    /// it), its signature (up to the line that opens the body) and its
    /// body (up to the `}` that closes it at the same indent).
    fn functions(src: &str) -> Vec<(String, String, String, String)> {
        let lines: Vec<&str> = src.lines().collect();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let Some(name) = declared_fn(line) else {
                continue;
            };
            let indent = line.len() - line.trim_start().len();
            let mut start = i;
            while start > 0 {
                let above = lines[start - 1].trim_start();
                if above.starts_with("#[") || above.starts_with("///") || above.starts_with("//") {
                    start -= 1;
                } else {
                    break;
                }
            }
            let attrs = lines[start..i].join("\n");
            let open = (i..lines.len())
                .find(|&j| lines[j].trim_end().ends_with('{') || lines[j].trim_end().ends_with(';'))
                .unwrap_or(i);
            let sig = lines[i..=open].join("\n");
            let close = (open + 1..lines.len())
                .find(|&j| {
                    let l = lines[j];
                    l.trim() == "}" && l.len() - l.trim_start().len() == indent
                })
                .unwrap_or(open);
            let body = lines[open + 1..=close.max(open)].join("\n");
            out.push((name.to_string(), attrs, sig, body));
        }
        out
    }

    /// The sync Tauri commands of `src` (`#[tauri::command]` without
    /// `async` anywhere in the attribute block, whatever else is in it),
    /// and those of them that use the library: `.store()`, `.store.` or
    /// `state.store`, or a call of a helper that reaches it. A helper is a
    /// function that is no command and takes `&AppState` / `State<AppState>`,
    /// gets the state from the app handle (`switch_library`), is a method
    /// of `impl AppState` (other than `store`, called as `.name(`), or
    /// calls a helper itself, however many levels deep (audit 2026-11-23
    /// TEST-1204).
    fn sync_store_users(src: &str) -> (Vec<String>, Vec<String>) {
        let fns = functions(src);
        let is_command = |attrs: &str| {
            attrs
                .lines()
                .any(|l| l.trim_start().starts_with("#[tauri::command"))
        };
        // The methods declared inside `impl AppState { … }` blocks.
        let mut methods: Vec<String> = Vec::new();
        let mut in_impl = false;
        for line in src.lines() {
            if line.starts_with("impl AppState") {
                in_impl = true;
            } else if in_impl && line == "}" {
                in_impl = false;
            } else if in_impl
                && let Some(name) = declared_fn(line)
                && name != "store"
            {
                methods.push(name.to_string());
            }
        }
        // A plain call `h(`, not `x.h(`, `x::h(` or `other_h(`.
        let calls = |body: &str, h: &str| {
            body.match_indices(&format!("{h}(")).any(|(at, _)| {
                !body[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':')
            })
        };
        let reaches = |body: &str, helpers: &[String]| {
            body.contains(".store()")
                || body.contains(".store.")
                || body.contains("state.store")
                || helpers.iter().any(|h| {
                    calls(body, h) || (methods.contains(h) && body.contains(&format!(".{h}(")))
                })
        };
        let mut helpers: Vec<String> = methods.clone();
        helpers.extend(
            fns.iter()
                .filter(|(name, attrs, sig, body)| {
                    !is_command(attrs)
                        && name != "store"
                        && (sig.contains("AppState")
                            || body.contains("state::<AppState>")
                            || name == "switch_library")
                })
                .map(|(name, ..)| name.clone()),
        );
        // Until no function that is no command calls a helper it is not.
        loop {
            let more: Vec<String> = fns
                .iter()
                .filter(|(name, attrs, _, body)| {
                    !is_command(attrs)
                        && name != "store"
                        && !helpers.contains(name)
                        && reaches(body, &helpers)
                })
                .map(|(name, ..)| name.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            helpers.extend(more);
        }
        let mut sync = Vec::new();
        let mut users = Vec::new();
        for (name, attrs, _, body) in &fns {
            let Some(attr) = attrs
                .lines()
                .find(|l| l.trim_start().starts_with("#[tauri::command"))
            else {
                continue;
            };
            if attr.contains("async") {
                continue;
            }
            sync.push(name.clone());
            if reaches(body, &helpers) {
                users.push(name.clone());
            }
        }
        (sync, users)
    }

    /// A command that runs on the window's main thread may only read the
    /// library: anything that writes takes the job's lock, which another
    /// program may hold for seconds (audit 2026-11-23 ARCH-1001). A new
    /// sync command that touches the store fails here until it is made
    /// `#[tauri::command(async)]` or shown to only read. The scan reads
    /// each command's whole attribute block and sees the store through a
    /// helper too (audit 2026-11-23 TEST-1104).
    #[test]
    fn sync_commands_only_read_the_library() {
        let src = include_str!("lib.rs").replace("\r\n", "\n");
        let reads_only = [
            "projects_dir",
            "live_status",
            "list_attachments",
            "open_attachment",
        ];
        // Reviewed (audit 2026-11-23 TEST-1104): they switch the library
        // through `switch_library`, which writes the store only when the
        // jobs folder changed, a rare press in Settings. Kept sync until a
        // freeze is measured (owner decision 2026-11-23).
        let reviewed = ["update_settings", "answer_folder_request"];
        let (sync, users) = sync_store_users(&src);
        for name in &users {
            assert!(
                reads_only.contains(&name.as_str()) || reviewed.contains(&name.as_str()),
                "`{name}` uses the library on the main thread: make it #[tauri::command(async)]"
            );
        }
        for name in reviewed {
            assert!(
                users.iter().any(|u| u == name),
                "`{name}` no longer uses the library on the main thread: take it off the list"
            );
        }
        assert!(sync.len() > 5, "no sync commands found: the scan is broken");
    }

    /// The scan above on made-up commands: a second attribute between
    /// `#[tauri::command]` and `fn`, a store use through a helper, through
    /// `switch_library`, through a helper of a helper, an `AppState`
    /// method and the `store` field are all seen (TEST-1204); async
    /// commands and commands that do not touch the store are not flagged.
    #[test]
    fn the_sync_command_scan_sees_attributes_and_helpers() {
        // Each line starts with `|`, so the scan of lib.rs itself does not
        // take these for commands.
        let src = r#"
|struct AppState { store: u8 }
|
|fn wipe_all(state: &AppState) {
|    state.store();
|}
|
|fn switch_library(app: &AppHandle) {
|    let state = app.state::<AppState>();
|}
|
|/// Doc.
|#[tauri::command]
|#[allow(clippy::needless_pass_by_value)]
|fn with_allow(state: State<AppState>) {
|    state.store().delete("x");
|}
|
|#[tauri::command]
|fn through_helper(state: State<AppState>) {
|    wipe_all(&state);
|}
|
|#[tauri::command]
|fn through_switch(app: AppHandle) {
|    switch_library(&app).ok();
|}
|
|#[tauri::command(async)]
|fn off_thread(state: State<AppState>) {
|    state.store().save();
|}
|
|#[tauri::command]
|fn no_store(path: String) {
|    Settings::load();
|}
|
|fn helper_a(state: &AppState) {
|    state.store().delete("x");
|}
|
|fn helper_b(id: &str) {
|    helper_a(GLOBAL);
|}
|
|#[tauri::command]
|fn two_levels(id: String) {
|    helper_b(&id);
|}
|
|impl AppState {
|    fn wipe(&self) {
|        self.store().delete("x");
|    }
|}
|
|#[tauri::command]
|fn through_method(state: State<AppState>) {
|    state.wipe();
|}
|
|#[tauri::command]
|fn through_field(state: State<AppState>) {
|    state.inner().store.write().unwrap().delete("x");
|}
|
|#[tauri::command]
|fn other_helper(state: State<AppState>) {
|    other_helper_a(1);
|}
"#
        .replace('|', "");
        let (sync, mut users) = sync_store_users(&src);
        users.sort();
        assert_eq!(
            sync,
            [
                "with_allow",
                "through_helper",
                "through_switch",
                "no_store",
                "two_levels",
                "through_method",
                "through_field",
                "other_helper"
            ]
        );
        assert_eq!(
            users,
            [
                "through_field",
                "through_helper",
                "through_method",
                "through_switch",
                "two_levels",
                "with_allow"
            ]
        );
    }

    /// Double-click open and start-up arguments (TEST-008): Tectora files
    /// in any case of their extension are taken in order; folders that look
    /// like one, missing files, other types and flags are not.
    #[test]
    fn file_args_take_tectora_files_in_any_case_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!(
            "tectora-file-args-{}-{}",
            std::process::id(),
            tectora_core::store::now_ms()
        ));
        std::fs::create_dir_all(dir.join("folder.tectora")).unwrap();
        let file = |name: &str| {
            let p = dir.join(name);
            std::fs::write(&p, "{}").unwrap();
            p.display().to_string()
        };
        let a = file("a.tectora");
        let b = file("B.TECTORA");
        let c = file("Zakázka Nový Dům.TectoraJob");
        let txt = file("notes.txt");
        let no_ext = file("tectora");
        let args = vec![
            "/Applications/Tectora.app/Contents/MacOS/Tectora".to_string(),
            "--flag".to_string(),
            a.clone(),
            dir.join("folder.tectora").display().to_string(),
            b.clone(),
            dir.join("missing.tectora").display().to_string(),
            txt,
            no_ext,
            c.clone(),
        ];
        let got = super::file_args(args);
        let want: Vec<std::path::PathBuf> =
            [a, b, c].iter().map(std::path::PathBuf::from).collect();
        assert_eq!(got, want);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
