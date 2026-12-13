//! Buildings joined to each other: a building drawn inside another, a box
//! in the roof plane of the house, a lower garage against a house, and the
//! plan left without roof or the roof hidden in another building (audit of
//! 2026-11-15 and the follow-up of 2026-11-21). Figures are closed forms.

mod support;
use support::buildings::*;
use support::*;
use tectora_core::check::WarningKind;
use tectora_core::geom::Point2;
use tectora_core::model::{Chimney, RoofWindow};
use tectora_core::{Project, RoofPart};

fn all_kinds(roof: &Roof) -> Vec<WarningKind> {
    (0..roof.geos.len()).flat_map(|i| kinds(roof, i)).collect()
}

// ------------------------------------------------------------- MATH-008

/// MATH-008: a building drawn twice, the copy with a lower eave. The join
/// leaves the copy the strip under the first one's overhang (27.41 m²,
/// 26 m of eave more). The result stays; the copy says that it stands
/// inside another building.
#[test]
fn a_building_drawn_inside_another_one_is_warned() {
    let house = gable("House", 0.0, 0.0, 12.0, 8.0, 40.0, 3.0);
    let copy = gable("Copy", 0.0, 0.0, 12.0, 8.0, 40.0, 2.0);
    let roof = calc(&job(vec![house.clone(), copy]));
    assert!(roof.geos.iter().all(|g| g.error.is_none()));
    if !roof.geos[1].faces.is_empty() {
        assert!(
            kinds(&roof, 1).contains(&WarningKind::InsideAnother),
            "copy: {:?}",
            kinds(&roof, 1)
        );
    }
    // A smaller building inside the house, lower.
    let shed = gable("Shed", 2.0, 2.0, 4.0, 3.0, 30.0, 1.0);
    let roof = calc(&job(vec![house.clone(), shed]));
    let k = kinds(&roof, 1);
    assert!(
        roof.geos[1].error.is_some()
            || k.contains(&WarningKind::InsideAnother)
            || k.contains(&WarningKind::Covered),
        "shed inside: {k:?}"
    );
    // An annex against the house is not inside it.
    let annex = gable("Annex", 12.0, 2.0, 5.0, 4.0, 30.0, 2.5);
    let roof = calc(&job(vec![house, annex]));
    assert!(!all_kinds(&roof).contains(&WarningKind::InsideAnother));
}

// ------------------------------------------------------------ MATH2-009

/// MATH2-009: `roof_cases::joined_buildings_are_sound` checks that joined
/// buildings have faces and no warnings, nothing about the join itself.
/// Its first case, a lower garage against the side of a house (both
/// hipped), by closed forms: the garage's roof ends at the house wall
/// with a level flashing along its hip face and two short sloping ones,
/// the house's roof is whole, and two hip roofs have no verge and no
/// valley.
#[test]
fn a_lower_garage_against_a_house_is_joined_by_closed_forms() {
    let house = hip("House", 0.0, 0.0, 12.0, 8.0, 40.0, 5.0);
    let garage = hip("Garage", 12.0, 1.0, 6.0, 5.0, 30.0, 3.0);
    let roof = calc(&job(vec![house, garage]));
    assert!(roof.geos.iter().all(|g| g.error.is_none()));
    assert_eq!(all_kinds(&roof), vec![]);
    let area = |part: usize| roof.geos[part].faces.iter().map(|f| f.area).sum::<f64>();
    // The house: 13 x 9 m of plan at 40°.
    near("house area", area(0), 13.0 * 9.0 / cos(40.0), 0.02);
    // The garage: its 7 x 6 m less the 0.5 m strip behind the house wall.
    near(
        "garage area",
        area(1),
        (7.0 * 6.0 - 0.5 * 6.0) / cos(30.0),
        0.02,
    );
    // Eaves: the house's 44 m; the garage's east 6 m and 6.5 m each side.
    near("T", roof.line("T"), 44.0 + 6.0 + 2.0 * 6.5, 0.02);
    // Ridges: 13 - 9 and 7 - 6.
    near("F", roof.line("F"), 4.0 + 1.0, 0.02);
    // Flashing along the garage's west hip face, level, between the two
    // points where the side faces meet it (0.5 m in from each eave).
    near("WH", roof.line("WH"), 5.0, 0.02);
    // And up each side face from the eave to that point.
    near(
        "WS",
        roof.line("WS"),
        2.0 * slant(0.5, 0.5 * tan(30.0)),
        0.02,
    );
    // Hips: the house's four, the garage's two whole ones and the two
    // that start at the house wall.
    let whole = |half: f64, pitch: f64| slant(half * 2f64.sqrt(), half * tan(pitch));
    near(
        "G",
        roof.line("G"),
        4.0 * whole(4.5, 40.0) + 2.0 * whole(3.0, 30.0) + 2.0 * whole(2.5, 30.0),
        0.03,
    );
    for code in ["OL", "OR", "OS", "K", "P", "WV"] {
        assert_eq!(roof.line(code), 0.0, "{code} on two hip roofs");
    }
    // No crumb of a line.
    for l in roof.geos.iter().flat_map(|g| &g.lines) {
        assert!(l.length() >= 0.3, "a line of {} m: {l:?}", l.length());
    }
}

