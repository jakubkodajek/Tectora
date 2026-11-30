//! The project as DACAD's RD2, the core's input: the walls of every part,
//! its holes and its dormers, and where each part went ([`Rd2Map`]).

use std::fmt::Write as _;

use crate::coresol::num::put_f;
use crate::geom::Point2;
use crate::model::{EdgeDef, Project};

/// Where each part of the project went in the RD2.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rd2Map {
    pub parts: Vec<PartMap>,
    /// The dormers written to the RD2.
    pub dormers: Vec<DormerMap>,
}

/// The RD2 model of a part and the wall number of each of its edges.
#[derive(Debug, Clone, PartialEq)]
pub struct PartMap {
    pub model: i32,
    pub walls: Vec<i32>,
}

/// The RD2 models of a dormer (`T`/`G` and `t`/`g` records share the
/// number) and the wall number of each of its edges.
#[derive(Debug, Clone, PartialEq)]
pub struct DormerMap {
    /// Index into the project's dormers.
    pub dormer: usize,
    pub model: i32,
    /// The part the dormer sits on: its faces belong to that part.
    pub part: usize,
    pub walls: Vec<i32>,
}

impl Rd2Map {
    /// The part and edge index of a wall. A dormer's walls give the part it
    /// sits on and [`usize::MAX`] for the edge.
    pub fn find(&self, model: i32, wall: i32) -> Option<(usize, usize)> {
        if let Some(pi) = self.parts.iter().position(|p| p.model == model) {
            let ei = self.parts[pi].walls.iter().position(|&w| w == wall)?;
            return Some((pi, ei));
        }
        self.dormers
            .iter()
            .find(|d| d.model == model)
            .map(|d| (d.part, usize::MAX))
    }

    /// The project's dormer and its edge index for a dormer wall.
    pub fn dormer_wall(&self, model: i32, wall: i32) -> Option<(usize, usize)> {
        let d = self.dormers.iter().find(|d| d.model == model)?;
        let ei = d.walls.iter().position(|&w| w == wall)?;
        Some((d.dormer, ei))
    }
}

/// The main-roof wall a dormer sits on, as DACAD writes it into the
/// dormer's `T` record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DormerHost {
    pub part: usize,
    pub edge: usize,
}

/// Whether DACAD joins the roofs of this project in its Modellverschnitt:
/// it does for two or more roofs, dormers not counted.
pub fn applies(project: &Project) -> bool {
    project.parts.len() >= 2
}

/// The RD2 text of the project's roofs and holes, and where each part
/// went, without dormers (see [`write_rd2_with`]).
pub fn write_rd2(project: &Project) -> (String, Rd2Map) {
    write_rd2_with(project, &[])
}

