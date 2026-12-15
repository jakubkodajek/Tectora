//! MODEL-021: a wall without length is a plane from a point. Closed forms
//! derived by hand on the house of `objects.rs`: 10 by 6, eaves on the long
//! sides at 45 degrees from height 0, gables on the short sides, no
//! overhang (area `60 * sqrt(2)`, eaves 20, ridge 10, verges
//! `12 * sqrt(2)`).

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{Roof, V2, Wall, roof};

const R2: f64 = std::f64::consts::SQRT_2;

fn close(what: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-6 * want.abs().max(1.0),
        "{what} = {got:.9}, want {want:.9}"
    );
}

/// A wall without length at `at` that runs towards `dir`.
fn point(at: (f64, f64), dir: (f64, f64), pitch: f64) -> Wall {
    Wall {
        a: V2::new(at.0, at.1),
        b: V2::new(at.0, at.1),
        overhang: 0.0,
        profile: eave(pitch, 0.0),
        yields: false,
        eave_wall: true,
        direction: Some(V2::new(dir.0, dir.1)),
    }
}

fn wall(a: (f64, f64), b: (f64, f64), pitch: Option<f64>) -> Wall {
    let profile = pitch.map_or_else(gable, |p| eave(p, 0.0));
    Wall {
        a: V2::new(a.0, a.1),
        b: V2::new(b.0, b.1),
        overhang: 0.0,
        eave_wall: pitch.is_some(),
        profile,
        yields: false,
        direction: None,
    }
}

/// The house with a cross gable in its south wall: between `x = 4` and 6
/// the wall is a gable, and at its two ends stand walls without length
/// that run out of the house and back in. Their planes rise from the
/// points `(4, 0)` and `(6, 0)` towards each other: `z = x - 4` and
/// `z = 6 - x`.
fn cross_gable(start: usize) -> Roof {
    let e = Some(45.0);
    let all = [
        wall((0.0, 0.0), (4.0, 0.0), e),
        point((4.0, 0.0), (0.0, -1.0), 45.0),
        wall((4.0, 0.0), (6.0, 0.0), None),
        point((6.0, 0.0), (0.0, 1.0), 45.0),
        wall((6.0, 0.0), (10.0, 0.0), e),
        wall((10.0, 0.0), (10.0, 6.0), None),
        wall((10.0, 6.0), (0.0, 6.0), e),
        wall((0.0, 6.0), (0.0, 0.0), None),
    ];
    let n = all.len();
    let walls: Vec<Wall> = (0..n).map(|i| all[(start + i) % n].clone()).collect();
    roof(&walls).unwrap()
}

/// The two planes of the cross gable meet in a ridge over `x = 5` at
/// height 1, from the gable wall `(5, 0)` to where the south plane `z = y`
/// reaches that height, `(5, 1)`: 1 m. Each meets the south plane in a
/// valley from its point to `(5, 1, 1)`: `sqrt(3)`. Each is the triangle
/// `(4, 0) (5, 0) (5, 1)` in plan, `0.5 * sqrt(2)` in the roof, and the
/// south plane loses the triangle `(4, 0) (6, 0) (5, 1)`, `sqrt(2)`: the
/// area stays `60 * sqrt(2)`. The south eave loses 2 m, and the gable wall
/// has two verges of `sqrt(2)` up to its top `(5, 0, 1)`.
#[test]
fn walls_without_length_carry_a_cross_gable() {
    let r = cross_gable(0);
    close("area", r.area(), 60.0 * R2);
    close("T", r.length(Eave), 18.0);
    close("F", r.length(Ridge), 11.0);
    close("K", r.length(Valley), 2.0 * 3f64.sqrt());
    close("G", r.length(Hip), 0.0);
    let verges = r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique);
    close("verges", verges, 12.0 * R2 + 2.0 * R2);
    let small: Vec<f64> = r
        .faces
        .iter()
        .map(|f| f.area)
        .filter(|a| *a < 1.0)
        .collect();
    assert_eq!(small.len(), 2, "{small:?}");
    for a in small {
        close("a plane of the cross gable", a, 0.5 * R2);
    }
}

/// The wall the outline starts from changes nothing (MODEL-009).
#[test]
fn the_start_wall_does_not_change_a_roof_with_walls_without_length() {
    let first = cross_gable(0);
    for start in 1..8 {
        let r = cross_gable(start);
        close("area", r.area(), first.area());
        for kind in [Eave, Ridge, Valley, Hip, VergeLeft, VergeRight, Break] {
            close(
                &format!("{kind:?} from {start}"),
                r.length(kind),
                first.length(kind),
            );
        }
    }
}

