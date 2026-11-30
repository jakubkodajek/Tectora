//! Accept and the review of AI steps (up to round 18).

use super::*;

/// Audit 2026-11-23 HUNT-905: Accept on a job that was deleted
/// meanwhile, or never existed, is refused and leaves nothing behind,
/// so the next job of that name keeps the name as its id.
#[test]
fn accepting_a_job_that_is_not_there_leaves_no_mark() {
    let store = temp_store("accept-gone");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    assert!(store.mark_reviewed(&id, 5).is_ok());
    store.delete(&id, "claude", "Deleted.").unwrap();
    let review = store.activity_dir().join(format!("{id}.review.json"));
    let _ = fs::remove_file(&review);
    assert_eq!(store.mark_reviewed(&id, 6).unwrap_err().code(), "not_found");
    assert!(fs::symlink_metadata(&review).is_err());
    assert_eq!(store.save(None, &p).unwrap(), id);
    // Never there: no mark and no lock file.
    assert_eq!(
        store.mark_reviewed("never-there", 5).unwrap_err().code(),
        "not_found"
    );
    for leftover in ["never-there.review.json", "never-there.lock"] {
        assert!(
            fs::symlink_metadata(store.activity_dir().join(leftover)).is_err(),
            "{leftover}"
        );
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A item 6 (UX-806): one rule for "changed by AI". Opening an
/// offer (the engine's entry) and putting its figures back do not take
/// the job out of the AI list; the user's own logged change does.
#[test]
fn changed_by_ai_steps_over_the_engines_entry_and_a_restore() {
    let store = temp_store("by-ai");
    let (id, _) = old_offer(&store);
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_none());
    let mut q = store.load(&id).unwrap();
    q.notes = "AI".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Notes")
        .unwrap();
    store.mark_reviewed(&id, u64::MAX / 2).unwrap();
    let by = |s: &Store| s.summarize(&id).unwrap().changed_by_ai.map(|a| a.actor);
    assert_eq!(by(&store).as_deref(), Some("claude"));
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let card = store.summarize(&id).unwrap();
    assert_eq!(card.last_activity.as_ref().unwrap().actor, ENGINE_ACTOR);
    assert_eq!(card.changed_by_ai.as_ref().unwrap().summary, "Notes");
    let listed = |s: &Store| {
        let (all, _) = s.scan().unwrap();
        let q = crate::library::Query {
            by_ai: true,
            ..Default::default()
        };
        crate::library::search(all, &q).unwrap().len()
    };
    assert_eq!(listed(&store), 1);
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(by(&store).as_deref(), Some("claude"));
    // An entry received as "the engine's" is stepped over as well.
    let log = store.activity(&id);
    let mut received = log.clone();
    received.last_mut().unwrap().actor = RECEIVED_ENGINE_ACTOR.into();
    assert_eq!(
        changed_by_ai(&received).map(|e| e.actor.as_str()),
        Some("claude")
    );
    // The user's own change is the newest: not changed by AI.
    q = store.load(&id).unwrap();
    q.notes = "mine".into();
    store
        .save_as(Some(id.clone()), &q, USER_ACTOR, "Notes")
        .unwrap();
    assert_eq!(by(&store), None);
    assert_eq!(listed(&store), 0);
    assert!(changed_by_ai(&[]).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn accepting_closes_the_review_and_never_moves_back() {
    let store = temp_store("review");
    let a = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &a, "claude", "Created").unwrap();
    let review = store.pending_review(&id).unwrap();
    assert_eq!(review.count, 1);
    assert!(review.before.is_none(), "created by the agent");

    let ts = store.activity(&id)[0].ts_ms;
    assert_eq!(store.mark_reviewed(&id, ts).unwrap(), ts);
    assert!(store.pending_review(&id).is_none());
    assert_eq!(store.mark_reviewed(&id, ts - 1).unwrap(), ts);
    assert_eq!(store.reviewed_at(&id), ts);

    let mut b = a.clone();
    b.parts[0].edges[0].overhang = 0.7;
    std::thread::sleep(std::time::Duration::from_millis(2));
    store
        .save_as(Some(id.clone()), &b, "codex", "Overhang")
        .unwrap();
    let review = store.pending_review(&id).unwrap();
    assert_eq!(
        (review.count, review.actors.clone()),
        (1, vec!["codex".to_string()])
    );
    assert_eq!(review.before.as_ref(), Some(&a));
    let status = store.review_status(&id).unwrap().unwrap();
    assert_eq!(status.accepted_ms, ts);
    assert!(
        status
            .differences
            .unwrap()
            .iter()
            .any(|d| d.key == "roof_area")
    );

    store.delete(&id, USER_ACTOR, "test").unwrap();
    assert_eq!(store.reviewed_at(&id), 0);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 UX-1501 (design A2, owner decision 1 of round 16):
/// the user's Revert of the latest of three AI steps keeps the review
/// of the other two; Revert all then undoes both and ends it.
#[test]
fn a_users_revert_of_one_ai_step_keeps_the_review_of_the_others() {
    let store = temp_store("review-one-step");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let a2 = ai_change(&store, &id, 2);
    let a3 = ai_change(&store, &id, 3);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a3))
        .unwrap();
    let review = store.pending_review(&id).expect("two steps still wait");
    assert_eq!(review.count, 2);
    assert_eq!(review.steps, vec![a1, a2]);
    assert_eq!(review.since_ts_ms, a1);
    assert_eq!(review.actors, vec!["claude".to_string()]);
    assert_eq!(review.before.as_ref(), Some(&created));
    assert!(store.review_status(&id).unwrap().is_some());

    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.project, created);
    assert_eq!(r.undone_ai, 2, "A3 was reverted by the user already");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A2: a revert of the only waiting step, of an accepted step,
/// and the user's revert of an older Tectora (no `undid_from`) end the
/// review as before.
#[test]
fn a_users_revert_of_the_last_waiting_step_ends_the_review() {
    let store = temp_store("review-last-step");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert!(store.pending_review(&id).is_none(), "only step");

    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert!(store.pending_review(&id).is_none(), "accepted step");

    let id = users_job(&store);
    ai_change(&store, &id, 1);
    ai_change(&store, &id, 2);
    store.revert_last(&id, USER_ACTOR, None).unwrap();
    let path = store.activity_path(&id).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut e: ActivityEntry = serde_json::from_str(lines.last().unwrap()).unwrap();
    e.undid_from = None;
    assert_eq!(e.legacy_user_revert(), 1, "{}", e.summary);
    *lines.last_mut().unwrap() = serde_json::to_string(&e).unwrap();
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    assert!(store.pending_review(&id).is_none(), "legacy user revert");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 UX-1505, UI-1501 (design A1, A4): what "revert the
/// latest change" undoes and what the history marks as undone come
/// from one walk. After an AI change and the AI's revert of it
/// nothing stands; after A1 A2 and the AI's revert of A2, A1 is the
/// latest change and A2 is marked undone.
#[test]
fn the_latest_change_and_the_undone_marks_follow_one_walk() {
    let store = temp_store("undone-walk");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    store.revert_last(&id, "claude", Some("back")).unwrap();
    let log = store.activity(&id);
    // The user's own "Created" stands; no AI entry does.
    assert_eq!(latest_undone(&log), Some(0));
    let items = store.activity_items(&id);
    assert_eq!(
        items.iter().map(|a| a.undone).collect::<Vec<_>>(),
        vec![false, true, false]
    );
    let json = serde_json::to_value(&items[0]).unwrap();
    assert!(json.get("undone").is_none(), "left out when false");
    assert_eq!(serde_json::to_value(&items[1]).unwrap()["undone"], true);

    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let a2 = ai_change(&store, &id, 2);
    store.revert_last(&id, "claude", Some("back")).unwrap();
    let log = store.activity(&id);
    assert_eq!(log[latest_undone(&log).unwrap()].ts_ms, a1);
    let items = store.activity_items(&id);
    let marked: Vec<(u64, bool)> = items.iter().map(|a| (a.ts_ms, a.undone)).collect();
    assert!(marked.contains(&(a2, true)), "{marked:?}");
    assert!(marked.contains(&(a1, false)), "{marked:?}");
    // The user's Revert drawn on A1 undoes A1.
    let p = store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    assert_eq!((p.notes.as_str(), p.job.address.as_str()), ("", ""));
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 DANGLING (design B2): a revert whose `undid_from`
/// names no entry is read by time. One that names a time before every
/// entry leaves nothing to revert (test.md's 12345 case); one that
/// names a time between two entries leaves the older ones revertable;
/// one later than itself covers nothing.
#[test]
fn a_revert_naming_no_entry_is_read_by_time() {
    let set_last = |store: &Store, id: &str, from: u64| {
        let path = store.activity_path(id).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        let mut e: ActivityEntry = serde_json::from_str(lines.last().unwrap()).unwrap();
        e.undid_from = Some(from);
        *lines.last_mut().unwrap() = serde_json::to_string(&e).unwrap();
        fs::write(&path, lines.join("\n") + "\n").unwrap();
    };
    let store = temp_store("dangling");
    let setup = |store: &Store| {
        let id = users_job(store);
        std::thread::sleep(std::time::Duration::from_millis(3));
        let a1 = ai_change(store, &id, 1);
        std::thread::sleep(std::time::Duration::from_millis(3));
        let a2 = ai_change(store, &id, 2);
        store.revert_last(&id, "claude", Some("back")).unwrap();
        (id, a1, a2)
    };
    let (id, _, _) = setup(&store);
    set_last(&store, &id, 12345);
    assert!(matches!(
        store.revert_last(&id, USER_ACTOR, None),
        Err(StoreError::NothingToRevert(_))
    ));

    let (id, a1, a2) = setup(&store);
    assert!(a2 > a1 + 1);
    set_last(&store, &id, a1 + 1);
    let p = store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert_eq!((p.notes.as_str(), p.job.address.as_str()), ("", ""));

    let (id, _, _) = setup(&store);
    set_last(&store, &id, u64::MAX);
    let p = store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert_eq!(p.notes, "A1", "A2 undone, A1 kept");
    let _ = fs::remove_dir_all(&store.dir);
}

// ---- Round 17 (audit 2026-11-24): one rule for the review ----

/// Design A1 (ERR-1601, owner decision 1 of round 17): the AI's own
/// revert of its only step leaves nothing to review and no AI mark on
/// the card: the job is as before the AI came.
#[test]
fn an_ais_own_revert_of_its_only_step_ends_the_review() {
    let store = temp_store("r17-ar");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    store.revert_last(&id, "claude", Some("back")).unwrap();
    assert!(
        store.pending_review(&id).is_none(),
        "{:?}",
        store.pending_review(&id)
    );
    assert!(store.review_status(&id).unwrap().is_none());
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1601 under design A1: A1, A2 and the AI's own revert of A2
/// leave A1 as the one step; Revert all from it counts that one AI
/// step and ends the review.
#[test]
fn t1701_revert_all_over_an_ais_own_revert_ends_the_review() {
    let store = temp_store("t1701");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    ai_change(&store, &id, 2);
    store.revert_last(&id, "claude", Some("back")).unwrap();
    let review = store.pending_review(&id).expect("A1 waits");
    assert_eq!(
        review.steps,
        vec![a1],
        "A2 and the AI's revert are no steps"
    );
    assert_eq!(review.since_ts_ms, a1);
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.project, created);
    assert_eq!(r.undone_ai, 1, "the one AI step that stood");
    assert!(r.entry_ts_ms.is_some());
    assert!(
        store.pending_review(&id).is_none(),
        "nothing waits after Revert all: {:?}",
        store.pending_review(&id)
    );
    assert!(store.review_status(&id).unwrap().is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A1: an AI's revert of an accepted change undid work the user
/// accepted, so it is a step; Revert all puts the change back, and
/// over a covered AI step after the accept it does not bring that one
/// back.
#[test]
fn an_ais_revert_of_an_accepted_change_is_a_step() {
    let store = temp_store("r17-accepted");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    let accepted = store.load(&id).unwrap();
    store.revert_last(&id, "claude", None).unwrap();
    let ar = store.activity(&id).last().unwrap().ts_ms;
    let review = store.pending_review(&id).expect("the AI's revert waits");
    assert_eq!(review.steps, vec![ar]);
    assert_eq!(review.since_ts_ms, ar);
    let r = store
        .revert_to_counted(&id, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.project, accepted, "the accepted change is back");
    assert!(store.pending_review(&id).is_none());

    // A2 after the accept, then the AI's revert to A1 (A1 and A2).
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    let accepted = store.load(&id).unwrap();
    let a2 = ai_change(&store, &id, 2);
    store.revert_to(&id, a1, "claude", None).unwrap();
    let ar = store.activity(&id).last().unwrap().ts_ms;
    let review = store.pending_review(&id).expect("the AI's revert waits");
    assert_eq!(review.steps, vec![ar]);
    assert_eq!(
        review.since_ts_ms, a2,
        "from the first covered entry after the accept"
    );
    let r = store
        .revert_to_counted(&id, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(r.project, accepted, "A1 back, A2 not");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A2 (UX-1601, owner decision 2 of round 17): the app's Undo
/// of Revert all is a logged take-back. A1 stands and waits again, the
/// revert is marked undone; Redo (a take-back of the take-back) takes
/// A1 out again. With another entry logged after the revert nothing is
/// written and the answer is `revert_stale`.
#[test]
fn taking_back_a_review_revert_brings_the_steps_back() {
    let store = temp_store("r17-takeback");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let with_a1 = store.load(&id).unwrap();
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    let revert = r.entry_ts_ms.expect("the revert was logged");
    assert_eq!(store.activity(&id).last().unwrap().ts_ms, revert);
    assert!(store.pending_review(&id).is_none());

    let back = store
        .take_back_revert(&id, revert, revert, USER_ACTOR)
        .unwrap();
    assert_eq!(back.project, with_a1);
    assert_eq!(store.load(&id).unwrap(), with_a1);
    let taken = back.entry_ts_ms.expect("the take-back was logged");
    let last = store.activity(&id).last().unwrap().clone();
    assert_eq!((last.ts_ms, last.undid_from), (taken, Some(revert)));
    assert_eq!(last.kind(), Some(EntryKind::Revert));
    assert_eq!(
        store.pending_review(&id).expect("A1 waits again").steps,
        vec![a1]
    );
    let items = store.activity_items(&id);
    let mark = |ts: u64| items.iter().find(|a| a.ts_ms == ts).unwrap().undone;
    assert!(!mark(a1), "A1 stands");
    assert!(mark(revert), "the revert was taken back");
    assert!(!mark(taken));
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_some());

    // Redo: the take-back taken back, A1 out again.
    let again = store
        .take_back_revert(&id, taken, taken, USER_ACTOR)
        .unwrap();
    assert_eq!(again.project, created);
    assert!(store.pending_review(&id).is_none());
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_none());

    // A newer entry than the caller has seen, or no revert: stale,
    // nothing written (design B: "seen", not "newest").
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    let revert = r.entry_ts_ms.unwrap();
    let a2 = ai_change(&store, &id, 2);
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let entries = store.activity(&id).len();
    for (ts, seen) in [(revert, revert), (a2, a2), (0, a2)] {
        let e = store
            .take_back_revert(&id, ts, seen, USER_ACTOR)
            .unwrap_err();
        assert_eq!(e.code(), "revert_stale", "{ts}: {e}");
    }
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    assert_eq!(store.activity(&id).len(), entries);
    let e = store
        .take_back_revert("missing", 1, 1, USER_ACTOR)
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design B (ARCH-1703, HUNT-1703): Undo, Undo, Redo, Redo over two AI
/// saves. Each press names the newest entry the editor has applied;
/// the second Redo takes back the first Undo's revert, which is no
/// longer the newest entry, and covers everything after it: A1 and A2
/// stand again and both wait for review.
#[test]
fn undo_undo_redo_redo_over_two_ai_saves_brings_both_back() {
    let store = temp_store("r18-uurr");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let a2 = ai_change(&store, &id, 2);
    let both = store.load(&id).unwrap();
    let r1 = store
        .revert_to_counted_seen(&id, a2, Some(a2), USER_ACTOR, None)
        .unwrap()
        .entry_ts_ms
        .unwrap();
    let r2 = store
        .revert_to_counted_seen(&id, a1, Some(r1), USER_ACTOR, None)
        .unwrap()
        .entry_ts_ms
        .unwrap();
    assert_eq!(store.load(&id).unwrap(), created);
    let x1 = store
        .take_back_revert(&id, r2, r2, USER_ACTOR)
        .unwrap()
        .entry_ts_ms
        .unwrap();
    let after_x1 = store.load(&id).unwrap();
    assert_eq!(
        (after_x1.notes.as_str(), after_x1.job.address.as_str()),
        ("A1", "")
    );
    let x2 = store.take_back_revert(&id, r1, x1, USER_ACTOR).unwrap();
    assert!(x2.entry_ts_ms.is_some());
    assert_eq!(x2.project, both);
    assert_eq!(store.load(&id).unwrap(), both);
    assert_eq!(
        store.pending_review(&id).expect("both wait").steps,
        vec![a1, a2]
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design B (ERR-1704): the editor's Undo of an AI's outside save names
/// the newest entry it has applied. An AI save that came in during the
/// press is newer: `revert_stale`, the file and the log unchanged.
#[test]
fn an_undo_from_an_entry_refuses_when_a_newer_ai_change_came_in() {
    let store = temp_store("r18-undo-seen");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let _a2 = ai_change(&store, &id, 2);
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let n = store.activity(&id).len();
    let e = store
        .revert_to_counted_seen(&id, a1, Some(a1), USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale", "{e}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    assert_eq!(store.activity(&id).len(), n);
    // Without `seen_ts` (the banner's Revert all) both are undone.
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.undone_ai, 2);
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1704 (t1801): a take-back names its revert. When an AI's revert
/// came in after the user's (also a revert, also the newest entry) and
/// the editor has not seen it, the take-back is stale and nothing is
/// written; it never takes back the AI's revert instead.
#[test]
fn t1801_a_take_back_names_its_revert_even_when_the_newest_is_another_revert() {
    let store = temp_store("t1801");
    let id = users_job(&store);
    let _a1 = ai_change(&store, &id, 1);
    let a2 = ai_change(&store, &id, 2);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a2))
        .unwrap();
    let user_revert = store.activity(&id).last().unwrap().ts_ms;
    store.revert_last(&id, "claude", Some("oops")).unwrap();
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let n = store.activity(&id).len();
    let e = store
        .take_back_revert(&id, user_revert, user_revert, USER_ACTOR)
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale", "{e}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    assert_eq!(store.activity(&id).len(), n);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A4 (UI-1601): A, B, the user's revert of B, then Revert all.
/// The revert of B is swallowed by Revert all, not taken back: B is
/// still out, so its row is not marked undone; A and B are.
#[test]
fn a_revert_that_a_later_revert_swallowed_is_not_marked_undone() {
    let store = temp_store("r17-swallowed");
    let id = users_job(&store);
    let a = ai_change(&store, &id, 1);
    let b = ai_change(&store, &id, 2);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(b))
        .unwrap();
    let rb = store.activity(&id).last().unwrap().ts_ms;
    store.revert_to_counted(&id, a, USER_ACTOR, None).unwrap();
    let items = store.activity_items(&id);
    let mark = |ts: u64| items.iter().find(|x| x.ts_ms == ts).unwrap().undone;
    assert!(mark(a) && mark(b));
    assert!(!mark(rb), "the revert of B still stands for B being out");
    assert!(!items[0].undone, "Revert all");
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1602: the user's put-back stays when a revert from an earlier
/// entry runs over it (not marked undone), and is marked undone when
/// the revert names it (t1401's case).
#[test]
fn t1702_a_put_back_is_marked_undone_only_when_a_revert_names_it() {
    let store = temp_store("t1702");
    let (id, _p) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let put_back = store.activity(&id).last().unwrap().ts_ms;
    let mark = |store: &Store| {
        store
            .activity_items(&id)
            .iter()
            .find(|a| a.ts_ms == put_back)
            .map(|a| a.undone)
            .unwrap()
    };
    assert!(!mark(&store));
    let mut q = store.load(&id).unwrap();
    q.notes = "later".into();
    store
        .save_as(Some(id.clone()), &q, USER_ACTOR, "Notes")
        .unwrap();
    // A revert from the recalculation runs over the put-back: it stays.
    store
        .revert_to_counted(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert!(!mark(&store), "a put-back that stays is not undone");
    let _ = fs::remove_dir_all(&store.dir);

    let store = temp_store("t1702b");
    let (id, _p) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let put_back = store.activity(&id).last().unwrap().ts_ms;
    store
        .revert_to_counted(&id, put_back, USER_ACTOR, None)
        .unwrap();
    let undone = store
        .activity_items(&id)
        .iter()
        .find(|a| a.ts_ms == put_back)
        .map(|a| a.undone)
        .unwrap();
    assert!(undone, "the revert named the put-back");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Designs A5 and A6 (UX-1602, HUNT-1601): the entry that created the
/// job is `created` in the history; the card keeps its AI mark while
/// AI steps stand after the user's revert of one, and loses it after
/// Revert all.
#[test]
fn the_creation_is_marked_and_the_ai_mark_follows_what_stands() {
    let store = temp_store("r17-created");
    let p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, "claude", "Ex").unwrap();
    ai_change(&store, &id, 1);
    store.revert_last(&id, "claude", None).unwrap();
    let items = store.activity_items(&id);
    assert!(items.last().unwrap().created);
    assert!(items[..items.len() - 1].iter().all(|a| !a.created));
    let json = serde_json::to_value(&items[0]).unwrap();
    assert!(json.get("created").is_none(), "{json}");

    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    ai_change(&store, &id, 2);
    let a3 = ai_change(&store, &id, 3);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a3))
        .unwrap();
    let card = store.summarize(&id).unwrap();
    assert_eq!(card.changed_by_ai.map(|a| a.summary).as_deref(), Some("A2"));
    let listed = || {
        let (all, _) = store.scan().unwrap();
        let q = crate::library::Query {
            by_ai: true,
            ..Default::default()
        };
        crate::library::search(all, &q)
            .unwrap()
            .iter()
            .any(|c| c.id == id)
    };
    assert!(listed());
    store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_none());
    assert!(!listed());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1603: a fraction just above the current format is newer.
#[test]
fn t1703_a_fraction_above_the_current_format_is_newer() {
    let v = crate::model::SCHEMA_VERSION;
    assert_eq!(
        newer_format(&format!("{{\"schema_version\":{v}.5,\"name\":\"x\"}}")),
        Some(u64::from(v) + 1)
    );
    assert_eq!(
        scan_version(format!("{{\"schema_version\":{v}.5,\"x\":[[[").as_bytes()),
        Some(u64::from(v) + 1)
    );
}

/// ARCH-1701 / TEST-1708 (design A, owner decision 1 of round 18): A1
/// accepted, the user's revert of it, then the AI takes that revert
/// back. A1 is in the job again, so the AI's take-back is a step and
/// Revert all from it takes A1 out again.
#[test]
fn r18_an_ais_take_back_of_the_users_revert_of_accepted_work_is_a_step() {
    let store = temp_store("r18-a1");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let r = store.activity(&id).last().unwrap().ts_ms;
    assert!(store.pending_review(&id).is_none());
    let p = store
        .revert_to(&id, r, "claude", Some("Putting my note back."))
        .unwrap();
    assert_eq!(p.notes, "A1", "A1 is back");
    let tb = store.activity(&id).last().unwrap().ts_ms;
    let review = store
        .pending_review(&id)
        .expect("the AI's take-back waits for review");
    assert_eq!(review.steps, vec![tb]);
    assert_eq!(review.since_ts_ms, tb);
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_some());
    assert!(listed_by_ai(&store, &id));
    let p = store
        .revert_to(&id, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(p, created, "Revert all takes A1 out again");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1701, the case the boards missed (a): A1 accepted, the user's
/// revert, the user's take-back of it (A1 stands), then the AI reverts
/// that take-back: accepted work is out, a step; Revert all puts A1
/// back.
#[test]
fn r18_an_ais_revert_of_the_users_take_back_is_a_step() {
    let store = temp_store("r18-a2");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    let accepted = store.load(&id).unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let r = store.activity(&id).last().unwrap().ts_ms;
    store.revert_to(&id, r, USER_ACTOR, None).unwrap();
    let tb = store.activity(&id).last().unwrap().ts_ms;
    assert!(store.pending_review(&id).is_none());
    let p = store
        .revert_to(&id, tb, "claude", Some("No note."))
        .unwrap();
    assert_eq!(p.notes, "", "A1 out");
    let ar = store.activity(&id).last().unwrap().ts_ms;
    let review = store.pending_review(&id).expect("the AI's revert waits");
    assert_eq!(review.steps, vec![ar]);
    assert_eq!(review.since_ts_ms, ar);
    let p = store
        .revert_to(&id, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(p, accepted, "Revert all puts A1 back");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1701, the case the boards missed (b): A1 accepted, the user's
/// revert of A1, A2 (waits), then the AI takes the user's revert back
/// (A1 in, A2 out). One step; Revert all starts at A2, not at the
/// user's revert, so it brings neither A1 nor A2 back.
#[test]
fn r18_an_ais_take_back_over_a_later_step_starts_revert_all_at_that_step() {
    let store = temp_store("r18-a3");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let r = store.activity(&id).last().unwrap().ts_ms;
    let a2 = ai_change(&store, &id, 2);
    let p = store.revert_to(&id, r, "claude", None).unwrap();
    assert_eq!((p.notes.as_str(), p.job.address.as_str()), ("A1", ""));
    let tb = store.activity(&id).last().unwrap().ts_ms;
    let review = store.pending_review(&id).expect("the take-back waits");
    assert_eq!(review.steps, vec![tb], "A2 is out, no step");
    assert_eq!(review.since_ts_ms, a2, "from the step it took out");
    let p = store
        .revert_to(&id, review.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(p, created, "neither A1 nor A2");
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// HUNT-1702 / TEST-1708: the AI's revert of accepted work waits for
/// review, so the card has the AI mark and the by-AI query lists it;
/// after Accept the mark follows what stands again.
#[test]
fn r18_an_ais_revert_of_accepted_work_is_in_the_ai_list() {
    let store = temp_store("r18-a4");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.mark_reviewed(&id, a1).unwrap();
    store.revert_last(&id, "claude", None).unwrap();
    let ar = store.activity(&id).last().unwrap().ts_ms;
    assert_eq!(store.pending_review(&id).unwrap().steps, vec![ar]);
    let card = store.summarize(&id).unwrap();
    assert_eq!(card.changed_by_ai.map(|a| a.ts_ms), Some(ar));
    assert!(listed_by_ai(&store, &id));
    store.mark_reviewed(&id, ar).unwrap();
    assert!(store.pending_review(&id).is_none());
    assert!(store.summarize(&id).unwrap().changed_by_ai.is_none());
    assert!(!listed_by_ai(&store, &id));
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-1701 / HUNT-1701 (design D), changed by ADR 0007: when the job
/// is already as before the steps (the user typed the old value back;
/// the AI set and reset it) the review is over by itself and a Revert
/// writes nothing.
#[test]
fn r18_a_revert_of_changes_already_undone_by_hand_ends_the_review() {
    let store = temp_store("r18-d");
    // The user's editor put the notes back.
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let with = store.load(&id).unwrap();
    store.save_checked(&id, &created, &with).unwrap();
    // The job is its baseline again: the review ended by itself, and a
    // Revert all has nothing to write (ADR 0007, owner decision 1 of
    // round 20; was: the revert was logged and ended the review).
    assert!(store.pending_review(&id).is_none());
    let n = store.activity(&id).len();
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.entry_ts_ms, None, "nothing to revert");
    assert_eq!(store.activity(&id).len(), n);
    assert_eq!(store.load(&id).unwrap(), created);
    assert!(store.pending_review(&id).is_none());
    // The card names the AI's change of the history, which no revert
    // undid (was: none, after the logged revert).
    assert_eq!(
        store.summarize(&id).unwrap().changed_by_ai.map(|a| a.ts_ms),
        Some(a1)
    );

    // The AI set the notes and set them back by hand (a change).
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    store
        .save_as(Some(id.clone()), &created, "claude", "A2")
        .unwrap();
    // As the user left it: nothing waits (ADR 0007; was: two steps).
    assert!(store.pending_review(&id).is_none());
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.entry_ts_ms, None);
    assert!(store.pending_review(&id).is_none());
    // The card names the AI's newest change of the history (was: none).
    let a2 = store.activity(&id).last().unwrap().ts_ms;
    assert_eq!(
        store.summarize(&id).unwrap().changed_by_ai.map(|a| a.ts_ms),
        Some(a2)
    );

    // The AI took its step back: nothing stands, nothing is logged.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    store.revert_last(&id, "claude", None).unwrap();
    let n = store.activity(&id).len();
    let r = store.revert_to_counted(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.entry_ts_ms, None);
    assert_eq!(store.activity(&id).len(), n);
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-1702 / TEST-1708 (design E): a write with a base is a change of
/// an existing job; after a delete there is none, so nothing is
/// written or logged, and the deleted job restores under its id.
#[test]
fn r18_a_write_with_a_base_after_a_delete_is_refused() {
    let store = temp_store("r18-e");
    let id = users_job(&store);
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.notes = "AI note".into();
    let entry = store.delete(&id, USER_ACTOR, "Deleted").unwrap();
    let e = store
        .save_as_checked(&id, &next, "claude", "AI note", Some(&base))
        .unwrap_err();
    assert_eq!(e.code(), "not_found", "{e}");
    assert!(!store.path(&id).unwrap().exists(), "no file");
    assert!(store.activity(&id).is_empty(), "no log");
    assert!(!store.exists(&id));
    assert_eq!(store.restore(&entry.entry).unwrap(), id);
    assert_eq!(store.load(&id).unwrap(), base);
    // Creation with a given id (no base) is unchanged.
    let other = format!("{id}-new");
    assert!(matches!(
        store.save_as_checked(&other, &next, "claude", "New", None),
        Ok(CheckedSave::Saved { .. })
    ));
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-1703 / HUNT-1704 (design C): Revert all, then three take-backs
/// in a row: each summary says what it did to the AI's changes and
/// quotes a change, never another revert.
#[test]
fn r18_chained_take_backs_never_nest_their_summaries() {
    let store = temp_store("r18-c1");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    ai_change(&store, &id, 2);
    store.revert_to(&id, a1, USER_ACTOR, None).unwrap();
    for _ in 0..3 {
        let last = store.activity(&id).last().unwrap().ts_ms;
        store.revert_to(&id, last, USER_ACTOR, None).unwrap();
    }
    let log = store.activity(&id);
    let got: Vec<&str> = log[log.len() - 4..]
        .iter()
        .map(|e| e.summary.as_str())
        .collect();
    assert_eq!(
        got,
        [
            "Reverted 2 changes since: A1",
            "Put back 2 changes since: A1",
            "Reverted 2 changes since: A1",
            "Put back 2 changes since: A1",
        ]
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// UX-1701 / UI-1703 (design C): AI change B, the AI's own revert, the
/// user's Undo of it (B back), the user's Redo (B out): the history
/// rows say what each did, by entry time, and the summaries quote B.
#[test]
fn r18_history_items_say_what_a_revert_took_out_and_put_back() {
    let store = temp_store("r18-c2");
    let id = users_job(&store);
    let b = ai_change(&store, &id, 1);
    store
        .revert_last(&id, "claude", Some("AI takes it back"))
        .unwrap();
    let ar = store.activity(&id).last().unwrap().ts_ms;
    store.revert_to(&id, ar, USER_ACTOR, None).unwrap();
    let undo = store.activity(&id).last().unwrap().ts_ms;
    assert_eq!(store.load(&id).unwrap().notes, "A1");
    store.revert_to(&id, undo, USER_ACTOR, None).unwrap();
    let redo = store.activity(&id).last().unwrap().ts_ms;
    assert_eq!(store.load(&id).unwrap().notes, "");
    let items = store.activity_items(&id);
    let item = |ts: u64| items.iter().find(|x| x.ts_ms == ts).unwrap();
    assert_eq!(item(ar).took_out.as_deref(), Some(&[b][..]));
    assert_eq!(item(ar).put_back.as_deref(), Some(&[][..]));
    assert_eq!(item(undo).put_back.as_deref(), Some(&[b][..]));
    assert_eq!(item(undo).took_out.as_deref(), Some(&[][..]));
    assert_eq!(item(undo).summary, "Put back: A1");
    assert_eq!(item(redo).took_out.as_deref(), Some(&[b][..]));
    assert_eq!(item(redo).put_back.as_deref(), Some(&[][..]));
    assert_eq!(item(redo).summary, "Reverted: A1");
    assert_eq!(
        (item(redo).took_out_count, item(redo).put_back_count),
        (Some(1), Some(0))
    );
    assert!(item(b).took_out.is_none(), "a change has no effect");
    let json = serde_json::to_value(item(b)).unwrap();
    assert!(json.get("took_out").is_none(), "{json}");
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1705: A, B, the user's revert of B, C, then a revert from B
/// again (B and C out). The revert of B was swallowed by a revert from
/// the same entry, not taken back: B is still out, so the revert of B
/// is not marked undone (design A4, the `u > own` boundary).
#[test]
fn t1802_a_revert_swallowed_by_one_from_the_same_entry_is_not_marked_undone() {
    let store = temp_store("t1802");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    let b = ai_change(&store, &id, 2);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(b))
        .unwrap();
    let rb = store.activity(&id).last().unwrap().ts_ms;
    let c = ai_change(&store, &id, 3);
    store.revert_to(&id, b, USER_ACTOR, None).unwrap();
    assert_eq!(store.load(&id).unwrap().job.address, "", "B still out");
    let items = store.activity_items(&id);
    let mark = |ts: u64| items.iter().find(|x| x.ts_ms == ts).unwrap().undone;
    assert!(mark(b) && mark(c));
    assert!(!mark(rb), "B is still out: its revert was not taken back");
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1707 (R15): the answer of "revert the latest change" names the
/// entry it logged, the one the app's Undo then takes back.
#[test]
fn t1803_revert_last_reports_the_entry_it_logged() {
    let store = temp_store("t1803");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let r = store
        .revert_last_reported(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let last = store.activity(&id).last().unwrap().clone();
    assert_eq!(r.entry_ts_ms, Some(last.ts_ms));
    assert_eq!(last.undid_from, Some(a1));
    let _ = fs::remove_dir_all(&store.dir);
}
