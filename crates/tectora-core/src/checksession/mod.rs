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
mod user;

pub use checklist::*;
pub use rules::*;
pub use status::*;
pub use targets::*;
pub use user::*;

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
/// Another client than the one that started a check may cancel it only
/// after the check had no check-tool call for this long; the check's own
/// client may at once, the user's End check always (fix-m1 BUG-3,
/// ADR 0011 amended).
pub const CANCEL_BY_OTHER_IDLE_MS: u64 = 5 * 60 * 1000;
/// Fix rounds the builder has before the job goes to the user (Q5).
pub const FIX_ROUNDS: u32 = 2;
/// Most extra fix rounds the user may allow in one cycle.
pub const MAX_EXTRA_ROUNDS: u32 = 20;
/// Most findings one check may report.
pub const MAX_FINDINGS_PER_CHECK: usize = 50;
/// Most findings a file keeps (archived and older ones go first).
pub const MAX_FINDINGS_KEPT: usize = 200;
/// Most closed checks a file keeps, newest last: one more than the most
/// checks a cycle can finish with open findings (`FIX_ROUNDS +
/// MAX_EXTRA_ROUNDS + 1`), so `trim` always has a record no open finding
/// needs to drop, and every open finding keeps the record "unchanged
/// since" compares (decisions PR B 2).
pub const MAX_CHECKS_KEPT: usize = (FIX_ROUNDS + MAX_EXTRA_ROUNDS + 2) as usize;
/// Most events the writer keeps, newest last (display only): 76, so the
/// four more check records of [`MAX_CHECKS_KEPT`] and the Revert all
/// records ([`MAX_REVERT_UNDOS`], fix-m2 NEW-4) leave room in the size
/// bound.
pub const MAX_EVENTS: usize = 76;
/// Most events the reader accepts: 100, what the previous writer of
/// [`FORMAT`] 1 kept (fix-b1 K2). A reader limit of one format is never
/// lowered below what an earlier writer of that format wrote; the next
/// write trims to [`MAX_EVENTS`].
pub const MAX_EVENTS_READ: usize = 100;
/// Most deterministic-check items stored with a check (non-ok ones).
pub const MAX_STORED_ITEMS: usize = 200;
/// Most dimensions of the scale answer (of one finished check).
pub const MAX_DIMENSIONS: usize = 10;
/// Most reading mismatches a finish lists one by one (the last one says
/// how many more differ).
pub const MAX_READING_MISMATCHES: usize = 50;
/// Most findings one finish derives: one scale, three counts and the
/// reading mismatches. `report_finding` keeps room for them in the file.
pub const MAX_DERIVED: usize = 1 + 3 + MAX_READING_MISMATCHES;
/// Longest finding detail, characters.
pub const MAX_DETAIL_CHARS: usize = 1200;
/// Longest note of an answer, characters.
pub const MAX_NOTE_CHARS: usize = 600;
/// Longest code-like text (`about`, a derived finding's code, an item
/// code), characters.
pub const MAX_CODE_CHARS: usize = 64;
/// Longest actor name in the file (a client's name plus " (check)").
pub const MAX_CHECK_ACTOR_CHARS: usize = crate::edit::MAX_ACTOR_CHARS + 10;
/// Longest check handle or digest, characters.
pub const MAX_HANDLE_CHARS: usize = 40;
/// Highest check number and finding id; counters never pass it.
pub const MAX_COUNTER: u32 = u32::MAX / 2;
/// A file without an open check whose counters came this close to
/// [`MAX_COUNTER`] is renumbered when it is read (BUG-008).
pub const RENUMBER_MARGIN: u32 = 10_000;
/// Most dormers, windows or chimneys a checker may count.
pub const MAX_COUNTED: u32 = 100_000;
/// Most stored roof checks a file keeps: the open check's and the newest
/// closed check's (`get_check` shows only that one).
pub const MAX_STORED_ROOF_CHECKS: usize = 2;

