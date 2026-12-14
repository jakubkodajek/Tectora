//! MODEL-020: dormers. Closed forms derived by hand on one house: 12 by
//! 10, eaves on the long sides at 45 degrees from height 0, gables on the
//! short sides, no overhang. Its south plane is `z = y` up to the ridge at
//! `y = 5`: area `120 * sqrt(2)`, eaves 24, ridge 12, four verges of
//! `5 * sqrt(2)`. Every dormer stands on the south plane with its front at
//! `y = 1` over `x` 5 to 7, closed far behind the house at `y = 30`.

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{Building, Dormer, Joined, Profile, Roof, Wall, join_all, roof};

const R2: f64 = std::f64::consts::SQRT_2;

fn house() -> (Vec<Wall>, Roof) {
    let w = walls(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 10.0), (0.0, 10.0)],
        &[
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
            (eave(45.0, 0.0), 0.0),
            (gable(), 0.0),
        ],
    );
    let r = roof(&w).unwrap();
    (w, r)
}

/// The house with a dormer whose front, right cheek, back and left cheek
/// have the definitions `defs`.
fn with(defs: &[(Profile, f64); 4]) -> Joined {
    let (walls_h, roof_h) = house();
    let w = walls(&[(5.0, 1.0), (7.0, 1.0), (7.0, 30.0), (5.0, 30.0)], defs);
    let r = roof(&w).unwrap();
    join_all(
        &[Building {
            walls: &walls_h,
            roof: &roof_h,
        }],
        &[Dormer {
            walls: &w,
            roof: &r,
            host: [0.0, 1.0, 0.0],
        }],
        &[],
    )
    .unwrap()
}

fn close(what: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-6 * want.abs().max(1.0),
        "{what} = {got:.9}, want {want:.9}"
    );
}

/// A gable dormer: gable front, cheeks 2.5 high with eaves at 45 degrees.
/// Its planes `z = 2.5 + (x - 5)` and `z = 2.5 + (7 - x)` meet at the ridge
/// `x = 6`, 3.5 high, and meet the house's `z = y` in two valleys from
/// `(5, 2.5, 2.5)` and `(7, 2.5, 2.5)` to `(6, 3.5, 3.5)`: `sqrt(3)` each.
///
/// Each dormer plane lies over `x` 5 to 6 (6 to 7) from `y = 1` to the
/// valley: a plan of `(1.5 + 2.5) / 2 = 2`, `2 * sqrt(2)` of roof. The
/// house loses exactly that plan under the dormer at the same pitch, so
/// the area stays `120 * sqrt(2)`. The dormer adds its ridge (2.5), its
/// two eaves from the front to where the cheeks end in the house's plane
/// (1.5 each) and its two front verges (`sqrt(2)` each). The house's plane
/// rises towards the dormer's front (`WV`, 2 m) and runs up along its
/// cheeks (`WS`, `1.5 * sqrt(2)` each).
#[test]
fn a_gable_dormer_meets_the_roof_in_two_valleys() {
    let j = with(&[
        (gable(), 0.0),
        (eave(45.0, 2.5), 0.0),
        (gable(), 0.0),
        (eave(45.0, 2.5), 0.0),
    ]);
    close("area", j.area(), 120.0 * R2);
    close("valley", j.length(Valley), 2.0 * 3f64.sqrt());
    close("ridge", j.length(Ridge), 12.0 + 2.5);
    close("eave", j.length(Eave), 24.0 + 3.0);
    close(
        "verges",
        j.length(VergeLeft) + j.length(VergeRight),
        20.0 * R2 + 2.0 * R2,
    );
    close("WV", j.length(WallFront), 2.0);
    close("WS", j.length(WallValley), 3.0 * R2);
    for kind in [WallRear, Break, Gutter, Hip, ShedTop] {
        close(&format!("{kind:?}"), j.length(kind), 0.0);
    }
}

