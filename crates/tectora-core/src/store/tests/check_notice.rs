//! Decisions "PR B" (1) of check-session: when the check state could not be
//! updated after the user's act (Accept, Revert all, the user's save of a
//! handed-over job), the act goes through (fix-r2 G1/G2) and the app gets a
//! **lasting** notice, shown in the findings panel, not only the live line
//! that the next AI status overwrites. It is cleared when the reset is
//! applied (the next save applies a lost Accept, fix-r3 H5; End check
//! repairs a lost Revert all, `tests/check_user.rs`).
//!
//! Assumed shape (read as JSON so this file compiles against PR A):
//! `CheckStatus.notice`, `null` when there is none, else an object with
//! `act`: `accepted` | `reverted` | `saved` (the words of
//! `check_reset_or_notice`). Where it is kept is the implementer's choice;
//! it must survive the live status being replaced and a new `Store` (the
//! app started again).

use super::*;
use crate::checksession::{self, CheckFile, Cycle};

const CHECKER: &str = "Claude (check)";

fn job(store: &Store) -> String {
    store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap()
}

struct Faults;
impl Drop for Faults {
    fn drop(&mut self) {
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        FAIL_CHECK_READ.with(|f| f.set(false));
    }
}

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

fn notice(store: &Store, id: &str) -> serde_json::Value {
    let st = serde_json::to_value(store.check_status(id).unwrap()).unwrap();
    assert!(
        st.as_object().unwrap().contains_key("notice"),
        "CheckStatus has a `notice` field (null when there is none): {st:#}"
    );
    st["notice"].clone()
}

/// Another AI's live status replaces the `check_not_reset` line.
fn another_live_status(store: &Store, id: &str) {
    store.set_live(&LiveStatus {
        ts_ms: now_ms(),
        actor: "Codex".into(),
        message: "Reading the job".into(),
        project_id: Some(id.to_string()),
        follow: false,
        kind: Some("reading".into()),
        name: Some("x".into()),
    });
}

#[test]
fn a_successful_accept_leaves_no_notice() {
    let store = temp_store("notice-none");
    let id = job(&store);
    handed_over(&store, &id);
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert!(notice(&store, &id).is_null());
}

#[test]
fn a_lost_accept_reset_leaves_a_lasting_notice_until_the_next_save_applies_it() {
    let store = temp_store("notice-accept");
    let id = job(&store);
    handed_over(&store, &id);
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store.mark_reviewed(&id, now_ms()).expect("Accept");
    }
    another_live_status(&store, &id);
    assert_eq!(notice(&store, &id)["act"], "accepted");
    let again = Store::new(store.dir.clone()).unwrap();
    assert_eq!(
        notice(&again, &id)["act"],
        "accepted",
        "the app started again still shows it"
    );
    // The user's next save applies the lost Accept: the notice goes.
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    store.save_checked(&id, &next, &base).unwrap();
    assert!(!store.read_check(&id).file().unwrap().cycle.handed_over);
    assert!(notice(&store, &id).is_null());
}

#[test]
fn a_lost_reset_after_the_users_save_leaves_a_lasting_notice() {
    let store = temp_store("notice-save");
    let id = job(&store);
    handed_over(&store, &id);
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store.save_checked(&id, &next, &base).unwrap();
    }
    another_live_status(&store, &id);
    assert_eq!(notice(&store, &id)["act"], "saved");
    // The next save ends the hand-over: the notice goes.
    let base = next.clone();
    next.parts[0].edges[0].overhang += 0.1;
    store.save_checked(&id, &next, &base).unwrap();
    assert!(notice(&store, &id).is_null());
}

