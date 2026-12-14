//! The server: its state, the writes and loads every tool shares, and the
//! dispatch of a tool call to its handler.

use serde_json::{Value, json};
use tectora_core::Project;
use tectora_core::diff::diff;
use tectora_core::examples::EXAMPLES;
use tectora_core::roof::RoofGeometry;
use tectora_core::settings::Settings;
use tectora_core::store::{CheckedSave, LiveStatus, Store, StoreError, now_ms};

use crate::args::{arg_str, schema_mismatch, unknown_keys};
use crate::present::{describe_part, quantities_of, roof_trouble_of, round};
use crate::tools::tools;
use crate::{warning, worker};

pub struct Server {
    pub(crate) store: Store,
    /// Name of the connected client, used as the actor in the activity log.
    pub(crate) client: String,
    /// This server's (this chat's) session token, kept in the checks it
    /// opens so only this chat cancels them at once, not another chat of
    /// the same client app (fix-m2 NEW-2). Never shown in an answer.
    pub(crate) session: String,
    /// Set while a calculation that overran [`COMMIT_CALC_TIMEOUT`] still
    /// runs in its thread: no second one is started beside it (ERR-011).
    pub(crate) calc_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// How long a write waits for its calculations (tests shorten it).
    pub(crate) commit_timeout: std::time::Duration,
    /// Where bug reports wait until they are sent.
    pub(crate) outbox: tectora_core::outbox::Outbox,
    /// The relay reports are sent to; `None` = this build cannot send.
    pub(crate) relay: Option<tectora_relay::Config>,
    /// What one `send_bug_reports` call may take (tests shorten it).
    pub(crate) send_budget: std::time::Duration,
    /// The server works in the jobs folder of the settings (started without
    /// `--dir`, as Connect AI starts it) and follows a change of it, as the
    /// app does (ARCH-001, 2026-12-13 r1).
    pub(crate) follow_settings: bool,
    /// False while the jobs folder of the settings could not be opened since
    /// the start: the library tools say why (ERR-101).
    pub(crate) store_open: bool,
    /// A change of the jobs folder (from, to) the AI has not been told of
    /// yet: said in the next library call (ARCH-101).
    pub(crate) folder_switch: Option<(std::path::PathBuf, std::path::PathBuf)>,
}

/// Tools that never read or write the job library: they answer while the
/// jobs folder of the settings cannot be opened.
pub(crate) const LIBRARY_FREE_TOOLS: [&str; 9] = [
    "tectora_guide",
    "get_settings",
    "update_settings",
    "get_schema",
    "list_examples",
    "list_bug_reports",
    "read_bug_report",
    "send_bug_reports",
    "discard_bug_report",
];

/// The answer's note of a write the app shows.
pub(crate) const SAVED_VISIBLE: &str =
    "Saved. The change is now visible in the Tectora app for the user to review.";

/// Longest a write waits for the calculations behind its answer (window
/// check, quantities). A job inside every limit can still take over a
/// minute; the write is saved first and the answer says the figures are
/// missing (ERR-011).
pub(crate) const COMMIT_CALC_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

pub(crate) type ToolResult = Result<Value, String>;

/// The answer of a tool that needs the roof of a job too complex to
/// calculate within the bound of a write (HUNT-1802).
pub(crate) const ROOF_TOO_LONG: &str = "the roof of this job takes too long to calculate here, so this tool cannot use it; nothing was saved. Call calc on the job (it has its own limit), tell the user and simplify the job (remove copies of buildings that lie on top of each other)";

/// Refuses an edit that adds an input problem (`Project::validate`) the
/// job did not have before. A problem already there (a zero-length wall
/// from `edit_walls`, which saves, leaving only that building out) does not
/// block edits of other items (HUNTC-005); indices in the messages are from
/// 0, as in every tool argument.
pub(crate) fn refuse_new_problems(before: &Project, after: &Project) -> Result<(), String> {
    let Err(now) = after.validate() else {
        return Ok(());
    };
    let was = before.validate().err().unwrap_or_default();
    let new: Vec<String> = now.into_iter().filter(|m| !was.contains(m)).collect();
    if new.is_empty() {
        Ok(())
    } else {
        Err(new.join("; "))
    }
}

