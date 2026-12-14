//! The eight axis poses a joined group is calculated in (audit 2026-12-13
//! round 2 D2, HUNT-102, HUNT-103, MATH-103).
//!
//! The join of several buildings decides on knife edges, so one job gave
//! other figures turned or mirrored. A group of joined buildings is
//! calculated in its eight poses (exact quarter turns, mirrored or not,
//! each moved so its lowest wall corner is the origin), every result is
//! mapped back, audited and ranked, and the results are sorted into
//! classes of the same figures. The job keeps pose 0's result (the group
//! as drawn, moved to the origin: what the reference gives) when it is in
//! the winning class, else the best-ranked pose's.
//!
//! Rank, lower first (`PoseResult::rank`): (1) buildings with an error;
//! (2) buildings with an area below 0, `cut_exceeds_face` or
//! `no_roof_area`; (3) how far the buildings' final areas lie from their
//! own roofs less what covers them, above the least of the poses in steps
//! of 0.15 m² (addendum r2g: the kept pose is the one the buildings' own
//! roofs confirm); (4) the m² the area audit changed (to 0.1 m²), then the
//! lines it restored or added; (5) `uncovered_plan` and `doubled_line`;
//! (6) buildings with `not_calculated_by_core` (of results otherwise
//! alike, the core's own roof before a departure; addendum r2e); (7) the
//! shape key. Classes: every building's area and line totals per code
//! within 0.05, the same warning kinds and errors.
//!
//! Limits: a group with recorded walls, of more than [`MAX_POSE_WALLS`]
//! walls, or with buildings covered by or inside another in pose 0 is
//! calculated in pose 0 only. The poses share the job's work bound: a job
//! gets the same figures or is too complex, never figures that depend on
//! the work left.

use crate::check::{RoofWarning, WarningKind};
use crate::geom::Point2;
use crate::model::{EdgeDef, Project};
use crate::result::{RoofGeometry, VergeSide};

thread_local! {
    /// Calculations of a joined group in a pose, for [`pose_runs`].
    static POSE_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times a group of two or more joined buildings was calculated
/// in a pose on this thread (tests: one per pose).
#[doc(hidden)]
pub fn pose_runs() -> u64 {
    POSE_RUNS.with(std::cell::Cell::get)
}

/// The most walls of a group calculated in all eight poses; a larger
/// group is calculated in pose 0 only.
pub(crate) const MAX_POSE_WALLS: usize = 120;

/// Figures closer than this are one class, m² and m.
const SAME: f64 = 0.05;

/// Pose `k` of 0..8 of a group: `k % 4` exact quarter turns
/// counter-clockwise ((x, y) -> (-y, x)), mirrored in x first for
/// `k >= 4`, then moved by `d` so the lowest wall corner is the origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PoseMap {
    pub k: usize,
    d: (f64, f64),
}

fn turn(p: Point2, q: usize) -> Point2 {
    let mut v = p;
    for _ in 0..q % 4 {
        v = Point2::new(-v.y + 0.0, v.x + 0.0);
    }
    v
}

fn turn_back(p: Point2, q: usize) -> Point2 {
    let mut v = p;
    for _ in 0..q % 4 {
        v = Point2::new(v.y + 0.0, -v.x + 0.0);
    }
    v
}

impl PoseMap {
    /// Whether the pose mirrors (reverses every wall order).
    pub fn flips(&self) -> bool {
        self.k >= 4
    }

    /// The plan map of the pose without its move.
    fn turned(&self, p: Point2) -> Point2 {
        let p = if self.flips() {
            Point2::new(-p.x + 0.0, p.y)
        } else {
            p
        };
        turn(p, self.k)
    }

    /// The plan point of the job a point of the pose stands for.
    fn back_point(&self, p: Point2) -> Point2 {
        let p = turn_back(Point2::new(p.x - self.d.0, p.y - self.d.1), self.k);
        if self.flips() {
            Point2::new(-p.x + 0.0, p.y)
        } else {
            p
        }
    }

    /// An angle of the job turned as the pose turns (radians).
    fn angle(&self, a: f64) -> f64 {
        let a = if self.flips() {
            std::f64::consts::PI - a
        } else {
            a
        };
        a + (self.k % 4) as f64 * std::f64::consts::FRAC_PI_2
    }

