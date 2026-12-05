//! The job's evidence (`Project::evidence`, format version 5; plan
//! `target/work/roof-check/plan.md` "Data model: evidence"): limits on
//! load, not roof input (AC 8), one `evidence` change in the diff, bundle
//! round trip (AC 7).
//!
//! The evidence is written as JSON, as a job file carries it. Before the
//! model has the field these tests fail on their assertions: the key is
//! kept as an unknown top-level key (`Project::extra`) and none of the
//! rules below apply to it.

use serde_json::{Value, json};
use tectora_core::Project;
use tectora_core::bundle;
use tectora_core::diff::{ChangeKind, diff};
use tectora_core::model::JobStatus;
use tectora_core::snapshot;
use tectora_core::store::Store;

fn scratch(name: &str) -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "tectora-evidence-{name}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn gable() -> Project {
    tectora_core::examples::find("gable").unwrap().project()
}

fn sheet(file: &str) -> Value {
    json!({ "file": file, "page": 0, "role": "roof_plan", "title": "Půdorys střechy",
            "scale": 100.0, "origin_sheet_mm": [212.4, 388.1] })
}

fn reading(id: usize, value: f64) -> Value {
    json!({ "id": id, "kind": "eave_height", "value": value, "text": "+5,810",
            "sheet": 0, "at_sheet_mm": [640.0, 92.0], "part": 0, "wall": 0,
            "unsure": false, "note": "" })
}

fn evidence(sheets: usize, readings: usize) -> Value {
    json!({
        "sheets": (0..sheets).map(|i| sheet(&format!("s{i}.pdf"))).collect::<Vec<_>>(),
        "readings": (0..readings).map(|i| reading(i + 1, 3.0)).collect::<Vec<_>>(),
    })
}

fn with(p: &Project, ev: Value) -> Value {
    let mut v = serde_json::to_value(p).unwrap();
    v["evidence"] = ev;
    v
}

fn open(v: &Value) -> Project {
    Project::from_json(&v.to_string()).expect("opens")
}

// ------------------------------------------------------------- limits

#[test]
fn evidence_within_the_limits_passes_the_input_check() {
    let p = open(&with(&gable(), evidence(50, 500)));
    assert!(
        p.extra.get("evidence").is_none(),
        "a model field, not an unknown key"
    );
    assert!(p.check_input().is_ok());
}

#[test]
fn evidence_over_the_counts_is_refused_as_too_many() {
    // Fix round 3 (release-0.13.0 review, arch.md "To check"; supersedes
    // the refusal this test asserted): evidence is metadata (lesson
    // 2026-12-05), so counts over its limits no longer refuse the roof;
    // the counts are still reported (`count_problem`), the roof check reads
    // none of it and `set_evidence` refuses such input.
    for (sheets, readings) in [(51, 1), (1, 501)] {
        let p = open(&with(&gable(), evidence(sheets, readings)));
        let e = p.evidence.as_ref().and_then(|e| e.count_problem());
        assert!(e.is_some(), "{sheets} sheets, {readings} readings");
        assert!(
            p.check_input().is_ok(),
            "{sheets} sheets, {readings} readings"
        );
    }
}

#[test]
fn evidence_numbers_out_of_range_do_not_block_the_roof_and_are_flagged() {
    // 1e308 opens as a number; NaN cannot be written in JSON, so a value
    // past MAX_ABS_VALUE stands for every non-finite one.
    //
    // Fix round 1, ERR-005 (supersedes the refusal this test asserted):
    // evidence is metadata (lesson 2026-11-03), so an out-of-range value
    // from a file no longer refuses the roof as `out_of_range`; the check
    // flags it with a `cannot_check` / `out_of_range` item instead.
    let bad = [
        json!({ "sheets": [], "readings": [reading(1, 1e308)] }),
        json!({ "sheets": [], "readings": [reading(1, -2.0e5)] }),
        json!({ "sheets": [{ "file": "a.pdf", "page": 0, "role": "roof_plan", "title": "", "scale": 1e308 }], "readings": [] }),
        json!({ "sheets": [{ "file": "a.pdf", "page": 0, "role": "roof_plan", "title": "", "scale": 1.0,
                             "origin_sheet_mm": [1e300, 0.0] }], "readings": [] }),
        json!({ "sheets": [], "readings": [{ "id": 1, "kind": "area_by_pitch", "value": 10.0, "pitch_deg": 1e300 }] }),
        json!({ "sheets": [sheet("a.pdf")], "readings": [{ "id": 1, "kind": "roof_area", "value": 10.0,
                 "sheet": 0, "at_sheet_mm": [1e300, 1.0] }] }),
    ];
    for ev in bad {
        let p = open(&with(&gable(), ev.clone()));
        assert!(p.check_input().is_ok(), "{ev}: {:?}", p.check_input());
        assert!(tectora_core::commands::calc(&p).is_ok(), "{ev}");
        let v = tectora_core::commands::roof_check(&p, &[]);
        let flagged = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["status"] == "cannot_check" && i["reason"] == "out_of_range");
        assert!(flagged, "{ev}: {v:#}");
    }
}

