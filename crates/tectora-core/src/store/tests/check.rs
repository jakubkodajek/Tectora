//! The check session's file under the job's lock (ADR 0011): one winner
//! of two starts, the gate per actor and job, finding a handle, and the
//! user's Accept and Revert all. The file's reading and the trash, copy
//! and bundle behaviour are in `tests/check_file.rs`.

use super::*;
use crate::checksession::{self, CheckEnd, CheckFile, Cycle};

const CHECKER: &str = "Claude (check)";

fn job(store: &Store) -> String {
    store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap()
}

#[test]
fn of_two_starts_at_once_exactly_one_opens_a_check() {
    let store = temp_store("check-race");
    let id = job(&store);
    let dir = store.dir.clone();
    let runs: Vec<_> = (0..2)
        .map(|n| {
            let (dir, id) = (dir.clone(), id.clone());
            std::thread::spawn(move || {
                // A store of its own, as a second process would have.
                let s = Store::new(dir).unwrap();
                s.start_check(&id, &format!("Client{n} (check)"), "Checking")
                    .map(|c| c.check.check_id)
                    .map_err(|e| e.code)
            })
        })
        .collect();
    let results: Vec<_> = within(60, "two starts", move || {
        runs.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let won: Vec<_> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(won.len(), 1, "{results:?}");
    assert!(results.contains(&Err("check_open")), "{results:?}");
    let file = store.read_check(&id).file().unwrap();
    assert_eq!(&file.open.unwrap().check_id, won[0]);
    assert_eq!(file.next_check, 2);
}

#[test]
fn an_open_check_gates_ai_writers_of_its_job_only() {
    let store = temp_store("check-gate");
    let id = job(&store);
    let other = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    for actor in ["Claude", "Codex", CHECKER] {
        assert!(
            matches!(
                store.check_gate(&id, actor),
                Err(StoreError::CheckOpen { .. })
            ),
            "{actor}"
        );
    }
    for actor in RESERVED_ACTORS {
        assert!(store.check_gate(&id, actor).is_ok(), "{actor}");
    }
    assert!(store.check_gate(&other, "Claude").is_ok());
    assert!(
        store.check_gate("../x", "Claude").is_ok(),
        "no path from input"
    );
}

#[test]
fn an_expired_check_is_closed_by_the_gate_and_frees_the_job() {
    let store = temp_store("check-expire");
    let id = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let mut file = store.read_check(&id).file().unwrap();
    let o = file.open.as_mut().unwrap();
    o.started_ms -= checksession::CHECK_IDLE_MS + 1;
    o.last_call_ms = o.started_ms;
    store.write_check(&id, &file).unwrap();
    within(30, "gate of an expired check", {
        let store = Store::new(store.dir.clone()).unwrap();
        let id = id.clone();
        move || store.check_gate(&id, "Claude").unwrap()
    });
    let file = store.read_check(&id).file().unwrap();
    assert!(file.open.is_none());
    assert_eq!(file.checks.last().unwrap().end, CheckEnd::Expired);
}

#[test]
fn a_handle_is_found_open_or_closed_and_never_from_a_hostile_one() {
    let store = temp_store("check-find");
    let id = job(&store);
    let other = job(&store);
    let c = store
        .start_check(&id, CHECKER, "Checking")
        .unwrap()
        .check
        .check_id;
    assert_eq!(store.find_check(&c).as_deref(), Some(id.as_str()));
    store.cancel_check(&id, "Claude", "Ended").unwrap();
    assert_eq!(store.find_check(&c).as_deref(), Some(id.as_str()));
    let d = store
        .start_check(&other, CHECKER, "Checking")
        .unwrap()
        .check
        .check_id;
    assert_eq!(store.find_check(&d).as_deref(), Some(other.as_str()));
    for bad in ["", "c1-0000000", "../../etc", &"c".repeat(5000)] {
        assert_eq!(store.find_check(bad), None, "{bad:.20}");
    }
    let e = store
        .report_finding("c9-12345678", sample_finding())
        .unwrap_err();
    assert_eq!(e.code, "check_unknown");
}

fn sample_finding() -> checksession::NewFinding {
    checksession::NewFinding {
        severity: checksession::Severity::Error,
        checklist: checksession::ChecklistItem::Overhang,
        summary: "The overhang differs.".into(),
        detail: String::new(),
        about: None,
        target: checksession::FindingTarget::default(),
        drawing: None,
        expected: None,
        actual: None,
        unit: None,
    }
}

#[test]
fn a_start_on_a_missing_job_or_a_bad_id_writes_no_file() {
    let store = temp_store("check-missing");
    assert_eq!(
        store
            .start_check("missing-job", CHECKER, "Checking")
            .unwrap_err()
            .code,
        "not_found"
    );
    assert!(store.start_check("../x", CHECKER, "Checking").is_err());
    let checks = fs::read_dir(store.activity_dir())
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".check.json"))
                .count()
        })
        .unwrap_or(0);
    assert_eq!(checks, 0);
}

#[test]
fn accept_without_a_check_file_creates_none() {
    let store = temp_store("check-accept-none");
    let id = job(&store);
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert!(!store.check_path(&id).unwrap().exists());
}

#[test]
fn accept_hands_a_used_cycle_back_to_the_ai() {
    let store = temp_store("check-accept");
    let id = job(&store);
    let file = CheckFile {
        cycle: Cycle {
            checks_finished: 3,
            handed_over: true,
            ..Cycle::default()
        },
        ..CheckFile::default()
    };
    store.write_check(&id, &file).unwrap();
    assert!(matches!(
        store.check_gate(&id, "Claude"),
        Err(StoreError::FixRoundsUsed(_))
    ));
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert!(store.check_gate(&id, "Claude").is_ok());
    let file = store.read_check(&id).file().unwrap();
    assert_eq!(file.cycle.checks_finished, 0);
}

#[test]
fn revert_all_cancels_the_open_check_as_the_user() {
    let store = temp_store("check-revert");
    let id = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    {
        let _lock = store.lock(&id).unwrap();
        store.check_on_revert_all(&id).unwrap();
    }
    let file = store.read_check(&id).file().unwrap();
    assert!(file.open.is_none());
    let last = file.checks.last().unwrap();
    assert_eq!(last.end, CheckEnd::Cancelled);
    assert_eq!(last.ended_by.as_deref(), Some("user"));
    assert!(store.check_gate(&id, "Claude").is_ok());
}

