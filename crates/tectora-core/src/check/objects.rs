//! Checks of the objects on a roof: windows, chimneys, openings, towers
//! and dormers that lie off the roof, overlap or stand out of it.

use super::*;

/// [`WarningKind::TowerBaseBelowRoof`] for the towers of `project` whose
/// base lies under the roofs `geos` (in the order of `project.parts`), as
/// `(building, warning)`: the building whose roof face rises highest over
/// the base; [`WarningKind::TowerEaveBelowRoof`] for those whose base is
/// clear but whose overhang's eave is not.
pub fn towers_below_roof(
    project: &crate::Project,
    geos: &[RoofGeometry],
) -> Vec<(usize, RoofWarning)> {
    let mut out = Vec::new();
    for (k, t) in project.towers.iter().enumerate() {
        if !t.problems().is_empty() {
            continue;
        }
        let shaft = crate::tower::shaft(t, project, geos);
        if !shaft.base_below_roof {
            // The base clear, the eave of its overhang under the roof
            // around (audit r3 MATH-005): on the building whose roof rises
            // highest over it.
            if shaft.eave_below_roof {
                let best = geos
                    .iter()
                    .enumerate()
                    .map(|(i, g)| (i, crate::tower::eave_below(t, std::slice::from_ref(g))))
                    .filter(|(_, d)| *d > 0.0)
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, d)) = best {
                    out.push((
                        i,
                        RoofWarning {
                            towers: vec![k],
                            ..RoofWarning::new(WarningKind::TowerEaveBelowRoof, d)
                        },
                    ));
                }
            }
            continue;
        }
        // The building whose roof over the shaft is highest.
        let fp = t.footprint();
        let best = geos
            .iter()
            .enumerate()
            .filter_map(|(i, g)| {
                let z = fp
                    .iter()
                    .chain([&t.center])
                    .filter_map(|&q| crate::tower::roof_height_at(std::slice::from_ref(g), q))
                    .fold(f64::NEG_INFINITY, f64::max);
                (z.is_finite()).then_some((i, z))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, z)) = best {
            out.push((
                i,
                RoofWarning {
                    towers: vec![k],
                    ..RoofWarning::new(
                        WarningKind::TowerBaseBelowRoof,
                        (z - t.base_height).max(0.0),
                    )
                },
            ));
        }
    }
    out
}

/// The windows, chimneys and openings of `project` that lie on no face of
/// the calculated roofs `geos` (same order as `project.parts`): the
/// calculation leaves them out, so each is reported on the part nearest
/// to it, as `(part, warning)`. Nothing is reported for a project without
/// a calculated face (the calculation's error says enough). A building
/// that failed cannot be judged: its faces are not looked at and nothing
/// nearest to it is reported, while the other buildings' objects still
/// are (audit 2026-11-23 HUNT-1502).
///
/// Also the hand-drawn faces whose outline crosses itself
/// ([`WarningKind::ManualFaceCrosses`]), on the building nearest to the
/// face's first corner, whether or not a roof was calculated.
///
/// And the hand-drawn faces lying on each other
/// ([`WarningKind::ManualFacesOverlap`]) or over the calculated roof
/// ([`WarningKind::ManualFaceOverRoof`], a note), on the building nearest
/// to the (first) face (HUNT-2002). A job without hand-drawn faces gets
/// none of these three.
pub fn off_roof(project: &crate::Project, geos: &[RoofGeometry]) -> Vec<(usize, RoofWarning)> {
    // Each face's crossing test once: it is quadratic in its corners
    // (audit 2026-11-24 TEST-2006, 500 faces of 500 corners).
    let crossing: Vec<bool> = project.manual_faces.iter().map(|f| f.crosses()).collect();
    let mut faces = manual_faces_crossing(project, geos, &crossing);
    let mut out = off_roof_objects(project, geos);
    out.append(&mut faces);
    if !project.manual_faces.is_empty() {
        let plans = manual_plans(project, &crossing);
        let mut found = manual_faces_overlap(&plans);
        found.append(&mut manual_faces_over_roof(&plans, geos));
        out.extend(found.into_iter().filter_map(|w| {
            let at = project.manual_faces.get(w.face?)?.points.first().copied()?;
            Some((nearest_part(project, geos, at)?, w))
        }));
        // Faces of fewer than three corners, left out of the result.
        out.extend(
            (manual_faces_too_few(project).into_iter())
                .filter_map(|(p, w)| Some((p.filter(|&k| k < geos.len())?, w))),
        );
    }
    out
}

