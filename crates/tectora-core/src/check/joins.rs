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

/// How far a face must lie under another building's roof to be hidden in
/// the area audit, m: the join cuts at the true line where roofs cross
/// (reference case C47), so this is only float noise (plan addendum r2c).
pub(crate) const AUDIT_BELOW: f64 = 0.001;
/// How close two faces must be at every corner of their plan overlap to
/// lie in one plane, m (the join's centimetre).
pub(crate) const COPLANAR: f64 = 0.01;

/// A building as [`covered_region`] sees it: its walls in plan, the
/// bounding box of its walls and roof faces, and its sloped roof faces in
/// plan (overhang included) with their planes (`z = a x + b y + c`).
pub(crate) type Host = (MultiPolygon<f64>, [f64; 4], Vec<(Polygon<f64>, [f64; 3])>);

/// `pts` (a building's wall outline) and its roof's sloped `faces` as a
/// [`Host`]; `None` for an outline that is no polygon.
pub(crate) fn host(
    pts: &[Point2],
    faces: impl Iterator<Item = (Vec<Point2>, [f64; 3])>,
) -> Option<Host> {
    if pts.len() < 3 || !signed_area(pts).is_finite() {
        return None;
    }
    let mut bb = bbox(pts);
    let faces = faces
        .filter(|(plan, pl)| {
            plan.len() >= 3
                && signed_area(plan).is_finite()
                && signed_area(plan).abs() > 1e-9
                && pl.iter().all(|v| v.is_finite())
        })
        .map(|(plan, pl)| {
            bb = join_bbox(bb, bbox(&plan));
            (to_geo(&plan), pl)
        })
        .collect();
    Some((MultiPolygon::new(vec![to_geo(pts)]), bb, faces))
}

/// The plan region of the face `polygon` (3D, pitch `pitch_deg`) of
/// building `own` that another building of `hosts` covers, with the
/// cosine of the face's pitch (plan addendum r2c):
///
/// 1. **under another roof:** inside the walls of building `j` and inside
///    the plan of a face of its roof that is not in one plane with this
///    face, where that face lies more than `below` above this one;
/// 2. **same plane:** inside the whole plan of a face (overhang included)
///    of a building *later* in the list (`j > own`) that lies in one
///    plane with this face (within [`COPLANAR`] at every corner of their
///    plan overlap): a shared roof plane belongs to the later building;
/// 3. **objects:** inside `objects` (the chimneys and roof openings).
///
/// One union over every other building, so buildings lying on top of
/// each other do not count a piece twice. `None` for a face without a
/// plane.
pub(crate) fn covered_region(
    polygon: &[[f64; 3]],
    pitch_deg: f64,
    hosts: &[Option<Host>],
    own: usize,
    below: f64,
    objects: Option<&MultiPolygon<f64>>,
) -> Option<(MultiPolygon<f64>, f64)> {
    let plane = plane_of(polygon)?;
    let cos = pitch_deg.to_radians().cos();
    if cos.is_nan() || cos <= 1e-6 || polygon.len() < 3 || plane.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let pts: Vec<Point2> = polygon.iter().map(|p| Point2::new(p[0], p[1])).collect();
    let a = signed_area(&pts);
    if !a.is_finite() || a.abs() <= 1e-9 {
        return None;
    }
    let face = MultiPolygon::new(vec![to_geo(&pts)]);
    let fb = bbox(&pts);
    let mut covered = MultiPolygon::new(vec![]);
    for (j, h) in hosts.iter().enumerate() {
        let Some((walls, hb, over)) = h.as_ref().filter(|_| j != own) else {
            continue;
        };
        if !boxes_meet(fb, *hb) {
            continue;
        }
        crate::work::tick(over.len());
        for (poly, h) in over {
            let shared = face.intersection(&MultiPolygon::new(vec![poly.clone()]));
            if shared.unsigned_area() <= MIN_PIECE {
                continue;
            }
            let dz = |c: &Coord<f64>| {
                (h[0] - plane[0]) * c.x + (h[1] - plane[1]) * c.y + (h[2] - plane[2])
            };
            let one_plane = shared.0.iter().all(|p| {
                p.exterior()
                    .0
                    .iter()
                    .chain(p.interiors().iter().flat_map(|r| r.0.iter()))
                    .all(|c| dz(c).abs() <= COPLANAR)
            });
            if one_plane {
                if j > own {
                    covered = covered.union(&shared);
                }
                continue;
            }
            // Over each face of the other roof both are planes, so the
            // height between them is linear and the hidden part is the
            // piece cut by one straight line: exact, wherever the faces
            // cross.
            let d = [h[0] - plane[0], h[1] - plane[1], h[2] - plane[2] - below];
            for piece in &shared.intersection(walls).0 {
                let cut = above_line(piece, d);
                if cut.unsigned_area() > 1e-9 {
                    covered = covered.union(&cut);
                }
            }
        }
    }
    if let Some(o) = objects {
        covered = covered.union(&o.intersection(&face));
    }
    Some((covered, cos))
}

