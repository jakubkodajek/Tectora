//! Tower limits and refusals: bounded answers at the limits, each rule's
//! code, the tower count, labels, curves outside their tiers, and files with
//! bad or extreme towers.

use crate::support::rect;
use crate::support::tower::*;
use serde_json::Value;
use tectora_core::Project;
use tectora_core::edit::towers as edit;
use tectora_core::edit::transform::{PlanMap, transform_part};
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::{Tower, TowerShape};

/// Audit ARCH-001: towers at the limits give an answer the editor can
/// take, and more tiers than that are refused before calculating.
#[test]
fn towers_at_the_limits_give_a_bounded_answer() {
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 3.0, 20.0, 1.0);
    t.shape = TowerShape::Polygon;
    t.sides = 64;
    t.corner_radius = 0.2;
    t.tiers = (0..tectora_core::tower::MAX_TIERS)
        .map(|i| {
            let w = 3.0 - 0.12 * (i + 1) as f64;
            tier(0.5, w, if i % 2 == 0 { 0.05 } else { -0.05 })
        })
        .collect();
    assert!(t.problems().is_empty(), "{:?}", t.problems());
    let mut p = host();
    let n = tectora_core::tower::MAX_TIERS_TOTAL / tectora_core::tower::MAX_TIERS;
    for _ in 0..n {
        p.towers.push(t.clone());
    }
    assert!(p.check_limits().is_ok());
    let size = serde_json::to_string(&calc(&p)).unwrap().len();
    assert!(size < 8_000_000, "{size} bytes");
    p.towers.push(t);
    let e = p.check_limits().unwrap_err();
    assert!(e.contains("tiers of all towers"), "{e}");
}

/// Audit r2 ARCH-003: a job at the towers' limits (64-sided shafts, every
/// tier curved, as many tiers as a job may have) answered `calc` with
/// 12 MB and froze the editor; it now stays under 1.5 MB (most of it one
/// line per hip, 64 a tier, which the hip count is taken from).
#[test]
fn a_job_at_the_tower_limits_answers_calc_in_a_bounded_size() {
    use tectora_core::tower::{MAX_TIERS, MAX_TIERS_TOTAL};
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 2.0, 15.0, 1.0);
    t.shape = TowerShape::Polygon;
    t.sides = 64;
    t.tiers = (0..MAX_TIERS)
        .map(|k| tier(1.0, if k % 2 == 0 { 3.0 } else { 1.0 }, 0.05))
        .collect();
    assert!(t.problems().is_empty(), "{:?}", t.problems());
    let mut p = host();
    while p.towers.iter().map(|t| t.tiers.len()).sum::<usize>() + MAX_TIERS <= MAX_TIERS_TOTAL {
        let mut c = t.clone();
        c.center.x = 3.0 + 5.0 * p.towers.len() as f64;
        p.towers.push(c);
    }
    assert!(p.check_limits().is_ok());
    let size = serde_json::to_string(&calc(&p)).unwrap().len();
    assert!(size < 1_500_000, "{size} bytes");
}

/// Audit r3 / errors To check 4: a pitch so slight its rise rounds to 0 is
/// refused, not saved as a flat tier.
#[test]
fn a_pitch_whose_rise_rounds_to_nothing_is_refused() {
    let e = tectora_core::edit::towers::rise_for_pitch(2.0, 0.0, 0.0001).unwrap_err();
    assert!(e.ends_with("(tower_tier_pitch)"), "{e}");
    let e = tectora_core::edit::towers::rise_for_pitch(2.0, 4.0, 179.9999).unwrap_err();
    assert!(e.ends_with("(tower_tier_pitch)"), "{e}");
    assert_eq!(
        tectora_core::edit::towers::rise_for_pitch(2.0, 0.0, 45.0),
        Ok(1.0)
    );
}