#[test]
fn a_file_with_evidence_out_of_range_opens_and_calculates_in_the_library() {
    let dir = scratch("load");
    let store = Store::new(dir.clone()).unwrap();
    let v = with(
        &gable(),
        json!({ "sheets": [], "readings": [reading(1, 1e308)] }),
    );
    std::fs::write(dir.join("bad.tectora"), v.to_string()).unwrap();
    // It opens and calculates (fix round 1, ERR-005: the bad reading is
    // flagged by the check, the roof is not refused; TEST-010: no `if let`).
    let p = store.load("bad").expect("the job opens");
    assert!(p.check_input().is_ok(), "{:?}", p.check_input());
    assert!(tectora_core::commands::calc(&p).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_unknown_reading_kind_or_sheet_role_does_not_open() {
    for ev in [
        json!({ "sheets": [], "readings": [{ "id": 1, "kind": "chimney_height", "value": 1.0 }] }),
        json!({ "sheets": [{ "file": "a.pdf", "page": 0, "role": "photo", "title": "" }], "readings": [] }),
    ] {
        let v = with(&gable(), ev.clone());
        assert!(Project::from_json(&v.to_string()).is_err(), "{ev}");
    }
}

// --------------------------------------------------------------- AC 8

#[test]
fn ac8_recording_or_changing_evidence_leaves_the_input_digest() {
    let base = gable();
    let a = open(&with(&base, evidence(1, 3)));
    let b = open(&with(&base, evidence(2, 7)));
    assert!(a.extra.get("evidence").is_none(), "a model field");
    let d = snapshot::input_digest(&base);
    assert_eq!(snapshot::input_digest(&a), d);
    assert_eq!(snapshot::input_digest(&b), d);
}

#[test]
fn ac8_evidence_leaves_the_stored_result_current() {
    let mut p = gable();
    p.set_status(JobStatus::Offer);
    assert!(p.result_snapshot.is_some());
    let before = snapshot::status(&p).unwrap();
    let q = open(&with(&p, evidence(1, 3)));
    assert!(q.extra.get("evidence").is_none(), "a model field");
    let after = snapshot::status(&q).unwrap();
    assert!(after.differences.is_empty(), "{:?}", after.differences);
    assert_eq!(before.differences, after.differences);
}

// --------------------------------------------------------------- diff

#[test]
fn diff_reports_one_evidence_change_with_counts() {
    let base = gable();
    let a = open(&with(&base, evidence(1, 2)));
    let changes = diff(&base, &a);
    assert_eq!(changes.len(), 1, "{changes:?}");
    let c = &changes[0];
    assert_eq!(c.field, "evidence");
    assert_eq!(c.kind, ChangeKind::Added);
    assert_eq!(c.after, json!({ "sheets": 1, "readings": 2 }));

    let b = open(&with(&base, evidence(1, 5)));
    let changes = diff(&a, &b);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].field, "evidence");
    assert_eq!(changes[0].kind, ChangeKind::Modified);
    assert_eq!(changes[0].before, json!({ "sheets": 1, "readings": 2 }));
    assert_eq!(changes[0].after, json!({ "sheets": 1, "readings": 5 }));

    let changes = diff(&b, &base);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].kind, ChangeKind::Removed);

    // A changed value with the same counts is still a change.
    let mut ev = evidence(1, 2);
    ev["readings"][0]["value"] = json!(3.5);
    let c = open(&with(&base, ev));
    let changes = diff(&a, &c);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].kind, ChangeKind::Modified);
    assert!(diff(&a, &a.clone()).is_empty());
}

