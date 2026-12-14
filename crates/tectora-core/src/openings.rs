//! Roof windows and chimneys, applied to generated roof faces.
//!
//! Checked against roofs calculated by DACAD itself (cases C24–C28):
//!
//! * A window deducts `width × height` from the face it sits on (both
//!   measured in the roof plane) and adds no lines.
//! * A chimney is a plan polygon. Each face loses the part of it inside the
//!   face, as plan area / cos(pitch). Its sides become wall-abutment lines:
//!   WV on the downhill side and WH uphill for sides level in the roof
//!   plane, WS for all others. Roof lines
//!   (e.g. the ridge) inside the chimney are removed.
//! * A roof opening (DACAD: Öffnung) is cut like a chimney, but per DACAD.HLP
//!   (topic "Öffnung") its sides are roof edges: the uphill side is an eave
//!   of the roof above, the downhill side a Pult of the roof below and the
//!   others verges (OL/OR when square to the eave, otherwise OS). Its full
//!   sloped area is deducted under every norm. Checked against DACAD runs
//!   OP1-OP4 (/mnt/project-files/dacad-round/openings/).

use geo::{Area, BooleanOps, MultiPolygon};

use crate::geom::{Point2, signed_area};
use crate::model::{Chimney, Project, RoofWindow};
use crate::result::{
    LineKind, Opening, OpeningKind, RoofFace, RoofGeometry, RoofLine, VergeSide, WindowCut,
};
use crate::sweep::join::to_geo;

pub use crate::calc::{
    core_runs, departure_runs, generate_project, measured_wall_area, retry, wall_area,
    with_tower_shafts,
};

const TOL: f64 = 1e-9;
/// A side counts as level in the roof plane (WV/WH) only when it is square
/// to the slope; every oblique side is WS (DACAD cases C32–C36).
const LEVEL: f64 = 1.0 - 1e-6;

/// The project's dormers, cut into the roofs they sit on.
fn apply_dormers(project: &Project, geos: &mut [RoofGeometry]) {
    for d in &project.dormers {
        let host = d.host_wall.and_then(|[a, b]| {
            project.parts.iter().find_map(|part| {
                let n = part.edges.len();
                (0..n).find_map(|i| {
                    let e = &part.edges[i];
                    let next = part.edges[(i + 1) % n].start;
                    (e.start.distance(a) < 1e-3 && next.distance(b) < 1e-3)
                        .then(|| (e.clone(), next))
                })
            })
        });
        crate::dormer::apply_dormer(geos, d, host.as_ref());
    }
}

/// Dormers, windows and chimneys, then the line clean-up.
pub(crate) fn apply_extras(project: &Project, geos: &mut Vec<RoofGeometry>) {
    apply_dormers(project, geos);
    for w in &project.windows {
        apply_window(geos, w);
    }
    let walls: Vec<(Point2, Point2)> = project
        .parts
        .iter()
        .flat_map(|p| {
            let o = p.outline();
            (0..o.len()).map(move |i| (o[i], o[(i + 1) % o.len()]))
        })
        .collect();
    // A non-convex chimney or opening makes DACAD's core give up
    // (FUN_00da53f0: "Nicht konvexer Schornstein/Öffnung %d wird
    // ignoriert!") and the calculation yields no roof at all, whatever the
    // order (DACAD runs dacad-penetrations P1a–P1c).
    let cutouts: Vec<(&Chimney, bool)> = project
        .chimneys
        .iter()
        .map(|c| (c, false))
        .chain(project.roof_openings.iter().map(|o| (o, true)))
        .collect();
    if cutouts.iter().any(|(c, _)| !dacad_convex(&c.corners)) {
        *geos = vec![RoofGeometry::default(); geos.len()];
        return;
    }
    for geo in geos.iter_mut() {
        for &(c, hole) in &cutouts {
            apply_cutout(geo, c, hole, &walls);
        }
    }
    for geo in geos.iter_mut() {
        // With more than one roof DACAD's C++ model intersection derives
        // the lines again and gives the covered remainder back (TRAING06).
        if project.parts.len() == 1 {
            drop_covered_lines(geo);
        }
        merge_collinear(&mut geo.lines);
        split_verges_at_knicks(&mut geo.lines);
    }
}

/// DACAD's convexity test for a chimney (FUN_00da6920): no two turns of
/// opposite sign between its consecutive sides, in f32 input. Like DACAD
/// it skips the turn back into the first corner.
pub fn dacad_convex(corners: &[Point2]) -> bool {
    let p: Vec<(f64, f64)> = corners
        .iter()
        .map(|c| (c.x as f32 as f64, c.y as f32 as f64))
        .collect();
    let n = p.len();
    let (mut left, mut right) = (0, 0);
    for i in 0..n.saturating_sub(1) {
        let (a, b, c) = (p[i], p[i + 1], p[(i + 2) % n]);
        let turn = (c.1 - b.1) * (b.0 - a.0) - (c.0 - b.0) * (b.1 - a.1);
        if turn > 0.0 {
            left += 1;
        } else if turn < 0.0 {
            right += 1;
        }
    }
    left == 0 || right == 0
}

