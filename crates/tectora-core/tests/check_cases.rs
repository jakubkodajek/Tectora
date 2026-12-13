//! The plausibility checks (`tectora_core::check`) on roofs DACAD itself
//! calculates wrongly and on sound roofs.
//!
//! The faulty roofs in `tests/fixtures/check` were found by the property
//! tests and the census (`tests/invariants.rs`) and run in the DACAD core
//! emulator: DACAD's own result is byte-identical to the engine's, so the
//! engine keeps it and only warns (docs/core-verification.md, findings 1-3).

mod support;

use tectora_core::check::WarningKind;
use tectora_core::openings::generate_project;
use tectora_core::{EdgeDef, Project, RoofPart};

fn fixture(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/check")
        .join(format!("{name}.json"));
    // Through `from_json`, so the older files migrate as they do in the store.
    Project::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn kinds(p: &Project) -> Vec<WarningKind> {
    generate_project(p)
        .iter()
        .flat_map(|g| g.warnings.iter().map(|w| w.kind))
        .collect()
}

#[test]
fn hips_outside_the_building() {
    // 60.35 m2 of faces on a 35.2 m2 roof: hips run 3.7 m out of the walls.
    let geos = generate_project(&fixture("C1_hips_outside"));
    let w = &geos[0].warnings;
    assert_eq!(
        w.iter().map(|w| w.kind).collect::<Vec<_>>(),
        [WarningKind::OutsideOutline, WarningKind::OverlappingFaces]
    );
    assert!((w[0].value - 3.687).abs() < 1e-3, "{w:?}");
}

#[test]
fn reported_area_differs_from_the_faces() {
    // DACAD books one face 8 % too big; the roof is 1.2 % over its faces.
    let geos = generate_project(&fixture("C2_face_area_vs_polygon"));
    let w = &geos[0].warnings;
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].kind, WarningKind::AreaMismatch);
    assert!((w[0].value - 0.0121).abs() < 2e-4, "{w:?}");
}

#[test]
fn faces_passing_through_each_other() {
    assert_eq!(
        kinds(&fixture("C3_faces_overlap")),
        [WarningKind::OverlappingFaces]
    );
    // DACAD's mixed-overhang model folds two faces through each other; with
    // the walls moved out to where the overhangs end the roof is sound.
    assert_eq!(
        kinds(&fixture("C4_mixed_overhang_model")),
        [WarningKind::OverlappingFaces]
    );
    assert_eq!(kinds(&fixture("C4_mixed_overhang_model_walls_moved")), []);
}

#[test]
fn built_in_examples_are_sound() {
    for e in tectora_core::examples::EXAMPLES {
        assert_eq!(kinds(&e.project()), [], "example {}", e.id);
    }
}

fn edge(x: f64, y: f64, pitch: f64, eave: f64, overhang: f64) -> EdgeDef {
    serde_json::from_value(serde_json::json!({
        "start": { "x": x, "y": y }, "pitch_deg": pitch,
        "eave_height": eave, "overhang": overhang,
    }))
    .unwrap()
}

#[test]
fn stepped_overhang_is_sound() {
    // A long eave whose middle part reaches further out, entered as walls
    // in line with zero-length gable walls between them.
    let mut part = RoofPart {
        height: None,
        name: "A".into(),
        edges: vec![
            edge(0.0, 0.0, 30.0, 3.3, 0.5),
            edge(3.0, 0.0, 90.0, 0.0, 0.0),
            edge(3.0, 0.0, 30.0, 3.3 - 30f64.to_radians().tan(), 1.5),
            edge(9.0, 0.0, 90.0, 0.0, 0.0),
            edge(9.0, 0.0, 30.0, 3.3, 0.5),
            edge(12.0, 0.0, 90.0, 3.3, 0.5),
            edge(12.0, 8.0, 30.0, 3.3, 0.5),
            edge(0.0, 8.0, 90.0, 3.3, 0.5),
        ],
    };
    part.edges[1].direction_rad = Some(-std::f64::consts::FRAC_PI_2);
    part.edges[3].direction_rad = Some(std::f64::consts::FRAC_PI_2);
    let mut p = Project::new("step");
    p.parts.push(part);
    let geos = generate_project(&p);
    assert!(
        geos[0].error.is_none() && !geos[0].faces.is_empty(),
        "{:?}",
        geos[0].error
    );
    let miny = geos[0]
        .faces
        .iter()
        .flat_map(|f| &f.polygon)
        .map(|v| v[1])
        .fold(f64::MAX, f64::min);
    assert!(
        (miny + 1.5).abs() < 1e-3,
        "the middle eave reaches 1.5 m out: {miny}"
    );
    assert_eq!(kinds(&p), []);
}

#[test]
fn joined_roofs_may_run_on_to_the_other_building() {
    // A lower wing against a higher house: its roof runs on to the house
    // and under the house's overhang.
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64, eave: f64| RoofPart {
        height: None,
        name: "R".into(),
        edges: vec![
            edge(x0, y0, 40.0, eave, 0.5),
            edge(x1, y0, 40.0, eave, 0.5),
            edge(x1, y1, 40.0, eave, 0.5),
            edge(x0, y1, 40.0, eave, 0.5),
        ],
    };
    let mut p = Project::new("wing");
    p.parts.push(rect(0.0, 0.0, 10.0, 8.0, 5.0));
    p.parts.push(rect(10.0, 2.0, 16.0, 6.0, 3.0));
    let geos = generate_project(&p);
    assert!(
        geos.iter()
            .all(|g| g.error.is_none() && !g.faces.is_empty())
    );
    assert_eq!(kinds(&p), []);
}

#[test]
fn a_building_inside_another_is_reported_as_covered() {
    // A small building drawn inside a larger one keeps no roof face after
    // the join, which used to show the walls with no roof and no message.
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| RoofPart {
        height: None,
        name: "R".into(),
        edges: vec![
            edge(x0, y0, 40.0, 3.0, 0.5),
            edge(x1, y0, 40.0, 3.0, 0.5),
            edge(x1, y1, 40.0, 3.0, 0.5),
            edge(x0, y1, 40.0, 3.0, 0.5),
        ],
    };
    let mut p = Project::new("inside");
    p.parts.push(rect(0.0, 0.0, 12.0, 8.0));
    p.parts.push(rect(4.0, 2.0, 7.0, 5.0));
    let geos = generate_project(&p);
    assert!(
        geos[1].error.is_none() && geos[1].faces.is_empty(),
        "{:?}",
        geos[1].faces.len()
    );
    assert!(!geos[0].faces.is_empty());
    assert!(
        geos[0]
            .warnings
            .iter()
            .all(|w| w.kind != WarningKind::Covered)
    );
    assert_eq!(
        geos[1].warnings.iter().map(|w| w.kind).collect::<Vec<_>>(),
        [WarningKind::Covered]
    );
}

/// A 10 × 8 m hip roof whose front eave is entered as two walls in line,
/// the second with its own pitch and pitch break.
fn split_front(second_pitch: f64, second_eave: f64, break_on_second: bool) -> Project {
    let mut second = edge(5.0, 0.0, second_pitch, second_eave, 0.5);
    if break_on_second {
        second.breaks = vec![tectora_core::model::PitchBreak {
            height: 4.5,
            pitch_deg: 20.0,
        }];
    }
    let mut p = Project::new("split front");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges: vec![
            edge(0.0, 0.0, 40.0, 3.0, 0.5),
            second,
            edge(10.0, 0.0, 40.0, 3.0, 0.5),
            edge(10.0, 8.0, 40.0, 3.0, 0.5),
            edge(0.0, 8.0, 40.0, 3.0, 0.5),
        ],
    });
    p
}

#[test]
fn walls_in_line_with_the_same_eave_are_one_wall() {
    // The calculation joins walls in line with the same eave height and
    // overhang before it looks at their pitches (byte-identical with the
    // DACAD core emulator): the second wall's 25° and its pitch break are
    // not used, the whole front is 40°. The roof stays as calculated and
    // carries a warning naming both walls.
    for p in [split_front(25.0, 3.0, false), split_front(40.0, 3.0, true)] {
        let geos = generate_project(&p);
        let g = &geos[0];
        assert!(g.error.is_none());
        assert!(g.faces.iter().all(|f| f.pitch_deg == 40.0), "{:?}", g.faces);
        let w: Vec<_> = g
            .warnings
            .iter()
            .filter(|w| w.kind == WarningKind::MergedWalls)
            .collect();
        assert_eq!(w.len(), 1, "{:?}", g.warnings);
        assert_eq!(w[0].edges, [0, 1]);
    }
    // Same definitions: nothing is lost, no warning.
    assert_eq!(kinds(&split_front(40.0, 3.0, false)), []);
}

