//! Roof windows, chimneys and roof openings stay on the roof (Jakub,
//! 2026-11-28: "a window and similar things must not go outside the roof").
//!
//! [no source: Tectora's own editor rule; DACAD accepts such objects and
//! the core reports one wholly off the roof with `WindowOffRoof`,
//! `ChimneyOffRoof` or `OpeningOffRoof`.] The roof results are unchanged:
//! this only refuses an edit that would put an object (partly) beyond the
//! calculated roof, in the editor and in every MCP write alike.
//!
//! An object is on the roof when its plan outline lies within the plan of
//! the bare roof's faces (the calculated roof without dormers, chimneys,
//! openings and windows, overhangs included), up to [`SLACK`] for rounding
//! along the eave and verge lines. Only what a write introduces is judged:
//! an object that the job already had as it is stays, even when a later
//! change of the walls leaves it off the roof (the warning says so), and a
//! roof that is not calculated, or calculated with an error, judges nothing.

use geo::{Area, BooleanOps, MultiPolygon};
use serde::Serialize;

use super::position::{bare_roof, outline};
use super::transform::{ItemKind, ItemRef};
use crate::check::to_geo;
use crate::model::Project;

/// Plan area of an object that may lie beyond the roof's outline, m²
/// (1 cm²: the rounding of a corner placed on the eave or a verge).
pub const SLACK: f64 = 1e-4;

/// A window, chimney or opening a write would put (partly) off the roof.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OffRoof {
    #[serde(flatten)]
    pub item: ItemRef,
    /// The part of its plan area off the roof, m².
    pub off_area: f64,
}

/// The objects of `after` that `before` did not have where they are: new
/// ones and moved or reshaped ones (compared by their plan, so a deletion
/// that shifts the list does not count as a change of the ones after it,
/// and a chimney's new top height is no move).
fn introduced(before: Option<&Project>, after: &Project) -> Vec<ItemRef> {
    let mut out = Vec::new();
    let mut add = |kind: ItemKind, n: usize, had: &dyn Fn(usize) -> bool| {
        out.extend(
            (0..n)
                .filter(|&i| !had(i))
                .map(|index| ItemRef { kind, index }),
        );
    };
    add(ItemKind::Window, after.windows.len(), &|i| {
        before.is_some_and(|b| b.windows.contains(&after.windows[i]))
    });
    add(ItemKind::Chimney, after.chimneys.len(), &|i| {
        before.is_some_and(|b| {
            b.chimneys
                .iter()
                .any(|c| c.corners == after.chimneys[i].corners)
        })
    });
    add(ItemKind::RoofOpening, after.roof_openings.len(), &|i| {
        before.is_some_and(|b| {
            b.roof_openings
                .iter()
                .any(|c| c.corners == after.roof_openings[i].corners)
        })
    });
    out
}

/// The first window, chimney or roof opening that the write from `before`
/// to `after` puts (partly) off the calculated roof (see the module), or
/// `None`. `before` is `None` for a new job: then every object is judged.
pub fn object_off_roof(before: Option<&Project>, after: &Project) -> Option<OffRoof> {
    let judged = introduced(before, after);
    if judged.is_empty() {
        return None;
    }
    let bare = bare_roof(after);
    if bare.is_empty() || bare.iter().any(|g| g.error.is_some()) {
        return None;
    }
    let mut roof = MultiPolygon::<f64>::new(Vec::new());
    for f in bare.iter().flat_map(|g| &g.faces) {
        if f.polygon.len() < 3 {
            continue;
        }
        let plan: Vec<_> = f
            .polygon
            .iter()
            .map(|q| crate::geom::Point2::new(q[0], q[1]))
            .collect();
        roof = roof.union(&MultiPolygon::new(vec![to_geo(&plan)]));
    }
    if roof.unsigned_area() <= 0.0 {
        return None;
    }
    judged.into_iter().find_map(|item| {
        let pts = outline(after, &bare, item)?;
        if pts.len() < 3 {
            return None;
        }
        let obj = MultiPolygon::new(vec![to_geo(&pts)]);
        let off_area = obj.difference(&roof).unsigned_area();
        (off_area > SLACK).then_some(OffRoof { item, off_area })
    })
}

