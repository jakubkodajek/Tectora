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

/// The sloped area of a roof by the own core, with what its objects take
/// off deducted.
fn total_area(p: &tectora_core::Project) -> f64 {
    generate_project(p)
        .expect("the own core calculates the roof")
        .iter()
        .flat_map(|g| &g.faces)
        .map(|f| f.area)
        .sum()
}

/// MODEL-020: a shed dormer at the pitch of the roof it stands on never
/// meets that roof, and its roof ends with an upright face at the host's
/// eave outline instead of running on past the ridge (the house of
/// `calc_consistency.rs::a_dormer_that_never_meets_the_roof_is_refused_where_the_core_stops`).
/// The house is 10.8 x 8.41 m, every plane at 15 degrees from 4.2 m,
/// overhangs 0.9 south and 0.3 elsewhere; the east gable's half-hip at
/// 5.96 m lies above the ridge (4.2 + 4.805 tan 15 = 5.49 m) and changes
/// nothing. The dormer's front runs from (4.48, 2) to (6.84, 2), its eave
/// at 5.18 m, its cheeks gables with a 0.2 m overhang: its plane is the
/// south plane 0.20 m higher, so it lies above every plane of the house
/// and runs back to the north eave line, y = 8.71. Its face is 2.76 x 6.71
/// m of plan at 15 degrees; the house loses what lies within the dormer's
/// walls, 2.36 x 6.71 m of plan at 15 degrees (its roof under the cheeks'
/// overhangs stays). The roof grows by 0.4 x 6.71 / cos 15 = 2.7787 m².
#[test]
fn a_dormer_parallel_to_its_roof_ends_at_the_host_outline() {
    let (house, with) = shed_on_the_south_plane(15.0);
    let grown = total_area(&with) - total_area(&house);
    let want = 0.4 * 6.71 / 15f64.to_radians().cos();
    assert!((grown - want).abs() < 1e-6, "grown by {grown}, want {want}");
}

/// The house of `a_dormer_parallel_to_its_roof_ends_at_the_host_outline`
/// without and with its shed dormer, the dormer's face at `pitch` degrees.
fn shed_on_the_south_plane(pitch: f64) -> (tectora_core::Project, tectora_core::Project) {
    let mut gable = edge(10.8, 0.0, 90.0, 4.2, 0.3);
    gable.half_hip = Some(tectora_core::model::HalfHip {
        height: 5.96,
        pitch_deg: 45.0,
    });
    let house = project(vec![
        edge(0.0, 0.0, 15.0, 4.2, 0.9),
        gable,
        edge(10.8, 8.41, 15.0, 4.2, 0.3),
        edge(0.0, 8.41, 15.0, 4.2, 0.3),
    ]);
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Shed,
        Point2::new(4.48, 2.0),
        0.0,
        5.18,
    );
    d.width = 2.36;
    d.front_pitch_deg = pitch;
    d.side_overhang = 0.2;
    let mut with = house.clone();
    with.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    (house, with)
}

/// How much the shed dormer of `shed_on_the_south_plane(pitch)` adds to the
/// roof, by hand, for a pitch a little below the host's 15 degrees: the
/// dormer's face descends towards the south plane by `tan 15 - tan pitch`
/// per metre back, from 0.203 m above it at its front (see
/// `a_dormer_parallel_to_its_roof_ends_at_the_host_outline`), so it would
/// meet that plane `0.203 / (tan 15 - tan pitch)` m behind its front:
/// 51.7 m at 14.79 degrees, 54.3 m at 14.8, 1085 m at 14.99, never at 15,
/// in every case behind the north eave line 6.71 m back. So its roof ends at the eave outline as at 15 degrees: a
/// face of 2.76 x 6.71 m of plan at `pitch`, the house losing 2.36 x 6.71
/// m of plan at 15 degrees.
fn shed_grows_by(pitch: f64) -> f64 {
    6.71 * (2.76 / pitch.to_radians().cos() - 2.36 / 15f64.to_radians().cos())
}

/// MODEL-020, MODEL-012: a dormer that comes down to its host plane only
/// far behind the host's eave outline ends at that outline wherever the
/// job lies. The house and dormer of
/// `a_dormer_parallel_to_its_roof_ends_at_the_host_outline` at 14.8
/// degrees, at the origin and moved by (100, 100) and (1000, 0): before,
/// the moved job ran on to where it met the plane, 54 m behind, and grew
/// by 138.6 m² instead of 2.76 m².
#[test]
fn a_dormer_ends_at_the_host_outline_wherever_the_job_lies() {
    let want = shed_grows_by(14.8);
    // By hand: 6.71 x (2.76 / cos 14.8 - 2.36 / cos 15) = 2.7609 m².
    assert!((want - 2.7609).abs() < 1e-4, "{want}");
    for (dx, dy) in [(0.0, 0.0), (100.0, 100.0), (1000.0, 0.0), (-350.0, 720.0)] {
        let (house, with) = shed_on_the_south_plane(14.8);
        let (house, with) = (moved(&house, dx, dy), moved(&with, dx, dy));
        let grown = total_area(&with) - total_area(&house);
        assert!(
            (grown - want).abs() < 1e-6,
            "moved by ({dx}, {dy}): grown by {grown}, want {want}"
        );
    }
}

/// MODEL-020: what the dormer adds is continuous in its pitch: at 14.79,
/// 14.80, 14.99 and 15.00 degrees it ends at the host's eave outline
/// (`shed_grows_by`); before, 14.79 degrees ran on 51.7 m behind its front
/// and grew by 131.2 m² against 2.76 m² at 14.80.
#[test]
fn what_a_dormer_adds_is_continuous_in_its_pitch() {
    for (pitch, by_hand) in [
        (14.79, 2.759_999),
        (14.80, 2.760_882),
        (14.99, 2.777_785),
        (15.00, 2.778_681),
    ] {
        let want = shed_grows_by(pitch);
        assert!((want - by_hand).abs() < 1e-6, "{pitch}: {want}");
        let (house, with) = shed_on_the_south_plane(pitch);
        let grown = total_area(&with) - total_area(&house);
        assert!(
            (grown - want).abs() < 1e-6,
            "at {pitch} degrees: grown by {grown}, want {want}"
        );
    }
}

/// A job put in another pose.
type Pose = fn(&tectora_core::Project) -> tectora_core::Project;

/// MODEL-020, MODEL-012: the dormer of
/// `a_dormer_ends_at_the_host_outline_wherever_the_job_lies` adds the same
/// turned by 37 degrees about (3, -2), mirrored, and both.
#[test]
fn a_dormer_ends_at_the_host_outline_in_every_pose() {
    let want = shed_grows_by(14.8);
    let (house, with) = shed_on_the_south_plane(14.8);
    let poses: [(&str, Pose); 3] = [
        ("turned", |p| turned(p, 37.0)),
        ("mirrored", mirrored_with_dormers),
        ("turned and mirrored", |p| {
            turned(&mirrored_with_dormers(p), 37.0)
        }),
    ];
    for (name, pose) in poses {
        let grown = total_area(&pose(&with)) - total_area(&pose(&house));
        assert!(
            (grown - want).abs() < 1e-6,
            "{name}: grown by {grown}, want {want}"
        );
    }
}

/// `p` moved by `(dx, dy)`, its dormers with it.
fn moved(p: &tectora_core::Project, dx: f64, dy: f64) -> tectora_core::Project {
    posed(p, |v| Point2::new(v.x + dx, v.y + dy), |a| a)
}

/// `p` turned by `deg` degrees about (3, -2), its dormers with it.
fn turned(p: &tectora_core::Project, deg: f64) -> tectora_core::Project {
    let (s, c) = deg.to_radians().sin_cos();
    posed(
        p,
        |v| {
            let (x, y) = (v.x - 3.0, v.y + 2.0);
            Point2::new(3.0 + c * x - s * y, -2.0 + s * x + c * y)
        },
        |a| a + deg.to_radians(),
    )
}

/// `p` mirrored in the plane `x = 0`, the walls of its buildings and the
/// chains of its dormers given the other way round so that the roof stays
/// on their left.
fn mirrored_with_dormers(p: &tectora_core::Project) -> tectora_core::Project {
    let mut q = posed(p, |v| Point2::new(-v.x, v.y), |a| std::f64::consts::PI - a);
    for part in &mut q.parts {
        let n = part.edges.len();
        let starts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
        part.edges = (0..n)
            .rev()
            .map(|i| {
                let mut e = part.edges[i].clone();
                e.start = starts[(i + 1) % n];
                e.direction_rad = e.direction_rad.map(|a| a + std::f64::consts::PI);
                e
            })
            .collect();
    }
    for d in &mut q.dormers {
        let n = d.edges.len();
        let ends: Vec<Point2> = (0..n)
            .map(|i| d.edges.get(i + 1).map_or(d.end, |e| e.start))
            .collect();
        let first = d.edges[0].start;
        d.edges = (0..n)
            .rev()
            .map(|i| {
                let mut e = d.edges[i].clone();
                e.start = ends[i];
                e.direction_rad = e.direction_rad.map(|a| a + std::f64::consts::PI);
                e
            })
            .collect();
        d.end = first;
    }
    q
}

/// `p` with every point taken by `f` and every wall direction by `dir`.
fn posed(
    p: &tectora_core::Project,
    f: impl Fn(Point2) -> Point2,
    dir: impl Fn(f64) -> f64,
) -> tectora_core::Project {
    let mut q = p.clone();
    for e in q.parts.iter_mut().flat_map(|part| &mut part.edges) {
        e.start = f(e.start);
        e.direction_rad = e.direction_rad.map(&dir);
    }
    for c in &mut q.chimneys {
        for v in &mut c.corners {
            *v = f(*v);
        }
    }
    for d in &mut q.dormers {
        for e in &mut d.edges {
            e.start = f(e.start);
            e.direction_rad = e.direction_rad.map(&dir);
        }
        d.end = f(d.end);
    }
    q
}

