//! Reverts and their summaries.

use super::*;

/// Design A item 4 (ERR-801): "revert the latest change" names the
/// entry the button was drawn on; when an AI saved meanwhile nothing is
/// undone.
#[test]
fn revert_last_refuses_when_another_change_is_the_latest_by_now() {
    let store = temp_store("revert-expect");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut a = p.clone();
    a.notes = "first".into();
    store
        .save_as(Some(id.clone()), &a, "claude", "First")
        .unwrap();
    let first = store.activity(&id).last().unwrap().ts_ms;
    let mut b = a.clone();
    b.name = "Second".into();
    store
        .save_as(Some(id.clone()), &b, "claude", "Second")
        .unwrap();
    let e = store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(first))
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale");
    assert_eq!(e.id(), Some(id.as_str()));
    assert_eq!(store.load(&id).unwrap(), b);
    assert_eq!(store.activity(&id).len(), 2);
    let second = store.activity(&id).last().unwrap().ts_ms;
    let back = store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(second))
        .unwrap();
    assert_eq!(back, a);
    // The next one to undo is the first by now.
    assert_eq!(
        store
            .revert_last_expecting(&id, USER_ACTOR, None, Some(first))
            .unwrap(),
        p
    );
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn revert_all_after_more_ai_steps_than_the_log_keeps_restores_the_users_version() {
    // ERR-015: the trimmed log must keep the entry that holds the
    // version before the pending AI changes.
    let store = temp_store("long-review");
    let mut p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, USER_ACTOR, "create").unwrap();
    let mine = p.clone();
    for i in 1..=ACTIVITY_KEEP + 5 {
        p.parts[0].edges[0].overhang = 0.5 + i as f64 / 100.0;
        store
            .save_as(Some(id.clone()), &p, "claude", &format!("step {i}"))
            .unwrap();
    }
    assert_eq!(store.activity(&id).len(), ACTIVITY_KEEP);
    let pending = store.pending_review(&id).unwrap();
    assert_eq!(pending.before.as_ref(), Some(&mine));
    // The review starts at the AI's first step, which the log no longer
    // holds; Revert all from there writes the baseline (ADR 0007; was:
    // the oldest kept entry stood for it).
    let oldest = store.activity(&id)[0].ts_ms;
    assert!(pending.since_ts_ms < oldest);
    assert_eq!(
        store
            .revert_to(&id, pending.since_ts_ms, USER_ACTOR, None)
            .unwrap(),
        mine
    );
    assert_eq!(store.load(&id).unwrap(), mine);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn records_activity_and_reverts() {
    let store = temp_store("activity");
    let a = examples::find("hip").unwrap().project();
    let id = store
        .save_as(None, &a, "claude", "Created hip roof")
        .unwrap();
    let mut b = a.clone();
    b.parts[0].edges[0].pitch_deg = 45.0;
    store
        .save_as(Some(id.clone()), &b, "claude", "Steeper front")
        .unwrap();

    let log = store.activity(&id);
    assert_eq!(log.len(), 2);
    assert!(log[0].before.is_none());
    assert_eq!(log[1].before.as_ref(), Some(&a));
    assert_eq!(
        store.summarize(&id).unwrap().last_activity.unwrap().summary,
        "Steeper front"
    );

    assert_eq!(store.revert_last(&id, USER_ACTOR, None).unwrap(), a);
    assert_eq!(store.load(&id).unwrap(), a);

    // Two agent steps undone together.
    store
        .save_as(Some(id.clone()), &b, "claude", "Step 1")
        .unwrap();
    let first = store.activity(&id).last().unwrap().ts_ms;
    let mut c = b.clone();
    c.parts[0].edges[1].overhang = 0.9;
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &c, "claude", "Step 2")
        .unwrap();
    // The user's revert of one step ends no review (audit 2026-11-23
    // UX-1501, owner decision 1 of round 16): the AI's creation, which
    // the user neither reverted nor accepted, still waits with the two
    // new steps; the reverted step is none.
    let created = store.activity(&id)[0].ts_ms;
    let review = store.pending_review(&id).unwrap();
    assert_eq!((review.count, review.since_ts_ms), (3, created));
    assert_eq!(review.steps[1], first);
    assert_eq!(review.before, None, "created by the agent");
    assert_eq!(review.actors, ["claude"]);
    assert_eq!(store.revert_to(&id, first, USER_ACTOR, None).unwrap(), a);
    assert_eq!(store.load(&id).unwrap(), a);
    // The user's revert takes the steps it undid out of the review.
    assert_eq!(store.pending_review(&id).unwrap().steps, vec![created]);
    store.delete(&id, USER_ACTOR, "test").unwrap();
    assert!(store.activity(&id).is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-001: the app saves its own edits without a log entry; reverting
/// the AI step before them must not throw them away.
#[test]
fn reverting_an_ai_change_keeps_the_users_later_edits() {
    let store = temp_store("revert-keeps-user");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let mut ai = a.clone();
    ai.parts[0].edges[3].pitch_deg = 44.0;
    store
        .save_as(Some(id.clone()), &ai, "claude", "Steeper wall 4")
        .unwrap();
    let ts = store.activity(&id).last().unwrap().ts_ms;
    // The user's own correction, autosaved by the app (not logged).
    let mut mine = ai.clone();
    mine.parts[0].edges[0].overhang = 0.9;
    store.save(Some(id.clone()), &mine).unwrap();

    let mut want = a.clone();
    want.parts[0].edges[0].overhang = 0.9;
    assert_eq!(store.revert_last(&id, USER_ACTOR, None).unwrap(), want);
    assert_eq!(store.load(&id).unwrap(), want);

    // The same through "revert all".
    store
        .save_as(Some(id.clone()), &mine, USER_ACTOR, "again")
        .unwrap();
    let mut ai2 = mine.clone();
    ai2.parts[0].edges[3].pitch_deg = 44.0;
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai2, "claude", "Steeper wall 4")
        .unwrap();
    let ts2 = store.activity(&id).last().unwrap().ts_ms;
    assert_ne!(ts, ts2);
    let mut mine2 = ai2.clone();
    mine2.parts[0].edges[1].overhang = 0.7;
    store.save(Some(id.clone()), &mine2).unwrap();
    let mut want2 = want.clone();
    want2.parts[0].edges[1].overhang = 0.7;
    assert_eq!(store.revert_to(&id, ts2, USER_ACTOR, None).unwrap(), want2);
    assert_eq!(store.load(&id).unwrap(), want2);
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-001: "Revert all" over several AI steps keeps an edit the user
/// made between them (the app autosaves it without a log entry), and
/// refuses when that edit is in a value one of the steps set.
#[test]
fn revert_all_keeps_the_users_edit_between_two_ai_steps() {
    let store = temp_store("revert-all-between");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let mut ai = a.clone();
    ai.parts[0].edges[3].pitch_deg = 44.0;
    store
        .save_as(Some(id.clone()), &ai, "claude", "Steeper wall 4")
        .unwrap();
    let first = store.activity(&id).last().unwrap().ts_ms;
    let mut mine = ai.clone();
    mine.parts[0].edges[0].overhang = 0.9;
    store.save(Some(id.clone()), &mine).unwrap();
    let mut ai2 = mine.clone();
    ai2.parts[0].edges[2].pitch_deg = 41.0;
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai2, "claude", "Steeper wall 3")
        .unwrap();

    let mut want = a.clone();
    want.parts[0].edges[0].overhang = 0.9;
    assert_eq!(store.revert_to(&id, first, USER_ACTOR, None).unwrap(), want);
    assert_eq!(store.load(&id).unwrap(), want);

    // The user's edit between the steps is in the value the first step
    // set: refused, nothing changed or logged.
    let mut ai = want.clone();
    ai.parts[0].edges[3].pitch_deg = 44.0;
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai, "claude", "Steeper wall 4")
        .unwrap();
    let first = store.activity(&id).last().unwrap().ts_ms;
    let mut mine = ai.clone();
    mine.parts[0].edges[3].pitch_deg = 40.0;
    store.save(Some(id.clone()), &mine).unwrap();
    let mut ai2 = mine.clone();
    ai2.parts[0].edges[2].pitch_deg = 41.0;
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai2, "claude", "Steeper wall 3")
        .unwrap();
    let n = store.activity(&id).len();
    let err = store.revert_to(&id, first, USER_ACTOR, None).unwrap_err();
    assert_eq!(err.code(), "revert_conflict");
    assert_eq!(store.load(&id).unwrap(), ai2);
    assert_eq!(store.activity(&id).len(), n, "nothing logged");
    let _ = fs::remove_dir_all(&store.dir);
}

