//! Tectora's own roof core (`tectora-roof`, ADR-0013) on a project: turns
//! a building's walls into the kernel's walls and profiles
//! (`docs/spec/model.md`) and its roof back into a [`RoofGeometry`] with
//! DACAD's line codes (MODEL-010).
//!
//! Not the engine that ships yet: [`crate::calc::generate_project`] still
//! calculates by the port. This module is what the comparison with the port,
//! the tests of the model and [`crate::calc::Engine::Own`] call, and it
//! refuses by name everything the model does not cover (MODEL-015) instead
//! of guessing.

use tectora_roof::{
    Block, BlockKind, Building, Joiner, Knot, LineKind as K, Profile, Roof, RoofError, V2, Wall,
};

use crate::check::{RoofWarning, WarningKind};
use crate::geom::{Point2, signed_area};
use crate::model::{Dormer, EdgeDef, Project, RoofPart};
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
/// A wall that says its direction and is no longer than this is drawn as
/// a point: points are typed to the centimetre, so the mark and the corner
/// it belongs to can lie 7 mm apart (MODEL-021). The model's check of
/// walls on each other and the sweep fallback keep their 5 mm
/// (`model::MARKER_SNAP`) until a rule decides the shipping path.
const MARKER_LEN: f64 = 1e-2;
/// Two lines are parallel where the cross product of their directions is
/// no more than this against the lengths it comes from; a quadratic whose
/// leading coefficient is that small against the others is linear
/// (relative, MODEL-013).
const CROSS_EPS: f64 = 1e-12;
/// Float noise: two breaks along a line, or two points of a ring, this
/// close are one; a crossing this far past a side's end is on it; a face
/// with no more plan than this is upright (m, a fraction or m², MODEL-013).
const NOISE_EPS: f64 = 1e-12;
/// A crossing this fraction of a side past its end lies on it; a dormer's
/// run is followed to this fraction short of where it leaves its walls
/// (MODEL-013, MODEL-020).
const ALONG_EPS: f64 = 1e-9;
/// How slowly a dormer's line is taken to move at least, m per m of run:
/// it bounds only how far the run is followed (MODEL-020).
const RUN_FLOOR: f64 = 1e-3;
/// A side of what is kept of a dormer's roof lies on a side of the plan it
/// is kept in; a wall's corner is the corner a dormer's wall names; a
/// corner of a footprint is put back on a corner this near (m, MODEL-013).
const BORDER_EPS: f64 = 1e-6;
/// Along an upright under its building's roof: two points, stretches and
/// heights this close are one (m, MODEL-013).
const UPRIGHT_EPS: f64 = 1e-6;

fn slope(pitch_deg: f64) -> Result<f64, OwnError> {
    if !pitch_deg.is_finite() || pitch_deg <= 0.0 {
        return Err(OwnError::NotCovered("a pitch that is not positive"));
    }
    if pitch_deg >= 180.0 {
        return Err(OwnError::NotCovered("a pitch of half a turn or more"));
    }
    if (pitch_deg - 90.0).abs() <= GABLE_EPS {
        return Ok(0.0);
    }
    // Over 90° the wall leans outward and its line comes back out
    // (MODEL-023).
    Ok(1.0 / pitch_deg.to_radians().tan())
}