/// The limit of one text of the check file: characters, and bytes as
/// the text stands in the file (JSON-escaped, without its quotes;
/// [`json_len`]). Both are enforced when a text is stored and when the
/// file is read.
///
/// The byte limits are what keeps every file the store may write below
/// [`MAX_CHECK_FILE`] (ARCH-001, ERR-001). Worst case, every list at its
/// count limit and every text at its byte limit (pretty JSON, numbers
/// with 17 digits), as `a_file_at_every_limit_fits_and_reads_back`
/// builds it:
///
/// | what | count | bytes each, about | total, about |
/// | --- | --- | --- | --- |
/// | findings (summary 640, detail 1280, recheck note 640, actor 256, two file names 384, reading text 128, about and code 64, structure ~1700) | 200 | 5 600 | 1 120 000 |
/// | closed checks with their answers (summary 640 x 2, actor 256 x 2, 8 notes 640, 10 dimensions) | 24 | 9 500 | 228 000 |
/// | stored roof checks (200 items: code, status, reason 64, detail 256) | 2 | 120 000 | 240 000 |
/// | events (actor 256, summary 640) | 76 | 1 050 | 80 000 |
/// | Revert all records (8 ranges each) | 4 | 700 | 2 800 |
/// | confirmed unsure readings (text 128) | 500 | 400 | 200 000 |
///
/// Measured 1 927 278 bytes, 91.9 % of the 2 MiB (2 097 152 bytes); the
/// test fails above 92 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextLimit {
    pub chars: usize,
    pub bytes: usize,
}

/// A summary (of a finding, a check, a finished check, an event).
pub const SUMMARY: TextLimit = TextLimit {
    chars: crate::edit::MAX_SUMMARY_CHARS,
    bytes: 640,
};
/// A finding's detail.
pub const DETAIL: TextLimit = TextLimit {
    chars: MAX_DETAIL_CHARS,
    bytes: 1280,
};
/// The note of an answer (a checklist item, a re-checked finding).
pub const NOTE: TextLimit = TextLimit {
    chars: MAX_NOTE_CHARS,
    bytes: 640,
};
/// A code-like text: `about`, a derived finding's code, a roof-check
/// item's code, status and reason.
pub const CODE: TextLimit = TextLimit {
    chars: MAX_CODE_CHARS,
    bytes: 64,
};
/// An actor (`<client> (check)`, `user`).
pub const ACTOR: TextLimit = TextLimit {
    chars: MAX_CHECK_ACTOR_CHARS,
    bytes: 256,
};
/// A check handle or a digest.
pub const HANDLE: TextLimit = TextLimit {
    chars: MAX_HANDLE_CHARS,
    bytes: MAX_HANDLE_CHARS,
};
/// A drawing's file name (a finding's `drawing`, a sheet's snapshot).
pub const FILE_NAME: TextLimit = TextLimit {
    chars: crate::model::MAX_SHEET_FILE_CHARS,
    bytes: 384,
};
/// A reading's text in a snapshot.
pub const READING_TEXT: TextLimit = TextLimit {
    chars: 100,
    bytes: 128,
};
/// A stored roof-check item's detail.
pub const ITEM_DETAIL: TextLimit = TextLimit {
    chars: 200,
    bytes: 256,
};

/// The bytes `text` takes in the file as a JSON string, without its
/// quotes: what `serde_json` writes for it.
pub fn json_len(text: &str) -> usize {
    text.chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        })
        .sum()
}

/// `text` cut to `limit` (its characters and its bytes in the file), on a
/// character boundary.
fn cut(text: String, limit: TextLimit) -> String {
    if text.len() * 6 <= limit.bytes && text.chars().count() <= limit.chars {
        return text;
    }
    let mut bytes = 0;
    let mut out = String::new();
    for (n, c) in text.chars().enumerate() {
        let len = json_len(c.encode_utf8(&mut [0; 4]));
        if n >= limit.chars || bytes + len > limit.bytes {
            break;
        }
        bytes += len;
        out.push(c);
    }
    out
}

/// A one-line text for the file: control and invisible characters
/// removed, cut to `limit`.
pub fn line(text: &str, limit: TextLimit) -> String {
    cut(crate::edit::clean_line(text, limit.chars), limit)
}

/// A text with line breaks for the file (a detail, a note): control
/// characters other than line breaks and tabs and invisible characters
/// removed, cut to `limit`.
pub fn notes(text: &str, limit: TextLimit) -> String {
    cut(crate::edit::clean_notes(text, limit.chars), limit)
}