#[cfg(unix)]
#[test]
fn a_check_file_that_is_a_link_is_never_written_through() {
    let store = temp_store("check-link");
    let id = job(&store);
    let elsewhere = store.dir.join("elsewhere.json");
    fs::write(&elsewhere, b"keep").unwrap();
    fs::create_dir_all(store.activity_dir()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, store.check_path(&id).unwrap()).unwrap();
    store.start_check(&id, CHECKER, "Checking").unwrap();
    assert_eq!(fs::read(&elsewhere).unwrap(), b"keep");
}

// ------------------------------------------------ fix round 1 (fix-r1.md)

/// A check file of a cycle whose fix rounds are used.
fn handed_over(store: &Store, id: &str) {
    let file = CheckFile {
        cycle: Cycle {
            checks_finished: 3,
            handed_over: true,
            ..Cycle::default()
        },
        ..CheckFile::default()
    };
    store.write_check(id, &file).unwrap();
}

/// Resets the failure switches of this thread when dropped.
struct Faults;
impl Drop for Faults {
    fn drop(&mut self) {
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        FAIL_CHECK_READ.with(|f| f.set(false));
        FAIL_CHECK_LIST.with(|f| f.set(false));
    }
}

/// F6 (ERR-003), contract of fix-r2 G2: the user's Accept over a check
/// file that cannot be written is done and says so in the live status;
/// the job stays handed over, so pressing Accept again ends it.
#[test]
fn accept_with_an_unwritable_check_file_succeeds_and_says_so() {
    let store = temp_store("check-accept-fails");
    let id = job(&store);
    handed_over(&store, &id);
    let before = store.reviewed_at(&id);
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert!(says_check_not_reset(&store, &id));
    assert!(store.reviewed_at(&id) > before, "the review mark (G2)");
    assert!(matches!(
        store.check_gate(&id, "Claude"),
        Err(StoreError::FixRoundsUsed(_))
    ));
    FAIL_CHECK_WRITE.with(|f| f.set(false));
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert!(store.check_gate(&id, "Claude").is_ok());
}

/// F6: the user's Revert all reports a check file it could not write.
#[test]
fn revert_all_with_an_unwritable_check_file_says_so() {
    let store = temp_store("check-revert-fails");
    let id = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    let _lock = store.lock(&id).unwrap();
    assert_eq!(
        store.check_on_revert_all(&id).unwrap_err().code(),
        "disk_full"
    );
    assert!(store.read_check(&id).file().unwrap().open.is_some());
}

/// F6: a check file the system cannot read is no check for the gate, but
/// never one a check tool or the user's Accept may overwrite: `io`.
#[test]
fn a_check_file_that_cannot_be_read_is_never_overwritten() {
    let store = temp_store("check-unreadable");
    let id = job(&store);
    handed_over(&store, &id);
    let path = store.check_path(&id).unwrap();
    let bytes = fs::read(&path).unwrap();
    let _faults = Faults;
    FAIL_CHECK_READ.with(|f| f.set(true));
    assert!(matches!(
        store.read_check(&id),
        checksession::CheckRead::Unreadable(_)
    ));
    assert_eq!(
        store
            .start_check(&id, CHECKER, "Checking")
            .unwrap_err()
            .code,
        "io"
    );
    assert_eq!(
        store.cancel_check(&id, "Claude", "x").unwrap_err().code,
        "io"
    );
    // G2: the user's Accept is never refused; G3: no AI write passes.
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert_eq!(store.check_gate(&id, "Claude").unwrap_err().code(), "io");
    assert_eq!(store.check_status(&id).unwrap().file, "unreadable");
    assert_eq!(fs::read(&path).unwrap(), bytes, "left as it was");
}

/// F6: a library folder that cannot be listed is `io` for a check handle,
/// not an unknown handle.
#[test]
fn a_handle_looked_up_in_a_folder_that_cannot_be_listed_is_io() {
    let store = temp_store("check-list-fails");
    let id = job(&store);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    let _faults = Faults;
    FAIL_CHECK_LIST.with(|f| f.set(true));
    let e = store.touch_check(&c.check.check_id).unwrap_err();
    assert_eq!(e.code, "io", "{e}");
}

/// F5 (ERR-002): handed over with nothing pending, the user's own save in
/// the app takes the job over and AI writes are allowed again; a check
/// file that cannot be written still saves the job (fix-r2 G1) and the
/// next save ends the hand-over.
#[test]
fn the_users_save_of_a_handed_over_job_reopens_ai_writes() {
    let store = temp_store("check-user-edit");
    let id = job(&store);
    handed_over(&store, &id);
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        assert!(matches!(
            store.save_checked(&id, &next, &base).unwrap(),
            CheckedSave::Saved { .. }
        ));
        assert_eq!(store.load(&id).unwrap(), next, "saved (G1)");
        assert!(store.read_check(&id).file().unwrap().cycle.handed_over);
    }
    let base = next.clone();
    next.parts[0].edges[0].overhang += 0.1;
    assert!(matches!(
        store.save_checked(&id, &next, &base).unwrap(),
        CheckedSave::Saved { .. }
    ));
    assert!(store.check_gate(&id, "Claude").is_ok());
    let file = store.read_check(&id).file().unwrap();
    assert!(!file.cycle.handed_over);
    assert_eq!(
        file.events.last().unwrap().kind,
        checksession::EventKind::UserEdited
    );
}

/// F2 (ARCH-003, BUG-003, BUG-007): the store refuses an AI's attach,
/// remove and restore of a drawing of a job under check under the job's
/// lock; the user's go through.
#[test]
fn an_ai_cannot_change_the_drawings_of_a_job_under_check() {
    let store = temp_store("check-files");
    let id = job(&store);
    let src = store.dir.join("plan.pdf");
    fs::write(&src, b"%PDF-1.4 plan").unwrap();
    store.attach_file_as(&id, &src, "Claude").unwrap();
    let removed = store
        .remove_attachment(&id, "plan.pdf", "Claude", "not needed")
        .unwrap();
    store.start_check(&id, CHECKER, "Checking").unwrap();
    assert_eq!(
        store.attach_file_as(&id, &src, "Claude").unwrap_err().code,
        "check_open"
    );
    assert_eq!(
        store
            .restore_as(&removed.entry, "Claude")
            .unwrap_err()
            .code(),
        "check_open"
    );
    assert!(store.attachments(&id).is_empty());
    assert_eq!(
        store.trash_file_job(&removed.entry).as_deref(),
        Some(id.as_str())
    );
    // The user is never gated.
    store.attach_file(&id, &src).unwrap();
    assert_eq!(
        store
            .remove_attachment(&id, "plan.pdf", "Claude", "x")
            .unwrap_err()
            .code,
        "check_open"
    );
    store
        .remove_attachment(&id, "plan.pdf", USER_ACTOR, "x")
        .unwrap();
    store.restore(&removed.entry).unwrap();
    assert_eq!(store.attachments(&id).len(), 1);
}