#[test]
fn merged_walls_name_the_edges_as_entered() {
    // The same roof entered clockwise: the warning names the edges in the
    // order the user entered them.
    let mut p = split_front(25.0, 3.0, false);
    let part = &mut p.parts[0];
    let n = part.edges.len();
    let starts: Vec<_> = part.edges.iter().map(|e| e.start).collect();
    let mut cw = Vec::new();
    for i in (0..n).rev() {
        let mut e = part.edges[i].clone();
        e.start = starts[(i + 1) % n];
        cw.push(e);
    }
    part.edges = cw;
    let geos = generate_project(&p);
    let w = &geos[0].warnings;
    assert_eq!(w.len(), 1, "{w:?}");
    // Entered clockwise, edge 4 is the 40° wall (5,0)-(0,0), which is
    // kept, and edge 3 the 25° wall (10,0)-(5,0), which loses its pitch.
    assert_eq!(w[0].edges, [4, 3]);
    let e = &p.parts[0].edges;
    assert_eq!(e[3].pitch_deg, 25.0);
    assert!(geos[0].faces.iter().all(|f| f.pitch_deg == 40.0));
    assert!(geos[0].faces.iter().any(|f| f.edge == 4));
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

#[test]
fn a_window_larger_than_its_face_is_reported() {
    // MATH-001: a 10 × 9 m window on a face of 12 × 5.22 m. DACAD's
    // booking (width × height) is kept, so the face goes negative and the
    // roof total drops; the roofer must be told.
    let mut p = plain_gable();
    p.windows.push(tectora_core::model::RoofWindow {
        x: 1.0,
        y: 0.0,
        width: 10.0,
        height: 9.0,
    });
    let geos = generate_project(&p);
    assert!(geos[0].faces.iter().any(|f| f.area < 0.0));
    let w: Vec<_> = geos[0]
        .warnings
        .iter()
        .filter(|w| w.kind == WarningKind::CutExceedsFace)
        .collect();
    assert_eq!(w.len(), 1, "{:?}", geos[0].warnings);
    assert_eq!(w[0].edges, [0]);
    let missing: f64 = geos[0].faces.iter().map(|f| (-f.area).max(0.0)).sum();
    assert!(
        (w[0].value - missing).abs() < 1e-9 && missing > 20.0,
        "{}",
        w[0].value
    );
}

#[test]
fn a_window_that_fits_its_face_is_no_warning() {
    let mut p = plain_gable();
    p.windows.push(tectora_core::model::RoofWindow {
        x: 2.0,
        y: 0.0,
        width: 1.2,
        height: 1.4,
    });
    assert_eq!(kinds(&p), []);
}

/// 8 × 2 hip roofs 10 × 8 m on a 9 × 7 m grid, each overlapping its
/// neighbours by 1 m.
fn rows_of_hip_roofs() -> Project {
    let mut p = Project::new("rows");
    for row in 0..2 {
        for col in 0..8 {
            let (x0, y0) = (col as f64 * 9.0, row as f64 * 7.0);
            p.parts.push(RoofPart {
                height: None,
                name: format!("R{row}{col}"),
                edges: vec![
                    edge(x0, y0, 35.0, 3.0, 0.5),
                    edge(x0 + 10.0, y0, 35.0, 3.0, 0.5),
                    edge(x0 + 10.0, y0 + 8.0, 35.0, 3.0, 0.5),
                    edge(x0, y0 + 8.0, 35.0, 3.0, 0.5),
                ],
            });
        }
    }
    p
}

/// MATH-102 (round 2): the product never books a joined face or building
/// below zero and never says `cut_exceeds_face` for a joined job without
/// windows; where the join booked one, the product keeps a pose that
/// books none or the area audit corrects it (`join_corrected`).
#[test]
fn joined_rows_have_no_face_below_zero_in_the_product() {
    let geos = generate_project(&rows_of_hip_roofs());
    for (i, g) in geos.iter().enumerate() {
        assert!(
            g.faces
                .iter()
                .all(|f| f.area >= -tectora_core::check::OVERCUT_TOL),
            "part {i}: a face below zero"
        );
        let area: f64 = g.faces.iter().map(|f| f.area).sum();
        assert!(area >= 0.0, "part {i}: {area}");
        assert!(
            !g.warnings
                .iter()
                .any(|w| w.kind == WarningKind::CutExceedsFace),
            "part {i}: {:?}",
            g.warnings
        );
    }
    // Where the join booked one at the drawn position
    // (`joined_rows_whose_cut_exceeds_a_face_are_reported`), the product
    // keeps a pose whose join books none (round 2 D2), else the area
    // audit's correction.
    let drawn = tectora_core::calc::generate_project_as_drawn(&rows_of_hip_roofs());
    assert!(
        drawn.iter().any(|g| g
            .faces
            .iter()
            .any(|f| f.area < -tectora_core::check::OVERCUT_TOL)
            || g.warnings
                .iter()
                .any(|w| w.kind == WarningKind::CutExceedsFace)),
        "the drawn position books no face below zero any more"
    );
}

#[test]
fn joined_rows_whose_cut_exceeds_a_face_are_reported() {
    // MATH-002: 8 × 2 hip roofs 10 × 8 m on a 9 × 7 m grid, each
    // overlapping its neighbours by 1 m. The join's cut grows along the
    // first row until a face's area is negative (as booked from the
    // Modellverschnitt; whether DACAD books the same needs a DACAD run).
    // The product's area audit corrects such faces (round 2 D3,
    // MATH-102), so the report is checked on the join's own result, as
    // drawn.
    let p = rows_of_hip_roofs();
    let negative = |g: &tectora_core::roof::RoofGeometry| {
        g.faces
            .iter()
            .any(|f| f.area < -tectora_core::check::OVERCUT_TOL)
    };
    let geos = tectora_core::calc::generate_project_as_drawn(&p);
    assert!(
        geos.iter().any(negative),
        "the case still has a negative face"
    );
    for (i, g) in geos.iter().enumerate() {
        let flagged = g
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::CutExceedsFace);
        assert_eq!(flagged, negative(g), "part {i}: {:?}", g.warnings);
    }
}

// ------------------------------------------------ error walls (2026-11-14)

/// A shallow wing between two gables whose plane lies 3 cm under the
/// house's: the calculation stops, Tectora has no sound roof for it.
fn shallow_wing_under_the_house_plane() -> Project {
    let tan25 = 25f64.to_radians().tan();
    let mut p = Project::new("shallow wing");
    p.parts.push(RoofPart::new(
        "A",
        vec![
            edge(5.0, 0.0, 25.0, 12.0 - tan25 * 0.3 - 0.03, 0.2),
            edge(10.0, 0.0, 90.0, 12.0, 0.0),
            edge(10.0, 0.6, 25.0, 12.0, 0.5),
            edge(15.0, 0.6, 90.0, 12.0, 0.0),
            edge(15.0, 5.6, 25.0, 12.0, 0.5),
            edge(0.0, 5.6, 90.0, 12.0, 0.0),
            edge(0.0, 0.6, 25.0, 12.0, 0.5),
            edge(5.0, 0.6, 90.0, 12.0, 0.0),
        ],
    ));
    p
}

/// The error of a building whose parallel planes never meet names the
/// outer and the inner wall, as the walls were entered: also for an
/// outline drawn clockwise (review TEST-006).
#[test]
fn a_failing_part_names_its_parallel_walls_also_drawn_clockwise() {
    let p = shallow_wing_under_the_house_plane();
    let geos = generate_project(&p);
    let e = geos[0].error.as_ref().expect("the calculation stops");
    assert_eq!(e.edges, [0, 2], "{e:?}");

    // The same building drawn the other way round: wall k is wall 7 - k.
    let mut cw = p.clone();
    let part = &mut cw.parts[0];
    let n = part.edges.len();
    let starts: Vec<_> = part.edges.iter().map(|e| e.start).collect();
    let defs = part.edges.clone();
    for k in 0..n {
        // Wall k of the clockwise outline runs from the end of wall
        // n-1-k back to its start.
        part.edges[k] = EdgeDef {
            start: starts[(n - k) % n],
            ..defs[n - 1 - k].clone()
        };
    }
    let geos = generate_project(&cw);
    let e = geos[0].error.as_ref().expect("the calculation stops");
    assert_eq!(e.edges, [7, 5], "{e:?}");
}

