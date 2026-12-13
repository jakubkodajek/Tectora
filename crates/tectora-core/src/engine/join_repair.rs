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
use super::sol_result::{SolCut, SolResult, SolResultLine, line_kind};
use crate::check::{AUDIT_BELOW, Host, covered_region, host, to_geo};
use geo::{Area, BooleanOps, MultiPolygon};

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
#[cfg(test)]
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

/// An edge line of a building's own roof: (part, code, end a, end b).
type OwnLine = (usize, i32, [f64; 3], [f64; 3]);

/// The ring walked through a piece's `edges` in list order, each edge
/// turned to start at its end nearer the point reached: its corners. A
/// spur (an edge whose far end meets nothing, the next edge starting at
/// its start) is walked back, so it becomes a zero-width antenna, and a
/// gap is closed straight: the ring's area does not depend on where the
/// job lies (round 2 D3).
pub(crate) fn walked(edges: &[(usize, i32)], lines: &[SolResultLine]) -> Vec<[f64; 3]> {
    walk(edges, lines).0
}

/// [`walked`] and the positions in `edges` of the spurs it walked back.
fn walk(edges: &[(usize, i32)], lines: &[SolResultLine]) -> (Vec<[f64; 3]>, Vec<usize>) {
    let segs: Vec<(usize, [f64; 3], [f64; 3])> = edges
        .iter()
        .enumerate()
        .filter_map(|(k, &(li, s))| lines.get(li).map(|l| (k, start(l, s), end(l, s))))
        .collect();
    if segs.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let near = |p: [f64; 3], s: &(usize, [f64; 3], [f64; 3])| dist(p, s.1).min(dist(p, s.2));
    let mut c = if near(segs[0].2, &segs[1]) <= near(segs[0].1, &segs[1]) {
        (segs[0].1, segs[0].2)
    } else {
        (segs[0].2, segs[0].1)
    };
    let mut k = segs[0].0;
    let mut pts = vec![c.0, c.1];
    let mut spurs = Vec::new();
    for s in &segs[1..] {
        // A spur: the next edge starts at neither end of this one's far
        // end but at its start; the walk goes back along it, so it is an
        // antenna of no area (the join lists a spur once).
        let mut at = c.1;
        if near(c.1, s) > GAP && near(c.0, s) <= GAP {
            pts.push(c.0);
            at = c.0;
            spurs.push(k);
        }
        let o = if dist(at, s.1) <= dist(at, s.2) {
            (s.1, s.2)
        } else {
            (s.2, s.1)
        };
        pts.push(o.0);
        pts.push(o.1);
        c = o;
        k = s.0;
    }
    (pts, spurs)
}

/// How far a joined face's booked area may lie off what its geometry
/// gives (walked outline, less its part hidden under another building,
/// less its other cut-outs) before the audit replaces it, m². Over the
/// reference's multi-building results no face is more off than 0.125 m²
/// (M3_0013, a spur the reference books; round 2 D3 survey).
pub(crate) const AUDIT_TOL: f64 = 0.25;

/// One face of a joined building as the area audit sees it, m².
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq)]
pub struct AuditRow {
    pub part: usize,
    /// The RD2 model and wall of the face.
    pub model: i32,
    pub wall: i32,
    /// What the join booked: its pieces less its cut-outs.
    pub booked: f64,
    /// The area of its pieces' walked rings.
    pub walked: f64,
    /// Its part hidden under another building's roof.
    pub hidden: f64,
    /// Its cut-outs that are no other building's (chimneys, openings,
    /// dormers).
    pub cuts: f64,
    /// Its cut-outs by another building, as the join booked them.
    pub building_cuts: f64,
}

impl AuditRow {
    /// What the face's geometry gives: walked less hidden less cut-outs.
    pub fn expected(&self) -> f64 {
        self.walked - self.hidden - self.cuts
    }
}