// ------------------------------------------------ fix round 2 (fix-r2.md)

/// Whether the live status says the check state could not be updated for
/// job `id` (the notice the app shows, G1/G2).
fn says_check_not_reset(store: &Store, id: &str) -> bool {
    store.live().is_some_and(|l| {
        l.kind.as_deref() == Some("check_not_reset") && l.project_id.as_deref() == Some(id)
    })
}

/// G1 (ARCH-001): the user's save of a handed-over job succeeds when the
/// check file cannot be written, through both saves; the job stays
/// handed over (no AI is freer than before) and the app is told.
#[test]
fn the_users_save_succeeds_when_the_check_file_cannot_be_written() {
    let store = temp_store("check-r2-save");
    let id = job(&store);
    handed_over(&store, &id);
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    assert!(matches!(
        store.save_checked(&id, &next, &base).unwrap(),
        CheckedSave::Saved { .. }
    ));
    assert_eq!(store.load(&id).unwrap(), next, "the job is saved");
    assert!(says_check_not_reset(&store, &id));
    let mut third = next.clone();
    third.parts[0].edges[0].overhang += 0.1;
    store.save(Some(id.clone()), &third).unwrap();
    assert_eq!(store.load(&id).unwrap(), third, "the unlogged save too");
    assert!(matches!(
        store.check_gate(&id, "Claude"),
        Err(StoreError::FixRoundsUsed(_))
    ));
}

/// G1 (to check, ARCH r2): a save refused as a newer Tectora's file does
/// not end the hand-over.
#[test]
fn a_save_refused_newer_format_leaves_the_hand_over() {
    let store = temp_store("check-r2-newer");
    let id = job(&store);
    handed_over(&store, &id);
    let p = store.load(&id).unwrap();
    fs::write(
        store.path(&id).unwrap(),
        r#"{"schema_version": 999, "name": "x"}"#,
    )
    .unwrap();
    assert_eq!(
        store.save(Some(id.clone()), &p).unwrap_err().code(),
        "newer_format"
    );
    assert!(store.read_check(&id).file().unwrap().cycle.handed_over);
}

/// An AI's change of job `id` (a review is open), and where it starts.
fn ai_change(store: &Store, id: &str) -> u64 {
    let mut p = store.load(id).unwrap();
    p.parts[0].edges[0].pitch_deg += 5.0;
    store
        .save_as(Some(id.to_string()), &p, "Claude", "AI change")
        .unwrap();
    store.pending_review(id).unwrap().since_ts_ms
}

/// G2 (ARCH-002, ARCH-003): Accept and Revert all do what the user asked
/// when the check file cannot be written, and answer success; the check
/// keeps the job closed to AI, and the app is told.
#[test]
fn accept_and_revert_all_succeed_when_the_check_file_cannot_be_written() {
    let store = temp_store("check-r2-acts");
    let id = job(&store);
    let before = store.load(&id).unwrap();
    let since = ai_change(&store, &id);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    store
        .revert_review(&id, since, USER_ACTOR, None)
        .expect("Revert all answers success");
    assert_eq!(store.load(&id).unwrap(), before, "reverted");
    assert!(says_check_not_reset(&store, &id));
    assert!(matches!(
        store.check_gate(&id, "Claude"),
        Err(StoreError::CheckOpen { .. })
    ));
    FAIL_CHECK_WRITE.with(|f| f.set(false));
    let other = job(&store);
    ai_change(&store, &other);
    handed_over(&store, &other);
    let mark = store.reviewed_at(&other);
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    let ts = now_ms();
    store
        .mark_reviewed(&other, ts)
        .expect("Accept answers success");
    assert!(store.reviewed_at(&other) > mark, "accepted");
    assert!(store.pending_review(&other).is_none());
    assert!(says_check_not_reset(&store, &other));
    assert!(matches!(
        store.check_gate(&other, "Claude"),
        Err(StoreError::FixRoundsUsed(_))
    ));
}

/// G2 + G3 (BUG-104, BUG-105): a check file the system cannot read never
/// refuses the user's Accept or Revert all, and refuses every AI write
/// (`io`) instead of letting it through; Tectora and the user stay free.
#[test]
fn an_unreadable_check_file_blocks_ai_and_never_the_user() {
    let store = temp_store("check-r2-unreadable");
    let id = job(&store);
    let before = store.load(&id).unwrap();
    let since = ai_change(&store, &id);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    let path = store.check_path(&id).unwrap();
    let bytes = fs::read(&path).unwrap();
    let _faults = Faults;
    FAIL_CHECK_READ.with(|f| f.set(true));
    assert_eq!(store.check_gate(&id, "Claude").unwrap_err().code(), "io");
    let mut p = store.load(&id).unwrap();
    p.parts[0].edges[0].overhang += 0.1;
    assert_eq!(
        store
            .save_as(Some(id.clone()), &p, "Claude", "AI write")
            .unwrap_err()
            .code(),
        "io",
        "the store's own gate"
    );
    for actor in RESERVED_ACTORS {
        assert!(store.check_gate(&id, actor).is_ok(), "{actor}");
    }
    assert_eq!(
        store.touch_check(&c.check.check_id).unwrap_err().code,
        "io",
        "a handle of an unreadable file is io, not unknown"
    );
    store
        .revert_review(&id, since, USER_ACTOR, None)
        .expect("Revert all");
    assert_eq!(store.load(&id).unwrap(), before);
    assert!(says_check_not_reset(&store, &id));
    store.mark_reviewed(&id, now_ms()).expect("Accept");
    assert_eq!(fs::read(&path).unwrap(), bytes, "left as it was");
}