/// A wall's profile above its eave line (MODEL-004 to MODEL-007).
fn profile(e: &EdgeDef) -> Result<Profile, OwnError> {
    let mut knots = Vec::new();
    let first = slope(e.pitch_deg)?;
    // A gable may lean outward from its eave line; with a half-hip or a
    // pitch break above the lean it is refused (MODEL-023).
    if first < 0.0 && (e.half_hip.is_some() || !e.breaks.is_empty()) {
        return Err(OwnError::NotCovered(LEANS_PAST));
    }
    if first != 0.0 {
        knots.push(Knot {
            z: e.eave_height,
            slope: first,
        });
    }
    // A half-hip belongs to a gable; on an eave wall it means nothing
    // (MODEL-007).
    if let Some(h) = e.half_hip.as_ref().filter(|_| first == 0.0) {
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
    let profile =
        Profile::new(knots).ok_or(OwnError::NotCovered("a profile that is not finite"))?;
    // Above a plane a wall leans out no further than it has come in.
    if first >= 0.0 && !profile.stays_behind() {
        return Err(OwnError::NotCovered(LEANS_PAST));
    }
    Ok(profile)
}

/// Above a plane a wall may lean outward, never past its eave line
/// (MODEL-023).
const LEANS_PAST: &str = "a wall that leans out past its eave line";

/// Whether one of `edges` leans outward above a plane: there two planes
/// lie over each other. A gable that leans from its eave line has no
/// plane under it.
fn leans(edges: &[EdgeDef]) -> bool {
    let over = |p: f64| p > 90.0 + GABLE_EPS;
    edges.iter().any(|e| {
        e.half_hip.as_ref().is_some_and(|h| over(h.pitch_deg))
            || e.breaks.iter().any(|b| over(b.pitch_deg))
    })
}

/// One building as the kernel takes it: its walls, counter-clockwise, and
/// whether the part was drawn clockwise (wall `k` is then edge `n-1-k`).
fn kernel_walls(part: &RoofPart) -> Result<(Vec<Wall>, bool), OwnError> {
    let n = part.edges.len();
    if n < 3 {
        return Err(OwnError::Roof(RoofError::Input("fewer than three walls")));
    }
    // A wall that says which way it runs and is drawn shorter than walls
    // are drawn apart is a wall without length at its start: the wall
    // after it starts there (MODEL-021). Each is judged by its length as
    // drawn, and after several in a row the next wall starts where the
    // first of them does, wherever the outline begins.
    let drawn: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
    let mark = |i: usize| {
        let (a, b) = (drawn[i], drawn[(i + 1) % n]);
        part.edges[i].direction_rad.is_some() && (a.x - b.x).hypot(a.y - b.y) <= MARKER_LEN
    };
    let outline: Vec<Point2> = (0..n)
        .map(|i| {
            let mut j = i;
            for _ in 0..n {
                let before = (j + n - 1) % n;
                if !mark(before) {
                    break;
                }
                j = before;
            }
            drawn[j]
        })
        .collect();
    // A wall without length is a marker of the port's input and means
    // nothing in the model.
    if (0..n).any(|i| {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let len = (a.x - b.x).hypot(a.y - b.y);
        // One of exactly no length that says which way it runs is a plane
        // from a point (MODEL-021).
        len <= MARKER_EPS && (len > 0.0 || part.edges[i].direction_rad.is_none())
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
        let (from, to) = (outline[i], outline[(i + 1) % n]);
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
            // A wall without length runs the way it says (MODEL-021).
            direction: e.direction_rad.map(|d| {
                let turn = if reversed { -1.0 } else { 1.0 };
                V2::new(d.cos() * turn, d.sin() * turn)
            }),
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

/// The notice naming the walls of `part` that `roof` took without their
/// overhang (MODEL-017, MODEL-024): every wall of each group whose lead is
/// in [`Roof::without_overhang`], as an edge of the part (`reversed`: the
/// part was handed over turned round, wall `k` is edge `n-1-k`), if it was
/// given an overhang above 0. `value` is the largest of those overhangs.
/// None where no such wall is left.
fn left_out(part: &RoofPart, reversed: bool, roof: &Roof) -> Option<RoofWarning> {
    let n = part.edges.len();
    let mut edges: Vec<usize> = roof
        .without_overhang
        .iter()
        .flat_map(|&lead| std::iter::once(lead).chain(roof.walls_of(lead)))
        .filter(|&k| k < n)
        .map(|k| if reversed { n - 1 - k } else { k })
        .filter(|&e| part.edges[e].overhang > 0.0)
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let value = edges
        .iter()
        .map(|&e| part.edges[e].overhang)
        .fold(0.0, f64::max);
    (!edges.is_empty()).then(|| RoofWarning {
        edges,
        ..RoofWarning::new(WarningKind::OverhangLeftOut, value)
    })
}

/// Two faces of `roof` lie in one plane as drawn without lying in one
/// plane: parallel and apart by more than `SURFACE_EPS` and no more than
/// `DRAWN_EPS`, measured square to them (MODEL-017, MODEL-021).
fn planes_one_as_drawn(roof: &Roof) -> bool {
    use tectora_roof::predicates::{DRAWN_EPS, PARALLEL_EPS, SURFACE_EPS};
    let planes: Vec<[f64; 3]> = roof
        .faces
        .iter()
        .filter_map(|f| piece_plane(&f.polygon))
        .collect();
    planes.iter().enumerate().any(|(i, a)| {
        planes[i + 1..].iter().any(|b| {
            let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
            let apart = (a[2] - b[2]).abs();
            dx * dx + dy * dy <= PARALLEL_EPS * PARALLEL_EPS
                && apart > SURFACE_EPS
                && apart <= DRAWN_EPS * (1.0 + a[0] * a[0] + a[1] * a[1]).sqrt()
        })
    })
}

/// The wall a face of `lead`'s plane rises from (MODEL-025): walls in line
/// with one overhang and one profile are one plane to the kernel, which
/// reports its faces under the first of them; each face is the first's of
/// those that lie under its lowest edge (as the port reports a face), `lead`
/// where none does.
fn wall_under(roof: &Roof, walls: &[Wall], lead: usize, polygon: &[[f64; 3]]) -> usize {
    use tectora_roof::predicates::SURFACE_EPS;
    let Some(w) = walls.get(lead) else {
        return lead;
    };
    let (dx, dy) = (w.b.x - w.a.x, w.b.y - w.a.y);
    let len = dx.hypot(dy);
    if len.is_nan() || len <= 0.0 || polygon.is_empty() {
        return lead;
    }
    let at = |p: V2| ((p.x - w.a.x) * dx + (p.y - w.a.y) * dy) / len;
    let low = polygon.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min);
    let (mut s0, mut s1) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in polygon.iter().filter(|v| v[2] <= low + SURFACE_EPS) {
        let s = at(V2::new(v[0], v[1]));
        s0 = s0.min(s);
        s1 = s1.max(s);
    }
    std::iter::once(lead)
        .chain(roof.walls_of(lead))
        .find(|&k| {
            walls.get(k).is_some_and(|o| {
                let (p, q) = (at(o.a), at(o.b));
                s1.min(p.max(q)) - s0.max(p.min(q)) > SURFACE_EPS
            })
        })
        .unwrap_or(lead)
}

/// The roof of one building standing alone, without objects; `None`
/// where two of its planes are one plane as drawn, which only the join of
/// the building with itself settles (MODEL-017: what lies under an
/// overhang that close is not built).
fn generate_part(part: &RoofPart) -> Result<Option<RoofGeometry>, OwnError> {
    let n = part.edges.len();
    let (walls, reversed) = kernel_walls(part)?;
    let edge_of = |k: usize| if reversed { n - 1 - k } else { k };
    let roof = kernel_roof(&walls)?;
    if planes_one_as_drawn(&roof) {
        return Ok(None);
    }
    let mut geo = RoofGeometry::default();
    for f in &roof.faces {
        let edge = edge_of(wall_under(&roof, &walls, f.wall, &f.polygon));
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
    let faces: Vec<Vec<[f64; 3]>> = roof.faces.iter().map(|f| f.polygon.clone()).collect();
    clad_gables(part, &walls, reversed, &faces, &mut geo);
    geo.lines.extend(roof.lines.iter().map(line_out));
    geo.warnings.extend(left_out(part, reversed, &roof));
    Ok(Some(geo))
}

/// How far a roof edge may lie off a gable's eave line and still be over
/// it, m.
const CLAD_EPS: f64 = 1e-6;

/// Books the clad gables of one building (MODEL-022): what of each stands
/// over its stretch of the eave line, from its own eave height up to the
/// edge of the building's roof `faces` over that line.
fn clad_gables(
    part: &RoofPart,
    walls: &[Wall],
    reversed: bool,
    faces: &[Vec<[f64; 3]>],
    geo: &mut RoofGeometry,
) {
    let n = part.edges.len();
    let edge_of = |k: usize| if reversed { n - 1 - k } else { k };
    // Every wall with a length: the way it runs, into the building, where
    // its eave line lies and where it starts and ends along it.
    let frame = |w: &Wall| {
        let d = w.b - w.a;
        let len = d.len();
        (len > MARKER_EPS).then(|| {
            let u = d * (1.0 / len);
            let into = u.left();
            (u, into, into.dot(w.a) - w.overhang, u.dot(w.a), u.dot(w.b))
        })
    };
    for (k, w) in walls.iter().enumerate() {
        let Some(def) = part.edges.get(edge_of(k)) else {
            continue;
        };
        if !(def.clad && (def.pitch_deg - 90.0).abs() <= GABLE_EPS) {
            continue;
        }
        let Some((u, into, line, from, to)) = frame(w) else {
            continue;
        };
        // The edges of the roof over the eave line, as `(s, z)` pairs
        // along the wall.
        let mut edges: Vec<[(f64, f64); 2]> = Vec::new();
        for f in faces {
            for i in 0..f.len() {
                let (p, q) = (f[i], f[(i + 1) % f.len()]);
                let on = |c: [f64; 3]| (into.dot(V2::new(c[0], c[1])) - line).abs() <= CLAD_EPS;
                let (sp, sq) = (u.dot(V2::new(p[0], p[1])), u.dot(V2::new(q[0], q[1])));
                if on(p) && on(q) && (sp - sq).abs() > CLAD_EPS {
                    edges.push(if sp < sq {
                        [(sp, p[2]), (sq, q[2])]
                    } else {
                        [(sq, q[2]), (sp, p[2])]
                    });
                }
            }
        }
        // As far beyond the wall's ends as the roof goes on over the line
        // without a gap (under the overhangs of the walls round the
        // corners), but not over another wall of this line.
        let (mut lo, mut hi) = (from, to);
        loop {
            let (l, h) = edges.iter().fold((lo, hi), |(l, h), e| {
                if e[0].0 <= h + CLAD_EPS && e[1].0 >= l - CLAD_EPS {
                    (l.min(e[0].0), h.max(e[1].0))
                } else {
                    (l, h)
                }
            });
            if l >= lo && h <= hi {
                break;
            }
            (lo, hi) = (l, h);
        }
        for (j, other) in walls.iter().enumerate() {
            let Some((ou, _, oline, ofrom, oto)) = frame(other) else {
                continue;
            };
            if j == k
                || ou.dot(u) < 1.0 - tectora_roof::predicates::PARALLEL_EPS
                || (oline - line).abs() > CLAD_EPS
            {
                continue;
            }
            if oto <= from + CLAD_EPS {
                lo = lo.max(from);
            }
            if ofrom >= to - CLAD_EPS {
                hi = hi.min(to);
            }
        }
        // Stretch by stretch between the ends of the edges: the highest
        // edge over it, from the gable's eave height up.
        let mut cuts: Vec<f64> = edges
            .iter()
            .flat_map(|e| [e[0].0, e[1].0])
            .chain([lo, hi])
            .filter(|s| *s >= lo && *s <= hi)
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() <= CLAD_EPS);
        let z0 = def.eave_height;
        let at = |s: f64, z: f64| {
            let p = u * s + into * line;
            [p.x, p.y, z]
        };
        let (mut area, mut pieces) = (0.0, Vec::new());
        for pair in cuts.windows(2) {
            let (s, t) = (pair[0], pair[1]);
            let mid = (s + t) / 2.0;
            let height = |e: &[(f64, f64); 2], x: f64| {
                e[0].1 + (e[1].1 - e[0].1) * (x - e[0].0) / (e[1].0 - e[0].0)
            };
            let mut over: Vec<&[(f64, f64); 2]> = edges
                .iter()
                .filter(|e| e[0].0 <= mid && e[1].0 >= mid)
                .collect();
            over.sort_by(|a, b| height(b, mid).total_cmp(&height(a, mid)));
            let Some(top) = over.first() else { continue };
            // Where a lower plane ends on the wall too, the wall shows
            // from that plane up.
            let under = over
                .iter()
                .find(|e| height(e, mid) < height(top, mid) - CLAD_EPS);
            let foot = |x: f64| under.map_or(z0, |e| height(e, x).max(z0));
            // The stretch in the wall's own plane, `(along, up)`, cut off
            // at the eave height.
            let quad = [
                (s, foot(s)),
                (t, foot(t)),
                (t, height(top, t)),
                (s, height(top, s)),
            ];
            let mut shown: Vec<(f64, f64)> = Vec::with_capacity(6);
            for i in 0..4 {
                let (a, b) = (quad[i], quad[(i + 1) % 4]);
                if a.1 >= z0 {
                    shown.push(a);
                }
                if (a.1 > z0 && b.1 < z0) || (a.1 < z0 && b.1 > z0) {
                    shown.push((a.0 + (b.0 - a.0) * (z0 - a.1) / (b.1 - a.1), z0));
                }
            }
            let twice: f64 = (0..shown.len())
                .map(|i| {
                    let (a, b) = (shown[i], shown[(i + 1) % shown.len()]);
                    a.0 * b.1 - b.0 * a.1
                })
                .sum();
            let piece = twice / 2.0;
            if !(piece.is_finite() && piece > CLAD_EPS * CLAD_EPS) {
                continue;
            }
            area += piece;
            pieces.push(shown.iter().map(|&(x, z)| at(x, z)).collect());
        }
        if pieces.is_empty() {
            continue;
        }
        let edge = edge_of(k);
        geo.clad_area += area;
        crate::result::add_material_area(&mut geo.clad_materials, def.material, area);
        geo.clad_faces.push(crate::result::CladFace {
            edge,
            material: def.material,
            pieces,
            area,
        });
    }
}

/// A dormer's open chain of walls closed behind it by gables along
/// `back` (MODEL-020): its last wall runs back to the first point of
/// `back`, its first wall starts at the last, and a gable runs from each
/// point to the next. A wall without length in the chain only gives a
/// cheek its direction.
fn dormer_part(d: &Dormer, back: &[Point2]) -> Result<RoofPart, OwnError> {
    let n = d.edges.len();
    if n < 2 {
        return Err(OwnError::NotCovered("a dormer with fewer than two walls"));
    }
    let Some(&first_start) = back.last() else {
        return Err(OwnError::NotCovered("a dormer cheek without a direction"));
    };
    let end_of = |i: usize| d.edges.get(i + 1).map_or(d.end, |e| e.start);
    let mut edges: Vec<EdgeDef> = Vec::with_capacity(n + back.len());
    let mut first = d.edges[0].clone();
    first.start = first_start;
    edges.push(first);
    for i in 1..n - 1 {
        let (s, e) = (d.edges[i].start, end_of(i));
        if (s.x - e.x).hypot(s.y - e.y) > MARKER_EPS {
            edges.push(d.edges[i].clone());
        }
    }
    edges.push(d.edges[n - 1].clone());
    for &at in &back[..back.len() - 1] {
        let mut gable = d.edges[0].clone();
        gable.start = at;
        gable.pitch_deg = crate::model::GABLE_PITCH_DEG.ceil();
        gable.overhang = 0.0;
        gable.half_hip = None;
        gable.breaks = Vec::new();
        gable.priority = 0;
        gable.clad = false;
        edges.push(gable);
    }
    for e in &mut edges {
        e.direction_rad = None;
    }
    let part = RoofPart {
        height: None,
        name: "dormer".into(),
        edges,
    };
    if signed_area(&part.outline()) <= 0.0 {
        return Err(OwnError::NotCovered(
            "a dormer whose walls do not have its roof on their left",
        ));
    }
    Ok(part)
}

/// The lines a dormer's roof runs back along (MODEL-020). Line `s` starts
/// on the line through the feet of its cheeks, `f` (the first cheek, `s` =
/// 0) to `l` (the last, `s` = 1), and runs back in the direction between
/// the cheeks' own (each cheek's at its foot), so that the lines between
/// parallel cheeks are parallel and the lines between cheeks that are not
/// fan out between them. Beyond a cheek, over its overhang, the lines run
/// parallel to it, `-s` (or `s - 1`) m out from its foot. Line `s` passes
/// `at(s, t)` `t` along it.
struct Run {
    f: V2,
    l: V2,
    /// Back along the first and the last cheek, unit.
    d0: V2,
    d1: V2,
    /// Out from the first and from the last cheek, unit.
    out0: V2,
    out1: V2,
}

impl Run {
    fn dir(&self, s: f64) -> V2 {
        if s <= 0.0 {
            self.d0
        } else if s >= 1.0 {
            self.d1
        } else {
            self.d0 + (self.d1 - self.d0) * s
        }
    }

    fn foot(&self, s: f64) -> V2 {
        if s < 0.0 {
            self.f - self.out0 * s
        } else if s > 1.0 {
            self.l + self.out1 * (s - 1.0)
        } else {
            self.f + (self.l - self.f) * s
        }
    }

    fn at(&self, s: f64, t: f64) -> V2 {
        self.foot(s) + self.dir(s) * t
    }

    /// The lines through `p`, by their `s`, into `out`.
    fn through(&self, p: V2, out: &mut Vec<f64>) {
        let s = -(p - self.f).dot(self.out0);
        if s < 0.0 {
            out.push(s);
        }
        let s = 1.0 + (p - self.l).dot(self.out1);
        if s > 1.0 {
            out.push(s);
        }
        // Between the cheeks `p - f = s a + t (d0 + s e)`; crossed with the
        // line's direction: `(a x e) s² + (a x d0 - w x e) s - w x d0 = 0`.
        let (a, e, w) = (self.l - self.f, self.d1 - self.d0, p - self.f);
        let (qa, qb, qc) = (a.cross(e), a.cross(self.d0) - w.cross(e), -w.cross(self.d0));
        let roots = if qa.abs() <= CROSS_EPS * (qb.abs() + qc.abs()) {
            if qb == 0.0 {
                [f64::NAN, f64::NAN]
            } else {
                [-qc / qb, f64::NAN]
            }
        } else {
            let disc = qb * qb - 4.0 * qa * qc;
            if disc < 0.0 {
                [f64::NAN, f64::NAN]
            } else {
                let q = -0.5 * (qb + qb.signum() * disc.sqrt());
                [q / qa, if q == 0.0 { f64::NAN } else { qc / q }]
            }
        };
        out.extend(roots.into_iter().filter(|s| (0.0..=1.0).contains(s)));
    }
}

/// Where a dormer's roof may lie, and the walls it is calculated in
/// (MODEL-020).
struct Reach {
    /// The gable that closes the dormer's walls behind everything it may
    /// keep, from the last cheek to the first.
    back: Vec<Point2>,
    /// The plan the dormer's roof is kept in, each counter-clockwise.
    keep: Vec<Vec<V2>>,
    /// Where every line between the cheeks runs from the front over the
    /// building: the points where they leave it, from the last cheek to
    /// the first, which close the dormer's walls along the outline.
    along: Option<Vec<Point2>>,
    /// How wide the dormer's run is where its lines pass beside the
    /// building and it has no roof, measured along its front, m.
    beside: f64,
}

/// Where the roof of the dormer `d` may lie on the building whose eave
/// outline (and the courtyards its overhangs close) is `loops` (MODEL-020):
/// along every line of its [`Run`] up to the first point behind its front
/// where the line leaves the building's plan; a line whose foot lies
/// outside the plan from where it comes over the building, less the
/// overhang of the dormer's front. A line beside the building, never over
/// it, has no roof.
fn dormer_reach(d: &Dormer, loops: &[&[V2]]) -> Result<Reach, OwnError> {
    let n = d.edges.len();
    if n < 2 {
        return Err(OwnError::NotCovered("a dormer with fewer than two walls"));
    }
    let end_of = |i: usize| d.edges.get(i + 1).map_or(d.end, |e| e.start);
    let direction = |i: usize| -> Option<V2> {
        let (s, e) = (d.edges[i].start, end_of(i));
        let (dx, dy) = (e.x - s.x, e.y - s.y);
        let len = dx.hypot(dy);
        if len > MARKER_EPS {
            Some(V2::new(dx / len, dy / len))
        } else {
            let a = d.edges[i].direction_rad?;
            Some(V2::new(a.cos(), a.sin()))
        }
    };
    let (Some(first), Some(last)) = (direction(0), direction(n - 1)) else {
        return Err(OwnError::NotCovered("a dormer cheek without a direction"));
    };
    let (f, l) = (end_of(0), d.edges[n - 1].start);
    let run = Run {
        f: V2::new(f.x, f.y),
        l: V2::new(l.x, l.y),
        d0: -first,
        d1: last,
        out0: (-first).left(),
        out1: -last.left(),
    };
    // The lines cover the plan once where `(a + t e) x (d0 + s e)`, linear
    // in `s` and `t`, is positive: from the front at least to where the
    // cheeks would meet.
    let (a, e) = (run.l - run.f, run.d1 - run.d0);
    let (ja, jb, jc) = (a.cross(run.d0), a.cross(e), e.cross(run.d0));
    let (mut t_lo, mut t_hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for g in [ja, ja + jb] {
        if g.is_nan() || g <= MARKER_EPS * a.len() {
            return Err(OwnError::NotCovered(
                "a dormer whose walls do not have its roof on their left",
            ));
        }
        if jc > 0.0 {
            t_lo = t_lo.max(-g / jc);
        } else if jc < 0.0 {
            t_hi = t_hi.min(-g / jc);
        }
    }
    let (t_lo, t_hi) = (t_lo * (1.0 - ALONG_EPS), t_hi * (1.0 - ALONG_EPS));
    let sides: Vec<(V2, V2)> = loops
        .iter()
        .flat_map(|o| (0..o.len()).map(move |i| (o[i], o[(i + 1) % o.len()])))
        .collect();
    // Within the roof's plan: inside the outline and in no courtyard.
    let within = |p: V2| {
        crate::work::tick(sides.len());
        sides.iter().fold(false, |inside, &(a, b)| {
            if (a.y > p.y) != (b.y > p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x {
                !inside
            } else {
                inside
            }
        })
    };
    // How far along `dir` from `at` the line crosses the line of side
    // `i`, and where along that side.
    let crossing = |at: V2, dir: V2, i: usize| -> Option<(f64, f64)> {
        let (p, q) = sides[i];
        let side = q - p;
        let den = dir.cross(side);
        if den.abs() <= CROSS_EPS * side.len() * dir.len() {
            return None;
        }
        Some(((p - at).cross(side) / den, (p - at).cross(dir) / den))
    };
    // Along a line from its foot: the side it enters the plan by, if its
    // foot lies outside, and the side it leaves by.
    let walk = |at: V2, dir: V2| -> Option<(Option<usize>, usize)> {
        crate::work::tick(sides.len());
        let mut ts: Vec<(f64, usize)> = (0..sides.len())
            .filter_map(|i| {
                let (t, s) = crossing(at, dir, i)?;
                ((-NOISE_EPS..=1.0 + NOISE_EPS).contains(&s) && t > MARKER_EPS).then_some((t, i))
            })
            .collect();
        ts.sort_by(|a, b| a.0.total_cmp(&b.0));
        ts.dedup_by(|a, b| (a.0 - b.0).abs() <= MARKER_EPS);
        let first = ts.first().map_or(2.0, |c| c.0);
        let mut inside = within(at + dir * (first / 2.0));
        let from_front = inside;
        let mut entry = None;
        for (k, &(t, i)) in ts.iter().enumerate() {
            let next = ts.get(k + 1).map_or(t + 1.0, |c| c.0);
            let after = within(at + dir * ((t + next) / 2.0));
            if !inside && after && entry.is_none() {
                entry = Some(i);
            }
            if inside && !after {
                return Some(((!from_front).then_some(entry).flatten(), i));
            }
            inside = after;
        }
        None
    };
    // Where the line that runs over the building may change: the lines
    // through the corners of the plan and through the points where the
    // front's line crosses a side, the cheeks and the ends of the overhangs
    // (with a metre to spare).
    let s_lo = -(1.0 + d.edges[0].overhang.max(0.0));
    let s_hi = 2.0 + d.edges[n - 1].overhang.max(0.0);
    let mut breaks = vec![s_lo, 0.0, 1.0, s_hi];
    let mut more = Vec::new();
    for &(p, q) in &sides {
        crate::work::tick(4);
        run.through(p, &mut more);
        let side = q - p;
        for (o, w, s0, ds, up_to) in [
            (run.f, run.out0, 0.0, -1.0, f64::INFINITY),
            (run.f, a, 0.0, 1.0, 1.0),
            (run.l, run.out1, 1.0, 1.0, f64::INFINITY),
        ] {
            let den = w.cross(side);
            if den.abs() <= CROSS_EPS * w.len() * side.len() {
                continue;
            }
            let (u, v) = ((p - o).cross(side) / den, (p - o).cross(w) / den);
            if (0.0..=1.0).contains(&v) && (0.0..=up_to).contains(&u) {
                more.push(s0 + ds * u);
            }
        }
    }
    breaks.extend(
        more.into_iter()
            .filter(|s| s.is_finite() && *s > s_lo && *s < s_hi),
    );
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() <= NOISE_EPS);
    // Between two breaks each line leaves the plan by one side (and enters
    // it by one): how far along at each end of the stretch.
    type Ends = [f64; 2];
    // A stretch's ends, and over the building where its lines enter the
    // outline (none from the front) and leave it.
    type Stretch = (Ends, Option<(Option<Ends>, Ends)>);
    let mut stretches: Vec<Stretch> = Vec::new();
    for w in breaks.windows(2) {
        let m = (w[0] + w[1]) / 2.0;
        let along = |s: f64, i: usize| crossing(run.foot(s), run.dir(s), i).map(|c| c.0);
        let over = walk(run.foot(m), run.dir(m)).and_then(|(entry, exit)| {
            let t = [along(w[0], exit)?.min(t_hi), along(w[1], exit)?.min(t_hi)];
            let entry = match entry {
                Some(i) => Some([along(w[0], i)?, along(w[1], i)?]),
                None => None,
            };
            Some((entry, t))
        });
        stretches.push(([w[0], w[1]], over));
    }
    if !stretches
        .iter()
        .any(|(s, over)| over.is_some() && s[0] < 1.0 && s[1] > 0.0)
    {
        return Err(OwnError::NotCovered(
            "a dormer whose cheeks do not run over the eave outline of its building",
        ));
    }
    // Ahead of the front the roof reaches no farther than the dormer's
    // walls and overhangs.
    let inward = a.left().unit().unwrap_or(run.d0);
    let ahead = d
        .edges
        .iter()
        .map(|e| e.start)
        .chain([d.end])
        .map(|p| -(V2::new(p.x, p.y) - run.f).dot(inward))
        .fold(0.0, f64::max);
    let overhangs: f64 = d.edges.iter().map(|e| e.overhang.max(0.0)).sum();
    let slowest = [run.d0, run.d1, (run.d0 + run.d1) * 0.5]
        .iter()
        .map(|v| v.len())
        .fold(1.0, f64::min);
    let far = ((1.0 + ahead + overhangs) / slowest.max(RUN_FLOOR)).min(-t_lo);
    // A line whose foot lies outside the plan starts where it comes over
    // the building, less the overhang of the dormer's front.
    let front_overhang = d.edges[1..n - 1]
        .iter()
        .map(|e| e.overhang.max(0.0))
        .fold(0.0, f64::max);
    let mut keep = Vec::new();
    let (mut front, mut back) = (Vec::new(), Vec::new());
    let mut deepest = f64::NEG_INFINITY;
    let mut flush = |front: &mut Vec<V2>, back: &mut Vec<V2>| {
        if !front.is_empty() {
            let mut ring: Vec<V2> = front.drain(..).chain(back.drain(..).rev()).collect();
            ring.dedup_by(|p, q| (*p - *q).len() <= NOISE_EPS);
            if ring.len() > 1 && (ring[0] - ring[ring.len() - 1]).len() <= NOISE_EPS {
                ring.pop();
            }
            if ring.len() >= 3 {
                keep.push(ring);
            }
        }
    };
    // The start and the end of the last line of the stretch before.
    let mut before: Option<(f64, f64)> = None;
    for (s, over) in &stretches {
        match over {
            Some((entry, t)) => {
                deepest = deepest.max(t[0]).max(t[1]);
                let start = entry.map_or([-far, -far], |e| {
                    [e[0] - front_overhang, e[1] - front_overhang]
                });
                // Two stretches that share no stretch of the line between
                // them (where the line through a corner of the outline
                // leaves it at once on one side and runs on on the other)
                // are kept in two outlines.
                if before.is_some_and(|(s0, t0)| t0.min(t[0]) - s0.max(start[0]) <= KEEP_EPS) {
                    flush(&mut front, &mut back);
                }
                before = Some((start[1], t[1]));
                front.push(run.at(s[0], start[0]));
                front.push(run.at(s[1], start[1]));
                back.push(run.at(s[0], t[0]));
                back.push(run.at(s[1], t[1]));
            }
            None => {
                before = None;
                flush(&mut front, &mut back);
            }
        }
    }
    flush(&mut front, &mut back);
    // The walls run back to a metre behind the deepest line.
    let t_back = (deepest + 1.0).min(t_hi);
    if t_back.is_nan() || t_back <= 0.0 {
        return Err(OwnError::NotCovered(
            "a dormer whose cheeks do not run over the eave outline of its building",
        ));
    }
    let to_point = |p: V2| Point2::new(p.x, p.y);
    let between: Vec<&Stretch> = stretches
        .iter()
        .filter(|(s, _)| s[0] >= 0.0 && s[1] <= 1.0)
        .collect();
    let along = between
        .iter()
        .all(|(_, over)| over.is_some_and(|(entry, _)| entry.is_none()))
        .then(|| {
            let mut chain: Vec<Point2> = Vec::new();
            for (s, over) in between.iter().rev() {
                let t = over.map_or([0.0, 0.0], |o| o.1);
                for p in [run.at(s[1], t[1]), run.at(s[0], t[0])] {
                    let p = to_point(p);
                    if chain.last().is_none_or(|q| q.distance(p) > MARKER_EPS) {
                        chain.push(p);
                    }
                }
            }
            // Corners on a straight side are no corners.
            let mut k = 1;
            while k + 1 < chain.len() {
                let (a, b, c) = (chain[k - 1], chain[k], chain[k + 1]);
                let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                if cross.abs() <= MARKER_EPS * a.distance(c) {
                    chain.remove(k);
                } else {
                    k += 1;
                }
            }
            chain
        })
        .filter(|chain| chain.len() >= 2);
    let beside = stretches
        .iter()
        .filter(|(_, over)| over.is_none())
        .map(|(s, _)| (s[1].min(1.0) - s[0].max(0.0)).max(0.0))
        .sum::<f64>()
        * (run.l - run.f).len();
    Ok(Reach {
        back: vec![to_point(run.at(1.0, t_back)), to_point(run.at(0.0, t_back))],
        keep,
        along,
        beside,
    })
}

/// Whether `p` lies in one of the polygons `keep` or on its border.
fn in_keep(keep: &[Vec<V2>], p: V2) -> bool {
    keep.iter().any(|ring| {
        let n = ring.len();
        crate::work::tick(n);
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            if tectora_roof::predicates::segment_distance(p, a, b) <= KEEP_EPS {
                return true;
            }
            if (a.y > p.y) != (b.y > p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x {
                inside = !inside;
            }
        }
        inside
    })
}

/// A hair beside a point or a line of a dormer, where the face under it
/// is looked for: before and behind the point its host is looked for,
/// either side of its end lines for its own face and the roof under them,
/// m (MODEL-020, MODEL-013).
const SIDE_PROBE: f64 = 1e-4;

/// How near the border of the plan a dormer is kept in a point lies on
/// it, and how near a corner of what is cut lies to where it is computed
/// from, m.
const KEEP_EPS: f64 = 1e-9;

/// The stretches of the segment from `p` to `q` that lie in `keep`, as
/// parts of it from 0 to 1.
fn kept_stretches(keep: &[Vec<V2>], p: V2, q: V2) -> Vec<(f64, f64)> {
    let d = q - p;
    let mut cuts = vec![0.0, 1.0];
    for ring in keep {
        let n = ring.len();
        crate::work::tick(n);
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            // A corner of the ring on the segment is a cut whatever the
            // sides beside it give: through a corner the crossing lies a
            // rounding past the end of both sides, and the cut is lost
            // (MATH-001 of own-core-39: a cheek's line through the corner
            // where the cheek leaves the outline).
            if tectora_roof::predicates::segment_distance(a, p, q) <= KEEP_EPS {
                cuts.push((a - p).dot(d) / d.dot(d));
            }
            let e = b - a;
            let den = d.cross(e);
            if den.abs() <= CROSS_EPS * d.len() * e.len() {
                if tectora_roof::predicates::segment_distance(a, p, q) <= KEEP_EPS
                    || tectora_roof::predicates::segment_distance(b, p, q) <= KEEP_EPS
                {
                    let dd = d.dot(d);
                    cuts.extend([(a - p).dot(d) / dd, (b - p).dot(d) / dd]);
                }
                continue;
            }
            let (u, v) = ((a - p).cross(e) / den, (a - p).cross(d) / den);
            if (0.0..=1.0).contains(&v) {
                cuts.push(u);
            }
        }
    }
    cuts.retain(|u| (0.0..=1.0).contains(u));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() * d.len() <= KEEP_EPS);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in cuts.windows(2) {
        if in_keep(keep, p + d * ((w[0] + w[1]) / 2.0)) {
            match out.last_mut() {
                Some(last) if last.1 == w[0] => last.1 = w[1],
                _ => out.push((w[0], w[1])),
            }
        }
    }
    out
}

/// How far a corner of what geo cuts may lie from the corner it is put
/// back on, m; a piece of a face no wider than this is no piece.
const SNAP_EPS: f64 = 1e-6;

/// `ring` without corners nearer than `POINT_EPS` to the one before, nor
/// corners on a straight side or where it turns straight back,
/// counter-clockwise.
fn tidy_ring(ring: &mut Vec<V2>) {
    use tectora_roof::predicates::POINT_EPS;
    loop {
        crate::work::tick(ring.len());
        ring.dedup_by(|p, q| (*p - *q).len() <= POINT_EPS);
        while ring.len() > 1 && (ring[0] - ring[ring.len() - 1]).len() <= POINT_EPS {
            ring.pop();
        }
        let n = ring.len();
        if n < 3 {
            ring.clear();
            return;
        }
        let Some(i) = (0..n).find(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (u, v) = (b - a, c - b);
            u.cross(v).abs() <= POINT_EPS * (u.len() + v.len())
        }) else {
            break;
        };
        ring.remove(i);
    }
    if tectora_roof::predicates::signed_area(ring) < 0.0 {
        ring.reverse();
    }
}

/// Where the segments `a`-`b` and `c`-`d` cross, computed the same way
/// whichever way round either is given.
fn meet(a: V2, b: V2, c: V2, d: V2) -> Option<V2> {
    let order = |p: V2, q: V2| {
        if (p.x, p.y) <= (q.x, q.y) {
            (p, q)
        } else {
            (q, p)
        }
    };
    let ((a, b), (c, d)) = (order(a, b), order(c, d));
    let ((a, b), (c, d)) = if (a.x, a.y, b.x, b.y) <= (c.x, c.y, d.x, d.y) {
        ((a, b), (c, d))
    } else {
        ((c, d), (a, b))
    };
    let (u, v) = (b - a, d - c);
    let den = u.cross(v);
    if den.abs() <= CROSS_EPS * u.len() * v.len() {
        return None;
    }
    let s = (c - a).cross(v) / den;
    let t = (c - a).cross(u) / den;
    ((-ALONG_EPS..=1.0 + ALONG_EPS).contains(&s) && (-ALONG_EPS..=1.0 + ALONG_EPS).contains(&t))
        .then(|| a + u * s)
}

/// The name of a line where a face of plane gradient `g` ends on the
/// border from `a` to `b` of the plan it is kept in, the face on the
/// line's left: as a side of an opening is named (MODEL-019), an eave
/// where the plane rises from it level, a shed top where it falls to it
/// level, else a verge.
fn edge_kind(g: V2, a: [f64; 3], b: [f64; 3]) -> K {
    let u = V2::new(b[0] - a[0], b[1] - a[1]);
    let into = u.left();
    let level = tectora_roof::predicates::flat(b[2] - a[2], u.len());
    let up = g.unit();
    let u = u.unit().unwrap_or(V2::new(1.0, 0.0));
    if level && g.dot(into) > 0.0 {
        K::Eave
    } else if level {
        K::ShedTop
    } else if up.is_some_and(|up| u.cross(up).abs() > tectora_roof::predicates::PARALLEL_EPS) {
        K::VergeOblique
    } else if up.is_some_and(|up| into.dot(up.left()) < 0.0) {
        K::VergeLeft
    } else {
        K::VergeRight
    }
}

/// The roof of a dormer's closed walls `roof` as far as it lies in the
/// plan `keep` (MODEL-020): its faces, lines and upright faces there, and
/// where a face ends on the border of `keep` a line named by
/// [`edge_kind`] and, along each side of the border it ends on, an upright
/// face from its foot at `foot` (the gable `gable` of its walls) up to the
/// roof.
fn kept_in(roof: &Roof, keep: &[Vec<V2>], gable: usize, foot: f64) -> Result<Roof, OwnError> {
    let to_geo = |ring: &[V2]| {
        geo::Polygon::new(
            geo::LineString::from(ring.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()),
            vec![],
        )
    };
    let region = geo::MultiPolygon::new(keep.iter().map(|r| to_geo(r)).collect());
    let k_sides: Vec<(V2, V2)> = keep
        .iter()
        .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
        .collect();
    let mut out = Roof {
        faces: Vec::new(),
        uprights: Vec::new(),
        lines: Vec::new(),
        ..roof.clone()
    };
    // Per side of the border: the stretch of it faces end on, and how
    // high the roof is at its ends.
    let mut ends: Vec<Option<(f64, f64, f64)>> = vec![None; k_sides.len()];
    for face in &roof.faces {
        let plan: Vec<V2> = face.polygon.iter().map(|q| V2::new(q[0], q[1])).collect();
        let Some(plane) = piece_plane(&face.polygon) else {
            continue;
        };
        let m = plan.len();
        crate::work::tick(m * k_sides.len());
        let face_sides: Vec<(V2, V2)> = (0..m).map(|i| (plan[i], plan[(i + 1) % m])).collect();
        // Whole where it lies in `keep` and no side of the border crosses it.
        let crossed = face_sides
            .iter()
            .any(|&(p, q)| k_sides.iter().any(|&(a, b)| meet(p, q, a, b).is_some()));
        let rings: Vec<Vec<V2>> = if !crossed && plan.iter().all(|&p| in_keep(keep, p)) {
            vec![plan.clone()]
        } else {
            // Every corner of what is cut is a corner of the face or of the
            // border, or where their sides cross: put back on it exactly.
            let mut corners: Vec<V2> = plan.clone();
            corners.extend(keep.iter().flatten().copied());
            let mut crossings: Vec<V2> = Vec::new();
            for &(p, q) in &face_sides {
                for &(a, b) in &k_sides {
                    crossings.extend(meet(p, q, a, b));
                }
            }
            let nearest = |list: &[V2], p: V2| {
                list.iter()
                    .copied()
                    .min_by(|a, b| (*a - p).len().total_cmp(&(*b - p).len()))
                    .filter(|q| (*q - p).len() <= SNAP_EPS)
            };
            let cut = geo::BooleanOps::intersection(&to_geo(&plan), &region);
            let mut rings = Vec::new();
            for poly in &cut.0 {
                if !poly.interiors().is_empty() {
                    return Err(OwnError::NotCovered(
                        "a dormer roof with a hole in the plan it is kept in",
                    ));
                }
                let mut ring: Vec<V2> = poly
                    .exterior()
                    .coords()
                    .map(|c| {
                        let p = V2::new(c.x, c.y);
                        nearest(&corners, p)
                            .or_else(|| nearest(&crossings, p))
                            .unwrap_or(p)
                    })
                    .collect();
                tidy_ring(&mut ring);
                if ring.len() >= 3
                    && tectora_roof::predicates::signed_area(&ring) > SNAP_EPS * SNAP_EPS
                {
                    rings.push(ring);
                }
            }
            rings
        };
        let z = |p: V2| plane[0] * p.x + plane[1] * p.y + plane[2];
        let rise = (1.0 + plane[0] * plane[0] + plane[1] * plane[1]).sqrt();
        for ring in rings {
            let r = ring.len();
            for i in 0..r {
                let (p, q) = (ring[i], ring[(i + 1) % r]);
                let mid = (p + q) * 0.5;
                if (q - p).len() <= tectora_roof::predicates::POINT_EPS
                    || face_sides.iter().any(|&(a, b)| {
                        tectora_roof::predicates::segment_distance(mid, a, b)
                            <= tectora_roof::predicates::POINT_EPS
                    })
                {
                    continue;
                }
                let (a3, b3) = ([p.x, p.y, z(p)], [q.x, q.y, z(q)]);
                out.lines.push(tectora_roof::Line {
                    kind: edge_kind(V2::new(plane[0], plane[1]), a3, b3),
                    a: a3,
                    b: b3,
                    walls: [Some(face.wall), None],
                });
                // The side of the border it lies on: an upright face there.
                if let Some(k) = k_sides.iter().position(|&(a, b)| {
                    tectora_roof::predicates::segment_distance(mid, a, b) <= BORDER_EPS
                }) {
                    let (a, b) = k_sides[k];
                    let len = (b - a).len().max(f64::MIN_POSITIVE);
                    let along = |v: V2| (v - a).dot(b - a) / len;
                    let (s0, s1) = (along(p).min(along(q)), along(p).max(along(q)));
                    ends[k] = Some(match ends[k] {
                        None => (s0, s1, z(p).max(z(q))),
                        Some((lo, hi, top)) => (lo.min(s0), hi.max(s1), top.max(z(p)).max(z(q))),
                    });
                }
            }
            let area = tectora_roof::predicates::signed_area(&ring) * rise;
            out.faces.push(tectora_roof::Face {
                wall: face.wall,
                segment: face.segment,
                slope: face.slope,
                polygon: ring.iter().map(|&p| [p.x, p.y, z(p)]).collect(),
                area,
            });
        }
    }
    for l in &roof.lines {
        let (p, q) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
        let at = |u: f64| {
            [
                l.a[0] + (l.b[0] - l.a[0]) * u,
                l.a[1] + (l.b[1] - l.a[1]) * u,
                l.a[2] + (l.b[2] - l.a[2]) * u,
            ]
        };
        if (q - p).len() <= tectora_roof::predicates::POINT_EPS {
            // A line straight up: where its foot is.
            if in_keep(keep, p) {
                out.lines.push(l.clone());
            }
            continue;
        }
        for (u0, u1) in kept_stretches(keep, p, q) {
            out.lines.push(tectora_roof::Line {
                a: at(u0),
                b: at(u1),
                ..l.clone()
            });
        }
    }
    for u in &roof.uprights {
        // Its line: its two corners furthest apart in plan.
        let plan = |q: &[f64; 3]| V2::new(q[0], q[1]);
        let mut ends2 = None;
        let mut far = 0.0;
        for a in &u.polygon {
            for b in &u.polygon {
                let d = (plan(b) - plan(a)).len();
                if d > far {
                    far = d;
                    ends2 = Some((plan(a), plan(b)));
                }
            }
        }
        let Some((p, q)) = ends2 else { continue };
        let kept = kept_stretches(keep, p, q);
        if kept == [(0.0, 1.0)] {
            out.uprights.push(u.clone());
            continue;
        }
        let dq = q - p;
        let along = |v: &[f64; 3]| (plan(v) - p).dot(dq) / dq.dot(dq);
        for (u0, u1) in kept {
            // The polygon between the two upright lines at `u0` and `u1`.
            let mut poly: Vec<[f64; 3]> = u.polygon.clone();
            for (bound, keep_above) in [(u0, true), (u1, false)] {
                let inside = |v: &[f64; 3]| {
                    if keep_above {
                        along(v) >= bound
                    } else {
                        along(v) <= bound
                    }
                };
                let mut next = Vec::with_capacity(poly.len() + 2);
                for i in 0..poly.len() {
                    let (v, w) = (poly[i], poly[(i + 1) % poly.len()]);
                    if inside(&v) {
                        next.push(v);
                    }
                    if inside(&v) != inside(&w) {
                        let k = (bound - along(&v)) / (along(&w) - along(&v));
                        next.push([
                            v[0] + (w[0] - v[0]) * k,
                            v[1] + (w[1] - v[1]) * k,
                            v[2] + (w[2] - v[2]) * k,
                        ]);
                    }
                }
                poly = next;
            }
            if poly.len() >= 3 {
                out.uprights.push(tectora_roof::Upright {
                    wall: u.wall,
                    area: u.area * (u1 - u0),
                    polygon: poly,
                });
            }
        }
    }
    for (k, end) in ends.iter().enumerate() {
        let Some((s0, s1, top)) = *end else {
            continue;
        };
        if top <= foot || s1 - s0 <= tectora_roof::predicates::POINT_EPS {
            continue;
        }
        let (a, b) = k_sides[k];
        let u = (b - a) * (1.0 / (b - a).len());
        let (p, q) = (a + u * s0, a + u * s1);
        out.uprights.push(tectora_roof::Upright {
            wall: Some(gable),
            polygon: vec![
                [p.x, p.y, foot],
                [q.x, q.y, foot],
                [q.x, q.y, top],
                [p.x, p.y, top],
            ],
            area: (s1 - s0) * (top - foot),
        });
    }
    Ok(out)
}

/// The plane a dormer stands on and, on a host wall with more than one
/// plane, the stretch of plan that plane has: `lo <= n . p + c <= hi`.
struct Host {
    part: usize,
    plane: [f64; 3],
    stretch: Option<([f64; 3], f64, f64)>,
}

/// How far behind the middle of a dormer's front its host is looked for,
/// m (MODEL-020, MODEL-013).
const HOST_PROBE: f64 = 1e-3;

/// How far a wall's plane may leave its stretch of the profile, m.
const STRETCH_EPS: f64 = 1e-6;

/// What the dormer `d` stands on over the wall of `part` from `a` to `b`:
/// the plane of the stretch of that wall's profile all of the dormer's
/// walls stand over (MODEL-020). `None` where `part` has no such wall.
fn wall_plane(
    k: usize,
    part: &RoofPart,
    a: Point2,
    b: Point2,
    d: &Dormer,
) -> Option<Result<Host, OwnError>> {
    let n = part.edges.len();
    let near = |p: Point2, q: Point2| (p.x - q.x).hypot(p.y - q.y) <= BORDER_EPS;
    let i = (0..n).find(|&i| {
        let (s, e) = (part.edges[i].start, part.edges[(i + 1) % n].start);
        (near(s, a) && near(e, b)) || (near(s, b) && near(e, a))
    })?;
    let def = &part.edges[i];
    let (s, e) = (def.start, part.edges[(i + 1) % n].start);
    let len = (e.x - s.x).hypot(e.y - s.y);
    if len <= MARKER_EPS {
        return None;
    }
    let none = || {
        Some(Err(OwnError::NotCovered(
            "a dormer without one roof plane under it",
        )))
    };
    let Ok(profile) = profile(def) else {
        return none();
    };
    // Into the building: left of the wall on a counter-clockwise outline.
    let turn = signed_area(&part.outline()).signum();
    let (nx, ny) = (-(e.y - s.y) / len * turn, (e.x - s.x) / len * turn);
    // How far in from the wall's eave line a point lies: every plane of
    // the wall starts there, its overhang out from the wall (MODEL-002).
    let c = def.overhang - (nx * s.x + ny * s.y);
    let knots = profile.knots();
    // Each stretch: where it starts (in from the eave line and up) and
    // where it ends, and its run per rise.
    let mut stretches = Vec::with_capacity(knots.len());
    let mut at = 0.0;
    for (j, knot) in knots.iter().enumerate() {
        let end = knots
            .get(j + 1)
            .map_or(f64::INFINITY, |next| at + (next.z - knot.z) * knot.slope);
        if knot.slope > 0.0 {
            stretches.push((at, end, knot.z, knot.slope));
        }
        if end.is_finite() {
            at = end;
        }
    }
    let plane = |&(lo, _, z, slope): &(f64, f64, f64, f64)| {
        let t = 1.0 / slope;
        [nx * t, ny * t, z + t * (c - lo)]
    };
    let host = match stretches.as_slice() {
        [] => return none(),
        // One plane: it counts beyond its face.
        [only] => Host {
            part: k,
            plane: plane(only),
            stretch: None,
        },
        many => {
            let ins: Vec<f64> = d
                .edges
                .iter()
                .map(|e| e.start)
                .chain([d.end])
                .map(|p| nx * p.x + ny * p.y + c)
                .collect();
            let Some(on) = many.iter().find(|&&(lo, hi, ..)| {
                ins.iter()
                    .all(|&v| v >= lo - STRETCH_EPS && v <= hi + STRETCH_EPS)
            }) else {
                return Some(Err(OwnError::NotCovered(
                    "a dormer over a pitch break of its host wall",
                )));
            };
            Host {
                part: k,
                plane: plane(on),
                stretch: Some(([nx, ny, c], on.0, on.1)),
            }
        }
    };
    Some(Ok(host))
}

/// The plane through a piece of roof, as `[gx, gy, c]`.
fn piece_plane(polygon: &[[f64; 3]]) -> Option<[f64; 3]> {
    let n = polygon.len();
    let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        nx += (a[1] - b[1]) * (a[2] + b[2]);
        ny += (a[2] - b[2]) * (a[0] + b[0]);
        nz += (a[0] - b[0]) * (a[1] + b[1]);
    }
    if nz.abs() <= NOISE_EPS {
        return None;
    }
    let (gx, gy) = (-nx / nz, -ny / nz);
    let c = polygon
        .iter()
        .map(|p| p[2] - gx * p[0] - gy * p[1])
        .sum::<f64>()
        / n as f64;
    (gx.is_finite() && gy.is_finite() && c.is_finite()).then_some([gx, gy, c])
}

