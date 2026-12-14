//! The bodies of the desktop app's calculation commands (`calc`,
//! `calc_breakdown`, `take_snapshot` in `app/src-tauri/src/lib.rs`), shared
//! with the browser preview's bridge (`examples/ui_bridge.rs`) so the end-to-end
//! tests run the code the shipped app runs, and tested here: the app crate
//! needs WebKitGTK and is not built in the Linux CI container (TEST-008).
//!
//! Errors carry the stable code the UI translates (`app/src/lib/errors.ts`).

use serde::Serialize;
use serde_json::Value;

use crate::{Project, snapshot};

/// Why a command refused: the code of [`Project::check_input`]
/// (`too_many`: more parts, walls or objects than the limits allow;
/// `out_of_range`: a number of the project is out of range), `too_complex`
/// (the calculation needs more work than [`crate::work::limit`]) or
/// `internal` (the roof kernel failed), with the English detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandError {
    pub code: &'static str,
    pub detail: String,
}

impl CommandError {
    fn input(e: crate::model::InputError) -> Self {
        Self {
            code: e.code,
            detail: e.message,
        }
    }
    fn out_of_range(detail: String) -> Self {
        Self {
            code: "out_of_range",
            detail,
        }
    }
    fn internal(detail: String) -> Self {
        Self {
            code: "internal",
            detail,
        }
    }
    fn refusal(r: crate::work::Refusal) -> Self {
        match r {
            crate::work::Refusal::TooComplex => Self {
                code: crate::work::CODE,
                detail: crate::work::TOO_COMPLEX.into(),
            },
            crate::work::Refusal::Failed(d) => Self::internal(d),
        }
    }
}

/// Runs a calculation of the whole job as every command does: bounded in
/// work ([`crate::work`], `too_complex`) and with a panic as `internal`.
fn calculating<T>(f: impl FnOnce() -> T) -> Result<T, CommandError> {
    crate::work::calculate(f).map_err(CommandError::refusal)
}

/// The roofs of every part (`openings::generate_project`) with the guards
/// of [`calc`], for a caller that formats them itself (the CLI).
pub fn generate(project: &Project) -> Result<Vec<crate::result::RoofGeometry>, CommandError> {
    check_input(project)?;
    calculating(|| crate::calc::generate_project(project))
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

/// Roof geometry and quantities for every part, plus totals, what kept
/// parts from being calculated, and the stored result's status. Out-of-range
/// input and a kernel panic are errors, never a crash.
pub fn calc(project: &Project) -> Result<Value, CommandError> {
    check_input(project)?;
    // One calculation for the report and the stored result's status.
    let (mut v, status) = calculating(|| {
        let geos = crate::calc::generate_project(project);
        (
            crate::report::calc_of(project, &geos),
            snapshot::status_of(&geos, project),
        )
    })?;
    v["stored_result"] = serde_json::to_value(status).unwrap_or(Value::Null);
    Ok(v)
}

/// How every face area and line length was calculated, step by step, with
/// the same guards as [`calc`].
pub fn calc_breakdown(project: &Project) -> Result<Value, CommandError> {
    check_input(project)?;
    let b = calculating(|| crate::breakdown::breakdown(project))?;
    Ok(serde_json::to_value(b).unwrap_or(Value::Null))
}

/// The current result, to store as the job's result.
pub fn take_snapshot(project: &Project) -> Result<snapshot::ResultSnapshot, CommandError> {
    check_input(project)?;
    calculating(|| snapshot::take_checked(project))?.map_err(|e| match e {
        snapshot::Refused::OutOfRange(d) => CommandError::out_of_range(d),
        snapshot::Refused::Internal(d) => CommandError::internal(d),
        snapshot::Refused::NotCalculated(detail) => CommandError {
            code: "not_calculated",
            detail,
        },
        snapshot::Refused::NoBuilding => CommandError {
            code: "no_building",
            detail: snapshot::Refused::NoBuilding.to_string(),
        },
        snapshot::Refused::TooComplex => CommandError::refusal(crate::work::Refusal::TooComplex),
        e @ snapshot::Refused::TooLarge(_) => CommandError {
            code: "figures_too_large",
            detail: e.to_string(),
        },
    })
}

/// The roof windows that do not fit their roof face (`edit::check_windows`),
/// `null` when all fit, with the same guards as [`calc`].
pub fn check_windows(project: &Project) -> Result<Value, CommandError> {
    check_input(project)?;
    let bad = calculating(|| crate::edit::check_windows(project).err())?;
    Ok(serde_json::to_value(bad).unwrap_or(Value::Null))
}

/// The first window, chimney or roof opening that the edit from `before`
/// to `after` puts off the roof (`edit::onroof::object_off_roof`), `null`
/// when none, with the same guards as [`calc`]. The editor asks before it
/// stores a placed, moved, copied, turned or typed object.
pub fn object_off_roof(before: &Project, after: &Project) -> Result<Value, CommandError> {
    check_input(before)?;
    check_input(after)?;
    let off = calculating(|| crate::edit::onroof::object_off_roof(Some(before), after))?;
    Ok(serde_json::to_value(off).unwrap_or(Value::Null))
}

/// The roof under dormer `index` (`edit::dormers::host_slope`): height and
/// slope at the middle of its front, `null` off the roof, with the same
/// guards as [`calc`]. The editor's dormer dialog derives its section from it.
pub fn dormer_host(project: &Project, index: usize) -> Result<Value, CommandError> {
    check_input(project)?;
    let host = calculating(|| crate::edit::dormers::host_slope(project, index))?;
    Ok(serde_json::to_value(host).unwrap_or(Value::Null))
}

/// The roof check of `project` for the app ([`crate::roofcheck`]): the
/// calculation, the recorded evidence and the job's `attachments`. The app
/// reads no drawing, so the drawing items answer `cannot_check` /
/// `drawing_not_read_here`. Calculated with the guards of [`calc`]: a job
/// too complex or out of range is a `not_calculated` item, never an error;
/// a panic in the check is one too.
pub fn roof_check(project: &Project, attachments: &[crate::store::Attachment]) -> Value {
    roof_check_listed(project, Some(attachments))
}

/// [`roof_check`] with the job's files as listed, `None` when they could
/// not be listed (`Store::try_attachments` failed, ERR-003).
pub fn roof_check_listed(
    project: &Project,
    attachments: Option<&[crate::store::Attachment]>,
) -> Value {
    use crate::roofcheck::{SheetLines, run_listed};
    const HERE: &str = "drawing_not_read_here";
    let roofs = generate(project);
    let sheets: Vec<_> = crate::roofcheck::drawing::registered_roof_plans(project)
        .into_iter()
        .map(|(i, fit)| (i, fit, SheetLines::Unavailable(HERE)))
        .collect();
    let answer = crate::model::guarded(|| run_listed(project, &roofs, attachments, &sheets, HERE))
        .or_else(|detail| {
            let failed = Err(CommandError::internal(detail));
            crate::model::guarded(|| run_listed(project, &failed, attachments, &[], HERE))
        });
    match answer {
        Ok(a) => serde_json::to_value(a).unwrap_or(Value::Null),
        Err(detail) => serde_json::json!({
            "status": "cannot_check",
            "counts": { "ok": 0, "warning": 0, "cannot_check": 1, "unsure": 0 },
            "checked": { "calculation": false, "evidence": false, "sheets": [] },
            "design_digest": snapshot::input_digest(project),
            "items": [{ "code": "not_calculated", "group": "calc", "status": "cannot_check",
                        "reason": "not_calculated", "detail": detail }],
            "truncated": false,
        }),
    }
}

/// Whether dormer `index` of `project` can be saved as it is
/// (`edit::dormers::check_params` on the roof under its front): `Ok` or the
/// code `dormer_pitch` / `dormer_segments` / `dormer_below_roof` /
/// `dormer_in_tower` with the English reason. The editor's dormer bar and dialog ask it before they
/// store a value, as MCP
/// `add_dormer` / `update_dormer` do (MATH-001, MATH-003).
pub fn check_dormer(project: &Project, index: usize) -> Result<(), CommandError> {
    check_dormer_edit(None, project, index)
}

/// [`check_dormer`] for an edit of the job `before`: a dormer whose overlap
/// with a tower's shaft the job already had, and the edit does not make
/// bigger, is not refused (audit r23 HUNT-2202, owner decision 2).
pub fn check_dormer_edit(
    before: Option<&Project>,
    project: &Project,
    index: usize,
) -> Result<(), CommandError> {
    check_input(project)?;
    if let Some(b) = before {
        check_input(b)?;
    }
    let Some(d) = project.dormers.get(index) else {
        return Err(CommandError::out_of_range(format!(
            "dormer {index} does not exist"
        )));
    };
    let params = crate::edit::dormers::parse_dormer(d);
    // A whole-job calculation, bounded as in `dormer_host` (ARCH-106).
    let host = calculating(|| crate::edit::dormers::host_slope(project, index))?;
    crate::edit::dormers::check_params(&params, host)
        .map_err(|(code, detail)| CommandError { code, detail })?;
    // A dormer running into a tower's shaft is refused (Jakub, 2026-11-30,
    // audit r22 UX-2102), as the save and MCP writes refuse it.
    if let Some((tower, area)) =
        calculating(|| crate::edit::onroof::dormer_into_shaft(before, project, index))?
    {
        return Err(CommandError {
            code: "dormer_in_tower",
            detail: format!(
                "the dormer would run {area:.2} m² into the shaft of tower {tower}; move it or make it narrower"
            ),
        });
    }
    Ok(())
}

/// Where object `it` sits on its roof face (`edit::position::placement`),
/// `None` when it does not exist or stands on no face, with the same guards
/// as [`calc`]: the editor's dormer dialog asks it on every change, so a job
/// too complex to calculate answers `too_complex` instead of keeping a
/// thread busy for minutes (audit 2026-11-24 HUNT-2001). An object that
/// does not exist answers at once, before the roof is calculated.
pub fn item_placement(
    project: &Project,
    it: crate::edit::transform::ItemRef,
) -> Result<Option<crate::edit::position::Placement>, CommandError> {
    check_input(project)?;
    if crate::edit::position::check_item(project, it).is_err() {
        return Ok(None);
    }
    calculating(|| crate::edit::position::placement(project, it))
}

/// The editor's distance fields (`edit::position::place`, MCP `place_item`):
/// `project` with object `it` moved to the distances given, `refused` with
/// the reason, with the guards of [`calc`] (HUNT-2001). The arguments are
/// checked before the roof is calculated; the project is changed only when
/// the move succeeds.
pub fn place_item(
    project: &Project,
    it: crate::edit::transform::ItemRef,
    from_eave: Option<f64>,
    from_left: Option<f64>,
    from_right: Option<f64>,
) -> Result<Project, CommandError> {
    check_input(project)?;
    crate::edit::position::check_place(project, it, from_eave, from_left, from_right)
        .map_err(refused)?;
    let mut moved = project.clone();
    calculating(|| crate::edit::position::place(&mut moved, it, from_eave, from_left, from_right))?
        .map_err(refused)?;
    Ok(moved)
}

/// A request the edit operation refused or found no solution for: the UI
/// shows its own message, `detail` is the English reason.
fn refused(detail: String) -> CommandError {
    CommandError {
        code: "refused",
        detail,
    }
}

/// What the calculation dialog shows of a helper: the new values by wall
/// (only the fields that differ from the walls now), whether the values give
/// the walls' current state, and the intermediate figures.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HelperPreview {
    pub patches: crate::edit::Patches,
    /// The helper found values and they equal what the walls have now.
    pub unchanged: bool,
    #[serde(flatten)]
    pub out: crate::edit::helper::HelperOut,
}

