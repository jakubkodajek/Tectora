//! Checks between the buildings of a job: plan without roof, roof hidden
//! under a neighbour, a building inside another, doubled roof lines.

use super::*;

/// Per building, the plan area within its eave outline that no sloped
/// roof face of the job covers (dormer faces count), m². Buildings with an
/// error or without faces, and flat-roofed ones, are left out.
pub(super) fn uncovered_plan(
    parts: &[RoofPart],
    geos: &[RoofGeometry],
    cuts: &[Vec<Point2>],
) -> Vec<f64> {
    let mut out = vec![0.0; geos.len()];
    if geos.iter().any(|g| g.error.is_some()) {
        return out;
    }
    let cuts: Vec<(Polygon<f64>, [f64; 4])> = cuts
        .iter()
        .filter(|c| {
            c.len() >= 3
                && c.iter().all(|p| p.x.is_finite() && p.y.is_finite())
                && signed_area(c).abs() > 1e-9
        })
        .map(|c| (to_geo(c), bbox(c)))
        .collect();
    let faces: Vec<(Polygon<f64>, [f64; 4])> = geos
        .iter()
        .flat_map(|g| &g.faces)
        .filter(|f| f.pitch_deg < 89.9 && f.polygon.len() >= 3)
        .map(plan)
        .filter(|pts| signed_area(pts).abs() > 1e-9)
        .map(|pts| (to_geo(&pts), bbox(&pts)))
        .collect();
    for (i, part) in parts.iter().enumerate() {
        let roofed = part.edges.iter().any(|e| !e.is_gable());
        if !roofed || geos.get(i).is_none_or(|g| g.faces.is_empty()) {
            continue;
        }
        let mut plan_of = MultiPolygon::new(vec![]);
        let mut bb = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for piece in eave_outline(part) {
            if piece.len() >= 3 && signed_area(&piece).abs() > 1e-9 {
                bb = join_bbox(bb, bbox(&piece));
                plan_of = plan_of.union(&MultiPolygon::new(vec![to_geo(&piece)]));
            }
        }
        // Only the faces over this building's plan matter.
        let mut roof = MultiPolygon::new(vec![]);
        for (poly, fb) in &faces {
            if boxes_meet(bb, *fb) {
                roof = roof.union(&MultiPolygon::new(vec![poly.clone()]));
            }
        }
        let mut cut = MultiPolygon::new(vec![]);
        for (poly, cb) in &cuts {
            if boxes_meet(bb, *cb) {
                cut = cut.union(&MultiPolygon::new(vec![poly.clone()]));
            }
        }
        out[i] = plan_of.difference(&roof).difference(&cut).unsigned_area();
    }
    out
}