fn inside_plan(polygon: &[[f64; 3]], p: Point2) -> bool {
    let n = polygon.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p.y) != (b[1] > p.y) && a[0] + (p.y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) > p.x
        {
            inside = !inside;
        }
    }
    inside
}

/// The roofs of several buildings as one (MODEL-018), with their dormers
/// and objects: every face once with the outline it has without the
/// objects and their share deducted on it (MODEL-025), every line where no
/// other building hides it, and the lines where two buildings meet with
/// the first of the two.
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
    // Every dormer: its closed walls, its roof alone, the building it
    // stands on and the plane of the roof under it.
    // The buildings joined without dormers and blocks: the roof the
    // dormers find their host on and the first of the joins below, joined
    // once.
    let mut joiner = Joiner::new(&buildings);
    let zero = joiner.join(&[], &[]);
    let bare = if project.dormers.is_empty() {
        None
    } else {
        Some(zero.clone().map_err(OwnError::Roof)?)
    };
    let mut dormer_walls = Vec::with_capacity(project.dormers.len());
    // Every dormer's closed walls as a part, and whether it was turned.
    let mut dormer_parts = Vec::with_capacity(project.dormers.len());
    let mut dormer_roofs = Vec::with_capacity(project.dormers.len());
    let mut dormer_hosts: Vec<Host> = Vec::with_capacity(project.dormers.len());
    // How wide each dormer stands beside its building, without roof there.
    let mut dormer_beside: Vec<f64> = Vec::with_capacity(project.dormers.len());
    for d in &project.dormers {
        let host = match d.host_wall {
            Some([a, b]) => parts
                .iter()
                .enumerate()
                .find_map(|(k, p)| wall_plane(k, p, a, b, d))
                .transpose()?,
            None => {
                // The roof just behind the middle of the dormer's first
                // wall with a length.
                let seed = (0..d.edges.len()).find_map(|i| {
                    let (s, e) = (
                        d.edges[i].start,
                        d.edges.get(i + 1).map_or(d.end, |e| e.start),
                    );
                    let len = (e.x - s.x).hypot(e.y - s.y);
                    (len > MARKER_EPS).then(|| {
                        Point2::new(
                            (s.x + e.x) / 2.0 - (e.y - s.y) / len * HOST_PROBE,
                            (s.y + e.y) / 2.0 + (e.x - s.x) / len * HOST_PROBE,
                        )
                    })
                });
                // Of the faces there (on their border too: a seed on the
                // eave outline or on a ridge is decided by geometry, not by
                // rounding) the one seen from above, the highest; between
                // two as high (the seed on a ridge, hip or valley) the one
                // under the front, a hair before the seed, else the one a
                // hair behind it.
                let into = (0..d.edges.len())
                    .find_map(|i| {
                        let (s, e) = (
                            d.edges[i].start,
                            d.edges.get(i + 1).map_or(d.end, |e| e.start),
                        );
                        ((e.x - s.x).hypot(e.y - s.y) > MARKER_EPS)
                            .then(|| V2::new(-(e.y - s.y), e.x - s.x).unit())
                    })
                    .flatten()
                    .unwrap_or(V2::new(0.0, 0.0));
                seed.and_then(|seed| {
                    let at = V2::new(seed.x, seed.y);
                    let near = |q: V2| Point2::new(q.x, q.y);
                    let (before, behind) =
                        (near(at - into * SIDE_PROBE), near(at + into * SIDE_PROBE));
                    let mut best: Option<(f64, u8, Host)> = None;
                    for p in bare.iter().flat_map(|j| j.pieces.iter()) {
                        let n = p.polygon.len();
                        crate::work::tick(n);
                        let on = inside_plan(&p.polygon, seed)
                            || (0..n).any(|i| {
                                let (a, b) = (p.polygon[i], p.polygon[(i + 1) % n]);
                                tectora_roof::predicates::segment_distance(
                                    at,
                                    V2::new(a[0], a[1]),
                                    V2::new(b[0], b[1]),
                                ) <= KEEP_EPS
                            });
                        let Some(plane) = on.then(|| piece_plane(&p.polygon)).flatten() else {
                            continue;
                        };
                        let z = plane[0] * at.x + plane[1] * at.y + plane[2];
                        let rank = if inside_plan(&p.polygon, before) {
                            2
                        } else if inside_plan(&p.polygon, behind) {
                            1
                        } else {
                            0
                        };
                        if best.as_ref().is_none_or(|(bz, br, _)| {
                            z > bz + KEEP_EPS || (z >= bz - KEEP_EPS && rank > *br)
                        }) {
                            best = Some((
                                z,
                                rank,
                                Host {
                                    part: p.part,
                                    plane,
                                    stretch: None,
                                },
                            ));
                        }
                    }
                    best.map(|b| b.2)
                })
            }
        };
        let Some(host) = host else {
            return Err(OwnError::NotCovered(
                "a dormer without one roof plane under it",
            ));
        };
        // The dormer's roof ends at the first of where it comes down to
        // its host plane and the eave outline of the building it stands
        // on (MODEL-020): its walls run back behind that outline, and of
        // its roof there stays what lies along its lines up to it; the
        // join keeps of that what lies above the host plane.
        let Some(loops) = roofs.get(host.part).map(|r| {
            std::iter::once(r.outline.as_slice())
                .chain(r.courtyards.iter().map(Vec::as_slice))
                .collect::<Vec<&[V2]>>()
        }) else {
            return Err(OwnError::NotCovered(
                "a dormer whose cheeks do not run over the eave outline of its building",
            ));
        };
        let reach = dormer_reach(d, &loops)?;
        dormer_beside.push(reach.beside);
        // Its roof from walls that run back behind all of that; the walls
        // the join takes its solid from closed along the outline where its
        // lines run over the building from the front, else with that gable.
        let behind = dormer_part(d, &reach.back)?;
        let whole = kernel_roof(&kernel_walls(&behind)?.0)?;
        let closed = reach.along.as_ref().and_then(|chain| {
            let part = dormer_part(d, chain).ok()?;
            let (w, reversed) = kernel_walls(&part).ok()?;
            Some((part, w, reversed))
        });
        let (part, w, reversed) = match closed {
            Some(closed) => closed,
            None => {
                let (w, reversed) = kernel_walls(&behind)?;
                (behind, w, reversed)
            }
        };
        // A gable that closes the walls: the last of the part's.
        let last = part.edges.len() - 1;
        let gable = if reversed { 0 } else { last };
        let roof = kept_in(&whole, &reach.keep, gable, d.edges[0].eave_height)?;
        dormer_roofs.push(roof);
        dormer_walls.push(w);
        dormer_parts.push((part, reversed));
        dormer_hosts.push(host);
    }
    let dormers: Vec<tectora_roof::Dormer<'_>> = dormer_walls
        .iter()
        .zip(&dormer_roofs)
        .zip(&dormer_hosts)
        .map(|((walls, roof), host)| tectora_roof::Dormer {
            walls,
            roof,
            host: host.plane,
        })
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
    // The roof with the first `count` dormers and, with all of them, the
    // chimneys and openings: the objects are booked one dormer at a time
    // and the chimneys and openings from the one join that has them all
    // (a join per chimney would cost a join for each of up to 500).
    fn join_of<'a>(
        joiner: &mut Joiner<'a>,
        zero: &Result<tectora_roof::Joined, RoofError>,
        dormers: &[tectora_roof::Dormer<'a>],
        blocks: &[Block<'_>],
    ) -> Result<tectora_roof::Joined, OwnError> {
        if dormers.is_empty() && blocks.is_empty() {
            zero.clone()
        } else {
            joiner.join(dormers, blocks)
        }
        .map_err(|e| match e {
            RoofError::NotCovered(what) => OwnError::NotCovered(what),
            e => OwnError::Roof(e),
        })
    }
    // The roof and its plan every face of a building has.
    type Shares = std::collections::BTreeMap<(usize, usize), (f64, f64)>;
    let sums = |j: &tectora_roof::Joined| -> Shares {
        let mut all = Shares::new();
        for p in j.pieces.iter().filter(|p| p.part < parts.len()) {
            let plan: Vec<V2> = p.polygon.iter().map(|q| V2::new(q[0], q[1])).collect();
            let s = all.entry((p.part, p.face)).or_default();
            s.0 += p.area;
            s.1 += tectora_roof::predicates::signed_area(&plan).abs();
        }
        all
    };
    let mut out = vec![RoofGeometry::default(); parts.len()];
    let book = |out: &mut Vec<RoofGeometry>, kind: OpeningKind, took: &Shares| {
        let mut per_part = vec![(0.0, 0.0); parts.len()];
        for (&(part, _), &(area, plan)) in took {
            if area > 0.0 {
                per_part[part].0 += area;
                per_part[part].1 += plan;
            }
        }
        for (geo, (area, plan_area)) in out.iter_mut().zip(per_part) {
            if area > 0.0 {
                geo.openings.push(Opening {
                    kind,
                    area,
                    plan_area,
                });
            }
        }
    };
    // The buildings joined without objects: the outlines of their faces
    // (which the objects do not cut, as with the port) and which of them
    // are joined.
    let bare = join_of(&mut joiner, &zero, &dormers[..0], &[])?;
    let mut footprints: Vec<Vec<Point2>> = Vec::new();
    let mut footprint_of: Vec<usize> = Vec::new();
    // What each dormer takes of the buildings' faces left by the dormers
    // before it: the dormers are cut in one after the other, each only
    // into the faces it meets.
    // Per dormer: what it took of each face, and the box of what cut them.
    let mut dormer_took: Vec<(Shares, Option<[f64; 4]>)> = Vec::new();
    let stepped = !dormers.is_empty() && {
        // Per face of the buildings: its share and its pieces before the
        // step.
        let mut before: Vec<Option<(f64, f64)>> = Vec::new();
        let mut kept: Vec<Vec<tectora_roof::Piece>> = Vec::new();
        let share = |pieces: &[tectora_roof::Piece]| -> Option<(f64, f64)> {
            let mut s: Option<(f64, f64)> = None;
            for p in pieces {
                let plan: Vec<V2> = p.polygon.iter().map(|q| V2::new(q[0], q[1])).collect();
                let s = s.get_or_insert_default();
                s.0 += p.area;
                s.1 += tectora_roof::predicates::signed_area(&plan).abs();
            }
            s
        };
        joiner
            .each_dormer(&dormers, |k, faces| {
                if k == 0 {
                    before = faces.iter().map(|f| share(f.pieces)).collect();
                    kept = faces.iter().map(|f| f.pieces.to_vec()).collect();
                    return Ok(());
                }
                let mut took = Shares::new();
                let mut lost: Option<[f64; 4]> = None;
                for (i, f) in faces.iter().enumerate() {
                    let Some(m) = f.took else {
                        if before[i].is_some() {
                            took.insert((f.part, f.face), (0.0, 0.0));
                        }
                        continue;
                    };
                    lost = Some(lost.map_or(m, |t| {
                        [
                            t[0].min(m[0]),
                            t[1].min(m[1]),
                            t[2].max(m[2]),
                            t[3].max(m[3]),
                        ]
                    }));
                    let after = share(f.pieces);
                    if let Some(b) = before[i] {
                        let a = after.unwrap_or_default();
                        took.insert((f.part, f.face), (b.0 - a.0, b.1 - a.1));
                    }
                    before[i] = after;
                }
                dormer_took.push((took, lost));
                // The dormer's plan on the roof: what of the buildings'
                // roof it took away. Only the pieces it cut changed: what
                // they covered and what is left of them covers less by
                // that, less what another face covers there.
                if lost.is_some() {
                    let bits = |p: &tectora_roof::Piece| -> Vec<u64> {
                        p.polygon.iter().flatten().map(|v| v.to_bits()).collect()
                    };
                    let mut gone: Vec<&[[f64; 3]]> = Vec::new();
                    let mut new: Vec<&[[f64; 3]]> = Vec::new();
                    let mut same: Vec<&[[f64; 3]]> = Vec::new();
                    for (i, f) in faces.iter().enumerate() {
                        if f.took.is_none() {
                            same.extend(f.pieces.iter().map(|p| p.polygon.as_slice()));
                            continue;
                        }
                        let now: std::collections::HashSet<Vec<u64>> =
                            f.pieces.iter().map(bits).collect();
                        let was: std::collections::HashSet<Vec<u64>> =
                            kept[i].iter().map(bits).collect();
                        for p in &kept[i] {
                            if !now.contains(&bits(p)) {
                                gone.push(&p.polygon);
                            }
                        }
                        for p in f.pieces {
                            if was.contains(&bits(p)) {
                                same.push(&p.polygon);
                            } else {
                                new.push(&p.polygon);
                            }
                        }
                    }
                    // What of the faces lies near what it took: within
                    // the box of what cut them.
                    // A face below the roof the dormer stands on (under
                    // an overhang there, of its building or of another)
                    // is not seen from above and covers nothing of what
                    // the dormer took (MODEL-020).
                    let reach = lost.unwrap_or_default();
                    let host = dormer_hosts[k - 1].plane;
                    let over: Vec<&[[f64; 3]]> = same
                        .into_iter()
                        .filter(|p| {
                            let m = boxed3(p);
                            let c = centroid(p);
                            let z = p.iter().map(|q| q[2]).sum::<f64>() / p.len().max(1) as f64;
                            !(m[0] > reach[2] + LOST_NEAR
                                || reach[0] > m[2] + LOST_NEAR
                                || m[1] > reach[3] + LOST_NEAR
                                || reach[1] > m[3] + LOST_NEAR)
                                && z >= host[0] * c.x + host[1] * c.y + host[2]
                                    - tectora_roof::predicates::SURFACE_EPS
                        })
                        .collect();
                    // The pieces before and after the cut share their
                    // sides only up to rounding: made seamless first, or
                    // the difference keeps slits along those sides that
                    // run round a piece the dormer left (MATH-002).
                    let [gone, new, over] = seamless([gone, new, over]);
                    fn as_slices(v: &[Vec<[f64; 3]>]) -> Vec<&[[f64; 3]]> {
                        v.iter().map(Vec::as_slice).collect()
                    }
                    let (gone, new, over) = (as_slices(&gone), as_slices(&new), as_slices(&over));
                    // In one overlay, so that every corner is rounded
                    // to one grid: a union built up one piece at a time
                    // rounds each step to a grid of its own and leaves
                    // slits between pieces that share a side.
                    let lost = plan_overlay(gone.iter().copied(), new.iter().chain(&over).copied());
                    let corners: Vec<Point2> = gone
                        .iter()
                        .chain(&new)
                        .chain(&over)
                        .flat_map(|p| p.iter().map(|q| Point2::new(q[0], q[1])))
                        .collect();
                    for fp in
                        outlines_of(&lost, &corners).map_err(tectora_roof::RoofError::NotCovered)?
                    {
                        footprints.push(fp);
                        footprint_of.push(dormer_hosts[k - 1].part);
                    }
                }
                for (i, f) in faces.iter().enumerate() {
                    if f.took.is_some() {
                        kept[i] = f.pieces.to_vec();
                    }
                }
                Ok(())
            })
            .map_err(|e| match e {
                RoofError::NotCovered(what) => OwnError::NotCovered(what),
                e => OwnError::Roof(e),
            })?
    };
    // The roof with its dormers and without chimneys and openings.
    let mut with_dormers = if stepped {
        join_of(&mut joiner, &zero, &dormers[..dormers.len()], &[])?
    } else {
        bare.clone()
    };
    if stepped {
        // The steps cut the faces before the strips of MODEL-018 beside
        // lines closer than drawn: a strip the dormers made goes to the
        // last dormer that cut near it (the one with which it came), so
        // that the dormers' shares add up to what the faces lost.
        let (all, after) = (sums(&bare), sums(&with_dormers));
        let mut left: Shares = all
            .iter()
            .map(|(key, b)| {
                let a = after.get(key).copied().unwrap_or_default();
                (*key, (b.0 - a.0, b.1 - a.1))
            })
            .collect();
        for (took, _) in &dormer_took {
            for (key, t) in took {
                if let Some(l) = left.get_mut(key) {
                    l.0 -= t.0;
                    l.1 -= t.1;
                }
            }
        }
        let bits = |s: &tectora_roof::join::Strip| {
            (
                s.part,
                s.face,
                s.outline
                    .iter()
                    .flat_map(|q| [q.x.to_bits(), q.y.to_bits()])
                    .collect::<Vec<u64>>(),
            )
        };
        let had: std::collections::HashSet<_> = bare.strips.iter().map(bits).collect();
        for (&(part, face), &(area, plan)) in &left {
            crate::work::tick(1);
            if area.abs() <= OUTLINE_EPS && plan.abs() <= OUTLINE_EPS {
                continue;
            }
            crate::work::tick(with_dormers.strips.len() + dormer_took.len());
            // The last dormer that cut the face near each new strip.
            let near = |m: &[f64; 4], t: &[f64; 4]| {
                let by = tectora_roof::predicates::DRAWN_EPS + LOST_NEAR;
                !(m[0] > t[2] + by || t[0] > m[2] + by || m[1] > t[3] + by || t[1] > m[3] + by)
            };
            let cut_face = |k: &usize| {
                dormer_took[*k]
                    .0
                    .get(&(part, face))
                    .is_some_and(|t| t.0 > 0.0)
            };
            let mut to: Vec<(usize, f64)> = Vec::new();
            for strip in with_dormers
                .strips
                .iter()
                .filter(|s| s.part == part && s.face == face && !had.contains(&bits(s)))
            {
                let m = strip.outline.iter().fold(
                    [
                        f64::INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                    ],
                    |m, q| [m[0].min(q.x), m[1].min(q.y), m[2].max(q.x), m[3].max(q.y)],
                );
                if let Some(k) = (0..dormer_took.len())
                    .rev()
                    .find(|k| dormer_took[*k].1.is_some_and(|t| near(&m, &t)))
                {
                    to.push((k, strip.area));
                }
            }
            let weight: f64 = to.iter().map(|t| t.1).sum();
            if to.is_empty() || weight <= 0.0 {
                // No new strip there: the last dormer that cut the face.
                to = (0..dormer_took.len())
                    .rev()
                    .find(cut_face)
                    .map(|k| (k, 1.0))
                    .into_iter()
                    .collect();
            }
            let weight: f64 = to.iter().map(|t| t.1).sum();
            for (k, w) in to {
                let t = dormer_took[k].0.entry((part, face)).or_default();
                t.0 += area * w / weight;
                t.1 += plan * w / weight;
            }
        }
        for (took, _) in &dormer_took {
            book(&mut out, OpeningKind::Dormer, took);
        }
    }
    if !stepped {
        let mut before = sums(&bare);
        for (d, host) in dormer_hosts.iter().enumerate() {
            let next = join_of(&mut joiner, &zero, &dormers[..d + 1], &[])?;
            let after = sums(&next);
            let took: Shares = before
                .iter()
                .map(|(key, b)| {
                    let a = after.get(key).copied().unwrap_or_default();
                    (*key, (b.0 - a.0, b.1 - a.1))
                })
                .collect();
            book(&mut out, OpeningKind::Dormer, &took);
            // The dormer's plan on the roof: what of the buildings' roof it
            // took away.
            for fp in plan_lost(&with_dormers, &next, parts.len())? {
                footprints.push(fp);
                footprint_of.push(host.part);
            }
            before = after;
            with_dormers = next;
        }
    }
    let joined = join_of(&mut joiner, &zero, &dormers[..dormers.len()], &blocks)?;
    // What each chimney and opening took off each face, of a building or
    // of a dormer.
    let mut block_took: Vec<Shares> = vec![Shares::new(); blocks.len()];
    for t in &joined.taken {
        if let Some(took) = block_took.get_mut(t.block) {
            let s = took.entry((t.part, t.face)).or_default();
            s.0 += t.area;
            s.1 += t.plan_area;
        }
    }
    // What the faces lost to them beyond that: the strips of MODEL-018
    // beside lines of the objects closer than drawn to a line of the roof
    // (GEO-009). Each goes to the objects that took off that face, by what
    // they took, else to the objects near a new strip on it.
    {
        let every = |j: &tectora_roof::Joined| -> Shares {
            let mut all = Shares::new();
            for p in &j.pieces {
                crate::work::tick(p.polygon.len());
                let plan: Vec<V2> = p.polygon.iter().map(|q| V2::new(q[0], q[1])).collect();
                let s = all.entry((p.part, p.face)).or_default();
                s.0 += p.area;
                s.1 += tectora_roof::predicates::signed_area(&plan).abs();
            }
            all
        };
        let (before, after) = (every(&with_dormers), every(&joined));
        let span = |pts: &mut dyn Iterator<Item = V2>| {
            pts.fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |m, q| [m[0].min(q.x), m[1].min(q.y), m[2].max(q.x), m[3].max(q.y)],
            )
        };
        let block_box: Vec<[f64; 4]> = blocks
            .iter()
            .map(|b| span(&mut b.outline.iter().copied()))
            .collect();
        let near = |m: &[f64; 4], t: &[f64; 4]| {
            let by = tectora_roof::predicates::DRAWN_EPS + LOST_NEAR;
            !(m[0] > t[2] + by || t[0] > m[2] + by || m[1] > t[3] + by || t[1] > m[3] + by)
        };
        for (key, b) in &before {
            crate::work::tick(block_took.len() + 1);
            let a = after.get(key).copied().unwrap_or_default();
            let taken: (f64, f64) = block_took
                .iter()
                .filter_map(|t| t.get(key))
                .fold((0.0, 0.0), |s, t| (s.0 + t.0, s.1 + t.1));
            let (area, plan) = (b.0 - a.0 - taken.0, b.1 - a.1 - taken.1);
            if area.abs() <= OUTLINE_EPS * (b.0.abs() + 1.0) {
                continue;
            }
            let mut to: Vec<(usize, f64)> = block_took
                .iter()
                .enumerate()
                .filter_map(|(k, t)| t.get(key).filter(|t| t.0 > 0.0).map(|t| (k, t.0)))
                .collect();
            if to.is_empty() {
                crate::work::tick(joined.strips.len() * (blocks.len() + 1));
                for strip in joined.strips.iter().filter(|s| (s.part, s.face) == *key) {
                    let m = span(&mut strip.outline.iter().copied());
                    if let Some(k) = (0..blocks.len()).find(|&k| near(&m, &block_box[k])) {
                        to.push((k, strip.area.max(OUTLINE_EPS)));
                    }
                }
            }
            let weight: f64 = to.iter().map(|t| t.1).sum();
            if weight <= 0.0 {
                continue;
            }
            for (k, w) in to {
                let t = block_took[k].entry(*key).or_default();
                t.0 += area * w / weight;
                t.1 += plan * w / weight;
            }
        }
    }
    for (b, took) in blocks.iter().zip(&block_took) {
        // What it took off a dormer's face is booked with the building the
        // dormer stands on (GEO-009).
        let mut by_part = Shares::new();
        for (&(part, face), t) in took {
            let key = match part.checked_sub(parts.len()) {
                Some(d) => (dormer_hosts[d].part, usize::MAX - d),
                None => (part, face),
            };
            let s = by_part.entry(key).or_default();
            s.0 += t.0;
            s.1 += t.1;
        }
        let kind = match b.kind {
            BlockKind::Chimney => OpeningKind::Chimney,
            BlockKind::Opening => OpeningKind::Hole,
        };
        book(&mut out, kind, &by_part);
    }
    // One face per plane of a building or a dormer: the pieces of each of
    // its faces as one outline (more than one only where the join parts a
    // face), from the roof before the objects that stand on it, so that,
    // as with the port, the objects do not cut a face's outline and its
    // `area` and `deducted` together are its outline's area (GEO-004).
    let home = |part: usize| {
        part.checked_sub(parts.len())
            .map_or(part, |d| dormer_hosts[d].part)
    };
    // Per face: its outlines, each with the area it had before the
    // objects, and its building's face it becomes.
    let mut outlines: std::collections::BTreeMap<(usize, usize), Vec<(Outline, usize)>> =
        std::collections::BTreeMap::new();
    for (source, dormer_faces) in [(&bare, false), (&with_dormers, true)] {
        let mut by_face: std::collections::BTreeMap<(usize, usize), Vec<&tectora_roof::Piece>> =
            std::collections::BTreeMap::new();
        for p in &source.pieces {
            if (p.part >= parts.len()) == dormer_faces {
                by_face.entry((p.part, p.face)).or_default().push(p);
            }
        }
        for (key, pieces) in by_face {
            let (part, face) = key;
            let (edge, slope, material) = match part.checked_sub(parts.len()) {
                Some(d) => {
                    let edges = &project.dormers[d].edges;
                    (
                        usize::MAX,
                        dormer_roofs[d].faces[face].slope,
                        // The dormer's roof belongs to its front wall, the
                        // middle one of its chain.
                        edges
                            .get(edges.len() / 2)
                            .map_or(crate::model::DEFAULT_MATERIAL, |e| e.material),
                    )
                }
                None => {
                    let f = &roofs[part].faces[face];
                    (f.wall, f.slope, crate::model::DEFAULT_MATERIAL)
                }
            };
            let mut list = Vec::new();
            for o in merged(&pieces) {
                // A face of the building: under the wall it rises from.
                let (edge, material) = match parts.get(part) {
                    Some(p) => {
                        let n = p.edges.len();
                        let k = wall_under(&roofs[part], &walls[part].0, edge, &o.polygon);
                        let e = if walls[part].1 { n - 1 - k } else { k };
                        (e, p.edges[e].material)
                    }
                    None => (edge, material),
                };
                let geo = &mut out[home(part)];
                list.push((o.clone(), geo.faces.len()));
                geo.faces.push(RoofFace {
                    edge,
                    pitch_deg: (1.0 / slope).atan().to_degrees(),
                    polygon: o.polygon,
                    area: 0.0,
                    deducted: o.area,
                    material,
                });
            }
            outlines.insert(key, list);
        }
    }
    // The face of its building every piece of the roof with its objects
    // lies in, and what of each face is left.
    let mut face_of = Vec::with_capacity(joined.pieces.len());
    for p in &joined.pieces {
        if let Some(d) = p.part.checked_sub(parts.len()) {
            // A dormer on one stretch of a wall with pitch breaks must
            // not run on over the next plane (MODEL-020).
            if let Some(([nx, ny, c], lo, hi)) = dormer_hosts[d].stretch
                && p.polygon.iter().any(|q| {
                    let v = nx * q[0] + ny * q[1] + c;
                    v < lo - STRETCH_EPS || v > hi + STRETCH_EPS
                })
            {
                return Err(OwnError::NotCovered(
                    "a dormer over a pitch break of its host wall",
                ));
            }
        }
        let Some(list) = outlines.get(&(p.part, p.face)) else {
            return Err(OwnError::NotCovered(
                "a piece of roof that is no face of the roof without objects",
            ));
        };
        let at = centroid(&p.polygon);
        let face = list
            .iter()
            .find(|(o, _)| inside_plan(&o.polygon, at))
            .or(list.first())
            .map_or(0, |(_, f)| *f);
        let geo = &mut out[home(p.part)];
        if let Some(f) = geo.faces.get_mut(face) {
            f.area += p.area;
            f.deducted -= p.area;
        }
        face_of.push(face);
    }
    // Rounding: a face that lost nothing has nothing deducted.
    for f in out.iter_mut().flat_map(|g| g.faces.iter_mut()) {
        if f.deducted.abs() <= OUTLINE_EPS * (f.area.abs() + 1.0) {
            f.deducted = 0.0;
        }
    }
    for (fp, k) in footprints.into_iter().zip(footprint_of) {
        out[k].footprints.push(fp);
    }
    // The roof a dormer's line may lie above: the buildings' faces without
    // dormers and the other dormers' faces (MODEL-020).
    let under: Vec<Under<'_>> = bare
        .pieces
        .iter()
        .filter(|p| p.part < parts.len())
        .chain(with_dormers.pieces.iter().filter(|p| p.part >= parts.len()))
        .filter_map(|p| piece_plane(&p.polygon).map(|pl| (p.part, p.polygon.as_slice(), pl)))
        .collect();
    // How far above that roof each dormer's end lines rise, m.
    let mut raised_by = vec![0.0f64; project.dormers.len()];
    // A dormer's end lines on its host plane, whole: the join may part one
    // where other lines meet it, and the decisions below are taken for the
    // whole line, wherever the join parted it (MATH-002 of own-core-39).
    let mut on_host: Vec<(usize, tectora_roof::Line)> = Vec::new();
    for l in &joined.lines {
        let ends_on_host = l.part.checked_sub(parts.len()).filter(|&d| {
            matches!(l.line.kind, K::Valley | K::Break | K::Gutter)
                && [l.line.a, l.line.b].iter().all(|q| {
                    let pl = dormer_hosts[d].plane;
                    (q[2] - pl[0] * q[0] - pl[1] * q[1] - pl[2]).abs() <= SNAP_EPS
                })
        });
        match ends_on_host {
            Some(d) => on_host.push((d, l.line.clone())),
            None => out[home(l.part)].lines.push(line_out(&l.line)),
        }
    }
    for (d, line, of) in whole_lines(on_host) {
        let pieces = above_roof(&line, &of, parts.len() + d, &under, &joined.pieces);
        for (line, gable, h) in pieces {
            raised_by[d] = raised_by[d].max(h);
            let home = dormer_hosts[d].part;
            if let Some(g) = gable {
                out[home].gables.push(g);
            }
            out[home].lines.push(line_out(&line));
        }
    }
    for (d, &h) in raised_by.iter().enumerate() {
        if h > tectora_roof::predicates::DRAWN_EPS {
            out[dormer_hosts[d].part].warnings.push(RoofWarning {
                dormer: Some(d),
                ..RoofWarning::new(WarningKind::DormerAboveRoof, h)
            });
        }
    }
    // A roof window takes what of it lies on its face off that face.
    for w in &project.windows {
        let Some(cut) = joined.window(w.x, w.y, w.width, w.height) else {
            continue;
        };
        let geo = &mut out[home(cut.part)];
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
    // Clad gables (MODEL-022). What of one stays where another building
    // or a dormer stands against it is not in the model yet (MODEL-015).
    type Box4 = (f64, f64, f64, f64);
    let grown = |b: Box4, x: f64, y: f64| (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    let empty: Box4 = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let boxes: Vec<Box4> = roofs
        .iter()
        .map(|r| r.outline.iter().fold(empty, |b, p| grown(b, p.x, p.y)))
        .collect();
    // A dormer is where its pieces of the joined roof are.
    let mut dormer_boxes = vec![empty; project.dormers.len()];
    for p in &joined.pieces {
        if let Some(d) = p.part.checked_sub(parts.len()) {
            dormer_boxes[d] = p
                .polygon
                .iter()
                .fold(dormer_boxes[d], |b, c| grown(b, c[0], c[1]));
        }
    }
    for (k, part) in parts.iter().enumerate() {
        let mut geo = RoofGeometry::default();
        let faces: Vec<Vec<[f64; 3]>> = roofs[k].faces.iter().map(|f| f.polygon.clone()).collect();
        clad_gables(part, &walls[k].0, walls[k].1, &faces, &mut geo);
        if geo.clad_faces.is_empty() {
            continue;
        }
        // The gable reaches into the box round another building's eave
        // outline or round a dormer.
        let met = geo.clad_faces.iter().any(|c| {
            let own = c
                .pieces
                .iter()
                .flatten()
                .fold(empty, |b, c| grown(b, c[0], c[1]));
            boxes
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != k)
                .map(|(_, b)| b)
                .chain(&dormer_boxes)
                .any(|b| {
                    own.0 <= b.2 + MARKER_EPS
                        && own.2 >= b.0 - MARKER_EPS
                        && own.1 <= b.3 + MARKER_EPS
                        && own.3 >= b.1 - MARKER_EPS
                })
        });
        if met {
            return Err(OwnError::NotCovered(
                "a clad gable that another building or a dormer stands against",
            ));
        }
        out[k].clad_area = geo.clad_area;
        out[k].clad_materials = geo.clad_materials;
        out[k].clad_faces = geo.clad_faces;
    }
    // The buildings joined with each other: one whose roof the join cut
    // where the other stands (its roof alone loses plan there), as the
    // port names the roofs the Modellverschnitt cut against each other.
    let alone: Vec<geo::MultiPolygon<f64>> = roofs
        .iter()
        .map(|r| plan_union(r.faces.iter().map(|f| f.polygon.as_slice())))
        .collect();
    let left: Vec<geo::MultiPolygon<f64>> = (0..parts.len())
        .map(|k| {
            plan_union(
                bare.pieces
                    .iter()
                    .filter(|p| p.part == k)
                    .map(|p| p.polygon.as_slice()),
            )
        })
        .collect();
    let outline: Vec<geo::MultiPolygon<f64>> = roofs
        .iter()
        .map(|r| {
            let pts: Vec<Point2> = r.outline.iter().map(|p| Point2::new(p.x, p.y)).collect();
            geo::MultiPolygon::new(vec![crate::check::to_geo(&pts)])
        })
        .collect();
    for k in 0..parts.len() {
        let lost = geo::BooleanOps::difference(&alone[k], &left[k]);
        if geo::Area::unsigned_area(&lost) <= JOIN_EPS {
            continue;
        }
        for j in (0..parts.len()).filter(|&j| j != k) {
            let shared = geo::BooleanOps::intersection(&lost, &outline[j]);
            if geo::Area::unsigned_area(&shared) > JOIN_EPS {
                for (a, b) in [(k, j), (j, k)] {
                    if !out[a].joined_with.contains(&b) {
                        out[a].joined_with.push(b);
                    }
                }
            }
        }
    }
    for g in &mut out {
        g.joined_with.sort_unstable();
    }
    // The gables standing in 3D: each gable of a building alone, up to
    // the edges its building's faces in the joined roof have over it.
    for (k, part) in parts.iter().enumerate() {
        let n = part.edges.len();
        let edge_of = |w: usize| if walls[k].1 { n - 1 - w } else { w };
        let tops: Vec<&[[f64; 3]]> = bare
            .pieces
            .iter()
            .filter(|p| p.part == k)
            .map(|p| p.polygon.as_slice())
            .collect();
        for u in &roofs[k].uprights {
            let is_gable = u.wall.is_some_and(|w| {
                part.edges
                    .get(edge_of(w))
                    .is_some_and(|e| (e.pitch_deg - 90.0).abs() <= GABLE_EPS)
            });
            if is_gable {
                out[k].gables.extend(upright_under(&u.polygon, &tops));
            }
        }
    }
    // A dormer's gables, with the building it stands on: the gable that
    // closes its walls behind it lies under the roof and stands nowhere.
    for (d, ((part, reversed), roof)) in dormer_parts.iter().zip(&dormer_roofs).enumerate() {
        let n = part.edges.len();
        let tops: Vec<&[[f64; 3]]> = with_dormers
            .pieces
            .iter()
            .filter(|p| p.part == parts.len() + d)
            .map(|p| p.polygon.as_slice())
            .collect();
        for u in &roof.uprights {
            let is_gable = u.wall.is_some_and(|w| {
                let e = if *reversed { n.wrapping_sub(1 + w) } else { w };
                part.edges
                    .get(e)
                    .is_some_and(|e| (e.pitch_deg - 90.0).abs() <= GABLE_EPS)
            });
            if is_gable {
                out[dormer_hosts[d].part]
                    .gables
                    .extend(upright_under(&u.polygon, &tops));
            }
        }
    }
    // The walls taken without their overhang (MODEL-024): a building's
    // by their edges, a dormer's with the building it stands on, by the
    // dormer (its closed part numbers its walls otherwise than
    // `Dormer::edges`).
    for (k, part) in parts.iter().enumerate() {
        out[k]
            .warnings
            .extend(left_out(part, walls[k].1, &roofs[k]));
    }
    for (d, ((part, reversed), roof)) in dormer_parts.iter().zip(&dormer_roofs).enumerate() {
        if let Some(w) = left_out(part, *reversed, roof) {
            out[dormer_hosts[d].part].warnings.push(RoofWarning {
                dormer: Some(d),
                ..RoofWarning::new(WarningKind::OverhangLeftOut, w.value)
            });
        }
    }
    // A dormer that stands partly beside its building has no roof there
    // (MODEL-020); the finding names it, with how wide that part is along
    // its front (a width, never a height: a kind of its own).
    for (d, &beside) in dormer_beside.iter().enumerate() {
        if beside > MARKER_EPS {
            out[dormer_hosts[d].part].warnings.push(RoofWarning {
                dormer: Some(d),
                ..RoofWarning::new(WarningKind::DormerBesideBuilding, beside)
            });
        }
    }
    Ok(out)
}