/// `x` within the stored range (±[`MAX_ABS_VALUE`]); 0 for a number that
/// is not finite. A snapshot keeps values so, and compares so.
pub fn clamped(x: f64) -> f64 {
    if x.is_finite() {
        x.clamp(-MAX_ABS_VALUE, MAX_ABS_VALUE)
    } else {
        0.0
    }
}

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
    /// What happened, for display only, at most [`MAX_EVENTS`] written
    /// ([`MAX_EVENTS_READ`] read).
    #[serde(default)]
    pub events: Vec<CheckEvent>,
    /// The single record of an earlier Tectora (fix-m1 BUG-5): read, and
    /// moved into [`CheckFile::revert_undos`] when the file is read; never
    /// written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revert_undo: Option<RevertUndo>,
    /// What each of the user's last Revert alls archived and reset, oldest
    /// first, at most [`MAX_REVERT_UNDOS`], so its Undo brings it back
    /// ([`CheckFile::on_take_back`], fix-m1 BUG-5, fix-m2 NEW-4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revert_undos: Vec<RevertUndo>,
    /// The newest Revert all whose record went (over
    /// [`MAX_REVERT_UNDOS`], or when the file was renumbered): an Undo of
    /// it or an older one finds no record (fix-m2 NEW-4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_dropped_ts: Option<u64>,
    /// An Undo of a Revert all brought the job back but not the findings
    /// that Revert all archived: the state asks for a new check
    /// (`check_again`, never `passed`) until a check finishes or the user
    /// accepts or reverts all (fix-m2 NEW-4).
    #[serde(default, skip_serializing_if = "is_false")]
    pub undo_unrestored: bool,
    /// The time of the job's creation entry (the first entry of its change
    /// log) when the file was first written for it: the file belongs to
    /// another job only when the job's creation differs (fix-m2 NEW-1;
    /// absent in older files, which fall back to comparing times).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_created_ms: Option<u64>,
    /// The number of a check that passed whose pass the user's Accept or
    /// Revert all cleared, because a later cancelled or expired check
    /// doubted it ([`CheckFile::clear_doubted_pass`], fix-m2 NEW-3): it no
    /// longer reads `passed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleared_pass: Option<u32>,
}

/// Most id ranges a Revert all's undo keeps ([`RevertUndo::findings`]).
pub const MAX_UNDO_RANGES: usize = 8;
/// Most Revert alls whose undo records a file keeps
/// ([`CheckFile::revert_undos`], fix-m2 NEW-4).
pub const MAX_REVERT_UNDOS: usize = 4;

/// What a Revert all changed in the check file, for its Undo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevertUndo {
    /// The revert's entry in the job's change log.
    pub revert_ts_ms: u64,
    /// The time of the Revert all's event in this file.
    pub at_ms: u64,
    /// The ids of the findings it archived, as ranges `[first, last]`, at
    /// most [`MAX_UNDO_RANGES`] (a Revert all whose findings need more is
    /// not undone in the check file).
    pub findings: Vec<[u32; 2]>,
    /// The cycle before it.
    pub cycle: Cycle,
    /// It archived findings in more ranges than [`MAX_UNDO_RANGES`]: its
    /// Undo cannot bring them back and asks for a new check (fix-m2
    /// NEW-4).
    #[serde(default, skip_serializing_if = "is_false")]
    pub lost: bool,
}

impl RevertUndo {
    fn problem(&self, next_finding: u32) -> bool {
        let c = &self.cycle;
        self.findings.len() > MAX_UNDO_RANGES
            || (self.lost && !self.findings.is_empty())
            || self
                .findings
                .iter()
                .any(|[a, b]| *a == 0 || a > b || *b >= next_finding)
            || c.extra_rounds > MAX_EXTRA_ROUNDS
            || c.checks_finished > FIX_ROUNDS + c.extra_rounds + 1
    }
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
            revert_undo: None,
            revert_undos: Vec::new(),
            undo_dropped_ts: None,
            undo_unrestored: false,
            job_created_ms: None,
            cleared_pass: None,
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

/// Hex digits of a chat's session token ([`new_session_token`]).
pub const SESSION_CHARS: usize = 16;

/// A new random token for one MCP server process (one AI chat): kept in
/// the check it opens ([`OpenCheck::session`]) so `cancel_check` tells
/// that chat from another chat of the same client app (fix-m2 NEW-2).
/// Not a secret; never shown in an answer.
pub fn new_session_token() -> String {
    crate::outbox::random_hex(SESSION_CHARS)
}

/// The session token of this process ([`new_session_token`], made once):
/// what the store's check calls without a token of their own use.
pub fn process_session() -> &'static str {
    static TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TOKEN.get_or_init(new_session_token)
}