/// MODEL-020: a gable dormer whose valleys with the roof run parallel to
/// its ridge never closes; it ends with an upright face at the host's eave
/// outline (the house of
/// `calc_consistency.rs::a_dormer_that_leaves_a_negative_face_is_refused_where_the_core_stops`).
/// The house is 10.18 x 10.8 m, its south, east and north planes at 15
/// degrees from 6 m with a 0.5 m overhang (the west gable's half-hip is far
/// from the dormer). The dormer's front is a gable from (7, 2.5) to
/// (9.4, 2.5), its cheeks planes at 45 degrees from 6.3 m rising to a
/// ridge on x = 8.2 that runs north. It stands on the east plane
/// `z = 6 + (10.68 - x) tan 15`, which its west cheek plane
/// `z = 6.3 + (x - 7)` meets on x = 9.5617 / 1.2679 = 7.5411 and its east
/// one `z = 6.3 + (9.4 - x)` on x = 6.8383 / 0.7321 = 9.3413: between them
/// the dormer stands above every plane of the house, from y = 2.5 to the
/// north eave line, y = 11.3. Its faces are 1.8002 x 8.8 m of plan at 45
/// degrees; the house loses the same plan at 15 degrees. The roof grows by
/// 1.8002 x 8.8 x (sqrt 2 - 1 / cos 15) = 6.0031 m².
#[test]
fn a_dormer_whose_valleys_never_close_ends_at_the_host_outline() {
    let mut e0 = edge(0.0, 0.0, 15.0, 6.0, 0.5);
    e0.breaks.push(tectora_core::model::PitchBreak {
        height: 7.31,
        pitch_deg: 15.0,
    });
    let mut e3 = edge(0.0, 10.8, 90.0, 6.0, 0.5);
    e3.half_hip = Some(tectora_core::model::HalfHip {
        height: 7.7,
        pitch_deg: 60.0,
    });
    let mut p = project(vec![
        e0,
        edge(10.18, 0.0, 15.0, 6.0, 0.5),
        edge(10.18, 10.8, 15.0, 6.0, 0.5),
        e3,
    ]);
    let bare = total_area(&p);
    let wall = |x: f64, pitch: f64, dir: Option<f64>| {
        let mut e = edge(x, 2.5, pitch, 6.3, 0.0);
        e.direction_rad = dir;
        e
    };
    p.dormers.push(tectora_core::Dormer {
        edges: vec![
            wall(7.0, 45.0, Some(3.0 * std::f64::consts::FRAC_PI_2)),
            wall(7.0, 90.0, None),
            wall(9.4, 45.0, Some(std::f64::consts::FRAC_PI_2)),
        ],
        end: Point2::new(9.4, 2.5),
        host_wall: None,
    });
    let t = 15f64.to_radians().tan();
    let (west, east) = ((6.7 + 10.68 * t) / (1.0 + t), (9.7 - 10.68 * t) / (1.0 - t));
    let want = (east - west) * 8.8 * (2f64.sqrt() - 1.0 / 15f64.to_radians().cos());
    let grown = total_area(&p) - bare;
    assert!((grown - want).abs() < 1e-6, "grown by {grown}, want {want}");
}

/// A hip roof of 10 x 9 m, every plane at 35 degrees from 3 m without
/// overhang, with two gable dormers 2 m wide (cheeks at 45 degrees, eaves
/// at `h`, upright fronts on `y = y0`), the second `overlap` m over the
/// first: the first's left cheek on `x = x0`, the second's on
/// `x = x0 + 2 - overlap`; with `swapped` the second is given first.
fn two_dormers_side_by_side(
    x0: f64,
    y0: f64,
    h: f64,
    overlap: f64,
    swapped: bool,
) -> tectora_core::Project {
    let mut p = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 9.0, 35.0, 3.0, 0.0),
        edge(0.0, 9.0, 35.0, 3.0, 0.0),
    ]);
    let dormer = |x: f64| {
        let mut d = tectora_core::edit::dormers::default_params(
            tectora_core::edit::dormers::DormerKind::Gable,
            Point2::new(x, y0),
            0.0,
            h,
        );
        d.width = 2.0;
        d.pitch_deg = 45.0;
        tectora_core::edit::dormers::build_dormer(&d)
    };
    let (a, b) = (dormer(x0), dormer(x0 + 2.0 - overlap));
    p.dormers = if swapped { vec![b, a] } else { vec![a, b] };
    p
}

/// The plan area of an outline.
fn plan_area(ring: &[Point2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// MODEL-025 (MATH-005): a dormer's footprint is the plan it takes of the
/// roof the dormers before it left, also where it stands over an earlier
/// one. A gable house of 10 x 9 m at 35 degrees from 3 m (t = tan 35), its
/// south plane `z = 3 + y t`; shed dormers at 15 degrees (s = tan 15),
/// cheeks upright: A from x = 4 to 5 on y = 1 with its eave at 4 m, B from
/// x = 3.5 to 5.5 on y = 0.8 at 4.3 m. A shed from `y0` at `h` meets the
/// south plane on `y = (h - 3 - y0 s) / (t - s)`: A takes the rectangle
/// `1 x (yA - 1)`, B `2 x (yB - 0.8)`, which holds A's (B's roof lies
/// above A's: 0.3 + 0.2 s higher). Given A first, B takes its rectangle
/// less A's, a frame round it: no footprint holds more than that frame
/// (it comes in pieces, for an outline has no hole), and together they
/// cover B's rectangle. Given B first, A takes nothing more. Before, B's
/// footprint was its whole rectangle, A's plan included.
#[test]
fn footprints_of_a_dormer_over_an_earlier_one_are_the_plan_it_takes() {
    use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
    let house = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 3.0, 0.0),
        edge(10.0, 9.0, 35.0, 3.0, 0.0),
        edge(0.0, 9.0, 90.0, 3.0, 0.0),
    ]);
    let shed = |x: f64, y: f64, width: f64, h: f64| {
        let mut d = default_params(DormerKind::Shed, Point2::new(x, y), 0.0, h);
        d.width = width;
        d.front_pitch_deg = 15.0;
        build_dormer(&d)
    };
    let (a, b) = (shed(4.0, 1.0, 1.0, 4.0), shed(3.5, 0.8, 2.0, 4.3));
    let (t, s) = (35f64.to_radians().tan(), 15f64.to_radians().tan());
    let meets = |y0: f64, h: f64| (h - 3.0 - y0 * s) / (t - s);
    let plan_a = 1.0 * (meets(1.0, 4.0) - 1.0);
    let plan_b = 2.0 * (meets(0.8, 4.3) - 0.8);
    let frame = plan_b - plan_a;
    for (first, second, name) in [(&a, &b, "A, B"), (&b, &a, "B, A")] {
        let mut p = house.clone();
        p.dormers = vec![first.clone(), second.clone()];
        let g = generate_project(&p).expect("the own core calculates the roof");
        let areas: Vec<f64> = g
            .iter()
            .flat_map(|g| &g.footprints)
            .map(|r| plan_area(r))
            .collect();
        let total: f64 = areas.iter().sum();
        assert!(
            (total - plan_b).abs() < 1e-6,
            "{name}: {areas:?}, together {total}, want {plan_b}"
        );
        if name == "A, B" {
            for &x in &areas {
                assert!(
                    x <= plan_a.max(frame) + 1e-6,
                    "{name}: a footprint of {x} in {areas:?}; A {plan_a}, frame {frame}"
                );
            }
            assert!(
                areas.iter().any(|x| (x - plan_a).abs() < 1e-6),
                "{name}: {areas:?}, A {plan_a}"
            );
        } else {
            assert_eq!(areas.len(), 1, "{name}: {areas:?}");
        }
    }
}

/// MODEL-020, MODEL-025: a dormer's footprint is the plan it takes of the
/// roof the dormers before it left, in either order. The roof of
/// `two_dormers_side_by_side` is the south plane `z = 3 + y tan 35` under
/// the dormers. A dormer's cheek planes `z = h + u` (`u` in from its
/// cheek) come down to it on `y1 = (h - 3) / tan 35` at the cheeks and
/// `y2 = (h - 2) / tan 35` under the ridge, 1 m in: its footprint is the
/// pentagon from its front `y0` to those valleys, `2 (y1 - y0) + (y2 - y1)`
/// m². Where two overlap by `o`, the second takes the pentagon less the
/// strip `o` wide the first took: `o (y1 - y0)` up to its eaves, and above
/// them under the lower of the two valleys, which cross in the middle of
/// the strip, two triangles of `o / 2` by `(o / 2)(y2 - y1)`:
/// `o (y1 - y0) + (o / 2)² (y2 - y1)`. Each footprint is one outline
/// without a corner where it turns back. Before, given second, a dormer's
/// footprint ran round a piece of the roof it left (3.37 m² for 1.98 m²)
/// or came in two pieces.
#[test]
fn footprints_of_dormers_side_by_side_are_their_plan_in_either_order() {
    let t = 35f64.to_radians().tan();
    for (x0, y0, h, o) in [(1.648, 0.924, 3.84, 0.001), (2.138, 1.113, 4.153, 0.001)] {
        let (y1, y2) = ((h - 3.0) / t, (h - 2.0) / t);
        let whole = 2.0 * (y1 - y0) + (y2 - y1);
        let less = whole - (o * (y1 - y0) + (o / 2.0).powi(2) * (y2 - y1));
        for swapped in [false, true] {
            let p = two_dormers_side_by_side(x0, y0, h, o, swapped);
            let g = generate_project(&p).expect("the own core calculates the roof");
            let rings: Vec<&Vec<Point2>> = g.iter().flat_map(|g| &g.footprints).collect();
            let got: Vec<f64> = rings.iter().map(|r| plan_area(r)).collect();
            let at = format!("x0 {x0}, swapped {swapped}: {got:?}, want {whole} and {less}");
            assert_eq!(got.len(), 2, "{at}");
            assert!((got[0] - whole).abs() < 1e-6, "{at}");
            assert!((got[1] - less).abs() < 1e-6, "{at}");
            for r in rings {
                let n = r.len();
                for i in 0..n {
                    let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
                    let (u, v) = ((b.x - a.x, b.y - a.y), (c.x - b.x, c.y - b.y));
                    let turns_back = (u.0 * v.1 - u.1 * v.0).abs()
                        <= 1e-6 * a.distance(b) * b.distance(c)
                        && u.0 * v.0 + u.1 * v.1 < 0.0;
                    assert!(!turns_back, "{at}: the outline turns back at {b:?}");
                }
            }
        }
    }
}

