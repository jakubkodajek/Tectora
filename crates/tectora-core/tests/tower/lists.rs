//! The tower in the outputs: the price-sheet list, the breakdown, the line
//! details and the plan sheet's labels, with both pitches of a rectangular
//! tower and the dialog's tier numbers.

use crate::support::rect;
use crate::support::tower::*;
use serde_json::Value;
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::{TierKind, Tower, TowerShape};

#[test]
fn the_price_sheet_list_has_the_turrets_faces_lines_and_shaft_hole() {
    use tectora_core::export::{ListOptions, list_summary};
    let mut p = host();
    p.towers.push(turret());
    let s = list_summary(&p, &ListOptions::new("t", "28.11.2026 10:00"));
    let totals = calc(&p);
    // The list's faces less their deductions are the roof area of the
    // results, the turret included.
    let net: f64 = s.faces.iter().map(|f| f.area - f.deducted).sum();
    let roof = f(&totals["totals"]["roof_area"]);
    assert!((net - roof).abs() < 0.01, "list {net} vs results {roof}");
    // The turret is roof 2 (after the building's, numbered like dormers'
    // roofs): seven roof tiers, the lantern is no roof face.
    let tower: Vec<_> = s
        .faces
        .iter()
        .filter(|f| f.name.starts_with("2."))
        .collect();
    assert_eq!(tower.len(), 7, "{:?}", s.faces);
    assert!(tower.iter().all(|f| f.pitch <= 90.0));
    // The shaft hole: on the two long faces it straddles.
    let cut: f64 = s.faces.iter().map(|f| f.deducted).sum();
    let plan = 4.36 * 4.36 - (4.0 - std::f64::consts::PI) * 0.8 * 0.8;
    assert!(
        (cut - plan / PITCH.to_radians().cos()).abs() < 0.01 * cut,
        "{cut}"
    );
    // Its lines are the list's too.
    let r = turret().calculate().unwrap();
    let eaves: f64 = r
        .lines
        .iter()
        .filter(|l| l.code == "T")
        .map(|l| l.length)
        .sum();
    assert!(eaves > 0.0);
    let t = s.lines.iter().find(|l| l.code == "T").unwrap().length;
    let alone = list_summary(&host(), &ListOptions::new("t", "28.11.2026 10:00"));
    let t0 = alone.lines.iter().find(|l| l.code == "T").unwrap().length;
    assert!((t - t0 - eaves).abs() < 1e-3, "{t} vs {t0} + {eaves}");
}

/// Audit MATH-006: a tent roof on a 3 × 2 m shaft, 3 m high: the faces
/// over the 3 m sides stand at atan(3 / 1) = 71.57° (2 · ½ · 3 · √10 m²),
/// the others at atan(3 / 1.5) = 63.43°; both pitches are listed.
#[test]
fn a_rectangular_towers_two_pitches_are_both_listed() {
    let mut t = Tower::pyramid(Point2::new(60.0, 6.0), 3.0, 5.0, 3.0);
    t.depth = Some(2.0);
    let r = t.calculate().unwrap();
    let d = r.tiers[0].depth_sides.expect("a second pitch");
    assert!(
        (d.pitch_deg - 3f64.atan().to_degrees()).abs() < 1e-9,
        "{d:?}"
    );
    assert!((d.area - 3.0 * 10f64.sqrt()).abs() < 1e-6, "{d:?}");
    assert!((r.tiers[0].pitch_deg - 2f64.atan().to_degrees()).abs() < 1e-9);
    let mut p = host();
    p.towers.push(t);
    let by = tectora_core::quantities::area_by_pitch(&p);
    let at = |deg: f64| -> f64 {
        by.iter()
            .filter(|(pd, _)| (pd - deg).abs() < 0.01)
            .map(|(_, a)| a)
            .sum()
    };
    assert!((at(71.57) - 3.0 * 10f64.sqrt()).abs() < 0.01, "{by:?}");
    // Audit r22 TEST-2101: the closed form, not a lower bound (the depth
    // sides counted twice also passed `> 6.0`).
    assert!((at(63.43) - 2.0 * 11.25f64.sqrt()).abs() < 0.01, "{by:?}");
}