// ------------------------------------------------------------- AC 7

#[test]
fn ac7_evidence_round_trips_through_the_file() {
    let v = with(&gable(), evidence(2, 3));
    let p = open(&v);
    assert!(p.extra.get("evidence").is_none(), "a model field");
    let back: Value = serde_json::from_str(&p.to_json().unwrap()).unwrap();
    // The file gains the id counter (fix round 1, ARCH-003); the rest is as read.
    let mut written = back["evidence"].clone();
    let counter = written.as_object_mut().unwrap().remove("next_reading_id");
    assert!(counter.is_some_and(|c| c.as_u64() >= Some(1)), "{back}");
    assert_eq!(written, v["evidence"]);
    assert_eq!(open(&back), p);
}

#[test]
fn ac7_a_job_without_evidence_writes_no_evidence_key() {
    let back: Value = serde_json::from_str(&gable().to_json().unwrap()).unwrap();
    assert!(back.get("evidence").is_none(), "{back}");
}

#[test]
fn ac7_evidence_round_trips_through_a_job_bundle() {
    let dir = scratch("bundle");
    let store = Store::new(dir.join("lib")).unwrap();
    let p = open(&with(&gable(), evidence(1, 2)));
    let id = store.save(None, &p).unwrap();
    let file = dir.join("job.tectorajob");
    bundle::export(&store, &id, &file).unwrap();
    let other = Store::new(dir.join("other")).unwrap();
    let got = bundle::import_named(&other, &file).unwrap();
    let q = other.load(&got.id).unwrap();
    assert!(q.extra.get("evidence").is_none(), "a model field");
    let a: Value = serde_json::to_value(&p).unwrap();
    let b: Value = serde_json::to_value(&q).unwrap();
    assert_eq!(a["evidence"], b["evidence"]);
    let _ = std::fs::remove_dir_all(dir);
}

// =================================================== fix round 1 (roof-check)
//
// Contract in `target/work/roof-check/fix-r1-tests.md`.

