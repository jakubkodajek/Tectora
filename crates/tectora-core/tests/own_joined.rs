//! The own roof core (`tectora_core::own`, ADR-0013) on the joined path:
//! roofs with objects, several buildings and dormers, where the join
//! (`tectora_roof::join`) and the adapter put the result together. Each
//! expected value is derived by hand in the test's comment; nothing is
//! taken from the own core or from the port.

mod support;
use std::collections::BTreeMap;

use support::*;
use tectora_core::geom::Point2;
use tectora_core::model::Chimney;
use tectora_core::own::generate_project;

/// Line totals by DACAD code.
fn codes(p: &tectora_core::Project) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for g in generate_project(p).expect("the own core calculates the roof") {
        for l in &g.lines {
            *out.entry(l.dacad_code().to_string()).or_default() += l.length();
        }
    }
    out.retain(|_, v| *v > 1e-9);
    out
}

/// `p` mirrored in the plane `x = 0`, its walls given the other way round
/// so that the building stays on their left.
fn mirrored(p: &tectora_core::Project) -> tectora_core::Project {
    let mut q = p.clone();
    for part in &mut q.parts {
        let n = part.edges.len();
        let starts: Vec<Point2> = part
            .edges
            .iter()
            .map(|e| Point2::new(-e.start.x, e.start.y))
            .collect();
        let mut edges = Vec::with_capacity(n);
        for i in (0..n).rev() {
            let mut e = part.edges[i].clone();
            e.start = starts[(i + 1) % n];
            edges.push(e);
        }
        part.edges = edges;
    }
    for c in &mut q.chimneys {
        for v in &mut c.corners {
            v.x = -v.x;
        }
    }
    q
}

/// MODEL-019, MODEL-012: the minimal case the mirror property found. A
/// rectangle of 12.6139 by 13.9971 m, eaves at 2 m: south at 13.07° without
/// overhang, east at 10° with 0.3405 m, north a gable, west at 61.71° with
/// 0.5285 m. A chimney turned by about 2.26° stands in the east plane,
/// whose height `2 + (12.9544 - x)·tan 10°` depends on `x` alone.
///
/// Its side from (6.40654, 6.73057) to (6.43904, 7.55263) runs 0.03250 m
/// across the slope, so it rises `0.03250·tan 10° = 5.73 mm` > `FLAT_RISE`
/// (5 mm) over its 0.8227 m: a sloped line, `WS`, and so is the opposite
/// side (the same run in `x`). The two long sides run along the slope: `WS`.
/// So `WS` = 2·0.82270 + 2·1.10060 m (each side's length in space, its plan
/// length with that rise) and no `WV`, mirrored or not. Before, the side
/// was named piece by piece where the join had cut the face under it, and
/// a piece of 0.6821 m rising 4.8 mm was booked `WV` in one pose only.
#[test]
fn a_chimney_side_is_named_by_the_whole_side_in_every_pose() {
    let mut p = project(vec![
        edge(0.0, 0.0, 13.068138057375851, 2.0, 0.0),
        edge(12.613885233748698, 0.0, 10.0, 2.0, 0.3405240774469601),
        edge(12.613885233748698, 13.997112253070878, 90.0, 2.0, 0.0),
        edge(
            0.0,
            13.997112253070878,
            61.70734973678968,
            2.0,
            0.5284673268438655,
        ),
    ]);
    let corners = [
        (6.406539768460695, 6.7305742296908075),
        (6.439041322283245, 7.552628206994844),
        (5.3559652817047105, 7.595449791949916),
        (5.32346372788216, 6.7733958146458795),
    ];
    p.chimneys.push(Chimney {
        corners: corners.iter().map(|&(x, y)| Point2::new(x, y)).collect(),
        height: 9.0,
    });
    let t = tan(10.0);
    // Each side in space: its plan length and its rise in the east plane.
    let side = |i: usize| {
        let ((ax, ay), (bx, by)) = (corners[i], corners[(i + 1) % 4]);
        let run = (bx - ax).hypot(by - ay);
        run.hypot((bx - ax) * t)
    };
    let rise = (corners[1].0 - corners[0].0) * t;
    assert!(rise.abs() > 0.005 && rise.abs() < 0.006, "rise {rise}");
    let ws: f64 = (0..4).map(side).sum();
    for (name, q) in [("as drawn", p.clone()), ("mirrored", mirrored(&p))] {
        let got = codes(&q);
        assert!(
            (got.get("WS").copied().unwrap_or(0.0) - ws).abs() <= 1e-6,
            "{name}: WS {:?}, want {ws}",
            got.get("WS")
        );
        assert!(!got.contains_key("WV"), "{name}: WV {:?}", got.get("WV"));
        assert!(!got.contains_key("WH"), "{name}: WH {:?}", got.get("WH"));
    }
}

