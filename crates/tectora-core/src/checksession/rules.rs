//! The check session's state machine as pure functions over a
//! [`CheckFile`] and the time (plan design 3 and 4): start, report, finish,
//! cancel, expiry, the rounds, and the user's Accept and Revert all. The
//! store calls them under the job's lock and writes the file.

use serde::Serialize;

use super::*;
use crate::model::Project;
use crate::model::SheetRole;

/// What a finish's `next` adds when a report of the check was refused
/// `finding_limit` (BUG-103).
const FULL_NOTE: &str =
    " The job's findings list was full, so this check could not report everything it found.";

/// What a finish's `next` adds when a report of the check was refused for
/// the per-check limit ([`MAX_FINDINGS_PER_CHECK`]): the file had room
/// (ARCH-003).
const CAPPED_NOTE: &str = " This check found more than the 50 findings one check may report; the next check continues where it stopped.";

/// Two scales agree when they differ by at most this share (plan A3).
pub const SCALE_TOLERANCE: f64 = 0.01;

/// What the gate says about an AI write to the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Free,
    /// A check is open: by `actor` since `started_ms`.
    Open {
        actor: String,
        started_ms: u64,
    },
    /// The fix rounds are used: the rest is the user's.
    HandedOver,
}

/// Where a `check_id` stands in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Located {
    Open,
    Closed(CheckEnd),
    Unknown,
}

/// The cycle as tools show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CycleView {
    /// Finished checks of this cycle that ended with open findings.
    pub checks: u32,
    pub fix_rounds: u32,
    /// The checks of this cycle that ended with open findings: counted
    /// when such a check ends, before the fix it asks for (guide-fixes G5).
    pub fix_rounds_used: u32,
    pub fix_rounds_left: u32,
    pub handed_over: bool,
}

/// A finding as the checker reports it (checked and cleaned by the MCP
/// tool's parser; the target's snapshot is taken here).
#[derive(Debug, Clone, PartialEq)]
pub struct NewFinding {
    pub severity: Severity,
    pub checklist: ChecklistItem,
    pub summary: String,
    pub detail: String,
    pub about: Option<String>,
    pub target: FindingTarget,
    pub drawing: Option<DrawingRef>,
    pub expected: Option<f64>,
    pub actual: Option<f64>,
    pub unit: Option<Unit>,
}

/// A reading of the brief as the checker re-read it.
#[derive(Debug, Clone, PartialEq)]
pub struct Reread {
    pub id: u32,
    pub value: Option<f64>,
    pub text: String,
    pub cannot_read: bool,
    pub note: String,
}

/// The checker's answer to an earlier finding.
#[derive(Debug, Clone, PartialEq)]
pub struct RecheckAnswer {
    pub finding: u32,
    pub resolved: bool,
    pub note: String,
}

/// Everything `finish_check` takes.
#[derive(Debug, Clone, PartialEq)]
pub struct FinishInput {
    pub summary: String,
    pub checklist: Vec<ChecklistAnswer>,
    pub readings: Vec<Reread>,
    pub rechecked: Vec<RecheckAnswer>,
}

/// What the checker passes on to the user after a finished check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Next {
    /// `tell_user_passed`, `tell_user_fix`, `tell_user_handed_over`,
    /// `tell_user_incomplete`.
    pub code: &'static str,
    pub text: String,
}

/// What `finish_check` did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FinishOutcome {
    /// `passed`, `findings` or `incomplete` (nothing open, but a
    /// measurable item was `cannot_check`).
    pub result: &'static str,
    pub findings_open: usize,
    /// The findings the server derived from the answers.
    pub derived: Vec<Finding>,
    /// Derived findings the file had no room for (its open findings fill
    /// it); 0 normally.
    #[serde(skip_serializing_if = "is_zero")]
    pub derived_left_out: usize,
    pub cycle: CycleView,
    pub next: Next,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn refusal(code: &'static str, text: impl Into<String>) -> CheckError {
    CheckError::new(code, format!("{}; nothing was saved", text.into()))
}

/// The `check_open` refusal's sentence (also `StoreError::CheckOpen`).
pub fn check_open_text(actor: &str, minutes: u64) -> String {
    format!(
        "nothing was saved: the job is being checked by {actor} since {minutes} min, and no AI may change it meanwhile. Wait, or ask the user; get_check shows the check's state. Call cancel_check only when the user tells you the check was abandoned, or once when the checker subagent you started has ended and the check is still open"
    )
}

/// The `fix_rounds_used` refusal's sentence (also
/// `StoreError::FixRoundsUsed`): the cycle's `rounds`, and Allow another
/// fix round among the user's ways out while `can_allow` (fix-b1 K9,
/// BUG-205).
pub fn fix_rounds_used_text(rounds: u32, can_allow: bool) -> String {
    let ways = if can_allow {
        "they accept or revert the AI's changes in Tectora, save their own edit of it there, or allow another fix round in Tectora's AI tab"
    } else {
        "they accept or revert the AI's changes in Tectora, or save their own edit of it there"
    };
    format!(
        "nothing was saved: the {rounds} fix rounds of the check are used. Tell the user what is still open (get_check lists it); the job is the user's until {ways}"
    )
}

/// Whole minutes from `since` to `now`.
pub fn minutes_since(since: u64, now: u64) -> u64 {
    now.saturating_sub(since) / 60_000
}

impl CheckFile {
    /// The fix rounds of this cycle: [`FIX_ROUNDS`] and the user's extra.
    pub fn fix_rounds(&self) -> u32 {
        FIX_ROUNDS + self.cycle.extra_rounds.min(MAX_EXTRA_ROUNDS)
    }

    pub fn cycle_view(&self) -> CycleView {
        let rounds = self.fix_rounds();
        let used = self.cycle.checks_finished.min(rounds);
        CycleView {
            checks: self.cycle.checks_finished,
            fix_rounds: rounds,
            fix_rounds_used: used,
            fix_rounds_left: if self.cycle.handed_over {
                0
            } else {
                rounds - used
            },
            handed_over: self.cycle.handed_over,
        }
    }

    /// The `fix_rounds_used` sentence for this file's cycle.
    pub fn fix_rounds_used_text(&self) -> String {
        fix_rounds_used_text(
            self.fix_rounds(),
            self.cycle.extra_rounds < MAX_EXTRA_ROUNDS,
        )
    }

    /// When the open check expires (no call for [`CHECK_IDLE_MS`], or
    /// [`CHECK_MAX_MS`] after its start).
    pub fn expires_ms(o: &OpenCheck) -> u64 {
        o.last_call_ms
            .saturating_add(CHECK_IDLE_MS)
            .min(o.started_ms.saturating_add(CHECK_MAX_MS))
    }

    /// Whether the open check `o` is expired at `now`: idle too long, too
    /// old, or stamped more than the idle window in the future (a clock
    /// ahead on a shared folder must not lock the job).
    pub fn is_expired(o: &OpenCheck, now: u64) -> bool {
        now >= Self::expires_ms(o)
            || o.last_call_ms > now.saturating_add(CHECK_IDLE_MS)
            || o.started_ms > now.saturating_add(CHECK_IDLE_MS)
    }

    /// Closes an expired open check as `expired`, at the time it expired
    /// (never later than `now`), so every read shows the same end (fix-b1
    /// K9, UI-003); true when it did. Its findings count as from an
    /// unfinished check, the cycle is unchanged.
    pub fn expire(&mut self, now: u64) -> bool {
        match &self.open {
            Some(o) if Self::is_expired(o, now) => {
                let at = Self::expires_ms(o).min(now);
                self.close(at, CheckEnd::Expired, None, false, None);
                true
            }
            _ => false,
        }
    }

    /// What the gate says about an AI write now (call [`CheckFile::expire`]
    /// first).
    pub fn gate(&self) -> Gate {
        if let Some(o) = &self.open {
            Gate::Open {
                actor: o.actor.clone(),
                started_ms: o.started_ms,
            }
        } else if self.cycle.handed_over {
            Gate::HandedOver
        } else {
            Gate::Free
        }
    }

