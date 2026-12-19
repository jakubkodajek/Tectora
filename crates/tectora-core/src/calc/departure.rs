//! Tectora's departures from DACAD's core: where the core stops, a
//! building is calculated another way (gables lowered, dormers left out,
//! merged planes, the sweep), each result checked by `check::sound`
//! (`.claude/rules/core.md`).

use super::Engine;
use crate::check::{RoofWarning, WarningKind};
use crate::geom::Point2;
use crate::model::{Project, RoofPart};
use crate::openings::{apply_extras, dacad_convex, dist3_};
use crate::result::{LineKind, RoofFace, RoofGeometry};
use crate::sweep::assemble::build_roofs;
use crate::sweep::assemble::fallback;

/// Buildings with more walls are not calculated by the sweep after a core
/// error.
const MAX_SWEEP_WALLS: usize = 256;

/// The roofs of a valid project, as DACAD's core gives them or, where it
/// stops, Tectora's departures; with [`Engine::Own`] Tectora's own core's
/// where it gives them. `project` is cleaned and carries its towers'
/// shafts among its chimneys ([`super::with_tower_shafts`]).
pub(crate) fn generate_roofs(project: &Project, engine: Engine) -> Vec<RoofGeometry> {
    retry::scoped(|| generate_roofs_in_budget(project, engine))
}

/// [`generate_roofs`] inside the retry budget of its calculation.
fn generate_roofs_in_budget(project: &Project, engine: Engine) -> Vec<RoofGeometry> {
    // Tectora's own core first where it is asked for (`DEP-006`,
    // proposed): its roof is the result; anything it refuses or stops on
    // goes on to the port path below exactly as without it.
    if engine == Engine::Own
        && let Ok(mut geos) = crate::own::generate_shafted(project)
        && geos.len() == project.parts.len()
    {
        for g in geos.iter_mut() {
            g.calculated_by = Engine::Own;
        }
        return geos;
    }
    // DACAD's own core on the project's RD2 (joined in the
    // Modellverschnitt when there are two or more roofs), always first:
    // where it gives a roof, that roof is the result.
    match crate::engine::generate(project) {
        Ok(mut geos) => {
            // The one exception: a wing's plane a few centimetres above
            // the house's, which DACAD calculates with a step of those few
            // centimetres (Jakub, 2026-11-14; `coplanar.rs`).
            merge_steps(project, &mut geos);
            geos
        }
        // Where the core stops, Tectora calculates the building another
        // way if the result passes its self-check (Jakub, 2026-11-14;
        // `depart`); else DACAD's error is the result.
        Err(crate::engine::Failure::Dacad(e)) => {
            if let Some(geos) = gables_lowered(project) {
                return geos;
            }
            // A refusal ends one departure, not the next (audit r23
            // MATH-2201).
            retry::clear_refused();
            if let Some(geos) = dormers_left_out(project) {
                return geos;
            }
            let mut geos = if project.parts.len() == 1 {
                match depart(project, e.kind) {
                    Some(geo) => vec![geo],
                    None => vec![RoofGeometry {
                        error: Some(*e),
                        ..RoofGeometry::default()
                    }],
                }
            } else {
                several_after_error(project, *e)
            };
            // A building that keeps the core's error after a try was cut
            // short by the budget says so (audit r23 MATH-2201): the
            // error may not name the real cause.
            if retry::any_refused() {
                for g in geos.iter_mut().filter(|g| g.error.is_some()) {
                    if !g
                        .warnings
                        .iter()
                        .any(|w| w.kind == WarningKind::RetriesSkipped)
                    {
                        g.warnings
                            .push(RoofWarning::new(WarningKind::RetriesSkipped, 0.0));
                    }
                }
            }
            geos
        }
        // A failure of ours: the sweep, checked and said.
        Err(crate::engine::Failure::Ours(_)) => {
            gables_lowered(project).unwrap_or_else(|| fallback_checked(project))
        }
    }
}

/// A gable wall whose eave lies more than this above every eave of its
/// building is lowered by [`gables_lowered`], m.
const GABLE_ABOVE_EAVE: f64 = 1e-3;

/// The gable walls of `part` whose eave lies above every eave wall's eave
/// of the part, and the highest eave: `None` when there are none or the
/// part has no eave wall. Clad gables, gables with a half-hip and direction markers
/// keep theirs. A gable at or below some eave may meet that eave's plane
/// (a wing's gable at the house's eave height) and is left as drawn.
pub(crate) fn high_gables(part: &RoofPart) -> Option<(Vec<usize>, f64)> {
    let highest = part
        .edges
        .iter()
        .filter(|e| !e.is_gable() && e.direction_rad.is_none() && e.pitch_deg < 90.0)
        .map(|e| e.eave_height)
        .filter(|h| h.is_finite())
        .reduce(f64::max)?;
    let walls: Vec<usize> = part
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.is_gable()
                && !e.clad
                && e.half_hip.is_none()
                && e.direction_rad.is_none()
                && e.eave_height > highest + GABLE_ABOVE_EAVE
        })
        .map(|(i, _)| i)
        .collect();
    (!walls.is_empty()).then_some((walls, highest))
}

