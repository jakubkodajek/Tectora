//! MODEL-018: several buildings as one roof. Closed forms derived by hand,
//! the roof of one outline against the same shape given as two buildings,
//! and the definition itself evaluated point by point against the pieces
//! the join cuts.

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{Building, Joined, LineKind, Profile, Roof, Wall, join, roof};

fn joined(parts: &[(Vec<Wall>, Roof)]) -> Joined {
    let buildings: Vec<Building<'_>> = parts
        .iter()
        .map(|(walls, roof)| Building { walls, roof })
        .collect();
    join(&buildings).unwrap()
}

fn part(pts: &[(f64, f64)], defs: &[(Profile, f64)]) -> (Vec<Wall>, Roof) {
    let w = walls(pts, defs);
    let r = roof(&w).unwrap();
    (w, r)
}

fn close(what: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-6 * want.abs().max(1.0),
        "{what} = {got:.9}, want {want:.9}"
    );
}

/// Two hip roofs of 12 by 6 at 45 degrees from height 0, crossing at
/// right angles: `x` 0 to 12 by `y` 0 to 6, and `x` 3 to 9 by `y` -3 to 9.
///
/// Every plane is at 45 degrees, so the area is the plan of the two
/// together over the cosine: `72 + 72 - 36 = 108`. Each ridge (height 3)
/// lies above the other roof except in the one point where they cross: 6
/// each. The eight hips from the outer corners lie outside the other
/// building: `sqrt(27)` each. The roofs meet in four valleys from the inner
/// corners `(3, 0)`, `(9, 0)`, `(9, 6)`, `(3, 6)` up to `(6, 3, 3)`:
/// `sqrt(27)` each. Of every eave the middle 6 m lie inside the other
/// building: `4 * 3 + 2 * 6` per roof.
#[test]
fn two_hip_roofs_cross_in_four_valleys() {
    let defs = [(eave(45.0, 0.0), 0.0)];
    let a = part(&[(0.0, 0.0), (12.0, 0.0), (12.0, 6.0), (0.0, 6.0)], &defs);
    let b = part(&[(3.0, -3.0), (9.0, -3.0), (9.0, 9.0), (3.0, 9.0)], &defs);
    let j = joined(&[a, b]);
    close("area", j.area(), 108.0 * 2.0f64.sqrt());
    close("ridge", j.length(Ridge), 12.0);
    close("hip", j.length(Hip), 8.0 * 27.0f64.sqrt());
    close("valley", j.length(Valley), 4.0 * 27.0f64.sqrt());
    close("eave", j.length(Eave), 48.0);
    for kind in [WallValley, WallFront, WallRear, Gutter, Break, ShedTop] {
        close(&format!("{kind:?}"), j.length(kind), 0.0);
    }
}

/// A pyramid of 6 by 6 at 45 degrees from height 0 (`x`, `y` 0 to 6, top
/// at `(3, 3, 3)`) beside a building whose wall `x = 4` stands 10 m high.
///
/// The wall cuts the pyramid at `x = 4`, where it is `min(y, 6 - y, 2)`
/// high: the south and north planes run into the wall on a slope, `sqrt(8)`
/// each (`WS`); the east plane, falling towards the wall, ends on it level
/// over 2 m (`WH`). The pyramid keeps `6 * 4` of its plan, its west hips
/// whole (`sqrt(27)`), its east hips from the top down to `(4, 2, 2)` and
/// `(4, 4, 2)` (`sqrt(3)`), and `6 + 4 + 4` of eave. The tall building, 6
/// by 10 at 45 degrees, is untouched: plan 60, eaves 32, ridge 4, four
/// hips of `sqrt(27)`.
#[test]
fn a_roof_ends_on_the_wall_of_a_higher_building() {
    let low = part(
        &[(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)],
        &[(eave(45.0, 0.0), 0.0)],
    );
    let high = part(
        &[(4.0, -2.0), (10.0, -2.0), (10.0, 8.0), (4.0, 8.0)],
        &[(eave(45.0, 10.0), 0.0)],
    );
    for (name, j) in [
        ("low first", joined(&[low.clone(), high.clone()])),
        ("high first", joined(&[high, low])),
    ] {
        close(
            &format!("{name}: area"),
            j.area(),
            (24.0 + 60.0) * 2.0f64.sqrt(),
        );
        close(
            &format!("{name}: WS"),
            j.length(WallValley),
            2.0 * 8.0f64.sqrt(),
        );
        close(&format!("{name}: WH"), j.length(WallRear), 2.0);
        close(&format!("{name}: WV"), j.length(WallFront), 0.0);
        close(&format!("{name}: eave"), j.length(Eave), 14.0 + 32.0);
        close(&format!("{name}: ridge"), j.length(Ridge), 4.0);
        close(
            &format!("{name}: hip"),
            j.length(Hip),
            6.0 * 27.0f64.sqrt() + 2.0 * 3.0f64.sqrt(),
        );
        close(&format!("{name}: valley"), j.length(Valley), 0.0);
    }
}

/// Two buildings of one width on one wall line, their eaves on that line
/// from both sides: one gutter, no eave there. Hip roofs of 8 by 6 and 6 by
/// 6 at 45 degrees; nothing of either lies in the other, so the area is the
/// two plans over the cosine and every other line is whole.
#[test]
fn two_eaves_on_one_line_are_one_gutter() {
    let defs = [(eave(45.0, 0.0), 0.0)];
    let a = part(&[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)], &defs);
    let b = part(&[(8.0, 0.0), (14.0, 0.0), (14.0, 6.0), (8.0, 6.0)], &defs);
    let j = joined(&[a, b]);
    close("area", j.area(), (48.0 + 36.0) * 2.0f64.sqrt());
    close("gutter", j.length(Gutter), 6.0);
    close("eave", j.length(Eave), 28.0 + 24.0 - 12.0);
    close("ridge", j.length(Ridge), 2.0);
    close("hip", j.length(Hip), 8.0 * 27.0f64.sqrt());
    // At any pitch: the other roof is no wall above the eave because it
    // rises steeply from the same line (89 degrees: 1.7 cm in 0.1 mm).
    let steep = [(eave(89.0, 0.0), 0.0)];
    let a = part(&[(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)], &steep);
    let b = part(&[(8.0, 0.0), (14.0, 0.0), (14.0, 6.0), (8.0, 6.0)], &steep);
    let j = joined(&[a, b]);
    close("steep: gutter", j.length(Gutter), 6.0);
    close("steep: abutment", j.length(WallRear), 0.0);
    close("steep: eave", j.length(Eave), 28.0 + 24.0 - 12.0);
}

