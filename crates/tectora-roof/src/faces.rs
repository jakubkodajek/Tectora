//! Joins the strips one edge swept into the outlines of its faces.

use crate::kernel::{Edge, Strip};
use crate::predicates::{HEIGHT_EPS, POINT_EPS, V2};

/// A point of a face in the coordinates of its edge: `s` along the edge's
/// axis, `z` the height.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sz {
    s: f64,
    z: f64,
}

fn near(a: Sz, b: Sz) -> bool {
    (a.s - b.s).abs() <= 4.0 * POINT_EPS && (a.z - b.z).abs() <= 4.0 * HEIGHT_EPS
}

/// The parts of `[lo, hi]` intervals in `keep` not covered by `cut`.
fn minus(keep: &[(f64, f64)], cut: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(lo, hi) in keep {
        let mut parts = vec![(lo, hi)];
        for &(c0, c1) in cut {
            let mut next = Vec::new();
            for (a, b) in parts {
                if c1 <= a + POINT_EPS || c0 >= b - POINT_EPS {
                    next.push((a, b));
                    continue;
                }
                if c0 > a + POINT_EPS {
                    next.push((a, c0));
                }
                if c1 < b - POINT_EPS {
                    next.push((c1, b));
                }
            }
            parts = next;
        }
        out.extend(parts);
    }
    out
}

/// The outlines of the faces the strips of one edge and one profile
/// segment make up, counter-clockwise in `(s, z)`, as 3D points.
pub fn outlines(edge: &Edge, strips: &[&Strip]) -> Vec<Vec<[f64; 3]>> {
    let s_of = |p: V2| p.dot(edge.axis);
    let seg = strips.first().map_or(0, |s| s.seg);
    // Directed boundary pieces: the sides of every strip, and what is left
    // of the bottoms and tops once strips lying on each other cancel.
    let mut segs: Vec<(Sz, Sz)> = Vec::new();
    let mut levels: Vec<f64> = Vec::new();
    for st in strips {
        let (a0, b0) = (s_of(st.a0), s_of(st.b0));
        let (a1, b1) = (s_of(st.a1), s_of(st.b1));
        segs.push((Sz { s: b0, z: st.z0 }, Sz { s: b1, z: st.z1 }));
        segs.push((Sz { s: a1, z: st.z1 }, Sz { s: a0, z: st.z0 }));
        for z in [st.z0, st.z1] {
            if !levels.iter().any(|l| (l - z).abs() <= HEIGHT_EPS) {
                levels.push(z);
            }
        }
    }
    for &z in &levels {
        let bottoms: Vec<(f64, f64)> = strips
            .iter()
            .filter(|st| (st.z0 - z).abs() <= HEIGHT_EPS)
            .map(|st| (s_of(st.a0), s_of(st.b0)))
            .filter(|(a, b)| b - a > POINT_EPS)
            .collect();
        let tops: Vec<(f64, f64)> = strips
            .iter()
            .filter(|st| (st.z1 - z).abs() <= HEIGHT_EPS)
            .map(|st| (s_of(st.a1), s_of(st.b1)))
            .filter(|(a, b)| b - a > POINT_EPS)
            .collect();
        for (a, b) in minus(&bottoms, &tops) {
            segs.push((Sz { s: a, z }, Sz { s: b, z }));
        }
        for (a, b) in minus(&tops, &bottoms) {
            segs.push((Sz { s: b, z }, Sz { s: a, z }));
        }
    }
    segs.retain(|(a, b)| !near(*a, *b));
    // Chain the pieces into closed outlines.
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut ring = vec![segs[start].0];
        let mut at = segs[start].1;
        let mut closed = false;
        for _ in 0..segs.len() {
            if near(at, ring[0]) {
                closed = true;
                break;
            }
            // Where outlines touch in a point, the piece that turns
            // furthest left stays with this outline.
            let from = *ring.last().unwrap_or(&at);
            let back = V2::new(at.s - from.s, at.z - from.z);
            let turn = |i: usize| {
                let d = V2::new(segs[i].1.s - at.s, segs[i].1.z - at.z);
                back.cross(d).atan2(back.dot(d))
            };
            let Some(next) = (0..segs.len())
                .filter(|&i| !used[i] && near(segs[i].0, at))
                .max_by(|&a, &b| turn(a).total_cmp(&turn(b)))
            else {
                break;
            };
            used[next] = true;
            ring.push(at);
            at = segs[next].1;
        }
        if !closed {
            // An open chain: left out, and the cover check of the roof
            // refuses the result.
            continue;
        }
        let ring = tidy(ring);
        if ring.len() >= 3 {
            out.push(
                ring.iter()
                    .map(|p| {
                        let q = edge.point_of(seg, p.s, p.z);
                        [q.x, q.y, p.z]
                    })
                    .collect(),
            );
        }
    }
    out
}

/// Drops corners that lie on the straight line between their neighbours.
/// Along one profile segment a straight line in `(s, z)` is straight in
/// space.
fn tidy(mut ring: Vec<Sz>) -> Vec<Sz> {
    let mut i = 0;
    let mut since_change = 0;
    while ring.len() >= 3 && since_change < ring.len() {
        let n = ring.len();
        let (a, b, c) = (ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]);
        let (ab, bc) = (V2::new(b.s - a.s, b.z - a.z), V2::new(c.s - b.s, c.z - b.z));
        let straight =
            ab.cross(bc).abs() <= POINT_EPS * (ab.len() + bc.len()).max(1.0) && ab.dot(bc) > 0.0;
        if near(a, b) || straight {
            ring.remove(i % n);
            since_change = 0;
            if i >= ring.len() {
                i = 0;
            }
        } else {
            i = (i + 1) % n;
            since_change += 1;
        }
    }
    ring
}

/// Area of a planar polygon in space (Newell).
pub fn area3(poly: &[[f64; 3]]) -> f64 {
    let n = poly.len();
    let mut s = [0.0f64; 3];
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        s[0] += a[1] * b[2] - a[2] * b[1];
        s[1] += a[2] * b[0] - a[0] * b[2];
        s[2] += a[0] * b[1] - a[1] * b[0];
    }
    (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt() / 2.0
}

/// Signed plan area of a polygon in space, positive counter-clockwise seen
/// from above.
pub fn plan_area(poly: &[[f64; 3]]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        / 2.0
}
