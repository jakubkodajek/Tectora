//! A job's attachments (its files folder) and copying a job.

use super::*;

/// A file attached to a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    /// Bytes.
    pub size: u64,
    pub modified_ms: u64,
}

impl Store {
    /// [`Store::files_dir`], created when missing; refused when it or
    /// `.files` is a link, so attached drawings never land outside the
    /// library (HUNT-503).
    fn own_files_dir(&self, id: &str) -> Result<PathBuf, FileError> {
        let dir = self.files_dir(id)?;
        let files = self.dir.join(FILES_DIR);
        own_folder(&files).map_err(|e| FileError::io(&files, e))?;
        own_folder(&dir).map_err(|e| FileError::io(&dir, e))?;
        Ok(dir)
    }

    /// Checks that `.files` and `.files/<id>` are each missing or a real
    /// folder ([`not_foreign`]).
    pub(super) fn own_files_folders(&self, id: &str) -> std::io::Result<()> {
        let files = self.dir.join(FILES_DIR);
        not_foreign(&files)?;
        not_foreign(&files.join(id))
    }

    /// Folder of the files attached to job `id`.
    pub fn files_dir(&self, id: &str) -> Result<PathBuf, StoreError> {
        self.path(id)?;
        Ok(self.dir.join(FILES_DIR).join(id))
    }

    /// Whether a file of this name may be attached through the MCP server:
    /// drawings, photos, documents and spreadsheets, also the types that do
    /// not open by one click ([`Store::opens_directly`]).
    pub fn can_attach(name: &str) -> bool {
        const ATTACHABLE: &[&str] = &[
            "pdf", "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "heic", "svg", "txt",
            "csv", "dxf", "dwg", "xlsx", "xls", "ods", "docx", "doc", "odt",
        ];
        // Only the last extension counts: `plan.pdf.exe` is an `.exe`.
        name.rsplit_once('.')
            .map(|(stem, ext)| {
                !stem.is_empty() && ATTACHABLE.contains(&ext.to_ascii_lowercase().as_str())
            })
            .unwrap_or(false)
    }

    /// Whether an attached file may be opened with the system's default app
    /// by one click: drawings, photos and documents that carry no script.
    /// Anything else (`.exe`, `.command`, `.lnk`, `.js`, `.app`, ...) may
    /// have come in a received bundle; extracted by Tectora it carries no
    /// "downloaded from the internet" mark, so the system would run it
    /// without a warning. The same holds for `.svg` (the browser runs its
    /// script) and the legacy `.xls` and `.doc` (macros, and Office opens
    /// them without Protected View), so those, like `.xlsm`, are shown in
    /// their folder instead (ARCH-005). The same on macOS and Windows.
    pub fn opens_directly(name: &str) -> bool {
        const WITH_CODE: &[&str] = &["svg", "xls", "doc"];
        let ext = name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .unwrap_or_default();
        Self::can_attach(name) && !WITH_CODE.contains(&ext.as_str())
    }

    pub fn attachment_path(&self, id: &str, name: &str) -> Result<PathBuf, FileError> {
        if !valid_file_name(name) {
            return Err(FileError::new(
                "invalid_name",
                format!("invalid file name: {name}"),
            ));
        }
        let dir = self.files_dir(id)?;
        // Never a file from where a link points (ARCH-602).
        self.own_files_folders(id)
            .map_err(|e| FileError::io(&dir, e))?;
        let path = dir.join(name);
        // Files are attached under their composed name: a decomposed
        // spelling (copied from macOS Finder) names the same file
        // (HUNT-108).
        let composed = crate::nfc::nfc(name);
        if composed != name && !path.exists() {
            return Ok(self.files_dir(id)?.join(composed.as_ref()));
        }
        Ok(path)
    }

    /// The files attached to job `id`, by name; none when `.files` or
    /// its folder of the job is a link or a file (see
    /// [`Store::try_attachments`]).
    pub fn attachments(&self, id: &str) -> Vec<Attachment> {
        self.try_attachments(id).unwrap_or_default()
    }

