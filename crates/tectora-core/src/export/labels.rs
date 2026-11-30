//! Label placement on the plan sheet: what a label must keep clear of and
//! the nearest free spot for it.

use super::*;

/// A convex quadrilateral on the page.
pub(super) type Quad = [[f64; 2]; 4];

pub(super) fn box_quad(b: [f64; 4]) -> Quad {
    [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
}

/// The area a text covers on the page, turned with it.
pub(super) fn text_quad(s: &Shape) -> Option<Quad> {
    let Shape::Text {
        at,
        angle,
        size,
        bold,
        anchor,
        text,
        ..
    } = s
    else {
        return None;
    };
    let w = text_width(&ansi(text), *size, *bold);
    let (x0, x1) = (-w * anchor, w * (1.0 - anchor));
    let (y0, y1) = (-size * 0.8, size * 0.25);
    let r = angle.to_radians();
    let (c, sn) = (r.cos(), r.sin());
    // Page y points down; the text turns counter-clockwise.
    Some(
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .map(|(x, y)| [at[0] + x * c + y * sn, at[1] - x * sn + y * c]),
    )
}

/// Whether two convex polygons (a segment counts as one) overlap, by the
/// separating axis test; touching is not overlapping.
pub(super) fn convex_overlap(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    for poly in [a, b] {
        for i in 0..poly.len() {
            let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
            let axis = [p[1] - q[1], q[0] - p[0]];
            if axis[0].abs() + axis[1].abs() < 1e-12 {
                continue;
            }
            let span = |pts: &[[f64; 2]]| {
                pts.iter()
                    .map(|v| v[0] * axis[0] + v[1] * axis[1])
                    .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
            };
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            if a1 <= b0 + 1e-9 || b1 <= a0 + 1e-9 {
                return false;
            }
        }
    }
    true
}

/// The cost of a label covering another label (or a window or chimney):
/// more than any number of lines it may cross.
pub(super) const TEXT_COST: usize = 1000;

/// What a label must keep clear of: the texts already on the sheet and
/// the boxes no label may enter (as quads), and its lines (as segments),
/// in page points. They are kept in a grid of page cells so a label is
/// only tested against what lies near it: a 500-wall roof has thousands of
/// lines and labels, and testing every candidate spot of every label
/// against all of them took minutes (audit HUNTC-001). The grid only
/// skips obstacles whose bounding box is clear of the label's, which can
/// never overlap it, so the sheet is the same as without it.
pub(super) struct Obstacles {
    pub(super) quads: Vec<Quad>,
    pub(super) segments: Vec<[[f64; 2]; 2]>,
    /// Obstacle numbers by grid cell: `2 * i` is quad `i`, `2 * i + 1`
    /// segment `i`.
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
    /// Obstacles too large or not finite for the grid: always tested.
    everywhere: Vec<usize>,
    /// Bounding boxes of the quads and of the segments.
    quad_boxes: Vec<[f64; 4]>,
    segment_boxes: Vec<[f64; 4]>,
}

/// The side of a grid cell, page points.
pub(super) const CELL: f64 = 24.0;
/// The most cells one obstacle is entered in (an A4 page is about 35 x 25).
pub(super) const MAX_CELLS: i64 = 4096;

impl Obstacles {
    pub(super) fn of(shapes: &[Shape]) -> Self {
        let mut o = Obstacles {
            quads: Vec::new(),
            segments: Vec::new(),
            cells: Default::default(),
            everywhere: Vec::new(),
            quad_boxes: Vec::new(),
            segment_boxes: Vec::new(),
        };
        for s in shapes {
            match s {
                Shape::Line { a, b, .. } => o.add_segment([*a, *b]),
                Shape::Text { .. } => {
                    if let Some(q) = text_quad(s) {
                        o.add_quad(q);
                    }
                }
            }
        }
        o
    }

    /// The cells a bounding box covers, `None` when it is too large or not
    /// finite.
    fn cell_range(b: [f64; 4]) -> Option<(i64, i64, i64, i64)> {
        if !b.iter().all(|v| v.is_finite() && v.abs() < 1e9) {
            return None;
        }
        // Widened a little: a box touching a cell edge is in both cells.
        let c = |v: f64| (v / CELL).floor() as i64;
        let (x0, y0, x1, y1) = (
            c(b[0] - 1e-6),
            c(b[1] - 1e-6),
            c(b[2] + 1e-6),
            c(b[3] + 1e-6),
        );
        ((x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= MAX_CELLS).then_some((x0, y0, x1, y1))
    }

    fn enter(&mut self, id: usize, b: [f64; 4]) {
        match Self::cell_range(b) {
            Some((x0, y0, x1, y1)) => {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        self.cells.entry((x, y)).or_default().push(id);
                    }
                }
            }
            None => self.everywhere.push(id),
        }
    }

    pub(super) fn add_quad(&mut self, q: Quad) {
        let id = 2 * self.quads.len();
        self.quads.push(q);
        self.quad_boxes.push(bbox(&q));
        self.enter(id, bbox(&q));
    }

    pub(super) fn add_segment(&mut self, s: [[f64; 2]; 2]) {
        let id = 2 * self.segments.len() + 1;
        self.segments.push(s);
        self.segment_boxes.push(bbox(&s));
        self.enter(id, bbox(&s));
    }

    /// Calls `f` with the obstacles whose cells meet the bounding box `b`
    /// (some more than once) until it returns true; whether one did.
    fn any_near(&self, b: [f64; 4], mut f: impl FnMut(usize) -> bool) -> bool {
        if self.everywhere.iter().any(|&id| f(id)) {
            return true;
        }
        match Self::cell_range(b) {
            Some((x0, y0, x1, y1)) => (x0..=x1).any(|x| {
                (y0..=y1).any(|y| {
                    self.cells
                        .get(&(x, y))
                        .is_some_and(|v| v.iter().any(|&id| f(id)))
                })
            }),
            // A label beyond the grid: test everything, as before.
            None => (0..self.quads.len())
                .map(|i| 2 * i)
                .chain((0..self.segments.len()).map(|i| 2 * i + 1))
                .any(f),
        }
    }

    /// Whether obstacle `id` overlaps `q` (with bounding box `qb`).
    fn overlaps(&self, id: usize, q: &Quad, qb: &[f64; 4]) -> bool {
        let ob = if id.is_multiple_of(2) {
            &self.quad_boxes[id / 2]
        } else {
            &self.segment_boxes[id / 2]
        };
        if ob[2] < qb[0] - 1e-6
            || qb[2] < ob[0] - 1e-6
            || ob[3] < qb[1] - 1e-6
            || qb[3] < ob[1] - 1e-6
        {
            return false;
        }
        if id.is_multiple_of(2) {
            convex_overlap(&self.quads[id / 2], q)
        } else {
            convex_overlap(&self.segments[id / 2], q)
        }
    }

    /// How badly a text would collide: another text counts more than a
    /// line, so a crowded label at least stays readable.
    pub(super) fn cost(&self, s: &Shape) -> usize {
        let Some(q) = text_quad(s) else { return 0 };
        let qb = bbox(&q);
        let mut hit = Vec::new();
        self.any_near(qb, |id| {
            if self.overlaps(id, &q, &qb) {
                hit.push(id);
            }
            false
        });
        hit.sort_unstable();
        hit.dedup();
        hit.iter()
            .map(|id| if id.is_multiple_of(2) { TEXT_COST } else { 1 })
            .sum()
    }

    pub(super) fn free(&self, texts: &[Shape]) -> bool {
        texts.iter().all(|s| {
            text_quad(s).is_none_or(|q| {
                let qb = bbox(&q);
                !self.any_near(qb, |id| self.overlaps(id, &q, &qb))
            })
        })
    }

    /// Draws the text and keeps later labels off it.
    pub(super) fn put(&mut self, shapes: &mut Vec<Shape>, s: Shape) {
        if let Some(q) = text_quad(&s) {
            self.add_quad(q);
        }
        shapes.push(s);
    }
}
/// Whether `p` lies inside the polygon (page points).
pub(super) fn inside_page(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            odd = !odd;
        }
    }
    odd
}