    /// A roof calculated in the pose, as building with `walls` walls of
    /// the job: every point mapped back; in a mirrored pose the outlines
    /// turned to run counter-clockwise again, the wall numbers of the
    /// reversed wall order turned back and the left and right verges
    /// swapped.
    pub fn back(&self, geo: &mut RoofGeometry, walls: usize) {
        let back3 = |q: &mut [f64; 3]| {
            let p = self.back_point(Point2::new(q[0], q[1]));
            q[0] = p.x;
            q[1] = p.y;
        };
        for q in geo.faces.iter_mut().flat_map(|f| f.polygon.iter_mut()) {
            back3(q);
        }
        for l in geo.lines.iter_mut() {
            back3(&mut l.a);
            back3(&mut l.b);
        }
        for q in geo.gables.iter_mut().flatten() {
            back3(q);
        }
        for q in geo
            .clad_faces
            .iter_mut()
            .flat_map(|c| c.pieces.iter_mut().flatten())
        {
            back3(q);
        }
        for p in geo
            .footprints
            .iter_mut()
            .chain(geo.cut_plans.iter_mut())
            .flatten()
        {
            *p = self.back_point(*p);
        }
        for (a, b) in geo.minus_at.iter_mut().flatten() {
            back3(a);
            back3(b);
        }
        if !self.flips() {
            return;
        }
        for f in geo.faces.iter_mut() {
            f.polygon.reverse();
        }
        for g in geo.gables.iter_mut() {
            g.reverse();
        }
        for p in geo.clad_faces.iter_mut().flat_map(|c| c.pieces.iter_mut()) {
            p.reverse();
        }
        for p in geo.footprints.iter_mut().chain(geo.cut_plans.iter_mut()) {
            p.reverse();
        }
        for l in geo.lines.iter_mut() {
            l.side = match l.side {
                Some(VergeSide::Left) => Some(VergeSide::Right),
                Some(VergeSide::Right) => Some(VergeSide::Left),
                s => s,
            };
        }
        let swap = |c: &mut String| {
            if c == "OL" {
                *c = "OR".into();
            } else if c == "OR" {
                *c = "OL".into();
            }
        };
        for (c, _) in geo.minus_lines.iter_mut().chain(geo.cut_lines.iter_mut()) {
            swap(c);
        }
        let flip = |e: &mut usize| {
            if *e < walls {
                *e = walls - 1 - *e;
            }
        };
        for f in geo.faces.iter_mut() {
            flip(&mut f.edge);
        }
        for c in geo.clad_faces.iter_mut() {
            flip(&mut c.edge);
        }
        for w in geo.warnings.iter_mut() {
            w.edges.iter_mut().for_each(flip);
            if super::walls_in_order(w.kind) {
                w.edges.sort_unstable();
            }
            if let Some(c) = w.code.as_mut() {
                let mut codes: Vec<String> = c.split(", ").map(str::to_string).collect();
                codes.iter_mut().for_each(swap);
                *c = codes.join(", ");
            }
        }
        if let Some(e) = geo.error.as_mut() {
            e.edges.iter_mut().for_each(flip);
        }
    }
}

/// A wall chain mapped by the pose; in a mirrored pose reversed, so each
/// wall keeps its roof (wall i ran from p_i to p_i+1, it now runs from
/// m(p_i+1) to m(p_i)). A direction marker turns with the map.
fn chain(edges: &[EdgeDef], end: Point2, m: &PoseMap) -> (Vec<EdgeDef>, Point2) {
    let map = |e: &EdgeDef, s: Point2, extra: f64| {
        let mut e = e.clone();
        e.start = m.turned(s);
        e.direction_rad = e
            .direction_rad
            .map(|d| (m.angle(d) + extra).rem_euclid(std::f64::consts::TAU));
        e
    };
    if !m.flips() {
        return (
            edges.iter().map(|e| map(e, e.start, 0.0)).collect(),
            m.turned(end),
        );
    }
    let pts: Vec<Point2> = edges.iter().map(|e| e.start).chain([end]).collect();
    let n = edges.len();
    let out = (0..n)
        .map(|j| {
            let k = n - 1 - j;
            map(&edges[k], pts[k + 1], std::f64::consts::PI)
        })
        .collect();
    (out, m.turned(pts[0]))
}

