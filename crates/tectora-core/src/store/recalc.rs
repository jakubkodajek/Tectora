//! The stored result's recalculation by a newer engine and putting the offer's figures back.

use super::*;

/// What a job's stored result was taken from
/// (`.activity/<id>.result.json`), written when a save brings a newer
/// stored result: its time, the design's fingerprint then
/// ([`crate::snapshot::input_digest`]) and the last engine version that
/// checked it. A stored result is recalculated only while the design is
/// the one it was taken from, so an offer whose design was edited later
/// keeps its figures and shows the difference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct ResultOrigin {
    pub(super) taken_ms: u64,
    pub(super) input: String,
    pub(super) checked: String,
    /// The result is the engine's recalculation of an offer's result:
    /// which change-log entry wrote it. Only a result with this record is
    /// shown as recalculated and offers the way back, so an entry that
    /// came with a bundle never is (audit 2026-11-22 ARCH-802): the file
    /// is local and not part of a bundle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) refreshed: Option<RefreshedFrom>,
    /// The offer's own result, put back by the user or an AI after a
    /// recalculation: no later engine recalculates it again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) pinned: bool,
}

/// Where a recalculated stored result came from (see [`ResultOrigin`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct RefreshedFrom {
    /// The engine's change-log entry of the recalculation.
    pub(super) entry_ts_ms: u64,
    /// `taken_ms` of the offer's result it replaced.
    pub(super) offer_taken_ms: u64,
    /// The engine version of the offer's result.
    from: String,
    /// The offer's result the recalculation replaced, and the result it
    /// wrote: the put-back and the card's "recalculated" line read them
    /// here, so they outlive the change-log entry, which is trimmed after
    /// [`ACTIVITY_KEEP`] later changes (audit 2026-11-23 HUNT-902).
    /// `None` in records written by round-9 builds: those read the entry
    /// while it is in the log, and the next logged save copies them here
    /// ([`Store::keep_offer_figures`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) offer: Option<crate::snapshot::ResultSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) result: Option<crate::snapshot::ResultSnapshot>,
}

/// What [`Store::refresh_entry`] did: the engine's change-log entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefreshedEntry {
    pub entry_ts_ms: u64,
    pub summary: String,
}

/// What the engine's recalculation of a stored result changed: the
/// offer's date and engine and each figure old -> new.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefreshFigures {
    /// When the offer's result was stored.
    pub offer_ms: u64,
    pub from: String,
    pub to: String,
    pub differences: Vec<crate::snapshot::Difference>,
}

/// [`RefreshFigures`] of the change-log entry `e` from its two versions
/// ([`crate::snapshot::compare`]); `None` for every entry that is not the
/// engine's recalculation. History only: whether the job's stored result
/// still is that recalculation is [`Store::recalculation`].
pub fn refresh_figures(e: &ActivityEntry) -> Option<RefreshFigures> {
    if e.actor != ENGINE_ACTOR {
        return None;
    }
    let old = e.before.as_ref()?.result_snapshot.as_ref()?;
    let new = e.after.as_ref()?.result_snapshot.as_ref()?;
    Some(RefreshFigures {
        offer_ms: old.taken_ms,
        from: old.engine_version.clone(),
        to: new.engine_version.clone(),
        differences: crate::snapshot::compare(old, new),
    })
}

/// The offer's result and the recalculated one of the engine's change-log
/// entry at `ts_ms` in `log` (its `before` and `after`); `None` when the
/// entry is not there or is not the engine's.
fn entry_results(
    log: &[ActivityEntry],
    ts_ms: u64,
) -> Option<(
    crate::snapshot::ResultSnapshot,
    crate::snapshot::ResultSnapshot,
)> {
    let e = log.iter().rfind(|e| e.ts_ms == ts_ms)?;
    if e.actor != ENGINE_ACTOR {
        return None;
    }
    Some((
        e.before.as_ref()?.result_snapshot.clone()?,
        e.after.as_ref()?.result_snapshot.clone()?,
    ))
}

/// The job's stored result is the engine's recalculation of the offer's
/// ([`Store::recalculation`]): the result card's "recalculated" line and
/// the history's "put the offer's figures back" come from this alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recalculation {
    /// The engine's change-log entry; [`Store::restore_offer_result`]
    /// takes it.
    pub entry_ts_ms: u64,
    /// When it was recalculated.
    pub at: u64,
    /// `taken_ms` of the recalculated result, the one in the job file.
    pub taken_ms: u64,
    /// When the offer's result was stored.
    pub offer_ms: u64,
    pub from: String,
    pub to: String,
    pub differences: Vec<crate::snapshot::Difference>,
}

