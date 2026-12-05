//! What the builder read from the drawings of a job (format version 5):
//! the sheets it used and every value it read, so the roof check
//! ([`crate::roofcheck`]) can compare them with the calculation. Not roof
//! input: it never changes a roof figure and never makes a stored result
//! stale ([`crate::snapshot::input_digest`] clears it).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most sheets of a job's evidence.
pub const MAX_EVIDENCE_SHEETS: usize = 50;
/// Most readings of a job's evidence.
pub const MAX_READINGS: usize = 500;
/// Largest sheet page number (from 0).
pub const MAX_SHEET_PAGE: u32 = 9999;
/// Smallest and largest plot scale denominator of a sheet (1:1 to 1:10000).
pub const SHEET_SCALE: (f64, f64) = (1.0, 10_000.0);

/// Largest reading id a job keeps (its counter is at most one above it):
/// far above what any job hands out ([`MAX_READINGS`] per call), and far
/// enough below `u32::MAX` that minting never runs out. A job file with an
/// id above it or a counter above it + 1 is renumbered on load
/// ([`Evidence::repair`]); `set_evidence` takes no id above it, so a file
/// the app wrote is never renumbered (release-0.13.0 ARCH-001).
pub const MAX_READING_ID: u32 = u32::MAX / 2;

/// Most characters of a sheet's file name (as most file systems allow).
pub const MAX_SHEET_FILE_CHARS: usize = 255;

/// The sheets the builder used and the values it read from them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    #[serde(default)]
    pub sheets: Vec<EvidenceSheet>,
    #[serde(default)]
    pub readings: Vec<Reading>,
    /// The id the next new reading gets: above every id the job has ever
    /// handed out, so an id is never reused after its reading was removed
    /// (kept when both lists are emptied).
    #[serde(default = "first_reading_id")]
    pub next_reading_id: u32,
}

fn first_reading_id() -> u32 {
    1
}

impl Default for Evidence {
    fn default() -> Self {
        Evidence {
            sheets: Vec::new(),
            readings: Vec::new(),
            next_reading_id: first_reading_id(),
        }
    }
}

impl Evidence {
    /// Whether there is nothing in it (then the job carries no evidence for
    /// the check; the counter alone may be left).
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty() && self.readings.is_empty()
    }

    /// Makes evidence from a file keep the rules a write keeps: the counter
    /// above every id; id 0 and every later duplicate given a new id from
    /// the counter, in file order (the first reading with an id keeps it);
    /// each sheet's file name composed (NFC), without control or invisible
    /// characters and at most [`MAX_SHEET_FILE_CHARS`] long. Never fails:
    /// the job opens. An id above [`MAX_READING_ID`] or a counter above
    /// it + 1, which no job reaches by use (fix-r2 ARCH-001), cannot
    /// promise fresh ids: the readings are then numbered 1 to n in file
    /// order and the counter set to n + 1. The bounds are the ones
    /// `set_evidence` keeps (ids up to [`MAX_READING_ID`], the counter one
    /// above the highest), so a file it wrote keeps its ids (release-0.13.0
    /// ARCH-001). Repairing twice changes nothing.
    pub fn repair(&mut self) {
        let max = u64::from(MAX_READING_ID);
        let highest = self.readings.iter().map(|r| u64::from(r.id)).max();
        let start = u64::from(self.next_reading_id.max(1)).max(highest.map_or(1, |h| h + 1));
        // The readings that need a new id: id 0 and every later duplicate.
        let need = {
            let mut seen = std::collections::HashSet::with_capacity(self.readings.len());
            self.readings
                .iter()
                .filter(|r| r.id == 0 || !seen.insert(r.id))
                .count() as u64
        };
        // Sane: every id and the counter within the bounds, also after the
        // new ids are handed out.
        let sane = u64::from(self.next_reading_id) <= max + 1
            && highest.is_none_or(|h| h <= max)
            && start + need <= max + 1;
        if sane {
            let mut next = start;
            let mut seen = std::collections::HashSet::with_capacity(self.readings.len());
            for r in &mut self.readings {
                if r.id != 0 && seen.insert(r.id) {
                    continue;
                }
                r.id = renumbered(next);
                seen.insert(r.id);
                next += 1;
            }
            self.next_reading_id = renumbered(next);
        } else {
            for (n, r) in (1u64..).zip(&mut self.readings) {
                r.id = renumbered(n);
            }
            self.next_reading_id = renumbered(self.readings.len() as u64 + 1);
        }
        for s in &mut self.sheets {
            s.file = clean_file_name(&s.file);
        }
    }

    /// How many readings are marked unsure.
    pub fn unsure(&self) -> usize {
        self.readings.iter().filter(|r| r.unsure).count()
    }
}

/// One sheet (a page of an attached drawing) the builder read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EvidenceSheet {
    /// The attachment's file name.
    pub file: String,
    /// Page, from 0.
    #[serde(default)]
    pub page: u32,
    pub role: SheetRole,
    /// What the sheet shows, as printed on it (e.g. its number).
    #[serde(default)]
    pub title: String,
    /// The measured plot scale denominator (100 for 1:100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// The sheet point (mm, y down) of the model's (0, 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_sheet_mm: Option<[f64; 2]>,
}

/// What a sheet shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SheetRole {
    RoofPlan,
    Plan,
    Elevation,
    Section,
    Other,
}

