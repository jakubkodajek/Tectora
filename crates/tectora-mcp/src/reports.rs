//! Sending queued bug reports: the glue between the core's outbox (no
//! network) and the relay client. Used by the MCP tools and by the app.

use std::path::Path;

use serde_json::Value;
use tectora_core::outbox::{DrainResult, Outbox, Receipt, SendFailure};
use tectora_core::store::now_ms;
pub use tectora_relay::{Config, Timeouts};

/// What the MCP tools wait for one request: an AI client has no background
/// thread to finish the upload later, so the deadline stays fixed.
pub const MCP_TIMEOUTS: Timeouts = Timeouts {
    connect: std::time::Duration::from_secs(15),
    total: std::time::Duration::from_secs(60),
    sized: false,
};

/// What one MCP `send_bug_reports` call may take in all: an upload starts
/// only while its whole fixed deadline ([`MCP_TIMEOUTS`]) still fits in it
/// (ARCH-003 of review 2026-12-12), so the first one always starts and a
/// next one only when the earlier ones were quick.
pub const MCP_BUDGET: std::time::Duration = std::time::Duration::from_secs(75);

/// The least time left in a run's budget for which an upload with a sized
/// deadline (the app) still starts: below it the run ends (`NotStarted`).
pub const MIN_START: std::time::Duration = std::time::Duration::from_secs(2);

/// Told the file name of a report right before its upload begins (its
/// claim is held then, so the list shows it `sending`): the app announces
/// it with `report-outbox`.
pub type OnStart<'a> = Option<&'a dyn Fn(&str)>;

fn sender<'a>(
    cfg: &'a Config,
    t: Timeouts,
    budget: Option<std::time::Duration>,
    issue: &'a mut Option<String>,
    on_start: OnStart<'a>,
) -> impl FnMut(&Value, &Path) -> Result<Receipt, SendFailure> + 'a {
    let started = std::time::Instant::now();
    move |job: &Value, zip: &Path| {
        let id = job["id"].as_str().unwrap_or("");
        let name = job["file_name"].as_str().unwrap_or("");
        if let Some(b) = budget {
            // The budget decides whether an upload starts, never cuts a
            // started one short: a deadline cut by the caller's time would
            // fail as the report's own `offline`, with a backoff, after a
            // try it never fairly had (ARCH-003 of review 2026-12-12). A
            // fixed deadline (MCP: the caller waits) must fit whole in what
            // is left; a sized one (the app sends in the background, its
            // deadline is raised to the report's size) starts while at
            // least MIN_START is left. Nothing was tried, so nothing
            // failed: the report stays as it was (BUG-1 of the send review).
            let left = b.saturating_sub(started.elapsed());
            let need = if t.sized {
                MIN_START
            } else {
                t.total.max(MIN_START)
            };
            if left < need {
                return Err(SendFailure::NotStarted);
            }
        }
        if let Some(f) = on_start {
            f(name);
        }
        let began = std::time::Instant::now();
        let result = tectora_relay::send_with(cfg, id, name, &job["meta"], zip, t);
        if let Err(e) = &result {
            // What the outbox logs is only the code; this line says why and
            // how big, so a report that never arrives can be explained from
            // the colleague's log.
            let kb = std::fs::metadata(zip).map_or(0, |m| m.len()) / 1024;
            tectora_core::applog::line(
                "WARN",
                &format!(
                    "relay: {} ({}) after {} s, {} KB",
                    e.code(),
                    e.detail(),
                    began.elapsed().as_secs(),
                    kb
                ),
            );
        }
        match result {
            Ok(r) => {
                *issue = r.issue_url.clone();
                Ok(Receipt {
                    file_id: r.file_id,
                    issue_url: r.issue_url,
                })
            }
            Err(e) => {
                let code = e.code().to_string();
                Err(if e.permanent() {
                    SendFailure::Permanent { code }
                } else {
                    SendFailure::Retry {
                        code,
                        after_s: e.retry_after_s(),
                    }
                })
            }
        }
    }
}

/// Sends what is due (everything, also failed and local reports, with
/// `force`: Send now). `budget` bounds the whole run. A report an AI made
/// (`held`) is never sent by it: that is [`send_confirmed`]'s.
pub fn drain(
    outbox: &Outbox,
    cfg: &Config,
    force: bool,
    t: Timeouts,
    budget: Option<std::time::Duration>,
) -> DrainResult {
    drain_announced(outbox, cfg, force, t, budget, None)
}

/// [`drain`] that calls `on_start` as each upload begins.
pub fn drain_announced(
    outbox: &Outbox,
    cfg: &Config,
    force: bool,
    t: Timeouts,
    budget: Option<std::time::Duration>,
    on_start: OnStart<'_>,
) -> DrainResult {
    let mut issue = None;
    outbox.drain(
        now_ms(),
        force,
        &mut sender(cfg, t, budget, &mut issue, on_start),
    )
}

