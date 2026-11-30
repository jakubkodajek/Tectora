//! What the editor operations do with towers: height changes, deletes,
//! moving, turning and copying, and save and load.

use crate::support;
use crate::support::rect;
use crate::support::tower::*;
use serde_json::Value;
use tectora_core::Project;
use tectora_core::edit::transform::{ItemKind, ItemRef, PlanMap, transform_items};
use tectora_core::geom::Point2;
use tectora_core::tower::{Tower, TowerShape};

/// Audit r3 ARCH-002: a building height that puts a tower's eave under the
/// ground is refused by the operation itself (the app's command and MCP
/// answer alike), with the tower's code, and changes nothing.
#[test]
fn a_height_that_puts_a_tower_eave_below_ground_is_refused() {
    let mut p = rect(12.0, 8.0, [(35.0, 3.0, 0.0); 4]);
    let mut t = Tower::pyramid(Point2::new(6.0, 4.0), 2.0, 6.0, 2.5);
    t.shape = TowerShape::Circle;
    t.overhang = 2.0;
    p.towers.push(t);
    assert!(p.problems().is_empty(), "{:?}", p.problems());
    let before = p.clone();
    let e = tectora_core::edit::height::set_part_height(&mut p, 0, 1.0).unwrap_err();
    assert!(e.contains("tower index 0"), "{e}");
    assert!(e.ends_with("(tower_overhang)"), "{e}");
    assert_eq!(p, before);
    let e = tectora_core::edit::height::set_part_eave_height(&mut p, 0, 1.0).unwrap_err();
    assert!(e.ends_with("(tower_overhang)"), "{e}");
    assert_eq!(p, before);
    // A lowering that keeps the eave above ground carries the tower.
    assert!(tectora_core::edit::height::set_part_height(&mut p, 0, 2.5).unwrap());
    assert!((p.towers[0].base_height - 5.5).abs() < 1e-9);
}

/// Audit r3 ARCH-003: the core says which towers deleting a building
/// would remove, the ones `delete_part` then removes, without changing the
/// job (the editor's question names exactly those).
#[test]
fn the_towers_a_delete_would_remove_come_from_the_core() {
    let mut p = rect(12.0, 8.0, [(35.0, 3.0, 0.0); 4]);
    let mut b = rect(10.0, 8.0, [(35.0, 3.0, 0.0); 4]).parts.remove(0);
    for e in &mut b.edges {
        e.start.x += 8.0;
    }
    b.name = "B".into();
    p.parts.push(b);
    let mut both = Tower::pyramid(Point2::new(10.0, 4.0), 1.0, 9.0, 1.0);
    both.label = "in both".into();
    let mut only = Tower::pyramid(Point2::new(3.0, 4.0), 1.0, 9.0, 1.0);
    only.label = "A only".into();
    p.towers.push(both);
    p.towers.push(only);
    let before = p.clone();
    let asked = tectora_core::commands::towers_removed_by(&p, 0).unwrap();
    assert_eq!(asked["towers_removed"], serde_json::json!([1]));
    assert_eq!(p, before);
    let done = tectora_core::commands::delete_part(&p, 0).unwrap();
    assert_eq!(done["towers_removed"], asked["towers_removed"]);
    let req: tectora_core::commands::GeometryRequest = serde_json::from_value(serde_json::json!({
        "op": "towers_removed_by", "project": p, "part": 0
    }))
    .unwrap();
    let v = tectora_core::commands::item_geometry(&req).unwrap();
    assert_eq!(v["towers_removed"], serde_json::json!([1]));
    let e = tectora_core::commands::towers_removed_by(&p, 5).unwrap_err();
    assert_eq!(e.code, "refused");
}