/// The same building twice is one building: where two roofs are one
/// surface it is counted once, and so is every line.
#[test]
fn a_building_given_twice_is_counted_once() {
    let pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)];
    let defs = [(eave(30.0, 3.0), 0.5), (gable(), 0.3)];
    let one = part(&pts, &defs);
    let j = joined(&[one.clone(), one.clone()]);
    close("area", j.area(), one.1.area());
    for kind in [Eave, Ridge, VergeLeft, VergeRight] {
        close(&format!("{kind:?}"), j.length(kind), one.1.length(kind));
    }
}

/// MODEL-018: a box in the house's own roof plane is counted with the box,
/// whose face lies within the house's, in either order. The house is
/// `[0, 10] x [0, 8]` with eaves south and north at 45 degrees from height
/// 0 and gable ends, no overhang: its south face is `[0, 10] x [0, 4]`.
/// The box is `[4, 6] x [0, 2]` with its south wall an eave at 45 degrees
/// from 0 and gables elsewhere: its one face is `[4, 6] x [0, 2]` in the
/// house's south plane. The box keeps `2 x 2` of plan, `4 sqrt 2`; the
/// house `10 x 8 - 4 = 76`, `76 sqrt 2`. No line runs between them: the
/// verges are the house's four, `4 x 4 sqrt 2`; the eaves its two of 10,
/// the box's lying on the house's; the ridge 10.
#[test]
fn a_box_in_the_house_plane_is_counted_with_the_box() {
    let house = part(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)],
        &[
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
        ],
    );
    let boxed = part(
        &[(4.0, 0.0), (6.0, 0.0), (6.0, 2.0), (4.0, 2.0)],
        &[
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
        ],
    );
    let r2 = 2.0f64.sqrt();
    for (name, parts, at_box) in [
        ("house first", [house.clone(), boxed.clone()], 1),
        ("box first", [boxed, house], 0),
    ] {
        let j = joined(&parts);
        let of = |k: usize| {
            j.pieces
                .iter()
                .filter(|p| p.part == k)
                .map(|p| p.area)
                .sum::<f64>()
        };
        close(&format!("{name}: box"), of(at_box), 4.0 * r2);
        close(&format!("{name}: house"), of(1 - at_box), 76.0 * r2);
        close(
            &format!("{name}: verges"),
            j.length(VergeLeft) + j.length(VergeRight),
            16.0 * r2,
        );
        close(&format!("{name}: eave"), j.length(Eave), 20.0);
        close(&format!("{name}: ridge"), j.length(Ridge), 10.0);
        for kind in [Valley, Hip, ShedTop, WallValley, WallFront, WallRear, Break] {
            close(&format!("{name}: {kind:?}"), j.length(kind), 0.0);
        }
    }
}

const KINDS: [LineKind; 13] = [
    Eave,
    Ridge,
    Hip,
    Valley,
    VergeLeft,
    VergeRight,
    VergeOblique,
    WallValley,
    Break,
    ShedTop,
    Gutter,
    WallFront,
    WallRear,
];

/// A T given as one outline and as two buildings is one roof: a main
/// building of 12 by 6 and a wing 4 wide that runs through it far enough
/// for its own far end to lie under the main roof.
#[test]
fn a_wing_given_as_a_second_building_is_the_roof_of_the_whole_outline() {
    for (pitch, e, ov) in [(45.0, 0.0, 0.0), (30.0, 3.0, 0.0), (38.0, 2.5, 0.4)] {
        let defs = [(eave(pitch, e), ov)];
        let whole = part(
            &[
                (0.0, 0.0),
                (4.0, 0.0),
                (4.0, -4.0),
                (8.0, -4.0),
                (8.0, 0.0),
                (12.0, 0.0),
                (12.0, 6.0),
                (0.0, 6.0),
            ],
            &defs,
        );
        let main = part(&[(0.0, 0.0), (12.0, 0.0), (12.0, 6.0), (0.0, 6.0)], &defs);
        let wing = part(&[(4.0, -4.0), (8.0, -4.0), (8.0, 5.0), (4.0, 5.0)], &defs);
        let j = joined(&[main, wing]);
        close(&format!("{pitch}: area"), j.area(), whole.1.area());
        for kind in KINDS {
            close(
                &format!("{pitch}/{ov}: {kind:?}"),
                j.length(kind),
                whole.1.length(kind),
            );
        }
    }
}

// ------------------------------------------------ the definition, pointwise

/// The area and the length of every kind of line.
fn totals(j: &Joined) -> Vec<(String, f64)> {
    let mut all = vec![("area".to_string(), j.area())];
    all.extend(KINDS.iter().map(|k| (format!("{k:?}"), j.length(*k))));
    all
}

fn same_totals(what: &str, got: &Joined, want: &[(String, f64)]) {
    for ((name, g), (_, w)) in totals(got).iter().zip(want) {
        close(&format!("{what}: {name}"), *g, *w);
    }
}