/// A piece of a ridge, hip, valley or knick with one of its own planes on
/// top on both sides is no roof line: there that plane passes over the other, and
/// DACAD's merge pass (FUN_00da4ec0) makes the lower face's edge code 17
/// (DACAD variants of mass case R1_0368: a bay's ridge under the higher
/// roof's overhang). Under a dormer face the host's lines stay (R1_0398
/// variants).
fn drop_covered_lines(geo: &mut RoofGeometry) {
    use crate::sweep::join::Plane;
    let faces: Vec<(Vec<Point2>, Plane, bool)> = geo
        .faces
        .iter()
        .filter(|f| signed_area(&plan(f)).abs() > 1e-6)
        .map(|f| (plan(f), Plane::of(f), f.edge == usize::MAX))
        .collect();
    let top = |p: Point2| {
        faces
            .iter()
            .filter(|(poly, _, _)| inside(poly, p))
            .max_by(|a, b| a.1.z(p).total_cmp(&b.1.z(p)))
            .filter(|f| !f.2)
            .map(|f| (&f.1, f as *const _))
    };
    // DACAD's merge keeps the shorter edge, of the plane on top, only where
    // the lower face's edge touches an abutment.
    let abutments: Vec<[f64; 3]> = geo
        .lines
        .iter()
        .filter(|l| {
            matches!(
                l.kind,
                LineKind::AbutmentFront | LineKind::AbutmentBack | LineKind::AbutmentSide
            )
        })
        .flat_map(|l| [l.a, l.b])
        .collect();
    let mut out = Vec::with_capacity(geo.lines.len());
    for l in std::mem::take(&mut geo.lines) {
        let (a, b) = (Point2::new(l.a[0], l.a[1]), Point2::new(l.b[0], l.b[1]));
        let len = a.distance(b);
        let touches = abutments
            .iter()
            .any(|&p| dist3_(p, l.a) < 0.02 || dist3_(p, l.b) < 0.02);
        if !matches!(
            l.kind,
            LineKind::Ridge | LineKind::Hip | LineKind::Valley | LineKind::Knick
        ) || len < 1e-6
            || !touches
        {
            out.push(l);
            continue;
        }
        // Pieces between the face corners on the line.
        let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
        let mut ts = vec![0.0, 1.0];
        for (poly, _, _) in &faces {
            for q in poly {
                let t = ((q.x - a.x) * ux + (q.y - a.y) * uy) / len;
                let off = ((q.x - a.x) * -uy + (q.y - a.y) * ux).abs();
                if off < 1e-6 && t > 1e-9 && t < 1.0 - 1e-9 {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
        let mut keep: Vec<(f64, f64)> = Vec::new();
        for w in ts.windows(2) {
            let t = (w[0] + w[1]) / 2.0;
            let m = Point2::new(a.x + t * len * ux, a.y + t * len * uy);
            const D: f64 = 1e-4;
            let (pl, pr) = (
                Point2::new(m.x - D * uy, m.y + D * ux),
                Point2::new(m.x + D * uy, m.y - D * ux),
            );
            let (left, right) = (top(pl), top(pr));
            // ... over a face below it.
            #[allow(clippy::type_complexity)]
            let under = |p: Point2, over: Option<(&Plane, *const (Vec<Point2>, Plane, bool))>| {
                over.is_some_and(|(o, _)| {
                    faces
                        .iter()
                        .any(|(poly, q, _)| inside(poly, p) && !q.same(o) && q.z(p) < o.z(p) - 1e-9)
                })
            };
            let passes = under(pl, left) || under(pr, right);
            // The plane on top must be one of the line's own planes.
            let z = lerp3(l.a, l.b, t)[2];
            // Two faces of that plane: one face around the line is a flaw
            // of ours, not a plane passing over.
            let covered = matches!((left, right),
                (Some((p, f)), Some((q, g))) if f != g && p.same(q) && (p.z(m) - z).abs() < 1e-4)
                && passes;
            if covered {
                continue;
            }
            match keep.last_mut() {
                Some(k) if (k.1 - w[0]).abs() < 1e-9 => k.1 = w[1],
                _ => keep.push((w[0], w[1])),
            }
        }
        for (s, e) in keep {
            out.push(RoofLine {
                a: lerp3(l.a, l.b, s),
                b: lerp3(l.a, l.b, e),
                ..l.clone()
            });
        }
    }
    geo.lines = out;
}

/// Joins lines of the same kind that continue each other, as DACAD lists
/// them: cutting roofs against each other leaves them in pieces.
///
/// The joins are those of the first way it was written, which compared
/// every line with every other one and started again after each join (the
/// first pair in the order of the list joins first, the later line goes by
/// `swap_remove`): with the ends of the lines in a grid it finds the same
/// pairs in the same order without comparing far lines, and each step is
/// counted in the work bound (round 4 ARCH-402: 300 chimneys of 300
/// corners over each other ran 53 s, uncounted).
pub(crate) fn merge_collinear(lines: &mut Vec<RoofLine>) {
    lines.retain(|l| l.length() > 1e-6);
    // Two walls' eaves stay apart where another line starts between them,
    // even on one straight line (mass case R1_0229).
    let mut ends = NearGrid::default();
    for l in lines.iter().filter(|l| l.kind != LineKind::Eave) {
        ends.insert(l.a, usize::MAX);
        ends.insert(l.b, usize::MAX);
    }
    crate::work::tick(lines.len());
    // Lines by id (their first place); where each id is now.
    let mut id_at: Vec<usize> = (0..lines.len()).collect();
    let mut pos_of: Vec<usize> = (0..lines.len()).collect();
    let (mut starts, mut stops) = (NearGrid::default(), NearGrid::default());
    for (id, l) in lines.iter().enumerate() {
        starts.insert(l.a, id);
        stops.insert(l.b, id);
    }
    // Rows (lines that may join a later one) before `next` are known to
    // join nothing, except those in `dirty`; the first row that joins is
    // the smallest of `dirty` and `next` onwards.
    let mut next = 0;
    let mut dirty = std::collections::BTreeSet::new();
    let mut ids = Vec::new();
    let mut found = Vec::new();
    loop {
        let row = dirty.first().copied().unwrap_or(next);
        if row >= lines.len() {
            break;
        }
        let grids = [&starts, &stops, &ends];
        let Some((j, end)) = first_join(lines, grids, &pos_of, &mut ids, row) else {
            if row < next {
                dirty.remove(&row);
            } else {
                next += 1;
            }
            continue;
        };
        dirty.remove(&row);
        let id = id_at[row];
        stops.remove(lines[row].b, id);
        lines[row].b = end;
        stops.insert(end, id);
        let (gone, last) = (id_at[j], lines.len() - 1);
        starts.remove(lines[j].a, gone);
        stops.remove(lines[j].b, gone);
        lines.swap_remove(j);
        id_at.swap_remove(j);
        dirty.remove(&last);
        if j != last {
            pos_of[id_at[j]] = j;
            if j < next {
                dirty.insert(j);
            }
        }
        next = next.min(lines.len());
        // The joined line again, and every earlier row that may now join
        // it.
        let p = pos_of[id];
        if p < next {
            dirty.insert(p);
        }
        let (a, b) = (lines[p].a, lines[p].b);
        found.clear();
        found.extend(stops.near(a).chain(stops.near(b)).map(|(_, k)| pos_of[k]));
        crate::work::tick(NearGrid::LOOKUP + found.len());
        dirty.extend(found.iter().copied().filter(|&q| q < next));
    }
}

/// The first line `j` (by place) that line `i` of [`merge_collinear`]
/// joins, and the new end of `i`; `grids` hold the lines' starts and ends
/// by id and the ends of the lines that keep eaves apart.
fn first_join(
    lines: &[RoofLine],
    [starts, stops, ends]: [&NearGrid; 3],
    pos_of: &[usize],
    ids: &mut Vec<usize>,
    i: usize,
) -> Option<(usize, [f64; 3])> {
    let b = lines[i].b;
    ids.clear();
    ids.extend(
        starts
            .near(b)
            .chain(stops.near(b))
            .map(|(_, id)| pos_of[id]),
    );
    ids.sort_unstable();
    ids.dedup();
    crate::work::tick(NearGrid::LOOKUP + ids.len());
    let split = |l: &RoofLine, p: [f64; 3]| {
        l.kind == LineKind::Eave && ends.near(p).any(|(e, _)| near_point(e, p))
    };
    ids.iter().find_map(|&j| {
        if i == j || lines[i].dacad_code() != lines[j].dacad_code() {
            return None;
        }
        let (di, dj) = (line_dir(&lines[i]), line_dir(&lines[j]));
        let cos = di[0] * dj[0] + di[1] * dj[1] + di[2] * dj[2];
        if cos > 1.0 - 1e-9 && near_point(lines[i].b, lines[j].a) {
            (!split(&lines[i], lines[i].b)).then_some((j, lines[j].b))
        } else if cos < -1.0 + 1e-9 && near_point(lines[i].b, lines[j].b) {
            (!split(&lines[i], lines[i].b)).then_some((j, lines[j].a))
        } else {
            None
        }
    })
}

/// Whether `p` and `q` are one point of [`merge_collinear`].
fn near_point(p: [f64; 3], q: [f64; 3]) -> bool {
    (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6 && (p[2] - q[2]).abs() < 1e-6
}

/// The unit direction of `l` ([`merge_collinear`]).
fn line_dir(l: &RoofLine) -> [f64; 3] {
    let d = [l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-12);
    [d[0] / n, d[1] / n, d[2] / n]
}

/// Points with an id in cells of [`NearGrid::CELL`]: every point within
/// 1e-6 m of a point on each axis ([`near_point`]) is in its cell or a
/// neighbouring one, also after the rounding of the division.
#[derive(Default)]
struct NearGrid {
    cells: std::collections::HashMap<[i64; 3], Vec<([f64; 3], usize)>>,
}

impl NearGrid {
    const CELL: f64 = 2e-6;
    /// Steps of the work bound one look-up in two grids counts: 54 cells,
    /// about 0.6 µs of a release build, at about 10 ns a step.
    const LOOKUP: usize = 64;

    fn cell(p: [f64; 3]) -> [i64; 3] {
        // `as` saturates, and NaN gives 0: such a point is near nothing.
        p.map(|v| (v / Self::CELL).floor() as i64)
    }

    fn insert(&mut self, p: [f64; 3], id: usize) {
        self.cells.entry(Self::cell(p)).or_default().push((p, id));
    }

    fn remove(&mut self, p: [f64; 3], id: usize) {
        if let Some(v) = self.cells.get_mut(&Self::cell(p))
            && let Some(k) = v.iter().position(|&(_, i)| i == id)
        {
            v.swap_remove(k);
        }
    }

    /// The points in the cell of `p` and its 26 neighbours.
    fn near(&self, p: [f64; 3]) -> impl Iterator<Item = ([f64; 3], usize)> + '_ {
        let c = Self::cell(p);
        (0..27).flat_map(move |k| {
            let d = [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1];
            let key = [
                c[0].saturating_add(d[0]),
                c[1].saturating_add(d[1]),
                c[2].saturating_add(d[2]),
            ];
            self.cells.get(&key).into_iter().flatten().copied()
        })
    }
}

#[cfg(test)]
/// [`merge_collinear`] as it was first written: every line against
/// every other one, from the start again after each join (round 4
/// ARCH-402: the reference its output is checked against).
fn merge_collinear_by_pairs(lines: &mut Vec<RoofLine>) {
    let dir = |l: &RoofLine| {
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]];
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-12);
        [d[0] / n, d[1] / n, d[2] / n]
    };
    let near = |p: [f64; 3], q: [f64; 3]| {
        (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6 && (p[2] - q[2]).abs() < 1e-6
    };
    lines.retain(|l| l.length() > 1e-6);
    // Two walls' eaves stay apart where another line starts between them,
    // even on one straight line (mass case R1_0229).
    let ends: Vec<[f64; 3]> = lines
        .iter()
        .filter(|l| l.kind != LineKind::Eave)
        .flat_map(|l| [l.a, l.b])
        .collect();
    let split =
        |l: &RoofLine, p: [f64; 3]| l.kind == LineKind::Eave && ends.iter().any(|&e| near(e, p));
    loop {
        let mut joined = false;
        'outer: for i in 0..lines.len() {
            for j in 0..lines.len() {
                if i == j || lines[i].dacad_code() != lines[j].dacad_code() {
                    continue;
                }
                let (di, dj) = (dir(&lines[i]), dir(&lines[j]));
                let cos = di[0] * dj[0] + di[1] * dj[1] + di[2] * dj[2];
                if cos > 1.0 - 1e-9 && near(lines[i].b, lines[j].a) {
                    if split(&lines[i], lines[i].b) {
                        continue;
                    }
                    lines[i].b = lines[j].b;
                } else if cos < -1.0 + 1e-9 && near(lines[i].b, lines[j].b) {
                    if split(&lines[i], lines[i].b) {
                        continue;
                    }
                    lines[i].b = lines[j].a;
                } else {
                    continue;
                }
                lines.swap_remove(j);
                joined = true;
                break 'outer;
            }
        }
        if !joined {
            break;
        }
    }
}

