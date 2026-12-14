//! Checks between the buildings of a job: plan without roof, roof hidden
//! under a neighbour, a building inside another, doubled roof lines.

use super::*;

/// Steps of the checks' allowance ([`crate::work::CHECK_LIMIT`]) a polygon
/// overlay counts per call and per input corner, and the one union of many
/// polygons per this many products of input corners and pairs whose boxes
/// meet (round 3 ARCH-201; calibration at [`tick_overlay`]).
const OVERLAY_CALL: usize = 560;
const OVERLAY_VERTEX: usize = 12;
const OVERLAY_DIV: usize = 9;

/// Corners closer than this (on both axes) are one, and a spike narrower
/// than this is no part of a ring, m ([`tidy`]).
const TIDY: f64 = 1e-6;

/// `m` without doubled corners and zero-width spikes within [`TIDY`]
/// ([`tidy_by`]): for the result of every incremental union.
pub(crate) fn tidy(m: MultiPolygon<f64>) -> MultiPolygon<f64> {
    tidy_by(m, TIDY)
}

/// The corners of `m`, holes included.
pub(crate) fn vertices(m: &MultiPolygon<f64>) -> usize {
    m.0.iter()
        .map(|p| p.exterior().0.len() + p.interiors().iter().map(|r| r.0.len()).sum::<usize>())
        .sum()
}

/// How many pairs of `boxes` meet.
fn meeting_pairs(boxes: &[[f64; 4]]) -> usize {
    let mut n = 0;
    for (i, a) in boxes.iter().enumerate() {
        n += boxes[i + 1..]
            .iter()
            .filter(|b| boxes_meet(*a, **b))
            .count();
    }
    n
}

/// Counts a polygon overlay (union, difference, intersection) of inputs
/// with `vertices` corners in all in the checks' allowance: the polygon
/// booleans of the plan checks and of the area audit were not counted,
/// and a fan of twenty buildings ran 30 s, thirty over 5 min, inside the
/// bound (round 3 ARCH-201). Calibration (release, plan r3b): with
/// [`OVERLAY_CALL`] = 560 steps a call and [`OVERLAY_VERTEX`] = 12 a
/// corner the checks count 84 to 112 million steps a second of their own
/// time on the fans (fan_12 48.4 M steps in 0.43 s, fan_16 90.3 M in
/// 0.88 s, fan_20 253.8 M in 2.9 s, fan_24 230.9 M and fan_30 316.9 M
/// until the core's limit), the core's own rate (80 to 115 million).
pub(crate) fn tick_overlay(vertices: usize) {
    crate::work::tick_checks(OVERLAY_CALL.saturating_add(vertices.saturating_mul(OVERLAY_VERTEX)));
}

/// Counts an overlay of two polygons of `a` and `b` corners that may cross
/// each other everywhere: [`tick_overlay`] and one step per pair of their
/// corners, the most crossings they can have. Two star chimneys of 200
/// corners turned over each other take about 0.5 ms an intersection,
/// about 40 000 steps at the rate of [`tick_overlay`], where it counts
/// only 5 360 (round 4 ARCH-401: 200 of them ran 10 s in
/// [`super::overlapping_objects`] counting 0.8 million steps).
pub(crate) fn tick_crossing(a: usize, b: usize) {
    tick_overlay(a.saturating_add(b));
    crate::work::tick_checks(a.saturating_mul(b));
}

/// Counts the one union of many polygons ([`uncovered_plan`]): besides
/// [`tick_overlay`], one step per [`OVERLAY_DIV`] products of its input
/// corners and the pairs of inputs whose boxes meet (it ran about 7e8
/// such products a second: 1209 polygons, 10 411 corners in 0.24 s).
fn tick_union_of_many(vertices: usize, pairs: usize) {
    tick_overlay(vertices);
    crate::work::tick_checks(vertices.saturating_mul(pairs.max(1)) / OVERLAY_DIV);
}

/// `m` without doubled corners and zero-width spikes ([`tidy_ring`]); a
/// polygon whose outline is left with no area goes, a hole with no area
/// goes alone. The overlay library leaves spikes a few nanometres wide
/// where three cut lines nearly meet, and a later union of such a ring
/// turns them into thousands of micro polygons (round 3 ARCH-201: the
/// covered region of fan_30 grew to 1.5 million corners).
fn tidy_by(m: MultiPolygon<f64>, eps: f64) -> MultiPolygon<f64> {
    MultiPolygon::new(
        m.0.iter()
            .filter_map(|p| {
                let outline = tidy_ring(p.exterior(), eps)?;
                let holes = p.interiors().iter().filter_map(|h| tidy_ring(h, eps));
                Some(Polygon::new(outline, holes.collect()))
            })
            .collect(),
    )
}

