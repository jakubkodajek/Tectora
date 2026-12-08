//! What `get_check` (and later the app) shows of a job's check: the
//! state, the open check without its handle, the cycle, the findings with
//! their target state, the unsure readings and the events.

use serde::Serialize;

use super::*;
use crate::model::Project;

/// The open check as `get_check` shows it: never its `check_id` (only
/// `start_check` gives the handle).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OpenView {
    pub seq: u32,
    pub round: u32,
    pub actor: String,
    pub summary: String,
    pub started_ms: u64,
    pub last_call_ms: u64,
    pub idle_ms: u64,
    pub expires_ms: u64,
    /// How the checker said it runs; left out when not stated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<CheckMode>,
}

/// An event with the mode of its check, joined from the kept checks when
/// the status is built (nothing more is stored on an event).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventView {
    #[serde(flatten)]
    pub event: CheckEvent,
    /// The mode of the event's check, when the check is kept and stated
    /// one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<CheckMode>,
}

impl std::ops::Deref for EventView {
    type Target = CheckEvent;

    fn deref(&self) -> &CheckEvent {
        &self.event
    }
}

/// A finding with how its target stands in the job now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FindingView {
    #[serde(flatten)]
    pub finding: Finding,
    pub target_state: TargetState,
    /// Whether it counts as open in the cycle.
    pub open: bool,
    /// Where the app marks it in the plan; `null` for a finding without a
    /// place (the job as a whole, a sheet).
    pub mark: Option<Mark>,
}

/// Where the app draws a finding or an unsure reading in the plan,
/// computed here (no roof math in the app): a wall's midpoint, an
/// object's position, a reading's wall; a target no longer in the job at
/// its snapshot's position. `at` is finite and within
/// [`crate::model::MAX_COORD`], m.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectTarget>,
    pub at: [f64; 2],
}

/// A reading the builder marked unsure.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnsureView {
    pub reading: u32,
    pub kind: &'static str,
    pub value: f64,
    pub text: String,
    pub note: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<usize>,
    /// The pitch group of an area by pitch, degrees (fix-b1 K4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    /// The user confirmed this very value (not a reading that got its id
    /// again after a revert).
    pub confirmed: bool,
    /// Its wall's mark in the plan; `null` for a reading without a wall.
    pub mark: Option<Mark>,
}

/// The newest closed check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LastCheckView {
    pub seq: u32,
    pub actor: String,
    pub end: CheckEnd,
    pub ended_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_by: Option<String>,
    pub summary: String,
    pub design_changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<FinishRecordView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roof_check: Option<StoredRoofCheck>,
    /// How the checker said it ran; left out when not stated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<CheckMode>,
}

/// A finished check's record as `get_check` shows it: the record and,
/// after an incomplete check, the items it did not count as checked
/// ([`FinishRecord::not_checked`]; left out when empty).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FinishRecordView {
    #[serde(flatten)]
    pub record: FinishRecord,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_checked: Vec<NotChecked>,
}

impl FinishRecordView {
    pub fn new(record: FinishRecord) -> Self {
        let not_checked = record.not_checked();
        Self {
            record,
            not_checked,
        }
    }
}

impl std::ops::Deref for FinishRecordView {
    type Target = FinishRecord;
    fn deref(&self) -> &FinishRecord {
        &self.record
    }
}

/// The whole state of a job's check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckStatus {
    pub id: String,
    /// `open`, `fix`, `handed_over`, `incomplete`, `passed` or `none`.
    pub state: &'static str,
    pub open: Option<OpenView>,
    /// The job (its design or its evidence) changed since the open
    /// check started; with no check open, since the last check that
    /// passed (its drawings too), which then no longer counts as passed
    /// (fix-m1 BUG-2).
    pub design_changed: bool,
    pub cycle: CycleView,
    /// `wait`, `fix_and_recheck`, `hand_to_user`, `check_again` or
    /// `none`.
    pub next: &'static str,
    pub findings_open: usize,
    pub findings: Vec<FindingView>,
    pub unsure: Vec<UnsureView>,
    pub last_check: Option<LastCheckView>,
    pub events: Vec<EventView>,
    /// How the check file read: `none` (no file), `ok`, `damaged`
    /// (reads as no check), `newer` (a newer Tectora's, left alone),
    /// `unreadable` (the system could not read it; left alone).
    pub file: &'static str,
    /// The check state could not be updated after the user's act: shown
    /// until the reset is applied (the store's marker beside the check
    /// file); `null` when there is none.
    pub notice: Option<Notice>,
    /// Whether the check was independent (its checker did not have the
    /// builder's context, as declared: `subagent`, `other_chat`) or not
    /// (`same_chat`): of the open check, else of the newest finished
    /// check; left out when that check stated no mode (ADR 0012).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub independent: Option<bool>,
    /// The mode [`CheckStatus::independent`] is of, for the short form
    /// (`get_check` shows it on `open`, `last_check` and the events).
    #[serde(skip)]
    pub mode: Option<CheckMode>,
}