/// Per building, the area of its sloped roof faces that lie in plan
/// inside another building's walls and more than [`HIDDEN_BELOW`] under
/// that building's roof, m².
pub(super) fn hidden_under_neighbour(
    parts: &[RoofPart],
    geos: &[RoofGeometry],
    cuts: &[Vec<Point2>],
) -> Vec<f64> {
    let mut out = vec![0.0; geos.len()];
    // Plan cut out on purpose (chimneys, roof openings, tower shafts): the
    // join can book a hidden piece as part of such a cut and keep the
    // face's outline whole, so that piece is not counted and not hidden
    // (release audit 2026-11-28 MATH-002). Only a cut that meets the hidden
    // piece takes it off: a window anywhere, or a cut elsewhere on the
    // face, leaves the hidden figure as it is (review 2026-11-30 MATH-001).
    let cut_plan = cuts
        .iter()
        .filter(|c| c.len() >= 3 && signed_area(c).is_finite())
        .fold(MultiPolygon::new(vec![]), |acc, c| {
            acc.union(&MultiPolygon::new(vec![to_geo(c)]))
        });
    let ok = |g: &RoofGeometry| g.error.is_none() && !g.faces.is_empty();
    // Per building: its walls and its sloped faces with their planes.
    type Host = (MultiPolygon<f64>, [f64; 4], Vec<(Polygon<f64>, [f64; 3])>);
    let hosts: Vec<Option<Host>> = parts
        .iter()
        .zip(geos)
        .map(|(part, h)| {
            let pts = part.outline();
            if !ok(h) || pts.len() < 3 || !signed_area(&pts).is_finite() {
                return None;
            }
            let faces = roof_faces(h)
                .filter_map(|f| Some((to_geo(&plan(f)), plane_of(&f.polygon)?)))
                .collect();
            Some((MultiPolygon::new(vec![to_geo(&pts)]), bbox(&pts), faces))
        })
        .collect();
    for (k, g) in geos.iter().enumerate() {
        if !ok(g) {
            continue;
        }
        let ids: Vec<usize> = (0..g.faces.len())
            .filter(|&i| roof_faces_ok(&g.faces[i]))
            .collect();
        for fi in ids {
            let f = &g.faces[fi];
            let Some(plane) = plane_of(&f.polygon) else {
                continue;
            };
            let cos = f.pitch_deg.to_radians().cos();
            if cos.is_nan() || cos <= 1e-6 {
                continue;
            }
            let pts = plan(f);
            let face = MultiPolygon::new(vec![to_geo(&pts)]);
            let fb = bbox(&pts);
            // One union per face over every other building, so buildings
            // lying on top of each other do not count a piece twice.
            let mut hidden = MultiPolygon::new(vec![]);
            for (j, host) in hosts.iter().enumerate() {
                let Some((walls, wb, over)) = host.as_ref().filter(|_| j != k) else {
                    continue;
                };
                if !boxes_meet(fb, *wb) {
                    continue;
                }
                let inside = face.intersection(walls);
                if inside.unsigned_area() <= MIN_PIECE {
                    continue;
                }
                // Over each face of the other roof both are planes, so the
                // height between them is linear and the hidden part is the
                // piece cut by one straight line: exact, wherever the faces
                // cross (judging a piece at one point booked whole pieces
                // the other roof covers only in part).
                for (poly, h) in over {
                    let d = [
                        h[0] - plane[0],
                        h[1] - plane[1],
                        h[2] - plane[2] - HIDDEN_BELOW,
                    ];
                    for piece in &inside
                        .intersection(&MultiPolygon::new(vec![poly.clone()]))
                        .0
                    {
                        let cut = above_line(piece, d);
                        if cut.unsigned_area() > 1e-9 {
                            hidden = hidden.union(&cut);
                        }
                    }
                }
            }
            let mut counted = hidden.unsigned_area() / cos;
            if counted > 0.0 && hidden.intersection(&cut_plan).unsigned_area() > MIN_PIECE {
                // What the face lost to cuts, windows aside (they never
                // change its outline): the piece booked with the cut.
                let windows: f64 = g
                    .window_cuts
                    .iter()
                    .filter(|w| w.face == fi)
                    .map(|w| (w.width * w.height).max(0.0))
                    .sum();
                counted -= (f.deducted - windows).max(0.0);
            }
            out[k] += counted.max(0.0);
        }
        // A roof whose faces fold over each other covers less than its
        // faces' outlines: never say more is hidden than it counts.
        let counted: f64 = area_faces(g).map(|f| f.area).sum();
        out[k] = out[k].min(counted.max(0.0));
    }
    out
}

/// The part of `piece` where `d[0] x + d[1] y + d[2] > 0`, holes included.
pub(super) fn above_line(piece: &Polygon<f64>, d: [f64; 3]) -> MultiPolygon<f64> {
    let clip = |ring: &LineString<f64>| -> Vec<Coord<f64>> {
        let v = |c: &Coord<f64>| d[0] * c.x + d[1] * c.y + d[2];
        let pts: Vec<Coord<f64>> = ring.0.to_vec();
        let n = pts.len().saturating_sub(1);
        let mut out = Vec::new();
        for i in 0..n {
            let (a, b) = (pts[i], pts[i + 1]);
            let (va, vb) = (v(&a), v(&b));
            if va > 0.0 {
                out.push(a);
            }
            if (va > 0.0) != (vb > 0.0) {
                let t = va / (va - vb);
                out.push(Coord {
                    x: a.x + (b.x - a.x) * t,
                    y: a.y + (b.y - a.y) * t,
                });
            }
        }
        out
    };
    let outer = clip(piece.exterior());
    if outer.len() < 3 {
        return MultiPolygon::new(vec![]);
    }
    let mut out = MultiPolygon::new(vec![Polygon::new(LineString::new(outer), vec![])]);
    for hole in piece.interiors() {
        let h = clip(hole);
        if h.len() >= 3 {
            out = out.difference(&MultiPolygon::new(vec![Polygon::new(
                LineString::new(h),
                vec![],
            )]));
        }
    }
    out
}

/// A roof line of a job: its roof, both ends, its bounding box in plan.
pub(super) type JobLine = (usize, [f64; 3], [f64; 3], [f64; 4]);

