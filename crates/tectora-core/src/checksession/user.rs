//! The user's acts on a job's check (plan design 7, PR B): the answer to
//! a finding, the confirmation of an unsure reading, ending an open check
//! and allowing another fix round, as pure functions over a [`CheckFile`].
//! The store calls them under the job's lock from the app's commands; no
//! MCP tool reaches them (an AI never answers for the user).
//!
//! Also the lasting notice ([`Notice`]): when the check state could not be
//! updated after the user's Accept, Revert all or save, a small marker
//! beside the check file lists the lost acts until they are applied.

use serde::{Deserialize, Serialize};

use super::*;
use crate::store::USER_ACTOR;

/// The user's acts a lasting notice can name (the words of the store's
/// `check_reset_or_notice`): `ended` is the user's End check of an open
/// check whose file could not be written (fix-m1 BUG-1).
pub const NOTICE_ACTS: [&str; 4] = ["accepted", "reverted", "saved", "ended"];

/// Largest notice marker read, bytes; a larger one reads as none.
pub const MAX_NOTICE_FILE: u64 = 1024;

/// Most lost acts a notice marker lists (the writer keeps at most one per
/// act, [`Notice::with_lost`]); a longer list reads as none.
pub const MAX_NOTICES: usize = 8;

/// The check state could not be updated after the user's act `act`
/// (`accepted`, `reverted`, `saved`) at `at_ms`: the act went through,
/// the check stays as it was until the reset is applied. The marker keeps
/// a list of them (fix-b2 ARCH-001), applied oldest first.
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

    /// Whether a Revert all's reset was lost.
    pub fn revert_lost(&self) -> bool {
        self.act == "reverted"
    }

    /// Whether the user's End check was lost (fix-m1 BUG-1).
    pub fn ended(&self) -> bool {
        self.act == "ended"
    }

    /// How much the lost act resets: a Revert all more than an Accept, an
    /// Accept more than a save; an End check only ends the open check.
    fn width(&self) -> u8 {
        match self.act.as_str() {
            "reverted" => 3,
            "accepted" => 2,
            "saved" => 1,
            _ => 0,
        }
    }

    /// Whether this lost act, applied after `earlier`, leaves nothing of
    /// `earlier`'s effect to apply: it is not older and resets as much or
    /// more (a Revert all covers an Accept, an Accept a save; never the
    /// other way round, fix-b2 ARCH-001). A lost End check is covered
    /// only by a later End check or Revert all (both end the open check),
    /// and covers only an earlier End check.
    pub fn covers(&self, earlier: &Notice) -> bool {
        if self.at_ms < earlier.at_ms {
            return false;
        }
        match (self.ended(), earlier.ended()) {
            (_, true) => self.ended() || self.revert_lost(),
            (true, false) => false,
            _ => self.width() >= earlier.width(),
        }
    }

    /// The marker's bytes as the list of lost acts, oldest first: a JSON
    /// list of at most [`MAX_NOTICES`] notices, or one notice as the
    /// marker of fix-b1 wrote it. Anything else reads as none (empty).
    /// Never panics.
    pub fn list_from_bytes(bytes: &[u8]) -> Vec<Notice> {
        if bytes.len() as u64 > MAX_NOTICE_FILE {
            return Vec::new();
        }
        if let Some(n) = Notice::from_bytes(bytes) {
            return vec![n];
        }
        let Ok(mut list) = serde_json::from_slice::<Vec<Notice>>(bytes) else {
            return Vec::new();
        };
        if list.len() > MAX_NOTICES || list.iter().any(|n| !NOTICE_ACTS.contains(&n.act.as_str())) {
            return Vec::new();
        }
        list.sort_by_key(|n| n.at_ms);
        list
    }

    /// The list `list` with the newly lost act `n` added, oldest first:
    /// an entry a later one covers ([`Notice::covers`]) goes, every other
    /// stays with its own time. The result has at most one entry per act
    /// (at most 4 <= [`MAX_NOTICES`]).
    pub fn with_lost(list: &[Notice], n: Notice) -> Vec<Notice> {
        let mut all: Vec<Notice> = list.to_vec();
        all.push(n);
        all.sort_by_key(|n| n.at_ms);
        let kept: Vec<Notice> = all
            .iter()
            .enumerate()
            .filter(|(i, e)| !all[i + 1..].iter().any(|later| later.covers(e)))
            .map(|(_, e)| e.clone())
            .collect();
        kept
    }

    /// The notice the app and `get_check` show for a list: the lost act
    /// that resets the most, the latest of those.
    pub fn shown(list: &[Notice]) -> Option<Notice> {
        list.iter().max_by_key(|n| (n.width(), n.at_ms)).cloned()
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
    ///
    /// The file keeps at most [`MAX_READINGS`] confirmations: when full,
    /// the confirmations of readings `readings` (the job's now) no longer
    /// has as they were make room; with none of those, the confirmation is
    /// refused `unsure_limit`, never made by dropping another one
    /// (fix-b1 K9, BUG-206).
    pub fn confirm_unsure(
        &mut self,
        now: u64,
        r: &crate::model::Reading,
        confirmed: bool,
        readings: &[crate::model::Reading],
    ) -> Result<(), CheckError> {
        self.unsure_confirmed.retain(|u| u.reading != r.id);
        if confirmed {
            if self.unsure_confirmed.len() >= MAX_READINGS {
                self.unsure_confirmed
                    .retain(|u| readings.iter().any(|j| j.unsure && u.matches(j)));
            }
            if self.unsure_confirmed.len() >= MAX_READINGS {
                return Err(CheckError::new(
                    "unsure_limit",
                    format!(
                        "the job's check keeps at most {MAX_READINGS} confirmed values and all of them are in use; nothing was saved"
                    ),
                ));
            }
            self.unsure_confirmed.push(UnsureConfirmed::of(r, now));
        }
        self.trim();
        Ok(())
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

    /// Applies the user's act that a lasting notice `n` says was lost
    /// (decisions PR B 1, fix-b1 K1), before the user's next act on this
    /// file: only to what existed before `n.at_ms`, never to a finding
    /// found or a check started later. `accepted` archives the findings
    /// of then (not those of the check open then) and starts the cycle
    /// again at that time; `reverted` also archives the open check's and
    /// cancels a check open then; `saved` does what `accepted` does when
    /// the job was handed over then, and nothing otherwise. A cycle that
    /// started again since (Accept, Revert all, a pass) keeps its
    /// counters; the checks finished after the act count in the new
    /// cycle. `ended` cancels a check open then as the user's, at its
    /// time, and nothing else (fix-m1 BUG-1). True when the file changed.
    pub fn apply_lost(&mut self, n: &Notice, now: u64) -> bool {
        if self.open.is_none() && self.checks.is_empty() && self.findings.is_empty() {
            return false;
        }
        let at = n.at_ms.min(now);
        if n.ended() {
            let Some(started) = self
                .open
                .as_ref()
                .map(|o| o.started_ms)
                .filter(|s| *s <= at)
            else {
                return false;
            };
            self.close(
                at.max(started),
                CheckEnd::Cancelled,
                Some(USER_ACTOR),
                false,
                None,
            );
            // Its event at its own time among the others.
            if let Some(e) = self.events.pop() {
                let i = self
                    .events
                    .iter()
                    .rposition(|x| x.ts_ms <= e.ts_ms)
                    .map_or(0, |i| i + 1);
                self.events.insert(i, e);
            }
            self.trim();
            return true;
        }
        let restarted = self.cycle.since_ms >= at;
        let open_then = self
            .open
            .as_ref()
            .filter(|o| o.started_ms <= at)
            .map(|o| o.seq)
            .or_else(|| {
                self.checks
                    .iter()
                    .find(|c| c.check.started_ms <= at && c.ended_ms > at)
                    .map(|c| c.check.seq)
            });
        if matches!(n.act.as_str(), "reverted" | "accepted") {
            self.clear_doubted_pass();
            self.undo_unrestored = false;
        }
        let kind = match n.act.as_str() {
            "reverted" => {
                if self.open.as_ref().is_some_and(|o| o.started_ms <= at) {
                    self.close(now, CheckEnd::Cancelled, Some(USER_ACTOR), false, None);
                }
                for f in &mut self.findings {
                    if f.ts_ms <= at {
                        f.archived = true;
                    }
                }
                EventKind::RevertedAll
            }
            "accepted" | "saved" => {
                if n.act == "saved" && (restarted || !self.handed_over_at(at)) {
                    return false;
                }
                for f in &mut self.findings {
                    if f.ts_ms <= at && Some(f.check) != open_then {
                        f.archived = true;
                    }
                }
                if n.act == "saved" {
                    EventKind::UserEdited
                } else {
                    EventKind::Accepted
                }
            }
            _ => return false,
        };
        if !restarted {
            self.restart_cycle_at(at);
        }
        let i = self
            .events
            .iter()
            .rposition(|e| e.ts_ms <= at)
            .map_or(0, |i| i + 1);
        self.events.insert(
            i,
            CheckEvent {
                ts_ms: at,
                actor: line(USER_ACTOR, ACTOR),
                kind,
                check: None,
                summary: String::new(),
            },
        );
        self.trim();
        true
    }

    /// Whether the cycle was handed over at `at`: it is now and no check
    /// finished since (a handed-over cycle starts no check).
    fn handed_over_at(&self, at: u64) -> bool {
        self.cycle.handed_over
            && !self
                .checks
                .iter()
                .any(|c| c.end == CheckEnd::Finished && c.ended_ms > at)
    }

    /// A new cycle from `at`: the checks finished since with open
    /// findings count in it, and the rounds the user allowed since.
    fn restart_cycle_at(&mut self, at: u64) {
        let counted = self
            .checks
            .iter()
            .filter(|c| {
                c.end == CheckEnd::Finished
                    && c.ended_ms > at
                    && c.result
                        .as_ref()
                        .is_some_and(|r| !r.passed && !r.incomplete)
            })
            .count() as u32;
        let extra = (self
            .events
            .iter()
            .filter(|e| e.kind == EventKind::RoundAllowed && e.ts_ms > at)
            .count() as u32)
            .min(MAX_EXTRA_ROUNDS);
        self.cycle = Cycle {
            since_ms: at,
            extra_rounds: extra,
            ..Cycle::default()
        };
        self.cycle.checks_finished = counted.min(self.fix_rounds() + 1);
        self.cycle.handed_over = self.cycle.checks_finished > self.fix_rounds();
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
