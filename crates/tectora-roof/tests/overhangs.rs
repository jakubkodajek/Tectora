//! MODEL-017 on outlines that are not one of the closed forms of
//! `closed_forms.rs`: eaves at two heights with overhangs round inside
//! and outside corners. The expected values are derived by hand in the
//! comment of each test.

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{Knot, Profile, Roof, RoofError, V2, Wall, roof};

/// The plan area of the faces, of the eave outline, and whether every
/// corner of a face is inside the outline's bounding box.
fn plan(r: &Roof) -> (f64, f64) {
    let faces: f64 = r
        .faces
        .iter()
        .map(|f| {
            let n = f.polygon.len();
            0.5 * (0..n)
                .map(|i| {
                    let (a, b) = (f.polygon[i], f.polygon[(i + 1) % n]);
                    a[0] * b[1] - a[1] * b[0]
                })
                .sum::<f64>()
        })
        .sum();
    let n = r.outline.len();
    let outline = 0.5
        * (0..n)
            .map(|i| {
                let (a, b) = (r.outline[i], r.outline[(i + 1) % n]);
                a.x * b.y - a.y * b.x
            })
            .sum::<f64>();
    (faces, outline)
}

/// A main block `[0, 10] x [0, 8]` with 45° eaves at 3 on its long sides
/// and gables on `x = 0` and `x = 10`, the overhang 0.5 all round, and a
/// lower wing `[-6, 0] x [2, 6]` with 45° eaves at 1 (overhang 0.5) and a
/// gable without an overhang at its west end.
///
/// The main roof is two planes 11 long and 4.5 wide in plan: eaves 22,
/// ridge 11, four verges of `4.5·√2`. The wing's planes are 2.5 wide and
/// their ridge is at 3.5, below the main verge everywhere over the wing
/// (the main planes are at 5 and more there). So the wing runs on under
/// the verge's overhang to the gable wall `x = 0`, 6 long: eaves 12,
/// ridge 6, two verges of `2.5·√2` at its west end and two abutments of
/// `2.5·√2` at the wall. Roofed twice is the strip `0.5 x 5` between the
/// gable wall and the main verge. No hip and no valley anywhere.
#[test]
fn a_wing_runs_under_the_verge_of_the_gable_it_meets() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (0.0, 8.0),
        (0.0, 6.0),
        (-6.0, 6.0),
        (-6.0, 2.0),
        (0.0, 2.0),
    ];
    let defs = [
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.5),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.5),
        (eave(45.0, 1.0), 0.5),
        (gable(), 0.0),
        (eave(45.0, 1.0), 0.5),
        (gable(), 0.5),
    ];
    let roof = build(&pts, &defs).unwrap();
    let s = 2f64.sqrt();
    let mut k = Case::new("wing under a verge".into());
    k.len(&roof, Eave, 34.0);
    k.len(&roof, Ridge, 17.0);
    k.len(&roof, WallValley, 5.0 * s);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        23.0 * s,
    );
    k.only(&roof, &[Eave, Ridge, WallValley, VergeLeft, VergeRight]);
    k.eq("area", roof.area(), 129.0 * s);
    k.eq("roofed twice", roof.under_overhangs, 2.5);
    k.eq("top z", max_z(&roof), 7.5);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_wing_runs_under_the_verge_of_the_gable_it_meets");
}

/// An L `(0,0) (10,0) (10,5) (5,5) (5,10) (0,10)`, every wall a 45° eave
/// with the overhang 0.5, at 1 except wall 3 on `x = 5`, at 2. That wall
/// runs from the inside corner `(5, 5)` to the outside corner `(5, 10)`.
///
/// At the inside corner the plane of wall 2 (eave line `y = 5.5`, rising
/// south) is the lower one. It runs under wall 3's overhang to the wall
/// line `x = 5` and ends there in an abutment from its eave to where it
/// is as high as wall 3's plane over the wall line, 2.5: 1.5 in plan,
/// `1.5·√2` long. The valley of the two planes starts on wall 3's eave
/// line where plane 2 is at 2, at `(5.5, 4.5)`. Roofed twice is the strip
/// `x 5..5.5` from the valley `y = x - 1` to `y = 5.5`: `0.5·(1.5 + 1)/2`.
/// At the outside corner the plane of wall 4 (eave line `y = 10.5`) is
/// the lower one: it passes over wall 3 and ends in a verge on that
/// wall's eave line from `y = 10.5` to where it is at 2, `y = 9.5`: `√2`.
///
/// Eaves: walls 0 and 5 are 11, wall 1 is 6, wall 2 runs from 10.5 to the
/// wall line 5 (5.5), wall 3 from 4.5 to 9.5 (5), wall 4 from -0.5 to 5.5
/// (6). Every plane is at 45°, so the area is the plan of the eave
/// outline, 96, and of what is roofed twice, over `cos 45°`.
#[test]
fn a_higher_eave_between_an_inside_and_an_outside_corner() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 5.0),
        (5.0, 5.0),
        (5.0, 10.0),
        (0.0, 10.0),
    ];
    let low = (eave(45.0, 1.0), 0.5);
    let defs = [
        low.clone(),
        low.clone(),
        low.clone(),
        (eave(45.0, 2.0), 0.5),
        low.clone(),
        low,
    ];
    let roof = build(&pts, &defs).unwrap();
    let s = 2f64.sqrt();
    let mut k = Case::new("higher eave on an L".into());
    k.len(&roof, Eave, 44.5);
    k.len(&roof, WallValley, 1.5 * s);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(VergeOblique),
        s,
    );
    k.only(
        &roof,
        &[Eave, Ridge, Hip, Valley, WallValley, VergeLeft, VergeRight],
    );
    k.eq("area", roof.area(), 96.625 * s);
    k.eq("roofed twice", roof.under_overhangs, 0.625);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_higher_eave_between_an_inside_and_an_outside_corner");
}