/// Where the standard calculation stops on a job with gable walls higher
/// than every eave of their building (a lean-to garage drawn at the default
/// height whose eave wall was then lowered: its gables stand above the
/// roof and DACAD's core leaves the faces open), the same calculation with
/// those gables at the building's highest eave. A gable's eave changes no
/// roof figure where the roof closes (a gable roof's area is the same with
/// its gables at the eave or at the ridge), so this is the roof that was
/// meant (joined to another building the verge may differ by a few
/// centimetres). Clad gables are not lowered: their height sets the
/// cladding area. Only buildings whose own roof does not close are lowered, each
/// only when it then passes [`crate::check::sound`] alone against its
/// lowered walls, and the result is used only when the whole job then
/// calculates; each lowered building says so (`GablesLowered`, Jakub's decision 2026-11-14 to keep
/// DACAD's results but calculate where its core stops impractically).
fn gables_lowered(project: &Project) -> Option<Vec<RoofGeometry>> {
    let mut lowered = project.clone();
    let mut changed: Vec<(usize, Vec<usize>, f64)> = Vec::new();
    for k in 0..project.parts.len() {
        let Some((walls, eave)) = high_gables(&project.parts[k]) else {
            continue;
        };
        // Only a building whose own roof does not close is changed: a
        // high gable of a building that calculates (a gable wall standing
        // above a lower roof, DACAD case KRUPA006) keeps its height.
        let alone = without_objects(&only_part(project, k));
        if retry::generate(&alone)?.is_ok() {
            continue;
        }
        let mut part = project.parts[k].clone();
        for &i in &walls {
            part.edges[i].eave_height = eave;
        }
        // The lowered building on its own must give a sound roof against
        // its lowered walls (in a joined job the others cut its faces, so
        // the self-check runs on the building alone).
        let mut one = alone.clone();
        one.parts = vec![part.clone()];
        // A building that fails even lowered is skipped, not the job
        // (review 2026-11-30 ERR-001 of PR #62).
        let Ok(mut g) = retry::generate(&one)? else {
            continue;
        };
        merge_steps(&one, &mut g);
        let sound = g
            .pop()
            .is_some_and(|g| crate::check::sound(&part, &g, crate::check::Fit::STANDARD).is_ok());
        if !sound {
            continue;
        }
        lowered.parts[k] = part;
        changed.push((k, walls, eave));
    }
    if changed.is_empty() {
        return None;
    }
    let mut geos = retry::generate(&lowered)?.ok()?;
    if geos.len() != lowered.parts.len() {
        return None;
    }
    merge_steps(&lowered, &mut geos);
    for (k, mut walls, eave) in changed {
        walls.sort_unstable();
        geos[k].warnings.push(RoofWarning {
            edges: walls,
            ..RoofWarning::new(WarningKind::GablesLowered, eave)
        });
    }
    Some(geos)
}

/// The bound on the core runs of the departures that calculate a job again
/// ([`gables_lowered`], [`dormers_left_out`]; audit r22 ARCH-2102): a job
/// whose dormers each stop the roof ran the core up to 26 times, outside
/// [`crate::work`]'s count, which counts joins only. Counted, not timed:
/// each run is charged its walls and dormer walls, and a run that would
/// pass [`RETRY_WALL_RUNS`] is not made, so the departure gives up and
/// the core's own error stays (the behaviour before the departure), with
/// the warning `RetriesSkipped`. A refusal ends that departure only: the
/// next one (a building's own try in [`several_after_error`]) may still
/// make the runs it can pay for (audit r23 MATH-2201).
pub mod retry {
    use std::cell::Cell;

    use crate::model::Project;
    use crate::result::RoofGeometry;

    /// Wall-runs one calculation may spend on runs again: an L house with
    /// 24 dormers costs about 26 × 60, a job of 1900 walls stops after
    /// three runs.
    pub const RETRY_WALL_RUNS: usize = 6000;

    #[derive(Clone, Copy)]
    struct Budget {
        left: usize,
        /// A run of the departure under way was refused.
        refused: bool,
        /// A run of this calculation was refused ([`any_refused`]).
        ever: bool,
    }

    thread_local! {
        /// The budget of the running calculation; `None` outside one.
        static BUDGET: Cell<Option<Budget>> = const { Cell::new(None) };
        /// A smaller budget for tests ([`set_budget_for_tests`]).
        static OVERRIDE: Cell<Option<usize>> = const { Cell::new(None) };
        /// Runs made and wall-runs charged on this thread ([`spent`]).
        static SPENT: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }

    /// What a core run on `p` is charged.
    pub(crate) fn cost(p: &Project) -> usize {
        let walls: usize = p.parts.iter().map(|q| q.edges.len()).sum();
        let dormer_walls: usize = p.dormers.iter().map(|d| d.edges.len()).sum();
        (walls + dormer_walls).max(1)
    }

    /// Runs `f` with a fresh budget unless a calculation on this thread
    /// already has one (then `f` shares it: a calculation inside a
    /// departure cannot multiply it). Restored also when `f` unwinds
    /// ([`crate::work::TooComplex`]).
    pub(crate) fn scoped<T>(f: impl FnOnce() -> T) -> T {
        struct Reset(bool);
        impl Drop for Reset {
            fn drop(&mut self) {
                if self.0 {
                    BUDGET.with(|b| b.set(None));
                }
            }
        }
        let outer = BUDGET.with(|b| {
            let fresh = b.get().is_none();
            if fresh {
                let left = OVERRIDE.with(Cell::get).unwrap_or(RETRY_WALL_RUNS);
                b.set(Some(Budget {
                    left,
                    refused: false,
                    ever: false,
                }));
            }
            fresh
        });
        let _reset = Reset(outer);
        f()
    }

    /// The core on `p` for a departure, `None` (and nothing run) when the
    /// run would pass the budget; then [`refused`] is true for the rest
    /// of the calculation.
    pub(crate) fn generate(
        p: &Project,
    ) -> Option<Result<Vec<RoofGeometry>, crate::engine::Failure>> {
        let cost = cost(p);
        let allowed = BUDGET.with(|b| match b.get() {
            None => true,
            Some(Budget { refused: true, .. }) => false,
            Some(budget) if budget.left < cost => {
                b.set(Some(Budget {
                    refused: true,
                    ever: true,
                    ..budget
                }));
                false
            }
            Some(budget) => {
                b.set(Some(Budget {
                    left: budget.left - cost,
                    ..budget
                }));
                true
            }
        });
        if !allowed {
            return None;
        }
        SPENT.with(|s| {
            let (runs, walls) = s.get();
            s.set((runs + 1, walls + cost));
        });
        Some(crate::engine::generate(p))
    }

    /// Whether a run of the departure under way was refused.
    pub(crate) fn refused() -> bool {
        BUDGET.with(|b| b.get().is_some_and(|b| b.refused))
    }