/// A wall without length that runs the way the wall before it does, with
/// that wall's roof, is that wall; one without a direction is no wall. The
/// plain house stays what it is.
#[test]
fn a_wall_without_length_in_its_neighbours_line_changes_nothing() {
    let e = Some(45.0);
    let plain = [
        wall((0.0, 0.0), (10.0, 0.0), e),
        wall((10.0, 0.0), (10.0, 6.0), None),
        wall((10.0, 6.0), (0.0, 6.0), e),
        wall((0.0, 6.0), (0.0, 0.0), None),
    ];
    let mut with = plain.to_vec();
    with.insert(1, point((10.0, 0.0), (1.0, 0.0), 45.0));
    let mut none = point((10.0, 6.0), (0.0, 1.0), 45.0);
    none.direction = None;
    with.insert(3, none);
    let (a, b) = (roof(&plain).unwrap(), roof(&with).unwrap());
    close("area", b.area(), a.area());
    close("area", b.area(), 60.0 * R2);
    for kind in [Eave, Ridge, VergeLeft, VergeRight] {
        close(&format!("{kind:?}"), b.length(kind), a.length(kind));
    }
}

/// A wall without length at an outside corner whose plane would only fall
/// back behind its neighbours never gets a side: the roof is the one
/// without it. At the corner `(10, 0)` of the hip roof of 10 by 6 a point
/// running on along the south wall's turn, at 45 degrees like every wall,
/// is cut off by the two hips' planes at once.
#[test]
fn a_wall_without_length_that_cannot_grow_is_no_plane() {
    let e = Some(45.0);
    let plain = [
        wall((0.0, 0.0), (10.0, 0.0), e),
        wall((10.0, 0.0), (10.0, 6.0), e),
        wall((10.0, 6.0), (0.0, 6.0), e),
        wall((0.0, 6.0), (0.0, 0.0), e),
    ];
    let s = 0.5f64.sqrt();
    let mut with = plain.to_vec();
    with.insert(1, point((10.0, 0.0), (s, s), 45.0));
    let (a, b) = (roof(&plain).unwrap(), roof(&with).unwrap());
    close("area", b.area(), a.area());
    assert_eq!(b.faces.len(), a.faces.len());
    for kind in [Eave, Ridge, Hip] {
        close(&format!("{kind:?}"), b.length(kind), a.length(kind));
    }
}

fn wall_at(a: (f64, f64), b: (f64, f64), pitch: Option<f64>, z: f64) -> Wall {
    Wall {
        profile: pitch.map_or_else(gable, |p| eave(p, z)),
        ..wall(a, b, pitch)
    }
}

/// A house of 15 by 12 (eaves south and north at 45 degrees from height
/// 3, ridge over `y = 6` at 9) with a wing of 6 by 8 on its north side
/// (`x` 5 to 11, `y` 12 to 20; eaves on its long sides from `y = 14.5` at
/// 45 degrees from height 0.5, a gable at `y = 20`, ridge over `x = 8` at
/// 3.5). Where the wing leaves the house its walls are gables up to
/// `y = 14.5`, and there stand walls without length that run west: their
/// planes rise south from `y = 14.5` at height 0.5, which is the north
/// plane of the house, `z = 3 + (12 - y)`, carried on down between the
/// stubs.
///
/// The wing's ridge meets that plane at `(8, 11.5, 3.5)`; the valleys run
/// there from the points `(11, 14.5, 0.5)` and `(5, 14.5, 0.5)`:
/// `3 * sqrt(3)` each. Plan: house 180 and wing 48, every plane at 45
/// degrees: area `228 * sqrt(2)`. Eaves 15 south, 9 north beside the
/// wing, 11 on the wing: 35. Ridges 15 and from `y = 11.5` to 20: 23.5.
/// Verges: the house's gables `4 * 6 * sqrt(2)`, the wing's gable
/// `2 * 3 * sqrt(2)`, and the north plane's edge over each stub from
/// `(11, 12, 3)` to `(11, 14.5, 0.5)`, `2.5 * sqrt(2)`: `35 * sqrt(2)`.
/// Above the stubs the plane is one on both sides of their lines: no line
/// there, and no plane ends on a wall.
#[test]
fn a_plane_from_a_point_carries_the_roof_beside_it_on() {
    let e = Some(45.0);
    let walls = [
        wall_at((0.0, 0.0), (15.0, 0.0), e, 3.0),
        wall_at((15.0, 0.0), (15.0, 12.0), None, 3.0),
        wall_at((15.0, 12.0), (11.0, 12.0), e, 3.0),
        wall_at((11.0, 12.0), (11.0, 14.5), None, 0.5),
        Wall {
            profile: eave(45.0, 0.5),
            ..point((11.0, 14.5), (-1.0, 0.0), 45.0)
        },
        wall_at((11.0, 14.5), (11.0, 20.0), e, 0.5),
        wall_at((11.0, 20.0), (5.0, 20.0), None, 0.5),
        wall_at((5.0, 20.0), (5.0, 14.5), e, 0.5),
        Wall {
            profile: eave(45.0, 0.5),
            ..point((5.0, 14.5), (-1.0, 0.0), 45.0)
        },
        wall_at((5.0, 14.5), (5.0, 12.0), None, 0.5),
        wall_at((5.0, 12.0), (0.0, 12.0), e, 3.0),
        wall_at((0.0, 12.0), (0.0, 0.0), None, 3.0),
    ];
    let r = roof(&walls).unwrap();
    close("area", r.area(), 228.0 * R2);
    close("T", r.length(Eave), 35.0);
    close("F", r.length(Ridge), 23.5);
    close("K", r.length(Valley), 6.0 * 3f64.sqrt());
    let verges = r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique);
    close("verges", verges, 35.0 * R2);
    close("WS", r.length(WallValley), 0.0);
    close("G", r.length(Hip), 0.0);
    close("c", r.length(Break), 0.0);
}