/// What the calculation dialog needs to know about a wall
/// (`edit::helper::context`), with the same guards as [`calc`].
pub fn roof_helper_context(
    project: &Project,
    part: usize,
    edge: usize,
    with_points: bool,
) -> Result<Value, CommandError> {
    check_input(project)?;
    let c = calculating(|| crate::edit::helper::context(project, part, edge, with_points))?
        .map_err(refused)?;
    Ok(serde_json::to_value(c).unwrap_or(Value::Null))
}

/// The helper's result for the dialog's live figures
/// (`edit::helper::preview`); nothing is changed. A request without a
/// solution is `refused` with the reason.
pub fn roof_helper_preview(
    project: &Project,
    part: usize,
    edge: usize,
    req: &crate::edit::helper::HelperRequest,
) -> Result<Value, CommandError> {
    check_input(project)?;
    let r = calculating(|| {
        let mut out = crate::edit::helper::preview(project, part, edge, req)?;
        let raw = std::mem::take(&mut out.patches);
        let patches = project
            .parts
            .get(part)
            .map(|p| crate::edit::helper::changes_of(&p.edges, &raw))
            .unwrap_or_default();
        let unchanged = !raw.is_empty() && patches.is_empty();
        Ok::<_, String>(HelperPreview {
            patches,
            unchanged,
            out,
        })
    })?
    .map_err(refused)?;
    Ok(serde_json::to_value(r).unwrap_or(Value::Null))
}

/// The dialog's OK: the project with the helper's values applied
/// (`edit::helper::apply`, as MCP `roof_helper` with `apply`). The result is
/// checked against the input limits before it goes back.
pub fn roof_helper_apply(
    project: &Project,
    part: usize,
    edge: usize,
    req: &crate::edit::helper::HelperRequest,
) -> Result<Project, CommandError> {
    check_input(project)?;
    let mut next = project.clone();
    crate::model::guarded(|| crate::edit::helper::apply(&mut next, part, edge, req))
        .map_err(CommandError::internal)?
        .map_err(refused)?;
    check_input(&next)?;
    Ok(next)
}

/// The round-roof dialog's figures for the values typed in
/// (`edit::round::arc_for`): the arc (`null` when the value is out of range
/// for the span), DACAD's
/// default arc for the same span, overhang and eave height (what a new mode
/// starts from), and the smallest radius.
pub fn round_arc(input: &crate::edit::round::ArcInput) -> Result<Value, CommandError> {
    use crate::edit::round::{ArcInput, ArcMode, arc_for, min_radius};
    let bounded = |v: f64| v.is_finite() && v.abs() <= crate::model::MAX_COORD;
    if !(bounded(input.span) && bounded(input.overhang) && bounded(input.eave_height)) {
        return Err(CommandError::out_of_range(
            "span, overhang or eave height out of range".into(),
        ));
    }
    let (arc, default) = crate::model::guarded(|| {
        let default = ArcInput {
            segments: 0,
            mode: ArcMode::Default,
            value: 0.0,
            ..*input
        };
        (arc_for(input), arc_for(&default))
    })
    .map_err(CommandError::internal)?;
    Ok(serde_json::json!({
        "arc": arc,
        "default_arc": default,
        "min_radius": min_radius(input.span, input.overhang),
    }))
}

/// An editor operation on shapes alone (no roof to calculate): what the
/// object bar and the plan tools ask the core for. The same functions back
/// the MCP tools `update_opening`, `set_openings` and the face area in
/// `get_project`.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GeometryRequest {
    /// The corners of a chimney or roof opening stretched and turned so that
    /// their box becomes `to` (`edit::openings::reshape_opening`).
    ReshapeOpening {
        corners: Vec<crate::geom::Point2>,
        to: crate::edit::openings::OpeningBox,
    },
    /// A rectangular chimney from a corner, size and rotation
    /// (`edit::probe::chimney_from_rect`).
    ChimneyFromRect {
        x: f64,
        y: f64,
        width: f64,
        depth: f64,
        rotation_deg: f64,
        height: f64,
    },
    /// The sloped area of a hand-drawn face (`ManualFace::area`).
    FaceArea { face: crate::model::ManualFace },
    /// Whether a new hand-drawn face may be added (`edit::check_manual_face`):
    /// `{ "refused": null }`, or the reason's code (`face_corners`,
    /// `pitch_range`, `face_crosses`), which the editor localizes.
    CheckFace { face: crate::model::ManualFace },
    /// The corners of a regular polygon (`edit::transform::regular_polygon`).
    RegularPolygon {
        centre: crate::geom::Point2,
        sides: usize,
        side: f64,
        #[serde(default)]
        rotation_deg: f64,
    },
    /// Corner `vertex` of a part dropped onto its neighbour merges into it
    /// (`edit::corners::merge_dropped_corner`): `{part, merged}`.
    MergeDroppedCorner {
        part: crate::model::RoofPart,
        vertex: usize,
    },
    /// A drawn footprint without repeated corners
    /// (`edit::corners::without_repeats`): `{points}`.
    WithoutRepeats { points: Vec<crate::geom::Point2> },
    /// Wall `edge` of a part set to `length` m with the outline's angles
    /// kept (`edit::corners::set_wall_length`): `{part}`; `refused` for a
    /// wall that does not exist or is a direction change.
    SetWallLength {
        part: crate::model::RoofPart,
        edge: usize,
        length: f64,
    },
    /// The centre of a part's wall outline, the default pivot
    /// (`edit::transform::part_centre`).
    PartCentre { part: crate::model::RoofPart },
    /// The arc wall `edge` belongs to (`edit::arcs::arc_run`): `{run}`,
    /// `null` when it is no part of one.
    ArcRun {
        part: crate::model::RoofPart,
        edge: usize,
    },
    /// The rise that gives tier `tier` of `tower` the pitch `pitch_deg`
    /// (`edit::towers::rise_for_pitch`, the tower dialog's pitch column,
    /// MCP `set_tower` a tier's `pitch_deg`): `{rise}`; `refused` with
    /// `tower_tier_pitch` when no rise gives it.
    TowerTierRise {
        tower: crate::tower::Tower,
        tier: usize,
        pitch_deg: f64,
    },
    /// What deleting part `part` would remove ([`towers_removed_by`]):
    /// `{towers_removed, removed, objects_by_plan}`.
    TowersRemovedBy { project: Box<Project>, part: usize },
    /// `part` moved so that the lowest x and y of its corners land on
    /// those of `old` (`edit::transform::put_in_place_of`): where the
    /// editor's "Replace the selected building" and MCP `add_shape_part`
    /// with `replace_part` put the new roof (review ARCH-002): `{part}`.
    PutInPlaceOf {
        part: crate::model::RoofPart,
        old: crate::model::RoofPart,
    },
}

/// Answers a [`GeometryRequest`]: `{corners}`, a chimney `{corners, height}`
/// or `{area}`. Sizes and coordinates are checked first; a request the
/// operation cannot do is `refused` with its reason.
pub fn item_geometry(req: &GeometryRequest) -> Result<Value, CommandError> {
    use crate::model::{MAX_COORD, MAX_PART_WALLS};
    let in_range = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
    let points_ok = |pts: &[crate::geom::Point2]| {
        pts.len() <= MAX_PART_WALLS && pts.iter().all(|p| in_range(p.x) && in_range(p.y))
    };
    let bad = || {
        CommandError::out_of_range("a coordinate or the number of corners is out of range".into())
    };
    match req {
        GeometryRequest::ReshapeOpening { corners, to } => {
            if !points_ok(corners) {
                return Err(bad());
            }
            let c = crate::edit::openings::reshape_opening(corners, to).map_err(refused)?;
            Ok(serde_json::json!({ "corners": c }))
        }
        GeometryRequest::ChimneyFromRect {
            x,
            y,
            width,
            depth,
            rotation_deg,
            height,
        } => {
            if ![x, y, width, depth, rotation_deg, height]
                .into_iter()
                .all(|v| in_range(*v))
            {
                return Err(bad());
            }
            let c = crate::edit::probe::chimney_from_rect(
                *x,
                *y,
                *width,
                *depth,
                *rotation_deg,
                *height,
            );
            Ok(serde_json::to_value(c).unwrap_or(Value::Null))
        }
        GeometryRequest::RegularPolygon {
            centre,
            sides,
            side,
            rotation_deg,
        } => {
            if !points_ok(&[*centre]) || !in_range(*side) || !in_range(*rotation_deg) {
                return Err(bad());
            }
            if !(3..=crate::edit::transform::MAX_POLYGON_SIDES).contains(sides) {
                return Err(refused(format!(
                    "a regular polygon has 3 to {} sides",
                    crate::edit::transform::MAX_POLYGON_SIDES
                )));
            }
            let pts =
                crate::edit::transform::regular_polygon(*centre, *sides, *side, *rotation_deg);
            Ok(serde_json::json!({ "corners": pts }))
        }
        GeometryRequest::MergeDroppedCorner { part, vertex } => {
            let pts = part.outline();
            if !points_ok(&pts) {
                return Err(bad());
            }
            let mut part = part.clone();
            let merged = crate::edit::corners::merge_dropped_corner(&mut part.edges, *vertex);
            Ok(serde_json::json!({ "part": part, "merged": merged }))
        }
        GeometryRequest::SetWallLength { part, edge, length } => {
            let pts = part.outline();
            if !points_ok(&pts) || !in_range(*length) {
                return Err(bad());
            }
            let mut part = part.clone();
            if !crate::edit::corners::set_wall_length(&mut part.edges, *edge, *length) {
                return Err(refused(
                    "the wall does not exist, is a direction change or the length is not positive"
                        .into(),
                ));
            }
            if !points_ok(&part.outline()) {
                return Err(bad());
            }
            Ok(serde_json::json!({ "part": part }))
        }
        GeometryRequest::WithoutRepeats { points } => {
            if !points_ok(points) {
                return Err(bad());
            }
            Ok(serde_json::json!({ "points": crate::edit::corners::without_repeats(points) }))
        }
        GeometryRequest::TowerTierRise {
            tower,
            tier,
            pitch_deg,
        } => {
            let top = tower.tiers.get(*tier).map(|t| t.top_width);
            let (Some(bottom), Some(top)) =
                (crate::edit::towers::tier_bottom_width(tower, *tier), top)
            else {
                return Err(refused(format!(
                    "tier {tier} does not exist ({})",
                    crate::edit::towers::TOWER_TIER_PITCH
                )));
            };
            if ![bottom, top, *pitch_deg].into_iter().all(in_range) {
                return Err(bad());
            }
            let rise =
                crate::edit::towers::rise_for_pitch(bottom, top, *pitch_deg).map_err(refused)?;
            Ok(serde_json::json!({ "rise": rise }))
        }
        GeometryRequest::TowersRemovedBy { project, part } => towers_removed_by(project, *part),
        GeometryRequest::PutInPlaceOf { part, old } => {
            if !points_ok(&part.outline()) || !points_ok(&old.outline()) {
                return Err(bad());
            }
            let mut part = part.clone();
            crate::edit::transform::put_in_place_of(&mut part, old);
            if !points_ok(&part.outline()) {
                return Err(bad());
            }
            Ok(serde_json::json!({ "part": part }))
        }
        GeometryRequest::ArcRun { part, edge } => {
            let pts = part.outline();
            if !points_ok(&pts) {
                return Err(bad());
            }
            // With the sharp corner a rounded corner replaced, so the editor
            // offers "Remove the rounding" and "Change the radius" for it
            // (audit r3 UX-004).
            let (run, corner) = crate::model::guarded(|| {
                let run = crate::edit::arcs::arc_run(part, *edge);
                let corner = run
                    .as_ref()
                    .and_then(|r| crate::edit::arcs::rounded_corner(part, r));
                (run, corner)
            })
            .map_err(CommandError::internal)?;
            // A rounded corner's radius, the "Change the radius" dialog's
            // start: its corners lie on the circle (`round_corner`), so the
            // circle through its first, middle and last corner.
            let radius = match (&run, corner) {
                (Some(r), Some(_)) if !pts.is_empty() => {
                    let n = pts.len();
                    let (a, b, c) = (
                        pts[r.start % n],
                        pts[(r.start + r.walls / 2) % n],
                        pts[(r.start + r.walls) % n],
                    );
                    let area2 = ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs();
                    let v = a.distance(b) * b.distance(c) * c.distance(a) / (2.0 * area2);
                    (v.is_finite() && v > 0.0 && v <= crate::model::MAX_COORD)
                        .then(|| crate::edit::round_to(v, 3))
                }
                _ => None,
            };
            Ok(serde_json::json!({ "run": run, "corner": corner, "radius": radius }))
        }
        GeometryRequest::PartCentre { part } => {
            let pts = part.outline();
            if !points_ok(&pts) {
                return Err(bad());
            }
            Ok(serde_json::json!({ "centre": crate::edit::transform::part_centre(part) }))
        }
        GeometryRequest::FaceArea { face } => {
            if !points_ok(&face.points) || !face.pitch_deg.is_finite() {
                return Err(bad());
            }
            Ok(serde_json::json!({ "area": face.area() }))
        }
        GeometryRequest::CheckFace { face } => {
            if !points_ok(&face.points) || !face.pitch_deg.is_finite() {
                return Err(bad());
            }
            let refused = crate::edit::check_manual_face(face)
                .err()
                .map(|(code, _)| code);
            Ok(serde_json::json!({ "refused": refused }))
        }
    }
}

