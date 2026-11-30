//! Arcs in the wall outline (`tectora_core::edit::arcs`): semicircles and
//! rounded corners found and straightened back to their corner, the corner
//! radius and reshape commands, walls that are no arc, arcs crossing the
//! outline, clockwise outlines and reflex corners (tower audits of
//! 2026-11-28). Checked against closed forms.

mod support;
use std::f64::consts::PI;
use support::rect;
use tectora_core::edit::arcs;
use tectora_core::edit::arcs::{bend_wall, round_corner};
use tectora_core::geom::Point2;

fn part_of(w: f64, d: f64) -> tectora_core::RoofPart {
    rect(w, d, [(30.0, 3.0, 0.0); 4]).parts.remove(0)
}

/// Audit r3 ARCH-001: a semicircle of three walls (corners of 60°, a few
/// thousandths over or under once stored) is found as an arc and
/// straightened on every wall length.
#[test]
fn a_three_wall_semicircle_is_found_and_straightened_on_any_wall() {
    for l in 4..=15 {
        for sign in [1.0, -1.0] {
            let mut part = part_of(l as f64, 8.0);
            let original = part.clone();
            let segs = arcs::bend_wall(&mut part, 0, sign * l as f64 / 2.0, Some(3)).unwrap();
            assert_eq!(segs, 3);
            for wall in 0..3 {
                let run = arcs::arc_run(&part, wall)
                    .unwrap_or_else(|| panic!("wall {l} {sign}: wall {wall} not found"));
                assert_eq!((run.start, run.walls), (0, 3), "{l} {sign}");
            }
            let mut flat = part.clone();
            arcs::straighten(&mut flat, 1).unwrap();
            assert_eq!(flat.outline(), original.outline(), "{l} {sign}");
        }
    }
}

fn close_outline(a: &[Point2], b: &[Point2]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.distance(*q) < 1e-3)
}

/// Audit r3 UX-004: a rounded corner straightened is the sharp corner
/// again (its two walls run on to where they meet), not a chamfer; and
/// its radius can be changed (`change_corner_radius`).
#[test]
fn a_rounded_corner_straightened_is_the_corner_again() {
    let square = part_of(10.0, 10.0);
    for (corner, radius) in [(2, 2.5), (0, 1.0), (3, 4.0), (1, 0.5)] {
        let mut part = square.clone();
        let segs = arcs::round_corner(&mut part, corner, radius, None).unwrap();
        for wall in [corner, corner + segs / 2, corner + segs - 1] {
            let mut flat = part.clone();
            let at = arcs::straighten(&mut flat, wall).unwrap();
            assert!(
                close_outline(&flat.outline(), &square.outline()),
                "corner {corner} r {radius} wall {wall}: {:?}",
                flat.outline()
            );
            assert_eq!(at, corner);
            assert_eq!(flat.edges[corner].pitch_deg, square.edges[corner].pitch_deg);
        }
        // A new radius: as rounding the sharp corner with it.
        let mut again = part.clone();
        let (at, n) = arcs::change_corner_radius(&mut again, corner + 1, 3.0, None).unwrap();
        let mut direct = square.clone();
        let m = arcs::round_corner(&mut direct, corner, 3.0, None).unwrap();
        assert_eq!((at, n), (corner, m));
        assert!(close_outline(&again.outline(), &direct.outline()));
    }
    // A bent wall is no rounded corner: its radius is refused, nothing
    // changed; straightened it is its chord as before.
    let mut bent = square.clone();
    arcs::bend_wall(&mut bent, 0, 2.0, None).unwrap();
    let keep = bent.clone();
    let e = arcs::change_corner_radius(&mut bent, 1, 2.0, None).unwrap_err();
    assert!(e.ends_with(&format!("({})", arcs::ARC_NONE)), "{e}");
    assert_eq!(bent, keep);
    arcs::straighten(&mut bent, 1).unwrap();
    assert!(close_outline(&bent.outline(), &square.outline()));
    // A semicircle on a rectangle's end meets two parallel walls: its
    // chord, the end wall, comes back.
    let end = part_of(12.0, 6.0);
    let mut apse = end.clone();
    arcs::bend_wall(&mut apse, 1, 3.0, None).unwrap();
    arcs::straighten(&mut apse, 2).unwrap();
    assert!(close_outline(&apse.outline(), &end.outline()));
}

