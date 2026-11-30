//! Towers and turrets on a roof (`tectora_core::tower`): the case that made
//! them, a church-like turret on the ridge of a hip roof (a real job's
//! drawings: a shaft 4.36 m square with rounded corners, a bell helm, an
//! onion, a lantern, a small onion and a spire), checked against what can
//! be worked out independently of the tower code:
//!
//! - the tower's roof area against a triangulation of the rings it draws,
//! - the hole the shaft cuts into the roof against its plan area over the
//!   cosine of the pitch,
//! - the totals against the host roof alone plus the tower minus the hole.

mod support;

use serde_json::Value;
use support::rect;
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::{TierKind, Tower, TowerShape, TowerTier};

const PITCH: f64 = 40.0;
const EAVE: f64 = 8.0;

/// A hip roof 30 × 12 m, 40°, eave 8 m, no overhang: its ridge runs along
/// y = 6 from x = 6 to x = 24 at 8 + 6·tan 40° = 13.03 m.
fn host() -> tectora_core::Project {
    rect(30.0, 12.0, [(PITCH, EAVE, 0.0); 4])
}

fn tier(rise: f64, top_width: f64, bulge: f64) -> TowerTier {
    TowerTier {
        rise,
        top_width,
        bulge,
        material: 2,
    }
}

/// The turret of the drawings (profile measured from the elevation, 1:50):
/// its roof starts at 17 m on a 4.36 m shaft with 0.8 m corner radius.
fn turret() -> Tower {
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 4.36, 17.0, 1.0);
    t.label = "Věž".into();
    t.corner_radius = 0.8;
    t.tiers = vec![
        tier(1.23, 3.0, -0.08), // bell helm, concave
        tier(1.54, 2.95, 0.0),  // steep upper helm
        tier(0.15, 3.2, 0.0),   // cornice under the onion, leaning out
        tier(1.49, 1.5, 0.5),   // big onion
        tier(1.95, 1.5, 0.0),   // lantern (vertical walls)
        tier(0.05, 1.95, 0.0),  // cornice
        tier(1.44, 0.8, 0.25),  // small onion
        tier(1.44, 0.0, -0.1),  // spire, concave
    ];
    t
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

/// Area of a band between two rings with matching points, as triangles.
fn band_area(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    let tri = |p: [f64; 3], q: [f64; 3], r: [f64; 3]| {
        let u = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let v = [r[0] - p[0], r[1] - p[1], r[2] - p[2]];
        let c = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.0
    };
    let n = a.len();
    assert_eq!(n, b.len(), "rings of one band have the same points");
    (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            tri(a[i], a[j], b[j]) + tri(a[i], b[j], b[i])
        })
        .sum()
}

#[test]
fn the_turrets_roof_area_matches_the_surface_it_draws() {
    let t = turret();
    assert!(t.problems().is_empty(), "{:?}", t.problems());
    let r = t.calculate().expect("a tower without problems calculates");
    assert!(
        (r.top_height - 17.0 - 9.29).abs() < 1e-9,
        "{}",
        r.top_height
    );
    let mut drawn_roof = 0.0;
    let mut drawn_wall = 0.0;
    for tier in &r.tiers {
        let area: f64 = tier.rings.windows(2).map(|w| band_area(&w[0], &w[1])).sum();
        // The drawn rings are coarser than the exact calculation (16 steps
        // a turn, 12 chords per curved tier): within 3 %.
        let rel = (tier.area - area) / tier.area;
        assert!(
            rel.abs() < 0.03,
            "tier {}: exact {} drawn {area} ({rel})",
            tier.index,
            tier.area
        );
        match tier.kind {
            TierKind::Roof => drawn_roof += area,
            TierKind::Wall => drawn_wall += area,
        }
    }
    // The lantern is the only vertical tier: wall, not roof.
    assert_eq!(
        r.tiers.iter().filter(|t| t.kind == TierKind::Wall).count(),
        1
    );
    assert!((r.wall_area() - drawn_wall).abs() / r.wall_area() < 0.03);
    assert!((r.roof_area() - drawn_roof).abs() / r.roof_area() < 0.03);
    // The lantern is a rounded square 1.5 m wide (corner radius scaled
    // with it) and 1.95 m high.
    let scale = 1.5 / 4.36;
    let side = 1.5 - 2.0 * 0.8 * scale;
    let perimeter = 4.0 * side + 2.0 * std::f64::consts::PI * 0.8 * scale;
    assert!(
        (r.wall_area() - perimeter * 1.95).abs() < 0.01 * perimeter * 1.95,
        "{} vs {}",
        r.wall_area(),
        perimeter * 1.95
    );
    // Rounded corners: no hips anywhere.
    assert!(r.lines.iter().all(|l| l.code != "G"));
}

