//! Whether a calculated roof stays near its building.
//!
//! A roof face lies over its building's plan: over the eave outline, or a
//! little beside it where DACAD's core draws a hip outside the outline. On
//! some degenerate inputs inside every limit the core still gives faces
//! thousands of kilometres away (a 1 m building of 13 walls with pitches
//! of 2 and 135 degrees: 267 faces out to 2.7e9 m). Such a result is no
//! roof, and the plan checks' polygon operations on it ran out of memory,
//! which aborts the app or the MCP server ([`beyond_reach`]).

use super::*;
use crate::model::Dormer;

/// A face corner farther than this from its building's plan box, beyond
/// the box's own diagonal and the overhangs, makes the roof unusable, m.
const REACH_SLACK: f64 = 1.0;

/// The plan box `[min x, min y, max x, max y]` a roof of `part` with the
/// dormers `dormers` may use: the walls and dormer walls, grown by the
/// largest overhang, then by the box's diagonal and [`REACH_SLACK`]. A
/// sound roof, also one with a hip outside its outline, stays well inside
/// it; `None` for a part with a coordinate that is not finite.
fn reach(part: &RoofPart, dormers: &[Dormer]) -> Option<[f64; 4]> {
    let edges = part
        .edges
        .iter()
        .chain(dormers.iter().flat_map(|d| &d.edges));
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut overhang: f64 = 0.0;
    let corners = edges
        .clone()
        .map(|e| e.start)
        .chain(dormers.iter().map(|d| d.end));
    for p in corners {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    }
    for e in edges {
        overhang = overhang.max(e.overhang.abs());
    }
    let diagonal = (b[2] - b[0]).hypot(b[3] - b[1]);
    let grow = diagonal + overhang + REACH_SLACK;
    let r = [b[0] - grow, b[1] - grow, b[2] + grow, b[3] + grow];
    r.iter().all(|v| v.is_finite()).then_some(r)
}

/// Whether a face of `geo`, the roof of `part` with the dormers `dormers`
/// on the job, has a corner outside the [`reach`] of the building or a
/// coordinate that is not finite.
pub(crate) fn beyond_reach(part: &RoofPart, dormers: &[Dormer], geo: &RoofGeometry) -> bool {
    let corners = geo.faces.iter().flat_map(|f| &f.polygon);
    let Some(r) = reach(part, dormers) else {
        return corners.count() > 0;
    };
    corners.into_iter().any(|p| {
        !(p.iter().all(|v| v.is_finite())
            && p[0] >= r[0]
            && p[1] >= r[1]
            && p[0] <= r[2]
            && p[1] <= r[3])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DEFAULT_MATERIAL, EdgeDef};
    use crate::result::RoofFace;

    fn square(size: f64) -> RoofPart {
        let edge = |x, y| EdgeDef {
            start: Point2::new(x, y),
            pitch_deg: 35.0,
            eave_height: 3.0,
            overhang: 0.5,
            half_hip: None,
            breaks: Vec::new(),
            priority: 0,
            direction_rad: None,
            clad: false,
            source: None,
            material: DEFAULT_MATERIAL,
        };
        RoofPart::new(
            "P",
            vec![
                edge(0.0, 0.0),
                edge(size, 0.0),
                edge(size, size),
                edge(0.0, size),
            ],
        )
    }

    fn with_corner(p: [f64; 3]) -> RoofGeometry {
        RoofGeometry {
            faces: vec![RoofFace {
                edge: 0,
                pitch_deg: 35.0,
                polygon: vec![[0.0, 0.0, 3.0], [1.0, 0.0, 3.0], p],
                area: 1.0,
                deducted: 0.0,
                material: DEFAULT_MATERIAL,
            }],
            ..RoofGeometry::default()
        }
    }

    #[test]
    fn a_hip_a_little_outside_the_outline_is_within_reach() {
        let part = square(10.0);
        assert!(!beyond_reach(&part, &[], &with_corner([-3.0, 12.0, 8.0])));
        assert!(!beyond_reach(
            &part,
            &[],
            &crate::sweep::skeleton::generate(&part)
        ));
    }

    #[test]
    fn a_face_kilometres_from_a_small_building_is_beyond_reach() {
        let part = square(1.0);
        assert!(beyond_reach(&part, &[], &with_corner([3.5e7, 0.0, 3.0])));
        assert!(beyond_reach(&part, &[], &with_corner([0.5, 0.5, f64::NAN])));
    }
}
