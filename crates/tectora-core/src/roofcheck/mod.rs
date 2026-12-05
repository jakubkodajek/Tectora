//! The roof check (ADR 0010): a deterministic check of a job, no model in
//! it, shared by MCP `check_roof` and the app's Results tab. It answers a
//! list of items, each with a stable `code`, a `status` (`ok`, `warning`,
//! `cannot_check`), the numbers behind it and what it is about.
//!
//! Groups: the calculation's errors, warnings and notices ([`calc`]); the
//! fit of the walls and of the ridges, hips and valleys to the drawn lines
//! of a roof plan ([`drawing`]); the values the builder read from the
//! drawings against the calculation ([`evidence`]); a few facts about the
//! job ([`process`]).
//!
//! The drawn lines reach the check through [`DrawnLines`], which the MCP
//! server implements with its PDF reader in a capped worker: the core
//! reads no PDF. The app passes [`SheetLines::Unavailable`] and its drawing
//! items answer `cannot_check` / `drawing_not_read_here`.
//!
//! Not this module: `check/`, the plausibility of a calculated roof, whose
//! warnings this check reports.

use serde::Serialize;

use crate::commands::CommandError;
use crate::model::Project;
use crate::result::RoofGeometry;
use crate::store::Attachment;

mod calc;
pub mod drawing;
pub mod evidence;
mod process;

/// Most items of one answer; over it the rest is dropped (`truncated`),
/// warnings kept first.
pub const MAX_ITEMS: usize = 1000;

/// The drawn lines of one sheet (mm, y down), as the check needs them.
pub trait DrawnLines {
    /// Share (0..=1) of the sheet segment a-b (mm) lying on drawn lines,
    /// within `tol_mm` across the line.
    fn share(&self, a: [f64; 2], b: [f64; 2], tol_mm: f64) -> f64;

    /// The page's width and height, mm, when known: a roof wholly off the
    /// page is `roof_off_sheet` (BUG-2). Unknown: [`drawing::MAX_SHEET_MM`].
    fn page_mm(&self) -> Option<[f64; 2]> {
        None
    }
}

/// Where the model lies on a sheet: `sheet = origin + (x*k, -y*k)` with
/// `k = 1000 / scale`, as `view_drawing`'s overlay places the roof.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetFit {
    /// Plot scale denominator (100 for 1:100).
    pub scale: f64,
    /// The sheet point (mm) of the model's (0, 0).
    pub origin_sheet_mm: [f64; 2],
}

/// The lines of a sheet, or why there are none.
pub enum SheetLines<'a> {
    Lines(&'a dyn DrawnLines),
    /// A `cannot_check` reason code: `sheet_unreadable`, `no_vector_lines`,
    /// `drawing_not_read_here`, …
    Unavailable(&'static str),
}

/// An item's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    CannotCheck,
    Warning,
}

/// What an item is about.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CheckTarget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wall: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub walls: Option<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectRef>,
    /// A reading's id ([`crate::model::Reading::id`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<u32>,
    /// Index into the evidence's sheets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<usize>,
}

/// A dormer, chimney, window, opening, tower or hand-drawn face.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ObjectRef {
    pub kind: &'static str,
    pub index: usize,
}

/// One finding of the check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckItem {
    pub code: &'static str,
    pub group: &'static str,
    pub status: Status,
    /// The existing stable sub-code: a warning kind, an error kind, a
    /// reading kind, a line kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Why it cannot be checked (`cannot_check` items).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<CheckTarget>,
    /// The drawing's value (a reading).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<f64>,
    /// The calculation's value, or the share on the drawing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<f64>,
    /// `actual - expected`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difference: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    /// `m`, `m2`, `deg` or `share`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'static str>,
    /// Which candidate line of a wall lies on the drawing: `wall` or `eave`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below: Option<usize>,
    /// A roof line's plan ends, m.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<[f64; 2]>,
    /// A roof line's plan length, m.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// A sheet's file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// A reading marked unsure by the builder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsure: Option<bool>,
    /// The pitch group of an `area_by_pitch` reading, degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    /// The calculation's warning or notice of a `calc_warning` /
    /// `calc_notice` item, as `calc` gives it (its second face, line code,
    /// every tower; ERR-002 of the release-0.13.0 review).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<crate::check::RoofWarning>,
    /// The pitch break of a `break_above_ridge` input notice, from 0.
    #[serde(rename = "break", skip_serializing_if = "Option::is_none")]
    pub brk: Option<usize>,
}