/// Per building, the area of its sloped roof faces that another building
/// covers ([`covered_region`] with [`HIDDEN_BELOW`], chimneys and
/// openings left out) *and that its area still counts*, m²: per face its
/// gross area (area and deductions) less the area of its outline, plus
/// its covered part, summed over the building, less what the join cut
/// out of its faces for the other buildings
/// ([`RoofGeometry::building_cuts`]). A hidden piece the join deducted as
/// a cut-out is no longer counted (round 2 MATH-104), nor a shared roof
/// plane; in the product the area audit of the join ([`crate::engine`])
/// leaves at most its tolerance per face, so this is for the result as
/// drawn.
pub(super) fn hidden_under_neighbour(
    parts: &[RoofPart],
    geos: &[RoofGeometry],
    cuts: &[Vec<Point2>],
) -> Vec<f64> {
    // Plan cut out on purpose (chimneys, roof openings, tower shafts) is
    // in the face's deductions already, its own or another building's:
    // never counted as hidden.
    let cut_plan = cuts
        .iter()
        .filter(|c| c.len() >= 3 && signed_area(c).is_finite())
        .fold(MultiPolygon::new(vec![]), |acc, c| {
            acc.union(&MultiPolygon::new(vec![to_geo(c)]))
        });
    let mut out = vec![0.0; geos.len()];
    let ok = |g: &RoofGeometry| g.error.is_none() && !g.faces.is_empty();
    let hosts: Vec<Option<Host>> = parts
        .iter()
        .zip(geos)
        .map(|(part, h)| {
            if !ok(h) {
                return None;
            }
            host(
                &part.outline(),
                roof_faces(h).filter_map(|f| Some((plan(f), plane_of(&f.polygon)?))),
            )
        })
        .collect();
    for (k, g) in geos.iter().enumerate() {
        if !ok(g) {
            continue;
        }
        // And what the join itself cut out of this roof for them.
        let cut_plan = g
            .cut_plans
            .iter()
            .filter(|c| c.len() >= 3 && signed_area(c).is_finite() && signed_area(c).abs() > 1e-9)
            .fold(cut_plan.clone(), |acc, c| {
                acc.union(&MultiPolygon::new(vec![to_geo(c)]))
            });
        let mut counted = 0.0;
        let mut any = false;
        for f in roof_faces(g) {
            let hidden = covered_region(&f.polygon, f.pitch_deg, &hosts, k, HIDDEN_BELOW, None)
                .map_or(0.0, |(c, cos)| {
                    c.difference(&cut_plan).unsigned_area() / cos
                });
            if hidden <= 0.0 {
                continue;
            }
            any = true;
            counted += f.area + f.deducted - area3(&f.polygon) + hidden;
        }
        if any {
            out[k] = (counted - g.building_cuts).max(0.0);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point2> {
        vec![
            Point2::new(x0, y0),
            Point2::new(x1, y0),
            Point2::new(x1, y1),
            Point2::new(x0, y1),
        ]
    }

    /// The face over `r` in the plane `z = a x + b y + c`.
    fn face(r: &[Point2], pl: [f64; 3]) -> Vec<[f64; 3]> {
        r.iter()
            .map(|p| [p.x, p.y, pl[0] * p.x + pl[1] * p.y + pl[2]])
            .collect()
    }

    fn covered(
        f: &[[f64; 3]],
        hosts: &[Option<Host>],
        own: usize,
        objects: Option<&MultiPolygon<f64>>,
    ) -> f64 {
        covered_region(f, 0.0, hosts, own, AUDIT_BELOW, objects)
            .map_or(0.0, |(c, _)| c.unsigned_area())
    }

    #[test]
    fn a_face_more_than_a_millimetre_under_a_roof_inside_its_walls_is_covered() {
        // A level face over 0..4 x 0..3; another building with the same
        // walls and a roof rising from 0.5 mm over it at x = 0 by 0.1 per
        // metre: covered from x = 0.005 (1 mm over it), not before.
        let a = face(&rect(0.0, 0.0, 4.0, 3.0), [0.0, 0.0, 0.0]);
        let walls = rect(0.0, 0.0, 4.0, 3.0);
        let roof = host(&walls, std::iter::once((walls.clone(), [0.1, 0.0, 0.0005])));
        let hosts = vec![None, roof];
        let c = covered(&a, &hosts, 0, None);
        assert!((c - (4.0 - 0.005) * 3.0).abs() < 1e-6, "{c}");
        // Its own building covers nothing.
        assert_eq!(covered(&a, &hosts, 1, None), 0.0);
        // Outside the other building's walls (its overhang) nothing is
        // covered.
        let narrow = host(
            &rect(2.0, 0.0, 4.0, 3.0),
            std::iter::once((walls, [0.1, 0.0, 0.0005])),
        );
        let c = covered(&a, &[None, narrow], 0, None);
        assert!((c - 2.0 * 3.0).abs() < 1e-9, "{c}");
    }

    #[test]
    fn a_shared_roof_plane_belongs_to_the_later_building_overhang_included() {
        // The house's face over -0.5..10.5 x -0.5..4 and a box with walls
        // 4..6 x 0..4 whose face, overhang included, lies in the same
        // plane over 4..6 x -0.5..4.
        let pl = [0.0, 0.84, 3.42];
        let house = rect(-0.5, -0.5, 10.5, 4.0);
        let box_face = rect(4.0, -0.5, 6.0, 4.0);
        let walls_h = rect(0.0, 0.0, 10.0, 8.0);
        let walls_b = rect(4.0, 0.0, 6.0, 4.0);
        let h = host(&walls_h, std::iter::once((house.clone(), pl)));
        let b = host(&walls_b, std::iter::once((box_face.clone(), pl)));
        // House first, box later: the house loses the box's whole face.
        let hosts = vec![h.clone(), b.clone()];
        let c = covered(&face(&house, pl), &hosts, 0, None);
        assert!((c - 2.0 * 4.5).abs() < 1e-9, "{c}");
        assert_eq!(covered(&face(&box_face, pl), &hosts, 1, None), 0.0);
        // Order turned: the box loses it, the house nothing.
        let hosts = vec![b, h];
        let c = covered(&face(&box_face, pl), &hosts, 0, None);
        assert!((c - 2.0 * 4.5).abs() < 1e-9, "{c}");
        assert_eq!(covered(&face(&house, pl), &hosts, 1, None), 0.0);
    }

    #[test]
    fn faces_meeting_along_a_ridge_are_not_in_one_plane() {
        // a: z = 0.5 y over 0..4 x 0..2; b of the earlier building: z = 2 -
        // 0.5 y over 0..4 x 1..3, meeting a along y = 2. In one plane b
        // would cover nothing (it is earlier); as it is not, it covers a
        // where it lies above it inside its walls: 0..4 x 1..2.
        let a = face(&rect(0.0, 0.0, 4.0, 2.0), [0.0, 0.5, 0.0]);
        let walls = rect(0.0, 0.0, 4.0, 4.0);
        let b = host(
            &walls,
            std::iter::once((rect(0.0, 1.0, 4.0, 3.0), [0.0, -0.5, 2.0])),
        );
        let c = covered(&a, &[b, None], 1, None);
        assert!((c - 0.999 * 4.0).abs() < 1e-6, "{c}");
    }

    #[test]
    fn a_chimney_on_a_visible_face_is_covered_whoever_owns_it() {
        let a = face(&rect(0.0, 0.0, 4.0, 3.0), [0.0, 0.5, 0.0]);
        let chimney = MultiPolygon::new(vec![to_geo(&rect(1.0, 1.0, 1.6, 1.6))]);
        let c = covered(&a, &[None, None], 0, Some(&chimney));
        assert!((c - 0.36).abs() < 1e-6, "{c}");
        // Taken off as the face's own cut-out, it is not counted again.
        let (k, _) =
            covered_region(&a, 0.0, &[None, None], 0, AUDIT_BELOW, Some(&chimney)).unwrap();
        assert!(k.difference(&chimney).unsigned_area() < 1e-6);
    }
}
