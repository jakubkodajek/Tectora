//! Recording what the builder read from the drawings (the job's
//! [`Evidence`], roof check, ADR 0010): the whole evidence replaced at
//! once, as `set_openings` replaces the openings. Called by the MCP tool
//! `set_evidence`; the app shows the evidence read-only in this release.
//!
//! Every refusal ends with its code in parentheses: `evidence_limit`,
//! `evidence_file`, `evidence_sheet`, `evidence_target`,
//! `evidence_duplicate_id` or `out_of_range`. A refused call changes
//! nothing.

use serde::{Deserialize, Serialize};

use crate::model::{
    Evidence, EvidenceSheet, MAX_ABS_VALUE, MAX_EVIDENCE_SHEETS, MAX_READING_ID, MAX_READINGS,
    MAX_SHEET_PAGE, Project, Reading, ReadingKind, SHEET_SCALE, SheetRole,
};

use super::{MAX_JOB_TEXT_CHARS, MAX_LABEL_CHARS, clean_line};

/// Too many sheets or readings.
pub const EVIDENCE_LIMIT: &str = "evidence_limit";
/// A sheet's file is no plain file name.
pub const EVIDENCE_FILE: &str = "evidence_file";
/// A reading's `sheet` is not one of the sheets.
pub const EVIDENCE_SHEET: &str = "evidence_sheet";
/// A reading's part or wall is not in the job, or a kind lacks its target.
pub const EVIDENCE_TARGET: &str = "evidence_target";
/// Two readings with the same id.
pub const EVIDENCE_DUPLICATE_ID: &str = "evidence_duplicate_id";
/// A number out of its range.
pub const OUT_OF_RANGE: &str = "out_of_range";

/// One sheet as `set_evidence` takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetInput {
    pub file: String,
    #[serde(default)]
    pub page: u32,
    pub role: SheetRole,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub scale: Option<f64>,
    #[serde(default)]
    pub origin_sheet_mm: Option<[f64; 2]>,
}

/// One reading as `set_evidence` takes it; without `id` one is minted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingInput {
    #[serde(default)]
    pub id: Option<u32>,
    pub kind: ReadingKind,
    pub value: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub sheet: Option<usize>,
    #[serde(default)]
    pub at_sheet_mm: Option<[f64; 2]>,
    #[serde(default)]
    pub part: Option<usize>,
    #[serde(default)]
    pub wall: Option<usize>,
    #[serde(default)]
    pub pitch_deg: Option<f64>,
    #[serde(default)]
    pub unsure: bool,
    #[serde(default)]
    pub note: String,
}

/// The whole evidence as `set_evidence` takes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EvidenceInput {
    #[serde(default)]
    pub sheets: Vec<SheetInput>,
    #[serde(default)]
    pub readings: Vec<ReadingInput>,
}

fn in_range(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_ABS_VALUE
}

fn point_in_range(p: Option<[f64; 2]>, what: &str) -> Result<(), String> {
    match p {
        Some([x, y]) if !(in_range(x) && in_range(y)) => Err(format!(
            "{what} [{x}, {y}] is out of range (allowed ±{MAX_ABS_VALUE}) ({OUT_OF_RANGE})"
        )),
        _ => Ok(()),
    }
}

