//! AC 3 of the roof check: arbitrary evidence (within the limits) over
//! arbitrary small projects never panics, every number in the answer is
//! finite and the item count stays bounded. The plan lists this case under
//! `properties.rs`; it lives in its own file so the existing property tests
//! keep compiling until `roofcheck` exists. Same fixed seed rule as
//! `properties.rs` (`PROPTEST_RNG_SEED` overrides it, `PROPTEST_CASES` the
//! count).

use std::panic::{AssertUnwindSafe, catch_unwind};

use proptest::prelude::*;
use serde_json::{Value, json};
use tectora_core::commands;
use tectora_core::geom::Point2;
use tectora_core::roofcheck::{DrawnLines, SheetFit, SheetLines, run};
use tectora_core::store::Attachment;
use tectora_core::{EdgeDef, Project, RoofPart};

const SEED: u64 = 20261205;
const MAX_ITEMS: usize = 1000;

fn config(cases: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(cases);
    ProptestConfig {
        cases,
        rng_seed: std::env::var("PROPTEST_RNG_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or(
                proptest::test_runner::RngSeed::Fixed(SEED),
                proptest::test_runner::RngSeed::Fixed,
            ),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

fn edge(x: f64, y: f64, pitch_deg: f64, eave_height: f64, overhang: f64) -> EdgeDef {
    EdgeDef {
        start: Point2::new(x, y),
        pitch_deg,
        eave_height,
        overhang,
        half_hip: None,
        breaks: Vec::new(),
        priority: 0,
        direction_rad: None,
        clad: false,
        source: None,
        material: tectora_core::model::DEFAULT_MATERIAL,
    }
}

/// A rectangle at `(x0, y0)`, each wall an eave or a gable.
fn part() -> impl Strategy<Value = RoofPart> {
    (
        -30.0..30.0f64,
        -30.0..30.0f64,
        0.5..25.0f64,
        0.5..25.0f64,
        prop::array::uniform4((prop::bool::ANY, 0.0..89.0f64)),
        0.0..10.0f64,
        0.0..1.5f64,
    )
        .prop_map(|(x0, y0, w, d, defs, eave, ov)| {
            let corners = [(x0, y0), (x0 + w, y0), (x0 + w, y0 + d), (x0, y0 + d)];
            RoofPart {
                height: None,
                name: "P".into(),
                edges: corners
                    .iter()
                    .zip(defs)
                    .map(|(&(x, y), (gable, pitch))| {
                        edge(x, y, if gable { 90.0 } else { pitch }, eave, ov)
                    })
                    .collect(),
            }
        })
}

const KINDS: [&str; 10] = [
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

fn reading() -> impl Strategy<Value = Value> {
    (
        0..KINDS.len(),
        -1.0e5..1.0e5f64,
        prop::option::of(0usize..4),
        prop::option::of(0usize..6),
        prop::option::of(0usize..4),
        prop::option::of(0.0..90.0f64),
        prop::bool::ANY,
    )
        .prop_map(|(k, value, part, wall, sheet, pitch, unsure)| {
            let mut r = json!({ "kind": KINDS[k], "value": value, "unsure": unsure });
            if let Some(p) = part {
                r["part"] = json!(p);
            }
            if let Some(w) = wall {
                r["wall"] = json!(w);
            }
            if let Some(s) = sheet {
                r["sheet"] = json!(s);
            }
            if let Some(p) = pitch {
                r["pitch_deg"] = json!(p);
            }
            r
        })
}

fn sheet() -> impl Strategy<Value = Value> {
    (
        prop::bool::ANY,
        prop::option::of(1.0..10_000.0f64),
        prop::option::of((-1.0e5..1.0e5f64, -1.0e5..1.0e5f64)),
    )
        .prop_map(|(attached, scale, origin)| {
            let mut s = json!({
                "file": if attached { "roof.pdf" } else { "missing.pdf" },
                "page": 0, "role": "roof_plan", "title": "Roof plan",
            });
            if let Some(sc) = scale {
                s["scale"] = json!(sc);
            }
            if let Some((x, y)) = origin {
                s["origin_sheet_mm"] = json!([x, y]);
            }
            s
        })
}

fn job() -> impl Strategy<Value = Project> {
    (
        prop::collection::vec(part(), 0..3),
        prop::collection::vec(sheet(), 0..3),
        prop::collection::vec(reading(), 0..30),
        prop::bool::ANY,
    )
        .prop_map(|(parts, sheets, readings, has_evidence)| {
            let mut p = Project::new("prop");
            p.parts = parts;
            let mut v = serde_json::to_value(&p).unwrap();
            if has_evidence {
                let readings: Vec<Value> = readings
                    .into_iter()
                    .enumerate()
                    .map(|(i, mut r)| {
                        r["id"] = json!(i + 1);
                        r
                    })
                    .collect();
                v["evidence"] = json!({ "sheets": sheets, "readings": readings });
            }
            Project::from_json(&v.to_string()).unwrap()
        })
}

/// Lines with a fixed share everywhere.
struct Share(f64);

impl DrawnLines for Share {
    fn share(&self, _: [f64; 2], _: [f64; 2], _: f64) -> f64 {
        self.0
    }
}

fn finite(v: &Value) -> Result<(), String> {
    match v {
        Value::Number(n) if !n.as_f64().is_some_and(f64::is_finite) => Err(format!("{n}")),
        // serde_json writes a non-finite f64 as null; no number of the
        // answer may be null in its place (lesson 2026-11-10).
        Value::Array(a) => a.iter().try_for_each(finite),
        Value::Object(o) => o.values().try_for_each(finite),
        _ => Ok(()),
    }
}

fn numbers_not_null(v: &Value) -> Result<(), String> {
    for i in v["items"].as_array().into_iter().flatten() {
        for k in ["expected", "actual", "difference", "tolerance", "threshold"] {
            if i.get(k).is_some_and(Value::is_null) {
                return Err(format!("{k} is null in {i}"));
            }
        }
    }
    Ok(())
}

fn sound(v: &Value) -> Result<(), String> {
    finite(v)?;
    numbers_not_null(v)?;
    let n = v["items"].as_array().ok_or("no items")?.len();
    if n > MAX_ITEMS {
        return Err(format!("{n} items"));
    }
    if !["ok", "warning", "cannot_check"].contains(&v["status"].as_str().unwrap_or("")) {
        return Err(format!("status {}", v["status"]));
    }
    Ok(())
}

proptest! {
    #![proptest_config(config(64))]

    /// The app's check: no panic, finite, bounded.
    #[test]
    fn the_app_check_never_panics_and_stays_finite(p in job()) {
        let attachments = [Attachment { name: "roof.pdf".into(), size: 1, modified_ms: 0 }];
        let v = catch_unwind(AssertUnwindSafe(|| commands::roof_check(&p, &attachments)))
            .map_err(|_| TestCaseError::fail(format!("panicked on {}", p.to_json().unwrap())))?;
        sound(&v).map_err(|e| TestCaseError::fail(format!("{e}\n{}", p.to_json().unwrap())))?;
    }

    /// The check with drawing lines at any scale and origin: no panic,
    /// finite, bounded.
    #[test]
    fn the_drawing_check_never_panics_and_stays_finite(
        p in job(),
        share in 0.0..=1.0f64,
        scale in 1.0..10_000.0f64,
        ox in -1.0e5..1.0e5f64,
        oy in -1.0e5..1.0e5f64,
    ) {
        let roofs = commands::generate(&p);
        let lines = Share(share);
        let fit = SheetFit { scale, origin_sheet_mm: [ox, oy] };
        let attachments = [Attachment { name: "roof.pdf".into(), size: 1, modified_ms: 0 }];
        let r = catch_unwind(AssertUnwindSafe(|| {
            serde_json::to_value(run(&p, &roofs, &attachments, &[(0, fit, SheetLines::Lines(&lines))])).unwrap()
        }))
        .map_err(|_| TestCaseError::fail(format!("panicked on {}", p.to_json().unwrap())))?;
        sound(&r).map_err(|e| TestCaseError::fail(format!("{e}\n{}", p.to_json().unwrap())))?;
    }
}
