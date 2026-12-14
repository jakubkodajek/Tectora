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
    let mut knots = Vec::new();
    let first = slope(e.pitch_deg)?;
    if first > 0.0 {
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
    clad_gables(part, &roof, reversed, &mut geo);
    geo.lines.extend(roof.lines.iter().map(line_out));
    Ok(geo)
}

/// What of an upright polygon lies at or above the height `z`.
fn above(polygon: &[[f64; 3]], z: f64) -> Vec<[f64; 3]> {
    let n = polygon.len();
    let mut out = Vec::with_capacity(n + 2);
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if a[2] >= z {
            out.push(a);
        }
        if (a[2] > z && b[2] < z) || (a[2] < z && b[2] > z) {
            let t = (z - a[2]) / (b[2] - a[2]);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), z]);
        }
    }
    out
}

/// The area of an upright polygon: its plan length against its height.
fn upright_area(polygon: &[[f64; 3]]) -> f64 {
    let Some(o) = polygon.first() else { return 0.0 };
    let n = polygon.len();
    // Along the wall: towards the corner farthest from the first.
    let far = polygon.iter().fold(*o, |m, p| {
        let d = |q: &[f64; 3]| (q[0] - o[0]).hypot(q[1] - o[1]);
        if d(p) > d(&m) { *p } else { m }
    });
    let len = (far[0] - o[0]).hypot(far[1] - o[1]);
    if len.is_nan() || len <= 0.0 {
        return 0.0;
    }
    let (dx, dy) = ((far[0] - o[0]) / len, (far[1] - o[1]) / len);
    let mut twice = 0.0;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let run = |p: [f64; 3]| (p[0] - o[0]) * dx + (p[1] - o[1]) * dy;
        twice += run(a) * b[2] - run(b) * a[2];
    }
    twice.abs() / 2.0
}

/// Books the clad gables of a building standing alone (MODEL-022): what
/// of each stands over its eave line up to the roof, with the first clad
/// wall of the gable.
fn clad_gables(part: &RoofPart, roof: &Roof, reversed: bool, geo: &mut RoofGeometry) {
    let n = part.edges.len();
    let edge_of = |k: usize| if reversed { n - 1 - k } else { k };
    let is_clad_gable = |k: usize| {
        part.edges
            .get(edge_of(k))
            .is_some_and(|e| e.clad && (e.pitch_deg - 90.0).abs() <= GABLE_EPS)
    };
    for u in &roof.uprights {
        let Some(w) = u.wall else { continue };
        // Gable walls that are one gable are reported under one of them.
        let Some(k) = std::iter::once(w)
            .chain((0..n).filter(|&k| roof.lead.get(k) == Some(&w)))
            .find(|&k| is_clad_gable(k))
        else {
            continue;
        };
        let edge = edge_of(k);
        // The gable is clad from its own eave height up.
        let polygon = above(&u.polygon, part.edges[edge].eave_height);
        let area = upright_area(&polygon);
        if !(area.is_finite() && area > MARKER_EPS * MARKER_EPS) {
            continue;
        }
        let material = part.edges[edge].material;
        geo.clad_area += area;
        crate::result::add_material_area(&mut geo.clad_materials, material, area);
        match geo.clad_faces.iter_mut().find(|c| c.edge == edge) {
            Some(c) => {
                c.area += area;
                c.pieces.push(polygon);
            }
            None => geo.clad_faces.push(crate::result::CladFace {
                edge,
                material,
                pieces: vec![polygon],
                area,
            }),
        }
    }
}

