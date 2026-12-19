//! A bound on the work of one calculation (`INP-004`).
//!
//! A hostile job (buildings stacked on each other, hundreds of walls that
//! pass each other, hundreds of dormers on one roof) keeps the kernel busy
//! for minutes: the sweep, the faces and the join grow with a high power
//! of the input. The kernel cannot stop by itself without a number to stop
//! at, and it has no dependencies, so its caller gives it one: every loop
//! whose length depends on the input counts its steps with [`tick`], and
//! the steps are handed to the caller's function in [`metered`], which
//! stops the calculation (by unwinding) when the caller's bound is used up.
//! Counted, not timed: the same input gives the same count on every
//! machine, and a roof that finishes is the roof it is without the count.
//!
//! A step is about one corner of a polygon visited, one pair of corners or
//! sides compared: in the units of `tectora_core::work` (one edge compared
//! with another).

use std::cell::Cell;

/// The function [`metered`] hands the counted steps to.
pub type Charge = fn(u64);

/// Steps counted before they are handed on: the charge is a call through
/// a pointer, the count a local add.
const BATCH: u64 = 1 << 12;

thread_local! {
    /// The charge of the running metered calculation; `None` outside one.
    static CHARGE: Cell<Option<Charge>> = const { Cell::new(None) };
    /// Steps counted and not handed on yet.
    static PENDING: Cell<u64> = const { Cell::new(0) };
}

/// Counts `n` steps of the running calculation. Outside [`metered`] it
/// counts nothing anyone sees.
#[inline]
pub(crate) fn tick(n: usize) {
    PENDING.with(|p| {
        let v = p.get().saturating_add(n as u64);
        if v < BATCH {
            p.set(v);
        } else {
            p.set(0);
            hand_on(v);
        }
    });
}

#[cold]
#[inline(never)]
fn hand_on(n: u64) {
    if let Some(charge) = CHARGE.with(Cell::get) {
        charge(n);
    }
}

/// Runs `f` with every step it counts handed to `charge`, in batches; the
/// last ones when `f` returns. `charge` may unwind to stop the
/// calculation: the kernel holds nothing that an unwind leaves broken, and
/// the charge in force before is restored either way. Inside another
/// metered calculation the inner `charge` is used until `f` returns.
pub fn metered<T>(charge: Charge, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Charge>, u64);
    impl Drop for Restore {
        fn drop(&mut self) {
            CHARGE.with(|c| c.set(self.0));
            PENDING.with(|p| p.set(self.1));
        }
    }
    let outer = CHARGE.with(|c| c.replace(Some(charge)));
    let pending = PENDING.with(|p| p.replace(0));
    let restore = Restore(outer, pending);
    let out = f();
    let left = PENDING.with(|p| p.replace(0));
    if left > 0 {
        charge(left);
    }
    drop(restore);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static SEEN: Cell<u64> = const { Cell::new(0) };
    }

    fn count(n: u64) {
        SEEN.with(|s| s.set(s.get() + n));
    }

    fn stop_over_ten_thousand(n: u64) {
        count(n);
        if SEEN.with(Cell::get) > 10_000 {
            std::panic::resume_unwind(Box::new("stop"));
        }
    }

    #[test]
    fn every_step_reaches_the_charge_and_nothing_outside() {
        SEEN.with(|s| s.set(0));
        tick(5);
        let r = metered(count, || {
            for _ in 0..10_000 {
                tick(3);
            }
            7
        });
        assert_eq!((r, SEEN.with(Cell::get)), (7, 30_000));
        // Steps outside a metered calculation reach no charge.
        SEEN.with(|s| s.set(0));
        for _ in 0..10_000 {
            tick(3);
        }
        assert_eq!(SEEN.with(Cell::get), 0);
    }

    #[test]
    fn a_charge_that_unwinds_stops_the_calculation_and_the_next_starts_afresh() {
        SEEN.with(|s| s.set(0));
        let r = std::panic::catch_unwind(|| {
            metered(stop_over_ten_thousand, || {
                loop {
                    tick(1);
                }
            })
        });
        assert!(r.is_err());
        assert!(CHARGE.with(Cell::get).is_none());
        assert_eq!(PENDING.with(Cell::get), 0);
        SEEN.with(|s| s.set(0));
        metered(count, || tick(2));
        assert_eq!(SEEN.with(Cell::get), 2);
    }
}
