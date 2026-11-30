//! File-system primitives of the store: synced and atomic writes, bounded reads, refusal of
//! links and foreign entries in the library's own folders, and OS lock files.

use super::*;

pub(super) fn modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `fs::rename`, with a way for tests to make it fail.
pub(super) fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if FAIL_MOVE.with(|f| f.borrow().iter().any(|p| p == from)) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "the file is open in another program",
        ));
    }
    fs::rename(from, to)
}

/// Flushes `file`'s data to the disk (`fsync`, `F_FULLFSYNC` on macOS,
/// `FlushFileBuffers` on Windows), so a power cut cannot leave it empty
/// after a rename that already reached the disk (ERR-006).
pub(crate) fn sync_file(file: &fs::File) -> std::io::Result<()> {
    file.sync_all()?;
    #[cfg(test)]
    SYNCED.with(|s| s.set(s.get() + 1));
    Ok(())
}

/// Flushes the folder holding `path`, so a rename into it is on the disk
/// too. Only where a folder can be opened as a file (macOS, Linux); Windows
/// keeps the rename in its file system journal. Best effort: some file
/// systems refuse to sync a folder, and the file itself is already synced.
pub(crate) fn sync_parent(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Writes `contents` to `tmp` and syncs it, removing `tmp` again on failure.
pub(crate) fn write_synced(tmp: &Path, contents: &[u8]) -> std::io::Result<()> {
    let written = fs::File::create(tmp).and_then(|mut f| {
        f.write_all(contents)?;
        sync_file(&f)
    });
    if written.is_err() {
        let _ = fs::remove_file(tmp);
    }
    written
}

pub(super) fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    write_atomic_bytes(path, contents.as_bytes())
}

pub(crate) fn write_atomic_bytes(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
    write_synced(&tmp, contents)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    sync_parent(path);
    Ok(())
}

pub(super) fn too_large_file(path: &Path, max: u64) -> FileError {
    FileError::new(
        "too_large",
        format!("{}: larger than {} MB", path.display(), max >> 20),
    )
}

/// Largest job file read, bytes. A job within the limits
/// (`Project::check_limits`, notes of at most a million characters) is far
/// smaller; the bound keeps a file of several GB copied in by mistake, or
/// a link to `/dev/zero`, from filling the memory (ARCH-204).
pub const MAX_JOB_FILE: u64 = 64 * 1024 * 1024;

/// The text of the job file at `path`, through [`open_regular`] with
/// [`MAX_JOB_FILE`]: a named pipe, a device or a folder is `not_a_file`
/// instead of hanging or reading for ever, a larger file `too_large`
/// (ARCH-204). For the library, the CLI and files opened from elsewhere.
pub fn read_job_text(path: &Path) -> Result<String, FileError> {
    #[cfg(test)]
    JOB_READS.with(|n| n.set(n.get() + 1));
    job_text(
        read_regular(path, MAX_JOB_FILE)?,
        &path.display().to_string(),
    )
}

/// The bytes of a job file (`what` names it) as its text: a leading UTF-8
/// byte order mark, which Windows tools write (PowerShell 5, Notepad), is
/// dropped, and a file in another encoding (a Windows code page) is
/// `unreadable` as "not UTF-8 text" instead of an operating system error
/// (audit 2026-11-22 ERR-306).
pub fn job_text(mut bytes: Vec<u8>, what: &str) -> Result<String, FileError> {
    if bytes.starts_with(b"\xef\xbb\xbf") {
        bytes.drain(..3);
    }
    String::from_utf8(bytes).map_err(|e| {
        FileError::new(
            "unreadable",
            format!(
                "{what}: not UTF-8 text (saved in another encoding?), at byte {}",
                e.utf8_error().valid_up_to()
            ),
        )
    })
}

/// Largest change log (`.activity/<id>.jsonl`) read, bytes: of a longer
/// one only the newest entries in this many bytes are read (ARCH-301).
pub const MAX_ACTIVITY_FILE: u64 = 4 * MAX_JOB_FILE;

/// Largest small file of the library read (review mark, live file, trash
/// note), bytes (ARCH-301).
pub const MAX_SMALL_FILE: u64 = 1024 * 1024;