/// Answers of a finish of the gable example without evidence: every item
/// ok with a note, nothing counted, `findings` answered finding, every
/// earlier finding answered `resolved`.
fn gable_answers(
    store: &Store,
    id: &str,
    findings: &[checksession::ChecklistItem],
    resolved: bool,
) -> checksession::FinishInput {
    use checksession::*;
    let earlier: Vec<u32> = store
        .read_check(id)
        .file()
        .unwrap()
        .earlier_findings()
        .iter()
        .map(|f| f.id)
        .collect();
    FinishInput {
        summary: "Checked".into(),
        checklist: CHECKLIST
            .iter()
            .map(|&item| ChecklistAnswer {
                item,
                result: if findings.contains(&item) {
                    AnswerResult::Finding
                } else {
                    AnswerResult::Ok
                },
                note: "looked at".into(),
                sheet: None,
                dimensions: Vec::new(),
                counted: (item == ChecklistItem::Counts).then_some(Counted {
                    dormers: 0,
                    windows: 0,
                    chimneys: 0,
                }),
            })
            .collect(),
        readings: Vec::new(),
        rechecked: earlier
            .into_iter()
            .map(|finding| RecheckAnswer {
                finding,
                resolved,
                note: "looked again".into(),
            })
            .collect(),
    }
}

/// G7 (BUG-107): a drawing replaced since a finding counts as a change of
/// the job: the finding may be resolved; with the drawings as they were
/// it may not (`finding_unchanged`).
#[test]
fn a_drawing_replaced_since_a_finding_lets_it_be_resolved() {
    use checksession::ChecklistItem::RoofForm;
    let store = temp_store("check-r2-files");
    // With a roof plan and a reading, so it can pass (fix-m1 BUG-4).
    let id = evidenced_job(&store);
    let src = store.dir.join("plan.pdf");
    fs::write(&src, b"%PDF-1.4 the plan of another house").unwrap();
    store.attach_file(&id, &src).unwrap();
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    let mut nf = sample_finding();
    nf.checklist = RoofForm;
    store.report_finding(&c.check.check_id, nf).unwrap();
    let a = evidenced_answers(&store, &id, &[RoofForm], false);
    store.finish_check(&c.check.check_id, a).unwrap();
    let c = store.start_check(&id, CHECKER, "Checking again").unwrap();
    let a = evidenced_answers(&store, &id, &[], true);
    assert_eq!(
        store
            .finish_check(&c.check.check_id, a.clone())
            .unwrap_err()
            .code,
        "finding_unchanged"
    );
    store
        .remove_attachment(&id, "plan.pdf", USER_ACTOR, "wrong house")
        .unwrap();
    fs::write(&src, b"%PDF-1.4 the right house").unwrap();
    store.attach_file(&id, &src).unwrap();
    let out = store.finish_check(&c.check.check_id, a).unwrap();
    assert_eq!(out.outcome.result, "passed");
}

// ------------------------------------------------ fix round 3 (fix-r3.md)

/// H4 (ARCH-005): an unknown handle answers `check_unknown`, not `io` of
/// another job, unless it could belong to the one check file that cannot
/// be read; with several such files the answer names them.
#[test]
fn an_unknown_handle_is_check_unknown_beside_an_unreadable_check_file() {
    let store = temp_store("check-r3-unknown");
    let id = job(&store);
    let other = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let _faults = Faults;
    FAIL_CHECK_READ.with(|f| f.set(true));
    // Not a handle Tectora gives out: it belongs to no job.
    for bad in ["bogus", "c9-1234567", "c9-1234567g", "x9-12345678"] {
        let e = store.report_finding(bad, sample_finding()).unwrap_err();
        assert_eq!(e.code, "check_unknown", "{bad}: {e}");
    }
    // One unreadable file: the handle may be its check.
    let e = store
        .report_finding("c9-12345678", sample_finding())
        .unwrap_err();
    assert_eq!(e.code, "io", "{e}");
    assert!(e.detail.contains(&id), "{e}");
    // Two: which one cannot be told, so unknown, naming both.
    FAIL_CHECK_READ.with(|f| f.set(false));
    store.start_check(&other, CHECKER, "Checking").unwrap();
    FAIL_CHECK_READ.with(|f| f.set(true));
    let e = store
        .report_finding("c9-12345678", sample_finding())
        .unwrap_err();
    assert_eq!(e.code, "check_unknown", "{e}");
    assert!(e.detail.contains(&id) && e.detail.contains(&other), "{e}");
}

/// H5 (ARCH-004): an Accept whose check reset failed in the fix state
/// (not handed over) is applied at the user's next save: the review mark
/// shows it; and the live line says the act went through, never that
/// nothing was saved.
#[test]
fn a_lost_accept_reset_is_applied_at_the_users_next_save() {
    let store = temp_store("check-r3-retry");
    let id = job(&store);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap();
    let a = gable_answers(&store, &id, &[checksession::ChecklistItem::Overhang], false);
    let out = store.finish_check(&c.check.check_id, a).unwrap();
    assert_eq!(out.outcome.result, "findings");
    ai_change(&store, &id);
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store.mark_reviewed(&id, now_ms()).expect("Accept");
        let live = store.live().unwrap();
        assert_eq!(live.kind.as_deref(), Some("check_not_reset"));
        assert!(
            !live.message.contains("nothing was saved"),
            "{}",
            live.message
        );
        assert!(live.message.contains("accepted"), "{}", live.message);
    }
    let file = store.read_check(&id).file().unwrap();
    assert_eq!(file.open_findings().count(), 1, "the reset was lost");
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    store.save_checked(&id, &next, &base).unwrap();
    let file = store.read_check(&id).file().unwrap();
    assert_eq!(file.open_findings().count(), 0, "applied at the save");
    assert_eq!(file.cycle.checks_finished, 0);
    // Once applied, a later save changes nothing.
    let events = file.events.len();
    let base = next.clone();
    next.parts[0].edges[0].overhang += 0.1;
    store.save_checked(&id, &next, &base).unwrap();
    assert_eq!(store.read_check(&id).file().unwrap().events.len(), events);
}

// ------------------------------------------------ fix round b1 (fix-b1.md)