/// The RD2 text of the project's roofs, dormers and holes, and where each
/// part went. Parts are models 1, 2, ... in project order, the dormers
/// with a host in `hosts` (by dormer index) follow; models are written
/// from the highest number down (DACAD's core reads its models in
/// reverse). A part or dormer imported from DACAD lists its walls as
/// recorded, in file order with their own numbers, lengths and
/// directions; others get the next free numbers and their edges as they
/// are. The parts must be counter-clockwise (see
/// [`RoofPart::normalize_ccw`](crate::model::RoofPart::normalize_ccw)).
///
/// A dormer is written as DACAD writes it (captured RD2s of TRAING01,
/// E008, 92091101 and the s1/s2 mass sets): a `T` wall, the host roof
/// plane as a wall through the dormer's front, followed by the dormer's
/// walls as `G` walls; then the same as `t`/`g` walls, where every wall is
/// a cheek (`D -1`, vertical, at the height of the host plane) with the
/// wall's own sloped plane as `K 0`, its eave moved onto the wall line.
pub fn write_rd2_with(project: &Project, hosts: &[Option<DormerHost>]) -> (String, Rd2Map) {
    let mut map = Rd2Map::default();
    let written: Vec<(usize, DormerHost)> = project
        .dormers
        .iter()
        .enumerate()
        .filter_map(|(di, _)| hosts.get(di).copied().flatten().map(|h| (di, h)))
        .filter(|(_, h)| {
            project
                .parts
                .get(h.part)
                .is_some_and(|p| h.edge < p.edges.len())
        })
        .collect();
    let mut no = project
        .parts
        .iter()
        .map(|p| p.edges.as_slice())
        .chain(
            written
                .iter()
                .map(|&(di, _)| project.dormers[di].edges.as_slice()),
        )
        .filter(|e| sourced(e))
        .flat_map(|e| {
            e.iter()
                .filter_map(|e| e.source.as_ref().map(|s| s.id as i32))
        })
        .max()
        .unwrap_or(0);
    let mut numbers = |edges: &[EdgeDef]| -> Vec<i32> {
        edges
            .iter()
            .map(|e| match &e.source {
                Some(s) if sourced(edges) => s.id as i32,
                _ => {
                    no += 1;
                    no
                }
            })
            .collect()
    };
    // Model numbers: DACAD's roof numbers when every roof and dormer was
    // imported from DACAD with a roof number of its own, else 1, 2, ...
    let roof_no = |edges: &[EdgeDef]| {
        sourced(edges)
            .then(|| {
                edges
                    .first()
                    .and_then(|e| e.source.as_ref())
                    .map(|s| s.roof as i32)
            })
            .flatten()
    };
    let mut models: Vec<Option<i32>> = project
        .parts
        .iter()
        .map(|p| roof_no(&p.edges))
        .chain(
            written
                .iter()
                .map(|&(di, _)| roof_no(&project.dormers[di].edges)),
        )
        .collect();
    let mut seen = std::collections::HashSet::new();
    if !models
        .iter()
        .all(|m| m.is_some_and(|m| m > 0 && seen.insert(m)))
    {
        models = (1..=models.len() as i32).map(Some).collect();
    }
    let models: Vec<i32> = models.into_iter().flatten().collect();
    for (pi, part) in project.parts.iter().enumerate() {
        let walls = numbers(&part.edges);
        map.parts.push(PartMap {
            model: models[pi],
            walls,
        });
    }
    for (k, &(di, h)) in written.iter().enumerate() {
        let walls = numbers(&project.dormers[di].edges);
        map.dormers.push(DormerMap {
            dormer: di,
            model: models[project.parts.len() + k],
            part: h.part,
            walls,
        });
    }
    let mut s = String::from("0\n");
    // From the highest model number down (DACAD's order for V1 files).
    let mut order: Vec<usize> = (0..models.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(models[k]));
    for k in order {
        if k >= project.parts.len() {
            let j = k - project.parts.len();
            let (dm, h) = (&map.dormers[j], written[j].1);
            write_dormer(&mut s, project, dm, h, &map.parts[h.part]);
            continue;
        }
        let (part, pm) = (&project.parts[k], &map.parts[k]);
        let n = part.edges.len();
        let mut order: Vec<usize> = (0..n).collect();
        if sourced(&part.edges) {
            order.sort_by_key(|&i| pm.walls[i]);
        }
        for i in order {
            let e = &part.edges[i];
            let next = part.edges[(i + 1) % n].start;
            wall_line(
                &mut s,
                'W',
                pm.model,
                pm.walls[i],
                e,
                next,
                sourced(&part.edges),
            );
            for r in records(e) {
                record(&mut s, r);
            }
        }
    }
    // The record's height tells the core a chimney (flashing lines) from
    // an opening (height 0: its sides are roof edges). In Tectora the kind
    // is the list the object is in, and the height is written with one
    // decimal: a chimney without a top height, or one below 5 cm, would
    // be read as an opening (audit MATH2-005), so it is written as the
    // lowest chimney the record can hold. The height changes nothing else.
    const LOWEST_CHIMNEY: f64 = 0.1;
    let chimney_height = |h: f64| if h >= 0.05 { h } else { LOWEST_CHIMNEY };
    let holes = project
        .chimneys
        .iter()
        .map(|c| (c, chimney_height(c.height)))
        .chain(project.roof_openings.iter().map(|c| (c, 0.0)));
    for (k, (c, h)) in holes.enumerate() {
        // DACAD prints the float it stores, ties rounded up (14.65 is
        // 14.6, 15.25 is 15.3).
        let _ = write!(s, "L {:2} ", k + 1);
        put_f(&mut s, h as f32 as f64, 4, 1);
        let _ = writeln!(s, " {:2}", c.corners.len());
        for p in dacad_corners(&c.corners) {
            let _ = writeln!(s, "  {:.4} {:.4}", p.x, p.y);
        }
    }
    (s, map)
}

