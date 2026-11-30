//! Test instrumentation of the store: thread-local counters and failure switches.

use super::*;

/// The name of a test job whose card calculation fails (TEST-504).
#[cfg(test)]
pub(super) const CARD_FAILS: &str = "test: the card calculation fails";

#[cfg(test)]
thread_local! {
    /// Paths whose move fails in this test thread, as a file open in another
    /// program makes it fail on Windows.
    pub(super) static FAIL_MOVE: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Files synced to disk by this test thread.
    pub(super) static SYNCED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// Job files read by this thread ([`read_job_text`]), for tests of how
    /// often a save reads the file (ARCH-504).
    pub(super) static JOB_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// Entries the review's walks of a change log looked at on this thread,
    /// for tests that they stay linear in the log's length (audit
    /// 2026-11-24 ARCH-1801).
    pub(super) static LOG_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// How often [`Store::activity`] read a change log on this thread, for
    /// tests of what reads it (ARCH-1002).
    pub(super) static LOG_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Store {
    /// The same store reading at most `bytes` of a change log, for tests
    /// of logs longer than [`MAX_ACTIVITY_FILE`].
    #[cfg(test)]
    pub(super) fn with_activity_window(mut self, bytes: u64) -> Self {
        self.activity_window = bytes;
        self
    }
}
