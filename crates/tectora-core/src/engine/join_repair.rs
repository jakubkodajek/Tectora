//! The audits of what the join of several buildings (DACAD's
//! Modellverschnitt, [`crate::modell`]) books, above the join and without
//! changing it (audit 2026-12-13 rounds 1 and 2; owner rule 2 of
//! 2026-12-13: above the core, correct behaviour is decided on geometry):
//!
//! 1. **Area audit** (round 2 D3, [`AUDIT_TOL`]): every visible sloped
//!    face of a joined building is measured by its walked outline, less
//!    the part covered by another building, less its other cut-outs; a
//!    building with a face booked further off than the tolerance takes
//!    the measured areas on all its faces. Off for the result as drawn
//!    ([`without_audit`]).
//! 2. **Line audit** (round 2 D4, plan addendum r2e, `line_audit`): roof
//!    edges the join lost (rule 2), abutments and valleys it left
//!    uncoded (rules 3a and 4), and abutments where a face passes through
//!    another building's wall and the join made no edge (rule 3b). Over
//!    every multi-building reference case none of them changes a line
//!    (`dacad_cases`, the line survey).
//!
//! Both say so on the building: [`WarningKind::JoinCorrected`].

use crate::check::{RoofWarning, WarningKind};
use crate::coresol::{CoreSol, Rd2};
use crate::geom::{Point2, signed_area};
use crate::model::Project;
use crate::openings::inside;

use super::rd2_write::Rd2Map;
use super::sol_result::{SolCut, SolResult, SolResultLine, line_kind};
use crate::check::{AUDIT_BELOW, Host, covered_region, host, to_geo, vertices};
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
/// The line code of a ridge and of a shed top.
const RIDGE: i32 = 2;
const SHED_TOP: i32 = 5;
/// How far the join moves a corner it merges, m: a line within this of a
/// line of its own building's roof at both ends lies on it (rule 5a).
const MERGE: f64 = 0.07;

/// What the repairs changed on one building.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Repair {
    /// m² the area of its pieces changed by (in sum, as an amount).
    pub area: f64,
    /// The line codes restored, as DACAD codes (`OL`, `T`, ...).
    pub codes: Vec<&'static str>,
    /// The line codes of lines recoded from another code (rule 5a: a
    /// ridge the join had booked as shed tops, `F`).
    pub recoded: Vec<&'static str>,
}

impl Repair {
    fn is_empty(&self) -> bool {
        self.area == 0.0 && self.codes.is_empty() && self.recoded.is_empty()
    }

