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
//! `.activity/<id>.check.notice.json` (a list of `{act, at_ms}`, oldest
//! first; fix-b1 wrote one object, which still reads) says so until the
//! lost acts are applied ([`Store::check_reset_or_notice`]). It is
//! untrusted input like the check file (size cap, known `act` only, at
//! most [`checksession::MAX_NOTICES`] entries) and never blocks anything.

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

    /// The lost acts of job `id`'s lasting notice, oldest first; empty
    /// when there is none that reads: a link, folder or pipe in its place,
    /// a file over [`checksession::MAX_NOTICE_FILE`] or one that is not a
    /// notice list ([`Notice::list_from_bytes`]) reads as none.
    pub fn check_notices(&self, id: &str) -> Vec<Notice> {
        let Ok(path) = self.check_notice_path(id) else {
            return Vec::new();
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return Vec::new();
        };
        if !meta.file_type().is_file() || meta.len() > checksession::MAX_NOTICE_FILE {
            return Vec::new();
        }
        match read_regular(&path, checksession::MAX_NOTICE_FILE) {
            Ok(bytes) => Notice::list_from_bytes(&bytes),
            Err(_) => Vec::new(),
        }
    }

    /// The lasting notice of job `id` as the app and `get_check` show it
    /// ([`Notice::shown`]), if there is one that reads.
    pub fn check_notice(&self, id: &str) -> Option<Notice> {
        Notice::shown(&self.check_notices(id))
    }

    /// Adds the lost `act` to job `id`'s lasting notice, best effort: when
    /// it cannot be written either, the live line is the only notice.
    /// Every lost act keeps its own time; only one a later lost act
    /// covers goes ([`Notice::with_lost`], fix-b2 ARCH-001).
    pub(super) fn write_check_notice(&self, id: &str, act: &str) {
        let Ok(path) = self.check_notice_path(id) else {
            return;
        };
        let list = Notice::with_lost(
            &self.check_notices(id),
            Notice {
                act: act.to_string(),
                at_ms: now_ms(),
            },
        );
        self.write_notice_list(&path, &list);
    }

    /// Writes `list` as the notice marker at `path`, best effort; an
    /// empty list removes it.
    fn write_notice_list(&self, path: &Path, list: &[Notice]) {
        if list.is_empty() {
            let _ = fs::remove_file(path);
            return;
        }
        let Ok(text) = serde_json::to_string(list) else {
            return;
        };
        if text.len() as u64 > checksession::MAX_NOTICE_FILE {
            return;
        }
        if own_folder(&self.activity_dir()).is_ok() {
            let _ = write_atomic(path, &text);
        }
    }

    /// Applies the lost acts of job `id`'s lasting notice to `file`
    /// before the user's act, oldest first, each only to what existed
    /// before its own time (fix-b1 K1, fix-b2 ARCH-001,
    /// [`CheckFile::apply_lost`]). Acts from the first that `act` does
    /// not cover ([`Notice::covers`]) on are skipped when the user's own
    /// act `act` (applied next) covers them and every later one; `None`
    /// applies all. Answers the notices read, which
    /// [`Store::settle_notice`] clears once the file is written, and
    /// whether the file changed.
    pub(super) fn apply_notices(
        &self,
        id: &str,
        file: &mut CheckFile,
        now: u64,
        act: Option<&str>,
    ) -> (Vec<Notice>, bool) {
        let list = self.check_notices(id);
        let upto = match act {
            None => list.len(),
            Some(act) => {
                let own = Notice {
                    act: act.to_string(),
                    at_ms: u64::MAX,
                };
                list.iter()
                    .rposition(|n| !own.covers(n))
                    .map_or(0, |i| i + 1)
            }
        };
        let mut changed = false;
        for n in &list[..upto] {
            changed |= file.apply_lost(n, now);
        }
        (list, changed)
    }

    /// After a check write made for the user went through: the notices
    /// `applied` go (and a marker that is not a notice); one written
    /// since stays. A notice is never cleared otherwise.
    pub(super) fn settle_notice(&self, id: &str, applied: &[Notice]) {
        let Ok(path) = self.check_notice_path(id) else {
            return;
        };
        if fs::symlink_metadata(&path).is_err() {
            return;
        }
        let now = self.check_notices(id);
        let rest: Vec<Notice> = now
            .iter()
            .filter(|n| !applied.contains(n))
            .cloned()
            .collect();
        if rest.len() == now.len() && !now.is_empty() {
            return;
        }
        self.write_notice_list(&path, &rest);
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
        let (notice, _) = self.apply_notices(id, &mut file, now, None);
        let done = file.decide(now, finding, decision);
        // A refused answer writes nothing, unless a lost act was repaired.
        if done.is_ok() || !notice.is_empty() {
            self.write_check(id, &file)?;
            self.settle_notice(id, &notice);
        }
        done.map_err(|e| after_repair(e, !notice.is_empty()))?;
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
        let (notice, _) = self.apply_notices(id, &mut file, now, None);
        let done = file.confirm_unsure(now, r, confirmed, readings);
        // A refused confirmation writes nothing, unless a lost act was repaired.
        if done.is_ok() || !notice.is_empty() {
            self.write_check(id, &file)?;
            self.settle_notice(id, &notice);
        }
        done.map_err(|e| after_repair(e, !notice.is_empty()))?;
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
        let repair = !self.check_notices(id).is_empty();
        let mut file = match self.check_for_user(id)? {
            Some(f) => f,
            None if repair => CheckFile::default(),
            None => {
                return Err(CheckError::new(
                    "check_none",
                    "no check of this job is open; nothing was saved",
                ));
            }
        };
        let now = now_ms();
        // An expired check is over already: written as expired, best
        // effort (every read closes it again, fix-m1 BUG-1).
        let expired = file.expire(now);
        let (notice, _) = self.apply_notices(id, &mut file, now, None);
        if file.open.is_some() {
            file.end_by_user(now, false)?;
        } else if notice.is_empty() {
            if expired {
                let _ = self.write_check(id, &file);
                return Ok(self.check_status(id)?);
            }
            return Err(CheckError::new(
                "check_none",
                "no check of this job is open; nothing was saved",
            ));
        }
        // The user's End check never fails for its file (fix-m1 BUG-1):
        // a write that fails is kept in the lasting notice, which every
        // read applies, and said in the live status.
        let written = self.write_check(id, &file);
        let ok = written.is_ok();
        self.check_reset_or_notice(id, "ended", written);
        if ok {
            self.settle_notice(id, &notice);
        }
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
        let (notice, _) = self.apply_notices(id, &mut file, now, None);
        let done = file.allow_round(now);
        // A refused press writes nothing, unless a lost act was repaired.
        if done.is_ok() || !notice.is_empty() {
            self.write_check(id, &file)?;
            self.settle_notice(id, &notice);
        }
        done.map_err(|e| after_repair(e, !notice.is_empty()))?;
        Ok(self.check_status(id)?)
    }
}

/// The refusal `e` of a user's act; with `repaired`, the check file was
/// written all the same with the lost acts of the lasting notice applied,
/// so the detail no longer says that nothing was saved (fix-b2 ARCH-002).
fn after_repair(mut e: CheckError, repaired: bool) -> CheckError {
    if repaired {
        e.detail = e.detail.replace(
            "nothing was saved",
            "this act was not saved, but the check was brought up to date with the user's earlier act it had missed",
        );
    }
    e
}
