//! Joins the strips one edge swept into the outlines of its faces.

use crate::kernel::{Edge, Strip};
use crate::predicates::{ALIGNED_EPS, AREA_EPS, BESIDE_EPS, HEIGHT_EPS, POINT_EPS, V2};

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
            crate::work::tick(parts.len());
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
    // Directed boundary pieces: the sides of every strip, and what is left
    // of the bottoms and tops once strips lying on each other cancel.
    let mut segs: Vec<(Sz, Sz)> = Vec::new();
    let mut levels: Vec<f64> = Vec::new();
    for st in strips {
        let (a0, b0) = (s_of(st.a0), s_of(st.b0));
        let (a1, b1) = (s_of(st.a1), s_of(st.b1));
        segs.push((Sz { s: b0, z: st.z0 }, Sz { s: b1, z: st.z1 }));
        segs.push((Sz { s: a1, z: st.z1 }, Sz { s: a0, z: st.z0 }));
        crate::work::tick(levels.len());
        for z in [st.z0, st.z1] {
            if !levels.iter().any(|l| (l - z).abs() <= HEIGHT_EPS) {
                levels.push(z);
            }
        }
    }
    for &z in &levels {
        crate::work::tick(strips.len());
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
    // Chain the pieces into closed outlines. The pieces are found by
    // where they start, in cells larger than `near`, so a step asks only
    // the pieces nearby, in the order they were made.
    let cell = |p: Sz| {
        (
            (p.s / (8.0 * POINT_EPS)).floor() as i64,
            (p.z / (8.0 * HEIGHT_EPS)).floor() as i64,
        )
    };
    let mut starts: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    for (i, (a, _)) in segs.iter().enumerate() {
        starts.entry(cell(*a)).or_default().push(i);
    }
    let from_here = |p: Sz| {
        let (cs, cz) = cell(p);
        let mut found: Vec<usize> = (-1..=1)
            .flat_map(|ds| (-1..=1).map(move |dz| (cs.saturating_add(ds), cz.saturating_add(dz))))
            .filter_map(|c| starts.get(&c))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found
    };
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
            let here = from_here(at);
            crate::work::tick(1 + here.len());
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
            let Some(next) = here
                .iter()
                .copied()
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
                        let q = edge.point(p.s, p.z);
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
        crate::work::tick(1);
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

/// The outlines of what the polygons `polys` cover together: pieces of
/// one plane that lie side by side without lying on each other, each
/// counter-clockwise. Sides that two pieces share cancel; what is left is
/// chained into outlines. `None` where that gives no simple outlines (a
/// hole, an open chain, or another area than the pieces have).
pub fn union(polys: &[Vec<V2>]) -> Option<Vec<Vec<V2>>> {
    const EPS: f64 = 4.0 * POINT_EPS;
    struct On {
        o: V2,
        u: V2,
        fwd: Vec<(f64, f64)>,
        bwd: Vec<(f64, f64)>,
    }
    let mut lines: Vec<On> = Vec::new();
    for p in polys {
        let n = p.len();
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let Some(d) = (b - a).unit() else { continue };
            crate::work::tick(lines.len());
            let at = lines.iter().position(|l| {
                l.u.cross(d).abs() <= ALIGNED_EPS
                    && l.u.cross(a - l.o).abs() <= EPS
                    && l.u.cross(b - l.o).abs() <= EPS
            });
            let k = at.unwrap_or_else(|| {
                lines.push(On {
                    o: a,
                    u: d,
                    fwd: Vec::new(),
                    bwd: Vec::new(),
                });
                lines.len() - 1
            });
            let l = &mut lines[k];
            let (ta, tb) = (l.u.dot(a - l.o), l.u.dot(b - l.o));
            if tb > ta {
                l.fwd.push((ta, tb));
            } else {
                l.bwd.push((tb, ta));
            }
        }
    }
    let merged = |mut v: Vec<(f64, f64)>| -> Vec<(f64, f64)> {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f64, f64)> = Vec::new();
        for (a, b) in v {
            match out.last_mut() {
                Some(last) if a <= last.1 + POINT_EPS => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    };
    let mut segs: Vec<(V2, V2)> = Vec::new();
    for l in lines {
        let (fwd, bwd) = (merged(l.fwd), merged(l.bwd));
        for (a, b) in minus(&fwd, &bwd) {
            segs.push((l.o + l.u * a, l.o + l.u * b));
        }
        for (a, b) in minus(&bwd, &fwd) {
            segs.push((l.o + l.u * b, l.o + l.u * a));
        }
    }
    // A side shorter than the distance at which two corners are one is
    // a corner, left over where two pieces' corners differ by the noise
    // of the arithmetic.
    let near = |a: V2, b: V2| (a - b).len() <= 4.0 * EPS;
    segs.retain(|(a, b)| !near(*a, *b));
    let mut used = vec![false; segs.len()];
    let mut out: Vec<Vec<V2>> = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut ring = vec![segs[start].0];
        let mut at = segs[start].1;
        let mut closed = false;
        for _ in 0..segs.len() {
            crate::work::tick(segs.len());
            if near(at, ring[0]) {
                closed = true;
                break;
            }
            let back = at - *ring.last()?;
            let turn = |i: usize| {
                let d = segs[i].1 - at;
                back.cross(d).atan2(back.dot(d))
            };
            let next = (0..segs.len())
                .filter(|&i| !used[i] && near(segs[i].0, at))
                .max_by(|&a, &b| turn(a).total_cmp(&turn(b)))?;
            used[next] = true;
            ring.push(at);
            at = segs[next].1;
        }
        if !closed {
            return None;
        }
        // Without corners on the straight line between their neighbours,
        // and without corners that stand out of that line by less than a
        // sliver (a triangle under `BESIDE_EPS²` with no other corner in
        // it): where the pieces of two sweeps meet a few hundredths of a
        // millimetre apart, the sliver between them is no piece of either
        // (MODEL-014), and its sides are no jog in the outline.
        let mut i = 0;
        let mut quiet = 0;
        while ring.len() >= 3 && quiet < ring.len() {
            let n = ring.len();
            crate::work::tick(n);
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]);
            let (ab, bc) = (b - a, c - b);
            let sliver = || {
                let twice = ab.cross(bc);
                twice.abs() <= 2.0 * BESIDE_EPS * BESIDE_EPS
                    && n > 3
                    && !ring.iter().enumerate().any(|(k, &p)| {
                        k != i % n && k != (i + n - 1) % n && k != (i + 1) % n && within(p, a, b, c)
                    })
            };
            if near(a, b)
                || (ab.cross(bc).abs() <= POINT_EPS * (ab.len() + bc.len()) && ab.dot(bc) > 0.0)
                || sliver()
            {
                ring.remove(i % n);
                quiet = 0;
                if i >= ring.len() {
                    i = 0;
                }
            } else {
                i = (i + 1) % n;
                quiet += 1;
            }
        }
        if ring.len() < 3 {
            return None;
        }
        out.push(ring);
    }
    let area = |p: &[V2]| {
        (0..p.len())
            .map(|i| p[i].cross(p[(i + 1) % p.len()]))
            .sum::<f64>()
            / 2.0
    };
    let (mut whole, mut pieces) = (0.0, 0.0);
    for r in &out {
        let a = area(r);
        if a <= 0.0 {
            return None;
        }
        whole += a;
    }
    for p in polys {
        pieces += area(p);
    }
    ((whole - pieces).abs() <= AREA_EPS * pieces.abs().max(1.0)).then_some(out)
}

/// Whether `p` lies in the triangle `a`, `b`, `c` or on its sides.
fn within(p: V2, a: V2, b: V2, c: V2) -> bool {
    let (d1, d2, d3) = (
        (b - a).cross(p - a),
        (c - b).cross(p - b),
        (a - c).cross(p - c),
    );
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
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