/// The part's move, rotation, mirror or copies, with everything lying on it
/// (`edit::transform::transform_part`, the MCP tool `transform_part`): the
/// project afterwards and the indices of the moved or new parts. The result
/// is checked against the input limits (copies add parts and objects).
pub fn transform_part(
    project: &Project,
    part: usize,
    map: crate::edit::transform::PlanMap,
    copies: u32,
) -> Result<Value, CommandError> {
    use crate::edit::transform::{MAX_COPIES, transform_part_judged};
    check_input(project)?;
    if part >= project.parts.len() {
        return Err(refused(format!("part {part} does not exist")));
    }
    if copies > MAX_COPIES {
        return Err(refused(format!("at most {MAX_COPIES} copies")));
    }
    // With objects in the job the edit calculates the roof (which objects
    // lie on the building, a mirror's window directions): inside the work
    // bound (review ARCH-001). On a job too complex to calculate a move or
    // turn takes the objects by the plan and says so; a mirror is refused,
    // as it cannot turn a window over without its face.
    let (next, parts, by_plan) = match crate::work::calculate(|| {
        let mut next = project.clone();
        let bare = if objects_of(project) == 0 {
            Vec::new()
        } else {
            crate::edit::position::bare_roof(project)
        };
        let (parts, by_plan) = transform_part_judged(&mut next, part, map, copies, &bare);
        (next, parts, by_plan)
    }) {
        Ok(done) => done,
        Err(crate::work::Refusal::TooComplex) if !map.flips() => {
            let mut next = project.clone();
            let (parts, by_plan) =
                crate::model::guarded(|| transform_part_judged(&mut next, part, map, copies, &[]))
                    .map_err(CommandError::internal)?;
            (next, parts, by_plan)
        }
        Err(r) => return Err(CommandError::refusal(r)),
    };
    // Copies over the towers' limits are refused as set_tower refuses them.
    crate::edit::towers::check_tower_counts(&next).map_err(refused)?;
    check_input(&next)?;
    // The save's own rule (audit r24 ERR-2301): a building moved, turned or
    // copied with its tower onto another building's chimney, window,
    // opening or dormer is refused here with the save's answer, before
    // the editor takes the job over and every later save fails. A job too
    // complex to calculate skips it, as the save does.
    check_write(Some(project), &next)?;
    Ok(serde_json::json!({
        "project": next,
        "parts": parts,
        "objects_by_plan": by_plan,
    }))
}

/// What deleting buildings `parts` removes with them
/// (`edit::transform::removal_judged`), calculated inside the work
/// bound (review ARCH-001, ERR-002). On a job too complex to calculate the
/// objects are judged by the plan alone (a window by its corner, any other
/// object by its centre, within the eave outline of a deleted building and
/// of no other), so a building can always be deleted; the flag is true
/// whenever the plan decided because the roof could not be calculated,
/// whatever the reason (review fix80 "To check"). A part that does not exist is
/// `refused` before anything is calculated.
fn removal(
    project: &Project,
    parts: &[usize],
) -> Result<(crate::edit::transform::Removal, bool), CommandError> {
    use crate::edit::transform::removal_judged;
    if let Some(p) = parts.iter().find(|&&p| p >= project.parts.len()) {
        return Err(refused(format!("part {p} does not exist")));
    }
    match crate::work::calculate(|| {
        let bare = if objects_of(project) == 0 {
            Vec::new()
        } else {
            crate::edit::position::bare_roof(project)
        };
        removal_judged(project, parts, &bare)
    }) {
        Ok(r) => r.map_err(refused),
        Err(crate::work::Refusal::TooComplex) => {
            crate::model::guarded(|| removal_judged(project, parts, &[]))
                .map_err(CommandError::internal)?
                .map_err(refused)
        }
        Err(crate::work::Refusal::Failed(d)) => Err(CommandError::internal(d)),
    }
}

/// The dormers, chimneys, roof windows and roof openings of the job: the
/// objects a building's edit judges by the roof.
fn objects_of(project: &Project) -> usize {
    project.dormers.len()
        + project.chimneys.len()
        + project.windows.len()
        + project.roof_openings.len()
}

/// Wall `edge` of part `part` moved parallel by `dist` m outward, its
/// neighbours stretched to meet it (`edit::transform::offset_wall`); `refused`
/// where a neighbour runs parallel.
pub fn offset_wall(
    project: &Project,
    part: usize,
    edge: usize,
    dist: f64,
) -> Result<Project, CommandError> {
    check_input(project)?;
    if !dist.is_finite() || dist.abs() > crate::model::MAX_COORD {
        return Err(CommandError::out_of_range(
            "the distance is out of range".into(),
        ));
    }
    let mut next = project.clone();
    let done = crate::model::guarded(|| {
        next.parts
            .get_mut(part)
            .is_some_and(|p| crate::edit::transform::offset_wall(p, edge, dist))
    })
    .map_err(CommandError::internal)?;
    if !done {
        return Err(refused(
            "no corner can be found: the wall does not exist or a neighbour runs parallel to it"
                .into(),
        ));
    }
    check_input(&next)?;
    Ok(next)
}

/// The tower dialog's OK: tower `index` replaced, or `tower` added
/// (`edit::towers::set_tower`, the MCP tool set_tower); a tower with
/// problems is `refused` with the first one.
pub fn set_tower(
    project: &Project,
    index: Option<usize>,
    tower: crate::tower::Tower,
) -> Result<Value, CommandError> {
    check_input(project)?;
    let mut next = project.clone();
    let i = crate::model::guarded(|| crate::edit::towers::set_tower(&mut next, index, tower))
        .map_err(CommandError::internal)?
        .map_err(refused)?;
    check_input(&next)?;
    // A tower set over a chimney, window, opening or dormer of the job is
    // refused (owner decision 1 of audit r23), before anything is stored,
    // as the save and MCP set_tower refuse it; a job too complex to
    // calculate skips the rule, as the save does.
    let over =
        match crate::work::calculate(|| crate::edit::onroof::object_off_roof(Some(project), &next))
        {
            Ok(o) => o,
            Err(crate::work::Refusal::TooComplex) => None,
            Err(crate::work::Refusal::Failed(d)) => return Err(CommandError::internal(d)),
        };
    if let Some(off) = over.filter(|o| o.by_tower) {
        return Err(CommandError {
            code: "tower_over_object",
            detail: crate::edit::onroof::off_roof_message(&off),
        });
    }
    Ok(serde_json::json!({ "project": next, "index": i }))
}

/// A new tower from a preset (`edit::towers::preset`), for the tower
/// dialog's start and its preset buttons; a preset whose tiers do not fit
/// the tower's limits at that width is `refused` with the problem's code,
/// as `tower_preview` refuses it (audit r2 ERR-004).
pub fn tower_preset(
    kind: crate::edit::towers::TowerPreset,
    center: crate::geom::Point2,
    width: f64,
    base_height: f64,
) -> Result<crate::tower::Tower, CommandError> {
    let t = crate::edit::towers::preset(kind, center, width, base_height);
    if let Some((code, msg)) = t.problems().first() {
        return Err(refused(format!("{msg} ({code})")));
    }
    Ok(t)
}

/// The editor's "Delete building" (`edit::transform::apply_removal`, MCP
/// `delete_items` of a part): the project without part `part`, the towers
/// standing on it and the dormers, chimneys, roof windows and openings on
/// its roof; `towers_removed` the indices those towers had, `removed`
/// everything that went with it (`edit::transform::Removal`) and
/// `objects_by_plan` true when the roof could not be calculated and the
/// plan decided for an object ([`removal`]).
pub fn delete_part(project: &Project, part: usize) -> Result<Value, CommandError> {
    check_input(project)?;
    let (removed, by_plan) = removal(project, &[part])?;
    let mut next = project.clone();
    crate::model::guarded(|| crate::edit::transform::apply_removal(&mut next, &[part], &removed))
        .map_err(CommandError::internal)?
        .map_err(refused)?;
    check_input(&next)?;
    Ok(serde_json::json!({
        "project": next,
        "towers_removed": removed.towers,
        "removed": removed,
        "objects_by_plan": by_plan,
    }))
}

/// What [`delete_part`] would remove with part `part`, the job left as it
/// is (`edit::transform::removed_by_delete`): what the editor's "Delete
/// building" question names (audit r3 ARCH-003, toolbar check C2).
/// `{towers_removed, removed, objects_by_plan}` as [`delete_part`] gives
/// them; `refused` for a part the job does not have.
pub fn towers_removed_by(project: &Project, part: usize) -> Result<Value, CommandError> {
    check_input(project)?;
    let (removed, by_plan) = removal(project, &[part])?;
    Ok(serde_json::json!({
        "towers_removed": removed.towers,
        "removed": removed,
        "objects_by_plan": by_plan,
    }))
}

/// The editor's "Replace the selected building" (`edit::transform::
/// replace_part`, MCP `create_standard_roof` with `replace_part`): part
/// `part` replaced by `new`, the towers that stood on it and stand on no
/// building now removed; and the indices those towers had.
pub fn replace_part(
    project: &Project,
    part: usize,
    new: crate::model::RoofPart,
) -> Result<Value, CommandError> {
    check_input(project)?;
    let mut next = project.clone();
    let towers =
        crate::model::guarded(|| crate::edit::transform::replace_part(&mut next, part, new))
            .map_err(CommandError::internal)?
            .map_err(refused)?;
    check_input(&next)?;
    Ok(serde_json::json!({ "project": next, "towers_removed": towers }))
}

