//! The evidence group: every value the builder read from the drawings
//! against the calculation, with its tolerance.
//!
//! The tolerances are starting values (plan A2), to be measured on real
//! drawings: areas 1 % or 0.05 m², heights 0.02 m, lengths and extents
//! 1 % or 0.02 m, overhangs 0.02 m, pitches 0.1°. "1 % or x" is the larger
//! of the two, 1 % of the drawing's value.

use crate::model::{Project, Reading, ReadingKind};
use crate::result::{LineKind, RoofGeometry};

use super::{CheckItem, CheckTarget, Status, round};

const GROUP: &str = "evidence";

/// Relative tolerance of areas, lengths and extents.
pub const RELATIVE_TOL: f64 = 0.01;
/// Smallest tolerance of an area, m².
pub const AREA_TOL_M2: f64 = 0.05;
/// Tolerance of a height, m.
pub const HEIGHT_TOL_M: f64 = 0.02;
/// Smallest tolerance of a length or extent, m.
pub const LENGTH_TOL_M: f64 = 0.02;
/// Tolerance of an overhang, m.
pub const OVERHANG_TOL_M: f64 = 0.02;
/// Tolerance of a pitch, degrees.
pub const PITCH_TOL_DEG: f64 = 0.1;
/// How far a reading's `pitch_deg` may be from a pitch group of the
/// calculation, degrees.
pub const PITCH_GROUP_TOL_DEG: f64 = 0.05;

/// The calculation's value of a reading, or why there is none.
enum Actual {
    Value(f64),
    Cannot(&'static str),
}

pub(super) fn items(project: &Project, geos: Option<&[RoofGeometry]>, out: &mut Vec<CheckItem>) {
    let readings = project
        .evidence
        .as_ref()
        .map_or(&[][..], |e| e.readings.as_slice());
    if readings.is_empty() {
        out.push(CheckItem::cannot("evidence_missing", GROUP, "no_evidence"));
        return;
    }
    let sheets = project.evidence.as_ref().map_or(0, |e| e.sheets.len());
    // What the readings compare with, once.
    let roof = geos.map(|g| Roof {
        geos: g,
        by_pitch: crate::quantities::area_by_pitch_in(g, project),
        heights: crate::quantities::heights_of(g, project),
        roof_area: crate::quantities::roof_totals_of(g, project).roof_area,
        cut_plan: g
            .iter()
            .flat_map(|geo| &geo.openings)
            .filter(|o| o.kind != crate::result::OpeningKind::Dormer)
            .map(|o| o.plan_area)
            .filter(|a| a.is_finite())
            .sum(),
        failed: failed_parts(project, g),
    });
    for r in readings {
        let target = CheckTarget {
            reading: Some(r.id),
            part: r.part,
            wall: r.wall,
            sheet: r.sheet,
            ..Default::default()
        };
        let in_range = r.in_range();
        let (unit, tolerance) = unit_and_tolerance(r);
        let base = CheckItem {
            detail: Some(r.kind.code().to_string()),
            target: Some(target),
            // A value out of range (from a file) is not printed: it may not
            // even round to a finite number.
            expected: in_range.then(|| round(r.value, 3)),
            unit: Some(unit),
            unsure: Some(r.unsure),
            pitch_deg: r
                .pitch_deg
                .filter(|_| in_range && r.kind == ReadingKind::AreaByPitch)
                .map(|p| round(p, 2)),
            ..CheckItem::new("evidence_reading", GROUP, Status::Ok)
        };
        let missing = r.sheet.is_some_and(|s| s >= sheets)
            || r.part.is_some_and(|p| p >= project.parts.len())
            || (r.wall.is_some() && wall(project, r).is_none())
            || (r.kind.needs_part() && r.part.is_none())
            || (r.kind.needs_wall() && r.wall.is_none());
        let actual = if !in_range {
            // Evidence is metadata: a bad value from a file makes its own
            // item, not the roof, `cannot_check` (ERR-005).
            Actual::Cannot("out_of_range")
        } else if missing {
            Actual::Cannot("target_missing")
        } else {
            actual(project, r, roof.as_ref())
        };
        let tolerance = round(tolerance, 4);
        out.push(match actual {
            Actual::Cannot(reason) => CheckItem {
                status: Status::CannotCheck,
                reason: Some(reason),
                tolerance: in_range.then_some(tolerance),
                ..base
            },
            Actual::Value(a) if !(a.is_finite() && r.value.is_finite()) => CheckItem {
                status: Status::CannotCheck,
                reason: Some("not_calculated"),
                ..base
            },
            Actual::Value(a) => {
                // Compared unrounded (MATH-003); the status follows the
                // printed difference and tolerance (MATH-004).
                let d = round(a - r.value, 4);
                let status = if d.abs() <= tolerance {
                    Status::Ok
                } else {
                    Status::Warning
                };
                CheckItem {
                    status,
                    actual: Some(round(a, 3)),
                    difference: Some(d),
                    tolerance: Some(tolerance),
                    ..base
                }
            }
        });
    }
}

/// The calculation the readings compare with.
struct Roof<'a> {
    geos: &'a [RoofGeometry],
    by_pitch: Vec<(f64, f64)>,
    heights: Vec<crate::quantities::PartHeights>,
    roof_area: f64,
    /// The plan area the roof windows, chimneys and holes took away, m²
    /// (a drawing's plan area does not deduct them, MATH-002).
    cut_plan: f64,
    /// Parts without a roof: an input the engine cannot use or an error.
    failed: Vec<bool>,
}