#[test]
fn a_lost_revert_all_reset_leaves_a_lasting_notice() {
    let store = temp_store("notice-revert");
    let id = job(&store);
    let mut p = store.load(&id).unwrap();
    p.parts[0].edges[0].pitch_deg += 5.0;
    store
        .save_as(Some(id.clone()), &p, "Claude", "AI change")
        .unwrap();
    let since = store.pending_review(&id).unwrap().since_ts_ms;
    store.start_check(&id, CHECKER, "Checking").unwrap();
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store
            .revert_review(&id, since, USER_ACTOR, None)
            .expect("Revert all");
    }
    another_live_status(&store, &id);
    assert!(store.read_check(&id).file().unwrap().open.is_some());
    assert_eq!(notice(&store, &id)["act"], "reverted");
    assert_eq!(
        checksession::status(&id, store.read_check(&id), None, now_ms()).state,
        "open",
        "the check stays open until the user ends it"
    );
}

// ------------------------------------- fix round b1, K1 (ARCH-001, BUG-202,
// TEST-006): one rule for the lasting notice. The user's lost act is applied
// at the next check-file write made for the user, restricted to what existed
// before it, and only then does the notice go.

mod k1 {
    use super::*;
    use crate::checksession::{
        AnswerResult, CHECKLIST, CheckError, ChecklistAnswer, ChecklistItem, Counted, DecisionKind,
        FindingTarget, FinishInput, NewFinding, RecheckAnswer, Reread, Severity,
    };
    use crate::model::{Evidence, Reading, ReadingKind};

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Lost {
        Accepted,
        Reverted,
        Saved,
    }

    #[derive(Debug, Clone, Copy)]
    enum Later {
        Save,
        Accept,
        RevertAll,
        EndCheck,
        Decide,
        Confirm,
        Allow,
    }

    /// The gable example with one unsure reading (id 1, overhang of wall 0).
    fn unsure_job(store: &Store) -> String {
        let mut p = examples::find("gable").unwrap().project();
        p.evidence = Some(Evidence {
            sheets: Vec::new(),
            readings: vec![Reading {
                id: 1,
                kind: ReadingKind::Overhang,
                value: 0.5,
                text: "0,50".into(),
                sheet: None,
                at_sheet_mm: None,
                part: Some(0),
                wall: Some(0),
                pitch_deg: None,
                unsure: true,
                note: "hidden".into(),
            }],
            next_reading_id: 2,
        });
        store.save(None, &p).unwrap()
    }

    fn ai_change(store: &Store, id: &str) -> u64 {
        let mut p = store.load(id).unwrap();
        p.parts[0].edges[0].pitch_deg += 1.0;
        store
            .save_as(Some(id.to_string()), &p, "Claude", "AI change")
            .unwrap();
        store.pending_review(id).unwrap().since_ts_ms
    }

    fn new_finding(item: ChecklistItem) -> NewFinding {
        NewFinding {
            severity: Severity::Error,
            checklist: item,
            summary: "Wall 1 differs from the drawing.".into(),
            detail: String::new(),
            about: None,
            target: FindingTarget {
                part: Some(0),
                wall: Some(1),
                ..FindingTarget::default()
            },
            drawing: None,
            expected: None,
            actual: None,
            unit: None,
        }
    }

