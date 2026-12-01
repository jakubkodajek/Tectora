//! The stored result's recalculation and the offer's figures.

use super::*;

/// Audit 2026-11-23 ARCH-1102: putting the offer's figures back on a
/// job that was never there answers `not_found` and, as Revert, Revert
/// all and Accept, makes no lock file for it.
#[test]
fn putting_figures_back_on_a_job_that_is_not_there_leaves_no_lock() {
    let store = temp_store("restore-gone");
    fs::create_dir_all(store.activity_dir()).unwrap();
    let e = store
        .restore_offer_result("ghost-job", 5, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "not_found", "{e}");
    assert!(fs::symlink_metadata(store.activity_dir().join("ghost-job.lock")).is_err());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn an_imported_offer_whose_design_was_edited_is_never_recalculated() {
    // R2-1: a bundle import saves the job with its stored result under
    // a new id; the design was edited after the result was taken.
    let store = temp_store("refresh-import");
    let mut p = examples::find("gable").unwrap().project();
    let mut s = crate::snapshot::take(&p);
    p.parts[0].edges[0].pitch_deg = 25.0;
    s.engine_version = "0.0.1".into();
    p.result_snapshot = Some(s.clone());
    let id = store.save(None, &p).unwrap();
    assert!(store.result_origins(&id).is_empty());
    assert!(!store.refresh_stored_result(&id).unwrap());
    assert_eq!(store.load(&id).unwrap().result_snapshot, Some(s.clone()));
    // Nor with this engine's version on figures of the old design.
    s.engine_version = crate::snapshot::ENGINE_VERSION.into();
    p.result_snapshot = Some(s);
    let id = store.save(None, &p).unwrap();
    assert!(store.result_origins(&id).is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn opening_a_job_an_older_engine_stored_updates_its_result_with_a_log_entry() {
    let store = temp_store("refresh");
    let (id, p) = old_offer(&store);
    let s = p.result_snapshot.clone().unwrap();
    let before = store.activity(&id).len();
    assert!(store.refresh_stored_result(&id).unwrap());
    let q = store.load(&id).unwrap();
    let now = q.result_snapshot.as_ref().unwrap();
    assert_eq!(now.engine_version, crate::snapshot::ENGINE_VERSION);
    assert!((now.roof_area - (s.roof_area - 2.0)).abs() < 0.01);
    let log = store.activity(&id);
    assert_eq!(log.len(), before + 1);
    let entry = log.last().unwrap();
    assert_eq!(entry.actor, ENGINE_ACTOR);
    assert!(entry.summary.starts_with(crate::snapshot::REFRESHED_PREFIX));
    // The old figures stay in the log.
    assert_eq!(entry.before.as_ref().unwrap().result_snapshot, Some(s));
    // Once only.
    assert!(!store.refresh_stored_result(&id).unwrap());
    assert_eq!(store.activity(&id).len(), before + 1);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn an_offer_whose_design_was_edited_keeps_its_stored_figures() {
    let store = temp_store("refresh-edited");
    let (id, mut p) = old_offer(&store);
    p.parts[0].edges[0].pitch_deg = 25.0;
    store.save(Some(id.clone()), &p).unwrap();
    assert!(!store.refresh_stored_result(&id).unwrap());
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    // A change of the name, notes or job data is no design change.
    let (id, mut p) = old_offer(&store);
    p.name = "renamed".into();
    p.notes = "called back".into();
    store.save(Some(id.clone()), &p).unwrap();
    assert!(store.refresh_stored_result(&id).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_result_stored_before_its_origin_was_kept_stays() {
    let store = temp_store("refresh-legacy");
    let (id, _) = old_offer(&store);
    fs::remove_file(store.result_origin_path(&id).unwrap()).unwrap();
    assert!(!store.refresh_stored_result(&id).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_reverted_recalculation_stays_reverted() {
    let store = temp_store("refresh-revert");
    let (id, p) = old_offer(&store);
    assert!(store.refresh_stored_result(&id).unwrap());
    store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    assert!(!store.refresh_stored_result(&id).unwrap());
    // So does a copy loaded before the recalculation and saved later.
    let (id, p) = old_offer(&store);
    assert!(store.refresh_stored_result(&id).unwrap());
    store.save(Some(id.clone()), &p).unwrap();
    assert!(!store.refresh_stored_result(&id).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn an_offer_put_back_by_rejecting_a_new_result_still_follows_the_engine() {
    // Hunt R3 BUG-2: the origin then described the rejected result.
    let store = temp_store("refresh-back");
    let (id, offer) = old_offer(&store);
    let mut p = offer.clone();
    let mut s = crate::snapshot::take(&p);
    s.taken_ms = offer.result_snapshot.as_ref().unwrap().taken_ms + 1000;
    p.result_snapshot = Some(s);
    store
        .save_as(Some(id.clone()), &p, "claude-ai", "Store result")
        .unwrap();
    store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert_eq!(
        store.load(&id).unwrap().result_snapshot,
        offer.result_snapshot
    );
    assert!(store.refresh_stored_result(&id).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_result_stored_after_one_dated_ahead_gets_its_origin() {
    // Hunt R3 BUG-5: a colleague's clock an hour ahead blocked every
    // later result.
    let store = temp_store("refresh-ahead");
    let mut p = examples::find("gable").unwrap().project();
    let mut s = crate::snapshot::take(&p);
    let now = s.taken_ms;
    s.taken_ms = u64::MAX;
    p.result_snapshot = Some(s);
    let id = store.save(None, &p).unwrap();
    let mut s = crate::snapshot::take(&p);
    s.taken_ms = now;
    p.result_snapshot = Some(s);
    store.save(Some(id.clone()), &p).unwrap();
    assert!(store.result_origin(&id, now).is_some());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-28 (towers, errors "to check"): towers are calculated
/// on save as well (each tier and the shaft's cut), so they count
/// towards the bound like walls and objects.
#[test]
fn towers_count_towards_the_design_checked_on_save() {
    let mut p = examples::find("gable").unwrap().project();
    let bare = design_items(&p);
    let t = crate::edit::towers::preset(
        crate::edit::towers::TowerPreset::Onion,
        crate::geom::Point2::new(3.0, 3.0),
        2.0,
        9.0,
    );
    let per = 1 + t.tiers.len();
    p.towers = vec![t; 50];
    assert_eq!(design_items(&p), bare + 50 * per);
    assert!(design_items(&p) > ORIGIN_MAX_ITEMS);
}

#[test]
fn a_design_too_large_to_check_on_save_gets_no_origin() {
    // Hunt R3 BUG-1: checking the result held the job's lock for a
    // minute on a hostile file.
    let store = temp_store("refresh-large");
    let mut p = examples::find("gable").unwrap().project();
    let e = p.parts[0].edges[0].clone();
    for _ in 0..ORIGIN_MAX_ITEMS {
        p.parts[0].edges[0].breaks.push(crate::model::PitchBreak {
            height: e.eave_height + 1.0,
            pitch_deg: e.pitch_deg,
        });
    }
    let mut s = crate::snapshot::take(&examples::find("gable").unwrap().project());
    s.engine_version = crate::snapshot::ENGINE_VERSION.into();
    p.result_snapshot = Some(s);
    let t = std::time::Instant::now();
    let id = store.save(None, &p).unwrap();
    assert!(store.result_origins(&id).is_empty());
    assert!(t.elapsed().as_secs() < 5);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_recalculation_that_cannot_be_saved_is_tried_again() {
    // Audit ARCH-502: the origin was marked checked before the save,
    // so a failed save left the old figures for good.
    let store = temp_store("refresh-fail");
    let (id, p) = old_offer(&store);
    let log = store.activity_path(&id).unwrap();
    let _ = fs::remove_file(&log);
    fs::create_dir_all(&log).unwrap();
    assert!(store.refresh_stored_result(&id).is_err());
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    fs::remove_dir_all(&log).unwrap();
    assert!(store.refresh_stored_result(&id).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_purged_job_leaves_no_result_origin_behind() {
    // Hunt R2 BUG-4: a failed bundle import kept `<id>.result.json`
    // and the next job of that name got another id.
    let store = temp_store("refresh-purge");
    let (id, _) = old_offer(&store);
    assert!(store.result_origin_path(&id).unwrap().exists());
    store.purge(&id).unwrap();
    assert!(!store.result_origin_path(&id).unwrap().exists());
    assert_eq!(store.new_id(&id), id);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_stored_result_waits_for_a_pending_ai_review() {
    // Hunt R2 BUG-3: a recalculation after an AI change made Revert
    // undo the recalculation and keep the AI's change.
    let store = temp_store("refresh-review");
    let (id, mut p) = old_offer(&store);
    p.job.customer = "WRONG".into();
    store
        .save_as(Some(id.clone()), &p, "claude-ai", "Customer")
        .unwrap();
    assert!(!store.refresh_stored_result(&id).unwrap());
    store.revert_last(&id, USER_ACTOR, None).unwrap();
    let q = store.load(&id).unwrap();
    assert_ne!(q.job.customer, "WRONG");
    // Reviewed, the result follows the corrected calculation.
    assert!(store.refresh_stored_result(&id).unwrap());
    // An AI change after it starts its own review: rejecting it keeps
    // the recalculated result.
    let mut p = store.load(&id).unwrap();
    let fresh = p.result_snapshot.clone();
    p.notes = "by the AI".into();
    store
        .save_as(Some(id.clone()), &p, "claude-ai", "Notes")
        .unwrap();
    let pending = store.pending_review(&id).unwrap();
    assert_eq!(pending.count, 1);
    assert_eq!(pending.before.unwrap().result_snapshot, fresh);
    // Alone it is no review.
    let (id, _) = old_offer(&store);
    assert!(store.refresh_stored_result(&id).unwrap());
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_result_with_the_same_figures_is_checked_once() {
    let store = temp_store("refresh-same");
    let (id, _) = old_offer_off_by(&store, 0.0);
    assert!(!store.refresh_stored_result(&id).unwrap());
    assert_eq!(
        store.result_origins(&id)[0].checked,
        crate::snapshot::ENGINE_VERSION
    );
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn only_an_offer_follows_the_corrected_calculation() {
    // Jakub's decision 2026-11-22 (audit UX-702g): a draft, an ordered
    // and a done job keep their stored figures.
    use crate::model::JobStatus;
    let store = temp_store("refresh-status");
    for (status, refreshed) in [
        (JobStatus::Draft, false),
        (JobStatus::Offer, true),
        (JobStatus::Ordered, false),
        (JobStatus::Done, false),
    ] {
        let (id, mut p) = old_offer(&store);
        p.job.status = status;
        fs::write(store.path(&id).unwrap(), p.to_json().unwrap()).unwrap();
        assert_eq!(
            store.refresh_stored_result(&id).unwrap(),
            refreshed,
            "{status:?}"
        );
        if !refreshed {
            assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
            assert!(store.activity(&id).iter().all(|e| e.actor != ENGINE_ACTOR));
        }
    }
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn reverting_the_recalculation_puts_the_offer_figures_back_for_good() {
    // Jakub's decision 2026-11-22 (audit UX-702d): the user may put the
    // old offer figures back, by Revert of the engine's entry.
    let store = temp_store("refresh-revert-to");
    let (id, p) = old_offer(&store);
    let summary = store.refresh_result(&id).unwrap().expect("recalculated");
    let entry = store.activity(&id).last().unwrap().clone();
    assert_eq!(
        (entry.actor.as_str(), entry.summary.as_str()),
        (ENGINE_ACTOR, summary.as_str())
    );
    let back = store.revert_to(&id, entry.ts_ms, USER_ACTOR, None).unwrap();
    assert_eq!(back.result_snapshot, p.result_snapshot);
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    // Not recalculated again on the next opens.
    assert_eq!(store.refresh_result(&id).unwrap(), None);
    assert_eq!(store.refresh_result(&id).unwrap(), None);
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    let engine = store
        .activity(&id)
        .iter()
        .filter(|e| e.actor == ENGINE_ACTOR)
        .count();
    assert_eq!(engine, 1);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_job_whose_lock_cannot_be_taken_is_not_recalculated() {
    // Audit 2026-11-22 ARCH-702: the refresh went on without the lock
    // that every other save of the job was refused for.
    let store = temp_store("refresh-lockdir");
    let (id, p) = old_offer(&store);
    let lock = store.activity_dir().join(format!("{id}.lock"));
    let _ = fs::remove_file(&lock);
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("x"), "x").unwrap();
    let log = store.activity(&id).len();
    assert!(!store.refresh_stored_result(&id).unwrap());
    assert_eq!(store.refresh_result(&id).unwrap(), None);
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    assert_eq!(store.activity(&id).len(), log);
    // Once the folder is gone, the next open recalculates it.
    fs::remove_dir_all(&lock).unwrap();
    assert!(store.refresh_stored_result(&id).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn two_opens_at_once_recalculate_a_stored_result_once() {
    // ARCH-702: three servers opening the job at once logged the
    // recalculation twice.
    let store = temp_store("refresh-race");
    for _ in 0..3 {
        let (id, _) = old_offer(&store);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let done: Vec<_> = (0..4)
            .map(|_| {
                let (dir, id, barrier) = (store.dir.clone(), id.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let s = Store::new(dir).unwrap();
                    barrier.wait();
                    s.refresh_result(&id).unwrap()
                })
            })
            .collect();
        let refreshed = done.into_iter().filter_map(|t| t.join().unwrap()).count();
        assert_eq!(refreshed, 1);
        let engine = store
            .activity(&id)
            .iter()
            .filter(|e| e.actor == ENGINE_ACTOR)
            .count();
        assert_eq!(engine, 1);
    }
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_recalculation_calculates_the_roof_once() {
    // Audit 2026-11-22 HUNT-703 / ARCH-703: the save of the fresh
    // result calculated the roof a second time for its origin.
    let store = temp_store("refresh-once");
    // Two buildings that overlap: their join is what the work counts.
    let mut p = examples::find("gable").unwrap().project();
    let mut second = p.parts[0].clone();
    for e in &mut second.edges {
        e.start.x += 3.0;
        e.start.y += 2.0;
    }
    p.parts.push(second);
    let (id, p) = old_offer_of(&store, p, 2.0);
    let (_, once) = crate::work::bounded_by(u64::MAX, || crate::snapshot::take_checked(&p));
    assert!(once > 0);
    let (r, used) = crate::work::bounded_by(u64::MAX, || store.refresh_result(&id));
    assert!(r.unwrap().unwrap().is_some());
    assert!(
        used < once * 3 / 2,
        "{used} steps for {once} per calculation"
    );
    // The fresh result has its origin, checked by this engine.
    let q = store.load(&id).unwrap();
    let fresh = store
        .result_origin(&id, q.result_snapshot.unwrap().taken_ms)
        .expect("origin of the fresh result");
    assert_eq!(fresh.checked, crate::snapshot::ENGINE_VERSION);
    assert_eq!(fresh.input, crate::snapshot::input_digest(&p));
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_deleted_and_restored_offer_keeps_its_result_origin() {
    // Audit 2026-11-22 TEST-703: losing the origin on delete or restore
    // passed every test.
    let store = temp_store("refresh-trash");
    let (id, p) = old_offer(&store);
    let taken = p.result_snapshot.as_ref().unwrap().taken_ms;
    let entry = store.delete(&id, USER_ACTOR, "Deleted").unwrap();
    assert!(!store.result_origin_path(&id).unwrap().exists());
    assert!(
        store
            .trash_dir()
            .join(&entry.entry)
            .join("result.json")
            .exists()
    );
    let back = store.restore(&entry.entry).unwrap();
    assert!(store.result_origin(&back, taken).is_some());
    assert!(store.refresh_stored_result(&back).unwrap());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 TEST-711: the summary of a real recalculation, in
/// `tests/fixtures/parity/refreshed_entry.json`, which
/// `app/src/lib/review/live.test.ts` translates; the engine's own version
/// stands as `to` in it. Write it again with
/// `TECTORA_WRITE_REFRESHED=1` after changing the summary's wording.
#[test]
fn the_recalculation_summary_is_the_one_the_app_translates() {
    let store = temp_store("refresh-fixture");
    let (id, _) = old_offer_off_by(&store, 2.345);
    let summary = store.refresh_result(&id).unwrap().expect("recalculated");
    assert_eq!(store.activity(&id).last().unwrap().summary, summary);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/parity/refreshed_entry.json");
    let _ = fs::remove_dir_all(&store.dir);
    if std::env::var_os("TECTORA_WRITE_REFRESHED").is_some() {
        let file = serde_json::json!({
            "_comment": "Generated by the core test store::tests::the_recalculation_summary_is_the_one_the_app_translates (TECTORA_WRITE_REFRESHED=1): the change-log summary of a real recalculation of a stored result; app/src/lib/live.test.ts translates it. `to` is the engine version it was written with.",
            "from": "0.0.1",
            "to": crate::snapshot::ENGINE_VERSION,
            "summary": summary,
        });
        fs::write(&path, serde_json::to_string_pretty(&file).unwrap() + "\n").unwrap();
        return;
    }
    let file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let to = file["to"].as_str().unwrap();
    let ours = summary.replace(
        &format!("-> {})", crate::snapshot::ENGINE_VERSION),
        &format!("-> {to})"),
    );
    assert_eq!(
        ours, file["summary"],
        "rewrite with TECTORA_WRITE_REFRESHED=1"
    );
}

/// An offer an older engine stored whose roof area is the same now
/// and whose first line length was 2 m longer (UX-807).
fn old_offer_lines_off(store: &Store) -> (String, Project, String) {
    let (id, mut p) = old_offer_off_by(store, 0.0);
    let s = p.result_snapshot.as_mut().unwrap();
    let code = s.lines_by_code.keys().next().expect("a line").clone();
    *s.lines_by_code.get_mut(&code).unwrap() += 2.0;
    fs::write(store.path(&id).unwrap(), p.to_json().unwrap()).unwrap();
    (id, p, code)
}

/// Audit 2026-11-22, Design A item 1 (ERR-802, UI-802, ARCH-802): the
/// job's stored result is "the engine's recalculation" only while it
/// is the very result the engine's entry wrote, as this library
/// recorded it.
#[test]
fn the_recalculation_is_known_only_while_the_stored_result_is_the_engines() {
    let store = temp_store("recalc-known");
    let (id, p) = old_offer(&store);
    assert_eq!(store.recalculation(&id), None);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let engines = store.load(&id).unwrap();
    let fresh = engines.result_snapshot.clone().unwrap();
    let offer = p.result_snapshot.clone().unwrap();
    let rec = store.recalculation(&id).expect("the engine's result");
    assert_eq!(rec.entry_ts_ms, done.entry_ts_ms);
    assert_eq!(rec.at, store.activity(&id).last().unwrap().ts_ms);
    assert_eq!(rec.taken_ms, fresh.taken_ms);
    assert_eq!(rec.offer_ms, offer.taken_ms);
    assert_eq!(
        (rec.from.as_str(), rec.to.as_str()),
        ("0.0.1", crate::snapshot::ENGINE_VERSION)
    );
    assert_eq!(rec.differences, crate::snapshot::compare(&offer, &fresh));
    // An edit of the design (the app's unlogged save): still the
    // engine's result, at whatever place its entry has in the log.
    let mut edited = engines.clone();
    edited.parts[0].edges[0].pitch_deg = 45.0;
    store.save(Some(id.clone()), &edited).unwrap();
    store
        .save_as(
            Some(id.clone()),
            &{
                let mut q = edited.clone();
                q.notes = "AI".into();
                q
            },
            "claude",
            "Notes",
        )
        .unwrap();
    assert_eq!(
        store.recalculation(&id).map(|r| r.entry_ts_ms),
        Some(done.entry_ts_ms)
    );
    // ERR-802: the user stores a new result (no log entry): no longer.
    let mut stored = store.load(&id).unwrap();
    let mut own = crate::snapshot::take(&stored);
    own.taken_ms = fresh.taken_ms + 5;
    stored.result_snapshot = Some(own);
    store.save(Some(id.clone()), &stored).unwrap();
    assert_eq!(store.recalculation(&id), None);
    // UI-802: an Undo that writes the engine's result back is visible.
    let mut undone = stored.clone();
    undone.result_snapshot = Some(fresh.clone());
    store.save(Some(id.clone()), &undone).unwrap();
    assert_eq!(
        store.recalculation(&id).map(|r| r.entry_ts_ms),
        Some(done.entry_ts_ms)
    );
    // The result card's history rows of the entry stay either way.
    let items = store.activity_items(&id);
    let engine = items.iter().find(|a| a.actor == ENGINE_ACTOR).unwrap();
    assert_eq!(engine.ts_ms, done.entry_ts_ms);
    assert!(engine.refreshed.is_some());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 HUNT-902, Design A: the offer's figures do not
/// depend on the change log. After more logged changes than the log
/// keeps, the engine's entry is trimmed, but the stored result is
/// still known as the recalculation and the offer's figures go back.
#[test]
fn the_offer_figures_outlive_the_trimmed_change_log() {
    let store = temp_store("recalc-trim");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let rec = store.recalculation(&id).expect("recalculated");
    logged_saves(&store, &id, ACTIVITY_KEEP + 10);
    assert!(
        store
            .activity(&id)
            .iter()
            .all(|e| e.ts_ms != done.entry_ts_ms),
        "the engine's entry is trimmed"
    );
    assert_eq!(store.recalculation(&id), Some(rec));
    let back = store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(back.result_snapshot, Some(offer.clone()));
    assert_eq!(store.load(&id).unwrap().result_snapshot, Some(offer));
    assert_eq!(store.recalculation(&id), None);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A: an origin a round-9 build wrote (no offer figures in it)
/// still reads from the change log while the entry is there, and the
/// next logged save copies the figures into it before a trim.
#[test]
fn a_recalculation_recorded_without_the_offer_figures_is_upgraded() {
    let store = temp_store("recalc-r9");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let rec = store.recalculation(&id).expect("recalculated");
    // As round 9 wrote it.
    let path = store.result_origin_path(&id).unwrap();
    let mut all: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let mut stripped = 0;
    for o in &mut all {
        if let Some(r) = o.get_mut("refreshed").and_then(|r| r.as_object_mut()) {
            assert!(r.remove("offer").is_some() && r.remove("result").is_some());
            stripped += 1;
        }
    }
    assert_eq!(stripped, 1);
    fs::write(&path, serde_json::to_string(&all).unwrap()).unwrap();
    assert_eq!(store.recalculation(&id), Some(rec.clone()));
    logged_saves(&store, &id, ACTIVITY_KEEP + 10);
    assert_eq!(store.recalculation(&id), Some(rec));
    let back = store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(back.result_snapshot, Some(offer));
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 TEST-906: a stored result with the recalculation's
/// time but other figures, or another engine, is no recalculation
/// (a hand edit); the history's items say which entry a put-back is.
#[test]
fn a_result_with_the_recalculations_time_but_other_figures_is_none() {
    let store = temp_store("recalc-same-time");
    let (id, _) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let engines = store.load(&id).unwrap();
    assert!(store.recalculation(&id).is_some());
    let mut other = engines.clone();
    other.result_snapshot.as_mut().unwrap().roof_area += 7.0;
    store.save(Some(id.clone()), &other).unwrap();
    assert_eq!(store.recalculation(&id), None);
    let mut other = engines.clone();
    other.result_snapshot.as_mut().unwrap().engine_version = "0.0.2".into();
    store.save(Some(id.clone()), &other).unwrap();
    assert_eq!(store.recalculation(&id), None);
    store.save(Some(id.clone()), &engines).unwrap();
    assert!(store.recalculation(&id).is_some());
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    assert_eq!(
        store.activity_items(&id)[0].restores,
        Some(done.entry_ts_ms)
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 TEST-903: offer figures outside the limits (a
/// damaged or hand-edited record) are not written back into the job.
#[test]
fn restoring_an_offer_result_outside_the_limits_writes_nothing() {
    let store = temp_store("restore-limits");
    let (id, _) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let path = store.result_origin_path(&id).unwrap();
    let mut all: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for o in &mut all {
        if let Some(offer) = o.pointer_mut("/refreshed/offer") {
            offer["roof_area"] = serde_json::json!(2e9);
        }
    }
    fs::write(&path, serde_json::to_string(&all).unwrap()).unwrap();
    let job = fs::read(store.path(&id).unwrap()).unwrap();
    let entries = store.activity(&id).len();
    let e = store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "unreadable", "{e}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), job);
    assert_eq!(store.activity(&id).len(), entries);
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-802: an entry that only says it is the engine's (written into
/// the log by someone else) has no origin record: no recalculation,
/// and nothing to put back.
#[test]
fn an_engine_entry_this_library_did_not_write_is_no_recalculation() {
    let store = temp_store("recalc-forged");
    let mut p = examples::find("gable").unwrap().project();
    p.job.status = crate::model::JobStatus::Offer;
    p.result_snapshot = Some(crate::snapshot::take(&p));
    let id = store.save(None, &p).unwrap();
    let mut before = p.clone();
    let old = before.result_snapshot.as_mut().unwrap();
    old.engine_version = "0.0.1".into();
    old.roof_area = 300.0;
    old.taken_ms -= 1000;
    let entry = ActivityEntry {
        ts_ms: now_ms(),
        actor: ENGINE_ACTOR.into(),
        summary:
            "Stored result recalculated (Tectora 0.0.1 -> 0.9.0): roof area 300.00 -> 129.24 m2"
                .into(),
        changes: Vec::new(),
        before: Some(before),
        after: Some(p.clone()),
        undid_from: None,
        restores: None,
        reason: None,
    };
    fs::create_dir_all(store.activity_dir()).unwrap();
    fs::write(
        store.activity_path(&id).unwrap(),
        serde_json::to_string(&entry).unwrap() + "\n",
    )
    .unwrap();
    assert_eq!(store.recalculation(&id), None);
    let e = store
        .restore_offer_result(&id, entry.ts_ms, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale");
    assert_eq!(store.load(&id).unwrap(), p);
    assert_eq!(store.activity(&id).len(), 1);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Design A item 3 (ERR-801, UX-802): the offer's result is put back
/// by the engine's entry, and nothing else changes: an AI save and a
/// user edit after the recalculation stay, and the AI's review goes on.
#[test]
fn restoring_the_offer_result_changes_the_stored_result_only() {
    let store = temp_store("restore-offer");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    // An AI save after it, then the user's own edit (unlogged).
    let mut q = store.load(&id).unwrap();
    q.notes = "from the AI".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Notes")
        .unwrap();
    let ai_ts = store.activity(&id).last().unwrap().ts_ms;
    q.parts[0].edges[0].overhang += 0.1;
    store.save(Some(id.clone()), &q).unwrap();
    assert_eq!(store.pending_review(&id).unwrap().count, 1);

    // Another entry's time, or an AI's: refused, nothing written.
    let stale = store
        .restore_offer_result(&id, ai_ts, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(stale.code(), "revert_stale");
    assert_eq!(store.load(&id).unwrap(), q);

    let back = store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let mut want = q.clone();
    want.result_snapshot = Some(offer.clone());
    assert_eq!(back, want);
    assert_eq!(store.load(&id).unwrap(), want);
    let log = store.activity(&id);
    let entry = log.last().unwrap();
    assert_eq!(entry.actor, USER_ACTOR);
    assert_eq!(entry.restores, Some(done.entry_ts_ms));
    assert_eq!(entry.undid_from, None);
    assert!(
        entry.summary.starts_with(RESTORED_PREFIX),
        "{}",
        entry.summary
    );
    assert!(!entry.summary.starts_with(REVERTED_PREFIX));
    assert_eq!(
        entry
            .changes
            .iter()
            .map(|c| c.field.as_str())
            .collect::<Vec<_>>(),
        ["result_snapshot"]
    );
    assert_eq!(store.recalculation(&id), None);
    // A second press finds nothing to put back.
    let again = store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap_err();
    assert_eq!(again.code(), "revert_stale");
    assert_eq!(store.activity(&id).len(), log.len());

    // The AI's change still waits for review, and "revert the latest
    // change" undoes it, not the restore (`review_of`,
    // `latest_undone`).
    let pending = store.pending_review(&id).expect("still pending");
    assert_eq!((pending.count, pending.since_ts_ms), (1, ai_ts));
    let e = store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(entry.ts_ms))
        .unwrap_err();
    assert_eq!(e.code(), "revert_stale");
    let reverted = store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(ai_ts))
        .unwrap();
    assert_eq!(reverted.notes, p.notes);
    assert_eq!(reverted.result_snapshot, Some(offer.clone()));
    assert_eq!(reverted.parts, q.parts);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Pending owner decision, as recommended: the offer's figures put
/// back stay for good, whatever engine opens the job later; an AI may
/// put them back (with its reason); and the way back stays open after
/// the job moved on to ordered.
#[test]
fn restored_offer_figures_stay_for_good_also_after_the_job_is_ordered() {
    let store = temp_store("restore-pinned");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let mut q = store.load(&id).unwrap();
    q.job.status = crate::model::JobStatus::Ordered;
    store.save(Some(id.clone()), &q).unwrap();
    assert!(store.recalculation(&id).is_some(), "still offered");
    store
        .restore_offer_result(
            &id,
            done.entry_ts_ms,
            "claude",
            Some("The customer signed these"),
        )
        .unwrap();
    let entry = store.activity(&id).last().unwrap().clone();
    assert_eq!(entry.actor, "claude");
    assert!(
        entry
            .summary
            .ends_with("(reason: The customer signed these)"),
        "{}",
        entry.summary
    );
    // As if a later engine opened the offer: the origin says an older
    // engine checked it, and still nothing is recalculated.
    q = store.load(&id).unwrap();
    q.job.status = crate::model::JobStatus::Offer;
    store.save(Some(id.clone()), &q).unwrap();
    let mut origin = store.result_origin(&id, offer.taken_ms).unwrap();
    assert!(origin.pinned);
    origin.checked = "0.0.1".into();
    store.write_result_origin(&id, &origin).unwrap();
    assert_eq!(store.refresh_entry(&id).unwrap(), None);
    assert_eq!(
        store.load(&id).unwrap().result_snapshot,
        Some(offer.clone())
    );

    // The same after the generic revert of the engine's entry.
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    store
        .revert_to(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let mut origin = store.result_origin(&id, offer.taken_ms).unwrap();
    assert!(origin.pinned);
    origin.checked = "0.0.1".into();
    store.write_result_origin(&id, &origin).unwrap();
    assert_eq!(store.refresh_entry(&id).unwrap(), None);
    let _ = fs::remove_dir_all(&store.dir);
}

/// `refresh_figures` (moved here from the app shell and the preview
/// bridge): the offer's date and engine and each figure old -> new for
/// the engine's entry, nothing for any other entry.
#[test]
fn refresh_figures_are_given_for_the_engines_entry_only() {
    let store = temp_store("refresh-figures");
    let (id, p) = old_offer(&store);
    let offer = p.result_snapshot.clone().unwrap();
    store.refresh_entry(&id).unwrap().expect("recalculated");
    let entry = store.activity(&id).last().unwrap().clone();
    let f = refresh_figures(&entry).expect("the engine's entry");
    assert_eq!(f.offer_ms, offer.taken_ms);
    assert_eq!(
        (f.from.as_str(), f.to.as_str()),
        ("0.0.1", crate::snapshot::ENGINE_VERSION)
    );
    assert_eq!(f.differences.len(), 1);
    assert_eq!(f.differences[0].key, "roof_area");
    assert_eq!(f.differences[0].stored, offer.roof_area);
    for actor in [USER_ACTOR, "claude", RECEIVED_ENGINE_ACTOR, "Tectora"] {
        let mut other = entry.clone();
        other.actor = actor.into();
        assert_eq!(refresh_figures(&other), None, "{actor}");
    }
    let mut created = entry.clone();
    created.before = None;
    assert_eq!(refresh_figures(&created), None);
    let json = serde_json::to_value(&f).unwrap();
    assert_eq!(json["offer_ms"], offer.taken_ms);
    assert_eq!(json["differences"][0]["key"], "roof_area");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ERR-803: opening a job that has nothing to
/// recalculate (a draft, an offer already checked) never takes the
/// job's lock, so it does not wait for another writer.
#[test]
fn a_job_with_nothing_to_recalculate_opens_without_the_lock() {
    let store = temp_store("refresh-nolock");
    let draft = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let (offer, _) = old_offer(&store);
    assert!(store.refresh_entry(&offer).unwrap().is_some());
    for id in [draft, offer] {
        let held = store.lock(&id).unwrap().expect("a lock");
        let (tx, rx) = std::sync::mpsc::channel();
        let (dir, job) = (store.dir.clone(), id.clone());
        std::thread::spawn(move || {
            let s = Store::new(dir).unwrap();
            // Would wait an hour if it took the lock.
            let r = s.refresh_entry_within(&job, std::time::Duration::from_secs(3600));
            let _ = tx.send(r);
        });
        let r = rx
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap_or_else(|_| panic!("{id}: waited for the lock"));
        assert_eq!(r.unwrap(), None);
        drop(held);
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-803: a due recalculation waits for a held lock only so long,
/// then the job opens as it is; the next open recalculates it.
#[test]
fn a_due_recalculation_gives_up_on_a_held_lock_and_the_next_open_does_it() {
    let store = temp_store("refresh-heldlock");
    let (id, p) = old_offer(&store);
    let log = store.activity(&id).len();
    let held = store.lock(&id).unwrap().expect("a lock");
    let started = std::time::Instant::now();
    let r = store
        .refresh_entry_within(&id, std::time::Duration::from_millis(150))
        .unwrap();
    assert_eq!(r, None);
    assert!(started.elapsed() >= std::time::Duration::from_millis(150));
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    assert_eq!(store.activity(&id).len(), log);
    drop(held);
    assert!(store.refresh_entry(&id).unwrap().is_some());
    // The wait the app opens with is a few seconds, not for ever.
    assert!(REFRESH_LOCK_WAIT <= std::time::Duration::from_secs(5));
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 TEST-801: the recalculation on open runs in the
/// work bound (HUNT-703): a roof over it keeps the offer's figures and
/// is not tried again.
#[test]
fn a_recalculation_over_the_work_bound_keeps_the_offer_figures() {
    let store = temp_store("refresh-bound");
    let mut p = examples::find("gable").unwrap().project();
    let mut second = p.parts[0].clone();
    for e in &mut second.edges {
        e.start.x += 3.0;
        e.start.y += 2.0;
    }
    p.parts.push(second);
    let (id, p) = old_offer_of(&store, p, 2.0);
    let taken = p.result_snapshot.as_ref().unwrap().taken_ms;
    let (_, once) = crate::work::bounded_by(u64::MAX, || crate::snapshot::take_checked(&p));
    assert!(once > 1);
    // The entry point's own bound, held to half of what the roof needs.
    let r = crate::work::with_limit(once / 2, || store.refresh_result(&id));
    assert_eq!(r.unwrap(), None);
    assert_eq!(store.load(&id).unwrap().result_snapshot, p.result_snapshot);
    assert!(store.activity(&id).iter().all(|e| e.actor != ENGINE_ACTOR));
    assert_eq!(
        store.result_origin(&id, taken).unwrap().checked,
        crate::snapshot::ENGINE_VERSION
    );
    assert_eq!(store.refresh_result(&id).unwrap(), None);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 TEST-802: a refresh of a job that is not there
/// writes nothing, no lock file either.
#[test]
fn refreshing_a_job_that_is_not_there_writes_nothing() {
    let store = temp_store("refresh-missing");
    assert_eq!(store.refresh_result("no-such-job").unwrap(), None);
    assert_eq!(store.refresh_entry("no-such-job").unwrap(), None);
    assert!(!store.activity_dir().join("no-such-job.lock").exists());
    assert_eq!(store.recalculation("no-such-job"), None);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 UX-807: a recalculation that leaves the roof area
/// and changes line lengths names the line codes, not "roof area a ->
/// a". Its summary and the one of a restore are kept in
/// `tests/fixtures/parity/refreshed_more_entries.json` for
/// `app/src/lib/review/live.test.ts` (write with `TECTORA_WRITE_REFRESHED=1`).
#[test]
fn a_recalculation_of_line_lengths_only_names_the_line_codes() {
    let store = temp_store("refresh-lines");
    let (id, _, code) = old_offer_lines_off(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    assert_eq!(
        done.summary,
        format!(
            "Stored result recalculated (Tectora 0.0.1 -> {}): line lengths {code}",
            crate::snapshot::ENGINE_VERSION
        )
    );
    assert!(!done.summary.contains("roof area"));
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    let restored = store.activity(&id).last().unwrap().summary.clone();
    let _ = fs::remove_dir_all(&store.dir);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/parity/refreshed_more_entries.json");
    if std::env::var_os("TECTORA_WRITE_REFRESHED").is_some() {
        let file = serde_json::json!({
            "_comment": "Generated by the core test store::tests::a_recalculation_of_line_lengths_only_names_the_line_codes (TECTORA_WRITE_REFRESHED=1): the change-log summaries of a real recalculation that changed line lengths only, and of putting the offer's result back; app/src/lib/live.test.ts translates them. `to` is the engine version they were written with.",
            "from": "0.0.1",
            "to": crate::snapshot::ENGINE_VERSION,
            "codes": code,
            "lines_summary": done.summary,
            "restored_summary": restored,
        });
        fs::write(&path, serde_json::to_string_pretty(&file).unwrap() + "\n").unwrap();
        return;
    }
    let file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    // The engine's version moves on with every release: compared with
    // the fixture's own `to` in its place.
    let ours = |s: &str| {
        s.replace(
            crate::snapshot::ENGINE_VERSION,
            file["to"].as_str().unwrap(),
        )
    };
    assert_eq!(
        ours(&done.summary),
        file["lines_summary"],
        "rewrite with TECTORA_WRITE_REFRESHED=1"
    );
    assert_eq!(
        ours(&restored),
        file["restored_summary"],
        "rewrite with TECTORA_WRITE_REFRESHED=1"
    );
}

/// Audit 2026-11-23 ARCH-1002: asking for the recalculation reads the
/// change log only for an origin record without the offer's figures,
/// not for a draft, an offer whose result was never recalculated, or
/// a record that has them.
#[test]
fn the_recalculation_reads_the_change_log_only_when_it_needs_it() {
    let store = temp_store("recalc-noread");
    let p = examples::find("gable").unwrap().project();
    let draft = store.save(None, &p).unwrap();
    logged_saves(&store, &draft, 3);
    let reads = || LOG_READS.with(|n| n.get());
    let before = reads();
    assert_eq!(store.recalculation(&draft), None);
    assert_eq!(reads(), before, "a draft without a stored result");
    let (offer, _) = old_offer(&store);
    let before = reads();
    assert_eq!(store.recalculation(&offer), None);
    assert_eq!(reads(), before, "an offer not recalculated");
    store.refresh_entry(&offer).unwrap().expect("recalculated");
    let before = reads();
    assert!(store.recalculation(&offer).is_some());
    assert_eq!(reads(), before, "a record with the offer's figures");
    // A record of a round-9 build: the figures from the log.
    let mut all = store.result_origins(&offer);
    for o in &mut all {
        if let Some(r) = o.refreshed.as_mut() {
            r.offer = None;
            r.result = None;
        }
    }
    store.write_result_origins(&offer, &all).unwrap();
    let before = reads();
    assert!(store.recalculation(&offer).is_some());
    assert_eq!(reads(), before + 1);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 ARCH-1003: an origin record whose offer figures
/// break the stored-result bounds (a hand-edited `.result.json`) is no
/// recalculation: nothing of it reaches the card or MCP, and a
/// put-back asked for anyway writes nothing, an impossible date of
/// the offer's result too (audit 2026-11-23 HUNT-1102, TEST-1103).
#[test]
fn a_damaged_origin_record_is_no_recalculation() {
    let store = temp_store("recalc-hostile");
    let (id, _) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    assert!(store.recalculation(&id).is_some());
    let good = store.result_origins(&id);
    type Snap = crate::snapshot::ResultSnapshot;
    let damaged = |f: fn(&mut Snap)| {
        let mut all = good.clone();
        for o in &mut all {
            if let Some(r) = o.refreshed.as_mut() {
                let offer = r.offer.as_mut().unwrap();
                f(offer);
                // The record stays consistent, so each damage reaches
                // the bounds check, not the lookup (TEST-1103).
                r.offer_taken_ms = offer.taken_ms;
            }
        }
        store.write_result_origins(&id, &all).unwrap();
    };
    let checks: [fn(&mut Snap); 4] = [
        |o| o.engine_version = format!("0.0.1 \u{202e}RLO\u{7}{}", "x".repeat(600)),
        |o| {
            o.lines_by_code.insert("K".repeat(200), 1.0);
        },
        |o| o.roof_area = f64::INFINITY,
        |o| o.taken_ms = crate::snapshot::MAX_TAKEN_MS + 1,
    ];
    let job = fs::read(store.path(&id).unwrap()).unwrap();
    let entries = store.activity(&id).len();
    for f in checks {
        damaged(f);
        assert_eq!(store.recalculation(&id), None);
        let e = store
            .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
            .unwrap_err();
        assert!(["revert_stale", "unreadable"].contains(&e.code()), "{e}");
        assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), job);
        assert_eq!(store.activity(&id).len(), entries);
    }
    store.write_result_origins(&id, &good).unwrap();
    assert!(store.recalculation(&id).is_some());
    let _ = fs::remove_dir_all(&store.dir);
}