/// How far apart points of one outline may lie, and the relative rounding
/// of the areas of a face put together from its pieces.
const OUTLINE_EPS: f64 = 1e-9;
/// Plan area two buildings' roofs must lose to each other to be joined,
/// m².
const JOIN_EPS: f64 = 1e-4;

/// One outline of a face put together from its pieces of the joined roof,
/// with the area of those pieces.
#[derive(Debug, Clone)]
struct Outline {
    polygon: Vec<[f64; 3]>,
    area: f64,
}

/// A face of the roof under a dormer's line: its part, outline and plane.
type Under<'a> = (usize, &'a [[f64; 3]], [f64; 3]);
/// A stretch of a dormer's end line, the upright face under it where it
/// lies above the roof, and how far above, m.
type EndPiece = (tectora_roof::Line, Option<Vec<[f64; 3]>>, f64);

/// A dormer's end line on its host plane put together from the pieces the
/// join gave (each with its own kind), with those pieces.
type WholeLine = (usize, tectora_roof::Line, Vec<tectora_roof::Line>);

/// The lines `lines` (each with its dormer) with every two of one dormer
/// that continue each other in one straight line joined into one: what
/// the join parted where other lines meet it (and named valley, break or
/// gutter piece by piece) whole again, whichever way round and in
/// whichever order the pieces come; each with its pieces.
fn whole_lines(lines: Vec<(usize, tectora_roof::Line)>) -> Vec<WholeLine> {
    let near =
        |p: [f64; 3], q: [f64; 3]| (p[0] - q[0]).hypot(p[1] - q[1]).hypot(p[2] - q[2]) <= SNAP_EPS;
    let dir = |l: &tectora_roof::Line| {
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]];
        let n = d[0].hypot(d[1]).hypot(d[2]);
        (n > 0.0).then(|| [d[0] / n, d[1] / n, d[2] / n])
    };
    let in_line = |x: &tectora_roof::Line, y: &tectora_roof::Line| match (dir(x), dir(y)) {
        (Some(u), Some(v)) => {
            let c = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            c[0].hypot(c[1]).hypot(c[2]) <= tectora_roof::predicates::PARALLEL_EPS.sqrt()
        }
        _ => false,
    };
    let mut lines: Vec<WholeLine> = lines
        .into_iter()
        .map(|(d, l)| (d, l.clone(), vec![l]))
        .collect();
    let mut i = 0;
    while i < lines.len() {
        crate::work::tick(lines.len());
        let found = (i + 1..lines.len()).find_map(|j| {
            let ((d0, x, _), (d1, y, _)) = (&lines[i], &lines[j]);
            if d0 != d1 || !in_line(x, y) {
                return None;
            }
            // The ends the two do not share.
            [
                (x.a, x.b, y.a, y.b),
                (x.a, x.b, y.b, y.a),
                (x.b, x.a, y.a, y.b),
                (x.b, x.a, y.b, y.a),
            ]
            .into_iter()
            .find(|&(_, xs, ys, _)| near(xs, ys))
            .map(|(xa, _, _, yb)| (j, xa, yb))
        });
        match found {
            Some((j, a, b)) => {
                let (_, y, more) = lines.swap_remove(j);
                let (_, x, of) = &mut lines[i];
                // The same line whichever way round: from its lower-sorted end.
                let (a, b) = if (a[0], a[1], a[2]) <= (b[0], b[1], b[2]) {
                    (a, b)
                } else {
                    (b, a)
                };
                x.a = a;
                x.b = b;
                if x.walls[0].is_none() {
                    x.walls = y.walls;
                }
                of.extend(more);
            }
            None => i += 1,
        }
    }
    lines
}

