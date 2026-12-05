//! The roof check (`roofcheck`, plan `target/work/roof-check/plan.md`,
//! ADR 0010) on projects built in the test: the calculation group, the
//! evidence readings against closed forms, readings whose target is gone,
//! the process items of a job with evidence, the answer's `status` and
//! `counts`, and the item cap.
//!
//! No DACAD fixture applies: the check compares the calculation with what
//! the builder read from the drawing; the roof math itself is unchanged.
//! The evidence is written into the project as JSON, the way a job file and
//! `set_evidence` carry it, so the test pins the file format's names.
//!
//! The check is read through `commands::roof_check` (the app's command,
//! drawing checks answer `drawing_not_read_here`) and `roofcheck::run`
//! (the calculation result passed in, as the MCP worker does).

mod support;

use serde_json::{Value, json};
use support::buildings::near;
use support::*;
use tectora_core::commands::{self, CommandError};
use tectora_core::store::Attachment;
use tectora_core::{Project, RoofPart};

// ------------------------------------------------------------------ helpers

/// `p` with `evidence` as its job file would carry it.
fn with_evidence(p: &Project, evidence: Value) -> Project {
    let mut v = serde_json::to_value(p).unwrap();
    v["evidence"] = evidence;
    Project::from_json(&v.to_string()).expect("a job with evidence opens")
}

/// The app's check: no drawing is read.
fn check(p: &Project) -> Value {
    commands::roof_check(p, &[])
}

fn check_with(p: &Project, attachments: &[Attachment]) -> Value {
    commands::roof_check(p, attachments)
}

fn items(v: &Value) -> Vec<Value> {
    v["items"].as_array().expect("items").clone()
}

fn with_code(v: &Value, code: &str) -> Vec<Value> {
    items(v).into_iter().filter(|i| i["code"] == code).collect()
}

fn in_group(v: &Value, group: &str) -> Vec<Value> {
    items(v)
        .into_iter()
        .filter(|i| i["group"] == group)
        .collect()
}

/// The `evidence_reading` item of reading `id`.
fn reading(v: &Value, id: u64) -> Value {
    let found: Vec<Value> = with_code(v, "evidence_reading")
        .into_iter()
        .filter(|i| i["target"]["reading"] == id)
        .collect();
    assert_eq!(found.len(), 1, "one item for reading {id}: {v:#}");
    found[0].clone()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("a number: {v}"))
}

/// Every number in the answer is finite (non-finite ones would be written
/// as `null` by serde_json, lesson 2026-11-10).
fn all_numbers_finite(v: &Value) {
    match v {
        Value::Number(n) => assert!(n.as_f64().is_some_and(f64::is_finite), "{n}"),
        Value::Array(a) => a.iter().for_each(all_numbers_finite),
        Value::Object(o) => o.values().for_each(all_numbers_finite),
        _ => {}
    }
}

/// `counts` adds up to the items and `status` is the worst item.
fn consistent(v: &Value) {
    let its = items(v);
    let n = |s: &str| its.iter().filter(|i| i["status"] == s).count() as u64;
    assert_eq!(v["counts"]["ok"], n("ok"), "{v:#}");
    assert_eq!(v["counts"]["warning"], n("warning"), "{v:#}");
    assert_eq!(v["counts"]["cannot_check"], n("cannot_check"), "{v:#}");
    let unsure = its.iter().filter(|i| i["unsure"] == true).count() as u64;
    assert_eq!(v["counts"]["unsure"], unsure, "{v:#}");
    let worst = if n("warning") > 0 {
        "warning"
    } else if n("cannot_check") > 0 {
        "cannot_check"
    } else {
        "ok"
    };
    assert_eq!(v["status"], worst, "{v:#}");
    for i in &its {
        assert!(
            ["calc", "drawing", "evidence", "process"].contains(&i["group"].as_str().unwrap_or("")),
            "{i}"
        );
        assert!(i["code"].is_string(), "{i}");
        if i["status"] == "cannot_check" {
            assert!(i["reason"].is_string(), "a cannot_check item says why: {i}");
        }
    }
    all_numbers_finite(v);
}