/// MODEL-020: a dormer that hangs past its building's side has roof only
/// along the lines (in its run) that pass over the eave outline; beside
/// the building it has none. A house of 10 x 9 m with gable ends, its
/// planes at 35 degrees from 3 m without overhang; a gable dormer from
/// x = 8.6 to 10.6 on y = 1, cheeks at 45 degrees from 4 m, its ridge on
/// x = 9.6. It stands on the south plane `z = 3 + y tan 35`, down to which
/// its cheek planes come on `y1 = 1 / tan 35` at the cheeks and
/// `y2 = 2 / tan 35` under the ridge: the pentagon `2 (y1 - 1) + (y2 - y1)`
/// of plan. What lies beyond the gable end, x > 10, `0.6 (y1 - 1)` below
/// the eaves and `0.6 x 0.6 (y2 - y1) / 2` under the valley, is beside the
/// building and gets no roof; the rest is roofed at 45 degrees and taken
/// from the house at 35. Before (9430179c) the dormer's faces covered the
/// whole pentagon, the part beside the house too.
#[test]
fn a_dormer_hanging_past_the_side_ends_where_its_other_cheek_leaves_the_outline() {
    let house = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 3.0, 0.0),
        edge(10.0, 9.0, 35.0, 3.0, 0.0),
        edge(0.0, 9.0, 90.0, 3.0, 0.0),
    ]);
    let mut with = house.clone();
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Gable,
        Point2::new(8.6, 1.0),
        0.0,
        4.0,
    );
    d.width = 2.0;
    d.pitch_deg = 45.0;
    with.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    let t = 35f64.to_radians().tan();
    let (y1, y2) = (1.0 / t, 2.0 / t);
    let whole = 2.0 * (y1 - 1.0) + (y2 - y1);
    let beyond = 0.6 * (y1 - 1.0) + 0.18 * (y2 - y1);
    let want = (whole - beyond) * (2f64.sqrt() - 1.0 / 35f64.to_radians().cos());
    let grown = total_area(&with) - total_area(&house);
    assert!((grown - want).abs() < 1e-6, "grown by {grown}, want {want}");
}

/// MODEL-020 (GAP-MATH-001): past its host face's ridge a dormer's end on
/// its host plane carried on is no valley where it lies above the roof.
/// A gable house of 10 x 8 m, planes at 35 degrees from 3 m (t = tan 35),
/// its ridge on y = 4 at 3 + 4t; a gable dormer from x = 4 to 6 on y = 1,
/// cheeks at 45 degrees from 5 m, its ridge 6 m on x = 5. Its west plane
/// `z = x + 1` meets the south plane `z = 3 + y t` on `y = (x - 2) / t`:
/// a valley from (4, 2/t, 5) up to the house ridge at (2 + 4t, 4, 3 + 4t)
/// and, mirrored, from x = 6; beyond, up to the apex (5, 3/t, 6), the
/// line lies above the north plane `z = 3 + (8 - y) t`, by up to
/// `6 - 8t` = 0.398340 m at the apex. So: K = 2 sqrt(2 (4t - 2)^2 +
/// (4 - 2/t)^2) = 3.219141 m, verges (oblique, OS) 2 sqrt(2 (3 - 4t)^2 +
/// (3/t - 4)^2) = 0.800614 m, the finding DormerAboveRoof on the dormer
/// with 0.398340, and the area as before: the house 80 / cos 35 plus
/// the dormer's plan `2 (2.5/t - 1)` at 45 degrees less the same plan at
/// 35, 98.656387 m². Before (9430179c) the whole line was K (4.019755 m),
/// with no finding.
#[test]
fn a_dormer_end_above_the_roof_past_the_ridge_is_a_verge() {
    use tectora_core::check::WarningKind;
    let mut p = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 3.0, 0.0),
        edge(10.0, 8.0, 35.0, 3.0, 0.0),
        edge(0.0, 8.0, 90.0, 3.0, 0.0),
    ]);
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Gable,
        Point2::new(4.0, 1.0),
        0.0,
        5.0,
    );
    d.width = 2.0;
    d.pitch_deg = 45.0;
    p.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    let t = 35f64.to_radians().tan();
    let k = 2.0 * (2.0 * (4.0 * t - 2.0).powi(2) + (4.0 - 2.0 / t).powi(2)).sqrt();
    let verges = 2.0 * (2.0 * (3.0 - 4.0 * t).powi(2) + (3.0 / t - 4.0).powi(2)).sqrt();
    let high = 6.0 - 8.0 * t;
    let plan = 2.0 * (2.5 / t - 1.0);
    let cos = 35f64.to_radians().cos();
    let area = 80.0 / cos + plan * 2f64.sqrt() - plan / cos;
    let c = codes(&p);
    let got = |code: &str| c.get(code).copied().unwrap_or(0.0);
    assert!((got("K") - k).abs() < 1e-6, "{c:?}, K want {k}");
    assert!((got("OS") - verges).abs() < 1e-6, "{c:?}, OS want {verges}");
    let g = generate_project(&p).expect("the own core calculates the roof");
    let total: f64 = g.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    assert!((total - area).abs() < 1e-6, "area {total}, want {area}");
    let found: Vec<_> = g
        .iter()
        .flat_map(|g| &g.warnings)
        .filter(|w| w.kind == WarningKind::DormerAboveRoof)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].dormer, Some(0));
    assert!(
        (found[0].value - high).abs() < 1e-6,
        "{found:?}, want {high}"
    );
}

/// MODEL-020: the dormer of the test above, 0.6 m of whose run lies
/// beside the house (x from 10 to 10.6), has no face there: every corner
/// of its faces (the 45-degree ones) lies on or inside the eave outline
/// x <= 10, and the roof says so with a finding on that dormer whose
/// value is that width, 0.6 m. The house without the dormer has no such
/// finding. Before (9430179c) its faces reached to x = 10.6 with no
/// finding (the review's seed 64 had a dormer face wholly outside).
#[test]
fn a_dormer_beside_its_building_has_no_roof_there_and_says_so() {
    use tectora_core::check::WarningKind;
    let house = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 3.0, 0.0),
        edge(10.0, 9.0, 35.0, 3.0, 0.0),
        edge(0.0, 9.0, 90.0, 3.0, 0.0),
    ]);
    let mut with = house.clone();
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Gable,
        Point2::new(8.6, 1.0),
        0.0,
        4.0,
    );
    d.width = 2.0;
    d.pitch_deg = 45.0;
    with.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    let g = generate_project(&with).expect("the own core calculates the roof");
    let dormer_faces: Vec<_> = g
        .iter()
        .flat_map(|g| &g.faces)
        .filter(|f| (f.pitch_deg - 45.0).abs() < 1e-6)
        .collect();
    assert!(!dormer_faces.is_empty(), "the dormer has faces");
    for f in &dormer_faces {
        for q in &f.polygon {
            assert!(q[0] <= 10.0 + 1e-9, "a dormer face reaches {q:?}");
        }
    }
    let found: Vec<_> = g
        .iter()
        .flat_map(|g| &g.warnings)
        .filter(|w| w.kind == WarningKind::DormerBesideBuilding)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].dormer, Some(0));
    assert!((found[0].value - 0.6).abs() < 1e-9, "{found:?}");
    // The dormer comes down to its roof before the ridge: nothing of it is
    // above the roof, so no height is reported (CODE-001: the width was
    // reported as a height).
    assert!(
        g.iter()
            .flat_map(|g| &g.warnings)
            .all(|w| w.kind != WarningKind::DormerAboveRoof),
        "{:?}",
        g.iter().flat_map(|g| &g.warnings).collect::<Vec<_>>()
    );
    let bare = generate_project(&house).expect("the own core calculates the roof");
    assert!(bare.iter().flat_map(|g| &g.warnings).all(|w| {
        w.kind != WarningKind::DormerAboveRoof && w.kind != WarningKind::DormerBesideBuilding
    }));
}