/// MODEL-020, MODEL-015: a house of 10 by 8 m, eaves south and north at
/// 30° and 3 m without overhang, gables east and west; its south plane is
/// `z = 3 + y·tan 30°`. A shed dormer 2 m wide with its front at y = 2 and
/// its eave at 4.5 m, 0.345 m above that plane (`3 + 2·tan 30° = 4.155`).
///
/// At 30° its plane `4.5 + (y - 2)·tan 30°` stays 0.345 m above the south
/// plane everywhere: it never comes down to it, and its walls have no back.
/// Refused by name (the own core ran it on to the gable that closes the
/// adapter's walls, 50 m behind the house). At 15° the two planes meet
/// where `4.5 + (y - 2)·tan 15° = 3 + y·tan 30°`, at
/// `y = (1.5 - 2·tan 15°) / (tan 30° - tan 15°) = 3.115` m, short of the
/// ridge at y = 4: that dormer is calculated.
#[test]
fn a_dormer_whose_roof_never_comes_down_to_the_roof_is_refused() {
    use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
    use tectora_core::own::OwnError;
    let house = |pitch: f64| {
        let mut p = rect(
            10.0,
            8.0,
            [
                (30.0, 3.0, 0.0),
                (90.0, 3.0, 0.0),
                (30.0, 3.0, 0.0),
                (90.0, 3.0, 0.0),
            ],
        );
        let mut d = default_params(DormerKind::Shed, Point2::new(4.0, 2.0), 0.0, 4.5);
        d.width = 2.0;
        d.front_pitch_deg = pitch;
        d.side_overhang = 0.0;
        p.dormers.push(build_dormer(&d));
        p
    };
    let meet = (1.5 - 2.0 * tan(15.0)) / (tan(30.0) - tan(15.0));
    assert!(meet > 2.0 && meet < 4.0, "{meet}");
    assert!(generate_project(&house(15.0)).is_ok());
    assert_eq!(
        generate_project(&house(30.0)).err(),
        Some(OwnError::NotCovered(
            "a dormer whose roof never comes down to the roof it stands on"
        ))
    );
}

/// MODEL-019: a roof window that lies inside a chimney lies on no face,
/// since the chimney took the roof there: it is no window. A hip roof of
/// 10 by 6 m at 45° from eaves at 0 without overhang has `60·√2` m²; a
/// chimney over (4, 1) to (5, 2), in the south plane, takes `√2`. A
/// window of 0.3 by 0.3 m (in the roof plane) with its corner at
/// (4.3, 1.3) lies wholly inside the chimney (0.3/√2 up the slope in
/// plan): the roof keeps `59·√2` and lists no window. The same window at
/// (6, 1), clear of the chimney on the south plane, takes `0.09` m².
#[test]
fn a_window_inside_a_chimney_deducts_nothing() {
    use tectora_core::model::RoofWindow;
    use tectora_core::roof::OpeningKind;
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    p.chimneys.push(Chimney {
        corners: vec![
            Point2::new(4.0, 1.0),
            Point2::new(5.0, 1.0),
            Point2::new(5.0, 2.0),
            Point2::new(4.0, 2.0),
        ],
        height: 9.0,
    });
    let s = 2f64.sqrt();
    let area = |p: &tectora_core::Project| -> (f64, usize, usize) {
        let geos = generate_project(p).expect("the own core calculates the roof");
        (
            geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum(),
            geos.iter()
                .flat_map(|g| &g.openings)
                .filter(|o| o.kind == OpeningKind::Window)
                .count(),
            geos.iter().map(|g| g.window_cuts.len()).sum(),
        )
    };
    let window = |x: f64, y: f64| RoofWindow {
        x,
        y,
        width: 0.3,
        height: 0.3,
    };
    let mut inside = p.clone();
    inside.windows.push(window(4.3, 1.3));
    let (a, listed, cuts) = area(&inside);
    assert!((a - 59.0 * s).abs() <= 1e-6, "inside: area {a}");
    assert_eq!((listed, cuts), (0, 0), "inside: a window is listed");
    let mut beside = p.clone();
    beside.windows.push(window(6.0, 1.0));
    let (a, listed, cuts) = area(&beside);
    assert!((a - (59.0 * s - 0.09)).abs() <= 1e-6, "beside: area {a}");
    assert_eq!((listed, cuts), (1, 1), "beside: the window");
}

