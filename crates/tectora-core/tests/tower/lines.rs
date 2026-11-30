//! The tower's own lines: their codes, the eave of a flat top, tiers of no
//! size, pitch breaks per material, upper tiers' pitches and the hips of a
//! curved helm.

use crate::support::rect;
use crate::support::tower::*;
use serde_json::Value;
use tectora_core::edit::towers as edit;
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::{Tower, TowerTier};

/// Audit MATH-001 / TEST-001: a tower's lines land under their own codes
/// in the job's line totals: eaves T, pitch breaks c (never K, the valley),
/// hips G, Pult lines P.
#[test]
fn the_turrets_lines_are_added_under_their_codes() {
    let r = turret().calculate().unwrap();
    let sum = |code: &str| -> f64 {
        r.lines
            .iter()
            .filter(|l| l.code == code)
            .map(|l| l.length)
            .sum()
    };
    assert!(
        r.lines
            .iter()
            .all(|l| ["T", "c", "P", "G"].contains(&l.code))
    );
    assert!(sum("c") > 0.0 && sum("P") > 0.0);
    let alone = calc(&host());
    let mut p = host();
    p.towers.push(turret());
    let with = calc(&p);
    let code = |v: &Value, c: &str| v["codes"][c].as_f64().unwrap_or(0.0);
    for c in ["T", "c", "P", "G"] {
        assert!(
            (code(&with, c) - code(&alone, c) - sum(c)).abs() < 0.011,
            "{c}: {} vs {} + {}",
            code(&with, c),
            code(&alone, c),
            sum(c)
        );
    }
    assert_eq!(code(&with, "K"), code(&alone, "K"));
}

/// The tower's line lengths by code.
fn lines_of(t: &Tower) -> std::collections::BTreeMap<&'static str, f64> {
    let mut out = std::collections::BTreeMap::new();
    for l in t.calculate().unwrap().lines {
        *out.entry(l.code).or_insert(0.0) += l.length;
    }
    out
}

fn square2(tiers: Vec<TowerTier>) -> Tower {
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 2.0, 10.0, 1.0);
    t.tiers = tiers;
    t
}

/// Audit r2 MATH-007: a flat top has its edge (an eave, T) whether it lies
/// on the shaft or on a vertical tier (a lantern or plain turret with a
/// flat sheet-metal top), as a roof tier above a wall starts with one.
#[test]
fn a_flat_top_over_a_vertical_tier_has_its_eave() {
    let on_shaft = lines_of(&square2(vec![tier(0.0, 2.0, 0.0)]));
    assert_eq!(on_shaft.get("T").copied(), Some(8.0), "{on_shaft:?}");
    let wall_flat = lines_of(&square2(vec![tier(1.0, 2.0, 0.0)]));
    assert_eq!(wall_flat.get("T").copied(), Some(8.0), "{wall_flat:?}");
    // A frustum 2 → 1 m, then a 1 m wall, then the flat top: the eave at
    // the bottom (8 m), the Pult against the wall (4 m) and the top's
    // edge (4 m) as an eave.
    let roof_wall_flat = lines_of(&square2(vec![tier(1.0, 1.0, 0.0), tier(1.0, 1.0, 0.0)]));
    assert!(
        (roof_wall_flat["T"] - 12.0).abs() < 1e-9 && (roof_wall_flat["P"] - 4.0).abs() < 1e-9,
        "{roof_wall_flat:?}"
    );
    assert!(!roof_wall_flat.contains_key("c"), "{roof_wall_flat:?}");
}