/// K9 (BUG-206): a confirmation past the file's limit of confirmations is
/// refused with a code, never dropped silently with the oldest one; the
/// confirmations of readings the job no longer has make room first.
#[test]
fn a_confirmation_past_the_limit_is_refused_never_dropped() {
    use crate::model::{Evidence, MAX_READINGS, Reading, ReadingKind};
    let store = temp_store("check-b1-unsure-limit");
    let id = job(&store);
    let reading = |n: u32| Reading {
        id: n,
        kind: ReadingKind::EaveHeight,
        value: 3.0,
        text: "3,00".into(),
        sheet: None,
        at_sheet_mm: None,
        part: Some(0),
        wall: Some(0),
        pitch_deg: None,
        unsure: true,
        note: "n".into(),
    };
    let n = MAX_READINGS as u32 + 1;
    // A job from elsewhere with more unsure readings than the file keeps
    // confirmations (written as is, as another tool would).
    let mut p = store.load(&id).unwrap();
    p.evidence = Some(Evidence {
        sheets: Vec::new(),
        readings: (1..=n).map(reading).collect(),
        next_reading_id: n + 1,
    });
    fs::write(
        store.dir.join(format!("{id}.tectora")),
        serde_json::to_vec(&p).unwrap(),
    )
    .unwrap();
    // Every reading but the last confirmed already.
    let file = CheckFile {
        unsure_confirmed: (1..n)
            .map(|i| checksession::UnsureConfirmed::of(&reading(i), now_ms()))
            .collect(),
        ..CheckFile::default()
    };
    store.write_check(&id, &file).unwrap();
    let e = store.confirm_unsure(&id, n, true).unwrap_err();
    assert_eq!(e.code, "unsure_limit", "{e}");
    let st = store.check_status(&id).unwrap();
    assert_eq!(
        st.unsure.iter().filter(|u| u.confirmed).count(),
        MAX_READINGS,
        "nothing dropped"
    );
    // A confirmation of a reading the job no longer has makes room.
    let mut q = p.clone();
    q.evidence.as_mut().unwrap().readings.remove(0);
    fs::write(
        store.dir.join(format!("{id}.tectora")),
        serde_json::to_vec(&q).unwrap(),
    )
    .unwrap();
    let st = store.confirm_unsure(&id, n, true).unwrap();
    assert!(st.unsure.iter().all(|u| u.confirmed));
}

// ------------------------------------------- merge review (fix-m1.md)

/// Ages job `id`'s open check past its idle window.
fn age_open_check(store: &Store, id: &str) {
    let mut file = store.read_check(id).file().unwrap();
    let o = file.open.as_mut().unwrap();
    o.started_ms -= checksession::CHECK_IDLE_MS + 1;
    o.last_call_ms = o.started_ms;
    store.write_check(id, &file).unwrap();
}

/// BUG-1: an expired check whose file cannot be replaced frees the job
/// all the same: the gate answers on the expired state, the checker's
/// call is told the check expired, and the user's End check succeeds.
#[test]
fn an_expired_check_frees_the_job_when_its_file_cannot_be_written() {
    let store = temp_store("m1-expired-unwritable");
    let id = job(&store);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    age_open_check(&store, &id);
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    store
        .check_gate(&id, "Claude")
        .expect("the gate answers on the expired check");
    let mut p = store.load(&id).unwrap();
    p.parts[0].edges[0].pitch_deg += 1.0;
    store
        .save_as(Some(id.clone()), &p, "Claude", "AI change")
        .expect("an AI write under the lock");
    let e = store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap_err();
    assert_eq!(e.code, "check_closed", "{e}");
    let st = store.end_check(&id).expect("the user's End check");
    assert_eq!(st.state, "none");
    assert_eq!(st.last_check.unwrap().end, CheckEnd::Expired);
}

/// BUG-1: the user's End check of an open check whose file cannot be
/// written succeeds for the user: the act is kept in the lasting notice
/// (`ended`) and the live status, honoured at once (no AI is held by a
/// check the user ended) and written once the file can be.
#[test]
fn end_check_succeeds_when_the_check_file_cannot_be_written() {
    let store = temp_store("m1-end-unwritable");
    let id = job(&store);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    let st = store.end_check(&id).expect("the user's End check");
    assert_ne!(st.state, "open", "the check is over for the user");
    assert_eq!(st.notice.as_ref().map(|n| n.act.as_str()), Some("ended"));
    assert!(says_check_not_reset(&store, &id));
    store
        .check_gate(&id, "Claude")
        .expect("no AI is held by the check the user ended");
    let e = store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap_err();
    assert_eq!(e.code, "check_closed", "{e}");
    FAIL_CHECK_WRITE.with(|f| f.set(false));
    let st = store.end_check(&id).expect("the repair from the panel");
    assert!(st.notice.is_none());
    let file = store.read_check(&id).file().unwrap();
    assert!(file.open.is_none());
    let last = file.checks.last().unwrap();
    assert_eq!(last.end, CheckEnd::Cancelled);
    assert_eq!(last.ended_by.as_deref(), Some(USER_ACTOR));
}

/// BUG-1: any other check-file write that fails answers with a code and
/// names the file.
#[test]
fn a_check_write_that_fails_has_a_code_and_names_the_file() {
    let store = temp_store("m1-write-named");
    let id = job(&store);
    let _faults = Faults;
    FAIL_CHECK_WRITE.with(|f| f.set(true));
    let e = store.start_check(&id, CHECKER, "Checking").unwrap_err();
    assert_eq!(e.code, "disk_full", "{e}");
    assert!(
        e.detail.contains(&format!(".activity/{id}.check.json")),
        "{e}"
    );
}

/// The gable example with a roof plan at 1:100 and one reading (the
/// overhang of wall 0), so a check of it can pass.
fn evidenced_job(store: &Store) -> String {
    use crate::model::{Evidence, EvidenceSheet, Reading, ReadingKind, SheetRole};
    let mut p = examples::find("gable").unwrap().project();
    p.evidence = Some(Evidence {
        sheets: vec![EvidenceSheet {
            file: "plan.pdf".into(),
            page: 0,
            role: SheetRole::RoofPlan,
            title: "Roof plan".into(),
            scale: Some(100.0),
            origin_sheet_mm: None,
        }],
        readings: vec![Reading {
            id: 1,
            kind: ReadingKind::Overhang,
            value: 0.5,
            text: "0,50".into(),
            sheet: Some(0),
            at_sheet_mm: None,
            part: Some(0),
            wall: Some(0),
            pitch_deg: None,
            unsure: false,
            note: String::new(),
        }],
        next_reading_id: 2,
    });
    store.save(None, &p).unwrap()
}