// ------------------------------------------------------- r1 MATH-002

/// A 10 × 8 m gable house (front and back eaves at 40°, eave 3 m,
/// overhang 0.5) with a 2 × `depth` m box on its front wall whose front is
/// an eave in the house's own plane and whose other walls are gables
/// without overhang (DACAD cases C60, C63).
fn box_in_the_roof_plane(depth: f64) -> Project {
    let house = gable("House", 0.0, 0.0, 10.0, 8.0, 40.0, 3.0);
    let b = block(
        "Box",
        4.0,
        0.0,
        2.0,
        depth,
        [
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.0),
            (G, 3.0, 0.0),
            (G, 3.0, 0.0),
        ],
    );
    job(vec![house, b])
}

/// r1 MATH-002: a box in the house's roof plane splits a face (another
/// material, a solar field); the job's area is the house alone
/// (11 · 9 / cos 40° = 129.24 m², DACAD's 129.2358). The box adds no
/// area, so it is not a building drawn inside another one.
#[test]
fn a_box_in_the_roof_plane_of_the_house_is_not_a_building_inside_another() {
    for depth in [1.0, 4.0] {
        let roof = calc(&box_in_the_roof_plane(depth));
        assert!(roof.geos.iter().all(|g| g.error.is_none()));
        near("job area", roof.area, 11.0 * 9.0 / cos(40.0), 0.01);
        assert!(
            !all_kinds(&roof).contains(&WarningKind::InsideAnother),
            "depth {depth}: {:?}",
            all_kinds(&roof)
        );
    }
}

// ------------------------------------------------------------ 2026-11-21

fn warned(roof: &Roof, part: usize, kind: WarningKind) -> f64 {
    roof.geos[part]
        .warnings
        .iter()
        .filter(|w| w.kind == kind)
        .map(|w| w.value)
        .sum()
}

/// Two pyramid roofs 8 x 8 m in a row, same pitch and eave: where they
/// are drawn, the join loses a fifth of the roof (179.3 m² where 17 x 9 m
/// of plan at 40° is 199.7 m²), and the plan left without roof is said.
/// The product calculates a joined job that contradicts itself in another
/// frame (audit 2026-12-13 MATH-001/002, owner rule 2 of 2026-12-13): the
/// whole roof, nothing lost.
#[test]
fn pyramid_roofs_in_a_row_say_the_plan_left_without_roof() {
    let pyramids = job(vec![
        hip("left", 0.0, 0.0, 8.0, 8.0, 40.0, 6.0),
        hip("right", 8.0, 0.0, 8.0, 8.0, 40.0, 6.0),
    ]);
    let product = calc(&pyramids);
    assert!(product.geos.iter().all(|g| g.error.is_none()));
    near("product area", product.area, 17.0 * 9.0 / cos(40.0), 1.0);
    for part in [0, 1] {
        assert_eq!(warned(&product, part, WarningKind::UncoveredPlan), 0.0);
    }
    // As drawn.
    let roof = calc_as_drawn(&pyramids);
    assert!(roof.geos.iter().all(|g| g.error.is_none()));
    let missing = 17.0 * 9.0 - roof.area * cos(40.0);
    assert!(missing > 10.0, "plan without roof {missing}");
    let said =
        warned(&roof, 0, WarningKind::UncoveredPlan) + warned(&roof, 1, WarningKind::UncoveredPlan);
    // At least what the area lacks (faces lying over each other in the
    // join make up part of the rest).
    assert!(
        said > missing - 0.05,
        "said {said}, the area lacks {missing}"
    );
}

