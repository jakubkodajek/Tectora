//! The store's errors: [`StoreError`], [`FileError`] and what the library reports about its files.

use super::*;

/// The job whose fix rounds are used ([`StoreError::FixRoundsUsed`]): its
/// cycle's rounds and whether the user may still allow another (fix-b1 K9,
/// BUG-205).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixRounds {
    pub id: String,
    pub rounds: u32,
    pub can_allow: bool,
}

/// Why a library operation failed. Each variant has a stable [`code`]
/// (`StoreError::code`) so the app can show a translated message; the
/// `Display` text is English for the CLI, the MCP server and logs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// The id is empty or would leave the library folder.
    #[error("invalid project id: {0}")]
    InvalidId(String),
    /// No project file with this id.
    #[error("{0}: project not found")]
    NotFound(String),
    /// The file exists but is not a valid Tectora project.
    #[error("{id}: the project file is damaged ({detail})")]
    Unreadable { id: String, detail: String },
    /// The file was saved by a newer Tectora: it is neither read nor
    /// overwritten, so the newer version's data is not lost.
    #[error(
        "{id}: the file was saved by a newer Tectora (format {version}, this version reads up to {max})"
    )]
    NewerFormat { id: String, version: u64, max: u32 },
    /// The operating system refused to read or write a file.
    #[error("{}{detail}", id.as_deref().map(|i| format!("{i}: ")).unwrap_or_default())]
    Io {
        id: Option<String>,
        kind: IoKind,
        detail: String,
    },
    /// Revert asked for, but no change has been recorded.
    #[error("{0}: no recorded change to revert")]
    NothingToRevert(String),
    /// The change to revert created the project; there is no earlier version.
    #[error("{0}: that change created the project")]
    RevertCreated(String),
    /// No recorded change has this timestamp (the log moved on).
    #[error("{id}: no recorded change at {ts_ms}")]
    NoSuchChange { id: String, ts_ms: u64 },
    /// The job was edited after the change to revert, in values that change
    /// also set: reverting would overwrite those edits, so nothing is done.
    #[error("{id}: edited since that change in the same values ({detail})")]
    RevertConflict { id: String, detail: String },
    /// The change the caller meant to undo is no longer the one that would
    /// be undone (another change was saved meanwhile), or the stored result
    /// is no longer the recalculation to put back: nothing is done, so a
    /// press never acts on another entry than the one it was drawn on
    /// (audit 2026-11-22 ERR-801).
    #[error("{id}: the job changed meanwhile ({detail})")]
    RevertStale { id: String, detail: String },
    /// Another program holds the job's lock (an AI save that calculates,
    /// the recalculation on open) for longer than a short action waits
    /// ([`REFRESH_LOCK_WAIT`]): nothing is done, the caller may try again
    /// (audit 2026-11-23 ERR-1002, ARCH-1001).
    #[error(
        "{0}: the job is being saved by another program; nothing was done, try again in a moment"
    )]
    Busy(String),
    /// The file holds what no job may (`Project::check_extra_depth`): it is
    /// not opened, as a bundle with it is not imported (audit 2026-11-23
    /// ERR-1202, ARCH-1201). Code `too_many`, as the calculation's refusal.
    #[error("{id}: the job cannot be opened ({detail})")]
    TooMany { id: String, detail: String },
    /// The earlier version a revert or a restore would write back is
    /// outside the current limits (`Project::check_limits`): nothing is
    /// written, the job itself is fine (audit 2026-11-23 HUNT-1402).
    #[error(
        "{id}: the earlier version is outside the current limits and cannot be restored; the job itself is unchanged ({detail})"
    )]
    RevertOutOfLimits { id: String, detail: String },
    /// [`StoreError::RevertOutOfLimits`] while the job file itself cannot
    /// be read (damaged, or nested too deep by another program): nothing
    /// is written, and the job is not called fine (audit 2026-11-23
    /// ARCH-1503).
    #[error(
        "{id}: the earlier version is outside the current limits and cannot be restored; the job file itself cannot be read ({detail})"
    )]
    RevertOutOfLimitsDamaged { id: String, detail: String },
    /// Revert all of a review while another program (an older Tectora on
    /// the same folder) saved the job without a log entry since the AI's
    /// changes began: what is the user's and what the AI's can no longer be
    /// told apart, so nothing is written; Accept and the Revert of single
    /// steps still work (ADR 0007).
    #[error(
        "{id}: the job was also saved by another program while the AI's changes waited; nothing was reverted, accept or revert the changes one by one ({detail})"
    )]
    RevertOutside { id: String, detail: String },
    /// An AI write to a job while a check of it is open (ADR 0011): only
    /// the user may change the job until the check is finished, cancelled
    /// or expired. `actor` is the checker (`<client> (check)`).
    #[error("{id}: {}", crate::checksession::check_open_text(actor, *minutes))]
    CheckOpen {
        id: String,
        actor: String,
        minutes: u64,
    },
    /// An AI write to a job whose fix rounds are used (ADR 0011): the rest
    /// is the user's until they accept, revert all or save their own edit
    /// of the job.
    #[error("{}: {}", .0.id, crate::checksession::fix_rounds_used_text(.0.rounds, .0.can_allow))]
    FixRoundsUsed(FixRounds),
    /// The job's check state could not be saved: the check file would
    /// break its own limits (ADR 0011, ERR-001). Nothing was saved; the
    /// job itself is unchanged.
    #[error(
        "{id}: the check state of the job could not be saved, it would break the check file's limits ({detail}); nothing was saved"
    )]
    CheckFileLimit { id: String, detail: String },
}

