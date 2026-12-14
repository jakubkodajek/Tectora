//! Objects off the roof: a dormer that sits on no face of a roof Tectora
//! calculated where DACAD's core stops, windows on departed roofs, and
//! objects off the roof while another building fails (slug
//! `core-leftovers`, criteria 13 to 15, and audit 2026-11-23 HUNT-1502).

mod support;
use support::wings::*;
use support::*;
use tectora_core::check::WarningKind;
use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
use tectora_core::geom::Point2;
use tectora_core::{Project, RoofPart};

// ---------------------------------------------------- criteria 13 to 15

fn gable_dormer(at: Point2, eave: f64) -> tectora_core::Dormer {
    let mut d = default_params(DormerKind::Gable, at, 0.0, eave);
    d.width = 2.0;
    build_dormer(&d)
}

fn off_roof(roof: &Roof, part: usize) -> Vec<Option<usize>> {
    roof.geos[part]
        .warnings
        .iter()
        .filter(|w| w.kind == WarningKind::DormerOffRoof)
        .map(|w| w.dormer)
        .collect()
}

fn departed_roofs() -> Vec<(&'static str, Project, WarningKind, Point2)> {
    vec![
        (
            "merged T",
            jakub_t(2.9),
            WarningKind::MergedPlanes,
            Point2::new(8.0, 4.0),
        ),
        (
            "lean-to T",
            jakub_t(2.0),
            WarningKind::WingJoined,
            Point2::new(8.0, 4.0),
        ),
        (
            "departed hip",
            departed_hip(),
            WarningKind::NotCalculatedByCore,
            Point2::new(5.0, 3.0),
        ),
    ]
}

fn dormer_off(index: usize) {
    let (name, base, notice, _) = departed_roofs().swap_remove(index);
    let bare = calc(&base);
    assert!(
        bare.geos[0].error.is_none(),
        "{name}: {:?}",
        bare.geos[0].error
    );
    for at in [Point2::new(30.0, 30.0), Point2::new(-4.0, 4.0)] {
        let mut p = base.clone();
        p.dormers.push(gable_dormer(at, 6.0));
        let roof = calc(&p);
        let n = format!("{name}, dormer at {at:?}");
        assert!(
            roof.geos[0].error.is_none(),
            "{n}: {:?}",
            roof.geos[0].error
        );
        assert_eq!(off_roof(&roof, 0), vec![Some(0)], "{n}");
        assert!(
            kinds(&roof, 0).contains(&notice),
            "{n}: {:?}",
            kinds(&roof, 0)
        );
        near(&format!("{n} area"), roof.area, bare.area, 1e-9);
        assert_eq!(
            roof.lines.keys().collect::<Vec<_>>(),
            bare.lines.keys().collect::<Vec<_>>(),
            "{n}"
        );
        for (code, len) in &bare.lines {
            near(&format!("{n} {code}"), roof.line(code), *len, 1e-9);
        }
    }
}

/// Criterion 13: a dormer beside the building gets the warning, as on a
/// standard roof, and changes nothing else. Merged planes ...
#[test]
fn a_dormer_off_merged_planes_is_warned() {
    dormer_off(0);
}

/// ... a lean-to wing ...
#[test]
fn a_dormer_off_a_lean_to_wing_roof_is_warned() {
    dormer_off(1);
}

/// ... and a roof from the sweep.
#[test]
fn a_dormer_off_a_swept_roof_is_warned() {
    dormer_off(2);
}

/// Criterion 14 (pin): a dormer on the roof gets no warning.
#[test]
fn a_dormer_on_a_departed_roof_is_not_warned() {
    for (name, base, _, at) in departed_roofs() {
        let mut p = base.clone();
        p.dormers.push(gable_dormer(at, 8.0));
        let roof = calc(&p);
        assert!(
            roof.geos[0].error.is_none(),
            "{name}: {:?}",
            roof.geos[0].error
        );
        assert_eq!(off_roof(&roof, 0), vec![], "{name}");
        assert!(
            roof.geos[0].faces.iter().any(|f| f.edge == usize::MAX),
            "{name}: the dormer has faces"
        );
    }
}

