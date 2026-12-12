//! The report outbox (ADR 0008): every bug report is queued here as a ZIP
//! with a small sidecar, then sent by whoever has a relay (the app, the MCP
//! server). Std only and no network: sending is a closure the caller passes
//! to [`Outbox::drain`], so the queue is tested with a fake sender.
//!
//! ```text
//! <root>/outbox/<name>.zip     the report (format of `bugreport`)
//! <root>/outbox/<name>.json    sidecar, written before the ZIP is visible
//! <root>/outbox/<name>.lock    claim while one process sends it
//! <root>/sent.jsonl            the newest SENT_KEPT sent reports
//! <root>/staging/              where a report is built before it is queued
//! ```
//!
//! Everything read back from the folder is untrusted: a sidecar is parsed
//! field by field, a ZIP must be a plain file within the upload cap.
//!
//! A report an AI made over MCP is `held` (sidecar `needs_user`): no drain
//! sends it until the colleague confirms it in the app, whose Send passes
//! `user = true` ([`Outbox::drain_as`]; ADR 0008, amendment 2026-11-30).

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::bugreport::{self, Dest, LeftOut, Manifest, Request, Source};
use crate::store::{FileError, Store, now_ms};

/// Largest ZIP that is queued for sending, bytes.
pub const MAX_UPLOAD: u64 = 20 * 1024 * 1024;
/// The colleague's own reports (app) that may wait; an AI's held reports
/// are not counted against it (ARCH-2203).
pub const MAX_QUEUED: usize = 50;
/// Reports an AI made (`held`) that may wait for the colleague at once
/// (owner decision 4 of round 23); the next is refused `outbox_full`.
pub const MAX_HELD: usize = 5;
pub const MAX_QUEUED_BYTES: u64 = 256 * 1024 * 1024;
pub const SENT_KEPT: usize = 200;

const MAX_SIDECAR: u64 = 1024 * 1024;
const MAX_SENT_LOG: u64 = 4 * 1024 * 1024;
const MAX_NAMES: usize = 1000;
const STALE_LOCK: Duration = Duration::from_secs(15 * 60);
const MAX_BACKOFF_MS: u64 = 6 * 3600 * 1000;
/// The longest wait the relay may ask for (24 h) plus a margin: a `next_try_ms`
/// further ahead than this is a clock that jumped or a hostile sidecar.
const MAX_PARKED_MS: u64 = 25 * 3600 * 1000;
const MAX_JOB_NAME: usize = 200;

/// What the queue accepts; the defaults are the constants above.
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_upload: u64,
    pub max_queued: usize,
    pub max_queued_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_upload: MAX_UPLOAD,
            max_queued: MAX_QUEUED,
            max_queued_bytes: MAX_QUEUED_BYTES,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Queued {
    pub file_name: String,
    pub id: String,
    pub size: u64,
    /// `waiting`, `local` when this build cannot send, or `held` when it
    /// waits for the colleague's confirmation (made over MCP).
    pub state: String,
    /// Names inside the ZIP, `manifest.json` first.
    pub entries: Vec<String>,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub waiting: usize,
    pub failed: usize,
    pub local: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DrainResult {
    pub sent: usize,
    pub waiting: usize,
    pub failed: usize,
    /// Reports an AI made that wait for the colleague's confirmation in the
    /// app (counted in `waiting` or `failed` too, by their state).
    pub held: usize,
    /// Reports whose sidecar is damaged: nothing can send them; only Save
    /// as or Discard helps (ERR-2201).
    pub unreadable: usize,
    /// The code of the first send failure of this run; with `force` and
    /// none, `busy` when another process was sending one of them, else
    /// `unreadable` when one was damaged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Reports this run did not start because its time was used up
    /// (`SendFailure::NotStarted`) and that the background drain's next pass
    /// takes by itself (waiting and due): left as they were. Not an error;
    /// left out when none.
    #[serde(skip_serializing_if = "is_zero")]
    pub not_started: usize,
    /// Reports this run did not start because its time was used up and that
    /// no background pass sends by itself (`failed`, `local`, or waiting in a
    /// backoff; an AI's held report only when the colleague's own row Send
    /// ran out of time): left as they were, they go with the next Send now
    /// (a held one only with its row's Send; ARCH-001 of review 2026-12-12).
    /// Left out when none.
    #[serde(skip_serializing_if = "is_zero")]
    pub not_tried: usize,
}

/// The answer of a Send (the app's command, the preview bridge, the MCP
/// tool): `sent`, `waiting`, `failed`, `held`, `unreadable`, and
/// `last_error`, `not_started`, `not_tried` when there are any. One function,
/// so no caller drops a field.
pub fn send_answer(r: &DrainResult) -> Value {
    serde_json::to_value(r).unwrap_or_else(|_| json!({ "sent": r.sent }))
}

/// What the app's report list reads (`bug_report_outbox`): whether this
/// build can send, the counts, the queued reports, and the names in the
/// sent log, so a report is told "sent" only from that proof, never from
/// its absence in the queue (ERR-003 of review 2026-12-12).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QueueView {
    pub sendable: bool,
    pub counts: Counts,
    /// The queued reports, newest first, at most 100.
    pub reports: Vec<Listed>,
    /// The file names of the reports in the sent log (the newest
    /// [`SENT_KEPT`]).
    pub sent: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub file_id: String,
    pub issue_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFailure {
    Retry {
        code: String,
        after_s: Option<u64>,
    },
    Permanent {
        code: String,
    },
    /// Nothing was sent: the run's time is used up before this upload
    /// began. The report is left as it was (no attempt, no `last_error`,
    /// no backoff) and the run ends.
    NotStarted,
}

/// One report of [`Outbox::list`], queued or sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    pub file_name: String,
    /// `waiting`, `failed`, `local`, `held` (an AI made it; it waits for
    /// the colleague's Send) or `sent`.
    pub state: String,
    pub size: u64,
    pub created_ms: u64,
    pub source: String,
    /// Who made it: `user`, or the AI client's name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reporter: String,
    pub job_id: Option<String>,
    /// The description on one line, cut to 120 characters with "…".
    pub description: String,
    /// A held report's whole description (at most
    /// [`bugreport::MAX_DESCRIPTION`] characters, its lines kept), for the
    /// colleague to read before its Send (owner decision 6 of audit r24,
    /// ARCH-2302); `None` for the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_url: Option<String>,
    /// The parts the report holds (`job`, `customer`, `files`, `history`,
    /// `snapshot`, `log`), for the colleague to see before a held report's
    /// Send (ARCH-2204); empty for a sent or damaged one.
    pub includes: Vec<String>,
    /// How many attached drawings are inside.
    pub drawings: u64,
    /// A send of it runs right now (a live claim, in this process or
    /// another one); left out when not.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sending: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listing {
    pub reports: Vec<Listed>,
    pub skipped: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Failed,
    Local,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Failed => "failed",
            State::Local => "local",
        }
    }
}

/// A sidecar that passed every check.
struct Side {
    id: String,
    file_name: String,
    size: u64,
    queued_ms: u64,
    attempts: u64,
    next_try_ms: u64,
    state: State,
    last_error: Option<String>,
    job_id: Option<String>,
    meta: Value,
    /// Made over MCP: sent only after the colleague's confirmation.
    needs_user: bool,
    /// The app version that recorded a permanent failure: a `bad_key`
    /// from another version is tried once more by itself (ARCH-2104).
    failed_version: Option<String>,
    /// The job's name as the report has it, for the list on this computer
    /// only (it is not in `meta`, so it never reaches the issue).
    job_name: Option<String>,
    /// The number of drawings inside (sidecars before round 23: none).
    drawings: Option<u64>,
    /// Set when the relay took the report but its line could not be
    /// written to the sent log: the proof of the send (`sent_ms`,
    /// `file_id`, `issue_url`) is kept here, the report is never uploaded
    /// again, and a later pass writes the line and removes it (ARCH-001 of
    /// review 2026-12-12-fix79).
    sent: Option<Value>,
}