    /// Where `check_id` stands.
    pub fn locate(&self, check_id: &str) -> Located {
        if self.open.as_ref().is_some_and(|o| o.check_id == check_id) {
            return Located::Open;
        }
        match self
            .checks
            .iter()
            .rev()
            .find(|c| c.check.check_id == check_id)
        {
            Some(c) => Located::Closed(c.end),
            None => Located::Unknown,
        }
    }

    /// Whether `f` is open in the cycle: not a note, not archived, not
    /// from an unfinished check, not dismissed by the user, not resolved by
    /// a later check, and not of the check that is open now.
    pub fn is_open_finding(&self, f: &Finding) -> bool {
        f.severity != Severity::Note
            && !f.archived
            && !f.unfinished_check
            && f.decision
                .as_ref()
                .is_none_or(|d| d.decision != DecisionKind::Dismissed)
            && f.recheck.as_ref().is_none_or(|r| !r.resolved)
            && self.open.as_ref().is_none_or(|o| o.seq != f.check)
    }

    /// Whether `f` is open, or would be after the user's Undo of a
    /// dismissal: its check record must stay (fix-b1 K5, BUG-201). Such
    /// findings come from the cycle's finished checks only, so their
    /// records fit [`MAX_CHECKS_KEPT`].
    fn may_be_open(&self, f: &Finding) -> bool {
        f.severity != Severity::Note
            && !f.archived
            && !f.unfinished_check
            && f.recheck.as_ref().is_none_or(|r| !r.resolved)
            && self.open.as_ref().is_none_or(|o| o.seq != f.check)
    }

