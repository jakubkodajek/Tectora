//! What a finding points at (plan design 2, ADR 0011): a part, wall,
//! object, reading or sheet of the job by index or id, plus a snapshot of
//! what it was when the finding was made. On every read the core resolves
//! the target against the job: `same`, `changed` (after the builder's fix,
//! or a reading id handed out again after a revert), `gone`. Nothing is
//! remapped and no counter outlives a revert.

use serde::{Deserialize, Serialize};

use super::{CheckError, FILE_NAME, READING_TEXT, clamped, in_range};
use crate::model::Project;
use crate::model::ReadingKind;

/// Two plan positions closer than this are the same, m (a value written
/// to JSON and read back may differ in its last bit).
const SAME_M: f64 = 1e-9;

/// What a finding points at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FindingTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectTarget>,
    /// A reading's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<u32>,
    /// Index into the evidence's sheets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<usize>,
    /// What it pointed at when the finding was made (taken by the core).
    #[serde(default)]
    pub was: TargetWas,
}

/// A dormer, chimney, roof window, roof opening or tower by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectTarget {
    pub kind: ObjectKind,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    Dormer,
    Chimney,
    Window,
    Opening,
    Tower,
}

impl ObjectKind {
    pub fn code(self) -> &'static str {
        match self {
            ObjectKind::Dormer => "dormer",
            ObjectKind::Chimney => "chimney",
            ObjectKind::Window => "window",
            ObjectKind::Opening => "opening",
            ObjectKind::Tower => "tower",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [
            ObjectKind::Dormer,
            ObjectKind::Chimney,
            ObjectKind::Window,
            ObjectKind::Opening,
            ObjectKind::Tower,
        ]
        .into_iter()
        .find(|k| k.code() == code)
    }
}

/// The snapshot of a target.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TargetWas {
    /// The wall's ends, m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<[[f64; 2]; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_def: Option<WallDef>,
    /// The object's plan position, m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_at: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<ReadingWas>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<SheetWas>,
}

/// A wall's roof definition.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallDef {
    pub pitch_deg: f64,
    pub eave_height: f64,
    pub overhang: f64,
    pub gable: bool,
}

/// A reading as it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingWas {
    pub kind: ReadingKind,
    pub value: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<usize>,
}

/// A sheet as it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetWas {
    pub file: String,
    pub page: u32,
}

/// How a finding's target stands in the job now. Computed, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetState {
    Same,
    Changed,
    Gone,
    /// A job-level finding (no target).
    None,
}

/// Most indices accepted in a target (a part, wall, object or sheet).
const MAX_INDEX: usize = 1_000_000;

impl ReadingWas {
    pub(crate) fn of(r: &crate::model::Reading) -> Self {
        ReadingWas {
            kind: r.kind,
            // A reading kept and flagged out of its range (a job file from
            // elsewhere) is kept at the stored range, compared the same
            // way: the snapshot never breaks the check file (ERR-001).
            value: clamped(r.value),
            text: super::line(&r.text, READING_TEXT),
            // An index beyond the snapshot's limits (a job file from
            // elsewhere) is left out, and compared the same way: the
            // snapshot never breaks the check file (BUG-106).
            part: in_index(r.part),
            wall: in_index(r.wall),
        }
    }

    pub(crate) fn sane(&self) -> bool {
        in_range(self.value)
            && !super::too_long(&self.text, READING_TEXT)
            && self.part.is_none_or(|p| p <= MAX_INDEX)
            && self.wall.is_none_or(|w| w <= MAX_INDEX)
    }

    /// Whether `r` is the reading this snapshot was taken of: the same
    /// value at the same place, in the same pitch group (fix-b1 K4).
    pub fn matches(&self, r: &crate::model::Reading) -> bool {
        self.kind == r.kind
            && close(self.value, clamped(r.value))
            && self.text == super::line(&r.text, READING_TEXT)
            && self.part == in_index(r.part)
            && self.wall == in_index(r.wall)
    }
}

/// Where and in which pitch group `r` was read (the pitch group of an area
/// by pitch, the sheet, the position on it) as a short digest, "" for a
/// reading without any (fix-b1 K4): what a confirmation keeps beside its
/// [`ReadingWas`] (a digest, so the file at every limit keeps its size
/// margin). Values out of their range are left out, and compared the same
/// way.
pub(crate) fn reading_place(r: &crate::model::Reading) -> String {
    let pitch = r.pitch_deg.filter(|v| in_range(*v));
    let sheet = in_index(r.sheet);
    let at = r.at_sheet_mm.filter(|p| in_range(p[0]) && in_range(p[1]));
    if pitch.is_none() && sheet.is_none() && at.is_none() {
        return String::new();
    }
    let text = format!("{pitch:?}|{sheet:?}|{at:?}");
    format!("{:016x}", super::fnv(text.as_bytes()))
}