impl Side {
    /// `held` for a report waiting for the colleague, else its state.
    fn shown_state(&self) -> &'static str {
        if self.needs_user && self.state != State::Failed {
            "held"
        } else {
            self.state.as_str()
        }
    }

    fn to_json(&self) -> Value {
        let mut v = json!({
            "v": 1,
            "id": self.id,
            "file_name": self.file_name,
            "size": self.size,
            "queued_ms": self.queued_ms,
            "attempts": self.attempts,
            "next_try_ms": self.next_try_ms,
            "state": self.state.as_str(),
            "last_error": self.last_error,
            "job_id": self.job_id,
            "meta": self.meta,
            "needs_user": self.needs_user,
            "failed_version": self.failed_version,
            "job_name": self.job_name,
            "drawings": self.drawings,
        });
        if let (Some(sent), Some(o)) = (&self.sent, v.as_object_mut()) {
            o.insert("sent".into(), sent.clone());
        }
        v
    }

    /// The receipt the relay gave, kept in the sidecar of a report whose
    /// sent line could not be written.
    fn kept_receipt(&self) -> Option<Receipt> {
        let s = self.sent.as_ref()?;
        Some(Receipt {
            file_id: bugreport::line(s["file_id"].as_str().unwrap_or(""), 200),
            issue_url: github_url(s["issue_url"].as_str()),
        })
    }
}

pub struct Outbox {
    root: PathBuf,
}

// ------------------------------------------------------------ small helpers