/// [`gable_answers`] for [`evidenced_job`]: the scale measured from two
/// dimensions at 1:100, the reading re-read as it is.
fn evidenced_answers(
    store: &Store,
    id: &str,
    findings: &[checksession::ChecklistItem],
    resolved: bool,
) -> checksession::FinishInput {
    use checksession::*;
    let mut a = gable_answers(store, id, findings, resolved);
    for x in &mut a.checklist {
        if x.item == ChecklistItem::Scale {
            x.dimensions = vec![
                Dimension {
                    written_m: 10.0,
                    sheet_mm: 100.0,
                },
                Dimension {
                    written_m: 6.0,
                    sheet_mm: 60.0,
                },
            ];
        }
    }
    a.readings = vec![Reread {
        id: 1,
        value: Some(0.5),
        text: "0,50".into(),
        cannot_read: false,
        note: String::new(),
    }];
    a
}

/// A check of job `id` that passes.
fn passing_check(store: &Store, id: &str) {
    let c = store.start_check(id, CHECKER, "Checking").unwrap();
    let out = store
        .finish_check(&c.check.check_id, evidenced_answers(store, id, &[], true))
        .unwrap();
    assert_eq!(out.outcome.result, "passed", "{:?}", out.outcome);
    assert_eq!(store.check_status(id).unwrap().state, "passed");
}

/// BUG-2: a pass never outlives a change of the job: after the builder
/// changes the roof, or a drawing is replaced, the state is `none` with
/// `next: check_again` and `design_changed`, in `get_check` and in the
/// short state of `get_review`.
#[test]
fn a_pass_does_not_stay_after_the_job_changed() {
    let store = temp_store("m1-stale-pass");
    let id = evidenced_job(&store);
    passing_check(&store, &id);
    let mut p = store.load(&id).unwrap();
    p.parts[0].edges[0].pitch_deg += 5.0;
    store
        .save_as(Some(id.clone()), &p, "Claude", "AI change")
        .unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
    assert!(st.design_changed);
    assert_eq!(store.check_summary(&id).state, "none");

    // A drawing replaced after a pass.
    let other = evidenced_job(&store);
    passing_check(&store, &other);
    let src = store.dir.join("plan.pdf");
    fs::write(&src, b"%PDF-1.4 the plan").unwrap();
    store.attach_file(&other, &src).unwrap();
    let st = store.check_status(&other).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
    assert!(st.design_changed);
}

/// BUG-3: another client may not cancel a check that is working: refused
/// `check_open` (wait or ask the user) until the check had no call for
/// [`checksession::CANCEL_BY_OTHER_IDLE_MS`]; the check's own client may
/// cancel at once.
#[test]
fn another_client_cancels_a_check_only_once_it_idles() {
    let store = temp_store("m1-cancel-other");
    let id = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let e = store.cancel_check(&id, "Codex", "Not needed").unwrap_err();
    assert_eq!(e.code, "check_open", "{e}");
    assert!(e.detail.contains("ask the user"), "{e}");
    assert!(store.read_check(&id).file().unwrap().open.is_some());
    store
        .cancel_check(&id, "Claude", "Abandoned")
        .expect("the check's own client");
    // Idle for the window (and not expired): another client may.
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let mut file = store.read_check(&id).file().unwrap();
    let o = file.open.as_mut().unwrap();
    o.last_call_ms -= checksession::CANCEL_BY_OTHER_IDLE_MS + 1;
    o.started_ms = o.last_call_ms;
    store.write_check(&id, &file).unwrap();
    store
        .cancel_check(&id, "Codex", "Abandoned")
        .expect("after the idle window");
    assert_eq!(
        store
            .read_check(&id)
            .file()
            .unwrap()
            .checks
            .last()
            .unwrap()
            .end,
        CheckEnd::Cancelled
    );
}

/// BUG-3: a pass is not shown while a later check that was cancelled or
/// expired had found an error or a warning.
#[test]
fn a_pass_is_not_shown_after_a_later_check_ended_with_errors() {
    let store = temp_store("m1-pass-after-cancel");
    let id = evidenced_job(&store);
    passing_check(&store, &id);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap();
    store.cancel_check(&id, "Claude", "Ended").unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
    // The same with an expired check.
    let other = evidenced_job(&store);
    passing_check(&store, &other);
    let c = store.start_check(&other, CHECKER, "Checking").unwrap();
    let mut nf = sample_finding();
    nf.severity = checksession::Severity::Warning;
    store.report_finding(&c.check.check_id, nf).unwrap();
    age_open_check(&store, &other);
    let st = store.check_status(&other).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
}

/// BUG-4: a job with no roof plan and no readings cannot pass: `scale`
/// and `readings` answered ok count as not checked, the check ends
/// `incomplete` and says why (for the AI in `next`, for the app in the
/// record's `missing_evidence`).
#[test]
fn a_job_without_a_roof_plan_or_readings_ends_incomplete() {
    let store = temp_store("m1-no-evidence");
    let id = job(&store);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    let out = store
        .finish_check(&c.check.check_id, gable_answers(&store, &id, &[], true))
        .unwrap();
    assert_eq!(out.outcome.result, "incomplete", "{:?}", out.outcome);
    let text = &out.outcome.next.text;
    assert!(text.contains("no roof plan"), "{text}");
    assert!(text.contains("no readings"), "{text}");
    let st = store.check_status(&id).unwrap();
    assert_eq!(st.state, "incomplete");
    let rec = st.last_check.unwrap().result.unwrap();
    assert_eq!(rec.missing_evidence, vec!["roof_plan", "readings"]);
}

/// BUG-5: the user's Undo of a Revert all (take back) brings back the
/// findings the Revert all archived, with the cycle as it was: the AI's
/// roof is back, and so is what the check found in it.
#[test]
fn undo_of_revert_all_restores_the_findings_it_archived() {
    let store = temp_store("m1-take-back");
    let id = evidenced_job(&store);
    let since = ai_change(&store, &id);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    let f = store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap()
        .finding
        .id;
    let a = evidenced_answers(&store, &id, &[checksession::ChecklistItem::Overhang], false);
    assert_eq!(
        store
            .finish_check(&c.check.check_id, a)
            .unwrap()
            .outcome
            .result,
        "findings"
    );
    let before = store.check_status(&id).unwrap();
    assert_eq!((before.state, before.findings_open), ("fix", 1));
    let r = store.revert_review(&id, since, USER_ACTOR, None).unwrap();
    assert_eq!(store.check_status(&id).unwrap().findings_open, 0);
    let ts = r.entry_ts_ms.unwrap();
    store.take_back_revert(&id, ts, ts, USER_ACTOR).unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.findings_open), ("fix", 1), "{st:?}");
    assert_eq!(st.cycle, before.cycle);
    let file = store.read_check(&id).file().unwrap();
    assert!(!file.findings.iter().find(|x| x.id == f).unwrap().archived);
}

