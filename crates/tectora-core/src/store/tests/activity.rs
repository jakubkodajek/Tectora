//! The change log.

use super::*;

/// Audit 2026-11-22 ARCH-503: a change log longer than a log keeps
/// (written by another program, or by an older Tectora's import) is
/// handed to the app and MCP as the next save keeps it: the newest
/// entries, and the first change waiting for review in place of the
/// oldest kept one.
#[test]
fn the_history_handed_out_is_what_the_next_save_keeps() {
    let store = temp_store("history-cap");
    let p = examples::find("hip").unwrap().project();
    let id = store.save(None, &p).unwrap();
    let entry = |i: u64, actor: &str| {
        let mut after = p.clone();
        after.notes = format!("{i}");
        let mut before = p.clone();
        before.notes = format!("{}", i - 1);
        ActivityEntry {
            ts_ms: i,
            actor: actor.into(),
            summary: format!("change {i}"),
            changes: Vec::new(),
            before: Some(before),
            after: Some(after),
            undid_from: None,
            restores: None,
            reason: None,
        }
    };
    let write = |entries: &[ActivityEntry]| {
        fs::create_dir_all(store.activity_dir()).unwrap();
        let text: String = entries
            .iter()
            .map(|e| serde_json::to_string(e).unwrap() + "\n")
            .collect();
        fs::write(store.activity_path(&id).unwrap(), text).unwrap();
    };
    let n = ACTIVITY_KEEP as u64 + 30;
    write(&(1..=n).map(|i| entry(i, USER_ACTOR)).collect::<Vec<_>>());
    let h = store.history(&id);
    assert_eq!(h.len(), ACTIVITY_KEEP);
    assert_eq!(h[0].summary, "change 31");
    assert_eq!(h.last().unwrap().summary, format!("change {n}"));
    // Every change by an AI waits for review: the newest are handed out
    // too, and the review's start is kept in its baseline instead (ADR
    // 0007; was: the first entry kept in place), derived once from this
    // log of an older Tectora.
    write(&(1..=n).map(|i| entry(i, "claude")).collect::<Vec<_>>());
    let h = store.history(&id);
    assert_eq!(h.len(), ACTIVITY_KEEP);
    assert_eq!(h[0].summary, "change 31");
    let pending = store.pending_review(&id).unwrap();
    assert_eq!(pending.since_ts_ms, 1);
    assert_eq!(pending.before.as_ref().unwrap().notes, "0");
    // A log within the bound is handed out as it is.
    write(&(1..=3).map(|i| entry(i, "claude")).collect::<Vec<_>>());
    assert_eq!(
        serde_json::to_value(store.history(&id)).unwrap(),
        serde_json::to_value(store.activity(&id)).unwrap()
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ARCH-401: entries so large that the log's entries
/// do not fit in the read window still keep the log bounded (in
/// entries and in bytes), and the entry with the user's version from
/// before the AI started is kept, so "Revert all" returns to it.
#[test]
fn a_log_of_large_entries_stays_bounded_and_keeps_the_pre_ai_version() {
    const WINDOW: u64 = 600_000;
    let store = temp_store("big-log").with_activity_window(WINDOW);
    let mut p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, USER_ACTOR, "create").unwrap();
    let mine = p.clone();
    let log = store.activity_path(&id).unwrap();
    for i in 1..=ACTIVITY_KEEP + 10 {
        // About 4 x 30 kB per entry: some ten entries fill the window.
        p.notes = format!("{i} {}", "x".repeat(30_000));
        store
            .save_as(Some(id.clone()), &p, "claude", &format!("notes {i}"))
            .unwrap();
        let len = fs::metadata(&log).unwrap().len();
        assert!(len <= WINDOW, "after save {i} the log is {len} bytes");
    }
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.lines().count() <= ACTIVITY_KEEP);
    let pending = store.pending_review(&id).unwrap();
    assert_eq!(pending.before.as_ref(), Some(&mine), "the pre-AI version");
    assert_eq!(store.activity(&id).len(), text.lines().count());
    assert_eq!(
        store
            .revert_to(&id, pending.since_ts_ms, USER_ACTOR, None)
            .unwrap(),
        mine
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ARCH-401: a log already longer than the read window
/// (written by an earlier build) is trimmed by the next save, and a
/// save whose job file cannot be written leaves the log as it was,
/// entries outside the window included.
#[test]
fn a_log_longer_than_the_window_is_trimmed_and_a_failed_save_keeps_it_whole() {
    const WINDOW: u64 = 200_000;
    let store = temp_store("long-log").with_activity_window(WINDOW);
    let mut p = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &p, USER_ACTOR, "create").unwrap();
    let log = store.activity_path(&id).unwrap();
    let line = fs::read_to_string(&log).unwrap();
    // 60 entries over the window, as an earlier build left them.
    let mut old = String::new();
    while (old.len() as u64) < 3 * WINDOW {
        old.push_str(&line);
    }
    fs::write(&log, &old).unwrap();
    // The job file cannot be replaced: a folder stands in its place.
    let path = store.path(&id).unwrap();
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(path.join("blocker")).unwrap();
    p.notes = "AI".into();
    assert!(
        store
            .save_as(Some(id.clone()), &p, "claude", "notes")
            .is_err()
    );
    assert_eq!(fs::read_to_string(&log).unwrap(), old, "the log as it was");
    fs::remove_dir_all(&path).unwrap();
    fs::write(&path, saved).unwrap();
    store
        .save_as(Some(id.clone()), &p, "claude", "notes")
        .unwrap();
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.len() as u64 <= WINDOW, "{} bytes", text.len());
    assert!(text.lines().count() <= ACTIVITY_KEEP);
    assert_eq!(store.activity(&id).last().unwrap().summary, "notes");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-21 TEST-207: the store keeps at most
/// `MAX_SUMMARY_CHARS` of a summary, ending in "…".
#[test]
fn a_long_summary_is_capped_in_the_log() {
    let store = temp_store("cap");
    let p = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &p, "AI", &"s".repeat(5000)).unwrap();
    let log = store.activity(&id);
    let summary = &log.last().unwrap().summary;
    assert_eq!(
        summary.chars().count(),
        crate::edit::MAX_SUMMARY_CHARS,
        "{summary}"
    );
    assert!(summary.ends_with('…'));
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_torn_line_in_the_change_log_costs_only_that_line() {
    // ERR-005: an interrupted write left invalid UTF-8 in the log; the
    // whole history, the AI review and Revert disappeared, and later
    // entries were glued to the torn line.
    let store = temp_store("torn-log");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, "claude", "Created").unwrap();
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(store.activity_path(&id).unwrap())
        .unwrap();
    f.write_all(b"{\"P\xc5").unwrap();
    drop(f);
    assert_eq!(store.activity(&id).len(), 1, "the good entry stays");
    let mut b = a.clone();
    b.parts[0].edges[0].pitch_deg = 45.0;
    store
        .save_as(Some(id.clone()), &b, "claude", "Steeper")
        .unwrap();
    let log = store.activity(&id);
    assert_eq!(log.len(), 2, "the entry after the torn line is kept");
    assert_eq!(log[1].summary, "Steeper");
    assert!(store.pending_review(&id).is_some());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 ERR-1202: the change log wraps the job in its
/// entry, and a line its reader cannot parse is skipped without a
/// word, so an AI change then had no review and no Revert. Every line
/// written for a job at the deepest allowed nesting parses back.
#[test]
fn every_change_log_line_of_the_deepest_allowed_job_parses_back() {
    let store = temp_store("deep-log");
    let mut a = examples::find("hip").unwrap().project();
    a.extra.insert(
        "crm".into(),
        serde_json::json!({ "a": nested(crate::model::MAX_EXTRA_DEPTH - 1) }),
    );
    assert_eq!(a.check_input(), Ok(()));
    let id = store.save_as(None, &a, "claude", "Created").unwrap();
    let mut b = store.load(&id).unwrap();
    b.parts[0].edges[0].pitch_deg = 45.0;
    store
        .save_as(Some(id.clone()), &b, "claude", "Steeper")
        .unwrap();
    assert!(store.pending_review(&id).is_some());
    let text = fs::read_to_string(store.activity_path(&id).unwrap()).unwrap();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2);
    for line in &lines {
        serde_json::from_str::<ActivityEntry>(line).expect("a written line parses back");
    }
    assert_eq!(store.activity(&id).len(), 2);
    let back = store.revert_last(&id, USER_ACTOR, None).unwrap();
    assert_eq!(
        back.parts[0].edges[0].pitch_deg,
        a.parts[0].edges[0].pitch_deg
    );
    assert_eq!(back.extra, a.extra);
    let _ = fs::remove_dir_all(&store.dir);
}