/// How many stored results of a job keep their origin: a result put back
/// by a revert finds its own again (hunt R3 BUG-2).
const ORIGINS_KEPT: usize = 16;

/// Designs with more walls, pitch breaks and objects than this get no
/// origin: checking a result on save calculates the roof under the job's
/// lock, which a hostile file must not hold for a minute (hunt R3 BUG-1).
/// Their results are only not recalculated.
pub(super) const ORIGIN_MAX_ITEMS: usize = 200;

pub(super) fn design_items(p: &Project) -> usize {
    p.parts
        .iter()
        .flat_map(|part| &part.edges)
        .map(|e| 1 + e.breaks.len())
        .sum::<usize>()
        + p.dormers.len()
        + p.chimneys.len()
        + p.windows.len()
        + p.roof_openings.len()
        + p.manual_faces.len()
        // A tower: its shaft cut out of the roof and each tier calculated.
        + p.towers.iter().map(|t| 1 + t.tiers.len()).sum::<usize>()
}

/// How the change-log entry of [`Store::restore_offer_result`] begins; the
/// app reads it (`live.svelte.ts`). The entry reads
/// `Offer result restored (Tectora <to> -> <from>): roof area <a> -> <b> m2`
/// (without the areas when they are the same).
pub const RESTORED_PREFIX: &str = "Offer result restored";

impl Store {
    /// Recalculates the job's stored result where an older engine stored
    /// it, the design is still the one it was taken from (its
    /// [`ResultOrigin`]) and the figures are now different
    /// ([`crate::snapshot::refreshed`]), with a change-log entry by
    /// [`ENGINE_ACTOR`] that keeps the job as it was. Returns whether it
    /// did ([`Store::refresh_result`] gives the entry's summary).
    pub fn refresh_stored_result(&self, id: &str) -> Result<bool, StoreError> {
        Ok(self.refresh_result(id)?.is_some())
    }

    /// [`Store::refresh_stored_result`] with the change log's summary of
    /// the recalculation, `None` when nothing was recalculated
    /// ([`Store::refresh_entry`]).
    pub fn refresh_result(&self, id: &str) -> Result<Option<String>, StoreError> {
        Ok(self.refresh_entry(id)?.map(|r| r.summary))
    }

    /// [`Store::refresh_stored_result`] with the change-log entry of the
    /// recalculation, `None` when nothing was recalculated. A result
    /// stored before Tectora kept its origin, one whose design changed
    /// since, one put back after a recalculation (for good, whatever the
    /// engine: its origin is pinned) and one this engine already checked
    /// stay as they are, and so does the result of a job that is not an
    /// offer (draft, ordered, done). So does the result of a job whose lock cannot be
    /// taken (a folder with files where the lock file belongs): every other
    /// save of it is refused as well (audit 2026-11-22 ARCH-702), and two
    /// opens at once must not log it twice. The roof is calculated once,
    /// in the work bound ([`crate::work::calculate`]), and its result is
    /// the new origin (HUNT-703). Only the app calls it, when the user
    /// opens a job, off the window's thread; an AI reading the job over MCP
    /// never changes it (Jakub's decision 2026-11-22, audit UX-702h).
    ///
    /// Whether a recalculation is due is looked at without the job's lock
    /// first, so opening a draft, or an offer with nothing to recalculate,
    /// never waits for another writer. Only a due recalculation takes the
    /// lock, waits for it a few seconds at most (then the job opens as it
    /// is and the next open tries again) and looks again under it (audit
    /// 2026-11-22 ERR-803).
    pub fn refresh_entry(&self, id: &str) -> Result<Option<RefreshedEntry>, StoreError> {
        self.refresh_entry_within(id, REFRESH_LOCK_WAIT)
    }

