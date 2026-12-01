//! Checks of the hand-drawn faces: overlaps, faces over a calculated roof,
//! faces crossing a wall.

use super::*;

/// A hand-drawn face's plan for the overlap checks: polygon, box and plan
/// area. `None` for a face with fewer than three corners, a corner that is
/// not a number, or an outline that crosses itself (it has its own
/// warning, and its plan is no polygon to intersect).
pub(super) type ManualPlan = Option<(Polygon<f64>, [f64; 4], f64)>;

/// `crossing`: [`crate::model::ManualFace::crosses`] of each face.
pub(super) fn manual_plans(project: &crate::Project, crossing: &[bool]) -> Vec<ManualPlan> {
    project
        .manual_faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let finite = f.points.iter().all(|p| p.x.is_finite() && p.y.is_finite());
            if f.points.len() < 3 || !finite || crossing.get(i).copied().unwrap_or(true) {
                return None;
            }
            let area = signed_area(&f.points).abs();
            (area > 0.0).then(|| (to_geo(&f.points), bbox(&f.points), area))
        })
        .collect()
}

/// How much clipping the hand-drawn face checks may do per calculation, in
/// corner pairs compared: far beyond any real job (500 faces of 4 corners
/// on each other are 2 million). A file built to exhaust it (hundreds of
/// stacked faces of hundreds of corners) gets the overlaps found so far,
/// never a refused calculation for the sake of a warning (HUNT-2002).
pub(super) const MANUAL_CLIP_BUDGET: usize = 50_000_000;

/// Corner pairs one clip of `a` with `b` costs against the budget.
pub(super) fn clip_cost(a: &Polygon<f64>, b: &MultiPolygon<f64>) -> usize {
    let m: usize = b.0.iter().map(|p| p.exterior().0.len()).sum();
    a.exterior().0.len().saturating_mul(m.max(1))
}

