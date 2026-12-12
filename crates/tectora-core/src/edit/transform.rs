//! Moving, rotating, mirroring and copying a roof part with everything that
//! sits on it (DACAD: Bearbeiten › Verschieben, Drehen, Spiegeln, Elemente
//! kopieren, Kopieren-Drehen, Kopieren-Spiegeln), shifting a wall in
//! parallel and regular polygons. Port of the editor's `transform.ts`.
//! Plain plan geometry: the roof is recalculated afterwards.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use super::round_to;
use crate::geom::Point2;
use crate::model::{
    Chimney, Dormer, EdgeDef, ManualFace, ManualLine, Project, RoofPart, RoofWindow,
};
use crate::result::RoofGeometry;

/// A plan map: move, rotate (degrees, counter-clockwise, about a centre) or
/// mirror (at the line through a centre with a direction in degrees).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanMap {
    Move { dx: f64, dy: f64 },
    Rotate { centre: Point2, deg: f64 },
    Mirror { centre: Point2, deg: f64 },
}

/// A plan point rounded to the millimetre; `+ 0.0` turns a mirrored
/// `-0.0` into `0.0`, so no answer or file shows "-0".
fn pt(p: Point2) -> Point2 {
    Point2::new(round_to(p.x, 3) + 0.0, round_to(p.y, 3) + 0.0)
}

fn norm_angle(a: f64) -> f64 {
    a.rem_euclid(TAU) + 0.0
}

impl PlanMap {
    pub fn apply(&self, p: Point2) -> Point2 {
        match *self {
            PlanMap::Move { dx, dy } => pt(Point2::new(p.x + dx, p.y + dy)),
            PlanMap::Rotate { centre: c, deg } => {
                let (sin, cos) = deg.to_radians().sin_cos();
                pt(Point2::new(
                    c.x + (p.x - c.x) * cos - (p.y - c.y) * sin,
                    c.y + (p.x - c.x) * sin + (p.y - c.y) * cos,
                ))
            }
            PlanMap::Mirror { centre: c, deg } => {
                let (sin2, cos2) = (2.0 * deg.to_radians()).sin_cos();
                let (x, y) = (p.x - c.x, p.y - c.y);
                pt(Point2::new(
                    c.x + x * cos2 + y * sin2,
                    c.y + x * sin2 - y * cos2,
                ))
            }
        }
    }

    /// Maps a direction angle (radians).
    pub fn angle(&self, a: f64) -> f64 {
        match *self {
            PlanMap::Move { .. } => a,
            PlanMap::Rotate { deg, .. } => a + deg.to_radians(),
            PlanMap::Mirror { deg, .. } => 2.0 * deg.to_radians() - a,
        }
    }

    pub fn flips(&self) -> bool {
        matches!(self, PlanMap::Mirror { .. })
    }
}

/// A map applied `times` times in a row (the k-th copy), rounding after each
/// step as the editor does.
#[derive(Debug, Clone, Copy)]
struct Power(PlanMap, u32);

impl Power {
    fn apply(&self, mut p: Point2) -> Point2 {
        for _ in 0..self.1 {
            p = self.0.apply(p);
        }
        p
    }
    fn angle(&self, mut a: f64) -> f64 {
        for _ in 0..self.1 {
            a = self.0.angle(a);
        }
        a
    }
    fn flips(&self) -> bool {
        self.0.flips() && self.1 % 2 == 1
    }
}

/// Maps a chain of walls: edge i runs from `pts[i]` to `pts[i + 1]`, where
/// `pts` are the edge starts followed by `end`. A map that flips
/// orientation also reverses the chain, so the roof stays on the same side
/// of each wall; a direction marker then turns by 180°.
fn map_chain(edges: &[EdgeDef], end: Point2, m: Power) -> (Vec<EdgeDef>, Point2) {
    let map_edge = |e: &EdgeDef, start: Point2, turn: f64| {
        let mut e = e.clone();
        e.start = m.apply(start);
        e.direction_rad = e.direction_rad.map(|d| norm_angle(m.angle(d) + turn));
        e
    };
    if !m.flips() {
        return (
            edges.iter().map(|e| map_edge(e, e.start, 0.0)).collect(),
            m.apply(end),
        );
    }
    let pts: Vec<Point2> = edges.iter().map(|e| e.start).chain([end]).collect();
    let n = edges.len();
    let out = (0..n)
        .map(|j| {
            let k = n - 1 - j;
            map_edge(&edges[k], pts[k + 1], PI)
        })
        .collect();
    (out, m.apply(pts[0]))
}

fn map_part(part: &RoofPart, m: Power, name: String) -> RoofPart {
    let first = part
        .edges
        .first()
        .map_or(Point2::new(0.0, 0.0), |e| e.start);
    RoofPart {
        // Moving, turning or mirroring keeps the building's height.
        height: part.height,
        name,
        edges: map_chain(&part.edges, first, m).0,
    }
}

/// A dormer's walls as a chain; its host wall moves with it. A map that
/// flips reverses the building's walls, so the host wall's ends swap too:
/// the calculation finds the host by the wall's start and end.
fn map_dormer(d: &Dormer, m: Power) -> Dormer {
    let (edges, end) = map_chain(&d.edges, d.end, m);
    Dormer {
        edges,
        end,
        host_wall: d.host_wall.map(|[a, b]| {
            if m.flips() {
                [m.apply(b), m.apply(a)]
            } else {
                [m.apply(a), m.apply(b)]
            }
        }),
    }
}

fn map_polygon(points: &[Point2], m: Power) -> Vec<Point2> {
    let mut out: Vec<Point2> = points.iter().map(|p| m.apply(*p)).collect();
    if m.flips() {
        out.reverse();
    }
    out
}

fn map_chimney(c: &Chimney, m: Power) -> Chimney {
    Chimney {
        corners: map_polygon(&c.corners, m),
        height: c.height,
    }
}

/// A tower moves with its axis and turns with the map; a mirror maps its
/// turn, and half a turn more for a shape symmetric about its y axis only.
fn map_tower(t: &crate::tower::Tower, m: Power) -> crate::tower::Tower {
    let mut t = t.clone();
    t.center = m.apply(t.center);
    let mut deg = m.angle(t.rotation_deg.to_radians()).to_degrees();
    // A regular polygon with an odd number of sides is symmetric about its
    // own y axis only: its mirror image is turned half round (audit
    // MATH-010).
    if m.flips() && t.shape == crate::tower::TowerShape::Polygon && t.sides % 2 == 1 {
        deg += 180.0;
    }
    t.rotation_deg = round_to(deg.rem_euclid(360.0), 3) + 0.0;
    t
}

/// The direction a window's width runs in where no face holds it: as
/// [`crate::openings::window_outline`] draws it, on a level roof.
pub const LEVEL_ALONG: Point2 = Point2 { x: 1.0, y: 0.0 };

/// The plan direction (unit) each roof window's width runs in, level along
/// the eave of the sloped face it sits on in the roof without objects, as
/// [`crate::openings::window_outline`] draws it; `None` for a window on no
/// sloped face (a flat roof, off every roof), which is drawn level
/// ([`LEVEL_ALONG`]). A mirror needs it: the window's anchor is its lower
/// corner at the start of the eave. Calculates the roof: an entry point
/// runs it inside the work bound ([`crate::work::calculate`]).
pub fn window_alongs(project: &Project) -> Vec<Option<Point2>> {
    if project.windows.is_empty() {
        return Vec::new();
    }
    window_alongs_on(project, &super::position::bare_roof(project))
}

/// [`window_alongs`] on the roof without objects `bare`
/// ([`super::position::bare_roof`]); calculates nothing.
pub fn window_alongs_on(project: &Project, bare: &[RoofGeometry]) -> Vec<Option<Point2>> {
    project
        .windows
        .iter()
        .map(|w| {
            crate::openings::window_face(bare, w)
                .and_then(|(g, k)| bare.get(g)?.faces.get(k))
                .map(|f| crate::openings::slope(f).0)
                .filter(|up| up.x.hypot(up.y) > 0.5 && up.x.is_finite() && up.y.is_finite())
                // `+ 0.0`: no "-0" in an answer (toolbar check C6).
                .map(|up| Point2::new(up.y + 0.0, -up.x + 0.0))
        })
        .collect()
}

/// A roof window is placed by its lower corner at the start of the eave
/// (`along`, see [`window_alongs`]); the face it lands on gives its slope.
/// A turn or a move takes that corner along. A mirror turns the window
/// over: the corner at the other end of its width becomes the start, so
/// the mirrored window covers the mirror image of where it was (on the
/// mirrored face, whose eave runs the other way). A window on no sloped
/// face (`along` `None`) is a level rectangle, width along x and height
/// along y from its corner: a mirror puts its centre on the image of its
/// centre, which is its exact mirror image for an axis along x or y and
/// gives the window back after a second mirror (math review MATH-002).
fn map_window(w: &RoofWindow, m: Power, along: Option<Point2>) -> RoofWindow {
    let (x, y) = match along {
        _ if !m.flips() => {
            let p = m.apply(Point2::new(w.x, w.y));
            (p.x, p.y)
        }
        Some(a) => {
            let p = m.apply(Point2::new(w.x + w.width * a.x, w.y + w.width * a.y));
            (p.x, p.y)
        }
        None => {
            let c = m.apply(Point2::new(w.x + w.width / 2.0, w.y + w.height / 2.0));
            (
                round_to(c.x - w.width / 2.0, 3) + 0.0,
                round_to(c.y - w.height / 2.0, 3) + 0.0,
            )
        }
    };
    RoofWindow { x, y, ..w.clone() }
}

fn map_line(l: &ManualLine, m: Power) -> ManualLine {
    let a = m.apply(Point2::new(l.a[0], l.a[1]));
    let b = m.apply(Point2::new(l.b[0], l.b[1]));
    ManualLine {
        a: [a.x, a.y, l.a[2]],
        b: [b.x, b.y, l.b[2]],
        ..l.clone()
    }
}

fn map_face(f: &ManualFace, m: Power) -> ManualFace {
    ManualFace {
        points: map_polygon(&f.points, m),
        ..f.clone()
    }
}

/// `base (n)` with the smallest n >= 2 no part uses yet.
fn unique_name(project: &Project, base: &str) -> String {
    let root = match base.rfind(" (") {
        Some(i)
            if base.ends_with(')')
                && base[i + 2..base.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit())
                && base.len() > i + 3 =>
        {
            &base[..i]
        }
        _ => base,
    };
    (2..)
        .map(|n| format!("{root} ({n})"))
        .find(|name| project.parts.iter().all(|p| &p.name != name))
        .expect("unbounded")
}

/// What deleting buildings removes with them, by index in the job's lists
/// before the delete (ascending): the towers standing on them and the
/// dormers, chimneys, roof windows and roof openings lying on their roofs.
/// Hand-drawn lines and faces stay: they are not tied to a roof (a job may
/// consist of them alone).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Removal {
    pub towers: Vec<usize>,
    pub dormers: Vec<usize>,
    pub chimneys: Vec<usize>,
    pub windows: Vec<usize>,
    pub roof_openings: Vec<usize>,
}

/// Removes building `part` with the towers standing on it and the objects
/// on its roof ([`delete_parts`]). Returns the indices the removed towers
/// had. Calculates the roof (see [`removed_by_delete`]).
pub fn delete_part(project: &mut Project, part: usize) -> Result<Vec<usize>, String> {
    Ok(delete_parts(project, &[part])?.towers)
}

