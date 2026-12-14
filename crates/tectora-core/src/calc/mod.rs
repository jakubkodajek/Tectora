//! The calculation pipeline: every caller's entry point
//! ([`generate_project`]) cleans the project, calculates its roofs by
//! DACAD's core or, where it stops, Tectora's departures
//! ([`departure`]), applies the objects (`crate::openings`) and names the
//! objects a failure is blamed on. The wall area is in [`wall_area`](mod@wall_area).

pub mod departure;
pub(crate) mod frame;
pub(crate) mod groups;
pub(crate) mod poses;
pub mod wall_area;

pub use departure::{departure_runs, retry};
#[doc(hidden)]
pub use poses::pose_runs;
pub use wall_area::{measured_wall_area, wall_area};

use crate::check::WarningKind;
use crate::geom::{Point2, signed_area};
use crate::model::{Chimney, Project, RoofWindow};
use crate::openings::{dacad_convex, on_or_inside};
use crate::result::RoofGeometry;
use departure::generate_roofs;

/// A pose of a group ([`poses::posed`]) and its windows' directions.
type Pose = (usize, Vec<Option<Point2>>);

thread_local! {
    /// Roof calculations started on this thread, for [`core_runs`].
    static CORE_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times [`generate_project`] ran on this thread. One request
/// (the editor's `calc`, an MCP write, `get_project`, ...) calculates the
/// roof once and hands the result to every total; tests read this counter
/// before and after a request so a second calculation cannot creep back
/// (review ARCH-006).
pub fn core_runs() -> u64 {
    CORE_RUNS.with(std::cell::Cell::get)
}

/// Generates every part of the project with its dormers, windows and
/// chimneys applied, one geometry per part.
///
/// Parts entered clockwise are generated as their counter-clockwise
/// equivalent (face edge indices still refer to the part as given). Input
/// that [`Project::validate`] rejects is left out instead of producing NaN:
/// an invalid part gets an empty geometry.
pub fn generate_project(project: &Project) -> Vec<RoofGeometry> {
    CORE_RUNS.with(|n| n.set(n.get() + 1));
    if project.flat_roof {
        return crate::flat::generate_project(&with_tower_shafts(project));
    }
    let mut geos = generate_project_by(project, |p| generate_valid(&with_tower_shafts(p)));
    // The ridge a distorted roof with a level at or above it was meant to
    // have, for the input notices; the roof stays (audit 2026-12-13
    // HUNT-002, plan addendum 2 A4).
    measure_plain_ridges(project, &mut geos);
    geos
}

thread_local! {
    /// Single-building runs of [`measure_plain_ridges`], for [`level_runs`].
    static LEVEL_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many single-building calculations the measurement of plain ridges
/// made on this thread (tests: a sound roof makes none).
#[doc(hidden)]
pub fn level_runs() -> u64 {
    LEVEL_RUNS.with(std::cell::Cell::get)
}

/// The most stacked levels of one building tried by
/// [`measure_plain_ridges`].
const MAX_LEVELS_TRIED: usize = 8;

/// Heights closer than this are one stacked level, m (as
/// `EdgeDef::problems`).
const LEVEL_EPS: f64 = 0.005;

/// Sets [`RoofGeometry::plain_ridge`] of each building that has no error,
/// has a half-hip or pitch break, is not `roof_open_top` and carries
/// `outside_outline`, `overlapping_faces`, `area_mismatch` or
/// `not_calculated_by_core`: the building alone, without objects, is
/// calculated without its highest level; when that level lies at or above
/// the ridge of that roof (less [`crate::notices::AT_RIDGE`]), that ridge
/// is the plain ridge and the next level is tried the same way (at most
/// [`MAX_LEVELS_TRIED`]). A measurement that fails or has no ridge sets
/// nothing. Only `plain_ridge` changes.
fn measure_plain_ridges(project: &Project, geos: &mut [RoofGeometry]) {
    use crate::notices::{AT_RIDGE, ridges};
    for (pi, part) in project.parts.iter().enumerate() {
        let Some(geo) = geos.get_mut(pi) else {
            continue;
        };
        let suspect = geo.error.is_none()
            && !geo
                .warnings
                .iter()
                .any(|w| w.kind == WarningKind::RoofOpenTop)
            && geo.warnings.iter().any(|w| {
                matches!(
                    w.kind,
                    WarningKind::OutsideOutline
                        | WarningKind::OverlappingFaces
                        | WarningKind::AreaMismatch
                        | WarningKind::NotCalculatedByCore
                )
            });
        if !suspect {
            continue;
        }
        let mut heights: Vec<f64> = (part.edges.iter())
            .filter(|e| e.direction_rad.is_none())
            .flat_map(|e| {
                let hh = e
                    .half_hip
                    .as_ref()
                    .filter(|_| e.is_gable())
                    .map(|h| h.height);
                hh.into_iter().chain(e.breaks.iter().map(|b| b.height))
            })
            .filter(|h| h.is_finite())
            .collect();
        if heights.is_empty() {
            continue;
        }
        heights.sort_by(|a, b| b.total_cmp(a));
        heights.dedup_by(|a, b| (*a - *b).abs() <= LEVEL_EPS);
        // The building alone, without objects, with the job's settings.
        let mut cur = project.clone();
        cur.parts = vec![part.clone()];
        cur.dormers.clear();
        cur.towers.clear();
        cur.windows.clear();
        cur.chimneys.clear();
        cur.roof_openings.clear();
        cur.manual_faces.clear();
        for &h in heights.iter().take(MAX_LEVELS_TRIED) {
            let mut candidate = without_level(&cur, h);
            LEVEL_RUNS.with(|n| n.set(n.get() + 1));
            let g = generate_project_by(&candidate, |p| generate_valid(&with_tower_shafts(p)));
            match ridges(&g).first().copied().flatten() {
                Some(r) if h >= r - AT_RIDGE => {
                    geo.plain_ridge = Some(r);
                    cur.parts = vec![candidate.parts.swap_remove(0)];
                }
                _ => break,
            }
        }
    }
}

/// `project` (one building) without its half-hips and pitch breaks at
/// height `h`.
fn without_level(project: &Project, h: f64) -> Project {
    let mut p = project.clone();
    for e in p.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
        if e.half_hip
            .as_ref()
            .is_some_and(|x| (x.height - h).abs() <= LEVEL_EPS)
        {
            e.half_hip = None;
        }
        e.breaks.retain(|b| (b.height - h).abs() > LEVEL_EPS);
    }
    p
}

/// [`generate_project`] with the job calculated where it is drawn, also
/// when it has several buildings: the standard calculation's own result,
/// without the job's frames (audit 2026-12-13 MATH-002) and without the
/// area audit of joined roofs (round 2 D3). For tests and
/// dev tools that pin what the join gives at one position; the product
/// uses [`generate_project`].
#[doc(hidden)]
pub fn generate_project_as_drawn(project: &Project) -> Vec<RoofGeometry> {
    if project.flat_roof {
        return crate::flat::generate_project(&with_tower_shafts(project));
    }
    crate::engine::without_audit(|| {
        generate_project_framed(project, |p| generate_valid(&with_tower_shafts(p)), false)
    })
}

/// [`generate_project`] of a pitched job with `calc` as the calculation of
/// a cleaned project with its towers' shafts (in production
/// `generate_valid(&with_tower_shafts(p))`): a test hands in a calculation
/// that fails with a shaft, which no real job was found to do (audit r3
/// TEST-004: 30 000 layouts of towers on a gable and an L), so the naming
/// of the tower stays wired in.
pub(crate) fn generate_project_by(
    project: &Project,
    calc: impl Fn(&Project) -> Vec<RoofGeometry>,
) -> Vec<RoofGeometry> {
    generate_project_framed(project, calc, true)
}

/// [`generate_project_by`]; with `framed`, the buildings are calculated
/// where the job's shape puts them, not where the job lies (audit
/// 2026-12-13 MATH-001, MATH-002, round 2 D1 and D2): buildings that touch
/// nothing ([`groups::join_groups`]) are calculated each in its own group;
/// a group of joined buildings in its eight poses ([`poses`]), keeping
/// pose 0's result (the group moved so its lowest wall corner is the
/// origin) when it is in the winning class; a building alone, in a job of
/// one building or of several, in pose 0 (round 3 HUNT-202: the core's
/// single precision made a lone building's area grow with its distance
/// from the origin). The checks between buildings run once on the whole
/// job.
fn generate_project_framed(
    project: &Project,
    calc: impl Fn(&Project) -> Vec<RoofGeometry>,
    framed: bool,
) -> Vec<RoofGeometry> {
    let (clean, slots, ids) = cleaned(project);
    // The towers' shafts are cut out of the roofs like chimneys; the
    // checks below see the project's own objects only.
    let shafted = with_tower_shafts(&clean);
    // What is cut out on purpose is no plan without a roof (audit r2
    // MATH-008).
    let cuts: Vec<Vec<Point2>> = shafted
        .chimneys
        .iter()
        .chain(&shafted.roof_openings)
        .map(|c| c.corners.clone())
        .collect();
    drop(shafted);
    // The calculation in pose `k` with the windows' directions `alongs`
    // (`None`: where it is drawn), its roofs mapped back.
    let in_pose = |p: &Project, pose: Option<&Pose>| -> Vec<RoofGeometry> {
        let Some((k, alongs)) = pose else {
            return calc(p);
        };
        let (q, map) = poses::posed(p, *k, alongs);
        let mut g = calc(&q);
        for (i, x) in g.iter_mut().enumerate() {
            map.back(x, p.parts.get(i).map_or(0, |part| part.edges.len()));
        }
        g
    };
    // One group calculated alone: the pose it keeps, its roofs and the
    // warnings of its own checks.
    let run_group = |sub: &Project| -> (
        Option<Pose>,
        Vec<RoofGeometry>,
        Vec<Vec<crate::check::RoofWarning>>,
    ) {
        if !framed || sub.parts.is_empty() {
            // The job where it is drawn, or a job without buildings.
            let g = calc(sub);
            let w = crate::check::check_cut(&sub.parts, &g, &cuts);
            return (None, g, w);
        }
        let joined = sub.parts.len() >= 2;
        let one = |k: usize, alongs: &[Option<Point2>]| {
            if joined {
                poses::count_run();
            }
            let (q, map) = poses::posed(sub, k, alongs);
            let (mut g, own) = crate::engine::own_survey(|| calc(&q));
            // The last audit of the group's own buildings is its result's.
            let own = own
                .into_iter()
                .rev()
                .find(|d| d.len() == sub.parts.len())
                .unwrap_or_default();
            let own = (0..g.len())
                .map(|i| own.get(i).copied().filter(|_| g[i].error.is_none()))
                .collect();
            for (i, x) in g.iter_mut().enumerate() {
                map.back(x, sub.parts.get(i).map_or(0, |part| part.edges.len()));
            }
            let w = crate::check::check_cut(&sub.parts, &g, &cuts);
            let mut r = poses::PoseResult::new(map, &q, g, w);
            r.own = own;
            r
        };
        let first = one(0, &[]);
        if !joined {
            return (Some((0, Vec::new())), first.geos, first.warnings);
        }
        let walls: usize = sub.parts.iter().map(|p| p.edges.len()).sum();
        let recorded = sub
            .parts
            .iter()
            .flat_map(|p| p.edges.iter())
            .any(|e| e.source.is_some());
        let stacked = first
            .geos
            .iter()
            .flat_map(|g| g.warnings.iter())
            .chain(first.warnings.iter().flatten())
            .any(|w| matches!(w.kind, WarningKind::Covered | WarningKind::InsideAnother));
        let alongs = if sub.windows.is_empty() {
            Vec::new()
        } else {
            crate::edit::transform::window_alongs_on(sub, &first.geos)
        };
        let mut results = vec![first];
        // The other seven poses share the job's work bound: a job either
        // gets the same figures or is too complex, never figures that
        // depend on the work left.
        // A group with a building covered by or inside another stays in
        // pose 0: the own measure does not hold for a building inside
        // another, so its poses cannot be ranked (addendum r2g, MATH-004).
        if walls <= poses::MAX_POSE_WALLS && !recorded && !stacked {
            for k in 1..8 {
                // A pose the calculation cannot finish is left out.
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(k, &alongs))) {
                    Ok(r) => results.push(r),
                    Err(p) if crate::work::is_too_complex(&*p) => std::panic::resume_unwind(p),
                    // The panic itself is logged by the hook; this line
                    // says which pose it cost (review of b19e171).
                    Err(_) => crate::applog::line(
                        "WARN",
                        &format!("joined group pose {k} left out after a panic"),
                    ),
                }
            }
        }
        let chosen = poses::choose(results);
        (Some((chosen.map.k, alongs)), chosen.geos, chosen.warnings)
    };
    // Buildings that touch nothing are calculated each in its group
    // (round 2 D1): a far building changes no joined roof, and a failing
    // one causes no work for the others.
    let groups = groups::join_groups(&clean);
    let (chosen, mut geos, warnings) = if groups.len() <= 1 {
        let (d, g, w) = run_group(&clean);
        (vec![d], g, w)
    } else {
        let mut chosen: Vec<Option<Pose>> = Vec::with_capacity(groups.len());
        let geos = groups::assembled(&clean, &groups, |_, sub| {
            let (d, g, _) = run_group(sub);
            chosen.push(d);
            g
        });
        let w = crate::check::check_cut(&clean.parts, &geos, &cuts);
        (chosen, geos, w)
    };
    // The calculation of a project with the job's buildings (the blame
    // steps leave out objects only), each group in the pose it keeps.
    let in_chosen = |p: &Project| -> Vec<RoofGeometry> {
        if groups.len() <= 1 {
            return in_pose(p, chosen.first().and_then(Option::as_ref));
        }
        groups::assembled(p, &groups, |k, sub| {
            in_pose(sub, chosen.get(k).and_then(Option::as_ref))
        })
    };
    for (geo, w) in geos.iter_mut().zip(warnings) {
        geo.warnings.extend(w);
    }
    // A group too large for single precision in its own frame (round 4
    // UX-306); as drawn, each building from the plan's origin.
    let far = if !framed {
        (0..clean.parts.len())
            .flat_map(|i| {
                crate::check::far_from_origin(
                    &clean.parts,
                    &geos,
                    &[i],
                    Some(Point2::new(0.0, 0.0)),
                )
            })
            .collect()
    } else if groups.len() <= 1 {
        let all: Vec<usize> = (0..clean.parts.len()).collect();
        crate::check::far_from_origin(&clean.parts, &geos, &all, None)
    } else {
        (groups.iter())
            .flat_map(|g| crate::check::far_from_origin(&clean.parts, &geos, g, None))
            .collect::<Vec<_>>()
    };
    for (i, w) in far {
        geos[i].warnings.push(w);
    }
    // Where the calculation stops: the parallel planes that never meet,
    // on the buildings that fail (all of them when the job has one).
    for (i, geo) in geos.iter_mut().enumerate() {
        if let (Some(e), Some(part)) = (geo.error.as_mut(), clean.parts.get(i))
            && (e.parts.is_empty() || e.parts.contains(&i))
        {
            e.edges = crate::check::coplanar_error_walls(part, e.kind);
        }
    }
    // A failure a tower's shaft causes names the tower (audit ERR-005),
    // also where the core's error says nothing of an opening (audit r2
    // ERR-002): decided by calculating again without the shafts.
    blame_tower_shafts(&clean, &mut geos);
    blame_by_result(&clean, &mut geos, in_chosen);
    // Windows, chimneys and openings the calculation left out: said, the
    // result unchanged.
    for (part, mut w) in crate::check::off_roof(&clean, &geos) {
        let kept = match w.kind {
            WarningKind::WindowOffRoof => &ids.windows,
            WarningKind::ChimneyOffRoof => &ids.chimneys,
            _ => &ids.openings,
        };
        w.item = w.item.map(|i| kept.get(i).copied().unwrap_or(i));
        geos[part].warnings.push(w);
    }
    // Chimneys and openings whose corners run together: left out, said.
    for &(kind, i) in &ids.too_small {
        let list = match kind {
            WarningKind::ChimneyTooSmall => &project.chimneys,
            _ => &project.roof_openings,
        };
        let Some(&at) = list.get(i).and_then(|c| c.corners.first()) else {
            continue;
        };
        if let Some((part, w)) = crate::check::left_out_object(&clean, &geos, kind, i, at) {
            geos[part].warnings.push(w);
        }
    }
    // Objects lying on top of each other: said, each still deducted.
    for (part, w) in crate::check::overlapping_objects(&clean, &geos) {
        geos[part].warnings.push(w);
    }
    // A tower whose roof starts under the building's (audit r2 UX-002).
    for (part, w) in crate::check::towers_below_roof(&clean, &geos) {
        if let Some(g) = geos.get_mut(part) {
            g.warnings.push(w);
        }
    }
    // A line code whose deductions exceed its lines (audit r22 MATH-2104):
    // said, the figures kept.
    for g in geos.iter_mut() {
        let w = crate::check::negative_lines(g);
        g.warnings.extend(w);
    }
    slots
        .into_iter()
        .map(|slot| match slot {
            None => RoofGeometry::default(),
            Some((i, reversed)) => {
                let mut g = std::mem::take(&mut geos[i]);
                for j in g.joined_with.iter_mut() {
                    *j = ids.parts.get(*j).copied().unwrap_or(*j);
                }
                if let Some(e) = g.error.as_mut() {
                    for j in e.parts.iter_mut() {
                        *j = ids.parts.get(*j).copied().unwrap_or(*j);
                    }
                }
                for d in g.warnings.iter_mut().filter_map(|w| w.dormer.as_mut()) {
                    *d = ids.dormers.get(*d).copied().unwrap_or(*d);
                }
                if let Some(n) = reversed {
                    // Dormer faces (edge usize::MAX) belong to no edge.
                    for f in g.faces.iter_mut().filter(|f| f.edge < n) {
                        f.edge = n - 1 - f.edge;
                    }
                    let flip = |e: &mut usize| {
                        if *e < n {
                            *e = n - 1 - *e;
                        }
                    };
                    for w in g.warnings.iter_mut() {
                        w.edges.iter_mut().for_each(flip);
                        if walls_in_order(w.kind) {
                            w.edges.sort_unstable();
                        }
                    }
                    g.error
                        .iter_mut()
                        .flat_map(|e| e.edges.iter_mut())
                        .for_each(flip);
                }
                g
            }
        })
        .collect()
}