/// The bytes of the regular file at `path`, at most `max` of them
/// ([`open_regular`]): a pipe or a device in its place is refused instead
/// of hanging the reader (ARCH-301).
pub fn read_regular(path: &Path, max: u64) -> Result<Vec<u8>, FileError> {
    let mut out = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(open_regular(path, max)?, max),
        &mut out,
    )
    .map_err(|e| FileError::io(path, e))?;
    Ok(out)
}

/// The newest whole lines of the regular file at `path` that fit in `max`
/// bytes (the whole file when it fits); a pipe or a device is refused
/// (ARCH-301).
pub fn read_newest_lines(path: &Path, max: u64) -> Result<Vec<u8>, FileError> {
    use std::io::{Read, Seek};
    let mut f = open_regular(path, u64::MAX)?;
    let len = f.metadata().map_err(|e| FileError::io(path, e))?.len();
    let from = len.saturating_sub(max);
    if from > 0 {
        // One byte before, to tell whether `from` starts a line.
        f.seek(std::io::SeekFrom::Start(from - 1))
            .map_err(|e| FileError::io(path, e))?;
    }
    let mut out = Vec::new();
    f.take(max + u64::from(from > 0))
        .read_to_end(&mut out)
        .map_err(|e| FileError::io(path, e))?;
    if from > 0 {
        let at = out
            .iter()
            .position(|&b| b == b'\n')
            .map_or(out.len(), |i| i + 1);
        out.drain(..at);
    }
    Ok(out)
}

/// Whether `path` is missing or a regular file itself: a pipe or a device
/// in its place must not be opened for writing, which waits for a reader
/// (ARCH-301), and a symbolic link must not be written through, which
/// would append to or create a file outside the library (audit 2026-11-22
/// HUNT-402, HUNT-403). The link itself is looked at, not its target.
pub(crate) fn missing_or_regular(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.file_type().is_file() => Err(foreign(
            path,
            "not a regular file (a link, folder, device or pipe)",
        )),
        _ => Ok(()),
    }
}

/// Something in the library's own folders that Tectora did not put there
/// and does not write through: a link, a pipe, a folder where a file
/// belongs (audit 2026-11-22 HUNT-402, HUNT-403, HUNT-501, HUNT-503).
/// Its errors have the code `foreign_entry`.
#[derive(Debug)]
struct ForeignEntry(String);

impl std::fmt::Display for ForeignEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ForeignEntry {}

/// What [`own_folder`] and [`not_foreign`] say about a link or a file in
/// place of one of the library's own folders. The data where a link points
/// is not lost: the way back is to move that folder into the library in
/// the link's place, never to delete it, which would hide every job's
/// history or files (audit 2026-11-22 UX-601).
const FOREIGN_FOLDER: &str = "a link or a file stands where Tectora keeps its own folder; Tectora does not write through a link, and whatever it points to is kept as it is (to use that data again, replace the link with the folder it points to, moved into the library; a stray file of this name can be moved away)";

/// The error for `path`, a [`ForeignEntry`]: `what` it is.
pub(crate) fn foreign(path: &Path, what: &str) -> std::io::Error {
    std::io::Error::other(ForeignEntry(format!("{}: {what}", path.display())))
}

/// Whether `e` is about a [`ForeignEntry`].
pub(super) fn is_foreign(e: &std::io::Error) -> bool {
    e.get_ref().is_some_and(|r| r.is::<ForeignEntry>())
}

