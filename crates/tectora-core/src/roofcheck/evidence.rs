//! The evidence group: every value the builder read from the drawings
//! against the calculation, with its tolerance.
//!
//! The tolerances are starting values (plan A2), to be measured on real
//! drawings: areas 1 % or 0.05 m², heights 0.02 m, lengths and extents
//! 1 % or 0.02 m, overhangs 0.02 m, pitches 0.1°. "1 % or x" is the larger
//! of the two, 1 % of the drawing's value.

use crate::model::{Project, Reading, ReadingKind};
use crate::result::RoofGeometry;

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
    let by_pitch = geos.map(|g| crate::quantities::area_by_pitch_in(g, project));
    let heights = geos.map(|g| crate::quantities::heights_of(g, project));
    let totals = geos.map(|g| crate::quantities::roof_totals_of(g, project));
    for r in readings {
        let target = CheckTarget {
            reading: Some(r.id),
            part: r.part,
            wall: r.wall,
            sheet: r.sheet,
            ..Default::default()
        };
        let (unit, tolerance) = unit_and_tolerance(r);
        let base = CheckItem {
            detail: Some(r.kind.code().to_string()),
            target: Some(target),
            expected: Some(round(r.value, 3)),
            unit: Some(unit),
            unsure: Some(r.unsure),
            pitch_deg: r
                .pitch_deg
                .filter(|p| p.is_finite() && r.kind == ReadingKind::AreaByPitch)
                .map(|p| round(p, 2)),
            ..CheckItem::new("evidence_reading", GROUP, Status::Ok)
        };
        let missing = r.sheet.is_some_and(|s| s >= sheets)
            || r.part.is_some_and(|p| p >= project.parts.len())
            || (r.wall.is_some() && wall(project, r).is_none())
            || (r.kind.needs_part() && r.part.is_none())
            || (r.kind.needs_wall() && r.wall.is_none());
        let actual = if missing {
            Actual::Cannot("target_missing")
        } else {
            actual(
                project,
                r,
                by_pitch.as_deref(),
                heights.as_deref(),
                totals.as_ref().map(|t| t.roof_area),
            )
        };
        out.push(match actual {
            Actual::Cannot(reason) => CheckItem {
                status: Status::CannotCheck,
                reason: Some(reason),
                tolerance: Some(round(tolerance, 4)),
                ..base
            },
            Actual::Value(a) if !(a.is_finite() && r.value.is_finite()) => CheckItem {
                status: Status::CannotCheck,
                reason: Some("not_calculated"),
                ..base
            },
            Actual::Value(a) => {
                let d = a - r.value;
                let status = if d.abs() <= tolerance + 1e-9 {
                    Status::Ok
                } else {
                    Status::Warning
                };
                CheckItem {
                    status,
                    actual: Some(round(a, 3)),
                    difference: Some(round(d, 3)),
                    tolerance: Some(round(tolerance, 4)),
                    ..base
                }
            }
        });
    }
}

/// The unit of a reading and its tolerance.
fn unit_and_tolerance(r: &Reading) -> (&'static str, f64) {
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

fn actual(
    project: &Project,
    r: &Reading,
    by_pitch: Option<&[(f64, f64)]>,
    heights: Option<&[crate::quantities::PartHeights]>,
    roof_area: Option<f64>,
) -> Actual {
    use Actual::{Cannot, Value};
    let roof = Cannot("not_calculated");
    match r.kind {
        ReadingKind::RoofArea => roof_area.map_or(roof, Value),
        ReadingKind::PlanArea => by_pitch.map_or(roof, |g| {
            Value(
                g.iter()
                    .map(|&(p, a)| {
                        if p >= 89.999 {
                            0.0
                        } else {
                            a * p.to_radians().cos()
                        }
                    })
                    .sum(),
            )
        }),
        ReadingKind::AreaByPitch => {
            let Some(g) = by_pitch else { return roof };
            let Some(want) = r.pitch_deg.filter(|p| p.is_finite()) else {
                return Cannot("target_missing");
            };
            g.iter()
                .find(|(p, _)| (p - want).abs() <= PITCH_GROUP_TOL_DEG + 1e-9)
                .map_or(Cannot("no_pitch_group"), |&(_, a)| Value(a))
        }
        ReadingKind::RidgeHeight => {
            let Some(h) = heights else { return roof };
            match r.part.and_then(|p| h.get(p)).and_then(|h| h.top) {
                Some(t) => Value(t),
                None => roof,
            }
        }
        ReadingKind::EaveHeight => {
            if let Some(e) = wall(project, r) {
                return Value(e.eave_height);
            }
            // The part's level eave nearest to the reading.
            let Some(h) = heights else { return roof };
            r.part
                .and_then(|p| h.get(p))
                .and_then(|h| {
                    h.eaves
                        .iter()
                        .copied()
                        .min_by(|a, b| (a - r.value).abs().total_cmp(&(b - r.value).abs()))
                })
                .map_or(roof, Value)
        }
        ReadingKind::Pitch => {
            wall(project, r).map_or(Cannot("target_missing"), |e| Value(e.pitch_deg))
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