    /// Ends the refusal of the departure before (audit r23 MATH-2201: a
    /// big whole-job try refused must not stop a small building's own
    /// try); what is left of the budget stays.
    pub(crate) fn clear_refused() {
        BUDGET.with(|b| {
            if let Some(budget) = b.get() {
                b.set(Some(Budget {
                    refused: false,
                    ..budget
                }));
            }
        });
    }

    /// Whether any run of the running calculation was refused
    /// ([`crate::check::WarningKind::RetriesSkipped`]).
    pub(crate) fn any_refused() -> bool {
        BUDGET.with(|b| b.get().is_some_and(|b| b.ever))
    }

    /// Runs made and wall-runs charged by departures on this thread so far
    /// (tests count work with it, not time).
    #[doc(hidden)]
    pub fn spent() -> (usize, usize) {
        SPENT.with(Cell::get)
    }

    /// A smaller budget for the calculations of this thread (`None`: the
    /// real one). Tests only.
    #[doc(hidden)]
    pub fn set_budget_for_tests(wall_runs: Option<usize>) {
        OVERRIDE.with(|o| o.set(wall_runs));
    }
}

/// Where the standard calculation stops only because of some dormers (the
/// job calculates without dormers, and each of those dormers alone stops
/// it, e.g. a dormer placed over a valley into the other wing), the job
/// without those dormers: the roof and the other dormers stay the core's
/// result, and the building nearest to each dormer left out says so
/// (`DormerNotCalculated`, a warning: its area and lines are missing).
/// One misplaced dormer must not take the whole roof (Jakub's decision
/// 2026-11-14 that a roof should calculate where it can).
///
/// Bounded by the retry budget alone ([`retry::RETRY_WALL_RUNS`], one core
/// run per dormer): a fixed count of dormers per job took the roof of a
/// house with one bad dormer whenever another building carried the rest
/// (audit r24 MATH-2301, owner decision 2). Where the budget ends the
/// tries, the core's error stays with `RetriesSkipped`.
fn dormers_left_out(project: &Project) -> Option<Vec<RoofGeometry>> {
    let n = project.dormers.len();
    if n == 0 {
        return None;
    }
    // The standard calculation, or with high gables lowered: a lean-to
    // drawn with high gables can carry a dormer that stops the roof.
    // Over the retry budget the answer is `None` as for a failing run:
    // `retry::refused` tells the two apart, and a refused try ends the
    // whole departure (the core's error stays, audit r22 ARCH-2102).
    let calc = |p: &Project| match retry::generate(p)? {
        Ok(mut geos) => {
            merge_steps(p, &mut geos);
            Some(geos)
        }
        Err(_) => gables_lowered(p),
    };
    let mut bare = project.clone();
    bare.dormers.clear();
    calc(&bare)?;
    // Each dormer is tried on its own building and the buildings joined
    // with it, not on the whole job (audit r23 MATH-2201): a dormer
    // changes no building that stands clear of its own. The result below
    // is still the whole job's, used only when the core calculates it.
    let mut groups: Vec<(Vec<usize>, bool)> = Vec::new();
    let mut bad: Vec<usize> = Vec::new();
    for (d, dormer) in project.dormers.iter().enumerate() {
        let group = dormer_group(project, dormer);
        let mut on = bare.clone();
        if group.len() < project.parts.len() {
            // The group must calculate without dormers, as the whole job
            // did; where it does not, the dormer is tried on the whole job.
            let mut alone = bare.clone();
            alone.parts = group.iter().map(|&k| project.parts[k].clone()).collect();
            let ok = match groups.iter().find(|(g, _)| *g == group) {
                Some(&(_, ok)) => ok,
                None => {
                    let ok = calc(&alone).is_some();
                    if retry::refused() {
                        return None;
                    }
                    groups.push((group.clone(), ok));
                    ok
                }
            };
            if ok {
                on = alone;
            }
        }
        let mut one = on;
        one.dormers = vec![dormer.clone()];
        if calc(&one).is_none() {
            if retry::refused() {
                return None;
            }
            bad.push(d);
        }
    }
    if bad.is_empty() || retry::refused() {
        return None;
    }
    let kept_ids: Vec<usize> = (0..n).filter(|d| !bad.contains(d)).collect();
    let mut kept = project.clone();
    kept.dormers = (project.dormers.iter().enumerate())
        .filter(|(d, _)| !bad.contains(d))
        .map(|(_, dormer)| dormer.clone())
        .collect();
    let mut geos = calc(&kept)?;
    if geos.len() != project.parts.len() {
        return None;
    }
    // Dormer numbers of the whole job, not of the kept ones.
    for g in geos.iter_mut() {
        for w in g.warnings.iter_mut() {
            w.dormer = w.dormer.map(|d| kept_ids.get(d).copied().unwrap_or(d));
        }
    }
    for (d, dormer) in (project.dormers.iter().enumerate()).filter(|(d, _)| bad.contains(d)) {
        let at = dormer.edges.first().map_or(dormer.end, |e| e.start);
        let near = (project.parts.iter().enumerate())
            .map(|(k, part)| (k, crate::engine::outline_distance(part, at)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k);
        if let Some(g) = near.and_then(|k| geos.get_mut(k)) {
            g.warnings.push(RoofWarning {
                dormer: Some(d),
                ..RoofWarning::new(WarningKind::DormerNotCalculated, 0.0)
            });
        }
    }
    Some(geos)
}

/// The error of a building the standard calculation could not run on
/// (`Failure::Ours`) and Tectora's own engine gives no sound roof for.
/// Tectora's own wording: the reference never saw this building.
fn not_closed(part: Option<usize>) -> crate::result::CalcError {
    crate::result::CalcError {
        kind: crate::result::CalcErrorKind::OpenFaces,
        code: None,
        message_id: None,
        message: "the roof faces do not close".into(),
        parts: part.into_iter().collect(),
        edges: Vec::new(),
        towers: Vec::new(),
    }
}

/// [`fallback`] where the standard calculation could not run for a reason
/// of ours, used only as far as it can be trusted (audit HUNTC-007: the
/// fallback's result used to be shown unchecked, a building of 0 m² with
/// no error, and only the first building said that it was not the
/// standard result).
///
/// A building that stands clear of the others is calculated on its own:
/// by the standard calculation where that runs on it alone, else by the
/// sweep, which must pass [`crate::check::sound`] like every roof that is
/// not the standard calculation's ([`swept`]); where it does not, the
/// building carries an error and the others keep their roofs. Buildings
/// that touch are joined by the fallback as before; of those, one without
/// a roof plane (every wall a gable) and without a face carries the error
/// too. Every roof given here that is not the standard calculation's says
/// `NotCalculatedByCore`.
fn fallback_checked(project: &Project) -> Vec<RoofGeometry> {
    let n = project.parts.len();
    let failed = |k: usize| RoofGeometry {
        error: Some(not_closed((n > 1).then_some(k))),
        ..RoofGeometry::default()
    };
    if n == 1 {
        return vec![swept(project).unwrap_or_else(|| failed(0))];
    }
    let mut geos = fallback(project);
    geos.resize(n, RoofGeometry::default());
    for (k, slot) in geos.iter_mut().enumerate() {
        if stands_alone(project, k) {
            // On its own the standard calculation may well take it: what
            // could not run was the job as a whole.
            let one = only_part(project, k);
            let roof = match crate::engine::generate(&one) {
                Ok(mut geos) => geos.pop().filter(|_| geos.is_empty()).ok_or(None),
                Err(crate::engine::Failure::Dacad(mut e)) => depart(&one, e.kind).ok_or({
                    e.parts = vec![k];
                    Some(*e)
                }),
                Err(crate::engine::Failure::Ours(_)) => swept(&one).ok_or(None),
            };
            *slot = match roof {
                Err(Some(e)) => RoofGeometry {
                    error: Some(e),
                    ..RoofGeometry::default()
                },
                Err(None) => failed(k),
                Ok(mut geo) => {
                    // Each off-roof dormer is reported once, by its
                    // nearest building.
                    geo.warnings.retain(|w| {
                        w.kind != WarningKind::DormerOffRoof
                            || w.dormer
                                .and_then(|d| project.dormers.get(d))
                                .is_none_or(|d| nearest_part(project, d) == Some(k))
                    });
                    geo
                }
            };
            continue;
        }
        if slot.error.is_some() {
            continue;
        }
        let roofed = project.parts[k].edges.iter().any(|e| !e.is_gable());
        if slot.faces.is_empty() && !roofed {
            *slot = failed(k);
        } else if !slot.faces.is_empty() {
            slot.warnings
                .push(RoofWarning::new(WarningKind::NotCalculatedByCore, 0.0));
        }
    }
    geos
}

/// The roof of the one building of `alone` from Tectora's own sweep
/// engine, with its objects and the `NotCalculatedByCore` notice: `None`
/// unless the roof without objects passes [`crate::check::sound`] (the
/// last way of [`depart`], on its own).
fn swept(alone: &Project) -> Option<RoofGeometry> {
    let [part] = &alone.parts[..] else {
        return None;
    };
    let convex = alone
        .chimneys
        .iter()
        .chain(&alone.roof_openings)
        .all(|c| dacad_convex(&c.corners));
    if alone.flat_roof || !convex {
        return None;
    }
    let origin = local_origin(part);
    let local = to_local(&without_objects(alone), origin);
    let departed = swept_bare(&local, &mut Vec::new())?;
    finish_departed(alone, part, origin, departed)
}

/// `project` with only its building `k` (and every dormer, chimney,
/// opening and window: those beside the building apply to nothing).
pub(crate) fn only_part(project: &Project, k: usize) -> Project {
    let mut alone = project.clone();
    alone.parts = project.parts.get(k).cloned().into_iter().collect();
    alone
}

/// `project` with only its building `k` and the dormers whose nearest
/// building is `k` ([`nearest_part`]), and the job's index of each dormer
/// kept, in order (audit r24 MATH-2301: a building's own try carries only
/// its own dormers). Chimneys, openings and windows all stay, as in
/// [`only_part`].
fn only_part_and_its_dormers(project: &Project, k: usize) -> (Project, Vec<usize>) {
    let mut alone = only_part(project, k);
    let ids: Vec<usize> = (project.dormers.iter().enumerate())
        .filter(|(_, d)| nearest_part(project, d) == Some(k))
        .map(|(i, _)| i)
        .collect();
    alone.dormers = ids.iter().map(|&i| project.dormers[i].clone()).collect();
    (alone, ids)
}

/// Dormer numbers in the warnings of `geo`, calculated on a project with
/// the dormers `ids` of the job, turned into the job's numbers.
fn dormers_of_the_job(geo: &mut RoofGeometry, ids: &[usize]) {
    for w in geo.warnings.iter_mut() {
        w.dormer = w.dormer.map(|d| ids.get(d).copied().unwrap_or(d));
    }
}

/// `project` without dormers, chimneys, openings and windows.
pub(crate) fn without_objects(project: &Project) -> Project {
    let mut bare = project.clone();
    bare.dormers.clear();
    bare.chimneys.clear();
    bare.roof_openings.clear();
    bare.windows.clear();
    bare
}

/// The lowest x and y of a building's corners, to whole centimetres: the
/// origin of the frame its departures are calculated in. Everything
/// Tectora calculates where the core stops is calculated there and moved
/// back, so the roof does not depend on where the building stands on the
/// site plan (the core reads float32, and tolerances taken from the
/// project's origin grow with the distance from it). Whole centimetres,
/// because the join of two roofs works on a centimetre grid: the building
/// keeps its place on that grid.
fn local_origin(part: &RoofPart) -> (f64, f64) {
    let low = |f: fn(&Point2) -> f64| {
        let v = part
            .edges
            .iter()
            .map(|e| f(&e.start))
            .fold(f64::INFINITY, f64::min);
        let cm = (v * 100.0).round() / 100.0;
        if cm.is_finite() { cm } else { 0.0 }
    };
    (low(|p| p.x), low(|p| p.y))
}

/// `bare` (one building, no objects) with its walls moved by `-origin`.
/// The corners are rounded to micrometres: a drawing in millimetres or
/// centimetres then has the very same local corners wherever it stands
/// (the subtraction alone leaves the last bits of a far position).
fn to_local(bare: &Project, (ox, oy): (f64, f64)) -> Project {
    let um = |v: f64| {
        let r = (v * 1e6).round() / 1e6;
        if r.is_finite() { r } else { v }
    };
    let mut local = bare.clone();
    for e in local.parts.iter_mut().flat_map(|p| p.edges.iter_mut()) {
        e.start = Point2::new(um(e.start.x - ox), um(e.start.y - oy));
    }
    local
}

/// A roof calculated in the frame of [`to_local`], moved back.
fn from_local(mut geo: RoofGeometry, (ox, oy): (f64, f64)) -> RoofGeometry {
    let back = |q: &mut [f64; 3]| {
        q[0] += ox;
        q[1] += oy;
    };
    for q in geo.faces.iter_mut().flat_map(|f| f.polygon.iter_mut()) {
        back(q);
    }
    for l in geo.lines.iter_mut() {
        back(&mut l.a);
        back(&mut l.b);
    }
    for q in geo.gables.iter_mut().flatten() {
        back(q);
    }
    for q in geo
        .clad_faces
        .iter_mut()
        .flat_map(|c| c.pieces.iter_mut().flatten())
    {
        back(q);
    }
    for p in geo.footprints.iter_mut().flatten() {
        *p = Point2::new(p.x + ox, p.y + oy);
    }
    geo
}

fn has_objects(project: &Project) -> bool {
    !(project.dormers.is_empty()
        && project.chimneys.is_empty()
        && project.roof_openings.is_empty()
        && project.windows.is_empty())
}

/// Whether building `k` stands clear of every other building of
/// `project`: their eave outlines' bounding boxes do not meet. Only such a
/// building can be calculated on its own; one that touches another is
/// joined with it by the standard calculation.
fn stands_alone(project: &Project, k: usize) -> bool {
    let Some(mine) = project.parts.get(k).map(eave_box) else {
        return false;
    };
    project
        .parts
        .iter()
        .enumerate()
        .all(|(j, other)| j == k || stand_clear(&mine, &eave_box(other)))
}

/// The bounding box of a building's eave outline: min x, min y, max x,
/// max y.
fn eave_box(part: &RoofPart) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in crate::check::eave_outline(part).iter().flatten() {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    }
    b
}