/// The walls are named only where parallel planes can be the cause
/// (review ARCH-006, ERR-006): not for a chimney that is not convex, and
/// not where the outer plane lies far below the inner one, where "raise
/// the eave a little" is no advice.
#[test]
fn error_walls_are_named_only_where_parallel_planes_can_be_the_cause() {
    let mut p = shallow_wing_under_the_house_plane();
    p.chimneys.push(tectora_core::Chimney {
        corners: [(2.0, 2.0), (3.0, 2.0), (2.5, 2.3), (3.0, 3.0), (2.0, 3.0)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        height: 14.0,
    });
    let geos = generate_project(&p);
    let e = geos[0].error.as_ref().expect("no roof");
    assert_eq!(e.kind, tectora_core::roof::CalcErrorKind::NonConvexOpening);
    assert!(e.edges.is_empty(), "{e:?}");

    // Two low wings between gables, their planes 0.9 m under the house's
    // (no single cut closes this roof, so the error stands).
    let mut comb = Project::new("comb");
    comb.parts.push(RoofPart::new(
        "A",
        vec![
            edge(2.5, 2.5, 90.0, 5.0, 0.5),
            edge(2.5, 0.0, 40.0, 2.0, 0.5),
            edge(7.5, 0.0, 90.0, 5.0, 0.5),
            edge(7.5, 2.5, 90.0, 5.0, 0.5),
            edge(12.5, 2.5, 90.0, 5.0, 0.5),
            edge(12.5, 0.0, 40.0, 2.0, 0.5),
            edge(17.5, 0.0, 90.0, 5.0, 0.5),
            edge(17.5, 2.5, 90.0, 5.0, 0.5),
            edge(20.0, 2.5, 90.0, 5.0, 0.5),
            edge(20.0, 7.5, 40.0, 5.0, 0.5),
            edge(0.0, 7.5, 90.0, 5.0, 0.5),
            edge(0.0, 2.5, 40.0, 5.0, 0.5),
        ],
    ));
    let geos = generate_project(&comb);
    let e = geos[0].error.as_ref().expect("no roof");
    assert!(e.edges.is_empty(), "{e:?}");
}

// Audit 2026-11-24 HUNT-1801 (owner decision 2): a hand-drawn face whose
// corners were given out of order (a bow tie) is refused when it is new and
// warned about when a file holds one; its area stays as counted.
mod manual_face_crossing {
    use tectora_core::check::WarningKind;
    use tectora_core::edit::check_manual_face;
    use tectora_core::geom::Point2;
    use tectora_core::model::ManualFace;
    use tectora_core::openings::generate_project;

    fn face(pts: &[(f64, f64)]) -> ManualFace {
        ManualFace {
            points: pts.iter().map(|&(x, y)| Point2::new(x, y)).collect(),
            pitch_deg: 30.0,
            label: String::new(),
        }
    }

    const BOW: [(f64, f64); 4] = [(1.0, 1.0), (6.0, 6.0), (6.0, 1.0), (1.0, 6.0)];
    const IN_ORDER: [(f64, f64); 4] = [(1.0, 1.0), (6.0, 1.0), (6.0, 6.0), (1.0, 6.0)];

    #[test]
    fn a_bow_tie_is_refused_and_the_same_corners_in_order_are_accepted() {
        assert!(face(&BOW).crosses());
        assert_eq!(
            check_manual_face(&face(&BOW)).unwrap_err().0,
            "face_crosses"
        );
        assert!(!face(&IN_ORDER).crosses());
        assert_eq!(check_manual_face(&face(&IN_ORDER)), Ok(()));
        // An uneven bow tie too.
        let uneven = face(&[(1.0, 1.0), (7.0, 6.0), (7.0, 1.0), (1.0, 2.0)]);
        assert_eq!(check_manual_face(&uneven).unwrap_err().0, "face_crosses");
    }

    #[test]
    fn a_face_touching_itself_at_a_corner_or_a_triangle_is_accepted() {
        // Two squares that share the corner (2, 2): no proper crossing.
        let eight = face(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 2.0),
            (4.0, 2.0),
            (4.0, 4.0),
            (2.0, 4.0),
            (2.0, 2.0),
            (0.0, 2.0),
        ]);
        assert!(!eight.crosses());
        assert_eq!(check_manual_face(&eight), Ok(()));
        assert_eq!(
            check_manual_face(&face(&[(0.0, 0.0), (3.0, 0.0), (0.0, 3.0)])),
            Ok(())
        );
    }

    /// Audit 2026-11-24 HUNT-1902: a face that touches itself (the bow
    /// tie's crossing point clicked as a corner, also 0.5 mm off), folds an
    /// edge back along another one, or lies on one line is refused like a
    /// crossing one, in the editor (`check_face`) and over MCP; a stored one
    /// is warned about. A double click (a repeated corner in a row) and two
    /// squares meeting corner to corner stay accepted.
    #[test]
    fn a_face_touching_or_folding_over_itself_is_refused_and_warned_about() {
        let touch_bowtie = [
            (0.0, 0.0),
            (2.0, 2.0),
            (4.0, 4.0),
            (4.0, 0.0),
            (2.0, 2.0),
            (0.0, 4.0),
        ];
        let near_bowtie = [
            (0.0, 0.0),
            (2.0, 2.0),
            (4.0, 4.0),
            (4.0, 0.0),
            (2.0005, 2.0),
            (0.0, 4.0),
        ];
        let fold = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 3.0),
            (2.0, 3.0),
            (2.0, 0.0),
            (0.0, 0.0),
            (0.0, 3.0),
        ];
        let collinear3 = [(0.0, 0.0), (2.0, 0.0), (4.0, 0.0005)];
        let spike = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 8.0),
            (0.0, 4.0),
        ];
        // Audit 2026-11-24 TEST-2006: a corner on the middle of another edge
        // (a T touch): the lobes count +2 and -4 m², the shoelace 2 m²
        // instead of 6. Only the on-edge pass of `folded_loop` sees it.
        let t_touch = [(0.0, 0.0), (2.0, 1.0), (6.0, 3.0), (4.0, 0.0), (0.0, 2.0)];
        let near_t_touch = [
            (0.0, 0.0),
            (2.0005, 1.0),
            (6.0, 3.0),
            (4.0, 0.0),
            (0.0, 2.0),
        ];
        for (name, pts) in [
            ("t_touch", &t_touch[..]),
            ("near_t_touch", &near_t_touch[..]),
            ("touch_bowtie", &touch_bowtie[..]),
            ("near_bowtie", &near_bowtie[..]),
            ("fold", &fold[..]),
            ("collinear3", &collinear3[..]),
            ("spike", &spike[..]),
            ("plain_bowtie", &BOW[..]),
        ] {
            let f = face(pts);
            assert!(f.crosses(), "{name}");
            assert_eq!(
                check_manual_face(&f).unwrap_err().0,
                "face_crosses",
                "{name}"
            );
        }
        for (name, pts) in [
            ("square", &IN_ORDER[..]),
            (
                "double click",
                &[(0.0, 0.0), (4.0, 0.0), (4.0, 0.0), (0.0, 4.0), (0.0, 4.0)][..],
            ),
            (
                "corner on the line",
                &[(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)][..],
            ),
            (
                "closing click",
                &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 0.0)][..],
            ),
        ] {
            let f = face(pts);
            assert!(!f.crosses(), "{name}");
            assert_eq!(check_manual_face(&f), Ok(()), "{name}");
        }
        // Stored in a file: warned about, the area counted as before.
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.manual_faces.push(face(&touch_bowtie));
        let warned = generate_project(&p)
            .iter()
            .flat_map(|g| g.warnings.iter())
            .any(|w| w.kind == WarningKind::ManualFaceCrosses && w.face == Some(0));
        assert!(warned);
        // The T touch stored beside the roof: warned about too (TEST-2006).
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.manual_faces
            .push(face(&t_touch.map(|(x, y)| (x + 20.0, y))));
        let warned = generate_project(&p)
            .iter()
            .flat_map(|g| g.warnings.iter())
            .any(|w| w.kind == WarningKind::ManualFaceCrosses && w.face == Some(0));
        assert!(warned);
    }

    /// Audit 2026-11-24 ERR-1901 (and TEST-1906 F03): a crossing face in a
    /// job without a building is warned about at job level in `calc`; with
    /// two buildings, on the one nearest to the face.
    #[test]
    fn a_crossing_face_without_a_building_is_warned_about_at_job_level() {
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.parts.clear();
        p.manual_faces.push(face(&IN_ORDER));
        p.manual_faces.push(face(&BOW));
        let geos = generate_project(&p);
        let job = tectora_core::check::job_warnings(&p, &geos);
        assert_eq!(job.len(), 1, "{job:?}");
        assert_eq!(
            (job[0].kind, job[0].face),
            (WarningKind::ManualFaceCrosses, Some(1))
        );
        let report = tectora_core::report::calc(&p);
        assert_eq!(
            report["warnings"][0]["kind"], "manual_face_crosses",
            "{report}"
        );
        assert_eq!(report["warnings"][0]["face"], 1);
        // In order: nothing.
        p.manual_faces.remove(1);
        assert!(tectora_core::report::calc(&p).get("warnings").is_none());

        // Two buildings, the face beside the second: on the second, none
        // at job level.
        let mut two = tectora_core::examples::find("gable").unwrap().project();
        let mut second = two.parts[0].clone();
        for e in &mut second.edges {
            e.start.x += 40.0;
        }
        two.parts.push(second);
        two.manual_faces
            .push(face(&[(41.0, 1.0), (46.0, 6.0), (46.0, 1.0), (41.0, 6.0)]));
        let geos = generate_project(&two);
        let on: Vec<usize> = geos
            .iter()
            .enumerate()
            .filter(|(_, g)| {
                g.warnings
                    .iter()
                    .any(|w| w.kind == WarningKind::ManualFaceCrosses)
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(on, vec![1]);
        assert!(tectora_core::check::job_warnings(&two, &geos).is_empty());
        assert!(tectora_core::report::calc(&two).get("warnings").is_none());
    }

    #[test]
    fn a_face_of_fewer_than_three_different_corners_or_a_bad_pitch_is_refused() {
        let flat = face(&[(1.0, 1.0), (1.0, 1.0), (5.0, 1.0), (5.0, 1.002)]);
        assert_eq!(check_manual_face(&flat).unwrap_err().0, "face_corners");
        let mut steep = face(&IN_ORDER);
        steep.pitch_deg = 95.0;
        assert_eq!(check_manual_face(&steep).unwrap_err().0, "pitch_range");
        let nan = face(&[(f64::NAN, 0.0), (1.0, 0.0), (0.0, 1.0)]);
        assert_eq!(check_manual_face(&nan).unwrap_err().0, "face_corners");
    }

    #[test]
    fn a_stored_bow_tie_keeps_its_area_and_is_warned_about_on_the_nearest_building() {
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.manual_faces.push(face(&IN_ORDER));
        p.manual_faces
            .push(face(&[(1.0, 1.0), (7.0, 6.0), (7.0, 1.0), (1.0, 2.0)]));
        let geos = generate_project(&p);
        let w: Vec<_> = geos
            .iter()
            .enumerate()
            .flat_map(|(i, g)| g.warnings.iter().map(move |w| (i, w)))
            .filter(|(_, w)| w.kind == WarningKind::ManualFaceCrosses)
            .collect();
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!((w[0].0, w[0].1.face, w[0].1.item), (0, Some(1), None));
        let json = serde_json::to_value(w[0].1).unwrap();
        assert_eq!(json["kind"], "manual_face_crosses");
        assert_eq!(json["face"], 1);
        // The area is counted as before (the shoelace of its lobes).
        let report = tectora_core::report::calc(&p);
        let area = report["manual_faces"][1]["area"].as_f64().unwrap();
        assert!(
            (area - 12.0 / 30f64.to_radians().cos()).abs() < 1e-9,
            "{area}"
        );
        // Corners in order: no warning.
        p.manual_faces.remove(1);
        let none = generate_project(&p)
            .iter()
            .flat_map(|g| g.warnings.iter())
            .any(|w| w.kind == WarningKind::ManualFaceCrosses);
        assert!(!none);
    }
}

/// Audit 2026-11-24 HUNT-2002 (Jakub's decision 2 of round 21): two
/// hand-drawn faces lying on each other get a warning, a hand-drawn face
/// over the calculated roof a note; the areas are never changed.
mod manual_faces_overlap {
    use tectora_core::check::WarningKind;
    use tectora_core::geom::Point2;
    use tectora_core::model::ManualFace;
    use tectora_core::openings::generate_project;

    fn square(x: f64, y: f64, side: f64) -> ManualFace {
        ManualFace {
            points: [(x, y), (x + side, y), (x + side, y + side), (x, y + side)]
                .iter()
                .map(|&(x, y)| Point2::new(x, y))
                .collect(),
            pitch_deg: 30.0,
            label: String::new(),
        }
    }

    /// A job without a building with `faces`.
    fn faces_only(faces: Vec<ManualFace>) -> tectora_core::Project {
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.parts.clear();
        p.dormers.clear();
        p.chimneys.clear();
        p.windows.clear();
        p.roof_openings.clear();
        p.manual_faces = faces;
        p
    }

    fn job(p: &tectora_core::Project) -> Vec<tectora_core::check::RoofWarning> {
        tectora_core::check::job_warnings(p, &generate_project(p))
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    #[test]
    fn the_same_face_twice_is_one_warning_with_its_plan_area() {
        let p = faces_only(vec![square(0.0, 0.0, 10.0), square(0.0, 0.0, 10.0)]);
        let w = job(&p);
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(
            (w[0].kind, w[0].face, w[0].other_face),
            (WarningKind::ManualFacesOverlap, Some(0), Some(1))
        );
        near(w[0].value, 100.0);
        assert!(!w[0].kind.is_notice());
        let json = serde_json::to_value(&w[0]).unwrap();
        assert_eq!(json["kind"], "manual_faces_overlap");
        assert_eq!(
            (json["face"].as_u64(), json["other_face"].as_u64()),
            (Some(0), Some(1))
        );
        // The report lists it at job level and keeps both areas.
        let report = tectora_core::report::calc(&p);
        assert_eq!(
            report["warnings"][0]["kind"], "manual_faces_overlap",
            "{report}"
        );
        let a = 100.0 / 30f64.to_radians().cos();
        for i in 0..2 {
            near(report["manual_faces"][i]["area"].as_f64().unwrap(), a);
        }
        near(report["totals"]["roof_area"].as_f64().unwrap(), 2.0 * a);
    }

    #[test]
    fn a_face_inside_another_is_warned_with_the_shared_area() {
        let p = faces_only(vec![square(0.0, 0.0, 10.0), square(2.0, 2.0, 6.0)]);
        let w = job(&p);
        assert_eq!(w.len(), 1, "{w:?}");
        near(w[0].value, 36.0);
        assert_eq!((w[0].face, w[0].other_face), (Some(0), Some(1)));
    }

    #[test]
    fn faces_sharing_an_edge_or_a_corner_or_far_apart_are_not_warned() {
        for faces in [
            vec![square(0.0, 0.0, 10.0), square(10.0, 0.0, 10.0)],
            vec![square(0.0, 0.0, 10.0), square(10.0, 10.0, 4.0)],
            vec![square(0.0, 0.0, 10.0), square(30.0, 0.0, 10.0)],
            // A sliver of a few square centimetres: rounding.
            vec![square(0.0, 0.0, 10.0), square(9.999, 0.0, 10.0)],
            vec![square(0.0, 0.0, 10.0)],
        ] {
            assert!(job(&faces_only(faces.clone())).is_empty(), "{faces:?}");
        }
    }

    #[test]
    fn with_a_building_the_overlap_is_on_the_nearest_building() {
        // The gable example (12 x 8 m); two faces 40 m beside it.
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.manual_faces = vec![square(40.0, 0.0, 5.0), square(41.0, 1.0, 3.0)];
        let geos = generate_project(&p);
        let w: Vec<_> = geos
            .iter()
            .flat_map(|g| g.warnings.iter())
            .filter(|w| {
                matches!(
                    w.kind,
                    WarningKind::ManualFacesOverlap | WarningKind::ManualFaceOverRoof
                )
            })
            .collect();
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(w[0].kind, WarningKind::ManualFacesOverlap);
        near(w[0].value, 9.0);
        assert!(tectora_core::check::job_warnings(&p, &geos).is_empty());
    }

    #[test]
    fn a_face_over_the_calculated_roof_is_a_note_and_changes_no_area() {
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.dormers.clear();
        p.chimneys.clear();
        p.windows.clear();
        p.roof_openings.clear();
        let alone = tectora_core::report::calc(&p)["totals"]["roof_area"]
            .as_f64()
            .unwrap();
        // 4 x 2 m on the roof, well inside the walls.
        p.manual_faces = vec![ManualFace {
            points: [(2.0, 2.0), (6.0, 2.0), (6.0, 4.0), (2.0, 4.0)]
                .iter()
                .map(|&(x, y)| Point2::new(x, y))
                .collect(),
            pitch_deg: 30.0,
            label: String::new(),
        }];
        let geos = generate_project(&p);
        let w: Vec<_> = geos
            .iter()
            .flat_map(|g| g.warnings.iter())
            .filter(|w| w.kind == WarningKind::ManualFaceOverRoof)
            .collect();
        assert_eq!(w.len(), 1, "{:?}", geos[0].warnings);
        assert_eq!(w[0].face, Some(0));
        near(w[0].value, 8.0);
        assert!(w[0].kind.is_notice());
        let report = tectora_core::report::calc(&p);
        let total = report["totals"]["roof_area"].as_f64().unwrap();
        near(total, alone + 8.0 / 30f64.to_radians().cos());
        // Beside the roof: no note.
        for q in &mut p.manual_faces[0].points {
            q.x += 30.0;
        }
        assert!(
            !generate_project(&p)
                .iter()
                .flat_map(|g| g.warnings.iter())
                .any(|w| w.kind == WarningKind::ManualFaceOverRoof)
        );
    }

    #[test]
    fn a_crossing_face_is_left_to_its_own_warning() {
        let bow = ManualFace {
            points: [(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]
                .iter()
                .map(|&(x, y)| Point2::new(x, y))
                .collect(),
            pitch_deg: 30.0,
            label: String::new(),
        };
        let p = faces_only(vec![square(0.0, 0.0, 10.0), bow]);
        let kinds: Vec<_> = job(&p).iter().map(|w| w.kind).collect();
        assert_eq!(kinds, vec![WarningKind::ManualFaceCrosses]);
    }
}

/// Audit r22 UX-2102 (Jakub, 2026-11-30: a new one is refused by
/// `edit::onroof`; a stored job that has one opens, calculates and gets
/// this warning): a gable dormer whose front wall stands in front of a
/// tower's shaft and whose roof runs back into it is an overlap; the same
/// dormer beside the shaft is none.
#[test]
fn a_dormer_running_into_a_towers_shaft_is_an_overlap() {
    use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
    use tectora_core::geom::Point2;
    use tectora_core::tower::Tower;
    let edge = |x: f64, y: f64| edge(x, y, 40.0, 3.0, 0.0);
    let with_dormer_at = |x: f64| {
        let mut p = Project::new("Tower and dormer");
        p.parts.push(RoofPart::new(
            "House",
            vec![
                edge(0.0, 0.0),
                edge(10.0, 0.0),
                edge(10.0, 8.0),
                edge(0.0, 8.0),
            ],
        ));
        p.towers
            .push(Tower::pyramid(Point2::new(5.0, 1.6), 2.0, 8.0, 3.0));
        let mut d = default_params(DormerKind::Gable, Point2::new(x, 0.3), 0.0, 4.26);
        d.width = 1.6;
        p.dormers.push(build_dormer(&d));
        p
    };
    // The front wall (y = 0.3) stops 0.3 m short of the shaft (y 0.6 to
    // 2.6); the dormer's roof reaches into it.
    let k = kinds(&with_dormer_at(4.2));
    assert!(k.contains(&WarningKind::ObjectsOverlap), "{k:?}");
    let k = kinds(&with_dormer_at(0.8));
    assert!(!k.contains(&WarningKind::ObjectsOverlap), "{k:?}");
}

/// Audit r22 MATH-2104 (owner decision 5, 2026-11-30: a warning, the
/// figures stay the standard calculation's): a chimney 2 m deep and
/// 2 + 2e wide centred on the 2 m ridge of a hip roof 10 × 8 m, 40°. At
/// e = 6 mm its hole edges lie on the ridge and take off more than the
/// ridge: its net length is -0.006 m (the totals say -0.01), kept and
/// warned. At e = 15 mm the hole
/// cuts the ridge itself: nothing negative, no warning.
#[test]
fn a_chimney_a_few_millimetres_longer_than_the_ridge_is_warned_about() {
    let chimney = |e: f64| {
        let mut p = Project::new("Chimney on the ridge");
        p.parts.push(RoofPart::new(
            "House",
            vec![
                edge(0.0, 0.0, 40.0, 3.0, 0.0),
                edge(10.0, 0.0, 40.0, 3.0, 0.0),
                edge(10.0, 8.0, 40.0, 3.0, 0.0),
                edge(0.0, 8.0, 40.0, 3.0, 0.0),
            ],
        ));
        let pt = tectora_core::geom::Point2::new;
        p.chimneys.push(tectora_core::Chimney {
            corners: vec![
                pt(4.0 - e, 3.0),
                pt(6.0 + e, 3.0),
                pt(6.0 + e, 5.0),
                pt(4.0 - e, 5.0),
            ],
            height: 0.0,
        });
        p
    };
    let p = chimney(0.006);
    let geos = generate_project(&p);
    let w: Vec<_> = (geos[0].warnings.iter())
        .filter(|w| w.kind == WarningKind::LineLengthNegative)
        .collect();
    assert_eq!(w.len(), 1, "{:?}", geos[0].warnings);
    assert_eq!(w[0].code.as_deref(), Some("F"));
    assert!((w[0].value - -0.006).abs() < 0.001, "{}", w[0].value);
    assert!(!w[0].kind.is_notice());
    // The figure is the standard calculation's, unchanged.
    let totals = tectora_core::quantities::dacad_line_totals(&p);
    assert_eq!(totals.get("F").copied(), Some(-0.01), "{totals:?}");
    assert!(
        !kinds(&chimney(0.015)).contains(&WarningKind::LineLengthNegative),
        "{:?}",
        kinds(&chimney(0.015))
    );
    // A chimney that fits on the ridge is no case either.
    assert!(!kinds(&chimney(-0.2)).contains(&WarningKind::LineLengthNegative));
    // Audit r23 MATH-2202 (owner decision 8): 3 mm too long comes to a
    // total that shows as 0,00 m: no warning, and the total is 0.0, not
    // -0.0; the figures stay the standard calculation's.
    let p = chimney(0.003);
    assert!(
        !kinds(&p).contains(&WarningKind::LineLengthNegative),
        "{:?}",
        kinds(&p)
    );
    let f = tectora_core::quantities::dacad_line_totals(&p)["F"];
    assert_eq!(f, 0.0);
    assert!(f.is_sign_positive(), "{f}");
}

/// Audit r23 MATH-2201: `retries_skipped` is a warning (the Results tab is
/// marked), not a notice.
#[test]
fn retries_skipped_is_a_warning_not_a_notice() {
    assert!(!tectora_core::check::WarningKind::RetriesSkipped.is_notice());
}

fn area(p: &Project) -> f64 {
    tectora_core::quantities::roof_totals(p).roof_area
}

/// Owner decision 1 of audit r24 (UX-2301): a pitch break stored on a
/// plain gable calculates as before, as a half-hip at its height (the same
/// figures), and says so with `break_on_gable` naming the wall; the
/// half-hip job has no such warning.
#[test]
fn a_stored_break_on_a_plain_gable_warns_and_counts_as_a_half_hip() {
    use tectora_core::model::{HalfHip, PitchBreak};
    let mut with_break = plain_gable();
    with_break.parts[0].edges[1].breaks = vec![PitchBreak {
        height: 4.5,
        pitch_deg: 20.0,
    }];
    let mut half_hip = plain_gable();
    half_hip.parts[0].edges[1].half_hip = Some(HalfHip {
        height: 4.5,
        pitch_deg: 20.0,
    });
    let geos = generate_project(&with_break);
    let w: Vec<_> = (geos[0].warnings.iter())
        .filter(|w| w.kind == WarningKind::BreakOnGable)
        .collect();
    assert_eq!(w.len(), 1, "{:?}", geos[0].warnings);
    assert_eq!(w[0].edges, [1]);
    assert!(!kinds(&half_hip).contains(&WarningKind::BreakOnGable));
    assert!(!kinds(&plain_gable()).contains(&WarningKind::BreakOnGable));
    let (a, b) = (area(&with_break), area(&half_hip));
    assert!(
        (a - b).abs() < 1e-6 && a > area(&plain_gable()) - 50.0,
        "{a} {b}"
    );
    assert!(
        (a - area(&plain_gable())).abs() > 0.1,
        "the break changes the roof: {a}"
    );
    // Drawn clockwise, the wall keeps the user's number.
    let mut cw = with_break.clone();
    cw.parts[0].edges = vec![
        edge(0.0, 0.0, 90.0, 3.0, 0.0),
        edge(0.0, 8.0, 40.0, 3.0, 0.0),
        edge(12.0, 8.0, 90.0, 3.0, 0.0),
        edge(12.0, 0.0, 40.0, 3.0, 0.0),
    ];
    cw.parts[0].edges[2].breaks = with_break.parts[0].edges[1].breaks.clone();
    let geos = generate_project(&cw);
    let w = (geos[0].warnings.iter())
        .find(|w| w.kind == WarningKind::BreakOnGable)
        .expect("warned");
    assert_eq!(w.edges, [2]);
}

/// Audit r24 HUNT-2305: a building whose walls are all gables keeps the
/// calculation's error and says why (`no_eave_wall`); a gable roof does not.
#[test]
fn a_building_of_gables_only_says_it_has_no_eave_wall() {
    let mut p = plain_gable();
    for e in &mut p.parts[0].edges {
        e.pitch_deg = 90.0;
    }
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some() || geos[0].faces.is_empty());
    assert!(
        kinds(&p).contains(&WarningKind::NoEaveWall),
        "{:?}",
        geos[0].warnings
    );
    assert!(!kinds(&plain_gable()).contains(&WarningKind::NoEaveWall));
    // A gable with a half-hip carries a roof plane.
    let mut hh = p.clone();
    hh.parts[0].edges[1].half_hip = Some(tectora_core::model::HalfHip {
        height: 4.0,
        pitch_deg: 45.0,
    });
    assert!(!kinds(&hh).contains(&WarningKind::NoEaveWall));
}

/// Audit r24 (hunt "To check"): a stored hand-drawn face of fewer than
/// three corners (only a hand-made file has one) is left out of the result
/// and said, on the building, and at job level without one.
#[test]
fn a_stored_face_of_two_corners_is_said() {
    use tectora_core::geom::Point2;
    let face = tectora_core::model::ManualFace {
        points: vec![Point2::new(20.0, 0.0), Point2::new(24.0, 0.0)],
        pitch_deg: 30.0,
        label: String::new(),
    };
    let mut p = plain_gable();
    p.manual_faces.push(face.clone());
    let geos = generate_project(&p);
    let w = (geos[0].warnings.iter())
        .find(|w| w.kind == WarningKind::ManualFaceTooFewCorners)
        .expect("said on the building");
    assert_eq!((w.face, w.value), (Some(0), 2.0));
    let mut alone = Project::new("faces");
    alone.manual_faces.push(face);
    let job = tectora_core::check::job_warnings(&alone, &generate_project(&alone));
    assert!(
        job.iter()
            .any(|w| w.kind == WarningKind::ManualFaceTooFewCorners && w.face == Some(0)),
        "{job:?}"
    );
}

/// The 10 x 7 m building of gables only whose wall 1 carries its half-hip
/// either as a half-hip or as a pitch break (audit r25 MATH-2401, owner
/// decision 4).
fn gables_with(wall1: impl FnOnce(&mut EdgeDef)) -> Project {
    let mut p = Project::new("gables");
    let mut edges = vec![
        edge(0.0, 0.0, 90.0, 3.0, 0.5),
        edge(10.0, 0.0, 90.0, 3.0, 0.5),
        edge(10.0, 7.0, 90.0, 3.0, 0.5),
        edge(0.0, 7.0, 90.0, 3.0, 0.5),
    ];
    wall1(&mut edges[1]);
    p.parts.push(RoofPart::new("a", edges));
    p
}

/// Audit r25 MATH-2401 (owner decision 4): where the standard calculation
/// stops and Tectora's own engine calculates, a break stored on a plain
/// gable is its half-hip too, so the roof is the half-hip spelling's
/// (math's `g_only_hh`, 92.53 m²) and the warning `break_on_gable` stays
/// true; before, the engine dropped the break and the roof was lost.
#[test]
fn a_break_on_a_plain_gable_is_its_half_hip_in_the_own_engine_too() {
    use tectora_core::model::{HalfHip, PitchBreak};
    let hh = gables_with(|e| {
        e.half_hip = Some(HalfHip {
            height: 4.5,
            pitch_deg: 18.0,
        })
    });
    let brk = gables_with(|e| {
        e.breaks = vec![PitchBreak {
            height: 4.5,
            pitch_deg: 18.0,
        }]
    });
    let (a, b) = (area(&hh), area(&brk));
    assert!((a - 92.53).abs() < 0.01, "half-hip {a}");
    assert!((a - b).abs() < 1e-6, "half-hip {a}, break {b}");
    let k = kinds(&brk);
    assert!(k.contains(&WarningKind::NotCalculatedByCore), "{k:?}");
    assert!(k.contains(&WarningKind::BreakOnGable), "{k:?}");
    assert!(generate_project(&brk)[0].error.is_none());
    // The model's planes agree with the record the calculation writes.
    assert_eq!(brk.parts[0].edges[1].planes(), vec![(4.5, 18.0)]);
}

/// Audit r25 M-HHB (owner decision 2): a stored pitch break at or below a
/// gable's half-hip calculates as before and is said with
/// `break_below_half_hip` naming the wall; one above it is not.
#[test]
fn a_stored_break_below_the_half_hip_is_said() {
    use tectora_core::model::{HalfHip, PitchBreak};
    let with = |h: f64| {
        let mut p = plain_gable();
        let e = &mut p.parts[0].edges[1];
        e.half_hip = Some(HalfHip {
            height: 4.5,
            pitch_deg: 50.0,
        });
        e.breaks = vec![PitchBreak {
            height: h,
            pitch_deg: 20.0,
        }];
        p
    };
    let geos = generate_project(&with(4.0));
    let w = (geos[0].warnings.iter())
        .find(|w| w.kind == WarningKind::BreakBelowHalfHip)
        .expect("said");
    assert_eq!(w.edges, [1]);
    assert!(!kinds(&with(5.0)).contains(&WarningKind::BreakBelowHalfHip));
    assert!(!kinds(&plain_gable()).contains(&WarningKind::BreakBelowHalfHip));
}

/// The second building of bug report #3 (2026-12-12): its west wall is a
/// 1.2 m gable in line with an 11 m eave. The planes never meet, the
/// calculation stops with a cut error, and `gable_in_line` names the
/// gable, then the eave. The same walls both eaves, or both gables,
/// calculate and say nothing.
fn gable_beside_eave(gable_pitch: f64) -> Project {
    let mut p = Project::new("in line");
    p.parts.push(RoofPart {
        height: None,
        name: "B".into(),
        edges: vec![
            edge(10.0, 4.0, 40.0, 3.0, 0.5),
            edge(17.5, 4.0, 40.0, 3.0, 0.5),
            edge(17.5, 16.2, 40.0, 3.0, 0.5),
            edge(10.0, 16.2, gable_pitch, 3.0, 0.5),
            edge(10.0, 15.0, 40.0, 3.0, 0.5),
        ],
    });
    p
}

#[test]
fn a_gable_in_line_with_an_eave_names_both_walls() {
    let p = gable_beside_eave(90.0);
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].error);
    let w = (geos[0].warnings.iter())
        .find(|w| w.kind == WarningKind::GableInLine)
        .expect("warned");
    assert_eq!(w.edges, [3, 4]);
    // Only beside the error: the eave version calculates and is not told.
    let eave = gable_beside_eave(40.0);
    assert!(generate_project(&eave)[0].error.is_none());
    assert!(!kinds(&eave).contains(&WarningKind::GableInLine));
    // A gable roof's gables meet no eave in line.
    assert!(!kinds(&plain_gable()).contains(&WarningKind::GableInLine));
}

