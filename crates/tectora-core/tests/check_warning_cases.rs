//! Warnings on a single roof and its objects: a pitch break at the ridge
//! height, roof lines lying on each other, a building far from the origin,
//! a roof the calculation closes empty, objects taking the whole roof or
//! lying on top of each other, a dormer above its roof and a building the
//! fallback gives no roof (pre-release audit of 2026-11-15 and its first
//! fix round; one test per finding, the geometry written out as literals).
//!
//! Where a finding is the standard calculation's own result, the result is
//! kept and the test pins the warning that now says so; the figures the
//! calculation gives are asserted only where they are a closed form.

mod support;
use support::buildings::*;
use support::pose;
use support::*;
use tectora_core::RoofPart;
use tectora_core::check::WarningKind;
use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
use tectora_core::geom::Point2;
use tectora_core::model::{PitchBreak, RoofWindow};

// ------------------------------------------------------------- MATH-001

/// The 12 × 8 m gable at 45° (ridge at 3 + 4.5 = 7.50 m) with a pitch
/// break typed at the ridge height.
fn break_at_the_ridge() -> RoofPart {
    let mut a = gable("A", 0.0, 0.0, 12.0, 8.0, 45.0, 3.0);
    for i in [0, 2] {
        a.edges[i].breaks.push(PitchBreak {
            height: 7.5,
            pitch_deg: 20.0,
        });
    }
    a
}

/// MATH-001: the calculation gives the two break faces one corner and an
/// area that depends on where the building stands (220.80 m² here, 165.46
/// is the roof). The result stays; the area check must see those faces.
#[test]
fn a_pitch_break_at_the_ridge_height_is_warned_as_an_area_mismatch() {
    let roof = calc(&job(vec![break_at_the_ridge()]));
    assert!(roof.geos[0].error.is_none());
    let exact = 13.0 * 9.0 / cos(45.0);
    if (roof.area - exact).abs() > 0.01 * exact {
        assert!(
            kinds(&roof, 0).contains(&WarningKind::AreaMismatch),
            "area {} against {exact} with no warning: {:?}",
            roof.area,
            kinds(&roof, 0)
        );
    }
    // Wherever it is drawn.
    let mut far = break_at_the_ridge();
    for e in far.edges.iter_mut() {
        e.start.y += 100.0;
    }
    let roof = calc(&job(vec![far]));
    if (roof.area - exact).abs() > 0.01 * exact {
        assert!(kinds(&roof, 0).contains(&WarningKind::AreaMismatch));
    }
    // A break below the ridge is a sound mansard: no warning.
    let mut sound = break_at_the_ridge();
    for i in [0, 2] {
        sound.edges[i].breaks[0].height = 6.0;
    }
    let roof = calc(&job(vec![sound]));
    assert_eq!(kinds(&roof, 0), vec![]);
}

/// MATH-001, hipped: every wall at 45° with the break at the ridge height.
/// The calculation leaves four 20° faces standing over the ridge (17 m²
/// more than the roof); they lie over the roof's own faces.
#[test]
fn faces_left_over_the_ridge_by_a_break_at_its_height_are_warned() {
    let mut a = hip("A", 0.0, 0.0, 12.0, 8.0, 45.0, 3.0);
    for e in a.edges.iter_mut() {
        e.breaks.push(PitchBreak {
            height: 7.5,
            pitch_deg: 20.0,
        });
    }
    let roof = calc(&job(vec![a]));
    assert!(roof.geos[0].error.is_none());
    let exact = 13.0 * 9.0 / cos(45.0);
    if (roof.area - exact).abs() > 0.01 * exact {
        let k = kinds(&roof, 0);
        assert!(
            k.contains(&WarningKind::OverlappingFaces) || k.contains(&WarningKind::AreaMismatch),
            "area {} against {exact} with no warning: {k:?}",
            roof.area
        );
    }
}

// ------------------------------------------------------------ MATHC-001