/// A hipped annex with the house's eave height in front of it: where they
/// are drawn, each roof's overhang on the shared wall lies inside the
/// other building, under its roof, and is counted; said on both, about
/// 0.5 m x 4 m at 40° each. The product calculates a joined job that
/// contradicts itself in another frame (audit 2026-12-13 MATH-001/002,
/// owner rule 2 of 2026-12-13): 179.49 m², no roof hidden.
#[test]
fn an_annex_of_the_same_eave_says_the_roof_hidden_in_the_house() {
    let annex = job(vec![
        hip("house", 0.0, 0.0, 12.0, 8.0, 40.0, 4.0),
        hip("annex", 4.0, -4.0, 4.0, 4.0, 40.0, 4.0),
    ]);
    let product = calc(&annex);
    assert!(product.geos.iter().all(|g| g.error.is_none()));
    near("product area", product.area, 179.49, 0.02);
    for part in [0, 1] {
        assert_eq!(
            warned(&product, part, WarningKind::HiddenUnderNeighbour),
            0.0
        );
    }
    // As drawn.
    let roof = calc_as_drawn(&annex);
    assert!(roof.geos.iter().all(|g| g.error.is_none()));
    let strip = 0.5 * 4.0 / cos(40.0);
    for part in [0, 1] {
        let v = warned(&roof, part, WarningKind::HiddenUnderNeighbour);
        assert!(
            v > 0.8 * strip && v < 1.3 * strip,
            "part {part}: hidden {v}, strip {strip}"
        );
    }
    // The lower garage of MATH2-009 has none: its join ends its roof at
    // the house wall.
    let garage = calc(&job(vec![
        hip("House", 0.0, 0.0, 12.0, 8.0, 40.0, 5.0),
        hip("Garage", 12.0, 1.0, 6.0, 5.0, 30.0, 3.0),
    ]));
    for g in &garage.geos {
        assert!(g.warnings.is_empty(), "{:?}", g.warnings);
    }
}

/// A cross gable drawn as two overlapping buildings, the wing's roof
/// running into the house's: nothing is hidden, so nothing is said
/// (review 2026-11-21 MATH-001, the mean of a concave piece's corners lay
/// outside it).
#[test]
fn a_cross_gable_drawn_as_two_buildings_hides_no_roof() {
    let mut house = block("House", 0.0, 0.0, 12.0, 8.0, [(40.0, 4.0, 0.5); 4]);
    let mut wing = block("Wing", 4.0, -4.0, 4.0, 8.0, [(40.0, 4.0, 0.5); 4]);
    for i in [1, 3] {
        house.edges[i].pitch_deg = 90.0;
        house.edges[i].overhang = 0.3;
    }
    for i in [0, 2] {
        wing.edges[i].pitch_deg = 90.0;
        wing.edges[i].overhang = 0.3;
    }
    let roof = calc(&job(vec![house, wing]));
    assert!(roof.geos.iter().all(|g| g.error.is_none()));
    for part in [0, 1] {
        assert_eq!(
            warned(&roof, part, WarningKind::HiddenUnderNeighbour),
            0.0,
            "{:?}",
            roof.geos[part].warnings
        );
    }
}

/// A clockwise 0.5 m strip lying across another building: whatever its
/// faces do, the roof hidden in the other building is never more than the
/// strip's roof counts (bug hunt 2026-11-21 BUG-5: 20.35 m² said of
/// 12.48 m²).
#[test]
fn no_more_roof_is_said_hidden_than_the_building_counts() {
    let walls = |name: &str, pts: [(f64, f64, f64, f64, f64); 4]| RoofPart {
        height: None,
        name: name.into(),
        edges: pts
            .iter()
            .map(|&(x, y, p, h, o)| edge(x, y, p, h, o))
            .collect(),
    };
    let roof = calc(&job(vec![
        walls(
            "P",
            [
                (-0.37, -0.118, 90.0, 4.2, 0.5),
                (9.63, -0.118, 5.0, 4.2, 0.5),
                (9.63, 4.882, 5.0, 4.2, 0.5),
                (-0.37, 4.882, 90.0, 4.2, 0.5),
            ],
        ),
        walls(
            "Q",
            [
                (0.514, 1.989, 90.0, 4.2, 1.2),
                (10.514, 1.989, 90.0, 4.2, 1.2),
                (10.514, 1.489, 5.0, 4.21, 1.2),
                (0.514, 1.489, 5.0, 4.2, 1.2),
            ],
        ),
    ]));
    for (part, g) in roof.geos.iter().enumerate() {
        let counted: f64 = g
            .faces
            .iter()
            .filter(|f| f.edge != usize::MAX)
            .map(|f| f.area)
            .sum();
        let said = warned(&roof, part, WarningKind::HiddenUnderNeighbour);
        assert!(
            said <= counted + 1e-9,
            "part {part}: {said} said hidden of {counted}"
        );
    }
}