impl CheckItem {
    /// An item with nothing but its code, group and status.
    pub fn new(code: &'static str, group: &'static str, status: Status) -> Self {
        CheckItem {
            code,
            group,
            status,
            detail: None,
            reason: None,
            target: None,
            expected: None,
            actual: None,
            difference: None,
            tolerance: None,
            threshold: None,
            unit: None,
            on: None,
            lines: None,
            below: None,
            a: None,
            b: None,
            length: None,
            file: None,
            unsure: None,
            pitch_deg: None,
            warning: None,
            brk: None,
        }
    }

    /// A `cannot_check` item with its reason.
    pub fn cannot(code: &'static str, group: &'static str, reason: &'static str) -> Self {
        CheckItem {
            reason: Some(reason),
            ..Self::new(code, group, Status::CannotCheck)
        }
    }

    fn numbers(&self) -> impl Iterator<Item = f64> + '_ {
        [
            self.expected,
            self.actual,
            self.difference,
            self.tolerance,
            self.threshold,
            self.length,
            self.pitch_deg,
            self.warning.as_ref().map(|w| w.value),
        ]
        .into_iter()
        .flatten()
        .chain(self.a.into_iter().flatten())
        .chain(self.b.into_iter().flatten())
    }
}

/// The items per status, and the readings marked unsure.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Counts {
    pub ok: usize,
    pub warning: usize,
    pub cannot_check: usize,
    pub unsure: usize,
}

/// One sheet the drawing checks used.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckedSheet {
    pub sheet: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    pub lines_read: bool,
}

/// What the check could look at.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Checked {
    /// The roof was calculated.
    pub calculation: bool,
    /// The job has readings to compare.
    pub evidence: bool,
    pub sheets: Vec<CheckedSheet>,
}

/// The answer of the check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoofCheck {
    /// The worst item: `warning` over `cannot_check` over `ok`.
    pub status: Status,
    pub counts: Counts,
    pub checked: Checked,
    /// The design the check ran on ([`crate::snapshot::input_digest`]).
    pub design_digest: String,
    pub items: Vec<CheckItem>,
    /// Items were dropped over [`MAX_ITEMS`].
    pub truncated: bool,
}

/// Checks `project` with its calculation `roofs` (or why there is none),
/// the job's `attachments` and the drawn lines of the roof-plan `sheets`
/// (index into the evidence's sheets, where the model lies on it, its
/// lines). Never panics on bad input: every number of the answer is
/// finite.
pub fn run(
    project: &Project,
    roofs: &Result<Vec<RoofGeometry>, CommandError>,
    attachments: &[Attachment],
    sheets: &[(usize, SheetFit, SheetLines)],
) -> RoofCheck {
    run_with(project, roofs, attachments, sheets, "no_sheet")
}

/// [`run`] with the reason the drawing checks give when no sheet is
/// passed (the app's `drawing_not_read_here`; [`run`] gives `no_sheet`).
pub fn run_with(
    project: &Project,
    roofs: &Result<Vec<RoofGeometry>, CommandError>,
    attachments: &[Attachment],
    sheets: &[(usize, SheetFit, SheetLines)],
    no_sheet: &'static str,
) -> RoofCheck {
    run_listed(project, roofs, Some(attachments), sheets, no_sheet)
}

