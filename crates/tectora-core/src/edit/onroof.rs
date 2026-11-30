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
//! along the eave and verge lines, and up to hairline gaps: the facets of a
//! curved roof (apse, rounded corner, many-sided cone) do not share their
//! apex exactly (up to 0.8 mm), so the union of the faces has slivers
//! between them; a piece of the object off the roof thinner than
//! [`MIN_WIDTH`] (the core's 2 cm point tolerance) is such a gap, not an
//! edge. A tower's shaft is not roof: an object within it is off the roof.
//! A dormer is judged against the towers' shafts only (Jakub, 2026-11-30,
//! audit r22 UX-2102): a new or moved dormer whose calculated roof runs
//! into a shaft is refused; one the job already has keeps calculating with
//! the `objects_overlap` warning.
//! Only what a write introduces is judged:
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

/// Width below which a piece of an object off the roof is a gap between
/// faces, m (the core's point tolerance, 2 cm). An object past the eave or
/// verge by less than this is on the roof.
pub const MIN_WIDTH: f64 = 0.02;

/// A window, chimney or opening a write would put (partly) off the roof.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OffRoof {
    #[serde(flatten)]
    pub item: ItemRef,
    /// The part of its plan area off the roof, m².
    pub off_area: f64,
    /// The tower whose shaft the object stands in, when that is why it is
    /// off the roof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tower: Option<usize>,
}

