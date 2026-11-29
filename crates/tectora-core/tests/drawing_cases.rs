//! Roofs built from real technical drawings that a roofer could not finish
//! in Tectora, kept as a whole so the job keeps calculating.
//!
//! Vacková job (2026-11-29, drawings of a family house: roof framing plan,
//! roof plan, sections A-A and B-B): a 40° house with a lower east wing set
//! 0.89 m north at the house's gable, four 20° shed dormers (one with its
//! cheek on the wing's wall) and a 26° lean-to garage against the north
//! wall. Two things stopped it: the dormers beside the wing were refused
//! (`edit::probe` read the roof 132 km high on the house's north face) and
//! the garage drawn at the default height with its eave wall lowered left
//! its gables above the eave, where the core leaves the faces open.

use tectora_core::check::WarningKind;
use tectora_core::edit::dormers::{self, DormerKind};
use tectora_core::edit::plain_edge;
use tectora_core::geom::Point2;
use tectora_core::openings::generate_project;
use tectora_core::roof::RoofGeometry;
use tectora_core::{Chimney, Project, RoofPart, RoofWindow};

fn edge(x: f64, y: f64, pitch: f64, eave: f64, overhang: f64) -> tectora_core::EdgeDef {
    plain_edge(Point2::new(x, y), pitch, eave, overhang)
}

/// The house and its east wing, as two buildings.
fn house_and_wing() -> Project {
    let mut p = Project::new("Vackova");
    p.parts.push(RoofPart::new(
        "House",
        vec![
            edge(0.0, 0.0, 40.0, 3.41, 0.75),
            edge(11.0, 0.0, 90.0, 3.41, 0.0),
            edge(11.0, 10.5, 40.0, 3.41, 0.75),
            edge(0.0, 10.5, 90.0, 3.41, 0.5),
        ],
    ));
    p.parts.push(RoofPart::new(
        "Wing",
        vec![
            edge(11.0, 0.89, 40.0, 2.66, 0.75),
            edge(15.5, 0.89, 90.0, 2.66, 0.5),
            edge(15.5, 11.39, 40.0, 2.66, 0.75),
            edge(11.0, 11.39, 90.0, 2.66, 0.0),
        ],
    ));
    p
}

/// The 26° lean-to garage on the house's north wall, its gables at
/// `gable_eave` (the eave wall at 2.52 m).
fn garage(gable_eave: f64) -> RoofPart {
    RoofPart::new(
        "Garage",
        vec![
            edge(0.0, 10.5, 90.0, gable_eave, 0.0),
            edge(8.3, 10.5, 90.0, gable_eave, 0.25),
            edge(8.3, 13.83, 26.0, 2.52, 0.42),
            edge(0.0, 13.83, 90.0, gable_eave, 0.5),
        ],
    )
}

fn only_garage(gable_eave: f64) -> Project {
    let mut p = Project::new("Garage");
    p.parts.push(garage(gable_eave));
    p
}

fn area(g: &RoofGeometry) -> f64 {
    g.faces.iter().map(|f| f.area).sum()
}

fn kinds(g: &RoofGeometry) -> Vec<WarningKind> {
    g.warnings.iter().map(|w| w.kind).collect()
}

fn assert_near(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() < tol, "{what}: {a} vs {b}");
}

#[test]
fn a_lean_to_with_its_gables_above_the_eave_is_calculated_at_the_eave() {
    let want = generate_project(&only_garage(2.52));
    assert!(want[0].error.is_none());
    assert!(kinds(&want[0]).is_empty(), "{:?}", kinds(&want[0]));
    for gable_eave in [2.6, 3.0, 5.0] {
        let got = generate_project(&only_garage(gable_eave));
        assert!(got[0].error.is_none(), "{gable_eave}: {:?}", got[0].error);
        assert_near(
            area(&got[0]),
            area(&want[0]),
            1e-6,
            &format!("{gable_eave}"),
        );
        let w = got[0]
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::GablesLowered)
            .unwrap_or_else(|| panic!("{gable_eave}: {:?}", kinds(&got[0])));
        assert_eq!(w.edges, [0, 1, 3]);
        assert_near(w.value, 2.52, 1e-9, "eave");
        assert!(w.kind.is_notice());
    }
}

