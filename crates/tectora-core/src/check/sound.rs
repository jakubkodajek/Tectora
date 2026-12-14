//! The acceptance rule for a roof that is not the standard result
//! ([`sound`] with its [`Fit`]).

use super::*;

/// How closely a roof that is not the standard result must follow its own
/// geometry before it is shown ([`sound`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// A face's slope against the pitch it reports, degrees.
    pub pitch: f64,
    /// A face corner out of the face's plane, m.
    pub planar: f64,
}

impl Fit {
    /// A roof from one calculation.
    pub const STANDARD: Fit = Fit {
        pitch: 0.05,
        planar: 1e-3,
    };
    /// A roof joined from two buildings: the join snaps corners to whole
    /// centimetres of the joined model, which leaves faces up to a
    /// centimetre out of their plane on a building turned out of the axes
    /// (the same join of two buildings drawn by hand gives the same
    /// faces).
    pub const JOINED: Fit = Fit {
        pitch: 0.1,
        planar: 0.012,
    };
}

/// A line end this close to a face side lies on it, m (the core merges
/// points within 2 cm).
pub(super) const NEAR: f64 = 0.025;
/// Area a face may differ from its polygon per metre of its outline, m
/// (merged corners leave slivers).
pub(super) const SLIVER: f64 = 0.02;
/// A face corner this close to a side it does not belong to makes the
/// outline touch itself, m.
pub(super) const SPIKE: f64 = 2e-3;
/// A face's plane at its wall's eave line against the wall's eave height, m.
pub(super) const EAVE_TOL: f64 = 0.01;
/// Share of the eave outline the faces may cover more than once where
/// eaves differ in height (a higher roof's overhang over a lower roof; the
/// largest of 150 measured wing roofs is 2.6 %).
pub(super) const OVER_COVER: f64 = 0.03;

pub(super) fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn norm3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Distance of `p` from the segment `a`-`b` in space.
pub(super) fn seg_dist3(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = sub3(b, a);
    let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if l2 == 0.0 {
        return norm3(sub3(p, a));
    }
    let ap = sub3(p, a);
    let t = ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / l2).clamp(0.0, 1.0);
    norm3(sub3(
        p,
        [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t],
    ))
}

/// Whether segment `p`-`q` runs along segment `a`-`b`: its middle is on
/// `a`-`b` and the two are parallel.
pub(super) fn along(a: [f64; 3], b: [f64; 3], p: [f64; 3], q: [f64; 3]) -> bool {
    let len = norm3(sub3(q, p));
    let m = [
        (p[0] + q[0]) / 2.0,
        (p[1] + q[1]) / 2.0,
        (p[2] + q[2]) / 2.0,
    ];
    len > 0.0
        && seg_dist3(m, a, b) < NEAR
        && norm3(cross3(sub3(b, a), sub3(q, p))) <= NEAR * norm3(sub3(b, a))
}

/// The first roof plane of wall `i` of `part` as (outward normal, height
/// of the plane over the wall line), `None` for a gable, a direction
/// marker or a wall without length.
pub(super) fn wall_plane(part: &RoofPart, i: usize) -> Option<((f64, f64), f64)> {
    let n = part.edges.len();
    let e = part.edges.get(i)?;
    let b = part.edges.get((i + 1) % n)?.start;
    let (dx, dy) = (b.x - e.start.x, b.y - e.start.y);
    let len = dx.hypot(dy);
    let sloped = e.pitch_deg > 0.0 && e.pitch_deg < crate::model::GABLE_PITCH_DEG;
    (sloped && len > IN_LINE && len.is_finite() && e.direction_rad.is_none()).then(|| {
        (
            (dy / len, -dx / len),
            e.eave_height + e.pitch_deg.to_radians().tan() * e.overhang,
        )
    })
}

/// Whether `p` lies in the overhang strip of the wall of `face`: between
/// the wall's line and its eave line.
pub(super) fn in_overhang_strip(part: &RoofPart, face: &RoofFace, p: Coord<f64>) -> bool {
    let n = part.edges.len();
    let (Some(e), Some(next)) = (
        part.edges.get(face.edge),
        part.edges.get((face.edge + 1) % n.max(1)),
    ) else {
        return false;
    };
    let (a, b) = (e.start, next.start);
    let len = a.distance(b);
    if len <= 1e-6 {
        return false;
    }
    let out = ((p.x - a.x) * (b.y - a.y) - (p.y - a.y) * (b.x - a.x)) / len;
    out >= -NEAR && out <= e.overhang + NEAR
}

