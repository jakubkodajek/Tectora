//! The wavefront sweep (MODEL-003): the lines of a closed outline move
//! into their region as the height rises, each by its own profile, and
//! what they sweep is the surface.
//!
//! The topology of the front is a set of cyclic lists of edge ids; every
//! position is recomputed from the edges' lines at each height, so nothing
//! drifts. Between two events all positions are linear in the height. At an
//! event the front is taken as a plain polygon with labelled sides and
//! cleaned up by [`normalize`]: sides of no length go, sides folded onto
//! each other close into a top line, a corner touching another side splits
//! the loop. Every event that happens at one height within the tolerances
//! of [`crate::predicates`] is resolved in that one clean-up, which is what
//! makes simultaneous events (the rule on real roofs) independent of any
//! order (MODEL-009).

use crate::predicates::{
    HEIGHT_EPS, PARALLEL_EPS, POINT_EPS, RATE_EPS, V2, meet, on_segment, opposite, same_direction,
    same_point, signed_area,
};
use crate::profile::Profile;

/// An edge of the outline: the line `n·p = c + offset(z)` with `n` the left
/// normal of `u`, pointing into the region.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeIn {
    /// Unit direction; the region lies to its left.
    pub u: V2,
    /// `n·p` of the line at offset 0.
    pub c: f64,
    pub profile: Profile,
    /// Ends where it meets a parallel neighbour in one line (MODEL-008).
    pub yields: bool,
    /// The edge this one becomes where it comes forward from behind
    /// (MODEL-017): the two are one plane from there on.
    pub joins: Option<usize>,
    /// A wall without length: its side starts as a point and stays in the
    /// front as long as it is about to grow (MODEL-021).
    pub point: bool,
}

/// What happens where two neighbours of the front come to lie in one line
/// and move on at different rates (MODEL-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InLine {
    /// Both keep their own side; an upright step grows between them. The
    /// eave outline is made this way (MODEL-002).
    Step,
    /// One of them takes over the other's side: the faster one, unless
    /// exactly one of them yields. The roof is made this way.
    TakeOver,
}

/// An edge of the sweep: an input edge, or a step the sweep put between two
/// edges in line whose offsets differ (MODEL-008).
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Unit direction along which a side of this edge runs (a step's is
    /// turned round when its two neighbours pass each other).
    pub u: V2,
    /// A fixed direction of the line, for coordinates along it.
    pub axis: V2,
    pub n: V2,
    pub c: f64,
    pub profile: Profile,
    pub yields: bool,
    pub joins: Option<usize>,
    /// The two edges a step stands between.
    pub step: Option<(usize, usize)>,
    /// A wall without length whose side has not had a length yet
    /// (MODEL-021).
    pub point: bool,
}

impl Edge {
    fn k(&self, z: f64) -> f64 {
        self.c + self.profile.offset(z)
    }

    /// The line just below `z` (MODEL-017).
    fn k_before(&self, z: f64) -> f64 {
        self.c + self.profile.offset_before(z)
    }

    /// Whether the line comes forward from behind at `z`.
    fn released_at(&self, z: f64) -> bool {
        self.profile
            .release()
            .or(self.joins.and(self.profile.first_knot()))
            .is_some_and(|r| (r - z).abs() <= HEIGHT_EPS)
    }

    pub fn is_step(&self) -> bool {
        self.step.is_some()
    }

    /// The point of the edge's line at height `z` with coordinate `s` along
    /// [`Edge::axis`].
    pub fn point(&self, s: f64, z: f64) -> V2 {
        self.at(s, self.k(z))
    }

    /// The same for a point of the face of profile segment `seg`: the
    /// upright face below the first knot stands where the line stood
    /// before it came forward.
    pub fn point_of(&self, seg: usize, s: f64, z: f64) -> V2 {
        if seg == 0 {
            self.at(s, self.c + self.profile.under())
        } else {
            self.point(s, z)
        }
    }

    fn at(&self, s: f64, k: f64) -> V2 {
        let n = self.axis.left();
        let k = if n.dot(self.n) >= 0.0 { k } else { -k };
        self.axis * s + n * k
    }
}

/// What one side of the front swept between two event heights: the
/// quadrilateral `a0 b0 b1 a1`, `a → b` along the edge's axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    pub edge: usize,
    /// Segment of the edge's profile.
    pub seg: usize,
    pub z0: f64,
    pub z1: f64,
    pub a0: V2,
    pub b0: V2,
    pub a1: V2,
    pub b1: V2,
}

