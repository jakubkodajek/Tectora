//! Dev-only HTTP bridge so the desktop UI runs in a plain browser.
//!
//! `app/preview.html` replaces Tauri's `invoke` with a POST to this server,
//! which answers the same commands as `app/src-tauri/src/lib.rs` over a
//! `Store`. It also reports file changes in the library (the Tauri watcher's
//! `projects-changed` and `live-status` events) through `GET /__events`, so
//! edits made by `tectora mcp --dir <same folder>` show up live in the browser.
//!
//! Run: `cargo run -p tectora-core --example ui_bridge -- [library dir] [port]`
//! (defaults: `target/ui-preview-library`, 7878). Usually started by
//! `npm run preview` in `app/`.
//!
//! Keep the command list in sync with `app/src-tauri/src/lib.rs` (checked by
//! `tests/app_commands.rs`: names and arguments). Unknown
//! commands return an error that the preview shows in the browser console.
//! Listens on 127.0.0.1 only, and answers only the preview page
//! (`Origin: http://localhost:<TECTORA_PREVIEW_PORT>`, default 1430) and
//! clients without a browser (no `Origin`): another web page open in the
//! developer's browser could otherwise move the jobs folder, copy local files
//! into the library or write files (ARCH-009).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};
use tectora_core::examples::{StandardRoof, standard_roof};
use tectora_core::settings::Settings;
use tectora_core::store::{self, Store, USER_ACTOR, card_outlines};
use tectora_core::{Project, assistants, bundle, examples};

/// AI apps "connected" in the preview besides Claude Desktop, which always
/// shows as connected (see `ai_assistants` below).
/// Example jobs seeded at start (example id, job id), named in the UI's
/// language by `name_seeded_examples` (as the app does, UX-012).
static SEEDED: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
static PREVIEW_CONNECTED: std::sync::Mutex<Vec<assistants::Assistant>> =
    std::sync::Mutex::new(Vec::new());
/// AI apps whose checker agent the preview's Connect "installed" (none at
/// start, so Fix shows on Claude Desktop's row).
static PREVIEW_CHECKERS: std::sync::Mutex<Vec<assistants::Assistant>> =
    std::sync::Mutex::new(Vec::new());

/// How Claude Desktop's checker agent stands in the preview, besides the
/// default (missing until Connect installs it): `outdated`, `foreign`,
/// `unreadable`, or `io` (missing, and Connect reports that the checker
/// file could not be written beside the written entry). Set at start by
/// `TECTORA_PREVIEW_CHECKER`, and by the test hook `POST /__checker`
/// (`{"state": …}`, `null` for the default), which E2E uses since one
/// bridge serves the whole run; `__reset` goes back to the variable's.
static PREVIEW_CHECKER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

const CHECKER_SCENARIOS: [&str; 4] = ["outdated", "foreign", "unreadable", "io"];

/// `TECTORA_PREVIEW_CHECKER`, when it names a scenario.
fn env_checker_scenario() -> Option<String> {
    std::env::var("TECTORA_PREVIEW_CHECKER")
        .ok()
        .filter(|s| CHECKER_SCENARIOS.contains(&s.as_str()))
}

/// Sets Claude Desktop's checker scenario (see [`PREVIEW_CHECKER`]); a
/// scenario starts with the checker not installed by Connect yet.
fn set_checker_scenario(scenario: Option<String>) -> Result<(), String> {
    if let Some(s) = &scenario
        && !CHECKER_SCENARIOS.contains(&s.as_str())
    {
        return Err(format!(
            "invalid_input: checker scenario must be one of {CHECKER_SCENARIOS:?}, not {s:?}"
        ));
    }
    let mut checkers = PREVIEW_CHECKERS.lock().unwrap_or_else(|e| e.into_inner());
    checkers.retain(|a| *a != assistants::Assistant::ClaudeDesktop);
    *PREVIEW_CHECKER.lock().unwrap_or_else(|e| e.into_inner()) = scenario;
    Ok(())
}

