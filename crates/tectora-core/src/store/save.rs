//! Loading and saving jobs: plain, checked and logged saves.

use super::*;

/// Whether `a` and `b` are the same job for a JavaScript client: equal as
/// JSON, where two numbers are equal when their f64 values are (`1.0` and
/// `1`, `-0.0` and `0`, `1e3` and `1000`, 2^53 + 1 and 2^53). Only for
/// [`Store::save_checked`], whose base came through the app (HUNT-804);
/// MCP's checked save compares exactly.
fn same_for_js(a: &Project, b: &Project) -> bool {
    fn same(a: &serde_json::Value, b: &serde_json::Value) -> bool {
        use serde_json::Value as V;
        match (a, b) {
            (V::Number(x), V::Number(y)) => x == y || x.as_f64() == y.as_f64(),
            (V::Array(x), V::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
            }
            (V::Object(x), V::Object(y)) => {
                x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
            }
            _ => a == b,
        }
    }
    if a == b {
        return true;
    }
    match (serde_json::to_value(a), serde_json::to_value(b)) {
        (Ok(x), Ok(y)) => same(&x, &y),
        _ => false,
    }
}

/// What [`Store::save_checked`] and [`Store::save_as_checked`] did: saved,
/// or found the file changed since the caller's base and left it alone.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CheckedSave {
    Saved {
        id: String,
        /// The file could not be read (damaged, or nested too deep to
        /// open, by another program) and was written over with the
        /// caller's copy, as decided (ARCH-1302): the app says so (audit
        /// 2026-11-23 ERR-1502). False for a missing file.
        repaired: bool,
    },
    /// Someone else saved the job after the base was read: `current` is the
    /// file now, to merge with and save again.
    Conflict { current: Box<Project> },
}

impl Store {
    pub fn load(&self, id: &str) -> Result<Project, StoreError> {
        self.load_noted(id).map(|(p, _)| p)
    }

    /// What reading job `id` left out of it, for the app to say when it
    /// opens the job: a stored result with an impossible time
    /// (`result_dropped`, HUNT-802). Empty when nothing was left out; an
    /// error when the job cannot be read at all, as [`Store::load`].
    pub fn load_warnings(&self, id: &str) -> Result<Vec<LoadWarning>, StoreError> {
        let (_, warnings) = self.load_noted(id)?;
        Ok(warnings)
    }

    /// [`Store::load`] that also says what reading left out or cut.
    fn load_noted(&self, id: &str) -> Result<(Project, Vec<LoadWarning>), StoreError> {
        self.load_read(id).map(|(p, warnings, _)| (p, warnings))
    }

    /// [`Store::load`] with the digest of the bytes it parsed
    /// ([`baseline::job_digest`]): one read gives the job and what the
    /// review compares with the file (R10, ADR 0007).
    pub(crate) fn load_with_digest(&self, id: &str) -> Result<(Project, String), StoreError> {
        self.load_read(id).map(|(p, _, d)| (p, d))
    }