/// Criterion 15: each building carries its own warning only.
#[test]
fn each_building_carries_the_off_roof_warning_of_its_own_dormer() {
    for first in [true, false] {
        let mut p = jakub_t(2.0);
        let rect = RoofPart::new(
            "rect",
            [(45.0, 0.0), (55.0, 0.0), (55.0, 8.0), (45.0, 8.0)]
                .iter()
                .map(|&(x, y)| edge(x, y, 35.0, 3.0, 0.5))
                .collect(),
        );
        let (t, r) = if first {
            p.parts.push(rect);
            (0, 1)
        } else {
            p.parts.insert(0, rect);
            (1, 0)
        };
        // Dormer 0 beside the T, dormer 1 beside the rectangle.
        p.dormers.push(gable_dormer(Point2::new(-4.0, 4.0), 6.0));
        p.dormers.push(gable_dormer(Point2::new(60.0, 4.0), 6.0));
        let roof = calc(&p);
        let n = format!("T first {first}");
        for g in &roof.geos {
            assert!(g.error.is_none(), "{n}: {:?}", g.error);
        }
        assert_eq!(off_roof(&roof, t), vec![Some(0)], "{n}: the T");
        assert_eq!(off_roof(&roof, r), vec![Some(1)], "{n}: the rectangle");
        assert_eq!(
            kinds(&roof, t)
                .iter()
                .filter(|k| **k == WarningKind::WingJoined)
                .count(),
            1,
            "{n}"
        );
    }
}

/// A copy of the T `dx` metres along x, as a second building.
fn t_copy(front: f64, dx: f64) -> RoofPart {
    let mut part = jakub_t(front).parts.remove(0);
    for e in &mut part.edges {
        e.start.x += dx;
    }
    part.name = "copy".into();
    part
}

/// ERR-001 (S3): a stepped-plane roof (`merge_steps`, front 2.95 and 3.0)
/// warns once for its own dormer beside it ...
#[test]
fn a_dormer_off_a_stepped_plane_roof_is_warned_once() {
    for front in [2.95, 3.0] {
        let mut p = jakub_t(front);
        p.dormers.push(gable_dormer(Point2::new(-4.0, 4.0), 6.0));
        let roof = calc(&p);
        let n = format!("front {front}");
        assert!(
            roof.geos[0].error.is_none(),
            "{n}: {:?}",
            roof.geos[0].error
        );
        assert_eq!(
            off_roof(&roof, 0),
            vec![Some(0)],
            "{n}: {:?}",
            kinds(&roof, 0)
        );
    }
}

/// ... and a dormer standing on another building is not "off" this one.
#[test]
fn a_dormer_on_another_building_is_not_warned_on_a_stepped_plane_roof() {
    for front in [2.95, 3.0] {
        for (first, other_front) in [(true, front), (false, front), (true, 2.0), (false, 2.0)] {
            let mut p = jakub_t(front);
            let (t, other) = if first {
                p.parts.push(t_copy(other_front, 40.0));
                (0, 1)
            } else {
                p.parts.insert(0, t_copy(other_front, 40.0));
                (1, 0)
            };
            // On the copy: its house piece spans x 40 to 55, y 2.5 to 7.5.
            p.dormers.push(gable_dormer(Point2::new(48.0, 4.0), 8.0));
            let roof = calc(&p);
            let n = format!("front {front}, stepped T first {first}, other {other_front}");
            for g in &roof.geos {
                assert!(g.error.is_none(), "{n}: {:?}", g.error);
            }
            assert!(
                roof.geos[other].faces.iter().any(|f| f.edge == usize::MAX),
                "{n}: the dormer is cut into the other building"
            );
            assert_eq!(off_roof(&roof, t), vec![], "{n}: the stepped T");
            assert_eq!(off_roof(&roof, other), vec![], "{n}: the other building");
        }
    }
}

// ------------------------------------------------- windows on departed roofs

