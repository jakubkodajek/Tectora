//! The drawing group: how much of each wall, and of the ridges, hips and
//! valleys of the calculated roof, lies on the drawn lines of a roof plan.
//!
//! A wall has two candidate lines on a roof plan, the wall line and the
//! eave line (the wall pushed out by its overhang; a roof plan often draws
//! only that one): the larger share counts. Roof lines are measured on
//! their plan projection. An `ok` is no proof: any drawn line along a
//! roof line counts (tile hatching), so a `warning` is the signal.
//!
//! The threshold and the tolerance are starting values taken from
//! `trace_outline`'s own rule (plan A1), to be measured on real drawings.

use crate::geom::{Point2, signed_area};
use crate::model::{Project, SheetRole};
use crate::result::{LineKind, RoofGeometry};

use super::{CheckItem, CheckTarget, Checked, CheckedSheet, SheetFit, SheetLines, Status, round};

const GROUP: &str = "drawing";

/// Share under which a line is not on the drawing.
pub const SHARE_THRESHOLD: f64 = 0.5;
/// Smallest tolerance across a line on the sheet, mm.
pub const MIN_LINE_TOL_MM: f64 = 0.5;
/// Tolerance across a line in reality, mm (5 cm).
pub const REAL_LINE_TOL_MM: f64 = 50.0;
/// Shortest wall that is a wall, m (shorter ones are direction markers).
pub const MIN_WALL_M: f64 = 0.01;
/// Largest sheet, mm: a roof lying wholly outside the page (or 0..this
/// when the page size is not known) is off it (a wrong scale or origin),
/// and is not measured.
pub const MAX_SHEET_MM: f64 = 10_000.0;
/// Most roof plans the drawing checks read in one call.
pub const MAX_CHECKED_SHEETS: usize = 4;

/// The tolerance across a line at `scale`: 5 cm in reality, at least
/// 0.5 mm on the sheet.
pub fn line_tolerance_mm(scale: f64) -> f64 {
    (REAL_LINE_TOL_MM / scale).max(MIN_LINE_TOL_MM)
}

/// The sheet point (mm) of model point `p` (m).
pub fn to_sheet(fit: &SheetFit, p: Point2) -> [f64; 2] {
    let k = 1000.0 / fit.scale;
    [
        fit.origin_sheet_mm[0] + p.x * k,
        fit.origin_sheet_mm[1] - p.y * k,
    ]
}

/// The evidence's roof plans with a measured scale and origin, as the app
/// and `check_roof` without a `sheet` take them: index and fit. At most
/// [`MAX_CHECKED_SHEETS`]; a sheet whose numbers are out of range or whose
/// file name is empty (from a file) is left out ([`unchecked_roof_plans`] names both).
pub fn registered_roof_plans(project: &Project) -> Vec<(usize, SheetFit)> {
    fitted_roof_plans(project)
        .filter(|(_, _, ok)| *ok)
        .map(|(i, fit, _)| (i, fit))
        .take(MAX_CHECKED_SHEETS)
        .collect()
}

/// Every roof plan of the evidence with a scale and an origin: index, fit
/// and whether its numbers are in range.
fn fitted_roof_plans(project: &Project) -> impl Iterator<Item = (usize, SheetFit, bool)> + '_ {
    project
        .evidence
        .iter()
        .flat_map(|e| e.sheets.iter().enumerate())
        .filter(|(_, s)| s.role == SheetRole::RoofPlan)
        .filter_map(|(i, s)| {
            Some((
                i,
                SheetFit {
                    scale: s.scale?,
                    origin_sheet_mm: s.origin_sheet_mm?,
                },
                s.in_range() && !s.file.is_empty(),
            ))
        })
}