/// A block `[0, 10] x [0, 8]` with a notch `[3, 6] x [0, 2]` in its south
/// side, every wall a 45° eave with the overhang 0.5, at 1 except the
/// notch's back wall 2 on `y = 2` and its side wall 3 on `x = 6`, at 2.
///
/// Walls 2 and 3 meet at an inside corner with their eaves at one height:
/// neither runs under the other, their valley starts at the corner of the
/// eave outline `(5.5, 1.5)`. At the other inside corner `(3, 2)` wall 1
/// is the lower one: its plane (eave line `x = 3.5`, rising west) runs
/// under wall 2's overhang to the wall line `y = 2` and ends there in an
/// abutment 1.5 in plan, `1.5·√2` long; roofed twice is `0.625` as on the
/// L above. At the outside corner `(6, 0)` the plane of wall 4 (eave line
/// `y = -0.5`) passes over wall 3 and ends in a verge on `x = 5.5` from
/// `y = -0.5` to `y = 0.5`: `√2`.
///
/// Eaves: wall 0 is 4, wall 1 runs from -0.5 to the wall line 2 (2.5),
/// wall 2 from where plane 1 is at 2, `x = 2.5`, to 5.5 (3), wall 3 from
/// 1.5 to 0.5 (1), wall 4 from 5.5 to 10.5 (5), walls 5 to 7 are 9, 11
/// and 9. The eave outline is `11 x 9` less the notch `2 x 2`.
#[test]
fn eaves_at_one_height_do_not_run_under_each_other() {
    let pts = [
        (0.0, 0.0),
        (3.0, 0.0),
        (3.0, 2.0),
        (6.0, 2.0),
        (6.0, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (0.0, 8.0),
    ];
    let low = (eave(45.0, 1.0), 0.5);
    let high = (eave(45.0, 2.0), 0.5);
    let defs = [
        low.clone(),
        low.clone(),
        high.clone(),
        high,
        low.clone(),
        low.clone(),
        low.clone(),
        low,
    ];
    let roof = build(&pts, &defs).unwrap();
    let s = 2f64.sqrt();
    let mut k = Case::new("level eaves in a notch".into());
    k.len(&roof, Eave, 44.5);
    k.len(&roof, WallValley, 1.5 * s);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(VergeOblique),
        s,
    );
    k.only(
        &roof,
        &[Eave, Ridge, Hip, Valley, WallValley, VergeLeft, VergeRight],
    );
    k.eq("area", roof.area(), 95.625 * s);
    k.eq("roofed twice", roof.under_overhangs, 0.625);
    // The valley of the level eaves starts at the corner of the outline.
    let at_corner = roof.lines.iter().any(|l| {
        l.kind == Valley
            && [l.a, l.b]
                .iter()
                .any(|p| (p[0] - 5.5).abs() < 1e-7 && (p[1] - 1.5).abs() < 1e-7)
    });
    assert!(at_corner, "no valley from (5.5, 1.5)");
    let mut r = Report::default();
    r.add(k);
    r.finish("eaves_at_one_height_do_not_run_under_each_other");
}

/// The 15° plane of wall 7 (eave at 3 on `y = 9.8`) is over wall 5's wall
/// line `x = 6` below that wall's eave at 4. Wall 5's eave line `x = 6.8`
/// is outside wall 7's corner, so the lower plane passes over wall 5 and
/// ends on its eave line; what is roofed twice is what the lower planes
/// have under wall 5's overhang, `0.4·(2/√3 + 0.8/3)` (wall 4's 60° plane
/// from its eave line `y = 8.8` to where it is as high as wall 5's plane).
/// The roof once left the corner `x 6..6.8`, `y 8.8..9` of the eave
/// outline bare (review of 2026-12-14) and was then refused; under
/// MODEL-017 as it is now it has an answer: the eave outline is covered
/// once, and twice only under that overhang.
#[test]
fn a_plane_passes_over_a_higher_wall_beside_it() {
    let pts = [
        (0.0, 0.0),
        (11.0, 0.0),
        (11.0, 6.0),
        (9.0, 6.0),
        (9.0, 8.0),
        (6.0, 8.0),
        (6.0, 9.0),
        (4.0, 9.0),
        (4.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(60.0, 3.0), 0.3),
        (eave(25.0, 3.0), 0.0),
        (eave(25.0, 3.4), 0.0),
        (eave(38.0, 3.4), 0.5),
        (eave(60.0, 3.0), 0.8),
        (eave(30.0, 4.0), 0.8),
        (gable(), 0.0),
        (eave(15.0, 3.0), 0.8),
        (gable(), 0.8),
        (eave(60.0, 3.0), 0.0),
    ];
    let roof = build(&pts, &defs).unwrap();
    let twice = 0.4 * (2.0 / 3f64.sqrt() + 0.8 / 3.0);
    let (faces, outline) = plan(&roof);
    let mut k = Case::new("plane over a higher wall".into());
    k.eq("roofed twice", roof.under_overhangs, twice);
    k.eq("plan", faces, outline + twice);
    k.len(&roof, ShedTop, 0.2);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_plane_passes_over_a_higher_wall_beside_it");
}