/// `i` if it is within [`MAX_INDEX`], else `None`.
fn in_index(i: Option<usize>) -> Option<usize> {
    i.filter(|i| *i <= MAX_INDEX)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_M * a.abs().max(b.abs()).max(1.0)
}

fn close2(a: [f64; 2], b: [f64; 2]) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

impl FindingTarget {
    /// Whether nothing is targeted.
    pub fn is_empty(&self) -> bool {
        self.part.is_none()
            && self.wall.is_none()
            && self.object.is_none()
            && self.reading.is_none()
            && self.sheet.is_none()
    }

    pub(crate) fn sane(&self) -> bool {
        let w = &self.was;
        self.part.is_none_or(|p| p <= MAX_INDEX)
            && self.wall.is_none_or(|p| p <= MAX_INDEX)
            && self.sheet.is_none_or(|p| p <= MAX_INDEX)
            && self.object.is_none_or(|o| o.index <= MAX_INDEX)
            && w.wall
                .is_none_or(|e| e.iter().flatten().all(|x| in_range(*x)))
            && w.wall_def.is_none_or(|d| {
                in_range(d.pitch_deg) && in_range(d.eave_height) && in_range(d.overhang)
            })
            && w.object_at.is_none_or(|p| p.iter().all(|x| in_range(*x)))
            && w.reading.as_ref().is_none_or(ReadingWas::sane)
            && w.sheet
                .as_ref()
                .is_none_or(|s| !super::too_long(&s.file, FILE_NAME))
    }

    /// Checks the target against `project` (the job as it is now) and
    /// takes its snapshot: `finding_target` for a part, wall, object,
    /// reading or sheet the job does not have. A wall without a part is a
    /// wall of building 0.
    pub fn take_snapshot(&mut self, project: &Project) -> Result<(), CheckError> {
        let missing = |what: String| {
            CheckError::new(
                "finding_target",
                format!(
                    "{what} is not in the job; nothing was saved. Read get_project for the indices (from 0)"
                ),
            )
        };
        if self.wall.is_some() && self.part.is_none() {
            self.part = Some(0);
        }
        let mut was = TargetWas::default();
        if let Some(p) = self.part {
            let part = project
                .parts
                .get(p)
                .ok_or_else(|| missing(format!("building {p}")))?;
            if let Some(w) = self.wall {
                let (ends, def) =
                    wall_of(part, w).ok_or_else(|| missing(format!("wall {w} of building {p}")))?;
                was.wall = Some(ends);
                was.wall_def = Some(def);
            }
        }
        if let Some(o) = self.object {
            was.object_at = Some(
                object_at(project, o)
                    .ok_or_else(|| missing(format!("{} {}", o.kind.code(), o.index)))?,
            );
        }
        if let Some(id) = self.reading {
            let r = reading(project, id).ok_or_else(|| missing(format!("reading {id}")))?;
            was.reading = Some(ReadingWas::of(r));
        }
        if let Some(s) = self.sheet {
            let sheet = project
                .evidence
                .as_ref()
                .and_then(|e| e.sheets.get(s))
                .ok_or_else(|| missing(format!("sheet {s} of the evidence")))?;
            was.sheet = Some(SheetWas::of(sheet));
        }
        self.was = was;
        Ok(())
    }

    /// How the target stands in `project` now; `gone` for everything
    /// targeted when the job cannot be read.
    pub fn state(&self, project: Option<&Project>) -> TargetState {
        if self.is_empty() {
            return TargetState::None;
        }
        let Some(project) = project else {
            return TargetState::Gone;
        };
        let mut changed = false;
        if let Some(p) = self.part {
            let Some(part) = project.parts.get(p) else {
                return TargetState::Gone;
            };
            if let Some(w) = self.wall {
                let Some((ends, def)) = wall_of(part, w) else {
                    return TargetState::Gone;
                };
                if let Some(was) = self.was.wall {
                    changed |= !(close2(was[0], ends[0]) && close2(was[1], ends[1]));
                }
                if let Some(was) = self.was.wall_def {
                    changed |= !(close(was.pitch_deg, def.pitch_deg)
                        && close(was.eave_height, def.eave_height)
                        && close(was.overhang, def.overhang)
                        && was.gable == def.gable);
                }
            }
        }
        if let Some(o) = self.object {
            let Some(at) = object_at(project, o) else {
                return TargetState::Gone;
            };
            if let Some(was) = self.was.object_at {
                changed |= !close2(was, at);
            }
        }
        if let Some(id) = self.reading {
            let Some(r) = reading(project, id) else {
                return TargetState::Gone;
            };
            // A reading that got the id again after a revert differs from
            // the snapshot: never silently the finding's reading.
            changed |= !self.was.reading.as_ref().is_some_and(|w| w.matches(r));
        }
        if let Some(s) = self.sheet {
            let Some(sheet) = project.evidence.as_ref().and_then(|e| e.sheets.get(s)) else {
                return TargetState::Gone;
            };
            if let Some(was) = &self.was.sheet {
                changed |= *was != SheetWas::of(sheet);
            }
        }
        if changed {
            TargetState::Changed
        } else {
            TargetState::Same
        }
    }
}

