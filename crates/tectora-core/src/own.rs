//! Tectora's own roof core (`tectora-roof`, ADR-0013) on a project: turns
//! a building's walls into the kernel's walls and profiles
//! (`docs/spec/model.md`) and its roof back into a [`RoofGeometry`] with
//! DACAD's line codes (MODEL-010).
//!
//! Not the engine that ships yet: [`crate::calc::generate_project`] still
//! calculates by the port. This module is what the comparison with the port
//! and the tests of the model call, and it refuses by name everything the
//! model does not cover (MODEL-015) instead of guessing.

use tectora_roof::{
    Block, BlockKind, Building, Knot, LineKind as K, Profile, Roof, RoofError, V2, Wall,
};

use crate::geom::{Point2, signed_area};
use crate::model::{EdgeDef, Project, RoofPart};
use crate::result::{
    LineKind, Opening, OpeningKind, RoofFace, RoofGeometry, RoofLine, VergeSide, WindowCut,
};

/// Why the own core gives no roof for a building.
#[derive(Debug, Clone, PartialEq)]
pub enum OwnError {
    /// The model does not cover this input yet (MODEL-015).
    NotCovered(&'static str),
    /// The kernel refused the outline or stopped.
    Roof(RoofError),
}

impl std::fmt::Display for OwnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OwnError::NotCovered(what) => write!(f, "not covered by the own core: {what}"),
            OwnError::Roof(e) => write!(f, "own core: {e:?}"),
        }
    }
}

/// A pitch this close to 90° is a gable.
const GABLE_EPS: f64 = 1e-9;
/// Walls shorter than this have no length (the kernel's point tolerance).
const MARKER_EPS: f64 = 1e-7;

fn slope(pitch_deg: f64) -> Result<f64, OwnError> {
    if !pitch_deg.is_finite() || pitch_deg <= 0.0 {
        return Err(OwnError::NotCovered("a pitch that is not positive"));
    }
    if pitch_deg > 90.0 + GABLE_EPS {
        return Err(OwnError::NotCovered("a wall leaning outward"));
    }
    if (pitch_deg - 90.0).abs() <= GABLE_EPS {
        return Ok(0.0);
    }
    Ok(1.0 / pitch_deg.to_radians().tan())
}

/// A wall's profile above its eave line (MODEL-004 to MODEL-007).
fn profile(e: &EdgeDef) -> Result<Profile, OwnError> {
    if e.clad {
        return Err(OwnError::NotCovered("a clad gable"));
    }
    let mut knots = Vec::new();
    let first = slope(e.pitch_deg)?;
    if first > 0.0 {
        knots.push(Knot {
            z: e.eave_height,
            slope: first,
        });
    }
    if let Some(h) = &e.half_hip {
        if first > 0.0 {
            return Err(OwnError::NotCovered("a half-hip on an eave wall"));
        }
        knots.push(Knot {
            z: h.height,
            slope: slope(h.pitch_deg)?,
        });
    }
    for b in &e.breaks {
        knots.push(Knot {
            z: b.height,
            slope: slope(b.pitch_deg)?,
        });
    }
    Profile::new(knots).ok_or(OwnError::NotCovered("a profile that is not finite"))
}

/// One building as the kernel takes it: its walls, counter-clockwise, and
/// whether the part was drawn clockwise (wall `k` is then edge `n-1-k`).
fn kernel_walls(part: &RoofPart) -> Result<(Vec<Wall>, bool), OwnError> {
    let n = part.edges.len();
    if n < 3 {
        return Err(OwnError::Roof(RoofError::Input("fewer than three walls")));
    }
    let outline: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
    // A wall without length is a marker of the port's input and means
    // nothing in the model.
    if (0..n).any(|i| {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        (a.x - b.x).hypot(a.y - b.y) <= MARKER_EPS
    }) {
        return Err(OwnError::NotCovered("a wall without length"));
    }
    // Below its eave an eave wall stands on the wall line and its overhang
    // juts out above a lower roof beside it (MODEL-017).
    let is_eave = |e: &EdgeDef| e.pitch_deg < 90.0 - GABLE_EPS;
    // The kernel takes the building to the left of its walls; a part drawn
    // clockwise is handed over turned round.
    let reversed = signed_area(&outline) < 0.0;
    let mut walls = Vec::with_capacity(n);
    for k in 0..n {
        let i = if reversed { n - 1 - k } else { k };
        let e = &part.edges[i];
        let (from, to) = (e.start, part.edges[(i + 1) % n].start);
        let (a, b) = if reversed { (to, from) } else { (from, to) };
        walls.push(Wall {
            a: V2::new(a.x, a.y),
            b: V2::new(b.x, b.y),
            overhang: e.overhang,
            profile: profile(e)?,
            // Priority: where this plane and a parallel one come to lie
            // in one line, this one ends (MODEL-008).
            yields: e.priority != 0,
            eave_wall: is_eave(e),
        });
    }
    Ok((walls, reversed))
}