/// Plan area of the overlaps of two faces where one lies clear above the
/// other (at least [`crate::coplanar::MERGE_TOL`]) at every corner of the
/// overlap and the overlap lies in the upper face's own overhang strip,
/// between its wall's line and its eave line. Nothing else explains a plan
/// area covered more than once.
pub(super) fn explained_overlap(part: &RoofPart, geo: &RoofGeometry) -> f64 {
    let faces: Vec<&RoofFace> = roof_faces(geo).collect();
    let plans: Vec<MultiPolygon<f64>> = faces
        .iter()
        .map(|f| MultiPolygon::new(vec![to_geo(&plan(f))]))
        .collect();
    let planes: Vec<Option<[f64; 3]>> = faces.iter().map(|f| plane_of(&f.polygon)).collect();
    let in_strip = |face: &RoofFace, p: Coord<f64>| in_overhang_strip(part, face, p);
    let mut sum = 0.0;
    for i in 0..faces.len() {
        for j in i + 1..faces.len() {
            let (Some(pi), Some(pj)) = (planes[i], planes[j]) else {
                continue;
            };
            for piece in plans[i].intersection(&plans[j]) {
                let a = piece.unsigned_area();
                if a < MIN_PIECE {
                    continue;
                }
                let ring = &piece.exterior().0;
                let pts = &ring[..ring.len().saturating_sub(1)];
                let diff = |p: &Coord<f64>| {
                    (pi[0] - pj[0]) * p.x + (pi[1] - pj[1]) * p.y + (pi[2] - pj[2])
                };
                let clear = crate::coplanar::MERGE_TOL;
                let (upper, ok) = if pts.iter().all(|p| diff(p) >= clear) {
                    (faces[i], true)
                } else if pts.iter().all(|p| diff(p) <= -clear) {
                    (faces[j], true)
                } else {
                    (faces[i], false)
                };
                if ok && !pts.is_empty() && pts.iter().all(|&p| in_strip(upper, p)) {
                    sum += a;
                }
            }
        }
    }
    sum
}

/// Share of a face's plan that other faces of the roof must lie under
/// before the face stands over the roof instead of being part of it.
pub(super) const OVER_ROOF: f64 = 0.9;

/// Plan area of the faces of one building's roof that stand over the
/// roof: nearly all of the face ([`OVER_ROOF`]) lies above other faces of
/// the same roof, touching them at most along a line, and not in its own
/// wall's overhang strip. A roof's faces lie side by side; only an
/// overhang reaches over a lower eave. The calculation leaves such faces
/// above the ridge for a pitch break at the ridge height (audit
/// MATH-001), and their area is in the roof total.
pub(super) fn faces_over_roof(part: &RoofPart, geo: &RoofGeometry) -> f64 {
    let faces: Vec<&RoofFace> = roof_faces(geo).collect();
    let plans: Vec<MultiPolygon<f64>> = faces
        .iter()
        .map(|f| MultiPolygon::new(vec![to_geo(&plan(f))]))
        .collect();
    let planes: Vec<Option<[f64; 3]>> = faces.iter().map(|f| plane_of(&f.polygon)).collect();
    let mut over = vec![0.0; faces.len()];
    for i in 0..faces.len() {
        for j in i + 1..faces.len() {
            let (Some(pi), Some(pj)) = (planes[i], planes[j]) else {
                continue;
            };
            for piece in plans[i].intersection(&plans[j]) {
                let a = piece.unsigned_area();
                if a < MIN_PIECE {
                    continue;
                }
                let ring = &piece.exterior().0;
                let pts = &ring[..ring.len().saturating_sub(1)];
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for p in pts {
                    let d = (pi[0] - pj[0]) * p.x + (pi[1] - pj[1]) * p.y + (pi[2] - pj[2]);
                    lo = lo.min(d);
                    hi = hi.max(d);
                }
                let upper = if lo >= -Z_TOL && hi > Z_TOL {
                    i
                } else if hi <= Z_TOL && lo < -Z_TOL {
                    j
                } else {
                    continue;
                };
                if !pts
                    .iter()
                    .all(|&p| in_overhang_strip(part, faces[upper], p))
                {
                    over[upper] += a;
                }
            }
        }
    }
    (0..faces.len())
        .map(|i| (plans[i].unsigned_area(), over[i]))
        .filter(|&(own, over)| own > MIN_PIECE && over >= OVER_ROOF * own)
        .map(|(own, _)| own)
        .sum()
}