/// The path of a corner of the front between two event heights: the line
/// where the surfaces of `first` and `second` meet (`first` comes before
/// `second` along the front).
#[derive(Debug, Clone, PartialEq)]
pub struct Crease {
    pub first: usize,
    pub second: usize,
    pub z0: f64,
    pub z1: f64,
    pub p0: V2,
    pub p1: V2,
    /// The front turns left at the corner (a hip; right is a valley).
    pub convex: bool,
    /// A corner at a step that has no length: no line in the roof.
    pub joint: bool,
}

/// Two sides of the front that closed onto each other at height `z`: the
/// horizontal line `p q` between the surfaces of `a` and `b`.
#[derive(Debug, Clone, PartialEq)]
pub struct Top {
    pub a: usize,
    pub b: usize,
    pub z: f64,
    pub p: V2,
    pub q: V2,
}

/// The side `p q` of edge `loser` at the height `z` where the parallel
/// neighbour `winner` took it over (MODEL-008). The loser is a plane that
/// ends there, or a step the winner passes over.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub loser: usize,
    pub winner: usize,
    pub z: f64,
    pub p: V2,
    pub q: V2,
}

/// A side of the front at a height where its edge's profile has a knot.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub edge: usize,
    pub z: f64,
    pub below: usize,
    pub above: usize,
    pub p: V2,
    pub q: V2,
}

