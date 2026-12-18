//! Figures the calculation gives for objects and materials: a chimney
//! without a top height, a dormer on a departed roof as a deduction, a
//! chimney on the ridge of a joined wing, a hole of height 0, a wall of
//! material 0, the area per pitch, and a roof with more than 200 levels
//! (audit of 2026-11-15, its first fix round and HUNT-203). Figures are
//! closed forms.

mod support;
use support::buildings::*;
use support::*;
use tectora_core::Project;
use tectora_core::check::WarningKind;
use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
use tectora_core::geom::Point2;
use tectora_core::model::PitchBreak;

// ------------------------------------------------------------ MATH2-005

/// MATH2-005: a chimney without a top height (what an AI client sends, and
/// every file that leaves `height` out) was calculated as a roof opening:
/// eave, pent and verge lines around it instead of the flashing lines. A
/// chimney is a chimney whatever its height: 0.6 × 0.6 m on the 40° front
/// face gives WV 0.6, WH 0.6 and WS 2 · 0.6 / cos 40°.
#[test]
fn a_chimney_without_a_top_height_is_still_a_chimney() {
    let with = |height: f64| {
        let mut p = job(vec![gable("A", 0.0, 0.0, 15.0, 5.0, 40.0, 3.0)]);
        p.chimneys.push(square(7.0, 1.0, 0.6, 0.6, height));
        calc(&p)
    };
    let want = with(7.0);
    near("WV", want.line("WV"), 0.6, 0.005);
    near("WH", want.line("WH"), 0.6, 0.005);
    near("WS", want.line("WS"), 1.2 / cos(40.0), 0.005);
    for height in [0.0, 0.005, 0.04, 0.05, 0.1] {
        let roof = with(height);
        assert!(roof.geos[0].error.is_none(), "height {height}");
        assert_eq!(
            roof.lines.keys().collect::<Vec<_>>(),
            want.lines.keys().collect::<Vec<_>>(),
            "height {height}"
        );
        for (code, len) in &want.lines {
            near(
                &format!("height {height}: {code}"),
                roof.line(code),
                *len,
                1e-6,
            );
        }
        near(
            &format!("height {height}: area"),
            roof.area,
            want.area,
            1e-6,
        );
        assert_eq!(roof.line("P"), 0.0, "height {height}: a pent line");
    }
    // A roof opening is still an opening: its sides are roof edges.
    let mut p = job(vec![gable("A", 0.0, 0.0, 15.0, 5.0, 40.0, 3.0)]);
    p.roof_openings.push(square(7.0, 1.0, 0.6, 0.6, 0.0));
    let roof = calc(&p);
    near("opening: P", roof.line("P"), 0.6, 0.005);
    assert_eq!(roof.line("WV"), 0.0);
}

// ------------------------------------------------------------ MATH2-006

/// The T house whose wing front lies in the house's plane (front eave
/// 2.9 m), which Tectora calculates as one face (`MergedPlanes`), or below
/// it (2.0 m: a lean-to wing, `WingJoined`).
fn t_house(front: f64) -> Project {
    let pts = [
        (5.0, 0.0),
        (10.0, 0.0),
        (10.0, 2.5),
        (15.0, 2.5),
        (15.0, 7.5),
        (0.0, 7.5),
        (0.0, 2.5),
        (5.0, 2.5),
    ];
    let mut p = project(
        pts.iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                edge(
                    x,
                    y,
                    if i % 2 == 1 { G } else { 40.0 },
                    if i == 0 { front } else { 5.0 },
                    0.5,
                )
            })
            .collect(),
    );
    p.parts[0].height = Some(5.0);
    p
}

