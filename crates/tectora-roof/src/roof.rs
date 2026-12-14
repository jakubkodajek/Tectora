//! From walls to a roof: the eave outline (MODEL-002), the sweep over it
//! (MODEL-003), the faces and lines, and the self-check every result must
//! pass before it is returned (MODEL-014).

use crate::faces::{area3, outlines, plan_area};
use crate::kernel::{EdgeIn, InLine, Node, Strip, Sweep, SweepError, sweep};
use crate::overlap::{Half, common};
use crate::predicates::{
    HEIGHT_EPS, PARALLEL_EPS, POINT_EPS, SEAM_EPS, V2, meet, same_direction, same_height,
    same_point, signed_area,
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
    /// Below its eave this wall stands on the wall line, and its overhang
    /// juts out above whatever lower roof runs into it (MODEL-017). Set
    /// for a wall that carries a roof plane from its eave; not for a
    /// gable, whose overhang is the verge of the planes beside it.
    pub eave_wall: bool,
    /// The way a wall without length (`a == b`) runs: its plane starts
    /// from the point and rises to the left of this direction (MODEL-021).
    /// `None` on such a wall: it is no wall.
    pub direction: Option<V2>,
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
    /// The horizontal line where the roofs of two buildings meet and both
    /// rise away from it (MODEL-018).
    Gutter,
    /// A roof plane ending at its top on the wall of another building.
    WallFront,
    /// A roof plane ending at its bottom on the wall of another building:
    /// the water runs to the wall.
    WallRear,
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
    /// The plan area that lies under the overhang of a higher eave and is
    /// roofed twice: by the lower roof and by that overhang (MODEL-017).
    pub under_overhangs: f64,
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
    /// Outside the model, by name (MODEL-015).
    NotCovered(&'static str),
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
            SweepError::Reach => RoofError::NotCovered(
                "the overhang of a higher eave reaches over the roof in front of it",
            ),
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
    eave_wall: bool,
    /// Stands on its wall line until its eave (MODEL-017).
    back: bool,
    /// The end (`false`: its start) where it stands on its eave line all
    /// the same, as the verge of the lower roof round that corner.
    fore: Option<bool>,
    /// A wall without length (MODEL-021).
    point: bool,
}

/// What a side of the outline the sweep starts from belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Wall(usize),
    /// The part of a wall that stands back which is on its eave line.
    Fore(usize),
    Step,
}

const MIXED: &str = "a higher eave with an overhang between an inside corner and a lower roof round an outside corner";

fn groups(walls: &[Wall]) -> Result<(Vec<Group>, Vec<usize>), RoofError> {
    let mut real = Vec::new();
    for (i, w) in walls.iter().enumerate() {
        if !w.a.is_finite() || !w.b.is_finite() || !w.overhang.is_finite() {
            return Err(RoofError::Input("a wall is not finite"));
        }
        if w.overhang < 0.0 {
            return Err(RoofError::Input("an overhang is negative"));
        }
        let pointed = w.direction.filter(|d| d.is_finite()).and_then(|d| d.unit());
        if let Some(u) = (w.b - w.a).unit().or(pointed) {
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
            && p.eave_wall == w.eave_wall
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
                    eave_wall: w.eave_wall,
                    back: false,
                    fore: None,
                    point: false,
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
        } else {
            g.point = true;
        }
    }
    if out.len() < 3 {
        return Err(RoofError::Input("fewer than three walls"));
    }
    Ok((out, lead))
}