/// Whether `s` is a session token as Tectora writes it, or "" (none).
pub fn is_session(s: &str) -> bool {
    s.is_empty() || (s.len() == SESSION_CHARS && s.bytes().all(|b| b.is_ascii_hexdigit()))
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
    /// Digest of the job's attached drawings at the start ([`files_digest`];
    /// "" = not recorded): a drawing replaced since counts as a change
    /// (BUG-107).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub files_digest: String,
    /// A `report_finding` of this check was refused `finding_limit` for
    /// the file's limit (its open findings fill it, or its counter): it
    /// cannot pass; with nothing else open it ends `incomplete` and the
    /// user accepts or reverts (BUG-103).
    #[serde(default, skip_serializing_if = "is_false")]
    pub findings_full: bool,
    /// A `report_finding` of this check was refused for the per-check
    /// limit ([`MAX_FINDINGS_PER_CHECK`]) while the file had room: it
    /// cannot pass; with nothing else open it ends `incomplete` and the
    /// next step is a new check, not the user (ARCH-003).
    #[serde(default, skip_serializing_if = "is_false")]
    pub findings_capped: bool,
    /// The token of the MCP server process (the chat) that opened it
    /// ([`new_session_token`]; "" = not recorded, a file of an earlier
    /// Tectora): only that chat cancels it at once (fix-m2 NEW-2). Read
    /// and compared only; never shown, and dropped when the check closes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// How the checker said it runs (`start_check`'s `mode`, ADR 0012):
    /// declared by the caller, never verified. None = not stated (an older
    /// client, or a word of a later Tectora, read leniently). Kept when the
    /// check closes.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_mode"
    )]
    pub mode: Option<CheckMode>,
}

/// How a check was run, as the checker declared it in `start_check`
/// (ADR 0012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckMode {
    /// A subagent with a fresh context, started by the builder.
    Subagent,
    /// The chat that built the roof checks it itself: not independent.
    SameChat,
    /// Another chat than the one that built the roof.
    OtherChat,
}

impl CheckMode {
    /// The word of `start_check`'s `mode` and of the file.
    pub fn code(self) -> &'static str {
        match self {
            CheckMode::Subagent => "subagent",
            CheckMode::SameChat => "same_chat",
            CheckMode::OtherChat => "other_chat",
        }
    }

    /// The mode of `word`, None for any other word.
    pub fn parse(word: &str) -> Option<CheckMode> {
        [
            CheckMode::Subagent,
            CheckMode::SameChat,
            CheckMode::OtherChat,
        ]
        .into_iter()
        .find(|m| m.code() == word)
    }

    /// Whether the checker did not have the builder's context: `subagent`
    /// and `other_chat` (as declared).
    pub fn independent(self) -> bool {
        self != CheckMode::SameChat
    }
}

/// Reads a check's `mode` leniently: anything but a known word (a later
/// Tectora's mode, a hand edit, another type) is none, so the file never
/// reads as damaged for it.
fn lenient_mode<'de, D>(d: D) -> Result<Option<CheckMode>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str().and_then(CheckMode::parse))
}

fn is_false(b: &bool) -> bool {
    !*b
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
    /// The check left nothing open but could not check a measurable item
    /// (`cannot_check`): it did not pass, and no fix round was used.
    #[serde(default)]
    pub incomplete: bool,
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
    /// What the job's evidence lacked, so the check could not pass:
    /// `roof_plan` (no roof plan sheet: the scale was not checked),
    /// `readings` (no reading to re-read); empty normally (fix-m1 BUG-4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_evidence: Vec<String>,
}

/// A checklist item an incomplete check did not count as checked, and
/// why ([`FinishRecord::not_checked`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct NotChecked {
    pub item: ChecklistItem,
    pub reason: NotCheckedReason,
}

/// Why a measurable item was not counted as checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NotCheckedReason {
    /// The job's evidence has no roof plan sheet: no scale to check.
    NoRoofPlan,
    /// The job's evidence has no readings: nothing to re-read.
    NoReadings,
    /// The checker answered `cannot_check`.
    CannotCheck,
    /// The checker answered `finding` but reported only notes of it, no
    /// warning or error.
    FindingOnlyNotes,
    /// `readings` answered ok with every reading `cannot_read`.
    NothingReread,
}

