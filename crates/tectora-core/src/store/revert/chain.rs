//! Pure analysis of a change log: which entries a revert took out, what undid what, and the
//! job's versions.

use super::*;

/// What the revert `log[r]` covers ([`revert_ranges`]): `Some((u, named))`,
/// it undid `log[u..r]`, and `named` says whether `log[u]` is the entry it
/// names (a revert undoes the user's put-back of the offer's figures only
/// when it names it, [`reverted_entries`]). `None` for an entry that is no
/// revert.
type Range = Option<(usize, bool)>;

/// Entries a revert in a log out of time order may scan, per entry of the
/// log, to find the time it names (a hostile log; Tectora's own logs are
/// in time order, `log_times_always_increase`).
const OUT_OF_ORDER_SCAN: usize = 4;

/// Counts `n` entries looked at ([`LOG_WORK`]; nothing outside tests).
#[inline]
pub(in crate::store) fn work(n: usize) {
    #[cfg(test)]
    LOG_WORK.with(|w| w.set(w.get() + n));
    let _ = n;
}

/// For every entry of `log` (oldest first) what it covers when it is a
/// revert ([`Range`]), in one forward walk (audit 2026-11-24 ARCH-1801:
/// a scan of the log per revert made a long log hold the library for
/// minutes). A revert covers the entries before it from the newest one
/// logged at the time it names.
///
/// A revert that names an entry no longer in the log (a received log
/// whose reverted version was dropped, a hand-edited log: audit
/// 2026-11-23 DANGLING) is read by time, as a log is written in time
/// order: it covers the entries before it logged at or after the time it
/// names, and nothing when that time is later than its own. In a log out
/// of time order that search is a scan with a budget of
/// [`OUT_OF_ORDER_SCAN`] entries per entry; a revert past it covers
/// nothing. What an entry covers depends only on the entries before it,
/// so the ranges of `log[..k]` are those of `log` up to `k`.
pub(in crate::store) fn revert_ranges(log: &[ActivityEntry]) -> Vec<Range> {
    let mut out: Vec<Range> = Vec::with_capacity(log.len());
    // The newest index logged at each time so far.
    let mut newest: HashMap<u64, usize> = HashMap::with_capacity(log.len());
    // `log[..r]` is in time order.
    let mut ordered = true;
    let mut scanned = 0usize;
    for (r, e) in log.iter().enumerate() {
        work(1);
        let range = if let Some(from) = e.undid_from {
            if let Some(&u) = newest.get(&from) {
                Some((u, true))
            } else if from > e.ts_ms {
                Some((r, false))
            } else if ordered {
                let mut steps = 0;
                let u = log[..r].partition_point(|x| {
                    steps += 1;
                    x.ts_ms < from
                });
                work(steps);
                Some((u, false))
            } else {
                let budget = OUT_OF_ORDER_SCAN * (r + 1);
                let mut k = r;
                let mut found = None;
                while k > 0 && scanned < budget {
                    k -= 1;
                    scanned += 1;
                    if log[k].ts_ms < from {
                        found = Some(k + 1);
                        break;
                    }
                }
                work(r - k);
                match found {
                    Some(u) => Some((u, false)),
                    None if k == 0 => Some((0, false)),
                    // Past the budget: it covers nothing.
                    None => Some((r, false)),
                }
            }
        } else {
            // The user's revert logged before reverts recorded what they
            // undid. Any other entry without `undid_from` is a change,
            // also one an AI summarised as a revert (audit 2026-11-23
            // ARCH-1401).
            match e.legacy_user_revert() {
                0 => None,
                n => Some((r.saturating_sub(n), false)),
            }
        };
        out.push(range);
        if r > 0 && e.ts_ms < log[r - 1].ts_ms {
            ordered = false;
        }
        newest.insert(e.ts_ms, r);
    }
    out
}