/// The 10 × 8 m gable at 40° with its eaves at 3.0 m and no overhang: the
/// closed forms below hold exactly (roof area 80 / cos 40°, ridge
/// 3 + 4 tan 40°).
fn gable_10x8() -> Project {
    rect(
        10.0,
        8.0,
        [
            (40.0, 3.0, 0.0),
            (G, 3.0, 0.0),
            (40.0, 3.0, 0.0),
            (G, 3.0, 0.0),
        ],
    )
}

fn roof_area() -> f64 {
    80.0 / cos(40.0)
}

fn ridge() -> f64 {
    3.0 + 4.0 * tan(40.0)
}

/// Readings equal to the closed-form values of [`gable_10x8`], ids 1..=11.
fn exact_readings() -> Vec<Value> {
    vec![
        json!({ "id": 1, "kind": "roof_area", "value": roof_area(), "text": "104,43 m²" }),
        json!({ "id": 2, "kind": "plan_area", "value": 80.0, "text": "80,00 m²" }),
        json!({ "id": 3, "kind": "area_by_pitch", "value": roof_area(), "pitch_deg": 40.0 }),
        json!({ "id": 4, "kind": "ridge_height", "value": ridge(), "part": 0, "text": "+6,356" }),
        json!({ "id": 5, "kind": "eave_height", "value": 3.0, "part": 0, "wall": 0, "text": "+3,000" }),
        json!({ "id": 6, "kind": "pitch", "value": 40.0, "part": 0, "wall": 0 }),
        json!({ "id": 7, "kind": "overhang", "value": 0.0, "part": 0, "wall": 0 }),
        json!({ "id": 8, "kind": "wall_length", "value": 10.0, "part": 0, "wall": 0 }),
        json!({ "id": 9, "kind": "wall_length", "value": 8.0, "part": 0, "wall": 1 }),
        json!({ "id": 10, "kind": "extent_x", "value": 10.0 }),
        json!({ "id": 11, "kind": "extent_y", "value": 8.0 }),
    ]
}

fn evidence(readings: Vec<Value>) -> Value {
    json!({ "sheets": [], "readings": readings })
}

// ------------------------------------------------------------------ AC 1

/// The 10 × 8 m hip whose front eave is two walls in line, the second
/// with its own pitch (`check_cases.rs` `split_front`): the calculation
/// joins them and warns `merged_walls` on walls 0 and 1.
fn merged_front() -> Project {
    let mut p = Project::new("split front");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges: vec![
            edge(0.0, 0.0, 40.0, 3.0, 0.5),
            edge(5.0, 0.0, 25.0, 3.0, 0.5),
            edge(10.0, 0.0, 40.0, 3.0, 0.5),
            edge(10.0, 8.0, 40.0, 3.0, 0.5),
            edge(0.0, 8.0, 40.0, 3.0, 0.5),
        ],
    });
    p
}

#[test]
fn ac1_merged_walls_are_a_calc_warning_naming_both_walls() {
    let v = check(&merged_front());
    consistent(&v);
    let w = with_code(&v, "calc_warning");
    let merged: Vec<&Value> = w.iter().filter(|i| i["detail"] == "merged_walls").collect();
    assert_eq!(merged.len(), 1, "{v:#}");
    assert_eq!(merged[0]["group"], "calc");
    assert_eq!(merged[0]["status"], "warning");
    assert_eq!(merged[0]["target"]["part"], 0);
    assert_eq!(merged[0]["target"]["walls"], json!([0, 1]));
    assert_eq!(v["status"], "warning");
}