    fn load_read(&self, id: &str) -> Result<(Project, Vec<LoadWarning>, String), StoreError> {
        let path = self.path(id)?;
        // Bounded, and never blocked by a pipe or a device named like a
        // job (ARCH-204).
        let text = match read_job_text(&path) {
            Ok(t) => t,
            Err(e) if matches!(e.code, "not_a_file" | "too_large" | "unreadable") => {
                // Too large or not text: a newer Tectora's file is still
                // refused as newer, never repaired (ERR-1402).
                if e.code != "not_a_file"
                    && let Some(version) = newer_format_head(&path)
                {
                    return Err(StoreError::NewerFormat {
                        id: id.to_string(),
                        version,
                        max: crate::model::SCHEMA_VERSION,
                    });
                }
                return Err(StoreError::Unreadable {
                    id: id.to_string(),
                    detail: e.detail,
                });
            }
            Err(e) if e.code == "file_not_found" => {
                return Err(StoreError::NotFound(id.to_string()));
            }
            Err(e) => {
                return Err(StoreError::Io {
                    id: Some(id.to_string()),
                    kind: match e.code {
                        "permission_denied" => IoKind::PermissionDenied,
                        "disk_full" => IoKind::DiskFull,
                        _ => IoKind::Other,
                    },
                    detail: e.detail,
                });
            }
        };
        if let Some(version) = newer_format(&text) {
            return Err(StoreError::NewerFormat {
                id: id.to_string(),
                version,
                max: crate::model::SCHEMA_VERSION,
            });
        }
        let digest = baseline::job_digest(text.as_bytes());
        let mut project = Project::from_json(&text).map_err(|e| StoreError::Unreadable {
            id: id.to_string(),
            detail: e.to_string(),
        })?;
        // Unknown keys nested near the parser's limit: the change log and
        // the app's commands wrap the job deeper and could not read it
        // back (audit 2026-11-23 ERR-1202, ARCH-1201).
        project
            .check_extra_depth()
            .map_err(|detail| StoreError::TooMany {
                id: id.to_string(),
                detail,
            })?;
        // A stored result with an impossible time is left out, the job
        // opens (HUNT-802); the file keeps it until the next save.
        let dropped = crate::snapshot::drop_impossible(&mut project);
        // A stored result over its bound is not handed on: 200 000 line
        // codes froze the editor and made every MCP read 23 MB (ARCH-303).
        if let Some(why) = project
            .result_snapshot
            .as_ref()
            .and_then(crate::snapshot::ResultSnapshot::problem)
        {
            return Err(StoreError::Unreadable {
                id: id.to_string(),
                detail: why,
            });
        }
        let mut warnings: Vec<LoadWarning> = dropped
            .map(|detail| LoadWarning {
                code: "result_dropped",
                detail,
            })
            .into_iter()
            .collect();
        // Labels and names longer than a write takes are cut as an
        // imported bundle's are (owner decision 7 of audit r23, HUNT-2203:
        // a 30 000-character tower label froze the editor); the file keeps
        // them until the next save.
        let cut = crate::edit::cut_long_labels(&mut project);
        if cut > 0 {
            warnings.push(LoadWarning {
                code: "labels_cut",
                detail: format!(
                    "{cut} label(s) or name(s) longer than {} characters were cut",
                    crate::edit::MAX_LABEL_CHARS
                ),
            });
        }
        Ok((project, warnings, digest))
    }

    /// Saves without recording activity (app autosave of its own edits).
    ///
    /// Refuses to replace a file saved by a newer Tectora: on a shared
    /// library folder an older app would otherwise write its stale copy over
    /// a colleague's newer one.
    pub fn save(&self, id: Option<String>, project: &Project) -> Result<String, StoreError> {
        let _creating = match id {
            None => self.creation_lock()?,
            Some(_) => None,
        };
        let id = match id {
            Some(id) => id,
            None => self.free_id(&project.name)?,
        };
        self.save_locked(id, project)
    }

    /// Saves `project` as a new job like [`Store::save`] after `pick` has
    /// seen the id, name and number of every job of the library
    /// ([`Store::names_and_numbers`]) and changed the project (an imported
    /// copy's name); returns the new id and what `pick` returned. Reading
    /// the names, picking, choosing the id and writing the file are one
    /// step under the lock that picks new ids, so two imports at once never
    /// take the same name (audit r25 HUNT-2403, lessons-learned
    /// 2026-11-14).
    pub fn save_new_with<T>(
        &self,
        project: &mut Project,
        pick: impl FnOnce(&[JobName], &mut Project) -> T,
    ) -> Result<(String, T), StoreError> {
        let _creating = self.creation_lock()?;
        let picked = pick(&self.names_and_numbers(), project);
        let id = self.free_id(&project.name)?;
        Ok((self.save_locked(id, project)?, picked))
    }