fn checker_scenario() -> Option<String> {
    PREVIEW_CHECKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// The checker agent file the preview names for `a` (never written).
fn preview_checker_file(a: assistants::Assistant) -> String {
    let name = assistants::agents::NAME;
    match a {
        assistants::Assistant::ClaudeDesktop => format!("~/.claude/agents/{name}.md"),
        assistants::Assistant::Codex => format!("~/.codex/agents/{name}.toml"),
        assistants::Assistant::Antigravity => format!("~/.gemini/config/agents/{name}.md"),
    }
}

fn preview_assistants() -> Vec<Value> {
    let connected = PREVIEW_CONNECTED.lock().unwrap_or_else(|e| e.into_inner());
    let checkers = PREVIEW_CHECKERS.lock().unwrap_or_else(|e| e.into_inner());
    assistants::Assistant::ALL
        .iter()
        .map(|&a| {
            let state = if a == assistants::Assistant::Antigravity {
                "not_installed"
            } else if a == assistants::Assistant::ClaudeDesktop || connected.contains(&a) {
                "connected"
            } else {
                "not_connected"
            };
            let mut row = json!({ "id": a, "name": a.name(), "state": state, "files": [] });
            if state != "not_installed" {
                let installed = checkers.contains(&a);
                let scenario = (a == assistants::Assistant::ClaudeDesktop)
                    .then(checker_scenario)
                    .flatten();
                let checker = match scenario.as_deref() {
                    _ if installed => "current",
                    Some(s @ ("outdated" | "foreign" | "unreadable")) => s,
                    _ => "missing",
                };
                row["checker"] = json!({
                    "state": checker,
                    "file": preview_checker_file(a),
                });
            }
            row
        })
        .collect()
}

/// Largest request body accepted (a project with attachments metadata).
const MAX_BODY: usize = 64 * 1024 * 1024;

fn arg<T: serde::de::DeserializeOwned>(a: &Value, key: &str) -> Result<T, Fail> {
    serde_json::from_value(a.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("argument {key}: {e}").into())
}

fn to_json<T: serde::Serialize>(v: T) -> Result<Value, Fail> {
    serde_json::to_value(v).map_err(|e| e.to_string().into())
}

/// A failed command, as the app's `AppError` gives it: `{code, id, detail}`
/// for errors with a code (library, files, limits), so the UI shows the same
/// translated message as in the app; plain text otherwise.
struct Fail(Value);

impl From<String> for Fail {
    fn from(e: String) -> Self {
        Fail(Value::String(e))
    }
}

impl From<&str> for Fail {
    fn from(e: &str) -> Self {
        Fail(Value::String(e.to_string()))
    }
}

impl From<tectora_core::store::StoreError> for Fail {
    fn from(e: tectora_core::store::StoreError) -> Self {
        Fail(json!({ "code": e.code(), "id": e.id(), "detail": e.to_string() }))
    }
}

impl From<tectora_core::store::FileError> for Fail {
    fn from(e: tectora_core::store::FileError) -> Self {
        Fail(json!({ "code": e.code, "id": e.id, "detail": e.detail }))
    }
}

impl From<tectora_core::checksession::CheckError> for Fail {
    fn from(e: tectora_core::checksession::CheckError) -> Self {
        Fail(json!({ "code": e.code, "detail": e.detail }))
    }
}

fn coded(code: &str, detail: impl std::fmt::Display) -> Fail {
    Fail(json!({ "code": code, "detail": detail.to_string() }))
}

/// The calculation commands, with the app's own bodies
/// (`tectora_core::commands`) and its error codes (`out_of_range`,
/// `too_many`, `internal`), so the UI shows the same translated message as
/// in the app.
fn calc_command(cmd: &str, a: &Value) -> Option<Result<Value, Value>> {
    use tectora_core::commands;
    let project = || {
        arg::<Project>(a, "project")
            .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))
    };
    let err = |e: commands::CommandError| to_json(e).unwrap_or(Value::Null);
    Some(match cmd {
        "calc" => project().and_then(|p| commands::calc(&p).map_err(err)),
        "calc_breakdown" => project().and_then(|p| commands::calc_breakdown(&p).map_err(err)),
        "take_snapshot" => project().and_then(|p| {
            commands::take_snapshot(&p)
                .map_err(err)
                .map(|s| to_json(s).unwrap_or(Value::Null))
        }),
        "check_windows" => project().and_then(|p| commands::check_windows(&p).map_err(err)),
        "check_wall_rules" => project().and_then(|p| {
            let before = arg::<Project>(a, "before")
                .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))?;
            commands::check_wall_rules(&before, &p).map_err(err)
        }),
        "object_off_roof" => project().and_then(|p| {
            let before = arg::<Project>(a, "before")
                .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))?;
            commands::object_off_roof(&before, &p).map_err(err)
        }),
        "roof_helper_context" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let (part, edge) = (arg(a, "part").map_err(bad)?, arg(a, "edge").map_err(bad)?);
            let with_points = arg::<bool>(a, "withPoints").map_err(bad)?;
            commands::roof_helper_context(&p, part, edge, with_points).map_err(err)
        }),
        "roof_helper_preview" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let (part, edge) = (arg(a, "part").map_err(bad)?, arg(a, "edge").map_err(bad)?);
            let req = arg(a, "request").map_err(bad)?;
            commands::roof_helper_preview(&p, part, edge, &req).map_err(err)
        }),
        "roof_helper_apply" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let (part, edge) = (arg(a, "part").map_err(bad)?, arg(a, "edge").map_err(bad)?);
            let req = arg(a, "request").map_err(bad)?;
            commands::roof_helper_apply(&p, part, edge, &req)
                .map_err(err)
                .map(|p| to_json(p).unwrap_or(Value::Null))
        }),
        "round_arc" => arg::<tectora_core::edit::round::ArcInput>(a, "input")
            .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))
            .and_then(|i| commands::round_arc(&i).map_err(err)),
        "delete_part" => project().and_then(|p| {
            let part = arg(a, "part")
                .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))?;
            commands::delete_part(&p, part).map_err(err)
        }),
        "replace_part" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let part = arg(a, "part").map_err(bad)?;
            let new = arg(a, "new").map_err(bad)?;
            commands::replace_part(&p, part, new).map_err(err)
        }),
        "transform_part" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let part = arg(a, "part").map_err(bad)?;
            let map = arg(a, "map").map_err(bad)?;
            let copies = arg(a, "copies").map_err(bad)?;
            commands::transform_part(&p, part, map, copies).map_err(err)
        }),
        "offset_wall" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let (part, edge) = (arg(a, "part").map_err(bad)?, arg(a, "edge").map_err(bad)?);
            let dist = arg(a, "dist").map_err(bad)?;
            commands::offset_wall(&p, part, edge, dist)
                .map_err(err)
                .map(|p| to_json(p).unwrap_or(Value::Null))
        }),
        "set_tower" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let index: Option<usize> = arg(a, "index").map_err(bad)?;
            let tower = arg(a, "tower").map_err(bad)?;
            commands::set_tower(&p, index, tower).map_err(err)
        }),
        "tower_preset" => (|| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let kind = arg(a, "kind").map_err(bad)?;
            let center = arg(a, "center").map_err(bad)?;
            let width = arg(a, "width").map_err(bad)?;
            let base = arg(a, "baseHeight").map_err(bad)?;
            commands::tower_preset(kind, center, width, base)
                .map_err(err)
                .map(|t| to_json(t).unwrap_or(Value::Null))
        })(),
        "tower_preview" => arg::<tectora_core::tower::Tower>(a, "tower")
            .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))
            .and_then(|t| commands::tower_preview(&t).map_err(err)),
        "arc_edit" => project().and_then(|p| {
            let bad = |Fail(e): Fail| json!({ "code": "invalid_input", "detail": e });
            let part = arg(a, "part").map_err(bad)?;
            let edit = arg(a, "edit").map_err(bad)?;
            commands::arc_edit(&p, part, edit)
                .map_err(err)
                .map(|p| to_json(p).unwrap_or(Value::Null))
        }),
        "check_dormer" => project().and_then(|p| {
            let index = arg::<usize>(a, "index")
                .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))?;
            let before = arg::<Option<Project>>(a, "before")
                .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))?;
            commands::check_dormer_edit(before.as_ref(), &p, index).map_err(err)?;
            Ok(Value::Null)
        }),
        "dormer_host" => project().and_then(|p| {
            let index = arg::<usize>(a, "index")
                .map_err(|Fail(e)| json!({ "code": "invalid_input", "detail": e }))?;
            commands::dormer_host(&p, index).map_err(err)
        }),
        _ => return None,
    })
}