/// Whether corners `a` and `b` lie within `eps` of each other on both axes.
fn same_corner(a: Coord<f64>, b: Coord<f64>, eps: f64) -> bool {
    (a.x - b.x).abs() <= eps && (a.y - b.y).abs() <= eps
}

/// Whether `b` is the tip of a spike `a`, `b`, `c`: the ring goes back
/// along the line it came, within `eps` of it.
fn spike(a: Coord<f64>, b: Coord<f64>, c: Coord<f64>, eps: f64) -> bool {
    let (u, w) = (b - a, c - b);
    let cross = u.x * w.y - u.y * w.x;
    let dot = u.x * w.x + u.y * w.y;
    dot < 0.0 && cross.abs() <= eps * u.x.hypot(u.y).max(w.x.hypot(w.y))
}

/// `ring` without corners within `eps` of the one before and without
/// spike tips ([`spike`]), dropped again where a drop makes a new one and
/// across the ring's seam, closed; `None` when fewer than 3 corners or
/// under 1e-9 m² are left.
fn tidy_ring(ring: &LineString<f64>, eps: f64) -> Option<LineString<f64>> {
    let mut corners: Vec<Coord<f64>> = ring.0.clone();
    if corners.len() > 1 && corners.first() == corners.last() {
        corners.pop();
    }
    let mut out: Vec<Coord<f64>> = Vec::with_capacity(corners.len());
    for c in corners {
        if out.last().is_some_and(|&l| same_corner(l, c, eps)) {
            continue;
        }
        out.push(c);
        while out.len() >= 3 {
            let n = out.len();
            if !spike(out[n - 3], out[n - 2], out[n - 1], eps) {
                break;
            }
            out.remove(n - 2);
            let n = out.len();
            if same_corner(out[n - 2], out[n - 1], eps) {
                out.pop();
            }
        }
    }
    // The seam: the last corners against the first ones.
    loop {
        let n = out.len();
        if n < 3 {
            return None;
        }
        if same_corner(out[0], out[n - 1], eps) || spike(out[n - 2], out[n - 1], out[0], eps) {
            out.pop();
        } else if spike(out[n - 1], out[0], out[1], eps) {
            out.remove(0);
        } else {
            break;
        }
    }
    let mut ring = LineString::from(out);
    ring.close();
    (Polygon::new(ring.clone(), vec![]).unsigned_area() > 1e-9).then_some(ring)
}