/// Marks the walls that stand on their wall lines until their eaves
/// (MODEL-017): eave walls with an overhang whose eave is above the lowest
/// one and that have an inside corner at an end, where a lower roof runs
/// into them.
fn stand_back(groups: &mut [Group]) {
    let m = groups.len();
    let lowest = groups
        .iter()
        .filter_map(|g| g.profile.first_knot())
        .fold(f64::INFINITY, f64::min);
    // The turn at the start of group `k`: negative at an inside corner.
    let turn = |k: usize| groups[(k + m - 1) % m].u.cross(groups[k].u);
    let mut marks = vec![(false, None); m];
    for k in 0..m {
        let g = &groups[k];
        let Some(z) = g.profile.first_knot() else {
            continue;
        };
        if !g.eave_wall
            || g.point
            || g.overhang <= POINT_EPS
            || z <= lowest + HEIGHT_EPS
            || g.profile.delayed(g.overhang).is_none()
        {
            continue;
        }
        let ends = [
            (false, turn(k), (k + m - 1) % m),
            (true, turn((k + 1) % m), (k + 1) % m),
        ];
        if !ends.iter().any(|(_, t, _)| *t < -PARALLEL_EPS) {
            continue;
        }
        // Round an outside corner the plane beside it meets this wall's
        // plane from its eave line on: there the wall stands forward.
        let fore = ends.iter().find_map(|&(end, t, other)| {
            (t > PARALLEL_EPS && groups[other].profile.first_knot().is_some()).then_some(end)
        });
        marks[k] = (true, fore);
    }
    for (g, (back, fore)) in groups.iter_mut().zip(marks) {
        g.back = back;
        g.fore = fore;
    }
}

/// Puts the part of group `w` beside its outside corner on its eave line
/// (MODEL-017): from the corner as far as the lower roof round it comes by
/// the height of this wall's eave, and half the rest of the wall on. Where
/// the part ends an upright step leads back to the wall line.
fn stand_fore(
    outline: &mut Vec<(V2, Side)>,
    groups: &[Group],
    w: usize,
    at_end: bool,
) -> Result<(), RoofError> {
    let (m, len) = (groups.len(), outline.len());
    let other = if at_end { (w + 1) % m } else { (w + m - 1) % m };
    let Some(k) = (0..len).find(|&k| {
        let beside = if at_end {
            (k + 1) % len
        } else {
            (k + len - 1) % len
        };
        outline[k].1 == Side::Wall(w) && outline[beside].1 == Side::Wall(other)
    }) else {
        return Err(RoofError::NotCovered(MIXED));
    };
    let (g, o) = (&groups[w], &groups[other]);
    let (n, no) = (g.u.left(), o.u.left());
    let wall = n.dot(g.a);
    let eave = wall - g.overhang;
    let (corner, far) = if at_end {
        (outline[(k + 1) % len].0, outline[k].0)
    } else {
        (outline[k].0, outline[(k + 1) % len].0)
    };
    let (_, z, _) = g
        .profile
        .delayed(g.overhang)
        .ok_or(RoofError::NotCovered(MIXED))?;
    let reach = (no.dot(o.a) - o.overhang + o.profile.offset(z)).max(no.dot(corner));
    let end = no.dot(far);
    if end - reach <= 64.0 * POINT_EPS {
        return Err(RoofError::NotCovered(MIXED));
    }
    let split = 0.5 * (reach + end);
    let (Some(c), Some(a), Some(b)) = (
        meet(no, no.dot(corner), n, eave),
        meet(no, split, n, eave),
        meet(no, split, n, wall),
    ) else {
        return Err(RoofError::NotCovered(MIXED));
    };
    let mut out = Vec::with_capacity(len + 2);
    for (i, &(p, side)) in outline.iter().enumerate() {
        if at_end {
            if i == (k + 1) % len {
                out.push((c, side));
            } else {
                out.push((p, side));
            }
            if i == k {
                out.push((b, Side::Step));
                out.push((a, Side::Fore(w)));
            }
        } else if i == k {
            out.push((c, Side::Fore(w)));
            out.push((a, Side::Step));
            out.push((b, Side::Wall(w)));
        } else {
            out.push((p, side));
        }
    }
    *outline = out;
    Ok(())
}