/// `len` hex digits from the standard library's randomly seeded hasher
/// (with the time, a counter and the process id): unique, not a secret
/// key.
pub(crate) fn random_hex(len: usize) -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let mut out = String::new();
    while out.len() < len {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.write_u64(N.fetch_add(1, Ordering::Relaxed));
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out.truncate(len);
    out
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A code or short label: ASCII letters, digits, `_` and `-` only.
fn code_text(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(40)
        .collect()
}

fn github_url(v: Option<&str>) -> Option<String> {
    v.filter(|u| u.starts_with("https://github.com/") && u.len() <= 300)
        .map(str::to_string)
}

fn err_io(path: &Path, e: std::io::Error) -> FileError {
    FileError::io(path, e)
}

fn bad_name(name: &str) -> FileError {
    FileError::new(
        "invalid_name",
        format!(
            "`{}` is not the name of a bug report",
            bugreport::line(name, 120)
        ),
    )
}

fn not_found(name: &str) -> FileError {
    FileError::new(
        "file_not_found",
        format!("no queued or sent report `{}`", bugreport::line(name, 120)),
    )
}

/// The install id: 8 hex characters made once per computer.
fn install_id() -> String {
    let path = crate::settings::config_dir().join("install-id");
    if let Ok(bytes) = crate::store::read_regular(&path, 64)
        && let Ok(s) = String::from_utf8(bytes)
        && is_hex(s.trim(), 8)
    {
        return s.trim().to_string();
    }
    let id = random_hex(8);
    let _ = fs::create_dir_all(crate::settings::config_dir());
    let _ = crate::store::write_atomic_bytes(&path, id.as_bytes());
    id
}

/// The part of a report the issue is built from, field by field. Customer
/// name and address, the job name, the colleague's name, steps, notices,
/// settings, paths and log text are never in it: they stay in the ZIP
/// (ADR 0008, amendment 2026-11-30).
pub fn issue_meta(report: &Value, manifest: &Manifest) -> Value {
    let str_at = |v: &Value, max: usize| -> Option<Value> {
        v.as_str().map(|s| json!(bugreport::line(s, max)))
    };
    let mut m = Map::new();
    m.insert(
        "description".into(),
        json!(bugreport::text(
            report["description"].as_str().unwrap_or(""),
            bugreport::MAX_DESCRIPTION,
            true
        )),
    );
    m.insert(
        "app_version".into(),
        str_at(&report["app"]["version"], 40).unwrap_or(Value::Null),
    );
    m.insert(
        "engine_version".into(),
        str_at(&report["app"]["engine_version"], 40).unwrap_or(Value::Null),
    );
    m.insert(
        "os".into(),
        str_at(&report["system"]["os"], 40).unwrap_or(Value::Null),
    );
    if let Some(v) = str_at(&report["system"]["os_version"], 60) {
        m.insert("os_version".into(), v);
    }
    m.insert(
        "arch".into(),
        str_at(&report["system"]["arch"], 40).unwrap_or(Value::Null),
    );
    if let Some(v) = str_at(&report["ui"]["locale"], 20) {
        m.insert("locale".into(), v);
    }
    m.insert(
        "source".into(),
        json!(bugreport::line(&manifest.source, 20)),
    );
    m.insert(
        "reporter".into(),
        json!(bugreport::line(
            report["reporter"].as_str().unwrap_or(""),
            100
        )),
    );
    if let Some(v) = str_at(&report["ui"]["screen"], 100) {
        m.insert("screen".into(), v);
    }
    let job = &report["job"];
    if let Some(v) = str_at(&job["status"], 40) {
        m.insert("job_status".into(), v);
    }
    m.insert(
        "calculation_ok".into(),
        json!(report["calculation"]["ok"].as_bool().unwrap_or(false)),
    );
    if let Some(v) = str_at(&report["calculation"]["error"]["code"], 60) {
        m.insert("calculation_error_code".into(), v);
    }
    let mut included = Map::new();
    for k in ["job", "customer", "files", "history", "snapshot", "log"] {
        included.insert(
            k.into(),
            json!(report["included"][k].as_bool().unwrap_or(false)),
        );
    }
    m.insert("included".into(), Value::Object(included));
    let left: Vec<Value> = manifest
        .left_out
        .iter()
        .take(20)
        .map(|l| json!({ "part": code_text(&l.part), "reason": code_text(&l.reason) }))
        .collect();
    m.insert("left_out".into(), json!(left));
    m.insert("created_ms".into(), json!(manifest.created_ms));
    Value::Object(m)
}

impl Outbox {
    /// `<config folder>/reports`, shared by the app and the MCP server.
    pub fn open_default() -> Outbox {
        Outbox {
            root: crate::settings::config_dir().join("reports"),
        }
    }

    pub fn at(root: &Path) -> Outbox {
        Outbox {
            root: root.to_path_buf(),
        }
    }

    fn dir(&self) -> PathBuf {
        self.root.join("outbox")
    }

    fn staging(&self) -> PathBuf {
        self.root.join("staging")
    }

    fn sent_path(&self) -> PathBuf {
        self.root.join("sent.jsonl")
    }

    fn zip_path(&self, name: &str) -> PathBuf {
        self.dir().join(name)
    }

    fn side_path(&self, name: &str) -> PathBuf {
        self.zip_path(name).with_extension("json")
    }

    fn lock_path(&self, name: &str) -> PathBuf {
        self.zip_path(name).with_extension("lock")
    }

    fn ensure_dirs(&self) -> Result<(), FileError> {
        fs::create_dir_all(&self.root).map_err(|e| err_io(&self.root, e))?;
        for d in [self.dir(), self.staging()] {
            crate::store::own_folder(&d).map_err(|e| err_io(&d, e))?;
        }
        Ok(())
    }

    /// Names of the report files in the outbox, oldest first; empty when
    /// the folder cannot be read (the queries that must not pass a fault
    /// for an empty queue use [`Outbox::try_names`]).
    fn names(&self) -> Vec<String> {
        self.try_names().unwrap_or_default()
    }

    /// [`Outbox::names`] that says when the folder cannot be read: only a
    /// folder that does not exist yet is an empty queue (ERR-003 of review
    /// 2026-12-12: a fail-open read made a queued report look sent).
    fn try_names(&self) -> Result<Vec<String>, FileError> {
        let dir = self.dir();
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(err_io(&dir, e)),
        };
        let mut v: Vec<String> = Vec::new();
        for e in rd {
            let e = e.map_err(|e| err_io(&dir, e))?;
            if let Ok(n) = e.file_name().into_string()
                && bugreport::is_report_name(&n)
            {
                v.push(n);
                if v.len() >= MAX_NAMES {
                    break;
                }
            }
        }
        v.sort();
        Ok(v)
    }

    /// The size of a queued ZIP when it is a plain file within the cap.
    fn zip_size(&self, name: &str) -> Option<u64> {
        let m = fs::symlink_metadata(self.zip_path(name)).ok()?;
        (m.is_file() && m.len() <= MAX_UPLOAD).then_some(m.len())
    }

    /// The sidecar of `name`, checked; `None` when anything is wrong.
    fn read_side(&self, name: &str) -> Option<Side> {
        let size = self.zip_size(name)?;
        let bytes = crate::store::read_regular(&self.side_path(name), MAX_SIDECAR).ok()?;
        let v: Value = serde_json::from_slice(&bytes).ok()?;
        let o = v.as_object()?;
        if o.get("v")?.as_u64()? != 1 {
            return None;
        }
        let id = o.get("id")?.as_str()?;
        if !is_hex(id, 32) || o.get("file_name")?.as_str()? != name {
            return None;
        }
        let state = match o.get("state")?.as_str()? {
            "waiting" => State::Waiting,
            "failed" => State::Failed,
            "local" => State::Local,
            _ => return None,
        };
        let meta = o.get("meta")?.clone();
        if !meta.is_object() {
            return None;
        }
        let last_error = match o.get("last_error") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(code_text(s)),
            Some(_) => return None,
        };
        let job_id = o
            .get("job_id")
            .and_then(Value::as_str)
            .map(|s| bugreport::line(s, 100));
        let needs_user = match o.get("needs_user") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return None,
        };
        let failed_version = o
            .get("failed_version")
            .and_then(Value::as_str)
            .map(|s| bugreport::line(s, 40));
        let job_name = o
            .get("job_name")
            .and_then(Value::as_str)
            .map(|s| bugreport::line(s, 200));
        let drawings = o
            .get("drawings")
            .and_then(Value::as_u64)
            .map(|n| n.min(MAX_NAMES as u64));
        let sent = match o.get("sent") {
            None | Some(Value::Null) => None,
            Some(Value::Object(m)) => Some(json!({
                "sent_ms": m.get("sent_ms").and_then(Value::as_u64).unwrap_or(0),
                "file_id": bugreport::line(m.get("file_id").and_then(Value::as_str).unwrap_or(""), 200),
                "issue_url": github_url(m.get("issue_url").and_then(Value::as_str)),
            })),
            Some(_) => return None,
        };
        Some(Side {
            id: id.to_string(),
            file_name: name.to_string(),
            size,
            queued_ms: o.get("queued_ms")?.as_u64()?,
            attempts: o.get("attempts")?.as_u64()?,
            next_try_ms: o.get("next_try_ms")?.as_u64()?,
            state,
            last_error,
            job_id,
            meta,
            needs_user,
            failed_version,
            job_name,
            drawings,
            sent,
        })
    }

    fn write_side(&self, side: &Side) -> Result<(), FileError> {
        let path = self.side_path(&side.file_name);
        let bytes = serde_json::to_vec(&side.to_json())
            .map_err(|e| FileError::new("internal", e.to_string()))?;
        crate::store::write_atomic_bytes(&path, &bytes).map_err(|e| err_io(&path, e))
    }

    // ------------------------------------------------------------ enqueue

    pub fn enqueue(
        &self,
        store: &Store,
        req: &Request,
        local_only: bool,
    ) -> Result<Queued, FileError> {
        self.enqueue_with(store, req, local_only, &Limits::default())
    }

    /// Builds the report (dropping drawings, history and the 3D picture, in
    /// this order, until it fits `limits.max_upload`) and queues it.
    pub fn enqueue_with(
        &self,
        store: &Store,
        req: &Request,
        local_only: bool,
        limits: &Limits,
    ) -> Result<Queued, FileError> {
        self.ensure_dirs()?;
        let (count, bytes) = self.totals();
        // An AI's reports wait for the colleague, at most MAX_HELD of them,
        // and never take the room of the colleague's own (ARCH-2203).
        let held = self.held();
        if req.source == Source::Mcp && held >= MAX_HELD {
            return Err(held_full(local_only));
        }
        if count.saturating_sub(held) >= limits.max_queued {
            return Err(outbox_full());
        }
        let staging = self.staging();
        const LEVELS: [&[&str]; 4] = [
            &[],
            &["files"],
            &["files", "history"],
            &["files", "history", "model"],
        ];
        // Attachments that alone exceed the cap make the first build pointless.
        let mut level = 0;
        if req.include.job
            && req.include.files
            && let Some(id) = req.job_id.as_deref()
            && let Ok(list) = store.try_attachments(id)
            && list.iter().map(|a| a.size).sum::<u64>() > limits.max_upload
        {
            level = 1;
        }
        let mut built = None;
        while level < LEVELS.len() {
            let c =
                bugreport::create_with(store, req, &Dest::Folder(staging.clone()), LEVELS[level])?;
            if c.size <= limits.max_upload {
                built = Some(c);
                break;
            }
            let _ = fs::remove_file(&c.path);
            level += 1;
        }
        let Some(created) = built else {
            return Err(FileError::new(
                "too_large",
                format!(
                    "the report is larger than {} MB even without drawings, history and the 3D picture",
                    limits.max_upload >> 20
                ),
            ));
        };
        let cleanup = |e: FileError| {
            let _ = fs::remove_file(&created.path);
            e
        };
        if bytes.saturating_add(created.size) > limits.max_queued_bytes {
            return Err(cleanup(outbox_full()));
        }
        let read = bugreport::read(&staging, &created.file_name).map_err(&cleanup)?;
        let mut meta = issue_meta(&read["report"], &created.manifest);
        if let Some(m) = meta.as_object_mut() {
            m.insert("install".into(), json!(install_id()));
        }
        // The name the report itself carries (blanked of the customer when
        // that was left out); kept on this computer for the list.
        let job_name = read["report"]["job"]["name"]
            .as_str()
            .map(|n| bugreport::line(n, MAX_JOB_NAME));
        // An AI's report waits for the colleague (owner decision 4).
        let needs_user = req.source == Source::Mcp;
        let id = random_hex(32);
        let stem = created
            .file_name
            .strip_suffix(".zip")
            .unwrap_or(&created.file_name)
            .to_string();
        // An AI's report is counted again and placed under one lock for
        // the whole outbox, so several MCP servers at once never hold more
        // than MAX_HELD (audit r24 ARCH-2303); the lock is held for the
        // milliseconds of the count and the placing, not the build.
        let _held_lock = if needs_user {
            let Some(lock) = self.lock_named("held.lock") else {
                return Err(cleanup(FileError::new(
                    "busy",
                    "another report is being queued; try again in a moment",
                )));
            };
            if self.held() >= MAX_HELD {
                return Err(cleanup(held_full(local_only)));
            }
            Some(lock)
        } else {
            None
        };
        let mut placed = None;
        // One name, one report for its whole life: never the name of a
        // report that was sent, nor one in the queue (the id's start is
        // then added).
        let used: std::collections::BTreeSet<String> = self
            .sent_lines()
            .0
            .iter()
            .filter_map(|l| l["file_name"].as_str().map(str::to_string))
            .collect();
        let id8 = &id[..8];
        for n in 1..1000 {
            let name = match n {
                1 => format!("{stem}.zip"),
                2 => format!("{stem}-{id8}.zip"),
                _ => format!("{stem}-{id8}-{n}.zip"),
            };
            let zip = self.zip_path(&name);
            if used.contains(&name)
                || !bugreport::is_report_name(&name)
                || fs::symlink_metadata(&zip).is_ok()
            {
                continue;
            }
            // The sidecar claims the name and is complete before the ZIP
            // shows up under it.
            let side = Side {
                id: id.clone(),
                file_name: name.clone(),
                size: created.size,
                queued_ms: now_ms(),
                attempts: 0,
                next_try_ms: 0,
                state: if local_only {
                    State::Local
                } else {
                    State::Waiting
                },
                last_error: None,
                job_id: req.job_id.as_deref().map(|s| bugreport::line(s, 100)),
                meta: meta.clone(),
                needs_user,
                failed_version: None,
                job_name: job_name.clone(),
                drawings: Some(
                    created
                        .manifest
                        .entries
                        .iter()
                        .filter(|e| e.name.starts_with("job/files/"))
                        .count() as u64,
                ),
                sent: None,
            };
            let sp = self.side_path(&name);
            let bytes = serde_json::to_vec(&side.to_json())
                .map_err(|e| cleanup(FileError::new("internal", e.to_string())))?;
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&sp)
            {
                Ok(mut f) => {
                    let ok = f.write_all(&bytes).and_then(|()| f.sync_all());
                    drop(f);
                    if let Err(e) = ok {
                        let _ = fs::remove_file(&sp);
                        return Err(cleanup(err_io(&sp, e)));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(cleanup(err_io(&sp, e))),
            }
            if let Err(e) = fs::rename(&created.path, &zip) {
                let _ = fs::remove_file(&sp);
                return Err(cleanup(err_io(&zip, e)));
            }
            crate::store::sync_parent(&zip);
            placed = Some((name, side.shown_state()));
            break;
        }
        let Some((file_name, state)) = placed else {
            return Err(cleanup(FileError::new(
                "invalid_name",
                "too many reports with the same name",
            )));
        };
        crate::applog::line("INFO", "report queued");
        Ok(Queued {
            file_name,
            id,
            size: created.size,
            state: state.into(),
            entries: std::iter::once("manifest.json".to_string())
                .chain(created.manifest.entries.iter().map(|e| e.name.clone()))
                .collect(),
            left_out: created.manifest.left_out,
        })
    }

    /// Where a report is now: `waiting`, `failed`, `local`, `held`, or
    /// `sent` when it left the queue.
    pub fn status(&self, name: &str) -> &'static str {
        if !bugreport::is_report_name(name) || fs::symlink_metadata(self.zip_path(name)).is_err() {
            return "sent";
        }
        match self.read_side(name) {
            Some(s) if self.kept_as_sent(&s) => "sent",
            Some(s) => s.shown_state(),
            None => "failed",
        }
    }

    /// Whether the relay took `side` but its sent line is not written yet:
    /// the proof is in its sidecar, or (when that could not be written
    /// either) in this process's memory.
    fn kept_as_sent(&self, side: &Side) -> bool {
        side.sent.is_some()
            || UNLOGGED
                .lock()
                .is_ok_and(|m| m.contains_key(&self.side_path(&side.file_name)))
    }

    /// How many queued reports wait for the colleague's confirmation.
    pub fn held(&self) -> usize {
        self.names()
            .iter()
            .filter(|n| self.read_side(n).is_some_and(|s| s.shown_state() == "held"))
            .count()
    }

    /// The code that last stopped a queued report, if any.
    pub fn last_error(&self, name: &str) -> Option<String> {
        if !bugreport::is_report_name(name) {
            return None;
        }
        match self.read_side(name) {
            Some(s) => s.last_error,
            None => Some("unreadable".into()),
        }
    }

    /// Number and bytes of the queued ZIPs.
    fn totals(&self) -> (usize, u64) {
        let names = self.names();
        let bytes = names
            .iter()
            .map(|n| {
                fs::symlink_metadata(self.zip_path(n))
                    .map(|m| m.len())
                    .unwrap_or(0)
            })
            .sum();
        (names.len(), bytes)
    }

    // ------------------------------------------------------------ queries

    pub fn counts(&self) -> Counts {
        self.counts_of(self.names())
    }

    /// [`Outbox::counts`] that says when the outbox folder cannot be read,
    /// for the counts the app pushes: never zeros from a failed read.
    pub fn try_counts(&self) -> Result<Counts, FileError> {
        Ok(self.counts_of(self.try_names()?))
    }

    fn counts_of(&self, names: Vec<String>) -> Counts {
        let mut c = Counts::default();
        for n in names {
            match self.read_side(&n) {
                // Sent; only its line in the sent log is still to write.
                Some(s) if self.kept_as_sent(&s) => {}
                Some(s) => match s.state {
                    State::Waiting => c.waiting += 1,
                    State::Local => c.local += 1,
                    State::Failed => c.failed += 1,
                },
                None => c.failed += 1,
            }
        }
        c
    }

    /// The sent lines with the name each is listed and read under: the
    /// queued name, or - when an earlier line has it already - the name with
    /// the report id's first 8 characters before `.zip`.
    fn sent_named(&self) -> (Vec<(String, Value)>, usize) {
        let (lines, skipped) = self.sent_lines();
        let mut used = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for l in lines {
            let mut name = l["file_name"].as_str().unwrap_or("").to_string();
            if !used.insert(name.clone()) {
                let id8 = l["id"]
                    .as_str()
                    .unwrap_or("")
                    .get(..8)
                    .unwrap_or("")
                    .to_string();
                let stem = name.strip_suffix(".zip").unwrap_or(&name).to_string();
                name = format!("{stem}-{id8}.zip");
                used.insert(name.clone());
            }
            out.push((name, l));
        }
        (out, skipped)
    }

    fn sent_lines(&self) -> (Vec<Value>, usize) {
        self.try_sent_lines().unwrap_or_default()
    }

    /// The sent log's lines; a log that does not exist yet is empty, one
    /// that exists but cannot be read (a folder in its place, too large, held
    /// by another program) is an error: it is no proof that nothing was sent.
    fn try_sent_lines(&self) -> Result<(Vec<Value>, usize), FileError> {
        let path = self.sent_path();
        if fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            return Ok((Vec::new(), 0));
        }
        let bytes = crate::store::read_regular(&path, MAX_SENT_LOG)?;
        let text = String::from_utf8_lossy(&bytes);
        let mut out = Vec::new();
        let mut skipped = 0;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Value>(l) {
                Ok(v)
                    if v["id"].as_str().is_some_and(|i| is_hex(i, 32))
                        && v["file_name"]
                            .as_str()
                            .is_some_and(bugreport::is_report_name) =>
                {
                    out.push(v)
                }
                _ => skipped += 1,
            }
        }
        Ok((out, skipped))
    }

    /// Queued reports and sent lines together, newest first (by the time in
    /// the file name), at most `limit`.
    pub fn list(&self, limit: usize) -> Result<Listing, FileError> {
        let mut all: Vec<Listed> = Vec::new();
        for name in self.try_names()? {
            let size = fs::symlink_metadata(self.zip_path(&name)).map_or(0, |m| m.len());
            // The same liveness `discard_as` answers `busy` by.
            let sending = !lock_is_stale(&self.lock_path(&name));
            all.push(match self.read_side(&name) {
                Some(s) if self.kept_as_sent(&s) => Listed {
                    file_name: name,
                    state: "sent".into(),
                    size: s.size,
                    created_ms: s
                        .sent
                        .as_ref()
                        .and_then(|v| v["sent_ms"].as_u64())
                        .unwrap_or(0),
                    source: bugreport::line(s.meta["source"].as_str().unwrap_or(""), 20),
                    reporter: String::new(),
                    job_id: s.job_id.clone(),
                    description: bugreport::line(s.meta["description"].as_str().unwrap_or(""), 120),
                    full_description: None,
                    job_name: None,
                    last_error: None,
                    issue_url: s
                        .sent
                        .as_ref()
                        .and_then(|v| github_url(v["issue_url"].as_str())),
                    includes: Vec::new(),
                    drawings: 0,
                    sending: false,
                },
                Some(s) => Listed {
                    file_name: name,
                    state: s.shown_state().into(),
                    size: s.size,
                    created_ms: s.queued_ms,
                    source: bugreport::line(s.meta["source"].as_str().unwrap_or(""), 20),
                    reporter: bugreport::line(s.meta["reporter"].as_str().unwrap_or(""), 100),
                    job_id: s.job_id.clone(),
                    // Cut with its mark (audit r24 ARCH-2302), and whole
                    // for a held row, which the colleague reads before
                    // its Send.
                    description: bugreport::line(s.meta["description"].as_str().unwrap_or(""), 120),
                    full_description: (s.shown_state() == "held").then(|| {
                        bugreport::text(
                            s.meta["description"].as_str().unwrap_or(""),
                            bugreport::MAX_DESCRIPTION,
                            true,
                        )
                    }),
                    // Older sidecars kept the name in `meta`.
                    job_name: s.job_name.clone().or_else(|| {
                        s.meta["job_name"]
                            .as_str()
                            .map(|n| bugreport::line(n, MAX_JOB_NAME))
                    }),
                    last_error: s.last_error,
                    issue_url: None,
                    includes: included_parts(&s.meta),
                    drawings: s.drawings.unwrap_or(0),
                    sending,
                },
                None => Listed {
                    file_name: name,
                    state: "failed".into(),
                    size,
                    created_ms: 0,
                    source: String::new(),
                    reporter: String::new(),
                    job_id: None,
                    description: String::new(),
                    full_description: None,
                    job_name: None,
                    last_error: Some("unreadable".into()),
                    issue_url: None,
                    includes: Vec::new(),
                    drawings: 0,
                    sending: false,
                },
            });
        }
        let (sent, skipped) = self.sent_named();
        for (name, l) in sent {
            if all.iter().any(|r| r.file_name == name) {
                continue;
            }
            all.push(Listed {
                file_name: name,
                state: "sent".into(),
                size: l["size"].as_u64().unwrap_or(0),
                created_ms: l["sent_ms"].as_u64().unwrap_or(0),
                source: bugreport::line(l["source"].as_str().unwrap_or(""), 20),
                reporter: String::new(),
                job_id: l["job_id"].as_str().map(|s| bugreport::line(s, 100)),
                description: bugreport::line(l["description"].as_str().unwrap_or(""), 120),
                full_description: None,
                job_name: None,
                last_error: None,
                issue_url: github_url(l["issue_url"].as_str()),
                includes: Vec::new(),
                drawings: 0,
                sending: false,
            });
        }
        all.sort_by(|a, b| b.file_name.cmp(&a.file_name));
        all.truncate(limit);
        Ok(Listing {
            reports: all,
            skipped,
        })
    }

    /// The app's view of the queue ([`QueueView`]). The queue is read
    /// before the sent log, and a send keeps its proof before it removes
    /// the report (the line in the sent log, or - when that line could not
    /// be written - the report stays queued with the proof in its sidecar
    /// and is listed sent), so a report missing from both lists was not
    /// sent by this outbox. An outbox folder or a sent log that exists but
    /// cannot be read is an error, never an empty list.
    pub fn queue_view(&self, sendable: bool) -> Result<QueueView, FileError> {
        let all = self.list(MAX_NAMES + SENT_KEPT + 1)?.reports;
        // `list` reads the log fail-open; here an unreadable one is no proof.
        self.try_sent_lines()?;
        let (sent, queued): (Vec<Listed>, Vec<Listed>) =
            all.into_iter().partition(|r| r.state == "sent");
        let mut reports = queued;
        reports.truncate(100);
        Ok(QueueView {
            sendable,
            counts: self.try_counts()?,
            reports,
            sent: sent.into_iter().map(|r| r.file_name).collect(),
        })
    }

    /// What a Send answers when this build cannot send: nothing sent, the
    /// counts as they are.
    pub fn idle_result(&self) -> DrainResult {
        let c = self.counts();
        DrainResult {
            waiting: c.waiting,
            failed: c.failed,
            held: self.held(),
            ..DrainResult::default()
        }
    }

    /// A queued report (`state`, `manifest`, `report`) or a sent one
    /// (`state: "sent"`, `sent`).
    pub fn read(&self, name: &str) -> Result<Value, FileError> {
        if !bugreport::is_report_name(name) {
            return Err(bad_name(name));
        }
        if fs::symlink_metadata(self.zip_path(name)).is_ok() {
            let state = self.read_side(name).map_or("failed", |s| s.shown_state());
            if self.zip_size(name).is_none() {
                return Err(FileError::new(
                    "unreadable",
                    format!("{}: not a readable report", bugreport::line(name, 120)),
                ));
            }
            let mut v = bugreport::read(&self.dir(), name)?;
            v["state"] = json!(state);
            return Ok(v);
        }
        let (sent, _) = self.sent_named();
        match sent.into_iter().find(|(n, _)| n == name) {
            Some((_, l)) => Ok(json!({ "state": "sent", "sent": l })),
            None => Err(not_found(name)),
        }
    }

    pub fn discard(&self, name: &str) -> Result<(), FileError> {
        self.discard_as(name, false)
    }

    /// [`Outbox::discard`] for an AI over MCP (owner decision 3 of audit
    /// r25, ARCH-2402): only a report an AI made (`source: mcp`) is
    /// discarded; the colleague's own report, or one whose sidecar cannot
    /// be read, is refused `not_yours` and stays: the colleague discards
    /// it in the app's report list.
    pub fn discard_by_ai(&self, name: &str) -> Result<(), FileError> {
        self.discard_as(name, true)
    }

    fn discard_as(&self, name: &str, ai: bool) -> Result<(), FileError> {
        if !bugreport::is_report_name(name) {
            return Err(bad_name(name));
        }
        let zip = self.zip_path(name);
        if fs::symlink_metadata(&zip).is_err() {
            return Err(not_found(name));
        }
        if ai
            && !self
                .read_side(name)
                .is_some_and(|s| s.meta["source"].as_str() == Some(Source::Mcp.as_str()))
        {
            return Err(FileError::new(
                "not_yours",
                "not_yours: this report was made by the user in Tectora, not by an AI: you cannot discard it; ask the user to discard it in Tectora's report list (the count beside Report a bug) if they want",
            ));
        }
        if !lock_is_stale(&self.lock_path(name)) {
            return Err(FileError::new(
                "busy",
                "the report is being sent right now; try again in a moment",
            ));
        }
        fs::remove_file(&zip).map_err(|e| err_io(&zip, e))?;
        let _ = fs::remove_file(self.side_path(name));
        let _ = fs::remove_file(self.lock_path(name));
        Ok(())
    }

    /// Copies a queued report to `dest` (Save as): an absolute plain `*.zip`
    /// name in an existing folder. The queued report stays.
    pub fn export(&self, name: &str, dest: &Path) -> Result<(), FileError> {
        if !bugreport::is_report_name(name) {
            return Err(bad_name(name));
        }
        let invalid =
            |why: &str| FileError::new("invalid_name", format!("{}: {why}", dest.display()));
        if !dest.is_absolute() {
            return Err(FileError::new(
                "invalid_input",
                format!("{}: the path must be absolute", dest.display()),
            ));
        }
        let file = dest.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let stem = file
            .get(..file.len().saturating_sub(4))
            .unwrap_or("")
            .trim_matches([' ', '.']);
        if !file.to_ascii_lowercase().ends_with(".zip")
            || stem.is_empty()
            || !crate::store::valid_file_name(file)
        {
            return Err(invalid("the file must be a plain file name ending in .zip"));
        }
        let parent = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| invalid("no folder"))?;
        if !fs::metadata(parent).is_ok_and(|m| m.is_dir()) {
            return Err(invalid("the folder does not exist"));
        }
        if let (Ok(a), Ok(b)) = (parent.canonicalize(), self.root.canonicalize())
            && a.starts_with(&b)
        {
            return Err(invalid("choose a folder outside the report queue"));
        }
        if let Ok(m) = fs::symlink_metadata(dest)
            && !m.is_file()
        {
            return Err(invalid("not a file"));
        }
        if self.zip_size(name).is_none() {
            return Err(not_found(name));
        }
        let src = self.zip_path(name);
        let part = parent.join(format!(".tectora-export-{}.part", std::process::id()));
        let _ = fs::remove_file(&part);
        let copied = fs::copy(&src, &part)
            .map_err(|e| err_io(dest, e))
            .and_then(|_| fs::rename(&part, dest).map_err(|e| err_io(dest, e)));
        if copied.is_err() {
            let _ = fs::remove_file(&part);
        }
        copied
    }

    // ------------------------------------------------------------ drain

    /// Sends what is due through `send`: everything with `force` (also a
    /// `failed` or `local` report), else only the waiting ones whose time has
    /// come. A report an AI made (`held`) is never sent by it: only
    /// [`drain_as`](Self::drain_as) with `user`. The first `offline` (or
    /// `rate_limited`) failure ends the sending: the due reports after it
    /// are not tried and carry that code as their reason. After
    /// [`SendFailure::NotStarted`] the reports from there on are only
    /// counted (`not_started` / `not_tried`). `send` gets
    /// `{ id, file_name, meta }` and the ZIP path.
    pub fn drain(
        &self,
        now_ms: u64,
        force: bool,
        send: &mut dyn FnMut(&Value, &Path) -> Result<Receipt, SendFailure>,
    ) -> DrainResult {
        self.drain_as(None, now_ms, force, false, send)
    }

    /// [`drain`](Self::drain) for the one report `only` (right after it was
    /// queued), or for all with `None`.
    pub fn drain_only(
        &self,
        only: Option<&str>,
        now_ms: u64,
        force: bool,
        send: &mut dyn FnMut(&Value, &Path) -> Result<Receipt, SendFailure>,
    ) -> DrainResult {
        self.drain_as(only, now_ms, force, false, send)
    }

    /// [`drain_only`](Self::drain_only) that says whether the colleague
    /// pressed Send in the app (`user`): only then are the reports an AI
    /// made (`held`) sent too. MCP tools and the background drain pass
    /// `false`.
    pub fn drain_as(
        &self,
        only: Option<&str>,
        now_ms: u64,
        force: bool,
        user: bool,
        send: &mut dyn FnMut(&Value, &Path) -> Result<Receipt, SendFailure>,
    ) -> DrainResult {
        let mut sent = 0;
        let mut unreadable = 0;
        // Another process sends one of them right now (ERR-2203).
        let mut busy = false;
        let mut first_error: Option<String> = None;
        // Set when the relay's limit is used up (with the time it asked
        // for) or the line is down (`offline`, no time): the reports not
        // yet tried are not tried in this run; they carry that code as
        // their reason, so the UI tells it at once, without an attempt
        // counted, and wait as long as the one that was tried (ERR-001 of
        // review 2026-12-12).
        let mut park: Option<(Option<u64>, String)> = None;
        // Set when the sender said the run's time is used up: the due
        // reports from there on are only counted, never claimed or touched.
        let mut run_over = false;
        let mut not_started = 0usize;
        let mut not_tried = 0usize;
        for name in self.names() {
            if only.is_some_and(|o| o != name) {
                continue;
            }
            let Some(side) = self.read_side(&name) else {
                // Nothing can be sent from a damaged sidecar: counted, and
                // named by an explicit Send now only when no send failed
                // (ERR-2102, ERR-2201).
                unreadable += 1;
                continue;
            };
            // The relay took it before, its sent line is still to write:
            // never uploaded again; the line is written now if it can be.
            if self.kept_as_sent(&side) {
                if let Some(_claim) = self.claim(&name)
                    && let Some(side) = self.read_side(&name)
                {
                    self.log_kept(&side);
                }
                continue;
            }
            if side.needs_user && !user {
                continue;
            }
            let due = force || due_by_itself(&side, now_ms);
            if !due || (!force && cooling(&self.side_path(&name), now_ms)) {
                continue;
            }
            if run_over {
                if self.goes_by_itself(&side, now_ms) {
                    not_started += 1;
                } else {
                    not_tried += 1;
                }
                continue;
            }
            let Some(_claim) = self.claim(&name) else {
                busy = true;
                continue;
            };
            // Looked at again under the claim: another process may have
            // finished it meanwhile.
            let Some(mut side) = self.read_side(&name) else {
                continue;
            };
            if side.state == State::Local && !force {
                continue;
            }
            if side.needs_user && !user {
                continue;
            }
            // Whether the background drain would send it by itself, as it
            // was before this run (for `not_started` / `not_tried`).
            let by_itself = self.goes_by_itself(&side, now_ms);
            // The colleague confirmed it: from now on it is an ordinary
            // report (a failure below keeps that).
            side.needs_user = false;
            if let Some((until, code)) = &park {
                if side.state == State::Waiting {
                    let later = until.is_some_and(|u| side.next_try_ms < u);
                    if later || side.last_error.as_deref() != Some(code.as_str()) {
                        if let Some(u) = until.filter(|_| later) {
                            side.next_try_ms = u;
                        }
                        side.last_error = Some(code.clone());
                        self.save_after_send(&side, until.unwrap_or(now_ms));
                    }
                }
                continue;
            }
            if self.already_sent(&side.id) {
                self.remove_entry(&name);
                continue;
            }
            let zip = self.zip_path(&name);
            let job = json!({ "id": side.id, "file_name": name, "meta": side.meta });
            match send(&job, &zip) {
                Ok(r) => {
                    // The proof first: the line in the sent log, else the
                    // report stays with the proof in its sidecar.
                    if self.append_sent(&side, &r) {
                        self.remove_entry(&name);
                    } else {
                        self.keep_as_sent(&mut side, &r);
                    }
                    sent += 1;
                    crate::applog::line("INFO", "report sent");
                }
                Err(SendFailure::Retry { code, after_s }) => {
                    let code = code_text(&code);
                    side.attempts = side.attempts.saturating_add(1);
                    let mins = 1u64 << side.attempts.min(20);
                    let mut wait = mins.saturating_mul(60_000).min(MAX_BACKOFF_MS);
                    if let Some(s) = after_s {
                        wait = wait.max(s.saturating_mul(1000));
                    }
                    side.next_try_ms = now_ms.saturating_add(wait);
                    side.state = State::Waiting;
                    side.last_error = Some(code.clone());
                    self.save_after_send(&side, now_ms.saturating_add(wait));
                    crate::applog::line("WARN", &format!("report send failed: {code}"));
                    // No connection, or the relay's limit is used up: the
                    // other reports would fail the same way.
                    if code == "rate_limited" {
                        park = Some((Some(now_ms.saturating_add(wait)), code.clone()));
                    } else if code == "offline" {
                        park = Some((None, code.clone()));
                    }
                    first_error.get_or_insert(code);
                }
                Err(SendFailure::Permanent { code }) => {
                    let code = code_text(&code);
                    side.attempts = side.attempts.saturating_add(1);
                    side.state = State::Failed;
                    side.last_error = Some(code.clone());
                    side.failed_version = Some(env!("CARGO_PKG_VERSION").into());
                    self.save_after_send(&side, u64::MAX);
                    crate::applog::line("WARN", &format!("report send failed: {code}"));
                    first_error.get_or_insert(code);
                }
                Err(SendFailure::NotStarted) => {
                    // Not an attempt: the sidecar stays as it was read, and
                    // the claim goes when `_claim` drops.
                    run_over = true;
                    if by_itself {
                        not_started += 1;
                    } else {
                        not_tried += 1;
                    }
                }
            }
        }
        if force && first_error.is_none() {
            if busy {
                first_error = Some("busy".into());
            } else if unreadable > 0 {
                first_error = Some("unreadable".into());
            }
        }
        let c = self.counts();
        DrainResult {
            sent,
            waiting: c.waiting,
            failed: c.failed,
            held: self.held(),
            unreadable,
            last_error: first_error,
            not_started,
            not_tried,
        }
    }

    /// Whether a non-forced run (the background drain) takes `side` now by
    /// itself: due by its state and time, not held for the colleague, and
    /// not cooling after a state that could not be written.
    fn goes_by_itself(&self, side: &Side, now_ms: u64) -> bool {
        !side.needs_user
            && due_by_itself(side, now_ms)
            && !cooling(&self.side_path(&side.file_name), now_ms)
    }

    /// Writes the sidecar after a send attempt. When that fails the report
    /// would be due again at once, so this process leaves it alone until
    /// `until_ms` (the backoff it should have had).
    fn save_after_send(&self, side: &Side, until_ms: u64) {
        if self.write_side(side).is_err() {
            if let Ok(mut m) = COOLDOWN.lock() {
                if m.len() > 1000 {
                    m.clear();
                }
                m.insert(self.side_path(&side.file_name), until_ms);
            }
            crate::applog::line("WARN", "report state not written");
        }
    }

    /// The `.lock` of `name`, held with the file system's lock for as long
    /// as the claim lives (released by the system when the process ends),
    /// with this process's id in it (ERR-2203).
    fn claim(&self, name: &str) -> Option<Claim> {
        let path = self.lock_path(name);
        for _ in 0..2 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    // Locked before the id is written: a lock with an id
                    // and no holder is one whose process is gone. Another
                    // process only looks at it for a moment, so this waits
                    // at most that long; a file system without locks
                    // answers at once.
                    let locked = f.lock().is_ok();
                    let _ = write!(f, "{}", std::process::id());
                    if !locked && let Ok(mut own) = OWN_CLAIMS.lock() {
                        own.insert(path.clone());
                    }
                    return Some(Claim {
                        path,
                        file: Some(f),
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if lock_is_stale(&path) {
                        let _ = fs::remove_file(&path);
                    } else {
                        return None;
                    }
                }
                Err(_) => return None,
            }
        }
        None
    }

    fn already_sent(&self, id: &str) -> bool {
        self.sent_lines().0.iter().any(|l| l["id"] == id)
    }

    fn remove_entry(&self, name: &str) {
        let zip = self.zip_path(name);
        // A virus scanner on Windows may still hold a fresh file: once more.
        if fs::remove_file(&zip).is_err() {
            std::thread::sleep(Duration::from_millis(200));
            let _ = fs::remove_file(&zip);
        }
        if !zip.exists() {
            let _ = fs::remove_file(self.side_path(name));
        }
    }

    /// Adds the line of a sent report to the sent log; whether the line is
    /// on disk now. A log that exists but cannot be read is left as it is
    /// (writing it would drop its lines): false.
    fn append_sent(&self, side: &Side, r: &Receipt) -> bool {
        let _ = fs::create_dir_all(&self.root);
        // Two processes finishing together must not lose each other's line:
        // read, add, trim and write happen under one lock.
        // A lock that stays (left by a killed process) must not cost the
        // line: after a short wait it is written without it.
        let _lock = self.lock_sent();
        if _lock.is_none() {
            crate::applog::line("WARN", "report sent log busy, written without its lock");
        }
        let Ok((mut lines, _)) = self.try_sent_lines() else {
            crate::applog::line("WARN", "report sent log unreadable, line not written");
            return false;
        };
        if lines.iter().any(|l| l["id"] == side.id) {
            return true;
        }
        lines.push(json!({
            "id": side.id,
            "file_name": side.file_name,
            "sent_ms": now_ms(),
            "size": side.size,
            "issue_url": github_url(r.issue_url.as_deref()),
            "file_id": bugreport::line(&r.file_id, 200),
            "source": bugreport::line(side.meta["source"].as_str().unwrap_or(""), 20),
            "job_id": side.job_id,
            "description": bugreport::line(
                &side.meta["description"].as_str().unwrap_or("").chars().take(200).collect::<String>(),
                200,
            ),
        }));
        let skip = lines.len().saturating_sub(SENT_KEPT);
        let mut text = String::new();
        for l in &lines[skip..] {
            text.push_str(&l.to_string());
            text.push('\n');
        }
        let path = self.sent_path();
        // On Windows the rename over the log fails while another process
        // reads it; a few short retries keep the line.
        let mut written = false;
        for _ in 0..20 {
            if crate::store::write_atomic_bytes(&path, text.as_bytes()).is_ok() {
                written = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !written {
            crate::applog::line("WARN", "report sent log not written");
        }
        written
    }

    /// The relay took `side` but its sent line could not be written: the
    /// report stays queued with the receipt in its sidecar (and in this
    /// process's memory when the sidecar cannot be written either), so it
    /// is listed sent, counted nowhere and never uploaded again.
    fn keep_as_sent(&self, side: &mut Side, r: &Receipt) {
        side.sent = Some(json!({
            "sent_ms": now_ms(),
            "file_id": bugreport::line(&r.file_id, 200),
            "issue_url": github_url(r.issue_url.as_deref()),
        }));
        side.last_error = None;
        if let Ok(mut m) = UNLOGGED.lock() {
            if m.len() > 1000 {
                m.clear();
            }
            m.insert(self.side_path(&side.file_name), r.clone());
        }
        if self.write_side(side).is_err() {
            crate::applog::line("WARN", "report sent, its state not written");
        }
    }

    /// Writes the sent line of a report kept as sent and removes it once
    /// the line is on disk.
    fn log_kept(&self, side: &Side) {
        let path = self.side_path(&side.file_name);
        let receipt = side
            .kept_receipt()
            .or_else(|| UNLOGGED.lock().ok().and_then(|m| m.get(&path).cloned()));
        let Some(r) = receipt else {
            return;
        };
        if self.append_sent(side, &r) {
            self.remove_entry(&side.file_name);
            if let Ok(mut m) = UNLOGGED.lock() {
                m.remove(&path);
            }
        }
    }

    /// The lock around the sent log: its critical section takes
    /// milliseconds, so a lock older than 10 s is taken over and a fresh one
    /// is waited for only half a second.
    fn lock_sent(&self) -> Option<Claim> {
        self.lock_named("sent.lock")
    }

    /// A short lock of the outbox, the file `name` in its folder (see
    /// [`Outbox::lock_sent`]).
    fn lock_named(&self, name: &str) -> Option<Claim> {
        let path = self.root.join(name);
        // A deadline, not a count of tries: a sleep of 5 ms lasts far longer
        // on a loaded macOS runner, and 100 tries took 2 s a report there.
        let deadline = std::time::Instant::now() + Duration::from_millis(500);
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Some(Claim { path, file: None }),
                // Windows answers PermissionDenied while the other process's
                // lock is being deleted (delete pending): that is a busy lock
                // too, not a reason to write without it.
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::PermissionDenied
                    ) =>
                {
                    let meta = fs::symlink_metadata(&path);
                    // A folder or a link where the lock file belongs is
                    // no lock of anyone's: replaced, never followed (as
                    // the job locks do; audit r25 HUNT-2407). A folder
                    // with files in it stays and is waited out.
                    if let Ok(m) = &meta
                        && !m.file_type().is_file()
                    {
                        let gone = if m.is_dir() {
                            fs::remove_dir(&path).is_ok()
                        } else {
                            fs::remove_file(&path).is_ok() || fs::remove_dir(&path).is_ok()
                        };
                        if gone {
                            continue;
                        }
                    }
                    let stale = meta.is_ok_and(|m| {
                        m.file_type().is_file() && m.modified().ok().is_some_and(lock_time_stale)
                    });
                    // A stale lock that cannot be deleted (a read-only
                    // file or folder) must not spin: fall through to the
                    // deadline like a busy lock.
                    if stale && fs::remove_file(&path).is_ok() {
                        continue;
                    }
                    if std::time::Instant::now() >= deadline {
                        return None;
                    } else {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
                Err(_) => return None,
            }
        }
    }
}

