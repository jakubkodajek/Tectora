//! MODEL-017 on outlines that are not one of the closed forms of
//! `closed_forms.rs`: eaves at two heights with overhangs round inside
//! and outside corners. The expected values are derived by hand in the
//! comment of each test.

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{Knot, Profile, Roof, V2, Wall, roof};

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
/// overhang would be the lower end of a plane that is not there, so it is
/// left out and the wall is named: the roof is the roof of the wall
/// without its overhang, an upright face the roof ends on. The south
/// plane, 4.5 from its eave line, is the highest there. Before, the roof
/// with the overhang was refused by name.
#[test]
fn an_overhang_whose_eave_is_above_the_roof_is_left_out() {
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
    let with = build(&pts, &defs).unwrap();
    assert_eq!(with.without_overhang, vec![2]);
    defs[2].1 = 0.0;
    let roof = build(&pts, &defs).unwrap();
    assert!(roof.without_overhang.is_empty());
    for r in [&with, &roof] {
        assert!(r.faces.iter().all(|f| f.wall != 2));
        assert!((max_z(r) - (3.0 + 4.5 * tan(30.0))).abs() < 1e-9);
        // No eave beyond the wall line `y = 4` east of the inner corner.
        assert!(
            r.outline
                .iter()
                .all(|p| p.x <= 4.5 + 1e-9 || p.y <= 4.0 + 1e-9 || p.x >= 10.5 - 1e-9)
        );
    }
    assert!((with.area() - roof.area()).abs() < 1e-9);
    assert_eq!(with.lines.len(), roof.lines.len());
}

/// MODEL-017: a short wall whose eave the roof closes below carries no
/// plane and no overhang. The house `[0, 10] x [0, 8]` has a bay
/// `[3, 5] x [-1, 0]` on its south wall, no overhangs, every eave at 3 at
/// 45° but the bay's front, which rises 1 in 2. The bay's east wall
/// (wall 3, on `x = 5`) has its eave at 4.5 and an overhang of 0.5. The
/// bay's front plane is `3 + (y + 1) / 2`, the south plane east of the bay
/// `3 + y`: the front plane has run along the whole of wall 3 at
/// `3 + 1/2 = 3.5` and the two meet at `y = 1`, height 4, below the eave
/// of wall 3. So wall 3 stands on `x = 5` and nothing starts from it: the
/// front plane ends over it in a verge from `(5, -1, 3)` to `(5, 1, 4)`
/// and the south plane ends on its face from `(5, 0, 3)` to `(5, 1, 4)`.
/// The eave outline has no strip east of `x = 5` south of the house.
/// Before, this roof was refused by name.
#[test]
fn a_short_wall_whose_eave_the_roof_closes_below_has_no_overhang() {
    let pts = [
        (0.0, 0.0),
        (3.0, 0.0),
        (3.0, -1.0),
        (5.0, -1.0),
        (5.0, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (0.0, 8.0),
    ];
    let mut defs = vec![(eave(45.0, 3.0), 0.0); 8];
    defs[2] = (eave(0.5f64.atan().to_degrees(), 3.0), 0.0);
    defs[3] = (eave(45.0, 4.5), 0.5);
    let r = build(&pts, &defs).unwrap();
    assert_eq!(r.without_overhang, vec![3]);
    assert!(r.faces.iter().all(|f| f.wall != 3));
    assert!(
        r.outline
            .iter()
            .all(|p| p.y >= 0.0 - 1e-9 || p.x <= 5.0 + 1e-9)
    );
    let has = |kind, a: [f64; 3], b: [f64; 3]| {
        let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9);
        r.lines.iter().any(|l| {
            l.kind == kind && ((near(l.a, a) && near(l.b, b)) || (near(l.a, b) && near(l.b, a)))
        })
    };
    assert!(
        has(VergeRight, [5.0, -1.0, 3.0], [5.0, 1.0, 4.0]),
        "{:?}",
        r.lines
    );
    assert!(
        has(WallValley, [5.0, 0.0, 3.0], [5.0, 1.0, 4.0]),
        "{:?}",
        r.lines
    );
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

/// A wall shorter than the overhang of the lower eave beside it, between
/// that wall and another higher one (MODEL-017). Until 2026-12-15 the
/// sweep never brought it in and the roof was refused; it comes in where
/// the lower plane has come back to its end, as the cheek the lower roof
/// ends on.
///
/// Walls, with `t = tan 30°`: `P0` on `y = 0` (45°, eave 6, no overhang),
/// `P1` on `x = 7.25` (30°, eave line `x = 8.05`), `P2` on `y = 8.5`
/// (45°, eave line `y = 9.3`), `P3` on `x = 1.25` (45°, eave 3 on
/// `x = 0.75`, the low plane `z = 3 + x - 0.75`), `P4` on `y = 6.25`
/// (45°, eave line `y = 6.75`), `P5` on `x = 0.25`, 0.25 long (30°, eave
/// line `x = -0.25`), `P6` on `y = 6`, 0.25 long (45°, eave 3 on
/// `y = 6.3`, the low plane `z = 3 + 6.3 - y`), `P7` on `x = 0` (45°,
/// eave line `x = -0.5`). All but `P3` and `P6` have their eaves at 6.
///
/// At 6 the low planes are on `x = 3.75` and `y = 3.3`, so the higher
/// eaves run: `P0` 8.55, `P1` 9.3, `P2` from 8.05 to 3.75, `P4` from 3.75
/// to -0.25, `P5` from 6.75 to 3.3, `P7` from 3.3 to 0. Above 6, `h` up,
/// the 45° planes have come `h` in and the 30° ones `√3·h`:
/// - `h1 = 4.3 / (1 + √3)`: `P1` and `P3` meet, a ridge 2.55 long (the
///   corners of `P3` with `P2` and `P4` both ride on its line). The hip
///   `P2/P3` and the valley `P3/P4` are `√3·h1`, the hip `P1/P2` `√5·h1`.
/// - `h = 1.65`: `P7` closes and `P0` meets `P6`, a ridge on `y = 1.65`
///   from `x = 1.15` to `-0.25 + 1.65·√3`. Two hips of `1.65·√3`, the
///   valley `P5/P6` `1.65·√5`.
/// - `h3 = 8.3 / (2·√3)`: `P0` and `P4` close and `P1` meets `P5`, a
///   ridge `6.75 - 2·h3` long. Hips: `P0/P1` and `P4/P5` `√5·h3`,
///   `P5/P0` `√5·(h3 - 1.65)`, `P1/P4` `√5·(h3 - h1)`.
///
/// Below 6: `P3` has its eave from `y = 6.25` to 9.3, ends in a verge on
/// the eave line of `P2` (round an outside corner, `3·√2`) and runs under
/// the overhang of `P4` to its wall line (`3.5·√2`). `P6` has its eave
/// from `x = -0.5` to 0.25, ends in a verge on the eave line of `P7`
/// (`3·√2`) and runs under the overhang of `P5` to the line `x = 0.25`,
/// up to where `P5` is over it at `6 + t/2`: `(3 + t/2)·√2`. Of that
/// line the 5 cm beyond the end of the wall of `P5` are still booked as
/// a verge (open in MODEL-017), so abutments and verges are summed.
///
/// In plan: the eave outline is `8.55 x 9.3` less `1.25 x 2.55` and
/// `0.25 x 0.45`. Roofed twice: `P3` under `P4`, `∫ (9.75 - y) dy` from
/// 6.25 to 6.75, and `P6` under `P5`, `3 x 0.5 + 0.125·t`. The planes at
/// 30° are `P1`, `√3·(6.75·h3 - h3² + 2.55·h1)` in plan, and `P5`.
#[test]
fn a_wall_passed_by_a_lower_overhang_comes_in_as_the_cheek_the_lower_roof_ends_on() {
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
    let roof = roof(&walls(&pts, &defs)).unwrap();
    let (r2, r3, r5) = (2f64.sqrt(), 3f64.sqrt(), 5f64.sqrt());
    let t = 1.0 / r3;
    let h1 = 4.3 / (1.0 + r3);
    let h3 = 8.3 / (2.0 * r3);
    let mut k = Case::new("a wall passed by a lower overhang".into());
    k.len(
        &roof,
        Eave,
        8.55 + 9.3 + 4.3 + 3.05 + 4.0 + 3.45 + 0.75 + 3.3,
    );
    k.len(&roof, Ridge, 2.55 + (1.65 * r3 - 1.4) + (6.75 - 2.0 * h3));
    k.len(&roof, Hip, 3.3 * r3 + h1 * r3 + r5 * (4.0 * h3 - 1.65));
    k.len(&roof, Valley, h1 * r3 + 1.65 * r5);
    k.eq(
        "abutments and verges",
        roof.length(WallValley) + roof.length(VergeLeft) + roof.length(VergeRight),
        (3.5 + 3.0 + 3.0 + 3.0 + 0.5 * t) * r2,
    );
    k.only(
        &roof,
        &[Eave, Ridge, Hip, Valley, WallValley, VergeLeft, VergeRight],
    );
    let twice = 1.625 + 1.5 + 0.125 * t;
    k.eq("roofed twice", roof.under_overhangs, twice);
    let outline = 8.55 * 9.3 - 1.25 * 2.55 - 0.25 * 0.45;
    let p1 = r3 * (6.75 * h3 - h3 * h3 + 2.55 * h1);
    // `P5` lies between its valley `x = -0.25 + √3·(3.3 - y)` and, from
    // the south, its hip with `P0` `x = -0.25 + √3·y`, the ridge on
    // `x = -0.25 + √3·h3` and its hip with `P4` `x = -0.25 + √3·(6.75 - y)`.
    let p5 = r3
        * ((h3 * h3 - 3.3 * h3) - (1.65 * 1.65 - 3.3 * 1.65)
            + ((h3 - 3.3) * (3.3 - h3) + (3.3 * 3.3 - h3 * h3) / 2.0)
            + h3 * (6.75 - h3 - 3.3)
            + h3 * h3 / 2.0);
    k.eq(
        "area",
        roof.area(),
        (outline + twice - p1 - p5) * r2 + (p1 + p5) / cos(30.0),
    );
    k.eq("top z", max_z(&roof), 6.0 + h3);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_wall_passed_by_a_lower_overhang_comes_in_as_the_cheek_the_lower_roof_ends_on");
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

/// A deep overhang out of a notch, between two higher eaves (MODEL-017).
/// A house `[0, 12] x [0, 10]` with a notch `[9, 12] x [4, 6]` in its
/// east side. Every plane is at 45° and 6.5 high over its wall line:
/// the walls have eaves at 6 and an overhang of 0.5, but the back wall
/// of the notch, on `x = 9`, has an overhang of 4 and its eave at 2.5
/// on `x = 13`, a canopy that fills the notch and stands 1 m out of it.
/// Its plane is `B: z = 2.5 + (13 - x)`.
///
/// Above 6.5 the roof is that of the wall outline at 45°. The lobes
/// south and north of the notch are 4 wide: each has two hips from its
/// east corners to `(10, 2)` (`(10, 8)`), 2 up, and a ridge 3 long from
/// there to `(7, 2)`, where the valley from the notch's inside corner
/// `(9, 4)` comes up, on `x - y = 5`. From there `B` meets the south
/// plane in a hip on `x + y = 9` to `(4.5, 4.5)`, 4.5 up, where the hip
/// from `(0, 0)` ends; the top ridge runs on `x = 4.5` from `y = 4.5` to
/// 5.5 at 11. Every such line rises 1 over `√2` in plan: `√3` a metre.
/// Below 6.5 the hips go on 0.5 down to the six outside corners of the
/// eave lines, and the two valleys 0.5 down to `(9.5, 4.5, 6)` and
/// `(9.5, 5.5, 6)`, where `B` has the height of the eaves beside it.
///
/// Eaves: 13, 11 and 13 round the house, 5 and 5 on `x = 12.5`, 3 on
/// each side of the notch from `x = 12.5` to the valley, 2 on the
/// canopy. `B` runs under the overhangs of the notch's walls to their
/// wall lines `y = 4` and `y = 6` and ends there in an abutment from
/// `(9, ., 6.5)` to the end of the wall and on along its line as far as
/// a higher plane is above it, to `x = 12.5` (`3.5·√2`); from there to
/// its eave nothing is above it and it ends in a verge (`0.5·√2`).
///
/// In plan: the `13 x 11` eave outline with the notch filled, and the
/// canopy's last `0.5 x 2` beyond it: 144. Roofed twice is `B` under
/// the overhangs on each side: between the wall line and `y = 4.5`
/// from the valley to `x = 12.5`, `∫ (12.5 - (y + 5)) dy` over 0.5,
/// 1.625.
#[test]
fn a_deep_overhang_out_of_a_notch_runs_between_two_higher_eaves() {
    let r2 = 2f64.sqrt();
    let r3 = 3f64.sqrt();
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 4.0),
        (9.0, 4.0),
        (9.0, 6.0),
        (12.0, 6.0),
        (12.0, 10.0),
        (0.0, 10.0),
    ];
    let high = || (eave(45.0, 6.0), 0.5);
    let defs = [
        high(),
        high(),
        high(),
        (eave(45.0, 2.5), 4.0),
        high(),
        high(),
        high(),
        high(),
    ];
    let roof = roof(&walls(&pts, &defs)).unwrap();
    let mut k = Case::new("canopy out of a notch".into());
    k.len(
        &roof,
        Eave,
        13.0 + 11.0 + 13.0 + 5.0 + 5.0 + 3.0 + 3.0 + 2.0,
    );
    k.len(&roof, Ridge, 3.0 + 3.0 + 1.0);
    k.len(&roof, Hip, (2.0 * 5.0 + 4.0 * 2.5 + 2.0 * 2.5) * r3);
    k.len(&roof, Valley, 2.0 * 2.5 * r3);
    k.len(&roof, WallValley, 2.0 * 3.5 * r2);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        2.0 * 0.5 * r2,
    );
    k.only(
        &roof,
        &[Eave, Ridge, Hip, Valley, WallValley, VergeLeft, VergeRight],
    );
    k.eq("roofed twice", roof.under_overhangs, 2.0 * 1.625);
    k.eq("area", roof.area(), (144.0 + 2.0 * 1.625) * r2);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_deep_overhang_out_of_a_notch_runs_between_two_higher_eaves");
}

/// The same roof with one side wall of the notch drawn 3 mm off its line
/// (MODEL-017: within `DRAWN_EPS` a wall is along the step the overhang
/// leaves beside it). Every figure is the one derived above to the 2 cm
/// that 3 mm over 3 m can move a line of this roof; the verge on that
/// side is not square to its eave as drawn (`OS`). Before, the canopy
/// came out narrower than its wall and the roof was refused.
#[test]
fn a_notch_drawn_millimetres_askew_keeps_its_deep_overhang() {
    let r2 = 2f64.sqrt();
    let r3 = 3f64.sqrt();
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 4.0),
        (9.0, 4.0),
        (9.0, 6.0),
        (12.0, 5.997),
        (12.0, 10.0),
        (0.0, 10.0),
    ];
    let high = || (eave(45.0, 6.0), 0.5);
    let defs = [
        high(),
        high(),
        high(),
        (eave(45.0, 2.5), 4.0),
        high(),
        high(),
        high(),
        high(),
    ];
    let roof = roof(&walls(&pts, &defs)).unwrap();
    let near = |what: &str, got: f64, want: f64| {
        assert!((got - want).abs() <= 0.02, "{what}: {got} for {want}");
    };
    near("eaves", roof.length(Eave), 55.0);
    near("ridges", roof.length(Ridge), 7.0);
    near("hips", roof.length(Hip), 25.0 * r3);
    near("valleys", roof.length(Valley), 5.0 * r3);
    near("abutments", roof.length(WallValley), 7.0 * r2);
    near(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(VergeOblique),
        r2,
    );
    near("roofed twice", roof.under_overhangs, 3.25);
    near("area", roof.area(), 147.25 * r2);
}

