//! Reverting changes from the change log, and the sentences a revert writes.

use super::*;

mod chain;
pub(super) use chain::*;

/// What [`Store::revert_to_counted`] did: the job as it is now and how
/// many recorded changes were undone (audit 2026-11-23 HUNT-1401,
/// TEST-1402). Both are 0 when the revert wrote nothing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RevertedChanges {
    pub project: Project,
    /// The undone entries that are changes, not reverts themselves (a
    /// revert in the range is bookkeeping: what it undid is counted
    /// once), at least 1: the number in the history line.
    pub undone: usize,
    /// The undone entries an AI client wrote (an actor outside
    /// [`RESERVED_ACTORS`]), the review banner's own rule: the app
    /// compares it with the AI steps it showed.
    pub undone_ai: usize,
    /// The job file could not be read (another program damaged it, or
    /// nested it too deep to open) and the revert wrote over it: the app
    /// says the other program's file was replaced (audit 2026-11-23
    /// ERR-1502).
    pub repaired: bool,
    /// The revert entry just logged, `None` when nothing was written: the
    /// app's Undo of the revert takes exactly this one back
    /// ([`Store::take_back_revert`], audit 2026-11-24 UX-1601).
    pub entry_ts_ms: Option<u64>,
}

/// Summary prefixes of the change-log entries a revert writes; the app
/// reads them to show the sentence in the user's language.
pub const REVERTED_PREFIX: &str = "Reverted: ";
/// How the summary of a revert begins that only put one change back (a
/// take-back of a revert, [`revert_summary`]); `Put back n changes since: `
/// for several, `Reverted n and put back m changes since: ` for both. The
/// app reads them (`live.svelte.ts`).
pub const PUT_BACK_PREFIX: &str = "Put back: ";
/// What follows a revert's sentence when the AI gave a reason: the entry
/// reads `Reverted: <summary> (reason: <reason>)` (the app's
/// `live.svelte.ts` splits it there).
pub const REVERT_REASON_OPEN: &str = " (reason: ";

/// How many log entries before it a revert entry undid: 1 for
/// `Reverted: …`, n for `Reverted n changes since: …`, 0 for a change.
pub(super) fn reverted_count(summary: &str) -> usize {
    if summary.starts_with(REVERTED_PREFIX) {
        return 1;
    }
    summary
        .strip_prefix("Reverted ")
        .and_then(|r| r.split_once(" changes since: "))
        .and_then(|(n, _)| n.parse().ok())
        .unwrap_or(0)
}

/// The entries a revert from `from[0]` on undoes, oldest first: the user's
/// "offer result restored" stays when other changes are undone, it is
/// undone only when asked for by itself. One rule for the revert and for
/// the count it reports (audit 2026-11-23 HUNT-1301).
pub(super) fn reverted_entries(from: &[ActivityEntry]) -> impl Iterator<Item = &ActivityEntry> {
    from.iter()
        .enumerate()
        .filter(|(k, e)| *k == 0 || !e.user_restore())
        .map(|(_, e)| e)
}

/// The summary of a revert or a put-back: the core's sentence `what`,
/// with the AI's reason at its end when there is one, and that reason
/// ([`ActivityEntry::reason`]).
///
/// The whole summary is at most [`MAX_SUMMARY_CHARS`] characters and
/// always ends with ` (reason: <reason>)`: the quoted change is cut to
/// make room, never the reason, which is cut only past what leaves
/// [`MIN_WHAT_CHARS`] for the core's sentence (audit 2026-11-23
/// HUNT-1002, ERR-1003: the log's cap cut the reason off the line).
///
/// `what (reason: …)` when a reason is given, else `what`: the sentence
/// the core wrote stays first, so the app recognises and translates it.
///
/// [`MAX_SUMMARY_CHARS`]: crate::edit::MAX_SUMMARY_CHARS
pub(super) fn with_reason(reason: Option<&str>, what: String) -> (String, Option<String>) {
    use crate::edit::{MAX_SUMMARY_CHARS, capped};
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => {
            // " (reason: " and ")".
            let frame = REVERT_REASON_OPEN.chars().count() + 1;
            let r = capped(r, MAX_SUMMARY_CHARS - frame - MIN_WHAT_CHARS);
            let what = capped(&what, MAX_SUMMARY_CHARS - frame - r.chars().count());
            (format!("{what}{REVERT_REASON_OPEN}{r})"), Some(r))
        }
        None => (what, None),
    }
}