/// Which parts have no roof (BUG-7): an input problem of the part or an
/// error of its calculation.
fn failed_parts(project: &Project, geos: &[RoofGeometry]) -> Vec<bool> {
    let mut failed: Vec<bool> = (0..project.parts.len())
        .map(|i| geos.get(i).is_none_or(|g| g.error.is_some()))
        .collect();
    for p in project.problems() {
        if p.item == crate::model::ProblemItem::Part
            && let Some(f) = failed.get_mut(p.index)
        {
            *f = true;
        }
    }
    failed
}

/// The unit of a reading and its tolerance.
pub fn unit_and_tolerance(r: &Reading) -> (&'static str, f64) {
    let v = if r.value.is_finite() {
        r.value.abs()
    } else {
        0.0
    };
    match r.kind {
        ReadingKind::RoofArea | ReadingKind::PlanArea | ReadingKind::AreaByPitch => {
            ("m2", (v * RELATIVE_TOL).max(AREA_TOL_M2))
        }
        ReadingKind::RidgeHeight | ReadingKind::EaveHeight => ("m", HEIGHT_TOL_M),
        ReadingKind::Pitch => ("deg", PITCH_TOL_DEG),
        ReadingKind::Overhang => ("m", OVERHANG_TOL_M),
        ReadingKind::WallLength | ReadingKind::ExtentX | ReadingKind::ExtentY => {
            ("m", (v * RELATIVE_TOL).max(LENGTH_TOL_M))
        }
    }
}

/// The wall a reading names, with its index.
fn wall<'a>(project: &'a Project, r: &Reading) -> Option<&'a crate::model::EdgeDef> {
    project.parts.get(r.part?)?.edges.get(r.wall?)
}

/// The length of wall `i` of `part`'s walls.
fn wall_length(edges: &[crate::model::EdgeDef], i: usize) -> Option<f64> {
    let a = edges.get(i)?.start;
    let b = edges.get((i + 1) % edges.len())?.start;
    Some((b.x - a.x).hypot(b.y - a.y))
}

/// The unrounded heights of the level eave lines of part `part`.
fn level_eaves(geos: &[RoofGeometry], part: usize) -> Vec<f64> {
    geos.get(part).map_or_else(Vec::new, |g| {
        g.lines
            .iter()
            .filter(|l| l.kind == LineKind::Eave && (l.a[2] - l.b[2]).abs() < 0.005)
            .map(|l| (l.a[2] + l.b[2]) / 2.0)
            .filter(|z| z.is_finite())
            .collect()
    })
}

/// The candidate nearest to the reading's value, if any.
fn nearest(r: &Reading, candidates: impl IntoIterator<Item = f64>) -> Option<f64> {
    candidates
        .into_iter()
        .filter(|v| v.is_finite())
        .min_by(|a, b| (a - r.value).abs().total_cmp(&(b - r.value).abs()))
}

