//! The review by versions (round 19).

use super::*;

// ---- Round 19: the review by versions (audit 2026-11-24 r19,
// ARCH-1801, ARCH-1802, HUNT-1803, ERR-1801, TEST-1801..1804) ----

/// A log this long was written by another program: Tectora keeps
/// [`ACTIVITY_KEEP`] entries (the bound the round-18 rule had).
const T19_LONG_LOG: usize = 1000;

/// Puts `n` old entries (user changes of the notes, long before the
/// job's first entry) in front of the job's log, as another program
/// that keeps every entry would.
fn t19_pad_log(store: &Store, id: &str, n: usize) {
    let log = store.activity(id);
    let first = log[0].ts_ms;
    let mut lines = String::new();
    for k in 0..n {
        let mut e = log[1].clone();
        e.ts_ms = first - (n - k) as u64 * 10;
        e.actor = USER_ACTOR.into();
        e.summary = format!("old {k}");
        e.undid_from = None;
        e.restores = None;
        e.reason = None;
        lines.push_str(&serde_json::to_string(&e).unwrap());
        lines.push('\n');
    }
    let path = store.activity_path(id).unwrap();
    let rest = fs::read_to_string(&path).unwrap();
    fs::write(&path, lines + &rest).unwrap();
    assert!(store.activity(id).len() > T19_LONG_LOG);
}

