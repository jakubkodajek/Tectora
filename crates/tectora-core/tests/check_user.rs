//! The user's acts on a job's check (plan `target/work/check-session/plan.md`
//! design 4 and 7, acceptance criteria 15 and 17; decisions "PR B"): the
//! answer to a finding, the confirmation of an unsure reading, ending an
//! open check and allowing another fix round. All state changes are core
//! operations of the store; the app's Tauri commands and the preview bridge
//! call them.
//!
//! Assumed signatures (the plan names the operations, not their types; they
//! follow `cancel_check` and `check_status`):
//!
//! ```ignore
//! impl Store {
//!     /// `None` takes the decision back (Undo).
//!     pub fn decide_finding(&self, id: &str, finding: u32, decision: Option<DecisionKind>)
//!         -> Result<CheckStatus, CheckError>;
//!     pub fn confirm_unsure(&self, id: &str, reading: u32, confirmed: bool)
//!         -> Result<CheckStatus, CheckError>;
//!     pub fn end_check(&self, id: &str) -> Result<CheckStatus, CheckError>;
//!     pub fn allow_fix_round(&self, id: &str) -> Result<CheckStatus, CheckError>;
//! }
//! ```
//!
//! Each takes the job's lock briefly (`lock_briefly`, `busy` under a held
//! lock), like Accept. Codes assumed: `no_such_finding` (AC 15),
//! `no_such_reading`, `check_none` (end without an open check, as
//! `cancel_check`), `check_newer_format`. Where the plan leaves a code open
//! the test only asserts that the act is refused and nothing is written.
//!
//! The state is judged by `check_status` and the check file as JSON.

mod check_user {
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    use serde_json::{Value, json};
    use tectora_core::Project;
    use tectora_core::checksession::{
        AnswerResult, CHECKLIST, CheckError, ChecklistAnswer, ChecklistItem, Counted, DecisionKind,
        Dimension, FindingTarget, FinishInput, NewFinding, RecheckAnswer, Reread, Severity,
    };
    use tectora_core::examples;
    use tectora_core::model::{Evidence, Reading, ReadingKind};
    use tectora_core::store::{Store, StoreError, now_ms};

    const CHECKER: &str = "Claude (check)";
    /// An AI client's actor (not reserved).
    const AI: &str = "Claude";

    fn temp_store(name: &str) -> Store {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tectora-check-user-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        Store::new(dir)
            .unwrap()
            .with_action_wait(Duration::from_millis(150))
    }

