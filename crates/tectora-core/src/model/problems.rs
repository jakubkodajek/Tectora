//! The inputs the roof engine cannot work with ([`Project::problems`]) and
//! the wall-loop geometry behind them.

use super::*;

impl Project {
    /// Checks the input the roof engine cannot work with: non-finite
    /// numbers, parts with fewer than three edges, pitches outside
    /// (0°, 180°) and negative overhangs. Returns one message per problem.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let errors: Vec<String> = self.problems().iter().map(|p| self.describe(p)).collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The problems [`Project::validate`] reports, as data (for a
    /// translated message in the app).
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        let mut edges = |item, index, list: &[EdgeDef]| {
            for (ei, e) in list.iter().enumerate() {
                out.extend(e.problems().map(|(code, _)| Problem {
                    item,
                    index,
                    edge: Some(ei),
                    code,
                }));
            }
        };
        for (pi, part) in self.parts.iter().enumerate() {
            edges(ProblemItem::Part, pi, &part.edges);
        }
        for (di, d) in self.dormers.iter().enumerate() {
            edges(ProblemItem::Dormer, di, &d.edges);
        }
        for (pi, part) in self.parts.iter().enumerate() {
            if part.edges.len() < 3 {
                out.push(Problem::of(ProblemItem::Part, pi, "too_few_edges"));
            }
            for ei in zero_length_walls(part) {
                out.push(Problem {
                    item: ProblemItem::Part,
                    index: pi,
                    edge: Some(ei),
                    code: "zero_length_wall",
                });
            }
            for ei in crossing_walls(part) {
                out.push(Problem {
                    item: ProblemItem::Part,
                    index: pi,
                    edge: Some(ei),
                    code: "walls_cross",
                });
            }
            for ei in overlapping_walls(part) {
                out.push(Problem {
                    item: ProblemItem::Part,
                    index: pi,
                    edge: Some(ei),
                    code: "walls_overlap",
                });
            }
        }
        for (di, d) in self.dormers.iter().enumerate() {
            if !finite_point(d.end) {
                out.push(Problem::of(ProblemItem::Dormer, di, "end_nan"));
            }
        }
        let corners =
            |c: &Chimney| c.corners.len() < 3 || !c.corners.iter().all(|&v| finite_point(v));
        for (ci, c) in self.chimneys.iter().enumerate() {
            if corners(c) {
                out.push(Problem::of(ProblemItem::Chimney, ci, "bad_corners"));
            } else if !c.has_area() {
                out.push(Problem::of(ProblemItem::Chimney, ci, "bad_size"));
            }
        }
        for (ci, c) in self.roof_openings.iter().enumerate() {
            if corners(c) {
                out.push(Problem::of(ProblemItem::Opening, ci, "bad_corners"));
            } else if !c.has_area() {
                out.push(Problem::of(ProblemItem::Opening, ci, "bad_size"));
            }
        }
        for (wi, w) in self.windows.iter().enumerate() {
            let ok = [w.x, w.y, w.width, w.height].iter().all(|&v| sane(v))
                && w.width > 0.0
                && w.height > 0.0;
            if !ok {
                out.push(Problem::of(ProblemItem::Window, wi, "bad_size"));
            }
        }
        for (ti, t) in self.towers.iter().enumerate() {
            for (code, _) in t.problems() {
                out.push(Problem::of(ProblemItem::Tower, ti, code));
            }
        }
        out.sort_by_key(|p| (p.item, p.index, p.edge));
        out
    }

    /// The English message of a problem (CLI, MCP).
    pub fn describe(&self, p: &Problem) -> String {
        // 0-based, as every MCP tool argument and `calc.problems` (ERR-007).
        let n = p.index;
        let at = match p.item {
            ProblemItem::Part => format!(
                "part index {n} ({})",
                self.parts
                    .get(p.index)
                    .map(|x| x.name.as_str())
                    .unwrap_or("")
            ),
            ProblemItem::Dormer => format!("dormer index {n}"),
            ProblemItem::Chimney => format!("chimney index {n}"),
            ProblemItem::Opening => format!("roof opening index {n}"),
            ProblemItem::Window => format!("window index {n}"),
            ProblemItem::Tower => format!("tower index {n}"),
        };
        let what = EdgeDef::PROBLEMS
            .iter()
            .find(|(c, _)| *c == p.code)
            .map(|(_, m)| *m)
            .or_else(|| {
                crate::tower::Tower::PROBLEMS
                    .iter()
                    .find(|(c, _)| *c == p.code)
                    .map(|(_, m)| *m)
            })
            .unwrap_or(match p.code {
                "too_few_edges" => "needs at least 3 edges",
                "zero_length_wall" => {
                    "has no length (two corners on one point); delete one of the corners"
                }
                "walls_cross" => "crosses another wall of the same building; move a corner",
                "walls_overlap" => {
                    "runs over another wall of the same building, or the outline goes round more than once; delete the walls of the extra lap or the wall drawn back"
                }
                "end_nan" => "end point is not a number or out of range",
                "bad_corners" => "needs 3 or more finite corners",
                "bad_size" => "needs a finite position and a positive size",
                other => other,
            });
        match p.edge {
            Some(e) => format!("{at}, edge index {e}: {what}"),
            None => format!("{at}: {what}"),
        }
    }
}