/// DACAD ends a verge where a pitch break (Knick) meets it, even when both
/// definitions have the same pitch and the verge runs on straight (mass
/// cases R1_0166, R1_0197).
fn split_verges_at_knicks(lines: &mut Vec<RoofLine>) {
    let ends: Vec<[f64; 3]> = lines
        .iter()
        .filter(|l| l.kind == LineKind::Knick)
        .flat_map(|l| [l.a, l.b])
        .collect();
    let mut out = Vec::with_capacity(lines.len());
    for l in lines.drain(..) {
        if l.kind != LineKind::Verge {
            out.push(l);
            continue;
        }
        let len = l.length();
        let mut ts: Vec<f64> = ends
            .iter()
            .filter_map(|&p| {
                let t = (0..3)
                    .map(|k| (p[k] - l.a[k]) * (l.b[k] - l.a[k]))
                    .sum::<f64>()
                    / (len * len);
                let foot = lerp3(l.a, l.b, t);
                let d = (0..3).map(|k| (p[k] - foot[k]).powi(2)).sum::<f64>().sqrt();
                (t * len > 1e-6 && (1.0 - t) * len > 1e-6 && d < 1e-6).then_some(t)
            })
            .collect();
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|x, y| (*x - *y).abs() * len < 1e-6);
        let mut t0 = 0.0;
        for t in ts.into_iter().chain(std::iter::once(1.0)) {
            out.push(RoofLine {
                a: lerp3(l.a, l.b, t0),
                b: lerp3(l.a, l.b, t),
                ..l.clone()
            });
            t0 = t;
        }
    }
    *lines = out;
}

/// Plan outline of a face.
pub(crate) fn plan(face: &RoofFace) -> Vec<Point2> {
    face.polygon
        .iter()
        .map(|p| Point2::new(p[0], p[1]))
        .collect()
}

/// Unit uphill direction in plan and `tan(pitch)` of a face's plane.
pub(crate) fn slope(face: &RoofFace) -> (Point2, f64) {
    let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
    let poly = &face.polygon;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        nx += (a[1] - b[1]) * (a[2] + b[2]);
        ny += (a[2] - b[2]) * (a[0] + b[0]);
        nz += (a[0] - b[0]) * (a[1] + b[1]);
    }
    if nz < 0.0 {
        (nx, ny, nz) = (-nx, -ny, -nz);
    }
    let h = nx.hypot(ny);
    if h < TOL || nz < TOL {
        return (Point2::new(0.0, 0.0), 0.0);
    }
    (Point2::new(-nx / h, -ny / h), h / nz)
}

pub(crate) fn dist3_(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(crate) fn inside(poly: &[Point2], p: Point2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x {
                c = !c;
            }
        }
    }
    c
}

/// The window's corner lies on the face's boundary at the eave; test a
/// point just inside it, up the slope and along the eave.
pub(crate) fn apply_window(geos: &mut [RoofGeometry], w: &RoofWindow) {
    if let Some((g, k)) = window_face(geos, w) {
        let geo = &mut geos[g];
        let d = w.width * w.height;
        geo.faces[k].area -= d;
        geo.faces[k].deducted += d;
        let cos = geo.faces[k].pitch_deg.to_radians().cos().max(0.0);
        geo.openings.push(Opening {
            kind: OpeningKind::Window,
            area: d,
            plan_area: d * cos,
        });
        geo.window_cuts.push(WindowCut {
            face: k,
            width: w.width,
            height: w.height,
        });
    }
}

/// A roof window's outline in plan: `width` level along the face it sits
/// on and `height` up its slope (shortened by the pitch in plan), from the
/// lower left corner `(x, y)`. As the editor draws it; a window on no face
/// is drawn as if on a level roof.
pub fn window_outline(geos: &[RoofGeometry], w: &RoofWindow) -> Vec<Point2> {
    let (up, tan) = window_face(geos, w)
        .and_then(|(g, k)| geos.get(g)?.faces.get(k))
        .map(slope)
        .filter(|(up, _)| up.x.hypot(up.y) > 0.5)
        .unwrap_or((Point2::new(0.0, 1.0), 0.0));
    let along = Point2::new(up.y, -up.x);
    let h = w.height / (1.0 + tan * tan).sqrt();
    let at =
        |s: f64, t: f64| Point2::new(w.x + along.x * s + up.x * t, w.y + along.y * s + up.y * t);
    vec![at(0.0, 0.0), at(w.width, 0.0), at(w.width, h), at(0.0, h)]
}

/// The face a window sits on: (geometry, face) of the first face that
/// holds a point just inside the window's corner or, where the corner lies
/// exactly on a ridge, hip or valley so that no face does, of the first
/// face whose outline holds the corner itself.
///
/// DACAD keeps each window under the wall whose face it was placed on and
/// always takes its full width × height off that face, also where the
/// window lies across a line or on another face in plan (DACAD runs P2b and
/// a window record moved onto the opposite face, 2026-11-10). So a window
/// on the roof is never left out just because its corner is on a line.
pub(crate) fn window_face(geos: &[RoofGeometry], w: &RoofWindow) -> Option<(usize, usize)> {
    for (g, geo) in geos.iter().enumerate() {
        let hit = geo.faces.iter().position(|face| {
            let (up, _) = slope(face);
            let along = Point2::new(up.y, -up.x);
            let probe = |s: f64| {
                Point2::new(
                    w.x + 1e-4 * up.x + s * 1e-4 * along.x,
                    w.y + 1e-4 * up.y + s * 1e-4 * along.y,
                )
            };
            let poly = plan(face);
            inside(&poly, probe(1.0)) || inside(&poly, probe(-1.0))
        });
        if let Some(k) = hit {
            return Some((g, k));
        }
    }
    let corner = Point2::new(w.x, w.y);
    geos.iter().enumerate().find_map(|(g, geo)| {
        geo.faces
            .iter()
            .position(|face| on_or_inside(&plan(face), corner, 1e-4))
            .map(|k| (g, k))
    })
}

/// Whether `p` lies inside the polygon or within `eps` of its outline.
pub(crate) fn on_or_inside(poly: &[Point2], p: Point2, eps: f64) -> bool {
    if inside(poly, p) {
        return true;
    }
    let n = poly.len();
    (0..n).any(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy) <= eps
    })
}

/// Sutherland–Hodgman: `subject` clipped by the convex CCW polygon `clip`.
pub(crate) fn clip_polygon(subject: &[Point2], clip: &[Point2]) -> Vec<Point2> {
    let mut out = subject.to_vec();
    let n = clip.len();
    for i in 0..n {
        let (a, b) = (clip[i], clip[(i + 1) % n]);
        let side = |p: Point2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        let input = std::mem::take(&mut out);
        let m = input.len();
        for k in 0..m {
            let (p, q) = (input[k], input[(k + 1) % m]);
            let (sp, sq) = (side(p), side(q));
            if sp >= -TOL {
                out.push(p);
            }
            if (sp >= -TOL) != (sq >= -TOL) {
                let t = sp / (sp - sq);
                out.push(Point2::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y)));
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

/// Parameter intervals of segment `a`–`b` that lie inside `poly`.
pub(crate) fn inside_spans(poly: &[Point2], a: Point2, b: Point2) -> Vec<(f64, f64)> {
    let d = Point2::new(b.x - a.x, b.y - a.y);
    let mut ts = vec![0.0, 1.0];
    let n = poly.len();
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let e = Point2::new(q.x - p.x, q.y - p.y);
        let den = d.x * e.y - d.y * e.x;
        if den.abs() < TOL {
            continue;
        }
        let w = Point2::new(p.x - a.x, p.y - a.y);
        let t = (w.x * e.y - w.y * e.x) / den;
        let u = (w.x * d.y - w.y * d.x) / den;
        if (-TOL..=1.0 + TOL).contains(&u) && t > 0.0 && t < 1.0 {
            ts.push(t);
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.windows(2)
        .filter(|s| s[1] - s[0] > 1e-9)
        .filter(|s| {
            let m = (s[0] + s[1]) / 2.0;
            inside(poly, Point2::new(a.x + m * d.x, a.y + m * d.y))
        })
        .map(|s| (s[0], s[1]))
        .collect()
}

/// `p` moved onto line `l` (its foot on the line through A and B): where a
/// deduction booked on `l` lies, exactly on the line however far within
/// the booking tolerance the hole edge ran (Fable R3-1).
pub(crate) fn onto(l: &RoofLine, p: [f64; 3]) -> [f64; 3] {
    let ab = [l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]];
    let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if l2.is_nan() || l2 < 1e-12 {
        return p;
    }
    let t = ((p[0] - l.a[0]) * ab[0] + (p[1] - l.a[1]) * ab[1] + (p[2] - l.a[2]) * ab[2]) / l2;
    lerp3(l.a, l.b, t)
}

pub(crate) fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + t * (b[0] - a[0]),
        a[1] + t * (b[1] - a[1]),
        a[2] + t * (b[2] - a[2]),
    ]
}

/// Height of a face's plane at a plan point.
fn height_at(face: &RoofFace, up: Point2, tan: f64, p: Point2) -> f64 {
    let o = face.polygon[0];
    o[2] + tan * ((p.x - o[0]) * up.x + (p.y - o[1]) * up.y)
}