/// The short form `get_review` and a saved write carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckSummary {
    pub state: &'static str,
    pub findings_open: usize,
    pub fix_rounds_left: u32,
    pub handed_over: bool,
    /// As [`CheckStatus::independent`]; left out when not stated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub independent: Option<bool>,
    /// How that check ran, as its checker declared it (`subagent`,
    /// `same_chat`, `other_chat`); left out when not stated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<CheckMode>,
}

impl CheckStatus {
    pub fn summary(&self) -> CheckSummary {
        CheckSummary {
            state: self.state,
            findings_open: self.findings_open,
            fix_rounds_left: self.cycle.fix_rounds_left,
            handed_over: self.cycle.handed_over,
            independent: self.independent,
            mode: self.mode,
        }
    }
}

/// Whether `project` differs from what the open check `o` started on
/// (an empty digest is unknown and never counts as a change).
pub fn design_changed(o: &OpenCheck, project: &Project) -> bool {
    let design = crate::snapshot::input_digest(project);
    (!o.design_digest.is_empty() && o.design_digest != design)
        || (!o.evidence_digest.is_empty() && !evidence_matches(&o.evidence_digest, project))
}

/// The status of job `id` from its check file as read and the job now
/// (`None` when it cannot be read), at `now`. An expired check is shown
/// as expired; nothing is written. The drawings are unknown here
/// ([`status_with_files`]).
pub fn status(id: &str, read: CheckRead, project: Option<&Project>, now: u64) -> CheckStatus {
    status_with_files(id, read, project, "", now)
}

/// Whether `project` (and `files`, the digest of its drawings now; ""
/// unknown) differs from what check `c` started on.
fn changed_since(c: &OpenCheck, project: &Project, files: &str) -> bool {
    design_changed(c, project)
        || (!c.files_digest.is_empty() && !files.is_empty() && c.files_digest != files)
}