/// One value read from a drawing (or assumed, without a sheet).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Reading {
    /// Stable within the job, from 1.
    pub id: u32,
    pub kind: ReadingKind,
    /// m, m² or degrees.
    pub value: f64,
    /// As printed, e.g. `+5,810`.
    #[serde(default)]
    pub text: String,
    /// Index into the evidence's sheets; none when it is not from a sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<usize>,
    /// Where on the sheet, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_sheet_mm: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<usize>,
    /// For `area_by_pitch`: the pitch group, degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_deg: Option<f64>,
    /// The builder could not read it or had to assume it.
    #[serde(default)]
    pub unsure: bool,
    #[serde(default)]
    pub note: String,
}

/// What a reading is a value of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadingKind {
    /// Sloped area of the whole job, m².
    RoofArea,
    /// Plan area of the whole job, m².
    PlanArea,
    /// Sloped area of one pitch group (`pitch_deg`), m².
    AreaByPitch,
    /// Highest point of `part`, m.
    RidgeHeight,
    /// Eave height of `part` (and `wall`), m.
    EaveHeight,
    /// Pitch of `wall` of `part`, degrees.
    Pitch,
    /// Overhang of `wall` of `part`, m.
    Overhang,
    /// Length of `wall` of `part`, m.
    WallLength,
    /// Extent of the wall lines along x (of `part`, else the job), m.
    ExtentX,
    /// Extent of the wall lines along y (of `part`, else the job), m.
    ExtentY,
}

impl ReadingKind {
    /// The stable name, as in the file.
    pub fn code(self) -> &'static str {
        match self {
            Self::RoofArea => "roof_area",
            Self::PlanArea => "plan_area",
            Self::AreaByPitch => "area_by_pitch",
            Self::RidgeHeight => "ridge_height",
            Self::EaveHeight => "eave_height",
            Self::Pitch => "pitch",
            Self::Overhang => "overhang",
            Self::WallLength => "wall_length",
            Self::ExtentX => "extent_x",
            Self::ExtentY => "extent_y",
        }
    }

    /// Whether the reading needs `part`.
    pub fn needs_part(self) -> bool {
        matches!(
            self,
            Self::RidgeHeight | Self::EaveHeight | Self::Pitch | Self::Overhang | Self::WallLength
        )
    }

    /// Whether the reading needs `wall` (with `part`).
    pub fn needs_wall(self) -> bool {
        matches!(self, Self::Pitch | Self::Overhang | Self::WallLength)
    }
}

/// An id `n` minted by the repair: at most `MAX_READING_ID` + the readings
/// of one file, which a `u32` always holds (no job file holds 2^31
/// readings; saturating keeps it total).
fn renumbered(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Evidence {
    /// The limits of the counts, as `too_many` messages. Evidence over
    /// them (from a file; `set_evidence` refuses it) does not block the
    /// roof: the roof check reads none of it ([`crate::roofcheck`]).
    pub fn count_problem(&self) -> Option<String> {
        if self.sheets.len() > MAX_EVIDENCE_SHEETS {
            return Some(format!(
                "too many evidence sheets: {} (at most {MAX_EVIDENCE_SHEETS})",
                self.sheets.len()
            ));
        }
        if self.readings.len() > MAX_READINGS {
            return Some(format!(
                "too many evidence readings: {} (at most {MAX_READINGS})",
                self.readings.len()
            ));
        }
        None
    }
}

/// A sheet's file name as the job keeps it: without control or invisible
/// characters (bidi marks and overrides among them), composed (NFC), at
/// most [`MAX_SHEET_FILE_CHARS`] characters.
pub fn clean_file_name(file: &str) -> String {
    let kept: String = file
        .chars()
        .filter(|&c| {
            !(c.is_control()
                || crate::store::is_invisible(c)
                || matches!(c, '\u{2028}' | '\u{2029}'))
        })
        .collect();
    crate::nfc::nfc(&kept)
        .chars()
        .take(MAX_SHEET_FILE_CHARS)
        .collect()
}

impl EvidenceSheet {
    /// Whether the sheet's numbers are in the ranges `set_evidence` takes
    /// (page, scale, origin). A sheet out of them (from a file) is kept and
    /// flagged by the check, not measured.
    pub fn in_range(&self) -> bool {
        self.page <= MAX_SHEET_PAGE
            && self
                .scale
                .is_none_or(|k| k.is_finite() && (SHEET_SCALE.0..=SHEET_SCALE.1).contains(&k))
            && self
                .origin_sheet_mm
                .is_none_or(|p| p.iter().all(|v| in_range(*v)))
    }
}

impl Reading {
    /// Whether the reading's numbers are in the ranges `set_evidence`
    /// takes (value, pitch, place on the sheet). One out of them (from a
    /// file) is kept and flagged by the check, not compared.
    pub fn in_range(&self) -> bool {
        in_range(self.value)
            && self
                .pitch_deg
                .is_none_or(|p| p.is_finite() && (0.0..=90.0).contains(&p))
            && self
                .at_sheet_mm
                .is_none_or(|p| p.iter().all(|v| in_range(*v)))
    }
}

fn in_range(v: f64) -> bool {
    v.is_finite() && v.abs() <= super::MAX_ABS_VALUE
}