impl NotCheckedReason {
    /// The reason in words, for a finish's `next`.
    pub fn text(self) -> &'static str {
        match self {
            Self::NoRoofPlan => "the evidence has no roof plan sheet",
            Self::NoReadings => "the evidence has no readings",
            Self::CannotCheck => "answered cannot_check",
            Self::FindingOnlyNotes => {
                "answered finding with only notes of it and no warning or error"
            }
            Self::NothingReread => "no reading re-read with a value",
        }
    }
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
    /// Where and in which pitch group the value was read
    /// ([`targets::reading_place`], fix-b1 K4); "" for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    pub ts_ms: u64,
}

impl UnsureConfirmed {
    /// The user's confirmation of the reading `r` as it is now.
    pub fn of(r: &crate::model::Reading, now: u64) -> Self {
        UnsureConfirmed {
            reading: r.id,
            was: ReadingWas::of(r),
            place: targets::reading_place(r),
            ts_ms: now,
        }
    }

    /// Whether this confirms `r` as it is now: the same reading with the
    /// same value at the same place, in the same pitch group; never a
    /// reading that got the id again or changed since (BUG-203).
    pub fn matches(&self, r: &crate::model::Reading) -> bool {
        self.reading == r.id && self.was.matches(r) && self.place == targets::reading_place(r)
    }