/// M222: more towers than a job takes are refused by the count check that
/// transform_part and check_write use, with the tower limit's code.
#[test]
fn r03_the_count_check_refuses_the_51st_tower() {
    let mut p = host();
    let t = Tower::pyramid(Point2::new(3.0, 3.0), 1.0, 12.0, 1.0);
    p.towers = vec![t; tectora_core::tower::MAX_TOWERS + 1];
    let e = edit::check_tower_counts(&p).unwrap_err();
    assert!(e.ends_with(&format!("({})", edit::TOWER_LIMIT)), "{e}");
    let mut before = p.clone();
    before.towers.pop();
    let e = tectora_core::commands::check_write(Some(&before), &p).unwrap_err();
    assert_eq!(e.code, "too_many");
    assert!(
        e.detail.ends_with(&format!("({})", edit::TOWER_LIMIT)),
        "{e}"
    );
}

/// M162: a tower label with a line break is refused on a write, as every
/// other label is; one the job already had stays.
#[test]
fn r24_a_tower_label_with_a_line_break_is_refused_on_a_write() {
    let before = host();
    let mut after = host();
    let mut t = Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 1.5);
    t.label = "a\nb".into();
    after.towers.push(t);
    assert!(
        tectora_core::edit::check_texts_change(Some(&before), &after).is_err(),
        "a new label with a line break"
    );
    assert!(tectora_core::edit::check_texts_change(Some(&after), &after).is_ok());
}

#[test]
fn p08_a_file_with_a_bad_tower_opens_and_the_buildings_keep_their_roof() {
    let mut p = host();
    p.towers
        .push(Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 2.0));
    let mut v: Value = serde_json::from_str(&p.to_json().unwrap()).unwrap();
    v["towers"][0]["width"] = (-1.0).into();
    v["towers"][0]["tiers"] = serde_json::json!([]);
    let q = Project::from_json(&v.to_string()).expect("the job opens");
    assert!(q.check_limits().is_ok(), "{:?}", q.check_limits());
    let c = calc(&q);
    assert!(
        (parts(&c) - parts(&calc(&host()))).abs() < 1e-9,
        "the host roof is whole"
    );
    assert!(c["towers"][0]["result"].is_null());
    let codes: Vec<&str> = c["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["code"].as_str().unwrap())
        .collect();
    assert!(
        codes.contains(&"tower_size") && codes.contains(&"tower_no_tiers"),
        "{codes:?}"
    );
    // And every writer answers without a null number.
    let s = c.to_string();
    assert!(!s.contains("NaN") && !s.contains("inf"));
}

#[test]
fn p10_copies_of_a_building_with_a_tower_stay_within_the_tower_limit() {
    let mut p = host();
    p.towers
        .push(Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 2.0));
    p.towers
        .push(Tower::pyramid(Point2::new(10.0, 3.0), 2.0, 14.0, 2.0));
    let added = transform_part(&mut p, 0, PlanMap::Move { dx: 40.0, dy: 0.0 }, 30);
    assert_eq!(added.len(), 30);
    assert_eq!(p.towers.len(), 62);
    // 62 towers are over MAX_TOWERS (50): the commands refuse the job as too many.
    let e = p.check_input().unwrap_err();
    assert_eq!(e.code, "too_many", "{}", e.message);
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;
    use crate::support::tower::preset_tier::tier;

    /// M19-M23 (no test reaches them since round 1): each rule of
    /// `Tower::problems` has a case that names its code.
    #[test]
    fn r01_every_tower_rule_names_its_code() {
        let ok = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 3.0);
        assert!(codes(&ok).is_empty());
        let with = |f: &dyn Fn(&mut Tower)| {
            let mut t = ok.clone();
            f(&mut t);
            codes(&t)
        };
        assert_eq!(
            with(&|t| {
                t.shape = TowerShape::Polygon;
                t.sides = 2;
            }),
            ["tower_sides"]
        );
        assert_eq!(
            with(&|t| {
                t.shape = TowerShape::Polygon;
                t.sides = 65;
            }),
            ["tower_sides"]
        );
        assert_eq!(with(&|t| t.base_height = -0.1), ["tower_base"]);
        assert_eq!(with(&|t| t.corner_radius = -0.1), ["tower_corner_radius"]);
        assert_eq!(
            with(&|t| t.tiers = (0..tectora_core::tower::MAX_TIERS + 1)
                .map(|_| tier(0.1, 4.0, 0.0))
                .collect()),
            ["tower_tiers"]
        );
        assert_eq!(
            with(&|t| t.tiers = vec![tier(-1.0, 0.0, 0.0)]),
            ["tower_tier_size"]
        );
        assert_eq!(
            with(&|t| t.tiers = vec![tier(101.0, 0.0, 0.0)]),
            ["tower_tier_size"]
        );
        assert_eq!(
            with(&|t| t.tiers = vec![tier(1.0, 201.0, 0.0)]),
            ["tower_tier_size"]
        );
        assert_eq!(with(&|t| t.width = 1e9), ["tower_nan"]);
    }

    /// M107: a curve leaving its tier's heights (a dome dimpled over its top)
    /// is tower_bulge.
    #[test]
    fn r16_a_curve_outside_its_tiers_heights_is_refused() {
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 1.0);
        // Wide and low: a bulge of 0.9 rises above the tier's top before it ends.
        t.tiers = vec![tier(0.2, 0.0, 0.9)];
        assert_eq!(codes(&t), ["tower_bulge"], "{:?}", t.problems());
    }
}