/// A wing with a hip end under the eave of a higher block, whose end
/// plane reaches the block's wall before its sides have met (MODEL-017;
/// found by the review of 2026-12-15, where the end plane went on
/// through the wall into the block). The block `[0, 6] x [0, 10]` has
/// eaves at 4 at 45° with an overhang of 0.5; the wing
/// `[6, 6 + l] x [3.5, 7.5]` has eaves at 0 without overhang, its sides
/// at `q` and its end at `r`.
///
/// The end plane `z = (6 + l - x)·tan r` is `H = l·tan r` high at the
/// wall, below 4. Each hip from an end corner reaches the wall
/// `w = H / tan q` from the side wall, less than half the width, so at
/// the wall the side planes are `w` wide and the end plane `4 - 2·w`.
/// All three end on the wall of the block, whose face goes on across
/// the mouth of the wing: the side planes in abutments `w / cos q` long,
/// the end plane level against it, `4 - 2·w` long. The hips are
/// `√(l² + w² + H²)`. A side plane is a triangle `l·w/2` in plan, the end
/// plane the rest of `4·l`. The block's roof is whole, the hip roof of
/// `7 x 11`, and its overhang lies over the wing's `0.5 x 4`. Where the
/// hips meet before the wall (`w >= 2`) the wing has a ridge to the
/// wall and only its sides end on it.
#[test]
fn a_hipped_wing_that_reaches_the_higher_wall_before_it_closes_ends_on_it() {
    let mut rep = Report::default();
    for (l, q, r) in [
        (3.0, 60.0, 20.0),
        (1.5, 45.0, 45.0),
        (4.0, 50.0, 15.0),
        (2.2, 45.0, 45.0),
        (3.0, 30.0, 50.0),
    ] {
        let (m, n, c, b, e, o, p) = (6.0, 10.0, 5.5, 2.0, 4.0, 0.5, 45.0);
        let pts = [
            (0.0, 0.0),
            (m, 0.0),
            (m, c - b),
            (m + l, c - b),
            (m + l, c + b),
            (m, c + b),
            (m, n),
            (0.0, n),
        ];
        let defs = [
            (eave(p, e), o),
            (eave(p, e), o),
            (eave(q, 0.0), 0.0),
            (eave(r, 0.0), 0.0),
            (eave(q, 0.0), 0.0),
            (eave(p, e), o),
            (eave(p, e), o),
            (eave(p, e), o),
        ];
        let roof = roof(&walls(&pts, &defs)).unwrap();
        let mut k = Case::new(format!("hipped wing l={l} {q}/{r}"));
        let (ww, dd) = (m + 2.0 * o, n + 2.0 * o);
        let half = 0.5 * ww;
        let main_hips = 4.0 * (2.0 * half * half + (half * tan(p)).powi(2)).sqrt();
        let main = ww * dd / cos(p);
        k.len(&roof, Eave, 2.0 * (ww + dd) + 2.0 * l + 2.0 * b);
        let h = l * tan(r);
        let w = h / tan(q);
        if w < b {
            assert!(h < e);
            k.len(&roof, Ridge, dd - ww);
            k.len(&roof, Hip, main_hips + 2.0 * (l * l + w * w + h * h).sqrt());
            k.len(&roof, WallValley, 2.0 * w / cos(q));
            k.len(&roof, WallFront, 2.0 * b - 2.0 * w);
            k.only(&roof, &[Eave, Ridge, Hip, WallValley, WallFront]);
            k.eq(
                "area",
                roof.area(),
                main + l * w / cos(q) + l * (2.0 * b - w) / cos(r),
            );
        } else {
            // The hips meet `d` from the end, `b·tan q` up, and a ridge
            // runs from there to the wall; the sides end on the wall
            // over their whole rise.
            let top = b * tan(q);
            let d = top / tan(r);
            assert!(d < l && top < e);
            k.len(&roof, Ridge, dd - ww + l - d);
            k.len(
                &roof,
                Hip,
                main_hips + 2.0 * (d * d + b * b + top * top).sqrt(),
            );
            k.len(&roof, WallValley, 2.0 * b / cos(q));
            k.only(&roof, &[Eave, Ridge, Hip, WallValley]);
            k.eq(
                "area",
                roof.area(),
                main + (2.0 * l * b - b * d) / cos(q) + b * d / cos(r),
            );
        }
        k.eq("roofed twice", roof.under_overhangs, o * 2.0 * b);
        k.eq("top z", max_z(&roof), e + half * tan(p));
        rep.add(k);
    }
    rep.finish("a_hipped_wing_that_reaches_the_higher_wall_before_it_closes_ends_on_it");
}

/// MODEL-017: a plane ends on the line of walls that stand back only
/// where the higher building lies behind that line. An overhang out of a
/// shallow notch hangs in the open when it comes to the line of the two
/// walls beside the notch, so its plane goes on to its own wall.
///
/// Every plane is at 45° and 6 high over its wall line (eave
/// `6 - overhang`), so above 6 the roof is that of the walls without
/// overhangs. Walls: `y = 0`; `x = 12.25`; a spur `[12, 12.25]` wide
/// beside the notch `[9, 12] x [5.75, 6]`; `y = 6` from 9 to 3; a wing
/// `[0, 3] x [6, 8]`; `x = 0`. Ridges, `h` above 6:
/// - the spur, 0.25 wide: its planes meet on `x = 12.125` at `h = 0.125`,
///   from the valley with the notch's back at `y = 5.625` to where the
///   plane of the 0.25 long wall on `y = 6` has closed, `y = 5.875`: 0.25.
/// - the wing, 3 wide: on `x = 1.5` from its hips at `y = 6.5` to the
///   valley and the hip of the house at `y = 4.5`: 2.
/// - the house, 6 deep west of the notch: on `y = 3` from `x = 3` to the
///   strip of the notch's side wall at `x = 6`: 3.
/// - the house, 5.75 deep at the notch: on `y = 2.875` from that strip at
///   `x = 6.125` to the hip of the east wall at `x = 12.25 - 2.875`: 3.25.
#[test]
fn an_overhang_out_of_a_shallow_notch_goes_on_to_its_own_wall() {
    let pts = [
        (0.0, 0.0),
        (12.25, 0.0),
        (12.25, 6.0),
        (12.0, 6.0),
        (12.0, 5.75),
        (9.0, 5.75),
        (9.0, 6.0),
        (3.0, 6.0),
        (3.0, 8.0),
        (0.0, 8.0),
    ];
    let over = [0.0, 0.5, 0.5, 0.8, 0.5, 0.3, 0.3, 0.5, 0.5, 0.5];
    let defs: Vec<_> = over.iter().map(|o| (eave(45.0, 6.0 - o), *o)).collect();
    let roof = roof(&walls(&pts, &defs)).unwrap();
    let mut k = Case::new("an overhang out of a shallow notch".into());
    k.len(&roof, Ridge, 0.25 + 2.0 + 3.0 + 3.25);
    k.eq("top z", max_z(&roof), 9.0);
    assert!(
        roof.length(WallFront) == 0.0,
        "no plane ends level on a wall: {}",
        roof.length(WallFront)
    );
    let mut r = Report::default();
    r.add(k);
    r.finish("an_overhang_out_of_a_shallow_notch_goes_on_to_its_own_wall");
}

/// MODEL-017, MODEL-012 (found by the review of 2026-12-15): two walls in
/// one line are one plane of the sweep, but only one of them may stand
/// back. A house `[0, 8] x [0, 8]` with a bay `[-1, 0] x [4, 7]` on its
/// west wall: the bay's south wall has a low eave with an overhang, so
/// the house wall south of the bay stands back; its north wall has no
/// overhang and the eave of the house, so the house wall north of it
/// does not. The roof is the same from whichever wall the outline is
/// drawn; before, the bay's end plane ended on the house wall's line
/// from four of the eight. This test holds only that the answer does
/// not depend on the first wall; that the end plane ends on the house
/// wall's line is held by
/// `a_house_wall_goes_on_above_a_bay_whatever_the_overhangs_of_its_pieces`.
#[test]
fn walls_in_line_of_which_one_stands_back_give_one_roof_from_every_wall() {
    let pts = [
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.0),
        (-1.0, 7.0),
        (-1.0, 4.0),
        (0.0, 4.0),
    ];
    let house = || (eave(45.0, 5.0), 0.5);
    let defs = [
        house(),
        house(),
        house(),
        house(),
        (eave(45.0, 5.0), 0.0),
        (eave(45.0, 2.0), 0.0),
        (eave(45.0, 2.0), 0.5),
        house(),
    ];
    let figures = |first: usize| {
        let mut p = pts.to_vec();
        let mut d = defs.to_vec();
        p.rotate_left(first);
        d.rotate_left(first);
        let r = roof(&walls(&p, &d)).unwrap();
        (
            r.area(),
            r.length(Eave),
            r.length(WallFront),
            r.under_overhangs,
        )
    };
    let want = figures(0);
    for first in 1..pts.len() {
        let got = figures(first);
        for (a, b) in [
            (got.0, want.0),
            (got.1, want.1),
            (got.2, want.2),
            (got.3, want.3),
        ] {
            assert!(
                (a - b).abs() <= 1e-9,
                "from wall {first}: {got:?} for {want:?}"
            );
        }
    }
}

/// MODEL-017: a plane that reaches the line of a wall standing back on
/// one side of it only has its own ground ahead and goes on beside that
/// wall. All planes at 45°. The low part `[0, 5] x [0, 8]` has its south
/// eave `P` at 3 on `y = 0`; the high part `[5, 10] x [1, 8]` has its
/// south eave `W` at 5 with an overhang of 0.5 (eave line `y = 0.5`), on
/// its wall line at 5.5. The step between them, on `x = 5`, is a gable,
/// as are the walls on `x = 0` and `x = 10`; the north eave `N` on
/// `y = 8` is at 5.
///
/// `P` is `z = 3 + y`: it reaches the line of `W` at 4, while `W` still
/// stands, and goes on to its ridge with `N` (`z = 13 - y`) on `y = 5`.
/// `W` is `z = 4.5 + y`, 1.5 above `P`, and meets `N` on `y = 4.25`. On
/// `x = 5` the gable's face goes on as the cheek between the two: `P`
/// ends on the gable in a verge over 1 m and runs along the cheek to
/// `y = 5` (`4·√2`); above the cheek `W` ends in a verge from its eave to
/// its ridge (`3.75·√2`) and `N` from there to `y = 5` (`0.75·√2`). On
/// `x = 0` the verges are 5 and 3 long in plan, on `x = 10` twice 3.75.
/// Eaves 5, 5 and 10; ridges 5 and 5; plan 75 and the overhang
/// `5 x 0.5`, nothing roofed twice.
#[test]
fn a_plane_goes_on_beside_a_single_wall_that_stands_back() {
    let r2 = 2f64.sqrt();
    let pts = [
        (0.0, 0.0),
        (5.0, 0.0),
        (5.0, 1.0),
        (10.0, 1.0),
        (10.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(45.0, 3.0), 0.0),
        (gable(), 0.0),
        (eave(45.0, 5.0), 0.5),
        (gable(), 0.0),
        (eave(45.0, 5.0), 0.0),
        (gable(), 0.0),
    ];
    let roof = roof(&walls(&pts, &defs)).unwrap();
    let mut k = Case::new("a plane beside a single wall that stands back".into());
    k.len(&roof, Eave, 20.0);
    k.len(&roof, Ridge, 10.0);
    k.eq(
        "verges and the abutment on the cheek",
        roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(WallValley),
        (5.0 + 3.0 + 3.75 + 3.75 + 1.0 + 4.0 + 3.75 + 0.75) * r2,
    );
    k.only(&roof, &[Eave, Ridge, VergeLeft, VergeRight, WallValley]);
    k.eq("roofed twice", roof.under_overhangs, 0.0);
    k.eq("area", roof.area(), 77.5 * r2);
    k.eq("top z", max_z(&roof), 8.75);
    let mut r = Report::default();
    r.add(k);
    r.finish("a_plane_goes_on_beside_a_single_wall_that_stands_back");
}

/// MODEL-017 (found by the review of 2026-12-15): the same wing against
/// a block without overhangs. The block's walls beside the wing then
/// stand on their wall lines as they are, upright to their eave at 4,
/// and the wing's end plane ends on their line all the same. The block
/// `[0, 6] x [0, 10]` at 45° is `60·√2`; the wing, 3 long with sides at
/// 60° and its end at 20°, is `H = 3·tan 20°` high at the wall and its
/// hips reach it `w = H / tan 60°` from the sides: two side planes of
/// `3·w/2` in plan and the end plane with the rest of `4 x 3`. Before,
/// the end plane went on into the block (93.64 for 99.39).
#[test]
fn a_hipped_wing_ends_on_a_higher_wall_without_an_overhang() {
    let (l, q, r) = (3.0, 60.0, 20.0);
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 3.5),
        (6.0 + l, 3.5),
        (6.0 + l, 7.5),
        (6.0, 7.5),
        (6.0, 10.0),
        (0.0, 10.0),
    ];
    let block = || (eave(45.0, 4.0), 0.0);
    let defs = [
        block(),
        block(),
        (eave(q, 0.0), 0.0),
        (eave(r, 0.0), 0.0),
        (eave(q, 0.0), 0.0),
        block(),
        block(),
        block(),
    ];
    let roof = build(&pts, &defs).unwrap();
    let h = l * tan(r);
    let w = h / tan(q);
    let mut k = Case::new("a wing against a block without overhangs".into());
    k.len(&roof, WallFront, 4.0 - 2.0 * w);
    k.len(&roof, WallValley, 2.0 * w / cos(q));
    k.eq(
        "area",
        roof.area(),
        60.0 * 2f64.sqrt() + l * w / cos(q) + (4.0 * l - l * w) / cos(r),
    );
    k.eq("roofed twice", roof.under_overhangs, 0.0);
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_hipped_wing_ends_on_a_higher_wall_without_an_overhang");
}

/// MODEL-017: two walls in one line that both stand back are one plane,
/// and the one a lower overhang passes still comes into the roof. All
/// planes at 45° through one height, 6, over the wall lines, so above 6
/// the roof is that of the walls without overhangs. The house
/// `[0, 8] x [0, 6]` has its eaves at 5.5 (overhang 0.5); a bay
/// `[6.5, 7.5] x [6, 8]` on its north wall has them at 5.2 (overhang
/// 0.8). The north wall is in two pieces: 6.5 long west of the bay and
/// 0.5 long east of it, shorter than the bay's overhang, which passes it and the house's
/// east eave line `x = 8.5` too.
///
/// Without overhangs the house has its ridge on `y = 3` from `x = 3` to
/// `x = 5` (2), and the bay its ridge on `x = 7` at 6.5 from `y = 7.5`
/// to the north plane (`z = 12 - y`) at `y = 5.5` (2): 4 in all.
/// The north eave is on `y = 6.5` at 5.5: west of the bay from
/// `x = -0.5` to where the bay's west plane (`z = x - 0.5`) is at 5.5,
/// `x = 6` (6.5), and east of it from where the bay's east plane
/// (`z = 13.5 - x`) is at 5.5, `x = 8`, to the corner at `x = 8.5`
/// (0.5): 7 in all. Before, the short piece never came in, because its
/// plane was already in the front by the long piece.
#[test]
fn a_passed_wall_in_line_with_another_that_stands_back_comes_into_the_roof() {
    let pts = [
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 6.0),
        (7.5, 6.0),
        (7.5, 8.0),
        (6.5, 8.0),
        (6.5, 6.0),
        (0.0, 6.0),
    ];
    let house = || (eave(45.0, 5.5), 0.5);
    let bay = || (eave(45.0, 4.5), 1.5);
    let defs = [
        house(),
        house(),
        house(),
        bay(),
        bay(),
        bay(),
        house(),
        house(),
    ];
    let r = roof(&walls(&pts, &defs)).unwrap();
    assert!((r.length(Ridge) - 4.0).abs() <= 1e-9, "{}", r.length(Ridge));
    let north: f64 = r
        .lines
        .iter()
        .filter(|l| l.kind == Eave && (l.a[1] - 6.5).abs() <= 1e-9 && (l.b[1] - 6.5).abs() <= 1e-9)
        .map(|l| l.length())
        .sum();
    assert!((north - 7.0).abs() <= 1e-9, "{north}");
}

/// MODEL-017: a house wall goes on above the roof of a bay in front of
/// it whatever the overhangs of its two pieces. All planes at 45°. The
/// house `[0, 8] x [0, 8]` has its eaves at 5; the bay `[-1, 0] x [4, 7]`
/// on its west wall has its west and south eaves at 2 and on its north
/// side a wall up to 5, all three without an overhang. The house walls
/// have an overhang of 0.5 but for the piece of the west wall north of
/// the bay, which has 0, 1 cm, 30 cm or 0.5.
///
/// The bay's end plane `z = 3 + x` meets its south plane `z = y - 2` in
/// a hip from `(-1, 4)` that reaches the wall line `x = 0` at `y = 5`,
/// height 3. The house wall is there to at least 5 on both sides of the
/// bay, so it goes on between them: the end plane ends on it in a wall
/// front from `y = 5` to the bay's north wall at `y = 7`, 2 long, for
/// every overhang. Nothing of the bay reaches 5, so the roof has neither
/// a ridge (the house is a square with four planes at one pitch whose
/// eaves are no more than 0.5 apart in height) nor a shed top. The bay's
/// own eaves are 3 and 1 long at 2.
/// Before, with an overhang of 1 cm or 30 cm the north piece stayed on
/// its eave line below the overhangs, the bay's planes ran on past the
/// wall line and the roof had a ridge and a shed top.
#[test]
fn a_house_wall_goes_on_above_a_bay_whatever_the_overhangs_of_its_pieces() {
    let pts = [
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.0),
        (-1.0, 7.0),
        (-1.0, 4.0),
        (0.0, 4.0),
    ];
    for north in [0.0, 0.01, 0.3, 0.5] {
        let house = |o: f64| (eave(45.0, 5.0), o);
        let defs = [
            house(0.5),
            house(0.5),
            house(0.5),
            house(north),
            (eave(45.0, 5.0), 0.0),
            (eave(45.0, 2.0), 0.0),
            (eave(45.0, 2.0), 0.0),
            house(0.5),
        ];
        for first in 0..pts.len() {
            let mut p = pts.to_vec();
            let mut d = defs.to_vec();
            p.rotate_left(first);
            d.rotate_left(first);
            let r = roof(&walls(&p, &d)).unwrap();
            for (kind, want) in [(WallFront, 2.0), (Ridge, 0.0), (ShedTop, 0.0)] {
                assert!(
                    (r.length(kind) - want).abs() <= 1e-9,
                    "overhang {north} from wall {first}: {kind:?} {} for {want}",
                    r.length(kind)
                );
            }
            let low: f64 = r
                .lines
                .iter()
                .filter(|l| l.kind == Eave && (l.a[2] - 2.0).abs() <= 1e-9)
                .map(|l| l.length())
                .sum();
            assert!((low - 4.0).abs() <= 1e-9, "overhang {north}: {low}");
        }
    }
}