/// MATHC-001: two hip roofs that touch, the second with a higher eave.
/// Where they are drawn, the join reports the lower roof's north-east hip
/// once as an oblique verge of 7.40 m and once more as a hip of 0.82 m
/// lying on its first 0.82 m; that result is said (`doubled_line`). The
/// product calculates a joined job that contradicts itself in another
/// frame (audit 2026-12-13 MATH-001/002, owner rule 2 of 2026-12-13): it
/// gives the same roof without the doubled stub.
#[test]
fn a_roof_line_lying_on_another_line_is_warned() {
    let low = hip("A", 0.0, 0.0, 10.0, 8.0, 40.0, 3.0);
    let high = hip("B", 10.0, 0.0, 10.0, 8.0, 40.0, 4.5);
    let stub = (0.5f64 * 0.5 * 2.0 + (0.5 * tan(40.0)).powi(2)).sqrt();
    let product = calc(&job(vec![low.clone(), high.clone()]));
    let roof = calc_as_drawn(&job(vec![low.clone(), high]));
    // The product: no line twice, the hip less the stub, the rest equal.
    assert!(product.geos.iter().all(|g| g.error.is_none()));
    assert_eq!(kinds(&product, 0), vec![]);
    assert_eq!(kinds(&product, 1), vec![]);
    near(
        "hips without the stub",
        product.line("G"),
        roof.line("G") - stub,
        0.02,
    );
    near("oblique verge", product.line("OS"), roof.line("OS"), 1e-6);
    near("area", product.area, roof.area, 1e-6);
    // As drawn: the doubled piece is said.
    assert!(roof.geos.iter().all(|g| g.error.is_none()));
    // Two hip roofs have no verge: where the result has one, it must warn.
    let verge = roof.line("OS") + roof.line("OL") + roof.line("OR");
    if verge > 0.05 {
        let w = roof.geos[0]
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::DoubledLine)
            .unwrap_or_else(|| panic!("verge {verge} m, no warning: {:?}", kinds(&roof, 0)));
        // The hip stub from the wall corner (10, 8) to the eave corner
        // (10.5, 8.5): 0.5 in x and y, rising 0.5 tan 40°.
        near("doubled length", w.value, stub, 0.02);
    }
    // The lower roof alone has every line once.
    let roof = calc(&job(vec![low]));
    assert_eq!(kinds(&roof, 0), vec![]);
}

// ------------------------------------------------------------ MATHC-002

/// MATHC-002: the calculation works in single precision on the plan's own
/// coordinates. Since round 3 every group of buildings is calculated in
/// its own frame (from its lowest corner), so a 10 × 8 m hip roof
/// (99 / cos 40° = 129.24 m²) gives the closed form wherever it lies and
/// nothing is said (round 4 UX-306: the notice was false 2.5 km out). The
/// notice stays for a group whose own extent reaches 2.5 km, where the
/// precision is lost in its own frame; `value` is that extent.
#[test]
fn a_building_far_from_the_origin_is_warned() {
    for d in [0.0, 500.0, 2000.0, 2500.0, 30_000.0, 70_000.0] {
        let roof = calc(&job(vec![hip("A", d, d, 10.0, 8.0, 40.0, 3.0)]));
        assert!(roof.geos[0].error.is_none(), "{d}");
        near("area", roof.area, 11.0 * 9.0 / cos(40.0), 0.05);
        assert_eq!(kinds(&roof, 0), vec![], "{d} m out");
    }
    // Two buildings 3 km apart are two groups, each in its own frame.
    let roof = calc(&job(vec![
        hip("A", 0.0, 0.0, 10.0, 8.0, 40.0, 3.0),
        hip("B", 3000.0, 0.0, 10.0, 8.0, 40.0, 3.0),
    ]));
    assert_eq!(kinds(&roof, 0), vec![]);
    assert_eq!(kinds(&roof, 1), vec![]);
    // A building 2.6 km long spans the limit in its own frame, wherever
    // it lies.
    for d in [0.0, 30_000.0] {
        let roof = calc(&job(vec![hip("A", d, d, 2600.0, 8.0, 40.0, 3.0)]));
        let w = roof.geos[0]
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::FarFromOrigin)
            .unwrap_or_else(|| panic!("{d} m out: {:?}", kinds(&roof, 0)));
        near("extent", w.value, 2600.0, 1e-6);
    }
}

// ------------------------------------------------- MATHC-003, HUNTC-004

/// MATHC-003: every eave at 100 m, the calculation's own top level: it
/// closes every face empty and reports success with 0 m². The result
/// stays; the building says that its roof has no area.
#[test]
fn a_roof_the_calculation_closes_empty_is_warned() {
    for eave in [100.0, 99.995, 100.006] {
        let roof = calc(&job(vec![hip("A", 0.0, 0.0, 10.0, 8.0, 40.0, eave)]));
        let g = &roof.geos[0];
        if g.error.is_none() && roof.area.abs() < 0.005 {
            assert!(
                kinds(&roof, 0).contains(&WarningKind::NoRoofArea),
                "eave {eave}: 0 m2 with {:?}",
                kinds(&roof, 0)
            );
        }
    }
    // An ordinary roof has an area and no such warning.
    let roof = calc(&job(vec![hip("A", 0.0, 0.0, 10.0, 8.0, 40.0, 3.0)]));
    assert_eq!(kinds(&roof, 0), vec![]);
}

