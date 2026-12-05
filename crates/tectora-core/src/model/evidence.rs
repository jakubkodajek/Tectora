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

/// The sheets the builder used and the values it read from them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    #[serde(default)]
    pub sheets: Vec<EvidenceSheet>,
    #[serde(default)]
    pub readings: Vec<Reading>,
}

impl Evidence {
    /// Whether there is nothing in it (then the job carries no evidence).
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty() && self.readings.is_empty()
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

impl Evidence {
    /// The limits of the counts, as `too_many` messages.
    pub(super) fn count_problem(&self) -> Option<String> {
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

    /// The ranges the general number scan does not know: page, scale.
    pub(super) fn value_problem(&self) -> Option<String> {
        for (i, s) in self.sheets.iter().enumerate() {
            if s.page > MAX_SHEET_PAGE {
                return Some(format!(
                    "value {} at `evidence.sheets[{i}].page` is out of range (at most {MAX_SHEET_PAGE})",
                    s.page
                ));
            }
            if let Some(k) = s.scale
                && !(k.is_finite() && (SHEET_SCALE.0..=SHEET_SCALE.1).contains(&k))
            {
                return Some(format!(
                    "value {k} at `evidence.sheets[{i}].scale` is out of range ({} to {})",
                    SHEET_SCALE.0, SHEET_SCALE.1
                ));
            }
        }
        None
    }
}
