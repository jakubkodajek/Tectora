//! MODEL-017 where the model has no answer: the roof is refused by name,
//! never returned with a part of the eave outline bare or with a plane
//! that hangs outside it.

mod common;

use common::*;
use tectora_roof::{Knot, Profile, RoofError, roof};

fn refused(pts: &[(f64, f64)], defs: &[(Profile, f64)]) {
    match build(pts, defs) {
        Err(RoofError::NotCovered(what)) => assert!(what.contains("higher eave"), "{what}"),
        Ok(r) => panic!("a roof of {:.4} m²", r.area()),
        Err(e) => panic!("{e:?}"),
    }
}

/// The 15° plane of wall 7 is over wall 5's wall line (x = 6) at 3.75,
/// below that wall's eave at 4: the wall stands above the roof behind it
/// and its overhang has no plane. Returned as a roof it left the corner
/// x 6..6.8, y 8.8..9 of the eave outline bare (review of 2026-12-14).
#[test]
fn a_wall_above_the_roof_behind_it_is_refused() {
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
    refused(&pts, &defs);
}

/// Wall 6's plane would run on past its wall over the roof of wall 5 and
/// out beyond wall 4's eave line (review of 2026-12-14).
#[test]
fn an_overhang_that_leaves_the_eave_outline_is_refused() {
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
    refused(&pts, &defs);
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