/// The colleague's Send in the app: every queued report (`only` = one of
/// them), the ones an AI made (`held`) included. Never for an MCP tool. The
/// app's Send now passes no `only` to [`drain`] instead: a held report goes
/// only by its row's Send (owner decision 4, round 23).
pub fn send_confirmed(
    outbox: &Outbox,
    cfg: &Config,
    only: Option<&str>,
    t: Timeouts,
    budget: Option<std::time::Duration>,
) -> DrainResult {
    send_confirmed_announced(outbox, cfg, only, t, budget, None)
}

/// [`send_confirmed`] that calls `on_start` as each upload begins.
pub fn send_confirmed_announced(
    outbox: &Outbox,
    cfg: &Config,
    only: Option<&str>,
    t: Timeouts,
    budget: Option<std::time::Duration>,
    on_start: OnStart<'_>,
) -> DrainResult {
    let mut issue = None;
    outbox.drain_as(
        only,
        now_ms(),
        true,
        true,
        &mut sender(cfg, t, budget, &mut issue, on_start),
    )
}

/// What the app waits for one request.
pub const APP_TIMEOUTS: Timeouts = Timeouts::DEFAULT;

/// How long the app's background drain waits after a pass that ran.
pub const DRAIN_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// How long it waits when the drain lock was busy (Send now holds it) or
/// its run left due reports unstarted: short, so a report queued meanwhile
/// goes right after the running send, and never a busy loop.
pub const DRAIN_RETRY: std::time::Duration = std::time::Duration::from_secs(2);

/// The app's background drain thread, without the app: waits `first`, then
/// runs `step` again and again, each time waiting what the step returned
/// (cut short when `wake` gets a message: a report was queued, or Send now
/// left due reports for it). `step` gives the result of
/// `std::panic::catch_unwind` around one [`drain_pass`]: a pass that
/// panicked is logged and followed by the full [`DRAIN_EVERY`], never a
/// quick retry. A wake channel with no sender left is a plain timer, never
/// a busy loop. Returns when `keep_going` says no (tests; the app's thread
/// runs for the life of the app). Kept here so it is tested (TEST-001 of
/// review 2026-12-12): the app's shell only wires it.
pub fn drain_loop(
    wake: &std::sync::mpsc::Receiver<()>,
    first: std::time::Duration,
    mut step: impl FnMut() -> std::thread::Result<std::time::Duration>,
    keep_going: impl Fn() -> bool,
) {
    let wait = |d: std::time::Duration| match wake.recv_timeout(d) {
        Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(d),
    };
    wait(first);
    while keep_going() {
        let next = match step() {
            Ok(d) => d,
            Err(_) => {
                tectora_core::applog::line("ERROR", "the report drain pass panicked");
                DRAIN_EVERY
            }
        };
        if !keep_going() {
            break;
        }
        wait(next);
    }
}

/// One pass of the app's background drain: when this build can send and a
/// report waits or failed, a non-forced run under the drain lock
/// ([`locked_pass`], `budget` for the whole run, `on_start` as each upload
/// begins); then `emit` gets the counts when the pass sent or tried
/// something (also when the counts stayed: the UI tells the outcome of the
/// report it handed over) or when they changed since `last`; never counts
/// from an outbox that cannot be read. Returns how
/// long the thread waits before the next pass.
#[allow(clippy::too_many_arguments)]
pub fn drain_pass<T>(
    outbox: &Outbox,
    cfg: Option<&Config>,
    lock: &std::sync::Mutex<T>,
    t: Timeouts,
    budget: std::time::Duration,
    on_start: OnStart<'_>,
    last: &mut Option<tectora_core::outbox::Counts>,
    emit: &dyn Fn(tectora_core::outbox::Counts),
) -> std::time::Duration {
    // An outbox that cannot be read is no empty queue: nothing runs and
    // nothing is told (zeros would take the count beside the button away).
    let Ok(counts) = outbox.try_counts() else {
        return DRAIN_EVERY;
    };
    let mut next = DRAIN_EVERY;
    let mut ran = false;
    if let Some(cfg) = cfg
        && counts.waiting + counts.failed > 0
    {
        let (r, wait) = locked_pass(lock, || {
            drain_announced(outbox, cfg, false, t, Some(budget), on_start)
        });
        next = wait;
        ran = r.is_some_and(|r| r.sent > 0 || r.last_error.is_some());
    }
    if let Ok(counts) = outbox.try_counts()
        && (ran || *last != Some(counts))
    {
        *last = Some(counts);
        emit(counts);
    }
    next
}

/// One pass of the app's background drain under its drain lock: `pass`
/// runs only when the lock is free (a poisoned one is taken over). Returns
/// its result (`None`: the lock was busy, nothing ran) and how long the
/// drain thread waits before the next pass (a new report still wakes it
/// earlier). Kept here, not in the app's shell, so it is tested.
pub fn locked_pass<T>(
    lock: &std::sync::Mutex<T>,
    pass: impl FnOnce() -> DrainResult,
) -> (Option<DrainResult>, std::time::Duration) {
    let _one_at_a_time = match lock.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return (None, DRAIN_RETRY),
    };
    let r = pass();
    let wait = if r.not_started > 0 {
        DRAIN_RETRY
    } else {
        DRAIN_EVERY
    };
    (Some(r), wait)
}