/// Wall 6's plane (60°, eave at 4, overhang 0.8) stands between an inside
/// corner and wall 5 with a lower eave. It was once carried on past its
/// wall and out beyond wall 4's eave line (review of 2026-12-14) and was
/// then refused. Under MODEL-017 as it is now the eave outline is covered
/// once, and twice only where a lower plane runs under wall 6's overhang:
/// no face leaves the outline.
#[test]
fn an_overhang_stays_inside_the_eave_outline() {
    let pts = [
        (7.93, 5.41),
        (4.34, 6.73),
        (-2.74, 5.8),
        (-4.8, 2.85),
        (-4.03, -2.68),
        (-2.02, -7.3),
        (1.95, -3.92),
        (6.78, -2.52),
    ];
    let defs = [
        (eave(60.0, 3.0), 0.5),
        (eave(45.0, 3.0), 0.0),
        (eave(60.0, 3.0), 0.3),
        (gable(), 0.0),
        (eave(38.0, 4.0), 0.8),
        (eave(15.0, 3.0), 0.0),
        (eave(60.0, 4.0), 0.8),
        (gable(), 0.0),
    ];
    let roof = build(&pts, &defs).unwrap();
    let (faces, outline) = plan(&roof);
    let mut k = Case::new("overhang inside the outline".into());
    k.eq("plan", faces, outline + roof.under_overhangs);
    // Every corner of a face is inside the eave outline or on it.
    let n = roof.outline.len();
    for f in &roof.faces {
        for p in &f.polygon {
            let mut winding = 0.0;
            let mut on = false;
            for i in 0..n {
                let (a, b) = (roof.outline[i], roof.outline[(i + 1) % n]);
                let (ax, ay, bx, by) = (a.x - p[0], a.y - p[1], b.x - p[0], b.y - p[1]);
                let cross = ax * by - ay * bx;
                let dot = ax * bx + ay * by;
                if cross.abs() < 1e-6 && dot <= 1e-6 {
                    on = true;
                }
                winding += cross.atan2(dot);
            }
            if !on && winding.abs() < 1.0 {
                k.errors
                    .push(format!("a face corner outside at {:.4} {:.4}", p[0], p[1]));
            }
        }
    }
    let mut r = Report::default();
    r.add(k);
    r.finish("an_overhang_stays_inside_the_eave_outline");
}

/// A house `[0, l] x [0, d]` with a gable roof whose north eave is at `eh`
/// west of `x = c` and at `el`, lower, east of it; the south eave is at
/// `eh` west of `c` when `both` is set and at `el` all along otherwise.
/// Where an eave steps, a gable without length stands that faces east and
/// has the overhang `o`: the higher roof ends in a verge `o` beyond the
/// step. Every plane is at `p`, the eaves have the overhang `v`, the end
/// gables none.
///
/// West of the step the ridge is at `yr`, where the south and the north
/// plane are level: `d/2` with `both`, else `d/2 + (eh - el) / (2·tan p)`.
/// East of it the ridge is at `d/2`. The lower north plane runs under the
/// verge to the step wall `x = c` and ends there in an abutment from its
/// eave to its ridge, `(d/2 + v) / cos p`; so does the south one with
/// `both`. Under the verge lies, on the north side, the strip `o` wide
/// from the ridge `d/2` to the eave line: under the higher north plane
/// and, between `d/2` and `yr`, under the south plane where it goes on
/// past the lower ridge. Roofed twice is `o·(d/2 + v)` a side.
///
/// Eaves: the higher ones reach to `c + o`, the lower ones start at `c`.
/// Ridges: `c + o` west, and `l - c` east, also under the verge with
/// `both`: there the two lower planes meet. Without it the south plane
/// goes on over the lower ridge as the verge strip, the lower north plane
/// ends on its underside and there is no line: `l - c - o`. Verges:
/// both ends of the house, `(d + 2v) / cos p` each, and at `x = c + o` the
/// planes of the higher roof from the ridge of the lower one up or down
/// to their own eave or ridge: `(d/2 + v) / cos p` a side.
#[test]
fn a_lower_roof_runs_under_the_verge_at_a_step_in_the_eaves() {
    let mut r = Report::default();
    for (both, p, eh, el, o, v) in [
        (true, 40.0, 4.0, 2.6, 0.4, 0.4),
        (false, 40.0, 4.0, 2.6, 0.4, 0.4),
        (false, 43.0, 4.0, 2.601, 0.4, 0.4),
        (true, 30.0, 3.5, 3.0, 0.6, 0.2),
        (false, 35.0, 3.2, 3.0, 0.3, 0.5),
    ] {
        let (l, d, c) = (12.0, 6.0, 5.0);
        let wall = |a: (f64, f64), b: (f64, f64), profile: Profile, overhang: f64| Wall {
            a: V2::new(a.0, a.1),
            b: V2::new(b.0, b.1),
            overhang,
            eave_wall: profile != Profile::vertical(),
            profile,
            yields: false,
            direction: None,
        };
        let step = |at: (f64, f64)| Wall {
            direction: Some(V2::new(0.0, 1.0)),
            ..wall(at, at, gable(), o)
        };
        let mut walls = Vec::new();
        if both {
            walls.push(wall((0.0, 0.0), (c, 0.0), eave(p, eh), v));
            walls.push(step((c, 0.0)));
            walls.push(wall((c, 0.0), (l, 0.0), eave(p, el), v));
        } else {
            walls.push(wall((0.0, 0.0), (l, 0.0), eave(p, el), v));
        }
        walls.push(wall((l, 0.0), (l, d), gable(), 0.0));
        walls.push(wall((l, d), (c, d), eave(p, el), v));
        walls.push(step((c, d)));
        walls.push(wall((c, d), (0.0, d), eave(p, eh), v));
        walls.push(wall((0.0, d), (0.0, 0.0), gable(), 0.0));
        let mut k = Case::new(format!(
            "step both={both} p={p} eh={eh} el={el} o={o} v={v}"
        ));
        match roof(&walls) {
            Ok(roof) => {
                let half = 0.5 * d + v;
                let sides = if both { 2.0 } else { 1.0 };
                k.len(
                    &roof,
                    Eave,
                    (c + o) + (l - c) + if both { (c + o) + (l - c) } else { l },
                );
                k.len(&roof, Ridge, (c + o) + (l - c) - if both { 0.0 } else { o });
                k.len(&roof, WallValley, sides * half / cos(p));
                k.eq(
                    "verges",
                    roof.length(VergeLeft) + roof.length(VergeRight),
                    (2.0 * (d + 2.0 * v) + sides * half) / cos(p),
                );
                k.only(&roof, &[Eave, Ridge, WallValley, VergeLeft, VergeRight]);
                k.eq("roofed twice", roof.under_overhangs, sides * o * half);
                k.eq(
                    "area",
                    roof.area(),
                    ((c + o) * (d + 2.0 * v) + (l - c - o) * (d + 2.0 * v) + sides * o * half)
                        / cos(p),
                );
                let yr = if both {
                    0.5 * d
                } else {
                    0.5 * d + (eh - el) / (2.0 * tan(p))
                };
                k.eq("top z", max_z(&roof), eh + (d + v - yr) * tan(p));
            }
            Err(e) => k.errors.push(format!("{e:?}")),
        }
        r.add(k);
    }
    r.finish("a_lower_roof_runs_under_the_verge_at_a_step_in_the_eaves");
}