/// A corner of a loop: the side leaving `p` belongs to edge `e`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub p: V2,
    pub e: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sweep {
    pub edges: Vec<Edge>,
    pub strips: Vec<Strip>,
    pub creases: Vec<Crease>,
    pub tops: Vec<Top>,
    pub levels: Vec<Level>,
    pub cuts: Vec<Cut>,
    /// The front at the end height, when the sweep was stopped there.
    pub front: Vec<Vec<Node>>,
    /// Events handled.
    pub events: usize,
    /// The plan area the front gained where lines came forward from
    /// behind (MODEL-017): swept a second time, under an overhang.
    pub reopened: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SweepError {
    /// The front never closes: no remaining edge moves (walls on every
    /// side, no roof plane between them).
    Open,
    /// More events than the budget allows.
    Budget,
    /// The kernel contradicts itself; never a result.
    Internal(&'static str),
    /// A number left the finite range.
    NotFinite,
    /// A line that came forward from behind reaches past the front
    /// (MODEL-017).
    Reach,
}

/// Runs the sweep from `z_start` over `loops` (corners in order, the region
/// to the left) until every loop has closed, or to `z_end`.
pub fn sweep(
    edges: Vec<EdgeIn>,
    loops: Vec<Vec<Node>>,
    z_start: f64,
    z_end: Option<f64>,
    in_line: InLine,
) -> Result<Sweep, SweepError> {
    let budget = 2000 + 64 * edges.len() * edges.len();
    let mut s = State {
        in_line,
        end: z_end,
        out: Sweep {
            edges: edges
                .into_iter()
                .map(|e| Edge {
                    u: e.u,
                    axis: e.u,
                    n: e.u.left(),
                    c: e.c,
                    profile: e.profile,
                    yields: e.yields,
                    joins: e.joins,
                    step: None,
                    point: e.point,
                })
                .collect(),
            ..Sweep::default()
        },
    };
    for l in &loops {
        if l.iter()
            .any(|n| n.e >= s.out.edges.len() || !n.p.is_finite())
        {
            return Err(SweepError::Internal("loop names an unknown edge"));
        }
    }
    let mut z = z_start;
    let mut front = s.settle(loops, z, true)?;
    s.levels(&front, z);
    loop {
        if front.is_empty() {
            break;
        }
        if z_end.is_some_and(|end| z >= end - HEIGHT_EPS) {
            s.out.front = s.located(&front, z)?;
            break;
        }
        s.out.events += 1;
        if s.out.events > budget {
            return Err(SweepError::Budget);
        }
        let p0 = s.located(&front, z)?;
        let vel = s.velocities(&front, z)?;
        s.turn_steps(&p0, &vel);
        let mut next = s.next_event(&p0, &vel, z);
        if let Some(end) = z_end {
            next = Some(next.map_or(end, |n| n.min(end)));
        }
        let Some(z1) = next else {
            return Err(SweepError::Open);
        };
        if !z1.is_finite() {
            return Err(SweepError::NotFinite);
        }
        let dz = z1 - z;
        let p1: Vec<Vec<Node>> = p0
            .iter()
            .zip(&vel)
            .map(|(l, v)| {
                l.iter()
                    .zip(v)
                    .map(|(n, v)| Node {
                        p: n.p + *v * dz,
                        e: n.e,
                    })
                    .collect()
            })
            .collect();
        if p1.iter().flatten().any(|n| !n.p.is_finite()) {
            return Err(SweepError::NotFinite);
        }
        s.record(&p0, &p1, z, z1);
        let mut settled = s.settle(p1, z1, true)?;
        let released = settled.iter().flatten().any(|&e| s.edge(e).released_at(z1));
        if dz <= HEIGHT_EPS && settled == front && !released {
            return Err(SweepError::Internal("an event changed nothing"));
        }
        if released {
            // Walls that stood behind their eave lines come forward: the
            // front is located again from its lines, and what it gains is
            // swept a second time (MODEL-017).
            let area = |ls: &[Vec<Node>]| -> f64 {
                ls.iter()
                    .map(|l| signed_area(&l.iter().map(|n| n.p).collect::<Vec<_>>()))
                    .sum()
            };
            let before = area(&s.located_at(&settled, z1, true)?);
            // The sides that jump forward (those that only join another
            // edge in their own line do not).
            let jumps: Vec<Vec<bool>> = settled
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|&e| s.edge(e).released_at(z1) && s.edge(e).profile.under() > 0.0)
                        .collect()
                })
                .collect();
            for e in settled.iter_mut().flatten() {
                let edge = s.edge(*e);
                if let (true, Some(to)) = (edge.released_at(z1), edge.joins) {
                    if to >= s.out.edges.len() {
                        return Err(SweepError::Internal("an edge joins an unknown edge"));
                    }
                    *e = to;
                }
            }
            let forward = s.located(&settled, z1)?;
            if forward.iter().flatten().any(|n| !n.p.is_finite()) {
                return Err(SweepError::NotFinite);
            }
            // A line that came forward past the far end of a neighbour's
            // side has left the front: the overhang reaches over a roof
            // the sweep has already made.
            for (l, jumped) in forward.iter().zip(&jumps) {
                let n = l.len();
                let long = |i: usize| (l[(i + 1) % n].p - l[i].p).len() > POINT_EPS;
                for i in 0..n {
                    let edge = s.edge(l[i].e);
                    let d = l[(i + 1) % n].p - l[i].p;
                    if !edge.is_step() && d.dot(edge.u) < -POINT_EPS {
                        return Err(SweepError::Reach);
                    }
                    if !jumped[i] || !long(i) {
                        continue;
                    }
                    // Beside the side that came forward a plane that
                    // meets it at an outside corner would go on into the
                    // room under the overhang, where it has no wall.
                    let before = (1..n).map(|k| (i + n - k) % n).find(|&k| long(k));
                    let after = (1..n).map(|k| (i + k) % n).find(|&k| long(k));
                    for (k, turn) in [
                        (before, before.map(|k| s.edge(l[k].e).u.cross(edge.u))),
                        (after, after.map(|k| edge.u.cross(s.edge(l[k].e).u))),
                    ] {
                        let (Some(k), Some(turn)) = (k, turn) else {
                            continue;
                        };
                        let other = s.edge(l[k].e);
                        if !jumped[k]
                            && l[k].e != l[i].e
                            && other.profile.slope_after(z1) > 0.0
                            && turn > PARALLEL_EPS
                        {
                            return Err(SweepError::Reach);
                        }
                    }
                }
            }
            s.out.reopened += area(&forward) - before;
            settled = s.settle(forward, z1, false)?;
        }
        front = settled;
        z = z1;
        s.levels(&front, z);
    }
    Ok(s.out)
}

struct State {
    in_line: InLine,
    /// The height the sweep is stopped at.
    end: Option<f64>,
    out: Sweep,
}

/// The front as cyclic lists of edge ids.
type Front = Vec<Vec<usize>>;

impl State {
    fn edge(&self, e: usize) -> &Edge {
        &self.out.edges[e]
    }