/// `project` (a group without recorded walls, or any group in pose 0) in
/// pose `k`, and the map back. `alongs` are the plan directions of the
/// windows' widths ([`crate::edit::transform::window_alongs_on`]), which a
/// mirror needs: a window is placed by the corner at the start of its
/// eave.
pub(crate) fn posed(project: &Project, k: usize, alongs: &[Option<Point2>]) -> (Project, PoseMap) {
    let m = PoseMap {
        k: k % 8,
        d: (0.0, 0.0),
    };
    let mut q = project.clone();
    if m.k != 0 {
        debug_assert!(
            project
                .parts
                .iter()
                .flat_map(|p| p.edges.iter())
                .all(|e| e.source.is_none()),
            "a group with recorded walls is calculated in pose 0 only"
        );
        for part in &mut q.parts {
            let first = part
                .edges
                .first()
                .map_or(Point2::new(0.0, 0.0), |e| e.start);
            part.edges = chain(&part.edges, first, &m).0;
        }
        for d in &mut q.dormers {
            let (edges, end) = chain(&d.edges, d.end, &m);
            d.edges = edges;
            d.end = end;
            d.host_wall = d.host_wall.map(|[a, b]| {
                if m.flips() {
                    [m.turned(b), m.turned(a)]
                } else {
                    [m.turned(a), m.turned(b)]
                }
            });
        }
        for c in q.chimneys.iter_mut().chain(q.roof_openings.iter_mut()) {
            c.corners = c.corners.iter().map(|&v| m.turned(v)).collect();
            if m.flips() {
                c.corners.reverse();
            }
        }
        for (i, w) in q.windows.iter_mut().enumerate() {
            // A window on a face is placed by the corner at the start of
            // its eave, which a mirror moves to the other end of its
            // width; a window on no face keeps its corner, so it stays on
            // no face in every pose.
            let corner = match alongs.get(i).copied().flatten() {
                Some(a) if m.flips() => Point2::new(w.x + w.width * a.x, w.y + w.width * a.y),
                _ => Point2::new(w.x, w.y),
            };
            let c = m.turned(corner);
            w.x = c.x;
            w.y = c.y;
        }
        for t in &mut q.towers {
            t.center = m.turned(t.center);
            t.rotation_deg = m
                .angle(t.rotation_deg.to_radians())
                .to_degrees()
                .rem_euclid(360.0);
        }
        for l in &mut q.manual_lines {
            for p in [&mut l.a, &mut l.b] {
                let v = m.turned(Point2::new(p[0], p[1]));
                p[0] = v.x;
                p[1] = v.y;
            }
        }
        for f in &mut q.manual_faces {
            f.points = f.points.iter().map(|&v| m.turned(v)).collect();
            if m.flips() {
                f.points.reverse();
            }
        }
    }
    let d = super::frame::job_origin(&q);
    (super::frame::translated(&q, d.0, d.1), PoseMap { d, ..m })
}

/// The order of poses: the walls and roof definitions of the group in the
/// pose, compared as text. Two orientations of one job have the same
/// eight keys.
fn shape_key(posed: &Project) -> String {
    serde_json::to_string(&posed.parts).unwrap_or_default()
}

/// What one pose gave, mapped back to the job.
pub(crate) struct PoseResult {
    pub map: PoseMap,
    pub geos: Vec<RoofGeometry>,
    /// The checks' warnings per building (`check::check_cut`).
    pub warnings: Vec<Vec<RoofWarning>>,
    key: String,
    /// Per building, how far its final area lies from its own measure
    /// (`engine::own_survey`); `None` where none was taken or the building
    /// has an error: it takes no part in the rank's miss.
    pub own: Vec<Option<f64>>,
    /// The sum over buildings of how far `own` lies from the reference
    /// ([`choose`]), m².
    miss: f64,
}

impl PoseResult {
    pub fn new(
        map: PoseMap,
        posed: &Project,
        geos: Vec<RoofGeometry>,
        warnings: Vec<Vec<RoofWarning>>,
    ) -> Self {
        PoseResult {
            map,
            geos,
            warnings,
            key: shape_key(posed),
            own: Vec::new(),
            miss: 0.0,
        }
    }