#[test]
fn the_turret_cuts_its_shaft_out_of_the_ridge_and_adds_its_roof() {
    let alone = calc(&host());
    let mut p = host();
    p.towers.push(turret());
    let with = calc(&p);
    let roof = |v: &Value| f(&v["totals"]["roof_area"]);
    let parts = |v: &Value| -> f64 {
        v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| f(&p["quantities"]["roof_area"]))
            .sum()
    };
    let tower = &with["towers"][0];
    let tower_roof = f(&tower["roof_area"]);
    let t = turret();
    let rr = t.calculate().unwrap();
    assert!((tower_roof - rr.roof_area()).abs() < 1e-9);
    // The shaft stands on both faces of the ridge: its hole is its plan
    // area (a rounded square) over cos 40°, the same on either side.
    let plan = 4.36 * 4.36 - (4.0 - std::f64::consts::PI) * 0.8 * 0.8;
    let hole = plan / PITCH.to_radians().cos();
    let cut = parts(&alone) - parts(&with);
    assert!(
        (cut - hole).abs() < 0.01 * hole,
        "hole {cut} m², expected {hole} m²"
    );
    // Totals: the roof minus the hole plus the tower's roof.
    assert!(
        (roof(&with) - (roof(&alone) - cut + tower_roof)).abs() < 1e-6,
        "{} vs {} - {cut} + {tower_roof}",
        roof(&with),
        roof(&alone)
    );
    // The shaft stands in the roof, its base above the ridge; its walls go
    // from the roof (lowest at the shaft's sides away from the ridge) up to
    // 17 m.
    let shaft = &tower["shaft"];
    assert_eq!(shaft["on_roof"], true);
    assert_eq!(shaft["base_below_roof"], false);
    let ridge = EAVE + 6.0 * PITCH.to_radians().tan();
    let zs: Vec<f64> = shaft["bottom"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| f(&p[2]))
        .collect();
    let lowest = ridge - (2.18 + 0.05) * PITCH.to_radians().tan();
    assert!(
        zs.iter().all(|&z| z <= ridge + 1e-6 && z >= lowest - 1e-6),
        "{zs:?}"
    );
    let wall = f(&shaft["wall_area"]);
    let perimeter = 4.0 * (4.36 - 1.6) + 2.0 * std::f64::consts::PI * 0.8;
    assert!(
        wall > perimeter * (17.0 - ridge) && wall < perimeter * (17.0 - lowest),
        "{wall}"
    );
}

/// Audit MATH-008: a square shaft 4 × 4 m on the ridge: the front and back
/// walls stand on the roof 2 m below the ridge's plan line, the sides run
/// over the ridge (mean roof height halfway). Exact, but for the 5 cm
/// the roof is read outside the shaft.
#[test]
fn the_shaft_walls_follow_the_roof_over_the_ridge() {
    let mut p = host();
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 4.0, 17.0, 3.0);
    t.label = String::new();
    p.towers.push(t);
    let v = calc(&p);
    let tan = PITCH.to_radians().tan();
    let ridge = EAVE + 6.0 * tan;
    let front = ridge - 2.05 * tan;
    let sides_mean = ridge - 1.025 * tan;
    let exact = 2.0 * 4.0 * (17.0 - front) + 2.0 * 4.0 * (17.0 - sides_mean);
    let wall = f(&v["towers"][0]["shaft"]["wall_area"]);
    assert!((wall - exact).abs() < 0.01 * exact, "{wall} vs {exact}");
}

#[test]
fn a_cone_on_a_round_tower_is_pi_r_times_its_slant() {
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 6.0);
    t.shape = TowerShape::Circle;
    let r = t.calculate().unwrap();
    let exact = std::f64::consts::PI * 2.0 * (2.0f64 * 2.0 + 6.0 * 6.0).sqrt();
    // The circle is a fine polygon, inscribed: a hair under the exact cone.
    assert!(
        (r.roof_area() - exact).abs() / exact < 1e-3,
        "{} vs {exact}",
        r.roof_area()
    );
    let eave = r.lines.iter().find(|l| l.code == "T").unwrap();
    assert!((eave.length - 4.0 * std::f64::consts::PI).abs() < 4e-3 * 4.0);
}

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