#[test]
fn a_lean_to_with_high_gables_against_the_house_calculates_joined() {
    let joined = |gable_eave: f64| {
        let mut p = house_and_wing();
        p.parts.push(garage(gable_eave));
        generate_project(&p)
    };
    let want = joined(2.52);
    let got = joined(3.0);
    for (k, (a, b)) in want.iter().zip(&got).enumerate() {
        assert!(b.error.is_none(), "part {k}: {:?}", b.error);
        assert_near(area(b), area(a), 1e-6, &format!("part {k}"));
    }
    assert!(kinds(&got[2]).contains(&WarningKind::GablesLowered));
    assert!(!kinds(&got[0]).contains(&WarningKind::GablesLowered));
    assert!(!kinds(&got[1]).contains(&WarningKind::GablesLowered));
}

/// A building whose roof closes keeps its gables as drawn, however high
/// (a gable wall standing above a lower roof is a real wall, DACAD case
/// KRUPA006).
#[test]
fn a_roof_that_closes_keeps_its_high_gables() {
    let mut p = Project::new("Gable");
    p.parts.push(RoofPart::new(
        "A",
        vec![
            edge(0.0, 0.0, 40.0, 3.0, 0.5),
            edge(10.0, 0.0, 90.0, 6.0, 0.5),
            edge(10.0, 8.0, 40.0, 5.0, 0.5),
            edge(0.0, 8.0, 90.0, 6.0, 0.5),
        ],
    ));
    let g = generate_project(&p);
    assert!(g[0].error.is_none());
    assert!(!kinds(&g[0]).contains(&WarningKind::GablesLowered));
}

/// The whole roof from the drawings: house, wing, garage drawn at the
/// default 3 m and lowered at its eave, four shed dormers, the chimney and
/// two roof windows.
#[test]
fn the_vackova_roof_calculates_with_every_object() {
    let mut p = house_and_wing();
    let geos = dormers::host_roof(&p);
    for (x, y, angle) in [
        (2.25, 0.0, 0.0),
        (7.5, 0.0, 0.0),
        (5.75, 10.5, std::f64::consts::PI),
        (11.0, 10.5, std::f64::consts::PI),
    ] {
        let mut d = dormers::default_params(DormerKind::Shed, Point2::new(x, y), angle, 5.71);
        d.width = 3.5;
        d.front_pitch_deg = 20.0;
        d.overhang = 0.45;
        let host = dormers::host_slope_in(&geos, &d).expect("on the roof");
        assert!(dormers::check_params(&d, Some(host)).is_ok(), "{x} {y}");
        p.dormers.push(dormers::build_dormer(&d));
    }
    p.parts.push(garage(3.0));
    p.chimneys.push(Chimney {
        corners: vec![
            Point2::new(4.86, 5.17),
            Point2::new(5.31, 5.17),
            Point2::new(5.31, 5.77),
            Point2::new(4.86, 5.77),
        ],
        height: 9.24,
    });
    for (x, y) in [(7.0, 10.0), (6.23, 0.5)] {
        p.windows.push(RoofWindow {
            x,
            y,
            width: 0.74,
            height: 1.18,
        });
    }
    let g = generate_project(&p);
    for (k, geo) in g.iter().enumerate() {
        assert!(geo.error.is_none(), "part {k}: {:?}", geo.error);
        assert!(!geo.faces.is_empty(), "part {k}");
    }
    let total: f64 = g.iter().map(area).sum();
    // 279.2 m² with the objects when the drawings were read (MCP calc,
    // 2026-11-29); the four dormers' 20° roofs are about 64 m² of it.
    assert!((270.0..290.0).contains(&total), "{total}");
    assert!(
        g.iter()
            .flat_map(|geo| &geo.warnings)
            .all(|w| w.kind != WarningKind::DormerOffRoof),
        "a dormer left out"
    );
}