    pub(super) fn refresh_entry_within(
        &self,
        id: &str,
        wait: std::time::Duration,
    ) -> Result<Option<RefreshedEntry>, StoreError> {
        // No lock file is made for a job that is not there.
        if fs::symlink_metadata(self.path(id)?).is_err() {
            return Ok(None);
        }
        if self.refresh_due(id)?.is_none() {
            return Ok(None);
        }
        let Ok(_lock) = self.lock_file_within(Some(id), &format!("{id}.lock"), Some(wait)) else {
            return Ok(None);
        };
        // Again under the lock: another open may have recalculated it, or
        // a save changed the job, while this one waited.
        let Some((before, mut origin)) = self.refresh_due(id)? else {
            return Ok(None);
        };
        match crate::work::calculate(|| crate::snapshot::refreshed(&before))
            .ok()
            .flatten()
        {
            Some((after, summary)) => {
                // The fresh result is this engine's own for this design: its
                // origin, without calculating the roof again on the write.
                // It names the entry that wrote it (filled in by
                // `log_and_write`), which is what makes it "recalculated".
                let fresh = after.result_snapshot.as_ref().map(|s| ResultOrigin {
                    taken_ms: s.taken_ms,
                    input: origin.input.clone(),
                    checked: crate::snapshot::ENGINE_VERSION.to_string(),
                    refreshed: before.result_snapshot.as_ref().map(|old| RefreshedFrom {
                        entry_ts_ms: 0,
                        offer_taken_ms: old.taken_ms,
                        from: old.engine_version.clone(),
                        offer: Some(old.clone()),
                        result: Some(s.clone()),
                    }),
                    pinned: false,
                });
                let entry_ts_ms = self.log_and_write(
                    id,
                    Some(before),
                    &after,
                    ENGINE_ACTOR,
                    &summary,
                    None,
                    None,
                    None,
                    fresh,
                )?;
                // Only once saved (audit ARCH-502): the old result, put
                // back by a revert, then stays reverted; a failed save
                // leaves it to be recalculated on the next open.
                origin.checked = crate::snapshot::ENGINE_VERSION.to_string();
                let _ = self.write_result_origin(id, &origin);
                Ok(Some(RefreshedEntry {
                    entry_ts_ms,
                    summary,
                }))
            }
            None => {
                // Checked: the next open need not calculate it again (also
                // when the roof is over the work bound or cannot be
                // calculated: the stored result stays as the offer had it).
                origin.checked = crate::snapshot::ENGINE_VERSION.to_string();
                let _ = self.write_result_origin(id, &origin);
                Ok(None)
            }
        }
    }

    /// The job and the origin of its stored result when that result is to
    /// be recalculated ([`Store::refresh_entry`]); reads only.
    fn refresh_due(&self, id: &str) -> Result<Option<(Project, ResultOrigin)>, StoreError> {
        let before = self.load(id)?;
        // Only an offer follows the corrected calculation: a draft, an
        // ordered and a done job keep the figures they have (Jakub's
        // decision 2026-11-22, audit UX-702g).
        if before.job.status != crate::model::JobStatus::Offer {
            return Ok(None);
        }
        let Some(stored) = &before.result_snapshot else {
            return Ok(None);
        };
        let Some(origin) = self.result_origin(id, stored.taken_ms) else {
            return Ok(None);
        };
        // While AI changes wait for review the result stays: Revert and
        // Revert all then undo the AI's changes, not the recalculation
        // (hunt R2 BUG-3), and the review starts after the recalculation.
        if origin.taken_ms != stored.taken_ms
            || origin.checked == crate::snapshot::ENGINE_VERSION
            // The offer's own figures, put back after a recalculation,
            // stay for good.
            || origin.pinned
            || origin.input != crate::snapshot::input_digest(&before)
            || self.pending_review(id).is_some()
            // Only a design small enough to have got its origin (audit
            // ERR-101).
            || design_items(&before) > ORIGIN_MAX_ITEMS
        {
            return Ok(None);
        }
        Ok(Some((before, origin)))
    }

    /// The engine's recalculation the job's stored result is, `None` when
    /// it is any other result: one the user or an AI stored since, the
    /// offer's own put back, or one whose recalculation entry this library
    /// did not write itself (it came with a bundle, audit 2026-11-22
    /// ARCH-802). The result card's "recalculated" line and the history's
    /// "put the offer's figures back" show for this alone, at whatever
    /// position the entry has in the change log by now, in a job of any
    /// status.
    pub fn recalculation(&self, id: &str) -> Option<Recalculation> {
        let project = self.load(id).ok()?;
        // The change log only for a record a round-9 build wrote without
        // the figures: a job without a recalculated stored result answers
        // without reading it (audit 2026-11-23 ARCH-1002, a large log
        // cost every MCP get_project a second).
        let stored = project.result_snapshot.as_ref()?;
        let from = self.result_origin(id, stored.taken_ms)?.refreshed?;
        let log = if from.offer.is_some() && from.result.is_some() {
            Vec::new()
        } else {
            self.activity(id)
        };
        self.recalculation_of(id, &project, &log)
    }

