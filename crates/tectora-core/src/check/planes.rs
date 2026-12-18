//! Plane analysis of a building's walls: parallel and merged planes, a
//! plane over an inner wall, the walls behind a coplanar error.

use super::*;

/// Two walls of one building whose first roof planes are parallel: same
/// direction, same pitch, not in line. Their planes never meet; between
/// them only other planes (hips, a ridge across) can end one of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParallelPlanes {
    /// The wall further out (along the walls' outward normal).
    pub outer: usize,
    /// The wall further in.
    pub inner: usize,
    /// How much higher the outer wall's plane lies than the inner one's,
    /// at every point, m (negative: lower).
    pub rise: f64,
    /// Distance between the two walls' lines, m.
    pub depth: f64,
}

/// Directions closer than this (1 − cos of the angle) count as parallel.
/// 0.05°: a wall turned out of the axes with its corners rounded to
/// millimetres is up to 0.011° off its direction per 5 m.
pub(super) const PARALLEL_COS: f64 = 4e-7;
/// Pitches closer than this count as equal, degrees.
pub(super) const SAME_PITCH: f64 = 1e-3;
/// Wall lines closer than this are in line (the calculation joins those
/// walls instead, see [`WarningKind::MergedWalls`]), m.
pub(super) const IN_LINE: f64 = 0.01;

/// Every pair of walls of `part` (counter-clockwise, as the calculation
/// takes it) whose first roof planes are parallel. A wall's plane is
/// `z = eave + tan(pitch) · (overhang + d − m·p)` with `m` its outward
/// normal and `d = m·start`, so two such planes differ by a constant.
///
/// `d` is taken from the building's own corner of lowest x and y, not from
/// the project's origin: two walls count as parallel up to 0.05°, and
/// measured from an origin hundreds of metres away that angle is
/// centimetres of `rise` and `depth`, so the same building would be merged
/// or warned about in one place of the site plan and not in another.
pub fn parallel_planes(part: &RoofPart) -> Vec<ParallelPlanes> {
    let n = part.edges.len();
    let low = |f: fn(&crate::model::EdgeDef) -> f64| {
        let v = part.edges.iter().map(f).fold(f64::INFINITY, f64::min);
        if v.is_finite() { v } else { 0.0 }
    };
    let (rx, ry) = (low(|e| e.start.x), low(|e| e.start.y));
    let wall = |i: usize| {
        let e = &part.edges[i];
        let b = part.edges[(i + 1) % n].start;
        let (dx, dy) = (b.x - e.start.x, b.y - e.start.y);
        let len = dx.hypot(dy);
        let sloped = e.pitch_deg > 0.0 && e.pitch_deg < crate::model::GABLE_PITCH_DEG;
        (sloped && len > IN_LINE && e.direction_rad.is_none() && len.is_finite()).then(|| {
            let m = (dy / len, -dx / len);
            let d = m.0 * (e.start.x - rx) + m.1 * (e.start.y - ry);
            let c = e.eave_height + e.pitch_deg.to_radians().tan() * (e.overhang + d);
            (m, d, c, e.pitch_deg)
        })
    };
    let walls: Vec<_> = (0..n).map(wall).collect();
    let mut out = Vec::new();
    for i in 0..n {
        let Some((mi, di, ci, pi)) = walls[i] else {
            continue;
        };
        for (j, wj) in walls.iter().enumerate().skip(i + 1) {
            let Some((mj, dj, cj, pj)) = *wj else {
                continue;
            };
            let same_dir = mi.0 * mj.0 + mi.1 * mj.1 > 1.0 - PARALLEL_COS;
            if !same_dir || (pi - pj).abs() > SAME_PITCH || (di - dj).abs() < IN_LINE {
                continue;
            }
            let (outer, inner, rise) = if di > dj {
                (i, j, ci - cj)
            } else {
                (j, i, cj - ci)
            };
            out.push(ParallelPlanes {
                outer,
                inner,
                rise,
                depth: (di - dj).abs(),
            });
        }
    }
    out
}

