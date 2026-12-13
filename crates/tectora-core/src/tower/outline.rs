//! A tower's outline at the base: the shape, its rounded corners and arcs.

use super::*;

impl Tower {
    /// The base outline in the tower's own axes; `step` is the angle step
    /// of arcs. `None` for a shape the numbers do not make.
    pub fn outline(&self, step: f64) -> Option<Outline> {
        let w = self.width;
        if !(w > 0.0) {
            return None;
        }
        let Some(corners) = self.corners() else {
            if self.shape != TowerShape::Circle {
                return None;
            }
            let n = ((2.0 * PI / step).ceil() as usize).max(8);
            let r = w / 2.0;
            let angle = |i: usize| 2.0 * PI * i as f64 / n as f64 - PI / 2.0;
            let normals: Vec<Point2> = (0..n)
                .map(|i| Point2::new(angle(i).cos(), angle(i).sin()))
                .collect();
            let points = normals
                .iter()
                .map(|u| Point2::new(r * u.x, r * u.y))
                .collect();
            return Some(Outline {
                points,
                sharp: Vec::new(),
                normals,
            });
        };
        Some(fillet(&corners, self.corner_radius.max(0.0), step))
    }

    /// The first tier's direction at the shaft in the profile plane
    /// `(half width, height)`, a unit vector: its chord, or for a curved
    /// tier the arc's tangent at its start (audit r3 MATH-003: the first of
    /// the fine chords was off it by 1/256 of the sweep).
    pub(super) fn base_direction(&self) -> Option<(f64, f64)> {
        let t = self.tiers.first()?;
        let (dh, dz) = (t.top_width / 2.0 - self.width / 2.0, t.rise);
        let l = dh.hypot(dz);
        if !(l > EPS) {
            return None;
        }
        let (ch, cz) = (dh / l, dz / l);
        if !t.curved() {
            return Some((ch, cz));
        }
        // An arc of sagitta s on chord l meets the chord at its ends at
        // half its central angle, 2·atan(2s / l), on the bulge's side.
        let s = t.bulge.abs().min(l / 2.0);
        let alpha = 2.0 * (2.0 * s / l).atan();
        let side = t.bulge.signum();
        let (nh, nz) = (cz * side, -ch * side);
        let (ca, sa) = (alpha.cos(), alpha.sin());
        Some((ca * ch + sa * nh, ca * cz + sa * nz))
    }

    /// The shaft's plan outline, counter-clockwise, as it is cut out of the
    /// roof like a chimney: a convex polygon the core takes (corners at
    /// least [`MIN_SHAFT_EDGE`] apart, at most [`MAX_SHAFT_CORNERS`]) with
    /// the shaft's true plan area (scaled about the axis, so a round
    /// shaft's hole is not the inscribed polygon's, audit MATH-002/004).
    ///
    /// The polygon keeps the shaft's own symmetry (audit r2 MATH-001): a
    /// rounded corner is the same few chords between its two tangent
    /// points on every corner, so the straight sides keep their direction
    /// and the core lists them as front and back abutments (WV, WH). A
    /// corner whose whole arc is shorter than the minimum is the sharp
    /// corner; a straight side shorter than the minimum shrinks to its
    /// middle point. A circle, and a shape of many short sides, is a
    /// regular polygon with an even number of corners (at least four,
    /// audit r2 MATH-011: never a sliver of what a walk along the outline
    /// leaves).
    pub fn footprint(&self) -> Vec<Point2> {
        let Some(fine) = self.outline(FINE_ARC_STEP) else {
            return Vec::new();
        };
        let pts = self.shaft_outline();
        if pts.len() < 3 {
            return Vec::new();
        }
        let a = crate::geom::signed_area(&pts).abs();
        let k = if a > 0.0 {
            (fine.area() / a).sqrt()
        } else {
            1.0
        };
        pts.iter().map(|&p| self.place(p, k)).collect()
    }