/// The evidence's sheets the drawing checks do not read, with the reason:
/// `no_file_name` for a sheet whose file name was nothing but control or
/// invisible characters (from a file; cleaned to nothing on load, fix-r2),
/// `out_of_range` for a sheet whose page, scale or origin is out of range
/// (from a file, ERR-005), `too_many_sheets` for a roof plan with a scale
/// and an origin past the first [`MAX_CHECKED_SHEETS`] (ERR-002).
pub fn unchecked_roof_plans(project: &Project) -> Vec<(usize, &'static str)> {
    let mut out: Vec<(usize, &'static str)> = project
        .evidence
        .iter()
        .flat_map(|e| e.sheets.iter().enumerate())
        .filter_map(|(i, s)| {
            if s.file.is_empty() {
                Some((i, "no_file_name"))
            } else if !s.in_range() {
                Some((i, "out_of_range"))
            } else {
                None
            }
        })
        .collect();
    out.extend(
        fitted_roof_plans(project)
            .filter(|(_, _, ok)| *ok)
            .skip(MAX_CHECKED_SHEETS)
            .map(|(i, _, _)| (i, "too_many_sheets")),
    );
    out.sort_by_key(|&(i, _)| i);
    out
}

/// One wall to measure: its index, its line and its eave line (model m).
struct Wall {
    part: usize,
    index: usize,
    line: (Point2, Point2),
    eave: Option<(Point2, Point2)>,
}

/// The walls of every part, longer than [`MIN_WALL_M`], with their eave
/// lines: each wall pushed out by its overhang, ended where it meets its
/// neighbours' pushed-out lines.
fn walls(project: &Project) -> Vec<Wall> {
    let mut out = Vec::new();
    for (pi, part) in project.parts.iter().enumerate() {
        let n = part.edges.len();
        if n < 3 {
            continue;
        }
        let pts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
        if !pts.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
            continue;
        }
        let ccw = signed_area(&pts) >= 0.0;
        let real: Vec<usize> = (0..n)
            .filter(|&i| seg_len(pts[i], pts[(i + 1) % n]) >= MIN_WALL_M)
            .collect();
        // The pushed-out line of wall `i`: a point on it and its direction.
        let offset = |i: usize| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let len = seg_len(a, b);
            let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
            // Outward normal: right of the direction for a ccw loop.
            let (nx, ny) = if ccw { (uy, -ux) } else { (-uy, ux) };
            let ov = part.edges[i].overhang;
            let ov = if ov.is_finite() { ov.max(0.0) } else { 0.0 };
            (
                Point2::new(a.x + nx * ov, a.y + ny * ov),
                Point2::new(b.x + nx * ov, b.y + ny * ov),
                ov,
            )
        };
        for (k, &i) in real.iter().enumerate() {
            let line = (pts[i], pts[(i + 1) % n]);
            let (a, b, ov) = offset(i);
            let eave = (ov > 0.0).then(|| {
                let m = real.len();
                let prev = real[(k + m - 1) % m];
                let next = real[(k + 1) % m];
                let (pa, pb, pov) = offset(prev);
                let (na, nb, nov) = offset(next);
                let reach = 10.0 * ov.max(pov).max(nov) + 1.0;
                let start = meet((pa, pb), (a, b))
                    .filter(|q| seg_len(*q, line.0) <= reach)
                    .unwrap_or(a);
                let end = meet((a, b), (na, nb))
                    .filter(|q| seg_len(*q, line.1) <= reach)
                    .unwrap_or(b);
                (start, end)
            });
            out.push(Wall {
                part: pi,
                index: i,
                line,
                eave,
            });
        }
    }
    out
}

fn seg_len(a: Point2, b: Point2) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// Where the lines through `p` and `q` meet; none when (nearly) parallel.
fn meet(p: (Point2, Point2), q: (Point2, Point2)) -> Option<Point2> {
    let (d1x, d1y) = (p.1.x - p.0.x, p.1.y - p.0.y);
    let (d2x, d2y) = (q.1.x - q.0.x, q.1.y - q.0.y);
    let den = d1x * d2y - d1y * d2x;
    let scale = d1x.hypot(d1y) * d2x.hypot(d2y);
    // Also refused when `den` is no number.
    if den.abs().partial_cmp(&(1e-9 * scale)) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let t = ((q.0.x - p.0.x) * d2y - (q.0.y - p.0.y) * d2x) / den;
    let r = Point2::new(p.0.x + t * d1x, p.0.y + t * d1y);
    (r.x.is_finite() && r.y.is_finite()).then_some(r)
}