/// TEST-1802 (t1901): a log longer than any bound reads the review by
/// the same rule as a short one (versions): the AI's revert of
/// accepted work is a step and Revert all starts at it; the AI's own
/// revert of its waiting step puts the job back as accepted, the
/// review ends; after the AI reverts both, Revert all starts at A2,
/// the first entry after the Accept.
#[test]
fn t1901_a_log_longer_than_the_effect_bound_keeps_the_range_rule() {
    let store = temp_store("t1901");
    // A1 accepted, then the AI reverts A1: a step.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store.revert_last(&id, "claude", None).unwrap();
    let ar = store.activity(&id).last().unwrap().ts_ms;
    t19_pad_log(&store, &id, T19_LONG_LOG + 5);
    let review = store
        .pending_review(&id)
        .expect("the AI's revert of accepted work waits");
    assert_eq!(review.steps, vec![ar]);
    assert_eq!(review.since_ts_ms, ar, "Revert all starts at the revert");
    // A1 accepted, A2 waits, the AI reverts A2: back as accepted, no review.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    ai_change(&store, &id, 2);
    store.revert_last(&id, "claude", None).unwrap();
    t19_pad_log(&store, &id, T19_LONG_LOG + 5);
    assert!(
        store.pending_review(&id).is_none(),
        "{:?}",
        store.pending_review(&id)
    );
    // A1 accepted, A2 waits, the AI reverts both: Revert all starts at A2.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    let a2 = ai_change(&store, &id, 2);
    store.revert_to(&id, a1, "claude", None).unwrap();
    t19_pad_log(&store, &id, T19_LONG_LOG + 5);
    assert_eq!(store.pending_review(&id).expect("waits").since_ts_ms, a2);
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1802 (t1902): a foreign log of many AI changes each reverted
/// by the AI answers the review in bounded time.
#[test]
fn t1902_a_long_foreign_log_of_ai_reverts_answers_quickly() {
    let store = temp_store("t1902");
    let id = users_job(&store);
    let log = store.activity(&id);
    let mut e0 = log[0].clone();
    e0.before = Some(store.load(&id).unwrap());
    let base = log[0].ts_ms;
    let mut lines = String::new();
    let n = 6000;
    for k in 0..n {
        let mut c = e0.clone();
        c.ts_ms = base + 10 + 2 * k as u64;
        c.actor = "claude".into();
        c.summary = format!("A{k}");
        c.undid_from = if k % 2 == 1 {
            Some(base + 10 + 2 * (k as u64 - 1))
        } else {
            None
        };
        lines.push_str(&serde_json::to_string(&c).unwrap());
        lines.push('\n');
    }
    let path = store.activity_path(&id).unwrap();
    let rest = fs::read_to_string(&path).unwrap();
    fs::write(&path, rest + &lines).unwrap();
    let entries = store.activity(&id).len();
    assert!(entries > T19_LONG_LOG);
    // Counted work, not the clock (audit r22 TEST-2109: 3.1 to 5.2 s on
    // a loaded runner against a 3 s bound): the review and the card
    // look at each entry a bounded number of times, as
    // `t19_a_long_log_of_reverts_is_read_in_linear_work` bounds it. The
    // walk per revert this guards against is 6000 entries per entry.
    const PER_ENTRY: usize = 64;
    let (_, work) = t19_work(|| {
        let _ = store.pending_review(&id);
        let _ = store.summarize(&id);
    });
    assert!(work > 0, "the counter saw the reads");
    assert!(
        work <= PER_ENTRY * entries,
        "{work} entries looked at for a log of {entries}"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1804 (t1903): a revert of more than `EFFECT_LISTED` changes
/// lists the oldest `EFFECT_LISTED` and counts them all.
#[test]
fn t1903_a_revert_of_many_changes_lists_twenty_and_counts_all() {
    let store = temp_store("t1903");
    let id = users_job(&store);
    let first = ai_change(&store, &id, 1);
    let mut all = vec![first];
    for n in 3..=26 {
        all.push(ai_change(&store, &id, n));
    }
    store.revert_to(&id, first, USER_ACTOR, None).unwrap();
    let items = store.activity_items(&id);
    let r = items.iter().find(|x| x.undid_from == Some(first)).unwrap();
    assert_eq!(r.took_out_count, Some(25));
    assert_eq!(r.took_out.as_deref(), Some(&all[..EFFECT_LISTED]));
    assert_eq!(r.put_back_count, Some(0));
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1803 (t1904): the AI's take-back of the user's revert of
/// accepted A1 over a later step A2 puts A1 back and takes A2 out: its
/// stored sentence says both and keeps the AI's reason.
#[test]
fn t1904_a_take_back_that_also_takes_out_says_both_and_keeps_the_reason() {
    let store = temp_store("t1904");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let r = store.activity(&id).last().unwrap().ts_ms;
    ai_change(&store, &id, 2);
    store
        .revert_to(&id, r, "claude", Some("note back"))
        .unwrap();
    let last = store.activity(&id).last().unwrap().clone();
    assert_eq!(
        last.summary,
        "Reverted 1 and put back 1 changes since: A1 (reason: note back)"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1801 (t1905): random mixes of AI changes, AI reverts and
/// take-backs, the user's reverts and take-backs, Accept, Revert all
/// and the editor's unlogged saves, from fixed seeds (more by
/// `T1905_SEED`, `T1905_RUNS`, `T1905_STEPS`). After every step the
/// review, the card's AI mark and the by-AI filter agree; an AI step
/// that leaves the job other than the user last settled it waits for
/// review (nothing counts as accepted without Accept); one Accept ends
/// the review; Revert all ends it at the settled job and keeps the
/// unlogged edit; an open review lists a step.
#[test]
fn t1905_random_review_mixes_never_accept_an_ai_change_unseen() {
    let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<u64>().ok());
    let seeds: Vec<u64> = match env("T1905_SEED") {
        Some(s) => vec![s],
        None => vec![0x5eed_1905, 2, 5, 7, 9, 11, 33],
    };
    let runs = env("T1905_RUNS").unwrap_or(150) as usize;
    let steps = env("T1905_STEPS").unwrap_or(9) as usize;
    let failures: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = seeds
            .iter()
            .map(|&seed| s.spawn(move || t1905_mix(seed, runs, steps)))
            .collect();
        all.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// TEST-1801 (t1906, found by t1905): A1 accepted, A2 waits, the user
/// reverts both (review over, A1 out by the user's decision). The AI
/// adds A5, takes the user's revert back (A1 and A2 back, A5 out: a
/// step), then "reverts the latest change" (A2). A1 is in the job
/// again, which the user reverted: it waits for review.
#[test]
fn t1906_an_ais_revert_after_its_take_back_does_not_keep_reverted_work_unseen() {
    let store = temp_store("t1906");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    ai_change(&store, &id, 2);
    store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    let r = store.activity(&id).last().unwrap().ts_ms;
    assert_eq!(store.load(&id).unwrap(), created);
    assert!(store.pending_review(&id).is_none());
    ai_change(&store, &id, 5);
    store.revert_to(&id, r, "claude", None).unwrap();
    assert!(store.pending_review(&id).is_some(), "the take-back waits");
    store.revert_last(&id, "claude", None).unwrap();
    let now = store.load(&id).unwrap();
    assert_eq!(now.notes, "A1");
    let review = store
        .pending_review(&id)
        .expect("A1 is back and nothing waits for review");
    assert_eq!(
        store.summarize(&id).unwrap().changed_by_ai.map(|a| a.ts_ms),
        review.steps.last().copied()
    );
    // Revert all ends as the user left it.
    store
        .revert_to(&id, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(store.load(&id).unwrap(), created);
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1801 (t1907, found by t1905) = HUNT-1803: A2 accepted; the AI
/// reverts it, then puts it back. The job is exactly as accepted, so
/// nothing waits (the expectation changed with the review by versions:
/// before, the AI's put-back was a step and Revert all from it took the
/// accepted A2 out). One more AI change waits, and Revert all ends as
/// accepted (A2 in, the AI's customer out) with no review left.
#[test]
fn t1907_revert_all_over_an_ais_put_back_of_accepted_work_ends_as_accepted() {
    let store = temp_store("t1907");
    let id = users_job(&store);
    let a2 = ai_change(&store, &id, 2);
    store.mark_reviewed(&id, a2).unwrap();
    let accepted = store.load(&id).unwrap();
    store.revert_last(&id, "claude", None).unwrap();
    let ar = store.activity(&id).last().unwrap().ts_ms;
    assert!(store.pending_review(&id).is_some(), "the AI's revert waits");
    store.revert_to(&id, ar, "claude", None).unwrap();
    assert_eq!(store.load(&id).unwrap(), accepted);
    assert!(
        store.pending_review(&id).is_none(),
        "as accepted: {:?}",
        store.pending_review(&id)
    );
    ai_change(&store, &id, 3);
    let p = store.pending_review(&id).expect("A3 waits");
    store
        .revert_to(&id, p.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    let now = store.load(&id).unwrap();
    assert_eq!(now, accepted, "Revert all took accepted A2 out");
    assert!(
        store.pending_review(&id).is_none(),
        "Revert all left a review"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1802, shape 1: A1 accepted, the user reverts it, the AI puts it
/// back (P, a step), then takes P back (Q): the job is exactly as the
/// user left it, no review. Before, Q was a step and Revert all from
/// it brought the AI's A1 back.
#[test]
fn t19_an_ais_put_back_and_its_take_out_leave_no_review() {
    let store = temp_store("t19-arch1");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let ur = store.activity(&id).last().unwrap().ts_ms;
    store.revert_to(&id, ur, "claude", None).unwrap();
    let p = store.activity(&id).last().unwrap().ts_ms;
    assert_eq!(store.load(&id).unwrap().notes, "A1");
    assert!(store.pending_review(&id).is_some(), "the put-back waits");
    store.revert_to(&id, p, "claude", None).unwrap();
    assert_eq!(store.load(&id).unwrap(), created);
    assert!(
        store.pending_review(&id).is_none(),
        "{:?}",
        store.pending_review(&id)
    );
    assert!(!listed_by_ai(&store, &id) || store.summarize(&id).unwrap().changed_by_ai.is_some());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1802, shape 2: V1 (AI) reverted by the user; V2, V3 by the AI,
/// V3 accepted; V4 (AI) reverted by the user's Revert all. The AI's
/// revert to V1 takes out the accepted V2 and V3, its take-back of the
/// user's old revert of V1 then puts V1 back. Revert all ends with V2
/// and V3 in, V1 out, and no review.
#[test]
fn t19_revert_all_after_an_ais_take_out_and_put_back_ends_as_accepted() {
    let store = temp_store("t19-arch2");
    let id = users_job(&store);
    let save = |f: &dyn Fn(&mut Project), s: &str| {
        let mut q = store.load(&id).unwrap();
        f(&mut q);
        store.save_as(Some(id.clone()), &q, "claude", s).unwrap();
        store.activity(&id).last().unwrap().ts_ms
    };
    let v1 = save(&|q| q.notes = "V1".into(), "V1");
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(v1))
        .unwrap();
    let ur1 = store.activity(&id).last().unwrap().ts_ms;
    save(&|q| q.job.address = "V2".into(), "V2");
    let v3 = save(&|q| q.job.customer = "V3".into(), "V3");
    store.mark_reviewed(&id, v3).unwrap();
    let accepted = store.load(&id).unwrap();
    let v4 = save(&|q| q.job.number = "V4".into(), "V4");
    let p = store.pending_review(&id).unwrap();
    assert_eq!(p.since_ts_ms, v4);
    store
        .revert_to(&id, p.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert!(store.pending_review(&id).is_none());
    store.revert_to(&id, v1, "claude", None).unwrap();
    store.revert_to(&id, ur1, "claude", None).unwrap();
    let p = store.pending_review(&id).expect("the AI's reverts wait");
    store
        .revert_to(&id, p.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    let now = store.load(&id).unwrap();
    assert_eq!(now, accepted);
    assert_eq!(now.notes, "");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-1801 (store side): one Accept of the newest entry the editor
/// has shown ends the review, also when the AI's put-back of what the
/// user reverted is not the listed step.
#[test]
fn t19_one_accept_of_the_newest_entry_shown_ends_the_review() {
    let store = temp_store("t19-err1");
    // A1, the user's revert, the AI's revert of that revert.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let ur = store.activity(&id).last().unwrap().ts_ms;
    store
        .revert_to(&id, ur, "claude", Some("AI reverts"))
        .unwrap();
    assert!(store.pending_review(&id).is_some());
    let shown = store.activity(&id).last().unwrap().ts_ms;
    store.mark_reviewed(&id, shown).unwrap();
    assert!(store.pending_review(&id).is_none());
    assert_eq!(store.load(&id).unwrap().notes, "A1");
    // A1 accepted, A2, the user's revert, the AI's put-back of A2.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    let a2 = ai_change(&store, &id, 2);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a2))
        .unwrap();
    let ur = store.activity(&id).last().unwrap().ts_ms;
    store
        .revert_to(&id, ur, "claude", Some("AI puts it back"))
        .unwrap();
    assert!(store.pending_review(&id).is_some());
    let shown = store.activity(&id).last().unwrap().ts_ms;
    store.mark_reviewed(&id, shown).unwrap();
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A, changed by ADR 0007: the AI set a value and the user typed
/// the old one back unlogged. The job is its baseline again, so the
/// review is over and Revert all writes nothing (was
/// `t19_a_revert_that_moves_the_version_but_not_the_file_is_logged`).
#[test]
fn t19_a_users_edit_back_to_the_baseline_ends_the_review() {
    let store = temp_store("t19-ver");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    let p = store.pending_review(&id).unwrap();
    let mut q = store.load(&id).unwrap();
    q.notes = String::new();
    store.save(Some(id.clone()), &q).unwrap();
    // The user's own edit put the job back to its baseline: the review
    // ended by itself and Revert all writes nothing (ADR 0007, owner
    // decision 1 of round 20; was: the revert was logged).
    assert!(store.pending_review(&id).is_none());
    let before = store.activity(&id).len();
    let r = store
        .revert_to_counted(&id, p.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.entry_ts_ms, None);
    assert_eq!(store.activity(&id).len(), before);
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1801 / TEST-1802: the review, the card, the history and a
/// revert look at each entry of a long foreign log a bounded number of
/// times, also when every entry is a revert naming a time no entry has
/// (later than its own, earlier in time order, earlier out of order).
/// Counted by work, not by time: each was a scan of the log per revert.
#[test]
fn t19_a_long_log_of_reverts_is_read_in_linear_work() {
    const N: usize = 100_000;
    // Entries a call may look at per entry of the log: a few walks,
    // and a binary search (17 steps here) per revert of the last shape.
    // A scan per revert, as before, is 100 000 per entry.
    const PER_ENTRY: usize = 64;
    let store = temp_store("t19-work");
    for shape in 0..3 {
        let id = users_job(&store);
        let log = store.activity(&id);
        let mut e = log[0].clone();
        e.before = None;
        e.after = None;
        e.changes = Vec::new();
        e.actor = "claude".into();
        e.summary = "Reverted: x".into();
        // Before the job's own entries, as a log another program kept.
        let base = log[0].ts_ms - 10 - 2 * N as u64;
        // A permutation of 0..N for the times out of order.
        let perm = |k: usize| (k * 7919) % N;
        let mut lines = String::new();
        for k in 0..N {
            let t = match shape {
                1 => base + 2 * perm(k) as u64,
                _ => base + 2 * k as u64,
            };
            e.ts_ms = t;
            e.undid_from = Some(if shape == 0 { u64::MAX } else { t - 1 });
            lines.push_str(&serde_json::to_string(&e).unwrap());
            lines.push('\n');
        }
        ai_change(&store, &id, 1);
        let path = store.activity_path(&id).unwrap();
        let rest = fs::read_to_string(&path).unwrap();
        fs::write(&path, lines + &rest).unwrap();
        let n = store.activity(&id).len();
        assert!(n > N);
        let bound = PER_ENTRY * n;
        let (_, w) = t19_work(|| store.pending_review(&id));
        assert!(w < bound, "shape {shape}: pending_review {w} for {n}");
        let (_, w) = t19_work(|| store.summarize(&id).unwrap());
        assert!(w < bound, "shape {shape}: summarize {w} for {n}");
        let (_, w) = t19_work(|| store.activity_items(&id));
        assert!(w < bound, "shape {shape}: activity_items {w} for {n}");
        let (_, w) = t19_work(|| {
            store
                .revert_last_reported(&id, USER_ACTOR, None, None)
                .unwrap()
        });
        assert!(w < bound, "shape {shape}: revert {w} for {n}");
    }
    let _ = fs::remove_dir_all(&store.dir);
}