/// HUNTC-004: a chimney typed in centimetres (90 × 90 m) or a roof opening
/// drawn around the whole roof takes every face away. The roof calculates
/// with 0 m²; it must say so.
#[test]
fn a_chimney_or_opening_that_takes_the_whole_roof_is_warned() {
    let house = hip("A", 0.0, 0.0, 10.0, 8.0, 35.0, 3.0);
    let mut p = job(vec![house.clone()]);
    p.chimneys.push(square(-40.0, -40.0, 90.0, 90.0, 7.0));
    let roof = calc(&p);
    assert!(roof.geos[0].error.is_none());
    near("area", roof.area, 0.0, 0.005);
    assert!(
        kinds(&roof, 0).contains(&WarningKind::NoRoofArea),
        "chimney: {:?}",
        kinds(&roof, 0)
    );
    let mut p = job(vec![house]);
    p.roof_openings.push(square(-1.0, -1.0, 12.0, 10.0, 0.0));
    let roof = calc(&p);
    assert!(roof.geos[0].error.is_none());
    assert!(
        kinds(&roof, 0).contains(&WarningKind::NoRoofArea),
        "opening: {:?}",
        kinds(&roof, 0)
    );
}

// ------------------------------------------------------------- MATH-003

/// MATH-003: objects on top of each other are each deducted in full. The
/// figures stay (a window is its width × height, as the reference deducts
/// it); the building says that objects overlap.
#[test]
fn objects_on_top_of_each_other_are_warned() {
    let house = || job(vec![gable("A", 0.0, 0.0, 12.0, 8.0, 40.0, 3.0)]);
    let overlap = |roof: &Roof| {
        roof.geos[0]
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::ObjectsOverlap)
            .map(|w| w.value)
    };
    // Two windows on one spot.
    let mut p = house();
    p.windows = vec![
        RoofWindow {
            x: 5.0,
            y: 1.0,
            width: 1.0,
            height: 1.0,
        };
        2
    ];
    assert_eq!(overlap(&calc(&p)), Some(1.0), "two windows");
    // Two chimneys overlapping by a quarter.
    let mut p = house();
    p.chimneys = vec![
        square(5.0, 1.0, 1.0, 1.0, 7.0),
        square(5.5, 1.5, 1.0, 1.0, 7.0),
    ];
    assert_eq!(overlap(&calc(&p)), Some(1.0), "two chimneys");
    // A window on a chimney and an opening on the same chimney.
    let mut p = house();
    p.chimneys = vec![square(5.0, 1.0, 1.0, 1.0, 7.0)];
    p.roof_openings = vec![square(5.2, 1.2, 0.5, 0.5, 0.0)];
    p.windows = vec![RoofWindow {
        x: 5.5,
        y: 1.5,
        width: 0.6,
        height: 0.6,
    }];
    assert_eq!(overlap(&calc(&p)), Some(3.0), "window, chimney, opening");
    // The same dormer twice.
    let mut p = house();
    let mut d = default_params(DormerKind::Gable, Point2::new(5.0, 1.0), 0.0, 5.0);
    d.width = 2.0;
    p.dormers = vec![build_dormer(&d); 2];
    assert_eq!(overlap(&calc(&p)), Some(1.0), "two dormers");
    // Objects side by side: nothing.
    let mut p = house();
    p.chimneys = vec![
        square(5.0, 1.0, 1.0, 1.0, 7.0),
        square(7.0, 1.0, 1.0, 1.0, 7.0),
    ];
    p.windows = vec![RoofWindow {
        x: 2.0,
        y: 1.5,
        width: 0.8,
        height: 1.0,
    }];
    assert_eq!(kinds(&calc(&p), 0), vec![], "side by side");
}

// ------------------------------------------------------------- MATH-004