/// The eave outline: the walls moved out by their overhangs, all at one
/// rate, so that a recess narrower than the overhangs closes and walls in
/// line with different overhangs are joined by a step (MODEL-002).
/// Returns the outline counter-clockwise; `Some(g)` names the group a side
/// belongs to.
fn eave_outline(groups: &[Group], low: bool) -> Result<Vec<(V2, Option<usize>)>, RoofError> {
    let m = groups.len();
    let edges: Vec<EdgeIn> = groups
        .iter()
        .map(|g| EdgeIn {
            u: -g.u,
            c: -g.u.left().dot(g.a),
            profile: Profile::new(vec![Knot {
                z: 0.0,
                slope: if low && g.back { 0.0 } else { g.overhang },
            }])
            .unwrap_or_default(),
            yields: false,
            joins: None,
            point: g.point,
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
    let (mut groups, lead) = groups(walls)?;
    stand_back(&mut groups);
    let eaves = eave_outline(&groups, false)?;
    // The outline the sweep starts from: the eave outline, with the walls
    // that stand back on their wall lines.
    let low = if groups.iter().any(|g| g.back) {
        eave_outline(&groups, true)?
    } else {
        eaves.clone()
    };
    let mut outline: Vec<(V2, Side)> = low
        .into_iter()
        .map(|(p, g)| (p, g.map_or(Side::Step, Side::Wall)))
        .collect();
    for w in 0..groups.len() {
        if let Some(at_end) = groups[w].fore {
            stand_fore(&mut outline, &groups, w, at_end)?;
        }
    }
    // Groups whose eave lines are one line and whose profiles are one
    // profile are one plane: one edge of the sweep, so that their surfaces
    // join into one face wherever they come to lie side by side.
    let plane: Vec<usize> = (0..groups.len())
        .map(|g| {
            (0..g)
                .find(|&h| {
                    !groups[h].point
                        && !groups[g].point
                        && same_direction(groups[h].u, groups[g].u)
                        && (line(&groups[h]) - line(&groups[g])).abs() <= POINT_EPS
                        && groups[h].profile == groups[g].profile
                        && groups[h].yields == groups[g].yields
                        && groups[h].back == groups[g].back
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
    let eaves: Vec<V2> = eaves.iter().map(|(p, _)| *p).collect();
    // The roof with every overhang in its place: where a wall stood back
    // it comes forward to its eave line at its eave.
    let over = layer(&groups, &plane, &outline, false)?;
    if !groups.iter().any(|g| g.back) {
        let mut roof = Roof {
            outline: eaves,
            lead,
            events: over.out.events,
            ..Roof::default()
        };
        assemble(&mut roof, &over, None);
        roof.lines = join_lines(std::mem::take(&mut roof.lines));
        without_seams(&mut roof);
        return check(roof, over.area);
    }
    // The roof below those overhangs: there the walls stand on their wall
    // lines until their planes reach them, and what is lower runs under
    // the overhang to the wall (MODEL-017). Each sweep is checked whole;
    // the roof takes the planes of those walls from the first up to their
    // wall lines and everything else from the second.
    let under = layer(&groups, &plane, &outline, true)?;
    // Up to its wall line the plane of such a wall may end only as it does
    // in both sweeps, or in a valley with a roof that comes up from under
    // its overhang. A plane that would close it from the side has no wall
    // under that overhang to stand on.
    let closes = |l: &Layer| -> Vec<(usize, usize)> {
        let planes = |a: usize, b: usize, z: f64| {
            let up = |e: usize| l.out.edges[e].profile.slope_after(z) > 0.0;
            let low = |e: usize| {
                l.reach
                    .get(e)
                    .copied()
                    .flatten()
                    .is_some_and(|r| z < r - HEIGHT_EPS)
            };
            (up(a) && up(b) && (low(a) || low(b))).then_some((a.min(b), a.max(b)))
        };
        l.out
            .creases
            .iter()
            .filter(|c| c.convex && !c.joint)
            .filter_map(|c| planes(c.first, c.second, c.z0))
            .chain(
                l.out
                    .tops
                    .iter()
                    .filter_map(|t| planes(t.a, t.b, t.z - 2.0 * HEIGHT_EPS)),
            )
            .collect()
    };
    let shared = closes(&under);
    if closes(&over).iter().any(|pair| !shared.contains(pair)) {
        return Err(RoofError::NotCovered(ENDS));
    }
    for l in [&over, &under] {
        let mut whole = Roof::default();
        assemble(&mut whole, l, None);
        check(whole, l.area)?;
    }
    let mut roof = Roof {
        outline: eaves,
        lead,
        events: over.out.events + under.out.events,
        ..Roof::default()
    };
    assemble(&mut roof, &under, Some(true));
    let below = roof.faces.len();
    assemble(&mut roof, &over, Some(false));
    // The two parts of such a plane are one face: they meet along the
    // whole of its wall line.
    for g in groups.iter().filter(|g| g.back) {
        let Some((_, z, _)) = g.profile.delayed(g.overhang) else {
            continue;
        };
        let seam = |faces: &[Face]| -> f64 {
            faces
                .iter()
                .filter(|f| roof.lead.get(g.lead) == Some(&f.wall))
                .map(|f| {
                    let n = f.polygon.len();
                    (0..n)
                        .map(|i| (f.polygon[i], f.polygon[(i + 1) % n]))
                        .filter(|(a, b)| same_height(a[2], z) && same_height(b[2], z))
                        .map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1]))
                        .sum::<f64>()
                })
                .sum()
        };
        let (lower, upper) = (seam(&roof.faces[below..]), seam(&roof.faces[..below]));
        if (lower - upper).abs() > 1e-6 * lower.abs().max(1.0) {
            return Err(RoofError::NotCovered(ENDS));
        }
    }
    roof.lines = join_lines(std::mem::take(&mut roof.lines));
    without_seams(&mut roof);
    roof.under_overhangs = together(&roof.faces, below, &roof.outline)?;
    let cover: f64 = roof.faces.iter().map(|f| plan_area(&f.polygon)).sum();
    check(roof, cover)
}

const ENDS: &str = "the overhang of a higher eave ends above a lower roof";

/// MODEL-017: checks the roof put together from two sweeps and returns the
/// plan area that is roofed twice. `faces[..below]` are the roof under the
/// overhangs, the rest the planes of the overhangs up to their wall lines.
/// Every face lies within the eave outline, together they cover all of it,
/// and where two lie over each other one is an overhang and it is above
/// the other. Anything else is an overhang the model cannot place.
fn together(faces: &[Face], below: usize, outline: &[V2]) -> Result<f64, RoofError> {
    let whole = signed_area(outline);
    let tol = 1e-6 * whole.abs().max(1.0);
    let plans: Vec<Vec<V2>> = faces
        .iter()
        .map(|f| f.polygon.iter().map(|p| V2::new(p[0], p[1])).collect())
        .collect();
    let boxes: Vec<[f64; 4]> = plans
        .iter()
        .map(|p| {
            p.iter().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)],
            )
        })
        .collect();
    // The height of a face over a point, as `z = n·p + c`.
    let height = |f: &Face| -> Option<(V2, f64)> {
        let n = f.polygon.len();
        let mut s = [0.0f64; 3];
        for i in 0..n {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % n]);
            s[0] += (a[1] - b[1]) * (a[2] + b[2]);
            s[1] += (a[2] - b[2]) * (a[0] + b[0]);
            s[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let p = f.polygon.first()?;
        (s[2].abs() > f64::MIN_POSITIVE).then(|| {
            let g = V2::new(-s[0] / s[2], -s[1] / s[2]);
            (g, p[2] - g.dot(V2::new(p[0], p[1])))
        })
    };
    let mut cover = 0.0;
    for p in &plans {
        let a = signed_area(p);
        if (common(p, outline, None) - a).abs() > tol {
            return Err(RoofError::NotCovered(ENDS));
        }
        cover += a;
    }
    let mut twice = 0.0;
    for i in 0..faces.len() {
        for j in i + 1..faces.len() {
            let (a, b) = (boxes[i], boxes[j]);
            if a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                continue;
            }
            let shared = common(&plans[i], &plans[j], None);
            twice += shared;
            if shared.abs() <= tol * 1e-2 {
                continue;
            }
            // Only an overhang lies over another face, and above it.
            let (Some(lower), Some(upper)) = (height(&faces[i]), height(&faces[j])) else {
                return Err(RoofError::NotCovered(ENDS));
            };
            let above = Half {
                n: upper.0 - lower.0,
                c: lower.1 - upper.1 - 16.0 * POINT_EPS,
            };
            if !(i < below && j >= below)
                || (common(&plans[i], &plans[j], Some(above)) - shared).abs() > tol * 1e-2
            {
                return Err(RoofError::NotCovered(ENDS));
            }
        }
    }
    if (cover - twice - whole).abs() > tol {
        return Err(RoofError::NotCovered(ENDS));
    }
    Ok(twice)
}

