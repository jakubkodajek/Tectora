//! Several buildings as one roof (`docs/spec/model.md`, MODEL-018).
//!
//! Every building is a solid: its walls, filled up to its roof. A point of
//! a roof stays unless it lies inside the solid of another building. Where
//! a roof ends on another roof the line is a valley, where it ends on
//! another building's wall it is a wall abutment.
//!
//! Faces are cut as convex pieces (triangles of the face against triangles
//! of the other building), so no polygon is ever cut along another and
//! sides that lie on each other need no special care. Lines are cut in one
//! dimension, judged at the middle of every stretch between two crossings.

use crate::predicates::{
    AREA_EPS, BESIDE_EPS, DRAWN_EPS, FLAT_GRADE, PARALLEL_EPS, POINT_EPS, SURFACE_EPS, V2, flat,
    signed_area,
};
use crate::roof::{Line, LineKind, Roof, RoofError, Wall};

/// One building: its walls and the roof they give alone.
#[derive(Debug, Clone, Copy)]
pub struct Building<'a> {
    pub walls: &'a [Wall],
    pub roof: &'a Roof,
}

/// A dormer (MODEL-020): its walls closed behind it, the roof they give
/// alone, and the plane of the roof it stands on, `z = host[0] x + host[1]
/// y + host[2]`. Of the dormer there is only what lies above that plane.
#[derive(Debug, Clone, Copy)]
pub struct Dormer<'a> {
    pub walls: &'a [Wall],
    pub roof: &'a Roof,
    pub host: [f64; 3],
}

/// A part of a roof face that stays, convex in plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// The building and the face of its roof the piece is cut from.
    pub part: usize,
    pub face: usize,
    /// Outline in space, counter-clockwise seen from above.
    pub polygon: Vec<[f64; 3]>,
    /// Sloped area, m².
    pub area: f64,
}

/// A roof line of the joined roof and the building it belongs to (the
/// first of the two for a line where two buildings meet).
#[derive(Debug, Clone, PartialEq)]
pub struct JoinedLine {
    pub part: usize,
    pub line: Line,
}

/// The roofs of several buildings as one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Joined {
    pub pieces: Vec<Piece>,
    pub lines: Vec<JoinedLine>,
    /// What every chimney and opening took off the faces (MODEL-019).
    pub taken: Vec<Taken>,
    /// The strips beside lines of two buildings closer than drawn that
    /// are not built (MODEL-018): what each took off a face.
    pub strips: Vec<Strip>,
}

/// What a strip between two lines side by side closer than drawn took
/// off face `face` of part `part` (MODEL-018).
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    pub part: usize,
    pub face: usize,
    /// The strip in plan, convex and counter-clockwise.
    pub outline: Vec<V2>,
    /// What of the face lay in it: sloped area and plan, m².
    pub area: f64,
    pub plan_area: f64,
}

/// What chimney or opening `block` took off face `face` of part `part`:
/// what of the face lay in it and in none of the blocks before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Taken {
    pub block: usize,
    pub part: usize,
    pub face: usize,
    /// In the roof plane.
    pub area: f64,
    pub plan_area: f64,
}

impl Joined {
    pub fn area(&self) -> f64 {
        self.pieces.iter().map(|p| p.area).sum()
    }

    /// Total length of the lines of `kind`.
    pub fn length(&self, kind: LineKind) -> f64 {
        self.lines
            .iter()
            .filter(|l| l.line.kind == kind)
            .map(|l| l.line.length())
            .sum()
    }
}

/// What stands in or is cut out of the roof (MODEL-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// An upright solid through the roof: the roof ends on its sides.
    Chimney,
    /// A hole: its sides are edges of the roof.
    Opening,
}

/// A chimney or an opening: its plan outline.
#[derive(Debug, Clone, Copy)]
pub struct Block<'a> {
    pub outline: &'a [V2],
    pub kind: BlockKind,
}

/// What a roof window takes off the face it lies on (MODEL-019).
#[derive(Debug, Clone, PartialEq)]
pub struct WindowCut {
    pub part: usize,
    pub face: usize,
    /// The area of the window on its face, in the roof plane.
    pub area: f64,
    /// The pieces of the face it lies on (index in [`Joined::pieces`]) and
    /// its area on each.
    pub pieces: Vec<(usize, f64)>,
}

impl Joined {
    /// A roof window `width` along the eave and `height` up the slope,
    /// both in the roof plane, from its lower corner `(x, y)` at the start
    /// of the eave: the face it lies on and how much of it lies on that
    /// face. Where the corner lies on a line of the roof, the face is the
    /// one that holds most of the window. `None` where the window has no
    /// size or nothing of it lies on a sloped face.
    pub fn window(&self, x: f64, y: f64, width: f64, height: f64) -> Option<WindowCut> {
        let sized = |v: f64| v.is_finite() && v > 0.0;
        if !(x.is_finite() && y.is_finite() && sized(width) && sized(height)) {
            return None;
        }
        let corner = V2::new(x, y);
        let frame = |p: &Piece| {
            let plane = Plane::of(&p.polygon)?;
            let up = plane.g.unit()?;
            Some((plane, up, V2::new(up.y, -up.x)))
        };
        let plan =
            |p: &Piece| -> Vec<V2> { p.polygon.iter().map(|q| V2::new(q[0], q[1])).collect() };
        // What of the window lies on the face of `host`.
        let on = |host: &Piece| -> Option<WindowCut> {
            let (plane, up, along) = frame(host)?;
            let rise = (1.0 + plane.g.dot(plane.g)).sqrt();
            let rect: Poly = [
                corner,
                corner + along * width,
                corner + along * width + up * (height / rise),
                corner + up * (height / rise),
            ]
            .into_iter()
            .map(|q| (q, Tag::Inner))
            .collect();
            let pieces: Vec<(usize, f64)> = self
                .pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.part == host.part && p.face == host.face)
                .map(|(i, p)| {
                    let piece: Poly = plan(p).into_iter().map(|q| (q, Tag::Inner)).collect();
                    (i, area(&common(&piece, &rect)) * rise)
                })
                .filter(|(_, a)| *a > 0.0)
                .collect();
            Some(WindowCut {
                part: host.part,
                face: host.face,
                area: pieces.iter().map(|(_, a)| a).sum(),
                pieces,
            })
        };
        // Every face the corner lies in or on, once; the one that holds
        // most of the window.
        let mut best: Option<WindowCut> = None;
        let mut tried: Vec<(usize, usize)> = Vec::new();
        for p in &self.pieces {
            if tried.contains(&(p.part, p.face)) || locate(&plan(p), corner) == Where::Outside {
                continue;
            }
            tried.push((p.part, p.face));
            let Some(cut) = on(p) else { continue };
            if cut.area > best.as_ref().map_or(0.0, |b| b.area) {
                best = Some(cut);
            }
        }
        best
    }
}

/// A roof plane as a height over the plan: `g·p + c`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Plane {
    pub(crate) g: V2,
    pub(crate) c: f64,
}

impl Plane {
    pub(crate) fn at(&self, p: V2) -> f64 {
        self.g.dot(p) + self.c
    }

    /// The plane through a face's corners (Newell's normal).
    pub(crate) fn of(poly: &[[f64; 3]]) -> Option<Plane> {
        let n = poly.len();
        let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            nx += (a[1] - b[1]) * (a[2] + b[2]);
            ny += (a[2] - b[2]) * (a[0] + b[0]);
            nz += (a[0] - b[0]) * (a[1] + b[1]);
        }
        if !nz.is_finite() || nz.abs() <= POINT_EPS * POINT_EPS {
            return None;
        }
        let g = V2::new(-nx / nz, -ny / nz);
        let c = poly
            .iter()
            .map(|p| p[2] - g.dot(V2::new(p[0], p[1])))
            .sum::<f64>()
            / n as f64;
        (g.is_finite() && c.is_finite()).then_some(Plane { g, c })
    }
}

/// What the side of a convex piece lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Tag {
    /// The outline of the face itself.
    Own,
    /// A cut that is no line of the roof.
    Inner,
    /// The roof plane of another building: its part and face.
    Plane(usize, usize),
    /// The wall of another building: its part and the side of its outline.
    Wall(usize, usize),
    /// The side of a chimney or an opening.
    Block(usize),
    /// Where a dormer meets the plane of the roof it stands on.
    Host,
}

/// A convex polygon, counter-clockwise; the tag names the side that starts
/// at the corner.
pub(crate) type Poly = Vec<(V2, Tag)>;

pub(crate) fn area(p: &Poly) -> f64 {
    let n = p.len();
    if n < 3 {
        return 0.0;
    }
    (0..n).map(|i| p[i].0.cross(p[(i + 1) % n].0)).sum::<f64>() / 2.0
}

/// The part of `poly` with `n·p <= c`; the new side is tagged `tag`.
pub(crate) fn clip(poly: &Poly, n: V2, c: f64, tag: Tag) -> Poly {
    let mut out: Poly = Vec::with_capacity(poly.len() + 2);
    clip_into(poly, n, c, tag, &mut out);
    out
}

/// `clip` written into `out`, whatever it held before.
fn clip_into(poly: &Poly, n: V2, c: f64, tag: Tag, out: &mut Poly) {
    out.clear();
    let m = poly.len();
    crate::work::tick(m);
    for i in 0..m {
        let ((a, ta), (b, _)) = (poly[i], poly[(i + 1) % m]);
        let (da, db) = (n.dot(a) - c, n.dot(b) - c);
        let (ia, ib) = (da <= POINT_EPS, db <= POINT_EPS);
        match (ia, ib) {
            (true, true) => out.push((a, ta)),
            (true, false) => {
                if da >= -POINT_EPS {
                    // On the line: the new side starts here.
                    out.push((a, tag));
                } else {
                    out.push((a, ta));
                    out.push((a + (b - a) * (da / (da - db)), tag));
                }
            }
            (false, true) => {
                if db < -POINT_EPS {
                    out.push((a + (b - a) * (da / (da - db)), ta));
                }
            }
            (false, false) => {}
        }
    }
    tidy(out);
}

/// Sides without length go; a polygon without area is empty.
fn tidy(p: &mut Poly) {
    let n = p.len();
    if n > 0 {
        let first = p[0].0;
        let mut kept = 0;
        for i in 0..n {
            let next = if i + 1 < n { p[i + 1].0 } else { first };
            let d = p[i].0 - next;
            if d.dot(d) > POINT_EPS * POINT_EPS {
                p[kept] = p[i];
                kept += 1;
            }
        }
        p.truncate(kept);
    }
    if p.len() < 3 || area(p) <= POINT_EPS * POINT_EPS {
        p.clear();
    }
}

/// The outward normal and offset of side `i` of a convex polygon.
fn side(p: &Poly, i: usize) -> Option<(V2, f64)> {
    let (a, b) = (p[i].0, p[(i + 1) % p.len()].0);
    let u = (b - a).unit()?;
    let n = -u.left();
    Some((n, n.dot(a)))
}

/// The box of an outline: lowest and highest `x` and `y`.
fn span(p: &Poly) -> [f64; 4] {
    p.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |m, (q, _)| [m[0].min(q.x), m[1].min(q.y), m[2].max(q.x), m[3].max(q.y)],
    )
}

/// Two boxes lie more than `by` apart.
fn apart(m: &[f64; 4], o: &[f64; 4], by: f64) -> bool {
    m[0] > o[2] + by || o[0] > m[2] + by || m[1] > o[3] + by || o[1] > m[3] + by
}

/// What `a` and the convex `b` have in common; sides cut by `b` carry its
/// tags.
pub(crate) fn common(a: &Poly, b: &Poly) -> Poly {
    crate::work::tick(a.len() + b.len());
    // Two outlines whose boxes lie apart have nothing in common.
    if apart(&span(a), &span(b), POINT_EPS) {
        return Vec::new();
    }
    common_within(a, b, &sides(b))
}

/// The sides of a convex polygon as `side` gives them, found once for
/// everything that is cut by it.
type Sides = Vec<Option<(V2, f64)>>;

fn sides(b: &Poly) -> Sides {
    (0..b.len()).map(|i| side(b, i)).collect()
}

/// `common` of two outlines whose boxes reach each other, with the sides
/// of `b`.
fn common_within(a: &Poly, b: &Poly, sides: &Sides) -> Poly {
    crate::work::tick(a.len() * sides.len());
    // Nothing of `a` is left by a side of `b` that the whole of `a` lies
    // beyond: asked before anything is built.
    if sides
        .iter()
        .flatten()
        .any(|(n, c)| a.iter().all(|(q, _)| n.dot(*q) - c > POINT_EPS))
    {
        return Vec::new();
    }
    let (mut out, mut next) = (a.clone(), Vec::with_capacity(a.len() + b.len()));
    for (i, s) in sides.iter().enumerate() {
        let Some((n, c)) = *s else { continue };
        clip_into(&out, n, c, b[i].1, &mut next);
        std::mem::swap(&mut out, &mut next);
        if out.is_empty() {
            return Vec::new();
        }
    }
    out
}

/// Every outline of `list` without `b`, in their order: `without` of each,
/// with nothing built anew while `b` meets none of them. Whether `b` met
/// any of them.
fn all_without(list: &mut Vec<Poly>, b: &Poly) -> bool {
    let mut out: Option<Vec<Poly>> = None;
    let reach = span(b);
    let mut known: Option<Sides> = None;
    for (i, t) in list.iter().enumerate() {
        crate::work::tick(t.len());
        let meets = !apart(&span(t), &reach, POINT_EPS) && {
            let sides = known.get_or_insert_with(|| sides(b));
            !common_within(t, b, sides).is_empty()
        };
        match (&known, meets) {
            (Some(sides), true) => out
                .get_or_insert_with(|| list[..i].to_vec())
                .extend(cut_away(t, sides)),
            _ => {
                if let Some(o) = &mut out {
                    o.push(t.clone());
                }
            }
        }
    }
    match out {
        Some(o) => {
            *list = o;
            true
        }
        None => false,
    }
}