/// Whether the roof `geo` of the building `part` (counter-clockwise,
/// without dormers, chimneys, openings and windows) is a sound roof of
/// these walls. Every result that is not the standard calculation's must
/// pass before it is shown: a wrong roof is worse than an error.
///
/// * there are faces, every one names a wall, is planar, lies at the pitch
///   it reports, and that pitch is one of its wall's;
/// * every area is finite, positive and the area of the face's polygon;
/// * a face at its wall's first pitch passes the wall line at the wall's
///   eave height (a roof that ignores an eave height fails here);
/// * every sloped wall has a face, or its plane is the plane of another
///   wall that has one (walls in line, planes joined);
/// * the faces cover the eave outline, and no more than it except where
///   eaves differ in height;
/// * every face side lies on a roof line and every roof line on a face
///   side; no face outline touches itself; no face ends along another
///   wall's eave line at another height; no two faces of one plane lie
///   side by side;
/// * [`check`] gives nothing but notices.
///
/// `Err` says what failed, for logs and tests.
pub fn sound(part: &RoofPart, geo: &RoofGeometry, fit: Fit) -> Result<(), String> {
    let n = part.edges.len();
    if geo.error.is_some() {
        return Err("calculation error".into());
    }
    if geo.faces.is_empty() {
        return Err("no faces".into());
    }
    let planes: Vec<_> = (0..n).map(|i| wall_plane(part, i)).collect();
    let mut has_face = vec![false; n];
    // Per face: its unit normal and a point, for the test of neighbours.
    let mut face_planes: Vec<([f64; 3], [f64; 3], usize)> = Vec::new();
    let mut plan_sum = 0.0;
    let mut sides = 0.0;
    let mut segs: Vec<([f64; 3], [f64; 3])> = Vec::new();
    for f in &geo.faces {
        let Some(e) = part.edges.get(f.edge) else {
            return Err("a face names no wall".into());
        };
        let m = f.polygon.len();
        if m < 3 || !f.polygon.iter().flatten().all(|v| v.is_finite()) {
            return Err(format!("face {}: no polygon", f.edge));
        }
        if !(f.area.is_finite() && f.area > 0.0 && f.deducted == 0.0) {
            return Err(format!("face {}: area {}", f.edge, f.area));
        }
        // Newell area vector.
        let mut av = [0.0; 3];
        let mut perim = 0.0;
        for i in 0..m {
            let (p, q) = (f.polygon[i], f.polygon[(i + 1) % m]);
            let c = cross3(p, q);
            av = [av[0] + c[0] / 2.0, av[1] + c[1] / 2.0, av[2] + c[2] / 2.0];
            perim += norm3(sub3(q, p));
        }
        let a3 = norm3(av);
        if a3 < 1e-6 {
            return Err(format!("face {}: empty polygon", f.edge));
        }
        if (f.area - a3).abs() > 1e-4 * a3 + 5e-4 + SLIVER * perim {
            return Err(format!(
                "face {}: area {} against polygon {a3}",
                f.edge, f.area
            ));
        }
        plan_sum += av[2].abs();
        let pitch = (av[2].abs() / a3).clamp(-1.0, 1.0).acos().to_degrees();
        if (pitch - f.pitch_deg).abs() > fit.pitch {
            return Err(format!(
                "face {}: lies at {pitch}, reports {}",
                f.edge, f.pitch_deg
            ));
        }
        let nrm = [av[0] / a3, av[1] / a3, av[2] / a3];
        let o = f.polygon[0];
        let off = f
            .polygon
            .iter()
            .map(|v| {
                let d = sub3(*v, o);
                (d[0] * nrm[0] + d[1] * nrm[1] + d[2] * nrm[2]).abs()
            })
            .fold(0.0, f64::max);
        if off > fit.planar {
            return Err(format!("face {}: not planar ({off} m)", f.edge));
        }
        let of_wall = (f.pitch_deg - e.pitch_deg).abs() <= fit.pitch
            || e.half_hip
                .as_ref()
                .is_some_and(|h| (f.pitch_deg - h.pitch_deg).abs() <= fit.pitch)
            || e.breaks
                .iter()
                .any(|b| (f.pitch_deg - b.pitch_deg).abs() <= fit.pitch);
        if !of_wall {
            return Err(format!(
                "face {}: pitch {} is not the wall's",
                f.edge, f.pitch_deg
            ));
        }
        // The plane at the wall line: the wall's eave height (plus the
        // rise over the overhang).
        if let Some((_, want)) = wall_plane(part, f.edge)
            .filter(|_| (f.pitch_deg - e.pitch_deg).abs() <= fit.pitch && nrm[2].abs() > 1e-6)
        {
            let b = part.edges[(f.edge + 1) % n].start;
            for p in [e.start, b] {
                let z = o[2] - (nrm[0] * (p.x - o[0]) + nrm[1] * (p.y - o[1])) / nrm[2];
                if (z - want).abs() > EAVE_TOL {
                    return Err(format!(
                        "face {}: {z} m over the wall line, the eave height gives {want}",
                        f.edge
                    ));
                }
            }
        }
        has_face[f.edge] = true;
        let up = if nrm[2] < 0.0 {
            [-nrm[0], -nrm[1], -nrm[2]]
        } else {
            nrm
        };
        face_planes.push((up, o, segs.len()));
        // A simple outline: no corner on a side it does not belong to (a
        // spike, a pinch point).
        // (Corners the core left a few millimetres apart are one corner.)
        let mut ring: Vec<[f64; 3]> = Vec::with_capacity(m);
        for v in &f.polygon {
            if ring
                .last()
                .is_none_or(|l| norm3(sub3(*v, *l)) >= 2.0 * SPIKE)
            {
                ring.push(*v);
            }
        }
        while ring.len() > 1 && norm3(sub3(ring[0], ring[ring.len() - 1])) < 2.0 * SPIKE {
            ring.pop();
        }
        let r = ring.len();
        for (i, v) in ring.iter().enumerate() {
            for j in 0..r {
                let apart = j != i && (j + 1) % r != i;
                if apart && seg_dist3(*v, ring[j], ring[(j + 1) % r]) < SPIKE {
                    return Err(format!("face {}: outline touches itself at {v:?}", f.edge));
                }
            }
        }
        for i in 0..m {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % m]);
            let len = norm3(sub3(b, a));
            if len < 1e-4 {
                continue;
            }
            // A side along another wall's eave line is that eave: a face
            // ending there at another height ends in the air under (or
            // over) that eave instead of at a wall.
            for (w, pl) in planes.iter().enumerate() {
                let (Some(_), true) = (pl, len >= NEAR && part.edges[w].overhang >= NEAR) else {
                    continue;
                };
                let (s, t) = (part.edges[w].start, part.edges[(w + 1) % n].start);
                let wl = s.distance(t);
                let (ux, uy) = ((t.x - s.x) / wl, (t.y - s.y) / wl);
                let ov = part.edges[w].overhang;
                // Across (outward) and along the wall, from its start.
                let at = |q: [f64; 3]| {
                    let (dx, dy) = (q[0] - s.x, q[1] - s.y);
                    (dx * uy - dy * ux - ov, dx * ux + dy * uy)
                };
                let ((ca, la), (cb, lb)) = (at(a), at(b));
                let mid = (la + lb) / 2.0;
                let on_eave_line =
                    ca.abs() < EAVE_TOL && cb.abs() < EAVE_TOL && mid > -ov && mid < wl + ov;
                let h = part.edges[w].eave_height;
                if on_eave_line && ((a[2] - h).abs() > NEAR || (b[2] - h).abs() > NEAR) {
                    return Err(format!(
                        "face {}: side {a:?}-{b:?} on wall {w}'s eave line is not at its eave height",
                        f.edge
                    ));
                }
            }
            sides += len;
            segs.push((a, b));
            if len >= NEAR && !geo.lines.iter().any(|l| along(l.a, l.b, a, b)) {
                return Err(format!("face {}: side {a:?}-{b:?} has no line", f.edge));
            }
        }
    }
    for l in &geo.lines {
        let on_side = l.length() < NEAR
            || segs
                .iter()
                .any(|&(a, b)| along(a, b, l.a, l.b) || along(l.a, l.b, a, b));
        if !on_side {
            return Err(format!(
                "{} line {:?}-{:?} bounds no face",
                l.dacad_code(),
                l.a,
                l.b
            ));
        }
    }
    // Two faces of one plane side by side are one face: a line between
    // them (a valley, a verge) is no roof line.
    for (i, &(ni, oi, si)) in face_planes.iter().enumerate() {
        for (j, &(nj, oj, sj)) in face_planes.iter().enumerate().skip(i + 1) {
            let same = ni[0] * nj[0] + ni[1] * nj[1] + ni[2] * nj[2] > 1.0 - 1e-6 && {
                let d = sub3(oj, oi);
                (d[0] * ni[0] + d[1] * ni[1] + d[2] * ni[2]).abs() < EAVE_TOL
            };
            if !same {
                continue;
            }
            let end = |k: usize| face_planes.get(k + 1).map_or(segs.len(), |f| f.2);
            let (mine, theirs) = (&segs[si..end(i)], &segs[sj..end(j)]);
            let shared = mine.iter().any(|&(a, b)| {
                norm3(sub3(b, a)) >= 2.0 * NEAR
                    && theirs
                        .iter()
                        .any(|&(c, d)| along(c, d, a, b) || along(a, b, c, d))
            });
            if shared {
                return Err(format!(
                    "faces {} and {} lie in one plane side by side",
                    geo.faces[i].edge, geo.faces[j].edge
                ));
            }
        }
    }
    // Every sloped wall has its roof.
    for i in 0..n {
        let Some((mi, ci)) = planes[i] else {
            continue;
        };
        if has_face[i] {
            continue;
        }
        let d = |k: usize, m: (f64, f64)| m.0 * part.edges[k].start.x + m.1 * part.edges[k].start.y;
        let shared = (0..n).any(|j| {
            let Some((mj, cj)) = planes[j] else {
                return false;
            };
            let tan = part.edges[i].pitch_deg.to_radians().tan();
            has_face[j]
                && mi.0 * mj.0 + mi.1 * mj.1 > 1.0 - PARALLEL_COS
                && (part.edges[i].pitch_deg - part.edges[j].pitch_deg).abs() <= SAME_PITCH
                && ((ci + tan * d(i, mi)) - (cj + tan * d(j, mi))).abs() <= EAVE_TOL
        });
        if !shared {
            return Err(format!("wall {i} has no roof face"));
        }
    }
    // Plan coverage of the eave outline.
    let mut outline = MultiPolygon::new(vec![]);
    for piece in eave_outline(part) {
        if piece.len() >= 3 && signed_area(&piece).abs() > 1e-12 {
            outline = outline.union(&MultiPolygon::new(vec![to_geo(&piece)]));
        }
    }
    let plan = outline.unsigned_area();
    let tiling = 1e-4 * plan.max(1.0) + 1e-3 * sides;
    let mut eaves = part
        .edges
        .iter()
        .filter(|e| !e.is_gable())
        .map(|e| e.eave_height);
    let first = eaves.next().unwrap_or(0.0);
    let level = eaves.all(|h| (h - first).abs() < 1e-9);
    let most = if level {
        plan + tiling
    } else {
        plan * (1.0 + OVER_COVER) + tiling
    };
    if plan_sum < plan - tiling {
        return Err(format!("faces cover {plan_sum} m2 of {plan} m2 in plan"));
    }
    // Above the cap (a share measured on single wings) only an excess that
    // is fully explained passes: higher overhangs lying over lower roofs.
    if plan_sum > most && (level || plan_sum - plan > explained_overlap(part, geo) + tiling) {
        return Err(format!("faces cover {plan_sum} m2 of {plan} m2 in plan"));
    }
    let warnings: Vec<RoofWarning> = check(std::slice::from_ref(part), std::slice::from_ref(geo))
        .into_iter()
        .flatten()
        .chain(geo.warnings.iter().cloned())
        // Notes on the input (audit r24: a break on a gable, a building of
        // gables only, a face of two corners) say nothing of the roof's
        // geometry: they never refuse a roof.
        // A join that needed a repair (`join_corrected`) is a notice for the
        // user, but no sound roof here, as before (review r2 UX-103).
        .filter(|w| {
            (!w.kind.is_notice() || w.kind == WarningKind::JoinCorrected)
                && !matches!(
                    w.kind,
                    WarningKind::MergedWalls
                        | WarningKind::BreakOnGable
                        | WarningKind::BreakBelowHalfHip
                        | WarningKind::NoEaveWall
                        | WarningKind::GableInLine
                        | WarningKind::StackedAtEave
                        | WarningKind::ManualFaceTooFewCorners
                )
        })
        .collect();
    if let Some(w) = warnings.first() {
        return Err(format!("warning {:?} {}", w.kind, w.value));
    }
    Ok(())
}