/// Replaces the evidence of `project` with `input`, checked and cleaned:
/// counts, file names, numbers, sheet indices and targets; texts without
/// control or invisible characters and cut to their length. Readings keep
/// a given id (1 to [`MAX_READING_ID`]); the others get the job's counter
/// ([`Evidence::next_reading_id`]), which only goes up and is stored above
/// every id (an id is never handed out twice). Empty lists empty the
/// evidence and keep the counter.
pub fn set_evidence(project: &mut Project, input: &EvidenceInput) -> Result<(), String> {
    if input.sheets.len() > MAX_EVIDENCE_SHEETS {
        return Err(format!(
            "at most {MAX_EVIDENCE_SHEETS} sheets, {} given ({EVIDENCE_LIMIT})",
            input.sheets.len()
        ));
    }
    if input.readings.len() > MAX_READINGS {
        return Err(format!(
            "at most {MAX_READINGS} readings, {} given ({EVIDENCE_LIMIT})",
            input.readings.len()
        ));
    }
    let mut sheets = Vec::with_capacity(input.sheets.len());
    for (i, s) in input.sheets.iter().enumerate() {
        // The name as stored must be a file name too: one of only line or
        // paragraph separators cleans to nothing (fix-r2).
        let file = crate::model::clean_file_name(&s.file);
        if !crate::store::valid_file_name(&s.file) || !crate::store::valid_file_name(&file) {
            return Err(format!(
                "sheets[{i}]: `{}` is no plain file name of an attachment ({EVIDENCE_FILE})",
                clean_line(&s.file, 80)
            ));
        }
        if s.page > MAX_SHEET_PAGE {
            return Err(format!(
                "sheets[{i}]: page {} is out of range (at most {MAX_SHEET_PAGE}) ({OUT_OF_RANGE})",
                s.page
            ));
        }
        if let Some(k) = s.scale
            && !(k.is_finite() && (SHEET_SCALE.0..=SHEET_SCALE.1).contains(&k))
        {
            return Err(format!(
                "sheets[{i}]: scale {k} is out of range ({} to {}) ({OUT_OF_RANGE})",
                SHEET_SCALE.0, SHEET_SCALE.1
            ));
        }
        point_in_range(s.origin_sheet_mm, &format!("sheets[{i}]: origin_sheet_mm"))?;
        sheets.push(EvidenceSheet {
            file,
            page: s.page,
            role: s.role,
            title: clean_line(&s.title, MAX_LABEL_CHARS),
            scale: s.scale,
            origin_sheet_mm: s.origin_sheet_mm,
        });
    }
    let mut given = std::collections::BTreeSet::new();
    for (i, r) in input.readings.iter().enumerate() {
        if let Some(id) = r.id {
            if id == 0 || id > MAX_READING_ID {
                return Err(format!(
                    "readings[{i}]: id {id} is out of range (1 to {MAX_READING_ID}) ({OUT_OF_RANGE})"
                ));
            }
            if !given.insert(id) {
                return Err(format!(
                    "readings[{i}]: id {id} is given twice ({EVIDENCE_DUPLICATE_ID})"
                ));
            }
        }
    }
    // The job's counter (ARCH-003): above every id it ever handed out, so
    // an id is never handed out twice. A new reading gets it (skipping the
    // ids given in this call) and it goes up by one; a given id at or above
    // it raises it to the id + 1. A stored evidence is repaired as a load
    // repairs it (a caller may have built it without `from_json`), so the
    // counter and every id are at most `MAX_READING_ID` (fix-r2 ARCH-001).
    let mut stored = project.evidence.clone();
    if let Some(e) = &mut stored {
        e.repair();
    }
    let mut next = stored
        .as_ref()
        .map_or(1, |e| u64::from(e.next_reading_id))
        .max(1)
        .max(
            stored
                .iter()
                .flat_map(|e| e.readings.iter().map(|r| u64::from(r.id) + 1))
                .max()
                .unwrap_or(1),
        );
    let mut readings = Vec::with_capacity(input.readings.len());
    for (i, r) in input.readings.iter().enumerate() {
        check_reading(project, i, r, sheets.len())?;
        let id = match r.id {
            Some(id) => {
                next = next.max(u64::from(id) + 1);
                id
            }
            None => {
                while u32::try_from(next).is_ok_and(|id| given.contains(&id)) {
                    next += 1;
                }
                // Never past `MAX_READING_ID`, so the stored counter is
                // above every id; refused, not saturated.
                let Some(id) = u32::try_from(next).ok().filter(|&id| id <= MAX_READING_ID) else {
                    return Err(format!(
                        "readings[{i}]: no free id left; give the readings ids from 1 ({OUT_OF_RANGE})"
                    ));
                };
                next += 1;
                id
            }
        };
        readings.push(Reading {
            id,
            kind: r.kind,
            value: r.value,
            text: clean_line(&r.text, MAX_LABEL_CHARS),
            sheet: r.sheet,
            at_sheet_mm: r.at_sheet_mm,
            part: r.part,
            wall: r.wall,
            pitch_deg: r.pitch_deg,
            unsure: r.unsure,
            note: clean_line(&r.note, MAX_JOB_TEXT_CHARS),
        });
    }
    let evidence = Evidence {
        sheets,
        readings,
        // At most `MAX_READING_ID` + 1: every id is at most `MAX_READING_ID`.
        next_reading_id: u32::try_from(next).unwrap_or(u32::MAX),
    };
    // Emptied lists keep the counter (an id is never handed out twice); a
    // job that never had evidence stays without.
    project.evidence = (!evidence.is_empty() || project.evidence.is_some()).then_some(evidence);
    Ok(())
}