/// Audit r2 MATH-010: a tier of no size (no rise, the width of the tier
/// below) adds no line: the tower has the lines it has without it.
#[test]
fn a_tier_of_no_size_adds_no_line() {
    let plain = lines_of(&square2(vec![tier(3.0, 0.0, 0.0)]));
    let with_empty = lines_of(&square2(vec![tier(0.0, 2.0, 0.0), tier(3.0, 0.0, 0.0)]));
    assert_eq!(
        plain.keys().collect::<Vec<_>>(),
        with_empty.keys().collect::<Vec<_>>()
    );
    for (k, v) in &plain {
        assert!(
            (with_empty[k] - v).abs() < 1e-9,
            "{k}: {with_empty:?} vs {plain:?}"
        );
    }
    let mid_empty = lines_of(&square2(vec![
        tier(1.0, 1.0, 0.0),
        tier(0.0, 1.0, 0.0),
        tier(1.0, 0.0, 0.0),
    ]));
    let mid_plain = lines_of(&square2(vec![tier(1.0, 1.0, 0.0), tier(1.0, 0.0, 0.0)]));
    assert_eq!(mid_empty, mid_plain);
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;
    use crate::support::tower::preset_tier::tier;

    /// M221, M220: the pitch of an upper tier is measured from the tier below
    /// it, and a pitch that is not 45° gives run · tan(pitch).
    #[test]
    fn r02_an_upper_tiers_pitch_uses_the_tier_below_and_the_tangent() {
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 6.0, 10.0, 1.0);
        t.tiers = vec![tier(1.0, 4.0, 0.0), tier(1.0, 1.0, 0.0)];
        assert_eq!(edit::tier_bottom_width(&t, 1), Some(4.0));
        let v = tectora_core::commands::item_geometry(
            &tectora_core::commands::GeometryRequest::TowerTierRise {
                tower: t.clone(),
                tier: 1,
                pitch_deg: 60.0,
            },
        )
        .unwrap();
        let want = 1.5 * 60f64.to_radians().tan();
        assert!(
            (v["rise"].as_f64().unwrap() - want).abs() < 1e-3,
            "{v} vs {want}"
        );
        // And the tier with that rise has that pitch.
        t.tiers[1].rise = v["rise"].as_f64().unwrap();
        let r = t.calculate().unwrap();
        assert!(
            (r.tiers[1].pitch_deg - 60.0).abs() < 0.01,
            "{}",
            r.tiers[1].pitch_deg
        );
        // 30° is not 60°.
        let lo = edit::rise_for_pitch(6.0, 4.0, 30.0).unwrap();
        assert!((lo - 30f64.to_radians().tan()).abs() < 1e-3, "{lo}");
    }

    /// M7, M8 (surviving since round 1): what the Results panel reads
    /// (`totals.hip_length`, `hip_count`, `pult_length`, `eave_length`,
    /// `knick_length`) follows the tower's lines by code.
    #[test]
    fn r12_the_totals_fields_follow_the_towers_lines() {
        let alone = calc(&host());
        let mut t = Tower::pyramid(Point2::new(100.0, 100.0), 2.0, 9.0, 1.0);
        // A frustum, a wall (lantern), a steeper helm: eave, Pult, hips, a second eave.
        t.tiers = vec![
            tier(1.0, 1.0, 0.0),
            tier(1.0, 1.0, 0.0),
            tier(0.5, 0.6, 0.0),
            tier(2.0, 0.0, 0.0),
        ];
        let r = t.calculate().unwrap();
        let by = |code: &str| -> f64 {
            r.lines
                .iter()
                .filter(|l| l.code == code)
                .map(|l| l.length)
                .sum()
        };
        let n = |code: &str| r.lines.iter().filter(|l| l.code == code).count() as f64;
        assert!(
            by("G") > 0.0 && by("P") > 0.0 && by("T") > 0.0 && by("c") > 0.0,
            "{:?}",
            r.lines.iter().map(|l| l.code).collect::<Vec<_>>()
        );
        let mut p = host();
        p.towers.push(t);
        let v = calc(&p);
        let d = |k: &str| v["totals"][k].as_f64().unwrap() - alone["totals"][k].as_f64().unwrap();
        assert!(
            (d("hip_length") - by("G")).abs() < 1e-6,
            "hips {} vs {}",
            d("hip_length"),
            by("G")
        );
        assert!(
            (d("hip_count") - n("G")).abs() < 1e-9,
            "hip count {} vs {}",
            d("hip_count"),
            n("G")
        );
        assert!(
            (d("pult_length") - by("P")).abs() < 1e-6,
            "Pult {} vs {}",
            d("pult_length"),
            by("P")
        );
        assert!(
            (d("eave_length") - by("T")).abs() < 1e-6,
            "eave {} vs {}",
            d("eave_length"),
            by("T")
        );
        assert!(
            (d("knick_length") - by("c")).abs() < 1e-6,
            "break {} vs {}",
            d("knick_length"),
            by("c")
        );
        assert!(d("valley_length").abs() < 1e-9);
    }

    /// M1: two tiers of one pitch meet in no break line; two of different
    /// pitch do.
    #[test]
    fn r14_tiers_of_one_pitch_have_no_break_line() {
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 1.0);
        t.tiers = vec![tier(1.0, 3.0, 0.0), tier(3.0, 0.0, 0.0)];
        let r = t.calculate().unwrap();
        assert!((r.tiers[0].pitch_deg - r.tiers[1].pitch_deg).abs() < 1e-9);
        assert!(
            !r.lines.iter().any(|l| l.code == "c"),
            "{:?}",
            r.lines.iter().map(|l| l.code).collect::<Vec<_>>()
        );
        t.tiers = vec![tier(1.0, 3.0, 0.0), tier(1.0, 0.0, 0.0)];
        let r = t.calculate().unwrap();
        let c: f64 = r
            .lines
            .iter()
            .filter(|l| l.code == "c")
            .map(|l| l.length)
            .sum();
        assert!((c - 12.0).abs() < 1e-9, "{c}");
    }
}