/// The ridges, hips and valleys of every part, plan ends and part.
fn roof_lines(geos: &[RoofGeometry]) -> Vec<(usize, LineKind, Point2, Point2)> {
    geos.iter()
        .enumerate()
        .flat_map(|(pi, g)| {
            g.lines
                .iter()
                .filter(|l| matches!(l.kind, LineKind::Ridge | LineKind::Hip | LineKind::Valley))
                .map(move |l| {
                    (
                        pi,
                        l.kind,
                        Point2::new(l.a[0], l.a[1]),
                        Point2::new(l.b[0], l.b[1]),
                    )
                })
        })
        .filter(|(_, _, a, b)| {
            [a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite()) && seg_len(*a, *b) >= MIN_WALL_M
        })
        .collect()
}

fn kind_name(k: LineKind) -> &'static str {
    match k {
        LineKind::Ridge => "ridge",
        LineKind::Hip => "hip",
        _ => "valley",
    }
}

/// The share `lines` gives a model segment, clamped to 0..=1 (anything
/// that is no number is 0).
fn share(lines: &dyn super::DrawnLines, fit: &SheetFit, a: Point2, b: Point2, tol: f64) -> f64 {
    let s = lines.share(to_sheet(fit, a), to_sheet(fit, b), tol);
    if s.is_finite() {
        s.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(super) fn items(
    project: &Project,
    geos: Option<&[RoofGeometry]>,
    sheets: &[(usize, SheetFit, SheetLines)],
    no_sheet: &'static str,
    out: &mut Vec<CheckItem>,
    checked: &mut Checked,
) {
    let one = |reason: &'static str, sheet: Option<usize>| CheckItem {
        target: sheet.map(|s| CheckTarget {
            sheet: Some(s),
            ..Default::default()
        }),
        ..CheckItem::cannot("drawing_not_checked", GROUP, reason)
    };
    let ev_sheets = project.evidence.as_ref().map(|e| e.sheets.as_slice());
    // The roof plans not read, each said (ERR-002, ERR-005).
    for (idx, reason) in unchecked_roof_plans(project) {
        out.push(CheckItem {
            file: ev_sheets.and_then(|s| s.get(idx)).map(|s| s.file.clone()),
            ..one(reason, Some(idx))
        });
    }
    if sheets.is_empty() {
        out.push(one(no_sheet, None));
        return;
    }
    let walls = walls(project);
    let lines = geos.map(roof_lines).unwrap_or_default();
    for (idx, fit, sheet_lines) in sheets.iter().take(MAX_CHECKED_SHEETS) {
        let idx = *idx;
        let known = ev_sheets.and_then(|s| s.get(idx));
        checked.sheets.push(CheckedSheet {
            sheet: idx,
            file: known.map(|s| s.file.clone()),
            page: known.map(|s| s.page),
            lines_read: matches!(sheet_lines, SheetLines::Lines(_)),
        });
        let lines_of = match sheet_lines {
            SheetLines::Unavailable(reason) => {
                out.push(one(reason, Some(idx)));
                continue;
            }
            SheetLines::Lines(l) => *l,
        };
        if !(fit.scale.is_finite()
            && fit.scale > 0.0
            && fit.origin_sheet_mm.iter().all(|v| v.is_finite()))
        {
            out.push(one("roof_off_sheet", Some(idx)));
            continue;
        }
        if off_sheet(fit, lines_of.page_mm(), &walls, &lines) {
            out.push(one("roof_off_sheet", Some(idx)));
            continue;
        }
        let tol = line_tolerance_mm(fit.scale);
        for w in &walls {
            let on_wall = share(lines_of, fit, w.line.0, w.line.1, tol);
            let on_eave = w.eave.map_or(0.0, |(a, b)| share(lines_of, fit, a, b, tol));
            let (actual, on) = if on_eave > on_wall {
                (on_eave, "eave")
            } else {
                (on_wall, "wall")
            };
            // The status follows the printed share (MATH-004).
            let actual = round(actual, 2);
            out.push(CheckItem {
                target: Some(CheckTarget {
                    part: Some(w.part),
                    wall: Some(w.index),
                    sheet: Some(idx),
                    ..Default::default()
                }),
                actual: Some(actual),
                threshold: Some(SHARE_THRESHOLD),
                on: Some(on),
                unit: Some("share"),
                ..CheckItem::new("outline_on_drawing", GROUP, status(actual))
            });
        }
        if geos.is_none() {
            out.push(one("not_calculated", Some(idx)));
            continue;
        }
        for kind in [LineKind::Ridge, LineKind::Hip, LineKind::Valley] {
            let of_kind: Vec<_> = lines.iter().filter(|l| l.1 == kind).collect();
            if of_kind.is_empty() {
                continue;
            }
            let (mut on, mut total, mut below) = (0.0, 0.0, Vec::new());
            for &&(pi, _, a, b) in &of_kind {
                let len = seg_len(a, b);
                let s = share(lines_of, fit, a, b, tol);
                on += s * len;
                total += len;
                let s = round(s, 2);
                if s < SHARE_THRESHOLD {
                    below.push(CheckItem {
                        detail: Some(kind_name(kind).into()),
                        target: Some(CheckTarget {
                            part: Some(pi),
                            sheet: Some(idx),
                            ..Default::default()
                        }),
                        actual: Some(s),
                        threshold: Some(SHARE_THRESHOLD),
                        a: Some([round(a.x, 2), round(a.y, 2)]),
                        b: Some([round(b.x, 2), round(b.y, 2)]),
                        length: Some(round(len, 2)),
                        unit: Some("share"),
                        ..CheckItem::new("roof_line_on_drawing", GROUP, Status::Warning)
                    });
                }
            }
            let actual = round(if total > 0.0 { on / total } else { 0.0 }, 2);
            // The status follows the printed share (MATH-004); each line
            // under the threshold is its own warning below.
            out.push(CheckItem {
                detail: Some(kind_name(kind).into()),
                target: Some(CheckTarget {
                    sheet: Some(idx),
                    ..Default::default()
                }),
                actual: Some(actual),
                threshold: Some(SHARE_THRESHOLD),
                lines: Some(of_kind.len()),
                below: Some(below.len()),
                unit: Some("share"),
                ..CheckItem::new("roof_lines_on_drawing", GROUP, status(actual))
            });
            out.extend(below);
        }
    }
}

fn status(share: f64) -> Status {
    if share < SHARE_THRESHOLD {
        Status::Warning
    } else {
        Status::Ok
    }
}

/// Whether the walls and roof lines lie wholly outside the page (`page`,
/// mm, when known; at most [`MAX_SHEET_MM`]), or there is nothing to place.
fn off_sheet(
    fit: &SheetFit,
    page: Option<[f64; 2]>,
    walls: &[Wall],
    lines: &[(usize, LineKind, Point2, Point2)],
) -> bool {
    let points = walls
        .iter()
        .flat_map(|w| [w.line.0, w.line.1])
        .chain(
            walls
                .iter()
                .filter_map(|w| w.eave)
                .flat_map(|(a, b)| [a, b]),
        )
        .chain(lines.iter().flat_map(|l| [l.2, l.3]));
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in points {
        let s = to_sheet(fit, p);
        for k in 0..2 {
            lo[k] = lo[k].min(s[k]);
            hi[k] = hi[k].max(s[k]);
        }
    }
    if !(lo.iter().chain(&hi).all(|v| v.is_finite())) {
        // No point at all: nothing is off the sheet.
        return false;
    }
    let size = |k: usize| {
        page.map(|p| p[k])
            .filter(|v| v.is_finite() && *v > 0.0)
            .map_or(MAX_SHEET_MM, |v| v.min(MAX_SHEET_MM))
    };
    (0..2).any(|k| hi[k] < 0.0 || lo[k] > size(k))
}