    /// [`Tower::footprint`] in the tower's own axes, before it is scaled
    /// to the shaft's area.
    fn shaft_outline(&self) -> Vec<Point2> {
        let w = self.width;
        if !(w > 0.0) {
            return Vec::new();
        }
        // A regular polygon of at most `most` (even) corners, a flat side
        // facing -y, with corners at least the minimum apart where four
        // allow it.
        let regular = |most: usize, radius: f64| -> Vec<Point2> {
            let mut n = (most.min(MAX_SHAFT_CORNERS) / 2 * 2).max(4);
            while n > 4 && 2.0 * radius * (PI / n as f64).sin() < MIN_SHAFT_EDGE - 1e-9 {
                n -= 2;
            }
            (0..n)
                .map(|i| {
                    let a = -PI / 2.0 + PI / n as f64 * (2.0 * i as f64 - 1.0);
                    Point2::new(radius * a.cos(), radius * a.sin())
                })
                .collect()
        };
        let Some(corners) = self.corners() else {
            return regular(MAX_SHAFT_CORNERS, w / 2.0);
        };
        let n = corners.len();
        let side = |i: usize| corners[i].distance(corners[(i + 1) % n]);
        let sides_ok = (0..n).all(|i| side(i) >= MIN_SHAFT_EDGE - 1e-9);
        let many = n > MAX_SHAFT_CORNERS || (!sides_ok && n > 4);
        if many {
            let radius = corners.iter().map(|p| p.x.hypot(p.y)).fold(0.0, f64::max);
            return regular(n, radius);
        }
        let r = self.corner_radius.max(0.0);
        if r <= 0.0 {
            return corners;
        }
        let arcs: Vec<CornerArc> = (0..n)
            .map(|i| {
                corner_arc(
                    corners[(i + n - 1) % n],
                    corners[i],
                    corners[(i + 1) % n],
                    r,
                )
            })
            .collect();
        // Straight sides too short to keep: from corner i's arc to the next.
        let short: Vec<bool> = (0..n)
            .map(|i| side(i) - arcs[i].t - arcs[(i + 1) % n].t < MIN_SHAFT_EDGE - 1e-9)
            .collect();
        let merged = short.iter().filter(|&&s| s).count();
        // All corners of a regular shape (and a rectangle's) are alike:
        // one chord count for all.
        let a0 = &arcs[0];
        let chord = |m: usize| 2.0 * a0.radius * (a0.sweep / (2.0 * m as f64)).sin();
        let mut m = ((a0.sweep / DRAW_ARC_STEP).ceil() as usize).max(1);
        while m > 0
            && (chord(m) < MIN_SHAFT_EDGE - 1e-9 || n * (m + 1) - merged > MAX_SHAFT_CORNERS)
        {
            m -= 1;
        }
        if m == 0 {
            return corners;
        }
        let mut out: Vec<Point2> = Vec::with_capacity(n * (m + 1));
        for i in 0..n {
            let arc = &arcs[i];
            let from = usize::from(short[(i + n - 1) % n]);
            let to = if short[i] { m - 1 } else { m };
            for j in from..=to {
                out.push(arc.point(j as f64 / m as f64));
            }
            if short[i] {
                let (a, b) = (arc.point(1.0), arcs[(i + 1) % n].point(0.0));
                out.push(Point2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
            }
        }
        out
    }

    /// The sharp corners of a rectangle or polygon in the tower's own axes,
    /// counter-clockwise; `None` for a circle or a shape the numbers do
    /// not make.
    fn corners(&self) -> Option<Vec<Point2>> {
        let w = self.width;
        match self.shape {
            TowerShape::Circle => None,
            TowerShape::Rectangle => {
                let (hx, hy) = (w / 2.0, self.depth_or_width() / 2.0);
                Some(vec![
                    Point2::new(-hx, -hy),
                    Point2::new(hx, -hy),
                    Point2::new(hx, hy),
                    Point2::new(-hx, hy),
                ])
            }
            TowerShape::Polygon => {
                if !(MIN_SIDES..=MAX_SIDES).contains(&self.sides) {
                    return None;
                }
                let n = self.sides as usize;
                let r = w / 2.0 / (PI / n as f64).cos();
                Some(
                    (0..n)
                        .map(|i| {
                            let a = -PI / 2.0 + PI / n as f64 * (2.0 * i as f64 - 1.0);
                            Point2::new(r * a.cos(), r * a.sin())
                        })
                        .collect(),
                )
            }
        }
    }
}

/// The tower's outline at the base, in the tower's own axes around its
/// centre, counter-clockwise; with the indices of its sharp corners (where
/// the roof has hips).
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub points: Vec<Point2>,
    pub sharp: Vec<usize>,
    /// The outward unit normal of the curve at each point of a round or
    /// rounded outline (empty for one of sharp corners): what the eave of an
    /// overhang is pushed out along (audit r3 MATH-001).
    pub normals: Vec<Point2>,
}

impl Outline {
    pub fn perimeter(&self) -> f64 {
        crate::geom::perimeter(&self.points)
    }

    pub fn area(&self) -> f64 {
        crate::geom::signed_area(&self.points).abs()
    }

    /// For each edge `i` (points `i` to `i + 1`): its length and the
    /// distance of its line from the centre.
    pub(super) fn edges(&self) -> Vec<(f64, f64)> {
        let n = self.points.len();
        (0..n)
            .map(|i| {
                let a = self.points[i];
                let b = self.points[(i + 1) % n];
                let l = a.distance(b);
                let d = if l > 0.0 {
                    (a.x * b.y - a.y * b.x).abs() / l
                } else {
                    0.0
                };
                (l, d)
            })
            .collect()
    }
}

/// The rounding of corner `v` (between `prev` and `next`) by `r`, as
/// [`fillet`] makes it: the tangent length `t`, the arc's centre, radius,
/// start angle and sweep.
pub(super) struct CornerArc {
    t: f64,
    centre: Point2,
    radius: f64,
    start: f64,
    sweep: f64,
}

impl CornerArc {
    /// The arc's point at `s` (0 the first tangent point, 1 the second).
    fn point(&self, s: f64) -> Point2 {
        let a = self.start + self.sweep * s;
        Point2::new(
            self.centre.x + self.radius * a.cos(),
            self.centre.y + self.radius * a.sin(),
        )
    }
}