/// Cases written with `support::tower::material_tier`: tiers that take
/// their material.
mod with_material_tiers {
    use super::*;
    use crate::support::tower::material_tier::tier;

    /// Audit r3 MATH-004: the pitch break between two tiers of different
    /// materials counts for both, whatever the height it lies at (a rise set
    /// by a pitch is not a whole millimetre).
    #[test]
    fn a_pitch_break_counts_for_both_materials_at_any_height() {
        for (base, rise) in [(10.0, 1.0), (10.0, 1.2345), (10.0004, 1.0), (10.0, 1.1918)] {
            let mut p = tectora_core::Project::new("t");
            let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, base, 1.0);
            t.tiers = vec![tier(rise, 2.0, 0.0, 2), tier(2.0, 0.0, 0.0, 3)];
            p.towers.push(t);
            let lines = tectora_core::tower::lines_by_material(&p);
            let c = |m: u8| -> f64 {
                lines
                    .iter()
                    .filter(|l| l.0 == m && l.1 == "c")
                    .map(|l| l.2)
                    .sum()
            };
            assert!((c(2) - 8.0).abs() < 1e-9, "{base} {rise}: {lines:?}");
            assert!((c(3) - 8.0).abs() < 1e-9, "{base} {rise}: {lines:?}");
        }
    }

    #[test]
    fn p02_tier_materials_reach_the_totals_and_the_lines_per_material() {
        let mut p = host();
        let mut t = Tower::pyramid(Point2::new(60.0, 6.0), 4.0, 5.0, 1.0);
        // Roof tier in material 3, a second, steeper one in material 4, flat top (material 4).
        t.tiers = vec![tier(1.0, 2.0, 0.0, 3), tier(2.0, 1.0, 0.0, 4)];
        p.towers.push(t.clone());
        let r = t.calculate().unwrap();
        let with = calc(&p);
        let by = with["totals"]["area_by_material"].as_array().unwrap();
        let of = |m: u64| {
            by.iter()
                .find(|x| x[0].as_u64() == Some(m))
                .map(|x| f(&x[1]))
                .unwrap_or(0.0)
        };
        assert!(
            (of(3) - r.tiers[0].area).abs() < 1e-9,
            "material 3: {} vs {}",
            of(3),
            r.tiers[0].area
        );
        assert!(
            (of(4) - r.tiers[1].area - r.cap.as_ref().unwrap().area).abs() < 1e-9,
            "material 4: {}",
            of(4)
        );
        let lines = tectora_core::quantities::lines_by_material(&p);
        let get = |m: u8, code: &str| {
            lines
                .iter()
                .find(|x| x.0 == m)
                .and_then(|x| x.1.get(code).copied())
                .unwrap_or(0.0)
        };
        // Eave 16 m on material 3; the break between the tiers (8 m) on both; the top's edge (4 m) on 4.
        assert!((get(3, "T") - 16.0).abs() < 0.01, "T3 {}", get(3, "T"));
        // Pitch breaks are code c (K is the valley: audit MATH-001).
        assert!((get(3, "c") - 8.0).abs() < 0.01, "c3 {}", get(3, "c"));
        assert!((get(4, "c") - 12.0).abs() < 0.01, "c4 {}", get(4, "c"));
        assert_eq!(get(3, "K") + get(4, "K"), 0.0);
    }

    #[test]
    fn p18_the_hips_of_a_curved_helm_are_as_long_as_the_lines_drawn() {
        let t = tectora_core::edit::towers::preset(
            tectora_core::edit::towers::TowerPreset::Helm,
            Point2::new(0.0, 0.0),
            4.0,
            10.0,
        );
        let r = t.calculate().unwrap();
        let g: Vec<_> = r
            .lines
            .iter()
            .filter(|l| l.code == "G" && l.tier == 0)
            .collect();
        assert_eq!(g.len(), 4);
        let drawn: f64 = g[0]
            .points
            .windows(2)
            .map(|w| {
                ((w[1][0] - w[0][0]).powi(2)
                    + (w[1][1] - w[0][1]).powi(2)
                    + (w[1][2] - w[0][2]).powi(2))
                .sqrt()
            })
            .sum();
        assert!(
            (g[0].length - drawn).abs() < 0.005 * drawn,
            "{} vs drawn {drawn}",
            g[0].length
        );
        assert!((r.tiers[0].hip_length - g[0].length).abs() < 1e-12);
    }
}