    fn all_warnings(&self, i: usize) -> impl Iterator<Item = &RoofWarning> {
        self.geos
            .get(i)
            .into_iter()
            .flat_map(|g| g.warnings.iter())
            .chain(self.warnings.get(i).into_iter().flatten())
    }

    /// Lower is better: buildings with an error; buildings with an area
    /// below 0, `cut_exceeds_face` or `no_roof_area`; the own-measure miss
    /// above the least of the poses, in steps of [`OWN_STEP`]; the m² the audit
    /// changed (0.1 m²), then the lines it restored; `uncovered_plan`
    /// and `doubled_line`; buildings the core did not calculate
    /// (`not_calculated_by_core`: of results otherwise alike, the core's
    /// own is preferred to a departure); the shape key.
    fn rank(&self, least: f64) -> (usize, usize, i64, i64, usize, usize, usize, &str) {
        let mut errors = 0;
        let mut bad = 0;
        let mut fallback = 0;
        let mut changed = 0.0;
        let mut restored = 0;
        let mut odd = 0;
        for (i, g) in self.geos.iter().enumerate() {
            errors += usize::from(g.error.is_some());
            let kinds: Vec<&RoofWarning> = self.all_warnings(i).collect();
            bad += usize::from(
                area(g) < 0.0
                    || kinds.iter().any(|w| {
                        matches!(
                            w.kind,
                            WarningKind::CutExceedsFace | WarningKind::NoRoofArea
                        )
                    }),
            );
            fallback += usize::from(
                kinds
                    .iter()
                    .any(|w| w.kind == WarningKind::NotCalculatedByCore),
            );
            for w in &kinds {
                match w.kind {
                    WarningKind::JoinCorrected => {
                        changed += w.value.abs();
                        restored += [&w.code, &w.recoded]
                            .iter()
                            .map(|c| c.as_ref().map_or(0, |c| c.split(", ").count()))
                            .sum::<usize>();
                    }
                    WarningKind::UncoveredPlan | WarningKind::DoubledLine => odd += 1,
                    _ => {}
                }
            }
        }
        (
            errors,
            bad,
            ((self.miss - least) / OWN_STEP).floor() as i64,
            (changed * 10.0).round() as i64,
            restored,
            odd,
            fallback,
            self.key.as_str(),
        )
    }

    /// Area, line totals by code, warning kinds and error kind of building `i`.
    #[allow(clippy::type_complexity)]
    fn figures(
        &self,
        i: usize,
    ) -> (
        f64,
        std::collections::BTreeMap<String, f64>,
        Vec<WarningKind>,
        Option<crate::result::CalcErrorKind>,
    ) {
        let g = &self.geos[i];
        let mut lines = std::collections::BTreeMap::new();
        for l in &g.lines {
            *lines.entry(l.dacad_code().to_string()).or_insert(0.0) += l.length();
        }
        for (code, len) in &g.minus_lines {
            *lines.entry(code.clone()).or_insert(0.0) -= len;
        }
        let mut kinds: Vec<WarningKind> = self
            .all_warnings(i)
            .map(|w| w.kind)
            .filter(|k| *k != WarningKind::FarFromOrigin)
            .collect();
        kinds.sort_by_key(|k| format!("{k:?}"));
        kinds.dedup();
        (area(g), lines, kinds, g.error.as_ref().map(|e| e.kind))
    }

    /// Whether `self` and `other` are the same result: every building's
    /// area within [`SAME`], every line total per code within [`SAME`],
    /// the same warning kinds and errors.
    fn same(&self, other: &PoseResult) -> bool {
        self.geos.len() == other.geos.len()
            && (0..self.geos.len()).all(|i| {
                let (a, la, ka, ea) = self.figures(i);
                let (b, lb, kb, eb) = other.figures(i);
                (a - b).abs() <= SAME
                    && ka == kb
                    && ea == eb
                    && la.keys().chain(lb.keys()).all(|c| {
                        (la.get(c).unwrap_or(&0.0) - lb.get(c).unwrap_or(&0.0)).abs() <= SAME
                    })
            })
    }
}

fn area(g: &RoofGeometry) -> f64 {
    g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area
}