/// The T-shaped house of `figure_cases.rs` (`t_house`): a house of 15 by
/// 5 m (y 2.5 to 7.5) with eaves north and south at 40° and 5 m, gables
/// east and west, and a wing of 5 by 2.5 m in front (x 5 to 10) with its
/// eave at `front` and gables; every overhang 0.5 m.
fn t_house(front: f64) -> tectora_core::Project {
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
    project(
        pts.iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                edge(
                    x,
                    y,
                    if i % 2 == 1 { 90.0 } else { 40.0 },
                    if i == 0 { front } else { 5.0 },
                    0.5,
                )
            })
            .collect(),
    )
}

/// MODEL-017: on `t_house(2.9)` the wing's plane, `2.9 + (y + 0.5)·tan 40°`,
/// lies under the house's south overhang, `5 + (y - 2)·tan 40°`, by
/// `5 - 2.9 - 2.5·tan 40° = 2.3 mm` (1.8 mm square to them): one plane as
/// drawn. The wing stops at the house's eave line y = 2, which is no line
/// there; the house overhang roofs the strip over it once.
///
/// Plan: the house's eave outline 16 by 6 m (96 m²) and the wing's from
/// y = -0.5 to 2 over x 4.5 to 10.5 (15 m²): area `111 / cos 40°`. Eaves:
/// the wing's 6 m, the house's north 16 m and south 5 + 5 m beside the
/// wing; no `WV`. Verges: the wing's two of plan 2.5 m rising
/// `2.5·tan 40°` and the house's four of plan 3 m (eave line to ridge).
/// Three faces. With the wing's eave at 2.0 its plane is 0.9 m below the
/// overhang: it runs under it to the wall (`WV` 6 m along the wall line
/// over x 4.5 to 10.5), both surfaces count (`114 / cos 40°`) and the
/// house's south eave is 16 m. A chimney on the ridge only adds its own
/// lines either way.
#[test]
fn a_wing_plane_millimetres_under_the_house_overhang_is_one_plane_with_it() {
    let (t, c) = (tan(40.0), cos(40.0));
    let total = |p: &tectora_core::Project| -> (f64, usize) {
        let geos = generate_project(p).expect("the own core calculates the roof");
        (
            geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum(),
            geos.iter().map(|g| g.faces.len()).sum(),
        )
    };
    let verges = 2.0 * 2.5f64.hypot(2.5 * t) + 4.0 * 3.0f64.hypot(3.0 * t);
    let near = |what: &str, got: Option<&f64>, want: f64| {
        let got = got.copied().unwrap_or(0.0);
        assert!((got - want).abs() <= 1e-6, "{what}: {got}, want {want}");
    };
    let drawn = t_house(2.9);
    let got = codes(&drawn);
    near("2.9: T", got.get("T"), 6.0 + 16.0 + 10.0);
    near("2.9: WV", got.get("WV"), 0.0);
    near("2.9: OL + OR", Some(&(got["OL"] + got["OR"])), verges);
    near("2.9: F", got.get("F"), 16.0);
    let (area, faces) = total(&drawn);
    near("2.9: area", Some(&area), 111.0 / c);
    assert_eq!(faces, 3);
    let under = t_house(2.0);
    let got = codes(&under);
    near("2.0: T", got.get("T"), 6.0 + 16.0 + 16.0);
    near("2.0: WV", got.get("WV"), 6.0);
    near("2.0: area", Some(&total(&under).0), 114.0 / c);
    // With a chimney 0.6 m square across the ridge the roof's own lines
    // stay: the ridge loses 0.6 m, and nothing else changes but the
    // chimney's two `WV` and four `WS`.
    for front in [2.9, 2.0] {
        let mut p = t_house(front);
        p.chimneys.push(Chimney {
            corners: vec![
                Point2::new(12.0, 4.7),
                Point2::new(12.6, 4.7),
                Point2::new(12.6, 5.3),
                Point2::new(12.0, 5.3),
            ],
            height: 9.0,
        });
        let (bare, with) = (codes(&t_house(front)), codes(&p));
        for code in ["T", "OL", "OR", "WH"] {
            near(
                &format!("{front} with the chimney: {code}"),
                with.get(code),
                bare.get(code).copied().unwrap_or(0.0),
            );
        }
        near(&format!("{front}: F"), with.get("F"), 16.0 - 0.6);
        near(
            &format!("{front}: WV"),
            with.get("WV"),
            bare.get("WV").copied().unwrap_or(0.0) + 1.2,
        );
        near(&format!("{front}: WS"), with.get("WS"), 4.0 * 0.3 / c);
    }
}