/// A shed dormer: its front an eave 2.5 high at 20 degrees, its cheeks
/// gables. Its plane `z = 2.5 + t (y - 1)` (`t = tan 20`) meets `z = y`
/// level at `y* = (2.5 - t) / (1 - t)`, where the house goes on at its own
/// pitch: a break of 2 m, no valley. The dormer has `2 (y* - 1) / cos 20`
/// of roof, the house loses `2 (y* - 1) sqrt(2)`. The dormer adds its eave
/// (2 m) and a verge of `(y* - 1) / cos 20` over each cheek; the house's
/// plane has `WV` 2 m at the front and `WS` `(y* - 1) sqrt(2)` along each
/// cheek.
#[test]
fn a_shed_dormer_meets_the_roof_in_a_break() {
    let j = with(&[
        (eave(20.0, 2.5), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
    ]);
    let t = tan(20.0);
    let depth = (2.5 - t) / (1.0 - t) - 1.0;
    close(
        "area",
        j.area(),
        120.0 * R2 - 2.0 * depth * R2 + 2.0 * depth / cos(20.0),
    );
    close("break", j.length(Break), 2.0);
    close("valley", j.length(Valley), 0.0);
    close("eave", j.length(Eave), 24.0 + 2.0);
    close("ridge", j.length(Ridge), 12.0);
    close(
        "verges",
        j.length(VergeLeft) + j.length(VergeRight),
        20.0 * R2 + 2.0 * depth / cos(20.0),
    );
    close("WV", j.length(WallFront), 2.0);
    close("WS", j.length(WallValley), 2.0 * depth * R2);
}

/// The gable dormer with its front on the house's eave: the same house
/// moved 1 m north (south wall at `y = 1`, eaves 1 high, so its south
/// plane is still `z = y`). Nothing of the house lies in front of the
/// dormer, so there is no `WV`, and the house's eave loses the 2 m the
/// dormer stands on. Everything else is as on the house above.
#[test]
fn a_dormer_on_the_eave_takes_the_eave_under_its_front() {
    let w_h = walls(
        &[(0.0, 1.0), (12.0, 1.0), (12.0, 11.0), (0.0, 11.0)],
        &[
            (eave(45.0, 1.0), 0.0),
            (gable(), 0.0),
            (eave(45.0, 1.0), 0.0),
            (gable(), 0.0),
        ],
    );
    let r_h = roof(&w_h).unwrap();
    let w = walls(
        &[(5.0, 1.0), (7.0, 1.0), (7.0, 30.0), (5.0, 30.0)],
        &[
            (gable(), 0.0),
            (eave(45.0, 2.5), 0.0),
            (gable(), 0.0),
            (eave(45.0, 2.5), 0.0),
        ],
    );
    let r = roof(&w).unwrap();
    let j = join_all(
        &[Building {
            walls: &w_h,
            roof: &r_h,
        }],
        &[Dormer {
            walls: &w,
            roof: &r,
            host: [0.0, 1.0, 0.0],
        }],
        &[],
    )
    .unwrap();
    close("area", j.area(), 120.0 * R2);
    close("eave", j.length(Eave), 24.0 - 2.0 + 3.0);
    close("WV", j.length(WallFront), 0.0);
    close("WS", j.length(WallValley), 3.0 * R2);
    close("valley", j.length(Valley), 2.0 * 3f64.sqrt());
}

/// The gable dormer with cheeks 5.5 high, above the house's ridge (5). It
/// ends where it meets the plane it stands on, carried on beyond the
/// ridge: its eaves run from the front to `y = 5.5` (4.5 each), its ridge
/// (6.5 high) to `y = 6.5` (5.5), and its planes end on that plane in two
/// valleys from `(5, 5.5, 5.5)` and `(7, 5.5, 5.5)` to `(6, 6.5, 6.5)`,
/// `sqrt(3)` each. The house's ridge is gone between the cheeks (2 m). The
/// south plane runs up along the cheeks to the ridge (`4 * sqrt(2)` each),
/// the north plane up to them from where they end to the ridge
/// (`0.5 * sqrt(2)` each).
#[test]
fn a_dormer_above_the_ridge_ends_on_the_plane_it_stands_on() {
    let j = with(&[
        (gable(), 0.0),
        (eave(45.0, 5.5), 0.0),
        (gable(), 0.0),
        (eave(45.0, 5.5), 0.0),
    ]);
    close("valley", j.length(Valley), 2.0 * 3f64.sqrt());
    close("ridge", j.length(Ridge), 10.0 + 5.5);
    close("eave", j.length(Eave), 24.0 + 9.0);
    close("WV", j.length(WallFront), 2.0);
    close("WS", j.length(WallValley), 8.0 * R2 + R2);
}

/// A dormer on an overhang that a lower roof runs under (MODEL-017): the
/// house of `closed_forms.rs::a_lower_roof_runs_under_the_overhang_of_a_
/// higher_eave` with every pitch 45 degrees. Its main block `[0, 6] x
/// [0, 10]` has a hip roof from eaves at 3 with an overhang of 0.5, so its
/// east plane is `z = 9.5 - x` from the eave line `x = 6.5`; the wing
/// `[6, 10] x [3.5, 7.5]` has eaves at 0 and its ridge on `y = 5.5` at 2,
/// and runs under the east eave to the wall `x = 6`. Alone: eaves 44,
/// ridges 8, hips `14·√3`, abutments `4·√2`, verges `4·√2`, area `93·√2`.
///
/// The gable dormer stands on the east plane with its front on the eave
/// line, `y` from 4.5 to 6.5, cheeks 4.5 high: planes `z = y` and
/// `z = 11 - y`, ridge on `y = 5.5` at 5.5. They meet the east plane in
/// two valleys from `(5, 4.5, 4.5)` and `(5, 6.5, 4.5)` to
/// `(4, 5.5, 5.5)`, `√3` each. The dormer adds its ridge (2.5), its two
/// eaves (1.5 each) and its two front verges (`√2` each); the east plane
/// loses 2 m of eave and runs up along the cheeks (`1.5·√2` each). Each
/// dormer plane has the plan `(1.5 + 2.5) / 2`, and the east plane loses
/// just that: the area stays.
///
/// The wing under the eave is not under the dormer: between them is the
/// east plane's overhang, which the dormer stands on. So the wing keeps
/// everything it has under the dormer's walls, `x` from 6 to 6.5: its
/// planes, its ridge and its abutments on the wall `x = 6`.
fn dormer_on_an_overhang(dx: f64, dy: f64) {
    let o = 0.5;
    let e = |z: f64, overhang: f64| (eave(45.0, z), overhang);
    let at = |pts: &[(f64, f64)]| -> Vec<(f64, f64)> {
        pts.iter().map(|p| (p.0 + dx, p.1 + dy)).collect()
    };
    let w_h = walls(
        &at(&[
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 3.5),
            (10.0, 3.5),
            (10.0, 7.5),
            (6.0, 7.5),
            (6.0, 10.0),
            (0.0, 10.0),
        ]),
        &[
            e(3.0, o),
            e(3.0, o),
            e(0.0, 0.0),
            (gable(), 0.0),
            e(0.0, 0.0),
            e(3.0, o),
            e(3.0, o),
            e(3.0, o),
        ],
    );
    let r_h = roof(&w_h).unwrap();
    let w = walls(
        &at(&[(6.5, 4.5), (6.5, 6.5), (-30.0, 6.5), (-30.0, 4.5)]),
        &[(gable(), 0.0), e(4.5, 0.0), (gable(), 0.0), e(4.5, 0.0)],
    );
    let r = roof(&w).unwrap();
    let j = join_all(
        &[Building {
            walls: &w_h,
            roof: &r_h,
        }],
        &[Dormer {
            walls: &w,
            roof: &r,
            host: [-1.0, 0.0, 9.5 + dx],
        }],
        &[],
    )
    .unwrap();
    let r3 = 3f64.sqrt();
    close("area", j.area(), 93.0 * R2);
    close("eave", j.length(Eave), 44.0 - 2.0 + 3.0);
    close("ridge", j.length(Ridge), 8.0 + 2.5);
    close("hip", j.length(Hip), 14.0 * r3);
    close("valley", j.length(Valley), 2.0 * r3);
    close("WS", j.length(WallValley), 4.0 * R2 + 3.0 * R2);
    close("WV", j.length(WallFront), 0.0);
    close(
        "verges",
        j.length(VergeLeft) + j.length(VergeRight),
        4.0 * R2 + 2.0 * R2,
    );
}

#[test]
fn a_dormer_on_an_overhang_leaves_the_roof_under_the_overhang() {
    dormer_on_an_overhang(0.0, 0.0);
}

/// The same house and dormer anywhere else give the same figures
/// (MODEL-012): moved along each axis and along both.
#[test]
fn a_dormer_on_an_overhang_does_not_depend_on_where_the_house_stands() {
    for (dx, dy) in [(0.0, -20.0), (-20.0, 0.0), (20.0, 20.0), (-13.5, 7.25)] {
        dormer_on_an_overhang(dx, dy);
    }
}