/// `kind` ([`WarningKind::ChimneyTooSmall`] or
/// [`WarningKind::OpeningTooSmall`]) for object `item`, whose first corner
/// is `at`, on the building nearest to it.
pub(crate) fn left_out_object(
    project: &crate::Project,
    geos: &[RoofGeometry],
    kind: WarningKind,
    item: usize,
    at: Point2,
) -> Option<(usize, RoofWarning)> {
    let part = nearest_part(project, geos, at)?;
    Some((
        part,
        RoofWarning {
            item: Some(item),
            ..RoofWarning::new(kind, 0.0)
        },
    ))
}

/// The part (of those with a geometry) whose outline is nearest to `at`.
pub(super) fn nearest_part(
    project: &crate::Project,
    geos: &[RoofGeometry],
    at: Point2,
) -> Option<usize> {
    let parts = project.parts.len().min(geos.len());
    (0..parts).min_by(|&a, &b| {
        crate::engine::outline_distance(&project.parts[a], at)
            .total_cmp(&crate::engine::outline_distance(&project.parts[b], at))
    })
}

pub(super) fn off_roof_objects(
    project: &crate::Project,
    geos: &[RoofGeometry],
) -> Vec<(usize, RoofWarning)> {
    let sound = |g: &RoofGeometry| g.error.is_none();
    if !geos.iter().any(|g| sound(g) && !g.faces.is_empty()) {
        return Vec::new();
    }
    let plans: Vec<Vec<Point2>> = geos
        .iter()
        .filter(|g| sound(g))
        .flat_map(|g| &g.faces)
        .filter(|f| f.polygon.len() >= 3)
        .map(plan)
        .collect();
    let on_roof = |corners: &[Point2]| {
        let n = corners.len().max(1) as f64;
        let c = Point2::new(
            corners.iter().map(|p| p.x).sum::<f64>() / n,
            corners.iter().map(|p| p.y).sum::<f64>() / n,
        );
        plans.iter().any(|poly| {
            corners.iter().chain([&c]).any(|&q| inside(poly, q))
                || poly.iter().any(|&q| inside(corners, q))
        })
    };
    let nearest = |q: Point2| {
        (0..project.parts.len().min(geos.len())).min_by(|&a, &b| {
            crate::engine::outline_distance(&project.parts[a], q)
                .total_cmp(&crate::engine::outline_distance(&project.parts[b], q))
        })
    };
    // An object inside the walls of a building that failed belongs to that
    // building, whose roof is not there to judge it against (HUNT-1603).
    let failing: Vec<Vec<Point2>> = project
        .parts
        .iter()
        .zip(geos)
        .filter(|(_, g)| !sound(g))
        .map(|(p, _)| p.edges.iter().map(|e| e.start).collect())
        .collect();
    let in_failing = |q: Point2| failing.iter().any(|o| o.len() >= 3 && inside(o, q));
    let mut out = Vec::new();
    let mut report = |kind, item, at: Point2| {
        if in_failing(at) {
            return;
        }
        if let Some(part) = nearest(at).filter(|&p| sound(&geos[p])) {
            out.push((
                part,
                RoofWarning {
                    item: Some(item),
                    ..RoofWarning::new(kind, 0.0)
                },
            ));
        }
    };
    for (i, w) in project.windows.iter().enumerate() {
        if crate::openings::window_face(geos, w).is_none() {
            report(WarningKind::WindowOffRoof, i, Point2::new(w.x, w.y));
        }
    }
    for (kind, list) in [
        (WarningKind::ChimneyOffRoof, &project.chimneys),
        (WarningKind::OpeningOffRoof, &project.roof_openings),
    ] {
        for (i, c) in list.iter().enumerate() {
            if !c.corners.is_empty() && !on_roof(&c.corners) {
                report(kind, i, c.corners[0]);
            }
        }
    }
    out
}