/// A tower's roof as the dialog previews it (areas, lines, rings), or
/// `refused` with its first problem.
pub fn tower_preview(tower: &crate::tower::Tower) -> Result<Value, CommandError> {
    if let Some((code, msg)) = tower.problems().first() {
        return Err(refused(format!("{msg} ({code})")));
    }
    let r = crate::model::guarded(|| tower.calculate())
        .map_err(CommandError::internal)?
        .ok_or_else(|| {
            refused(format!(
                "the tower cannot be calculated ({})",
                crate::edit::towers::TOWER_NOT_CALCULATED
            ))
        })?;
    Ok(serde_json::json!({
        "result": r,
        "roof_area": r.roof_area(),
        "wall_area": r.wall_area(),
    }))
}

/// A curved wall operation of the plan: `round_corner` (radius),
/// `bend_wall` (bulge), `straighten_arc` or `reshape_arc` on part `part`
/// (`edit::arcs`, the MCP tool edit_walls' operations of the same names).
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ArcEdit {
    RoundCorner {
        index: usize,
        radius: f64,
        #[serde(default)]
        segments: Option<usize>,
    },
    BendWall {
        index: usize,
        bulge: f64,
        #[serde(default)]
        segments: Option<usize>,
    },
    /// The arc wall `index` belongs to made one straight wall again
    /// (`edit::arcs::straighten`, audit r2 UX-007).
    StraightenArc { index: usize },
    /// The arc wall `index` belongs to rebuilt on its chord with a new bend
    /// (`edit::arcs::reshape`).
    ReshapeArc {
        index: usize,
        bulge: f64,
        #[serde(default)]
        segments: Option<usize>,
    },
    /// The rounded corner wall `index` belongs to given a new radius
    /// (`edit::arcs::change_corner_radius`, audit r3 UX-004).
    ChangeCornerRadius {
        index: usize,
        radius: f64,
        #[serde(default)]
        segments: Option<usize>,
    },
}

/// Applies `edit` to part `part`; `refused` with the reason when the arc
/// does not fit or the outline would cross itself.
pub fn arc_edit(project: &Project, part: usize, edit: ArcEdit) -> Result<Project, CommandError> {
    check_input(project)?;
    let mut next = project.clone();
    let done = crate::model::guarded(|| {
        let Some(p) = next.parts.get_mut(part) else {
            return Err(format!(
                "part {part} does not exist ({})",
                crate::edit::arcs::ARC_NO_PART
            ));
        };
        match edit {
            ArcEdit::RoundCorner {
                index,
                radius,
                segments,
            } => crate::edit::arcs::round_corner(p, index, radius, segments),
            ArcEdit::BendWall {
                index,
                bulge,
                segments,
            } => crate::edit::arcs::bend_wall(p, index, bulge, segments),
            ArcEdit::StraightenArc { index } => crate::edit::arcs::straighten(p, index),
            ArcEdit::ReshapeArc {
                index,
                bulge,
                segments,
            } => crate::edit::arcs::reshape(p, index, bulge, segments).map(|(_, n)| n),
            ArcEdit::ChangeCornerRadius {
                index,
                radius,
                segments,
            } => {
                crate::edit::arcs::change_corner_radius(p, index, radius, segments).map(|(_, n)| n)
            }
        }
    })
    .map_err(CommandError::internal)?;
    done.map_err(refused)?;
    if let Some(e) = crate::edit::arcs::outline_spoiled(project, &next) {
        return Err(refused(e));
    }
    check_input(&next)?;
    Ok(next)
}

/// The wall rules of a write (`edit::wallrules`, audit r25 design a): no
/// wall breaks a rule it did not break in `before` (a pitch break on a
/// plain gable, below the eave or the half-hip, two at one height, a
/// half-hip below the eave). `known`: walls that count as the job's own
/// (the states Undo and Redo put back). Pure, no calculation. The refusal
/// is `wall_rule` with the English text; [`wall_refusal`] gives the wall.
pub fn check_walls(
    before: Option<&Project>,
    after: &Project,
    known: &[crate::model::EdgeDef],
) -> Result<(), CommandError> {
    match crate::edit::wallrules::first_new_wall_break(before, after, known) {
        Some(r) => Err(CommandError {
            code: "wall_rule",
            detail: r.text(after),
        }),
        None => Ok(()),
    }
}

/// The wall rule `after` newly breaks against `before`, for the editor to
/// name the wall before it changes anything (Tauri `check_wall_rules`: the
/// wall bar's "apply height and overhang to all", audit r25 HUNT-2402), as
/// `{owner: "part" | "dormer", index, edge, code}`; `null` when the change
/// keeps every rule. Checked within the limits; no calculation.
pub fn check_wall_rules(before: &Project, after: &Project) -> Result<Value, CommandError> {
    check_input(before)?;
    check_input(after)?;
    let r = crate::edit::wallrules::first_new_wall_break(Some(before), after, &[]);
    Ok(serde_json::to_value(r).unwrap_or(Value::Null))
}

/// The checks of a save from the editor (HUNTC-003): the limits, the wall
/// rules ([`check_walls`], [`check_wall_rules`]), and no roof
/// window the write makes unusable or larger than its face
/// (`edit::check_windows_write`), and no window, chimney or roof opening the
/// write puts off the roof (`edit::onroof`); `before` is the job as it was.
pub fn check_write(before: Option<&Project>, after: &Project) -> Result<(), CommandError> {
    check_write_with(before, before, after, &[])
}

/// [`check_write`]; the wall rules judge against `walls_before` and
/// `known_walls`, the object rules against `before`.
fn check_write_with(
    walls_before: Option<&Project>,
    before: Option<&Project>,
    after: &Project,
    known_walls: &[crate::model::EdgeDef],
) -> Result<(), CommandError> {
    // The towers' limits with their own codes (a tower duplicated in the
    // editor), still `too_many` as the general count limit.
    crate::edit::towers::check_tower_counts(after).map_err(|detail| CommandError {
        code: "too_many",
        detail,
    })?;
    check_input(after)?;
    check_walls(walls_before, after, known_walls)?;
    // The rules calculate the roof: inside the work bound, and a job too
    // complex to calculate skips them, as MCP `commit` does (ERR-003).
    match crate::work::calculate(|| crate::edit::check_object_write(before, after)) {
        Ok(r) => r.map_err(CommandError::out_of_range),
        Err(crate::work::Refusal::TooComplex) => Ok(()),
        Err(crate::work::Refusal::Failed(d)) => Err(CommandError::internal(d)),
    }
}

/// Windows, chimneys, roof openings, dormers and towers of a state the
/// editor put back with Undo or Redo: the job's own earlier state, not a
/// new placement, so a save does not judge them against the roof or the
/// towers' shafts again (review 2026-11-28 ERR-001; a job saved before the
/// on-roof rule may hold such an object; audit r23 ARCH-2201: Undo is
/// never refused, also for a dormer under a tower).
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct RestoredObjects {
    pub windows: Vec<crate::model::RoofWindow>,
    pub chimneys: Vec<crate::model::Chimney>,
    pub roof_openings: Vec<crate::model::Chimney>,
    pub dormers: Vec<crate::model::Dormer>,
    pub towers: Vec<crate::tower::Tower>,
    /// The buildings of those states: their walls count as the job's own
    /// for the wall rules (`edit::wallrules`, audit r25).
    pub parts: Vec<crate::model::RoofPart>,
}

/// [`check_write`] for a save of the editor after Undo or Redo: the objects
/// in `restored` count as already there in `before` (only the on-roof rule
/// looks at them, by their place). A change made to such an object after the
/// restore is a new place and is judged as always. Not for MCP writes.
pub fn check_write_restoring(
    before: Option<&Project>,
    after: &Project,
    restored: &RestoredObjects,
) -> Result<(), CommandError> {
    let Some(before) = before else {
        return check_write(None, after);
    };
    // A wall Undo or Redo put back is the job's own too.
    let walls: Vec<crate::model::EdgeDef> = (restored.parts.iter().flat_map(|p| &p.edges))
        .chain(restored.dormers.iter().flat_map(|d| &d.edges))
        .cloned()
        .collect();
    let mut known = before.clone();
    known.windows.extend(restored.windows.iter().cloned());
    known.chimneys.extend(restored.chimneys.iter().cloned());
    known
        .roof_openings
        .extend(restored.roof_openings.iter().cloned());
    known.dormers.extend(restored.dormers.iter().cloned());
    known.towers.extend(restored.towers.iter().cloned());
    check_write_with(Some(before), Some(&known), after, &walls)
}

/// The values of a new job or standard roof (`edit::check_new_wall`,
/// `edit::check_job_name`) as a command error (ARCH-007, UI-010).
pub fn check_new_roof(
    name: Option<&str>,
    pitch_deg: f64,
    eave_height: f64,
    overhang: f64,
) -> Result<(), CommandError> {
    if let Some(n) = name {
        crate::edit::check_job_name(n).map_err(CommandError::out_of_range)?;
    }
    crate::edit::check_new_wall(pitch_deg, eave_height, overhang)
        .map_err(CommandError::out_of_range)
}

/// [`check_new_roof`] plus the standard-roof form's bounds of length and
/// width (`edit::check_standard_size`), for the app's `create_standard` and
/// `standard_part` as for MCP `create_standard_roof` (ARCH-001).
pub fn check_standard_roof(
    name: Option<&str>,
    length: f64,
    width: f64,
    pitch_deg: f64,
    eave_height: f64,
    overhang: f64,
) -> Result<(), CommandError> {
    check_new_roof(name, pitch_deg, eave_height, overhang)?;
    crate::edit::check_standard_size(length, width).map_err(CommandError::out_of_range)
}

/// The Export dialog's list, sheet and summary (`export::preview`) with the
/// guards of [`calc`]; `line_names` label the sheet's line codes.
pub fn export_preview(
    project: &Project,
    title: String,
    stamp: String,
    line_names: &std::collections::BTreeMap<String, String>,
) -> Result<Value, CommandError> {
    check_input(project)?;
    let opts = crate::export::ListOptions::new(title, stamp);
    let p = crate::export::preview(project, &opts, line_names).map_err(CommandError::refusal)?;
    Ok(serde_json::to_value(p).unwrap_or(Value::Null))
}