    /// The open findings of the cycle.
    pub fn open_findings(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| self.is_open_finding(f))
    }

    /// Opens a check for job `job` by `actor` (call [`CheckFile::expire`]
    /// first). Refused `check_open` while one is open, `fix_rounds_used`
    /// when the cycle is handed over. Returns the open check.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        job: &str,
        now: u64,
        actor: &str,
        summary: &str,
        design_digest: String,
        evidence_digest: String,
    ) -> Result<OpenCheck, CheckError> {
        match self.gate() {
            Gate::Open { actor, started_ms } => {
                return Err(CheckError::new(
                    "check_open",
                    format!(
                        "{job}: {}",
                        check_open_text(&actor, minutes_since(started_ms, now))
                    ),
                ));
            }
            Gate::HandedOver => {
                return Err(CheckError::new(
                    "fix_rounds_used",
                    format!("{job}: {}", self.fix_rounds_used_text()),
                ));
            }
            Gate::Free => {}
        }
        if self.next_check >= MAX_COUNTER {
            return Err(refusal("out_of_range", "this job has had too many checks"));
        }
        let seq = self.next_check;
        self.next_check += 1;
        let salt = format!(
            "{now}:{}:{design_digest}:{evidence_digest}:{seq}:{job}",
            std::process::id()
        );
        let hex = (fnv(salt.as_bytes()) & 0xffff_ffff) as u32;
        let open = OpenCheck {
            seq,
            check_id: format!("c{seq}-{hex:08x}"),
            actor: line(actor, ACTOR),
            started_ms: now,
            last_call_ms: now,
            design_digest,
            evidence_digest,
            summary: line(summary, SUMMARY),
            roof_check: None,
            files_digest: String::new(),
            findings_full: false,
            findings_capped: false,
            session: String::new(),
            mode: None,
        };
        self.push_event(
            now,
            &open.actor,
            EventKind::CheckStarted,
            Some(seq),
            &open.summary,
        );
        self.open = Some(open.clone());
        Ok(open)
    }

    /// Refuses a call for `check_id` unless it is the open check:
    /// `check_closed` (saying how it ended) or `check_unknown`.
    pub fn require_open(&self, check_id: &str) -> Result<(), CheckError> {
        match self.locate(check_id) {
            Located::Open => Ok(()),
            Located::Closed(end) => Err(refusal(
                "check_closed",
                format!(
                    "the check `{check_id}` is {}{}",
                    match end {
                        CheckEnd::Finished => "finished",
                        CheckEnd::Cancelled => "cancelled (ended before it finished)",
                        CheckEnd::Expired =>
                            "expired (30 minutes without a report_finding or finish_check call with its check_id, or 2 hours after its start)",
                    },
                    "; start a new check with start_check if the job still needs one"
                ),
            )),
            Located::Unknown => Err(unknown_check(check_id)),
        }
    }

    /// Records a finding of the open check `check_id`; the target's
    /// snapshot is taken from `project` (the job now). Refused
    /// `finding_target`, `finding_limit` (50 per check, or the file keeps
    /// no more open findings), `out_of_range`, `check_closed`,
    /// `check_unknown`.
    pub fn report(
        &mut self,
        now: u64,
        check_id: &str,
        finding: NewFinding,
        project: &Project,
    ) -> Result<Finding, CheckError> {
        self.require_open(check_id)?;
        let Some(open) = self.open.clone() else {
            return Err(unknown_check(check_id));
        };
        let reported = self.findings.iter().filter(|f| f.check == open.seq).count();
        if reported >= MAX_FINDINGS_PER_CHECK {
            return Err(refusal(
                "finding_limit",
                format!(
                    "a check may report at most {MAX_FINDINGS_PER_CHECK} findings, so this check cannot pass: put related facts into one finding, finish this check and tell the user what its `next` says; the builder fixes what it found, and the next check continues where this one stopped"
                ),
            ));
        }
        // Open findings are never dropped (BUG-004): the file keeps them
        // all, with room for what finish_check derives.
        if self.kept_findings() + 1 + MAX_DERIVED > MAX_FINDINGS_KEPT {
            return Err(refusal(
                "finding_limit",
                format!(
                    "the job has {} open findings, as many as its check file keeps, so this check can no longer pass: finish it and tell the user to accept or revert the AI's changes in Tectora, which starts a new list",
                    self.kept_findings()
                ),
            ));
        }
        if self.next_finding >= MAX_COUNTER {
            return Err(refusal(
                "finding_limit",
                "this job has had too many findings, so this check can no longer pass: finish it and tell the user to accept or revert the AI's changes in Tectora",
            ));
        }
        let out_of_range = |what: &str| {
            refusal(
                "out_of_range",
                format!(
                    "`{what}` must be a finite number within ±{}",
                    crate::model::MAX_ABS_VALUE
                ),
            )
        };
        for (what, x) in [("expected", finding.expected), ("actual", finding.actual)] {
            if x.is_some_and(|x| !in_range(x)) {
                return Err(out_of_range(what));
            }
        }
        let drawing = match finding.drawing {
            None => None,
            Some(d) => {
                if d.page > crate::model::MAX_SHEET_PAGE {
                    return Err(out_of_range("drawing.page"));
                }
                if !d.at_sheet_mm.is_none_or(|p| p.iter().all(|x| in_range(*x))) {
                    return Err(out_of_range("drawing.at_sheet_mm"));
                }
                Some(DrawingRef {
                    file: line(&d.file, FILE_NAME),
                    ..d
                })
            }
        };
        let mut target = finding.target;
        target.take_snapshot(project)?;
        let f = Finding {
            id: self.next_finding,
            check: open.seq,
            ts_ms: now,
            actor: open.actor.clone(),
            source: FindingSource::Checker,
            checklist: finding.checklist,
            about: finding
                .about
                .map(|a| line(&a, CODE))
                .filter(|a| crate::edit::has_visible(a)),
            code: None,
            severity: finding.severity,
            summary: line(&finding.summary, SUMMARY),
            detail: notes(&finding.detail, DETAIL),
            target,
            drawing,
            expected: finding.expected,
            actual: finding.actual,
            unit: finding.unit,
            decision: None,
            recheck: None,
            archived: false,
            unfinished_check: false,
        };
        // What the reader refuses is never stored (ERR-001).
        if let Some(why) = f.problem(self.next_finding.saturating_add(1)) {
            return Err(refusal("out_of_range", why));
        }
        self.next_finding += 1;
        self.findings.push(f.clone());
        self.touch(now);
        self.trim();
        Ok(f)
    }

    /// The findings the trim must keep: the open ones of the cycle and
    /// every finding of the open check.
    pub fn kept_findings(&self) -> usize {
        let open = self.open.as_ref().map(|o| o.seq);
        self.findings
            .iter()
            .filter(|f| Some(f.check) == open || self.is_open_finding(f))
            .count()
    }

    /// A call with the handle of the open check that was refused `e`:
    /// it keeps the check from idling, and a `finding_limit` refusal is
    /// remembered, so the check can no longer pass: with nothing else
    /// open it ends `incomplete` (BUG-103). The file's limit sets
    /// `findings_full`, the per-check limit `findings_capped` (ARCH-003).
    /// The store writes the file as it was before the call with this
    /// alone.
    pub fn refused(&mut self, now: u64, e: &CheckError) {
        self.touch(now);
        if e.code != "finding_limit" {
            return;
        }
        let capped = self.open.as_ref().is_some_and(|o| {
            self.findings.iter().filter(|f| f.check == o.seq).count() >= MAX_FINDINGS_PER_CHECK
        });
        if let Some(o) = &mut self.open {
            if capped {
                o.findings_capped = true;
            } else {
                o.findings_full = true;
            }
        }
    }

    /// A check call of the open check: it is not idle.
    pub fn touch(&mut self, now: u64) {
        if let Some(o) = &mut self.open {
            o.last_call_ms = o.last_call_ms.max(now);
        }
    }

    /// The findings reported by the open check.
    fn open_check_findings(&self) -> Vec<&Finding> {
        let seq = self.open.as_ref().map(|o| o.seq);
        self.findings
            .iter()
            .filter(|f| Some(f.check) == seq && f.source == FindingSource::Checker)
            .collect()
    }

    /// The earlier findings the open check must answer: the open findings
    /// of the cycle.
    pub fn earlier_findings(&self) -> Vec<&Finding> {
        self.open_findings().collect()
    }

    /// Closes the open check `check_id` with the checker's answers (Q7:
    /// strict). Nothing changes on a refusal: `out_of_range`,
    /// `checklist_incomplete`, `checklist_mismatch`, `scale_evidence`,
    /// `counts_missing`, `readings_unanswered`, `findings_unanswered`,
    /// `finding_unknown`. Derives `scale_mismatch`, `count_mismatch` and
    /// `reading_mismatch` findings, closes the check and moves the cycle on.
    pub fn finish(
        &mut self,
        now: u64,
        check_id: &str,
        input: FinishInput,
        project: &Project,
        design_changed: bool,
    ) -> Result<FinishOutcome, CheckError> {
        self.finish_with_files(now, check_id, input, project, design_changed, "")
    }

    /// [`CheckFile::finish`] with `files`, the digest of the job's
    /// attached drawings now ([`files_digest`]): a drawing replaced since
    /// a finding counts as a change of the job (BUG-107).
    pub fn finish_with_files(
        &mut self,
        now: u64,
        check_id: &str,
        input: FinishInput,
        project: &Project,
        design_changed: bool,
        files: &str,
    ) -> Result<FinishOutcome, CheckError> {
        self.require_open(check_id)?;
        let Some(open) = self.open.clone() else {
            return Err(unknown_check(check_id));
        };
        let input = validated(input)?;
        let answer = |item: ChecklistItem| input.checklist.iter().find(|a| a.item == item);
        // Every item answered with a note.
        let missing: Vec<&str> = CHECKLIST
            .iter()
            .filter(|&&i| answer(i).is_none_or(|a| !crate::edit::has_visible(&a.note)))
            .map(|i| i.code())
            .collect();
        if !missing.is_empty() {
            return Err(refusal(
                "checklist_incomplete",
                format!(
                    "every checklist item needs an answer (ok, finding or cannot_check) with a note saying which sheet and which values you looked at; missing or without a note: {}",
                    missing.join(", ")
                ),
            ));
        }
        // `finding` exactly where this check reported one; `ok` also
        // beside notes of the item, which are no open finding (guide-fixes
        // G2: the brief says to answer ok when all there is is a note).
        let reported: Vec<(ChecklistItem, Severity)> = self
            .open_check_findings()
            .iter()
            .map(|f| (f.checklist, f.severity))
            .collect();
        let mut mismatch = Vec::new();
        for a in &input.checklist {
            let has = reported.iter().any(|(i, _)| *i == a.item);
            let above_note = reported
                .iter()
                .any(|(i, s)| *i == a.item && *s != Severity::Note);
            match a.result {
                AnswerResult::Finding if !has => mismatch.push(format!(
                    "`{}` is answered finding but no finding of it was reported (report_finding)",
                    a.item.code()
                )),
                AnswerResult::Ok if above_note => mismatch.push(format!(
                    "`{}` is answered ok but a warning or error of it was reported; answer finding",
                    a.item.code()
                )),
                _ => {}
            }
        }
        if !mismatch.is_empty() {
            return Err(refusal("checklist_mismatch", mismatch.join("; ")));
        }
        let evidence = project.evidence.as_ref();
        let sheets = evidence.map_or(&[][..], |e| e.sheets.as_slice());
        let has_roof_plan = sheets.iter().any(|s| s.role == SheetRole::RoofPlan);
        let scale = answer(ChecklistItem::Scale);
        if let Some(a) = scale
            && a.result == AnswerResult::Ok
            && has_roof_plan
            && !(a.dimensions.len() >= 2
                && a.dimensions
                    .iter()
                    .all(|d| d.written_m > 0.0 && d.sheet_mm > 0.0))
        {
            return Err(refusal(
                "scale_evidence",
                "`scale` answered ok needs two long written dimensions of the roof plan measured on the sheet: `dimensions` [{written_m, sheet_mm}, …], each above 0 (drawing_dimensions gives sheet_mm); the title block's scale is not evidence",
            ));
        }
        let counts = answer(ChecklistItem::Counts);
        if let Some(a) = counts
            && a.result == AnswerResult::Ok
            && a.counted.is_none()
        {
            return Err(refusal(
                "counts_missing",
                "`counts` answered ok needs `counted` {dormers, windows, chimneys} as you counted them on the roof plan",
            ));
        }
        let readings = evidence.map_or(&[][..], |e| e.readings.as_slice());
        let unknown: Vec<String> = input
            .readings
            .iter()
            .filter(|r| !readings.iter().any(|j| j.id == r.id))
            .map(|r| r.id.to_string())
            .collect();
        if !unknown.is_empty() {
            return Err(refusal(
                "readings_unanswered",
                format!(
                    "the job has no reading {}; answer the readings start_check listed",
                    unknown.join(", ")
                ),
            ));
        }
        let unanswered: Vec<String> = readings
            .iter()
            .filter(|j| {
                !input.readings.iter().any(|r| {
                    r.id == j.id
                        && (r.value.is_some()
                            || (r.cannot_read && crate::edit::has_visible(&r.note)))
                })
            })
            .map(|j| j.id.to_string())
            .collect();
        if !unanswered.is_empty() {
            return Err(refusal(
                "readings_unanswered",
                format!(
                    "re-read every reading of the brief at its sheet position and pass its `value`, or `cannot_read: true` with a `note` saying why; unanswered: {}",
                    unanswered.join(", ")
                ),
            ));
        }
        let earlier: Vec<u32> = self.earlier_findings().iter().map(|f| f.id).collect();
        let stray: Vec<String> = input
            .rechecked
            .iter()
            .filter(|r| !earlier.contains(&r.finding))
            .map(|r| r.finding.to_string())
            .collect();
        if !stray.is_empty() {
            return Err(refusal(
                "finding_unknown",
                format!(
                    "`rechecked` names findings that are not earlier findings of this cycle: {}",
                    stray.join(", ")
                ),
            ));
        }
        // Answered, and `resolved` only with a note (BUG-005).
        let unanswered: Vec<String> = earlier
            .iter()
            .filter(|id| {
                !input.rechecked.iter().any(|r| {
                    r.finding == **id && (!r.resolved || crate::edit::has_visible(&r.note))
                })
            })
            .map(u32::to_string)
            .collect();
        if !unanswered.is_empty() {
            return Err(refusal(
                "findings_unanswered",
                format!(
                    "answer every earlier finding of the brief in `rechecked` ({{finding, resolved, note}}); `resolved: true` needs a note saying what you looked at; unanswered: {}",
                    unanswered.join(", ")
                ),
            ));
        }
        // A finding cannot be resolved by a job that did not change.
        let design = crate::snapshot::input_digest(project);
        let unchanged: Vec<String> = input
            .rechecked
            .iter()
            .filter(|r| r.resolved)
            .filter(|r| {
                self.findings
                    .iter()
                    .find(|f| f.id == r.finding)
                    .is_some_and(|f| {
                        // A finding without a target (`none`) is about the
                        // job as a whole (BUG-102).
                        matches!(
                            f.target.state(Some(project)),
                            TargetState::Same | TargetState::None
                        ) && self.unchanged_since(f, &design, project, files)
                    })
            })
            .map(|r| r.finding.to_string())
            .collect();
        if !unchanged.is_empty() {
            return Err(refusal(
                "finding_unchanged",
                format!(
                    "`rechecked` says resolved for findings whose target and job did not change since they were found: {}; answer resolved: false (if a finding was wrong, say so in its note: the user dismisses it)",
                    unchanged.join(", ")
                ),
            ));
        }
        // Accepted: derive, answer, close.
        let mut derived: Vec<Finding> = Vec::new();
        if let Some(a) = scale
            && a.result == AnswerResult::Ok
        {
            derived.extend(scale_mismatch(a, sheets));
        }
        if let Some(a) = counts
            && a.result == AnswerResult::Ok
            && let Some(c) = a.counted
        {
            for (about, what, counted, job) in [
                ("dormers", "dormers", c.dormers, project.dormers.len()),
                ("windows", "roof windows", c.windows, project.windows.len()),
                ("chimneys", "chimneys", c.chimneys, project.chimneys.len()),
            ] {
                if counted as usize != job {
                    let mut f = derived_finding(
                        ChecklistItem::Counts,
                        "count_mismatch",
                        format!(
                            "count_mismatch: the checker counted {counted} {what} on the roof plan, the job has {job}."
                        ),
                    );
                    f.expected = Some(f64::from(counted));
                    f.actual = Some(job as f64).filter(|x| in_range(*x));
                    f.unit = Some(Unit::Count);
                    // Which count it is, for the app's own words.
                    f.about = Some(about.into());
                    derived.push(f);
                }
            }
        }
        let mut mismatches = 0usize;
        for r in &input.readings {
            let (Some(value), Some(j)) = (r.value, readings.iter().find(|j| j.id == r.id)) else {
                continue;
            };
            let (unit, tol) = crate::roofcheck::evidence::unit_and_tolerance(j);
            if (value - j.value).abs() <= tol + 1e-9 {
                continue;
            }
            mismatches += 1;
            if mismatches > MAX_READING_MISMATCHES {
                continue;
            }
            let mut f = derived_finding(
                ChecklistItem::Readings,
                "reading_mismatch",
                format!(
                    "reading_mismatch: reading {} ({}) is {} in the job, the checker read {} at its sheet position (tolerance {}).",
                    j.id,
                    kind_code(j.kind),
                    j.value,
                    value,
                    tol
                ),
            );
            f.target.reading = Some(j.id);
            // The reading exists: the snapshot cannot fail.
            let _ = f.target.take_snapshot(project);
            f.expected = Some(value);
            // A job value outside the stored range (kept and flagged) is
            // named in the summary only (ERR-001).
            f.actual = Some(j.value).filter(|x| in_range(*x));
            f.unit = match unit {
                "m2" => Some(Unit::M2),
                "deg" => Some(Unit::Deg),
                _ => Some(Unit::M),
            };
            derived.push(f);
        }
        if mismatches > MAX_READING_MISMATCHES
            && let Some(last) = derived.last_mut()
        {
            last.detail = format!(
                "{} more readings differ beyond their tolerance and are not listed one by one.",
                mismatches - MAX_READING_MISMATCHES
            );
        }
        // The file keeps every open finding (BUG-004): what does not fit
        // is counted, not stored. The earlier findings this finish
        // resolves leave room, unless it ends incomplete (resolving
        // nothing) because a report was refused for a full file (BUG-103).
        let full = open.findings_full;
        let capped = open.findings_capped;
        let resolving = if full {
            0
        } else {
            earlier
                .iter()
                .filter(|id| {
                    input
                        .rechecked
                        .iter()
                        .any(|r| r.finding == **id && r.resolved)
                })
                .count()
        };
        let room = (MAX_FINDINGS_KEPT + resolving).saturating_sub(self.kept_findings());
        let derived_left_out = derived.len().saturating_sub(room);
        derived.truncate(room);
        if self.next_finding.saturating_add(derived.len() as u32) >= MAX_COUNTER {
            return Err(refusal(
                "finding_limit",
                "this job has had too many findings",
            ));
        }
        // A check that leaves nothing open but could not check what can
        // be measured did not pass (BUG-005): an item answered
        // `cannot_check`, or `finding` with nothing above a note of it
        // (BUG-101), or `readings` answered ok with no value re-read
        // (every reading `cannot_read`, ARCH-001). Without a roof plan
        // the scale, and without readings the readings, cannot be checked
        // at all, whatever the answer (fix-m1 BUG-4).
        let has_readings = !readings.is_empty();
        let reread_any = input.readings.iter().any(|r| r.value.is_some());
        let reported_findings = self.open_check_findings();
        let backed = |item: ChecklistItem| {
            reported_findings
                .iter()
                .any(|f| f.checklist == item && f.severity != Severity::Note)
        };
        let not_checked: Vec<&str> = [
            (ChecklistItem::Scale, has_roof_plan),
            (ChecklistItem::Counts, true),
            (ChecklistItem::Readings, has_readings),
        ]
        .into_iter()
        .filter(|(item, measurable)| {
            !*measurable
                || answer(*item).is_some_and(|a| match a.result {
                    AnswerResult::CannotCheck => true,
                    AnswerResult::Finding => !backed(*item),
                    AnswerResult::Ok => *item == ChecklistItem::Readings && !reread_any,
                })
        })
        .map(|(item, _)| item.code())
        .collect();
        let still_open = earlier
            .iter()
            .filter(|id| {
                !input
                    .rechecked
                    .iter()
                    .any(|r| r.finding == **id && r.resolved)
            })
            .count()
            + self
                .open_check_findings()
                .iter()
                .filter(|f| f.severity != Severity::Note)
                .count()
            + derived.len()
            + derived_left_out;
        drop(reported_findings);
        // A check refused a finding for a full file cannot pass (BUG-103):
        // with nothing else open it is incomplete.
        let incomplete = still_open == 0 && (full || capped || !not_checked.is_empty());
        let missing_evidence: Vec<String> =
            [("roof_plan", has_roof_plan), ("readings", has_readings)]
                .into_iter()
                .filter(|(_, has)| incomplete && !has)
                .map(|(m, _)| m.to_string())
                .collect();
        let missing_text = format!(
            "{}{}",
            if has_roof_plan {
                ""
            } else {
                " The job's evidence has no roof plan sheet, so its scale could not be checked."
            },
            if has_readings {
                ""
            } else {
                " The job has no readings from the drawings to re-read."
            }
        );
        for f in &mut derived {
            f.id = self.next_finding;
            f.check = open.seq;
            f.ts_ms = now;
            self.next_finding += 1;
        }
        // An incomplete check resolves nothing: the earlier findings stay
        // as they were.
        if !incomplete {
            for r in &input.rechecked {
                if let Some(f) = self.findings.iter_mut().find(|f| f.id == r.finding) {
                    f.recheck = Some(Recheck {
                        check: open.seq,
                        resolved: r.resolved,
                        note: r.note.clone(),
                    });
                }
            }
        }
        self.findings.extend(derived.iter().cloned());
        let new_findings = (reported.len() + derived.len()) as u32;
        let record = FinishRecord {
            passed: false,
            incomplete,
            summary: input.summary.clone(),
            checklist: input.checklist.clone(),
            readings_reread: input.readings.iter().filter(|r| r.value.is_some()).count() as u32,
            readings_cannot_read: input
                .readings
                .iter()
                .filter(|r| r.value.is_none() && r.cannot_read)
                .count() as u32,
            findings: new_findings,
            missing_evidence,
        };
        // Each item with why, as `get_check` shows it (guide-fixes G2).
        let not_checked_text = record
            .not_checked()
            .iter()
            .map(|n| format!("{} ({})", n.item.code(), n.reason.text()))
            .collect::<Vec<_>>()
            .join(", ");
        self.close(now, CheckEnd::Finished, None, design_changed, Some(record));
        let open_now = self.open_findings().count();
        let passed = !incomplete && open_now == 0;
        if let Some(r) = self.checks.last_mut().and_then(|c| c.result.as_mut()) {
            r.passed = passed;
        }
        if passed {
            self.reset_cycle(now);
        } else if !incomplete {
            self.cycle.checks_finished = self.cycle.checks_finished.saturating_add(1);
            if self.cycle.checks_finished > self.fix_rounds() {
                self.cycle.handed_over = true;
            }
        }
        self.trim();
        let cycle = self.cycle_view();
        let next = if passed {
            Next {
                code: "tell_user_passed",
                text: "Tell the user the check found nothing open; the user reviews and accepts the job in Tectora.".into(),
            }
        } else if incomplete && full {
            Next {
                code: "tell_user_incomplete",
                text: format!(
                    "Tell the user the check is incomplete: the job's findings list is full (its check file keeps {MAX_FINDINGS_KEPT}), so this check could not report everything it found and the job did not pass. No fix round was used and earlier findings stay as they were. The user should accept or revert the AI's changes in Tectora, which starts a new list; then check the job again in a new chat."
                ),
            }
        } else if incomplete && capped && not_checked.is_empty() {
            Next {
                code: "tell_user_incomplete",
                text: format!(
                    "Tell the user the check is incomplete: it reported the {MAX_FINDINGS_PER_CHECK} findings one check may report and found more, so the job did not pass. No fix round was used and earlier findings stay as they were. Then check the job again in a new chat; the next check continues where this one stopped."
                ),
            }
        } else if incomplete {
            Next {
                code: "tell_user_incomplete",
                text: format!(
                    "Tell the user the check is incomplete: it found nothing open, but could not check {}, so the job did not pass.{missing_text} No fix round was used and earlier findings stay as they were. Ask the user for what is missing (a readable roof plan, the values; the building chat registers them with set_evidence), then check the job again in a new chat.",
                    not_checked_text
                ),
            }
        } else if self.cycle.handed_over {
            Next {
                code: "tell_user_handed_over",
                text: format!(
                    "Tell the user that {open_now} findings are still open after the {} fix rounds: the job is the user's now. No AI may change it until the user accepts or reverts the AI's changes in Tectora, or saves their own edit of the job there.{}",
                    self.fix_rounds(),
                    extra_note(full, capped)
                ),
            }
        } else {
            Next {
                code: "tell_user_fix",
                text: format!(
                    "Tell the user to go back to the chat that built the roof and ask it to fix the {open_now} open findings of the job (get_check lists them), then to check it again in a new chat. Fix rounds left: {}.{}",
                    cycle.fix_rounds_left,
                    extra_note(full, capped)
                ),
            }
        };
        let result = if passed {
            "passed"
        } else if incomplete {
            "incomplete"
        } else {
            "findings"
        };
        // ADR 0012: who reads `next` depends on how the check runs; the
        // codes stay, only the text changes.
        let next = match open.mode {
            None | Some(CheckMode::OtherChat) => next,
            Some(CheckMode::Subagent) => {
                let why = if passed {
                    "The check found nothing open.".to_string()
                } else if incomplete && full {
                    format!(
                        "The check is incomplete: the job's findings list is full (its check file keeps {MAX_FINDINGS_KEPT}), so this check could not report everything it found."
                    )
                } else if incomplete && capped && not_checked.is_empty() {
                    format!(
                        "The check is incomplete: it reported the {MAX_FINDINGS_PER_CHECK} findings one check may report and found more."
                    )
                } else if incomplete {
                    format!(
                        "The check is incomplete: it found nothing open, but could not check {}.{missing_text}",
                        not_checked_text
                    )
                } else if self.cycle.handed_over {
                    format!(
                        "{open_now} findings are still open after the {} fix rounds: the job is the user's now.{}",
                        self.fix_rounds(),
                        extra_note(full, capped)
                    )
                } else {
                    format!(
                        "{open_now} findings are open. Fix rounds left: {}.{}",
                        cycle.fix_rounds_left,
                        extra_note(full, capped)
                    )
                };
                Next {
                    code: next.code,
                    text: format!(
                        "{why} Answer the agent that started you in one line and nothing else: `check {result}: {open_now} open findings`. It reads get_check for the findings and the next step; do not tell the user anything else."
                    ),
                }
            }
            Some(CheckMode::SameChat) if passed => Next {
                code: next.code,
                text: "Tell the user the check found nothing open, and that it was made by the chat that built the roof, so it is not an independent check; they can ask for one in a new chat. The user reviews and accepts the job in Tectora.".into(),
            },
            Some(CheckMode::SameChat) if next.code == "tell_user_fix" => Next {
                code: next.code,
                text: format!(
                    "Fix the {open_now} open findings of the job yourself (get_check lists them): each one you can confirm on the drawing, named in its summary; leave one you believe is wrong and tell the user why; leave one the drawing cannot decide (it contradicts itself or lacks the value) open, with your question in the job notes, and tell the user; never bend the roof to it. Then check the job again the same way. Fix rounds left: {}.{}",
                    cycle.fix_rounds_left,
                    extra_note(full, capped)
                ),
            },
            // fix-r1 F8: the chat that built the roof is the one reading
            // this; it is never sent to another chat.
            Some(CheckMode::SameChat) if incomplete && full => Next {
                code: next.code,
                text: format!(
                    "Tell the user the check is incomplete: the job's findings list is full (its check file keeps {MAX_FINDINGS_KEPT}), so this check could not report everything it found and the job did not pass. No fix round was used and earlier findings stay as they were. The user should accept or revert the AI's changes in Tectora, which starts a new list; then check the job again the same way, here in this chat."
                ),
            },
            Some(CheckMode::SameChat) if incomplete && capped && not_checked.is_empty() => Next {
                code: next.code,
                text: format!(
                    "Tell the user the check is incomplete: it reported the {MAX_FINDINGS_PER_CHECK} findings one check may report and found more, so the job did not pass. No fix round was used and earlier findings stay as they were. Then check the job again the same way, here in this chat; the next check continues where this one stopped."
                ),
            },
            Some(CheckMode::SameChat) if incomplete => Next {
                code: next.code,
                text: format!(
                    "Tell the user the check is incomplete: it found nothing open, but could not check {}, so the job did not pass.{missing_text} No fix round was used and earlier findings stay as they were. Ask the user for what is missing (a readable roof plan, the values) and register it with set_evidence, then check the job again the same way, here in this chat.",
                    not_checked_text
                ),
            },
            Some(CheckMode::SameChat) if self.cycle.handed_over => Next {
                code: next.code,
                text: format!(
                    "Tell the user that {open_now} findings are still open after the {} fix rounds: the job is the user's now. No AI may change it until the user accepts or reverts the AI's changes in Tectora, or saves their own edit of the job there. Say too that this check was made by the chat that built the roof, so it was not independent.{}",
                    self.fix_rounds(),
                    extra_note(full, capped)
                ),
            },
            Some(CheckMode::SameChat) => next,
        };
        Ok(FinishOutcome {
            result,
            findings_open: open_now,
            derived,
            derived_left_out,
            cycle,
            next,
        })
    }

    /// Whether the job (`design`, `files`: its digests now; `project`'s
    /// evidence, [`evidence_matches`]) is
    /// what the check that found `f` started on; an unknown design is
    /// never unchanged. Without the check's record (a file from
    /// elsewhere: `trim` keeps the record of every open finding) nothing
    /// shows a change, so it counts as unchanged (fail closed, ARCH-002).
    fn unchanged_since(
        &self,
        f: &Finding,
        design: &str,
        project: &crate::model::Project,
        files: &str,
    ) -> bool {
        self.checks
            .iter()
            .find(|c| c.check.seq == f.check)
            .is_none_or(|c| {
                !c.check.design_digest.is_empty()
                    && c.check.design_digest == design
                    && evidence_matches(&c.check.evidence_digest, project)
                    && c.check.files_digest == files
            })
    }

    /// An AI's `cancel_check` by client `by` in the chat (MCP server
    /// process) with the token `session` (fix-m1 BUG-3, fix-m2 NEW-2):
    /// the chat that started the check (the same client and the same
    /// token) may cancel at once; any other, also another chat of the same
    /// client app or a check whose file recorded no token, only once the
    /// check had no check-tool call for [`CANCEL_BY_OTHER_IDLE_MS`];
    /// before that refused `check_open` (wait, or ask the user, whose End
    /// check always works). Then as [`CheckFile::cancel`].
    pub fn cancel_by_ai(
        &mut self,
        now: u64,
        by: &str,
        session: &str,
        summary: &str,
    ) -> Result<u32, CheckError> {
        if let Some(o) = &self.open {
            let same_client =
                client_of(&o.actor) == client_of(&line(by, ACTOR)) || o.actor == check_actor_of(by);
            let own = same_client && !o.session.is_empty() && o.session == session;
            let idle = now.saturating_sub(o.last_call_ms);
            if !own && idle < CANCEL_BY_OTHER_IDLE_MS {
                return Err(CheckError::new(
                    "check_open",
                    format!(
                        "nothing was saved: the check was started by {} and is still working (its last call {} min ago); another client or chat, also another chat of the same app, may end it only after {} minutes without a call. Wait, or ask the user: they can end it in Tectora's AI tab",
                        o.actor,
                        minutes_since(o.last_call_ms, now),
                        CANCEL_BY_OTHER_IDLE_MS / 60_000
                    ),
                ));
            }
        }
        self.cancel(now, by, summary)
    }

    /// Ends the open check as `cancelled` by `by`: its findings stay,
    /// marked as from an unfinished check; no counter changes. Refused
    /// `check_none` when no check is open.
    pub fn cancel(&mut self, now: u64, by: &str, summary: &str) -> Result<u32, CheckError> {
        let Some(seq) = self.open.as_ref().map(|o| o.seq) else {
            return Err(refusal(
                "check_none",
                "no check of this job is open (get_check shows the last one)",
            ));
        };
        self.close(now, CheckEnd::Cancelled, Some(by), false, None);
        if let Some(e) = self.events.last_mut() {
            e.summary = line(summary, SUMMARY);
        }
        self.trim();
        Ok(seq)
    }

    /// The newest finished check, if its pass still counts: it passed and
    /// the user did not clear it ([`CheckFile::cleared_pass`]).
    pub fn standing_pass(&self) -> Option<&ClosedCheck> {
        self.checks
            .iter()
            .rev()
            .find(|c| c.end == CheckEnd::Finished)
            .filter(|c| c.result.as_ref().is_some_and(|r| r.passed))
            .filter(|c| self.cleared_pass != Some(c.check.seq))
    }

    /// Whether the standing pass is doubted: a later check was cancelled
    /// or expired after finding an error or a warning that is not archived
    /// (fix-m1 BUG-3) and that the user did not dismiss (fix-m2 S4).
    pub fn pass_doubted(&self) -> bool {
        self.standing_pass().is_some_and(|pass| {
            self.checks.iter().any(|c| {
                c.check.seq > pass.check.seq
                    && matches!(c.end, CheckEnd::Cancelled | CheckEnd::Expired)
                    && self.findings.iter().any(|f| {
                        f.check == c.check.seq
                            && !f.archived
                            && matches!(f.severity, Severity::Error | Severity::Warning)
                            && f.decision
                                .as_ref()
                                .is_none_or(|d| d.decision != DecisionKind::Dismissed)
                    })
            })
        })
    }

    /// Before the user's Accept or Revert all archives the findings: a
    /// doubted pass ([`CheckFile::pass_doubted`]) is cleared for good, so
    /// archiving the finding that doubted it never brings `passed` back
    /// (fix-m2 NEW-3); the state is then `none`, as after a finished check
    /// with findings. A pass nothing doubted stays.
    pub fn clear_doubted_pass(&mut self) {
        if self.pass_doubted() {
            self.cleared_pass = self.standing_pass().map(|c| c.check.seq);
        }
    }

    /// The user accepted the job's changes: the cycle starts again and its
    /// findings are archived; an open check stays open.
    pub fn on_accept(&mut self, now: u64) {
        self.clear_doubted_pass();
        self.undo_unrestored = false;
        let open = self.open.as_ref().map(|o| o.seq);
        for f in &mut self.findings {
            if Some(f.check) != open {
                f.archived = true;
            }
        }
        self.cycle = Cycle {
            since_ms: now,
            ..Cycle::default()
        };
        self.push_event(now, crate::store::USER_ACTOR, EventKind::Accepted, None, "");
        self.trim();
    }

    /// Whether the user's Accept at `accepted_ms` (the review mark) came
    /// after everything this file records, so its reset was lost (the
    /// file could not be written then, ARCH-004): the next save applies
    /// it. A mark ahead of `now` (another clock) is never applied.
    pub fn accept_lost(&self, accepted_ms: u64, now: u64) -> bool {
        let last = self
            .events
            .iter()
            .map(|e| e.ts_ms)
            .chain(self.open.as_ref().map(|o| o.started_ms))
            .chain(self.checks.iter().map(|c| c.ended_ms))
            .fold(self.cycle.since_ms, u64::max);
        accepted_ms > last && accepted_ms <= now
    }

    /// The user saved their own edit of the job: a handed-over cycle ends,
    /// as with Accept (the user took the job over, ERR-002); true when it
    /// did. Anything else stays as it is.
    pub fn on_user_edit(&mut self, now: u64) -> bool {
        if !self.cycle.handed_over {
            return false;
        }
        let open = self.open.as_ref().map(|o| o.seq);
        for f in &mut self.findings {
            if Some(f.check) != open {
                f.archived = true;
            }
        }
        self.cycle = Cycle {
            since_ms: now,
            ..Cycle::default()
        };
        self.push_event(
            now,
            crate::store::USER_ACTOR,
            EventKind::UserEdited,
            None,
            "",
        );
        self.trim();
        true
    }

    /// The user reverted all of the AI's changes: an open check is
    /// cancelled, every finding archived, the cycle starts again.
    pub fn on_revert_all(&mut self, now: u64) {
        self.clear_doubted_pass();
        self.undo_unrestored = false;
        if self.open.is_some() {
            self.close(
                now,
                CheckEnd::Cancelled,
                Some(crate::store::USER_ACTOR),
                false,
                None,
            );
        }
        for f in &mut self.findings {
            f.archived = true;
        }
        self.cycle = Cycle {
            since_ms: now,
            ..Cycle::default()
        };
        self.push_event(
            now,
            crate::store::USER_ACTOR,
            EventKind::RevertedAll,
            None,
            "",
        );
        self.trim();
    }

    /// [`CheckFile::on_revert_all`] for the Revert all logged at
    /// `revert_ts` in the job's change log: what it archives and the cycle
    /// before it are kept for its Undo, one record per Revert all, at most
    /// [`MAX_REVERT_UNDOS`] (fix-m1 BUG-5, fix-m2 NEW-4). A Revert all
    /// whose findings need more than [`MAX_UNDO_RANGES`] ranges keeps a
    /// record marked `lost`.
    pub fn on_revert_all_undoable(&mut self, now: u64, revert_ts: Option<u64>) {
        let mut ids: Vec<u32> = self
            .findings
            .iter()
            .filter(|f| !f.archived)
            .map(|f| f.id)
            .collect();
        ids.sort_unstable();
        let mut findings: Vec<[u32; 2]> = Vec::new();
        for id in ids {
            match findings.last_mut() {
                Some(r) if r[1].checked_add(1) == Some(id) => r[1] = id,
                _ => findings.push([id, id]),
            }
        }
        let lost = findings.len() > MAX_UNDO_RANGES;
        if lost {
            findings.clear();
        }
        let cycle = self.cycle.clone();
        self.on_revert_all(now);
        if let Some(revert_ts_ms) = revert_ts {
            self.revert_undos.retain(|u| u.revert_ts_ms != revert_ts_ms);
            self.revert_undos.push(RevertUndo {
                revert_ts_ms,
                at_ms: self.events.last().map_or(now, |e| e.ts_ms),
                findings,
                cycle,
                lost,
            });
            self.cap_revert_undos();
        }
    }

    /// The user took back (Undo) the Revert all logged at `revert_ts`:
    /// the findings it archived are open again and the cycle is as it was,
    /// when nothing but later Revert alls happened to the check since (no
    /// other event after its own, no check open); its record goes either
    /// way. When nothing could be restored although archived error or
    /// warning findings exist (its record is gone or `lost`, or the check
    /// moved on), the state asks for a new check
    /// ([`CheckFile::undo_unrestored`]): the job is back, its findings may
    /// not be. A take-back of a revert that is not a Revert all of this
    /// file (newer than every dropped record) changes nothing. True when
    /// the file changed (fix-m1 BUG-5, fix-m2 NEW-4).
    pub fn on_take_back(&mut self, revert_ts: u64) -> bool {
        let found = self
            .revert_undos
            .iter()
            .position(|u| u.revert_ts_ms == revert_ts)
            .map(|i| self.revert_undos.remove(i));
        let restorable = found.as_ref().filter(|u| {
            !u.lost
                && self.open.is_none()
                && self
                    .events
                    .iter()
                    .filter(|e| e.ts_ms > u.at_ms)
                    .all(|e| e.kind == EventKind::RevertedAll)
        });
        if let Some(u) = restorable {
            for f in &mut self.findings {
                if u.findings.iter().any(|[a, b]| (*a..=*b).contains(&f.id)) {
                    f.archived = false;
                }
            }
            self.cycle = u.cycle.clone();
            return true;
        }
        let maybe_dropped = self.undo_dropped_ts.is_some_and(|d| revert_ts <= d);
        let archived_doubt = self
            .findings
            .iter()
            .any(|f| f.archived && matches!(f.severity, Severity::Error | Severity::Warning));
        if (found.is_some() || maybe_dropped) && archived_doubt && !self.undo_unrestored {
            self.undo_unrestored = true;
            return true;
        }
        found.is_some()
    }

    /// Moves the open check to the closed list.
    pub(super) fn close(
        &mut self,
        now: u64,
        end: CheckEnd,
        by: Option<&str>,
        design_changed: bool,
        result: Option<FinishRecord>,
    ) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        // Only an open check needs its chat's token (fix-m2 NEW-2).
        open.session.clear();
        // A finished check saw the job as it is (fix-m2 NEW-4).
        if end == CheckEnd::Finished {
            self.undo_unrestored = false;
        }
        if end != CheckEnd::Finished {
            for f in &mut self.findings {
                if f.check == open.seq {
                    f.unfinished_check = true;
                }
            }
        }
        let (kind, actor) = match end {
            CheckEnd::Finished => (EventKind::CheckFinished, open.actor.clone()),
            CheckEnd::Cancelled => (
                EventKind::CheckCancelled,
                by.unwrap_or(crate::store::ENGINE_ACTOR).to_string(),
            ),
            CheckEnd::Expired => (
                EventKind::CheckExpired,
                crate::store::ENGINE_ACTOR.to_string(),
            ),
        };
        let summary = result
            .as_ref()
            .map(|r| r.summary.clone())
            .unwrap_or_default();
        let seq = open.seq;
        self.checks.push(ClosedCheck {
            check: open,
            ended_ms: now,
            end,
            ended_by: by.map(|b| line(b, ACTOR)),
            design_changed,
            result,
        });
        self.push_event(now, &actor, kind, Some(seq), &summary);
    }

    /// A new cycle: counters back to 0, the old cycle's findings archived.
    fn reset_cycle(&mut self, now: u64) {
        for f in &mut self.findings {
            f.archived = true;
        }
        self.cycle = Cycle {
            since_ms: now,
            ..Cycle::default()
        };
    }

    pub(super) fn push_event(
        &mut self,
        now: u64,
        actor: &str,
        kind: EventKind,
        check: Option<u32>,
        summary: &str,
    ) {
        self.events.push(CheckEvent {
            ts_ms: now,
            actor: line(actor, ACTOR),
            kind,
            check,
            summary: line(summary, SUMMARY),
        });
    }

    /// Keeps the lists within their limits: the newest checks (but the
    /// record of a check an open finding, or one the user dismissed, was
    /// found by goes last, so
    /// cancelled checks cannot erase what "unchanged since" compares,
    /// ARCH-002) and events, the stored roof check only of the open and
    /// the newest closed check;
    /// of the findings, archived ones go first, then those of unfinished
    /// checks, then the oldest that are not open. An open finding and one
    /// of the open check are never dropped (BUG-004): `report` and
    /// `finish` keep within the limit instead.
    ///
    /// The user's "allow another round" caps `extra_rounds` at
    /// [`MAX_EXTRA_ROUNDS`] ([`CheckFile::allow_round`]), and the open
    /// findings of every round are kept, so more rounds mean fewer
    /// findings per check. [`MAX_CHECKS_KEPT`] is above the most checks a
    /// cycle can have with open findings, so the record of every open
    /// finding's check is kept (decisions PR B 2).
    pub fn trim(&mut self) {
        while self.checks.len() > MAX_CHECKS_KEPT {
            let i = self
                .checks
                .iter()
                .position(|c| {
                    !self
                        .findings
                        .iter()
                        .any(|f| f.check == c.check.seq && self.may_be_open(f))
                })
                .unwrap_or(0);
            self.checks.remove(i);
        }
        let newest = self.checks.len().saturating_sub(1);
        for c in self.checks.iter_mut().take(newest) {
            c.check.roof_check = None;
        }
        if self.events.len() > MAX_EVENTS {
            let cut = self.events.len() - MAX_EVENTS;
            self.events.drain(..cut);
        }
        let open = self.open.as_ref().map(|o| o.seq);
        for pass in 0..3 {
            while self.findings.len() > MAX_FINDINGS_KEPT {
                let Some(i) = self.findings.iter().position(|f| {
                    Some(f.check) != open
                        && !self.is_open_finding(f)
                        && match pass {
                            0 => f.archived,
                            1 => f.unfinished_check,
                            _ => true,
                        }
                }) else {
                    break;
                };
                self.findings.remove(i);
            }
        }
        if self.unsure_confirmed.len() > MAX_READINGS {
            let cut = self.unsure_confirmed.len() - MAX_READINGS;
            self.unsure_confirmed.drain(..cut);
        }
    }
}

