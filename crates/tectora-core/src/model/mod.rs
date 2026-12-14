//! Roof project model — the single source of truth saved as `.tectora` JSON.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::geom::{Point2, signed_area};

mod evidence;
mod limits;
mod migrate;
mod problems;
pub use evidence::*;
pub use limits::*;
use migrate::*;
pub use problems::*;

/// Current version of the `.tectora` JSON schema.
///
/// Raise it whenever a field is added to the model, not only when one
/// changes meaning: a release that reads an older version does not know the
/// new field and would drop it silently on its next save (ARCH-003). With
/// the bump it refuses the file instead (`newer_format`). The test
/// `every_model_change_has_a_format_version` in `tests/schema.rs` enforces it.
///
/// - 1: first format.
/// - 2: `result_snapshot`.
/// - 3: fields added to version 2 without a bump (e.g. `parts[].height`,
///   written by 0.8.0 as version 2) and unknown top-level keys kept
///   (`Project::extra`). Releases up to 0.8.0 refuse a version 3 file.
/// - 4: `towers` (with `towers[].overhang`, added before version 4 was
///   released). The released 0.11.0 and earlier refuse a version 4 file
///   (they would keep the towers as unknown keys and calculate the roof
///   without them); 0.12.0 is the first release that writes it.
/// - 5: `evidence`, what the builder read from the drawings (the roof
///   check, ADR 0010). Releases that read up to 4 refuse a version 5 file
///   (they would drop the evidence on their next save).
pub const SCHEMA_VERSION: u32 = 5;

/// Pitch at or above this value (degrees) means a vertical gable wall.
pub const GABLE_PITCH_DEG: f64 = 89.999;

/// A roof design, saved as a `.tectora` file. Top-level keys this version
/// does not know are kept and written back as they are, up to 64 KB and 32
/// levels of nesting (a deeper one refuses the job); a key named
/// `__proto__` is not kept, at any depth.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    /// Job (Auftrag) data shown in the design manager.
    #[serde(default)]
    pub job: JobInfo,
    pub parts: Vec<RoofPart>,
    #[serde(default)]
    pub dormers: Vec<Dormer>,
    #[serde(default)]
    pub chimneys: Vec<Chimney>,
    #[serde(default)]
    pub windows: Vec<RoofWindow>,
    /// Holes cut into the roof (DACAD: Öffnung), as convex plan polygons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roof_openings: Vec<Chimney>,
    /// Towers and turrets standing through the roof, each with its own
    /// roof of stacked tiers ([`crate::tower`]; no DACAD counterpart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub towers: Vec<crate::tower::Tower>,
    /// Lines drawn by hand on the calculated roof (DACAD: Dachlinieneingabe).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_lines: Vec<ManualLine>,
    /// Roof faces added by hand (DACAD: Neue Dachfläche).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_faces: Vec<ManualFace>,
    /// Calculate as a flat roof at the highest eave (DACAD: Berechnung ›
    /// Flachdach); see [`crate::flat`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub flat_roof: bool,
    /// Own names of the roof materials (DACAD: Materialnamen), index 0 for
    /// material 1. A missing or empty name keeps DACAD's default name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub material_names: Vec<String>,
    /// The result as it was when the job left the draft status (the figures
    /// an offer was made with), with the engine version that calculated it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_snapshot: Option<crate::snapshot::ResultSnapshot>,
    /// What the builder read from the drawings, for the roof check
    /// ([`crate::roofcheck`]). Not roof input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
    /// Top-level keys this build does not know (written by a later release
    /// of the same format version), kept and written back as they are.
    /// Never read by the core; bounded by [`MAX_EXTRA_BYTES`] and
    /// [`MAX_EXTRA_DEPTH`]. A key named `__proto__` is not kept, at any
    /// depth ([`without_proto`]).
    #[serde(flatten, deserialize_with = "extra_without_proto")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// A line drawn by hand on the calculated roof (DACAD: Dachlinieneingabe).
/// DACAD takes its ends from the roof points it snaps to (z included, else
/// 0), lets the user pick its type, length and label, and counts it in the
/// line totals of its type. Unlike DACAD, which drops such lines when the
/// roof is recalculated, Tectora keeps them in the project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ManualLine {
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// DACAD line code: T, F, G, K, OL, OR, OS, P, c, S, WV, WH, WS count in
    /// the line totals; M (dimension line), X (division) and the rest do not.
    pub code: String,
    /// Length typed in by hand instead of the measured one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// DACAD line codes that count in the line totals.
pub const COUNTED_LINE_CODES: [&str; 13] = [
    "T", "F", "G", "K", "OL", "OR", "OS", "P", "c", "S", "WV", "WH", "WS",
];

/// Every code a hand-drawn line can have: the counted ones, M (dimension
/// line) and X (division). The editor and `set_manual` offer only these,
/// and a received job's other codes become M (audit 2026-11-22 ARCH-403
/// item 2).
pub const MANUAL_LINE_CODES: [&str; 15] = [
    "M", "T", "F", "G", "K", "P", "OL", "OR", "OS", "c", "S", "WV", "WH", "WS", "X",
];

