//! Outside saves, older Tectoras and conflicts (round 21).

use super::*;

fn colleague_kept(p: &Project) -> bool {
    p.job.number == "OLD-TECTORA" && p.parts[0].edges[1].overhang == 0.9
}

/// ERR-2001: AI step, another program's unlogged save, AI step, Revert
/// all: the colleague's job number and overhang stay, the AI's two
/// values go, and the banner's figures leave the colleague's overhang
/// out (it is in `before`).
#[test]
fn r10_an_outside_save_before_an_ai_step_survives_revert_all() {
    let store = temp_store("r10-ai");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    outside_write(&store, &id, colleague);
    ai_change(&store, &id, 2);
    let open = store.pending_review(&id).unwrap();
    assert!(
        colleague_kept(open.before.as_ref().unwrap()),
        "folded into the baseline"
    );
    assert_eq!(open.count, 2);
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert!(colleague_kept(&r.project));
    assert_eq!(
        (r.project.notes.as_str(), r.project.job.address.as_str()),
        ("", "")
    );
    assert!(colleague_kept(&store.load(&id).unwrap()));
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-2001 with a per-step revert, and with the editor's own save,
/// between the outside save and Revert all; and after both per-step
/// reverts the job is its baseline: the review ends (UX-2001 item 2).
#[test]
fn r10_an_outside_save_survives_a_step_revert_and_an_editor_save() {
    let store = temp_store("r10-mix");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    outside_write(&store, &id, colleague);
    let a2 = ai_change(&store, &id, 2);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a2))
        .unwrap();
    let open = store.pending_review(&id).unwrap();
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert!(colleague_kept(&r.project));
    assert_eq!(r.project.notes, "");

    // The editor saves after the outside save.
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    outside_write(&store, &id, colleague);
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.job.customer = "C-ed".into();
    store.save_checked(&id, &u, &cur).unwrap();
    ai_change(&store, &id, 2);
    let open = store.pending_review(&id).unwrap();
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert!(colleague_kept(&r.project));
    assert_eq!(
        (
            r.project.notes.as_str(),
            r.project.job.address.as_str(),
            r.project.job.customer.as_str()
        ),
        ("", "", "C-ed")
    );

    // An outside save after the editor's own save (its base is the job
    // the editor saved), then the two per-step reverts: nothing waits.
    let id = users_job(&store);
    let a1b = ai_change(&store, &id, 1);
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.job.customer = "C-ed".into();
    store.save_checked(&id, &u, &cur).unwrap();
    outside_write(&store, &id, colleague);
    let a2 = ai_change(&store, &id, 2);
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a2))
        .unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1b))
        .unwrap();
    let now = store.load(&id).unwrap();
    assert!(colleague_kept(&now));
    assert_eq!(
        (now.notes.as_str(), now.job.customer.as_str()),
        ("", "C-ed")
    );
    assert!(
        store.pending_review(&id).is_none(),
        "the job is its baseline"
    );
    assert_eq!(store.summarize(&id).unwrap().review_pending, None);
    let _ = (a1, fs::remove_dir_all(&store.dir));
}

/// ERR-2001 case 4: a baseline of round 20 (no `last_saved`) after the
/// editor's unlogged save cannot tell another program's save from the
/// AI's: Revert all refuses, also after one more AI step (sticky), and
/// nothing is written; the per-step Revert still works, the steps left
/// are history then (`steps_stand`), and Accept ends it.
#[test]
fn r10_an_outside_save_that_cannot_be_told_apart_is_refused_and_sticks() {
    let store = temp_store("r10-sticky");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.job.customer = "C-ed".into();
    store.save_checked(&id, &u, &cur).unwrap();
    let mut file = baseline_json(&store, &id);
    assert!(file["baseline"]["last_saved"].is_object());
    file["baseline"]
        .as_object_mut()
        .unwrap()
        .remove("last_saved");
    fs::write(store.baseline_path(&id).unwrap(), file.to_string()).unwrap();
    outside_write(&store, &id, colleague);
    let job = fs::read(store.path(&id).unwrap()).unwrap();
    let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_outside", "{e}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), job);
    let a2 = ai_change(&store, &id, 2);
    assert_eq!(baseline_json(&store, &id)["baseline"]["outside"], true);
    let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_outside", "sticky: {e}");
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a2))
        .unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let left = store
        .pending_review(&id)
        .expect("the colleague's edit differs");
    assert!(!left.steps_stand, "no AI step stands: history only");
    let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_outside");
    let now = store.load(&id).unwrap();
    assert!(colleague_kept(&now));
    store
        .mark_reviewed(&id, store.activity(&id).last().unwrap().ts_ms)
        .unwrap();
    assert!(store.pending_review(&id).is_none());
    assert!(baseline_json(&store, &id)["baseline"].is_null());
    let _ = fs::remove_dir_all(&store.dir);
}