/// HUNTIO-002: a second "revert the latest change" undoes one more
/// step instead of putting back the change the first one undid.
#[test]
fn reverting_twice_goes_two_steps_back() {
    let store = temp_store("revert-twice");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let pitch = |p: &Project| p.parts[0].edges[0].pitch_deg;
    let mut prev = a.clone();
    for (deg, what) in [(30.0, "to 30"), (20.0, "to 20")] {
        let mut next = prev.clone();
        next.parts[0].edges[0].pitch_deg = deg;
        std::thread::sleep(std::time::Duration::from_millis(2));
        store
            .save_as(Some(id.clone()), &next, "claude", what)
            .unwrap();
        prev = next;
    }
    std::thread::sleep(std::time::Duration::from_millis(2));
    assert_eq!(
        pitch(&store.revert_last(&id, "claude", None).unwrap()),
        30.0
    );
    std::thread::sleep(std::time::Duration::from_millis(2));
    let back = store.revert_last(&id, "claude", None).unwrap();
    assert_eq!(pitch(&back), pitch(&a));
    assert_eq!(
        store.activity(&id).last().unwrap().summary,
        format!("{REVERTED_PREFIX}to 30")
    );
    // A third one never brings a reverted pitch back.
    std::thread::sleep(std::time::Duration::from_millis(2));
    if let Ok(p) = store.revert_last(&id, "claude", None) {
        assert_eq!(pitch(&p), pitch(&a));
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 HUNT-904: the AI's reason of a revert and of a
/// put-back is its own field on the entry and the history item, also
/// when the AI's texts themselves contain " (reason: ".
#[test]
fn the_reason_of_a_revert_or_a_put_back_is_its_own_field() {
    let store = temp_store("reason-field");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let mut ai = a.clone();
    ai.notes = "x".into();
    store
        .save_as(Some(id.clone()), &ai, "claude", "Note (reason: drawing)")
        .unwrap();
    store
        .revert_last(&id, "claude", Some(" Mistake (reason: typo) fixed "))
        .unwrap();
    let entry = store.activity(&id).last().unwrap().clone();
    assert_eq!(
        entry.reason.as_deref(),
        Some("Mistake (reason: typo) fixed")
    );
    assert_eq!(
        entry.summary,
        format!(
            "{REVERTED_PREFIX}Note (reason: drawing){REVERT_REASON_OPEN}Mistake (reason: typo) fixed)"
        )
    );
    assert_eq!(
        store.activity_items(&id)[0].reason.as_deref(),
        Some("Mistake (reason: typo) fixed")
    );
    // An ordinary save has none.
    let log = store.activity(&id);
    assert!(log[..log.len() - 1].iter().all(|e| e.reason.is_none()));

    let (oid, _) = old_offer(&store);
    let done = store.refresh_entry(&oid).unwrap().expect("recalculated");
    store
        .restore_offer_result(
            &oid,
            done.entry_ts_ms,
            "claude",
            Some("Signed (reason: contract)"),
        )
        .unwrap();
    let item = &store.activity_items(&oid)[0];
    assert_eq!(item.reason.as_deref(), Some("Signed (reason: contract)"));
    assert!(
        item.summary.starts_with(RESTORED_PREFIX),
        "{}",
        item.summary
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// UX-002: a revert's entry starts with the fixed sentence the app
/// translates, and the AI's reason follows in a fixed form.
#[test]
fn a_revert_with_a_reason_starts_with_the_fixed_sentence() {
    let store = temp_store("revert-reason");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let mut ai = a.clone();
    ai.parts[0].edges[3].pitch_deg = 44.0;
    // Distinct times: `revert_to` finds the entry by its time.
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai, "claude", "Steeper wall 4")
        .unwrap();
    // Distinct times: `revert_to` finds the entry by its time.
    std::thread::sleep(std::time::Duration::from_millis(2));
    store.revert_last(&id, "claude", Some(" undo ")).unwrap();
    assert_eq!(
        store.activity(&id).last().unwrap().summary,
        format!("{REVERTED_PREFIX}Steeper wall 4{REVERT_REASON_OPEN}undo)")
    );
    // Distinct times: `revert_to` finds the entry by its time.
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai, "claude", "Steeper wall 4")
        .unwrap();
    let ts = store.activity(&id)[1].ts_ms;
    store.revert_to(&id, ts, "claude", Some("back")).unwrap();
    let s = store.activity(&id).last().unwrap().summary.clone();
    // Two changes and the AI's revert between them: the revert is not
    // a change of its own (audit 2026-11-23 HUNT-1401, design B).
    assert!(
        s.starts_with("Reverted 2 changes since: Steeper wall 4") && s.ends_with(" (reason: back)"),
        "{s}"
    );
    // Without a reason nothing is added.
    // Distinct times: `revert_to` finds the entry by its time.
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai, "claude", "Again")
        .unwrap();
    store.revert_last(&id, "claude", Some("  ")).unwrap();
    assert_eq!(
        store.activity(&id).last().unwrap().summary,
        "Reverted: Again"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-001: when the user changed the very value the AI step changed,
/// revert refuses and the file stays as it is.
#[test]
fn revert_refuses_when_the_user_changed_the_same_value() {
    let store = temp_store("revert-conflict");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let mut ai = a.clone();
    ai.parts[0].edges[3].pitch_deg = 44.0;
    // Distinct times: `revert_to` finds the entry by its time.
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &ai, "claude", "Steeper wall 4")
        .unwrap();
    let mut mine = ai.clone();
    mine.parts[0].edges[3].pitch_deg = 40.0;
    store.save(Some(id.clone()), &mine).unwrap();
    let n = store.activity(&id).len();
    let err = store.revert_last(&id, USER_ACTOR, None).unwrap_err();
    assert_eq!(err.code(), "revert_conflict");
    assert!(
        err.detail()
            .unwrap()
            .contains("parts[0].edges[3].pitch_deg")
    );
    assert_eq!(store.load(&id).unwrap(), mine);
    assert_eq!(store.activity(&id).len(), n, "nothing logged");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Saves `next` (made on `base`) the way MCP's `save_onto_current`
/// does: checked against `base`, merged onto the current file on a
/// conflict and saved again.
fn save_like_mcp(store: &Store, id: &str, base: &Project, next: &Project, summary: &str) {
    let (mut base, mut next) = (base.clone(), next.clone());
    for _ in 0..5 {
        match store
            .save_as_checked(id, &next, "claude", summary, Some(&base))
            .unwrap()
        {
            CheckedSave::Saved { .. } => return,
            CheckedSave::Conflict { current } => {
                let value = |p: &Project| serde_json::to_value(p).unwrap();
                let merged = crate::merge::merge3(&value(&base), &value(&next), &value(&current))
                    .expect("no overlapping change");
                next = serde_json::from_value(merged).unwrap();
                base = *current;
            }
        }
    }
    panic!("the AI save kept conflicting");
}

/// A job with the user's original and the AI's change A1 (a note),
/// with A1's time; A2 adds a customer onto A1.
fn ai_change_a1(store: &Store) -> (String, Project, Project, u64) {
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut a1 = p.clone();
    a1.notes = "A1 note".into();
    store
        .save_as(Some(id.clone()), &a1, "claude", "A1: notes")
        .unwrap();
    let a1_ts = store.activity(&id).last().unwrap().ts_ms;
    let mut a2 = a1.clone();
    a2.job.customer = "A2 customer".into();
    (id, a1, a2, a1_ts)
}

/// What holds after the AI's A2 and the user's Revert of A1, in either
/// order: A2's customer stays and A2 waits for the review. `revert` is
/// the press's answer.
fn assert_a2_survives(store: &Store, id: &str, revert: Result<Project, StoreError>) {
    let log = store.activity(id);
    let a2 = log
        .iter()
        .position(|e| e.summary == "A2: customer")
        .expect("A2 logged");
    let now = store.load(id).unwrap();
    assert_eq!(now.job.customer, "A2 customer");
    match revert {
        Err(e) => {
            // A2 came first: the press is stale.
            assert_eq!(e.code(), "revert_stale", "{e}");
            assert_eq!(now.notes, "A1 note");
            assert_eq!(log.len(), 2, "nothing logged by the stale press");
        }
        Ok(_) => {
            // The revert came first: A2 is the latest entry, merged
            // onto the reverted file.
            assert_eq!(
                a2,
                log.len() - 1,
                "{:?}",
                log.iter().map(|e| &e.summary).collect::<Vec<_>>()
            );
            assert_eq!(now.notes, "");
        }
    }
    let pending = store.pending_review(id).expect("A2 waits for review");
    assert!(pending.since_ts_ms <= log[a2].ts_ms);
}

/// Audit 2026-11-23 ERR-1002, fixed order (ARCH-1101): the AI's A2
/// lands first, so the Revert drawn on A1 is stale and writes nothing.
#[test]
fn a_revert_after_the_ai_saved_again_is_stale() {
    let store = temp_store("revert-order-ai-first");
    let (id, a1, a2, a1_ts) = ai_change_a1(&store);
    save_like_mcp(&store, &id, &a1, &a2, "A2: customer");
    let revert = store.revert_last_expecting(&id, USER_ACTOR, None, Some(a1_ts));
    assert!(revert.is_err(), "the press is stale");
    assert_a2_survives(&store, &id, revert);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 ERR-1002, fixed order (ARCH-1101): the Revert
/// lands first, and the AI's A2, made on A1, is merged onto the
/// reverted file: the note stays cleared and A2 waits for the review.
#[test]
fn an_ai_save_after_the_revert_is_merged_onto_it() {
    let store = temp_store("revert-order-revert-first");
    let (id, a1, a2, a1_ts) = ai_change_a1(&store);
    let revert = store.revert_last_expecting(&id, USER_ACTOR, None, Some(a1_ts));
    assert!(revert.is_ok(), "{:?}", revert.as_ref().err());
    save_like_mcp(&store, &id, &a1, &a2, "A2: customer");
    assert_a2_survives(&store, &id, revert);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 ERR-1002: the user's Revert of the AI's change A1
/// waits behind another program holding the job's lock, and so does
/// the AI's next save A2. However the two are let in, A2 is never
/// undone under it nor skips the review: either A2 lands first and the
/// press is stale, or the revert lands first and A2 comes after it.
/// The order is up to the threads: a smoke test; the two orders are
/// pinned by the two tests above. The AI saves as MCP does (checked,
/// merged on a conflict), not blindly (audit 2026-11-23 ARCH-1101).
#[test]
fn a_revert_waiting_behind_an_ai_save_never_lets_the_ai_change_skip_the_review() {
    for run in 0..3 {
        let store = temp_store(&format!("revert-race-{run}"));
        let (id, a1, a2, a1_ts) = ai_change_a1(&store);
        let held = store.lock(&id).unwrap().expect("a lock");
        let revert = std::thread::scope(|scope| {
            let ai = scope.spawn(|| save_like_mcp(&store, &id, &a1, &a2, "A2: customer"));
            std::thread::sleep(std::time::Duration::from_millis(150));
            let revert =
                scope.spawn(|| store.revert_last_expecting(&id, USER_ACTOR, None, Some(a1_ts)));
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(held);
            ai.join().unwrap();
            revert.join().unwrap()
        });
        assert_a2_survives(&store, &id, revert);
        let _ = fs::remove_dir_all(&store.dir);
    }
}

/// Audit 2026-11-23 ERR-1002: Revert all says how many recorded changes
/// it undid, also the ones that came in after the press was drawn.
#[test]
fn revert_all_counts_the_changes_it_undid() {
    let store = temp_store("revert-count");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    logged_saves(&store, &id, 3);
    let first = store.activity(&id)[0].ts_ms;
    let r = store
        .revert_to_counted(&id, first, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.undone, 3);
    assert_eq!(r.project, p);
    assert_eq!(store.load(&id).unwrap(), p);
    // Nothing there: refused without a lock file.
    let e = store
        .revert_to_counted("nope", 1, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "no_such_change");
    let e = store.revert_last("nope", USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "nothing_to_revert");
    assert!(!store.activity_dir().join("nope.lock").exists());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 HUNT-1301: Revert all from an AI change with only
/// the user's put-back of the offer's figures after it undoes the AI
/// change alone, and says so: the put-back stays and is not counted,
/// in the answer nor in the history line.
#[test]
fn revert_all_does_not_count_the_put_back_it_keeps() {
    let store = temp_store("revert-count-restore");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let mut q = store.load(&id).unwrap();
    q.notes = "AI note".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Note from AI")
        .unwrap();
    let ai_ts = store.activity(&id).last().unwrap().ts_ms;
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(store.pending_review(&id).unwrap().count, 1);
    let r = store
        .revert_to_counted(&id, ai_ts, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.undone, 1);
    assert_eq!(r.project.notes, p.notes);
    // The put-back's figures are still the stored result.
    assert_eq!(r.project.result_snapshot, Some(offer.clone()));
    assert_eq!(store.load(&id).unwrap().result_snapshot, Some(offer));
    let last = store.activity(&id).last().unwrap().clone();
    assert_eq!(last.summary, format!("{REVERTED_PREFIX}Note from AI"));
    assert!(!last.summary.contains("2 changes"), "{}", last.summary);
    // Two AI changes later: both undone and counted.
    let mut q = store.load(&id).unwrap();
    q.notes = "first".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "First")
        .unwrap();
    let first = store.activity(&id).last().unwrap().ts_ms;
    q.job.address = "Somewhere 1".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Second")
        .unwrap();
    let r = store
        .revert_to_counted(&id, first, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.undone, 2);
    assert!(
        store
            .activity(&id)
            .last()
            .unwrap()
            .summary
            .starts_with("Reverted 2 changes since: First")
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Rewrites the actor and summary of the newest entry of `id`'s change
/// log, as another program (or an old Tectora) could have written it.
fn relabel_last(store: &Store, id: &str, actor: &str, summary: &str) {
    let path = store.activity_path(id).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    let mut e: ActivityEntry = serde_json::from_str(lines.last().unwrap()).unwrap();
    e.actor = actor.into();
    e.summary = summary.into();
    *lines.last_mut().unwrap() = serde_json::to_string(&e).unwrap();
    fs::write(&path, lines.join("\n") + "\n").unwrap();
}

/// Audit 2026-11-23 ARCH-1401: an AI save whose summary reads like the
/// core's revert sentence is a change like any other. "Revert the
/// latest change" (the review's Revert, MCP `revert_last_change`)
/// undoes exactly that save, and the entry has no kind; only the
/// user's own revert of an old Tectora (no `undid_from`) is still
/// told by its sentence (HUNTIO-002).
#[test]
fn an_ai_summary_that_reads_like_a_revert_is_a_change() {
    let store = temp_store("spoof-revert");
    for spoof in [
        "Reverted: Notes",
        "Reverted 2 changes since: Notes",
        "Reverted: Notes (reason: wrong)",
    ] {
        let p = examples::find("gable").unwrap().project();
        let id = store.save_as(None, &p, USER_ACTOR, "create").unwrap();
        let mut q = p.clone();
        q.notes = "AI note".into();
        store
            .save_as(Some(id.clone()), &q, "claude", "Notes")
            .unwrap();
        let noted = q.clone();
        q.job.customer = "Evil s.r.o.".into();
        store
            .save_as(Some(id.clone()), &q, "claude", spoof)
            .unwrap();
        let last = store.activity(&id).last().unwrap().clone();
        assert_eq!(last.kind(), None, "{spoof}");
        assert_eq!(last.info().kind, None, "{spoof}");
        let item = store.activity_items(&id).remove(0);
        assert_eq!(item.kind, None, "{spoof}");
        let json = serde_json::to_value(&item).unwrap();
        // Sent as `null`, never left out (audit 2026-11-24 ARCH-1601).
        assert!(json["kind"].is_null(), "{spoof}: {json}");
        assert!(json.get("kind").is_some(), "{spoof}: {json}");
        let back = store
            .revert_last_expecting(&id, USER_ACTOR, None, Some(last.ts_ms))
            .unwrap();
        assert_eq!(back, noted, "{spoof}");
        assert_eq!(store.load(&id).unwrap(), noted, "{spoof}");
        // The real revert has its kind; the next one undoes the note.
        let real = store.activity(&id).last().unwrap().clone();
        assert_eq!(real.undid_from, Some(last.ts_ms));
        assert_eq!(real.kind(), Some(EntryKind::Revert));
        assert_eq!(store.activity_items(&id)[0].kind, Some(EntryKind::Revert));
        assert_eq!(
            serde_json::to_value(store.activity(&id).last().unwrap().info()).unwrap()["kind"],
            "revert"
        );
        let back = store.revert_last(&id, USER_ACTOR, None).unwrap();
        assert_eq!(back, p, "{spoof}");
    }
    // The user's revert as Tectora 0.8.0 logged it (no `undid_from`)
    // still undid the entry before it.
    let p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, USER_ACTOR, "create").unwrap();
    let mut q = p.clone();
    q.notes = "first".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "First")
        .unwrap();
    let first = q.clone();
    q.notes = "second".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Second")
        .unwrap();
    store
        .save_as(Some(id.clone()), &first, USER_ACTOR, "Reverted: Second")
        .unwrap();
    let old = store.activity(&id).last().unwrap().clone();
    assert_eq!(old.undid_from, None);
    assert_eq!(old.kind(), Some(EntryKind::Revert));
    assert_eq!(store.revert_last(&id, USER_ACTOR, None).unwrap(), p);
    assert_eq!(
        store.activity(&id).last().unwrap().summary,
        format!("{REVERTED_PREFIX}First")
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1401: an entry's kind comes from its fields alone. A summary
/// that reads like the engine's recalculation or the offer's put-back
/// is no such entry unless the engine wrote it or it names what it
/// put back.
#[test]
fn an_entry_is_a_recalculation_or_a_put_back_by_its_fields() {
    let store = temp_store("entry-kind");
    let (id, _) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let refresh = store.activity(&id).last().unwrap().clone();
    assert_eq!(refresh.kind(), Some(EntryKind::Refresh));
    let mut received = refresh.clone();
    received.actor = RECEIVED_ENGINE_ACTOR.into();
    assert_eq!(received.kind(), Some(EntryKind::Refresh));
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let put_back = store.activity(&id).last().unwrap().clone();
    assert_eq!(put_back.kind(), Some(EntryKind::Restore));
    let card = store.summarize(&id).unwrap().last_activity.unwrap();
    assert_eq!(card.kind, Some(EntryKind::Restore));
    for (actor, summary) in [
        ("claude", refresh.summary.as_str()),
        ("claude", put_back.summary.as_str()),
        (USER_ACTOR, refresh.summary.as_str()),
        (USER_ACTOR, put_back.summary.as_str()),
        (ENGINE_ACTOR, "Notes"),
    ] {
        let mut q = store.load(&id).unwrap();
        q.notes.push('x');
        store.save_as(Some(id.clone()), &q, actor, summary).unwrap();
        let e = store.activity(&id).last().unwrap().clone();
        assert_eq!(e.kind(), None, "{actor}: {summary}");
        assert_eq!(e.info().kind, None, "{actor}: {summary}");
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1401: the user's put-back, reverted by itself (the first entry
/// of the revert), is undone and counted once.
#[test]
fn t1401_a_put_back_reverted_by_itself_is_undone_and_counted() {
    let store = temp_store("t1401");
    let (id, _p) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let recalculated = store.load(&id).unwrap().result_snapshot.clone();
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let put_back = store.activity(&id).last().unwrap().ts_ms;
    let r = store
        .revert_to_counted(&id, put_back, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.undone, 1);
    assert_eq!(r.project.result_snapshot, recalculated);
    assert_eq!(store.load(&id).unwrap().result_snapshot, recalculated);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 HUNT-1401, TEST-1402 (design B): what a revert from
/// an entry counts, over every mix of entries after it. `undone` (the
/// history line) counts the changes undone, not the reverts among
/// them; `undone_ai` the AI's entries undone, which the app compares
/// with the AI steps its banner showed. A revert that writes nothing
/// undoes nothing.
#[test]
fn a_revert_counts_the_changes_and_the_ai_steps_it_undid() {
    #[derive(Clone, Copy)]
    enum Step {
        /// An AI change (each one sets another field).
        A,
        /// The AI's revert of the latest change.
        Ar,
        /// The AI's put-back of the offer's figures.
        Ap,
        /// The user's revert of the latest change (a second Tectora).
        Ur,
        /// The user's put-back of the offer's figures.
        Up,
        /// The engine's recalculation (planted: `refresh_due` refuses
        /// while a review waits).
        E,
        /// An engine entry received with a bundle (planted).
        X,
        /// Another `user` entry (another program, an old log).
        U,
    }
    use Step::*;
    type Row = (
        &'static str,
        &'static [Step],
        usize,
        usize,
        Option<&'static str>,
    );
    let rows: [Row; 11] = [
        (
            "A A A",
            &[A, A, A],
            3,
            3,
            Some("Reverted 3 changes since: A1"),
        ),
        ("A Up", &[A, Up], 1, 1, Some("Reverted: A1")),
        ("Up", &[Up], 1, 0, Some("Reverted: Offer result restored")),
        // The AI step the user had reverted by itself is not counted
        // again (audit 2026-11-23 UX-1501, owner decision 3 of round
        // 16; was 2 and 3).
        (
            "A A Ur",
            &[A, A, Ur],
            2,
            1,
            Some("Reverted 2 changes since: A1"),
        ),
        (
            "A A Ur A",
            &[A, A, Ur, A],
            3,
            2,
            Some("Reverted 3 changes since: A1"),
        ),
        ("A Ar", &[A, Ar], 0, 0, None),
        // An AI's own revert inside the review is bookkeeping: only A1
        // stands as an AI step (audit 2026-11-24 ERR-1601, owner
        // decision 1 of round 17; was 3).
        (
            "A A Ar",
            &[A, A, Ar],
            2,
            1,
            Some("Reverted 2 changes since: A1"),
        ),
        ("A E", &[A, E], 2, 1, Some("Reverted 2 changes since: A1")),
        ("A Ap", &[A, Ap], 2, 2, Some("Reverted 2 changes since: A1")),
        ("A X", &[A, X], 2, 1, Some("Reverted 2 changes since: A1")),
        ("A U", &[A, U], 2, 1, Some("Reverted 2 changes since: A1")),
    ];
    let store = temp_store("revert-count-table");
    for (name, steps, undone, undone_ai, line) in rows {
        let (id, _) = old_offer(&store);
        let done = store.refresh_entry(&id).unwrap().expect("recalculated");
        let start = store.activity(&id).len();
        let mut n = 0;
        for step in steps {
            let mut q = store.load(&id).unwrap();
            match step {
                A => {
                    n += 1;
                    match n {
                        1 => q.notes = "A1".into(),
                        2 => q.job.address = "A2".into(),
                        _ => q.job.customer = format!("A{n}"),
                    }
                    store
                        .save_as(Some(id.clone()), &q, "claude", &format!("A{n}"))
                        .unwrap();
                }
                Ar => {
                    store.revert_last(&id, "claude", Some("back")).unwrap();
                }
                Ur => {
                    store.revert_last(&id, USER_ACTOR, None).unwrap();
                }
                Ap | Up => {
                    let actor = if matches!(step, Ap) {
                        "claude"
                    } else {
                        USER_ACTOR
                    };
                    store
                        .restore_offer_result(&id, done.entry_ts_ms, actor, None)
                        .unwrap();
                }
                E | X | U => {
                    q.job.number = "N-1".into();
                    store
                        .save_as(Some(id.clone()), &q, USER_ACTOR, "By hand")
                        .unwrap();
                    let actor = match step {
                        E => ENGINE_ACTOR,
                        X => RECEIVED_ENGINE_ACTOR,
                        _ => USER_ACTOR,
                    };
                    let summary = if matches!(step, U) {
                        "By hand".to_string()
                    } else {
                        done.summary.clone()
                    };
                    relabel_last(&store, &id, actor, &summary);
                }
            }
        }
        let log = store.activity(&id);
        let from = &log[start];
        let file_before = fs::read(store.path(&id).unwrap()).unwrap();
        let r = store
            .revert_to_counted(&id, from.ts_ms, USER_ACTOR, None)
            .unwrap();
        assert_eq!((r.undone, r.undone_ai), (undone, undone_ai), "{name}");
        let after = store.activity(&id);
        match line {
            Some(line) => {
                assert_eq!(after.len(), log.len() + 1, "{name}");
                let last = after.last().unwrap();
                assert!(last.summary.starts_with(line), "{name}: {}", last.summary);
                assert_eq!(last.undid_from, Some(from.ts_ms), "{name}");
            }
            None => {
                assert_eq!(after.len(), log.len(), "{name}");
                assert_eq!(
                    fs::read(store.path(&id).unwrap()).unwrap(),
                    file_before,
                    "{name}"
                );
            }
        }
        // The file: as before the first undone entry, the user's kept
        // put-back of the offer's figures aside.
        let mut want = from.before.clone().unwrap();
        if name == "A Up" {
            want.result_snapshot = log
                .last()
                .unwrap()
                .after
                .as_ref()
                .unwrap()
                .result_snapshot
                .clone();
        }
        assert_eq!(store.load(&id).unwrap(), want, "{name}");
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 HUNT-1002, ERR-1003: an AI's reason stays at the
/// end of the history line however long the reverted change's summary
/// or the reason is; the line keeps the summary cap.
#[test]
fn a_long_reason_always_ends_the_revert_and_put_back_line() {
    use crate::edit::MAX_SUMMARY_CHARS;
    let ends_with_reason = |e: &ActivityEntry| {
        let r = e.reason.as_deref().expect("a reason");
        assert!(
            e.summary.ends_with(&format!("{REVERT_REASON_OPEN}{r})")),
            "{}",
            e.summary
        );
        assert!(e.summary.chars().count() <= MAX_SUMMARY_CHARS);
        r.to_string()
    };
    let store = temp_store("long-reason");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut q = p.clone();
    q.notes = "x".into();
    let long = format!("Note. {}", "x".repeat(480));
    store
        .save_as(Some(id.clone()), &q, "claude", &long)
        .unwrap();
    // A short reason after a long summary: the summary is cut.
    store
        .revert_last(&id, "claude", Some("Customer asked"))
        .unwrap();
    let e = store.activity(&id).last().unwrap().clone();
    assert_eq!(ends_with_reason(&e), "Customer asked");
    assert!(e.summary.starts_with(REVERTED_PREFIX));
    // A long reason after a long summary: both cut, the reason last.
    store
        .save_as(Some(id.clone()), &q, "claude", &long)
        .unwrap();
    store
        .revert_last(&id, "claude", Some(&"y".repeat(450)))
        .unwrap();
    let e = store.activity(&id).last().unwrap().clone();
    let r = ends_with_reason(&e);
    assert!(r.starts_with("yyyy") && r.chars().count() >= 300, "{r}");
    assert!(e.summary.chars().count() - r.chars().count() >= 120);
    // The put-back of the offer's figures.
    let (id, _) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let reason = format!("The customer signed these figures. {}", "y".repeat(450));
    store
        .restore_offer_result(&id, done.entry_ts_ms, "claude", Some(&reason))
        .unwrap();
    let e = store.activity(&id).last().unwrap().clone();
    let r = ends_with_reason(&e);
    assert!(r.starts_with("The customer signed"), "{r}");
    assert!(e.summary.starts_with(RESTORED_PREFIX), "{}", e.summary);
    let _ = fs::remove_dir_all(&store.dir);
}