/// MODEL-017: a wall in the line of one that stands back does not stand
/// back with it across a wing that is as high as itself. The house
/// `[0, 16] x [0, 8]` has a porch `[2.5, 4.5] x [-2, 0]` on its south
/// wall. The porch (22°, its east wall 60°) and the south wall west of it
/// (60°) have their eaves at 3.5; the south wall east of it (20°) has its
/// eave at 4.2, the north wall (22°) at 4, the east (30°) and west (22°)
/// walls at 3.5. Every overhang is 0.8. The porch's east eave runs into
/// the higher south wall east of it, which stands back; nothing is lower
/// than the south wall west of the porch, whose plane meets the porch's
/// in a valley from the corner of their eave lines.
///
/// Every wall has an overhang, so every eave of the roof lies on an eave
/// line, at 3.5, 4 or 4.2. Before, the west piece stood back too and the
/// roof had an eave on the south wall line at `3.5 + 0.8·tan 60°`.
#[test]
fn a_wall_does_not_stand_back_across_a_wing_as_high_as_itself() {
    let pts = [
        (0.0, 0.0),
        (2.5, 0.0),
        (2.5, -2.0),
        (4.5, -2.0),
        (4.5, 0.0),
        (16.0, 0.0),
        (16.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(60.0, 3.5), 0.8),
        (eave(22.0, 3.5), 0.8),
        (eave(22.0, 3.5), 0.8),
        (eave(60.0, 3.5), 0.8),
        (eave(20.0, 4.2), 0.8),
        (eave(30.0, 3.5), 0.8),
        (eave(22.0, 4.0), 0.8),
        (eave(22.0, 3.5), 0.8),
    ];
    let r = roof(&walls(&pts, &defs)).unwrap();
    for l in r.lines.iter().filter(|l| l.kind == Eave) {
        for z in [l.a[2], l.b[2]] {
            assert!(
                [3.5, 4.0, 4.2].iter().any(|e| (z - e).abs() <= 1e-9),
                "an eave at {z}: {:?} - {:?}",
                l.a,
                l.b
            );
        }
    }
}

/// The ridges of a roof all of whose planes are at 6 over their wall
/// lines at 45°, with the overhangs `o` wall by wall: their length in plan
/// and their heights.
fn plate_ridges(pts: &[(f64, f64)], o: &[f64]) -> (f64, Vec<f64>) {
    let defs: Vec<_> = o.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let r = roof(&walls(pts, &defs)).unwrap();
    let ridges: Vec<_> = r.lines.iter().filter(|l| l.kind == Ridge).collect();
    (
        ridges
            .iter()
            .map(|l| (l.a[0] - l.b[0]).hypot(l.a[1] - l.b[1]))
            .sum(),
        ridges.iter().map(|l| l.a[2]).collect(),
    )
}

/// MODEL-017: a wall shorter than the overhang of the eave beside it
/// comes into the roof whether it stands back, has no overhang or has its
/// eave at that eave's height. Every plane of these roofs is at 6 over
/// its wall line at 45°, so above the walls the roof is that of the walls
/// without overhangs.
///
/// The house `[0, 6] x [0, 8]` with a bay `[6, 7] x [0.5, 2.5]` on its
/// east wall has a ridge of 2 at 9 (`x = 3`, `y` 3 to 5) and the bay's
/// ridge of 1 at 7 (`y = 1.5`, `x` 5 to 6). The bay's south wall has an
/// overhang of 0.8 past the house wall of 0.5 between the bay and the
/// south-east corner. With no other overhang that wall has its eave of
/// 0.5 at 6, the bay's south plane ends on it from `(6, 0, 5.5)` to
/// `(6, 0.5, 6)` (`0.5·√2`) and the overhang ends in a verge from
/// `(6, -0.3, 5.2)` to `(6, 0, 5.5)`. Before, that wall was no part of
/// the roof and the bay's ridge lay at 7.25.
///
/// With overhangs of 1 cm on that wall, on the bay's other walls and on
/// the east wall north of the bay, both pieces of the east wall stand
/// back and are one plane; the short one's side in the eave outline is a
/// point, the long one's is not. Before, the one edge they are was a point
/// for both.
#[test]
fn a_wall_shorter_than_the_overhang_beside_it_comes_into_the_roof() {
    let pts = [
        (0.0, 0.0),
        (2.0, 0.0),
        (6.0, 0.0),
        (6.0, 0.5),
        (7.0, 0.5),
        (7.0, 2.5),
        (6.0, 2.5),
        (6.0, 8.0),
        (0.0, 8.0),
    ];
    let o = [0.0, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 3.0).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 7.0).abs() <= 1e-9 || (z - 9.0).abs() <= 1e-9),
        "{heights:?}"
    );
    let defs: Vec<_> = o.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let r = roof(&walls(&pts, &defs)).unwrap();
    let on_the_short_wall = |kind| {
        r.lines
            .iter()
            .filter(|l| {
                l.kind == kind
                    && (l.a[0] - 6.0).abs() <= 1e-9
                    && (l.b[0] - 6.0).abs() <= 1e-9
                    && l.a[1].max(l.b[1]) <= 0.5 + 1e-9
            })
            .map(|l| ((l.a[1] - l.b[1]).powi(2) + (l.a[2] - l.b[2]).powi(2)).sqrt())
            .sum::<f64>()
    };
    assert!((on_the_short_wall(Eave) - 0.5).abs() <= 1e-9);
    assert!((on_the_short_wall(WallValley) - 0.5 * 2f64.sqrt()).abs() <= 1e-9);
    assert!((on_the_short_wall(VergeLeft) - 0.3 * 2f64.sqrt()).abs() <= 1e-9);

    let (length, heights) = plate_ridges(&pts, &[1.5, 0.3, 0.01, 0.8, 0.01, 0.01, 0.01, 0.0, 0.0]);
    assert!((length - 3.0).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 7.0).abs() <= 1e-9 || (z - 9.0).abs() <= 1e-9),
        "{heights:?}"
    );
}

/// MODEL-017: the same for a wall whose eave is at the height of the eave
/// that passes it. The house `[0, 8]²` has a bay `[-0.4, 0] x [3, 5]` on
/// its west wall; the bay's south wall (0.4 long) and the west wall south
/// of it have overhangs of 0.8 and their eaves at 5.2. The planes are all
/// at 6 over their wall lines at 45°: the house's four planes meet in
/// `(4, 4, 10)` and the bay's ridge is `y = 4` at 7 from `x = 0.6` (the
/// hip end over its west wall) to `x = 1` (the house's west plane), 0.4
/// long. Before, the bay's south wall was no part of the roof and the
/// bay's roof ended in a shed top at 8.4.
#[test]
fn a_wall_passed_by_an_eave_at_its_own_height_comes_into_the_roof() {
    let pts = [
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 8.0),
        (0.0, 8.0),
        (0.0, 5.0),
        (-0.4, 5.0),
        (-0.4, 3.0),
        (0.0, 3.0),
    ];
    let o = [0.0, 0.5, 1.5, 0.5, 0.0, 0.0, 0.8, 0.8];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 0.4).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights.iter().all(|z| (z - 7.0).abs() <= 1e-9),
        "{heights:?}"
    );
    let defs: Vec<_> = o.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let r = roof(&walls(&pts, &defs)).unwrap();
    assert!(r.lines.iter().all(|l| l.kind != ShedTop));
}

/// MODEL-017: walls side by side in one line have no wing between them,
/// and one of them does not stand back for the other across nothing. The
/// house `[0, 6]²` has a bay `[2.5, 5.5] x [6, 9]` on its north wall and a
/// bay `[-1, 0] x [4, 5]` on its west wall; the north wall west of the
/// north bay is two walls, with overhangs of 0.5 and 0.8. Every plane is
/// at 6 over its wall line at 45°: the ridges are the house's point at
/// `(3, 3)`, the north bay's from `(4, 4.5)` to `(4, 7.5)` at 7.5 (3) and
/// the west bay's from `(-0.5, 4.5)` to `(0.5, 4.5)` at 6.5 (1), 4 in all.
#[test]
fn walls_side_by_side_in_one_line_do_not_stand_back_for_each_other() {
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 6.0),
        (5.5, 6.0),
        (5.5, 9.0),
        (2.5, 9.0),
        (2.5, 6.0),
        (1.5, 6.0),
        (0.0, 6.0),
        (0.0, 5.0),
        (-1.0, 5.0),
        (-1.0, 4.0),
        (0.0, 4.0),
    ];
    let o = [
        0.0, 0.5, 0.5, 0.0, 0.0, 1.5, 0.5, 0.8, 0.0, 1.5, 1.5, 0.5, 1.5,
    ];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 4.0).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 7.5).abs() <= 1e-9 || (z - 6.5).abs() <= 1e-9),
        "{heights:?}"
    );
}

/// MODEL-017: a wall whose overhang passes the whole of the wall in its
/// line that stands back beside it stands back with it. The house
/// `[0, 8] x [0, 8]` has a bay `[8, 8.5] x [2, 3]` on its east wall; the
/// east wall south of the bay is two walls of 1 with overhangs of 1.5
/// and 0.5, and the bay's south wall has an overhang of 1.5. Every plane
/// is at 6 over its wall line at 45°, so the roof above the walls is that
/// without overhangs: the house's point at `(4, 4)` and the bay's ridge
/// of 0.5 at 6.5 (`y = 2.5`). With only the middle wall standing back
/// both overhangs of 1.5 passed it, neither it nor the bay's south wall
/// came into the roof, and a ridge lay at 7.5 over `y = 1.5`.
///
/// The second roof (review of the change that parted such walls) adds a
/// bay on the west wall and was refused.
#[test]
fn an_overhang_past_the_whole_wall_that_stands_back_beside_it_stands_back_too() {
    let pts = [
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 1.0),
        (8.0, 2.0),
        (8.5, 2.0),
        (8.5, 3.0),
        (8.0, 3.0),
        (8.0, 8.0),
        (0.0, 8.0),
    ];
    let o = [0.0, 1.5, 0.5, 1.5, 0.5, 1.5, 0.5, 0.0, 0.0];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 0.5).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights.iter().all(|z| (z - 6.5).abs() <= 1e-9),
        "{heights:?}"
    );
    // The house `[0, 6] x [0, 8]` with the bays `[6, 6.5] x [2, 3]` and
    // `[-1, 0] x [5, 7]`: a ridge of 2 at 9 (`x = 3`, `y` 3 to 5), the
    // east bay's of 0.5 at 6.5 and the west bay's of 1 at 7, 3.5 in all.
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 1.0),
        (6.0, 2.0),
        (6.5, 2.0),
        (6.5, 3.0),
        (6.0, 3.0),
        (6.0, 4.0),
        (6.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.0),
        (-1.0, 7.0),
        (-1.0, 5.0),
        (0.0, 5.0),
    ];
    let o = [
        1.5, 0.5, 0.8, 1.5, 0.0, 0.01, 0.01, 0.01, 0.3, 0.01, 1.5, 0.0, 0.01, 0.8,
    ];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 3.5).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| [9.0, 7.0, 6.5].iter().any(|h| (z - h).abs() <= 1e-9)),
        "{heights:?}"
    );
}

/// MODEL-017: walls in one line that the overhangs beside them pass
/// together all come into the roof. The house `[0, 10] x [0, 6]` has a
/// wing `[0.5, 1.5] x [-0.5, 0]` on its south wall; the south wall west of
/// the wing is two walls of 0.25 with overhangs of 1 cm and 0. The wing's
/// west wall has an overhang of 0.8, past both and past the house's west
/// wall, which has none. Every plane is at 6 over its wall line at 45°,
/// so the roof above the walls is that without overhangs: the house's
/// ridge on `y = 3` at 9 from `x = 3` to `x = 7` (4) and the wing's on
/// `x = 1` at 6.5 from `y = 0` to `y = 0.5`, where it meets the south
/// plane (0.5). Before, neither of the two walls came in and the short
/// ridge lay at 6.75, between the wing's east plane and the house's west
/// plane.
#[test]
fn walls_in_one_line_that_overhangs_pass_together_all_come_into_the_roof() {
    let pts = [
        (0.0, 0.0),
        (0.25, 0.0),
        (0.5, 0.0),
        (0.5, -0.5),
        (1.5, -0.5),
        (1.5, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (0.0, 6.0),
    ];
    let o = [0.01, 0.0, 0.8, 0.8, 0.01, 0.8, 0.5, 0.01, 0.0];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 4.5).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 9.0).abs() <= 1e-9 || (z - 6.5).abs() <= 1e-9),
        "{heights:?}"
    );
}

/// MODEL-017: a lower wall whose overhang passes the wall that stands
/// back beside it does not stand back where a higher eave meets that
/// wall, and a wall that stands back for the short wall beside it does
/// not carry that on across a wing (review of the rule above). Every
/// plane is at 6 over its wall line at 45°.
///
/// The house `[0, 10] x [0, 6]` with a wing `[6.5, 9.5] x [6, 9]` and a
/// bay `[-0.5, 0] x [4.5, 5.5]`: ridges of 4 at 9, 3 at 7.5 (the wing's,
/// `x = 8`, `y` 4.5 to 7.5) and 0.5 at 6.5 (the bay's), 7.5 in all.
///
/// The house `[0, 10] x [0, 8]` with a bay `[0.5, 2.5] x [-3, 0]` and one
/// `[-2, 0] x [4, 6]`: ridges of 2 at 10, 3 at 7 (`x = 1.5`, `y` -2 to
/// 1) and 2 at 7 (`y = 5`, `x` -1 to 1), 7 in all.
///
/// The house `[0, 8] x [0, 8]` with a bay `[8, 10] x [1, 4]`: the bay's
/// ridge of 2 at 7.5 (`y = 2.5`, `x` 6.5 to 8.5). It holds only when a
/// wall that stands back elsewhere passes as the eave it is in the sweep
/// in which it stands on its eave line.
#[test]
fn a_wall_stands_back_for_a_short_wall_beside_it_only_where_the_roof_needs_it() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (9.5, 6.0),
        (9.5, 9.0),
        (6.5, 9.0),
        (6.5, 6.0),
        (5.5, 6.0),
        (0.0, 6.0),
        (0.0, 5.75),
        (0.0, 5.5),
        (-0.5, 5.5),
        (-0.5, 4.5),
        (0.0, 4.5),
    ];
    let o = [
        0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.01, 1.5, 0.01, 0.0, 0.8, 0.0, 0.0, 0.0,
    ];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 7.5).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| [9.0, 7.5, 6.5].iter().any(|h| (z - h).abs() <= 1e-9)),
        "{heights:?}"
    );
    let pts = [
        (0.0, 0.0),
        (0.25, 0.0),
        (0.5, 0.0),
        (0.5, -3.0),
        (2.5, -3.0),
        (2.5, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.0),
        (0.0, 6.0),
        (-2.0, 6.0),
        (-2.0, 4.0),
        (0.0, 4.0),
        (0.0, 3.0),
    ];
    let o = [
        0.8, 0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.01, 0.5, 1.5, 0.3, 0.5, 0.5, 0.01,
    ];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 7.0).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 10.0).abs() <= 1e-9 || (z - 7.0).abs() <= 1e-9),
        "{heights:?}"
    );
    let pts = [
        (0.0, 0.0),
        (1.0, 0.0),
        (8.0, 0.0),
        (8.0, 0.5),
        (8.0, 1.0),
        (10.0, 1.0),
        (10.0, 4.0),
        (8.0, 4.0),
        (8.0, 8.0),
        (7.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.0),
    ];
    let o = [0.5, 0.5, 1.5, 0.01, 0.5, 0.0, 0.8, 0.0, 0.3, 0.01, 0.3, 0.0];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 2.0).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights.iter().all(|z| (z - 7.5).abs() <= 1e-9),
        "{heights:?}"
    );
}

