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
    // TEST-004: the registered roof plan is named, sheet by sheet.
    assert_eq!(v["checked"]["sheets"][0]["sheet"], 0, "{v:#}");
    assert!(
        drawing
            .iter()
            .any(|i| i["code"] == "drawing_not_checked" && i["target"]["sheet"] == 0),
        "{v:#}"
    );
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

// =================================================== fix round 1 (roof-check)
//
// Regression tests of the verified review findings
// (`target/work/roof-check/fix-r1.md`, contract in `fix-r1-tests.md`).

/// Two buildings (TEST-003): A, a 10 × 8 m hip at 40° with its eaves at
/// 3.0 m and a 0.5 m overhang, its back wall (wall 2) at 30° with the eave
/// at 3.5 m; B, a 6 × 6 m gable at 45° at x = 20, eaves 2.5 m, no overhang
/// on its eave walls (0 and 2) and 0.3 m on its gable walls (1 and 3), so
/// B's ridge has the closed form 2.5 + 3 tan 45° = 5.5 m.
fn two_buildings() -> Project {
    let mut p = Project::new("two buildings");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges: vec![
            edge(0.0, 0.0, 40.0, 3.0, 0.5),
            edge(10.0, 0.0, 40.0, 3.0, 0.5),
            edge(10.0, 8.0, 30.0, 3.5, 0.5),
            edge(0.0, 8.0, 40.0, 3.0, 0.5),
        ],
    });
    p.parts.push(RoofPart {
        height: None,
        name: "B".into(),
        edges: vec![
            edge(20.0, 0.0, 45.0, 2.5, 0.0),
            edge(26.0, 0.0, G, 2.5, 0.3),
            edge(26.0, 6.0, 45.0, 2.5, 0.0),
            edge(20.0, 6.0, G, 2.5, 0.3),
        ],
    });
    p
}

const B_RIDGE: f64 = 5.5;

#[test]
fn the_two_buildings_calculate_with_bs_closed_form_ridge() {
    // Guard on the fixture: B's ridge is its closed form, A's is higher.
    let p = two_buildings();
    let roofs = commands::generate(&p).expect("both buildings calculate");
    let h = tectora_core::quantities::heights_of(&roofs, &p);
    assert_eq!(h.len(), 2);
    near("B ridge", h[1].top.unwrap(), B_RIDGE, 1e-3);
    assert!(h[0].top.unwrap() > B_RIDGE + 0.1, "{:?}", h[0].top);
}