impl ManualLine {
    /// The line's length: the one typed in, else the 3D distance of its ends.
    pub fn length(&self) -> f64 {
        self.length.unwrap_or_else(|| {
            let d = [
                self.b[0] - self.a[0],
                self.b[1] - self.a[1],
                self.b[2] - self.a[2],
            ];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
    }

    /// Whether the line counts in the line totals of its code.
    pub fn counted(&self) -> bool {
        COUNTED_LINE_CODES.contains(&self.code.as_str())
    }
}

/// A roof face added by hand (DACAD: Neue Dachfläche): a plan polygon and
/// the pitch DACAD asks for. Its area is the plan area over the cosine of
/// the pitch (Tectora's reading; not yet checked against DACAD's numbers).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ManualFace {
    pub points: Vec<Point2>,
    pub pitch_deg: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl ManualFace {
    /// Sloped area, m². 0 for fewer than 3 corners or a pitch outside
    /// 0°..90°, and for a (near) vertical pitch, whose cosine (below 1e-6,
    /// about 89.99994°) would blow a small plan area up to millions of m².
    pub fn area(&self) -> f64 {
        let n = self.points.len();
        if n < 3 || !self.pitch_counts() {
            return 0.0;
        }
        let plan: f64 = (0..n)
            .map(|i| {
                let (p, q) = (self.points[i], self.points[(i + 1) % n]);
                p.x * q.y - q.x * p.y
            })
            .sum::<f64>()
            .abs()
            / 2.0;
        plan / self.pitch_deg.to_radians().cos()
    }

    /// Whether the face's outline crosses itself (a bow tie: corners given
    /// out of order), or touches or folds over itself so that its area is
    /// wrong ([`folded_loop`], HUNT-1902). Its [`ManualFace::area`] is then
    /// the difference of its lobes; new faces like this are refused
    /// ([`crate::edit::check_manual_face`]), stored ones are warned about
    /// ([`crate::check::WarningKind::ManualFaceCrosses`]).
    pub fn crosses(&self) -> bool {
        !crossing_edges(&self.points).is_empty() || folded_loop(&self.points)
    }

    /// Whether the pitch gives the face an area (see [`ManualFace::area`]).
    pub fn pitch_counts(&self) -> bool {
        self.pitch_deg >= 0.0 && self.pitch_deg < 90.0 && self.pitch_deg.to_radians().cos() > 1e-6
    }
}

impl Project {
    /// The name of roof material `m`: the project's own name, else DACAD's.
    pub fn material_name(&self, m: u8) -> String {
        let i = usize::from(m.max(1) - 1);
        match self.material_names.get(i).map(|s| s.trim()) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => DACAD_MATERIAL_NAMES
                .get(i)
                .map_or_else(|| format!("Material {m}"), |s| (*s).to_string()),
        }
    }

    /// The name of roof material `m` for MCP and the CLI: the project's own
    /// name, else a neutral English one ([`MATERIAL_LABELS`]). The
    /// reference program's German defaults stay in its file writers and the
    /// price-sheet export (audit ERR-004).
    pub fn material_label(&self, m: u8) -> String {
        let i = usize::from(m.max(1) - 1);
        match self.material_names.get(i).map(|s| s.trim()) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => MATERIAL_LABELS
                .get(i)
                .map_or_else(|| format!("material {m}"), |s| (*s).to_string()),
        }
    }

    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: name.into(),
            notes: String::new(),
            job: JobInfo::default(),
            parts: Vec::new(),
            dormers: Vec::new(),
            chimneys: Vec::new(),
            windows: Vec::new(),
            roof_openings: Vec::new(),
            towers: Vec::new(),
            manual_lines: Vec::new(),
            manual_faces: Vec::new(),
            flat_roof: false,
            material_names: Vec::new(),
            result_snapshot: None,
            evidence: None,
            extra: serde_json::Map::new(),
        }
    }

    /// The project file's text. Always stamped with the current
    /// [`SCHEMA_VERSION`]: whatever version the design was read at (or the
    /// editor made it with), the file holds the current fields, and a
    /// release that does not know them must refuse it.
    pub fn to_json(&self) -> serde_json::Result<String> {
        if self.schema_version == SCHEMA_VERSION {
            return serde_json::to_string_pretty(self);
        }
        let mut stamped = self.clone();
        stamped.schema_version = SCHEMA_VERSION;
        serde_json::to_string_pretty(&stamped)
    }

    /// Reads a project file of this or an older format version, migrating
    /// it to [`SCHEMA_VERSION`]; a newer format is an error.
    pub fn from_json(s: &str) -> serde_json::Result<Self> {
        let mut v: serde_json::Value = serde_json::from_str(s)?;
        migrate(&mut v)?;
        let mut p: Self = serde_json::from_value(v)?;
        // Evidence from a file keeps the rules a write keeps: unique ids,
        // the counter above them, clean sheet file names (fix-r1 BUG-5,
        // ARCH-002).
        if let Some(e) = &mut p.evidence {
            e.repair();
        }
        Ok(p)
    }

    /// Sets the job status. When the job leaves the draft status its result
    /// is stored (see [`Project::result_snapshot`]) unless one is stored
    /// already; returns whether it was.
    pub fn set_status(&mut self, status: JobStatus) -> bool {
        let leaves_draft = self.job.status == JobStatus::Draft && status != JobStatus::Draft;
        self.job.status = status;
        if leaves_draft && self.result_snapshot.is_none() {
            self.result_snapshot = Some(crate::snapshot::take(self));
            return true;
        }
        false
    }
}

/// The one key name the unknown keys never carry (audit 2026-11-23
/// ARCH-1202): JavaScript's `JSON.parse` keeps it, but a copy made with
/// `out[k] = v` (the app's merge, Svelte's snapshot) sets the object's
/// prototype instead, and the editor showed what was not in the job.
pub const DROPPED_KEY: &str = "__proto__";

fn extra_without_proto<'de, D>(d: D) -> Result<serde_json::Map<String, serde_json::Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut extra = serde_json::Map::<String, serde_json::Value>::deserialize(d)?;
    without_proto(&mut extra);
    Ok(extra)
}

/// Removes every key named [`DROPPED_KEY`] from `map` and from the
/// objects inside it, at any depth, without recursion.
pub fn without_proto(map: &mut serde_json::Map<String, serde_json::Value>) {
    map.remove(DROPPED_KEY);
    let mut stack: Vec<&mut serde_json::Value> = map.values_mut().collect();
    while let Some(v) = stack.pop() {
        match v {
            serde_json::Value::Array(a) => stack.extend(a.iter_mut()),
            serde_json::Value::Object(o) => {
                o.remove(DROPPED_KEY);
                stack.extend(o.values_mut());
            }
            _ => {}
        }
    }
}

/// Runs `f` and turns a panic into an error, so one bad design cannot take
/// down the app or the MCP server. The geometry kernel is a port of DACAD's
/// core and still has `expect`s on cases DACAD itself aborts on.
///
/// The stop of a bounded calculation ([`crate::work`]) is passed on to the
/// [`crate::work::bounded`] that set the limit, so an inner guard never
/// turns it into an empty roof; outside one it is [`crate::work::TOO_COMPLEX`].
pub fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|e| {
        if crate::work::is_too_complex(&*e) {
            if crate::work::active() {
                std::panic::resume_unwind(e);
            }
            return crate::work::TOO_COMPLEX.to_string();
        }
        let msg = e
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| e.downcast_ref::<&str>().copied())
            .unwrap_or("unknown error");
        format!("roof calculation failed: {msg}")
    })
}

/// Customer and job details of a design, like the job header in DACAD lists.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct JobInfo {
    /// Job or offer number.
    pub number: String,
    pub customer: String,
    pub address: String,
    pub status: JobStatus,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    #[default]
    Draft,
    Offer,
    Ordered,
    Done,
}