/// MODEL-020 (CODE-001, MATH-004): the dormer of the test above with its
/// eave at 6 m both stands 0.6 m beside the house and rises above the
/// roof, and the two are two findings of two kinds, one each. The house's
/// south plane is `z = 3 + t y` (t = tan 35), its north plane
/// `z = 3 + t (9 - y)`, the ridge on y = 4.5. The dormer's ridge at
/// x = 9.6 lies at 7 m (6 + 1 at 45 degrees) and meets the south plane
/// carried on past the ridge at y = 4 / t; the north plane lies there at
/// `3 + t (9 - 4 / t)`, so the dormer stands `8 - 9 t` = 1.698126 m above
/// it: `DormerAboveRoof` with that height; `DormerBesideBuilding` with the
/// width 0.6 m (x from 10 to 10.6).
#[test]
fn a_dormer_beside_its_building_and_above_the_roof_has_one_finding_of_each_kind() {
    use tectora_core::check::WarningKind;
    let mut with = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 3.0, 0.0),
        edge(10.0, 9.0, 35.0, 3.0, 0.0),
        edge(0.0, 9.0, 90.0, 3.0, 0.0),
    ]);
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Gable,
        Point2::new(8.6, 1.0),
        0.0,
        6.0,
    );
    d.width = 2.0;
    d.pitch_deg = 45.0;
    with.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    let g = generate_project(&with).expect("the own core calculates the roof");
    let of = |kind: WarningKind| -> Vec<_> {
        g.iter()
            .flat_map(|g| &g.warnings)
            .filter(|w| w.kind == kind)
            .cloned()
            .collect()
    };
    let t = 35f64.to_radians().tan();
    let (above, beside) = (
        of(WarningKind::DormerAboveRoof),
        of(WarningKind::DormerBesideBuilding),
    );
    assert_eq!(above.len(), 1, "{above:?}");
    assert_eq!(above[0].dormer, Some(0));
    assert!((above[0].value - (8.0 - 9.0 * t)).abs() < 1e-6, "{above:?}");
    assert_eq!(beside.len(), 1, "{beside:?}");
    assert_eq!(beside[0].dormer, Some(0));
    assert!((beside[0].value - 0.6).abs() < 1e-9, "{beside:?}");
}

/// GEO-009, MODEL-019 (MATH-003): a chimney standing on a dormer's face is
/// listed with what it takes. A gable house of 10 x 9 m at 35 degrees from
/// 3 m; a gable dormer from x = 4 to 6 on y = 1, cheeks at 45 degrees from
/// 4 m; a chimney of 0.5 x 0.5 m from (4.2, 1.2) to (4.7, 1.7), wholly on
/// the dormer's west face `z = x` (45 degrees): it takes 0.25 / cos 45 =
/// 0.353553 m² off that face and is listed as a chimney with that, so that
/// what is listed adds up to what the faces lose. Before, the face lost it
/// and no opening listed it.
#[test]
fn a_chimney_on_a_dormer_face_is_listed_with_what_it_takes() {
    use tectora_core::roof::OpeningKind;
    let mut p = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 3.0, 0.0),
        edge(10.0, 9.0, 35.0, 3.0, 0.0),
        edge(0.0, 9.0, 90.0, 3.0, 0.0),
    ]);
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Gable,
        Point2::new(4.0, 1.0),
        0.0,
        4.0,
    );
    d.width = 2.0;
    d.pitch_deg = 45.0;
    p.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    p.chimneys.push(Chimney {
        corners: vec![
            Point2::new(4.2, 1.2),
            Point2::new(4.7, 1.2),
            Point2::new(4.7, 1.7),
            Point2::new(4.2, 1.7),
        ],
        height: 20.0,
    });
    let g = generate_project(&p).expect("the own core calculates the roof");
    let want = 0.25 * 2f64.sqrt();
    let chimneys: f64 = g
        .iter()
        .flat_map(|g| &g.openings)
        .filter(|o| o.kind == OpeningKind::Chimney)
        .map(|o| o.area)
        .sum();
    assert!(
        (chimneys - want).abs() < 1e-6,
        "chimney {chimneys}, want {want}"
    );
    let listed: f64 = g.iter().flat_map(|g| &g.openings).map(|o| o.area).sum();
    let deducted: f64 = g.iter().flat_map(|g| &g.faces).map(|f| f.deducted).sum();
    assert!(
        (listed - deducted).abs() < 1e-6,
        "listed {listed}, deducted {deducted}"
    );
}

/// GEO-009, MODEL-025: what the dormers are listed to take adds up to what
/// the faces lose. A hip roof of 12 x 7 m at 35 degrees from 3 m; a gable
/// dormer turned to face north at (8.408, 4.91) to (6.408, 4.91), cheeks
/// at 55 degrees from 4.579 m with 0.2 m overhangs, and a hip dormer
/// facing east from (6.452, 3.038) to (6.452, 1.538), at 45 degrees from
/// 3.878 m with 0.2 m overhangs, whose roof reaches past the first's
/// cheek: where their lines run side by side closer than drawn the strip
/// between them is not built (MODEL-018). Before, that strip (0.0176 m²)
/// was deducted on the face and listed with neither dormer.
#[test]
fn what_the_dormers_take_adds_up_to_what_the_faces_lose() {
    let mut p = project(vec![
        edge(0.0, 0.0, 35.0, 3.0, 0.0),
        edge(12.0, 0.0, 35.0, 3.0, 0.0),
        edge(12.0, 7.0, 35.0, 3.0, 0.0),
        edge(0.0, 7.0, 35.0, 3.0, 0.0),
    ]);
    let wall = |x: f64, y: f64, pitch: f64, h: f64, overhang: f64, dir: Option<f64>| {
        let mut e = edge(x, y, pitch, h, overhang);
        e.direction_rad = dir;
        e
    };
    use std::f64::consts::{FRAC_PI_2, PI};
    p.dormers.push(tectora_core::Dormer {
        edges: vec![
            wall(8.408, 4.91, 55.0, 4.579, 0.2, Some(FRAC_PI_2)),
            wall(8.408, 4.91, 90.0, 4.579, 0.0, None),
            wall(6.408, 4.91, 55.0, 4.579, 0.2, Some(3.0 * FRAC_PI_2)),
        ],
        end: Point2::new(6.408, 4.91),
        host_wall: None,
    });
    p.dormers.push(tectora_core::Dormer {
        edges: vec![
            wall(6.452, 3.038, 45.0, 3.878, 0.2, Some(PI)),
            wall(6.452, 3.038, 45.0, 3.878, 0.2, None),
            wall(6.452, 1.538, 45.0, 3.878, 0.2, Some(0.0)),
        ],
        end: Point2::new(6.452, 1.538),
        host_wall: None,
    });
    let g = generate_project(&p).expect("the own core calculates the roof");
    let deducted: f64 = g.iter().flat_map(|g| &g.faces).map(|f| f.deducted).sum();
    let listed: f64 = g.iter().flat_map(|g| &g.openings).map(|o| o.area).sum();
    assert!(deducted > 9.0, "{deducted}");
    assert!(
        (deducted - listed).abs() < 1e-9,
        "deducted {deducted}, listed {listed}"
    );
}

/// MODEL-020: a dormer turned against the eave it runs back to ends on
/// that eave all along, with an upright face along it. The house of
/// `shed_on_the_south_plane` (planes at 15 degrees from 4.2 m, the north
/// eave line on y = 8.71); a shed dormer turned by 10 degrees, its front
/// from F1 = (4, 2) 2.36 m along (cos 10, sin 10) to F2, its face at 20
/// degrees from 5.3 m rising back along n = (-sin 10, cos 10). The south
/// plane is 4.977 m high under F1 and 5.087 m under F2, and it rises along
/// n by tan 15 cos 10 per metre, less than the dormer's tan 20: the dormer
/// lies above every plane of the house behind its front and runs back to
/// the north eave line, F1 + n (8.71 - 2) / cos 10 and F2 + n (8.71 - F2.y)
/// / cos 10. The plan between is its face at 20 degrees and what the house
/// loses at 15.
#[test]
fn a_dormer_turned_against_the_eave_ends_on_it_all_along() {
    let (house, _) = shed_on_the_south_plane(15.0);
    let a = 10f64.to_radians();
    let mut d = tectora_core::edit::dormers::default_params(
        tectora_core::edit::dormers::DormerKind::Shed,
        Point2::new(4.0, 2.0),
        a,
        5.3,
    );
    d.width = 2.36;
    d.front_pitch_deg = 20.0;
    let mut with = house.clone();
    with.dormers
        .push(tectora_core::edit::dormers::build_dormer(&d));
    // The front as the editor rounds it, to the millimetre.
    let f1 = (4.0, 2.0);
    let f2 = (
        ((4.0 + 2.36 * a.cos()) * 1000.0).round() / 1000.0,
        ((2.0 + 2.36 * a.sin()) * 1000.0).round() / 1000.0,
    );
    let back = |p: (f64, f64)| (p.0 - a.tan() * (8.71 - p.1), 8.71);
    let ring = [f1, f2, back(f2), back(f1)];
    let plan = (0..4)
        .map(|i| {
            let (p, q) = (ring[i], ring[(i + 1) % 4]);
            p.0 * q.1 - q.0 * p.1
        })
        .sum::<f64>()
        / 2.0;
    let cos = |deg: f64| deg.to_radians().cos();
    let want = plan * (1.0 / cos(20.0) - 1.0 / cos(15.0));
    let grown = total_area(&with) - total_area(&house);
    assert!((grown - want).abs() < 1e-6, "grown by {grown}, want {want}");
}

/// A hip house of 12 x 8.41 m, every plane at 15 degrees from 4.2 m with a
/// 0.3 m overhang: its eave outline is the rectangle from (-0.3, -0.3) to
/// (12.3, 8.71).
fn hip_house_at_15() -> tectora_core::Project {
    project(vec![
        edge(0.0, 0.0, 15.0, 4.2, 0.3),
        edge(12.0, 0.0, 15.0, 4.2, 0.3),
        edge(12.0, 8.41, 15.0, 4.2, 0.3),
        edge(0.0, 8.41, 15.0, 4.2, 0.3),
    ])
}