#[test]
fn ac2_an_overhang_reading_is_compared_with_its_wall() {
    // TEST-003 (mutant E1: an overhang compared with 0).
    let p = with_evidence(
        &two_buildings(),
        evidence(vec![
            json!({ "id": 1, "kind": "overhang", "value": 0.5, "part": 0, "wall": 0 }),
            json!({ "id": 2, "kind": "overhang", "value": 0.3, "part": 0, "wall": 1 }),
            json!({ "id": 3, "kind": "overhang", "value": 0.3, "part": 1, "wall": 1 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
    let wrong = reading(&v, 2);
    assert_eq!(wrong["status"], "warning", "{wrong}");
    assert_eq!(f(&wrong["actual"]), 0.5, "{wrong}");
    assert_eq!(reading(&v, 3)["status"], "ok", "{v:#}");
}

#[test]
fn ac2_extents_without_a_part_span_every_building() {
    // TEST-003 (mutant E2: the extent of the first building only).
    let p = with_evidence(
        &two_buildings(),
        evidence(vec![
            json!({ "id": 1, "kind": "extent_x", "value": 26.0 }),
            json!({ "id": 2, "kind": "extent_x", "value": 10.0 }),
            json!({ "id": 3, "kind": "extent_x", "value": 6.0, "part": 1 }),
            json!({ "id": 4, "kind": "extent_y", "value": 8.0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 2)["status"], "warning", "{v:#}");
    assert_eq!(reading(&v, 3)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 4)["status"], "ok", "{v:#}");
}

#[test]
fn ac2_a_ridge_height_is_its_own_buildings() {
    // TEST-003 (mutant E5: the ridge of building 0 whatever `part` says).
    let p = with_evidence(
        &two_buildings(),
        evidence(vec![
            json!({ "id": 1, "kind": "ridge_height", "value": B_RIDGE, "part": 1 }),
            json!({ "id": 2, "kind": "ridge_height", "value": B_RIDGE, "part": 0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 2)["status"], "warning", "{v:#}");
}

#[test]
fn ac2_an_eave_reading_takes_its_wall_or_the_nearest_level_eave() {
    // TEST-003 (mutants E4, E14).
    let p = with_evidence(
        &two_buildings(),
        evidence(vec![
            json!({ "id": 1, "kind": "eave_height", "value": 3.5, "part": 0, "wall": 2 }),
            json!({ "id": 2, "kind": "eave_height", "value": 3.0, "part": 0, "wall": 2 }),
            json!({ "id": 3, "kind": "eave_height", "value": 3.5, "part": 0 }),
            json!({ "id": 4, "kind": "eave_height", "value": 3.0, "part": 0 }),
            json!({ "id": 5, "kind": "eave_height", "value": 2.5, "part": 1 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 2)["status"], "warning", "{v:#}");
    let nearest = reading(&v, 3);
    assert_eq!(nearest["status"], "ok", "{nearest}");
    assert_eq!(f(&nearest["actual"]), 3.5, "{nearest}");
    let nearest = reading(&v, 4);
    assert_eq!(nearest["status"], "ok", "{nearest}");
    assert_eq!(f(&nearest["actual"]), 3.0, "{nearest}");
    assert_eq!(reading(&v, 5)["status"], "ok", "{v:#}");
}

#[test]
fn ac2_an_area_by_pitch_is_its_group_only() {
    // TEST-003 (mutants E15, E9): the 30° group is not the whole roof, and
    // a pitch 0.06° off a group has none.
    let p = two_buildings();
    let roofs = commands::generate(&p).unwrap();
    let groups = tectora_core::quantities::area_by_pitch_in(&roofs, &p);
    let g30 = groups
        .iter()
        .find(|(pitch, _)| (pitch - 30.0).abs() < 1e-6)
        .map(|&(_, a)| a)
        .expect("a 30° group");
    let total: f64 = groups.iter().map(|&(_, a)| a).sum();
    assert!(total > g30 + 10.0, "{groups:?}");
    let p = with_evidence(
        &p,
        evidence(vec![
            json!({ "id": 1, "kind": "area_by_pitch", "value": g30, "pitch_deg": 30.0 }),
            json!({ "id": 2, "kind": "area_by_pitch", "value": total, "pitch_deg": 30.0 }),
            json!({ "id": 3, "kind": "area_by_pitch", "value": g30, "pitch_deg": 30.06 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 2)["status"], "warning", "{v:#}");
    let none = reading(&v, 3);
    assert_eq!(none["status"], "cannot_check", "{none}");
    assert_eq!(none["reason"], "no_pitch_group", "{none}");
}

#[test]
fn ac2_small_values_keep_their_floor() {
    // TEST-003 (mutants E6, E7): areas at least 0.05 m², lengths at least
    // 0.02 m. A 2 × 2 m gable and a 0.5 × 0.5 m hip (plan area 4.25 m²,
    // 1 % is under the floor) with its 0.5 m walls.
    let mut p = rect(
        2.0,
        2.0,
        [
            (40.0, 3.0, 0.0),
            (G, 3.0, 0.0),
            (40.0, 3.0, 0.0),
            (G, 3.0, 0.0),
        ],
    );
    p.parts.push(RoofPart {
        height: None,
        name: "B".into(),
        edges: vec![
            edge(10.0, 0.0, 40.0, 3.0, 0.0),
            edge(10.5, 0.0, 40.0, 3.0, 0.0),
            edge(10.5, 0.5, 40.0, 3.0, 0.0),
            edge(10.0, 0.5, 40.0, 3.0, 0.0),
        ],
    });
    let roofs = commands::generate(&p).unwrap();
    let plan: f64 = tectora_core::quantities::area_by_pitch_in(&roofs, &p)
        .iter()
        .map(|&(pitch, a)| a * cos(pitch))
        .sum();
    let p = with_evidence(
        &p,
        evidence(vec![
            json!({ "id": 1, "kind": "plan_area", "value": plan + 0.045 }),
            json!({ "id": 2, "kind": "plan_area", "value": plan + 0.06 }),
            json!({ "id": 3, "kind": "wall_length", "value": 0.515, "part": 1, "wall": 0 }),
            json!({ "id": 4, "kind": "wall_length", "value": 0.53, "part": 1, "wall": 0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    let ok = reading(&v, 1);
    assert_eq!(ok["status"], "ok", "{ok}");
    assert_eq!(f(&ok["tolerance"]), 0.05, "{ok}");
    assert_eq!(reading(&v, 2)["status"], "warning", "{v:#}");
    let ok = reading(&v, 3);
    assert_eq!(ok["status"], "ok", "{ok}");
    assert_eq!(f(&ok["tolerance"]), 0.02, "{ok}");
    assert_eq!(reading(&v, 4)["status"], "warning", "{v:#}");
}

#[test]
fn ac2_gable_faces_do_not_count_into_the_plan_area() {
    // TEST-003 (mutant E3): the clad gable walls of the 10 × 8 m gable are
    // vertical faces; the plan area stays 80 m².
    let mut p = gable_10x8();
    p.parts[0].edges[1].clad = true;
    p.parts[0].edges[3].clad = true;
    let p = with_evidence(
        &p,
        evidence(vec![json!({ "id": 1, "kind": "plan_area", "value": 80.0 })]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
}

#[test]
fn ac3_a_ridge_reading_without_a_part_is_target_missing() {
    // TEST-003 (mutant E13), read from a file as a foreign writer may give it.
    let p = with_evidence(
        &two_buildings(),
        evidence(vec![
            json!({ "id": 1, "kind": "ridge_height", "value": B_RIDGE }),
        ]),
    );
    let v = check(&p);
    let i = reading(&v, 1);
    assert_eq!(i["status"], "cannot_check", "{i}");
    assert_eq!(i["reason"], "target_missing", "{i}");
}

// ------------------------------------------------------------- MATH-001

/// A 12 × 8 m roof (`tests/t4.py` of the math review): wall 0 at 60° with
/// a pitch break at 5.0 m to 25°, wall 1 a gable with a half-hip from
/// 5.5 m at 50°, wall 2 at 60° with the same break and its eave at 3.5 m,
/// wall 3 at 45°.
fn mansard_half_hip() -> Project {
    let mut p = project(vec![
        edge(0.0, 0.0, 60.0, 3.0, 0.4),
        edge(12.0, 0.0, G, 3.0, 0.2),
        edge(12.0, 8.0, 60.0, 3.5, 0.4),
        edge(0.0, 8.0, 45.0, 3.0, 0.4),
    ]);
    let brk = tectora_core::model::PitchBreak {
        height: 5.0,
        pitch_deg: 25.0,
    };
    p.parts[0].edges[0].breaks = vec![brk.clone()];
    p.parts[0].edges[2].breaks = vec![brk];
    p.parts[0].edges[1].half_hip = Some(tectora_core::model::HalfHip {
        height: 5.5,
        pitch_deg: 50.0,
    });
    p
}

#[test]
fn math001_a_pitch_reading_matches_any_pitch_of_its_wall() {
    let p = with_evidence(
        &mansard_half_hip(),
        evidence(vec![
            json!({ "id": 1, "kind": "pitch", "value": 60.0, "part": 0, "wall": 0 }),
            json!({ "id": 2, "kind": "pitch", "value": 25.0, "part": 0, "wall": 0 }),
            json!({ "id": 3, "kind": "pitch", "value": 50.0, "part": 0, "wall": 1 }),
            json!({ "id": 4, "kind": "pitch", "value": 45.0, "part": 0, "wall": 3 }),
            json!({ "id": 5, "kind": "pitch", "value": 35.0, "part": 0, "wall": 0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    for id in [1, 2, 3, 4] {
        let i = reading(&v, id);
        assert_eq!(i["status"], "ok", "{i}");
        assert!(f(&i["difference"]).abs() <= f(&i["tolerance"]), "{i}");
    }
    // A pitch the wall does not have still warns.
    assert_eq!(reading(&v, 5)["status"], "warning", "{v:#}");
}

#[test]
fn math001_an_eave_reading_of_a_half_hip_wall_matches_its_height() {
    let p = with_evidence(
        &mansard_half_hip(),
        evidence(vec![
            json!({ "id": 1, "kind": "eave_height", "value": 5.5, "part": 0, "wall": 1 }),
            json!({ "id": 2, "kind": "eave_height", "value": 3.5, "part": 0, "wall": 2 }),
            json!({ "id": 3, "kind": "eave_height", "value": 4.2, "part": 0, "wall": 1 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 2)["status"], "ok", "{v:#}");
    assert_eq!(reading(&v, 3)["status"], "warning", "{v:#}");
}

#[test]
fn math001_a_pitch_reading_of_a_gable_wall_cannot_be_checked() {
    // A gable without a half-hip has no roof pitch: 90 is the model's
    // gable marker. Contract (fix-r1-tests.md): `cannot_check` with the
    // reason `gable_wall`, never compared with 90.
    let p = with_evidence(
        &gable_10x8(),
        evidence(vec![
            json!({ "id": 1, "kind": "pitch", "value": 40.0, "part": 0, "wall": 1 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    let i = reading(&v, 1);
    assert_eq!(i["status"], "cannot_check", "{i}");
    assert_eq!(i["reason"], "gable_wall", "{i}");
    assert!(
        i.get("actual").is_none_or(|a| a.as_f64() != Some(90.0)),
        "{i}"
    );
}

// ------------------------------------------------------------- MATH-002

#[test]
fn math002_an_area_by_pitch_sums_every_group_within_the_tolerance() {
    // `tests/t7.py`: a 10 × 8 m hip at 39.98° / 40.02° (as pitches derived
    // from a ridge height come out); "40°: 104.43 m²" on the drawing is the
    // whole roof.
    let p = rect(
        10.0,
        8.0,
        [
            (39.98, 3.0, 0.0),
            (40.02, 3.0, 0.0),
            (39.98, 3.0, 0.0),
            (40.02, 3.0, 0.0),
        ],
    );
    let roofs = commands::generate(&p).unwrap();
    let groups = tectora_core::quantities::area_by_pitch_in(&roofs, &p);
    assert_eq!(groups.len(), 2, "two groups: {groups:?}");
    let total: f64 = groups.iter().map(|&(_, a)| a).sum();
    let lower = groups[0].1;
    let p = with_evidence(
        &p,
        evidence(vec![
            json!({ "id": 1, "kind": "area_by_pitch", "value": total, "pitch_deg": 40.0 }),
            json!({ "id": 2, "kind": "area_by_pitch", "value": lower, "pitch_deg": 40.0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    let all = reading(&v, 1);
    assert_eq!(all["status"], "ok", "{all}");
    near("actual", f(&all["actual"]), total, 0.01);
    assert_eq!(reading(&v, 2)["status"], "warning", "{v:#}");
}

// ------------------------------------------------------- MATH-003 / 004

#[test]
fn math003_an_eave_reading_has_one_answer_with_and_without_its_wall() {
    // `tests/t7.py`: every eave at 3.0249 m, reading 3.00. Unrounded the
    // difference is 0.0249 > 0.02 with or without `wall`; the level eaves
    // were rounded to 3.02 first and passed without it.
    let p = rect(10.0, 8.0, [(40.0, 3.0249, 0.0); 4]);
    let p = with_evidence(
        &p,
        evidence(vec![
            json!({ "id": 1, "kind": "eave_height", "value": 3.0, "part": 0, "wall": 0 }),
            json!({ "id": 2, "kind": "eave_height", "value": 3.0, "part": 0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    let (with_wall, without) = (reading(&v, 1), reading(&v, 2));
    assert_eq!(with_wall["status"], "warning", "{with_wall}");
    assert_eq!(without["status"], with_wall["status"], "{without}");
    assert_eq!(without["actual"], with_wall["actual"], "{without}");
}

/// `ok` exactly when the printed difference is within the printed
/// tolerance (an AI reads the item that way).
fn printed_status_agrees(i: &Value) {
    let (d, t) = (f(&i["difference"]), f(&i["tolerance"]));
    let ok = i["status"] == "ok";
    assert_eq!(
        ok,
        d.abs() <= t,
        "status contradicts |difference| <= tolerance: {i}"
    );
}

#[test]
fn math004_at_the_tolerance_edge_the_printed_numbers_agree_with_the_status() {
    // `tests/t2.py`: ridge 6.796 against 6.776 gave `difference -0.02,
    // tolerance 0.02, warning`. Readings around both edges, in 0.1 mm steps.
    let mut readings = Vec::new();
    let mut id = 0;
    for k in -10..=10 {
        for sign in [-1.0, 1.0] {
            id += 1;
            let off = sign * (0.02 + f64::from(k) * 0.000_05);
            readings.push(
                json!({ "id": id, "kind": "ridge_height", "value": ridge() + off, "part": 0 }),
            );
            id += 1;
            readings.push(json!({ "id": id, "kind": "pitch", "value": 40.0 + sign * (0.1 + f64::from(k) * 0.000_3), "part": 0, "wall": 0 }));
        }
    }
    let p = with_evidence(&gable_10x8(), evidence(readings));
    let v = check(&p);
    consistent(&v);
    let ev = with_code(&v, "evidence_reading");
    assert_eq!(ev.len(), id as usize, "{v:#}");
    for i in &ev {
        printed_status_agrees(i);
    }
}

// ---------------------------------------------------------------- BUG-7

#[test]
fn bug7_whole_job_areas_are_not_compared_with_a_roof_that_failed() {
    // `repro/bug7.json`: the gable with a corner moved so two walls cross.
    // The calculation answers without a roof for the building
    // (`model_problem` / `walls_overlap`); a roof or plan area read from
    // the drawing was compared with 0 m², an area by pitch said
    // `no_pitch_group`.
    let mut p = gable_10x8();
    p.parts[0].edges[2].start = tectora_core::geom::Point2::new(0.0, -8.0);
    let p = with_evidence(
        &p,
        evidence(vec![
            json!({ "id": 1, "kind": "roof_area", "value": roof_area() }),
            json!({ "id": 2, "kind": "plan_area", "value": 80.0 }),
            json!({ "id": 3, "kind": "area_by_pitch", "value": roof_area(), "pitch_deg": 40.0 }),
            json!({ "id": 4, "kind": "ridge_height", "value": ridge(), "part": 0 }),
        ]),
    );
    let v = check(&p);
    consistent(&v);
    // Guard on the input: the building has no roof (its walls overlap).
    assert!(
        items(&v)
            .iter()
            .any(|i| i["code"] == "model_problem" || i["code"] == "calc_error"),
        "{v:#}"
    );
    for id in [1, 2, 3, 4] {
        let i = reading(&v, id);
        assert_eq!(i["status"], "cannot_check", "reading {id}: {i}");
        assert_eq!(i["reason"], "not_calculated", "reading {id}: {i}");
    }
}

// ------------------------------------------------------------- ARCH-001

#[test]
fn arch001_a_job_over_the_limits_answers_its_reason_first_and_stops() {
    // A file over the limits (a part with 600 walls, 1500 extent readings
    // that all mismatch): the app's check walked readings × walls and the
    // 1000-item cap cut the `not_calculated` item behind the warnings.
    let n = 600;
    let pts: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
            (20.0 * a.cos(), 20.0 * a.sin())
        })
        .collect();
    let base = uniform(&pts, 40.0, 3.0, 0.5);
    let readings: Vec<Value> = (0..1500)
        .map(|i| json!({ "id": i + 1, "kind": "extent_x", "value": 1.0 }))
        .collect();
    let p = with_evidence(&base, evidence(readings));
    assert_eq!(p.check_input().unwrap_err().code, "too_many");
    let start = std::time::Instant::now();
    let v = check(&p);
    consistent(&v);
    let its = items(&v);
    assert_eq!(its[0]["code"], "not_calculated", "{}", its[0]);
    assert_eq!(its[0]["detail"], "too_many", "{}", its[0]);
    assert_eq!(v["truncated"], false, "{}", v["counts"]);
    assert!(
        with_code(&v, "evidence_reading").is_empty(),
        "no reading is compared on a job over the limits: {}",
        v["counts"]
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn test003_a_job_with_a_value_out_of_range_answers_its_reason_first_and_stops() {
    // TEST-003 (release-0.13.0 review): the `out_of_range` twin of the test
    // above; 500 mismatching readings (within the evidence limits) would
    // each be an item if the check went on.
    let mut base = gable_10x8();
    base.parts[0].edges[1].start.x = 1.0e7;
    let readings: Vec<Value> = (0..500)
        .map(|i| json!({ "id": i + 1, "kind": "extent_x", "value": 1.0 }))
        .collect();
    let p = with_evidence(&base, evidence(readings));
    assert_eq!(p.check_input().unwrap_err().code, "out_of_range");
    let v = check(&p);
    consistent(&v);
    let its = items(&v);
    assert_eq!(its.len(), 1, "{}", v["counts"]);
    assert_eq!(its[0]["code"], "not_calculated", "{}", its[0]);
    assert_eq!(its[0]["detail"], "out_of_range", "{}", its[0]);
    assert!(with_code(&v, "evidence_reading").is_empty());
}

// ------------------------------------------------------------- ERR-005

#[test]
fn err005_an_out_of_range_reading_is_flagged_not_the_whole_roof() {
    // `tests/evidence-value-1e7.tectora`: evidence is metadata; a bad
    // value from a file makes its own item `cannot_check` / `out_of_range`
    // and the roof is still calculated.
    let p = with_evidence(
        &gable_10x8(),
        evidence(vec![
            json!({ "id": 1, "kind": "roof_area", "value": 1.0e7 }),
            json!({ "id": 2, "kind": "plan_area", "value": 80.0 }),
            json!({ "id": 3, "kind": "area_by_pitch", "value": 10.0, "pitch_deg": 1.0e300 }),
        ]),
    );
    assert!(p.check_input().is_ok(), "{:?}", p.check_input());
    let v = check(&p);
    consistent(&v);
    assert!(with_code(&v, "not_calculated").is_empty(), "{v:#}");
    assert_eq!(v["checked"]["calculation"], true);
    for id in [1, 3] {
        let i = reading(&v, id);
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "out_of_range", "{i}");
    }
    assert_eq!(reading(&v, 2)["status"], "ok", "{v:#}");
}

#[test]
fn err005_a_roof_plan_with_its_scale_out_of_range_is_not_checked_and_says_so() {
    // `tests/evidence-scale-0.tectora`.
    let p = with_evidence(
        &gable_10x8(),
        json!({ "sheets": [{ "file": "a.pdf", "page": 0, "role": "roof_plan", "title": "",
                             "scale": 0.0, "origin_sheet_mm": [50.0, 200.0] }],
                "readings": [{ "id": 1, "kind": "plan_area", "value": 80.0, "sheet": 0 }] }),
    );
    assert!(p.check_input().is_ok(), "{:?}", p.check_input());
    let v = check_with(&p, &[attachment("a.pdf")]);
    consistent(&v);
    assert!(with_code(&v, "not_calculated").is_empty(), "{v:#}");
    let d: Vec<Value> = in_group(&v, "drawing")
        .into_iter()
        .filter(|i| i["reason"] == "out_of_range")
        .collect();
    assert_eq!(d.len(), 1, "{v:#}");
    assert_eq!(d[0]["code"], "drawing_not_checked", "{}", d[0]);
    assert_eq!(d[0]["target"]["sheet"], 0, "{}", d[0]);
    assert_eq!(reading(&v, 1)["status"], "ok", "{v:#}");
}

// ------------------------------------------------------- ERR-002 / BUG-3

#[test]
fn err002_roof_plans_over_the_cap_each_say_they_were_not_checked() {
    // Five roof plans with scale and origin: the fifth was dropped from
    // the drawing check without an item. Contract (fix-r1-tests.md): one
    // `drawing_not_checked` / `too_many_sheets` per roof plan over the cap,
    // with its `target.sheet` and `file`.
    let sheets: Vec<Value> = (0..6)
        .map(|i| {
            json!({ "file": format!("p{i}.pdf"), "page": 0, "role": "roof_plan", "title": "",
                         "scale": 100.0, "origin_sheet_mm": [50.0, 200.0] })
        })
        .collect();
    let p = with_evidence(&gable_10x8(), json!({ "sheets": sheets, "readings": [] }));
    let files: Vec<Attachment> = (0..6).map(|i| attachment(&format!("p{i}.pdf"))).collect();
    let v = check_with(&p, &files);
    consistent(&v);
    let over: Vec<Value> = with_code(&v, "drawing_not_checked")
        .into_iter()
        .filter(|i| i["reason"] == "too_many_sheets")
        .collect();
    assert_eq!(over.len(), 2, "{v:#}");
    for (i, sheet) in over.iter().zip([4, 5]) {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["target"]["sheet"], sheet, "{i}");
        assert_eq!(i["file"], format!("p{sheet}.pdf"), "{i}");
    }
}

// -------------------------------------------------------- ARCH-003 / BUG-4

#[test]
fn arch003_a_job_whose_evidence_was_cleared_is_a_job_without_evidence() {
    // Contract (fix-r1-tests.md): clearing keeps `next_reading_id` in an
    // otherwise empty evidence; the check treats it as no evidence.
    let p = with_evidence(
        &gable_10x8(),
        json!({ "sheets": [], "readings": [], "next_reading_id": 12 }),
    );
    let v = check(&p);
    consistent(&v);
    assert!(in_group(&v, "process").is_empty(), "{v:#}");
    assert_eq!(v["checked"]["evidence"], false);
    let missing = with_code(&v, "evidence_missing");
    assert_eq!(missing.len(), 1, "{v:#}");
}

// ---------------------------------------------------------------- TEST-008

#[test]
fn heights_of_a_roof_with_a_pitch_break() {
    // TEST-008 (mutants H1, H2): 10 × 8 m gable, eaves 3.0 m, wall 0 at 40°
    // with a break at 5.0 m to 25°, wall 2 at 40° with its eave at 3.5 m.
    let mut p = gable_10x8();
    p.parts[0].edges[0].breaks = vec![tectora_core::model::PitchBreak {
        height: 5.0,
        pitch_deg: 25.0,
    }];
    p.parts[0].edges[2].eave_height = 3.5;
    let roofs = commands::generate(&p).unwrap();
    let h = tectora_core::quantities::heights_of(&roofs, &p);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].eaves, vec![3.0, 3.5], "{:?}", h[0]);
    assert_eq!(h[0].pitch_breaks, vec![5.0], "{:?}", h[0]);
    let top = h[0].top.expect("a roof");
    assert!(top > 5.0 && top < ridge() + 0.5, "{top}");
}

// ---------------------------------------------------------------- TEST-009

#[test]
fn process_a_decomposed_file_name_is_the_same_file() {
    // TEST-009 (mutant P1): macOS writes decomposed names.
    let p = with_sheet(&gable_10x8(), "P\u{016f}dorys.pdf");
    let v = check_with(&p, &[attachment("Pu\u{030a}dorys.pdf")]);
    assert!(with_code(&v, "sheet_not_attached").is_empty(), "{v:#}");
}

#[test]
fn process_each_missing_job_field_is_reported() {
    // TEST-009 (mutant P2): number, customer and address one at a time,
    // empty or whitespace only.
    for field in ["number", "customer", "address"] {
        for empty in ["", "  \t"] {
            let mut p = with_sheet(&gable_10x8(), "plan.pdf");
            p.notes = "Checked.".into();
            p.job.number = "Z-1".into();
            p.job.customer = "Novák".into();
            p.job.address = "Brno".into();
            match field {
                "number" => p.job.number = empty.into(),
                "customer" => p.job.customer = empty.into(),
                _ => p.job.address = empty.into(),
            }
            let v = check_with(&p, &[attachment("plan.pdf")]);
            assert_eq!(
                with_code(&v, "job_data_missing").len(),
                1,
                "{field} = {empty:?}: {v:#}"
            );
        }
    }
}

#[test]
fn math002_plan_area_is_the_gross_plan_projection_with_windows_chimneys_and_openings() {
    // MATH-002 (release-0.13.0 review): a drawing's plan area does not
    // deduct roof windows, chimneys or openings; the reading is compared
    // with the roof's plan projection (80 m² here), not the net area.
    use support::buildings::square;
    for (what, add) in [
        ("window", 0usize),
        ("chimney", 1),
        ("opening", 2),
        ("all three", 3),
    ] {
        let mut p = gable_10x8();
        if add == 0 || add == 3 {
            p.windows.push(tectora_core::model::RoofWindow {
                x: 4.0,
                y: 1.0,
                width: 1.0,
                height: 1.4,
            });
        }
        if add == 1 || add == 3 {
            p.chimneys.push(square(2.0, 1.5, 1.0, 1.0, 9.0));
        }
        if add == 2 || add == 3 {
            p.roof_openings.push(square(7.0, 5.5, 1.0, 1.0, 0.0));
        }
        let p = with_evidence(
            &p,
            evidence(vec![json!({ "id": 1, "kind": "plan_area", "value": 80.0 })]),
        );
        let v = check(&p);
        consistent(&v);
        let i = reading(&v, 1);
        assert_eq!(i["status"], "ok", "{what}: {i}");
        near(what, f(&i["actual"]), 80.0, 0.01);
    }
}

#[test]
fn err003_r3_the_app_check_with_unlistable_files_says_so() {
    // ERR-003: the app passes `None` when the job's files cannot be listed.
    let p = with_evidence(
        &gable_10x8(),
        json!({ "sheets": [{ "file": "plan.pdf", "page": 0, "role": "roof_plan", "title": "" }],
                "readings": [] }),
    );
    let v = commands::roof_check_listed(&p, None);
    consistent(&v);
    assert!(with_code(&v, "sheet_not_attached").is_empty(), "{v:#}");
    let listed = with_code(&v, "files_not_listed");
    assert_eq!(listed.len(), 1, "{v:#}");
    assert_eq!(listed[0]["reason"], "files_unreadable", "{}", listed[0]);
    // Listed and empty: the sheet is not attached, as before.
    let v = commands::roof_check_listed(&p, Some(&[]));
    assert_eq!(with_code(&v, "sheet_not_attached").len(), 1, "{v:#}");
    assert!(with_code(&v, "files_not_listed").is_empty(), "{v:#}");
}

#[test]
fn evidence_over_its_limits_is_one_cannot_check_item_and_the_roof_calculates() {
    let readings: Vec<Value> = (1..=20_000u32)
        .map(|i| json!({ "id": i, "kind": "pitch", "value": 40.0, "part": 0, "wall": 0 }))
        .collect();
    let p = with_evidence(&gable_10x8(), json!({ "sheets": [], "readings": readings }));
    assert!(p.check_input().is_ok(), "evidence does not refuse the roof");
    assert!(tectora_core::roofcheck::drawing::registered_roof_plans(&p).is_empty());
    let v = check(&p);
    consistent(&v);
    assert_eq!(with_code(&v, "calc_ok").len(), 1, "{v:#}");
    assert!(with_code(&v, "evidence_reading").is_empty());
    let over = with_code(&v, "evidence_over_limit");
    assert_eq!(over.len(), 1, "{v:#}");
    assert_eq!(over[0]["group"], "evidence");
    assert_eq!(over[0]["reason"], "evidence_over_limit");
    assert_eq!(v["checked"]["evidence"], false, "{v:#}");
}

// ------------------------------------------ release-0.13.0 review ERR-002

/// Every `calc_warning` / `calc_notice` item carries its warning exactly as
/// `calc` serializes it (part warnings, then the job's).
fn warnings_embedded(p: &Project) {
    let roofs = commands::generate(p).unwrap();
    let mut want: Vec<Value> = roofs
        .iter()
        .take(p.parts.len())
        .flat_map(|g| g.warnings.iter())
        .map(|w| serde_json::to_value(w).unwrap())
        .collect();
    want.extend(
        tectora_core::check::job_warnings(p, &roofs)
            .iter()
            .map(|w| serde_json::to_value(w).unwrap()),
    );
    assert!(!want.is_empty(), "the job has warnings");
    let v = check(p);
    let got: Vec<Value> = items(&v)
        .into_iter()
        .filter(|i| i["code"] == "calc_warning" || i["code"] == "calc_notice")
        .map(|i| i["warning"].clone())
        .collect();
    assert_eq!(got, want, "{v:#}");
}

#[test]
fn err002_calc_items_carry_the_whole_warning() {
    use tectora_core::geom::Point2;
    use tectora_core::model::ManualFace;
    // Two hand-drawn faces on each other: `face` and `other_face`.
    let square = |x: f64| ManualFace {
        points: [(x, 0.0), (x + 10.0, 0.0), (x + 10.0, 10.0), (x, 10.0)]
            .iter()
            .map(|&(x, y)| Point2::new(x, y))
            .collect(),
        pitch_deg: 30.0,
        label: String::new(),
    };
    let mut faces = Project::new("faces");
    faces.manual_faces = vec![square(0.0), square(2.0)];
    warnings_embedded(&faces);
    // A chimney a few millimetres longer than the ridge: the line `code`.
    let mut ridge = rect(10.0, 8.0, [(40.0, 3.0, 0.0); 4]);
    let pt = Point2::new;
    ridge.chimneys.push(tectora_core::Chimney {
        corners: vec![
            pt(3.994, 3.0),
            pt(6.006, 3.0),
            pt(6.006, 5.0),
            pt(3.994, 5.0),
        ],
        height: 0.0,
    });
    warnings_embedded(&ridge);
    let v = check(&ridge);
    let neg: Vec<Value> = with_code(&v, "calc_warning")
        .into_iter()
        .filter(|i| i["detail"] == "line_length_negative")
        .collect();
    assert_eq!(neg.len(), 1, "{v:#}");
    assert_eq!(neg[0]["warning"]["code"], "F", "{}", neg[0]);
    warnings_embedded(&merged_front());
}

#[test]
fn err002_input_notice_items_carry_the_break_and_the_building_height() {
    let mut p = gable_10x8();
    p.parts[0].height = Some(300.0);
    p.parts[0].edges[0].breaks = vec![
        tectora_core::model::PitchBreak {
            height: 4.0,
            pitch_deg: 30.0,
        },
        tectora_core::model::PitchBreak {
            height: 40.0,
            pitch_deg: 20.0,
        },
    ];
    let v = check(&p);
    let notices = with_code(&v, "input_notice");
    let height: Vec<&Value> = notices
        .iter()
        .filter(|i| i["detail"] == "unusual_building_height")
        .collect();
    assert_eq!(height.len(), 1, "{v:#}");
    assert_eq!(f(&height[0]["actual"]), 300.0);
    let brk: Vec<&Value> = notices
        .iter()
        .filter(|i| i["detail"] == "break_above_ridge")
        .collect();
    assert_eq!(brk.len(), 1, "{v:#}");
    assert_eq!(brk[0]["break"], 1, "{}", brk[0]);
    assert_eq!(brk[0]["target"]["wall"], 0, "{}", brk[0]);
}

/// Review 2026-12-12 TEST-005: the item for a hand-drawn line of an
/// unusual length names the line as its target (kind and index), not a
/// building, so the check panel can label and select it.
#[test]
fn a_long_hand_drawn_line_item_targets_the_line() {
    let mut p = gable_10x8();
    let line = |y: f64, to: f64| tectora_core::model::ManualLine {
        a: [20.0, y, 3.0],
        b: [to, y, 3.0],
        code: "T".into(),
        length: None,
        label: String::new(),
    };
    p.manual_lines = vec![line(0.0, 22.0), line(2.0, 1270.0)];
    let v = check(&p);
    let long: Vec<Value> = with_code(&v, "input_notice")
        .into_iter()
        .filter(|i| i["detail"] == "unusual_line_length")
        .collect();
    assert_eq!(long.len(), 1, "{v:#}");
    let target = &long[0]["target"];
    assert_eq!(
        target["object"],
        serde_json::json!({ "kind": "manual_line", "index": 1 }),
        "{}",
        long[0]
    );
    assert!(target.get("part").is_none_or(Value::is_null), "{target}");
    assert_eq!(f(&long[0]["actual"]), 1250.0);
}