/// `a` without the convex `b`, as convex pieces; every cut is an inner one.
pub(crate) fn without(a: &Poly, b: &Poly) -> Vec<Poly> {
    if common(a, b).is_empty() {
        return vec![a.clone()];
    }
    cut_away(a, &sides(b))
}

/// `without` for an `a` that is known to have something in common with
/// the polygon of these sides.
fn cut_away(a: &Poly, sides: &Sides) -> Vec<Poly> {
    let (mut rest, mut next) = (a.clone(), Vec::with_capacity(a.len() + sides.len()));
    let mut out = Vec::new();
    for (n, c) in sides.iter().flatten().copied() {
        let beyond = clip(&rest, -n, -c, Tag::Inner);
        if !beyond.is_empty() {
            out.push(beyond);
        }
        clip_into(&rest, n, c, Tag::Inner, &mut next);
        std::mem::swap(&mut rest, &mut next);
        if rest.is_empty() {
            break;
        }
    }
    out
}

/// The stretches of the side `a b` of something cut away that a piece of
/// `pieces` lies against from outside with a side that is a cut: where
/// the face ends there by itself nothing was cut away.
fn against(pieces: &[Poly], a: V2, b: V2) -> Vec<(V2, V2)> {
    let Some(u) = (b - a).unit() else {
        return Vec::new();
    };
    let len = (b - a).len();
    let mut out = Vec::new();
    for p in pieces {
        let n = p.len();
        crate::work::tick(n);
        for i in 0..n {
            let (q, r) = (p[i].0, p[(i + 1) % n].0);
            if p[i].1 == Tag::Own
                || (r - q).dot(u) >= 0.0
                || u.cross(q - a).abs() > 4.0 * POINT_EPS
                || u.cross(r - a).abs() > 4.0 * POINT_EPS
            {
                continue;
            }
            let (s, t) = (u.dot(q - a), u.dot(r - a));
            let (lo, hi) = (s.min(t).max(0.0), s.max(t).min(len));
            if hi - lo > POINT_EPS {
                out.push((a + u * lo, a + u * hi));
            }
        }
    }
    out
}

/// A simple polygon without doubled or straight corners, counter-clockwise.
pub(crate) fn clean(pts: &[V2]) -> Vec<V2> {
    let mut p: Vec<V2> = Vec::with_capacity(pts.len());
    for &q in pts {
        if p.last().is_none_or(|l| (*l - q).len() > POINT_EPS) {
            p.push(q);
        }
    }
    while p.len() > 1 && (p[0] - p[p.len() - 1]).len() <= POINT_EPS {
        p.pop();
    }
    loop {
        let n = p.len();
        crate::work::tick(n);
        if n < 3 {
            return Vec::new();
        }
        let straight = (0..n).find(|&i| {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (u, v) = (b - a, c - b);
            u.cross(v).abs() <= POINT_EPS * (u.len() + v.len()) && u.dot(v) > 0.0
        });
        match straight {
            Some(i) => {
                p.remove(i);
            }
            None => break,
        }
    }
    if signed_area(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// The triangles of the simple polygon `p` (ear clipping); a side of a
/// triangle that is side `i` of `p` is tagged by `outer(i)`, a diagonal is
/// an inner cut.
pub(crate) fn triangles(p: &[V2], outer: impl Fn(usize) -> Tag) -> Result<Vec<Poly>, RoofError> {
    let n = p.len();
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    let tag = |a: usize, b: usize| {
        if (a + 1) % n == b {
            outer(a)
        } else {
            Tag::Inner
        }
    };
    while idx.len() > 3 {
        let m = idx.len();
        let ear = (0..m).find(|&k| {
            crate::work::tick(m);
            let (a, b, c) = (p[idx[(k + m - 1) % m]], p[idx[k]], p[idx[(k + 1) % m]]);
            if (b - a).cross(c - b) <= POINT_EPS * POINT_EPS {
                return false;
            }
            // No other corner inside the ear or on its new side.
            idx.iter().all(|&j| {
                let q = p[j];
                if [a, b, c].iter().any(|v| (*v - q).len() <= POINT_EPS) {
                    return true;
                }
                let (d1, d2, d3) = (
                    (b - a).cross(q - a),
                    (c - b).cross(q - b),
                    (a - c).cross(q - c),
                );
                !(d1 >= -POINT_EPS && d2 >= -POINT_EPS && d3 >= -POINT_EPS)
            })
        });
        let Some(k) = ear else {
            return Err(RoofError::Internal(
                "a face could not be cut into triangles",
            ));
        };
        let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
        out.push(vec![
            (p[ia], tag(ia, ib)),
            (p[ib], tag(ib, ic)),
            (p[ic], tag(ic, ia)),
        ]);
        idx.remove(k);
    }
    if idx.len() == 3 {
        let (ia, ib, ic) = (idx[0], idx[1], idx[2]);
        out.push(vec![
            (p[ia], tag(ia, ib)),
            (p[ib], tag(ib, ic)),
            (p[ic], tag(ic, ia)),
        ]);
    }
    Ok(out
        .into_iter()
        .map(|mut t| {
            tidy(&mut t);
            t
        })
        .filter(|t| !t.is_empty())
        .collect())
}

/// Where `p` lies in the simple polygon `poly`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Where {
    Inside,
    OnSide,
    Outside,
}

pub(crate) fn locate(poly: &[V2], p: V2) -> Where {
    let n = poly.len();
    crate::work::tick(n);
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        // Farther from the side's box than twice the tolerance it is not
        // on the side; the distance is asked only near it.
        let r = 8.0 * POINT_EPS;
        let near = p.x >= a.x.min(b.x) - r
            && p.x <= a.x.max(b.x) + r
            && p.y >= a.y.min(b.y) - r
            && p.y <= a.y.max(b.y) + r;
        if near && crate::predicates::segment_distance2(p, a, b) <= 16.0 * POINT_EPS * POINT_EPS {
            return Where::OnSide;
        }
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x > p.x {
                inside = !inside;
            }
        }
    }
    if inside {
        Where::Inside
    } else {
        Where::Outside
    }
}

/// One building prepared for the join.
struct Part {
    /// The wall outline, counter-clockwise.
    walls: Vec<V2>,
    /// The eave outline.
    eaves: Vec<V2>,
    /// For every face: its plan outline and its plane.
    faces: Vec<(Vec<V2>, Plane)>,
    /// For every face the box of its plan outline: lowest and highest
    /// `x` and `y`.
    boxes: Vec<[f64; 4]>,
    /// The box of the walls, the eave outline and every face together.
    around: [f64; 4],
    /// For every face its triangles (inner tags only).
    whole: Vec<Vec<Poly>>,
    /// For every face its triangles within the wall outline: what of the
    /// building's solid lies under the face.
    solid: Vec<Vec<Poly>>,
    /// For every face its triangles outside the wall outline: its overhang.
    strip: Vec<Vec<Poly>>,
    /// For every face the height of its wall's eave.
    eave: Vec<f64>,
    /// A dormer's host plane: there is only what lies above it.
    above: Option<Plane>,
}

/// `tris` where `plane` lies above `host`, the cut tagged `tag`.
fn above_host(tris: &[Poly], plane: &Plane, host: &Plane, tag: Tag) -> Vec<Poly> {
    let d = plane.g - host.g;
    let l = d.len();
    if l <= PARALLEL_EPS {
        return if plane.c > host.c + SURFACE_EPS {
            tris.to_vec()
        } else {
            Vec::new()
        };
    }
    tris.iter()
        .map(|t| clip(t, d * (-1.0 / l), (plane.c - host.c) / l, tag))
        .filter(|t| !t.is_empty())
        .collect()
}

fn prepare(k: usize, b: &Building<'_>, above: Option<Plane>) -> Result<Part, RoofError> {
    let walls = clean(&b.walls.iter().map(|w| w.a).collect::<Vec<_>>());
    if walls.len() < 3 {
        return Err(RoofError::Input("fewer than three walls"));
    }
    let wall_tris = triangles(&walls, |i| Tag::Wall(k, i))?;
    let wall_boxes: Vec<[f64; 4]> = wall_tris.iter().map(span).collect();
    let mut faces = Vec::with_capacity(b.roof.faces.len());
    let (mut whole, mut solid, mut strip, mut eave) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for f in &b.roof.faces {
        let plan = clean(
            &f.polygon
                .iter()
                .map(|p| V2::new(p[0], p[1]))
                .collect::<Vec<_>>(),
        );
        let plane = Plane::of(&f.polygon).ok_or(RoofError::Internal("a face has no plane"))?;
        let tris = if plan.len() < 3 {
            Vec::new()
        } else {
            triangles(&plan, |_| Tag::Inner)?
        };
        // A triangle of the walls whose box lies clear of the face's has
        // nothing in common with any piece of it.
        let m = boxed(&plan);
        crate::work::tick(wall_tris.len());
        let near: Vec<&Poly> = wall_tris
            .iter()
            .zip(&wall_boxes)
            .filter(|(_, o)| !apart(&m, o, 2.0 * POINT_EPS))
            .map(|(w, _)| w)
            .collect();
        let mut under = Vec::new();
        for t in &tris {
            for w in &near {
                let c = common(w, t);
                if !c.is_empty() {
                    under.push(c);
                }
            }
        }
        let mut over: Vec<Poly> = tris.clone();
        for w in &near {
            all_without(&mut over, w);
        }
        faces.push((plan, plane));
        whole.push(tris);
        solid.push(under);
        strip.push(over);
        eave.push(
            b.walls
                .get(f.wall)
                .and_then(|w| w.profile.first_knot())
                .unwrap_or(f64::NEG_INFINITY),
        );
    }
    // Where one roof of the building runs under the overhang of another
    // (MODEL-017) the solid ends at the lower one: the overhang above it
    // is a surface only.
    let full = solid.clone();
    let boxes: Vec<[f64; 4]> = faces.iter().map(|(plan, _)| boxed(plan)).collect();
    let full_boxes: Vec<Vec<[f64; 4]>> =
        full.iter().map(|l| l.iter().map(span).collect()).collect();
    for (gi, under) in solid.iter_mut().enumerate() {
        let (gplan, gplane): &(Vec<V2>, Plane) = &faces[gi];
        if gplan.len() < 3 {
            continue;
        }
        let mut under_boxes: Vec<[f64; 4]> = under.iter().map(span).collect();
        for (hi, (hplan, hplane)) in faces.iter().enumerate() {
            crate::work::tick(1);
            if hi == gi || hplan.len() < 3 || one_plane(gplane, hplane, hplan[0]) {
                continue;
            }
            // Two faces whose boxes lie clear of each other cut nothing
            // from each other: `common` would find every pair of their
            // pieces apart.
            if under.is_empty() || apart(&boxes[gi], &boxes[hi], 2.0 * POINT_EPS) {
                continue;
            }
            let d = gplane.g - hplane.g;
            let l = d.len();
            if l <= PARALLEL_EPS && hplane.at(hplan[0]) >= gplane.at(hplan[0]) {
                continue;
            }
            for (t, m) in full[hi].iter().zip(&full_boxes[hi]) {
                crate::work::tick(under_boxes.len());
                // What is cut lies within the triangle it is cut from: a
                // triangle clear of every piece cuts nothing.
                if under_boxes.iter().all(|o| apart(m, o, 2.0 * POINT_EPS)) {
                    continue;
                }
                let cutter = if l <= PARALLEL_EPS {
                    t.clone()
                } else {
                    clip(t, d * (-1.0 / l), (gplane.c - hplane.c) / l, Tag::Inner)
                };
                if cutter.is_empty() {
                    continue;
                }
                all_without(under, &cutter);
                under_boxes = under.iter().map(span).collect();
            }
        }
    }
    if let Some(host) = &above {
        for (gi, (_, plane)) in faces.iter().enumerate() {
            for set in [&mut whole, &mut solid, &mut strip] {
                set[gi] = above_host(&set[gi], plane, host, Tag::Inner);
            }
        }
    }
    let eaves = clean(&b.roof.outline);
    let around = boxes
        .iter()
        .chain([&boxed(&walls), &boxed(&eaves)])
        .fold(boxed(&[]), |m, o| {
            [
                m[0].min(o[0]),
                m[1].min(o[1]),
                m[2].max(o[2]),
                m[3].max(o[3]),
            ]
        });
    Ok(Part {
        above,
        walls,
        eaves,
        faces,
        boxes,
        around,
        whole,
        solid,
        strip,
        eave,
    })
}

/// The overhangs of face `fi` of `pa` and face `gi` of `pb` cross each
/// other: over the plan they have in common each is the higher one
/// somewhere.
fn crosses(pa: &Part, fi: usize, pb: &Part, gi: usize) -> bool {
    let (plane, gplane) = (&pa.faces[fi].1, &pb.faces[gi].1);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for t in &pa.strip[fi] {
        for c in &pb.strip[gi] {
            for (q, _) in common(t, c) {
                let d = gplane.at(q) - plane.at(q);
                lo = lo.min(d);
                hi = hi.max(d);
            }
        }
    }
    lo < -SURFACE_EPS && hi > SURFACE_EPS
}

/// The face of the triangles `inner` lies within the face of `outer` in
/// plan: what of it lies outside is no more than `AREA_EPS` of its area
/// (or of 1 m²), and it has an area (MODEL-018).
fn within(inner: &[Poly], outer: &[Poly]) -> bool {
    let whole: f64 = inner.iter().map(area).sum();
    if whole <= POINT_EPS * POINT_EPS {
        return false;
    }
    let mut shared = 0.0;
    for t in inner {
        for o in outer {
            shared += area(&common(t, o));
        }
    }
    whole - shared <= AREA_EPS * whole.max(1.0)
}

/// Two planes are one plane as drawn: parallel and no more than
/// `DRAWN_EPS` apart, measured square to them (MODEL-018).
fn one_plane(a: &Plane, b: &Plane, at: V2) -> bool {
    let d = a.g - b.g;
    d.dot(d) <= PARALLEL_EPS * PARALLEL_EPS
        && (a.at(at) - b.at(at)).abs() <= DRAWN_EPS * (1.0 + a.g.dot(a.g)).sqrt()
}