/// A house of 12 by 6 with eaves on its long sides (45 degrees, overhang
/// 0.5) and gables without overhang on its short ones, cut at `x = 6` into
/// two houses with the same roof definition. Both planes run on over the
/// cut in one plane, so the cut is no line: the two houses are the roof of
/// the whole house.
#[test]
fn a_house_cut_in_two_is_the_roof_of_the_whole_house() {
    let defs = [
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.0),
        (eave(45.0, 3.0), 0.5),
        (gable(), 0.0),
    ];
    let whole = part(&[(0.0, 0.0), (12.0, 0.0), (12.0, 6.0), (0.0, 6.0)], &defs);
    let want = totals(&joined(std::slice::from_ref(&whole)));
    let a = part(&[(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)], &defs);
    let b = part(&[(6.0, 0.0), (12.0, 0.0), (12.0, 6.0), (6.0, 6.0)], &defs);
    same_totals("cut in two", &joined(&[a.clone(), b.clone()]), &want);
    same_totals("cut in two, other order", &joined(&[b, a]), &want);
}

/// A T-shaped building whose gable walls stand above the roof of its bar
/// (wall valleys on the steps), given twice: every line of the second lies
/// on the surface of the first, none inside it.
#[test]
fn a_building_with_walls_above_its_roof_given_twice_is_counted_once() {
    let e = |pitch: f64, h: f64, ov: f64| (eave(pitch, h), ov);
    let t = part(
        &[
            (0.0, -2.0),
            (9.0, -2.0),
            (9.0, 1.0),
            (5.5, 1.0),
            (5.5, 6.0),
            (3.5, 6.0),
            (3.5, 1.0),
            (0.0, 1.0),
        ],
        &[
            e(20.0, 5.0, 0.0),
            e(30.0, 5.0, 0.3),
            e(20.0, 5.0, 0.0),
            (gable(), 0.0),
            e(38.0, 5.0, 0.6),
            e(60.0, 3.5, 0.6),
            (gable(), 0.0),
            e(20.0, 3.5, 0.0),
        ],
    );
    let want = totals(&joined(std::slice::from_ref(&t)));
    assert!(want.iter().any(|(k, v)| k == "WallValley" && *v > 1.0));
    same_totals("twice", &joined(&[t.clone(), t]), &want);
}

/// MODEL-018: the buildings may be given in any order. Two pairs that hold
/// what the order used to decide: one surface that two buildings share
/// where one of them has a second roof above it, and a higher inner eave
/// of one building on the eave line of the other.
#[test]
fn the_order_of_the_buildings_does_not_change_the_roof() {
    let e = |pitch: f64, h: f64, ov: f64| (eave(pitch, h), ov);
    let g = |ov: f64| (gable(), ov);
    let d = [
        e(45.0, 3.0, 0.0),
        e(60.0, 3.0, 0.6),
        e(30.0, 3.0, 0.3),
        e(60.0, 2.0, 0.0),
        e(60.0, 3.0, 0.3),
        e(60.0, 3.0, 0.6),
    ];
    let nest = [
        part(
            &[
                (0.0, -2.0),
                (6.0, -2.0),
                (6.0, 0.0),
                (3.0, 0.0),
                (3.0, 6.0),
                (0.0, 6.0),
            ],
            &d,
        ),
        part(
            &[
                (1.5, -1.0 / 3.0),
                (4.5, -1.0 / 3.0),
                (4.5, 2.0 / 3.0),
                (3.0, 2.0 / 3.0),
                (3.0, 11.0 / 3.0),
                (1.5, 11.0 / 3.0),
            ],
            &d,
        ),
    ];
    let pair = [
        part(
            &[
                (-1.0, 5.0),
                (8.0, 5.0),
                (8.0, 8.0),
                (2.0, 8.0),
                (2.0, 10.0),
                (-1.0, 10.0),
            ],
            &[
                e(20.0, 3.0, 0.0),
                e(30.0, 3.0, 0.6),
                e(45.0, 2.0, 0.0),
                e(30.0, 3.0, 0.0),
                e(30.0, 3.0, 0.0),
                g(0.3),
            ],
        ),
        part(
            &[
                (2.0, 3.0),
                (10.0, 3.0),
                (10.0, 6.0),
                (5.0, 6.0),
                (5.0, 11.0),
                (2.0, 11.0),
            ],
            &[
                e(38.0, 5.0, 0.3),
                e(38.0, 3.0, 0.0),
                e(20.0, 3.0, 0.3),
                g(0.0),
                g(0.0),
                e(30.0, 3.0, 0.0),
            ],
        ),
    ];
    for (name, [a, b]) in [("shared surface", nest), ("inner eave", pair)] {
        let want = totals(&joined(&[a.clone(), b.clone()]));
        same_totals(name, &joined(&[b, a]), &want);
    }
}

fn inside(poly: &[(f64, f64)], x: f64, y: f64) -> bool {
    let n = poly.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.1 > y) != (b.1 > y) && a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) > x {
            c = !c;
        }
    }
    c
}

/// How far `(x, y)` is from the nearest side of `poly`.
fn clear_of(poly: &[(f64, f64)], x: f64, y: f64) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((x - a.0) * dx + (y - a.1) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
        })
        .fold(f64::MAX, f64::min)
}

/// The height of the plane through `poly` over `(x, y)`.
fn height(poly: &[[f64; 3]], x: f64, y: f64) -> f64 {
    let (a, mut best) = (poly[0], None);
    for i in 1..poly.len() - 1 {
        let (b, c) = (poly[i], poly[i + 1]);
        let (u, v) = (
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
        );
        let det = u[0] * v[1] - u[1] * v[0];
        if best.is_none_or(|(d, _): (f64, f64)| det.abs() > d) {
            let (px, py) = (x - a[0], y - a[1]);
            let (s, t) = ((px * v[1] - py * v[0]) / det, (u[0] * py - u[1] * px) / det);
            best = Some((det.abs(), a[2] + s * u[2] + t * v[2]));
        }
    }
    best.map_or(f64::NAN, |(_, z)| z)
}

fn plan(poly: &[[f64; 3]]) -> Vec<(f64, f64)> {
    poly.iter().map(|p| (p[0], p[1])).collect()
}