/// An L house (gables at both wing ends) with a shed dormer set on the
/// inner corner, facing over the valley into the other wing.
fn l_house_with_dormers(starts: &[(f64, f64, f64)]) -> Project {
    let gable = |x: f64, y: f64| edge(x, y, 90.0, 3.2, 0.5);
    let eave = |x: f64, y: f64| edge(x, y, 40.0, 3.2, 0.5);
    let mut p = Project::new("L");
    p.parts.push(RoofPart::new(
        "L",
        vec![
            eave(0.0, 0.0),
            gable(16.0, 0.0),
            eave(16.0, 9.0),
            eave(9.0, 9.0),
            gable(9.0, 17.0),
            eave(0.0, 17.0),
        ],
    ));
    for &(x, y, angle) in starts {
        let mut d = dormers::default_params(DormerKind::Shed, Point2::new(x, y), angle, 3.2);
        d.width = 3.0;
        d.front_pitch_deg = 15.0;
        p.dormers.push(dormers::build_dormer(&d));
    }
    p
}

/// A dormer that stops the roof calculation on its own is left out with a
/// warning; the roof and the other dormers are calculated (catalogue of
/// invented drawings, 2026-11-29).
#[test]
fn a_dormer_that_stops_the_roof_is_left_out_with_a_warning() {
    let pi = std::f64::consts::PI;
    let good = (12.0, 9.0, pi);
    let bad = (9.5, 9.0, pi);
    let want = generate_project(&l_house_with_dormers(&[good]));
    assert!(want[0].error.is_none(), "{:?}", want[0].error);
    let got = generate_project(&l_house_with_dormers(&[bad, good]));
    assert!(got[0].error.is_none(), "{:?}", got[0].error);
    assert_near(area(&got[0]), area(&want[0]), 1e-6, "area");
    let w = got[0]
        .warnings
        .iter()
        .find(|w| w.kind == WarningKind::DormerNotCalculated)
        .unwrap_or_else(|| panic!("{:?}", kinds(&got[0])));
    assert_eq!(w.dormer, Some(0));
    assert!(!w.kind.is_notice());
}

/// A lean-to garage drawn with high gables and a dormer that stops the
/// roof on its own: both departures apply together (generated catalogue,
/// 2026-11-29).
#[test]
fn a_dormer_left_out_on_a_job_with_high_gables_still_calculates() {
    let pi = std::f64::consts::PI;
    let mut p = l_house_with_dormers(&[(9.5, 9.0, pi)]);
    p.parts.push(RoofPart::new(
        "Garage",
        vec![
            edge(6.0, 0.0, 90.0, 3.0, 0.0),
            edge(2.0, 0.0, 90.0, 3.0, 0.3),
            edge(2.0, -4.0, 12.0, 2.5, 0.4),
            edge(6.0, -4.0, 90.0, 3.0, 0.3),
        ],
    ));
    let g = generate_project(&p);
    for (k, geo) in g.iter().enumerate() {
        assert!(geo.error.is_none(), "part {k}: {:?}", geo.error);
    }
    let all: Vec<WarningKind> = g.iter().flat_map(kinds).collect();
    assert!(all.contains(&WarningKind::GablesLowered), "{all:?}");
    let left: Vec<Option<usize>> = (g.iter().flat_map(|geo| &geo.warnings))
        .filter(|w| w.kind == WarningKind::DormerNotCalculated)
        .map(|w| w.dormer)
        .collect();
    assert_eq!(left, [Some(0)]);
}

/// A clad gable keeps its height: the cladding is counted above it, so
/// lowering it would add area (verification of PR #62, D1).
#[test]
fn a_clad_gable_above_the_eave_is_not_lowered() {
    let mut p = only_garage(4.4);
    p.parts[0].edges[1].clad = true;
    let g = generate_project(&p);
    assert!(
        !kinds(&g[0]).contains(&WarningKind::GablesLowered),
        "{:?}",
        kinds(&g[0])
    );
}

/// A dormer left out of the result overlaps nothing (verification of
/// PR #62, D3).
#[test]
fn a_dormer_left_out_is_not_counted_as_overlapping() {
    let pi = std::f64::consts::PI;
    let g = generate_project(&l_house_with_dormers(&[(12.0, 9.0, pi), (9.5, 9.0, pi)]));
    let all: Vec<WarningKind> = g.iter().flat_map(kinds).collect();
    assert!(all.contains(&WarningKind::DormerNotCalculated), "{all:?}");
    assert!(!all.contains(&WarningKind::ObjectsOverlap), "{all:?}");
}