/// MODEL-017: a lower wall whose overhang passes the whole wall that
/// stands back beside it stands back too, whatever meets that wall at its
/// other end, and a wall that stands back as one eave with a wall that
/// does so for a short wall does not carry that on across a wing (review
/// of the narrowing). Every plane is at 6 over its wall line at 45°.
///
/// The house `[0, 10] x [0, 8]` with a bay `[6, 9] x [8, 8.75]`: the
/// house's ridge of 2 at 10 (`y = 4`, `x` 4 to 6) and the bay's at 7.5
/// (`x = 7.5`), from `y = 8.75 - 1.5 = 7.25` to where the north plane has
/// come to 7.5, `y = 6.5`: 0.75, 2.75 in all. Before, the bay's ridge lay
/// at 8.
///
/// The house `[0, 10] x [0, 6]` with a bay `[10, 10.25] x [1, 4]`: the
/// house's ridge of 4 at 9 and the bay's at 7.5 (`y = 2.5`), from
/// `x = 10.25 - 1.5 = 8.75` to where the east plane has come to 7.5,
/// `x = 8.5`: 0.25, 4.25 in all. Before, this roof was refused.
///
/// The second house of the test above, its wall from `(0, 8)` to `(0, 7)`
/// drawn as two walls with one plane, the first with a pitch break at 20
/// that changes nothing: ridges of 7 at 10 and 7 as there (a guard: the
/// roof was this before the inheritance along walls of one plane too).
#[test]
fn a_wall_stands_back_for_the_short_wall_beside_it_whatever_meets_that_wall() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (9.5, 8.0),
        (9.0, 8.0),
        (9.0, 8.75),
        (6.0, 8.75),
        (6.0, 8.0),
        (0.0, 8.0),
    ];
    let o = [0.0, 0.0, 2.5, 0.5, 0.5, 1.5, 0.5, 0.3, 0.0];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 2.75).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 10.0).abs() <= 1e-9 || (z - 7.5).abs() <= 1e-9),
        "{heights:?}"
    );
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 0.5),
        (10.0, 1.0),
        (10.25, 1.0),
        (10.25, 4.0),
        (10.0, 4.0),
        (10.0, 6.0),
        (0.0, 6.0),
    ];
    let o = [0.0, 1.5, 0.5, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 4.25).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights
            .iter()
            .all(|z| (z - 9.0).abs() <= 1e-9 || (z - 7.5).abs() <= 1e-9),
        "{heights:?}"
    );
    let pts = [
        (0.0, 0.0),
        (0.25, 0.0),
        (0.5, 0.0),
        (0.5, -3.0),
        (2.5, -3.0),
        (2.5, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.5),
        (0.0, 7.0),
        (0.0, 6.0),
        (-2.0, 6.0),
        (-2.0, 4.0),
        (0.0, 4.0),
        (0.0, 3.0),
    ];
    let o = [
        0.8, 0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.01, 0.01, 0.5, 1.5, 0.3, 0.5, 0.5, 0.01,
    ];
    let mut defs: Vec<_> = o.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    defs[8].0 = broken(45.0, 5.99, &[(20.0, 45.0)]);
    let r = roof(&walls(&pts, &defs)).unwrap();
    let ridges: Vec<_> = r.lines.iter().filter(|l| l.kind == Ridge).collect();
    let length: f64 = ridges
        .iter()
        .map(|l| (l.a[0] - l.b[0]).hypot(l.a[1] - l.b[1]))
        .sum();
    assert!((length - 7.0).abs() <= 1e-9, "ridges {length}");
    assert!(
        ridges
            .iter()
            .all(|l| (l.a[2] - 10.0).abs() <= 1e-9 || (l.a[2] - 7.0).abs() <= 1e-9)
    );
}

/// MODEL-017: a wall that waits is passed by an eave that stands on its
/// eave line in that sweep, whether or not it stands back in another.
/// Every plane is at 6 over its wall line at 45°, so the ridges are those
/// of the walls without overhangs.
///
/// The house `[0, 10] x [0, 6]` with a recess `[6.5, 9.5] x [5.25, 6]` in
/// its north wall and one `[0, 1] x [3, 4]` in its west wall. Heights
/// over 6, by distance from the wall lines. West of the west recess: the
/// strip `y` 4 to 6 has a ridge on `y = 5` at 7 from the hips' meeting
/// `(1, 5)` to the valley from `(1, 4)`, `(2, 5)`: 1. The strip `y` 0 to 3
/// has one on `y = 1.5` at 7.5 from `(1.5, 1.5)` to the valley from
/// `(1, 3)`, `(2.5, 1.5)`: 1. East of the north recess: the planes of its
/// east side and of the east wall meet on `x = 9.75` at 6.25, from the
/// hips' meeting `(9.75, 5.75)` to the valley from `(9.5, 5.25)`,
/// `(9.75, 5)`: 0.75. The south plane and the recess's back plane meet on
/// `y = 2.625` at 8.625, from the east hips' meeting `(7.375, 2.625)` to
/// the valley from `(6.5, 5.25)`, `(3.875, 2.625)`: 3.5. The plane of the
/// recess's west side, a strip between that valley and the hip from
/// `(6.5, 6)`, meets the plane of the west recess's back wall on
/// `x = 3.75` at 8.75, from the south hip `(3.75, 2.75)` to the north one
/// `(3.75, 3.25)`: 0.5. In all 6.75. With `passes` asking whether the
/// passing wall stands back anywhere the ridges came to 6.25.
#[test]
fn a_wall_that_waits_is_passed_by_a_wall_that_stands_back_elsewhere() {
    let pts = [
        (0.0, 0.0),
        (3.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (9.5, 6.0),
        (9.5, 5.25),
        (6.5, 5.25),
        (6.5, 6.0),
        (0.0, 6.0),
        (0.0, 4.0),
        (1.0, 4.0),
        (1.0, 3.0),
        (0.0, 3.0),
        (0.0, 2.0),
    ];
    let o = [
        0.5, 0.0, 0.3, 0.0, 0.0, 0.8, 1.5, 0.5, 0.3, 0.3, 0.01, 0.0, 0.0, 0.0,
    ];
    let (length, heights) = plate_ridges(&pts, &o);
    assert!((length - 6.75).abs() <= 1e-9, "ridges {length}");
    assert!(
        heights.iter().all(|z| [7.0, 7.5, 6.25, 8.625, 8.75]
            .iter()
            .any(|h| (z - h).abs() <= 1e-9)),
        "{heights:?}"
    );
}

/// MODEL-012, MODEL-017: where two walls of one line may come in at one
/// corner the one furthest from the overhang that passes them comes
/// first, whichever wall the outline starts at. Every plane is at 6 over its
/// wall line at 45°.
///
/// The house `[0, 10] x [0, 8]` with a bay `[0.5, 1.5] x [-0.5, 0]`, a
/// tower `[7.5, 8] x [8, 10]` and a bay `[-0.5, 0] x [7, 7.5]`: the
/// house's ridge of 2 at 10; the south bay's at 6.5 on `x = 1` from
/// `y = 0` to where the south plane is at 6.5, `y = 0.5`: 0.5; the
/// tower's at 6.25 on `x = 7.75` from `y = 9.75` to where the north plane
/// is at 6.25, `y = 7.75`: 2; the west bay's at 6.25 on `y = 7.25` from
/// `x = -0.25` to `x = 0.25`: 0.5. In all 5. Started at `(0, 7.75)` the
/// ridges came to 5.25 before.
#[test]
fn walls_of_one_line_come_in_alike_from_every_start() {
    let pts = [
        (0.0, 0.0),
        (0.5, 0.0),
        (0.5, -0.5),
        (1.5, -0.5),
        (1.5, 0.0),
        (2.5, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (8.0, 8.0),
        (8.0, 10.0),
        (7.5, 10.0),
        (7.5, 8.0),
        (0.0, 8.0),
        (0.0, 7.75),
        (0.0, 7.5),
        (-0.5, 7.5),
        (-0.5, 7.0),
        (0.0, 7.0),
        (0.0, 6.0),
    ];
    let o = [
        0.8, 0.3, 0.3, 0.3, 1.5, 0.8, 0.5, 0.0, 0.01, 0.0, 0.8, 0.3, 0.3, 0.8, 0.8, 0.3, 0.01,
        0.01, 0.0,
    ];
    let n = pts.len();
    for start in 0..n {
        let p: Vec<_> = (0..n).map(|i| pts[(i + start) % n]).collect();
        let v: Vec<_> = (0..n).map(|i| o[(i + start) % n]).collect();
        let (length, heights) = plate_ridges(&p, &v);
        assert!(
            (length - 5.0).abs() <= 1e-9,
            "from {start}: ridges {length}"
        );
        assert!(
            heights
                .iter()
                .all(|z| [10.0, 6.5, 6.25].iter().any(|h| (z - h).abs() <= 1e-9)),
            "from {start}: {heights:?}"
        );
    }
}

/// MODEL-012, MODEL-017: of a run of walls in one line passed by an
/// overhang round an inside corner at one end, the wall furthest from
/// that overhang comes in first, also where the wall round the outside
/// corner at the other end has an overhang longer than the run: round an
/// outside corner an overhang moves away from the run's line and passes
/// nothing. Every plane is at 6 over its wall line at 45°.
///
/// The house `[0, 6] x [0, 4]` with a bay `[0.5, 1.5] x [-0.5, 0]`. West
/// of the bay the south wall is two walls, `x` 0 to 0.25 with an overhang
/// of 0.01 and 0.25 to 0.5 with one of 0.5; the bay's west wall has an
/// overhang of 1.5 (eave line `x = -1`), its south wall 0.3 (`y = -0.8`),
/// the house's west wall 0.8 (`x = -0.8`), every other wall 0.5.
///
/// The eave outline, all walls moving out at once: the bay's west eave
/// line passes the wall of 0.5 when it has come 0.25 and the wall of
/// 0.01 at `0.7 t = 0.5`, `t = 5/7`, where that wall has come out to
/// `y = -1/140`. So the outline is `[-0.8, 6.5] x [-0.5, 4.5]` (36.5),
/// `[-1, 2] x [-0.8, -0.5]` (0.9) and `[-1, -0.8] x [-0.5, -1/140]`
/// (`0.2·(0.5 - 1/140)`). Neither wall of the run has a side in it and no
/// wall with a side has a lower roof under its overhang, so the roof
/// covers the outline once: area `(37.4 + 0.2·(0.5 - 1/140))·√2`,
/// nothing roofed twice. Above the walls the roof is that of the walls
/// without overhangs: the house's ridge on `y = 2` at 8 from `x = 2` to
/// 4, and the bay's on `x = 1` at 6.5 from `y = 0` to where the south
/// plane is at 6.5, `y = 0.5`: 2.5 in all. Started at the wall of 0.5 the
/// house's west overhang was taken to pass the run too, both walls came
/// first, and the wall of 0.5 came in with its eave line in front of the
/// other: 0.72 m² more.
#[test]
fn a_run_passed_round_an_inside_corner_comes_in_alike_from_every_start() {
    let pts = [
        (0.0, 0.0),
        (0.25, 0.0),
        (0.5, 0.0),
        (0.5, -0.5),
        (1.5, -0.5),
        (1.5, 0.0),
        (6.0, 0.0),
        (6.0, 4.0),
        (0.0, 4.0),
    ];
    let o = [0.01, 0.5, 1.5, 0.3, 0.5, 0.5, 0.5, 0.5, 0.8];
    let area = (37.4 + 0.2 * (0.5 - 1.0 / 140.0)) * 2f64.sqrt();
    let n = pts.len();
    for start in 0..n {
        let p: Vec<_> = (0..n).map(|i| pts[(i + start) % n]).collect();
        let v: Vec<_> = (0..n).map(|i| o[(i + start) % n]).collect();
        let defs: Vec<_> = v.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
        let r = roof(&walls(&p, &defs)).unwrap_or_else(|e| panic!("from {start}: {e:?}"));
        assert!(
            (r.area() - area).abs() <= 1e-9,
            "from {start}: area {} for {area}",
            r.area()
        );
        assert!(
            r.under_overhangs.abs() <= 1e-9,
            "from {start}: roofed twice {}",
            r.under_overhangs
        );
        let (length, heights) = plate_ridges(&p, &v);
        assert!(
            (length - 2.5).abs() <= 1e-9,
            "from {start}: ridges {length}"
        );
        assert!(
            heights
                .iter()
                .all(|z| [8.0, 6.5].iter().any(|h| (z - h).abs() <= 1e-9)),
            "from {start}: {heights:?}"
        );
    }
}

/// MODEL-012, MODEL-021: a wall without length that stays in the front
/// parts the two planes beside it, so a wall waiting between those two
/// planes does not come in across it, whichever wall the outline starts
/// at. Every plane is at 6 over its wall line at 45°.
///
/// The house `[0, 7] x [0, 4]` has a notch `[1, 2] x [0, 0.5]` in its
/// south wall and its south-east part `[6, 7] x [0, 0.5]` cut away. The
/// notch's back wall and the wall `y = 0.5` from 6 to 7 have overhangs of
/// 0.5, so both eave lines lie on `y = 0` with eaves at 5.5: one plane,
/// `z = 5.5 + y`. The south walls `x` 0 to 1 and 2 to 6 have none: one
/// plane, `z = 6 + y`. The wall `x = 6` from 0 to 0.5 is two walls of
/// 0.25, the upper with an overhang of 0.5; the west wall has one of 1
/// (eave at 5), the other walls none. The eave outline is `[-1, 7] x
/// [0, 4]`: the notch's sides (no overhang) are points on `y = 0`, and
/// the two walls on `x = 6` wait between the two planes until the corner
/// of those reaches their line, at `(6, 0)`.
///
/// The notch's back plane reaches its wall line at 6, where the notch's
/// sides start; so above 6 the roof is that of the walls without
/// overhangs. West of the notch the planes of `x = 0` and `x = 1` meet in
/// a ridge on `x = 0.5` at 6.5 from `y = 0.5` (where both meet the south
/// plane) to `y = 1` (where the notch's back plane is at 6.5): 0.5. The
/// planes from `y = 0.5` and `y = 4` meet on `y = 2.25` at 7.75, from
/// where the west plane is that high, `x = 1.75`, to where the east one
/// is, `x = 5.25`, but for the stretch the south plane between the
/// notch and `x = 6` rises above them: its hips from `(2, 0)` and
/// `(6, 0)` meet at `(4, 2)` at 8, and the north plane meets those of
/// `x = 2` and `x = 6` at 7.75 on `x = 3.75` and `x = 4.25`. Ridges 0.5 +
/// 2 + 1 = 3.5 at 6.5 and 7.75; area the outline's 32 times √2. Started
/// at the house's south-west corner the waiting walls came in at the
/// notch's west corner, the notch was lost and the ridge was 3 at 8.
#[test]
fn a_waiting_wall_does_not_come_in_across_a_wall_without_length() {
    let pts = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 0.5),
        (2.0, 0.5),
        (2.0, 0.0),
        (6.0, 0.0),
        (6.0, 0.25),
        (6.0, 0.5),
        (7.0, 0.5),
        (7.0, 4.0),
        (0.0, 4.0),
    ];
    let o = [0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 1.0];
    let n = pts.len();
    for start in 0..n {
        let p: Vec<_> = (0..n).map(|i| pts[(i + start) % n]).collect();
        let v: Vec<_> = (0..n).map(|i| o[(i + start) % n]).collect();
        let defs: Vec<_> = v.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
        let r = roof(&walls(&p, &defs)).unwrap_or_else(|e| panic!("from {start}: {e:?}"));
        assert!(
            (r.area() - 32.0 * 2f64.sqrt()).abs() <= 1e-9,
            "from {start}: area {}",
            r.area()
        );
        let (length, heights) = plate_ridges(&p, &v);
        assert!(
            (length - 3.5).abs() <= 1e-9,
            "from {start}: ridges {length}"
        );
        assert!(
            heights
                .iter()
                .all(|z| [6.5, 7.75].iter().any(|h| (z - h).abs() <= 1e-9)),
            "from {start}: {heights:?}"
        );
    }
}

/// MODEL-017, MODEL-002: the back of a recess that its sides' overhangs
/// close has no plane, however shallow the recess. The house
/// `[0, 10] x [0, 8]` at 45° from 3 with overhangs of 0.5 has a notch
/// `[4, 6] x [8 - d, 8]` in its north wall. The notch's sides have
/// overhangs of 1.2 each, together more than its width of 2, and its back
/// wall an eave at 3.2 with an overhang of 0.3. The sides' eave lines pass
/// each other, so the eave outline is the rectangle `[-0.5, 10.5] x
/// [-0.5, 8.5]`, 11 by 9: a hip roof with a ridge of 2 and an area of
/// `99 sqrt 2`, for a notch 0.31 deep and for one 0.29 deep, shallower
/// than the back wall's overhang.
#[test]
fn a_recess_closed_by_its_sides_overhangs_is_roofed_over_whatever_its_depth() {
    for d in [0.31, 0.29] {
        let pts = [
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 8.0),
            (6.0, 8.0),
            (6.0, 8.0 - d),
            (4.0, 8.0 - d),
            (4.0, 8.0),
            (0.0, 8.0),
        ];
        let mut defs = vec![(eave(45.0, 3.0), 0.5); 8];
        defs[3] = (eave(45.0, 3.0), 1.2);
        defs[4] = (eave(45.0, 3.2), 0.3);
        defs[5] = (eave(45.0, 3.0), 1.2);
        let r = build(&pts, &defs).unwrap_or_else(|e| panic!("depth {d}: {e:?}"));
        assert!(
            (r.area() - 99.0 * 2f64.sqrt()).abs() < 1e-9,
            "depth {d}: area {}",
            r.area()
        );
        assert!(
            (r.length(Ridge) - 2.0).abs() < 1e-9,
            "depth {d}: ridge {}",
            r.length(Ridge)
        );
    }
}

