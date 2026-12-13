//! Two repairs of what the join of several buildings (DACAD's
//! Modellverschnitt, [`crate::modell`]) leaves open, above the join and
//! without changing it (audit 2026-12-13 MATH-001, MATH-002; owner rule 2
//! of 2026-12-13: above the core, correct behaviour is decided on
//! geometry):
//!
//! 1. **Outline.** A visible piece whose edge list does not chain (a gap of
//!    more than [`GAP`] between one edge's end and the next one's start)
//!    is walked again: an edge whose removal closes the chain is dropped
//!    (up to two in a row; in the reported job a spur of 2.06 m lying
//!    under the annex), a gap that stays is closed straight. The piece's
//!    area becomes the area of that outline: the shoelace sum of an open
//!    list depends on where the job lies, the outline's does not. A
//!    dropped line no piece uses any more is left out of the lines. Only
//!    where the booked area lies more than [`OUTLINE_TOL`] off the
//!    outline: the reference's own M3_0013 books such a piece 0.12 m² off
//!    and keeps it (plan addendum 1 A1).
//! 2. **Lost roof edge.** A line the join left without a code (17) that is
//!    an edge of a visible sloped piece, lies on an eave, shed-top or verge
//!    line of its own building's roof in the core's SOL, and is free of
//!    every other building's roof takes that line's code. "Free": at
//!    [`FREE_POINTS`] or more of 7 evenly spaced points no other
//!    building's sloped face (taken [`NEAR`] wider in plan) has its plane
//!    at or above the point less [`NEAR`]. The reference leaves eaves and
//!    verges uncoded on purpose where another roof lies on or over them
//!    (fixtures C47, C60 to C66, M3_0012, M3_0019, M3_0347): there another
//!    building's plane lies within 5 cm of the line at 7 of 7 points; at
//!    the verges the join lost it is so at 0 or 1 of 7.
//!
//! Both say so on the building: [`WarningKind::JoinCorrected`].

use crate::check::{RoofWarning, WarningKind};
use crate::coresol::{CoreSol, Rd2};
use crate::geom::{Point2, signed_area};
use crate::model::Project;
use crate::openings::inside;

use super::rd2_write::Rd2Map;
use super::sol_result::{SolResult, SolResultLine, line_kind};

/// A gap between two edges of a piece that breaks its chain, m (the join
/// merges points within 2 cm).
const GAP: f64 = 0.05;
/// How close an uncoded line's ends lie to a line of its own roof, m.
const ON_LINE: f64 = 0.03;
/// How near another roof must be to cover a point, in plan and in
/// height, m.
const NEAR: f64 = 0.05;
/// Points of 7 that must be free for a lost edge.
const FREE_POINTS: usize = 5;
/// The line code of a line without a code.
const NO_CODE: i32 = 17;
/// Codes a lost edge can take: eave, shed top, verges.
const EDGE_CODES: [i32; 5] = [1, 5, 6, 7, 8];

/// What the repairs changed on one building.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Repair {
    /// m² the area of its pieces changed by (in sum, as an amount).
    pub area: f64,
    /// The line codes restored, as DACAD codes (`OL`, `T`, ...).
    pub codes: Vec<&'static str>,
}

impl Repair {
    fn is_empty(&self) -> bool {
        self.area == 0.0 && self.codes.is_empty()
    }

    /// The building's [`WarningKind::JoinCorrected`], if anything changed.
    pub(crate) fn warning(&self) -> Option<RoofWarning> {
        (!self.is_empty()).then(|| RoofWarning {
            code: (!self.codes.is_empty()).then(|| self.codes.join(", ")),
            ..RoofWarning::new(WarningKind::JoinCorrected, self.area)
        })
    }
}

/// Whether a face of the join's result is a visible sloped roof face (the
/// faces [`super::sol_result::sol_geometries`] makes roof faces of).
fn sloped(f: &super::sol_result::SolResultFace) -> bool {
    f.clad && (f.pitch_deg - 90.0).abs() > 90.0 - crate::model::GABLE_PITCH_DEG
}

fn start(l: &SolResultLine, s: i32) -> [f64; 3] {
    if s > 0 { l.a } else { l.b }
}

fn end(l: &SolResultLine, s: i32) -> [f64; 3] {
    if s > 0 { l.b } else { l.a }
}

