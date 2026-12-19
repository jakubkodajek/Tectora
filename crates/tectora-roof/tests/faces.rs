//! MODEL-014: where pieces of one plane are joined into one face, a corner
//! that stands out of the line between its neighbours by less than a
//! sliver (a triangle of at most `BESIDE_EPS²` = 1e-8 m², here a notch of
//! depth `d` across a side of width `w`, area `w * d / 2`) is no corner of
//! the face; a deeper notch stays.

use tectora_roof::V2;
use tectora_roof::faces::union;

/// Two strips of a 0.01 m wide, 1 m long face, split along `x = 0.005`;
/// the end of the split lies `d` below the top side, so the joined
/// outline has a notch of depth `d` across the width 0.01 there.
fn halves(d: f64) -> [Vec<V2>; 2] {
    let notch = V2::new(0.005, 1.0 - d);
    [
        vec![
            V2::new(0.0, 0.0),
            V2::new(0.005, 0.0),
            notch,
            V2::new(0.0, 1.0),
        ],
        vec![
            V2::new(0.005, 0.0),
            V2::new(0.01, 0.0),
            V2::new(0.01, 1.0),
            notch,
        ],
    ]
}

fn has_notch(rings: &[Vec<V2>], d: f64) -> bool {
    rings
        .iter()
        .flatten()
        .any(|p| (p.x - 0.005).abs() < 1e-12 && (p.y - (1.0 - d)).abs() < 1e-12)
}

#[test]
fn a_notch_of_a_sliver_goes_from_the_joined_outline() {
    // 0.01 * 1.5e-6 / 2 = 7.5e-9 m², under 1e-8: the notch goes and the
    // face is the four corners of the strip. Its depth is more than the
    // distance at which two corners are one (1.6e-6 m from the corner
    // beside it is 0.005 m) and its sides turn by more than a straight
    // line allows (cross 0.01 * 1.5e-6 = 1.5e-8 against 1e-7 * 0.01 =
    // 1e-9), so only the sliver rule takes it out.
    let d = 1.5e-6;
    let rings = union(&halves(d)).expect("two strips side by side join");
    assert_eq!(rings.len(), 1, "{rings:?}");
    assert!(!has_notch(&rings, d), "{rings:?}");
    assert_eq!(rings[0].len(), 4, "{rings:?}");
}

#[test]
fn a_notch_deeper_than_a_sliver_stays_in_the_joined_outline() {
    // 0.01 * 2.5e-6 / 2 = 1.25e-8 m², over 1e-8: the notch is a corner.
    let d = 2.5e-6;
    let rings = union(&halves(d)).expect("two strips side by side join");
    assert_eq!(rings.len(), 1, "{rings:?}");
    assert!(has_notch(&rings, d), "{rings:?}");
    assert_eq!(rings[0].len(), 5, "{rings:?}");
}