fn actual(project: &Project, r: &Reading, roof: Option<&Roof>) -> Actual {
    use Actual::{Cannot, Value};
    let not_calculated = Cannot("not_calculated");
    // A whole-job area with a building without roof is no area of the
    // job (BUG-7); a height of a building without roof neither.
    let whole_job = || roof.filter(|c| !c.failed.iter().any(|&f| f));
    let of_part = || {
        roof.filter(|c| {
            r.part
                .is_some_and(|p| !c.failed.get(p).copied().unwrap_or(true))
        })
    };
    match r.kind {
        ReadingKind::RoofArea => whole_job().map_or(not_calculated, |c| Value(c.roof_area)),
        // The roof's plan projection with the overhangs: the faces' plan
        // areas with the windows, chimneys and holes added back (MATH-002).
        ReadingKind::PlanArea => whole_job().map_or(not_calculated, |c| {
            Value(
                c.cut_plan
                    + c.by_pitch
                        .iter()
                        .map(|&(p, a)| {
                            if p >= 89.999 {
                                0.0
                            } else {
                                a * p.to_radians().cos()
                            }
                        })
                        .sum::<f64>(),
            )
        }),
        ReadingKind::AreaByPitch => {
            let Some(c) = whole_job() else {
                return not_calculated;
            };
            let Some(want) = r.pitch_deg.filter(|p| p.is_finite()) else {
                return Cannot("target_missing");
            };
            // Every pitch group within the tolerance (MATH-002): pitches
            // derived from a height come out a few hundredths apart.
            let near: Vec<f64> = c
                .by_pitch
                .iter()
                .filter(|(p, _)| (p - want).abs() <= PITCH_GROUP_TOL_DEG + 1e-9)
                .map(|&(_, a)| a)
                .collect();
            if near.is_empty() {
                Cannot("no_pitch_group")
            } else {
                Value(near.iter().sum())
            }
        }
        ReadingKind::RidgeHeight => {
            let Some(c) = of_part() else {
                return not_calculated;
            };
            match r.part.and_then(|p| c.heights.get(p)).and_then(|h| h.top) {
                Some(t) => Value(t),
                None => not_calculated,
            }
        }
        ReadingKind::EaveHeight => {
            if let Some(e) = wall(project, r) {
                // A half-hip's eave is a height of its wall too (MATH-001).
                let half = e.half_hip.as_ref().map(|h| h.height);
                return nearest(r, std::iter::once(e.eave_height).chain(half))
                    .map_or(Cannot("target_missing"), Value);
            }
            // The part's level eave nearest to the reading, unrounded
            // (MATH-003: the same answer as with its wall).
            let Some(c) = of_part() else {
                return not_calculated;
            };
            r.part
                .and_then(|p| nearest(r, level_eaves(c.geos, p)))
                .map_or(not_calculated, Value)
        }
        ReadingKind::Pitch => {
            let Some(e) = wall(project, r) else {
                return Cannot("target_missing");
            };
            // Any pitch of the wall (MATH-001): below and above its
            // breaks, its half-hip. A gable has no roof pitch (90° marks
            // it), only its half-hip has one.
            let gable = e.is_gable();
            let pitches = (!gable)
                .then_some(e.pitch_deg)
                .into_iter()
                .chain(e.breaks.iter().map(|b| b.pitch_deg))
                .chain(e.half_hip.as_ref().map(|h| h.pitch_deg))
                .filter(|p| *p < crate::model::GABLE_PITCH_DEG);
            match nearest(r, pitches) {
                Some(p) => Value(p),
                None if gable => Cannot("gable_wall"),
                None => Cannot("target_missing"),
            }
        }
        ReadingKind::Overhang => {
            wall(project, r).map_or(Cannot("target_missing"), |e| Value(e.overhang))
        }
        ReadingKind::WallLength => {
            let edges = r.part.and_then(|p| project.parts.get(p)).map(|p| &p.edges);
            edges
                .and_then(|e| wall_length(e, r.wall?))
                .map_or(Cannot("target_missing"), Value)
        }
        ReadingKind::ExtentX | ReadingKind::ExtentY => {
            let parts: Vec<&crate::model::RoofPart> = match r.part {
                Some(p) => project.parts.get(p).into_iter().collect(),
                None => project.parts.iter().collect(),
            };
            let along = |p: crate::geom::Point2| {
                if r.kind == ReadingKind::ExtentX {
                    p.x
                } else {
                    p.y
                }
            };
            let (lo, hi) = parts
                .iter()
                .flat_map(|p| p.edges.iter().map(|e| along(e.start)))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                });
            if lo.is_finite() && hi.is_finite() {
                Value(hi - lo)
            } else {
                Cannot("target_missing")
            }
        }
    }
}