/// The roofs of several buildings as one (MODEL-018): every face as the
/// convex pieces of it that stay, every line where no other building hides
/// it, and the lines where two buildings meet with the first of the two.
/// A dormer's open chain of walls closed `reach` metres behind it: its
/// first and last walls run back that far and a gable joins them
/// (MODEL-020). A wall without length in the chain only gives a cheek its
/// direction.
fn dormer_part(d: &Dormer, reach: f64) -> Result<RoofPart, OwnError> {
    let n = d.edges.len();
    if n < 2 {
        return Err(OwnError::NotCovered("a dormer with fewer than two walls"));
    }
    let end_of = |i: usize| d.edges.get(i + 1).map_or(d.end, |e| e.start);
    let direction = |i: usize| -> Option<Point2> {
        let (s, e) = (d.edges[i].start, end_of(i));
        let (dx, dy) = (e.x - s.x, e.y - s.y);
        let len = dx.hypot(dy);
        if len > MARKER_EPS {
            Some(Point2::new(dx / len, dy / len))
        } else {
            let a = d.edges[i].direction_rad?;
            Some(Point2::new(a.cos(), a.sin()))
        }
    };
    let (Some(first_dir), Some(last_dir)) = (direction(0), direction(n - 1)) else {
        return Err(OwnError::NotCovered("a dormer cheek without a direction"));
    };
    let mut edges: Vec<EdgeDef> = Vec::with_capacity(n + 1);
    let mut first = d.edges[0].clone();
    let e0 = end_of(0);
    first.start = Point2::new(e0.x - first_dir.x * reach, e0.y - first_dir.y * reach);
    edges.push(first);
    for i in 1..n - 1 {
        let (s, e) = (d.edges[i].start, end_of(i));
        if (s.x - e.x).hypot(s.y - e.y) > MARKER_EPS {
            edges.push(d.edges[i].clone());
        }
    }
    let last = d.edges[n - 1].clone();
    let back = Point2::new(
        last.start.x + last_dir.x * reach,
        last.start.y + last_dir.y * reach,
    );
    edges.push(last);
    let mut gable = d.edges[0].clone();
    gable.start = back;
    gable.pitch_deg = crate::model::GABLE_PITCH_DEG.ceil();
    gable.overhang = 0.0;
    gable.half_hip = None;
    gable.breaks = Vec::new();
    gable.priority = 0;
    gable.clad = false;
    edges.push(gable);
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

/// The plane a dormer stands on and, on a host wall with more than one
/// plane, the stretch of plan that plane has: `lo <= n . p + c <= hi`.
struct Host {
    part: usize,
    plane: [f64; 3],
    stretch: Option<([f64; 3], f64, f64)>,
}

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
    let near = |p: Point2, q: Point2| (p.x - q.x).hypot(p.y - q.y) <= 1e-6;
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
    if nz.abs() <= 1e-12 {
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
    let reach = parts
        .iter()
        .flat_map(|p| p.edges.iter())
        .chain(project.dormers.iter().flat_map(|d| d.edges.iter()))
        .fold(0.0f64, |m, e| m.max(e.start.x.abs()).max(e.start.y.abs()))
        * 4.0
        + 10.0;
    let bare = if project.dormers.is_empty() {
        None
    } else {
        Some(tectora_roof::join(&buildings).map_err(OwnError::Roof)?)
    };
    let mut dormer_walls = Vec::with_capacity(project.dormers.len());
    let mut dormer_roofs = Vec::with_capacity(project.dormers.len());
    let mut dormer_hosts: Vec<Host> = Vec::with_capacity(project.dormers.len());
    for d in &project.dormers {
        let part = dormer_part(d, reach)?;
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
                            (s.x + e.x) / 2.0 - (e.y - s.y) / len * 1e-3,
                            (s.y + e.y) / 2.0 + (e.x - s.x) / len * 1e-3,
                        )
                    })
                });
                seed.and_then(|seed| {
                    bare.iter().flat_map(|j| j.pieces.iter()).find_map(|p| {
                        inside_plan(&p.polygon, seed)
                            .then(|| {
                                piece_plane(&p.polygon).map(|plane| Host {
                                    part: p.part,
                                    plane,
                                    stretch: None,
                                })
                            })
                            .flatten()
                    })
                })
            }
        };
        let Some(host) = host else {
            return Err(OwnError::NotCovered(
                "a dormer without one roof plane under it",
            ));
        };
        let (w, _) = kernel_walls(&part)?;
        dormer_roofs.push(kernel_roof(&w)?);
        dormer_walls.push(w);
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
    let join = |count: usize, blocks: &[Block<'_>]| {
        tectora_roof::join_all(&buildings, &dormers[..count], blocks).map_err(|e| match e {
            RoofError::NotCovered(what) => OwnError::NotCovered(what),
            e => OwnError::Roof(e),
        })
    };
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
    // What the objects took off every face of a building, to book as
    // deducted once the faces exist.
    let mut lost = Shares::new();
    let mut book = |out: &mut Vec<RoofGeometry>, kind: OpeningKind, took: &Shares| {
        let mut per_part = vec![(0.0, 0.0); parts.len()];
        for (&(part, face), &(area, plan)) in took {
            if area > 0.0 {
                per_part[part].0 += area;
                per_part[part].1 += plan;
                lost.entry((part, face)).or_default().0 += area;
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
    let mut before = sums(&join(0, &[])?);
    for d in 0..dormers.len() {
        let after = sums(&join(d + 1, &[])?);
        let took: Shares = before
            .iter()
            .map(|(key, b)| {
                let a = after.get(key).copied().unwrap_or_default();
                (*key, (b.0 - a.0, b.1 - a.1))
            })
            .collect();
        book(&mut out, OpeningKind::Dormer, &took);
        before = after;
    }
    let joined = join(dormers.len(), &blocks)?;
    for (k, b) in blocks.iter().enumerate() {
        let mut took = Shares::new();
        for t in joined
            .taken
            .iter()
            .filter(|t| t.block == k && t.part < parts.len())
        {
            let s = took.entry((t.part, t.face)).or_default();
            s.0 += t.area;
            s.1 += t.plan_area;
        }
        let kind = match b.kind {
            BlockKind::Chimney => OpeningKind::Chimney,
            BlockKind::Opening => OpeningKind::Hole,
        };
        book(&mut out, kind, &took);
    }
    // The face of its building every piece becomes.
    let mut face_of = Vec::with_capacity(joined.pieces.len());
    // The building a part of the joined roof is reported with: a dormer
    // with the one it stands on.
    let home = |part: usize| {
        part.checked_sub(parts.len())
            .map_or(part, |d| dormer_hosts[d].part)
    };
    for p in &joined.pieces {
        face_of.push(out[home(p.part)].faces.len());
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
            let f = &dormer_roofs[d].faces[p.face];
            let edges = &project.dormers[d].edges;
            out[home(p.part)].faces.push(RoofFace {
                edge: usize::MAX,
                pitch_deg: (1.0 / f.slope).atan().to_degrees(),
                polygon: p.polygon.clone(),
                area: p.area,
                deducted: 0.0,
                // The dormer's roof belongs to its front wall, the middle
                // one of its chain.
                material: edges
                    .get(edges.len() / 2)
                    .map_or(crate::model::DEFAULT_MATERIAL, |e| e.material),
            });
            continue;
        }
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
        out[home(l.part)].lines.push(line_out(&l.line));
    }
    // What the objects took is deducted on the first piece left of the
    // face it was taken from; of a face with nothing left, on the first
    // face of its building.
    for (&(part, face), &(area, _)) in &lost {
        let at = joined
            .pieces
            .iter()
            .position(|p| p.part == part && p.face == face)
            .map_or(0, |i| face_of[i]);
        if let Some(f) = out[part].faces.get_mut(at) {
            f.deducted += area;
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
    let boxed = |outline: &[V2]| {
        outline.iter().fold(
            (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ),
            |b, p| (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y)),
        )
    };
    let boxes: Vec<_> = roofs.iter().map(|r| boxed(&r.outline)).collect();
    let dormer_boxes: Vec<_> = dormer_roofs.iter().map(|r| boxed(&r.outline)).collect();
    for (k, part) in parts.iter().enumerate() {
        let mut geo = RoofGeometry::default();
        clad_gables(part, &roofs[k], walls[k].1, &mut geo);
        if geo.clad_faces.is_empty() {
            continue;
        }
        let met = geo
            .clad_faces
            .iter()
            .flat_map(|c| c.pieces.iter().flatten())
            .any(|c| {
                boxes
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != k)
                    .map(|(_, b)| b)
                    .chain(&dormer_boxes)
                    .any(|b| {
                        c[0] >= b.0 - MARKER_EPS
                            && c[0] <= b.2 + MARKER_EPS
                            && c[1] >= b.1 - MARKER_EPS
                            && c[1] <= b.3 + MARKER_EPS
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
    Ok(())
}

/// The roof of a project the own core covers ([`covers`]).
pub fn generate_project(project: &Project) -> Result<Vec<RoofGeometry>, OwnError> {
    covers(project)?;
    if project.validate().is_err() {
        return Err(OwnError::NotCovered("a project that is not valid"));
    }
    // A tower's shaft is cut out like a chimney (MODEL-019).
    let shafted = crate::calc::with_tower_shafts(project);
    let project: &Project = &shafted;
    let plain = project.dormers.is_empty()
        && project.chimneys.is_empty()
        && project.windows.is_empty()
        && project.roof_openings.is_empty();
    if project.parts.len() == 1 && plain {
        return project.parts.iter().map(generate_part).collect();
    }
    generate_joined(project)
}