fn rectangle(rng: &mut Rng) -> Vec<(f64, f64)> {
    let (x, y) = ((rng.next() % 9) as f64 - 2.0, (rng.next() % 9) as f64 - 2.0);
    let (w, d) = (
        rng.pick(&[3.0, 4.0, 6.0, 9.0]),
        rng.pick(&[3.0, 5.0, 6.0, 8.0]),
    );
    vec![(x, y), (x + w, y), (x + w, y + d), (x, y + d)]
}

fn definition(rng: &mut Rng) -> (Profile, f64) {
    let ov = rng.pick(&[0.0, 0.0, 0.3, 0.6]);
    if rng.next().is_multiple_of(4) {
        return (gable(), ov);
    }
    (
        eave(
            rng.pick(&[20.0, 30.0, 38.0, 45.0, 60.0]),
            rng.pick(&[2.0, 3.0, 3.0, 3.5, 5.0]),
        ),
        ov,
    )
}

/// Whether two overhangs cross each other: over the plan the two faces
/// have in common outside both buildings' walls, each is the higher one
/// somewhere. Judged on a fine grid; `None` where the grid cannot say.
fn cross(
    f: &[[f64; 3]],
    f_walls: &[(f64, f64)],
    g: &[[f64; 3]],
    g_walls: &[(f64, f64)],
) -> Option<bool> {
    let (pf, pg) = (plan(f), plan(g));
    let span = |p: &[(f64, f64)], k: usize| {
        p.iter().fold((f64::MAX, f64::MIN), |m, q| {
            let v = if k == 0 { q.0 } else { q.1 };
            (m.0.min(v), m.1.max(v))
        })
    };
    let (x0, x1) = (
        span(&pf, 0).0.max(span(&pg, 0).0),
        span(&pf, 0).1.min(span(&pg, 0).1),
    );
    let (y0, y1) = (
        span(&pf, 1).0.max(span(&pg, 1).0),
        span(&pf, 1).1.min(span(&pg, 1).1),
    );
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    let n = 48;
    for i in 0..n {
        for k in 0..n {
            let x = x0 + (x1 - x0) * (i as f64 + 0.5) / n as f64;
            let y = y0 + (y1 - y0) * (k as f64 + 0.5) / n as f64;
            if inside(&pf, x, y)
                && inside(&pg, x, y)
                && !inside(f_walls, x, y)
                && !inside(g_walls, x, y)
            {
                let d = height(g, x, y) - height(f, x, y);
                lo = lo.min(d);
                hi = hi.max(d);
            }
        }
    }
    if lo < -1e-3 && hi > 1e-3 {
        Some(true)
    } else if lo > 1e-2 || hi < -1e-2 {
        Some(false)
    } else {
        None
    }
}