    /// Cleans the loops up at height `z` and returns their topology.
    fn settle(&mut self, loops: Vec<Vec<Node>>, z: f64, before: bool) -> Result<Front, SweepError> {
        let mut done = Vec::new();
        for l in loops {
            done.extend(self.normalize(l, z)?);
        }
        let front: Front = done
            .iter()
            .map(|l| l.iter().map(|n| n.e).collect())
            .collect();
        // What the topology says must be where the clean-up left it.
        let located = self.located_at(&front, z, before)?;
        // Where two neighbours are nearly parallel the point their lines
        // meet in is known only along them: there the corner must be on
        // both lines.
        let tol = 100.0 * POINT_EPS;
        for (want, got) in done.iter().zip(&located) {
            let n = want.len();
            for (i, (w, g)) in want.iter().zip(got).enumerate() {
                if (w.p - g.p).len() <= tol {
                    continue;
                }
                let on = |e: usize| {
                    let e = self.edge(e);
                    let k = if before { e.k_before(z) } else { e.k(z) };
                    (e.n.dot(w.p) - k).abs() <= tol
                };
                if !(on(want[(i + n - 1) % n].e) && on(w.e)) {
                    return Err(SweepError::Internal("a corner is not where its lines meet"));
                }
            }
        }
        Ok(front)
    }

    /// The corners of the front at height `z`: corner `i` of a loop is where
    /// the lines of edges `i - 1` and `i` meet.
    fn located(&self, front: &Front, z: f64) -> Result<Vec<Vec<Node>>, SweepError> {
        self.located_at(front, z, false)
    }

    /// The same just below `z` when `before` is set: where a line that
    /// stood back comes forward at `z` the two differ (MODEL-017).
    fn located_at(
        &self,
        front: &Front,
        z: f64,
        before: bool,
    ) -> Result<Vec<Vec<Node>>, SweepError> {
        let k = |e: &Edge| if before { e.k_before(z) } else { e.k(z) };
        front
            .iter()
            .map(|l| {
                let n = l.len();
                (0..n)
                    .map(|i| {
                        let (a, b) = (self.edge(l[(i + n - 1) % n]), self.edge(l[i]));
                        meet(a.n, k(a), b.n, k(b))
                            .map(|p| Node { p, e: l[i] })
                            .ok_or(SweepError::Internal("neighbours in the front are parallel"))
                    })
                    .collect()
            })
            .collect()
    }

    /// How fast each corner moves per metre of height just above `z`.
    fn velocities(&self, front: &Front, z: f64) -> Result<Vec<Vec<V2>>, SweepError> {
        front
            .iter()
            .map(|l| {
                let n = l.len();
                (0..n)
                    .map(|i| {
                        let (a, b) = (self.edge(l[(i + n - 1) % n]), self.edge(l[i]));
                        meet(a.n, a.profile.slope_after(z), b.n, b.profile.slope_after(z))
                            .ok_or(SweepError::Internal("neighbours in the front are parallel"))
                    })
                    .collect()
            })
            .collect()
    }

    /// Points every step along the way its side runs from now on.
    fn turn_steps(&mut self, p0: &[Vec<Node>], vel: &[Vec<V2>]) {
        for (l, v) in p0.iter().zip(vel) {
            let n = l.len();
            for i in 0..n {
                let e = l[i].e;
                if !self.edge(e).is_step() {
                    continue;
                }
                let j = (i + 1) % n;
                let u = self.edge(e).u;
                let len = (l[j].p - l[i].p).dot(u);
                let rate = (v[j] - v[i]).dot(u);
                if len < -POINT_EPS || (len.abs() <= POINT_EPS && rate < -RATE_EPS) {
                    let edge = &mut self.out.edges[e];
                    edge.u = -edge.u;
                    edge.n = -edge.n;
                    edge.c = -edge.c;
                }
            }
        }
    }

