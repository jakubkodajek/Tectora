//! The tower and the roof around it: a tower sunk into the roof, its eave
//! under the roof around it, and towers on buildings without a roof or
//! whose roof failed.

use crate::support;
use crate::support::rect;
use crate::support::tower::*;
use serde_json::Value;
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::Tower;

/// Audit ERR-005: a tower standing in a building whose roof is not
/// calculated (here a wall under 1 cm) has no roof to stand on: it is not
/// "beside the roofs, measured from the ground" with a cladding figure
/// from 0 m, as a tower standing off every building is.
#[test]
fn a_tower_in_a_building_without_a_roof_is_not_measured_from_the_ground() {
    let mut p = support::uniform(
        &[
            (0.0, 0.0),
            (30.0, 0.0),
            (30.0, 12.0),
            (0.0, 12.0),
            (0.0, 0.005),
        ],
        PITCH,
        EAVE,
        0.0,
    );
    p.towers
        .push(Tower::pyramid(Point2::new(15.0, 6.0), 3.0, 17.0, 2.0));
    p.towers
        .push(Tower::pyramid(Point2::new(60.0, 6.0), 3.0, 17.0, 2.0));
    let v = calc(&p);
    assert!(f(&v["totals"]["roof_area"]) > 0.0, "the towers' roofs");
    let inside = &v["towers"][0]["shaft"];
    assert_eq!(inside["on_roof"], false, "{inside}");
    assert_eq!(inside["roof_failed"], true, "{inside}");
    assert_eq!(f(&inside["wall_area"]), 0.0, "no cladding figure: {inside}");
    let beside = &v["towers"][1]["shaft"];
    assert_eq!(beside["on_roof"], false, "{beside}");
    assert_eq!(beside["roof_failed"], false, "{beside}");
    assert!(
        (f(&beside["wall_area"]) - 4.0 * 3.0 * 17.0).abs() < 1e-6,
        "{beside}"
    );
    // The same building with its roof: the tower stands on it.
    let mut q = host();
    q.towers
        .push(Tower::pyramid(Point2::new(15.0, 6.0), 3.0, 17.0, 2.0));
    let shaft = &calc(&q)["towers"][0]["shaft"];
    assert_eq!(shaft["on_roof"], true);
    assert_eq!(shaft["roof_failed"], false);
}

/// Audit r2 ERR-003: a turret whose axis stands just outside the walls of
/// a building whose roof failed, its shaft in the building, is not "beside
/// the roofs, measured from the ground": the failed roof is said, and its
/// cladding has no figure, as for a turret with its axis inside.
#[test]
fn a_turret_on_the_wall_line_of_a_failed_building_says_the_roof_failed() {
    // A hip roof 12 × 8 with a 5 mm wall: the building is left out.
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.005, 0.0),
        (12.0, 8.0),
        (0.0, 8.0),
    ];
    let failed = support::uniform(&pts, 30.0, 3.0, 0.5);
    let good = support::uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)],
        30.0,
        3.0,
        0.5,
    );
    for (name, centre) in [
        ("on the wall, axis outside", Point2::new(6.0, -0.4)),
        ("over the corner, axis outside", Point2::new(-0.3, -0.3)),
    ] {
        let t = Tower::pyramid(centre, 2.0, 9.0, 3.0);
        let mut p = good.clone();
        p.towers.push(t.clone());
        let v = calc(&p);
        assert_eq!(v["towers"][0]["shaft"]["on_roof"], true, "{name}");
        let mut p = failed.clone();
        p.towers.push(t);
        let v = calc(&p);
        let shaft = &v["towers"][0]["shaft"];
        assert_eq!(shaft["roof_failed"], true, "{name}: {shaft}");
        assert_eq!(shaft["wall_area"].as_f64(), Some(0.0), "{name}: {shaft}");
    }
}

/// Audit r2 UX-002: a tower whose roof starts below the roof around it (its
/// roof sunk into the building's) gets a warning on that building naming
/// the tower, not only a flag in its row; one standing clear has none.
#[test]
fn a_tower_sunk_into_the_roof_is_a_warning_naming_it() {
    let mut p = host();
    p.towers
        .push(Tower::pyramid(Point2::new(15.0, 6.0), 2.0, 17.0, 2.0));
    p.towers
        .push(Tower::pyramid(Point2::new(20.0, 6.0), 2.0, 9.0, 2.0));
    let v = calc(&p);
    let w: Vec<&Value> = v["parts"][0]["geometry"]["warnings"]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let sunk: Vec<&&Value> = w
        .iter()
        .filter(|w| w["kind"] == "tower_base_below_roof")
        .collect();
    assert_eq!(sunk.len(), 1, "{w:?}");
    assert_eq!(sunk[0]["towers"], serde_json::json!([1]), "{w:?}");
}

