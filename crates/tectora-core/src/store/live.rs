//! What AI agents publish they are doing right now (`live.json`).

use super::*;

/// What an AI agent is doing right now, shown live in the app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveStatus {
    pub ts_ms: u64,
    pub actor: String,
    /// Short English description, e.g. "Reading “Rodinný dům”" (logs and
    /// older apps); for a change, the agent's own summary.
    pub message: String,
    pub project_id: Option<String>,
    /// The agent saved `project_id` or asked to show it: the app may open it
    /// (follow mode). Reading or calculating a job does not set it.
    #[serde(default)]
    pub follow: bool,
    /// What the agent is doing, as a code the app translates
    /// ([`LIVE_KINDS`]); `changed` shows `message`, the agent's summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The job or file name the sentence names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The codes of [`LiveStatus::kind`] (the app has a sentence for each, in
/// every UI language: `ai.live.<kind>`).
pub const LIVE_KINDS: [&str; 27] = [
    "changed",
    "settings",
    "browsing",
    "reading",
    "calculating",
    "explaining",
    "comparing",
    "showing",
    "reverted",
    "reverted_changes",
    "put_back",
    "copied",
    "deleted",
    "restored",
    "attached",
    "removed",
    "exported",
    "exported_sheet",
    "imported",
    // An AI prepared a bug report that waits for the colleague's Send
    // (round 22, UX-2103).
    "bug_report",
    // An AI discarded a bug report it made; `name` carries its summary
    // (audit r25 ARCH-2402).
    "bug_report_discarded",
    // The check session (ADR 0011): the checker started a check, reported
    // a finding, finished it; an AI ended an open check.
    "check_started",
    "check_finding",
    "check_finished",
    "check_cancelled",
    // Tectora itself: the user's save, Accept or Revert all is done, but
    // the check file beside the job could not be updated (`name` is the
    // file); AI writes stay refused (fix-r2 G1/G2).
    "check_not_reset",
    // Tectora itself: a damaged check file was kept aside as `name`
    // before a new one was written (fix-m1 BUG-6).
    "check_set_aside",
];

impl Store {
    pub fn set_live(&self, status: &LiveStatus) {
        if self.dir.is_dir()
            && own_folder(&self.activity_dir()).is_ok()
            && let Ok(text) = serde_json::to_string(status)
        {
            let _ = write_atomic(&self.activity_dir().join(LIVE_FILE), &text);
        }
    }

    pub fn live(&self) -> Option<LiveStatus> {
        let text = read_regular(&self.activity_dir().join(LIVE_FILE), MAX_SMALL_FILE).ok()?;
        serde_json::from_slice(&text).ok()
    }
}