#[test]
fn ac1_a_clean_standard_roof_is_ok_in_calc_and_cannot_check_without_evidence() {
    let p = tectora_core::examples::find("gable").unwrap().project();
    let v = check(&p);
    consistent(&v);
    let calc = in_group(&v, "calc");
    assert!(
        calc.iter().all(|i| i["status"] == "ok"),
        "only ok items in calc: {calc:#?}"
    );
    assert_eq!(v["status"], "cannot_check", "{v:#}");
    let missing = with_code(&v, "evidence_missing");
    assert_eq!(missing.len(), 1, "{v:#}");
    assert_eq!(missing[0]["group"], "evidence");
    assert_eq!(missing[0]["status"], "cannot_check");
    assert_eq!(missing[0]["reason"], "no_evidence");
    assert_eq!(v["checked"]["calculation"], true);
    assert_eq!(v["checked"]["evidence"], false);
    assert_eq!(v["truncated"], false);
    // A hand-drawn job gets no process warnings (Q5).
    assert!(in_group(&v, "process").is_empty(), "{v:#}");
    assert!(v["design_digest"].is_string());
}

#[test]
fn ac1_the_app_check_reads_no_drawing_and_says_so() {
    // Owner decision D2: in the app the drawing checks answer
    // cannot_check / drawing_not_read_here.
    let p = with_evidence(
        &gable_10x8(),
        json!({
            "sheets": [{ "file": "roof.pdf", "page": 0, "role": "roof_plan", "title": "Roof plan",
                         "scale": 100.0, "origin_sheet_mm": [50.0, 200.0] }],
            "readings": [],
        }),
    );
    let v = check(&p);
    consistent(&v);
    let drawing = in_group(&v, "drawing");
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "drawing_not_read_here", "{i}");
    }
}

#[test]
fn ac1_a_building_without_a_roof_is_a_calc_error_and_an_object_off_the_roof_a_warning() {
    // `off_roof_cases.rs`: building B is all gables (no roof); a chimney
    // stands below A, off every face.
    let a = [
        (0.0, 0.0, 40.0),
        (12.0, 0.0, G),
        (12.0, 8.0, 40.0),
        (0.0, 8.0, G),
    ];
    let b = [(40.0, 0.0), (46.0, 0.0), (46.0, 6.0), (40.0, 6.0)];
    let mut p = Project::new("Two buildings");
    p.parts = vec![
        RoofPart::new(
            "A",
            a.iter().map(|&(x, y, d)| edge(x, y, d, 3.0, 0.5)).collect(),
        ),
        RoofPart::new(
            "B",
            b.iter().map(|&(x, y)| edge(x, y, G, 3.0, 0.5)).collect(),
        ),
    ];
    p.chimneys
        .push(support::buildings::square(6.0, -7.0, 0.6, 0.6, 1.0));
    let v = check(&p);
    consistent(&v);
    let errors = with_code(&v, "calc_error");
    assert_eq!(errors.len(), 1, "{v:#}");
    assert_eq!(errors[0]["status"], "warning");
    assert_eq!(errors[0]["target"]["part"], 1);
    assert!(errors[0]["detail"].is_string(), "{}", errors[0]);
    let off: Vec<Value> = with_code(&v, "calc_warning")
        .into_iter()
        .filter(|i| i["detail"] == "chimney_off_roof")
        .collect();
    assert_eq!(off.len(), 1, "{v:#}");
    assert_eq!(off[0]["status"], "warning");
    assert_eq!(off[0]["target"]["object"]["kind"], "chimney");
    assert_eq!(off[0]["target"]["object"]["index"], 0);
}

#[test]
fn ac1_calc_notices_are_ok_items() {
    // A half-hip above the ridge is an input notice; notices are
    // information, as in the app, so their items are `ok`.
    let mut p = tectora_core::examples::find("gable").unwrap().project();
    p.parts[0].edges[1].half_hip = Some(tectora_core::model::HalfHip {
        height: 50.0,
        pitch_deg: 50.0,
    });
    let v = check(&p);
    consistent(&v);
    for code in ["calc_notice", "input_notice"] {
        for i in with_code(&v, code) {
            assert_eq!(i["status"], "ok", "{i}");
        }
    }
    assert!(
        !with_code(&v, "input_notice").is_empty() || !with_code(&v, "calc_notice").is_empty(),
        "the half-hip above the ridge is reported: {v:#}"
    );
}