/// A shed dormer as drawn (not rounded by the editor): its front from
/// `f1` along `angle` for `width` m, its face at 20 degrees from 5.3 m
/// rising to the left of the front, cheeks without overhang; its last
/// cheek turned by `turn` rad from square to the front.
fn shed_dormer(f1: (f64, f64), width: f64, angle: f64, turn: f64) -> tectora_core::Dormer {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let f2 = (f1.0 + width * angle.cos(), f1.1 + width * angle.sin());
    let wall = |p: (f64, f64), pitch: f64, dir: Option<f64>| {
        let mut e = edge(p.0, p.1, pitch, 5.3, 0.0);
        e.direction_rad = dir.map(|a| a.rem_euclid(TAU));
        e
    };
    tectora_core::Dormer {
        edges: vec![
            wall(f1, 90.0, Some(angle - FRAC_PI_2)),
            wall(f1, 20.0, None),
            wall(f2, 90.0, Some(angle + FRAC_PI_2 + turn)),
        ],
        end: Point2::new(f2.0, f2.1),
        host_wall: None,
    }
}

/// The plan area of a polygon given as pairs.
fn shoelace(ring: &[(f64, f64)]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (p, q) = (ring[i], ring[(i + 1) % n]);
            p.0 * q.1 - q.0 * p.1
        })
        .sum::<f64>()
        / 2.0
}

/// MODEL-020 (MATH-002): what a dormer adds is continuous where the far
/// end of its front crosses the eave it runs back to. On `hip_house_at_15`
/// a shed dormer turned by -10 degrees, its front 2.36 m long from
/// F1 = (x1, 2.5) to F2 = F1 + 2.36 (cos 10, -sin 10), rising back along
/// n = (sin 10, cos 10); F2 lies `e` m inside the east eave line x = 12.3
/// (outside for `e` < 0). Every line of the dormer leaves the outline
/// through the north eave line y = 8.71 or through the east one: its roof
/// is the plan between F1, F2 (or, with F2 outside, Q where the front
/// crosses x = 12.3), the point E2 = (12.3, F2.y + (12.3 - F2.x) / tan 10)
/// where F2's line leaves through the east eave, the corner C = (12.3,
/// 8.71) and E1 = (x1 + 6.21 tan 10, 8.71) where F1's line leaves; the
/// lines beyond x = 12.3 never pass over the building and have no roof.
/// The south plane rises along n by tan 15 cos 10 per metre, less than
/// the dormer's tan 20, and the dormer's front at 5.3 m is above it
/// (4.2 + 2.8 tan 15 = 4.95 m): the dormer lies above its host plane over
/// all of that plan, and the house, every plane of it at 15 degrees, loses
/// that plan. The roof grows by plan x (1 / cos 20 - 1 / cos 15): 0.332989,
/// 0.332759, 0.332664, 0.332568, 0.332252 for `e` = 1.85, 0.65, 0.15,
/// -0.35, -2.0 mm. Before, the dormer shrank to nothing within 1 mm of the
/// eave (0.000060) and then jumped to a face 1.1 m outside it (4.06).
#[test]
fn a_dormer_whose_front_corner_crosses_the_eave_it_runs_back_to_changes_continuously() {
    let house = hip_house_at_15();
    let bare = total_area(&house);
    let (a, w) = ((-10f64).to_radians(), 2.36);
    let t10 = 10f64.to_radians().tan();
    let k = 1.0 / 20f64.to_radians().cos() - 1.0 / 15f64.to_radians().cos();
    for (e_mm, by_hand) in [
        (1.85, 0.332_989),
        (0.65, 0.332_759),
        (0.15, 0.332_664),
        (-0.35, 0.332_568),
        (-2.0, 0.332_252),
    ] {
        let f2x = 12.3 - e_mm / 1000.0;
        let f1 = (f2x - w * a.cos(), 2.5);
        let f2 = (f2x, 2.5 + w * a.sin());
        let e1 = (f1.0 + (8.71 - f1.1) * t10, 8.71);
        let c = (12.3, 8.71);
        let ring = if e_mm > 0.0 {
            vec![f1, f2, (12.3, f2.1 + (12.3 - f2.0) / t10), c, e1]
        } else {
            let q = (12.3, f1.1 + (12.3 - f1.0) * a.tan());
            vec![f1, q, c, e1]
        };
        let want = shoelace(&ring) * k;
        assert!((want - by_hand).abs() < 1e-6, "{e_mm} mm: {want}");
        let mut with = house.clone();
        with.dormers.push(shed_dormer(f1, w, a, 0.0));
        let grown = total_area(&with) - bare;
        assert!(
            (grown - want).abs() < 1e-6,
            "front end {e_mm} mm inside the eave: grown by {grown}, want {want}"
        );
    }
}

/// MODEL-020 (MATH-004): cheeks that are not parallel follow the same
/// rule as parallel ones, each line along the dormer's run ending where it
/// leaves the outline, so a cheek turned by a hair changes the roof by a
/// hair. On `hip_house_at_15` a shed dormer turned by 10 degrees, its front
/// from F1 = (4, 2) 2.36 m along (cos 10, sin 10) to F2, its first cheek
/// running back along n = (-sin 10, cos 10), its last cheek along n turned
/// by `d`. Both leave the outline through the north eave line y = 8.71 (at
/// x = 2.817 and 5.143, inside the outline), and so does every line
/// between: the roof is the plan between F1, F2, X2 = F2 + d2 (8.71 -
/// F2.y) / d2.y and X1 = F1 + n (8.71 - 2) / cos 10, above the south plane
/// all over; the house at 15 degrees loses it. Grown by the plan times
/// `1 / cos 20 - 1 / cos 15`: 0.450543 for `d` = 0, 5e-10 and 2e-9,
/// 0.450542 at 1e-6, 0.444618 at 0.01. Before, 2e-9 jumped to 0.436351 (a square gable where
/// the nearer cheek leaves the outline).
#[test]
fn cheeks_a_hair_off_parallel_end_where_each_line_leaves_the_outline() {
    let house = hip_house_at_15();
    let bare = total_area(&house);
    let a = 10f64.to_radians();
    let k = 1.0 / 20f64.to_radians().cos() - 1.0 / 15f64.to_radians().cos();
    for (d, by_hand) in [
        (0.0, 0.450_543),
        (5e-10, 0.450_543),
        (2e-9, 0.450_543),
        (1e-6, 0.450_542),
        (1e-2, 0.444_618),
    ] {
        let f1 = (4.0, 2.0);
        let f2 = (4.0 + 2.36 * a.cos(), 2.0 + 2.36 * a.sin());
        let d2 = (
            (a + std::f64::consts::FRAC_PI_2 + d).cos(),
            (a + std::f64::consts::FRAC_PI_2 + d).sin(),
        );
        let x2 = (f2.0 + d2.0 * (8.71 - f2.1) / d2.1, 8.71);
        let x1 = (4.0 - a.sin() * 6.71 / a.cos(), 8.71);
        let want = shoelace(&[f1, f2, x2, x1]) * k;
        assert!((want - by_hand).abs() < 1e-6, "{d}: {want}");
        let mut with = house.clone();
        with.dormers.push(shed_dormer(f1, 2.36, a, d));
        let grown = total_area(&with) - bare;
        assert!(
            (grown - want).abs() < 1e-6,
            "last cheek turned by {d}: grown by {grown}, want {want}"
        );
    }
}

/// The length of each side of each face of `geos` no line lies along, in
/// plan, where it is more than `1e-6` m: a face side without a line is a
/// line lost.
fn face_sides_without_a_line(geos: &[tectora_core::roof::RoofGeometry]) -> Vec<String> {
    let lines: Vec<([f64; 2], [f64; 2])> = geos
        .iter()
        .flat_map(|g| &g.lines)
        .map(|l| ([l.a[0], l.a[1]], [l.b[0], l.b[1]]))
        .collect();
    let mut out = Vec::new();
    for f in geos.iter().flat_map(|g| &g.faces) {
        let n = f.polygon.len();
        for i in 0..n {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy);
            if len <= 1e-6 {
                continue;
            }
            let (ux, uy) = (dx / len, dy / len);
            // The stretches of the side lines lie on, as parts of it.
            let mut on: Vec<(f64, f64)> = lines
                .iter()
                .filter(|(p, q)| {
                    [p, q]
                        .iter()
                        .all(|v| ((v[0] - a[0]) * uy - (v[1] - a[1]) * ux).abs() <= 1e-6)
                })
                .map(|(p, q)| {
                    let s = |v: &[f64; 2]| (v[0] - a[0]) * ux + (v[1] - a[1]) * uy;
                    (s(p).min(s(q)).max(0.0), s(p).max(s(q)).min(len))
                })
                .filter(|(s0, s1)| s1 > s0)
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            let (mut reached, mut missing) = (0.0f64, 0.0f64);
            for (s0, s1) in on {
                missing += (s0 - reached).max(0.0);
                reached = reached.max(s1);
            }
            missing += (len - reached).max(0.0);
            if missing > 1e-6 {
                out.push(format!("{missing:.6} m of {a:?}-{b:?}"));
            }
        }
    }
    out
}