/// Where two plan lines meet.
fn cross_lines(a: Point2, b: Point2, c: Point2, d: Point2) -> Option<Point2> {
    let (u, v) = (
        Point2::new(b.x - a.x, b.y - a.y),
        Point2::new(d.x - c.x, d.y - c.y),
    );
    let den = u.x * v.y - u.y * v.x;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((c.x - a.x) * v.y - (c.y - a.y) * v.x) / den;
    Some(Point2::new(a.x + t * u.x, a.y + t * u.y))
}

/// DACAD extends each chimney side across its face from where it crosses
/// the eave. Where that line passes less than POINT_EPS (2 cm) beyond the
/// end of the face's ridge, the side is turned to run through the ridge's
/// end, pivoting on the eave crossing, and its two corners slide along the
/// neighbouring sides. Crossings on the ridge itself stay (sweep
/// /mnt/project-files/dacad-chimney-ridge-end/: 19.9 mm snapped, 20.4 mm
/// not; mass case R1_0231).
fn snap_sides_to_ridge_ends(geo: &RoofGeometry, corners: &mut [Point2]) {
    const POINT_EPS: f64 = 0.02;
    let n = corners.len();
    let mid = Point2::new(
        corners.iter().map(|p| p.x).sum::<f64>() / n as f64,
        corners.iter().map(|p| p.y).sum::<f64>() / n as f64,
    );
    let Some(face) = geo.faces.iter().find(|f| inside(&plan(f), mid)) else {
        return;
    };
    let on_face = |l: &RoofLine| {
        let has = |p: [f64; 3]| {
            face.polygon
                .iter()
                .any(|q| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-6))
        };
        has(l.a) && has(l.b)
    };
    let flat = |p: [f64; 3]| Point2::new(p[0], p[1]);
    let lines_of = |k: LineKind| -> Vec<(Point2, Point2)> {
        geo.lines
            .iter()
            .filter(|l| l.kind == k && on_face(l))
            .map(|l| (flat(l.a), flat(l.b)))
            .collect()
    };
    let (eaves, ridges) = (lines_of(LineKind::Eave), lines_of(LineKind::Ridge));
    for i in 0..n {
        let (p, q) = (corners[i], corners[(i + 1) % n]);
        let Some(e) = eaves.iter().find_map(|&(a, b)| {
            let x = cross_lines(p, q, a, b)?;
            let len = a.distance(b);
            let t = ((x.x - a.x) * (b.x - a.x) + (x.y - a.y) * (b.y - a.y)) / len;
            (-TOL..=len + TOL).contains(&t).then_some(x)
        }) else {
            continue;
        };
        let end = ridges.iter().find_map(|&(a, b)| {
            let x = cross_lines(p, q, a, b)?;
            let len = a.distance(b);
            let t = ((x.x - a.x) * (b.x - a.x) + (x.y - a.y) * (b.y - a.y)) / len;
            if t < 0.0 && -t < POINT_EPS {
                Some(a)
            } else if t > len && t - len < POINT_EPS {
                Some(b)
            } else {
                None
            }
        });
        let Some(r) = end else {
            continue;
        };
        let (pp, qq) = (corners[(i + n - 1) % n], corners[(i + 2) % n]);
        if let (Some(a), Some(b)) = (cross_lines(e, r, pp, p), cross_lines(e, r, q, qq)) {
            corners[i] = a;
            corners[(i + 1) % n] = b;
        }
    }
}

/// Cuts a chimney, or with `hole` a roof opening, out of the faces.
/// Steps of the work bound [`apply_cutout`] counts per side of the object
/// and line or face corner of the roof: each side is tested against the
/// lines on several faces (about 40 ns a pair of a release build, at
/// about 10 ns a step; round 4 ARCH-402).
const CUT_STEPS: usize = 4;

fn apply_cutout(geo: &mut RoofGeometry, c: &Chimney, hole: bool, walls: &[(Point2, Point2)]) {
    let mut corners = c.corners.clone();
    if corners.len() < 3 {
        return;
    }
    // Every side of the object against every line and face corner of the
    // roof, which grows with every object cut before it: counted, so 500
    // many-cornered chimneys over each other end in the work bound
    // instead of running a minute (round 4 ARCH-402).
    let roof = geo.lines.len() + geo.faces.iter().map(|f| f.polygon.len()).sum::<usize>();
    crate::work::tick(
        CUT_STEPS
            .saturating_mul(corners.len())
            .saturating_mul(roof + 1),
    );
    if signed_area(&corners) < 0.0 {
        corners.reverse();
    }
    if !hole {
        snap_sides_to_ridge_ends(geo, &mut corners);
        cut_chimney(geo, &corners, walls);
        return;
    }
    // Roof lines under the opening disappear.
    let mut kept: Vec<RoofLine> = Vec::new();
    for l in std::mem::take(&mut geo.lines) {
        let (a, b) = (Point2::new(l.a[0], l.a[1]), Point2::new(l.b[0], l.b[1]));
        let under = inside_spans(&corners, a, b);
        for &(s, e) in &under {
            geo.cut_lines
                .push((l.dacad_code().to_string(), (e - s) * l.length()));
        }
        let mut t0 = 0.0;
        for (s, e) in under.iter().copied().chain(std::iter::once((1.0, 1.0))) {
            if s - t0 > 1e-9 {
                kept.push(RoofLine {
                    a: lerp3(l.a, l.b, t0),
                    b: lerp3(l.a, l.b, s),
                    ..l.clone()
                });
            }
            t0 = e;
        }
    }
    geo.lines = kept;
    let outline = corners.clone();
    let (mut total, mut total_plan) = (0.0, 0.0);
    let n = outline.len();
    for face in &mut geo.faces {
        let poly = plan(face);
        let (up, tan) = slope(face);
        let cut = signed_area(&clip_polygon(&poly, &corners)).abs();
        if cut < 1e-9 {
            continue;
        }
        let d = cut * (1.0 + tan * tan).sqrt();
        face.area -= d;
        face.deducted += d;
        total += d;
        total_plan += cut;
        for i in 0..n {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let dir = Point2::new(b.x - a.x, b.y - a.y);
            let len = dir.x.hypot(dir.y);
            if len < TOL {
                continue;
            }
            // Outward normal of a CCW polygon side.
            let out = (dir.y / len) * up.x - (dir.x / len) * up.y;
            let (kind, side) = if hole {
                // Outward normal across the slope, + to the right looking uphill.
                let across = (dir.y / len) * up.y + (dir.x / len) * up.x;
                if out < -LEVEL {
                    (LineKind::Pult, None)
                } else if out > LEVEL {
                    (LineKind::Eave, None)
                } else if across > LEVEL {
                    // The roof right of the hole ends here on its left.
                    (LineKind::Verge, Some(VergeSide::Left))
                } else if across < -LEVEL {
                    (LineKind::Verge, Some(VergeSide::Right))
                } else {
                    (LineKind::Verge, Some(VergeSide::Oblique))
                }
            } else if out < -LEVEL {
                (LineKind::AbutmentFront, None)
            } else if out > LEVEL {
                (LineKind::AbutmentBack, None)
            } else {
                (LineKind::AbutmentSide, None)
            };
            for (s, e) in inside_spans(&poly, a, b) {
                let p = Point2::new(a.x + s * dir.x, a.y + s * dir.y);
                let q = Point2::new(a.x + e * dir.x, a.y + e * dir.y);
                geo.lines.push(RoofLine {
                    kind,
                    a: [p.x, p.y, height_at(face, up, tan, p)],
                    b: [q.x, q.y, height_at(face, up, tan, q)],
                    side,
                });
            }
        }
    }
    if total > 0.0 {
        geo.openings.push(Opening {
            kind: if hole {
                OpeningKind::Hole
            } else {
                OpeningKind::Chimney
            },
            area: total,
            plan_area: total_plan,
        });
    }
}

/// One side of a chimney hole in one face.
struct HoleEdge {
    c: [f64; 3],
    d: [f64; 3],
    face: usize,
    shared: bool,
    /// The same edge in the neighbouring face's hole, when dropped.
    twin: Option<([f64; 3], [f64; 3])>,
}

/// Hole edges of two faces this close are one edge on the line between
/// the faces, m. The faces of a roof joined from two buildings (a lean-to
/// wing) have their corners on the join's centimetre grid, so the two
/// faces' edges along one ridge lie up to a centimetre apart; the
/// calculation itself takes points within 2 cm as one (audit MATH2-007:
/// with 0.1 mm the ridge was taken off twice and a back flashing added).
const SAME_EDGE: f64 = 0.02;