/// An L whose inner wall 2 on `y = 4` has its eave at 6.5 and the overhang
/// 0.5, every other wall a 30° eave at 3. The roof of the others closes at
/// `3 + 5·tan 30° = 5.89`, below that eave: wall 2 never has a plane, and
/// the planes that run into it from inside end on it below its eave. Its
/// overhang would be the lower end of a plane that is not there: refused
/// by name. Without the overhang the wall is an upright face the roof ends
/// on: the south plane, 4.5 from its eave line, is the highest there.
#[test]
fn an_overhang_whose_eave_is_above_the_roof_is_refused() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ];
    let low = (eave(30.0, 3.0), 0.5);
    let mut defs = vec![low.clone(); 6];
    defs[2] = (eave(30.0, 6.5), 0.5);
    match build(&pts, &defs) {
        Err(RoofError::NotCovered(what)) => assert!(what.contains("has no plane"), "{what}"),
        Ok(r) => panic!("a roof of {:.4} m²", r.area()),
        Err(e) => panic!("{e:?}"),
    }
    defs[2].1 = 0.0;
    let roof = build(&pts, &defs).unwrap();
    assert!(roof.faces.iter().all(|f| f.wall != 2));
    assert!((max_z(&roof) - (3.0 + 4.5 * tan(30.0))).abs() < 1e-9);
}

/// The faces of a wall that stands back keep the segment numbers of its
/// profile, also where the overhang ends exactly at a pitch break: here
/// the bump's planes come 0.5 forward over the metre from 3.5 to 4.5, the
/// height of their break.
#[test]
fn segments_keep_their_numbers_under_an_overhang() {
    let (m, n, w, d) = (12.0, 8.0, 4.0, 2.0);
    let x0 = 0.5 * (m - w);
    let pts = [
        (0.0, 0.0),
        (x0, 0.0),
        (x0, -d),
        (x0 + w, -d),
        (x0 + w, 0.0),
        (m, 0.0),
        (m, n),
        (0.0, n),
    ];
    let bump = Profile::new(vec![
        Knot { z: 3.5, slope: 0.5 },
        Knot { z: 4.5, slope: 1.0 },
    ])
    .unwrap();
    let defs = [
        (eave(40.0, 3.0), 0.5),
        (bump.clone(), 0.5),
        (gable(), 0.5),
        (bump, 0.5),
        (eave(40.0, 3.0), 0.5),
        (gable(), 0.5),
        (eave(40.0, 3.0), 0.5),
        (gable(), 0.5),
    ];
    let walls = walls(&pts, &defs);
    let roof = roof(&walls).unwrap();
    for wall in [1, 3] {
        let mut seen: Vec<(usize, f64)> = roof
            .faces
            .iter()
            .filter(|f| f.wall == wall)
            .map(|f| (f.segment, f.slope))
            .collect();
        seen.sort_by_key(|a| a.0);
        seen.dedup();
        assert_eq!(seen, vec![(1, 0.5), (2, 1.0)], "wall {wall}");
    }
}

/// A house `[0, 10] x [0, 6]`, everything at 45° with an overhang of 0.5,
/// gables without overhang on `x = 0` and `x = 10`. The south eave is at
/// 3. The north eave is at 3 from `x = 0` to 4 (plane B, `z = 9.5 - y`)
/// and at 5 from there on (plane A, `z = 11.5 - y`), and at the step
/// stands a wall without length whose plane rises east from 5 (plane P,
/// `z = 1.5 + x` from its eave line `x = 3.5`). The south plane is S,
/// `z = 3.5 + y`.
///
/// The wall without length is the higher eave at an inside corner
/// (MODEL-017): below 5 it stands on its wall line `x = 4`, so B runs on
/// under its overhang to that line. B's eave is 4 long, and B ends on the
/// wall from `(4, 6.5, 3)` to where it meets P, `(4, 4, 5.5)`: `2.5·√2`.
/// P's own eave is the 2 m of `x = 3.5` between B (`y = 4.5`) and A's eave
/// line. Roofed twice is the strip `x` 3.5 to 4 from the valley of B and P
/// (`x + y = 8`) to `y = 6.5`: `0.5·(2 + 2.5)/2`.
///
/// Lines: ridges B/S on `y = 3` to `x = 5` and A/S on `y = 4` from `x = 6`
/// (9); the valley B/P from `(3.5, 4.5, 5)` to `(5, 3, 6.5)`, `1.5·√3`;
/// hips A/P from `(3.5, 6.5, 5)` to `(6, 4, 7.5)` and P/S from
/// `(5, 3, 6.5)` to there, `3.5·√3`; eaves 10 + 4 + 6.5 + 2; verges on the
/// gables `(4.5 + 2.5 + 3.5 + 3.5)·√2`. The plan is the eave outline, 70.
#[test]
fn a_wall_without_length_at_a_step_in_the_eaves_stands_back() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (4.0, 6.0),
        (4.0, 6.0),
        (0.0, 6.0),
    ];
    let defs = [
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.0),
        (eave(45.0, 5.0), 0.5),
        (eave(45.0, 5.0), 0.5),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.0),
    ];
    let mut ws = walls(&pts, &defs);
    ws[3].direction = Some(V2::new(0.0, -1.0));
    let roof = roof(&ws).unwrap();
    let (r2, r3) = (2f64.sqrt(), 3f64.sqrt());
    let mut k = Case::new("point wall at an eave step".into());
    k.len(&roof, Eave, 22.5);
    k.len(&roof, Ridge, 9.0);
    k.len(&roof, Valley, 1.5 * r3);
    k.len(&roof, Hip, 3.5 * r3);
    k.len(&roof, WallValley, 2.5 * r2);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(VergeOblique),
        14.0 * r2,
    );
    k.eq("roofed twice", roof.under_overhangs, 1.125);
    k.eq("area", roof.area(), 71.125 * r2);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_wall_without_length_at_a_step_in_the_eaves_stands_back");
}

