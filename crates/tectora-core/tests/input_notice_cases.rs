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