#[test]
fn gable_in_line_needs_walls_in_line() {
    let p = gable_beside_eave(90.0);
    assert!(tectora_core::check::gable_in_line(&p.parts[0]).is_some());
    // The corner moved 0.5 m east: the walls meet at an angle.
    let mut bent = p.clone();
    bent.parts[0].edges[4].start.x = 10.5;
    assert!(tectora_core::check::gable_in_line(&bent.parts[0]).is_none());
    // A wall turning back on itself is not in line.
    assert!(tectora_core::check::gable_in_line(&plain_gable().parts[0]).is_none());
}

/// The reported building, its shared corner of the gable stub and the
/// eave moved `dx` m across the line (review 2026-12-12 MATH-001: 2 mm is
/// 0.1° between the walls).
fn gable_beside_eave_off(dx: f64) -> Project {
    let mut p = gable_beside_eave(90.0);
    p.parts[0].edges[4].start.x += dx;
    p
}

/// A building east of the reported one that touches it: with a neighbour
/// Tectora's own engine does not step in, so the cut error stays over the
/// whole band the core counts as in line.
fn with_neighbour(mut p: Project) -> Project {
    p.parts.push(RoofPart {
        height: None,
        name: "N".into(),
        edges: vec![
            edge(17.5, 4.0, 40.0, 3.0, 0.5),
            edge(25.0, 4.0, 90.0, 3.0, 0.5),
            edge(25.0, 12.0, 40.0, 3.0, 0.5),
            edge(17.5, 12.0, 90.0, 3.0, 0.5),
        ],
    });
    p
}