/// One closed footprint whose edges each carry their own roof definition
/// (like DACAD: every wall line has pitch, eave height and overhang).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RoofPart {
    pub name: String,
    /// Edges in order; edge `i` runs from `edges[i].start` to `edges[i+1].start`.
    pub edges: Vec<EdgeDef>,
    /// Height of the building: the top of its walls above ground, m.
    /// Tectora's own value: DACAD has no building height (its core reads
    /// every height from the walls' roof definitions), so it changes no
    /// roof figure. The eave height of a wall is its own input and may be
    /// lower than the building (DACAD measures the eave at the overhang
    /// line, below the wall top) or higher. `None` in files from before
    /// the field: the building is as high as its lowest eave, as the
    /// editor showed it then ([`RoofPart::building_height`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

impl RoofPart {
    /// A part with these walls and no building height of its own.
    pub fn new(name: impl Into<String>, edges: Vec<EdgeDef>) -> Self {
        RoofPart {
            name: name.into(),
            edges,
            height: None,
        }
    }

    /// The building's height ([`RoofPart::height`]), else its lowest eave
    /// height; `None` for a part without walls.
    pub fn building_height(&self) -> Option<f64> {
        self.height
            .or_else(|| self.edges.iter().map(|e| e.eave_height).reduce(f64::min))
    }

    /// Gives a part without a height of its own the height it shows now
    /// (its lowest eave), so that changing a wall's eave height afterwards
    /// does not change the building height. Called before an eave edit.
    pub fn freeze_height(&mut self) {
        if self.height.is_none() {
            self.height = self.building_height();
        }
    }

    pub fn outline(&self) -> Vec<Point2> {
        self.edges.iter().map(|e| e.start).collect()
    }

    /// Reorders edges so the outline is counter-clockwise.
    pub fn normalize_ccw(&mut self) {
        if signed_area(&self.outline()) < 0.0 {
            // Reversing the vertex order also flips which edge each definition
            // belongs to: edge i (v_i -> v_i+1) becomes (v_i+1 -> v_i).
            let n = self.edges.len();
            let starts: Vec<Point2> = self.edges.iter().map(|e| e.start).collect();
            let mut edges: Vec<EdgeDef> = Vec::with_capacity(n);
            for i in (0..n).rev() {
                let mut e = self.edges[i].clone();
                e.start = starts[(i + 1) % n];
                e.direction_rad = e.direction_rad.map(|a| a + std::f64::consts::PI);
                edges.push(e);
            }
            self.edges = edges;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EdgeDef {
    pub start: Point2,
    /// Roof pitch in degrees; 90 means a gable (vertical wall, no roof plane).
    pub pitch_deg: f64,
    /// Height of the eave line above ground, m.
    pub eave_height: f64,
    /// Horizontal eave overhang beyond the wall, m.
    pub overhang: f64,
    /// Clipped gable (Krüppelwalm) on a gable edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half_hip: Option<HalfHip>,
    /// Pitch breaks (DACAD: Knick) above the eave, e.g. a mansard roof:
    /// from each break's height on, the plane continues at its pitch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<PitchBreak>,
    /// DACAD priority (0 or 1). Where this plane and a parallel one meet in a
    /// horizontal line, the plane with priority ends there; without one, the
    /// steeper plane ends.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub priority: u8,
    /// Direction of a zero-length edge (radians). DACAD uses such marker
    /// edges at steps between collinear walls to say how the roof turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction_rad: Option<f64>,
    /// A gable, or a wall leaning outward (over 90°), covered with the roof
    /// material (DACAD: such a wall with a material): its area counts as
    /// roof area. Walls sloped below 90° always carry the material.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clad: bool,
    /// Roof material of the wall's faces (DACAD: Material in the roof
    /// definition), numbered as in DACAD's material list from 1: 1 tiles,
    /// 2 sheet metal, 3 stone, 4 slate, 5 solar panels (DACAD.exe string
    /// table 1601-1605; 1600 is "no material"). Whether a gable carries it
    /// is [`EdgeDef::clad`]; DACAD's core only sees that flag, so the
    /// number only splits the roof area by material.
    #[serde(
        default = "default_material",
        skip_serializing_if = "is_default_material"
    )]
    pub material: u8,
    /// The DACAD wall record this edge was imported from. DACAD's core
    /// takes each wall as recorded (its own length and direction, in file
    /// order), which matters where the walls of a file do not quite meet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<WallSource>,
}

/// A wall record of an imported DACAD file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WallSource {
    /// Wall number in the file, from 1; walls are listed in this order.
    pub id: u16,
    /// Roof number.
    pub roof: u16,
    pub start: Point2,
    pub length: f64,
    /// Direction, degrees.
    pub angle_deg: f64,
}

/// Largest coordinate, height or overhang the engine accepts, m. Finite
/// values beyond it (e.g. `1e308` in a hand-edited file) overflow in the
/// engine's arithmetic and give NaN geometry; no roof is 1000 km away.
pub const MAX_COORD: f64 = 1e6;

/// Smallest and largest wall pitch DACAD accepts, degrees (help,
/// "Voreinstellungen": "Dachneigungen unter 2 Grad oder über 178 Grad sind
/// nicht zugelassen").
pub const MIN_PITCH_DEG: f64 = 2.0;
pub const MAX_PITCH_DEG: f64 = 178.0;

/// Heights closer than this count as the same height for the pitch-break
/// checks: half of DACAD's 1 cm input step.
const HEIGHT_EPS: f64 = 0.005;

/// A finite number within [`MAX_COORD`].
fn sane(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_COORD
}

fn finite_point(p: Point2) -> bool {
    sane(p.x) && sane(p.y)
}

/// DACAD's default material names (DACAD.exe strings 1601-1605, German
/// build), material 1 first.
pub const DACAD_MATERIAL_NAMES: [&str; DACAD_MATERIALS as usize] =
    ["Ziegel", "Blech", "Stein", "Schiefer", "Solarpanel"];

/// Neutral English names of the default materials, material 1 first, as
/// MCP and the CLI give them.
pub const MATERIAL_LABELS: [&str; DACAD_MATERIALS as usize] =
    ["tiles", "sheet metal", "stone", "slate", "solar panels"];

/// DACAD's first material (tiles), the material of a new wall.
pub const DEFAULT_MATERIAL: u8 = 1;
/// Materials in DACAD's default material list (DACAD.exe strings 1601-1605).
pub const DACAD_MATERIALS: u8 = 5;

