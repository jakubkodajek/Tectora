//! The tower's own roof area: the turret's surface against a triangulation
//! of the rings it draws, a cone, a flat top, a ledge, a bell by Pappus, and
//! figures that do not depend on how finely the job is drawn.

use crate::support::tower::*;
use tectora_core::geom::Point2;
use tectora_core::report::calc;
use tectora_core::tower::{TierKind, Tower, TowerShape};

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

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;
    use crate::support::tower::preset_tier::tier;

    /// M214: a job of many towers is drawn coarser, with the same figures.
    #[test]
    fn r09_the_figures_do_not_depend_on_how_finely_the_job_is_drawn() {
        let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 2.0, 15.0, 1.0);
        t.shape = TowerShape::Circle;
        t.tiers = vec![tier(1.0, 3.0, 0.3), tier(2.0, 0.0, -0.2)];
        let alone = t.calculate().unwrap();
        let mut p = host();
        for k in 0..50 {
            let mut c = t.clone();
            c.center.x = 100.0 + 5.0 * k as f64;
            p.towers.push(c);
        }
        assert_ne!(
            tectora_core::tower::job_detail(&p),
            tectora_core::tower::Detail::FULL,
            "pick a job that is drawn coarser"
        );
        let rs = tectora_core::tower::results(&p);
        let r = rs[0].as_ref().unwrap();
        assert!(
            (r.roof_area() - alone.roof_area()).abs() < 1e-9,
            "{} vs {}",
            r.roof_area(),
            alone.roof_area()
        );
        for (a, b) in r.lines.iter().zip(&alone.lines) {
            assert_eq!(a.code, b.code);
            assert!(
                (a.length - b.length).abs() < 1e-9,
                "{}: {} vs {}",
                a.code,
                a.length,
                b.length
            );
        }
        assert!(r.lines[0].points.len() < alone.lines[0].points.len());
    }
}

/// Cases written with `support::tower::material_tier`: tiers that take
/// their material.
mod with_material_tiers {
    use super::*;
    use crate::support::tower::material_tier::tier;

    #[test]
    fn p01_a_flat_topped_tower_has_its_top_in_every_total() {
        // Square 4 -> 2 over 1 m beside the roofs: 12*sqrt2 + cap 4.
        let mut p = host();
        let mut t = Tower::pyramid(Point2::new(60.0, 6.0), 4.0, 5.0, 1.0);
        t.tiers = vec![tier(1.0, 2.0, 0.0, 2)];
        p.towers.push(t);
        let alone = calc(&host());
        let with = calc(&p);
        let expect = 12.0 * 2f64.sqrt() + 4.0;
        assert!(
            (roof(&with) - roof(&alone) - expect).abs() < 1e-6,
            "calc totals {}",
            roof(&with) - roof(&alone)
        );
        let geos = tectora_core::openings::generate_project(&p);
        let q = tectora_core::quantities::roof_totals_of(&geos, &p);
        assert!(
            (q.roof_area - roof(&with)).abs() < 1e-6,
            "roof_totals_of {}",
            q.roof_area
        );
        let by_pitch: f64 = tectora_core::quantities::area_by_pitch_in(&geos, &p)
            .iter()
            .map(|x| x.1)
            .sum();
        assert!(
            (by_pitch - roof(&with)).abs() < 0.02,
            "area_by_pitch {by_pitch} vs {}",
            roof(&with)
        );
        let b = tectora_core::breakdown::breakdown(&p);
        let mats: f64 = b
            .materials
            .iter()
            .flat_map(|m| m.items.iter().map(|i| i.area))
            .sum();
        assert!(
            (mats - roof(&with)).abs() < 1e-6,
            "breakdown materials {mats}"
        );
        use tectora_core::export::{ListOptions, list_summary};
        let s = list_summary(&p, &ListOptions::new("t", "28.11.2026 10:00"));
        let net: f64 = s.faces.iter().map(|f| f.area - f.deducted).sum();
        assert!((net - roof(&with)).abs() < 0.01, "list {net}");
        // K: the flat top's edge 8 m; no pult.
        assert!(
            (f(&with["totals"]["knick_length"]) - f(&alone["totals"]["knick_length"]) - 8.0).abs()
                < 1e-9
        );
    }

    #[test]
    fn p17_a_ledge_is_an_annulus_and_a_cornice_leans_over_ninety_degrees() {
        // Circle r 2 -> r 1 on a flat ledge (rise 0): pi (4 - 1); then a cone.
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 10.0, 1.0);
        t.shape = TowerShape::Circle;
        t.tiers = vec![
            tier(0.0, 2.0, 0.0, 2),
            tier(0.5, 3.0, 0.0, 2),
            tier(2.0, 0.0, 0.0, 2),
        ];
        let r = t.calculate().unwrap();
        assert!(
            (r.tiers[0].area - 3.0 * PI).abs() < 1e-3 * 3.0 * PI,
            "{}",
            r.tiers[0].area
        );
        assert_eq!(r.tiers[0].pitch_deg, 0.0);
        // The cornice widens by 0.5 over 0.5: 135 degrees.
        assert!(
            (r.tiers[1].pitch_deg - 135.0).abs() < 1e-9,
            "{}",
            r.tiers[1].pitch_deg
        );
    }

    #[test]
    fn p19_a_bell_follows_pappus() {
        // A concave quarter circle of radius 1 centred at (h, z) = (2, 0)...
        // profile from (1, 0) up to (2, 1) would widen; take the mirrored bell:
        // from (2, 0) to (1, 1), centre (2, 1), radius 1 (concave, toward the
        // axis). Pappus: A = 2 pi * (centroid radius) * arc length, centroid
        // of a quarter arc 2R/pi from the centre along each axis:
        // radius = 2 - 2/pi, length = pi/2.
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 4.0, 0.0, 1.0);
        t.shape = TowerShape::Circle;
        let sag = 1.0 - (PI / 4.0).cos();
        t.tiers = vec![tier(1.0, 2.0, -sag, 2)];
        let r = t.calculate().unwrap();
        let exact = 2.0 * PI * (2.0 - 2.0 / PI) * (PI / 2.0);
        assert!(
            (r.tiers[0].area - exact).abs() < 1e-4 * exact,
            "{} vs {exact}",
            r.tiers[0].area
        );
    }
}
