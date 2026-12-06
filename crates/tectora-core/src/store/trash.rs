//! The library's trash: deleting, restoring and pruning jobs.

use super::*;

/// A deleted job or a removed attachment, kept in the library's trash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashEntry {
    /// Folder name in `.trash`; pass it to [`Store::restore`].
    pub entry: String,
    /// The job (deleted, or the one the file was attached to).
    pub id: String,
    /// The job's name when it was deleted.
    pub name: String,
    /// The attachment's name when only a file was removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub ts_ms: u64,
    /// `user` for the desktop app, otherwise the AI client's name.
    pub actor: String,
    /// One sentence on why it was deleted.
    pub summary: String,
    /// For a removed file: the trash entry of its job, while that job is
    /// deleted too. Its id may then be taken by a new job, which must not
    /// receive the file (audit 2026-11-15 HUNTIO-011).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_in_trash: Option<String>,
}

impl Store {
    /// Moves job `id` with its history and attached files to the library's
    /// trash (`.trash/<entry>/`), noting who deleted it and why, so it can
    /// be restored ([`Store::restore`]). Trash older than
    /// [`TRASH_KEEP_DAYS`] is removed for good at the same time.
    pub fn delete(&self, id: &str, actor: &str, summary: &str) -> Result<TrashEntry, StoreError> {
        let path = self.path(id)?;
        if !path.is_file() {
            return Err(StoreError::NotFound(id.to_string()));
        }
        // A damaged job can be deleted too, it just has no name to show.
        let name = self.load(id).map(|p| p.name).unwrap_or_default();
        let io = |e| StoreError::io(Some(id), e);
        // No save of this job lands while it is moved.
        let _lock = self.lock(id)?;
        // An AI may not delete a job while it is checked (ADR 0011).
        self.gate_locked(id, actor)?;
        // Its files are moved only from the library's own folder (ARCH-602).
        self.own_files_folders(id).map_err(io)?;
        let (entry, folder) = self.new_trash_folder(id).map_err(io)?;
        // Everything or nothing: the attached files first (on Windows a
        // drawing open in a viewer keeps its folder from moving), the
        // project file last. A part left behind would show up on the next
        // job of the same name, or be missing when the job is restored
        // (ERR-005).
        let mut moves = vec![
            (self.files_dir(id)?, folder.join("files")),
            (self.activity_path(id)?, folder.join("activity.jsonl")),
            (self.review_path(id)?, folder.join("review.json")),
            (self.result_origin_path(id)?, folder.join("result.json")),
            (self.baseline_path(id)?, folder.join("baseline.json")),
            (self.check_path(id)?, folder.join("check.json")),
            (
                self.check_notice_path(id)?,
                folder.join("check.notice.json"),
            ),
        ];
        // The kept copies of damaged check files (fix-m1 BUG-6).
        let prefix = format!("{id}.");
        for n in self.damaged_check_copies(id) {
            let short = n.strip_prefix(&prefix).unwrap_or(&n).to_string();
            moves.push((self.activity_dir().join(&n), folder.join(short)));
        }
        moves.push((path, folder.join(format!("{id}.{EXTENSION}"))));
        let info = TrashEntry {
            entry,
            id: id.to_string(),
            name,
            file: None,
            ts_ms: now_ms(),
            actor: actor.to_string(),
            summary: summary.to_string(),
            job_in_trash: None,
        };
        // The note first: a job moved to the trash can always be restored.
        let noted = self.write_trash_info(&folder, &info);
        if let Err(e) = noted.and_then(|()| move_all(&moves)) {
            let _ = fs::remove_file(folder.join(TRASH_INFO));
            // Only an empty folder goes: whatever could not be moved back
            // stays there rather than being lost.
            let _ = fs::remove_dir(&folder);
            return Err(io(e));
        }
        // Files removed from this job earlier now belong to the deleted job.
        self.relink_removed_files(
            |e| e.id == id && e.job_in_trash.is_none(),
            |e| {
                e.job_in_trash = Some(info.entry.clone());
            },
        );
        self.prune_trash();
        Ok(info)
    }

    /// Rewrites the notes of the removed files `pick` selects.
    fn relink_removed_files(
        &self,
        pick: impl Fn(&TrashEntry) -> bool,
        change: impl Fn(&mut TrashEntry),
    ) {
        for mut e in self.trash() {
            if e.file.is_some() && pick(&e) {
                change(&mut e);
                let _ = self.write_trash_info(&self.trash_dir().join(&e.entry), &e);
            }
        }
    }