    fn sane(&self) -> bool {
        self.was.sane()
            && (self.place.is_empty()
                || (self.place.len() == 16 && self.place.bytes().all(|b| b.is_ascii_hexdigit())))
    }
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
    /// The user saved their own edit of a handed-over job: they took it
    /// over and the cycle was reset.
    UserEdited,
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

impl StoredRoofCheck {
    /// The stored roof check cut to the check file's limits.
    pub fn fitted(mut self) -> Self {
        self.status = line(&self.status, CODE);
        self.items.truncate(MAX_STORED_ITEMS);
        for i in &mut self.items {
            i.code = line(&i.code, CODE);
            i.status = line(&i.status, CODE);
            i.detail = i.detail.as_deref().map(|d| line(d, ITEM_DETAIL));
            i.reason = i.reason.as_deref().map(|r| line(r, CODE));
        }
        self
    }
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
    /// The file is there but the system could not read it (permission, a
    /// file in use, a read error): no check for the gate, and never
    /// overwritten (ERR-003).
    Unreadable(String),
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
    /// the limits is [`CheckRead::Bad`]. A file without an open check whose
    /// counters came close to [`MAX_COUNTER`] is renumbered (BUG-008).
    /// Never panics.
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
                file.adopt_old_revert_undo();
                file.renumber_if_needed();
                CheckRead::File(Box::new(file))
            }
        }
    }

    /// Why this file breaks a limit or a rule, if it does: a wrong format,
    /// too many items, a text too long, a number not finite or out of
    /// range, ids not below their counters, counters out of bounds. A file
    /// without a problem is never larger than [`MAX_CHECK_FILE`] (the
    /// limits of [`TextLimit`]); the store writes no file with one.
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
        if self.revert_undos.len() > MAX_REVERT_UNDOS
            || self
                .revert_undo
                .iter()
                .chain(&self.revert_undos)
                .any(|u| u.problem(self.next_finding))
        {
            return Some("the undo of a revert is out of its limits".into());
        }
        if self
            .cleared_pass
            .is_some_and(|s| s == 0 || s >= self.next_check)
        {
            return Some("a cleared pass is not below its counter".into());
        }
        if self.checks.len() > MAX_CHECKS_KEPT
            || self.findings.len() > MAX_FINDINGS_KEPT
            || self.unsure_confirmed.len() > MAX_READINGS
            || self.events.len() > MAX_EVENTS_READ
        {
            return Some("too many entries".into());
        }
        let mut checks: Vec<&OpenCheck> = self.checks.iter().map(|c| &c.check).collect();
        checks.extend(self.open.as_ref());
        if checks.iter().filter(|o| o.roof_check.is_some()).count() > MAX_STORED_ROOF_CHECKS {
            return Some("too many stored roof checks".into());
        }
        // fix-b1 K3: every number and id once (the app keys by them).
        let mut seqs: Vec<u32> = checks.iter().map(|o| o.seq).collect();
        seqs.sort_unstable();
        if seqs.windows(2).any(|w| w[0] == w[1]) {
            return Some("two checks have one number".into());
        }
        let mut ids: Vec<u32> = self.findings.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            return Some("two findings have one id".into());
        }
        for o in &checks {
            if o.seq == 0 || o.seq >= self.next_check {
                return Some("a check number is not below its counter".into());
            }
            if too_long(&o.check_id, HANDLE)
                || too_long(&o.actor, ACTOR)
                || too_long(&o.design_digest, HANDLE)
                || too_long(&o.evidence_digest, HANDLE)
                || too_long(&o.files_digest, HANDLE)
                || too_long(&o.summary, SUMMARY)
            {
                return Some("a text of a check is too long".into());
            }
            if !is_session(&o.session) {
                return Some("a check's session token is not one".into());
            }
            if let Some(rc) = &o.roof_check
                && (rc.items.len() > MAX_STORED_ITEMS
                    || too_long(&rc.status, CODE)
                    || rc.items.iter().any(|i| {
                        too_long(&i.code, CODE)
                            || too_long(&i.status, CODE)
                            || i.detail
                                .as_deref()
                                .is_some_and(|d| too_long(d, ITEM_DETAIL))
                            || i.reason.as_deref().is_some_and(|d| too_long(d, CODE))
                    }))
            {
                return Some("the stored roof check is out of its limits".into());
            }
        }
        for c in &self.checks {
            if !c.check.session.is_empty() {
                return Some("a closed check has a session token".into());
            }
            if c.ended_by.as_deref().is_some_and(|a| too_long(a, ACTOR)) {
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
            if !u.sane() {
                return Some("a confirmed reading is out of its limits".into());
            }
        }
        for e in &self.events {
            if too_long(&e.actor, ACTOR) || too_long(&e.summary, SUMMARY) {
                return Some("a text of an event is too long".into());
            }
        }
        None
    }

    /// Takes control and invisible characters out of every text read from
    /// the file (they are within their lengths already).
    fn clean_texts(&mut self) {
        let one = |s: &mut String, limit: TextLimit| *s = line(s, limit);
        let mut checks: Vec<&mut OpenCheck> =
            self.checks.iter_mut().map(|c| &mut c.check).collect();
        checks.extend(self.open.as_mut());
        for o in checks {
            one(&mut o.check_id, HANDLE);
            one(&mut o.actor, ACTOR);
            one(&mut o.summary, SUMMARY);
            if let Some(rc) = &mut o.roof_check {
                one(&mut rc.status, CODE);
                for i in &mut rc.items {
                    one(&mut i.code, CODE);
                    one(&mut i.status, CODE);
                }
            }
        }
        for c in &mut self.checks {
            if let Some(r) = &mut c.result {
                one(&mut r.summary, SUMMARY);
                for a in &mut r.checklist {
                    a.note = notes(&a.note, NOTE);
                }
            }
        }
        for f in &mut self.findings {
            one(&mut f.actor, ACTOR);
            one(&mut f.summary, SUMMARY);
            f.detail = notes(&f.detail, DETAIL);
            if let Some(a) = &mut f.about {
                one(a, CODE);
            }
            if let Some(r) = &mut f.recheck {
                r.note = notes(&r.note, NOTE);
            }
            if let Some(d) = &mut f.drawing {
                one(&mut d.file, FILE_NAME);
            }
        }
        for e in &mut self.events {
            one(&mut e.actor, ACTOR);
            one(&mut e.summary, SUMMARY);
        }
    }

    /// Moves an earlier Tectora's single Revert all record
    /// ([`CheckFile::revert_undo`]) into the list, before the list's own
    /// (it is older), within [`MAX_REVERT_UNDOS`] (fix-m2 NEW-4).
    fn adopt_old_revert_undo(&mut self) {
        if let Some(u) = self.revert_undo.take() {
            self.revert_undos.insert(0, u);
            self.cap_revert_undos();
        }
    }

    /// Drops the oldest Revert all records over [`MAX_REVERT_UNDOS`],
    /// remembering the newest one dropped ([`CheckFile::undo_dropped_ts`]).
    pub(crate) fn cap_revert_undos(&mut self) {
        while self.revert_undos.len() > MAX_REVERT_UNDOS {
            let u = self.revert_undos.remove(0);
            self.undo_dropped_ts = self.undo_dropped_ts.max(Some(u.revert_ts_ms));
        }
    }

    /// Renumbers the checks and findings from 1 when no check is open and a
    /// counter came within [`RENUMBER_MARGIN`] of [`MAX_COUNTER`] (a file
    /// from elsewhere, or a very long life): otherwise `start_check` and
    /// `finish_check` would be refused for good (BUG-008). Only the numbers
    /// change; the handles of closed checks stay, so a late call with one
    /// is still told the check is closed.
    fn renumber_if_needed(&mut self) {
        let near = MAX_COUNTER - RENUMBER_MARGIN;
        if self.open.is_some() || (self.next_check < near && self.next_finding < near) {
            return;
        }
        let mut seqs: Vec<u32> = self.checks.iter().map(|c| c.check.seq).collect();
        seqs.extend(self.findings.iter().map(|f| f.check));
        seqs.extend(
            self.findings
                .iter()
                .filter_map(|f| f.recheck.as_ref().map(|r| r.check)),
        );
        seqs.extend(self.events.iter().filter_map(|e| e.check));
        seqs.sort_unstable();
        seqs.dedup();
        let seq_of = |s: u32| seqs.binary_search(&s).map_or(0, |i| i as u32 + 1);
        for c in &mut self.checks {
            c.check.seq = seq_of(c.check.seq);
        }
        let mut ids: Vec<u32> = self.findings.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        ids.dedup();
        for f in &mut self.findings {
            f.check = seq_of(f.check);
            f.id = ids.binary_search(&f.id).map_or(0, |i| i as u32 + 1);
            if let Some(r) = &mut f.recheck {
                r.check = seq_of(r.check);
            }
        }
        for e in &mut self.events {
            e.check = e.check.map(seq_of);
        }
        self.cleared_pass = self.cleared_pass.map(seq_of).filter(|s| *s > 0);
        // The ids of the Revert all records change: they go, and their
        // Undo asks for a new check (fix-m2 NEW-4).
        for u in std::mem::take(&mut self.revert_undos) {
            self.undo_dropped_ts = self.undo_dropped_ts.max(Some(u.revert_ts_ms));
        }
        self.next_check = seqs.len() as u32 + 1;
        self.next_finding = ids.len() as u32 + 1;
    }

    /// The file as written (pretty JSON). Every number in it is finite:
    /// the rules never store anything else.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
}

