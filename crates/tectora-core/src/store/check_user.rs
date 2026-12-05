//! The user's acts on a job's check from the app (plan design 7, PR B;
//! the rules are [`crate::checksession`]'s): the answer to a finding, the
//! confirmation of an unsure reading, End check and Allow another fix
//! round. Each takes the job's lock briefly (`busy` behind another
//! writer), changes only the check file, and answers the new
//! [`CheckStatus`]. No MCP tool calls them: an AI never answers for the
//! user.
//!
//! Also the lasting notice: when the check state could not be updated
//! after the user's Accept, Revert all or save, a marker
//! `.activity/<id>.check.notice.json` (`{act, at_ms}`) says so until the
//! reset is applied ([`Store::check_reset_or_notice`]). It is untrusted
//! input like the check file (size cap, known `act` only) and never
//! blocks anything.

use super::*;
use crate::checksession::{
    self, CheckError, CheckFile, CheckRead, CheckStatus, DecisionKind, Notice,
};

impl Store {
    /// `.activity/<id>.check.notice.json`.
    pub(crate) fn check_notice_path(&self, id: &str) -> Result<PathBuf, StoreError> {
        self.path(id)?;
        Ok(self.activity_dir().join(format!("{id}.check.notice.json")))
    }

    /// The lasting notice of job `id`, if there is one that reads: a link,
    /// folder or pipe in its place, a file over
    /// [`checksession::MAX_NOTICE_FILE`] or one that is not a notice reads
    /// as none.
    pub fn check_notice(&self, id: &str) -> Option<Notice> {
        let path = self.check_notice_path(id).ok()?;
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.file_type().is_file() || meta.len() > checksession::MAX_NOTICE_FILE {
            return None;
        }
        let bytes = read_regular(&path, checksession::MAX_NOTICE_FILE).ok()?;
        Notice::from_bytes(&bytes)
    }

    /// Writes the lasting notice of `act` for job `id`, best effort: when
    /// it cannot be written either, the live line is the only notice. A
    /// notice of a lost act that resets more stays (a lost save never
    /// narrows a lost Accept's notice).
    pub(super) fn write_check_notice(&self, id: &str, act: &str) {
        let Ok(path) = self.check_notice_path(id) else {
            return;
        };
        if self.check_notice(id).is_some_and(|n| !n.yields_to(act)) {
            return;
        }
        let notice = Notice {
            act: act.to_string(),
            at_ms: now_ms(),
        };
        let Ok(text) = serde_json::to_string(&notice) else {
            return;
        };
        if own_folder(&self.activity_dir()).is_ok() {
            let _ = write_atomic(&path, &text);
        }
    }

    /// Removes job `id`'s lasting notice, best effort, when `clears` says
    /// its act is settled. Cheap without a notice (one look at the folder).
    pub(super) fn clear_check_notice(&self, id: &str, clears: impl Fn(&Notice) -> bool) {
        let Ok(path) = self.check_notice_path(id) else {
            return;
        };
        if fs::symlink_metadata(&path).is_err() {
            return;
        }
        match self.check_notice(id) {
            Some(n) if !clears(&n) => {}
            // Settled, or a marker that is not one: it goes.
            _ => {
                let _ = fs::remove_file(&path);
            }
        }
    }

    /// Applies job `id`'s lasting notice to `file` before the user's act
    /// (fix-b1 K1, [`CheckFile::apply_lost`]); the notice applied, which
    /// [`Store::settle_notice`] clears once the file is written.
    pub(super) fn apply_notice(&self, id: &str, file: &mut CheckFile, now: u64) -> Option<Notice> {
        let n = self.check_notice(id)?;
        file.apply_lost(&n, now);
        Some(n)
    }

    /// After a check write made for the user went through: the notice
    /// `applied` goes (and a marker that is not a notice); a notice
    /// written since stays. A notice is never cleared otherwise.
    pub(super) fn settle_notice(&self, id: &str, applied: Option<&Notice>) {
        self.clear_check_notice(id, |n| applied == Some(n));
    }

    /// The check file for a user's act that answers something in it: a
    /// newer Tectora's is refused `check_newer_format` and left alone, one
    /// the system cannot read `io`; a missing or damaged one is `None`
    /// (there is nothing to answer).
    fn check_for_user(&self, id: &str) -> Result<Option<CheckFile>, CheckError> {
        match self.read_check(id) {
            CheckRead::File(f) => Ok(Some(*f)),
            CheckRead::Missing | CheckRead::Bad(_) => Ok(None),
            CheckRead::Unreadable(detail) => Err(StoreError::Io {
                id: Some(id.to_string()),
                kind: IoKind::Other,
                detail: format!("the check file could not be read: {detail}; nothing was saved"),
            }
            .into()),
            CheckRead::Newer(v) => Err(CheckError::new(
                "check_newer_format",
                format!(
                    "{id}: the job's check file was written by a newer Tectora (format {v}, this version reads up to {}); nothing was saved",
                    checksession::FORMAT
                ),
            )),
        }
    }

    /// The job's lock for a user's act: briefly (`busy`), on a job that
    /// is there (`not_found`).
    fn lock_for_user(&self, id: &str) -> Result<Option<fs::File>, CheckError> {
        self.path(id)?;
        if !self.exists(id) {
            return Err(StoreError::NotFound(id.to_string()).into());
        }
        Ok(self.lock_briefly(id)?)
    }