/// The line `line` of the dormer `part` where its roof ends on its host
/// plane, in its stretches (MODEL-020): where it lies on the roof under it
/// or no more than `DRAWN_EPS` above it (`under`: part, outline and plane
/// of each face, the dormer's own left out) the line as it is; where
/// higher, past the edge of its host face, no valley but the end of the
/// dormer's face (in `pieces`) named as at the eave outline
/// ([`edge_kind`]), with the upright face that closes the dormer from it
/// down to that roof. Each with how far it rises above the roof there.
fn above_roof(
    line: &tectora_roof::Line,
    of: &[tectora_roof::Line],
    part: usize,
    under: &[Under<'_>],
    pieces: &[tectora_roof::Piece],
) -> Vec<EndPiece> {
    use tectora_roof::predicates::DRAWN_EPS;
    let (a, b) = (line.a, line.b);
    let (p, q) = (V2::new(a[0], a[1]), V2::new(b[0], b[1]));
    let as_is = || {
        if of.is_empty() {
            vec![(line.clone(), None, 0.0)]
        } else {
            of.iter().map(|l| (l.clone(), None, 0.0)).collect()
        }
    };
    let len = (q - p).len();
    if len.is_nan() || len <= MARKER_EPS {
        return as_is();
    }
    let at = |u: f64| -> [f64; 3] {
        [
            a[0] + (b[0] - a[0]) * u,
            a[1] + (b[1] - a[1]) * u,
            a[2] + (b[2] - a[2]) * u,
        ]
    };
    // The dormer's face beside the line, and the side it lies on.
    let dir = (q - p).unit().unwrap_or(V2::new(1.0, 0.0));
    let mid = at(0.5);
    let off = dir.left() * SIDE_PROBE;
    let mut face: Option<([f64; 3], bool)> = None;
    for (side, sign) in [(true, 1.0), (false, -1.0)] {
        crate::work::tick(pieces.len());
        let pt = Point2::new(mid[0] + off.x * sign, mid[1] + off.y * sign);
        if let Some(pl) = pieces
            .iter()
            .filter(|pc| pc.part == part && inside_plan(&pc.polygon, pt))
            .find_map(|pc| piece_plane(&pc.polygon))
        {
            face = Some((pl, side));
            break;
        }
    }
    let Some((g, left)) = face else {
        return as_is();
    };
    // The roof under the line is the roof beside it away from the
    // dormer's face: a face that ends on the line is under it where it
    // lies on that side, and never where it lies on the dormer's, whatever
    // the rounding of a point on the line says (MATH-002 of own-core-39).
    let away = if left { -off } else { off };
    // Where the line crosses a side of a face under it in plan.
    let mut breaks = vec![0.0, 1.0];
    for (k, polygon, _) in under {
        if *k == part {
            continue;
        }
        let n = polygon.len();
        crate::work::tick(n);
        for i in 0..n {
            let (c, e) = (polygon[i], polygon[(i + 1) % n]);
            let (c, e) = (V2::new(c[0], c[1]), V2::new(e[0], e[1]));
            let (r, sd) = (q - p, e - c);
            let den = r.cross(sd);
            if den.abs() <= CROSS_EPS * (r.len() * sd.len()).max(1e-300) {
                continue;
            }
            let u = (c - p).cross(sd) / den;
            let v = (c - p).cross(r) / den;
            if u > 0.0 && u < 1.0 && (-ALONG_EPS..=1.0 + ALONG_EPS).contains(&v) {
                breaks.push(u);
            }
        }
    }
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|x, y| (*x - *y).abs() <= NOISE_EPS);
    // The height above the roof along each stretch between breaks, linear
    // in the plane of the highest face under its middle.
    let plane_under = |u: f64| -> Option<[f64; 3]> {
        crate::work::tick(under.len());
        let m = at(u);
        let pt = Point2::new(m[0] + away.x, m[1] + away.y);
        under
            .iter()
            .filter(|(k, polygon, _)| *k != part && inside_plan(polygon, pt))
            .map(|(_, _, pl)| *pl)
            .max_by(|x, y| {
                (x[0] * m[0] + x[1] * m[1] + x[2]).total_cmp(&(y[0] * m[0] + y[1] * m[1] + y[2]))
            })
    };
    let roof_at = |pl: [f64; 3], u: f64| {
        let m = at(u);
        [m[0], m[1], pl[0] * m[0] + pl[1] * m[1] + pl[2]]
    };
    // Stretches: (from, to, plane under, raised).
    let mut cut: Vec<(f64, f64, Option<[f64; 3]>, bool)> = Vec::new();
    for w in breaks.windows(2) {
        let (u0, u1) = (w[0], w[1]);
        let pl = plane_under((u0 + u1) / 2.0);
        let h = |u: f64| pl.map_or(f64::NEG_INFINITY, |pl| at(u)[2] - roof_at(pl, u)[2]);
        let (h0, h1) = (h(u0), h(u1));
        if h0.is_finite() && h1.is_finite() && (h0 > SNAP_EPS) != (h1 > SNAP_EPS) {
            // Where it comes off the roof: the height through 0.
            let um = (u0 + (u1 - u0) * (-h0 / (h1 - h0)).clamp(0.0, 1.0)).clamp(u0, u1);
            cut.push((u0, um, pl, h0 > SNAP_EPS));
            cut.push((um, u1, pl, h1 > SNAP_EPS));
        } else {
            let hm = h((u0 + u1) / 2.0);
            cut.push((u0, u1, pl, hm > SNAP_EPS));
        }
    }
    // A stretch above the roof counts where it rises more than
    // `DRAWN_EPS` above it somewhere (else it lies on it as drawn).
    let mut i = 0;
    while i < cut.len() {
        let mut j = i;
        while j + 1 < cut.len() && cut[j + 1].3 == cut[i].3 {
            j += 1;
        }
        if cut[i].3 {
            let high = cut[i..=j]
                .iter()
                .filter_map(|&(c0, c1, pl, _)| {
                    let pl = pl?;
                    Some((at(c0)[2] - roof_at(pl, c0)[2]).max(at(c1)[2] - roof_at(pl, c1)[2]))
                })
                .fold(0.0f64, f64::max);
            if high <= DRAWN_EPS {
                for c in &mut cut[i..=j] {
                    c.3 = false;
                }
            }
        }
        i = j + 1;
    }
    if !cut.iter().any(|c| c.3) {
        return as_is();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < cut.len() {
        let raised = cut[i].3;
        let mut j = i;
        while j + 1 < cut.len() && cut[j + 1].3 == raised {
            j += 1;
        }
        let (u0, u1) = (cut[i].0, cut[j].1);
        let (s, e) = (at(u0), at(u1));
        if !raised {
            // On the roof: the join's pieces there, each as it named it.
            let r = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let rr = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
            let u_of = |v: [f64; 3]| {
                ((v[0] - a[0]) * r[0] + (v[1] - a[1]) * r[1] + (v[2] - a[2]) * r[2]) / rr
            };
            if of.is_empty() {
                out.push((
                    tectora_roof::Line {
                        a: s,
                        b: e,
                        ..line.clone()
                    },
                    None,
                    0.0,
                ));
            }
            for l in of {
                let (p0, p1) = (u_of(l.a), u_of(l.b));
                let (lo, hi) = (p0.min(p1).max(u0), p0.max(p1).min(u1));
                if (hi - lo) * len > tectora_roof::predicates::POINT_EPS {
                    let (x, y) = if p0 <= p1 { (lo, hi) } else { (hi, lo) };
                    out.push((
                        tectora_roof::Line {
                            a: at(x),
                            b: at(y),
                            ..l.clone()
                        },
                        None,
                        0.0,
                    ));
                }
            }
        } else {
            let (fa, fb) = if left { (s, e) } else { (e, s) };
            let kind = edge_kind(V2::new(g[0], g[1]), fa, fb);
            // The upright face from the line down to the roof, along the
            // breaks between.
            let mut gable = vec![s, e];
            let mut high = 0.0f64;
            for k in (i..=j).rev() {
                let (c0, c1, pl, _) = cut[k];
                if let Some(pl) = pl {
                    let (r1, r0) = (roof_at(pl, c1), roof_at(pl, c0));
                    high = high.max(at(c1)[2] - r1[2]).max(at(c0)[2] - r0[2]);
                    for r in [r1, r0] {
                        if gable.last().is_none_or(|x: &[f64; 3]| {
                            (x[0] - r[0]).hypot(x[1] - r[1]).hypot(x[2] - r[2]) > MARKER_EPS
                        }) {
                            gable.push(r);
                        }
                    }
                }
            }
            out.push((
                tectora_roof::Line {
                    kind,
                    a: fa,
                    b: fb,
                    walls: [line.walls[0], None],
                },
                (gable.len() >= 3).then_some(gable),
                high,
            ));
        }
        i = j + 1;
    }
    out
}

/// The middle of a polygon's corners, in plan.
fn centroid(polygon: &[[f64; 3]]) -> Point2 {
    let n = polygon.len().max(1) as f64;
    Point2::new(
        polygon.iter().map(|p| p[0]).sum::<f64>() / n,
        polygon.iter().map(|p| p[1]).sum::<f64>() / n,
    )
}

/// The plan of the polygons as one area.
fn plan_union<'a>(polygons: impl Iterator<Item = &'a [[f64; 3]]>) -> geo::MultiPolygon<f64> {
    let mut all = geo::MultiPolygon::<f64>::new(Vec::new());
    for poly in polygons {
        let pts: Vec<Point2> = poly.iter().map(|p| Point2::new(p[0], p[1])).collect();
        if pts.len() < 3 || signed_area(&pts).abs() <= OUTLINE_EPS {
            continue;
        }
        let one = geo::MultiPolygon::new(vec![crate::check::to_geo(&pts)]);
        all = geo::BooleanOps::union(&all, &one);
    }
    all
}

