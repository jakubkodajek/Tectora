//! The tower overhang: the typed distance on every side, rounded corners
//! pushed out, the tangent of a curved first tier carried on to the eave,
//! and overhangs refused under steep or leaning tiers.

use crate::support::tower::*;
use std::f64::consts::PI;
use tectora_core::geom::Point2;
use tectora_core::tower::{Tower, TowerShape};

/// Audit r2 UX-001: a cone on a round building with an eave overhang: the
/// roof runs on at its own pitch to the overhang line, where the eave is,
/// `overhang · tan(pitch)` below the base height (the roof over the wall
/// line, as a wall's roof is measured); the tip stays where it was.
#[test]
fn a_tower_overhang_carries_the_first_tier_on_to_the_eave() {
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 8.0, 10.0, 10.0);
    t.shape = TowerShape::Circle;
    t.overhang = 0.5;
    assert!(t.problems().is_empty(), "{:?}", t.problems());
    let r = t.calculate().unwrap();
    let tan = 10.0 / 4.0;
    let (r1, h1) = (4.5, 4.5 * tan);
    let exact = std::f64::consts::PI * r1 * (r1 * r1 + h1 * h1).sqrt();
    assert!(
        (r.roof_area() - exact).abs() < 1e-3 * exact,
        "{} vs {exact}",
        r.roof_area()
    );
    let eave = r.lines.iter().find(|l| l.code == "T").unwrap();
    assert!((eave.length - std::f64::consts::PI * 9.0).abs() < 1e-3 * 28.3);
    assert!(
        (eave.points[0][2] - (10.0 - 0.5 * tan)).abs() < 1e-3,
        "{:?}",
        eave.points[0]
    );
    assert!((r.top_height - 20.0).abs() < 1e-9);
    assert!((r.tiers[0].pitch_deg - tan.atan().to_degrees()).abs() < 1e-9);
    // The shaft is the wall's: its cut and base are as without overhang.
    let mut flush = t.clone();
    flush.overhang = 0.0;
    assert_eq!(t.footprint(), flush.footprint());
    assert!(
        r.base_area > 50.0 && (r.base_area - flush.calculate().unwrap().base_area).abs() < 1e-9
    );
}

/// Audit r2 UX-001: the overhang is saved only when given, and refused
/// where it cannot be: negative, too large, or under a first tier that
/// does not slope down outward (a lantern wall).
#[test]
fn a_tower_overhang_is_optional_and_refused_where_it_cannot_be() {
    let t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 3.0);
    let json = serde_json::to_string(&t).unwrap();
    assert!(!json.contains("overhang"), "{json}");
    let back: Tower = serde_json::from_str(&json).unwrap();
    assert_eq!(back.overhang, 0.0);
    let code = |t: &Tower| t.problems().into_iter().map(|p| p.0).collect::<Vec<_>>();
    for o in [-0.1, 1e3, f64::NAN] {
        let mut b = t.clone();
        b.overhang = o;
        assert!(!code(&b).is_empty(), "{o}");
    }
    let mut wall = t.clone();
    wall.tiers = vec![tier(1.0, 4.0, 0.0), tier(2.0, 0.0, 0.0)];
    wall.overhang = 0.3;
    assert_eq!(code(&wall), ["tower_overhang"]);
    let mut ok = t.clone();
    ok.overhang = 0.3;
    assert!(code(&ok).is_empty());
}

fn rect_tower(width: f64, depth: f64, rise: f64, overhang: f64) -> Tower {
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), width, 10.0, rise);
    t.depth = Some(depth);
    t.overhang = overhang;
    t
}