/// Loading and saving a job, with the library's own error (see `serve`).
fn store_command(store: &Store, cmd: &str, a: &Value) -> Option<Result<Value, Fail>> {
    let id = arg::<String>(a, "id").ok()?;
    match cmd {
        "load_project" => Some(
            store
                .load(&id)
                .map(|p| to_json(p).unwrap_or(Value::Null))
                .map_err(Fail::from),
        ),
        // As the app: what reading the job left out of it; empty when it
        // cannot be read (load_project says why).
        "load_warnings" => Some(Ok(store
            .load_warnings(&id)
            .map(|ws| to_json(ws).unwrap_or(Value::Null))
            .unwrap_or_else(|_| json!([])))),
        // As the app: the change-log entry (time and summary) when the
        // stored result was recalculated, else null; an error is logged,
        // the job still opens.
        "refresh_stored_result" => Some(Ok(match store.refresh_entry(&id) {
            Ok(entry) => to_json(entry).unwrap_or(Value::Null),
            Err(e) => {
                eprintln!("ui_bridge: stored result of {id} not recalculated: {e}");
                Value::Null
            }
        })),
        "save_project" => {
            let project = arg::<Project>(a, "project").ok()?;
            let before = store.load(&id).ok();
            let restored = arg::<Option<tectora_core::commands::RestoredObjects>>(a, "restored")
                .ok()
                .flatten()
                .unwrap_or_default();
            if let Err(e) =
                tectora_core::commands::check_write_restoring(before.as_ref(), &project, &restored)
            {
                return Some(Err(Fail(to_json(e).unwrap_or(Value::Null))));
            }
            Some(
                store
                    .save(Some(id), &project)
                    .map(Value::String)
                    .map_err(Fail::from),
            )
        }
        // As the app: saved, or `conflict` with the current file.
        "save_project_checked" => {
            let project = arg::<Project>(a, "project").ok()?;
            let base = arg::<Project>(a, "base").ok()?;
            let restored = arg::<Option<tectora_core::commands::RestoredObjects>>(a, "restored")
                .ok()
                .flatten()
                .unwrap_or_default();
            if let Err(e) =
                tectora_core::commands::check_write_restoring(Some(&base), &project, &restored)
            {
                return Some(Err(Fail(to_json(e).unwrap_or(Value::Null))));
            }
            Some(
                store
                    .save_checked(&id, &project, &base)
                    .map(|r| to_json(r).unwrap_or(Value::Null))
                    .map_err(Fail::from),
            )
        }
        // Reverts with their codes too (`revert_conflict`, ERR-001).
        // `expectTs`: the entry the button was drawn on (`revert_stale`
        // when another change is the latest by now, ERR-801).
        // As Revert all, with `repaired` (ERR-1502).
        "revert_last_change" => {
            let expect = arg::<Option<u64>>(a, "expectTs").ok()?;
            Some(
                store
                    .revert_last_reported(&id, USER_ACTOR, None, expect)
                    .map(|r| to_json(r).unwrap_or(Value::Null))
                    .map_err(Fail::from),
            )
        }
        // The offer's own stored result back, by the engine's entry.
        "restore_offer_result" => {
            let ts = arg::<u64>(a, "entryTsMs").ok()?;
            Some(
                store
                    .restore_offer_result(&id, ts, USER_ACTOR, None)
                    .map(|p| to_json(p).unwrap_or(Value::Null))
                    .map_err(Fail::from),
            )
        }
        // With the number of entries undone, as the app (ERR-1002).
        // `seenTs`: the newest entry the editor has applied, for its Undo
        // (`revert_stale` when a newer one is there, ERR-1704).
        "revert_changes" => {
            let ts = arg::<u64>(a, "tsMs").ok()?;
            let seen = arg::<Option<u64>>(a, "seenTs").ok()?;
            // `review`: the banner's Revert all of the review starting at
            // `tsMs` (ADR 0007, ERR-1905), as the app.
            let review = arg::<Option<bool>>(a, "review").ok().flatten() == Some(true);
            Some(
                if review {
                    store.revert_review(&id, ts, USER_ACTOR, None)
                } else {
                    store.revert_to_counted_seen(&id, ts, seen, USER_ACTOR, None)
                }
                .map(|r| to_json(r).unwrap_or(Value::Null))
                .map_err(Fail::from),
            )
        }
        // The editor's Undo / Redo of a review revert, logged (UX-1601).
        "take_back_revert" => {
            let ts = arg::<u64>(a, "revertTs").ok()?;
            let seen = arg::<u64>(a, "seenTs").ok()?;
            Some(
                store
                    .take_back_revert(&id, ts, seen, USER_ACTOR)
                    .map(|r| to_json(r).unwrap_or(Value::Null))
                    .map_err(Fail::from),
            )
        }
        _ => None,
    }
}