    /// Removes job `id`, its history and files for good (a half-imported
    /// bundle that never was the user's job).
    pub(crate) fn purge(&self, id: &str) -> Result<(), StoreError> {
        fs::remove_file(self.path(id)?).map_err(|e| StoreError::io(Some(id), e))?;
        let _ = fs::remove_file(self.activity_path(id)?);
        let _ = fs::remove_file(self.review_path(id)?);
        if self.own_files_folders(id).is_ok() {
            let _ = fs::remove_dir_all(self.files_dir(id)?);
        }
        if let Ok(p) = self.result_origin_path(id) {
            let _ = fs::remove_file(p);
        }
        if let Ok(p) = self.baseline_path(id) {
            let _ = fs::remove_file(p);
        }
        if let Ok(p) = self.check_path(id) {
            let _ = fs::remove_file(p);
        }
        if let Ok(p) = self.check_notice_path(id) {
            let _ = fs::remove_file(p);
        }
        for n in self.damaged_check_copies(id) {
            let _ = fs::remove_file(self.activity_dir().join(n));
        }
        // Its lock file too (ARCH-008). Where another process still holds
        // it (Windows), it stays and the next job of that id reuses it.
        let _ = fs::remove_file(self.activity_dir().join(format!("{id}.lock")));
        Ok(())
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.dir.join(TRASH_DIR)
    }