fn default_material() -> u8 {
    DEFAULT_MATERIAL
}

fn is_default_material(v: &u8) -> bool {
    *v == DEFAULT_MATERIAL
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

impl EdgeDef {
    /// What makes this edge unusable for the engine (see [`Project::validate`]).
    /// Codes and English messages of [`EdgeDef::problems`].
    pub const PROBLEMS: [(&'static str, &'static str); 11] = [
        ("start_nan", "start point is not a number or out of range"),
        ("pitch_range", "pitch must be between 2° and 178°"),
        ("eave_nan", "eave height is not a number or out of range"),
        ("eave_negative", "eave height must be zero or positive"),
        ("overhang_negative", "overhang must be zero or positive"),
        ("overhang_nan", "overhang is not a number or out of range"),
        ("direction_nan", "direction is not a number"),
        (
            "stacked_nan",
            "half-hip or pitch break is not a number or out of range",
        ),
        ("break_below_eave", "pitch break lies below the eave"),
        ("break_duplicate", "two pitch breaks at the same height"),
        ("half_hip_below_eave", "half-hip lies below the eave"),
    ];

    /// What keeps the roof engine from using this edge, as
    /// `(code, English message)`.
    pub fn problems(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let stacked = self
            .half_hip
            .iter()
            .map(|h| (h.height, h.pitch_deg))
            .chain(self.breaks.iter().map(|b| (b.height, b.pitch_deg)));
        // DACAD's input limits (help, "Voreinstellungen" and
        // "Dachdefinitionen"): "Dachneigungen unter 2 Grad oder über 178 Grad
        // sind nicht zugelassen", "Minimale Traufenhöhe ist 0"; pitch-break
        // errors "Knickhöhe liegt tiefer als Traufe!" and "Knickhöhe bereits
        // vorhanden!" (DACAD.exe strings 211, 212).
        let pitch_ok = |p: f64| (MIN_PITCH_DEG..=MAX_PITCH_DEG).contains(&p);
        // A half-hip is a roof plane like any other: DACAD's pitch limit
        // holds for it too, and a pitch of 0 divides by zero in the core
        // (x87 division by zero in the plane setup). It starts above the
        // eave like a pitch break.
        let half_hip_low = self
            .half_hip
            .as_ref()
            .is_some_and(|h| h.height < self.eave_height - HEIGHT_EPS);
        let breaks_low = self
            .breaks
            .iter()
            .any(|b| b.height < self.eave_height - HEIGHT_EPS);
        let breaks_dup = self.breaks.iter().enumerate().any(|(i, a)| {
            self.breaks[..i]
                .iter()
                .any(|b| (a.height - b.height).abs() <= HEIGHT_EPS)
        });
        let checks = [
            !finite_point(self.start),
            !pitch_ok(self.pitch_deg)
                || self.breaks.iter().any(|b| !pitch_ok(b.pitch_deg))
                || self
                    .half_hip
                    .as_ref()
                    .is_some_and(|h| h.pitch_deg.is_finite() && !pitch_ok(h.pitch_deg)),
            !sane(self.eave_height),
            self.eave_height < 0.0,
            // A negative overhang and one that is no number or out of
            // range are two codes, as for the eave height (audit r25
            // HUNT-2404: 1e9 was told to be "zero or positive").
            self.overhang < 0.0 && sane(self.overhang),
            !sane(self.overhang),
            self.direction_rad.is_some_and(|a| !a.is_finite()),
            stacked.into_iter().any(|(h, p)| !sane(h) || !p.is_finite()),
            breaks_low,
            breaks_dup,
            half_hip_low,
        ];
        checks
            .into_iter()
            .zip(Self::PROBLEMS)
            .filter(|c| c.0)
            .map(|c| c.1)
    }

    /// A vertical wall. A pitch over 90° is a plane leaning outward, not a
    /// gable (DACAD case C71).
    pub fn is_gable(&self) -> bool {
        (self.pitch_deg - 90.0).abs() <= 90.0 - GABLE_PITCH_DEG
    }

    /// The sloped planes of this wall from bottom to top, as
    /// `(start height, pitch)`, like DACAD's stacked roof definitions.
    /// A gable has none unless it is clipped (Krüppelwalm): then its plane
    /// starts at the half-hip height. A gable without a half-hip that
    /// carries pitch breaks takes its lowest sloped break as that plane, as
    /// the standard calculation does (its roof record writes the break as
    /// the record after the gable's, record for record a half-hip; audit
    /// r25 MATH-2401, owner decision 4). Breaks at or below the previous
    /// plane's start are ignored; a vertical break ends the planes (the
    /// wall is a gable above it). Used only by Tectora's own engine.
    pub fn planes(&self) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        let mut breaks = self.breaks.clone();
        breaks.sort_by(|a, b| a.height.total_cmp(&b.height));
        if !self.is_gable() {
            out.push((self.eave_height, self.pitch_deg));
        } else if let Some(h) = &self.half_hip {
            if h.pitch_deg > 0.0 && h.pitch_deg < GABLE_PITCH_DEG {
                out.push((h.height, h.pitch_deg));
            }
        } else if let Some(i) = breaks
            .iter()
            .position(|b| b.pitch_deg > 0.0 && b.pitch_deg < GABLE_PITCH_DEG)
        {
            let first = breaks.remove(i);
            out.push((first.height, first.pitch_deg));
        }
        if out.is_empty() {
            return out;
        }
        for b in breaks {
            let last = out.last().expect("not empty").0;
            if b.height > last + 1e-6 && b.pitch_deg > 0.0 {
                // A vertical break turns the plane into a gable from there.
                out.push((b.height, b.pitch_deg.min(90.0)));
                if b.pitch_deg >= GABLE_PITCH_DEG {
                    break;
                }
            }
        }
        out
    }
}

/// A change of pitch at a height above the eave (DACAD: Knick).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PitchBreak {
    /// Height of the break line, m above ground.
    pub height: f64,
    pub pitch_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HalfHip {
    /// Height at which the hipped part starts, m above ground.
    pub height: f64,
    pub pitch_deg: f64,
}

/// A dormer stored as its open wall polyline (front edge plus cheeks).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Dormer {
    pub edges: Vec<EdgeDef>,
    pub end: Point2,
    /// The main-roof wall (start and end point) whose roof plane the dormer
    /// sits on. DACAD cuts the dormer with that plane wherever the dormer
    /// stands (V1 roof record, DACAD cases D101_0013, D101_0020); without
    /// it the faces under the dormer's walls are the hosts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_wall: Option<[Point2; 2]>,
}