/// Removes buildings `parts` (each index once, any order) and what
/// [`removed_by_delete`] says goes with them; returns that. Calculates the
/// roof: an entry point runs it inside the work bound, or judges with
/// [`removal_on`] and applies with [`apply_removal`] itself.
pub fn delete_parts(project: &mut Project, parts: &[usize]) -> Result<Removal, String> {
    let gone = removed_by_delete(project, parts)?;
    apply_removal(project, parts, &gone)?;
    Ok(gone)
}

/// Removes buildings `parts` and the towers and objects `gone` lists (by
/// their indices before the delete, any order; an index that does not
/// exist is ignored, a part that does not exist is an error and changes
/// nothing): the one removal of the editor's "Delete building" and MCP
/// `delete_items`. Calculates nothing.
pub fn apply_removal(project: &mut Project, parts: &[usize], gone: &Removal) -> Result<(), String> {
    if let Some(p) = parts.iter().find(|&&p| p >= project.parts.len()) {
        return Err(format!("part {p} does not exist"));
    }
    fn drop<T>(v: &mut Vec<T>, idx: &[usize]) {
        let mut idx = idx.to_vec();
        idx.sort_unstable();
        idx.dedup();
        for &k in idx.iter().rev() {
            if k < v.len() {
                v.remove(k);
            }
        }
    }
    drop(&mut project.parts, parts);
    drop(&mut project.towers, &gone.towers);
    drop(&mut project.dormers, &gone.dormers);
    drop(&mut project.chimneys, &gone.chimneys);
    drop(&mut project.windows, &gone.windows);
    drop(&mut project.roof_openings, &gone.roof_openings);
    Ok(())
}

/// What deleting buildings `parts` removes with them, the project
/// unchanged: one rule for the editor's question, the edit and MCP (audit
/// r3 ARCH-003, toolbar check C2), and the rule that picks the objects
/// a move, turn, mirror or copy of a building takes along
/// ([`transform_part`], math reviews MATH-001 and fix80 MATH-001).
///
/// - A tower goes when its centre lies within the walls of a deleted
///   building and of no building that stays.
/// - A dormer, chimney, roof window or roof opening goes when the face it
///   stands on in the calculated roof without objects belongs to a deleted
///   building (the face [`super::position::placement_in`] measures it on:
///   the one most of it stands on). Where no face holds it (the roof is not
///   calculated, a flat roof, an object off every roof) the plan decides:
///   its centre (a roof window on no face: its corner, which lies on its
///   face whichever way the face looks, fix80 MATH-002) within the eave
///   outline (walls with overhang) of a deleted building and of no building
///   that stays. An object on no building stays where it is.
///
/// Judged before anything is removed; an index that does not exist is an
/// error. Calculates the roof when the job has an object: an entry point
/// runs it inside the work bound ([`crate::work::calculate`]) and, on a job
/// too complex to calculate, judges by the plan alone ([`removal_on`] with
/// no roof).
pub fn removed_by_delete(project: &Project, parts: &[usize]) -> Result<Removal, String> {
    check_parts(project, parts)?;
    let objects = project.dormers.len()
        + project.chimneys.len()
        + project.windows.len()
        + project.roof_openings.len();
    if objects == 0 {
        return removal_on(project, parts, &[]);
    }
    removal_on(project, parts, &super::position::bare_roof(project))
}

fn check_parts(project: &Project, parts: &[usize]) -> Result<(), String> {
    match parts.iter().find(|&&p| p >= project.parts.len()) {
        Some(p) => Err(format!("part {p} does not exist")),
        None => Ok(()),
    }
}

/// [`removed_by_delete`] on the roof without objects `bare`
/// ([`super::position::bare_roof`]); with no roof (`&[]`) every object is
/// judged by the plan. Calculates nothing.
pub fn removal_on(
    project: &Project,
    parts: &[usize],
    bare: &[RoofGeometry],
) -> Result<Removal, String> {
    removal_judged(project, parts, bare).map(|(r, _)| r)
}

/// [`removal_on`], and whether the plan decided for an object because
/// the roof (or a building's part of it) is not calculated: a job too
/// complex to calculate (`bare` empty) or a roof that failed (review
/// fix80 To check). An object on a flat roof or off every roof of a
/// calculated job is judged by the plan by the rule itself and does not
/// count.
pub fn removal_judged(
    project: &Project,
    parts: &[usize],
    bare: &[RoofGeometry],
) -> Result<(Removal, bool), String> {
    check_parts(project, parts)?;
    let towers = towers_on(project, parts);
    let owners = Owners::new(project, bare);
    let pick = |kind: ItemKind, n: usize| -> Vec<usize> {
        (0..n)
            .filter(|&index| owners.goes_with(ItemRef { kind, index }, parts))
            .collect()
    };
    let r = Removal {
        towers,
        dormers: pick(ItemKind::Dormer, project.dormers.len()),
        chimneys: pick(ItemKind::Chimney, project.chimneys.len()),
        windows: pick(ItemKind::Window, project.windows.len()),
        roof_openings: pick(ItemKind::RoofOpening, project.roof_openings.len()),
    };
    Ok((r, owners.by_plan()))
}

/// The towers standing on the buildings `parts`: their centre within the
/// walls of one of them and of no other building.
fn towers_on(project: &Project, parts: &[usize]) -> Vec<usize> {
    (project.towers.iter().enumerate())
        .filter(|(_, t)| only_within(project, parts, t.center))
        .map(|(k, _)| k)
        .collect()
}

/// Whether `p` lies within the walls of one of the buildings `parts` and
/// of no other building: the plan rule of the towers and of the hand-drawn
/// lines and faces a building takes along.
fn only_within(project: &Project, parts: &[usize], p: Point2) -> bool {
    let hosts: Vec<usize> = (0..project.parts.len())
        .filter(|&j| inside_outline(&project.parts[j], p))
        .collect();
    hosts.iter().any(|j| parts.contains(j)) && hosts.iter().all(|j| parts.contains(j))
}

/// Which buildings an object on the roof belongs to (see
/// [`removed_by_delete`]).
struct Owners<'a> {
    project: &'a Project,
    bare: &'a [RoofGeometry],
    eaves: Vec<Vec<Vec<Point2>>>,
    /// Every building has a calculated roof in `bare`.
    roof_whole: bool,
    /// The plan decided for an object.
    plan_used: std::cell::Cell<bool>,
}

impl<'a> Owners<'a> {
    fn new(project: &'a Project, bare: &'a [RoofGeometry]) -> Self {
        let has_objects = !(project.dormers.is_empty()
            && project.chimneys.is_empty()
            && project.windows.is_empty()
            && project.roof_openings.is_empty());
        let eaves = if has_objects {
            project
                .parts
                .iter()
                .map(crate::check::eave_outline)
                .collect()
        } else {
            Vec::new()
        };
        let roof_whole = bare.len() >= project.parts.len()
            && bare
                .iter()
                .take(project.parts.len())
                .all(|g| g.error.is_none() && !g.faces.is_empty());
        Self {
            project,
            bare,
            eaves,
            roof_whole,
            plan_used: std::cell::Cell::new(false),
        }
    }

    /// Whether the plan decided for an object because the roof is not
    /// (wholly) calculated.
    fn by_plan(&self) -> bool {
        self.plan_used.get() && !self.roof_whole
    }

    /// Whether object `it` stands on the buildings `parts` (by its face, or
    /// by the plan where no face holds it) and on no other.
    fn goes_with(&self, it: ItemRef, parts: &[usize]) -> bool {
        let gone = |i: usize| parts.contains(&i);
        if let Some(pl) = super::position::placement_in(self.project, self.bare, it) {
            return gone(pl.part);
        }
        let in_plan = |c: Point2| {
            let hosts: Vec<usize> = (0..self.eaves.len())
                .filter(|&j| self.eaves[j].iter().any(|piece| inside_polygon(piece, c)))
                .collect();
            hosts.iter().any(|&j| gone(j)) && hosts.iter().all(|&j| gone(j))
        };
        // A roof window on no face of the roof (none calculated there) is
        // judged by its corner, which lies on its face whichever way the
        // face looks; on a level face it is the level rectangle it is
        // counted as (review fix80 MATH-002).
        let at = match it.kind {
            ItemKind::Window => self.project.windows.get(it.index).map(|w| {
                if crate::openings::window_face(self.bare, w).is_some() {
                    centre(crate::openings::window_outline(self.bare, w))
                } else {
                    Point2::new(w.x, w.y)
                }
            }),
            _ => super::position::outline(self.project, self.bare, it)
                .filter(|pts| !pts.is_empty())
                .map(centre),
        };
        let Some(at) = at else {
            return false;
        };
        self.plan_used.set(true);
        in_plan(at)
    }
}

/// Moves `new` so that the lowest x and the lowest y of its wall corners
/// land on those of `old`: where a replacing building goes when no
/// position is given (toolbar check C3: it was put at 0,0, on top of
/// another building). The shift is rounded to the millimetre; a part
/// without walls stays as it is.
pub fn put_in_place_of(new: &mut RoofPart, old: &RoofPart) {
    let low = |p: &RoofPart| {
        p.edges
            .iter()
            .map(|e| e.start)
            .fold(None, |m: Option<Point2>, q| {
                Some(m.map_or(q, |m| Point2::new(m.x.min(q.x), m.y.min(q.y))))
            })
    };
    let (Some(a), Some(b)) = (low(old), low(new)) else {
        return;
    };
    // The shift rounded, not each corner: the new building keeps its
    // typed lengths exactly (review fix80 MATH-003).
    let (dx, dy) = (round_to(a.x - b.x, 3), round_to(a.y - b.y, 3));
    if !(dx.is_finite() && dy.is_finite()) {
        return;
    }
    for e in &mut new.edges {
        e.start = pt(Point2::new(e.start.x + dx, e.start.y + dy));
    }
}

/// Replaces building `part` by `new`; the towers that stood on the old
/// building and stand on no building now are removed with it (audit r2
/// UX-003). The editor's "Replace the selected building" and MCP's
/// standard roof with `replace_part` and `set_outline` go through it.
/// Returns the indices the removed towers had.
pub fn replace_part(
    project: &mut Project,
    part: usize,
    new: RoofPart,
) -> Result<Vec<usize>, String> {
    let Some(slot) = project.parts.get_mut(part) else {
        return Err(format!("part {part} does not exist"));
    };
    let old = std::mem::replace(slot, new);
    Ok(drop_towers_left(project, &old))
}

/// Removes the towers whose centre lies in `old`'s walls and in no
/// building of `project`; returns their indices.
fn drop_towers_left(project: &mut Project, old: &RoofPart) -> Vec<usize> {
    let gone: Vec<usize> = project
        .towers
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            inside_outline(old, t.center)
                && !project.parts.iter().any(|q| inside_outline(q, t.center))
        })
        .map(|(k, _)| k)
        .collect();
    for &k in gone.iter().rev() {
        project.towers.remove(k);
    }
    gone
}

/// Even-odd point-in-polygon test on the part's wall outline.
pub fn inside_outline(part: &RoofPart, p: Point2) -> bool {
    let o: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
    inside_polygon(&o, p)
}