/// A square house whose four walls are gables on the lines `x`, `y` = 0
/// and 10 with an overhang of 0.5, each corner notched by 0.1, and the two
/// walls of every notch eave walls at 45 degrees with an overhang of 0.6:
/// in the eave outline, the square from -0.5 to 10.5, every eave wall has
/// come down to a point at a corner. From each corner two planes rise, one
/// along each side: over the whole square the roof is the higher of the
/// planes from its four sides, a cross gable roof. Its two ridges cross in
/// the middle at height 5.5 and run from gable to gable: 22. Four valleys
/// run from the corners to the middle, `11 / 2 * sqrt(3)` each. Every gable
/// has two verges of `5.5 * sqrt(2)`. The area is `121 * sqrt(2)`, and
/// there is no eave.
#[test]
fn eave_walls_that_end_as_points_carry_a_cross_gable_roof() {
    let e = |a, b| Wall {
        overhang: 0.6,
        ..wall(a, b, Some(45.0))
    };
    let g = |a, b| Wall {
        overhang: 0.5,
        ..wall(a, b, None)
    };
    let walls = [
        g((0.1, 0.0), (9.9, 0.0)),
        e((9.9, 0.0), (9.9, 0.1)),
        e((9.9, 0.1), (10.0, 0.1)),
        g((10.0, 0.1), (10.0, 9.9)),
        e((10.0, 9.9), (9.9, 9.9)),
        e((9.9, 9.9), (9.9, 10.0)),
        g((9.9, 10.0), (0.1, 10.0)),
        e((0.1, 10.0), (0.1, 9.9)),
        e((0.1, 9.9), (0.0, 9.9)),
        g((0.0, 9.9), (0.0, 0.1)),
        e((0.0, 0.1), (0.1, 0.1)),
        e((0.1, 0.1), (0.1, 0.0)),
    ];
    let r = roof(&walls).unwrap();
    close("area", r.area(), 121.0 * R2);
    close("F", r.length(Ridge), 22.0);
    close("K", r.length(Valley), 22.0 * 3f64.sqrt());
    let verges = r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique);
    close("verges", verges, 44.0 * R2);
    close("T", r.length(Eave), 0.0);
    close("G", r.length(Hip), 0.0);
    close("WS", r.length(WallValley), 0.0);
}

/// A house 10 by 8 with eaves at 45 degrees from 3 on the west, south and
/// east, and on the north a gable from the east corner to `x = 2`, a wall
/// without length there whose plane rises east from 5, and an eave wall at
/// 45 degrees from 5 on to the west corner. The plane from the point,
/// `z = 5 + (x - 2)`, is the west plane `z = 3 + x`. The north plane,
/// `z = 5 + (8 - y)`, is above the west one all over its own wall
/// (`x + y < 10`), so it has no face: along `x + y = 10` it would be a
/// plane without width between two faces of one plane, and there is no
/// line (MODEL-021). The roof is the hip roof of the three eaves closed by
/// an upright north side: hips `x = y` and `x + y = 10` from the south
/// corners to `(5, 5, 8)`, `5·√3` each, a ridge from there to the north
/// side, 3, the west and east planes ending on the north side in
/// `5·√2` each, eaves 8 + 10 + 8, and the plan 80 at 45 degrees.
#[test]
fn a_plane_without_width_between_two_faces_of_one_plane_is_no_line() {
    let e = |a, b, from: f64| Wall {
        profile: eave(45.0, from),
        ..wall(a, b, Some(45.0))
    };
    let walls = [
        e((0.0, 0.0), (10.0, 0.0), 3.0),
        e((10.0, 0.0), (10.0, 8.0), 3.0),
        wall((10.0, 8.0), (2.0, 8.0), None),
        Wall {
            direction: Some(V2::new(0.0, -1.0)),
            ..e((2.0, 8.0), (2.0, 8.0), 5.0)
        },
        e((2.0, 8.0), (0.0, 8.0), 5.0),
        e((0.0, 8.0), (0.0, 0.0), 3.0),
    ];
    let r = roof(&walls).unwrap();
    close("area", r.area(), 80.0 * R2);
    close("T", r.length(Eave), 26.0);
    close("G", r.length(Hip), 10.0 * 3f64.sqrt());
    close("F", r.length(Ridge), 3.0);
    close("K", r.length(Valley), 0.0);
    let ends =
        r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique) + r.length(WallValley);
    close("ends on the north side", ends, 10.0 * R2);
}