    /// A new, empty folder in the trash for a deletion from job `id`.
    pub(super) fn new_trash_folder(&self, id: &str) -> std::io::Result<(String, PathBuf)> {
        let base = format!("{}-{id}", now_ms());
        for n in 1..1000 {
            let entry = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            let folder = self.trash_dir().join(&entry);
            own_folder(&self.trash_dir())?;
            match fs::create_dir(&folder) {
                Ok(()) => return Ok((entry, folder)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::other("too many deletions at once"))
    }

    pub(super) fn write_trash_info(&self, folder: &Path, info: &TrashEntry) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
        write_atomic(&folder.join(TRASH_INFO), &text)
    }

    /// The trash folder `entry`, if it is one (a plain name inside `.trash`).
    fn trash_folder(&self, entry: &str) -> Option<(PathBuf, TrashEntry)> {
        if !valid_file_name(entry) {
            return None;
        }
        let folder = self.trash_dir().join(entry);
        // Only real folders in a real trash: a link there would bring files
        // from outside into a job, or let pruning delete them (HUNT-503).
        if !(is_own_folder(&self.trash_dir()) && is_own_folder(&folder)) {
            return None;
        }
        let text = read_regular(&folder.join(TRASH_INFO), MAX_SMALL_FILE).ok()?;
        let mut info: TrashEntry = serde_json::from_slice(&text).ok()?;
        // The folder name is what restores it, whatever the file says.
        info.entry = entry.to_string();
        valid_id(&info.id).then_some((folder, info))
    }

    /// Deleted jobs and removed files in the trash, newest first.
    pub fn trash(&self) -> Vec<TrashEntry> {
        if !is_own_folder(&self.trash_dir()) {
            return Vec::new();
        }
        let mut out: Vec<TrashEntry> = fs::read_dir(self.trash_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|name| self.trash_folder(&name).map(|(_, info)| info))
            .collect();
        out.sort_by(|a, b| b.ts_ms.cmp(&a.ts_ms).then(b.entry.cmp(&a.entry)));
        out
    }

    /// Removes trash folders older than [`TRASH_KEEP_DAYS`] for good.
    pub(super) fn prune_trash(&self) {
        let keep_ms = TRASH_KEEP_DAYS * 24 * 3600 * 1000;
        let now = now_ms();
        for e in self.trash() {
            if now.saturating_sub(e.ts_ms) > keep_ms {
                let _ = fs::remove_dir_all(self.trash_dir().join(&e.entry));
            }
        }
    }

    /// Brings a deleted job (with its history and files) or a removed file
    /// back from the trash; returns the job's id. A job whose id was taken
    /// in the meantime comes back under a new id, a file under a free name.
    pub fn restore(&self, entry: &str) -> Result<String, StoreError> {
        self.restore_as(entry, USER_ACTOR)
    }

    /// The job a removed file of the trash goes back into; `None` for a
    /// deleted job (it comes back as a job of its own) or no such entry.
    pub fn trash_file_job(&self, entry: &str) -> Option<String> {
        self.trash_folder(entry)
            .filter(|(_, info)| info.file.is_some())
            .map(|(_, info)| info.id)
    }

    /// [`Store::restore`] by `actor`: a removed file does not go back into
    /// a job an AI may not change now (`check_open`, `fix_rounds_used`),
    /// decided under the job's lock (ARCH-003). The user is never gated.
    pub fn restore_as(&self, entry: &str, actor: &str) -> Result<String, StoreError> {
        let (folder, info) = self
            .trash_folder(entry)
            .ok_or_else(|| StoreError::NotFound(entry.to_string()))?;
        let io = |e| StoreError::io(Some(&info.id), e);
        if let Some(name) = &info.file {
            let _lock = self.lock(&info.id)?;
            self.gate_locked(&info.id, actor)?;
            // Its job is deleted (another job may have its id now): the job
            // has to come back first.
            if info.job_in_trash.is_some() || !self.exists(&info.id) {
                return Err(StoreError::NotFound(info.id.clone()));
            }
            let src = folder.join("files").join(name);
            // The free name is taken by an empty file the move replaces.
            let (reserved, used) =
                self.reserve_attachment_name(&info.id, name)
                    .map_err(|e| StoreError::Io {
                        id: Some(info.id.clone()),
                        kind: if e.code == "foreign_entry" {
                            IoKind::Foreign
                        } else {
                            IoKind::Other
                        },
                        detail: e.detail,
                    })?;
            drop(reserved);
            let dest = self.files_dir(&info.id)?.join(&used);
            if let Err(e) = move_path(&src, &dest) {
                let _ = fs::remove_file(&dest);
                return Err(io(e));
            }
            let _ = fs::remove_dir_all(&folder);
            return Ok(info.id);
        }
        if !folder.join(format!("{}.{EXTENSION}", info.id)).is_file() {
            return Err(StoreError::NotFound(entry.to_string()));
        }
        // A new id is picked and taken in one step (see `save`).
        let _creating = self.creation_lock()?;
        not_foreign(&self.dir.join(FILES_DIR)).map_err(io)?;
        let id = if self.id_used(&info.id).map_err(io)? {
            self.free_id(if info.name.is_empty() {
                &info.id
            } else {
                &info.name
            })?
        } else {
            info.id.clone()
        };
        let _lock = self.lock(&id)?;
        // Into the library's own folders, never through a link (HUNT-503).
        own_folder(&self.activity_dir()).map_err(io)?;
        own_folder(&self.dir.join(FILES_DIR)).map_err(io)?;
        // Everything or nothing, the project file last: the app's watcher
        // sees the job when it is whole.
        let mut moves = vec![
            (folder.join("files"), self.files_dir(&id)?),
            (folder.join("activity.jsonl"), self.activity_path(&id)?),
            (folder.join("review.json"), self.review_path(&id)?),
            (folder.join("result.json"), self.result_origin_path(&id)?),
            (folder.join("baseline.json"), self.baseline_path(&id)?),
            (folder.join("check.json"), self.check_path(&id)?),
            (
                folder.join("check.notice.json"),
                self.check_notice_path(&id)?,
            ),
        ];
        // The kept copies of damaged check files (fix-m1 BUG-6), at most
        // as many as are kept.
        let mut copies: Vec<String> = fs::read_dir(&folder)
            .map(|d| {
                d.filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .filter(|n| {
                        n.strip_prefix("check.damaged-")
                            .and_then(|t| t.strip_suffix(".json"))
                            .is_some_and(|t| t.parse::<u64>().is_ok())
                    })
                    .collect()
            })
            .unwrap_or_default();
        copies.sort();
        for n in copies.iter().rev().take(MAX_DAMAGED_KEPT) {
            moves.push((
                folder.join(n),
                self.activity_dir().join(format!("{id}.{n}")),
            ));
        }
        moves.push((
            folder.join(format!("{}.{EXTENSION}", info.id)),
            self.path(&id)?,
        ));
        move_all(&moves).map_err(io)?;
        let _ = fs::remove_dir_all(&folder);
        // Files removed from the job before it was deleted can come back
        // into it again, under the id it has now.
        self.relink_removed_files(
            |e| e.job_in_trash.as_deref() == Some(entry),
            |e| {
                e.id = id.clone();
                e.job_in_trash = None;
            },
        );
        Ok(id)
    }
}