fn handle(store: &Store, cmd: &str, a: &Value) -> Result<Value, Fail> {
    let id = || arg::<String>(a, "id");
    match cmd {
        "projects_dir" => to_json(store.dir.display().to_string()),
        "list_projects" => {
            let (projects, broken) = store.scan()?;
            let foreign = store.foreign_entries();
            Ok(json!({ "projects": projects, "broken": broken, "foreign": foreign }))
        }
        // As the app: a damaged settings file is reported (ERR-005).
        "startup_warnings" => Ok(json!(
            Settings::load_checked()
                .1
                .map(|d| json!({ "code": "settings_unreadable", "detail": d }))
                .into_iter()
                .collect::<Vec<_>>()
        )),
        // TECTORA_PREVIEW_UPDATE=0.2.0 shows the update offer in the library.
        "update_check" => Ok(std::env::var("TECTORA_PREVIEW_UPDATE").map_or(
            Value::Null,
            |version| json!({ "version": version, "notes": "- Preview release notes" }),
        )),
        "update_install" => Err("updates are not installed in the preview".into()),
        "project_activity" => to_json(store.activity_items(&id()?)),
        "result_recalculation" => to_json(store.recalculation(&id()?)),
        "review_status" => to_json(store.review_status(&id()?)?),
        "accept_changes" => to_json(store.mark_reviewed(&id()?, arg(a, "tsMs")?)?),
        // The findings panel, as the app (`Store::check_status` and the
        // user's acts on the check).
        "check_status" => to_json(store.check_status(&id()?)?),
        "decide_finding" => {
            let decision: Option<tectora_core::checksession::DecisionKind> = arg(a, "decision")?;
            to_json(store.decide_finding(&id()?, arg(a, "finding")?, decision)?)
        }
        "confirm_unsure" => {
            to_json(store.confirm_unsure(&id()?, arg(a, "reading")?, arg(a, "confirmed")?)?)
        }
        "end_check" => to_json(store.end_check(&id()?)?),
        "allow_fix_round" => to_json(store.allow_fix_round(&id()?)?),
        "live_status" => to_json(store.live()),
        "mcp_command" => Ok(json!({
            "command": "cargo",
            "args": ["run", "-q", "-p", "tectora-cli", "--", "mcp", "--dir", store.dir.display().to_string()],
        })),
        // The preview never touches the developer's own AI app settings: it
        // shows Claude Desktop connected with its checker agent missing and
        // Antigravity not installed, and Connect only flips the state in
        // memory.
        "ai_assistants" => to_json(preview_assistants()),
        "connect_ai_assistant" => {
            let which: assistants::Assistant = arg(a, "id")?;
            let mut connected = PREVIEW_CONNECTED.lock().unwrap_or_else(|e| e.into_inner());
            if which == assistants::Assistant::Antigravity {
                return Err("ai_not_installed: Antigravity is not installed for this user".into());
            }
            // Claude Desktop's entry is there from the start.
            let entry_there =
                which == assistants::Assistant::ClaudeDesktop || connected.contains(&which);
            if !connected.contains(&which) {
                connected.push(which);
            }
            // The checker agent is "installed" beside the entry, as the app
            // does (ADR 0012); a file the user keeps is left, and in the
            // `io` scenario it cannot be written.
            let scenario = (which == assistants::Assistant::ClaudeDesktop)
                .then(checker_scenario)
                .flatten();
            let mut checkers = PREVIEW_CHECKERS.lock().unwrap_or_else(|e| e.into_inner());
            let checker_there = checkers.contains(&which)
                || matches!(scenario.as_deref(), Some("foreign" | "unreadable"));
            if scenario.as_deref() == Some("io") {
                let file = preview_checker_file(which);
                return Ok(json!({
                    "change": if entry_there { "unchanged" } else { "added" },
                    "checker_problem": {
                        "code": "ai_agent_io",
                        "file": file,
                        "detail": format!("{file}: Permission denied (os error 13)"),
                    },
                }));
            }
            if !checker_there {
                checkers.push(which);
            }
            // The app's answer: the change, and the checker's failure
            // beside it when there is one.
            Ok(json!({
                "change": if entry_there && checker_there { "unchanged" } else { "added" },
            }))
        }
        "load_project" => to_json(store.load(&id()?)?),
        "save_project" => {
            let project: Project = arg(a, "project")?;
            to_json(store.save(arg(a, "id")?, &project)?)
        }
        "normalize_project" => to_json(arg::<Project>(a, "project")?),
        "delete_project" => to_json(store.delete(&id()?, USER_ACTOR, "Deleted in the app")?),
        "list_deleted" => to_json(store.trash()),
        "restore_deleted" => to_json(store.restore(&arg::<String>(a, "entry")?)?),
        "name_seeded_examples" => {
            let names: std::collections::HashMap<String, String> = arg(a, "names")?;
            let seeded = std::mem::take(&mut *SEEDED.lock().unwrap_or_else(|e| e.into_inner()));
            to_json(examples::rename_seeded(store, &seeded, &names)?)
        }
        "duplicate_project" => {
            let source = id()?;
            let mut project = store.load(&source)?;
            let name: String = arg(a, "name")?;
            tectora_core::edit::check_job_name(&name).map_err(|d| coded("out_of_range", d))?;
            tectora_core::library::prepare_copy(&mut project, &name, arg(a, "job")?);
            let with_files = arg::<Option<bool>>(a, "withFiles")?.unwrap_or(true);
            to_json(store.copy_job(&source, &project, with_files, None)?)
        }
        "list_attachments" => to_json(store.attachments(&id()?)),
        // The app's roof check: the editor's project, the job's files.
        "roof_check" => {
            let job: String = arg(a, "id")?;
            let project: Project = arg(a, "project")?;
            // As the app: `None` when the files cannot be listed (ERR-003).
            let attachments = store.try_attachments(&job).ok();
            to_json(tectora_core::commands::roof_check_listed(
                &project,
                attachments.as_deref(),
            ))
        }
        "attach_files" => {
            let job = id()?;
            let paths: Vec<String> = arg(a, "paths")?;
            let names: Result<Vec<String>, _> = paths
                .iter()
                .map(|p| store.attach_file(&job, &PathBuf::from(p)))
                .collect();
            to_json(names?)
        }
        "remove_attachment" => {
            store.remove_attachment(
                &id()?,
                &arg::<String>(a, "name")?,
                USER_ACTOR,
                "Removed in the app",
            )?;
            Ok(Value::Null)
        }
        "open_attachment" => Err("open_attachment is not available in the browser preview".into()),
        "export_job" => {
            let dest = bundle::with_extension(&PathBuf::from(arg::<String>(a, "path")?));
            bundle::export(store, &id()?, &dest)?;
            Ok(Value::Null)
        }
        "export_preview" => {
            let project = arg::<Project>(a, "project")?;
            let names =
                arg::<Option<BTreeMap<String, String>>>(a, "lineNames")?.unwrap_or_default();
            tectora_core::commands::export_preview(
                &project,
                arg::<String>(a, "title")?,
                arg::<String>(a, "stamp")?,
                &names,
            )
            .map_err(|e| coded(e.code, e.detail))
        }
        "export_plan_file" => {
            let path = PathBuf::from(arg::<String>(a, "path")?);
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let names =
                arg::<Option<BTreeMap<String, String>>>(a, "lineNames")?.unwrap_or_default();
            let bytes = tectora_core::export::checked_sheet_file_named(
                &arg::<Project>(a, "project")?,
                &arg::<String>(a, "stamp")?,
                &ext,
                &names,
            )
            .map_err(|d| coded("out_of_range", d))?;
            std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "save_png" => {
            let bytes = arg::<Vec<u8>>(a, "bytes")?;
            std::fs::write(PathBuf::from(arg::<String>(a, "path")?), bytes)
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "import_job" => to_json(bundle::open_path_named(
            store,
            &PathBuf::from(arg::<String>(a, "path")?),
        )?),
        "take_pending_open" => Ok(Value::Null),
        "take_open_errors" => Ok(serde_json::json!([])),
        "create_standard" | "standard_part" => {
            let kind: StandardRoof = arg(a, "kind")?;
            let pitch: f64 = arg(a, "pitchDeg")?;
            let name = arg::<Option<String>>(a, "name")?;
            tectora_core::commands::check_standard_roof(
                name.as_deref().filter(|_| cmd == "create_standard"),
                arg(a, "length")?,
                arg(a, "width")?,
                pitch,
                arg(a, "eaveHeight")?,
                arg(a, "overhang")?,
            )
            .map_err(|e| Fail(to_json(e).unwrap_or(Value::Null)))?;
            let part = standard_roof(
                kind,
                arg(a, "length")?,
                arg(a, "width")?,
                pitch,
                arg(a, "eaveHeight")?,
                arg(a, "overhang")?,
            );
            if cmd == "standard_part" {
                return to_json(part);
            }
            let mut project = Project::new(arg::<String>(a, "name")?);
            project.parts.push(part);
            to_json(store.save(None, &project)?)
        }
        "list_examples" => Ok(Value::Array(
            examples::EXAMPLES
                .iter()
                .map(|e| {
                    json!({
                        "id": e.id,
                        "name": e.name,
                        "description": e.description,
                        "outlines": card_outlines(&e.project()),
                        "lines": store::roof_lines(&e.project()),
                    })
                })
                .collect(),
        )),
        "create_from_example" => {
            let example_id: String = arg(a, "exampleId")?;
            let example = examples::find(&example_id)
                .ok_or_else(|| format!("unknown example {example_id}"))?;
            let mut project = example.project();
            if let Some(name) = arg::<Option<String>>(a, "name")?.filter(|n| !n.trim().is_empty()) {
                project.name = name;
            }
            to_json(store.save(None, &project)?)
        }
        "new_project" => {
            let mut project = examples::find("gable").expect("built-in example").project();
            let name: String = arg(a, "name")?;
            tectora_core::edit::check_job_name(&name).map_err(|d| coded("out_of_range", d))?;
            project.name = name;
            to_json(store.save(None, &project)?)
        }
        "item_geometry" => {
            let request: tectora_core::commands::GeometryRequest = arg(a, "request")?;
            tectora_core::commands::item_geometry(&request)
                .map_err(|e| Fail(to_json(e).unwrap_or(Value::Null)))
        }
        "face_to_part" => {
            let mut project = arg::<Project>(a, "project")?;
            tectora_core::edit::face_to_part(
                &mut project,
                arg(a, "index")?,
                &arg::<String>(a, "name")?,
                arg(a, "pitchDeg")?,
                arg(a, "eaveHeight")?,
                arg(a, "overhang")?,
            )
            .map_err(|d| coded("refused", d))?;
            to_json(project)
        }
        // Bounded like `calc` (`tectora_core::commands`, HUNT-2001).
        "item_placement" => {
            let project = arg::<Project>(a, "project")?;
            let it = tectora_core::edit::transform::ItemRef {
                kind: arg(a, "kind")?,
                index: arg(a, "index")?,
            };
            let placed = tectora_core::commands::item_placement(&project, it)
                .map_err(|e| coded(e.code, e.detail))?;
            to_json(placed)
        }
        "place_item" => {
            let project = arg::<Project>(a, "project")?;
            let it = tectora_core::edit::transform::ItemRef {
                kind: arg(a, "kind")?,
                index: arg(a, "index")?,
            };
            let moved = tectora_core::commands::place_item(
                &project,
                it,
                arg::<Option<f64>>(a, "fromEave")?,
                arg::<Option<f64>>(a, "fromLeft")?,
                arg::<Option<f64>>(a, "fromRight")?,
            )
            .map_err(|e| coded(e.code, e.detail))?;
            to_json(moved)
        }
        "set_part_height" => {
            let mut project = arg::<Project>(a, "project")?;
            project
                .check_input()
                .map_err(|e| coded(e.code, e.message))?;
            tectora_core::edit::height::set_part_height(
                &mut project,
                arg(a, "part")?,
                arg(a, "height")?,
            )
            .map_err(|d| coded("refused", d))?;
            to_json(project)
        }
        // Settings live in `target/ui-preview-config` (see `main`). A new
        // projects folder set through the bridge is served from then on
        // (`serve`); one set by another process (MCP) is not.
        "get_settings" => Ok(Settings::view_in_use(&store.dir)),
        "update_settings" => {
            let patch = a.get("patch").cloned().unwrap_or(Value::Null);
            // Read, changed and written under the settings lock (TEST-307);
            // the user's own save may write over a damaged file (ERR-301).
            // Over a damaged file a save that names no folder keeps the
            // library in use (review r4 CODE-001).
            let (_, next) = Settings::update_over_damaged(&store.dir, |s| s.patched(&patch))
                .map_err(|e| e.code().to_string())?;
            Ok(next.describe())
        }
        "answer_folder_request" => {
            let allow = a.get("allow").and_then(Value::as_bool).unwrap_or(false);
            let shown = a
                .get("changes")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let (_, next) = Settings::update(|s| s.answer_folder_request(&shown, allow))
                .map_err(|e| e.code().to_string())?;
            Ok(next.describe())
        }
        "answer_file_request" => {
            let allow = a.get("allow").and_then(Value::as_bool).unwrap_or(false);
            let shown = a.get("path").and_then(Value::as_str).unwrap_or_default();
            let (_, next) =
                Settings::update(|s| Ok(s.answer_file_request(std::path::Path::new(shown), allow)))
                    .map_err(|e| e.code().to_string())?;
            Ok(next.describe())
        }
        "answer_ai_change" => {
            let id = a.get("id").and_then(Value::as_u64).ok_or("invalid_value")?;
            let revert = a.get("revert").and_then(Value::as_bool).unwrap_or(false);
            let (_, next) = Settings::update(|s| s.answer_ai_change(id, revert))
                .map_err(|e| e.code().to_string())?;
            Ok(next.describe())
        }
        "open_folder" => Err("open_folder is not available in the browser preview".into()),
        "create_bug_report" => {
            use tectora_core::bugreport::{Dest, Request};
            let request = arg::<Request>(a, "request")?;
            if let Some(p) = arg::<Option<String>>(a, "path")? {
                let made = tectora_core::bugreport::create(
                    store,
                    &request,
                    &Dest::File(PathBuf::from(p)),
                )?;
                return Ok(json!({
                    "state": "saved",
                    "file_name": made.file_name,
                    "size": made.size,
                    "left_out": made.manifest.left_out,
                    "path": made.path.display().to_string(),
                }));
            }
            // As the app: answered as soon as the report is queued; it is
            // sent on its own thread, never while the command waits (ERR-2101).
            let outbox = tectora_core::outbox::Outbox::open_default();
            let relay = report_relay();
            let queued = outbox.enqueue(store, &request, relay.is_none())?;
            let sending = relay.is_some() && queued.state == "waiting";
            if let Some(cfg) = relay.filter(|_| sending) {
                let name = queued.file_name.clone();
                let spawned = std::thread::Builder::new()
                    .name("report-send".into())
                    .spawn(move || {
                        let outbox = tectora_core::outbox::Outbox::open_default();
                        send_reports(&outbox, &cfg, Some(&name), false, false);
                        OUTBOX_PASS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    });
                if spawned.is_err() {
                    eprintln!("ui_bridge: the report send thread did not start");
                }
            }
            Ok(json!({
                "file_name": queued.file_name,
                "size": queued.size,
                "left_out": queued.left_out,
                "state": if sending { "sending" } else { report_state(&queued.state) },
            }))
        }
        // As the app: the queued rows and the names in the sent log (the
        // proof of a send); an unreadable outbox is an error.
        "bug_report_outbox" => to_json(
            tectora_core::outbox::Outbox::open_default().queue_view(report_relay().is_some())?,
        ),
        "send_bug_reports" => {
            let outbox = tectora_core::outbox::Outbox::open_default();
            let name = arg::<Option<String>>(a, "name")?;
            let r = match report_relay() {
                // The colleague's Send: one row's (an AI's held report too),
                // or Send now, which sends only the colleague's own.
                Some(cfg) => {
                    let one = name.is_some();
                    send_reports(&outbox, &cfg, name.as_deref(), true, one).0
                }
                None => outbox.idle_result(),
            };
            // As the app: one answer with `not_started` / `not_tried` (the
            // bridge sets no budget, so they stay 0 here).
            Ok(tectora_core::outbox::send_answer(&r))
        }
        "save_queued_bug_report" => {
            let name = arg::<String>(a, "name")?;
            let path = arg::<String>(a, "path")?;
            let outbox = tectora_core::outbox::Outbox::open_default();
            outbox.export(&name, Path::new(&path))?;
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());
            Ok(json!({
                "state": "saved", "file_name": name, "size": size,
                "left_out": [], "path": path,
            }))
        }
        "discard_bug_report" => {
            let name = arg::<String>(a, "name")?;
            tectora_core::outbox::Outbox::open_default().discard(&name)?;
            Ok(Value::Null)
        }
        "bug_report_name" => Ok(Value::String(tectora_core::bugreport::file_name(
            arg::<Option<String>>(a, "jobName")?.as_deref(),
            &arg::<String>(a, "stamp")?,
        ))),
        "show_bug_report" => Err("show_bug_report is not available in the browser preview".into()),
        _ => Err(format!(
            "ui_bridge: unknown command {cmd} (add it to crates/tectora-core/examples/ui_bridge.rs)"
        )
        .into()),
    }
}

/// Modification times of the library's job files, the live status file and
/// the settings file (the app's watcher covers the settings folder too).
fn scan(dir: &Path) -> BTreeMap<PathBuf, SystemTime> {
    let mut out = BTreeMap::new();
    let settings = tectora_core::settings::settings_path();
    if let Ok(modified) = std::fs::metadata(&settings).and_then(|m| m.modified()) {
        out.insert(settings, modified);
    }
    for folder in [dir.to_path_buf(), dir.join(store::ACTIVITY_DIR)] {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_job = path.extension().and_then(|e| e.to_str()) == Some(store::EXTENSION);
            let is_live = path.file_name().and_then(|n| n.to_str()) == Some(store::LIVE_FILE);
            let is_check = check_job(&path).is_some();
            if (is_job || is_live || is_check)
                && let Ok(modified) = entry.metadata().and_then(|m| m.modified())
            {
                out.insert(path, modified);
            }
        }
    }
    out
}

