//! The core's result as Tectora's roofs: the Modellverschnitt's output
//! ([`to_geometries`]) or the core SOL's ([`sol_geometries`]) as one
//! [`RoofGeometry`] per part.

use std::collections::HashMap;

use crate::engine::rd2_write::{Rd2Map, records};
use crate::model::Project;
use crate::modell::{self, FaceKind};
use crate::result::{LineKind, Opening, OpeningKind, RoofFace, RoofGeometry, RoofLine, VergeSide};

/// The line kind of a DACAD line code; `None` for what is no roof line.
pub fn line_kind(code: i32) -> Option<(LineKind, Option<VergeSide>)> {
    Some(match code {
        1 => (LineKind::Eave, None),
        2 => (LineKind::Ridge, None),
        3 => (LineKind::Hip, None),
        4 => (LineKind::Valley, None),
        5 => (LineKind::Pult, None),
        6 => (LineKind::Verge, Some(VergeSide::Left)),
        7 => (LineKind::Verge, Some(VergeSide::Right)),
        8 => (LineKind::Verge, Some(VergeSide::Oblique)),
        9 => (LineKind::AbutmentFront, None),
        10 => (LineKind::AbutmentBack, None),
        11 => (LineKind::AbutmentSide, None),
        12 => (LineKind::Knick, None),
        15 => (LineKind::Gorge, None),
        _ => return None,
    })
}

/// The result of the Modellverschnitt as one geometry per part: its lines
/// (lines DACAD writes with a negative length are left out, as DACAD's
/// totals leave them out), the visible pieces of its sloped faces with
/// their areas (less the cut-outs inside them) and, for clad gables, the
/// area of their vertical faces.
///
/// With the core's own SOL and the RD2 (`core`), the pieces the join left
/// open and the roof edges it lost are repaired first
/// ([`super::join_repair`]); the buildings concerned say so.
pub fn to_geometries(
    project: &Project,
    map: &Rd2Map,
    out: &modell::Output,
    core: Option<(&crate::coresol::Rd2, &crate::coresol::CoreSol)>,
) -> Vec<RoofGeometry> {
    let p3 = |v: modell::V3| [v.x, v.y, v.z];
    let lines = out
        .lines
        .iter()
        .map(|l| SolResultLine {
            a: p3(l.p1),
            b: p3(l.p2),
            code: l.code,
            negative: l.sign < 0,
        })
        .collect();
    let mut faces = Vec::new();
    let mut k = 0;
    for f in &out.state.faces {
        let n = f.pieces.len() + f.cutters.len();
        let mine = &out.faces[k..k + n];
        k += n;
        let part = map.find(f.rec.model, f.rec.face);
        // The RD2 flag of the face's record: whether it carries roof
        // material. A dormer's faces carry it unless they are vertical.
        let dormer_edge = || {
            let d = map.dormers.iter().find(|d| d.model == f.rec.model)?;
            let i = d.walls.iter().position(|&w| w == f.rec.face)?;
            project.dormers.get(d.dormer)?.edges.get(i)
        };
        let edge = part
            .and_then(|(pi, ei)| project.parts[pi].edges.get(ei))
            .or_else(dormer_edge);
        let clad = match edge {
            Some(e) => records(e)
                .iter()
                .find(|r| r.1 == f.rec.sub)
                .map_or(e.clad, |r| r.2 == 1),
            None => (f.rec.angle - 90.0).abs() > 90.0 - crate::model::GABLE_PITCH_DEG,
        };
        let mut face = SolResultFace {
            model: f.rec.model,
            wall: f.rec.face,
            pitch_deg: f.rec.angle,
            clad,
            surfaces: Vec::new(),
            cuts: Vec::new(),
        };
        for o in mine.iter().filter(|o| o.kind == FaceKind::Surface) {
            face.surfaces.push((o.edges.clone(), o.area));
        }
        // The chimneys and openings cut out of this face, for the norms,
        // and whether another building cut it (its roof or walls).
        let own = part.map(|(pi, _)| pi);
        let mut src = f.cut_src.iter();
        for o in mine.iter().filter(|o| matches!(o.kind, FaceKind::Cut(_))) {
            let s = src.next();
            let opening = s.and_then(|s| match s.kind as u8 {
                b'T' => Some((OpeningKind::Chimney, s.sub as i64)),
                b'L' => Some((OpeningKind::Hole, s.sub as i64)),
                _ => None,
            });
            let cutter = s.and_then(|s| map.parts.iter().position(|p| p.model == s.model));
            let by_building = opening.is_none() && cutter.is_some() && cutter != own;
            face.cuts.push(SolCut {
                area: o.area,
                opening,
                by_building,
                edges: o.edges.clone(),
            });
        }
        faces.push(face);
    }
    let mut res = SolResult {
        lines,
        faces,
        negative_lines: NegativeLines::Drop,
        added: Vec::new(),
    };
    let repairs = super::join_repair::repair(project, map, core, &mut res);
    let mut geos = sol_geometries(project, map, &res);
    for (g, r) in geos.iter_mut().zip(&repairs) {
        g.warnings.extend(r.warning());
    }
    for (a, b) in joins(map, out) {
        for (x, y) in [(a, b), (b, a)] {
            if let Some(g) = geos.get_mut(x)
                && !g.joined_with.contains(&y)
            {
                g.joined_with.push(y);
            }
        }
    }
    for g in &mut geos {
        g.joined_with.sort_unstable();
    }
    geos
}