/// [`object_off_roof`] as a refusal for a write (MCP `commit`, the app's
/// save), with the object named as the MCP tools name it.
pub fn check_objects_write(before: Option<&Project>, after: &Project) -> Result<(), String> {
    let Some(off) = crate::model::guarded(|| object_off_roof(before, after))
        .ok()
        .flatten()
    else {
        return Ok(());
    };
    let what = match off.item.kind {
        ItemKind::Window => "roof window",
        ItemKind::Chimney => "chimney",
        _ => "roof opening",
    };
    Err(format!(
        "object_off_roof: {what} {} would lie {:.2} m² off the roof; place it within the roof's outline",
        off.item.index, off.off_area
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point2;
    use crate::model::{Chimney, RoofWindow};

    /// The 12 x 8 m gable example, 40°, 0.5 m overhang: the roof's plan runs
    /// from x = -0.5 to 12.5 and y = -0.5 to 8.5.
    fn gable() -> Project {
        crate::examples::find("gable")
            .expect("gable example")
            .project()
    }

    fn square(x: f64, y: f64, s: f64) -> Chimney {
        Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + s, y),
                Point2::new(x + s, y + s),
                Point2::new(x, y + s),
            ],
            height: 9.0,
        }
    }

    #[test]
    fn an_object_within_the_roof_passes_one_across_its_edge_is_refused() {
        let before = gable();
        let mut p = before.clone();
        p.chimneys.push(square(8.0, 5.5, 0.6));
        assert_eq!(object_off_roof(Some(&before), &p), None);
        // Across the verge at x = 12.5: 0.3 x 0.6 m off.
        p.chimneys[0] = square(12.2, 5.5, 0.6);
        let off = object_off_roof(Some(&before), &p).expect("refused");
        assert_eq!(
            off.item,
            ItemRef {
                kind: ItemKind::Chimney,
                index: 0
            }
        );
        assert!((off.off_area - 0.18).abs() < 1e-3, "{}", off.off_area);
        assert!(
            check_objects_write(Some(&before), &p)
                .unwrap_err()
                .starts_with("object_off_roof")
        );
    }

    #[test]
    fn windows_and_openings_are_judged_by_their_outline_in_the_face() {
        let before = gable();
        let mut p = before.clone();
        p.windows.push(RoofWindow {
            x: 3.0,
            y: 1.5,
            width: 0.78,
            height: 1.18,
        });
        assert_eq!(object_off_roof(Some(&before), &p), None);
        // Its right side beyond the verge.
        p.windows[0].x = 12.0;
        assert_eq!(
            object_off_roof(Some(&before), &p).map(|o| o.item.kind),
            Some(ItemKind::Window)
        );
        p.windows[0].x = 3.0;
        // Wholly outside the building.
        p.roof_openings.push(square(20.0, 20.0, 1.0));
        assert_eq!(
            object_off_roof(Some(&before), &p).map(|o| o.item),
            Some(ItemRef {
                kind: ItemKind::RoofOpening,
                index: 0
            })
        );
    }

    #[test]
    fn only_what_the_write_introduces_is_judged() {
        let mut had = gable();
        had.chimneys.push(square(20.0, 20.0, 1.0));
        // A job that already has an object off the roof stays editable,
        // also that object's top height.
        let mut p = had.clone();
        p.parts[0].edges[0].pitch_deg = 35.0;
        p.chimneys[0].height = 12.0;
        assert_eq!(object_off_roof(Some(&had), &p), None);
        // Moving it further is judged.
        p.chimneys[0] = square(21.0, 20.0, 1.0);
        assert!(object_off_roof(Some(&had), &p).is_some());
        // Deleting an object before it does not make it new.
        let mut two = gable();
        two.chimneys = vec![square(8.0, 5.5, 0.6), square(20.0, 20.0, 1.0)];
        let mut fewer = two.clone();
        fewer.chimneys.remove(0);
        assert_eq!(object_off_roof(Some(&two), &fewer), None);
        // A new job is judged whole.
        assert!(object_off_roof(None, &had).is_some());
    }

    #[test]
    fn a_job_without_a_calculated_roof_judges_nothing() {
        let mut p = gable();
        p.parts.clear();
        p.chimneys.push(square(8.0, 5.5, 0.6));
        assert_eq!(object_off_roof(None, &p), None);
    }

    #[test]
    fn a_corner_exactly_on_the_eave_is_on_the_roof() {
        let before = gable();
        let mut p = before.clone();
        p.chimneys.push(square(2.0, -0.5, 0.6));
        assert_eq!(object_off_roof(Some(&before), &p), None);
    }
}