fn gable_in_line_of(p: &Project, part: usize) -> Option<Vec<usize>> {
    let geos = generate_project(p);
    (geos[part].warnings.iter())
        .find(|w| w.kind == WarningKind::GableInLine)
        .map(|w| w.edges.clone())
}

#[test]
fn walls_a_tenth_of_a_degree_apart_are_in_line() {
    // MATH-001: the core still merges the planes' walls as one line and
    // stops; the warning has to name them as it does for 0°.
    let p = gable_beside_eave_off(0.002);
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].warnings);
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![3, 4]));
}

#[test]
fn walls_half_a_degree_apart_are_in_line() {
    // MATH-001: 1 cm across a 1.2 m stub is 0.48°, inside the core's
    // tolerance (normalised directions within 0.01).
    let p = with_neighbour(gable_beside_eave_off(0.01));
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].warnings);
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![3, 4]));
}

#[test]
fn walls_one_and_a_half_degrees_apart_are_not_in_line() {
    // 3 cm across the 1.2 m stub (1.4°): outside the core's tolerance.
    let p = gable_beside_eave_off(0.03);
    assert!(tectora_core::check::gable_in_line(&p.parts[0]).is_none());
}

#[test]
fn a_rotated_outline_rounded_to_millimetres_is_in_line() {
    // MATH-001: the reported outline with a 0.5 m stub, turned 71° and its
    // corners rounded to millimetres, as an outline read off a drawing.
    let (c, s) = (71f64.to_radians().cos(), 71f64.to_radians().sin());
    let mm = |v: f64| (v * 1000.0).round() / 1000.0;
    let corners = [
        (10.0, 4.0, 40.0),
        (17.5, 4.0, 40.0),
        (17.5, 15.5, 40.0),
        (10.0, 15.5, 90.0),
        (10.0, 15.0, 40.0),
    ];
    let mut p = Project::new("turned");
    p.parts.push(RoofPart {
        height: None,
        name: "B".into(),
        edges: (corners.iter())
            .map(|&(x, y, pitch)| edge(mm(x * c - y * s), mm(x * s + y * c), pitch, 3.0, 0.5))
            .collect(),
    });
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].warnings);
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![3, 4]));
}