/// A chimney as DACAD's core cuts it (decompiled FUN_00da5160 and its
/// callers): every face gets its own hole, the chimney clipped by the face,
/// with corners closer than POINT_EPS in every coordinate (or VALUE_EPS in
/// plan) merged; a hole left with fewer than three corners is dropped
/// (DACAD sweep dacad-chimney-across-line, V45_02 against H45_02). Roof
/// lines stay whole. A hole edge lying on a roof line (see [`on_line`])
/// becomes a negative line of that line's kind; a hole edge of only one
/// face is also an abutment, unless the line is a verge, Pult or eave.
fn cut_chimney(geo: &mut RoofGeometry, corners: &[Point2], walls: &[(Point2, Point2)]) {
    let mut corners = corners.to_vec();
    for _ in 0..corners.len() {
        if !pivot_corner(geo, &mut corners) {
            break;
        }
    }
    let mut edges: Vec<HoleEdge> = Vec::new();
    let (mut total, mut total_plan) = (0.0, 0.0);
    for fi in 0..geo.faces.len() {
        let Some((pts, _)) = face_hole(&geo.faces[fi], &corners) else {
            continue;
        };
        // The roof under a dormer is already gone (DACAD variants of mass
        // case R1_0398).
        let face = &mut geo.faces[fi];
        let (_, tan) = slope(face);
        let mut under = MultiPolygon::new(vec![to_geo(&clip_polygon(&plan(face), &corners))]);
        // Dormer faces have no footprint edge.
        for f in geo.footprints.iter().filter(|_| face.edge != usize::MAX) {
            under = under.difference(&MultiPolygon::new(vec![to_geo(f)]));
        }
        let cut = under.unsigned_area();
        let d = cut * (1.0 + tan * tan).sqrt();
        face.area -= d;
        face.deducted += d;
        total += d;
        total_plan += cut;
        push_edges(&mut edges, &pts, fi);
    }
    join_coplanar_edges(&geo.faces, &mut edges);
    // An edge two holes share lies on the line between their faces; the
    // hole of the lower face keeps it.
    let on_edge = |p: [f64; 3], e: &HoleEdge| {
        let (a, b) = (Point2::new(e.c[0], e.c[1]), Point2::new(e.d[0], e.d[1]));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        if l2 < TOL {
            return false;
        }
        let t = ((p[0] - a.x) * dx + (p[1] - a.y) * dy) / l2;
        (-1e-9..=1.0 + 1e-9).contains(&t) && dist3_(p, lerp3(e.c, e.d, t)) < SAME_EDGE
    };
    // Two shared edges run along one line: a side of the chimney whose
    // middle comes within SAME_EDGE of the other face's hole edge along
    // the line between the faces only crosses it (Fable R2-3: the slope
    // sides of a chimney across a joined pitch break lost their WS).
    let along = |e: &HoleEdge, f: &HoleEdge| {
        let (a, b) = (Point2::new(f.c[0], f.c[1]), Point2::new(f.d[0], f.d[1]));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        len > TOL
            && [e.c, e.d]
                .iter()
                .all(|p| ((p[0] - a.x) * dy - (p[1] - a.y) * dx).abs() / len < SAME_EDGE)
    };
    let mut drop = vec![false; edges.len()];
    for i in 0..edges.len() {
        let mid = lerp3(edges[i].c, edges[i].d, 0.5);
        if let Some(j) = (0..edges.len()).find(|&j| {
            edges[j].face != edges[i].face && on_edge(mid, &edges[j]) && along(&edges[i], &edges[j])
        }) {
            // A shorter edge lying on a longer one is DACAD's code 17
            // (FUN_00da5060; R1_0745).
            let (li, lj) = (
                dist3_(edges[i].c, edges[i].d),
                dist3_(edges[j].c, edges[j].d),
            );
            drop[i] = li < lj - 1e-6 || (li <= lj + 1e-6 && edges[i].face > edges[j].face);
            edges[i].shared = true;
            if drop[i] && li > lj - 1e-6 {
                edges[j].twin = Some((edges[i].c, edges[i].d));
            }
        }
    }
    // DACAD also holes the dormer's footprint face on the host plane
    // (see `dormer`): a dormer face's hole edge along the footprint's
    // outline is shared with that hole (mass case R1_0440: −K, no WS).
    for e in edges.iter_mut() {
        if geo.faces[e.face].edge != usize::MAX {
            continue;
        }
        let (c, d) = (Point2::new(e.c[0], e.c[1]), Point2::new(e.d[0], e.d[1]));
        if geo.footprints.iter().any(|f| {
            (0..f.len()).any(|i| {
                let (a, b) = (f[i], f[(i + 1) % f.len()]);
                seg_dist(a, b, c) < 1e-4 && seg_dist(a, b, d) < 1e-4
            })
        }) {
            e.shared = true;
        }
    }
    let mut keep = drop.iter().map(|d| !d);
    edges.retain(|_| keep.next().unwrap());
    // Lines whole, as DACAD keeps them; ours may still be in pieces. Wall
    // abutments count too (mass case R1_0745: −WS along a step).
    let mut roof = geo.lines.clone();
    merge_collinear(&mut roof);
    for e in &edges {
        // An edge shorter than POINT_EPS gives no line (ck2 B1; the chord
        // under a knick, dacad-chimney-knick).
        if dist3_(e.c, e.d) < 0.02 {
            continue;
        }
        let on = roof.iter().find(|r| {
            std::iter::once((e.c, e.d))
                .chain(e.twin)
                .any(|(c, d)| lies_on(r, c, d))
        });
        let abutment = on.is_some_and(|r| {
            matches!(
                r.kind,
                LineKind::AbutmentFront | LineKind::AbutmentBack | LineKind::AbutmentSide
            )
        });
        // Along a wall, building or dormer cheek, the hole edge lies on the
        // wall's own edge and is DACAD's code 17 (FUN_00da5060; xm case
        // Q398_xp030_yp00): no line at all.
        let (c, d) = (Point2::new(e.c[0], e.c[1]), Point2::new(e.d[0], e.d[1]));
        let along = |a: Point2, b: Point2| seg_dist(a, b, c) < 1e-4 && seg_dist(a, b, d) < 1e-4;
        let on_wall = walls.iter().any(|&(a, b)| along(a, b))
            || geo
                .footprints
                .iter()
                .any(|f| (0..f.len()).any(|i| along(f[i], f[(i + 1) % f.len()])));
        if abutment && on_wall {
            continue;
        }
        if let Some(r) = on {
            geo.align_minus();
            geo.minus_lines
                .push((r.dacad_code().to_string(), dist3_(e.c, e.d)));
            geo.minus_at.push(Some((onto(r, e.c), onto(r, e.d))));
        }
        // On an abutment off any wall DACAD's copy comes back as code 0, no
        // line (mass case R1_0745: −WS along a step, no +WS).
        let edge_of_roof = abutment
            || on.is_some_and(|r| {
                matches!(r.kind, LineKind::Verge | LineKind::Pult | LineKind::Eave)
            });
        if e.shared || edge_of_roof {
            continue;
        }
        let face = &geo.faces[e.face];
        let (up, _) = slope(face);
        let (dx, dy) = (e.d[0] - e.c[0], e.d[1] - e.c[1]);
        let len = dx.hypot(dy);
        if len < TOL {
            continue;
        }
        // Outward normal of a CCW hole side.
        let out = (dy / len) * up.x - (dx / len) * up.y;
        let kind = if out < -LEVEL {
            LineKind::AbutmentFront
        } else if out > LEVEL {
            LineKind::AbutmentBack
        } else {
            LineKind::AbutmentSide
        };
        geo.lines.push(RoofLine {
            kind,
            a: e.c,
            b: e.d,
            side: None,
        });
    }
    if total > 0.0 {
        geo.openings.push(Opening {
            kind: OpeningKind::Chimney,
            area: total,
            plan_area: total_plan,
        });
    }
}

fn push_edges(edges: &mut Vec<HoleEdge>, pts: &[[f64; 3]], face: usize) {
    for i in 0..pts.len() {
        edges.push(HoleEdge {
            c: pts[i],
            d: pts[(i + 1) % pts.len()],
            face,
            shared: false,
            twin: None,
        });
    }
}

/// Ours may keep a plane in pieces where DACAD has one face (an overhang
/// piece beside a step, mass case R1_0745: one hole edge along the whole
/// valley). Hole edges of two pieces of one plane that continue each other
/// in a straight line become one edge.
fn join_coplanar_edges(faces: &[RoofFace], edges: &mut Vec<HoleEdge>) {
    const EPS: f64 = 1e-6;
    let coplanar = |i: usize, j: usize| {
        let (f, g) = (&faces[i], &faces[j]);
        let ((u, t), (v, w)) = (slope(f), slope(g));
        f.edge == g.edge
            && f.edge != usize::MAX
            && (t - w).abs() < EPS
            && u.distance(v) < EPS
            && g.polygon
                .iter()
                .all(|p| (height_at(f, u, t, Point2::new(p[0], p[1])) - p[2]).abs() < EPS)
    };
    let straight = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        let (ab, bc) = (dist3_(a, b), dist3_(b, c));
        ab > EPS && bc > EPS && (ab + bc - dist3_(a, c)).abs() < EPS
    };
    'again: loop {
        for i in 0..edges.len() {
            for j in 0..edges.len() {
                let (e, f) = (&edges[i], &edges[j]);
                if i == j || e.face == f.face || dist3_(e.d, f.c) > EPS {
                    continue;
                }
                if straight(e.c, e.d, f.d) && coplanar(e.face, f.face) {
                    edges[i].d = edges[j].d;
                    edges.remove(j);
                    continue 'again;
                }
            }
        }
        break;
    }
}