/// Even-odd point-in-polygon test.
fn inside_polygon(o: &[Point2], p: Point2) -> bool {
    let mut inside = false;
    let mut j = o.len().wrapping_sub(1);
    for i in 0..o.len() {
        let (a, b) = (o[i], o[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn centre(pts: impl IntoIterator<Item = Point2>) -> Point2 {
    let (mut x, mut y, mut n) = (0.0, 0.0, 0usize);
    for p in pts {
        x += p.x;
        y += p.y;
        n += 1;
    }
    let n = n.max(1) as f64;
    Point2::new(x / n, y / n)
}

/// Centre of a part's wall outline (vertex average), the default pivot.
pub fn part_centre(part: &RoofPart) -> Point2 {
    pt(centre(part.edges.iter().map(|e| e.start)))
}

/// Most copies one transform adds (the editor's field allows 50).
pub const MAX_COPIES: u32 = 50;
/// Most walls of a regular polygon part (the editor's field allows 64).
pub const MAX_POLYGON_SIDES: usize = 64;

/// Applies `m` to part `pi` and to what stands on it: the dormers,
/// chimneys, roof windows and roof openings on its roof and the towers on
/// it, by the rule Delete building removes them by ([`removed_by_delete`]:
/// one rule for every edit of a building, no object taken by two), and the
/// hand-drawn lines and faces within its walls and no other building's.
/// With `copies` > 0 (at most [`MAX_COPIES`]) the part stays and that many
/// copies are added, the k-th mapped k times (DACAD's copy functions).
/// Returns the indices of the new or moved parts. With such objects in the
/// job it calculates the roof first (which face each one stands on and,
/// for a mirror, the direction of each window's width, [`window_alongs`]):
/// an entry point runs it inside the work bound
/// ([`crate::work::calculate`]), or calls [`transform_part_on`].
pub fn transform_part(project: &mut Project, pi: usize, m: PlanMap, copies: u32) -> Vec<usize> {
    let objects = project.dormers.len()
        + project.chimneys.len()
        + project.windows.len()
        + project.roof_openings.len();
    let bare = if objects == 0 {
        Vec::new()
    } else {
        super::position::bare_roof(project)
    };
    transform_part_on(project, pi, m, copies, &bare)
}

/// [`transform_part`] on the roof without objects `bare`
/// ([`super::position::bare_roof`]); with no roof (`&[]`) the objects are
/// judged by the plan and the windows mirrored as level ones. Calculates
/// nothing.
pub fn transform_part_on(
    project: &mut Project,
    pi: usize,
    m: PlanMap,
    copies: u32,
    bare: &[RoofGeometry],
) -> Vec<usize> {
    transform_part_judged(project, pi, m, copies, bare).0
}

/// [`transform_part_on`], and whether the plan decided for an object
/// because the roof is not calculated ([`removal_judged`]).
pub fn transform_part_judged(
    project: &mut Project,
    pi: usize,
    m: PlanMap,
    copies: u32,
    bare: &[RoofGeometry],
) -> (Vec<usize>, bool) {
    let Ok((with, by_plan)) = removal_judged(project, &[pi], bare) else {
        return (Vec::new(), false);
    };
    let along = if m.flips() {
        window_alongs_on(project, bare)
    } else {
        Vec::new()
    };
    (
        transform_part_along(project, pi, m, copies, &along, Some(&with)),
        by_plan,
    )
}

/// [`transform_part`] with the windows' directions given (`along[i]` for
/// window `i`, `None` or missing for a window on no sloped face) and the
/// dormers, chimneys, roof windows and openings on the building (`with`,
/// by index, as [`removal_on`] gives them; its towers are not read, the
/// towers' rule needs no roof). `None`: those whose centre (a window: its
/// corner) lies within its walls and no other building's, for the editor's
/// drawing while a building is dragged before the core has answered. The editor's copy is checked
/// against it.
pub fn transform_part_along(
    project: &mut Project,
    pi: usize,
    m: PlanMap,
    copies: u32,
    along: &[Option<Point2>],
    with: Option<&Removal>,
) -> Vec<usize> {
    let along_of = |i: usize| along.get(i).copied().flatten();
    let copies = copies.min(MAX_COPIES);
    let Some(part) = project.parts.get(pi).cloned() else {
        return Vec::new();
    };
    let only = |p: Point2| only_within(project, &[pi], p);
    let pick = |flags: Vec<bool>| -> Vec<usize> {
        flags
            .iter()
            .enumerate()
            .filter(|f| *f.1)
            .map(|f| f.0)
            .collect()
    };
    let given = |idx: &[usize], n: usize| -> Vec<usize> {
        let mut v: Vec<usize> = idx.iter().copied().filter(|&i| i < n).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let dormers = match with {
        Some(w) => given(&w.dormers, project.dormers.len()),
        None => pick(
            project
                .dormers
                .iter()
                .map(|d| only(centre(d.edges.iter().map(|e| e.start).chain([d.end]))))
                .collect(),
        ),
    };
    let chimneys = match with {
        Some(w) => given(&w.chimneys, project.chimneys.len()),
        None => pick(
            project
                .chimneys
                .iter()
                .map(|c| only(centre(c.corners.clone())))
                .collect(),
        ),
    };
    let holes = match with {
        Some(w) => given(&w.roof_openings, project.roof_openings.len()),
        None => pick(
            project
                .roof_openings
                .iter()
                .map(|c| only(centre(c.corners.clone())))
                .collect(),
        ),
    };
    let windows: Vec<usize> = match with {
        Some(w) => given(&w.windows, project.windows.len()),
        None => pick(
            project
                .windows
                .iter()
                .map(|w| only(Point2::new(w.x, w.y)))
                .collect(),
        ),
    };
    let lines = pick(
        project
            .manual_lines
            .iter()
            .map(|l| {
                only(Point2::new(
                    (l.a[0] + l.b[0]) / 2.0,
                    (l.a[1] + l.b[1]) / 2.0,
                ))
            })
            .collect(),
    );
    let faces = pick(
        project
            .manual_faces
            .iter()
            .map(|f| only(centre(f.points.clone())))
            .collect(),
    );
    let towers = towers_on(project, &[pi]);

    if copies == 0 {
        let m1 = Power(m, 1);
        project.parts[pi] = map_part(&part, m1, part.name.clone());
        for &i in &dormers {
            project.dormers[i] = map_dormer(&project.dormers[i], m1);
        }
        for &i in &chimneys {
            project.chimneys[i] = map_chimney(&project.chimneys[i], m1);
        }
        for &i in &holes {
            project.roof_openings[i] = map_chimney(&project.roof_openings[i], m1);
        }
        for &i in &windows {
            project.windows[i] = map_window(&project.windows[i], m1, along_of(i));
        }
        for &i in &lines {
            project.manual_lines[i] = map_line(&project.manual_lines[i], m1);
        }
        for &i in &faces {
            project.manual_faces[i] = map_face(&project.manual_faces[i], m1);
        }
        for &i in &towers {
            project.towers[i] = map_tower(&project.towers[i], m1);
        }
        return vec![pi];
    }
    let mut added = Vec::new();
    for k in 1..=copies {
        let mk = Power(m, k);
        let name = unique_name(project, &part.name);
        project.parts.push(map_part(&part, mk, name));
        added.push(project.parts.len() - 1);
        let new_dormers: Vec<_> = dormers
            .iter()
            .map(|&i| map_dormer(&project.dormers[i], mk))
            .collect();
        project.dormers.extend(new_dormers);
        let new: Vec<_> = chimneys
            .iter()
            .map(|&i| map_chimney(&project.chimneys[i], mk))
            .collect();
        project.chimneys.extend(new);
        let new: Vec<_> = holes
            .iter()
            .map(|&i| map_chimney(&project.roof_openings[i], mk))
            .collect();
        project.roof_openings.extend(new);
        let new: Vec<_> = windows
            .iter()
            .map(|&i| map_window(&project.windows[i], mk, along_of(i)))
            .collect();
        project.windows.extend(new);
        let new: Vec<_> = lines
            .iter()
            .map(|&i| map_line(&project.manual_lines[i], mk))
            .collect();
        project.manual_lines.extend(new);
        let new: Vec<_> = faces
            .iter()
            .map(|&i| map_face(&project.manual_faces[i], mk))
            .collect();
        project.manual_faces.extend(new);
        let new: Vec<_> = towers
            .iter()
            .map(|&i| map_tower(&project.towers[i], mk))
            .collect();
        project.towers.extend(new);
    }
    added
}

/// One object placed on the roof, by its index in the project's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItemRef {
    pub kind: ItemKind,
    pub index: usize,
}

/// The kinds of objects the editor selects and moves on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Dormer,
    Chimney,
    Window,
    RoofOpening,
    ManualLine,
    ManualFace,
    Tower,
}

impl ItemKind {
    fn len(self, p: &Project) -> usize {
        match self {
            ItemKind::Dormer => p.dormers.len(),
            ItemKind::Chimney => p.chimneys.len(),
            ItemKind::Window => p.windows.len(),
            ItemKind::RoofOpening => p.roof_openings.len(),
            ItemKind::ManualLine => p.manual_lines.len(),
            ItemKind::ManualFace => p.manual_faces.len(),
            ItemKind::Tower => p.towers.len(),
        }
    }
}

/// The plan point an item is moved by and rotated about: the centre of a
/// chimney, opening or face, the middle of a line or of a dormer's front,
/// a window's anchor corner. `None` for an index that does not exist.
pub fn item_centre(p: &Project, it: ItemRef) -> Option<Point2> {
    if it.index >= it.kind.len(p) {
        return None;
    }
    Some(pt(match it.kind {
        ItemKind::Dormer => {
            let d = &p.dormers[it.index];
            let s = d.edges.first().map_or(d.end, |e| e.start);
            Point2::new((s.x + d.end.x) / 2.0, (s.y + d.end.y) / 2.0)
        }
        ItemKind::Chimney => centre(p.chimneys[it.index].corners.clone()),
        ItemKind::RoofOpening => centre(p.roof_openings[it.index].corners.clone()),
        ItemKind::Window => Point2::new(p.windows[it.index].x, p.windows[it.index].y),
        ItemKind::ManualLine => {
            let l = &p.manual_lines[it.index];
            Point2::new((l.a[0] + l.b[0]) / 2.0, (l.a[1] + l.b[1]) / 2.0)
        }
        ItemKind::ManualFace => centre(p.manual_faces[it.index].points.clone()),
        ItemKind::Tower => p.towers[it.index].center,
    }))
}

/// Applies `m` to single items (not their part): the editor's drag, rotate
/// and duplicate on a selected chimney, window, opening, dormer or
/// hand-drawn line or face. With `copies` > 0 the items stay and that many
/// copies of each are appended, the k-th mapped k times. Heights are kept
/// as they are; see [`follow_roof`]. Returns the moved or new items, in the
/// order given; an index that does not exist is an error and changes nothing.
/// A mirror of a roof window calculates the roof for the direction of its
/// width ([`window_alongs`]); a move or turn calculates nothing. No entry
/// point mirrors single items (the editor and MCP mirror buildings,
/// [`transform_part`]); one that does runs it inside the work bound.
pub fn transform_items(
    project: &mut Project,
    items: &[ItemRef],
    m: PlanMap,
    copies: u32,
) -> Result<Vec<ItemRef>, String> {
    let bare = if m.flips() && items.iter().any(|it| it.kind == ItemKind::Window) {
        super::position::bare_roof(project)
    } else {
        Vec::new()
    };
    transform_items_on(project, items, m, copies, &bare)
}

/// [`transform_items`] on the roof without objects `bare`
/// ([`super::position::bare_roof`]), which only a mirror of a roof window
/// reads (with no roof, `&[]`, the window is mirrored as a level one).
/// Calculates nothing: what an entry point that moves or turns items calls.
pub fn transform_items_on(
    project: &mut Project,
    items: &[ItemRef],
    m: PlanMap,
    copies: u32,
    bare: &[RoofGeometry],
) -> Result<Vec<ItemRef>, String> {
    let mut seen = std::collections::HashSet::new();
    for it in items {
        if it.index >= it.kind.len(project) {
            return Err(format!(
                "{} {} does not exist",
                kind_name(it.kind),
                it.index
            ));
        }
        if !seen.insert(*it) {
            return Err(format!(
                "{} {} is listed twice",
                kind_name(it.kind),
                it.index
            ));
        }
    }
    let along = if m.flips() && items.iter().any(|it| it.kind == ItemKind::Window) {
        window_alongs_on(project, bare)
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    let rounds = if copies == 0 { 1 } else { copies };
    for k in 1..=rounds {
        let mk = Power(m, if copies == 0 { 1 } else { k });
        for &it in items {
            let i = it.index;
            let p = &mut *project;
            let index = match it.kind {
                ItemKind::Dormer => {
                    let d = map_dormer(&p.dormers[i], mk);
                    put(&mut p.dormers, i, d, copies)
                }
                ItemKind::Chimney => {
                    let c = map_chimney(&p.chimneys[i], mk);
                    put(&mut p.chimneys, i, c, copies)
                }
                ItemKind::RoofOpening => {
                    let c = map_chimney(&p.roof_openings[i], mk);
                    put(&mut p.roof_openings, i, c, copies)
                }
                ItemKind::Window => {
                    let a = along.get(i).copied().flatten();
                    let w = map_window(&p.windows[i], mk, a);
                    put(&mut p.windows, i, w, copies)
                }
                ItemKind::ManualLine => {
                    let l = map_line(&p.manual_lines[i], mk);
                    put(&mut p.manual_lines, i, l, copies)
                }
                ItemKind::ManualFace => {
                    let f = map_face(&p.manual_faces[i], mk);
                    put(&mut p.manual_faces, i, f, copies)
                }
                ItemKind::Tower => {
                    let t = map_tower(&p.towers[i], mk);
                    put(&mut p.towers, i, t, copies)
                }
            };
            out.push(ItemRef {
                kind: it.kind,
                index,
            });
        }
    }
    Ok(out)
}

fn put<T>(v: &mut Vec<T>, i: usize, x: T, copies: u32) -> usize {
    if copies == 0 {
        v[i] = x;
        i
    } else {
        v.push(x);
        v.len() - 1
    }
}

fn kind_name(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Dormer => "dormer",
        ItemKind::Chimney => "chimney",
        ItemKind::Window => "window",
        ItemKind::RoofOpening => "roof_opening",
        ItemKind::ManualLine => "manual_line",
        ItemKind::ManualFace => "manual_face",
        ItemKind::Tower => "tower",
    }
}

/// Keeps items moved by `to - from` at the same height above the roof: a
/// chimney's top, a dormer's eave and a hand-drawn line's ends rise or fall
/// with the host roof between where they were and their new place. `host`
/// gives the roof height at a plan point (without the dormers' own roofs);
/// where it has none the height stays. [no source: an editor convenience,
/// DACAD keeps absolute heights when its objects are moved.]
pub fn follow_roof(
    project: &mut Project,
    moved: &[(ItemRef, Point2, Point2)],
    host: impl Fn(Point2) -> Option<f64>,
) {
    let delta = |a: Point2, b: Point2| match (host(a), host(b)) {
        (Some(za), Some(zb)) => zb - za,
        _ => 0.0,
    };
    for &(it, from, to) in moved {
        let d = delta(from, to);
        match it.kind {
            ItemKind::Chimney => {
                if let Some(c) = project.chimneys.get_mut(it.index) {
                    c.height = round_to(c.height + d, 3);
                }
            }
            ItemKind::Dormer => {
                // The dormer's pitch breaks and half-hip move with its eave
                // (as `set_part_height` moves a building's); left behind, a
                // half-hip below the new eave ended the core with E00002 and
                // took every roof (review MATH-001).
                if let Some(dm) = project.dormers.get_mut(it.index) {
                    for e in &mut dm.edges {
                        e.eave_height = round_to(e.eave_height + d, 3);
                        for b in &mut e.breaks {
                            b.height = round_to(b.height + d, 3);
                        }
                        if let Some(h) = &mut e.half_hip {
                            h.height = round_to(h.height + d, 3);
                        }
                    }
                }
            }
            ItemKind::ManualLine => {
                if let Some(l) = project.manual_lines.get_mut(it.index) {
                    let off = Point2::new(to.x - from.x, to.y - from.y);
                    for q in [&mut l.a, &mut l.b] {
                        let now = Point2::new(q[0], q[1]);
                        let was = Point2::new(q[0] - off.x, q[1] - off.y);
                        q[2] = round_to(q[2] + delta(was, now), 3);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Moves wall `ei` of a part parallel to itself by `d` metres outward (the
/// roof side is to the left of the wall in a counter-clockwise outline, so
/// outward is to the right), its neighbours stretched to meet it (DACAD:
/// Parallele Linie / Wände ändern). Returns false if a neighbour runs
/// parallel to the wall, where no corner can be found.
pub fn offset_wall(part: &mut RoofPart, ei: usize, d: f64) -> bool {
    let n = part.edges.len() as isize;
    if n < 3 || ei as isize >= n {
        return false;
    }
    let at = |i: isize| part.edges[i.rem_euclid(n) as usize].start;
    let ei = ei as isize;
    let (a, b) = (at(ei), at(ei + 1));
    let len = (b.x - a.x).hypot(b.y - a.y);
    if len < 1e-9 {
        return false;
    }
    let area: f64 = (0..n)
        .map(|i| at(i).x * at(i + 1).y - at(i + 1).x * at(i).y)
        .sum();
    let sgn = if area >= 0.0 { 1.0 } else { -1.0 };
    let u = Point2::new((b.x - a.x) / len, (b.y - a.y) / len);
    let nrm = Point2::new(sgn * u.y, -sgn * u.x);
    let a2 = Point2::new(a.x + nrm.x * d, a.y + nrm.y * d);
    let b2 = Point2::new(b.x + nrm.x * d, b.y + nrm.y * d);
    let meet = |p: Point2, q: Point2, s: Point2| -> Option<Point2> {
        let v = Point2::new(q.x - p.x, q.y - p.y);
        let den = v.x * u.y - v.y * u.x;
        if den.abs() < 1e-9 {
            return None;
        }
        let t = ((s.x - p.x) * u.y - (s.y - p.y) * u.x) / den;
        Some(Point2::new(p.x + v.x * t, p.y + v.y * t))
    };
    let (Some(na), Some(nb)) = (meet(at(ei - 1), a, a2), meet(at(ei + 2), b, b2)) else {
        return false;
    };
    let n = n as usize;
    part.edges[ei as usize].start = pt(na);
    part.edges[(ei as usize + 1) % n].start = pt(nb);
    true
}

/// The corners of a regular polygon (DACAD: Vieleck-Eingabe),
/// counter-clockwise, the first wall horizontal at the bottom for rotation 0.
/// The corners of a regular polygon; `sides` is capped at [`MAX_POLYGON_SIDES`].
pub fn regular_polygon(c: Point2, sides: usize, side: f64, rotation_deg: f64) -> Vec<Point2> {
    let sides = sides.min(MAX_POLYGON_SIDES);
    let s = sides as f64;
    let r = side / (2.0 * (PI / s).sin());
    let a0 = -PI / 2.0 - PI / s + rotation_deg.to_radians();
    (0..sides)
        .map(|i| {
            let a = a0 + 2.0 * PI * i as f64 / s;
            pt(Point2::new(c.x + r * a.cos(), c.y + r * a.sin()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::plain_edge;
    use crate::geom::signed_area;

    fn wall(x: f64, y: f64, pitch: f64) -> EdgeDef {
        plain_edge(Point2::new(x, y), pitch, 3.0, 0.5)
    }

    // 10 x 6 counter-clockwise: south eave 30°, east gable, north eave 45°, west eave 40°.
    fn part() -> RoofPart {
        RoofPart {
            height: None,
            name: "A".into(),
            edges: vec![
                wall(0.0, 0.0, 30.0),
                wall(10.0, 0.0, 90.0),
                wall(10.0, 6.0, 45.0),
                wall(0.0, 6.0, 40.0),
            ],
        }
    }

    fn walls(p: &RoofPart) -> Vec<(Point2, Point2, f64)> {
        let n = p.edges.len();
        (0..n)
            .map(|i| {
                (
                    p.edges[i].start,
                    p.edges[(i + 1) % n].start,
                    p.edges[i].pitch_deg,
                )
            })
            .collect()
    }

    fn with_items() -> Project {
        let mut p = Project::new("T");
        p.parts.push(part());
        p.chimneys.push(Chimney {
            corners: vec![
                Point2::new(2.0, 2.0),
                Point2::new(3.0, 2.0),
                Point2::new(3.0, 3.0),
                Point2::new(2.0, 3.0),
            ],
            height: 6.0,
        });
        p.windows.push(RoofWindow {
            x: 5.0,
            y: 1.0,
            width: 0.78,
            height: 1.18,
        });
        p
    }

    /// Audit r2 UX-003: deleting a building deletes the towers standing on
    /// it (centre inside its walls, as moving it takes them along), not a
    /// tower beside it or on another building.
    #[test]
    fn deleting_a_building_deletes_the_towers_on_it() {
        let mut p = with_items();
        let mut other = part();
        for e in &mut other.edges {
            e.start.x += 20.0;
        }
        p.parts.push(other);
        let tower = |x: f64| crate::tower::Tower::pyramid(Point2::new(x, 3.0), 1.0, 8.0, 1.0);
        p.towers = vec![tower(25.0), tower(5.0), tower(-5.0)];
        assert_eq!(delete_part(&mut p, 0), Ok(vec![1]));
        assert_eq!(p.parts.len(), 1);
        let xs: Vec<f64> = p.towers.iter().map(|t| t.center.x).collect();
        assert_eq!(xs, [25.0, -5.0]);
        assert!(delete_part(&mut p, 4).is_err());
        assert_eq!(p.parts.len(), 1);
    }

    /// Two buildings 10 × 6 (A at the origin, B 20 m to the east), each
    /// with a chimney, a roof window and a roof opening; A also with a
    /// dormer and a window in its eave overhang; a chimney on no building.
    fn two_with_objects() -> Project {
        let mut p = with_items();
        let mut b = part();
        b.name = "B".into();
        for e in &mut b.edges {
            e.start.x += 20.0;
        }
        p.parts.push(b);
        let sq = |x: f64, y: f64| Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + 0.6, y),
                Point2::new(x + 0.6, y + 0.6),
                Point2::new(x, y + 0.6),
            ],
            height: 0.0,
        };
        p.chimneys.push(Chimney {
            height: 6.0,
            ..sq(23.0, 2.5)
        });
        p.chimneys.push(Chimney {
            height: 6.0,
            ..sq(50.0, 50.0)
        });
        p.windows.push(RoofWindow {
            x: 25.0,
            y: 1.0,
            width: 0.78,
            height: 1.18,
        });
        p.windows.push(RoofWindow {
            x: 7.0,
            y: -0.3,
            width: 0.78,
            height: 1.0,
        });
        p.roof_openings.push(sq(27.0, 4.5));
        p.roof_openings.push(sq(7.0, 4.5));
        p.dormers.push(crate::edit::dormers::build_dormer(
            &crate::edit::dormers::default_params(
                crate::edit::dormers::DormerKind::Gable,
                Point2::new(1.0, 0.5),
                0.0,
                4.0,
            ),
        ));
        p
    }

    /// Toolbar check C2: deleting a building removes the chimneys, roof
    /// windows, openings and dormers on its roof (an overhang included),
    /// as it removes its towers; those on the other building and on no
    /// building stay.
    #[test]
    fn deleting_a_building_removes_the_objects_on_its_roof() {
        let mut p = two_with_objects();
        let asked = removed_by_delete(&p, &[0]).unwrap();
        assert_eq!(
            asked,
            Removal {
                towers: vec![],
                dormers: vec![0],
                chimneys: vec![0],
                windows: vec![0, 2],
                roof_openings: vec![1],
            }
        );
        assert_eq!(delete_part(&mut p, 0), Ok(vec![]));
        assert_eq!(p.parts.len(), 1);
        assert!(p.dormers.is_empty());
        let xs = |v: &[Chimney]| v.iter().map(|c| c.corners[0].x).collect::<Vec<_>>();
        assert_eq!(xs(&p.chimneys), [23.0, 50.0]);
        assert_eq!(xs(&p.roof_openings), [27.0]);
        assert_eq!(p.windows.iter().map(|w| w.x).collect::<Vec<_>>(), [25.0]);
    }

    /// C2 where no calculated face holds the objects (a flat roof): the
    /// plan decides, by the eave outline.
    #[test]
    fn deleting_a_flat_building_removes_the_objects_within_its_eaves() {
        let mut p = two_with_objects();
        p.flat_roof = true;
        let asked = removed_by_delete(&p, &[1]).unwrap();
        assert_eq!(asked.chimneys, vec![1]);
        assert_eq!(asked.windows, vec![1]);
        assert_eq!(asked.roof_openings, vec![0]);
        assert!(asked.dormers.is_empty());
        assert!(removed_by_delete(&p, &[2]).is_err());
    }

    /// Toolbar check C3: a replacing building without a position takes
    /// the replaced one's place by the lowest x and y of their corners.
    #[test]
    fn a_replacing_building_goes_where_the_old_one_was() {
        let mut old = part();
        for e in &mut old.edges {
            e.start.x += 30.0;
            e.start.y -= 4.0;
        }
        let mut new = part();
        new.edges.truncate(3);
        new.edges[2].start = Point2::new(5.0, 8.0);
        put_in_place_of(&mut new, &old);
        let starts: Vec<Point2> = new.edges.iter().map(|e| e.start).collect();
        assert_eq!(
            starts,
            [
                Point2::new(30.0, -4.0),
                Point2::new(40.0, -4.0),
                Point2::new(35.0, 4.0)
            ]
        );
    }

    /// Audit r2 UX-003: a building replaced by a smaller one keeps the
    /// towers that still stand on it and loses those left outside.
    #[test]
    fn replacing_a_building_deletes_the_towers_left_outside() {
        let mut p = with_items();
        let tower = |x: f64| crate::tower::Tower::pyramid(Point2::new(x, 3.0), 1.0, 8.0, 1.0);
        p.towers = vec![tower(2.0), tower(8.0)];
        let mut small = part();
        small.edges[1].start.x = 5.0;
        small.edges[2].start.x = 5.0;
        assert_eq!(replace_part(&mut p, 0, small.clone()), Ok(vec![1]));
        assert_eq!(p.parts[0], small);
        assert_eq!(p.towers.len(), 1);
        assert_eq!(p.towers[0].center.x, 2.0);
        assert!(replace_part(&mut p, 3, small).is_err());
    }

    #[test]
    fn moves_one_item_and_leaves_the_part_and_the_others() {
        let mut p = with_items();
        let before = p.clone();
        let it = ItemRef {
            kind: ItemKind::Chimney,
            index: 0,
        };
        let out = transform_items(&mut p, &[it], PlanMap::Move { dx: 1.0, dy: -0.5 }, 0).unwrap();
        assert_eq!(out, vec![it]);
        assert_eq!(p.chimneys[0].corners[0], Point2::new(3.0, 1.5));
        assert_eq!(p.chimneys[0].height, 6.0);
        assert_eq!(p.parts, before.parts);
        assert_eq!(p.windows, before.windows);
    }

    #[test]
    fn copies_append_and_rotation_turns_about_the_item_centre() {
        let mut p = with_items();
        let it = ItemRef {
            kind: ItemKind::Chimney,
            index: 0,
        };
        let c = item_centre(&p, it).unwrap();
        assert_eq!(c, Point2::new(2.5, 2.5));
        let out = transform_items(
            &mut p,
            &[it],
            PlanMap::Rotate {
                centre: c,
                deg: 45.0,
            },
            2,
        )
        .unwrap();
        assert_eq!(out.iter().map(|r| r.index).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(p.chimneys.len(), 3);
        assert_eq!(item_centre(&p, out[0]), Some(c));
        // Two turns of 45°: the square is back on its axes.
        let mut xs: Vec<f64> = p.chimneys[2].corners.iter().map(|q| q.x).collect();
        xs.sort_by(f64::total_cmp);
        assert_eq!((xs[0], xs[3]), (2.0, 3.0));
    }

    #[test]
    fn a_missing_or_repeated_item_changes_nothing() {
        let mut p = with_items();
        let before = p.clone();
        let bad = ItemRef {
            kind: ItemKind::Dormer,
            index: 0,
        };
        assert!(transform_items(&mut p, &[bad], PlanMap::Move { dx: 1.0, dy: 0.0 }, 0).is_err());
        let w = ItemRef {
            kind: ItemKind::Window,
            index: 0,
        };
        assert!(transform_items(&mut p, &[w, w], PlanMap::Move { dx: 1.0, dy: 0.0 }, 0).is_err());
        assert_eq!(p, before);
    }

    #[test]
    fn follow_roof_lifts_a_chimney_with_the_roof() {
        let mut p = with_items();
        let it = ItemRef {
            kind: ItemKind::Chimney,
            index: 0,
        };
        transform_items(&mut p, &[it], PlanMap::Move { dx: 0.0, dy: 1.0 }, 0).unwrap();
        // A roof rising 0.5 m per metre in y.
        follow_roof(
            &mut p,
            &[(it, Point2::new(2.5, 2.5), Point2::new(2.5, 3.5))],
            |q| Some(q.y * 0.5),
        );
        assert_eq!(p.chimneys[0].height, 6.5);
    }

    #[test]
    fn follow_roof_lifts_a_dormers_half_hip_and_breaks_with_its_eave() {
        let mut p = with_items();
        let mut d = crate::edit::dormers::build_dormer(&crate::edit::dormers::default_params(
            crate::edit::dormers::DormerKind::HalfHip,
            Point2::new(1.0, 1.0),
            0.0,
            4.0,
        ));
        d.edges[0].breaks = vec![crate::model::PitchBreak {
            height: 4.4,
            pitch_deg: 20.0,
        }];
        p.dormers = vec![d];
        let hh = |p: &Project| {
            p.dormers[0]
                .edges
                .iter()
                .find_map(|e| e.half_hip.as_ref().map(|h| h.height))
                .expect("a half-hip dormer has a half-hip")
        };
        let (eave, half) = (p.dormers[0].edges[0].eave_height, hh(&p));
        let it = ItemRef {
            kind: ItemKind::Dormer,
            index: 0,
        };
        follow_roof(
            &mut p,
            &[(it, Point2::new(2.0, 1.0), Point2::new(2.0, 2.0))],
            |q| Some(q.y * 0.5),
        );
        assert_eq!(p.dormers[0].edges[0].eave_height, round_to(eave + 0.5, 3));
        assert_eq!(hh(&p), round_to(half + 0.5, 3));
        assert_eq!(p.dormers[0].edges[0].breaks[0].height, 4.9);
    }

    #[test]
    fn rotates_walls_and_keeps_each_pitch_on_its_wall() {
        let m = map_part(
            &part(),
            Power(
                PlanMap::Rotate {
                    centre: Point2::new(0.0, 0.0),
                    deg: 90.0,
                },
                1,
            ),
            "A".into(),
        );
        assert_eq!(
            walls(&m)[0],
            (Point2::new(0.0, 0.0), Point2::new(0.0, 10.0), 30.0)
        );
        assert!((signed_area(&m.outline()) - 60.0).abs() < 1e-9);
    }

    #[test]
    fn mirrors_into_a_ccw_outline_with_each_pitch_on_its_mirrored_wall() {
        let m = map_part(
            &part(),
            Power(
                PlanMap::Mirror {
                    centre: Point2::new(0.0, 0.0),
                    deg: 90.0,
                },
                1,
            ),
            "A".into(),
        );
        assert!((signed_area(&m.outline()) - 60.0).abs() < 1e-9);
        let by = |pitch: f64| {
            walls(&m)
                .into_iter()
                .find(|w| w.2 == pitch)
                .map(|w| (w.0, w.1))
                .unwrap()
        };
        assert_eq!(by(30.0), (Point2::new(-10.0, 0.0), Point2::new(0.0, 0.0)));
        assert_eq!(by(90.0), (Point2::new(-10.0, 6.0), Point2::new(-10.0, 0.0)));
        assert_eq!(by(40.0), (Point2::new(0.0, 0.0), Point2::new(0.0, 6.0)));
    }

    #[test]
    fn mirroring_twice_gives_the_part_back() {
        let mut p = part();
        p.edges[1].direction_rad = Some(0.7);
        let m = PlanMap::Mirror {
            centre: Point2::new(3.0, 1.0),
            deg: 30.0,
        };
        let back = map_part(&p, Power(m, 2), "A".into());
        for (e, o) in back.edges.iter().zip(&p.edges) {
            assert!(e.start.approx_eq(o.start, 0.01));
            assert_eq!(e.pitch_deg, o.pitch_deg);
        }
        assert!((back.edges[1].direction_rad.unwrap() - 0.7).abs() < 1e-9);
    }

    #[test]
    fn copies_with_things_on_the_part_and_leaves_the_rest() {
        let mut pr = Project::new("x");
        pr.parts.push(part());
        let sq = |x: f64| Chimney {
            corners: vec![
                Point2::new(x, 2.0),
                Point2::new(x + 1.0, 2.0),
                Point2::new(x + 1.0, 3.0),
                Point2::new(x, 3.0),
            ],
            height: 9.0,
        };
        pr.chimneys.push(sq(4.0));
        pr.chimneys.push(sq(40.0));
        let added = transform_part(&mut pr, 0, PlanMap::Move { dx: 20.0, dy: 0.0 }, 2);
        assert_eq!(added, vec![1, 2]);
        assert_eq!(pr.parts[1].name, "A (2)");
        assert_eq!(pr.parts[2].name, "A (3)");
        assert_eq!(pr.parts[2].edges[0].start, Point2::new(40.0, 0.0));
        assert_eq!(pr.chimneys.len(), 4);
        assert_eq!(pr.chimneys[3].corners[0], Point2::new(44.0, 2.0));
    }

    #[test]
    fn moves_a_wall_outward_and_stretches_its_neighbours() {
        let mut p = part();
        assert!(offset_wall(&mut p, 0, 1.0));
        let starts: Vec<_> = p.edges.iter().map(|e| (e.start.x, e.start.y)).collect();
        assert_eq!(
            starts,
            vec![(0.0, -1.0), (10.0, -1.0), (10.0, 6.0), (0.0, 6.0)]
        );
        assert!(offset_wall(&mut p, 1, -2.0));
        assert_eq!(p.edges[1].start, Point2::new(8.0, -1.0));
        assert_eq!(p.edges[2].start, Point2::new(8.0, 6.0));
    }

    /// 12 × 8 gable (eaves south and north at 30°, gables east and west)
    /// with a 0.78 × 1.18 window at (2, 1) on the south face.
    fn gable_with_window() -> Project {
        let mut p = Project::new("G");
        p.parts.push(RoofPart {
            height: None,
            name: "G".into(),
            edges: vec![
                wall(0.0, 0.0, 30.0),
                wall(12.0, 0.0, 90.0),
                wall(12.0, 8.0, 30.0),
                wall(0.0, 8.0, 90.0),
            ],
        });
        p.windows.push(RoofWindow {
            x: 2.0,
            y: 1.0,
            width: 0.78,
            height: 1.18,
        });
        p
    }

    /// The window's plan outline as the editor draws it on the calculated roof.
    fn drawn(p: &Project) -> Vec<Point2> {
        let bare = crate::edit::position::bare_roof(p);
        crate::openings::window_outline(&bare, &p.windows[0])
    }

    /// Whether `a` and `b` hold the same points (in any order), to 2 mm.
    fn same_points(a: &[Point2], b: &[Point2]) -> bool {
        a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| p.approx_eq(*q, 2e-3)))
    }

    /// Toolbar check C1: a window mirrored with its building covers the
    /// mirror image of where it was, the same distance from the mirrored
    /// wall: about x = 13 its extent 2..2.78 becomes 23.22..24.
    #[test]
    fn a_mirrored_window_covers_the_mirror_image_of_its_extent() {
        let mut p = gable_with_window();
        let before = drawn(&p);
        let m = PlanMap::Mirror {
            centre: Point2::new(13.0, 0.0),
            deg: 90.0,
        };
        transform_part(&mut p, 0, m, 0);
        assert_eq!((p.windows[0].x, p.windows[0].y), (23.22, 1.0));
        let want: Vec<Point2> = before.iter().map(|q| m.apply(*q)).collect();
        assert!(
            same_points(&drawn(&p), &want),
            "{:?} vs {want:?}",
            drawn(&p)
        );
    }

    /// C1 about a slanted axis (the diagonal y = x): the south face
    /// becomes the west face, whose eave runs south, so the window's start
    /// corner is the image of its far lower corner (2.78, 1).
    #[test]
    fn a_window_mirrored_about_a_slanted_axis_keeps_its_place_on_the_face() {
        let mut p = gable_with_window();
        let before = drawn(&p);
        let m = PlanMap::Mirror {
            centre: Point2::new(0.0, 0.0),
            deg: 45.0,
        };
        transform_part(&mut p, 0, m, 0);
        assert_eq!((p.windows[0].x, p.windows[0].y), (1.0, 2.78));
        let want: Vec<Point2> = before.iter().map(|q| m.apply(*q)).collect();
        assert!(
            same_points(&drawn(&p), &want),
            "{:?} vs {want:?}",
            drawn(&p)
        );
    }

    /// C1: a mirrored copy (one flip) and two copies (the second mirrored
    /// back) put each window on the image of the original's extent.
    #[test]
    fn mirrored_copies_of_a_window_cover_the_images_of_its_extent() {
        let mut p = gable_with_window();
        let before = drawn(&p);
        let m = PlanMap::Mirror {
            centre: Point2::new(13.0, 0.0),
            deg: 90.0,
        };
        transform_part(&mut p, 0, m, 2);
        assert_eq!((p.windows[1].x, p.windows[1].y), (23.22, 1.0));
        assert_eq!((p.windows[2].x, p.windows[2].y), (2.0, 1.0));
        let mut one = p.clone();
        one.windows = vec![p.windows[1].clone()];
        one.parts = vec![p.parts[1].clone()];
        let want: Vec<Point2> = before.iter().map(|q| m.apply(*q)).collect();
        assert!(same_points(&drawn(&one), &want));
    }

    /// C1 for a turn: the window's corner turns with the roof and the
    /// window covers the turned extent.
    #[test]
    fn a_turned_window_covers_the_turned_extent() {
        let mut p = gable_with_window();
        let before = drawn(&p);
        let m = PlanMap::Rotate {
            centre: Point2::new(0.0, 0.0),
            deg: 90.0,
        };
        transform_part(&mut p, 0, m, 0);
        assert_eq!((p.windows[0].x, p.windows[0].y), (-1.0, 2.0));
        let want: Vec<Point2> = before.iter().map(|q| m.apply(*q)).collect();
        assert!(
            same_points(&drawn(&p), &want),
            "{:?} vs {want:?}",
            drawn(&p)
        );
    }

    /// C1 for a single window mirrored on its own (MCP `transform_items`)
    /// onto the mirror image of its face: the same extent rule.
    #[test]
    fn a_window_mirrored_alone_covers_the_mirror_image_of_its_extent() {
        let mut p = gable_with_window();
        let before = drawn(&p);
        // The axis x = 6 is the roof's own mirror line: the window lands
        // on the same face, mirrored.
        let m = PlanMap::Mirror {
            centre: Point2::new(6.0, 0.0),
            deg: 90.0,
        };
        let it = ItemRef {
            kind: ItemKind::Window,
            index: 0,
        };
        transform_items(&mut p, &[it], m, 0).unwrap();
        assert_eq!((p.windows[0].x, p.windows[0].y), (9.22, 1.0));
        let want: Vec<Point2> = before.iter().map(|q| m.apply(*q)).collect();
        assert!(
            same_points(&drawn(&p), &want),
            "{:?} vs {want:?}",
            drawn(&p)
        );
    }

    /// C1: every other object on a building is mirrored about a slanted
    /// axis point by point, its outline kept counter-clockwise where it
    /// was, and a dormer keeps its host wall, ends swapped as the
    /// building's walls are reversed.
    #[test]
    fn a_slanted_mirror_maps_every_object_of_the_building() {
        let mut p = with_items();
        p.roof_openings.push(p.chimneys[0].clone());
        p.roof_openings[0].height = 0.0;
        p.manual_lines.push(ManualLine {
            a: [1.0, 1.0, 3.5],
            b: [4.0, 2.0, 4.0],
            code: "M".into(),
            length: None,
            label: "l".into(),
        });
        p.manual_faces.push(ManualFace {
            points: vec![
                Point2::new(6.0, 2.0),
                Point2::new(8.0, 2.0),
                Point2::new(8.0, 4.0),
            ],
            pitch_deg: 30.0,
            label: "f".into(),
        });
        let mut d = crate::edit::dormers::build_dormer(&crate::edit::dormers::default_params(
            crate::edit::dormers::DormerKind::Gable,
            Point2::new(6.0, 0.5),
            0.0,
            4.0,
        ));
        d.host_wall = Some([Point2::new(0.0, 0.0), Point2::new(10.0, 0.0)]);
        p.dormers.push(d);
        let mut tower = crate::tower::Tower::pyramid(Point2::new(7.0, 4.0), 1.0, 8.0, 1.0);
        tower.rotation_deg = 10.0;
        p.towers.push(tower);
        let before = p.clone();
        let m = PlanMap::Mirror {
            centre: Point2::new(1.0, -2.0),
            deg: 30.0,
        };
        transform_part(&mut p, 0, m, 0);
        let img = |v: &[Point2]| v.iter().map(|q| m.apply(*q)).collect::<Vec<_>>();
        let ccw = |v: &[Point2]| signed_area(v) > 0.0;
        for (a, b) in [
            (&before.chimneys[0].corners, &p.chimneys[0].corners),
            (
                &before.roof_openings[0].corners,
                &p.roof_openings[0].corners,
            ),
            (&before.manual_faces[0].points, &p.manual_faces[0].points),
        ] {
            assert!(same_points(&img(a), b));
            assert_eq!(ccw(a), ccw(b));
        }
        let (la, lb) = (&before.manual_lines[0], &p.manual_lines[0]);
        let a2 = m.apply(Point2::new(la.a[0], la.a[1]));
        assert_eq!([lb.a[0], lb.a[1], lb.a[2]], [a2.x, a2.y, 3.5]);
        assert_eq!(p.towers[0].center, m.apply(Point2::new(7.0, 4.0)));
        // A mirror at 30° turns a direction a into 60° - a.
        assert_eq!(p.towers[0].rotation_deg, 50.0);
        let host = p.dormers[0].host_wall.expect("host wall kept");
        let walls = walls(&p.parts[0]);
        assert!(
            walls.iter().any(|w| w.0 == host[0] && w.1 == host[1]),
            "{host:?} is no wall of {walls:?}"
        );
        let front = |d: &Dormer| {
            d.edges
                .iter()
                .map(|e| e.start)
                .chain([d.end])
                .collect::<Vec<_>>()
        };
        assert!(same_points(
            &img(&front(&before.dormers[0])),
            &front(&p.dormers[0])
        ));
    }

    /// Toolbar check C6: a mirror writes no `-0.0` (the answers showed
    /// "-0.0", the editor "-0").
    #[test]
    fn a_mirror_writes_no_negative_zero() {
        let mut p = with_items();
        transform_part(
            &mut p,
            0,
            PlanMap::Mirror {
                centre: Point2::new(13.0, 0.0),
                deg: 90.0,
            },
            1,
        );
        let text = serde_json::to_string(&p).unwrap();
        assert!(!text.contains("-0.0"), "{text}");
        let zero = p.parts[1].edges.iter().find(|e| e.start.y == 0.0).unwrap();
        assert!(zero.start.y.is_sign_positive());
    }

    /// A rectangle 12 × 8 with walls of the given pitches (south, east,
    /// north, west; 90° a gable), eave 3 m, overhang `overhang`.
    fn rect(pitches: [f64; 4], overhang: f64) -> RoofPart {
        let w = |x: f64, y: f64, p: f64| plain_edge(Point2::new(x, y), p, 3.0, overhang);
        RoofPart {
            height: None,
            name: "G".into(),
            edges: vec![
                w(0.0, 0.0, pitches[0]),
                w(12.0, 0.0, pitches[1]),
                w(12.0, 8.0, pitches[2]),
                w(0.0, 8.0, pitches[3]),
            ],
        }
    }

    fn job(part: RoofPart, windows: &[(f64, f64, f64, f64)]) -> Project {
        let mut p = Project::new("W");
        p.parts.push(part);
        p.windows = windows
            .iter()
            .map(|&(x, y, width, height)| RoofWindow {
                x,
                y,
                width,
                height,
            })
            .collect();
        p
    }

    fn roof_area(p: &Project) -> f64 {
        crate::commands::calc(p).unwrap()["totals"]["roof_area"]
            .as_f64()
            .unwrap()
    }

    fn drawn_at(p: &Project, i: usize) -> Vec<Point2> {
        let bare = crate::edit::position::bare_roof(p);
        crate::openings::window_outline(&bare, &p.windows[i])
    }

    /// Mirrors part 0 of `p` with `m` and checks each window's drawn
    /// outline against the image of the old one, the roof area, and that a
    /// second mirror gives the job back.
    fn mirrors_onto_its_image_and_back(p: &Project, m: PlanMap, what: &str) {
        let mut q = p.clone();
        transform_part(&mut q, 0, m, 0);
        for i in 0..p.windows.len() {
            let want: Vec<Point2> = drawn_at(p, i).iter().map(|c| m.apply(*c)).collect();
            let got = drawn_at(&q, i);
            assert!(
                same_points(&got, &want),
                "{what}: window {i} {:?}\n drawn {got:?}\n want  {want:?}",
                q.windows[i]
            );
        }
        let (a, b) = (roof_area(p), roof_area(&q));
        assert!((a - b).abs() < 1e-3, "{what}: area {a} -> {b}");
        transform_part(&mut q, 0, m, 0);
        assert_eq!(q.windows, p.windows, "{what}: two mirrors");
        assert_eq!(q.chimneys, p.chimneys, "{what}: two mirrors");
        assert_eq!(q.roof_openings, p.roof_openings, "{what}: two mirrors");
    }

    /// Test review TEST-002: a window on the north face, whose eave runs
    /// towards -x, mirrored with its building onto the image of its outline.
    #[test]
    fn a_window_on_the_north_face_mirrored_with_its_building() {
        let p = job(
            rect([30.0, 90.0, 30.0, 90.0], 0.5),
            &[(10.0, 7.0, 0.78, 1.18)],
        );
        let m = PlanMap::Mirror {
            centre: Point2::new(13.0, 0.0),
            deg: 90.0,
        };
        mirrors_onto_its_image_and_back(&p, m, "north face, axis x = 13");
    }

    /// TEST-002: a window on the east hip face (its eave runs towards +y),
    /// about a level and a slanted axis.
    #[test]
    fn a_window_on_a_hip_end_mirrored_with_its_building() {
        let p = job(
            rect([30.0, 30.0, 30.0, 30.0], 0.5),
            &[(11.0, 3.5, 0.78, 1.18)],
        );
        for (m, what) in [
            (
                PlanMap::Mirror {
                    centre: Point2::new(0.0, 9.0),
                    deg: 0.0,
                },
                "east hip face, axis y = 9",
            ),
            (
                PlanMap::Mirror {
                    centre: Point2::new(1.0, -2.0),
                    deg: 30.0,
                },
                "east hip face, slanted axis",
            ),
        ] {
            let mut q = p.clone();
            let before = drawn_at(&p, 0);
            transform_part(&mut q, 0, m, 0);
            let want: Vec<Point2> = before.iter().map(|c| m.apply(*c)).collect();
            let got = drawn_at(&q, 0);
            assert!(same_points(&got, &want), "{what}: {got:?} vs {want:?}");
        }
    }

    /// TEST-002: a window on the north face mirrored alone
    /// (`transform_items`) about the roof's own mirror line.
    #[test]
    fn a_window_on_the_north_face_mirrored_alone() {
        let mut p = job(
            rect([30.0, 90.0, 30.0, 90.0], 0.5),
            &[(10.0, 7.0, 0.78, 1.18)],
        );
        let before = drawn_at(&p, 0);
        let m = PlanMap::Mirror {
            centre: Point2::new(6.0, 0.0),
            deg: 90.0,
        };
        let it = ItemRef {
            kind: ItemKind::Window,
            index: 0,
        };
        transform_items(&mut p, &[it], m, 0).unwrap();
        let want: Vec<Point2> = before.iter().map(|q| m.apply(*q)).collect();
        let got = drawn_at(&p, 0);
        assert!(same_points(&got, &want), "{got:?} vs {want:?}");
    }

    /// The math review's W_verge: a 12 × 8 gable, a window on the north
    /// face reaching 0.22 m over the west wall line into the overhang.
    fn w_verge() -> Project {
        job(
            rect([40.0, 90.0, 40.0, 90.0], 0.5),
            &[(0.3, 7.5, 0.52, 1.06)],
        )
    }

    /// Math review MATH-001: the window that reaches over a wall line
    /// follows its building through any number of mirrors (its mirrored
    /// anchor lies outside the walls, in the overhang).
    #[test]
    fn a_window_over_a_wall_line_follows_its_building_through_two_mirrors() {
        let m = PlanMap::Mirror {
            centre: Point2::new(6.0, 4.0),
            deg: 90.0,
        };
        mirrors_onto_its_image_and_back(&w_verge(), m, "W_verge");
        let mut p = w_verge();
        transform_part(&mut p, 0, m, 0);
        assert_eq!((p.windows[0].x, p.windows[0].y), (12.22, 7.5));
    }

    /// MATH-001: after a mirror the window outside the walls goes with
    /// its building in a move, a turn, a copy and a delete alike: one rule.
    #[test]
    fn every_edit_of_a_building_takes_the_same_windows() {
        let mut p = w_verge();
        let mirror = PlanMap::Mirror {
            centre: Point2::new(6.0, 4.0),
            deg: 90.0,
        };
        transform_part(&mut p, 0, mirror, 0);
        let mut moved = p.clone();
        transform_part(&mut moved, 0, PlanMap::Move { dx: 20.0, dy: 0.0 }, 0);
        assert_eq!((moved.windows[0].x, moved.windows[0].y), (32.22, 7.5));
        let mut turned = p.clone();
        let half = PlanMap::Rotate {
            centre: Point2::new(6.0, 4.0),
            deg: 180.0,
        };
        transform_part(&mut turned, 0, half, 0);
        assert_eq!(
            (turned.windows[0].x, turned.windows[0].y),
            (-0.22, 0.5),
            "turned with the building"
        );
        let mut copied = p.clone();
        transform_part(&mut copied, 0, PlanMap::Move { dx: 20.0, dy: 0.0 }, 1);
        assert_eq!(copied.windows.len(), 2);
        assert_eq!(removed_by_delete(&p, &[0]).unwrap().windows, vec![0]);
    }

    /// Math review MATH-002 (G_flat_window): on a flat roof a mirror gives
    /// the exact mirror image of the window's level outline, about either
    /// axis, and a second mirror gives it back.
    #[test]
    fn a_window_on_a_flat_roof_is_mirrored_onto_its_image() {
        let mut p = job(
            rect([30.0, 90.0, 30.0, 90.0], 0.0),
            &[(2.0, 1.0, 0.78, 1.18)],
        );
        p.flat_roof = true;
        for (deg, want) in [(0.0, (2.0, 5.82)), (90.0, (9.22, 1.0))] {
            let m = PlanMap::Mirror {
                centre: Point2::new(6.0, 4.0),
                deg,
            };
            let mut q = p.clone();
            transform_part(&mut q, 0, m, 0);
            assert_eq!((q.windows[0].x, q.windows[0].y), want, "axis {deg}°");
            mirrors_onto_its_image_and_back(&p, m, &format!("flat, axis {deg}°"));
        }
    }

    /// The math review's L_objects: an L-shaped hip roof with a valley, a
    /// chimney, a roof opening and windows on a hip face and on the wing.
    /// (Its window across a hip, MATH-003, is left out: a window is placed
    /// by its corner on one face, so the mirror image of one drawn across a
    /// roof line has no anchor on the image of that face.)
    #[test]
    fn an_l_shaped_roof_with_objects_mirrors_onto_its_image_and_back() {
        let w = |x: f64, y: f64| plain_edge(Point2::new(x, y), 35.0, 3.0, 0.5);
        let part = RoofPart {
            height: None,
            name: "L".into(),
            edges: vec![
                w(0.0, 0.0),
                w(12.0, 0.0),
                w(12.0, 5.0),
                w(6.0, 5.0),
                w(6.0, 11.0),
                w(0.0, 11.0),
            ],
        };
        let mut p = job(part, &[(8.0, 0.6, 0.78, 1.18), (1.0, 6.0, 0.78, 1.18)]);
        let sq = |x: f64, y: f64, height: f64| Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + 0.6, y),
                Point2::new(x + 0.6, round_to(y + 0.6, 3)),
                Point2::new(x, round_to(y + 0.6, 3)),
            ],
            height,
        };
        p.chimneys.push(sq(2.0, 7.0, 6.0));
        p.roof_openings.push(sq(9.0, 3.2, 0.0));
        for deg in [0.0, 90.0, 45.0] {
            let m = PlanMap::Mirror {
                centre: Point2::new(6.0, 5.5),
                deg,
            };
            mirrors_onto_its_image_and_back(&p, m, &format!("L, axis {deg}°"));
        }
    }

    /// Test review TEST-006: a mirror writes no `-0.0` into a direction
    /// marker or a tower's turn either.
    #[test]
    fn a_mirror_writes_no_negative_zero_angle() {
        let mut p = with_items();
        p.parts[0].edges[0].direction_rad = Some(0.0);
        let mut tower = crate::tower::Tower::pyramid(Point2::new(5.0, 3.0), 1.0, 8.0, 1.0);
        tower.rotation_deg = 0.0;
        p.towers.push(tower);
        // About the x axis a direction 0 maps to -0.
        transform_part(
            &mut p,
            0,
            PlanMap::Mirror {
                centre: Point2::new(0.0, 3.0),
                deg: 0.0,
            },
            0,
        );
        assert!(p.towers[0].rotation_deg.is_sign_positive());
        assert_eq!(p.towers[0].rotation_deg, 0.0);
        for e in &p.parts[0].edges {
            if let Some(d) = e.direction_rad {
                assert!(d.is_sign_positive(), "{d}");
            }
        }
        assert!(norm_angle(-0.0).is_sign_positive());
        assert!(norm_angle(-TAU).is_sign_positive());
    }

    /// A 35° hip building with walls from (x0, y0) to (x1, y1).
    fn hip_at(x0: f64, y0: f64, x1: f64, y1: f64, overhang: f64) -> RoofPart {
        let w = |x: f64, y: f64| plain_edge(Point2::new(x, y), 35.0, 3.0, overhang);
        RoofPart {
            height: None,
            name: "H".into(),
            edges: vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)],
        }
    }

    fn square(x: f64, y: f64, side: f64, height: f64) -> Chimney {
        Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + side, y),
                Point2::new(x + side, y + side),
                Point2::new(x, y + side),
            ],
            height,
        }
    }

    fn window_at(x: f64, y: f64, width: f64, height: f64) -> RoofWindow {
        RoofWindow {
            x,
            y,
            width,
            height,
        }
    }

    /// Review fix80 MATH-001 K_overhang: a hip 12 x 8 with a 0.5 m overhang
    /// and a chimney, an opening and a window in its eave overhang; a
    /// second building 18 m away.
    fn k_overhang() -> Project {
        let mut p = Project::new("K");
        p.parts = vec![
            hip_at(0.0, 0.0, 12.0, 8.0, 0.5),
            hip_at(30.0, 0.0, 40.0, 6.0, 0.5),
        ];
        p.chimneys = vec![square(7.0, -0.45, 0.3, 6.0), square(3.0, 2.0, 0.6, 6.0)];
        p.windows = vec![
            window_at(9.0, -0.4, 0.5, 0.3),
            window_at(2.0, 1.0, 0.78, 1.18),
        ];
        p.roof_openings = vec![square(4.0, -0.45, 0.3, 0.0)];
        p
    }

    /// MATH-001 J_joined: a wing (part 1) overlapping the house (part 0);
    /// a chimney and a window on the same face of the wing, inside the
    /// house's walls too.
    fn j_joined() -> Project {
        let mut p = Project::new("J");
        p.parts = vec![
            hip_at(0.0, 0.0, 12.0, 8.0, 0.5),
            hip_at(8.0, -5.0, 13.0, 3.0, 0.5),
        ];
        p.chimneys = vec![
            square(3.0, 2.0, 0.6, 6.0),
            square(10.0, -3.0, 0.6, 6.0),
            square(10.2, 0.4, 0.6, 6.0),
        ];
        p.windows = vec![
            window_at(2.0, 1.0, 0.78, 1.18),
            window_at(8.6, -3.0, 0.78, 1.18),
            window_at(11.0, 1.0, 0.78, 1.18),
        ];
        p.roof_openings = vec![square(5.0, 5.5, 0.6, 0.0), square(11.5, -1.5, 0.6, 0.0)];
        p
    }

    /// MATH-001 I_inside: a small building inside a big one, objects on
    /// both and a tower inside both outlines.
    fn i_inside() -> Project {
        let mut p = Project::new("I");
        p.parts = vec![
            hip_at(0.0, 0.0, 20.0, 12.0, 0.5),
            hip_at(6.0, 4.0, 10.0, 8.0, 0.5),
        ];
        p.chimneys = vec![
            square(7.7, 4.6, 0.3, 9.0),
            square(2.0, 2.0, 0.3, 6.0),
            square(15.0, 5.0, 0.3, 6.0),
        ];
        p.windows = vec![
            window_at(7.0, 4.3, 0.5, 0.5),
            window_at(14.0, 1.0, 0.78, 1.18),
        ];
        p.roof_openings = vec![square(8.5, 6.8, 0.3, 0.0)];
        p.towers = vec![
            crate::tower::Tower::pyramid(Point2::new(8.0, 6.0), 0.5, 12.0, 1.0),
            crate::tower::Tower::pyramid(Point2::new(16.0, 9.0), 0.5, 9.0, 1.0),
        ];
        p
    }

    /// The indices per kind whose position differs between `a` and `b`.
    fn moved_between(a: &Project, b: &Project) -> Removal {
        fn changed<T>(a: &[T], b: &[T], at: impl Fn(&T) -> Point2) -> Vec<usize> {
            (0..a.len().min(b.len()))
                .filter(|&i| at(&a[i]) != at(&b[i]))
                .collect()
        }
        Removal {
            towers: changed(&a.towers, &b.towers, |t| t.center),
            dormers: changed(&a.dormers, &b.dormers, |d| d.edges[0].start),
            chimneys: changed(&a.chimneys, &b.chimneys, |c| c.corners[0]),
            windows: changed(&a.windows, &b.windows, |w| Point2::new(w.x, w.y)),
            roof_openings: changed(&a.roof_openings, &b.roof_openings, |c| c.corners[0]),
        }
    }

    fn counts(p: &Project) -> [usize; 5] {
        [
            p.towers.len(),
            p.dormers.len(),
            p.chimneys.len(),
            p.windows.len(),
            p.roof_openings.len(),
        ]
    }

    /// Review fix80 MATH-001: a move, turn, mirror and copy of a building
    /// take exactly what deleting it removes, for every kind of object,
    /// and no object goes with two buildings.
    #[test]
    fn every_edit_of_a_building_takes_what_its_delete_removes() {
        let far = Point2::new(-50.0, -50.0);
        let maps = [
            PlanMap::Move { dx: 0.0, dy: -20.0 },
            PlanMap::Rotate {
                centre: far,
                deg: 90.0,
            },
            PlanMap::Mirror {
                centre: far,
                deg: 90.0,
            },
        ];
        for (name, p) in [("K", k_overhang()), ("J", j_joined()), ("I", i_inside())] {
            let mut taken = Vec::new();
            for pi in 0..p.parts.len() {
                let removed = removed_by_delete(&p, &[pi]).unwrap();
                for m in maps {
                    let mut q = p.clone();
                    transform_part(&mut q, pi, m, 0);
                    assert_eq!(moved_between(&p, &q), removed, "{name} part {pi} {m:?}");
                }
                let mut q = p.clone();
                transform_part(&mut q, pi, maps[0], 2);
                let (before, after) = (counts(&p), counts(&q));
                let r = &removed;
                let added = [
                    r.towers.len(),
                    r.dormers.len(),
                    r.chimneys.len(),
                    r.windows.len(),
                    r.roof_openings.len(),
                ];
                for k in 0..5 {
                    assert_eq!(
                        after[k],
                        before[k] + 2 * added[k],
                        "{name} part {pi} copies"
                    );
                }
                taken.push(removed);
            }
            let both = |f: fn(&Removal) -> &Vec<usize>| {
                f(&taken[0])
                    .iter()
                    .filter(|i| f(&taken[1]).contains(i))
                    .count()
            };
            assert_eq!(both(|r| &r.towers), 0, "{name}");
            assert_eq!(both(|r| &r.dormers), 0, "{name}");
            assert_eq!(both(|r| &r.chimneys), 0, "{name}");
            assert_eq!(both(|r| &r.windows), 0, "{name}");
            assert_eq!(both(|r| &r.roof_openings), 0, "{name}");
        }
        // The overhang's chimney, opening and window go with their building.
        let r = removed_by_delete(&k_overhang(), &[0]).unwrap();
        assert_eq!(
            (r.chimneys, r.roof_openings, r.windows),
            (vec![0, 1], vec![0], vec![0, 1])
        );
        // The wing's chimney and window stay when the house moves.
        let r = removed_by_delete(&j_joined(), &[0]).unwrap();
        assert!(!r.chimneys.contains(&2) && !r.windows.contains(&2), "{r:?}");
        // The tower inside both buildings goes with neither.
        let p = i_inside();
        assert!(!removed_by_delete(&p, &[0]).unwrap().towers.contains(&0));
        assert!(!removed_by_delete(&p, &[1]).unwrap().towers.contains(&0));
        assert_eq!(removed_by_delete(&p, &[0, 1]).unwrap().towers, vec![0, 1]);
    }

    /// Review fix80 MATH-002 P_planwin: with no roof a window is judged by
    /// its corner, so the plan never gives a building a window that stands
    /// on its neighbour's roof (here on the east face of building 0, its
    /// level rectangle reaching over building 1's walls).
    #[test]
    fn a_window_judged_by_the_plan_goes_by_its_corner() {
        let mut p = Project::new("P");
        let mut b = hip_at(12.6, 0.0, 20.0, 8.0, 0.0);
        b.name = "B".into();
        p.parts = vec![hip_at(0.0, 0.0, 12.0, 8.0, 0.5), b];
        p.chimneys = vec![square(15.0, 2.0, 0.6, 6.0)];
        p.windows = vec![
            window_at(12.3, 3.0, 0.78, 1.18),
            window_at(2.0, 1.0, 0.78, 1.18),
        ];
        let bare = super::super::position::bare_roof(&p);
        for pi in 0..2 {
            let (calc, calc_plan) = removal_judged(&p, &[pi], &bare).unwrap();
            let (plan, by_plan) = removal_judged(&p, &[pi], &[]).unwrap();
            assert!(!calc_plan && by_plan);
            assert_eq!(plan.windows, calc.windows, "part {pi}");
            assert!(plan.chimneys.iter().all(|c| calc.chimneys.contains(c)));
        }
        assert_eq!(removal_judged(&p, &[0], &[]).unwrap().0.windows, vec![0, 1]);
        let mut moved = p.clone();
        transform_part_judged(&mut moved, 1, PlanMap::Move { dx: 30.0, dy: 0.0 }, 0, &[]);
        assert_eq!((moved.windows[0].x, moved.windows[0].y), (12.3, 3.0));
    }

    /// Review fix80 "To check": a roof that fails for another reason than
    /// the bound (an all-gable building) leaves its objects to the plan,
    /// and the flag says so; a whole roof does not set it.
    #[test]
    fn objects_on_a_roof_that_fails_are_judged_by_the_plan_and_flagged() {
        let mut p = Project::new("X");
        let mut gables = hip_at(30.0, 0.0, 40.0, 6.0, 0.5);
        for e in &mut gables.edges {
            e.pitch_deg = 90.0;
        }
        p.parts = vec![hip_at(0.0, 0.0, 12.0, 8.0, 0.5), gables];
        p.chimneys = vec![square(3.0, 2.0, 0.6, 6.0), square(33.0, 2.0, 0.6, 6.0)];
        p.windows = vec![
            window_at(2.0, 1.0, 0.78, 1.18),
            window_at(34.0, 1.0, 0.78, 1.18),
        ];
        p.roof_openings = vec![square(36.0, 3.0, 0.3, 0.0)];
        let bare = super::super::position::bare_roof(&p);
        let (r, by_plan) = removal_judged(&p, &[1], &bare).unwrap();
        assert!(by_plan, "{r:?}");
        assert_eq!(
            (r.chimneys, r.windows, r.roof_openings),
            (vec![1], vec![1], vec![0])
        );
        let (r, _) = removal_judged(&p, &[0], &bare).unwrap();
        assert_eq!((r.chimneys, r.windows), (vec![0], vec![0]));
        let mut q = p.clone();
        let (_, moved_by_plan) =
            transform_part_judged(&mut q, 1, PlanMap::Move { dx: 5.0, dy: 0.0 }, 0, &bare);
        assert!(moved_by_plan);
        let whole = k_overhang();
        let bare = super::super::position::bare_roof(&whole);
        assert!(!removal_judged(&whole, &[0], &bare).unwrap().1);
    }

    /// Review fix80 MATH-003: a replacing building keeps its typed wall
    /// lengths when the old one is off the millimetre grid.
    #[test]
    fn a_replacing_building_keeps_its_typed_lengths() {
        let mut old = hip_at(0.0, 0.0, 12.0, 8.0, 0.5);
        for e in &mut old.edges {
            e.start.x += 9.9995;
            e.start.y += 1.0005;
        }
        let mut new = hip_at(0.0, 0.0, 8.0, 5.0, 0.5);
        put_in_place_of(&mut new, &old);
        let c: Vec<Point2> = new.edges.iter().map(|e| e.start).collect();
        let len = |a: Point2, b: Point2| round_to(a.distance(b), 9);
        assert_eq!(len(c[0], c[1]), 8.0, "{c:?}");
        assert_eq!(len(c[1], c[2]), 5.0, "{c:?}");
        assert_eq!(len(c[2], c[3]), 8.0, "{c:?}");
        assert!((c[0].x - 9.9995).abs() < 1e-3 && (c[0].y - 1.0005).abs() < 1e-3);
    }

    #[test]
    fn builds_a_regular_polygon_with_the_given_side() {
        let pts = regular_polygon(Point2::new(0.0, 0.0), 6, 4.0, 0.0);
        assert_eq!(pts.len(), 6);
        for i in 0..6 {
            assert!((pts[i].distance(pts[(i + 1) % 6]) - 4.0).abs() < 0.01);
        }
        assert!((pts[0].y - pts[1].y).abs() < 1e-6);
        assert!(pts[1].x > pts[0].x);
    }
}