    /// The lowest height above `z` at which a side loses its length, a
    /// corner reaches another side or a profile has a knot.
    fn next_event(&self, p0: &[Vec<Node>], vel: &[Vec<V2>], z: f64) -> Option<f64> {
        let knot = p0
            .iter()
            .flatten()
            .filter_map(|n| self.edge(n.e).profile.next_knot(z))
            .min_by(f64::total_cmp);
        let mut best = knot;
        let mut take = |t: f64| {
            if t.is_finite() && best.is_none_or(|b| t < b) {
                best = Some(t.max(z));
            }
        };
        for (l, v) in p0.iter().zip(vel) {
            let n = l.len();
            let cluster = clusters(l);
            for i in 0..n {
                let j = (i + 1) % n;
                let e = self.edge(l[i].e);
                // The side i loses its length.
                let len = (l[j].p - l[i].p).dot(e.u);
                let rate = (v[j] - v[i]).dot(e.u);
                if rate < -RATE_EPS && len > POINT_EPS {
                    take(z + len / -rate);
                }
                // The corner i reaches the side k.
                for k in 0..n {
                    let k1 = (k + 1) % n;
                    if cluster[k] == cluster[i] || cluster[k1] == cluster[i] {
                        continue;
                    }
                    let f = self.edge(l[k].e);
                    let gap = f.n.dot(l[i].p) - f.k(z);
                    let closing = f.n.dot(v[i]) - f.profile.slope_after(z);
                    if closing >= -RATE_EPS || gap < -POINT_EPS {
                        continue;
                    }
                    let dt = (gap.max(0.0)) / -closing;
                    if knot.is_some_and(|kz| z + dt > kz + HEIGHT_EPS) {
                        continue;
                    }
                    let q = l[i].p + v[i] * dt;
                    let (a, b) = (l[k].p + v[k] * dt, l[k1].p + v[k1] * dt);
                    if on_segment(q, a, b) {
                        take(z + dt);
                    }
                }
            }
        }
        best
    }

