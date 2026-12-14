//! A bound on the work of one calculation of a whole job (audit HUNTIO-004).
//!
//! The joins of several buildings ([`crate::union`], DACAD's
//! Modellverschnitt in [`crate::modell`]) compare every face and edge of
//! every building with every other one. For separate buildings that is
//! quick; for buildings on top of each other (a job saved fifty times onto
//! itself, one rotate with many copies, a hostile bundle) it grows with a
//! high power of their number: 10 stacked copies take a second, 25 take
//! 50 s, 200 never end. The per-building [`crate::budget`] does not see
//! this, so the calculating entry points (app commands, the CLI, the MCP
//! calculating and export tools) run in [`bounded`]: the hot loops count
//! their steps with [`tick`], and when a job has used [`LIMIT`] steps the
//! calculation stops with [`TooComplex`] instead of keeping a core busy for
//! minutes. Like the per-building budget it is counted, not timed, so the
//! same job gives the same answer on every machine. A step is one edge
//! compared with another; the reference cases need well under 1 % of the
//! limit.
//!
//! The checks above the core (the area audit of joined roofs, the plan
//! and hiding checks between buildings) count their polygon overlays in
//! an allowance of their own, [`CHECK_LIMIT`], with [`tick_checks`]
//! (round 3 ARCH-201): a bounded calculation ends within about 5 s of core
//! work plus about 5 s of checks, and what the core calculates within
//! [`LIMIT`] is not refused for its checks' share. Either allowance used up
//! ends the calculation with the same [`TooComplex`].

use std::cell::Cell;

/// Steps one bounded calculation may take: about 5 s of a release build on
/// an ordinary laptop. Since the round-2 audit (ERR-104) the roof core
/// counts its inner comparisons too, at 80 to 115 million steps a second
/// on the buildings of `tests/fixtures/audit_r2/big`; ordinary jobs keep
/// a factor of 10 and more below it (`work_bound.rs`).
pub const LIMIT: u64 = 400_000_000;
/// Steps the checks above the core may take in one bounded calculation,
/// counted apart from [`LIMIT`]: about 5 s of a release build too (the
/// calibration is at `check::joins::tick_overlay`).
pub const CHECK_LIMIT: u64 = LIMIT;
/// Overrides [`LIMIT`] and [`CHECK_LIMIT`] alike (tests of the CLI and the
/// MCP server, which run a debug build in a child process).
pub const LIMIT_ENV: &str = "TECTORA_WORK_LIMIT";

/// [`CHECK_LIMIT`], or the number in [`LIMIT_ENV`].
pub fn check_limit() -> u64 {
    #[cfg(test)]
    if let Some(l) = TEST_CHECK_LIMIT.with(|l| l.get()) {
        return l;
    }
    static L: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *L.get_or_init(|| {
        std::env::var(LIMIT_ENV)
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(CHECK_LIMIT)
    })
}

/// [`LIMIT`], or the number in [`LIMIT_ENV`].
pub fn limit() -> u64 {
    static L: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *L.get_or_init(|| {
        std::env::var(LIMIT_ENV)
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(LIMIT)
    })
}

/// The English reason given when the limit is reached; the app shows its
/// own text for the code [`CODE`].
pub const TOO_COMPLEX: &str = "the design is too complex to calculate: its buildings overlap too much or it has too many walls. Remove copies of buildings that lie on top of each other or split the job";

/// The stable code of [`TOO_COMPLEX`] (`app/src/lib/errors.ts`).
pub const CODE: &str = "too_complex";

thread_local! {
    /// Steps left in the running bounded calculation; `None` outside one.
    static LEFT: Cell<Option<u64>> = const { Cell::new(None) };
    /// Steps left for the checks above the core ([`CHECK_LIMIT`]); `None`
    /// outside a bounded calculation.
    static LEFT_CHECKS: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The panic payload that stops a calculation over its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooComplex;

impl std::fmt::Display for TooComplex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(TOO_COMPLEX)
    }
}

