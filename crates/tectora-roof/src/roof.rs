//! From walls to a roof: the eave outline (MODEL-002), the sweep over it
//! (MODEL-003), the faces and lines, and the self-check every result must
//! pass before it is returned (MODEL-014).

use crate::faces::{area3, outlines, plan_area, union};
use crate::join::{
    Plane, Poly, Tag, Where, area, clean, clip, common, locate, triangles, without as cut_out,
};
use crate::kernel::{EdgeIn, InLine, Node, Strip, Sweep, SweepError, Waiting, sweep, sweep_with};
use crate::overlap::{self, Half};
use crate::predicates::{
    AREA_EPS, BESIDE_EPS, DRAWN_EPS, HEIGHT_EPS, LEVEL_EPS, PARALLEL_EPS, POINT_EPS, SEAM_EPS,
    SURFACE_EPS, V2, flat, same_direction, same_height, same_point, segment_distance, signed_area,
};
use crate::profile::{Knot, Profile};

/// A loop of the eave outline: its corners, and the group each side
/// from its corner belongs to.
type Outline = Vec<(V2, Option<usize>)>;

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
    /// The eaves round each courtyard the overhangs close, clockwise
    /// (MODEL-002).
    pub courtyards: Vec<Vec<V2>>,
    /// For every wall the wall its faces are reported under: walls in line
    /// with one overhang and one profile are one wall to the kernel.
    pub lead: Vec<usize>,
    /// Events of the sweep.
    pub events: usize,
    /// The plan area that lies under the overhang of a higher eave and is
    /// roofed twice: by the lower roof and by that overhang (MODEL-017).
    pub under_overhangs: f64,
    /// The walls taken without their overhang: the roof closes below
    /// their eave, so they carry no plane (MODEL-017). By lead wall.
    pub without_overhang: Vec<usize>,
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
    /// The overhangs close a courtyard on a roof with a wall that stands
    /// back, or the roof round it did not come out: not covered yet
    /// (MODEL-015).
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
            SweepError::NotCovered(s) => RoofError::NotCovered(s),
        }
    }
}

/// Walls in line with one overhang and one profile, as one wall.
#[derive(Clone)]
struct Group {
    lead: usize,
    a: V2,
    b: V2,
    u: V2,
    overhang: f64,
    profile: Profile,
    yields: bool,
    /// Whether its plane ends on an upright face in its line (MODEL-008).
    ends: bool,
    eave_wall: bool,
    /// The height its overhang is there from: its eave (MODEL-017).
    level: f64,
    /// A lower eave runs into it at an inside corner: below its eave it
    /// stands on its wall line (MODEL-017).
    back: bool,
    /// A lower eave runs into this wall itself; one that only goes on in
    /// the line of such a wall stands back without it.
    met: bool,
    /// A wall without length (MODEL-021).
    point: bool,
}

/// A gable drawn as several walls in one line is one gable (MODEL-007):
/// gables in one line with one overhang, with nothing between them or only
/// walls that stay outside their line (a wing), take the half-hip that one
/// of them has.
fn one_gable(walls: &[Wall]) -> Vec<Wall> {
    let n = walls.len();
    let mut out = walls.to_vec();
    let gable = |w: &Wall| !w.eave_wall && (w.b - w.a).unit().is_some() && w.a.is_finite();
    // Whether the outline from the end of `i` to the start of `j` never
    // comes inside the line of `i`.
    let wing_between = |i: usize, j: usize| {
        let Some(u) = (walls[i].b - walls[i].a).unit() else {
            return false;
        };
        let mut k = (i + 1) % n;
        while k != j {
            for p in [walls[k].a, walls[k].b] {
                if !p.is_finite() || u.left().dot(p - walls[i].a) > POINT_EPS {
                    return false;
                }
            }
            k = (k + 1) % n;
        }
        true
    };
    for j in 0..n {
        crate::work::tick(n);
        if !gable(&walls[j]) || walls[j].profile.first_knot().is_some() {
            continue;
        }
        // The half-hips of the gables that are one gable with `j`: it
        // takes theirs when they all have the same one.
        let mut found: Option<&Profile> = None;
        let mut one = true;
        for i in 0..n {
            if i == j
                || !gable(&walls[i])
                || walls[i].profile.first_knot().is_none()
                // A lean from the eave line is its own wall's (MODEL-023).
                || walls[i].profile.knots().first().is_some_and(|k| k.slope < 0.0)
                || !walls[i].overhang.is_finite()
                || (walls[i].overhang - walls[j].overhang).abs() > POINT_EPS
            {
                continue;
            }
            let (Some(u), Some(v)) = (
                (walls[i].b - walls[i].a).unit(),
                (walls[j].b - walls[j].a).unit(),
            ) else {
                continue;
            };
            if !same_direction(u, v)
                || u.left().dot(walls[j].a - walls[i].a).abs() > POINT_EPS
                || !(wing_between(i, j) || wing_between(j, i))
            {
                continue;
            }
            match found {
                None => found = Some(&walls[i].profile),
                Some(p) => one &= *p == walls[i].profile,
            }
        }
        if let (Some(p), true) = (found, one) {
            out[j].profile = p.clone();
        }
    }
    out
}