/// A hole's corners as DACAD writes them: counter-clockwise from the
/// lowest corner (smallest y, then x), whatever order they were entered
/// in (TRAING01, TRAING04, TRAING07, TRAING08).
fn dacad_corners(corners: &[Point2]) -> Vec<Point2> {
    let mut c = corners.to_vec();
    if crate::geom::signed_area(&c) < 0.0 {
        c.reverse();
    }
    let lowest = (0..c.len()).min_by(|&i, &j| {
        let (p, q) = (c[i], c[j]);
        (p.y as f32)
            .total_cmp(&(q.y as f32))
            .then((p.x as f32).total_cmp(&(q.x as f32)))
    });
    if let Some(k) = lowest {
        c.rotate_left(k);
    }
    c
}

/// Every wall was imported from DACAD: the walls are written as recorded.
fn sourced(edges: &[EdgeDef]) -> bool {
    edges.iter().all(|e| e.source.is_some())
}

/// Start, length and direction (degrees) of wall `e` running to `next`,
/// as recorded when imported from DACAD.
fn wall_geometry(e: &EdgeDef, next: Point2, sourced: bool) -> (Point2, f64, f64) {
    match &e.source {
        Some(src) if sourced => (src.start, src.length, src.angle_deg),
        _ => {
            let len = e.start.distance(next);
            let angle = match e.direction_rad {
                Some(a) if len <= 1e-6 => a.to_degrees(),
                _ => (next.y - e.start.y).atan2(next.x - e.start.x).to_degrees(),
            };
            (e.start, len, angle)
        }
    }
}

/// A wall record `c model wall x y len angle priority`.
fn wall_line(
    s: &mut String,
    letter: char,
    model: i32,
    wall: i32,
    e: &EdgeDef,
    next: Point2,
    sourced: bool,
) {
    let (start, len, angle) = wall_geometry(e, next, sourced);
    let _ = writeln!(
        s,
        "{letter} {:2} {:2} {:.4} {:.4}{:10.5}{:10.4}{:5.1}",
        model, wall, start.x, start.y, len, angle, e.priority as f64
    );
}

/// One `D`/`K` record.
fn record(s: &mut String, (letter, sub, flag, h, ov, pitch): Record) {
    let _ = writeln!(
        s,
        "{letter} {sub:2} {:2} {flag:2}{h:10.4} {ov:.4}{pitch:10.4}",
        0
    );
}

