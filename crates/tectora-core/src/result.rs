//! The result of a roof calculation, shared by every way Tectora
//! calculates a roof (DACAD's core, the departures, the sweep): the
//! roof's faces and lines ([`RoofGeometry`]), the line kinds, why a
//! calculation gives no roof ([`CalcError`]) and the quantities.

use serde::Serialize;

use crate::geom::Point2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Eave,
    Verge,
    Ridge,
    Hip,
    Valley,
    /// Horizontal top edge of a plane against a wall (DACAD: Pult).
    Pult,
    /// Pitch break between two planes of one wall (DACAD: Knick).
    Knick,
    /// Horizontal valley where two roofs meet (DACAD: Schlucht).
    Gorge,
    /// Roof meeting the wall of another building (DACAD: Wandanschluss).
    /// Not generated yet: within one part DACAD reports verges instead.
    Abutment,
    /// Wall abutment on the downhill side, e.g. below a chimney (WV).
    AbutmentFront,
    /// Wall abutment on the uphill side (WH).
    AbutmentBack,
    /// Wall abutment along the slope (WS).
    AbutmentSide,
}

/// Which end of its roof plane a verge lies on, seen from outside the eave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VergeSide {
    Left,
    Right,
    /// Not square to the eave in plan (DACAD: OS).
    Oblique,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoofLine {
    pub kind: LineKind,
    pub a: [f64; 3],
    pub b: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<VergeSide>,
}

impl RoofLine {
    pub(crate) fn new(kind: LineKind, a: [f64; 3], b: [f64; 3]) -> Self {
        Self {
            kind,
            a,
            b,
            side: None,
        }
    }

    pub fn length(&self) -> f64 {
        dist3(self.a, self.b)
    }