/// MODEL-017 (found on a captured roof, 2026-12-16): a wall whose plane
/// has no region in the roof of the eave lines has none below the
/// overhangs either. A house `[0, 12] x [0, 8]` at 45 degrees with gables
/// without overhang east and west and its north eave at 3 with overhang
/// 0.5. In the south wall a notch `[4, 6] x [0, 0.5]`: its back at eave 3
/// with overhang 0.8 (eave line `y = -0.3`, in front of the notch), its
/// west side at eave 2.4 and its east side at eave 3, both with overhang
/// 0.5 (eave lines `x = 4.5` and `x = 5.5`). The south wall west of the
/// notch has its eave at 3, east of it at 2.2, both with overhang 0.5.
/// The low west side makes the back stand on its wall line below the
/// overhangs.
///
/// By hand, east of the notch: the back's plane is `z = 3.3 + y` over
/// `x < 5.5`, the low south plane `z = 2.7 + y` over `x > 5.5`, the north
/// plane `z = 11.5 - y`. The two south planes are parallel, 0.6 apart,
/// and never meet: an upright face on `x = 5.5` stands between them. The
/// east side's eave line `x = 5.5` has only the stretch from `y = -0.5`
/// to `y = -0.3` in the eave outline, at 3; the low plane, starting at
/// 2.2 on `y = -0.5`, is at 2.4 where that stretch ends and comes up to 3
/// only at `y = 0.3`, behind the back's eave line. So its verge passes
/// the whole stretch below it and the east side has no region, and:
/// - east of `x = 5.5` the roof has no line but the low eave on
///   `y = -0.5`, the ridge on `y = 4.4` and the gable's verges on
///   `x = 12`;
/// - ridges on `y = 4.1` (5.5 long, at 7.4) and `y = 4.4` (6.5 long, at
///   7.1): 12;
/// - eaves: the south wall west of the notch from `x = 0` to `x = 3.9`,
///   where the west side's plane `z = 2.4 + (4.5 - x)` comes up to its
///   height; the back's from there to `x = 5.5`: 1.6; the west side's on
///   `x = 4.5` from `y = -0.5` to the back's wall line: 1; the low south
///   wall's 6.5; the north wall's 12. Together 25.
///
/// With the sides' overhangs 0 their eave lines are `x = 4` and `x = 6`
/// and the same holds there: eaves `3.4 + 2.6 + 1 + 6 + 12 = 25`.
///
/// Before, the roof below the overhangs gave the east side an eave from
/// `y = 0.3`, where the low plane reaches its height, to the back's wall
/// line: the upright face stood 0.2 further east beyond `y = 0.5`, with a
/// level edge of 0.2 on that line booked as an eave.
#[test]
fn a_side_wall_under_the_overhang_beside_it_has_no_plane_below_it_either() {
    let pts = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 0.5),
        (6.0, 0.5),
        (6.0, 0.0),
        (12.0, 0.0),
        (12.0, 8.0),
        (0.0, 8.0),
    ];
    let mut r = Report::default();
    for side in [0.5, 0.0] {
        let defs = [
            (eave(45.0, 3.0), 0.5),
            (eave(45.0, 2.4), side),
            (eave(45.0, 3.0), 0.8),
            (eave(45.0, 3.0), side),
            (eave(45.0, 2.2), 0.5),
            (gable(), 0.0),
            (eave(45.0, 3.0), 0.5),
            (gable(), 0.0),
        ];
        let roof = roof(&walls(&pts, &defs)).unwrap();
        let mut k = Case::new(format!("side overhang {side}"));
        k.len(&roof, Ridge, 12.0);
        k.len(&roof, Eave, 25.0);
        k.eq("top z", max_z(&roof), 7.4);
        let line = 6.0 - side;
        let stray = roof
            .lines
            .iter()
            .filter(|l| {
                let east = |p: &[f64; 3]| p[0] > line + 1e-6 && p[0] < 12.0 - 1e-6;
                let on = |y: f64| (l.a[1] - y).abs() < 1e-6 && (l.b[1] - y).abs() < 1e-6;
                (east(&l.a) || east(&l.b))
                    && !(l.kind == Eave && on(-0.5) || l.kind == Ridge && on(4.4))
            })
            .count();
        k.eq("lines within the low plane", stray as f64, 0.0);
        r.add(k);
    }
    r.finish("a_side_wall_under_the_overhang_beside_it_has_no_plane_below_it_either");
}

/// The house of the test above with a notch `[4, 6] x [0, d]` whose back
/// has an overhang of 0.8 and both sides 0.5, mirrored in `x = 6` when
/// `mirrored` (the outline turned round so that it stays
/// counter-clockwise).
fn notch(d: f64, mirrored: bool) -> Vec<Wall> {
    let pts = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, d),
        (6.0, d),
        (6.0, 0.0),
        (12.0, 0.0),
        (12.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(45.0, 3.0), 0.5),
        (eave(45.0, 2.4), 0.5),
        (eave(45.0, 3.0), 0.8),
        (eave(45.0, 3.0), 0.5),
        (eave(45.0, 2.2), 0.5),
        (gable(), 0.0),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.0),
    ];
    let ws = walls(&pts, &defs);
    if !mirrored {
        return ws;
    }
    ws.iter()
        .rev()
        .map(|w| Wall {
            a: V2::new(12.0 - w.b.x, w.b.y),
            b: V2::new(12.0 - w.a.x, w.a.y),
            ..w.clone()
        })
        .collect()
}

/// MODEL-017: a low side wall that the overhang of the back of its notch
/// closes keeps its plane under that overhang, and over it the overhang
/// is the back's own plane (review of the change above, 2026-12-17).
///
/// The notch of the test above `d` deep. Every plane is at 45°, so the
/// area is `√2` times the plan area of the faces, counting what lies
/// under an overhang twice. The south planes are `z = 3.5 + y` (the wall
/// west of the notch, eave line `y = -0.5`), `z = 3.8 - d + y` (the
/// back, eave line `y = d - 0.8`), `z = 2.7 + y` (east of the notch);
/// the west side's is `z = 6.9 - x` (eave 2.4 on `x = 4.5`), the north
/// plane `z = 11.5 - y`.
///
/// `d = 0.29`: the back's eave line `y = -0.51` lies 1 cm in front of the
/// south eave line. In the eave outline the sides come to nothing when
/// their walls have moved `d / 0.3` of their overhangs, on `x = 4 +
/// 5d/3 = 4.48333` and `x = 6 - 5d/3 = 5.51667`; the back's eave line
/// steps out 1 cm between the two. The outline: `12 x 9` and that step,
/// `(2 - 10d/3)·(0.3 - d) = 1.03333·0.01`.
/// - Below the overhangs the back stands on `y = d` up to 3.8. The low
///   west side runs from its eave line west to its hip with the plane
///   west of the notch, `x + y = 3.4` from `(3.9, -0.5)`, and north to the
///   back wall, which it reaches at `x = 3.4 - d = 3.11`, height 3.79:
///   the trapezoid between `y = -0.5` (0.6 wide) and `y = d` (1.39 wide),
///   `0.79·1.99/2 = 0.78605` in plan. Its south side, on the eave line
///   of the wall west of the notch, is a verge.
/// - The plane west of the notch reaches `y = d` there at 3.79, before
///   the back's plane starts at 3.8: an upright face 1 cm high on
///   `x = 3.11` parts the two planes behind the back wall, up to the
///   ridges at 7.5 (`y = 4`) and 7.505 (`y = 3.995`).
/// - The east side, eave 3, is passed by the plane east of the notch
///   (2.2) before it reaches its eave height: no plane. The plane east of
///   the notch ends on `x = 5.5` against the back's plane; the strip
///   `5.5 < x < 5.51667` under the back's overhang does not come in under
///   its edge and goes, as before this change.
/// - The overhang is the back's plane over the notch (`x` to 5.51667)
///   and over the west side's whole plane, which lies 1 cm under it at
///   the hip and lower everywhere else; it ends over the hip in a verge
///   of `0.79·√3 = 1.36832` and on `y = -0.5` from 3.9 to 4.48333 at 3.01
///   in an eave.
///
/// Area `(108 + 0.0103333 + 0.78605)·√2`. Eaves: west of the notch 3.9,
/// the back 0.58333 + 1.03333, the west side 0.79, east of the notch
/// `12 - 5.51667`, north 12: `24.5 + d = 24.79`. Ridges `3.11 + 2.39 +
/// 6.5 = 12`; the top at 7.505. Under the overhang: the west side's plane.
/// No line lies on the back's wall line but the west side's abutment.
///
/// `d = 0.30`: the back's eave line is the south eave line and the back
/// and the wall west of the notch are one plane `z = 3.5 + y`. The west
/// side's plane, `0.8·2.0/2 = 0.8` in plan, lies under it; area
/// `108.8·√2`, eaves 24.8, ridges 12, top 7.5.
///
/// Before, at `d = 0.29` the overhang over the west side was the plane
/// west of the notch, ending on the back's wall line 1 cm below the
/// back's plane in a level edge of 1.373 booked as an eave, and the west
/// side had no plane: area `152.75`, 1.1 below the roof at `d = 0.30`.
///
/// The second roof: a house `[0, 12] x [0, 8]` with a gable west, one
/// east with overhang 0.3 and its north eave at 3 (45°, overhang 0.5); a
/// notch `[4, 7] x [0, 0.8]` with its back at eave 3.4, 45°, overhang 1.2
/// (eave line `y = -0.4`, plane `z = 3.8 + y`), its east side at eave 3,
/// 45°, overhang 0.5 (eave line `x = 6.5`, plane `z = x - 3.5`); the wall
/// east of it at eave 3.4, 30°, no overhang (`z = 3.4 + y·tan 30°`), the
/// wall west of it at eave 2.6, 37°, overhang 0.5, the west side at eave
/// 3, 60°, overhang 0.3. In the eave outline the east side comes to
/// nothing when the walls have moved `0.8 / 1.2 = 2/3` of their
/// overhangs, on `x = 7 - 0.5·2/3 = 6.66667`, where the back's eave line
/// reaches the eave line `y = 0` east of the notch. Its plane runs from `x = 6.5`, `y` 0 to 0.8, to its hip with
/// the plane east of the notch, from `(6.9, 0, 3.4)` to the back's wall
/// line at `x = 3.5 + 3.4 + 0.8·tan 30° = 7.36188`: hip
/// `√(0.46188² + 0.8² + 0.46188²) = 1.03280`, abutment on `y = 0.8`
/// `0.86188·√2 = 1.21889`, its plan `0.8·(0.4 + 0.86188)/2 = 0.50475`,
/// all of it under the back's plane (`3.8 + y > x - 3.5` there), which
/// ends over the hip in a verge `√(0.46188² + 0.8² + 0.8²) = 1.22202` and
/// on `y = 0` from 6.66667 to 6.9 at 3.8 in an eave. Before, the east
/// side had no plane and an eave of 0.695 lay on the back's wall line.
#[test]
fn a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it() {
    let s2 = 2f64.sqrt();
    let mut rep = Report::default();
    for mirrored in [false, true] {
        let hand = if mirrored { "mirrored" } else { "as drawn" };
        let r = roof(&notch(0.29, mirrored)).unwrap();
        let mut k = Case::new(format!("0.29 {hand}"));
        let x = |x: f64| if mirrored { 12.0 - x } else { x };
        let step = (2.0 - 10.0 * 0.29 / 3.0) * 0.01;
        k.eq("area", r.area(), (108.0 + step + 0.78605) * s2);
        k.len(&r, Eave, 24.79);
        k.len(&r, Ridge, 12.0);
        k.eq("top z", max_z(&r), 7.505);
        k.eq("under", r.under_overhangs, 0.78605);
        k.len(&r, Hip, 0.79 * 3f64.sqrt());
        k.len(&r, VergeOblique, 0.79 * 3f64.sqrt());
        k.eq(
            "west side faces",
            r.faces
                .iter()
                .filter(|f| f.wall == if mirrored { 6 } else { 1 })
                .count() as f64,
            1.0,
        );
        // The west side's eave and the back's eave over its hip.
        let has = |kind, a: (f64, f64, f64), b: (f64, f64, f64)| {
            r.lines.iter().any(|l| {
                let near = |p: [f64; 3], q: (f64, f64, f64)| {
                    (p[0] - x(q.0)).abs() < 1e-6
                        && (p[1] - q.1).abs() < 1e-6
                        && (p[2] - q.2).abs() < 1e-6
                };
                l.kind == kind && (near(l.a, a) && near(l.b, b) || near(l.a, b) && near(l.b, a))
            })
        };
        k.eq(
            "west side eave",
            has(Eave, (4.5, -0.5, 2.4), (4.5, 0.29, 2.4)) as u8 as f64,
            1.0,
        );
        k.eq(
            "back eave over the west side",
            has(
                Eave,
                (3.9, -0.5, 3.01),
                (4.0 + 0.29 * 5.0 / 3.0, -0.5, 3.01),
            ) as u8 as f64,
            1.0,
        );
        let level = r
            .lines
            .iter()
            .filter(|l| {
                l.kind == Eave && (l.a[1] - 0.29).abs() < 1e-6 && (l.b[1] - 0.29).abs() < 1e-6
            })
            .count();
        k.eq("eaves on the back's wall line", level as f64, 0.0);
        rep.add(k);

        let r = roof(&notch(0.30, mirrored)).unwrap();
        let mut k = Case::new(format!("0.30 {hand}"));
        k.eq("area", r.area(), 108.8 * s2);
        k.len(&r, Eave, 24.8);
        k.len(&r, Ridge, 12.0);
        k.eq("top z", max_z(&r), 7.5);
        k.eq("under", r.under_overhangs, 0.8);
        rep.add(k);
    }

    let pts = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 0.8),
        (7.0, 0.8),
        (7.0, 0.0),
        (12.0, 0.0),
        (12.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (eave(37.0, 2.6), 0.5),
        (eave(60.0, 3.0), 0.3),
        (eave(45.0, 3.4), 1.2),
        (eave(45.0, 3.0), 0.5),
        (eave(30.0, 3.4), 0.0),
        (gable(), 0.3),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.0),
    ];
    let r = roof(&walls(&pts, &defs)).unwrap();
    let mut k = Case::new("second roof".into());
    let t = tan(30.0);
    let reach = 6.9 + 0.8 * t;
    let w = reach - 6.9;
    k.eq(
        "east side faces",
        r.faces.iter().filter(|f| f.wall == 3).count() as f64,
        1.0,
    );
    k.eq("under", r.under_overhangs, 0.8 * (0.4 + reach - 6.5) / 2.0);
    k.len(&r, Hip, (w * w + 0.64 + w * w).sqrt());
    k.len(&r, VergeOblique, (w * w + 0.64 + 0.64).sqrt());
    let on =
        |l: &tectora_roof::Line, y: f64| (l.a[1] - y).abs() < 1e-6 && (l.b[1] - y).abs() < 1e-6;
    let abutment = r
        .lines
        .iter()
        .filter(|l| l.kind == WallValley && on(l, 0.8) && l.walls[0] == Some(3))
        .map(|l| l.length())
        .sum::<f64>();
    k.eq("east side's abutment", abutment, (reach - 6.5) * s2);
    let back = r
        .lines
        .iter()
        .filter(|l| l.kind == Eave && on(l, 0.8))
        .count();
    k.eq("eaves on the back's wall line", back as f64, 0.0);
    let east = r
        .lines
        .iter()
        .filter(|l| l.kind == Eave && on(l, 0.0) && l.walls[0] == Some(2))
        .map(|l| l.length())
        .sum::<f64>();
    k.eq("back eave east of the notch", east, 6.9 - 20.0 / 3.0);
    rep.add(k);
    rep.finish("a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it");
}

/// The house of `notch` with other definitions for the wall west of the
/// notch (wall 0) and the back (wall 2), as drawn or mirrored.
fn notch_with(d: f64, west: Profile, back: Profile, mirrored: bool) -> Vec<Wall> {
    let mut ws = notch(d, false);
    ws[0].profile = west;
    ws[2].profile = back;
    if !mirrored {
        return ws;
    }
    ws.iter()
        .rev()
        .map(|w| Wall {
            a: V2::new(12.0 - w.b.x, w.b.y),
            b: V2::new(12.0 - w.a.x, w.a.y),
            ..w.clone()
        })
        .collect()
}