/// Audit MATH-013: the line details list every tower line, with its tower
/// and tier, and summed per code they give the towers' line totals.
#[test]
fn the_line_details_list_the_towers_lines() {
    let mut p = host();
    p.towers.push(turret());
    let mut square = Tower::pyramid(Point2::new(60.0, 6.0), 3.0, 5.0, 3.0);
    square.tiers = vec![
        tier(1.0, 2.0, 0.0),
        tier(1.0, 1.0, 0.0),
        tier(1.0, 0.0, 0.0),
    ];
    p.towers.push(square);
    let lines = tectora_core::lineinfo::tower_line_details(&p);
    assert!(lines.iter().any(|l| l.tower == 0) && lines.iter().any(|l| l.tower == 1));
    let totals = tectora_core::tower::line_totals(&p);
    for &(code, _) in &totals {
        let total: f64 = totals
            .iter()
            .filter(|(c, _)| *c == code)
            .map(|(_, l)| l)
            .sum();
        let sum: f64 = lines
            .iter()
            .filter(|l| l.code == code)
            .map(|l| l.counted_length)
            .sum();
        assert!((sum - total).abs() < 1e-9, "{code}: {sum} vs {total}");
    }
    // A hip of the square pyramid runs from its tier's bottom to its top.
    let hip = lines
        .iter()
        .find(|l| l.tower == 1 && l.code == "G")
        .expect("a hip");
    assert!(!hip.closed && hip.z_high > hip.z_low, "{hip:?}");
    assert!((hip.length - hip.plan_length.hypot(hip.z_high - hip.z_low)).abs() < 1e-9);
}

/// The texts of the plan sheet.
fn sheet_texts(p: &tectora_core::Project) -> Vec<String> {
    use tectora_core::export::{Shape, SheetInfo, plan_sheet};
    let info = SheetInfo {
        stamp: "28.11.2026 10:00".into(),
        decimals: 3,
    };
    plan_sheet(p, &info)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// Audit r2 UX-006: the list's rows of a tower carry the tier's number as
/// the tower dialog and the results' steps count it (the lantern, tier 5,
/// has no row; the flat top none here), so row `2.04` is "Pás 4".
#[test]
fn the_list_rows_of_a_tower_carry_the_dialogs_tier_numbers() {
    use tectora_core::export::{ListOptions, list_summary};
    let mut p = host();
    p.towers.push(turret());
    let s = list_summary(&p, &ListOptions::new("t", "28.11.2026 10:00"));
    let r = turret().calculate().unwrap();
    let want: Vec<String> = r
        .tiers
        .iter()
        .filter(|t| t.kind == TierKind::Roof)
        .map(|t| format!("2.{:02}", t.index + 1))
        .collect();
    let got: Vec<String> = s
        .faces
        .iter()
        .filter(|f| f.name.starts_with("2."))
        .map(|f| f.name.clone())
        .collect();
    assert_eq!(got, want);
    assert!(!got.contains(&"2.05".to_string()), "the lantern has no row");
    for t in r.tiers.iter().filter(|t| t.kind == TierKind::Roof) {
        let row = s
            .faces
            .iter()
            .find(|f| f.name == format!("2.{:02}", t.index + 1))
            .unwrap();
        assert!((row.area - t.area).abs() < 1e-3, "{}: {row:?}", t.index);
    }
}

/// Audit r2 UX-006: a rectangle's tier of two pitches is two rows of the
/// tier's number, and its flat top the number after the last tier.
#[test]
fn a_rectangular_tower_lists_both_pitches_of_a_tier_under_its_number() {
    use tectora_core::export::{ListOptions, list_summary};
    let mut p = host();
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 3.0, 14.0, 1.5);
    t.shape = TowerShape::Rectangle;
    t.depth = Some(2.0);
    t.tiers = vec![tier(1.5, 1.0, 0.0)];
    p.towers.push(t.clone());
    let r = t.calculate().unwrap();
    assert!(r.tiers[0].depth_sides.is_some() && r.cap.is_some());
    let s = list_summary(&p, &ListOptions::new("t", "28.11.2026 10:00"));
    let names: Vec<&str> = s
        .faces
        .iter()
        .filter(|f| f.name.starts_with("2."))
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["2.01", "2.01", "2.02"]);
    let texts = sheet_texts(&p);
    let d = r.tiers[0].depth_sides.unwrap();
    let pitch = format!(
        "{}° / {}°",
        tectora_core::export::num(r.tiers[0].pitch_deg, 2),
        tectora_core::export::num(d.pitch_deg, 2)
    );
    assert!(texts.contains(&pitch), "{pitch} not in {texts:?}");
}