/// HUNTIO-005, ERRU-009: every entry is later than the one before, so
/// a log from a clock that is ahead never makes a new change look
/// accepted, and two saves in one millisecond get distinct times.
#[test]
fn log_times_always_increase() {
    let store = temp_store("monotonic");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    // A log entry a day ahead, accepted by the user.
    let path = store.activity_path(&id).unwrap();
    let mut log = store.activity(&id);
    let ahead = now_ms() + 86_400_000;
    log[0].ts_ms = ahead;
    let text: String = log
        .iter()
        .map(|e| serde_json::to_string(e).unwrap() + "\n")
        .collect();
    fs::write(&path, text).unwrap();
    store.mark_reviewed(&id, ahead).unwrap();
    let mut p = a.clone();
    for deg in [30.0, 31.0, 32.0] {
        p.parts[0].edges[0].pitch_deg = deg;
        store
            .save_as(Some(id.clone()), &p, "claude", "steeper")
            .unwrap();
    }
    let ts: Vec<u64> = store.activity(&id).iter().map(|e| e.ts_ms).collect();
    assert!(ts.windows(2).all(|w| w[0] < w[1]), "{ts:?}");
    assert!(
        store.pending_review(&id).is_some(),
        "the AI change waits for review"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// ERR-008 (audit 2026-11-15): a save that fails after its change was
/// logged takes the entry out again, so no phantom change is pending.
#[test]
fn a_failed_write_leaves_no_log_entry() {
    let store = temp_store("phantom");
    let a = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &a, USER_ACTOR, "create").unwrap();
    let n = store.activity(&id).len();
    // The job file cannot be replaced: a folder stands in its place.
    let path = store.path(&id).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(path.join("blocker")).unwrap();
    let mut ai = a.clone();
    ai.parts[0].edges[0].pitch_deg = 44.0;
    assert!(
        store
            .save_as(Some(id.clone()), &ai, "claude", "steeper")
            .is_err()
    );
    assert_eq!(store.activity(&id).len(), n);
    assert!(store.pending_review(&id).is_none());
    let _ = fs::remove_dir_all(&store.dir);
}