/// A main block `[0, 10] x [0, 8]` with 45° eaves at 3 on `y = 0` and
/// `y = 8` (planes `z = 3 + y` and `z = 11 - y`, ridge on `y = 4` at 7),
/// widened to `x = 12` south of `y = 5`. The step `y = 5`, `x` from 10 to
/// 12, is an eave at 4 whose 45° plane `z = 9 - y` rises south, away from
/// the gable on `x = 10` north of it; that gable has an overhang of 0.5,
/// no other wall has one.
///
/// At the inside corner `(10, 5)` the north plane over the gable is at 6,
/// two metres above the step's eave. So the gable wall's face goes on
/// south along `x = 10` as the cheek between the two roofs, and the main
/// roof's verge goes on along `x = 10.5` over the lower plane. The lower
/// plane is 2 wide (`x` from 10 to 12) and ends where it meets the south
/// plane, on `y = 3` at 6: an abutment of `2·√2` on the cheek, an eave
/// of 2, and a ridge of 1.5 from `x = 12` to the verge. Under the verge
/// the south plane goes on over that line and the lower plane ends on its
/// underside: no line there.
///
/// Eaves: 12 + 2 + 10.5. Ridges: 10.5 + 1.5. Verges: `8·√2` on `x = 0`,
/// `5·√2` on `x = 12` (3 of the south plane, 2 of the lower one) and
/// `5·√2` on `x = 10.5` (4 of the north plane, 1 of the south one). In
/// plan the south plane has `12·3 + 10.5·1`, the north one `10.5·4`, the
/// lower one `2·2`: 92.5, of which the strip `0.5 x 2` under the verge is
/// roofed twice. No hip and no valley.
#[test]
fn the_cheek_beyond_a_gable_stays_on_its_wall_line() {
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 5.0),
        (10.0, 5.0),
        (10.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(45.0, 3.0), 0.0),
        (gable(), 0.0),
        (eave(45.0, 4.0), 0.0),
        (gable(), 0.5),
        (eave(45.0, 3.0), 0.0),
        (gable(), 0.0),
    ];
    let roof = build(&pts, &defs).unwrap();
    let r2 = 2f64.sqrt();
    let mut k = Case::new("cheek beyond a gable".into());
    k.len(&roof, Eave, 24.5);
    k.len(&roof, Ridge, 12.0);
    k.len(&roof, Valley, 0.0);
    k.len(&roof, Hip, 0.0);
    k.len(&roof, WallValley, 2.0 * r2);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(VergeOblique),
        18.0 * r2,
    );
    k.eq("roofed twice", roof.under_overhangs, 1.0);
    k.eq("area", roof.area(), 92.5 * r2);
    let mut r = Report::default();
    r.add(k);
    r.finish("the_cheek_beyond_a_gable_stays_on_its_wall_line");
}

/// A main block `[4, 10] x [0, 10]` with 45° eaves on `y = 0` at 4 and on
/// `y = 10` at 4.5 (planes `z = 4 + y` and `z = 14.5 - y`, ridge on
/// `y = 5.25`) and a lower wing `[0, 4] x [4, 10]` against its west side,
/// with 45° eaves at 3 on `y = 4` and `y = 10` and its ridge on `y = 7` at
/// 6. The main block's west side is a gable from `y = 0` to 4 with an
/// overhang of 0.2, and where the north eave steps from 4.5 down to 3, at
/// `(4, 10)`, stands a gable without length with the same overhang. No
/// other wall has an overhang.
///
/// So two walls of two eave heights have their overhang on the one strip
/// `x` from 3.8 to 4. The main roof's verge runs along `x = 3.8` from end
/// to end, on the south plane to the ridge and on the north one beyond;
/// the wing runs under it to `x = 4` and ends there, each plane in an
/// abutment of `3·√2`. Nothing of the wing lies in the strip but its two
/// planes, each on its own side of its ridge.
///
/// Eaves: 4 + 4 of the wing, 6.2 + 6.2 of the main block. Ridges: 4 and
/// 6.2. Verges: `6·√2` on `x = 0`, `10·√2` on `x = 10` and `10·√2` on
/// `x = 3.8`. In plan the main roof is `6.2 x 10`, the wing `4 x 6`, and
/// the strip `0.2 x 6` over the wing is roofed twice.
#[test]
fn two_gables_in_line_with_eaves_at_two_heights_share_one_verge() {
    let w = |a: (f64, f64), b: (f64, f64), profile: Profile, overhang: f64| Wall {
        a: V2::new(a.0, a.1),
        b: V2::new(b.0, b.1),
        overhang,
        eave_wall: profile != Profile::vertical(),
        profile,
        yields: false,
        direction: None,
    };
    let walls = [
        w((0.0, 4.0), (4.0, 4.0), eave(45.0, 3.0), 0.0),
        w((4.0, 4.0), (4.0, 0.0), gable(), 0.2),
        w((4.0, 0.0), (10.0, 0.0), eave(45.0, 4.0), 0.0),
        w((10.0, 0.0), (10.0, 10.0), gable(), 0.0),
        w((10.0, 10.0), (4.0, 10.0), eave(45.0, 4.5), 0.0),
        Wall {
            direction: Some(V2::new(0.0, -1.0)),
            ..w((4.0, 10.0), (4.0, 10.0), gable(), 0.2)
        },
        w((4.0, 10.0), (0.0, 10.0), eave(45.0, 3.0), 0.0),
        w((0.0, 10.0), (0.0, 4.0), gable(), 0.0),
    ];
    let roof = roof(&walls).unwrap();
    let r2 = 2f64.sqrt();
    let mut k = Case::new("two gables in line".into());
    k.len(&roof, Eave, 20.4);
    k.len(&roof, Ridge, 10.2);
    k.len(&roof, WallValley, 6.0 * r2);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        26.0 * r2,
    );
    k.only(&roof, &[Eave, Ridge, WallValley, VergeLeft, VergeRight]);
    k.eq("roofed twice", roof.under_overhangs, 1.2);
    k.eq("area", roof.area(), 86.0 * r2);
    let mut r = Report::default();
    r.add(k);
    r.finish("two_gables_in_line_with_eaves_at_two_heights_share_one_verge");
}