fn line(g: &Group) -> f64 {
    g.u.left().dot(g.a) - g.overhang
}

/// One sweep of the roof and what its edges are.
struct Layer {
    out: Sweep,
    owner: Vec<Option<usize>>,
    /// For the edges of the walls that stand back: the height at which
    /// their planes reach their wall lines.
    reach: Vec<Option<f64>>,
    /// Segments of a wall's profile below the first one of its edge.
    shift: Vec<usize>,
    /// The plan area the sweep covers.
    area: f64,
}

/// Sweeps the roof from `outline`. The walls that stand back come forward
/// to their eave lines at their eaves; with `under` they stay on their
/// wall lines instead until their planes reach them.
fn layer(
    groups: &[Group],
    plane: &[usize],
    outline: &[(V2, Side)],
    under: bool,
) -> Result<Layer, RoofError> {
    let n = outline.len();
    let mut reach = vec![None; groups.len()];
    let mut shift = vec![0; groups.len()];
    // The sweep's edges: the planes on their eave lines, and the steps of
    // the outline as upright faces.
    let mut edges = Vec::with_capacity(groups.len());
    for (i, g) in groups.iter().enumerate() {
        let (mut c, mut profile) = (line(g), g.profile.clone());
        if g.back {
            let (delayed, z, below) = g
                .profile
                .delayed(g.overhang)
                .ok_or(RoofError::Internal("a wall stands back without a plane"))?;
            reach[i] = Some(z);
            if under {
                c += g.overhang;
                profile = delayed;
                shift[i] = below;
            } else {
                profile = profile.set_back(g.overhang);
            }
        }
        edges.push(EdgeIn {
            u: g.u,
            c,
            profile,
            yields: g.yields,
            joins: None,
            point: g.point,
        });
    }
    let mut owner: Vec<Option<usize>> = groups.iter().map(|g| Some(g.lead)).collect();
    // The parts on their eave lines: edges of their own until the wall
    // behind them is in line with them and the two are one plane.
    let mut fore: Vec<Option<usize>> = vec![None; groups.len()];
    for w in 0..groups.len() {
        if groups[w].fore.is_some() && fore[plane[w]].is_none() {
            let g = &groups[plane[w]];
            edges.push(EdgeIn {
                u: g.u,
                c: line(g),
                profile: g.profile.clone(),
                yields: g.yields,
                joins: None,
                point: false,
            });
            owner.push(Some(g.lead));
            reach.push(reach[plane[w]]);
            shift.push(0);
            fore[plane[w]] = Some(edges.len() - 1);
            edges[plane[w]].joins = fore[plane[w]];
        }
    }
    let mut ends = Vec::new();
    let mut nodes = Vec::new();
    for k in 0..n {
        let (p, side) = outline[k];
        let q = outline[(k + 1) % n].0;
        let e = match side {
            Side::Wall(g) => plane[g],
            Side::Fore(g) => {
                fore[plane[g]].ok_or(RoofError::Internal("a part without its edge"))?
            }
            Side::Step => {
                let Some(u) = (q - p).unit() else {
                    continue;
                };
                edges.push(EdgeIn {
                    u,
                    c: u.left().dot(p),
                    profile: Profile::vertical(),
                    yields: false,
                    joins: None,
                    point: false,
                });
                owner.push(None);
                let before = outline[(k + n - 1) % n].1;
                let after = outline[(k + 1) % n].1;
                for side in [before, after] {
                    if let Side::Fore(g) = side {
                        ends.push((edges.len() - 1, [fore[plane[g]], Some(plane[g])]));
                    }
                }
                edges.len() - 1
            }
        };
        if same_point(p, q) && !matches!(side, Side::Step) {
            // A wall whose side is a point in the outline (MODEL-021).
            edges[e].point = true;
        }
        nodes.push(Node { p, e });
    }
    let z_start = nodes
        .iter()
        .filter_map(|n| edges[n.e].profile.first_knot())
        .min_by(f64::total_cmp)
        .ok_or(RoofError::NoPlanes)?;
    let out = sweep(edges, vec![nodes], z_start, None, InLine::TakeOver)?;
    // The step at the end of such a part is no wall: a roof that runs into
    // it is outside the model.
    let end = |e: usize| {
        ends.iter()
            .find(|(step, _)| *step == e)
            .map(|(_, own)| *own)
    };
    let met = |a: usize, b: usize, z: f64| {
        [(a, b), (b, a)].iter().any(|&(step, other)| {
            end(step).is_some_and(|own| {
                !own.contains(&Some(other)) && out.edges[other].profile.slope_after(z) > 0.0
            })
        })
    };
    if out.creases.iter().any(|c| met(c.first, c.second, c.z0))
        || out
            .tops
            .iter()
            .any(|t| met(t.a, t.b, t.z - 2.0 * HEIGHT_EPS))
        || out
            .cuts
            .iter()
            .any(|c| end(c.loser).is_some() || end(c.winner).is_some())
    {
        return Err(RoofError::NotCovered(
            "a roof runs into the end of a higher eave's overhang",
        ));
    }
    let area = signed_area(&outline.iter().map(|(p, _)| *p).collect::<Vec<_>>()) + out.reopened;
    Ok(Layer {
        out,
        owner,
        reach,
        shift,
        area,
    })
}