    /// [`Store::recalculation`] of the job as read, with its change log.
    fn recalculation_of(
        &self,
        id: &str,
        project: &Project,
        log: &[ActivityEntry],
    ) -> Option<Recalculation> {
        self.recalculation_and_offer(id, project, log)
            .map(|(rec, _)| rec)
    }

    /// [`Store::recalculation_of`] with the offer's result it replaced.
    /// Both results come from the origin record ([`RefreshedFrom`]); from
    /// the engine's change-log entry only for a record a round-9 build
    /// wrote without them.
    ///
    /// Held to the bounds of a stored result from a file: a damaged record
    /// is no recalculation, so its text never reaches the result card or
    /// MCP (audit 2026-11-23 ARCH-1003).
    fn recalculation_and_offer(
        &self,
        id: &str,
        project: &Project,
        log: &[ActivityEntry],
    ) -> Option<(Recalculation, crate::snapshot::ResultSnapshot)> {
        let (rec, offer) = self.recorded_recalculation(id, project, log)?;
        let fresh = project.result_snapshot.as_ref()?;
        (offer.writable().is_ok() && fresh.writable().is_ok()).then_some((rec, offer))
    }

    /// [`Store::recalculation_and_offer`] as the origin record has it,
    /// within bounds or not: the put-back checks the figures it would write
    /// itself (TEST-903).
    fn recorded_recalculation(
        &self,
        id: &str,
        project: &Project,
        log: &[ActivityEntry],
    ) -> Option<(Recalculation, crate::snapshot::ResultSnapshot)> {
        let stored = project.result_snapshot.as_ref()?;
        let from = self.result_origin(id, stored.taken_ms)?.refreshed?;
        let (offer, fresh) = match (from.offer, from.result) {
            (Some(offer), Some(fresh)) => (offer, fresh),
            _ => entry_results(log, from.entry_ts_ms)?,
        };
        if offer.taken_ms != from.offer_taken_ms
            || fresh.taken_ms != stored.taken_ms
            || fresh.engine_version != stored.engine_version
            || !crate::snapshot::compare(&fresh, stored).is_empty()
        {
            return None;
        }
        let rec = Recalculation {
            entry_ts_ms: from.entry_ts_ms,
            at: from.entry_ts_ms,
            taken_ms: stored.taken_ms,
            offer_ms: offer.taken_ms,
            from: offer.engine_version.clone(),
            to: fresh.engine_version.clone(),
            differences: crate::snapshot::compare(&offer, &fresh),
        };
        Some((rec, offer))
    }

    /// Copies the offer's and the recalculated result from the engine's
    /// change-log entry into each origin record a round-9 build wrote
    /// without them, while the entry is still in `log`; the caller holds
    /// the job's lock and is about to append (and maybe trim) the log
    /// (audit 2026-11-23 HUNT-902). Best effort: a record it cannot write
    /// is tried again on the next save.
    pub(super) fn keep_offer_figures(&self, id: &str, log: &[ActivityEntry]) {
        let mut all = self.result_origins(id);
        let mut changed = false;
        for o in &mut all {
            if let Some(r) = o.refreshed.as_mut()
                && (r.offer.is_none() || r.result.is_none())
                && let Some((offer, fresh)) = entry_results(log, r.entry_ts_ms)
            {
                r.offer = Some(offer);
                r.result = Some(fresh);
                changed = true;
            }
        }
        if changed {
            let _ = self.write_result_origins(id, &all);
        }
    }