/// The kept copies of job `id`'s damaged check files, by name.
fn damaged_copies(store: &Store, id: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(store.dir.join(".activity"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with(&format!("{id}.check.damaged-")) && n.ends_with(".json"))
        .collect();
    v.sort();
    v
}

/// BUG-6: a damaged check file is never silently replaced: before the
/// first write over it, it is kept beside as
/// `<id>.check.damaged-<ts>.json` (at most [`MAX_DAMAGED_KEPT`]), the
/// live status says so, and the copies move to the trash and back with
/// the job.
#[test]
fn a_damaged_check_file_is_kept_aside_before_it_is_replaced() {
    let store = temp_store("m1-damaged");
    let id = job(&store);
    let path = store.check_path(&id).unwrap();
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let damage = || {
        let t = fs::read(&path).unwrap();
        fs::write(&path, &t[..t.len() - 40]).unwrap();
        t[..t.len() - 40].to_vec()
    };
    let bad = damage();
    assert_eq!(store.check_status(&id).unwrap().file, "damaged");
    store.start_check(&id, CHECKER, "Checking").unwrap();
    let kept = damaged_copies(&store, &id);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        fs::read(store.dir.join(".activity").join(&kept[0])).unwrap(),
        bad
    );
    let live = store.live().unwrap();
    assert_eq!(live.kind.as_deref(), Some("check_set_aside"));
    assert!(live.name.unwrap().contains(&kept[0]));
    assert_eq!(store.check_status(&id).unwrap().file, "ok");
    // Capped.
    for _ in 0..5 {
        store.cancel_check(&id, "Claude", "Again").unwrap();
        damage();
        std::thread::sleep(std::time::Duration::from_millis(2));
        store.start_check(&id, CHECKER, "Checking").unwrap();
    }
    assert_eq!(damaged_copies(&store, &id).len(), MAX_DAMAGED_KEPT);
    // With the job to the trash and back.
    store.cancel_check(&id, "Claude", "Done").unwrap();
    let e = store.delete(&id, USER_ACTOR, "Gone").unwrap();
    assert!(damaged_copies(&store, &id).is_empty());
    let back = store.restore(&e.entry).unwrap();
    assert_eq!(damaged_copies(&store, &back).len(), MAX_DAMAGED_KEPT);
}

/// ARCH-001: a check file left at an id by an older Tectora's delete
/// (which knew no check files) does not attach to the next job that
/// takes the id: it reads as no check, holds no AI, and is kept aside at
/// the first write rather than written over.
#[test]
fn a_check_file_older_than_its_job_is_not_the_jobs() {
    let store = temp_store("m1-stray");
    let id = job(&store);
    store.start_check(&id, CHECKER, "Checking").unwrap();
    // The 0.13 delete: everything of the job but the check file goes.
    for p in [
        store.path(&id).unwrap(),
        store.activity_path(&id).unwrap(),
        store.review_path(&id).unwrap(),
        store.baseline_path(&id).unwrap(),
    ] {
        let _ = fs::remove_file(p);
    }
    std::thread::sleep(std::time::Duration::from_millis(3));
    // A new job at the id, created by an AI (its log starts with it).
    let p = examples::find("hip").unwrap().project();
    store
        .save_as(Some(id.clone()), &p, "Claude", "Another job")
        .unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!(st.state, "none", "{st:?}");
    assert!(st.findings.is_empty() && st.events.is_empty());
    store
        .check_gate(&id, "Claude")
        .expect("no check holds the new job");
    store
        .start_check(&id, CHECKER, "Checking")
        .expect("a check of the new job");
    assert_eq!(damaged_copies(&store, &id).len(), 1, "the old file kept");
}

// ------------------------------------------- merge review 2 (fix-m2.md)

/// Moves every entry of job `id`'s change log by `shift_ms` (a clock that
/// was ahead when they were written).
fn shift_log(store: &Store, id: &str, shift_ms: u64) {
    let path = store.activity_path(id).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let mut out = String::new();
    for l in text.lines().filter(|l| !l.is_empty()) {
        let mut e: serde_json::Value = serde_json::from_str(l).unwrap();
        e["ts_ms"] = (e["ts_ms"].as_u64().unwrap() + shift_ms).into();
        out.push_str(&serde_json::to_string(&e).unwrap());
        out.push('\n');
    }
    fs::write(&path, out).unwrap();
}

/// NEW-1: a job whose creation entry is dated after its check's events
/// (the clock was ahead when it was created, then corrected) keeps its
/// own check: the check holds the AI, a second start is `check_open`, the
/// handle is known, and nothing is set aside as left by another job.
#[test]
fn a_job_created_with_the_clock_ahead_keeps_its_own_check() {
    let store = temp_store("m2-clock-ahead");
    let p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, "Claude", "New job").unwrap();
    assert!(store.activity(&id)[0].before.is_none(), "a creation entry");
    shift_log(&store, &id, 10 * 60 * 1000);
    let c = store.start_check(&id, CHECKER, "Checking").unwrap();
    store
        .report_finding(&c.check.check_id, sample_finding())
        .expect("the handle of the job's own check");
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.findings.len()), ("open", 1), "{st:?}");
    assert_eq!(
        store.check_gate(&id, "Claude").unwrap_err().code(),
        "check_open"
    );
    assert_eq!(
        store.start_check(&id, CHECKER, "Again").unwrap_err().code,
        "check_open"
    );
    assert!(damaged_copies(&store, &id).is_empty());
    // A file another job left (written before this job's creation) is
    // still not this job's.
    store.cancel_check(&id, "Claude", "Done").unwrap();
    for p in [store.path(&id).unwrap(), store.activity_path(&id).unwrap()] {
        fs::remove_file(p).unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(3));
    let p = examples::find("hip").unwrap().project();
    store
        .save_as(Some(id.clone()), &p, "Claude", "Another job")
        .unwrap();
    shift_log(&store, &id, 10 * 60 * 1000);
    let st = store.check_status(&id).unwrap();
    assert!(st.events.is_empty(), "{st:?}");
    store.start_check(&id, CHECKER, "Checking").unwrap();
    assert_eq!(damaged_copies(&store, &id).len(), 1);
    // ... and its own check holds from then on: no loop of set-asides.
    assert_eq!(
        store.start_check(&id, CHECKER, "Again").unwrap_err().code,
        "check_open"
    );
    assert_eq!(damaged_copies(&store, &id).len(), 1);
}