/// Whether the job's evidence is over its counts (from a file): the
/// check then reads none of it, so no work grows with its size.
pub fn evidence_over_limit(project: &Project) -> bool {
    project
        .evidence
        .as_ref()
        .is_some_and(|e| e.count_problem().is_some())
}

/// [`run_with`] with the job's files as listed: `None` when they could
/// not be listed (ERR-003): the sheets are then not called "not attached",
/// the process group says the files could not be read.
pub fn run_listed(
    project: &Project,
    roofs: &Result<Vec<RoofGeometry>, CommandError>,
    attachments: Option<&[Attachment]>,
    sheets: &[(usize, SheetFit, SheetLines)],
    no_sheet: &'static str,
) -> RoofCheck {
    let geos = roofs.as_ref().ok().map(Vec::as_slice);
    let mut items = Vec::new();
    calc::items(project, roofs, &mut items);
    // A job over the limits (`check_input` refused it): its reason alone,
    // first, and nothing walked over its walls or readings (ARCH-001).
    if let Err(e) = roofs
        && matches!(e.code, "too_many" | "out_of_range")
    {
        return finish(project, items, Checked::default());
    }
    let over = evidence_over_limit(project);
    let mut checked = Checked {
        calculation: geos.is_some(),
        evidence: !over
            && project
                .evidence
                .as_ref()
                .is_some_and(|e| !e.readings.is_empty()),
        sheets: Vec::new(),
    };
    if over {
        // Evidence over its counts (a file edited outside Tectora): one
        // item per group that reads it, nothing walked (arch.md "To
        // check", release-0.13.0 review); `set_evidence` replaces it.
        items.push(CheckItem::cannot(
            "drawing_not_checked",
            "drawing",
            "evidence_over_limit",
        ));
        items.push(CheckItem::cannot(
            "evidence_over_limit",
            "evidence",
            "evidence_over_limit",
        ));
    } else {
        drawing::items(project, geos, sheets, no_sheet, &mut items, &mut checked);
        evidence::items(project, geos, &mut items);
    }
    process::items(project, attachments, over, &mut items);
    finish(project, items, checked)
}

/// Makes every number finite (an item with a non-finite one cannot be
/// checked), caps the list and counts.
fn finish(project: &Project, items: Vec<CheckItem>, checked: Checked) -> RoofCheck {
    let mut items: Vec<CheckItem> = items
        .into_iter()
        .map(|i| {
            if i.numbers().all(f64::is_finite) {
                i
            } else {
                CheckItem {
                    target: i.target,
                    detail: i.detail,
                    unsure: i.unsure,
                    ..CheckItem::cannot(i.code, i.group, "not_calculated")
                }
            }
        })
        .collect();
    let truncated = items.len() > MAX_ITEMS;
    if truncated {
        // Warnings first, then what cannot be checked, then ok; the kept
        // items stay in their order.
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(items[i].status));
        let mut keep = vec![false; items.len()];
        for &i in order.iter().take(MAX_ITEMS) {
            keep[i] = true;
        }
        let mut k = keep.into_iter();
        items.retain(|_| k.next().unwrap_or(false));
    }
    let mut counts = Counts::default();
    for i in &items {
        match i.status {
            Status::Ok => counts.ok += 1,
            Status::Warning => counts.warning += 1,
            Status::CannotCheck => counts.cannot_check += 1,
        }
        if i.unsure == Some(true) {
            counts.unsure += 1;
        }
    }
    let status = items.iter().map(|i| i.status).max().unwrap_or(Status::Ok);
    RoofCheck {
        status,
        counts,
        checked,
        design_digest: crate::snapshot::input_digest(project),
        items,
        truncated,
    }
}

/// `v` rounded to `digits` decimals (no -0.0).
pub(crate) fn round(v: f64, digits: i32) -> f64 {
    let f = 10f64.powi(digits);
    (v * f).round() / f + 0.0
}
