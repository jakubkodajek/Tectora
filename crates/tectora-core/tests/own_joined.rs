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