/// Plan distance from `p` to segment A→B.
fn seg_dist(a: Point2, b: Point2, p: Point2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < TOL {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
    };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

/// A corner dropped from a hole: the corner's index, the point it merged
/// into and whether that point lies on the side after the corner.
type Merge = (usize, Point2, bool);

/// The chimney's hole in one face, CCW, in 3D: the chimney clipped by the
/// face, without a corner next to the point where a neighbouring side
/// leaves the face that lies near it (every coordinate within POINT_EPS)
/// or within VALUE_EPS of the face's outline in plan. `None` when under three corners are left (DACAD sweeps
/// dacad-chimney-across-line V45_02, dacad-chimney-over-ridge; points where
/// sides cross the face's edge never merge, ck2 B1).
fn face_hole(face: &RoofFace, corners: &[Point2]) -> Option<(Vec<[f64; 3]>, Vec<Merge>)> {
    const POINT_EPS: f32 = 0.02;
    const VALUE_EPS: f32 = 0.01;
    let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| ((p[i] - q[i]) as f32).abs() < POINT_EPS);
    // Plan distance from the face's outline.
    let outline = plan(face);
    let off_edge = |p: Point2| {
        let m = outline.len();
        (0..m)
            .map(|i| {
                let (a, b) = (outline[i], outline[(i + 1) % m]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let l2 = dx * dx + dy * dy;
                let t = if l2 < TOL {
                    0.0
                } else {
                    (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
                };
                (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
            })
            .fold(f64::INFINITY, f64::min)
    };
    // Degenerate faces the sweep leaves along a line are not DACAD faces.
    if signed_area(&plan(face)).abs() < 1e-6 {
        return None;
    }
    let mut hole = clip_polygon(&plan(face), corners);
    hole.dedup_by(|a, b| a.distance(*b) < 1e-9);
    while hole.len() > 1 && hole[0].distance(hole[hole.len() - 1]) < 1e-9 {
        hole.pop();
    }
    let cut = signed_area(&hole);
    if cut.abs() < 1e-9 {
        return None;
    }
    if cut < 0.0 {
        hole.reverse();
    }
    let (up, tan) = slope(face);
    let pts: Vec<[f64; 3]> = hole
        .iter()
        .map(|&p| [p.x, p.y, height_at(face, up, tan, p)])
        .collect();
    // A corner on the outline is where its sides leave the face.
    let corner = |p: Point2| {
        corners
            .iter()
            .position(|c| c.distance(p) < 1e-9)
            .filter(|_| off_edge(p) > 1e-9)
    };
    let n = pts.len();
    let mut merges = Vec::new();
    let mut keep = vec![true; n];
    for i in 0..n {
        let Some(k) = corner(hole[i]) else {
            continue;
        };
        for (j, next) in [((i + 1) % n, true), ((i + n - 1) % n, false)] {
            if corner(hole[j]).is_none()
                && (near(pts[i], pts[j]) || (off_edge(hole[i]) as f32) < VALUE_EPS)
            {
                keep[i] = false;
                merges.push((k, hole[j], next));
                break;
            }
        }
    }
    // A sliver of a hole whose face corner lies on a crossing beside it
    // closes to nothing (mass case R2_0610: a triangle with a 1.3 mm side;
    // in larger holes the corner stays, R2_0537).
    let face_corner = |p: Point2| outline.iter().any(|q| q.distance(p) < 1e-9);
    if keep.iter().filter(|&&k| k).count() == 3 {
        let sliver = (0..n).any(|i| {
            keep[i]
                && face_corner(hole[i])
                && [(i + 1) % n, (i + n - 1) % n].iter().any(|&j| {
                    keep[j]
                        && corner(hole[j]).is_none()
                        && !face_corner(hole[j])
                        && near(pts[i], pts[j])
                })
        });
        if sliver {
            return None;
        }
    }
    let pts: Vec<[f64; 3]> = pts
        .into_iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(p))
        .collect();
    (pts.len() >= 3).then_some((pts, merges))
}

/// Where a chimney corner merges into the point its neighbouring side
/// leaves a face at (see [`face_hole`]), DACAD turns the corner's other
/// side to run through that point, pivoting on the side's eave crossing
/// (mass case R1_0681). Returns whether a corner moved.
fn pivot_corner(geo: &RoofGeometry, corners: &mut [Point2]) -> bool {
    let n = corners.len();
    for face in &geo.faces {
        let Some((_, merges)) = face_hole(face, corners) else {
            continue;
        };
        let Some(&(k, w, next)) = merges.first() else {
            continue;
        };
        // The side that turns runs from corner r to corner k.
        let (r, rr) = if next {
            ((k + n - 1) % n, (k + n - 2) % n)
        } else {
            ((k + 1) % n, (k + 2) % n)
        };
        let has = |p: [f64; 3]| {
            face.polygon
                .iter()
                .any(|q| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-6))
        };
        let flat = |p: [f64; 3]| Point2::new(p[0], p[1]);
        let eave = geo
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Eave && has(l.a) && has(l.b))
            .find_map(|l| {
                let (a, b) = (flat(l.a), flat(l.b));
                let x = cross_lines(corners[r], corners[k], a, b)?;
                let len = a.distance(b);
                let t = ((x.x - a.x) * (b.x - a.x) + (x.y - a.y) * (b.y - a.y)) / len;
                (-TOL..=len + TOL).contains(&t).then_some(x)
            });
        if let Some(e) = eave
            && let Some(x) = cross_lines(e, w, corners[rr], corners[r])
        {
            corners[r] = x;
        }
        corners[k] = w;
        return true;
    }
    false
}

/// Whether a hole edge lies on roof line `r` by DACAD's test [`on_line`].
/// DACAD measures from the line's start as its edge table stores it: the
/// edge's direction in the first face listing it, and faces run either way
/// (SOL files of the mass test). Not modelled; a sloped line is measured
/// from its lower end, which DACAD's sweep dacad-chimney-near-line/near3
/// needs (P0a–P1b: from the upper end a side 6.5 cm off a hip near the
/// eave would pass). Mass case R1_0808 needs the upper end and fails. The
/// edge may run either way [no source — extrapolation]. A level line is
/// tried from both ends.
fn lies_on(r: &RoofLine, c: [f64; 3], d: [f64; 3]) -> bool {
    let (lo, hi) = if r.a[2] <= r.b[2] {
        (r.a, r.b)
    } else {
        (r.b, r.a)
    };
    let from = |a, b| on_line((a, b), c, d) || on_line((a, b), d, c);
    from(lo, hi) || ((hi[2] - lo[2]) as f32) < 0.01 && from(hi, lo)
}

/// DACAD's test whether hole edge C→D lies on roof line A→B: the ends
/// agree within VALUE_EPS, or the unit vectors B−A, C−A and D−C agree in
/// every coordinate within VALUE_EPS (either sign) with C and D inside the
/// line's box grown by VALUE_EPS; all in f32. See [`lies_on`] for which
/// end is A.
fn on_line((a, b): ([f64; 3], [f64; 3]), c: [f64; 3], d: [f64; 3]) -> bool {
    const VALUE_EPS: f32 = 0.01;
    let eq = |p: [f64; 3], q: [f64; 3]| {
        (0..3).all(|i| ((p[i] as f32) - (q[i] as f32)).abs() < VALUE_EPS)
    };
    if (eq(a, c) && eq(b, d)) || (eq(a, d) && eq(b, c)) {
        return true;
    }
    let unit = |p: [f64; 3], q: [f64; 3]| -> [f32; 3] {
        let v = [0, 1, 2].map(|i| (q[i] as f32) - (p[i] as f32));
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if len > 0.0 { v.map(|x| x / len) } else { v }
    };
    let parallel = |u: [f32; 3], v: [f32; 3]| {
        (0..3).all(|i| (u[i] - v[i]).abs() < VALUE_EPS)
            || (0..3).all(|i| (u[i] + v[i]).abs() < VALUE_EPS)
    };
    let inside_box = |p: [f64; 3]| {
        (0..3).all(|i| {
            let (lo, hi) = (a[i].min(b[i]) as f32, a[i].max(b[i]) as f32);
            let x = p[i] as f32;
            x >= lo - VALUE_EPS && x <= hi + VALUE_EPS
        })
    };
    if !inside_box(c) || !inside_box(d) {
        return false;
    }
    // [no source — extrapolation] an edge starting at A is measured from D.
    let uc = if eq(a, c) { unit(a, d) } else { unit(a, c) };
    let (ub, ud) = (unit(a, b), unit(c, d));
    parallel(ub, uc) && parallel(ud, uc) && parallel(ub, ud)
}

#[cfg(test)]
mod tests {