/// What a finish's `next` adds for a check whose report was refused for
/// the file's limit (`full`) or the per-check limit (`capped`).
fn extra_note(full: bool, capped: bool) -> &'static str {
    if full {
        FULL_NOTE
    } else if capped {
        CAPPED_NOTE
    } else {
        ""
    }
}

/// The client of an actor: its name without the role suffix ` (check)`.
pub fn client_of(actor: &str) -> &str {
    actor.strip_suffix(" (check)").unwrap_or(actor)
}

/// The actor client `client` checks as (the MCP server's `check_actor`).
fn check_actor_of(client: &str) -> String {
    let base: String = client.chars().take(crate::edit::MAX_ACTOR_CHARS).collect();
    line(&format!("{base} (check)"), ACTOR)
}

/// The `check_unknown` refusal of `check_id`.
pub fn unknown_check(check_id: &str) -> CheckError {
    unknown_check_beside(check_id, &[])
}

/// The `check_unknown` refusal of `check_id` when the check files of
/// `jobs` could not be read: it may be one of theirs (ARCH-005).
pub fn unknown_check_beside(check_id: &str, jobs: &[String]) -> CheckError {
    /// Most jobs the text names.
    const NAMED: usize = 5;
    let beside = if jobs.is_empty() {
        String::new()
    } else {
        let more = jobs.len().saturating_sub(NAMED);
        format!(
            "; the check files of the jobs {}{} could not be read, so it may be the check of one of them: tell the user",
            jobs.iter()
                .take(NAMED)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        )
    };
    refusal(
        "check_unknown",
        format!(
            "no check has the id `{}`; pass the `check_id` start_check gave you, or start a check with start_check{beside}",
            line(check_id, HANDLE)
        ),
    )
}