/// Audit r3 MATH-001: a rectangle's overhang is the typed distance on all
/// four sides, each side's plane running on at its own pitch (the eave of
/// the steeper sides lower, as on a hip roof with two pitches), so the
/// same tower entered as 2 × 6 or 6 × 2 gives one roof. Closed form: the
/// lowest of the four planes over the eave rectangle 3 × 7.
#[test]
fn a_rectangular_tower_overhang_is_the_typed_distance_on_every_side() {
    let a = rect_tower(2.0, 6.0, 3.0, 0.5).calculate().unwrap();
    let b = rect_tower(6.0, 2.0, 3.0, 0.5).calculate().unwrap();
    // Planes z = 3 (1 - |x|) and z = 3 - |y| over [-1.5, 1.5] × [-3.5, 3.5]:
    // in a quarter the steep plane holds y < 3x.
    let steep = 49.0 / 24.0 + 3.5 / 3.0;
    let flat = 1.5 * 3.5 - steep;
    let exact = 4.0 * (steep * 10f64.sqrt() + flat * 2f64.sqrt());
    for r in [&a, &b] {
        assert!(
            (r.roof_area() - exact).abs() < 1e-6,
            "{} vs {exact}",
            r.roof_area()
        );
        // The eave: the rectangle 3 × 7, and at each corner the steep
        // plane's eave falls 1 m along the gentle side's line over 1/3 m.
        let t: f64 = r
            .lines
            .iter()
            .filter(|l| l.code == "T")
            .map(|l| l.length)
            .sum();
        let want_t = 20.0 + 4.0 * ((1.0f64 / 9.0 + 1.0).sqrt() - 1.0 / 3.0);
        assert!((t - want_t).abs() < 1e-6, "T {t} vs {want_t}");
        assert!((r.tiers[0].bottom_perimeter - 20.0).abs() < 1e-6);
        // The lowest eave is the steep sides': 0.5 · 3 below the base.
        assert!((r.tiers[0].bottom_height - 8.5).abs() < 1e-9);
        // Each hip: up from the shaft's corner to the top, and down to
        // where it meets the gentle side's eave, (1 + 1/6, 3.5) at 9.5 m.
        let hip = 19f64.sqrt() + (1.0f64 / 36.0 + 0.25 + 0.25).sqrt();
        let g: Vec<f64> = r
            .lines
            .iter()
            .filter(|l| l.code == "G")
            .map(|l| l.length)
            .collect();
        assert_eq!(g.len(), 4);
        assert!(g.iter().all(|l| (l - hip).abs() < 1e-6), "{g:?} vs {hip}");
    }
    assert!((a.roof_area() - b.roof_area()).abs() < 1e-9);
}

/// Audit r3 MATH-001 "also seen": rounded corners are pushed out by the
/// overhang (radius + overhang), not scaled. Closed form of the band: the
/// straight sides' strips and, at each corner, the surface swept by the
/// normal of the shaft's outline at the slope of the roof over it.
#[test]
fn rounded_corners_of_a_tower_are_pushed_out_by_the_overhang() {
    let (w, r0, o, rise) = (4.0, 0.5, 0.5, 3.0);
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), w, 10.0, rise);
    t.corner_radius = r0;
    let bare = t.calculate().unwrap();
    t.overhang = o;
    let with = t.calculate().unwrap();
    // The eave outline: four straight sides of 3 m and a circle of 1 m.
    let plan = 4.0 * (w - 2.0 * r0) + 2.0 * PI * (r0 + o);
    assert!(
        (with.tiers[0].bottom_perimeter - plan).abs() < 1e-3,
        "{} vs {plan}",
        with.tiers[0].bottom_perimeter
    );
    // Slope at the shaft over a point whose tangent lies `d` from the axis:
    // g · (w/2) / d with g = rise / (w/2).
    let gh = rise;
    let straight = 4.0 * (w - 2.0 * r0) * o * (1.0 + (gh / (w / 2.0)).powi(2)).sqrt();
    let c = w / 2.0 - r0;
    let (n, m) = (4000, 200);
    let mut corner = 0.0;
    let mut eave_corner = 0.0;
    for i in 0..n {
        let phi = (i as f64 + 0.5) / n as f64 * PI / 2.0;
        let d = c * (phi.cos() + phi.sin()) + r0;
        let s = gh / d;
        let ds = -gh * c * (phi.cos() - phi.sin()) / (d * d) / r0; // per m of arc
        let dsig = r0 * PI / 2.0 / n as f64;
        let kappa = 1.0 / r0;
        for j in 0..m {
            let tt = (j as f64 + 0.5) / m as f64 * o;
            let f = ((tt * ds).powi(2) + (1.0 + tt * kappa).powi(2) * (1.0 + s * s)).sqrt();
            corner += f * dsig * o / m as f64;
        }
        eave_corner += ((1.0 + o * kappa).powi(2) + (o * ds).powi(2)).sqrt() * dsig;
    }
    let band = straight + 4.0 * corner;
    let got = with.roof_area() - bare.roof_area();
    assert!((got - band).abs() < 2e-3, "{got} vs {band}");
    let t_len: f64 = with
        .lines
        .iter()
        .filter(|l| l.code == "T")
        .map(|l| l.length)
        .sum();
    let want = 4.0 * (w - 2.0 * r0) + 4.0 * eave_corner;
    assert!((t_len - want).abs() < 2e-3, "T {t_len} vs {want}");
}