/// Audit r2 UX-006: the plan sheet labels every roof tier of a turret with
/// its own area and pitch, not the whole tower with its lowest tier's pitch.
#[test]
fn the_plan_sheet_labels_every_roof_tier_of_a_tower() {
    use tectora_core::export::num;
    let mut p = host();
    p.towers.push(turret());
    let r = turret().calculate().unwrap();
    let texts = sheet_texts(&p);
    for t in r.tiers.iter().filter(|t| t.kind == TierKind::Roof) {
        let area = format!("{}m²", num(t.area, 3));
        assert!(
            texts.contains(&area),
            "tier {}: {area} not in {texts:?}",
            t.index + 1
        );
        let pitch = format!("{}°", num(t.pitch_deg.min(180.0 - t.pitch_deg), 2));
        assert!(
            texts.contains(&pitch),
            "tier {}: {pitch} not in {texts:?}",
            t.index + 1
        );
    }
    let whole = format!("{}m²", num(r.roof_area(), 3));
    assert!(
        !texts.contains(&whole),
        "{whole}: one label for the whole tower"
    );
}

/// M176, M183: the breakdown keeps a rectangle's second pitch, and the
/// line details give a tower's hip its slope.
#[test]
fn r25_the_breakdown_and_line_details_keep_a_towers_pitches() {
    let mut p = host();
    let mut t = Tower::pyramid(Point2::new(100.0, 100.0), 3.0, 9.0, 3.0);
    t.shape = TowerShape::Rectangle;
    t.depth = Some(2.0);
    p.towers.push(t.clone());
    let r = t.calculate().unwrap();
    let b = tectora_core::breakdown::breakdown(&p);
    let d = b.towers[0].tiers[0]
        .depth_sides
        .expect("both pitches in the breakdown");
    assert!((d.pitch_deg - r.tiers[0].depth_sides.unwrap().pitch_deg).abs() < 1e-9);
    let v = serde_json::to_value(tectora_core::lineinfo::tower_line_details(&p)).unwrap();
    let s = v.to_string();
    // A hip of the 3 × 2 pyramid: plan √(1.5² + 1²), rise 3.
    let slope = (3.0f64).atan2((1.5f64 * 1.5 + 1.0).sqrt()).to_degrees();
    let hips: Vec<&Value> = v
        .as_array()
        .map(|a| a.iter().filter(|l| l["code"] == "G").collect())
        .unwrap_or_default();
    assert!(!hips.is_empty(), "{}", &s[..s.len().min(600)]);
    for h in hips {
        let got = h["slope_deg"].as_f64().unwrap_or(f64::NAN);
        assert!((got - slope).abs() < 0.01, "{got} vs {slope}: {h}");
    }
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;
    use crate::support::tower::preset_tier::tier;

    /// M47: a flat-topped tower's top is in the breakdown's materials, so the
    /// materials add up to the roof area of the job.
    #[test]
    fn r07_a_flat_top_is_in_the_breakdowns_materials() {
        let mut p = host();
        let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 4.0, 16.0, 1.0);
        t.tiers = vec![tier(1.0, 2.0, 0.0)];
        p.towers.push(t.clone());
        let r = t.calculate().unwrap();
        let cap = r.cap.as_ref().unwrap().area;
        assert!((cap - 4.0).abs() < 1e-9);
        let b = tectora_core::breakdown::breakdown(&p);
        let materials: f64 = b.materials.iter().map(|m| m.area).sum();
        let total = calc(&p)["totals"]["roof_area"].as_f64().unwrap();
        assert!(
            (materials - total).abs() < 1e-6,
            "materials {materials} vs total {total}"
        );
        let towers: f64 = b
            .materials
            .iter()
            .flat_map(|m| &m.items)
            .filter(|i| i.tower.is_some())
            .map(|i| i.area)
            .sum();
        assert!(
            (towers - r.roof_area()).abs() < 1e-6,
            "{towers} vs {}",
            r.roof_area()
        );
    }

    /// M50, M51: the price list has every line code of a tower and its tiers'
    /// own materials.
    #[test]
    fn r15_the_list_has_the_towers_lines_and_materials() {
        use tectora_core::export::{ListOptions, list_summary};
        let opts = ListOptions::new("t", "28.11.2026 10:00");
        let alone = list_summary(&host(), &opts);
        let mut t = Tower::pyramid(Point2::new(100.0, 100.0), 2.0, 9.0, 1.0);
        t.tiers = vec![tier(1.0, 1.0, 0.0), tier(2.0, 0.0, 0.0)];
        t.tiers[0].material = 4;
        t.tiers[1].material = 3;
        let r = t.calculate().unwrap();
        let mut p = host();
        p.towers.push(t);
        let s = list_summary(&p, &opts);
        let line = |s: &tectora_core::export::ListSummary, c: &str| -> f64 {
            s.lines
                .iter()
                .filter(|l| l.code == c)
                .map(|l| l.length)
                .sum()
        };
        for code in ["T", "G", "c"] {
            let own: f64 = r
                .lines
                .iter()
                .filter(|l| l.code == code)
                .map(|l| l.length)
                .sum();
            assert!(own > 0.0, "{code}");
            assert!(
                (line(&s, code) - line(&alone, code) - own).abs() < 1e-3,
                "{code}: {} vs {} + {own}",
                line(&s, code),
                line(&alone, code)
            );
        }
        let mat = |s: &tectora_core::export::ListSummary, m: u8| -> f64 {
            s.materials
                .iter()
                .filter(|x| x.material == m)
                .map(|x| x.area)
                .sum()
        };
        assert!(
            (mat(&s, 4) - mat(&alone, 4) - r.tiers[0].area).abs() < 1e-3,
            "slate {}",
            mat(&s, 4)
        );
        assert!(
            (mat(&s, 3) - mat(&alone, 3) - r.tiers[1].area).abs() < 1e-3,
            "stone {}",
            mat(&s, 3)
        );
    }
}

