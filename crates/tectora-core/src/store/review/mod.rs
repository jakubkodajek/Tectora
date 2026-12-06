//! The review of AI changes: Accept marks, the pending review and its status.

use super::*;

mod legacy;
pub(super) use legacy::*;

/// The newest change of `log` (oldest first) when an AI client made it,
/// one rule for "changed by AI" everywhere (audit 2026-11-22 UX-806).
/// Tectora's own entries (a recalculated stored result, also one received
/// with a bundle) and "offer result restored" entries say nothing about
/// who changed the design and are stepped over: merely opening an offer
/// must not take it out of the AI list. So are reverts and what a
/// standing revert undid ([`undone_by`]): the newest change that stands
/// counts, so the user's revert of one AI step leaves the job in the AI
/// list while the other steps stand, and Revert all takes it out (audit
/// 2026-11-24 UX-1602, design A5).
pub fn changed_by_ai(log: &[ActivityEntry]) -> Option<&ActivityEntry> {
    let by = undone_by(log, &revert_ranges(log));
    log.iter()
        .enumerate()
        .rev()
        .find(|&(i, e)| {
            by[i].is_none()
                && !is_revert_entry(e)
                && e.actor != ENGINE_ACTOR
                && e.actor != RECEIVED_ENGINE_ACTOR
                && e.restores.is_none()
        })
        .map(|(_, e)| e)
        .filter(|e| !RESERVED_ACTORS.contains(&e.actor.as_str()))
}

/// How far the user has reviewed a project's AI changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReviewMark {
    /// Every change recorded at or before this time is accepted.
    pub accepted_ms: u64,
}

/// AI changes the user has not reviewed yet: the job's version differs
/// from the one the user last settled (Accept, their own change or revert)
/// because of what an AI did ([`Store::pending_review`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingReview {
    /// Where Revert all starts: the first entry after the one that settled
    /// the job, which may be an entry that is not a listed step (an AI's
    /// own revert); reverting from it lands on the settled version.
    pub since_ts_ms: u64,
    /// Number of listed steps.
    pub count: usize,
    /// Who made them (the MCP client names), oldest first, without repeats.
    pub actors: Vec<String>,
    /// The project before `since_ts_ms`, the settled version (`None` when
    /// an agent created it).
    pub before: Option<Project>,
    /// The times of the steps the banner lists, oldest first: the AI's
    /// changes in the job that the settled version does not have, or the
    /// AI's revert that took settled work out or put it back (audit
    /// 2026-11-23 UX-1501; round 19 design A).
    #[serde(default)]
    pub steps: Vec<u64>,
    /// The listed steps stand in the job. False when none does and the
    /// job still differs from `before` (the AI's steps were reverted one by
    /// one and something else is left, R10): the steps are history then,
    /// and the review's change is only `before` against the job (audit
    /// 2026-11-24 UX-2001).
    #[serde(default = "yes")]
    pub steps_stand: bool,
}

fn yes() -> bool {
    true
}

/// A pending review with what it does to the figures, for the app and the
/// agents (`get_history`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewStatus {
    #[serde(flatten)]
    pub pending: PendingReview,
    /// Time up to which the user accepted earlier changes (0: never).
    pub accepted_ms: u64,
    /// Figures before the pending changes against now; `None` when one of
    /// the two versions cannot be calculated.
    pub differences: Option<Vec<crate::snapshot::Difference>>,
    /// A digest of `before` (the baseline): it moves with the user's own
    /// edits (R3, R10) while `since_ts_ms` and `count` stay, so the
    /// editor's drawing of the roof before the changes knows to calculate
    /// it again (audit 2026-11-24 ARCH-2004). Empty for an AI's new job.
    #[serde(default)]
    pub before_rev: String,
    /// What differs between the baseline (the job as the user last settled
    /// it; for an AI's new job the job as created) and the job now: the
    /// banner's change line and the plan's marks, the same pair as
    /// `differences` (owner decision 4 of round 21, UX-2001). Each step's
    /// own change stays in its log entry (the AI tab).
    #[serde(default)]
    pub changes: Vec<Change>,
}

/// Whether the revert logged at `ts_ms` in `log` only put changes back
/// (its stored sentence, [`revert_summary`], is `Put back: …`): the live
/// status then says so, not "reverted" (audit 2026-11-24 UX-1903).
pub fn only_put_back(log: &[ActivityEntry], ts_ms: Option<u64>) -> bool {
    ts_ms
        .and_then(|ts| log.iter().rfind(|e| e.ts_ms == ts))
        .is_some_and(|e| {
            e.undid_from.is_some()
                && (e.summary.starts_with(PUT_BACK_PREFIX) || e.summary.starts_with("Put back "))
        })
}

impl Store {
    pub(super) fn review_path(&self, id: &str) -> Result<PathBuf, StoreError> {
        self.path(id)?;
        Ok(self.activity_dir().join(format!("{id}.review.json")))
    }

