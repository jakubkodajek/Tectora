//! From walls to a roof: the eave outline (MODEL-002), the sweep over it
//! (MODEL-003), the faces and lines, and the self-check every result must
//! pass before it is returned (MODEL-014).

use crate::faces::{area3, outlines, plan_area};
use crate::kernel::{EdgeIn, InLine, Node, Strip, Sweep, SweepError, sweep};
use crate::predicates::{
    HEIGHT_EPS, PARALLEL_EPS, POINT_EPS, V2, same_direction, same_height, same_point, signed_area,
};
use crate::profile::{Knot, Profile};

/// One wall of the outline, from `a` to `b`, the building to its left.
#[derive(Debug, Clone, PartialEq)]
pub struct Wall {
    pub a: V2,
    pub b: V2,
    /// How far the roof reaches out beyond the wall, in plan, metres.
    pub overhang: f64,
    /// The wall's surface above its eave line (the wall line moved out by
    /// the overhang): vertical below the first knot.
    pub profile: Profile,
    /// Where this wall's surface and a parallel neighbour's come to lie in
    /// one line, this wall's ends there even if it is the flatter one
    /// (MODEL-008).
    pub yields: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LineKind {
    /// The bottom edge of a roof plane.
    Eave,
    /// The horizontal line where two roof planes close.
    Ridge,
    /// Two roof planes meeting at a corner that points outward.
    Hip,
    /// Two roof planes meeting at a corner that points inward.
    Valley,
    /// The end of a roof plane at an upright face, on the plane's left
    /// seen from outside its eave.
    VergeLeft,
    /// As `VergeLeft`, on the right.
    VergeRight,
    /// A verge that is not square to the plane's eave in plan.
    VergeOblique,
    /// A roof plane running into an upright face that rises above it.
    WallValley,
    /// The horizontal line where a plane changes its pitch.
    Break,
    /// The horizontal top of a roof plane against an upright face.
    ShedTop,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub kind: LineKind,
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// The walls whose surfaces meet in the line (`None`: a step). Where a
    /// plane meets an upright face the plane's wall comes first.
    pub walls: [Option<usize>; 2],
}

impl Line {
    pub fn length(&self) -> f64 {
        let d = [
            self.b[0] - self.a[0],
            self.b[1] - self.a[1],
            self.b[2] - self.a[2],
        ];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }
}

/// A roof plane.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// The first of the walls it belongs to ([`Roof::walls_of`]).
    pub wall: usize,
    /// Segment of the wall's profile (1 above the first knot).
    pub segment: usize,
    /// Horizontal run per metre of height (`1 / tan(pitch)`).
    pub slope: f64,
    /// Outline in space, counter-clockwise seen from above.
    pub polygon: Vec<[f64; 3]>,
    /// Sloped area, m².
    pub area: f64,
}

/// A vertical face: a gable, a wall standing above a lower plane, or a
/// step between two walls in line.
#[derive(Debug, Clone, PartialEq)]
pub struct Upright {
    pub wall: Option<usize>,
    pub polygon: Vec<[f64; 3]>,
    pub area: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Roof {
    pub faces: Vec<Face>,
    pub uprights: Vec<Upright>,
    pub lines: Vec<Line>,
    /// The eave outline, counter-clockwise.
    pub outline: Vec<V2>,
    /// For every wall the wall its faces are reported under: walls in line
    /// with one overhang and one profile are one wall to the kernel.
    pub lead: Vec<usize>,
    /// Events of the sweep.
    pub events: usize,
}

impl Roof {
    /// The walls a face of `wall` belongs to.
    pub fn walls_of(&self, wall: usize) -> impl Iterator<Item = usize> + '_ {
        self.lead
            .iter()
            .enumerate()
            .filter(move |(_, l)| **l == wall)
            .map(|(i, _)| i)
    }

    pub fn area(&self) -> f64 {
        self.faces.iter().map(|f| f.area).sum()
    }