/// MODEL-017: where the plane of the wall beyond a notch lies above the
/// back's own plane, it still ends at its hip with the low side wall: it
/// lies beside the overhang, not over the lower roof; the back's plane is
/// over the low side only where it is above it, and between the two the
/// low side is open (math review own-core-34, MATH-001 and MATH-002).
///
/// The notch of `a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it`
/// `d` deep (0.29, and 0.2999 to see nothing jump at 0.30), with the
/// wall west of the notch at eave 3.3 instead of 3. Every plane is at
/// 45°. The planes: west of the notch `z = 3.8 + y` (eave line
/// `y = -0.5`), the back `z = 3.8 - d + y`, the west side `z = 6.9 - x`
/// (eave 2.4 on `x = 4.5`), the north `11.5 - y`.
///
/// - The west plane and the west side meet in the hip `x + y = 3.1`, from
///   `(3.6, -0.5, 3.3)` up to the west gable at `(0, 3.1, 6.9)`:
///   `3.6·√3`. East of it the west plane lies above the west side and is
///   no roof there: the wall west of the notch meets the west side round
///   an outside corner.
/// - The back's plane and the west side meet in the valley
///   `x + y = 3.1 + d`, from `(3.6 + d, -0.5)` to `(0, 3.1 + d, 6.9)`:
///   `(3.6 + d)·√3`, east of the hip. Between hip and valley the west
///   side is the roof, open; east of the valley the back's plane lies
///   over it: the trapezoid between `y = -0.5` (`0.9 - d` wide) and
///   `y = d` (1.4 wide), `(0.5 + d)·(2.3 - d)/2` in plan, the area under
///   the overhangs. Its side on the valley is that valley, not a verge.
/// - The outline: `12 x 9` and the back's step of `(2 - 10d/3)·(0.3 - d)`
///   (as in that test).
///
/// Area `(108 + step + under)·√2`. Eaves: west of the notch 3.6, the
/// back over the west side from the valley to `x = 4 + 5d/3`, the back
/// `2 - 10d/3`, the west side `0.5 + d`, east of the notch `6 + 5d/3`,
/// north 12: `24.5` whatever `d`. No oblique verge. Before, the west
/// plane's piece stayed over the west side between hip and valley:
/// `0.29·0.79` too much in plan, an eave of 0.29 over the west side's
/// verge, and the valley's foot booked as an oblique verge; at 0.30 it
/// was gone (0.34 m² and 0.3 m of eave over 0.1 mm of depth).
#[test]
fn the_plane_beyond_a_notch_above_the_backs_ends_at_its_hip_with_the_low_side() {
    let s2 = 2f64.sqrt();
    let s3 = 3f64.sqrt();
    let mut rep = Report::default();
    for mirrored in [false, true] {
        for d in [0.29, 0.2999] {
            let r = roof(&notch_with(d, eave(45.0, 3.3), eave(45.0, 3.0), mirrored)).unwrap();
            let mut k = Case::new(format!("{d} mirrored {mirrored}"));
            let step = (2.0 - 10.0 * d / 3.0) * (0.3 - d);
            let under = (0.5 + d) * (2.3 - d) / 2.0;
            k.eq("area", r.area(), (108.0 + step + under) * s2);
            k.eq("under", r.under_overhangs, under);
            k.len(&r, Eave, 24.5);
            k.len(&r, Hip, 3.6 * s3);
            k.len(&r, Valley, (3.6 + d) * s3);
            k.len(&r, VergeOblique, 0.0);
            rep.add(k);
        }
    }
    rep.finish("the_plane_beyond_a_notch_above_the_backs_ends_at_its_hip_with_the_low_side");
}

/// MODEL-006, MODEL-017: the back's own plane carried over a low side wall
/// keeps the back's pitch break: below the break height the segment of
/// the eave, above it the segment above the break, meeting in the break
/// line (math review own-core-34, MATH-003).
///
/// The notch of `a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it`
/// 0.29 deep, the back breaking from 45° to 60° at 3.4: its plane is
/// `z = 3.51 + y` up to `y = -0.11` and `3.4 + (y + 0.11)·√3` beyond.
/// Over the notch and over the west side (east of its hip with the plane
/// west of the notch, `x + y = 3.4`) the overhang is the back's surface,
/// so the break line `y = -0.11` runs from the hip, `x = 3.51`, to the
/// east end of the back's piece, `x = 6 - 5·0.29/3 = 5.51667`: 2.00667.
/// The verge over the hip: below the break from `(3.9, -0.5, 3.01)` to
/// `(3.51, -0.11, 3.4)`, `0.39·√3`; above it to `(3.11, 0.29, 3.4 + 0.4·√3)`,
/// `√(0.4² + 0.4² + 0.48) = √0.8`. The break is above every eave: the
/// eaves are those of the unbroken roof, 24.79, and none lies on the
/// back's wall line `y = 0.29`, where the back's surface goes on.
/// Before, the piece over the west side was the eave segment's plane
/// alone: 0.275 m² short, the break 1.03333 and an eave of 1.37333 on the
/// back's wall line.
#[test]
fn the_backs_plane_over_a_low_side_keeps_its_pitch_break() {
    let s3 = 3f64.sqrt();
    let mut rep = Report::default();
    for mirrored in [false, true] {
        let back = broken(45.0, 3.0, &[(3.4, 60.0)]);
        let r = roof(&notch_with(0.29, eave(45.0, 3.0), back, mirrored)).unwrap();
        let mut k = Case::new(format!("mirrored {mirrored}"));
        k.len(&r, Break, 2.0 + 0.02 / 3.0);
        k.len(&r, Eave, 24.79);
        k.len(&r, Hip, 0.79 * s3);
        k.len(&r, VergeOblique, 0.39 * s3 + 0.8f64.sqrt());
        let level = r
            .lines
            .iter()
            .filter(|l| {
                l.kind == Eave && (l.a[1] - 0.29).abs() < 1e-6 && (l.b[1] - 0.29).abs() < 1e-6
            })
            .count();
        k.eq("eaves on the back's wall line", level as f64, 0.0);
        rep.add(k);
    }
    rep.finish("the_backs_plane_over_a_low_side_keeps_its_pitch_break");
}

/// MODEL-006, MODEL-013, MODEL-017: where the back's eave segment and the
/// plane beyond are one as drawn, the back's own surface is still carried
/// over the low side segment by segment: "one as drawn" holds for the
/// surfaces, not for the eave segments alone (math review own-core-35,
/// MATH-002, GAP-MATH-003).
///
/// The house of `the_backs_plane_over_a_low_side_keeps_its_pitch_break`
/// with the notch `d` deep: the back's eave segment `z = 3.8 - d + y`
/// reaches the break at 3.4 on `y = d - 0.4`; the hip of the west side
/// with the plane west of the notch is `x + y = 3.4` (with the west wall
/// at 3.3, the valley with the back's plane `x + y = 3.1 + d`), and the
/// back's piece ends east at `x = 6 - 5·d/3`. So the break line runs from
/// `x = 3.8 - d` (west at 3.3: `x = 3.5`) to `6 - 5·d/3`: `2.2 - 2·d/3`,
/// 2.00327 at `d = 0.2951`, 2.00007 at 0.2999 and 2.0 at 0.30 (west at
/// 3.3, `d = 0.29`: 2.01667). Eaves `24.5 + d` (west at 3.3: 24.5), none on
/// the back's wall line, where the back's surface goes on. The eave of the
/// plane west of the notch ends at its hip, `x = 3.9`; the back's piece,
/// within 5 mm above that plane, has its own eave beyond. Before, from
/// `d = 0.2951` on, the unbroken plane west of the notch was carried over
/// the west side: the break about 1.0 long and an eave of 1.4 m on the
/// back's wall line; and with the west wall at 3.3 a strip 4 mm wide of the
/// plane west of the notch lay in the back's own strip, under the back's
/// segment above the break, with an eave of 1.0 on its wall line.
#[test]
fn a_broken_back_one_plane_as_drawn_with_the_wall_beside_it_keeps_its_break() {
    let mut rep = Report::default();
    let back = || broken(45.0, 3.0, &[(3.4, 60.0)]);
    for mirrored in [false, true] {
        for (d, west, brk, eaves) in [
            (0.2951, 3.0, 2.2 - 2.0 * 0.2951 / 3.0, 24.5 + 0.2951),
            (0.2999, 3.0, 2.2 - 2.0 * 0.2999 / 3.0, 24.5 + 0.2999),
            (0.30, 3.0, 2.0, 24.8),
            (0.29, 3.3, 6.0 - 5.0 * 0.29 / 3.0 - 3.5, 24.5),
        ] {
            let r = roof(&notch_with(d, eave(45.0, west), back(), mirrored)).unwrap();
            let mut k = Case::new(format!("{d}, west at {west}, mirrored {mirrored}"));
            k.len(&r, Break, brk);
            k.len(&r, Eave, eaves);
            let level = r
                .lines
                .iter()
                .filter(|l| {
                    l.kind == Eave && (l.a[1] - d).abs() < 1e-6 && (l.b[1] - d).abs() < 1e-6
                })
                .count();
            k.eq("eaves on the back's wall line", level as f64, 0.0);
            rep.add(k);
        }
    }
    rep.finish("a_broken_back_one_plane_as_drawn_with_the_wall_beside_it_keeps_its_break");
}

/// MODEL-013, MODEL-017: two parallel planes no more than `DRAWN_EPS`
/// apart are one plane as drawn, so where the back of a notch and the
/// wall beside it differ by that little the back's overhang over the low
/// side has no verge over the hip under it, and the hip under it is no
/// line, as when the two are one plane (math review own-core-34,
/// MATH-005).
///
/// The notch of `a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it`
/// `d` deep with `d` 0.296 and 0.2999: the back's plane `3.8 - d + y` lies
/// `0.3 - d` (4 mm, 0.1 mm) above the plane west of the notch `3.5 + y`.
/// At `d = 0.30` the two are one plane over the whole west side, which
/// lies under it: no hip, no oblique verge, area `108.8·√2`, eaves 24.8.
/// So here too: no hip and no oblique verge; the area is that of the
/// outline with the step plus the west side under the overhang, the
/// trapezoid between the hip `x + y = 3.4` and the west side's eave line
/// `x = 4.5`, from `y = -0.5` (0.6 wide) to `y = d` (`1.1 + d` wide):
/// `(0.5 + d)·(1.7 + d)/2`; and
/// eaves `24.5 + d`. Before, 1.38 m of hip and of oblique verge were
/// counted at 0.2999 and none at 0.30.
#[test]
fn a_back_as_drawn_one_plane_with_the_wall_beside_it_draws_no_line_between() {
    let s2 = 2f64.sqrt();
    let mut rep = Report::default();
    for mirrored in [false, true] {
        for d in [0.296, 0.2999] {
            let r = roof(&notch(d, mirrored)).unwrap();
            let mut k = Case::new(format!("{d} mirrored {mirrored}"));
            let step = (2.0 - 10.0 * d / 3.0) * (0.3 - d);
            let under = (0.5 + d) * (1.7 + d) / 2.0;
            k.eq("area", r.area(), (108.0 + step + under) * s2);
            k.eq("under", r.under_overhangs, under);
            k.len(&r, Eave, 24.5 + d);
            k.len(&r, Hip, 0.0);
            k.len(&r, VergeOblique, 0.0);
            rep.add(k);
        }
    }
    rep.finish("a_back_as_drawn_one_plane_with_the_wall_beside_it_draws_no_line_between");
}

/// A bay, `x` 6 to 6.5 by `y` 2 to 4, on the east wall of a 6 by 6 house
/// with all eaves at 6 m and 45 degrees and no overhangs, but: the east
/// wall's stretch `y` 0 to 1 has an overhang of 0.5 (eave line `x = 6.5`,
/// eave 5.5, plane `z = 12 - x`), and the bay's south wall an overhang of
/// 1.5 (eave line `y = 0.5`, eave 4.5, plane `z = 4 + y`). The stretch
/// `y` 1 to 2 between them has no overhang. Every plane is at 6 on its
/// wall line, so above the walls the roof is the roof without overhangs,
/// one plane at every point (`MODEL-001`): the house's hip roof to the
/// ridge point `(3, 3, 9)`, and on the bay the south plane `4 + y`, the
/// east plane `12.5 - x` and the north plane `10 - y`, with the ridge
/// `(5, 3)` to `(5.5, 3)` at 7, the hips from the bay's corners to
/// `(5.5, 3)`, and the valleys from `(6, 2)` and `(6, 4)` to `(5, 3)`.
///
/// The bay's south overhang runs past the stretch without overhang and
/// on under the overhang of the stretch `y` 0 to 1 beyond it. Outside the
/// walls the roof is what is drawn (`MODEL-017`): in front of a wall
/// without an overhang there is no roof but a lower roof's own overhang.
/// So the overhang of the stretch `y` 0 to 1 is `[6, 6.5] x [0, 1]` of
/// `12 - x` and ends at `y = 1`, the end of its wall, in a verge from
/// `(6.5, 1, 5.5)` to `(6, 1, 6)` that hangs 0.5 to 1.0 above the bay's
/// south overhang `[6, 6.5] x [0.5, 2]` of `4 + y`. That one runs on
/// under it to the wall: on `x = 6` from `(6, 0.5, 4.5)` to `(6, 2, 6)`
/// it ends on the faces of both stretches (`1.5·√2`), and over `[6, 6.5]
/// x [0.5, 1]` the two overhangs lie over each other: 0.25 under the
/// overhang. The stretch without overhang keeps its eave on its wall line
/// `x = 6` at 6, above the bay's south plane (`4 + y < 6` there).
///
/// Plan: inside the walls 37 (the house 36 and the bay 1), the two strips
/// 0.5 and 0.75: 38.25, all at 45 degrees: area `38.25·√2`. The plane
/// `12 - x` (the three stretches of the house's east wall) has `8` inside
/// the walls (the triangle to `(3, 3, 9)` less the bay's `(6, 2), (5, 3),
/// (6, 4)`) and 0.5 outside; the bay south `0.5 + 0.75`, east 1, north 0.5.
/// Eaves: 6 + 6 + 6 house, 2 the east wall north of the bay, 1 on
/// `x = 6.5` (`y` 0 to 1, at 5.5), 1 the stretch without overhang on
/// `x = 6`, 0.5 the bay's south (`y = 0.5`, at 4.5), 2 and 0.5 the bay's
/// east and north: 25. Ridge 0.5. Valleys `2·√3`, none outside the walls.
/// Verges: the strip of `12 - x` at `y = 0` and at `y = 1`, `√0.5` each;
/// the bay's south strip on `x = 6.5`, `1.5·√2`. Hips `4·3·√3 + 2·√3`.
/// Before, the plane `12 - x` was carried on in front of the stretch
/// without overhang to its valley with `4 + y` (plan 38.625, eaves 24.5).
#[test]
fn a_lower_eave_past_a_wall_without_overhang_runs_under_the_overhang_beyond() {
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 1.0),
        (6.0, 2.0),
        (6.5, 2.0),
        (6.5, 4.0),
        (6.0, 4.0),
        (6.0, 6.0),
        (0.0, 6.0),
    ];
    let mut defs: Vec<(Profile, f64)> = (0..9).map(|_| (eave(45.0, 6.0), 0.0)).collect();
    defs[1] = (eave(45.0, 5.5), 0.5);
    defs[3] = (eave(45.0, 4.5), 1.5);
    let r = roof(&walls(&pts, &defs)).unwrap();
    let s2 = 2f64.sqrt();
    let s3 = 3f64.sqrt();
    let mut k = Case::new("bay".to_string());
    k.eq("area", r.area(), 38.25 * s2);
    k.eq("under", r.under_overhangs, 0.25);
    let (faces, outline) = plan(&r);
    k.eq("faces in plan", faces, 38.25);
    k.eq("outline", outline, 38.0);
    let of = |w: usize| -> f64 {
        r.faces
            .iter()
            .filter(|f| f.wall == w)
            .map(|f| {
                let n = f.polygon.len();
                0.5 * (0..n)
                    .map(|i| {
                        let (a, b) = (f.polygon[i], f.polygon[(i + 1) % n]);
                        a[0] * b[1] - a[1] * b[0]
                    })
                    .sum::<f64>()
            })
            .sum()
    };
    k.eq("east plane", of(1) + of(2) + of(6), 8.5);
    k.eq("bay south", of(3), 1.25);
    k.eq("bay east", of(4), 1.0);
    k.eq("bay north", of(5), 0.5);
    k.len(&r, Eave, 25.0);
    k.len(&r, Ridge, 0.5);
    k.len(&r, Valley, 2.0 * s3);
    k.len(&r, Hip, 14.0 * s3);
    k.eq(
        "verges",
        r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique),
        2.5 * s2,
    );
    k.len(&r, WallValley, 1.5 * s2);
    let ridge = r.lines.iter().find(|l| l.kind == Ridge);
    let at = ridge.map(|l| {
        let (lo, hi) = if l.a[0] < l.b[0] {
            (l.a, l.b)
        } else {
            (l.b, l.a)
        };
        (lo[0], lo[1], lo[2], hi[0], hi[1], hi[2])
    });
    k.eq("ridge from x", at.map_or(f64::NAN, |a| a.0), 5.0);
    k.eq("ridge y", at.map_or(f64::NAN, |a| a.1), 3.0);
    k.eq("ridge z", at.map_or(f64::NAN, |a| a.2), 7.0);
    k.eq("ridge to x", at.map_or(f64::NAN, |a| a.3), 5.5);
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_lower_eave_past_a_wall_without_overhang_runs_under_the_overhang_beyond");
}

