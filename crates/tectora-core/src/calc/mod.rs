//! The calculation pipeline: every caller's entry point
//! ([`generate_project`]) cleans the project, calculates its roofs by
//! DACAD's core or, where it stops, Tectora's departures
//! ([`departure`]), applies the objects (`crate::openings`) and names the
//! objects a failure is blamed on. The wall area is in [`wall_area`](mod@wall_area).

pub mod departure;
pub mod wall_area;

pub use departure::{departure_runs, retry};
pub use wall_area::{measured_wall_area, wall_area};

use crate::check::WarningKind;
use crate::geom::{Point2, signed_area};
use crate::model::{Chimney, Project, RoofWindow};
use crate::openings::{dacad_convex, on_or_inside};
use crate::result::RoofGeometry;
use departure::generate_roofs;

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
    generate_project_by(project, |p| generate_valid(&with_tower_shafts(p)))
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
    let (clean, slots, ids) = cleaned(project);
    // The towers' shafts are cut out of the roofs like chimneys; the
    // checks below see the project's own objects only.
    let shafted = with_tower_shafts(&clean);
    let mut geos = calc(&clean);
    // What is cut out on purpose is no plan without a roof (audit r2
    // MATH-008).
    let cuts: Vec<Vec<Point2>> = shafted
        .chimneys
        .iter()
        .chain(&shafted.roof_openings)
        .map(|c| c.corners.clone())
        .collect();
    drop(shafted);
    let warnings = crate::check::check_cut(&clean.parts, &geos, &cuts);
    for (geo, w) in geos.iter_mut().zip(warnings) {
        geo.warnings.extend(w);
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
    blame_by_result(&clean, &mut geos, &calc);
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
                        // Lowered walls in the order the user numbers them
                        // (review 2026-11-30 MATH-002 of PR #62); other
                        // kinds keep theirs (merged walls: kept, then lost).
                        if matches!(
                            w.kind,
                            WarningKind::GablesLowered
                                | WarningKind::BreakOnGable
                                | WarningKind::BreakBelowHalfHip
                        ) {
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
    };
    (clean, slots, ids)
}

pub(crate) fn generate_valid(project: &Project) -> Vec<RoofGeometry> {
    let mut geos = generate_roofs(project);
    // A roof far beyond its building is no roof: the plan checks' polygon
    // operations on it ran out of memory and aborted the app (own-core
    // fuzz case 7692, a 1 m building roofed out to 2.7e9 m by the joined
    // fallback). Whichever way gave it, the building gets an error.
    let n = project.parts.len();
    for (k, (part, geo)) in project.parts.iter().zip(geos.iter_mut()).enumerate() {
        if crate::check::beyond_reach(part, &project.dormers, geo) {
            *geo = RoofGeometry {
                error: Some(beyond_reach_error((n > 1).then_some(k))),
                ..RoofGeometry::default()
            };
        }
    }
    // Walls in line the core roofed as one plane keep their own materials
    // (Jakub, 2026-11-21; `material_split.rs`): only the material per face
    // changes, never the roof.
    crate::material_split::split(project, &mut geos);
    geos
}

/// The error of a building whose calculated roof lies far beyond its
/// walls ([`crate::check::beyond_reach`]). Tectora's own wording: the
/// reference gives no such error.
fn beyond_reach_error(part: Option<usize>) -> crate::result::CalcError {
    crate::result::CalcError {
        kind: crate::result::CalcErrorKind::Geometry,
        code: None,
        message_id: None,
        message: "the calculated roof lies far beyond its walls".into(),
        parts: part.into_iter().collect(),
        edges: Vec::new(),
        towers: Vec::new(),
    }
}

#[cfg(test)]
mod reach_tests {
    use super::*;

    /// A job inside every limit (an 86 km triangle beside a 1 m building
    /// of 13 walls, found by the own-core fuzzing): the calculation gave
    /// the small building 267 faces out to 2.7e9 m, and the plan checks
    /// then ran out of memory and aborted the app or the MCP server.
    /// No roof of the calculation lies far beyond its building.
    #[test]
    fn no_roof_of_the_calculation_lies_far_beyond_its_building() {
        let p = Project::from_json(include_str!("../../tests/support/far_faces.json")).unwrap();
        p.check_limits().expect("inside every limit");
        let (clean, _, _) = cleaned(&p);
        let geos = generate_valid(&with_tower_shafts(&clean));
        for (k, (part, geo)) in clean.parts.iter().zip(&geos).enumerate() {
            assert!(
                !crate::check::beyond_reach(part, &clean.dormers, geo),
                "building {k}: {} faces",
                geo.faces.len()
            );
        }
    }
}