    /// Round 4 ARCH-402: [`merge_collinear`] joins the same lines in the
    /// same order as the first way it was written, on piles of short line
    /// pieces of mixed kinds and directions on a coarse lattice (many
    /// joins, both directions, eaves kept apart by other lines' ends).
    #[test]
    fn merging_collinear_lines_gives_what_comparing_all_pairs_gave() {
        let kinds = [
            LineKind::Eave,
            LineKind::Ridge,
            LineKind::Hip,
            LineKind::Verge,
        ];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for case in 0..400 {
            let n = 1 + rnd(60) as usize;
            let mut lines: Vec<RoofLine> = (0..n)
                .map(|_| {
                    let a = [rnd(5) as f64, rnd(3) as f64, 0.0];
                    let step = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [-1.0, 0.0], [0.0, 0.0]]
                        [rnd(5) as usize];
                    let len = 1.0 + rnd(2) as f64;
                    let b = [a[0] + step[0] * len, a[1] + step[1] * len, 0.0];
                    let mut l = RoofLine::new(kinds[rnd(4) as usize], a, b);
                    if l.kind == LineKind::Verge {
                        l.side = Some([VergeSide::Left, VergeSide::Right][rnd(2) as usize]);
                    }
                    if rnd(3) == 0 {
                        std::mem::swap(&mut l.a, &mut l.b);
                    }
                    l
                })
                .collect();
            if case % 7 == 0 {
                // Ends a hair apart: one point to the join.
                for l in lines.iter_mut().step_by(2) {
                    l.b[0] += 4e-7;
                }
            }
            let mut want = lines.clone();
            merge_collinear_by_pairs(&mut want);
            merge_collinear(&mut lines);
            assert_eq!(format!("{lines:?}"), format!("{want:?}"), "case {case}");
        }
    }
    use super::*;
    use crate::calc::{blame_by_result, blame_tower_shafts, generate_project_by, generate_valid};

    /// A 10 × 8 m gable roof, 45°, eave 3 m, no overhang; ridge along x at y = 4.
    fn gable() -> Project {
        let e = |x: f64, y: f64, pitch: f64| {
            serde_json::json!({ "start": { "x": x, "y": y }, "pitch_deg": pitch,
                "eave_height": 3.0, "overhang": 0.0 })
        };
        let part = serde_json::json!({ "name": "A", "edges": [
            e(0.0, 0.0, 45.0), e(10.0, 0.0, 90.0), e(10.0, 8.0, 45.0), e(0.0, 8.0, 90.0)] });
        let mut p = Project::new("t");
        p.parts.push(serde_json::from_value(part).unwrap());
        p
    }

    fn square(x: f64, y: f64, w: f64, d: f64) -> Chimney {
        let c = |x, y| Point2::new(x, y);
        Chimney {
            corners: vec![c(x, y), c(x + w, y), c(x + w, y + d), c(x, y + d)],
            height: 0.0,
        }
    }

    #[test]
    fn a_chimney_without_plan_area_in_an_old_file_leaves_the_roof_as_it_is() {
        // ERR-002: a collapsed chimney from a file written before the guard
        // took the whole roof area to zero.
        let plain = crate::report::calc(&gable())["totals"]["roof_area"]
            .as_f64()
            .unwrap();
        assert!(plain > 100.0);
        for flat in [
            square(4.0, 1.5, 0.0, 0.0),
            square(4.0, 1.5, 0.0, 0.6),
            square(4.0, 1.5, 0.6, 0.0),
        ] {
            let mut p = gable();
            p.chimneys.push(flat.clone());
            p.roof_openings.push(flat);
            let v = crate::report::calc(&p);
            assert_eq!(v["totals"]["roof_area"].as_f64().unwrap(), plain);
        }
    }

    #[test]
    fn a_window_with_its_corner_on_the_ridge_or_a_hip_is_still_deducted() {
        // DACAD takes a window's full width × height off its face wherever
        // it lies; a corner exactly on a line must not drop it.
        let area = |p: &Project| -> f64 {
            generate_project(p)
                .iter()
                .flat_map(|g| &g.faces)
                .map(|f| f.area)
                .sum()
        };
        let window = |x, y| RoofWindow {
            x,
            y,
            width: 0.78,
            height: 1.18,
        };
        let bare = gable();
        let gross = area(&bare);
        for (x, y) in [(5.0, 4.0), (5.0, 3.99), (0.0, 4.0), (5.0, 0.0)] {
            let mut p = gable();
            p.windows.push(window(x, y));
            let geos = generate_project(&p);
            assert!(window_face(&geos, &p.windows[0]).is_some(), "({x}, {y})");
            assert!(
                (gross - area(&p) - 0.78 * 1.18).abs() < 1e-4,
                "({x}, {y}): {} of {gross}",
                area(&p)
            );
        }
        // On a hip roof: a corner on a hip and on the ridge's end.
        let mut hip = Project::new("h");
        hip.parts.push(crate::examples::standard_roof(
            crate::examples::StandardRoof::Hip,
            10.0,
            8.0,
            35.0,
            3.0,
            0.0,
        ));
        let gross = area(&hip);
        for (x, y) in [(1.5, 1.5), (8.5, 6.5), (4.0, 4.0)] {
            let mut p = hip.clone();
            p.windows.push(window(x, y));
            assert!(
                (gross - area(&p) - 0.78 * 1.18).abs() < 1e-4,
                "({x}, {y}): {} of {gross}",
                area(&p)
            );
        }
        // Off the roof stays off the roof.
        let mut p = gable();
        p.windows.push(window(12.0, 4.0));
        assert!(window_face(&generate_project(&p), &p.windows[0]).is_none());
    }

    fn total(geo: &RoofGeometry, code: &str) -> f64 {
        geo.lines
            .iter()
            .filter(|l| l.dacad_code() == code)
            .map(|l| l.length())
            .sum()
    }

    #[test]
    fn non_convex_chimney_leaves_no_roof() {
        let l_shape = Chimney {
            corners: [
                (4.0, 2.0),
                (5.2, 2.0),
                (5.2, 2.6),
                (4.6, 2.6),
                (4.6, 3.2),
                (4.0, 3.2),
            ]
            .iter()
            .map(|&(x, y)| Point2::new(x, y))
            .collect(),
            ..square(0.0, 0.0, 1.0, 1.0)
        };
        assert!(!dacad_convex(&l_shape.corners));
        assert!(dacad_convex(&square(6.0, 2.0, 0.6, 0.6).corners));
        for chimneys in [
            vec![l_shape.clone()],
            vec![square(6.0, 2.0, 0.6, 0.6), l_shape],
        ] {
            let mut p = gable();
            p.chimneys = chimneys;
            let geo = &generate_project(&p)[0];
            assert!(geo.faces.is_empty() && geo.lines.is_empty());
            let err = geo.error.as_ref().expect("DACAD's error is reported");
            assert_eq!(err.kind, crate::result::CalcErrorKind::NonConvexOpening);
        }
    }

    #[test]
    fn roof_opening_sides_are_roof_edges() {
        let mut p = gable();
        let before = generate_project(&p)[0]
            .faces
            .iter()
            .map(|f| f.area)
            .sum::<f64>();
        p.roof_openings.push(square(4.0, 1.0, 1.0, 2.0));
        let geo = &generate_project(&p)[0];
        let s = 2f64.sqrt();
        // Uphill side is an eave, downhill side a Pult, the sides verges.
        assert!((total(geo, "T") - 21.0).abs() < 1e-6);
        assert!((total(geo, "P") - 1.0).abs() < 1e-6);
        assert!((total(geo, "OL") - (8.0 * s + 2.0 * s)).abs() < 1e-6);
        assert!((total(geo, "OR") - (8.0 * s + 2.0 * s)).abs() < 1e-6);
        assert!(total(geo, "WV") + total(geo, "WH") + total(geo, "WS") < 1e-9);
        let after = geo.faces.iter().map(|f| f.area).sum::<f64>();
        // DACAD's core writes its areas as f32.
        assert!((before - after - 2.0 * s).abs() < 1e-5);
        assert_eq!(geo.openings[0].kind, OpeningKind::Hole);
    }

    /// DACAD run OP1: 12 × 8 m hip roof, 35°, eave 3 m, opening 5..6 × 1..2.
    #[test]
    fn roof_opening_matches_dacad_op1() {
        let e = |x: f64, y: f64| {
            serde_json::json!({ "start": { "x": x, "y": y }, "pitch_deg": 35.0,
                "eave_height": 3.0, "overhang": 0.0 })
        };
        let part = serde_json::json!({ "name": "A", "edges": [
            e(0.0, 0.0), e(12.0, 0.0), e(12.0, 8.0), e(0.0, 8.0)] });
        let mut p = Project::new("op1");
        p.parts.push(serde_json::from_value(part).unwrap());
        p.roof_openings.push(square(5.0, 1.0, 1.0, 1.0));
        let geo = &generate_project(&p)[0];
        let area = geo.faces.iter().map(|f| f.area).sum::<f64>();
        assert!((area - 115.974).abs() < 1e-3, "{area}");
        assert!((total(geo, "P") - 1.0).abs() < 1e-6);
        assert!((total(geo, "OL") - 1.221).abs() < 1e-3);
        assert!((total(geo, "OR") - 1.221).abs() < 1e-3);
        let west = geo.lines.iter().find(|l| l.dacad_code() == "OR").unwrap();
        assert!((west.a[0] - 5.0).abs() < 1e-9);
    }

    #[test]
    fn rotated_roof_opening_has_only_oblique_verges() {
        let mut p = gable();
        let c = Point2::new(5.0, 2.0);
        let (s, co) = (30f64.to_radians().sin(), 30f64.to_radians().cos());
        let mut corners = Vec::new();
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            corners.push(Point2::new(c.x + u * co - v * s, c.y + u * s + v * co));
        }
        p.roof_openings.push(Chimney {
            corners,
            height: 0.0,
        });
        let geo = &generate_project(&p)[0];
        // Base gable: T 20, OL = OR = 8√2; the opening adds four OS sides.
        assert!((total(geo, "T") - 20.0).abs() < 1e-6);
        assert!(total(geo, "P") < 1e-9);
        assert!(total(geo, "OS") > 4.0);
    }

    /// Audit ERR-005: a non-convex-opening error names the towers whose
    /// shaft the core does not take as convex (a round shaft 300 km from
    /// the origin, where the core's float32 reads fold a corner in), and
    /// only those; a chimney's error names
    /// none.
    #[test]
    fn a_non_convex_opening_error_names_the_towers_whose_shaft_is_not_convex() {
        use crate::result::{CalcError, CalcErrorKind};
        use crate::tower::{Tower, TowerShape};
        // Audit r2 MATH-011 made the 10 cm rounded hexagon at 9 km this
        // test used a convex square; a 1 m round shaft 300 km out still
        // folds under the core's float32 reads.
        let mut bad = Tower::pyramid(Point2::new(300_000.0, 300_000.0), 1.0, 16.0, 1.0);
        bad.shape = TowerShape::Circle;
        assert!(bad.problems().is_empty());
        assert!(!dacad_convex(&bad.footprint()));
        let good = Tower::pyramid(Point2::new(9003.0, 9000.0), 1.0, 16.0, 1.0);
        let mut p = gable();
        p.towers = vec![good.clone(), bad];
        let error = |kind| CalcError {
            kind,
            code: None,
            message_id: None,
            message: String::new(),
            parts: Vec::new(),
            edges: Vec::new(),
            towers: Vec::new(),
        };
        let mut geos = vec![RoofGeometry {
            error: Some(error(CalcErrorKind::NonConvexOpening)),
            ..RoofGeometry::default()
        }];
        blame_tower_shafts(&p, &mut geos);
        assert_eq!(geos[0].error.as_ref().unwrap().towers, vec![1]);
        // Another error is no shaft's doing; nor is any with convex shafts.
        let mut geos = vec![RoofGeometry {
            error: Some(error(CalcErrorKind::Cut)),
            ..RoofGeometry::default()
        }];
        blame_tower_shafts(&p, &mut geos);
        assert!(geos[0].error.as_ref().unwrap().towers.is_empty());
        p.towers = vec![good];
        let mut geos = vec![RoofGeometry {
            error: Some(error(CalcErrorKind::NonConvexOpening)),
            ..RoofGeometry::default()
        }];
        blame_tower_shafts(&p, &mut geos);
        assert!(geos[0].error.as_ref().unwrap().towers.is_empty());
    }

    /// Audit r2 ERR-002: a building that fails with a tower's shaft and
    /// calculates without it names that tower, whatever the error's kind
    /// and whether or not the convexity test finds anything; a failure the
    /// building has without the shafts too names none.
    #[test]
    fn the_whole_calculation_names_the_tower_a_failure_goes_with() {
        // Audit r3 TEST-004: through `generate_project`'s own steps, with a
        // calculation that fails while the culprit's shaft is cut.
        use crate::result::{CalcError, CalcErrorKind};
        use crate::tower::Tower;
        let culprit = Tower::pyramid(Point2::new(3.0, 2.0), 1.0, 16.0, 1.0);
        let other = Tower::pyramid(Point2::new(7.0, 6.0), 1.0, 16.0, 1.0);
        let mut p = gable();
        p.towers = vec![other, culprit.clone()];
        let culprit_fp = culprit.footprint();
        let calc = |q: &Project| -> Vec<RoofGeometry> {
            let shafted = with_tower_shafts(q);
            if shafted.chimneys.iter().any(|c| c.corners == culprit_fp) {
                vec![RoofGeometry {
                    error: Some(CalcError {
                        kind: CalcErrorKind::OpenFaces,
                        code: None,
                        message_id: None,
                        message: String::new(),
                        parts: Vec::new(),
                        edges: Vec::new(),
                        towers: Vec::new(),
                    }),
                    ..RoofGeometry::default()
                }]
            } else {
                generate_valid(&shafted)
            }
        };
        let geos = generate_project_by(&p, calc);
        assert_eq!(geos[0].error.as_ref().unwrap().towers, vec![1]);
        // Moved off, the tower is named no more and the roof calculates.
        p.towers[1].center = Point2::new(500.0, 500.0);
        let geos = generate_project_by(&p, calc);
        assert!(geos[0].error.is_none());
        // And the production path is this one.
        assert_eq!(
            generate_project(&p),
            generate_project_by(&p, |q| generate_valid(&with_tower_shafts(q)))
        );
    }

    #[test]
    fn a_joined_job_far_from_the_origin_names_its_tower_from_the_kept_pose() {
        // Audit 2026-12-13 round 2 TEST-105 (mutant C11): the blame run
        // calculates in the pose the job keeps, not where the job is drawn.
        // Two joined buildings far from the origin; the calculation fails
        // where the job is drawn whatever it holds, and in a pose (moved to
        // the origin) only while the tower's shaft is cut.
        use crate::result::{CalcError, CalcErrorKind};
        use crate::tower::Tower;
        let (dx, dy) = (1000.0, 500.0);
        let mut p = gable();
        let annex = serde_json::json!({ "name": "B", "edges": [
            { "start": { "x": 10.0, "y": 2.0 }, "pitch_deg": 45.0, "eave_height": 3.0, "overhang": 0.0 },
            { "start": { "x": 14.0, "y": 2.0 }, "pitch_deg": 45.0, "eave_height": 3.0, "overhang": 0.0 },
            { "start": { "x": 14.0, "y": 6.0 }, "pitch_deg": 45.0, "eave_height": 3.0, "overhang": 0.0 },
            { "start": { "x": 10.0, "y": 6.0 }, "pitch_deg": 45.0, "eave_height": 3.0, "overhang": 0.0 }] });
        p.parts.push(serde_json::from_value(annex).unwrap());
        for e in p.parts.iter_mut().flat_map(|q| q.edges.iter_mut()) {
            e.start = Point2::new(e.start.x + dx, e.start.y + dy);
        }
        p.towers = vec![Tower::pyramid(
            Point2::new(3.0 + dx, 2.0 + dy),
            1.0,
            16.0,
            1.0,
        )];
        let calc = |q: &Project| -> Vec<RoofGeometry> {
            let shafted = with_tower_shafts(q);
            let drawn = q
                .parts
                .iter()
                .flat_map(|r| &r.edges)
                .any(|e| e.start.x > 500.0);
            let mut geos = generate_valid(&shafted);
            if drawn || !shafted.chimneys.is_empty() {
                geos[0].error = Some(CalcError {
                    kind: CalcErrorKind::OpenFaces,
                    code: None,
                    message_id: None,
                    message: String::new(),
                    parts: Vec::new(),
                    edges: Vec::new(),
                    towers: Vec::new(),
                });
            }
            geos
        };
        let geos = generate_project_by(&p, calc);
        assert_eq!(
            geos[0].error.as_ref().map(|e| e.towers.clone()),
            Some(vec![0])
        );
    }

    #[test]
    fn a_failure_that_goes_with_a_shaft_names_its_tower() {
        use crate::result::{CalcError, CalcErrorKind};
        use crate::tower::Tower;
        let culprit = Tower::pyramid(Point2::new(3.0, 2.0), 1.0, 16.0, 1.0);
        let other = Tower::pyramid(Point2::new(7.0, 6.0), 1.0, 16.0, 1.0);
        let far = Tower::pyramid(Point2::new(500.0, 500.0), 1.0, 16.0, 1.0);
        let mut p = gable();
        p.towers = vec![other.clone(), culprit.clone(), far];
        let culprit_fp = culprit.footprint();
        let error = || CalcError {
            kind: CalcErrorKind::OpenFaces,
            code: None,
            message_id: None,
            message: String::new(),
            parts: Vec::new(),
            edges: Vec::new(),
            towers: Vec::new(),
        };
        // The calculation fails while the culprit's shaft is cut.
        let calc = |q: &Project| -> Vec<RoofGeometry> {
            let shafted = with_tower_shafts(q);
            if shafted.chimneys.iter().any(|c| c.corners == culprit_fp) {
                vec![RoofGeometry {
                    error: Some(error()),
                    ..RoofGeometry::default()
                }]
            } else {
                generate_valid(&shafted)
            }
        };
        let mut geos = calc(&p);
        blame_by_result(&p, &mut geos, calc);
        assert_eq!(geos[0].error.as_ref().unwrap().towers, vec![1]);
        // Failing without any shaft too: no tower is named.
        let mut geos = vec![RoofGeometry {
            error: Some(error()),
            ..RoofGeometry::default()
        }];
        blame_by_result(&p, &mut geos, |_| {
            vec![RoofGeometry {
                error: Some(error()),
                ..RoofGeometry::default()
            }]
        });
        assert!(geos[0].error.as_ref().unwrap().towers.is_empty());
    }
}