/// The relay the preview sends reports to: `TECTORA_REPORT_URL` and
/// `TECTORA_REPORT_KEY` read at run time, a loopback address allowed (the E2E
/// tests run a fake relay there). Without them reports stay `local`.
fn report_relay() -> Option<tectora_relay::Config> {
    let url = std::env::var("TECTORA_REPORT_URL").ok()?;
    let key = std::env::var("TECTORA_REPORT_KEY").ok()?;
    tectora_relay::Config::checked(&url, &key, true)
}

/// Sends the reports that wait (one, or all) like the app's drain: a relay
/// failure becomes a retry or a permanent failure of the outbox.
fn send_reports(
    outbox: &tectora_core::outbox::Outbox,
    cfg: &tectora_relay::Config,
    only: Option<&str>,
    force: bool,
    user: bool,
) -> (tectora_core::outbox::DrainResult, Option<String>) {
    use tectora_core::outbox::{Receipt, SendFailure};
    let mut issue = None;
    let result = outbox.drain_as(only, store::now_ms(), force, user, &mut |job, zip| {
        let id = job["id"].as_str().unwrap_or("");
        let name = job["file_name"].as_str().unwrap_or("");
        // As the app's `on_start`: the claim is held now, so the next poll
        // announces `report-outbox` and the list shows the row `sending`.
        OUTBOX_PASS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match tectora_relay::send(cfg, id, name, &job["meta"], zip) {
            Ok(r) => {
                issue = r.issue_url.clone();
                Ok(Receipt {
                    file_id: r.file_id,
                    issue_url: r.issue_url,
                })
            }
            Err(e) => {
                let code = e.code().to_string();
                Err(if e.permanent() {
                    SendFailure::Permanent { code }
                } else {
                    SendFailure::Retry {
                        code,
                        after_s: e.retry_after_s(),
                    }
                })
            }
        }
    });
    (result, issue)
}