/// How far a face of the outer wall must reach past the inner wall's eave
/// line before [`WarningKind::PlaneOverWall`] is reported, m. Faces that
/// end at a hip or a ridge between the two walls stay in front of it.
pub const OVER_WALL_TOL: f64 = 0.10;
/// Rise of an outer plane below which it is the same plane as the inner
/// one (DACAD merges heights within 1 cm and stops with an error on
/// planes this close, see [`coplanar_error_walls`]), m.
pub const SAME_PLANE: f64 = 0.02;

/// [`WarningKind::PlaneOverWall`] for one calculated part: an outer
/// plane with gables on both sides, higher than a parallel inner one, whose
/// face reaches past the inner wall's eave line. One warning per outer wall, naming the inner
/// wall it passes furthest.
pub fn plane_over_wall(part: &RoofPart, geo: &RoofGeometry) -> Vec<RoofWarning> {
    if geo.error.is_some() || part.edges.len() < 4 {
        return Vec::new();
    }
    let n = part.edges.len();
    let mut best: Vec<(usize, usize, f64, f64)> = Vec::new();
    for p in wing_planes(part) {
        if p.rise < SAME_PLANE {
            continue;
        }
        let e = &part.edges[p.inner];
        let b = part.edges[(p.inner + 1) % n].start;
        let len = (b.x - e.start.x).hypot(b.y - e.start.y);
        let m = ((b.y - e.start.y) / len, -(b.x - e.start.x) / len);
        // The inner wall's eave line, as `m·p`.
        let eave = m.0 * e.start.x + m.1 * e.start.y + e.overhang;
        let past = geo
            .faces
            .iter()
            .filter(|f| f.edge == p.outer)
            .flat_map(|f| f.polygon.iter())
            .map(|q| eave - (m.0 * q[0] + m.1 * q[1]))
            .fold(f64::NEG_INFINITY, f64::max);
        if past > OVER_WALL_TOL {
            match best.iter_mut().find(|b| b.0 == p.outer) {
                Some(b) if b.3 >= past => {}
                Some(b) => *b = (p.outer, p.inner, p.rise, past),
                None => best.push((p.outer, p.inner, p.rise, past)),
            }
        }
    }
    best.sort_by_key(|b| b.0);
    best.into_iter()
        .map(|(outer, inner, rise, _)| RoofWarning {
            edges: vec![outer, inner],
            ..RoofWarning::new(WarningKind::PlaneOverWall, rise)
        })
        .collect()
}

/// The parallel planes of `part` whose outer wall is the front of a wing
/// without a ridge of its own: gables on both sides of it, in front of a
/// longer house wall.
///
/// Only gables on both sides leave the outer plane nothing to end it
/// before the inner plane: with an eave beside it, a hip or a valley ends
/// it (a hipped wing whose hip face reaches a little past the main eave,
/// or the two halves of a stepped house, are sound). And a wing stands in
/// front of a longer house wall; a short wall behind a long one is a notch
/// cut into the house, whose own plane the long wall's plane rightly runs
/// over (a gable roof with a corner cut out).
pub fn wing_planes(part: &RoofPart) -> Vec<ParallelPlanes> {
    let n = part.edges.len();
    if n < 4 {
        return Vec::new();
    }
    let wall_len = |k: usize| {
        let a = part.edges[k].start;
        let b = part.edges[(k + 1) % n].start;
        (b.x - a.x).hypot(b.y - a.y)
    };
    parallel_planes(part)
        .into_iter()
        .filter(|p| {
            let gable_beside = [p.outer + n - 1, p.outer + 1]
                .iter()
                .all(|&k| part.edges[k % n].is_gable());
            let same_line = |k: usize| {
                let (ek, ei) = (&part.edges[k], &part.edges[p.inner]);
                k == p.inner
                    || ((ek.pitch_deg - ei.pitch_deg).abs() <= SAME_PITCH
                        && (ek.eave_height - ei.eave_height).abs() < 1e-6
                        && (ek.overhang - ei.overhang).abs() < 1e-6
                        && collinear(part, k, p.inner))
            };
            let behind: f64 = (0..n).filter(|&k| same_line(k)).map(wall_len).sum();
            gable_beside && wall_len(p.outer) < behind
        })
        .collect()
}