/// A pass of job `id`, then a check that found an error and was
/// cancelled: the pass is doubted.
fn doubted_pass(store: &Store, id: &str) -> u32 {
    passing_check(store, id);
    let c = store.start_check(id, CHECKER, "Checking").unwrap();
    let f = store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap()
        .finding
        .id;
    store.cancel_check(id, "Claude", "Ended").unwrap();
    let st = store.check_status(id).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
    f
}

/// NEW-3: the user's Accept does not bring back a pass a later cancelled
/// check doubted with an error: it clears that pass (state `none`, as
/// after a finished check with findings), in `get_check` and in the short
/// state of `get_review`. A pass nothing doubted stays after Accept.
#[test]
fn accept_clears_a_doubted_pass_and_keeps_an_undoubted_one() {
    let store = temp_store("m2-accept-doubted");
    let id = evidenced_job(&store);
    doubted_pass(&store, &id);
    store.mark_reviewed(&id, now_ms()).unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("none", "none"), "{st:?}");
    assert_eq!(store.check_summary(&id).state, "none");
    // The same after Revert all.
    let other = evidenced_job(&store);
    let since = ai_change(&store, &other);
    doubted_pass(&store, &other);
    store
        .revert_review(&other, since, USER_ACTOR, None)
        .unwrap();
    assert_ne!(store.check_status(&other).unwrap().state, "passed");
    // Undoubted: the pass stays.
    let third = evidenced_job(&store);
    passing_check(&store, &third);
    store.mark_reviewed(&third, now_ms()).unwrap();
    assert_eq!(store.check_status(&third).unwrap().state, "passed");
}

/// A check of job `id` that ends with one open finding (state `fix`).
fn check_with_open_finding(store: &Store, id: &str) {
    let c = store.start_check(id, CHECKER, "Checking").unwrap();
    store
        .report_finding(&c.check.check_id, sample_finding())
        .unwrap();
    let a = evidenced_answers(store, id, &[checksession::ChecklistItem::Overhang], false);
    let out = store.finish_check(&c.check.check_id, a).unwrap();
    assert_eq!(out.outcome.result, "findings");
    let st = store.check_status(id).unwrap();
    assert_eq!((st.state, st.findings_open), ("fix", 1));
}

/// The user's Revert all of job `id`'s pending review: its log entry.
fn revert_all(store: &Store, id: &str) -> u64 {
    let since = store.pending_review(id).unwrap().since_ts_ms;
    store
        .revert_review(id, since, USER_ACTOR, None)
        .unwrap()
        .entry_ts_ms
        .unwrap()
}

/// The user's Undo of the revert logged at `ts` (the newest change).
fn take_back(store: &Store, id: &str, ts: u64) {
    let seen = store.activity(id).last().unwrap().ts_ms;
    store.take_back_revert(id, ts, seen, USER_ACTOR).unwrap();
}

/// NEW-4: two Revert alls, then the Undo of both, newest first, bring
/// back the faulty roof with its finding: each Revert all keeps its own
/// record, so the second does not overwrite the first's.
#[test]
fn undo_of_two_revert_alls_restores_the_findings_of_the_first() {
    let store = temp_store("m2-two-reverts");
    let id = evidenced_job(&store);
    ai_change(&store, &id);
    check_with_open_finding(&store, &id);
    let before = store.check_status(&id).unwrap();
    let ts1 = revert_all(&store, &id);
    ai_change(&store, &id);
    let ts2 = revert_all(&store, &id);
    assert_eq!(store.check_status(&id).unwrap().findings_open, 0);
    take_back(&store, &id, ts2);
    take_back(&store, &id, ts1);
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.findings_open), ("fix", 1), "{st:?}");
    assert_eq!(st.cycle, before.cycle);
}

/// NEW-4: when the record of a Revert all is gone (more later Revert alls
/// than the records kept), its Undo brings the faulty roof back without
/// its finding: the state says `check_again`, never `passed` or a quiet
/// `none`.
#[test]
fn undo_of_a_revert_all_without_its_record_asks_for_a_new_check() {
    let store = temp_store("m2-revert-cap");
    let id = evidenced_job(&store);
    ai_change(&store, &id);
    check_with_open_finding(&store, &id);
    let ts1 = revert_all(&store, &id);
    let mut later = Vec::new();
    for _ in 0..6 {
        ai_change(&store, &id);
        later.push(revert_all(&store, &id));
    }
    for ts in later.iter().rev() {
        take_back(&store, &id, *ts);
    }
    take_back(&store, &id, ts1);
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
    assert_eq!(store.check_summary(&id).state, "none");
    // A check that finishes settles it.
    check_with_open_finding(&store, &id);
}

/// fix-m2 S4: the user's Dismiss of the finding that doubted a pass
/// clears the doubt: the pass reads `passed` again.
#[test]
fn dismissing_the_finding_that_doubted_a_pass_clears_the_doubt() {
    let store = temp_store("m2-dismiss-doubt");
    let id = evidenced_job(&store);
    let f = doubted_pass(&store, &id);
    store
        .decide_finding(&id, f, Some(checksession::DecisionKind::Dismissed))
        .unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("passed", "none"), "{st:?}");
}

/// fix-m2 S4: evidence changed after a pass and then set back to the
/// same values (the readings got new ids) is the evidence the pass
/// checked: `passed` again, not `check_again`.
#[test]
fn evidence_set_back_to_the_same_values_keeps_the_pass() {
    let store = temp_store("m2-evidence-back");
    let id = evidenced_job(&store);
    passing_check(&store, &id);
    let mut p = store.load(&id).unwrap();
    let e = p.evidence.as_mut().unwrap();
    e.readings[0].value = 0.7;
    e.readings[0].id = 2;
    e.next_reading_id = 3;
    store
        .save_as(Some(id.clone()), &p, "Claude", "Evidence")
        .unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("none", "check_again"), "{st:?}");
    let e = p.evidence.as_mut().unwrap();
    e.readings[0].value = 0.5;
    e.readings[0].id = 3;
    e.next_reading_id = 4;
    store
        .save_as(Some(id.clone()), &p, "Claude", "Evidence back")
        .unwrap();
    let st = store.check_status(&id).unwrap();
    assert_eq!((st.state, st.next), ("passed", "none"), "{st:?}");
}