/// The pairs of parts the Modellverschnitt joined ([`modell::Output::joins`]);
/// dormers are models too, but no part.
fn joins(map: &Rd2Map, out: &modell::Output) -> Vec<(usize, usize)> {
    let part_of = |model: i32| map.parts.iter().position(|p| p.model == model);
    out.joins
        .iter()
        .filter_map(|&(a, b)| Some((part_of(a)?, part_of(b)?)))
        .filter(|(a, b)| a != b)
        .collect()
}

/// A roof line of a SOL (the core's or the Modellverschnitt's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolResultLine {
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// DACAD's line code.
    pub code: i32,
    /// DACAD writes the length negative.
    pub negative: bool,
}

/// A face of a SOL: its visible pieces and what was cut out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct SolResultFace {
    /// The RD2 model and wall the face belongs to.
    pub model: i32,
    pub wall: i32,
    pub pitch_deg: f64,
    /// The face carries roof material (its RD2 record's flag): every
    /// sloped face but a pitch break written with flag 0, and clad gables.
    pub clad: bool,
    /// Pieces as line references (0-based index, +1 or -1 for the
    /// direction) with their areas.
    pub surfaces: Vec<(Vec<(usize, i32)>, f64)>,
    /// Cut-outs.
    pub cuts: Vec<SolCut>,
}

/// A cut-out of a face of a SOL.
#[derive(Debug, Clone, PartialEq)]
pub struct SolCut {
    /// Its area, negative.
    pub area: f64,
    /// For a chimney, opening or dormer: its kind and a key telling them
    /// apart.
    pub opening: Option<(OpeningKind, i64)>,
    /// Cut by another building of the job (a face or wall of its roof):
    /// the join's deduction for a piece hidden under it.
    pub by_building: bool,
    /// Its outline as line references, where the join wrote one.
    pub edges: Vec<(usize, i32)>,
}

/// How DACAD's totals treat the lines it writes with a negative length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativeLines {
    /// Left out (the Modellverschnitt's SOL).
    Drop,
    /// Subtracted (the core SOL: a chimney edge on a roof line).
    Subtract,
}

/// The lines and faces of a SOL, ready to be turned into geometries.
#[derive(Debug, Clone, PartialEq)]
pub struct SolResult {
    pub lines: Vec<SolResultLine>,
    pub faces: Vec<SolResultFace>,
    pub negative_lines: NegativeLines,
    /// Lines the line audit added (round 2 D4), with their building: an
    /// abutment the join made no edge for, or (negative) the hidden part
    /// of a coded line, deducted from its code's total.
    pub added: Vec<(usize, SolResultLine)>,
}