/// `project` with the shaft of every tower without problems added after
/// its chimneys, as a convex plan polygon: a tower's shaft meets the roof
/// as a chimney does (DACAD's chimney rules: its plan area / cos(pitch) is
/// deducted and the abutment lines WV, WH and WS are added). A tower
/// standing beside the roofs cuts nothing.
pub fn with_tower_shafts(project: &Project) -> std::borrow::Cow<'_, Project> {
    if project.towers.is_empty() {
        return std::borrow::Cow::Borrowed(project);
    }
    let mut p = project.clone();
    for t in project.towers.iter().filter(|t| t.problems().is_empty()) {
        let corners = t.footprint();
        if corners.len() >= 3 {
            p.chimneys.push(Chimney {
                corners,
                height: t.base_height,
            });
        }
    }
    std::borrow::Cow::Owned(p)
}

/// Names the towers whose shaft ([`with_tower_shafts`], cut out like a
/// chimney) causes what `geos` (in the order of `project.parts`) report,
/// so the user is not sent to look for a chimney (audit ERR-005): on a
/// [`CalcErrorKind::NonConvexOpening`](crate::result::CalcErrorKind) the
/// shafts the core does not take as convex ([`dacad_convex`]), and on a
/// [`WarningKind::NoRoofArea`] the shafts that cover every wall corner of
/// the building. The roofs themselves are not changed.
pub(crate) fn blame_tower_shafts(project: &Project, geos: &mut [RoofGeometry]) {
    if project.towers.is_empty() {
        return;
    }
    let shafts: Vec<(usize, Vec<Point2>)> = project
        .towers
        .iter()
        .enumerate()
        .filter(|(_, t)| t.problems().is_empty())
        .map(|(k, t)| (k, t.footprint()))
        .filter(|(_, fp)| fp.len() >= 3)
        .collect();
    let not_convex: Vec<usize> = shafts
        .iter()
        .filter(|(_, fp)| !dacad_convex(fp))
        .map(|(k, _)| *k)
        .collect();
    for (i, geo) in geos.iter_mut().enumerate() {
        if let Some(e) = geo.error.as_mut()
            && e.kind == crate::result::CalcErrorKind::NonConvexOpening
        {
            e.towers = not_convex.clone();
        }
        let Some(part) = project.parts.get(i) else {
            continue;
        };
        let corners = part.outline();
        if corners.is_empty() {
            continue;
        }
        for w in geo
            .warnings
            .iter_mut()
            .filter(|w| w.kind == WarningKind::NoRoofArea)
        {
            w.towers = shafts
                .iter()
                .filter(|(_, fp)| corners.iter().all(|&c| on_or_inside(fp, c, 1e-6)))
                .map(|(k, _)| *k)
                .collect();
        }
    }
}