    /// The building's [`WarningKind::JoinCorrected`], if anything changed.
    pub(crate) fn warning(&self) -> Option<RoofWarning> {
        (!self.is_empty()).then(|| RoofWarning {
            code: (!self.codes.is_empty()).then(|| self.codes.join(", ")),
            recoded: (!self.recoded.is_empty()).then(|| self.recoded.join(", ")),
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

/// How far above a face another building's roof counts as nearly in its
/// plane, m (plan addendum r2f): a roof that close hides the face only
/// where its own visible pieces are counted. Where the core leaves the
/// other roof's piece out there (it reads an overhang within 5 cm square
/// to a face as not built), the face keeps its part, so the plan is
/// counted once and never by neither roof.
const NEAR_PLANE: f64 = 0.10;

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
/// result as drawn (`calc::generate_project_as_drawn`). The audit is on
/// again after `f`, also when `f` panics (a pose that panics is left out
/// and the calculation goes on).
pub(crate) fn without_audit<R>(f: impl FnOnce() -> R) -> R {
    struct On(bool);
    impl Drop for On {
        fn drop(&mut self) {
            AUDIT_OFF.with(|a| a.set(self.0));
        }
    }
    let _on = On(AUDIT_OFF.with(|a| a.replace(true)));
    f()
}

type Survey<T> = std::thread::LocalKey<std::cell::RefCell<Option<Vec<T>>>>;

/// Runs `f` with `key` collecting rows and returns them beside its result;
/// the collection before it is restored after `f`, also when `f` panics.
fn surveyed<T: 'static, R>(key: &'static Survey<T>, f: impl FnOnce() -> R) -> (R, Vec<T>) {
    struct Restore<T: 'static> {
        key: &'static Survey<T>,
        before: Option<Option<Vec<T>>>,
    }
    impl<T: 'static> Drop for Restore<T> {
        fn drop(&mut self) {
            if let Some(b) = self.before.take() {
                self.key.with(|s| *s.borrow_mut() = b);
            }
        }
    }
    let mut guard = Restore {
        key,
        before: Some(key.with(|s| s.borrow_mut().replace(Vec::new()))),
    };
    let r = f();
    let before = guard.before.take().unwrap_or_default();
    let rows = key.with(|s| std::mem::replace(&mut *s.borrow_mut(), before));
    (r, rows.unwrap_or_default())
}

thread_local! {
    static OWN: std::cell::RefCell<Option<Vec<Vec<f64>>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` and returns, beside its result, each area audit's own-measure
/// misses during it, in order: per building of the audited project, its
/// final area less its own roof less what covers it less its objects'
/// cut-outs, m² (addendum r2g; the last audit of a calculation is its
/// result's).
pub(crate) fn own_survey<R>(f: impl FnOnce() -> R) -> (R, Vec<Vec<f64>>) {
    surveyed(&OWN, f)
}

/// Runs `f` and returns, beside its result, every face the area audit
/// looked at during it (for the fixture survey tests).
#[doc(hidden)]
pub fn audit_survey<R>(f: impl FnOnce() -> R) -> (R, Vec<AuditRow>) {
    surveyed(&SURVEY, f)
}

/// The sloped area of a walked ring of a face of pitch `pitch_deg`: its
/// plan area / cos(pitch). The corners' heights carry the core's float32
/// noise (a ridge end 8 mm apart in `tr_0_0`), the pitch does not.
fn sloped_area(ring: &[[f64; 3]], pitch_deg: f64) -> f64 {
    let area: f64 = loops(ring)
        .iter()
        .map(|(l, hole)| {
            let a = signed_area(&plan_of_ring(l)).abs();
            if *hole { -a } else { a }
        })
        .sum();
    area.max(0.0) / pitch_deg.to_radians().cos()
}

fn plan_of_ring(ring: &[[f64; 3]]) -> Vec<Point2> {
    ring.iter().map(|p| Point2::new(p[0], p[1])).collect()
}

/// The simple loops of a walked ring (addendum r2g, MATH-001): the ring is
/// split where the walk comes back to a corner it has visited (within
/// [`ON_LINE`]); loops under 1e-9 m² (spurs) are dropped; a loop inside
/// another is a hole (`true`), any other adds with its absolute area. A
/// ring that never comes back is its one loop.
fn loops(ring: &[[f64; 3]]) -> Vec<(Vec<[f64; 3]>, bool)> {
    let close = |a: &[f64; 3], b: &[f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]) <= ON_LINE;
    let mut found: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut path: Vec<[f64; 3]> = Vec::new();
    for p in ring {
        if let Some(j) = path.iter().position(|q| close(q, p)) {
            found.push(path.split_off(j));
            path.push(found.last().map_or(*p, |l| l[0]));
        } else {
            path.push(*p);
        }
    }
    found.push(path);
    let found: Vec<(Vec<[f64; 3]>, f64)> = found
        .into_iter()
        .filter(|l| l.len() >= 3)
        .map(|l| {
            let a = signed_area(&plan_of_ring(&l)).abs();
            (l, a)
        })
        .filter(|(_, a)| a.is_finite() && *a > 1e-9)
        .collect();
    found
        .iter()
        .map(|(l, a)| {
            let pts = plan_of_ring(l);
            let n = pts.len() as f64;
            let c = Point2::new(
                pts.iter().map(|p| p.x).sum::<f64>() / n,
                pts.iter().map(|p| p.y).sum::<f64>() / n,
            );
            let hole = found
                .iter()
                .any(|(m, b)| b > a && inside(&plan_of_ring(m), c));
            (l.clone(), hole)
        })
        .collect()
}

/// The union of `polys`, every step counted in the checks' allowance by
/// what it is given (round 3 ARCH-201) and tidied: counted once for all,
/// 50 star chimneys over each other ran 37 s and more inside the bound
/// (round 4 ARCH-401).
fn union_counted(polys: Vec<MultiPolygon<f64>>) -> MultiPolygon<f64> {
    if polys.len() < 2 {
        return polys
            .into_iter()
            .next()
            .unwrap_or_else(|| MultiPolygon::new(vec![]));
    }
    // One by one: `unary_union` ran minutes on the heavily overlapping
    // plans of a fan of twenty, this fold under a second (round 3
    // ARCH-201).
    polys.into_iter().fold(MultiPolygon::new(vec![]), |acc, p| {
        crate::check::tick_overlay(vertices(&acc) + vertices(&p));
        crate::check::tidy(acc.union(&p))
    })
}

/// The plan a walked ring covers: its loops less its holes ([`loops`]).
fn ring_plan(ring: &[[f64; 3]]) -> MultiPolygon<f64> {
    let ls = loops(ring);
    crate::check::tick_overlay(ring.len());
    let add = ls
        .iter()
        .filter(|(_, hole)| !hole)
        .fold(MultiPolygon::new(vec![]), |acc, (l, _)| {
            acc.union(&MultiPolygon::new(vec![to_geo(&plan_of_ring(l))]))
        });
    ls.iter()
        .filter(|(_, hole)| *hole)
        .fold(add, |acc, (l, _)| {
            acc.difference(&MultiPolygon::new(vec![to_geo(&plan_of_ring(l))]))
        })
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
/// faces ([`correct`]). A roof hides another only where it is itself
/// counted ([`NEAR_PLANE`], addendum r2f). Returns m² changed per part.
fn audit(
    project: &Project,
    map: &Rd2Map,
    rd2: &Rd2,
    sol: &CoreSol,
    res: &mut SolResult,
) -> Vec<f64> {
    let parts = project.parts.len();
    let planes = own_roofs(project, map, rd2, sol).planes;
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
    // every face, whichever building they stand on; those beside every
    // building cover nothing and stay out of the union (round 4
    // ARCH-401).
    let objects = union_counted(
        project
            .chimneys
            .iter()
            .chain(&project.roof_openings)
            .map(|c| &c.corners)
            .filter(|c| c.len() >= 3 && signed_area(c).is_finite() && signed_area(c).abs() > 1e-9)
            .filter(|c| {
                let b = crate::check::bbox(c);
                hosts
                    .iter()
                    .flatten()
                    .any(|h| crate::check::boxes_meet(b, h.1))
            })
            .map(|c| MultiPolygon::new(vec![to_geo(c)]))
            .collect(),
    );
    let lines = res.lines.clone();
    // Per building, the plan its visible sloped pieces count, before any
    // correction (r2f: a roof hides another only where it is itself
    // counted).
    let mut pieces: Vec<Vec<MultiPolygon<f64>>> = vec![Vec::new(); parts];
    for f in &res.faces {
        let Some((pi, _)) = map.find(f.model, f.wall) else {
            continue;
        };
        if !sloped(f) || pi >= parts {
            continue;
        }
        for (e, _) in &f.surfaces {
            pieces[pi].push(ring_plan(&walk(e, &lines).0));
        }
    }
    // What the other buildings count, built only for a building that has
    // a part under a roof nearly in its plane.
    let counted: Vec<std::cell::OnceCell<MultiPolygon<f64>>> =
        (0..parts).map(|_| std::cell::OnceCell::new()).collect();
    let counted_of = |pi: usize| counted[pi].get_or_init(|| union_counted(pieces[pi].clone()));
    let others: Vec<std::cell::OnceCell<MultiPolygon<f64>>> =
        (0..parts).map(|_| std::cell::OnceCell::new()).collect();
    let others_of = |pi: usize| {
        others[pi].get_or_init(|| {
            union_counted(
                (0..parts)
                    .filter(|&j| j != pi)
                    .map(|j| counted_of(j).clone())
                    .collect(),
            )
        })
    };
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
            .map(|pts| MultiPolygon::new(vec![to_geo(&pts)]))
            .collect();
        let cut_plan = union_counted(cut_plan);
        // Each simple loop of a ring is covered on its own (MATH-001); a
        // hole loop is taken out of the ring's region.
        let covered = |r: &[[f64; 3]], below: f64| -> Option<(MultiPolygon<f64>, f64)> {
            let ls = loops(r);
            let mut cos = None;
            let mut region = MultiPolygon::new(vec![]);
            for (l, _) in ls.iter().filter(|(_, hole)| !hole) {
                let (h, c) = covered_region(l, f.pitch_deg, &hosts, pi, below, Some(&objects))?;
                cos = Some(c);
                crate::check::tick_overlay(vertices(&region) + vertices(&h));
                region = region.union(&h);
            }
            for (l, _) in ls.iter().filter(|(_, hole)| *hole) {
                crate::check::tick_overlay(vertices(&region) + l.len());
                region = region.difference(&MultiPolygon::new(vec![to_geo(&plan_of_ring(l))]));
            }
            Some((region, cos?))
        };
        let hidden: f64 = rings
            .iter()
            .filter_map(|r| {
                let (all, cos) = covered(r, AUDIT_BELOW)?;
                let (far, _) = covered(r, NEAR_PLANE)?;
                // The part under a roof nearly in this plane that no other
                // building counts: kept on this face when it is more than
                // the audit's tolerance, else the region stays as it was.
                crate::check::tick_overlay(vertices(&all) + vertices(&far));
                let near = all.difference(&far);
                // Less than the tolerance under such a roof: the region
                // stays, whatever the others count of it.
                if near.unsigned_area() / cos <= AUDIT_TOL {
                    return Some((all, cos));
                }
                let others = others_of(pi);
                crate::check::tick_overlay(vertices(&near) + vertices(others));
                let kept = near.intersection(others);
                if (near.unsigned_area() - kept.unsigned_area()) / cos <= AUDIT_TOL {
                    return Some((all, cos));
                }
                Some((far.union(&kept), cos))
            })
            .map(|(h, cos)| {
                crate::check::tick_overlay(vertices(&h) + vertices(&cut_plan));
                h.difference(&cut_plan).unsigned_area() / cos
            })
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
    // The own measure (addendum r2g, MATH-002): per building, its own
    // roof from the core's faces less what covers it, less its objects'
    // cut-outs; the poses are ranked by how far the final areas lie from
    // it. Only measured while a pose run asks for it.
    let own = OWN.with(|o| o.borrow().is_some()).then(|| {
        let mut own = vec![0.0f64; parts];
        for pl in planes.iter().filter(|pl| pl.part < parts) {
            let [a, b, c, _] = pl.plane.map(|v| v as f64);
            if c.abs() < 1e-9 {
                continue;
            }
            crate::work::tick(1);
            let cos = c.abs() / (a * a + b * b + c * c).sqrt();
            let ring: Vec<[f64; 3]> = pl.plan.iter().map(|p| [p.x, p.y, pl.z(*p)]).collect();
            let covered = covered_region(
                &ring,
                cos.acos().to_degrees(),
                &hosts,
                pl.part,
                AUDIT_BELOW,
                None,
            )
            .map_or(0.0, |(h, _)| h.unsigned_area());
            own[pl.part] += (signed_area(&pl.plan).abs() - covered) / cos;
        }
        for r in &rows {
            if r.part < parts {
                own[r.part] -= r.cuts;
            }
        }
        own
    });
    let (changed, dropped) = correct(res, &measures, parts);
    if let Some(own) = own {
        let mut d: Vec<f64> = own.iter().map(|o| -o).collect();
        for f in &res.faces {
            let Some((pi, _)) = map.find(f.model, f.wall) else {
                continue;
            };
            if sloped(f) && pi < parts {
                d[pi] += f.surfaces.iter().map(|s| s.1).sum::<f64>()
                    + f.cuts.iter().map(|c| c.area).sum::<f64>();
            }
        }
        OWN.with(|o| {
            if let Some(v) = o.borrow_mut().as_mut() {
                v.push(d);
            }
        });
    }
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

/// The lines of each building's own roof and the sloped faces of all
/// buildings, from the core's SOL as `find_hosts` reads it.
struct OwnRoofs {
    /// Edge lines: eave, shed top, verges ([`EDGE_CODES`]).
    edges: Vec<OwnLine>,
    /// Ridges (rule 5a only; rule 2 must not see them).
    ridges: Vec<OwnLine>,
    planes: Vec<SolPlane>,
}

/// See [`OwnRoofs`].
fn own_roofs(project: &Project, map: &Rd2Map, rd2: &Rd2, sol: &CoreSol) -> OwnRoofs {
    let mut edges = Vec::new();
    let mut ridges = Vec::new();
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
            if let Some(l) = sol.line(e) {
                if EDGE_CODES.contains(&l.code) {
                    edges.push((part, l.code, p64(l.p), p64(l.q)));
                } else if l.code == RIDGE {
                    ridges.push((part, l.code, p64(l.p), p64(l.q)));
                }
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
    OwnRoofs {
        edges,
        ridges,
        planes,
    }
}

/// Lines rules 3 and 4 code or add are at least this long, m: the
/// reference leaves a valley stub of 0.26 m uncoded in M3_0024; below it a
/// line is the join's choice (plan addendum r2e).
const MIN_RESTORED: f64 = 0.5;
/// How far a neighbour's roof rises above a line it abuts, m.
const ABOVE: f64 = 0.05;
/// Ends closer in height than this make a level line, m.
const LEVEL: f64 = 0.02;
/// A piece whose corners all lie within this of a plane lies in it, m.
const IN_PLANE: f64 = 0.02;
/// How far either side of a wall the face must reach for rule 3b, m.
const ACROSS: f64 = 0.03;
/// Where the face's slope is read beside a line for the abutment table, m.
const BESIDE: f64 = 0.1;
/// The step a wall is walked in by rule 3b, m.
const STEP: f64 = 0.01;

/// What a line rule of the audit did, or (rule `table`) an abutment the
/// join coded itself with the code the table gives it, for the fixture
/// surveys.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq)]
pub struct LineRow {
    /// `2` lost edge, `3a` / `3b` abutment, `4` valley, `5a` ridge
    /// booked as shed top, `table` an abutment of the join.
    pub rule: &'static str,
    pub part: usize,
    /// The code given (or, for `table`, the join's).
    pub code: i32,
    /// For `table`: the code the abutment table gives.
    pub want: Option<i32>,
    pub a: [f64; 3],
    pub b: [f64; 3],
}

thread_local! {
    static LINE_SURVEY: std::cell::RefCell<Option<Vec<LineRow>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` and returns, beside its result, what the line rules did
/// during it and the join's own abutments ([`LineRow`]).
#[doc(hidden)]
pub fn line_survey<R>(f: impl FnOnce() -> R) -> (R, Vec<LineRow>) {
    surveyed(&LINE_SURVEY, f)
}

fn note(row: LineRow) {
    LINE_SURVEY.with(|s| {
        if let Some(v) = s.borrow_mut().as_mut() {
            v.push(row);
        }
    });
}

/// The 7 points rules 2 to 4 test a line at.
fn seven(a: [f64; 3], b: [f64; 3]) -> [[f64; 3]; 7] {
    std::array::from_fn(|i| {
        let t = (i as f64 + 0.5) / 7.0;
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    })
}

fn plan_of(q: [f64; 3]) -> Point2 {
    Point2::new(q[0], q[1])
}

/// The plane through a walked ring (Newell's normal through its mean).
#[derive(Debug, Clone, Copy)]
struct RingPlane {
    c: [f64; 3],
    n: [f64; 3],
}

impl RingPlane {
    fn of(ring: &[[f64; 3]]) -> Option<RingPlane> {
        let k = ring.len();
        if k < 3 {
            return None;
        }
        let (mut n, mut c) = ([0.0; 3], [0.0; 3]);
        for i in 0..k {
            let (p, q) = (ring[i], ring[(i + 1) % k]);
            n[0] += (p[1] - q[1]) * (p[2] + q[2]);
            n[1] += (p[2] - q[2]) * (p[0] + q[0]);
            n[2] += (p[0] - q[0]) * (p[1] + q[1]);
            for d in 0..3 {
                c[d] += p[d] / k as f64;
            }
        }
        (n[2].abs() > 1e-9 && n.iter().chain(&c).all(|v| v.is_finite()))
            .then_some(RingPlane { c, n })
    }

    fn z(&self, p: Point2) -> f64 {
        self.c[2] - (self.n[0] * (p.x - self.c[0]) + self.n[1] * (p.y - self.c[1])) / self.n[2]
    }
}

/// The abutment table of the reference's own results (plan addendum
/// r2e, 350 lines of the 50 multi-building reference jobs): a sloping
/// line is a side abutment (WS, 11); a level one is a front abutment (WV,
/// 9) where the visible face falls away from it, a back abutment (WH, 10)
/// where the face rises from it.
fn abutment_code(a: [f64; 3], b: [f64; 3], falls_away: bool) -> i32 {
    if (a[2] - b[2]).abs() > LEVEL {
        11
    } else if falls_away {
        9
    } else {
        10
    }
}

/// Whether the face of `plane` falls away from line `a`-`b`: its height
/// [`BESIDE`] from the line's middle towards `side` (a plan direction
/// across the line) lies below the line.
fn falls_away(plane: &RingPlane, a: [f64; 3], b: [f64; 3], side: Point2) -> bool {
    let m = [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ];
    plane.z(Point2::new(m[0] + side.x * BESIDE, m[1] + side.y * BESIDE)) < m[2]
}

/// The plan direction across `a`-`b` that points into `plan`, if either
/// does.
fn into_plan(plan: &[Point2], a: [f64; 3], b: [f64; 3]) -> Option<Point2> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    if len <= 1e-9 {
        return None;
    }
    let n = Point2::new(-dy / len, dx / len);
    let m = Point2::new((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
    [n, Point2::new(-n.x, -n.y)]
        .into_iter()
        .find(|s| inside(plan, Point2::new(m.x + s.x * BESIDE, m.y + s.y * BESIDE)))
}

/// Whether `l` lies along `a`-`b`: both its ends within `tol` of it.
fn along(l: &SolResultLine, a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    seg_dist(l.a, a, b) <= tol && seg_dist(l.b, a, b) <= tol
}

/// The intervals both lists cover.
fn overlap(x: &[(f64, f64)], y: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(a0, a1) in x {
        for &(b0, b1) in y {
            let (s, e) = (a0.max(b0), a1.min(b1));
            if e > s {
                out.push((s, e));
            }
        }
    }
    out
}

/// The runs of `0..=steps` where `ok` holds, as (first, last).
fn runs(steps: usize, mut ok: impl FnMut(usize) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for i in 0..=steps {
        if ok(i) {
            run = Some(run.map_or((i, i), |r| (r.0, i)));
        } else if let Some(r) = run.take() {
            out.push(r);
        }
    }
    out.extend(run);
    out
}

/// A visible sloped piece of [`line_audit`]: building, face, walked ring,
/// plan and plane.
type VisiblePiece = (usize, usize, Vec<[f64; 3]>, Vec<Point2>, Option<RingPlane>);

/// A visible sloped piece: its walked ring, plan and plane.
#[derive(Clone, Copy)]
struct Piece<'a> {
    ring: &'a [[f64; 3]],
    plan: &'a [Point2],
    plane: Option<RingPlane>,
}

/// Whether `at` lies inside or within [`NEAR`] of building `j`'s walls.
fn near_walls(walls: &[Vec<Point2>], j: usize, at: Point2) -> bool {
    let Some(w) = walls.get(j) else {
        return false;
    };
    let n = w.len();
    inside(w, at)
        || (0..n).any(|i| {
            let (a, b) = (w[i], w[(i + 1) % n]);
            seg_dist([at.x, at.y, 0.0], [a.x, a.y, 0.0], [b.x, b.y, 0.0]) <= NEAR
        })
}

/// What rules 2, 3a and 4 of [`line_audit`] give the uncoded line `l`,
/// an edge of `piece` of building `pi` (`own_code`: the code of its own
/// roof's eave, shed-top or verge line it lies on), against the other
/// buildings' faces `planes` and walls `walls`; `coded` are the lines the
/// audit coded before it. `None`: the line stays uncoded.
fn decide(
    l: &SolResultLine,
    pi: usize,
    own_code: Option<i32>,
    piece: Piece<'_>,
    planes: &[SolPlane],
    walls: &[Vec<Point2>],
    coded: &[([f64; 3], [f64; 3])],
) -> Option<(&'static str, i32)> {
    let pts = seven(l.a, l.b);
    let (rule, code) = if let Some(code) = own_code {
        // Rule 2.
        let free = pts
            .iter()
            .filter(|&&q| {
                let at = plan_of(q);
                !planes.iter().any(|f| {
                    f.part != pi
                        && f.near(at)
                        && f.z(at) >= q[2] - NEAR
                        && (f.z(at) <= q[2] + NEAR || near_walls(walls, f.part, at))
                })
            })
            .count();
        if free < FREE_POINTS {
            return None;
        }
        ("2", code)
    } else {
        if dist(l.a, l.b) < MIN_RESTORED || coded.iter().any(|&(a, b)| along(l, a, b, ON_LINE)) {
            return None;
        }
        let in_plane = |f: &SolPlane| {
            !piece.ring.is_empty()
                && piece
                    .ring
                    .iter()
                    .all(|&q| (f.z(plan_of(q)) - q[2]).abs() <= IN_PLANE)
        };
        // The piece goes on in one plane in another building's face.
        if planes
            .iter()
            .any(|f| f.part != pi && in_plane(f) && pts.iter().all(|&q| f.near(plan_of(q))))
        {
            return None;
        }
        let level = (l.a[2] - l.b[2]).abs() <= LEVEL;
        let on_wall = |j: usize| {
            let w = &walls[j];
            let n = w.len();
            (0..n).any(|i| {
                let (a, b) = (w[i], w[(i + 1) % n]);
                let flat =
                    |q: [f64; 3]| seg_dist([q[0], q[1], 0.0], [a.x, a.y, 0.0], [b.x, b.y, 0.0]);
                flat(l.a) <= ON_LINE && flat(l.b) <= ON_LINE
            })
        };
        let abuts = (0..walls.len()).filter(|&j| j != pi).any(|j| {
            on_wall(j)
                && pts
                    .iter()
                    .filter(|&&q| {
                        let at = plan_of(q);
                        planes
                            .iter()
                            .any(|f| f.part == j && f.near(at) && f.z(at) > q[2] + ABOVE)
                    })
                    .count()
                    >= FREE_POINTS
        });
        if abuts {
            let (Some(plane), Some(side)) = (piece.plane, into_plan(piece.plan, l.a, l.b)) else {
                return None;
            };
            (
                "3a",
                abutment_code(l.a, l.b, falls_away(&plane, l.a, l.b, side)),
            )
        } else if planes.iter().any(|f| {
            f.part != pi
                && !in_plane(f)
                && pts.iter().all(|&q| {
                    let at = plan_of(q);
                    f.near(at) && (f.z(at) - q[2]).abs() <= ON_LINE
                })
        }) {
            ("4", if level { 15 } else { 4 })
        } else {
            return None;
        }
    };
    Some((rule, code))
}

/// The line audit on `res` (round 2 D4, plan addendum r2e), after the area
/// audit. Returns the codes restored or added per part, and the codes of
/// lines recoded from another code per part (rule 5a).
///
/// - **Rule 2, lost roof edge.** An uncoded edge of a visible sloped
///   piece on an eave, shed-top or verge line of its own building's roof,
///   free of the other buildings' roofs at [`FREE_POINTS`] of 7 points,
///   takes that code. Another building's face covers a point only when it
///   lies over it (plan near, plane at or above the point less [`NEAR`])
///   and either lies on the line (within [`NEAR`]) or the point is inside
///   or within [`NEAR`] of that building's walls: a roof passing above a
///   verge outside its own walls (an overhang) does not cover it.
/// - **Rules 3a and 4** take an uncoded edge of at least [`MIN_RESTORED`]
///   of a visible sloped piece that is no eave, verge or shed-top of its
///   own roof (those are rule 2's alone) and whose piece does not go on in
///   one plane in another building's face. 3a, lost abutment: both ends
///   within [`ON_LINE`] in plan of one wall of another building whose roof
///   lies more than [`ABOVE`] above it at [`FREE_POINTS`] of 7 points;
///   coded by [`abutment_code`]. 4, lost valley: else, all 7 points in or
///   near one face of another building and within [`ON_LINE`] of its
///   plane, that face not in one plane with the piece: a valley (K) when
///   it slopes, a gorge (S) when level. A line is coded once (a second one
///   along a line just coded is left). See [`decide`].
/// - **Rule 3b, abutment the join made no edge for** ([`through_walls`]):
///   where a visible sloped piece of a building passes through another
///   building's wall, under that building's roof ([`ABOVE`]) inside the
///   wall and not covered outside it, for at least [`MIN_RESTORED`], and
///   no coded line lies along it, a line on the piece's plane is added to
///   the piece's building, coded by [`abutment_code`].
/// - **Rule 5a, ridge booked as shed top** (round 3 MATH-001,
///   [`ridges_booked_as_shed_top`]), before rule 3b.
fn line_audit(
    project: &Project,
    map: &Rd2Map,
    rd2: &Rd2,
    sol: &CoreSol,
    res: &mut SolResult,
) -> (Vec<Vec<&'static str>>, Vec<Vec<&'static str>>) {
    let parts = project.parts.len();
    let mut restored: Vec<Vec<&'static str>> = vec![Vec::new(); parts];
    let mut recoded: Vec<Vec<&'static str>> = vec![Vec::new(); parts];
    let name = |code: i32, a: [f64; 3], b: [f64; 3]| {
        line_kind(code)
            .map(|(kind, side)| crate::result::RoofLine { kind, a, b, side }.dacad_code())
    };
    let add = |list: &mut Vec<Vec<&'static str>>, pi: usize, c: Option<&'static str>| {
        if let Some(c) = c
            && let Some(r) = list.get_mut(pi)
            && !r.contains(&c)
        {
            r.push(c);
        }
    };
    let mut say = |pi: usize, code: i32, a: [f64; 3], b: [f64; 3]| {
        add(&mut restored, pi, name(code, a, b));
    };
    let OwnRoofs {
        edges: own,
        ridges,
        planes,
    } = own_roofs(project, map, rd2, sol);
    let walls: Vec<Vec<Point2>> = project.parts.iter().map(|p| p.outline()).collect();
    // The visible sloped pieces: building, face, ring and plane.
    let lines = res.lines.clone();
    let mut pieces: Vec<VisiblePiece> = Vec::new();
    for (fi, f) in res.faces.iter().enumerate() {
        let Some((pi, _)) = map.find(f.model, f.wall) else {
            continue;
        };
        if !sloped(f) || pi >= parts {
            continue;
        }
        for (e, _) in &f.surfaces {
            let ring = walked(e, &lines);
            let plan: Vec<Point2> = ring.iter().map(|&q| plan_of(q)).collect();
            let plane = RingPlane::of(&ring);
            pieces.push((pi, fi, ring, plan, plane));
        }
    }
    let piece_of = |li: usize| -> Option<usize> {
        pieces.iter().position(|(_, fi, _, _, _)| {
            res.faces[*fi]
                .surfaces
                .iter()
                .any(|(e, _)| e.iter().any(|&(x, _)| x == li))
        })
    };
    // The join's own abutments against the table (survey only).
    if LINE_SURVEY.with(|s| s.borrow().is_some()) {
        for (li, l) in lines.iter().enumerate() {
            if !(9..=11).contains(&l.code) || l.negative || dist(l.a, l.b) < MIN_RESTORED {
                continue;
            }
            let Some(k) = piece_of(li) else { continue };
            let (pi, _, _, plan, plane) = &pieces[k];
            let (Some(plane), Some(side)) = (plane, into_plan(plan, l.a, l.b)) else {
                continue;
            };
            note(LineRow {
                rule: "table",
                part: *pi,
                code: l.code,
                want: Some(abutment_code(l.a, l.b, falls_away(plane, l.a, l.b, side))),
                a: l.a,
                b: l.b,
            });
        }
    }
    let mut coded: Vec<([f64; 3], [f64; 3])> = Vec::new();
    for li in 0..res.lines.len() {
        let l = res.lines[li];
        if l.code != NO_CODE || l.negative || dist(l.a, l.b) <= GAP {
            continue;
        }
        let Some(k) = piece_of(li) else { continue };
        let (pi, _, ring, plan, plane) = &pieces[k];
        let pi = *pi;
        crate::work::tick(planes.len() * 7);
        let own_code = own
            .iter()
            .find(|&&(p, _, a, b)| {
                p == pi && seg_dist(l.a, a, b) <= ON_LINE && seg_dist(l.b, a, b) <= ON_LINE
            })
            .map(|x| x.1);
        let Some((rule, code)) = decide(
            &l,
            pi,
            own_code,
            Piece {
                ring,
                plan,
                plane: *plane,
            },
            &planes,
            &walls,
            &coded,
        ) else {
            continue;
        };
        res.lines[li].code = code;
        coded.push((l.a, l.b));
        say(pi, code, l.a, l.b);
        note(LineRow {
            rule,
            part: pi,
            code,
            want: None,
            a: l.a,
            b: l.b,
        });
    }
    // Rule 5a.
    let part_of = |li: usize| piece_of(li).map(|k| pieces[k].0);
    for (li, code) in ridges_booked_as_shed_top(&res.lines, part_of, &ridges, &own) {
        let l = res.lines[li];
        let pi = part_of(li).unwrap_or(usize::MAX);
        res.lines[li].code = code;
        if code != NO_CODE {
            // Not an added edge: a line the join booked under another
            // code (round 4 ERR-402), said apart.
            add(&mut recoded, pi, name(code, l.a, l.b));
        }
        note(LineRow {
            rule: "5a",
            part: pi,
            code,
            want: None,
            a: l.a,
            b: l.b,
        });
    }
    // Rule 3b.
    let visible: Vec<(usize, &[Point2], Option<RingPlane>)> = pieces
        .iter()
        .map(|(pi, _, _, plan, plane)| (*pi, plan.as_slice(), *plane))
        .collect();
    let added = through_walls(&visible, &planes, &walls, &res.lines);
    for &(pi, l) in &added {
        say(pi, l.code, l.a, l.b);
        note(LineRow {
            rule: "3b",
            part: pi,
            code: l.code,
            want: None,
            a: l.a,
            b: l.b,
        });
    }
    res.added.extend(added);
    (restored, recoded)
}

/// Rule 5a of [`line_audit`] (round 3 MATH-001): where a ridge passes 0
/// to 7 cm above a neighbour's roof the join merges a face corner, the
/// ridge is no longer shared by its two faces and each books its top edge
/// as a shed top (5). A shed-top line of `lines`, not negative, at least
/// [`MIN_RESTORED`] long, on a visible piece of building `part_of(i)`,
/// whose both ends lie within [`MERGE`] of one of that building's own
/// `ridges` and not so on one of its own shed-top lines (`own`), is that
/// ridge: code 2. Taken longest first; one whose both ends lie within
/// [`MERGE`] of a line already recoded on the same building is the same
/// ridge booked from the other face: no code. Returns (line, new code).
fn ridges_booked_as_shed_top(
    lines: &[SolResultLine],
    part_of: impl Fn(usize) -> Option<usize>,
    ridges: &[OwnLine],
    own: &[OwnLine],
) -> Vec<(usize, i32)> {
    let mut order: Vec<usize> = (0..lines.len())
        .filter(|&i| {
            let l = &lines[i];
            l.code == SHED_TOP && !l.negative && dist(l.a, l.b) >= MIN_RESTORED
        })
        .collect();
    order.sort_by(|&x, &y| {
        dist(lines[y].a, lines[y].b)
            .total_cmp(&dist(lines[x].a, lines[x].b))
            .then(x.cmp(&y))
    });
    let mut out = Vec::new();
    let mut recoded: Vec<(usize, [f64; 3], [f64; 3])> = Vec::new();
    for li in order {
        let l = lines[li];
        let Some(pi) = part_of(li) else { continue };
        crate::work::tick(ridges.len() + own.len() + 1);
        let on =
            |a: [f64; 3], b: [f64; 3]| seg_dist(l.a, a, b) <= MERGE && seg_dist(l.b, a, b) <= MERGE;
        if !ridges.iter().any(|&(p, _, a, b)| p == pi && on(a, b))
            || own
                .iter()
                .any(|&(p, c, a, b)| p == pi && c == SHED_TOP && on(a, b))
        {
            continue;
        }
        if recoded.iter().any(|&(p, a, b)| p == pi && on(a, b)) {
            out.push((li, NO_CODE));
        } else {
            recoded.push((pi, l.a, l.b));
            out.push((li, RIDGE));
        }
    }
    out
}

/// Rule 3b of [`line_audit`]: for each visible sloped piece (building,
/// plan, plane) and each wall of another building, the stretches where the
/// piece passes through the wall ([`ACROSS`] to both sides) under that
/// building's roof ([`ABOVE`] inside the wall) and is not covered outside
/// it, at least [`MIN_RESTORED`] long and with no coded line of `lines`
/// (or one found before) along them: lines on the piece's plane, coded by
/// [`abutment_code`] (the face seen outside the wall), with the piece's
/// building.
fn through_walls(
    pieces: &[(usize, &[Point2], Option<RingPlane>)],
    planes: &[SolPlane],
    walls: &[Vec<Point2>],
    lines: &[SolResultLine],
) -> Vec<(usize, SolResultLine)> {
    let mut added: Vec<(usize, SolResultLine)> = Vec::new();
    for &(pi, plan, plane) in pieces {
        let Some(plane) = plane else {
            continue;
        };
        if plan.len() < 3 {
            continue;
        }
        for (j, w) in walls.iter().enumerate() {
            if j == pi || w.len() < 3 {
                continue;
            }
            let ccw = signed_area(w) > 0.0;
            let m = w.len();
            for i in 0..m {
                let (a, b) = (w[i], w[(i + 1) % m]);
                let len = a.distance(b);
                if len < MIN_RESTORED {
                    continue;
                }
                let u = Point2::new((b.x - a.x) / len, (b.y - a.y) / len);
                // Outward across the wall.
                let o = if ccw {
                    Point2::new(u.y, -u.x)
                } else {
                    Point2::new(-u.y, u.x)
                };
                let off = |p: Point2, s: f64| Point2::new(p.x + o.x * s, p.y + o.y * s);
                let spans = overlap(
                    &crate::openings::inside_spans(plan, off(a, -ACROSS), off(b, -ACROSS)),
                    &crate::openings::inside_spans(plan, off(a, ACROSS), off(b, ACROSS)),
                );
                for (t0, t1) in spans {
                    let span = (t1 - t0) * len;
                    if span < MIN_RESTORED {
                        continue;
                    }
                    let steps = (span / STEP).ceil() as usize;
                    crate::work::tick(steps * planes.len());
                    let at = |k: usize| {
                        let t = t0 + (t1 - t0) * k as f64 / steps as f64;
                        Point2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
                    };
                    let found = runs(steps, |k| {
                        let p = at(k);
                        let (inner, outer) = (off(p, -ACROSS), off(p, ACROSS));
                        planes.iter().any(|g| {
                            g.part == j && g.near(inner) && g.z(inner) > plane.z(inner) + ABOVE
                        }) && !planes.iter().any(|g| {
                            g.part != pi
                                && g.near(outer)
                                && g.z(outer) > plane.z(outer) + AUDIT_BELOW
                                && walls.get(g.part).is_some_and(|gw| inside(gw, outer))
                        })
                    });
                    for (k0, k1) in runs_long(&found, steps, span) {
                        let (p0, p1) = (at(k0), at(k1));
                        let la = [p0.x, p0.y, plane.z(p0)];
                        let lb = [p1.x, p1.y, plane.z(p1)];
                        let new = SolResultLine {
                            a: la,
                            b: lb,
                            code: abutment_code(la, lb, falls_away(&plane, la, lb, o)),
                            negative: false,
                        };
                        let there = lines
                            .iter()
                            .filter(|l| l.code != NO_CODE && !l.negative)
                            .chain(added.iter().map(|x| &x.1))
                            .any(|l| along(&new, l.a, l.b, NEAR));
                        if there {
                            continue;
                        }
                        added.push((pi, new));
                    }
                }
            }
        }
    }
    added
}

/// The runs of `found` (steps of a span `span` long walked in `steps`)
/// that are at least [`MIN_RESTORED`] long.
fn runs_long(found: &[(usize, usize)], steps: usize, span: f64) -> Vec<(usize, usize)> {
    found
        .iter()
        .copied()
        .filter(|&(k0, k1)| (k1 - k0) as f64 / steps.max(1) as f64 * span >= MIN_RESTORED)
        .collect()
}

/// Both repairs on the join's result `res`; what they changed, per part.
pub(crate) fn repair(
    project: &Project,
    map: &Rd2Map,
    core: Option<(&Rd2, &CoreSol)>,
    res: &mut SolResult,
) -> Vec<Repair> {
    let parts = project.parts.len();
    let (areas, (codes, recoded)) = match core {
        Some((rd2, sol)) => (
            if AUDIT_OFF.with(std::cell::Cell::get) {
                vec![0.0; parts]
            } else {
                audit(project, map, rd2, sol, res)
            },
            line_audit(project, map, rd2, sol, res),
        ),
        None => (
            vec![0.0; parts],
            (vec![Vec::new(); parts], vec![Vec::new(); parts]),
        ),
    };
    areas
        .into_iter()
        .zip(codes)
        .zip(recoded)
        .map(|((area, codes), recoded)| Repair {
            area,
            codes,
            recoded,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Code review of round 4 (ARCH-401): every step of the union is
    /// counted by what it is given, not the inputs once for all: thirty
    /// small squares cost at least 30 overlay calls (16 800 steps), where
    /// counting once costs 2 000.
    #[test]
    fn every_step_of_a_union_is_counted() {
        let squares: Vec<MultiPolygon<f64>> = (0..30)
            .map(|i| {
                let x = i as f64 * 0.1;
                MultiPolygon::new(vec![to_geo(&[
                    Point2::new(x, 0.0),
                    Point2::new(x + 1.0, 0.0),
                    Point2::new(x + 1.0, 1.0),
                    Point2::new(x, 1.0),
                ])])
            })
            .collect();
        let (r, _, spent) = crate::work::bounded_both(u64::MAX, 1_000_000, || {
            union_counted(squares.clone()).unsigned_area()
        });
        let a = r.unwrap();
        assert!((a - 3.9).abs() < 1e-6, "{a}");
        assert!(spent >= 30 * 560, "{spent}");
        let (r, _, _) =
            crate::work::bounded_both(u64::MAX, 10_000, || union_counted(squares.clone()));
        assert!(r.is_err(), "the union stops on the checks' allowance");
    }

    /// Plan addendum r2g, step 9: the own measure of the house of
    /// `near_plane.tectora` with the annex 3 cm lower (each roof whole):
    /// its roof less what covers it, 54.827 m² as the grid measures it.
    #[test]
    fn the_own_measure_of_a_house_is_its_roof_less_what_covers_it() {
        let text = include_str!("../../../../tests/fixtures/audit_r2/near_plane.tectora");
        let mut p: Project = serde_json::from_str(text).unwrap();
        for e in &mut p.parts[1].edges {
            e.eave_height -= 0.030;
        }
        let (geos, own) = own_survey(|| crate::calc::generate_valid(&p));
        let d = own.last().expect("an audit ran")[0];
        let area: f64 = geos[0].faces.iter().map(|f| f.area).sum();
        assert!((area - d - 54.827).abs() < 0.01, "own {:.3}", area - d);
    }

    /// Plan addendum r2g, step 10 (MATH-001): a walked ring that comes back
    /// to a corner is measured as the sum of its simple loops: the pinched
    /// face of turned_1_145 is 33.985 + 0.340 m² in plan, not their
    /// difference 33.645; a spur adds nothing and a loop inside another is
    /// a hole.
    #[test]
    fn a_ring_that_comes_back_to_a_corner_is_measured_by_its_loops() {
        let ring = |pts: &[(f64, f64)]| -> Vec<[f64; 3]> {
            pts.iter().map(|&(x, y)| [x, y, 0.0]).collect()
        };
        let pinched = ring(&[
            (3.12, 1.17),
            (4.09, -0.50),
            (-0.51, -0.50),
            (-0.51, 4.66),
            (7.96, 4.66),
            (7.96, 0.13),
            (6.88, -0.50),
            (7.96, -0.50),
            (7.96, 0.13),
            (7.36, 2.31),
        ]);
        assert!(
            (sloped_area(&pinched, 0.0) - 34.3255).abs() < 0.01,
            "{}",
            sloped_area(&pinched, 0.0)
        );
        let spur = ring(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 2.0),
            (6.0, 2.0),
            (4.0, 2.0),
            (4.0, 4.0),
            (0.0, 4.0),
        ]);
        assert!((sloped_area(&spur, 0.0) - 16.0).abs() < 1e-9);
        let hole = ring(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
            (2.0, 2.0),
            (2.0, 8.0),
            (8.0, 8.0),
            (8.0, 2.0),
            (2.0, 2.0),
        ]);
        assert!(
            (sloped_area(&hole, 0.0) - 64.0).abs() < 1e-9,
            "{}",
            sloped_area(&hole, 0.0)
        );
    }

    /// Step 10 on the product path: in each of the 8 poses of turned_1_145
    /// the house lies within the audit's tolerance of its own measure and
    /// is 101.72 ± 0.1 m² (four poses were 0.9 m² short, their pinched face
    /// measured as booked). In each pose of turned_1_145 and btf_47 a face
    /// booked more than the tolerance off its walked loops is corrected
    /// (the building carries `join_corrected`).
    #[test]
    fn every_pose_of_a_pinched_face_is_measured_whole() {
        let mut bad = Vec::new();
        for name in ["turned_1_145", "btf_47"] {
            let path = format!(
                "{}/../../tests/fixtures/audit_r2/{name}.tectora",
                env!("CARGO_MANIFEST_DIR")
            );
            let p: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            for k in 0..8 {
                let (q, _) = crate::calc::poses::posed(&p, k, &[]);
                let ((g, own), rows) =
                    audit_survey(|| own_survey(|| crate::calc::generate_valid(&q)));
                for r in rows
                    .iter()
                    .filter(|r| (r.booked - r.expected()).abs() > AUDIT_TOL)
                {
                    let corrected = g.get(r.part).is_some_and(|g| {
                        g.warnings
                            .iter()
                            .any(|w| w.kind == WarningKind::JoinCorrected)
                    });
                    if !corrected {
                        bad.push(format!(
                            "{name} pose {k}: building {} wall {} off and not corrected",
                            r.part, r.wall
                        ));
                    }
                }
                if name == "turned_1_145" {
                    let d = own.last().map_or(f64::NAN, |d| d[0]);
                    let a: f64 = g[0].faces.iter().map(|f| f.area).sum();
                    if d.is_nan() || d.abs() > AUDIT_TOL || (a - 101.72).abs() > 0.1 {
                        bad.push(format!(
                            "{name} pose {k}: house {a:.3}, {d:.3} off its own measure"
                        ));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Review of b19e171 (code to-check): a panic inside `without_audit`
    /// or a survey leaves the audit on and no survey collecting.
    #[test]
    fn a_panic_inside_leaves_the_audit_on_and_no_survey_running() {
        let quiet = |f: Box<dyn FnOnce() + std::panic::UnwindSafe>| {
            assert!(std::panic::catch_unwind(f).is_err());
        };
        quiet(Box::new(|| without_audit(|| panic!("in a pose"))));
        assert!(!AUDIT_OFF.with(std::cell::Cell::get));
        quiet(Box::new(|| {
            audit_survey(|| panic!("in a survey"));
        }));
        assert!(SURVEY.with(|s| s.borrow().is_none()));
        quiet(Box::new(|| {
            line_survey(|| panic!("in a survey"));
        }));
        assert!(LINE_SURVEY.with(|s| s.borrow().is_none()));
        let ((), rows) = audit_survey(|| ());
        assert!(rows.is_empty());
    }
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
            added: Vec::new(),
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

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point2> {
        vec![
            Point2::new(x0, y0),
            Point2::new(x1, y0),
            Point2::new(x1, y1),
            Point2::new(x0, y1),
        ]
    }

    /// The face of building `part` over `plan` in the plane z = c + a x + b y.
    fn sol_plane(part: usize, plan: Vec<Point2>, a: f64, b: f64, c: f64) -> SolPlane {
        // z = (d - pa x - pb y) / pc with pc = 1.
        SolPlane {
            part,
            plan,
            plane: [-a as f32, -b as f32, 1.0, c as f32],
        }
    }

    fn uncoded(a: [f64; 3], b: [f64; 3]) -> SolResultLine {
        SolResultLine {
            a,
            b,
            code: NO_CODE,
            negative: false,
        }
    }

    /// Building 0's piece over (0..4, 0..3) in the plane z = 5 + a x + b y.
    struct Case {
        ring: Vec<[f64; 3]>,
        plan: Vec<Point2>,
    }

    impl Case {
        fn new(a: f64, b: f64) -> Case {
            let plan = rect(0.0, 0.0, 4.0, 3.0);
            let ring = plan
                .iter()
                .map(|p| [p.x, p.y, 5.0 + a * p.x + b * p.y])
                .collect();
            Case { ring, plan }
        }

        fn piece(&self) -> Piece<'_> {
            Piece {
                ring: &self.ring,
                plan: &self.plan,
                plane: RingPlane::of(&self.ring),
            }
        }
    }

    const EAVE: ([f64; 3], [f64; 3]) = ([0.0, 0.0, 5.0], [4.0, 0.0, 5.0]);

    fn shed_top(a: [f64; 3], b: [f64; 3]) -> SolResultLine {
        SolResultLine {
            a,
            b,
            code: SHED_TOP,
            negative: false,
        }
    }

    /// Building 1's own ridge from (9.7, 4.89, 5.45) to (18.1, 4.89, 5.45).
    const OWN_RIDGE: OwnLine = (1, RIDGE, [9.7, 4.89, 5.45], [18.1, 4.89, 5.45]);

    #[test]
    fn a_ridge_booked_as_two_shed_tops_is_one_ridge() {
        // The two faces' top edges, 3.5 cm apart at one end: the longer one
        // is the ridge, the other loses its code.
        let lines = [
            shed_top([18.0, 4.89, 5.45], [10.3, 4.855, 5.42]),
            shed_top([9.8, 4.89, 5.45], [18.0, 4.89, 5.45]),
        ];
        let got = ridges_booked_as_shed_top(&lines, |_| Some(1), &[OWN_RIDGE], &[]);
        assert_eq!(got, [(1, RIDGE), (0, NO_CODE)]);
    }

    #[test]
    fn a_shed_roofs_top_edge_stays_a_shed_top() {
        // No own ridge there, or the building's own roof has a shed top on
        // it, or the line belongs to another building.
        let lines = [shed_top([10.0, 4.89, 5.45], [18.0, 4.89, 5.45])];
        let none = ridges_booked_as_shed_top(&lines, |_| Some(1), &[], &[]);
        assert!(none.is_empty());
        let own_top = (1, SHED_TOP, [10.0, 4.89, 5.45], [18.0, 4.89, 5.45]);
        let shed = ridges_booked_as_shed_top(&lines, |_| Some(1), &[OWN_RIDGE], &[own_top]);
        assert!(shed.is_empty());
        let other = ridges_booked_as_shed_top(&lines, |_| Some(0), &[OWN_RIDGE], &[]);
        assert!(other.is_empty());
    }

    #[test]
    fn a_stub_and_a_line_off_the_ridge_stay_shed_tops() {
        // 0.4 m is the join's choice; 8 cm beside the ridge is not on it.
        let lines = [
            shed_top([12.0, 4.89, 5.45], [12.4, 4.89, 5.45]),
            shed_top([10.0, 4.97, 5.45], [18.0, 4.97, 5.45]),
        ];
        let got = ridges_booked_as_shed_top(&lines, |_| Some(1), &[OWN_RIDGE], &[]);
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn an_overhang_above_a_verge_outside_its_walls_does_not_cover_it() {
        let c = Case::new(0.0, -1.0);
        let l = uncoded(EAVE.0, EAVE.1);
        let far = vec![rect(-1.0, 1.0, 5.0, 3.0), rect(-1.0, -6.0, 5.0, -1.0)];
        // A roof 0.3 m above the line, outside its building's walls.
        let over = [sol_plane(1, rect(-1.0, -1.0, 5.0, 1.0), 0.0, 0.0, 5.3)];
        assert_eq!(
            decide(&l, 0, Some(7), c.piece(), &over, &far, &[]),
            Some(("2", 7))
        );
        // The same roof with the line inside its building's walls covers it.
        let around = vec![rect(-1.0, 1.0, 5.0, 3.0), rect(-1.0, -1.0, 5.0, 1.0)];
        assert_eq!(decide(&l, 0, Some(7), c.piece(), &over, &around, &[]), None);
        // A roof lying on the line covers it wherever its walls are.
        let on = [sol_plane(1, rect(-1.0, -1.0, 5.0, 1.0), 0.0, 0.0, 5.02)];
        assert_eq!(decide(&l, 0, Some(7), c.piece(), &on, &far, &[]), None);
    }

    #[test]
    fn an_own_eave_that_is_not_free_is_left_to_the_join() {
        // Another roof's valley plane runs along the eave and its wall
        // under it: rules 3a and 4 do not take an edge of the own roof.
        let c = Case::new(0.0, -1.0);
        let l = uncoded(EAVE.0, EAVE.1);
        let walls = vec![rect(-1.0, 1.0, 5.0, 3.0), rect(-1.0, -3.0, 5.0, 0.0)];
        let planes = [sol_plane(1, rect(-1.0, -3.0, 5.0, 0.0), 0.0, 1.0, 5.0)];
        assert_eq!(
            decide(&l, 0, Some(1), c.piece(), &planes, &walls, &[]),
            None
        );
    }

    #[test]
    fn the_abutment_table_has_three_rows() {
        let level = ([0.0, 0.0, 5.0], [4.0, 0.0, 5.0]);
        assert_eq!(abutment_code([0.0, 0.0, 5.0], [0.0, 4.0, 6.0], true), 11);
        assert_eq!(abutment_code([0.0, 0.0, 5.0], [0.0, 4.0, 6.0], false), 11);
        assert_eq!(abutment_code(level.0, level.1, true), 9);
        assert_eq!(abutment_code(level.0, level.1, false), 10);
        // Read off the face: falling away towards +y is WV, rising WH.
        let up = Point2::new(0.0, 1.0);
        let falls = RingPlane::of(&Case::new(0.0, -1.0).ring).unwrap();
        let rises = RingPlane::of(&Case::new(0.0, 1.0).ring).unwrap();
        assert!(falls_away(&falls, level.0, level.1, up));
        assert!(!falls_away(&rises, level.0, level.1, up));
    }

    #[test]
    fn an_uncoded_edge_on_a_neighbours_wall_under_its_roof_is_an_abutment() {
        let l = uncoded(EAVE.0, EAVE.1);
        let walls = vec![rect(0.0, 0.0, 4.0, 3.0), rect(-1.0, -3.0, 5.0, 0.0)];
        let roof = [sol_plane(1, rect(-1.0, -3.0, 5.0, 0.0), 0.0, 0.0, 8.0)];
        let falls = Case::new(0.0, -1.0);
        assert_eq!(
            decide(&l, 0, None, falls.piece(), &roof, &walls, &[]),
            Some(("3a", 9))
        );
        let rises = Case::new(0.0, 1.0);
        assert_eq!(
            decide(&l, 0, None, rises.piece(), &roof, &walls, &[]),
            Some(("3a", 10))
        );
        // Coded once: a second line along it is left.
        assert_eq!(
            decide(&l, 0, None, falls.piece(), &roof, &walls, &[EAVE]),
            None
        );
        // A stub of 0.4 m is the join's choice.
        let stub = uncoded([0.0, 0.0, 5.0], [0.4, 0.0, 5.0]);
        assert_eq!(
            decide(&stub, 0, None, falls.piece(), &roof, &walls, &[]),
            None
        );
    }

    #[test]
    fn an_uncoded_edge_in_a_neighbours_face_is_a_valley_or_a_gorge() {
        let walls = vec![rect(0.0, 0.0, 4.0, 3.0), rect(-1.0, -9.0, 5.0, -6.0)];
        // Level: a gorge.
        let l = uncoded(EAVE.0, EAVE.1);
        let c = Case::new(0.0, -1.0);
        let other = [sol_plane(1, rect(-1.0, -3.0, 5.0, 0.0), 0.0, 1.0, 5.0)];
        assert_eq!(
            decide(&l, 0, None, c.piece(), &other, &walls, &[]),
            Some(("4", 15))
        );
        // Sloping: a valley.
        let l = uncoded([0.0, 0.0, 5.0], [4.0, 0.0, 7.0]);
        let c = Case::new(0.5, -1.0);
        let other = [sol_plane(1, rect(-1.0, -3.0, 5.0, 0.0), 0.5, 1.0, 5.0)];
        assert_eq!(
            decide(&l, 0, None, c.piece(), &other, &walls, &[]),
            Some(("4", 4))
        );
        // The piece goes on in one plane in the other face: no line.
        let same = [sol_plane(1, rect(-1.0, -3.0, 5.0, 3.0), 0.5, -1.0, 5.0)];
        assert_eq!(decide(&l, 0, None, c.piece(), &same, &walls, &[]), None);
    }

    #[test]
    fn a_face_through_a_neighbours_wall_under_its_roof_gets_its_abutments() {
        // Building 0's face over (0..10, 0..4), z = 5 - 0.5 y; building 1
        // over (4..6, -2..2) with its roof at 9 m.
        let plan = rect(0.0, 0.0, 10.0, 4.0);
        let ring: Vec<[f64; 3]> = plan.iter().map(|p| [p.x, p.y, 5.0 - 0.5 * p.y]).collect();
        let plane = RingPlane::of(&ring);
        let walls = vec![plan.clone(), rect(4.0, -2.0, 6.0, 2.0)];
        let roof = [sol_plane(1, rect(4.0, -2.0, 6.0, 2.0), 0.0, 0.0, 9.0)];
        let pieces = [(0, plan.as_slice(), plane)];
        let added = through_walls(&pieces, &roof, &walls, &[]);
        let front: Vec<&SolResultLine> =
            added.iter().map(|x| &x.1).filter(|l| l.code == 9).collect();
        let sides = added.iter().filter(|x| x.1.code == 11).count();
        assert!(added.iter().all(|x| x.0 == 0), "{added:?}");
        // The level wall at y = 2, the face falling away outside it: WV.
        assert_eq!(front.len(), 1, "{added:?}");
        assert!(
            (front[0].a[1] - 2.0).abs() < 1e-9 && (dist(front[0].a, front[0].b) - 2.0).abs() < 0.07
        );
        // The two walls across the slope: WS.
        assert_eq!(sides, 2, "{added:?}");
        // Nothing where a coded line already lies along it.
        let coded = [SolResultLine {
            a: [4.0, 2.0, 4.0],
            b: [6.0, 2.0, 4.0],
            code: 9,
            negative: false,
        }];
        let added = through_walls(&pieces, &roof, &walls, &coded);
        assert!(added.iter().all(|x| x.1.code != 9), "{added:?}");
    }
}
