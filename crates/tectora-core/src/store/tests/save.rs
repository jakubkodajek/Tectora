//! Loading, checked saves and newer file formats.

use super::*;

/// Audit 2026-11-22 ARCH-504 item 1 (ARCH-403 item 3): a checked save
/// reads the job file once, under its lock, not once more to write it.
#[test]
fn a_checked_save_reads_the_job_file_once() {
    let store = temp_store("reads");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let reads = |f: &dyn Fn()| {
        JOB_READS.with(|n| n.set(0));
        f();
        JOB_READS.with(|n| n.get())
    };
    let mut p = project.clone();
    p.notes = "one".into();
    let n = reads(&|| {
        store
            .save_as_checked(&id, &p, "claude", "One.", Some(&project))
            .unwrap();
    });
    assert_eq!(n, 1, "a logged save");
    let mut q = p.clone();
    q.notes = "two".into();
    let n = reads(&|| {
        store.save_checked(&id, &q, &p).unwrap();
    });
    assert_eq!(n, 1, "the app's save");
    // A newer file is still refused, also by a save that does not load.
    let newer = q.to_json().unwrap().replacen(
        &format!("\"schema_version\": {}", crate::model::SCHEMA_VERSION),
        "\"schema_version\": 999",
        1,
    );
    assert!(newer.contains("999"));
    fs::write(store.path(&id).unwrap(), &newer).unwrap();
    assert_eq!(
        store.save(Some(id.clone()), &q).unwrap_err().code(),
        "newer_format"
    );
    assert_eq!(
        store.save_checked(&id, &q, &q).unwrap_err().code(),
        "newer_format"
    );
    assert_eq!(fs::read_to_string(store.path(&id).unwrap()).unwrap(), newer);
    let _ = fs::remove_dir_all(&store.dir);
}

/// The project as the editor sends it back as the base of a checked
/// save: through JSON, as the UI holds it.
fn through_json(p: &Project) -> Project {
    serde_json::from_str(&serde_json::to_string(p).unwrap()).unwrap()
}