/// Whether the plan outline `inner` lies within `outer`: every corner of
/// it and every point of a grid over it that lies in it is in `outer` or
/// on its outline. `None` where a corner lies outside by less than 1e-4,
/// too close to say.
fn lies_within(inner: &[(f64, f64)], outer: &[(f64, f64)]) -> Option<bool> {
    let mut all = true;
    for &(x, y) in inner {
        let d = clear_of(outer, x, y);
        if d <= 1e-7 || inside(outer, x, y) {
            continue;
        }
        if d < 1e-4 {
            return None;
        }
        all = false;
    }
    if !all {
        return Some(false);
    }
    let (x0, x1) = inner
        .iter()
        .fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.0), m.1.max(q.0)));
    let (y0, y1) = inner
        .iter()
        .fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.1), m.1.max(q.1)));
    let n = 24;
    for i in 0..n {
        for k in 0..n {
            let x = x0 + (x1 - x0) * (i as f64 + 0.5) / n as f64;
            let y = y0 + (y1 - y0) * (k as f64 + 0.5) / n as f64;
            if inside(inner, x, y) && !inside(outer, x, y) && clear_of(outer, x, y) > 1e-7 {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// MODEL-018 as it is written, at one point: the face `f` of building `a`
/// stays at `(x, y)` unless the point lies inside the walls of another
/// building whose roof is higher there, or on an overhang under another
/// roof's overhang that crosses it from an eave at the same height,
/// or the two are one surface and the other building's face counts it:
/// the one whose face lies within the other's, and where neither (or
/// each) does, the one that comes first. `None` where the point is too
/// close to a line or to a tie to say: within 1e-7 m, the tolerance the
/// join's pieces are asked with, so no band of points between the two
/// goes unchecked.
fn stays(parts: &[(Vec<Wall>, Roof)], a: usize, f: usize, x: f64, y: f64) -> Option<bool> {
    const NEAR: f64 = 1e-7;
    let face = &parts[a].1.faces[f];
    let z = height(&face.polygon, x, y);
    let eave_of =
        |walls: &[Wall], wall: usize| walls[wall].profile.first_knot().unwrap_or(f64::MIN);
    let own: Vec<(f64, f64)> = parts[a].0.iter().map(|w| (w.a.x, w.a.y)).collect();
    if clear_of(&own, x, y) < NEAR {
        return None;
    }
    let on_overhang = !inside(&own, x, y);
    let eave = eave_of(&parts[a].0, face.wall);
    let mut stays = true;
    for (b, (walls, roof)) in parts.iter().enumerate() {
        if b == a {
            continue;
        }
        let outline: Vec<(f64, f64)> = walls.iter().map(|w| (w.a.x, w.a.y)).collect();
        if clear_of(&outline, x, y) < NEAR {
            return None;
        }
        let in_walls = inside(&outline, x, y);
        for g in &roof.faces {
            let p = plan(&g.polygon);
            if clear_of(&p, x, y) < NEAR {
                return None;
            }
            if !inside(&p, x, y) {
                continue;
            }
            let h = height(&g.polygon, x, y);
            if (h - z).abs() < NEAR {
                // One surface there, or too close to where they cross.
                let again = height(&g.polygon, x + 0.37, y + 0.11)
                    - height(&face.polygon, x + 0.37, y + 0.11);
                if again.abs() > 1e-9 {
                    return None;
                }
                // Counted with the building whose face lies within the
                // other's; where neither does, with the first.
                let fp = plan(&face.polygon);
                let (Some(mine_within), Some(other_within)) =
                    (lies_within(&fp, &p), lies_within(&p, &fp))
                else {
                    return None;
                };
                let other_counts = if mine_within != other_within {
                    other_within
                } else {
                    b < a
                };
                if other_counts {
                    stays = false;
                }
            } else if in_walls && h > z {
                stays = false;
            } else if !in_walls && on_overhang && h > z {
                let other = eave_of(walls, g.wall);
                if (eave - other).abs() < NEAR && eave != other {
                    return None;
                }
                if eave == other {
                    match cross(&face.polygon, &own, &g.polygon, &outline) {
                        Some(true) => stays = false,
                        Some(false) => {}
                        None => return None,
                    }
                }
            }
        }
    }
    Some(stays)
}

/// The pieces the join cuts are exactly the points the definition keeps:
/// on random pairs and triples of buildings, at the points of a grid and
/// at points a micrometre to a millimetre beside every line of the other
/// buildings.
#[test]
fn the_pieces_are_the_points_the_definition_keeps() {
    let mut rng = Rng(0x0018_10C5);
    let (mut joins, mut points, mut kept, mut cut) = (0, 0usize, 0usize, 0usize);
    let mut failures = Vec::new();
    for case in 0..400 {
        let count = 2 + (rng.next() % 2) as usize;
        let mut parts = Vec::new();
        for _ in 0..count {
            let pts = rectangle(&mut rng);
            let defs: Vec<_> = (0..4).map(|_| definition(&mut rng)).collect();
            let w = walls(&pts, &defs);
            if let Ok(r) = roof(&w) {
                parts.push((w, r));
            }
        }
        if parts.len() < 2 {
            continue;
        }
        let j = joined(&parts);
        joins += 1;
        // The same roof whatever the order the buildings come in, but for
        // the surfaces they share.
        let mut turned = parts.clone();
        turned.reverse();
        let t = joined(&turned);
        if (t.area() - j.area()).abs() > 1e-6 * j.area().max(1.0) {
            failures.push(format!(
                "case {case}: area {} turned {}",
                j.area(),
                t.area()
            ));
        }
        for (a, (_, r)) in parts.iter().enumerate() {
            for (f, face) in r.faces.iter().enumerate() {
                let p = plan(&face.polygon);
                let (x0, x1) = p
                    .iter()
                    .fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.0), m.1.max(q.0)));
                let (y0, y1) = p
                    .iter()
                    .fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.1), m.1.max(q.1)));
                let n = 14;
                let mut samples = Vec::new();
                for i in 0..n {
                    for k in 0..n {
                        let x = x0 + (x1 - x0) * (i as f64 + 0.414_213_5) / n as f64;
                        let y = y0 + (y1 - y0) * (k as f64 + 0.732_050_8) / n as f64;
                        samples.push((x, y));
                    }
                }
                // Beside every line of the other buildings, where what the
                // definition keeps changes: on both sides, a micrometre to
                // a millimetre off.
                for (b, (walls, roof)) in parts.iter().enumerate() {
                    if b == a {
                        continue;
                    }
                    let outline: Vec<(f64, f64)> = walls.iter().map(|w| (w.a.x, w.a.y)).collect();
                    let rings = roof
                        .faces
                        .iter()
                        .map(|g| plan(&g.polygon))
                        .chain(std::iter::once(outline));
                    for ring in rings {
                        for e in 0..ring.len() {
                            let (p0, p1) = (ring[e], ring[(e + 1) % ring.len()]);
                            let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
                            let len = dx.hypot(dy);
                            if len < 1e-3 {
                                continue;
                            }
                            let (nx, ny) = (-dy / len, dx / len);
                            for t in [0.293, 0.5, 0.707] {
                                for d in [1e-6, 1e-5, 1e-4, 1e-3, -1e-6, -1e-5, -1e-4, -1e-3] {
                                    samples.push((p0.0 + dx * t + nx * d, p0.1 + dy * t + ny * d));
                                }
                            }
                        }
                    }
                }
                for (x, y) in samples {
                    if !inside(&p, x, y) || clear_of(&p, x, y) < 1e-7 {
                        continue;
                    }
                    let Some(want) = stays(&parts, a, f, x, y) else {
                        continue;
                    };
                    let got = j
                        .pieces
                        .iter()
                        .filter(|q| q.part == a && q.face == f)
                        .any(|q| {
                            let pp = plan(&q.polygon);
                            inside(&pp, x, y) || clear_of(&pp, x, y) < 1e-7
                        });
                    points += 1;
                    if want {
                        kept += 1;
                    } else {
                        cut += 1;
                    }
                    if got != want && failures.len() < 12 {
                        failures.push(format!(
                                "case {case}: building {a} face {f} at ({x:.4}, {y:.4}): the join {} it, the definition {}",
                                if got { "keeps" } else { "cuts" },
                                if want { "keeps" } else { "cuts" },
                            ));
                    }
                }
            }
        }
    }
    println!("{joins} joins, {points} points: {kept} kept, {cut} cut away");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        joins >= 300 && cut >= 5_000 && kept >= 50_000 && points >= 500_000,
        "too little was tried"
    );
}