    /// [`Store::attachments`], refused with `foreign_entry` when `.files`
    /// or `.files/<id>` is a link or a file: files outside the library are
    /// neither listed, packed into a bundle nor copied (ARCH-602).
    pub fn try_attachments(&self, id: &str) -> Result<Vec<Attachment>, FileError> {
        let dir = self.files_dir(id)?;
        self.own_files_folders(id)
            .map_err(|e| FileError::io(&dir, e))?;
        let mut out: Vec<Attachment> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                (!name.starts_with('.')).then(|| Attachment {
                    size: e.metadata().map_or(0, |m| m.len()),
                    modified_ms: modified_ms(&e.path()),
                    name,
                })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Stores `bytes` as an attachment of job `id` under `name`, or under
    /// `name (2)` etc. when that name is taken. Returns the name used.
    pub fn add_attachment(&self, id: &str, name: &str, bytes: &[u8]) -> Result<String, FileError> {
        if !self.exists(id) {
            return Err(StoreError::NotFound(id.to_string()).into());
        }
        let (mut file, used) = self.reserve_attachment_name(id, name)?;
        let path = self.attachment_path(id, &used)?;
        if let Err(e) = file.write_all(bytes).and_then(|()| sync_file(&file)) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(FileError::io(&path, e));
        }
        Ok(used)
    }

    /// Creates the file `name`, or `name (2)` etc. when job `id` has a file
    /// of that name, and returns it open for writing with the name used.
    /// The file is created only if it does not exist (`create_new`), so two
    /// files of one name added at the same moment, by this process or
    /// another, both keep their bytes (TEST-010).
    pub(super) fn reserve_attachment_name(
        &self,
        id: &str,
        name: &str,
    ) -> Result<(fs::File, String), FileError> {
        // Composed, so one name decomposed (from macOS) and precomposed is
        // one file, never two that look the same (HUNTIO-007).
        let name = crate::nfc::nfc(name.trim()).into_owned();
        let name = name.as_str();
        self.attachment_path(id, name)?;
        self.own_files_dir(id)?;
        let (stem, ext) = match name.rfind('.') {
            Some(i) if i > 0 => (&name[..i], &name[i..]),
            _ => (name, ""),
        };
        for n in 1..=MAX_SAME_NAME {
            let used = if n == 1 {
                name.to_string()
            } else {
                format!("{stem} ({n}){ext}")
            };
            let path = self.attachment_path(id, &used)?;
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => return Ok((file, used)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(FileError::io(&path, e)),
            }
        }
        Err(FileError::new(
            "too_many",
            format!("{name}: more than {MAX_SAME_NAME} files of this name"),
        ))
    }

    /// Copies a file from disk into job `id`'s attachments. Only a regular
    /// file up to [`MAX_ATTACHMENT`] bytes: a folder, a device (`/dev/zero`,
    /// which never ends) or a pipe (`/dev/stdin`, which blocks until the
    /// other end closes) is refused before it is opened (ARCH-001). Only a
    /// type [`Store::can_attach`] takes (`not_attachable`): a bundle import
    /// refuses any other, so the job could no longer be handed over
    /// (HUNTIO-001). The same rule for the app and the MCP server.
    pub fn attach_file(&self, id: &str, src: &Path) -> Result<String, FileError> {
        self.attach_file_as(id, src, USER_ACTOR)
    }