pub(super) fn corner_arc(prev: Point2, v: Point2, next: Point2, r: f64) -> CornerArc {
    let unit = |a: Point2, b: Point2| {
        let l = a.distance(b);
        Point2::new((b.x - a.x) / l, (b.y - a.y) / l)
    };
    let e1 = unit(v, prev);
    let e2 = unit(v, next);
    let cos_t = (e1.x * e2.x + e1.y * e2.y).clamp(-1.0, 1.0);
    let theta = cos_t.acos();
    let half = theta / 2.0;
    let max_t = (v.distance(prev).min(v.distance(next))) / 2.0;
    let t = (r / half.tan()).min(max_t);
    let rr = t * half.tan();
    let t1 = Point2::new(v.x + e1.x * t, v.y + e1.y * t);
    let bis = Point2::new(e1.x + e2.x, e1.y + e2.y);
    let bl = bis.x.hypot(bis.y);
    let c = Point2::new(
        v.x + bis.x / bl * rr / half.sin(),
        v.y + bis.y / bl * rr / half.sin(),
    );
    CornerArc {
        t,
        centre: c,
        radius: rr,
        start: (t1.y - c.y).atan2(t1.x - c.x),
        sweep: PI - theta,
    }
}

/// A point to draw, rounded to the millimetre: what the editor draws is
/// sent with every calculation, and 17 digits a coordinate made a job at
/// the limits answer 12 MB (audit r2 ARCH-003). Lengths and areas are
/// worked out from the exact outline, never from these points.
pub(super) fn mm(p: [f64; 3]) -> [f64; 3] {
    p.map(|v| (v * 1000.0).round() / 1000.0)
}

/// Rounds the corners of a convex counter-clockwise polygon by `r`
/// (clamped to what each corner allows), arcs at `step`.
pub(super) fn fillet(corners: &[Point2], r: f64, step: f64) -> Outline {
    let n = corners.len();
    if r <= 0.0 || n < 3 {
        return Outline {
            points: corners.to_vec(),
            sharp: (0..n).collect(),
            normals: Vec::new(),
        };
    }
    let mut points = Vec::new();
    let mut normals = Vec::new();
    for i in 0..n {
        let arc = corner_arc(
            corners[(i + n - 1) % n],
            corners[i],
            corners[(i + 1) % n],
            r,
        );
        let k = ((arc.sweep / step).ceil() as usize).max(1);
        for j in 0..=k {
            let p = arc.point(j as f64 / k as f64);
            if points.last().is_none_or(|q: &Point2| q.distance(p) > 1e-9) {
                points.push(p);
                let a = arc.start + arc.sweep * j as f64 / k as f64;
                normals.push(Point2::new(a.cos(), a.sin()));
            }
        }
    }
    if points.len() > 1 && points[0].distance(points[points.len() - 1]) <= 1e-9 {
        points.pop();
        normals.pop();
    }
    Outline {
        points,
        sharp: Vec::new(),
        normals,
    }
}

pub(super) fn arc_points(
    a: (f64, f64),
    b: (f64, f64),
    bulge: f64,
    substeps: usize,
) -> Option<Profile> {
    let (dh, dz) = (b.0 - a.0, b.1 - a.1);
    let l = dh.hypot(dz);
    if !(l > EPS) || bulge.abs() > l / 2.0 + 1e-9 {
        return None;
    }
    // Normal of the chord pointing away from the axis (positive half
    // width): the chord rises, so (dz, -dh) has a positive first part.
    let (nh, nz) = (dz / l, -dh / l);
    let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let apex = (mid.0 + nh * bulge, mid.1 + nz * bulge);
    let s = bulge.abs().min(l / 2.0);
    let r = (l * l / 4.0 + s * s) / (2.0 * s);
    let sign = bulge.signum();
    let c = (apex.0 - nh * sign * r, apex.1 - nz * sign * r);
    // A curve too small for its radius (audit 2026-12-13 ERR-001) has no
    // arc to sample.
    if !(r.is_finite() && c.0.is_finite() && c.1.is_finite()) {
        return None;
    }
    let a0 = (a.1 - c.1).atan2(a.0 - c.0);
    let sweep = 4.0 * (2.0 * s / l).atan();
    // Turn the way that passes the apex half way.
    let am = (apex.1 - c.1).atan2(apex.0 - c.0);
    let dir = {
        let ccw = a0 + sweep / 2.0;
        let d = (ccw - am).rem_euclid(2.0 * PI);
        if d < 1e-6 || (2.0 * PI - d) < 1e-6 {
            1.0
        } else {
            -1.0
        }
    };
    let mut pts: Profile = (0..=substeps)
        .map(|i| {
            let t = a0 + dir * sweep * i as f64 / substeps as f64;
            (c.0 + r * t.cos(), c.1 + r * t.sin())
        })
        .collect();
    // Exact ends.
    pts[0] = a;
    pts[substeps] = b;
    pts.iter()
        .all(|p| p.0.is_finite() && p.1.is_finite())
        .then_some(pts)
}