/// What a problem found by [`Project::problems`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemItem {
    Part,
    Dormer,
    Chimney,
    Opening,
    Window,
    Tower,
}

/// One input the roof engine cannot work with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub item: ProblemItem,
    /// Index of the part, dormer, chimney, opening or window (from 0).
    pub index: usize,
    /// Index of the edge within the part or dormer (from 0), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<usize>,
    /// A stable code: `too_few_edges`, `start_nan`, `pitch_range`,
    /// `eave_nan`, `eave_negative`, `overhang_negative`, `overhang_nan`,
    /// `direction_nan`,
    /// `stacked_nan`, `break_below_eave`, `break_duplicate`,
    /// `half_hip_below_eave`, `end_nan`,
    /// `bad_corners`, `bad_size`, `zero_length_wall`, `walls_cross` or
    /// `walls_overlap`.
    pub code: &'static str,
}

/// Shortest wall that is not a direction marker, m. Two corners on one
/// point (a corner clicked twice while drawing, the closing corner drawn
/// onto the first one) give a wall of no length and no direction. DACAD
/// has no such wall: every DACAD wall record carries its own direction,
/// and a zero-length one is a direction change (`direction_rad`). The core
/// takes the missing direction as east and ends with a cut error, which
/// stopped the roof of every building in the job; so such a part is
/// reported as invalid and left out on its own, like any other invalid
/// input. The limit is the core's own: a wall record shorter than 0.01 m
/// is a point (`coresol::rd2::Wall::zero`), and walls of 1 to 10 mm ended
/// with the same cut error (review ERR-001, 2026-11-14).
pub const MIN_WALL_LENGTH: f64 = 0.01;

/// The edges of `part` that are walls of no length (see
/// [`MIN_WALL_LENGTH`]). Edges imported from a DACAD wall record keep their
/// recorded direction and are not listed.
pub fn zero_length_walls(part: &RoofPart) -> Vec<usize> {
    let n = part.edges.len();
    if n < 3 {
        return Vec::new();
    }
    (0..n)
        .filter(|&i| {
            let e = &part.edges[i];
            let next = part.edges[(i + 1) % n].start;
            e.direction_rad.is_none()
                && e.source.is_none()
                && finite_point(e.start)
                && finite_point(next)
                && e.start.distance(next) < MIN_WALL_LENGTH
        })
        .collect()
}

/// The first wall of each pair of walls of `part` that cross each other.
/// A wall loop that crosses itself (a bow tie, a corner dragged over the
/// opposite wall) is not a building: the core still returned a roof for it,
/// with faces of one corner and areas of no meaning, and nothing warned
/// (audit 2026-11-15 HUNTC-002, HUNTIO-009). Only a proper crossing counts:
/// walls that touch at a corner or run along each other are left alone.
/// Parts with a direction marker or imported wall records are not checked,
/// because their walls are not the straight lines between the corners.
pub fn crossing_walls(part: &RoofPart) -> Vec<usize> {
    let n = part.edges.len();
    if n < 4
        || part
            .edges
            .iter()
            .any(|e| e.direction_rad.is_some() || e.source.is_some() || !finite_point(e.start))
    {
        return Vec::new();
    }
    let pts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
    loop_crossings(&pts)
}

