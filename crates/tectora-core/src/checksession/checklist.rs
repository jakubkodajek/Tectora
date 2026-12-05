//! The checker's fixed checklist: every item needs an answer with a note
//! before `finish_check` is accepted (plan design 5, Q7).

use serde::{Deserialize, Serialize};

/// One item of the checklist; the stable code is its snake_case name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecklistItem {
    /// The plot scale from two measured dimensions.
    Scale,
    /// The overall dimensions of each building against the walls.
    Outline,
    /// Every eave height label against its wall, ridge and pitch.
    EaveHeights,
    /// From the wall line to the roof edge.
    Overhang,
    /// Eaves, gables, half-hips, pitch breaks; drawn ridges, hips, valleys.
    RoofForm,
    /// Dormers, roof windows and chimneys counted on the roof plan.
    Counts,
    /// Every recorded reading re-read at its sheet position.
    Readings,
    /// Every warning of the deterministic roof check answered.
    RoofCheck,
}

/// The checklist, in the order the brief lists it.
pub const CHECKLIST: [ChecklistItem; 8] = [
    ChecklistItem::Scale,
    ChecklistItem::Outline,
    ChecklistItem::EaveHeights,
    ChecklistItem::Overhang,
    ChecklistItem::RoofForm,
    ChecklistItem::Counts,
    ChecklistItem::Readings,
    ChecklistItem::RoofCheck,
];

impl ChecklistItem {
    /// The stable code.
    pub fn code(self) -> &'static str {
        match self {
            ChecklistItem::Scale => "scale",
            ChecklistItem::Outline => "outline",
            ChecklistItem::EaveHeights => "eave_heights",
            ChecklistItem::Overhang => "overhang",
            ChecklistItem::RoofForm => "roof_form",
            ChecklistItem::Counts => "counts",
            ChecklistItem::Readings => "readings",
            ChecklistItem::RoofCheck => "roof_check",
        }
    }

    /// The item of a code.
    pub fn from_code(code: &str) -> Option<Self> {
        CHECKLIST.into_iter().find(|i| i.code() == code)
    }
}

/// The checklist codes, in order.
pub fn checklist_codes() -> Vec<&'static str> {
    CHECKLIST.iter().map(|i| i.code()).collect()
}