    /// [`Store::save`] of `id` once it is chosen: takes the job's lock and
    /// writes.
    fn save_locked(&self, id: String, project: &Project) -> Result<String, StoreError> {
        let _lock = self.lock(&id)?;
        // R3: the user's edit goes into an open review's baseline too
        // (after R10 for the file as it is).
        let undo = self.baseline_on_unlogged(&id, None, project);
        self.write(&id, project, false).inspect_err(|_| {
            if let Some(raw) = undo {
                self.restore_baseline_file(&id, raw);
            }
        })?;
        // The user's own edit takes a handed-over job over (ADR 0011):
        // after the job is written (a save refused `newer_format` changes
        // nothing), best effort (ARCH-001).
        self.check_reset_or_notice(&id, "saved", self.check_on_user_edit(&id));
        Ok(id)
    }

    /// Saves the app's own edits (like [`Store::save`]) only if the file
    /// still holds `base`, the version the editor last read or wrote.
    /// Otherwise the file is left alone and its current content comes back
    /// as [`CheckedSave::Conflict`], for the editor to merge its edits onto
    /// and save again: an AI (MCP) save that landed in between is never
    /// overwritten. The check and the write happen under the job's lock
    /// file, which every save of every process (app, MCP server, CLI) takes.
    /// A missing or damaged file is written (repaired with the editor's
    /// copy, ERR-018), so is one that holds too much to open (`TooMany`,
    /// ARCH-1302); one saved by a newer Tectora is refused.
    ///
    /// The base went through the app's `JSON.parse` / `JSON.stringify`,
    /// which keeps every number as an f64: numbers are compared that way
    /// ([`same_for_js`]), or a file with `"x": 1.0` in an unknown key could
    /// never be saved from the app (HUNT-804).
    pub fn save_checked(
        &self,
        id: &str,
        project: &Project,
        base: &Project,
    ) -> Result<CheckedSave, StoreError> {
        self.path(id)?;
        let _lock = self.lock(id)?;
        let mut file = None;
        let repaired = match self.load_with_digest(id) {
            Ok((current, _)) if !same_for_js(&current, base) => {
                return Ok(CheckedSave::Conflict {
                    current: Box::new(current),
                });
            }
            Ok(current) => {
                file = Some(current);
                false
            }
            Err(StoreError::NotFound(_)) => false,
            // A file another program made too deep to open is repaired
            // like a damaged one: the editor's copy passed the limits when
            // it was opened and the app's command checks it before this
            // (Jakub's decision 2026-11-23, audit ARCH-1302). The answer
            // says so (ERR-1502).
            Err(StoreError::Unreadable { .. } | StoreError::TooMany { .. }) => true,
            Err(e) => return Err(e),
        };
        // R3, with the file read above (one read per save, ARCH-504). A
        // file that could not be read gives the baseline nothing to merge.
        let undo = match &file {
            Some((old, digest)) => {
                self.baseline_on_unlogged(id, Some((old, digest.as_str())), project)
            }
            None => None,
        };
        // `load` above refused a newer file.
        self.write(id, project, true).inspect_err(|_| {
            if let Some(raw) = undo {
                self.restore_baseline_file(id, raw);
            }
        })?;
        // The user's own edit takes a handed-over job over (ADR 0011),
        // once the job is saved and best effort (ARCH-001).
        self.check_reset_or_notice(id, "saved", self.check_on_user_edit(id));
        Ok(CheckedSave::Saved {
            id: id.to_string(),
            repaired,
        })
    }

    /// Writes the file; the caller holds the job's lock. A file saved by a
    /// newer Tectora is refused: looked at here unless `checked`, when the
    /// caller read the file under this lock already (`load` refuses it), so
    /// a save reads the file once (audit 2026-11-22 ARCH-504 item 1).
    pub(super) fn write(
        &self,
        id: &str,
        project: &Project,
        checked: bool,
    ) -> Result<(), StoreError> {
        self.write_known(id, project, checked, None)
    }