#[test]
fn ac1_a_job_too_complex_answers_not_calculated_not_an_error() {
    let p = with_evidence(&gable_10x8(), evidence(exact_readings()));
    let too_complex = Err(CommandError {
        code: "too_complex",
        detail: "too complex".into(),
    });
    let v = serde_json::to_value(tectora_core::roofcheck::run(&p, &too_complex, &[], &[])).unwrap();
    consistent(&v);
    let nc = with_code(&v, "not_calculated");
    assert_eq!(nc.len(), 1, "{v:#}");
    assert_eq!(nc[0]["group"], "calc");
    assert_eq!(nc[0]["status"], "cannot_check");
    assert_eq!(nc[0]["reason"], "not_calculated");
    assert_eq!(v["checked"]["calculation"], false);
    // Readings that need the roof cannot be compared.
    for id in [1, 2, 3, 4] {
        let i = reading(&v, id);
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "not_calculated", "{i}");
    }
}

// ------------------------------------------------------------------ AC 2

#[test]
fn ac2_readings_equal_to_the_closed_forms_are_all_ok() {
    let p = with_evidence(&gable_10x8(), evidence(exact_readings()));
    let v = check(&p);
    consistent(&v);
    let ev = with_code(&v, "evidence_reading");
    assert_eq!(ev.len(), 11, "{v:#}");
    for i in &ev {
        assert_eq!(i["group"], "evidence");
        assert_eq!(i["status"], "ok", "{i}");
        let (e, a, d, t) = (
            f(&i["expected"]),
            f(&i["actual"]),
            f(&i["difference"]),
            f(&i["tolerance"]),
        );
        assert!(d.abs() <= t, "{i}");
        // difference = calculation - drawing, rounded for output.
        assert!((d - (a - e)).abs() <= 0.011, "{i}");
        assert_eq!(i["unsure"], false, "{i}");
    }
    assert!(with_code(&v, "evidence_missing").is_empty());
    assert_eq!(v["checked"]["evidence"], true);
    // The calculation's own figures, to the output rounding.
    near(
        "roof area",
        f(&reading(&v, 1)["actual"]),
        roof_area(),
        0.011,
    );
    near("plan area", f(&reading(&v, 2)["actual"]), 80.0, 0.011);
    near("ridge", f(&reading(&v, 4)["actual"]), ridge(), 0.011);
    near("eave", f(&reading(&v, 5)["actual"]), 3.0, 0.011);
    near("pitch", f(&reading(&v, 6)["actual"]), 40.0, 0.011);
    near("wall 1", f(&reading(&v, 8)["actual"]), 10.0, 0.011);
    near("wall 2", f(&reading(&v, 9)["actual"]), 8.0, 0.011);
    near("extent x", f(&reading(&v, 10)["actual"]), 10.0, 0.011);
    near("extent y", f(&reading(&v, 11)["actual"]), 8.0, 0.011);
    // Units as the plan names them.
    assert_eq!(reading(&v, 1)["unit"], "m2");
    assert_eq!(reading(&v, 5)["unit"], "m");
    assert_eq!(reading(&v, 8)["unit"], "m");
    // Item carries its reading's target.
    let eave = reading(&v, 5);
    assert_eq!(eave["detail"], "eave_height");
    assert_eq!(eave["target"]["part"], 0);
    assert_eq!(eave["target"]["wall"], 0);
}