/// MATH2-006: a dormer on a roof Tectora calculated itself took its
/// footprint off the host face's area without recording it as a
/// deduction, so the area check saw "1.8 % missing" on a right roof and
/// the calculation sheet showed `gross - 0 = area`.
#[test]
fn a_dormer_on_a_departed_roof_is_recorded_as_a_deduction() {
    for (front, notice) in [
        (2.9, WarningKind::MergedPlanes),
        (2.0, WarningKind::WingJoined),
    ] {
        let mut p = t_house(front);
        let mut d = default_params(DormerKind::Gable, Point2::new(11.5, 3.5), 0.0, 6.4);
        d.width = 2.0;
        p.dormers = vec![build_dormer(&d)];
        let roof = calc(&p);
        let g = &roof.geos[0];
        assert!(g.error.is_none(), "front {front}");
        assert_eq!(kinds(&roof, 0), vec![notice], "front {front}");
        let dormer: f64 = g
            .openings
            .iter()
            .filter(|o| o.kind == tectora_core::roof::OpeningKind::Dormer)
            .map(|o| o.area)
            .sum();
        assert!(dormer > 1.0, "front {front}: dormer deduction {dormer}");
        let deducted: f64 = g
            .faces
            .iter()
            .filter(|f| f.edge != usize::MAX)
            .map(|f| f.deducted)
            .sum();
        near(&format!("front {front}: deducted"), deducted, dormer, 1e-6);
    }
}

// ------------------------------------------------------------ MATH2-007

/// MATH2-007: a chimney across the ridge takes its width off the ridge
/// once and has no back flashing (both of its upper sides lie on the
/// ridge), on every roof. On the house with a lean-to wing the two faces
/// come from the join, on its centimetre grid, and the ridge was taken
/// off twice with 1.2 m of back flashing added.
#[test]
fn a_chimney_on_the_ridge_of_a_roof_with_a_joined_wing_takes_the_ridge_off_once() {
    for front in [2.9, 2.0] {
        let bare = calc(&t_house(front));
        let mut p = t_house(front);
        // 0.6 × 0.6 m centred on the ridge (y = 5.0).
        p.chimneys.push(square(12.0, 4.7, 0.6, 0.6, 9.0));
        let roof = calc(&p);
        assert!(roof.geos[0].error.is_none(), "front {front}");
        near(
            &format!("front {front}: ridge"),
            roof.line("F"),
            bare.line("F") - 0.6,
            0.005,
        );
        near(
            &format!("front {front}: WH"),
            roof.line("WH"),
            bare.line("WH"),
            0.005,
        );
        near(
            &format!("front {front}: WV"),
            roof.line("WV"),
            bare.line("WV") + 1.2,
            0.005,
        );
        near(
            &format!("front {front}: WS"),
            roof.line("WS"),
            bare.line("WS") + 4.0 * 0.3 / cos(40.0),
            0.005,
        );
    }
}

// ------------------------------------------------------------ MATHC-004

/// MATHC-004: 40 × 36 m, every wall at 60° with 55 pitch breaks at heights
/// no two walls share (220 levels; a wall may have 64 breaks). The
/// calculation takes one round per level; its guard against rounds without
/// end stopped at 200 and called the roof one that "does not finish".
/// The standard calculation must give this roof itself.
#[test]
fn a_roof_with_more_than_200_levels_is_calculated_by_the_standard_calculation() {
    let with_breaks = |n: usize| {
        let mut a = block("A", 0.0, 0.0, 40.0, 36.0, [(60.0, 3.0, 0.0); 4]);
        for (i, e) in a.edges.iter_mut().enumerate() {
            for k in 0..n {
                e.breaks.push(PitchBreak {
                    height: 3.1 + 0.25 * k as f64 + 0.05 * i as f64,
                    pitch_deg: 60.0 - 0.5 * (k + 1) as f64,
                });
            }
        }
        let mut p = job(vec![a]);
        for part in p.parts.iter_mut() {
            part.normalize_ccw();
        }
        p
    };
    // 45 breaks a wall (180 levels) is within the old guard.
    assert!(tectora_core::engine::generate(&with_breaks(45)).is_ok());
    let p = with_breaks(55);
    let geos =
        tectora_core::engine::generate(&p).unwrap_or_else(|e| panic!("55 breaks a wall: {e}"));
    assert_eq!(geos[0].faces.len(), 4 * 56);
    let roof = calc(&p);
    assert!(roof.geos[0].error.is_none());
    assert!(
        !kinds(&roof, 0).contains(&WarningKind::NotCalculatedByCore),
        "{:?}",
        kinds(&roof, 0)
    );
}

// ------------------------------------------------------------- MATH-007