/// [`Project::check_input`] as a command error, with its code.
pub fn check_input(project: &Project) -> Result<(), CommandError> {
    project.check_input().map_err(CommandError::input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point2;

    /// Audit r25 HUNT-2402 (owner decision 1): the eave raised over a
    /// wall's pitch break, as "apply height and overhang to all" did, is
    /// refused on the app's save and by `wall_refusal`, naming the wall; a
    /// break the file already had below the eave saves around it, also
    /// after Undo put it back.
    #[test]
    fn a_save_that_puts_a_break_below_the_eave_is_refused() {
        use crate::model::PitchBreak;
        let mut before = crate::examples::find("hip").unwrap().project();
        before.parts[0].edges[0].breaks = vec![PitchBreak {
            height: 4.0,
            pitch_deg: 20.0,
        }];
        let mut after = before.clone();
        for e in &mut after.parts[0].edges {
            e.eave_height = 5.0;
        }
        let e = check_write(Some(&before), &after).unwrap_err();
        assert_eq!(e.code, "wall_rule");
        assert_eq!(
            e.detail,
            "edge 0: break_below_eave: pitch break lies at or below the eave"
        );
        let r = check_wall_rules(&before, &after).unwrap();
        assert_eq!(
            r,
            serde_json::json!({ "owner": "part", "index": 0, "edge": 0, "code": "break_below_eave" })
        );
        let mut fine = before.clone();
        fine.parts[0].edges[1].eave_height = 3.5;
        assert_eq!(check_wall_rules(&before, &fine).unwrap(), Value::Null);
        // Stored: an unrelated edit saves.
        let mut later = after.clone();
        later.parts[0].edges[2].material = 2;
        check_write(Some(&after), &later).unwrap();
        // Restored by Undo onto a version without it: saves too.
        let restored = RestoredObjects {
            parts: after.parts.clone(),
            ..Default::default()
        };
        assert!(check_write_restoring(Some(&before), &after, &RestoredObjects::default()).is_err());
        check_write_restoring(Some(&before), &after, &restored).unwrap();
    }

    /// Audit r2 ERR-004: a preset whose tiers the tower's limits refuse at
    /// that width is refused with the problem's code, not answered as a
    /// value out of the file's range.
    #[test]
    fn a_preset_that_does_not_fit_is_refused_with_its_code() {
        use crate::edit::towers::TowerPreset;
        let e = tower_preset(
            TowerPreset::Octagon,
            crate::geom::Point2::new(0.0, 0.0),
            70.0,
            10.0,
        )
        .unwrap_err();
        assert_eq!(e.code, "refused", "{e:?}");
        assert!(e.detail.ends_with("(tower_tier_size)"), "{e:?}");
    }

    /// Audit r2 UX-003: deleting or replacing a building through the
    /// commands takes its towers with it and says which.
    #[test]
    fn deleting_a_building_through_the_command_removes_its_tower() {
        let mut p = hip();
        let c = p.parts[0].outline()[0];
        p.towers.push(crate::tower::Tower::pyramid(
            crate::geom::Point2::new(c.x + 1.5, c.y + 1.5),
            1.0,
            8.0,
            1.0,
        ));
        let v = delete_part(&p, 0).unwrap();
        assert_eq!(v["towers_removed"], serde_json::json!([0]));
        assert_eq!(v["project"]["parts"].as_array().unwrap().len(), 0);
        assert!(v["project"].get("towers").is_none(), "{}", v["project"]);
        assert_eq!(delete_part(&p, 3).unwrap_err().code, "refused");
        let mut far = p.parts[0].clone();
        for e in &mut far.edges {
            e.start.x += 100.0;
        }
        let v = replace_part(&p, 0, far).unwrap();
        assert_eq!(v["towers_removed"], serde_json::json!([0]));
    }

    /// Toolbar check C2: the question and the delete name the same
    /// objects, and the delete removes the window on the building's roof.
    #[test]
    fn deleting_a_building_through_the_command_removes_its_window() {
        let mut p = hip();
        let c = p.parts[0].outline()[0];
        p.windows.push(crate::model::RoofWindow {
            x: c.x + 2.0,
            y: c.y + 1.0,
            width: 0.78,
            height: 1.18,
        });
        let asked = towers_removed_by(&p, 0).unwrap();
        assert_eq!(asked["removed"]["windows"], serde_json::json!([0]));
        let v = delete_part(&p, 0).unwrap();
        assert_eq!(v["removed"], asked["removed"]);
        assert_eq!(v["project"]["windows"], serde_json::json!([]));
    }

    /// Review ERR-001: Delete building of the building that carries the
    /// job's only roof opening removes it. The answer is the file format,
    /// which leaves an empty list out: a missing list is an empty one (the
    /// editor's `adoptProject`, `app/src/lib/adopt.ts`).
    #[test]
    fn deleting_the_building_with_the_only_roof_opening_leaves_none() {
        let mut p = hip();
        let c = p.parts[0].outline()[0];
        p.roof_openings.push(crate::model::Chimney {
            corners: vec![
                Point2::new(c.x + 2.0, c.y + 2.0),
                Point2::new(c.x + 2.6, c.y + 2.0),
                Point2::new(c.x + 2.6, c.y + 2.6),
                Point2::new(c.x + 2.0, c.y + 2.6),
            ],
            height: 0.0,
        });
        let mut far = p.parts[0].clone();
        for e in &mut far.edges {
            e.start.x += 40.0;
        }
        p.parts.push(far);
        let v = delete_part(&p, 0).unwrap();
        assert_eq!(v["removed"]["roof_openings"], serde_json::json!([0]));
        let left: Project = serde_json::from_value(v["project"].clone()).unwrap();
        assert!(left.roof_openings.is_empty());
        assert_eq!(left.parts.len(), 1);
    }

    /// Two hip roofs 40 m apart, with a chimney and a window on the first
    /// and a roof opening on the second.
    fn two_with_objects() -> Project {
        let mut p = hip();
        let mut far = p.parts[0].clone();
        for e in &mut far.edges {
            e.start.x += 40.0;
        }
        p.parts.push(far);
        let c = p.parts[0].outline()[0];
        let sq = |x: f64, y: f64, height: f64| crate::model::Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + 0.5, y),
                Point2::new(x + 0.5, y + 0.5),
                Point2::new(x, y + 0.5),
            ],
            height,
        };
        p.chimneys.push(sq(c.x + 3.0, c.y + 2.0, 9.0));
        p.roof_openings.push(sq(c.x + 43.0, c.y + 2.0, 0.0));
        p.windows.push(crate::model::RoofWindow {
            x: c.x + 2.0,
            y: c.y + 1.0,
            width: 0.78,
            height: 1.18,
        });
        p
    }

    /// Review ERR-002 / ARCH-001: Delete building and its question
    /// calculate inside the work bound; on a job too complex to calculate
    /// they still answer, with the objects judged by the plan and the flag
    /// set, so the user can always delete a building.
    #[test]
    fn a_building_of_a_job_too_complex_is_deleted_with_its_objects_judged_by_the_plan() {
        let p = two_with_objects();
        let calculated = delete_part(&p, 0).unwrap();
        assert_eq!(calculated["objects_by_plan"], false);
        let (asked, deleted) = crate::work::with_limit(1, || {
            (
                towers_removed_by(&p, 0).unwrap(),
                delete_part(&p, 0).unwrap(),
            )
        });
        assert_eq!(asked["objects_by_plan"], true, "{asked}");
        assert_eq!(deleted["objects_by_plan"], true, "{deleted}");
        assert_eq!(asked["removed"], deleted["removed"]);
        // The plan gives the same objects here as the roof does.
        assert_eq!(deleted["removed"], calculated["removed"]);
        assert_eq!(deleted["project"], calculated["project"]);
        // A part that does not exist is refused before any calculation.
        let e = crate::work::with_limit(1, || delete_part(&p, 7).unwrap_err());
        assert_eq!(e.code, "refused");
    }

    /// ERR-002 / ARCH-001: a mirror of a building on a job too complex to
    /// calculate is refused `too_complex` (it needs the window's face); a
    /// move takes the windows by the plan and says so.
    #[test]
    fn a_mirror_of_a_job_too_complex_is_refused_and_a_move_goes_by_the_plan() {
        use crate::edit::transform::PlanMap;
        let p = two_with_objects();
        let mirror = PlanMap::Mirror {
            centre: Point2::new(0.0, 0.0),
            deg: 90.0,
        };
        let e = crate::work::with_limit(1, || transform_part(&p, 0, mirror, 0).unwrap_err());
        assert_eq!(e.code, "too_complex", "{e}");
        let shift = PlanMap::Move { dx: 1.0, dy: 0.0 };
        let moved = crate::work::with_limit(1, || transform_part(&p, 0, shift, 0).unwrap());
        assert_eq!(moved["objects_by_plan"], true);
        let calculated = transform_part(&p, 0, shift, 0).unwrap();
        assert_eq!(calculated["objects_by_plan"], false);
        assert_eq!(moved["project"], calculated["project"]);
        assert!(transform_part(&p, 0, mirror, 0).is_ok());
    }

    /// Two hip buildings side by side with the given overhangs (the first
    /// one 12 x 8 at the origin, the second from x = 12.6 to 20) and, when
    /// `gables`, the second with gables only, which the core cannot roof.
    fn neighbours(second_overhang: f64, gables: bool) -> Project {
        let mut p = Project::new("N");
        let part = |x0: f64, x1: f64, pitch: f64, overhang: f64| crate::model::RoofPart {
            height: None,
            name: "N".into(),
            edges: [(x0, 0.0), (x1, 0.0), (x1, 8.0), (x0, 8.0)]
                .iter()
                .map(|&(x, y)| crate::edit::plain_edge(Point2::new(x, y), pitch, 3.0, overhang))
                .collect(),
        };
        p.parts = vec![
            part(0.0, 12.0, 35.0, 0.5),
            part(
                12.6,
                20.0,
                if gables { 90.0 } else { 35.0 },
                second_overhang,
            ),
        ];
        p.chimneys.push(crate::model::Chimney {
            corners: vec![
                Point2::new(15.0, 2.0),
                Point2::new(15.6, 2.0),
                Point2::new(15.6, 2.6),
                Point2::new(15.0, 2.6),
            ],
            height: 6.0,
        });
        let w = |x: f64, y: f64| crate::model::RoofWindow {
            x,
            y,
            width: 0.78,
            height: 1.18,
        };
        p.windows = vec![w(12.3, 3.0), w(2.0, 1.0)];
        p
    }

    /// Review fix80 MATH-002 (P_planwin): on a job too complex to
    /// calculate, a window on the first building's east face whose level
    /// rectangle reaches over the second building's walls stays with its
    /// own building: the plan judges it by its corner.
    #[test]
    fn a_job_too_complex_keeps_a_window_with_the_building_it_stands_on() {
        use crate::edit::transform::PlanMap;
        let p = neighbours(0.0, false);
        let calculated = towers_removed_by(&p, 1).unwrap();
        assert_eq!(calculated["objects_by_plan"], false);
        let (asked, deleted, moved) = crate::work::with_limit(1, || {
            (
                towers_removed_by(&p, 1).unwrap(),
                delete_part(&p, 1).unwrap(),
                transform_part(&p, 1, PlanMap::Move { dx: 30.0, dy: 0.0 }, 0).unwrap(),
            )
        });
        assert_eq!(asked["objects_by_plan"], true);
        assert_eq!(asked["removed"], calculated["removed"], "{asked}");
        assert_eq!(
            deleted["removed"]["windows"],
            serde_json::json!([]),
            "{deleted}"
        );
        assert_eq!(moved["objects_by_plan"], true);
        assert_eq!(moved["project"]["windows"][0]["x"], 12.3, "{moved}");
        let own = crate::work::with_limit(1, || towers_removed_by(&p, 0).unwrap());
        assert_eq!(
            own["removed"]["windows"],
            serde_json::json!([0, 1]),
            "{own}"
        );
    }

    /// Review fix80 "To check": a building the core cannot roof leaves its
    /// objects to the plan, and Delete building, its question and a move
    /// say so, whatever made the roof fail; a whole roof does not.
    #[test]
    fn a_building_that_cannot_be_roofed_is_edited_with_the_plan_flag() {
        use crate::edit::transform::PlanMap;
        let p = neighbours(0.5, true);
        let asked = towers_removed_by(&p, 1).unwrap();
        let deleted = delete_part(&p, 1).unwrap();
        let moved = transform_part(&p, 1, PlanMap::Move { dx: 30.0, dy: 0.0 }, 0).unwrap();
        assert_eq!(asked["objects_by_plan"], true, "{asked}");
        assert_eq!(deleted["objects_by_plan"], true, "{deleted}");
        assert_eq!(moved["objects_by_plan"], true, "{moved}");
        assert_eq!(deleted["removed"]["chimneys"], serde_json::json!([0]));
        let whole = neighbours(0.0, false);
        assert_eq!(delete_part(&whole, 1).unwrap()["objects_by_plan"], false);
        let moved = transform_part(&whole, 1, PlanMap::Move { dx: 30.0, dy: 0.0 }, 0).unwrap();
        assert_eq!(moved["objects_by_plan"], false);
    }

    /// Review ARCH-002: the editor's replacing roof is put in place by the
    /// core (`put_in_place_of`), rounded as MCP rounds it: 9.9995 is 10.
    #[test]
    fn a_replacing_roof_is_put_in_place_by_the_core() {
        let mut old = hip().parts[0].clone();
        for e in &mut old.edges {
            e.start.x += 9.9995;
        }
        let low = old
            .outline()
            .iter()
            .map(|q| q.x)
            .fold(f64::INFINITY, f64::min);
        let new = hip().parts[0].clone();
        let v = item_geometry(&GeometryRequest::PutInPlaceOf {
            part: new.clone(),
            old: old.clone(),
        })
        .unwrap();
        let placed: crate::model::RoofPart = serde_json::from_value(v["part"].clone()).unwrap();
        let mut want = new;
        crate::edit::transform::put_in_place_of(&mut want, &old);
        assert_eq!(placed, want);
        let x = placed
            .outline()
            .iter()
            .map(|q| q.x)
            .fold(f64::INFINITY, f64::min);
        assert_eq!(x, crate::edit::round_to(low, 3));
        let mut bad = old.clone();
        bad.edges[0].start.x = f64::NAN;
        assert!(item_geometry(&GeometryRequest::PutInPlaceOf { part: bad, old }).is_err());
    }

    fn hip() -> Project {
        crate::examples::find("hip").expect("example").project()
    }

    fn far_off() -> Project {
        let mut p = hip();
        p.parts[0].edges[0].start.x = 1e12;
        p
    }

    #[test]
    fn calc_gives_totals_and_the_stored_result_status() {
        let v = calc(&hip()).expect("calculates");
        assert!(v["totals"]["roof_area"].as_f64().unwrap() > 0.0);
        assert!(v["totals"]["hip_length"].as_f64().unwrap() > 0.0);
        assert!(v.get("stored_result").is_some());
        assert_eq!(v["parts"].as_array().map(Vec::len), Some(1));
    }

    /// Roof calculations one call of `f` starts (review ARCH-006).
    fn runs(f: impl FnOnce()) -> u64 {
        let before = crate::openings::core_runs();
        f();
        crate::openings::core_runs() - before
    }

    #[test]
    fn one_request_calculates_the_roof_once() {
        // `calc` calculated the roof 3 times (5 with a stored result) before.
        let mut p = hip();
        assert_eq!(runs(|| drop(calc(&p).unwrap())), 1);
        assert_eq!(runs(|| drop(take_snapshot(&p).unwrap())), 1);
        assert_eq!(
            runs(|| drop(crate::snapshot::status(&p))),
            0,
            "no stored result"
        );
        assert!(p.set_status(crate::model::JobStatus::Offer));
        assert_eq!(runs(|| drop(calc(&p).unwrap())), 1, "with a stored result");
        assert_eq!(runs(|| drop(crate::snapshot::status(&p))), 1);
        // With an object the placements measure it on the bare roof: one
        // more calculation, of another design.
        p.chimneys.push(crate::model::Chimney {
            corners: [(3.0, 3.0), (4.0, 3.0), (4.0, 4.0), (3.0, 4.0)]
                .map(|(x, y)| crate::geom::Point2::new(x, y))
                .to_vec(),
            height: 6.0,
        });
        assert_eq!(runs(|| drop(calc(&p).unwrap())), 2, "with a chimney");
    }

    /// Audit r2: copies of a building whose towers take the job over the
    /// tiers of all towers are refused with `tower_tiers_limit`, as
    /// set_tower refuses one tower, and a save of such a job says the same.
    #[test]
    fn copies_over_the_tier_limit_are_refused_with_its_code() {
        let t = crate::edit::towers::preset(
            crate::edit::towers::TowerPreset::Baroque,
            crate::geom::Point2::new(6.0, 4.0),
            2.0,
            9.0,
        );
        let mut p = hip();
        let per = t.tiers.len();
        p.towers = vec![t; crate::tower::MAX_TIERS_TOTAL / per];
        let map = crate::edit::transform::PlanMap::Move { dx: 20.0, dy: 0.0 };
        let e = transform_part(&p, 0, map, 1).unwrap_err();
        assert_eq!(e.code, "refused", "{e}");
        assert!(
            e.detail
                .ends_with(&format!("({})", crate::edit::towers::TOWER_TIERS_LIMIT)),
            "{e}"
        );
        let mut over = p.clone();
        over.towers.push(over.towers[0].clone());
        let e = check_write(Some(&p), &over).unwrap_err();
        assert_eq!(e.code, "too_many", "{e}");
        assert!(
            e.detail
                .ends_with(&format!("({})", crate::edit::towers::TOWER_TIERS_LIMIT)),
            "{e}"
        );
    }

    /// Audit r2 UX-010: the tower dialog's pitch column asks for the rise.
    #[test]
    fn the_rise_of_a_tier_comes_from_its_pitch() {
        let t = crate::tower::Tower::pyramid(crate::geom::Point2::new(0.0, 0.0), 4.0, 9.0, 1.0);
        let v = item_geometry(&GeometryRequest::TowerTierRise {
            tower: t.clone(),
            tier: 0,
            pitch_deg: 45.0,
        })
        .unwrap();
        assert!((v["rise"].as_f64().unwrap() - 2.0).abs() < 1e-4, "{v}");
        let e = item_geometry(&GeometryRequest::TowerTierRise {
            tower: t.clone(),
            tier: 3,
            pitch_deg: 45.0,
        })
        .unwrap_err();
        assert_eq!(e.code, "refused");
        assert!(e.detail.ends_with("(tower_tier_pitch)"), "{e}");
        let e = item_geometry(&GeometryRequest::TowerTierRise {
            tower: t,
            tier: 0,
            pitch_deg: 90.0,
        })
        .unwrap_err();
        assert!(e.detail.ends_with("(tower_tier_pitch)"), "{e}");
    }

    /// Audit r2 UX-007: the editor straightens and reshapes an arc, finds
    /// it from any of its walls and refuses a wall of no arc with its code.
    #[test]
    fn an_arc_is_found_straightened_and_reshaped() {
        let bent = arc_edit(
            &hip(),
            0,
            ArcEdit::BendWall {
                index: 0,
                bulge: 2.0,
                segments: None,
            },
        )
        .unwrap();
        let walls = bent.parts[0].edges.len();
        let v = item_geometry(&GeometryRequest::ArcRun {
            part: bent.parts[0].clone(),
            edge: 2,
        })
        .unwrap();
        assert_eq!(v["run"]["start"], 0);
        assert!(
            (v["run"]["bulge"].as_f64().unwrap() - 2.0).abs() < 2e-3,
            "{v}"
        );
        let none = item_geometry(&GeometryRequest::ArcRun {
            part: hip().parts[0].clone(),
            edge: 0,
        })
        .unwrap();
        assert!(none["run"].is_null(), "{none}");
        let flat = arc_edit(&bent, 0, ArcEdit::StraightenArc { index: 1 }).unwrap();
        assert_eq!(flat.parts[0].edges.len(), hip().parts[0].edges.len());
        let again = arc_edit(
            &bent,
            0,
            ArcEdit::ReshapeArc {
                index: 1,
                bulge: 1.0,
                segments: Some(4),
            },
        )
        .unwrap();
        assert!(walls > 4 + 3);
        assert_eq!(again.parts[0].edges.len(), 4 + 3);
        let e = arc_edit(&hip(), 0, ArcEdit::StraightenArc { index: 0 }).unwrap_err();
        assert_eq!(e.code, "refused");
        assert!(
            e.detail
                .ends_with(&format!("({})", crate::edit::arcs::ARC_NONE)),
            "{e}"
        );
    }

    /// Audit r3 UX-004: a rounded corner's `arc_run` answer names the
    /// sharp corner it replaced and its radius, so the editor offers
    /// "Remove the rounding" and "Change the radius"; a bent wall has
    /// neither.
    #[test]
    fn a_rounded_corner_is_told_with_its_corner_and_radius() {
        let p = hip();
        let corner = p.parts[0].edges[1].start;
        let round = arc_edit(
            &p,
            0,
            ArcEdit::RoundCorner {
                index: 1,
                radius: 2.5,
                segments: None,
            },
        )
        .unwrap();
        let v = item_geometry(&GeometryRequest::ArcRun {
            part: round.parts[0].clone(),
            edge: 2,
        })
        .unwrap();
        assert!(!v["run"].is_null(), "{v}");
        assert!(
            (v["corner"]["x"].as_f64().unwrap() - corner.x).abs() < 1e-3,
            "{v}"
        );
        assert!(
            (v["corner"]["y"].as_f64().unwrap() - corner.y).abs() < 1e-3,
            "{v}"
        );
        assert!((v["radius"].as_f64().unwrap() - 2.5).abs() < 2e-3, "{v}");
        let bent = arc_edit(
            &p,
            0,
            ArcEdit::BendWall {
                index: 0,
                bulge: 2.0,
                segments: None,
            },
        )
        .unwrap();
        let b = item_geometry(&GeometryRequest::ArcRun {
            part: bent.parts[0].clone(),
            edge: 1,
        })
        .unwrap();
        assert!(
            !b["run"].is_null() && b["corner"].is_null() && b["radius"].is_null(),
            "{b}"
        );
    }

    /// Audit ERR-004: refusals that are not about a value carry their own
    /// code at the end of the detail (as a tower's problems do).
    #[test]
    fn a_missing_building_or_a_full_job_is_refused_with_its_own_code() {
        let e = arc_edit(
            &hip(),
            5,
            ArcEdit::BendWall {
                index: 0,
                bulge: 1.0,
                segments: None,
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "refused");
        assert!(e.detail.starts_with("part 5 does not exist"), "{e}");
        assert!(
            e.detail
                .ends_with(&format!("({})", crate::edit::arcs::ARC_NO_PART)),
            "{e}"
        );
        let t = crate::edit::towers::preset(
            crate::edit::towers::TowerPreset::Pyramid,
            crate::geom::Point2::new(0.0, 0.0),
            2.0,
            9.0,
        );
        let mut p = hip();
        p.towers = vec![t.clone(); crate::tower::MAX_TOWERS];
        let e = set_tower(&p, None, t).unwrap_err();
        assert_eq!(e.code, "refused");
        assert!(
            e.detail
                .ends_with(&format!("({})", crate::edit::towers::TOWER_LIMIT)),
            "{e}"
        );
    }

    #[test]
    fn calc_refuses_out_of_range_input_with_its_code() {
        let e = calc(&far_off()).unwrap_err();
        assert_eq!(e.code, "out_of_range");
        assert!(!e.detail.is_empty());
        assert_eq!(calc_breakdown(&far_off()).unwrap_err().code, "out_of_range");
        assert_eq!(take_snapshot(&far_off()).unwrap_err().code, "out_of_range");
    }

    #[test]
    fn too_many_parts_are_refused_with_their_own_code() {
        let mut p = hip();
        let part = p.parts[0].clone();
        p.parts = vec![part; crate::model::MAX_PARTS + 1];
        for e in [
            calc(&p).unwrap_err(),
            calc_breakdown(&p).unwrap_err(),
            take_snapshot(&p).unwrap_err(),
            check_windows(&p).unwrap_err(),
        ] {
            assert_eq!(e.code, "too_many", "{e}");
        }
        assert_eq!(check_windows(&far_off()).unwrap_err().code, "out_of_range");
        assert!(check_windows(&hip()).unwrap().is_null());
    }

    #[test]
    fn snapshot_of_a_job_without_a_building_is_refused() {
        // An empty job has no figures to make an offer with (UX-102).
        let mut p = hip();
        p.parts.clear();
        assert_eq!(take_snapshot(&p).unwrap_err().code, "no_building");
        assert_eq!(
            crate::snapshot::take_checked(&p),
            Err(crate::snapshot::Refused::NoBuilding)
        );
    }

    /// Audit ARCH-004 / MATH-011: towers alone are figures to offer, and
    /// Clear removes them with the rest.
    #[test]
    fn a_job_of_towers_only_has_figures_and_clear_removes_them() {
        let mut p = hip();
        p.parts.clear();
        p.dormers.clear();
        p.chimneys.clear();
        p.windows.clear();
        p.roof_openings.clear();
        p.towers.push(crate::edit::towers::preset(
            crate::edit::towers::TowerPreset::Cone,
            crate::geom::Point2::new(0.0, 0.0),
            3.0,
            8.0,
        ));
        assert!(take_snapshot(&p).is_ok());
        assert_eq!(
            crate::quantities::RoofCoverage::of(&p, 0),
            crate::quantities::RoofCoverage::Complete
        );
        assert!(crate::edit::clear_roof(&mut p));
        assert!(p.towers.is_empty());
    }

    /// Audit 2026-11-21 TEST-203: hand-drawn faces alone are figures to
    /// offer, not "no building".
    #[test]
    fn snapshot_of_hand_drawn_faces_only_is_taken() {
        let mut p = hip();
        p.parts.clear();
        p.manual_faces.push(crate::model::ManualFace {
            points: [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]
                .iter()
                .map(|&(x, y)| crate::geom::Point2::new(x, y))
                .collect(),
            pitch_deg: 30.0,
            label: String::new(),
        });
        let s = take_snapshot(&p).unwrap();
        let want = 16.0 / 30f64.to_radians().cos();
        assert!((s.roof_area - want).abs() < 0.01, "{}", s.roof_area);
    }

    #[test]
    fn breakdown_and_snapshot_match_the_calculation() {
        let p = hip();
        let v = calc(&p).unwrap();
        let s = take_snapshot(&p).unwrap();
        let area = v["totals"]["roof_area"].as_f64().unwrap();
        assert!(
            (s.roof_area - area).abs() < 0.006,
            "{} vs {area}",
            s.roof_area
        );
        let b = calc_breakdown(&p).unwrap();
        assert!(!b.is_null());
    }

    fn gable_job() -> Project {
        crate::examples::find("gable").expect("example").project()
    }

    #[test]
    fn a_save_and_the_editor_refuse_a_chimney_put_off_the_roof() {
        let before = gable_job();
        let mut p = before.clone();
        p.chimneys.push(crate::model::Chimney {
            corners: [(12.2, 5.5), (12.8, 5.5), (12.8, 6.1), (12.2, 6.1)]
                .map(|(x, y)| crate::geom::Point2::new(x, y))
                .to_vec(),
            height: 9.0,
        });
        let e = check_write(Some(&before), &p).unwrap_err();
        assert!(e.detail.starts_with("object_off_roof: chimney 0"), "{e:?}");
        let v = object_off_roof(&before, &p).unwrap();
        assert_eq!(v["kind"], "chimney");
        assert_eq!(v["index"], 0);
        assert!(object_off_roof(&before, &before).unwrap().is_null());
    }

    #[test]
    fn a_save_after_undo_does_not_judge_the_restored_object_again() {
        let chimney = |x: f64| crate::model::Chimney {
            corners: [(x, 5.5), (x + 0.6, 5.5), (x + 0.6, 6.1), (x, 6.1)]
                .map(|(x, y)| crate::geom::Point2::new(x, y))
                .to_vec(),
            height: 9.0,
        };
        // The file holds the chimney moved onto the roof; Undo puts it back at 12.2 (off).
        let mut before = gable_job();
        before.chimneys.push(chimney(10.0));
        let mut after = before.clone();
        after.chimneys[0] = chimney(12.2);
        assert!(check_write(Some(&before), &after).is_err());
        let restored = RestoredObjects {
            chimneys: vec![chimney(12.2)],
            ..Default::default()
        };
        check_write_restoring(Some(&before), &after, &restored).unwrap();
        // An edit made after it saves too (the file now holds the off-roof state).
        let mut later = after.clone();
        later.parts[0].edges[0].pitch_deg = 35.0;
        check_write(Some(&after), &later).unwrap();
        // Another chimney the restore did not bring back is still judged.
        let mut moved = after.clone();
        moved.chimneys[0] = chimney(12.4);
        assert!(check_write_restoring(Some(&before), &moved, &restored).is_err());
    }

    /// The 10 x 8 m hip roof, a pyramid tower 2 m at (5, 1.6) and a gable
    /// dormer 1.6 m wide at `x` (at 4.2 it runs 2.2 m² into the shaft).
    fn tower_job(x: f64) -> Project {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let e = |x: f64, y: f64| {
            crate::edit::plain_edge(crate::geom::Point2::new(x, y), 40.0, 3.0, 0.0)
        };
        let mut p = Project::new("Tower");
        p.parts.push(crate::model::RoofPart::new(
            "House",
            vec![e(0.0, 0.0), e(10.0, 0.0), e(10.0, 8.0), e(0.0, 8.0)],
        ));
        p.towers.push(crate::tower::Tower::pyramid(
            crate::geom::Point2::new(5.0, 1.6),
            2.0,
            8.0,
            3.0,
        ));
        let mut d = default_params(
            DormerKind::Gable,
            crate::geom::Point2::new(x, 0.3),
            0.0,
            4.26,
        );
        d.width = 1.6;
        p.dormers.push(build_dormer(&d));
        p
    }

    /// Audit r23 ARCH-2201 / TEST-2202: Undo puts a dormer back where the
    /// job had it, also into a tower's shaft: after a move out of the
    /// shaft, and after a deletion; the restore saves.
    #[test]
    fn undo_puts_a_dormer_back_into_a_shaft_it_already_stood_in() {
        let inside = tower_job(4.2);
        let clear = tower_job(0.8);
        assert!(check_write(Some(&inside), &clear).is_ok());
        let restored = RestoredObjects {
            dormers: inside.dormers.clone(),
            ..Default::default()
        };
        check_write_restoring(Some(&clear), &inside, &restored).unwrap();
        // Deleted, then Undo.
        let mut deleted = inside.clone();
        deleted.dormers.clear();
        assert!(check_write(Some(&inside), &deleted).is_ok());
        check_write_restoring(Some(&deleted), &inside, &restored).unwrap();
        // Without the restored list, the deleted dormer coming back is new.
        let e = check_write(Some(&deleted), &inside).unwrap_err();
        assert!(e.detail.starts_with("object_off_roof: dormer 0"), "{e:?}");
    }

    /// Audit r23 ARCH-2201: a tower Undo puts back over a chimney saves.
    #[test]
    fn undo_puts_a_tower_back_over_a_chimney() {
        let mut job = gable_job();
        job.chimneys.push(crate::model::Chimney {
            corners: [(5.8, 1.8), (6.2, 1.8), (6.2, 2.2), (5.8, 2.2)]
                .map(|(x, y)| crate::geom::Point2::new(x, y))
                .to_vec(),
            height: 9.0,
        });
        let mut with = job.clone();
        with.towers.push(crate::tower::Tower::pyramid(
            crate::geom::Point2::new(6.0, 2.0),
            2.0,
            4.0,
            2.0,
        ));
        let e = check_write(Some(&job), &with).unwrap_err();
        assert!(e.detail.starts_with("tower_over_object: tower 0"), "{e:?}");
        let restored = RestoredObjects {
            towers: with.towers.clone(),
            ..Default::default()
        };
        check_write_restoring(Some(&job), &with, &restored).unwrap();
    }

    /// Audit r23 UX-2201: the tower dialog's OK over a chimney answers
    /// `tower_over_object` naming the chimney, before anything is stored.
    #[test]
    fn the_tower_dialog_refuses_a_tower_over_a_chimney() {
        let mut job = gable_job();
        job.chimneys.push(crate::model::Chimney {
            corners: [(5.8, 1.8), (6.2, 1.8), (6.2, 2.2), (5.8, 2.2)]
                .map(|(x, y)| crate::geom::Point2::new(x, y))
                .to_vec(),
            height: 9.0,
        });
        let t = crate::tower::Tower::pyramid(crate::geom::Point2::new(6.0, 2.0), 2.0, 4.0, 2.0);
        let e = set_tower(&job, None, t.clone()).unwrap_err();
        assert_eq!(e.code, "tower_over_object", "{e:?}");
        assert!(e.detail.contains("would stand over chimney 0"), "{e:?}");
        let mut beside = t;
        beside.center = crate::geom::Point2::new(3.0, 6.0);
        assert!(set_tower(&job, None, beside).is_ok());
    }

    /// Undo of a delete puts back a dormer that a tower set over it later
    /// left standing in the shaft: the save takes it as the job's own state
    /// (review 2026-11-30 ERR-001 of PR #66).
    #[test]
    fn a_save_after_undo_brings_back_a_dormer_in_a_tower_shaft() {
        let mut with = gable_job();
        with.towers = serde_json::from_str(
            r#"[{"center": {"x": 6.0, "y": 2.0}, "shape": "rectangle", "width": 2.0,
                "base_height": 12.0, "tiers": [{"rise": 2.0, "top_width": 0.0}]}]"#,
        )
        .unwrap();
        with.dormers = serde_json::from_str(r#"[{"edges": [{"start": {"x": 5.2, "y": 0.3}, "pitch_deg": 45.0, "eave_height": 4.26, "overhang": 0.0, "direction_rad": 4.71238898038469}, {"start": {"x": 5.2, "y": 0.3}, "pitch_deg": 90.0, "eave_height": 4.26, "overhang": 0.0}, {"start": {"x": 6.8, "y": 0.3}, "pitch_deg": 45.0, "eave_height": 4.26, "overhang": 0.0, "direction_rad": 1.5707963267948966}], "end": {"x": 6.8, "y": 0.3}}]"#).unwrap();
        let mut without = with.clone();
        without.dormers.clear();
        let e = check_write(Some(&without), &with).unwrap_err();
        assert!(e.detail.starts_with("object_off_roof: dormer 0"), "{e:?}");
        let restored = RestoredObjects {
            dormers: with.dormers.clone(),
            ..Default::default()
        };
        check_write_restoring(Some(&without), &with, &restored).unwrap();
    }

    #[test]
    fn the_helper_preview_names_what_changes_and_what_is_the_same() {
        use crate::edit::calc::BuildUpEave;
        use crate::edit::helper::HelperRequest;
        let p = gable_job();
        let req = HelperRequest::BuildUp {
            thickness: 0.2,
            eave: BuildUpEave::Normal,
        };
        let v = roof_helper_preview(&p, 0, 0, &req).unwrap();
        assert_eq!(v["unchanged"], false);
        assert!(
            v["patches"]["0"]["eave_height"].as_f64().unwrap() > p.parts[0].edges[0].eave_height
        );
        // Nothing to change: the values equal the wall's.
        let zero = HelperRequest::BuildUp {
            thickness: 0.0,
            eave: BuildUpEave::Normal,
        };
        let v = roof_helper_preview(&p, 0, 0, &zero).unwrap();
        assert_eq!(v["unchanged"], true);
        assert!(v["patches"].as_object().unwrap().is_empty());
        // A wall that does not exist is a refusal, not a panic.
        assert_eq!(
            roof_helper_preview(&p, 0, 99, &req).unwrap_err().code,
            "refused"
        );
        assert_eq!(
            roof_helper_context(&p, 7, 0, false).unwrap_err().code,
            "refused"
        );
        assert_eq!(
            roof_helper_preview(&far_off(), 0, 0, &req)
                .unwrap_err()
                .code,
            "out_of_range"
        );
    }

    #[test]
    fn the_helper_apply_gives_the_project_back_and_refuses_what_changes_nothing() {
        use crate::edit::calc::BuildUpEave;
        use crate::edit::helper::HelperRequest;
        let p = gable_job();
        let req = HelperRequest::BuildUp {
            thickness: 0.2,
            eave: BuildUpEave::Normal,
        };
        let next = roof_helper_apply(&p, 0, 0, &req).unwrap();
        assert!(next.parts[0].edges[0].overhang > p.parts[0].edges[0].overhang);
        let zero = HelperRequest::BuildUp {
            thickness: 0.0,
            eave: BuildUpEave::Normal,
        };
        assert_eq!(
            roof_helper_apply(&p, 0, 0, &zero).unwrap_err().code,
            "refused"
        );
    }

    #[test]
    fn the_round_arc_answers_out_of_range_values_with_no_arc() {
        use crate::edit::round::{ArcInput, ArcMode};
        let input = ArcInput {
            span: 8.0,
            overhang: 0.5,
            eave_height: 3.0,
            segments: 0,
            mode: ArcMode::Default,
            value: 0.0,
        };
        let v = round_arc(&input).unwrap();
        assert!(v["arc"]["radius"].as_f64().unwrap() > 4.5);
        assert_eq!(v["min_radius"].as_f64(), Some(4.5));
        assert_eq!(v["default_arc"], v["arc"]);
        let small = ArcInput {
            mode: ArcMode::Radius,
            value: 1.0,
            ..input
        };
        let v = round_arc(&small).unwrap();
        assert!(v["arc"].is_null() && v["default_arc"].is_object());
        let huge = ArcInput {
            span: 1e300,
            ..input
        };
        assert_eq!(round_arc(&huge).unwrap_err().code, "out_of_range");
    }

    #[test]
    fn item_geometry_answers_shapes_and_refuses_what_it_cannot_do() {
        let ask = |v: Value| item_geometry(&serde_json::from_value(v).unwrap());
        let c = ask(
            serde_json::json!({ "op": "chimney_from_rect", "x": 4, "y": 1, "width": 0.6,
            "depth": 0.6, "rotation_deg": 20, "height": 6 }),
        )
        .unwrap();
        let corners = c["corners"].clone();
        assert_eq!(corners.as_array().map(Vec::len), Some(4));
        // The box gets stretched; the same box gives the corners back.
        let b = crate::edit::openings::opening_box(
            &serde_json::from_value::<Vec<crate::geom::Point2>>(corners.clone()).unwrap(),
        )
        .unwrap();
        let same = ask(serde_json::json!({ "op": "reshape_opening", "corners": corners, "to": b }))
            .unwrap();
        assert_eq!(same["corners"], corners);
        let wide = ask(
            serde_json::json!({ "op": "reshape_opening", "corners": corners,
            "to": { "x": b.x, "y": b.y, "width": 0.0, "depth": b.depth, "rotation_deg": b.rotation_deg } }),
        );
        assert_eq!(wide.unwrap_err().code, "refused");
        let far = ask(
            serde_json::json!({ "op": "reshape_opening", "corners": [{"x": 1e12, "y": 0}],
            "to": { "x": 0, "y": 0, "width": 1, "depth": 1, "rotation_deg": 0 } }),
        );
        assert_eq!(far.unwrap_err().code, "out_of_range");
        // Face area: plan area over the cosine, 0 where the core says so.
        let face = |pitch: f64| {
            serde_json::json!({ "op": "face_area", "face": { "points": [
            {"x": 0, "y": 0}, {"x": 4, "y": 0}, {"x": 4, "y": 3}, {"x": 0, "y": 3}], "pitch_deg": pitch } })
        };
        assert_eq!(ask(face(0.0)).unwrap()["area"], 12.0);
        assert!((ask(face(60.0)).unwrap()["area"].as_f64().unwrap() - 24.0).abs() < 1e-9);
        assert_eq!(ask(face(89.99999)).unwrap()["area"], 0.0);
        // A new face: refused with the reason's code when its outline
        // crosses itself (HUNT-1801), accepted in order.
        let check = |pts: Value| {
            ask(
                serde_json::json!({ "op": "check_face", "face": { "points": pts, "pitch_deg": 30 } }),
            )
        };
        let bow = serde_json::json!([{"x": 1, "y": 1}, {"x": 6, "y": 6}, {"x": 6, "y": 1}, {"x": 1, "y": 6}]);
        assert_eq!(check(bow).unwrap()["refused"], "face_crosses");
        let square = serde_json::json!([{"x": 1, "y": 1}, {"x": 6, "y": 1}, {"x": 6, "y": 6}, {"x": 1, "y": 6}]);
        assert_eq!(check(square).unwrap()["refused"], Value::Null);
        let far = serde_json::json!([{"x": 1e12, "y": 1}, {"x": 6, "y": 1}, {"x": 6, "y": 6}]);
        assert_eq!(check(far).unwrap_err().code, "out_of_range");
    }

    #[test]
    fn transform_commands_move_copy_and_refuse() {
        use crate::edit::transform::PlanMap;
        let p = gable_job();
        let moved = transform_part(&p, 0, PlanMap::Move { dx: 2.0, dy: 0.0 }, 0).unwrap();
        assert_eq!(moved["parts"], serde_json::json!([0]));
        let x0 = p.parts[0].edges[0].start.x;
        assert_eq!(
            moved["project"]["parts"][0]["edges"][0]["start"]["x"].as_f64(),
            Some(x0 + 2.0)
        );
        let copies = transform_part(&p, 0, PlanMap::Move { dx: 20.0, dy: 0.0 }, 2).unwrap();
        assert_eq!(copies["parts"], serde_json::json!([1, 2]));
        assert_eq!(
            transform_part(&p, 5, PlanMap::Move { dx: 1.0, dy: 0.0 }, 0)
                .unwrap_err()
                .code,
            "refused"
        );
        assert_eq!(
            transform_part(&p, 0, PlanMap::Move { dx: 1.0, dy: 0.0 }, 51)
                .unwrap_err()
                .code,
            "refused"
        );
        assert_eq!(
            transform_part(&far_off(), 0, PlanMap::Move { dx: 1.0, dy: 0.0 }, 0)
                .unwrap_err()
                .code,
            "out_of_range"
        );
        let w = offset_wall(&p, 0, 0, 1.0).unwrap();
        assert_ne!(w.parts[0].edges[0].start, p.parts[0].edges[0].start);
        assert_eq!(offset_wall(&p, 0, 99, 1.0).unwrap_err().code, "refused");
        assert_eq!(
            offset_wall(&p, 0, 0, f64::INFINITY).unwrap_err().code,
            "out_of_range"
        );
        let ask = |v: Value| item_geometry(&serde_json::from_value(v).unwrap());
        let poly = ask(serde_json::json!({ "op": "regular_polygon", "centre": {"x": 0, "y": 0}, "sides": 6, "side": 2 })).unwrap();
        assert_eq!(poly["corners"].as_array().map(Vec::len), Some(6));
        assert_eq!(ask(serde_json::json!({ "op": "regular_polygon", "centre": {"x": 0, "y": 0}, "sides": 1000000000, "side": 2 })).unwrap_err().code, "refused");
        let m = ask(
            serde_json::json!({ "op": "merge_dropped_corner", "part": p.parts[0], "vertex": 1 }),
        )
        .unwrap();
        assert_eq!(m["merged"], false);
        let r = ask(serde_json::json!({ "op": "without_repeats", "points": [{"x": 0, "y": 0}, {"x": 0, "y": 0.001}, {"x": 1, "y": 0}] })).unwrap();
        assert_eq!(r["points"].as_array().map(Vec::len), Some(2));
        let c = ask(serde_json::json!({ "op": "part_centre", "part": p.parts[0] })).unwrap();
        assert!(c["centre"]["x"].is_number());
        // UX-005: a typed wall length keeps the outline's angles.
        let l = ask(serde_json::json!({ "op": "set_wall_length", "part": p.parts[0], "edge": 0, "length": 20 })).unwrap();
        let part: crate::model::RoofPart = serde_json::from_value(l["part"].clone()).unwrap();
        let (e0, e1) = (&p.parts[0].edges, &part.edges);
        let len = |es: &[crate::model::EdgeDef], i: usize| {
            es[i].start.distance(es[(i + 1) % es.len()].start)
        };
        assert!((len(e1, 0) - 20.0).abs() < 1e-9);
        assert!(
            (len(e1, 1) - len(e0, 1)).abs() < 1e-9,
            "the next wall keeps its length"
        );
        assert_eq!(ask(serde_json::json!({ "op": "set_wall_length", "part": p.parts[0], "edge": 99, "length": 5 })).unwrap_err().code, "refused");
        assert_eq!(ask(serde_json::json!({ "op": "set_wall_length", "part": p.parts[0], "edge": 0, "length": 1e300 })).unwrap_err().code, "out_of_range");
    }

    #[test]
    fn errors_serialize_as_the_ui_reads_them() {
        let e = CommandError::out_of_range("x = 1e12".into());
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            serde_json::json!({ "code": "out_of_range", "detail": "x = 1e12" })
        );
    }

    /// Audit r24 ERR-2301 / TEST-2301: a building moved with its tower onto
    /// another building's chimney is refused by the transform itself, with
    /// the save's answer, not adopted by the editor for every later save to
    /// fail.
    #[test]
    fn a_building_moved_with_its_tower_onto_another_buildings_chimney_is_refused() {
        use crate::edit::transform::PlanMap;
        use crate::geom::Point2;
        let mut job = crate::examples::find("gable").unwrap().project();
        let copy = transform_part(&job, 0, PlanMap::Move { dx: 16.0, dy: 0.0 }, 1).unwrap();
        job = serde_json::from_value(copy["project"].clone()).unwrap();
        assert_eq!(job.parts.len(), 2);
        job.chimneys.push(crate::model::Chimney {
            corners: [(19.1, 4.1), (19.5, 4.1), (19.5, 4.5), (19.1, 4.5)]
                .map(|(x, y)| Point2::new(x, y))
                .to_vec(),
            height: 9.0,
        });
        job.towers.push(crate::tower::Tower::pyramid(
            Point2::new(6.0, 4.0),
            2.0,
            12.0,
            3.0,
        ));
        check_write(None, &job).expect("the start job is fine");
        let e = transform_part(&job, 0, PlanMap::Move { dx: 13.0, dy: 0.0 }, 0).unwrap_err();
        assert_eq!(e.code, "out_of_range", "{e:?}");
        assert!(
            e.detail
                .starts_with("tower_over_object: tower 0 would stand over chimney 0"),
            "{e:?}"
        );
        // Moved beside it: still a plain move.
        transform_part(&job, 0, PlanMap::Move { dx: 0.0, dy: -20.0 }, 0).expect("a free move");
    }
}