/// The most single shafts [`blame_by_result`] leaves out one at a time to
/// find the one a failure is due to; with more, all candidates are named.
/// Whether a warning's walls are listed in the order the user numbers
/// them after a reversed or mirrored calculation is mapped back: lowered
/// walls and the wall rules (review 2026-11-30 MATH-002 of PR #62). Other
/// kinds keep their order (merged walls: kept, then absorbed); so do an
/// error's walls (review of b19e171 CODE-001).
pub(crate) fn walls_in_order(kind: WarningKind) -> bool {
    matches!(
        kind,
        WarningKind::GablesLowered
            | WarningKind::BreakOnGable
            | WarningKind::BreakBelowHalfHip
            | WarningKind::StackedAtEave
    )
}

const MAX_BLAME_RUNS: usize = 8;

/// Names the towers whose shaft a building's failure is due to, for the
/// failures [`blame_tower_shafts`] named none for (audit r2 ERR-002: an
/// error of another kind, or a shaft the convexity test takes): when the
/// building calculates with the shafts that reach it left out, those are
/// the cause; one of them alone when leaving out only that one is enough.
/// `calc` calculates a project with its towers' shafts (in production
/// `generate_valid(&with_tower_shafts(p))`). Only runs on a failure; the
/// roofs themselves are not changed.
pub(crate) fn blame_by_result(
    project: &Project,
    geos: &mut [RoofGeometry],
    calc: impl Fn(&Project) -> Vec<RoofGeometry>,
) {
    if project.towers.is_empty() {
        return;
    }
    let failed = |g: &RoofGeometry| g.error.as_ref().is_some_and(|e| e.towers.is_empty());
    if !geos.iter().any(failed) {
        return;
    }
    // Per failed building, the towers whose shaft reaches its plan with
    // the overhangs (a box test: cheap and on the safe side).
    let boxes: Vec<(usize, [f64; 4])> = project
        .towers
        .iter()
        .enumerate()
        .filter(|(_, t)| t.problems().is_empty())
        .filter_map(|(k, t)| {
            let fp = t.footprint();
            (fp.len() >= 3).then(|| (k, plan_box(&fp, 0.0)))
        })
        .collect();
    let mut asked: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, g) in geos.iter().enumerate() {
        let Some(part) = project.parts.get(i).filter(|_| failed(g)) else {
            continue;
        };
        let reach = part
            .edges
            .iter()
            .map(|e| e.overhang)
            .filter(|o| o.is_finite())
            .fold(0.0, f64::max)
            + 0.05;
        let pb = plan_box(&part.outline(), reach);
        let near: Vec<usize> = boxes
            .iter()
            .filter(|(_, b)| b[0] <= pb[2] && pb[0] <= b[2] && b[1] <= pb[3] && pb[1] <= b[3])
            .map(|(k, _)| *k)
            .collect();
        if !near.is_empty() {
            asked.push((i, near));
        }
    }
    if asked.is_empty() {
        return;
    }
    let without = |left_out: &[usize]| -> Vec<RoofGeometry> {
        let mut p = project.clone();
        p.towers = project
            .towers
            .iter()
            .enumerate()
            .filter(|(k, _)| !left_out.contains(k))
            .map(|(_, t)| t.clone())
            .collect();
        calc(&p)
    };
    let all: Vec<usize> = asked.iter().flat_map(|(_, n)| n.clone()).collect();
    let bare = without(&all);
    let ok = |gs: &[RoofGeometry], i: usize| {
        gs.get(i)
            .is_some_and(|g| g.error.is_none() && !g.faces.is_empty())
    };
    for (i, near) in asked {
        if !ok(&bare, i) {
            continue;
        }
        let mut found: Vec<usize> = Vec::new();
        if near.len() > 1 && near.len() <= MAX_BLAME_RUNS {
            for &k in &near {
                if ok(&without(&[k]), i) {
                    found.push(k);
                }
            }
        }
        if found.is_empty() {
            found = near;
        }
        if let Some(e) = geos.get_mut(i).and_then(|g| g.error.as_mut()) {
            e.towers = found;
        }
    }
}