/// Audit r3 UX-004: `change_corner_radius` through the editor's command.
#[test]
fn the_corner_radius_changes_through_the_arc_command() {
    let mut p = rect(10.0, 10.0, [(30.0, 3.0, 0.0); 4]);
    arcs::round_corner(&mut p.parts[0], 2, 2.0, None).unwrap();
    let edit: tectora_core::commands::ArcEdit = serde_json::from_value(serde_json::json!({
        "op": "change_corner_radius", "index": 3, "radius": 3.0
    }))
    .unwrap();
    let next = tectora_core::commands::arc_edit(&p, 0, edit).unwrap();
    let mut direct = part_of(10.0, 10.0);
    arcs::round_corner(&mut direct, 2, 3.0, None).unwrap();
    assert!(close_outline(&next.parts[0].outline(), &direct.outline()));
}

/// Audit r3 TEST-007 (M263): the command's `reshape_arc` takes the wall
/// count asked for, not the default.
#[test]
fn reshape_through_the_command_keeps_the_wall_count_asked_for() {
    let mut p = rect(10.0, 8.0, [(30.0, 3.0, 0.0); 4]);
    arcs::bend_wall(&mut p.parts[0], 0, 2.0, Some(8)).unwrap();
    assert_eq!(p.parts[0].edges.len(), 11);
    let edit: tectora_core::commands::ArcEdit = serde_json::from_value(serde_json::json!({
        "op": "reshape_arc", "index": 1, "bulge": 1.0, "segments": 12
    }))
    .unwrap();
    let next = tectora_core::commands::arc_edit(&p, 0, edit).unwrap();
    assert_eq!(next.parts[0].edges.len(), 15);
    let run = arcs::arc_run(&next.parts[0], 3).unwrap();
    assert_eq!((run.walls, run.bulge), (12, 1.0));
}

/// Audit r3 UX-004: a rounded corner whose walls run over the end of the
/// wall list into its start is restored too.
#[test]
fn a_rounded_corner_across_the_first_wall_is_restored() {
    let square = part_of(12.0, 10.0);
    let mut part = square.clone();
    let segs = arcs::round_corner(&mut part, 0, 3.0, None).unwrap();
    part.edges.rotate_left(2);
    let n = part.edges.len();
    assert_eq!(n, 4 + segs);
    let at = arcs::straighten(&mut part, 1).unwrap();
    assert_eq!(part.edges.len(), 4);
    assert!(
        part.edges[at].start.distance(Point2::new(0.0, 0.0)) < 1e-3,
        "{:?}",
        part.outline()
    );
    let mut a = part.outline();
    let mut b = square.outline();
    let key = |p: &Point2| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64);
    a.sort_by_key(key);
    b.sort_by_key(key);
    assert!(close_outline(&a, &b), "{a:?}");
}

fn square_cw(s: f64) -> tectora_core::RoofPart {
    let mut p = rect(s, s, [(30.0, 3.0, 0.5); 4]).parts.remove(0);
    p.edges.reverse();
    p
}

#[test]
fn p12_a_wall_of_a_clockwise_outline_bends_outward_too() {
    let mut p = square_cw(10.0);
    let a = p.edges[0].start;
    let b = p.edges[1].start;
    bend_wall(&mut p, 0, 1.0, Some(4)).unwrap();
    let mid = p.edges[2].start;
    // Outward: farther from the square's centre (5, 5) than the wall's middle.
    let wall_mid = Point2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let c = Point2::new(5.0, 5.0);
    assert!(mid.distance(c) > wall_mid.distance(c) + 0.9, "{mid:?}");
}

#[test]
fn p13_arc_walls_take_the_eave_not_the_gable() {
    // Walls: 0 eave, 1 gable, 2 eave, 3 gable. Corner 1 lies between the
    // eave 0 (before) and the gable 1 (after): the arc is eave. Corner 2
    // lies between gable 1 (before) and eave 2 (after): the arc is eave too.
    let mut p = rect(
        10.0,
        10.0,
        [
            (30.0, 3.0, 0.5),
            (90.0, 3.0, 0.0),
            (30.0, 3.0, 0.5),
            (90.0, 3.0, 0.0),
        ],
    )
    .parts
    .remove(0);
    let n = round_corner(&mut p, 2, 2.0, None).unwrap();
    assert!(
        p.edges[2..2 + n].iter().all(|e| !e.is_gable()),
        "arc after a gable is the eave after it"
    );
    let mut p = rect(
        10.0,
        10.0,
        [
            (30.0, 3.0, 0.5),
            (90.0, 3.0, 0.0),
            (30.0, 3.0, 0.5),
            (90.0, 3.0, 0.0),
        ],
    )
    .parts
    .remove(0);
    let n = round_corner(&mut p, 1, 2.0, None).unwrap();
    assert!(p.edges[1..1 + n].iter().all(|e| !e.is_gable()));
}