/// The pose result the job keeps: pose 0's (the first of `results`) when
/// it is the same result as the best-ranked one, else the best-ranked.
pub(crate) fn choose(mut results: Vec<PoseResult>) -> PoseResult {
    misses(&mut results);
    let least = results.iter().map(|r| r.miss).fold(f64::INFINITY, f64::min);
    let least = if least.is_finite() { least } else { 0.0 };
    let best = (0..results.len())
        .min_by(|&a, &b| results[a].rank(least).cmp(&results[b].rank(least)))
        .unwrap_or(0);
    if best == 0 || results[0].same(&results[best]) {
        results.swap_remove(0)
    } else {
        results.swap_remove(best)
    }
}

/// A building whose final area some pose gets within this of its own
/// measure is trusted: its reference is 0, m² (addendum r2g).
const OWN_CONFIRMED: f64 = 0.1;
/// The step of the rank's own-measure miss, m²: poses within it of the
/// least miss rank alike (0.10 would move a committed job whose pose 0
/// is 0.12 over on one building; addendum r2g).
const OWN_STEP: f64 = 0.15;

/// Sets each result's own-measure miss (addendum r2g, MATH-002): with at
/// least three results, per building the reference is 0 when some pose
/// lies within [`OWN_CONFIRMED`] of its own measure, else the middle value
/// of the poses (the measure does not know dormers or a building inside
/// another); a pose's miss is the sum over buildings of how far it lies
/// from the reference.
fn misses(results: &mut [PoseResult]) {
    for r in results.iter_mut() {
        r.miss = 0.0;
    }
    if results.len() < 3 {
        return;
    }
    let n = results.iter().map(|r| r.own.len()).max().unwrap_or(0);
    for i in 0..n {
        let mut ds: Vec<f64> = results
            .iter()
            .filter_map(|r| r.own.get(i).copied().flatten())
            .filter(|d| d.is_finite())
            .collect();
        if ds.is_empty() {
            continue;
        }
        ds.sort_by(f64::total_cmp);
        let reference = if ds.iter().any(|d| d.abs() <= OWN_CONFIRMED) {
            0.0
        } else {
            (ds[(ds.len() - 1) / 2] + ds[ds.len() / 2]) / 2.0
        };
        for r in results.iter_mut() {
            if let Some(d) = r.own.get(i).copied().flatten().filter(|d| d.is_finite()) {
                r.miss += (d - reference).abs();
            }
        }
    }
}