/// An outline the boolean operations gave, with every corner put back on
/// the corner of `near` it rounds (they work on a grid) and the corners
/// on a straight side left out; counter-clockwise.
fn clean_ring(ring: &geo::LineString<f64>, near: &[Point2]) -> Vec<Point2> {
    let mut pts: Vec<Point2> = ring
        .0
        .iter()
        .map(|c| {
            let q = Point2::new(c.x, c.y);
            near.iter()
                .copied()
                .filter(|p| p.distance(q) <= BORDER_EPS)
                .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
                .unwrap_or(q)
        })
        .collect();
    if pts.len() > 1 && pts.first().map(|p| (p.x, p.y)) == pts.last().map(|p| (p.x, p.y)) {
        pts.pop();
    }
    pts.dedup_by(|a, b| a.distance(*b) <= OUTLINE_EPS);
    while pts.len() > 1 && pts[0].distance(pts[pts.len() - 1]) <= OUTLINE_EPS {
        pts.pop();
    }
    // Corners on a straight side.
    let mut i = 0;
    while pts.len() > 3 && i < pts.len() {
        let n = pts.len();
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if cross.abs() <= OUTLINE_EPS * a.distance(c).max(1.0) {
            pts.remove(i);
        } else {
            i += 1;
        }
    }
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    pts
}

