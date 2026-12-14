//! Audit 2026-12-13 ERR-001: a curve below a micrometre (a subnormal number
//! from a file or an AI client) made the arc's radius infinite and the
//! tower's figures NaN, written as null; the job could not leave the draft.
//! Such a curve is a straight tier, and no tower figure is ever not finite.

use crate::support::tower::*;
use serde_json::Value;
use tectora_core::Project;
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::Tower;

fn audit_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// Every number in `v`, by its path, must be finite (no null where a
/// figure stands).
fn no_null_figure(v: &Value, path: &str, bad: &mut Vec<String>) {
    match v {
        Value::Number(n) if !n.as_f64().is_some_and(f64::is_finite) => bad.push(path.into()),
        Value::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, x)| no_null_figure(x, &format!("{path}[{i}]"), bad)),
        Value::Object(o) => o
            .iter()
            .for_each(|(k, x)| no_null_figure(x, &format!("{path}.{k}"), bad)),
        _ => {}
    }
}

fn tower_figures(v: &Value) -> Vec<String> {
    let mut bad = Vec::new();
    for (k, t) in v["towers"].as_array().into_iter().flatten().enumerate() {
        no_null_figure(t, &format!("towers[{k}]"), &mut bad);
        // A figure the tower must have is not null.
        for key in ["roof_area", "top_height"] {
            if t.get(key).is_some_and(Value::is_null) {
                bad.push(format!("towers[{k}].{key} is null"));
            }
        }
    }
    bad
}

#[test]
fn a_curve_below_a_micrometre_is_a_straight_tier() {
    let straight = {
        let mut p = audit_job("tower_bulge_subnormal");
        p.towers[0].tiers[0].bulge = 0.0;
        calc(&p)
    };
    let want = roof(&straight);
    assert!((want - 166.62).abs() < 0.01, "{want}");
    for bulge in [5e-324, -5e-324, 1e-310, 1e-300, 1e-20, 1e-9, -1e-9] {
        let mut p = audit_job("tower_bulge_subnormal");
        p.towers[0].tiers[0].bulge = bulge;
        assert!(
            p.towers[0].problems().is_empty(),
            "{bulge}: {:?}",
            p.towers[0].problems()
        );
        let r = p.towers[0].calculate().expect("calculates");
        assert!(r.roof_area().is_finite(), "{bulge}");
        let v = calc(&p);
        assert!(
            tower_figures(&v).is_empty(),
            "{bulge}: {:?}",
            tower_figures(&v)
        );
        let got = roof(&v);
        assert!((got - want).abs() < 1e-9, "{bulge}: {got} against {want}");
    }
}

#[test]
fn the_reported_job_has_its_straight_figures() {
    let v = calc(&audit_job("tower_bulge_subnormal"));
    assert!((roof(&v) - 166.62).abs() < 0.01, "{}", roof(&v));
    assert!(tower_figures(&v).is_empty(), "{:?}", tower_figures(&v));
}

#[test]
fn a_curve_of_ten_micrometres_still_curves() {
    // A shaft 1.6 m wide with a pointed tier 0.6 m high: a chord of 1 m.
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 1.6, 10.0, 0.6);
    t.tiers = vec![tier(0.6, 0.0, 0.0)];
    let flat = t.calculate().unwrap().roof_area();
    t.tiers = vec![tier(0.6, 0.0, 1e-5)];
    assert!(t.problems().is_empty(), "{:?}", t.problems());
    let curved = t.calculate().unwrap().roof_area();
    assert!(
        curved.is_finite() && curved > flat,
        "{curved} against {flat}"
    );
}