/// MATH-004: a dormer whose roof misses its host face before the ridge is
/// cut with the face's plane continued past the ridge (cheeks at 85°: the
/// dormer's ridge at 16.4 m over a house ridge at 6.78 m, 309 m² instead
/// of about 153). The figures stay; the building says that the dormer
/// rises above the roof.
#[test]
fn a_dormer_rising_above_the_roof_it_sits_on_is_warned() {
    let house = || job(vec![gable("A", 0.0, 0.0, 12.0, 8.0, 40.0, 3.0)]);
    let ridge = 3.0 + 4.5 * tan(40.0);
    let above = |roof: &Roof| {
        roof.geos[0]
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::DormerAboveRoof)
            .map(|w| w.value)
    };
    // Cheeks at 85°.
    let mut p = house();
    let mut d = default_params(DormerKind::Gable, Point2::new(5.0, 1.0), 0.0, 5.0);
    d.pitch_deg = 85.0;
    p.dormers = vec![build_dormer(&d)];
    let roof = calc(&p);
    if roof.geos[0].error.is_none() && roof.area > 160.0 {
        let v = above(&roof).unwrap_or_else(|| panic!("steep: {:?}", kinds(&roof, 0)));
        near("above the ridge", v, 5.0 + tan(85.0) - ridge, 0.05);
    }
    // A dormer whose eave is above the house's ridge.
    let mut p = house();
    let d = default_params(DormerKind::Gable, Point2::new(5.0, 1.0), 0.0, 8.0);
    p.dormers = vec![build_dormer(&d)];
    let roof = calc(&p);
    if roof.geos[0].error.is_none() && !kinds(&roof, 0).contains(&WarningKind::DormerOffRoof) {
        assert!(above(&roof).is_some(), "eave 8: {:?}", kinds(&roof, 0));
    }
    // An ordinary dormer (eave 5 m, ridge 6 m) stays below the ridge.
    let mut p = house();
    let d = default_params(DormerKind::Gable, Point2::new(5.0, 1.0), 0.0, 5.0);
    p.dormers = vec![build_dormer(&d)];
    let roof = calc(&p);
    assert!(roof.geos[0].error.is_none());
    assert_eq!(kinds(&roof, 0), vec![]);
}

// ------------------------------------------------------------ HUNTC-007

/// A 10 × 8 m building with every wall a gable, the front one clad: the
/// standard calculation cannot run on it and Tectora's own engine gives
/// it no face.
fn all_gables_clad(x0: f64) -> RoofPart {
    let mut a = block("Gables", x0, 0.0, 10.0, 8.0, [(G, 3.0, 0.5); 4]);
    a.edges[0].clad = true;
    a
}

/// HUNTC-007: such a building used to pass as a roof of 0 m² ("ok", no
/// error, the stored result could be taken). A roof that is not the
/// standard calculation's is shown only when it passes the self-check:
/// this one is an error.
#[test]
fn a_building_the_fallback_gives_no_roof_is_an_error_not_an_empty_roof() {
    let roof = calc(&job(vec![all_gables_clad(0.0)]));
    let g = &roof.geos[0];
    assert!(
        g.error.is_some(),
        "no error: {} faces, {:?}",
        g.faces.len(),
        kinds(&roof, 0)
    );
    assert!(g.faces.is_empty());
    // Tectora's own wording, nothing of the reference's.
    let e = g.error.as_ref().unwrap();
    assert!(e.code.is_none() && e.message.is_ascii(), "{e:?}");
}

/// HUNTC-007, several buildings: the building without a roof carries the
/// error and is named; the hip roof beside it keeps its roof, which is the
/// standard calculation's (it runs on that building alone).
#[test]
fn one_building_without_a_roof_leaves_the_others_theirs_and_says_so() {
    let house = hip("House", 30.0, 0.0, 10.0, 8.0, 40.0, 3.0);
    let roof = calc(&job(vec![house, all_gables_clad(0.0)]));
    let e = roof.geos[1]
        .error
        .as_ref()
        .expect("the gable box is an error");
    assert_eq!(e.parts, vec![1]);
    assert!(roof.geos[0].error.is_none());
    near("house area", roof.area, 11.0 * 9.0 / cos(40.0), 0.05);
    assert_eq!(kinds(&roof, 0), vec![]);
}

// ------------------------------------------------------- r1 MATH-004

/// r1 MATH-004: a roof window on the roof of a dormer lies within the
/// dormer in plan, and nothing is on top of anything.
#[test]
fn a_window_on_a_dormer_roof_does_not_overlap_the_dormer() {
    let mut p = job(vec![block(
        "A",
        0.0,
        0.0,
        12.0,
        8.0,
        [
            (40.0, 3.0, 0.0),
            (G, 3.0, 0.0),
            (40.0, 3.0, 0.0),
            (G, 3.0, 0.0),
        ],
    )]);
    let mut d = default_params(DormerKind::Gable, Point2::new(4.0, 1.0), 0.0, 4.0);
    d.width = 2.0;
    d.pitch_deg = 45.0;
    p.dormers = vec![build_dormer(&d)];
    p.windows = vec![RoofWindow {
        x: 4.2,
        y: 1.05,
        width: 0.6,
        height: 0.6,
    }];
    let roof = calc(&p);
    assert!(roof.geos[0].error.is_none());
    assert!(
        !kinds(&roof, 0).contains(&WarningKind::ObjectsOverlap),
        "{:?}",
        roof.geos[0].warnings
    );
    // The same dormer twice still is an overlap.
    p.dormers.push(p.dormers[0].clone());
    assert!(kinds(&calc(&p), 0).contains(&WarningKind::ObjectsOverlap));
}