/// Whether two eave boxes ([`eave_box`]) stand clear of each other.
fn stand_clear(a: &[f64; 4], b: &[f64; 4]) -> bool {
    const GAP: f64 = 0.05;
    a[2] + GAP < b[0] || b[2] + GAP < a[0] || a[3] + GAP < b[1] || b[3] + GAP < a[1]
}

/// The buildings a try of dormer `d` alone is calculated on (audit r23
/// MATH-2201): its nearest building and every building that does not
/// stand clear of the group ([`stands_alone`]'s test, followed from
/// building to building), sorted; every building when there is none.
fn dormer_group(project: &Project, d: &crate::model::Dormer) -> Vec<usize> {
    let Some(start) = nearest_part(project, d) else {
        return (0..project.parts.len()).collect();
    };
    let boxes: Vec<[f64; 4]> = project.parts.iter().map(eave_box).collect();
    let mut group = vec![start];
    let mut i = 0;
    while i < group.len() {
        let k = group[i];
        for j in 0..boxes.len() {
            if !group.contains(&j) && !stand_clear(&boxes[k], &boxes[j]) {
                group.push(j);
            }
        }
        i += 1;
    }
    group.sort_unstable();
    group
}

/// Dormers, chimneys, openings and windows of `alone` (one building)
/// applied to its roof `geo` calculated without them. `None` when nothing
/// is left of the roof.
fn with_objects(alone: &Project, geo: RoofGeometry) -> Option<RoofGeometry> {
    if !has_objects(alone) {
        return Some(geo);
    }
    let off = dormers_off_roof(alone, &geo);
    let mut geos = vec![geo];
    apply_extras(alone, &mut geos);
    let mut geo = geos.pop().filter(|g| !g.faces.is_empty())?;
    geo.warnings.extend(off);
    Some(geo)
}