#[test]
fn a_checked_save_never_overwrites_an_outside_save_made_after_its_base() {
    // An MCP save landing between the editor's read and its write was
    // overwritten by the editor's copy (recheck-ce84f6d, new problem 1).
    let store = temp_store("checked");
    let base = examples::find("hip").unwrap().project();
    let id = store.save(None, &base).unwrap();
    let base = through_json(&store.load(&id).unwrap());

    // The AI saves wall 3 at 41 degrees.
    let mut ai = base.clone();
    ai.parts[0].edges[2].pitch_deg = 41.0;
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI B")
        .unwrap();

    // The editor, still on the old base, saves its overhang edit.
    let mut mine = base.clone();
    mine.parts[0].edges[0].overhang = 0.77;
    match store.save_checked(&id, &mine, &base).unwrap() {
        CheckedSave::Conflict { current } => assert_eq!(*current, ai),
        other => panic!("expected a conflict, got {other:?}"),
    }
    assert_eq!(store.load(&id).unwrap(), ai, "the AI's save is kept");

    // Against the current file as base, the save goes through.
    let current = through_json(&ai);
    let mut merged = mine.clone();
    merged.parts[0].edges[2].pitch_deg = 41.0;
    assert_eq!(
        store.save_checked(&id, &merged, &current).unwrap(),
        CheckedSave::Saved {
            id: id.clone(),
            repaired: false
        }
    );
    assert_eq!(store.load(&id).unwrap(), merged);
    // The editor's own save is still not logged as a change.
    assert_eq!(store.activity(&id).len(), 1);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_checked_save_repairs_a_missing_or_damaged_file_and_refuses_a_newer_one() {
    let store = temp_store("checked-repair");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut mine = p.clone();
    mine.parts[0].edges[0].overhang = 0.9;
    // Deleted outside the app: written again (as an unchecked save is).
    fs::remove_file(store.path(&id).unwrap()).unwrap();
    assert!(matches!(
        store.save_checked(&id, &mine, &p).unwrap(),
        CheckedSave::Saved { .. }
    ));
    assert_eq!(store.load(&id).unwrap(), mine);
    // Damaged: repaired with the editor's good copy (ERR-018).
    fs::write(store.path(&id).unwrap(), "{ not json").unwrap();
    assert!(matches!(
        store.save_checked(&id, &mine, &p).unwrap(),
        CheckedSave::Saved { .. }
    ));
    assert_eq!(store.load(&id).unwrap(), mine);
    // Made too deep to open by another program (40 objects, then 40
    // arrays): repaired the same way, no deep key left (ARCH-1302).
    for deep in [nested_objects(40), nested(40)] {
        let mut v = serde_json::to_value(&p).unwrap();
        v["crm"] = deep;
        fs::write(store.path(&id).unwrap(), v.to_string()).unwrap();
        assert_eq!(store.load(&id).unwrap_err().code(), "too_many");
        assert!(matches!(
            store.save_checked(&id, &mine, &p).unwrap(),
            CheckedSave::Saved { .. }
        ));
        assert_eq!(store.load(&id).unwrap(), mine);
        let text = fs::read_to_string(store.path(&id).unwrap()).unwrap();
        assert!(!text.contains("crm"), "{text}");
    }
    // Saved by a newer Tectora: refused, file kept.
    let newer = format!(
        "{{\"schema_version\": {}, \"name\": \"x\"}}",
        crate::model::SCHEMA_VERSION + 1
    );
    fs::write(store.path(&id).unwrap(), &newer).unwrap();
    assert_eq!(
        store.save_checked(&id, &mine, &p).unwrap_err().code(),
        "newer_format"
    );
    assert_eq!(fs::read_to_string(store.path(&id).unwrap()).unwrap(), newer);
    assert_eq!(
        store.save_checked("../x", &mine, &p).unwrap_err().code(),
        "invalid_id"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_logged_save_checked_against_its_base_refuses_an_edit_saved_meanwhile() {
    // MCP side: the app saved the user's edit after the tool loaded the job.
    let store = temp_store("checked-as");
    let base = examples::find("hip").unwrap().project();
    let id = store.save(None, &base).unwrap();
    let mut user = base.clone();
    user.parts[0].edges[0].overhang = 0.9;
    store.save(Some(id.clone()), &user).unwrap();
    let mut ai = base.clone();
    ai.parts[0].edges[2].pitch_deg = 41.0;
    match store
        .save_as_checked(&id, &ai, "claude", "AI", Some(&base))
        .unwrap()
    {
        CheckedSave::Conflict { current } => assert_eq!(*current, user),
        other => panic!("expected a conflict, got {other:?}"),
    }
    assert_eq!(store.load(&id).unwrap(), user);
    assert!(store.activity(&id).is_empty(), "nothing logged");
    // Against the current file it saves and logs.
    let mut merged = user.clone();
    merged.parts[0].edges[2].pitch_deg = 41.0;
    assert_eq!(
        store
            .save_as_checked(&id, &merged, "claude", "AI", Some(&user))
            .unwrap(),
        CheckedSave::Saved {
            id: id.clone(),
            repaired: false
        }
    );
    assert_eq!(store.load(&id).unwrap(), merged);
    assert_eq!(store.activity(&id)[0].before.as_ref(), Some(&user));
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_file_saved_by_a_newer_tectora_is_neither_read_nor_overwritten() {
    // ERR-010: on a shared folder an older app must not write its stale
    // copy over a colleague's newer file.
    let store = temp_store("newer");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let newer =
        r#"{"schema_version": 99, "name": "x", "job": {"customer": "Newer"}, "future_field": 1}"#;
    fs::write(store.dir.join(format!("{id}.tectora")), newer).unwrap();
    let e = store.load(&id).unwrap_err();
    assert_eq!(e.code(), "newer_format");
    assert_eq!(e.id(), Some(id.as_str()));
    assert_eq!(
        store.save(Some(id.clone()), &p).unwrap_err().code(),
        "newer_format"
    );
    assert_eq!(
        store
            .save_as(Some(id.clone()), &p, "claude", "edit")
            .unwrap_err()
            .code(),
        "newer_format"
    );
    assert!(
        store.activity(&id).is_empty(),
        "nothing logged for a refused save"
    );
    assert_eq!(
        fs::read_to_string(store.dir.join(format!("{id}.tectora"))).unwrap(),
        newer
    );
    // A damaged file can still be replaced (that is how it is repaired).
    fs::write(store.dir.join(format!("{id}.tectora")), "{").unwrap();
    store.save(Some(id.clone()), &p).unwrap();
    assert_eq!(store.load(&id).unwrap(), p);
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-1402: a newer file serde cannot parse (nested over its limit,
/// cut short by a sync, or over the size limit) is still known as newer
/// by its top-level `schema_version`, and is neither read nor written.
#[test]
fn a_newer_file_that_does_not_parse_is_still_refused_as_newer() {
    let store = temp_store("newer-deep");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut ai = p.clone();
    ai.parts[0].edges[0].overhang = 0.8;
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI")
        .unwrap();
    let p = ai;
    let path = store.path(&id).unwrap();
    let v = crate::model::SCHEMA_VERSION + 1;
    let deep = format!(
        "{{\"schema_version\": {v}, \"name\": \"x\", \"crm\": {}{}}}",
        "[".repeat(130),
        "]".repeat(130)
    );
    let cut = deep[..deep.len() / 2].to_string();
    let mut big = format!("\u{feff}{{ \"schema_version\" : {v}.0, \"pad\": \"");
    big.push_str(&"x".repeat(MAX_JOB_FILE as usize + 10));
    big.push_str("\"}");
    for text in [&deep, &cut, &big] {
        fs::write(&path, text).unwrap();
        assert_eq!(store.load(&id).unwrap_err().code(), "newer_format");
        let (_, broken) = store.scan().unwrap();
        assert_eq!(broken[0].code, "newer_format", "{broken:?}");
        let mut mine = p.clone();
        mine.parts[0].edges[0].overhang = 0.9;
        assert_eq!(
            store.save_checked(&id, &mine, &p).unwrap_err().code(),
            "newer_format"
        );
        assert_eq!(
            store.save(Some(id.clone()), &mine).unwrap_err().code(),
            "newer_format"
        );
        assert_eq!(
            store
                .save_as(Some(id.clone()), &mine, "claude", "edit")
                .unwrap_err()
                .code(),
            "newer_format"
        );
        assert_eq!(
            store.revert_last(&id, USER_ACTOR, None).unwrap_err().code(),
            "newer_format"
        );
        assert!(fs::read(&path).unwrap() == text.as_bytes(), "file kept");
    }
    // Only the top level counts: in a string or one level down it is
    // data, and a damaged file of today's format is still repaired.
    for text in [
        format!(
            "{{\"note\": \"\\\"schema_version\\\": {v}\", \"crm\": {}",
            "[".repeat(130)
        ),
        format!(
            "{{\"crm\": {{\"schema_version\": {v}}}, \"x\": {}",
            "[".repeat(130)
        ),
        format!("{{\"schema_version\": 1, \"crm\": {}", "[".repeat(130)),
    ] {
        fs::write(&path, &text).unwrap();
        assert_eq!(
            store.load(&id).unwrap_err().code(),
            "unreadable",
            "{text:.60}"
        );
        let mut mine = p.clone();
        mine.parts[0].edges[0].overhang = 0.7;
        assert!(matches!(
            store.save_checked(&id, &mine, &p).unwrap(),
            CheckedSave::Saved { .. }
        ));
        assert_eq!(store.load(&id).unwrap(), mine);
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// HUNT-1402: an earlier version in the log outside today's limits has
/// its own refusal, not "damaged, restore from a backup", and the job
/// is not touched.
#[test]
fn a_history_version_outside_the_limits_is_refused_with_its_own_code() {
    let store = temp_store("revert-limits");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut ai = p.clone();
    ai.parts[0].edges[0].overhang = 0.8;
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI")
        .unwrap();
    let log = store.activity_path(&id).unwrap();
    let lines: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| {
            let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
            v["before"]["parts"][0]["edges"][0]["start"]["x"] = serde_json::json!(1e9);
            v.to_string()
        })
        .collect();
    fs::write(&log, lines.join("\n") + "\n").unwrap();
    // Revert all writes the review's baseline, not the log's version
    // (ADR 0007): it is the earlier version outside the limits here.
    out_of_limits_baseline(&store, &id);
    let ts = store.activity(&id)[0].ts_ms;
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let e = store.revert_to(&id, ts, USER_ACTOR, None).unwrap_err();
    assert_eq!(e.code(), "revert_out_of_limits", "{e}");
    assert_eq!(e.id(), Some(id.as_str()));
    assert!(e.detail().is_some_and(|d| !d.is_empty()));
    assert!(e.to_string().contains("unchanged"), "{e}");
    assert_eq!(
        store.revert_last(&id, USER_ACTOR, None).unwrap_err().code(),
        "revert_out_of_limits"
    );
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    assert_eq!(store.activity(&id).len(), 1, "nothing logged");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Puts a number outside the limits into the review baseline of `id`,
/// as a hand-edited `.baseline.json` could hold.
fn out_of_limits_baseline(store: &Store, id: &str) {
    let path = store.baseline_path(id).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v["baseline"]["project"]["parts"][0]["edges"][0]["start"]["x"] = serde_json::json!(1e9);
    fs::write(&path, v.to_string()).unwrap();
}

/// Audit 2026-11-23 ERR-1502: a save or a revert that writes over a
/// file another program made unreadable says so (`repaired`), and a
/// missing or good file is not called replaced.
#[test]
fn a_write_over_an_unreadable_file_says_it_replaced_it() {
    let store = temp_store("repaired");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let path = store.path(&id).unwrap();
    let mut mine = p.clone();
    mine.parts[0].edges[0].overhang = 0.9;
    let repaired = |r: CheckedSave| match r {
        CheckedSave::Saved { repaired, .. } => repaired,
        other => panic!("expected saved, got {other:?}"),
    };
    // A good file and a missing one: nothing replaced.
    assert!(!repaired(store.save_checked(&id, &mine, &p).unwrap()));
    fs::remove_file(&path).unwrap();
    assert!(!repaired(store.save_checked(&id, &mine, &mine).unwrap()));
    // Cut short, and nested 40 deep by another program: replaced.
    let good = fs::read_to_string(&path).unwrap();
    fs::write(&path, &good[..good.len() / 2]).unwrap();
    assert_eq!(store.load(&id).unwrap_err().code(), "unreadable");
    assert!(repaired(store.save_checked(&id, &mine, &mine).unwrap()));
    let mut v = serde_json::to_value(&mine).unwrap();
    v["crm"] = nested_objects(40);
    fs::write(&path, v.to_string()).unwrap();
    assert_eq!(store.load(&id).unwrap_err().code(), "too_many");
    assert!(repaired(store.save_checked(&id, &mine, &mine).unwrap()));
    // An MCP save over a cut file says it too.
    fs::write(&path, &good[..good.len() / 2]).unwrap();
    assert!(repaired(
        store
            .save_as_checked(&id, &p, "claude", "AI", None)
            .unwrap()
    ));

    // A revert over a cut file restores from the history and says so;
    // over a readable one it does not.
    let mut ai = p.clone();
    ai.parts[0].edges[0].pitch_deg = 35.0;
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI pitch")
        .unwrap();
    let r = store
        .revert_last_reported(&id, USER_ACTOR, None, None)
        .unwrap();
    assert!(!r.repaired);
    assert_eq!((r.undone, r.undone_ai), (1, 1));
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI pitch again")
        .unwrap();
    let good = fs::read_to_string(&path).unwrap();
    fs::write(&path, &good[..good.len() / 2]).unwrap();
    let r = store
        .revert_last_reported(&id, USER_ACTOR, None, None)
        .unwrap();
    assert!(r.repaired);
    assert_eq!(store.load(&id).unwrap(), r.project);
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI pitch third")
        .unwrap();
    let ts = store.activity(&id).last().unwrap().ts_ms;
    let good = fs::read_to_string(&path).unwrap();
    fs::write(&path, &good[..good.len() / 2]).unwrap();
    assert!(
        store
            .revert_to_counted(&id, ts, USER_ACTOR, None)
            .unwrap()
            .repaired
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 ARCH-1503: an earlier version outside the limits
/// while the job file cannot be read has its own code, which does not
/// call the job fine, and nothing is written.
#[test]
fn an_out_of_limits_revert_over_a_damaged_file_does_not_call_it_fine() {
    let store = temp_store("revert-limits-damaged");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let mut ai = p.clone();
    ai.parts[0].edges[0].overhang = 0.8;
    store
        .save_as(Some(id.clone()), &ai, "claude", "AI")
        .unwrap();
    let log = store.activity_path(&id).unwrap();
    let lines: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| {
            let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
            v["before"]["parts"][0]["edges"][0]["start"]["x"] = serde_json::json!(1e9);
            v.to_string()
        })
        .collect();
    fs::write(&log, lines.join("\n") + "\n").unwrap();
    // Revert all writes the review's baseline, not the log's version
    // (ADR 0007): it is the earlier version outside the limits here.
    out_of_limits_baseline(&store, &id);
    let path = store.path(&id).unwrap();
    let good = fs::read_to_string(&path).unwrap();
    fs::write(&path, &good[..good.len() / 2]).unwrap();
    let file = fs::read(&path).unwrap();
    let ts = store.activity(&id)[0].ts_ms;
    for e in [
        store.revert_to(&id, ts, USER_ACTOR, None).unwrap_err(),
        store.revert_last(&id, USER_ACTOR, None).unwrap_err(),
    ] {
        assert_eq!(e.code(), "revert_out_of_limits_damaged", "{e}");
        assert_eq!(e.id(), Some(id.as_str()));
        assert!(e.detail().is_some_and(|d| !d.is_empty()));
        assert!(!e.to_string().contains("unchanged"), "{e}");
        assert!(e.to_string().contains("cannot be read"), "{e}");
    }
    assert_eq!(fs::read(&path).unwrap(), file);
    assert_eq!(store.activity(&id).len(), 1, "nothing logged");
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn newer_format_scan_reads_only_top_level_keys() {
    let v = crate::model::SCHEMA_VERSION + 1;
    assert_eq!(
        scan_version(format!("{{\"schema_version\":{v}").as_bytes()),
        Some(u64::from(v))
    );
    assert_eq!(
        scan_version(
            format!("\u{feff} {{\"a\":[1,{{\"schema_version\":99}}],\"schema_version\": {v} ,")
                .as_bytes()
        ),
        Some(u64::from(v))
    );
    assert_eq!(
        scan_version(b"{\"a\":\"schema_version\",\"b\":\"\\\\\"}"),
        None
    );
    assert_eq!(scan_version(b"[{\"schema_version\":99}]"), None);
    assert_eq!(scan_version(b"{\"schema_version\":\"99\"}"), None);
    assert_eq!(
        scan_version(b"{\"schema_version\":2,\"schema_version\":7}"),
        Some(7)
    );
}

/// TEST-1501: a newer Tectora's file cut by a sync inside a multi-byte
/// character (any Czech name) is not UTF-8: still refused as newer on
/// open and on save, and the file is kept (`newer_format_head` on
/// `unreadable`).
#[test]
fn t1601_a_newer_file_cut_inside_a_character_is_refused_as_newer() {
    let store = temp_store("t1601");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let path = store.path(&id).unwrap();
    let v = crate::model::SCHEMA_VERSION + 1;
    let text = format!("{{\"schema_version\": {v}, \"name\": \"Střecha\", \"notes\": \"ř\"}}");
    let bytes = text.as_bytes();
    let at = text.find("ř\"}").unwrap() + 1; // inside the two bytes of the last "ř"
    let cut = &bytes[..at];
    assert!(std::str::from_utf8(cut).is_err());
    fs::write(&path, cut).unwrap();
    assert_eq!(store.load(&id).unwrap_err().code(), "newer_format");
    let mut mine = p.clone();
    mine.notes = "mine".into();
    assert_eq!(
        store.save(Some(id.clone()), &mine).unwrap_err().code(),
        "newer_format"
    );
    assert_eq!(
        store.save_checked(&id, &mine, &p).unwrap_err().code(),
        "newer_format"
    );
    assert_eq!(fs::read(&path).unwrap(), cut);
    assert_eq!(newer_format_of(&path), Some(u64::from(v)));
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-1501: the scan steps over escaped quotes in a string before
/// the version, and takes the largest of duplicate keys in either order.
#[test]
fn t1602_scan_version_steps_over_escaped_quotes() {
    assert_eq!(
        scan_version(br#"{"name":"a \" b","schema_version":99,"x":[[["#),
        Some(99)
    );
    assert_eq!(
        scan_version(br#"{"schema_version":7,"schema_version":2,"x":["#),
        Some(7)
    );
    assert_eq!(
        scan_version(br#"{"schema_version":2,"schema_version":7,"x":["#),
        Some(7)
    );
}

/// Audit 2026-11-23 ARCH-1502: every spelling of a newer version is
/// newer on both paths (text serde parses, and text it cannot: nested
/// over its limit), and the app's save leaves the file as it is.
#[test]
fn newer_spellings_are_refused_on_open_and_on_save() {
    let store = temp_store("newer-spellings");
    let p = examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let path = store.path(&id).unwrap();
    let good: serde_json::Value = serde_json::from_str(&p.to_json().unwrap()).unwrap();
    let body = good
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| *k != "schema_version");
    let rest: String = body
        .map(|(k, v)| format!(",{}:{v}", serde_json::Value::String(k.clone())))
        .collect();
    let deep = format!(",\"crm\":{}{}", "[".repeat(300), "]".repeat(300));
    let mine = {
        let mut m = p.clone();
        m.notes = "mine".into();
        m
    };
    for (name, head) in [
        ("huge", "{\"schema_version\":1e400"),
        ("fraction", "{\"schema_version\":99.5"),
        ("escaped key", "{\"schema\\u005fversion\":99"),
        (
            "dup 99 then 3",
            "{\"schema_version\":99,\"schema_version\":3",
        ),
        (
            "dup 3 then 99",
            "{\"schema_version\":3,\"schema_version\":99",
        ),
    ] {
        for tail in ["", deep.as_str()] {
            let text = format!("{head}{rest}{tail}}}");
            fs::write(&path, &text).unwrap();
            let what = format!("{name}, deep: {}", !tail.is_empty());
            assert!(newer_format(&text).is_some(), "{what}");
            assert_eq!(
                store.load(&id).unwrap_err().code(),
                "newer_format",
                "{what}"
            );
            assert_eq!(
                store.save_checked(&id, &mine, &p).unwrap_err().code(),
                "newer_format",
                "{what}"
            );
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                text,
                "{what}: file kept"
            );
        }
    }
    // Not newer: the current version, a fraction below it, a negative
    // or broken number, and a string (known-open TEST-008).
    let v = crate::model::SCHEMA_VERSION;
    for head in [
        format!("{{\"schema_version\":{v}"),
        format!("{{\"schema_version\":{}.5", v - 1),
        "{\"schema_version\":-1e400".to_string(),
        "{\"schema_version\":1e".to_string(),
        "{\"schema_version\":\"99\"".to_string(),
    ] {
        assert_eq!(newer_format(&format!("{head}{rest}}}")), None, "{head}");
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// `{"a": {"a": … {}}}` with `n` objects inside each other.
fn nested_objects(n: usize) -> serde_json::Value {
    let mut v = serde_json::json!({});
    for _ in 1..n {
        v = serde_json::json!({ "a": v });
    }
    v
}

/// `n` levels, objects and arrays in turn: `{"a": [{"a": [ … ]}]}`.
fn nested_mixed(n: usize) -> serde_json::Value {
    let mut v = serde_json::json!({});
    for k in 1..n {
        v = if k % 2 == 1 {
            serde_json::Value::Array(vec![v])
        } else {
            serde_json::json!({ "a": v })
        };
    }
    v
}

/// Audit 2026-11-23 ARCH-1201: a file nested one level more than
/// allowed, up to the parser's limit, is not opened: `too_many` with
/// the reason (the app could not send it back), and the library shows
/// it as a file that cannot be opened.
#[test]
fn a_job_with_too_deep_unknown_keys_is_refused_on_open() {
    let store = temp_store("deep-open");
    let p = examples::find("hip").unwrap().project();
    let max = crate::model::MAX_EXTRA_DEPTH;
    // Arrays, objects (the usual shape of foreign data, TEST-1302) and
    // both in turn.
    let deep = [max + 1, 120, 125, 126]
        .map(|n| (format!("deep-{n}"), nested(n)))
        .into_iter()
        .chain([
            ("deep-obj".to_string(), nested_objects(max + 1)),
            ("deep-mixed".to_string(), nested_mixed(max + 1)),
        ]);
    for (id, deep) in deep {
        let mut v = serde_json::to_value(&p).unwrap();
        v["crm"] = deep;
        fs::write(
            store.dir.join(format!("{id}.tectora")),
            serde_json::to_string(&v).unwrap(),
        )
        .unwrap();
        let e = store.load(&id).unwrap_err();
        assert_eq!(e.code(), "too_many", "{id}: {e}");
        assert!(e.to_string().contains("nested too deep"), "{e}");
        assert_eq!(e.id(), Some(id.as_str()));
    }
    // One level less opens, in every shape.
    for (id, deep) in [
        ("ok-obj", nested_objects(max)),
        ("ok-mixed", nested_mixed(max)),
    ] {
        let mut v = serde_json::to_value(&p).unwrap();
        v["crm"] = deep.clone();
        fs::write(store.dir.join(format!("{id}.tectora")), v.to_string()).unwrap();
        assert_eq!(store.load(id).unwrap().extra["crm"], deep, "{id}");
    }
    let (ok, broken) = store.scan().unwrap();
    assert_eq!(ok.len(), 2);
    assert_eq!(broken.len(), 6);
    assert!(broken.iter().all(|b| b.code == "too_many"));
    let _ = fs::remove_dir_all(&store.dir);
}