#[test]
fn ac2_one_reading_off_by_more_than_its_tolerance_is_the_only_warning() {
    let mut readings = exact_readings();
    readings[4] = json!({ "id": 5, "kind": "eave_height", "value": 3.2, "part": 0, "wall": 0, "text": "+3,200" });
    let p = with_evidence(&gable_10x8(), evidence(readings));
    let v = check(&p);
    consistent(&v);
    let warnings: Vec<Value> = with_code(&v, "evidence_reading")
        .into_iter()
        .filter(|i| i["status"] == "warning")
        .collect();
    assert_eq!(warnings.len(), 1, "{v:#}");
    let w = &warnings[0];
    assert_eq!(w["target"]["reading"], 5);
    assert_eq!(w["detail"], "eave_height");
    near("expected", f(&w["expected"]), 3.2, 1e-9);
    near("actual", f(&w["actual"]), 3.0, 0.005);
    near("difference", f(&w["difference"]), -0.2, 0.005);
    near("tolerance", f(&w["tolerance"]), 0.02, 1e-9);
    assert_eq!(v["status"], "warning");
}

/// Each reading kind just inside and just outside its tolerance (plan,
/// "Tolerances": areas 1 % or 0.05 m², heights 0.02 m, lengths and
/// extents 1 % or 0.02 m, overhang 0.02 m, pitch 0.1°). "1 % or x" is
/// read as the larger of the two (a floor for small values); the margins
/// below hold whether the 1 % is taken of the reading or the calculation.
#[test]
fn ac2_each_reading_kind_holds_at_its_tolerance_edge() {
    let a = roof_area();
    let cases: Vec<(&str, Value, Value)> = vec![
        (
            "roof_area",
            json!({ "kind": "roof_area", "value": a * 1.008 }),
            json!({ "kind": "roof_area", "value": a * 1.015 }),
        ),
        (
            "plan_area",
            json!({ "kind": "plan_area", "value": 80.0 * 0.992 }),
            json!({ "kind": "plan_area", "value": 80.0 * 0.985 }),
        ),
        (
            "area_by_pitch",
            json!({ "kind": "area_by_pitch", "value": a * 1.008, "pitch_deg": 40.0 }),
            json!({ "kind": "area_by_pitch", "value": a * 1.015, "pitch_deg": 40.0 }),
        ),
        (
            "ridge_height",
            json!({ "kind": "ridge_height", "value": ridge() + 0.015, "part": 0 }),
            json!({ "kind": "ridge_height", "value": ridge() + 0.03, "part": 0 }),
        ),
        (
            "eave_height",
            json!({ "kind": "eave_height", "value": 3.015, "part": 0, "wall": 2 }),
            json!({ "kind": "eave_height", "value": 2.97, "part": 0, "wall": 2 }),
        ),
        (
            "pitch",
            json!({ "kind": "pitch", "value": 40.05, "part": 0, "wall": 2 }),
            json!({ "kind": "pitch", "value": 40.2, "part": 0, "wall": 2 }),
        ),
        (
            "overhang",
            json!({ "kind": "overhang", "value": 0.015, "part": 0, "wall": 0 }),
            json!({ "kind": "overhang", "value": 0.03, "part": 0, "wall": 0 }),
        ),
        (
            "wall_length",
            json!({ "kind": "wall_length", "value": 10.08, "part": 0, "wall": 2 }),
            json!({ "kind": "wall_length", "value": 10.15, "part": 0, "wall": 2 }),
        ),
        (
            "wall_length (floor)",
            json!({ "kind": "wall_length", "value": 8.0 * 1.008, "part": 0, "wall": 3 }),
            json!({ "kind": "wall_length", "value": 8.0 * 1.015, "part": 0, "wall": 3 }),
        ),
        (
            "extent_x",
            json!({ "kind": "extent_x", "value": 10.08 }),
            json!({ "kind": "extent_x", "value": 9.85 }),
        ),
        (
            "extent_y (part)",
            json!({ "kind": "extent_y", "value": 8.06, "part": 0 }),
            json!({ "kind": "extent_y", "value": 8.12, "part": 0 }),
        ),
    ];
    let mut failures = Vec::new();
    for (name, inside, outside) in cases {
        for (mut r, want) in [(inside, "ok"), (outside, "warning")] {
            r["id"] = json!(1);
            let p = with_evidence(&gable_10x8(), evidence(vec![r.clone()]));
            let v = check(&p);
            consistent(&v);
            let got = reading(&v, 1);
            if got["status"] != want {
                failures.push(format!("{name}: {r} gave {got}, want {want}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ac2_absolute_tolerances_are_in_every_item() {
    let p = with_evidence(&gable_10x8(), evidence(exact_readings()));
    let v = check(&p);
    near("ridge", f(&reading(&v, 4)["tolerance"]), 0.02, 1e-9);
    near("eave", f(&reading(&v, 5)["tolerance"]), 0.02, 1e-9);
    near("pitch", f(&reading(&v, 6)["tolerance"]), 0.1, 1e-9);
    near("overhang", f(&reading(&v, 7)["tolerance"]), 0.02, 1e-9);
    // Relative ones are at least their floor.
    assert!(f(&reading(&v, 1)["tolerance"]) >= 0.05);
    assert!(f(&reading(&v, 8)["tolerance"]) >= 0.02);
}

#[test]
fn ac2_an_area_at_a_pitch_the_roof_does_not_have_cannot_be_checked() {
    let p = with_evidence(
        &gable_10x8(),
        evidence(vec![
            json!({ "id": 1, "kind": "area_by_pitch", "value": 50.0, "pitch_deg": 30.0 }),
            // 40.04° is the 40° group (matched within 0.05°).
            json!({ "id": 2, "kind": "area_by_pitch", "value": roof_area(), "pitch_deg": 40.04 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    let none = reading(&v, 1);
    assert_eq!(none["status"], "cannot_check", "{none}");
    assert_eq!(none["reason"], "no_pitch_group", "{none}");
    assert_eq!(reading(&v, 2)["status"], "ok", "{v:#}");
}

#[test]
fn ac2_an_unsure_reading_keeps_its_status_and_is_counted() {
    let mut readings = exact_readings();
    readings[6] = json!({ "id": 7, "kind": "overhang", "value": 0.0, "part": 0, "wall": 0,
                          "unsure": true, "note": "not dimensioned, used the default" });
    readings[3] = json!({ "id": 4, "kind": "ridge_height", "value": ridge() + 0.5, "part": 0, "unsure": true });
    let p = with_evidence(&gable_10x8(), evidence(readings));
    let v = check(&p);
    consistent(&v);
    assert_eq!(v["counts"]["unsure"], 2, "{v:#}");
    let ok = reading(&v, 7);
    assert_eq!(
        (ok["status"].as_str(), ok["unsure"].as_bool()),
        (Some("ok"), Some(true))
    );
    let off = reading(&v, 4);
    assert_eq!(
        (off["status"].as_str(), off["unsure"].as_bool()),
        (Some("warning"), Some(true))
    );
}

#[test]
fn ac2_a_reading_from_a_sheet_names_it_in_its_target() {
    let p = with_evidence(
        &gable_10x8(),
        json!({
            "sheets": [
                { "file": "roof.pdf", "page": 0, "role": "roof_plan", "title": "Roof plan" },
                { "file": "section.pdf", "page": 0, "role": "section", "title": "A-A" },
            ],
            "readings": [
                { "id": 7, "kind": "eave_height", "value": 3.0, "text": "+3,000", "sheet": 1,
                  "at_sheet_mm": [120.0, 80.0], "part": 0, "wall": 0 },
            ],
        }),
    );
    let v = check_with(&p, &[attachment("roof.pdf"), attachment("section.pdf")]);
    let i = reading(&v, 7);
    assert_eq!(i["target"]["sheet"], 1, "{i}");
    assert_eq!(i["status"], "ok", "{i}");
}

// ------------------------------------------------------------------ AC 3

#[test]
fn ac3_a_reading_whose_wall_or_part_is_gone_cannot_be_checked() {
    let p = with_evidence(
        &gable_10x8(),
        evidence(vec![
            json!({ "id": 1, "kind": "eave_height", "value": 3.0, "part": 0, "wall": 7 }),
            json!({ "id": 2, "kind": "pitch", "value": 40.0, "part": 3, "wall": 0 }),
            json!({ "id": 3, "kind": "ridge_height", "value": ridge(), "part": 3 }),
            json!({ "id": 4, "kind": "wall_length", "value": 10.0, "part": 0, "wall": 4 }),
            json!({ "id": 5, "kind": "roof_area", "value": roof_area(), "sheet": 5 }),
            json!({ "id": 6, "kind": "extent_x", "value": 10.0, "part": 9 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    for id in 1..=6 {
        let i = reading(&v, id);
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "target_missing", "{i}");
    }
}

#[test]
fn ac3_a_wall_deleted_after_recording_turns_its_reading_into_target_missing() {
    // Recorded on the five-wall front (wall 4 exists), then a wall is
    // deleted in the editor: indices are not remapped (R3, Q3).
    let mut p = with_evidence(
        &merged_front(),
        evidence(vec![
            json!({ "id": 1, "kind": "wall_length", "value": 10.0, "part": 0, "wall": 4 }),
        ]),
    );
    assert_eq!(reading(&check(&p), 1)["status"], "warning");
    p.parts[0].edges.remove(1);
    let v = check(&p);
    consistent(&v);
    let i = reading(&v, 1);
    assert_eq!(i["status"], "cannot_check", "{i}");
    assert_eq!(i["reason"], "target_missing", "{i}");
}

#[test]
fn ac3_a_reading_of_every_kind_on_an_empty_job_does_not_panic() {
    let kinds = [
        "roof_area",
        "plan_area",
        "area_by_pitch",
        "ridge_height",
        "eave_height",
        "pitch",
        "overhang",
        "wall_length",
        "extent_x",
        "extent_y",
    ];
    let readings: Vec<Value> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| json!({ "id": i + 1, "kind": k, "value": 1.0, "part": 0, "wall": 0, "pitch_deg": 30.0 }))
        .collect();
    let p = with_evidence(&Project::new("empty"), evidence(readings));
    let v = check(&p);
    consistent(&v);
    for id in 1..=kinds.len() as u64 {
        assert_ne!(reading(&v, id)["status"], "ok", "{v:#}");
    }
}

// ------------------------------------------------------------- process

fn attachment(name: &str) -> Attachment {
    Attachment {
        name: name.into(),
        size: 1000,
        modified_ms: 0,
    }
}

fn with_sheet(p: &Project, file: &str) -> Project {
    with_evidence(
        p,
        json!({
            "sheets": [{ "file": file, "page": 0, "role": "roof_plan", "title": "Roof plan",
                         "scale": 100.0, "origin_sheet_mm": [50.0, 200.0] }],
            "readings": [{ "id": 1, "kind": "pitch", "value": 40.0, "part": 0, "wall": 0, "sheet": 0 }],
        }),
    )
}

#[test]
fn process_a_sheet_not_attached_and_empty_job_data_are_warnings() {
    let p = with_sheet(&gable_10x8(), "D.1.1.06.pdf");
    let v = check_with(&p, &[attachment("other.pdf")]);
    consistent(&v);
    let na = with_code(&v, "sheet_not_attached");
    assert_eq!(na.len(), 1, "{v:#}");
    assert_eq!(na[0]["group"], "process");
    assert_eq!(na[0]["status"], "warning");
    assert_eq!(na[0]["target"]["sheet"], 0);
    assert_eq!(na[0]["file"], "D.1.1.06.pdf");
    assert_eq!(with_code(&v, "job_data_missing").len(), 1, "{v:#}");
    assert_eq!(with_code(&v, "job_data_missing")[0]["status"], "warning");
    assert_eq!(with_code(&v, "notes_empty").len(), 1, "{v:#}");
    assert_eq!(with_code(&v, "notes_empty")[0]["status"], "warning");
}

#[test]
fn process_an_attached_sheet_and_filled_job_data_give_no_process_warning() {
    let mut p = with_sheet(&gable_10x8(), "D.1.1.06.pdf");
    p.notes = "Checked against D.1.1.06; overhang assumed.".into();
    p.job.number = "Z-1".into();
    p.job.customer = "Novák".into();
    p.job.address = "Brno".into();
    let v = check_with(&p, &[attachment("D.1.1.06.pdf")]);
    consistent(&v);
    let process: Vec<Value> = in_group(&v, "process")
        .into_iter()
        .filter(|i| i["status"] != "ok")
        .collect();
    assert!(process.is_empty(), "{process:#?}");
}

#[test]
fn process_items_need_evidence() {
    // Q5: a hand-drawn job with empty notes and no job data gets none.
    let v = check(&gable_10x8());
    assert!(in_group(&v, "process").is_empty(), "{v:#}");
}

// ------------------------------------------------------------- answer

#[test]
fn the_answer_is_capped_with_warnings_kept_first() {
    // 500 mismatching wall-length readings (warnings) and 500 walls whose
    // outline lies on the drawing (ok): over MAX_ITEMS = 1000. The roof is
    // not calculated (passed in as too complex, so the test stays fast);
    // wall lengths come from the walls themselves.
    let n = 500;
    let pts: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            (20.0 * a.cos(), 20.0 * a.sin())
        })
        .collect();
    let base = uniform(&pts, G, 3.0, 0.0);
    let readings: Vec<Value> = (0..n)
        .map(|i| json!({ "id": i + 1, "kind": "wall_length", "value": 5.0, "part": 0, "wall": i }))
        .collect();
    let mut ev = evidence(readings);
    ev["sheets"] = json!([{ "file": "roof.pdf", "page": 0, "role": "roof_plan", "title": "Roof plan",
                            "scale": 100.0, "origin_sheet_mm": [300.0, 300.0] }]);
    let p = with_evidence(&base, ev);
    struct Everywhere;
    impl tectora_core::roofcheck::DrawnLines for Everywhere {
        fn share(&self, _: [f64; 2], _: [f64; 2], _: f64) -> f64 {
            1.0
        }
    }
    let fit = tectora_core::roofcheck::SheetFit {
        scale: 100.0,
        origin_sheet_mm: [300.0, 300.0],
    };
    let too_complex = Err(CommandError {
        code: "too_complex",
        detail: "too complex".into(),
    });
    let v = serde_json::to_value(tectora_core::roofcheck::run(
        &p,
        &too_complex,
        &[attachment("roof.pdf")],
        &[(
            0,
            fit,
            tectora_core::roofcheck::SheetLines::Lines(&Everywhere),
        )],
    ))
    .unwrap();
    assert_eq!(v["truncated"], true, "{}", v["counts"]);
    assert_eq!(items(&v).len(), 1000);
    let warnings = items(&v)
        .iter()
        .filter(|i| i["status"] == "warning")
        .count();
    assert!(warnings >= n, "every warning kept: {warnings}");
    all_numbers_finite(&v);
}

#[test]
fn a_job_with_evidence_opens_into_the_model_field_not_unknown_keys() {
    // The evidence is a model field of format 5, not an unknown key kept
    // in `Project::extra`.
    let p = with_evidence(&gable_10x8(), evidence(exact_readings()));
    assert!(p.extra.get("evidence").is_none(), "{:?}", p.extra.keys());
    let back: Value = serde_json::from_str(&p.to_json().unwrap()).unwrap();
    assert_eq!(back["evidence"]["readings"].as_array().unwrap().len(), 11);
    assert_eq!(back["evidence"]["readings"][4]["kind"], "eave_height");
}

#[test]
fn the_closed_forms_describe_the_test_gable() {
    // Guard on the test itself: the core gives the 10 x 8 m gable the
    // closed-form area and ridge the readings above are built from.
    let roof = calc(&gable_10x8());
    near("area", roof.area, roof_area(), 1e-3);
    near("ridge", roof.max_z(), ridge(), 1e-3);
}
