//! The review's baseline (round 20, ADR 0007).

use super::*;

// ---- Round 20 (audit 2026-11-24): the review's baseline, ADR 0007 ----

/// t2001: like t1905, plus what t1905 never does: the user's own logged
/// change, an engine entry, a received user entry, the AI's own
/// take-back, Revert all followed by the user's Undo (the review must come
/// back with the same steps), jobs the AI created, and long mixes that
/// cross the 50-entry trim. `T2001_SEED` / `T2001_RUNS` / `T2001_STEPS`.
fn t2001_mix(seed0: u64, runs: usize, steps: usize) -> Vec<String> {
    let mut seed = seed0.wrapping_mul(0x2545F4914F6CDD1D) ^ 0x2001;
    let mut rnd = |n: usize| -> usize {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % n.max(1)
    };
    let store = temp_store(&format!("t2001-{seed0}"));
    let mut failures: Vec<String> = Vec::new();
    for run in 0..runs {
        let ai_created = rnd(2) == 0;
        let id = if ai_created {
            let p = examples::find("gable").unwrap().project();
            store.save_as(None, &p, "claude", "Created by AI").unwrap()
        } else {
            users_job(&store)
        };
        let mut settled = if ai_created {
            None
        } else {
            Some(t1905_logged(&store.load(&id).unwrap()))
        };
        let mut number = String::new();
        // Another program's unlogged save (an older Tectora): its name
        // is a token no AI entry writes, so nothing may take it out
        // (R10, round 21 ERR-2001).
        let mut name = store.load(&id).unwrap().name;
        let mut trace: Vec<String> = Vec::new();
        for step in 0..steps {
            if rnd(5) == 0 {
                let mut q = store.load(&id).unwrap();
                number = format!("U{step}");
                q.job.number = number.clone();
                store.save(Some(id.clone()), &q).unwrap();
                trace.push("u".into());
            }
            if rnd(6) == 0 {
                name = format!("O{step}");
                outside_write(&store, &id, |p| p.name = name.clone());
                trace.push("o".into());
            }
            let log = store.activity(&id);
            let pick_ts = |k: usize| log[log.len() - 1 - k % log.len()].ts_ms;
            let before_pending = store.pending_review(&id);
            let before_logged = t1905_logged(&store.load(&id).unwrap());
            // op 11 (a received sender's entry after an Accept) cannot happen:
            // received entries all lie below the import's Accept.
            let op = rnd(11);
            let mut ai_op = false;
            let mut undo_check: Option<(Vec<u64>, Project)> = None;
            // An Accept up to the first step the banner showed, with
            // later ones waiting (TEST-2002).
            let mut partial: Option<u64> = None;
            let r: Result<(), StoreError> = match op {
                0..=2 => {
                    ai_op = true;
                    let mut q = store.load(&id).unwrap();
                    match rnd(4) {
                        0 => q.notes = format!("N{}", rnd(3)),
                        1 => q.job.address = format!("Adr{}", rnd(3)),
                        2 => q.job.customer = format!("C{}", rnd(3)),
                        _ => q.notes = settled.as_ref().map_or(String::new(), |p| p.notes.clone()),
                    }
                    store
                        .save_as(Some(id.clone()), &q, "claude", &format!("AI {step}"))
                        .map(|_| ())
                }
                3 => {
                    ai_op = true;
                    store.revert_last(&id, "claude", None).map(|_| ())
                }
                4 => {
                    ai_op = true;
                    store
                        .revert_to(&id, pick_ts(rnd(5)), "claude", None)
                        .map(|_| ())
                }
                5 => {
                    // The AI's own take-back of the newest revert.
                    ai_op = true;
                    let last = log.last().unwrap();
                    if last.undid_from.is_some() {
                        store
                            .take_back_revert(&id, last.ts_ms, last.ts_ms, "claude")
                            .map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                6 => store
                    .revert_to_counted(&id, pick_ts(rnd(5)), USER_ACTOR, None)
                    .map(|_| ()),
                7 => {
                    let last = log.last().unwrap();
                    if last.undid_from.is_some() {
                        store
                            .take_back_revert(&id, last.ts_ms, last.ts_ms, USER_ACTOR)
                            .map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                8 => match &before_pending {
                    Some(p) if p.steps.len() >= 2 && rnd(3) == 0 => {
                        partial = Some(p.steps[0]);
                        store.mark_reviewed(&id, p.steps[0]).map(|_| ())
                    }
                    Some(_) => store
                        .mark_reviewed(&id, log.last().unwrap().ts_ms)
                        .map(|_| ()),
                    None => Ok(()),
                },
                9 => match &before_pending {
                    Some(p) => {
                        let res = store
                            .revert_to(&id, p.since_ts_ms, USER_ACTOR, None)
                            .map(|_| ());
                        // Half the time the user presses Undo right after.
                        if res.is_ok() && rnd(2) == 0 {
                            undo_check = Some((p.steps.clone(), before_logged.clone()));
                        }
                        res
                    }
                    None => Ok(()),
                },
                10 => {
                    // The user's own logged change (a second Tectora, or a
                    // user entry the app logs).
                    let mut q = store.load(&id).unwrap();
                    q.job.customer = format!("Me{}", rnd(3));
                    store
                        .save_as(Some(id.clone()), &q, USER_ACTOR, "my change")
                        .map(|_| ())
                }
                _ => {
                    // A received sender's entry: must not settle anything.
                    let mut q = store.load(&id).unwrap();
                    q.notes = format!("S{}", rnd(3));
                    store
                        .save_as(Some(id.clone()), &q, RECEIVED_USER_ACTOR, "sender")
                        .map(|_| ())
                }
            };
            trace.push(format!("{op}{}", if r.is_err() { "!" } else { "" }));
            let ctx = |trace: &Vec<String>| {
                format!(
                    "seed {seed0} run {run} ai_created {ai_created} trace {trace:?} log {:#?}",
                    store
                        .activity(&id)
                        .iter()
                        .map(|e| (e.ts_ms, e.actor.clone(), e.summary.clone(), e.undid_from))
                        .collect::<Vec<_>>()
                )
            };
            let after_revert_all = t1905_logged(&store.load(&id).unwrap());
            if let Some((steps0, job0)) = undo_check.take() {
                let last = store.activity(&id).last().unwrap().clone();
                let res = store.take_back_revert(&id, last.ts_ms, last.ts_ms, USER_ACTOR);
                trace.push(format!("undo{}", if res.is_err() { "!" } else { "" }));
                let now = t1905_logged(&store.load(&id).unwrap());
                let back = store.pending_review(&id);
                if res.is_ok() && after_revert_all != job0 {
                    if now != job0 {
                        failures.push(format!(
                            "Undo of Revert all did not bring the job back; {}",
                            ctx(&trace)
                        ));
                    }
                    if back.as_ref().map(|p| p.steps.clone()) != Some(steps0.clone()) {
                        failures.push(format!(
                            "Undo of Revert all: review {:?}, before Revert all {:?}; {}",
                            back.map(|p| p.steps),
                            steps0,
                            ctx(&trace)
                        ));
                    }
                }
            }
            let now = store.load(&id).unwrap();
            let logged = t1905_logged(&now);
            let pending = store.pending_review(&id);
            let card = store.summarize(&id).unwrap();
            let listed = listed_by_ai(&store, &id);
            let log2 = store.activity(&id);
            if let Some(p) = &pending {
                if card.changed_by_ai.as_ref().map(|a| a.ts_ms) != p.steps.last().copied() {
                    failures.push(format!(
                        "card != newest step {:?} vs {:?}; {}",
                        card.changed_by_ai.as_ref().map(|a| a.ts_ms),
                        p.steps,
                        ctx(&trace)
                    ));
                }
                if !log2.iter().any(|e| e.ts_ms == p.since_ts_ms) {
                    failures.push(format!("since_ts_ms not in the log; {}", ctx(&trace)));
                }
                for s in &p.steps {
                    match log2.iter().find(|e| e.ts_ms == *s) {
                        Some(e) if !RESERVED_ACTORS.contains(&e.actor.as_str()) => {}
                        _ => failures.push(format!(
                            "step {s} is no AI entry of the log; {}",
                            ctx(&trace)
                        )),
                    }
                }
                if p.steps.is_empty() {
                    failures.push(format!("open review without a step; {}", ctx(&trace)));
                }
            }
            if listed != card.changed_by_ai.is_some() {
                failures.push(format!("by-AI filter != card mark; {}", ctx(&trace)));
            }
            if op == 8 && partial.is_none() && before_pending.is_some() && pending.is_some() {
                failures.push(format!("Accept left a review; {}", ctx(&trace)));
            }
            if now.name != name {
                failures.push(format!(
                    "another program's save was taken out ({:?}, want {name:?}); {}",
                    now.name,
                    ctx(&trace)
                ));
            }
            if op == 9
                && let Err(e) = &r
                && e.code() == "revert_outside"
            {
                failures.push(format!(
                    "Revert all refused an outside save it can tell apart; {}",
                    ctx(&trace)
                ));
            }
            if let (Some(ts), true) = (partial, r.is_ok()) {
                match &pending {
                    Some(p) if p.steps.iter().any(|s| *s <= ts) => failures.push(format!(
                        "an accepted step still waits: {:?} after {ts}; {}",
                        p.steps,
                        ctx(&trace)
                    )),
                    Some(_) => {}
                    None => {
                        // Nothing waits: the later AI entries changed
                        // nothing that stands.
                        let k = log2.iter().position(|e| {
                            e.ts_ms > ts && !RESERVED_ACTORS.contains(&e.actor.as_str())
                        });
                        if let Some(k) = k
                            && let Ok(b) = baseline::undo_onto(&id, &log2, k, Some(now.clone()))
                            && b != now
                        {
                            failures.push(format!(
                                "Accept up to {ts} accepted a later AI step unseen; {}",
                                ctx(&trace)
                            ));
                        }
                    }
                }
            }
            if op == 9 && r.is_ok() && !trace.last().unwrap().starts_with("undo") {
                if pending.is_some() {
                    failures.push(format!("Revert all left a review; {}", ctx(&trace)));
                }
                if settled.as_ref().is_some_and(|s| *s != logged) {
                    failures.push(format!(
                        "Revert all did not end at the settled job; {}",
                        ctx(&trace)
                    ));
                }
                if now.job.number != number {
                    failures.push(format!(
                        "Revert all lost the unlogged edit; {}",
                        ctx(&trace)
                    ));
                }
            }
            if op == 10
                && r.is_ok()
                && log2.len() > log.len()
                && log2
                    .last()
                    .is_some_and(|e| e.actor == USER_ACTOR && e.undid_from.is_none())
                && pending.is_some()
            {
                failures.push(format!(
                    "the user's own logged change left a review open; {}",
                    ctx(&trace)
                ));
            }
            if op == 11 && r.is_ok() && before_pending.is_some() && pending.is_none() {
                failures.push(format!(
                    "a received sender's entry ended the review (settled AI work); {}",
                    ctx(&trace)
                ));
            }
            if ai_op
                && r.is_ok()
                && settled.as_ref().is_some_and(|s| *s != logged)
                && pending.is_none()
            {
                failures.push(format!(
                    "AI step changed the settled job and nothing waits; {}",
                    ctx(&trace)
                ));
            }
            // The oracle's settled job.
            if trace.last().unwrap().starts_with("undo") {
                // back to the open review
            } else if op == 8 && partial.is_some() {
                settled = Some(t1905_logged(
                    pending
                        .as_ref()
                        .and_then(|p| p.before.as_ref())
                        .unwrap_or(&now),
                ));
            } else if op == 8
                || (op == 10 && log2.last().map(|e| e.ts_ms) != log.last().map(|e| e.ts_ms))
                || (!ai_op && op != 11 && op != 10 && pending.is_none())
            {
                settled = Some(logged);
            } else if !ai_op {
                settled = None;
            }
            if failures.len() > 3 {
                break;
            }
        }
        if failures.len() > 3 {
            break;
        }
    }
    let _ = fs::remove_dir_all(&store.dir);
    failures
}

#[test]
fn t2001_review_mixes_with_user_changes_received_entries_undo_and_trim() {
    let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<u64>().ok());
    let seeds: Vec<u64> = match env("T2001_SEED") {
        Some(s) => vec![s],
        None => vec![1, 2, 3, 4],
    };
    let runs = env("T2001_RUNS").unwrap_or(30) as usize;
    let steps = env("T2001_STEPS").unwrap_or(12) as usize;
    let failures: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = seeds
            .iter()
            .map(|&seed| s.spawn(move || t2001_mix(seed, runs, steps)))
            .collect();
        all.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(
        failures.is_empty(),
        "{} failures\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// t2002 (round-20 TEST): A1 by the AI, accepted. The AI reverts A1
/// (accepted work taken out: a step). The user's Revert all puts A1
/// back; the user's Undo of Revert all takes it out again. The review
/// must come back with the same step (round 17 UX-1601, ADR 0006
/// constraint "the user's Undo of Revert all must reopen the review").
#[test]
fn t2002_undo_of_revert_all_over_an_ais_revert_of_accepted_work_reopens_the_review() {
    let store = temp_store("t2002");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    assert!(store.pending_review(&id).is_none());
    store.revert_last(&id, "claude", None).unwrap();
    let open = store
        .pending_review(&id)
        .expect("the AI's revert of accepted work waits");
    assert_eq!(store.load(&id).unwrap().notes, "");
    store
        .revert_to(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(store.load(&id).unwrap().notes, "A1");
    assert!(store.pending_review(&id).is_none());
    let all = store.activity(&id).last().unwrap().ts_ms;
    store.take_back_revert(&id, all, all, USER_ACTOR).unwrap();
    assert_eq!(
        store.load(&id).unwrap().notes,
        "",
        "the Undo took A1 out again"
    );
    let back = store.pending_review(&id);
    let card = store.summarize(&id).unwrap();
    eprintln!(
        "T2002 pending={:?} card={:?}",
        back.as_ref().map(|p| p.steps.clone()),
        card.changed_by_ai.as_ref().map(|a| a.ts_ms)
    );
    assert_eq!(
        back.map(|p| p.steps),
        Some(open.steps),
        "the review comes back after the Undo of Revert all"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// t2003 (round-20 TEST): the same with the user's own creation as the
/// only settled version before A1 (no Accept): A1 waits, the AI reverts
/// it (nothing waits: the job is as the user left it), then a second
/// AI change A2, Revert all, Undo: A2 waits again.
#[test]
fn t2003_undo_of_revert_all_after_an_ais_own_take_out_reopens_the_review() {
    let store = temp_store("t2003");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    store.revert_last(&id, "claude", None).unwrap();
    assert!(store.pending_review(&id).is_none());
    ai_change(&store, &id, 2);
    let open = store.pending_review(&id).expect("A2 waits");
    store
        .revert_to(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert!(store.pending_review(&id).is_none());
    let all = store.activity(&id).last().unwrap().ts_ms;
    store.take_back_revert(&id, all, all, USER_ACTOR).unwrap();
    let back = store.pending_review(&id);
    eprintln!(
        "T2003 pending={:?} open={:?}",
        back.as_ref().map(|p| p.steps.clone()),
        open.steps
    );
    assert_eq!(back.map(|p| p.steps), Some(open.steps));
    let _ = fs::remove_dir_all(&store.dir);
}

/// t2004 (round-20 TEST): the linear-work bound for the two shapes
/// t19_a_long_log_of_reverts_is_read_in_linear_work leaves out: a log
/// in falling time order whose reverts name a time just before their
/// own (each scan back runs to the start without the budget), and a long
/// run of the user's own plain entries (each settles its version chain).
#[test]
fn t2004_falling_times_and_long_user_chains_stay_linear() {
    const N: usize = 20_000;
    const PER_ENTRY: usize = 64;
    let store = temp_store("t2004");
    for shape in 0..2 {
        let id = users_job(&store);
        let log = store.activity(&id);
        let mut e = log[0].clone();
        e.before = None;
        e.after = None;
        e.changes = Vec::new();
        let top = log[0].ts_ms - 10;
        let mut lines = String::new();
        for k in 0..N {
            let t = top - 2 * k as u64;
            e.ts_ms = t;
            if shape == 0 {
                e.actor = "claude".into();
                e.summary = "Reverted: x".into();
                e.undid_from = Some(t - 1);
            } else {
                e.actor = USER_ACTOR.into();
                e.summary = "my change".into();
                e.undid_from = None;
                e.ts_ms = top - 2 * N as u64 + 2 * k as u64;
            }
            lines.push_str(&serde_json::to_string(&e).unwrap());
            lines.push('\n');
        }
        ai_change(&store, &id, 1);
        let path = store.activity_path(&id).unwrap();
        let rest = fs::read_to_string(&path).unwrap();
        fs::write(&path, lines + &rest).unwrap();
        let n = store.activity(&id).len();
        let bound = PER_ENTRY * n;
        let (_, w) = t19_work(|| store.pending_review(&id));
        eprintln!("T2004 shape {shape}: pending_review work {w} for {n} (bound {bound})");
        assert!(w < bound, "shape {shape}: pending_review {w} for {n}");
        // The same log of an older Tectora, without a baseline file: the
        // review is derived from the log once (ADR 0007), in linear work.
        fs::remove_file(store.baseline_path(&id).unwrap()).unwrap();
        let (p, w) = t19_work(|| store.pending_review(&id));
        eprintln!("T2004 shape {shape} derived: work {w} for {n}");
        assert!(p.is_some(), "shape {shape}: the AI's change waits");
        assert!(
            w < bound,
            "shape {shape}: derived pending_review {w} for {n}"
        );
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1901 shape 1 at store level: A1 accepted, the AI reverts it,
/// `n` more AI changes, the AI's revert_to of an old kept change.
fn arch1901_shape1(n: usize) -> (String, String, bool) {
    let store = temp_store(&format!("arch1901a-{n}"));
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store.revert_last(&id, "claude", None).unwrap();
    for i in 0..n {
        let mut q = store.load(&id).unwrap();
        q.job.customer = format!("C{}", i + 1);
        store
            .save_as(
                Some(id.clone()),
                &q,
                "claude",
                &format!("Customer C{}", i + 1),
            )
            .unwrap();
    }
    let log = store.activity(&id);
    let oldest = log
        .iter()
        .find(|e| e.summary.starts_with("Customer") && e.undid_from.is_none())
        .unwrap()
        .ts_ms;
    let oldest = log
        .iter()
        .filter(|e| e.summary.starts_with("Customer"))
        .nth(1)
        .map_or(oldest, |e| e.ts_ms);
    store.revert_to(&id, oldest, "claude", None).unwrap();
    let p = store.load(&id).unwrap();
    let open = store.pending_review(&id);
    let mut after_all = (String::new(), String::new());
    if let Some(o) = &open {
        store
            .revert_to(&id, o.since_ts_ms, USER_ACTOR, None)
            .unwrap();
        let q = store.load(&id).unwrap();
        after_all = (q.notes.clone(), q.job.customer.clone());
    }
    eprintln!(
        "ARCH1901-1 n={n}: notes={:?} customer={:?} open={} after Revert all={:?} still open={}",
        p.notes,
        p.job.customer,
        open.is_some(),
        after_all,
        store.pending_review(&id).is_some()
    );
    let _ = fs::remove_dir_all(&store.dir);
    (after_all.0, after_all.1, open.is_some())
}

#[test]
fn arch1901_shape1_trim() {
    for n in [10, 60] {
        let (notes, customer, open) = arch1901_shape1(n);
        assert!(open, "n={n}: the review is open");
        assert_eq!(
            (notes.as_str(), customer.as_str()),
            ("A1", ""),
            "n={n}: Revert all ends at the accepted job"
        );
    }
}

/// ARCH-1901 shape 2: A1 waits, Revert all, Undo, `n` AI changes, Revert all.
#[test]
fn arch1901_shape2_trim() {
    for n in [10usize, 60] {
        let store = temp_store(&format!("arch1901b-{n}"));
        let id = users_job(&store);
        ai_change(&store, &id, 1);
        let open = store.pending_review(&id).unwrap();
        store
            .revert_to(&id, open.since_ts_ms, USER_ACTOR, None)
            .unwrap();
        let r = store.activity(&id).last().unwrap().ts_ms;
        store.take_back_revert(&id, r, r, USER_ACTOR).unwrap();
        assert_eq!(store.load(&id).unwrap().notes, "A1");
        assert!(
            store.pending_review(&id).is_some(),
            "n={n}: Undo of Revert all reopens"
        );
        for i in 0..n {
            let mut q = store.load(&id).unwrap();
            q.job.customer = format!("C{}", i + 1);
            store
                .save_as(
                    Some(id.clone()),
                    &q,
                    "claude",
                    &format!("Customer C{}", i + 1),
                )
                .unwrap();
        }
        let open = store.pending_review(&id).expect("open");
        store
            .revert_to(&id, open.since_ts_ms, USER_ACTOR, None)
            .unwrap();
        let q = store.load(&id).unwrap();
        eprintln!(
            "ARCH1901-2 n={n}: notes={:?} customer={:?} open={}",
            q.notes,
            q.job.customer,
            store.pending_review(&id).is_some()
        );
        assert_eq!(
            (q.notes.as_str(), q.job.customer.as_str()),
            ("", ""),
            "n={n}"
        );
        assert!(store.pending_review(&id).is_none(), "n={n}");
        let _ = fs::remove_dir_all(&store.dir);
    }
}

/// HUNT-1901's shape: what the review shows is the baseline against now.
#[test]
fn hunt1901_shape() {
    let store = temp_store("hunt1901");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store.revert_last(&id, "claude", None).unwrap();
    ai_change(&store, &id, 3);
    store.revert_last(&id, "claude", None).unwrap();
    let open = store
        .pending_review(&id)
        .expect("the removal of accepted work waits");
    let log = store.activity(&id);
    let names: Vec<_> = open
        .steps
        .iter()
        .map(|t| log.iter().find(|e| e.ts_ms == *t).unwrap().summary.clone())
        .collect();
    eprintln!(
        "HUNT1901 steps={names:?} before.notes={:?} now.notes={:?}",
        open.before.as_ref().map(|p| p.notes.clone()),
        store.load(&id).unwrap().notes
    );
    assert_eq!(open.before.unwrap().notes, "A1");
    // The list names the AI's revert that took the accepted note out,
    // not its later no-op revert of A3 (TEST-1906 a).
    assert_eq!(names, vec!["Reverted: A1".to_string()], "{names:?}");
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1902: t1905's mixes long enough to cross the 50-entry trim
/// (ARCH-1901), seed 1008 among them, in the default run.
#[test]
fn t1905_long_mixes_cross_the_log_trim() {
    let failures: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = [1008u64, 1000, 1017]
            .iter()
            .map(|&seed| s.spawn(move || t1905_mix(seed, 4, 80)))
            .collect();
        all.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// ADR 0007 R3: the user's own unlogged edit of a value the AI set is
/// kept: Revert all refuses and names it, nothing is written; an edit
/// of another value goes into the baseline and Revert all keeps it.
#[test]
fn y_revert_all_keeps_the_users_edit_of_a_value_the_ai_set() {
    let store = temp_store("y-r3");
    let id = users_job(&store);
    let mut q = store.load(&id).unwrap();
    q.parts[0].edges[0].pitch_deg = 41.0;
    store
        .save_as(Some(id.clone()), &q, "claude", "Pitch 41")
        .unwrap();
    let open = store.pending_review(&id).unwrap();
    // The user edits another value: in the baseline too.
    let mut u = store.load(&id).unwrap();
    u.job.number = "N-7".into();
    store.save_checked(&id, &u, &q).unwrap();
    assert_eq!(
        baseline_json(&store, &id)["baseline"]["project"]["job"]["number"],
        "N-7"
    );
    // And the value the AI set.
    let mut v = u.clone();
    v.parts[0].edges[0].pitch_deg = 38.0;
    store.save_checked(&id, &v, &u).unwrap();
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let e = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "revert_conflict", "{e}");
    assert!(e.detail().unwrap().contains("pitch_deg"), "{e}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    // Accept still ends it.
    let last = store.activity(&id).last().unwrap().ts_ms;
    store.mark_reviewed(&id, last).unwrap();
    assert!(store.pending_review(&id).is_none());

    // Without the conflicting edit Revert all keeps the user's number.
    let id = users_job(&store);
    let mut q = store.load(&id).unwrap();
    q.parts[0].edges[0].pitch_deg = 41.0;
    store
        .save_as(Some(id.clone()), &q, "claude", "Pitch 41")
        .unwrap();
    let mut u = q.clone();
    u.job.number = "N-8".into();
    store.save(Some(id.clone()), &u).unwrap();
    let open = store.pending_review(&id).unwrap();
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.project.job.number, "N-8");
    assert_ne!(r.project.parts[0].edges[0].pitch_deg, 41.0);
    assert_eq!((r.undone, r.undone_ai), (1, 1));
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ADR 0007 R6 / R7: the user's Undo past work accepted before the
/// review (a revert from an older entry) settles what it writes; its
/// Redo brings the review's baseline back with the job. The AI's
/// waiting change keeps waiting either way.
#[test]
fn y_undo_past_accepted_work_and_its_redo_keep_the_review_right() {
    let store = temp_store("y-r6");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    // No review: the user's Undo of the accepted A1.
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.project, created);
    assert!(store.pending_review(&id).is_none());
    let undo = r.entry_ts_ms.unwrap();
    // Redo: A1 is back, as accepted.
    store.take_back_revert(&id, undo, undo, USER_ACTOR).unwrap();
    assert_eq!(store.load(&id).unwrap().notes, "A1");
    assert!(store.pending_review(&id).is_none());

    // With a review open: A2 waits, the user undoes back past A1.
    let a2 = ai_change(&store, &id, 2);
    assert_eq!(store.pending_review(&id).unwrap().steps, vec![a2]);
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.project, created);
    assert!(store.pending_review(&id).is_none(), "the user's decision");
    let undo = r.entry_ts_ms.unwrap();
    let redo = store.take_back_revert(&id, undo, undo, USER_ACTOR).unwrap();
    let p = store.load(&id).unwrap();
    assert_eq!((p.notes.as_str(), p.job.address.as_str()), ("A1", "A2"));
    let back = store.pending_review(&id).expect("A2 waits again");
    assert_eq!(back.before.unwrap().notes, "A1");
    // ARCH-2003: Undo, Redo, Undo, Redo again: R7 is a swap, so the
    // banner is none, 1, none, 1 and the baseline the accepted A1.
    let mut last = redo.entry_ts_ms.unwrap();
    for (round, waits) in [false, true, false, true].into_iter().enumerate() {
        let r = store.take_back_revert(&id, last, last, USER_ACTOR).unwrap();
        last = r.entry_ts_ms.unwrap();
        let p = store.load(&id).unwrap();
        let review = store.pending_review(&id);
        assert_eq!(review.is_some(), waits, "round {round}");
        if waits {
            let review = review.unwrap();
            assert_eq!(review.steps, vec![a2], "round {round}");
            assert_eq!(review.before.unwrap().notes, "A1", "round {round}");
            assert_eq!((p.notes.as_str(), p.job.address.as_str()), ("A1", "A2"));
        } else {
            assert_eq!(p, created, "round {round}");
        }
    }
    // And the banner's Revert all then keeps the accepted A1.
    let open = store.pending_review(&id).unwrap();
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(
        (r.project.notes.as_str(), r.project.job.address.as_str()),
        ("A1", "")
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-1905's core half: Revert all names the review the banner showed;
/// after Accept (or once another review is open) it is stale and
/// nothing is written.
#[test]
fn y_revert_all_of_a_review_accepted_meanwhile_is_stale() {
    let store = temp_store("y-stale");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let shown = store.pending_review(&id).unwrap();
    store.mark_reviewed(&id, a1).unwrap();
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let n = store.activity(&id).len();
    let e = store
        .revert_review(&id, shown.since_ts_ms, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale", "{e}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    assert_eq!(store.activity(&id).len(), n);
    // A new review starts at A2: the old banner's start is stale too.
    let a2 = ai_change(&store, &id, 2);
    let e = store
        .revert_review(&id, shown.since_ts_ms, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale");
    let r = store.revert_review(&id, a2, USER_ACTOR, None).unwrap();
    assert_eq!(r.project.notes, "A1", "the accepted change stays");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ADR 0007: the baseline moves with the job to the trash and back,
/// is removed with a purged job, and blocks its id from a new job.
#[test]
fn y_the_review_survives_delete_and_restore() {
    let store = temp_store("y-trash");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    let before = store.pending_review(&id).unwrap();
    let entry = store.delete(&id, USER_ACTOR, "gone").unwrap();
    assert!(!store.baseline_path(&id).unwrap().exists());
    let back = store.restore(&entry.entry).unwrap();
    assert_eq!(back, id);
    assert_eq!(store.pending_review(&id), Some(before));
    store.purge(&id).unwrap();
    assert!(!store.baseline_path(&id).unwrap().exists());
    let _ = fs::remove_dir_all(&store.dir);
}

/// UX-1905 (owner decision 2 of round 20): the app's Duplicate and new
/// job from this roof carry a waiting AI change with the same banner:
/// the same steps, the copy's own name in the baseline, and Revert all
/// takes the AI's change out of the copy only.
#[test]
fn y_a_copy_carries_the_waiting_review() {
    let store = temp_store("y-copy");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    ai_change(&store, &id, 1);
    // The AI also set the customer the new job replaces.
    ai_change(&store, &id, 3);
    let src = store.pending_review(&id).unwrap();
    let mut p = store.load(&id).unwrap();
    crate::library::prepare_copy(
        &mut p,
        "Copy",
        Some(JobInfo {
            customer: "Other".into(),
            ..Default::default()
        }),
    );
    let copy = store.copy_job(&id, &p, false, None).unwrap();
    let review = store.pending_review(&copy).expect("the copy waits too");
    assert_eq!(review.steps, src.steps);
    let base = review.before.clone().unwrap();
    assert_eq!((base.name.as_str(), base.notes.as_str()), ("Copy", ""));
    assert!(store.summarize(&copy).unwrap().changed_by_ai.is_some());
    assert!(listed_by_ai(&store, &copy));
    let r = store
        .revert_review(&copy, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.project.notes, created.notes);
    assert_eq!(
        (r.project.name.as_str(), r.project.job.customer.as_str()),
        ("Copy", "Other")
    );
    assert!(store.pending_review(&copy).is_none());
    assert_eq!(
        store.pending_review(&id),
        Some(src),
        "the source is untouched"
    );
    // A job with no waiting change is copied without a log.
    let plain = users_job(&store);
    let q = store.load(&plain).unwrap();
    let c2 = store.copy_job(&plain, &q, false, None).unwrap();
    assert!(store.activity(&c2).is_empty());
    assert!(store.pending_review(&c2).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ADR 0007: a job of an older Tectora (a log, no baseline file) keeps
/// its open review, derived once from the log with what its Revert all
/// wrote (the editor's unlogged edit kept), and written at the next
/// write; a closed one stays closed.
#[test]
fn y_an_older_jobs_review_is_derived_once_and_written() {
    let store = temp_store("y-migrate");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let mut u = store.load(&id).unwrap();
    u.job.number = "N-1".into();
    store.save(Some(id.clone()), &u).unwrap();
    let open = store.pending_review(&id).unwrap();
    fs::remove_file(store.baseline_path(&id).unwrap()).unwrap();
    let derived = store.pending_review(&id).expect("still open");
    assert_eq!(derived.since_ts_ms, a1);
    assert_eq!(derived.steps, open.steps);
    let mut want = created.clone();
    want.job.number = "N-1".into();
    assert_eq!(derived.before.as_ref(), Some(&want));
    assert!(
        !store.baseline_path(&id).unwrap().exists(),
        "reads write nothing"
    );
    let a2 = ai_change(&store, &id, 2);
    assert_eq!(baseline_json(&store, &id)["baseline"]["since_ts_ms"], a1);
    let r = store.revert_review(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.project, want);
    assert_eq!(r.undone_ai, 2);
    let _ = a2;
    // Accepted in the older Tectora: no review, and Accept writes the
    // settled state so the log is not read for it again.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    fs::remove_file(store.baseline_path(&id).unwrap()).unwrap();
    store.mark_reviewed(&id, a1).unwrap();
    assert!(store.pending_review(&id).is_none());
    assert!(baseline_json(&store, &id)["baseline"].is_null());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ADR 0007: the baseline file is untrusted. A link, a folder, garbage,
/// a file of a newer format or with a hostile shape counts as missing
/// (the review is derived from the log); nothing panics, and a link's
/// target is never written.
#[test]
fn y_a_damaged_or_foreign_baseline_file_counts_as_missing() {
    let store = temp_store("y-hostile");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    let good = fs::read(&path).unwrap();
    let mut newer = baseline_json(&store, &id);
    newer["format"] = serde_json::json!(99);
    let mut many = baseline_json(&store, &id);
    many["baseline"]["conflicts"] = serde_json::json!(vec!["x"; baseline::MAX_CONFLICTS + 1]);
    for bad in [
        b"{".to_vec(),
        b"null".to_vec(),
        b"{\"format\":1,\"baseline\":{\"since_ts_ms\":-1}}".to_vec(),
        newer.to_string().into_bytes(),
        many.to_string().into_bytes(),
    ] {
        fs::write(&path, &bad).unwrap();
        let p = store.pending_review(&id).expect("derived from the log");
        assert_eq!(p.since_ts_ms, a1);
    }
    #[cfg(unix)]
    {
        let outside = store.dir.with_extension("outside.json");
        fs::write(&outside, &good).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&outside, &path).unwrap();
        assert_eq!(store.pending_review(&id).unwrap().since_ts_ms, a1);
        store.mark_reviewed(&id, a1).unwrap();
        assert!(store.pending_review(&id).is_none());
        assert_eq!(fs::read(&outside).unwrap(), good, "never written through");
        let _ = fs::remove_file(&outside);
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// ADR 0007 R10 (owner decision 1 of round 21; until round 20 this
/// test was `y_revert_all_refuses_after_another_programs_unlogged_save`
/// and expected `revert_outside`): another program's unlogged save (an
/// older Tectora on the same folder) while the AI's change waits is the
/// colleague's edit: Revert all keeps it; the Revert of the single step
/// keeps it too.
#[test]
fn y_revert_all_keeps_another_programs_unlogged_save() {
    let store = temp_store("y-digest");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let mut other = store.load(&id).unwrap();
    other.job.number = "by an older Tectora".into();
    fs::write(store.path(&id).unwrap(), other.to_json().unwrap()).unwrap();
    let r = store.revert_review(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(
        (r.project.notes.as_str(), r.project.job.number.as_str()),
        ("", "by an older Tectora")
    );
    assert!(store.pending_review(&id).is_none());
    // The same with the Revert of the single step.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    outside_write(&store, &id, |p| p.job.number = "by an older Tectora".into());
    let p = store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    assert_eq!(
        (p.notes.as_str(), p.job.number.as_str()),
        ("", "by an older Tectora")
    );
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1906 (b) and (c): the user's put-back of the offer's figures
/// between two AI changes stays after Revert all (R3); Revert all of an
/// AI's new job counts its later step, not the creation.
#[test]
fn y_revert_all_keeps_a_put_back_and_counts_no_creation() {
    let store = temp_store("y-1906");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let mut q = store.load(&id).unwrap();
    q.notes = "A1".into();
    store.save_as(Some(id.clone()), &q, "claude", "A1").unwrap();
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let mut q = store.load(&id).unwrap();
    q.job.address = "A2".into();
    store.save_as(Some(id.clone()), &q, "claude", "A2").unwrap();
    let open = store.pending_review(&id).unwrap();
    assert_eq!(open.count, 2);
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(
        (r.project.notes.as_str(), r.project.job.address.as_str()),
        ("", "")
    );
    assert_eq!(r.project.result_snapshot, Some(offer), "the put-back stays");
    assert_eq!(r.undone_ai, 2);

    let mut p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, "claude", "Created by AI").unwrap();
    p.notes = "AI note".into();
    store
        .save_as(Some(id.clone()), &p, "claude", "Note")
        .unwrap();
    let open = store.pending_review(&id).unwrap();
    assert_eq!(open.count, 2, "the creation and the note");
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.undone_ai, 1, "the creation is no change taken out");
    assert_eq!(r.project.notes, "");
    assert!(
        store.pending_review(&id).is_some(),
        "the creation still waits"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1903: a small log out of time order (the middle entry dated
/// earlier) with an AI revert naming a time no entry has: what the
/// revert covers decides the listed steps, and Revert all ends at the
/// baseline.
#[test]
fn y_an_out_of_order_log_lists_what_its_revert_left() {
    let store = temp_store("y-order");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let _a2 = ai_change(&store, &id, 2);
    let a3 = ai_change(&store, &id, 3);
    let path = store.activity_path(&id).unwrap();
    let mut log = store.activity(&id);
    // A2 dated before A1; A3 turned into the AI's revert from a time
    // after A1 that no entry has. Read by time, it covers the entries
    // logged from then on: none, as A2 is dated earlier.
    log[2].ts_ms = a1 - 5;
    log[3].undid_from = Some(a1 + 1);
    log[3].summary = "Reverted: A2".into();
    let mut after = log[2].after.clone().unwrap();
    after.job.customer = String::new();
    log[3].after = Some(after.clone());
    let text: String = log
        .iter()
        .map(|e| serde_json::to_string(e).unwrap() + "\n")
        .collect();
    fs::write(&path, text).unwrap();
    fs::write(store.path(&id).unwrap(), after.to_json().unwrap()).unwrap();
    let open = store.pending_review(&id).unwrap();
    assert_eq!(
        open.steps,
        vec![a1, a1 - 5],
        "the revert covers nothing that stands"
    );
    assert_eq!(
        open.before.as_ref().map(|p| p.notes.as_str()),
        Some(created.notes.as_str())
    );
    let _ = a3;
    // The file was written behind the store's back, but it is the job
    // of the log's newest entry: the log explains it (R10, case 2;
    // until round 20 this first Revert all answered `revert_outside`
    // and the test saved the job once more before it).
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.project, created);
    assert_eq!(r.undone_ai, 2);
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}
