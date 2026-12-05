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
    store.cancel_check(&id, "Codex", "Ended").unwrap();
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
        store.check_on_revert_all(&id);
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
