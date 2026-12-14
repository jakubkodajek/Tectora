//! MODEL-019: chimneys, openings and roof windows. Closed forms derived by
//! hand on one house: 10 by 6, eaves on the long sides at 45 degrees from
//! height 0, gables on the short sides, no overhang. Its two planes are 10
//! by `3 * sqrt(2)`: area `60 * sqrt(2)`, eaves 20, ridge 10 at `y = 3`,
//! four verges of `3 * sqrt(2)`.

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{Block, BlockKind, Building, Joined, Roof, V2, Wall, join_with, roof};

fn house() -> (Vec<Wall>, Roof) {
    let w = walls(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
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

fn with(kind: BlockKind, outlines: &[&[(f64, f64)]]) -> Joined {
    let (walls, roof) = house();
    let outlines: Vec<Vec<V2>> = outlines
        .iter()
        .map(|o| o.iter().map(|&(x, y)| V2::new(x, y)).collect())
        .collect();
    let blocks: Vec<Block<'_>> = outlines
        .iter()
        .map(|outline| Block { outline, kind })
        .collect();
    join_with(
        &[Building {
            walls: &walls,
            roof: &roof,
        }],
        &blocks,
    )
    .unwrap()
}

fn close(what: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-6 * want.abs().max(1.0),
        "{what} = {got:.9}, want {want:.9}"
    );
}

const R2: f64 = std::f64::consts::SQRT_2;

/// Without objects the join gives the house itself.
#[test]
fn a_house_without_objects_is_unchanged() {
    let j = with(BlockKind::Chimney, &[]);
    close("area", j.area(), 60.0 * R2);
    close("eave", j.length(Eave), 20.0);
    close("ridge", j.length(Ridge), 10.0);
    close(
        "verges",
        j.length(VergeLeft) + j.length(VergeRight),
        12.0 * R2,
    );
}

/// A chimney of 1 by 1 on the south plane, `x` 4 to 5, `y` 1 to 2. It takes
/// 1 m2 of plan, `sqrt(2)` of roof. The plane rises towards it on its side
/// `y = 1` (`WV`, 1 m), falls towards it on `y = 2` (`WH`, 1 m) and runs
/// along its two other sides on a slope (`WS`, `sqrt(2)` each). No other
/// line changes.
#[test]
fn a_chimney_in_a_plane_is_cut_out_with_abutments_all_round() {
    let j = with(
        BlockKind::Chimney,
        &[&[(4.0, 1.0), (5.0, 1.0), (5.0, 2.0), (4.0, 2.0)]],
    );
    close("area", j.area(), 59.0 * R2);
    close("WV", j.length(WallFront), 1.0);
    close("WH", j.length(WallRear), 1.0);
    close("WS", j.length(WallValley), 2.0 * R2);
    close("eave", j.length(Eave), 20.0);
    close("ridge", j.length(Ridge), 10.0);
    close(
        "verges",
        j.length(VergeLeft) + j.length(VergeRight),
        12.0 * R2,
    );
    close("pult", j.length(ShedTop), 0.0);
}

/// The same chimney over the ridge, `y` 2.5 to 3.5, given clockwise. Both
/// planes rise towards it: two `WV` of 1 m, no `WH`; four sloped sides of
/// `0.5 * sqrt(2)`; the ridge loses 1 m.
#[test]
fn a_chimney_on_the_ridge_has_two_fronts_and_no_rear() {
    let j = with(
        BlockKind::Chimney,
        &[&[(4.0, 3.5), (5.0, 3.5), (5.0, 2.5), (4.0, 2.5)]],
    );
    close("area", j.area(), 59.0 * R2);
    close("WV", j.length(WallFront), 2.0);
    close("WH", j.length(WallRear), 0.0);
    close("WS", j.length(WallValley), 2.0 * R2);
    close("ridge", j.length(Ridge), 9.0);
}

/// A chimney half outside the house, `x` 4 to 5, `y` -0.5 to 0.5: it takes
/// 0.5 m2 of plan and 1 m of the eave; the plane falls towards it on
/// `y = 0.5` (`WH`, 1 m) and has two sloped sides of `0.5 * sqrt(2)`.
#[test]
fn a_chimney_on_the_eave_takes_the_eave_it_covers() {
    let j = with(
        BlockKind::Chimney,
        &[&[(4.0, -0.5), (5.0, -0.5), (5.0, 0.5), (4.0, 0.5)]],
    );
    close("area", j.area(), 59.5 * R2);
    close("eave", j.length(Eave), 19.0);
    close("WH", j.length(WallRear), 1.0);
    close("WV", j.length(WallFront), 0.0);
    close("WS", j.length(WallValley), R2);
}

/// An opening where the first chimney stood. The same cut, but its sides
/// are edges of the roof: the lower edge of the roof above it is an eave
/// (1 m more), the top of the roof below it a shed top (1 m), and the roof
/// beside it ends in a verge on each side (`sqrt(2)` each: the roof west of
/// the hole ends on its right seen from the eave, the roof east of it on
/// its left).
#[test]
fn an_opening_is_cut_out_with_roof_edges_all_round() {
    let j = with(
        BlockKind::Opening,
        &[&[(4.0, 1.0), (5.0, 1.0), (5.0, 2.0), (4.0, 2.0)]],
    );
    close("area", j.area(), 59.0 * R2);
    close("eave", j.length(Eave), 21.0);
    close("pult", j.length(ShedTop), 1.0);
    close("verge left", j.length(VergeLeft), 6.0 * R2 + R2);
    close("verge right", j.length(VergeRight), 6.0 * R2 + R2);
    for kind in [WallValley, WallFront, WallRear] {
        close(&format!("{kind:?}"), j.length(kind), 0.0);
    }
}

/// Two chimneys that overlap, `x` 4 to 5 and `x` 4.5 to 5.5, both `y` 1 to
/// 2, are one chimney of 1.5 by 1: 1.5 m of `WV` and of `WH`, two sloped
/// sides.
#[test]
fn chimneys_that_overlap_are_one() {
    let j = with(
        BlockKind::Chimney,
        &[
            &[(4.0, 1.0), (5.0, 1.0), (5.0, 2.0), (4.0, 2.0)],
            &[(4.5, 1.0), (5.5, 1.0), (5.5, 2.0), (4.5, 2.0)],
        ],
    );
    close("area", j.area(), 58.5 * R2);
    close("WV", j.length(WallFront), 1.5);
    close("WH", j.length(WallRear), 1.5);
    close("WS", j.length(WallValley), 2.0 * R2);
}

/// A roof window of 1 by 1.2 (in the roof plane) from the plan corner
/// `(4, 1)` on the south plane takes 1.2 m2 off that face. From `(4, 2.5)`
/// only `0.5 * sqrt(2)` of its height lies below the ridge: 0.7071 m2. On
/// the north plane the eave runs from `x = 10` back to 0, so a window from
/// `(6, 5)` lies over `x` 5 to 6 and `y` 5 down to `5 - 1.2 / sqrt(2)`.
/// Outside the roof there is no window.
#[test]
fn a_roof_window_takes_what_lies_on_its_face() {
    let j = with(BlockKind::Chimney, &[]);
    let south = j.window(4.0, 1.0, 1.0, 1.2).unwrap();
    close("in the plane", south.area, 1.2);
    let top = j.window(4.0, 2.5, 1.0, 1.2).unwrap();
    close("at the ridge", top.area, 0.5 * R2);
    assert_eq!(top.face, south.face);
    let north = j.window(6.0, 5.0, 1.0, 1.2).unwrap();
    close("north", north.area, 1.2);
    assert_ne!(north.face, south.face);
    assert!(j.window(20.0, 20.0, 1.0, 1.2).is_none());
}