/// Takes `n` steps from `left` and stops the calculation once it is used
/// up; nothing outside a bounded calculation.
#[inline]
fn take(left: &'static std::thread::LocalKey<Cell<Option<u64>>>, n: usize) {
    left.with(|left| {
        if let Some(l) = left.get() {
            let n = n as u64;
            if l < n {
                left.set(Some(0));
                // `resume_unwind`: no panic message on stderr.
                std::panic::resume_unwind(Box::new(TooComplex));
            }
            left.set(Some(l - n));
        }
    });
}

/// Counts `n` steps of the running bounded calculation and stops it once
/// its limit is used up. Outside [`bounded`] it does nothing.
#[inline]
pub(crate) fn tick(n: usize) {
    take(&LEFT, n);
}

/// Counts `n` steps of the checks above the core in their own allowance
/// ([`CHECK_LIMIT`]) and stops the calculation once it is used up. Outside
/// [`bounded`] it does nothing.
#[inline]
pub(crate) fn tick_checks(n: usize) {
    take(&LEFT_CHECKS, n);
}

/// Whether a bounded calculation is running on this thread.
pub fn active() -> bool {
    LEFT.with(|l| l.get().is_some())
}

/// Whether a panic payload is the stop of [`tick`].
pub fn is_too_complex(payload: &(dyn std::any::Any + Send)) -> bool {
    payload.is::<TooComplex>()
}

/// Runs `f` with [`limit`] steps for the core and [`check_limit`] for the
/// checks above it; [`TooComplex`] when it needs more. Inside another
/// bounded calculation it shares that one's steps and lets the outer one
/// answer. (Until round 4 TEST-401 the checks got [`limit`] too, so
/// [`CHECK_LIMIT`] reached no product path.)
pub fn bounded<T>(f: impl FnOnce() -> T) -> Result<T, TooComplex> {
    #[cfg(test)]
    if let Some(limit) = TEST_LIMIT.with(|l| l.get()) {
        return bounded_by(limit, f).0;
    }
    bounded_both(limit(), check_limit(), f).0
}

#[cfg(test)]
thread_local! {
    /// The limit [`bounded`] uses on this thread instead of [`limit`]
    /// ([`with_limit`]).
    static TEST_LIMIT: Cell<Option<u64>> = const { Cell::new(None) };
    /// What [`check_limit`] gives on this thread instead of
    /// [`CHECK_LIMIT`], so a test can tell the two allowances apart
    /// while they are equal (code review of round 4).
    static TEST_CHECK_LIMIT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Runs `f` with every [`bounded`] calculation it starts on this thread
/// held to `limit` steps, so a test sees what an entry point does with a
/// roof over its bound (audit 2026-11-22 TEST-801).
#[cfg(test)]
pub(crate) fn with_limit<T>(limit: u64, f: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            TEST_LIMIT.with(|l| l.set(None));
        }
    }
    TEST_LIMIT.with(|l| l.set(Some(limit)));
    let _reset = Reset;
    f()
}

/// [`bounded`] with its own limit (for the core and for the checks
/// alike), and the core's steps used (tests, calibration).
pub fn bounded_by<T>(limit: u64, f: impl FnOnce() -> T) -> (Result<T, TooComplex>, u64) {
    let (r, used, _) = bounded_both(limit, limit, f);
    (r, used)
}

/// [`bounded`] with `limit` steps for the core and `checks` for the checks
/// above it, and the steps used of each (tests, calibration).
pub fn bounded_both<T>(
    limit: u64,
    checks: u64,
    f: impl FnOnce() -> T,
) -> (Result<T, TooComplex>, u64, u64) {
    if active() {
        return (Ok(f()), 0, 0);
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LEFT.with(|l| l.set(None));
            LEFT_CHECKS.with(|l| l.set(None));
        }
    }
    LEFT.with(|l| l.set(Some(limit)));
    LEFT_CHECKS.with(|l| l.set(Some(checks)));
    let reset = Reset;
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    let used = limit - LEFT.with(|l| l.get()).unwrap_or(0);
    let used_checks = checks - LEFT_CHECKS.with(|l| l.get()).unwrap_or(0);
    drop(reset);
    match r {
        Ok(v) => (Ok(v), used, used_checks),
        Err(p) if is_too_complex(&*p) => (Err(TooComplex), used, used_checks),
        Err(p) => std::panic::resume_unwind(p),
    }
}

