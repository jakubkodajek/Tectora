//! The check session (ADR 0011): a second AI, the checker, checks a job
//! the builder made, through plain MCP tools. `start_check` opens a
//! session and hands out a `check_id`; while it is open every AI write to
//! the job is refused; the checker reports findings and closes the
//! session with `finish_check`, whose answers make a pass without testing
//! impossible to submit. At most [`FIX_ROUNDS`] fix rounds by the builder,
//! then the rest is the user's.
//!
//! The state lives beside the job in `.activity/<id>.check.json`
//! ([`CheckFile`], its own [`FORMAT`]); the job file format does not
//! change. This module holds the types, the limits, the fixed checklist,
//! the finding targets and the state machine as pure functions over
//! `(CheckFile, now_ms, input)`; `store/check.rs` holds the file, the lock
//! and the hooks into the store.
//!
//! The file is untrusted input (another program, an older or newer
//! Tectora, a hand edit): [`CheckFile::from_bytes`] reads anything that is
//! not a well-formed file of this format within the limits as **no
//! check**, so a damaged file never locks a job (fail open).

use serde::{Deserialize, Serialize};

mod checklist;
mod rules;
mod status;
mod targets;

pub use checklist::*;
pub use rules::*;
pub use status::*;
pub use targets::*;

use crate::model::MAX_ABS_VALUE;
use crate::model::{MAX_READINGS, ReadingKind};

/// The check file's own format version.
pub const FORMAT: u32 = 1;
/// Largest check file read, bytes; a larger one reads as no check.
pub const MAX_CHECK_FILE: u64 = 2 * 1024 * 1024;
/// An open check with no check-tool call for this long is expired (Q3).
pub const CHECK_IDLE_MS: u64 = 30 * 60 * 1000;
/// An open check older than this is expired, however busy (Q3).
pub const CHECK_MAX_MS: u64 = 2 * 60 * 60 * 1000;
/// Fix rounds the builder has before the job goes to the user (Q5).
pub const FIX_ROUNDS: u32 = 2;
/// Most extra fix rounds the user may allow in one cycle.
pub const MAX_EXTRA_ROUNDS: u32 = 20;
/// Most findings one check may report.
pub const MAX_FINDINGS_PER_CHECK: usize = 50;
/// Most findings a file keeps (archived and older ones go first).
pub const MAX_FINDINGS_KEPT: usize = 200;
/// Most closed checks a file keeps, newest last.
pub const MAX_CHECKS_KEPT: usize = 20;
/// Most events a file keeps, newest last (display only).
pub const MAX_EVENTS: usize = 100;
/// Most deterministic-check items stored with a check (non-ok ones).
pub const MAX_STORED_ITEMS: usize = 200;
/// Most dimensions of the scale answer.
pub const MAX_DIMENSIONS: usize = 10;
/// Longest finding detail, characters.
pub const MAX_DETAIL_CHARS: usize = 2000;
/// Longest note of an answer, characters.
pub const MAX_NOTE_CHARS: usize = 1000;
/// Longest code-like text (`about`, a derived finding's code, an item
/// code), characters.
pub const MAX_CODE_CHARS: usize = 64;
/// Longest actor name in the file (a client's name plus " (check)").
pub const MAX_CHECK_ACTOR_CHARS: usize = crate::edit::MAX_ACTOR_CHARS + 10;
/// Longest check handle or digest, characters.
pub const MAX_HANDLE_CHARS: usize = 40;
/// Highest check number and finding id; counters never pass it.
pub const MAX_COUNTER: u32 = u32::MAX / 2;
/// Most dormers, windows or chimneys a checker may count.
pub const MAX_COUNTED: u32 = 100_000;

/// Why a check operation was refused: a stable `code` (`check_open`,
/// `finding_target`, `checklist_incomplete`, …) and an English sentence
/// for the AI. Shown as `code: detail`, as every coded MCP refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    pub code: &'static str,
    pub detail: String,
}

