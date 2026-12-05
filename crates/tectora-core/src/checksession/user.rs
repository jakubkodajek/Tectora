//! The user's acts on a job's check (plan design 7, PR B): the answer to
//! a finding, the confirmation of an unsure reading, ending an open check
//! and allowing another fix round, as pure functions over a [`CheckFile`].
//! The store calls them under the job's lock from the app's commands; no
//! MCP tool reaches them (an AI never answers for the user).
//!
//! Also the lasting notice ([`Notice`]): when the check state could not be
//! updated after the user's Accept, Revert all or save, a small marker
//! beside the check file says so until the reset is applied.

use serde::{Deserialize, Serialize};

use super::*;
use crate::store::USER_ACTOR;

/// The user's acts a lasting notice can name (the words of the store's
/// `check_reset_or_notice`).
pub const NOTICE_ACTS: [&str; 3] = ["accepted", "reverted", "saved"];

/// Largest notice marker read, bytes; a larger one reads as none.
pub const MAX_NOTICE_FILE: u64 = 1024;

/// The check state could not be updated after the user's act `act`
/// (`accepted`, `reverted`, `saved`) at `at_ms`: the act went through,
/// the check stays as it was until the reset is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub act: String,
    pub at_ms: u64,
}

impl Notice {
    /// The marker's bytes as a notice: anything that is not a small JSON
    /// object with a known `act` reads as none. Never panics.
    pub fn from_bytes(bytes: &[u8]) -> Option<Notice> {
        if bytes.len() as u64 > MAX_NOTICE_FILE {
            return None;
        }
        let n: Notice = serde_json::from_slice(bytes).ok()?;
        NOTICE_ACTS.contains(&n.act.as_str()).then_some(n)
    }

    /// Whether a Revert all's reset was lost: End check applies it.
    pub fn revert_lost(&self) -> bool {
        self.act == "reverted"
    }
}

/// Refused `no_such_finding`.
fn no_such_finding(finding: u32) -> CheckError {
    CheckError::new(
        "no_such_finding",
        format!("the job's check has no finding {finding} the user can answer; nothing was saved"),
    )
}

impl CheckFile {
    /// The user's answer to finding `finding`: `Some` confirms or
    /// dismisses it, `None` takes the answer back. Refused
    /// `no_such_finding` for a finding the file does not have or one of an
    /// ended cycle (archived). No counter of the cycle changes.
    pub fn decide(
        &mut self,
        now: u64,
        finding: u32,
        decision: Option<DecisionKind>,
    ) -> Result<(), CheckError> {
        let f = self
            .findings
            .iter_mut()
            .find(|f| f.id == finding && !f.archived)
            .ok_or_else(|| no_such_finding(finding))?;
        f.decision = decision.map(|decision| Decision {
            decision,
            ts_ms: now,
        });
        Ok(())
    }

    /// The user confirms (`true`) the unsure reading `r` as it is now, or
    /// takes the confirmation back (`false`). One entry per reading id; the
    /// entry keeps what the reading was, so it never applies to another
    /// value (`UnsureView::confirmed`). The caller checks that `r` is an
    /// unsure reading of the job.
    pub fn confirm_unsure(&mut self, now: u64, r: &crate::model::Reading, confirmed: bool) {
        self.unsure_confirmed.retain(|u| u.reading != r.id);
        if confirmed {
            self.unsure_confirmed.push(UnsureConfirmed {
                reading: r.id,
                was: ReadingWas::of(r),
                ts_ms: now,
            });
        }
        self.trim();
    }

    /// The user's End check (call [`CheckFile::expire`] first): the open
    /// check is cancelled as the user's, its findings count as from an
    /// unfinished check, no counter changes. With `revert_lost` (the
    /// reset of a Revert all was lost, [`Notice::revert_lost`]) the Revert
    /// all's reset is applied instead: an open check is cancelled as the
    /// user's, every finding archived, the cycle starts again. Refused
    /// `check_none` when there is nothing to end.
    pub fn end_by_user(&mut self, now: u64, revert_lost: bool) -> Result<(), CheckError> {
        if revert_lost {
            self.on_revert_all(now);
            return Ok(());
        }
        self.cancel(now, USER_ACTOR, "").map(|_| ())
    }

    /// The user allows one more fix round of a handed-over cycle: AI
    /// writes and a new check are allowed again, and the next check with
    /// open findings hands the cycle over again. Refused `not_handed_over`
    /// when the cycle is not handed over (a second press adds nothing), and
    /// `fix_round_limit` at [`MAX_EXTRA_ROUNDS`]: the writer never writes a
    /// count the reader refuses; Accept, Revert all or the user's own save
    /// still end the cycle.
    pub fn allow_round(&mut self, now: u64) -> Result<(), CheckError> {
        if !self.cycle.handed_over {
            return Err(CheckError::new(
                "not_handed_over",
                "the job's fix rounds are not used up, so there is no round to allow; nothing was saved",
            ));
        }
        if self.cycle.extra_rounds >= MAX_EXTRA_ROUNDS {
            return Err(CheckError::new(
                "fix_round_limit",
                format!(
                    "the user has allowed the {MAX_EXTRA_ROUNDS} extra fix rounds a cycle may have; accept or revert the AI's changes, or save an own edit of the job, to start again; nothing was saved"
                ),
            ));
        }
        self.cycle.extra_rounds += 1;
        self.cycle.handed_over = false;
        self.push_event(now, USER_ACTOR, EventKind::RoundAllowed, None, "");
        self.trim();
        Ok(())
    }
}