/// MODEL-018: a house A of 10 by 6 m, eaves south and north at 45° and
/// 4 m with 0.3 m overhang, gables east and west; and a wing B of 5 by
/// 6 m (x 3 to 8) north of it, its south wall on A's north wall line
/// y = 6, its eaves south, east and west at 45° and `h` with 0.5 m
/// overhang, a gable north. A's north plane is `4 + (6.3 - y)`, B's
/// south plane `h + (y - 5.5)`: they meet at `y = 7.9 - h / 2`.
///
/// With `h = 3.796` that is y = 6.002, 2 mm beyond A's wall, at
/// z = 4.298; B's plane is at 4.296 on the wall line, 2.8 mm from that
/// line in space. The strip of B under A's overhang between them is
/// narrower than drawn: A ends on B's roof in a gutter, where B's hips
/// (from its eave corners (2.5, 5.5) and (8.5, 5.5) at 45°) are at that
/// height, x = 2.5 + 0.502 to 8.5 - 0.502: `S` = 4.996 m and no `WH`.
/// B's south face is the triangle from that gutter to its hips' meeting
/// point (5.5, 8.5): `4.996 · 2.498 / 2 · √2` m². With `h = 3.788` the
/// two lie 6 mm apart in plan and in height (y = 6.006, z = 4.294 and
/// 4.288): built as drawn, the gutter from x = 2.5 + 0.506 to
/// 8.5 - 0.506 (4.988 m) and B's rear abutment on A's wall of 5 m.
#[test]
fn a_gutter_millimetres_beside_a_rear_abutment_is_one_line() {
    use tectora_core::RoofPart;
    let job = |h: f64| {
        let mut p = tectora_core::Project::new("side by side");
        let part = |name: &str, edges| RoofPart {
            height: None,
            name: name.into(),
            edges,
        };
        p.parts.push(part(
            "A",
            vec![
                edge(0.0, 0.0, 45.0, 4.0, 0.3),
                edge(10.0, 0.0, 90.0, 4.0, 0.3),
                edge(10.0, 6.0, 45.0, 4.0, 0.3),
                edge(0.0, 6.0, 90.0, 4.0, 0.3),
            ],
        ));
        p.parts.push(part(
            "B",
            vec![
                edge(3.0, 6.0, 45.0, h, 0.5),
                edge(8.0, 6.0, 45.0, h, 0.5),
                edge(8.0, 12.0, 90.0, h, 0.0),
                edge(3.0, 12.0, 45.0, h, 0.5),
            ],
        ));
        p
    };
    let near = |what: &str, got: Option<&f64>, want: f64| {
        let got = got.copied().unwrap_or(0.0);
        assert!((got - want).abs() <= 1e-6, "{what}: {got}, want {want}");
    };
    let close = job(3.796);
    let got = codes(&close);
    near("2 mm: S", got.get("S"), 4.996);
    near("2 mm: WH", got.get("WH"), 0.0);
    let geos = generate_project(&close).expect("the own core calculates the roof");
    let south: f64 = geos[1]
        .faces
        .iter()
        .filter(|f| f.edge == 0)
        .map(|f| f.area)
        .sum();
    near(
        "2 mm: B's south face",
        Some(&south),
        4.996 * 2.498 / 2.0 * 2f64.sqrt(),
    );
    let apart = codes(&job(3.788));
    near("6 mm: S", apart.get("S"), 6.0 - 2.0 * 0.506);
    near("6 mm: WH", apart.get("WH"), 5.0);
}