/// [`WarningKind::MergedMaterials`] for one calculated part: neighbouring
/// walls in line, with equal eave height, overhang and cladding, of
/// different materials, where the roof has faces of one of them only (the
/// calculation joined them; DACAD's collinear merge compares eave height,
/// overhang and the clad flag, not the material, `dcore::s1::merge`).
/// Such a plane is normally split per wall (`material_split.rs`); this is
/// the fallback where that split could not be made exactly.
pub fn merged_materials(part: &RoofPart, geo: &RoofGeometry) -> Vec<RoofWarning> {
    if geo.error.is_some() || geo.faces.is_empty() {
        return Vec::new();
    }
    let n = part.edges.len();
    let has_faces = |e: usize| geo.faces.iter().any(|f| f.edge == e);
    let mut out = Vec::new();
    for j in 0..n {
        let k = (j + 1) % n;
        if j == k {
            continue;
        }
        let (a, b) = (&part.edges[j], &part.edges[k]);
        if crate::result::counted_material(a.material)
            == crate::result::counted_material(b.material)
            || !one_plane(part, j, k)
        {
            continue;
        }
        let (kept, lost) = match (has_faces(j), has_faces(k)) {
            (true, false) => (j, k),
            (false, true) => (k, j),
            _ => continue,
        };
        out.push(RoofWarning {
            edges: vec![kept, lost],
            ..RoofWarning::new(WarningKind::MergedMaterials, 0.0)
        });
    }
    out
}

/// Whether walls `j` and `k` of `part` (neighbours) are roofed as one
/// plane by the core's merge of walls in line: both eaves, on one line,
/// with the same eave height, overhang and cladding (pitch and material
/// are not compared, dcore s1).
pub(crate) fn one_plane(part: &RoofPart, j: usize, k: usize) -> bool {
    let (Some(a), Some(b)) = (part.edges.get(j), part.edges.get(k)) else {
        return false;
    };
    j != k
        && !a.is_gable()
        && !b.is_gable()
        && (a.eave_height - b.eave_height).abs() < IN_LINE
        && (a.overhang - b.overhang).abs() < IN_LINE
        && a.clad == b.clad
        && collinear(part, j, k)
        && collinear(part, k, j)
}

/// Whether walls `i` and `j` of `part` lie on one line.
pub(super) fn collinear(part: &RoofPart, i: usize, j: usize) -> bool {
    crate::work::tick(1);
    let n = part.edges.len();
    let (a, b) = (part.edges[j].start, part.edges[(j + 1) % n].start);
    let (c, d) = (part.edges[i].start, part.edges[(i + 1) % n].start);
    let len = (b.x - a.x).hypot(b.y - a.y);
    if len < IN_LINE {
        return false;
    }
    let off = |p: Point2| ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) / len;
    off(c).abs() < IN_LINE && off(d).abs() < IN_LINE
}

/// How far an outer plane may lie below a parallel inner one for the two
/// to be named as the likely cause of an error, m: further apart, raising
/// an eave "a little" is no advice.
pub const ERROR_WALLS_RISE: f64 = 0.5;

/// For a part the calculation stops on with `kind`: the outer and inner
/// wall of the parallel planes most likely at fault, where an outer plane
/// lies in, or up to [`ERROR_WALLS_RISE`] below, a parallel inner one.
/// Such planes never meet, so nothing closes the roof between them (a
/// wing whose front eave was lowered until its plane reached the main
/// roof's, with gables or hips beside it). Empty when the
/// part has no such planes, and for the kinds parallel planes cannot
/// cause (a non-convex chimney, an invalid wall).
pub fn coplanar_error_walls(part: &RoofPart, kind: crate::result::CalcErrorKind) -> Vec<usize> {
    use crate::result::CalcErrorKind as K;
    if !matches!(kind, K::OpenFaces | K::Cut | K::NoEnd | K::NoSolution) {
        return Vec::new();
    }
    parallel_planes(part)
        .into_iter()
        .filter(|p| p.rise < crate::coplanar::MERGE_TOL && p.rise > -ERROR_WALLS_RISE)
        .min_by(|a, b| a.rise.abs().total_cmp(&b.rise.abs()))
        .map(|p| vec![p.outer, p.inner])
        .unwrap_or_default()
}
