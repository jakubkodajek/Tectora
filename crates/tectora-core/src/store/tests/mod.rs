//! Shared setup of the store tests.

use super::*;
use crate::examples;

mod activity;
mod check;
mod check_notice;
mod files;
mod fsio;
mod ids;
mod recalc;
mod revert;
mod review;
mod review_baseline;
mod review_outside;
mod review_versions;
mod save;
mod summary;
mod trash;

/// A store of its own for one test. Its cards wait for their figures
/// up to [`TEST_BUDGET`], not the app's half second: on a busy runner a
/// card read after the budget made tests that check the figures fail at
/// random (audit 2026-11-22 TEST-603). Tests of the budget itself set
/// their own ([`Store::with_summary_budget`]).
fn temp_store(name: &str) -> Store {
    // Unique across processes and threads (audit r22 SHAPE2: two test
    // runs on one machine got the same folder from the clock alone).
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-test-{name}-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    Store::new(dir).unwrap().with_summary_budget(TEST_BUDGET)
}

/// How long a test's card waits for its figures.
const TEST_BUDGET: std::time::Duration = std::time::Duration::from_secs(60);

/// Runs `f` on its own thread and fails the test when it does not
/// answer within `secs` (a spinning loop must not hang the test run).
fn within<T: Send + 'static>(secs: u64, what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(std::time::Duration::from_secs(secs))
        .unwrap_or_else(|_| panic!("{what}: no answer within {secs} s"))
}

/// A gable offer whose result an older engine stored with a roof area
/// 2 m² off (a calculation fixed since), saved to a new library.
/// An offer whose result an older engine took from this design: saved
/// by this engine, then file and origin set back as engine 0.0.1 with
/// figures `extra` m2 off would have left them.
fn old_offer_off_by(store: &Store, extra: f64) -> (String, Project) {
    old_offer_of(store, examples::find("gable").unwrap().project(), extra)
}

/// [`old_offer_off_by`] of the design `p`, a job in status offer (only
/// offers are recalculated, UX-702g).
fn old_offer_of(store: &Store, mut p: Project, extra: f64) -> (String, Project) {
    p.job.status = crate::model::JobStatus::Offer;
    p.result_snapshot = Some(crate::snapshot::take(&p));
    let id = store.save(None, &p).unwrap();
    let taken = p.result_snapshot.as_ref().unwrap().taken_ms;
    let mut origin = store.result_origin(&id, taken).expect("origin recorded");
    let s = p.result_snapshot.as_mut().unwrap();
    s.engine_version = "0.0.1".into();
    s.roof_area += extra;
    fs::write(store.path(&id).unwrap(), p.to_json().unwrap()).unwrap();
    origin.checked = "0.0.1".into();
    store.write_result_origin(&id, &origin).unwrap();
    (id, p)
}

fn old_offer(store: &Store) -> (String, Project) {
    old_offer_off_by(store, 2.0)
}

/// `n` logged saves of `id` by an AI, each changing the notes.
fn logged_saves(store: &Store, id: &str, n: usize) {
    for i in 0..n {
        let mut q = store.load(id).unwrap();
        q.notes = format!("AI note {i}");
        store
            .save_as(Some(id.to_string()), &q, "claude", "Notes")
            .unwrap();
    }
}

/// `n` arrays inside each other.
fn nested(n: usize) -> serde_json::Value {
    let mut v = serde_json::json!([]);
    for _ in 1..n {
        v = serde_json::Value::Array(vec![v]);
    }
    v
}

/// A job the user created, for the review tests of round 16.
fn users_job(store: &Store) -> String {
    let p = examples::find("gable").unwrap().project();
    store.save_as(None, &p, USER_ACTOR, "Created").unwrap()
}

/// The AI's change `n` of [`users_job`]: A1 the notes, A2 the address,
/// later ones the customer. Returns its log time.
fn ai_change(store: &Store, id: &str, n: usize) -> u64 {
    let mut q = store.load(id).unwrap();
    match n {
        1 => q.notes = "A1".into(),
        2 => q.job.address = "A2".into(),
        _ => q.job.customer = format!("A{n}"),
    }
    store
        .save_as(Some(id.to_string()), &q, "claude", &format!("A{n}"))
        .unwrap();
    store.activity(id).last().unwrap().ts_ms
}

// ---- Round 18 (audit 2026-11-24): what a revert did ----

/// Whether the by-AI library query lists job `id`.
fn listed_by_ai(store: &Store, id: &str) -> bool {
    let (all, _) = store.scan().unwrap();
    let q = crate::library::Query {
        by_ai: true,
        ..Default::default()
    };
    crate::library::search(all, &q)
        .unwrap()
        .iter()
        .any(|c| c.id == id)
}

/// The job without what the editor saves unlogged in [`t1905_mix`]
/// (the job number) and another program saves in [`t2001_mix`] (the
/// name), to compare it with the job the user settled.
fn t1905_logged(p: &Project) -> Project {
    let mut p = p.clone();
    p.job.number = String::new();
    p.name = String::new();
    p
}