/// For every entry of `log` (oldest first, `ranges` from
/// [`revert_ranges`]) the index of the revert that undid it, `None` while
/// it stands: what "revert the latest change" undoes ([`latest_undone`]),
/// what the history marks as undone and what a revert took out or put
/// back ([`revert_effect`]) (audit 2026-11-23 UX-1501, UX-1505).
///
/// Walked from the newest entry: a revert that stands covers its range
/// and the walk goes on before it, so a revert that a later revert undid
/// covers nothing that stands. Inside a covered range the reverts there
/// are walked the same way, and an entry gets the innermost revert that
/// undid it. Every entry is looked at once.
pub(in crate::store) fn undone_by(log: &[ActivityEntry], ranges: &[Range]) -> Vec<Option<usize>> {
    let mut by: Vec<Option<usize>> = vec![None; log.len()];
    // Segments `lo..hi` still to walk, the revert covering them, and the
    // entry that revert named (its put-back is undone too).
    let mut todo: Vec<(usize, usize, Option<usize>, Option<usize>)> =
        vec![(0, log.len(), None, None)];
    while let Some((lo, hi, outer, named)) = todo.pop() {
        let mut i = hi;
        while i > lo {
            i -= 1;
            work(1);
            let e = &log[i];
            if outer.is_some() && (!e.user_restore() || named == Some(i)) {
                by[i] = outer;
            }
            if let Some((u, exact)) = ranges[i] {
                // Inside a covered range a revert covers no more than it.
                let named = (exact && u >= lo).then_some(u);
                let u = u.max(lo);
                if u < i {
                    todo.push((u, i, Some(i), named));
                }
                i = u;
            }
        }
    }
    by
}

/// What a revert of `log[u..i]` did, the one written at `log[i]` or the
/// one about to be written when `i == log.len()` (`named`: `log[u]` is the
/// entry it names, [`Range`]): the changes (no reverts) it **took out**,
/// which stood just before it and do not after, and the ones it **put
/// back**, which did not stand before it and do after; indices into
/// `log`, oldest first. After it, the entries before `u` stand as in
/// `log[..u]` and the ones it covers are out (a user's put-back of the
/// offer's figures only when named, [`reverted_entries`]). The stored
/// summary of a revert of a revert and the history's sentence (audit
/// 2026-11-24 ERR-1703, design C). One walk of `log[..i]`.
pub(in crate::store) fn revert_effect(
    log: &[ActivityEntry],
    u: usize,
    i: usize,
    named: bool,
) -> (Vec<usize>, Vec<usize>) {
    let ranges = revert_ranges(&log[..i]);
    let by_full = undone_by(&log[..i], &ranges);
    let by_pre = undone_by(&log[..u], &ranges[..u]);
    let (mut out, mut back) = (Vec::new(), Vec::new());
    for (k, e) in log[..i].iter().enumerate() {
        work(1);
        if is_revert_entry(e) {
            continue;
        }
        let before = by_full[k].is_none();
        let after = if k < u {
            by_pre[k].is_none()
        } else if e.user_restore() && !(named && k == u) {
            before
        } else {
            false
        };
        if before && !after {
            out.push(k);
        } else if after && !before {
            back.push(k);
        }
    }
    (out, back)
}

/// [`revert_effect`] of the revert logged at `log[i]`; `None` for an entry
/// that is no revert.
pub(in crate::store) fn logged_effect(
    log: &[ActivityEntry],
    ranges: &[Range],
    i: usize,
) -> Option<(Vec<usize>, Vec<usize>)> {
    ranges[i].map(|(u, named)| revert_effect(log, u, i, named))
}

/// The version before the first entry of a log ([`versions`]).
pub(in crate::store) const ORIGIN: usize = usize::MAX;

