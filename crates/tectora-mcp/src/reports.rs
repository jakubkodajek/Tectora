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
        let mut t = t;
        if let Some(b) = budget {
            // The whole run stays within the budget: what is left is the
            // time of this send, and none left ends the run.
            let left = b.saturating_sub(started.elapsed());
            // A sized deadline (the app) is raised again to what the
            // report's size needs: the budget decides whether a send
            // starts, never cuts a started upload short.
            // Nothing was tried, so nothing failed: the report stays as it
            // was and the next run sends it (BUG-1 of the send review).
            if left < std::time::Duration::from_secs(2) {
                return Err(SendFailure::NotStarted);
            }
            t.total = t.total.min(left);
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