    /// Time up to which the user accepted the changes of project `id`
    /// (0 when nothing was accepted yet).
    pub fn reviewed_at(&self, id: &str) -> u64 {
        self.review_path(id)
            .ok()
            .and_then(|p| read_regular(&p, MAX_SMALL_FILE).ok())
            .and_then(|t| serde_json::from_slice::<ReviewMark>(&t).ok())
            .map_or(0, |m| m.accepted_ms)
    }

    /// Accepts every change recorded at or before `ts_ms`. Never moves the
    /// mark back, so a late call from a second window cannot reopen a review.
    ///
    /// A job that is not there (deleted meanwhile, or never) is refused
    /// with [`StoreError::NotFound`] and gets no mark: a leftover mark made
    /// the next job of that name, and the job restored from the trash,
    /// take another id (audit 2026-11-23 HUNT-905). Looked at before the
    /// job's lock is taken, so no lock file is made for it, and again under
    /// the lock, which a delete holds.
    pub fn mark_reviewed(&self, id: &str, ts_ms: u64) -> Result<u64, StoreError> {
        let path = self.review_path(id)?;
        let job = self.path(id)?;
        let there = || {
            fs::symlink_metadata(&job)
                .map(|_| ())
                .map_err(|_| StoreError::NotFound(id.to_string()))
        };
        there()?;
        // Pressed in the review banner: waits only briefly, then `busy`
        // and the banner stays (audit 2026-11-23 ARCH-1001).
        let _lock = self.lock_briefly(id)?;
        there()?;
        let accepted_ms = self.reviewed_at(id).max(ts_ms);
        let io = |e| StoreError::io(Some(id), e);
        own_folder(&self.activity_dir()).map_err(io)?;
        let text = serde_json::to_string(&ReviewMark { accepted_ms }).map_err(|e| io(e.into()))?;
        write_atomic(&path, &text).map_err(io)?;
        // R9: the review's baseline goes (ADR 0007).
        self.baseline_on_accept(id, accepted_ms);
        // The check cycle starts again (ADR 0011), after the Accept is
        // done (a failed mark never ends a hand-over) and best effort: the
        // check file never fails the user's Accept (ARCH-002, ARCH-003).
        self.check_reset_or_notice(id, "accepted", self.check_on_accept(id));
        Ok(accepted_ms)
    }

    /// Indices of the AI steps of `log` the review lists, oldest first, for
    /// the job `now` ([`baseline::steps_of`], display only); empty when no
    /// review is open.
    pub(super) fn pending_steps(
        &self,
        id: &str,
        log: &[ActivityEntry],
        now: &Project,
        file: Option<&str>,
    ) -> Vec<usize> {
        match self.review_baseline_at(id, log, Some(now), file) {
            Some(b) if baseline::is_open(&b, Some(now)) => baseline::steps_of(log, &b),
            _ => Vec::new(),
        }
    }

    /// The agents' changes to `id` that wait for the user's review: open
    /// exactly while the job differs from its baseline, the job as the user
    /// last settled it (ADR 0007), or the AI's creation of the job waits.
    /// `since_ts_ms` is where Revert all ([`Store::revert_review`]) is
    /// logged from, the AI's first entry after the job was settled, which
    /// the log may no longer hold; `before` is the baseline (`None` for an
    /// AI's new job); `steps` are for display. `None` when no review is
    /// open.
    pub fn pending_review(&self, id: &str) -> Option<PendingReview> {
        let (b, _, log) = self.open_review(id)?;
        Some(Self::pending_of(b, &log))
    }

    /// The [`PendingReview`] of the open review of baseline `b`.
    fn pending_of(b: baseline::Baseline, log: &[ActivityEntry]) -> PendingReview {
        let steps = baseline::steps_of(log, &b);
        let steps_stand = baseline::steps_stand(log, &b, &steps);
        let mut actors: Vec<String> = Vec::new();
        for &i in &steps {
            if !actors.contains(&log[i].actor) {
                actors.push(log[i].actor.clone());
            }
        }
        PendingReview {
            since_ts_ms: b.since_ts_ms,
            count: steps.len(),
            actors,
            before: (!b.created).then_some(b.project),
            steps: steps.iter().map(|&i| log[i].ts_ms).collect(),
            steps_stand,
        }
    }

    /// The pending review of `id` with its effect on the figures, or `None`
    /// when every change is reviewed.
    pub fn review_status(&self, id: &str) -> Result<Option<ReviewStatus>, StoreError> {
        let Some((b, now, log)) = self.open_review(id) else {
            return Ok(None);
        };
        let current = match now {
            Some(p) => p,
            None => self.load(id)?,
        };
        let changes = diff(&b.project, &current);
        let pending = Self::pending_of(b, &log);
        Ok(Some(ReviewStatus {
            changes,
            differences: crate::snapshot::change_in_figures(pending.before.as_ref(), &current),
            accepted_ms: self.reviewed_at(id),
            before_rev: pending
                .before
                .as_ref()
                .and_then(|p| p.to_json().ok())
                .map(|j| baseline::job_digest(j.as_bytes()))
                .unwrap_or_default(),
            pending,
        }))
    }
}