/// `DormerOffRoof` for each dormer of `alone` that sits on no face of the
/// bare roof `geo`, as the standard calculation says it
/// (`engine::generate`). Indices are those of the project.
fn dormers_off_roof(alone: &Project, geo: &RoofGeometry) -> Vec<RoofWarning> {
    alone
        .dormers
        .iter()
        .enumerate()
        .filter(|(_, d)| !crate::dormer::has_home(std::slice::from_ref(geo), d))
        .map(|(i, _)| RoofWarning {
            dormer: Some(i),
            ..RoofWarning::new(WarningKind::DormerOffRoof, 0.0)
        })
        .collect()
}

/// The roof of the one building of `alone`, on which the standard
/// calculation stops with an error of `kind`, calculated another way
/// (Jakub's decision 2026-11-14: where DACAD's core stops, Tectora gives a
/// practical roof and says so). In order: parallel planes within a few
/// centimetres joined into one ([`crate::coplanar`]), a low wing as a
/// building of its own against the house ([`crate::wing_split`]),
/// Tectora's own sweep engine. Each is calculated without dormers,
/// chimneys, openings and windows and must pass [`crate::check::sound`];
/// the first that does is the roof, with its notice (`MergedPlanes`,
/// `WingJoined`, `NotCalculatedByCore`) and the objects applied to it.
///
/// `None`, and DACAD's error stands, when none is sound; when the error
/// belongs to an object (the building without its objects calculates, or
/// a chimney is not convex); and for a flat roof.
pub(crate) fn depart(alone: &Project, kind: crate::result::CalcErrorKind) -> Option<RoofGeometry> {
    let mut budget = crate::budget::Budget::new();
    depart_logged(alone, kind, &mut Vec::new(), &mut budget)
}