/// TEST-001: a small window put anywhere on a roof Tectora calculated
/// where the standard calculation stops (merged planes, joined wings, the
/// sweep) is deducted from the face it lies on, and from that face only.
#[test]
fn windows_anywhere_on_a_departed_roof_stay_on_their_face() {
    let mut roofs: Vec<(&str, Project)> = departed_roofs()
        .into_iter()
        .map(|(n, p, _, _)| (n, p))
        .collect();
    roofs.push(("two lean-to wings", two_wings(2.0, Side::Gable)));
    roofs.push(("L wing", l_wing()));
    let (mut tried, mut bad) = (0, Vec::new());
    for (name, base) in &roofs {
        let (t, b) = windows_stay_on_their_face(name, base);
        tried += t;
        bad.extend(b);
    }
    assert!(tried > 200, "only {tried} windows placed");
    assert!(
        bad.is_empty(),
        "{} of {tried}:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

// ------------------------------------------- audit 2026-11-23 HUNT-1502

/// Building A, a gable roof, and building B with four gable walls, which
/// the core cannot roof (`open_faces`).
fn gable_and_failing_building() -> Project {
    let mut p = Project::new("Two buildings");
    let a = [
        (0.0, 0.0, 40.0),
        (12.0, 0.0, G),
        (12.0, 8.0, 40.0),
        (0.0, 8.0, G),
    ];
    let b = [(40.0, 0.0), (46.0, 0.0), (46.0, 6.0), (40.0, 6.0)];
    p.parts = vec![
        RoofPart::new(
            "A",
            a.iter().map(|&(x, y, d)| edge(x, y, d, 3.0, 0.5)).collect(),
        ),
        RoofPart::new(
            "B",
            b.iter().map(|&(x, y)| edge(x, y, G, 3.0, 0.5)).collect(),
        ),
    ];
    p
}

fn square(x: f64, y: f64, s: f64) -> tectora_core::model::Chimney {
    tectora_core::model::Chimney {
        corners: vec![
            Point2::new(x, y),
            Point2::new(x + s, y),
            Point2::new(x + s, y + s),
            Point2::new(x, y + s),
        ],
        height: 1.0,
    }
}

fn window(x: f64, y: f64) -> tectora_core::model::RoofWindow {
    tectora_core::model::RoofWindow {
        x,
        y,
        width: 0.78,
        height: 1.18,
    }
}

/// The off-roof warnings of `part` as `(kind, item)`.
fn off_items(roof: &Roof, part: usize) -> Vec<(WarningKind, Option<usize>)> {
    roof.geos[part]
        .warnings
        .iter()
        .filter(|w| {
            matches!(
                w.kind,
                WarningKind::WindowOffRoof
                    | WarningKind::ChimneyOffRoof
                    | WarningKind::OpeningOffRoof
            )
        })
        .map(|w| (w.kind, w.item))
        .collect()
}

/// HUNT-1502: an object on no roof face next to a building that calculated
/// is reported while another building of the job fails; objects over the
/// failing building cannot be judged and are not; nothing else changes.
#[test]
fn an_object_off_the_roof_is_warned_while_another_building_fails() {
    let base = gable_and_failing_building();
    let bare = calc(&base);
    assert!(bare.geos[0].error.is_none(), "{:?}", bare.geos[0].error);
    assert!(bare.geos[1].error.is_some(), "B fails");
    let mut p = base.clone();
    // Below A: off every face, nearest to A.
    p.windows.push(window(6.0, -5.0));
    p.chimneys.push(square(6.0, -7.0, 0.6));
    p.roof_openings.push(square(3.0, -6.0, 0.8));
    // Over B, which has no roof: not judged.
    p.windows.push(window(43.0, 3.0));
    p.chimneys.push(square(42.0, 2.0, 0.6));
    let roof = calc(&p);
    assert_eq!(
        off_items(&roof, 0),
        vec![
            (WarningKind::WindowOffRoof, Some(0)),
            (WarningKind::ChimneyOffRoof, Some(0)),
            (WarningKind::OpeningOffRoof, Some(0)),
        ]
    );
    assert_eq!(off_items(&roof, 1), vec![]);
    // The roof itself is the one without the objects.
    for (g, b) in roof.geos.iter().zip(&bare.geos) {
        assert_eq!(g.faces, b.faces);
        assert_eq!(
            g.error.as_ref().map(|e| e.kind),
            b.error.as_ref().map(|e| e.kind)
        );
    }
    near("area", roof.area, bare.area, 1e-9);
    assert_eq!(roof.lines, bare.lines);
}

/// HUNT-1603: B, a failing building, crosses A (a cross drawn as two
/// rectangles). A window inside B's walls but nearer to A's eave wall is
/// not judged (B has no roof yet); moved outside both it is warned on A.
/// The roof itself is the same with and without the window.
#[test]
fn an_object_inside_a_failing_building_is_not_judged() {
    let mut base = Project::new("Cross");
    let a = [
        (0.0, 0.0, 40.0),
        (12.0, 0.0, G),
        (12.0, 8.0, 40.0),
        (0.0, 8.0, G),
    ];
    let b = [(6.0, -6.0), (10.0, -6.0), (10.0, 14.0), (6.0, 14.0)];
    base.parts = vec![
        RoofPart::new(
            "Main",
            a.iter().map(|&(x, y, d)| edge(x, y, d, 3.0, 0.5)).collect(),
        ),
        RoofPart::new(
            "B",
            b.iter().map(|&(x, y)| edge(x, y, G, 3.0, 0.5)).collect(),
        ),
    ];
    let bare = calc(&base);
    assert!(bare.geos[0].error.is_none(), "{:?}", bare.geos[0].error);
    assert!(bare.geos[1].error.is_some(), "B fails");
    let mut p = base.clone();
    // Inside B's walls, 1 m from Main's eave wall, 2 m from B's walls.
    p.windows.push(window(8.0, -1.0));
    // A chimney inside B's walls too, near Main.
    p.chimneys.push(square(7.8, -1.6, 0.4));
    let roof = calc(&p);
    assert_eq!(off_items(&roof, 0), vec![]);
    assert_eq!(off_items(&roof, 1), vec![]);
    for (g, b) in roof.geos.iter().zip(&bare.geos) {
        assert_eq!(g.faces, b.faces);
        assert_eq!(
            g.error.as_ref().map(|e| e.kind),
            b.error.as_ref().map(|e| e.kind)
        );
    }
    near("area", roof.area, bare.area, 1e-9);
    assert_eq!(roof.lines, bare.lines);
    // Moved outside both buildings (and still nearest to Main): warned.
    let mut q = base.clone();
    q.windows.push(window(3.0, -3.0));
    q.chimneys.push(square(2.0, -4.0, 0.4));
    let roof = calc(&q);
    assert_eq!(
        off_items(&roof, 0),
        vec![
            (WarningKind::WindowOffRoof, Some(0)),
            (WarningKind::ChimneyOffRoof, Some(0)),
        ]
    );
    assert_eq!(off_items(&roof, 1), vec![]);
}

/// HUNT-1502 (pin): when every building fails nothing is reported, as
/// before (the calculation's errors say enough).
#[test]
fn no_object_is_warned_when_every_building_fails() {
    let mut p = gable_and_failing_building();
    p.parts.remove(0);
    p.windows.push(window(30.0, -5.0));
    p.chimneys.push(square(30.0, -7.0, 0.6));
    let roof = calc(&p);
    assert!(roof.geos.iter().all(|g| g.error.is_some()));
    assert_eq!(off_items(&roof, 0), vec![]);
}

/// The too-small warnings of `part` as `(kind, item)`.
fn too_small(roof: &Roof, part: usize) -> Vec<(WarningKind, Option<usize>)> {
    roof.geos[part]
        .warnings
        .iter()
        .filter(|w| {
            matches!(
                w.kind,
                WarningKind::ChimneyTooSmall | WarningKind::OpeningTooSmall
            )
        })
        .map(|w| (w.kind, w.item))
        .collect()
}

/// Code review of round 4: a chimney or opening whose corners run together
/// once corners within 1 mm are one corner (a sliver, a rectangle 0.9 mm
/// wide) cuts nothing and is left out of the result. It was left out
/// without a word; now it is said, with its own index, on the building
/// nearest to it. Corners repeated in a sound object say nothing.
#[test]
fn an_object_whose_corners_run_together_is_said() {
    let mut base = Project::new("Gable");
    let a = [
        (0.0, 0.0, 40.0),
        (12.0, 0.0, G),
        (12.0, 8.0, 40.0),
        (0.0, 8.0, G),
    ];
    base.parts = vec![RoofPart::new(
        "Main",
        a.iter().map(|&(x, y, d)| edge(x, y, d, 3.0, 0.5)).collect(),
    )];
    let mut sound = square(8.0, 2.0, 0.6);
    let first = sound.corners[0];
    sound.corners.insert(1, first);
    base.chimneys.push(sound);
    let bare = calc(&base);
    assert!(bare.geos[0].error.is_none(), "{:?}", bare.geos[0].error);
    assert_eq!(too_small(&bare, 0), vec![]);

    let corners = |c: &[(f64, f64)]| c.iter().map(|&(x, y)| Point2::new(x, y)).collect();
    let thin = corners(&[(3.0, 3.0), (3.0009, 3.0), (3.0009, 3.5), (3.0, 3.5)]);
    let sliver = corners(&[(3.0, 5.0), (3.0008, 5.0), (3.0, 5.5)]);
    let mut p = base.clone();
    let mut c = square(0.0, 0.0, 1.0);
    c.corners = thin;
    p.chimneys.push(c.clone());
    c.corners = sliver;
    p.chimneys.push(c);
    let mut o = square(0.0, 0.0, 1.0);
    o.corners = corners(&[(5.0, 3.0), (5.0009, 3.0), (5.0009, 3.5), (5.0, 3.5)]);
    p.roof_openings.push(o);
    assert!(
        p.problems().is_empty(),
        "sound as given: {:?}",
        p.problems()
    );
    let roof = calc(&p);
    assert_eq!(
        too_small(&roof, 0),
        vec![
            (WarningKind::ChimneyTooSmall, Some(1)),
            (WarningKind::ChimneyTooSmall, Some(2)),
            (WarningKind::OpeningTooSmall, Some(0)),
        ]
    );
    // The roof is the one without them.
    assert_eq!(roof.geos[0].faces, bare.geos[0].faces);
    near("area", roof.area, bare.area, 1e-9);
    assert_eq!(roof.lines, bare.lines);
}