/// MATH-007: a wall with material 0 (the list starts at 1; a file or an AI
/// client can send 0). Its faces dropped out of the area per material:
/// 76.37 of 152.73 m². The first material is the one every wall has by
/// default, so such a face counts with it in the totals and the
/// calculation sheet. The price-sheet list keeps the rule it had (r1
/// MATH-005): DACAD's material 0 may be "no material", whose faces its
/// list leaves out of the material rows; open in
/// `docs/core-verification.md`.
#[test]
fn a_wall_with_material_0_counts_with_the_first_material() {
    let mut a = gable("A", 0.0, 0.0, 12.0, 8.0, 40.0, 3.0);
    a.edges[0].material = 0;
    let p = job(vec![a]);
    let whole = 13.0 * 9.0 / cos(40.0);
    let totals = tectora_core::quantities::roof_totals(&p);
    near("roof area", totals.roof_area, whole, 0.01);
    assert_eq!(
        totals.area_by_material.len(),
        1,
        "{:?}",
        totals.area_by_material
    );
    assert_eq!(totals.area_by_material[0].0, 1);
    near(
        "area of material 1",
        totals.area_by_material[0].1,
        whole,
        0.01,
    );
    // The list for the price sheet.
    let opts = tectora_core::export::ListOptions::new("audit", "15.11.2026 12:00");
    let summary = tectora_core::export::list_summary(&p, &opts);
    let listed: f64 = summary.materials.iter().map(|m| m.area).sum();
    near("material rows of the list", listed, whole / 2.0, 0.01);
    assert_eq!(summary.materials.len(), 1);
    let text = tectora_core::export::dacad_list(&p, &opts);
    assert!(
        !text.contains("152,73") && !text.contains("152.73"),
        "{text}"
    );
    // The calculation sheet.
    let b = tectora_core::breakdown::breakdown(&p);
    assert_eq!(b.materials.len(), 1);
    assert_eq!(b.materials[0].material, 1);
    near(
        "material of the breakdown",
        b.materials[0].area,
        whole,
        0.01,
    );
}

// ================================================= audit-core-r1 (2026-11-15)

// ------------------------------------------------------- r1 MATH-001

/// The C27 house (12 × 8 m, every wall at 35°, eave 3 m, no overhang) as
/// DACAD's V1 file stores it, with a 0.6 × 0.6 m hole of height `height`.
fn c27_walls(height: f64) -> tectora_core::walls::WallList {
    use std::f64::consts::FRAC_PI_2;
    use tectora_core::walls::{PlanWall, WallList};
    let wall = |id: u16, x: f64, y: f64, length: f64, k: f64| PlanWall {
        id,
        group: 1,
        start: Point2::new(x, y),
        length,
        stored_length: length,
        angle_rad: k * FRAC_PI_2,
        eave_height: 3.0,
        overhang: 0.0,
        pitch_deg: 35.0,
        priority: 0,
        half_hip: None,
        breaks: Vec::new(),
        clad: false,
        material: tectora_core::model::DEFAULT_MATERIAL,
    };
    WallList {
        walls: vec![
            wall(1, 0.0, 0.0, 12.0, 0.0),
            wall(2, 12.0, 0.0, 8.0, 1.0),
            wall(3, 12.0, 8.0, 12.0, 2.0),
            wall(4, 0.0, 8.0, 8.0, 3.0),
        ],
        chimneys: vec![square(5.7, 1.7, 0.6, 0.6, height)],
        ..WallList::default()
    }
}

/// r1 MATH-001: DACAD stores an opening as a hole of height 0 and a
/// chimney as a hole with its top height. The wall list kept every hole as
/// a chimney, and since a chimney below 5 cm is written as the lowest
/// chimney, a DACAD opening was calculated as a chimney (WH, WS, WV
/// instead of DACAD's P and verges). The V1 conversion keeps it an
/// opening: {F 4.0, G 25.25, OL 0.73, OR 0.73, P 0.6, T 40.6}.
#[test]
fn a_dacad_hole_of_height_0_is_converted_to_a_roof_opening() {
    let p = c27_walls(0.0).to_project("C27 opening");
    assert_eq!(p.chimneys.len(), 0, "{:?}", p.chimneys);
    assert_eq!(p.roof_openings.len(), 1, "{:?}", p.roof_openings);
    let roof = calc(&p);
    assert!(roof.geos[0].error.is_none());
    near("P", roof.line("P"), 0.6, 0.01);
    near("OL", roof.line("OL"), 0.73, 0.01);
    near("OR", roof.line("OR"), 0.73, 0.01);
    near("T", roof.line("T"), 40.6, 0.01);
    near("F", roof.line("F"), 4.0, 0.01);
    near("G", roof.line("G"), 25.25, 0.01);
    for code in ["WH", "WS", "WV"] {
        assert_eq!(roof.line(code), 0.0, "{code} on an opening");
    }
    // A hole with a top height stays a chimney.
    let p = c27_walls(9.0).to_project("C27 chimney");
    assert_eq!((p.chimneys.len(), p.roof_openings.len()), (1, 0));
}