/// For dev tools and tests: the core runs [`depart`] makes for the one
/// building of `project` over all its ways, and how many of them end at
/// the core's own iteration limit (the slow ones). Both are bounded
/// (`budget.rs`).
#[doc(hidden)]
pub fn departure_runs(project: &Project, kind: crate::result::CalcErrorKind) -> (usize, usize) {
    let mut budget = crate::budget::Budget::new();
    depart_logged(project, kind, &mut Vec::new(), &mut budget);
    budget.runs()
}

fn depart_logged(
    alone: &Project,
    kind: crate::result::CalcErrorKind,
    log: &mut Vec<String>,
    budget: &mut crate::budget::Budget,
) -> Option<RoofGeometry> {
    use crate::result::CalcErrorKind as K;
    let [part] = &alone.parts[..] else {
        return None;
    };
    if alone.flat_roof || kind == K::NonConvexOpening {
        return None;
    }
    let convex = alone
        .chimneys
        .iter()
        .chain(&alone.roof_openings)
        .all(|c| dacad_convex(&c.corners));
    if !convex {
        return None;
    }
    let bare = without_objects(alone);
    let kind = if has_objects(alone) {
        match crate::engine::generate(&bare) {
            Err(crate::engine::Failure::Dacad(e)) => e.kind,
            // The building calculates without its objects: the error is
            // an object's and stands.
            _ => return None,
        }
    } else {
        kind
    };
    // Everything from here on is calculated in the building's own frame
    // and moved back: the roof must not depend on where the building
    // stands on the site plan.
    let origin = local_origin(part);
    let local = to_local(&bare, origin);
    // The error as the core gives it there, too: which ways are tried
    // hangs on it, and far from the origin the core can stop another way.
    let kind = if origin == (0.0, 0.0) {
        kind
    } else {
        match budget.run(&local) {
            Some(Err(crate::engine::Failure::Dacad(e))) => e.kind,
            _ => kind,
        }
    };
    let departed = departed_bare(&local, kind, budget, log)?;
    finish_departed(alone, part, origin, departed)
}

/// A roof of [`departed_bare`] moved back from the building's own frame,
/// with the objects of `alone` applied and, for the sweep's roof, its
/// notice. `None` when the objects leave nothing of the roof.
fn finish_departed(
    alone: &Project,
    part: &RoofPart,
    origin: (f64, f64),
    Departed { roof, raw }: Departed,
) -> Option<RoofGeometry> {
    let Some(raw) = raw else {
        return with_objects(alone, from_local(roof, origin)).filter(dormers_stay_under_the_roof);
    };
    let plain = from_local(roof, origin);
    let mut geo = if has_objects(alone) {
        let off = dormers_off_roof(alone, &plain);
        let mut geos = vec![from_local(raw, origin)];
        apply_extras(alone, &mut geos);
        let mut g = geos
            .pop()
            .filter(|g| geos.is_empty() && !g.faces.is_empty())?;
        tidy_sweep(part, &mut g).ok()?;
        g.warnings.extend(off);
        g
    } else {
        plain
    };
    if !dormers_stay_under_the_roof(&geo) {
        return None;
    }
    geo.warnings
        .push(RoofWarning::new(WarningKind::NotCalculatedByCore, 0.0));
    Some(geo)
}

/// Whether the dormers of a roof Tectora calculated where the core stops
/// leave its own faces whole: a dormer whose roof never meets the host's
/// (a shed dormer at the host's pitch, a gable dormer running on along
/// the roof) gives tens of m² of dormer and a host face of negative area.
/// The core refuses such a dormer on a roof it calculates ("faces do not
/// close"), so its error stands here too: an error is better than a wrong
/// roof. A dormer that only stands above the roof and cuts nothing keeps
/// the warning it gets on the core's roofs. Windows larger than their
/// face are not the dormers' doing: they keep the result and the
/// `cut_exceeds_face` warning the core's roofs give them (R2-4).
fn dormers_stay_under_the_roof(geo: &RoofGeometry) -> bool {
    geo.faces.iter().enumerate().all(|(k, f)| {
        let windows: f64 = geo
            .window_cuts
            .iter()
            .filter(|c| c.face == k)
            .map(|c| c.width * c.height)
            .sum();
        f.edge == usize::MAX || f.area + windows >= -1e-9
    })
}

/// A roof of [`departed_bare`], in the building's own frame: sound, and
/// with its notice where planes or wings were joined. For the sweep's
/// roof also `raw`, the roof as the sweep gave it, for the objects to be
/// applied to.
struct Departed {
    roof: RoofGeometry,
    raw: Option<RoofGeometry>,
}

/// The ways of [`depart`] for the one building of `local` (no objects, in
/// its own frame, [`to_local`]), in order; the first roof that passes
/// [`crate::check::sound`]. A way that fails says why in `log` and the
/// next one is tried. All core runs come out of `budget`.
fn departed_bare(
    local: &Project,
    kind: crate::result::CalcErrorKind,
    budget: &mut crate::budget::Budget,
    log: &mut Vec<String>,
) -> Option<Departed> {
    use crate::result::CalcErrorKind as K;
    if local.parts.len() != 1 {
        return None;
    }
    // A building turned and rounded to centimetres is first put back
    // onto common wall lines (at most a centimetre): the drawn walls can pass
    // `sound` with planes a few millimetres apart (a stray valley).
    for (label, way) in straight_and_drawn(local) {
        match crate::coplanar::merged_within(&way, budget) {
            Ok(roof) => return Some(Departed { roof, raw: None }),
            Err(why) => log.push(format!("{label}planes joined: {why}")),
        }
        if matches!(kind, K::OpenFaces | K::Cut) {
            match crate::wing_split::split_roof_within(&way, budget).0 {
                Ok(roof) => return Some(Departed { roof, raw: None }),
                Err(why) => log.push(format!("{label}wing split: {why}")),
            }
        }
    }
    swept_bare(local, log)
}