/// The roofs of `buildings` as one roof (MODEL-018).
pub fn join(buildings: &[Building<'_>]) -> Result<Joined, RoofError> {
    join_with(buildings, &[])
}

/// The roofs of `buildings` as one roof (MODEL-018) with the chimneys and
/// openings `blocks` cut out of it (MODEL-019).
pub fn join_with(buildings: &[Building<'_>], blocks: &[Block<'_>]) -> Result<Joined, RoofError> {
    join_all(buildings, &[], blocks)
}

/// The roofs of `buildings` as one roof (MODEL-018) with the `dormers`
/// standing on it (MODEL-020) and the chimneys and openings `blocks` cut
/// out of it (MODEL-019). A dormer's part number follows the buildings'.
pub fn join_all(
    buildings: &[Building<'_>],
    dormers: &[Dormer<'_>],
    blocks: &[Block<'_>],
) -> Result<Joined, RoofError> {
    Joiner::new(buildings).join(dormers, blocks)
}

/// Where a dormer's walls and roof lie and its host plane: a dormer
/// prepared for the join with these is prepared again only when they
/// change.
type DormerKey = (*const Wall, usize, *const Roof, [u64; 3]);

/// Several joins of the same buildings ([`join_all`]), each with dormers
/// and blocks of its own: every building, and every dormer that comes
/// again at the same place in the list, is prepared for the join once
/// for all of them.
pub struct Joiner<'a> {
    buildings: &'a [Building<'a>],
    /// The buildings prepared so far and after them the dormers.
    parts: Vec<Part>,
    /// For every dormer prepared after the buildings, what it was
    /// prepared from.
    keys: Vec<DormerKey>,
}

impl<'a> Joiner<'a> {
    pub fn new(buildings: &'a [Building<'a>]) -> Self {
        Joiner {
            buildings,
            parts: Vec::new(),
            keys: Vec::new(),
        }
    }

    /// [`join_all`] of the buildings with `dormers` and `blocks`.
    pub fn join(
        &mut self,
        dormers: &[Dormer<'a>],
        blocks: &[Block<'_>],
    ) -> Result<Joined, RoofError> {
        let all = self.ready(dormers)?;
        joined(&all, dormers.len(), &self.parts[..all.len()], blocks)
    }

    /// The pieces of the buildings' faces (not the dormers') as
    /// [`Joiner::join`] cuts them with no dormer and with each first
    /// `k` of `dormers` in turn, before the strips of MODEL-018's lines
    /// side by side: `step(k, faces)` for `k` from 0 to `dormers.len()`,
    /// every face with pieces in the order of the join's pieces. A dormer
    /// is cut into the faces left by the dormers before it, so the work
    /// is that of one join, not one per dormer. `false`, and no step,
    /// where faces of two buildings are one plane as drawn: their
    /// surface is counted with a building as the other is cut by the
    /// dormers.
    pub fn each_dormer(
        &mut self,
        dormers: &[Dormer<'a>],
        mut step: impl FnMut(usize, &[FaceCut<'_>]) -> Result<(), RoofError>,
    ) -> Result<bool, RoofError> {
        let all = self.ready(dormers)?;
        let houses = self.buildings.len();
        let parts = &self.parts[..all.len()];
        for a in 0..houses {
            for (fi, (plan, plane)) in parts[a].faces.iter().enumerate() {
                for pb in &parts[..a] {
                    crate::work::tick(pb.faces.len());
                    let one = pb.faces.iter().zip(&pb.boxes).any(|((gplan, gplane), m)| {
                        gplan.len() >= 3
                            && plan.len() >= 3
                            && !apart(&parts[a].boxes[fi], m, 16.0 * POINT_EPS)
                            && one_plane(plane, gplane, gplan[0])
                    });
                    if one {
                        return Ok(false);
                    }
                }
            }
        }
        // Nothing of a building before it is asked for (no faces of one
        // plane), so no face needs another's pieces.
        let kept: Vec<Vec<Vec<Poly>>> = parts
            .iter()
            .map(|p| vec![Vec::new(); p.faces.len()])
            .collect();
        let mut faces: Vec<(usize, usize, Vec<Poly>, Vec<Piece>)> = Vec::new();
        let mut marks = Vec::new();
        for (a, pa) in parts[..houses].iter().enumerate() {
            for (fi, (plan, _)) in pa.faces.iter().enumerate() {
                if plan.len() < 3 {
                    continue;
                }
                let (mut pieces, _) = start(pa, fi)?;
                for b in 0..houses {
                    let _ = cut_by(parts, &kept, a, fi, b, &mut pieces, &mut marks);
                    marks.clear();
                }
                faces.push((a, fi, pieces, Vec::new()));
            }
        }
        let as_pieces = |a: usize, fi: usize, pieces: &[Poly]| -> Vec<Piece> {
            let plane = parts[a].faces[fi].1;
            let rise = (1.0 + plane.g.dot(plane.g)).sqrt();
            pieces
                .iter()
                .map(|p| Piece {
                    part: a,
                    face: fi,
                    polygon: p.iter().map(|(q, _)| [q.x, q.y, plane.at(*q)]).collect(),
                    area: area(p) * rise,
                })
                .collect()
        };
        for f in &mut faces {
            f.3 = as_pieces(f.0, f.1, &f.2);
        }
        let mut took: Vec<Option<[f64; 4]>> = vec![None; faces.len()];
        for k in 0..=dormers.len() {
            if k > 0 {
                let b = houses + k - 1;
                for (f, t) in faces.iter_mut().zip(&mut took) {
                    *t = cut_by(parts, &kept, f.0, f.1, b, &mut f.2, &mut marks);
                    marks.clear();
                    if t.is_some() {
                        f.3 = as_pieces(f.0, f.1, &f.2);
                    }
                }
            }
            let cuts: Vec<FaceCut<'_>> = faces
                .iter()
                .zip(&took)
                .map(|(f, t)| FaceCut {
                    part: f.0,
                    face: f.1,
                    pieces: &f.3,
                    took: *t,
                })
                .collect();
            step(k, &cuts)?;
        }
        Ok(true)
    }

    /// Every building and every dormer prepared, the buildings and then
    /// the dormers as buildings.
    fn ready(&mut self, dormers: &[Dormer<'a>]) -> Result<Vec<Building<'a>>, RoofError> {
        let houses = self.buildings.len();
        let all: Vec<Building<'a>> = self
            .buildings
            .iter()
            .copied()
            .chain(dormers.iter().map(|d| Building {
                walls: d.walls,
                roof: d.roof,
            }))
            .collect();
        if dormers
            .iter()
            .any(|d| d.host.iter().any(|v| !v.is_finite()))
        {
            return Err(RoofError::Input("a dormer without a host plane"));
        }
        // In the order of the parts: the first that cannot be prepared
        // is the error.
        for (k, b) in all.iter().enumerate().take(houses).skip(self.parts.len()) {
            self.parts.push(prepare(k, b, None)?);
        }
        for (d, dormer) in dormers.iter().enumerate() {
            let key: DormerKey = (
                dormer.walls.as_ptr(),
                dormer.walls.len(),
                dormer.roof,
                dormer.host.map(f64::to_bits),
            );
            if self.keys.get(d) == Some(&key) {
                continue;
            }
            let k = houses + d;
            let host = Plane {
                g: V2::new(dormer.host[0], dormer.host[1]),
                c: dormer.host[2],
            };
            let part = prepare(k, &all[k], Some(host))?;
            if d < self.keys.len() {
                self.parts[k] = part;
                self.keys[d] = key;
            } else {
                self.parts.push(part);
                self.keys.push(key);
            }
        }
        Ok(all)
    }
}

/// A face of a building in a step of [`Joiner::each_dormer`].
#[derive(Debug, Clone, Copy)]
pub struct FaceCut<'s> {
    pub part: usize,
    pub face: usize,
    /// Its pieces, as the join gives them.
    pub pieces: &'s [Piece],
    /// The box (lowest and highest `x` and `y`) of what the step's dormer
    /// took of it, `None` where it took nothing.
    pub took: Option<[f64; 4]>,
}

/// The join of `buildings`, the last `dormers` of them dormers, prepared
/// as `parts`.
fn joined(
    buildings: &[Building<'_>],
    dormers: usize,
    parts: &[Part],
    blocks: &[Block<'_>],
) -> Result<Joined, RoofError> {
    let mut holes: Vec<Vec<V2>> = Vec::with_capacity(blocks.len());
    let mut hole_tris: Vec<Vec<Poly>> = Vec::with_capacity(blocks.len());
    for (k, b) in blocks.iter().enumerate() {
        let mut outline = clean(b.outline);
        if outline.len() < 3 || outline.iter().any(|q| !q.is_finite()) {
            return Err(RoofError::Input("a chimney or opening without an outline"));
        }
        if signed_area(&outline) < 0.0 {
            outline.reverse();
        }
        hole_tris.push(triangles(&outline, |_| Tag::Block(k))?);
        holes.push(outline);
    }
    let mut out = Joined::default();
    // The lines where a face ends on another building: the two buildings
    // and the line.
    let mut found: Vec<(usize, usize, usize, Line)> = Vec::new();
    // What is left of each face of the buildings gone through, before
    // chimneys and openings are cut out of it.
    let mut kept: Vec<Vec<Vec<Poly>>> = parts
        .iter()
        .map(|p| vec![Vec::new(); p.faces.len()])
        .collect();
    for (a, pa) in parts.iter().enumerate() {
        for (fi, (plan, plane)) in pa.faces.iter().enumerate() {
            if plan.len() < 3 {
                continue;
            }
            let (mut pieces, mut marks) = start(pa, fi)?;
            // A face whose box lies clear of this one's cuts nothing from
            // it and none of its sides lies against a piece of it.
            // (A piece may reach past its face's box by the tolerance of
            // the cut that made it, a little more at a sharp corner; the
            // margin is wider than that for corners over a few degrees.)
            for b in 0..parts.len() {
                let _ = cut_by(parts, &kept, a, fi, b, &mut pieces, &mut marks);
            }
            kept[a][fi] = pieces
                .iter()
                .map(|p| p.iter().map(|(q, _)| (*q, Tag::Inner)).collect())
                .collect();
            let rise = (1.0 + plane.g.dot(plane.g)).sqrt();
            for (k, tris) in hole_tris.iter().enumerate() {
                crate::work::tick(pieces.len());
                let before: f64 = pieces.iter().map(area).sum();
                for cutter in tris {
                    let m = cutter.len();
                    for i in 0..m {
                        if matches!(cutter[i].1, Tag::Block(..)) {
                            marks.push((cutter[i].0, cutter[(i + 1) % m].0, cutter[i].1));
                        }
                    }
                    all_without(&mut pieces, cutter);
                }
                let left: f64 = pieces.iter().map(area).sum();
                if before - left > 0.0 {
                    out.taken.push(Taken {
                        block: k,
                        part: a,
                        face: fi,
                        area: (before - left) * rise,
                        plan_area: before - left,
                    });
                }
            }
            let at = |q: V2| [q.x, q.y, plane.at(q)];
            for p in &pieces {
                out.pieces.push(Piece {
                    part: a,
                    face: fi,
                    polygon: p.iter().map(|(q, _)| at(*q)).collect(),
                    area: area(p) * rise,
                });
            }
            for &(ma, mb, tag) in &marks {
                crate::work::tick(1);
                let Some(u) = (mb - ma).unit() else { continue };
                // The side the pieces lie on.
                let into = -u.left();
                // A side of a chimney or an opening is one line in the
                // plane, level or not as the whole side is (MODEL-019),
                // however the pieces of the face it runs along are cut.
                let whole = matches!(tag, Tag::Block(_))
                    .then(|| flat(plane.at(ma) - plane.at(mb), (mb - ma).len()));
                for (q, r) in against(&pieces, ma, mb) {
                    let level =
                        whole.unwrap_or_else(|| flat(plane.at(q) - plane.at(r), (r - q).len()));
                    let (kind, other) = match tag {
                        Tag::Plane(b, gi) => {
                            let kind = if !level {
                                LineKind::Valley
                            } else if plane.g.dot(into) > 0.0
                                && parts[b].faces[gi].1.g.dot(into) < 0.0
                            {
                                // Both planes rise away from a gutter.
                                LineKind::Gutter
                            } else {
                                // One goes on rising at another pitch.
                                LineKind::Break
                            };
                            (kind, b)
                        }
                        Tag::Host => {
                            let host = pa.above.map_or(V2::new(0.0, 0.0), |h| h.g);
                            let kind = if !level {
                                LineKind::Valley
                            } else if plane.g.dot(into) > 0.0 && host.dot(into) < 0.0 {
                                LineKind::Gutter
                            } else {
                                LineKind::Break
                            };
                            (kind, a)
                        }
                        Tag::Wall(b, _) => {
                            let kind = if !level {
                                LineKind::WallValley
                            } else if plane.g.dot(into) > 0.0 {
                                LineKind::WallRear
                            } else {
                                LineKind::WallFront
                            };
                            (kind, b)
                        }
                        Tag::Block(k) if blocks[k].kind == BlockKind::Chimney => {
                            let kind = if !level {
                                LineKind::WallValley
                            } else if plane.g.dot(into) > 0.0 {
                                LineKind::WallRear
                            } else {
                                LineKind::WallFront
                            };
                            (kind, a)
                        }
                        Tag::Block(_) => {
                            // The side of a hole is an edge of the roof:
                            // the lower edge of the plane above it, the top
                            // of the plane below it, a verge beside it.
                            let up = plane.g.unit();
                            let kind = if level && plane.g.dot(into) > 0.0 {
                                LineKind::Eave
                            } else if level {
                                LineKind::ShedTop
                            } else if up.is_some_and(|up| u.cross(up).abs() > PARALLEL_EPS) {
                                LineKind::VergeOblique
                            } else if up.is_some_and(|up| into.dot(up.left()) < 0.0) {
                                LineKind::VergeLeft
                            } else {
                                LineKind::VergeRight
                            };
                            (kind, a)
                        }
                        _ => continue,
                    };
                    let line = Line {
                        kind,
                        a: at(q),
                        b: at(r),
                        walls: [Some(buildings[a].roof.faces[fi].wall), None],
                    };
                    found.push((a, fi, other, line));
                }
            }
        }
    }
    let surface: Vec<Surface> = out
        .pieces
        .iter()
        .map(|p| {
            let plan: Vec<V2> = p.polygon.iter().map(|q| V2::new(q[0], q[1])).collect();
            let plane = parts[p.part].faces[p.face].1;
            Surface {
                span: boxed(&plan),
                drawn: DRAWN_EPS * (1.0 + plane.g.dot(plane.g)).sqrt(),
                plan,
                plane,
                part: p.part,
            }
        })
        .collect();
    let sheets = sheets(&surface);
    let filed = Filed::new(parts, &holes, &surface, &sheets);
    // What a third building hides of them.
    let mut met: Vec<JoinedLine> = Vec::new();
    // For every line of `met`: the building and face it is the edge of.
    let mut met_of: Vec<(usize, Option<usize>)> = Vec::new();
    for (a, fi, other, line) in &found {
        for (s, t) in seen(
            parts,
            &holes,
            (&surface, &sheets, &filed),
            line,
            &[*a, *other],
            usize::MAX,
            &[],
        ) {
            met.push(JoinedLine {
                part: *a.min(other),
                line: stretch(line, s, t),
            });
            met_of.push((*a, Some(*fi)));
        }
    }
    // The lines each roof has alone, where no other building hides them.
    let mut own: Vec<JoinedLine> = Vec::new();
    for (a, b) in buildings.iter().enumerate() {
        for l in &b.roof.lines {
            crate::work::tick(b.roof.faces.len());
            // The faces the line belongs to: those of its walls.
            let mine: Vec<usize> = b
                .roof
                .faces
                .iter()
                .enumerate()
                .filter(|(_, f)| l.walls.contains(&Some(f.wall)))
                .map(|(i, _)| i)
                .collect();
            for (s, t) in seen(
                parts,
                &holes,
                (&surface, &sheets, &filed),
                l,
                &[a],
                a,
                &mine,
            ) {
                for (s, t, met) in on_a_roof(parts, a, &mine, l, s, t) {
                    for (s, t, kind) in against_a_block(&holes, blocks, l, s, t) {
                        let mut line = stretch(l, s, t);
                        if let Some(met) = met {
                            line.kind = met;
                        }
                        if let Some(kind) = kind {
                            line.kind = kind;
                        }
                        own.push(JoinedLine { part: a, line });
                    }
                }
            }
        }
    }
    let own = lying_on_each_other(buildings, own);
    let of: Vec<(usize, Option<usize>)> =
        own.iter().map(|l| (l.part, None)).chain(met_of).collect();
    let mut lines = own;
    lines.extend(met);
    // Lines of two buildings side by side closer than drawn are one, and
    // the strip between them is not built (MODEL-018).
    let (lines, strips) = side_by_side(lines, &of);
    for (b, f, strip) in strips {
        let Some((_, plane)) = parts.get(b).and_then(|pb| pb.faces.get(f)) else {
            continue;
        };
        let rise = (1.0 + plane.g.dot(plane.g)).sqrt();
        let mut kept: Vec<Piece> = Vec::with_capacity(out.pieces.len());
        let mut plan_taken = 0.0;
        for p in std::mem::take(&mut out.pieces) {
            if p.part != b || p.face != f {
                kept.push(p);
                continue;
            }
            let poly: Poly = p
                .polygon
                .iter()
                .map(|q| (V2::new(q[0], q[1]), Tag::Inner))
                .collect();
            plan_taken += area(&poly);
            for rest in without(&poly, &strip) {
                plan_taken -= area(&rest);
                kept.push(Piece {
                    part: b,
                    face: f,
                    polygon: rest.iter().map(|(q, _)| [q.x, q.y, plane.at(*q)]).collect(),
                    area: area(&rest) * rise,
                });
            }
        }
        out.pieces = kept;
        if plan_taken > 0.0 {
            out.strips.push(Strip {
                part: b,
                face: f,
                outline: strip.iter().map(|(q, _)| *q).collect(),
                area: plan_taken * rise,
                plan_area: plan_taken,
            });
        }
    }
    // A line found where a face ends on another building may be one a
    // roof has alone already: it is counted once.
    out.lines = lines;
    out.lines = once(std::mem::take(&mut out.lines));
    out.lines.retain(|l| l.line.length() > POINT_EPS);
    if out.pieces.iter().any(|p| !p.area.is_finite())
        || out
            .lines
            .iter()
            .any(|l| l.line.a.iter().chain(&l.line.b).any(|v| !v.is_finite()))
    {
        return Err(RoofError::NotFinite);
    }
    // Under a face that leans outward above a plane two planes of its
    // own building lie over each other, and the join takes one roof over
    // every point: no other building, nothing of a dormer and no block
    // may lie there (MODEL-023). A dormer's own front that leans over
    // its host has only the host under it.
    let plan = |p: &[[f64; 3]]| -> Vec<V2> { p.iter().map(|q| V2::new(q[0], q[1])).collect() };
    let houses = buildings.len() - dormers;
    for (k, b) in buildings[..houses].iter().enumerate() {
        for u in &b.roof.uprights {
            crate::work::tick(houses + out.pieces.len() + holes.len());
            let lean = plan(&u.polygon);
            if signed_area(&lean) >= -POINT_EPS {
                continue;
            }
            let met = |other: &[V2]| crate::overlap::common(&lean, other, None).abs() > POINT_EPS;
            let house = (0..houses).any(|o| o != k && met(&buildings[o].roof.outline));
            let dormer = out
                .pieces
                .iter()
                .any(|p| p.part >= houses && met(&plan(&p.polygon)));
            if house || dormer || holes.iter().any(|h| met(h)) {
                return Err(RoofError::NotCovered(UNDER_A_LEAN));
            }
        }
    }
    Ok(out)
}

/// The convex pieces of a face and the marks along its sides.
type Started = (Vec<Poly>, Vec<(V2, V2, Tag)>);

/// The triangles of face `fi` of `pa` before any other building cuts
/// them: above its host for a dormer, without what lies under a face of
/// its own building that is one plane with it and lies over it; and the
/// sides of what was cut away that lie on its host.
fn start(pa: &Part, fi: usize) -> Result<Started, RoofError> {
    let (plan, plane) = &pa.faces[fi];
    let mut pieces = triangles(plan, |_| Tag::Own)?;
    // The sides of what is cut away that lie on another roof or
    // on another building's wall.
    let mut marks: Vec<(V2, V2, Tag)> = Vec::new();
    if let Some(host) = &pa.above {
        pieces = above_host(&pieces, plane, host, Tag::Host);
        for piece in &pieces {
            let m = piece.len();
            for i in 0..m {
                if piece[i].1 == Tag::Host {
                    // As the side of what was cut away: the other way round.
                    marks.push((piece[(i + 1) % m].0, piece[i].0, Tag::Host));
                }
            }
        }
    }
    // A face of its own building that is one plane with it as
    // drawn and lies over it, no more than `DRAWN_EPS` above it
    // (an overhang over a lower roof, MODEL-017): what lies under
    // that face is not built, and no line runs where it ends.
    for (gi, (gplan, gplane)) in pa.faces.iter().enumerate() {
        if gi == fi
            || gplan.len() < 3
            || apart(&pa.boxes[fi], &pa.boxes[gi], 16.0 * POINT_EPS)
            || !one_plane(plane, gplane, gplan[0])
            || gplane.at(gplan[0]) - plane.at(gplan[0]) <= SURFACE_EPS
        {
            continue;
        }
        for t in &pa.whole[gi] {
            all_without(&mut pieces, t);
        }
    }
    Ok((pieces, marks))
}

/// The pieces of face `fi` of part `a` (`pieces`) without what part `b`
/// takes of them (MODEL-018, MODEL-020), and the sides of what it took
/// that lie on its roof or its walls added to `marks`. `kept` holds the
/// pieces of the faces of the parts before `a`. The box of what it took,
/// if it took anything.
#[allow(clippy::too_many_arguments)]
fn cut_by(
    parts: &[Part],
    kept: &[Vec<Vec<Poly>>],
    a: usize,
    fi: usize,
    b: usize,
    pieces: &mut Vec<Poly>,
    marks: &mut Vec<(V2, V2, Tag)>,
) -> Option<[f64; 4]> {
    let (pa, pb) = (&parts[a], &parts[b]);
    let plane = &pa.faces[fi].1;
    let mine = pa.boxes[fi];
    crate::work::tick(1);
    if b == a || apart(&mine, &pb.around, 16.0 * POINT_EPS) {
        return None;
    }
    let mut took: Option<[f64; 4]> = None;
    for (gi, (gplan, gplane)) in pb.faces.iter().enumerate() {
        crate::work::tick(1);
        if gplan.len() < 3 || apart(&mine, &pb.boxes[gi], 16.0 * POINT_EPS) {
            continue;
        }
        let d = gplane.g - plane.g;
        // What of the other face can cut this one: the part
        // over its building's solid, and where two overhangs
        // from eaves at one height cross each other the other
        // overhang. From eaves at two heights each runs on
        // under the other to that building's wall.
        let over = |pb: &Part| -> Vec<Poly> {
            let mut all = pb.solid[gi].clone();
            if (pa.eave[fi] - pb.eave[gi]).abs() <= SURFACE_EPS && crosses(pa, fi, pb, gi) {
                all.extend(
                    pa.strip[fi]
                        .iter()
                        .flat_map(|t| pb.strip[gi].iter().map(move |c| common(t, c)))
                        .filter(|r| !r.is_empty()),
                );
            }
            all
        };
        let cutters: Vec<Poly> = if one_plane(plane, gplane, gplan[0]) {
            // One surface: it is counted with the building
            // whose face lies within the other's, else with
            // the first of the two.
            let mine_within = within(&pa.whole[fi], &pb.whole[gi]);
            let other_within = within(&pb.whole[gi], &pa.whole[fi]);
            if b < a {
                // Only where that building's face is counted:
                // one that is itself one surface with a third
                // is no surface to be one with.
                if mine_within && !other_within {
                    Vec::new()
                } else {
                    kept[b][gi].clone()
                }
            } else if other_within && !mine_within {
                // The later building's face, all of it, lies
                // on this one: it is counted there.
                pb.whole[gi].clone()
            } else {
                Vec::new()
            }
        } else if d.len() <= PARALLEL_EPS {
            if gplane.at(gplan[0]) > plane.at(gplan[0]) {
                over(pb)
            } else {
                Vec::new()
            }
        } else {
            // Where the other plane is the higher one.
            let l = d.len();
            let n = d * (-1.0 / l);
            let c = (gplane.c - plane.c) / l;
            over(pb)
                .iter()
                .map(|s| clip(s, n, c, Tag::Plane(b, gi)))
                .filter(|s| !s.is_empty())
                .collect()
        };
        // A dormer stands on the roof under it: what lies
        // under that roof in turn, under an overhang of its
        // own building (MODEL-017) or, for a building's face, of
        // another building, stays: it is not under the dormer
        // (MODEL-020).
        let cutters = if pb.above.is_some() {
            let mut left = cutters;
            let covering = parts
                .iter()
                .enumerate()
                .filter(|&(h, ph)| {
                    h == a
                        || (pa.above.is_none()
                            && ph.above.is_none()
                            && !apart(&mine, &ph.around, 16.0 * POINT_EPS))
                })
                .flat_map(|(h, ph)| {
                    ph.faces
                        .iter()
                        .enumerate()
                        .map(move |(hi, face)| (h, ph, hi, face))
                });
            for (h, ph, hi, (hplan, hplane)) in covering {
                crate::work::tick(1);
                if (h == a && hi == fi) || hplan.len() < 3 || one_plane(plane, hplane, hplan[0]) {
                    continue;
                }
                let e = hplane.g - plane.g;
                let covers: Vec<Poly> = if e.len() <= PARALLEL_EPS {
                    if hplane.at(hplan[0]) > plane.at(hplan[0]) {
                        ph.whole[hi].clone()
                    } else {
                        Vec::new()
                    }
                } else {
                    let l = e.len();
                    ph.whole[hi]
                        .iter()
                        .map(|t| clip(t, e * (-1.0 / l), (hplane.c - plane.c) / l, Tag::Inner))
                        .filter(|t| !t.is_empty())
                        .collect()
                };
                for cover in &covers {
                    all_without(&mut left, cover);
                }
            }
            left
        } else {
            cutters
        };
        for cutter in &cutters {
            let m = cutter.len();
            for i in 0..m {
                if matches!(cutter[i].1, Tag::Plane(..) | Tag::Wall(..)) {
                    marks.push((cutter[i].0, cutter[(i + 1) % m].0, cutter[i].1));
                }
            }
            if all_without(pieces, cutter) {
                let m = span(cutter);
                took = Some(took.map_or(m, |t| {
                    [
                        t[0].min(m[0]),
                        t[1].min(m[1]),
                        t[2].max(m[2]),
                        t[3].max(m[3]),
                    ]
                }));
            }
        }
    }
    took
}

const UNDER_A_LEAN: &str =
    "a dormer, a chimney, an opening or a second building under a wall that leans outward";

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

/// The stretch `s` to `t` of the line `l` between two planes, in pieces,
/// each with the kind it has where it lies on the side of a chimney or an
/// opening: one of its planes is gone there, so the other ends on the
/// chimney's wall (`WV` level, `WS` on a slope) or, level, in the top edge
/// of an opening (MODEL-019).
fn against_a_block(
    holes: &[Vec<V2>],
    blocks: &[Block<'_>],
    l: &Line,
    s: f64,
    t: f64,
) -> Vec<(f64, f64, Option<LineKind>)> {
    let whole = vec![(s, t, None)];
    if !matches!(l.kind, LineKind::Ridge | LineKind::Hip | LineKind::Valley) {
        return whole;
    }
    let (p0, p1) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
    let d = p1 - p0;
    let (Some(u), len) = (d.unit(), d.len()) else {
        return whole;
    };
    let level = (l.a[2] - l.b[2]).abs() <= SURFACE_EPS;
    // The stretches of the line that lie on a side, with the side's block.
    let mut on: Vec<(f64, f64, usize)> = Vec::new();
    for (k, hole) in holes.iter().enumerate() {
        let n = hole.len();
        crate::work::tick(n);
        for i in 0..n {
            let (q, r) = (hole[i], hole[(i + 1) % n]);
            // On the side: no farther from it than a strip of roof that
            // counts as none beside a line (`seen`).
            if u.cross(q - p0).abs() > BESIDE_EPS || u.cross(r - p0).abs() > BESIDE_EPS {
                continue;
            }
            let (a, b) = (u.dot(q - p0) / len, u.dot(r - p0) / len);
            let (lo, hi) = (a.min(b).max(s), a.max(b).min(t));
            if (hi - lo) * len > POINT_EPS {
                on.push((lo, hi, k));
            }
        }
    }
    if on.is_empty() {
        return whole;
    }
    on.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut from = s;
    for (lo, hi, k) in on {
        // Two sides on one stretch (chimneys that overlap): the first one
        // named it, the next names what lies past it.
        let lo = lo.max(from);
        if (hi - lo) * len <= POINT_EPS {
            continue;
        }
        let kind = match (blocks.get(k).map(|b| b.kind), level) {
            (Some(BlockKind::Chimney), true) => Some(LineKind::WallFront),
            (Some(BlockKind::Chimney), false) => Some(LineKind::WallValley),
            (Some(_), true) if l.kind == LineKind::Ridge => Some(LineKind::ShedTop),
            _ => None,
        };
        if (lo - from) * len > POINT_EPS {
            out.push((from, lo, None));
        }
        out.push((lo, hi, kind));
        from = hi;
    }
    if (t - from) * len > POINT_EPS {
        out.push((from, t, None));
    }
    out
}

/// The stretch `s` to `t` of the line `l` of building `a`, in pieces, each
/// with whether it is a gutter: an eave of the faces `mine` that lies on
/// the roof of another building, no more than `DRAWN_EPS` above it and
/// level along it, where that roof rises away from it (MODEL-018).
fn on_a_roof(
    parts: &[Part],
    a: usize,
    mine: &[usize],
    l: &Line,
    s: f64,
    t: f64,
) -> Vec<(f64, f64, Option<LineKind>)> {
    let whole = vec![(s, t, None)];
    let (Some(pa), Some(&fi)) = (parts.get(a), mine.first()) else {
        return whole;
    };
    let level = (l.a[2] - l.b[2]).abs() <= SURFACE_EPS;
    if l.kind != LineKind::Eave || !level || pa.above.is_some() || fi >= pa.faces.len() {
        return whole;
    }
    let rises = pa.faces[fi].1.g;
    let (p0, p1) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
    let d = p1 - p0;
    let m = boxed(&[p0, p1]);
    crate::work::tick(parts.len());
    let near: Vec<&Part> = parts
        .iter()
        .enumerate()
        .filter(|(b, pb)| *b != a && pb.above.is_none() && !apart(&m, &pb.around, POINT_EPS))
        .map(|(_, pb)| pb)
        .collect();
    if near.is_empty() {
        return whole;
    }
    // Where the line passes a wall or the side of a face of the others.
    let mut cuts = vec![s, t];
    for pb in &near {
        for poly in std::iter::once(&pb.walls).chain(pb.faces.iter().map(|(plan, _)| plan)) {
            let n = poly.len();
            crate::work::tick(n);
            for i in 0..n {
                let (q, e) = (poly[i], poly[(i + 1) % n] - poly[i]);
                let det = d.cross(e);
                if det.abs() > PARALLEL_EPS * (d.len() * e.len()).max(POINT_EPS) {
                    let k = (q - p0).cross(e) / det;
                    if k > s && k < t {
                        cuts.push(k);
                    }
                }
            }
        }
        // And where a plane of theirs passes the height of the line.
        for (_, plane) in &pb.faces {
            let (h0, h1) = (plane.at(p0) - l.a[2], plane.at(p1) - l.a[2]);
            if (h1 - h0).abs() > SURFACE_EPS {
                let k = -h0 / (h1 - h0);
                if k > s && k < t {
                    cuts.push(k);
                }
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    let z = l.a[2];
    let len = l.length();
    let mut out: Vec<(f64, f64, Option<LineKind>)> = Vec::new();
    for w in cuts.windows(2) {
        crate::work::tick(near.iter().map(|pb| pb.faces.len()).sum());
        let (u, v) = (w[0], w[1]);
        if (v - u) * len <= POINT_EPS {
            continue;
        }
        let at = |k: f64| p0 + d * k;
        let mid = at(0.5 * (u + v));
        // The roof of another building under the line, within its walls:
        // its lowest plane just outside the eave, where that roof would
        // go on down. On the line itself two planes of a ridge or a
        // valley under it are equally high.
        let below = match rises.unit() {
            Some(n) => mid - n * BESIDE_EPS,
            None => mid,
        };
        let gutter = near.iter().any(|pb| {
            locate(&pb.walls, mid) == Where::Inside
                && pb
                    .faces
                    .iter()
                    .filter(|(plan, _)| plan.len() >= 3 && locate(plan, below) != Where::Outside)
                    .min_by(|(_, f), (_, g)| f.at(below).total_cmp(&g.at(below)))
                    .is_some_and(|(_, plane)| {
                        plane.g.dot(rises) < 0.0
                            && plane.g.dot(d).abs() < FLAT_GRADE * d.len()
                            && [at(u), mid, at(v)]
                                .iter()
                                .all(|q| (-SURFACE_EPS..=DRAWN_EPS).contains(&(z - plane.at(*q))))
                    })
        });
        // Or the line lies on a wall of another building that stands
        // above it: just outside the eave is inside those walls, and the
        // roof there is higher than the line, measured on the line (so
        // that its pitch does not count). The plane ends at its bottom on that
        // wall.
        let wall = !gutter
            && rises.unit().is_some()
            && near.iter().any(|pb| {
                locate(&pb.walls, mid) == Where::OnSide
                    && locate(&pb.walls, below) == Where::Inside
                    && pb
                        .faces
                        .iter()
                        .filter(|(plan, _)| {
                            plan.len() >= 3 && locate(plan, below) != Where::Outside
                        })
                        .min_by(|(_, f), (_, g)| f.at(below).total_cmp(&g.at(below)))
                        .is_some_and(|(_, plane)| plane.at(mid) - z > DRAWN_EPS)
            });
        let kind = if gutter {
            Some(LineKind::Gutter)
        } else if wall {
            Some(LineKind::WallRear)
        } else {
            None
        };
        match out.last_mut() {
            Some(last) if last.2 == kind => last.1 = v,
            _ => out.push((u, v, kind)),
        }
    }
    if out.is_empty() { whole } else { out }
}

/// The box of an outline: lowest and highest `x` and `y`.
fn boxed(poly: &[V2]) -> [f64; 4] {
    poly.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |m, q| [m[0].min(q.x), m[1].min(q.y), m[2].max(q.x), m[3].max(q.y)],
    )
}

/// Boxes by the squares of a grid they reach, so that what reaches a box
/// is found without asking everything: a box over more than `GRID_MOST`
/// squares (or not finite), or one that would take the grid past
/// `GRID_TOTAL` filings, is in every answer.
struct Grid {
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
    big: Vec<usize>,
    len: usize,
    /// The filings in `cells`, all lists together.
    filed: usize,
}

/// The side of a square of `Grid`, in metres.
const GRID_CELL: f64 = 2.0;
/// The most squares a box is filed under, and a question asks of.
const GRID_MOST: i64 = 4096;
/// The most filings of one grid: its memory, whatever the boxes (200
/// buildings of 120 m, inside every count limit, held 206 MB at once in
/// the grids unbounded, 22 MB so). Past it a box is in every answer, as
/// before the grid.
const GRID_TOTAL: usize = 1 << 16;

impl Grid {
    fn new() -> Self {
        Grid {
            cells: std::collections::HashMap::new(),
            big: Vec::new(),
            len: 0,
            filed: 0,
        }
    }

    /// The squares `m` reaches, or None when they are too many.
    fn squares(m: &[f64; 4]) -> Option<(i64, i64, i64, i64)> {
        if !m.iter().all(|v| v.is_finite() && v.abs() < 1e9) {
            return None;
        }
        let at = |v: f64| (v / GRID_CELL).floor() as i64;
        let (x0, y0, x1, y1) = (at(m[0]), at(m[1]), at(m[2]), at(m[3]));
        if x1 < x0 || y1 < y0 {
            return Some((0, 0, -1, -1));
        }
        ((x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= GRID_MOST).then_some((x0, y0, x1, y1))
    }

    /// Files `i` (the next number) under its box `m`.
    fn push(&mut self, m: &[f64; 4]) {
        let i = self.len;
        self.len += 1;
        let squares = Self::squares(m).and_then(|(x0, y0, x1, y1)| {
            let n = ((x1 - x0 + 1) * (y1 - y0 + 1)).max(0) as usize;
            (self.filed + n <= GRID_TOTAL).then_some((x0, y0, x1, y1, n))
        });
        match squares {
            None => self.big.push(i),
            Some((x0, y0, x1, y1, n)) => {
                crate::work::tick(n);
                self.filed += n;
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        self.cells.entry((x, y)).or_default().push(i);
                    }
                }
            }
        }
    }

    /// In their order, every box that may reach `m`, and some that do not.
    fn near(&self, m: &[f64; 4]) -> Vec<usize> {
        let Some((x0, y0, x1, y1)) = Self::squares(m) else {
            crate::work::tick(self.len);
            return (0..self.len).collect();
        };
        let mut out = self.big.clone();
        for x in x0..=x1 {
            for y in y0..=y1 {
                if let Some(list) = self.cells.get(&(x, y)) {
                    out.extend_from_slice(list);
                }
            }
        }
        crate::work::tick(out.len() + ((x1 - x0 + 1) * (y1 - y0 + 1)).max(0) as usize);
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The joined roof and the outlines that hide lines, filed by place: what
/// `seen` asks of.
struct Filed {
    parts: Grid,
    holes: Grid,
    pieces: Grid,
    /// The sheet of every piece.
    sheet_of: Vec<usize>,
}

impl Filed {
    fn new(parts: &[Part], holes: &[Vec<V2>], surface: &[Surface], sheets: &[Sheet]) -> Self {
        let mut f = Filed {
            parts: Grid::new(),
            holes: Grid::new(),
            pieces: Grid::new(),
            sheet_of: vec![usize::MAX; surface.len()],
        };
        for pa in parts {
            f.parts.push(&pa.around);
        }
        for hole in holes {
            f.holes.push(&boxed(hole));
        }
        for piece in surface {
            f.pieces.push(&piece.span);
        }
        for (k, sheet) in sheets.iter().enumerate() {
            for &i in &sheet.pieces {
                f.sheet_of[i] = k;
            }
        }
        f
    }
}

/// A piece of the joined roof.
struct Surface {
    /// Its plan outline.
    plan: Vec<V2>,
    plane: Plane,
    /// Its building.
    part: usize,
    /// The box of its plan outline.
    span: [f64; 4],
    /// How far from its plane a point lies in it as drawn: `DRAWN_EPS`
    /// measured square to the plane.
    drawn: f64,
}

/// The pieces of the joined roof in one plane.
struct Sheet {
    plane: Plane,
    /// As `Surface::drawn`.
    drawn: f64,
    /// The pieces, by their place in the joined roof.
    pieces: Vec<usize>,
}

/// The pieces of `surface` by their plane, each plane once.
fn sheets(surface: &[Surface]) -> Vec<Sheet> {
    let bits = |q: &Plane| [q.g.x.to_bits(), q.g.y.to_bits(), q.c.to_bits()];
    let mut out: Vec<Sheet> = Vec::new();
    for (i, piece) in surface.iter().enumerate() {
        let key = bits(&piece.plane);
        crate::work::tick(out.len());
        match out.iter_mut().find(|s| bits(&s.plane) == key) {
            Some(sheet) => sheet.pieces.push(i),
            None => out.push(Sheet {
                plane: piece.plane,
                drawn: piece.drawn,
                pieces: vec![i],
            }),
        }
    }
    out
}

/// The stretches of `l` (0 to 1 along it) no building but those in `skip`
/// hides: a point is hidden inside a building's solid, and where the joined
/// roof `surface` goes on in one plane all around it it is no line (what
/// lies on a line of another roof is settled by `lying_on_each_other`). On
/// an overhang of its own building it is also hidden under an
/// overhang of another roof that crosses the overhang of one of its faces
/// `mine` from an eave at the same height.
fn seen(
    parts: &[Part],
    holes: &[Vec<V2>],
    (surface, sheets, filed): (&[Surface], &[Sheet], &Filed),
    l: &Line,
    skip: &[usize],
    me: usize,
    mine: &[usize],
) -> Vec<(f64, f64)> {
    let (p0, p1) = (V2::new(l.a[0], l.a[1]), V2::new(l.b[0], l.b[1]));
    let d = p1 - p0;
    let len3 = l.length();
    if len3 <= POINT_EPS {
        return Vec::new();
    }
    let mut cuts = Vec::with_capacity(64);
    cuts.extend([0.0, 1.0]);
    let dlen = d.len();
    let cross = |cuts: &mut Vec<f64>, poly: &[V2]| {
        let n = poly.len();
        crate::work::tick(n);
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let e = b - a;
            let det = d.cross(e);
            if det.abs() <= PARALLEL_EPS * (dlen * e.dot(e).sqrt()).max(POINT_EPS) {
                // Along the side: its ends are where anything changes.
                if dlen > POINT_EPS {
                    for q in [a, b] {
                        cuts.push((q - p0).dot(d) / d.dot(d));
                    }
                }
                continue;
            }
            cuts.push((a - p0).cross(e) / det);
        }
    };
    // Nothing changes along the line at an outline it does not come
    // near: only what reaches the line's box is asked.
    let reach = DRAWN_EPS + BESIDE_EPS + 8.0 * POINT_EPS;
    let (lo, hi) = (
        V2::new(p0.x.min(p1.x) - reach, p0.y.min(p1.y) - reach),
        V2::new(p0.x.max(p1.x) + reach, p0.y.max(p1.y) + reach),
    );
    let reaches = |m: &[f64; 4]| m[0] <= hi.x && m[1] <= hi.y && m[2] >= lo.x && m[3] >= lo.y;
    let span = [lo.x, lo.y, hi.x, hi.y];
    // Only the buildings, holes and pieces filed near the line's box can
    // reach it: what lies farther off changes nothing along it.
    let my_parts = filed.parts.near(&span);
    let my_holes = filed.holes.near(&span);
    let my_pieces = filed.pieces.near(&span);
    crate::work::tick(sheets.len());
    for &b in &my_parts {
        let Some(pb) = parts.get(b) else { continue };
        if skip.contains(&b) || !reaches(&pb.around) {
            continue;
        }
        cross(&mut cuts, &pb.walls);
        cross(&mut cuts, &pb.eaves);
        for ((plan, plane), m) in pb.faces.iter().zip(&pb.boxes) {
            crate::work::tick(1);
            if !reaches(m) {
                continue;
            }
            cross(&mut cuts, plan);
            // Where the line passes through the plane.
            let (h0, h1) = (l.a[2] - plane.at(p0), l.b[2] - plane.at(p1));
            if (h0 > 0.0) != (h1 > 0.0) && (h0 - h1).abs() > 0.0 {
                cuts.push(h0 / (h0 - h1));
            }
        }
    }
    for hole in my_holes.iter().filter_map(|&k| holes.get(k)) {
        if reaches(&boxed(hole)) {
            cross(&mut cuts, hole);
        }
    }
    // The pieces of the joined roof whose plane the line lies in, as
    // drawn: a step of `DRAWN_EPS` between two faces is not built.
    // Asked once of each plane: what is asked of a plane below depends
    // on nothing else.
    let within: Vec<bool> = sheets
        .iter()
        .map(|sheet| {
            let (plane, by) = (&sheet.plane, sheet.drawn);
            (plane.at(p0) - l.a[2]).abs() <= by && (plane.at(p1) - l.b[2]).abs() <= by
        })
        .collect();
    let planes: Vec<Plane> = sheets
        .iter()
        .zip(&within)
        .filter(|(_, w)| **w)
        .map(|(sheet, _)| sheet.plane)
        .collect();
    // Of those pieces, the ones a point on the line or just beside it can
    // lie in: their box reaches the line's box. By sheet, and in a sheet
    // in their order.
    let mut mine_near: Vec<(usize, usize)> = my_pieces
        .iter()
        .filter_map(|&i| {
            let k = *filed.sheet_of.get(i)?;
            (*within.get(k)? && reaches(&surface.get(i)?.span)).then_some((k, i))
        })
        .collect();
    mine_near.sort_unstable();
    let near: Vec<(&Surface, [f64; 4])> = mine_near
        .iter()
        .map(|&(_, i)| (&surface[i], surface[i].span))
        .collect();
    for (piece, _) in &near {
        cross(&mut cuts, &piece.plan);
    }
    // Where another building's face in the line's plane comes within
    // `DRAWN_EPS` of an edge or leaves it: the line moved sideways by
    // that much crosses the face's outline there.
    if is_edge(l.kind) && dlen > POINT_EPS {
        let n = d.left() * (DRAWN_EPS / dlen);
        for (piece, _) in &near {
            if piece.part == me {
                continue;
            }
            let poly = &piece.plan;
            let m = poly.len();
            crate::work::tick(m);
            for i in 0..m {
                let (a, b) = (poly[i], poly[(i + 1) % m]);
                let e = b - a;
                // Where an edge along the line begins.
                if d.cross(e).abs() <= 0.5 * d.dot(e).abs() {
                    cuts.push((a - p0).dot(d) / d.dot(d));
                    cuts.push((b - p0).dot(d) / d.dot(d));
                }
                let det = d.cross(e);
                if det.abs() > PARALLEL_EPS * (dlen * e.dot(e).sqrt()).max(POINT_EPS) {
                    for from in [p0 + n, p0 - n] {
                        cuts.push((a - from).cross(e) / det);
                    }
                }
            }
        }
    }
    cuts.retain(|t| t.is_finite() && *t >= 0.0 && *t <= 1.0);
    cuts.sort_by(f64::total_cmp);
    let side = d.unit().map(V2::left);
    let mut out: Vec<(f64, f64)> = Vec::new();
    // Whether each piece near the line lies just beside the point, to
    // its left and to its right: asked once at each point, and only of a
    // piece whose box the point beside the line is in or near.
    let asked: Vec<[std::cell::Cell<Option<bool>>; 2]> =
        near.iter().map(|_| Default::default()).collect();
    // Where a point is on each face of a building.
    let mut ats: Vec<Where> = Vec::new();
    for w in cuts.windows(2) {
        let (s, t) = (w[0], w[1]);
        if (t - s) * len3 <= POINT_EPS {
            continue;
        }
        // Each question below asks of the pieces near the line or of
        // the buildings, a few of them of every pair.
        crate::work::tick(my_parts.len() + near.len() * (1 + planes.len()));
        let m = 0.5 * (s + t);
        let (p, z) = (p0 + d * m, l.a[2] + (l.b[2] - l.a[2]) * m);
        // On an overhang of its own building: outside its walls.
        let free = parts
            .get(me)
            .is_some_and(|pa| locate(&pa.walls, p) == Where::Outside);
        for a in &asked {
            a[0].set(None);
            a[1].set(None);
        }
        let beside = |i: usize, k: usize, n: V2| -> bool {
            if let Some(known) = asked[i][k].get() {
                return known;
            }
            let (piece, m) = &near[i];
            let poly = &piece.plan;
            let q = p + n * (if k == 0 { BESIDE_EPS } else { -BESIDE_EPS });
            let r = 8.0 * POINT_EPS;
            let is = !(q.x < m[0] - r || q.y < m[1] - r || q.x > m[2] + r || q.y > m[3] + r)
                && locate(poly, q) != Where::Outside;
            asked[i][k].set(Some(is));
            is
        };
        // The same across a gap as drawn: where the line is an edge of
        // its roof, a face of another building in the same plane up to
        // `DRAWN_EPS` from it in plan is one surface with it (MODEL-018).
        let across = |i: usize, k: usize, n: V2| -> bool {
            if beside(i, k, n) {
                return true;
            }
            let (piece, m) = &near[i];
            let poly = &piece.plan;
            if !is_edge(l.kind) || piece.part == me {
                return false;
            }
            // An edge of the face that runs along the line (turning from
            // it by no more than 1 in 2) and passes the point on that
            // side no more than `DRAWN_EPS` from it, square to the line,
            // with the face beyond it.
            let n = if k == 0 { n } else { -n };
            let count = poly.len();
            crate::work::tick(count);
            (0..count).any(|j| {
                let (a, b) = (poly[j], poly[(j + 1) % count]);
                let e = b - a;
                if d.cross(e).abs() > 0.5 * d.dot(e).abs() {
                    return false;
                }
                // Where the square through the point meets the edge.
                let det = n.cross(e);
                if det.abs() <= PARALLEL_EPS {
                    return false;
                }
                let at = (a - p).cross(e) / det;
                let along = (a - p).cross(n) / det;
                if !(-POINT_EPS..=DRAWN_EPS + POINT_EPS).contains(&at)
                    || !(0.0..=1.0).contains(&along)
                {
                    return false;
                }
                let q = p + n * (at + BESIDE_EPS);
                let r = 8.0 * POINT_EPS;
                !(q.x < m[0] - r || q.y < m[1] - r || q.x > m[2] + r || q.y > m[3] + r)
                    && locate(poly, q) != Where::Outside
            })
        };
        // In the middle of one surface: pieces of one plane lie on both
        // sides of the line and no other plane ends on it.
        let flat = || {
            side.is_some_and(|n| {
                planes.iter().any(|plane| {
                    [0, 1].iter().all(|&k| {
                        near.iter().enumerate().any(|(i, (other, _))| {
                            one_plane(plane, &other.plane, p) && across(i, k, n)
                        })
                    }) && near.iter().enumerate().all(|(i, (other, _))| {
                        one_plane(plane, &other.plane, p) || !(beside(i, 0, n) || beside(i, 1, n))
                    })
                })
            })
        };
        // No line without a roof beside it, and of a dormer only what
        // lies above the roof it stands on.
        let bare = || {
            side.is_some_and(|n| {
                !(0..near.len()).any(|i| {
                    let plane = &near[i].0.plane;
                    (plane.at(p0) - l.a[2]).abs() <= SURFACE_EPS
                        && (plane.at(p1) - l.b[2]).abs() <= SURFACE_EPS
                        && (beside(i, 0, n) || beside(i, 1, n))
                })
            })
        };
        let under = parts
            .get(me)
            .and_then(|pa| pa.above)
            .is_some_and(|host| z < host.at(p) - SURFACE_EPS);
        // The cheaper questions first: each is asked only while the
        // answer is still open.
        let hidden = under
            || my_holes
                .iter()
                .filter_map(|&k| holes.get(k))
                .any(|hole| locate(hole, p) == Where::Inside)
            || my_parts
                .iter()
                .filter_map(|&b| Some((b, parts.get(b)?)))
                .any(|(b, pb)| {
                    // Where the point is on each face of the building: asked
                    // once, and only of a face whose box it is in or near. A
                    // building whose box the point is clear of hides nothing.
                    let r = 8.0 * POINT_EPS;
                    let m = &pb.around;
                    if skip.contains(&b)
                        || p.x < m[0] - r
                        || p.y < m[1] - r
                        || p.x > m[2] + r
                        || p.y > m[3] + r
                    {
                        return false;
                    }
                    crate::work::tick(2 * pb.faces.len());
                    ats.clear();
                    ats.extend(pb.faces.iter().zip(&pb.boxes).map(|((plan, _), m)| {
                        if plan.len() < 3
                            || p.x < m[0] - r
                            || p.y < m[1] - r
                            || p.x > m[2] + r
                            || p.y > m[3] + r
                        {
                            Where::Outside
                        } else {
                            locate(plan, p)
                        }
                    }));
                    let at_walls = locate(&pb.walls, p);
                    let in_walls = at_walls == Where::Inside;
                    let on_walls = at_walls == Where::OnSide;
                    // Inside the solid: within the walls and below every roof of
                    // the building over the point. On the line between two of its
                    // faces that is below both, so a line on the step from one to
                    // the other lies on the solid, not in it.
                    let top = pb
                        .faces
                        .iter()
                        .zip(&ats)
                        .filter(|((plan, _), at)| plan.len() >= 3 && **at != Where::Outside)
                        .map(|((_, plane), _)| plane.at(p))
                        .fold(f64::INFINITY, f64::min);
                    // A dormer is a solid only where its roof lies above the
                    // roof it stands on.
                    let stands = pb.above.is_none_or(|host| top > host.at(p) + SURFACE_EPS);
                    // What lies under the roof a dormer stands on stays, as
                    // the faces do: under a face of its own building or of
                    // another one.
                    let covered = pb.above.is_some()
                        && parts.iter().enumerate().any(|(h, ph)| {
                            let m = &ph.around;
                            (h == me
                                || (ph.above.is_none()
                                    && parts.get(me).is_some_and(|pm| pm.above.is_none())))
                                && p.x >= m[0] - r
                                && p.y >= m[1] - r
                                && p.x <= m[2] + r
                                && p.y <= m[3] + r
                                && ph.faces.iter().any(|(plan, plane)| {
                                    let at = plane.at(p);
                                    plan.len() >= 3
                                        && at > z + SURFACE_EPS
                                        && at < top + SURFACE_EPS
                                        && locate(plan, p) != Where::Outside
                                })
                        });
                    if in_walls && stands && !covered && top.is_finite() && z < top - SURFACE_EPS {
                        return true;
                    }
                    pb.faces.iter().enumerate().any(|(gi, (plan, plane))| {
                        if plan.len() < 3 {
                            return false;
                        }
                        let at = ats[gi];
                        if at == Where::Outside {
                            return false;
                        }
                        let h = plane.at(p);
                        // Under another overhang that crosses the overhang of one
                        // of its own faces from an eave at the same height.
                        if free
                            && !in_walls
                            && !on_walls
                            && at == Where::Inside
                            && z < h - SURFACE_EPS
                            && mine.iter().any(|&fi| {
                                (parts[me].eave[fi] - pb.eave[gi]).abs() <= SURFACE_EPS
                                    && crosses(&parts[me], fi, pb, gi)
                            })
                        {
                            return true;
                        }
                        false
                    })
                })
            || flat()
            || bare();
        if hidden {
            continue;
        }
        match out.last_mut() {
            Some(last) if (last.1 - s).abs() * len3 <= POINT_EPS => last.1 = t,
            _ => out.push((s, t)),
        }
    }
    out
}

/// The overlap of two lines that lie on one line in space, along `a`
/// (0 to 1).
fn overlap(a: &Line, b: &Line) -> Option<(f64, f64)> {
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
    if ds > SURFACE_EPS || dt > SURFACE_EPS {
        return None;
    }
    let (lo, hi) = (s.min(t).max(0.0), s.max(t).min(1.0));
    ((hi - lo) * l2.sqrt() > POINT_EPS).then_some((lo, hi))
}

/// `l` without the stretches `cut` (0 to 1 along it).
fn less(l: &Line, mut cut: Vec<(f64, f64)>) -> Vec<Line> {
    cut.sort_by(|a, b| a.0.total_cmp(&b.0));
    let len = l.length();
    let mut out = Vec::new();
    let mut at = 0.0;
    for (lo, hi) in cut.into_iter().chain([(1.0, 1.0)]) {
        if (lo - at) * len > POINT_EPS {
            out.push(stretch(l, at, lo));
        }
        at = at.max(hi);
    }
    out
}

/// A boundary line of a roof: where its surface ends.
fn is_edge(kind: LineKind) -> bool {
    matches!(
        kind,
        LineKind::Eave
            | LineKind::VergeLeft
            | LineKind::VergeRight
            | LineKind::VergeOblique
            | LineKind::ShedTop
    )
}

/// Lines of two buildings that lie on each other are one line: two
/// eaves that face each other are a gutter, an edge of one roof on a line
/// within the other is that line, and anything else is the line of the
/// first building.
fn lying_on_each_other(buildings: &[Building<'_>], lines: Vec<JoinedLine>) -> Vec<JoinedLine> {
    let dir = |l: &JoinedLine| {
        l.line.walls[0]
            .and_then(|w| buildings[l.part].walls.get(w))
            .and_then(|w| (w.b - w.a).unit())
    };
    let n = lines.len();
    let mut cut: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    let mut gutters = Vec::new();
    for i in 0..n {
        crate::work::tick(n);
        for j in 0..n {
            let (a, b) = (&lines[i], &lines[j]);
            if a.part >= b.part {
                continue;
            }
            let Some((lo, hi)) = overlap(&a.line, &b.line) else {
                continue;
            };
            let Some((blo, bhi)) = overlap(&b.line, &a.line) else {
                continue;
            };
            let facing = a.line.kind == LineKind::Eave
                && b.line.kind == LineKind::Eave
                && matches!((dir(a), dir(b)), (Some(u), Some(v)) if u.dot(v) < 0.0);
            if facing {
                cut[i].push((lo, hi));
                cut[j].push((blo, bhi));
                gutters.push(JoinedLine {
                    part: a.part,
                    line: Line {
                        kind: LineKind::Gutter,
                        ..stretch(&a.line, lo, hi)
                    },
                });
            } else if a.line.kind == b.line.kind || is_edge(a.line.kind) == is_edge(b.line.kind) {
                // One line both have; of two kinds the one named first.
                if a.line.kind <= b.line.kind {
                    cut[j].push((blo, bhi));
                } else {
                    cut[i].push((lo, hi));
                }
            } else if is_edge(a.line.kind) {
                cut[i].push((lo, hi));
            } else {
                cut[j].push((blo, bhi));
            }
        }
    }
    let mut out = Vec::with_capacity(n);
    for (l, c) in lines.into_iter().zip(cut) {
        for line in less(&l.line, c) {
            out.push(JoinedLine { part: l.part, line });
        }
    }
    out.extend(once(gutters));
    out
}

/// Lines of two buildings (`of`: the building of each line and, for a
/// line where a face of it ends on another building, that face) that are
/// no edges of a roof and run side by side no more than `DRAWN_EPS` apart
/// in space are one line where they run beside each other: the strip
/// between them is narrower than drawn and is not built (MODEL-018). Of
/// the two the line of the kind named first in MODEL-010 stays, and of two
/// of one kind the earlier building's. Returns the lines and, for every
/// line that went with a face of its own, that face's building, the face
/// and the strip in plan, convex and counter-clockwise.
fn side_by_side(
    lines: Vec<JoinedLine>,
    of: &[(usize, Option<usize>)],
) -> (Vec<JoinedLine>, Vec<(usize, usize, Poly)>) {
    let n = lines.len();
    let mut cut: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    let mut strips = Vec::new();
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let at = |l: &Line, t: f64| {
        let d = sub(l.b, l.a);
        [l.a[0] + d[0] * t, l.a[1] + d[1] * t, l.a[2] + d[2] * t]
    };
    // How far `p` lies from the line through `l`, and where along it.
    let from = |l: &Line, p: [f64; 3]| {
        let d = sub(l.b, l.a);
        let l2 = dot(d, d);
        let t = dot(sub(p, l.a), d) / l2;
        let w = sub(p, at(l, t));
        (t, dot(w, w).sqrt())
    };
    // Two lines side by side come within `DRAWN_EPS` of each other along
    // a stretch of both, so their boxes in x overlap by that much: only
    // such pairs are looked at, in the order of the lines, one line's at
    // a time.
    let span = |l: &Line| (l.a[0].min(l.b[0]), l.a[0].max(l.b[0]));
    let spans: Vec<(f64, f64)> = lines.iter().map(|l| span(&l.line)).collect();
    let mut reach = XReach::new(&spans, 2.0 * DRAWN_EPS);
    for i in 0..n {
        for &j in reach.of(i) {
            let (li, lj) = (&lines[i].line, &lines[j].line);
            let (Some(&(bi, fi)), Some(&(bj, fj))) = (of.get(i), of.get(j)) else {
                continue;
            };
            if bi == bj
                || is_edge(li.kind)
                || is_edge(lj.kind)
                || li.length() <= POINT_EPS
                || lj.length() <= POINT_EPS
            {
                continue;
            }
            // Where `lj` runs beside `li`, along `li`.
            let ((sa, da), (sb, db)) = (from(li, lj.a), from(li, lj.b));
            if (sb - sa).abs() * li.length() <= POINT_EPS {
                continue;
            }
            // Side by side over more than `DRAWN_EPS`: a line that short
            // runs beside anything near it.
            let (lo, hi) = (sa.min(sb).max(0.0), sa.max(sb).min(1.0));
            if (hi - lo) * li.length() <= DRAWN_EPS {
                continue;
            }
            // The same stretch along `lj`, and its ends' distance from `li`.
            let along_j = |s: f64| (s - sa) / (sb - sa);
            let (tlo, thi) = (along_j(lo), along_j(hi));
            let far = |t: f64| from(li, at(lj, t)).1;
            let (near_lo, near_hi) = (far(tlo), far(thi));
            // Lines that lie on each other are one line already
            // (`lying_on_each_other`, `once`), and two that meet at an end
            // of the stretch run apart from there: neither is side by side.
            if da.max(db) > DRAWN_EPS + li.length().max(lj.length())
                || near_lo > DRAWN_EPS
                || near_hi > DRAWN_EPS
                || near_lo.min(near_hi) <= SURFACE_EPS
            {
                continue;
            }
            // Nor are two that cross within the stretch: they meet there
            // and run apart both ways. How far `lj` lies from `li` changes
            // linearly along the stretch as a vector; its nearest point.
            let off = |t: f64| {
                let p = at(lj, t);
                sub(p, at(li, from(li, p).0))
            };
            let (w0, w1) = (off(tlo), off(thi));
            let dw = sub(w1, w0);
            let dd = dot(dw, dw);
            if dd > 0.0 {
                let u = (-dot(w0, dw) / dd).clamp(0.0, 1.0);
                let w = [w0[0] + dw[0] * u, w0[1] + dw[1] * u, w0[2] + dw[2] * u];
                if dot(w, w).sqrt() <= SURFACE_EPS {
                    continue;
                }
            }
            // Nor are two lines that meet beyond the stretch and run apart
            // from there, where each comes in pieces: the point where they
            // meet, carried on from the stretch, lies on a piece of each
            // (of its building and kind, in its line).
            if (near_hi - near_lo).abs() > SURFACE_EPS {
                let s0 = lo - near_lo * (hi - lo) / (near_hi - near_lo);
                let (mi, mj) = (at(li, s0), at(lj, along_j(s0)));
                let d = sub(mi, mj);
                let on_chain = |k0: usize, m: [f64; 3]| {
                    let l0 = &lines[k0];
                    crate::work::tick(n);
                    lines.iter().any(|l| {
                        l.part == l0.part
                            && l.line.kind == l0.line.kind
                            && l.line.length() > POINT_EPS
                            && {
                                let (t, off) = from(&l.line, m);
                                let (_, a_off) = from(&l0.line, l.line.a);
                                let (_, b_off) = from(&l0.line, l.line.b);
                                off <= SURFACE_EPS
                                    && a_off <= SURFACE_EPS
                                    && b_off <= SURFACE_EPS
                                    && t * l.line.length() >= -SURFACE_EPS
                                    && (t - 1.0) * l.line.length() <= SURFACE_EPS
                            }
                    })
                };
                if dot(d, d).sqrt() <= SURFACE_EPS && on_chain(i, mi) && on_chain(j, mj) {
                    continue;
                }
            }
            // The line that goes, its stretch (to its end where less than
            // `DRAWN_EPS` of it is left there), the stretch of the line
            // that stays, and the face of the one that goes.
            let j_stretch = (tlo.min(thi), tlo.max(thi));
            let (gone, kept, mut g, k, face, building) = if (lj.kind, bj) > (li.kind, bi) {
                (lj, li, j_stretch, (lo, hi), fj, bj)
            } else {
                (li, lj, (lo, hi), j_stretch, fi, bi)
            };
            let len = gone.length();
            if g.0 * len <= DRAWN_EPS {
                g.0 = 0.0;
            }
            if (1.0 - g.1) * len <= DRAWN_EPS {
                g.1 = 1.0;
            }
            cut[if std::ptr::eq(gone, li) { i } else { j }].push(g);
            if let Some(face) = face {
                let plan = |p: [f64; 3]| V2::new(p[0], p[1]);
                let corners = [
                    plan(at(kept, k.0)),
                    plan(at(kept, k.1)),
                    plan(at(gone, g.0)),
                    plan(at(gone, g.1)),
                ];
                let strip: Poly = hull(&corners)
                    .into_iter()
                    .map(|q| (q, Tag::Inner))
                    .collect();
                if area(&strip) > POINT_EPS * POINT_EPS {
                    strips.push((building, face, strip));
                }
            }
        }
    }
    let mut out = Vec::with_capacity(n);
    for (l, c) in lines.into_iter().zip(cut) {
        for line in less(&l.line, c) {
            out.push(JoinedLine { part: l.part, line });
        }
    }
    (out, strips)
}

/// The lines whose runs in x come within `by` of a line's, line by line:
/// for line `i` the lines `j > i` in order that a sweep in x would pair
/// with it (sorted by where their runs start, each paired with those
/// after it up to the first that starts more than `by` past its end),
/// without holding every pair at once (CODE-001). A run with a NaN start
/// pairs as that sweep paired it: a negative NaN (first in the sweep)
/// with every line; a positive NaN (last) with every NaN and with the
/// lines whose sweep reaches the end.
struct XReach<'s> {
    spans: &'s [(f64, f64)],
    by: f64,
    /// The lines without a NaN start, by start (stable), and each line's
    /// place there (`usize::MAX`: a NaN start).
    order: Vec<usize>,
    place: Vec<usize>,
    /// Largest `end + by` over each node's places, a tree over `order`.
    tree: Vec<f64>,
    /// The lines with a negative and a positive NaN start.
    low_nan: Vec<usize>,
    high_nan: Vec<usize>,
    out: Vec<usize>,
    stack: Vec<(usize, usize, usize)>,
}

impl<'s> XReach<'s> {
    fn new(spans: &'s [(f64, f64)], by: f64) -> Self {
        let n = spans.len();
        let mut order: Vec<usize> = (0..n).filter(|&i| !spans[i].0.is_nan()).collect();
        order.sort_by(|&a, &b| spans[a].0.total_cmp(&spans[b].0));
        let mut place = vec![usize::MAX; n];
        for (k, &i) in order.iter().enumerate() {
            place[i] = k;
        }
        let m = order.len();
        let mut tree = vec![f64::NEG_INFINITY; 4 * m.max(1)];
        fn build(
            tree: &mut [f64],
            node: usize,
            lo: usize,
            hi: usize,
            value: &dyn Fn(usize) -> f64,
        ) {
            if hi - lo == 1 {
                tree[node] = value(lo);
                return;
            }
            let mid = (lo + hi) / 2;
            build(tree, 2 * node, lo, mid, value);
            build(tree, 2 * node + 1, mid, hi, value);
            tree[node] = tree[2 * node].max(tree[2 * node + 1]);
        }
        if m > 0 {
            crate::work::tick(m);
            build(&mut tree, 1, 0, m, &|k| spans[order[k]].1 + by);
        }
        let nan = |negative: bool| -> Vec<usize> {
            (0..n)
                .filter(|&i| spans[i].0.is_nan() && spans[i].0.is_sign_negative() == negative)
                .collect()
        };
        XReach {
            spans,
            by,
            low_nan: nan(true),
            high_nan: nan(false),
            order,
            place,
            tree,
            out: Vec::new(),
            stack: Vec::new(),
        }
    }

    /// The lines `j > i` paired with line `i`, in order.
    fn of(&mut self, i: usize) -> &[usize] {
        crate::work::tick(1);
        self.out.clear();
        let (lo, hi) = self.spans[i];
        // Where the sweep from line `j` reaches the lines with a positive
        // NaN start: no line after it starts beyond its reach.
        let last = self.order.last().map(|&k| self.spans[k].0);
        let reaches_end = |j: usize| last.is_none_or(|l| l <= self.spans[j].1 + self.by);
        if lo.is_nan() {
            if lo.is_sign_negative() {
                crate::work::tick(self.spans.len().saturating_sub(i + 1));
                self.out.extend(i + 1..self.spans.len());
            } else {
                for j in i + 1..self.spans.len() {
                    crate::work::tick(1);
                    let s = self.spans[j].0;
                    if s.is_nan() || reaches_end(j) {
                        self.out.push(j);
                    }
                }
            }
            return &self.out;
        }
        let at = self.place[i];
        // After it in the sweep: up to the first that starts beyond it.
        let reach = hi + self.by;
        for &j in &self.order[at + 1..] {
            crate::work::tick(1);
            if self.spans[j].0 > reach {
                break;
            }
            if j > i {
                self.out.push(j);
            }
        }
        // Before it in the sweep: those whose reach it lies in.
        self.stack.clear();
        if at > 0 {
            self.stack.push((1, 0, self.order.len()));
        }
        // (Each step down is counted with the line it finds: a search
        // takes the logarithm of the lines' number of steps per line.)
        while let Some((node, a, b)) = self.stack.pop() {
            if a >= at || self.tree[node] < lo {
                continue;
            }
            if b - a == 1 {
                crate::work::tick(1);
                let j = self.order[a];
                if j > i {
                    self.out.push(j);
                }
                continue;
            }
            let mid = (a + b) / 2;
            self.stack.push((2 * node + 1, mid, b));
            self.stack.push((2 * node, a, mid));
        }
        crate::work::tick(self.low_nan.len());
        self.out.extend(self.low_nan.iter().filter(|&&j| j > i));
        if reaches_end(i) {
            crate::work::tick(self.high_nan.len());
            self.out.extend(self.high_nan.iter().filter(|&&j| j > i));
        }
        self.out.sort_unstable();
        &self.out
    }
}

/// The convex hull of a few points, counter-clockwise.
fn hull(points: &[V2]) -> Vec<V2> {
    let mut p: Vec<V2> = points.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut out: Vec<V2> = Vec::with_capacity(2 * p.len());
    for pass in 0..2 {
        let start = out.len();
        for &q in &p {
            while out.len() >= start + 2 {
                let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
                if (b - a).cross(q - b) <= 0.0 {
                    out.pop();
                } else {
                    break;
                }
            }
            out.push(q);
        }
        out.pop();
        if pass == 0 {
            p.reverse();
        }
    }
    out
}

/// Lines found from both sides are counted once.
fn once(lines: Vec<JoinedLine>) -> Vec<JoinedLine> {
    let mut out: Vec<JoinedLine> = Vec::new();
    // A line overlaps another only within `SURFACE_EPS` of it: only those
    // filed near its box are asked.
    let mut filed = Grid::new();
    let around = |l: &Line| {
        let r = SURFACE_EPS + POINT_EPS;
        [
            l.a[0].min(l.b[0]) - r,
            l.a[1].min(l.b[1]) - r,
            l.a[0].max(l.b[0]) + r,
            l.a[1].max(l.b[1]) + r,
        ]
    };
    for l in lines {
        let mut rest = vec![l.line.clone()];
        for o in filed
            .near(&around(&l.line))
            .into_iter()
            .filter_map(|k| out.get(k))
        {
            // A line that lies on none of what is left keeps it as it is.
            if o.line.kind != l.line.kind || rest.iter().all(|r| overlap(r, &o.line).is_none()) {
                continue;
            }
            rest = rest
                .into_iter()
                .flat_map(|r| match overlap(&r, &o.line) {
                    Some(c) => less(&r, vec![c]),
                    None => vec![r],
                })
                .collect();
        }
        for line in rest {
            filed.push(&around(&line));
            out.push(JoinedLine { part: l.part, line });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(part: usize, kind: LineKind, a: [f64; 3], b: [f64; 3]) -> JoinedLine {
        JoinedLine {
            part,
            line: Line {
                kind,
                a,
                b,
                walls: [None, None],
            },
        }
    }

    /// MODEL-018: a hip of one building from (0, 0, 3) to (1, 0, 3.5) and
    /// a valley of another. Drawn 1.7 mm beside it all along, the valley
    /// runs side by side with it over 1 m and is one line with it: the
    /// hip, named first in MODEL-010, stays alone. Starting at the hip's
    /// own start and ending 4 mm beside its end, the valley meets the hip
    /// there and runs apart from it: no pair, both lines stay.
    #[test]
    fn lines_that_meet_at_an_end_are_not_side_by_side() {
        let hip = line(0, LineKind::Hip, [0.0, 0.0, 3.0], [1.0, 0.0, 3.5]);
        let of = [(0, None), (1, None)];
        let beside = line(1, LineKind::Valley, [0.0, 0.0017, 3.0], [1.0, 0.0017, 3.5]);
        let (kept, strips) = side_by_side(vec![hip.clone(), beside], &of);
        let kinds: Vec<LineKind> = kept
            .iter()
            .filter(|l| l.line.length() > POINT_EPS)
            .map(|l| l.line.kind)
            .collect();
        assert_eq!(kinds, vec![LineKind::Hip]);
        assert!(strips.is_empty());
        let meeting = line(1, LineKind::Valley, [0.0, 0.0, 3.0], [1.0, 0.004, 3.5]);
        let (kept, _) = side_by_side(vec![hip, meeting.clone()], &of);
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_eq!(kept[1], meeting);
    }

    /// MODEL-018: lines that meet and run apart are not side by side, also
    /// where each comes in pieces (the join parts a line where the pieces
    /// of a face under it end). A hip of one building from (0, 0, 3) to
    /// (1, 0, 3.5) in two pieces parted at x = 0.15, and a valley of another
    /// from the same start to (1, 0.024, 3.5), 1.4 degrees off it, in two
    /// pieces parted at x = 0.05. Between x = 0.05 and 0.15 the valley's
    /// second piece and the hip's first lie 1.2 to 3.6 mm apart, but the
    /// two lines meet at (0, 0, 3) and run apart from there: every piece
    /// stays whole and no strip is cut. Before, the hip's first piece lost
    /// that stretch to the valley (the turned chimney side beside a dormer
    /// valley of capture R2_0610).
    #[test]
    fn lines_that_meet_and_run_apart_in_pieces_are_not_side_by_side() {
        let at = |a: [f64; 3], b: [f64; 3], t: f64| {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };
        let (h0, h1) = ([0.0, 0.0, 3.0], [1.0, 0.0, 3.5]);
        let (v0, v1) = ([0.0, 0.0, 3.0], [1.0, 0.024, 3.5]);
        let lines = vec![
            line(0, LineKind::Hip, h0, at(h0, h1, 0.15)),
            line(0, LineKind::Hip, at(h0, h1, 0.15), h1),
            line(1, LineKind::Valley, v0, at(v0, v1, 0.05)),
            line(1, LineKind::Valley, at(v0, v1, 0.05), v1),
        ];
        let of = [(0, None), (0, None), (1, None), (1, None)];
        let (kept, strips) = side_by_side(lines.clone(), &of);
        assert_eq!(kept, lines);
        assert!(strips.is_empty(), "{strips:?}");
    }

    /// MODEL-018: lines that cross within the stretch where they run
    /// beside each other meet there and run apart both ways: they are not
    /// side by side. A hip of one building along y = 0 from x = −10 to 10
    /// (z = 3 + 0.1 x) and a valley of another along y = 0.00035 x, 0.02°
    /// off it, at the same heights: they cross at (0, 0, 3), and are
    /// 0.35 mm · |x| apart, at most 3.5 mm, under `DRAWN_EPS` all along.
    /// Whole, and in pieces (the hip parted at x = −5, the valley at
    /// x = −4), every line stays as it is and no strip is cut. Before, the
    /// valley lost the 20 m whole, and the 14 m of its second piece.
    #[test]
    fn lines_that_cross_where_they_run_beside_each_other_are_not_side_by_side() {
        let p = |x: f64, y: f64| [x, y * x, 3.0 + 0.1 * x];
        let (hip, valley) = (0.0, 0.00035);
        let whole = vec![
            line(0, LineKind::Hip, p(-10.0, hip), p(10.0, hip)),
            line(1, LineKind::Valley, p(-10.0, valley), p(10.0, valley)),
        ];
        let (kept, strips) = side_by_side(whole.clone(), &[(0, None), (1, None)]);
        assert_eq!(kept, whole);
        assert!(strips.is_empty(), "{strips:?}");
        let pieces = vec![
            line(0, LineKind::Hip, p(-10.0, hip), p(-5.0, hip)),
            line(0, LineKind::Hip, p(-5.0, hip), p(10.0, hip)),
            line(1, LineKind::Valley, p(-10.0, valley), p(-4.0, valley)),
            line(1, LineKind::Valley, p(-4.0, valley), p(10.0, valley)),
        ];
        let of = [(0, Some(0)), (0, Some(0)), (1, Some(0)), (1, Some(0))];
        let (kept, strips) = side_by_side(pieces.clone(), &of);
        // The same lines, made again from their ends (to the last bit).
        let same = |a: &JoinedLine, b: &JoinedLine| {
            a.part == b.part
                && a.line.kind == b.line.kind
                && (0..3).all(|k| {
                    (a.line.a[k] - b.line.a[k]).abs() <= 1e-15
                        && (a.line.b[k] - b.line.b[k]).abs() <= 1e-15
                })
        };
        assert_eq!(kept.len(), pieces.len(), "{kept:?}");
        assert!(
            kept.iter().zip(&pieces).all(|(a, b)| same(a, b)),
            "{kept:?}"
        );
        assert!(strips.is_empty(), "{strips:?}");
    }

    /// INP-004: hips of a hundred buildings, each from x = 0 to x = 1 and
    /// 1 m apart in y, are all within reach in x of each other: the
    /// 100 · 99 / 2 = 4950 pairs are compared and counted.
    #[test]
    fn lines_side_by_side_count_the_pairs_they_compare() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static STEPS: AtomicU64 = AtomicU64::new(0);
        fn charge(n: u64) {
            STEPS.fetch_add(n, Ordering::Relaxed);
        }
        let n = 100;
        let lines: Vec<JoinedLine> = (0..n)
            .map(|i| {
                let y = i as f64;
                line(i, LineKind::Hip, [0.0, y, 3.0], [1.0, y, 3.5])
            })
            .collect();
        let of: Vec<(usize, Option<usize>)> = (0..n).map(|i| (i, None)).collect();
        let (kept, _) = crate::work::metered(charge, || side_by_side(lines, &of));
        assert_eq!(kept.len(), n);
        let steps = STEPS.load(Ordering::Relaxed);
        assert!(steps >= (n * (n - 1) / 2) as u64, "{steps}");
    }

    /// INP-004: every pair the reach in x gives is counted, also those of
    /// a run whose start is NaN of either sign. 150 runs, a third from 0
    /// to 1, a third with a negative NaN start (paired with every later
    /// line) and a third with a positive one: the pairs given are at
    /// least as many as the steps counted.
    #[test]
    fn lines_paired_through_a_nan_start_are_counted() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static STEPS: AtomicU64 = AtomicU64::new(0);
        fn charge(n: u64) {
            STEPS.fetch_add(n, Ordering::Relaxed);
        }
        let spans: Vec<(f64, f64)> = (0..150)
            .map(|i| match i % 3 {
                0 => (-f64::NAN, -f64::NAN),
                1 => (f64::NAN, f64::NAN),
                _ => (0.0, 1.0),
            })
            .collect();
        let pairs = crate::work::metered(charge, || {
            let mut reach = XReach::new(&spans, 2.0 * DRAWN_EPS);
            (0..spans.len())
                .map(|i| reach.of(i).len() as u64)
                .sum::<u64>()
        });
        let steps = STEPS.load(Ordering::Relaxed);
        assert!(
            pairs > 0 && steps >= pairs,
            "{steps} steps for {pairs} pairs"
        );
    }

    /// INP-004: a thousand hips 1 m long, each 2 m on in x from the one
    /// before, are out of each other's reach: each is compared with none,
    /// and the count stays within a few steps per line, not 1000 · 999 / 2.
    #[test]
    fn lines_out_of_reach_in_x_are_not_compared() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static STEPS: AtomicU64 = AtomicU64::new(0);
        fn charge(n: u64) {
            STEPS.fetch_add(n, Ordering::Relaxed);
        }
        let n = 1000;
        // Given from the last in x to the first, so the sweep's order is
        // not the lines' order.
        let lines: Vec<JoinedLine> = (0..n)
            .map(|i| {
                let x = 2.0 * (n - 1 - i) as f64;
                line(i, LineKind::Hip, [x, 0.0, 3.0], [x + 1.0, 0.0, 3.5])
            })
            .collect();
        let of: Vec<(usize, Option<usize>)> = (0..n).map(|i| (i, None)).collect();
        let (kept, _) = crate::work::metered(charge, || side_by_side(lines.clone(), &of));
        assert_eq!(kept, lines);
        let steps = STEPS.load(Ordering::Relaxed);
        assert!(steps <= 4 * n as u64, "{steps}");
    }

    /// CODE-001: the pairs of lines looked at, line by line, are those the
    /// sweep in x held all at once, in the same order: for runs in x that
    /// start and end anywhere, at one place, at infinity or at NaN of
    /// either sign.
    #[test]
    fn lines_are_paired_as_the_sweep_paired_them() {
        // The sweep as it was: every pair at once.
        fn swept(spans: &[(f64, f64)], by: f64) -> Vec<(usize, usize)> {
            let n = spans.len();
            let mut by_x: Vec<usize> = (0..n).collect();
            by_x.sort_by(|&a, &b| spans[a].0.total_cmp(&spans[b].0));
            let mut pairs = Vec::new();
            for (k, &a) in by_x.iter().enumerate() {
                let reach = spans[a].1 + by;
                for &b in &by_x[k + 1..] {
                    if spans[b].0 > reach {
                        break;
                    }
                    pairs.push((a.min(b), a.max(b)));
                }
            }
            pairs.sort_unstable();
            pairs
        }
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let special = [
            f64::NAN,
            -f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            1.0,
        ];
        for round in 0..400 {
            let n = 1 + (next() % 40) as usize;
            let spans: Vec<(f64, f64)> = (0..n)
                .map(|_| {
                    let pick = |r: u64| {
                        if r.is_multiple_of(7) {
                            special[(r / 7 % special.len() as u64) as usize]
                        } else {
                            (r % 1000) as f64 / 100.0
                        }
                    };
                    let (a, b) = (pick(next()), pick(next()));
                    // As a line's ends give them: `min` and `max` of two.
                    (a.min(b), a.max(b))
                })
                .collect();
            let by = [0.0, 0.01, 0.5][round % 3];
            let want = swept(&spans, by);
            let mut reach = XReach::new(&spans, by);
            let mut got = Vec::new();
            for i in 0..n {
                got.extend(reach.of(i).iter().map(|&j| (i, j)));
            }
            assert_eq!(got, want, "round {round}: {spans:?}");
        }
    }
}