    /// Puts the offer's own stored result back in place of the engine's
    /// recalculation logged at `entry_ts_ms`, and nothing else: the design
    /// and every change made before or after the recalculation stay (audit
    /// 2026-11-22 ERR-801, UX-802). Under the job's lock the file is read
    /// again; unless its stored result still is that recalculation
    /// ([`Store::recalculation`]) nothing is written and the error is
    /// [`StoreError::RevertStale`]. The entry it logs names the engine's
    /// entry (`restores`); the result put back is never recalculated again
    /// (its origin is pinned). `reason`: an AI client's summary.
    pub fn restore_offer_result(
        &self,
        id: &str,
        entry_ts_ms: u64,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<Project, StoreError> {
        // A job that is not there makes no lock file for it, as Revert
        // (audit 2026-11-23 ARCH-1102).
        if !self.has_job_or_log(id)? {
            return Err(StoreError::NotFound(id.to_string()));
        }
        // A short action of the user: never waits long (ERR-1002).
        let _lock = self.lock_briefly(id)?;
        let current = self.load(id)?;
        let log = self.activity(id);
        let stale = || StoreError::RevertStale {
            id: id.to_string(),
            detail: "the stored result is not that recalculation".into(),
        };
        // The offer's figures from the origin record, which outlives the
        // change-log entry (HUNT-902).
        // The record as it is: figures outside the limits are refused
        // below without writing anything (TEST-903).
        let (rec, old) = self
            .recorded_recalculation(id, &current, &log)
            .filter(|(r, _)| r.entry_ts_ms == entry_ts_ms)
            .ok_or_else(stale)?;
        // Damaged figures or an impossible date are refused before
        // anything is built or written: every later read would drop such
        // a stored result (audit 2026-11-23 HUNT-1102).
        old.writable().map_err(|detail| StoreError::Unreadable {
            id: id.to_string(),
            detail,
        })?;
        let fresh_area = current
            .result_snapshot
            .as_ref()
            .map_or(0.0, |s| s.roof_area);
        // The areas only where they differ (UX-807).
        let mut what = format!("{RESTORED_PREFIX} (Tectora {} -> {})", rec.to, rec.from);
        if rec.differences.iter().any(|d| d.key == "roof_area") {
            what += &format!(": roof area {fresh_area:.2} -> {:.2} m2", old.roof_area);
        }
        let (summary, reason) = with_reason(reason, what);
        let pinned = self.result_origin(id, old.taken_ms).map(|mut o| {
            o.pinned = true;
            o
        });
        let mut next = current.clone();
        next.result_snapshot = Some(old);
        // The log is a file like the job: a version outside the limits is
        // not written back into the job (HUNTIO-004).
        next.check_limits()
            .map_err(|detail| StoreError::Unreadable {
                id: id.to_string(),
                detail,
            })?;
        self.log_and_write(
            id,
            Some(current),
            &next,
            actor,
            &summary,
            reason,
            None,
            Some(entry_ts_ms),
            pinned,
        )?;
        Ok(next)
    }

    pub(super) fn result_origin_path(&self, id: &str) -> Result<PathBuf, StoreError> {
        self.path(id)?;
        Ok(self.activity_dir().join(format!("{id}.result.json")))
    }

    pub(super) fn result_origins(&self, id: &str) -> Vec<ResultOrigin> {
        self.result_origin_path(id)
            .ok()
            .and_then(|p| read_regular(&p, MAX_SMALL_FILE).ok())
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default()
    }

    /// The origin of the stored result taken at `taken_ms`.
    pub(super) fn result_origin(&self, id: &str, taken_ms: u64) -> Option<ResultOrigin> {
        self.result_origins(id)
            .into_iter()
            .find(|o| o.taken_ms == taken_ms)
    }

    /// Records `origin`, replacing the one of the same result; the oldest
    /// recorded go beyond [`ORIGINS_KEPT`].
    pub(super) fn write_result_origin(
        &self,
        id: &str,
        origin: &ResultOrigin,
    ) -> Result<(), StoreError> {
        let mut all = self.result_origins(id);
        all.retain(|o| o.taken_ms != origin.taken_ms);
        all.push(origin.clone());
        let over = all.len().saturating_sub(ORIGINS_KEPT);
        all.drain(..over);
        self.write_result_origins(id, &all)
    }

    /// Writes the origin records of `id` as they are, in their order.
    pub(super) fn write_result_origins(
        &self,
        id: &str,
        all: &[ResultOrigin],
    ) -> Result<(), StoreError> {
        let io = |e| StoreError::io(Some(id), e);
        own_folder(&self.activity_dir()).map_err(io)?;
        let text = serde_json::to_string(&all).map_err(|e| io(e.into()))?;
        write_atomic(&self.result_origin_path(id)?, &text).map_err(io)
    }
}