/// The sweep's roof of the one building of `local` (no objects, in its
/// own frame), with its own line clean-up, if it passes
/// [`crate::check::sound`]. Bounded like every departure: the sweep of a
/// building at the wall limit costs more than the standard calculation.
fn swept_bare(local: &Project, log: &mut Vec<String>) -> Option<Departed> {
    let [part] = &local.parts[..] else {
        return None;
    };
    if part.edges.len() > MAX_SWEEP_WALLS {
        log.push("sweep: too many walls".into());
        return None;
    }
    let mut geos = build_roofs(local);
    let raw = geos.pop().filter(|_| geos.is_empty())?;
    let mut geos = vec![raw.clone()];
    apply_extras(local, &mut geos);
    let mut plain = geos.pop().filter(|_| geos.is_empty())?;
    if let Err(why) = tidy_sweep(part, &mut plain) {
        log.push(format!("sweep: {why}"));
        return None;
    }
    if let Err(why) = crate::check::sound(part, &plain, crate::check::Fit::STANDARD) {
        log.push(format!("sweep: {why}"));
        return None;
    }
    Some(Departed {
        roof: plain,
        raw: Some(raw),
    })
}

/// The one building of `local` with its outline straightened
/// ([`crate::straighten`]), where that moves anything, and as drawn, in
/// the order the departures try them.
fn straight_and_drawn(local: &Project) -> Vec<(&'static str, Project)> {
    let mut ways = Vec::new();
    if let [part] = &local.parts[..]
        && let Some(straight) = crate::straighten::straightened(part)
    {
        let mut s = local.clone();
        s.parts = vec![straight];
        ways.push(("straightened: ", s));
    }
    ways.push(("", local.clone()));
    ways
}

/// The sweep's result where the core stops, made what a roofer reads:
/// faces of one plane side by side joined, sloping ridges called ridges,
/// and the millimetre pieces of lines it leaves where events meet
/// dropped (they would count as valleys and verges of their own).
fn tidy_sweep(part: &crate::model::RoofPart, geo: &mut RoofGeometry) -> Result<(), String> {
    const CRUMB: f64 = 0.01;
    crate::coplanar::join_neighbours_in_one_plane(geo)?;
    ridges_between_opposite_walls(part, geo);
    geo.lines.retain(|l| l.length() >= CRUMB);
    Ok(())
}

/// The sweep calls a line between two faces a hip when it slopes. Where
/// the core stops on a skewed outline, the line where the faces of two
/// opposite walls meet slopes a little and is still the ridge: a hip runs
/// between the faces of two neighbouring walls, down to their corner, or
/// falls steeply.
/// Lines bordering faces of the same or neighbouring walls stay as they are.
fn ridges_between_opposite_walls(part: &crate::model::RoofPart, geo: &mut RoofGeometry) {
    const NEAR: f64 = 1e-3;
    // Rise per run up to which such a line is a (sloping) ridge; a skewed
    // hip roof's ridge rises 0.6 %.
    const RIDGE_GRADE: f64 = 0.05;
    let n = part.edges.len();
    let close = |p: [f64; 3], q: [f64; 3]| dist3_(p, q) < NEAR;
    let borders = |f: &RoofFace, a: [f64; 3], b: [f64; 3]| {
        let m = f.polygon.len();
        (0..m).any(|i| {
            let (p, q) = (f.polygon[i], f.polygon[(i + 1) % m]);
            (close(p, a) && close(q, b)) || (close(p, b) && close(q, a))
        })
    };
    for l in geo.lines.iter_mut().filter(|l| l.kind == LineKind::Hip) {
        let walls: Vec<usize> = geo
            .faces
            .iter()
            .filter(|f| f.edge < n && borders(f, l.a, l.b))
            .map(|f| f.edge)
            .collect();
        let &[i, j] = &walls[..] else {
            continue;
        };
        let neighbours = i == j || (i + 1) % n == j || (j + 1) % n == i;
        // Almost level: a line that falls more is a hip even between
        // opposite walls (down to a gable corner, or from a higher ridge
        // to a lower one).
        let run = (l.a[0] - l.b[0]).hypot(l.a[1] - l.b[1]);
        let level = run > 0.0 && (l.a[2] - l.b[2]).abs() <= RIDGE_GRADE * run;
        if !neighbours && level {
            l.kind = LineKind::Ridge;
        }
    }
}

/// After a calculation that gave roofs: a building that stands alone and
/// has a wing whose plane lies a few centimetres above the house's (which
/// DACAD calculates with a step of those few centimetres) gets the two as
/// one plane, if that roof is sound. Every other roof stays as the
/// standard calculation gives it.
fn merge_steps(project: &Project, geos: &mut [RoofGeometry]) {
    for k in 0..project.parts.len().min(geos.len()) {
        // In the building's own frame, as every departure: whether the
        // planes are one must not depend on where the building stands.
        let origin = local_origin(&project.parts[k]);
        let alone = only_part(project, k);
        let local = to_local(&without_objects(&alone), origin);
        let stepped = local
            .parts
            .first()
            .is_some_and(|p| crate::coplanar::pairs(p).iter().any(|p| p.rise > 0.0));
        let free = geos[k].error.is_none()
            && geos[k].joined_with.is_empty()
            && (project.parts.len() == 1 || stands_alone(project, k));
        if !stepped || !free || project.flat_roof {
            continue;
        }
        // Straightened first, as where the core stops: on the drawn walls
        // of a building turned and rounded to centimetres the house's front
        // pieces are millimetres out of line and only one of them is joined.
        let Some(mut geo) = straight_and_drawn(&local)
            .iter()
            .find_map(|(_, way)| crate::coplanar::merged(way).ok())
            .and_then(|geo| with_objects(&alone, from_local(geo, origin)))
        else {
            continue;
        };
        // Each off-roof dormer is reported once, by its nearest building;
        // what the standard calculation said about dormers it left out
        // stays where `with_objects` did not say it.
        let nearest = |w: &RoofWarning| {
            w.dormer
                .and_then(|d| project.dormers.get(d))
                .is_none_or(|d| nearest_part(project, d) == Some(k))
        };
        geo.warnings
            .retain(|w| w.kind != WarningKind::DormerOffRoof || nearest(w));
        let known: Vec<Option<usize>> = geo
            .warnings
            .iter()
            .filter(|w| w.kind == WarningKind::DormerOffRoof)
            .map(|w| w.dormer)
            .collect();
        let before: Vec<RoofWarning> = geos[k]
            .warnings
            .iter()
            .filter(|w| w.kind == WarningKind::DormerOffRoof && !known.contains(&w.dormer))
            .cloned()
            .collect();
        geo.warnings.extend(before);
        geos[k] = geo;
    }
}