/// The area of the pieces of `m` that are wider than [`MIN_WIDTH`]: a
/// piece's mean width is twice its area over its perimeter.
fn solid_area(m: &MultiPolygon<f64>) -> f64 {
    let ring = |r: &geo::LineString<f64>| -> f64 {
        r.0.windows(2)
            .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
            .sum()
    };
    m.0.iter()
        .map(|poly| {
            let area = poly.unsigned_area();
            let perimeter = ring(poly.exterior()) + poly.interiors().iter().map(ring).sum::<f64>();
            if perimeter > 0.0 && 2.0 * area / perimeter >= MIN_WIDTH {
                area
            } else {
                0.0
            }
        })
        .sum()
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
    add(ItemKind::Dormer, after.dormers.len(), &|i| {
        before.is_some_and(|b| b.dormers.contains(&after.dormers[i]))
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

/// The plan of dormer `index` of `project` as the calculation gives it
/// (its faces, and its outline where the producer keeps one), calculated
/// with the walls and this dormer alone; empty when it does not exist or
/// is not calculated.
fn dormer_plan(project: &Project, index: usize) -> Vec<Vec<crate::geom::Point2>> {
    let Some(d) = project.dormers.get(index) else {
        return Vec::new();
    };
    let mut alone = project.clone();
    alone.dormers = vec![d.clone()];
    alone.towers.clear();
    alone.windows.clear();
    alone.chimneys.clear();
    alone.roof_openings.clear();
    let geos = crate::openings::generate_project(&alone);
    geos.iter()
        .flat_map(|g| {
            (g.faces.iter())
                .filter(|f| f.edge == usize::MAX && f.pitch_deg < 89.9 && f.polygon.len() >= 3)
                .map(|f| {
                    (f.polygon.iter())
                        .map(|q| crate::geom::Point2::new(q[0], q[1]))
                        .collect::<Vec<_>>()
                })
                .chain(g.footprints.iter().cloned())
        })
        .filter(|s| s.len() >= 3 && s.iter().all(|p| p.x.is_finite() && p.y.is_finite()))
        .collect()
}

/// The tower whose shaft dormer `index` of `project` runs into, with the
/// plan area they share (m²): `None` when the job has no tower or the
/// dormer stays clear of every shaft (up to [`SLACK`] and hairline
/// pieces, as for the other objects).
pub fn dormer_in_shaft(project: &Project, index: usize) -> Option<(usize, f64)> {
    let shafts: Vec<(usize, MultiPolygon<f64>)> = (project.towers.iter().enumerate())
        .filter(|(_, t)| t.problems().is_empty())
        .filter_map(|(i, t)| {
            let fp = t.footprint();
            (fp.len() >= 3).then(|| (i, MultiPolygon::new(vec![to_geo(&fp)])))
        })
        .collect();
    if shafts.is_empty() {
        return None;
    }
    let mut dormer = MultiPolygon::<f64>::new(Vec::new());
    for s in dormer_plan(project, index) {
        dormer = dormer.union(&MultiPolygon::new(vec![to_geo(&s)]));
    }
    shafts.into_iter().find_map(|(i, s)| {
        let shared = solid_area(&dormer.intersection(&s));
        (shared > SLACK).then_some((i, shared))
    })
}

/// The first window, chimney or roof opening that the write from `before`
/// to `after` puts (partly) off the calculated roof (see the module), or
/// the first dormer it puts into a tower's shaft, or `None`. `before` is
/// `None` for a new job: then every object is judged.
pub fn object_off_roof(before: Option<&Project>, after: &Project) -> Option<OffRoof> {
    let mut judged = introduced(before, after);
    // Dormers against the shafts only, before the roof is calculated for
    // the others (each a calculation of its own, only in a job with towers).
    let dormers: Vec<ItemRef> = judged
        .iter()
        .copied()
        .filter(|it| it.kind == ItemKind::Dormer)
        .collect();
    judged.retain(|it| it.kind != ItemKind::Dormer);
    if !after.towers.is_empty() {
        for item in dormers {
            if let Some((tower, off_area)) = dormer_in_shaft(after, item.index) {
                return Some(OffRoof {
                    item,
                    off_area,
                    tower: Some(tower),
                });
            }
        }
    }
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
    let shafts: Vec<(usize, MultiPolygon<f64>)> = after
        .towers
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let fp = t.footprint();
            (fp.len() >= 3).then(|| (i, MultiPolygon::new(vec![to_geo(&fp)])))
        })
        .collect();
    for (_, s) in &shafts {
        roof = roof.difference(s);
    }
    judged.into_iter().find_map(|item| {
        let pts = outline(after, &bare, item)?;
        if pts.len() < 3 {
            return None;
        }
        let obj = MultiPolygon::new(vec![to_geo(&pts)]);
        let off = obj.difference(&roof);
        let off_area = solid_area(&off);
        (off_area > SLACK).then(|| OffRoof {
            item,
            off_area,
            tower: shafts
                .iter()
                .find(|(_, s)| off.intersection(s).unsigned_area() > SLACK)
                .map(|&(i, _)| i),
        })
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
    if off.item.kind == ItemKind::Dormer {
        return Err(format!(
            "object_off_roof: dormer {} would run {:.2} m² into the shaft of tower {}; a dormer must stay clear of a tower's shaft: move it or make it narrower",
            off.item.index,
            off.off_area,
            off.tower.unwrap_or(0)
        ));
    }
    let what = match off.item.kind {
        ItemKind::Window => "roof window",
        ItemKind::Chimney => "chimney",
        _ => "roof opening",
    };
    let within = off
        .tower
        .map(|t| format!(" (inside the shaft of tower {t})"))
        .unwrap_or_default();
    Err(format!(
        "object_off_roof: {what} {} would lie {:.2} m² off the roof{within}; place it within the roof's outline",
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

    fn example(id: &str) -> Project {
        crate::examples::find(id).expect("example").project()
    }

    fn window(x: f64, y: f64) -> RoofWindow {
        RoofWindow {
            x,
            y,
            width: 0.78,
            height: 1.18,
        }
    }

    /// The 12 x 8 hip roof with its east wall bent into an apse of 4 m: the
    /// facets do not share their apex, the union of the faces has slivers
    /// (review 2026-11-28 MATH-001).
    fn apse() -> Project {
        let mut p = example("hip");
        crate::edit::arcs::bend_wall(&mut p.parts[0], 1, 4.0, None).expect("apse");
        p
    }

    #[test]
    fn objects_wholly_on_a_curved_roof_are_not_refused_for_a_hairline_gap() {
        let before = apse();
        let (mut chimneys, mut windows) = (0, 0);
        for i in 0..8 {
            for j in -7..8 {
                let (x, y) = (12.3 + f64::from(i) * 0.4, 4.0 + f64::from(j) * 0.4 - 0.3);
                let far = [(0.0, 0.0), (0.6, 0.0), (0.0, 0.6), (0.6, 0.6)]
                    .iter()
                    .map(|(dx, dy)| (x + dx - 12.0).hypot(y + dy - 4.0))
                    .fold(0.0, f64::max);
                if far >= 3.6 {
                    continue;
                }
                let mut p = before.clone();
                p.chimneys.push(square(x, y, 0.6));
                assert_eq!(object_off_roof(Some(&before), &p), None, "chimney {x} {y}");
                chimneys += 1;
                let mut p = before.clone();
                p.windows.push(window(x, y));
                assert_eq!(object_off_roof(Some(&before), &p), None, "window {x} {y}");
                windows += 1;
            }
        }
        assert!(chimneys > 40 && windows > 40);
    }

    #[test]
    fn a_rounded_corner_takes_objects_and_the_eave_still_refuses() {
        let mut before = example("hip");
        crate::edit::arcs::round_corner(&mut before.parts[0], 1, 2.0, None).expect("corner");
        for (x, y) in [(10.5, 0.9), (10.2, 0.6), (10.8, 1.2), (9.6, 1.5)] {
            let mut p = before.clone();
            p.chimneys.push(square(x, y, 0.6));
            assert_eq!(object_off_roof(Some(&before), &p), None, "{x} {y}");
        }
        // Past the eave of the straight south side (-0.5 m): 0.3 m off.
        let mut p = before.clone();
        p.chimneys.push(square(5.0, -0.8, 0.6));
        let off = object_off_roof(Some(&before), &p).expect("refused");
        assert!((off.off_area - 0.18).abs() < 1e-3, "{}", off.off_area);
        // And past the curved eave of the apse.
        let apse = apse();
        let mut p = apse.clone();
        p.chimneys.push(square(16.2, 3.7, 0.6));
        assert!(object_off_roof(Some(&apse), &p).is_some());
    }

    #[test]
    fn a_hip_and_an_l_judge_across_their_hips_and_valley() {
        let hip = example("hip");
        let mut p = hip.clone();
        // On the hip line from the corner and across the south-east hip.
        p.chimneys.push(square(0.3, 0.3, 0.6));
        p.chimneys.push(square(11.0, 0.6, 0.6));
        p.windows.push(window(6.0, 3.7));
        assert_eq!(object_off_roof(Some(&hip), &p), None);
        p.chimneys.push(square(12.3, -0.3, 0.6));
        let off = object_off_roof(Some(&hip), &p).expect("refused at the corner");
        assert_eq!(off.item.index, 2);
        assert!((off.off_area - 0.09 * 3.0).abs() < 0.2, "{}", off.off_area);

        let l = example("l-shape");
        let mut p = l.clone();
        // Across the valley at the inner corner (7, 7), and the far wing.
        p.chimneys.push(square(6.7, 6.7, 0.6));
        p.chimneys.push(square(3.0, 11.0, 0.6));
        assert_eq!(object_off_roof(Some(&l), &p), None);
        // The notch of the L (x > 7.5, y > 7.5) is no roof.
        p.chimneys.push(square(9.0, 9.0, 0.6));
        let off = object_off_roof(Some(&l), &p).expect("refused in the notch");
        assert_eq!(off.item.index, 2);
        assert!((off.off_area - 0.36).abs() < 1e-3, "{}", off.off_area);
    }

    #[test]
    fn a_roof_that_does_not_calculate_judges_nothing_even_with_an_object_far_off() {
        let mut p = gable();
        // Two walls: no closed loop, the core ends with an error.
        p.parts[0].edges.truncate(2);
        p.chimneys.push(square(50.0, 50.0, 1.0));
        assert_eq!(object_off_roof(None, &p), None);
        assert_eq!(check_objects_write(None, &p), Ok(()));
    }

    /// Audit r22 TEST-2103 (mutant N01): a chimney 5 cm past the eave of
    /// the gable example (eave line at y = -0.5) is off the roof; 1 cm past
    /// is the tolerated rounding.
    #[test]
    fn a_chimney_five_centimetres_over_the_eave_is_off_the_roof() {
        let before = gable();
        let sq = |y: f64| Chimney {
            corners: vec![
                Point2::new(3.0, y),
                Point2::new(4.0, y),
                Point2::new(4.0, y + 1.0),
                Point2::new(3.0, y + 1.0),
            ],
            height: 9.0,
        };
        let mut p = before.clone();
        p.chimneys.push(sq(-0.55));
        let off = object_off_roof(Some(&before), &p).expect("5 cm over the eave is refused");
        assert!((off.off_area - 0.05).abs() < 1e-3, "{}", off.off_area);
        p.chimneys[0] = sq(-0.51);
        assert_eq!(object_off_roof(Some(&before), &p), None);
    }

    /// The 10 x 8 m hip roof, 40°, eave 3 m, with a square tower 2 m at
    /// (5, 1.6) (shaft y 0.6 to 2.6) and a gable dormer 1.6 m wide whose
    /// front wall stands at y = 0.3 starting at `x`.
    fn tower_and_dormer(x: f64) -> (Project, Project) {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let edge = |x: f64, y: f64| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.0);
        let mut before = Project::new("Tower");
        before.parts.push(crate::model::RoofPart::new(
            "House",
            vec![
                edge(0.0, 0.0),
                edge(10.0, 0.0),
                edge(10.0, 8.0),
                edge(0.0, 8.0),
            ],
        ));
        before.towers.push(crate::tower::Tower::pyramid(
            Point2::new(5.0, 1.6),
            2.0,
            8.0,
            3.0,
        ));
        let mut after = before.clone();
        let mut d = default_params(DormerKind::Gable, Point2::new(x, 0.3), 0.0, 4.26);
        d.width = 1.6;
        after.dormers.push(build_dormer(&d));
        (before, after)
    }

    /// Audit r22 UX-2102 (Jakub, 2026-11-30: refused, not warned): a new
    /// dormer whose roof runs into a tower's shaft is refused with the
    /// tower named, though its front wall stands in front of the shaft; the
    /// same dormer beside the shaft is not, and one the job already has
    /// stays.
    #[test]
    fn a_dormer_running_into_a_towers_shaft_is_refused() {
        let (before, after) = tower_and_dormer(4.2);
        let off = object_off_roof(Some(&before), &after).expect("refused");
        assert_eq!(off.item.kind, ItemKind::Dormer);
        assert_eq!(off.tower, Some(0));
        assert!(off.off_area > 0.01, "{}", off.off_area);
        let e = check_objects_write(Some(&before), &after).unwrap_err();
        assert!(e.starts_with("object_off_roof: dormer 0"), "{e}");
        assert!(e.contains("tower 0"), "{e}");
        // Already in the job: other edits go on.
        let mut later = after.clone();
        later.parts[0].edges[0].pitch_deg = 42.0;
        assert_eq!(object_off_roof(Some(&after), &later), None);
        // Beside the shaft.
        let (before, after) = tower_and_dormer(0.8);
        assert_eq!(object_off_roof(Some(&before), &after), None);
        // Without the tower nothing is judged for a dormer.
        let mut bare = after.clone();
        bare.towers.clear();
        let mut none = before.clone();
        none.towers.clear();
        assert_eq!(object_off_roof(Some(&none), &bare), None);
    }

    #[test]
    fn an_object_in_a_towers_shaft_is_off_the_roof_and_the_message_names_the_tower() {
        let mut before = gable();
        before.towers.push(crate::tower::Tower::pyramid(
            Point2::new(6.0, 2.0),
            2.0,
            4.0,
            2.0,
        ));
        let mut p = before.clone();
        p.chimneys.push(square(5.8, 1.8, 0.4));
        let off = object_off_roof(Some(&before), &p).expect("in the shaft");
        assert_eq!(off.tower, Some(0));
        assert!((off.off_area - 0.16).abs() < 1e-3, "{}", off.off_area);
        let e = check_objects_write(Some(&before), &p).unwrap_err();
        assert!(e.starts_with("object_off_roof: chimney 0"), "{e}");
        assert!(e.contains("tower 0"), "{e}");
        // Half in, half out of the shaft.
        p.chimneys[0] = square(6.8, 1.6, 0.6);
        assert!(object_off_roof(Some(&before), &p).is_some());
        // Beside the shaft is roof.
        p.chimneys[0] = square(8.0, 1.6, 0.6);
        assert_eq!(object_off_roof(Some(&before), &p), None);
    }
}