    /// Runs `f` on its own thread and fails instead of hanging after
    /// `secs` (an act that waits for a held lock for ever).
    fn within<T: Send + 'static>(
        secs: u64,
        what: &str,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(Duration::from_secs(secs))
            .unwrap_or_else(|_| panic!("{what}: no answer within {secs} s"))
    }

    fn unsure_reading(id: u32, value: f64) -> Reading {
        Reading {
            id,
            kind: ReadingKind::Overhang,
            value,
            text: "0,50".into(),
            sheet: None,
            at_sheet_mm: None,
            part: Some(0),
            wall: Some(0),
            pitch_deg: None,
            unsure: true,
            note: "hidden behind the gutter".into(),
        }
    }

    /// The gable example, saved by the user, with a roof plan at 1:100
    /// and one reading (id 1, the overhang of wall 0), so a check of it can
    /// pass (fix-m1 BUG-4: without them it ends incomplete).
    fn job(store: &Store) -> String {
        let mut p = examples::find("gable").unwrap().project();
        p.evidence = Some(Evidence {
            sheets: vec![tectora_core::model::EvidenceSheet {
                file: "plan.pdf".into(),
                page: 0,
                role: tectora_core::model::SheetRole::RoofPlan,
                title: "Roof plan".into(),
                scale: Some(100.0),
                origin_sheet_mm: None,
            }],
            readings: vec![Reading {
                unsure: false,
                note: String::new(),
                ..unsure_reading(1, 0.5)
            }],
            next_reading_id: 2,
        });
        store.save(None, &p).unwrap()
    }

    /// The gable example with one unsure reading (id 4, overhang of wall 0).
    fn job_with_unsure(store: &Store) -> (String, Project) {
        let mut p = examples::find("gable").unwrap().project();
        p.evidence = Some(Evidence {
            sheets: Vec::new(),
            readings: vec![unsure_reading(4, 0.5)],
            next_reading_id: 5,
        });
        let id = store.save(None, &p).unwrap();
        (id.clone(), store.load(&id).unwrap())
    }

    fn finding(item: ChecklistItem, wall: usize) -> NewFinding {
        NewFinding {
            severity: Severity::Error,
            checklist: item,
            summary: format!("Wall {wall} differs from the drawing."),
            detail: String::new(),
            about: None,
            target: FindingTarget {
                part: Some(0),
                wall: Some(wall),
                ..FindingTarget::default()
            },
            drawing: None,
            expected: None,
            actual: None,
            unit: None,
        }
    }

    /// The answers of a finish of the gable example: every item `ok` with a
    /// note (`findings` answered `finding`), nothing counted, every earlier
    /// finding of the brief answered `resolved`.
    fn answers(store: &Store, id: &str, findings: &[ChecklistItem], resolved: bool) -> FinishInput {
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
                    note: "looked at the drawing".into(),
                    sheet: None,
                    // The roof plan's scale, measured (fix-m1 BUG-4).
                    dimensions: if item == ChecklistItem::Scale {
                        vec![
                            Dimension {
                                written_m: 10.0,
                                sheet_mm: 100.0,
                            },
                            Dimension {
                                written_m: 6.0,
                                sheet_mm: 60.0,
                            },
                        ]
                    } else {
                        Vec::new()
                    },
                    counted: (item == ChecklistItem::Counts).then_some(Counted {
                        dormers: 0,
                        windows: 0,
                        chimneys: 0,
                    }),
                })
                .collect(),
            // Every reading of the job re-read as it is (fix-m1 BUG-4).
            readings: store
                .load(id)
                .unwrap()
                .evidence
                .map(|e| e.readings)
                .unwrap_or_default()
                .into_iter()
                .map(|r| Reread {
                    id: r.id,
                    value: Some(r.value),
                    text: r.text,
                    cannot_read: false,
                    note: String::new(),
                })
                .collect(),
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

    /// One whole check that reports a finding on each of `walls` (item
    /// `overhang`), every earlier finding answered still open; the finding
    /// ids.
    fn check_with_findings(store: &Store, id: &str, walls: &[usize]) -> Vec<u32> {
        let c = store.start_check(id, CHECKER, "Checking").unwrap();
        let ids = walls
            .iter()
            .map(|&w| {
                store
                    .report_finding(&c.check.check_id, finding(ChecklistItem::Overhang, w))
                    .unwrap()
                    .finding
                    .id
            })
            .collect();
        let a = answers(store, id, &[ChecklistItem::Overhang], false);
        let out = store.finish_check(&c.check.check_id, a).unwrap();
        assert_ne!(out.outcome.result, "passed");
        ids
    }

    /// One whole check that reports one job-level finding (no target: its
    /// "changed since" is judged by the check's record, fix-r2 G5), every
    /// earlier finding answered still open.
    fn check_with_job_finding(store: &Store, id: &str) {
        let c = store.start_check(id, CHECKER, "Checking").unwrap();
        let mut f = finding(ChecklistItem::RoofForm, 0);
        f.target = FindingTarget::default();
        store.report_finding(&c.check.check_id, f).unwrap();
        let a = answers(store, id, &[ChecklistItem::RoofForm], false);
        let out = store.finish_check(&c.check.check_id, a).unwrap();
        assert_ne!(out.outcome.result, "passed");
    }

    /// An AI's change of the job (the builder's fix).
    fn ai_change(store: &Store, id: &str) -> Result<String, StoreError> {
        let mut p = store.load(id).unwrap();
        p.parts[0].edges[0].pitch_deg += 1.0;
        store.save_as(Some(id.to_string()), &p, AI, "Pitch as drawn")
    }

    fn check_path(store: &Store, id: &str) -> PathBuf {
        store.activity_dir().join(format!("{id}.check.json"))
    }

    fn file_json(store: &Store, id: &str) -> Value {
        serde_json::from_slice(&fs::read(check_path(store, id)).unwrap()).unwrap()
    }

    fn status(store: &Store, id: &str) -> Value {
        serde_json::to_value(store.check_status(id).unwrap()).unwrap()
    }

    fn finding_view(st: &Value, n: u32) -> &Value {
        st["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == n)
            .unwrap_or_else(|| panic!("finding {n}: {st:#}"))
    }

    /// Holds job `id`'s lock (`.activity/<id>.lock`) until dropped, as
    /// another writer would.
    fn hold_lock(store: &Store, id: &str) -> fs::File {
        fs::create_dir_all(store.activity_dir()).unwrap();
        let f = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(store.activity_dir().join(format!("{id}.lock")))
            .unwrap();
        f.lock().unwrap();
        f
    }

    /// Writes the check file by hand (the plan's field names, format 1).
    fn write_file(store: &Store, id: &str, v: &Value) {
        fs::create_dir_all(store.activity_dir()).unwrap();
        fs::write(check_path(store, id), serde_json::to_vec_pretty(v).unwrap()).unwrap();
    }

    fn code(e: &CheckError) -> &'static str {
        e.code
    }

    // ---------------------------------------------------- AC 15: decide

    #[test]
    fn a_decision_is_stored_and_undone() {
        let store = temp_store("decide");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        store
            .decide_finding(&id, f, Some(DecisionKind::Confirmed))
            .unwrap();
        let st = status(&store, &id);
        assert_eq!(
            finding_view(&st, f)["decision"]["decision"],
            "confirmed",
            "{st:#}"
        );
        assert_eq!(
            finding_view(&st, f)["open"],
            true,
            "a confirmed finding stays open"
        );
        assert_eq!(st["findings_open"], 1);
        store
            .decide_finding(&id, f, Some(DecisionKind::Dismissed))
            .unwrap();
        let st = status(&store, &id);
        assert_eq!(finding_view(&st, f)["decision"]["decision"], "dismissed");
        assert_eq!(
            finding_view(&st, f)["open"],
            false,
            "a dismissed finding is not open"
        );
        assert_eq!(st["findings_open"], 0);
        store.decide_finding(&id, f, None).unwrap();
        let st = status(&store, &id);
        assert!(finding_view(&st, f)["decision"].is_null(), "Undo: {st:#}");
        assert_eq!(finding_view(&st, f)["open"], true);
        assert_eq!(st["findings_open"], 1);
    }

    #[test]
    fn a_decision_changes_no_counter_of_the_cycle() {
        let store = temp_store("decide-cycle");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        let before = file_json(&store, &id)["cycle"].clone();
        store
            .decide_finding(&id, f, Some(DecisionKind::Dismissed))
            .unwrap();
        let after = file_json(&store, &id);
        assert_eq!(after["cycle"], before, "only the user's answer changes");
        assert_eq!(after["next_check"], 2);
    }

    #[test]
    fn deciding_an_unknown_finding_is_refused_no_such_finding_and_writes_nothing() {
        let store = temp_store("decide-unknown");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        let bytes = fs::read(check_path(&store, &id)).unwrap();
        for n in [f + 1, 0, u32::MAX] {
            let e = store
                .decide_finding(&id, n, Some(DecisionKind::Confirmed))
                .unwrap_err();
            assert_eq!(code(&e), "no_such_finding", "{n}: {e}");
        }
        assert_eq!(fs::read(check_path(&store, &id)).unwrap(), bytes);
        // A job that was never checked has no finding either, and gets no file.
        let other = job(&store);
        let e = store
            .decide_finding(&other, 1, Some(DecisionKind::Dismissed))
            .unwrap_err();
        assert_eq!(code(&e), "no_such_finding", "{e}");
        assert!(!check_path(&store, &other).exists());
    }

    /// A finding of an ended cycle (Accept archived it) is not the user's to
    /// answer any more: refused, nothing written. The code is left to the
    /// implementer (`no_such_finding` or a code of its own).
    #[test]
    fn deciding_an_archived_finding_is_refused_and_writes_nothing() {
        let store = temp_store("decide-archived");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        store.mark_reviewed(&id, now_ms()).unwrap();
        assert_eq!(file_json(&store, &id)["findings"][0]["archived"], true);
        let bytes = fs::read(check_path(&store, &id)).unwrap();
        let e = store
            .decide_finding(&id, f, Some(DecisionKind::Confirmed))
            .unwrap_err();
        assert!(!code(&e).is_empty(), "{e}");
        assert_eq!(fs::read(check_path(&store, &id)).unwrap(), bytes);
    }

    #[test]
    fn deciding_under_a_held_lock_answers_busy() {
        let store = temp_store("decide-busy");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        let bytes = fs::read(check_path(&store, &id)).unwrap();
        let _held = hold_lock(&store, &id);
        let dir = store.dir.clone();
        let id2 = id.clone();
        let e = within(30, "decide_finding under a held lock", move || {
            Store::new(dir)
                .unwrap()
                .with_action_wait(Duration::from_millis(150))
                .decide_finding(&id2, f, Some(DecisionKind::Dismissed))
                .map(|_| ())
                .map_err(|e| e.code)
        });
        assert_eq!(e, Err("busy"));
        assert_eq!(fs::read(check_path(&store, &id)).unwrap(), bytes);
    }

    /// AC 15: "a dismissed finding does not count as open at the next
    /// `finish_check`": the next check's brief does not list it, the finish
    /// need not answer it, and the check passes when the rest is resolved.
    #[test]
    fn a_dismissed_finding_is_not_open_at_the_next_finish() {
        let store = temp_store("dismissed-finish");
        let id = job(&store);
        let ids = check_with_findings(&store, &id, &[0, 1]);
        store
            .decide_finding(&id, ids[0], Some(DecisionKind::Dismissed))
            .unwrap();
        ai_change(&store, &id).expect("an AI fix in the fix round");
        let c = store.start_check(&id, CHECKER, "Checking again").unwrap();
        let earlier: Vec<u32> = c.earlier.iter().map(|f| f.finding.id).collect();
        assert_eq!(
            earlier,
            vec![ids[1]],
            "the brief leaves the dismissed one out"
        );
        let a = answers(&store, &id, &[], true);
        assert_eq!(a.rechecked.len(), 1);
        let out = store.finish_check(&c.check.check_id, a).unwrap();
        assert_eq!(out.outcome.result, "passed", "{:?}", out.outcome);
    }

    /// A confirmed finding is still open: the next finish must answer it.
    #[test]
    fn a_confirmed_finding_must_be_answered_at_the_next_finish() {
        let store = temp_store("confirmed-finish");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        store
            .decide_finding(&id, f, Some(DecisionKind::Confirmed))
            .unwrap();
        let c = store.start_check(&id, CHECKER, "Checking again").unwrap();
        assert_eq!(c.earlier.len(), 1);
        let mut a = answers(&store, &id, &[], true);
        a.rechecked.clear();
        assert_eq!(
            store.finish_check(&c.check.check_id, a).unwrap_err().code,
            "findings_unanswered"
        );
    }

    /// A dismissal taken back: the finding is open again for the next check.
    #[test]
    fn an_undone_dismissal_makes_the_finding_open_for_the_next_check() {
        let store = temp_store("undo-finish");
        let id = job(&store);
        let f = check_with_findings(&store, &id, &[0])[0];
        store
            .decide_finding(&id, f, Some(DecisionKind::Dismissed))
            .unwrap();
        store.decide_finding(&id, f, None).unwrap();
        let c = store.start_check(&id, CHECKER, "Checking again").unwrap();
        assert_eq!(
            c.earlier.iter().map(|x| x.finding.id).collect::<Vec<_>>(),
            vec![f]
        );
    }

    // ----------------------------------------------- confirm an unsure value

    /// PR A reads `unsure_confirmed` (id plus what the reading was); only
    /// `confirm_unsure` writes it. A confirmation needs no check at all.
    #[test]
    fn confirming_an_unsure_reading_is_stored_and_undone() {
        let store = temp_store("unsure");
        let (id, _) = job_with_unsure(&store);
        store.confirm_unsure(&id, 4, true).unwrap();
        let st = status(&store, &id);
        assert_eq!(st["unsure"][0]["reading"], 4, "{st:#}");
        assert_eq!(st["unsure"][0]["confirmed"], true, "{st:#}");
        assert_eq!(st["state"], "none", "a confirmation is no check");
        let file = file_json(&store, &id);
        let c = &file["unsure_confirmed"];
        assert_eq!(c.as_array().unwrap().len(), 1, "{file:#}");
        assert_eq!(c[0]["reading"], 4);
        assert_eq!(c[0]["was"]["kind"], "overhang");
        assert_eq!(c[0]["was"]["value"], 0.5);
        assert_eq!(c[0]["was"]["text"], "0,50");
        // Confirming again keeps one entry.
        store.confirm_unsure(&id, 4, true).unwrap();
        assert_eq!(
            file_json(&store, &id)["unsure_confirmed"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        store.confirm_unsure(&id, 4, false).unwrap();
        assert_eq!(status(&store, &id)["unsure"][0]["confirmed"], false);
        assert_eq!(file_json(&store, &id)["unsure_confirmed"], json!([]));
    }

    /// The confirmation is of that very value: the user changes the
    /// reading's value and it is unsure and unconfirmed again.
    #[test]
    fn a_confirmation_does_not_carry_over_to_a_changed_value() {
        let store = temp_store("unsure-changed");
        let (id, mut p) = job_with_unsure(&store);
        store.confirm_unsure(&id, 4, true).unwrap();
        p.evidence.as_mut().unwrap().readings[0].value = 0.6;
        store.save(Some(id.clone()), &p).unwrap();
        assert_eq!(status(&store, &id)["unsure"][0]["confirmed"], false);
    }

    #[test]
    fn confirming_a_reading_that_is_not_unsure_or_not_there_is_refused() {
        let store = temp_store("unsure-unknown");
        let (id, mut p) = job_with_unsure(&store);
        for n in [5, 0, u32::MAX] {
            let e = store.confirm_unsure(&id, n, true).unwrap_err();
            assert_eq!(code(&e), "no_such_reading", "{n}: {e}");
        }
        assert!(!check_path(&store, &id).exists(), "nothing written");
        p.evidence.as_mut().unwrap().readings[0].unsure = false;
        store.save(Some(id.clone()), &p).unwrap();
        let e = store.confirm_unsure(&id, 4, true).unwrap_err();
        assert_eq!(code(&e), "no_such_reading", "a sure reading: {e}");
    }

    #[test]
    fn confirming_under_a_held_lock_answers_busy() {
        let store = temp_store("unsure-busy");
        let (id, _) = job_with_unsure(&store);
        let _held = hold_lock(&store, &id);
        let dir = store.dir.clone();
        let id2 = id.clone();
        let e = within(30, "confirm_unsure under a held lock", move || {
            Store::new(dir)
                .unwrap()
                .with_action_wait(Duration::from_millis(150))
                .confirm_unsure(&id2, 4, true)
                .map(|_| ())
                .map_err(|e| e.code)
        });
        assert_eq!(e, Err("busy"));
    }

    /// A newer Tectora's check file is never overwritten by a user's act.
    #[test]
    fn the_users_acts_leave_a_newer_check_file_alone() {
        let store = temp_store("newer");
        let (id, _) = job_with_unsure(&store);
        write_file(&store, &id, &json!({ "format": 99, "next_check": 1 }));
        let bytes = fs::read(check_path(&store, &id)).unwrap();
        assert_eq!(
            code(&store.confirm_unsure(&id, 4, true).unwrap_err()),
            "check_newer_format"
        );
        // fix-b1 TEST-009: refused by code, not just refused.
        assert_eq!(
            code(
                &store
                    .decide_finding(&id, 1, Some(DecisionKind::Confirmed))
                    .unwrap_err()
            ),
            "check_newer_format"
        );
        assert_eq!(
            code(&store.end_check(&id).unwrap_err()),
            "check_newer_format"
        );
        assert_eq!(
            code(&store.allow_fix_round(&id).unwrap_err()),
            "check_newer_format"
        );
        assert_eq!(fs::read(check_path(&store, &id)).unwrap(), bytes);
    }

    // --------------------------------------------------- AC 17: end check

    #[test]
    fn the_user_ends_an_open_check_and_the_ai_may_write_again() {
        let store = temp_store("end");
        let id = job(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        store
            .report_finding(&c.check.check_id, finding(ChecklistItem::Overhang, 0))
            .unwrap();
        assert_eq!(
            ai_change(&store, &id).unwrap_err().code(),
            "check_open",
            "frozen while the check is open"
        );
        let st = store.end_check(&id).unwrap();
        assert_eq!(st.state, "none", "{st:?}");
        let file = file_json(&store, &id);
        assert!(file["open"].is_null(), "{file:#}");
        let last = file["checks"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["end"], "cancelled");
        assert_eq!(last["ended_by"], "user", "recorded as the user's");
        let ev = file["events"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(ev["kind"], "check_cancelled");
        assert_eq!(ev["actor"], "user");
        assert_eq!(file["findings"][0]["unfinished_check"], true);
        assert_eq!(file["cycle"]["checks_finished"], 0, "no counter changes");
        ai_change(&store, &id).expect("the AI may write once the user ended the check");
        // The handle is closed.
        let e = store
            .report_finding(&c.check.check_id, finding(ChecklistItem::Overhang, 1))
            .unwrap_err();
        assert_eq!(e.code, "check_closed", "{e}");
    }

    #[test]
    fn ending_without_an_open_check_is_refused_check_none() {
        let store = temp_store("end-none");
        let id = job(&store);
        assert_eq!(code(&store.end_check(&id).unwrap_err()), "check_none");
        assert!(!check_path(&store, &id).exists());
        check_with_findings(&store, &id, &[0]);
        let bytes = fs::read(check_path(&store, &id)).unwrap();
        assert_eq!(code(&store.end_check(&id).unwrap_err()), "check_none");
        assert_eq!(fs::read(check_path(&store, &id)).unwrap(), bytes);
    }

    #[test]
    fn ending_under_a_held_lock_answers_busy() {
        let store = temp_store("end-busy");
        let id = job(&store);
        store.start_check(&id, CHECKER, "Checking").unwrap();
        let _held = hold_lock(&store, &id);
        let dir = store.dir.clone();
        let id2 = id.clone();
        let e = within(30, "end_check under a held lock", move || {
            Store::new(dir)
                .unwrap()
                .with_action_wait(Duration::from_millis(150))
                .end_check(&id2)
                .map(|_| ())
                .map_err(|e| e.code)
        });
        assert_eq!(e, Err("busy"));
        assert!(store.read_check(&id).file().unwrap().open.is_some());
    }

    // ---------------------------------------- AC 15, 17: allow a fix round

    /// Three checks with findings hand the cycle over; Allow another round
    /// lifts it once: the next AI write passes, a new check may start, and
    /// the round count grows by one.
    #[test]
    fn allowing_a_round_lifts_the_hand_over_once() {
        let store = temp_store("allow");
        let id = job(&store);
        for _ in 0..3 {
            check_with_findings(&store, &id, &[0]);
            let _ = ai_change(&store, &id);
        }
        assert_eq!(status(&store, &id)["state"], "handed_over");
        assert_eq!(
            ai_change(&store, &id).unwrap_err().code(),
            "fix_rounds_used"
        );
        let st = store.allow_fix_round(&id).unwrap();
        assert!(!st.cycle.handed_over, "{st:?}");
        assert_eq!(st.cycle.fix_rounds, 3);
        assert_eq!(
            st.cycle.fix_rounds_left, 0,
            "the allowed round is the one in use"
        );
        let file = file_json(&store, &id);
        assert_eq!(file["cycle"]["extra_rounds"], 1);
        assert_eq!(file["cycle"]["handed_over"], false);
        assert_eq!(
            file["events"].as_array().unwrap().last().unwrap()["kind"],
            "round_allowed"
        );
        assert_eq!(
            file["events"].as_array().unwrap().last().unwrap()["actor"],
            "user"
        );
        ai_change(&store, &id).expect("the AI may fix in the allowed round");
        // Once: a second press without a new hand-over adds nothing.
        let again = store.allow_fix_round(&id);
        assert_eq!(
            again.as_ref().map(|_| ()).map_err(code),
            Err("not_handed_over")
        );
        let file = file_json(&store, &id);
        assert_eq!(file["cycle"]["extra_rounds"], 1, "{again:?}");
        // The next check with findings hands over again.
        check_with_findings(&store, &id, &[1]);
        assert_eq!(status(&store, &id)["state"], "handed_over");
    }

    #[test]
    fn allowing_a_round_of_a_cycle_that_is_not_handed_over_changes_nothing() {
        let store = temp_store("allow-not");
        let id = job(&store);
        assert_eq!(
            code(&store.allow_fix_round(&id).unwrap_err()),
            "not_handed_over"
        );
        assert!(!check_path(&store, &id).exists(), "never checked: no file");
        check_with_findings(&store, &id, &[0]);
        let before = file_json(&store, &id)["cycle"].clone();
        assert_eq!(
            code(&store.allow_fix_round(&id).unwrap_err()),
            "not_handed_over"
        );
        assert_eq!(file_json(&store, &id)["cycle"], before);
    }

    #[test]
    fn allowing_a_round_under_a_held_lock_answers_busy() {
        let store = temp_store("allow-busy");
        let id = job(&store);
        write_file(
            &store,
            &id,
            &json!({ "format": 1, "next_check": 4, "next_finding": 1,
                     "cycle": { "checks_finished": 3, "extra_rounds": 0, "handed_over": true, "since_ms": 0 } }),
        );
        let _held = hold_lock(&store, &id);
        let dir = store.dir.clone();
        let id2 = id.clone();
        let e = within(30, "allow_fix_round under a held lock", move || {
            Store::new(dir)
                .unwrap()
                .with_action_wait(Duration::from_millis(150))
                .allow_fix_round(&id2)
                .map(|_| ())
                .map_err(|e| e.code)
        });
        assert_eq!(e, Err("busy"));
        assert_eq!(file_json(&store, &id)["cycle"]["handed_over"], true);
    }

    /// Decisions "PR B" (2): the writer only writes what the reader
    /// accepts. At the reader's limit of extra rounds
    /// (`checksession::MAX_EXTRA_ROUNDS`, 20) another round is refused, the
    /// job stays handed over, and the file still reads as a file.
    #[test]
    fn extra_rounds_stop_at_the_readers_limit_and_the_file_always_reads_back() {
        let store = temp_store("allow-cap");
        let id = job(&store);
        let max = tectora_core::checksession::MAX_EXTRA_ROUNDS;
        assert_eq!(max, 20);
        // One below the limit: allowed, and it reads back.
        write_file(
            &store,
            &id,
            &json!({ "format": 1, "next_check": 23, "next_finding": 1,
                     "cycle": { "checks_finished": 22, "extra_rounds": max - 1, "handed_over": true, "since_ms": 0 } }),
        );
        store.allow_fix_round(&id).unwrap();
        let st = status(&store, &id);
        assert_eq!(st["file"], "ok", "{st:#}");
        assert_eq!(file_json(&store, &id)["cycle"]["extra_rounds"], max);
        // At the limit: refused, nothing written.
        write_file(
            &store,
            &id,
            &json!({ "format": 1, "next_check": 24, "next_finding": 1,
                     "cycle": { "checks_finished": 23, "extra_rounds": max, "handed_over": true, "since_ms": 0 } }),
        );
        let bytes = fs::read(check_path(&store, &id)).unwrap();
        assert_eq!(
            code(&store.allow_fix_round(&id).unwrap_err()),
            "fix_round_limit"
        );
        assert_eq!(fs::read(check_path(&store, &id)).unwrap(), bytes);
        let st = status(&store, &id);
        assert_eq!(st["file"], "ok");
        assert_eq!(st["state"], "handed_over");
        // The user still has the ways out of PR A.
        store.mark_reviewed(&id, now_ms()).unwrap();
        assert_eq!(status(&store, &id)["state"], "none");
    }

    /// Decisions "PR B" (2): with every allowed round used, 22 checks have
    /// open findings (the file keeps `MAX_CHECKS_KEPT`, 24, so this guards
    /// the cap; `cancelled_checks_never_push_out_a_record_an_open_finding_needs`
    /// makes `trim` run); the
    /// builder's fix of all of them must still be resolvable by the next
    /// check (no `finding_unchanged` for a finding whose check record was
    /// trimmed away), and that check passes. The findings are job-level, so
    /// only the check's record tells that the job changed since.
    #[test]
    fn old_findings_stay_resolvable_after_every_extra_round() {
        let store = temp_store("allow-many");
        let id = job(&store);
        for _ in 0..3 {
            check_with_job_finding(&store, &id);
        }
        let max = tectora_core::checksession::MAX_EXTRA_ROUNDS;
        for round in 1..=max {
            store
                .allow_fix_round(&id)
                .unwrap_or_else(|e| panic!("round {round}: {e}"));
            if round < max {
                check_with_job_finding(&store, &id);
            }
        }
        let st = status(&store, &id);
        assert_eq!(st["file"], "ok", "the file reads back");
        assert_eq!(st["state"], "fix", "{:#}", st["cycle"]);
        assert_eq!(st["findings_open"], 22);
        // The builder fixes; the next check resolves every finding.
        ai_change(&store, &id).expect("the AI may fix in the last allowed round");
        let c = store.start_check(&id, CHECKER, "Checking the fix").unwrap();
        assert_eq!(c.earlier.len(), 22);
        let a = answers(&store, &id, &[], true);
        let out = store
            .finish_check(&c.check.check_id, a)
            .unwrap_or_else(|e| panic!("resolving the old findings: {e}"));
        assert_eq!(out.outcome.result, "passed", "{:?}", out.outcome);
        assert_eq!(status(&store, &id)["file"], "ok");
    }

    /// fix-b1 K5 (TEST-001): 22 checks with open job-level findings, then
    /// three checks the user starts and ends: 25 records, more than the
    /// file keeps, so `trim` runs and must drop a cancelled record, never
    /// one an open finding needs (the builder's fix stays resolvable).
    #[test]
    fn cancelled_checks_never_push_out_a_record_an_open_finding_needs() {
        let store = temp_store("trim-cancel");
        let id = job(&store);
        for _ in 0..3 {
            check_with_job_finding(&store, &id);
        }
        let max = tectora_core::checksession::MAX_EXTRA_ROUNDS;
        for round in 1..=max {
            store.allow_fix_round(&id).unwrap();
            if round < max {
                check_with_job_finding(&store, &id);
            }
        }
        for _ in 0..3 {
            store.start_check(&id, CHECKER, "Checking").unwrap();
            store.end_check(&id).unwrap();
        }
        let kept = file_json(&store, &id)["checks"].as_array().unwrap().len();
        assert_eq!(kept, tectora_core::checksession::MAX_CHECKS_KEPT, "trimmed");
        ai_change(&store, &id).expect("AI fix");
        let c = store.start_check(&id, CHECKER, "Checking the fix").unwrap();
        assert_eq!(c.earlier.len(), 22);
        let a = answers(&store, &id, &[], true);
        let out = store
            .finish_check(&c.check.check_id, a)
            .unwrap_or_else(|e| panic!("resolving the old findings: {e}"));
        assert_eq!(out.outcome.result, "passed", "{:?}", out.outcome);
    }

    /// fix-b1 K5 (BUG-201): a dismissed finding keeps its check record
    /// through many cancelled checks, so its Undo never strands it: the
    /// builder's fix can still resolve it.
    #[test]
    fn undo_of_a_dismissal_after_many_cancelled_checks_stays_resolvable() {
        let store = temp_store("undo-trim");
        let id = job(&store);
        check_with_job_finding(&store, &id);
        let f = file_json(&store, &id)["findings"][0]["id"]
            .as_u64()
            .unwrap() as u32;
        store
            .decide_finding(&id, f, Some(DecisionKind::Dismissed))
            .unwrap();
        for _ in 0..tectora_core::checksession::MAX_CHECKS_KEPT {
            store.start_check(&id, CHECKER, "Checking").unwrap();
            store.cancel_check(&id, AI, "Stopped").unwrap();
        }
        store.decide_finding(&id, f, None).unwrap();
        assert_eq!(finding_view(&status(&store, &id), f)["open"], true);
        ai_change(&store, &id).expect("AI fix");
        let c = store.start_check(&id, CHECKER, "Checking the fix").unwrap();
        assert_eq!(c.earlier.len(), 1);
        let a = answers(&store, &id, &[], true);
        let out = store
            .finish_check(&c.check.check_id, a)
            .unwrap_or_else(|e| panic!("resolving the undone finding: {e}"));
        assert_eq!(out.outcome.result, "passed", "{:?}", out.outcome);
    }

    // ----------------------------------------- lost reset, repaired by the user

    /// Decisions "PR B" (1): a Revert all whose check reset was lost leaves
    /// the check open (the AI frozen) with a lasting notice in the status;
    /// the user's End check from the panel applies the reset: the check is
    /// closed as the user's, the reverted cycle's findings are archived, the
    /// notice is gone and the AI may write again.
    ///
    /// The lost write is made by putting a folder in the place of every
    /// temporary file name the atomic write of this job's check file can
    /// pick (`<id>.check.<pid>-<n>.tmp`, `fsio::write_atomic_bytes`): the
    /// rename source cannot be created, even for root. Other files of the
    /// job have other temporary names.
    #[test]
    fn a_lost_revert_all_reset_is_shown_and_repaired_by_end_check() {
        let store = temp_store("lost-revert");
        let id = job(&store);
        // The AI's change that Revert all takes out.
        ai_change(&store, &id).unwrap();
        let since = store.pending_review(&id).unwrap().since_ts_ms;
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        store
            .report_finding(&c.check.check_id, finding(ChecklistItem::Overhang, 0))
            .unwrap();
        let blocked = block_check_writes(&store, &id);
        store
            .revert_review(&id, since, tectora_core::store::USER_ACTOR, None)
            .expect("Revert all answers success");
        unblock(&blocked);
        assert!(
            store.read_check(&id).file().unwrap().open.is_some(),
            "the reset was lost"
        );
        // The notice lasts: another store (the app started again) sees it.
        let again = Store::new(store.dir.clone()).unwrap();
        let st = serde_json::to_value(again.check_status(&id).unwrap()).unwrap();
        assert_eq!(st["notice"]["act"], "reverted", "{st:#}");
        // The user's repair.
        store.end_check(&id).unwrap();
        let st = status(&store, &id);
        assert!(st["notice"].is_null(), "{st:#}");
        assert!(st["open"].is_null());
        let file = file_json(&store, &id);
        assert!(
            file["findings"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["archived"] == true),
            "the reverted cycle's findings are archived as Revert all would: {file:#}"
        );
        ai_change(&store, &id).expect("the AI may write after the repair");
    }

    /// Folders in place of the temporary names of job `id`'s check file
    /// for this process (see the test above).
    fn block_check_writes(store: &Store, id: &str) -> Vec<PathBuf> {
        let pid = std::process::id();
        (0..20_000)
            .map(|n| {
                let p = store
                    .activity_dir()
                    .join(format!("{id}.check.{pid}-{n}.tmp"));
                fs::create_dir_all(p.join("x")).unwrap();
                p
            })
            .collect()
    }

    fn unblock(paths: &[PathBuf]) {
        for p in paths {
            let _ = fs::remove_dir_all(p);
        }
    }

    /// Merge review TEST-006: the user's acts on a damaged check file: a
    /// confirmation of an unsure value goes through (on a fresh file, the
    /// damaged one kept aside), an answer to a finding is `no_such_finding`
    /// (there is none to answer), never `io`.
    #[test]
    fn the_users_acts_on_a_damaged_check_file() {
        let store = temp_store("damaged-acts");
        let (id, _) = job_with_unsure(&store);
        fs::create_dir_all(store.activity_dir()).unwrap();
        fs::write(check_path(&store, &id), b"{ not a check file").unwrap();
        assert_eq!(status(&store, &id)["file"], "damaged");
        let e = store
            .decide_finding(&id, 1, Some(DecisionKind::Confirmed))
            .unwrap_err();
        assert_eq!(code(&e), "no_such_finding", "{e}");
        let st = store
            .confirm_unsure(&id, 4, true)
            .expect("the confirmation of an unsure value");
        assert!(st.unsure.iter().any(|u| u.reading == 4 && u.confirmed));
        assert_eq!(st.file, "ok");
    }
}
