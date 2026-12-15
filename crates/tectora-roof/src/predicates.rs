//! Every geometric decision of the kernel and the tolerance it is made
//! with (`docs/spec/model.md`, MODEL-013). No other module compares
//! floating-point numbers against a tolerance of its own.

use std::ops::{Add, Mul, Neg, Sub};

/// Two points closer than this are one point, metres.
pub const POINT_EPS: f64 = 1e-7;
/// Two heights closer than this are one level, metres.
pub const HEIGHT_EPS: f64 = 1e-9;
/// Two unit directions whose cross product is below this are parallel.
pub const PARALLEL_EPS: f64 = 1e-9;
/// A length that changes slower than this per metre of height does not
/// change.
pub const RATE_EPS: f64 = 1e-12;
/// Two slopes (horizontal run per metre of height) closer than this are
/// one slope.
pub const SLOPE_EPS: f64 = 1e-12;

/// Two surfaces closer than this at a point are one surface there, and a
/// line this close to a surface lies in it, metres (MODEL-018).
pub const SURFACE_EPS: f64 = 1e-6;
/// How far beside a line its two sides are looked at.
pub const BESIDE_EPS: f64 = 1e-4;

/// Two faces on the two sides of an upright line are one plane where they
/// are this near each other, in metres and as the difference of their unit
/// normals (MODEL-021): heights and pitches come with four decimals, so two
/// planes meant as one differ by up to half of the last one.
pub const SEAM_EPS: f64 = 1e-4;
/// Two parallel faces this near each other, metres, are one plane as drawn
/// where a line between them is at stake (`MODEL-021`): an eave typed to
/// the centimetre is up to half of one off the plane it is meant to lie
/// in, and a step that low is not built.
/// The eave line of a wall without length this near the corner of the two
/// eave lines beside it passes through that corner as drawn.
pub const DRAWN_EPS: f64 = 5e-3;
/// Two eaves are at one height: neither wall stands back for the other,
/// and their overhangs are put on together (`MODEL-017`).
pub const LEVEL_EPS: f64 = 1e-9;

/// Two edges of face pieces whose unit directions cross by less than this
/// lie on one line, when their ends do (`faces::union`).
pub const ALIGNED_EPS: f64 = 1e-7;
/// Two areas that differ by less than this part of the larger, or of one
/// square metre, are one area: the checks of what faces cover (MODEL-014).
pub const AREA_EPS: f64 = 1e-6;

/// A line whose ends differ in height by no more than this, metres, and
/// which rises by less than `FLAT_GRADE` of its plan length, is horizontal
/// for its name (`MODEL-010`).
pub const FLAT_RISE: f64 = 5e-3;
/// See `FLAT_RISE`.
pub const FLAT_GRADE: f64 = 1e-2;

/// A point or vector in plan, metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V2 {
    pub x: f64,
    pub y: f64,
}

impl V2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn dot(self, o: V2) -> f64 {
        self.x * o.x + self.y * o.y
    }

    pub fn cross(self, o: V2) -> f64 {
        self.x * o.y - self.y * o.x
    }

    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// The vector turned a quarter turn to the left.
    pub fn left(self) -> V2 {
        V2::new(-self.y, self.x)
    }

    pub fn unit(self) -> Option<V2> {
        let l = self.len();
        (l > POINT_EPS && l.is_finite()).then(|| V2::new(self.x / l, self.y / l))
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        V2::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        V2::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for V2 {
    type Output = V2;
    fn mul(self, k: f64) -> V2 {
        V2::new(self.x * k, self.y * k)
    }
}

impl Neg for V2 {
    type Output = V2;
    fn neg(self) -> V2 {
        V2::new(-self.x, -self.y)
    }
}

pub fn same_point(a: V2, b: V2) -> bool {
    (a - b).len() <= POINT_EPS
}

pub fn same_height(a: f64, b: f64) -> bool {
    (a - b).abs() <= HEIGHT_EPS
}

/// A line of plan length `run` that rises `rise` is horizontal for its
/// name (`MODEL-010`).
pub fn flat(rise: f64, run: f64) -> bool {
    rise.abs() <= FLAT_RISE && rise.abs() < FLAT_GRADE * run
}

pub fn same_slope(a: f64, b: f64) -> bool {
    (a - b).abs() <= SLOPE_EPS
}

/// Unit directions `u` and `v` lie on parallel lines.
pub fn parallel(u: V2, v: V2) -> bool {
    u.cross(v).abs() < PARALLEL_EPS
}

/// Parallel and pointing the same way.
pub fn same_direction(u: V2, v: V2) -> bool {
    parallel(u, v) && u.dot(v) > 0.0
}

/// Parallel and pointing opposite ways.
pub fn opposite(u: V2, v: V2) -> bool {
    parallel(u, v) && u.dot(v) < 0.0
}

/// The square of the distance of `p` from the segment `a b`: what a hot
/// loop compares with the square of a tolerance.
pub fn segment_distance2(p: V2, a: V2, b: V2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let d = if l2 <= POINT_EPS * POINT_EPS {
        p - a
    } else {
        p - (a + ab * ((p - a).dot(ab) / l2).clamp(0.0, 1.0))
    };
    d.dot(d)
}

/// Distance of `p` from the segment `a b`.
pub fn segment_distance(p: V2, a: V2, b: V2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    if l2 <= POINT_EPS * POINT_EPS {
        return (p - a).len();
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).len()
}

/// `p` lies on the segment `a b`, its ends included.
pub fn on_segment(p: V2, a: V2, b: V2) -> bool {
    segment_distance(p, a, b) <= POINT_EPS
}

/// The point where the lines `n1·p = k1` and `n2·p = k2` meet; `None` for
/// parallel lines.
pub fn meet(n1: V2, k1: f64, n2: V2, k2: f64) -> Option<V2> {
    let det = n1.cross(n2);
    if det.abs() < PARALLEL_EPS {
        return None;
    }
    Some(V2::new(
        (k1 * n2.y - k2 * n1.y) / det,
        (n1.x * k2 - n2.x * k1) / det,
    ))
}

/// Signed area of a closed polygon, positive counter-clockwise.
pub fn signed_area(pts: &[V2]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    (0..n).map(|i| pts[i].cross(pts[(i + 1) % n])).sum::<f64>() / 2.0
}