/// MODEL-012 (review own-core-39 MATH-001): moving a job moves its lines
/// and changes no total. A hip house of 12 x 8 m at 40 degrees from 3 m
/// and a dormer of the review's random job 352 on its east plane, its
/// front from (11.296, 2.9) to (11.094, 1.414) at 20 degrees, its cheeks at
/// 55 degrees running back east at the angle `q` = 6.148407 rad - 2 pi
/// (`cos q` = 0.990930) to the house's eave outline x = 12 before they
/// come down to the east plane (both at 4.954 m). The last cheek's eave
/// runs level from its front corner to the outline: `(12 - 11.094) /
/// cos q` = 0.914294 m of T. The plan the dormer is kept in has a corner
/// where that line meets the outline, so the line passes through a corner
/// of it; as drawn the cut there was lost by rounding and the line was
/// dropped, moved by 1e-9 m it was kept. Now it is there in every pose,
/// every side of every face has its line, and the totals are equal.
#[test]
fn a_cheek_line_through_a_corner_of_the_kept_plan_is_kept_wherever_the_job_lies() {
    let job = |dx: f64| {
        let mut p = project(vec![
            edge(dx, 0.0, 40.0, 3.0, 0.0),
            edge(12.0 + dx, 0.0, 40.0, 3.0, 0.0),
            edge(12.0 + dx, 8.0, 40.0, 3.0, 0.0),
            edge(dx, 8.0, 40.0, 3.0, 0.0),
        ]);
        let cheek = |x: f64, y: f64, dir: f64| tectora_core::EdgeDef {
            direction_rad: Some(dir),
            ..edge(x + dx, y, 55.0, 4.954, 0.0)
        };
        p.dormers.push(tectora_core::model::Dormer {
            edges: vec![
                cheek(11.296, 2.9, 3.0068142521257197),
                edge(11.296 + dx, 2.9, 20.0, 4.954, 0.0),
                cheek(11.094, 1.414, 6.148406905715513),
            ],
            end: Point2::new(11.094 + dx, 1.414),
            host_wall: None,
        });
        p
    };
    let q = 6.148406905715513 - 2.0 * std::f64::consts::PI;
    let want = (12.0 - 11.094) / q.cos();
    let drawn = codes(&job(0.0));
    for dx in [0.0, 1e-9, 1.0] {
        let p = job(dx);
        let geos = generate_project(&p).expect("the own core calculates the roof");
        let eave = geos.iter().flat_map(|g| &g.lines).find(|l| {
            l.dacad_code() == "T"
                && [l.a, l.b]
                    .iter()
                    .any(|v| (v[0] - 11.094 - dx).abs() < 1e-9 && (v[1] - 1.414).abs() < 1e-9)
                && [l.a, l.b].iter().any(|v| (v[0] - 12.0 - dx).abs() < 1e-9)
        });
        assert!(
            eave.is_some_and(|l| (l.length() - want).abs() < 1e-6),
            "moved by {dx}: {eave:?}, want {want}"
        );
        let lost = face_sides_without_a_line(&geos);
        assert!(lost.is_empty(), "moved by {dx}: {lost:?}");
        let moved = codes(&p);
        assert_eq!(
            drawn.keys().collect::<Vec<_>>(),
            moved.keys().collect::<Vec<_>>()
        );
        for (code, len) in &drawn {
            assert!(
                (moved[code] - len).abs() < 1e-6,
                "{code}: {len} as drawn, {} moved by {dx}",
                moved[code]
            );
        }
    }
}

/// MODEL-012, MODEL-020: the host of a dormer is the roof just behind the
/// middle of its front, and a middle on the eave outline is decided by
/// geometry, not by rounding. A hip house of 12 x 8 m at 45 degrees from
/// 3 m; a gable dormer (review's random job 21401) with its front from
/// (0.5, 7.101) to (-0.5, 7.101), its roof running back south, so the
/// middle of its front lies on the west wall line x = 0. Its host is the
/// west hip plane there (the only face whose border holds that point), in
/// every pose: as drawn, moved by 1e-9 m and by 1 m it is calculated with
/// the same totals (moved by 1e-9 it was refused, "without one roof plane
/// under it"), and half its front, 0.5 m, lies beside the house.
#[test]
fn a_dormer_whose_front_middle_lies_on_the_eave_outline_has_its_host_in_every_pose() {
    use tectora_core::check::WarningKind;
    let job = |dx: f64| {
        let mut p = project(vec![
            edge(dx, 0.0, 45.0, 3.0, 0.0),
            edge(12.0 + dx, 0.0, 45.0, 3.0, 0.0),
            edge(12.0 + dx, 8.0, 45.0, 3.0, 0.0),
            edge(dx, 8.0, 45.0, 3.0, 0.0),
        ]);
        let cheek = |x: f64, dir: f64| tectora_core::EdgeDef {
            direction_rad: Some(dir),
            ..edge(x + dx, 7.101, 45.0, 4.651, 0.0)
        };
        p.dormers.push(tectora_core::model::Dormer {
            edges: vec![
                cheek(0.5, std::f64::consts::FRAC_PI_2),
                edge(0.5 + dx, 7.101, 90.0, 4.651, 0.2),
                cheek(-0.5, 3.0 * std::f64::consts::FRAC_PI_2),
            ],
            end: Point2::new(-0.5 + dx, 7.101),
            host_wall: None,
        });
        p
    };
    let drawn = codes(&job(0.0));
    for dx in [0.0, 1e-9, 1.0] {
        let geos = generate_project(&job(dx))
            .unwrap_or_else(|e| panic!("moved by {dx}: the own core refuses it: {e:?}"));
        let beside: Vec<f64> = geos
            .iter()
            .flat_map(|g| &g.warnings)
            .filter(|w| w.kind == WarningKind::DormerBesideBuilding)
            .map(|w| w.value)
            .collect();
        assert_eq!(beside.len(), 1, "moved by {dx}: {beside:?}");
        assert!((beside[0] - 0.5).abs() < 1e-9, "moved by {dx}: {beside:?}");
        let moved = codes(&job(dx));
        for code in drawn.keys().chain(moved.keys()) {
            let (a, b) = (
                drawn.get(code).copied().unwrap_or(0.0),
                moved.get(code).copied().unwrap_or(0.0),
            );
            assert!(
                (a - b).abs() < 1e-6,
                "{code}: {a} as drawn, {b} moved by {dx}"
            );
        }
    }
}

/// A job of walls `(x, y, pitch, eave, overhang)` per building and dormers
/// of walls `(x, y, pitch, eave, overhang, direction)` with their ends.
type Wall5 = (f64, f64, f64, f64, f64);
type DormerWall = (f64, f64, f64, f64, f64, Option<f64>);
fn job_of(parts: &[&[Wall5]], dormers: &[(&[DormerWall], (f64, f64))]) -> tectora_core::Project {
    let mut p = project(
        parts[0]
            .iter()
            .map(|&(x, y, q, h, o)| edge(x, y, q, h, o))
            .collect(),
    );
    for (k, walls) in parts.iter().enumerate().skip(1) {
        let mut more = p.parts[0].clone();
        more.name = format!("P{k}");
        more.edges = walls
            .iter()
            .map(|&(x, y, q, h, o)| edge(x, y, q, h, o))
            .collect();
        p.parts.push(more);
    }
    for (walls, end) in dormers {
        p.dormers.push(tectora_core::model::Dormer {
            edges: walls
                .iter()
                .map(|&(x, y, q, h, o, dir)| tectora_core::EdgeDef {
                    direction_rad: dir,
                    ..edge(x, y, q, h, o)
                })
                .collect(),
            end: Point2::new(end.0, end.1),
            host_wall: None,
        });
    }
    p
}

/// `p` moved, turned by 37 degrees about (3, -2) or mirrored in x = 0
/// (every building's and dormer's walls then given the other way round,
/// so that what lay on their left still does).
fn in_pose(p: &tectora_core::Project, pose: &str) -> tectora_core::Project {
    use std::f64::consts::PI;
    let (s, c) = 37f64.to_radians().sin_cos();
    // Where a point goes, and where a direction (rad) turns.
    type Move = Box<dyn Fn(Point2) -> Point2>;
    type Turn = Box<dyn Fn(f64) -> f64>;
    let (f, turn): (Move, Turn) = match pose {
        "moved" => (
            Box::new(|v: Point2| Point2::new(v.x - 350.0, v.y + 720.0)),
            Box::new(|a| a),
        ),
        "turned" => (
            Box::new(move |v: Point2| {
                Point2::new(
                    3.0 + c * (v.x - 3.0) - s * (v.y + 2.0),
                    -2.0 + s * (v.x - 3.0) + c * (v.y + 2.0),
                )
            }),
            Box::new(|a| a + 37f64.to_radians()),
        ),
        _ => (
            Box::new(|v: Point2| Point2::new(-v.x, v.y)),
            Box::new(|a| PI - a),
        ),
    };
    let mut q = p.clone();
    for part in &mut q.parts {
        for e in &mut part.edges {
            e.start = f(e.start);
        }
    }
    for d in &mut q.dormers {
        for e in &mut d.edges {
            e.start = f(e.start);
            e.direction_rad = e.direction_rad.map(&turn);
        }
        d.end = f(d.end);
    }
    if pose == "mirrored" {
        for part in &mut q.parts {
            let n = part.edges.len();
            let starts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
            part.edges = (0..n)
                .rev()
                .map(|i| tectora_core::EdgeDef {
                    start: starts[(i + 1) % n],
                    ..part.edges[i].clone()
                })
                .collect();
        }
        for d in &mut q.dormers {
            let n = d.edges.len();
            let ends: Vec<Point2> = (0..n)
                .map(|i| d.edges.get(i + 1).map_or(d.end, |e| e.start))
                .collect();
            let first = d.edges[0].start;
            d.edges = (0..n)
                .rev()
                .map(|i| tectora_core::EdgeDef {
                    start: ends[i],
                    direction_rad: d.edges[i].direction_rad.map(|a| a + PI),
                    ..d.edges[i].clone()
                })
                .collect();
            d.end = first;
        }
    }
    q
}