/// The part of `poly` at or above `z` (`above`), or at or below it.
fn cut_at(poly: &[[f64; 3]], z: f64, above: bool) -> Vec<[f64; 3]> {
    let inside = |p: &[f64; 3]| if above { p[2] >= z } else { p[2] <= z };
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if inside(&a) {
            out.push(a);
        }
        if inside(&a) != inside(&b) {
            let t = (z - a[2]) / (b[2] - a[2]);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, z]);
        }
    }
    out
}

/// Adds what `layer` gives to `roof`. `part` chooses: `None` everything;
/// `Some(true)` everything but the planes of the walls that stand back
/// below the heights at which they reach their wall lines; `Some(false)`
/// those planes up to those heights and nothing else.
fn assemble(roof: &mut Roof, layer: &Layer, part: Option<bool>) {
    let (out, owner) = (&layer.out, &layer.owner);
    let wall_of = |e: usize| owner.get(e).copied().flatten();
    let reach = |e: usize| layer.reach.get(e).copied().flatten();
    // Whether something at height `z` on the planes `planes` belongs to
    // the part, and the height it is cut at.
    let keeps = |planes: &[usize], z: f64| -> bool {
        let at = planes.iter().filter_map(|&e| reach(e)).reduce(f64::max);
        match (part, at) {
            (None, _) | (Some(true), None) => true,
            (Some(false), None) => false,
            (Some(true), Some(at)) => z > at + HEIGHT_EPS,
            (Some(false), Some(at)) => z <= at + HEIGHT_EPS,
        }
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
            let sloped = slope > 0.0 && wall_of(e).is_some();
            let polygon = match (part, reach(e)) {
                (None, _) | (Some(true), None) => polygon,
                (Some(above), Some(z)) if sloped => cut_at(&polygon, z, above),
                (Some(true), Some(_)) => polygon,
                (Some(false), _) => continue,
            };
            let area = area3(&polygon);
            if polygon.len() < 3 || area <= POINT_EPS * POINT_EPS {
                continue;
            }
            match wall_of(e) {
                Some(wall) if slope > 0.0 => roof.faces.push(Face {
                    wall,
                    segment: seg + layer.shift.get(e).copied().unwrap_or(0),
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
        // The planes of walls that stand back are taken up to the height
        // at which they reach their wall lines, or from there on.
        let planes: Vec<usize> = [(sa, c.first), (sb, c.second)]
            .iter()
            .filter(|(s, _)| *s)
            .map(|(_, e)| *e)
            .collect();
        let (mut a, mut b) = ([c.p0.x, c.p0.y, c.z0], [c.p1.x, c.p1.y, c.z1]);
        match (
            part,
            planes.iter().filter_map(|&e| reach(e)).reduce(f64::max),
        ) {
            (None, _) | (Some(true), None) => {}
            (Some(false), None) => continue,
            (Some(above), Some(z)) => {
                let cut = cut_at(&[a, b], z, above);
                let (Some(&p), Some(&q)) = (cut.first(), cut.get(1)) else {
                    continue;
                };
                // The piece keeps the way the line runs.
                (a, b) = if (p[2] <= q[2]) == (a[2] <= b[2]) {
                    (p, q)
                } else {
                    (q, p)
                };
            }
        }
        lines.push(Line { kind, a, b, walls });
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
        let planes: Vec<usize> = [(sa, t.a), (sb, t.b)]
            .iter()
            .filter(|(s, _)| *s)
            .map(|(_, e)| *e)
            .collect();
        if !keeps(&planes, t.z) {
            continue;
        }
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
        if !keeps(&[l.edge], l.z) {
            continue;
        }
        lines.push(Line {
            kind,
            a: [l.p.x, l.p.y, l.z],
            b: [l.q.x, l.q.y, l.z],
            walls: [wall_of(l.edge), None],
        });
    }
    // Where a plane ended on a parallel one that goes on at another pitch
    // the line is a break (MODEL-008).
    let mut over: Vec<Line> = Vec::new();
    for c in &out.cuts {
        let (loser, winner) = (&out.edges[c.loser], &out.edges[c.winner]);
        let planes: Vec<usize> = [
            (loser.profile.slope_before(c.z) > 0.0, c.loser),
            (winner.profile.slope_after(c.z) > 0.0, c.winner),
        ]
        .iter()
        .filter(|(s, _)| *s)
        .map(|(_, e)| *e)
        .collect();
        if !keeps(&planes, c.z) {
            continue;
        }
        let upright =
            loser.profile.slope_before(c.z) <= 0.0 && loser.profile.slope_after(c.z) <= 0.0;
        if loser.is_step() || upright {
            // The top of a cheek or of an upright wall a plane passes
            // over: the plane's lower edge there, an eave on an upright
            // face. Not where the plane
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
                over.push(Line {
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
    // A plane that changes its pitch at the height where it passes over an
    // upright face has its lower edge there, not a break in itself.
    let lines: Vec<Line> = lines
        .into_iter()
        .flat_map(|l| {
            if l.kind == LineKind::Break && l.walls[1].is_none() {
                let cutters: Vec<&Line> =
                    over.iter().filter(|o| o.walls[0] == l.walls[0]).collect();
                without(l, &cutters)
            } else {
                vec![l]
            }
        })
        .chain(over.iter().cloned())
        .collect();
    // Where a plane ends on a parallel one that starts at that height the
    // line is their break, not also the eave of the one that goes on.
    let breaks: Vec<Line> = lines
        .iter()
        .filter(|l| l.kind == LineKind::Break && l.walls[1].is_some())
        .cloned()
        .collect();
    let mut kept = Vec::with_capacity(lines.len());
    for l in lines {
        if l.kind != LineKind::Eave {
            kept.push(l);
            continue;
        }
        let cutters: Vec<&Line> = breaks.iter().filter(|b| b.walls[1] == l.walls[0]).collect();
        kept.extend(without(l, &cutters));
    }
    roof.lines.extend(kept);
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

/// Takes out the lines along an upright face without height (MODEL-021):
/// where the faces on the two sides of a gable's line are one plane within
/// [`SEAM_EPS`], each ends there on nothing, and the two lines that say so
/// go as far as they lie on each other.
fn without_seams(roof: &mut Roof) {
    use LineKind::*;
    let edge = |k: LineKind| matches!(k, VergeLeft | VergeRight | VergeOblique | WallValley);
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let len = |a: [f64; 3]| dot(a, a).sqrt();
    // The unit normal of the face of `wall` that holds `p` and `q`.
    let normal = |wall: Option<usize>, p: [f64; 3], q: [f64; 3]| -> Option<[f64; 3]> {
        let lead = *roof.lead.get(wall?)?;
        roof.faces.iter().filter(|f| f.wall == lead).find_map(|f| {
            let m = f.polygon.len();
            let mut n = [0.0; 3];
            for i in 0..m {
                let c = cross(f.polygon[i], f.polygon[(i + 1) % m]);
                n = [n[0] + c[0], n[1] + c[1], n[2] + c[2]];
            }
            let l = len(n);
            if m < 3 || l <= POINT_EPS * POINT_EPS {
                return None;
            }
            let n = [n[0] / l, n[1] / l, n[2] / l];
            let on = |x: [f64; 3]| dot(n, sub(x, f.polygon[0])).abs() <= 2.0 * SEAM_EPS;
            (on(p) && on(q)).then_some(n)
        })
    };
    let n = roof.lines.len();
    // For every line the stretches (along it, in metres) that go.
    let mut gone: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in i + 1..n {
            let (l, o) = (&roof.lines[i], &roof.lines[j]);
            if !edge(l.kind) || !edge(o.kind) || l.walls[0] == o.walls[0] {
                continue;
            }
            let d = sub(l.b, l.a);
            let ll = len(d);
            if ll <= POINT_EPS {
                continue;
            }
            let u = [d[0] / ll, d[1] / ll, d[2] / ll];
            let off = |x: [f64; 3]| len(cross(sub(x, l.a), u));
            if off(o.a) > SEAM_EPS || off(o.b) > SEAM_EPS {
                continue;
            }
            let (t0, t1) = (dot(sub(o.a, l.a), u), dot(sub(o.b, l.a), u));
            let (lo, hi) = (t0.min(t1).max(0.0), t0.max(t1).min(ll));
            if hi - lo <= POINT_EPS {
                continue;
            }
            let at = |t: f64| [l.a[0] + u[0] * t, l.a[1] + u[1] * t, l.a[2] + u[2] * t];
            let (Some(a), Some(b)) = (
                normal(l.walls[0], at(lo), at(hi)),
                normal(o.walls[0], at(lo), at(hi)),
            ) else {
                continue;
            };
            if len(cross(a, b)) > SEAM_EPS {
                continue;
            }
            gone[i].push((lo, hi));
            let back = |t: f64| (t - t0) * (t1 - t0).signum();
            gone[j].push((back(lo).min(back(hi)), back(lo).max(back(hi))));
        }
    }
    if gone.iter().all(Vec::is_empty) {
        return;
    }
    let mut out = Vec::with_capacity(n);
    for (l, mut cuts) in std::mem::take(&mut roof.lines).into_iter().zip(gone) {
        if cuts.is_empty() {
            out.push(l);
            continue;
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let d = sub(l.b, l.a);
        let ll = len(d);
        let at = |t: f64| {
            let f = t / ll;
            [l.a[0] + d[0] * f, l.a[1] + d[1] * f, l.a[2] + d[2] * f]
        };
        let mut from = 0.0;
        for (lo, hi) in cuts.into_iter().chain([(ll, ll)]) {
            if lo - from > POINT_EPS {
                out.push(Line {
                    a: at(from),
                    b: at(lo),
                    ..l.clone()
                });
            }
            from = from.max(hi);
        }
    }
    roof.lines = out;
}

/// The self-check (MODEL-014): every number finite, every plane with a
/// positive plan area, and the planes together covering the eave outline
/// exactly once.
fn check(roof: Roof, outline: f64) -> Result<Roof, RoofError> {
    let finite = roof
        .faces
        .iter()
        .flat_map(|f| f.polygon.iter().flatten().chain([&f.area]))
        .chain(roof.lines.iter().flat_map(|l| l.a.iter().chain(&l.b)))
        .all(|v| v.is_finite());
    if !finite {
        return Err(RoofError::NotFinite);
    }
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

/// The stretches of the level line `l` that none of `cutters` lies on.
fn without(l: Line, cutters: &[&Line]) -> Vec<Line> {
    let (p, q) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
    let len = (q - p).len();
    if len <= POINT_EPS {
        return Vec::new();
    }
    let u = (q - p) * (1.0 / len);
    let mut cut: Vec<(f64, f64)> = cutters
        .iter()
        .filter(|b| same_height(b.a[2], l.a[2]) && same_height(b.b[2], l.a[2]))
        .filter_map(|b| {
            let (a, c) = (V2::new(b.a[0], b.a[1]), V2::new(b.b[0], b.b[1]));
            let on = u.cross(a - p).abs() <= POINT_EPS && u.cross(c - p).abs() <= POINT_EPS;
            let (lo, hi) = (
                u.dot(a - p).min(u.dot(c - p)),
                u.dot(a - p).max(u.dot(c - p)),
            );
            (on && hi.min(len) - lo.max(0.0) > POINT_EPS).then_some((lo.max(0.0), hi.min(len)))
        })
        .collect();
    cut.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut at = 0.0;
    for (lo, hi) in cut.into_iter().chain([(len, len)]) {
        if lo - at > POINT_EPS {
            let (a, b) = (p + u * at, p + u * lo);
            out.push(Line {
                a: [a.x, a.y, l.a[2]],
                b: [b.x, b.y, l.b[2]],
                ..l.clone()
            });
        }
        at = at.max(hi);
    }
    out
}
