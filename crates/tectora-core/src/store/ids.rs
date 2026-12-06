//! Job ids and names: what an id or a file name may be, and picking a free id.

use super::*;

/// Longest accepted project id (file names stay well inside the 255-byte
/// limit of common file systems).
pub(super) const MAX_ID_LEN: usize = 120;

/// How many ids based on one name a new job tries before it gives up
/// (ARCH-601: the search had no end).
const MAX_ID_TRIES: usize = 10_000;

/// The id a new job of this name starts from: its slug, with room left
/// for the "-N" suffix and clear of device names.
fn id_base(name: &str) -> String {
    let mut base = slug(name);
    base.truncate(MAX_ID_LEN - 8);
    if !valid_id(&base) {
        base.push_str("-navrh");
    }
    base
}

/// Whether Windows takes `name` for a device in every folder, after
/// Microsoft's "Naming Files, Paths, and Namespaces": `CON`, `PRN`, `AUX`,
/// `NUL`, `COM0`-`COM9`, `LPT0`-`LPT9` (also with the superscript digits
/// ¹ ² ³), `CONIN$` and `CONOUT$`, in any case, also when an extension
/// follows (`NUL.pdf`, `con.x.tectora`) or spaces end the stem
/// (`CON .txt`). `CON.tectora` opens the console, not a file (audit
/// 2026-11-21 ARCH-004).
fn is_device_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    if matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) {
        return true;
    }
    let mut rest = stem.chars();
    let prefix: String = rest.by_ref().take(3).collect();
    let digit: Vec<char> = rest.collect();
    (prefix == "com" || prefix == "lpt")
        && matches!(digit.as_slice(), [d] if d.is_ascii_digit() || matches!(d, '¹' | '²' | '³'))
}

/// Characters that change how a name reads without being seen: the
/// Unicode format characters (category Cf) such as the bidirectional
/// overrides (`file\u{202e}gnp.pdf` shows as "filefdp.png"), zero-width
/// spaces and joiners, the byte order mark and the soft hyphen (audit
/// 2026-11-21 HUNTIO-007).
pub(crate) fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// A project id is a plain file name inside the library folder on both
/// macOS and Windows: no separators, drive or stream prefix (`C:x`,
/// `x:stream`), characters Windows forbids, hidden names or device names.
pub(super) fn valid_id(id: &str) -> bool {
    id.len() <= MAX_ID_LEN && plain_name(id) && !is_device_name(id)
}

/// No separators, drive or stream prefix, characters Windows forbids,
/// control or invisible characters, hidden or trailing-dot names.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control()
                || is_invisible(c)
                || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// An attachment or export name is a plain file name on both macOS and
/// Windows: the [`valid_id`] rules, and no device name before an extension
/// either (`NUL.pdf` is the null device on Windows). Without this a received
/// bundle's `files/C:x.dll` joins to `C:x.dll` on Windows, outside the
/// library (ARCH-039).
pub fn valid_file_name(name: &str) -> bool {
    name.len() <= 255 && plain_name(name) && !is_device_name(name)
}

/// [`slug`] for the tests of other modules.
#[cfg(test)]
pub(crate) fn slug_of(name: &str) -> String {
    slug(name)
}

/// File-name friendly id derived from a project name.
pub(crate) fn slug(name: &str) -> String {
    // Composed first: a name from macOS may come decomposed (HUNTIO-007).
    let mut s: String = crate::library::fold(name)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "navrh".into() } else { s }
}

impl Store {
    /// Picks an unused id based on the project name: no job file, attached
    /// files, change log or review mark of that id exists, so a new job never
    /// adopts what an earlier job of the same name left behind (ERR-005).
    /// Another process can take the id before it is written: create jobs
    /// through [`Store::save`] or [`Store::save_as`] with `None`, which pick
    /// and write it under the library's creation lock.
    pub fn new_id(&self, name: &str) -> String {
        // A library whose folders cannot be checked has no free id: the
        // plain one is only a suggestion then, which `save` refuses.
        self.free_id(name).unwrap_or_else(|_| id_base(name))
    }

    /// [`Store::new_id`] for creating a job: an error, never an endless
    /// search, when the library's folders cannot be checked (a file or a
    /// link to itself named `.files` made every candidate look taken, so
    /// new jobs spun for ever under the creation lock; audit 2026-11-22
    /// ARCH-601).
    pub(super) fn free_id(&self, name: &str) -> Result<String, StoreError> {
        // `.files/<id>` of every candidate is looked at below: a file or a
        // link in place of `.files` is refused once, up front.
        not_foreign(&self.dir.join(FILES_DIR)).map_err(|e| StoreError::io(None, e))?;
        self.free_id_with(name, |id| self.id_used(id))
    }

    /// The first id based on `name` that `used` calls free, after at most
    /// [`MAX_ID_TRIES`] candidates.
    pub(super) fn free_id_with(
        &self,
        name: &str,
        used: impl Fn(&str) -> std::io::Result<bool>,
    ) -> Result<String, StoreError> {
        let base = id_base(name);
        let mut id = base.clone();
        for n in 2..MAX_ID_TRIES + 2 {
            if !used(&id).map_err(|e| StoreError::io(None, e))? {
                return Ok(id);
            }
            id = format!("{base}-{n}");
        }
        Err(StoreError::Io {
            id: None,
            kind: IoKind::Other,
            detail: format!(
                "no free job id for `{base}` after {MAX_ID_TRIES} tries; rename the job"
            ),
        })
    }

    /// Whether anything in the library belongs to job `id`; an error for a
    /// path that cannot be checked.
    pub(super) fn id_used(&self, id: &str) -> std::io::Result<bool> {
        let activity = self.activity_dir();
        for p in [
            self.dir.join(format!("{id}.{EXTENSION}")),
            self.dir.join(FILES_DIR).join(id),
            activity.join(format!("{id}.jsonl")),
            activity.join(format!("{id}.review.json")),
            activity.join(format!("{id}.result.json")),
            activity.join(format!("{id}.baseline.json")),
            activity.join(format!("{id}.check.json")),
            activity.join(format!("{id}.check.notice.json")),
        ]
        .into_iter()
        // A kept copy of a damaged check file (fix-m1 BUG-6).
        .chain(
            self.damaged_check_copies(id)
                .into_iter()
                .map(|n| activity.join(n)),
        ) {
            // Anything there counts, also a link to nowhere: a job of that
            // id would write its log through it (ARCH-501).
            match fs::symlink_metadata(&p) {
                Ok(_) => return Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(std::io::Error::new(
                        e.kind(),
                        format!("{}: {e}", p.display()),
                    ));
                }
            }
        }
        Ok(false)
    }

    /// Takes the library's creation lock (`.activity/.new.lock`, a name no job id can have), held until
    /// the returned file is dropped: picking a new id and writing its file is
    /// one step for every process, so two jobs created with one name at the
    /// same moment get two ids (TEST-001). Best effort, like [`Store::lock`].
    pub(super) fn creation_lock(&self) -> Result<Option<fs::File>, StoreError> {
        self.lock_file(None, ".new.lock")
    }
}