/// Whether a short outbox lock written at `t` is stale: older than 10 s,
/// or dated more than 2 s in the future (the clock was set back after a
/// crash left it; such a lock would otherwise never age, audit r25
/// HUNT-2407).
fn lock_time_stale(t: SystemTime) -> bool {
    match SystemTime::now().duration_since(t) {
        Ok(age) => age > Duration::from_secs(10),
        Err(ahead) => ahead.duration() > Duration::from_secs(2),
    }
}

/// Reports whose state could not be written after a send attempt, and the
/// time before which this process does not try them again.
static COOLDOWN: std::sync::Mutex<std::collections::BTreeMap<PathBuf, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Reports (by sidecar path) the relay took in this process whose sent line
/// and sidecar could not be written: never uploaded again by this process,
/// listed sent, and logged by a later pass (ARCH-001 of review fix79).
static UNLOGGED: std::sync::Mutex<std::collections::BTreeMap<PathBuf, Receipt>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn cooling(side_path: &Path, now_ms: u64) -> bool {
    COOLDOWN
        .lock()
        .map(|m| m.get(side_path).is_some_and(|until| *until > now_ms))
        .unwrap_or(false)
}

/// Whether a report is due without Send now: a `local` one never (it goes
/// only on an explicit Send now), a `failed` one only when a key refused by
/// another version of the app is tried once more by itself (the key was
/// rotated, the app updated since; ARCH-2104), a waiting one when its time
/// has come (a time further ahead than the longest backoff is a clock that
/// jumped or a damaged file: due).
fn due_by_itself(side: &Side, now_ms: u64) -> bool {
    match side.state {
        State::Local => false,
        State::Failed => retried_after_update(side),
        State::Waiting => {
            side.next_try_ms <= now_ms || side.next_try_ms > now_ms.saturating_add(MAX_PARKED_MS)
        }
    }
}