/// One random mix of [`t1905_random_review_mixes_never_accept_an_ai_change_unseen`]
/// from `seed`: `runs` jobs of `steps` steps each. Returns the
/// failures it saw.
fn t1905_mix(seed0: u64, runs: usize, steps: usize) -> Vec<String> {
    let mut seed = seed0;
    let mut rnd = |n: usize| -> usize {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % n.max(1)
    };
    // A second generator for the editor's unlogged saves, so the
    // mixes of the first one stay those the audit ran (seeds 11 and 33
    // failed with the round-18 rule).
    let mut seed2 = seed0 ^ 0x9e37_79b9_7f4a_7c15;
    let mut rnd2 = |n: usize| -> usize {
        seed2 = seed2
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed2 >> 33) as usize) % n.max(1)
    };
    let store = temp_store(&format!("t1905-{seed0}"));
    let mut failures: Vec<String> = Vec::new();
    for run in 0..runs {
        let id = users_job(&store);
        let mut settled = Some(t1905_logged(&store.load(&id).unwrap()));
        // What the editor last saved unlogged: Revert all keeps it.
        let mut number = String::new();
        let mut trace: Vec<String> = Vec::new();
        for step in 0..steps {
            // The editor's own save of a field no AI step touches,
            // before one step in four: no log entry.
            if rnd2(4) == 0 {
                let mut q = store.load(&id).unwrap();
                number = format!("U{step}");
                q.job.number = number.clone();
                store.save(Some(id.clone()), &q).unwrap();
                trace.push("u".into());
            }
            let log = store.activity(&id);
            let pick_ts = |k: usize| log[log.len() - 1 - k % log.len()].ts_ms;
            let op = rnd(8);
            let mut ai_op = false;
            let r: Result<(), StoreError> = match op {
                0 | 1 => {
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
                2 => {
                    ai_op = true;
                    store.revert_last(&id, "claude", None).map(|_| ())
                }
                3 => {
                    ai_op = true;
                    let ts = pick_ts(rnd(4));
                    store.revert_to(&id, ts, "claude", None).map(|_| ())
                }
                4 => {
                    let ts = pick_ts(rnd(4));
                    store
                        .revert_to_counted(&id, ts, USER_ACTOR, None)
                        .map(|_| ())
                }
                5 => {
                    // The user's Undo of the newest revert (a take-back).
                    let last = log.last().unwrap();
                    if last.undid_from.is_some() {
                        store
                            .take_back_revert(&id, last.ts_ms, last.ts_ms, USER_ACTOR)
                            .map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                // Accept of everything the editor shows.
                6 => match store.pending_review(&id) {
                    Some(_) => store
                        .mark_reviewed(&id, log.last().unwrap().ts_ms)
                        .map(|_| ()),
                    None => Ok(()),
                },
                _ => match store.pending_review(&id) {
                    Some(p) => store
                        .revert_to(&id, p.since_ts_ms, USER_ACTOR, None)
                        .map(|_| ()),
                    None => Ok(()),
                },
            };
            trace.push(format!("{op}{}", if r.is_err() { "!" } else { "" }));
            let now = store.load(&id).unwrap();
            let logged = t1905_logged(&now);
            let pending = store.pending_review(&id);
            let card = store.summarize(&id).unwrap();
            let listed = listed_by_ai(&store, &id);
            let ctx = || {
                format!(
                    "seed {seed0} run {run} trace {trace:?} log {:#?}",
                    store
                        .activity(&id)
                        .iter()
                        .map(|e| (e.ts_ms, e.actor.clone(), e.summary.clone(), e.undid_from))
                        .collect::<Vec<_>>()
                )
            };
            if let Some(p) = &pending
                && card.changed_by_ai.as_ref().map(|a| a.ts_ms) != p.steps.last().copied()
            {
                failures.push(format!(
                    "card mark != newest waiting step: {:?} vs {:?}; {}",
                    card.changed_by_ai.as_ref().map(|a| a.ts_ms),
                    p.steps,
                    ctx()
                ));
            }
            if listed != card.changed_by_ai.is_some() {
                failures.push(format!("by-AI filter != card mark; {}", ctx()));
            }
            if op == 7 && r.is_ok() && settled.as_ref().is_some_and(|s| *s != logged) {
                failures.push(format!(
                    "I5: Revert all did not end at the settled job; {}",
                    ctx()
                ));
            }
            if op == 7 && r.is_ok() && now.job.number != number {
                failures.push(format!(
                    "Revert all lost the editor's unlogged edit; {}",
                    ctx()
                ));
            }
            if op == 6 && pending.is_some() {
                failures.push(format!("Accept left a review; {}", ctx()));
            }
            if pending.as_ref().is_some_and(|p| p.steps.is_empty()) {
                failures.push(format!("open review without a step; {}", ctx()));
            }
            if op == 7 && pending.is_some() {
                failures.push(format!("Revert all left a review; {}", ctx()));
            }
            if ai_op
                && r.is_ok()
                && settled.as_ref().is_some_and(|s| *s != logged)
                && pending.is_none()
            {
                failures.push(format!(
                    "AI step changed the settled job and nothing waits; {}",
                    ctx()
                ));
            }
            if op == 6 || (!ai_op && pending.is_none()) {
                settled = Some(logged);
            } else if !ai_op {
                // The user stepped while AI work waits: what is settled
                // is not known here.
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

/// The work [`LOG_WORK`] counts while `f` runs.
fn t19_work<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = LOG_WORK.with(|w| w.get());
    let out = f();
    (out, LOG_WORK.with(|w| w.get()) - before)
}

/// The baseline file of `id` as JSON.
fn baseline_json(store: &Store, id: &str) -> serde_json::Value {
    serde_json::from_slice(&fs::read(store.baseline_path(id).unwrap()).unwrap()).unwrap()
}

// ---- Round 21 (audit 2026-11-24): R10, an older Tectora's Accept,
// conflicts that end, R7 as a swap ----

/// Writes job `id` as another program does: no log entry, no baseline.
fn outside_write(store: &Store, id: &str, f: impl FnOnce(&mut Project)) -> Project {
    let mut p = store.load(id).unwrap();
    f(&mut p);
    fs::write(store.path(id).unwrap(), p.to_json().unwrap()).unwrap();
    p
}

/// The colleague's two edits of [`outside_write`] in the R10 tests.
fn colleague(p: &mut Project) {
    p.job.number = "OLD-TECTORA".into();
    p.parts[0].edges[1].overhang = 0.9;
}