    fn answers(store: &Store, id: &str, item: ChecklistItem) -> FinishInput {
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
                .map(|&i| ChecklistAnswer {
                    item: i,
                    result: if i == item {
                        AnswerResult::Finding
                    } else {
                        AnswerResult::Ok
                    },
                    note: "looked at".into(),
                    sheet: None,
                    dimensions: Vec::new(),
                    counted: (i == ChecklistItem::Counts).then_some(Counted {
                        dormers: 0,
                        windows: 0,
                        chimneys: 0,
                    }),
                })
                .collect(),
            readings: vec![Reread {
                id: 1,
                value: Some(0.5),
                text: "0,50".into(),
                cannot_read: false,
                note: String::new(),
            }],
            rechecked: earlier
                .into_iter()
                .map(|finding| RecheckAnswer {
                    finding,
                    resolved: false,
                    note: "looked again".into(),
                })
                .collect(),
        }
    }

    /// One finished check with a finding on `item`; its id.
    fn check_with_finding(store: &Store, id: &str, item: ChecklistItem) -> u32 {
        let c = store.start_check(id, CHECKER, "Checking").unwrap();
        let f = store
            .report_finding(&c.check.check_id, new_finding(item))
            .unwrap()
            .finding
            .id;
        let out = store
            .finish_check(&c.check.check_id, answers(store, id, item))
            .unwrap();
        assert_eq!(out.outcome.result, "findings");
        f
    }

    fn lose(store: &Store, id: &str, lost: Lost, since: u64) {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        match lost {
            Lost::Accepted => {
                store.mark_reviewed(id, now_ms()).expect("Accept");
            }
            Lost::Reverted => {
                store
                    .revert_review(id, since, USER_ACTOR, None)
                    .expect("Revert all");
            }
            Lost::Saved => user_save(store, id),
        }
    }

    fn user_save(store: &Store, id: &str) {
        let base = store.load(id).unwrap();
        let mut next = base.clone();
        next.parts[0].edges[0].overhang += 0.01;
        store.save_checked(id, &next, &base).unwrap();
    }

    /// A job whose check found finding `f` before the user's act `lost`
    /// went through with its check update lost; `saved` needs a
    /// handed-over job (its reset ends the hand-over).
    fn lost_act(name: &str, lost: Lost) -> (Store, String, u32) {
        let store = temp_store(name);
        let id = unsure_job(&store);
        let since = ai_change(&store, &id);
        let f = check_with_finding(&store, &id, ChecklistItem::Overhang);
        if lost == Lost::Saved {
            check_with_finding(&store, &id, ChecklistItem::Overhang);
            check_with_finding(&store, &id, ChecklistItem::Overhang);
            assert!(store.read_check(&id).file().unwrap().cycle.handed_over);
        }
        lose(&store, &id, lost, since);
        let act = match lost {
            Lost::Accepted => "accepted",
            Lost::Reverted => "reverted",
            Lost::Saved => "saved",
        };
        assert_eq!(notice(&store, &id)["act"], act, "{lost:?}");
        assert!(
            !store.read_check(&id).file().unwrap().findings[0].archived,
            "the reset was lost"
        );
        (store, id, f)
    }

    fn later(store: &Store, id: &str, f: u32, act: Later) -> Result<(), CheckError> {
        match act {
            Later::Save => {
                user_save(store, id);
                Ok(())
            }
            Later::Accept => store
                .mark_reviewed(id, now_ms())
                .map(|_| ())
                .map_err(Into::into),
            Later::RevertAll => {
                let since = match store.pending_review(id) {
                    Some(r) => r.since_ts_ms,
                    None => ai_change(store, id),
                };
                store
                    .revert_review(id, since, USER_ACTOR, None)
                    .map(|_| ())
                    .map_err(Into::into)
            }
            Later::EndCheck => store.end_check(id).map(|_| ()),
            Later::Decide => store
                .decide_finding(id, f, Some(DecisionKind::Dismissed))
                .map(|_| ()),
            Later::Confirm => store.confirm_unsure(id, 1, true).map(|_| ()),
            Later::Allow => store.allow_fix_round(id).map(|_| ()),
        }
    }

    /// Every lost act x every later user write: the write applies the lost
    /// act (its finding archived, the cycle started again) and only then
    /// clears the notice. An act refused after the repair still writes the
    /// repair (the panel then shows what the user's act did).
    #[test]
    fn every_later_user_write_applies_the_lost_act_then_clears_its_notice() {
        let acts = [
            Later::Save,
            Later::Accept,
            Later::RevertAll,
            Later::EndCheck,
            Later::Decide,
            Later::Confirm,
            Later::Allow,
        ];
        for lost in [Lost::Accepted, Lost::Reverted, Lost::Saved] {
            for act in acts {
                let (store, id, f) = lost_act(&format!("k1-{lost:?}-{act:?}"), lost);
                let r = later(&store, &id, f, act);
                match act {
                    // The lost act archived the finding / ended the
                    // hand-over: the user's act has nothing left to do.
                    Later::Decide => assert_eq!(
                        r.as_ref().map_err(|e| e.code),
                        Err("no_such_finding"),
                        "{lost:?} {act:?}"
                    ),
                    Later::Allow => assert_eq!(
                        r.as_ref().map_err(|e| e.code),
                        Err("not_handed_over"),
                        "{lost:?} {act:?}"
                    ),
                    _ => assert!(r.is_ok(), "{lost:?} {act:?}: {r:?}"),
                }
                assert!(notice(&store, &id).is_null(), "{lost:?} {act:?}");
                let file = store.read_check(&id).file().unwrap();
                let old = file.findings.iter().find(|x| x.id == f).unwrap();
                assert!(old.archived, "{lost:?} {act:?}: the lost act applied");
                assert!(!file.cycle.handed_over, "{lost:?} {act:?}");
                assert_eq!(file.cycle.checks_finished, 0, "{lost:?} {act:?}");
            }
        }
    }

    /// BUG-202: End check, offered for a lost Revert all, never archives a
    /// finding a check found after the Revert all.
    #[test]
    fn end_check_after_a_lost_revert_all_keeps_a_finding_found_later() {
        let (store, id, f1) = lost_act("k1-stale-revert", Lost::Reverted);
        ai_change(&store, &id);
        let f2 = check_with_finding(&store, &id, ChecklistItem::EaveHeights);
        store
            .end_check(&id)
            .expect("End check applies the lost Revert all");
        assert!(notice(&store, &id).is_null());
        let file = store.read_check(&id).file().unwrap();
        let get = |n: u32| file.findings.iter().find(|x| x.id == n).unwrap().clone();
        assert!(get(f1).archived, "found before the Revert all");
        assert!(!get(f2).archived, "found after it");
        assert!(file.is_open_finding(&get(f2)));
        assert_eq!(file.cycle.checks_finished, 1, "the later check counts");
    }

    /// BUG-202: a successful Accept after a lost Revert all applies the
    /// Revert all first, so End check has nothing left to repair.
    #[test]
    fn an_accept_after_a_lost_revert_all_settles_it() {
        let (store, id, f1) = lost_act("k1-revert-accept", Lost::Reverted);
        ai_change(&store, &id);
        store.mark_reviewed(&id, now_ms()).unwrap();
        assert!(notice(&store, &id).is_null());
        ai_change(&store, &id);
        let f2 = check_with_finding(&store, &id, ChecklistItem::EaveHeights);
        assert_eq!(store.end_check(&id).unwrap_err().code, "check_none");
        let file = store.read_check(&id).file().unwrap();
        assert!(file.findings.iter().find(|x| x.id == f1).unwrap().archived);
        assert!(!file.findings.iter().find(|x| x.id == f2).unwrap().archived);
    }

    /// ARCH-001: End check over a lost Accept with an open check applies
    /// the Accept (the open check's findings stay) and ends the check.
    #[test]
    fn end_check_applies_a_lost_accept_and_ends_the_open_check() {
        let store = temp_store("k1-accept-end");
        let id = unsure_job(&store);
        ai_change(&store, &id);
        let f1 = check_with_finding(&store, &id, ChecklistItem::Overhang);
        ai_change(&store, &id);
        store.start_check(&id, CHECKER, "Checking again").unwrap();
        lose(&store, &id, Lost::Accepted, 0);
        assert_eq!(notice(&store, &id)["act"], "accepted");
        store.end_check(&id).unwrap();
        assert!(notice(&store, &id).is_null());
        let file = store.read_check(&id).file().unwrap();
        assert!(file.open.is_none(), "ended");
        assert!(file.findings.iter().find(|x| x.id == f1).unwrap().archived);
        assert_eq!(file.open_findings().count(), 0);
        assert_eq!(file.cycle.checks_finished, 0);
        assert!(
            file.events
                .iter()
                .any(|e| e.kind == checksession::EventKind::Accepted),
            "the Accept is recorded"
        );
    }

    /// ARCH-001: a save after a newer check event (an AI's cancel) still
    /// applies a lost Accept.
    #[test]
    fn a_save_after_a_newer_check_event_applies_a_lost_accept() {
        let store = temp_store("k1-accept-save");
        let id = unsure_job(&store);
        ai_change(&store, &id);
        let f1 = check_with_finding(&store, &id, ChecklistItem::Overhang);
        ai_change(&store, &id);
        store.start_check(&id, CHECKER, "Checking again").unwrap();
        lose(&store, &id, Lost::Accepted, 0);
        store.cancel_check(&id, "Claude", "Stopped").unwrap();
        assert_eq!(
            notice(&store, &id)["act"],
            "accepted",
            "an AI write settles nothing"
        );
        user_save(&store, &id);
        assert!(notice(&store, &id).is_null());
        let file = store.read_check(&id).file().unwrap();
        assert!(file.findings.iter().find(|x| x.id == f1).unwrap().archived);
        assert_eq!(file.cycle.checks_finished, 0);
    }

    /// A later lost act never narrows the notice: a lost save after a lost
    /// Accept keeps the Accept's notice.
    #[test]
    fn a_later_lost_save_keeps_a_lost_accepts_notice() {
        let (store, id, f1) = lost_act("k1-narrow", Lost::Accepted);
        {
            let _faults = Faults;
            FAIL_CHECK_WRITE.with(|f| f.set(true));
            user_save(&store, &id);
        }
        assert_eq!(notice(&store, &id)["act"], "accepted");
        user_save(&store, &id);
        assert!(notice(&store, &id).is_null());
        let file = store.read_check(&id).file().unwrap();
        assert!(file.findings.iter().find(|x| x.id == f1).unwrap().archived);
    }

    // ------------------------------- fix round b2, ARCH-001: a second lost
    // act after a wider one is kept, and both are applied oldest first.

    fn tick() {
        std::thread::sleep(std::time::Duration::from_millis(3));
    }

    /// Case A: a lost Accept, then AI checks hand the job over, then the
    /// user's own save (which takes the job over) is lost too; the user's
    /// next answer applies both: the hand-over is ended.
    #[test]
    fn a_lost_save_after_a_lost_accept_still_ends_a_later_hand_over() {
        let store = temp_store("b2-case-a");
        let id = unsure_job(&store);
        ai_change(&store, &id);
        store.write_check(&id, &CheckFile::default()).unwrap();
        lose(&store, &id, Lost::Accepted, 0);
        assert_eq!(notice(&store, &id)["act"], "accepted");
        tick();
        let mut last = 0;
        for _ in 0..3 {
            last = check_with_finding(&store, &id, ChecklistItem::EaveHeights);
        }
        assert!(store.read_check(&id).file().unwrap().cycle.handed_over);
        tick();
        lose(&store, &id, Lost::Saved, 0);
        tick();
        let r = store.decide_finding(&id, last, Some(DecisionKind::Confirmed));
        assert_eq!(
            r.as_ref().map(|_| ()).map_err(|e| e.code),
            Err("no_such_finding"),
            "the lost save archived the findings it took over"
        );
        assert!(notice(&store, &id).is_null(), "both lost acts applied");
        let file = store.read_check(&id).file().unwrap();
        assert!(
            !file.cycle.handed_over,
            "the user's lost save ended the hand-over"
        );
        assert_eq!(file.cycle.checks_finished, 0);
        assert!(file.findings.iter().all(|f| f.archived));
    }

    /// Case B: a lost Revert all, then an AI check finds F2, then the
    /// user's Accept is lost too; the user's next answer applies both:
    /// F2, found before the Accept, is archived and counts no round.
    #[test]
    fn a_lost_accept_after_a_lost_revert_all_archives_what_it_accepted() {
        let (store, id, f1) = lost_act("b2-case-b", Lost::Reverted);
        tick();
        ai_change(&store, &id);
        let f2 = check_with_finding(&store, &id, ChecklistItem::EaveHeights);
        tick();
        lose(&store, &id, Lost::Accepted, 0);
        tick();
        let r = store.decide_finding(&id, f1, Some(DecisionKind::Confirmed));
        assert_eq!(
            r.as_ref().map(|_| ()).map_err(|e| e.code),
            Err("no_such_finding")
        );
        assert!(notice(&store, &id).is_null(), "both lost acts applied");
        let file = store.read_check(&id).file().unwrap();
        let get = |n: u32| file.findings.iter().find(|x| x.id == n).unwrap().clone();
        assert!(get(f1).archived, "by the lost Revert all");
        assert!(get(f2).archived, "by the lost Accept");
        assert_eq!(file.cycle.checks_finished, 0, "no round counted");
        let kinds: Vec<_> = file
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    checksession::EventKind::RevertedAll | checksession::EventKind::Accepted
                )
            })
            .map(|e| e.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                checksession::EventKind::RevertedAll,
                checksession::EventKind::Accepted
            ],
            "both acts recorded, oldest first"
        );
    }

    /// ARCH-002: an act refused right after a lost act was repaired does
    /// not say that nothing was saved.
    #[test]
    fn a_refusal_after_a_repair_does_not_say_nothing_was_saved() {
        let (store, id, f) = lost_act("b2-refusal", Lost::Accepted);
        let e = store
            .decide_finding(&id, f, Some(DecisionKind::Dismissed))
            .unwrap_err();
        assert_eq!(e.code, "no_such_finding");
        assert!(!e.detail.contains("nothing was saved"), "{}", e.detail);
        assert!(e.detail.contains("brought up to date"), "{}", e.detail);
        let e = store.allow_fix_round(&id).unwrap_err();
        assert_eq!(e.code, "not_handed_over");
        assert!(
            e.detail.contains("nothing was saved"),
            "no repair: {}",
            e.detail
        );
    }

    // ---- reviewer reproducers (merge review, test.md TEST-001, TEST-002)

    /// TEST-001: a lost Accept applied later never archives a finding a
    /// later check found (the `accepted` branch of `apply_lost`).
    #[test]
    fn a_lost_accept_applied_later_keeps_a_finding_found_after_it() {
        let (store, id, f1) = lost_act("rev-accept-later", Lost::Accepted);
        std::thread::sleep(std::time::Duration::from_millis(3));
        ai_change(&store, &id);
        let f2 = check_with_finding(&store, &id, ChecklistItem::EaveHeights);
        store
            .decide_finding(&id, f2, Some(DecisionKind::Confirmed))
            .expect("the finding found after the lost Accept can be answered");
        assert!(notice(&store, &id).is_null());
        let file = store.read_check(&id).file().unwrap();
        let get = |n: u32| file.findings.iter().find(|x| x.id == n).unwrap().clone();
        assert!(get(f1).archived, "found before the Accept");
        assert!(!get(f2).archived, "found after it");
    }

    /// TEST-002: a finding or a user's answer whose check-file write fails
    /// is an error, never a silent success.
    #[test]
    fn a_finding_or_an_answer_that_cannot_be_written_is_an_error() {
        let store = temp_store("rev-write-fails");
        let id = unsure_job(&store);
        ai_change(&store, &id);
        let f1 = check_with_finding(&store, &id, ChecklistItem::Overhang);
        ai_change(&store, &id);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        let reported =
            store.report_finding(&c.check.check_id, new_finding(ChecklistItem::EaveHeights));
        let decided = store.decide_finding(&id, f1, Some(DecisionKind::Confirmed));
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        assert!(reported.is_err(), "report_finding said saved: {reported:?}");
        assert!(decided.is_err(), "decide_finding said saved");
        let file = store.read_check(&id).file().unwrap();
        assert_eq!(file.findings.len(), 1, "nothing of the finding was saved");
        assert!(file.findings[0].decision.is_none());
    }

    /// TEST-002, extended as the board asks: `finish_check`,
    /// `confirm_unsure`, `allow_fix_round` and `start_check` whose
    /// check-file write fails are errors and change nothing.
    #[test]
    fn a_finish_a_confirmation_a_round_or_a_start_that_cannot_be_written_is_an_error() {
        let store = temp_store("rev-write-fails-2");
        let id = unsure_job(&store);
        ai_change(&store, &id);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        store
            .report_finding(&c.check.check_id, new_finding(ChecklistItem::Overhang))
            .unwrap();
        let bytes = || fs::read(store.check_path(&id).unwrap()).unwrap();
        let before = bytes();
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        let finished = store.finish_check(
            &c.check.check_id,
            answers(&store, &id, ChecklistItem::Overhang),
        );
        assert!(finished.is_err(), "finish_check said saved");
        assert!(
            store.confirm_unsure(&id, 1, true).is_err(),
            "confirm_unsure said saved"
        );
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        assert_eq!(bytes(), before, "nothing written");
        // A handed-over cycle: Allow another round and a new start.
        store.cancel_check(&id, "Claude", "Stop").unwrap();
        for _ in 0..3 {
            ai_change(&store, &id);
            check_with_finding(&store, &id, ChecklistItem::Overhang);
        }
        assert!(store.read_check(&id).file().unwrap().cycle.handed_over);
        let before = bytes();
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        assert!(
            store.allow_fix_round(&id).is_err(),
            "allow_fix_round said saved"
        );
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        assert_eq!(bytes(), before, "nothing written");
        store.allow_fix_round(&id).unwrap();
        let before = bytes();
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        assert!(
            store.start_check(&id, CHECKER, "Checking").is_err(),
            "start_check said saved"
        );
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        assert_eq!(bytes(), before, "nothing written");
    }
}