/// One folder, also when spelled differently (a relative path, a link).
fn same_folder(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

impl Server {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            client: "AI".into(),
            session: tectora_core::checksession::new_session_token(),
            calc_busy: Default::default(),
            commit_timeout: COMMIT_CALC_TIMEOUT,
            outbox: tectora_core::outbox::Outbox::open_default(),
            relay: tectora_relay::Config::baked(),
            send_budget: crate::reports::MCP_BUDGET,
            follow_settings: false,
            store_open: true,
            folder_switch: None,
        }
    }

    /// A server in the jobs folder of the settings that follows the folder
    /// when the user changes it (in Settings, or by allowing an AI's
    /// request), so its writes land where the app looks (ARCH-001). It
    /// starts even when that folder cannot be opened (a share not mounted
    /// yet): the library tools then say why, the settings, the guide and
    /// the bug reports answer (ERR-101, 2026-12-13 r2).
    pub fn from_settings() -> Self {
        let (settings, error) = Settings::load_checked();
        let want = settings.projects_dir();
        // A settings file that cannot be read names no folder: none is
        // opened (never the built-in one) until it reads again (ERR-102).
        let opened = if error.is_none() {
            Store::new(want.clone()).ok()
        } else {
            None
        };
        let mut s = match opened {
            Some(store) => Self::new(store),
            None => {
                let mut s = Self::new(Store::at(want));
                s.store_open = false;
                s
            }
        };
        s.follow_settings = true;
        s
    }

    /// The refusal of a call while the settings file cannot be read: the
    /// library tools (ERR-102) and `update_settings` (audit r3 ERR-301) say
    /// the same.
    pub(crate) fn settings_unreadable(&self, e: &str) -> String {
        let stays = if self.store_open {
            format!(
                "this server stays in the jobs folder {}",
                self.store.dir.display()
            )
        } else {
            "this server has no jobs folder open".to_string()
        };
        format!(
            "the Tectora settings file cannot be read ({e}), so the jobs folder the app shows is not known; nothing was done and {stays}. Tell the user to check the settings in the app (get_settings shows the error), then try again"
        )
    }

    /// Opens the jobs folder of the settings when it is no longer the one
    /// this server works in (a server that follows the settings only).
    /// A settings file that cannot be read keeps the folder and refuses the
    /// call, never a move to the built-in folder (ERR-102); a move is kept
    /// in `folder_switch` until the AI has been told (ARCH-101).
    pub(crate) fn follow_jobs_folder(&mut self) -> Result<(), String> {
        if !self.follow_settings {
            return Ok(());
        }
        let (settings, error) = Settings::load_checked();
        if let Some(e) = error {
            return Err(self.settings_unreadable(&e));
        }
        let want = settings.projects_dir();
        if want == self.store.dir && self.store_open {
            return Ok(());
        }
        let store = Store::new(want.clone()).map_err(|e| {
            format!(
                "the jobs folder of the Tectora settings ({}) cannot be opened: {e}; nothing was done. Tell the user to choose a jobs folder that exists and can be written in Settings (get_settings shows it)",
                want.display()
            )
        })?;
        if self.store_open && want != self.store.dir {
            tectora_core::applog::line(
                "info",
                &format!("mcp: jobs folder changed to {}", want.display()),
            );
            let from = match self.folder_switch.take() {
                Some((from, _)) => from,
                None => self.store.dir.clone(),
            };
            if from != want {
                self.folder_switch = Some((from, want.clone()));
            }
        }
        self.store = store;
        self.store_open = true;
        Ok(())
    }

    /// Runs a library tool after a change of the jobs folder the AI has not
    /// been told of yet (ARCH-101): a call by id is refused, since the id
    /// may name another job in the new folder or none; any other call runs
    /// and its answer carries `folder_changed`.
    fn call_after_switch(&mut self, name: &str, args: &Value) -> Option<ToolResult> {
        let (from, to) = self.folder_switch.take()?;
        let said = format!(
            "the jobs folder changed from {} to {} (the user changed it in Settings)",
            from.display(),
            to.display()
        );
        if args.get("id").is_some() {
            return Some(Err(format!(
                "{said}; nothing was done. Ids from before may name another job here or none: call list_projects and get_project again, then repeat the call"
            )));
        }
        Some(match self.call_tool_bounded(name, args) {
            Ok(Value::Object(mut o)) => {
                o.insert(
                    "folder_changed".into(),
                    json!({
                        "from": from.display().to_string(),
                        "to": to.display().to_string(),
                        "note": format!("{said}; ids from before may name another job here or none: call list_projects and get_project again before a call by id"),
                    }),
                );
                Ok(Value::Object(o))
            }
            Ok(v) => {
                // Not said in this answer: said in the next one.
                self.folder_switch = Some((from, to));
                Ok(v)
            }
            Err(e) => Err(format!(
                "{e} (note: {said}; ids from before may name another job here or none)"
            )),
        })
    }

    /// The note of a saved write: visible in the app only when this server
    /// works in the app's jobs folder, read from a settings file that read
    /// cleanly (ARCH-001, ERR-102), or in the browser preview's folder
    /// (ARCH-102).
    pub(crate) fn saved_note(&self) -> String {
        if self.in_preview_folder() {
            return SAVED_VISIBLE.to_string();
        }
        let (settings, error) = Settings::load_checked();
        if let Some(e) = error {
            return format!(
                "Saved in the jobs folder {}. The Tectora settings file cannot be read now ({e}), so it is not known whether the app shows this folder; tell the user where the job is.",
                self.store.dir.display()
            );
        }
        let app = settings.projects_dir();
        if same_folder(&self.store.dir, &app) {
            return SAVED_VISIBLE.to_string();
        }
        format!(
            "Saved in the jobs folder {}. That is not the jobs folder of the Tectora app ({}), so the user does not see this change in the app; tell the user where it is.",
            self.store.dir.display(),
            app.display()
        )
    }

    /// The developer's browser preview watches this folder: the project's
    /// own `.mcp.json` names it in `TECTORA_PREVIEW_LIBRARY` (ARCH-102).
    fn in_preview_folder(&self) -> bool {
        std::env::var_os("TECTORA_PREVIEW_LIBRARY")
            .filter(|v| !v.is_empty())
            .is_some_and(|v| same_folder(&self.store.dir, std::path::Path::new(&v)))
    }

    /// A server with its own report outbox folder and relay (tests, the
    /// preview): nothing is read from the environment.
    pub fn with_relay(
        store: Store,
        outbox_root: &std::path::Path,
        relay: Option<tectora_relay::Config>,
    ) -> Self {
        let mut s = Self::new(store);
        s.outbox = tectora_core::outbox::Outbox::at(outbox_root);
        s.relay = relay;
        s
    }

    pub fn set_relay(&mut self, relay: Option<tectora_relay::Config>) {
        self.relay = relay;
    }

    /// Parts from which a job may take long enough to need the deadline of
    /// [`Server::within`]: the join of the roofs grows with the square of
    /// them. Smaller jobs are calculated on the calling thread.
    pub(crate) const HEAVY_PARTS: usize = 30;

    /// `f` at once for a small job, within the commit timeout for a heavy one.
    pub(crate) fn bounded<T: Send + 'static>(
        &self,
        project: &Project,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        if project.parts.len() < Self::HEAVY_PARTS {
            Some(f())
        } else {
            self.within(f)
        }
    }

    /// [`tectora_core::edit::check_windows`] on `project`: no roof window
    /// larger than what is left of its face. It calculates the roof, so it
    /// runs like [`Server::roof_of`]: inside the work bound, and a job too
    /// complex to calculate here skips the rule (ERR-003).
    pub(crate) fn check_windows_bounded(&self, project: &Project) -> Result<(), String> {
        let p = project.clone();
        let check = move || {
            tectora_core::work::calculate(|| {
                tectora_core::edit::check_windows(&p).map_err(|e| e.to_string())
            })
        };
        match self.bounded(project, check) {
            Some(Ok(r)) => r,
            Some(Err(tectora_core::work::Refusal::Failed(d))) => Err(d),
            Some(Err(tectora_core::work::Refusal::TooComplex)) | None => Ok(()),
        }
    }

    /// The roofs of `project` for a tool that calculates beside its own
    /// work (the commit's figures, a snap to the roof, a dormer's host):
    /// within the work bound of `tectora_core::work`, and for a heavy job
    /// within the commit timeout too. `None` when the job is too complex to
    /// calculate here, so no MCP call waits minutes for a roof (audit
    /// 2026-11-24 HUNT-1802). Every roof calculation of a tool outside a
    /// whole-call bound goes through here or [`Server::host_roof_of`]
    /// (`every_roof_calculation_of_a_tool_is_bounded`).
    pub(crate) fn roof_of(&self, project: &Project) -> Option<Vec<RoofGeometry>> {
        let p = project.clone();
        self.bounded(project, move || {
            tectora_core::work::calculate(|| tectora_core::openings::generate_project(&p)).ok()
        })
        .flatten()
    }

    /// [`Server::roof_of`] without any object (`position::bare_roof`): the
    /// roof the delete cascade and a building's transform read the faces of
    /// the objects from (review ARCH-001). `None` when the job is too
    /// complex to calculate here.
    pub(crate) fn bare_roof_of(&self, project: &Project) -> Option<Vec<RoofGeometry>> {
        let p = project.clone();
        self.bounded(project, move || {
            tectora_core::work::calculate(|| tectora_core::edit::position::bare_roof(&p)).ok()
        })
        .flatten()
    }

    /// [`Server::roof_of`] without the dormers (`dormers::host_roof`): the
    /// roof a dormer sits on.
    pub(crate) fn host_roof_of(&self, project: &Project) -> Option<Vec<RoofGeometry>> {
        let p = project.clone();
        self.bounded(project, move || {
            tectora_core::work::calculate(|| tectora_core::edit::dormers::host_roof(&p)).ok()
        })
        .flatten()
    }

    /// Runs `f` on its own thread and waits for it at most the commit
    /// timeout; `None` when it took longer (it then finishes unobserved and
    /// no other one starts until it has) or panicked.
    pub(crate) fn within<T: Send + 'static>(
        &self,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        use std::sync::atomic::Ordering::SeqCst;
        if self.calc_busy.swap(true, SeqCst) {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let busy = std::sync::Arc::clone(&self.calc_busy);
        let started = std::thread::Builder::new()
            .name("commit calculation".into())
            .spawn(move || {
                // Cleared also when `f` panics.
                struct Clear(std::sync::Arc<std::sync::atomic::AtomicBool>);
                impl Drop for Clear {
                    fn drop(&mut self) {
                        self.0.store(false, SeqCst);
                    }
                }
                let _clear = Clear(busy);
                let _ = tx.send(f());
            });
        if started.is_err() {
            self.calc_busy.store(false, SeqCst);
            return None;
        }
        rx.recv_timeout(self.commit_timeout).ok()
    }

    /// Tells the app what the agent does now: `kind` (one of
    /// `store::LIVE_KINDS`, translated in the app) about `name` (the job or
    /// file), with `message` in English for logs and older apps. The app
    /// shows it and never opens the job for it (reading, calculating, exporting).
    /// Checks a `path` argument of an AI client: a file in the jobs folder
    /// or the drawings inbox, or one the user allowed, passes. Any other
    /// path becomes a request the user answers in the app
    /// (`Settings::file_request`, ARCH-002) and the call is refused until
    /// then, with the same words whether the file exists or not.
    pub(crate) fn readable_path(
        &self,
        path: &std::path::Path,
        purpose: &str,
    ) -> Result<(), String> {
        if !path.is_absolute() {
            return Err("`path` must be an absolute path".into());
        }
        let settings = Settings::load();
        if settings.ai_may_read(path, &self.store.dir) {
            return Ok(());
        }
        let asked = match Settings::update(|s| Ok(s.asking_for_file(path, &self.client, purpose))) {
            Ok(_) => true,
            // Nothing was asked, and the inbox get_settings shows is the
            // default, not the user's: the settings must be repaired in
            // the app first (review r3).
            Err(tectora_core::settings::SettingsError::Unreadable(e)) => {
                return Err(format!(
                    "{} is outside the jobs folder and the drawings inbox, and the Tectora settings file cannot be read ({e}), so the user cannot be asked to allow it; nothing was done. Tell the user to check the settings in the app and save them there once to repair the file, then try again",
                    path.display()
                ));
            }
            Err(_) => false,
        };
        // A settings change: the app reads the settings again and asks.
        if asked {
            self.live(
                "settings",
                None,
                format!("Asked to read {}", path.display()),
                None,
            );
        }
        Err(if asked {
            format!(
                "{} is outside the jobs folder and the drawings inbox, so Tectora now asks the user to allow it. Tell the user to answer the question in the Tectora window, then call this tool again with the same path. Do not try other paths or tools to reach the file.",
                path.display()
            )
        } else {
            format!(
                "{} is outside the jobs folder and the drawings inbox and the request to the user could not be stored; ask the user to move the file into the drawings inbox (see get_settings).",
                path.display()
            )
        })
    }

    pub(crate) fn live(
        &self,
        kind: &str,
        name: Option<&str>,
        message: String,
        project_id: Option<&str>,
    ) {
        self.publish(kind, name, message, project_id, false);
    }

    /// Publishes a write to (or `show_project` of) a job: the app opens it
    /// in follow mode when the user is not in the middle of something.
    pub(crate) fn live_follow(
        &self,
        kind: &str,
        name: Option<&str>,
        message: String,
        project_id: &str,
    ) {
        self.publish(kind, name, message, Some(project_id), true);
    }

    pub(crate) fn publish(
        &self,
        kind: &str,
        name: Option<&str>,
        message: String,
        project_id: Option<&str>,
        follow: bool,
    ) {
        self.publish_status(&self.client, kind, name, message, project_id, follow);
    }

    /// [`Server::live`] as `actor`: the client in its checker role
    /// (`<client> (check)`) for a check tool call.
    pub(crate) fn publish_as(
        &self,
        actor: &str,
        kind: &str,
        name: Option<&str>,
        message: String,
        project_id: Option<&str>,
    ) {
        self.publish_status(actor, kind, name, message, project_id, false);
    }

    fn publish_status(
        &self,
        actor: &str,
        kind: &str,
        name: Option<&str>,
        message: String,
        project_id: Option<&str>,
        follow: bool,
    ) {
        debug_assert!(tectora_core::store::LIVE_KINDS.contains(&kind), "{kind}");
        self.store.set_live(&LiveStatus {
            ts_ms: now_ms(),
            actor: actor.to_string(),
            message,
            project_id: project_id.map(str::to_string),
            follow,
            kind: Some(kind.to_string()),
            name: name.map(str::to_string),
        });
    }

    /// [`Store::load_warnings`] of `id` as the tools give them: what
    /// reading the job left out or cut (`result_dropped`: a stored result
    /// with an impossible date; `labels_cut`: names over 200 characters).
    pub(crate) fn load_warnings(&self, id: &str) -> Vec<Value> {
        self.store
            .load_warnings(id)
            .unwrap_or_default()
            .into_iter()
            .map(|w| json!({ "code": w.code, "detail": w.detail }))
            .collect()
    }

    /// Saves `project` as a change by the connected client and reports it.
    pub(crate) fn commit(
        &self,
        id: Option<&str>,
        before: Option<&Project>,
        project: &Project,
        summary: &str,
    ) -> ToolResult {
        project.check_limits()?;
        // A job text or name this write sets is one line of plain text
        // (ARCH-104, ARCH-202); one the job already had stays editable
        // around it (TEST-206).
        tectora_core::edit::check_texts_change(before, project)?;
        // The wall rules (audit r25 design a): no pitch break on a plain
        // gable, below the eave or the half-hip, none twice at one height,
        // no half-hip below the eave, unless the wall had it already.
        tectora_core::edit::wallrules::check_walls_write(before, project)?;
        // Every write: no window of no size or larger than its face
        // (HUNTC-003), not only `set_openings`, and no window, chimney or
        // roof opening put off the roof, no dormer into a tower's shaft
        // (edit::onroof).
        let skipped_check = self.check_objects(before, project)?;
        if let (Some(id), Some(b)) = (id, before)
            && b == project
        {
            return Ok(json!({
                "id": id,
                "saved": false,
                "note": "Nothing changed: the job already has these values, so nothing was saved.",
                "changes": [],
            }));
        }
        // Read before the save, which writes the job without what reading
        // it left out (audit 2026-11-23 ARCH-902).
        let dropped = id.map(|id| self.load_warnings(id)).unwrap_or_default();
        let (id, before, project) = match (id, before) {
            (Some(id), Some(before)) => self.save_onto_current(id, before, project, summary)?,
            _ => {
                let id =
                    self.store
                        .save_as(id.map(str::to_string), project, &self.client, summary)?;
                (id, before.cloned(), project.clone())
            }
        };
        let project = &project;
        let geos = self.roof_of(project);
        self.live_follow("changed", None, summary.to_string(), &id);
        let changes = before
            .as_ref()
            .map(|b| diff(b, project))
            .unwrap_or_default();
        let mut out = json!({
            "id": id,
            "saved": true,
            "note": self.saved_note(),
            "changes": changes,
            "parts": project.parts.iter().map(describe_part).collect::<Vec<_>>(),
        });
        match geos {
            Some(geos) => {
                out["quantities"] = quantities_of(&geos, project);
                if let Some(t) = roof_trouble_of(&geos, project) {
                    out["roof_trouble"] = t;
                }
                // The roof's warnings, as calc gives them, so an AI hears
                // about a roof that looks wrong at the write that made it
                // (HUNT-106).
                let warnings: Vec<Value> = geos
                    .iter()
                    .enumerate()
                    .flat_map(|(i, g)| {
                        g.warnings.iter().map(move |w| {
                            let mut v = warning(w);
                            v["part"] = json!(i);
                            v
                        })
                    })
                    .collect();
                if !warnings.is_empty() {
                    out["warnings"] = Value::Array(warnings);
                }
                // A job past the draft keeps the figures its offer was made
                // with: say at once when this write makes them differ
                // (ERR-006), not only in a later calc.
                if let Some(st) = tectora_core::snapshot::status_of(&geos, project)
                    && !st.differences.is_empty()
                {
                    let status = serde_json::to_value(project.job.status)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default();
                    let area = st.differences.iter().find(|d| d.key == "roof_area");
                    let figures = match area {
                        Some(d) => format!(
                            " (roof area stored {} m², now {} m²)",
                            round(d.stored, 2),
                            round(d.current, 2)
                        ),
                        None => String::new(),
                    };
                    out["note"] = json!(format!(
                        "{} The job is `{status}` and its stored offer figures differ from the roof now{figures}: tell the user, and call store_result only if they want the offer figures replaced.",
                        self.saved_note()
                    ));
                    out["stored_result"] = json!({
                        "status": status,
                        "differences": st.differences,
                    });
                }
            }
            None => {
                out["quantities"] = Value::Null;
                out["calculation_note"] = json!(
                    "Saved, but the roof of this job takes too long to calculate here, so no figures are given. Call calc on it (it has its own limit) and tell the user."
                );
            }
        }
        if !dropped.is_empty() {
            let mut note = out["note"].as_str().unwrap_or("Saved.").to_string();
            let has = |code: &str| dropped.iter().any(|w| w["code"] == code);
            // Each code its own sentence (audit r24 ARCH-2301: a cut label
            // was told as lost offer figures).
            if has("result_dropped") {
                // What the saved job holds, not what was read (audit
                // 2026-11-23 ERR-1001: store_result and a status change
                // store the current figures in its place).
                let what = if project.result_snapshot.is_some() {
                    "this save stored the current figures in its place: tell the user that the offer's own figures are lost and the stored result is now the current one."
                } else {
                    "this save wrote the job without it: tell the user, and call store_result if they want the current figures stored as the offer's."
                };
                note.push_str(&format!(
                    " The job's stored offer result had an impossible date, so it was left out when the job was read, and {what}"
                ));
            }
            if has("labels_cut") {
                note.push_str(&format!(
                    " Names over {} characters (of buildings, towers, lines, faces or materials) were cut when the job was read; this save stored the cut names. Tell the user.",
                    tectora_core::edit::MAX_LABEL_CHARS
                ));
            }
            out["note"] = json!(note);
            out["load_warnings"] = Value::Array(dropped);
        }
        // Findings of the independent check wait on this job (ADR 0011).
        if let Some(c) = self.check_note(&id) {
            out["check"] = c;
        }
        if skipped_check {
            out["window_check_skipped"] = json!(
                "The roof is too slow to check that the roof windows fit their faces; check them with calc."
            );
        }
        Ok(out)
    }

    /// The object rules of a write from `before` to `project`
    /// (`edit::check_object_write`): no window of no size or larger than
    /// its face (HUNTC-003), no window, chimney or roof opening put off the
    /// roof, no dormer into a tower's shaft and no tower over an object
    /// (edit::onroof). `Ok(true)` when the roof is too complex to calculate
    /// here and the rules were skipped.
    pub(crate) fn check_objects(
        &self,
        before: Option<&Project>,
        project: &Project,
    ) -> Result<bool, String> {
        if project.windows.is_empty()
            && project.chimneys.is_empty()
            && project.roof_openings.is_empty()
            && (project.dormers.is_empty() || project.towers.is_empty())
        {
            return Ok(false);
        }
        let (before, after) = (before.cloned(), project.clone());
        // Inside the work bound for every job, not only by time for a
        // heavy one (ERR-003); too complex to calculate skips the rule.
        let check = move || {
            tectora_core::work::calculate(|| {
                tectora_core::edit::check_object_write(before.as_ref(), &after)
            })
        };
        match self.bounded(project, check) {
            Some(Ok(r)) => r.map(|()| false),
            Some(Err(tectora_core::work::Refusal::Failed(d))) => Err(d),
            Some(Err(tectora_core::work::Refusal::TooComplex)) | None => Ok(true),
        }
    }

    /// Saves a change made on `before` (the job as the tool loaded it). When
    /// the app saved the user's edit to the job meanwhile, the change is
    /// merged onto that version instead of writing over it; where both
    /// changed the same value nothing is saved and the AI is told to load
    /// the job again. Returns the id, the version the change was saved onto
    /// and the saved job.
    pub(crate) fn save_onto_current(
        &self,
        id: &str,
        before: &Project,
        project: &Project,
        summary: &str,
    ) -> Result<(String, Option<Project>, Project), String> {
        let mut base = before.clone();
        let mut next = project.clone();
        for _ in 0..5 {
            let saved = self
                .store
                .save_as_checked(id, &next, &self.client, summary, Some(&base))
                .map_err(|e| match e {
                    // The user deleted the job while this change was made:
                    // nothing is written, the job stays in the trash (audit
                    // 2026-11-24 ARCH-1702).
                    StoreError::NotFound(_) => format!(
                        "no design with id `{id}`: it was deleted in the app while this \
                         change was made, and nothing was saved. Do not create it again \
                         unless the user asks; call list_projects to see the ids"
                    ),
                    // A check began while this change was made (ADR 0011).
                    e @ (StoreError::CheckOpen { .. } | StoreError::FixRoundsUsed(_)) => {
                        crate::present::coded(e)
                    }
                    e => e.to_string(),
                })?;
            match saved {
                CheckedSave::Saved { id, .. } => return Ok((id, Some(base), next)),
                CheckedSave::Conflict { current } => {
                    let value = |p: &Project| serde_json::to_value(p).map_err(|e| e.to_string());
                    let merged = tectora_core::merge::merge3(
                        &value(&base)?,
                        &value(&next)?,
                        &value(&current)?,
                    )
                    .map_err(|paths| {
                        format!(
                            "design `{id}` was changed in the app while this change was made, \
                             at the same values ({}); nothing was saved. Load it again \
                             (get_project) and repeat the change.",
                            paths.join(", ")
                        )
                    })?;
                    next = serde_json::from_value(merged).map_err(|e| e.to_string())?;
                    next.check_limits()?;
                    // The merged job meets the wall rules (audit r25
                    // HUNT-2401: breaks set here and `gable: true` set by
                    // the other writer on the same wall), judged against
                    // that writer's version.
                    tectora_core::edit::wallrules::check_walls_write(Some(&*current), &next)
                        .map_err(|refusal| {
                            format!(
                                "design `{id}` was changed in the app while this change was made, \
                             and with that change: {refusal}; nothing was saved. Load it again \
                             (get_project) and repeat the change."
                            )
                        })?;
                    // The merged job meets the object rules too (audit r24
                    // HUNT-2308): a tower set here over a chimney the other
                    // writer placed meanwhile is refused, judged against
                    // that writer's version.
                    self.check_objects(Some(&*current), &next)
                        .map_err(|refusal| {
                            format!(
                                "design `{id}` was changed in the app while this change was made, \
                             and with that change: {refusal}; nothing was saved. Load it again \
                             (get_project) and repeat the change."
                            )
                        })?;
                    base = *current;
                }
            }
        }
        Err(format!(
            "design `{id}` keeps changing in the app; nothing was saved. Try again in a moment."
        ))
    }

    pub(crate) fn load(&self, args: &Value) -> Result<(String, Project), String> {
        let id = arg_str(args, "id")?.to_string();
        // The library's own reason (damaged, newer, locked) with its code,
        // so the AI can tell the user why instead of calling it missing.
        let project = self.store.load(&id).map_err(|e| match e {
            StoreError::NotFound(_) | StoreError::InvalidId(_) => {
                format!("no design with id `{id}`; call list_projects to see the ids")
            }
            e => format!(
                "design `{id}` cannot be opened ({}): {e}; ask the user to check it in the app",
                e.code()
            ),
        })?;
        project.check_limits().map_err(|e| {
            format!("design `{id}` cannot be calculated: {e}; ask the user to fix it in the app")
        })?;
        Ok((id, project))
    }

    /// Runs a tool; a panic in the geometry kernel becomes a tool error
    /// instead of ending the server for the rest of the session.
    pub fn call_tool(&mut self, name: &str, args: &Value) -> ToolResult {
        // The jobs folder the app shows, before the call reads or writes.
        // One that cannot be opened stops only the tools that use the job
        // library (review r1): the settings, the guide and the bug reports
        // still answer, so the AI can see and say what is wrong.
        if let Err(e) = self.follow_jobs_folder()
            && !LIBRARY_FREE_TOOLS.contains(&name)
        {
            return Err(e);
        }
        if !LIBRARY_FREE_TOOLS.contains(&name)
            && let Some(r) = self.call_after_switch(name, args)
        {
            return r;
        }
        self.call_tool_bounded(name, args)
    }

    /// [`Server::call_tool`] after the jobs folder is settled.
    fn call_tool_bounded(&mut self, name: &str, args: &Value) -> ToolResult {
        // A tool that calculates the whole job stops at the work bound
        // with "too complex" rather than keeping the server busy (HUNTIO-004).
        if worker::bounds_whole_call(name) {
            return tectora_core::work::calculate(|| self.call_tool_unguarded(name, args))?;
        }
        tectora_core::model::guarded(|| self.call_tool_unguarded(name, args))?
    }

    pub(crate) fn call_tool_unguarded(&mut self, name: &str, args: &Value) -> ToolResult {
        // A check call refused for its arguments keeps the open check of
        // its handle from idling, as one the check refuses does, and says
        // so with a code (fix-r2 G9, ARCH-004).
        if let Err(e) = self.check_arguments(name, args) {
            return Err(self.check_call_refused(name, args, e));
        }
        self.call_tool_checked(name, args)
    }

    /// The checks of every call before its tool runs: the summary, unknown
    /// keys and the input schema.
    fn check_arguments(&self, name: &str, args: &Value) -> Result<(), String> {
        // Every write is shown to the user with its summary (AGENTS.md):
        // a blank one is refused before anything is done.
        // Only invisible characters count as blank too, and a summary is
        // one short line (ARCH-104, ARCH-105).
        if let Some(summary) = args.get("summary").and_then(Value::as_str) {
            tectora_core::edit::check_summary(summary)?;
        }
        // A misspelled key used to be ignored and the tool still answered
        // "Saved" with nothing changed (ERR-008): refuse keys the tool's
        // schema does not name.
        if let Some(schema) = tools()
            .as_array()
            .and_then(|a| a.iter().find(|t| t["name"] == name))
            .map(|t| t["inputSchema"].clone())
        {
            let mut unknown = Vec::new();
            unknown_keys(&schema, args, "", &mut unknown);
            if !unknown.is_empty() {
                return Err(format!(
                    "unknown argument {} for `{name}`: check the spelling against the tool's input schema",
                    unknown.join(", ")
                ));
            }
            if let Some(m) = schema_mismatch(&schema, args, "") {
                // Only a write has changed or not changed anything.
                let writes = schema["properties"].get("summary").is_some();
                return Err(format!(
                    "{m} (`{name}`'s input schema){}",
                    if writes { "; nothing was changed" } else { "" }
                ));
            }
        }
        Ok(())
    }

    fn call_tool_checked(&mut self, name: &str, args: &Value) -> ToolResult {
        // A job under check, or whose fix rounds are used, takes no AI
        // write (ADR 0011): refused before the tool parses its arguments.
        self.check_gate(name, args)?;
        if let Some(r) = self.call_calc_isolated(name, args) {
            return r;
        }
        match name {
            "tectora_guide" => self.tectora_guide(args),
            "get_settings" => Ok(Settings::load().describe()),
            "update_settings" => self.update_settings(args),
            "list_projects" => self.list_projects(args),
            "get_project" => self.get_project(args),
            "calc" => self.calc(args),
            "calc_breakdown" => self.calc_breakdown(args),
            "roof_at" => self.roof_at(args),
            "line_details" => self.line_details(args),
            "create_standard_roof" => self.create_standard_roof(args),
            "create_project" => self.create_project(args),
            "update_edges" => self.update_edges(args),
            "set_outline" => self.set_outline(args),
            "add_part" => self.add_part(args),
            "update_job" => self.update_job(args),
            "set_openings" => self.set_openings(args),
            "add_object" => self.add_object(args),
            "show_project" => self.show_project(args),
            "revert_last_change" => self.revert_last_change(args),
            "create_bug_report" => self.create_bug_report(args),
            "list_bug_reports" => self.list_bug_reports(args),
            "read_bug_report" => self.read_bug_report(args),
            "send_bug_reports" => self.send_bug_reports(args),
            "discard_bug_report" => self.discard_bug_report(args),
            "edit_walls" => self.edit_walls(args),
            "transform_part" => self.transform(args),
            "transform_items" => self.transform_items(args),
            "update_opening" => self.update_opening(args),
            "place_item" => self.place_item(args),
            "add_shape_part" => self.add_shape_part(args),
            "delete_items" => self.delete_items(args),
            "set_tower" => self.set_tower(args),
            "face_to_part" => self.face_to_part(args),
            "set_part_height" => self.set_part_height(args),
            "clear_roof" => self.clear_roof(args),
            "add_dormer" | "update_dormer" => self.dormer(args, name == "add_dormer"),
            "set_manual" => self.set_manual(args),
            "set_roof_options" => self.set_roof_options(args),
            "roof_helper" => self.roof_helper(args),
            "get_history" => self.get_history(args),
            "get_review" => self.get_review(args),
            "revert_to" => self.revert_to(args),
            "list_examples" => Ok(json!(
                EXAMPLES
                    .iter()
                    .map(|e| json!({ "id": e.id, "name": e.name, "description": e.description }))
                    .collect::<Vec<_>>()
            )),
            "create_from_example" => self.create_from_example(args),
            "duplicate_project" => self.duplicate_project(args),
            "delete_project" => self.delete_project(args),
            "list_deleted" => Ok(json!(self.store.trash())),
            "restore_project" => self.restore_project(args),
            "list_files" => self.list_files(args),
            "attach_file" => self.attach_file(args),
            "remove_file" => self.remove_file(args),
            "export_job" => self.export_job(args),
            "export_list" => self.export_list(args),
            "export_plan" => self.export_plan(args),
            "import_job" => self.import_job(args),
            "store_result" => self.store_result(args),
            "set_evidence" => self.set_evidence(args),
            "check_roof" => self.check_roof(args),
            "start_check" => self.start_check(args),
            "report_finding" => self.report_finding(args),
            "finish_check" => self.finish_check(args),
            "cancel_check" => self.cancel_check(args),
            "get_check" => self.get_check(args),
            "restore_offer_result" => self.restore_offer_result(args),
            "get_schema" => Ok(tectora_core::model::json_schema()),
            _ => self
                .call_drawing_isolated(name, args)
                .unwrap_or_else(|| Err(format!("unknown tool `{name}`"))),
        }
    }
}