/// Counts one calculation of a joined group in a pose.
pub(crate) fn count_run() {
    POSE_RUNS.with(|n| n.set(n.get() + 1));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A result of `area` m² on one building whose final area lies `d`
    /// from its own measure.
    fn result(k: usize, area: f64, d: f64) -> PoseResult {
        let g = RoofGeometry {
            faces: vec![crate::result::RoofFace {
                edge: 0,
                pitch_deg: 40.0,
                polygon: Vec::new(),
                area,
                deducted: 0.0,
                material: crate::model::DEFAULT_MATERIAL,
            }],
            ..RoofGeometry::default()
        };
        let mut r = PoseResult::new(
            PoseMap { k, d: (0.0, 0.0) },
            &job(),
            vec![g],
            vec![Vec::new()],
        );
        r.own = vec![Some(d)];
        r
    }

    /// Plan addendum r2g, step 9: a pose its building's own roof confirms
    /// wins against a majority that lost a piece.
    #[test]
    fn a_pose_the_own_roof_confirms_wins_against_a_majority() {
        let mut rs: Vec<PoseResult> = (0..6).map(|k| result(k, 99.1, -0.9)).collect();
        rs.push(result(6, 100.0, 0.0));
        rs.push(result(7, 99.1, -0.9));
        assert_eq!(choose(rs).map.k, 6);
    }

    /// With no pose within 0.1 m² of the own measure (a dormer the measure
    /// does not know), the middle value is the reference.
    #[test]
    fn without_a_confirmed_pose_the_middle_value_decides() {
        let mut rs = vec![result(0, 105.0, 5.0)];
        rs.extend((1..7).map(|k| result(k, 105.07, 5.07)));
        rs.push(result(7, 105.9, 5.9));
        let kept = choose(rs);
        assert!(kept.map.k != 7, "kept pose {}", kept.map.k);
    }

    /// Pose 0 within 0.15 m² of the least miss ranks with the best and is
    /// kept when its figures are the same class.
    #[test]
    fn pose_zero_within_a_step_of_the_least_miss_stays() {
        let mut rs = vec![result(0, 100.0, -0.12)];
        rs.extend((1..8).map(|k| result(k, 100.03, 0.0)));
        assert_eq!(choose(rs).map.k, 0);
    }

    /// Review of b19e171 (code to-check), addendum r2g step 11.3: a dormer
    /// whose cheeks differ (eave height and material) gives the same
    /// dormer faces in every pose: its chain is reversed in a mirrored
    /// pose, and nothing may read its edges by index there.
    #[test]
    fn a_lopsided_dormer_is_the_same_in_every_pose() {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let text = include_str!("../../../../tests/fixtures/audit_r2/h101/pair_only.tectora");
        let mut p: Project = serde_json::from_str(text).unwrap();
        let d = default_params(
            DormerKind::Gable,
            Point2::new(5.0, 7.0),
            std::f64::consts::PI,
            5.6,
        );
        let mut dormer = build_dormer(&d);
        dormer.edges[0].eave_height += 0.2;
        dormer.edges[0].material = 2;
        dormer.edges[2].material = 3;
        p.dormers.push(dormer);
        // The dormer's faces (no wall of the building) by material, and the
        // building's warning kinds.
        let figures = |k: usize| {
            let (q, map) = posed(&p, k, &[]);
            let mut g = crate::calc::generate_valid(&q);
            for (i, x) in g.iter_mut().enumerate() {
                map.back(x, p.parts[i].edges.len());
            }
            let mut by: std::collections::BTreeMap<u8, f64> = Default::default();
            for f in g[0]
                .faces
                .iter()
                .filter(|f| f.edge >= p.parts[0].edges.len())
            {
                *by.entry(f.material).or_default() += f.area;
            }
            let mut kinds: Vec<String> = g[0]
                .warnings
                .iter()
                .map(|w| format!("{:?}", w.kind))
                .collect();
            kinds.sort();
            (by, kinds)
        };
        let (want, kinds) = figures(0);
        assert!(
            want.len() >= 2,
            "the dormer's two cheeks: {want:?} {kinds:?}"
        );
        for k in 1..8 {
            let (got, got_kinds) = figures(k);
            let same = got.len() == want.len()
                && got
                    .iter()
                    .zip(&want)
                    .all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.01);
            assert!(
                same && got_kinds == kinds,
                "pose {k}: {got:?} {got_kinds:?} against {want:?} {kinds:?}"
            );
        }
    }

    /// Review of b19e171 CODE-001: a mirrored pose maps wall numbers back
    /// and sorts only the kinds the user reads in wall order (as the
    /// drawn-reversed path does); merged walls keep "kept, then absorbed",
    /// and an error's walls keep their order.
    #[test]
    fn a_mirrored_pose_sorts_only_the_walls_read_in_order() {
        use crate::check::{RoofWarning, WarningKind};
        use crate::result::{CalcError, CalcErrorKind};
        let warn = |kind, edges: Vec<usize>| RoofWarning {
            edges,
            ..RoofWarning::new(kind, 0.0)
        };
        let mut g = RoofGeometry {
            warnings: vec![
                warn(WarningKind::MergedWalls, vec![2, 3]),
                warn(WarningKind::GablesLowered, vec![3, 1]),
            ],
            error: Some(CalcError {
                kind: CalcErrorKind::OpenFaces,
                code: None,
                message_id: None,
                message: String::new(),
                parts: Vec::new(),
                edges: vec![0, 3],
                towers: Vec::new(),
            }),
            ..RoofGeometry::default()
        };
        PoseMap {
            k: 4,
            d: (0.0, 0.0),
        }
        .back(&mut g, 5);
        assert_eq!(g.warnings[0].edges, [2, 1]);
        assert_eq!(g.warnings[1].edges, [1, 3]);
        assert_eq!(g.error.unwrap().edges, [4, 1]);
    }

    /// Round 3 TEST-202: a mirrored pose also swaps the verges of line
    /// deductions and of warning codes and maps a clad gable's wall back.
    #[test]
    fn a_mirrored_pose_swaps_the_verges_of_deductions_and_codes() {
        use crate::check::{RoofWarning, WarningKind};
        let mut g = RoofGeometry {
            minus_lines: vec![("OL".into(), 0.6)],
            cut_lines: vec![("OR".into(), 0.4)],
            clad_faces: vec![crate::result::CladFace {
                edge: 0,
                material: crate::model::DEFAULT_MATERIAL,
                pieces: Vec::new(),
                area: 1.0,
            }],
            warnings: vec![RoofWarning {
                code: Some("OL, T".into()),
                ..RoofWarning::new(WarningKind::LineLengthNegative, 0.0)
            }],
            ..RoofGeometry::default()
        };
        PoseMap {
            k: 4,
            d: (0.0, 0.0),
        }
        .back(&mut g, 5);
        assert_eq!(g.minus_lines[0].0, "OR");
        assert_eq!(g.cut_lines[0].0, "OL");
        assert_eq!(g.clad_faces[0].edge, 4);
        assert_eq!(g.warnings[0].code.as_deref(), Some("OR, T"));
    }

    /// Round 3 TEST-203: a pose with a building below 0 m², with
    /// `cut_exceeds_face` or with `no_roof_area` loses against poses whose
    /// own measure is worse (the MATH-102 guard).
    #[test]
    fn a_bad_pose_loses_against_a_worse_own_measure() {
        use crate::check::{RoofWarning, WarningKind};
        let rs = |first: PoseResult| -> Vec<PoseResult> {
            let mut v = vec![first];
            v.extend((1..8).map(|k| result(k, 100.0, 0.2)));
            v
        };
        assert_ne!(choose(rs(result(0, -5.0, 0.0))).map.k, 0, "below zero");
        for kind in [WarningKind::CutExceedsFace, WarningKind::NoRoofArea] {
            let mut r = result(0, 100.0, 0.0);
            r.geos[0].warnings.push(RoofWarning::new(kind, 0.0));
            assert_ne!(choose(rs(r)).map.k, 0, "{kind:?}");
        }
    }

    /// Round 3 TEST-204: in a mirrored pose a roof window is placed by the
    /// far end of its eave, so it covers the image of its outline: mapped
    /// back, every pose's window is pose 0's rectangle.
    #[test]
    fn a_window_in_a_mirrored_pose_covers_the_image_of_its_outline() {
        let mut p = job();
        p.windows.push(crate::model::RoofWindow {
            x: 5.0,
            y: 2.5,
            width: 0.8,
            height: 1.2,
        });
        let bare = crate::calc::generate_valid(&p);
        let alongs = crate::edit::transform::window_alongs_on(&p, &bare);
        let outline = |k: usize| -> Vec<(i64, i64)> {
            let (q, map) = posed(&p, k, &alongs);
            let geos = crate::calc::generate_valid(&q);
            let mut pts: Vec<(i64, i64)> = crate::openings::window_outline(&geos, &q.windows[0])
                .into_iter()
                .map(|v| map.back_point(v))
                .map(|v| ((v.x * 1e4).round() as i64, (v.y * 1e4).round() as i64))
                .collect();
            pts.sort_unstable();
            pts
        };
        let want = outline(0);
        assert_eq!(want.len(), 4, "{want:?}");
        for k in 1..8 {
            assert_eq!(outline(k), want, "pose {k}");
        }
    }

    fn job() -> Project {
        let mut p = Project::new("poses");
        let e = |x: f64, y: f64| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.5);
        p.parts.push(crate::model::RoofPart::new(
            "L",
            vec![
                e(3.0, 2.0),
                e(15.0, 2.0),
                e(15.0, 6.0),
                e(9.0, 6.0),
                e(9.0, 12.0),
                e(3.0, 12.0),
            ],
        ));
        p
    }

    #[test]
    fn every_pose_maps_corners_back_onto_the_job() {
        let p = job();
        for k in 0..8 {
            let (q, m) = posed(&p, k, &[]);
            let mut back: Vec<Point2> = q.parts[0]
                .edges
                .iter()
                .map(|e| m.back_point(e.start))
                .collect();
            if m.flips() {
                // Wall j of the pose is wall n-1-j of the job: its start
                // is the job's wall n-j start.
                back.reverse();
                back.rotate_right(1);
            }
            for (a, b) in back.iter().zip(p.parts[0].edges.iter().map(|e| e.start)) {
                assert!(a.distance(b) < 1e-9, "pose {k}: {a:?} against {b:?}");
            }
            let low = q.parts[0].edges.iter().fold((f64::MAX, f64::MAX), |l, e| {
                (l.0.min(e.start.x), l.1.min(e.start.y))
            });
            assert_eq!(low, (0.0, 0.0), "pose {k}");
        }
    }

    /// Round 4 TEST-406 (mutant M1): a roof calculated in a pose has its
    /// clad gable pieces and the places of its line deductions mapped back
    /// with everything else, in every pose.
    #[test]
    fn clad_pieces_and_deduction_places_are_mapped_back() {
        let p = job();
        let job_points = [[1.0, 2.0, 3.0], [4.0, 2.0, 5.0], [4.0, 7.0, 6.0]];
        for k in 0..8 {
            let (_, m) = posed(&p, k, &[]);
            // The pose's point of each job point: turned, then moved.
            let into = |v: [f64; 3]| {
                let q = m.turned(Point2::new(v[0], v[1]));
                [q.x + m.d.0, q.y + m.d.1, v[2]]
            };
            let mut geo = RoofGeometry::default();
            geo.clad_faces.push(crate::result::CladFace {
                edge: 0,
                material: 1,
                pieces: vec![job_points.iter().copied().map(into).collect()],
                area: 0.0,
            });
            geo.minus_at
                .push(Some((into(job_points[0]), into(job_points[1]))));
            m.back(&mut geo, p.parts[0].edges.len());
            let mut piece = geo.clad_faces[0].pieces[0].clone();
            if m.flips() {
                piece.reverse();
            }
            for (a, b) in piece.iter().zip(&job_points) {
                assert!(
                    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9),
                    "pose {k}: clad {a:?} against {b:?}"
                );
            }
            let (a, b) = geo.minus_at[0].expect("placed");
            for (u, v) in [(a, job_points[0]), (b, job_points[1])] {
                assert!(
                    (0..3).all(|i| (u[i] - v[i]).abs() < 1e-9),
                    "pose {k}: deduction {u:?} against {v:?}"
                );
            }
        }
    }

    #[test]
    fn pose_zero_is_the_job_moved_to_the_origin() {
        let p = job();
        let (q, _) = posed(&p, 0, &[]);
        let d = super::super::frame::job_origin(&p);
        assert_eq!(q, super::super::frame::translated(&p, d.0, d.1));
    }

    #[test]
    fn a_house_posed_and_mapped_back_has_the_same_lines() {
        let p = job();
        let calc = |q: &Project| crate::calc::generate_valid(q);
        let (q0, m0) = posed(&p, 0, &[]);
        let mut g0 = calc(&q0);
        m0.back(&mut g0[0], p.parts[0].edges.len());
        let total = |g: &RoofGeometry| {
            let mut t = std::collections::BTreeMap::new();
            for l in &g.lines {
                *t.entry(l.dacad_code()).or_insert(0.0) += l.length();
            }
            t
        };
        for k in 1..8 {
            let (q, m) = posed(&p, k, &[]);
            let mut g = calc(&q);
            m.back(&mut g[0], p.parts[0].edges.len());
            let (a, b) = (total(&g0[0]), total(&g[0]));
            assert_eq!(
                a.keys().collect::<Vec<_>>(),
                b.keys().collect::<Vec<_>>(),
                "pose {k}"
            );
            for (c, v) in &a {
                assert!(
                    (v - b[c]).abs() < 1e-3,
                    "pose {k} {c}: {v} against {}",
                    b[c]
                );
            }
            assert!((area(&g0[0]) - area(&g[0])).abs() < 1e-3, "pose {k}");
            // Faces keep their walls.
            let mut e0: Vec<usize> = g0[0].faces.iter().map(|f| f.edge).collect();
            let mut e: Vec<usize> = g[0].faces.iter().map(|f| f.edge).collect();
            e0.sort_unstable();
            e.sort_unstable();
            assert_eq!(e0, e, "pose {k}");
        }
    }

    #[test]
    fn two_orientations_of_one_job_have_the_same_keys() {
        let p = job();
        let (m, _) = posed(&p, 5, &[]);
        let keys = |p: &Project| {
            let mut k: Vec<String> = (0..8).map(|k| shape_key(&posed(p, k, &[]).0)).collect();
            k.sort();
            k
        };
        assert_eq!(keys(&p), keys(&m));
    }
}