/// A gable roof with its ridge along `x = 6.75` (gables on `y = 0` and
/// `y = 10`, east eave on `x = 12` at 3) whose west side has a bump with a
/// gable roof of its own, all at 45 degrees.
///
/// The west plane `z = 1.5 + x` is given twice: by the west wall on
/// `x = 2` south of the bump (eave 3, overhang 0.5) and by a wall without
/// length at `(2, 10)` (eave 3.5, no overhang). The bump (`x` from 0 to 2,
/// `y` from 3 to 10, a gable on `x = 0`) has the planes `z = 0.5 + y` (its
/// south wall, eave 3, overhang 0.5) and `z = 13.5 - y` (its north wall,
/// eave 3.5); they close in a ridge at `y = 6.5`, height 7, that runs from
/// the bump's gable to the west plane at `x = 5.5`.
///
/// Two valleys run into that point: `y = x + 1` from the eave corner
/// `(1.5, 2.5, 3)`, `4·√3`, and `x + y = 12` from `(2, 10, 3.5)`,
/// `3.5·√3`. Beyond it the west plane goes on as one plane on both sides
/// of the line `x + y = 12`: there is no line there, neither valley nor hip
/// (MODEL-021). Eaves: 2.5 + 1.5 + 2 + 10. The planes end on the gables in
/// `(3·5.25 + 4.75 + 4 + 3.5)·√2`. The plan is the eave outline, 105 +
/// 11.25.
///
/// The eave of the wall without length is typed in, so it is the plane's
/// height there only to the last decimal: half a micrometre off here.
#[test]
fn one_plane_given_by_two_walls_has_no_line_where_it_goes_on() {
    let r = bump_on_a_plane_given_twice(5e-7);
    let r3 = 3f64.sqrt();
    close("K", r.length(Valley), 7.5 * r3);
    close("G", r.length(Hip), 0.0);
    close("F", r.length(Ridge), 15.5);
    close("T", r.length(Eave), 16.0);
    let ends = r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique);
    close("verges", ends, 28.0 * R2);
    close("area", r.area(), 116.25 * R2);
}

/// The same roof with the eave of the wall without length typed to the
/// centimetre: 3 mm above the plane's height there. A step of 3 mm
/// between two parallel faces is no line either (MODEL-021). Every figure
/// is the one of the roof above to a centimetre: the lines move by the
/// 3 mm times at most `1 + √2`.
#[test]
fn one_plane_given_twice_to_the_centimetre_has_no_line_where_it_goes_on() {
    let r = bump_on_a_plane_given_twice(3e-3);
    let near = |what: &str, got: f64, want: f64| {
        assert!(
            (got - want).abs() <= 0.01,
            "{what} = {got:.6}, want {want:.6}"
        );
    };
    near("K", r.length(Valley), 7.5 * 3f64.sqrt());
    near("G", r.length(Hip), 0.0);
    near("F", r.length(Ridge), 15.5);
    near("T", r.length(Eave), 16.0);
}