fn kernel_roof(walls: &[Wall]) -> Result<Roof, OwnError> {
    tectora_roof::roof(walls).map_err(|e| match e {
        RoofError::NotCovered(what) => OwnError::NotCovered(what),
        e => OwnError::Roof(e),
    })
}

/// A kernel line as a result line with DACAD's code (MODEL-010). Left and
/// right are seen from outside the eave and do not depend on the way round
/// the part was drawn.
fn line_out(l: &tectora_roof::Line) -> RoofLine {
    let (kind, side) = match l.kind {
        K::Eave => (LineKind::Eave, None),
        K::Ridge => (LineKind::Ridge, None),
        K::Hip => (LineKind::Hip, None),
        K::Valley => (LineKind::Valley, None),
        K::WallValley => (LineKind::AbutmentSide, None),
        K::Break => (LineKind::Knick, None),
        K::ShedTop => (LineKind::Pult, None),
        K::Gutter => (LineKind::Gorge, None),
        K::WallFront => (LineKind::AbutmentFront, None),
        K::WallRear => (LineKind::AbutmentBack, None),
        K::VergeOblique => (LineKind::Verge, Some(VergeSide::Oblique)),
        K::VergeLeft => (LineKind::Verge, Some(VergeSide::Left)),
        K::VergeRight => (LineKind::Verge, Some(VergeSide::Right)),
    };
    RoofLine {
        side,
        ..RoofLine::new(kind, l.a, l.b)
    }
}

/// The roof of one building standing alone, without objects.
fn generate_part(part: &RoofPart) -> Result<RoofGeometry, OwnError> {
    let n = part.edges.len();
    let (walls, reversed) = kernel_walls(part)?;
    let edge_of = |k: usize| if reversed { n - 1 - k } else { k };
    let roof = kernel_roof(&walls)?;
    let mut geo = RoofGeometry::default();
    for f in &roof.faces {
        let edge = edge_of(f.wall);
        geo.faces.push(RoofFace {
            edge,
            pitch_deg: (1.0 / f.slope).atan().to_degrees(),
            polygon: f.polygon.clone(),
            area: f.area,
            deducted: 0.0,
            material: part.edges[edge].material,
        });
    }
    for u in &roof.uprights {
        let is_gable = u
            .wall
            .is_some_and(|w| (part.edges[edge_of(w)].pitch_deg - 90.0).abs() <= GABLE_EPS);
        if is_gable {
            geo.gables.push(u.polygon.clone());
        }
    }
    geo.lines.extend(roof.lines.iter().map(line_out));
    Ok(geo)
}