/// With two or more buildings, after the standard calculation stopped
/// with `e`: DACAD stops the whole job; the user asked that one bad
/// building never takes the others' roofs (2026-11-14). A building the
/// standard calculation also stops on alone is calculated alone through
/// [`depart`] where it stands clear of the others; where that gives no
/// roof it carries the error and is named in `e.parts`. The other
/// buildings are calculated together without those. When no building
/// fails alone (the error comes from the join) or the rest fails as well,
/// every building without a roof of its own gets the error, as in DACAD.
fn several_after_error(project: &Project, mut e: crate::result::CalcError) -> Vec<RoofGeometry> {
    let n = project.parts.len();
    // A try refused on the budget before ends there: each building's own
    // try below may still make the runs it can pay for (audit r23
    // MATH-2201).
    retry::clear_refused();
    // Per building: `None` calculates alone; `Some(None)` fails alone;
    // `Some(Some(roof))` fails alone and was calculated another way.
    let alone: Vec<Option<Option<RoofGeometry>>> = (0..n)
        .map(|k| {
            // Only the building's own dormers: the others' would be tried
            // (and counted) on a roof they do not stand on (audit r24
            // MATH-2301).
            let (one, ids) = only_part_and_its_dormers(project, k);
            match crate::engine::generate(&one) {
                Err(crate::engine::Failure::Dacad(ek)) => Some(
                    stands_alone(project, k)
                        .then_some(ek.kind)
                        .and_then(|kind| {
                            retry::clear_refused();
                            // The fallbacks of a single job first: lowered
                            // gables, dormers left out (review 2026-11-30
                            // MATH-001 of PR #62: a failing building
                            // elsewhere took them away).
                            gables_lowered(&one)
                                .or_else(|| dormers_left_out(&one))
                                .filter(|g| g.len() == 1)
                                .and_then(|mut g| g.pop())
                                .or_else(|| depart(&one, kind))
                                .map(|mut geo| {
                                    dormers_of_the_job(&mut geo, &ids);
                                    geo
                                })
                        }),
                ),
                _ => None,
            }
        })
        .collect();
    e.parts = (0..n).filter(|&k| matches!(alone[k], Some(None))).collect();
    let keep: Vec<usize> = (0..n).filter(|&k| alone[k].is_none()).collect();
    let failed = |e: &crate::result::CalcError| RoofGeometry {
        error: Some(e.clone()),
        ..RoofGeometry::default()
    };
    if keep.len() == n {
        // Every building calculates alone: the join fails.
        return vec![failed(&e); n];
    }
    let mut rest = project.clone();
    rest.parts = keep.iter().map(|&k| project.parts[k].clone()).collect();
    let sub: Option<Vec<RoofGeometry>> = if keep.is_empty() {
        Some(Vec::new())
    } else {
        match crate::engine::generate(&rest) {
            Ok(geos) => Some(geos),
            Err(crate::engine::Failure::Ours(_)) => {
                let mut geos = fallback_checked(&rest);
                // Building numbers of the whole job, not of the rest.
                for g in geos.iter_mut() {
                    if let Some(e) = g.error.as_mut() {
                        if rest.parts.len() == 1 {
                            e.parts = vec![0];
                        }
                        for j in e.parts.iter_mut() {
                            *j = keep.get(*j).copied().unwrap_or(*j);
                        }
                    }
                }
                Some(geos)
            }
            Err(crate::engine::Failure::Dacad(_)) => None,
        }
        .filter(|geos| geos.len() == keep.len())
    };
    let mut out = vec![failed(&e); n];
    for (k, a) in alone.into_iter().enumerate() {
        if let Some(Some(mut geo)) = a {
            // Each off-roof dormer is reported once, by its nearest building.
            geo.warnings.retain(|w| {
                w.kind != WarningKind::DormerOffRoof
                    || w.dormer
                        .and_then(|d| project.dormers.get(d))
                        .is_none_or(|d| nearest_part(project, d) == Some(k))
            });
            out[k] = geo;
        }
    }
    for (i, mut g) in sub.into_iter().flatten().enumerate() {
        let Some(&k) = keep.get(i) else {
            continue;
        };
        for j in g.joined_with.iter_mut() {
            *j = keep.get(*j).copied().unwrap_or(*j);
        }
        // A dormer on a building calculated alone is on that building's
        // roof, not off the others'; a dormer on a building that failed is
        // not off the others' roofs either (audit r24 MATH-2301): that
        // building's error stands for it.
        g.warnings.retain(|w| {
            let elsewhere = w.kind == WarningKind::DormerOffRoof
                && w.dormer
                    .and_then(|d| project.dormers.get(d))
                    .is_some_and(|d| nearest_part(project, d).is_some_and(|p| !keep.contains(&p)));
            !elsewhere
        });
        out[k] = g;
    }
    out
}

/// The building nearest to the start of dormer `d`.
fn nearest_part(project: &Project, d: &crate::model::Dormer) -> Option<usize> {
    let at = d.edges.first().map_or(d.end, |e| e.start);
    (0..project.parts.len()).min_by(|&a, &b| {
        crate::engine::outline_distance(&project.parts[a], at)
            .total_cmp(&crate::engine::outline_distance(&project.parts[b], at))
    })
}