    /// Total length of the lines of `kind`.
    pub fn length(&self, kind: LineKind) -> f64 {
        self.lines
            .iter()
            .filter(|l| l.kind == kind)
            .map(Line::length)
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RoofError {
    /// The walls are no outline the model covers; the text says why.
    Input(&'static str),
    /// The overhangs close a courtyard: not covered yet (MODEL-015).
    Courtyard,
    /// No wall carries a roof plane.
    NoPlanes,
    /// The planes never close the roof.
    Open,
    /// The sweep ran out of its event budget.
    Budget,
    /// A number left the finite range.
    NotFinite,
    /// The kernel contradicts itself.
    Internal(&'static str),
    /// The result failed the self-check: the planes cover `cover` m² of an
    /// eave outline of `outline` m².
    Unsound { cover: f64, outline: f64 },
}

impl From<SweepError> for RoofError {
    fn from(e: SweepError) -> Self {
        match e {
            SweepError::Open => RoofError::Open,
            SweepError::Budget => RoofError::Budget,
            SweepError::Internal(s) => RoofError::Internal(s),
            SweepError::NotFinite => RoofError::NotFinite,
        }
    }
}

/// Walls in line with one overhang and one profile, as one wall.
struct Group {
    lead: usize,
    a: V2,
    b: V2,
    u: V2,
    overhang: f64,
    profile: Profile,
    yields: bool,
}

fn groups(walls: &[Wall]) -> Result<(Vec<Group>, Vec<usize>), RoofError> {
    let mut real = Vec::new();
    for (i, w) in walls.iter().enumerate() {
        if !w.a.is_finite() || !w.b.is_finite() || !w.overhang.is_finite() {
            return Err(RoofError::Input("a wall is not finite"));
        }
        if w.overhang < 0.0 {
            return Err(RoofError::Input("an overhang is negative"));
        }
        if let Some(u) = (w.b - w.a).unit() {
            real.push((i, u));
        }
    }
    if real.len() < 3 {
        return Err(RoofError::Input("fewer than three walls"));
    }
    for k in 0..real.len() {
        let (i, j) = (real[k].0, real[(k + 1) % real.len()].0);
        if !same_point(walls[i].b, walls[j].a) {
            return Err(RoofError::Input("the walls do not close"));
        }
    }
    let pts: Vec<V2> = real.iter().map(|(i, _)| walls[*i].a).collect();
    if signed_area(&pts) <= POINT_EPS {
        return Err(RoofError::Input("the outline is not counter-clockwise"));
    }
    let joins = |k: usize| {
        let (h, _) = real[(k + real.len() - 1) % real.len()];
        let (i, u) = real[k];
        let (p, w) = (&walls[h], &walls[i]);
        same_direction(real[(k + real.len() - 1) % real.len()].1, u)
            && (p.overhang - w.overhang).abs() <= POINT_EPS
            && p.profile == w.profile
            && p.yields == w.yields
    };
    let Some(first) = (0..real.len()).find(|&k| !joins(k)) else {
        return Err(RoofError::Input("the walls enclose nothing"));
    };
    let mut out: Vec<Group> = Vec::new();
    let mut lead = vec![usize::MAX; walls.len()];
    for step in 0..real.len() {
        let k = (first + step) % real.len();
        let (i, u) = real[k];
        let w = &walls[i];
        match out.last_mut() {
            Some(g) if step > 0 && joins(k) => {
                g.b = w.b;
                lead[i] = g.lead;
            }
            _ => {
                lead[i] = i;
                out.push(Group {
                    lead: i,
                    a: w.a,
                    b: w.b,
                    u,
                    overhang: w.overhang,
                    profile: w.profile.clone(),
                    yields: w.yields,
                });
            }
        }
    }
    // A wall without length belongs to the wall before it.
    for i in 0..walls.len() {
        if lead[i] == usize::MAX {
            let mut j = i;
            for _ in 0..walls.len() {
                j = (j + walls.len() - 1) % walls.len();
                if lead[j] != usize::MAX {
                    lead[i] = lead[j];
                    break;
                }
            }
        }
    }
    // The straight line of a group runs from its first to its last corner.
    for g in &mut out {
        if let Some(u) = (g.b - g.a).unit() {
            g.u = u;
        }
    }
    if out.len() < 3 {
        return Err(RoofError::Input("fewer than three walls"));
    }
    Ok((out, lead))
}

/// The eave outline: the walls moved out by their overhangs, all at one
/// rate, so that a recess narrower than the overhangs closes and walls in
/// line with different overhangs are joined by a step (MODEL-002).
/// Returns the outline counter-clockwise; `Some(g)` names the group a side
/// belongs to.
fn eave_outline(groups: &[Group]) -> Result<Vec<(V2, Option<usize>)>, RoofError> {
    let m = groups.len();
    let edges: Vec<EdgeIn> = groups
        .iter()
        .map(|g| EdgeIn {
            u: -g.u,
            c: -g.u.left().dot(g.a),
            profile: Profile::new(vec![Knot {
                z: 0.0,
                slope: g.overhang,
            }])
            .unwrap_or_default(),
            yields: false,
        })
        .collect();
    let start: Vec<Node> = (0..m)
        .rev()
        .map(|g| Node {
            p: groups[g].b,
            e: g,
        })
        .collect();
    let out = sweep(edges, vec![start], 0.0, Some(1.0), InLine::Step)?;
    let mut outer: Option<&Vec<Node>> = None;
    for l in &out.front {
        let area = signed_area(&l.iter().map(|n| n.p).collect::<Vec<_>>());
        if area > 0.0 || outer.is_some() {
            return Err(RoofError::Courtyard);
        }
        outer = Some(l);
    }
    let outer = outer.ok_or(RoofError::Internal("the eave outline is empty"))?;
    let n = outer.len();
    Ok((0..n)
        .rev()
        .map(|k| {
            let e = outer[k].e;
            (outer[(k + 1) % n].p, (e < m).then_some(e))
        })
        .collect())
}

/// The roof of `walls` (counter-clockwise, closed).
pub fn roof(walls: &[Wall]) -> Result<Roof, RoofError> {
    let (groups, lead) = groups(walls)?;
    let outline = eave_outline(&groups)?;
    let n = outline.len();
    // Groups whose eave lines are one line and whose profiles are one
    // profile are one plane: one edge of the sweep, so that their surfaces
    // join into one face wherever they come to lie side by side.
    let line = |g: &Group| g.u.left().dot(g.a) - g.overhang;
    let plane: Vec<usize> = (0..groups.len())
        .map(|g| {
            (0..g)
                .find(|&h| {
                    same_direction(groups[h].u, groups[g].u)
                        && (line(&groups[h]) - line(&groups[g])).abs() <= POINT_EPS
                        && groups[h].profile == groups[g].profile
                        && groups[h].yields == groups[g].yields
                })
                .unwrap_or(g)
        })
        .collect();
    let mut lead = lead;
    for l in lead.iter_mut() {
        if let Some(g) = groups.iter().position(|g| g.lead == *l) {
            *l = groups[plane[g]].lead;
        }
    }
    // The sweep's edges: the planes on their eave lines, and the steps of
    // the outline as upright faces.
    let mut edges: Vec<EdgeIn> = groups
        .iter()
        .map(|g| EdgeIn {
            u: g.u,
            c: line(g),
            profile: g.profile.clone(),
            yields: g.yields,
        })
        .collect();
    let mut owner: Vec<Option<usize>> = groups.iter().map(|g| Some(g.lead)).collect();
    let mut nodes = Vec::new();
    for k in 0..n {
        let (p, side) = outline[k];
        let q = outline[(k + 1) % n].0;
        let e = match side {
            Some(g) => plane[g],
            None => {
                let Some(u) = (q - p).unit() else {
                    continue;
                };
                edges.push(EdgeIn {
                    u,
                    c: u.left().dot(p),
                    profile: Profile::vertical(),
                    yields: false,
                });
                owner.push(None);
                edges.len() - 1
            }
        };
        nodes.push(Node { p, e });
    }
    let z_start = nodes
        .iter()
        .filter_map(|n| edges[n.e].profile.first_knot())
        .min_by(f64::total_cmp)
        .ok_or(RoofError::NoPlanes)?;
    let out = sweep(edges, vec![nodes], z_start, None, InLine::TakeOver)?;
    let roof = assemble(
        &out,
        &owner,
        outline.iter().map(|(p, _)| *p).collect(),
        lead,
    );
    check(roof)
}

fn assemble(out: &Sweep, owner: &[Option<usize>], outline: Vec<V2>, lead: Vec<usize>) -> Roof {
    let wall_of = |e: usize| owner.get(e).copied().flatten();
    let mut roof = Roof {
        outline,
        lead,
        events: out.events,
        ..Roof::default()
    };
    // Faces: the strips of one edge and one profile segment.
    let mut keys: Vec<(usize, usize)> = out.strips.iter().map(|s| (s.edge, s.seg)).collect();
    keys.sort_unstable();
    keys.dedup();
    for (e, seg) in keys {
        let strips: Vec<&Strip> = out
            .strips
            .iter()
            .filter(|s| s.edge == e && s.seg == seg)
            .collect();
        let edge = &out.edges[e];
        let slope = edge.profile.slope_of(seg);
        for polygon in outlines(edge, &strips) {
            let area = area3(&polygon);
            match wall_of(e) {
                Some(wall) if slope > 0.0 => roof.faces.push(Face {
                    wall,
                    segment: seg,
                    slope,
                    polygon,
                    area,
                }),
                wall => roof.uprights.push(Upright {
                    wall,
                    polygon,
                    area,
                }),
            }
        }
    }
    // Lines along the paths of the front's corners.
    let mut lines: Vec<Line> = Vec::new();
    for c in &out.creases {
        if c.joint {
            continue;
        }
        let (a, b) = (&out.edges[c.first], &out.edges[c.second]);
        let (sa, sb) = (
            a.profile.slope_after(c.z0) > 0.0,
            b.profile.slope_after(c.z0) > 0.0,
        );
        let square = a.u.dot(b.u).abs() <= PARALLEL_EPS.sqrt();
        let kind = match (sa, sb, c.convex) {
            (true, true, true) => LineKind::Hip,
            (true, true, false) => LineKind::Valley,
            (false, false, _) => continue,
            (_, _, false) => LineKind::WallValley,
            _ if !square => LineKind::VergeOblique,
            // The plane comes second along the front: the line is at the
            // start of its eave, which is its left seen from outside.
            (false, true, true) => LineKind::VergeLeft,
            (true, false, true) => LineKind::VergeRight,
        };
        // With an upright face the plane's wall is named first.
        let walls = if sa || sb {
            if sa {
                [wall_of(c.first), wall_of(c.second)]
            } else {
                [wall_of(c.second), wall_of(c.first)]
            }
        } else {
            [None, None]
        };
        lines.push(Line {
            kind,
            a: [c.p0.x, c.p0.y, c.z0],
            b: [c.p1.x, c.p1.y, c.z1],
            walls,
        });
    }
    for t in &out.tops {
        let (a, b) = (&out.edges[t.a], &out.edges[t.b]);
        let (sa, sb) = (
            a.profile.slope_before(t.z) > 0.0,
            b.profile.slope_before(t.z) > 0.0,
        );
        let kind = match (sa, sb) {
            (true, true) => LineKind::Ridge,
            (false, false) => continue,
            _ => LineKind::ShedTop,
        };
        lines.push(Line {
            kind,
            a: [t.p.x, t.p.y, t.z],
            b: [t.q.x, t.q.y, t.z],
            walls: [wall_of(t.a), wall_of(t.b)],
        });
    }
    for l in &out.levels {
        let p = &out.edges[l.edge].profile;
        let kind = match (p.slope_of(l.below) > 0.0, p.slope_of(l.above) > 0.0) {
            (false, true) => LineKind::Eave,
            (true, _) => LineKind::Break,
            (false, false) => continue,
        };
        lines.push(Line {
            kind,
            a: [l.p.x, l.p.y, l.z],
            b: [l.q.x, l.q.y, l.z],
            walls: [wall_of(l.edge), None],
        });
    }
    // Where a plane ended on a parallel one that goes on at another pitch
    // the line is a break (MODEL-008).
    for c in &out.cuts {
        let (loser, winner) = (&out.edges[c.loser], &out.edges[c.winner]);
        if loser.is_step() {
            // The top of a cheek a plane passes over: the plane's lower
            // edge there, an eave on an upright face. Not where the plane
            // closes against another at this very height: there the line
            // is that ridge or shed top.
            let d = c.q - c.p;
            let len = d.len();
            if len <= POINT_EPS {
                continue;
            }
            let u = d * (1.0 / len);
            let mut closed: Vec<(f64, f64)> = out
                .tops
                .iter()
                .filter(|t| {
                    (t.a == c.winner || t.b == c.winner)
                        && same_height(t.z, c.z)
                        && u.cross(t.p - c.p).abs() <= POINT_EPS
                        && u.cross(t.q - c.p).abs() <= POINT_EPS
                })
                .map(|t| {
                    let (a, b) = (u.dot(t.p - c.p), u.dot(t.q - c.p));
                    (a.min(b).max(0.0), a.max(b).min(len))
                })
                .filter(|(a, b)| b - a > POINT_EPS)
                .collect();
            closed.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut at = 0.0;
            let mut open = Vec::new();
            for (a, b) in closed {
                if a - at > POINT_EPS {
                    open.push((at, a));
                }
                at = at.max(b);
            }
            if len - at > POINT_EPS {
                open.push((at, len));
            }
            for (a, b) in open {
                let (p, q) = (c.p + u * a, c.p + u * b);
                lines.push(Line {
                    kind: LineKind::Eave,
                    a: [p.x, p.y, c.z],
                    b: [q.x, q.y, c.z],
                    walls: [wall_of(c.winner), None],
                });
            }
        } else if loser.profile.slope_before(c.z) > 0.0 && winner.profile.slope_after(c.z) > 0.0 {
            lines.push(Line {
                kind: LineKind::Break,
                a: [c.p.x, c.p.y, c.z],
                b: [c.q.x, c.q.y, c.z],
                walls: [wall_of(c.loser), wall_of(c.winner)],
            });
        }
    }
    roof.lines = join_lines(lines);
    roof
}

/// Joins pieces of one line that follow each other straight on.
fn join_lines(mut lines: Vec<Line>) -> Vec<Line> {
    lines.retain(|l| l.length() > POINT_EPS);
    let mut out: Vec<Line> = Vec::new();
    let near = |a: [f64; 3], b: [f64; 3]| {
        (a[0] - b[0]).hypot(a[1] - b[1]) <= 4.0 * POINT_EPS
            && (a[2] - b[2]).abs() <= 4.0 * HEIGHT_EPS
    };
    'next: for l in lines {
        for o in out.iter_mut() {
            if o.kind != l.kind || o.walls != l.walls || !near(o.b, l.a) {
                continue;
            }
            let (d1, d2) = (
                [o.b[0] - o.a[0], o.b[1] - o.a[1], o.b[2] - o.a[2]],
                [l.b[0] - l.a[0], l.b[1] - l.a[1], l.b[2] - l.a[2]],
            );
            let cross = [
                d1[1] * d2[2] - d1[2] * d2[1],
                d1[2] * d2[0] - d1[0] * d2[2],
                d1[0] * d2[1] - d1[1] * d2[0],
            ];
            let c = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            if c <= 1e-9 * o.length() * l.length() + 1e-12 {
                o.b = l.b;
                continue 'next;
            }
        }
        out.push(l);
    }
    out
}

/// The self-check (MODEL-014): every number finite, every plane with a
/// positive plan area, and the planes together covering the eave outline
/// exactly once.
fn check(roof: Roof) -> Result<Roof, RoofError> {
    let finite = roof
        .faces
        .iter()
        .flat_map(|f| f.polygon.iter().flatten().chain([&f.area]))
        .chain(roof.lines.iter().flat_map(|l| l.a.iter().chain(&l.b)))
        .all(|v| v.is_finite());
    if !finite {
        return Err(RoofError::NotFinite);
    }
    let outline = signed_area(&roof.outline);
    let mut cover = 0.0;
    for f in &roof.faces {
        let a = plan_area(&f.polygon);
        if a < -POINT_EPS {
            return Err(RoofError::Unsound { cover: a, outline });
        }
        cover += a;
    }
    if (cover - outline).abs() > 1e-6 * outline.abs().max(1.0) {
        return Err(RoofError::Unsound { cover, outline });
    }
    Ok(roof)
}