impl CheckError {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        CheckError {
            code,
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for CheckError {}

impl From<crate::store::StoreError> for CheckError {
    fn from(e: crate::store::StoreError) -> Self {
        CheckError {
            code: e.code(),
            detail: e.to_string(),
        }
    }
}

impl From<CheckError> for String {
    fn from(e: CheckError) -> String {
        e.to_string()
    }
}

/// The whole check file of a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckFile {
    pub format: u32,
    /// The number the next check gets; only goes up, never reused.
    pub next_check: u32,
    /// The id the next finding gets; only goes up, never reused.
    pub next_finding: u32,
    /// The fix-round counters: explicit fields, never a walk over a list
    /// (lesson 2026-11-24).
    pub cycle: Cycle,
    /// The open check, at most one per job.
    #[serde(default)]
    pub open: Option<OpenCheck>,
    /// Closed checks, newest last, at most [`MAX_CHECKS_KEPT`].
    #[serde(default)]
    pub checks: Vec<ClosedCheck>,
    /// At most [`MAX_FINDINGS_KEPT`].
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// The user's confirmations of unsure readings (written by the app).
    #[serde(default)]
    pub unsure_confirmed: Vec<UnsureConfirmed>,
    /// What happened, for display only, at most [`MAX_EVENTS`].
    #[serde(default)]
    pub events: Vec<CheckEvent>,
}

impl Default for CheckFile {
    fn default() -> Self {
        CheckFile {
            format: FORMAT,
            next_check: 1,
            next_finding: 1,
            cycle: Cycle::default(),
            open: None,
            checks: Vec::new(),
            findings: Vec::new(),
            unsure_confirmed: Vec::new(),
            events: Vec::new(),
        }
    }
}

/// The counters of the current cycle (check, fix round, check, …).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cycle {
    /// Finished checks of this cycle that ended with open findings.
    pub checks_finished: u32,
    /// Fix rounds the user allowed beyond [`FIX_ROUNDS`].
    #[serde(default)]
    pub extra_rounds: u32,
    /// The fix rounds are used: AI writes and new checks are refused until
    /// the user accepts, reverts all or allows another round.
    #[serde(default)]
    pub handed_over: bool,
    /// When this cycle began.
    #[serde(default)]
    pub since_ms: u64,
}

/// The open check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenCheck {
    pub seq: u32,
    /// The handle `c<seq>-<8 hex>`; a handle, not a secret.
    pub check_id: String,
    /// `<client> (check)`.
    pub actor: String,
    pub started_ms: u64,
    pub last_call_ms: u64,
    /// `snapshot::input_digest` of the job at the start ("" = unknown).
    #[serde(default)]
    pub design_digest: String,
    /// Digest of the job's evidence at the start ("" = unknown).
    #[serde(default)]
    pub evidence_digest: String,
    pub summary: String,
    /// The deterministic check's compact result at the start.
    #[serde(default)]
    pub roof_check: Option<StoredRoofCheck>,
}

/// How a check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckEnd {
    Finished,
    Cancelled,
    Expired,
}

impl CheckEnd {
    pub fn code(self) -> &'static str {
        match self {
            CheckEnd::Finished => "finished",
            CheckEnd::Cancelled => "cancelled",
            CheckEnd::Expired => "expired",
        }
    }
}

/// A closed check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClosedCheck {
    #[serde(flatten)]
    pub check: OpenCheck,
    pub ended_ms: u64,
    pub end: CheckEnd,
    /// Who ended a cancelled check.
    #[serde(default)]
    pub ended_by: Option<String>,
    /// The job changed during the check.
    #[serde(default)]
    pub design_changed: bool,
    /// The checker's answers of a finished check.
    #[serde(default)]
    pub result: Option<FinishRecord>,
}

/// What a finished check answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishRecord {
    pub passed: bool,
    pub summary: String,
    pub checklist: Vec<ChecklistAnswer>,
    /// Readings re-read with a value, and those the checker could not read.
    #[serde(default)]
    pub readings_reread: u32,
    #[serde(default)]
    pub readings_cannot_read: u32,
    /// Findings this check reported or the server derived.
    #[serde(default)]
    pub findings: u32,
}

/// The answer to one checklist item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChecklistAnswer {
    pub item: ChecklistItem,
    pub result: AnswerResult,
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<Dimension>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<Counted>,
}

/// `ok`, `finding` or `cannot_check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerResult {
    Ok,
    Finding,
    CannotCheck,
}

/// A written dimension and its drawn length on the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub written_m: f64,
    pub sheet_mm: f64,
}

/// What the checker counted on the roof plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    pub dormers: u32,
    pub windows: u32,
    pub chimneys: u32,
}

/// Who found a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingSource {
    /// The checker reported it.
    Checker,
    /// The server derived it from the checker's answers at finish.
    Server,
}

/// How bad a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The roof contradicts the drawing.
    Error,
    /// Probably wrong, or cannot be verified.
    Warning,
    Note,
}

/// The unit of a finding's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    M,
    M2,
    Deg,
    Count,
}

/// The user's answer to a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    Confirmed,
    Dismissed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub decision: DecisionKind,
    pub ts_ms: u64,
}