// ------------------------------------------------ HUNT-003 (audit r1)

fn audit_job(name: &str) -> tectora_core::Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    tectora_core::Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn open_top(roof: &Roof, part: usize) -> f64 {
    roof.geos[part]
        .warnings
        .iter()
        .filter(|w| w.kind == WarningKind::RoofOpenTop)
        .map(|w| w.value)
        .sum()
}

fn break_notices(p: &tectora_core::Project, roof: &Roof) -> usize {
    tectora_core::notices::input_notices(p, &roof.geos)
        .iter()
        .filter(|n| n.kind == "break_above_ridge")
        .count()
}

/// Audit 2026-12-13 HUNT-003: a pitch break too steep to meet above (90°
/// on every wall, or 85° on a hip of 30 x 20 m) leaves the top of the
/// building's plan without roof. The roof says so, and is not told its
/// break "has no effect" (a roof without its top has no ridge).
#[test]
fn a_roof_that_does_not_close_at_the_top_says_so() {
    for name in ["h004_break90_hip", "h004_break85_hip20"] {
        let p = audit_job(name);
        let roof = calc(&p);
        let open = open_top(&roof, 0);
        assert!(open > 0.5, "{name}: {:?}", kinds(&roof, 0));
        assert_eq!(break_notices(&p, &roof), 0, "{name}");
        if name == "h004_break90_hip" {
            // The plan inside the 90° walls, 1 m up at 40° from the eave
            // line (the 13 x 9 m outline with overhang): about 10.6 x 6.6.
            let inset = 1.0 / tan(40.0);
            let want = (13.0 - 2.0 * inset) * (9.0 - 2.0 * inset);
            near("open plan", open, want, 0.5);
        }
    }
}

#[test]
fn a_hip_with_one_steep_break_closes() {
    let mut p = hip("H", 0.0, 0.0, 12.0, 8.0, 40.0, 3.0);
    p.edges[0].breaks = vec![PitchBreak {
        height: 4.0,
        pitch_deg: 90.0,
    }];
    let p = job(vec![p]);
    let roof = calc(&p);
    assert_eq!(open_top(&roof, 0), 0.0, "{:?}", kinds(&roof, 0));
}

#[test]
fn no_example_roof_is_open_at_the_top() {
    for ex in tectora_core::examples::EXAMPLES {
        let roof = calc(&ex.project());
        for g in 0..roof.geos.len() {
            assert_eq!(open_top(&roof, g), 0.0, "{}", ex.id);
        }
    }
}

/// Audit 2026-12-13 round 2 HUNT-104: a round roof of 48, 64 or 128
/// walls without any pitch break is complete and says nothing of a roof
/// open at the top (its many thin faces lost up to 3.1 m² of measured
/// cover); its area is the closed form of a pyramid over the eave
/// outline.
#[test]
fn a_round_roof_without_breaks_is_not_open_at_the_top() {
    for n in [48, 64, 128] {
        let p = pose::fixture("audit_r2", &format!("h104/round_roof_{n}_walls"));
        let roof = calc(&p);
        assert_eq!(open_top(&roof, 0), 0.0, "{n}: {:?}", kinds(&roof, 0));
        // Plan of the outline grown by the overhang d (convex): A + d P +
        // d² Σ tan(turn / 2).
        let pts: Vec<Point2> = p.parts[0].edges.iter().map(|e| e.start).collect();
        let k = pts.len();
        let (mut a, mut per, mut tans) = (0.0, 0.0, 0.0);
        for i in 0..k {
            let (p0, p1, p2) = (pts[i], pts[(i + 1) % k], pts[(i + 2) % k]);
            a += 0.5 * (p0.x * p1.y - p1.x * p0.y);
            per += p0.distance(p1);
            let t1 = (p1.y - p0.y).atan2(p1.x - p0.x);
            let t2 = (p2.y - p1.y).atan2(p2.x - p1.x);
            let turn = (t2 - t1).rem_euclid(std::f64::consts::TAU);
            tans += (turn / 2.0).tan();
        }
        let d = 0.4;
        let want = (a + d * per + d * d * tans) / cos(40.0);
        near(&format!("{n} walls"), roof.area, want, 0.05);
    }
}