/// A `bad_key` refusal recorded by another version of the app (or by one
/// that did not record its version): after a key rotation the updated app
/// sends it once by itself, and a second refusal records this version.
fn retried_after_update(side: &Side) -> bool {
    side.last_error.as_deref() == Some("bad_key")
        && side.failed_version.as_deref() != Some(env!("CARGO_PKG_VERSION"))
}

/// The parts a report holds, from the `included` its sidecar carries; the
/// customer only with the job.
fn included_parts(meta: &Value) -> Vec<String> {
    let inc = &meta["included"];
    let on = |k: &str| inc[k].as_bool() == Some(true);
    ["job", "customer", "files", "history", "snapshot", "log"]
        .into_iter()
        .filter(|k| on(k) && (*k != "customer" || on("job")))
        .map(str::to_string)
        .collect()
}

fn outbox_full() -> FileError {
    FileError::new(
        "outbox_full",
        "too many reports are waiting to be sent; send or discard some first",
    )
}

/// Holds the `.lock` of an entry until dropped.
struct Claim {
    path: PathBuf,
    /// The open lock file of a report's claim, holding the file system's
    /// lock; closed only after the file is removed (the field drops after
    /// `drop`), so no other process can take the name in between.
    file: Option<fs::File>,
}

impl Drop for Claim {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        if self.file.is_some()
            && let Ok(mut own) = OWN_CLAIMS.lock()
        {
            own.remove(&self.path);
        }
    }
}