/// How close two corners of the pieces of one face are one corner, m.
const CORNER_EPS: f64 = 1e-7;

/// The pieces of one face as outlines: the sides two pieces share drop
/// out (a side of one piece that another's corner splits is split first),
/// and what is left is walked round, every outline counter-clockwise with
/// the face on its left, keeping to the piece it came from at a corner
/// where two outlines touch (`MODEL-011`: pieces that touch in a point
/// are two faces). Each outline is lifted into the face's plane. Pieces
/// round a hole (another building standing through the face) stay as they
/// are, since a face has one outline.
fn merged(pieces: &[&tectora_roof::Piece]) -> Vec<Outline> {
    let single = |p: &tectora_roof::Piece| Outline {
        polygon: p.polygon.clone(),
        area: p.area,
    };
    let as_they_are = || pieces.iter().map(|p| single(p)).collect::<Vec<_>>();
    if pieces.len() < 2 {
        return as_they_are();
    }
    // The plane of the largest piece.
    let Some(plane) = pieces
        .iter()
        .max_by(|a, b| a.area.total_cmp(&b.area))
        .and_then(|p| piece_plane(&p.polygon))
    else {
        return as_they_are();
    };
    // Every corner once.
    let mut corners: Vec<Point2> = Vec::new();
    let mut corner = |q: Point2| {
        corners
            .iter()
            .position(|c| c.distance(q) <= CORNER_EPS)
            .unwrap_or_else(|| {
                corners.push(q);
                corners.len() - 1
            })
    };
    let rings: Vec<Vec<usize>> = pieces
        .iter()
        .map(|p| {
            let mut r: Vec<usize> = p
                .polygon
                .iter()
                .map(|q| corner(Point2::new(q[0], q[1])))
                .collect();
            r.dedup();
            if r.len() > 1 && r.first() == r.last() {
                r.pop();
            }
            r
        })
        .collect();
    // Every side, split at the corners on it.
    let mut sides: Vec<(usize, usize)> = Vec::new();
    for r in rings.iter().filter(|r| r.len() >= 3) {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let (pa, pb) = (corners[a], corners[b]);
            let len = pa.distance(pb);
            if len <= CORNER_EPS {
                continue;
            }
            let dir = Point2::new((pb.x - pa.x) / len, (pb.y - pa.y) / len);
            let mut on: Vec<(f64, usize)> = (0..corners.len())
                .filter(|&c| c != a && c != b)
                .filter_map(|c| {
                    let q = corners[c];
                    let t = (q.x - pa.x) * dir.x + (q.y - pa.y) * dir.y;
                    let off = ((q.x - pa.x) * dir.y - (q.y - pa.y) * dir.x).abs();
                    (t > CORNER_EPS && t < len - CORNER_EPS && off <= CORNER_EPS).then_some((t, c))
                })
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut from = a;
            for (_, c) in on {
                sides.push((from, c));
                from = c;
            }
            sides.push((from, b));
        }
    }
    // A side two pieces share runs both ways and is no outline.
    let mut count: std::collections::BTreeMap<(usize, usize), i64> =
        std::collections::BTreeMap::new();
    for &(a, b) in &sides {
        *count.entry((a, b)).or_default() += 1;
    }
    let mut left: Vec<(usize, usize)> = Vec::new();
    for (&(a, b), &n) in &count {
        let back = count.get(&(b, a)).copied().unwrap_or(0);
        for _ in 0..(n - back).max(0) {
            left.push((a, b));
        }
    }
    // Walk the outlines: at a corner with more than one way on, the one
    // that turns furthest left keeps the face on the left tight.
    let mut used = vec![false; left.len()];
    let mut loops: Vec<Vec<usize>> = Vec::new();
    for start in 0..left.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut ring = vec![left[start].0];
        let (mut from, mut at) = left[start];
        let mut closed = false;
        for _ in 0..=left.len() {
            if at == ring[0] {
                closed = true;
                break;
            }
            ring.push(at);
            let (pf, pa) = (corners[from], corners[at]);
            let turn = |&i: &usize| {
                let pn = corners[left[i].1];
                let (dx, dy) = (pa.x - pf.x, pa.y - pf.y);
                let (ex, ey) = (pn.x - pa.x, pn.y - pa.y);
                (dx * ey - dy * ex).atan2(dx * ex + dy * ey)
            };
            let Some(next) = (0..left.len())
                .filter(|&i| !used[i] && left[i].0 == at)
                .max_by(|x, y| turn(x).total_cmp(&turn(y)))
            else {
                break;
            };
            used[next] = true;
            (from, at) = left[next];
        }
        if !closed {
            return as_they_are();
        }
        loops.push(ring);
    }
    let mut out = Vec::new();
    let mut taken = vec![false; pieces.len()];
    for ring in &loops {
        let mut pts: Vec<Point2> = ring.iter().map(|&i| corners[i]).collect();
        if signed_area(&pts) < 0.0 {
            // A hole: the face has no one outline.
            return as_they_are();
        }
        // Corners on a straight side.
        let mut i = 0;
        while pts.len() > 3 && i < pts.len() {
            let n = pts.len();
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if cross.abs() <= CORNER_EPS * a.distance(c) {
                pts.remove(i);
            } else {
                i += 1;
            }
        }
        let lifted: Vec<[f64; 3]> = pts
            .iter()
            .map(|p| [p.x, p.y, plane[0] * p.x + plane[1] * p.y + plane[2]])
            .collect();
        let mine: Vec<usize> = (0..pieces.len())
            .filter(|&i| !taken[i] && inside_plan(&lifted, centroid(&pieces[i].polygon)))
            .collect();
        if lifted.len() < 3 || mine.is_empty() {
            continue;
        }
        for &i in &mine {
            taken[i] = true;
        }
        out.push(Outline {
            polygon: lifted,
            area: mine.iter().map(|&i| pieces[i].area).sum(),
        });
    }
    // A piece no outline took stays as it is.
    out.extend(
        pieces
            .iter()
            .zip(&taken)
            .filter(|(_, t)| !**t)
            .map(|(p, _)| single(p)),
    );
    out
}

/// What of the buildings' roof (parts below `parts`) `before` has and
/// `after` no longer has, in plan: the outline a dormer added between the
/// two takes away.
fn plan_lost(
    before: &tectora_roof::Joined,
    after: &tectora_roof::Joined,
    parts: usize,
) -> Result<Vec<Vec<Point2>>, OwnError> {
    let of = |j: &tectora_roof::Joined| {
        plan_union(
            j.pieces
                .iter()
                .filter(|p| p.part < parts)
                .map(|p| p.polygon.as_slice()),
        )
    };
    let corners: Vec<Point2> = before
        .pieces
        .iter()
        .chain(&after.pieces)
        .flat_map(|p| p.polygon.iter().map(|q| Point2::new(q[0], q[1])))
        .collect();
    lost_outlines(&of(before), &of(after), &corners).map_err(OwnError::NotCovered)
}

/// The plan of the polygons `of` less that of the polygons `less`, in one
/// overlay.
fn plan_overlay<'a>(
    of: impl Iterator<Item = &'a [[f64; 3]]>,
    less: impl Iterator<Item = &'a [[f64; 3]]>,
) -> geo::MultiPolygon<f64> {
    let polygons = |list: &mut dyn Iterator<Item = &'a [[f64; 3]]>| {
        geo::MultiPolygon::new(
            list.filter_map(|poly| {
                let mut pts: Vec<Point2> = poly.iter().map(|p| Point2::new(p[0], p[1])).collect();
                let a = signed_area(&pts);
                if pts.len() < 3 || a.abs() <= OUTLINE_EPS {
                    return None;
                }
                if a < 0.0 {
                    pts.reverse();
                }
                Some(crate::check::to_geo(&pts))
            })
            .collect(),
        )
    };
    let (mut of, mut less) = (of, less);
    geo::BooleanOps::boolean_op_with_fill_rule(
        &polygons(&mut of),
        &polygons(&mut less),
        geo::OpType::Difference,
        geo::algorithm::bool_ops::FillRule::NonZero,
    )
}