/// How low a step is, is measured between the two faces, square to them
/// (MODEL-021): the two lines that a third plane cuts in them lie farther
/// apart than that, by how flat it crosses them. An eave 6.9 mm too high
/// at 45 degrees puts the faces `6.9 / √2` = 4.9 mm apart: no line, and
/// every figure is the one of the roof above to 2 cm (the lines move by
/// the 6.9 mm times at most `1 + √2`). At 8 mm the faces are 5.7 mm
/// apart and the step is drawn: the west plane's strip between the two
/// lines runs on from `(5.5, 6.5, 7)` along `x + y = 12` to the ridge at
/// `(6.75, 5.25, 8.25)`, a hip on one side and a valley on the other,
/// `1.25·√3` each.
#[test]
fn a_step_between_two_parallel_faces_is_measured_square_to_them() {
    let near = |what: &str, got: f64, want: f64| {
        assert!(
            (got - want).abs() <= 0.02,
            "{what} = {got:.6}, want {want:.6}"
        );
    };
    let r3 = 3f64.sqrt();
    let r = bump_on_a_plane_given_twice(6.9e-3);
    near("K", r.length(Valley), 7.5 * r3);
    near("G", r.length(Hip), 0.0);
    near("F", r.length(Ridge), 15.5);
    near("T", r.length(Eave), 16.0);
    let stepped = bump_on_a_plane_given_twice(8e-3);
    near("stepped K", stepped.length(Valley), 8.75 * r3);
    near("stepped G", stepped.length(Hip), 1.25 * r3);
}

/// The roof of the two tests above; `off` is how far the typed eave of the
/// wall without length is above the west plane.
fn bump_on_a_plane_given_twice(off: f64) -> Roof {
    let e = |a, b, from: f64, overhang: f64| Wall {
        profile: eave(45.0, from),
        overhang,
        ..wall(a, b, Some(45.0))
    };
    let walls = [
        wall((2.0, 0.0), (12.0, 0.0), None),
        e((12.0, 0.0), (12.0, 10.0), 3.0, 0.0),
        wall((12.0, 10.0), (2.0, 10.0), None),
        Wall {
            direction: Some(V2::new(0.0, -1.0)),
            ..e((2.0, 10.0), (2.0, 10.0), 3.5 + off, 0.0)
        },
        e((2.0, 10.0), (0.0, 10.0), 3.5, 0.0),
        wall((0.0, 10.0), (0.0, 3.0), None),
        e((0.0, 3.0), (2.0, 3.0), 3.0, 0.5),
        e((2.0, 3.0), (2.0, 0.0), 3.0, 0.5),
    ];
    roof(&walls).unwrap()
}

/// A square house `(0, 0) (4, 4)` with eaves at 45 degrees on its west and
/// south walls, overhang 0.5, and gables without overhang on the other two.
/// At the corner `(0, 0)` stands a wall without length that runs to the
/// south-east; its plane rises to the north-east with the gradient
/// `sqrt(2) / 4`, and `out` is its overhang. With `out = sqrt(0.5)` its
/// eave line passes the corner of the two eaves, `(-0.5, -0.5)`.
fn plane_from_the_corner_of_two_eaves(out: f64) -> Roof {
    let e = |a, b| Wall {
        overhang: 0.5,
        ..wall(a, b, Some(45.0))
    };
    let pitch = (R2 / 4.0).atan().to_degrees();
    let walls = [
        Wall {
            overhang: out,
            ..point((0.0, 0.0), (1.0, -1.0), pitch)
        },
        e((0.0, 0.0), (4.0, 0.0)),
        wall((4.0, 0.0), (4.0, 4.0), None),
        wall((4.0, 4.0), (0.0, 4.0), None),
        e((0.0, 4.0), (0.0, 0.0)),
    ];
    roof(&walls).unwrap()
}

/// The plane from the corner is `z = (x + y + 1) / 4`, the west plane
/// `z = x + 0.5`, the south plane `z = y + 0.5`. The plane from the corner
/// is the lowest between the lines `y = 3x + 1` and `x = 3y + 1`, which are
/// hips from `(-0.5, -0.5, 0)` to the gables at `(1, 4, 1.5)` and
/// `(4, 1, 1.5)`: `1.5 * sqrt(11)` each. The west plane is the triangle
/// `(-0.5, -0.5) (1, 4) (-0.5, 4)` in plan, 3.375, and so is the south
/// plane; the rest of the square of 4.5, 13.5, is the plane from the
/// corner, steeper than level by `sqrt(1 + 1/8)`:
/// `6.75 * sqrt(2) + 13.5 * 3 / (2 * sqrt(2)) = 16.875 * sqrt(2)`. The
/// eaves are 4.5 each. Along each gable the verge rises `1.5 * sqrt(2)` on
/// the eave's plane and then from `(1, 4, 1.5)` to `(4, 4, 2.25)`,
/// `0.75 * sqrt(17)`, on the plane from the corner.
fn check_plane_from_the_corner(r: &Roof) {
    close("area", r.area(), 16.875 * R2);
    close("T", r.length(Eave), 9.0);
    close("G", r.length(Hip), 3.0 * 11f64.sqrt());
    close("F", r.length(Ridge), 0.0);
    close("K", r.length(Valley), 0.0);
    let verges = r.length(VergeLeft) + r.length(VergeRight) + r.length(VergeOblique);
    close("verges", verges, 3.0 * R2 + 1.5 * 17f64.sqrt());
}