/// A chimney (or other penetration) as a convex plan polygon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Chimney {
    #[serde(default)]
    pub corners: Vec<Point2>,
    /// Top height, m above ground. Does not affect quantities.
    #[serde(default)]
    pub height: f64,
}

/// The smallest plan area of a chimney or roof opening, m² (1 cm²).
pub const MIN_OPENING_AREA: f64 = 1e-4;

/// Corners of a chimney or roof opening closer than this, m, one after
/// the other, are one corner ([`without_repeated_corners`]); the same
/// millimetre as a hand-drawn face's ([`folded_loop`]).
pub const REPEATED_CORNER: f64 = 1e-3;

/// `corners` (a closed outline) without a corner within
/// [`REPEATED_CORNER`] of the one kept before it, the last also against
/// the first: a corner given twice is one corner (round 4 HUNT-301).
/// Points that are not finite are kept, for the checks that refuse them.
pub fn without_repeated_corners(corners: &[Point2]) -> Vec<Point2> {
    let same = |a: Point2, b: Point2| a.distance(b) < REPEATED_CORNER;
    let mut out: Vec<Point2> = Vec::with_capacity(corners.len());
    for &p in corners {
        if out.last().is_none_or(|&q| !same(q, p)) {
            out.push(p);
        }
    }
    while out.len() > 1 && same(out[0], out[out.len() - 1]) {
        out.pop();
    }
    out
}

impl Chimney {
    /// False for a chimney or roof opening without plan area (all corners
    /// on one point or one line, e.g. width 0 from an AI client or a
    /// damaged file). The cut treats such a polygon as covering its whole
    /// face, so the roof area drops to zero without a warning (ERR-002):
    /// it is a problem of the object ([`Project::problems`]), never input
    /// for the calculation.
    pub fn has_area(&self) -> bool {
        let a = crate::geom::signed_area(&self.corners).abs();
        a.is_finite() && a >= MIN_OPENING_AREA
    }
}

