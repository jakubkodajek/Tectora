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
    pub fn read_check(&self, id: &str) -> CheckRead {
        let Ok(path) = self.check_path(id) else {
            return CheckRead::Missing;
        };
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CheckRead::Missing,
            Err(e) => return CheckRead::Bad(e.to_string()),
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
            Err(e) => CheckRead::Bad(e.detail),
        }
    }

    /// Writes the job's check file atomically into the library's own
    /// `.activity` (never through a link); the caller holds the job's lock.
    pub(super) fn write_check(&self, id: &str, file: &CheckFile) -> Result<(), StoreError> {
        self.library_present()?;
        let path = self.check_path(id)?;
        let io = |e| StoreError::io(Some(id), e);
        own_folder(&self.activity_dir()).map_err(io)?;
        let text = file.to_json().map_err(|e| StoreError::Unreadable {
            id: id.to_string(),
            detail: e,
        })?;
        write_atomic(&path, &text).map_err(io)
    }

    /// The file to change for an operation of the check tools: a missing
    /// or bad file starts empty; a newer Tectora's is refused
    /// `check_newer_format`.
    fn check_for_change(&self, id: &str) -> Result<CheckFile, CheckError> {
        match self.read_check(id) {
            CheckRead::File(f) => Ok(*f),
            CheckRead::Missing | CheckRead::Bad(_) => Ok(CheckFile::default()),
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
    /// when the cycle is handed over; the user and Tectora itself
    /// ([`RESERVED_ACTORS`]) are never gated. An expired check is closed
    /// here (best effort) and lets the write through.
    pub(super) fn gate_locked(&self, id: &str, actor: &str) -> Result<(), StoreError> {
        if RESERVED_ACTORS.contains(&actor) {
            return Ok(());
        }
        let Some(mut file) = self.read_check(id).file() else {
            return Ok(());
        };
        let now = now_ms();
        if file.expire(now) {
            let _ = self.write_check(id, &file);
        }
        gate_error(id, file.gate(), now)
    }

    /// [`Store::gate_locked`] without holding the lock (the MCP dispatch's
    /// early gate): the lock is taken only to close an expired check.
    pub fn check_gate(&self, id: &str, actor: &str) -> Result<(), StoreError> {
        if RESERVED_ACTORS.contains(&actor) || self.check_path(id).is_err() {
            return Ok(());
        }
        let Some(file) = self.read_check(id).file() else {
            return Ok(());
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
        gate_error(id, file.gate(), now)
    }

    /// The job whose check file knows `check_id` (open or closed), found by
    /// looking at the check files of the library.
    pub fn find_check(&self, check_id: &str) -> Option<String> {
        if check_id.is_empty() || check_id.len() > checksession::MAX_HANDLE_CHARS {
            return None;
        }
        let dir = self.activity_dir();
        if !is_own_folder(&dir) {
            return None;
        }
        let mut closed = None;
        for entry in fs::read_dir(&dir).ok()?.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(id) = name.strip_suffix(".check.json") else {
                continue;
            };
            if !valid_id(id) {
                continue;
            }
            if let Some(file) = self.read_check(id).file() {
                match file.locate(check_id) {
                    Located::Open => return Some(id.to_string()),
                    Located::Closed(_) => closed = Some(id.to_string()),
                    Located::Unknown => {}
                }
            }
        }
        closed
    }

    /// Opens a check of job `id` by `actor` (`<client> (check)`), under the
    /// job's lock: an expired check is closed first; refused `check_open`,
    /// `fix_rounds_used`, `check_newer_format`, `not_found`.
    pub fn start_check(
        &self,
        id: &str,
        actor: &str,
        summary: &str,
    ) -> Result<StartedCheck, CheckError> {
        self.path(id)?;
        let _lock = self.lock(id)?;
        let project = self.load(id)?;
        let mut file = self.check_for_change(id)?;
        let now = now_ms();
        file.expire(now);
        let open = file.start(
            id,
            now,
            actor,
            summary,
            crate::snapshot::input_digest(&project),
            checksession::evidence_digest(&project),
        )?;
        file.trim();
        self.write_check(id, &file)?;
        let earlier = file
            .earlier_findings()
            .into_iter()
            .map(|f| checksession::FindingView {
                finding: f.clone(),
                target_state: f.target.state(Some(&project)),
                open: true,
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

    /// Stores the deterministic check's compact result with the open check
    /// `check_id` of job `id`, if it is still open (best effort).
    pub fn set_check_roof(&self, id: &str, check_id: &str, roof: StoredRoofCheck) {
        let Ok(_lock) = self.lock(id) else {
            return;
        };
        let Some(mut file) = self.read_check(id).file() else {
            return;
        };
        if let Some(o) = file.open.as_mut().filter(|o| o.check_id == check_id) {
            o.roof_check = Some(roof);
            let _ = self.write_check(id, &file);
        }
    }

    /// The job of `check_id` and its file, under the job's lock (held by
    /// the returned guard): `check_unknown` when no job knows it.
    fn locked_check(
        &self,
        check_id: &str,
    ) -> Result<(String, Option<fs::File>, CheckFile), CheckError> {
        let unknown = || checksession::unknown_check(check_id);
        let id = self.find_check(check_id).ok_or_else(unknown)?;
        let lock = self.lock(&id)?;
        let file = self.read_check(&id).file().ok_or_else(unknown)?;
        Ok((id, lock, file))
    }

    /// Records a finding of the open check `check_id` (the job is found by
    /// the handle). Nothing is saved on a refusal.
    pub fn report_finding(
        &self,
        check_id: &str,
        finding: NewFinding,
    ) -> Result<ReportedFinding, CheckError> {
        let (id, _lock, mut file) = self.locked_check(check_id)?;
        let now = now_ms();
        if file.expire(now) {
            let _ = self.write_check(&id, &file);
        }
        file.require_open(check_id)?;
        let project = self.load(&id)?;
        let f = file.report(now, check_id, finding, &project)?;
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
    /// Nothing is saved on a refusal and the check stays open.
    pub fn finish_check(
        &self,
        check_id: &str,
        input: FinishInput,
    ) -> Result<FinishedCheck, CheckError> {
        let (id, _lock, mut file) = self.locked_check(check_id)?;
        let now = now_ms();
        if file.expire(now) {
            let _ = self.write_check(&id, &file);
        }
        file.require_open(check_id)?;
        let project = self.load(&id)?;
        let design_changed = file
            .open
            .as_ref()
            .is_some_and(|o| checksession::design_changed(o, &project));
        let outcome = file.finish(now, check_id, input, &project, design_changed)?;
        self.write_check(&id, &file)?;
        Ok(FinishedCheck {
            id,
            outcome,
            design_changed,
            name: project.name,
        })
    }

    /// Ends the open check of job `id` as cancelled by `by` (any AI may,
    /// Q6): `check_none` when none is open.
    pub fn cancel_check(&self, id: &str, by: &str, summary: &str) -> Result<u32, CheckError> {
        self.path(id)?;
        let _lock = self.lock(id)?;
        if !self.exists(id) {
            return Err(StoreError::NotFound(id.to_string()).into());
        }
        let mut file = self.check_for_change(id)?;
        let now = now_ms();
        if file.expire(now) {
            let _ = self.write_check(id, &file);
        }
        let seq = file.cancel(now, by, summary)?;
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
        Ok(checksession::status(
            id,
            self.read_check(id),
            project.as_ref(),
            now_ms(),
        ))
    }

    /// The short state of job `id`'s check (`get_review`, a saved write),
    /// from its file alone; `none` for a job never checked.
    pub fn check_summary(&self, id: &str) -> checksession::CheckSummary {
        checksession::status(id, self.read_check(id), None, now_ms()).summary()
    }

    /// The user's Accept: the check cycle starts again and its findings
    /// are archived; an open check stays open. The caller holds the lock;
    /// best effort (a check file that cannot be written keeps its state).
    pub(super) fn check_on_accept(&self, id: &str) {
        if let Some(mut file) = self.read_check(id).file() {
            file.on_accept(now_ms());
            let _ = self.write_check(id, &file);
        }
    }

    /// The user's Revert all: an open check is cancelled, the findings are
    /// archived, the cycle starts again. The caller holds the lock.
    pub(super) fn check_on_revert_all(&self, id: &str) {
        if let Some(mut file) = self.read_check(id).file() {
            file.on_revert_all(now_ms());
            let _ = self.write_check(id, &file);
        }
    }
}

/// The store error of what the gate says.
fn gate_error(id: &str, gate: Gate, now: u64) -> Result<(), StoreError> {
    match gate {
        Gate::Free => Ok(()),
        Gate::Open { actor, started_ms } => Err(StoreError::CheckOpen {
            id: id.to_string(),
            actor,
            minutes: checksession::minutes_since(started_ms, now),
        }),
        Gate::HandedOver => Err(StoreError::FixRoundsUsed(id.to_string())),
    }
}