/// The first edge of each pair of edges of the closed point loop `points`
/// that cross each other: the test of [`crossing_walls`] on a plain point
/// loop (a hand-drawn roof face, audit 2026-11-24 HUNT-1801). Only a proper
/// crossing counts; edges that touch at a corner or run along each other
/// are left alone. A loop of fewer than 4 points or with a point that is
/// not a finite coordinate is not checked.
pub fn crossing_edges(points: &[Point2]) -> Vec<usize> {
    if points.len() < 4 || !points.iter().all(|&p| finite_point(p)) {
        return Vec::new();
    }
    loop_crossings(points)
}

/// Whether the closed point loop `points` (a hand-drawn roof face) touches
/// or folds over itself so that its shoelace area is not the area it
/// shows (audit 2026-11-24 HUNT-1902): a bow tie whose crossing point is
/// clicked as a corner (two lobes of opposite turn, counted 0), the same
/// within 1 mm, an edge that runs back along another one, or a face whose
/// corners lie on one line. Corners within 1 mm of another corner or of an
/// edge count as touching it. The loop is cut at every touch into simple
/// loops: each must have an area (wider than 1 mm on average) and all must
/// turn the same way. Two squares that meet corner to corner, turning the
/// same way, are counted right and pass; proper crossings are
/// [`crossing_edges`]'. Repeated consecutive corners (a double click) are
/// ignored; a loop that is not finite is not checked.
pub fn folded_loop(points: &[Point2]) -> bool {
    const TOL: f64 = 1e-3;
    if !points.iter().all(|&p| finite_point(p)) {
        return false;
    }
    // Consecutive corners closer than the tolerance are one corner.
    let mut pts: Vec<Point2> = Vec::with_capacity(points.len());
    for &p in points {
        if pts.last().is_none_or(|q: &Point2| q.distance(p) >= TOL) {
            pts.push(p);
        }
    }
    while pts.len() > 1 && pts[0].distance(pts[pts.len() - 1]) < TOL {
        pts.pop();
    }
    if pts.len() < 3 {
        return false;
    }
    // A corner lying on another edge (not at its ends) becomes a corner of
    // that edge too, so every touch is a repeated corner.
    let n = pts.len();
    let mut loop_pts: Vec<Point2> = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        loop_pts.push(a);
        let len2 = (b.x - a.x).powi(2) + (b.y - a.y).powi(2);
        if len2 <= 0.0 {
            continue;
        }
        let mut on: Vec<(f64, Point2)> = Vec::new();
        for (k, &c) in pts.iter().enumerate() {
            if k == i || k == (i + 1) % n || c.distance(a) < TOL || c.distance(b) < TOL {
                continue;
            }
            let t = ((c.x - a.x) * (b.x - a.x) + (c.y - a.y) * (b.y - a.y)) / len2;
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let foot = Point2::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
            if foot.distance(c) < TOL {
                on.push((t, c));
            }
        }
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        loop_pts.extend(on.into_iter().map(|(_, c)| c));
    }
    let signed = |l: &[Point2]| -> f64 {
        (0..l.len())
            .map(|i| {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                p.x * q.y - q.x * p.y
            })
            .sum::<f64>()
            / 2.0
    };
    let longest = |l: &[Point2]| -> f64 {
        (0..l.len())
            .map(|i| l[i].distance(l[(i + 1) % l.len()]))
            .fold(0.0, f64::max)
    };
    // Cut at repeated corners until every loop is simple.
    let mut todo = vec![loop_pts];
    let mut turn = 0.0f64;
    while let Some(l) = todo.pop() {
        let m = l.len();
        let pair = (0..m).find_map(|i| {
            (i + 1..m)
                .find(|&j| l[i].distance(l[j]) < TOL)
                .map(|j| (i, j))
        });
        match pair {
            Some((i, j)) => {
                let inner: Vec<Point2> = l[i..j].to_vec();
                let outer: Vec<Point2> = l[j..].iter().chain(&l[..i]).copied().collect();
                todo.push(inner);
                todo.push(outer);
            }
            None => {
                let a = signed(&l);
                // A loop thinner than the tolerance on average folds back.
                if m < 3 || a.abs() < TOL * longest(&l) {
                    return true;
                }
                if turn != 0.0 && turn.signum() != a.signum() {
                    return true;
                }
                turn = a;
            }
        }
    }
    false
}