/// A roof window (DACAD: Dachfenster). The position is the plan point of
/// its lower corner at the start of the eave; width runs along the eave and
/// height up the slope, both in the roof plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RoofWindow {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// JSON Schema of the `.tectora` project file (committed as
/// `docs/tectora.schema.json`).
pub fn json_schema() -> serde_json::Value {
    let mut v = serde_json::to_value(schemars::schema_for!(Project)).expect("schema is JSON");
    v["$id"] = "https://github.com/jakubkodajek/tectora/blob/main/docs/tectora.schema.json".into();
    v["title"] = "Tectora project".into();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_infinite_number_is_refused_before_it_is_saved_as_null() {
        // MATH-001: JSON writes inf as null, and the job no longer opens.
        let mut p = Project::new("t");
        let mut e = crate::edit::plain_edge(Point2::new(0.0, 0.0), 40.0, 3.0, 0.5);
        p.parts.push(RoofPart {
            height: None,
            name: "A".into(),
            edges: vec![e.clone(); 3],
        });
        assert!(p.check_input().is_ok());
        e.eave_height = f64::INFINITY;
        p.parts[0].edges[1] = e;
        assert_eq!(p.check_input().unwrap_err().code, "out_of_range");
    }

    #[test]
    fn edges_outside_dacad_input_limits_are_problems() {
        // DACAD help: pitch 2-178°, eave height >= 0; strings 211/212:
        // a pitch break below the eave or twice at one height.
        let codes = |f: &dyn Fn(&mut EdgeDef)| {
            let mut e = crate::edit::plain_edge(Point2::new(0.0, 0.0), 40.0, 3.0, 0.5);
            f(&mut e);
            e.problems().map(|(c, _)| c).collect::<Vec<_>>()
        };
        assert!(codes(&|_| {}).is_empty());
        assert!(codes(&|e| e.pitch_deg = 2.0).is_empty());
        assert!(codes(&|e| e.pitch_deg = 178.0).is_empty());
        assert!(codes(&|e| e.eave_height = 0.0).is_empty());
        assert_eq!(codes(&|e| e.pitch_deg = 1.9), ["pitch_range"]);
        assert_eq!(codes(&|e| e.pitch_deg = 178.1), ["pitch_range"]);
        assert_eq!(codes(&|e| e.eave_height = -0.01), ["eave_negative"]);
        let brk = |h: f64, p: f64| PitchBreak {
            height: h,
            pitch_deg: p,
        };
        assert!(codes(&|e| e.breaks = vec![brk(3.0, 30.0), brk(5.0, 20.0)]).is_empty());
        assert_eq!(
            codes(&|e| e.breaks = vec![brk(2.9, 30.0)]),
            ["break_below_eave"]
        );
        assert_eq!(
            codes(&|e| e.breaks = vec![brk(5.0, 30.0), brk(5.004, 20.0)]),
            ["break_duplicate"]
        );
        assert_eq!(codes(&|e| e.breaks = vec![brk(5.0, 1.0)]), ["pitch_range"]);
        // A half-hip is held to the same limits; pitch 0 with a pitch break
        // on the same gable divided by zero in the core (audit ERR-010).
        let hh = |h: f64, p: f64| {
            Some(HalfHip {
                height: h,
                pitch_deg: p,
            })
        };
        assert!(codes(&|e| e.half_hip = hh(5.0, 50.0)).is_empty());
        assert_eq!(codes(&|e| e.half_hip = hh(5.0, 0.0)), ["pitch_range"]);
        assert_eq!(codes(&|e| e.half_hip = hh(5.0, -10.0)), ["pitch_range"]);
        assert_eq!(codes(&|e| e.half_hip = hh(5.0, 1.9)), ["pitch_range"]);
        assert_eq!(
            codes(&|e| e.half_hip = hh(2.0, 50.0)),
            ["half_hip_below_eave"]
        );
        assert_eq!(
            codes(&|e| e.half_hip = hh(-1.0, 50.0)),
            ["half_hip_below_eave"]
        );
        assert_eq!(codes(&|e| e.half_hip = hh(5.0, f64::NAN)), ["stacked_nan"]);
    }

    #[test]
    fn walls_that_cross_are_a_problem() {
        let part = |pts: &[(f64, f64)]| {
            RoofPart::new(
                "A",
                pts.iter()
                    .map(|&(x, y)| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.5))
                    .collect(),
            )
        };
        let rect = part(&[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)]);
        assert!(crossing_walls(&rect).is_empty());
        // Bow tie: walls 0 and 2 cross.
        let bow = part(&[(0.0, 0.0), (10.0, 0.0), (0.0, 8.0), (10.0, 8.0)]);
        assert_eq!(crossing_walls(&bow), [1]);
        // An L and a notch touching a wall at a corner do not cross.
        let l = part(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (5.0, 4.0),
            (5.0, 8.0),
            (0.0, 8.0),
        ]);
        assert!(crossing_walls(&l).is_empty());
        let touch = part(&[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (5.0, 0.0), (0.0, 8.0)]);
        assert!(crossing_walls(&touch).is_empty());
        // A corner dragged over the opposite wall.
        let dragged = part(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 8.0),
            (5.0, -4.0),
            (0.0, 8.0),
        ]);
        assert!(!crossing_walls(&dragged).is_empty());
        let mut p = crate::examples::find("gable").unwrap().project();
        p.parts = vec![bow];
        assert!(
            p.problems()
                .iter()
                .any(|q| q.code == "walls_cross" && q.edge == Some(1))
        );
    }

    /// Audit 2026-11-21 HUNT-106: an outline that runs round twice, or
    /// whose walls lie on each other, is not one building: the roof had
    /// twice the area and no eave, with no problem reported.
    #[test]
    fn walls_that_retrace_the_outline_are_a_problem() {
        let part = |pts: &[(f64, f64)]| {
            RoofPart::new(
                "A",
                pts.iter()
                    .map(|&(x, y)| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.5))
                    .collect(),
            )
        };
        let r = [(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)];
        let twice: Vec<(f64, f64)> = r.iter().chain(r.iter()).copied().collect();
        assert_eq!(overlapping_walls(&part(&twice)), [4, 5, 6, 7]);
        // A wall run back over part of another one.
        let back = part(&[
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 8.0),
            (6.0, 8.0),
            (6.0, 0.0),
            (3.0, 0.0),
            (3.0, -0.0001),
            (0.0, 8.0),
        ]);
        assert!(!overlapping_walls(&back).is_empty());
        // Ordinary outlines: rectangle, L, a notch touching a wall, two
        // walls in line one after the other.
        assert!(overlapping_walls(&part(&r)).is_empty());
        let l = part(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (5.0, 4.0),
            (5.0, 8.0),
            (0.0, 8.0),
        ]);
        assert!(overlapping_walls(&l).is_empty());
        let touch = part(&[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (5.0, 0.0), (0.0, 8.0)]);
        assert!(overlapping_walls(&touch).is_empty());
        let inline = part(&[(0.0, 0.0), (5.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)]);
        assert!(overlapping_walls(&inline).is_empty());
        let u = part(&[
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 8.0),
            (8.0, 8.0),
            (8.0, 3.0),
            (4.0, 3.0),
            (4.0, 8.0),
            (0.0, 8.0),
        ]);
        assert!(overlapping_walls(&u).is_empty());
        let mut p = crate::examples::find("gable").unwrap().project();
        p.parts = vec![part(&twice)];
        let codes: Vec<_> = p.problems().iter().map(|q| (q.code, q.edge)).collect();
        assert!(codes.contains(&("walls_overlap", Some(4))), "{codes:?}");
        assert!(p.validate().unwrap_err()[0].contains("runs over another wall"));
    }

    /// Audit 2026-11-21 HUNT-202, TEST-208: two wings meeting corner to
    /// corner touch at one point only; the core calculates the roof, so it
    /// is no `walls_overlap`.
    #[test]
    fn an_outline_touching_itself_at_one_corner_is_no_overlap() {
        let part = |pts: &[(f64, f64)]| {
            RoofPart::new(
                "A",
                pts.iter()
                    .map(|&(x, y)| crate::edit::plain_edge(Point2::new(x, y), 35.0, 3.0, 0.5))
                    .collect(),
            )
        };
        let bow = part(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0, 5.0),
            (10.0, 5.0),
            (10.0, 10.0),
            (5.0, 10.0),
            (5.0, 5.0),
            (0.0, 5.0),
        ]);
        assert!(overlapping_walls(&bow).is_empty());
        let corner_l = part(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 5.0),
            (5.0, 5.0),
            (5.0, 10.0),
            (0.0, 10.0),
            (0.0, 5.0),
            (5.0, 5.0),
        ]);
        assert!(overlapping_walls(&corner_l).is_empty());
        let mut p = crate::examples::find("gable").unwrap().project();
        p.parts = vec![bow];
        assert!(p.validate().is_ok(), "{:?}", p.validate());
        let area = crate::quantities::roof_totals(&p).roof_area;
        assert!(area > 50.0, "{area}");
    }

    /// Audit 2026-11-21 HUNT-201: a direction marker does not switch the
    /// check off for the whole part; imported wall records still do.
    #[test]
    fn a_direction_marker_does_not_switch_the_overlap_check_off() {
        let edge = |x: f64, y: f64| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.5);
        let r = [(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)];
        let twice: Vec<EdgeDef> = r.iter().chain(r.iter()).map(|&(x, y)| edge(x, y)).collect();
        let marker = || {
            let mut m = edge(12.0, 0.0);
            m.direction_rad = Some(0.0);
            m
        };
        let mut marked = twice.clone();
        marked.insert(1, marker());
        assert_eq!(overlapping_walls(&RoofPart::new("A", marked)), [5, 6, 7, 8]);
        let mut p = crate::examples::find("gable").unwrap().project();
        let mut marked = twice.clone();
        marked.insert(1, marker());
        p.parts = vec![RoofPart::new("A", marked)];
        assert!(p.problems().iter().any(|q| q.code == "walls_overlap"));
        // A rectangle with a marker stays fine.
        let mut one: Vec<EdgeDef> = r.iter().map(|&(x, y)| edge(x, y)).collect();
        one.insert(1, marker());
        assert!(overlapping_walls(&RoofPart::new("A", one)).is_empty());
        // Imported wall records do not switch the check off (HUNT-302).
        let mut sourced = twice.clone();
        sourced[2].source = Some(WallSource {
            id: 1,
            roof: 1,
            start: Point2::new(12.0, 8.0),
            length: 12.0,
            angle_deg: 180.0,
        });
        assert!(!overlapping_walls(&RoofPart::new("A", sourced)).is_empty());
        // A second lap a centimetre inside the first: walls side by side,
        // not on each other.
        let g = 0.01;
        let pts = [
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 8.0),
            (0.0, 8.0),
            (g * 4.0 / (8.0 - g), 4.0),
            (g, g),
            (12.0 - g, g),
            (12.0 - g, 8.0 - g),
            (g, 8.0 - g),
        ];
        let spiral = RoofPart::new("A", pts.iter().map(|&(x, y)| edge(x, y)).collect());
        assert!(overlapping_walls(&spiral).is_empty());
    }

    /// Audit 2026-11-22 HUNT-304: a direction marker a few millimetres
    /// long, which the core snaps back to a point, is no wall drawn back:
    /// the wall after it continues the one before it (sample HPS01 without
    /// its wall records).
    #[test]
    fn a_millimetre_marker_is_no_wall_drawn_back() {
        let edge = |x: f64, y: f64, dir: Option<f64>| {
            let mut e = crate::edit::plain_edge(Point2::new(x, y), 35.0, 3.0, 0.5);
            e.direction_rad = dir;
            e
        };
        let pi = std::f64::consts::PI;
        // A wing up along x = 11 with a 2.4 mm marker pointing back down.
        let hps = RoofPart::new(
            "A",
            vec![
                edge(0.0, 0.0, None),
                edge(15.8, 0.0, None),
                edge(15.8, 12.0, None),
                edge(11.0, 12.0, None),
                edge(11.0, 14.7624, Some(pi)),
                edge(11.0, 14.76, None),
                edge(11.0, 20.0, None),
                edge(5.6, 20.0, None),
                edge(5.6, 12.0, None),
                edge(0.0, 12.0, None),
            ],
        );
        assert!(overlapping_walls(&hps).is_empty());
        // A rectangle with a 3 mm marker pointing back along its eave.
        let mm = RoofPart::new(
            "A",
            vec![
                edge(0.0, 0.0, None),
                edge(6.0, 0.0, Some(pi)),
                edge(5.997, 0.0, None),
                edge(12.0, 0.0, None),
                edge(12.0, 8.0, None),
                edge(0.0, 8.0, None),
            ],
        );
        assert!(overlapping_walls(&mm).is_empty());
        // A wall drawn back 2 cm after a marker is still one.
        let back = RoofPart::new(
            "A",
            vec![
                edge(0.0, 0.0, None),
                edge(6.0, 0.0, Some(pi)),
                edge(5.98, 0.0, None),
                edge(12.0, 0.0, None),
                edge(12.0, 8.0, None),
                edge(0.0, 8.0, None),
            ],
        );
        assert!(!overlapping_walls(&back).is_empty());
    }

    /// Audit 2026-11-21 ARCH-205 item 1: `2.0` is version 2, `1e30` a
    /// version too new (or a damaged file), `3.5` no whole number.
    #[test]
    fn a_format_version_written_as_a_float_is_read_as_its_number() {
        let mut v: serde_json::Value = serde_json::from_str(
            &crate::examples::find("gable")
                .unwrap()
                .project()
                .to_json()
                .unwrap(),
        )
        .unwrap();
        let with = |v: &mut serde_json::Value, version: &str| {
            v["schema_version"] = serde_json::from_str(version).unwrap();
            Project::from_json(&v.to_string())
        };
        assert!(with(&mut v, "2.0").is_ok());
        let e = with(&mut v, "1e30").unwrap_err().to_string();
        assert!(e.contains("newer") && !e.contains("whole number"), "{e}");
        let e = with(&mut v, "3.5").unwrap_err().to_string();
        assert!(e.contains("whole number"), "{e}");
        let e = with(&mut v, "99").unwrap_err().to_string();
        assert!(e.contains("newer Tectora"), "{e}");
    }

    #[test]
    fn check_limits_reports_the_bad_value() {
        let mut p = crate::examples::find("gable").unwrap().project();
        assert!(p.check_limits().is_ok());
        p.parts[0].edges[1].overhang = 1e300;
        let err = p.check_limits().unwrap_err();
        assert!(err.contains("parts[0].edges[1].overhang"), "{err}");
    }

    #[test]
    fn the_limits_name_a_part_by_its_index_from_0_as_mcp_does() {
        // HUNTIO-007 item 5: "part 1" for the only part, index 0.
        let mut p = crate::examples::find("gable").unwrap().project();
        let wall = p.parts[0].edges[0].clone();
        p.parts[0].edges = vec![wall; MAX_PART_WALLS + 1];
        let err = p.check_limits().unwrap_err();
        assert!(err.contains("walls in part index 0:"), "{err}");
    }

    #[test]
    fn check_limits_ignores_the_stored_result() {
        let mut p = crate::examples::find("gable").unwrap().project();
        assert!(p.set_status(JobStatus::Offer));
        assert!(p.check_limits().is_ok());
    }

    /// Audit 2026-11-23 HUNT-901: unknown keys are metadata, not input
    /// geometry (lessons-learned 2026-11-03), at any depth; a known field
    /// out of range is still refused.
    #[test]
    fn check_limits_ignores_unknown_keys() {
        let mut p = crate::examples::find("gable").unwrap().project();
        p.extra.insert(
            "exported_at_ms".into(),
            serde_json::json!(1_732_300_000_000u64),
        );
        p.extra.insert(
            "crm".into(),
            serde_json::json!({ "price": 250_000.5, "ids": [1e21] }),
        );
        assert_eq!(p.check_limits(), Ok(()));
        p.parts[0].edges[0].start.x = 1e9;
        assert!(p.check_limits().unwrap_err().contains("out of range"));
    }

    /// `"k": [[…[]…]]` with `n` nested arrays.
    fn nested(n: usize) -> serde_json::Value {
        let mut v = serde_json::json!([]);
        for _ in 1..n {
            v = serde_json::Value::Array(vec![v]);
        }
        v
    }

    /// Audit 2026-11-23 ERR-1202, ARCH-1201: an unknown key nested near the
    /// parser's 128 levels made the change log and the app's commands fail.
    /// 32 levels pass, 33 are refused as `too_many`, with the reason.
    #[test]
    fn check_limits_refuses_deep_unknown_keys() {
        let mut p = crate::examples::find("gable").unwrap().project();
        p.extra.insert("crm".into(), nested(32));
        assert_eq!(p.check_input(), Ok(()));
        p.extra
            .insert("crm".into(), serde_json::json!({ "a": nested(31) }));
        assert_eq!(p.check_input(), Ok(()));
        p.extra.insert("crm".into(), nested(33));
        let e = p.check_input().unwrap_err();
        assert_eq!(e.code, "too_many");
        assert!(
            e.message
                .contains("unknown keys nested too deep: 33 levels (at most 32)"),
            "{e}"
        );
        p.extra
            .insert("crm".into(), serde_json::json!({ "a": nested(32) }));
        assert_eq!(p.check_input().unwrap_err().code, "too_many");
        // Thousands of levels built in code (no parser limit): no stack
        // overflow.
        p.extra.insert("crm".into(), nested(100_000));
        assert_eq!(p.check_input().unwrap_err().code, "too_many");
        // Dropped by hand: serde_json drops nested values recursively.
        let mut stack = vec![p.extra.remove("crm").unwrap()];
        while let Some(v) = stack.pop() {
            if let serde_json::Value::Array(a) = v {
                stack.extend(a);
            }
        }
    }

    /// Audit 2026-11-23 TEST-1302: objects inside objects, the usual shape
    /// of foreign data, count as arrays do, and so do both in turn.
    #[test]
    fn deep_unknown_objects_are_refused_as_deep_arrays_are() {
        let objects = |n: usize| {
            let mut v = serde_json::json!({});
            for _ in 1..n {
                v = serde_json::json!({ "a": v });
            }
            v
        };
        let mixed = |n: usize| {
            let mut v = serde_json::json!({});
            for k in 1..n {
                v = if k % 2 == 1 {
                    serde_json::Value::Array(vec![v])
                } else {
                    serde_json::json!({ "a": v })
                };
            }
            v
        };
        let mut p = crate::examples::find("gable").unwrap().project();
        for (shape, chain) in [
            ("objects", &objects as &dyn Fn(usize) -> serde_json::Value),
            ("mixed", &mixed),
        ] {
            p.extra.insert("crm".into(), chain(MAX_EXTRA_DEPTH));
            assert_eq!(p.extra_depth(), MAX_EXTRA_DEPTH, "{shape}");
            assert_eq!(p.check_input(), Ok(()), "{shape}");
            p.extra.insert("crm".into(), chain(MAX_EXTRA_DEPTH + 1));
            assert_eq!(p.extra_depth(), MAX_EXTRA_DEPTH + 1, "{shape}");
            let e = p.check_input().unwrap_err();
            assert_eq!(e.code, "too_many", "{shape}");
            assert!(e.message.contains("33 levels (at most 32)"), "{shape}: {e}");
        }
        // An object chain beside a short array: the deepest one counts.
        p.extra.insert("crm".into(), serde_json::json!([1, 2]));
        p.extra.insert("vendor".into(), objects(40));
        assert_eq!(p.check_input().unwrap_err().code, "too_many");
    }

    /// Audit 2026-11-23 ARCH-1202: JavaScript turns a key named `__proto__`
    /// into the object's prototype, so the core does not carry it: it is
    /// dropped from the unknown keys on every read, at any depth; other
    /// unknown keys, `constructor` among them, stay.
    #[test]
    fn a_key_named_proto_is_dropped_from_unknown_keys_on_load() {
        let p = crate::examples::find("gable").unwrap().project();
        let mut v = serde_json::to_value(&p).unwrap();
        v["__proto__"] = serde_json::json!({ "flat_roof": true });
        v["constructor"] = serde_json::json!({ "prototype": 1 });
        v["crm"] = serde_json::json!({ "a": [{ "__proto__": 1, "b": 2 }], "__proto__": 3 });
        let text = serde_json::to_string(&v).unwrap();
        for read in [
            Project::from_json(&text).unwrap(),
            serde_json::from_value::<Project>(v.clone()).unwrap(),
            serde_json::from_str::<Project>(&text).unwrap(),
        ] {
            assert!(!read.extra.contains_key("__proto__"), "{:?}", read.extra);
            assert!(!read.flat_roof);
            assert_eq!(
                read.extra["constructor"],
                serde_json::json!({ "prototype": 1 })
            );
            assert_eq!(read.extra["crm"], serde_json::json!({ "a": [{ "b": 2 }] }));
            assert!(!read.to_json().unwrap().contains("__proto__"));
        }
    }

    #[test]
    fn check_limits_refuses_more_parts_walls_or_objects_than_a_real_job_has() {
        // ARCH-002: 1000 parts took 77 s per calculation and a bundle-sized
        // job hung the library and the MCP server.
        let gable = crate::examples::find("gable").unwrap().project();
        let mut p = gable.clone();
        let part = p.parts[0].clone();
        p.parts = vec![part.clone(); 200];
        assert!(p.check_limits().is_ok(), "200 buildings still pass");
        p.parts.push(part.clone());
        let err = p.check_limits().unwrap_err();
        assert!(err.contains("parts") && err.contains("200"), "{err}");

        let mut p = gable.clone();
        let e = p.parts[0].edges[0].clone();
        p.parts[0].edges = vec![e.clone(); 501];
        assert!(p.check_limits().unwrap_err().contains("walls"));

        let mut p = gable.clone();
        let c = Chimney {
            corners: Vec::new(),
            height: 0.0,
        };
        p.chimneys = vec![c; 501];
        assert!(p.check_limits().unwrap_err().contains("chimneys"));

        // ARCH-053: 36 000 breaks on one wall passed and took 15 s; 300 000
        // did not finish in 25 minutes.
        let mut p = gable.clone();
        let brk = |i: usize| PitchBreak {
            height: 10.0 + i as f64 * 0.01,
            pitch_deg: 30.0,
        };
        p.parts[0].edges[0].breaks = (0..MAX_WALL_BREAKS).map(brk).collect();
        assert!(
            p.check_limits().is_ok(),
            "a round dormer's breaks still pass"
        );
        p.parts[0].edges[0].breaks.push(brk(MAX_WALL_BREAKS));
        let err = p.check_limits().unwrap_err();
        assert!(err.contains("pitch breaks of one wall"), "{err}");

        let mut p = gable.clone();
        p.parts[0].edges[0].breaks = (0..MAX_WALL_BREAKS).map(brk).collect();
        p.parts = vec![p.parts[0].clone(); MAX_BREAKS / MAX_WALL_BREAKS + 1];
        let err = p.check_limits().unwrap_err();
        assert!(err.contains("pitch breaks in all walls"), "{err}");
    }

    #[test]
    fn guarded_turns_a_panic_into_an_error() {
        assert_eq!(guarded(|| 2), Ok(2));
        let err = guarded(|| -> u8 { panic!("boom") }).unwrap_err();
        assert!(err.contains("boom"), "{err}");
    }
}
