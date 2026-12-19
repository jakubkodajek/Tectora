//! The wall area of a job (DACAD's `Stena` group).

use super::departure::{depart, only_part, without_objects};
use super::{Engine, cleaned, generate_project, with_tower_shafts};
use crate::geom::Point2;
use crate::model::{Project, RoofPart};
use crate::openings::{inside, plan};
use crate::result::RoofGeometry;

/// The wall area of the project (DACAD's `Stena` group): every roof that
/// [`generate_project`] gives has one. `None` for a flat roof and where a
/// building has no roof.
///
/// Where the standard calculation gives the roofs, the area is its wall
/// stage's. Where it stops and a building is calculated another way
/// ([`depart`]), that building's walls are measured under the roof it got
/// ([`wall_area_under`]), the same way the wall stage measures them.
pub fn wall_area(project: &Project) -> Option<f64> {
    wall_area_with(project, super::DEFAULT_ENGINE)
}

/// [`wall_area`] under the roofs the roof core `engine` gives
/// ([`super::generate_project_with`]). With [`Engine::Own`], where the own
/// core gives the job's roof, every building's walls are measured under
/// the roof the own core gives it standing alone ([`wall_area_under`], as
/// the wall stage measures each building before the roofs are joined); a
/// building it gives no roof alone is measured as with the port. Where the
/// own core refuses the job, the area is the port's, as its roof is.
pub fn wall_area_with(project: &Project, engine: Engine) -> Option<f64> {
    if project.flat_roof {
        return None;
    }
    let (clean, _, _) = cleaned(project);
    if engine == Engine::Own && crate::own::generate_shafted(&with_tower_shafts(&clean)).is_ok() {
        let mut total = 0.0;
        for k in 0..clean.parts.len() {
            let one = without_objects(&only_part(&clean, k));
            total += match crate::own::generate_project(&one) {
                Ok(geos) => wall_area_under(&one.parts[0], geos.first()?)?,
                Err(_) => port_wall_area_alone(&one)?,
            };
        }
        return (!clean.parts.is_empty() && total.is_finite()).then_some(total);
    }
    if let Ok(a) = crate::engine::wall_area(&clean) {
        return Some(a);
    }
    // The buildings one by one: the wall stage measures every building
    // under its own roof, before the roofs are joined.
    let mut total = 0.0;
    for k in 0..clean.parts.len() {
        let one = without_objects(&only_part(&clean, k));
        total += port_wall_area_alone(&one)?;
    }
    (!clean.parts.is_empty() && total.is_finite()).then_some(total)
}

/// The wall area of the one building of `one` (without objects) by the
/// port: its wall stage, or under the roof a departure gives it.
fn port_wall_area_alone(one: &Project) -> Option<f64> {
    match crate::engine::wall_area(one) {
        Ok(a) => Some(a),
        Err(crate::engine::Failure::Dacad(e)) => {
            let geo = depart(one, e.kind)?;
            wall_area_under(&one.parts[0], &geo)
        }
        Err(crate::engine::Failure::Ours(_)) => None,
    }
}