impl FindingTarget {
    /// Where the app marks this target in `project` (plan design 7): a
    /// wall's midpoint, an object's position, the wall of a reading; a wall
    /// or object no longer in the job at its snapshot's position. `None`
    /// for a target without a place in the plan.
    pub fn mark(&self, project: &Project) -> Option<super::Mark> {
        if let Some(w) = self.wall {
            let p = self.part.unwrap_or(0);
            let ends = project
                .parts
                .get(p)
                .and_then(|part| wall_of(part, w))
                .map(|(ends, _)| ends)
                .or(self.was.wall)?;
            return mark(Some(p), Some(w), None, midpoint(ends));
        }
        if let Some(o) = self.object {
            let at = object_at(project, o).or(self.was.object_at)?;
            return mark(None, None, Some(o), at);
        }
        if let Some(id) = self.reading {
            return match reading(project, id) {
                Some(r) => reading_mark(project, r.part, r.wall),
                None => self
                    .was
                    .reading
                    .as_ref()
                    .and_then(|r| reading_mark(project, r.part, r.wall)),
            };
        }
        None
    }
}

/// The mark of a reading on wall `wall` of building `part` (0 when the
/// reading names only a wall): the wall's midpoint in `project`; `None`
/// for a reading without a wall or with a wall the job does not have.
pub fn reading_mark(
    project: &Project,
    part: Option<usize>,
    wall: Option<usize>,
) -> Option<super::Mark> {
    let w = wall?;
    let p = part.unwrap_or(0);
    let (ends, _) = wall_of(project.parts.get(p)?, w)?;
    mark(Some(p), Some(w), None, midpoint(ends))
}

fn midpoint(ends: [[f64; 2]; 2]) -> [f64; 2] {
    [
        (ends[0][0] + ends[1][0]) / 2.0,
        (ends[0][1] + ends[1][1]) / 2.0,
    ]
}

/// A mark at `at`, within the plan's coordinate limits; `None` for a
/// position that is not a number.
fn mark(
    part: Option<usize>,
    wall: Option<usize>,
    object: Option<ObjectTarget>,
    at: [f64; 2],
) -> Option<super::Mark> {
    let c = crate::model::MAX_COORD;
    at.iter().all(|x| x.is_finite()).then(|| super::Mark {
        part,
        wall,
        object,
        at: [at[0].clamp(-c, c), at[1].clamp(-c, c)],
    })
}

impl SheetWas {
    /// A sheet as a snapshot keeps it: its file name cut to the file's
    /// limit (compared the same way).
    pub fn of(sheet: &crate::model::EvidenceSheet) -> Self {
        SheetWas {
            file: super::line(&sheet.file, FILE_NAME),
            page: sheet.page,
        }
    }
}

/// Wall `w` of `part`: its ends and its roof definition, every number
/// within the stored range.
fn wall_of(part: &crate::model::RoofPart, w: usize) -> Option<([[f64; 2]; 2], WallDef)> {
    let n = part.edges.len();
    let e = part.edges.get(w)?;
    let next = part.edges.get((w + 1) % n.max(1))?;
    let c = clamped;
    Some((
        [
            [c(e.start.x), c(e.start.y)],
            [c(next.start.x), c(next.start.y)],
        ],
        WallDef {
            pitch_deg: c(e.pitch_deg),
            eave_height: c(e.eave_height),
            overhang: c(e.overhang),
            gable: e.is_gable(),
        },
    ))
}

/// The plan position of an object: a dormer's first wall corner, the
/// middle of a chimney's or opening's corners, a window's corner, a
/// tower's centre.
fn object_at(project: &Project, o: ObjectTarget) -> Option<[f64; 2]> {
    let centre = |c: &crate::model::Chimney| {
        let n = c.corners.len().max(1) as f64;
        let (x, y) = c
            .corners
            .iter()
            .fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
        [x / n, y / n]
    };
    let at = match o.kind {
        ObjectKind::Dormer => {
            let d = project.dormers.get(o.index)?;
            d.edges
                .first()
                .map(|e| [e.start.x, e.start.y])
                .unwrap_or([d.end.x, d.end.y])
        }
        ObjectKind::Chimney => centre(project.chimneys.get(o.index)?),
        ObjectKind::Opening => centre(project.roof_openings.get(o.index)?),
        ObjectKind::Window => {
            let w = project.windows.get(o.index)?;
            [w.x, w.y]
        }
        ObjectKind::Tower => {
            let t = project.towers.get(o.index)?;
            [t.center.x, t.center.y]
        }
    };
    at.iter()
        .all(|x| x.is_finite())
        .then_some([clamped(at[0]), clamped(at[1])])
}

/// The job's reading of id `id`.
fn reading(project: &Project, id: u32) -> Option<&crate::model::Reading> {
    project
        .evidence
        .as_ref()?
        .readings
        .iter()
        .find(|r| r.id == id)
}