// ------------------------------------------------------------ HUNT-203 (2026-11-21)

/// HUNT-203: the roof area per pitch adds up to the roof area: hand-drawn
/// faces count under their own pitch, clad gables under 90°.
#[test]
fn the_area_per_pitch_adds_up_to_the_roof_area() {
    use tectora_core::model::ManualFace;
    use tectora_core::quantities::{area_by_pitch, roof_totals};
    let sum = |p: &Project| area_by_pitch(p).iter().map(|&(_, a)| a).sum::<f64>();
    // Only a 5 x 4 m hand-drawn face at 30°.
    let mut faces = job(vec![]);
    faces.manual_faces.push(ManualFace {
        points: [(0.0, 0.0), (5.0, 0.0), (5.0, 4.0), (0.0, 4.0)]
            .iter()
            .map(|&(x, y)| Point2::new(x, y))
            .collect(),
        pitch_deg: 30.0,
        label: String::new(),
    });
    let by = area_by_pitch(&faces);
    assert_eq!(by.len(), 1, "{by:?}");
    near("face pitch", by[0].0, 30.0, 1e-9);
    near("face area", by[0].1, 20.0 / cos(30.0), 0.01);
    // A gable roof with both gables clad, plus the face.
    let mut clad = gable("House", 0.0, 0.0, 12.0, 8.0, 35.0, 3.0);
    clad.edges[1].clad = true;
    clad.edges[3].clad = true;
    let mut p = job(vec![clad]);
    p.manual_faces = faces.manual_faces.clone();
    let total = roof_totals(&p).roof_area;
    let by = area_by_pitch(&p);
    assert!(
        by.iter().any(|&(pitch, a)| pitch == 90.0 && a > 1.0),
        "{by:?}"
    );
    assert!(by.iter().any(|&(pitch, _)| pitch == 30.0), "{by:?}");
    near("sum per pitch", sum(&p), total, 0.05);
}

/// This suite by Tectora's own core too (plan `own-core-switch` step 5):
/// the same expected values. A test not run by it is listed here with the
/// reason.
const NOT_BY_THE_OWN_CORE: &[(&str, &str)] = &[
    (
        "every_test_runs_by_both_cores_or_says_why",
        "the check of this list",
    ),
    (
        "a_chimney_on_the_ridge_of_a_roof_with_a_joined_wing_takes_the_ridge_off_once",
        "own-core finding for the owner: on t_house(2.9) the own core's roof of the building alone has WV 6.0 m (the wing's front plane, 2 mm below the house's south plane, ends on the house wall under its overhang), and with the chimney, which takes the joined path, that 6.0 m is gone (WV 1.2 against the 7.2 the closed form wants)",
    ),
    (
        "a_dormer_on_a_departed_roof_is_recorded_as_a_deduction",
        "a rule about the port path (the notices MergedPlanes and WingJoined of its departures, DEP-002); the own core calculates the roof itself and, on t_house(2.9), lays the wing's front plane 2 mm under the house's overhang and counts both (OverlappingFaces): an owner decision, MODEL-017 and DRAWN_EPS within one building",
    ),
    (
        "the_area_per_pitch_adds_up_to_the_roof_area",
        "calculates through quantities and export, which take no engine yet (plan steps 6 and 7)",
    ),
    (
        "a_wall_with_material_0_counts_with_the_first_material",
        "calculates through quantities and export, which take no engine yet (plan steps 6 and 7)",
    ),
];

by_the_own_core!(
    a_chimney_without_a_top_height_is_still_a_chimney,
    a_dacad_hole_of_height_0_is_converted_to_a_roof_opening,
    a_roof_with_more_than_200_levels_is_calculated_by_the_standard_calculation,
);

#[test]
fn every_test_runs_by_both_cores_or_says_why() {
    support::every_test_runs_by_both_cores_or_says_why(
        include_str!("figure_cases.rs"),
        by_the_own_core::RUN,
        NOT_BY_THE_OWN_CORE,
    );
}