fn dist(p: [f64; 3], q: [f64; 3]) -> f64 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

/// Distance from `p` to the segment `a`–`b` in 3D.
fn seg_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t])
}

/// True area of the polygon through `pts` (Newell).
pub(crate) fn newell_area(pts: &[[f64; 3]]) -> f64 {
    let n = pts.len();
    let mut s = [0.0; 3];
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        s[0] += (p[1] - q[1]) * (p[2] + q[2]);
        s[1] += (p[2] - q[2]) * (p[0] + q[0]);
        s[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    0.5 * (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt()
}

/// A piece's edges: (line index, direction +1 / -1).
type Edges = Vec<(usize, i32)>;

/// An edge line of a building's own roof: (part, code, end a, end b).
type OwnLine = (usize, i32, [f64; 3], [f64; 3]);

/// `edges` walked again so they chain: the edge list and the lines
/// dropped from it; `None` when it chains already (it is then left
/// untouched).
pub(crate) fn rechain(
    edges: &[(usize, i32)],
    lines: &[SolResultLine],
) -> Option<(Edges, Vec<usize>)> {
    let line = |e: (usize, i32)| lines.get(e.0);
    if edges.iter().any(|&e| line(e).is_none()) {
        return None;
    }
    let link = |e: &[(usize, i32)], from: usize, to: usize| -> f64 {
        let (a, b) = (e[from % e.len()], e[to % e.len()]);
        match (line(a), line(b)) {
            (Some(x), Some(y)) => dist(end(x, a.1), start(y, b.1)),
            _ => f64::INFINITY,
        }
    };
    let n0 = edges.len();
    if n0 < 3 || (0..n0).all(|k| link(edges, k, k + 1) <= GAP) {
        return None;
    }
    let mut e = edges.to_vec();
    let mut dropped = Vec::new();
    let mut k = 0;
    let mut steps = 0;
    while k < e.len() && steps < 4 * n0 {
        steps += 1;
        let n = e.len();
        if link(&e, k, k + 1) <= GAP {
            k += 1;
            continue;
        }
        // Removals around the gap after edge k, as (first removed, how
        // many): the new link must close.
        let tries: [(usize, usize); 4] = [(k, 1), (k + 1, 1), (k + n - 1, 2), (k + 1, 2)];
        let mut done = false;
        for (first, count) in tries {
            if n < count + 3 {
                continue;
            }
            let before = first + n - 1;
            let after = first + count;
            if link(&e, before, after) > GAP {
                continue;
            }
            // Remove `count` edges starting at `first` (mod n).
            let idx: Vec<usize> = (0..count).map(|j| (first + j) % n).collect();
            let mut sorted = idx.clone();
            sorted.sort_unstable_by(|a, b| b.cmp(a));
            for i in sorted {
                dropped.push(e[i].0);
                e.remove(i);
            }
            k = (first % n).saturating_sub(1).min(e.len().saturating_sub(1));
            done = true;
            break;
        }
        if !done {
            // The gap stays and is closed straight.
            k += 1;
        }
    }
    Some((e, dropped))
}

/// The corners of the outline through `edges`: each edge's start, and its
/// end too where a gap over [`GAP`] follows it (the gap closed straight).
pub(crate) fn outline_points(edges: &[(usize, i32)], lines: &[SolResultLine]) -> Vec<[f64; 3]> {
    let n = edges.len();
    let mut pts = Vec::with_capacity(2 * n);
    for k in 0..n {
        let (Some(l), Some(next)) = (lines.get(edges[k].0), lines.get(edges[(k + 1) % n].0)) else {
            continue;
        };
        pts.push(start(l, edges[k].1));
        if dist(end(l, edges[k].1), start(next, edges[(k + 1) % n].1)) > GAP {
            pts.push(end(l, edges[k].1));
        }
    }
    pts
}

/// How far a piece's booked area may lie off the area of its own outline
/// before repair 1 replaces it, m². The join books the same construct (a
/// line of code 15, then a spur of code 8 back into the cut-out that no
/// other piece uses) small in the reference's own result M3_0013 (spur
/// 0.235 m: booked 41.214, outline 41.337, 0.12 m² off; the reference's
/// figures stay, OS 0.24 included) and large in `tr_0_0` (spur 2.062 m:
/// booked 48.363, outline 45.893, 2.47 m² off). No rule of shape tells
/// them apart (audit 2026-12-13, plan addendum 1 A1): no joined face is
/// booked more than this off its own outline.
pub(crate) const OUTLINE_TOL: f64 = 0.25;

/// A piece of `edges` booked at `area`, walked again: the new edge list,
/// the lines dropped and the outline's area; `None` when it chains, when
/// its outline is degenerate, or when the booked area lies within
/// [`OUTLINE_TOL`] of the outline (the join's result stays bit for bit).
pub(crate) fn repaired_piece(
    edges: &[(usize, i32)],
    area: f64,
    lines: &[SolResultLine],
) -> Option<(Edges, Vec<usize>, f64)> {
    let (e, gone) = rechain(edges, lines)?;
    let pts = outline_points(&e, lines);
    let a = newell_area(&pts);
    if !a.is_finite() || pts.len() < 3 || (a - area).abs() <= OUTLINE_TOL {
        return None;
    }
    Some((e, gone, a))
}

/// Repair 1 on `res`: the pieces of every visible sloped face whose edges
/// do not chain. Returns m² changed per part.
fn outlines(map: &Rd2Map, res: &mut SolResult, parts: usize) -> Vec<f64> {
    let mut changed = vec![0.0; parts];
    let mut dropped: Vec<usize> = Vec::new();
    let lines = res.lines.clone();
    for f in res.faces.iter_mut() {
        let Some((pi, _)) = map.find(f.model, f.wall) else {
            continue;
        };
        if !sloped(f) || pi >= parts {
            continue;
        }
        for (edges, area) in f.surfaces.iter_mut() {
            let Some((e, gone, a)) = repaired_piece(edges, *area, &lines) else {
                continue;
            };
            changed[pi] += (a - *area).abs();
            *edges = e;
            *area = a;
            dropped.extend(gone);
        }
    }
    // A dropped line no piece uses any more is no line of the roof.
    for li in dropped {
        let used = res
            .faces
            .iter()
            .flat_map(|f| &f.surfaces)
            .any(|(edges, _)| edges.iter().any(|&(l, _)| l == li));
        if !used && let Some(l) = res.lines.get_mut(li) {
            l.code = NO_CODE;
        }
    }
    changed
}

/// A sloped face of the core's SOL: its building, plan polygon and plane.
struct SolPlane {
    part: usize,
    plan: Vec<Point2>,
    plane: [f32; 4],
}

impl SolPlane {
    fn z(&self, p: Point2) -> f64 {
        let pl = self.plane;
        (pl[3] as f64 - pl[0] as f64 * p.x - pl[1] as f64 * p.y) / pl[2] as f64
    }

    /// Whether `p` lies in the face's plan or within [`NEAR`] of it.
    fn near(&self, p: Point2) -> bool {
        if inside(&self.plan, p) {
            return true;
        }
        let n = self.plan.len();
        (0..n).any(|i| {
            let (a, b) = (self.plan[i], self.plan[(i + 1) % n]);
            seg_dist([p.x, p.y, 0.0], [a.x, a.y, 0.0], [b.x, b.y, 0.0]) <= NEAR
        })
    }
}

/// The edge lines (eave, shed top, verge) of each building's own roof and
/// the sloped faces of all buildings, from the core's SOL as
/// `find_hosts` reads it.
fn own_roofs(
    project: &Project,
    map: &Rd2Map,
    rd2: &Rd2,
    sol: &CoreSol,
) -> (Vec<OwnLine>, Vec<SolPlane>) {
    let mut edges = Vec::new();
    let mut planes = Vec::new();
    let p64 = |p: [f32; 3]| [p[0] as f64, p[1] as f64, p[2] as f64];
    for f in &sol.faces {
        if f.ch != b'W' || f.sub < 0 {
            continue;
        }
        let Some((mi, _)) = rd2.find_wall(b'W', f.wall) else {
            continue;
        };
        let Some(model) = rd2.models.get(mi) else {
            continue;
        };
        let Some((part, ei)) = map.find(model.no, f.wall) else {
            continue;
        };
        if part >= project.parts.len() || ei == usize::MAX {
            continue;
        }
        for &e in &f.edges {
            if let Some(l) = sol.line(e)
                && EDGE_CODES.contains(&l.code)
            {
                edges.push((part, l.code, p64(l.p), p64(l.q)));
            }
        }
        let pts: Vec<Point2> = f
            .edges
            .iter()
            .filter_map(|&e| sol.line(e).map(|l| l.oriented(e).0))
            .map(|p| Point2::new(p[0] as f64, p[1] as f64))
            .collect();
        if f.plane[2].abs() < 1e-6 || pts.len() < 3 || signed_area(&pts).abs() < 1e-9 {
            continue;
        }
        planes.push(SolPlane {
            part,
            plan: pts,
            plane: f.plane,
        });
    }
    (edges, planes)
}

/// Repair 2 on `res`: uncoded lines of visible sloped pieces that are a
/// roof edge of their own building and free of the others' roofs. Returns
/// the codes restored per part.
fn lost_edges(
    project: &Project,
    map: &Rd2Map,
    rd2: &Rd2,
    sol: &CoreSol,
    res: &mut SolResult,
) -> Vec<Vec<&'static str>> {
    let parts = project.parts.len();
    let mut restored: Vec<Vec<&'static str>> = vec![Vec::new(); parts];
    if !res.lines.iter().any(|l| l.code == NO_CODE) {
        return restored;
    }
    let (own, planes) = own_roofs(project, map, rd2, sol);
    for li in 0..res.lines.len() {
        let l = res.lines[li];
        if l.code != NO_CODE || l.negative || dist(l.a, l.b) <= GAP {
            continue;
        }
        // The building of the visible sloped piece the line is an edge of.
        let Some(pi) = res.faces.iter().find_map(|f| {
            (sloped(f)
                && f.surfaces
                    .iter()
                    .any(|(e, _)| e.iter().any(|&(x, _)| x == li)))
            .then(|| map.find(f.model, f.wall).map(|(p, _)| p))
            .flatten()
        }) else {
            continue;
        };
        if pi >= parts {
            continue;
        }
        let Some(&(_, code, _, _)) = own.iter().find(|&&(p, _, a, b)| {
            p == pi && seg_dist(l.a, a, b) <= ON_LINE && seg_dist(l.b, a, b) <= ON_LINE
        }) else {
            continue;
        };
        let free = (0..7)
            .filter(|&i| {
                let t = (i as f64 + 0.5) / 7.0;
                let q = [
                    l.a[0] + (l.b[0] - l.a[0]) * t,
                    l.a[1] + (l.b[1] - l.a[1]) * t,
                    l.a[2] + (l.b[2] - l.a[2]) * t,
                ];
                let at = Point2::new(q[0], q[1]);
                !planes
                    .iter()
                    .any(|f| f.part != pi && f.near(at) && f.z(at) >= q[2] - NEAR)
            })
            .count();
        if free < FREE_POINTS {
            continue;
        }
        res.lines[li].code = code;
        if let Some((kind, side)) = line_kind(code) {
            let c = crate::result::RoofLine {
                kind,
                a: l.a,
                b: l.b,
                side,
            }
            .dacad_code();
            if !restored[pi].contains(&c) {
                restored[pi].push(c);
            }
        }
    }
    restored
}

/// Both repairs on the join's result `res`; what they changed, per part.
pub(crate) fn repair(
    project: &Project,
    map: &Rd2Map,
    core: Option<(&Rd2, &CoreSol)>,
    res: &mut SolResult,
) -> Vec<Repair> {
    let parts = project.parts.len();
    let areas = outlines(map, res, parts);
    let codes = match core {
        Some((rd2, sol)) => lost_edges(project, map, rd2, sol, res),
        None => vec![Vec::new(); parts],
    };
    areas
        .into_iter()
        .zip(codes)
        .map(|(area, codes)| Repair { area, codes })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: [f64; 2], b: [f64; 2]) -> SolResultLine {
        SolResultLine {
            a: [a[0], a[1], 0.0],
            b: [b[0], b[1], 0.0],
            code: 1,
            negative: false,
        }
    }

    /// A 4 × 3 rectangle: lines 0..4 run round it.
    fn square() -> Vec<SolResultLine> {
        vec![
            line([0.0, 0.0], [4.0, 0.0]),
            line([4.0, 0.0], [4.0, 3.0]),
            line([4.0, 3.0], [0.0, 3.0]),
            line([0.0, 3.0], [0.0, 0.0]),
        ]
    }

    fn area_of(edges: &[(usize, i32)], lines: &[SolResultLine]) -> f64 {
        newell_area(&outline_points(edges, lines))
    }

    #[test]
    fn a_closed_ring_is_left_untouched() {
        let lines = square();
        let edges = vec![(0, 1), (1, 1), (2, 1), (3, 1)];
        assert_eq!(rechain(&edges, &lines), None);
        // Run backwards, too.
        let back = vec![(3, -1), (2, -1), (1, -1), (0, -1)];
        assert_eq!(rechain(&back, &lines), None);
    }

    #[test]
    fn a_spur_is_dropped() {
        let mut lines = square();
        // A spur from (4, 0) out to (5, -1), listed once.
        lines.push(line([4.0, 0.0], [5.0, -1.0]));
        let edges = vec![(0, 1), (4, 1), (1, 1), (2, 1), (3, 1)];
        let (e, dropped) = rechain(&edges, &lines).unwrap();
        assert_eq!(e, vec![(0, 1), (1, 1), (2, 1), (3, 1)]);
        assert_eq!(dropped, vec![4]);
        assert!((area_of(&e, &lines) - 12.0).abs() < 1e-12);
    }

    #[test]
    fn two_spurs_in_a_row_are_dropped() {
        let mut lines = square();
        lines.push(line([4.0, 0.0], [5.0, -1.0]));
        lines.push(line([5.0, -1.0], [6.0, -1.0]));
        let edges = vec![(0, 1), (4, 1), (5, 1), (1, 1), (2, 1), (3, 1)];
        let (e, dropped) = rechain(&edges, &lines).unwrap();
        assert_eq!(e, vec![(0, 1), (1, 1), (2, 1), (3, 1)]);
        assert_eq!(dropped.len(), 2);
    }

    #[test]
    fn a_missing_edge_is_closed_straight() {
        let lines = square();
        // The left side is missing: the ring is closed from (0, 3) to (0, 0).
        let edges = vec![(0, 1), (1, 1), (2, 1)];
        let (e, dropped) = rechain(&edges, &lines).unwrap();
        assert_eq!(e, edges);
        assert!(dropped.is_empty());
        assert!((area_of(&e, &lines) - 12.0).abs() < 1e-12);
    }

    #[test]
    fn a_piece_off_its_outline_within_the_tolerance_is_left_as_booked() {
        // The 4 x 3 square with a spur from (4, 0) back to (3.9, 0.0):
        // booked areas 0.12 and 0.30 m² off the outline's 12.
        let mut lines = square();
        lines.push(line([4.0, 0.0], [3.9, 0.0]));
        let edges = vec![(0, 1), (4, 1), (1, 1), (2, 1), (3, 1)];
        assert_eq!(repaired_piece(&edges, 12.12, &lines), None);
        let (e, gone, a) = repaired_piece(&edges, 12.30, &lines).unwrap();
        assert_eq!(e, vec![(0, 1), (1, 1), (2, 1), (3, 1)]);
        assert_eq!(gone, vec![4]);
        assert!((a - 12.0).abs() < 1e-12);
    }

    #[test]
    fn a_free_line_is_free_and_a_covered_one_is_not() {
        // A plane at z = 1 over the square.
        let f = SolPlane {
            part: 1,
            plan: vec![
                Point2::new(0.0, 0.0),
                Point2::new(4.0, 0.0),
                Point2::new(4.0, 3.0),
                Point2::new(0.0, 3.0),
            ],
            plane: [0.0, 0.0, 1.0, 1.0],
        };
        // A line at z = 0.97 under it: covered (plane above the point less 5 cm).
        let p = Point2::new(2.0, 1.0);
        assert!(f.near(p) && f.z(p) >= 0.97 - NEAR);
        // A line at z = 1.2 over it: free.
        assert!(f.z(p) < 1.2 - NEAR);
        // A point 10 cm outside the plan: free.
        assert!(!f.near(Point2::new(4.1, 1.0)));
        assert!(f.near(Point2::new(4.04, 1.0)));
    }
}