/// A house `[0, 6] x [0, 8]` with 45° eaves at 3 on its east and north
/// walls, no overhang, a gable on the south. On the west the eave of the
/// southern 5 m is at 4.5 with the overhang 0.5; the northern 3 m is a
/// gable with the overhang 0.3, and at the step `(0, 5)` stands a gable
/// without length with the overhang 0.3: the verge of the higher eave's
/// plane beyond its end.
///
/// The west plane `z = 5 + x` meets the east plane `z = 9 - x` in a ridge
/// on `x = 2` from the south gable to `y = 4`, 4 m at height 7, and the
/// north plane `z = 11 - y` in a hip on `y = 6 - x` from there down to the
/// verge line of the gable, `(-0.3, 6.3, 4.7)`: `2.3 * sqrt(3)`. The east
/// and north planes meet in a hip from `(6, 8, 3)` to `(2, 4, 7)`:
/// `4 * sqrt(3)`. Nothing is roofed twice and every point of the plan is
/// under one plane of 45°: the area is the plan area times `sqrt(2)`. The
/// plan is the house, 48, the overhang of the west eave, `0.5 x 5`, the
/// verge of the gable, `0.3 x 3`, and what the verge of the west plane
/// adds beside that, `0.2 x 0.3`: 51.46.
#[test]
fn a_gable_without_length_keeps_the_verge_of_the_higher_eave_beside_it() {
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 8.0),
        (0.0, 8.0),
        (0.0, 5.0),
        (0.0, 5.0),
    ];
    let defs = [
        (gable(), 0.0),
        (eave(45.0, 3.0), 0.0),
        (eave(45.0, 3.0), 0.0),
        (gable(), 0.3),
        (gable(), 0.3),
        (eave(45.0, 4.5), 0.5),
    ];
    let mut ws = walls(&pts, &defs);
    ws[4].direction = Some(V2::new(-1.0, 0.0));
    let roof = roof(&ws).unwrap();
    let mut k = Case::new("gable without length at an eave step".into());
    k.eq("area", roof.area(), 51.46 * 2f64.sqrt());
    k.eq("roofed twice", roof.under_overhangs, 0.0);
    k.len(&roof, Ridge, 4.0);
    k.len(&roof, Hip, 6.3 * 3f64.sqrt());
    k.len(&roof, Valley, 0.0);
    let mut r = Report::default();
    r.add(k);
    r.finish("a gable without length at an eave step");
}

/// The house of `a_wing_runs_under_the_verge_of_the_gable_it_meets`,
/// mirrored: a main block `[0, 10] x [0, 8]` with 45° eaves at 3 and a
/// lower wing `[10, 14] x [2, 6]` with 45° eaves at 1 on its east gable
/// `x = 10`; overhang 0.5 everywhere but on the wing's own gable. To the
/// north stands a cross wing `[4, 10] x [8, 10]` with eaves at 3 on
/// `x = 4` and `x = 10` and a gable on `y = 10`. Its east wall goes on in
/// the line of the main gable, and between the two, at `(10, 8)`, a wall
/// without length carries the main north plane `z = 11.5 - y` on.
///
/// The gable `x = 10` stands on its wall line below the planes over it,
/// so that the wing runs under the verge; the cross wing's wall in the
/// same line stands on it too, and the three still meet in one point.
///
/// Main roof: eaves `y = -0.5` (11) and `y = 8.5` west of the cross wing
/// (4); ridge on `y = 4` at 7.5 from verge to verge (11); verges on
/// `x = -0.5` and `x = 10.5`, `4.5·√2` on each plane (`18·√2`). Cross
/// wing: eaves on `x = 3.5` and `x = 10.5` from `y = 8.5` to 10.5 (2 + 2);
/// ridge on `x = 7` at 6.5 from where the north plane is that high,
/// `y = 5`, to the verge `y = 10.5` (5.5); two verges of `3.5·√2`; a
/// valley from each of `(3.5, 8.5, 3)` and `(10.5, 8.5, 3)` to
/// `(7, 5, 6.5)`, `3.5·√3`. Wing: eaves 4 + 4, ridge 4 at 3.5, two verges
/// of `2.5·√2` on `x = 14` and two abutments of `2.5·√2` on `x = 10`.
/// In plan: `11 x 9`, `7 x 2` and the wing's `4 x 5`, of which the strip
/// `0.5 x 5` under the main verge is roofed twice.
#[test]
fn a_wall_in_line_with_a_gable_that_stands_back_stands_back_with_it() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 2.0),
        (14.0, 2.0),
        (14.0, 6.0),
        (10.0, 6.0),
        (10.0, 8.0),
        (10.0, 8.0),
        (10.0, 10.0),
        (4.0, 10.0),
        (4.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.5),
        (eave(45.0, 1.0), 0.5),
        (gable(), 0.0),
        (eave(45.0, 1.0), 0.5),
        (gable(), 0.5),
        (eave(45.0, 3.0), 0.5),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.5),
        (eave(45.0, 3.0), 0.5),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.5),
    ];
    let mut ws = walls(&pts, &defs);
    ws[6].direction = Some(V2::new(-1.0, 0.0));
    let roof = roof(&ws).unwrap();
    let (r2, r3) = (2f64.sqrt(), 3f64.sqrt());
    let mut k = Case::new("cross wing in line with a gable that stands back".into());
    k.len(&roof, Eave, 11.0 + 4.0 + 2.0 + 2.0 + 8.0);
    k.len(&roof, Ridge, 11.0 + 5.5 + 4.0);
    k.len(&roof, Valley, 7.0 * r3);
    k.len(&roof, WallValley, 5.0 * r2);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        (18.0 + 7.0 + 5.0) * r2,
    );
    k.only(
        &roof,
        &[Eave, Ridge, Valley, WallValley, VergeLeft, VergeRight],
    );
    k.eq("area", roof.area(), 133.0 * r2);
    k.eq("roofed twice", roof.under_overhangs, 2.5);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_wall_in_line_with_a_gable_that_stands_back_stands_back_with_it");
}