/// MODEL-012, MODEL-020 (review own-core-39 MATH-002, its job 410): the
/// height of a dormer's end above the roof is measured against the roof
/// under the line, away from the dormer's own face, also where a face of
/// another dormer ends exactly on the line. An L house at 40 degrees from
/// 3 m (t = tan 40); five dormers. Dormer 3 (front on x = 7.531 from
/// y = 0.948 to 3.348, cheeks at 45 degrees with 0.2 m overhang, eave
/// 5.234, running west) ends on its host, the south plane `3 + t y`
/// carried on past the south-west hip `y = x`, in its north cheek's lower
/// edge: `5.234 + (3.548 - y) = 3 + t y`, y_l = 5.782 / (1 + t), level at
/// `3 + t y_l`. West of the hip it lies above the west plane `3 + t x`.
/// North of it, for x below x_c, lies dormer 2's face, cut by dormer 3 and
/// ending on the line: dormer 2's last cheek eave (level at 3.869, from
/// (1.391, 2.581) moved out 0.2 m, direction 2.6286843 rad) reaches y_l
/// at x_c. So the line is highest above the roof under it at x_c:
/// `t (y_l - x_c)` = 1.967612 m (the core said 2.638, the height at
/// x = 0 above the west plane, when turned: the point it asked lay on
/// the border of dormer 2's face). The same as drawn, moved, turned and
/// mirrored.
#[test]
fn a_dormer_end_above_the_roof_is_as_high_in_every_pose() {
    use tectora_core::check::WarningKind;
    let w = |x, y| (x, y, 40.0, 3.0, 0.0);
    let l_house: &[Wall5] = &[
        w(0.0, 0.0),
        w(10.0, 0.0),
        w(10.0, 8.0),
        w(5.0, 8.0),
        w(5.0, 13.0),
        w(0.0, 13.0),
    ];
    use std::f64::consts::{FRAC_PI_2, PI};
    let (a0, a1) = (5.770276950932341, 2.6286842973425477);
    let p = job_of(
        &[l_house],
        &[
            (
                &[
                    (3.073, 4.075, 45.0, 3.961, 0.0, Some(FRAC_PI_2)),
                    (3.073, 4.075, 90.0, 3.961, 0.2, None),
                    (1.573, 4.075, 45.0, 3.961, 0.0, Some(3.0 * FRAC_PI_2)),
                ],
                (1.573, 4.075),
            ),
            (
                &[
                    (1.526, 0.784, 45.0, 3.669, 0.2, Some(a0)),
                    (1.526, 0.784, 90.0, 3.669, 0.2, None),
                    (2.998, 3.398, 45.0, 3.669, 0.2, Some(a1)),
                ],
                (2.998, 3.398),
            ),
            (
                &[
                    (0.9, 1.71, 45.0, 3.869, 0.2, Some(a0)),
                    (0.9, 1.71, 90.0, 3.869, 0.2, None),
                    (1.391, 2.581, 45.0, 3.869, 0.2, Some(a1)),
                ],
                (1.391, 2.581),
            ),
            (
                &[
                    (7.531, 0.948, 45.0, 5.234, 0.2, Some(0.0)),
                    (7.531, 0.948, 90.0, 5.234, 0.0, None),
                    (7.531, 3.348, 45.0, 5.234, 0.2, Some(PI)),
                ],
                (7.531, 3.348),
            ),
            (
                &[
                    (8.031, 0.948, 45.0, 5.234, 0.2, Some(0.0)),
                    (8.031, 0.948, 90.0, 5.234, 0.0, None),
                    (8.031, 3.348, 45.0, 5.234, 0.2, Some(PI)),
                ],
                (8.031, 3.348),
            ),
        ],
    );
    let t = 40f64.to_radians().tan();
    let y_l = (5.234 + 3.548 - 3.0) / (1.0 + t);
    // Dormer 2's last cheek eave: from its corner out by 0.2 m (to the
    // right of its direction), along its direction to y_l.
    let (dx, dy) = (a1.cos(), a1.sin());
    let (ex, ey) = (1.391 + 0.2 * dy, 2.581 - 0.2 * dx);
    let x_c = ex + dx * (y_l - ey) / dy;
    let want = t * (y_l - x_c);
    assert!((want - 1.967612).abs() < 1e-5, "{want}");
    for pose in ["drawn", "moved", "turned", "mirrored"] {
        let q = if pose == "drawn" {
            p.clone()
        } else {
            in_pose(&p, pose)
        };
        let g = generate_project(&q).expect("the own core calculates the roof");
        let high: Vec<f64> = g
            .iter()
            .flat_map(|g| &g.warnings)
            .filter(|w| w.kind == WarningKind::DormerAboveRoof && w.dormer == Some(3))
            .map(|w| w.value)
            .collect();
        assert_eq!(high.len(), 1, "{pose}: {high:?}");
        assert!(
            (high[0] - want).abs() < 1e-6,
            "{pose}: {high:?}, want {want}"
        );
    }
}

/// MODEL-012, MODEL-020 (review own-core-39 MATH-002, its job 453): a
/// dormer's end above the roof is named once for the whole stretch, not
/// piece by piece as the join parts it. A hip house of 12 x 9 m at 40
/// degrees from 3 m with 0.5 m overhang (t = tan 40); a half-hip dormer
/// facing west, its cheeks at 55 degrees with 0.2 m overhang turned by
/// 0.011 rad. It stands on the north plane `3 + t (9.5 - y)`; its south
/// cheek's lower edge meets it in a line that runs east with `dy/dx` =
/// B / (A + t), A = tan 55 cos 0.011, B = tan 55 sin 0.011, so it falls by
/// `t B / (A + t)` per metre. West of the north-west hip `y = 9 - x` the
/// roof under it is the west plane, lower: from the dormer's front to the
/// hip (x from 1.5918 to 2.4768, 0.885 m) it is above the roof and falls
/// 5.15 mm, more than `FLAT_RISE`: a verge (OS) in both poses. The join
/// gave it in two pieces as drawn (each under 5 mm, so it was booked
/// as eave) and in one mirrored.
#[test]
fn a_dormer_end_above_the_roof_is_named_as_a_whole_in_every_pose() {
    let w = |x, y| (x, y, 40.0, 3.0, 0.5);
    let p = job_of(
        &[&[w(0.0, 0.0), w(12.0, 0.0), w(12.0, 9.0), w(0.0, 9.0)]],
        &[(
            &[
                (1.573, 8.173, 55.0, 5.44, 0.2, Some(3.1526017460232625)),
                (1.573, 8.173, 90.0, 5.44, 0.0, None),
                (1.59, 6.673, 55.0, 5.44, 0.2, Some(0.01100909243346937)),
            ],
            (1.59, 6.673),
        )],
    );
    let mut p = p;
    p.dormers[0].edges[1].half_hip = Some(tectora_core::model::HalfHip {
        height: 6.04,
        pitch_deg: 60.0,
    });
    let t = 40f64.to_radians().tan();
    let (a, b) = (
        55f64.to_radians().tan() * 0.01100909243346937f64.cos(),
        55f64.to_radians().tan() * 0.01100909243346937f64.sin(),
    );
    let fall = t * b / (a + t);
    assert!(fall * 0.885 > tectora_roof::predicates::FLAT_RISE);
    for pose in ["drawn", "mirrored"] {
        let q = if pose == "drawn" {
            p.clone()
        } else {
            in_pose(&p, pose)
        };
        let g = generate_project(&q).expect("the own core calculates the roof");
        let sign = if pose == "drawn" { 1.0 } else { -1.0 };
        // The dormer's end on y about 6.52 between its front and the hip.
        let end: Vec<_> = g
            .iter()
            .flat_map(|g| &g.lines)
            .filter(|l| {
                [l.a, l.b]
                    .iter()
                    .all(|v| (v[1] - 6.52).abs() < 0.01 && (1.58..2.49).contains(&(sign * v[0])))
            })
            .collect();
        assert_eq!(end.len(), 1, "{pose}: {end:?}");
        assert_eq!(end[0].dacad_code(), "OS", "{pose}: {end:?}");
        let fell = (end[0].a[2] - end[0].b[2]).abs();
        let run = (end[0].a[0] - end[0].b[0]).abs();
        assert!((fell - fall * run).abs() < 1e-6, "{pose}: {end:?}");
        assert!((run - 0.885).abs() < 1e-3, "{pose}: {end:?}");
    }
}

