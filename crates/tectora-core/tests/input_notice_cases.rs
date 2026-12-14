//! The notes on a building's input that round 24 added (`break_on_gable`,
//! `no_eave_wall`, `manual_face_too_few_corners`): they never refuse a
//! roof in `check::sound`, a clockwise building names its walls in order,
//! and a break on a gable counts as a roof plane (audit r25 TEST-2406,
//! mutants W5a, W5c, W6 and W7 survived every suite). W5b (`sound`
//! refusing on `no_eave_wall`) has no input to guard: `sound` checks each
//! face's pitch against its wall, so a part without an eave wall, a
//! half-hip or a break never has a sound roof to refuse.

use tectora_core::check::{Fit, WarningKind, sound};
use tectora_core::geom::Point2;
use tectora_core::model::{ManualFace, PitchBreak};
use tectora_core::openings::generate_project;
use tectora_core::{EdgeDef, Project, RoofPart};

fn edge(x: f64, y: f64, pitch: f64, eave: f64, overhang: f64) -> EdgeDef {
    serde_json::from_value(serde_json::json!({
        "start": { "x": x, "y": y }, "pitch_deg": pitch,
        "eave_height": eave, "overhang": overhang,
    }))
    .unwrap()
}

/// A 12 × 8 m gable roof, 40°, eave 3 m, no overhang.
fn plain_gable() -> Project {
    let mut p = Project::new("gable");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges: vec![
            edge(0.0, 0.0, 40.0, 3.0, 0.0),
            edge(12.0, 0.0, 90.0, 3.0, 0.0),
            edge(12.0, 8.0, 40.0, 3.0, 0.0),
            edge(0.0, 8.0, 90.0, 3.0, 0.0),
        ],
    });
    p
}

fn a_break() -> Vec<PitchBreak> {
    vec![PitchBreak {
        height: 4.5,
        pitch_deg: 20.0,
    }]
}

fn warned(p: &Project, kind: WarningKind) -> Vec<Vec<usize>> {
    generate_project(p)
        .iter()
        .flat_map(|g| g.warnings.iter())
        .filter(|w| w.kind == kind)
        .map(|w| w.edges.clone())
        .collect()
}

/// W5a and W5c: a sound roof that carries a `break_on_gable` or a
/// `manual_face_too_few_corners` note is still sound; the note is about
/// the input, not the roof's geometry, so the fallback's roof would
/// otherwise be thrown away.
#[test]
fn the_input_notes_never_make_a_roof_unsound() {
    let mut with_break = plain_gable();
    with_break.parts[0].edges[1].breaks = a_break();
    let geo = &generate_project(&with_break)[0];
    assert!(
        geo.warnings
            .iter()
            .any(|w| w.kind == WarningKind::BreakOnGable),
        "{:?}",
        geo.warnings
    );
    sound(&with_break.parts[0], geo, Fit::STANDARD).expect("a break on a gable keeps the roof");

    let mut with_face = plain_gable();
    with_face.manual_faces.push(ManualFace {
        points: vec![Point2::new(20.0, 0.0), Point2::new(24.0, 0.0)],
        pitch_deg: 30.0,
        label: String::new(),
    });
    let geo = &generate_project(&with_face)[0];
    assert!(
        geo.warnings
            .iter()
            .any(|w| w.kind == WarningKind::ManualFaceTooFewCorners),
        "{:?}",
        geo.warnings
    );
    sound(&with_face.parts[0], geo, Fit::STANDARD)
        .expect("a two-corner face elsewhere keeps the roof");
}

/// W6: a building drawn clockwise with a break on both gables names the
/// two walls by the user's numbers, in order.
#[test]
fn a_clockwise_building_names_both_gables_with_a_break_in_order() {
    let mut cw = plain_gable();
    cw.parts[0].edges = vec![
        edge(0.0, 0.0, 90.0, 3.0, 0.0),
        edge(0.0, 8.0, 40.0, 3.0, 0.0),
        edge(12.0, 8.0, 90.0, 3.0, 0.0),
        edge(12.0, 0.0, 40.0, 3.0, 0.0),
    ];
    cw.parts[0].edges[0].breaks = a_break();
    cw.parts[0].edges[2].breaks = a_break();
    assert_eq!(warned(&cw, WarningKind::BreakOnGable), [vec![0, 2]]);
}

