//! The check session's file beside a job, `.activity/<id>.check.json`
//! (ADR 0011): the bounded read, the atomic write, the operations of the
//! MCP check tools under the job's lock, the write gate for AI actors and
//! the effects of the user's Accept and Revert all. The rules are
//! [`crate::checksession`]'s.
//!
//! The file is read as untrusted input and fails open: anything that is
//! not a valid file of its format within its limits reads as no check, so
//! it can never lock or panic a job. A newer Tectora's file is never
//! overwritten.

use super::*;
use crate::checksession::{
    self, CheckError, CheckFile, CheckRead, CheckStatus, Finding, FinishInput, FinishOutcome, Gate,
    Located, NewFinding, OpenCheck, StoredRoofCheck,
};

/// Most copies of a job's damaged check files kept beside it
/// (`<id>.check.damaged-<ts>.json`, fix-m1 BUG-6); the oldest goes first.
pub const MAX_DAMAGED_KEPT: usize = 3;

/// What `start_check` opened, with what the brief needs.
#[derive(Debug, Clone)]
pub struct StartedCheck {
    pub check: OpenCheck,
    /// The round of the cycle this check is (1 = the first check).
    pub round: u32,
    pub cycle: checksession::CycleView,
    /// The open findings of earlier checks this one must answer.
    pub earlier: Vec<checksession::FindingView>,
    /// The job as the check started on it.
    pub project: Project,
}

/// What `report_finding` stored.
#[derive(Debug, Clone)]
pub struct ReportedFinding {
    pub id: String,
    pub finding: Finding,
    /// Findings this check reported so far.
    pub findings: usize,
    pub design_changed: bool,
}

/// What `finish_check` did.
#[derive(Debug, Clone)]
pub struct FinishedCheck {
    pub id: String,
    pub outcome: FinishOutcome,
    pub design_changed: bool,
    pub name: String,
}

impl Store {
    /// `.activity/<id>.check.json`.
    pub(crate) fn check_path(&self, id: &str) -> Result<PathBuf, StoreError> {
        self.path(id)?;
        Ok(self.activity_dir().join(format!("{id}.check.json")))
    }

    /// The job's check file as it reads: missing, bad (no check), newer
    /// (no check, left alone) or the file. A link, folder, pipe or device
    /// in its place, or a file over [`checksession::MAX_CHECK_FILE`], is
    /// bad; nothing here blocks or panics.
    ///
    /// A user's End check whose write was lost (the lasting notice
    /// `ended`) is applied to the file as read, so the open check it ended
    /// holds no AI and takes no report while the file cannot be written
    /// (fix-m1 BUG-1); the user's next act writes it.
    ///
    /// A file another job left at the id (an older Tectora's delete,
    /// which knew no check files; [`Store::stray_check`]) is not the job's
    /// and reads as none; the first write keeps it aside (fix-m1
    /// ARCH-001, fix-m2 NEW-1).
    pub fn read_check(&self, id: &str) -> CheckRead {
        match self.read_check_file(id) {
            CheckRead::File(file) if self.stray_check(id, &file) => CheckRead::Missing,
            CheckRead::File(mut file) if file.open.is_some() => {
                let now = now_ms();
                for n in self.check_notices(id).iter().filter(|n| n.ended()) {
                    file.apply_lost(n, now);
                }
                CheckRead::File(file)
            }
            read => read,
        }
    }

    /// Whether `file`, read at job `id`, was left there by another job.
    /// With no job file at the id, the file belongs to no job (a job
    /// created there now is a new one; a delete moves the check file with
    /// its job). A file that records the job's creation
    /// ([`CheckFile::job_created_ms`]) is another job's only when the
    /// job's change log starts with a different creation (fix-m2 NEW-1:
    /// times are not compared, so a clock that was ahead or behind never
    /// disowns a job's own check). An older file without it: the job's log
    /// starts with the creation of a job after every event of the file (as
    /// the baseline's `stray`, ARCH-2006). A log that does not start with
    /// a creation (an older or trimmed one, or none) tells nothing: the
    /// file is the job's.
    fn stray_check(&self, id: &str, file: &CheckFile) -> bool {
        if self
            .path(id)
            .is_ok_and(|p| fs::symlink_metadata(p).is_err())
        {
            return true;
        }
        let created = self.job_created_ms(id);
        if let Some(stored) = file.job_created_ms {
            return created.is_some_and(|c| c != stored);
        }
        // Every event of the file came before the job's creation: the
        // newest event, as times in the file are moved by tests and
        // other clocks but events are stamped when they happen.
        let Some(newest) = file.events.iter().map(|e| e.ts_ms).max() else {
            return false;
        };
        created.is_some_and(|c| c > newest)
    }