/// Cases written with `support::tower::material_tier`: tiers that take
/// their material.
mod with_material_tiers {
    use super::*;
    use crate::support::tower::material_tier::tier;

    /// Audit r3 ERR-003: the calculation's limits name the towers' own codes,
    /// as a save does, so the editor says "at most 50 towers" and not that the
    /// roof could not be calculated.
    #[test]
    fn the_tower_limits_of_a_calculation_end_with_their_codes() {
        let mut p = rect(30.0, 30.0, [(35.0, 3.0, 0.0); 4]);
        for k in 0..51 {
            p.towers.push(Tower::pyramid(
                Point2::new(1.0 + k as f64 * 0.5, 15.0),
                0.3,
                9.0,
                0.3,
            ));
        }
        let e = p.check_input().unwrap_err();
        assert_eq!(e.code, "too_many");
        assert!(e.message.ends_with("(tower_limit)"), "{}", e.message);
        let e = tectora_core::commands::calc(&p).unwrap_err();
        assert!(e.detail.ends_with("(tower_limit)"), "{}", e.detail);
        p.towers.truncate(6);
        for t in &mut p.towers {
            t.tiers = (0..21).map(|_| tier(0.01, 0.3, 0.0, 2)).collect();
        }
        let e = p.check_input().unwrap_err();
        assert!(e.message.ends_with("(tower_tiers_limit)"), "{}", e.message);
    }

    #[test]
    fn p16_extreme_but_valid_towers_calculate_to_finite_figures() {
        for (w, rise, top, bulge) in [
            (0.1, 100.0, 0.0, 0.0),
            (100.0, 0.0, 200.0, 0.0),
            (100.0, 100.0, 0.0, 50.0),
            (0.1, 0.001, 0.0, 0.0005),
            (4.0, 0.0, 4.0, 0.0),
        ] {
            let mut t = Tower::pyramid(Point2::new(0.0, 0.0), w, 0.0, 1.0);
            t.shape = TowerShape::Circle;
            t.tiers = vec![tier(rise, top, bulge, 2)];
            if !t.problems().is_empty() {
                continue;
            }
            let mut p = Project::new("x");
            p.towers.push(t.clone());
            let c = calc(&p);
            let total = &c["totals"]["roof_area"];
            assert!(
                total.is_number() && f(total).is_finite() && f(total) >= 0.0,
                "{t:?}: {total}"
            );
            let s = c.to_string();
            assert!(
                !s.contains(":null") || c["towers"][0]["result"].is_object(),
                "{s}"
            );
        }
    }
}