/// [`status`] with `files`, the digest of the job's drawings now
/// ([`files_digest`]; "" unknown): a pass whose job changed since is not
/// `passed` any more (`none`, `next: check_again`, `design_changed`,
/// fix-m1 BUG-2).
pub fn status_with_files(
    id: &str,
    read: CheckRead,
    project: Option<&Project>,
    files: &str,
    now: u64,
) -> CheckStatus {
    let file_state = match &read {
        CheckRead::Missing => "none",
        CheckRead::Bad(_) => "damaged",
        CheckRead::Newer(_) => "newer",
        CheckRead::Unreadable(_) => "unreadable",
        CheckRead::File(_) => "ok",
    };
    let mut file = read.file().unwrap_or_default();
    file.expire(now);
    let cycle = file.cycle_view();
    let findings_open = file.open_findings().count();
    let finished = file
        .checks
        .iter()
        .rev()
        .find(|c| c.end == CheckEnd::Finished);
    // A pass the user's Accept or Revert all cleared does not count
    // (fix-m2 NEW-3).
    let last_finished_passed = file.standing_pass().is_some();
    // The newest finished check of this cycle ended incomplete: what
    // `finish_check` said next holds, also after a fix round.
    let incomplete = finished.filter(|c| {
        c.ended_ms >= file.cycle.since_ms && c.result.as_ref().is_some_and(|r| r.incomplete)
    });
    // A pass of a job that changed since says nothing about it now.
    let pass_changed = last_finished_passed
        && project.is_some_and(|p| finished.is_some_and(|c| changed_since(&c.check, p, files)));
    // Nor does one a later check contradicts: it was cancelled or expired
    // after finding an error or a warning (fix-m1 BUG-3).
    let pass_doubted = file.pass_doubted();
    let state = if file.open.is_some() {
        "open"
    } else if file.cycle.handed_over {
        "handed_over"
    } else if incomplete.is_some() {
        "incomplete"
    } else if file.cycle.checks_finished > 0 || findings_open > 0 {
        "fix"
    } else if last_finished_passed && !pass_changed && !pass_doubted && !file.undo_unrestored {
        "passed"
    } else {
        "none"
    };
    // An Undo of a Revert all brought back a job without its findings
    // (fix-m2 NEW-4).
    let check_again = state == "none" && (pass_changed || pass_doubted || file.undo_unrestored);
    let next = match state {
        _ if check_again => "check_again",
        "open" => "wait",
        "handed_over" => "hand_to_user",
        "fix" => "fix_and_recheck",
        // Its findings list was full: the user accepts or reverts.
        "incomplete" if incomplete.is_some_and(|c| c.check.findings_full) => "hand_to_user",
        "incomplete" => "check_again",
        _ => "none",
    };
    let open = file.open.as_ref().map(|o| OpenView {
        seq: o.seq,
        round: file.cycle.checks_finished.saturating_add(1),
        actor: o.actor.clone(),
        summary: o.summary.clone(),
        started_ms: o.started_ms,
        last_call_ms: o.last_call_ms,
        idle_ms: now.saturating_sub(o.last_call_ms),
        expires_ms: CheckFile::expires_ms(o),
        mode: o.mode,
    });
    let design_changed = match (&file.open, project) {
        (Some(o), Some(p)) => design_changed(o, p),
        _ => state == "none" && pass_changed,
    };
    let findings = file
        .findings
        .iter()
        .map(|f| FindingView {
            finding: f.clone(),
            target_state: f.target.state(project),
            open: file.is_open_finding(f),
            mark: project.and_then(|p| f.target.mark(p)),
        })
        .collect();
    let unsure = project
        .and_then(|p| p.evidence.as_ref())
        .map(|e| {
            e.readings
                .iter()
                .filter(|r| r.unsure)
                .map(|r| UnsureView {
                    reading: r.id,
                    kind: r.kind.code(),
                    value: r.value,
                    text: r.text.clone(),
                    note: r.note.clone(),
                    part: r.part,
                    wall: r.wall,
                    sheet: r.sheet,
                    pitch_deg: r.pitch_deg.filter(|p| p.is_finite()),
                    confirmed: file.unsure_confirmed.iter().any(|u| u.matches(r)),
                    mark: project.and_then(|p| reading_mark(p, r.part, r.wall)),
                })
                .collect()
        })
        .unwrap_or_default();
    let last_check = file.checks.last().map(|c| LastCheckView {
        seq: c.check.seq,
        actor: c.check.actor.clone(),
        end: c.end,
        ended_ms: c.ended_ms,
        ended_by: c.ended_by.clone(),
        summary: c
            .result
            .as_ref()
            .map_or_else(|| c.check.summary.clone(), |r| r.summary.clone()),
        design_changed: c.design_changed,
        result: c.result.clone().map(FinishRecordView::new),
        roof_check: c.check.roof_check.clone(),
        mode: c.check.mode,
    });
    let mode = match &file.open {
        Some(o) => o.mode,
        None => finished.and_then(|c| c.check.mode),
    };
    let independent = mode.map(CheckMode::independent);
    let mode_of = |seq: u32| {
        file.open
            .iter()
            .chain(file.checks.iter().map(|c| &c.check))
            .find(|c| c.seq == seq)
            .and_then(|c| c.mode)
    };
    let events = file
        .events
        .iter()
        .map(|e| EventView {
            event: e.clone(),
            mode: e.check.and_then(mode_of),
        })
        .collect();
    CheckStatus {
        id: id.to_string(),
        state,
        open,
        design_changed,
        cycle,
        next,
        findings_open,
        findings,
        unsure,
        last_check,
        events,
        file: file_state,
        notice: None,
        independent,
        mode,
    }
}
