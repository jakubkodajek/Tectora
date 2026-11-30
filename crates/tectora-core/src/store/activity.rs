//! The change log: [`ActivityEntry`], reading, appending and trimming the log, and the
//! history items the app shows.

use super::*;

/// A change-log entry as the app's history shows it
/// ([`Store::activity_items`]).
#[derive(Debug, Clone, Serialize)]
pub struct ActivityItem {
    pub ts_ms: u64,
    pub actor: String,
    pub summary: String,
    pub changes: Vec<Change>,
    /// For the engine's recalculation of the stored result: the offer's
    /// figures against the new ones (audit UX-702a/b).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refreshed: Option<RefreshFigures>,
    /// For a revert: the time of the oldest entry it undid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undid_from: Option<u64>,
    /// For "offer result restored": the engine's entry it put back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restores: Option<u64>,
    /// The AI's reason at the end of the summary ([`ActivityEntry::reason`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What Tectora itself wrote the entry as ([`ActivityEntry::kind`]);
    /// `null` for a change, always sent: the app translates a summary only
    /// by it and never by its words (audit 2026-11-24 ARCH-1601).
    pub kind: Option<EntryKind>,
    /// A later revert undid it (`undone_by`): the history mutes it, and
    /// Revert is drawn on the newest entry that stands, the one the core
    /// undoes (audit 2026-11-23 UX-1505, UI-1501). Absent when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
    /// The entry created the job (it has no version before it): there is
    /// nothing to revert it to, so the AI tab draws no Revert on it and
    /// Revert all stops after it (audit 2026-11-24 HUNT-1601). Absent when
    /// false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub created: bool,
    /// For a revert: the times of the changes it took out (they stood just
    /// before it), oldest first, at most [`EFFECT_LISTED`]; the history
    /// says what happened to the AI's change by these, never by the words
    /// of a chain of reverts (audit 2026-11-24 UX-1701, design C). Absent
    /// for an entry that is no revert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub took_out: Option<Vec<u64>>,
    /// For a revert: how many changes it took out (`took_out` is capped).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub took_out_count: Option<usize>,
    /// For a revert: the times of the changes it put back (a take-back of
    /// a revert), oldest first, at most [`EFFECT_LISTED`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put_back: Option<Vec<u64>>,
    /// For a revert: how many changes it put back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put_back_count: Option<usize>,
}

/// How many entry times [`ActivityItem::took_out`] and
/// [`ActivityItem::put_back`] list.
pub const EFFECT_LISTED: usize = 20;

/// What a change-log entry is when Tectora itself wrote it as more than a
/// change: known from the entry's fields, never from its words, which an
/// AI writes freely (audit 2026-11-23 ARCH-1401: an AI save summarised
/// `Reverted: …` was shown and reverted as a revert).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// A revert: it undid the entries from `undid_from` on.
    Revert,
    /// The offer's own result put back ([`Store::restore_offer_result`]).
    Restore,
    /// The engine's recalculation of the stored result.
    Refresh,
}