/// The stored sentence of a revert of a revert, from what it did
/// ([`revert_effect`]: `out` taken out, `back` put back), quoting the
/// oldest change it touched: `Reverted: s` / `Reverted n changes since: s`
/// when it only took changes out, `Put back: s` / `Put back n changes
/// since: s` when it only put them back, `Reverted n and put back m
/// changes since: s` when both. `None` when it did neither (the caller
/// keeps its own sentence). So a chain of Undo and Redo never reads
/// `Reverted: Reverted: …` (audit 2026-11-24 ERR-1703, design C).
fn revert_summary(log: &[ActivityEntry], out: &[usize], back: &[usize]) -> Option<String> {
    let first = out.iter().chain(back).min()?;
    let s = &log[*first].summary;
    Some(match (out.len(), back.len()) {
        (1, 0) => format!("{REVERTED_PREFIX}{s}"),
        (n, 0) => format!("Reverted {n} changes since: {s}"),
        (0, 1) => format!("{PUT_BACK_PREFIX}{s}"),
        (0, m) => format!("Put back {m} changes since: {s}"),
        (n, m) => format!("Reverted {n} and put back {m} changes since: {s}"),
    })
}

/// Characters of a revert's or put-back's own sentence that an AI's long
/// reason leaves ([`with_reason`]).
const MIN_WHAT_CHARS: usize = 120;