fn warnings(v: &Value, part: usize) -> Vec<Value> {
    v["parts"][part]["geometry"]["warnings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Audit r3 MATH-005: a tower whose base is above the roof but whose eave
/// (carried down and out by the overhang) lies under it gets a warning on
/// that building naming the tower; without the overhang it has none.
#[test]
fn a_tower_eave_under_the_roof_around_it_is_a_warning() {
    // Hip roof 30 × 12, 40°, eave 8: ridge at 13.03 m from x 6 to 24.
    let mut p = rect(30.0, 12.0, [(40.0, 8.0, 0.0); 4]);
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 4.0, 13.3, 3.0);
    t.overhang = 1.0;
    p.towers.push(t);
    let v = calc(&p);
    let w = warnings(&v, 0);
    let eave: Vec<&Value> = w
        .iter()
        .filter(|w| w["kind"] == "tower_eave_below_roof")
        .collect();
    assert_eq!(eave.len(), 1, "{w:?}");
    assert_eq!(eave[0]["towers"], serde_json::json!([0]));
    // The eave at 11.8 m, the ridge over it at 13.03 m.
    let value = eave[0]["value"].as_f64().unwrap();
    assert!(
        (value - (8.0 + 6.0 * 40f64.to_radians().tan() - 11.8)).abs() < 0.01,
        "{value}"
    );
    assert!(
        !w.iter().any(|w| w["kind"] == "tower_base_below_roof"),
        "{w:?}"
    );
    assert_eq!(
        v["towers"][0]["shaft"]["eave_below_roof"], true,
        "{}",
        v["towers"][0]
    );
    p.towers[0].overhang = 0.0;
    let v = calc(&p);
    assert!(
        warnings(&v, 0)
            .iter()
            .all(|w| w["kind"] != "tower_eave_below_roof"),
        "{:?}",
        warnings(&v, 0)
    );
    assert_eq!(v["towers"][0]["shaft"]["eave_below_roof"], false);
}

fn failed_building() -> tectora_core::Project {
    // A hip roof 12 × 8 with a 5 mm wall: the building is left out.
    support::uniform(
        &[
            (0.0, 0.0),
            (12.0, 0.0),
            (12.005, 0.0),
            (12.0, 8.0),
            (0.0, 8.0),
        ],
        30.0,
        3.0,
        0.5,
    )
}

/// M216: a turret wholly outside the walls of a failed building but under
/// its overhang says the roof failed, as on the good building it stands on
/// the roof.
#[test]
fn r17_a_turret_under_the_overhang_of_a_failed_building_says_so() {
    let t = Tower::pyramid(Point2::new(6.0, -0.75), 1.0, 9.0, 2.0);
    let good = support::uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)],
        30.0,
        3.0,
        0.5,
    );
    let mut p = good.clone();
    p.towers.push(t.clone());
    assert_eq!(calc(&p)["towers"][0]["shaft"]["on_roof"], true);
    let mut p = failed_building();
    p.towers.push(t);
    let shaft = calc(&p)["towers"][0]["shaft"].clone();
    assert_eq!(shaft["roof_failed"], true, "{shaft}");
}

/// M217: a shaft over a whole corner of a failed building, none of its own
/// corners in the building, says the roof failed.
#[test]
fn r18_a_shaft_over_a_corner_of_a_failed_building_says_so() {
    let mut t = Tower::pyramid(Point2::new(-1.0, -1.0), 3.6, 9.0, 2.0);
    t.rotation_deg = 45.0;
    let fp = t.footprint();
    assert!(fp.iter().all(|p| p.x < -0.6 || p.y < -0.6), "{fp:?}");
    let mut p = failed_building();
    p.towers.push(t);
    let shaft = calc(&p)["towers"][0]["shaft"].clone();
    assert_eq!(shaft["roof_failed"], true, "{shaft}");
}