fn check_reading(
    project: &Project,
    i: usize,
    r: &ReadingInput,
    sheets: usize,
) -> Result<(), String> {
    let kind = r.kind.code();
    if !in_range(r.value) {
        return Err(format!(
            "readings[{i}]: value {} is out of range (allowed ±{MAX_ABS_VALUE}) ({OUT_OF_RANGE})",
            r.value
        ));
    }
    if let Some(p) = r.pitch_deg
        && !(p.is_finite() && (0.0..=90.0).contains(&p))
    {
        return Err(format!(
            "readings[{i}]: pitch_deg {p} is out of range (0 to 90) ({OUT_OF_RANGE})"
        ));
    }
    point_in_range(r.at_sheet_mm, &format!("readings[{i}]: at_sheet_mm"))?;
    if let Some(s) = r.sheet
        && s >= sheets
    {
        return Err(format!(
            "readings[{i}]: sheet {s} is not one of the {sheets} sheets given ({EVIDENCE_SHEET})"
        ));
    }
    let target = |why: String| Err(format!("readings[{i}] ({kind}): {why} ({EVIDENCE_TARGET})"));
    let part = match r.part {
        Some(p) => match project.parts.get(p) {
            Some(part) => Some(part),
            None => {
                return target(format!(
                    "part {p} is not in the job (it has {} parts)",
                    project.parts.len()
                ));
            }
        },
        None => None,
    };
    if let Some(w) = r.wall {
        let Some(part) = part else {
            return target("a wall needs its `part`".into());
        };
        if w >= part.edges.len() {
            return target(format!(
                "wall {w} is not in part {} (it has {} walls)",
                r.part.unwrap_or(0),
                part.edges.len()
            ));
        }
    }
    if r.kind.needs_part() && r.part.is_none() {
        return target("this kind needs `part`".into());
    }
    if r.kind.needs_wall() && r.wall.is_none() {
        return target("this kind needs `wall`".into());
    }
    if r.kind == ReadingKind::AreaByPitch && r.pitch_deg.is_none() {
        return target("an area by pitch needs `pitch_deg`".into());
    }
    Ok(())
}

/// The evidence's texts of a job from outside, as [`super::clean_received`]
/// cleans the other texts.
pub fn clean_evidence(project: &mut Project) {
    if let Some(e) = &mut project.evidence {
        for s in &mut e.sheets {
            s.title = clean_line(&s.title, MAX_LABEL_CHARS);
        }
        // Ids and file names as a load repairs them (BUG-5, ARCH-002).
        e.repair();
        for r in &mut e.readings {
            r.text = clean_line(&r.text, MAX_LABEL_CHARS);
            r.note = clean_line(&r.note, MAX_JOB_TEXT_CHARS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Project {
        crate::examples::find("gable").unwrap().project()
    }

    fn reading(kind: ReadingKind) -> ReadingInput {
        ReadingInput {
            id: None,
            kind,
            value: 10.0,
            text: String::new(),
            sheet: None,
            at_sheet_mm: None,
            part: None,
            wall: None,
            pitch_deg: None,
            unsure: false,
            note: String::new(),
        }
    }

    #[test]
    fn new_ids_come_from_the_counter_and_given_ones_raise_it() {
        let mut p = job();
        let mut a = reading(ReadingKind::RoofArea);
        a.id = Some(4);
        let input = EvidenceInput {
            sheets: vec![],
            readings: vec![reading(ReadingKind::PlanArea), a],
        };
        set_evidence(&mut p, &input).unwrap();
        let e = p.evidence.unwrap();
        let ids: Vec<u32> = e.readings.iter().map(|r| r.id).collect();
        // Minted in input order from the counter (1); the given 4 raises it to 5.
        assert_eq!(ids, [1, 4]);
        assert_eq!(e.next_reading_id, 5);
    }

    #[test]
    fn refusals_change_nothing_and_carry_their_code() {
        let mut p = job();
        let before = p.clone();
        let mut r = reading(ReadingKind::Pitch);
        r.part = Some(0);
        let e = set_evidence(
            &mut p,
            &EvidenceInput {
                sheets: vec![],
                readings: vec![r],
            },
        )
        .unwrap_err();
        assert!(e.ends_with("(evidence_target)"), "{e}");
        assert_eq!(p, before);
    }

    #[test]
    fn empty_lists_clear_the_evidence() {
        let mut p = job();
        set_evidence(
            &mut p,
            &EvidenceInput {
                sheets: vec![],
                readings: vec![reading(ReadingKind::RoofArea)],
            },
        )
        .unwrap();
        assert!(p.evidence.is_some());
        set_evidence(&mut p, &EvidenceInput::default()).unwrap();
        // Fix round 1, ARCH-003: the reading-id counter is kept, so the
        // cleared evidence may stay as an empty one holding only it.
        assert!(
            p.evidence
                .as_ref()
                .is_none_or(|e| e.sheets.is_empty() && e.readings.is_empty()),
            "{:?}",
            p.evidence
        );
    }
}
