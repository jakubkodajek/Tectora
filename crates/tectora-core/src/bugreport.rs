//! Bug reports: one ZIP with everything a developer (or an AI client) needs
//! to reproduce a problem. The ZIP is written by [`create`]; `outbox` queues
//! it and the relay client sends it, or the user saves it as a file.
//!
//! ```text
//! manifest.json               format, versions, entry list with sizes, what was left out
//! report.json                 description, versions, system, UI state, calculation, steps
//! job/project.tectora         the job file (customer and address blanked on request)
//! job/editor-project.tectora  the editor's copy, only when it differs from the file
//! job/history.jsonl           the newest change-log lines
//! job/preview.svg             the core's plan preview, when the job calculates
//! job/files/<name>            attached drawings
//! snapshot/plan.svg           the plan as the user sees it
//! snapshot/model.png          the 3D view
//! logs/app.log, logs/mcp.log  the end of each log
//! ```
//!
//! Everything from the UI and from MCP is untrusted: it is size-checked,
//! cleaned and picked field by field here.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;

use crate::bundle::{MAX_ENTRY, MAX_FILES, MAX_FILES_TOTAL, MAX_TEXT_ENTRY};
use crate::model::Project;
use crate::settings::Settings;
use crate::store::{FileError, Store, now_ms};

pub const FORMAT: &str = "tectora-bug-report";
pub const FORMAT_VERSION: u32 = 1;
const PREFIX: &str = "tectora-report-";
const EXT: &str = "zip";

/// Longest description, characters. Longer is refused.
pub const MAX_DESCRIPTION: usize = 5000;
pub const MAX_ACTIONS: usize = 50;
pub const MAX_NOTICES: usize = 30;
const MAX_STRING: usize = 300;
const MAX_DETAIL: usize = 2000;
const MAX_PLAN_SVG: usize = 4 * 1024 * 1024;
const MAX_MODEL_PNG: usize = 8 * 1024 * 1024;
const MAX_LOG_BYTES: u64 = 256 * 1024;
const MAX_LOG_LINES: usize = 400;
/// Largest report file `read` opens, bytes.
pub const MAX_REPORT_FILE: u64 = MAX_FILES_TOTAL + 4 * MAX_TEXT_ENTRY;
/// Largest `manifest.json` or `report.json` `read` takes from a report.
const MAX_JSON_ENTRY: u64 = 2 * 1024 * 1024;
/// How many files of a reports folder `list` looks at.
const MAX_LISTED_FILES: usize = 500;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    App,
    Mcp,
}

impl Source {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Source::App => "app",
            Source::Mcp => "mcp",
        }
    }
}

/// What the report contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Include {
    /// The open job (file, preview, calculation); the whole `job/` folder.
    pub job: bool,
    /// Customer name and address; off blanks them everywhere.
    pub customer: bool,
    /// Attached drawings.
    pub files: bool,
    pub history: bool,
    /// The plan and 3D pictures.
    pub snapshot: bool,
    /// The technical log.
    pub log: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    pub description: String,
    pub job_id: Option<String>,
    pub include: Include,
    pub source: Source,
    /// Who wrote it: `user` for the app, the client's name over MCP.
    pub reporter: String,
    /// The user's local time `YYYYMMDD-HHMMSS` for the file name; UTC when
    /// absent or not of that shape.
    #[serde(default)]
    pub local_stamp: Option<String>,
    /// UI state, recent steps and notices; only known fields are copied.
    #[serde(default)]
    pub client: Value,
    /// The editor's job when it differs from the file (unsaved edits).
    #[serde(default)]
    pub editor_project: Option<String>,
    #[serde(default)]
    pub plan_svg: Option<String>,
    #[serde(default)]
    pub model_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub enum Dest {
    /// An existing folder; the file gets the report name.
    Folder(PathBuf),
    /// Exactly this file, a plain `*.zip` name.
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub size: u64,
}

/// A part of the report that was asked for and is not in it, with why.
/// `part`: `files`, `history`, `log`, `plan`, `model`, `preview`,
/// `editor_project` or `job`; `reason`: one of [`REASONS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    pub part: String,
    pub reason: String,
}

impl LeftOut {
    fn new(part: &str, reason: &str) -> Self {
        Self {
            part: part.into(),
            reason: reason.into(),
        }
    }
}

/// The reason codes of [`LeftOut`]; the UI has a text for each.
pub const REASONS: [&str; 9] = [
    "too_large",
    "too_many",
    "unreadable",
    "unavailable",
    "invalid",
    "failed",
    "timeout",
    "too_many_nodes",
    "no_webgl",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub app_version: String,
    pub engine_version: String,
    pub created_ms: u64,
    pub source: String,
    pub entries: Vec<Entry>,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone)]
pub struct Created {
    pub path: PathBuf,
    pub file_name: String,
    pub size: u64,
    pub manifest: Manifest,
}

/// A listing of a reports folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listing {
    pub reports: Vec<ReportInfo>,
    /// Files named like a report that could not be read as one.
    pub skipped: usize,
}

/// One report in a folder, for listings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReportInfo {
    pub file_name: String,
    pub size: u64,
    pub created_ms: u64,
    pub source: String,
    pub job_id: Option<String>,
    /// The first characters of the description.
    pub description: String,
}

/// `tectora-report-<stamp>-<slug>.zip`, plain ASCII: the slug of the job
/// name (at most 40 characters), `app` without a job.
pub fn file_name(job_name: Option<&str>, stamp: &str) -> String {
    let slug = match job_name {
        Some(n) => {
            let s: String = crate::store::slug(n).chars().take(40).collect();
            let s = s.trim_matches('-').to_string();
            if s.is_empty() { "app".into() } else { s }
        }
        None => "app".into(),
    };
    // A stamp that is not `YYYYMMDD-HHMMSS` is replaced by the UTC time:
    // the name stays plain ASCII whatever a caller passes.
    let now;
    let stamp = if stamp_ok(stamp) {
        stamp
    } else {
        now = utc_stamp(now_ms());
        &now
    };
    format!("{PREFIX}{stamp}-{slug}.{EXT}")
}

/// Whether `name` is the name of a report file (not that it is one).
pub fn is_report_name(name: &str) -> bool {
    name.starts_with(PREFIX)
        && name.len() > PREFIX.len() + EXT.len() + 1
        && name.to_ascii_lowercase().ends_with(".zip")
        && crate::store::valid_file_name(name)
}

fn stamp_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 15
        && b[8] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 8 || c.is_ascii_digit())
}