/// Claims of this process on a file system without locks: there only the
/// process id in a lock tells a claim left by an earlier run of this
/// process (the same id again) from a live one.
static OWN_CLAIMS: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// The refusal of an AI's report while [`MAX_HELD`] wait for the user:
/// what the user can do with them in this build (audit r24 UX-2308: a
/// build without sending has no Send).
fn held_full(local_only: bool) -> FileError {
    let what = if local_only {
        "ask them to save them as files or discard them"
    } else {
        "ask them to send or discard them"
    };
    FileError::new(
        "outbox_full",
        format!("{MAX_HELD} reports already wait for the user; {what} in Tectora's report list"),
    )
}

/// Whether the report lock at `path` may be taken over (or is gone). A lock
/// whose file-system lock nobody holds and that names a process was left by
/// a process that ended (an app quit while sending, ERR-2203): stale at
/// once. One held by a live process never is. A lock that names no process
/// (older versions, a file system without locks for another process) is
/// stale after STALE_LOCK.
fn lock_is_stale(path: &Path) -> bool {
    use std::io::Read;
    let Ok(m) = fs::symlink_metadata(path) else {
        return true;
    };
    let old = || {
        m.modified()
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > STALE_LOCK)
    };
    if !m.is_file() {
        return old();
    }
    let Ok(f) = fs::File::open(path) else {
        return old();
    };
    let pid = || {
        let mut s = String::new();
        (&f).take(20)
            .read_to_string(&mut s)
            .ok()
            .and_then(|_| s.trim().parse::<u32>().ok())
    };
    match f.try_lock() {
        Err(fs::TryLockError::WouldBlock) => false,
        Ok(()) => pid().is_some() || old(),
        Err(fs::TryLockError::Error(_)) => {
            let own = pid() == Some(std::process::id())
                && OWN_CLAIMS.lock().is_ok_and(|c| !c.contains(path));
            own || old()
        }
    }
}

#[cfg(all(test, unix))]
mod lock_tests {
    use super::*;

    /// A stale `sent.lock` that cannot be deleted (here a directory, which
    /// `remove_file` refuses even for root) must give up at the deadline,
    /// not spin forever (ERR-001 of review 2026-11-30).
    #[test]
    fn a_stale_lock_that_cannot_be_deleted_gives_up_at_the_deadline() {
        let root =
            std::env::temp_dir().join(format!("tectora-outbox-stale-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let lock = root.join("sent.lock");
        fs::create_dir_all(lock.join("keep")).unwrap();
        let old = SystemTime::now() - Duration::from_secs(60);
        fs::File::open(&lock).unwrap().set_modified(old).unwrap();
        let outbox = Outbox::at(&root);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let got = outbox.lock_sent().is_some();
            let _ = tx.send(got);
        });
        let got = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("lock_sent spun on a stale lock it could not delete");
        assert!(!got, "a lock that cannot be taken is not claimed");
        let _ = fs::remove_dir_all(&root);
    }
}