/// The polygons of `groups` in plan with their corners made common: a
/// corner within `CORNER_EPS` of an earlier corner becomes that corner,
/// and a corner within `CORNER_EPS` of a side of another polygon is put
/// into that side, so that pieces that share a side up to rounding share
/// it exactly and their union has no slit along it.
fn seamless<const N: usize>(groups: [Vec<&[[f64; 3]]>; N]) -> [Vec<Vec<[f64; 3]>>; N] {
    // Every corner once, found by the square of side `CELL` it lies in.
    const CELL: f64 = 1e-6;
    let mut corners: Vec<V2> = Vec::new();
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    let cell = |p: V2| ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64);
    let mut common = |p: V2| -> usize {
        let (cx, cy) = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(found) = grid.get(&(cx + dx, cy + dy)).and_then(|list| {
                    crate::work::tick(list.len() + 1);
                    list.iter()
                        .copied()
                        .find(|&k| (corners[k] - p).dot(corners[k] - p) <= CORNER_EPS * CORNER_EPS)
                }) {
                    return found;
                }
            }
        }
        corners.push(p);
        grid.entry((cx, cy)).or_default().push(corners.len() - 1);
        corners.len() - 1
    };
    let rings: [Vec<Vec<usize>>; N] = groups.map(|group| {
        group
            .iter()
            .map(|poly| {
                let mut ring: Vec<usize> =
                    poly.iter().map(|q| common(V2::new(q[0], q[1]))).collect();
                ring.dedup();
                while ring.len() > 1 && ring.first() == ring.last() {
                    ring.pop();
                }
                ring
            })
            .collect()
    });
    // The corners by `x`, to find those near a side.
    let mut by_x: Vec<usize> = (0..corners.len()).collect();
    by_x.sort_by(|&a, &b| corners[a].x.total_cmp(&corners[b].x));
    let xs: Vec<f64> = by_x.iter().map(|&k| corners[k].x).collect();
    rings.map(|group| {
        group
            .iter()
            .map(|ring| {
                let mut out: Vec<[f64; 3]> = Vec::with_capacity(ring.len());
                for i in 0..ring.len() {
                    let (ka, kb) = (ring[i], ring[(i + 1) % ring.len()]);
                    let (a, b) = (corners[ka], corners[kb]);
                    out.push([a.x, a.y, 0.0]);
                    let side = b - a;
                    let len2 = side.dot(side);
                    if len2 <= CORNER_EPS * CORNER_EPS {
                        continue;
                    }
                    let lo = xs.partition_point(|&x| x < a.x.min(b.x) - CORNER_EPS);
                    let hi = xs.partition_point(|&x| x <= a.x.max(b.x) + CORNER_EPS);
                    crate::work::tick(hi.saturating_sub(lo) + 1);
                    let mut on: Vec<(f64, usize)> = by_x[lo..hi]
                        .iter()
                        .copied()
                        .filter(|&k| k != ka && k != kb)
                        .filter_map(|k| {
                            let p = corners[k];
                            let t = (p - a).dot(side) / len2;
                            let off = side.cross(p - a).abs() / len2.sqrt();
                            (t > 0.0 && t < 1.0 && off <= CORNER_EPS).then_some((t, k))
                        })
                        .collect();
                    on.sort_by(|x, y| x.0.total_cmp(&y.0));
                    out.extend(on.iter().map(|&(_, k)| [corners[k].x, corners[k].y, 0.0]));
                }
                out
            })
            .collect()
    })
}

/// How far beyond what a dormer cut a piece of the roof is still asked
/// for the plan it took, m.
const LOST_NEAR: f64 = 1e-6;

/// The box of a polygon in plan: lowest and highest `x` and `y`.
fn boxed3(poly: &[[f64; 3]]) -> [f64; 4] {
    poly.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |m, q| {
            [
                m[0].min(q[0]),
                m[1].min(q[1]),
                m[2].max(q[0]),
                m[3].max(q[1]),
            ]
        },
    )
}

/// What of `before` lies outside `after`, as outlines with their corners
/// put back on `corners`.
fn lost_outlines(
    before: &geo::MultiPolygon<f64>,
    after: &geo::MultiPolygon<f64>,
    corners: &[Point2],
) -> Result<Vec<Vec<Point2>>, &'static str> {
    outlines_of(&geo::BooleanOps::difference(before, after), corners)
}

/// The outlines of `lost` with their corners put back on `corners`.
fn outlines_of(
    lost: &geo::MultiPolygon<f64>,
    corners: &[Point2],
) -> Result<Vec<Vec<Point2>>, &'static str> {
    // An outline has no hole: a plan round a hole (a dormer over an
    // earlier one, MATH-005) is cut through each hole into pieces without.
    // A cut upright through a hole's corners' middle in x opens that hole
    // into a notch of both halves, so each half has fewer holes than the
    // plan cut: as many cuts as holes, and a half that keeps them all is
    // refused by name rather than cut again or taken with its holes.
    let mut whole: Vec<geo::Polygon<f64>> = Vec::new();
    let mut todo: Vec<geo::Polygon<f64>> = lost.0.clone();
    while let Some(p) = todo.pop() {
        crate::work::tick(p.exterior().0.len() + p.interiors().len() + 1);
        let holes = p.interiors().len();
        let hole = p.interiors().first().map(|r| {
            let n = r.0.len().max(1) as f64;
            r.0.iter().map(|c| c.x).sum::<f64>() / n
        });
        let Some(cut) = hole else {
            whole.push(p);
            continue;
        };
        let Some(rect) = geo::BoundingRect::bounding_rect(&p) else {
            continue;
        };
        let (lo, hi) = (rect.min(), rect.max());
        let side = |a: f64, b: f64| {
            geo::Polygon::new(
                geo::LineString::from(vec![
                    (a, lo.y - 1.0),
                    (b, lo.y - 1.0),
                    (b, hi.y + 1.0),
                    (a, hi.y + 1.0),
                ]),
                vec![],
            )
        };
        for half in [side(lo.x - 1.0, cut), side(cut, hi.x + 1.0)] {
            for q in geo::BooleanOps::intersection(&p, &half).0 {
                if q.interiors().len() >= holes {
                    return Err("a dormer footprint whose holes cannot be cut open");
                }
                todo.push(q);
            }
        }
    }
    Ok(whole
        .iter()
        .filter(|p| geo::Area::unsigned_area(*p) > JOIN_EPS)
        .map(|p| clean_ring(p.exterior(), corners))
        .filter(|r| r.len() >= 3)
        .collect())
}

/// The upright `upright` (a gable of a building alone, in a vertical
/// plane) as it stands under the roof `faces` of its building: stretch by
/// stretch along its line, from its foot up to the highest edge of those
/// faces over the line. One polygon per run of stretches with roof over
/// them.
fn upright_under(upright: &[[f64; 3]], faces: &[&[[f64; 3]]]) -> Vec<Vec<[f64; 3]>> {
    let plan = |p: &[f64; 3]| V2::new(p[0], p[1]);
    // The line: its two corners furthest apart in plan.
    let mut ends = None;
    let mut far = 0.0;
    for a in upright {
        for b in upright {
            let d = (plan(b) - plan(a)).len();
            if d > far {
                far = d;
                ends = Some((plan(a), plan(b)));
            }
        }
    }
    let Some((a, b)) = ends.filter(|_| far > UPRIGHT_EPS) else {
        return Vec::new();
    };
    let u = (b - a) * (1.0 / far);
    let into = u.left();
    let line = into.dot(a);
    let on = |p: &[f64; 3]| (into.dot(plan(p)) - line).abs() <= UPRIGHT_EPS;
    if !upright.iter().all(on) {
        return Vec::new();
    }
    let along = |p: &[f64; 3]| u.dot(plan(p));
    let from = upright.iter().map(along).fold(f64::INFINITY, f64::min);
    let to = upright.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
    let foot = upright.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    // The faces' edges over the line, as `(s, z)` pairs along it.
    let mut edges: Vec<[(f64, f64); 2]> = Vec::new();
    for f in faces {
        for i in 0..f.len() {
            let (p, q) = (&f[i], &f[(i + 1) % f.len()]);
            let (sp, sq) = (along(p), along(q));
            if on(p) && on(q) && (sp - sq).abs() > UPRIGHT_EPS {
                edges.push(if sp < sq {
                    [(sp, p[2]), (sq, q[2])]
                } else {
                    [(sq, q[2]), (sp, p[2])]
                });
            }
        }
    }
    let mut cuts: Vec<f64> = edges
        .iter()
        .flat_map(|e| [e[0].0, e[1].0])
        .chain([from, to])
        .filter(|s| *s >= from - UPRIGHT_EPS && *s <= to + UPRIGHT_EPS)
        .map(|s| s.clamp(from, to))
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() <= UPRIGHT_EPS);
    let height =
        |e: &[(f64, f64); 2], x: f64| e[0].1 + (e[1].1 - e[0].1) * (x - e[0].0) / (e[1].0 - e[0].0);
    let at = |s: f64, z: f64| {
        let p = u * s + into * line;
        [p.x, p.y, z]
    };
    let mut out = Vec::new();
    // The top of the current run, left to right.
    let mut run: Vec<(f64, f64)> = Vec::new();
    let close = |run: &mut Vec<(f64, f64)>, out: &mut Vec<Vec<[f64; 3]>>| {
        if let (Some(&(s0, _)), Some(&(s1, _))) = (run.first(), run.last()) {
            let mut poly = vec![at(s0, foot), at(s1, foot)];
            poly.extend(run.iter().rev().map(|&(s, z)| at(s, z)));
            let same = |p: &[f64; 3], q: &[f64; 3]| {
                (p[0] - q[0]).hypot(p[1] - q[1]).hypot(p[2] - q[2]) <= UPRIGHT_EPS
            };
            poly.dedup_by(|p, q| same(p, q));
            if poly.len() > 1 && same(&poly[0], &poly[poly.len() - 1]) {
                poly.pop();
            }
            if poly.len() >= 3 {
                out.push(poly);
            }
        }
        run.clear();
    };
    for pair in cuts.windows(2) {
        let (s, t) = (pair[0], pair[1]);
        let mid = (s + t) / 2.0;
        let top = edges
            .iter()
            .filter(|e| e[0].0 <= mid && e[1].0 >= mid)
            .max_by(|x, y| height(x, mid).total_cmp(&height(y, mid)));
        match top.filter(|e| height(e, mid) > foot + UPRIGHT_EPS) {
            Some(e) => {
                let (hs, ht) = (height(e, s).max(foot), height(e, t).max(foot));
                if run.last().is_none_or(|&(ls, lz)| {
                    (ls - s).abs() > UPRIGHT_EPS || (lz - hs).abs() > UPRIGHT_EPS
                }) {
                    run.push((s, hs));
                }
                run.push((t, ht));
            }
            None => close(&mut run, &mut out),
        }
    }
    close(&mut run, &mut out);
    out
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
    Ok(())
}

/// The roof of a project the own core covers ([`covers`]).
pub fn generate_project(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    covers(project)?;
    // A tower's shaft is cut out like a chimney, and a tower with a
    // problem of its own is no input for the roof (MODEL-019).
    if project.towers.is_empty() {
        return generate_without_towers(project);
    }
    let mut p = crate::calc::with_tower_shafts(project).into_owned();
    p.towers.clear();
    generate_without_towers(&p)
}

/// [`generate_project`] of a project whose towers' shafts are already
/// among its chimneys ([`crate::calc::with_tower_shafts`], as the
/// calculation pipeline hands it on): the towers are dropped and nothing
/// is added, so no shaft is cut twice.
pub(crate) fn generate_shafted(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    covers(project)?;
    if project.towers.is_empty() {
        return generate_without_towers(project);
    }
    let mut p = project.clone();
    p.towers.clear();
    generate_without_towers(&p)
}

/// The roof of a project without towers (their shafts, if any, among its
/// chimneys). Every step of the kernel is counted in the work bound of
/// the running calculation (`INP-004`, [`crate::work::charge`]): a job
/// over it stops there as it does on the port's path.
fn generate_without_towers(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    tectora_roof::work::metered(crate::work::charge, || generate_metered(project))
}

/// [`generate_without_towers`] inside the work bound.
fn generate_metered(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    if project.validate().is_err() {
        return Err(OwnError::NotCovered("a project that is not valid"));
    }
    let plain = project.dormers.is_empty()
        && project.chimneys.is_empty()
        && project.windows.is_empty()
        && project.roof_openings.is_empty();
    if project.parts.len() == 1
        && plain
        && let Some(geo) = generate_part(&project.parts[0])?
    {
        return Ok(vec![geo]);
    }
    // Under a wall that leans outward two planes lie over each other;
    // the join and the objects take one roof over every point.
    // A gable that leans from its eave line has nothing of its own
    // building under it, but the join takes a building's solid from its
    // wall outline: beside another building it is not followed yet.
    let from_eave = |edges: &[EdgeDef]| edges.iter().any(|e| e.pitch_deg > 90.0 + GABLE_EPS);
    if project.parts.len() > 1
        && (project.parts.iter().any(|p| from_eave(&p.edges))
            || project.dormers.iter().any(|d| from_eave(&d.edges)))
    {
        return Err(OwnError::NotCovered(
            "a gable leaning outward from its eave line on a roof with several buildings",
        ));
    }
    // The join follows it where every other building, dormer, chimney
    // and opening stands clear of the leaning face (MODEL-023); a roof
    // window is not placed there yet.
    if (project.parts.iter().any(|p| leans(&p.edges)) && !project.windows.is_empty())
        || project.dormers.iter().any(|d| leans(&d.edges))
    {
        return Err(OwnError::NotCovered(
            "a wall leaning outward on a roof with roof windows, or on a dormer",
        ));
    }
    generate_joined(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DEFAULT_MATERIAL;

    /// MATH-005, MODEL-025: a plan with many holes is cut into outlines
    /// without any, however many there are. A strip 201 × 1 m with 100
    /// holes 1 × 0.5 m in a row (one in every other metre) has
    /// 201 − 100 · 0.5 = 151 m² of plan: its outlines cover that and no
    /// more, in at least 101 pieces (one between each two holes). Before, a plan was cut no more than 64 deep and an outline
    /// with holes left was taken whole, holes filled.
    #[test]
    fn a_plan_with_a_hundred_holes_is_cut_into_outlines_without_holes() {
        let ring = |pts: Vec<(f64, f64)>| geo::LineString::from(pts);
        let holes: Vec<geo::LineString<f64>> = (0..100)
            .map(|k| {
                let x = 2.0 * k as f64 + 0.5;
                ring(vec![(x, 0.25), (x, 0.75), (x + 1.0, 0.75), (x + 1.0, 0.25)])
            })
            .collect();
        let plan = geo::Polygon::new(
            ring(vec![(0.0, 0.0), (201.0, 0.0), (201.0, 1.0), (0.0, 1.0)]),
            holes,
        );
        // Its corners, as the footprints give them to put corners back on.
        let corners: Vec<Point2> = std::iter::once(plan.exterior())
            .chain(plan.interiors())
            .flat_map(|r| r.0.iter().map(|c| Point2::new(c.x, c.y)))
            .collect();
        let outlines =
            outlines_of(&geo::MultiPolygon::new(vec![plan]), &corners).expect("outlines");
        let area: f64 = outlines.iter().map(|r| signed_area(r).abs()).sum();
        // To the grid the plan overlay rounds its cuts to (AREA_EPS of it).
        let tol = tectora_roof::predicates::AREA_EPS * 151.0;
        assert!((area - 151.0).abs() <= tol, "{area}");
        assert!(outlines.len() >= 101, "{}", outlines.len());
    }

    fn part(overhangs: &[f64]) -> RoofPart {
        RoofPart {
            height: None,
            name: "A".into(),
            edges: overhangs
                .iter()
                .enumerate()
                .map(|(i, &overhang)| EdgeDef {
                    start: Point2::new(i as f64, (i * i) as f64),
                    pitch_deg: 30.0,
                    eave_height: 3.0,
                    overhang,
                    half_hip: None,
                    breaks: Vec::new(),
                    priority: 0,
                    direction_rad: None,
                    clad: false,
                    source: None,
                    material: DEFAULT_MATERIAL,
                })
                .collect(),
        }
    }

    /// MODEL-024: a lead wall in `without_overhang` names every wall of
    /// its group, as edges of the part, turned for a part drawn the other
    /// way round; a wall of the group given no overhang is not named.
    #[test]
    fn left_out_names_every_wall_of_the_group_of_a_lead() {
        // Kernel walls 1, 2 and 4 are one wall to the kernel, lead 1.
        let roof = Roof {
            lead: vec![0, 1, 1, 3, 1, 5],
            without_overhang: vec![1],
            ..Roof::default()
        };
        let p = part(&[0.5, 0.5, 0.3, 0.5, 0.0, 0.5]);
        let w = left_out(&p, false, &roof).expect("walls are named");
        assert_eq!(w.kind, WarningKind::OverhangLeftOut);
        assert_eq!(w.edges, vec![1, 2]);
        assert_eq!(w.value, 0.5);
        // Turned round, kernel wall k is edge 5 - k: walls 1, 2, 4 are
        // edges 4, 3, 1; edge 1 has no overhang here.
        let p = part(&[0.5, 0.0, 0.5, 0.25, 0.4, 0.5]);
        let w = left_out(&p, true, &roof).expect("walls are named");
        assert_eq!(w.edges, vec![3, 4]);
        assert_eq!(w.value, 0.4);
        // Nothing left out, or only walls without an overhang: no notice.
        assert!(left_out(&p, true, &Roof::default()).is_none());
        let p = part(&[0.5, 0.0, 0.0, 0.5, 0.0, 0.5]);
        assert!(left_out(&p, false, &roof).is_none());
        // A lead out of range names nothing and does not panic.
        let stray = Roof {
            without_overhang: vec![9],
            ..Roof::default()
        };
        assert!(left_out(&p, false, &stray).is_none());
    }
}