/// MODEL-020 (review own-core-39 MATH-003, decided): a level dormer end
/// above the roof that its face rises from is an eave. A hip house of
/// 12 x 8 m at 45 degrees from 3 m (south plane `3 + y`, west plane
/// `3 + x`, their hip `y = x`); a gable dormer with its front on x = 4
/// from y = 1 to 3, its roof running west, cheeks at 60 degrees from
/// 3.5 m (r = tan 60 = sqrt 3), ridge `3.5 + r` on y = 2 above the south
/// plane there (5), so it never comes down and ends at the eave outline
/// x = 0. Its host is the south plane; its cheeks meet it in level lines:
/// the south cheek `3.5 + r (y - 1) = 3 + y` on y_s = (r - 0.5) / (r - 1)
/// = 1.683013, the north cheek `3.5 + r (3 - y) = 3 + y` on y_n =
/// (0.5 + 3 r) / (1 + r) = 2.084936. West of the hip (x < y) the roof is
/// the west plane, lower, so each line is above it from x = 0 to the hip,
/// y_s and y_n long, and each cheek rises from its line: eave (T). The
/// house's west eave under the dormer (y from y_s to y_n) is under its
/// solid and goes. T: 40 - (y_n - y_s) + y_s + y_n = 40 + 2 y_s =
/// 43.366025; `DormerAboveRoof` y_n (at x = 0, above the west plane at 3).
#[test]
fn a_level_dormer_end_above_the_roof_that_its_face_rises_from_is_an_eave() {
    use std::f64::consts::PI;
    use tectora_core::check::WarningKind;
    let w = |x, y| (x, y, 45.0, 3.0, 0.0);
    let p = job_of(
        &[&[w(0.0, 0.0), w(12.0, 0.0), w(12.0, 8.0), w(0.0, 8.0)]],
        &[(
            &[
                (4.0, 1.0, 60.0, 3.5, 0.0, Some(0.0)),
                (4.0, 1.0, 90.0, 3.5, 0.0, None),
                (4.0, 3.0, 60.0, 3.5, 0.0, Some(PI)),
            ],
            (4.0, 3.0),
        )],
    );
    let r = 3f64.sqrt();
    let (ys, yn) = ((r - 0.5) / (r - 1.0), (0.5 + 3.0 * r) / (1.0 + r));
    let g = generate_project(&p).expect("the own core calculates the roof");
    let raised = |y: f64, h: f64| {
        g.iter().flat_map(|g| &g.lines).any(|l| {
            l.dacad_code() == "T"
                && [l.a, l.b]
                    .iter()
                    .all(|v| (v[1] - y).abs() < 1e-9 && (v[2] - (3.0 + y)).abs() < 1e-9)
                && (l.length() - h).abs() < 1e-6
        })
    };
    assert!(raised(ys, ys), "south cheek: {:?}", g[0].lines);
    assert!(raised(yn, yn), "north cheek: {:?}", g[0].lines);
    let c = codes(&p);
    assert!((c["T"] - (40.0 + 2.0 * ys)).abs() < 1e-6, "{c:?}");
    assert!(!c.contains_key("P"), "{c:?}");
    let high: Vec<f64> = g
        .iter()
        .flat_map(|g| &g.warnings)
        .filter(|w| w.kind == WarningKind::DormerAboveRoof)
        .map(|w| w.value)
        .collect();
    assert_eq!(high.len(), 1, "{high:?}");
    assert!((high[0] - yn).abs() < 1e-6, "{high:?}");
}

/// MODEL-020 (review own-core-39 MATH-003, decided): a level dormer end
/// above the roof that its face falls to is a shed top. A gable house of
/// 10 x 8 m at 45 degrees from 3 m (south plane `3 + y`, north plane
/// `11 - y`, ridge on y = 4 at 7); a shed dormer with its front on y = 1
/// from x = 4 to 6, its roof at 20 degrees (s = tan 20) from 6.5 m running
/// north, upright cheeks. Its roof `6.5 + s (y - 1)` comes down to its
/// host, the south plane carried on past the ridge, on y_t = (3.5 - s) /
/// (1 - s) = 4.930634, beyond the ridge: there the roof is the north
/// plane, lower by `(3 + y_t) - (11 - y_t)` = 2 y_t - 8 = 1.861267 m. The
/// line is level and the dormer's roof falls to it from the front: a shed
/// top (P), 2 m. T: the two eaves 2 x 10 and the dormer's front 2 = 22;
/// the ridge loses the 2 m under the dormer: F 8.
#[test]
fn a_level_dormer_end_above_the_roof_that_its_face_falls_to_is_a_shed_top() {
    use std::f64::consts::PI;
    use tectora_core::check::WarningKind;
    let p = job_of(
        &[&[
            (0.0, 0.0, 45.0, 3.0, 0.0),
            (10.0, 0.0, 90.0, 3.0, 0.0),
            (10.0, 8.0, 45.0, 3.0, 0.0),
            (0.0, 8.0, 90.0, 3.0, 0.0),
        ]],
        &[(
            &[
                (4.0, 1.0, 90.0, 6.5, 0.0, Some(1.5 * PI)),
                (4.0, 1.0, 20.0, 6.5, 0.0, None),
                (6.0, 1.0, 90.0, 6.5, 0.0, Some(0.5 * PI)),
            ],
            (6.0, 1.0),
        )],
    );
    let s = 20f64.to_radians().tan();
    let yt = (3.5 - s) / (1.0 - s);
    let g = generate_project(&p).expect("the own core calculates the roof");
    let top: Vec<_> = g
        .iter()
        .flat_map(|g| &g.lines)
        .filter(|l| l.dacad_code() == "P")
        .collect();
    assert_eq!(top.len(), 1, "{top:?}");
    assert!(
        [top[0].a, top[0].b]
            .iter()
            .all(|v| (v[1] - yt).abs() < 1e-9 && (v[2] - (3.0 + yt)).abs() < 1e-9),
        "{top:?}"
    );
    let c = codes(&p);
    assert!((c["P"] - 2.0).abs() < 1e-9, "{c:?}");
    assert!((c["T"] - 22.0).abs() < 1e-9, "{c:?}");
    assert!((c["F"] - 8.0).abs() < 1e-9, "{c:?}");
    let high: Vec<f64> = g
        .iter()
        .flat_map(|g| &g.warnings)
        .filter(|w| w.kind == WarningKind::DormerAboveRoof)
        .map(|w| w.value)
        .collect();
    assert_eq!(high.len(), 1, "{high:?}");
    assert!((high[0] - (2.0 * yt - 8.0)).abs() < 1e-6, "{high:?}");
}

/// MODEL-020 (review own-core-39 GAP-MATH-001, decided): a dormer takes
/// roof only from what lies directly under it as seen from above on its
/// own building's roof; a lower building's roof hidden under the upper
/// building's overhang is not under the dormer and stays. House A of
/// 10 x 8 m, its long sides at 25 degrees from 3 m with 0.5 m overhang
/// (south plane `3 + a (y + 0.5)`, a = tan 25), gables east and west;
/// building B from (3, -3) to (7, -0.1), a hip roof at 30 degrees from
/// 2 m, which runs under A's south overhang (y from -0.5 to -0.1, at 2.0
/// to 2.23 under A's 3.0 to 3.19); a shed dormer 2 m wide (x from 4 to 6)
/// with its front on y = -0.4, on A's overhang, its roof at 10 degrees
/// (b = tan 10) from 3.6 m. The dormer's roof `3.6 + b (y + 0.4)` comes
/// down to A's south plane on y_t = (0.6 + 0.4 b - 0.5 a) / (a - b)
/// = 1.508297, so its plan is 2 (y_t + 0.4) = 3.816594 m². A loses that
/// plan of its south plane, `/ cos 25` = 4.211145 m², and gains the
/// dormer's roof, `/ cos 10`; B keeps all its 11.6 m² of plan,
/// `/ cos 30` = 13.394526 m², the 0.6 m² under A's overhang and the
/// dormer included. A + B + D = 90 / cos 25 - 3.816594 / cos 25 +
/// 3.816594 / cos 10 + 11.6 / cos 30 = 112.362864 m², nothing deducted
/// from B, one opening (the dormer, 4.211145 m², with A), and the
/// footprint is the plan the dormer takes, 3.816594 m². Before, the
/// dormer took 0.6 m² of B's plan (0.692820 m²) from under the overhang.
#[test]
fn a_dormer_leaves_a_lower_buildings_roof_under_the_overhang_it_stands_on() {
    use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
    use tectora_core::roof::OpeningKind;
    let mut p = job_of(
        &[
            &[
                (0.0, 0.0, 25.0, 3.0, 0.5),
                (10.0, 0.0, 90.0, 3.0, 0.0),
                (10.0, 8.0, 25.0, 3.0, 0.5),
                (0.0, 8.0, 90.0, 3.0, 0.0),
            ],
            &[
                (3.0, -3.0, 30.0, 2.0, 0.0),
                (7.0, -3.0, 30.0, 2.0, 0.0),
                (7.0, -0.1, 30.0, 2.0, 0.0),
                (3.0, -0.1, 30.0, 2.0, 0.0),
            ],
        ],
        &[],
    );
    let mut d = default_params(DormerKind::Shed, Point2::new(4.0, -0.4), 0.0, 3.6);
    d.width = 2.0;
    d.front_pitch_deg = 10.0;
    d.side_overhang = 0.0;
    d.overhang = 0.0;
    p.dormers.push(build_dormer(&d));
    let (a, b) = (25f64.to_radians().tan(), 10f64.to_radians().tan());
    let cos = |deg: f64| deg.to_radians().cos();
    let yt = (0.6 + 0.4 * b - 0.5 * a) / (a - b);
    let plan = 2.0 * (yt + 0.4);
    assert!((plan - 3.816594).abs() < 1e-6, "{plan}");
    let g = generate_project(&p).expect("the own core calculates the roof");
    let area: Vec<f64> = g
        .iter()
        .map(|g| g.faces.iter().map(|f| f.area).sum())
        .collect();
    let want_a = 90.0 / cos(25.0) - plan / cos(25.0) + plan / cos(10.0);
    let want_b = 11.6 / cos(30.0);
    assert!((area[0] - want_a).abs() < 1e-6, "{area:?}, A {want_a}");
    assert!((area[1] - want_b).abs() < 1e-6, "{area:?}, B {want_b}");
    let deducted_b: f64 = g[1].faces.iter().map(|f| f.deducted).sum();
    assert!(deducted_b.abs() < 1e-9, "B: {deducted_b}");
    assert!(g[1].openings.is_empty(), "{:?}", g[1].openings);
    assert_eq!(g[0].openings.len(), 1, "{:?}", g[0].openings);
    assert_eq!(g[0].openings[0].kind, OpeningKind::Dormer);
    assert!((g[0].openings[0].area - plan / cos(25.0)).abs() < 1e-6);
    let footprint: f64 = g
        .iter()
        .flat_map(|g| &g.footprints)
        .map(|f| tectora_core::geom::signed_area(f).abs())
        .sum();
    assert!((footprint - plan).abs() < 1e-6, "{footprint}");
}