/// A later check's answer to a finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recheck {
    pub check: u32,
    pub resolved: bool,
    #[serde(default)]
    pub note: String,
}

/// Where in a drawing a finding was seen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawingRef {
    pub file: String,
    #[serde(default)]
    pub page: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_sheet_mm: Option<[f64; 2]>,
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: u32,
    /// The check (seq) that reported it.
    pub check: u32,
    pub ts_ms: u64,
    pub actor: String,
    pub source: FindingSource,
    pub checklist: ChecklistItem,
    /// A roof-check item code the finding is about.
    #[serde(default)]
    pub about: Option<String>,
    /// A derived finding's code: `reading_mismatch`, `count_mismatch`,
    /// `scale_mismatch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub severity: Severity,
    /// One sentence, shown to the user as is.
    pub summary: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub target: FindingTarget,
    #[serde(default)]
    pub drawing: Option<DrawingRef>,
    #[serde(default)]
    pub expected: Option<f64>,
    #[serde(default)]
    pub actual: Option<f64>,
    #[serde(default)]
    pub unit: Option<Unit>,
    #[serde(default)]
    pub decision: Option<Decision>,
    #[serde(default)]
    pub recheck: Option<Recheck>,
    /// Its cycle ended (Accept, Revert all, a passed check).
    #[serde(default)]
    pub archived: bool,
    /// Its check was cancelled or expired: it does not count as open.
    #[serde(default)]
    pub unfinished_check: bool,
}

/// The user's confirmation of an unsure reading, with what it confirmed:
/// it never applies to another reading that got the id after a revert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnsureConfirmed {
    pub reading: u32,
    pub was: ReadingWas,
    pub ts_ms: u64,
}

/// What happened in the check file, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    CheckStarted,
    CheckFinished,
    CheckCancelled,
    CheckExpired,
    /// The user accepted: the cycle was reset.
    Accepted,
    /// The user reverted all: the cycle was reset.
    RevertedAll,
    RoundAllowed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckEvent {
    pub ts_ms: u64,
    pub actor: String,
    pub kind: EventKind,
    #[serde(default)]
    pub check: Option<u32>,
    #[serde(default)]
    pub summary: String,
}