/// Audit r22 TEST-2104 (mutant T05): tiers of 45° and about 39.8° meet at
/// a pitch break line.
#[test]
fn tiers_a_few_degrees_apart_have_a_break_line() {
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 1.0);
    // 45°: rise 0.5 over 0.5; then 1.25 over 1.5 = 39.8°.
    t.tiers = vec![tier(0.5, 3.0, 0.0), tier(1.25, 0.0, 0.0)];
    let r = t.calculate().unwrap();
    assert!((r.tiers[0].pitch_deg - r.tiers[1].pitch_deg).abs() > 4.0);
    let c: f64 = r
        .lines
        .iter()
        .filter(|l| l.code == "c")
        .map(|l| l.length)
        .sum();
    assert!((c - 12.0).abs() < 1e-9, "{c}");
}

/// Audit r22 MATH-2102: with one material, the lines per material are the
/// totals' lines, also where a tower's shaft stands over the ridge (the
/// ridge under the shaft comes off the material as it comes off the
/// totals).
#[test]
fn one_materials_lines_equal_the_totals_with_a_shaft_over_the_ridge() {
    let mut p = rect(10.0, 8.0, [(PITCH, 3.0, 0.0); 4]);
    let mut t = Tower::pyramid(Point2::new(5.0, 4.0), 2.0, 8.0, 2.0);
    for tier in t.tiers.iter_mut() {
        tier.material = 1;
    }
    p.towers.push(t);
    let totals = tectora_core::quantities::dacad_line_totals(&p);
    let by = tectora_core::quantities::lines_by_material(&p);
    assert_eq!(by.len(), 1, "{by:?}");
    let (mat, lines) = &by[0];
    assert_eq!(*mat, 1);
    for (code, len) in &totals {
        let got = lines.get(code).copied().unwrap_or(0.0);
        assert!(
            (got - len).abs() < 0.011,
            "{code}: {got} vs {len} ({lines:?} / {totals:?})"
        );
    }
    // The ridge under the shaft is gone from both: 2 m of ridge, the shaft
    // 2 m wide over all of it.
    assert!(
        totals.get("F").copied().unwrap_or(0.0).abs() < 0.011,
        "{totals:?}"
    );
}