/// A house `[0, 8] x [0, 8]` with a bay `[-0.5, 0] x [6.5, 7]` on its west
/// wall, all at 45 degrees with the eave at `6 - overhang`, so every plane
/// is at 6 on its wall line. Overhangs from `(0, 0)` anticlockwise: 0.75,
/// 0.4 (from `(3, 0)`), 0, 0.75 (from `(8, 1)`), 0.75, 1 (`(0, 8)` to
/// `(0, 7)`), 1.5, 0.25, 1.5 (the bay's north, west and south walls), 0
/// (`(0, 6.5)` to `(0, 5.5)`), 0.75 (`(0, 5.5)` to `(0, 0)`). The strip of
/// the west wall `(0, 5.5)-(0, 0)` ends at `y = 5.5`, where the wall
/// without an overhang in its line begins (`MODEL-017`); beyond that
/// wall's far end, `y = 6.5`, the bay lies within the strip's band, and
/// its roof within the walls is the roof without overhangs all the same.
///
/// The bay's planes `6 + (7 - y)`, `6 + (x + 0.5)`, `6 + (y - 6.5)` and
/// the house's west plane `6 + x`: hips from `(-0.5, 7, 6)` and
/// `(-0.5, 6.5, 6)` meet at `(-0.25, 6.75, 6.25)`, valleys from `(0, 7, 6)`
/// and `(0, 6.5, 6)` at `(0.25, 6.75, 6.25)`, the ridge between them is
/// 0.5 long; the house is a pyramid with no ridge. With the strip ended
/// for the whole band, the bay's south plane went on over its ridge to
/// `(0, 7, 6.5)` and the ridge was 0.25 (plate probe, seed 3, mode 4,
/// case 3725).
#[test]
fn a_bay_beyond_a_wall_without_overhang_keeps_its_ridge_within_the_walls() {
    let pts = [
        (0.0, 0.0),
        (3.0, 0.0),
        (8.0, 0.0),
        (8.0, 1.0),
        (8.0, 8.0),
        (0.0, 8.0),
        (0.0, 7.0),
        (-0.5, 7.0),
        (-0.5, 6.5),
        (0.0, 6.5),
        (0.0, 5.5),
    ];
    let o = [0.75, 0.4, 0.0, 0.75, 0.75, 1.0, 1.5, 0.25, 1.5, 0.0, 0.75];
    let mut rep = Report::default();
    for (label, r) in plate_poses(&pts, &o) {
        let mut k = Case::new(label);
        let Ok(r) = r else {
            k.eq("refused", 1.0, 0.0);
            rep.add(k);
            continue;
        };
        k.len(&r, Ridge, 0.5);
        if !has_line(&r, Ridge, [-0.25, 6.75, 6.25], [0.25, 6.75, 6.25]) {
            k.eq("bay ridge (-0.25, 6.75)-(0.25, 6.75)", 0.0, 1.0);
        }
        rep.add(k);
    }
    rep.finish("a_bay_beyond_a_wall_without_overhang_keeps_its_ridge_within_the_walls");
}

/// A house `[0, 6] x [0, 8]` with a wing `[2.5, 5.5] x [8, 9]` on its
/// north wall, all at 45 degrees with the eave at `6 - overhang`, so every
/// plane is at 6 on its wall line. Overhangs only on the house wall
/// `(5.75, 8)` to `(5.5, 8)` and the wing's east wall, 0.5 each; the house
/// wall `(6, 8)` to `(5.75, 8)` has none. The wing's east eave line `x = 6`
/// is the line of the house's east wall: the overhang passes the run of
/// the two short walls exactly, and the parallel planes beside the run
/// have no corner that could reach its line (`MODEL-017`).
///
/// Above the walls the roof is the roof without overhangs (every plane
/// at 6 on its wall line): the house's hip roof `z = 6 + y`, `12 - x`,
/// `14 - y`, `6 + x` with the ridge `(3, 3)` to `(3, 5)` at 9 and the hip
/// from `(6, 8, 6)` to `(3, 5, 9)`; the wing's planes `11.5 - x`,
/// `15 - y`, `x + 3.5` with the ridge `(4, 6.5)` to `(4, 7.5)` at 7.5, its
/// hips from `(2.5, 9)` and `(5.5, 9)` and its valleys from `(2.5, 8)` and
/// `(5.5, 8)` to `(4, 6.5)`. The run's plane `14 - y` is the house's north
/// plane: the run comes in on its wall line `y = 8` at 6, where the step
/// between the house's east plane and the wing's east plane stands, and
/// that step is its face below 6.
///
/// Outside the walls only the wing's east overhang, `[5.5, 6] x [8, 9]`
/// in plan (0.5), plane `11.5 - x`: it ends on the house wall `y = 8` in
/// an abutment `(6, 8, 5.5)` to `(5.5, 8, 6)` and passes over the wing's
/// north wall line in a verge `(6, 9, 5.5)` to `(5.5, 9, 6)`, each
/// `√0.5`. The run's overhang never comes in: its strip lies under the
/// wing's overhang, which is the roof there.
///
/// Plan `48 + 3 + 0.5`: area `51.5·√2`, nothing under an overhang. Ridge
/// 3; hips `4·3·√3 + 2·1.5·√3 = 15·√3`; valleys `3·√3`; eaves
/// `6 + 8 + 8 + 2.5 + 1 + 3 + 1 + 0.5 = 30` (the house's north eave over
/// the run's step at 6, 0.5). Before, the step stayed upright to the
/// top: the house's east plane went on over the wing's east half and the
/// wing's ridge lay at 7.75.
#[test]
fn a_run_passed_exactly_between_eave_lines_in_one_line_comes_in_on_its_wall_line() {
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 8.0),
        (5.75, 8.0),
        (5.5, 8.0),
        (5.5, 9.0),
        (2.5, 9.0),
        (2.5, 8.0),
        (0.0, 8.0),
    ];
    let over = [0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0];
    let defs: Vec<(Profile, f64)> = over.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let ws = walls(&pts, &defs);
    let n = ws.len();
    let s2 = 2f64.sqrt();
    let s3 = 3f64.sqrt();
    let mut rep = Report::default();
    for start in 0..n {
        let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
        for mirrored in [false, true] {
            let v: Vec<Wall> = if mirrored {
                turned
                    .iter()
                    .rev()
                    .map(|w| Wall {
                        a: V2::new(-w.b.x, w.b.y),
                        b: V2::new(-w.a.x, w.a.y),
                        ..w.clone()
                    })
                    .collect()
            } else {
                turned.clone()
            };
            let mut k = Case::new(format!("from wall {start}, mirrored {mirrored}"));
            let r = match roof(&v) {
                Ok(r) => r,
                Err(e) => {
                    k.errors.push(format!("{e:?}"));
                    rep.add(k);
                    continue;
                }
            };
            k.eq("area", r.area(), 51.5 * s2);
            k.eq("under", r.under_overhangs, 0.0);
            k.len(&r, Ridge, 3.0);
            k.len(&r, Hip, 15.0 * s3);
            k.len(&r, Valley, 3.0 * s3);
            k.len(&r, Eave, 30.0);
            k.len(&r, WallValley, 0.5f64.sqrt());
            k.eq(
                "verges",
                r.length(VergeLeft) + r.length(VergeRight),
                0.5f64.sqrt(),
            );
            k.only(
                &r,
                &[Eave, Ridge, Hip, Valley, VergeLeft, VergeRight, WallValley],
            );
            let wing_ridge = r
                .lines
                .iter()
                .filter(|l| l.kind == Ridge && (l.a[2] - 7.5).abs() < 1e-6)
                .map(|l| l.length())
                .sum::<f64>();
            k.eq("wing ridge at 7.5", wing_ridge, 1.0);
            rep.add(k);
        }
    }
    rep.finish("a_run_passed_exactly_between_eave_lines_in_one_line_comes_in_on_its_wall_line");
}

/// The length of the lines of `kind` above the height `z`.
fn above(r: &Roof, kind: tectora_roof::LineKind, z: f64) -> f64 {
    r.lines
        .iter()
        .filter(|l| l.kind == kind)
        .map(|l| {
            let (lo, hi) = if l.a[2] < l.b[2] {
                (l.a, l.b)
            } else {
                (l.b, l.a)
            };
            if hi[2] <= z + 1e-9 {
                return 0.0;
            }
            let s = if lo[2] >= z {
                0.0
            } else {
                (z - lo[2]) / (hi[2] - lo[2])
            };
            let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            (1.0 - s) * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .sum()
}

/// A house `[0, 7] x [0, 4]` with a notch `[1, 2] x [0, 0.5]` in its
/// south wall, whose west side is three walls in one line (`y` 0 to 0.2,
/// 0.2 to 0.35, 0.35 to 0.5), and a step `[6, 7] x [0, 0.5]` cut from its
/// south-east corner. All at 45 degrees with the eave at `6 - overhang`,
/// so every plane is at 6 on its wall line; overhangs (from `(0, 0)`
/// anticlockwise) 0.5; 1.5, 0.01, 1.5 (the notch's west side); 1.5 (its
/// back); 0 (its east side); 0.5; 0 (the step's side `x = 6`); 1.5; 0.01;
/// 1.5; 1.5. The notch's west side is one plane, `z = 7 - x`; its
/// overhang of 1.5 closes the notch, which is roofed over as `MODEL-002`
/// has it. The step's side `x = 6` waits too (the overhang of the wall
/// `y = 0.5` beyond it passes it), between the same two planes as the
/// notch's side: `z = 6 + y` and `z = 5.5 + y`.
///
/// By hand, above the walls (above 6): in the west, the south plane
/// `6 + y` over the notch, the west plane `6 + x` and the north plane
/// `10 - y`: hips from `(0, 0)` and `(0, 4)` to `(2, 2, 8)`, `2·√3` each.
/// In the east, the planes of the roof without overhangs: `6 + y`, the
/// step's side `12 - x`, the step's top `5.5 + y`, the east wall
/// `13 - x` and `10 - y`. Hip `6 + y = 12 - x` from `(6, 0, 6)` to
/// `(4, 2, 8)`, `2·√3`; valley `12 - x = 5.5 + y` from `(6, 0.5, 6)` to
/// `(4.25, 2.25, 7.75)`, `1.75·√3`; hips from `(7, 0.5)` and `(7, 4)` to
/// `(5.25, 2.25, 7.75)`, `1.75·√3` each, and from `(4.25, 2.25)` to
/// `(4, 2, 8)`, `0.25·√3`; ridges `y = 2` from `x` 2 to 4 at 8 and
/// `y = 2.25` from `x` 4.25 to 5.25 at 7.75. Hips `9.75·√3`, valley
/// `1.75·√3`, ridges 3, and no eave above 6.
///
/// Before, from the walls `(1, 0.2)` and `(1, 0.35)` on, the step's side
/// came in at the notch's corner (its rank, 0, beat the notch side's 2,
/// though its line lies 4.25 m further): it stood upright to 7 with a
/// level eave there, and the valley was gone (MATH-004 of the own-core
/// math review, `MODEL-017`).
#[test]
fn walls_waiting_between_the_same_planes_come_in_nearest_first() {
    let pts = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 0.2),
        (1.0, 0.35),
        (1.0, 0.5),
        (2.0, 0.5),
        (2.0, 0.0),
        (6.0, 0.0),
        (6.0, 0.5),
        (7.0, 0.5),
        (7.0, 4.0),
        (0.0, 4.0),
    ];
    let over = [0.5, 1.5, 0.01, 1.5, 1.5, 0.0, 0.5, 0.0, 1.5, 0.01, 1.5, 1.5];
    let defs: Vec<(Profile, f64)> = over.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let ws = walls(&pts, &defs);
    let n = ws.len();
    let s3 = 3f64.sqrt();
    let mut rep = Report::default();
    for start in 0..n {
        let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
        for mirrored in [false, true] {
            let v: Vec<Wall> = if mirrored {
                turned
                    .iter()
                    .rev()
                    .map(|w| Wall {
                        a: V2::new(-w.b.x, w.b.y),
                        b: V2::new(-w.a.x, w.a.y),
                        ..w.clone()
                    })
                    .collect()
            } else {
                turned.clone()
            };
            let mut k = Case::new(format!("from wall {start}, mirrored {mirrored}"));
            let r = match roof(&v) {
                Ok(r) => r,
                Err(e) => {
                    k.errors.push(format!("{e:?}"));
                    rep.add(k);
                    continue;
                }
            };
            k.eq("hips above 6", above(&r, Hip, 6.0), 9.75 * s3);
            k.eq("valleys above 6", above(&r, Valley, 6.0), 1.75 * s3);
            k.eq("ridges", above(&r, Ridge, 6.0), 3.0);
            k.eq("eaves above 6", above(&r, Eave, 6.0), 0.0);
            rep.add(k);
        }
    }
    rep.finish("walls_waiting_between_the_same_planes_come_in_nearest_first");
}

/// A house `[0, 7] x [0, 4]` with a notch `[1, 2] x [0, 0.5]` in its
/// south wall, its west side in two walls, and a step `[6, 7] x [0, 0.5]`
/// cut from the south-east corner, its side `x = 6` in two walls too. All
/// at 45 degrees with the eave at `6 - overhang`, so every plane is at 6
/// on its wall line; overhangs (from `(0, 0)` anticlockwise) 2.5; 0.01,
/// 0.5 (the notch's west side); 1.5 (its back); 0.5 (its east side); 2.5;
/// 0.01, 0.8 (the step's side); 1.5; 0.01; 0.01; 0.
///
/// By hand, above the walls the roof is the roof without overhangs
/// (`MODEL-001`), of the planes `6 + y` (south), `7 - x` (the notch's west
/// side), `5.5 + y` (its back), `4 + x` (its east side), `12 - x` (the
/// step's side), `5.5 + y` (the step's top), `13 - x` (east), `10 - y`
/// (north) and `6 + x` (west). Hips: `(0, 0)` and `(1, 0)` to
/// `(0.5, 0.5, 6.5)`, `0.5·√3` each; `(0.5, 1)` and `(0, 4)` to
/// `(1.75, 2.25, 7.75)`, `1.25·√3` and `1.75·√3`; `(2, 0)` and `(6, 0)` to
/// `(4, 2, 8)`, `2·√3` each; `(3.75, 2.25)` and `(4.25, 2.25)` to
/// `(4, 2, 8)`, `0.25·√3` each; `(7, 0.5)` and `(7, 4)` to
/// `(5.25, 2.25, 7.75)`, `1.75·√3` each: `12·√3`. Valleys `(1, 0.5)` to
/// `(0.5, 1, 6.5)`, `0.5·√3`; `(2, 0.5)` to `(3.75, 2.25, 7.75)` and
/// `(6, 0.5)` to `(4.25, 2.25, 7.75)`, `1.75·√3` each: `4·√3`. Ridges
/// `x = 0.5` from `y` 0.5 to 1 at 6.5, and `y = 2.25` from `x` 1.75 to
/// 3.75 and 4.25 to 5.25 at 7.75: 3.5. The highest point is `(4, 2, 8)`;
/// no verge and no eave lies above 6.
///
/// Before, the step's side `x = 6` (standing back) took the notch's west
/// side `x = 1`, five metres away, as a wall beside its overhang, and put
/// its own plane `12 - x` over the notch's back: a face and a verge at 11
/// over `(1, 0.49)`, with 0.5 m more eave from some start walls
/// (MATH-003 of the own-core math review).
#[test]
fn a_plane_beside_an_overhang_is_that_of_a_wall_beside_it_not_one_far_off() {
    let pts = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 0.25),
        (1.0, 0.5),
        (2.0, 0.5),
        (2.0, 0.0),
        (6.0, 0.0),
        (6.0, 0.25),
        (6.0, 0.5),
        (7.0, 0.5),
        (7.0, 4.0),
        (0.0, 4.0),
    ];
    let over = [
        2.5, 0.01, 0.5, 1.5, 0.5, 2.5, 0.01, 0.8, 1.5, 0.01, 0.01, 0.0,
    ];
    let defs: Vec<(Profile, f64)> = over.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let ws = walls(&pts, &defs);
    let n = ws.len();
    let s3 = 3f64.sqrt();
    let mut rep = Report::default();
    for start in 0..n {
        let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
        for mirrored in [false, true] {
            let v: Vec<Wall> = if mirrored {
                turned
                    .iter()
                    .rev()
                    .map(|w| Wall {
                        a: V2::new(-w.b.x, w.b.y),
                        b: V2::new(-w.a.x, w.a.y),
                        ..w.clone()
                    })
                    .collect()
            } else {
                turned.clone()
            };
            let mut k = Case::new(format!("from wall {start}, mirrored {mirrored}"));
            let r = match roof(&v) {
                Ok(r) => r,
                Err(e) => {
                    k.errors.push(format!("{e:?}"));
                    rep.add(k);
                    continue;
                }
            };
            k.eq("highest point", max_z(&r), 8.0);
            k.eq("hips above 6", above(&r, Hip, 6.0), 12.0 * s3);
            k.eq("valleys above 6", above(&r, Valley, 6.0), 4.0 * s3);
            k.eq("ridges", above(&r, Ridge, 6.0), 3.5);
            k.eq("eaves above 6", above(&r, Eave, 6.0), 0.0);
            let verges = [VergeLeft, VergeRight, VergeOblique]
                .iter()
                .map(|&v| above(&r, v, 6.0))
                .sum::<f64>();
            k.eq("verges above 6", verges, 0.0);
            rep.add(k);
        }
    }
    rep.finish("a_plane_beside_an_overhang_is_that_of_a_wall_beside_it_not_one_far_off");
}