/// Whether `check_id` has the shape of a handle [`CheckFile::start`]
/// gives out: `c<number>-<8 hex digits>`.
pub fn is_handle(check_id: &str) -> bool {
    let Some((seq, hex)) = check_id.split_once('-') else {
        return false;
    };
    seq.strip_prefix('c')
        .is_some_and(|n| !n.is_empty() && n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit()))
        && hex.len() == 8
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A finding the server derived (filled in by the caller).
fn derived_finding(item: ChecklistItem, code: &str, summary: String) -> Finding {
    Finding {
        id: 0,
        check: 0,
        ts_ms: 0,
        actor: crate::store::ENGINE_ACTOR.into(),
        source: FindingSource::Server,
        checklist: item,
        about: None,
        code: Some(code.into()),
        severity: Severity::Warning,
        summary: line(&summary, SUMMARY),
        detail: String::new(),
        target: FindingTarget::default(),
        drawing: None,
        expected: None,
        actual: None,
        unit: None,
        decision: None,
        recheck: None,
        archived: false,
        unfinished_check: false,
    }
}

/// The scale measured from the scale answer's dimensions against the
/// evidence's roof plan (the answer's `sheet`, else the first roof plan
/// with a scale) and against each other: one `scale_mismatch` when either
/// differs by more than [`SCALE_TOLERANCE`].
fn scale_mismatch(a: &ChecklistAnswer, sheets: &[crate::model::EvidenceSheet]) -> Option<Finding> {
    let measured: Vec<f64> = a
        .dimensions
        .iter()
        .filter(|d| d.written_m > 0.0 && d.sheet_mm > 0.0)
        .map(|d| d.written_m * 1000.0 / d.sheet_mm)
        .filter(|s| s.is_finite())
        .collect();
    let registered = a
        .sheet
        .and_then(|s| sheets.get(s))
        .filter(|s| s.role == SheetRole::RoofPlan)
        .and_then(|s| s.scale)
        .or_else(|| {
            sheets
                .iter()
                .find(|s| s.role == SheetRole::RoofPlan && s.scale.is_some())
                .and_then(|s| s.scale)
        });
    let off = |x: f64, of: f64| of > 0.0 && ((x - of) / of).abs() > SCALE_TOLERANCE;
    let between = measured
        .iter()
        .any(|x| measured.iter().any(|y| off(*x, *y)));
    let worst = registered.and_then(|r| {
        measured
            .iter()
            .copied()
            .filter(|x| off(*x, r))
            .max_by(|x, y| (x - r).abs().total_cmp(&(y - r).abs()))
    });
    if !between && worst.is_none() {
        return None;
    }
    let list = measured
        .iter()
        .map(|s| format!("1:{s:.1}"))
        .collect::<Vec<_>>()
        .join(", ");
    let summary = match registered {
        Some(r) => format!(
            "scale_mismatch: the checker measured the roof plan at {list}, the evidence registers 1:{r}."
        ),
        None => format!("scale_mismatch: the checker's dimensions give different scales: {list}."),
    };
    let mut f = derived_finding(ChecklistItem::Scale, "scale_mismatch", summary);
    // A scale outside the stored range (a slip in `sheet_mm`) is named in
    // the summary only: the file never takes it (ERR-001).
    f.expected = registered
        .or(measured.first().copied())
        .filter(|x| in_range(*x));
    f.actual = worst.or(measured.last().copied()).filter(|x| in_range(*x));
    if let Some(s) = a.sheet.filter(|s| *s < sheets.len()) {
        f.target.sheet = Some(s);
        if let Some(sheet) = sheets.get(s) {
            f.target.was.sheet = Some(SheetWas::of(sheet));
        }
    }
    Some(f)
}