/// A wall that stands on its wall line only because it goes on in the
/// line of one that does is not refused for having no plane (MODEL-017
/// refuses that only where a lower eave runs into the wall itself). On
/// the outline `(0,0) (14,0) (14,4) (13,4) (7,4) (7,8) (0,8)` the wall
/// from `(14, 4)` to `(13, 4)` has its eave at 3 beside an east eave at
/// 1, whose 30° plane has closed the roof there below 3: it carries no
/// plane, so its pitch changes nothing. With the pitch of the wall it
/// goes on into it is one wall with that; with another pitch the roof is
/// the same roof.
#[test]
fn a_wall_that_stands_back_with_its_neighbour_is_not_refused_for_having_no_plane() {
    let pts = [
        (0.0, 0.0),
        (14.0, 0.0),
        (14.0, 4.0),
        (13.0, 4.0),
        (7.0, 4.0),
        (7.0, 8.0),
        (0.0, 8.0),
    ];
    let with = |pitch: f64| {
        [
            (eave(45.0, 3.0), 0.5),
            (eave(30.0, 1.0), 0.5),
            (eave(pitch, 3.0), 0.5),
            (eave(45.0, 3.0), 0.5),
            (gable(), 0.5),
            (eave(45.0, 3.0), 0.5),
            (gable(), 0.5),
        ]
    };
    let one = build(&pts, &with(45.0)).unwrap();
    let other = build(&pts, &with(30.0)).unwrap();
    let mut k = Case::new("a wall without a plane in line with one that stands back".into());
    k.eq("area", other.area(), one.area());
    k.eq("roofed twice", other.under_overhangs, one.under_overhangs);
    for kind in [Eave, Ridge, Hip, Valley, WallValley, VergeLeft, VergeRight] {
        k.len(&other, kind, one.length(kind));
    }
    let mut r = Report::default();
    r.add(k);
    r.finish("a_wall_that_stands_back_with_its_neighbour_is_not_refused_for_having_no_plane");
}