/// MODEL-017: the overhang is built as drawn; the free verge of the
/// back's plane carried over a low notch side is not cut by height,
/// however far it hangs above the plane beyond (GAP-MATH-001, decided
/// 2026-12-18).
///
/// The notch of `a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it`,
/// `d = 0.29` deep, with the wall west of the notch at eave `w` 2.7 and
/// 2.55 instead of 3 (plane `w + 0.5 + y`). The back's plane
/// `3.8 - d + y` is `3.3 - d - w` above it (0.31 and 0.46 m), parallel.
/// The low west side (plane `6.9 - x`) meets the plane west of the notch
/// in its hip `x + y = 6.4 - w`, from `(6.9 - w, -0.5)` to
/// `(6.4 - w - d, d)`: in plan `(0.5 + d)·√2`, rising `0.5 + d`, so
/// `(0.5 + d)·√3` long. The back's plane goes over the west side's whole
/// face, the trapezoid from its eave line `x = 4.5` west to that hip,
/// between `y = -0.5` (`w - 2.4` wide) and `y = d` (`w - 1.9 + d`
/// wide): `(0.5 + d)·(2w - 4.3 + d)/2` under the overhang. It ends over
/// the hip in a verge of the same `(0.5 + d)·√3` (the back's plane rises
/// as fast along it), and the hip under it is a line too. Eaves as with
/// `w = 3`: the eave west of the notch ends at the hip and the back's
/// overhang takes it on along `y = -0.5` to the same point, `24.5 + d`.
#[test]
fn the_backs_plane_over_a_low_side_ends_in_a_verge_however_high_it_hangs() {
    let s3 = 3f64.sqrt();
    let d = 0.29;
    let mut rep = Report::default();
    for mirrored in [false, true] {
        for w in [2.7, 2.55] {
            let r = roof(&notch_with(d, eave(45.0, w), eave(45.0, 3.0), mirrored)).unwrap();
            let mut k = Case::new(format!("w {w} mirrored {mirrored}"));
            k.eq(
                "under",
                r.under_overhangs,
                (0.5 + d) * (2.0 * w - 4.3 + d) / 2.0,
            );
            k.len(&r, VergeOblique, (0.5 + d) * s3);
            k.len(&r, Hip, (0.5 + d) * s3);
            k.len(&r, Valley, 0.0);
            k.len(&r, Eave, 24.5 + d);
            rep.add(k);
        }
    }
    rep.finish("the_backs_plane_over_a_low_side_ends_in_a_verge_however_high_it_hangs");
}

/// A plate drawn from every corner and mirrored (in the y axis, walls
/// turned round): 45 degrees, eave at `6 - overhang`, so every plane is at
/// 6 on its wall line. With the label of each pose; a mirrored roof's
/// lines are mirrored back.
fn plate_poses(
    pts: &[(f64, f64)],
    o: &[f64],
) -> Vec<(String, Result<Roof, tectora_roof::RoofError>)> {
    let defs: Vec<_> = o.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
    let drawn = walls(pts, &defs);
    let mirror = |ws: &[Wall]| -> Vec<Wall> {
        ws.iter()
            .rev()
            .map(|w| Wall {
                a: V2::new(-w.b.x, w.b.y),
                b: V2::new(-w.a.x, w.a.y),
                ..w.clone()
            })
            .collect()
    };
    let back = |mut r: Roof| {
        for l in &mut r.lines {
            l.a[0] = -l.a[0];
            l.b[0] = -l.b[0];
            l.kind = match l.kind {
                VergeLeft => VergeRight,
                VergeRight => VergeLeft,
                k => k,
            };
        }
        r
    };
    let mut out = Vec::new();
    for s in 0..drawn.len() {
        let mut w = drawn.clone();
        w.rotate_left(s);
        out.push((format!("start {s}"), roof(&w)));
        out.push((format!("mirrored, start {s}"), roof(&mirror(&w)).map(back)));
    }
    out
}

/// Whether a line of `kind` runs from `a` to `b` (either way), to the
/// micrometre.
fn has_line(r: &Roof, kind: tectora_roof::LineKind, a: [f64; 3], b: [f64; 3]) -> bool {
    let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() <= 1e-6);
    r.lines
        .iter()
        .any(|l| l.kind == kind && (near(l.a, a) && near(l.b, b) || near(l.a, b) && near(l.b, a)))
}

/// The house of
/// `a_run_passed_exactly_between_eave_lines_in_one_line_comes_in_on_its_wall_line`
/// with the wing `[0.5, 5.5] x [8, 9]` across nearly all of the north
/// wall, so that a run passed exactly lies at each end of it in the one
/// line `y = 8`: `(6, 8)-(5.75, 8)` without and `(5.75, 8)-(5.5, 8)` with
/// an overhang of 0.5, and `(0.5, 8)-(0.25, 8)` with and `(0.25, 8)-(0, 8)`
/// without. The wing's east and west walls have overhangs of 0.5, their
/// eave lines `x = 6` and `x = 0` are the wall lines of the house's east
/// and west walls (no overhang); no other overhang. 45 degrees, eaves at
/// `6 - overhang`: every plane is at 6 on its wall line (code review
/// own-core-37: after the first run comes in, the waiting walls of the
/// same plane were dropped all over the building).
///
/// Above the walls the roof without overhangs: the house's ridge `(3, 3)`
/// to `(3, 5)` at 9 and its four hips of `3·√3`; the wing's planes
/// `15 - y`, `5.5 + x`, `11.5 - x` meet the house's north plane `14 - y`
/// in the valleys `x + y = 8.5` from `(0.5, 8, 6)` and `y - x = 2.5` from
/// `(5.5, 8, 6)` to `(3, 5.5, 8.5)`, and have the hips from `(0.5, 9, 6)`
/// and `(5.5, 9, 6)` to `(3, 6.5, 8.5)`, each `2.5·√3`, and the ridge
/// `(3, 5.5)` to `(3, 6.5)` at 8.5. Both runs come in on their wall line
/// at 6 (their plane is the house's north plane).
///
/// Outside the walls the two side overhangs of the wing, `[0, 0.5] x
/// [8, 9]` and `[5.5, 6] x [8, 9]`, each ending on the house wall in an
/// abutment and over the wing's north wall line in a verge, `√0.5` each.
/// Plan 48 + 5 + 1 = 54: area `54·√2`. Ridge 3, hips `17·√3`, valleys
/// `5·√3`, eaves 6 + 8 + 8 + 5 + 1 + 1 + 0.5 + 0.5 = 30 (the house's
/// north eave over each run, 0.5). Before, the second run never came in
/// and the wing's hips and valleys were short (hips `14.75·√3`).
#[test]
fn two_runs_passed_exactly_in_one_line_both_come_in_on_their_wall_line() {
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 8.0),
        (5.75, 8.0),
        (5.5, 8.0),
        (5.5, 9.0),
        (0.5, 9.0),
        (0.5, 8.0),
        (0.25, 8.0),
        (0.0, 8.0),
    ];
    let o = [0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.5, 0.5, 0.0, 0.0];
    let s2 = 2f64.sqrt();
    let s3 = 3f64.sqrt();
    let mut rep = Report::default();
    for (label, r) in plate_poses(&pts, &o) {
        let mut k = Case::new(label);
        let Ok(r) = r else {
            k.eq("refused", 1.0, 0.0);
            rep.add(k);
            continue;
        };
        k.eq("area", r.area(), 54.0 * s2);
        k.eq("under", r.under_overhangs, 0.0);
        k.len(&r, Ridge, 3.0);
        k.len(&r, Hip, 17.0 * s3);
        k.len(&r, Valley, 5.0 * s3);
        k.len(&r, Eave, 30.0);
        k.len(&r, WallValley, s2);
        k.eq(
            "verges",
            r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique),
            s2,
        );
        k.eq(
            "wing ridge",
            f64::from(u8::from(has_line(
                &r,
                Ridge,
                [3.0, 5.5, 8.5],
                [3.0, 6.5, 8.5],
            ))),
            1.0,
        );
        rep.add(k);
    }
    rep.finish("two_runs_passed_exactly_in_one_line_both_come_in_on_their_wall_line");
}

/// A roof whose own planes do not bound it over their wall lines is
/// refused by name (MODEL-017): every plane is swept in from its eave
/// line, so just inside an eave wall's line no face is above that wall's
/// own plane. Two plates of the mechanism table, 45 degrees, every eave
/// at `6 - overhang`, so every plane is at 6 on its wall line and the roof
/// inside the walls is the roof of the walls without their overhangs.
///
/// One (1/9/2905): a house `[0, 8] x [0, 6]` with an east bay `[8, 9] x
/// [0.5, 3.5]`, overhangs from `(0, 0)` anticlockwise 0.5, 1.5, 1.5, 0,
/// 1.5, 0.8, 0, 0.01, 0. By hand: the house ridge `y = 3` from `x` 3 to 5
/// at 9; the bay's sides `5.5 + y` and `9.5 - y` close at `y = 2`, `z =
/// 7.5`, from the front's hips at `x = 7.5` to the house's east plane
/// `14 - x` at `x = 6.5`: ridge 1; valleys from `(8, 0.5, 6)` and `(8,
/// 3.5, 6)` to `(6.5, 2, 7.5)`, `1.5·√3` each. The kernel gave the
/// valleys `1.75·√3` in all, the bay's south side losing its side to the
/// overhangs before its plane was over its wall line.
///
/// Two (0/3/1466): a house `[0, 10] x [0, 6]` with an east wing `[10,
/// 13] x [0.5, 2.5]`, the house's east wall split at `(10, 0.25)`;
/// overhangs 0, 1.5, 0, 0.5, 1.5, 1.5, 0.5, 0.01, 0.5. By hand: the house
/// ridge `y = 3` from `x` 3 to 7 at 9; the wing's ridge `y = 1.5` at 7
/// from its front's hips at `x = 12` to the house's east plane `16 - x`
/// at `x = 9`, 3 long; valleys from `(10, 0.5, 6)` and `(10, 2.5, 6)` to
/// `(9, 1.5, 7)`, `√3` each. The kernel gave ridges of 7.25, the wing's
/// south wall waiting and never coming in.
///
/// Either roof is the walls' roof or it is refused by that name, in
/// every pose.
#[test]
fn a_roof_above_a_walls_own_plane_over_its_wall_line_is_refused() {
    let r3 = 3f64.sqrt();
    // The outline, its overhangs, the house ridge at 9, the low ridge,
    // its height, the valleys.
    type Bay = (&'static str, Vec<(f64, f64)>, Vec<f64>, f64, f64, f64, f64);
    let cases: [Bay; 2] = [
        (
            "bay 1/9/2905",
            vec![
                (0.0, 0.0),
                (8.0, 0.0),
                (8.0, 0.5),
                (9.0, 0.5),
                (9.0, 3.5),
                (8.0, 3.5),
                (8.0, 4.5),
                (8.0, 6.0),
                (0.0, 6.0),
            ],
            vec![0.5, 1.5, 1.5, 0.0, 1.5, 0.8, 0.0, 0.01, 0.0],
            2.0,
            1.0,
            7.5,
            3.0 * r3,
        ),
        (
            "wing 0/3/1466",
            vec![
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 0.25),
                (10.0, 0.5),
                (13.0, 0.5),
                (13.0, 2.5),
                (10.0, 2.5),
                (10.0, 6.0),
                (0.0, 6.0),
            ],
            vec![0.0, 1.5, 0.0, 0.5, 1.5, 1.5, 0.5, 0.01, 0.5],
            4.0,
            3.0,
            7.0,
            2.0 * r3,
        ),
    ];
    let above = "the roof is above a wall's own plane over its wall line";
    let mut r = Report::default();
    for (name, pts, over, house, low, z, valley) in &cases {
        let n = pts.len();
        let defs: Vec<_> = over.iter().map(|o| (eave(45.0, 6.0 - o), *o)).collect();
        let mirrored: Vec<(f64, f64)> = (0..n)
            .map(|i| (-pts[n - 1 - i].0, pts[n - 1 - i].1))
            .collect();
        let mdefs: Vec<_> = (0..n).map(|i| defs[(2 * n - 2 - i) % n].clone()).collect();
        let turned: Vec<(f64, f64)> = pts.iter().map(|p| (-p.1, p.0)).collect();
        for (hand, pts, defs) in [
            ("drawn", pts, &defs),
            ("mirrored", &mirrored, &mdefs),
            ("turned", &turned, &defs),
        ] {
            for start in 0..n {
                let mut c = Case::new(format!("{name} {hand} from wall {start}"));
                let mut ws = walls(pts, defs);
                ws.rotate_left(start);
                match roof(&ws) {
                    Ok(got) => {
                        c.len(&got, Ridge, house + low);
                        c.len(&got, Valley, *valley);
                        c.eq("ridge z", max_z(&got), 9.0);
                        let at = |z: f64| {
                            got.lines
                                .iter()
                                .filter(|l| l.kind == Ridge && (l.a[2] - z).abs() < 1e-6)
                                .map(|l| l.length())
                                .sum::<f64>()
                        };
                        c.eq("ridge at 9", at(9.0), *house);
                        c.eq("low ridge", at(*z), *low);
                    }
                    Err(tectora_roof::RoofError::NotCovered(s)) if s == above => {}
                    Err(e) => c.eq(&format!("{e:?}"), 1.0, 0.0),
                }
                r.add(c);
            }
        }
    }
    r.finish("a_roof_above_a_walls_own_plane_over_its_wall_line_is_refused");
}

/// Walls in one line with one profile carry one plane, labelled with the
/// first of them; which one is first depends on the wall drawn first.
/// Whether a roof is above a wall's own plane over its wall line must not
/// depend on that label (MODEL-017): plate 0/3/105, all 45°, every plane at
/// 6 on its wall line, the south walls `(0, 0)-(1, 0)` and `(4, 0)-(8, 0)`
/// in one plane. Built as the kernel puts it together, the west wall's
/// plane covers the south wall line beside the corner `(0, 0)`: at
/// `(0.02, 0)` it is at 6.02, where the south plane is at 6, so the roof
/// is refused there; it is refused in every pose, or built alike in every
/// pose.
#[test]
fn a_roof_above_a_walls_own_plane_is_found_whichever_wall_labels_the_plane() {
    let pts = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, -0.5),
        (4.0, -0.5),
        (4.0, 0.0),
        (8.0, 0.0),
        (8.0, 1.0),
        (10.0, 1.0),
        (10.0, 1.5),
        (8.0, 1.5),
        (8.0, 2.5),
        (8.0, 6.0),
        (6.0, 6.0),
        (0.0, 6.0),
    ];
    let over = [
        1.5, 1.5, 0.5, 0.0, 1.5, 0.01, 0.5, 0.0, 0.5, 0.0, 0.01, 0.3, 0.5, 0.0,
    ];
    let above = "the roof is above a wall's own plane over its wall line";
    let n = pts.len();
    let defs: Vec<_> = over.iter().map(|o| (eave(45.0, 6.0 - o), *o)).collect();
    let mirrored: Vec<(f64, f64)> = (0..n)
        .map(|i| (-pts[n - 1 - i].0, pts[n - 1 - i].1))
        .collect();
    let mdefs: Vec<_> = (0..n).map(|i| defs[(2 * n - 2 - i) % n].clone()).collect();
    let turned: Vec<(f64, f64)> = pts.iter().map(|p| (-p.1, p.0)).collect();
    let mut outcomes = Vec::new();
    for (hand, pts, defs) in [
        ("drawn", &pts[..], &defs),
        ("mirrored", &mirrored[..], &mdefs),
        ("turned", &turned[..], &defs),
    ] {
        for start in 0..n {
            let mut ws = walls(pts, defs);
            ws.rotate_left(start);
            let got = match roof(&ws) {
                Ok(got) => format!("built {:.6}", got.area()),
                Err(tectora_roof::RoofError::NotCovered(s)) if s == above => "above".to_string(),
                Err(e) => format!("{e:?}"),
            };
            outcomes.push((format!("{hand} from wall {start}"), got));
        }
    }
    let first = &outcomes[0].1;
    let odd: Vec<_> = outcomes.iter().filter(|(_, o)| o != first).collect();
    assert!(
        odd.is_empty() && (first == "above" || first.starts_with("built")),
        "drawn from wall 0: {first}; differing: {odd:?}"
    );
}
