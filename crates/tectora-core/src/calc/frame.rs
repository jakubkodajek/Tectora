//! Frames a job is calculated in (audit 2026-12-13 MATH-001, MATH-002):
//! the whole project moved on the plan, and its roofs moved back.
//!
//! The join of several buildings (DACAD's Modellverschnitt) decides on
//! knife edges in float32 at the job's absolute place, so the same job
//! gave other figures where it lay elsewhere on the plan, and the core's
//! single precision made even a lone building's area grow with its
//! distance from the origin (round 3 HUNT-202). Every group of buildings,
//! a job of one building too, is therefore calculated from [`job_origin`]
//! (a group of two or more in its poses, `calc::poses`): its figures
//! depend on its shape only.
//! The departures of a single building use the same helpers for the
//! building's own frame (`calc::departure`).

use crate::geom::Point2;
use crate::model::{EdgeDef, Project};
use crate::result::RoofGeometry;

/// `v` rounded to micrometres (a move must not add float noise below
/// what a drawing carries); a value too large to round stays as it is.
fn um(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r.is_finite() { r } else { v }
}

/// `project` with every plan coordinate moved by `(dx, dy)` and rounded to
/// micrometres: walls (with the start their import recorded, which the
/// RD2 writer uses), dormers, chimneys, roof openings, windows, towers and
/// the lines and faces added by hand. Heights are unchanged.
pub(crate) fn translated(project: &Project, dx: f64, dy: f64) -> Project {
    let mv = |p: &mut Point2| *p = Point2::new(um(p.x + dx), um(p.y + dy));
    let mv_edge = |e: &mut EdgeDef| {
        mv(&mut e.start);
        if let Some(s) = e.source.as_mut() {
            mv(&mut s.start);
        }
    };
    let mut q = project.clone();
    for e in q.parts.iter_mut().flat_map(|p| p.edges.iter_mut()) {
        mv_edge(e);
    }
    for d in &mut q.dormers {
        d.edges.iter_mut().for_each(mv_edge);
        mv(&mut d.end);
        if let Some(h) = d.host_wall.as_mut() {
            h.iter_mut().for_each(mv);
        }
    }
    for c in q.chimneys.iter_mut().chain(q.roof_openings.iter_mut()) {
        c.corners.iter_mut().for_each(mv);
    }
    for w in &mut q.windows {
        w.x = um(w.x + dx);
        w.y = um(w.y + dy);
    }
    for t in &mut q.towers {
        mv(&mut t.center);
    }
    for l in &mut q.manual_lines {
        for p in [&mut l.a, &mut l.b] {
            p[0] = um(p[0] + dx);
            p[1] = um(p[1] + dy);
        }
    }
    for f in &mut q.manual_faces {
        f.points.iter_mut().for_each(mv);
    }
    q
}

/// A roof calculated in [`translated`]`(_, dx, dy)` moved back to where
/// the job is drawn: faces, lines, gables, clad gables, dormer
/// footprints, the join's cut-out plans and the places of the line
/// deductions.
pub(crate) fn moved_back(geo: &mut RoofGeometry, dx: f64, dy: f64) {
    let back = |q: &mut [f64; 3]| {
        q[0] -= dx;
        q[1] -= dy;
    };
    for q in geo.faces.iter_mut().flat_map(|f| f.polygon.iter_mut()) {
        back(q);
    }
    for l in geo.lines.iter_mut() {
        back(&mut l.a);
        back(&mut l.b);
    }
    for q in geo.gables.iter_mut().flatten() {
        back(q);
    }
    for q in geo
        .clad_faces
        .iter_mut()
        .flat_map(|c| c.pieces.iter_mut().flatten())
    {
        back(q);
    }
    for p in geo
        .footprints
        .iter_mut()
        .chain(geo.cut_plans.iter_mut())
        .flatten()
    {
        *p = Point2::new(p.x - dx, p.y - dy);
    }
    for (a, b) in geo.minus_at.iter_mut().flatten() {
        back(a);
        back(b);
    }
}

/// The move `(dx, dy)` of [`translated`] that puts the lowest x and the
/// lowest y of all wall corners at the origin (where most jobs are
/// drawn): the frame of pose 0 (`calc::poses`). A job without a wall
/// corner gets a null move.
pub(crate) fn job_origin(project: &Project) -> (f64, f64) {
    let (mut mx, mut my) = (f64::INFINITY, f64::INFINITY);
    for e in project.parts.iter().flat_map(|p| p.edges.iter()) {
        mx = mx.min(e.start.x);
        my = my.min(e.start.y);
    }
    if !(mx.is_finite() && my.is_finite()) {
        return (0.0, 0.0);
    }
    (-mx, -my)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Project {
        let mut p = Project::new("frame");
        let e = |x: f64, y: f64| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.5);
        p.parts.push(crate::model::RoofPart::new(
            "A",
            vec![e(10.0, -5.0), e(20.0, -5.0), e(20.0, 3.0), e(10.0, 3.0)],
        ));
        p.parts[0].edges[0].overhang = 1.2;
        p.windows.push(crate::model::RoofWindow {
            x: 12.0,
            y: -1.0,
            width: 1.0,
            height: 1.0,
        });
        p
    }

    #[test]
    fn the_first_frame_puts_the_lowest_corner_at_the_origin() {
        let p = job();
        let f1 = job_origin(&p);
        assert_eq!(f1, (-10.0, 5.0));
        let q = translated(&p, f1.0, f1.1);
        assert_eq!(q.parts[0].edges[0].start, Point2::new(0.0, 0.0));
        assert_eq!(q.parts[0].edges[2].start, Point2::new(10.0, 8.0));
        assert_eq!((q.windows[0].x, q.windows[0].y), (2.0, 4.0));
    }

    #[test]
    fn a_roof_moved_back_lies_where_the_job_is_drawn() {
        let mut geo = RoofGeometry::default();
        geo.lines.push(crate::result::RoofLine {
            kind: crate::result::LineKind::Eave,
            a: [0.0, 0.0, 3.0],
            b: [10.0, 0.0, 3.0],
            side: None,
        });
        geo.minus_at.push(Some(([1.0, 1.0, 3.0], [2.0, 1.0, 3.0])));
        moved_back(&mut geo, -10.0, 5.0);
        assert_eq!(geo.lines[0].a, [10.0, -5.0, 3.0]);
        assert_eq!(
            geo.minus_at[0],
            Some(([11.0, -4.0, 3.0], [12.0, -4.0, 3.0]))
        );
    }
}