/// A bay with a higher eave on a wall shorter than the overhang of the
/// lower eave beside it (MODEL-017). A house `[0, 12] x [0, 10]` with 45°
/// eaves at 3 and an overhang of 0.5 has a pointed bay on its west wall
/// between `y = 4` and `y = 6`: walls from `(0, 6)` to `(-0.25, 6)`, on
/// to the nose `(-1.25, 5)`, back to `(-0.25, 4)` and to `(0, 4)`, all
/// 45° with eaves at 6 and an overhang of 0.5. The two walls of 0.25
/// lie wholly under the overhang of the house's west eave (0.5): in the
/// eave outline they have no side, and they come into the roof where
/// the west plane `M: z = 3.5 + x` has passed them.
///
/// Bay: the plane of the north wall is `N: z = 12.5 - y` from its eave
/// line `y = 6.5`, the south one its mirror in `y = 5`, the two nose
/// planes start on `y - x = 6.25 + √2/2` and `x + y = 3.75 - √2/2`. `N`
/// and its mirror meet in a ridge on `y = 5` at 7.5, from where the nose
/// planes reach it, `x = √2 - 1.25`, to where `M` is that high, `x = 4`.
/// `N` meets `M` on `x + y = 9`, a valley from `(4, 5, 7.5)` to the eave
/// at `(2.5, 6.5, 6)`, `1.5·√3`. The eave of `N` runs on `y = 6.5` from
/// the corner with the nose plane, `x = 0.25 - √2/2`, to `x = 2.5`; the
/// nose eaves run from there to the nose `(-1.25 - √2/2, 5)`, `1.5·√2`
/// each. Hips: the nose planes meet on `y = 5` from the nose at 6 to the
/// ridge at 7.5 over `1.5·√2` in plan (`1.5·√3`); each meets `N` or its
/// mirror from the eave corner to the ridge, over `(1.5·√2 - 1.5, 1.5)`
/// in plan and 1.5 up.
///
/// House: the ridge on `y = 5` from `x = 5` to 7 at 8.5, four hips of
/// `5.5·√3`, eaves all round the `13 x 11` eave outline but on `x = -0.5`
/// between the lines of the bay's short walls (`y` 4 to 6): the overhang
/// of the west wall ends square at the end of its wall, on the line of
/// the higher wall there, as it does on a higher wall that is longer
/// than the overhang. So `M` ends on `y = 6` from its eave `(-0.5, 6, 3)`
/// to where `N` is over it, `(3, 6, 6.5)` (`3.5·√2`), and the same on
/// `y = 4`.
///
/// In plan: the `13 x 11` eave outline and the nose beyond `x = -0.5`, a
/// triangle of `(0.75 + √2/2)²`. Under the bay's overhangs `M` is roofed
/// twice: under `N`'s, between `y = 6` and 6.5 from the hip to
/// `x + y = 9` (`1.375 + √2/8`), and under the nose plane's north of
/// `y = 6` and east of `x = -0.5` (`(√2 - 1)/4 - 1/32`: the part east of
/// `x = -0.5` less the triangle south of `y = 6`, where there is no
/// `M`); the same to the south.
#[test]
fn a_wall_shorter_than_the_overhang_of_a_lower_eave_beside_it_comes_into_the_roof() {
    let r2 = 2f64.sqrt();
    let r3 = 3f64.sqrt();
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 10.0),
        (0.0, 10.0),
        (0.0, 6.0),
        (-0.25, 6.0),
        (-1.25, 5.0),
        (-0.25, 4.0),
        (0.0, 4.0),
    ];
    let low = || (eave(45.0, 3.0), 0.5);
    let high = || (eave(45.0, 6.0), 0.5);
    let defs = [
        low(),
        low(),
        low(),
        low(),
        high(),
        high(),
        high(),
        high(),
        low(),
    ];
    let roof = roof(&walls(&pts, &defs)).unwrap();
    let mut k = Case::new("bay on walls shorter than the overhang beside them".into());
    k.len(&roof, Ridge, 2.0 + 5.25 - r2);
    k.len(&roof, Valley, 3.0 * r3);
    k.len(
        &roof,
        Eave,
        48.0 - 2.0 + 2.0 * (2.25 + r2 / 2.0) + 2.0 * 1.5 * r2,
    );
    let side = ((1.5 * r2 - 1.5).powi(2) + 1.5 * 1.5 + 1.5 * 1.5).sqrt();
    k.len(&roof, Hip, 22.0 * r3 + 1.5 * r3 + 2.0 * side);
    k.len(&roof, WallValley, 2.0 * 3.5 * r2);
    k.only(&roof, &[Eave, Ridge, Valley, Hip, WallValley]);
    let twice = 2.0 * (1.375 + r2 / 8.0 + (r2 - 1.0) / 4.0 - 1.0 / 32.0);
    k.eq("roofed twice", roof.under_overhangs, twice);
    let nose = (0.75 + r2 / 2.0).powi(2);
    k.eq("area", roof.area(), (143.0 + nose + twice) * r2);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_wall_shorter_than_the_overhang_of_a_lower_eave_beside_it_comes_into_the_roof");
}

/// A wall shorter than the lower overhang beside it that never comes
/// into the roof (MODEL-017): the roof would be one without that wall, so
/// it is refused by name. Here the wall of 0.25 m on `x = 0.25` (eave 6)
/// stands beside a wall of 0.25 m with an eave at 3 and an overhang of
/// 0.3, between two more walls with eaves at 6; the sweep never brings
/// it in.
#[test]
fn a_wall_under_a_lower_overhang_that_never_comes_into_the_roof_is_refused() {
    let pts = [
        (0.0, 0.0),
        (7.25, 0.0),
        (7.25, 8.5),
        (1.25, 8.5),
        (1.25, 6.25),
        (0.25, 6.25),
        (0.25, 6.0),
        (0.0, 6.0),
    ];
    let defs = [
        (eave(45.0, 6.0), 0.0),
        (eave(30.0, 6.0), 0.8),
        (eave(45.0, 6.0), 0.8),
        (eave(45.0, 3.0), 0.5),
        (eave(45.0, 6.0), 0.5),
        (eave(30.0, 6.0), 0.5),
        (eave(45.0, 3.0), 0.3),
        (eave(45.0, 6.0), 0.5),
    ];
    match roof(&walls(&pts, &defs)) {
        Err(tectora_roof::RoofError::NotCovered(why)) => {
            assert!(why.contains("has no plane"), "{why}")
        }
        other => panic!("{:?}", other.map(|r| r.area())),
    }
}

/// A house with a small bay in its west wall and eaves at 3 and 6 (found
/// by the random comparison of 2026-12-15, case 8637). Below the
/// overhangs the line of a wall that stands back cuts a wall of the bay
/// off, and the corner of the planes beside that wall never reaches its
/// line: it has no part below the overhangs and the roof is calculated
/// all the same (MODEL-017). What the roof must be is not derived here;
/// refusing every such roof is what this guards against.
#[test]
fn a_wall_cut_off_below_the_overhangs_that_never_comes_in_does_not_refuse_the_roof() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (0.0, 6.0),
        (0.0, 3.0),
        (-0.75, 3.0),
        (-1.25, 2.5),
        (-0.75, 2.0),
        (0.0, 2.0),
    ];
    let defs = [
        (eave(38.0, 6.0), 0.3),
        (eave(45.0, 6.0), 0.5),
        (eave(45.0, 3.0), 0.8),
        (eave(38.0, 6.0), 0.0),
        (eave(45.0, 3.0), 0.0),
        (eave(30.0, 6.0), 0.0),
        (eave(45.0, 6.0), 0.8),
        (eave(45.0, 6.0), 0.5),
        (eave(45.0, 3.0), 0.5),
    ];
    let r = build(&pts, &defs).unwrap();
    assert!(r.area() > 0.0);
}