/// An activity entry without the stored previous version.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityInfo {
    pub ts_ms: u64,
    pub actor: String,
    pub summary: String,
    /// [`ActivityEntry::kind`]: the library card translates by it alone.
    /// Always sent, `null` for a change (audit 2026-11-24 ARCH-1601).
    #[serde(default)]
    pub kind: Option<EntryKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub ts_ms: u64,
    /// `user` for the desktop app, otherwise the AI client's name.
    pub actor: String,
    /// One sentence on what was done and why.
    pub summary: String,
    /// The project before this change (`None` when it was created).
    pub before: Option<Project>,
    /// What this change did, computed when it was saved.
    #[serde(default)]
    pub changes: Vec<Change>,
    /// The project this change saved. A revert merges the inverse of the
    /// change onto the current file with it as the base, so edits saved
    /// later without a log entry (the app's autosave) are kept. `None` in
    /// entries written by Tectora 0.5 and older.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Project>,
    /// For a revert: the time of the oldest entry it undid (it undid that
    /// one and every later one). Lets "revert the latest change" step past
    /// what a revert already undid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undid_from: Option<u64>,
    /// For "offer result restored" ([`Store::restore_offer_result`]): the
    /// time of the engine's recalculation entry whose old result it put
    /// back. Such an entry changes the stored result only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restores: Option<u64>,
    /// The reason an AI gave for a revert or a put-back of the offer's
    /// figures, as it ends the summary (` (reason: <reason>)`): the app
    /// shows the core's sentence in the user's language and the reason
    /// as it is, without parsing the summary, whose texts are free (audit
    /// 2026-11-23 HUNT-904). The summary keeps it for older readers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl ActivityEntry {
    /// The user's own "offer result restored": it touches the stored
    /// result only, so it neither ends an AI review nor counts in one, and
    /// a revert of other entries leaves it alone.
    /// Written by this user or, received with a bundle, by its sender
    /// ([`RECEIVED_USER_ACTOR`]).
    fn by_a_user(&self) -> bool {
        self.actor == USER_ACTOR || self.actor == RECEIVED_USER_ACTOR
    }

    pub(super) fn user_restore(&self) -> bool {
        self.restores.is_some() && self.by_a_user()
    }

    pub fn info(&self) -> ActivityInfo {
        ActivityInfo {
            ts_ms: self.ts_ms,
            actor: self.actor.clone(),
            summary: self.summary.clone(),
            kind: self.kind(),
        }
    }

    /// What Tectora wrote this entry as, from its fields: a put-back
    /// names the recalculation it put back (`restores`), a revert the
    /// entry it undid from (`undid_from`), and a recalculation is the
    /// engine's (also one received with a bundle). A summary's words count
    /// only for the user's own reverts logged before reverts recorded
    /// `undid_from` (Tectora 0.8.0 and older): an MCP client never logs as
    /// the user (audit 2026-11-23 ARCH-1401). `None` for a change.
    pub fn kind(&self) -> Option<EntryKind> {
        if self.restores.is_some() {
            Some(EntryKind::Restore)
        } else if self.undid_from.is_some() || self.legacy_user_revert() > 0 {
            Some(EntryKind::Revert)
        } else if (self.actor == ENGINE_ACTOR || self.actor == RECEIVED_ENGINE_ACTOR)
            && self.summary.starts_with(crate::snapshot::REFRESHED_PREFIX)
        {
            Some(EntryKind::Refresh)
        } else {
            None
        }
    }

    /// How many entries before it this entry undid when it is the user's
    /// revert of a Tectora that did not record `undid_from` yet, told by
    /// its sentence ([`reverted_count`]); 0 for every other entry.
    pub(super) fn legacy_user_revert(&self) -> usize {
        if self.undid_from.is_none() && self.restores.is_none() && self.by_a_user() {
            reverted_count(&self.summary)
        } else {
            0
        }
    }
}

/// Entries of a change log's bytes: one torn or invalid line (an
/// interrupted write) costs that line only, not the whole history (ERR-005).
fn parse_log(bytes: &[u8]) -> Vec<ActivityEntry> {
    bytes
        .split(|&b| b == b'\n')
        .filter_map(|l| serde_json::from_slice(l).ok())
        .collect()
}

/// A change log as read before a save adds an entry.
pub(super) struct LogRead {
    path: PathBuf,
    /// Whether anything is at the path (also a pipe or a link).
    there: bool,
    /// Its entries in the read window (all of a log within the bounds).
    pub(super) entries: Vec<ActivityEntry>,
}

/// How to take an appended entry out of the change log again when the job
/// file then could not be written (ERR-008).
#[must_use]
pub(super) enum LogUndo {
    /// Cut the file back to its old length, so no entry before it is lost
    /// (ARCH-401: the log was written back from what was read, which
    /// dropped every entry outside the read window).
    Truncate(PathBuf, u64),
    /// There was no log.
    Remove(PathBuf),
}