/// `[min x, min y, max x, max y]` of `pts`, grown by `grow`.
fn plan_box(pts: &[Point2], grow: f64) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in pts {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    }
    [b[0] - grow, b[1] - grow, b[2] + grow, b[3] + grow]
}

/// Index in the cleaned project of each part, and its edge count when it
/// was reversed; `None` for a part that is not valid on its own.
type Slots = Vec<Option<(usize, Option<usize>)>>;

/// For each item kept in the cleaned project, its index in the project.
struct KeptIds {
    parts: Vec<usize>,
    dormers: Vec<usize>,
    chimneys: Vec<usize>,
    openings: Vec<usize>,
    windows: Vec<usize>,
    /// Chimneys and openings (index in `project`) that are sound as given
    /// but whose corners run together once repeated ones are one corner:
    /// left out, and said ([`WarningKind::ChimneyTooSmall`]).
    too_small: Vec<(WarningKind, usize)>,
}

/// The project without what cannot be calculated: invalid parts, dormers,
/// chimneys, openings and windows with bad numbers; parts counter-clockwise.
fn cleaned(project: &Project) -> (Project, Slots, KeptIds) {
    let mut clean = project.clone();
    clean.parts.clear();
    // For each part: its index in `clean` and, if reversed, its edge count.
    let mut slots: Slots = Vec::new();
    for part in &project.parts {
        let mut alone = Project::new("");
        alone.parts.push(part.clone());
        if alone.validate().is_err() {
            slots.push(None);
            continue;
        }
        let mut p = part.clone();
        let reversed = signed_area(&p.outline()) < 0.0;
        p.normalize_ccw();
        slots.push(Some((clean.parts.len(), reversed.then_some(p.edges.len()))));
        clean.parts.push(p);
    }
    // Index in `project.dormers` of each dormer kept.
    let dormer_ids: Vec<usize> = (0..clean.dormers.len())
        .filter(|&i| {
            let d = &clean.dormers[i];
            d.end.x.is_finite()
                && d.end.y.is_finite()
                && d.edges.iter().all(|e| e.problems().next().is_none())
        })
        .collect();
    clean.dormers = dormer_ids
        .iter()
        .map(|&i| project.dormers[i].clone())
        .collect();
    // Index in `project.parts` of each part in `clean`.
    let part_ids: Vec<usize> = (0..slots.len()).filter(|&i| slots[i].is_some()).collect();
    // A corner given twice (a double click, a traced point repeated) is
    // one corner: the core left such a chimney out of a lone building
    // without a word and the join cut it (round 4 HUNT-301).
    for c in clean
        .chimneys
        .iter_mut()
        .chain(clean.roof_openings.iter_mut())
    {
        c.corners = crate::model::without_repeated_corners(&c.corners);
    }
    let ok_poly = |c: &Chimney| {
        c.has_area()
            && c.corners.len() >= 3
            && c.corners.iter().all(|v| v.x.is_finite() && v.y.is_finite())
    };
    let ok_window = |w: &RoofWindow| {
        [w.x, w.y, w.width, w.height].iter().all(|v| v.is_finite())
            && w.width > 0.0
            && w.height > 0.0
    };
    // Index in `project` of each chimney, opening and window kept.
    let kept = |ok: Vec<bool>| -> Vec<usize> { (0..ok.len()).filter(|&i| ok[i]).collect() };
    // Sound as given (else a problem of the job says so) but left out once
    // repeated corners are one corner (code review of round 4).
    let too_small: Vec<(WarningKind, usize)> = [
        (
            WarningKind::ChimneyTooSmall,
            &project.chimneys,
            &clean.chimneys,
        ),
        (
            WarningKind::OpeningTooSmall,
            &project.roof_openings,
            &clean.roof_openings,
        ),
    ]
    .into_iter()
    .flat_map(|(kind, given, used)| {
        given
            .iter()
            .zip(used)
            .enumerate()
            .filter(|(_, (g, u))| ok_poly(g) && !ok_poly(u))
            .map(move |(i, _)| (kind, i))
    })
    .collect();
    let chimney_ids = kept(clean.chimneys.iter().map(ok_poly).collect());
    let opening_ids = kept(clean.roof_openings.iter().map(ok_poly).collect());
    let window_ids = kept(clean.windows.iter().map(ok_window).collect());
    clean.chimneys.retain(ok_poly);
    clean.roof_openings.retain(ok_poly);
    clean.windows.retain(ok_window);
    let ids = KeptIds {
        parts: part_ids,
        dormers: dormer_ids,
        chimneys: chimney_ids,
        openings: opening_ids,
        windows: window_ids,
        too_small,
    };
    (clean, slots, ids)
}

pub(crate) fn generate_valid(project: &Project) -> Vec<RoofGeometry> {
    let mut geos = generate_roofs(project);
    // Walls in line the core roofed as one plane keep their own materials
    // (Jakub, 2026-11-21; `material_split.rs`): only the material per face
    // changes, never the roof.
    crate::material_split::split(project, &mut geos);
    geos
}