#[test]
fn a_wall_without_length_starts_its_plane_from_the_corner_of_the_eaves_beside_it() {
    check_plane_from_the_corner(&plane_from_the_corner_of_two_eaves(0.5f64.sqrt()));
}

/// The overhang of the wall without length typed as 0.71 or 0.704 for
/// `sqrt(0.5) = 0.7071` puts its eave line 3 mm beyond the corner of the
/// two eaves or 3 mm short of it. Within `DRAWN_EPS` the three eaves meet
/// in one point as drawn and the plane starts from that corner
/// (MODEL-021): both give the roof above. At 0.70, 7 mm short, the eave
/// line cuts the corner off `d = sqrt(0.5) - 0.70` deep: the wall has an
/// eave of `2 * d` and the two eaves beside it lose `d * sqrt(2)` each.
#[test]
fn an_overhang_typed_to_the_centimetre_still_starts_the_plane_from_the_corner() {
    check_plane_from_the_corner(&plane_from_the_corner_of_two_eaves(0.71));
    check_plane_from_the_corner(&plane_from_the_corner_of_two_eaves(0.704));
    let cut = plane_from_the_corner_of_two_eaves(0.70);
    let d = 0.5f64.sqrt() - 0.70;
    close("T", cut.length(Eave), 9.0 - 2.0 * d * R2 + 2.0 * d);
}

/// `ws` turned by `deg` about the origin and moved by `off`.
fn turned(ws: &[Wall], deg: f64, off: (f64, f64)) -> Vec<Wall> {
    let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
    let r = |d: V2| V2::new(c * d.x - s * d.y, s * d.x + c * d.y);
    ws.iter()
        .map(|w| Wall {
            a: r(w.a) + V2::new(off.0, off.1),
            b: r(w.b) + V2::new(off.0, off.1),
            direction: w.direction.map(r),
            ..w.clone()
        })
        .collect()
}

/// The area of `ws` in 1080 poses: every degree, at three places.
fn areas_in_every_pose(ws: &[Wall]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for deg in 0..360 {
        for off in [(0.0, 0.0), (37.3, -41.9), (-12.25, 8.5)] {
            let r = roof(&turned(ws, f64::from(deg), off)).unwrap();
            out.push((f64::from(deg), r.area()));
        }
    }
    out
}

/// The square house of `plane_from_the_corner_of_two_eaves` without
/// overhangs, the wall without length with an overhang of 3 mm: the two
/// eaves meet in the corner `(0, 0)` itself and the plane starts there,
/// `z = (x + y) / 4`. Its hips `y = 3x` and `x = 3y` reach the gables at
/// `(4/3, 4)` and `(4, 4/3)`; the eave planes are triangles of `8/3` in
/// plan and the plane from the corner has `32/3`:
/// `16/3 * sqrt(2) + 32/3 * 3 / (2 * sqrt(2)) = 40/3 * sqrt(2)`, however
/// the house stands (MODEL-012).
#[test]
fn a_plane_from_the_corner_of_two_walls_does_not_depend_on_how_the_house_stands() {
    let pitch = (R2 / 4.0).atan().to_degrees();
    let walls = [
        Wall {
            overhang: 0.003,
            ..point((0.0, 0.0), (1.0, -1.0), pitch)
        },
        wall((0.0, 0.0), (4.0, 0.0), Some(45.0)),
        wall((4.0, 0.0), (4.0, 4.0), None),
        wall((4.0, 4.0), (0.0, 4.0), None),
        wall((0.0, 4.0), (0.0, 0.0), Some(45.0)),
    ];
    for (deg, area) in areas_in_every_pose(&walls) {
        close(&format!("area at {deg}"), area, 40.0 / 3.0 * R2);
    }
}