fn utc_stamp(ms: u64) -> String {
    let (y, mo, d, h, mi, s) = crate::applog::utc_parts(ms);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

fn local_text(stamp: &str) -> String {
    format!(
        "{}-{}-{} {}:{}:{}",
        &stamp[0..4],
        &stamp[4..6],
        &stamp[6..8],
        &stamp[9..11],
        &stamp[11..13],
        &stamp[13..15]
    )
}

// ------------------------------------------------------------ cleaning

fn bad_char(c: char) -> bool {
    c.is_control() || crate::store::is_invisible(c) || matches!(c, '\u{2028}' | '\u{2029}')
}

/// Plain text: control, invisible and bidi characters removed (a line break
/// kept when `multiline`), cut to `max` characters.
pub(crate) fn text(s: &str, max: usize, multiline: bool) -> String {
    let kept: String = s
        .chars()
        .filter(|&c| (multiline && c == '\n') || !bad_char(c))
        .collect();
    crate::edit::capped(&kept, max)
}

/// One line of plain text: a line break or tab, with the spaces around it,
/// becomes one space (a description's start reads "…roof. Line 1", not
/// "…roof.Line 1"; audit r25 UI-2405), then [`text`] without line breaks.
pub fn line(s: &str, max: usize) -> String {
    let is_break = |c: char| matches!(c, '\n' | '\r' | '\t');
    let mut spaced = String::with_capacity(s.len());
    let mut run = String::new();
    for c in s.chars().chain(std::iter::once('x')) {
        if c == ' ' || is_break(c) {
            run.push(c);
            continue;
        }
        if run.chars().any(is_break) {
            spaced.push(' ');
        } else {
            spaced.push_str(&run);
        }
        run.clear();
        spaced.push(c);
    }
    spaced.pop();
    text(&spaced, max, false)
}

fn string_field(v: &Value, key: &str, max: usize) -> Value {
    match v.get(key) {
        Some(Value::String(s)) => json!(line(s, max)),
        _ => Value::Null,
    }
}

fn number_field(v: &Value, key: &str) -> Value {
    match v.get(key) {
        Some(Value::Number(n)) => match n.as_u64() {
            Some(u) => json!(u),
            None => json!(0),
        },
        _ => json!(0),
    }
}

fn bool_field(v: &Value, key: &str) -> Value {
    json!(v.get(key).and_then(Value::as_bool).unwrap_or(false))
}

fn pick_ui(client: &Value) -> Value {
    let Some(ui) = client.get("ui").filter(|u| u.is_object()) else {
        return Value::Null;
    };
    let window = match ui.get("window").and_then(Value::as_array) {
        Some(w) if w.len() == 2 => {
            json!(
                w.iter()
                    .map(|n| n.as_u64().unwrap_or(0))
                    .collect::<Vec<_>>()
            )
        }
        _ => Value::Null,
    };
    json!({
        "locale": string_field(ui, "locale", 20),
        "theme": string_field(ui, "theme", 20),
        "screen": string_field(ui, "screen", 40),
        "layout": string_field(ui, "layout", 40),
        "window": window,
        "webgl": bool_field(ui, "webgl"),
    })
}

/// The newest `max` objects of the array `client[key]`, each reduced to the
/// fields `pick` makes.
fn pick_list(client: &Value, key: &str, max: usize, pick: impl Fn(&Value) -> Value) -> Vec<Value> {
    let Some(list) = client.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };
    let items: Vec<&Value> = list.iter().filter(|v| v.is_object()).collect();
    let skip = items.len().saturating_sub(max);
    items[skip..].iter().map(|v| pick(v)).collect()
}

fn pick_action(a: &Value) -> Value {
    json!({
        "ts_ms": number_field(a, "ts_ms"),
        "kind": string_field(a, "kind", MAX_STRING),
        "name": string_field(a, "name", MAX_STRING),
        "ok": bool_field(a, "ok"),
        "code": string_field(a, "code", MAX_STRING),
        "ms": number_field(a, "ms"),
    })
}

fn pick_notice(n: &Value) -> Value {
    json!({
        "ts_ms": number_field(n, "ts_ms"),
        "kind": string_field(n, "kind", MAX_STRING),
        "code": string_field(n, "code", MAX_STRING),
        "title": string_field(n, "title", MAX_STRING),
        "detail": string_field(n, "detail", MAX_DETAIL),
    })
}

// ------------------------------------------------------------ redaction

/// Replaces local paths in the texts of a report: the library, the folder
/// the report is written to and the home folder. They name the user and
/// their customers' folders and are of no use to a developer.
struct Redact(Vec<(String, &'static str)>);

impl Redact {
    fn new(store: &Store, reports: &Path) -> Self {
        let mut v: Vec<(String, &'static str)> = vec![
            (store.dir.display().to_string(), "<library>"),
            (reports.display().to_string(), "<reports>"),
        ];
        if let Some(h) = dirs::home_dir() {
            v.push((h.display().to_string(), "<home>"));
        }
        v.retain(|(p, _)| p.len() > 3);
        Self(v)
    }

    fn text(&self, s: &str) -> String {
        let mut out = s.to_string();
        for (path, name) in &self.0 {
            if out.contains(path.as_str()) {
                out = out.replace(path.as_str(), name);
            }
        }
        out
    }

    fn value(&self, v: &mut Value) {
        match v {
            Value::String(s) => *s = self.text(s),
            Value::Array(a) => a.iter_mut().for_each(|x| self.value(x)),
            Value::Object(o) => o.values_mut().for_each(|x| self.value(x)),
            _ => {}
        }
    }
}

// ------------------------------------------------------------ the plan picture

/// The plan SVG without what makes a picture more than a picture: scripts,
/// style and foreign-object elements, `on*` handlers and links that leave
/// the file (`http:`, `https:`, `javascript:`, `data:`, `//`).
fn sanitize_svg(svg: &str) -> String {
    let lower = svg.to_ascii_lowercase();
    let b = svg.as_bytes();
    let mut out = String::with_capacity(svg.len());
    let mut i = 0;
    // Name of an element whose content is dropped until its closing tag.
    let mut skipping: Option<&'static str> = None;
    while i < b.len() {
        if b[i] != b'<' {
            let next = svg[i..].find('<').map_or(b.len(), |n| i + n);
            if skipping.is_none() {
                out.push_str(&svg[i..next]);
            }
            i = next;
            continue;
        }
        // Comments, CDATA, declarations: copied as they are (not when skipping).
        let rest = &svg[i..];
        let end = if rest.starts_with("<!--") {
            rest.find("-->").map(|n| n + 3)
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>").map(|n| n + 3)
        } else {
            tag_end(rest)
        }
        .map_or(b.len(), |n| i + n);
        let tag = &svg[i..end];
        let tag_lower = &lower[i..end];
        i = end;
        if let Some(name) = skipping {
            if tag_lower.starts_with(&format!("</{name}")) {
                skipping = None;
            }
            continue;
        }
        if tag.starts_with("<!") || tag.starts_with("<?") {
            if !tag.starts_with("<![CDATA[") {
                out.push_str(tag);
            }
            continue;
        }
        let name_end = tag_lower[1..]
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .map_or(tag.len(), |n| n + 1);
        let name = tag_lower[1..name_end].trim_start_matches('/');
        if let Some(bad) = ["script", "style", "foreignobject"]
            .into_iter()
            .find(|b| *b == name)
        {
            if !tag_lower.starts_with("</") && !tag_lower.ends_with("/>") {
                skipping = Some(bad);
            }
            continue;
        }
        if tag.starts_with("</") {
            out.push_str(tag);
        } else {
            out.push_str(&clean_tag(tag, name_end));
        }
    }
    out
}

/// The end (exclusive) of the tag at the start of `s`, quotes respected.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

fn clean_tag(tag: &str, name_end: usize) -> String {
    let mut out = String::from(&tag[..name_end]);
    let body = tag[name_end..].trim_end_matches('>');
    let (body, close) = match body.strip_suffix('/') {
        Some(b) => (b, "/>"),
        None => (body, ">"),
    };
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        let name: String = chars[start..i].iter().collect();
        let mut value = String::new();
        let mut has_value = false;
        let mut j = i;
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        if j < chars.len() && chars[j] == '=' {
            has_value = true;
            j += 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '"' || chars[j] == '\'') {
                let q = chars[j];
                j += 1;
                while j < chars.len() && chars[j] != q {
                    value.push(chars[j]);
                    j += 1;
                }
                j += 1;
            } else {
                while j < chars.len() && !chars[j].is_whitespace() {
                    value.push(chars[j]);
                    j += 1;
                }
            }
            i = j;
        }
        if name.is_empty() {
            i = i.max(start + 1);
            continue;
        }
        let n = name.to_ascii_lowercase();
        let v = value.trim().to_ascii_lowercase();
        let external = v.starts_with("http:")
            || v.starts_with("https:")
            || v.starts_with("javascript:")
            || v.starts_with("data:")
            || v.starts_with("//");
        let drop = n.starts_with("on")
            || (n == "href" || n.ends_with(":href")) && external
            || (n == "style"
                || n == "fill"
                || n == "stroke"
                || n == "filter"
                || n == "mask"
                || n == "clip-path")
                && v.contains("url(")
                && (v.contains("http") || v.contains("javascript") || v.contains("//"));
        if drop {
            continue;
        }
        out.push(' ');
        out.push_str(&name);
        if has_value {
            out.push_str("=\"");
            out.push_str(&value.replace('"', "&quot;"));
            out.push('"');
        }
    }
    out.push_str(close);
    out
}