    /// [`Store::write`] where the caller knows the origin of the result it
    /// writes, `known`: recorded as such instead of calculating the roof
    /// to check it (a recalculated stored result, HUNT-703).
    fn write_known(
        &self,
        id: &str,
        project: &Project,
        checked: bool,
        known: Option<ResultOrigin>,
    ) -> Result<(), StoreError> {
        let path = self.path(id)?;
        self.library_present()?;
        if let Some(version) = (!checked).then(|| newer_format_of(&path)).flatten() {
            return Err(StoreError::NewerFormat {
                id: id.to_string(),
                version,
                max: crate::model::SCHEMA_VERSION,
            });
        }
        let json = project.to_json().map_err(|e| StoreError::Unreadable {
            id: id.to_string(),
            detail: e.to_string(),
        })?;
        // The stored result the file had: a save that brings a newer one
        // records what it was taken from.
        let old_taken = known
            .is_none()
            .then(|| read_regular(&path, MAX_JOB_FILE).ok())
            .flatten()
            .and_then(|t| serde_json::from_slice::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("result_snapshot")?.get("taken_ms")?.as_u64());
        write_atomic(&path, &json).map_err(|e| StoreError::io(Some(id), e))?;
        if let Some(origin) = known {
            // Best effort, as below.
            let _ = self.write_result_origin(id, &origin);
            return Ok(());
        }
        // Only a result this engine gives for this very design is known to
        // be taken from it: an imported or restored job may carry figures
        // of a design edited since (R2-1), which must never be recalculated.
        if let Some(s) = &project.result_snapshot
            && old_taken != Some(s.taken_ms)
            && self.result_origin(id, s.taken_ms).is_none()
            && s.engine_version == crate::snapshot::ENGINE_VERSION
            && design_items(project) <= ORIGIN_MAX_ITEMS
            && crate::model::guarded(|| {
                crate::snapshot::take_checked(project)
                    .is_ok_and(|now| crate::snapshot::compare(s, &now).is_empty())
            })
            .unwrap_or(false)
        {
            // Best effort: without it the result is only not recalculated.
            let _ = self.write_result_origin(
                id,
                &ResultOrigin {
                    taken_ms: s.taken_ms,
                    input: crate::snapshot::input_digest(project),
                    checked: s.engine_version.clone(),
                    refreshed: None,
                    pinned: false,
                },
            );
        }
        Ok(())
    }

    /// Saves and records who made the change and why, keeping the previous
    /// version so it can be reviewed and reverted.
    pub fn save_as(
        &self,
        id: Option<String>,
        project: &Project,
        actor: &str,
        summary: &str,
    ) -> Result<String, StoreError> {
        let id = match id {
            Some(id) => id,
            None => {
                let _creating = self.creation_lock()?;
                let id = self.free_id(&project.name)?;
                let _lock = self.lock(&id)?;
                self.log_and_write(&id, None, project, actor, summary, None, None, None, None)?;
                return Ok(id);
            }
        };
        match self.save_as_checked(&id, project, actor, summary, None)? {
            CheckedSave::Saved { id, .. } => Ok(id),
            CheckedSave::Conflict { .. } => unreachable!("no base, no conflict"),
        }
    }

    /// [`Store::save_as`] of an existing job, only if the file still holds
    /// `base` (the version the change was made on); otherwise nothing is
    /// saved or logged and the current file comes back as
    /// [`CheckedSave::Conflict`]. MCP tools use it, so a user edit the app
    /// saved while the tool ran is not overwritten.
    pub fn save_as_checked(
        &self,
        id: &str,
        project: &Project,
        actor: &str,
        summary: &str,
        base: Option<&Project>,
    ) -> Result<CheckedSave, StoreError> {
        self.path(id)?;
        let _lock = self.lock(id)?;
        let loaded = self.load(id);
        let damaged = matches!(
            loaded,
            Err(StoreError::Unreadable { .. } | StoreError::TooMany { .. })
        );
        let before = match loaded {
            // Refused before anything is logged (see `save`).
            Err(e @ StoreError::NewerFormat { .. }) => return Err(e),
            // A write with a base changes an existing job: when the user
            // deleted it meanwhile there is nothing to change, and the job
            // must not come back under its id while it is in the trash
            // (audit 2026-11-24 ARCH-1702). Creation with a given id has no
            // base and is unchanged.
            Err(e @ StoreError::NotFound(_)) if base.is_some() => return Err(e),
            r => r.ok(),
        };
        if let (Some(base), Some(current)) = (base, before.as_ref())
            && current != base
        {
            return Ok(CheckedSave::Conflict {
                current: Box::new(current.clone()),
            });
        }
        let wrote = before.as_ref() != Some(project);
        if wrote {
            self.log_and_write(id, before, project, actor, summary, None, None, None, None)?;
        }
        Ok(CheckedSave::Saved {
            id: id.to_string(),
            repaired: wrote && damaged,
        })
    }