/// The kinds of file system failure the app explains differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IoKind {
    PermissionDenied,
    DiskFull,
    /// A link, or a folder with files, in the library's own folders
    /// ([`ForeignEntry`]).
    Foreign,
    Other,
}

impl StoreError {
    /// A stable, machine-readable code (`snake_case`).
    pub fn code(&self) -> &'static str {
        match self {
            StoreError::InvalidId(_) => "invalid_id",
            StoreError::NotFound(_) => "not_found",
            StoreError::Unreadable { .. } => "unreadable",
            StoreError::NewerFormat { .. } => "newer_format",
            StoreError::Io {
                kind: IoKind::PermissionDenied,
                ..
            } => "permission_denied",
            StoreError::Io {
                kind: IoKind::DiskFull,
                ..
            } => "disk_full",
            StoreError::Io {
                kind: IoKind::Foreign,
                ..
            } => "foreign_entry",
            StoreError::Io { .. } => "io",
            StoreError::NothingToRevert(_) => "nothing_to_revert",
            StoreError::RevertCreated(_) => "revert_created",
            StoreError::NoSuchChange { .. } => "no_such_change",
            StoreError::RevertConflict { .. } => "revert_conflict",
            StoreError::RevertStale { .. } => "revert_stale",
            StoreError::Busy(_) => "busy",
            StoreError::TooMany { .. } => "too_many",
            StoreError::RevertOutOfLimits { .. } => "revert_out_of_limits",
            StoreError::RevertOutOfLimitsDamaged { .. } => "revert_out_of_limits_damaged",
            StoreError::RevertOutside { .. } => "revert_outside",
            StoreError::CheckOpen { .. } => "check_open",
            StoreError::FixRoundsUsed(_) => "fix_rounds_used",
            StoreError::CheckFileLimit { .. } => "check_file_limit",
        }
    }

    /// The project the error is about, if any.
    pub fn id(&self) -> Option<&str> {
        match self {
            StoreError::InvalidId(id)
            | StoreError::NotFound(id)
            | StoreError::NothingToRevert(id)
            | StoreError::RevertCreated(id)
            | StoreError::Busy(id) => Some(id),
            StoreError::FixRoundsUsed(r) => Some(&r.id),
            StoreError::Unreadable { id, .. }
            | StoreError::NewerFormat { id, .. }
            | StoreError::NoSuchChange { id, .. }
            | StoreError::RevertConflict { id, .. }
            | StoreError::RevertStale { id, .. }
            | StoreError::TooMany { id, .. }
            | StoreError::RevertOutOfLimits { id, .. }
            | StoreError::RevertOutOfLimitsDamaged { id, .. }
            | StoreError::RevertOutside { id, .. }
            | StoreError::CheckOpen { id, .. }
            | StoreError::CheckFileLimit { id, .. } => Some(id),
            StoreError::Io { id, .. } => id.as_deref(),
        }
    }

    /// The underlying message (OS or parser error), if any.
    pub fn detail(&self) -> Option<&str> {
        match self {
            StoreError::Unreadable { detail, .. }
            | StoreError::Io { detail, .. }
            | StoreError::RevertConflict { detail, .. }
            | StoreError::RevertStale { detail, .. }
            | StoreError::TooMany { detail, .. }
            | StoreError::RevertOutOfLimits { detail, .. }
            | StoreError::RevertOutOfLimitsDamaged { detail, .. }
            | StoreError::RevertOutside { detail, .. }
            | StoreError::CheckFileLimit { detail, .. } => Some(detail),
            _ => None,
        }
    }

    pub(super) fn io(id: Option<&str>, e: std::io::Error) -> StoreError {
        let kind = match e.kind() {
            _ if is_foreign(&e) => IoKind::Foreign,
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                IoKind::PermissionDenied
            }
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => IoKind::DiskFull,
            _ => IoKind::Other,
        };
        StoreError::Io {
            id: id.map(str::to_string),
            kind,
            detail: e.to_string(),
        }
    }
}