/// Per roof, the length of its lines that lie on another roof line of the
/// job (of the same roof or another one), each doubled piece counted once
/// per roof it belongs to.
pub(super) fn doubled_lines(geos: &[RoofGeometry]) -> Vec<f64> {
    // (roof, a, b, bounding box in plan)
    let mut lines: Vec<JobLine> = Vec::new();
    for (i, geo) in geos.iter().enumerate() {
        if geo.error.is_some() {
            continue;
        }
        for l in &geo.lines {
            let finite = l.a.iter().chain(&l.b).all(|v| v.is_finite());
            if finite && l.length() > DOUBLED_TOL {
                let bbox = [
                    l.a[0].min(l.b[0]) - NEAR,
                    l.a[1].min(l.b[1]) - NEAR,
                    l.a[0].max(l.b[0]) + NEAR,
                    l.a[1].max(l.b[1]) + NEAR,
                ];
                lines.push((i, l.a, l.b, bbox));
            }
        }
    }
    let mut out = vec![0.0; geos.len()];
    for (k, &(ri, a, b, ba)) in lines.iter().enumerate() {
        let ab = sub3(b, a);
        let len = norm3(ab);
        for &(rj, c, d, bb) in &lines[k + 1..] {
            if ba[2] < bb[0] || bb[2] < ba[0] || ba[3] < bb[1] || bb[3] < ba[1] {
                continue;
            }
            // Both ends of the second line on the first one's line.
            let off = |p: [f64; 3]| norm3(cross3(sub3(p, a), ab)) / len;
            if off(c) > NEAR || off(d) > NEAR {
                continue;
            }
            let at = |p: [f64; 3]| {
                let q = sub3(p, a);
                (q[0] * ab[0] + q[1] * ab[1] + q[2] * ab[2]) / len
            };
            let (t0, t1) = (at(c).min(at(d)), at(c).max(at(d)));
            let shared = t1.min(len) - t0.max(0.0);
            if shared > DOUBLED_TOL {
                out[ri] += shared;
                if rj != ri {
                    out[rj] += shared;
                }
            }
        }
    }
    out
}

/// A plan outline with its bounding box (min x, min y, max x, max y).
pub(super) type PlanShape = (MultiPolygon<f64>, [f64; 4]);

/// The buildings whose walls lie wholly within another building's walls
/// (99 % of their plan) while both roofs have faces. A building whose
/// roof lies wholly in the planes of the other one's roof is a box in the
/// house's own roof plane, which only splits a face (another material, a
/// solar field): the calculation books its area off the house's faces, so
/// it adds none, and it is not reported (DACAD cases C60, C63 to C65;
/// audit-core-r1 MATH-002).
pub(super) fn inside_another(parts: &[RoofPart], geos: &[RoofGeometry]) -> Vec<usize> {
    if parts.len() < 2 {
        return Vec::new();
    }
    let shown = |i: usize| {
        geos.get(i)
            .is_some_and(|g| g.error.is_none() && !g.faces.is_empty())
    };
    let plans: Vec<Option<(PlanShape, f64)>> = parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let pts = part.outline();
            let area = signed_area(&pts).abs();
            if !shown(i) || pts.len() < 3 || !area.is_finite() || area < MIN_PIECE {
                return None;
            }
            let mut bbox = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &pts {
                bbox = [
                    bbox[0].min(p.x),
                    bbox[1].min(p.y),
                    bbox[2].max(p.x),
                    bbox[3].max(p.y),
                ];
            }
            Some(((MultiPolygon::new(vec![to_geo(&pts)]), bbox), area))
        })
        .collect();
    let mut out = Vec::new();
    for (i, pi) in plans.iter().enumerate() {
        let Some(((poly, bi), area)) = pi else {
            continue;
        };
        let inside = plans.iter().enumerate().any(|(j, pj)| {
            let Some(((other, bj), _)) = pj else {
                return false;
            };
            // Within the other's bounding box (to the centimetre) first.
            j != i
                && bi[0] >= bj[0] - IN_LINE
                && bi[1] >= bj[1] - IN_LINE
                && bi[2] <= bj[2] + IN_LINE
                && bi[3] <= bj[3] + IN_LINE
                && poly.intersection(other).unsigned_area() >= 0.99 * area
                && !in_host_planes(&geos[i], &geos[j])
        });
        if inside {
            out.push(i);
        }
    }
    out
}

/// Whether every sloped face of `inner` lies in the plane of a face of
/// `host` (within [`Z_TOL`] at each corner), with at least one such face.
pub(super) fn in_host_planes(inner: &RoofGeometry, host: &RoofGeometry) -> bool {
    let planes: Vec<[f64; 3]> = host
        .faces
        .iter()
        .filter(|f| f.polygon.len() >= 3)
        .filter_map(|f| plane_of(&f.polygon))
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .collect();
    let mut sloped = inner
        .faces
        .iter()
        .filter(|f| f.pitch_deg < 89.9 && f.polygon.len() >= 3)
        .peekable();
    sloped.peek().is_some()
        && sloped.all(|f| {
            planes.iter().any(|pl| {
                f.polygon
                    .iter()
                    .all(|v| (pl[0] * v[0] + pl[1] * v[1] + pl[2] - v[2]).abs() < Z_TOL)
            })
        })
}