fn groups(walls: &[Wall]) -> Result<(Vec<Group>, Vec<usize>), RoofError> {
    let walls = &one_gable(walls)[..];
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
                    ends: w.yields,
                    eave_wall: w.eave_wall,
                    level: f64::NAN,
                    back: false,
                    met: false,
                    point: false,
                });
            }
        }
    }
    // A wall without length belongs to the wall before it.
    for i in 0..walls.len() {
        crate::work::tick(1);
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

/// Marks the walls a lower eave runs into at an inside corner (MODEL-017):
/// walls with an overhang whose eave is above the eave of the wall round
/// that corner by more than `DRAWN_EPS`. The eave of an eave wall is where its plane starts; the
/// eave of a gable is the lowest eave of the planes that pass over it, the
/// eave walls round its outside corners.
/// At a gable's inside corner a wall without an overhang is lower when its
/// eave is below those planes there.
fn stand_back(groups: &mut [Group], reach: u8) {
    // How far standing back is carried along a line: 0 to walls that
    // are one eave, 1 also across a wing, 2 also to the wall beside a
    // short one.
    let (across, shorts) = (reach >= 1, reach >= 2);
    let m = groups.len();
    let eave_of = |g: &Group| g.profile.first_knot().filter(|_| g.eave_wall);
    let lowest = groups
        .iter()
        .filter_map(|g| g.profile.first_knot())
        .fold(f64::INFINITY, f64::min);
    // The turn at the start of group `k`: negative at an inside corner.
    let turn = |k: usize| groups[(k + m - 1) % m].u.cross(groups[k].u);
    let mut marks = vec![(f64::NAN, false); m];
    for k in 0..m {
        let g = &groups[k];
        if g.overhang <= POINT_EPS {
            continue;
        }
        let ends = [(turn(k), (k + m - 1) % m), (turn((k + 1) % m), (k + 1) % m)];
        let level = if g.eave_wall {
            match (g.profile.first_knot(), g.profile.delayed(g.overhang)) {
                (Some(z), Some(_)) => z,
                _ => continue,
            }
        } else {
            ends.iter()
                .filter(|(t, _)| *t > PARALLEL_EPS)
                .filter_map(|(_, o)| eave_of(&groups[*o]))
                .fold(f64::INFINITY, f64::min)
        };
        if !level.is_finite() {
            continue;
        }
        // Round an inside corner with a wall that carries no plane from
        // its foot whatever is lower in the building may come.
        // Over a gable the planes from round its outside corners pass,
        // and at its other end they are as high as they have risen along
        // it: what is below them there comes in under the verge.
        let over = |p: V2| -> f64 {
            if g.eave_wall {
                return level;
            }
            ends.iter()
                .filter(|(t, _)| *t > PARALLEL_EPS)
                .filter_map(|(_, o)| {
                    let o = &groups[*o];
                    eave_of(o)?;
                    let d = o.u.left().dot(p - o.a).abs() + o.overhang;
                    o.profile.delayed(d).map(|(_, z, _)| z)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let corner = |o: usize| if o == (k + 1) % m { g.b } else { g.a };
        let lower = |o: usize| {
            let top = if groups[o].overhang <= POINT_EPS {
                over(corner(o))
            } else {
                level
            };
            top.is_finite() && eave_of(&groups[o]).unwrap_or(lowest) < top - DRAWN_EPS
        };
        let back = ends.iter().any(|(t, o)| *t < -PARALLEL_EPS && lower(*o));
        marks[k] = (level, back);
    }
    let met: Vec<bool> = marks.iter().map(|m| m.1).collect();
    // A wall without an overhang that a lower eave meets at an inside
    // corner stands on its wall line as it is: for the wall in its line
    // beside it the lower roof that runs on past it meets it all the same.
    let bare_met: Vec<bool> = (0..m)
        .map(|k| {
            crate::work::tick(1);
            let g = &groups[k];
            let Some(z) = eave_of(g).filter(|_| g.overhang <= POINT_EPS && !g.point) else {
                return false;
            };
            [(turn(k), (k + m - 1) % m), (turn((k + 1) % m), (k + 1) % m)]
                .iter()
                .any(|(t, o)| {
                    *t < -PARALLEL_EPS && eave_of(&groups[*o]).is_some_and(|e| e < z - DRAWN_EPS)
                })
        })
        .collect();
    // A wall in the line of one that stands back, with its overhang and
    // its eave at that height, stands back with it; walls without length
    // between the two part nothing.
    // So does one beyond a wing out of their line that is no higher than
    // the two, whatever its overhang (`across`).
    let with = |a: &Group, la: f64, b: &Group, lb: f64| {
        same_direction(a.u, b.u)
            && (a.u.left().dot(b.a - a.a)).abs() <= POINT_EPS
            && (a.overhang - b.overhang).abs() <= POINT_EPS
            && (la - lb).abs() <= LEVEL_EPS
    };
    // Whether only walls without length lie between the two.
    let beside = |k: usize, o: usize| {
        [1, m - 1].iter().any(|&d| {
            let mut i = (k + d) % m;
            while i != k && i != o && groups[i].point {
                i = (i + d) % m;
            }
            i == o
        })
    };
    // Whether what lies between the two walls in line is a wing out of
    // their line with no eave above theirs and one below both: the wall
    // goes on above the wing's roof from the one to the other.
    let wing = |k: usize, o: usize, lk: f64, lo: f64| {
        let (n, c) = (groups[k].u.left(), groups[k].u.left().dot(groups[k].a));
        [1, m - 1].iter().any(|&d| {
            let mut i = (k + d) % m;
            let mut lower = false;
            while i != o {
                let g = &groups[i];
                let out = n.dot(g.a) - c <= POINT_EPS && n.dot(g.b) - c <= POINT_EPS;
                let z = eave_of(g);
                if i == k || !out || z.is_some_and(|z| z > lk.min(lo) + LEVEL_EPS) {
                    return false;
                }
                lower |= z.is_some_and(|z| z < lk.min(lo) - DRAWN_EPS);
                i = (i + d) % m;
            }
            lower
        })
    };
    let in_line = |a: &Group, b: &Group| {
        same_direction(a.u, b.u) && (a.u.left().dot(b.a - a.a)).abs() <= POINT_EPS
    };
    // The wall that meets `k` at its end away from `o`, where `o` lies
    // right beside `k` but for walls without length, and the turn there.
    let beyond = |k: usize, o: usize| {
        [1, m - 1].iter().find_map(|&d| {
            let mut i = (k + d) % m;
            while i != k && i != o && groups[i].point {
                i = (i + d) % m;
            }
            let j = (k + m - d) % m;
            (i == o).then(|| (j, if d == 1 { turn(k) } else { turn(j) }))
        })
    };
    // Whether the overhang of `o`, lower and in the line of `k`, passes
    // the whole of `k`: `k` would have no side in the eave outline and
    // what meets it would end on nothing.
    let past = |k: usize, o: usize, lk: f64, lo: f64| {
        in_line(&groups[k], &groups[o])
            && lo < lk - LEVEL_EPS
            && groups[o].overhang > (groups[k].b - groups[k].a).len() + POINT_EPS
    };
    // Whether the lower roof that meets `k` at its end away from `o`
    // runs on under the overhang of `o`: its own overhang is longer than
    // `k`, and its eave is below that of `o`.
    let under = |k: usize, o: usize, lo: f64| {
        in_line(&groups[k], &groups[o])
            && (met[k] || bare_met[k])
            && beyond(k, o).is_some_and(|(j, corner)| {
                corner < -PARALLEL_EPS
                    && groups[j].overhang > (groups[k].b - groups[k].a).len() + POINT_EPS
                    && eave_of(&groups[j]).is_some_and(|z| z < lo - DRAWN_EPS)
            })
    };
    // The walls that stand back for a short wall beside them: they do
    // not carry that on across a wing.
    let mut beside_short = vec![false; m];
    loop {
        let mut changed = false;
        for k in 0..m {
            crate::work::tick(m);
            if !(marks[k].1 || bare_met[k]) || groups[k].point {
                continue;
            }
            for o in 0..m {
                if o == k || marks[o].1 || groups[o].point || groups[o].overhang <= POINT_EPS {
                    continue;
                }
                let short = shorts
                    && (marks[k].1 && beside(k, o) && past(k, o, marks[k].0, marks[o].0)
                        || beside(k, o) && under(k, o, marks[o].0));
                if !marks[k].1 {
                    // A wall without an overhang passes standing back on
                    // only to the wall beside it the lower roof runs on to,
                    // and not where a wall in that wall's line with its
                    // definition stands back already: the two would be
                    // one plane across what lies between (open, MODEL-017).
                    let twin = (0..m).any(|j| {
                        j != o
                            && met[j]
                            && in_line(&groups[j], &groups[o])
                            && (groups[j].overhang - groups[o].overhang).abs() <= POINT_EPS
                            && groups[j].profile == groups[o].profile
                            && groups[j].eave_wall == groups[o].eave_wall
                    });
                    if short && !twin {
                        marks[o].1 = true;
                        beside_short[o] = true;
                        changed = true;
                    }
                    continue;
                }
                if short
                    || beside(k, o) && with(&groups[k], marks[k].0, &groups[o], marks[o].0)
                    || across
                        && !beside_short[k]
                        && marks[o].0.is_finite()
                        && in_line(&groups[k], &groups[o])
                        && wing(k, o, marks[k].0, marks[o].0)
                {
                    marks[o].1 = true;
                    beside_short[o] = short || beside_short[k];
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for ((g, (level, back)), met) in groups.iter_mut().zip(marks).zip(met) {
        g.level = level;
        g.back = back;
        g.met = met;
    }
}

/// Starts the plane of a wall without length from the corner of the eave
/// lines beside it where its own eave line passes that corner closer than
/// `DRAWN_EPS` (MODEL-021): its overhang becomes what reaches the corner.
fn from_corners(groups: &mut [Group]) {
    let m = groups.len();
    if m < 3 {
        return;
    }
    for g in 0..m {
        let (p, q) = (&groups[(g + m - 1) % m], &groups[(g + 1) % m]);
        if !groups[g].point || p.point || q.point {
            continue;
        }
        let Some(corner) = crate::predicates::meet(p.u.left(), line(p), q.u.left(), line(q)) else {
            continue;
        };
        let n = groups[g].u.left();
        let reach = n.dot(groups[g].a) - n.dot(corner);
        if reach.is_finite()
            && reach >= -POINT_EPS
            && (reach - groups[g].overhang).abs() <= DRAWN_EPS
        {
            groups[g].overhang = reach.max(0.0);
        }
    }
}

/// An overhang that reaches a facing eave line or the facing wall within
/// `DRAWN_EPS` meets it (MODEL-002): within `DRAWN_EPS` is the same
/// place. Where the sides of a recess (inside corners at both ends of its
/// back, the sides facing each other) have overhangs that together come
/// within `DRAWN_EPS` of their distance apart, the two are put on each
/// other, each in its share, so that the recess is the same whether they
/// were drawn short of each other, on each other or past.
fn meet_facing(groups: &mut [Group]) {
    let m = groups.len();
    if m < 3 {
        return;
    }
    for g in 0..m {
        crate::work::tick(1);
        let (p, q) = ((g + m - 1) % m, (g + 1) % m);
        let (w, a, b) = (&groups[g], &groups[p], &groups[q]);
        let inside = a.u.cross(w.u) < -PARALLEL_EPS && w.u.cross(b.u) < -PARALLEL_EPS;
        let facing = (a.u + b.u).len() <= PARALLEL_EPS;
        let apart = a.u.left().dot(b.a - a.a).abs();
        let both = a.overhang + b.overhang;
        if w.point
            || a.point
            || b.point
            || !inside
            || !facing
            || both <= POINT_EPS
            || (apart - both).abs() > DRAWN_EPS
        {
            continue;
        }
        let k = apart / both;
        groups[p].overhang *= k;
        groups[q].overhang *= k;
    }
}

/// The eave outline: the walls moved out by their overhangs, all at one
/// rate, so that a recess narrower than the overhangs closes and walls in
/// line with different overhangs are joined by a step (MODEL-002).
/// The walls of `stands` stay on their wall lines (MODEL-017). Returns the
/// outline counter-clockwise; `Some(g)` names the group a side belongs to.
fn eave_outline(groups: &[Group], stands: &[bool]) -> Result<Vec<(V2, Option<usize>)>, RoofError> {
    let mut loops = eave_loops(groups, stands)?;
    if loops.len() != 1 {
        return Err(RoofError::Courtyard);
    }
    Ok(loops.swap_remove(0))
}

/// The eave outline with the courtyards the overhangs close (MODEL-002):
/// the outline first, counter-clockwise, then the eaves round each
/// courtyard, clockwise.
fn eave_loops(groups: &[Group], stands: &[bool]) -> Result<Vec<Outline>, RoofError> {
    let m = groups.len();
    let edges: Vec<EdgeIn> = groups
        .iter()
        .zip(stands)
        .map(|(g, back)| EdgeIn {
            u: -g.u,
            c: -g.u.left().dot(g.a),
            profile: Profile::new(vec![Knot {
                z: 0.0,
                slope: if *back { 0.0 } else { g.overhang },
            }])
            .unwrap_or_default(),
            yields: false,
            ends: false,
            point: g.point,
            stands: false,
            over: 0.0,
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
    // A side that has come down to a point between the walls beside its
    // own wall is a point (MODEL-021). One left without a length between
    // other walls is what remains of a recess the overhangs just close:
    // its wall has no eave and no plane (MODEL-002).
    let beside = |g: usize, o: Option<usize>, next: bool| {
        o.is_none_or(|o| o == if next { (g + 1) % m } else { (g + m - 1) % m })
    };
    let mut outer: Option<Outline> = None;
    let mut yards: Vec<Outline> = Vec::new();
    for l in &out.front {
        let area = signed_area(&l.iter().map(|n| n.p).collect::<Vec<_>>());
        let n = l.len();
        let sides: Outline = (0..n)
            .rev()
            .map(|k| {
                let e = l[k].e;
                (l[(k + 1) % n].p, (e < m).then_some(e))
            })
            .collect();
        let sides: Outline = (0..n)
            .filter(|&i| {
                let (before, after) = (sides[(i + n - 1) % n], sides[(i + 1) % n]);
                let remains = same_point(sides[i].0, after.0)
                    && sides[i].1.is_some_and(|g| {
                        !groups[g].point
                            && !(beside(g, before.1, false) && beside(g, after.1, true))
                    });
                !remains
            })
            .map(|i| sides[i])
            .collect();
        let sides = steps_on_passed_walls(groups, stands, sides);
        if area > 0.0 {
            yards.push(sides);
        } else if outer.is_some() {
            return Err(RoofError::Internal("the eave outline is two outlines"));
        } else {
            outer = Some(sides);
        }
    }
    let outer = outer.ok_or(RoofError::Internal("the eave outline is empty"))?;
    let mut loops = vec![outer];
    loops.extend(yards);
    Ok(loops)
}

/// Whether the overhang of the lower eave `o` passes the end of the wall
/// `w`, which stands back: `w` is shorter than that overhang (MODEL-017).
fn passes(o: &Group, stands: bool, w: &Group) -> bool {
    !w.point
        && w.back
        && !stands
        && o.level < w.level - LEVEL_EPS
        && o.overhang > (w.b - w.a).len() + POINT_EPS
}

/// The outline with the step beside a wall that a lower overhang has
/// passed put on that wall's wall line (MODEL-017): the overhang ends
/// square on the line of the higher wall. The sweep that makes the
/// outline leaves the step where the wall had come to when it was
/// passed.
fn steps_on_passed_walls(groups: &[Group], stands: &[bool], mut sides: Outline) -> Outline {
    let (m, n) = (groups.len(), sides.len());
    if m < 3 || n < 3 {
        return sides;
    }
    let at = |g: usize, passed: bool| {
        let w = &groups[g];
        let out = if passed || stands[g] { 0.0 } else { w.overhang };
        (w.u.left(), w.u.left().dot(w.a) - out)
    };
    for i in 0..n {
        let (j, h) = ((i + 1) % n, (i + n - 1) % n);
        let (None, Some(before), Some(after)) = (sides[i].1, sides[h].1, sides[j].1) else {
            continue;
        };
        let g = (before + 1) % m;
        if (g + 1) % m != after
            || !(passes(&groups[before], stands[before], &groups[g])
                || passes(&groups[after], stands[after], &groups[g]))
        {
            continue;
        }
        let Some(u) = (sides[j].0 - sides[i].0).unit() else {
            continue;
        };
        // Along the wall as it was drawn: its end no more than
        // `DRAWN_EPS` off the step's direction.
        let w = &groups[g];
        if u.cross(w.u).abs() * (w.b - w.a).len() > DRAWN_EPS {
            continue;
        }
        let ((nb, cb), (ng, cg), (na, ca)) = (at(before, false), at(g, true), at(after, false));
        let (Some(p), Some(q)) = (
            crate::predicates::meet(nb, cb, ng, cg),
            crate::predicates::meet(ng, cg, na, ca),
        ) else {
            continue;
        };
        sides[i].0 = p;
        sides[j].0 = q;
    }
    sides
}

/// One sweep of the building: the walls of `stands` on their wall lines
/// until their planes are over them, every other wall on its eave line.
/// Checked whole (MODEL-014).
fn swept(groups: &[Group], lead: &[usize], stands: &[bool]) -> Result<Roof, RoofError> {
    swept_without(groups, lead, stands, &[])
}

/// [`swept`] with the walls of `sideless` kept to the sides they have in
/// the eave outline itself: where a wall beside one of them stands back,
/// their eave line goes on to its wall line as a step, not as their side
/// (MODEL-017).
fn swept_without(
    groups: &[Group],
    lead: &[usize],
    stands: &[bool],
    sideless: &[usize],
) -> Result<Roof, RoofError> {
    // A courtyard the overhangs close is roofed round only where no wall
    // stands back (MODEL-015).
    let mut loops = if stands.iter().any(|s| *s) || groups.iter().any(|g| g.back) {
        vec![eave_outline(groups, stands)?]
    } else {
        eave_loops(groups, stands)?
    };
    if !sideless.is_empty() {
        let plain = eave_outline(groups, &vec![false; groups.len()])?;
        for &g in sideless {
            let n = plain.len();
            let Some(k) = plain.iter().position(|s| s.1 == Some(g)) else {
                continue;
            };
            let (a, b) = (plain[k].0, plain[(k + 1) % n].0);
            let sides = &mut loops[0];
            let n = sides.len();
            let Some(i) = sides.iter().position(|s| s.1 == Some(g)) else {
                continue;
            };
            let (p, q) = (sides[i].0, sides[(i + 1) % n].0);
            let Some(u) = (q - p).unit() else { continue };
            let len = (q - p).dot(u);
            let (ta, tb) = (
                (a - p).dot(u).clamp(0.0, len),
                (b - p).dot(u).clamp(0.0, len),
            );
            if tb - ta <= POINT_EPS {
                continue;
            }
            let mut put: Vec<(V2, Option<usize>)> = Vec::new();
            if ta > POINT_EPS {
                put.push((p, None));
            }
            put.push((p + u * ta, Some(g)));
            if tb < len - POINT_EPS {
                put.push((p + u * tb, None));
            }
            sides.splice(i..=i, put);
        }
    }
    let outline = &loops[0];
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
                        && stands[h] == stands[g]
                        // One edge is one wall to the sweep: it stands
                        // back as a whole or not at all (MODEL-017).
                        && groups[h].back == groups[g].back
                })
                .unwrap_or(g)
        })
        .collect();
    let mut lead = lead.to_vec();
    for l in lead.iter_mut() {
        if let Some(g) = groups.iter().position(|g| g.lead == *l) {
            *l = groups[plane[g]].lead;
        }
    }
    // A roof round a courtyard that does not come out is refused as the
    // courtyard it is (MODEL-014).
    let named = |e: RoofError| {
        if matches!(e, RoofError::NotCovered(_)) {
            return e;
        }
        if loops.len() > 1 {
            RoofError::Courtyard
        } else {
            e
        }
    };
    let layer = layer(groups, &plane, &loops, stands).map_err(named)?;
    let mut roof = Roof {
        outline: outline.iter().map(|(p, _)| *p).collect(),
        courtyards: loops[1..]
            .iter()
            .map(|l| l.iter().map(|(p, _)| *p).collect())
            .collect(),
        lead,
        events: layer.out.events,
        ..Roof::default()
    };
    assemble(&mut roof, &layer);
    roof.lines = join_lines(std::mem::take(&mut roof.lines));
    check(roof, layer.area).map_err(named)
}

/// The roof of `walls` (counter-clockwise, closed).
pub fn roof(walls: &[Wall]) -> Result<Roof, RoofError> {
    let (mut groups, lead) = groups(walls)?;
    from_corners(&mut groups);
    meet_facing(&mut groups);
    // A plane with priority ends on an upright face in its line only on
    // a roof that then closes and passes its check; on any other roof
    // every plane goes on as one without priority does (MODEL-008).
    // A wall stands back with one in its line across a wing likewise
    // only on a roof that then comes out (MODEL-017).
    let attempt = |groups: &[Group]| {
        let backs = |reach: u8| {
            let mut g = groups.to_vec();
            stand_back(&mut g, reach);
            g.iter().map(|g| g.back).collect::<Vec<_>>()
        };
        let mut out = roof_without(groups, &lead, 2);
        for reach in [1, 0] {
            if out.is_ok() {
                break;
            }
            if backs(reach) != backs(reach + 1) {
                out = roof_without(groups, &lead, reach);
            }
        }
        out
    };
    let out = match attempt(&groups) {
        Err(_) if groups.iter().any(|g| g.ends) => {
            for g in &mut groups {
                g.ends = false;
            }
            attempt(&groups)
        }
        other => other,
    };
    let roof = out?;
    if above_its_wall_line(&groups, &roof).is_some() {
        return Err(RoofError::NotCovered(ABOVE));
    }
    Ok(roof)
}

/// The refusal of a roof that a wall's own plane does not bound over its
/// wall line (MODEL-017).
pub const ABOVE: &str = "the roof is above a wall's own plane over its wall line";

/// The plan gradient of a face's plane: how much it rises per metre in x
/// and in y. `None` for a face upright in plan.
fn gradient(poly: &[[f64; 3]]) -> Option<V2> {
    let n = poly.len();
    let mut nn = [0.0; 3];
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        nn[0] += (a[1] - b[1]) * (a[2] + b[2]);
        nn[1] += (a[2] - b[2]) * (a[0] + b[0]);
        nn[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    (nn[2].abs() > 1e-12).then(|| V2::new(-nn[0] / nn[2], -nn[1] / nn[2]))
}

/// The height of a face's plane over the plan point `p`, where the face
/// lies over it.
fn face_over(f: &Face, p: V2) -> Option<f64> {
    let q = &f.polygon;
    let n = q.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (q[i], q[(i + 1) % n]);
        if (a[1] > p.y) != (b[1] > p.y) && p.x < a[0] + (p.y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    if !inside {
        return None;
    }
    let g = gradient(q)?;
    let c = q.iter().fold([0.0; 3], |s, v| {
        [
            s[0] + v[0] / n as f64,
            s[1] + v[1] / n as f64,
            s[2] + v[2] / n as f64,
        ]
    });
    Some(c[2] + g.x * (p.x - c[0]) + g.y * (p.y - c[1]))
}

/// The post-condition of a finished roof (MODEL-017): just inside an eave
/// wall's own wall line, wherever its eave line is a side of the eave
/// outline, no face is above that wall's own plane by more than
/// `DRAWN_EPS`, but a wall's own overhang over its own strip. Every plane
/// is the plane of a wall swept in from its eave line, so the first
/// plane to reach a point of a wall's line is at most that wall's own.
/// Not asked of a wall that a parallel plane of another pitch takes over
/// (`MODEL-008`), of a wall with priority, of a wall that leans, of a
/// wall without a face of its own (closed in front, passed, or taken
/// without its overhang): for those another plane is meant to be there.
/// Returns the first wall that fails.
fn above_its_wall_line(groups: &[Group], roof: &Roof) -> Option<usize> {
    let m = groups.len();
    // The face label of a group: walls in one plane carry one label, that
    // of the first of them, whichever wall is drawn first.
    let label = |g: &Group| roof.lead.get(g.lead).copied().unwrap_or(g.lead);
    let loops: Vec<&Vec<V2>> = std::iter::once(&roof.outline)
        .chain(&roof.courtyards)
        .collect();
    let on_outline = |q: V2| {
        loops.iter().any(|l| {
            let k = l.len();
            (0..k).any(|j| segment_distance(q, l[j], l[(j + 1) % k]) <= SURFACE_EPS)
        })
    };
    // The strip of group `k`: between its wall line and its eave line,
    // along it as far as the eave lines beside it.
    let strip = |k: usize, p: V2| {
        let w = &groups[k];
        let (before, after) = (&groups[(k + m - 1) % m], &groups[(k + 1) % m]);
        let along = w.u.dot(p - w.a);
        let out = -w.u.left().dot(p - w.a);
        let len = (w.b - w.a).len();
        along >= -before.overhang - POINT_EPS
            && along <= len + after.overhang + POINT_EPS
            && out >= -2.0 * BESIDE_EPS
            && out <= w.overhang + POINT_EPS
    };
    // The back of a recess that the overhangs of its sides close, and
    // those sides: the recess is roofed over (MODEL-002).
    let closes = |b: usize| {
        let (w, p, q) = (&groups[b], &groups[(b + m - 1) % m], &groups[(b + 1) % m]);
        let inside = p.u.cross(w.u) < -PARALLEL_EPS && w.u.cross(q.u) < -PARALLEL_EPS;
        let facing = (p.u + q.u).len() <= PARALLEL_EPS;
        let both = p.overhang + q.overhang;
        !(w.point || p.point || q.point)
            && inside
            && facing
            && both > POINT_EPS
            && p.u.left().dot(q.a - p.a).abs() <= both + POINT_EPS
    };
    for (g, w) in groups.iter().enumerate() {
        let len = (w.b - w.a).len();
        if closes(g)
            || closes((g + 1) % m)
            || closes((g + m - 1) % m)
            || w.point
            || !w.eave_wall
            || w.yields
            || len < 4.0 * DRAWN_EPS
            || w.profile.knots().iter().any(|k| k.slope < 0.0)
            || roof.without_overhang.contains(&w.lead)
            || !roof.faces.iter().any(|f| f.wall == label(w))
        {
            continue;
        }
        let Some((_, own, _)) = w.profile.delayed(w.overhang + BESIDE_EPS) else {
            continue;
        };
        let n = w.u.left();
        let rises: Vec<f64> = w
            .profile
            .knots()
            .iter()
            .filter(|k| k.slope > 0.0)
            .map(|k| 1.0 / k.slope)
            .collect();
        let taken = roof.faces.iter().any(|f| {
            f.wall != label(w)
                && gradient(&f.polygon).is_some_and(|d| {
                    let r = d.len();
                    r > SURFACE_EPS
                        && d.dot(n) >= r * (1.0 - PARALLEL_EPS)
                        && rises.iter().all(|t| (t - r).abs() > SURFACE_EPS)
                })
        });
        if taken {
            continue;
        }
        let k = 64;
        for j in 0..=k {
            crate::work::tick(roof.faces.len());
            // Not within `DRAWN_EPS` of its ends: where a plane ends that
            // close to the corner it ends there as drawn.
            let t = DRAWN_EPS + (len - 2.0 * DRAWN_EPS) * j as f64 / k as f64;
            let on = w.a + w.u * t;
            if !on_outline(on - n * w.overhang) {
                continue;
            }
            let p = on + n * BESIDE_EPS;
            // A point on the edge of a face in plan is no sample: which side
            // it falls on is rounding.
            let edge = roof.faces.iter().any(|f| {
                let q = &f.polygon;
                (0..q.len()).any(|i| {
                    let (a, b) = (q[i], q[(i + 1) % q.len()]);
                    segment_distance(p, V2::new(a[0], a[1]), V2::new(b[0], b[1])) <= SURFACE_EPS
                })
            });
            if edge {
                continue;
            }
            let over: Vec<(f64, usize)> = roof
                .faces
                .iter()
                .filter_map(|f| face_over(f, p).map(|z| (z, f.wall)))
                .collect();
            // Where two faces lie over the point, one is an overhang over a
            // lower roof: that is roof twice, and this bound is not asked.
            let [(z, of)] = over[..] else { continue };
            // A plane taken over within `DRAWN_EPS` (MODEL-008) is up to
            // `DRAWN_EPS` above: that is no breach, rounding included.
            if z <= own + DRAWN_EPS + SURFACE_EPS {
                continue;
            }
            if (0..m).any(|o| label(&groups[o]) == of && strip(o, p)) {
                continue;
            }
            return Some(g);
        }
    }
    None
}

/// The roof of the groups, the walls whose eave the roof closes below
/// taken without their overhang (MODEL-017): such a wall stands on its
/// wall line and carries no plane, so there is nothing its overhang would
/// be the lower end of. That holds only where the roof without the
/// overhang is below the start of the wall's plane all along the wall, or
/// where the wall is the back of a recess the overhangs of its sides
/// close (MODEL-002); any other wall without a plane keeps the roof
/// refused by name.
fn roof_without(groups: &[Group], lead: &[usize], reach: u8) -> Result<Roof, RoofError> {
    let m = groups.len();
    let mut now = groups.to_vec();
    let mut without: Vec<(usize, f64)> = Vec::new();
    loop {
        let mut bare = Vec::new();
        let out = roof_of(now.clone(), lead, reach, &mut bare);
        if out.is_ok() || bare.is_empty() || without.len() + bare.len() > m {
            let mut roof = out?;
            for &(g, start) in &without {
                let wall = roof.lead.get(now[g].lead);
                let carries = roof.faces.iter().any(|f| wall == Some(&f.wall));
                let closed = recess_closed(groups, g)
                    || highest_inside(&roof, &now[g]).is_some_and(|z| z < start - DRAWN_EPS);
                if carries || !closed {
                    return Err(RoofError::NotCovered(BARE));
                }
            }
            roof.without_overhang = without.iter().map(|(g, _)| now[*g].lead).collect();
            roof.without_overhang.sort_unstable();
            return Ok(roof);
        }
        for g in bare {
            // The same plane, from over the wall line.
            let Some((profile, start, _)) = now[g].profile.delayed(now[g].overhang) else {
                return Err(RoofError::NotCovered(BARE));
            };
            now[g].profile = profile;
            now[g].overhang = 0.0;
            without.push((g, start));
        }
    }
}

/// Whether wall `g` is the back of a recess that the overhangs of its two
/// sides close in front of it (MODEL-002): inside corners at both its
/// ends, the walls beside it facing each other no further apart than
/// their overhangs together, and each at least as long as the eave line
/// of `g` moves before theirs meet: its overhang times their distance
/// over their overhangs together.
fn recess_closed(groups: &[Group], g: usize) -> bool {
    let m = groups.len();
    let (w, p, q) = (&groups[g], &groups[(g + m - 1) % m], &groups[(g + 1) % m]);
    if w.point || p.point || q.point {
        return false;
    }
    let inside = p.u.cross(w.u) < -PARALLEL_EPS && w.u.cross(q.u) < -PARALLEL_EPS;
    let facing = (p.u + q.u).len() <= PARALLEL_EPS;
    let apart = p.u.left().dot(q.a - p.a).abs();
    let both = p.overhang + q.overhang;
    if !(inside && facing && apart <= both + POINT_EPS) || both <= POINT_EPS {
        return false;
    }
    let moves = w.overhang * (apart / both).min(1.0);
    let long = |o: &Group| (o.b - o.a).len() >= moves - POINT_EPS;
    long(p) && long(q)
}

/// The highest the roof comes just inside the wall `g`, along the wall.
/// `None` where no face lies there.
fn highest_inside(roof: &Roof, g: &Group) -> Option<f64> {
    let length = (g.b - g.a).len();
    let n = g.u.left();
    // A line a little inside the wall line, so that a face that ends on
    // the wall line is crossed and not touched.
    let c = n.dot(g.a) + 1e-4;
    let mut top: Option<f64> = None;
    for f in &roof.faces {
        let k = f.polygon.len();
        let mut cuts: Vec<(f64, f64)> = Vec::new();
        for i in 0..k {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % k]);
            let (da, db) = (
                n.dot(V2::new(a[0], a[1])) - c,
                n.dot(V2::new(b[0], b[1])) - c,
            );
            if (da < 0.0) == (db < 0.0) {
                continue;
            }
            let s = da / (da - db);
            let at = V2::new(a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s);
            cuts.push((g.u.dot(at - g.a), a[2] + (b[2] - a[2]) * s));
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in cuts.chunks_exact(2) {
            let ((t0, z0), (t1, z1)) = (pair[0], pair[1]);
            let (from, to) = (t0.max(0.0), t1.min(length));
            if to - from <= POINT_EPS {
                continue;
            }
            let z = |t: f64| z0 + (z1 - z0) * (t - t0) / (t1 - t0);
            top = Some(top.unwrap_or(f64::MIN).max(z(from)).max(z(to)));
        }
    }
    top
}

fn roof_of(
    mut groups: Vec<Group>,
    lead: &[usize],
    reach: u8,
    bare: &mut Vec<usize>,
) -> Result<Roof, RoofError> {
    let lead = lead.to_vec();
    stand_back(&mut groups, reach);
    let m = groups.len();
    // A wall that leans outward and a lower roof under an overhang are
    // not put together yet (MODEL-023).
    // Whether a wall stands back is asked of the walls without their
    // lean: one that leans back out past its wall line would not be
    // seen to stand back at all.
    let leans = |g: &Group| g.profile.knots().iter().any(|k| k.slope < 0.0);
    if groups.iter().any(leans) {
        let mut upright = groups.clone();
        for g in &mut upright {
            let knots = g.profile.knots().iter().map(|k| Knot {
                z: k.z,
                slope: k.slope.max(0.0),
            });
            g.profile = Profile::new(knots.collect())
                .ok_or(RoofError::Internal("a profile without its lean is none"))?;
        }
        stand_back(&mut upright, reach);
        // A lower roof under an overhang is put together with a wall
        // that leans only where the wall that stands back is not the
        // one that leans and the lean does not change which walls
        // stand back (MODEL-017, MODEL-023).
        let same = groups.iter().zip(&upright).all(|(g, u)| {
            g.back == u.back && (!g.back || (!leans(g) && (g.level - u.level).abs() <= LEVEL_EPS))
        });
        if !same {
            return Err(RoofError::NotCovered(LEANS_UNDER));
        }
    }
    // The roof with every wall on its eave line.
    let top = swept(&groups, &lead, &vec![false; m])?;
    if !groups.iter().any(|g| g.back) {
        let mut roof = top;
        without_seams(&mut roof);
        return Ok(roof);
    }
    // The roof below the overhangs (MODEL-017): every wall a lower eave
    // runs into stands on its wall line until its plane is over it.
    let stands: Vec<bool> = groups.iter().map(|g| g.back).collect();
    // A wall that has no plane in the roof of the eave outline has none
    // below the overhangs either.
    let sideless: Vec<usize> = (0..m)
        .filter(|&i| {
            let g = &groups[i];
            g.eave_wall
                && !g.point
                && !g.back
                && !top
                    .faces
                    .iter()
                    .any(|f| top.lead.get(g.lead) == Some(&f.wall))
        })
        .collect();
    let below = swept_without(&groups, &lead, &stands, &sideless)?;
    let mut parts = Vec::with_capacity(below.faces.len());
    for f in &below.faces {
        parts.extend(Part::of(f, 0)?);
    }
    let mut lines: Vec<(usize, Line)> = below.lines.iter().map(|l| (0, l.clone())).collect();
    let mut events = top.events + below.events;
    // The overhangs, eave height by eave height from the lowest.
    let mut levels: Vec<f64> = groups.iter().filter(|g| g.back).map(|g| g.level).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= LEVEL_EPS);
    // The sweep of each height: its walls and the lower ones on their
    // eave lines, the higher ones on their wall lines.
    let mut sweeps: Vec<Option<Roof>> = Vec::with_capacity(levels.len());
    for &level in &levels {
        let higher: Vec<bool> = groups
            .iter()
            .map(|g| g.back && g.level > level + LEVEL_EPS)
            .collect();
        sweeps.push(if higher.iter().any(|h| *h) {
            let own = swept(&groups, &lead, &higher)?;
            events += own.events;
            Some(own)
        } else {
            None
        });
    }
    let sweep_of = |k: usize| sweeps[k].as_ref().unwrap_or(&top);
    let height = |g: &Group| {
        levels
            .iter()
            .position(|l| g.back && (g.level - l).abs() <= LEVEL_EPS)
    };
    // Between the wall line and the eave line of a wall that stands
    // back, along the wall and as far beyond its ends as the sweep of its
    // height has lines in that strip without a gap: there its overhang
    // is, and its face where it goes on as a cheek.
    let mut strips: Vec<Vec<Band>> = vec![Vec::new(); levels.len()];
    for (gi, g) in groups.iter().enumerate() {
        let Some(k) = height(g) else { continue };
        let n = g.u.left();
        let (lo, hi) = (n.dot(g.a) - g.overhang, n.dot(g.a));
        let tol = 16.0 * POINT_EPS;
        let inside = |p: V2| n.dot(p) >= lo - tol && n.dot(p) <= hi + tol;
        let wall = (
            n.cross(g.a).min(n.cross(g.b)),
            n.cross(g.a).max(n.cross(g.b)),
        );
        let mut spans: Vec<(f64, f64)> = vec![wall];
        for l in &sweep_of(k).lines {
            let (p, q) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
            // The stretch of the line within the strip.
            let (dp, dq) = (n.dot(p), n.dot(q));
            let (mut s, mut t) = (0.0f64, 1.0f64);
            if (dq - dp).abs() <= tol {
                if !inside(p) {
                    continue;
                }
            } else {
                let (a, b) = ((lo - tol - dp) / (dq - dp), (hi + tol - dp) / (dq - dp));
                s = s.max(a.min(b));
                t = t.min(a.max(b));
                if s > t {
                    continue;
                }
            }
            let (a, b) = (n.cross(p + (q - p) * s), n.cross(p + (q - p) * t));
            spans.push((a.min(b), a.max(b)));
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (s, t) in spans {
            match joined.last_mut() {
                Some(last) if s <= last.1 + POINT_EPS => last.1 = last.1.max(t),
                _ => joined.push((s, t)),
            }
        }
        joined.retain(|(s, t)| *s <= wall.1 + POINT_EPS && *t >= wall.0 - POINT_EPS);
        let (from, to, _) = reach_along(&groups, gi);
        for span in &mut joined {
            span.0 = span.0.max(from);
            span.1 = span.1.min(to);
        }
        strips[k].extend(joined.into_iter().filter(|(s, t)| t - s > POINT_EPS).map(
            |(from, to)| Band {
                n,
                lo,
                hi,
                from,
                to,
            },
        ));
    }
    for (k, &level) in levels.iter().enumerate() {
        let over = sweep_of(k);
        // The walls of this height, each strip once and all along: also
        // the strip of a wall without length, which has no stretch of its
        // own to bound it by.
        let mut bands: Vec<Band> = Vec::new();
        // Where a strip ends at the end of its wall (`reach_along`).
        let mut ends: Vec<Line> = Vec::new();
        // The strip beyond the wall without an overhang that bounds it:
        // only the stretch in front of that wall is left out.
        let mut beyond: Vec<Band> = Vec::new();
        for (gi, g) in groups
            .iter()
            .enumerate()
            .filter(|(_, g)| height(g) == Some(k))
        {
            let n = g.u.left();
            let (lo, hi) = (n.dot(g.a) - g.overhang, n.dot(g.a));
            let (from, to, past) = reach_along(&groups, gi);
            beyond.extend(past.into_iter().map(|(from, to)| Band {
                n,
                lo,
                hi,
                from,
                to,
            }));
            let same = |o: &Band| {
                (o.n - n).len() <= PARALLEL_EPS
                    && (o.lo - lo).abs() <= POINT_EPS
                    && (o.hi - hi).abs() <= POINT_EPS
            };
            match bands.iter_mut().find(|o| same(o)) {
                // One strip for walls in one line: bounded only where
                // each of them is.
                Some(o) => {
                    o.from = o.from.min(from);
                    o.to = o.to.max(to);
                }
                None => bands.push(Band {
                    n,
                    lo,
                    hi,
                    from,
                    to,
                }),
            }
            if let Some(&own) = over.lead.get(g.lead) {
                ends.extend(strip_ends(g, from, to, own));
            }
        }
        bands.extend(beyond);
        let bands = &bands;
        let later: Vec<Band> = strips[k + 1..].iter().flatten().cloned().collect();
        // An eave so high that the roof closes below it has no plane
        // for its overhang to be the lower end of.
        let found = bare.len();
        bare.extend((0..m).filter(|&i| {
            let g = &groups[i];
            g.met
                && g.eave_wall
                && !g.point
                && (g.level - level).abs() <= LEVEL_EPS
                && !over
                    .faces
                    .iter()
                    .any(|f| over.lead.get(g.lead) == Some(&f.wall))
        }));
        if bare.len() > found {
            return Err(RoofError::NotCovered(BARE));
        }
        let own: Vec<usize> = groups
            .iter()
            .filter(|g| g.back && g.eave_wall && (g.level - level).abs() <= LEVEL_EPS)
            .filter_map(|g| over.lead.get(g.lead).copied())
            .collect();
        let beside = beside_planes(&groups, level, over, &below);
        let drawn = overhangs(&mut parts, over, bands, &later, &own, &beside, k + 1)?;
        lines.extend(over.lines.iter().map(|l| (k + 1, l.clone())));
        lines.extend(drawn.into_iter().map(|l| (k + 1, l)));
        lines.extend(ends.into_iter().map(|l| (k + 1, l)));
    }
    let mut roof = Roof {
        outline: top.outline.clone(),
        lead: below.lead.clone(),
        uprights: below.uprights.clone(),
        events,
        ..Roof::default()
    };
    let leaning = groups.iter().any(leans);
    let (under, over_leaning) = together(&parts, &roof.outline, leaning)?;
    roof.under_overhangs = under;
    // The lines of each sweep along the pieces taken from it.
    let mut kept: Vec<Line> = Vec::new();
    for (layer, l) in &lines {
        for (s, t) in along(&parts, l, *layer) {
            let piece = stretch(l, s, t);
            // A line two sweeps have is counted once.
            let mut rest = vec![piece];
            crate::work::tick(kept.len());
            for o in kept.iter().filter(|o| o.kind == l.kind) {
                rest = rest
                    .into_iter()
                    .flat_map(|r| match lying_on(&r, o) {
                        Some(c) => less(&r, c),
                        None => vec![r],
                    })
                    .collect();
            }
            kept.extend(rest);
        }
    }
    roof.lines = join_lines(kept);
    // The pieces of one plane that lie side by side are one face.
    let mut cover = 0.0;
    let mut done = vec![false; parts.len()];
    for i in 0..parts.len() {
        crate::work::tick(parts.len());
        if done[i] {
            continue;
        }
        let same: Vec<usize> = (i..parts.len())
            .filter(|&j| {
                !done[j]
                    && parts[j].wall == parts[i].wall
                    && parts[j].segment == parts[i].segment
                    && one_plane(&parts[i].plane, &parts[j].plane, &parts[j].plan)
            })
            .collect();
        for &j in &same {
            done[j] = true;
            cover += signed_area(&parts[j].plan);
        }
        // Each set of pieces that lie side by side is joined by itself, so
        // a piece that only touches another at a corner does not keep the
        // rest from being joined, however the pieces were cut.
        // A piece cut down to no area is none.
        let same: Vec<usize> = same
            .into_iter()
            .filter(|&j| {
                parts[j].whole.is_some()
                    || signed_area(&parts[j].plan).abs() > BESIDE_EPS * BESIDE_EPS
            })
            .collect();
        for set in side_by_side(&parts, &same) {
            joined_faces(&parts, &set, &mut roof.faces);
        }
    }
    without_seams(&mut roof);
    // The faces that lean take their plan off again in the check: they
    // must be the ones the planes lie over each other at.
    let leant: f64 = roof.uprights.iter().map(|u| plan_area(&u.polygon)).sum();
    if (leant + over_leaning).abs() > AREA_EPS * cover.abs().max(1.0) {
        return Err(RoofError::NotCovered(LEANS_UNDER));
    }
    check(roof, cover + leant)
}

/// An eave wall that stands back, with the walls in its direction whose
/// eave lines it reaches out to or past and the lower walls that run in
/// under its overhang (MODEL-017).
struct Beside {
    /// The wall's plane, as the sweep of the height at hand names it.
    own: usize,
    /// Its direction.
    u: V2,
    /// Eave walls in its direction whose eave lines are not in front of
    /// its own, as that sweep names them.
    parallel: Vec<usize>,
    /// The walls beside it at an inside corner with a lower eave, as the
    /// sweep below the overhangs names them.
    lower: Vec<usize>,
    /// The heights of its profile's knots: segment `s` of its plane lies
    /// between knot `s - 1` and knot `s` (MODEL-006).
    knots: Vec<f64>,
    /// Its own strip, between its wall line and its eave line along the
    /// wall.
    band: Band,
}

/// For every eave wall that stands back with its eave at or below
/// `level`: the eave walls in its direction whose eave lines are not in
/// front of its own, and the walls with a lower eave that meet it at an
/// inside corner (MODEL-017). A wall with a lower eave counts too: the
/// overhangs of a higher eave take the strip of their walls all along,
/// so a plane beside the wall can also come in there, above the height
/// of the wall's own eave.
fn beside_planes(groups: &[Group], level: f64, over: &Roof, below: &Roof) -> Vec<Beside> {
    let m = groups.len();
    let eave_of = |g: &Group| g.profile.first_knot().filter(|_| g.eave_wall);
    let mut out = Vec::new();
    for (w, g) in groups.iter().enumerate() {
        if !(g.back && g.eave_wall && !g.point && g.level <= level + LEVEL_EPS) {
            continue;
        }
        let Some(own) = over.lead.get(g.lead).copied() else {
            continue;
        };
        // Only walls the overhang can reach beside it: along the outline
        // from the wall, those in its line, and past the sides that turn
        // away from it (not back against it) the first wall in its
        // direction again. A wall in
        // that direction further on stands elsewhere: its plane is not
        // beside this overhang (math review own-core-35, MATH-003).
        let in_line =
            |o: &Group| same_direction(o.u, g.u) && g.u.left().dot(o.a - g.a).abs() <= POINT_EPS;
        let mut near: Vec<usize> = Vec::new();
        for d in [1, m - 1] {
            let mut j = (w + d) % m;
            while j != w && (groups[j].point || in_line(&groups[j])) {
                crate::work::tick(1);
                near.push(j);
                j = (j + d) % m;
            }
            // A side that turns back against the wall's direction is the
            // far side of another notch: the overhang does not reach on.
            while j != w
                && (groups[j].point
                    || !same_direction(groups[j].u, g.u) && groups[j].u.dot(g.u) > -POINT_EPS)
            {
                crate::work::tick(1);
                j = (j + d) % m;
            }
            if j != w && same_direction(groups[j].u, g.u) {
                near.push(j);
            }
        }
        let parallel: Vec<usize> = near
            .iter()
            .map(|&j| (j, &groups[j]))
            .filter(|&(j, o)| {
                j != w
                    && !o.point
                    && same_direction(o.u, g.u)
                    && eave_of(o).is_some()
                    // Its eave line is not in front of the wall's: the
                    // wall's overhang reaches out to or past it.
                    && line(g) <= line(o) + POINT_EPS
            })
            .filter_map(|(_, o)| over.lead.get(o.lead).copied())
            .filter(|&l| l != own)
            .collect();
        // The walls beside it, past walls without length and walls
        // without an overhang in its wall line, at an inside corner and
        // with an eave lower than its own.
        let bare = |o: &Group| {
            o.overhang <= POINT_EPS
                && same_direction(o.u, g.u)
                && g.u.left().dot(o.a - g.a).abs() <= POINT_EPS
        };
        let mut lower = Vec::new();
        for d in [1, m - 1] {
            let mut j = (w + d) % m;
            while j != w && (groups[j].point || bare(&groups[j])) {
                j = (j + d) % m;
            }
            let o = &groups[j];
            let turn = if d == 1 {
                g.u.cross(o.u)
            } else {
                o.u.cross(g.u)
            };
            if j != w
                && turn < -PARALLEL_EPS
                && eave_of(o).is_some_and(|z| z < g.level - DRAWN_EPS)
                && let Some(&l) = below.lead.get(o.lead)
            {
                lower.push(l);
            }
        }
        if !parallel.is_empty() && !lower.is_empty() {
            out.push(Beside {
                own,
                u: g.u,
                parallel,
                lower,
                knots: g.profile.knots().iter().map(|k| k.z).collect(),
                band: {
                    let n = g.u.left();
                    let t = n.left();
                    let (ta, tb) = (t.dot(g.a), t.dot(g.b));
                    Band {
                        n,
                        lo: line(g),
                        hi: n.dot(g.a),
                        from: ta.min(tb),
                        to: ta.max(tb),
                    }
                },
            });
        }
    }
    out
}

const LEANS_UNDER: &str = "a wall leaning outward on a roof with a lower roof under an overhang";
const ENDS: &str = "the overhang of a higher eave ends above a lower roof";
const BARE: &str = "the overhang of a higher eave has no plane";

/// A piece of the roof's surface while the roof is put together from
/// several sweeps (MODEL-017).
struct Part {
    wall: usize,
    segment: usize,
    slope: f64,
    plane: Plane,
    /// Its outline in plan, counter-clockwise.
    plan: Vec<V2>,
    /// The face as its sweep made it, while nothing is cut off it.
    whole: Option<Vec<[f64; 3]>>,
    /// 0: the roof below the overhangs; `k`: an overhang of the `k`-th
    /// eave height.
    layer: usize,
}

impl Part {
    fn of(f: &Face, layer: usize) -> Result<Option<Part>, RoofError> {
        let plan = clean(
            &f.polygon
                .iter()
                .map(|p| V2::new(p[0], p[1]))
                .collect::<Vec<_>>(),
        );
        if plan.len() < 3 {
            return Ok(None);
        }
        let plane = Plane::of(&f.polygon).ok_or(RoofError::Internal("a face has no plane"))?;
        Ok(Some(Part {
            wall: f.wall,
            segment: f.segment,
            slope: f.slope,
            plane,
            plan,
            whole: Some(f.polygon.clone()),
            layer,
        }))
    }

    /// The piece as convex pieces.
    fn convex(&self) -> Result<Vec<Poly>, RoofError> {
        if self.whole.is_none() {
            return Ok(vec![self.plan.iter().map(|q| (*q, Tag::Inner)).collect()]);
        }
        triangles(&self.plan, |_| Tag::Inner)
    }

    /// The same piece with another outline.
    fn cut(&self, plan: &Poly) -> Part {
        Part {
            plan: plan.iter().map(|(q, _)| *q).collect(),
            whole: None,
            ..*self
        }
    }

    fn bounds(&self) -> [f64; 4] {
        bounds(&self.plan)
    }

    fn face(&self) -> Face {
        let polygon: Vec<[f64; 3]> = match &self.whole {
            Some(p) => p.clone(),
            None => self
                .plan
                .iter()
                .map(|q| [q.x, q.y, self.plane.at(*q)])
                .collect(),
        };
        Face {
            wall: self.wall,
            segment: self.segment,
            slope: self.slope,
            area: area3(&polygon),
            polygon,
        }
    }
}

fn bounds(p: &[V2]) -> [f64; 4] {
    p.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)],
    )
}

fn apart(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] > b[2] + POINT_EPS
        || b[0] > a[2] + POINT_EPS
        || a[1] > b[3] + POINT_EPS
        || b[1] > a[3] + POINT_EPS
}

/// Two planes are one over the points `at`: heights and pitches come with
/// four decimals (`SEAM_EPS`).
fn one_plane(a: &Plane, b: &Plane, at: &[V2]) -> bool {
    at.iter().all(|q| (a.at(*q) - b.at(*q)).abs() <= SEAM_EPS)
}

/// Two planes are one as drawn: parallel, and no more than `DRAWN_EPS`
/// apart (MODEL-013).
fn one_as_drawn(a: &Plane, b: &Plane) -> bool {
    (a.g - b.g).len() <= SEAM_EPS && (a.c - b.c).abs() <= DRAWN_EPS
}

/// The part of the convex `poly` where `upper` lies more than `by` above
/// `lower` (with a negative `by`: not more than that below it).
fn where_above(poly: &Poly, upper: &Plane, lower: &Plane, by: f64) -> Poly {
    let d = upper.g - lower.g;
    let l = d.len();
    if l <= PARALLEL_EPS {
        return if upper.c - lower.c > by {
            poly.clone()
        } else {
            Vec::new()
        };
    }
    // upper - lower = d·p + dc > by  <=>  -d·p <= dc - by
    clip(
        poly,
        d * (-1.0 / l),
        (upper.c - lower.c - by) / l,
        Tag::Inner,
    )
}

/// The strip between the wall line and the eave line of a wall that
/// stands back, `lo <= n·p <= hi` with the eave line at `lo`, along one
/// stretch of that line: `from <= n x p <= to`.
#[derive(Clone)]
struct Band {
    n: V2,
    lo: f64,
    hi: f64,
    from: f64,
    to: f64,
}

impl Band {
    /// What of `x` lies in the band, and the rest of it.
    fn split(&self, x: &Poly) -> (Poly, Vec<Poly>) {
        let t = self.n.left();
        let strip = clip(
            &clip(x, self.n, self.hi, Tag::Inner),
            -self.n,
            -self.lo,
            Tag::Inner,
        );
        let mut rest = vec![
            clip(x, -self.n, -self.hi, Tag::Inner),
            clip(x, self.n, self.lo, Tag::Inner),
        ];
        // Each end bounds it by itself: a strip may end at one end of
        // its wall and go on round the other.
        let mut within = strip;
        if self.to.is_finite() {
            rest.push(clip(&within, -t, -self.to, Tag::Inner));
            within = clip(&within, t, self.to, Tag::Inner);
        }
        if self.from.is_finite() {
            rest.push(clip(&within, t, self.from, Tag::Inner));
            within = clip(&within, -t, -self.from, Tag::Inner);
        }
        rest.retain(|r| !r.is_empty());
        (within, rest)
    }
}

/// Adds the overhangs of one eave height to `parts` (MODEL-017): what the
/// sweep `over` has within `bands` that the roof does not have yet. Under
/// one of them stays only what comes in under its edge.
fn overhangs(
    parts: &mut Vec<Part>,
    over: &Roof,
    bands: &[Band],
    later: &[Band],
    own: &[usize],
    beside: &[Beside],
    layer: usize,
) -> Result<Vec<Line>, RoofError> {
    let mut new: Vec<Part> = Vec::new();
    for f in &over.faces {
        crate::work::tick(bands.len() + later.len() + parts.len());
        let Some(whole) = Part::of(f, layer)? else {
            continue;
        };
        // What of the face lies within the bands, every point once.
        let mut found: Vec<Poly> = Vec::new();
        let mut rest = whole.convex()?;
        for b in bands {
            let mut outside = Vec::with_capacity(rest.len());
            for x in &rest {
                let (within, beyond) = b.split(x);
                if within.is_empty() {
                    outside.push(x.clone());
                    continue;
                }
                found.push(within);
                outside.extend(beyond);
            }
            rest = outside;
        }
        // What lies between the wall line and the eave line of a higher
        // wall too is taken with that wall's height, from the sweep in
        // which both stand on their eave lines; but for the planes of
        // the walls of this height, whose overhangs run on under it.
        let later: &[Band] = if own.contains(&f.wall) { &[] } else { later };
        for b in later {
            found = found.iter().flat_map(|x| b.split(x).1).collect();
        }
        if found.is_empty() {
            continue;
        }
        // Without what the roof has of this plane already.
        for s in parts.iter() {
            if !one_plane(&s.plane, &whole.plane, &s.plan) || apart(s.bounds(), whole.bounds()) {
                continue;
            }
            for c in s.convex()? {
                found = found.iter().flat_map(|x| cut_out(x, &c)).collect();
            }
        }
        // An overhang lies above whatever is under it.
        for x in &found {
            crate::work::tick(parts.len());
            let at: Vec<V2> = x.iter().map(|(q, _)| *q).collect();
            for s in parts.iter() {
                if apart(s.bounds(), bounds(&at)) || one_plane(&s.plane, &whole.plane, &at) {
                    continue;
                }
                for c in s.convex()? {
                    let both = common(x, &c);
                    if both.is_empty() {
                        continue;
                    }
                    let under = where_above(&both, &s.plane, &whole.plane, SEAM_EPS);
                    if area(&under) > BESIDE_EPS * BESIDE_EPS
                        && under
                            .iter()
                            .any(|(q, _)| s.plane.at(*q) - whole.plane.at(*q) > 2.0 * BESIDE_EPS)
                    {
                        return Err(RoofError::NotCovered(ENDS));
                    }
                }
            }
        }
        new.extend(found.iter().map(|x| whole.cut(x)));
    }
    // Over a lower roof that runs in under the overhang of a wall, the
    // overhang is that wall's own plane. The sweep of its height puts the
    // plane of a wall parallel to it there where the lower wall has no
    // side in the eave outline; that plane lies beside the wall's, not
    // over the lower roof. `carried` names the pieces of the wall's plane
    // put there, and the lower walls they lie over.
    let mut put: Vec<(Part, &[usize])> = Vec::new();
    let mut drawn: Vec<Line> = Vec::new();
    for b in beside {
        // The wall's surface segment by segment: each segment's plane
        // between the heights of its knots (MODEL-006).
        let mut segments: Vec<(Part, f64, f64)> = Vec::new();
        for face in over.faces.iter().filter(|f| f.wall == b.own) {
            if segments.iter().any(|(s, _, _)| s.segment == face.segment) {
                continue;
            }
            let Some(wall) = Part::of(face, layer)? else {
                continue;
            };
            let lo = face
                .segment
                .checked_sub(1)
                .filter(|k| *k >= 1)
                .and_then(|k| b.knots.get(k))
                .copied()
                .unwrap_or(f64::NEG_INFINITY);
            let hi = b.knots.get(face.segment).copied().unwrap_or(f64::INFINITY);
            segments.push((wall, lo, hi));
        }
        segments.sort_by_key(|(s, _, _)| s.segment);
        let Some(eave) = segments.first().map(|(s, _, _)| s.plane) else {
            continue;
        };
        let mut kept: Vec<Part> = Vec::with_capacity(new.len());
        crate::work::tick(new.len() * (1 + parts.len()));
        for r in new.drain(..) {
            if !b.parallel.contains(&r.wall) {
                kept.push(r);
                continue;
            }
            // A parallel plane no more than `DRAWN_EPS` from the wall's
            // is the wall's own as drawn (MODEL-013): carried over the
            // lower roof as it is, it parts nothing from the wall's. Only
            // where the wall's surface is that one plane: a pitch break
            // above the eave is the wall's own (MODEL-006).
            let as_drawn = one_as_drawn(&r.plane, &eave) && b.knots.len() <= 1;
            let itself: [(Part, f64, f64); 1];
            let segments: &[(Part, f64, f64)] = if as_drawn {
                let whole: Poly = r.plan.iter().map(|q| (*q, Tag::Inner)).collect();
                itself = [(r.cut(&whole), f64::NEG_INFINITY, f64::INFINITY)];
                &itself
            } else {
                &segments
            };
            let mut moved = false;
            let mut rest = r.convex()?;
            for s in parts
                .iter()
                .filter(|s| s.layer == 0 && b.lower.contains(&s.wall))
            {
                if apart(s.bounds(), r.bounds()) {
                    continue;
                }
                for c in s.convex()? {
                    let mut left = Vec::with_capacity(rest.len());
                    for x in &rest {
                        let both = common(x, &c);
                        if area(&both) <= BESIDE_EPS * BESIDE_EPS {
                            left.push(x.clone());
                            continue;
                        }
                        // The parallel plane goes over all of the lower
                        // face: it lies beside the overhang. The wall's
                        // own plane is put where it is above the lower
                        // roof; elsewhere the lower roof is open.
                        left.extend(cut_out(x, &both));
                        moved = true;
                        for (wall, lo, hi) in segments {
                            let flat = |z: f64| Plane {
                                g: V2::new(0.0, 0.0),
                                c: z,
                            };
                            let mut zone = where_above(&both, &wall.plane, &s.plane, 0.0);
                            if lo.is_finite() {
                                zone = where_above(&zone, &wall.plane, &flat(*lo), 0.0);
                            }
                            if hi.is_finite() {
                                zone = where_above(&zone, &flat(*hi), &wall.plane, 0.0);
                            }
                            if area(&zone) <= BESIDE_EPS * BESIDE_EPS {
                                continue;
                            }
                            edges_of(&zone, wall, *lo, b, s, &mut drawn);
                            put.push((wall.cut(&zone), &b.lower));
                        }
                    }
                    rest = left;
                }
            }
            // Within the wall's own strip the overhang is the wall's own
            // surface, built as drawn: where its segment above a pitch
            // break rises over the parallel plane, that plane does not
            // come in under it (MODEL-006, MODEL-017).
            if !as_drawn && b.knots.len() > 1 {
                let mut left = Vec::with_capacity(rest.len());
                for x in &rest {
                    crate::work::tick(segments.len());
                    let (within, beyond) = b.band.split(x);
                    if area(&within) <= BESIDE_EPS * BESIDE_EPS {
                        left.push(x.clone());
                        continue;
                    }
                    left.extend(beyond);
                    moved = true;
                    for (wall, lo, hi) in segments {
                        let flat = |z: f64| Plane {
                            g: V2::new(0.0, 0.0),
                            c: z,
                        };
                        let mut zone = within.clone();
                        if lo.is_finite() {
                            zone = where_above(&zone, &wall.plane, &flat(*lo), 0.0);
                        }
                        if hi.is_finite() {
                            zone = where_above(&zone, &flat(*hi), &wall.plane, 0.0);
                        }
                        if area(&zone) > BESIDE_EPS * BESIDE_EPS {
                            put.push((wall.cut(&zone), &[]));
                        }
                    }
                }
                rest = left;
            }
            if moved {
                kept.extend(
                    rest.iter()
                        .filter(|x| area(x) > BESIDE_EPS * BESIDE_EPS)
                        .map(|x| r.cut(x)),
                );
            } else {
                kept.push(r);
            }
        }
        new = kept;
    }
    let mut carried: Vec<(usize, &[usize])> = Vec::with_capacity(put.len());
    for (piece, lower) in put {
        carried.push((new.len(), lower));
        new.push(piece);
    }
    // The edges of the overhangs: the stretches of the walls' eave lines
    // along which their sweep has a line, each as (band, from, to) along
    // the band.
    let on = |b: &Band, q: V2| (b.n.dot(q) - b.lo).abs() <= 16.0 * POINT_EPS;
    let along = |b: &Band, q: V2| b.n.cross(q);
    let mut edges: Vec<(usize, f64, f64)> = Vec::new();
    for l in &over.lines {
        crate::work::tick(bands.len());
        let (p, q) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
        for (k, b) in bands.iter().enumerate() {
            if on(b, p) && on(b, q) {
                let (s, t) = (along(b, p), along(b, q));
                edges.push((k, s.min(t), s.max(t)));
            }
        }
    }
    // What a plane has under the overhangs, and whether it comes in under
    // their edge: along a stretch of that edge it is below the overhang.
    // Planes that only meet there, as two from eaves at one height do at
    // the corner of their eave lines, do not lie over each other.
    struct Under {
        part: usize,
        plane: (usize, usize, usize),
        poly: Poly,
        at_edge: bool,
    }
    let mut under: Vec<Under> = Vec::new();
    for (i, s) in parts.iter().enumerate() {
        crate::work::tick(new.len());
        let mut pieces: Option<Vec<Poly>> = None;
        for r in &new {
            if apart(s.bounds(), r.bounds()) {
                continue;
            }
            let poly: Poly = r.plan.iter().map(|q| (*q, Tag::Inner)).collect();
            // Also where the two are at one height: the valley of the
            // overhang with a plane it meets.
            let covered = where_above(&poly, &r.plane, &s.plane, -SEAM_EPS);
            if covered.is_empty() {
                continue;
            }
            if pieces.is_none() {
                pieces = Some(s.convex()?);
            }
            for c in pieces.iter().flatten() {
                let both = common(c, &covered);
                if area(&both) <= POINT_EPS * POINT_EPS {
                    continue;
                }
                let m = both.len();
                let carries = carried
                    .iter()
                    .any(|(k, lower)| std::ptr::eq(r, &new[*k]) && lower.contains(&s.wall));
                let at_edge = carries
                    || (0..m).any(|k| {
                        let (a, b) = (both[k].0, both[(k + 1) % m].0);
                        [a, b]
                            .iter()
                            .any(|q| r.plane.at(*q) - s.plane.at(*q) > 2.0 * SEAM_EPS)
                            && edges.iter().any(|&(e, from, to)| {
                                let band = &bands[e];
                                on(band, a) && on(band, b) && {
                                    let (s, t) = (along(band, a), along(band, b));
                                    s.max(t).min(to) - s.min(t).max(from) > BESIDE_EPS
                                }
                            })
                    });
                under.push(Under {
                    part: i,
                    plane: (s.wall, s.segment, s.layer),
                    poly: both,
                    at_edge,
                });
            }
        }
    }
    // What one plane has there side by side comes in together.
    let mut group: Vec<usize> = (0..under.len()).collect();
    fn root(group: &mut [usize], mut k: usize) -> usize {
        while group[k] != k {
            group[k] = group[group[k]];
            k = group[k];
        }
        k
    }
    let boxes: Vec<[f64; 4]> = under
        .iter()
        .map(|u| bounds(&u.poly.iter().map(|(q, _)| *q).collect::<Vec<_>>()))
        .collect();
    for i in 0..under.len() {
        crate::work::tick(under.len());
        for j in i + 1..under.len() {
            if under[i].plane == under[j].plane
                && !apart(boxes[i], boxes[j])
                && share_a_side(&under[i].poly, &under[j].poly)
            {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                group[a] = b;
            }
        }
    }
    let mut comes_in = vec![false; under.len()];
    for (k, u) in under.iter().enumerate() {
        if u.at_edge {
            let g = root(&mut group, k);
            comes_in[g] = true;
        }
    }
    let stays: Vec<bool> = (0..under.len())
        .map(|k| {
            let g = root(&mut group, k);
            comes_in[g]
        })
        .collect();
    let mut out: Vec<Part> = Vec::with_capacity(parts.len() + new.len());
    for (i, s) in parts.drain(..).enumerate() {
        crate::work::tick(under.len());
        let cutters: Vec<&Poly> = under
            .iter()
            .zip(&stays)
            .filter(|(u, stays)| u.part == i && !**stays)
            .map(|(u, _)| &u.poly)
            .collect();
        if cutters.is_empty() {
            out.push(s);
            continue;
        }
        let mut pieces = s.convex()?;
        let before: f64 = pieces.iter().map(area).sum();
        for c in &cutters {
            pieces = pieces.iter().flat_map(|x| cut_out(x, c)).collect();
        }
        let after: f64 = pieces.iter().map(area).sum();
        if before - after <= BESIDE_EPS * BESIDE_EPS {
            out.push(s);
        } else {
            out.extend(pieces.iter().map(|x| s.cut(x)));
        }
    }
    out.extend(new);
    *parts = out;
    Ok(drawn)
}

/// The sides of a piece of a wall's own plane carried over a lower roof
/// (MODEL-017), as lines: where the wall's plane and the lower plane are
/// at one height a valley, level at its foot an eave (a break where the
/// piece is of a segment above the eave, `lo`), otherwise a verge. Those
/// that lie beside more of the plane are no lines of the roof and are
/// dropped where the lines are put together.
fn edges_of(x: &Poly, wall: &Part, lo: f64, b: &Beside, lower: &Part, out: &mut Vec<Line>) {
    let plane = &wall.plane;
    let m = x.len();
    let ccw = area(x) > 0.0;
    for i in 0..m {
        let (p, q) = (x[i].0, x[(i + 1) % m].0);
        let Some(d) = (q - p).unit() else { continue };
        if (q - p).len() <= POINT_EPS {
            continue;
        }
        let (zp, zq) = (plane.at(p), plane.at(q));
        // The inside of the piece lies on this side of the edge.
        let inward = if ccw { d.left() } else { -d.left() };
        let level_with =
            |o: &Plane| (zp - o.at(p)).abs() <= SURFACE_EPS && (zq - o.at(q)).abs() <= SURFACE_EPS;
        if level_with(&lower.plane) && !flat(zq - zp, (q - p).len()) {
            let (a, b2) = if zp <= zq {
                ((p, zp), (q, zq))
            } else {
                ((q, zq), (p, zp))
            };
            out.push(Line {
                kind: LineKind::Valley,
                a: [a.0.x, a.0.y, a.1],
                b: [b2.0.x, b2.0.y, b2.1],
                walls: [Some(b.own), Some(lower.wall)],
            });
            continue;
        }
        let kind = if flat(zq - zp, (q - p).len()) {
            if plane.g.dot(inward) <= 0.0 {
                continue;
            }
            if lo.is_finite() && (zp - lo).abs() <= SEAM_EPS {
                LineKind::Break
            } else {
                LineKind::Eave
            }
        } else if d.dot(b.u).abs() <= PARALLEL_EPS.sqrt() {
            if inward.dot(b.u) > 0.0 {
                LineKind::VergeLeft
            } else {
                LineKind::VergeRight
            }
        } else {
            LineKind::VergeOblique
        };
        out.push(Line {
            kind,
            a: [p.x, p.y, zp],
            b: [q.x, q.y, zq],
            walls: [Some(b.own), None],
        });
    }
}

/// The faces of the pieces `set` of one plane that lie side by side: their
/// outline where they join into simple outlines. Where they do not (they
/// would close round a hole), the face as its sweep made it stays by
/// itself and the pieces cut from other sweeps are joined without it.
fn joined_faces(parts: &[Part], set: &[usize], out: &mut Vec<Face>) {
    let union_of = |set: &[usize], out: &mut Vec<Face>| {
        let plans: Vec<Vec<V2>> = set.iter().map(|&j| parts[j].plan.clone()).collect();
        match union(&plans).filter(|_| set.len() > 1) {
            Some(rings) => {
                out.extend(rings.iter().map(|r| {
                    let plan: Poly = r.iter().map(|q| (*q, Tag::Inner)).collect();
                    parts[set[0]].cut(&plan).face()
                }));
                true
            }
            None => false,
        }
    };
    if set.len() < 2 || union_of(set, out) {
        if set.len() < 2 {
            out.extend(set.iter().map(|&j| parts[j].face()));
        }
        return;
    }
    let (swept, cut): (Vec<usize>, Vec<usize>) =
        set.iter().partition(|&&j| parts[j].whole.is_some());
    if swept.is_empty() || cut.len() < 2 {
        out.extend(set.iter().map(|&j| parts[j].face()));
        return;
    }
    out.extend(swept.iter().map(|&j| parts[j].face()));
    for sub in side_by_side(parts, &cut) {
        if !union_of(&sub, out) {
            out.extend(sub.iter().map(|&j| parts[j].face()));
        }
    }
}

/// The pieces `of` of `parts` in sets that lie side by side: two pieces
/// are in one set where a chain of pieces, each sharing a side with the
/// next, joins them. Each set in the order of its first piece.
fn side_by_side(parts: &[Part], of: &[usize]) -> Vec<Vec<usize>> {
    let polys: Vec<Poly> = of
        .iter()
        .map(|&j| parts[j].plan.iter().map(|q| (*q, Tag::Inner)).collect())
        .collect();
    let boxes: Vec<[f64; 4]> = of.iter().map(|&j| parts[j].bounds()).collect();
    let mut set: Vec<usize> = (0..of.len()).collect();
    fn root(set: &mut [usize], mut k: usize) -> usize {
        while set[k] != k {
            set[k] = set[set[k]];
            k = set[k];
        }
        k
    }
    for i in 0..of.len() {
        crate::work::tick(of.len());
        for j in i + 1..of.len() {
            if !apart(boxes[i], boxes[j]) && share_a_side(&polys[i], &polys[j]) {
                let (a, b) = (root(&mut set, i), root(&mut set, j));
                set[a.max(b)] = a.min(b);
            }
        }
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut first: Vec<Option<usize>> = vec![None; of.len()];
    for (k, &j) in of.iter().enumerate() {
        let r = root(&mut set, k);
        match first[r] {
            Some(s) => out[s].push(j),
            None => {
                first[r] = Some(out.len());
                out.push(vec![j]);
            }
        }
    }
    out
}

/// Whether two convex pieces lie side by side: a side of one runs along a
/// side of the other for more than `BESIDE_EPS`.
fn share_a_side(a: &Poly, b: &Poly) -> bool {
    let (n, m) = (a.len(), b.len());
    (0..n).any(|i| {
        let (p, q) = (a[i].0, a[(i + 1) % n].0);
        let Some(u) = (q - p).unit() else {
            return false;
        };
        let len = (q - p).len();
        (0..m).any(|j| {
            let (c, d) = (b[j].0, b[(j + 1) % m].0);
            u.cross(c - p).abs() <= 16.0 * POINT_EPS
                && u.cross(d - p).abs() <= 16.0 * POINT_EPS
                && {
                    let (s, t) = (u.dot(c - p), u.dot(d - p));
                    s.max(t).min(len) - s.min(t).max(0.0) > BESIDE_EPS
                }
        })
    })
}

/// MODEL-017: checks the roof put together from several sweeps and returns
/// the plan area that is roofed more than once. Every piece lies within
/// the eave outline, together they cover all of it, and where two lie over
/// each other the upper one is an overhang and lies above the lower one.
/// Anything else is an overhang the model cannot place.
fn together(parts: &[Part], outline: &[V2], leaning: bool) -> Result<(f64, f64), RoofError> {
    let whole = signed_area(outline);
    let tol = AREA_EPS * whole.abs().max(1.0);
    let boxes: Vec<[f64; 4]> = parts.iter().map(Part::bounds).collect();
    let mut cover = 0.0;
    for p in parts {
        let a = signed_area(&p.plan);
        if (overlap::common(&p.plan, outline, None) - a).abs() > tol {
            return Err(RoofError::NotCovered(ENDS));
        }
        cover += a;
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut twice = 0.0;
    let mut leant = 0.0;
    let mut one_sweep: Vec<(usize, usize)> = Vec::new();
    for i in 0..parts.len() {
        crate::work::tick(parts.len());
        for j in i + 1..parts.len() {
            if apart(boxes[i], boxes[j]) {
                continue;
            }
            let shared = overlap::common(&parts[i].plan, &parts[j].plan, None);
            if shared.abs() <= tol * 1e-2 {
                continue;
            }
            // Only an overhang lies over another piece, and above it; in
            // one sweep only a plane above a face that leans outward
            // (MODEL-023).
            let over = |lower: &Part, upper: &Part| {
                let above = Half {
                    n: upper.plane.g - lower.plane.g,
                    c: lower.plane.c - upper.plane.c - 16.0 * POINT_EPS,
                };
                (overlap::common(&parts[i].plan, &parts[j].plan, Some(above)) - shared).abs()
                    <= tol * 1e-2
            };
            let fine = if parts[i].layer == parts[j].layer {
                leaning && (over(&parts[i], &parts[j]) || over(&parts[j], &parts[i]))
            } else if parts[i].layer < parts[j].layer {
                over(&parts[i], &parts[j])
            } else {
                over(&parts[j], &parts[i])
            };
            if !fine {
                return Err(RoofError::NotCovered(ENDS));
            }
            // What lies over a leaning face the faces that lean take
            // off again in the roof's own check.
            if parts[i].layer == parts[j].layer {
                // Only below the overhangs: the leaning faces of an
                // overhang's own sweep are not carried into the roof.
                if parts[i].layer != 0 {
                    return Err(RoofError::NotCovered(LEANS_UNDER));
                }
                leant += shared;
                one_sweep.push((i, j));
            } else {
                twice += shared;
            }
            pairs.push((i, j));
        }
    }
    // Three over each other: under the overhangs of two heights, or the
    // two planes at a leaning face under one overhang. The first lie
    // under an overhang three times over, the second twice.
    let mut thrice = 0.0;
    let mut counted = 0.0;
    for (a, &(i, j)) in pairs.iter().enumerate() {
        crate::work::tick(pairs.len());
        for &(k, l) in &pairs[a + 1..] {
            if k == i && pairs.contains(&(j, l)) {
                let all = overlap::common3(&parts[i].plan, &parts[j].plan, &parts[l].plan);
                thrice += all;
                let lean = [(i, j), (i, l), (j, l)]
                    .iter()
                    .any(|p| one_sweep.contains(p));
                counted += if lean { all } else { 2.0 * all };
            }
        }
    }
    if (cover - twice - leant + thrice - whole).abs() > tol {
        return Err(RoofError::NotCovered(ENDS));
    }
    Ok((twice - counted, leant))
}

/// The stretches of the line `l` of the sweep `layer` (0 to 1 along it)
/// that are lines of the roof put together: a piece of the roof lies
/// beside it in its plane, for a line of an overhang's sweep a piece of
/// that overhang, and not one plane on both sides.
fn along(parts: &[Part], l: &Line, layer: usize) -> Vec<(f64, f64)> {
    let (p0, p1) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
    let d = p1 - p0;
    let len3 = l.length();
    if d.len() <= POINT_EPS || len3 <= POINT_EPS {
        return Vec::new();
    }
    let reach = [bounds(&[p0, p1])].map(|b| {
        [
            b[0] - BESIDE_EPS,
            b[1] - BESIDE_EPS,
            b[2] + BESIDE_EPS,
            b[3] + BESIDE_EPS,
        ]
    })[0];
    // The pieces whose plane the line lies in, and those parallel to one
    // of them that are one plane with it as drawn (MODEL-013).
    let near = |p: &Part, by: f64| {
        !apart(p.bounds(), reach)
            && (p.plane.at(p0) - l.a[2]).abs() <= by
            && (p.plane.at(p1) - l.b[2]).abs() <= by
    };
    let lying: Vec<&Part> = parts.iter().filter(|p| near(p, SEAM_EPS)).collect();
    let within: Vec<&Part> = parts
        .iter()
        .filter(|p| {
            near(p, SEAM_EPS)
                || (!apart(p.bounds(), reach)
                    && lying.iter().any(|o| one_as_drawn(&o.plane, &p.plane)))
        })
        .collect();
    let mut cuts = vec![0.0, 1.0];
    for p in &within {
        let m = p.plan.len();
        crate::work::tick(m);
        for i in 0..m {
            let (a, b) = (p.plan[i], p.plan[(i + 1) % m]);
            let e = b - a;
            let det = d.cross(e);
            if det.abs() <= PARALLEL_EPS * (d.len() * e.len()).max(POINT_EPS) {
                for q in [a, b] {
                    cuts.push((q - p0).dot(d) / d.dot(d));
                }
                continue;
            }
            cuts.push((a - p0).cross(e) / det);
        }
    }
    cuts.retain(|t| t.is_finite() && *t >= 0.0 && *t <= 1.0);
    cuts.sort_by(f64::total_cmp);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in cuts.windows(2) {
        let (s, t) = (w[0], w[1]);
        if (t - s) * len3 <= POINT_EPS {
            continue;
        }
        let mid = p0 + d * (0.5 * (s + t));
        // The pieces on the side `k` of the line here: those the line
        // runs through, and those with a side along it and their inside
        // on that side. No crossing lies between two cuts.
        let beside = |k: f64| -> Vec<&&Part> {
            within
                .iter()
                .filter(|p| match locate(&p.plan, mid) {
                    Where::Inside => true,
                    Where::Outside => false,
                    Where::OnSide => {
                        let m = p.plan.len();
                        (0..m).any(|i| {
                            let (a, b) = (p.plan[i], p.plan[(i + 1) % m]);
                            let e = b - a;
                            segment_distance(mid, a, b) <= 4.0 * POINT_EPS
                                && d.cross(e).abs()
                                    <= PARALLEL_EPS.sqrt() * (d.len() * e.len()).max(POINT_EPS)
                                && d.dot(e) * k > 0.0
                        })
                    }
                })
                .collect()
        };
        let (left, right) = (beside(1.0), beside(-1.0));
        // A line is drawn only beside a piece in its own plane: a plane
        // one as drawn with it only parts or hides it (MODEL-013).
        let own = |p: &&&Part| lying.iter().any(|o| std::ptr::eq::<Part>(*o, **p));
        if !left.iter().chain(&right).any(own) {
            continue;
        }
        if layer > 0 && !left.iter().chain(&right).any(|p| p.layer == layer) {
            continue;
        }
        // One plane going on on both sides is no line.
        // Two parallel planes no more than `DRAWN_EPS` apart are one as
        // drawn: no line lies between them (MODEL-013).
        let as_drawn = |a: &Part, b: &Part| one_as_drawn(&a.plane, &b.plane);
        let flat = left.first().is_some_and(|a| {
            !right.is_empty() && left.iter().chain(&right).all(|b| as_drawn(a, b))
        });
        // A plane that goes on over the line, with everything else that
        // ends on the line below it: a roof under an overhang ends there
        // on the underside of the overhang's plane (MODEL-017).
        let side = d.left() * (BESIDE_EPS / d.len());
        let has = |set: &[&&Part], b: &Part| set.iter().any(|o| std::ptr::eq::<Part>(**o, b));
        // Hidden under a plane is only what lies under that very plane:
        // two planes one as drawn are parted by the lines between them
        // here, and drop them together in `without_seams` (MODEL-013).
        let at = [mid];
        let same = |a: &Part, b: &Part| {
            one_plane(&a.plane, &b.plane, &at) && (a.plane.g - b.plane.g).len() <= SEAM_EPS
        };
        // The plane going on may lie on either side. Asked from one side
        // the test is the same as from the other: a plane `over` on the
        // left with its like `b` on the right is the plane `b` on the
        // right with its like `over` on the left, and every other part
        // lies under both or under neither (they are one plane to
        // `SEAM_EPS`), so a roof and its mirror image agree (MODEL-012).
        // So it is asked once (code review own-core-37: on 11,500
        // random roofs, 1,500 of them in every pose, the two sides never
        // disagreed in 370,000 lines found hidden).
        let over_from = |one: &[&&Part], other: &[&&Part]| {
            one.iter().any(|over| {
                other.iter().any(|b| same(over, b))
                    && left.iter().chain(&right).all(|b| {
                        if same(over, b) {
                            return true;
                        }
                        let k = match (has(&left, b), has(&right, b)) {
                            (true, false) => 1.0,
                            (false, true) => -1.0,
                            _ => return false,
                        };
                        let q = mid + side * k;
                        b.plane.at(q) < over.plane.at(q)
                    })
            })
        };
        let hidden = over_from(&left, &right);
        if flat || hidden {
            continue;
        }
        match out.last_mut() {
            Some(last) if (last.1 - s).abs() * len3 <= POINT_EPS => last.1 = t,
            _ => out.push((s, t)),
        }
    }
    out
}

/// The stretch of `l` from `s` to `t` (0 to 1 along it).
fn stretch(l: &Line, s: f64, t: f64) -> Line {
    let at = |k: f64| {
        [
            l.a[0] + (l.b[0] - l.a[0]) * k,
            l.a[1] + (l.b[1] - l.a[1]) * k,
            l.a[2] + (l.b[2] - l.a[2]) * k,
        ]
    };
    Line {
        a: at(s),
        b: at(t),
        ..l.clone()
    }
}

/// Where `b` lies on `a`, along `a` (0 to 1).
fn lying_on(a: &Line, b: &Line) -> Option<(f64, f64)> {
    let d = [a.b[0] - a.a[0], a.b[1] - a.a[1], a.b[2] - a.a[2]];
    let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if l2 <= POINT_EPS * POINT_EPS {
        return None;
    }
    let along = |p: [f64; 3]| {
        let v = [p[0] - a.a[0], p[1] - a.a[1], p[2] - a.a[2]];
        let t = (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / l2;
        let w = [v[0] - t * d[0], v[1] - t * d[1], v[2] - t * d[2]];
        (t, (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt())
    };
    let ((s, ds), (t, dt)) = (along(b.a), along(b.b));
    if ds > SEAM_EPS || dt > SEAM_EPS {
        return None;
    }
    let (lo, hi) = (s.min(t).max(0.0), s.max(t).min(1.0));
    ((hi - lo) * l2.sqrt() > POINT_EPS).then_some((lo, hi))
}

/// `l` without its stretch `cut` (0 to 1 along it).
fn less(l: &Line, cut: (f64, f64)) -> Vec<Line> {
    let len = l.length();
    let mut out = Vec::new();
    if cut.0 * len > POINT_EPS {
        out.push(stretch(l, 0.0, cut.0));
    }
    if (1.0 - cut.1) * len > POINT_EPS {
        out.push(stretch(l, cut.1, 1.0));
    }
    out
}

/// `from`, `to` and the stretches beyond of `reach_along`.
type Reach = (f64, f64, Vec<(f64, f64)>);

/// How far along its line the strip of group `w` reaches, `from <= n x p
/// <= to` with `n` its inward normal: past an end where the outline goes
/// on in its line with a wall drawn without an overhang (walls without
/// length between part nothing) the strip ends square at that end, since
/// in front of such a wall there is no roof but a lower roof's own
/// overhang (MODEL-017); elsewhere it is not bounded. With the stretches
/// of the strip beyond the far end of such a wall, which are not in front
/// of it (a bay beyond it lies in the strip within the walls).
fn reach_along(groups: &[Group], w: usize) -> Reach {
    let m = groups.len();
    let g = &groups[w];
    let n = g.u.left();
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut past = Vec::new();
    if g.point {
        return (from, to, past);
    }
    for (d, end) in [(1, g.b), (m - 1, g.a)] {
        let mut j = (w + d) % m;
        while j != w && groups[j].point {
            j = (j + d) % m;
        }
        let o = &groups[j];
        if j != w
            && !o.point
            && o.overhang <= POINT_EPS
            && same_direction(o.u, g.u)
            && n.dot(o.a - g.a).abs() <= POINT_EPS
        {
            // `n x p` falls along the wall's direction: its end `b` bounds
            // the strip from below, its end `a` from above.
            let c = n.cross(end);
            if d == 1 {
                from = from.max(c);
                past.push((f64::NEG_INFINITY, n.cross(o.b)));
            } else {
                to = to.min(c);
                past.push((n.cross(o.a), f64::INFINITY));
            }
        }
    }
    (from, to, past)
}

/// The verges where the strip of group `g` ends square at the end of its
/// wall (`reach_along`), from its eave line to its wall line, as lines of
/// its plane `own` in the sweep of its height, one per segment of its
/// profile within the overhang.
fn strip_ends(g: &Group, from: f64, to: f64, own: usize) -> Vec<Line> {
    let n = g.u.left();
    let mut out = Vec::new();
    let (Some(eave), Some((_, top, _))) = (g.profile.first_knot(), g.profile.delayed(g.overhang))
    else {
        return out;
    };
    let mut heights = vec![(0.0, eave)];
    for k in g.profile.knots().iter().skip(1) {
        let d = g.profile.offset(k.z);
        if d > POINT_EPS && d < g.overhang - POINT_EPS {
            heights.push((d, k.z));
        }
    }
    heights.push((g.overhang, top));
    let lo = n.dot(g.a) - g.overhang;
    for (c, kind) in [(from, LineKind::VergeRight), (to, LineKind::VergeLeft)] {
        if !c.is_finite() {
            continue;
        }
        // The point of the line `n·p = k` at `n x p = c`.
        let at = |k: f64| n * k + n.left() * c;
        for pair in heights.windows(2) {
            let (p, q) = (at(lo + pair[0].0), at(lo + pair[1].0));
            out.push(Line {
                kind,
                a: [p.x, p.y, pair[0].1],
                b: [q.x, q.y, pair[1].1],
                walls: [Some(own), None],
            });
        }
    }
    out
}

fn line(g: &Group) -> f64 {
    g.u.left().dot(g.a) - g.overhang
}

/// One sweep of the roof and what its edges are.
struct Layer {
    out: Sweep,
    owner: Vec<Option<usize>>,
    /// Segments of a wall's profile below the first one of its edge.
    shift: Vec<usize>,
    /// The plan area the sweep covers.
    area: f64,
}

/// Sweeps the roof from `outline`. The walls of `stands` stay on their
/// wall lines until their planes are over them (MODEL-017).
fn layer(
    groups: &[Group],
    plane: &[usize],
    loops: &[Outline],
    stands: &[bool],
) -> Result<Layer, RoofError> {
    let mut shift = vec![0; groups.len()];
    // The sweep's edges: the planes on their eave lines, and the steps of
    // the outline as upright faces.
    let mut edges = Vec::with_capacity(groups.len());
    for (i, g) in groups.iter().enumerate() {
        let (mut c, mut profile) = (line(g), g.profile.clone());
        if stands[i] {
            c += g.overhang;
            // A gable stands there for good.
            if g.profile.first_knot().is_some() {
                let (delayed, _, below) = g
                    .profile
                    .delayed(g.overhang)
                    .ok_or(RoofError::Internal("a wall stands back without a plane"))?;
                profile = delayed;
                shift[i] = below;
            }
        }
        edges.push(EdgeIn {
            u: g.u,
            c,
            profile,
            yields: g.yields,
            ends: g.ends,
            point: g.point,
            stands: (g.back || (g.eave_wall && g.overhang <= POINT_EPS))
                && g.profile.first_knot().is_some(),
            over: if stands[i] { 0.0 } else { g.overhang },
        });
    }
    let mut owner: Vec<Option<usize>> = groups.iter().map(|g| Some(g.lead)).collect();
    let mut starts: Vec<Vec<Node>> = Vec::with_capacity(loops.len());
    for outline in loops {
        let n = outline.len();
        let mut nodes = Vec::new();
        for k in 0..n {
            let (p, side) = outline[k];
            let q = outline[(k + 1) % n].0;
            let e = match side {
                // A wall whose side is a point in the outline is an edge
                // of its own: the walls in its line that are one plane
                // with it have their sides, and are no points.
                Some(g)
                    if same_point(p, q)
                        && (0..groups.len()).any(|h| h != g && plane[h] == plane[g]) =>
                {
                    let own = edges[plane[g]].clone();
                    edges.push(own);
                    owner.push(owner[plane[g]]);
                    shift.resize(edges.len() - 1, 0);
                    shift.push(shift[plane[g]]);
                    edges.len() - 1
                }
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
                        ends: false,
                        point: false,
                        stands: false,
                        over: 0.0,
                    });
                    owner.push(None);
                    edges.len() - 1
                }
            };
            if same_point(p, q) && side.is_some() {
                // A wall whose side is a point in the outline (MODEL-021).
                edges[e].point = true;
            }
            nodes.push(Node { p, e });
        }
        starts.push(nodes);
    }
    let z_start = starts
        .iter()
        .flatten()
        .filter_map(|n| edges[n.e].profile.first_knot())
        .min_by(f64::total_cmp)
        .ok_or(RoofError::NoPlanes)?;
    // A wall shorter than the overhang of an eave beside it that is no
    // higher than its own has no side in the outline: that overhang
    // passes its end. It comes into the front where the corner of the
    // planes beside it reaches its line (MODEL-017). Only that wall
    // waits: one that has no side for another reason, or beside another
    // wall without a side, is none of this rule's.
    let m = groups.len();
    // Asked of the wall itself: walls in one line that are one plane are
    // one edge, and the edge being in the front by one of them does not
    // bring the other in.
    let present = |g: usize| loops.iter().flatten().any(|(_, side)| *side == Some(g));
    let nodes = &starts[0];
    // The walls with a side in the eave outline, where this sweep has
    // walls on their wall lines.
    let eaves = if stands.iter().any(|s| *s) {
        Some(eave_outline(groups, &vec![false; m])?)
    } else {
        None
    };
    let sided = |g: usize| {
        eaves
            .as_ref()
            .is_some_and(|o| o.iter().any(|(_, side)| *side == Some(g)))
    };
    let mut waiting = Vec::new();
    // The waiting edges the roof is none without.
    let mut must = Vec::new();
    for g in 0..m {
        let (h, k) = ((g + m - 1) % m, (g + 1) % m);
        let w = &groups[g];
        if m < 3 || present(g) {
            continue;
        }
        if !present(h) || !present(k) {
            // Several walls in one line that the overhangs beside them
            // pass together: each comes in between the walls that have
            // a side and those of the run that came in before it.
            let run = |d: usize| {
                let mut walls = Vec::new();
                let mut i = (g + d) % m;
                while i != g && !present(i) {
                    walls.push(i);
                    i = (i + d) % m;
                }
                (i, walls)
            };
            let ((p, before), (q, after)) = (run(m - 1), run(1));
            let in_line = |i: &usize| {
                let o = &groups[*i];
                !o.point
                    && o.eave_wall
                    && same_direction(o.u, w.u)
                    && w.u.left().dot(o.a - w.a).abs() <= POINT_EPS
            };
            if p == g || w.point || !w.eave_wall || !before.iter().chain(&after).all(in_line) {
                continue;
            }
            let level = |i: usize| {
                let o = &groups[i];
                if o.level.is_finite() {
                    o.level
                } else {
                    o.profile.first_knot().unwrap_or(f64::NAN)
                }
            };
            let span = |walls: &[usize]| {
                walls
                    .iter()
                    .chain([&g])
                    .map(|i| (groups[*i].b - groups[*i].a).len())
                    .sum::<f64>()
            };
            // An overhang as long as the run passes it too: its eave line
            // is then the line of the wall beyond the run.
            let passes = |i: usize, far: f64, lower: bool| {
                let o = &groups[i];
                !stands[i]
                    && o.overhang > far - POINT_EPS
                    && if lower {
                        o.level < level(g) - LEVEL_EPS
                    } else {
                        o.level <= level(g) + LEVEL_EPS
                    }
            };
            let (near, far) = (span(&before), span(&after));
            if !(passes(p, near, false) || passes(q, far, false)) {
                continue;
            }
            // The walls of a run come in from the end away from the
            // overhang that passes them. Only an overhang round an inside
            // corner passes the run: round an outside corner it moves
            // away from the run's line however long it is.
            let inside = |a: V2, b: V2| a.cross(b) < -PARALLEL_EPS;
            let rank = [
                (inside(groups[p].u, w.u) && passes(p, near, false)).then_some(after.len()),
                (inside(w.u, groups[q].u) && passes(q, far, false)).then_some(before.len()),
            ]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(0);
            for b in [p].iter().chain(&before) {
                for a in [q].iter().chain(&after) {
                    let entry = Waiting {
                        before: plane[*b],
                        edge: plane[g],
                        after: plane[*a],
                        wall: Some(g),
                        rank,
                    };
                    // Walls of a run that are one plane are one edge: it
                    // comes in as the first of them.
                    let known = waiting.iter_mut().find(|x: &&mut Waiting| {
                        x.before == entry.before && x.edge == entry.edge && x.after == entry.after
                    });
                    match known {
                        Some(x) => x.rank = x.rank.min(entry.rank),
                        None if entry.before != entry.edge && entry.after != entry.edge => {
                            waiting.push(entry)
                        }
                        None => {}
                    }
                }
            }
            if w.back && (passes(p, near, true) || passes(q, far, true)) {
                must.push(plane[g]);
            }
            continue;
        }
        let length = (w.b - w.a).len();
        // The wall's eave: where its plane starts, on its wall line for
        // a wall that stands back or has no overhang.
        let level = if w.level.is_finite() {
            w.level
        } else {
            w.profile.first_knot().unwrap_or(f64::NAN)
        };
        let passes = |i: usize, lower: bool| {
            let o = &groups[i];
            !stands[i]
                && o.overhang > length + POINT_EPS
                && if lower {
                    o.level < level - LEVEL_EPS
                } else {
                    o.level <= level + LEVEL_EPS
                }
        };
        if !w.point && w.eave_wall && (passes(h, false) || passes(k, false)) {
            waiting.push(Waiting {
                before: plane[h],
                edge: plane[g],
                after: plane[k],
                wall: None,
                rank: 0,
            });
            // A wall that stands back above the eave that passes it is
            // a wall the roof is none without.
            if w.back && (passes(h, true) || passes(k, true)) {
                must.push(plane[g]);
            }
            continue;
        }
        // A wall with a side in the eave outline that has none here,
        // because the line of a wall that stands back runs on past that
        // wall's end and cuts it off: it comes into the front if the
        // corner of the two beside it reaches its line (MODEL-017).
        let (n, c) = (edges[plane[g]].u.left(), edges[plane[g]].c);
        let outside = (0..nodes.len()).any(|i| {
            nodes[(i + nodes.len() - 1) % nodes.len()].e == plane[h]
                && nodes[i].e == plane[k]
                && n.dot(nodes[i].p) - c > POINT_EPS
        });
        // So does a wall without length that stands back, whose line
        // the lower eave beside it passes outside of (MODEL-021).
        let passed = w.point && w.back && (passes(h, true) || passes(k, true));
        // Its side must be one the front can have between the two: it
        // turns from the one to the other by way of this wall. A plane
        // from a point that rises out of the building turns the long
        // way round and has no side (MODEL-021).
        let turn = |a: V2, b: V2| a.cross(b).atan2(a.dot(b));
        let (uh, ug, uk) = (edges[plane[h]].u, edges[plane[g]].u, edges[plane[k]].u);
        let between = (turn(uh, ug) + turn(ug, uk) - turn(uh, uk)).abs() <= 1e-6;
        if outside
            && between
            && (sided(g) || passed)
            && edges[plane[g]].profile.first_knot().is_some()
        {
            waiting.push(Waiting {
                before: plane[h],
                edge: plane[g],
                after: plane[k],
                wall: None,
                rank: 0,
            });
        }
    }
    let area = loops
        .iter()
        .map(|l| signed_area(&l.iter().map(|(p, _)| *p).collect::<Vec<_>>()))
        .sum();
    let out = sweep_with(edges, starts, waiting, z_start, None, InLine::TakeOver)?;
    if out.asleep.iter().any(|e| must.contains(e)) {
        // The wall never came into the roof: the roof would be one
        // without it.
        return Err(RoofError::NotCovered(BARE));
    }
    Ok(Layer {
        out,
        owner,
        shift,
        area,
    })
}

/// Adds what `layer` gives to `roof`.
fn assemble(roof: &mut Roof, layer: &Layer) {
    let (out, owner) = (&layer.out, &layer.owner);
    let wall_of = |e: usize| owner.get(e).copied().flatten();
    // Faces: the strips of one edge and one profile segment.
    let mut keys: Vec<(usize, usize)> = out.strips.iter().map(|s| (s.edge, s.seg)).collect();
    keys.sort_unstable();
    keys.dedup();
    for (e, seg) in keys {
        crate::work::tick(out.strips.len());
        let strips: Vec<&Strip> = out
            .strips
            .iter()
            .filter(|s| s.edge == e && s.seg == seg)
            .collect();
        let edge = &out.edges[e];
        let slope = edge.profile.slope_of(seg);
        for polygon in outlines(edge, &strips) {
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
        // A verge on a face that leans runs out with it (MODEL-023).
        let square = a.u.dot(b.u).abs() <= PARALLEL_EPS.sqrt()
            && a.profile.slope_after(c.z0) >= -SEAM_EPS
            && b.profile.slope_after(c.z0) >= -SEAM_EPS;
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
        // A line that flat is named as a horizontal one (MODEL-010).
        let kind = match kind {
            LineKind::Hip if flat(c.z1 - c.z0, (c.p1 - c.p0).len()) => LineKind::Ridge,
            LineKind::VergeOblique if flat(c.z1 - c.z0, (c.p1 - c.p0).len()) => LineKind::ShedTop,
            kind => kind,
        };
        let (a, b) = ([c.p0.x, c.p0.y, c.z0], [c.p1.x, c.p1.y, c.z1]);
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
    let mut over: Vec<Line> = Vec::new();
    for c in &out.cuts {
        let (loser, winner) = (&out.edges[c.loser], &out.edges[c.winner]);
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
        } else if loser.profile.slope_before(c.z) > 0.0 {
            // A plane with priority that ended on an upright face: level
            // against it, seen from its eave (MODEL-008, MODEL-010).
            lines.push(Line {
                kind: LineKind::WallFront,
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
    // The lines kept so far by the cell of their end, in cells larger
    // than `near` in plan, so a line asks only those ending nearby, in the
    // order they were kept.
    let cell = |p: [f64; 3]| {
        (
            (p[0] / (8.0 * POINT_EPS)).floor() as i64,
            (p[1] / (8.0 * POINT_EPS)).floor() as i64,
        )
    };
    let mut ends: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    'next: for l in lines {
        let (cx, cy) = cell(l.a);
        let mut here: Vec<usize> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx.saturating_add(dx), cy.saturating_add(dy))))
            .filter_map(|c| ends.get(&c))
            .flatten()
            .copied()
            .collect();
        here.sort_unstable();
        crate::work::tick(1 + here.len());
        for k in here {
            let o = &mut out[k];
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
                let was = cell(o.b);
                o.b = l.b;
                if let Some(v) = ends.get_mut(&was) {
                    v.retain(|&x| x != k);
                }
                ends.entry(cell(l.b)).or_default().push(k);
                continue 'next;
            }
        }
        ends.entry(cell(l.b)).or_default().push(out.len());
        out.push(l);
    }
    out
}

/// Takes out the lines along an upright face without height (MODEL-021):
/// where the faces on the two sides of a gable's line are one plane within
/// [`SEAM_EPS`] in direction and [`DRAWN_EPS`] in distance, each ends
/// there on nothing, and the two lines that say so go as far as they lie
/// on each other.
/// The same for a plane without width: a valley and a hip on each other
/// with one plane beyond both.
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
            let on = |x: [f64; 3]| dot(n, sub(x, f.polygon[0])).abs() <= DRAWN_EPS;
            (on(p) && on(q)).then_some(n)
        })
    };
    let n = roof.lines.len();
    // For every line the stretches (along it, in metres) that go.
    let mut gone: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    // Only edges with edges and hips with valleys are ever a pair: each
    // line asks those of the other kind, in their order.
    let of = |f: &dyn Fn(LineKind) -> bool| -> Vec<usize> {
        (0..n).filter(|&j| f(roof.lines[j].kind)).collect()
    };
    let (edges, hips, valleys) = (of(&edge), of(&|k| k == Hip), of(&|k| k == Valley));
    for i in 0..n {
        let with: &[usize] = match roof.lines[i].kind {
            k if edge(k) => &edges,
            Hip => &valleys,
            Valley => &hips,
            _ => &[],
        };
        let from = with.partition_point(|&j| j <= i);
        crate::work::tick(1 + with.len() - from);
        for &j in &with[from..] {
            let (l, o) = (&roof.lines[i], &roof.lines[j]);
            // A valley and a hip on each other: a plane without width
            // between the two faces beyond it.
            let sliver = matches!((l.kind, o.kind), (Hip, Valley) | (Valley, Hip));
            if !sliver && (!edge(l.kind) || !edge(o.kind) || l.walls[0] == o.walls[0]) {
                continue;
            }
            let d = sub(l.b, l.a);
            let ll = len(d);
            if ll <= POINT_EPS {
                continue;
            }
            let u = [d[0] / ll, d[1] / ll, d[2] / ll];
            let off = |x: [f64; 3]| len(cross(sub(x, l.a), u));
            // The two lines of a plane without width lie apart by more
            // than the step between the faces beyond, by how flat the
            // plane crosses them: the step itself is asked below, square
            // to the faces.
            let apart = if sliver { 4.0 * DRAWN_EPS } else { DRAWN_EPS };
            if off(o.a) > apart || off(o.b) > apart {
                continue;
            }
            // Parallel as lines too: a short line across is within
            // `DRAWN_EPS` of this one at both ends without lying on it.
            let od = sub(o.b, o.a);
            if len(cross(od, u)) > SEAM_EPS * len(od).max(POINT_EPS) + 2.0 * POINT_EPS {
                continue;
            }
            let (t0, t1) = (dot(sub(o.a, l.a), u), dot(sub(o.b, l.a), u));
            let (lo, hi) = (t0.min(t1).max(0.0), t0.max(t1).min(ll));
            if hi - lo <= POINT_EPS {
                continue;
            }
            let at = |t: f64| [l.a[0] + u[0] * t, l.a[1] + u[1] * t, l.a[2] + u[2] * t];
            let lead = |w: Option<usize>| w.and_then(|w| roof.lead.get(w).copied());
            // The walls of the two faces beyond: for a plane without
            // width the two walls the lines do not share.
            let (wa, wb) = if sliver {
                let shared = |x: usize, y: usize| {
                    lead(l.walls[x]).is_some() && lead(l.walls[x]) == lead(o.walls[y])
                };
                match (0..2)
                    .flat_map(|x| (0..2).map(move |y| (x, y)))
                    .find(|&(x, y)| shared(x, y))
                {
                    Some((x, y)) => (l.walls[1 - x], o.walls[1 - y]),
                    None => continue,
                }
            } else {
                (l.walls[0], o.walls[0])
            };
            let (Some(a), Some(b)) = (normal(wa, at(lo), at(hi)), normal(wb, at(lo), at(hi)))
            else {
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
    // A face that leans outward is seen from below: its plan area is
    // negative and gives back what the planes above it cover a second
    // time (MODEL-023). A face that stands upright has none.
    for u in &roof.uprights {
        let a = plan_area(&u.polygon);
        if a > POINT_EPS {
            return Err(RoofError::Unsound { cover: a, outline });
        }
        cover += a;
    }
    if (cover - outline).abs() > AREA_EPS * outline.abs().max(1.0) {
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