#[test]
fn a_direction_marker_does_not_hide_a_gable_in_line() {
    // MATH-002: the stepped-overhang building (two direction markers on
    // its south eave) with its north wall split into a 1.2 m gable stub
    // and the eave in line with it.
    let tan = 30f64.to_radians().tan();
    let mut edges = vec![
        edge(0.0, 0.0, 30.0, 3.3, 0.5),
        edge(3.0, 0.0, 90.0, 0.0, 0.0),
        edge(3.0, 0.0, 30.0, 3.3 - tan, 1.5),
        edge(9.0, 0.0, 90.0, 0.0, 0.0),
        edge(9.0, 0.0, 30.0, 3.3, 0.5),
        edge(12.0, 0.0, 90.0, 3.3, 0.5),
        edge(12.0, 8.0, 90.0, 3.3, 0.5),
        edge(10.8, 8.0, 30.0, 3.3, 0.5),
        edge(0.0, 8.0, 90.0, 3.3, 0.5),
    ];
    edges[1].direction_rad = Some(-std::f64::consts::FRAC_PI_2);
    edges[3].direction_rad = Some(std::f64::consts::FRAC_PI_2);
    let mut p = Project::new("step");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges,
    });
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].warnings);
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![6, 7]));
}

#[test]
fn the_pair_across_the_end_of_the_wall_list_is_named() {
    // MATH-006 (no wrap-around): the gable is the last wall, the eave in
    // line with it wall 0.
    let mut p = gable_beside_eave(90.0);
    p.parts[0].edges.rotate_left(4);
    let geos = generate_project(&p);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].warnings);
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![4, 0]));
}