/// The input with every number checked (`out_of_range`) and every text
/// cleaned and cut.
fn validated(mut input: FinishInput) -> Result<FinishInput, CheckError> {
    let range = |what: String| {
        refusal(
            "out_of_range",
            format!(
                "{what} must be a finite number within ±{}",
                crate::model::MAX_ABS_VALUE
            ),
        )
    };
    input.summary = line(&input.summary, SUMMARY);
    if input.checklist.len() > 4 * CHECKLIST.len() {
        return Err(refusal("out_of_range", "too many checklist answers"));
    }
    // One answer per item: the first counts.
    let mut seen = Vec::new();
    input.checklist.retain(|a| {
        let first = !seen.contains(&a.item);
        seen.push(a.item);
        first
    });
    for a in &mut input.checklist {
        a.note = notes(&a.note, NOTE);
        if a.dimensions.len() > MAX_DIMENSIONS {
            return Err(refusal(
                "out_of_range",
                format!("at most {MAX_DIMENSIONS} dimensions"),
            ));
        }
        for d in &a.dimensions {
            if !in_range(d.written_m) || !in_range(d.sheet_mm) {
                return Err(range("`dimensions`".into()));
            }
        }
        if a.sheet
            .is_some_and(|s| s > crate::model::MAX_EVIDENCE_SHEETS)
        {
            return Err(refusal(
                "out_of_range",
                "`sheet` is not a sheet of the evidence",
            ));
        }
        if a.counted.is_some_and(|c| {
            c.dormers > MAX_COUNTED || c.windows > MAX_COUNTED || c.chimneys > MAX_COUNTED
        }) {
            return Err(refusal("out_of_range", "`counted` is out of range"));
        }
        // Only the scale is measured from dimensions.
        if a.item != ChecklistItem::Scale {
            a.dimensions.clear();
        }
    }
    if input.readings.len() > 2 * MAX_READINGS {
        return Err(refusal("out_of_range", "too many readings"));
    }
    for r in &mut input.readings {
        if r.value.is_some_and(|v| !in_range(v)) {
            return Err(range(format!("the value of reading {}", r.id)));
        }
        r.note = notes(&r.note, NOTE);
        r.text = line(&r.text, READING_TEXT);
    }
    if input.rechecked.len() > MAX_FINDINGS_KEPT * 2 {
        return Err(refusal("out_of_range", "too many rechecked answers"));
    }
    for r in &mut input.rechecked {
        r.note = notes(&r.note, NOTE);
    }
    Ok(input)
}