/// MODEL-025: a face is reported with the wall it rises from, also where
/// two walls in line share its plane. A house 10 × 6 m, eaves at 3 m and
/// 30°, no overhang, with a notch 2 m wide and 1 m deep in its front:
/// walls 1 (x 0..4) and 5 (x 6..10) stand on y = 0, wall 3 at the back of
/// the notch on y = 1, the notch's sides and the ends are gables. Walls 1
/// and 5 have one plane, `z = 3 + y·tan 30°`; wall 3's plane lies
/// `tan 30°` below it, parallel, so beside the notch the front plane ends
/// in a step on x = 4 and x = 6 and the ridge with the back plane runs at
/// y = 3. The front plane is two faces, each 4 m by 3 m in plan,
/// 12 / cos 30° = 13.8564 m² each: the one over x 0..4 is wall 1's, the
/// one over x 6..10 is wall 5's, as the breakdown names them.
#[test]
fn a_plane_two_walls_in_line_share_names_each_face_by_its_own_wall() {
    let mut p = tectora_core::Project::new("notch");
    p.parts.push(tectora_core::RoofPart {
        height: None,
        name: "A".into(),
        edges: vec![
            edge(0.0, 0.0, 30.0, 3.0, 0.0),
            edge(4.0, 0.0, 90.0, 3.0, 0.0),
            edge(4.0, 1.0, 30.0, 3.0, 0.0),
            edge(6.0, 1.0, 90.0, 3.0, 0.0),
            edge(6.0, 0.0, 30.0, 3.0, 0.0),
            edge(10.0, 0.0, 90.0, 3.0, 0.0),
            edge(10.0, 6.0, 30.0, 3.0, 0.0),
            edge(0.0, 6.0, 90.0, 3.0, 0.0),
        ],
    });
    let want = 12.0 / 30f64.to_radians().cos();
    let geos = generate_project(&p).expect("the own core calculates the roof");
    let front: Vec<(usize, f64, f64, f64)> = geos[0]
        .faces
        .iter()
        .filter(|f| f.polygon.iter().all(|v| v[1] <= 3.0 + 1e-9))
        .filter(|f| f.polygon.iter().any(|v| v[1].abs() <= 1e-9))
        .map(|f| {
            let xs = f.polygon.iter().map(|v| v[0]);
            let lo = xs.clone().fold(f64::MAX, f64::min);
            let hi = xs.fold(f64::MIN, f64::max);
            (f.edge, lo, hi, f.area)
        })
        .collect();
    assert_eq!(front.len(), 2, "{front:?}");
    for (edge, lo, hi, area) in front {
        assert!((area - want).abs() <= 1e-6, "{edge}: {area}, want {want}");
        let wall = if hi <= 4.0 + 1e-9 { 0 } else { 4 };
        assert!(lo >= 6.0 - 1e-9 || hi <= 4.0 + 1e-9, "{lo}..{hi}");
        assert_eq!(edge, wall, "the face over x {lo}..{hi}");
    }
}