/// Audit MATH-002/004: the hole of a shaft with a tiny corner radius, a
/// small round shaft or a many-sided one is its true plan area over the
/// cosine of the pitch, and the building keeps the standard calculation.
#[test]
fn every_shaft_is_cut_by_its_true_plan_area() {
    let alone = calc(&host());
    let parts = |v: &Value| -> f64 {
        v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| f(&p["quantities"]["roof_area"]))
            .sum()
    };
    let base = parts(&alone);
    let mut cases: Vec<(String, Tower)> = Vec::new();
    for r in [1e-9, 1e-7, 1e-4, 1e-3, 5e-3, 0.01, 0.02, 0.05, 0.1, 0.5] {
        let mut t = Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 1.5);
        t.corner_radius = r;
        cases.push((format!("radius {r}"), t));
    }
    for w in [0.2, 0.3, 0.5, 2.0, 4.0] {
        let mut t = Tower::pyramid(Point2::new(15.0, 3.0), w, 14.0, 1.5);
        t.shape = TowerShape::Circle;
        cases.push((format!("circle {w}"), t));
        let mut p = Tower::pyramid(Point2::new(15.0, 3.0), w, 14.0, 1.5);
        p.shape = TowerShape::Polygon;
        p.sides = 64;
        cases.push((format!("64-gon {w}"), p));
    }
    let cos = PITCH.to_radians().cos();
    for (name, t) in cases {
        assert!(t.problems().is_empty(), "{name}: {:?}", t.problems());
        let plan = t.calculate().unwrap().base_area;
        let mut p = host();
        p.towers.push(t);
        let v = calc(&p);
        let cut = base - parts(&v);
        let hole = plan / cos;
        assert!(
            (cut - hole).abs() < 0.005 * hole + 1e-3,
            "{name}: cut {cut} m², expected {hole} m²"
        );
        let warnings = serde_json::to_string(&v["parts"][0]["geometry"]["warnings"]).unwrap();
        assert!(
            !warnings.contains("not_calculated_by_core"),
            "{name}: {warnings}"
        );
    }
}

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

/// Audit MATH-010: a mirrored building's tower is the mirror image of the
/// tower, also for a shape symmetric about one axis only (a triangle).
#[test]
fn a_mirrored_towers_shaft_is_the_mirror_image() {
    use tectora_core::edit::transform::{PlanMap, transform_part};
    for sides in [3u32, 4, 5, 8] {
        let mut t = Tower::pyramid(Point2::new(15.0, 3.0), 2.0, 14.0, 1.5);
        t.shape = TowerShape::Polygon;
        t.sides = sides;
        t.rotation_deg = 10.0;
        let mut p = host();
        p.towers.push(t.clone());
        let m = PlanMap::Mirror {
            centre: Point2::new(15.0, 6.0),
            deg: 0.0,
        };
        transform_part(&mut p, 0, m, 0);
        let got = p.towers[0].footprint();
        let want: Vec<Point2> = t.footprint().iter().map(|&q| m.apply(q)).collect();
        for w in &want {
            assert!(
                got.iter().any(|g| g.distance(*w) < 1e-3),
                "{sides} sides: {w:?} not in {got:?}"
            );
        }
    }
}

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

/// Audit ERR-005: a shaft wider than the building takes all of its roof;
/// the warning names the tower, not a chimney the job does not have.
#[test]
fn a_shaft_that_takes_the_whole_roof_is_named_in_the_warning() {
    let mut p = host();
    p.towers
        .push(Tower::pyramid(Point2::new(15.0, 6.0), 40.0, 17.0, 2.0));
    let geos = tectora_core::openings::generate_project(&p);
    let w = geos[0]
        .warnings
        .iter()
        .find(|w| w.kind == tectora_core::check::WarningKind::NoRoofArea)
        .unwrap_or_else(|| panic!("no_roof_area: {:?}", geos[0].warnings));
    assert_eq!(w.towers, vec![0], "{w:?}");
    // A chimney over the whole building is no tower's doing.
    let mut c = host();
    c.chimneys.push(tectora_core::model::Chimney {
        corners: [(-5.0, -5.0), (35.0, -5.0), (35.0, 17.0), (-5.0, 17.0)]
            .map(|(x, y)| Point2::new(x, y))
            .to_vec(),
        height: 17.0,
    });
    c.towers
        .push(Tower::pyramid(Point2::new(60.0, 6.0), 3.0, 17.0, 2.0));
    let geos = tectora_core::openings::generate_project(&c);
    for w in &geos[0].warnings {
        assert!(w.towers.is_empty(), "{w:?}");
    }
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