/// [`WarningKind::DormerAboveRoof`] where a dormer face (no wall of the
/// building) reaches above every face of the building's own roof.
pub(crate) fn dormer_above_roof(geo: &RoofGeometry) -> Option<RoofWarning> {
    if geo.error.is_some() {
        return None;
    }
    let top = |dormer: bool| {
        geo.faces
            .iter()
            .filter(|f| (f.edge == usize::MAX) == dormer)
            .flat_map(|f| f.polygon.iter())
            .map(|p| p[2])
            .filter(|z| z.is_finite())
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let above = top(true) - top(false);
    (above.is_finite() && above > DORMER_ABOVE_TOL)
        .then(|| RoofWarning::new(WarningKind::DormerAboveRoof, above))
}

/// [`WarningKind::ObjectsOverlap`]: the windows, chimneys, openings, tower shafts and
/// dormers of `project` that lie on top of each other in plan (a dormer
/// with its front wall), as
/// `(part, warning)` on the building nearest to the first of each pair,
/// one warning per building. Windows count with the outline they have on
/// the calculated roofs `geos` (same order as `project.parts`); a window
/// on no face has none, and a window on a dormer's roof is not paired
/// with the dormers.
pub fn overlapping_objects(
    project: &crate::Project,
    geos: &[RoofGeometry],
) -> Vec<(usize, RoofWarning)> {
    if geos.iter().all(|g| g.error.is_some() || g.faces.is_empty()) {
        return Vec::new();
    }
    let mut shapes: Vec<Vec<Point2>> = Vec::new();
    // A window on a dormer's roof lies within the dormer in plan and is
    // not on top of it (audit-core-r1 MATH-004).
    let mut on_dormer: Vec<bool> = Vec::new();
    // The window is booked on the host face it was placed on, whose
    // outline may still run under the dormer, so the dormer's own faces
    // are asked: one of them holds the middle of the window.
    let dormer_faces: Vec<Vec<Point2>> = geos
        .iter()
        .flat_map(|g| &g.faces)
        .filter(|f| f.edge == usize::MAX && f.pitch_deg < 89.9 && f.polygon.len() >= 3)
        .map(plan)
        .collect();
    for w in &project.windows {
        let outline = crate::openings::window_outline(geos, w);
        let n = outline.len().max(1) as f64;
        let mid = Point2::new(
            outline.iter().map(|p| p.x).sum::<f64>() / n,
            outline.iter().map(|p| p.y).sum::<f64>() / n,
        );
        on_dormer.push(dormer_faces.iter().any(|f| inside(f, mid)));
        shapes.push(outline);
    }
    for c in project.chimneys.iter().chain(&project.roof_openings) {
        shapes.push(c.corners.clone());
    }
    // A tower's shaft is cut out like a chimney (audit MATH-005).
    let first_tower = shapes.len();
    for t in project.towers.iter().filter(|t| t.problems().is_empty()) {
        shapes.push(t.footprint());
    }
    let towers = first_tower..shapes.len();
    // A dormer is stored as its front wall (how far it runs back is the
    // calculation's result): it counts as a strip `DORMER_STRIP` deep
    // behind each of its walls with a length.
    const DORMER_STRIP: f64 = 0.25;
    let first_dormer = shapes.len();
    // A dormer left out of the result (`DormerNotCalculated`) is not
    // deducted, so it overlaps nothing.
    let left_out: Vec<usize> = (geos.iter().flat_map(|g| &g.warnings))
        .filter(|w| w.kind == WarningKind::DormerNotCalculated)
        .filter_map(|w| w.dormer)
        .collect();
    for (k, d) in project.dormers.iter().enumerate() {
        let mut strip = Vec::new();
        if left_out.contains(&k) {
            shapes.push(strip);
            continue;
        }
        for (i, e) in d.edges.iter().enumerate() {
            let (a, b) = (e.start, d.edges.get(i + 1).map_or(d.end, |n| n.start));
            let len = a.distance(b);
            if len > 1e-6 && len.is_finite() && strip.is_empty() {
                // To the left of the wall: the dormer's own side.
                let (nx, ny) = (-(b.y - a.y) / len, (b.x - a.x) / len);
                let back =
                    |p: Point2| Point2::new(p.x + nx * DORMER_STRIP, p.y + ny * DORMER_STRIP);
                strip = vec![a, b, back(b), back(a)];
            }
        }
        shapes.push(strip);
    }
    let ok = |s: &Vec<Point2>| {
        s.len() >= 3
            && s.iter().all(|p| p.x.is_finite() && p.y.is_finite())
            && signed_area(s).abs() >= MIN_PIECE
    };
    let plans: Vec<Option<PlanShape>> = shapes
        .iter()
        .map(|s| {
            ok(s).then(|| {
                let mut bbox = [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ];
                for p in s {
                    bbox = [
                        bbox[0].min(p.x),
                        bbox[1].min(p.y),
                        bbox[2].max(p.x),
                        bbox[3].max(p.y),
                    ];
                }
                (MultiPolygon::new(vec![to_geo(s)]), bbox)
            })
        })
        .collect();
    let mut pairs = vec![0usize; project.parts.len().min(geos.len())];
    for i in 0..plans.len() {
        let Some((pi, bi)) = &plans[i] else {
            continue;
        };
        for (j, pj) in plans.iter().enumerate().skip(i + 1) {
            let Some((pj, bj)) = pj else {
                continue;
            };
            if on_dormer.get(i).copied().unwrap_or(false) && j >= first_dormer {
                continue;
            }
            // A dormer and a shaft: by the dormer's whole plan below.
            if towers.contains(&i) && j >= first_dormer {
                continue;
            }
            if bi[2] <= bj[0] || bj[2] <= bi[0] || bi[3] <= bj[1] || bj[3] <= bi[1] {
                continue;
            }
            crate::check::tick_crossing(shapes[i].len(), shapes[j].len());
            if pi.intersection(pj).unsigned_area() < MIN_PIECE {
                continue;
            }
            let Some(&at) = shapes[i].first() else {
                continue;
            };
            let near = (0..pairs.len()).min_by(|&a, &b| {
                crate::engine::outline_distance(&project.parts[a], at)
                    .total_cmp(&crate::engine::outline_distance(&project.parts[b], at))
            });
            if let Some(k) = near {
                pairs[k] += 1;
            }
        }
    }
    // A dormer runs back from its front wall into the roof: a shaft its
    // roof meets anywhere in plan is a pair (audit r22 UX-2102; a warning,
    // not a refusal: owner decision 2026-11-30), once per shaft and
    // building the dormers are cut into. How far a dormer reaches is the
    // calculation's: its faces, and its plan outline where the producer
    // keeps one.
    for (g, geo) in geos.iter().enumerate().take(pairs.len()) {
        let dormer_plans: Vec<Vec<Point2>> = (geo.faces.iter())
            .filter(|f| f.edge == usize::MAX && f.pitch_deg < 89.9 && f.polygon.len() >= 3)
            .map(plan)
            .chain(geo.footprints.iter().cloned())
            .filter(|s| ok(s))
            .collect();
        if dormer_plans.is_empty() {
            continue;
        }
        for i in towers.clone() {
            let Some((shaft, _)) = &plans[i] else {
                continue;
            };
            let meets = dormer_plans.iter().any(|d| {
                MultiPolygon::new(vec![to_geo(d)])
                    .intersection(shaft)
                    .unsigned_area()
                    >= MIN_PIECE
            });
            if meets {
                pairs[g] += 1;
            }
        }
    }
    pairs
        .into_iter()
        .enumerate()
        .filter(|&(_, n)| n > 0)
        .map(|(k, n)| (k, RoofWarning::new(WarningKind::ObjectsOverlap, n as f64)))
        .collect()
}