    /// Keeps what the front swept between `z0` and `z1`.
    fn record(&mut self, p0: &[Vec<Node>], p1: &[Vec<Node>], z0: f64, z1: f64) {
        if z1 - z0 <= HEIGHT_EPS {
            return;
        }
        let mut grown = Vec::new();
        for (l0, l1) in p0.iter().zip(p1) {
            let n = l0.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let e = self.edge(l0[i].e);
                let seg = e.profile.segment_after(z0);
                let forward = (l0[j].p - l0[i].p + l1[j].p - l1[i].p).dot(e.axis) >= 0.0;
                let (a, b) = if forward { (i, j) } else { (j, i) };
                let flat = same_point(l0[i].p, l0[j].p) && same_point(l1[i].p, l1[j].p);
                if !same_point(l1[i].p, l1[j].p) {
                    grown.push(l0[i].e);
                }
                if !flat {
                    self.out.strips.push(Strip {
                        edge: l0[i].e,
                        seg,
                        z0,
                        z1,
                        a0: l0[a].p,
                        b0: l0[b].p,
                        a1: l1[a].p,
                        b1: l1[b].p,
                    });
                }
                // The corner i, between the sides i - 1 and i.
                let h = (i + n - 1) % n;
                let (first, second) = (l0[h].e, l0[i].e);
                let flat_side = |a: usize, b: usize| {
                    same_point(l0[a].p, l0[b].p) && same_point(l1[a].p, l1[b].p)
                };
                let joint = (self.edge(first).is_step() && flat_side(h, i))
                    || (self.edge(second).is_step() && flat_side(i, j));
                self.out.creases.push(Crease {
                    first,
                    second,
                    z0,
                    z1,
                    p0: l0[i].p,
                    p1: l1[i].p,
                    convex: self.edge(first).u.cross(self.edge(second).u) > 0.0,
                    joint,
                });
            }
        }
        for e in grown {
            self.out.edges[e].point = false;
        }
    }

    /// The sides of the front whose edge has a knot at `z`.
    fn levels(&mut self, front: &Front, z: f64) {
        let Ok(located) = self.located(front, z) else {
            return;
        };
        for l in &located {
            let n = l.len();
            for i in 0..n {
                let Some((below, above)) = self.edge(l[i].e).profile.knot_at(z) else {
                    continue;
                };
                let (p, q) = (l[i].p, l[(i + 1) % n].p);
                if !same_point(p, q) {
                    self.out.levels.push(Level {
                        edge: l[i].e,
                        z,
                        below,
                        above,
                        p,
                        q,
                    });
                }
            }
        }
    }

    /// The direction side `i` of `l` runs in.
    fn run(&self, l: &[Node], i: usize) -> V2 {
        let e = self.edge(l[i].e);
        if e.is_step() {
            let d = l[(i + 1) % l.len()].p - l[i].p;
            if d.dot(e.u) < 0.0 {
                return -e.u;
            }
        }
        e.u
    }

    /// Whether the step at side `i` still stands between two edges in line.
    fn step_holds(&self, l: &[Node], i: usize) -> bool {
        let n = l.len();
        if n < 3 || !self.edge(l[i].e).is_step() {
            return false;
        }
        let (a, b) = (l[(i + n - 1) % n].e, l[(i + 1) % n].e);
        a != b
            && !self.edge(a).is_step()
            && !self.edge(b).is_step()
            && same_direction(self.edge(a).u, self.edge(b).u)
    }

    /// Whether the side `i`, the point a wall without length starts from,
    /// stays in the front (MODEL-021): it does while it is about to grow
    /// between the neighbours it has, as it would with any length however
    /// small. Where nothing moves yet, what happens at the next knot of the
    /// three profiles decides; a side that never moves stays where walls
    /// only take their places (the eave outline) and goes where they close
    /// a roof.
    fn point_holds(&self, l: &[Node], i: usize, z: f64) -> bool {
        let n = l.len();
        let e = self.edge(l[i].e);
        if n < 3 || !e.point {
            return false;
        }
        let (a, b) = (self.edge(l[(i + n - 1) % n].e), self.edge(l[(i + 1) % n].e));
        // How fast the corner with `o` moves along the side; none where
        // `o` is folded back onto it. A neighbour in line is parted from
        // it by a step that stands still.
        let along = |o: &Edge, z: f64| -> Option<f64> {
            if same_direction(o.u, e.u) {
                return Some(0.0);
            }
            meet(o.n, o.profile.slope_after(z), e.n, e.profile.slope_after(z)).map(|v| v.dot(e.u))
        };
        let mut z = z;
        for _ in 0..64 {
            let (Some(va), Some(vb)) = (along(a, z), along(b, z)) else {
                return false;
            };
            let rate = vb - va;
            if rate.abs() > RATE_EPS {
                return rate > 0.0;
            }
            let next = [a, b, e]
                .iter()
                .filter_map(|o| o.profile.next_knot(z))
                .min_by(f64::total_cmp);
            match next {
                Some(k) if k > z => z = k,
                _ => break,
            }
        }
        self.in_line == InLine::Step
    }

    /// Whether the side `i` has come down to a point just as the walls
    /// have taken their places (the eave outline, MODEL-002): it is then
    /// the point its wall's plane starts from (MODEL-021).
    fn ends_as_point(&self, l: &[Node], i: usize, z: f64) -> bool {
        self.in_line == InLine::Step
            && l.len() >= 3
            && !self.edge(l[i].e).is_step()
            && self.end.is_some_and(|end| (z - end).abs() <= HEIGHT_EPS)
    }

    /// Sides without length go, sides folded back close into a top line;
    /// repeated until nothing changes.
    fn reduce(&mut self, l: &mut Vec<Node>, z: f64) {
        loop {
            let mut changed = false;
            // Until nothing changes, so that a side is judged by the
            // neighbours it has once every side without length is gone.
            let mut again = true;
            while again {
                again = false;
                let mut i = 0;
                while i < l.len() && l.len() > 1 {
                    let j = (i + 1) % l.len();
                    if same_point(l[i].p, l[j].p)
                        && !self.step_holds(l, i)
                        && !self.point_holds(l, i, z)
                        && !self.ends_as_point(l, i, z)
                    {
                        // The side i is gone; the next side starts here.
                        l.remove(i);
                        changed = true;
                        again = true;
                        continue;
                    }
                    if l[i].e == l[j].e {
                        l.remove(j);
                        changed = true;
                        again = true;
                        continue;
                    }
                    i += 1;
                }
            }
            // A plane with a side of its own can pass over a step; one
            // whose side has just gone cannot, so this comes after the
            // sides without length are out.
            let mut passed = false;
            let mut i = 0;
            while i < l.len() {
                let j = (i + 1) % l.len();
                if l.len() > 2 && self.edge(l[i].e).is_step() && !self.step_holds(l, i) {
                    // A step that no longer stands between its two walls
                    // and has a plane arriving in its own line: the plane
                    // passes over its top and goes on (MODEL-008).
                    let n = l.len();
                    let h = (i + n - 1) % n;
                    let r = self.run(l, i);
                    let over = |s: &Self, k: usize| {
                        let e = s.edge(l[k].e);
                        !e.is_step() && e.profile.slope_after(z) > 0.0 && same_direction(e.u, r)
                    };
                    let by = if over(self, h) {
                        Some(h)
                    } else if over(self, j) {
                        Some(j)
                    } else {
                        None
                    };
                    if let Some(k) = by {
                        self.out.cuts.push(Cut {
                            loser: l[i].e,
                            winner: l[k].e,
                            z,
                            p: l[i].p,
                            q: l[j].p,
                        });
                        if k == h {
                            l.remove(i);
                        } else {
                            l[i].e = l[j].e;
                            l.remove(j);
                        }
                        passed = true;
                        break;
                    }
                }
                i += 1;
            }
            if passed {
                continue;
            }
            let mut i = 0;
            while l.len() >= 2 && i < l.len() {
                let n = l.len();
                let j = (i + 1) % n;
                let k = (j + 1) % n;
                let (la, lb) = ((l[j].p - l[i].p).len(), (l[k].p - l[j].p).len());
                if la <= POINT_EPS || lb <= POINT_EPS || !opposite(self.run(l, i), self.run(l, j)) {
                    i += 1;
                    continue;
                }
                let over = la.min(lb);
                self.out.tops.push(Top {
                    a: l[i].e,
                    b: l[j].e,
                    z,
                    p: l[j].p,
                    q: l[j].p - self.run(l, i) * over,
                });
                if (la - lb).abs() <= POINT_EPS {
                    // Both sides are used up.
                    if j > i {
                        l.remove(j);
                        l.remove(i);
                    } else {
                        l.remove(i);
                        l.remove(j);
                    }
                } else if la > lb {
                    l.remove(j);
                } else {
                    l[j].p = l[i].p;
                    l.remove(i);
                }
                changed = true;
                break;
            }
            if !changed || l.is_empty() {
                break;
            }
        }
    }

    fn normalize(&mut self, l: Vec<Node>, z: f64) -> Result<Vec<Vec<Node>>, SweepError> {
        let mut work = vec![l];
        let mut done = Vec::new();
        let mut rounds = 0usize;
        while let Some(mut l) = work.pop() {
            rounds += 1;
            if rounds > 100_000 {
                return Err(SweepError::Budget);
            }
            self.reduce(&mut l, z);
            if l.len() < 3 {
                continue;
            }
            if let Some((i, k)) = pinch(&l) {
                // The corner i lies on the side k: two loops.
                let n = l.len();
                let q = l[i].p;
                let mut a = Vec::new();
                let mut x = i;
                loop {
                    a.push(l[x]);
                    if x == k {
                        break;
                    }
                    x = (x + 1) % n;
                }
                let mut b = vec![Node { p: q, e: l[k].e }];
                let mut x = (k + 1) % n;
                while x != i {
                    b.push(l[x]);
                    x = (x + 1) % n;
                }
                work.push(a);
                work.push(b);
                continue;
            }
            if self.in_line == InLine::TakeOver && self.take_over(&mut l, z) {
                // A side changed hands: clean up again.
                work.push(l);
                continue;
            }
            self.insert_steps(&mut l);
            if signed_area(&l.iter().map(|n| n.p).collect::<Vec<_>>()).abs()
                <= POINT_EPS * POINT_EPS
            {
                continue;
            }
            done.push(l);
        }
        Ok(done)
    }

    /// Where planes have caught up with parallel ones and lie in one line
    /// with them, one plane goes on over their stretches and the others end
    /// (MODEL-008). All the sides in one line are settled together, so the
    /// outcome does not depend on where the outline starts (MODEL-009).
    /// Returns whether a side changed hands.
    fn take_over(&mut self, l: &mut [Node], z: f64) -> bool {
        let n = l.len();
        let front: Vec<Node> = l.to_vec();
        // A step without length between two sides does not part them.
        let passed = |s: &Self, k: usize| {
            s.edge(front[k].e).is_step() && same_point(front[k].p, front[(k + 1) % n].p)
        };
        let mut seen = vec![false; n];
        for start in 0..n {
            if seen[start] || self.edge(l[start].e).is_step() {
                continue;
            }
            // The run of sides in one line that `start` belongs to, begun
            // at its first side.
            let u = self.edge(l[start].e).u;
            let in_run = |s: &Self, k: usize| {
                !s.edge(front[k].e).is_step() && same_direction(s.edge(front[k].e).u, u)
            };
            let mut first = start;
            for _ in 0..n {
                let mut k = (first + n - 1) % n;
                if passed(self, k) && k != start {
                    k = (k + n - 1) % n;
                }
                if k == start || !in_run(self, k) {
                    break;
                }
                first = k;
            }
            let mut run = vec![first];
            let mut k = first;
            for _ in 0..n {
                let mut j = (k + 1) % n;
                if passed(self, j) && j != first {
                    j = (j + 1) % n;
                }
                if j == first || !in_run(self, j) {
                    break;
                }
                run.push(j);
                k = j;
            }
            for &k in &run {
                seen[k] = true;
            }
            if run.len() < 2 {
                continue;
            }
            // The plane that goes on: one without priority before one with
            // it, then the flattest; what is left is decided by the rest
            // of the profiles, which is the same however the outline is
            // drawn.
            let key = |s: &Self, k: usize| {
                let e = s.edge(front[k].e);
                let rest: Vec<(f64, f64)> = e
                    .profile
                    .knots()
                    .iter()
                    .filter(|kn| kn.z > z)
                    .map(|kn| (kn.z, kn.slope))
                    .collect();
                (!e.yields, e.profile.slope_after(z), rest)
            };
            let Some(&best) = run
                .iter()
                .filter(|&&k| self.edge(l[k].e).profile.slope_after(z) > 0.0)
                .max_by(|&&x, &&y| {
                    let (a, b) = (key(self, x), key(self, y));
                    a.0.cmp(&b.0)
                        .then(a.1.total_cmp(&b.1))
                        .then_with(|| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
                })
            else {
                continue;
            };
            let winner = l[best].e;
            let (sw, bw) = {
                let e = self.edge(winner);
                (e.profile.slope_after(z), e.profile.slope_before(z))
            };
            let mut changed = false;
            for &k in &run {
                let x = l[k].e;
                if x == winner {
                    continue;
                }
                let e = self.edge(x);
                let (sx, bx) = (e.profile.slope_after(z), e.profile.slope_before(z));
                // Only a plane that has caught up with the other, or been
                // caught up with: walls that part from one line, and a face
                // that is still upright, keep a step (MODEL-008).
                if (sx <= 0.0 && e.profile.next_knot(z).is_some())
                    || crate::predicates::same_slope(sx, sw)
                    || crate::predicates::same_slope(bx, bw)
                {
                    continue;
                }
                self.out.cuts.push(Cut {
                    loser: x,
                    winner,
                    z,
                    p: l[k].p,
                    q: l[(k + 1) % n].p,
                });
                l[k].e = winner;
                changed = true;
            }
            if changed {
                return true;
            }
        }
        false
    }

    /// Puts a step between neighbours in line (MODEL-008).
    fn insert_steps(&mut self, l: &mut Vec<Node>) {
        let n = l.len();
        let wanted: Vec<bool> = (0..n)
            .map(|i| {
                let j = (i + 1) % n;
                l[i].e != l[j].e && same_direction(self.run(l, i), self.run(l, j))
            })
            .collect();
        if !wanted.contains(&true) {
            return;
        }
        let mut out = Vec::with_capacity(n + 2);
        for i in 0..n {
            out.push(l[i]);
            if wanted[i] {
                let (a, b) = (l[i].e, l[(i + 1) % n].e);
                let u = self.edge(a).n;
                let normal = u.left();
                let q = l[(i + 1) % n].p;
                self.out.edges.push(Edge {
                    u,
                    axis: u,
                    n: normal,
                    c: normal.dot(q),
                    profile: Profile::vertical(),
                    yields: false,
                    joins: None,
                    step: Some((a, b)),
                    point: false,
                });
                out.push(Node {
                    p: q,
                    e: self.out.edges.len() - 1,
                });
            }
        }
        *l = out;
    }
}

/// Numbers the runs of corners that lie on one point.
fn clusters(l: &[Node]) -> Vec<usize> {
    let n = l.len();
    let mut id = vec![0usize; n];
    for i in 1..n {
        id[i] = if same_point(l[i].p, l[i - 1].p) {
            id[i - 1]
        } else {
            id[i - 1] + 1
        };
    }
    if n > 1 && same_point(l[0].p, l[n - 1].p) {
        let last = id[n - 1];
        for v in id.iter_mut().filter(|v| **v == last) {
            *v = 0;
        }
    }
    id
}

/// A corner that lies on a side it does not belong to.
fn pinch(l: &[Node]) -> Option<(usize, usize)> {
    let n = l.len();
    let cluster = clusters(l);
    for i in 0..n {
        for k in 0..n {
            let k1 = (k + 1) % n;
            if cluster[k] == cluster[i] || cluster[k1] == cluster[i] {
                continue;
            }
            if on_segment(l[i].p, l[k].p, l[k1].p) {
                return Some((i, k));
            }
        }
    }
    None
}