/// The MCP server and the CLI pass errors on as text.
impl From<StoreError> for String {
    fn from(e: StoreError) -> String {
        e.to_string()
    }
}

/// A project file in the library folder that could not be read.
#[derive(Debug, Clone, Serialize)]
pub struct BrokenFile {
    pub id: String,
    pub code: &'static str,
    pub detail: String,
}

/// Something in the library's own folders that blocks work
/// ([`Store::foreign_entries`]).
#[derive(Debug, Clone, Serialize)]
pub struct ForeignItem {
    /// Its path in the library, e.g. `.trash` or `.activity/dum.lock`.
    pub id: String,
    /// `foreign_entry`.
    pub code: &'static str,
    /// English, with the full path, for the details view.
    pub detail: String,
    /// What it blocks: `activity` (a link or file in place of the job
    /// histories: no job can be saved), `files` (in place of the attached
    /// files: no new job, attachment, copy or restore), `trash` (no delete
    /// or restore), `exports` (no roof sheet or list export by the AI),
    /// `job_files` (in place of one job's files folder: no file can be
    /// attached to that job and it cannot be copied), `lock` (in place of one
    /// job's lock file: that job cannot be saved), `lock_fix` (in place of
    /// the helper file of one job's lock: saves of that job may be
    /// refused), `new_lock` (in place of the lock for new jobs: no new
    /// job).
    pub kind: &'static str,
    /// The job it is about, for `job_files`, `lock` and `lock_fix`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
}

/// Why work with a file other than the project file failed: an attachment,
/// a job bundle, an imported file. Like [`StoreError`] it has a stable
/// `code` the app translates; `detail` is English for the CLI, the MCP
/// server and the "Details" view.
///
/// Codes: those of [`StoreError`], `file_not_found`, `not_a_file` (a folder,
/// device or pipe), `too_large`, `unsupported_type`, `not_attachable` (a
/// file type a job does not carry), `invalid_name`, `out_of_range`,
/// `too_many`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{detail}")]
pub struct FileError {
    pub code: &'static str,
    /// The job the error is about, if any.
    pub id: Option<String>,
    pub detail: String,
}

impl FileError {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            id: None,
            detail: detail.into(),
        }
    }

    /// An operating system error on `path`, with the code the app explains.
    pub fn io(path: &Path, e: std::io::Error) -> Self {
        // Its text names the path already.
        if is_foreign(&e) {
            return Self::new("foreign_entry", e.to_string());
        }
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            _ => StoreError::io(None, std::io::Error::new(e.kind(), "")).code(),
        };
        Self::new(code, format!("{}: {e}", path.display()))
    }
}

impl From<StoreError> for FileError {
    fn from(e: StoreError) -> Self {
        FileError {
            code: e.code(),
            id: e.id().map(str::to_string),
            detail: e.to_string(),
        }
    }
}

impl From<FileError> for String {
    fn from(e: FileError) -> String {
        e.detail
    }
}

/// Something reading a job left out of it ([`Store::load_warnings`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoadWarning {
    /// `result_dropped`: a stored result with an impossible time;
    /// `labels_cut`: labels or names longer than
    /// [`crate::edit::MAX_LABEL_CHARS`] were cut.
    pub code: &'static str,
    pub detail: String,
}
