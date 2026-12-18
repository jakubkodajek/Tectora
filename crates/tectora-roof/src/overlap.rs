//! The plan area two polygons have in common. A polygon is the signed sum
//! of the triangles from its first corner to its sides, so the area in
//! common is the signed sum over the pairs of triangles, and two triangles
//! are clipped against each other as convex shapes. No polygon is ever cut
//! along another, so sides that lie on each other need no special care.

use crate::predicates::V2;

/// A half-plane `n·p >= c`.
#[derive(Debug, Clone, Copy)]
pub struct Half {
    pub n: V2,
    pub c: f64,
}

/// The part of the convex polygon `poly` in `half`.
fn clip(poly: &[V2], half: Half, out: &mut Vec<V2>) {
    out.clear();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = (half.n.dot(a) - half.c, half.n.dot(b) - half.c);
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
}

fn area(poly: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..poly.len() {
        s += poly[i].cross(poly[(i + 1) % poly.len()]);
    }
    0.5 * s
}

/// The triangles of `poly`, counter-clockwise, each with the sign it
/// counts with.
fn fan(poly: &[V2]) -> Vec<([V2; 3], f64)> {
    let mut out = Vec::new();
    for i in 1..poly.len().saturating_sub(1) {
        let t = [poly[0], poly[i], poly[i + 1]];
        let a = area(&t);
        if a > 0.0 {
            out.push((t, 1.0));
        } else if a < 0.0 {
            out.push(([t[0], t[2], t[1]], -1.0));
        }
    }
    out
}

/// The plan area `a` and `b` have in common, within `within` if given.
/// Both are taken counter-clockwise or both clockwise.
pub fn common(a: &[V2], b: &[V2], within: Option<Half>) -> f64 {
    let (fa, fb) = (fan(a), fan(b));
    let (mut p, mut q) = (Vec::with_capacity(8), Vec::with_capacity(8));
    let mut sum = 0.0;
    for (ta, sa) in &fa {
        crate::work::tick(4 * fb.len());
        for (tb, sb) in &fb {
            p.clear();
            p.extend_from_slice(ta);
            for k in 0..3 {
                let (u, v) = (tb[k], tb[(k + 1) % 3]);
                let n = (v - u).left();
                clip(&p, Half { n, c: n.dot(u) }, &mut q);
                std::mem::swap(&mut p, &mut q);
            }
            if let Some(h) = within {
                clip(&p, h, &mut q);
                std::mem::swap(&mut p, &mut q);
            }
            if p.len() >= 3 {
                sum += sa * sb * area(&p);
            }
        }
    }
    sum
}

/// The plan area three polygons have in common. All are taken
/// counter-clockwise or all clockwise.
pub fn common3(a: &[V2], b: &[V2], c: &[V2]) -> f64 {
    let (fa, fb, fc) = (fan(a), fan(b), fan(c));
    let (mut p, mut q) = (Vec::with_capacity(12), Vec::with_capacity(12));
    let mut sum = 0.0;
    for (ta, sa) in &fa {
        crate::work::tick(7 * fb.len() * fc.len());
        for (tb, sb) in &fb {
            for (tc, sc) in &fc {
                p.clear();
                p.extend_from_slice(ta);
                for t in [tb, tc] {
                    for k in 0..3 {
                        let (u, v) = (t[k], t[(k + 1) % 3]);
                        let n = (v - u).left();
                        clip(&p, Half { n, c: n.dot(u) }, &mut q);
                        std::mem::swap(&mut p, &mut q);
                    }
                }
                if p.len() >= 3 {
                    sum += sa * sb * sc * area(&p);
                }
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(p: &[(f64, f64)]) -> Vec<V2> {
        p.iter().map(|&(x, y)| V2::new(x, y)).collect()
    }

    #[test]
    fn the_common_area_of_an_l_and_a_square() {
        // An L of area 3 and a square over its inside corner: the square
        // has three of its four quarters on the L.
        let l = v(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (0.0, 2.0),
        ]);
        let s = v(&[(0.5, 0.5), (1.5, 0.5), (1.5, 1.5), (0.5, 1.5)]);
        assert!((common(&l, &s, None) - 0.75).abs() < 1e-12);
        assert!((common(&l, &l, None) - 3.0).abs() < 1e-12);
        // Sides on each other: nothing in common.
        let beside = v(&[(2.0, 0.0), (3.0, 0.0), (3.0, 1.0), (2.0, 1.0)]);
        assert!(common(&l, &beside, None).abs() < 1e-12);
        // The half of it left of x = 1.
        let half = Half {
            n: V2::new(-1.0, 0.0),
            c: -1.0,
        };
        assert!((common(&l, &l, Some(half)) - 2.0).abs() < 1e-12);
        // Three: the square, the L and the L again.
        assert!((common3(&l, &s, &l) - 0.75).abs() < 1e-12);
    }
}