/// Why a guarded, bounded calculation gave no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Over [`limit`]: [`TOO_COMPLEX`].
    TooComplex,
    /// The calculation panicked ([`crate::model::guarded`]'s text).
    Failed(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::TooComplex => f.write_str(TOO_COMPLEX),
            Refusal::Failed(d) => f.write_str(d),
        }
    }
}

impl From<Refusal> for String {
    fn from(r: Refusal) -> String {
        r.to_string()
    }
}

/// Runs `f` in [`bounded`] and [`crate::model::guarded`]: the way every
/// calculating entry point (app command, CLI, MCP tool, export) runs a
/// calculation of a whole job.
pub fn calculate<T>(f: impl FnOnce() -> T) -> Result<T, Refusal> {
    match bounded(|| crate::model::guarded(f)) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(d)) if d == TOO_COMPLEX => Err(Refusal::TooComplex),
        Ok(Err(d)) => Err(Refusal::Failed(d)),
        Err(TooComplex) => Err(Refusal::TooComplex),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calculation_over_its_limit_stops_and_the_next_one_starts_afresh() {
        let (r, used) = bounded_by(10, || {
            for _ in 0..5 {
                tick(3);
            }
        });
        assert_eq!(r, Err(TooComplex));
        assert_eq!(used, 10);
        assert!(!active());
        let (r, used) = bounded_by(10, || tick(4));
        assert_eq!((r, used), (Ok(()), 4));
        // Outside a bounded calculation nothing is counted.
        tick(usize::MAX);
    }

    /// Round 4 TEST-401 (mutant M3): the product's entry point holds the
    /// checks to their own allowance, [`check_limit`], and the core to
    /// [`limit`]; every other test of the allowances called
    /// [`bounded_both`] with the constants itself. The checks' allowance
    /// is set apart for the test, as the two constants are equal.
    #[test]
    fn bounded_holds_the_checks_to_their_own_allowance() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                TEST_CHECK_LIMIT.with(|l| l.set(None));
            }
        }
        TEST_CHECK_LIMIT.with(|l| l.set(Some(1_000)));
        let _reset = Reset;
        assert_eq!(check_limit(), 1_000);
        assert_eq!(bounded(|| tick_checks(1_000)), Ok(()));
        assert_eq!(bounded(|| tick_checks(1_001)), Err(TooComplex));
        // The core keeps its own limit.
        assert_eq!(bounded(|| tick(1_001)), Ok(()));
        let core = usize::try_from(LIMIT).unwrap();
        assert_eq!(bounded(|| tick(core)), Ok(()));
        assert_eq!(bounded(|| tick(core + 1)), Err(TooComplex));
        // Neither draws on the other: both used up in full.
        assert_eq!(
            bounded(|| {
                tick(core);
                tick_checks(1_000);
            }),
            Ok(())
        );
    }

    #[test]
    fn the_checks_count_apart_from_the_core() {
        // Outside a bounded calculation nothing is counted.
        tick_checks(usize::MAX);
        // Neither allowance draws on the other.
        let (r, used, checks) = bounded_both(10, 20, || {
            tick(9);
            tick_checks(19);
        });
        assert_eq!((r, used, checks), (Ok(()), 9, 19));
        // The checks' allowance used up stops the calculation alike.
        let (r, used, checks) = bounded_both(10, 20, || {
            tick(2);
            tick_checks(15);
            tick_checks(15);
        });
        assert_eq!((r, used, checks), (Err(TooComplex), 2, 20));
        // Both allowances are cleared after the stop, and after a panic.
        assert!(!active());
        tick_checks(usize::MAX);
        let p = std::panic::catch_unwind(|| bounded_both(10, 20, || panic!("boom")));
        assert!(p.is_err());
        assert!(!active());
        assert_eq!(LEFT_CHECKS.with(|l| l.get()), None);
        tick_checks(usize::MAX);
    }

    #[test]
    fn a_nested_calculation_shares_the_outer_limit() {
        let (r, _) = bounded_by(10, || {
            let inner = bounded(|| tick(8));
            assert_eq!(inner, Ok(()));
            // An inner guard does not swallow the stop.
            let caught = crate::model::guarded(|| tick(8));
            unreachable!("{caught:?}");
        });
        assert_eq!(r, Err(TooComplex));
    }
}