/// The roofs of several buildings as one (MODEL-018): every face as the
/// convex pieces of it that stay, every line where no other building hides
/// it, and the lines where two buildings meet with the first of the two.
fn generate_joined(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    let parts = &project.parts;
    let mut walls = Vec::with_capacity(parts.len());
    let mut roofs = Vec::with_capacity(parts.len());
    for part in parts {
        let (w, reversed) = kernel_walls(part)?;
        roofs.push(kernel_roof(&w)?);
        walls.push((w, reversed));
    }
    let buildings: Vec<Building<'_>> = walls
        .iter()
        .zip(&roofs)
        .map(|((w, _), roof)| Building { walls: w, roof })
        .collect();
    // Chimneys and openings with a plan area (one without is a problem of
    // the object, never input for the roof), chimneys first.
    let outlines: Vec<(Vec<V2>, BlockKind)> = project
        .chimneys
        .iter()
        .map(|c| (c, BlockKind::Chimney))
        .chain(
            project
                .roof_openings
                .iter()
                .map(|c| (c, BlockKind::Opening)),
        )
        .filter(|(c, _)| c.has_area())
        .map(|(c, kind)| (c.corners.iter().map(|p| V2::new(p.x, p.y)).collect(), kind))
        .collect();
    let blocks: Vec<Block<'_>> = outlines
        .iter()
        .map(|(outline, kind)| Block {
            outline,
            kind: *kind,
        })
        .collect();
    let join = |count: usize| {
        tectora_roof::join_with(&buildings, &blocks[..count]).map_err(|e| match e {
            RoofError::NotCovered(what) => OwnError::NotCovered(what),
            e => OwnError::Roof(e),
        })
    };
    // The roof and its plan each building has with the first `count`
    // objects cut out.
    let sums = |j: &tectora_roof::Joined| -> Vec<(f64, f64)> {
        let mut all = vec![(0.0, 0.0); parts.len()];
        for p in &j.pieces {
            let plan: Vec<V2> = p.polygon.iter().map(|q| V2::new(q[0], q[1])).collect();
            all[p.part].0 += p.area;
            all[p.part].1 += tectora_roof::predicates::signed_area(&plan).abs();
        }
        all
    };
    let mut out = vec![RoofGeometry::default(); parts.len()];
    let mut joined = join(0)?;
    let mut before = sums(&joined);
    for (k, block) in blocks.iter().enumerate() {
        joined = join(k + 1)?;
        let after = sums(&joined);
        for (geo, (b, a)) in out.iter_mut().zip(before.iter().zip(&after)) {
            if b.0 - a.0 > 0.0 {
                geo.openings.push(Opening {
                    kind: match block.kind {
                        BlockKind::Chimney => OpeningKind::Chimney,
                        BlockKind::Opening => OpeningKind::Hole,
                    },
                    area: b.0 - a.0,
                    plan_area: b.1 - a.1,
                });
            }
        }
        before = after;
    }
    // The face of its building every piece becomes.
    let mut face_of = Vec::with_capacity(joined.pieces.len());
    for p in &joined.pieces {
        face_of.push(out[p.part].faces.len());
        let (part, f) = (&parts[p.part], &roofs[p.part].faces[p.face]);
        let n = part.edges.len();
        let edge = if walls[p.part].1 {
            n - 1 - f.wall
        } else {
            f.wall
        };
        out[p.part].faces.push(RoofFace {
            edge,
            pitch_deg: (1.0 / f.slope).atan().to_degrees(),
            polygon: p.polygon.clone(),
            area: p.area,
            deducted: 0.0,
            material: part.edges[edge].material,
        });
    }
    for l in &joined.lines {
        out[l.part].lines.push(line_out(&l.line));
    }
    // A roof window takes what of it lies on its face off that face.
    for w in &project.windows {
        let Some(cut) = joined.window(w.x, w.y, w.width, w.height) else {
            continue;
        };
        let geo = &mut out[cut.part];
        for &(piece, area) in &cut.pieces {
            let face = &mut geo.faces[face_of[piece]];
            face.area -= area;
            face.deducted += area;
        }
        let Some(&(first, _)) = cut.pieces.first() else {
            continue;
        };
        let cos = geo.faces[face_of[first]]
            .pitch_deg
            .to_radians()
            .cos()
            .max(0.0);
        geo.openings.push(Opening {
            kind: OpeningKind::Window,
            area: cut.area,
            plan_area: cut.area * cos,
        });
        geo.window_cuts.push(WindowCut {
            face: face_of[first],
            width: w.width,
            height: w.height,
        });
    }
    Ok(out)
}

/// What of `project` the own core does not cover, if anything
/// (MODEL-015).
pub fn covers(project: &Project) -> Result<(), OwnError> {
    let not = |what| Err(OwnError::NotCovered(what));
    if project.flat_roof {
        return not("a flat roof");
    }
    if project.parts.is_empty() {
        return not("no building");
    }
    if !project.dormers.is_empty() {
        return not("dormers");
    }
    if !project.towers.is_empty() {
        return not("towers");
    }
    Ok(())
}

/// The roof of a project the own core covers ([`covers`]).
pub fn generate_project(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    covers(project)?;
    if project.validate().is_err() {
        return Err(OwnError::NotCovered("a project that is not valid"));
    }
    let plain = project.chimneys.is_empty()
        && project.windows.is_empty()
        && project.roof_openings.is_empty();
    if project.parts.len() == 1 && plain {
        return project.parts.iter().map(generate_part).collect();
    }
    generate_joined(project)
}