impl LogUndo {
    pub(super) fn apply(self) -> std::io::Result<()> {
        match self {
            LogUndo::Truncate(path, len) => {
                open_regular_for_write(&path, fs::OpenOptions::new().write(true))?.set_len(len)
            }
            LogUndo::Remove(path) => fs::remove_file(path),
        }
    }
}

/// The text of the change log `entries` (oldest first) trimmed to the
/// newest [`ACTIVITY_KEEP`] entries and `window` bytes ([`Store::trimmed_log`]).
/// The newest entry is always kept, even alone over the window.
pub(crate) fn trim_log(entries: &[ActivityEntry], window: u64) -> String {
    let n = entries.len();
    // Only the entries that can be kept are written out.
    let from = n.saturating_sub(ACTIVITY_KEEP);
    let lines: Vec<String> = entries[from..]
        .iter()
        .map(|e| serde_json::to_string(e).unwrap_or_default())
        .collect();
    let mut bytes: usize = lines.iter().map(|l| l.len() + 1).sum();
    let mut cut = 0;
    while cut + 1 < lines.len() && bytes as u64 > window {
        bytes -= lines[cut].len() + 1;
        cut += 1;
    }
    let mut text = String::with_capacity(bytes);
    for l in &lines[cut..] {
        if !l.is_empty() {
            text.push_str(l);
            text.push('\n');
        }
    }
    text
}

impl Store {
    /// The change log of `id` as the app's history shows it, newest first
    /// ([`Store::history`] with [`refresh_figures`]).
    pub fn activity_items(&self, id: &str) -> Vec<ActivityItem> {
        let log = self.history(id);
        let ranges = revert_ranges(&log);
        let by = undone_by(&log, &ranges);
        let marks: Vec<bool> = (0..log.len())
            .map(|i| marked_undone(&ranges, &by, i))
            .collect();
        // The history keeps at most `ACTIVITY_KEEP` entries: a walk each.
        let times = |ks: &[usize]| -> Vec<u64> {
            ks.iter()
                .take(EFFECT_LISTED)
                .map(|&k| log[k].ts_ms)
                .collect()
        };
        let effects: Vec<_> = (0..log.len())
            .map(|i| {
                logged_effect(&log, &ranges, i)
                    .map(|(out, back)| (times(&out), out.len(), times(&back), back.len()))
            })
            .collect();
        let mut out: Vec<ActivityItem> = log
            .into_iter()
            .zip(marks)
            .zip(effects)
            .map(|((e, undone), effect)| ActivityItem {
                took_out: effect.as_ref().map(|f| f.0.clone()),
                took_out_count: effect.as_ref().map(|f| f.1),
                put_back: effect.as_ref().map(|f| f.2.clone()),
                put_back_count: effect.as_ref().map(|f| f.3),
                undone,
                created: e.before.is_none(),
                refreshed: refresh_figures(&e),
                kind: e.kind(),
                ts_ms: e.ts_ms,
                actor: e.actor,
                summary: e.summary,
                changes: e.changes,
                undid_from: e.undid_from,
                restores: e.restores,
                reason: e.reason,
            })
            .collect();
        out.reverse();
        out
    }

    /// The change log of `id` as [`Store::activity`] reads it, with what
    /// is needed to add an entry and to take it out again.
    pub(super) fn read_log(&self, id: &str) -> Result<LogRead, StoreError> {
        let path = self.activity_path(id)?;
        let entries = read_newest_lines(&path, self.activity_window)
            .map(|b| parse_log(&b))
            .unwrap_or_default();
        Ok(LogRead {
            there: fs::symlink_metadata(&path).is_ok(),
            path,
            entries,
        })
    }