    /// Logs the change and writes the file; the caller holds the job's lock.
    /// `known`: the origin of the result it writes, as for
    /// [`Store::write_known`]; one of a recalculation gets the entry's time.
    /// Returns the time of the entry.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn log_and_write(
        &self,
        id: &str,
        before: Option<Project>,
        project: &Project,
        actor: &str,
        summary: &str,
        reason: Option<String>,
        undid_from: Option<u64>,
        restores: Option<u64>,
        mut known: Option<ResultOrigin>,
    ) -> Result<u64, StoreError> {
        // An AI may not change a job while it is checked or after its fix
        // rounds are used (ADR 0011); under this lock, for every logged
        // write of every process.
        self.gate_locked(id, actor)?;
        // A newer file was refused before: by `load` under this lock for an
        // existing job, and a new id has no file, so `write` does not read
        // the file again (ARCH-403 item 3, ARCH-504 item 1: the job file was
        // read three, then two times per save).
        // Log first: the app reacts to the project file and then reads the
        // log. When the file then cannot be written, the entry is taken out
        // again: it stood for a change that never happened, shown as pending
        // in the history and the review (audit 2026-11-15 ERR-008).
        // The log is read once per save (ARCH-401).
        let log = self.read_log(id)?;
        // Before this entry may push the engine's out of the log.
        self.keep_offer_figures(id, &log.entries);
        // Entries are found and accepted by their time, so each one is later
        // than the one before, even when two saves fall in one millisecond
        // (the review's list then had two equal keys, ERRU-009) or the log
        // came with a clock that is ahead (a received bundle): a change
        // after an accepted future-dated entry used to count as accepted
        // too (HUNTIO-005).
        let last_ts = log.entries.last().map_or(0, |e| e.ts_ms);
        let ts_ms = now_ms().max(last_ts.saturating_add(1));
        // The review's baseline before this entry (ADR 0007), from the log
        // read here, and the file to put back if the job write fails.
        let (prior, baseline_raw) = self.baseline_before_write(id, &log.entries, before.as_ref());
        let before_job = prior.is_some() || !RESERVED_ACTORS.contains(&actor);
        let before_kept = before_job.then(|| before.clone()).flatten();
        let (undo, trim) = self.append_activity(
            id,
            ActivityEntry {
                ts_ms,
                actor: actor.to_string(),
                summary: summary.to_string(),
                changes: before
                    .as_ref()
                    .map(|b| diff(b, project))
                    .unwrap_or_default(),
                before,
                after: Some(project.clone()),
                undid_from,
                restores,
                reason,
            },
            log,
        )?;
        if let Some(r) = known.as_mut().and_then(|o| o.refreshed.as_mut()) {
            r.entry_ts_ms = ts_ms;
        }
        self.baseline_on_logged(
            id,
            prior,
            before_kept.as_ref(),
            project,
            actor,
            undid_from,
            restores,
            ts_ms,
        );
        self.write_known(id, project, true, known)
            .inspect_err(|_| {
                let _ = undo.apply();
                self.restore_baseline_file(id, baseline_raw);
            })?;
        // Trimmed only once the change is saved, so a failed write takes
        // the entry out by cutting the file back and never loses an older
        // entry (ARCH-401). A trim that fails is tried again next save.
        if let Some(entries) = trim {
            let _ = write_atomic(&self.activity_path(id)?, &self.trimmed_log(&entries));
        }
        Ok(ts_ms)
    }
}