/// What a finish's record can say the job's evidence lacked
/// ([`FinishRecord::missing_evidence`]), in this order.
pub const MISSING_EVIDENCE: [&str; 2] = ["roof_plan", "readings"];

impl FinishRecord {
    /// The measurable items (`scale`, `counts`, `readings`) an incomplete
    /// check did not count as checked, each with why; empty for any other
    /// check (guide-fixes G2: `get_check` shows it in
    /// `last_check.result.not_checked`). Read from the stored answers, so
    /// the check file keeps no copy: an incomplete check left nothing
    /// open, so every finding it reported was a note, and an item it
    /// answered `finding` had only notes (the rule of
    /// [`CheckFile::finish`]).
    pub fn not_checked(&self) -> Vec<NotChecked> {
        if !self.incomplete {
            return Vec::new();
        }
        let answer = |item: ChecklistItem| {
            self.checklist
                .iter()
                .find(|a| a.item == item)
                .map(|a| a.result)
        };
        let missing = |m: &str| self.missing_evidence.iter().any(|x| x == m);
        [
            (
                ChecklistItem::Scale,
                missing("roof_plan").then_some(NotCheckedReason::NoRoofPlan),
            ),
            (ChecklistItem::Counts, None),
            (
                ChecklistItem::Readings,
                missing("readings").then_some(NotCheckedReason::NoReadings),
            ),
        ]
        .into_iter()
        .filter_map(|(item, lacking)| {
            let reason = lacking.or_else(|| match answer(item)? {
                AnswerResult::CannotCheck => Some(NotCheckedReason::CannotCheck),
                AnswerResult::Finding => Some(NotCheckedReason::FindingOnlyNotes),
                AnswerResult::Ok
                    if item == ChecklistItem::Readings && self.readings_reread == 0 =>
                {
                    Some(NotCheckedReason::NothingReread)
                }
                AnswerResult::Ok => None,
            })?;
            Some(NotChecked { item, reason })
        })
        .collect()
    }