/// The deterministic check (`check_roof`) at the start, compact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredRoofCheck {
    pub status: String,
    pub counts: StoredCounts,
    /// The items that are not `ok`, at most [`MAX_STORED_ITEMS`].
    #[serde(default)]
    pub items: Vec<StoredItem>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredCounts {
    pub ok: u64,
    pub warning: u64,
    pub cannot_check: u64,
    pub unsure: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredItem {
    pub code: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What a check file read as.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckRead {
    /// No file: the job was never checked.
    Missing,
    /// Damaged, too large, not a regular file, out of its limits: no check.
    Bad(String),
    /// A newer Tectora's file: no check, and never overwritten.
    Newer(u64),
    File(Box<CheckFile>),
}

impl CheckRead {
    /// The file, if it is one of this format within its limits.
    pub fn file(self) -> Option<CheckFile> {
        match self {
            CheckRead::File(f) => Some(*f),
            _ => None,
        }
    }
}

impl CheckFile {
    /// Reads the bytes of a check file: a file of a newer format is
    /// [`CheckRead::Newer`], anything not a valid file of [`FORMAT`] within
    /// the limits is [`CheckRead::Bad`]. Never panics.
    pub fn from_bytes(bytes: &[u8]) -> CheckRead {
        if bytes.len() as u64 > MAX_CHECK_FILE {
            return CheckRead::Bad("larger than the check file limit".into());
        }
        let value: serde_json::Value = match serde_json::from_slice(bytes) {
            Ok(v) => v,
            Err(e) => return CheckRead::Bad(format!("not JSON: {e}")),
        };
        if let Some(v) = value.get("format").and_then(serde_json::Value::as_u64)
            && v > u64::from(FORMAT)
        {
            return CheckRead::Newer(v);
        }
        let file: CheckFile = match serde_json::from_value(value) {
            Ok(f) => f,
            Err(e) => return CheckRead::Bad(format!("not a check file: {e}")),
        };
        match file.problem() {
            Some(why) => CheckRead::Bad(why),
            None => {
                let mut file = file;
                file.clean_texts();
                CheckRead::File(Box::new(file))
            }
        }
    }

    /// Why this file breaks a limit or a rule, if it does: a wrong format,
    /// too many items, a text too long, a number not finite or out of
    /// range, ids not below their counters, counters out of bounds.
    pub fn problem(&self) -> Option<String> {
        if self.format != FORMAT {
            return Some(format!("format {} is not {FORMAT}", self.format));
        }
        if self.next_check == 0
            || self.next_check > MAX_COUNTER
            || self.next_finding == 0
            || self.next_finding > MAX_COUNTER
        {
            return Some("a counter is out of range".into());
        }
        let c = &self.cycle;
        if c.extra_rounds > MAX_EXTRA_ROUNDS || c.checks_finished > FIX_ROUNDS + c.extra_rounds + 1
        {
            return Some("the cycle's counters are out of range".into());
        }
        if self.checks.len() > MAX_CHECKS_KEPT
            || self.findings.len() > MAX_FINDINGS_KEPT
            || self.unsure_confirmed.len() > MAX_READINGS
            || self.events.len() > MAX_EVENTS
        {
            return Some("too many entries".into());
        }
        let mut checks: Vec<&OpenCheck> = self.checks.iter().map(|c| &c.check).collect();
        checks.extend(self.open.as_ref());
        for o in &checks {
            if o.seq == 0 || o.seq >= self.next_check {
                return Some("a check number is not below its counter".into());
            }
            if too_long(&o.check_id, MAX_HANDLE_CHARS)
                || too_long(&o.actor, MAX_CHECK_ACTOR_CHARS)
                || too_long(&o.design_digest, MAX_HANDLE_CHARS)
                || too_long(&o.evidence_digest, MAX_HANDLE_CHARS)
                || too_long(&o.summary, crate::edit::MAX_SUMMARY_CHARS)
            {
                return Some("a text of a check is too long".into());
            }
            if let Some(rc) = &o.roof_check
                && (rc.items.len() > MAX_STORED_ITEMS
                    || too_long(&rc.status, MAX_CODE_CHARS)
                    || rc.items.iter().any(|i| {
                        too_long(&i.code, MAX_CODE_CHARS)
                            || too_long(&i.status, MAX_CODE_CHARS)
                            || i.detail
                                .as_deref()
                                .is_some_and(|d| too_long(d, MAX_NOTE_CHARS))
                            || i.reason
                                .as_deref()
                                .is_some_and(|d| too_long(d, MAX_CODE_CHARS))
                    }))
            {
                return Some("the stored roof check is out of its limits".into());
            }
        }
        for c in &self.checks {
            if c.ended_by
                .as_deref()
                .is_some_and(|a| too_long(a, MAX_CHECK_ACTOR_CHARS))
            {
                return Some("a text of a check is too long".into());
            }
            if let Some(r) = &c.result
                && let Some(why) = r.problem()
            {
                return Some(why);
            }
        }
        if let Some(o) = &self.open
            && self.findings.iter().filter(|f| f.check == o.seq).count() > MAX_FINDINGS_PER_CHECK
        {
            return Some("too many findings in the open check".into());
        }
        for f in &self.findings {
            if let Some(why) = f.problem(self.next_finding) {
                return Some(why);
            }
        }
        for u in &self.unsure_confirmed {
            if !u.was.sane() {
                return Some("a confirmed reading is out of its limits".into());
            }
        }
        for e in &self.events {
            if too_long(&e.actor, MAX_CHECK_ACTOR_CHARS)
                || too_long(&e.summary, crate::edit::MAX_SUMMARY_CHARS)
            {
                return Some("a text of an event is too long".into());
            }
        }
        None
    }

    /// Takes control and invisible characters out of every text read from
    /// the file (they are within their lengths already).
    fn clean_texts(&mut self) {
        let line = |s: &mut String, max: usize| *s = crate::edit::clean_line(s, max);
        let mut checks: Vec<&mut OpenCheck> =
            self.checks.iter_mut().map(|c| &mut c.check).collect();
        checks.extend(self.open.as_mut());
        for o in checks {
            line(&mut o.check_id, MAX_HANDLE_CHARS);
            line(&mut o.actor, MAX_CHECK_ACTOR_CHARS);
            line(&mut o.summary, crate::edit::MAX_SUMMARY_CHARS);
            if let Some(rc) = &mut o.roof_check {
                line(&mut rc.status, MAX_CODE_CHARS);
                for i in &mut rc.items {
                    line(&mut i.code, MAX_CODE_CHARS);
                    line(&mut i.status, MAX_CODE_CHARS);
                }
            }
        }
        for c in &mut self.checks {
            if let Some(r) = &mut c.result {
                line(&mut r.summary, crate::edit::MAX_SUMMARY_CHARS);
                for a in &mut r.checklist {
                    a.note = crate::edit::clean_notes(&a.note, MAX_NOTE_CHARS);
                }
            }
        }
        for f in &mut self.findings {
            line(&mut f.actor, MAX_CHECK_ACTOR_CHARS);
            line(&mut f.summary, crate::edit::MAX_SUMMARY_CHARS);
            f.detail = crate::edit::clean_notes(&f.detail, MAX_DETAIL_CHARS);
            if let Some(a) = &mut f.about {
                line(a, MAX_CODE_CHARS);
            }
            if let Some(r) = &mut f.recheck {
                r.note = crate::edit::clean_notes(&r.note, MAX_NOTE_CHARS);
            }
            if let Some(d) = &mut f.drawing {
                line(&mut d.file, crate::model::MAX_SHEET_FILE_CHARS);
            }
        }
        for e in &mut self.events {
            line(&mut e.actor, MAX_CHECK_ACTOR_CHARS);
            line(&mut e.summary, crate::edit::MAX_SUMMARY_CHARS);
        }
    }

    /// The file as written (pretty JSON). Every number in it is finite:
    /// the rules never store anything else.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
}

impl FinishRecord {
    fn problem(&self) -> Option<String> {
        if too_long(&self.summary, crate::edit::MAX_SUMMARY_CHARS)
            || self.checklist.len() > 2 * CHECKLIST.len()
        {
            return Some("a finished check's answers are out of their limits".into());
        }
        for a in &self.checklist {
            if too_long(&a.note, MAX_NOTE_CHARS)
                || a.dimensions.len() > MAX_DIMENSIONS
                || a.dimensions
                    .iter()
                    .any(|d| !in_range(d.written_m) || !in_range(d.sheet_mm))
                || a.sheet
                    .is_some_and(|s| s > crate::model::MAX_EVIDENCE_SHEETS)
                || a.counted.is_some_and(|c| {
                    c.dormers > MAX_COUNTED || c.windows > MAX_COUNTED || c.chimneys > MAX_COUNTED
                })
            {
                return Some("a finished check's answers are out of their limits".into());
            }
        }
        None
    }
}

impl Finding {
    fn problem(&self, next_finding: u32) -> Option<String> {
        if self.id == 0 || self.id >= next_finding {
            return Some("a finding id is not below its counter".into());
        }
        if too_long(&self.actor, MAX_CHECK_ACTOR_CHARS)
            || too_long(&self.summary, crate::edit::MAX_SUMMARY_CHARS)
            || too_long(&self.detail, MAX_DETAIL_CHARS)
            || self
                .about
                .as_deref()
                .is_some_and(|a| too_long(a, MAX_CODE_CHARS))
            || self
                .code
                .as_deref()
                .is_some_and(|a| too_long(a, MAX_CODE_CHARS))
            || self
                .recheck
                .as_ref()
                .is_some_and(|r| too_long(&r.note, MAX_NOTE_CHARS))
        {
            return Some("a text of a finding is too long".into());
        }
        if !self.expected.is_none_or(in_range) || !self.actual.is_none_or(in_range) {
            return Some("a number of a finding is out of range".into());
        }
        if let Some(d) = &self.drawing
            && (too_long(&d.file, crate::model::MAX_SHEET_FILE_CHARS)
                || d.page > crate::model::MAX_SHEET_PAGE
                || !d.at_sheet_mm.is_none_or(|p| p.iter().all(|x| in_range(*x))))
        {
            return Some("a drawing of a finding is out of range".into());
        }
        if !self.target.sane() {
            return Some("a target of a finding is out of range".into());
        }
        None
    }
}

/// Whether `text` has more than `max` characters.
pub(crate) fn too_long(text: &str, max: usize) -> bool {
    text.len() > max && text.chars().count() > max
}

/// Whether `x` is finite and within [`MAX_ABS_VALUE`].
pub(crate) fn in_range(x: f64) -> bool {
    x.is_finite() && x.abs() <= MAX_ABS_VALUE
}

/// FNV-1a 64 of `bytes`.
pub(crate) fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The digest of a job's evidence (what the builder read), for
/// `design_changed`: "" for a job without evidence.
pub fn evidence_digest(project: &crate::model::Project) -> String {
    match &project.evidence {
        None => String::new(),
        Some(e) => {
            let text = serde_json::to_string(e).unwrap_or_default();
            format!("{:016x}", fnv(text.as_bytes()))
        }
    }
}

/// The reading kind's code, for texts.
pub(crate) fn kind_code(k: ReadingKind) -> &'static str {
    k.code()
}

#[cfg(test)]
mod tests;