// ------------------------------------------------------------ the job

fn blank_customer(p: &mut Project) {
    p.job.customer.clear();
    p.job.address.clear();
}

/// The customer's names and addresses a report without customer data must
/// not carry in its free texts (round 22, ARCH-2103): every customer and
/// address the job and its change log name, each trimmed and at least 3
/// characters long, replaced case-insensitively by `<customer>` /
/// `<address>`. Free text that names the customer in other words stays: the
/// dialog's and the tool's hints say so.
#[derive(Default)]
struct Scrub(Vec<(String, &'static str)>, std::cell::Cell<u64>);

/// Shortest customer or address text that is replaced in free text.
const MIN_SCRUB_CHARS: usize = 3;

/// Most text bytes one report's scrub looks through, summed over every
/// customer and address it replaces (review 2026-11-30 ARCH-001): a received
/// job can bring 1M-character notes and a change log naming hundreds of
/// customers. A free text the budget no longer covers is left out
/// ([`SCRUB_LEFT_OUT`]) instead of being sent unscrubbed or holding the
/// app and the MCP server for minutes.
const SCRUB_WORK_MAX: u64 = 256 * 1024 * 1024;

/// What stands in for a free text the scrub budget no longer covers.
const SCRUB_LEFT_OUT: &str = "<left out: too long to scrub>";

impl Scrub {
    fn add(&mut self, customer: &str, address: &str) {
        for (s, name) in [(customer, "<customer>"), (address, "<address>")] {
            let s = s.trim();
            if s.chars().count() < MIN_SCRUB_CHARS {
                continue;
            }
            let lower: String = s.chars().flat_map(char::to_lowercase).collect();
            if !self.0.iter().any(|(n, _)| *n == lower) {
                self.0.push((lower, name));
            }
        }
        // The longer first: an address may contain the customer's name.
        self.0.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
    }

    fn add_project(&mut self, p: &Project) {
        self.add(&p.job.customer, &p.job.address);
    }

    /// Every customer and address the versions in a change log name.
    fn add_history(&mut self, bytes: &[u8]) {
        for l in bytes.split(|&b| b == b'\n') {
            if let Ok(e) = serde_json::from_slice::<crate::store::ActivityEntry>(l) {
                for p in [&e.before, &e.after].into_iter().flatten() {
                    self.add_project(p);
                }
            }
        }
    }

    /// `s` with every customer and address replaced; each replacement is
    /// one linear pass, counted against [`SCRUB_WORK_MAX`].
    fn text(&self, s: &str) -> String {
        let mut out = s.to_string();
        for (needle, name) in &self.0 {
            let spent = self.1.get().saturating_add(out.len() as u64);
            if spent > SCRUB_WORK_MAX {
                return SCRUB_LEFT_OUT.to_string();
            }
            self.1.set(spent);
            out = replace_ci(&out, needle, name);
        }
        out
    }

    /// [`Scrub::text`] over every string of `v`.
    fn value(&self, v: &mut Value) {
        if self.0.is_empty() {
            return;
        }
        match v {
            Value::String(s) => *s = self.text(s),
            Value::Array(a) => a.iter_mut().for_each(|x| self.value(x)),
            Value::Object(o) => o.values_mut().for_each(|x| self.value(x)),
            _ => {}
        }
    }

    /// The text bytes the scrub has looked through so far.
    #[cfg(test)]
    fn work(&self) -> u64 {
        self.1.get()
    }

    /// The customer fields blanked, and the job name and notes scrubbed.
    fn project(&self, p: &mut Project) {
        blank_customer(p);
        p.name = self.text(&p.name);
        p.notes = self.text(&p.notes);
        // What the builder read from the drawings carries texts as well.
        if let Some(e) = &mut p.evidence {
            for s in &mut e.sheets {
                s.file = self.text(&s.file);
                s.title = self.text(&s.title);
            }
            for r in &mut e.readings {
                r.text = self.text(&r.text);
                r.note = self.text(&r.note);
            }
        }
    }
}

/// `hay` with every case-insensitive occurrence of `needle` (lower case)
/// replaced by `with`, leftmost first. The text is folded to lower case once
/// and searched with `str::find` (linear); a match counts only where it
/// starts and ends on whole characters of `hay`, so no character whose lower
/// case has another length is split.
fn replace_ci(hay: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return hay.to_string();
    }
    // `at[f]`: the byte of `hay` where folded byte `f` begins a character,
    // or `usize::MAX` inside one.
    let mut folded = String::with_capacity(hay.len());
    let mut at = Vec::with_capacity(hay.len() + 1);
    for (i, c) in hay.char_indices() {
        let from = folded.len();
        folded.extend(c.to_lowercase());
        at.push(i);
        at.resize(folded.len(), usize::MAX);
        debug_assert!(folded.len() > from);
    }
    at.push(hay.len());
    let mut out = String::with_capacity(hay.len());
    let mut copied = 0; // bytes of `hay` already in `out`
    let mut from = 0; // folded byte to search from
    while let Some(k) = folded[from..].find(needle).map(|k| k + from) {
        let end = k + needle.len();
        if at[k] != usize::MAX && at[end] != usize::MAX {
            out.push_str(&hay[copied..at[k]]);
            out.push_str(with);
            copied = at[end];
            from = end;
        } else {
            // Not on whole characters: go on from the next folded char.
            from = k + folded[k..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out.push_str(&hay[copied..]);
    out
}

/// The change log as it goes into a report: local paths replaced in every
/// string (HUNT-2103) and, without customer data (`scrub`), the customer
/// fields of every version blanked, the names and addresses taken out of
/// the summaries, reasons, job names and notes, and `changes` worked out
/// again. Lines that do not read are left out.
fn clean_history(bytes: &[u8], scrub: Option<&Scrub>, redact: &Redact) -> Vec<u8> {
    let mut out = Vec::new();
    for l in bytes.split(|&b| b == b'\n') {
        let mut v = match scrub {
            Some(scrub) => {
                let Ok(mut e) = serde_json::from_slice::<crate::store::ActivityEntry>(l) else {
                    continue;
                };
                for p in [&mut e.before, &mut e.after].into_iter().flatten() {
                    scrub.project(p);
                }
                e.summary = scrub.text(&e.summary);
                e.reason = e.reason.as_deref().map(|r| scrub.text(r));
                e.changes = match (&e.before, &e.after) {
                    (Some(b), Some(a)) => crate::diff::diff(b, a),
                    _ => Vec::new(),
                };
                match serde_json::to_value(&e) {
                    Ok(v) => v,
                    Err(_) => continue,
                }
            }
            None => match serde_json::from_slice::<Value>(l) {
                Ok(v) if v.is_object() => v,
                _ => continue,
            },
        };
        redact.value(&mut v);
        if let Ok(mut s) = serde_json::to_vec(&v) {
            s.push(b'\n');
            out.extend_from_slice(&s);
        }
    }
    out
}

/// The name a drawing is listed under: its own, or `file-<n>.<ext>` when the
/// customer is left out and the file itself is not in the report (its name
/// often names the customer, ARCH-2103).
fn listed_name(name: &str, n: usize, hide: bool) -> String {
    if !hide {
        return line(name, MAX_STRING);
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(str::to_ascii_lowercase);
    match ext {
        Some(e) => format!("file-{}.{e}", n + 1),
        None => format!("file-{}", n + 1),
    }
}

enum Body {
    Bytes(Vec<u8>),
    File(PathBuf),
}

struct Item {
    name: String,
    size: u64,
    body: Body,
}

struct Gathered {
    items: Vec<Item>,
    left_out: Vec<LeftOut>,
    job: Value,
    calculation: Value,
    job_name: Option<String>,
    /// Parts of the job asked for and not packed.
    missing: Vec<&'static str>,
    /// Without customer data: every customer and address the job, its
    /// change log and the editor's copy name, for the other free texts of
    /// the report too (the app's notices and steps, ARCH-2202).
    scrub: Option<Scrub>,
}

/// `<code>: <detail>`, never with an empty detail.
fn error_text(code: &str, detail: &str) -> String {
    let detail = if detail.trim().is_empty() {
        "no further detail"
    } else {
        detail
    };
    line(&format!("{code}: {detail}"), MAX_STRING)
}

fn store_error_text(e: &crate::store::StoreError) -> (String, String) {
    let detail = match e.detail() {
        Some(d) if !d.trim().is_empty() => d.to_string(),
        _ => e.to_string(),
    };
    (e.code().to_string(), detail)
}

fn failed_calculation(code: &str, detail: &str) -> Value {
    json!({
        "ok": false,
        "error": { "code": line(code, 60), "detail": line(if detail.trim().is_empty() { "no further detail" } else { detail }, MAX_STRING) },
        "problems": [], "warnings": [], "notices": [],
    })
}

fn calculation_of(project: &Project) -> Value {
    match crate::commands::calc(project) {
        Err(e) => failed_calculation(e.code, &e.detail),
        Ok(v) => {
            let mut error = Value::Null;
            let mut warnings = Vec::new();
            if let Some(parts) = v["parts"].as_array() {
                for (i, part) in parts.iter().enumerate() {
                    let g = &part["geometry"];
                    if error.is_null()
                        && let Some(e) = g.get("error").filter(|e| e.is_object())
                    {
                        error = json!({
                            "code": string_field(e, "kind", 60),
                            "detail": string_field(e, "code", 60),
                            "part": i,
                        });
                    }
                    for w in g["warnings"].as_array().into_iter().flatten().take(50) {
                        warnings.push(json!({ "code": string_field(w, "kind", 60), "part": i }));
                    }
                }
            }
            // Warnings that belong to no building.
            for w in v["warnings"].as_array().into_iter().flatten().take(50) {
                warnings.push(json!({ "code": string_field(w, "kind", 60), "part": null }));
            }
            let problems: Vec<Value> = v["problems"]
                .as_array()
                .into_iter()
                .flatten()
                .take(50)
                .map(|p| json!(line(&p.to_string(), MAX_STRING)))
                .collect();
            json!({
                "ok": error.is_null(),
                "error": error,
                "problems": problems,
                "warnings": warnings.into_iter().take(100).collect::<Vec<_>>(),
                "notices": [],
            })
        }
    }
}

fn gather(store: &Store, req: &Request, forced: &[&str], redact: &Redact) -> Gathered {
    let mut inc = req.include;
    let force_files = inc.files && forced.contains(&"files");
    let force_history = inc.history && forced.contains(&"history");
    if force_files {
        inc.files = false;
    }
    if force_history {
        inc.history = false;
    }
    let mut g = Gathered {
        items: Vec::new(),
        left_out: Vec::new(),
        job: Value::Null,
        calculation: Value::Null,
        job_name: None,
        missing: Vec::new(),
        scrub: None,
    };
    let (Some(id), true) = (req.job_id.as_deref(), inc.job) else {
        return g;
    };
    let mut job = json!({
        "id": line(id, 100), "name": null, "status": null, "schema_version": null,
        "load_error": null, "anonymized": !inc.customer, "pending_review": false,
        "attachments": [],
    });
    let put = |items: &mut Vec<Item>, name: &str, bytes: Vec<u8>| {
        items.push(Item {
            name: name.into(),
            size: bytes.len() as u64,
            body: Body::Bytes(bytes),
        });
    };
    let loaded = store.load(id);
    let file = store
        .path(id)
        .ok()
        .and_then(|p| crate::store::read_regular(&p, crate::store::MAX_JOB_FILE).ok());
    // Without customer data: every customer and address the job and its
    // change log name, to take out of the free texts too.
    let history = if inc.history || force_history {
        store
            .activity_path(id)
            .ok()
            .map(|path| crate::store::read_newest_lines(&path, MAX_TEXT_ENTRY))
    } else {
        None
    };
    // The editor's copy, read once: only when it differs from the file is
    // it packed, but its customer is scrubbed everywhere (TEST-2203 SC6).
    let editor = req.editor_project.as_deref().map(|t| {
        if t.len() as u64 > MAX_TEXT_ENTRY {
            Err(true)
        } else {
            Project::from_json(t).map_err(|_| false)
        }
    });
    let mut scrub = Scrub::default();
    if !inc.customer {
        if let Ok(p) = &loaded {
            scrub.add_project(p);
        }
        if let Some(Ok(h)) = &history {
            scrub.add_history(crate::bundle::newest_lines(h, MAX_TEXT_ENTRY as usize));
        }
        if let Some(Ok(ed)) = &editor {
            scrub.add_project(ed);
        }
    }
    let scrubbed = |s: &str| {
        if inc.customer {
            s.to_string()
        } else {
            scrub.text(s)
        }
    };
    match &loaded {
        Err(e) => {
            let (code, detail) = store_error_text(e);
            job["load_error"] = json!(error_text(&code, &detail));
            g.calculation = failed_calculation(&code, &detail);
            // The raw file is kept for a developer unless it may hold the
            // customer and cannot be blanked.
            match file {
                Some(raw) if inc.customer => put(&mut g.items, "job/project.tectora", raw),
                Some(_) => g.left_out.push(LeftOut::new("job", "unreadable")),
                // No file at all (an id with no job): said, not hidden
                // behind the load error (HUNT-2104).
                None => g.left_out.push(LeftOut::new("job", "unavailable")),
            }
        }
        Ok(project) => {
            let name = scrubbed(&project.name);
            job["name"] = json!(line(&name, MAX_STRING));
            g.job_name = Some(name);
            job["status"] = serde_json::to_value(project.job.status).unwrap_or(Value::Null);
            job["schema_version"] = json!(project.schema_version);
            job["pending_review"] = json!(store.pending_review(id).is_some());
            let bytes = if inc.customer {
                file.or_else(|| project.to_json().ok().map(String::into_bytes))
            } else {
                let mut p = project.clone();
                scrub.project(&mut p);
                p.to_json().ok().map(String::into_bytes)
            };
            match bytes {
                Some(b) => put(&mut g.items, "job/project.tectora", b),
                None => g.left_out.push(LeftOut::new("job", "failed")),
            }
            // The editor's copy, only when it differs.
            if let (Some(t), Some(read)) = (req.editor_project.as_deref(), &editor) {
                match read {
                    Err(true) => g.left_out.push(LeftOut::new("editor_project", "too_large")),
                    Ok(ed) if ed == project => {}
                    Ok(ed) => {
                        let mut ed = ed.clone();
                        if !inc.customer {
                            scrub.project(&mut ed);
                        }
                        match ed.to_json() {
                            Ok(s) => {
                                put(&mut g.items, "job/editor-project.tectora", s.into_bytes())
                            }
                            Err(_) => g.left_out.push(LeftOut::new("editor_project", "failed")),
                        }
                    }
                    Err(false) if inc.customer => {
                        put(
                            &mut g.items,
                            "job/editor-project.tectora",
                            t.as_bytes().to_vec(),
                        );
                    }
                    Err(false) => g
                        .left_out
                        .push(LeftOut::new("editor_project", "unreadable")),
                }
            }
            match project.check_limits() {
                Err(e) => {
                    job["load_error"] = json!(error_text("out_of_range", &e));
                    g.calculation = failed_calculation("out_of_range", &e);
                }
                Ok(()) => {
                    g.calculation = calculation_of(project);
                    match crate::work::calculate(|| crate::bundle::preview_svg(project)) {
                        Ok(svg) => put(&mut g.items, "job/preview.svg", svg.into_bytes()),
                        Err(_) => g.left_out.push(LeftOut::new("preview", "failed")),
                    }
                }
            }
        }
    }
    if let Some(read) = history {
        match read {
            Ok(history) => {
                let newest = crate::bundle::newest_lines(&history, MAX_TEXT_ENTRY as usize);
                let out = clean_history(newest, (!inc.customer).then_some(&scrub), redact);
                if force_history {
                    // Dropped to fit the upload cap: said only when there
                    // was a history to drop.
                    if !out.is_empty() {
                        g.left_out.push(LeftOut::new("history", "too_large"));
                        g.missing.push("history");
                    }
                } else if !out.is_empty() {
                    put(&mut g.items, "job/history.jsonl", out);
                }
            }
            // A job that never had a change log has nothing to read.
            Err(e) if e.code == "file_not_found" => {}
            Err(_) => {
                g.left_out.push(LeftOut::new("history", "unreadable"));
                g.missing.push("history");
            }
        }
    }
    // Attached drawings: listed always, packed when asked and within limits.
    match store.try_attachments(id) {
        Err(_) => {
            if inc.files {
                g.left_out.push(LeftOut::new("files", "unreadable"));
                g.missing.push("files");
            }
        }
        Ok(attachments) if force_files => {
            // Dropped to fit the upload cap; still listed, not packed.
            let list: Vec<Value> = attachments
                .iter()
                .take(MAX_FILES + 1)
                .enumerate()
                .map(|(n, a)| json!({ "name": listed_name(&a.name, n, !inc.customer), "size": a.size, "included": false }))
                .collect();
            if !list.is_empty() {
                g.left_out.push(LeftOut::new("files", "too_large"));
                g.missing.push("files");
            }
            job["attachments"] = json!(list);
        }
        Ok(attachments) => {
            let total: u64 = attachments.iter().map(|a| a.size).sum();
            let too_many = attachments.len() > MAX_FILES;
            let too_big = total > MAX_FILES_TOTAL;
            let mut list = Vec::new();
            let mut lost: Option<&str> = None;
            for (n, a) in attachments.iter().take(MAX_FILES + 1).enumerate() {
                let mut included = false;
                if inc.files {
                    if too_many || too_big {
                        lost = Some(if too_many { "too_many" } else { "too_large" });
                    } else if a.size > MAX_ENTRY {
                        lost = lost.or(Some("too_large"));
                    } else if !crate::store::valid_file_name(&a.name) {
                        lost = lost.or(Some("invalid"));
                    } else {
                        // Opened now, so a file that cannot be read is
                        // named here and does not stop the report later.
                        match store
                            .attachment_path(id, &a.name)
                            .ok()
                            .filter(|p| crate::store::open_regular(p, MAX_ENTRY).is_ok())
                        {
                            Some(path) => {
                                g.items.push(Item {
                                    name: format!("job/files/{}", a.name),
                                    size: a.size,
                                    body: Body::File(path),
                                });
                                included = true;
                            }
                            None => lost = lost.or(Some("unreadable")),
                        }
                    }
                }
                list.push(json!({ "name": listed_name(&a.name, n, !inc.customer && !included), "size": a.size, "included": included }));
            }
            if let Some(reason) = lost {
                g.left_out.push(LeftOut::new("files", reason));
                g.missing.push("files");
            }
            job["attachments"] = json!(list);
        }
    }
    g.job = job;
    if !inc.customer {
        g.scrub = Some(scrub);
    }
    g
}

fn settings_value() -> Value {
    let s = Settings::load();
    json!({
        "follow_ai": s.follow_ai,
        "roof_defaults": s.roof_defaults,
        "projects_dir_is_default": s.projects_dir.is_none()
            && crate::settings::env_projects_dir().is_none(),
    })
}

/// Longest reporter name kept, characters (the dialog's own cap).
pub const MAX_REPORTER_NAME: usize = 80;

/// The name the colleague typed in the report dialog, cleaned; null when
/// none (an MCP report never has one).
fn reporter_name(client: &Value) -> Value {
    match client.get("user_name").and_then(Value::as_str) {
        Some(n) => {
            let n = line(n.trim(), MAX_REPORTER_NAME);
            let n = n.trim();
            if n.is_empty() { Value::Null } else { json!(n) }
        }
        None => Value::Null,
    }
}

/// What the UI says it could not take: only the plan and the 3D picture,
/// with a reason code of [`REASONS`]; nothing else is copied.
fn client_left_out(client: &Value) -> Vec<LeftOut> {
    let mut out = Vec::new();
    for e in client
        .get("left_out")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(10)
    {
        let (Some(part), Some(reason)) = (
            e.get("part").and_then(Value::as_str),
            e.get("reason").and_then(Value::as_str),
        ) else {
            continue;
        };
        if matches!(part, "plan" | "model") && REASONS.contains(&reason) {
            let l = LeftOut::new(part, reason);
            if !out.contains(&l) {
                out.push(l);
            }
        }
    }
    out
}

// ------------------------------------------------------------ writing

fn zip_err(dest: &Path) -> impl Fn(zip::result::ZipError) -> FileError + '_ {
    move |e| match e {
        zip::result::ZipError::Io(e) => FileError::io(dest, e),
        e => FileError::new("io", format!("{}: {e}", dest.display())),
    }
}

/// Plain `*.zip` check and the library's folders, for [`Dest::File`].
fn check_file_dest(store: &Store, dest: &Path) -> Result<(), FileError> {
    if !dest.is_absolute() {
        return Err(FileError::new(
            "invalid_input",
            format!("{}: the path must be absolute", dest.display()),
        ));
    }
    crate::bundle::check_dest_ext(store, dest, EXT)?;
    // The library's own folders, also the plain `files` one.
    if let (Some(parent), Ok(lib)) = (dest.parent(), store.dir.canonicalize())
        && let Ok(at) = parent.canonicalize()
        && at.starts_with(lib.join("files"))
    {
        return Err(FileError::new(
            "invalid_name",
            format!(
                "{}: choose a folder outside the library's own folders",
                dest.display()
            ),
        ));
    }
    if let Ok(m) = fs::symlink_metadata(dest)
        && !m.is_file()
    {
        return Err(FileError::new(
            "invalid_name",
            format!("{}: not a file", dest.display()),
        ));
    }
    Ok(())
}

fn check_folder(dir: &Path) -> Result<(), FileError> {
    if !dir.is_absolute() {
        return Err(FileError::new(
            "invalid_input",
            format!("{}: the folder must be an absolute path", dir.display()),
        ));
    }
    match fs::metadata(dir) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(FileError::new(
            "invalid_input",
            format!("{}: not a folder", dir.display()),
        )),
        Err(e) => Err(FileError::io(dir, e)),
    }
}

/// Writes a report; see the module's documentation. Nothing is left in the
/// destination when it fails: the ZIP is built beside it as a `.part` file
/// and moved into place at the end.
pub fn create(store: &Store, req: &Request, dest: &Dest) -> Result<Created, FileError> {
    create_with(store, req, dest, &[])
}

/// [`create`] that leaves out the `forced` parts (`files`, `history`,
/// `model`) with the reason `too_large`, to fit a report into an upload cap.
/// A part that was not in the report anyway is not named.
pub fn create_with(
    store: &Store,
    req: &Request,
    dest: &Dest,
    forced: &[&str],
) -> Result<Created, FileError> {
    if req.description.chars().count() > MAX_DESCRIPTION {
        return Err(FileError::new(
            "too_large",
            format!("the description is longer than {MAX_DESCRIPTION} characters"),
        ));
    }
    let dir = match dest {
        Dest::Folder(d) => {
            check_folder(d)?;
            d.clone()
        }
        Dest::File(f) => {
            check_file_dest(store, f)?;
            f.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .to_path_buf()
        }
    };
    let redact = Redact::new(store, &dir);
    let now = now_ms();
    let local = req
        .local_stamp
        .as_deref()
        .filter(|s| req.source == Source::App && stamp_ok(s));
    let stamp = local.map_or_else(|| utc_stamp(now), str::to_string);

    let mut g = gather(store, req, forced, &redact);
    let inc = req.include;
    let from_ui = req.source == Source::App;
    let client = if from_ui { &req.client } else { &Value::Null };
    let mut included = json!({
        "job": inc.job, "customer": inc.customer, "files": inc.files,
        "history": inc.history, "snapshot": inc.snapshot, "log": inc.log,
    });
    for part in &g.missing {
        included[*part] = json!(false);
    }
    if inc.snapshot {
        let mut pictured = false;
        let mut lost = false;
        match req.plan_svg.as_deref() {
            Some(svg) if svg.len() > MAX_PLAN_SVG => {
                g.left_out.push(LeftOut::new("plan", "too_large"));
                lost = true;
            }
            Some(svg) if svg.trim_start().starts_with("<svg") => {
                let clean = sanitize_svg(svg.trim_start());
                g.items.push(Item {
                    name: "snapshot/plan.svg".into(),
                    size: clean.len() as u64,
                    body: Body::Bytes(clean.into_bytes()),
                });
                pictured = true;
            }
            Some(_) => {
                g.left_out.push(LeftOut::new("plan", "invalid"));
                lost = true;
            }
            None => {}
        }
        match req.model_png.as_deref() {
            Some(_) if forced.contains(&"model") => {
                g.left_out.push(LeftOut::new("model", "too_large"));
                lost = true;
            }
            Some(png) if png.len() > MAX_MODEL_PNG => {
                g.left_out.push(LeftOut::new("model", "too_large"));
                lost = true;
            }
            Some(png) if png.starts_with(&PNG_SIGNATURE) => {
                g.items.push(Item {
                    name: "snapshot/model.png".into(),
                    size: png.len() as u64,
                    body: Body::Bytes(png.to_vec()),
                });
                pictured = true;
            }
            Some(_) => {
                g.left_out.push(LeftOut::new("model", "invalid"));
                lost = true;
            }
            None => {}
        }
        // What the UI could not take.
        for l in client_left_out(client) {
            let had = g.items.iter().any(|i| {
                i.name
                    == if l.part == "plan" {
                        "snapshot/plan.svg"
                    } else {
                        "snapshot/model.png"
                    }
            });
            if !had && !g.left_out.iter().any(|o| o.part == l.part) {
                g.left_out.push(l);
                lost = true;
            }
        }
        if lost && !pictured {
            included["snapshot"] = json!(false);
        }
    }
    if inc.log {
        let mut packed = false;
        for role in ["app", "mcp"] {
            let t = redact.text(&crate::applog::tail(role, MAX_LOG_BYTES, MAX_LOG_LINES));
            if !t.is_empty() {
                packed = true;
                g.items.push(Item {
                    name: format!("logs/{role}.log"),
                    size: t.len() as u64,
                    body: Body::Bytes(t.into_bytes()),
                });
            }
        }
        if !packed {
            g.left_out.push(LeftOut::new("log", "unavailable"));
            included["log"] = json!(false);
        }
    }

    // Steps and notices are part of the technical record.
    let (actions, notices) = if inc.log {
        (
            pick_list(client, "actions", MAX_ACTIONS, pick_action),
            pick_list(client, "notices", MAX_NOTICES, pick_notice),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let mut report = json!({
        "format_version": FORMAT_VERSION,
        "description": text(&req.description, MAX_DESCRIPTION, true),
        "created_ms": now,
        "created_local": local.map(local_text),
        "source": req.source.as_str(),
        "reporter": line(&req.reporter, 100),
        // The colleague's own name, when typed in the app: only here, in
        // the ZIP, never in the issue (ADR 0008, amendment 2026-11-30).
        "reporter_name": reporter_name(client),
        "app": {
            "version": env!("CARGO_PKG_VERSION"),
            "engine_version": crate::snapshot::ENGINE_VERSION,
            "schema_version": crate::model::SCHEMA_VERSION,
        },
        "system": { "os": std::env::consts::OS, "arch": std::env::consts::ARCH },
        "ui": if from_ui { pick_ui(client) } else { Value::Null },
        "job": g.job,
        "calculation": g.calculation,
        "actions": actions,
        "notices": notices,
        "settings": settings_value(),
        "included": included,
    });
    // Without customer data the app's notices, steps and screen names are
    // free text too: a toast names the job, an AI summary the customer
    // (ARCH-2202). The colleague's own description stays as typed.
    if let Some(scrub) = &g.scrub {
        for key in ["notices", "actions", "ui"] {
            scrub.value(&mut report[key]);
        }
        // An AI's description is free text the AI wrote from the job: it
        // loses the customer as the rest does (owner decision 6 of audit
        // r24, ARCH-2302). The colleague's own stays as typed.
        if req.source == Source::Mcp {
            scrub.value(&mut report["description"]);
        }
    }
    redact.value(&mut report);
    let report_bytes = serde_json::to_vec_pretty(&report)
        .map_err(|e| FileError::new("internal", e.to_string()))?;
    let mut items = vec![Item {
        name: "report.json".into(),
        size: report_bytes.len() as u64,
        body: Body::Bytes(report_bytes),
    }];
    items.append(&mut g.items);
    // The parts dropped to fit come first, in the order they were dropped.
    g.left_out.sort_by_key(|l| {
        ["files", "history", "model"]
            .iter()
            .position(|p| *p == l.part && forced.contains(p))
            .unwrap_or(usize::MAX)
    });
    let manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").into(),
        engine_version: crate::snapshot::ENGINE_VERSION.into(),
        created_ms: now,
        source: req.source.as_str().into(),
        entries: items
            .iter()
            .map(|i| Entry {
                name: i.name.clone(),
                size: i.size,
            })
            .collect(),
        left_out: g.left_out,
    };

    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let part = dir.join(format!(".tectora-report-{}-{n}.part", std::process::id()));
    let written = write_zip(&part, dest_label(dest), &manifest, items);
    let moved = written.and_then(|()| {
        let target = match dest {
            Dest::File(f) => {
                fs::rename(&part, f).map_err(|e| FileError::io(f, e))?;
                f.clone()
            }
            Dest::Folder(d) => reserve(&part, d, &file_name(g.job_name.as_deref(), &stamp))?,
        };
        crate::store::sync_parent(&target);
        Ok(target)
    });
    // Also after a hard link: the temporary name never stays.
    let _ = fs::remove_file(&part);
    match moved {
        Err(e) => Err(e),
        Ok(path) => {
            let size = fs::metadata(&path).map_or(0, |m| m.len());
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            Ok(Created {
                path,
                file_name,
                size,
                manifest,
            })
        }
    }
}

fn dest_label(dest: &Dest) -> &Path {
    match dest {
        Dest::Folder(p) | Dest::File(p) => p,
    }
}

/// Gives the finished `part` file the first free name `name`, `name-2`, …
/// in `dir`, never replacing anything: the name is taken exclusively (a hard
/// link fails where a file is; on a file system without links, a new empty
/// file is created first and replaced by the report).
fn reserve(part: &Path, dir: &Path, name: &str) -> Result<PathBuf, FileError> {
    let stem = name.strip_suffix(".zip").unwrap_or(name);
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{stem}.zip")
        } else {
            format!("{stem}-{n}.zip")
        };
        let path = dir.join(file);
        if fs::symlink_metadata(&path).is_ok() {
            continue;
        }
        match fs::hard_link(part, &path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {}
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => {
                if let Err(e) = fs::rename(part, &path) {
                    let _ = fs::remove_file(&path);
                    return Err(FileError::io(&path, e));
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(FileError::io(&path, e)),
        }
    }
    Err(FileError::new(
        "invalid_name",
        format!("{}: too many reports with the name {name}", dir.display()),
    ))
}

fn write_zip(
    part: &Path,
    label: &Path,
    manifest: &Manifest,
    items: Vec<Item>,
) -> Result<(), FileError> {
    // Never through a link or a file left in its place.
    if fs::symlink_metadata(part).is_ok_and(|m| !m.is_dir()) {
        let _ = fs::remove_file(part);
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(part)
        .map_err(|e| FileError::io(label, e))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let json = serde_json::to_vec_pretty(manifest)
        .map_err(|e| FileError::new("internal", e.to_string()))?;
    zip.start_file("manifest.json", opts)
        .map_err(zip_err(label))?;
    zip.write_all(&json).map_err(|e| FileError::io(label, e))?;
    for item in items {
        zip.start_file(&item.name, opts).map_err(zip_err(label))?;
        match item.body {
            Body::Bytes(b) => zip.write_all(&b).map_err(|e| FileError::io(label, e))?,
            Body::File(path) => {
                let mut f = crate::store::open_regular(&path, MAX_ENTRY)?;
                std::io::copy(&mut f, &mut zip).map_err(|e| FileError::io(label, e))?;
            }
        }
    }
    let file = zip.finish().map_err(zip_err(label))?;
    file.sync_all().map_err(|e| FileError::io(label, e))
}

// ------------------------------------------------------------ reading

fn bad_name(name: &str) -> FileError {
    FileError::new(
        "invalid_name",
        format!("`{}` is not the name of a bug report", line(name, 120)),
    )
}

fn open_archive(dir: &Path, name: &str) -> Result<zip::ZipArchive<fs::File>, FileError> {
    if !is_report_name(name) {
        return Err(bad_name(name));
    }
    let file = crate::store::open_regular(&dir.join(name), MAX_REPORT_FILE)?;
    zip::ZipArchive::new(file).map_err(|e| {
        FileError::new(
            "unreadable",
            format!("{}: not a bug report: {e}", line(name, 120)),
        )
    })
}

/// A JSON entry of a report, at most [`MAX_JSON_ENTRY`] bytes.
fn json_entry(
    z: &mut zip::ZipArchive<fs::File>,
    name: &str,
    file: &str,
) -> Result<Value, FileError> {
    let missing = || {
        FileError::new(
            "unreadable",
            format!("{file}: not a bug report ({name} is missing)"),
        )
    };
    let mut f = z.by_name(name).map_err(|_| missing())?;
    let too_big = || {
        FileError::new(
            "too_large",
            format!("{file}: {name} is larger than {} MB", MAX_JSON_ENTRY >> 20),
        )
    };
    if f.size() > MAX_JSON_ENTRY {
        return Err(too_big());
    }
    let mut buf = Vec::new();
    f.by_ref()
        .take(MAX_JSON_ENTRY + 1)
        .read_to_end(&mut buf)
        .map_err(|e| FileError::new("unreadable", format!("{file}: {name}: {e}")))?;
    if buf.len() as u64 > MAX_JSON_ENTRY {
        return Err(too_big());
    }
    serde_json::from_slice(&buf)
        .map_err(|e| FileError::new("unreadable", format!("{file}: {name}: {e}")))
}

/// The manifest and the report of the bug report `name` (a plain file name)
/// in `dir`. The description is cut to [`MAX_DESCRIPTION`] characters.
pub fn read(dir: &Path, name: &str) -> Result<Value, FileError> {
    let mut z = open_archive(dir, name)?;
    let manifest = json_entry(&mut z, "manifest.json", name)?;
    if manifest["format"] != FORMAT {
        return Err(FileError::new(
            "unreadable",
            format!("{}: not a bug report", line(name, 120)),
        ));
    }
    let mut report = json_entry(&mut z, "report.json", name)?;
    if let Some(d) = report.get("description").and_then(Value::as_str)
        && d.chars().count() > MAX_DESCRIPTION
    {
        report["description"] = json!(crate::edit::capped(d, MAX_DESCRIPTION));
    }
    Ok(json!({ "manifest": manifest, "report": report }))
}

/// The reports in `dir`, newest first (by the time in the file name), at
/// most `limit`; a folder that cannot be read is an error, a file named like
/// a report that cannot be read as one is counted in `skipped`.
pub fn list_checked(dir: &Path, limit: usize) -> Result<Listing, FileError> {
    let rd = fs::read_dir(dir).map_err(|e| FileError::io(dir, e))?;
    let mut names: Vec<String> = rd
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_report_name(n))
        .collect();
    // All names are sorted before the newest are taken.
    names.sort_by(|a, b| b.cmp(a));
    let mut out = Vec::new();
    let mut skipped = 0;
    for name in names.into_iter().take(MAX_LISTED_FILES) {
        if out.len() >= limit {
            break;
        }
        let Ok(v) = read(dir, &name) else {
            skipped += 1;
            continue;
        };
        let size = fs::metadata(dir.join(&name)).map_or(0, |m| m.len());
        let r = &v["report"];
        out.push(ReportInfo {
            file_name: name,
            size,
            created_ms: v["manifest"]["created_ms"].as_u64().unwrap_or(0),
            source: line(v["manifest"]["source"].as_str().unwrap_or(""), 20),
            job_id: r["job"]["id"].as_str().map(|s| line(s, 100)),
            description: line(
                &r["description"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(120)
                    .collect::<String>(),
                120,
            ),
        });
    }
    Ok(Listing {
        reports: out,
        skipped,
    })
}

/// [`list_checked`] without the errors: an empty list for a folder that
/// cannot be read.
pub fn list(dir: &Path, limit: usize) -> Vec<ReportInfo> {
    list_checked(dir, limit)
        .map(|l| l.reports)
        .unwrap_or_default()
}

#[cfg(test)]
mod scrub_tests {
    use super::*;

    #[test]
    fn the_scrub_replaces_names_in_any_case_and_keeps_other_text() {
        let mut s = Scrub::default();
        s.add("Jan Nováček", "Dlouhá 12, Brno");
        assert_eq!(
            s.text("Pro JAN NOVÁČEK, dlouhá 12, brno: jan nováčekovi"),
            "Pro <customer>, <address>: <customer>ovi"
        );
        // A character whose lower case is longer is never split.
        assert_eq!(replace_ci("İx ix", "ix", "<c>"), "İx <c>");
    }

    /// ARCH-001 (review 2026-11-30): 1M-character notes and a change log of
    /// near-identical 500-character customers took minutes; the scrub now
    /// does one linear pass per name and stops at its counted budget.
    #[test]
    fn the_scrub_of_huge_notes_and_many_customers_is_counted_and_bounded() {
        let mut s = Scrub::default();
        s.add(
            &format!("{}b", "a".repeat(499)),
            &format!("{}c", "a".repeat(499)),
        );
        let notes = "a".repeat(1_000_000);
        assert_eq!(s.text(&notes), notes);
        assert_eq!(s.work(), 2 * 1_000_000, "one pass per name");
        for i in 0..200 {
            s.add(
                &format!("{}{i:03}", "a".repeat(496)),
                &format!("{}{i:03}x", "a".repeat(495)),
            );
        }
        // Start near the end of the budget, so the test stays quick.
        s.1.set(SCRUB_WORK_MAX - 3_000_000);
        for _ in 0..200 {
            let t = s.text(&notes);
            assert!(t == notes || t == SCRUB_LEFT_OUT);
        }
        assert!(s.work() <= SCRUB_WORK_MAX, "{}", s.work());
        assert_eq!(
            s.text(&notes),
            SCRUB_LEFT_OUT,
            "past the budget nothing is sent unscrubbed"
        );
    }
}