    /// Appends `entry` to the change log read as `log`. Returns how to take
    /// it out again, and the entries to trim the log to once the change is
    /// saved: the log is kept to [`ACTIVITY_KEEP`] entries and to the read
    /// window in bytes, whatever the size of one entry, so every entry kept
    /// is read again and the log never grows without bound (audit
    /// 2026-11-22 ARCH-401: past the window it was never trimmed).
    pub(super) fn append_activity(
        &self,
        id: &str,
        mut entry: ActivityEntry,
        log: LogRead,
    ) -> Result<(LogUndo, Option<Vec<ActivityEntry>>), StoreError> {
        self.library_present()?;
        // A summary is one sentence for the user (ARCH-105).
        entry.summary = crate::edit::capped(&entry.summary, crate::edit::MAX_SUMMARY_CHARS);
        let io = |e| StoreError::io(Some(id), e);
        own_folder(&self.activity_dir()).map_err(io)?;
        let path = log.path.clone();
        let line = serde_json::to_string(&entry).map_err(|e| io(e.into()))?;
        let mut f = open_regular_for_write(
            &path,
            fs::OpenOptions::new().create(true).append(true).read(true),
        )
        .map_err(io)?;
        let old_len = f.metadata().map_err(io)?.len();
        // A torn last line (no newline) would swallow this entry too.
        let torn = {
            use std::io::{Read, Seek};
            let mut last = [0u8; 1];
            old_len > 0
                && f.seek(std::io::SeekFrom::End(-1)).is_ok()
                && f.read_exact(&mut last).is_ok()
                && last[0] != b'\n'
        };
        let undo = if old_len == 0 && !log.there {
            LogUndo::Remove(path)
        } else {
            LogUndo::Truncate(path, old_len)
        };
        let written = (|| {
            if torn {
                writeln!(f)?;
            }
            writeln!(f, "{line}")?;
            sync_file(&f)
        })();
        if let Err(e) = written {
            let _ = undo.apply();
            return Err(io(e));
        }
        let len = f.metadata().map_or(u64::MAX, |m| m.len());
        // Trimmed when there are too many entries, or when the file is
        // longer than what is read of it.
        let trim = (log.entries.len() >= ACTIVITY_KEEP || len > self.activity_window).then(|| {
            let mut entries = log.entries;
            entries.push(entry);
            entries
        });
        Ok((undo, trim))
    }

    /// The text of the change log `entries` (oldest first, the new one
    /// last) trimmed to [`ACTIVITY_KEEP`] entries and the read window.
    pub(super) fn trimmed_log(&self, entries: &[ActivityEntry]) -> String {
        // The review keeps its own copy of the settled job (its baseline,
        // ADR 0007): nothing of the log is kept in place for it.
        trim_log(entries, self.activity_window)
    }

    /// Recorded changes of a project, oldest first.
    pub fn activity(&self, id: &str) -> Vec<ActivityEntry> {
        #[cfg(test)]
        LOG_READS.with(|n| n.set(n.get() + 1));
        let Ok(path) = self.activity_path(id) else {
            return Vec::new();
        };
        // Read bytes, not a string: one torn or invalid line (an interrupted
        // write) must cost that line only, not the whole history (ERR-005).
        // Bounded, and never blocked by a pipe in its place (ARCH-301).
        let Ok(bytes) = read_newest_lines(&path, self.activity_window) else {
            return Vec::new();
        };
        parse_log(&bytes)
    }

    /// The change log of `id` as the app's history and MCP `get_history`
    /// show it: [`Store::activity`] as the next save keeps it, at most
    /// [`ACTIVITY_KEEP`] entries. A longer log (another program wrote it)
    /// froze the job's AI panel and flooded an AI client (ARCH-503).
    pub fn history(&self, id: &str) -> Vec<ActivityEntry> {
        let log = self.activity(id);
        if log.len() <= ACTIVITY_KEEP {
            return log;
        }
        parse_log(self.trimmed_log(&log).as_bytes())
    }
}