/// Makes sure `dir`, one of the library's own folders (`.activity`,
/// `.files`, `.files/<id>`, `.trash`), is a real folder, creating it when
/// missing. Tectora manages these folders itself: a link in place of one
/// (a shared or synced library) is refused, never written through, so no
/// job, history, drawing or deleted job lands outside the library (audit
/// 2026-11-22 HUNT-503). Its parent must exist.
pub(crate) fn own_folder(dir: &Path) -> std::io::Result<()> {
    for _ in 0..3 {
        match fs::symlink_metadata(dir) {
            Ok(m) if m.is_dir() => return Ok(()),
            Ok(_) => {
                return Err(foreign(dir, FOREIGN_FOLDER));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match fs::create_dir(dir) {
                Ok(()) => return Ok(()),
                // Made by another process meanwhile: looked at again.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            },
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other(format!(
        "{}: the folder keeps changing",
        dir.display()
    )))
}

/// Whether `dir` is a real folder itself, not a link (for reading the
/// library's own folders without creating them).
pub(super) fn is_own_folder(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
}

/// `Ok` when `dir`, one of the library's own folders, is missing or a real
/// folder; a [`ForeignEntry`] when a link or a file stands there. For
/// reading, moving and deleting in them without creating them: a delete,
/// a copy or an export never takes files from where a link points
/// (audit 2026-11-22 ARCH-602).
pub(super) fn not_foreign(dir: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(foreign(dir, FOREIGN_FOLDER)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Opens `path` for writing with `options` (a lock file, the change log)
/// only when it is missing or a regular file itself ([`missing_or_regular`]):
/// never through a link, and never waiting on a pipe. The open does not
/// wait for a pipe put in its place between the check and the open
/// (`O_NONBLOCK`), and on macOS and Linux the opened file must be the one
/// at `path` itself, not one a link swapped in meanwhile points to.
pub(crate) fn open_regular_for_write(
    path: &Path,
    options: &mut fs::OpenOptions,
) -> std::io::Result<fs::File> {
    missing_or_regular(path)?;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(options, 0o4000);
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(options, 0x0004);
    let file = options.open(path)?;
    let opened = file.metadata()?;
    let here = fs::symlink_metadata(path)?;
    #[cfg(unix)]
    let same = {
        use std::os::unix::fs::MetadataExt;
        here.dev() == opened.dev() && here.ino() == opened.ino()
    };
    #[cfg(not(unix))]
    let same = true;
    if !(opened.is_file() && here.file_type().is_file() && same) {
        return Err(foreign(
            path,
            "not a regular file (a link, folder, device or pipe)",
        ));
    }
    Ok(file)
}

/// How often [`take_lock_file`] starts again when its lock path changed.
const LOCK_TRIES: usize = 8;

/// Takes the lock file at `path` (created when missing), held until the
/// returned file is dropped. `Ok(None)` when no lock can be had where the
/// folder or file system holds none (read-only, no locks; best effort, see
/// [`Store::lock`]). A link, pipe, device or empty folder found in its
/// place is never opened (it would hang the open or create a file outside
/// the library, HUNT-402, HUNT-403) but replaced by a plain lock file
/// ([`replace_odd_lock`]); a folder with files in it is refused, a
/// [`ForeignEntry`]: saving on unlocked lost changes of two writers
/// without a word (audit 2026-11-22 HUNT-501). Once locked, the path must
/// still name the locked file, else it starts again: a lock on a file
/// another process has just replaced locks nobody out (HUNT-502).
pub(crate) fn take_lock_file(path: &Path) -> std::io::Result<Option<fs::File>> {
    take_lock_file_within(path, None)
}

/// [`take_lock_file`] that waits for a lock another process holds for at
/// most `wait` (forever with `None`), then fails with
/// [`std::io::ErrorKind::WouldBlock`]: opening a job must not hang on a
/// writer that never lets go (audit 2026-11-22 ERR-803).
pub(crate) fn take_lock_file_within(
    path: &Path,
    wait: Option<std::time::Duration>,
) -> std::io::Result<Option<fs::File>> {
    let deadline = wait.map(|w| std::time::Instant::now() + w);
    // `Ok(false)`: this file system has no locks.
    let lock = |file: &fs::File| -> std::io::Result<bool> {
        let Some(deadline) = deadline else {
            return Ok(file.lock().is_ok());
        };
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(true),
                Err(fs::TryLockError::WouldBlock) => {
                    if std::time::Instant::now() >= deadline {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::WouldBlock,
                            "the job's lock is held by another process",
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(fs::TryLockError::Error(_)) => return Ok(false),
            }
        }
    };
    let open = || {
        open_regular_for_write(
            path,
            fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true),
        )
    };
    let mut moved = false;
    for _ in 0..LOCK_TRIES {
        match open() {
            Ok(file) => {
                if !lock(&file)? {
                    return Ok(None);
                }
                if names_file(path, &file) {
                    return Ok(Some(file));
                }
                moved = true;
            }
            // Gone again or a regular file by now (replaced by another
            // process): opened again. A regular file that never opens
            // (read-only) leaves the save unlocked, as before.
            Err(_) => match fs::symlink_metadata(path) {
                Ok(m) if !m.file_type().is_file() => replace_odd_lock(path)?,
                _ => {}
            },
        }
    }
    if moved {
        return Err(foreign(
            path,
            "the lock file keeps being replaced while it is taken; the change was not saved",
        ));
    }
    Ok(None)
}

/// Whether `path` itself still names `file` (on Windows, which has no
/// stable file ids in std, it is taken as such).
fn names_file(path: &Path, file: &fs::File) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::symlink_metadata(path), file.metadata()) {
            (Ok(here), Ok(locked)) => {
                here.file_type().is_file()
                    && here.dev() == locked.dev()
                    && here.ino() == locked.ino()
            }
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
    }
}

/// Removes the link, pipe, device or empty folder at the lock path `path`,
/// so a plain lock file can be made. One process at a time, under the
/// lock of `<path>.fix`, and only while the entry is still odd: a process
/// that saw it odd before another one replaced it must never remove that
/// one's live lock file (HUNT-502: both then held "the lock" on two files
/// and a change was lost). A folder with files in it is refused.
pub(super) fn replace_odd_lock(path: &Path) -> std::io::Result<()> {
    let mut fix = path.as_os_str().to_owned();
    fix.push(".fix");
    let fix = PathBuf::from(fix);
    let guard = open_regular_for_write(
        &fix,
        fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true),
    )?;
    let _ = guard.lock();
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => {
            if fs::remove_dir(path).is_err() && is_own_folder(path) {
                return Err(foreign(
                    path,
                    "a folder with files in it stands where the lock file belongs, so saves could not be locked; it is not Tectora's: move it out of the jobs folder (the change was not saved)",
                ));
            }
        }
        // A link to a folder is removed as a folder on Windows.
        Ok(m) if !m.file_type().is_file() && fs::remove_file(path).is_err() => {
            let _ = fs::remove_dir(path);
        }
        // Missing, or a regular file another process made meanwhile.
        _ => {}
    }
    Ok(())
}