/// Two overlapping gables of one eave, with a chimney (or a tower's
/// shaft) standing where the second roof runs under the first: the join
/// books the hidden piece as part of the object's cut, so it is already
/// out of the area and nothing hidden is counted (release audit
/// 2026-11-28 MATH-002: 17.45 m² was said hidden and the user was told to
/// set an overhang to 0).
#[test]
fn a_chimney_or_shaft_over_a_hidden_piece_says_nothing_is_hidden() {
    let a = block(
        "A",
        0.0,
        0.0,
        12.0,
        8.0,
        [
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.5),
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.5),
        ],
    );
    let b = block(
        "B",
        8.0,
        3.0,
        8.0,
        6.0,
        [
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.5),
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.5),
        ],
    );
    let plain = calc(&job(vec![a.clone(), b.clone()]));
    let mut with_chimney = job(vec![a.clone(), b.clone()]);
    with_chimney.chimneys.push(Chimney {
        corners: vec![
            Point2::new(7.6, 2.6),
            Point2::new(8.8, 2.6),
            Point2::new(8.8, 3.8),
            Point2::new(7.6, 3.8),
        ],
        height: 9.0,
    });
    let mut with_tower = job(vec![a, b]);
    with_tower.towers = serde_json::from_value(serde_json::json!([{
        "center": {"x": 8.2, "y": 3.2}, "shape": "circle", "width": 1.6,
        "base_height": 12.0, "tiers": [{"rise": 3.0, "top_width": 0.0}]
    }]))
    .unwrap();
    let area = |r: &Roof, i: usize| r.geos[i].faces.iter().map(|f| f.area).sum::<f64>();
    for (what, p) in [("chimney", with_chimney), ("tower", with_tower)] {
        let roof = calc(&p);
        assert!(roof.geos.iter().all(|g| g.error.is_none()), "{what}");
        // The hidden piece is out of B's area with and without the object.
        assert!(
            (area(&roof, 1) - area(&plain, 1)).abs() < 0.05,
            "{what}: B {} vs {}",
            area(&roof, 1),
            area(&plain, 1)
        );
        let (got, want) = (
            warned(&roof, 1, WarningKind::HiddenUnderNeighbour),
            warned(&plain, 1, WarningKind::HiddenUnderNeighbour),
        );
        assert!(
            (got - want).abs() < 0.05,
            "{what}: hidden {got}, without the object {want}: {:?}",
            roof.geos[1].warnings
        );
    }
}

/// A roof window or a hole elsewhere on the face neither shrinks nor hides
/// the roof that lies under a neighbour: only a cut over the hidden piece
/// takes it out (review 2026-11-30 MATH-001 / TEST-001: a 1.5 x 1.6 m
/// window 3 m away removed the warning while the piece still counted).
/// The hidden piece exists where the job is drawn; the product calculates
/// this joined job in another frame (audit 2026-12-13 MATH-001/002) and
/// hides nothing, with or without the objects.
#[test]
fn a_window_or_hole_away_from_a_hidden_piece_keeps_its_figure() {
    let hip = |name: &str, x0: f64, y0: f64, w: f64, d: f64| {
        block(name, x0, y0, w, d, [(40.0, 4.0, 0.5); 4])
    };
    let plain = job(vec![
        hip("house", 0.0, 0.0, 12.0, 8.0),
        hip("annex", 4.0, -4.0, 4.0, 4.0),
    ]);
    let want = warned(&calc_as_drawn(&plain), 0, WarningKind::HiddenUnderNeighbour);
    assert!(want > 1.0, "the plain annex job hides {want} m2");
    let mut cases = Vec::new();
    for (w, h) in [(0.78, 1.18), (1.5, 1.6)] {
        let mut p = plain.clone();
        p.windows.push(RoofWindow {
            x: 9.0,
            y: 1.0,
            width: w,
            height: h,
        });
        cases.push((format!("window {w} x {h}"), p));
    }
    let mut p = plain.clone();
    p.roof_openings.push(Chimney {
        corners: vec![
            Point2::new(9.2, 0.6),
            Point2::new(10.4, 0.6),
            Point2::new(10.4, 1.8),
            Point2::new(9.2, 1.8),
        ],
        height: 0.0,
    });
    cases.push(("hole".into(), p));
    assert_eq!(
        warned(&calc(&plain), 0, WarningKind::HiddenUnderNeighbour),
        0.0
    );
    for (what, p) in cases {
        let got = warned(&calc_as_drawn(&p), 0, WarningKind::HiddenUnderNeighbour);
        assert!(
            (got - want).abs() < 0.05,
            "{what}: hidden {got}, plain {want}"
        );
        let product = warned(&calc(&p), 0, WarningKind::HiddenUnderNeighbour);
        assert_eq!(product, 0.0, "{what}: the product hides {product}");
    }
}