impl Store {
    /// Undoes the latest recorded change, keeping later unlogged edits.
    /// `reason` (an AI client's summary) is logged after what was reverted
    /// ([`REVERT_REASON_OPEN`]).
    pub fn revert_last(
        &self,
        id: &str,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<Project, StoreError> {
        self.revert_last_expecting(id, actor, reason, None)
    }

    /// [`Store::revert_last`] of the change the caller saw as the latest,
    /// the one logged at `expect_ts_ms`: when another change is the latest
    /// by now (an AI saved meanwhile) nothing is undone and the error is
    /// [`StoreError::RevertStale`], so a Revert button never undoes another
    /// entry than the one it was drawn on (audit 2026-11-22 ERR-801).
    pub fn revert_last_expecting(
        &self,
        id: &str,
        actor: &str,
        reason: Option<&str>,
        expect_ts_ms: Option<u64>,
    ) -> Result<Project, StoreError> {
        self.revert_last_reported(id, actor, reason, expect_ts_ms)
            .map(|r| r.project)
    }

    /// [`Store::revert_last_expecting`] with the answer of Revert all,
    /// [`RevertedChanges`]: `undone` and `undone_ai` are 1 or 0 (the one
    /// change, and whether an AI wrote it), `repaired` whether a file
    /// another program made unreadable was written over (audit 2026-11-23
    /// ERR-1502). The app's command and the MCP tool use it.
    pub fn revert_last_reported(
        &self,
        id: &str,
        actor: &str,
        reason: Option<&str>,
        expect_ts_ms: Option<u64>,
    ) -> Result<RevertedChanges, StoreError> {
        // The log is read, the expected entry checked, the file merged and
        // written under one hold of the job's lock: an AI save waiting for
        // the lock lands before (the press is stale) or after the revert,
        // never between the check and the write (audit 2026-11-23
        // ERR-1002: the older change was undone under the AI's newer one,
        // which then skipped the review).
        if !self.has_job_or_log(id)? {
            return Err(StoreError::NothingToRevert(id.to_string()));
        }
        let _lock = self.lock_briefly(id)?;
        let log = self.activity(id);
        let pos = latest_undone(&log).ok_or_else(|| StoreError::NothingToRevert(id.to_string()))?;
        if expect_ts_ms.is_some_and(|ts| ts != log[pos].ts_ms) {
            return Err(StoreError::RevertStale {
                id: id.to_string(),
                detail: "another change is the latest one by now".into(),
            });
        }
        // Reverting from `pos` also undoes the reverts logged after it, so
        // the job ends as it was before that change.
        let summary = with_reason(reason, format!("{REVERTED_PREFIX}{}", log[pos].summary));
        let ai = !RESERVED_ACTORS.contains(&log[pos].actor.as_str());
        self.revert_locked(id, &log, pos, actor, summary)
            .map(|(project, entry, repaired)| RevertedChanges {
                project,
                undone: usize::from(entry.is_some()),
                undone_ai: usize::from(entry.is_some() && ai),
                repaired,
                entry_ts_ms: entry,
            })
    }

    /// Restores the version from before the change recorded at `ts_ms`,
    /// undoing it and every later change in one step.
    pub fn revert_to(
        &self,
        id: &str,
        ts_ms: u64,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<Project, StoreError> {
        self.revert_to_counted(id, ts_ms, actor, reason)
            .map(|r| r.project)
    }

    /// [`Store::revert_to`] that also says how many recorded changes it
    /// undid, counted under the job's lock: the app tells the user about
    /// AI changes that came in while Revert all was asked (audit
    /// 2026-11-23 ERR-1002).
    pub fn revert_to_counted(
        &self,
        id: &str,
        ts_ms: u64,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<RevertedChanges, StoreError> {
        self.revert_to_counted_seen(id, ts_ms, None, actor, reason)
    }

    /// [`Store::revert_to_counted`] by a caller that names the newest entry
    /// whose effect it has applied, `seen_ts` (the editor's Undo over an
    /// AI's outside save): when the log ends at another entry by now (an
    /// AI saved during the press) nothing is undone and the error is
    /// [`StoreError::RevertStale`], so a key press never reverts a change
    /// the user has not seen (audit 2026-11-24 ERR-1704, design B). `None`
    /// is the banner's Revert all, whose "and N more" counts such changes
    /// (round 13).
    pub fn revert_to_counted_seen(
        &self,
        id: &str,
        ts_ms: u64,
        seen_ts: Option<u64>,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<RevertedChanges, StoreError> {
        // As in `revert_last_expecting`: one hold of the lock.
        if !self.has_job_or_log(id)? {
            return Err(StoreError::NoSuchChange {
                id: id.to_string(),
                ts_ms,
            });
        }
        let _lock = self.lock_briefly(id)?;
        let log = self.activity(id);
        // From the review's start (`since_ts_ms`, the banner's Revert all
        // and an AI's revert of its whole review): the review's baseline is
        // written, also when the log no longer holds that entry (ADR 0007).
        // An AI's new job keeps its creation and is reverted from its first
        // step, as before.
        if seen_ts.is_none() {
            let read = self.load_with_digest(id).ok();
            if let Some(b) = self.review_baseline_at(
                id,
                &log,
                read.as_ref().map(|(p, _)| p),
                read.as_ref().map(|(_, d)| d.as_str()),
            ) && b.since_ts_ms == ts_ms
                && !b.created
            {
                return self.revert_to_baseline(id, &log, &b, actor, reason);
            }
        }
        let pos =
            log.iter()
                .rposition(|e| e.ts_ms == ts_ms)
                .ok_or_else(|| StoreError::NoSuchChange {
                    id: id.to_string(),
                    ts_ms,
                })?;
        if seen_ts.is_some_and(|seen| log.last().is_none_or(|e| e.ts_ms != seen)) {
            return Err(StoreError::RevertStale {
                id: id.to_string(),
                detail: "the job has a change the editor has not shown yet".into(),
            });
        }
        // What `revert_locked` undoes, by its own rule: the user's put-back
        // of the offer's figures after `pos` stays and is not counted
        // (audit 2026-11-23 HUNT-1301). The history line counts the
        // changes undone, the app's notice the AI's entries undone: a
        // user's revert written by a second Tectora on the same folder is
        // neither a change nor an AI step (HUNT-1401).
        let undo: Vec<&ActivityEntry> = reverted_entries(&log[pos..]).collect();
        let undone = undo
            .iter()
            .filter(|e| e.undid_from.is_none())
            .count()
            .max(1);
        // The AI's changes this takes out of the job's version: in the
        // version now, not in the one it goes back to ([`versions`]). An AI
        // step a revert already undid, an AI's own revert and the AI's
        // creation of the job are not counted (audit 2026-11-24 ERR-1601).
        let undone_ai = ai_changes_taken_out(&log, pos);
        let summary = if undone == 1 {
            format!("{REVERTED_PREFIX}{}", log[pos].summary)
        } else {
            format!("Reverted {undone} changes since: {}", log[pos].summary)
        };
        let (project, entry, repaired) =
            self.revert_locked(id, &log, pos, actor, with_reason(reason, summary))?;
        // Nothing written, nothing undone (arch to-check 60).
        let (undone, undone_ai) = if entry.is_some() {
            (undone, undone_ai)
        } else {
            (0, 0)
        };
        Ok(RevertedChanges {
            project,
            undone,
            undone_ai,
            repaired,
            entry_ts_ms: entry,
        })
    }

    /// Takes back the revert logged at `revert_ts`: the app's Undo (and
    /// Redo) of a review's Revert, so that whatever puts AI work back into
    /// the job, or takes it out again, is a logged revert and the review
    /// reads it (audit 2026-11-24 UX-1601, design A2). The entry must be a
    /// revert, and the log must end at `seen_ts`, the newest entry whose
    /// effect the caller has applied (audit 2026-11-24 ARCH-1703, design
    /// B: Undo and Redo are last in, first out, so a revert from an older
    /// entry covers the steps undone after it); else
    /// [`StoreError::RevertStale`] and nothing is written; then it is
    /// [`Store::revert_to_counted`] from it under the same hold of the
    /// lock (its merge, conflict and limits rules), and the new entry
    /// records `undid_from = revert_ts`, so the changes the first revert
    /// undid stand again and an AI's wait for review again. MCP has the
    /// same as `revert_to` with the revert's `ts_ms`.
    pub fn take_back_revert(
        &self,
        id: &str,
        revert_ts: u64,
        seen_ts: u64,
        actor: &str,
    ) -> Result<RevertedChanges, StoreError> {
        let stale = |detail: &str| StoreError::RevertStale {
            id: id.to_string(),
            detail: detail.into(),
        };
        if !self.has_job_or_log(id)? {
            return Err(stale("the job has no such revert"));
        }
        let _lock = self.lock_briefly(id)?;
        let log = self.activity(id);
        if log.last().is_none_or(|e| e.ts_ms != seen_ts) {
            return Err(stale("another change is the latest one by now"));
        }
        let pos = log
            .iter()
            .rposition(|e| e.ts_ms == revert_ts)
            .filter(|&i| is_revert_entry(&log[i]))
            .ok_or_else(|| stale("the job has no such revert"))?;
        let last = &log[pos];
        let summary = format!("{REVERTED_PREFIX}{}", last.summary);
        let (project, entry, repaired) =
            self.revert_locked(id, &log, pos, actor, with_reason(None, summary))?;
        // The user's Undo of a Revert all brings its findings back, best
        // effort (fix-m1 BUG-5).
        if entry.is_some() && RESERVED_ACTORS.contains(&actor) {
            self.check_on_take_back(id, revert_ts);
        }
        let undone = usize::from(entry.is_some());
        Ok(RevertedChanges {
            project,
            undone,
            undone_ai: 0,
            repaired,
            entry_ts_ms: entry,
        })
    }

    /// Whether the job file or its change log is there: a revert of a job
    /// that has neither makes no lock file for it (as `mark_reviewed`,
    /// HUNT-905).
    pub(super) fn has_job_or_log(&self, id: &str) -> Result<bool, StoreError> {
        Ok(fs::symlink_metadata(self.path(id)?).is_ok()
            || fs::symlink_metadata(self.activity_path(id)?).is_ok())
    }

    /// Undoes `log[pos..]`, latest first: the inverse of each change is
    /// merged onto the current file with the version it saved as the base.
    /// The app autosaves the user's own edits without a log entry, so the
    /// file can be newer than the last entry's result, and an edit can lie
    /// between two entries; such edits are kept (ERR-001). Refuses, with
    /// nothing written, when one of them touches a value a reverted change
    /// set. The caller holds the job's lock and read `log` under it, so the
    /// file read here is the one written over (no second try with a log
    /// that may be stale, ERR-1002). Returns the job, whether the revert
    /// wrote it (nothing is written when it ends as it was) and whether
    /// that write replaced a file that could not be read (ERR-1502).
    fn revert_locked(
        &self,
        id: &str,
        log: &[ActivityEntry],
        pos: usize,
        actor: &str,
        (summary, reason): (String, Option<String>),
    ) -> Result<(Project, Option<u64>, bool), StoreError> {
        let mut wrote = None;
        // Why the file was not read, when it could not be: a damaged one
        // (or one nested too deep to open) is said to be replaced, and an
        // earlier version outside the limits does not call it fine.
        let mut damaged = false;
        let current = match self.load(id) {
            Ok(p) => Some(p),
            // A file newer than this Tectora is neither read nor written.
            Err(e @ StoreError::NewerFormat { .. }) => return Err(e),
            // A damaged file: the version before the change is restored.
            Err(e) => {
                damaged = matches!(
                    e,
                    StoreError::Unreadable { .. } | StoreError::TooMany { .. }
                );
                None
            }
        };
        let before = current.clone();
        let target = baseline::undo_onto(id, log, pos, current)?;
        // The log is a file like the job: a version outside the limits is
        // not written back into the job (HUNTIO-004).
        target.check_limits().map_err(|detail| {
            let id = id.to_string();
            if damaged {
                StoreError::RevertOutOfLimitsDamaged { id, detail }
            } else {
                StoreError::RevertOutOfLimits { id, detail }
            }
        })?;
        // What this revert does to the job's version ([`versions`]): one
        // that moves it is logged even when the file already is as before
        // (the user typed the old value back, an AI set and reset it), so
        // the review reads it and Revert all always ends the review. Only a
        // revert that changes neither the file nor the version writes
        // nothing (audit 2026-11-24 ERR-1701, design D; round 19 design A).
        if before.as_ref() != Some(&target) || moves_version(log, pos) {
            // A revert of a revert says what it did to the changes and
            // quotes a change, never the other revert's own words (audit
            // 2026-11-24 ERR-1703, design C).
            let summary = if is_revert_entry(&log[pos]) {
                let (out, back) = revert_effect(log, pos, log.len(), true);
                revert_summary(log, &out, &back)
                    .map_or(summary, |s| with_reason(reason.as_deref(), s).0)
            } else {
                summary
            };
            // R8: the user's revert that puts back an AI change which did
            // not stand at the last Accept opens a review (ADR 0007).
            if actor == USER_ACTOR
                && let Some(job) = before.as_ref()
            {
                self.baseline_on_put_back(id, log, pos, job);
            }
            wrote = Some(self.log_and_write(
                id,
                before,
                &target,
                actor,
                &summary,
                reason,
                Some(log[pos].ts_ms),
                None,
                None,
            )?);
        }
        self.pin_restored(id, &log[pos..], &target);
        Ok((target, wrote, wrote.is_some() && damaged))
    }

    /// After a revert of `undone` gave `target`: when that put an offer's
    /// own result back in place of the engine's recalculation, the result
    /// stays for good, as after [`Store::restore_offer_result`] (best
    /// effort, like every origin).
    pub(super) fn pin_restored(&self, id: &str, undone: &[ActivityEntry], target: &Project) {
        let Some(stored) = &target.result_snapshot else {
            return;
        };
        let was_offer = undone
            .iter()
            .filter_map(refresh_figures)
            .any(|f| f.offer_ms == stored.taken_ms);
        if !was_offer {
            return;
        }
        if let Some(mut origin) = self.result_origin(id, stored.taken_ms)
            && !origin.pinned
        {
            origin.pinned = true;
            let _ = self.write_result_origin(id, &origin);
        }
    }
}