/// Plan area of `a` ∩ `b`; 0 when the clipper fails on the input.
pub(super) fn shared_plan(a: &Polygon<f64>, b: &MultiPolygon<f64>) -> f64 {
    crate::model::guarded(|| a.intersection(b).unsigned_area())
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// Whether a shared plan area is more than rounding for faces of plan
/// areas `a` and `b`.
pub(super) fn overlaps(shared: f64, a: f64, b: f64) -> bool {
    shared > MANUAL_OVERLAP_TOL && shared > MANUAL_OVERLAP_SHARE * a.min(b)
}

/// [`WarningKind::ManualFacesOverlap`]: one warning per pair of hand-drawn
/// faces lying on each other in plan, on the first face of the pair.
pub(super) fn manual_faces_overlap(plans: &[ManualPlan]) -> Vec<RoofWarning> {
    let mut out = Vec::new();
    let mut budget = MANUAL_CLIP_BUDGET;
    for (i, a) in plans.iter().enumerate() {
        let Some((pa, ba, aa)) = a else { continue };
        for (j, b) in plans.iter().enumerate().skip(i + 1) {
            let Some((pb, bb, ab)) = b else { continue };
            if !boxes_meet(*ba, *bb) {
                continue;
            }
            let other = MultiPolygon::new(vec![pb.clone()]);
            let Some(left) = budget.checked_sub(clip_cost(pa, &other)) else {
                return out;
            };
            budget = left;
            let shared = shared_plan(pa, &other);
            if overlaps(shared, *aa, *ab) {
                out.push(RoofWarning {
                    face: Some(i),
                    other_face: Some(j),
                    ..RoofWarning::new(WarningKind::ManualFacesOverlap, shared)
                });
            }
        }
    }
    out
}

/// [`WarningKind::ManualFaceOverRoof`]: the hand-drawn faces lying in plan
/// over the roof faces of the calculated buildings (their own sloped
/// faces, not dormers, of buildings that calculated).
pub(super) fn manual_faces_over_roof(
    plans: &[ManualPlan],
    geos: &[RoofGeometry],
) -> Vec<RoofWarning> {
    let roof: Vec<(Polygon<f64>, [f64; 4], f64)> = geos
        .iter()
        .filter(|g| g.error.is_none())
        .flat_map(roof_faces)
        .map(|f| {
            let pts = plan(f);
            (to_geo(&pts), bbox(&pts), signed_area(&pts).abs())
        })
        .filter(|(_, _, a)| *a > 0.0 && a.is_finite())
        .collect();
    if roof.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut budget = MANUAL_CLIP_BUDGET;
    for (i, m) in plans.iter().enumerate() {
        let Some((pm, bm, am)) = m else { continue };
        let under: Vec<Polygon<f64>> = roof
            .iter()
            .filter(|(_, b, _)| boxes_meet(*bm, *b))
            .map(|(p, _, _)| p.clone())
            .collect();
        if under.is_empty() {
            continue;
        }
        // The roof faces under it joined first: faces of joined buildings
        // (and a dormer's host) may lie on each other.
        let mut joined = MultiPolygon::new(Vec::new());
        for p in under {
            let Some(left) = budget.checked_sub(clip_cost(&p, &joined)) else {
                return out;
            };
            budget = left;
            let one = MultiPolygon::new(vec![p]);
            if let Ok(u) = crate::model::guarded(|| joined.union(&one)) {
                joined = u;
            }
        }
        let Some(left) = budget.checked_sub(clip_cost(pm, &joined)) else {
            return out;
        };
        budget = left;
        let shared = shared_plan(pm, &joined);
        if overlaps(shared, *am, *am) {
            out.push(RoofWarning {
                face: Some(i),
                ..RoofWarning::new(WarningKind::ManualFaceOverRoof, shared)
            });
        }
    }
    out
}

/// [`WarningKind::ManualFaceCrosses`] of `project`, each on the part
/// nearest to the face's first corner (none without a part).
pub(super) fn manual_faces_crossing(
    project: &crate::Project,
    geos: &[RoofGeometry],
    crossing: &[bool],
) -> Vec<(usize, RoofWarning)> {
    let parts = project.parts.len().min(geos.len());
    project
        .manual_faces
        .iter()
        .enumerate()
        .filter(|(i, _)| crossing.get(*i).copied().unwrap_or(false))
        .filter_map(|(i, f)| {
            let at = f.points[0];
            let part = (0..parts).min_by(|&a, &b| {
                crate::engine::outline_distance(&project.parts[a], at)
                    .total_cmp(&crate::engine::outline_distance(&project.parts[b], at))
            })?;
            Some((
                part,
                RoofWarning {
                    face: Some(i),
                    ..RoofWarning::new(WarningKind::ManualFaceCrosses, 0.0)
                },
            ))
        })
        .collect()
}

/// [`WarningKind::ManualFaceTooFewCorners`] of `project`: each hand-drawn
/// face with fewer than three corners, with the building nearest to its
/// first corner (the first building without a corner; `None` without a
/// building).
pub(super) fn manual_faces_too_few(project: &crate::Project) -> Vec<(Option<usize>, RoofWarning)> {
    (project.manual_faces.iter().enumerate())
        .filter(|(_, f)| f.points.len() < 3)
        .map(|(i, f)| {
            let part = match f.points.first() {
                Some(&at) if at.x.is_finite() && at.y.is_finite() => (0..project.parts.len())
                    .min_by(|&a, &b| {
                        crate::engine::outline_distance(&project.parts[a], at)
                            .total_cmp(&crate::engine::outline_distance(&project.parts[b], at))
                    }),
                _ => (!project.parts.is_empty()).then_some(0),
            };
            (
                part,
                RoofWarning {
                    face: Some(i),
                    ..RoofWarning::new(WarningKind::ManualFaceTooFewCorners, f.points.len() as f64)
                },
            )
        })
        .collect()
}