/// The slope (tan of the pitch) of a curved tier from (h0, z0) to (h1, z1)
/// at its start, from the circle through it: the tangent is square to the
/// radius.
fn tangent_slope(h0: f64, z0: f64, h1: f64, z1: f64, bulge: f64) -> f64 {
    let (dh, dz) = (h1 - h0, z1 - z0);
    let l = dh.hypot(dz);
    let (nh, nz) = (dz / l, -dh / l);
    let r = (l * l / 4.0 + bulge * bulge) / (2.0 * bulge.abs());
    let apex = ((h0 + h1) / 2.0 + nh * bulge, (z0 + z1) / 2.0 + nz * bulge);
    let c = (
        apex.0 - nh * r * bulge.signum(),
        apex.1 - nz * r * bulge.signum(),
    );
    // Radius (h0 - c.0, z0 - c.1); the tangent is (-(z0 - c.1), h0 - c.0) or
    // its opposite: the slope is the ratio.
    ((h0 - c.0) / (z0 - c.1)).abs()
}

/// M210 / M105 on a rectangle: with an overhang the pitch of both pairs of
/// sides stays the tier's own.
#[test]
fn r08_a_rectangular_tower_with_an_overhang_keeps_both_pitches() {
    let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 6.0, 10.0, 3.0);
    t.shape = TowerShape::Rectangle;
    t.depth = Some(4.0);
    let flush = t.calculate().unwrap();
    t.overhang = 0.5;
    assert!(codes(&t).is_empty(), "{:?}", t.problems());
    let r = t.calculate().unwrap();
    let (a, b) = (&flush.tiers[0], &r.tiers[0]);
    assert!(
        (a.pitch_deg - b.pitch_deg).abs() < 1e-9,
        "{} vs {}",
        a.pitch_deg,
        b.pitch_deg
    );
    let (da, db) = (a.depth_sides.unwrap(), b.depth_sides.unwrap());
    assert!(
        (da.pitch_deg - db.pitch_deg).abs() < 1e-9,
        "{} vs {}",
        da.pitch_deg,
        db.pitch_deg
    );
    // How far the eave runs out on the depth sides is MATH-001's question
    // (round 3): today the plan is scaled, 0.5 m on the width sides is
    // 0.333 m on the depth sides. Pin the figure here once it is decided.
    assert!(r.roof_area() > flush.roof_area() + 1.0);
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;
    use crate::support::tower::preset_tier::tier;

    /// M204: an overhang under a first tier that leans outward is refused
    /// (its line carried on would rise, not fall).
    #[test]
    fn r13_an_overhang_under_a_tier_leaning_out_is_refused() {
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 3.0);
        t.tiers = vec![tier(1.0, 5.0, 0.0), tier(3.0, 0.0, 0.0)];
        assert!(codes(&t).is_empty());
        t.overhang = 0.3;
        assert_eq!(codes(&t), ["tower_overhang"]);
        assert!(t.calculate().is_none());
    }
}

/// Cases written with `support::tower::material_tier`: tiers that take
/// their material.
mod with_material_tiers {
    use super::*;
    use crate::support::tower::material_tier::tier;