/// One geometry per part from the lines and faces of a SOL: each line goes
/// to the part of the first face using it, each sloped face piece becomes
/// a face of its wall's part (a dormer's faces are its host part's, with
/// edge [`usize::MAX`]), clad vertical faces count as `clad_area`, other
/// vertical faces are gables. The cut-outs inside a face are deducted from
/// its first piece and recorded as openings for the norms.
pub fn sol_geometries(project: &Project, map: &Rd2Map, res: &SolResult) -> Vec<RoofGeometry> {
    let mut geos = vec![RoofGeometry::default(); project.parts.len()];
    let mut owner: HashMap<usize, usize> = HashMap::new();
    for f in &res.faces {
        if let Some((pi, _)) = map.find(f.model, f.wall) {
            for (edges, _) in &f.surfaces {
                for &(li, _) in edges {
                    owner.entry(li).or_insert(pi);
                }
            }
        }
    }
    for (i, l) in res.lines.iter().enumerate() {
        let Some((kind, side)) = line_kind(l.code) else {
            continue;
        };
        let pi = owner.get(&i).copied().unwrap_or(0);
        let Some(g) = geos.get_mut(pi) else {
            continue;
        };
        let line = RoofLine {
            kind,
            a: l.a,
            b: l.b,
            side,
        };
        match (l.negative, res.negative_lines) {
            (false, _) => g.lines.push(line),
            (true, NegativeLines::Drop) => {}
            (true, NegativeLines::Subtract) => g
                .minus_lines
                .push((line.dacad_code().to_string(), line.length())),
        }
    }
    for &(pi, l) in &res.added {
        let (Some((kind, side)), Some(g)) = (line_kind(l.code), geos.get_mut(pi)) else {
            continue;
        };
        let line = RoofLine {
            kind,
            a: l.a,
            b: l.b,
            side,
        };
        if l.negative {
            g.align_minus();
            g.minus_lines
                .push((line.dacad_code().to_string(), line.length()));
            g.minus_at.push(Some((l.a, l.b)));
        } else {
            g.lines.push(line);
        }
    }
    let mut holes: std::collections::BTreeMap<(usize, u8, i64), (OpeningKind, f64, f64)> =
        Default::default();
    for f in &res.faces {
        let Some((pi, ei)) = map.find(f.model, f.wall) else {
            continue;
        };
        let geo = &mut geos[pi];
        let polygon = |edges: &[(usize, i32)]| -> Vec<[f64; 3]> {
            edges
                .iter()
                .filter_map(|&(li, s)| res.lines.get(li).map(|l| if s > 0 { l.a } else { l.b }))
                .collect()
        };
        let cut: f64 = f.cuts.iter().map(|c| c.area).sum();
        // The face's material is its wall's (a dormer face: the dormer
        // wall's, else the dormer front's).
        let material = if ei == usize::MAX {
            map.dormer_wall(f.model, f.wall)
                .and_then(|(di, wi)| project.dormers.get(di)?.edges.get(wi))
                .map(|e| e.material)
                .or_else(|| {
                    let d = map.dormers.iter().find(|d| d.model == f.model)?;
                    let edges = &project.dormers.get(d.dormer)?.edges;
                    edges.get(edges.len() / 2).map(|e| e.material)
                })
                .unwrap_or(crate::model::DEFAULT_MATERIAL)
        } else {
            project.parts[pi]
                .edges
                .get(ei)
                .map_or(crate::model::DEFAULT_MATERIAL, |e| e.material)
        };
        let vertical = (f.pitch_deg - 90.0).abs() <= 90.0 - crate::model::GABLE_PITCH_DEG;
        // Faces without roof material (unclad gables, a pitch break past
        // the vertical written with flag 0) are walls: DACAD's area leaves
        // them out.
        if vertical || !f.clad {
            if vertical && f.clad {
                let area = f.surfaces.iter().map(|s| s.1).sum::<f64>() + cut;
                geo.clad_area += area;
                crate::result::add_material_area(&mut geo.clad_materials, material, area);
                geo.clad_faces.push(crate::result::CladFace {
                    edge: ei,
                    material,
                    pieces: f.surfaces.iter().map(|(edges, _)| polygon(edges)).collect(),
                    area,
                });
            }
            for (edges, _) in &f.surfaces {
                let p = polygon(edges);
                if p.len() >= 3 {
                    geo.gables.push(p);
                }
            }
            continue;
        }
        let first = geo.faces.len();
        for (edges, area) in &f.surfaces {
            geo.faces.push(RoofFace {
                edge: ei,
                pitch_deg: f.pitch_deg,
                polygon: polygon(edges),
                area: *area,
                deducted: 0.0,
                material,
            });
        }
        if let Some(face) = geo.faces.get_mut(first) {
            face.area += cut;
            face.deducted -= cut;
        }
        for c in f
            .cuts
            .iter()
            .filter(|c| !c.by_building && !c.edges.is_empty())
        {
            let ring = super::join_repair::walked(&c.edges, &res.lines);
            if ring.len() >= 3 {
                geo.cut_plans.push(
                    ring.iter()
                        .map(|p| crate::geom::Point2::new(p[0], p[1]))
                        .collect(),
                );
            }
        }
        for &SolCut {
            area,
            opening,
            by_building,
            ..
        } in &f.cuts
        {
            if opening.is_none() {
                // Cut areas are negative (see `face.deducted -= cut`).
                geo.other_cuts -= area;
            }
            if by_building {
                geo.building_cuts -= area;
            }
            if let Some((kind, key)) = opening {
                let tag = match kind {
                    OpeningKind::Chimney => 0,
                    OpeningKind::Hole => 1,
                    OpeningKind::Dormer => 2,
                    OpeningKind::Window => 3,
                };
                let e = holes.entry((pi, tag, key)).or_insert((kind, 0.0, 0.0));
                e.1 -= area;
                e.2 -= area * f.pitch_deg.to_radians().cos().max(0.0);
            }
        }
    }
    for ((pi, _, _), (kind, area, plan_area)) in holes {
        geos[pi].openings.push(Opening {
            kind,
            area,
            plan_area,
        });
    }
    geos
}