    /// [`Store::attach_file`] by `actor`: an AI may not change the files of
    /// a job while it is checked or handed over (`check_open`,
    /// `fix_rounds_used`), decided under the job's lock while the file is
    /// stored, so a check that starts meanwhile is never passed by
    /// (ARCH-003, BUG-007). The user is never gated.
    pub fn attach_file_as(&self, id: &str, src: &Path, actor: &str) -> Result<String, FileError> {
        let name = src.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            FileError::new("not_a_file", format!("{}: not a file", src.display()))
        })?;
        let file = open_regular(src, MAX_ATTACHMENT)?;
        if !Self::can_attach(name) {
            return Err(FileError::new(
                "not_attachable",
                format!(
                    "{name}: only drawings, photos and documents can be attached (pdf, png, jpg, …, dwg, xlsx, docx)"
                ),
            ));
        }
        let mut bytes = Vec::new();
        std::io::Read::take(file, MAX_ATTACHMENT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| FileError::io(src, e))?;
        if bytes.len() as u64 > MAX_ATTACHMENT {
            return Err(too_large_file(src, MAX_ATTACHMENT));
        }
        let _lock = self.lock(id)?;
        self.gate_locked(id, actor)?;
        self.add_attachment(id, name, &bytes)
    }

    /// Moves attachment `name` of job `id` to the library's trash (see
    /// [`Store::delete`]).
    pub fn remove_attachment(
        &self,
        id: &str,
        name: &str,
        actor: &str,
        summary: &str,
    ) -> Result<TrashEntry, FileError> {
        let path = self.attachment_path(id, name)?;
        // An AI may not take a drawing away from a job under check, decided
        // under the job's lock (ARCH-003).
        let _lock = self.lock(id)?;
        self.gate_locked(id, actor)?;
        if !path.is_file() {
            return Err(FileError::io(
                &path,
                std::io::Error::from(std::io::ErrorKind::NotFound),
            ));
        }
        let job = self.load(id).map(|p| p.name).unwrap_or_default();
        let (entry, folder) = self
            .new_trash_folder(id)
            .map_err(|e| FileError::io(&self.trash_dir(), e))?;
        let dest = folder.join("files");
        let moved = fs::create_dir_all(&dest).and_then(|()| fs::rename(&path, dest.join(name)));
        if let Err(e) = moved {
            let _ = fs::remove_dir_all(&folder);
            return Err(FileError::io(&path, e));
        }
        let info = TrashEntry {
            entry,
            id: id.to_string(),
            name: job,
            file: Some(name.to_string()),
            ts_ms: now_ms(),
            actor: actor.to_string(),
            summary: summary.to_string(),
            job_in_trash: None,
        };
        // Without its note the file could not be found in the trash again:
        // it goes back to the job.
        if let Err(e) = self.write_trash_info(&folder, &info) {
            let _ = fs::rename(dest.join(name), &path);
            let _ = fs::remove_dir_all(&folder);
            return Err(FileError::io(&folder, e));
        }
        self.prune_trash();
        Ok(info)
    }

    /// Copies all attachments of job `from` to job `to`.
    pub fn copy_attachments(&self, from: &str, to: &str) -> Result<(), FileError> {
        for a in self.try_attachments(from)? {
            let path = self.attachment_path(from, &a.name)?;
            let bytes = read_regular(&path, MAX_ATTACHMENT)?;
            self.add_attachment(to, &a.name, &bytes)?;
        }
        Ok(())
    }

    /// Saves `project`, a copy of job `from` (prepared with
    /// [`crate::library::prepare_copy`]), as a new job with the files of
    /// `from` when `with_files`, logged as `actor`'s change `summary` when
    /// `logged` is given. A refused copy leaves nothing behind: the files
    /// are checked before the save, and a new job whose files could not
    /// all be copied is removed again (ARCH-602: each refused try left a
    /// new job). The app and the MCP server copy through it.
    pub fn copy_job(
        &self,
        from: &str,
        project: &Project,
        with_files: bool,
        logged: Option<(&str, &str)>,
    ) -> Result<String, FileError> {
        if with_files {
            self.try_attachments(from)?;
        }
        let id = match logged {
            Some((actor, summary)) => self.save_as(None, project, actor, summary)?,
            None => {
                let id = self.save(None, project)?;
                // The app's Duplicate and new job from this roof carry the
                // source's waiting AI changes with the same banner (owner
                // decision 2 of round 20, UX-1905). An AI's copy is its own
                // new job and waits as one.
                self.copy_review(from, &id, project);
                id
            }
        };
        if with_files && let Err(e) = self.copy_attachments(from, &id) {
            let _ = self.purge(&id);
            return Err(e);
        }
        Ok(id)
    }
}