thread_local! {
    static SURVEY: std::cell::RefCell<Option<Vec<AuditRow>>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    static AUDIT_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` without the area audit: the join's own figures, for the
/// result as drawn (`calc::generate_project_as_drawn`).
pub(crate) fn without_audit<R>(f: impl FnOnce() -> R) -> R {
    let before = AUDIT_OFF.with(|a| a.replace(true));
    let r = f();
    AUDIT_OFF.with(|a| a.set(before));
    r
}

/// Runs `f` and returns, beside its result, every face the area audit
/// looked at during it (for the fixture survey tests).
#[doc(hidden)]
pub fn audit_survey<R>(f: impl FnOnce() -> R) -> (R, Vec<AuditRow>) {
    let before = SURVEY.with(|s| s.borrow_mut().replace(Vec::new()));
    let r = f();
    let rows = SURVEY.with(|s| std::mem::replace(&mut *s.borrow_mut(), before));
    (r, rows.unwrap_or_default())
}

/// The sloped area of a walked ring of a face of pitch `pitch_deg`: its
/// plan area / cos(pitch). The corners' heights carry the core's float32
/// noise (a ridge end 8 mm apart in `tr_0_0`), the pitch does not.
fn sloped_area(ring: &[[f64; 3]], pitch_deg: f64) -> f64 {
    let plan: Vec<Point2> = ring.iter().map(|p| Point2::new(p[0], p[1])).collect();
    signed_area(&plan).abs() / pitch_deg.to_radians().cos()
}

/// What the audit measured on one face of `SolResult::faces`.
struct Measure {
    /// Index into the faces.
    face: usize,
    part: usize,
    /// Per piece: the positions of the spurs its walk went back along.
    spurs: Vec<Vec<usize>>,
    /// Per piece: its walked area.
    areas: Vec<f64>,
    /// The face's covered part ([`AuditRow::hidden`]).
    hidden: f64,
    /// Booked less expected.
    off: f64,
}

/// The second pass of the audit (plan addendum r2d): a building with any
/// face off by more than [`AUDIT_TOL`] has every measured face rewritten
/// to what its geometry gives (the join's other bookings for it at this
/// place are the same float sums, no evidence): pieces to their walked
/// areas without their spurs, the cut-outs by buildings replaced by one of
/// the covered part. A building without such a face keeps every booked
/// figure. Returns the m² changed per part and the lines of the spurs
/// dropped.
fn correct(res: &mut SolResult, measures: &[Measure], parts: usize) -> (Vec<f64>, Vec<usize>) {
    let mut changed = vec![0.0; parts];
    let mut dropped = Vec::new();
    let mut wrong = vec![false; parts];
    for m in measures {
        if m.part < parts && m.off.is_finite() && m.off.abs() > AUDIT_TOL {
            wrong[m.part] = true;
        }
    }
    for m in measures {
        if m.part >= parts
            || !wrong[m.part]
            || !m.off.is_finite()
            || !m.areas.iter().all(|a| a.is_finite())
        {
            continue;
        }
        let Some(f) = res.faces.get_mut(m.face) else {
            continue;
        };
        for ((s, a), spurs) in f.surfaces.iter_mut().zip(&m.areas).zip(&m.spurs) {
            s.1 = *a;
            for &k in spurs.iter().rev() {
                if k < s.0.len() {
                    dropped.push(s.0[k].0);
                    s.0.remove(k);
                }
            }
        }
        f.cuts.retain(|c| !c.by_building);
        if m.hidden > 0.0 {
            f.cuts.push(SolCut {
                area: -m.hidden,
                opening: None,
                by_building: true,
                edges: Vec::new(),
            });
        }
        changed[m.part] += m.off.abs();
    }
    (changed, dropped)
}

/// The area audit on `res` (round 2 D3, MATH-101/102/104, HUNT-106): per
/// visible sloped face of a building, what the join booked against
/// what its geometry gives ([`AuditRow::expected`]); a building with a
/// face off by more than [`AUDIT_TOL`] takes the expected areas on all its
/// faces ([`correct`]). Returns m² changed per part.
fn audit(
    project: &Project,
    map: &Rd2Map,
    rd2: &Rd2,
    sol: &CoreSol,
    res: &mut SolResult,
) -> Vec<f64> {
    let parts = project.parts.len();
    let (_, planes) = own_roofs(project, map, rd2, sol);
    let hosts: Vec<Option<Host>> = (0..parts)
        .map(|j| {
            host(
                &project.parts[j].outline(),
                planes.iter().filter(|p| p.part == j).filter_map(|p| {
                    let [a, b, c, d] = p.plane.map(|v| v as f64);
                    (c.abs() > 1e-9).then(|| (p.plan.clone(), [-a / c, -b / c, d / c]))
                }),
            )
        })
        .collect();
    // The chimneys and roof openings written to the core: covered on
    // every face, whichever building they stand on.
    let objects = project
        .chimneys
        .iter()
        .chain(&project.roof_openings)
        .map(|c| &c.corners)
        .filter(|c| c.len() >= 3 && signed_area(c).is_finite() && signed_area(c).abs() > 1e-9)
        .fold(MultiPolygon::new(vec![]), |acc, c| {
            acc.union(&MultiPolygon::new(vec![to_geo(c)]))
        });
    let lines = res.lines.clone();
    let mut rows = Vec::new();
    let mut measures = Vec::new();
    for (fi, f) in res.faces.iter().enumerate() {
        let Some((pi, _)) = map.find(f.model, f.wall) else {
            continue;
        };
        if !sloped(f) || pi >= parts {
            continue;
        }
        crate::work::tick(f.surfaces.len());
        let walks: Vec<(Vec<[f64; 3]>, Vec<usize>)> =
            f.surfaces.iter().map(|(e, _)| walk(e, &lines)).collect();
        let rings: Vec<&Vec<[f64; 3]>> = walks.iter().map(|w| &w.0).collect();
        // Sloped area from the plan: the corners' heights carry the core's
        // float32 noise (a ridge end 8 mm apart in `tr_0_0`), the pitch
        // does not.
        let areas: Vec<f64> = rings.iter().map(|r| sloped_area(r, f.pitch_deg)).collect();
        // The other cut-outs in plan: the join can book a hidden piece as
        // part of a chimney's or opening's cut-out (release audit
        // 2026-11-28 MATH-002), so the hidden part is what lies outside them.
        let cut_plan = f
            .cuts
            .iter()
            .filter(|c| !c.by_building)
            .map(|c| walked(&c.edges, &lines))
            .filter(|r| r.len() >= 3)
            .map(|r| {
                r.iter()
                    .map(|p| Point2::new(p[0], p[1]))
                    .collect::<Vec<_>>()
            })
            .filter(|pts| signed_area(pts).is_finite() && signed_area(pts).abs() > 1e-9)
            .fold(MultiPolygon::new(vec![]), |acc, pts| {
                acc.union(&MultiPolygon::new(vec![to_geo(&pts)]))
            });
        let hidden: f64 = rings
            .iter()
            .filter_map(|r| covered_region(r, f.pitch_deg, &hosts, pi, AUDIT_BELOW, Some(&objects)))
            .map(|(h, cos)| h.difference(&cut_plan).unsigned_area() / cos)
            .sum();
        let row = AuditRow {
            part: pi,
            model: f.model,
            wall: f.wall,
            booked: f.surfaces.iter().map(|s| s.1).sum::<f64>()
                + f.cuts.iter().map(|c| c.area).sum::<f64>(),
            walked: areas.iter().sum(),
            hidden,
            cuts: -f
                .cuts
                .iter()
                .filter(|c| !c.by_building)
                .map(|c| c.area)
                .sum::<f64>(),
            building_cuts: -f
                .cuts
                .iter()
                .filter(|c| c.by_building)
                .map(|c| c.area)
                .sum::<f64>(),
        };
        let off = row.booked - row.expected();
        measures.push(Measure {
            face: fi,
            part: pi,
            spurs: walks.into_iter().map(|w| w.1).collect(),
            areas,
            hidden,
            off,
        });
        rows.push(row);
    }
    let (changed, dropped) = correct(res, &measures, parts);
    // A spur no piece uses any more is no line of the roof.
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
    SURVEY.with(|s| {
        if let Some(v) = s.borrow_mut().as_mut() {
            v.extend(rows);
        }
    });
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
    let (areas, codes) = match core {
        Some((rd2, sol)) => (
            if AUDIT_OFF.with(std::cell::Cell::get) {
                vec![0.0; parts]
            } else {
                audit(project, map, rd2, sol, res)
            },
            lost_edges(project, map, rd2, sol, res),
        ),
        None => (vec![0.0; parts], vec![Vec::new(); parts]),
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
    use crate::engine::sol_result::SolResultFace;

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
        newell_area(&walked(edges, lines))
    }

    #[test]
    fn a_closed_ring_walks_to_its_area_either_way() {
        let lines = square();
        let edges = vec![(0, 1), (1, 1), (2, 1), (3, 1)];
        assert!((area_of(&edges, &lines) - 12.0).abs() < 1e-12);
        let back = vec![(3, -1), (2, -1), (1, -1), (0, -1)];
        assert!((area_of(&back, &lines) - 12.0).abs() < 1e-12);
        // Directions written wrong do not matter: each edge starts at its
        // end nearer the point reached.
        let wrong = vec![(0, 1), (1, -1), (2, 1), (3, -1)];
        assert!((area_of(&wrong, &lines) - 12.0).abs() < 1e-12);
    }

    #[test]
    fn a_spur_adds_nothing() {
        let mut lines = square();
        // A spur from (4, 0) out to (5, -1) and back, as the join writes it
        // (one line, listed once): an antenna of no area.
        lines.push(line([4.0, 0.0], [5.0, -1.0]));
        let edges = vec![(0, 1), (4, 1), (1, 1), (2, 1), (3, 1)];
        assert!((area_of(&edges, &lines) - 12.0).abs() < 1e-12);
    }

    #[test]
    fn a_spur_whose_tip_lies_nearer_another_corner_adds_nothing() {
        // tr_0_0's construct: the spur from (4, 0) runs to (0.5, 2.0), and
        // the next edge (4, 0)-(4, 3) is listed from its far end; walking
        // on from the tip to the nearer end would book a triangle.
        let mut lines = square();
        lines.push(line([4.0, 0.0], [0.5, 2.0]));
        lines[1] = line([4.0, 3.0], [4.0, 0.0]);
        let edges = vec![(0, 1), (4, 1), (1, -1), (2, 1), (3, 1)];
        assert!((area_of(&edges, &lines) - 12.0).abs() < 1e-12);
    }

    #[test]
    fn a_missing_edge_is_closed_straight() {
        let lines = square();
        // The left side is missing: the ring is closed from (0, 3) to (0, 0).
        let edges = vec![(0, 1), (1, 1), (2, 1)];
        assert!((area_of(&edges, &lines) - 12.0).abs() < 1e-12);
    }

    #[test]
    fn the_walked_area_does_not_depend_on_where_the_piece_lies() {
        // tr_0_0's construct: an open list whose shoelace sum moves with
        // the job; the walked ring does not.
        let mut first = None;
        for (dx, dy) in [(0.0, 0.0), (13.0, -7.25), (250.125, 99.5)] {
            let mv =
                |a: [f64; 2], b: [f64; 2]| line([a[0] + dx, a[1] + dy], [b[0] + dx, b[1] + dy]);
            let lines = vec![
                mv([0.0, 0.0], [4.0, 0.0]),
                mv([4.0, 0.0], [4.0, 3.0]),
                mv([4.0, 3.0], [2.0, 3.0]),
                mv([2.0, 3.0], [2.0, 1.0]),
                mv([0.0, 3.0], [0.0, 0.0]),
            ];
            let edges = vec![(0, 1), (1, 1), (2, 1), (3, 1), (4, 1)];
            let a = area_of(&edges, &lines);
            let want = *first.get_or_insert(a);
            assert!(a > 1.0, "{a}");
            assert!((area_of(&edges, &lines) - want).abs() < 1e-9);
        }
    }

    #[test]
    fn the_plan_measure_agrees_with_the_true_area_and_ignores_height_noise() {
        // The 4 x 3 rectangle in the plane z = tan(30°) y.
        let t = 30f64.to_radians().tan();
        let ring = |noise: f64| -> Vec<[f64; 3]> {
            [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    [
                        p[0],
                        p[1],
                        t * p[1] + if i % 2 == 0 { noise } else { -noise },
                    ]
                })
                .collect()
        };
        let exact = ring(0.0);
        assert!((sloped_area(&exact, 30.0) - newell_area(&exact)).abs() < 1e-3);
        assert!((sloped_area(&exact, 30.0) - 12.0 / 30f64.to_radians().cos()).abs() < 1e-9);
        assert_eq!(sloped_area(&ring(1e-3), 30.0), sloped_area(&exact, 30.0));
    }

    fn face(model: i32, wall: i32, area: f64, cut: Option<f64>) -> SolResultFace {
        SolResultFace {
            model,
            wall,
            pitch_deg: 30.0,
            clad: true,
            surfaces: vec![(vec![(0, 1), (1, 1), (2, 1), (3, 1)], area)],
            cuts: cut
                .map(|c| SolCut {
                    area: c,
                    opening: None,
                    by_building: true,
                    edges: Vec::new(),
                })
                .into_iter()
                .collect(),
        }
    }

    fn measure(face: usize, part: usize, area: f64, hidden: f64, off: f64) -> Measure {
        Measure {
            face,
            part,
            spurs: vec![Vec::new()],
            areas: vec![area],
            hidden,
            off,
        }
    }

    #[test]
    fn one_face_over_the_tolerance_corrects_its_whole_building_and_no_other() {
        // Building 0: one face 0.4 off, one 0.1 off; building 1: 0.2 off.
        let mut res = SolResult {
            lines: square(),
            faces: vec![
                face(1, 1, 10.4, None),
                face(1, 3, 12.0, Some(-2.1)),
                face(2, 5, 8.2, None),
            ],
            negative_lines: crate::engine::sol_result::NegativeLines::Drop,
        };
        let measures = [
            measure(0, 0, 10.0, 0.0, 0.4),
            measure(1, 0, 12.0, 2.0, 0.1),
            measure(2, 1, 8.0, 0.0, 0.2),
        ];
        let (changed, dropped) = correct(&mut res, &measures, 2);
        assert!(dropped.is_empty());
        assert_eq!(res.faces[0].surfaces[0].1, 10.0);
        // The face within the tolerance takes its expected area too: its
        // walked area, its cut-out by the other building the covered part.
        assert_eq!(res.faces[1].surfaces[0].1, 12.0);
        assert_eq!(res.faces[1].cuts.len(), 1);
        assert_eq!(res.faces[1].cuts[0].area, -2.0);
        // Building 1 keeps every booked figure.
        assert_eq!(res.faces[2].surfaces[0].1, 8.2);
        assert!(
            (changed[0] - 0.5).abs() < 1e-12 && changed[1] == 0.0,
            "{changed:?}"
        );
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
