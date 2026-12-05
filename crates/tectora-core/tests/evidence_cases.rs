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
    for (sheets, readings) in [(51, 1), (1, 501)] {
        let p = open(&with(&gable(), evidence(sheets, readings)));
        let e = p
            .check_input()
            .expect_err(&format!("{sheets} sheets, {readings} readings"));
        assert_eq!(e.code, "too_many", "{}", e.message);
    }
}

#[test]
fn evidence_numbers_out_of_range_are_refused() {
    // 1e308 opens as a number; NaN cannot be written in JSON, so a value
    // past MAX_ABS_VALUE stands for every non-finite one.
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
        let e = p.check_input().expect_err(&ev.to_string());
        assert_eq!(e.code, "out_of_range", "{ev}: {}", e.message);
    }
}

#[test]
fn a_file_with_evidence_out_of_range_does_not_open_as_valid_in_the_library() {
    let dir = scratch("load");
    let store = Store::new(dir.clone()).unwrap();
    let v = with(
        &gable(),
        json!({ "sheets": [], "readings": [reading(1, 1e308)] }),
    );
    std::fs::write(dir.join("bad.tectora"), v.to_string()).unwrap();
    // It opens (the user can repair it) but the calculation refuses it.
    if let Ok(p) = store.load("bad") {
        assert!(p.check_input().is_err());
        assert!(tectora_core::commands::calc(&p).is_err());
    }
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
    assert_eq!(back["evidence"], v["evidence"]);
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