#[test]
fn p14_a_rounded_reflex_corner_of_an_l_stays_a_valid_outline() {
    let mut p = support::uniform(
        &[
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 5.0),
            (5.0, 5.0),
            (5.0, 10.0),
            (0.0, 10.0),
        ],
        38.0,
        3.0,
        0.5,
    );
    let before = tectora_core::geom::signed_area(&p.parts[0].outline());
    let n = round_corner(&mut p.parts[0], 3, 2.0, None).unwrap();
    let after = tectora_core::geom::signed_area(&p.parts[0].outline());
    // The inner corner is filled by the arc: the plan grows by 4 - (sector as n triangles).
    let sector = n as f64 * 0.5 * 4.0 * (PI / 2.0 / n as f64).sin();
    assert!(
        (after - before - (4.0 - sector)).abs() < 1e-3,
        "{before} -> {after}"
    );
    assert!(p.problems().is_empty(), "{:?}", p.problems());
    let geos = tectora_core::openings::generate_project(&p);
    assert!(geos[0].error.is_none(), "{:?}", geos[0].error);
}

#[test]
fn p15_the_first_corner_and_the_last_wall_wrap_around() {
    let mut p = rect(10.0, 10.0, [(30.0, 3.0, 0.5); 4]);
    let n = round_corner(&mut p.parts[0], 0, 3.0, Some(4)).unwrap();
    assert_eq!(n, 4);
    assert_eq!(p.parts[0].edges.len(), 8);
    let area = tectora_core::geom::signed_area(&p.parts[0].outline());
    let sector = 4.0 * 0.5 * 9.0 * (PI / 8.0).sin();
    assert!((area - (100.0 - 9.0 + sector)).abs() < 1e-3, "{area}");
    assert!(
        p.parts[0]
            .edges
            .iter()
            .all(|e| e.start.distance(Point2::new(0.0, 0.0)) > 0.5)
    );
    let mut q = rect(10.0, 10.0, [(30.0, 3.0, 0.5); 4]);
    bend_wall(&mut q.parts[0], 3, 5.0, Some(8)).unwrap();
    // A semicircle on the west wall (x = 0): its apex at (-5, 5).
    assert!(
        q.parts[0]
            .edges
            .iter()
            .any(|e| e.start.approx_eq(Point2::new(-5.0, 5.0), 1e-3))
    );
    assert!(q.problems().is_empty(), "{:?}", q.problems());
}

/// Cases written with `support::tower::preset_tier`: a tier copied from the
/// pyramid's and `f` reading a missing number as NaN.
mod with_preset_tiers {
    use super::*;

    /// M273: a rounded corner of so many walls that its corners turn by less
    /// than 2° is refused as too flat (the core would merge them).
    #[test]
    fn r05_a_rounded_corner_of_too_many_walls_is_too_flat() {
        let mut p = rect(20.0, 20.0, [(30.0, 3.0, 0.0); 4]);
        let part = &mut p.parts[0];
        let before = part.clone();
        let e = arcs::round_corner(part, 1, 5.0, Some(24)).unwrap_err();
        assert!(e.ends_with(&format!("({})", arcs::ARC_FLAT)), "{e}");
        assert_eq!(*part, before);
        assert!(arcs::round_corner(part, 1, 5.0, Some(8)).is_ok());
    }

    /// M277: a wall that is a direction marker is no arc wall.
    #[test]
    fn r06_a_marker_wall_is_no_arc() {
        let mut p = rect(12.0, 10.0, [(30.0, 3.0, 0.0); 4]);
        let part = &mut p.parts[0];
        let segs = arcs::bend_wall(part, 0, 2.0, None).unwrap();
        assert!(arcs::arc_run(part, 1).is_some());
        part.edges[1].direction_rad = Some(0.0);
        assert_eq!(arcs::arc_run(part, 1), None, "{segs}");
    }