/// An L with a wall without length at `(5, 3)` that runs on 0.29 degrees
/// off the line of the wall before it, with its eave 3 m higher and its
/// overhang typed 0.699 for the 0.7 that reaches the corner of the eave
/// lines beside it. Two of the three eave lines are all but parallel, so
/// where they cross is known two hundred times worse than they are; the
/// roof is the same in every pose all the same (MODEL-012).
#[test]
fn a_plane_from_a_corner_of_lines_all_but_parallel_does_not_depend_on_the_pose() {
    let e = |a, b, pitch: f64, from: f64, overhang: f64| Wall {
        profile: eave(pitch, from),
        overhang,
        ..wall(a, b, Some(pitch))
    };
    let g = |a, b, overhang: f64| Wall {
        overhang,
        ..wall(a, b, None)
    };
    let walls = [
        e((0.0, 0.0), (9.0, 0.0), 45.0, 0.0, 0.0),
        g((9.0, 0.0), (9.0, 3.0), 0.3),
        e((9.0, 3.0), (5.0, 3.0), 30.0, 0.0, 0.7),
        Wall {
            direction: Some(V2::new(-1.0, 0.00504164)),
            ..e((5.0, 3.0), (5.0, 3.0), 50.0, 3.0, 0.699)
        },
        g((5.0, 3.0), (5.0, 6.0), 0.0),
        e((5.0, 6.0), (0.0, 6.0), 30.0, 0.0, 0.0),
        g((0.0, 6.0), (0.0, 0.0), 0.7),
    ];
    let all = areas_in_every_pose(&walls);
    let first = all[0].1;
    for (deg, area) in all {
        close(&format!("area at {deg}"), area, first);
    }
}

/// A wing's plane from a point beside a lower eave (MODEL-021,
/// MODEL-017), all at 45 degrees with overhangs of 1: the east wall on
/// `x = 10` from `y = 0` to 4 with its eave at 0 (plane `z = 11 - x`), at
/// `(10, 4)` a wall without length running east with its eave at 2 (eave
/// line `y = 3`, plane `z = y - 1`), a wall of 0.2·√2 on to the
/// north-east (eave line `y = x - 6 - √2`), and a wall north along
/// `x = 10.2` to `y = 13` (plane `z = 13.2 - x`), these two with their
/// eaves at 2 as well. Gables on `y = 13`, `x = 0` and `y = 0`.
///
/// The eave of the plane from the point lies on `y = 3` from `x = 9`,
/// where the lower plane has risen to 2, to the eave of the short wall at
/// `x = 9 + √2`: `√2`, though the three eave lines moved out alike leave
/// it no side (the lower eave on `x = 11` meets the short wall's at
/// `y = 5 - √2`, north of it). The short wall's eave runs on to
/// `x = 11.2`, `2.2·√2 - 2`, the north wall's from `y = 5.2 - √2` to 13,
/// and the lower eave is 4 long: it ends square at the end of its wall.
///
/// The lower plane meets the plane from the point in a valley along
/// `x + y = 12` from `(9, 3, 2)` to the west gable at `(0, 12, 11)`,
/// `9·√3`, and runs on under that plane's overhang to its wall line
/// `y = 4`, from `(11, 4, 0)` to `(8, 4, 3)`, where it is under the plane:
/// `3·√2`.
///
/// The three upper planes meet in hips: from the two eave corners, both
/// rising `t = (2.2 - √2) / (2 - √2)` to the point where the short wall's
/// plane ends, `t·√(5 - 2·√2)` each, and from there along `x + y = 14.2`
/// to the north gable, `(10 - t)·√3`.
#[test]
fn a_plane_from_a_point_above_a_lower_eave_has_its_eave_where_the_lower_plane_has_risen() {
    let e = |a, b, from: f64| Wall {
        profile: eave(45.0, from),
        overhang: 1.0,
        ..wall(a, b, Some(45.0))
    };
    let walls = [
        e((10.0, 0.0), (10.0, 4.0), 0.0),
        Wall {
            profile: eave(45.0, 2.0),
            overhang: 1.0,
            ..point((10.0, 4.0), (1.0, 0.0), 45.0)
        },
        e((10.0, 4.0), (10.2, 4.2), 2.0),
        e((10.2, 4.2), (10.2, 13.0), 2.0),
        wall((10.2, 13.0), (0.0, 13.0), None),
        wall((0.0, 13.0), (0.0, 0.0), None),
        wall((0.0, 0.0), (10.0, 0.0), None),
    ];
    let r = roof(&walls).unwrap();
    let r3 = 3f64.sqrt();
    let t = (2.2 - R2) / (2.0 - R2);
    close(
        "T",
        r.length(Eave),
        4.0 + R2 + (2.2 * R2 - 2.0) + (7.8 + R2),
    );
    close("K", r.length(Valley), 9.0 * r3);
    close("WS", r.length(WallValley), 3.0 * R2);
    close(
        "G",
        r.length(Hip),
        2.0 * t * (5.0 - 2.0 * R2).sqrt() + (10.0 - t) * r3,
    );
    close("F", r.length(Ridge), 0.0);
}