/// The reported building's mirror image along the wall list: the eave
/// (10, 16.2)-(10, 5.2) comes before the gable stub (10, 5.2)-(10, 4).
fn eave_then_gable() -> Project {
    let mut p = Project::new("eave first");
    p.parts.push(RoofPart {
        height: None,
        name: "B".into(),
        edges: vec![
            edge(10.0, 4.0, 40.0, 3.0, 0.5),
            edge(17.5, 4.0, 40.0, 3.0, 0.5),
            edge(17.5, 16.2, 40.0, 3.0, 0.5),
            edge(10.0, 16.2, 40.0, 3.0, 0.5),
            edge(10.0, 5.2, 90.0, 3.0, 0.5),
        ],
    });
    p
}

#[test]
fn an_eave_before_the_gable_still_names_the_gable_first() {
    // MATH-006 (eave named first, the second arm removed).
    let p = eave_then_gable();
    let w = tectora_core::check::gable_in_line(&p.parts[0]).expect("in line");
    assert_eq!(w.edges, [4, 3]);
}

#[test]
fn an_eave_before_the_gable_in_line_is_the_error_too() {
    // Audit 2026-12-13 MATH-003 (addendum 1 A2; was MATH-006's
    // `a_calculated_roof_with_a_gable_in_line_is_not_warned`): Tectora's
    // own engine roofed the 1.2 m gable stub as an eave (T along the whole
    // outline). The owner's rule for walls in line is the error naming
    // both (edge-cases class 11).
    let p = eave_then_gable();
    assert!(tectora_core::check::gable_in_line(&p.parts[0]).is_some());
    let geos = generate_project(&p);
    let e = geos[0].error.as_ref().expect("error");
    assert_eq!(e.kind, tectora_core::roof::CalcErrorKind::Cut, "{e:?}");
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![4, 3]));
}