    /// M281-M283: what is no arc stays no arc. A run of walls whose lengths
    /// differ, whose corners turn differently, or turn by more than 60° is not
    /// offered "Straighten" (which would delete the user's corners).
    #[test]
    fn r19_walls_that_are_no_arc_are_not_taken_for_one() {
        let part = |pts: &[(f64, f64)]| support::uniform(pts, 30.0, 3.0, 0.0).parts[0].clone();
        // A bay of three walls of unequal length, equal 30° turns.
        let step = |a: f64, l: f64, p: (f64, f64)| {
            (
                p.0 + l * a.to_radians().cos(),
                p.1 + l * a.to_radians().sin(),
            )
        };
        let chain = |lens: &[f64], turns: &[f64]| -> Vec<(f64, f64)> {
            // From (20, 0) heading up (90°), turning left by `turns` between walls; closed by a big box to the left.
            let mut pts = vec![(0.0, 0.0), (20.0, 0.0)];
            let (mut dir, mut p) = (90.0, (20.0, 0.0));
            for (k, l) in lens.iter().enumerate() {
                p = step(dir, *l, p);
                pts.push(p);
                if k < turns.len() {
                    dir += turns[k];
                }
            }
            pts.push((0.0, p.1.max(12.0) + 5.0));
            pts
        };
        // The real thing first: four walls of 2 m turning 20° each is an arc.
        let arc = part(&chain(&[2.0, 2.0, 2.0, 2.0], &[20.0, 20.0, 20.0]));
        assert!(
            arcs::arc_run(&arc, 2).is_some(),
            "four equal walls turning alike"
        );
        let uneven = part(&chain(&[2.0, 2.6, 2.0, 2.9], &[20.0, 20.0, 20.0]));
        for w in 1..=4 {
            assert_eq!(arcs::arc_run(&uneven, w), None, "unequal lengths, wall {w}");
        }
        let wobble = part(&chain(&[2.0, 2.0, 2.0, 2.0], &[20.0, 35.0, 8.0]));
        for w in 1..=4 {
            assert_eq!(arcs::arc_run(&wobble, w), None, "unequal turns, wall {w}");
        }
        let zigzag = part(&chain(&[2.0, 2.0, 2.0, 2.0], &[25.0, -25.0, 25.0]));
        for w in 1..=4 {
            assert_eq!(arcs::arc_run(&zigzag, w), None, "a zigzag, wall {w}");
        }
        let sharp = part(&chain(&[2.0, 2.0, 2.0], &[70.0, 70.0]));
        for w in 1..=3 {
            assert_eq!(arcs::arc_run(&sharp, w), None, "70° corners, wall {w}");
        }
    }

    /// M135 / M137: an arc that makes the outline cross itself is refused with
    /// a reason and the job stays as it was (not only "the editor and MCP
    /// agree"); a problem the building had before blocks no arc elsewhere.
    #[test]
    fn r23_an_arc_that_crosses_the_outline_is_refused_with_its_reason() {
        use tectora_core::commands::{ArcEdit, arc_edit};
        let p = rect(
            10.0,
            8.0,
            [
                (30.0, 3.0, 0.0),
                (90.0, 3.0, 0.0),
                (30.0, 3.0, 0.0),
                (90.0, 3.0, 0.0),
            ],
        );
        let once = arc_edit(
            &p,
            0,
            ArcEdit::BendWall {
                index: 0,
                bulge: -5.0,
                segments: None,
            },
        )
        .expect("one inward arc fits");
        let top = once.parts[0].edges.len() - 2;
        let e = arc_edit(
            &once,
            0,
            ArcEdit::BendWall {
                index: top,
                bulge: -5.0,
                segments: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "refused");
        eprintln!("refusal: {}", e.detail);
        assert!(
            e.detail.ends_with("(arc_invalid)") || e.detail.ends_with("(arc_touches)"),
            "{}",
            e.detail
        );
        assert!(
            arc_edit(
                &once,
                0,
                ArcEdit::BendWall {
                    index: top,
                    bulge: -1.0,
                    segments: None
                }
            )
            .is_ok()
        );
        assert!(arcs::outline_spoiled(&once, &once).is_none());
        // outline_spoiled on its own: an outline that crosses itself after, not before.
        let mut crossed = p.clone();
        crossed.parts[0].edges.swap(1, 2);
        let (a, b) = (
            crossed.parts[0].edges[1].start,
            crossed.parts[0].edges[2].start,
        );
        crossed.parts[0].edges[1].start = b;
        crossed.parts[0].edges[2].start = a;
        let mut bow = p.clone();
        bow.parts[0].edges[1].start = Point2::new(10.0, 9.0);
        bow.parts[0].edges[2].start = Point2::new(10.0, 1.0);
        let why = arcs::outline_spoiled(&p, &bow);
        assert!(
            why.as_deref().is_some_and(|w| w.ends_with("(arc_invalid)")),
            "{why:?}"
        );
        // The same broken outline before and after: not the arc's doing.
        assert!(arcs::outline_spoiled(&bow, &bow).is_none());
        let _ = crossed;
    }
}