    /// DACAD's line code, with verges split into OL (left), OR (right) and
    /// OS (oblique), seen from outside the plane's eave (cases C15–C17).
    pub fn dacad_code(&self) -> &'static str {
        match (self.kind, self.side) {
            (LineKind::Verge, Some(VergeSide::Left)) => "OL",
            (LineKind::Verge, Some(VergeSide::Right)) => "OR",
            (LineKind::Verge, Some(VergeSide::Oblique)) => "OS",
            (kind, _) => kind.dacad_code(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoofFace {
    /// Index of the footprint edge this plane belongs to.
    pub edge: usize,
    pub pitch_deg: f64,
    /// Outline in 3D, counter-clockwise seen from above.
    pub polygon: Vec<[f64; 3]>,
    /// True sloped area, m², less windows and chimneys.
    pub area: f64,
    /// Area deducted for windows and chimneys, m².
    #[serde(default)]
    pub deducted: f64,
    /// Roof material of the wall the face belongs to ([`crate::EdgeDef::material`]).
    pub material: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct RoofGeometry {
    pub faces: Vec<RoofFace>,
    pub lines: Vec<RoofLine>,
    /// Vertical gable walls above the eave line (for rendering).
    pub gables: Vec<Vec<[f64; 3]>>,
    /// Area of the clad gables above their eave (see [`EdgeDef::clad`](crate::model::EdgeDef::clad)),
    /// part of the roof area.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub clad_area: f64,
    /// The clad gables that make up `clad_area`, where the producer knows
    /// them (to explain the area; not serialized).
    #[serde(skip)]
    pub clad_faces: Vec<CladFace>,
    /// Part of `clad_area` per roof material, where the producer knows the
    /// walls; the rest is the first material's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clad_materials: Vec<(u8, f64)>,
    /// Area deducted per window, chimney and dormer (for norm rules).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
    /// Area cut out of this roof's faces where roofs are joined that is no
    /// window, chimney, hole or dormer (e.g. where another part covers
    /// it), m². Already in the faces' `deducted`; kept to explain them.
    #[serde(skip)]
    pub other_cuts: f64,
    /// Part of `other_cuts` cut out by another building of the job (its
    /// roof or walls over this roof), m²: what the join deducts as hidden
    /// under a neighbour.
    #[serde(skip)]
    pub building_cuts: f64,
    /// The plans of the cut-outs the join made in this roof's faces that
    /// are no other building's (chimneys, openings, dormers), as it drew
    /// them: a hidden piece it booked as part of such a cut-out is out of
    /// the area already.
    #[serde(skip)]
    pub cut_plans: Vec<Vec<crate::geom::Point2>>,
    /// Line lengths removed by chimneys and dormers, by DACAD code.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut_lines: Vec<(String, f64)>,
    /// Negative lines DACAD adds where a chimney hole edge lies on a roof
    /// line, by DACAD code; the line itself stays whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub minus_lines: Vec<(String, f64)>,
    /// Where each `minus_lines` entry lies (the hole edge on the line),
    /// where known, in step with `minus_lines` ([`RoofGeometry::align_minus`]).
    /// `coplanar::join` drops only the deductions of the lines it removes.
    #[serde(skip)]
    pub minus_at: Vec<Option<([f64; 3], [f64; 3])>>,
    /// Plan outlines of the dormers cut into this roof.
    #[serde(skip)]
    pub footprints: Vec<Vec<Point2>>,
    /// The roof windows deducted from this roof's faces, in project order
    /// (for the list export, which names each one after its face).
    #[serde(skip)]
    pub window_cuts: Vec<WindowCut>,
    /// Set when DACAD's calculation ends with an error for this project:
    /// DACAD then gives no roof, and neither does the geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CalcError>,
    /// What looks wrong with the calculated roof ([`crate::check`]): the
    /// roof is still DACAD's result, but its quantities need a look.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<crate::check::RoofWarning>,
    /// The other parts (indices into `project.parts`) this roof is joined
    /// with in DACAD's Modellverschnitt: a face of one of the two is cut by
    /// a face of the other. Empty for a roof on its own and where the
    /// calculation did not join roofs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joined_with: Vec<usize>,
    /// The ridge of this building's roof without its half-hips and pitch
    /// breaks that lie at or above it, m: measured only for a roof with
    /// one of them that looks distorted (`outside_outline`,
    /// `overlapping_faces`, `area_mismatch`, `not_calculated_by_core`), so
    /// the input notices compare such a level with the roof it was
    /// meant for, not with the top of the distorted one (audit 2026-12-13
    /// HUNT-002, plan addendum 2 A4). The roof itself stays as calculated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain_ridge: Option<f64>,
}

impl RoofGeometry {
    /// Pads [`RoofGeometry::minus_at`] to one entry per `minus_lines`
    /// entry: entries pushed without a place get none.
    pub(crate) fn align_minus(&mut self) {
        self.minus_at.resize(self.minus_lines.len(), None);
    }

    /// Takes `other`'s line deductions with their places.
    pub(crate) fn append_minus(&mut self, other: &mut RoofGeometry) {
        self.align_minus();
        other.align_minus();
        self.minus_lines.append(&mut other.minus_lines);
        self.minus_at.append(&mut other.minus_at);
    }
}

/// A clad gable counted as roof area ([`EdgeDef::clad`](crate::model::EdgeDef::clad)).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CladFace {
    /// Index of the footprint edge (wall) it belongs to.
    pub edge: usize,
    pub material: u8,
    /// Its vertical pieces in 3D.
    pub pieces: Vec<Vec<[f64; 3]>>,
    /// Area counted, m² (less anything cut out of it).
    pub area: f64,
}

/// An error DACAD's roof calculation ends with, as DACAD reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalcError {
    /// What went wrong, for a translated explanation in the app.
    pub kind: CalcErrorKind,
    /// The error code DACAD shows (`E00002` for every cut error and for a
    /// roof without solution), if it shows one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The id of the message in DACAD's string table, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<u32>,
    /// DACAD's message (German, as DACAD shows it).
    pub message: String,
    /// With two or more buildings: the buildings (part indices, from 0)
    /// whose roof ends with an error on its own as well. DACAD's core
    /// calculates all roofs of a job in one run, so one roof's error stops
    /// them all; this tells the user which building to fix. Empty when
    /// every building calculates alone (the error comes from the join) or
    /// the job has one building.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<usize>,
    /// Tectora's hint where to look, not part of DACAD's message: the
    /// outer and the inner wall (edge indices of the part) whose roof
    /// planes are parallel and lie in one plane, or the outer one below
    /// the inner one, so they never meet
    /// ([`crate::check::coplanar_error_walls`]). Empty when the part has
    /// no such walls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<usize>,
    /// Tectora's hint, not part of DACAD's message: the towers (indices
    /// into `project.towers`) whose shaft, cut out of the roof like a
    /// chimney, causes the error (a shaft that is not convex where the
    /// core reads it), so the user is not sent to look for a chimney
    /// (audit ERR-005). Empty when no shaft is to blame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub towers: Vec<usize>,
}

/// The groups of DACAD calculation errors the app explains to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CalcErrorKind {
    /// "Nicht geschlossene Fläche(n) vorhanden": roof faces do not close.
    OpenFaces,
    /// "Keine Lösung gefunden": no roof fits the walls and pitches.
    NoSolution,
    /// A chimney or roof opening is not convex.
    NonConvexOpening,
    /// Any other cut error of the roof planes (no intersection point/line).
    Cut,
    /// An error of the geometry (interval, area) DACAD stops with.
    Geometry,
    /// DACAD's calculation would not finish.
    NoEnd,
}

impl std::fmt::Display for CalcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.code {
            Some(c) => write!(f, "{c}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Window,
    Chimney,
    Dormer,
    /// A hole in the roof (DACAD: Öffnung).
    Hole,
}

/// Roof area one opening took away, m².
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Opening {
    pub kind: OpeningKind,
    pub area: f64,
    /// The plan projection of `area`, m² (the roof check adds the windows,
    /// chimneys and holes back to the roof's plan area, MATH-002).
    #[serde(skip)]
    pub plan_area: f64,
}

/// A roof window deducted from a face: `width × height` in the roof plane.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowCut {
    /// Index in [`RoofGeometry::faces`].
    pub face: usize,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct RoofQuantities {
    pub roof_area: f64,
    pub ridge_length: f64,
    pub hip_length: f64,
    pub hip_count: usize,
    pub valley_length: f64,
    pub valley_count: usize,
    pub eave_length: f64,
    pub verge_length: f64,
    pub pult_length: f64,
    pub knick_length: f64,
    #[serde(default)]
    pub gorge_length: f64,
    pub abutment_length: f64,
    pub ridge_height: f64,
    /// Roof area per material number, sorted by number (DACAD's result
    /// faces list each face's material).
    #[serde(default)]
    pub area_by_material: Vec<(u8, f64)>,
}

/// The material a face counts with: materials are numbered from 1, and a
/// wall with material 0 (a file or an AI client can send it) counts with
/// the first one, the default of every wall. Otherwise its faces are in
/// the roof area and in no material's (audit MATH-007).
pub fn counted_material(material: u8) -> u8 {
    material.max(1)
}

/// Adds `area` to `material`'s entry of a list sorted by material.
pub fn add_material_area(list: &mut Vec<(u8, f64)>, material: u8, area: f64) {
    let material = counted_material(material);
    match list.binary_search_by_key(&material, |e| e.0) {
        Ok(i) => list[i].1 += area,
        Err(i) => list.insert(i, (material, area)),
    }
}

impl RoofQuantities {
    /// Adds another part's quantities (the ridge height is the maximum).
    pub fn add(&mut self, q: &RoofQuantities) {
        self.roof_area += q.roof_area;
        self.ridge_length += q.ridge_length;
        self.hip_length += q.hip_length;
        self.hip_count += q.hip_count;
        self.valley_length += q.valley_length;
        self.valley_count += q.valley_count;
        self.eave_length += q.eave_length;
        self.verge_length += q.verge_length;
        self.pult_length += q.pult_length;
        self.knick_length += q.knick_length;
        self.gorge_length += q.gorge_length;
        self.abutment_length += q.abutment_length;
        self.ridge_height = self.ridge_height.max(q.ridge_height);
        for &(m, a) in &q.area_by_material {
            add_material_area(&mut self.area_by_material, m, a);
        }
    }
}

impl LineKind {
    /// DACAD's line code: T Traufe, F First, G Grat, K Kehle, O Ortgang,
    /// P Pult, c Knick, S Schlucht, W Wandanschluss. See [`RoofLine::dacad_code`] for
    /// the verge sides.
    pub fn dacad_code(self) -> &'static str {
        match self {
            LineKind::Eave => "T",
            LineKind::Ridge => "F",
            LineKind::Hip => "G",
            LineKind::Valley => "K",
            LineKind::Verge => "O",
            LineKind::Pult => "P",
            LineKind::Knick => "c",
            LineKind::Gorge => "S",
            LineKind::Abutment => "W",
            LineKind::AbutmentFront => "WV",
            LineKind::AbutmentBack => "WH",
            LineKind::AbutmentSide => "WS",
        }
    }
}

impl RoofGeometry {
    pub fn quantities(&self) -> RoofQuantities {
        let mut q = RoofQuantities {
            roof_area: self.faces.iter().map(|f| f.area).sum::<f64>() + self.clad_area,
            ..Default::default()
        };
        for f in &self.faces {
            add_material_area(&mut q.area_by_material, f.material, f.area);
        }
        let mut clad_rest = self.clad_area;
        for &(m, a) in &self.clad_materials {
            add_material_area(&mut q.area_by_material, m, a);
            clad_rest -= a;
        }
        if clad_rest.abs() > 1e-9 {
            add_material_area(
                &mut q.area_by_material,
                crate::model::DEFAULT_MATERIAL,
                clad_rest,
            );
        }
        for l in &self.lines {
            let len = l.length();
            match l.kind {
                LineKind::Eave => q.eave_length += len,
                LineKind::Verge => q.verge_length += len,
                LineKind::Pult => q.pult_length += len,
                LineKind::Knick => q.knick_length += len,
                LineKind::Gorge => q.gorge_length += len,
                LineKind::Abutment
                | LineKind::AbutmentFront
                | LineKind::AbutmentBack
                | LineKind::AbutmentSide => q.abutment_length += len,
                LineKind::Ridge => q.ridge_length += len,
                LineKind::Hip => {
                    q.hip_length += len;
                    q.hip_count += 1;
                }
                LineKind::Valley => {
                    q.valley_length += len;
                    q.valley_count += 1;
                }
            }
            q.ridge_height = q.ridge_height.max(l.a[2]).max(l.b[2]);
        }
        q
    }
}

pub(crate) fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}