/// Cases written with `support::tower::material_tier`: tiers that take
/// their material.
mod with_material_tiers {
    use super::*;
    use crate::support::tower::material_tier::tier;

    /// Audit r3 UX-008: every tower tier of the breakdown carries the name of
    /// its row in the export's list (`Z<roof>.<nn>`), and so does a flat top.
    #[test]
    fn the_breakdown_names_each_tower_tier_by_its_list_row() {
        let mut p = rect(12.0, 8.0, [(35.0, 3.0, 0.0); 4]);
        let b = {
            let mut q = rect(6.0, 6.0, [(35.0, 3.0, 0.0); 4]).parts.remove(0);
            for e in &mut q.edges {
                e.start.x += 20.0;
            }
            q
        };
        p.parts.push(b);
        let mut t = Tower::pyramid(Point2::new(6.0, 4.0), 2.0, 9.0, 1.0);
        t.tiers = vec![
            tier(1.0, 1.0, 0.0, 2),
            tier(1.0, 1.0, 0.0, 2),
            tier(1.0, 0.5, 0.0, 2),
        ];
        p.towers.push(t);
        let bd = serde_json::to_value(tectora_core::breakdown::breakdown(&p)).unwrap();
        let tiers = bd["towers"][0]["tiers"].as_array().unwrap().clone();
        let rows: Vec<Value> = tiers.iter().map(|t| t["list_row"].clone()).collect();
        // Two buildings: the tower is roof 3; its lantern tier is wall, no row.
        assert_eq!(
            rows,
            [
                serde_json::json!("Z3.01"),
                Value::Null,
                serde_json::json!("Z3.03")
            ]
        );
        assert_eq!(bd["towers"][0]["cap_list_row"], "Z3.04");
        let list = tectora_core::export::dacad_list(
            &p,
            &tectora_core::export::ListOptions::new("t", "01.01.2026 00:00"),
        );
        for name in ["Z3.01", "Z3.03", "Z3.04"] {
            assert!(list.contains(name), "{name} not in the list:\n{list}");
        }
    }
}

/// Audit r22 TEST-2101 (mutant T03): the area by pitch of a 3 × 2 m
/// pyramid adds up to its roof area and each pitch carries its own two
/// faces (closed form).
#[test]
fn a_rectangular_towers_area_by_pitch_adds_up_to_its_roof() {
    let mut t = Tower::pyramid(Point2::new(60.0, 6.0), 3.0, 5.0, 3.0);
    t.depth = Some(2.0);
    let roof = t.calculate().unwrap().roof_area();
    let mut p = rect(30.0, 12.0, [(40.0, 8.0, 0.0); 4]);
    p.towers.push(t);
    let by = tectora_core::tower::area_by_pitch(&p);
    let sum: f64 = by.iter().map(|(_, a)| a).sum();
    assert!((sum - roof).abs() < 1e-9, "{by:?} vs {roof}");
    let at = |deg: f64| -> f64 {
        by.iter()
            .filter(|(d, _)| (d - deg).abs() < 0.01)
            .map(|(_, a)| a)
            .sum()
    };
    assert!((at(63.43) - 2.0 * 11.25f64.sqrt()).abs() < 1e-6, "{by:?}");
    assert!((at(71.57) - 3.0 * 10f64.sqrt()).abs() < 1e-6, "{by:?}");
}