/// The state the UI is told: `sent`, `local`, `failed`, else `waiting`.
fn report_state(state: &str) -> &'static str {
    if state == "sent" {
        "sent"
    } else if state == "local" {
        "local"
    } else if state == "failed" {
        "failed"
    } else {
        "waiting"
    }
}

/// The outbox counts the last poll reported (`report-outbox` event).
static LAST_OUTBOX: std::sync::Mutex<Option<tectora_core::outbox::Counts>> =
    std::sync::Mutex::new(None);

/// Background sends started or finished, and the number the last poll saw:
/// each is announced even when the counts stayed (the UI shows a row being
/// sent, and tells the outcome).
static OUTBOX_PASS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static SEEN_PASS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The job whose check file (`<id>.check.json`) or lasting notice
/// (`<id>.check.notice.json`) `path` is, as the app's watcher reads it.
fn check_job(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    name.strip_suffix(".check.json")
        .or_else(|| name.strip_suffix(".check.notice.json"))
}

/// What changed since the last poll, as the Tauri watcher would emit it.
fn events(store: &Store, seen: &mut BTreeMap<PathBuf, SystemTime>) -> Value {
    let now = scan(&store.dir);
    let mut ids = Vec::new();
    let mut checks: Vec<String> = Vec::new();
    let mut live = false;
    let mut settings_changed = false;
    let settings = tectora_core::settings::settings_path();
    let changed = now
        .keys()
        .chain(seen.keys())
        .filter(|p| now.get(*p) != seen.get(*p));
    for path in changed {
        if *path == settings {
            settings_changed = true;
        } else if path.file_name().and_then(|n| n.to_str()) == Some(store::LIVE_FILE) {
            live = true;
        } else if let Some(id) = check_job(path) {
            if !checks.iter().any(|i| i == id) {
                checks.push(id.to_string());
            }
        } else if let Some(id) = path.file_stem().and_then(|s| s.to_str())
            && !ids.iter().any(|i| i == id)
        {
            ids.push(id.to_string());
        }
    }
    *seen = now;
    let mut out = Vec::new();
    if !ids.is_empty() {
        out.push(json!({ "event": "projects-changed", "payload": ids }));
    }
    if !checks.is_empty() {
        out.push(json!({ "event": "check-changed", "payload": checks }));
    }
    if settings_changed {
        // As the app's watcher: a damaged file keeps the library in use and
        // is said (round 4 ERR-401). The preview's library never switches.
        let change = Settings::after_file_change(&store.dir);
        out.push(json!({ "event": "settings-changed", "payload": change.view(&store.dir) }));
        if let Some(d) = &change.error {
            out.push(json!({
                "event": "app-warning",
                "payload": { "code": "settings_unreadable", "detail": d },
            }));
        }
    }
    if live && let Some(status) = store.live() {
        out.push(json!({ "event": "live-status", "payload": status }));
    }
    // As the app's push_outbox: never zero counts from an outbox that
    // cannot be read.
    if let Ok(counts) = tectora_core::outbox::Outbox::open_default().try_counts() {
        let mut last = LAST_OUTBOX.lock().unwrap_or_else(|e| e.into_inner());
        let pass = OUTBOX_PASS.load(std::sync::atomic::Ordering::SeqCst);
        let new_pass = SEEN_PASS.swap(pass, std::sync::atomic::Ordering::SeqCst) != pass;
        if new_pass || *last != Some(counts) {
            *last = Some(counts);
            out.push(json!({ "event": "report-outbox", "payload": counts }));
        }
    }
    Value::Array(out)
}

/// The page origins the bridge answers: the preview's Vite server.
fn allowed_origins() -> Vec<String> {
    let port = std::env::var("TECTORA_PREVIEW_PORT").unwrap_or_else(|_| "1430".into());
    vec![
        format!("http://localhost:{port}"),
        format!("http://127.0.0.1:{port}"),
    ]
}