    /// The user's answer to finding `finding` of job `id`: `Some`
    /// confirms or dismisses it, `None` takes the answer back (Undo).
    /// Refused `no_such_finding` (also on a job never checked, where no
    /// file is written), `busy`, `check_newer_format`, `io`.
    pub fn decide_finding(
        &self,
        id: &str,
        finding: u32,
        decision: Option<DecisionKind>,
    ) -> Result<CheckStatus, CheckError> {
        let _lock = self.lock_for_user(id)?;
        let Some(mut file) = self.check_for_user(id)? else {
            return Err(CheckError::new(
                "no_such_finding",
                format!("the job has no finding {finding}; nothing was saved"),
            ));
        };
        let now = now_ms();
        file.expire(now);
        let notice = self.apply_notice(id, &mut file, now);
        let done = file.decide(now, finding, decision);
        // A refused answer writes nothing, unless a lost act was repaired.
        if done.is_ok() || notice.is_some() {
            self.write_check(id, &file)?;
            self.settle_notice(id, notice.as_ref());
        }
        done?;
        Ok(self.check_status(id)?)
    }

    /// The user confirms (`true`) the unsure reading `reading` of job
    /// `id` as it is now, or takes the confirmation back. Needs no check:
    /// the readings come from the job's evidence. Refused
    /// `no_such_reading` for a reading the job does not have or that is
    /// not unsure, `unsure_limit` when the file's confirmations are full
    /// (fix-b1 K9), `busy`, `check_newer_format`, `io`.
    pub fn confirm_unsure(
        &self,
        id: &str,
        reading: u32,
        confirmed: bool,
    ) -> Result<CheckStatus, CheckError> {
        let _lock = self.lock_for_user(id)?;
        let file = self.check_for_user(id)?;
        let project = self.load(id)?;
        let readings = project
            .evidence
            .as_ref()
            .map_or(&[][..], |e| &e.readings[..]);
        let r = readings
            .iter()
            .find(|r| r.id == reading && r.unsure)
            .ok_or_else(|| {
                CheckError::new(
                    "no_such_reading",
                    format!("the job has no unsure reading {reading}; nothing was saved"),
                )
            })?;
        // Nothing to take back without a file.
        if file.is_none() && !confirmed {
            return Ok(self.check_status(id)?);
        }
        let mut file = file.unwrap_or_default();
        let now = now_ms();
        file.expire(now);
        let notice = self.apply_notice(id, &mut file, now);
        let done = file.confirm_unsure(now, r, confirmed, readings);
        // A refused confirmation writes nothing, unless a lost act was repaired.
        if done.is_ok() || notice.is_some() {
            self.write_check(id, &file)?;
            self.settle_notice(id, notice.as_ref());
        }
        done?;
        Ok(self.check_status(id)?)
    }

    /// The user's End check: a lost act the lasting notice names is
    /// applied (the repair from the panel, [`CheckFile::apply_lost`]) and
    /// the notice goes; the open check of job `id` is cancelled as the
    /// user's and every AI may write again. Refused `check_none` with
    /// neither an open check nor a notice, `busy`, `check_newer_format`,
    /// `io`.
    pub fn end_check(&self, id: &str) -> Result<CheckStatus, CheckError> {
        let _lock = self.lock_for_user(id)?;
        let notice = self.check_notice(id);
        let mut file = match self.check_for_user(id)? {
            Some(f) => f,
            None if notice.is_some() => CheckFile::default(),
            None => {
                return Err(CheckError::new(
                    "check_none",
                    "no check of this job is open; nothing was saved",
                ));
            }
        };
        let now = now_ms();
        // An expired check is over already: written as expired.
        let expired = file.expire(now);
        if let Some(n) = &notice {
            file.apply_lost(n, now);
        }
        if file.open.is_some() {
            file.end_by_user(now, false)?;
        } else if notice.is_none() {
            if expired {
                self.write_check(id, &file)?;
                return Ok(self.check_status(id)?);
            }
            return Err(CheckError::new(
                "check_none",
                "no check of this job is open; nothing was saved",
            ));
        }
        self.write_check(id, &file)?;
        self.settle_notice(id, notice.as_ref());
        Ok(self.check_status(id)?)
    }

    /// The user allows one more fix round of job `id`'s handed-over
    /// cycle. Refused `not_handed_over` (nothing to allow; a job never
    /// checked gets no file), `fix_round_limit` at
    /// [`checksession::MAX_EXTRA_ROUNDS`] (the file stays one the reader
    /// accepts), `busy`, `check_newer_format`, `io`.
    pub fn allow_fix_round(&self, id: &str) -> Result<CheckStatus, CheckError> {
        let _lock = self.lock_for_user(id)?;
        let Some(mut file) = self.check_for_user(id)? else {
            return Err(CheckError::new(
                "not_handed_over",
                "the job's check has no fix rounds to allow; nothing was saved",
            ));
        };
        let now = now_ms();
        file.expire(now);
        let notice = self.apply_notice(id, &mut file, now);
        let done = file.allow_round(now);
        // A refused press writes nothing, unless a lost act was repaired.
        if done.is_ok() || notice.is_some() {
            self.write_check(id, &file)?;
            self.settle_notice(id, notice.as_ref());
        }
        done?;
        Ok(self.check_status(id)?)
    }
}