#[test]
fn walls_in_line_that_stop_nothing_are_not_named() {
    // MATH-006's subject, on the flush wing of a real drawing
    // (`roof_cases`): walls 1 and 2 are in line, Tectora's own engine
    // keeps the wing's gable a gable, and nothing names the walls.
    let tan = |d: f64| d.to_radians().tan();
    let low = 4.0 - 2.0 * tan(38.0);
    let mut p = Project::new("flush wing");
    p.parts.push(RoofPart {
        height: None,
        name: "W".into(),
        edges: vec![
            edge(0.0, 0.0, 38.0, 4.0, 0.0),
            edge(10.0, 0.0, 38.0, 4.0, 0.0),
            edge(10.0, 6.0, 90.0, low, 0.0),
            edge(10.0, 8.0, 38.0, low, 0.0),
            edge(6.0, 8.0, 90.0, low, 0.0),
            edge(6.0, 6.0, 38.0, 4.0, 0.0),
            edge(0.0, 6.0, 38.0, 4.0, 0.0),
        ],
    });
    assert!(tectora_core::check::gable_in_line(&p.parts[0]).is_some());
    let geos = generate_project(&p);
    assert!(geos[0].error.is_none(), "{:?}", geos[0].error);
    let kinds: Vec<_> = geos[0].warnings.iter().map(|w| w.kind).collect();
    assert!(
        kinds.contains(&WarningKind::NotCalculatedByCore),
        "{kinds:?}"
    );
    assert_eq!(gable_in_line_of(&p, 0), None);
}

#[test]
fn a_wall_folding_back_is_not_in_line() {
    // MATH-006 (a 180° fold counted as in line): the gable runs back
    // along the eave before it.
    let part = RoofPart {
        height: None,
        name: "F".into(),
        edges: vec![
            edge(0.0, 0.0, 40.0, 3.0, 0.5),
            edge(10.0, 0.0, 90.0, 3.0, 0.5),
            edge(5.0, 0.0, 40.0, 3.0, 0.5),
            edge(5.0, 5.0, 40.0, 3.0, 0.5),
        ],
    };
    assert!(tectora_core::check::gable_in_line(&part).is_none());
}

#[test]
fn an_error_of_another_object_does_not_blame_the_walls() {
    // MATH-005 / ARCH-003: the 11 m wall as the gable and the stub as the
    // eave calculate; a non-convex chimney stops the roof, and the walls
    // in line are not its cause.
    let mut p = gable_beside_eave(40.0);
    p.parts[0].edges[4].pitch_deg = 90.0;
    assert!(tectora_core::check::gable_in_line(&p.parts[0]).is_some());
    // Audit 2026-12-13 MATH-003 (addendum 1 A2): without the chimney the
    // 11 m gable was roofed as an eave; it is now the error naming both
    // walls.
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![4, 3]));
    let corners = [
        (12.0, 8.0),
        (14.0, 8.0),
        (14.0, 10.0),
        (13.0, 8.5),
        (12.0, 10.0),
    ];
    p.chimneys.push(tectora_core::model::Chimney {
        corners: (corners.iter())
            .map(|&(x, y)| tectora_core::geom::Point2 { x, y })
            .collect(),
        height: 10.0,
    });
    let geos = generate_project(&p);
    let e = geos[0].error.as_ref().expect("stopped by the chimney");
    assert_eq!(
        e.kind,
        tectora_core::roof::CalcErrorKind::NonConvexOpening,
        "{e:?}"
    );
    assert_eq!(gable_in_line_of(&p, 0), None);
}

#[test]
fn faces_that_do_not_close_beside_a_gable_in_line_name_the_walls() {
    // MATH-004: a half-hip 1 cm above the eave turns the error into
    // open faces; the walls in line are still its cause.
    let mut p = gable_beside_eave(90.0);
    p.parts[0].edges[3].half_hip = serde_json::from_value(serde_json::json!({
        "height": 3.01, "pitch_deg": 40.0
    }))
    .unwrap();
    let geos = generate_project(&p);
    let e = geos[0].error.as_ref().expect("error");
    assert_eq!(
        e.kind,
        tectora_core::roof::CalcErrorKind::OpenFaces,
        "{e:?}"
    );
    assert_eq!(gable_in_line_of(&p, 0), Some(vec![3, 4]));
}

/// A job of the audit (`tests/fixtures/audit_r1`).
fn audit_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `p` turned by `deg` about the origin, corners rounded to millimetres.
fn turned_mm(p: &Project, deg: f64) -> Project {
    let (s, c) = deg.to_radians().sin_cos();
    let mm = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut q = p.clone();
    for e in q.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
        let (x, y) = (e.start.x, e.start.y);
        e.start = tectora_core::geom::Point2::new(mm(x * c - y * s), mm(x * s + y * c));
    }
    q
}

/// `p` mirrored in x (`sx = -1`) or in y (`sy = -1`).
fn mirrored(p: &Project, sx: f64, sy: f64) -> Project {
    let mut q = p.clone();
    for e in q.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
        e.start = tectora_core::geom::Point2::new(sx * e.start.x, sy * e.start.y);
    }
    q
}

/// Audit 2026-12-13 MATH-003: the gable in line with an eave was the error
/// naming both walls as drawn, but mirrored (or turned) the fallback roof
/// treated the gable as an eave without saying so. In every orientation
/// it is the error with `gable_in_line`, the gable named first.
#[test]
fn a_gable_in_line_with_an_eave_is_the_error_in_every_orientation() {
    let reported = audit_job("gil_reported");
    let mut cases = vec![
        ("mirrored (reported)".to_string(), audit_job("gil_mirrored")),
        ("mirrored in x".to_string(), mirrored(&reported, -1.0, 1.0)),
        ("mirrored in y".to_string(), mirrored(&reported, 1.0, -1.0)),
    ];
    for deg in [
        0.0, 5.0, 12.0, 30.0, 37.0, 45.0, 60.0, 90.0, 133.0, 180.0, 270.0,
    ] {
        cases.push((format!("turned {deg}°"), turned_mm(&reported, deg)));
    }
    let mut bad = Vec::new();
    for (what, p) in cases {
        let geos = generate_project(&p);
        let g = &geos[0];
        let kind = g.error.as_ref().map(|e| e.kind);
        if !matches!(
            kind,
            Some(
                tectora_core::result::CalcErrorKind::Cut
                    | tectora_core::result::CalcErrorKind::OpenFaces
            )
        ) {
            bad.push(format!("{what}: error {kind:?}, {} faces", g.faces.len()));
            continue;
        }
        match g
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::GableInLine)
        {
            Some(w) if p.parts[0].edges[w.edges[0]].is_gable() => {}
            other => bad.push(format!("{what}: {other:?}")),
        }
        if g.warnings
            .iter()
            .any(|w| w.kind == WarningKind::NotCalculatedByCore)
        {
            bad.push(format!("{what}: not_calculated_by_core"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Audit 2026-12-13 round 2 MATH-105: a gable in line with an eave of the
/// same height is the error naming both walls in every orientation (78
/// angles, exact and rounded to the millimetre, each mirrored), also with
/// overhang 0 (`gil_oh0`) and with a 0.3 m stub (`gil_stub03`); before,
/// 79 and 8 of 312 orientations got a roof that made the eave wall a
/// gable.
#[test]
fn a_gable_in_line_is_the_error_in_every_orientation() {
    use support::pose;
    let mut bad = Vec::new();
    for name in ["gil_oh0_0deg", "gil_stub03_65deg"] {
        let base = pose::fixture("audit_r2", name);
        let mut runs = 0;
        for k in 0..78 {
            let deg = k as f64 * 360.0 / 78.0;
            for mm in [false, true] {
                let turned = pose::rotated(&base, deg, mm);
                for (how, p) in [("", turned.clone()), (" mirrored", pose::mirrored(&turned))] {
                    runs += 1;
                    let g = &generate_project(&p)[0];
                    let named = g
                        .warnings
                        .iter()
                        .any(|w| w.kind == WarningKind::GableInLine);
                    if g.error.is_none() || !named {
                        bad.push(format!(
                            "{name} at {deg:.2}°{}{how}: error {:?}, warnings {:?}",
                            if mm { " (mm)" } else { "" },
                            g.error.as_ref().map(|e| e.kind),
                            g.warnings.iter().map(|w| w.kind).collect::<Vec<_>>()
                        ));
                    }
                }
            }
        }
        assert_eq!(runs, 312);
    }
    assert!(bad.is_empty(), "{} of 624:\n{}", bad.len(), bad.join("\n"));
}