/// The point inside `poly` nearest to `c` (on a 3 pt grid) where `free`
/// holds; `None` when there is none.
pub(super) fn free_spot(
    poly: &[[f64; 2]],
    c: [f64; 2],
    free: impl Fn([f64; 2]) -> bool,
) -> Option<[f64; 2]> {
    if inside_page(poly, c) && free(c) {
        return Some(c);
    }
    let b = poly
        .iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        });
    if !(b[2] - b[0]).is_finite() || !(b[3] - b[1]).is_finite() {
        return None;
    }
    const STEP: f64 = 3.0;
    let (nx, ny) = (
        ((b[2] - b[0]) / STEP) as usize,
        ((b[3] - b[1]) / STEP) as usize,
    );
    // A page is about 280 × 200 steps; bounded either way.
    if nx.saturating_mul(ny) > 200_000 {
        return None;
    }
    let mut pts: Vec<[f64; 2]> = (0..=nx)
        .flat_map(|i| (0..=ny).map(move |j| [b[0] + i as f64 * STEP, b[1] + j as f64 * STEP]))
        .filter(|p| inside_page(poly, *p))
        .collect();
    let d2 = |p: &[f64; 2]| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
    pts.sort_by(|a, b| d2(a).total_cmp(&d2(b)));
    pts.into_iter().find(|p| free(*p))
}
