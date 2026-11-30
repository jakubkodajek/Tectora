//! The file format version of a job file, read without parsing the whole file.

use super::*;

/// Writes via a temporary file so a watcher never sees a half-written file.
/// The temporary name is unique per process and call, so the app and an MCP
/// server saving the same design at once cannot write into each other's file.
/// The `schema_version` of a project file's JSON when it is newer than this
/// app reads, else `None` (also for text that is not JSON).
///
/// Text serde cannot parse (nested over its limit, or cut short by a sync)
/// is looked at by [`scan_version`], so a newer file is still known as
/// newer and refused instead of repaired as damaged (audit ERR-1402).
/// One rule for both paths (audit 2026-11-23 ARCH-1502): the version is
/// the largest of what serde read and what the scan finds, so a duplicate
/// key, an escaped key, `1e400` or `99.5` answer the same whether the
/// text parses or not.
pub(crate) fn newer_format(text: &str) -> Option<u64> {
    let parsed = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("schema_version").and_then(whole_version));
    let version = parsed
        .into_iter()
        .chain(scan_version(text.as_bytes()))
        .max()?;
    (version > u64::from(crate::model::SCHEMA_VERSION)).then_some(version)
}

/// The `schema_version` of the job file at `path` when it is newer than
/// this Tectora reads, else `None`: its text through [`newer_format`], or,
/// when it cannot be read as text (too large, not UTF-8), its head scanned
/// ([`newer_format_head`]). The store's open and save ask it, and so does
/// the CLI, so a newer file is called newer everywhere (audit 2026-11-23
/// HUNT-1503).
pub fn newer_format_of(path: &Path) -> Option<u64> {
    match read_job_text(path) {
        Ok(t) => newer_format(&t),
        Err(e) if matches!(e.code, "too_large" | "unreadable") => newer_format_head(path),
        Err(_) => None,
    }
}

/// How much of a job file too large to read is scanned for its version:
/// Tectora writes `schema_version` first.
const VERSION_WINDOW: u64 = 64 * 1024;

/// [`newer_format`] for the job file at `path` that cannot be read as
/// text (over [`MAX_JOB_FILE`], or not UTF-8): its first
/// [`VERSION_WINDOW`] bytes are scanned. `None` when it cannot be opened.
pub(super) fn newer_format_head(path: &Path) -> Option<u64> {
    let mut head = Vec::new();
    let file = open_regular(path, u64::MAX).ok()?;
    std::io::Read::read_to_end(&mut std::io::Read::take(file, VERSION_WINDOW), &mut head).ok()?;
    let version = scan_version(&head)?;
    (version > u64::from(crate::model::SCHEMA_VERSION)).then_some(version)
}

/// The largest `schema_version` among the top-level keys of the JSON
/// object in `bytes`, found without parsing it: one pass, no recursion,
/// so it works on text nested deeper than serde reads and on text cut
/// short. A leading byte order mark and white space are skipped; text
/// that does not start with `{` has none.
pub(crate) fn scan_version(bytes: &[u8]) -> Option<u64> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace())?;
    if bytes[start] != b'{' {
        return None;
    }
    let mut best: Option<u64> = None;
    let mut depth = 0usize;
    let mut expect_key = false;
    let mut i = start;
    while let Some(&b) = bytes.get(i) {
        i += 1;
        match b {
            b'"' => {
                // A string: its end, past escaped characters.
                let from = i;
                while let Some(&c) = bytes.get(i) {
                    i += 1;
                    match c {
                        b'\\' => i += 1,
                        b'"' => break,
                        _ => {}
                    }
                }
                let key = depth == 1 && expect_key;
                expect_key = false;
                if key && is_version_key(bytes.get(from.saturating_sub(1)..i)) {
                    let mut j = i;
                    while bytes.get(j).is_some_and(u8::is_ascii_whitespace) {
                        j += 1;
                    }
                    if bytes.get(j) != Some(&b':') {
                        continue;
                    }
                    j += 1;
                    while bytes.get(j).is_some_and(u8::is_ascii_whitespace) {
                        j += 1;
                    }
                    let end = bytes[j.min(bytes.len())..]
                        .iter()
                        .position(|c| !matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
                        .map_or(bytes.len(), |n| j + n);
                    if let Some(n) = scanned_version(&bytes[j.min(end)..end]) {
                        best = Some(best.map_or(n, |b| b.max(n)));
                    }
                    i = end.max(i);
                }
            }
            b'{' | b'[' => {
                depth += 1;
                expect_key = depth == 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                expect_key = false;
                if depth == 0 {
                    break;
                }
            }
            b',' => expect_key = depth == 1,
            c if c.is_ascii_whitespace() => {}
            _ => expect_key = false,
        }
    }
    best
}

/// Whether `raw`, a JSON string with its quotes, is the key
/// `schema_version`, also spelled with escapes (`"schema\u005fversion"`,
/// audit ARCH-1502). `None` (a string cut short) is not.
fn is_version_key(raw: Option<&[u8]>) -> bool {
    let Some(raw) = raw.filter(|r| r.len() >= 2 && r.ends_with(b"\"")) else {
        return false;
    };
    if !raw.contains(&b'\\') {
        return &raw[1..raw.len() - 1] == b"schema_version";
    }
    serde_json::from_slice::<String>(raw).is_ok_and(|k| k == "schema_version")
}

/// The version a number token after `schema_version` stands for, by the
/// scan's own rule (audit ARCH-1502): a whole number as it is, a fraction
/// rounded up (`99.5` is newer than 99), a number too large for serde
/// (`1e400`) held at `u64::MAX`; `None` for a negative number or what is
/// not a JSON number.
fn scanned_version(token: &[u8]) -> Option<u64> {
    if !is_json_number(token) || token.starts_with(b"-") {
        return None;
    }
    let text = std::str::from_utf8(token).ok()?;
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(n) => n.as_u64().or_else(|| {
            n.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f.ceil().min(u64::MAX as f64) as u64)
        }),
        // A well-formed positive number serde cannot hold is too large.
        Err(_) => Some(u64::MAX),
    }
}

/// `token` is a number by JSON's grammar: `-?(0|[1-9][0-9]*)(.[0-9]+)?([eE][+-]?[0-9]+)?`.
fn is_json_number(token: &[u8]) -> bool {
    let digits = |t: &[u8], at: usize| t[at..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = usize::from(token.first() == Some(&b'-'));
    match token.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => i += digits(token, i),
        _ => return false,
    }
    if token.get(i) == Some(&b'.') {
        let n = digits(token, i + 1);
        if n == 0 {
            return false;
        }
        i += 1 + n;
    }
    if matches!(token.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(token.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let n = digits(token, i);
        if n == 0 {
            return false;
        }
        i += n;
    }
    i == token.len()
}

/// A format version in a file as a whole number: `4.0` and `1e30` are
/// whole numbers too (ARCH-205 item 1), a huge one is held at `u64::MAX`;
/// `None` for a fraction, a negative number or not a number.
pub(crate) fn whole_version(n: &serde_json::Value) -> Option<u64> {
    n.as_u64().or_else(|| {
        n.as_f64()
            .filter(|f| f.is_finite() && f.fract() == 0.0 && *f >= 0.0)
            .map(|f| f.min(u64::MAX as f64) as u64)
    })
}