// ------------------------------------------- fix round b1, K9 (TEST-005)

/// The lasting notice moves to the trash with its job and back with it;
/// nothing of the job is left behind under its id (a trashed job's id is
/// free; restore picks another when it was taken since).
#[test]
fn the_notice_moves_with_the_job_to_the_trash_and_back() {
    let store = temp_store("notice-trash");
    let id = job(&store);
    handed_over(&store, &id);
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store.mark_reviewed(&id, now_ms()).expect("Accept");
    }
    let path = store.check_notice_path(&id).unwrap();
    assert!(path.exists());
    let entry = store.delete(&id, USER_ACTOR, "Not needed").unwrap();
    assert!(!path.exists(), "left behind in .activity");
    assert!(
        store
            .trash_dir()
            .join(&entry.entry)
            .join("check.notice.json")
            .exists()
    );
    assert!(!store.id_used(&id).unwrap(), "nothing left behind");
    let back = store.restore(&entry.entry).unwrap();
    assert_eq!(store.check_notice(&back).unwrap().act, "accepted");
}

/// A notice left over beside no job keeps its id from a new job (which
/// would show "not reset" and repair a lost act it never had).
#[test]
fn a_leftover_notice_keeps_its_id_from_reuse() {
    let store = temp_store("notice-ids");
    let name = "Leftover";
    let candidate = store.new_id(name);
    fs::create_dir_all(store.activity_dir()).unwrap();
    fs::write(
        store.check_notice_path(&candidate).unwrap(),
        br#"{"act":"reverted","at_ms":1}"#,
    )
    .unwrap();
    let mut p = examples::find("gable").unwrap().project();
    p.name = name.to_string();
    let id = store.save(None, &p).unwrap();
    assert_ne!(id, candidate, "the new job adopted a leftover notice");
    assert!(notice(&store, &id).is_null());
}