/// The `T`/`G` and `t`/`g` models of a dormer.
fn write_dormer(s: &mut String, project: &Project, dm: &DormerMap, h: DormerHost, host: &PartMap) {
    let d = &project.dormers[dm.dormer];
    let part = &project.parts[h.part];
    let n = part.edges.len();
    let he = &part.edges[h.edge];
    let hnext = part.edges[(h.edge + 1) % n].start;
    let (hstart, hlen, hangle) = wall_geometry(he, hnext, sourced(&part.edges));
    let dsourced = sourced(&d.edges);
    let next = |i: usize| d.edges.get(i + 1).map_or(d.end, |e| e.start);
    // The front: the start of a dormer wall (of non-zero length) lowest
    // down the host plane, the last of equally low ones (ZACH1; E008's
    // zero-length side walls do not count).
    let rad = hangle.to_radians();
    let inward = Point2::new(-rad.sin(), rad.cos());
    let dist = |p: Point2| (p.x - hstart.x) * inward.x + (p.y - hstart.y) * inward.y;
    let mut front: Option<Point2> = None;
    for (i, e) in d.edges.iter().enumerate() {
        let (p, len, _) = wall_geometry(e, next(i), dsourced);
        if len > 1e-6 && front.is_none_or(|f| dist(p) <= dist(f) + 1e-6) {
            front = Some(p);
        }
    }
    let front = front.unwrap_or_else(|| d.edges.first().map_or(d.end, |e| e.start));
    // The host's planes as (sub, flag, distance from the wall line and
    // height where each starts, pitch).
    let mut levels: Vec<(i32, i32, f64, f64, f64)> = Vec::new();
    for (k, r) in records(he).iter().enumerate() {
        let d0 = match levels.last() {
            None => -r.4,
            Some(&(_, _, dp, zp, pp)) if (pp - 90.0).abs() > 1e-9 => {
                dp + (r.3 - zp) / pp.to_radians().tan()
            }
            Some(&(_, _, dp, _, _)) => dp,
        };
        levels.push((k as i32, r.2, d0, r.3, r.5));
    }
    // The plane at the front: the last sloped one starting at or before
    // it (E008: above a vertical and a 135° one), else the first sloped.
    let sloped = |k: &usize| (levels[*k].4 - 90.0).abs() > 90.0 - crate::model::GABLE_PITCH_DEG;
    let level = (0..levels.len())
        .filter(sloped)
        .rfind(|&k| levels[k].2 <= dist(front) + 1e-9)
        .or_else(|| (0..levels.len()).find(sloped))
        .unwrap_or(0);
    let (_, _, d0, z0, p0) = levels[level];
    let h_front = z0 + (dist(front) - d0) * p0.to_radians().tan();
    let back = if hangle < 180.0 {
        hangle + 180.0
    } else {
        hangle - 180.0
    };
    let host_wall = host.walls[h.edge];
    let t_block = |s: &mut String, letter: char| {
        let _ = writeln!(
            s,
            "{letter} {:2} {:2} {:.4} {:.4}{:10.5}{:10.4}{:5.1}",
            dm.model, host_wall, front.x, front.y, hlen, back, he.priority as f64
        );
        for (j, &(sub, flag, _, z, p)) in levels.iter().enumerate().skip(level) {
            let (letter, z) = if j == level { ('D', h_front) } else { ('K', z) };
            record(s, (letter, sub, flag, z, 0.0, 180.0 - p));
        }
    };
    t_block(s, 'T');
    for (i, e) in d.edges.iter().enumerate() {
        wall_line(s, 'G', dm.model, dm.walls[i], e, next(i), dsourced);
        for r in records(e) {
            record(s, r);
        }
    }
    t_block(s, 't');
    for (i, e) in d.edges.iter().enumerate() {
        wall_line(s, 'g', dm.model, dm.walls[i], e, next(i), dsourced);
        record(s, ('D', -1, 0, h_front, 0.0, 90.0));
        if !e.is_gable() {
            let z = e.eave_height + e.overhang * e.pitch_deg.to_radians().tan();
            let flag = i32::from(e.pitch_deg < crate::model::GABLE_PITCH_DEG || e.clad);
            record(s, ('K', 0, flag, z, 0.0, e.pitch_deg));
        }
    }
}

/// A `D`/`K` record: `(letter, sub, flag, height, overhang, pitch)`.
type Record = (char, i32, i32, f64, f64, f64);

/// The `D`/`K` records of a wall: `(letter, sub, flag, height, overhang,
/// pitch)`. The first is the wall's own definition, the others the
/// half-hip and the pitch breaks.
pub(crate) fn records(e: &EdgeDef) -> Vec<Record> {
    let roofed = |p: f64| i32::from(p < crate::model::GABLE_PITCH_DEG);
    // The flag says the wall carries roof material: every wall sloped
    // below the vertical, and a gable or a wall leaning outward only when
    // it has a material (C71, ZACH1).
    let mut out = vec![(
        'D',
        0,
        i32::from(e.pitch_deg < crate::model::GABLE_PITCH_DEG || e.clad),
        e.eave_height,
        e.overhang,
        e.pitch_deg,
    )];
    if e.is_gable()
        && let Some(h) = &e.half_hip
    {
        out.push(('K', 1, roofed(h.pitch_deg), h.height, 0.0, h.pitch_deg));
    }
    let mut breaks = e.breaks.clone();
    breaks.sort_by(|a, b| a.height.total_cmp(&b.height));
    for b in breaks {
        let sub = out.len() as i32;
        out.push(('K', sub, roofed(b.pitch_deg), b.height, 0.0, b.pitch_deg));
    }
    out
}