    /// The time of job `id`'s creation entry, when its change log starts
    /// with one (an entry without a `before`); `None` otherwise.
    fn job_created_ms(&self, id: &str) -> Option<u64> {
        self.activity(id)
            .first()
            .filter(|e| e.before.is_none())
            .map(|e| e.ts_ms)
    }

    /// The job's check file as it is on disk ([`Store::read_check`]
    /// without the lasting notice and the stray rule).
    fn read_check_file(&self, id: &str) -> CheckRead {
        let Ok(path) = self.check_path(id) else {
            return CheckRead::Missing;
        };
        #[cfg(test)]
        if FAIL_CHECK_READ.with(std::cell::Cell::get) && path.exists() {
            return CheckRead::Unreadable("permission denied (test)".into());
        }
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CheckRead::Missing,
            Err(e) => return CheckRead::Unreadable(e.to_string()),
            Ok(m) if !m.file_type().is_file() => {
                return CheckRead::Bad("not a regular file".into());
            }
            Ok(m) if m.len() > checksession::MAX_CHECK_FILE => {
                return CheckRead::Bad("too large".into());
            }
            Ok(_) => {}
        }
        match read_regular(&path, checksession::MAX_CHECK_FILE) {
            Ok(bytes) => CheckFile::from_bytes(&bytes),
            // Gone since: as never there.
            Err(e) if e.code == "file_not_found" => CheckRead::Missing,
            // The system could not read it: not a damaged file, and never
            // overwritten (ERR-003).
            Err(e) if ["io", "permission_denied", "disk_full"].contains(&e.code) => {
                CheckRead::Unreadable(e.detail)
            }
            Err(e) => CheckRead::Bad(e.detail),
        }
    }

    /// The error of a check file the system could not read, for an act of
    /// the user that went through (its reset is retried later): it says
    /// nothing about what was saved.
    fn check_not_read(id: &str, detail: String) -> StoreError {
        StoreError::Io {
            id: Some(id.to_string()),
            kind: IoKind::Other,
            detail: format!("the check file could not be read: {detail}"),
        }
    }

    /// The error of a check file the system could not read.
    fn unreadable_check(id: &str, detail: String) -> StoreError {
        StoreError::Io {
            id: Some(id.to_string()),
            kind: IoKind::Other,
            detail: format!(
                "the check file could not be read: {detail}; nothing was saved, and no AI may change the job until the system can read it again: tell the user"
            ),
        }
    }

    /// Writes the job's check file atomically into the library's own
    /// `.activity` (never through a link); the caller holds the job's lock.
    /// A file its own reader would refuse (a rule or a limit of
    /// [`CheckFile::problem`], larger than [`checksession::MAX_CHECK_FILE`])
    /// is not written: [`StoreError::CheckFileLimit`], nothing changes
    /// (ERR-001, ARCH-001).
    ///
    /// A file without the job's creation gets it here, when the job's log
    /// starts with one ([`Store::stray_check`], fix-m2 NEW-1): every file
    /// written for a job is one the job knows as its own.
    pub(super) fn write_check(&self, id: &str, file: &CheckFile) -> Result<(), StoreError> {
        let stamped;
        let file = match file.job_created_ms {
            None => match self.job_created_ms(id) {
                Some(c) => {
                    stamped = CheckFile {
                        job_created_ms: Some(c),
                        ..file.clone()
                    };
                    &stamped
                }
                None => file,
            },
            Some(_) => file,
        };
        let limit = |detail: String| StoreError::CheckFileLimit {
            id: id.to_string(),
            detail,
        };
        if let Some(why) = file.problem() {
            return Err(limit(why));
        }
        let text = file.to_json().map_err(limit)?;
        if text.len() as u64 > checksession::MAX_CHECK_FILE {
            return Err(limit(format!(
                "{} bytes, more than {}",
                text.len(),
                checksession::MAX_CHECK_FILE
            )));
        }
        self.library_present()?;
        let path = self.check_path(id)?;
        // Coded by its kind, naming the file (fix-m1 BUG-1).
        let io = |e: std::io::Error| match StoreError::io(Some(id), e) {
            StoreError::Io { kind, detail, .. } => StoreError::Io {
                id: Some(id.to_string()),
                kind,
                detail: format!(
                    "the check file .activity/{id}.check.json could not be written: {detail}"
                ),
            },
            other => other,
        };
        #[cfg(test)]
        if FAIL_CHECK_WRITE.with(std::cell::Cell::get) {
            return Err(io(std::io::Error::new(
                std::io::ErrorKind::StorageFull,
                "no space left on device (test)",
            )));
        }
        own_folder(&self.activity_dir()).map_err(io)?;
        // A damaged file, or one another job left at the id, is kept
        // beside, never silently replaced (BUG-6, ARCH-001).
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file()) {
            let why = match self.read_check_file(id) {
                CheckRead::Bad(_) => Some("it could not be read"),
                CheckRead::File(f) if self.stray_check(id, &f) => {
                    Some("it was left by an earlier job of this id")
                }
                _ => None,
            };
            if let Some(why) = why {
                self.set_aside_damaged(id, &path, why);
            }
        }
        write_atomic(&path, &text).map_err(io)
    }

    /// The kept copies of job `id`'s damaged check files
    /// (`<id>.check.damaged-<ts>.json` in `.activity`), oldest first, by
    /// name; none when the folder cannot be listed.
    pub(super) fn damaged_check_copies(&self, id: &str) -> Vec<String> {
        let prefix = format!("{id}.check.damaged-");
        let Ok(entries) = fs::read_dir(self.activity_dir()) else {
            return Vec::new();
        };
        let mut copies: Vec<(u64, String)> = entries
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|n| {
                let ts = n
                    .strip_prefix(&prefix)?
                    .strip_suffix(".json")?
                    .parse::<u64>()
                    .ok()?;
                Some((ts, n))
            })
            .collect();
        copies.sort();
        copies.into_iter().map(|(_, n)| n).collect()
    }

    /// Moves job `id`'s damaged check file at `path` aside as
    /// `<id>.check.damaged-<ts>.json` before it is written over, keeping
    /// at most [`MAX_DAMAGED_KEPT`] copies (the oldest go), and says so in
    /// the live status (`check_set_aside`, fix-m1 BUG-6). Best effort: it
    /// never blocks the write; when the copy cannot be made the live
    /// status says the file was replaced. The caller holds the lock.
    fn set_aside_damaged(&self, id: &str, path: &Path, why: &str) {
        let dir = self.activity_dir();
        let copies = self.damaged_check_copies(id);
        let extra = (copies.len() + 1).saturating_sub(MAX_DAMAGED_KEPT);
        for n in copies.iter().take(extra) {
            let _ = fs::remove_file(dir.join(n));
        }
        let now = now_ms();
        let name = (0..16u64)
            .map(|i| format!("{id}.check.damaged-{}.json", now.saturating_add(i)))
            .find(|n| fs::symlink_metadata(dir.join(n)).is_err());
        let kept = name
            .as_ref()
            .filter(|n| fs::rename(path, dir.join(n)).is_ok());
        let file = format!(".activity/{id}.check.json");
        let (message, shown) = match kept {
            Some(n) => (
                format!(
                    "The check file of the job `{id}` ({file}) could not be used ({why}) and was kept as .activity/{n}; the check state starts again"
                ),
                format!(".activity/{n}"),
            ),
            None => (
                format!(
                    "The check file of the job `{id}` ({file}) could not be used ({why}) and could not be kept aside; it is replaced and the check state starts again"
                ),
                file,
            ),
        };
        self.set_live(&LiveStatus {
            ts_ms: now,
            actor: ENGINE_ACTOR.to_string(),
            message,
            project_id: Some(id.to_string()),
            follow: false,
            kind: Some("check_set_aside".into()),
            name: Some(shown),
        });
    }

    /// The file to change for an operation of the check tools: a missing
    /// or bad file starts empty; a newer Tectora's is refused
    /// `check_newer_format`, one the system could not read `io`.
    fn check_for_change(&self, id: &str) -> Result<CheckFile, CheckError> {
        match self.read_check(id) {
            CheckRead::File(f) => Ok(*f),
            CheckRead::Missing | CheckRead::Bad(_) => Ok(CheckFile::default()),
            CheckRead::Unreadable(detail) => Err(Self::unreadable_check(id, detail).into()),
            CheckRead::Newer(v) => Err(CheckError::new(
                "check_newer_format",
                format!(
                    "{id}: the job's check file was written by a newer Tectora (format {v}, this version reads up to {}); nothing was saved. Ask the user to update Tectora",
                    checksession::FORMAT
                ),
            )),
        }
    }

    /// The gate of an AI write to job `id` by `actor`, the caller holding
    /// the job's lock: `check_open` while a check is open, `fix_rounds_used`
    /// when the cycle is handed over, `io` while the check file is there
    /// but the system cannot read it (an AI is never freer than the user,
    /// BUG-104); the user and Tectora itself ([`RESERVED_ACTORS`]) are
    /// never gated. An expired check is closed here (best effort) and lets
    /// the write through.
    pub(super) fn gate_locked(&self, id: &str, actor: &str) -> Result<(), StoreError> {
        if RESERVED_ACTORS.contains(&actor) {
            return Ok(());
        }
        let mut file = match self.read_check(id) {
            CheckRead::File(f) => *f,
            CheckRead::Unreadable(detail) => return Err(Self::unreadable_check(id, detail)),
            _ => return Ok(()),
        };
        let now = now_ms();
        self.expire_best_effort(id, &mut file, now);
        gate_error(id, &file, now)
    }

    /// Closes `file`'s expired open check and writes it, best effort: an
    /// expiry is read again from the times on every read, so a file that
    /// cannot be replaced still answers as expired (fix-m1 BUG-1). The
    /// caller holds the lock.
    fn expire_best_effort(&self, id: &str, file: &mut CheckFile, now: u64) {
        if file.expire(now) {
            // Not lost: every read closes it again.
            let _ = self.write_check(id, file);
        }
    }

    /// [`Store::gate_locked`] without holding the lock (the MCP dispatch's
    /// early gate): the lock is taken only to close an expired check.
    pub fn check_gate(&self, id: &str, actor: &str) -> Result<(), StoreError> {
        if RESERVED_ACTORS.contains(&actor) || self.check_path(id).is_err() {
            return Ok(());
        }
        let file = match self.read_check(id) {
            CheckRead::File(f) => *f,
            CheckRead::Unreadable(detail) => return Err(Self::unreadable_check(id, detail)),
            _ => return Ok(()),
        };
        let now = now_ms();
        if file
            .open
            .as_ref()
            .is_some_and(|o| CheckFile::is_expired(o, now))
        {
            let _lock = self.lock(id)?;
            return self.gate_locked(id, actor);
        }
        gate_error(id, &file, now)
    }

    /// The job whose check file knows `check_id` (open or closed), found by
    /// looking at the check files of the library.
    pub fn find_check(&self, check_id: &str) -> Option<String> {
        self.find_check_job(check_id).ok().flatten()
    }

    /// [`Store::find_check`], with a folder the system could not read as
    /// an `io` error rather than an unknown handle (ERR-003). A check file
    /// it could not read answers `io` only when no other file knows the
    /// handle, the handle has the shape Tectora gives out, and that file
    /// is the only unreadable one (BUG-105); otherwise the handle is
    /// `check_unknown`, naming the unreadable files' jobs when it could be
    /// one of theirs (ARCH-005).
    fn find_check_job(&self, check_id: &str) -> Result<Option<String>, CheckError> {
        if check_id.is_empty() || check_id.len() > checksession::MAX_HANDLE_CHARS {
            return Ok(None);
        }
        let dir = self.activity_dir();
        if !is_own_folder(&dir) {
            return Ok(None);
        }
        let mut closed = None;
        let mut unreadable: Vec<(String, String)> = Vec::new();
        #[cfg(test)]
        if FAIL_CHECK_LIST.with(std::cell::Cell::get) {
            return Err(StoreError::io(
                None,
                std::io::Error::other("the folder cannot be listed (test)"),
            )
            .into());
        }
        let entries = fs::read_dir(&dir).map_err(|e| StoreError::io(None, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| StoreError::io(None, e))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(id) = name.strip_suffix(".check.json") else {
                continue;
            };
            if !valid_id(id) {
                continue;
            }
            match self.read_check(id) {
                CheckRead::File(file) => match file.locate(check_id) {
                    Located::Open => return Ok(Some(id.to_string())),
                    Located::Closed(_) => closed = Some(id.to_string()),
                    Located::Unknown => {}
                },
                CheckRead::Unreadable(detail) => unreadable.push((id.to_string(), detail)),
                _ => {}
            }
        }
        if closed.is_some() || unreadable.is_empty() || !checksession::is_handle(check_id) {
            return Ok(closed);
        }
        if let [(id, detail)] = unreadable.as_slice() {
            return Err(Self::unreadable_check(id, detail.clone()).into());
        }
        unreadable.sort();
        let jobs: Vec<String> = unreadable.into_iter().map(|(id, _)| id).collect();
        Err(checksession::unknown_check_beside(check_id, &jobs))
    }

    /// Opens a check of job `id` by `actor` (`<client> (check)`), under the
    /// job's lock: an expired check is closed first; refused `check_open`,
    /// `fix_rounds_used`, `check_newer_format`, `not_found`.
    ///
    /// The check records this process's session token
    /// ([`checksession::process_session`]); [`Store::start_check_in`]
    /// takes a chat's own.
    pub fn start_check(
        &self,
        id: &str,
        actor: &str,
        summary: &str,
    ) -> Result<StartedCheck, CheckError> {
        self.start_check_in(id, actor, checksession::process_session(), summary, None)
    }

    /// [`Store::start_check`] by the chat (MCP server) with the session
    /// token `session` ([`checksession::new_session_token`]): only that
    /// chat may cancel the check at once (fix-m2 NEW-2). A token that is
    /// not one is not recorded. `mode` is how the checker said it runs
    /// (ADR 0012; None = not stated), kept with the check.
    pub fn start_check_in(
        &self,
        id: &str,
        actor: &str,
        session: &str,
        summary: &str,
        mode: Option<checksession::CheckMode>,
    ) -> Result<StartedCheck, CheckError> {
        self.path(id)?;
        let _lock = self.lock(id)?;
        let project = self.load(id)?;
        let mut file = self.check_for_change(id)?;
        let now = now_ms();
        file.expire(now);
        let mut open = file.start(
            id,
            now,
            actor,
            summary,
            crate::snapshot::input_digest(&project),
            checksession::evidence_digest(&project),
        )?;
        if let Some(o) = file.open.as_mut() {
            o.files_digest = self.files_digest(id);
            if checksession::is_session(session) {
                o.session = session.to_string();
            }
            o.mode = mode;
        }
        open.mode = mode;
        file.trim();
        self.write_check(id, &file)?;
        let earlier = file
            .earlier_findings()
            .into_iter()
            .map(|f| checksession::FindingView {
                finding: f.clone(),
                target_state: f.target.state(Some(&project)),
                open: true,
                mark: f.target.mark(&project),
            })
            .collect();
        Ok(StartedCheck {
            check: open,
            round: file.cycle.checks_finished.saturating_add(1),
            cycle: file.cycle_view(),
            earlier,
            project,
        })
    }

    /// Stores the deterministic check's compact result (cut to the file's
    /// limits) with the open check `check_id` of job `id`, if it is still
    /// open. An error means it is not stored; the check goes on.
    pub fn set_check_roof(
        &self,
        id: &str,
        check_id: &str,
        roof: StoredRoofCheck,
    ) -> Result<(), StoreError> {
        let _lock = self.lock(id)?;
        let Some(mut file) = self.read_check(id).file() else {
            return Ok(());
        };
        if let Some(o) = file.open.as_mut().filter(|o| o.check_id == check_id) {
            o.roof_check = Some(roof.fitted());
            self.write_check(id, &file)?;
        }
        Ok(())
    }

    /// The job of `check_id` and its file, under the job's lock (held by
    /// the returned guard): `check_unknown` when no job knows it.
    fn locked_check(
        &self,
        check_id: &str,
    ) -> Result<(String, Option<fs::File>, CheckFile), CheckError> {
        let unknown = || checksession::unknown_check(check_id);
        let id = self.find_check_job(check_id)?.ok_or_else(unknown)?;
        let lock = self.lock(&id)?;
        let file = match self.read_check(&id) {
            CheckRead::File(f) => *f,
            CheckRead::Unreadable(detail) => {
                return Err(Self::unreadable_check(&id, detail).into());
            }
            _ => return Err(unknown()),
        };
        Ok((id, lock, file))
    }

    /// Records a finding of the open check `check_id` (the job is found by
    /// the handle). Nothing of the finding is saved on a refusal; a call
    /// with the handle of the open check keeps it from idling all the same
    /// (BUG-006).
    pub fn report_finding(
        &self,
        check_id: &str,
        finding: NewFinding,
    ) -> Result<ReportedFinding, CheckError> {
        let (id, _lock, mut file) = self.locked_check(check_id)?;
        let now = now_ms();
        self.expire_best_effort(&id, &mut file, now);
        file.require_open(check_id)?;
        let project = self.load(&id)?;
        let before = file.clone();
        let f = match file.report(now, check_id, finding, &project) {
            Ok(f) => f,
            Err(e) => return Err(self.touched(&id, before, now, e)),
        };
        let design_changed = file
            .open
            .as_ref()
            .is_some_and(|o| checksession::design_changed(o, &project));
        let findings = file.findings.iter().filter(|x| x.check == f.check).count();
        self.write_check(&id, &file)?;
        Ok(ReportedFinding {
            id,
            finding: f,
            findings,
            design_changed,
        })
    }

    /// Closes the open check `check_id` with the checker's answers.
    /// Nothing of the answers is saved on a refusal and the check stays
    /// open; the call keeps it from idling all the same (BUG-006).
    pub fn finish_check(
        &self,
        check_id: &str,
        input: FinishInput,
    ) -> Result<FinishedCheck, CheckError> {
        let (id, _lock, mut file) = self.locked_check(check_id)?;
        let now = now_ms();
        self.expire_best_effort(&id, &mut file, now);
        file.require_open(check_id)?;
        let project = self.load(&id)?;
        let design_changed = file
            .open
            .as_ref()
            .is_some_and(|o| checksession::design_changed(o, &project));
        let before = file.clone();
        let files = self.files_digest(&id);
        let outcome =
            match file.finish_with_files(now, check_id, input, &project, design_changed, &files) {
                Ok(o) => o,
                Err(e) => return Err(self.touched(&id, before, now, e)),
            };
        self.write_check(&id, &file)?;
        Ok(FinishedCheck {
            id,
            outcome,
            design_changed,
            name: project.name,
        })
    }

    /// The digest of job `id`'s attached drawings (names, sizes, modified
    /// times; [`checksession::files_digest`]); "" (unknown) when they
    /// cannot be listed.
    fn files_digest(&self, id: &str) -> String {
        self.try_attachments(id)
            .map(|files| {
                checksession::files_digest(
                    files
                        .iter()
                        .map(|a| (a.name.as_str(), a.size, a.modified_ms)),
                )
            })
            .unwrap_or_default()
    }

    /// A call with the handle `check_id` of an open check that was refused
    /// before it reached the check (an argument out of range) keeps the
    /// check from idling all the same (BUG-006). Refused `check_unknown`,
    /// `check_closed` for any other handle.
    pub fn touch_check(&self, check_id: &str) -> Result<(), CheckError> {
        let (id, _lock, mut file) = self.locked_check(check_id)?;
        let now = now_ms();
        self.expire_best_effort(&id, &mut file, now);
        file.require_open(check_id)?;
        file.touch(now);
        self.write_check(&id, &file)?;
        Ok(())
    }

    /// The refusal `e` of a call with the open check's handle, after
    /// writing `file` with the call's time as its last call and a
    /// `finding_limit` refusal remembered ([`CheckFile::refused`]; the
    /// caller holds the lock). A failed write is the answer instead.
    fn touched(&self, id: &str, mut file: CheckFile, now: u64, e: CheckError) -> CheckError {
        file.refused(now, &e);
        match self.write_check(id, &file) {
            Ok(()) => e,
            Err(w) => w.into(),
        }
    }

    /// Ends the open check of job `id` as cancelled by the AI client `by`
    /// ([`CheckFile::cancel_by_ai`]: another client than the check's own
    /// only once the check idles, fix-m1 BUG-3): `check_none` when none is
    /// open, `check_open` while another client's check is working.
    ///
    /// The caller is this process's chat
    /// ([`checksession::process_session`]); [`Store::cancel_check_in`]
    /// names its own.
    pub fn cancel_check(&self, id: &str, by: &str, summary: &str) -> Result<u32, CheckError> {
        self.cancel_check_in(id, by, checksession::process_session(), summary)
    }

    /// [`Store::cancel_check`] by the chat with the session token
    /// `session` (fix-m2 NEW-2).
    pub fn cancel_check_in(
        &self,
        id: &str,
        by: &str,
        session: &str,
        summary: &str,
    ) -> Result<u32, CheckError> {
        self.path(id)?;
        let _lock = self.lock(id)?;
        if !self.exists(id) {
            return Err(StoreError::NotFound(id.to_string()).into());
        }
        let mut file = self.check_for_change(id)?;
        let now = now_ms();
        self.expire_best_effort(id, &mut file, now);
        let seq = file.cancel_by_ai(now, by, session, summary)?;
        self.write_check(id, &file)?;
        Ok(seq)
    }

    /// The state of job `id`'s check (`get_check`): reads only, an expired
    /// check shows as expired.
    pub fn check_status(&self, id: &str) -> Result<CheckStatus, StoreError> {
        self.path(id)?;
        let project = match self.load(id) {
            Ok(p) => Some(p),
            Err(StoreError::NotFound(_)) => return Err(StoreError::NotFound(id.to_string())),
            Err(_) => None,
        };
        let files = self.files_digest(id);
        let mut status = checksession::status_with_files(
            id,
            self.read_check(id),
            project.as_ref(),
            &files,
            now_ms(),
        );
        status.notice = self.check_notice(id);
        Ok(status)
    }

    /// The short state of job `id`'s check (`get_review`, a saved write);
    /// `none` for a job never checked. The job is read only when its
    /// check file is there (a pass of a job changed since is not
    /// `passed`, fix-m1 BUG-2).
    pub fn check_summary(&self, id: &str) -> checksession::CheckSummary {
        let read = self.read_check(id);
        if matches!(read, CheckRead::Missing) {
            return checksession::status(id, read, None, now_ms()).summary();
        }
        let project = self.load(id).ok();
        let files = self.files_digest(id);
        checksession::status_with_files(id, read, project.as_ref(), &files, now_ms()).summary()
    }

    /// The user's Accept: the check cycle starts again and its findings
    /// are archived; an open check stays open. The caller holds the lock
    /// and has written the review mark. A check file that cannot be read
    /// or written is the error, which the caller passes to
    /// [`Store::check_reset_or_notice`]: it never fails the Accept.
    ///
    /// The lasting notice's lost acts are applied first, oldest first, up
    /// to the last one this Accept does not cover (a lost Revert all,
    /// fix-b1 K1, fix-b2 ARCH-001). The notice goes once the file is
    /// written, or when there is no check file.
    pub(super) fn check_on_accept(&self, id: &str) -> Result<(), StoreError> {
        match self.read_check(id) {
            CheckRead::File(mut file) => {
                let now = now_ms();
                let (notice, _) = self.apply_notices(id, &mut file, now, Some("accepted"));
                file.on_accept(now);
                self.write_check(id, &file)?;
                self.settle_notice(id, &notice);
                Ok(())
            }
            CheckRead::Missing => {
                self.settle_notice(id, &self.check_notices(id));
                Ok(())
            }
            CheckRead::Unreadable(detail) => Err(Self::check_not_read(id, detail)),
            _ => Ok(()),
        }
    }

    /// The user's Revert all: an open check is cancelled, the findings are
    /// archived, the cycle starts again. The caller holds the lock and has
    /// reverted the job; the error of a check file that cannot be read or
    /// written goes to [`Store::check_reset_or_notice`].
    /// It covers every lasting notice: the notice goes once the file is
    /// written, or when there is no check file. Tests call it without the
    /// revert's log entry.
    #[cfg(test)]
    pub(super) fn check_on_revert_all(&self, id: &str) -> Result<(), StoreError> {
        self.check_on_revert_all_at(id, None)
    }

    /// The user's Revert all logged at `revert_ts` (see the test helper
    /// `check_on_revert_all` for the rules): the revert's entry is kept
    /// for its Undo ([`Store::check_on_take_back`], fix-m1 BUG-5).
    pub(super) fn check_on_revert_all_at(
        &self,
        id: &str,
        revert_ts: Option<u64>,
    ) -> Result<(), StoreError> {
        match self.read_check(id) {
            CheckRead::File(mut file) => {
                let notice = self.check_notices(id);
                file.on_revert_all_undoable(now_ms(), revert_ts);
                self.write_check(id, &file)?;
                self.settle_notice(id, &notice);
                Ok(())
            }
            CheckRead::Missing => {
                self.settle_notice(id, &self.check_notices(id));
                Ok(())
            }
            CheckRead::Unreadable(detail) => Err(Self::check_not_read(id, detail)),
            _ => Ok(()),
        }
    }

    /// The user took back (Undo) their Revert all logged at `revert_ts`:
    /// the findings it archived come back with the cycle as it was
    /// ([`CheckFile::on_take_back`], fix-m1 BUG-5). Called under the lock
    /// after the job was written; best effort: a check file that cannot
    /// be read or written never fails the Undo, the app is told in the
    /// live status and the findings stay archived.
    pub(super) fn check_on_take_back(&self, id: &str, revert_ts: u64) {
        let CheckRead::File(mut file) = self.read_check(id) else {
            return;
        };
        if !file.on_take_back(revert_ts) {
            return;
        }
        if let Err(e) = self.write_check(id, &file) {
            let name = format!(".activity/{id}.check.json");
            self.set_live(&LiveStatus {
                ts_ms: now_ms(),
                actor: ENGINE_ACTOR.to_string(),
                message: format!(
                    "The Revert all of the job `{id}` was undone as the user asked, but the findings it set aside could not be brought back ({name}): {e}; check the job again"
                ),
                project_id: Some(id.to_string()),
                follow: false,
                kind: Some("check_not_reset".into()),
                name: Some(name),
            });
        }
    }

    /// The user saved their own edit of job `id` in the app: an Accept
    /// whose reset was lost (the review mark is newer than anything in the
    /// check file, [`CheckFile::accept_lost`]) is applied now, and a
    /// handed-over job is the user's: the cycle starts again as with
    /// Accept (ERR-002). Called under the lock after the job was written;
    /// its error goes to [`Store::check_reset_or_notice`] and never fails
    /// the save (ARCH-001). A check file the system cannot read is left
    /// alone without a notice (it keeps every AI out, G3), so autosaves
    /// stay quiet. Without a check file nothing is read beyond its
    /// metadata; with one, the review mark too (a small file).
    ///
    /// The lasting notice's lost acts are applied first, oldest first
    /// ([`CheckFile::apply_lost`], fix-b1 K1, fix-b2 ARCH-001) and go once the file is written, or when there is no check
    /// file; it stays beside a file that cannot be read or is damaged.
    pub(super) fn check_on_user_edit(&self, id: &str) -> Result<(), StoreError> {
        match self.read_check(id) {
            CheckRead::File(mut file) => {
                let now = now_ms();
                let (notice, applied) = self.apply_notices(id, &mut file, now, None);
                let accept = notice.is_empty() && file.accept_lost(self.reviewed_at(id), now);
                if accept {
                    file.on_accept(now);
                }
                if file.on_user_edit(now) || accept || applied {
                    self.write_check(id, &file)?;
                }
                self.settle_notice(id, &notice);
            }
            CheckRead::Missing => self.settle_notice(id, &self.check_notices(id)),
            _ => {}
        }
        Ok(())
    }

    /// The end of a user's act (`act`: `saved`, `accepted`, `reverted`)
    /// on the check file, best effort: the check file is metadata beside
    /// the job, so a failure never fails the act or loses its data
    /// (ARCH-001..003). The check stays as it was and the app is told in
    /// the live status (`check_not_reset`, naming the file) and by a
    /// lasting notice beside the check file that the findings panel shows
    /// (decisions PR B 1; best effort). The next Accept or Revert all
    /// resets again, and the next check write made for the user applies
    /// the lost act first and only then clears the notice (fix-b1 K1:
    /// `check_on_accept`, `check_on_revert_all`, `check_on_user_edit` and
    /// the user's acts in `check_user.rs`).
    pub(super) fn check_reset_or_notice(&self, id: &str, act: &str, reset: Result<(), StoreError>) {
        let Err(e) = reset else {
            return;
        };
        self.write_check_notice(id, act);
        let file = format!(".activity/{id}.check.json");
        let done = if act == "ended" {
            format!("The check of the job `{id}` was ended as the user asked")
        } else {
            format!("The job `{id}` was {act} as the user asked")
        };
        self.set_live(&LiveStatus {
            ts_ms: now_ms(),
            actor: ENGINE_ACTOR.to_string(),
            message: format!(
                "{done}, but its check state could not be updated ({file}): {e}; the check stays as it was until it can be"
            ),
            project_id: Some(id.to_string()),
            follow: false,
            kind: Some("check_not_reset".into()),
            name: Some(file),
        });
    }
}

/// The store error of what the gate says.
fn gate_error(id: &str, file: &CheckFile, now: u64) -> Result<(), StoreError> {
    match file.gate() {
        Gate::Free => Ok(()),
        Gate::Open { actor, started_ms } => Err(StoreError::CheckOpen {
            id: id.to_string(),
            actor,
            minutes: checksession::minutes_since(started_ms, now),
        }),
        Gate::HandedOver => Err(StoreError::FixRoundsUsed(FixRounds {
            id: id.to_string(),
            rounds: file.fix_rounds(),
            can_allow: file.cycle.extra_rounds < checksession::MAX_EXTRA_ROUNDS,
        })),
    }
}