/// The area of the walls of `part` (counter-clockwise) from the ground up
/// to its roof `geo`, built the way DACAD's wall stage builds the wall
/// polygons from the core's result (`coresol/walls.rs`, which this
/// follows step by step on the roof's faces instead of the core SOL):
///
/// 1. every roof face against its own wall: the stretches of the wall
///    inside the face's outline, at the face's height;
/// 2. a sloped wall without a face of its own (in line with another wall,
///    or its plane joined with another's) against the faces in its plane;
/// 3. every wall still open (a gable; a face that does not cover its
///    wall) against the other faces in turn, until one covers it whole;
/// 4. stretches at the ground and outlines that repeat another's are
///    dropped; every stretch left stands down to z = 0.
///
/// Equal to the wall stage's area within 1e-3 m² on the catalogue roofs
/// (test `the_measured_wall_area_is_the_wall_stages`).
pub(crate) fn wall_area_under(part: &RoofPart, geo: &RoofGeometry) -> Option<f64> {
    use crate::sweep::join::Plane;
    type P3 = [f64; 3];
    /// The wall stage's point tolerance, m.
    const T: f64 = 0.01;
    /// Its tolerance for matching outlines, m.
    const T25: f64 = 0.025;
    let pts = part.outline();
    let n = pts.len();
    let faces: Vec<(usize, Vec<Point2>, Plane)> = geo
        .faces
        .iter()
        .filter(|f| f.edge < n && f.pitch_deg < 89.9 && f.polygon.len() >= 3)
        .map(|f| (f.edge, plan(f), Plane::of(f)))
        .collect();
    let eq2 = |p: Point2, q: Point2| (p.x - q.x).abs() < T && (p.y - q.y).abs() < T;
    let eq3 = |p: P3, q: P3, t: f64| (0..3).all(|k| (p[k] - q[k]).abs() < t);
    // The crossing list of wall `k` against face `j`: the wall's ends
    // (flags 1 and 2) and where the lines of the face's sides cross the
    // wall's line (flag 0), sorted by x, then y.
    let collect = |(a, b): (Point2, Point2), j: usize| -> Vec<(Point2, u8)> {
        let mut out = vec![(a, 1u8), (b, 2u8)];
        let poly = &faces[j].1;
        let m = poly.len();
        for i in 0..m {
            let (c, d) = (poly[i], poly[(i + 1) % m]);
            let den = (d.x - c.x) * (b.y - a.y) - (d.y - c.y) * (b.x - a.x);
            if den.abs() < 1e-9 {
                continue;
            }
            let t = ((a.x - c.x) * (b.y - a.y) - (a.y - c.y) * (b.x - a.x)) / den;
            let o = Point2::new(c.x + (d.x - c.x) * t, c.y + (d.y - c.y) * t);
            let within = o.x >= c.x.min(d.x) - T
                && o.x <= c.x.max(d.x) + T
                && o.y >= c.y.min(d.y) - T
                && o.y <= c.y.max(d.y) + T;
            if within && !out.iter().any(|&(q, f)| f == 0 && eq2(o, q)) {
                out.push((o, 0));
            }
        }
        // The wall stage's two bubble passes (by x, then by y among equal
        // x), which keep the wall's ends before a crossing at one place.
        let m = out.len();
        let mut swapped = true;
        while swapped {
            swapped = false;
            for i in 0..m - 1 {
                if out[i + 1].0.x < out[i].0.x - T {
                    out.swap(i, i + 1);
                    swapped = true;
                }
            }
        }
        swapped = true;
        while swapped {
            swapped = false;
            for i in 0..m - 1 {
                if (out[i + 1].0.x - out[i].0.x).abs() < T && out[i + 1].0.y < out[i].0.y - T {
                    out.swap(i, i + 1);
                    swapped = true;
                }
            }
        }
        out
    };
    let on_or_in = |poly: &[Point2], p: Point2| {
        inside(poly, p) || crate::sweep::join::near_boundary(poly, p, T)
    };
    // Walks wall `k`'s list against face `j`, adding the stretches inside
    // the face to `segs`; false when a stretch of the wall is not inside.
    let walk = |segs: &mut Vec<(P3, P3)>, j: usize, list: &[(Point2, u8)]| -> bool {
        let (poly, plane) = (&faces[j].1, &faces[j].2);
        let (mut all, mut within, mut prev) = (true, false, Point2::new(0.0, 0.0));
        for &(cur, flag) in list {
            if within && !eq2(cur, prev) {
                let mid = Point2::new((cur.x + prev.x) / 2.0, (cur.y + prev.y) / 2.0);
                if !on_or_in(poly, mid) {
                    all = false;
                } else {
                    let (p, q) = (
                        [prev.x, prev.y, plane.z(prev)],
                        [cur.x, cur.y, plane.z(cur)],
                    );
                    let known = segs.iter().any(|&(a, b)| {
                        (eq3(p, a, T) && eq3(q, b, T)) || (eq3(p, b, T) && eq3(q, a, T))
                    });
                    if !eq3(p, q, T) && !known {
                        segs.push((p, q));
                    }
                }
            }
            if within && eq2(cur, prev) {
                continue;
            }
            if flag != 0 {
                within = !within;
            }
            prev = cur;
        }
        all
    };
    // The wall faces: every roof face with its wall, and every wall
    // without a roof face.
    struct Item {
        wall: usize,
        own: Option<usize>,
        /// The wall's line as the wall stage takes it (see `line_of`).
        line: (Point2, Point2),
        segs: Vec<([f64; 3], [f64; 3])>,
        ok: bool,
    }
    // The core gives a wall with a roof face its line as far as the wall
    // stands: past an inner corner it runs on under its own face until
    // that face ends (a higher wing's side wall standing on the house's
    // roof; the house wall over a lower wing's roof). Here: until the
    // face's outline or the next corner of the building on the line, and
    // no stretch twice.
    let mut claimed: Vec<(Point2, Point2)> = Vec::new();
    let mut line_of = |k: usize, j: usize| -> (Point2, Point2) {
        let (mut a, mut b) = (pts[k], pts[(k + 1) % n]);
        let poly = &faces[j].1;
        // The wall's end, the corner before or after it, the way out.
        for (end, from, beside, neighbour) in [
            (b, a, pts[(k + 2) % n], (k + 1) % n),
            (a, b, pts[(k + n - 1) % n], (k + n - 1) % n),
        ] {
            // Only a wall whose eave is higher than its neighbour's.
            if part.edges[k].eave_height < part.edges[neighbour].eave_height + T {
                continue;
            }
            let len = from.distance(end);
            let (ux, uy) = ((end.x - from.x) / len, (end.y - from.y) / len);
            // An inner corner: the neighbouring wall turns away to the
            // outside (the right of a counter-clockwise outline).
            let turn = ux * (beside.y - end.y) - uy * (beside.x - end.x);
            let inner = if end == b { turn < -1e-9 } else { turn > 1e-9 };
            if !inner {
                continue;
            }
            let along = |p: Point2| {
                (
                    (p.x - end.x) * ux + (p.y - end.y) * uy,
                    (p.x - end.x) * uy - (p.y - end.y) * ux,
                )
            };
            let mut stops: Vec<f64> = pts
                .iter()
                .map(|&p| along(p))
                .filter(|&(s, off)| s > T && off.abs() < T)
                .map(|(s, _)| s)
                .collect();
            let m = poly.len();
            for i in 0..m {
                let (c, d) = (along(poly[i]), along(poly[(i + 1) % m]));
                if (c.1 > 0.0) != (d.1 > 0.0) {
                    let sx = c.0 + (d.0 - c.0) * c.1 / (c.1 - d.1);
                    if sx > T {
                        stops.push(sx);
                    }
                }
            }
            let Some(stop) = stops.into_iter().reduce(f64::min) else {
                continue;
            };
            let at = |t: f64| Point2::new(end.x + ux * t, end.y + uy * t);
            let mid = at(stop / 2.0);
            let free = !claimed
                .iter()
                .any(|&(p, q)| crate::sweep::join::near_boundary(&[p, q], mid, T));
            if on_or_in(poly, mid) && free {
                claimed.push((end, at(stop)));
                if end == b {
                    b = at(stop);
                } else {
                    a = at(stop);
                }
            }
        }
        (a, b)
    };
    // The wall's own first plane, where it is sloped.
    let plane_of = |k: usize| -> Option<Plane> {
        let e = &part.edges[k];
        let (a, b) = (pts[k], pts[(k + 1) % n]);
        let len = a.distance(b);
        if e.is_gable() || e.direction_rad.is_some() {
            return None;
        }
        let tan = e.pitch_deg.to_radians().tan();
        let (mx, my) = ((b.y - a.y) / len, -(b.x - a.x) / len);
        Some(Plane {
            a: -mx * tan,
            b: -my * tan,
            c: e.eave_height + tan * (e.overhang + mx * a.x + my * a.y),
        })
    };
    let in_plane = |mine: &Plane, j: usize| {
        let f = &faces[j].2;
        (f.a - mine.a).abs() < T && (f.b - mine.b).abs() < T && (f.c - mine.c).abs() < T
    };
    let mut items: Vec<Item> = Vec::new();
    for k in 0..n {
        if pts[k].distance(pts[(k + 1) % n]) < 1e-9 {
            continue;
        }
        let own: Vec<usize> = (0..faces.len()).filter(|&j| faces[j].0 == k).collect();
        if own.is_empty() {
            // A sloped wall whose face another wall carries stands under
            // that face.
            let carried =
                plane_of(k).and_then(|mine| (0..faces.len()).find(|&j| in_plane(&mine, j)));
            items.push(Item {
                wall: k,
                own: None,
                line: carried.map_or((pts[k], pts[(k + 1) % n]), |j| line_of(k, j)),
                segs: Vec::new(),
                ok: false,
            });
        }
        let line = own.first().map(|&j| line_of(k, j));
        for j in own {
            items.push(Item {
                wall: k,
                own: Some(j),
                line: line.unwrap_or((pts[k], pts[(k + 1) % n])),
                segs: Vec::new(),
                ok: false,
            });
        }
    }
    for it in items.iter_mut() {
        if let Some(j) = it.own {
            let list = collect(it.line, j);
            if list.len() > 2 {
                it.ok = walk(&mut it.segs, j, &list);
            }
        }
    }
    for it in items.iter_mut().filter(|it| it.own.is_none()) {
        let Some(mine) = plane_of(it.wall) else {
            continue;
        };
        for j in 0..faces.len() {
            if !in_plane(&mine, j) {
                continue;
            }
            let list = collect(it.line, j);
            if list.len() != 2 && walk(&mut it.segs, j, &list) {
                it.ok = true;
                break;
            }
        }
    }
    for it in items.iter_mut().filter(|it| !it.ok) {
        for j in 0..faces.len() {
            if it.own == Some(j) {
                continue;
            }
            let list = collect(it.line, j);
            if list.len() != 2 && walk(&mut it.segs, j, &list) {
                break;
            }
        }
    }
    for it in items.iter_mut() {
        it.segs.retain(|(p, q)| !(p[2].abs() < T && q[2].abs() < T));
    }
    for i in 0..items.len() {
        for j in 0..items.len() {
            if i == j || items[i].segs.len() != items[j].segs.len() {
                continue;
            }
            let same = |a: &(P3, P3), b: &(P3, P3)| {
                (eq3(a.0, b.0, T25) && eq3(a.1, b.1, T25))
                    || (eq3(a.1, b.0, T25) && eq3(a.0, b.1, T25))
            };
            if items[i]
                .segs
                .iter()
                .all(|a| items[j].segs.iter().any(|b| same(a, b)))
            {
                items[j].segs.clear();
            }
        }
    }
    let total: f64 = items
        .iter()
        .flat_map(|it| &it.segs)
        .map(|(p, q)| (p[2] + q[2]) / 2.0 * (q[0] - p[0]).hypot(q[1] - p[1]))
        .sum();
    (total.is_finite() && total > 0.0).then_some(total)
}

/// For tests: [`wall_area_under`] for the one building of `project`
/// (counter-clockwise) under the roof the calculation gives it.
#[doc(hidden)]
pub fn measured_wall_area(project: &Project) -> Option<f64> {
    let geos = generate_project(project);
    wall_area_under(project.parts.first()?, geos.first()?)
}