    fn problem(&self) -> Option<String> {
        let dimensions: usize = self.checklist.iter().map(|a| a.dimensions.len()).sum();
        if too_long(&self.summary, SUMMARY)
            || self.checklist.len() > CHECKLIST.len()
            || dimensions > MAX_DIMENSIONS
            || self.missing_evidence.len() > MISSING_EVIDENCE.len()
            || self
                .missing_evidence
                .iter()
                .any(|m| !MISSING_EVIDENCE.contains(&m.as_str()))
        {
            return Some("a finished check's answers are out of their limits".into());
        }
        for a in &self.checklist {
            if too_long(&a.note, NOTE)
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
    pub(crate) fn problem(&self, next_finding: u32) -> Option<String> {
        if self.id == 0 || self.id >= next_finding {
            return Some("a finding id is not below its counter".into());
        }
        if too_long(&self.actor, ACTOR)
            || too_long(&self.summary, SUMMARY)
            || too_long(&self.detail, DETAIL)
            || self.about.as_deref().is_some_and(|a| too_long(a, CODE))
            || self.code.as_deref().is_some_and(|a| too_long(a, CODE))
            || self
                .recheck
                .as_ref()
                .is_some_and(|r| too_long(&r.note, NOTE))
        {
            return Some("a text of a finding is too long".into());
        }
        if !self.expected.is_none_or(in_range) || !self.actual.is_none_or(in_range) {
            return Some("a number of a finding is out of range".into());
        }
        if let Some(d) = &self.drawing
            && (too_long(&d.file, FILE_NAME)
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

/// Whether `text` is over `limit`: more characters, or more bytes in the
/// file ([`json_len`]).
pub(crate) fn too_long(text: &str, limit: TextLimit) -> bool {
    (text.len() > limit.chars && text.chars().count() > limit.chars)
        || (text.len() * 6 > limit.bytes && json_len(text) > limit.bytes)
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
/// `design_changed`: "" for a job without evidence. Of the values only:
/// the readings' ids and the id counter are left out, so evidence set back
/// to the same values (its readings got new ids) is the same evidence
/// (fix-m2 S4). Compare a stored digest with [`evidence_matches`].
pub fn evidence_digest(project: &crate::model::Project) -> String {
    match &project.evidence {
        None => String::new(),
        Some(e) => {
            let mut v = serde_json::to_value(e).unwrap_or_default();
            if let Some(o) = v.as_object_mut() {
                o.remove("next_reading_id");
                if let Some(rs) = o.get_mut("readings").and_then(|r| r.as_array_mut()) {
                    for r in rs {
                        if let Some(r) = r.as_object_mut() {
                            r.remove("id");
                        }
                    }
                }
            }
            let text = serde_json::to_string(&v).unwrap_or_default();
            format!("{:016x}", fnv(text.as_bytes()))
        }
    }
}

/// The digest of fix-m1 and earlier (the whole evidence with its ids),
/// which older check files store.
fn legacy_evidence_digest(project: &crate::model::Project) -> String {
    match &project.evidence {
        None => String::new(),
        Some(e) => {
            let text = serde_json::to_string(e).unwrap_or_default();
            format!("{:016x}", fnv(text.as_bytes()))
        }
    }
}

/// Whether the evidence digest `stored` in a check file is that of
/// `project`'s evidence now: [`evidence_digest`], or the digest an
/// earlier Tectora stored for the same evidence.
pub fn evidence_matches(stored: &str, project: &crate::model::Project) -> bool {
    stored == evidence_digest(project) || stored == legacy_evidence_digest(project)
}

/// The digest of a job's attached drawings for "unchanged since"
/// (BUG-107): each file's name, size and modified time, in name order, as
/// the library lists them; no file is read.
pub fn files_digest<'a>(files: impl IntoIterator<Item = (&'a str, u64, u64)>) -> String {
    let mut text = String::new();
    for (name, size, modified_ms) in files {
        text.push_str(&format!("{name}\u{0}{size}\u{0}{modified_ms}\n"));
    }
    format!("{:016x}", fnv(text.as_bytes()))
}

/// The reading kind's code, for texts.
pub(crate) fn kind_code(k: ReadingKind) -> &'static str {
    k.code()
}

#[cfg(test)]
mod tests;