/// For every entry of `log` (oldest first) the *version* of the job after
/// it: a change makes a new version, named by its own index; a revert of
/// `log[u..]` goes back to the version that stood just before `log[u]`;
/// the user's put-back of the offer's figures keeps the version. The
/// review compares versions, not files ([`review_of`]): the editor's
/// unlogged edits make no version.
pub(in crate::store) fn versions(log: &[ActivityEntry], ranges: &[Range]) -> Vec<usize> {
    let mut ver = vec![ORIGIN; log.len()];
    for k in 0..log.len() {
        work(1);
        let before = |i: usize| if i == 0 { ORIGIN } else { ver[i - 1] };
        ver[k] = match ranges[k] {
            Some((u, _)) => before(u.min(k)),
            None if log[k].user_restore() => before(k),
            None => k,
        };
    }
    ver
}

/// Marks the version `v` and every version it was made from
/// ([`versions`]: the version before the change that made it) in `mark`,
/// down to the first one already marked.
pub(in crate::store) fn mark_chain(ver: &[usize], mut v: usize, mark: &mut [bool]) {
    while v != ORIGIN && !mark[v] {
        work(1);
        mark[v] = true;
        v = if v == 0 { ORIGIN } else { ver[v - 1] };
    }
}

/// Whether the history marks `log[i]` as undone (`by` from
/// [`undone_by`]): a change a standing revert undid; a revert only when
/// the revert that undid it starts later than its own range, i.e. took it
/// back so that its changes stand again. A revert that a later revert from
/// further back swallowed is not marked: its changes are still out (audit
/// 2026-11-24 UI-1601, design A4).
pub(in crate::store) fn marked_undone(ranges: &[Range], by: &[Option<usize>], i: usize) -> bool {
    let Some(r) = by[i] else {
        return false;
    };
    match ranges[i] {
        None => true,
        Some((own, _)) => ranges[r].is_some_and(|(u, _)| u > own),
    }
}

/// Whether `e` is a revert as [`undone_by`] reads it.
pub(in crate::store) fn is_revert_entry(e: &ActivityEntry) -> bool {
    e.undid_from.is_some() || e.legacy_user_revert() > 0
}

/// The latest logged change that no later revert undid ([`undone_by`]).
/// A second "revert the latest change" used to revert the first revert
/// and so put the change back (audit 2026-11-15 HUNTIO-002); it now
/// undoes one more step. The user's "offer result restored" is no change
/// to step back over: the latest change is the one under it.
pub(in crate::store) fn latest_undone(log: &[ActivityEntry]) -> Option<usize> {
    let by = undone_by(log, &revert_ranges(log));
    (0..log.len()).rev().find(|&i| {
        let e = &log[i];
        by[i].is_none() && !is_revert_entry(e) && !e.user_restore()
    })
}

/// Whether a revert from `log[pos]` on moves the job's version
/// ([`versions`]): the version after `log`'s newest entry is not the one
/// before `log[pos]`.
pub(in crate::store) fn moves_version(log: &[ActivityEntry], pos: usize) -> bool {
    let ver = versions(log, &revert_ranges(log));
    let back_to = if pos == 0 { ORIGIN } else { ver[pos - 1] };
    pos < log.len() && ver.last().copied() != Some(back_to)
}

/// How many AI changes a revert from `log[pos]` on takes out of the job's
/// version ([`versions`]): the ones the version now was made from and the
/// version before `log[pos]` was not. The AI's creation of the job (no
/// version before it) is not counted: Revert all keeps it.
pub(in crate::store) fn ai_changes_taken_out(log: &[ActivityEntry], pos: usize) -> usize {
    let n = log.len();
    let ver = versions(log, &revert_ranges(log));
    let (mut now, mut back_to) = (vec![false; n], vec![false; n]);
    mark_chain(&ver, ver.last().copied().unwrap_or(ORIGIN), &mut now);
    if pos > 0 {
        mark_chain(&ver, ver[pos - 1], &mut back_to);
    }
    (0..n)
        .filter(|&i| {
            now[i]
                && !back_to[i]
                && log[i].before.is_some()
                && !RESERVED_ACTORS.contains(&log[i].actor.as_str())
        })
        .count()
}
