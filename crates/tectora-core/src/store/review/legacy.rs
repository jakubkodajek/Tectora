//! The legacy log walk of the review (round 19), the fallback where no baseline is kept.

use super::*;

/// The review of a change log ([`review_of`]).
pub(in crate::store) struct Review {
    /// The first entry after the one that last settled the job: Revert
    /// all reverts from it.
    pub(in crate::store) start: usize,
    /// The AI steps the review lists, oldest first; empty when no review
    /// is open.
    steps: Vec<usize>,
}

impl Review {
    pub(in crate::store) fn open(&self) -> bool {
        !self.steps.is_empty()
    }
}

/// The review of `log` (oldest first) with the user's Accept up to
/// `accepted` (audit 2026-11-24 ARCH-1802, ERR-1801, HUNT-1803,
/// TEST-1801; owner decision 1 of round 19): by versions ([`versions`]),
/// not by which entries a revert names.
///
/// The user **settles** the job, and with it its version and every version
/// it was made from: by Accept (the newest entry at or before
/// `accepted`); by their own change, or a revert of an older Tectora
/// without `undid_from`; by their own revert that lands on a version
/// already settled (they took settled work out, or put it back); and
/// Tectora's own entries (a recalculated stored result, also a received
/// one) settle it. An AI's entry never settles anything, nor does the
/// user's put-back of the offer's figures.
///
/// `start` is the entry after the last one that settled the job, the
/// **baseline** the version before `start`. A review is open exactly when
/// the job's version is not the baseline because of the AI. Its steps are
/// for display: the AI's changes in the job's version that are in neither
/// the baseline nor any settled version; the newest AI revert from
/// `start` on when settled work was taken out or put back; else the
/// newest AI entry from `start` on. Nothing to list, no review: the job
/// then differs from the baseline by the user's own steps only. One
/// forward walk and two chains: linear in the log.
pub(in crate::store) fn review_of(log: &[ActivityEntry], accepted: u64) -> Review {
    let n = log.len();
    let ranges = revert_ranges(log);
    let ver = versions(log, &ranges);
    let before = |i: usize| if i == 0 { ORIGIN } else { ver[i - 1] };
    let mut settled = vec![false; n];
    let last_accepted = log.iter().rposition(|e| e.ts_ms <= accepted);
    let mut start = 0;
    for (k, e) in log.iter().enumerate() {
        work(1);
        // This user's own entry; the sender's of a received job settles
        // nothing (it is below the import's Accept anyway).
        let user = e.actor == USER_ACTOR && !e.user_restore();
        let settles = last_accepted == Some(k)
            || e.actor == ENGINE_ACTOR
            || e.actor == RECEIVED_ENGINE_ACTOR
            || (user && (e.undid_from.is_none() || ver[k] == ORIGIN || settled[ver[k]]));
        if settles {
            mark_chain(&ver, ver[k], &mut settled);
        }
        if settles || last_accepted.is_some_and(|a| k <= a) {
            start = k + 1;
        }
    }
    let (now, base) = (before(n), before(start));
    let mut steps = Vec::new();
    if now != base {
        let (mut in_now, mut in_base) = (vec![false; n], vec![false; n]);
        mark_chain(&ver, now, &mut in_now);
        mark_chain(&ver, base, &mut in_base);
        let ai = |i: usize| !RESERVED_ACTORS.contains(&log[i].actor.as_str());
        let mut changed_settled = false;
        for i in 0..n {
            work(1);
            if in_now[i] && !in_base[i] {
                if settled[i] {
                    changed_settled = true;
                } else if ai(i) {
                    steps.push(i);
                }
            } else if in_base[i] && !in_now[i] {
                changed_settled = true;
            }
        }
        if changed_settled && let Some(r) = (start..n).rev().find(|&i| ai(i) && ranges[i].is_some())
        {
            steps.push(r);
        }
        if steps.is_empty()
            && let Some(i) = (start..n).rev().find(|&i| ai(i))
        {
            steps.push(i);
        }
        steps.sort_unstable();
        steps.dedup();
    }
    Review { start, steps }
}