/// Per building, the plan area within its eave outline that no sloped
/// roof face of the job covers (dormer faces count), m². Buildings with an
/// error or without faces, and flat-roofed ones, are left out. One union
/// of every face per call, each building's plan less it (round 3
/// ARCH-201: one union per building ran 30 s on twenty); the cut-outs
/// over a building's plan are added to it one by one, each step counted,
/// and those beside every building are left out (round 4 ARCH-401: 100
/// star chimneys beside a joined pair ran more than 15 min in the one
/// union).
pub(super) fn uncovered_plan(
    parts: &[RoofPart],
    geos: &[RoofGeometry],
    cuts: &[Vec<Point2>],
) -> Vec<f64> {
    let mut out = vec![0.0; geos.len()];
    if geos.iter().any(|g| g.error.is_some()) {
        return out;
    }
    // The plan of every building that gets a figure, and its box.
    let plans: Vec<Option<(MultiPolygon<f64>, [f64; 4])>> = parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let roofed = part.edges.iter().any(|e| !e.is_gable());
            if !roofed || geos.get(i).is_none_or(|g| g.faces.is_empty()) {
                return None;
            }
            let mut plan_of = MultiPolygon::new(vec![]);
            let mut corners = Vec::new();
            for piece in eave_outline(part) {
                if piece.len() >= 3 && signed_area(&piece).abs() > 1e-9 {
                    tick_overlay(vertices(&plan_of) + piece.len());
                    plan_of = plan_of.union(&MultiPolygon::new(vec![to_geo(&piece)]));
                    corners.extend(piece);
                }
            }
            (!corners.is_empty()).then(|| (plan_of, bbox(&corners)))
        })
        .collect();
    let faces = geos
        .iter()
        .flat_map(|g| &g.faces)
        .filter(|f| f.pitch_deg < 89.9 && f.polygon.len() >= 3)
        .map(plan)
        .filter(|pts| signed_area(pts).abs() > 1e-9);
    // Each face and cut-out on its own first, by the even-odd rule of the
    // two-input union: the one union of all faces goes by winding, where
    // the second lobe of a self-crossing (bow-tie) chimney counts -1 and
    // would be a hole (review of baa62a2, CODE-001).
    let one = |pts: &[Point2]| {
        tick_overlay(pts.len());
        MultiPolygon::new(vec![]).union(&MultiPolygon::new(vec![to_geo(pts)]))
    };
    let covers: Vec<(MultiPolygon<f64>, [f64; 4])> =
        faces.map(|pts| (one(&pts), bbox(&pts))).collect();
    let boxes: Vec<[f64; 4]> = covers.iter().map(|c| c.1).collect();
    tick_union_of_many(
        covers.iter().map(|(p, _)| vertices(p)).sum(),
        meeting_pairs(&boxes),
    );
    let mut whole = tidy(geo::algorithm::bool_ops::unary_union(
        covers.iter().map(|(p, _)| p),
    ));
    for c in cuts {
        let usable = c.len() >= 3
            && c.iter().all(|p| p.x.is_finite() && p.y.is_finite())
            && signed_area(c).abs() > 1e-9;
        if !usable {
            continue;
        }
        let b = bbox(c);
        if !plans.iter().flatten().any(|(_, pb)| boxes_meet(b, *pb)) {
            continue;
        }
        let cut = one(c);
        tick_overlay(vertices(&whole) + vertices(&cut));
        whole = tidy(whole.union(&cut));
    }
    let whole_vertices = vertices(&whole);
    for (i, plan_of) in plans.iter().enumerate() {
        let Some((plan_of, _)) = plan_of else {
            continue;
        };
        tick_overlay(vertices(plan_of) + whole_vertices);
        out[i] = plan_of.difference(&whole).unsigned_area();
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
        tick_overlay(
            pts.len()
                + over
                    .iter()
                    .map(|(p, _)| p.exterior().0.len())
                    .sum::<usize>(),
        );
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
                    tick_overlay(vertices(&covered) + vertices(&shared));
                    covered = tidy_by(covered.union(&shared), TIDY);
                }
                continue;
            }
            // Over each face of the other roof both are planes, so the
            // height between them is linear and the hidden part is the
            // piece cut by one straight line: exact, wherever the faces
            // cross.
            let d = [h[0] - plane[0], h[1] - plane[1], h[2] - plane[2] - below];
            tick_overlay(vertices(&shared) + vertices(walls));
            for piece in &shared.intersection(walls).0 {
                let cut = above_line(piece, d);
                if cut.unsigned_area() > 1e-9 {
                    tick_overlay(vertices(&covered) + vertices(&cut));
                    covered = tidy_by(covered.union(&cut), TIDY);
                }
            }
        }
    }
    if let Some(o) = objects {
        tick_overlay(vertices(o) + pts.len() + vertices(&covered));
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
/// drawn. Its overlays count in the checks' allowance (round 3 ARCH-201:
/// the largest share of the checks' time on a fan of buildings).
pub(super) fn hidden_under_neighbour(
    parts: &[RoofPart],
    geos: &[RoofGeometry],
    cuts: &[Vec<Point2>],
) -> Vec<f64> {
    // Plan cut out on purpose (chimneys, roof openings, tower shafts) is
    // in the face's deductions already, its own or another building's:
    // never counted as hidden.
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
    // Only what lies over a building can take from its faces: cut-outs
    // beside every building are left out (round 4 ARCH-401), and the
    // union is tidied after every step (round 3 ARCH-201).
    let cut_plan = cuts
        .iter()
        .filter(|c| c.len() >= 3 && signed_area(c).is_finite())
        .filter(|c| {
            let b = bbox(c);
            hosts.iter().flatten().any(|h| boxes_meet(b, h.1))
        })
        .fold(MultiPolygon::new(vec![]), |acc, c| {
            tick_overlay(vertices(&acc) + c.len());
            tidy(acc.union(&MultiPolygon::new(vec![to_geo(c)])))
        });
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
                tick_overlay(vertices(&acc) + c.len());
                acc.union(&MultiPolygon::new(vec![to_geo(c)]))
            });
        let mut counted = 0.0;
        let mut any = false;
        for f in roof_faces(g) {
            let hidden = covered_region(&f.polygon, f.pitch_deg, &hosts, k, HIDDEN_BELOW, None)
                .map_or(0.0, |(c, cos)| {
                    tick_overlay(vertices(&c) + vertices(&cut_plan));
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

    /// Round 4 TEST-401 (mutant M5): the covered region is tidied after
    /// every union, in one plane and under a roof above, so doubled
    /// corners never pile up (round 3 ARCH-201: fan_30's grew to 1.5
    /// million corners). Two pieces of the other roof meet 0.3 µm apart.
    #[test]
    fn the_covered_region_is_tidied_after_every_union() {
        let a = face(&rect(0.0, 0.0, 4.0, 3.0), [0.0, 0.0, 0.0]);
        let walls = rect(0.0, 0.0, 4.0, 3.0);
        for pl in [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
            let over = [rect(0.0, 0.0, 1.0, 3.0), rect(1.0, 3e-7, 2.0, 3.0)];
            let roof = host(&walls, over.iter().map(|r| (r.clone(), pl)));
            let (c, _) =
                covered_region(&a, 0.0, &[None, roof], 0, AUDIT_BELOW, None).expect("covered");
            assert!(
                (c.unsigned_area() - 6.0).abs() < 1e-5,
                "{pl:?}: {}",
                c.unsigned_area()
            );
            assert_eq!(
                vertices(&c),
                vertices(&tidy(c.clone())),
                "{pl:?}: doubled corners left: {c:?}"
            );
        }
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

/// [`tidy`] (round 3 ARCH-201).
#[cfg(test)]
mod tidy_tests {
    use super::*;

    fn ring(pts: &[(f64, f64)]) -> MultiPolygon<f64> {
        MultiPolygon::new(vec![Polygon::new(LineString::from(pts.to_vec()), vec![])])
    }

    #[test]
    fn tidy_removes_spikes_and_doubled_corners() {
        // A 2 x 1 rectangle with a spike 1e-8 m wide and 0.01 m long on its
        // top side and a doubled corner.
        let spiky = ring(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (2.0, 1.0 + 1e-9),
            (1.0, 1.0),
            (1.0, 1.01),
            (1.0 - 1e-8, 1.0),
            (0.0, 1.0),
            (0.0, 0.0),
        ]);
        let t = tidy_by(spiky.clone(), TIDY);
        assert_eq!(t.0.len(), 1);
        // The rectangle's corners, the one on the side where the spike
        // stood left in line, and the closing corner.
        assert!(t.0[0].exterior().0.len() <= 6, "{:?}", t.0[0].exterior());
        assert!(
            (t.unsigned_area() - 2.0).abs() < 1e-9,
            "{}",
            t.unsigned_area()
        );
        // A ring that is only a spike goes.
        let only = ring(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1e-9), (0.0, 0.0)]);
        assert!(tidy_by(only, TIDY).0.is_empty());
        // A real notch 1 mm wide stays.
        let notch = ring(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.001, 1.0),
            (1.001, 0.5),
            (1.0, 0.5),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.0, 0.0),
        ]);
        let t = tidy_by(notch.clone(), TIDY);
        assert_eq!(vertices(&t), vertices(&notch));
        assert!((t.unsigned_area() - notch.unsigned_area()).abs() < 1e-12);
    }

    #[test]
    fn a_union_of_a_spiky_ring_does_not_explode() {
        // Round 3 ARCH-201: the covered region of fan_30 (83 corners with
        // spikes a few nanometres wide) united with a cut of 7 corners
        // gave the overlay library tens of thousands of corners in
        // thousands of polygons.
        let covered = ring(&[
            (5.994490216942715, 8.015508592129057),
            (5.858534290911841, 7.7433112058791576),
            (6.134721731292295, 6.089537039399451),
            (6.135845653237986, 6.0917872488501725),
            (6.135845653237986, 6.091787239536947),
            (6.134765326502013, 6.089624313637918),
            (6.1360671571364875, 6.089838843792981),
            (6.136257200958418, 6.088167190552062),
            (6.137471505897331, 6.090070268139547),
            (6.137473796950864, 6.090070644393867),
            (6.136189531060147, 6.088057931512898),
            (6.1382868639102455, 6.0882919058206735),
            (6.1384324873706575, 6.0859052445742545),
            (6.140533351795959, 6.088542521000212),
            (6.140533355521249, 6.088542521000212),
            (6.138438866930294, 6.085913252085751),
            (6.141431753980207, 6.086089638993448),
            (6.141460518809247, 6.082776181400126),
            (6.141568798097062, 6.082886209711736),
            (6.145826108278918, 6.082914436236328),
            (6.145643576504874, 6.078727353364533),
            (6.14571816426723, 6.078788749873942),
            (6.151637972789096, 6.0785184428098855),
            (6.151151388408827, 6.073455292731827),
            (6.158349159630227, 6.078211996704644),
            (6.158354335921096, 6.078211762011355),
            (6.150995909692931, 6.073348898440903),
            (6.15896791172235, 6.072565915063327),
            (6.1580713908097025, 6.066553251818126),
            (6.1581358588209625, 6.06658675335378),
            (6.168598901005673, 6.065003581345385),
            (6.167145411940503, 6.057840734720534),
            (6.166969298841643, 6.0577715076509175),
            (6.180561020495581, 6.054981533438271),
            (6.178392175110268, 6.046570895240015),
            (6.196771975131917, 6.051653906703299),
            (6.196774649890351, 6.051653359085625),
            (6.178349058600354, 6.0465576723221),
            (6.196026535229969, 6.041954429820484),
            (6.1929456065317865, 6.032151062041825),
            (6.217782688783693, 6.03628909401626),
            (6.217793410169172, 6.036286301911181),
            (6.192963802712249, 6.032149465754932),
            (8.259794517876792, 5.376855250448292),
            (8.614971771361517, 5.436030298471755),
            (8.234180300953078, 5.810863448307222),
            (8.234180304678368, 5.810863450169867),
            (8.056358042629647, 5.985903292894667),
            (8.030092402817893, 6.011757947504824),
            (7.951295494558501, 6.089321911335295),
            (7.746439560773062, 6.290972411632842),
            (7.6464006579390045, 6.389445981011098),
            (7.596350267054724, 6.438713220879739),
            (7.59635027636795, 6.4387132227423844),
            (7.111080476539421, 6.91638989746601),
            (6.992088326709556, 7.033520147204703),
            (6.986772045018363, 7.067463273182815),
            (7.035732192443895, 7.00796148180992),
            (6.986772043155717, 7.067463286221331),
            (7.035732196169185, 7.00796148180992),
            (6.986772041293072, 7.067463293671912),
            (7.020322184534955, 7.026689440012282),
            (7.03573219803183, 7.00796148180992),
            (7.023080795528578, 7.0233368705961166),
            (7.0357321998944755, 7.00796148180992),
            (7.00131336179583, 7.049791073426908),
            (6.986772039430427, 7.0674633029851375),
            (6.986772039430427, 7.067463308573073),
            (7.035732203619766, 7.00796148180992),
            (6.911622756617355, 7.158793061971968),
            (6.868493252890396, 7.211208820343321),
            (6.846949727731037, 7.237390898168391),
            (6.8231865051111456, 7.266270607710188),
            (6.805429439516949, 7.287850959226793),
            (6.781491113351869, 7.316943466663664),
            (6.781491104038643, 7.316943466663664),
            (6.723545090751934, 7.313413761556452),
            (6.708666268261361, 7.31250744313032),
            (6.342875951426315, 7.672574143857068),
            (6.2137096538117405, 7.799719348550147),
            (6.142673154818105, 7.869644323364204),
            (6.119485768946099, 7.892468892038172),
            (5.994490216942715, 8.015508592129057),
        ]);
        let cut = ring(&[
            (5.854022970795631, 8.153777927160263),
            (5.742931175945576, 7.857296408467872),
            (6.13387937075366, 6.0904167090778625),
            (6.623288570344448, 7.396549180150032),
            (6.213709665834903, 7.799719348549843),
            (6.119485779106617, 7.892468884587288),
            (5.854022970795631, 8.153777927160263),
        ]);
        let u = tidy_by(tidy_by(covered, TIDY).union(&cut), TIDY);
        assert!(vertices(&u) < 200, "{} corners", vertices(&u));
        assert!(
            (u.unsigned_area() - 2.868058).abs() < 1e-6,
            "{}",
            u.unsigned_area()
        );
    }
}