/// A house 10 by 6 with eaves all round at 45 degrees from 2 and
/// overhangs of 0.5, and at its corner `(10, 0)` a wall without length
/// that runs to the south-west with its eave at 3: its plane rises to the
/// south-east, out of the house. Its side can only shrink, so it carries
/// no plane (MODEL-021) although its eave is the higher one beside lower
/// eaves: the roof is the hip roof of the eave outline, 11 by 7 in plan.
#[test]
fn a_higher_plane_from_a_point_that_rises_out_of_the_house_is_no_plane() {
    let e = |a, b| Wall {
        profile: eave(45.0, 2.0),
        overhang: 0.5,
        ..wall(a, b, Some(45.0))
    };
    let d = 225f64.to_radians();
    let walls = [
        e((0.0, 0.0), (10.0, 0.0)),
        Wall {
            profile: eave(45.0, 3.0),
            overhang: 0.5,
            ..point((10.0, 0.0), (d.cos(), d.sin()), 45.0)
        },
        e((10.0, 0.0), (10.0, 6.0)),
        e((10.0, 6.0), (0.0, 6.0)),
        e((0.0, 6.0), (0.0, 0.0)),
    ];
    let r = roof(&walls).unwrap();
    close("area", r.area(), 77.0 * R2);
    close("T", r.length(Eave), 36.0);
}

/// A house of 16 by 10 (eaves south and north at 45 degrees from height
/// 3 with an overhang of 1, gables without one) with a wing on its north
/// side, `x` 6 to 10 up to `y = 18` (eaves from height 2 with an overhang
/// of 0.5, a gable with 0.5 at `y = 18`). The house's north plane,
/// `z = 3 + (11 - y)`, is carried down between the wing's stubs by walls
/// without length; the east one stands `d` further north and that much
/// lower, on the same plane, so its eave is `d` below the wing's.
fn tongue(d: f64) -> Roof {
    let w = |a: (f64, f64), b: (f64, f64), pitch: Option<f64>, z: f64, o: f64| Wall {
        overhang: o,
        ..wall_at(a, b, pitch, z)
    };
    let e = Some(45.0);
    let mut east = point((10.0, 12.0 + d), (-1.0, 0.0), 45.0);
    east.profile = eave(45.0, 2.0 - d);
    let mut west = point((6.0, 12.0), (-1.0, 0.0), 45.0);
    west.profile = eave(45.0, 2.0);
    roof(&[
        w((0.0, 0.0), (16.0, 0.0), e, 3.0, 1.0),
        w((16.0, 0.0), (16.0, 10.0), None, 0.0, 0.0),
        w((16.0, 10.0), (10.0, 10.0), e, 3.0, 1.0),
        w((10.0, 10.0), (10.0, 12.0 + d), None, 0.0, 0.5),
        east,
        w((10.0, 12.0 + d), (10.0, 18.0), e, 2.0, 0.5),
        w((10.0, 18.0), (6.0, 18.0), None, 0.0, 0.5),
        w((6.0, 18.0), (6.0, 12.0), e, 2.0, 0.5),
        west,
        w((6.0, 12.0), (6.0, 10.0), None, 0.0, 0.5),
        w((6.0, 10.0), (0.0, 10.0), e, 3.0, 1.0),
        w((0.0, 10.0), (0.0, 0.0), None, 0.0, 0.0),
    ])
    .unwrap()
}

/// MODEL-017: an eave no more than `DRAWN_EPS` below another is no lower
/// roof under its overhang. On the house of `tongue` the wing's ridge
/// over `x = 8` at 4.5 meets the north plane at `y = 9.5`, and the valleys
/// run there from `(10.5, 12, 2)` and `(5.5, 12, 2)`: `2.5 * sqrt(3)`
/// each. Eaves 16 south, twice 5.5 north, twice 6.5 on the wing: 40.
/// Ridges 16 and from `y = 9.5` to 18.5: 25. Plan 16 by 12 and 5 by 7.5:
/// area `229.5 * sqrt(2)`. No plane ends on a wall.
///
/// With the east point 2 mm further north and lower, the same plane, the
/// wing's east eave starts 2 mm above the north plane's corner: the same
/// roof to millimetres, not an eave of 0.5 m under the wing's overhang
/// and an abutment on its wall.
#[test]
fn an_eave_millimetres_below_another_is_no_lower_roof_under_its_overhang() {
    for (d, tol) in [(0.0, 1e-9), (2e-3, 1e-2)] {
        let r = tongue(d);
        let near = |what: &str, got: f64, want: f64| {
            assert!(
                (got - want).abs() <= tol,
                "d = {d}: {what} = {got:.6}, want {want:.6}"
            );
        };
        near("valleys", r.length(Valley), 5.0 * 3f64.sqrt());
        near("eaves", r.length(Eave), 40.0);
        near("ridges", r.length(Ridge), 25.0);
        near("area", r.area(), 229.5 * R2);
        near("abutments", r.length(WallValley), 0.0);
        near("shed tops", r.length(ShedTop), 0.0);
    }
}