fn readings_of(p: &Project) -> Vec<(u64, String)> {
    let v = serde_json::to_value(p).unwrap();
    v["evidence"]["readings"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| {
                    (
                        r["id"].as_u64().unwrap(),
                        r["kind"].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn ids_of(p: &Project) -> Vec<u64> {
    readings_of(p).into_iter().map(|(id, _)| id).collect()
}

fn counter_of(p: &Project) -> Value {
    serde_json::to_value(p).unwrap()["evidence"]["next_reading_id"].clone()
}

fn kind_reading(id: Option<u64>, kind: &str) -> Value {
    let mut r = json!({ "kind": kind, "value": 10.0 });
    if let Some(id) = id {
        r["id"] = json!(id);
    }
    r
}

/// `edit::evidence::set_evidence` with `readings` (JSON, as MCP passes it).
fn record(p: &mut Project, readings: Vec<Value>) -> Result<(), String> {
    let input: tectora_core::edit::evidence::EvidenceInput =
        serde_json::from_value(json!({ "sheets": [], "readings": readings })).unwrap();
    tectora_core::edit::evidence::set_evidence(p, &input)
}

// ---------------------------------------------- ARCH-003 / BUG-4 / BUG-5

#[test]
fn arch003_a_removed_reading_id_is_never_handed_out_again() {
    let mut p = gable();
    record(
        &mut p,
        vec![
            kind_reading(None, "roof_area"),
            kind_reading(None, "plan_area"),
            kind_reading(None, "extent_x"),
        ],
    )
    .unwrap();
    assert_eq!(ids_of(&p), [1, 2, 3]);
    // Reading 3 removed; then a new one added: it gets 4, not 3 again.
    record(
        &mut p,
        vec![
            kind_reading(Some(1), "roof_area"),
            kind_reading(Some(2), "plan_area"),
        ],
    )
    .unwrap();
    record(
        &mut p,
        vec![
            kind_reading(Some(1), "roof_area"),
            kind_reading(Some(2), "plan_area"),
            kind_reading(None, "extent_y"),
        ],
    )
    .unwrap();
    assert_eq!(ids_of(&p), [1, 2, 4], "{:?}", readings_of(&p));
    // Cleared, then recorded again: still after every id handed out.
    record(&mut p, vec![]).unwrap();
    record(&mut p, vec![kind_reading(None, "roof_area")]).unwrap();
    assert_eq!(ids_of(&p), [5], "{:?}", readings_of(&p));
    assert_eq!(counter_of(&p), 6);
    // The counter is kept in an otherwise empty evidence (contract).
    record(&mut p, vec![]).unwrap();
    assert_eq!(
        counter_of(&p),
        6,
        "the counter is kept when the lists are emptied"
    );
}

#[test]
fn arch003_the_counter_survives_the_file() {
    let mut p = gable();
    record(
        &mut p,
        vec![
            kind_reading(None, "roof_area"),
            kind_reading(Some(9), "plan_area"),
        ],
    )
    .unwrap();
    assert_eq!(counter_of(&p), 10);
    let back = Project::from_json(&p.to_json().unwrap()).unwrap();
    assert_eq!(counter_of(&back), 10);
    assert_eq!(back, p);
}

#[test]
fn bug4_ids_do_not_run_out_in_normal_use() {
    // `repro/bug4b.json`: 201 calls of 500 new readings each ran out of ids
    // at 100 000 (`no free id left`).
    let mut p = gable();
    let batch: Vec<Value> = (0..500).map(|_| kind_reading(None, "roof_area")).collect();
    for call in 0..201 {
        record(&mut p, batch.clone()).unwrap_or_else(|e| panic!("call {call}: {e}"));
    }
    let ids = ids_of(&p);
    assert_eq!(ids.len(), 500);
    assert_eq!(ids[0], 200 * 500 + 1, "every id is new: {:?}", &ids[..3]);
    // Ids over 100 000 are no out-of-range value of the job.
    assert!(p.check_input().is_ok(), "{:?}", p.check_input());
    let back = Project::from_json(&p.to_json().unwrap()).unwrap();
    assert_eq!(ids_of(&back), ids);
}

#[test]
fn bug4_a_reading_given_a_high_id_leaves_room_for_new_ones() {
    // `repro/bug4.json`: id 100000 given, the next call without ids failed.
    let mut p = gable();
    record(&mut p, vec![kind_reading(Some(100_000), "roof_area")]).unwrap();
    record(&mut p, vec![kind_reading(None, "roof_area")]).unwrap();
    assert_eq!(ids_of(&p), [100_001]);
    // An id handed out over 100 000 can be passed back.
    record(
        &mut p,
        vec![
            kind_reading(Some(100_001), "roof_area"),
            kind_reading(None, "plan_area"),
        ],
    )
    .unwrap();
    assert_eq!(ids_of(&p), [100_001, 100_002]);
}

#[test]
fn bug5_ids_zero_and_duplicates_in_a_file_are_repaired_on_load() {
    // Contract: repaired on load (`Project::from_json`), the first reading
    // with an id keeps it, id 0 and later duplicates get new ids from the
    // counter in file order; the job opens and calculates.
    let ev = json!({ "sheets": [], "readings": [
        { "id": 7, "kind": "roof_area", "value": 100.0 },
        { "id": 7, "kind": "plan_area", "value": 80.0 },
        { "id": 0, "kind": "extent_x", "value": 10.0 },
        { "id": 3, "kind": "extent_y", "value": 8.0 },
    ] });
    let p = open(&with(&gable(), ev));
    assert_eq!(
        readings_of(&p),
        [
            (7, "roof_area".to_string()),
            (8, "plan_area".to_string()),
            (9, "extent_x".to_string()),
            (3, "extent_y".to_string()),
        ]
    );
    assert_eq!(counter_of(&p), 10);
    assert!(p.check_input().is_ok());
    // The repaired evidence is accepted by `set_evidence` as it is.
    let mut q = p.clone();
    let back: Vec<Value> = serde_json::to_value(&p).unwrap()["evidence"]["readings"]
        .as_array()
        .unwrap()
        .clone();
    record(&mut q, back).unwrap();
    assert_eq!(ids_of(&q), [7, 8, 9, 3]);
}

#[test]
fn bug5_a_file_without_a_counter_or_with_a_low_one_counts_on_from_its_highest_id() {
    let without = open(&with(
        &gable(),
        json!({ "sheets": [], "readings": [reading(3, 3.0), reading(5, 3.0)] }),
    ));
    assert_eq!(counter_of(&without), 6);
    let low = open(&with(
        &gable(),
        json!({ "sheets": [], "readings": [reading(3, 3.0), reading(5, 3.0)], "next_reading_id": 2 }),
    ));
    assert_eq!(counter_of(&low), 6);
    let high = open(&with(
        &gable(),
        json!({ "sheets": [], "readings": [reading(3, 3.0)], "next_reading_id": 40 }),
    ));
    assert_eq!(counter_of(&high), 40);
}

// ---------------------------------------------------- ARCH-002 / BUG-6

/// No control or bidi characters, at most 255 characters, composed (NFC).
fn clean_file_name(f: &str) {
    assert!(
        !f.chars().any(|c| c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
        "{:?}",
        &f[..f.len().min(80)]
    );
    assert!(f.chars().count() <= 255, "{} chars", f.chars().count());
    assert_eq!(tectora_core::nfc::nfc(f), f, "{f:?}");
}

fn hostile_sheets() -> Value {
    let long = format!("x\u{202e}fdp.exe\n\u{7}{}", "A".repeat(300_000));
    json!({ "sheets": [
        { "file": "faktura\u{202e}fdp.exe", "page": 0, "role": "plan", "title": "" },
        { "file": long, "page": 0, "role": "plan", "title": "" },
        { "file": "Pu\u{030a}dorys.pdf", "page": 0, "role": "roof_plan", "title": "" },
    ], "readings": [] })
}

#[test]
fn arch002_a_sheet_file_from_a_job_file_is_cleaned_on_load() {
    let p = open(&with(&gable(), hostile_sheets()));
    let v = serde_json::to_value(&p).unwrap();
    let sheets = v["evidence"]["sheets"].as_array().unwrap();
    assert_eq!(sheets.len(), 3);
    for s in sheets {
        clean_file_name(s["file"].as_str().unwrap());
    }
    assert_eq!(sheets[2]["file"], "P\u{016f}dorys.pdf");
}

#[test]
fn arch002_a_sheet_file_of_a_received_job_is_cleaned() {
    // A job received from a bundle goes through `edit::clean_received`; the
    // evidence is put in after loading, as a caller may build it.
    let mut p = gable();
    let mut v = serde_json::to_value(&p).unwrap();
    v["evidence"] = hostile_sheets();
    p.evidence = serde_json::from_value(v["evidence"].clone()).unwrap();
    tectora_core::edit::clean_received(&mut p, "Job");
    let v = serde_json::to_value(&p).unwrap();
    for s in v["evidence"]["sheets"].as_array().unwrap() {
        clean_file_name(s["file"].as_str().unwrap());
    }
}

// ---------------------------------------------------------------- TEST-006

#[test]
fn a_received_job_has_its_evidence_texts_cleaned() {
    // TEST-006 (mutant V8).
    let mut p = open(&with(
        &gable(),
        json!({ "sheets": [{ "file": "a.pdf", "page": 0, "role": "plan", "title": "Pl\u{202e}an\u{7}" }],
                "readings": [{ "id": 1, "kind": "roof_area", "value": 1.0, "text": "1\u{202e}2", "note": "n\u{2066}o\u{1b}te" }] }),
    ));
    tectora_core::edit::clean_received(&mut p, "Job");
    let v = serde_json::to_value(&p).unwrap();
    for t in [
        &v["evidence"]["sheets"][0]["title"],
        &v["evidence"]["readings"][0]["text"],
        &v["evidence"]["readings"][0]["note"],
    ] {
        clean_file_name(t.as_str().unwrap());
    }
}

#[test]
fn set_evidence_stores_the_nfc_file_name() {
    // TEST-006 (mutant V6).
    let mut p = gable();
    let input: tectora_core::edit::evidence::EvidenceInput = serde_json::from_value(json!({
        "sheets": [{ "file": "Pu\u{030a}dorys.pdf", "role": "roof_plan" }],
        "readings": [],
    }))
    .unwrap();
    tectora_core::edit::evidence::set_evidence(&mut p, &input).unwrap();
    assert_eq!(p.evidence.unwrap().sheets[0].file, "P\u{016f}dorys.pdf");
}

// ------------------------------------------------ fix round 2, ARCH-001

/// A job file whose evidence has `next_reading_id` and `readings` as given.
fn open_counter(readings: Value, counter: u64) -> Project {
    open(&with(
        &gable(),
        json!({ "sheets": [], "readings": readings, "next_reading_id": counter }),
    ))
}

/// The ids are unique, none is 0 and the counter is above every one.
fn ids_sound(p: &Project) {
    let ids = ids_of(p);
    let unique: std::collections::BTreeSet<u64> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "duplicate ids: {ids:?}");
    assert!(!unique.contains(&0), "id 0 left: {ids:?}");
    let counter = counter_of(p).as_u64().unwrap();
    assert!(
        ids.iter().all(|&id| id < counter),
        "counter {counter} not above every id: {ids:?}"
    );
}

#[test]
fn arch001_a_counter_at_the_end_still_hands_out_new_ids() {
    let max = u64::from(u32::MAX);
    let mut p = open_counter(json!([]), max);
    record(&mut p, vec![kind_reading(None, "roof_area")]).unwrap();
    ids_sound(&p);
    let first = ids_of(&p);
    record(&mut p, vec![]).unwrap();
    record(&mut p, vec![kind_reading(None, "extent_y")]).unwrap();
    ids_sound(&p);
    let second = ids_of(&p);
    assert_ne!(first, second, "the same id handed out twice");
}

#[test]
fn arch001_duplicates_with_a_counter_at_the_end_are_repaired_on_load() {
    let max = u64::from(u32::MAX);
    let p = open_counter(
        json!([
            { "id": 1, "kind": "roof_area", "value": 1.0 },
            { "id": 1, "kind": "plan_area", "value": 1.0 },
            { "id": 1, "kind": "extent_x", "value": 1.0 },
        ]),
        max,
    );
    ids_sound(&p);
    assert_eq!(ids_of(&p).len(), 3);
    // New readings without ids are taken again.
    let mut q = p.clone();
    let mut back: Vec<Value> = serde_json::to_value(&p).unwrap()["evidence"]["readings"]
        .as_array()
        .unwrap()
        .clone();
    back.push(kind_reading(None, "roof_area"));
    record(&mut q, back).unwrap();
    ids_sound(&q);
}

#[test]
fn arch001_ids_at_the_end_and_zero_are_repaired_on_load() {
    let max = u64::from(u32::MAX);
    let p = open_counter(
        json!([
            { "id": max, "kind": "roof_area", "value": 1.0 },
            { "id": max, "kind": "plan_area", "value": 1.0 },
            { "id": 0, "kind": "extent_x", "value": 1.0 },
        ]),
        1,
    );
    ids_sound(&p);
    // In file order.
    let kinds: Vec<String> = readings_of(&p).into_iter().map(|(_, k)| k).collect();
    assert_eq!(kinds, ["roof_area", "plan_area", "extent_x"]);
    let mut q = p.clone();
    record(&mut q, vec![kind_reading(None, "roof_area")]).unwrap();
    ids_sound(&q);
}

#[test]
fn arch001_the_repair_is_idempotent() {
    let max = u64::from(u32::MAX);
    let cases = [
        (json!([]), max),
        (
            json!([reading(1, 3.0), reading(1, 3.0), reading(1, 3.0)]),
            max,
        ),
        (
            json!([
                { "id": max, "kind": "roof_area", "value": 1.0 },
                { "id": max, "kind": "plan_area", "value": 1.0 },
                { "id": 0, "kind": "extent_x", "value": 1.0 },
            ]),
            1,
        ),
        (
            json!([reading(7, 3.0), reading(7, 3.0), reading(0, 3.0)]),
            2,
        ),
    ];
    for (readings, counter) in cases {
        let p = open_counter(readings.clone(), counter);
        let again = Project::from_json(&p.to_json().unwrap()).unwrap();
        assert_eq!(again, p, "{readings} / {counter}");
        let mut e = p.evidence.clone().unwrap();
        e.repair();
        assert_eq!(Some(e), p.evidence, "{readings} / {counter}");
    }
}

#[test]
fn arch001_a_given_id_never_leaves_the_counter_at_or_below_it() {
    let mut p = gable();
    match record(
        &mut p,
        vec![kind_reading(Some(u64::from(u32::MAX)), "roof_area")],
    ) {
        Ok(()) => ids_sound(&p),
        Err(e) => {
            assert!(e.ends_with("(out_of_range)"), "{e}");
            assert!(p.evidence.is_none(), "a refused call saves nothing");
        }
    }
}

// ------------------------------------------ release-0.13.0 review ARCH-001

#[test]
fn arch001_r3_a_file_the_app_wrote_with_the_highest_id_keeps_its_ids() {
    // `set_evidence` takes ids up to MAX_READING_ID and stores the counter
    // one above; opening that file must not renumber the readings.
    let max = u64::from(tectora_core::model::MAX_READING_ID);
    let mut p = gable();
    record(
        &mut p,
        vec![
            kind_reading(Some(40), "roof_area"),
            kind_reading(Some(max), "plan_area"),
            kind_reading(Some(7), "extent_x"),
        ],
    )
    .unwrap();
    assert_eq!(ids_of(&p), [40, max, 7]);
    assert_eq!(counter_of(&p), json!(max + 1));
    for _ in 0..2 {
        p = Project::from_json(&p.to_json().unwrap()).unwrap();
        assert_eq!(ids_of(&p), [40, max, 7], "ids kept on load");
        assert_eq!(counter_of(&p), json!(max + 1));
    }
    // No id is handed out twice: a new reading is refused, not numbered.
    let before = p.clone();
    let mut back: Vec<Value> = serde_json::to_value(&p).unwrap()["evidence"]["readings"]
        .as_array()
        .unwrap()
        .clone();
    back.push(kind_reading(None, "extent_y"));
    let e = record(&mut p, back).unwrap_err();
    assert!(e.ends_with("(out_of_range)"), "{e}");
    assert_eq!(p, before, "a refused call saves nothing");
    // A counter past it (not written by the app) is still renumbered.
    let q = open_counter(json!([reading(5, 1.0)]), max + 2);
    assert_eq!(ids_of(&q), [1]);
    assert_eq!(counter_of(&q), json!(2));
    // Duplicates with the counter at the end cannot get fresh ids under the
    // bound: renumbered, every id within it, and a second load keeps them.
    let q = open_counter(json!([reading(3, 1.0), reading(3, 1.0)]), max + 1);
    ids_sound(&q);
    assert!(ids_of(&q).iter().all(|&id| id <= max), "{:?}", ids_of(&q));
    let again = Project::from_json(&q.to_json().unwrap()).unwrap();
    assert_eq!(again, q, "the repair is idempotent");
}

// ------------------------------------- fix round 2, empty cleaned file name

#[test]
fn a_sheet_file_name_that_cleans_to_nothing_is_refused_on_write() {
    let mut p = gable();
    let before = p.clone();
    for file in ["\u{2028}", "\u{2029}\u{2028}"] {
        let input: tectora_core::edit::evidence::EvidenceInput = serde_json::from_value(json!({
            "sheets": [{ "file": file, "role": "roof_plan" }],
            "readings": [],
        }))
        .unwrap();
        let e = tectora_core::edit::evidence::set_evidence(&mut p, &input).unwrap_err();
        assert!(e.ends_with("(evidence_file)"), "{file:?}: {e}");
        assert_eq!(p, before);
    }
}

#[test]
fn a_sheet_file_name_that_cleans_to_nothing_cannot_be_checked() {
    let p = open(&with(
        &gable(),
        json!({ "sheets": [{ "file": "\u{7}\u{2028}", "page": 0, "role": "roof_plan", "title": "",
                             "scale": 100.0, "origin_sheet_mm": [10.0, 10.0] }],
                "readings": [reading(1, 3.0)] }),
    ));
    assert_eq!(p.evidence.as_ref().unwrap().sheets[0].file, "");
    let v = tectora_core::commands::roof_check(&p, &[]);
    let items = v["items"].as_array().unwrap();
    assert!(
        items.iter().any(|i| i["status"] == "cannot_check"
            && i["target"]["sheet"] == 0
            && i["reason"] == "no_file_name"),
        "{v:#}"
    );
    // No "drawing  is not attached" with an empty name.
    assert!(
        !items
            .iter()
            .any(|i| i["code"] == "sheet_not_attached" || i["reason"] == "sheet_not_attached"),
        "{v:#}"
    );
}