#[test]
fn p11_a_single_tower_moves_turns_and_copies_as_an_item() {
    let mut p = host();
    let mut t = Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 2.0);
    t.rotation_deg = 30.0;
    p.towers.push(t);
    let it = [ItemRef {
        kind: ItemKind::Tower,
        index: 0,
    }];
    transform_items(&mut p, &it, PlanMap::Move { dx: 1.0, dy: -0.5 }, 0).unwrap();
    assert_eq!(p.towers[0].center, Point2::new(16.0, 2.5));
    assert_eq!(p.towers[0].rotation_deg, 30.0);
    let out = transform_items(
        &mut p,
        &it,
        PlanMap::Rotate {
            centre: Point2::new(16.0, 2.5),
            deg: 90.0,
        },
        1,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![ItemRef {
            kind: ItemKind::Tower,
            index: 1
        }]
    );
    assert_eq!(p.towers[1].rotation_deg, 120.0);
    assert_eq!(p.towers[0].rotation_deg, 30.0);
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;

    /// M230: a tower that stands on two buildings stays when one is deleted.
    #[test]
    fn r10_a_tower_on_two_buildings_stays_when_one_goes() {
        let mut p = host();
        let wing = support::uniform(
            &[(11.0, -8.0), (19.0, -8.0), (19.0, 2.0), (11.0, 2.0)],
            40.0,
            5.0,
            0.0,
        );
        p.parts.push(wing.parts[0].clone());
        p.towers
            .push(Tower::pyramid(Point2::new(15.0, 1.0), 1.0, 16.0, 1.0)); // in both
        p.towers
            .push(Tower::pyramid(Point2::new(15.0, -5.0), 1.0, 16.0, 1.0)); // wing only
        p.towers
            .push(Tower::pyramid(Point2::new(50.0, 50.0), 1.0, 16.0, 1.0)); // on no building
        let gone = tectora_core::edit::transform::delete_part(&mut p, 1).unwrap();
        assert_eq!(gone, vec![1]);
        assert_eq!(p.towers.len(), 2);
        assert_eq!(p.towers[0].center, Point2::new(15.0, 1.0));
        assert_eq!(p.towers[1].center, Point2::new(50.0, 50.0));
    }
}

/// Cases written with `support::tower::material_tier`: tiers that take
/// their material.
mod with_material_tiers {
    use super::*;
    use crate::support::tower::material_tier::tier;

    #[test]
    fn p07_turning_a_tower_changes_no_figure() {
        let mut a = Tower::pyramid(Point2::new(60.0, 6.0), 4.0, 5.0, 3.0);
        a.depth = Some(2.5);
        a.corner_radius = 0.5;
        a.tiers = vec![tier(1.0, 3.0, -0.1, 2), tier(2.0, 0.0, 0.2, 2)];
        let mut b = a.clone();
        b.rotation_deg = 33.3;
        let (ra, rb) = (a.calculate().unwrap(), b.calculate().unwrap());
        assert!((ra.roof_area() - rb.roof_area()).abs() < 1e-9);
        assert!((ra.base_perimeter - rb.base_perimeter).abs() < 1e-9);
    }

    #[test]
    fn p09_a_tower_survives_a_save_and_load_with_its_defaults_left_out() {
        let mut p = host();
        let mut t = Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 2.0);
        t.shape = TowerShape::Polygon;
        t.sides = 6;
        t.rotation_deg = 12.5;
        t.depth = None;
        t.tiers = vec![tier(1.0, 1.0, 0.0, 1), tier(1.0, 0.0, -0.05, 2)];
        p.towers.push(t);
        let s = p.to_json().unwrap();
        let q = Project::from_json(&s).unwrap();
        assert_eq!(p.towers, q.towers);
        // A tier written without `material` is sheet metal (2), not tiles.
        let mut v: Value = serde_json::from_str(&s).unwrap();
        v["towers"][0]["tiers"][0]
            .as_object_mut()
            .unwrap()
            .remove("material");
        let q = Project::from_json(&v.to_string()).unwrap();
        assert_eq!(q.towers[0].tiers[0].material, 2);
    }
}