/// Opens `path` for reading when it is a regular file of at most `max`
/// bytes: a folder, a device (`/dev/zero`, which never ends) or a named
/// pipe (which blocks the open until a writer comes, and with it the MCP
/// server) is refused before it is opened, `not_a_file`; a larger file is
/// `too_large`. A path replaced by a pipe between the check and the open
/// is opened without waiting and refused as well (ARCH-001, ARCH-002).
pub fn open_regular(path: &Path, max: u64) -> Result<fs::File, FileError> {
    let not_a_file = || {
        FileError::new(
            "not_a_file",
            format!(
                "{}: not a regular file (a folder, device or pipe)",
                path.display()
            ),
        )
    };
    let meta = fs::metadata(path).map_err(|e| FileError::io(path, e))?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    if meta.len() > max {
        return Err(too_large_file(path, max));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    // O_NONBLOCK: an open of a pipe returns at once; reads of a regular
    // file are not changed by it.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, 0o4000);
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, 0x0004);
    let file = options.open(path).map_err(|e| FileError::io(path, e))?;
    // The path may have been replaced between the check and the open.
    match file.metadata() {
        Ok(m) if m.is_file() && m.len() <= max => Ok(file),
        Ok(m) if m.is_file() => Err(too_large_file(path, max)),
        _ => Err(not_a_file()),
    }
}

/// Moves each existing `from` to its `to`, in order. When one fails, the
/// ones already moved go back and the error is returned, so nothing is left
/// half moved.
pub(super) fn move_all(moves: &[(PathBuf, PathBuf)]) -> std::io::Result<()> {
    let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
    for m in moves {
        let (from, to) = m;
        if !from.try_exists()? {
            continue;
        }
        if let Err(e) = move_path(from, to) {
            for (from, to) in done.into_iter().rev() {
                let _ = move_path(to, from);
            }
            return Err(e);
        }
        done.push(m);
    }
    Ok(())
}