/// W7: a building of gables only, one of them with a stored break, has a
/// roof plane (the break is taken as a half-hip), so it is not said to
/// have no eave wall.
#[test]
fn a_gable_with_a_break_counts_as_a_roof_plane() {
    let mut p = plain_gable();
    for e in &mut p.parts[0].edges {
        e.pitch_deg = 90.0;
    }
    assert!(!warned(&p, WarningKind::NoEaveWall).is_empty());
    p.parts[0].edges[1].breaks = a_break();
    assert!(
        warned(&p, WarningKind::NoEaveWall).is_empty(),
        "{:?}",
        warned(&p, WarningKind::NoEaveWall)
    );
}

// ------------------------------------------------ HUNT-002 (audit r1)

fn audit_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn area(geos: &[tectora_core::roof::RoofGeometry]) -> f64 {
    geos.iter()
        .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
        .sum()
}

fn ridge_notices(p: &Project, geos: &[tectora_core::roof::RoofGeometry]) -> Vec<(usize, f64)> {
    tectora_core::notices::input_notices(p, geos)
        .into_iter()
        .filter(|n| n.kind == "half_hip_above_ridge")
        .map(|n| (n.edge.unwrap(), n.value))
        .collect()
}

/// Audit 2026-12-13 HUNT-002 (plan addendum 2, A4): half-hips at or above
/// the ridge of the 20 x 10 m gable (40°, eave 3 m: ridge 7.195 m) distort
/// the roof, and the notice compared with the top of that distorted roof,
/// so it said nothing. The roof stays as calculated; the notice now
/// compares with the ridge of the roof without those half-hips.
#[test]
fn a_half_hip_at_or_above_the_ridge_of_a_distorted_roof_is_said() {
    for (name, want) in [
        ("h003_halfhip_above_ridge_oh0", Some(1210.124)),
        ("h003_halfhip_at_ridge_oh0", Some(1073.738)),
        ("h003_halfhip_above_ridge_oh05", None),
    ] {
        let p = audit_job(name);
        let geos = generate_project(&p);
        assert!(geos[0].error.is_none(), "{name}: {:?}", geos[0].error);
        if let Some(want) = want {
            assert!((area(&geos) - want).abs() < 0.01, "{name}: {}", area(&geos));
            let kinds: Vec<_> = geos[0].warnings.iter().map(|w| w.kind).collect();
            assert!(
                kinds.contains(&WarningKind::OutsideOutline),
                "{name}: {kinds:?}"
            );
            assert!(
                kinds.contains(&WarningKind::OverlappingFaces),
                "{name}: {kinds:?}"
            );
            let plain = geos[0].plain_ridge.expect(name);
            assert!((plain - 7.195).abs() < 0.005, "{name}: plain ridge {plain}");
        }
        let n = ridge_notices(&p, &geos);
        assert_eq!(n.iter().map(|n| n.0).collect::<Vec<_>>(), [1, 3], "{name}");
        if want.is_some() {
            for (_, v) in &n {
                assert!((v - 7.195).abs() < 0.005, "{name}: ridge {v}");
            }
        }
    }
}

#[test]
fn a_half_hip_below_the_ridge_is_not_said() {
    let mut p = audit_job("h003_halfhip_above_ridge_oh0");
    for i in [1, 3] {
        p.parts[0].edges[i].half_hip.as_mut().unwrap().height = 7.195 - 0.5;
    }
    let geos = generate_project(&p);
    assert!(geos[0].error.is_none());
    assert_eq!(geos[0].plain_ridge, None);
    assert_eq!(ridge_notices(&p, &geos), []);
}

#[test]
fn a_sound_roof_with_breaks_makes_no_level_run() {
    // A mansard (break at 4.5 m, 60° then 30°) and the half-hip example.
    let mut mansard = Project::new("mansard");
    let mut edges = vec![
        edge(0.0, 0.0, 60.0, 3.0, 0.5),
        edge(12.0, 0.0, 60.0, 3.0, 0.5),
        edge(12.0, 8.0, 60.0, 3.0, 0.5),
        edge(0.0, 8.0, 60.0, 3.0, 0.5),
    ];
    for e in &mut edges {
        e.breaks = vec![PitchBreak {
            height: 4.5,
            pitch_deg: 30.0,
        }];
    }
    mansard.parts.push(RoofPart::new("M", edges));
    let half_hip = tectora_core::examples::find("half-hip").unwrap().project();
    for p in [mansard, half_hip] {
        let before = tectora_core::calc::level_runs();
        let geos = generate_project(&p);
        assert_eq!(tectora_core::calc::level_runs(), before, "{}", p.name);
        assert!(geos.iter().all(|g| g.plain_ridge.is_none()), "{}", p.name);
    }
}