pub(super) fn loop_crossings(pts: &[Point2]) -> Vec<usize> {
    let n = pts.len();
    let seg = |i: usize| (pts[i], pts[(i + 1) % n]);
    // Side of `c` relative to the line a-b, with a tolerance of 1 mm in
    // distance so that corners lying on a wall do not count as crossing.
    let side = |a: Point2, b: Point2, c: Point2| {
        let len = a.distance(b);
        let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if len <= 0.0 || cross.abs() <= 1e-3 * len {
            0
        } else if cross > 0.0 {
            1
        } else {
            -1
        }
    };
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = seg(i);
        let crosses = (i + 2..n).any(|j| {
            if (j + 1) % n == i {
                return false; // neighbours share a corner
            }
            let (c, d) = seg(j);
            let (s1, s2) = (side(a, b, c), side(a, b, d));
            let (s3, s4) = (side(c, d, a), side(c, d, b));
            s1 * s2 < 0 && s3 * s4 < 0
        });
        if crosses {
            out.push(i);
        }
    }
    out
}

/// A direction marker no longer than this is a point to the core
/// (`roof::snap_markers`, `own::kernel_walls`), m: points are typed to the
/// centimetre, so a mark and the corner it belongs to can lie 7 mm apart
/// (`MODEL-021`).
pub(crate) const MARKER_SNAP: f64 = 0.01;

/// The later wall of each pair of walls of `part` that lie on each other
/// along more than 1 mm: an outline that runs round the building twice,
/// or a wall drawn back over another one. The core still returned a roof
/// for it, each face twice and no eave (audit 2026-11-21 HUNT-106).
/// Walls that only touch, at a wall or at a corner (two wings meeting
/// corner to corner, which the core calculates, HUNT-202), that continue
/// one another in a line, or that run side by side apart (a second lap a
/// centimetre inside the first is two walls, not one) are left alone.
/// Direction markers (zero-length walls with a direction) are skipped on
/// their own, not with the whole part (HUNT-201). Parts with imported
/// wall records are checked too (HUNT-302): of 3102 parts in 2670 DACAD
/// files, none has walls on each other.
pub fn overlapping_walls(part: &RoofPart) -> Vec<usize> {
    let n = part.edges.len();
    if n < 4 || part.edges.iter().any(|e| !finite_point(e.start)) {
        return Vec::new();
    }
    // A marker a few millimetres long is a point to the core, which moves
    // the next corner onto it (`roof::snap_markers`): so here too, or the
    // wall after it runs those millimetres back over the wall before it
    // (sample HPS01 without its wall records, HUNT-304).
    let mut pts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
    for i in 0..n {
        let j = (i + 1) % n;
        let d = pts[i].distance(pts[j]);
        if part.edges[i].direction_rad.is_some() && d > 0.0 && d <= MARKER_SNAP {
            pts[j] = pts[i];
        }
    }
    // The walls with a length, by their index in `part.edges`; markers
    // and walls of no length (reported as `zero_length_wall`) are left out.
    let walls: Vec<(usize, Point2, Point2)> = (0..n)
        .map(|i| (i, pts[i], pts[(i + 1) % n]))
        .filter(|&(_, a, b)| a.distance(b) >= MIN_WALL_LENGTH)
        .collect();
    if walls.len() < 3 {
        return Vec::new();
    }
    const TOL: f64 = 1e-3;
    let mut out = Vec::new();
    for (k, &(j, c, d)) in walls.iter().enumerate().skip(1) {
        let on_top = walls[..k].iter().any(|&(_, a, b)| {
            let len = a.distance(b);
            let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
            // Distance of a point from the line a-b and its position along it.
            let off = |p: Point2| ((p.x - a.x) * uy - (p.y - a.y) * ux).abs();
            let along = |p: Point2| (p.x - a.x) * ux + (p.y - a.y) * uy;
            if off(c) > TOL || off(d) > TOL {
                return false;
            }
            let (lo, hi) = {
                let (s, t) = (along(c), along(d));
                (s.min(t), s.max(t))
            };
            lo.max(0.0) + TOL < hi.min(len)
        });
        if on_top {
            out.push(j);
        }
    }
    out
}

impl Problem {
    fn of(item: ProblemItem, index: usize, code: &'static str) -> Problem {
        Problem {
            item,
            index,
            edge: None,
            code,
        }
    }
}
