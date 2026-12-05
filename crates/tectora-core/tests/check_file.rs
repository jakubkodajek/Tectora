//! The check session's file `.activity/<id>.check.json` in the store
//! (plan `target/work/check-session/plan.md`, design 1 and 4, acceptance
//! criteria 2, 6 and 9): the write gate for AI actors under the job's lock,
//! the user never gated, lazy expiry, fail-open reading of a hostile file,
//! and the file's life beside the job (trash, restore, ids, copies,
//! bundles).
//!
//! The tests write the check file by hand in the shape the plan fixes
//! (`CheckFile`, `Cycle`, `OpenCheck`, snake_case field names, `format: 1`)
//! and judge the store only by its public API and `StoreError::code()`, so
//! they compile before the check session exists and fail on behaviour.
//! The time is the file's own (`started_ms`, `last_call_ms`): a check made
//! 31 minutes old is the "test clock" of AC 6, no wall-clock wait.
//!
//! Every test sits in `mod check_file` so `cargo test -p tectora-core
//! check_file` runs them (the plan's command).

mod check_file {
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};
    use tectora_core::examples;
    use tectora_core::store::{CheckedSave, Store, StoreError, USER_ACTOR, now_ms};
    use tectora_core::{Project, bundle};

    /// An AI client's actor (not in `RESERVED_ACTORS`).
    const AI: &str = "Claude";
    const MINUTE: u64 = 60_000;

    fn temp_store(name: &str) -> Store {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tectora-check-file-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Store::new(dir).unwrap()
    }

    /// A gable job created by the user (unlogged creation), and its id.
    fn job(store: &Store, name: &str) -> (String, Project) {
        let mut p = examples::find("gable").unwrap().project();
        p.name = name.to_string();
        let id = store.save(None, &p).unwrap();
        let p = store.load(&id).unwrap();
        (id, p)
    }

    /// `p` with every eave one degree steeper: a real change.
    fn changed(p: &Project) -> Project {
        let mut p = p.clone();
        for e in p.parts[0].edges.iter_mut().filter(|e| !e.is_gable()) {
            e.pitch_deg += 1.0;
        }
        p
    }

    fn check_path(store: &Store, id: &str) -> PathBuf {
        store.activity_dir().join(format!("{id}.check.json"))
    }

    fn job_bytes(store: &Store, id: &str) -> Vec<u8> {
        std::fs::read(store.path(id).unwrap()).unwrap()
    }

    /// An open check started `age` ms ago, its last check call `idle` ms ago.
    fn open_check(started_ms: u64, last_call_ms: u64) -> Value {
        json!({
            "seq": 1,
            "check_id": "c1-0123abcd",
            "actor": "Claude (check)",
            "started_ms": started_ms,
            "last_call_ms": last_call_ms,
            "design_digest": "",
            "evidence_digest": "",
            "summary": "Checking the job against its drawings",
            "roof_check": null
        })
    }

    /// A check file in the plan's shape (`CheckFile`, format 1).
    fn check_file(open: Option<Value>, handed_over: bool) -> Value {
        json!({
            "format": 1,
            "next_check": 2,
            "next_finding": 1,
            "cycle": {
                "checks_finished": if handed_over { 3 } else { 0 },
                "extra_rounds": 0,
                "handed_over": handed_over,
                "since_ms": now_ms()
            },
            "open": open,
            "checks": [],
            "findings": [],
            "unsure_confirmed": [],
            "events": []
        })
    }

    fn fresh_open() -> Value {
        let now = now_ms();
        check_file(Some(open_check(now, now)), false)
    }

    fn write_check(store: &Store, id: &str, v: &Value) {
        write_check_bytes(store, id, serde_json::to_vec(v).unwrap().as_slice());
    }

    fn write_check_bytes(store: &Store, id: &str, bytes: &[u8]) {
        std::fs::create_dir_all(store.activity_dir()).unwrap();
        std::fs::write(check_path(store, id), bytes).unwrap();
    }

    fn read_check(store: &Store, id: &str) -> Value {
        let p = check_path(store, id);
        let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        serde_json::from_str(&text).unwrap()
    }

    /// An AI's save of a real change onto the job as it is.
    fn ai_save(store: &Store, id: &str) -> Result<CheckedSave, StoreError> {
        let base = store.load(id).unwrap();
        store.save_as_checked(id, &changed(&base), AI, "Steeper eaves", Some(&base))
    }

    fn assert_saved(r: Result<CheckedSave, StoreError>, what: &str) {
        match r {
            Ok(CheckedSave::Saved { .. }) => {}
            Ok(CheckedSave::Conflict { .. }) => panic!("{what}: conflict"),
            Err(e) => panic!("{what}: refused {} ({e})", e.code()),
        }
    }

    fn assert_refused(r: Result<CheckedSave, StoreError>, code: &str, what: &str) {
        match r {
            Err(e) => assert_eq!(e.code(), code, "{what}: {e}"),
            Ok(_) => panic!("{what}: saved, expected `{code}`"),
        }
    }

    fn cleanup(store: &Store) {
        let _ = std::fs::remove_dir_all(&store.dir);
    }

    // ------------------------------------------------------------ AC 2

    #[test]
    fn an_ai_save_is_refused_check_open_while_a_check_is_open() {
        let store = temp_store("gate-ai");
        let (id, _) = job(&store, "Gate");
        write_check(&store, &id, &fresh_open());
        let bytes = job_bytes(&store, &id);
        let log = store.activity(&id).len();
        assert_refused(ai_save(&store, &id), "check_open", "AI save");
        assert_eq!(job_bytes(&store, &id), bytes, "the job file is unchanged");
        assert_eq!(store.activity(&id).len(), log, "nothing logged");
        cleanup(&store);
    }

    #[test]
    fn the_check_open_refusal_names_who_checks_and_since_when() {
        let store = temp_store("gate-text");
        let (id, _) = job(&store, "Gate text");
        write_check(&store, &id, &fresh_open());
        let e = ai_save(&store, &id).expect_err("refused");
        assert_eq!(e.code(), "check_open");
        assert_eq!(e.id(), Some(id.as_str()));
        let text = e.to_string();
        assert!(text.contains("Claude (check)"), "{text}");
        cleanup(&store);
    }

    #[test]
    fn an_ai_save_without_a_base_is_refused_check_open_too() {
        // `save_as` (no base) goes through the same write funnel.
        let store = temp_store("gate-save-as");
        let (id, p) = job(&store, "Gate save_as");
        write_check(&store, &id, &fresh_open());
        let e = store
            .save_as(Some(id.clone()), &changed(&p), AI, "Steeper eaves")
            .expect_err("refused");
        assert_eq!(e.code(), "check_open", "{e}");
        assert_eq!(store.load(&id).unwrap(), p);
        cleanup(&store);
    }

    #[test]
    fn the_user_is_never_gated_by_an_open_check() {
        let store = temp_store("gate-user");
        let (id, p) = job(&store, "Gate user");
        write_check(&store, &id, &fresh_open());
        // The app's logged save.
        let next = changed(&p);
        assert_saved(
            store.save_as_checked(&id, &next, USER_ACTOR, "My change", Some(&p)),
            "user save",
        );
        assert_eq!(store.load(&id).unwrap(), next);
        // The app's unlogged save.
        let again = changed(&next);
        match store.save_checked(&id, &again, &next) {
            Ok(CheckedSave::Saved { .. }) => {}
            other => panic!("unlogged save: {other:?}"),
        }
        assert_eq!(store.load(&id).unwrap(), again);
        // The check stays open.
        assert!(read_check(&store, &id)["open"].is_object());
        cleanup(&store);
    }

    #[test]
    fn an_open_check_gates_only_its_own_job() {
        let store = temp_store("gate-other");
        let (a, _) = job(&store, "Checked");
        let (b, _) = job(&store, "Other");
        write_check(&store, &a, &fresh_open());
        assert_saved(ai_save(&store, &b), "AI save of another job");
        cleanup(&store);
    }

    #[test]
    fn an_ai_delete_is_refused_check_open_and_the_job_stays() {
        let store = temp_store("gate-delete");
        let (id, _) = job(&store, "Gate delete");
        write_check(&store, &id, &fresh_open());
        let e = store.delete(&id, AI, "Not needed").expect_err("refused");
        assert_eq!(e.code(), "check_open", "{e}");
        assert!(store.exists(&id));
        assert!(check_path(&store, &id).is_file());
        cleanup(&store);
    }

    #[test]
    fn a_handed_over_cycle_refuses_ai_saves_fix_rounds_used_but_not_the_user() {
        let store = temp_store("gate-handed");
        let (id, p) = job(&store, "Handed over");
        write_check(&store, &id, &check_file(None, true));
        let bytes = job_bytes(&store, &id);
        assert_refused(ai_save(&store, &id), "fix_rounds_used", "AI save");
        assert_eq!(job_bytes(&store, &id), bytes);
        let e = store.delete(&id, AI, "Not needed").expect_err("refused");
        assert_eq!(e.code(), "fix_rounds_used", "{e}");
        assert_saved(
            store.save_as_checked(&id, &changed(&p), USER_ACTOR, "My fix", Some(&p)),
            "user save",
        );
        cleanup(&store);
    }

    // ------------------------------------------------------------ AC 6

    /// The `end` of the newest closed check of the file.
    fn last_end(v: &Value) -> Value {
        v["checks"]
            .as_array()
            .and_then(|c| c.last())
            .map(|c| c["end"].clone())
            .unwrap_or(Value::Null)
    }

    #[test]
    fn a_check_idle_for_31_minutes_expires_and_the_ai_save_goes_through() {
        let store = temp_store("expire-idle");
        let (id, _) = job(&store, "Idle");
        let now = now_ms();
        write_check(
            &store,
            &id,
            &check_file(
                Some(open_check(now - 40 * MINUTE, now - 31 * MINUTE)),
                false,
            ),
        );
        assert_saved(ai_save(&store, &id), "AI save after 31 idle minutes");
        let v = read_check(&store, &id);
        assert!(v["open"].is_null(), "{v:#}");
        assert_eq!(last_end(&v), "expired", "{v:#}");
        // An expired check does not count as a check of the cycle.
        assert_eq!(v["cycle"]["checks_finished"], 0, "{v:#}");
        cleanup(&store);
    }

    #[test]
    fn a_check_idle_for_29_minutes_still_gates() {
        let store = temp_store("expire-not-yet");
        let (id, _) = job(&store, "Not idle");
        let now = now_ms();
        write_check(
            &store,
            &id,
            &check_file(
                Some(open_check(now - 29 * MINUTE, now - 29 * MINUTE)),
                false,
            ),
        );
        assert_refused(ai_save(&store, &id), "check_open", "AI save");
        cleanup(&store);
    }

    #[test]
    fn a_check_older_than_two_hours_expires_even_when_it_was_called_lately() {
        let store = temp_store("expire-max");
        let (id, _) = job(&store, "Old");
        let now = now_ms();
        write_check(
            &store,
            &id,
            &check_file(Some(open_check(now - 121 * MINUTE, now - MINUTE)), false),
        );
        assert_saved(ai_save(&store, &id), "AI save of a 2 h old check");
        assert_eq!(last_end(&read_check(&store, &id)), "expired");
        cleanup(&store);
    }

    #[test]
    fn a_check_whose_last_call_is_a_day_in_the_future_counts_as_expired() {
        // A clock ahead on a shared folder must not lock the job for a day.
        let store = temp_store("expire-ahead");
        let (id, _) = job(&store, "Ahead");
        let day = 24 * 60 * MINUTE;
        let now = now_ms();
        write_check(
            &store,
            &id,
            &check_file(Some(open_check(now + day, now + day)), false),
        );
        assert_saved(ai_save(&store, &id), "AI save");
        assert_eq!(last_end(&read_check(&store, &id)), "expired");
        cleanup(&store);
    }

    // ------------------------------------------------------------ AC 9

    /// Every hostile check file reads as no check: an AI save goes
    /// through, nothing panics, and the file is never "repaired" into an
    /// open check.
    fn assert_reads_as_no_check(store: &Store, id: &str, what: &str) {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ai_save(store, id)));
        match r {
            Ok(r) => assert_saved(r, what),
            Err(_) => panic!("{what}: panicked"),
        }
    }

    #[test]
    fn a_damaged_check_file_reads_as_no_check() {
        let store = temp_store("hostile-damaged");
        let (id, _) = job(&store, "Damaged");
        for (what, bytes) in [
            ("garbage", b"\x00\xffnot json at all{{{".to_vec()),
            (
                "truncated",
                br#"{"format":1,"open":{"seq":1,"check_id":"c1-"#.to_vec(),
            ),
            ("not an object", b"[1,2,3]".to_vec()),
            ("empty", Vec::new()),
            ("NaN literal", {
                let mut v = fresh_open();
                v["open"]["last_call_ms"] = json!("__NAN__");
                serde_json::to_string(&v)
                    .unwrap()
                    .replace("\"__NAN__\"", "NaN")
                    .into_bytes()
            }),
            ("number overflow", {
                let mut v = fresh_open();
                v["cycle"]["since_ms"] = json!("__BIG__");
                serde_json::to_string(&v)
                    .unwrap()
                    .replace("\"__BIG__\"", "1e999")
                    .into_bytes()
            }),
            ("negative counter", {
                let mut v = fresh_open();
                v["next_check"] = json!(-5);
                serde_json::to_vec(&v).unwrap()
            }),
        ] {
            write_check_bytes(&store, &id, &bytes);
            assert_reads_as_no_check(&store, &id, what);
        }
        cleanup(&store);
    }

    #[test]
    fn a_check_file_over_its_size_limit_reads_as_no_check() {
        // 3 MiB: a valid open check padded with whitespace past
        // MAX_CHECK_FILE (2 MiB).
        let store = temp_store("hostile-size");
        let (id, _) = job(&store, "Large");
        let mut text = serde_json::to_string(&fresh_open()).unwrap();
        text.push_str(&" ".repeat(3 * 1024 * 1024));
        write_check_bytes(&store, &id, text.as_bytes());
        assert_reads_as_no_check(&store, &id, "3 MiB file");
        cleanup(&store);
    }

    #[test]
    fn a_check_file_with_10000_findings_reads_as_no_check() {
        let store = temp_store("hostile-findings");
        let (id, _) = job(&store, "Many findings");
        let mut v = fresh_open();
        let finding = json!({
            "id": 1, "check": 1, "ts_ms": 0, "actor": "Claude (check)", "source": "checker",
            "checklist": "overhang", "about": null, "severity": "error", "summary": "x",
            "detail": "", "target": { "was": {} }, "drawing": null, "expected": null,
            "actual": null, "unit": null, "decision": null, "recheck": null, "archived": false
        });
        v["findings"] = Value::Array((0..10_000).map(|_| finding.clone()).collect());
        write_check(&store, &id, &v);
        assert_reads_as_no_check(&store, &id, "10 000 findings");
        cleanup(&store);
    }

    #[test]
    fn a_check_file_with_a_one_megabyte_text_reads_as_no_check() {
        let store = temp_store("hostile-text");
        let (id, _) = job(&store, "Long text");
        let mut v = fresh_open();
        v["open"]["summary"] = json!("x".repeat(1024 * 1024));
        write_check(&store, &id, &v);
        assert_reads_as_no_check(&store, &id, "1 MB summary");
        cleanup(&store);
    }

    #[cfg(unix)]
    #[test]
    fn a_check_file_that_is_a_symlink_reads_as_no_check() {
        let store = temp_store("hostile-link");
        let (id, _) = job(&store, "Linked");
        let elsewhere = store.dir.join("elsewhere.json");
        let target = serde_json::to_vec(&fresh_open()).unwrap();
        std::fs::write(&elsewhere, &target).unwrap();
        std::fs::create_dir_all(store.activity_dir()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, check_path(&store, &id)).unwrap();
        assert_reads_as_no_check(&store, &id, "symlink");
        // Never written through the link.
        assert_eq!(std::fs::read(&elsewhere).unwrap(), target);
        cleanup(&store);
    }

    #[test]
    fn a_check_file_of_a_newer_format_reads_as_no_check_and_is_left_alone() {
        let store = temp_store("hostile-format");
        let (id, _) = job(&store, "Newer");
        let mut v = fresh_open();
        v["format"] = json!(99);
        write_check(&store, &id, &v);
        let bytes = std::fs::read(check_path(&store, &id)).unwrap();
        assert_reads_as_no_check(&store, &id, "format 99");
        assert_eq!(
            std::fs::read(check_path(&store, &id)).unwrap(),
            bytes,
            "a newer Tectora's file is not overwritten"
        );
        cleanup(&store);
    }

    // ------------------------------------------------- the file's life

    #[test]
    fn delete_moves_the_check_file_to_the_trash_and_restore_brings_it_back() {
        let store = temp_store("life-trash");
        let (id, _) = job(&store, "Trashed");
        write_check(&store, &id, &check_file(None, false));
        let bytes = std::fs::read(check_path(&store, &id)).unwrap();
        // The user deletes (never gated).
        let entry = store.delete(&id, USER_ACTOR, "Not needed").unwrap();
        assert!(
            !check_path(&store, &id).exists(),
            "left behind in .activity"
        );
        let in_trash = store.trash_dir().join(&entry.entry).join("check.json");
        assert_eq!(std::fs::read(&in_trash).unwrap(), bytes);
        let back = store.restore(&entry.entry).unwrap();
        assert_eq!(std::fs::read(check_path(&store, &back)).unwrap(), bytes);
        cleanup(&store);
    }

    #[test]
    fn a_new_job_never_takes_an_id_whose_check_file_is_left_over() {
        let store = temp_store("life-ids");
        let name = "Leftover";
        let candidate = store.new_id(name);
        write_check(&store, &candidate, &fresh_open());
        let mut p = examples::find("gable").unwrap().project();
        p.name = name.to_string();
        let id = store.save(None, &p).unwrap();
        assert_ne!(id, candidate, "the new job adopted a leftover check file");
        assert_ne!(store.new_id(name), candidate);
        cleanup(&store);
    }

    #[test]
    fn a_copy_of_a_job_does_not_carry_its_check_file() {
        let store = temp_store("life-copy");
        let (id, p) = job(&store, "Original");
        write_check(&store, &id, &check_file(None, true));
        let copy = store
            .copy_job(&id, &p, true, Some((USER_ACTOR, "Copy")))
            .unwrap();
        assert_ne!(copy, id);
        assert!(!check_path(&store, &copy).exists());
        // The copy is not handed over: an AI may change it.
        assert_saved(ai_save(&store, &copy), "AI save of the copy");
        cleanup(&store);
    }

    #[test]
    fn a_bundle_does_not_carry_the_check_file() {
        let store = temp_store("life-bundle");
        let (id, _) = job(&store, "Bundled");
        let mut v = check_file(None, false);
        v["events"] = json!([{ "ts_ms": 1, "actor": "Claude (check)", "kind": "check_started",
                               "check": 1, "summary": "BUNDLE-MARKER-7f3a" }]);
        write_check(&store, &id, &v);
        let dest: &Path = &store.dir.join("out.tectorajob");
        bundle::export(&store, &id, dest).unwrap();
        let bytes = std::fs::read(dest).unwrap();
        let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        assert!(!has(b"check.json"), "the bundle lists a check file");
        let other = temp_store("life-bundle-in");
        let imported = bundle::import(&other, dest).unwrap();
        assert!(!check_path(&other, &imported).exists());
        cleanup(&store);
        cleanup(&other);
    }

    // ------------------------------------------------ fix round 1

    /// fix-r1 F1 (TEST-001, ARCH-001): a whole cycle of three checks whose
    /// findings carry every text at its character limit in 4-byte
    /// characters (as an MCP client may send them) leaves a file that
    /// reads back handed over: the gate holds, nothing is lost. A report
    /// the file has no room for is refused `finding_limit`, never dropped.
    #[test]
    fn a_cycle_at_every_text_limit_reads_back_handed_over() {
        use tectora_core::checksession::*;
        let store = temp_store("limits-cycle");
        let (id, p) = job(&store, "Limits");
        let house = "\u{1F3E0}";
        let mut refused = Vec::new();
        for round in 0..3 {
            let started = store
                .start_check(&id, "Claude (check)", &house.repeat(500))
                .unwrap();
            let h = started.check.check_id.clone();
            for _ in 0..MAX_FINDINGS_PER_CHECK {
                let r = store.report_finding(
                    &h,
                    NewFinding {
                        severity: Severity::Error,
                        checklist: ChecklistItem::Outline,
                        summary: house.repeat(500),
                        detail: house.repeat(2000),
                        about: Some(house.repeat(64)),
                        target: FindingTarget {
                            part: Some(0),
                            wall: Some(0),
                            ..FindingTarget::default()
                        },
                        drawing: Some(DrawingRef {
                            file: house.repeat(255),
                            page: 9999,
                            at_sheet_mm: Some([-99_999.123_456_789, 99_999.123_456_789]),
                        }),
                        expected: Some(-99_999.123_456_789),
                        actual: Some(99_999.123_456_789),
                        unit: Some(Unit::M),
                    },
                );
                if let Err(e) = r {
                    assert_eq!(e.code, "finding_limit", "round {round}: {e}");
                    refused.push(round);
                    break;
                }
            }
            let checklist = CHECKLIST
                .iter()
                .map(|&item| ChecklistAnswer {
                    item,
                    result: if item == ChecklistItem::Outline {
                        AnswerResult::Finding
                    } else {
                        AnswerResult::Ok
                    },
                    note: house.repeat(1000),
                    sheet: None,
                    dimensions: Vec::new(),
                    counted: Some(Counted {
                        dormers: p.dormers.len() as u32,
                        windows: p.windows.len() as u32,
                        chimneys: p.chimneys.len() as u32,
                    }),
                })
                .collect();
            let earlier: Vec<u32> = started.earlier.iter().map(|f| f.finding.id).collect();
            let out = store
                .finish_check(
                    &h,
                    FinishInput {
                        summary: house.repeat(500),
                        checklist,
                        readings: Vec::new(),
                        rechecked: earlier
                            .iter()
                            .map(|&finding| RecheckAnswer {
                                finding,
                                resolved: false,
                                note: house.repeat(1000),
                            })
                            .collect(),
                    },
                )
                .unwrap();
            assert_eq!(out.outcome.result, "findings");
            let bytes = std::fs::metadata(check_path(&store, &id)).unwrap().len();
            assert!(bytes < MAX_CHECK_FILE, "round {round}: {bytes} bytes");
            assert!(
                store.read_check(&id).file().is_some(),
                "round {round}: the file reads back"
            );
        }
        assert_eq!(refused, vec![2], "only the third check runs out of room");
        let status = store.check_status(&id).unwrap();
        assert_eq!(status.state, "handed_over");
        assert_eq!(
            status.findings_open,
            status.findings.iter().filter(|f| f.open).count()
        );
        assert_refused(
            ai_save(&store, &id),
            "fix_rounds_used",
            "AI save after the hand-over",
        );
        cleanup(&store);
    }

    /// fix-r1 F9 (TEST-006): the `check_open` refusal says since when, in
    /// minutes.
    #[test]
    fn the_check_open_refusal_says_for_how_many_minutes() {
        let store = temp_store("gate-minutes");
        let (id, _) = job(&store, "Gate minutes");
        let now = now_ms();
        write_check(
            &store,
            &id,
            &check_file(Some(open_check(now - 12 * MINUTE, now)), false),
        );
        let text = ai_save(&store, &id).expect_err("refused").to_string();
        assert!(text.contains("since 12 min"), "{text}");
        cleanup(&store);
    }

    /// fix-r1 F9 (TEST-006): no entry of a bundle carries the check file's
    /// content, under any name (the entries are compressed, so they are
    /// read one by one).
    #[test]
    fn no_entry_of_a_bundle_carries_the_check_events() {
        use std::io::Read;
        let store = temp_store("life-bundle-entries");
        let (id, _) = job(&store, "Bundled entries");
        let mut v = check_file(None, false);
        v["events"] = json!([{ "ts_ms": 1, "actor": "Claude (check)", "kind": "check_started",
                               "check": 1, "summary": "BUNDLE-MARKER-7f3a" }]);
        write_check(&store, &id, &v);
        let dest: &Path = &store.dir.join("out.tectorajob");
        bundle::export(&store, &id, dest).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(dest).unwrap()).unwrap();
        assert!(!zip.is_empty());
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).unwrap();
            let name = format!("{:?}", entry.name());
            let mut text = Vec::new();
            entry.read_to_end(&mut text).unwrap();
            assert!(
                !text.windows(18).any(|w| w == b"BUNDLE-MARKER-7f3a"),
                "{name} carries the check events"
            );
        }
        cleanup(&store);
    }
}