/// R10: another program's edit of a value the AI set is a conflict
/// like the editor's (R3): Revert all refuses, nothing is written.
#[test]
fn r10_an_outside_edit_of_an_ai_value_is_a_conflict() {
    let store = temp_store("r10-conflict");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    outside_write(&store, &id, |p| p.notes = "the colleague's".into());
    let job = fs::read(store.path(&id).unwrap()).unwrap();
    let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_conflict", "{e}");
    assert_eq!(e.detail(), Some("notes"));
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), job);
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-2002: an older Tectora's logged AI write (its entry, its file,
/// the baseline file as before it) is no outside save: Revert all
/// writes. When it then saved unlogged too, that edit is kept.
#[test]
fn arch2002_a_logged_ai_write_of_an_older_tectora_is_no_outside_save() {
    let store = temp_store("arch2002");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    let a1 = ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    let old = fs::read(&path).unwrap();
    ai_change(&store, &id, 2);
    fs::write(&path, &old).unwrap();
    let open = store.pending_review(&id).unwrap();
    assert_eq!(open.count, 2);
    let r = store.revert_review(&id, a1, USER_ACTOR, None).unwrap();
    assert_eq!(r.project, created);

    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    let old = fs::read(&path).unwrap();
    ai_change(&store, &id, 2);
    fs::write(&path, &old).unwrap();
    outside_write(&store, &id, colleague);
    let r = store.revert_review(&id, a1, USER_ACTOR, None).unwrap();
    assert!(colleague_kept(&r.project));
    assert_eq!(
        (r.project.notes.as_str(), r.project.job.address.as_str()),
        ("", "")
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-2001: an Accept that wrote only the review mark (an older
/// Tectora, or ours when the baseline write after the mark failed)
/// ends the review: no banner, no card mark, Revert all is stale.
/// Accepted up to the first of two steps, the later one alone waits.
#[test]
fn arch2001_an_older_tectoras_accept_ends_the_review() {
    let store = temp_store("arch2001");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    assert_eq!(store.summarize(&id).unwrap().review_pending, Some(1));
    fs::write(
        store.review_path(&id).unwrap(),
        serde_json::json!({ "accepted_ms": a1 }).to_string(),
    )
    .unwrap();
    assert!(store.pending_review(&id).is_none());
    assert!(store.review_status(&id).unwrap().is_none());
    assert_eq!(store.summarize(&id).unwrap().review_pending, None);
    let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_stale", "{e}");
    assert_eq!(store.load(&id).unwrap().notes, "A1");

    // With a later step: that step alone waits, with the user's edit.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.job.number = "N-1".into();
    store.save_checked(&id, &u, &cur).unwrap();
    let a2 = ai_change(&store, &id, 2);
    fs::write(
        store.review_path(&id).unwrap(),
        serde_json::json!({ "accepted_ms": a1 }).to_string(),
    )
    .unwrap();
    let open = store.pending_review(&id).expect("A2 was not accepted");
    assert_eq!(open.steps, vec![a2]);
    let before = open.before.clone().unwrap();
    assert_eq!(
        (before.notes.as_str(), before.job.number.as_str()),
        ("A1", "N-1")
    );
    assert_eq!(store.summarize(&id).unwrap().review_pending, Some(1));
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(
        (
            r.project.notes.as_str(),
            r.project.job.address.as_str(),
            r.project.job.number.as_str()
        ),
        ("A1", "", "N-1")
    );

    // Our own Accept whose baseline write was lost: the mark decides.
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    let open_file = fs::read(&path).unwrap();
    store.mark_reviewed(&id, a1).unwrap();
    fs::write(&path, &open_file).unwrap();
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-2002: the user's edit of a value the AI set is a conflict only
/// while it stands: putting the AI's value back, or typing the settled
/// value, ends it and Revert all writes again; of two conflicts the
/// one put back goes and the refusal names only the other.
#[test]
fn err2002_putting_the_ai_value_back_clears_the_conflict() {
    let store = temp_store("err2002");
    let set = |store: &Store, id: &str, f: &dyn Fn(&mut Project)| {
        let cur = store.load(id).unwrap();
        let mut u = cur.clone();
        f(&mut u);
        store.save_checked(id, &u, &cur).unwrap();
    };
    for back in [25.0, 40.0] {
        let id = users_job(&store);
        let settled = store.load(&id).unwrap();
        assert_eq!(settled.parts[0].edges[0].pitch_deg, 40.0);
        let mut q = settled.clone();
        q.parts[0].edges[0].pitch_deg = 25.0;
        store
            .save_as(Some(id.clone()), &q, "claude", "Pitch 25")
            .unwrap();
        let a1 = store.activity(&id).last().unwrap().ts_ms;
        set(&store, &id, &|p| p.parts[0].edges[0].pitch_deg = 30.0);
        let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
        assert_eq!(e.code(), "revert_conflict");
        set(&store, &id, &|p| p.parts[0].edges[0].pitch_deg = back);
        assert!(
            baseline_json(&store, &id)["baseline"]["conflicts"]
                .as_array()
                .is_none_or(Vec::is_empty)
        );
        let r = store.revert_review(&id, a1, USER_ACTOR, None).unwrap();
        assert_eq!(
            r.project.parts[0].edges[0].pitch_deg, 40.0,
            "back to {back}"
        );
    }
    // Two conflicts, one put back.
    let id = users_job(&store);
    let mut q = store.load(&id).unwrap();
    q.parts[0].edges[0].pitch_deg = 25.0;
    q.notes = "AI".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Two")
        .unwrap();
    let a1 = store.activity(&id).last().unwrap().ts_ms;
    set(&store, &id, &|p| {
        p.parts[0].edges[0].pitch_deg = 30.0;
        p.notes = "mine".into();
    });
    set(&store, &id, &|p| p.notes = "AI".into());
    let e = store.revert_review(&id, a1, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_conflict");
    assert_eq!(e.detail(), Some("parts[0].edges[0].pitch_deg"));
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-2005: Revert all of an AI-created job whose creation the trim
/// took out counts and names from the first kept step, not one later.
#[test]
fn arch2005_revert_all_of_a_created_job_past_the_trim_counts_every_step() {
    let store = temp_store("arch2005");
    let mut p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, "claude", "Created by AI").unwrap();
    for n in 0..55 {
        p.notes = format!("AI {n}");
        store
            .save_as(Some(id.clone()), &p, "claude", &format!("AI step {n}"))
            .unwrap();
    }
    let log = store.activity(&id);
    assert!(
        log.iter().all(|e| e.before.is_some()),
        "the creation was trimmed"
    );
    let open = store.pending_review(&id).unwrap();
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!((r.undone, r.undone_ai), (log.len(), log.len()));
    let last = store.activity(&id).last().unwrap().clone();
    assert_eq!(last.undid_from, Some(log[0].ts_ms));
    assert!(last.summary.ends_with(&log[0].summary), "{}", last.summary);
    assert_eq!(r.project.notes, "");
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-2006: a baseline file an older Tectora's delete left at an id
/// is not the review of the next job of that id, logged or not.
#[test]
fn arch2006_a_baseline_left_by_another_job_is_no_review() {
    let store = temp_store("arch2006");
    for logged in [true, false] {
        let id = users_job(&store);
        ai_change(&store, &id, 1);
        let path = store.baseline_path(&id).unwrap();
        let left = fs::read(&path).unwrap();
        // The older Tectora's delete: the job and its log go, the
        // baseline stays.
        store.purge(&id).unwrap();
        let mut p = examples::find("gable").unwrap().project();
        p.notes = "a new job".into();
        let again = if logged {
            store.save_as(None, &p, USER_ACTOR, "Created").unwrap()
        } else {
            store.save(None, &p).unwrap()
        };
        assert_eq!(again, id);
        fs::write(&path, &left).unwrap();
        assert!(store.pending_review(&id).is_none(), "logged {logged}");
        assert!(store.review_status(&id).unwrap().is_none());
        assert_eq!(store.summarize(&id).unwrap().review_pending, None);
        store.purge(&id).unwrap();
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// UX-2001 (owner decision 4 of round 21): the review's `changes` are
/// the baseline against the job now, the pair the figures use: the
/// user's 0.7 over the AI's 0.9 is "0.5 -> 0.7", and two AI steps on
/// one value of an AI's new job are one change from the job as created.
#[test]
fn ux2001_the_review_changes_are_the_net_difference() {
    let store = temp_store("ux2001");
    let id = users_job(&store);
    let mut q = store.load(&id).unwrap();
    let was = q.parts[0].edges[0].overhang;
    q.parts[0].edges[0].overhang = 0.9;
    store
        .save_as(Some(id.clone()), &q, "claude", "AI 0.9")
        .unwrap();
    let mut u = q.clone();
    u.parts[0].edges[0].overhang = 0.7;
    store.save_checked(&id, &u, &q).unwrap();
    let r = store.review_status(&id).unwrap().unwrap();
    let c: Vec<_> = r
        .changes
        .iter()
        .map(|c| (c.field.as_str(), c.before.clone(), c.after.clone()))
        .collect();
    assert_eq!(
        c,
        vec![("overhang", serde_json::json!(was), serde_json::json!(0.7))]
    );

    let mut p = examples::find("gable").unwrap().project();
    let was = p.parts[0].edges[0].overhang;
    let id = store.save_as(None, &p, "claude", "Created by AI").unwrap();
    for o in [0.6, 0.7] {
        p.parts[0].edges[0].overhang = o;
        store.save_as(Some(id.clone()), &p, "claude", "AI").unwrap();
    }
    let r = store.review_status(&id).unwrap().unwrap();
    assert_eq!(r.pending.count, 3);
    let c: Vec<_> = r
        .changes
        .iter()
        .map(|c| (c.field.as_str(), c.before.clone(), c.after.clone()))
        .collect();
    assert_eq!(
        c,
        vec![("overhang", serde_json::json!(was), serde_json::json!(0.7))]
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-2004: the review's `before_rev` moves with the user's own
/// edit of the baseline (R3) while `since_ts_ms` and `count` stay.
#[test]
fn arch2004_before_rev_moves_with_the_users_edit() {
    let store = temp_store("arch2004");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    let one = store.review_status(&id).unwrap().unwrap();
    assert!(!one.before_rev.is_empty());
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.parts[0].edges[1].overhang = 0.8;
    store.save_checked(&id, &u, &cur).unwrap();
    let two = store.review_status(&id).unwrap().unwrap();
    assert_eq!(
        (two.pending.since_ts_ms, two.pending.count),
        (one.pending.since_ts_ms, one.pending.count)
    );
    assert_ne!(two.before_rev, one.before_rev);
    let _ = fs::remove_dir_all(&store.dir);
}

// ---- Round-21 TEST proposals (appended to the copy's store.rs tests only) ----

/// TEST-2101 (ADR 0007 R9 with a later entry): Accept up to the step the
/// banner showed leaves the AI step that came in after it waiting; the
/// new baseline keeps the user's unlogged edits made before and after
/// that step, and Revert all takes out only the later step.
#[test]
fn t2101_accept_up_to_a_shown_step_keeps_the_later_ai_step_waiting() {
    let store = temp_store("t2101");
    let id = users_job(&store);
    let a1 = ai_change(&store, &id, 1);
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.job.number = "N-1".into();
    store.save_checked(&id, &u, &cur).unwrap();
    let a2 = ai_change(&store, &id, 2);
    let cur = store.load(&id).unwrap();
    let mut u = cur.clone();
    u.job.customer = "C-2".into();
    store.save_checked(&id, &u, &cur).unwrap();
    // The banner showed A1 only; A2 landed before the press.
    store.mark_reviewed(&id, a1).unwrap();
    let open = store
        .pending_review(&id)
        .expect("A2 was never shown: it still waits");
    assert_eq!(open.steps, vec![a2]);
    let before = open.before.clone().unwrap();
    assert_eq!(
        (
            before.notes.as_str(),
            before.job.address.as_str(),
            before.job.number.as_str(),
            before.job.customer.as_str()
        ),
        ("A1", "", "N-1", "C-2")
    );
    let r = store
        .revert_review(&id, open.since_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(
        (
            r.project.notes.as_str(),
            r.project.job.address.as_str(),
            r.project.job.number.as_str(),
            r.project.job.customer.as_str()
        ),
        ("A1", "", "N-1", "C-2")
    );
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-2102 (ADR 0007 R4): the user's own logged change while the AI's
/// change waits settles the job: no review, the file says settled.
#[test]
fn t2102_the_users_logged_change_settles_the_review() {
    let store = temp_store("t2102");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    assert!(store.pending_review(&id).is_some());
    let mut q = store.load(&id).unwrap();
    q.job.number = "by the user".into();
    store
        .save_as(Some(id.clone()), &q, USER_ACTOR, "Number")
        .unwrap();
    assert!(store.pending_review(&id).is_none());
    assert!(baseline_json(&store, &id)["baseline"].is_null());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-2103: a failed bundle import leaves no baseline file (the
/// import's Accept writes one), so the next job of that name keeps it.
#[test]
fn t2103_purge_and_restore_move_the_baseline_and_leave_nothing() {
    let store = temp_store("t2103");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    assert!(path.exists());
    let e = store.delete(&id, USER_ACTOR, "gone").unwrap();
    assert!(!path.exists());
    store.restore(&e.entry).unwrap();
    assert!(path.exists(), "the baseline comes back with the job");
    store.purge(&id).unwrap();
    assert!(!path.exists());
    // A job of the same name gets the name as its id again.
    let p = examples::find("gable").unwrap().project();
    let again = store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    assert_eq!(again, id);
    assert!(store.pending_review(&again).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-2104: a baseline file left at an id (no job, no log) is a
/// leftover: a new job of that name takes another id and opens with no
/// review (ARCH-2006's shape, by this Tectora).
#[test]
fn t2104_a_stray_baseline_file_keeps_its_id_from_a_new_job() {
    let store = temp_store("t2104");
    let id = users_job(&store);
    ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    let stray = fs::read(&path).unwrap();
    store.purge(&id).unwrap();
    fs::write(&path, &stray).unwrap();
    let p = examples::find("gable").unwrap().project();
    let again = store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    assert_ne!(again, id, "the stray baseline is a leftover");
    assert!(store.pending_review(&again).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-2105: a hostile baseline file is not used: one with too many
/// conflicts, or of a newer format, whose baseline differs from what
/// the log gives. The review is the log's (`before` the job before A1),
/// never the file's.
#[test]
fn t2105_a_hostile_baseline_is_not_used_even_when_it_parses() {
    let store = temp_store("t2105");
    let id = users_job(&store);
    let created = store.load(&id).unwrap();
    ai_change(&store, &id, 1);
    let path = store.baseline_path(&id).unwrap();
    let good = baseline_json(&store, &id);
    let mut bait = good.clone();
    bait["baseline"]["project"]["job"]["customer"] = serde_json::json!("from the file");
    let mut newer = bait.clone();
    newer["format"] = serde_json::json!(99);
    let mut many = bait.clone();
    many["baseline"]["conflicts"] = serde_json::json!(vec!["x"; baseline::MAX_CONFLICTS + 1]);
    let mut long = bait.clone();
    long["baseline"]["conflicts"] = serde_json::json!(vec!["y".repeat(301)]);
    for (name, bad) in [("newer", newer), ("many", many), ("long", long)] {
        fs::write(&path, bad.to_string()).unwrap();
        let p = store.pending_review(&id).expect("derived from the log");
        assert_eq!(
            p.before.as_ref().map(|b| b.job.customer.as_str()),
            Some(created.job.customer.as_str()),
            "{name}"
        );
    }
    let _ = fs::remove_dir_all(&store.dir);
}