/// MODEL-018: the buildings may be given in any order. Random sets of two
/// or three rectangles with mixed eaves, gables and overhangs give the
/// same area and the same length of every kind of line in the order given
/// and turned round.
#[test]
fn random_buildings_give_the_same_roof_in_any_order() {
    let mut rng = Rng(0x0018_0DE5);
    let (mut joins, mut failures) = (0, Vec::new());
    for case in 0..600 {
        let count = 2 + (rng.next() % 2) as usize;
        let mut parts = Vec::new();
        for _ in 0..count {
            let pts = rectangle(&mut rng);
            let defs: Vec<_> = (0..4).map(|_| definition(&mut rng)).collect();
            let w = walls(&pts, &defs);
            if let Ok(r) = roof(&w) {
                parts.push((w, r));
            }
        }
        if parts.len() < 2 {
            continue;
        }
        joins += 1;
        let want = totals(&joined(&parts));
        parts.reverse();
        for ((name, g), (_, w)) in totals(&joined(&parts)).iter().zip(&want) {
            if (g - w).abs() > 1e-6 * w.abs().max(1.0) {
                failures.push(format!("case {case}: {name} {w:.6} turned {g:.6}"));
            }
        }
    }
    assert!(joins > 400, "only {joins} joins");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A building far from a line leaves the line alone (MODEL-018). `A` is
/// `[-4, 5] x [1, 6]`: gables south (overhang 0.8) and east, an eave at 3
/// north (38°, overhang 0.8), an eave at 5 west (60°, overhang 0.3). Its
/// west eave lies on `x = -4.3` at height 5, from the verge of the south
/// gable, `y = 0.2`, to where the north plane, which starts on `y = 6.8`
/// at 3 and rises by `tan 38°`, is as high: `y = 6.8 - 2 / tan 38°`. `B`
/// is `[3.5, 12.5] x [-0.5, 5.5]`, 7 m east of that eave, with eaves at 2
/// and 3: nothing of it reaches the line, so the eave has that length in
/// the joined roof too.
#[test]
fn a_building_far_from_an_eave_leaves_its_length() {
    let a = part(
        &[(-4.0, 1.0), (5.0, 1.0), (5.0, 6.0), (-4.0, 6.0)],
        &[
            (gable(), 0.8),
            (gable(), 0.0),
            (eave(38.0, 3.0), 0.8),
            (eave(60.0, 5.0), 0.3),
        ],
    );
    let b = part(
        &[(3.5, -0.5), (12.5, -0.5), (12.5, 5.5), (3.5, 5.5)],
        &[
            (eave(38.0, 2.0), 0.8),
            (eave(38.0, 3.0), 0.3),
            (gable(), 0.3),
            (eave(38.0, 2.0), 0.5),
        ],
    );
    let want = 6.8 - 2.0 / 38f64.to_radians().tan() - 0.2;
    for (name, j, first) in [
        ("A first", joined(&[a.clone(), b.clone()]), 0),
        ("B first", joined(&[b, a]), 1),
    ] {
        let west: f64 = j
            .lines
            .iter()
            .filter(|l| l.part == first && l.line.kind == Eave)
            .filter(|l| (l.line.a[0] + 4.3).abs() < 1e-9 && (l.line.b[0] + 4.3).abs() < 1e-9)
            .map(|l| l.line.length())
            .sum();
        close(&format!("{name}: west eave"), west, want);
    }
}

/// A gable roof of 10 by 6 (`x` 0 to 10, `y` 4 to 10) at 45 degrees from
/// height 3, its south eave on an overhang of 1 m: the eave lies on
/// `y = 3` at height 3. South of it stands a gable roof of 6 by 6 (`x` 2 to
/// 8, `y` -2 to 4) at 45 degrees whose north plane, falling north from its
/// ridge on `y = 1`, is `gap` under that eave on `y = 3` and runs on under
/// the overhang to the wall `y = 4`.
///
/// Drawn 3 mm under it, the eave lies on the lower roof (`MODEL-018`): the
/// two planes rise away from the line, so its 6 m over the lower building
/// are a gutter and no eave; 2 m on each side of it stay eave. 6 mm under
/// it the eave is an eave over all its 10 m. And over a shed roof that
/// rises north as it does (20 degrees, 3 mm under it on `y = 3`) it stays
/// an eave too: that roof goes on down from it. The lower roof's own north
/// eave, on the upper building's wall and under its roof, is a rear
/// abutment in every one of them.
#[test]
fn an_eave_lying_on_another_roof_that_rises_away_from_it_is_a_gutter() {
    let high = || {
        part(
            &[(0.0, 4.0), (10.0, 4.0), (10.0, 10.0), (0.0, 10.0)],
            &[
                (eave(45.0, 3.0), 1.0),
                (gable(), 0.0),
                (eave(45.0, 3.0), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let south = [(2.0, -2.0), (8.0, -2.0), (8.0, 4.0), (2.0, 4.0)];
    let low = |gap: f64| {
        // Its north plane is `h + (4 - y)` high: `3 - gap` on `y = 3`.
        let h = 2.0 - gap;
        part(&south, &[(eave(45.0, h), 0.0), (gable(), 0.0)])
    };
    let j = joined(&[high(), low(0.003)]);
    close("gutter", j.length(Gutter), 6.0);
    let apart = joined(&[high(), low(0.006)]);
    close("gutter apart", apart.length(Gutter), 0.0);
    close("eave", apart.length(Eave) - j.length(Eave), 6.0);
    // The lower building turned by 5 degrees about `(2.01, 3)`, 1 cm
    // inside its west wall: its plane is 3 mm under the eave there and
    // rises along it at a grade of `sin 5` = 0.087, so the eave passes
    // into the roof 3.4 cm on. Between the wall and that point it is
    // within 5 mm of the roof, but it crosses the roof and does not lie
    // on it: no gutter.
    let (c, s) = (5.0f64.to_radians().cos(), 5.0f64.to_radians().sin());
    let turned: Vec<(f64, f64)> = south
        .iter()
        .map(|&(x, y)| {
            (
                2.01 + c * (x - 2.01) - s * (y - 3.0),
                3.0 + s * (x - 2.01) + c * (y - 3.0),
            )
        })
        .collect();
    let across = joined(&[
        high(),
        part(&turned, &[(eave(45.0, 1.997), 0.0), (gable(), 0.0)]),
    ]);
    close("gutter across", across.length(Gutter), 0.0);
    // A shed that rises north from its south wall: `2.997` on `y = 3`.
    let shed = part(
        &south,
        &[
            (eave(20.0, 2.997 - 5.0 * tan(20.0)), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
        ],
    );
    let under = joined(&[high(), shed]);
    close("gutter over a shed", under.length(Gutter), 0.0);
    // The upper building's 20 m and the shed's south eave of 6.
    close("eave over a shed", under.length(Eave), 20.0 + 6.0);
    // The lower gable roof's north plane runs on under the overhang to the
    // wall `y = 4`, which stands above it: its 6 m there are a rear
    // abutment and no eave. Eaves: 20 m and its south eave of 6.
    close("abutment under the overhang", apart.length(WallRear), 6.0);
    close("eave apart", apart.length(Eave), 20.0 + 6.0);
}

/// An eave 3 mm above the ridge of another building is an eave: that roof
/// goes on down beyond it (MODEL-018), whichever wall the other building
/// is listed from.
///
/// The upper building: walls `x` 0 to 10 by `y` 1 to 7, eaves at 45
/// degrees from 3.003, the south one with an overhang of 1 (eave on
/// `y = 0`), gables east and west. The lower one: `x` 2 to 8 by `y` -3 to
/// 3, eaves south and north at 45 degrees from 0, ridge on `y = 0` at 3.
/// Eaves: 10 + 10 of the upper building, 6 of the lower one's south wall;
/// its north eave lies within the upper building's walls.
#[test]
fn an_eave_just_above_another_ridge_stays_an_eave_in_any_wall_order() {
    let high = || {
        part(
            &[(0.0, 1.0), (10.0, 1.0), (10.0, 7.0), (0.0, 7.0)],
            &[
                (eave(45.0, 3.003), 1.0),
                (gable(), 0.0),
                (eave(45.0, 3.003), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let defs = [(eave(45.0, 0.0), 0.0), (gable(), 0.0)];
    let from_south = part(&[(2.0, -3.0), (8.0, -3.0), (8.0, 3.0), (2.0, 3.0)], &defs);
    let from_north = part(&[(8.0, 3.0), (2.0, 3.0), (2.0, -3.0), (8.0, -3.0)], &defs);
    for (what, low) in [("from south", from_south), ("from north", from_north)] {
        let j = joined(&[high(), low]);
        close(&format!("{what}: gutter"), j.length(Gutter), 0.0);
        close(&format!("{what}: eave"), j.length(Eave), 26.0);
    }
}

/// MODEL-018: faces of two buildings no more than `DRAWN_EPS` apart are
/// one surface. On the gable house of 10 by 6 (eaves at 45 degrees from
/// height 3, south plane `z = 3 + y`) stands a second building, `x` 3 to
/// 7 by `y` 1 to 2.5, with an eave on its south wall at 45 degrees and
/// gables on the others: the south plane given again. Typed 2 mm too
/// high it lies 1.4 mm above that plane, a step nobody builds: the roof
/// is the house's, area `60 * sqrt(2)`, eaves 20, ridge 10, verges
/// `12 * sqrt(2)`, and no line of the second building is left. From 1 cm
/// too high it is a roof of its own above the house's.
#[test]
fn a_plane_given_again_millimetres_above_another_buildings_is_that_plane() {
    let house = || {
        part(
            &rect(10.0, 6.0),
            &[
                (eave(45.0, 3.0), 0.0),
                (gable(), 0.0),
                (eave(45.0, 3.0), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let again = |up: f64| {
        part(
            &[(3.0, 1.0), (7.0, 1.0), (7.0, 2.5), (3.0, 2.5)],
            &[
                (eave(45.0, 4.0 + up), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let r2 = 2f64.sqrt();
    for up in [0.0, 2e-3, -2e-3] {
        for j in [joined(&[house(), again(up)]), joined(&[again(up), house()])] {
            close("area", j.area(), 60.0 * r2);
            close("eave", j.length(Eave), 20.0);
            close("ridge", j.length(Ridge), 10.0);
            close(
                "verges",
                j.length(VergeLeft) + j.length(VergeRight),
                12.0 * r2,
            );
            for kind in [
                ShedTop, WallValley, WallFront, WallRear, Gutter, Valley, Hip,
            ] {
                close(&format!("{kind:?}"), j.length(kind), 0.0);
            }
        }
    }
    let j = joined(&[house(), again(1e-2)]);
    close("shed top", j.length(ShedTop), 4.0);
}

/// MODEL-018: a face is one surface with an earlier building's only where
/// that building's face is counted, so no plan is left without a roof. On
/// the gable house of 10 by 6 (south plane `z = 3 + y`) stand two
/// buildings that give the south plane again: one 6 mm too high, `x` 3 to
/// 7 by `y` 1 to 2.5, and one 12 mm too high, `x` 2 to 8 by `y` 0.5 to 2.
/// Square to the planes that is 4.2 mm and 8.5 mm: each is one surface
/// with the next, the house's and the highest are not. Whichever of them
/// is counted where, all are at one pitch over the house's plan: the area
/// is `60 * sqrt(2)` and the ridge 10, in any order of the buildings.
#[test]
fn planes_given_again_step_by_step_leave_no_plan_without_a_roof() {
    let house = || {
        part(
            &rect(10.0, 6.0),
            &[
                (eave(45.0, 3.0), 0.0),
                (gable(), 0.0),
                (eave(45.0, 3.0), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let again = |x: (f64, f64), y: (f64, f64), up: f64| {
        part(
            &[(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)],
            &[
                (eave(45.0, 3.0 + y.0 + up), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let make = |k: usize| match k {
        0 => house(),
        1 => again((3.0, 7.0), (1.0, 2.5), 6e-3),
        _ => again((2.0, 8.0), (0.5, 2.0), 12e-3),
    };
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let j = joined(&order.map(make));
        close(&format!("{order:?}: area"), j.area(), 60.0 * 2f64.sqrt());
        close(&format!("{order:?}: ridge"), j.length(Ridge), 10.0);
    }
}

/// MODEL-018: faces of two buildings that are one plane as drawn and lie
/// side by side no more than `DRAWN_EPS` apart are one surface: the edge
/// between them is no line. Two sheds, 4 and `3 - g` wide and 3 deep, stand
/// `g` apart with their eaves at 30 degrees on one line (`z = 3 + y·tan
/// 30°`, the second typed `up` higher). Up to 5 mm apart the roof is one
/// shed: its two outer verges of `3 / cos 30°`, eaves and tops as long as
/// the buildings, `7 - g` each, the area `3·(7 - g) / cos 30°`. A
/// centimetre apart they are two roofs with four verges.
#[test]
fn faces_of_one_plane_side_by_side_millimetres_apart_have_no_line_between_them() {
    let shed = |x0: f64, x1: f64, up: f64| {
        part(
            &[(x0, 0.0), (x1, 0.0), (x1, 3.0), (x0, 3.0)],
            &[
                (eave(30.0, 3.0 + up), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let c = cos(30.0);
    for (g, up, verges) in [
        (0.0, 0.0, 2.0),
        (3e-3, 0.0, 2.0),
        (3e-3, 2e-3, 2.0),
        (4e-3, -2e-3, 2.0),
        (1e-2, 0.0, 4.0),
    ] {
        let (a, b) = (|| shed(0.0, 4.0, 0.0), || shed(4.0 + g, 7.0, up));
        for (what, j) in [("ab", joined(&[a(), b()])), ("ba", joined(&[b(), a()]))] {
            let what = format!("{what} g={g} up={up}");
            close(&format!("{what}: area"), j.area(), 3.0 * (7.0 - g) / c);
            close(&format!("{what}: eave"), j.length(Eave), 7.0 - g);
            close(&format!("{what}: top"), j.length(ShedTop), 7.0 - g);
            close(
                &format!("{what}: verges"),
                j.length(VergeLeft) + j.length(VergeRight) + j.length(VergeOblique),
                verges * 3.0 / c,
            );
            for k in KINDS {
                if !matches!(k, Eave | ShedTop | VergeLeft | VergeRight) {
                    close(&format!("{what}: {k:?}"), j.length(k), 0.0);
                }
            }
        }
    }
}

/// MODEL-018, where the gap between two faces of one plane widens along
/// their edges (found by the review of 2026-12-15): the edges are no line
/// as far as the faces are no more than `DRAWN_EPS` apart, measured square
/// to the edge asked, and lines beyond. Shed `A` is 4 by 3; shed `B` starts
/// 0.1 mm beside it at the eave and `t` beside it at the top, its west
/// wall askew. With `w = t - 0.0001` the gap at `y` is `0.0001 + w·y/3`.
/// `A`'s verge on `x = 4` is left above `ya = 3·(0.005 - 0.0001)/w`. `B`'s
/// edge, `len = √(w² + 9)` long in plan, has `A` within 5 mm square to it
/// up to `yb = 3·(0.005·3/len - 0.0001)/w` and is left above; in space it
/// is `√(w² + 12)` long over its 3 m of `y`.
#[test]
fn faces_of_one_plane_whose_gap_widens_have_a_line_only_where_they_are_apart() {
    let shed = |pts: &[(f64, f64)]| {
        part(
            pts,
            &[
                (eave(30.0, 3.0), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
                (gable(), 0.0),
            ],
        )
    };
    let c = cos(30.0);
    for t in [9.9e-3, 12e-3, 6e-3] {
        let a = || shed(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]);
        let b = || shed(&[(4.0001, 0.0), (7.0, 0.0), (7.0, 3.0), (4.0 + t, 3.0)]);
        let w = t - 0.0001;
        let len = (w * w + 9.0).sqrt();
        let ya = 3.0 * (0.005 - 0.0001) / w;
        let yb = 3.0 * (0.005 * 3.0 / len - 0.0001) / w;
        let inner = (3.0 - ya) / c + (w * w + 12.0).sqrt() * (3.0 - yb) / 3.0;
        for (what, j) in [("ab", joined(&[a(), b()])), ("ba", joined(&[b(), a()]))] {
            let what = format!("{what} t={t}");
            close(
                &format!("{what}: verges"),
                j.length(VergeLeft) + j.length(VergeRight) + j.length(VergeOblique),
                6.0 / c + inner,
            );
            close(&format!("{what}: eave"), j.length(Eave), 4.0 + 2.9999);
            close(&format!("{what}: top"), j.length(ShedTop), 7.0 - t);
            close(
                &format!("{what}: area"),
                j.area(),
                (12.0 + 1.5 * (2.9999 + 3.0 - t)) / c,
            );
        }
    }
}

/// An eave on the wall of another building that rises above it is no eave:
/// the plane ends level at its bottom on that wall, a rear abutment
/// (`MODEL-018`). A gable house of 10 by 8 at 45 degrees from height 0 has
/// its ridge at y = 4, height 4, so its gable wall on x = 10 stands above
/// height 2 for y from 2 to 6. A hip roof of 6 by 6 at 45 degrees from
/// height 2 stands against that wall from y = 1 to 7: of its eave of 6
/// there the 4 between y = 2 and 6 lie on the gable wall, and 1 at either
/// end is above the house's roof and stays an eave. Eaves: 2 x 10 of the
/// house, 3 x 6 + 2 of the hip roof. Nothing of either roof lies in the
/// other: the area is the two plans over the cosine.
#[test]
fn an_eave_on_the_wall_of_a_higher_building_is_a_rear_abutment() {
    let house = part(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)],
        &[
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
        ],
    );
    let hip = part(
        &[(10.0, 1.0), (16.0, 1.0), (16.0, 7.0), (10.0, 7.0)],
        &[(eave(45.0, 2.0), 0.0)],
    );
    for (name, j) in [
        ("house first", joined(&[house.clone(), hip.clone()])),
        ("hip first", joined(&[hip, house])),
    ] {
        close(
            &format!("{name}: area"),
            j.area(),
            (80.0 + 36.0) * 2.0f64.sqrt(),
        );
        close(&format!("{name}: WH"), j.length(WallRear), 4.0);
        close(&format!("{name}: eave"), j.length(Eave), 20.0 + 20.0);
        close(&format!("{name}: gutter"), j.length(Gutter), 0.0);
    }
}