    /// The dome of the tests below: a round tower 4 m across, base 10 m, one
    /// tier of `rise` to a point curved outward by `bulge`.
    fn dome(rise: f64, bulge: f64, overhang: f64) -> Tower {
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, rise);
        t.shape = TowerShape::Circle;
        t.tiers = vec![tier(rise, 0.0, bulge, 2)];
        t.overhang = overhang;
        t
    }

    /// Audit r3 MATH-003: the overhang of a curved first tier runs on along the
    /// tier's tangent at the shaft: the band is a frustum of the tangent's
    /// slope from radius 2 to 2 + overhang.
    #[test]
    fn a_curved_first_tier_carries_its_tangent_on_to_the_eave() {
        for (rise, bulge, o) in [(1.5, 0.3, 0.3), (1.5, -0.3, 0.5), (3.0, 0.2, 0.4)] {
            let bare = dome(rise, bulge, 0.0).calculate().unwrap();
            let t = dome(rise, bulge, o);
            assert!(t.problems().is_empty(), "{:?}", t.problems());
            let with = t.calculate().unwrap();
            let g = tangent_slope(2.0, 10.0, 0.0, 10.0 + rise, bulge);
            let band = PI * (2.0 + 2.0 + o) * o * (1.0 + g * g).sqrt();
            let got = with.roof_area() - bare.roof_area();
            assert!(
                (got - band).abs() < 2e-3,
                "rise {rise} bulge {bulge}: {got} vs {band}"
            );
            assert!(
                (with.tiers[0].bottom_height - (10.0 - o * g)).abs() < 1e-3,
                "{} vs {}",
                with.tiers[0].bottom_height,
                10.0 - o * g
            );
            // The tier's pitch is its own chord's, with or without overhang
            // (what a typed pitch sets).
            assert!((with.tiers[0].pitch_deg - bare.tiers[0].pitch_deg).abs() < 1e-9);
        }
    }

    /// Audit r3 MATH-002: an overhang under a first tier that starts steeper
    /// than 75° at the shaft would hang a skirt metres down: refused with
    /// `tower_overhang` and the pitch named; the same tower without the
    /// overhang, and one starting at 75° or less, calculate.
    #[test]
    fn an_overhang_under_a_steep_first_tier_is_refused_with_its_pitch() {
        // Dome of rise 1.9 and bulge 0.5: 83.4° at the shaft (the audit's
        // case: its eave 2.6 m below the base, the area doubled).
        let g = tangent_slope(2.0, 10.0, 0.0, 11.9, 0.5);
        assert!(g.atan().to_degrees() > 75.0);
        let steep = dome(1.9, 0.5, 0.3);
        assert_eq!(codes(&steep), ["tower_overhang"]);
        let msg = &steep.problems()[0].1;
        assert!(msg.contains("75"), "{msg}");
        assert!(
            msg.contains(&format!("{:.1}°", g.atan().to_degrees())),
            "{msg}"
        );
        assert!(steep.calculate().is_none());
        assert!(codes(&dome(1.9, 0.5, 0.0)).is_empty());
        // A straight spire of 84°, and a rectangle whose short sides are
        // steeper than 75° though its long ones are not.
        let mut spire = Tower::pyramid(Point2::new(0.0, 0.0), 2.0, 10.0, 10.0);
        spire.overhang = 0.2;
        assert_eq!(codes(&spire), ["tower_overhang"]);
        assert_eq!(codes(&rect_tower(2.0, 6.0, 4.0, 0.3)), ["tower_overhang"]);
        assert!(codes(&rect_tower(2.0, 6.0, 3.0, 0.3)).is_empty());
        // 74° calculates.
        let mut ok = Tower::pyramid(Point2::new(0.0, 0.0), 2.0, 10.0, 74f64.to_radians().tan());
        ok.overhang = 0.3;
        assert!(codes(&ok).is_empty(), "{:?}", ok.problems());
        // The eave under the ground names its height.
        let mut low = Tower::pyramid(Point2::new(0.0, 0.0), 2.0, 0.5, 2.0);
        low.overhang = 0.5;
        let p = low.problems();
        assert_eq!(p[0].0, "tower_overhang");
        assert!(p[0].1.contains("below the ground"), "{}", p[0].1);
    }
}