/// Whether a request may be answered: from the preview page or from a client
/// without a browser (no `Origin`), and addressed to this computer by its
/// loopback name (a `Host` of another name is a DNS rebinding page).
fn allowed(origin: Option<&str>, host: Option<&str>, port: u16) -> bool {
    let host_ok =
        host.is_none_or(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    let origin_ok = origin.is_none_or(|o| allowed_origins().iter().any(|a| a == o));
    host_ok && origin_ok
}

fn respond(mut stream: TcpStream, status: &str, body: &str, origin: Option<&str>) {
    // Only the preview page's own origin, never `*`.
    let cors = origin
        .map(|o| {
            format!(
                "Access-Control-Allow-Origin: {o}\r\nVary: Origin\r\n\
                 Access-Control-Allow-Headers: content-type\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\n"
            )
        })
        .unwrap_or_default();
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{cors}\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn serve(
    home: &std::path::Path,
    port: u16,
    store: &mut Store,
    seen: &mut BTreeMap<PathBuf, SystemTime>,
    stream: TcpStream,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts
        .next()
        .unwrap_or("/")
        .trim_start_matches('/')
        .to_string();
    let mut len = 0usize;
    let mut origin: Option<String> = None;
    let mut host: Option<String> = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim().to_string();
        // Not a `match` on string literals: `tests/app_commands.rs` reads
        // those as command arms.
        let key = name.trim().to_ascii_lowercase();
        if key == "content-length" {
            len = value.parse().unwrap_or(0);
        } else if key == "origin" {
            origin = Some(value);
        } else if key == "host" {
            host = Some(value);
        }
    }
    if !allowed(origin.as_deref(), host.as_deref(), port) {
        respond(stream, "403 Forbidden", "{}", None);
        return Ok(());
    }
    let origin = origin.as_deref();
    if method == "OPTIONS" {
        respond(stream, "204 No Content", "", origin);
        return Ok(());
    }
    if len > MAX_BODY {
        respond(stream, "413 Payload Too Large", "{}", origin);
        return Ok(());
    }
    let mut body = vec![0; len];
    reader.read_exact(&mut body)?;
    let out = if path == "__events" {
        json!({ "ok": events(store, seen) })
    } else if path == "__checker" {
        // Test harness: Claude Desktop's checker scenario (PREVIEW_CHECKER).
        let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let scenario = args["state"].as_str().map(str::to_string);
        match set_checker_scenario(scenario) {
            Ok(()) => json!({ "ok": null }),
            Err(e) => json!({ "err": e }),
        }
    } else if path == "__reset" {
        // Test harness: back to the library the bridge was started with
        // (a test may have switched the jobs folder), and drop pending events.
        // A checker scenario a test set goes back to the variable's.
        if checker_scenario() != env_checker_scenario() {
            let _ = set_checker_scenario(env_checker_scenario());
        }
        if store.dir != home {
            match open_store(home.to_path_buf()) {
                Ok(next) => *store = next,
                Err(e) => {
                    respond(
                        stream,
                        "200 OK",
                        &json!({ "err": e.to_string() }).to_string(),
                        origin,
                    );
                    return Ok(());
                }
            }
        }
        json!({ "ok": events(store, seen) })
    } else {
        let cmd = path.replace("%7C", "|").replace("%3A", ":");
        let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        if cmd == "update_settings" || cmd == "answer_folder_request" {
            let before = effective_projects_dir();
            let out = handle(store, &cmd, &args);
            // A new jobs folder: serve it from now on, as the app's
            // `switch_library` does (only when the setting changed, so the
            // preview's own library stays put otherwise).
            let after = effective_projects_dir();
            // Not the folder already served either: a save over a damaged
            // file names the one in use (review r4 CODE-001).
            if out.is_ok()
                && after != before
                && let Some(dir) = after.filter(|d| !d.is_empty())
                && Path::new(&dir) != store.dir
                && let Ok(next) = open_store(PathBuf::from(dir))
            {
                *store = next;
                // As the app's switch: the jobs of the new folder are not
                // "changed", but the settings change still reaches the UI.
                let settings = tectora_core::settings::settings_path();
                let old = seen.get(&settings).copied();
                *seen = scan(&store.dir);
                match old {
                    Some(t) => seen.insert(settings, t),
                    None => seen.remove(&settings),
                };
            }
            let out = match out {
                Ok(v) => json!({ "ok": v }),
                Err(Fail(e)) => json!({ "err": e }),
            };
            respond(stream, "200 OK", &out.to_string(), origin);
            return Ok(());
        }
        // As the app's async command: a Send runs on its own thread, so the
        // list and its poll are answered while the upload runs and show the
        // row being sent (review 2026-12-12, TEST-003).
        if cmd == "send_bug_reports" {
            let dir = store.dir.clone();
            let origin = origin.map(str::to_string);
            let spawned = std::thread::Builder::new()
                .name("report-send-now".into())
                .spawn(move || {
                    let out = match open_store(dir) {
                        Ok(store) => match handle(&store, "send_bug_reports", &args) {
                            Ok(v) => json!({ "ok": v }),
                            Err(Fail(e)) => json!({ "err": e }),
                        },
                        Err(e) => json!({ "err": e.to_string() }),
                    };
                    respond(stream, "200 OK", &out.to_string(), origin.as_deref());
                });
            if spawned.is_err() {
                eprintln!("ui_bridge: the send thread did not start");
            }
            return Ok(());
        }
        if let Some(out) = calc_command(&cmd, &args) {
            let out = match out {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            respond(stream, "200 OK", &out.to_string(), origin);
            return Ok(());
        }
        match store_command(store, &cmd, &args) {
            Some(Ok(v)) => json!({ "ok": v }),
            // Library errors with their stable code, as the Tauri commands
            // give them, so the UI shows the same translated message.
            Some(Err(Fail(e))) => json!({ "err": e }),
            None => match handle(store, &cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(Fail(e)) => json!({ "err": e }),
            },
        }
    };
    respond(stream, "200 OK", &out.to_string(), origin);
    Ok(())
}

/// Most a short action (Revert, Revert all, the put-back, Accept) may be
/// told to wait for a job's lock through `TECTORA_ACTION_WAIT_MS`: ten
/// minutes.
const MAX_ACTION_WAIT_MS: u64 = 600_000;

/// How long the bridge's short actions wait for a job's lock, from
/// `TECTORA_ACTION_WAIT_MS` (milliseconds): `None` keeps the app's own
/// wait. The E2E harness sets a long one, so a test that holds the lock
/// until its intruder was tried is not cut short by the app's 3 s on a
/// loaded runner (audit 2026-11-23 TEST-1106).
fn action_wait(var: Option<&str>) -> Result<Option<std::time::Duration>, String> {
    let Some(text) = var.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    match text.parse::<u64>() {
        Ok(ms @ 1..=MAX_ACTION_WAIT_MS) => Ok(Some(std::time::Duration::from_millis(ms))),
        _ => Err(format!(
            "TECTORA_ACTION_WAIT_MS must be a whole number of milliseconds from 1 to {MAX_ACTION_WAIT_MS}, not {text:?}"
        )),
    }
}

/// The library in `dir`, its short actions waiting as `TECTORA_ACTION_WAIT_MS`
/// says (checked once in `main`).
fn open_store(dir: PathBuf) -> std::io::Result<Store> {
    let store = Store::new(dir)?;
    let var = std::env::var("TECTORA_ACTION_WAIT_MS").ok();
    Ok(match action_wait(var.as_deref()) {
        Ok(Some(wait)) => store.with_action_wait(wait),
        _ => store,
    })
}

/// The jobs folder the settings name (`effective.projects_dir`).
fn effective_projects_dir() -> Option<String> {
    Settings::load().describe()["effective"]["projects_dir"]
        .as_str()
        .map(str::to_string)
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "target/ui-preview-library".into()),
    );
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(7878);
    if std::env::var_os("TECTORA_CONFIG_DIR").is_none_or(|v| v.is_empty()) {
        // An empty variable counts as unset, as in `settings::config_dir`.
        // Never touch the developer's real app settings from the preview.
        // SAFETY: set before any other thread exists.
        unsafe { std::env::set_var("TECTORA_CONFIG_DIR", "target/ui-preview-config") };
    }
    if let Some(s) = env_checker_scenario() {
        eprintln!("[preview] Claude Desktop's checker agent: {s} (TECTORA_PREVIEW_CHECKER)");
        let _ = set_checker_scenario(Some(s));
    }
    let wait = std::env::var("TECTORA_ACTION_WAIT_MS").ok();
    match action_wait(wait.as_deref()) {
        Ok(Some(w)) => eprintln!(
            "[preview] short actions wait up to {} ms for a job's lock",
            w.as_millis()
        ),
        Ok(None) => {}
        Err(e) => {
            eprintln!("[preview] {e}");
            std::process::exit(2);
        }
    }
    let mut store = open_store(dir.clone())?;
    if store.list().is_empty() {
        // Same first-run seed as the app, plus a few more shapes to look at.
        for id in ["gable", "l-shape", "hip", "t-shape"] {
            if let Some(example) = examples::find(id)
                && let Ok(job) = store.save(None, &example.project())
            {
                SEEDED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((id.to_string(), job));
            }
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    eprintln!(
        "ui_bridge: library {} on http://127.0.0.1:{port}",
        dir.display()
    );
    let mut seen = scan(&dir);
    for stream in listener.incoming().flatten() {
        if let Err(e) = serve(&dir, port, &mut store, &mut seen, stream) {
            eprintln!("ui_bridge: {e}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit 2026-11-23 TEST-1106: the E2E harness's long lock wait is
    /// read in milliseconds; nothing set keeps the app's wait, and a value
    /// that is no wait is refused, never taken as zero or forever.
    #[test]
    fn the_action_wait_comes_from_the_environment() {
        use std::time::Duration;
        assert_eq!(action_wait(None), Ok(None));
        assert_eq!(action_wait(Some(" ")), Ok(None));
        assert_eq!(
            action_wait(Some("30000")),
            Ok(Some(Duration::from_secs(30)))
        );
        assert_eq!(action_wait(Some("3000")), Ok(Some(Duration::from_secs(3))));
        for bad in ["0", "-5", "1.5", "30s", "600001", "99999999999999999999"] {
            assert!(action_wait(Some(bad)).is_err(), "{bad}");
        }
    }

    /// auto-check (plan decision 1, AC 10 and 14): the preview mirrors the
    /// app's `ai_assistants` with the checker agent of each installed app
    /// (`checker: { state, file }`, none for an app not installed), and its
    /// Connect installs the checker: Claude Desktop shows connected with the
    /// checker missing until Connect (Fix), then installed (`current`).
    #[test]
    fn the_preview_lists_the_checker_agent_and_connect_installs_it() {
        let _one = AI_ROWS.lock().unwrap_or_else(|e| e.into_inner());
        let dir =
            std::env::temp_dir().join(format!("tectora-ui-bridge-checker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone()).unwrap();
        let find = |list: &[Value], id: &str| -> Value {
            list.iter()
                .find(|a| a["id"] == id)
                .cloned()
                .unwrap_or_else(|| panic!("no {id} in {list:?}"))
        };
        let list = preview_assistants();
        let claude = find(&list, "claude_desktop");
        assert_eq!(claude["state"], "connected", "{claude:#}");
        assert_eq!(claude["checker"]["state"], "missing", "{claude:#}");
        assert!(
            claude["checker"]["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("tectora-roof-checker.md")),
            "{claude:#}"
        );
        let codex = find(&list, "codex");
        assert_eq!(codex["checker"]["state"], "missing", "{codex:#}");
        assert!(
            codex["checker"]["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("tectora-roof-checker.toml")),
            "{codex:#}"
        );
        let anti = find(&list, "antigravity");
        assert_eq!(anti["state"], "not_installed", "{anti:#}");
        assert!(anti.get("checker").is_none_or(Value::is_null), "{anti:#}");
        let change = handle(
            &store,
            "connect_ai_assistant",
            &json!({ "id": "claude_desktop" }),
        )
        .ok()
        .expect("connect answers");
        // The entry was there; the checker file was written: a change.
        assert_ne!(
            change["change"],
            json!("unchanged"),
            "the checker was installed"
        );
        assert!(
            change.get("checker_problem").is_none_or(Value::is_null),
            "{change:#}"
        );
        let claude = find(&preview_assistants(), "claude_desktop");
        assert_eq!(claude["state"], "connected", "{claude:#}");
        assert_eq!(claude["checker"]["state"], "current", "{claude:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The two tests of the AI rows share the bridge's statics.
    static AI_ROWS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// fix-r1 T3: the checker scenarios reach every state the dialog can
    /// show (one test, as they share the bridge's statics).
    #[test]
    fn the_preview_checker_scenarios_reach_each_state_and_the_agent_failure() {
        let dir =
            std::env::temp_dir().join(format!("tectora-ui-bridge-scenario-{}", std::process::id()));
        let _one = AI_ROWS.lock().unwrap_or_else(|e| e.into_inner());
        let store = Store::new(dir.clone()).unwrap();
        let claude = || {
            preview_assistants()
                .into_iter()
                .find(|a| a["id"] == "claude_desktop")
                .expect("Claude Desktop is listed")
        };
        let connect = || {
            handle(
                &store,
                "connect_ai_assistant",
                &json!({ "id": "claude_desktop" }),
            )
            .ok()
            .expect("connect answers")
        };
        assert!(set_checker_scenario(Some("nonsense".into())).is_err());
        for s in ["foreign", "unreadable"] {
            set_checker_scenario(Some(s.into())).unwrap();
            assert_eq!(claude()["checker"]["state"], s);
            let r = connect();
            assert!(r.get("checker_problem").is_none(), "{r:#}");
            assert_eq!(claude()["checker"]["state"], s, "kept");
        }
        set_checker_scenario(Some("outdated".into())).unwrap();
        assert_eq!(claude()["checker"]["state"], "outdated");
        connect();
        assert_eq!(claude()["checker"]["state"], "current");
        set_checker_scenario(Some("io".into())).unwrap();
        assert_eq!(claude()["checker"]["state"], "missing");
        let r = connect();
        assert_eq!(r["checker_problem"]["code"], "ai_agent_io", "{r:#}");
        assert_eq!(claude()["checker"]["state"], "missing");
        set_checker_scenario(None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