#[test]
fn p04_a_tower_whose_roof_starts_under_the_host_roof_is_flagged() {
    // Ridge at 13.03 m; base at 9 m.
    let mut p = host();
    p.towers
        .push(Tower::pyramid(Point2::new(15.0, 6.0), 2.0, 9.0, 3.0));
    let with = calc(&p);
    let sh = &with["towers"][0]["shaft"];
    assert_eq!(sh["on_roof"], true);
    assert_eq!(sh["base_below_roof"], true);
    assert!(f(&sh["wall_area"]).abs() < 1e-9, "{}", sh["wall_area"]);
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;

    /// M243, M241: of two buildings the warning of a sunk tower lands on the
    /// one whose roof it stands in, with the depth it is sunk by.
    #[test]
    fn r04_a_sunk_towers_warning_is_on_its_own_building_with_the_depth() {
        for other_first in [false, true] {
            let mut p = host();
            let far = support::uniform(
                &[(100.0, 0.0), (110.0, 0.0), (110.0, 8.0), (100.0, 8.0)],
                30.0,
                20.0,
                0.0,
            );
            if other_first {
                p.parts.insert(0, far.parts[0].clone());
            } else {
                p.parts.push(far.parts[0].clone());
            }
            let own = usize::from(other_first);
            // On the ridge (8 + 6·tan 40° = 13.03 m), the tower's roof from 10 m.
            p.towers
                .push(Tower::pyramid(Point2::new(15.0, 6.0), 2.0, 10.0, 2.0));
            let v = calc(&p);
            let find = |i: usize| -> Vec<Value> {
                v["parts"][i]["geometry"]["warnings"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter(|w| w["kind"] == "tower_base_below_roof")
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default()
            };
            assert_eq!(
                find(own).len(),
                1,
                "own building {own}: {}",
                v["parts"][own]["geometry"]["warnings"]
            );
            assert!(find(1 - own).is_empty(), "the other building is warned");
            let depth = find(own)[0]["value"].as_f64().unwrap();
            let ridge = EAVE + 6.0 * PITCH.to_radians().tan();
            assert!(
                (depth - (ridge - 10.0)).abs() < 0.2,
                "{depth} vs {}",
                ridge - 10.0
            );
        }
    }
}

fn tower_warnings(v: &Value, kind: &str) -> Vec<Value> {
    v["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|p| {
            p["geometry"]["warnings"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter(|w| w["kind"] == kind)
        .collect()
}

/// Audit r22 MATH-2101: a square tower 2 m on the ridge of a hip roof
/// 10 × 8 m, 40°, eave 3 m (ridge y = 4 at 3 + 4·tan 40° = 6.356 m, the
/// shaft's corners at about 5.52 m). A base between the corners and the
/// ridge leaves the ridge poking through the tower: warned like a base
/// under the corners. Over the ridge no warning.
#[test]
fn a_ridge_under_the_shaft_above_the_towers_base_is_a_warning() {
    let ridge = 3.0 + 4.0 * PITCH.to_radians().tan();
    for (base, warns) in [
        (5.4, true),
        (5.6, true),
        (6.0, true),
        (6.3, true),
        (6.4, false),
    ] {
        let mut p = rect(10.0, 8.0, [(PITCH, 3.0, 0.0); 4]);
        p.towers
            .push(Tower::pyramid(Point2::new(5.0, 4.0), 2.0, base, 2.0));
        let v = calc(&p);
        let w = tower_warnings(&v, "tower_base_below_roof");
        assert_eq!(!w.is_empty(), warns, "base {base}: {w:?}");
        if warns {
            // The value is how far the roof rises over the base: the ridge.
            let value = f(&w[0]["value"]);
            assert!(
                (value - (ridge - base)).abs() < 0.01,
                "base {base}: {value}"
            );
        }
    }
}

/// Audit r22 TEST-2104 (mutant T08): a tower eave 0.13 m under the ridge
/// around it is warned about too.
#[test]
fn a_tower_eave_a_little_under_the_roof_is_a_warning() {
    let mut p = host();
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 4.0, 13.2, 3.0);
    t.overhang = 0.2;
    p.towers.push(t);
    let v = calc(&p);
    let eave = tower_warnings(&v, "tower_eave_below_roof");
    assert_eq!(eave.len(), 1, "{eave:?}");
    let value = f(&eave[0]["value"]);
    assert!(
        (value - (EAVE + 6.0 * PITCH.to_radians().tan() - 12.9)).abs() < 0.01,
        "{value}"
    );
}
