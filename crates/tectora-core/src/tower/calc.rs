//! The calculation of a tower's roof, tier by tier, and its eave band.

use super::*;

impl Tower {
    /// The eave band of a tower with an overhang over the base outline `o`
    /// (the tower's own axes, scale 1), the first tier's slope `g` at the
    /// shaft: the eave lies `overhang` out from every side, square to it
    /// (audit r3 MATH-001: it was the plan scaled, 1.5 m on the long sides
    /// of a 2 × 6 m tower for 0.5 m typed). Each side's roof runs on at its
    /// own slope `g · (width/2) / d`, `d` the side's distance from the axis
    /// (what the scaled tier has there), as a wall's roof runs on to its
    /// overhang line; so a rectangle's steeper sides end lower, and at a
    /// sharp corner the hip runs on where the two planes meet, the
    /// steeper plane taking the corner of the eave (a hip roof of two
    /// pitches). A rounded or round outline is swept by its normal.
    fn band(&self, o: &Outline, g: f64, depth_half: Option<f64>) -> Option<Band> {
        let pts = &o.points;
        let n = pts.len();
        if n < 3 {
            return None;
        }
        let (half, ov, z0) = (self.width / 2.0, self.overhang, self.base_height);
        let mut sharp = vec![false; n];
        for &k in &o.sharp {
            *sharp.get_mut(k)? = true;
        }
        let mut normals = Vec::with_capacity(n);
        let mut dist = Vec::with_capacity(n);
        let mut slopes = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let l = a.distance(b);
            if !(l > 1e-12) {
                return None;
            }
            // Outward: to the right of a counter-clockwise outline.
            let nn = Point2::new((b.y - a.y) / l, -(b.x - a.x) / l);
            let d = a.x * nn.x + a.y * nn.y;
            if !(d > EPS) {
                return None;
            }
            normals.push(nn);
            dist.push(d);
            slopes.push(g * half / d);
        }
        let mut eave = Vec::with_capacity(n);
        for k in 0..n {
            let ia = (k + n - 1) % n;
            let (na, nb) = (normals[ia], normals[k]);
            let (sa, sb) = (slopes[ia], slopes[k]);
            let v = pts[k];
            if sharp[k] {
                // The two eave lines meet `overhang` out from both sides.
                let c = na.x * nb.x + na.y * nb.y;
                if !(1.0 + c > 1e-9) {
                    return None;
                }
                let m = ov / (1.0 + c);
                let e = Point2::new(v.x + m * (na.x + nb.x), v.y + m * (na.y + nb.y));
                let (hi, lo) = (sa.max(sb), sa.min(sb));
                let det = 1.0 - c * c;
                // Where the planes meet, the hip, in the distances `u`
                // beyond each side: s_a·u_a = s_b·u_b; it reaches the
                // gentler side's eave (u = overhang) first.
                let hip = (hi - lo > 1e-12 * hi.max(1.0) && lo > 0.0 && det > 1e-12).then(|| {
                    let r = hi / lo;
                    let (ua, ub) = if sa > sb { (ov / r, ov) } else { (ov, ov / r) };
                    let alpha = (ua - c * ub) / det;
                    let beta = (ub - c * ua) / det;
                    let h = Point2::new(
                        v.x + alpha * na.x + beta * nb.x,
                        v.y + alpha * na.y + beta * nb.y,
                    );
                    // On the incoming side's eave line when that side is
                    // the gentler one.
                    (h, z0 - ov * lo, sa < sb)
                });
                eave.push(EaveVertex {
                    p: e,
                    z: z0 - ov * hi,
                    hip,
                });
            } else {
                // The curve's own normal, else the corner's bisector.
                let u = match o.normals.get(k) {
                    Some(&u) => u,
                    None => {
                        let (sx, sy) = (na.x + nb.x, na.y + nb.y);
                        let sl = sx.hypot(sy);
                        if !(sl > 1e-12) {
                            return None;
                        }
                        Point2::new(sx / sl, sy / sl)
                    }
                };
                let d = v.x * u.x + v.y * u.y;
                if !(d > EPS) {
                    return None;
                }
                eave.push(EaveVertex {
                    p: Point2::new(v.x + ov * u.x, v.y + ov * u.y),
                    z: z0 - ov * g * half / d,
                    hip: None,
                });
            }
        }
        // Each side's piece: between the shaft's side and its eave, cut at
        // the corners on the line from corner to eave corner; a planar
        // piece of the side's own plane between two sharp corners, else two
        // triangles at the corners' heights.
        let sec = |s: f64| (1.0 + s * s).sqrt();
        let mut piece = vec![0.0; n];
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, ea, eb) = (pts[i], pts[j], &eave[i], &eave[j]);
            piece[i] = if sharp[i] && sharp[j] {
                plan_area(&[a, b, eb.p, ea.p]) * sec(slopes[i])
            } else {
                // The surface swept by the normal, in BAND_STEPS strips
                // from the shaft to the eave (one strip is the trapezoid
                // rule across a twisted band, 0.2 % high on a corner).
                let at = |p: Point2, e: &EaveVertex, u: f64| {
                    [
                        p.x + (e.p.x - p.x) * u,
                        p.y + (e.p.y - p.y) * u,
                        z0 + (e.z - z0) * u,
                    ]
                };
                (0..BAND_STEPS)
                    .map(|m| {
                        let (u0, u1) = (
                            m as f64 / BAND_STEPS as f64,
                            (m + 1) as f64 / BAND_STEPS as f64,
                        );
                        let (a0, b0) = (at(a, ea, u0), at(b, eb, u0));
                        let (a1, b1) = (at(a, ea, u1), at(b, eb, u1));
                        triangle_area(a0, b0, b1) + triangle_area(a0, b1, a1)
                    })
                    .sum()
            };
        }
        // At a sharp corner of two slopes the hip leaves the line to the
        // eave corner: the triangle between them is the steeper plane's.
        for k in 0..n {
            if let Some((h, _, before)) = eave[k].hip {
                let ia = (k + n - 1) % n;
                let (steep, gentle) = if before { (k, ia) } else { (ia, k) };
                let t = plan_area(&[pts[k], eave[k].p, h]);
                piece[steep] += t * sec(slopes[steep]);
                piece[gentle] -= t * sec(slopes[gentle]);
            }
        }
        let area: f64 = piece.iter().sum();
        let depth_area: f64 = depth_half.map_or(0.0, |hy| {
            (0..n)
                .filter(|&i| (dist[i] - hy).abs() < (dist[i] - half).abs())
                .map(|i| piece[i])
                .sum()
        });
        // The eave line: each side's eave at its own height, and where a
        // steeper neighbour takes the corner its eave falls along this
        // side's line from the hip to the corner.
        let (mut length, mut perimeter) = (0.0, 0.0);
        for i in 0..n {
            let j = (i + 1) % n;
            let (ea, eb) = (&eave[i], &eave[j]);
            let plan = ea.p.distance(eb.p);
            perimeter += plan;
            let (mut za, mut zb, mut mid) = (ea.z, eb.z, plan);
            if sharp[i] {
                za = z0 - ov * slopes[i];
                if let Some((h, _, false)) = ea.hip {
                    let l = ea.p.distance(h);
                    length += l.hypot(ea.z - za);
                    mid -= l;
                }
            }
            if sharp[j] {
                zb = z0 - ov * slopes[i];
                if let Some((h, _, true)) = eb.hip {
                    let l = eb.p.distance(h);
                    length += l.hypot(eb.z - zb);
                    mid -= l;
                }
            }
            length += mid.max(0.0).hypot(zb - za);
        }
        let low = eave.iter().map(|e| e.z).fold(f64::INFINITY, f64::min);
        let hips: Vec<f64> = (0..n)
            .map(|k| {
                let (h, z) = eave[k]
                    .hip
                    .map_or((eave[k].p, eave[k].z), |(h, z, _)| (h, z));
                pts[k].distance(h).hypot(z0 - z)
            })
            .collect();
        let ok = [area, depth_area, length, perimeter, low]
            .iter()
            .all(|v| v.is_finite());
        ok.then_some(Band {
            area,
            depth_area,
            eave,
            slopes,
            length,
            perimeter,
            low,
            hips,
        })
    }

    /// Plan points along the eave of a tower with an overhang (about every
    /// 0.25 m) and the eave's height there; empty without an overhang or
    /// for a tower with problems. What the check for an eave under the
    /// roof around reads (audit r3 MATH-005).
    pub fn eave_samples(&self) -> Vec<(Point2, f64)> {
        if !(self.overhang > 0.0) || !self.problems().is_empty() {
            return Vec::new();
        }
        let (Some(g), Some(o)) = (self.overhang_slope(), self.outline(DRAW_ARC_STEP)) else {
            return Vec::new();
        };
        let Some(b) = self.band(&o, g, None) else {
            return Vec::new();
        };
        let n = b.eave.len();
        let sharp = |k: usize| o.sharp.contains(&k);
        let mut out = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, c) = (&b.eave[i], &b.eave[j]);
            let face = self.base_height - self.overhang * b.slopes[i];
            let k = ((a.p.distance(c.p) / 0.25).ceil() as usize).clamp(1, 64);
            for m in 0..k {
                let s = m as f64 / k as f64;
                let p = Point2::new(a.p.x + (c.p.x - a.p.x) * s, a.p.y + (c.p.y - a.p.y) * s);
                let z = if m == 0 {
                    a.z
                } else if sharp(i) && sharp(j) {
                    face
                } else {
                    a.z + (c.z - a.z) * s
                };
                out.push((self.place(p, 1.0), z));
            }
        }
        out
    }

    /// The roof profile of every tier as `(half width, height)` points,
    /// curved tiers in `substeps` chords, from the shaft up (the overhang's
    /// band is [`Tower::band`]); `None` when a tier's curve is more than a
    /// semicircle or the profile crosses the axis.
    pub(super) fn bare_profiles(&self, substeps: usize) -> Option<Vec<Profile>> {
        let mut out = Vec::with_capacity(self.tiers.len());
        let (mut h, mut z) = (self.width / 2.0, self.base_height);
        for t in &self.tiers {
            let (h1, z1) = (t.top_width / 2.0, z + t.rise);
            let pts = tier_points((h, z), (h1, z1), t.bulge, substeps)?;
            out.push(pts);
            (h, z) = (h1, z1);
        }
        Some(out)
    }

    /// The first tier whose curve [`Tower::bare_profiles`] refuses, and the
    /// largest curve of the same direction it takes, m, rounded down to
    /// the millimetre (audit r2: `tower_bulge` names the allowed value).
    pub(super) fn bulge_limit(&self) -> Option<(usize, f64)> {
        let (mut h, mut z) = (self.width / 2.0, self.base_height);
        for (k, t) in self.tiers.iter().enumerate() {
            let (a, b) = ((h, z), (t.top_width / 2.0, z + t.rise));
            if tier_points(a, b, t.bulge, FINE_ARC_SUBSTEPS).is_none() {
                // A straight tier always fits: halve the gap to the curve.
                let (mut lo, mut hi) = (0.0, t.bulge.abs());
                for _ in 0..40 {
                    let mid = (lo + hi) / 2.0;
                    if tier_points(a, b, mid * t.bulge.signum(), FINE_ARC_SUBSTEPS).is_some() {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                return Some((k, (lo * 1000.0).floor() / 1000.0));
            }
            (h, z) = b;
        }
        None
    }

    /// The tower's roof: every tier's area and lines, the flat top if the
    /// profile does not end in a point, and the rings to draw. `None` for a
    /// tower with problems ([`Tower::problems`]).
    pub fn calculate(&self) -> Option<TowerResult> {
        self.calculate_drawn(Detail::FULL)
    }

    /// [`Tower::calculate`] with the points to draw at `detail`; every
    /// figure is the same at any detail.
    pub fn calculate_drawn(&self, detail: Detail) -> Option<TowerResult> {
        if !self.problems().is_empty() {
            return None;
        }
        let fine = self.outline(FINE_ARC_STEP)?;
        let mut draw = self.outline(DRAW_ARC_STEP)?;
        // The hips are drawn up every sharp corner, whatever the rings.
        let hip_corners: Vec<Point2> = draw.sharp.iter().map(|&i| draw.points[i]).collect();
        // At most `detail.ring_points` points a ring: what the editor draws
        // is sent with every calculation (audit ARCH-001, r2 ARCH-003).
        let most = detail.ring_points.clamp(4, MAX_DRAW_POINTS);
        if draw.points.len() > most {
            let n = draw.points.len();
            draw.points = (0..most).map(|i| draw.points[i * n / most]).collect();
            if draw.normals.len() == n {
                draw.normals = (0..most).map(|i| draw.normals[i * n / most]).collect();
            } else {
                draw.normals.clear();
            }
            draw.sharp.clear();
        }
        let fine_profiles = self.bare_profiles(FINE_ARC_SUBSTEPS)?;
        let draw_profiles = self.bare_profiles(detail.substeps.clamp(1, DRAW_ARC_SUBSTEPS))?;
        let half = self.width / 2.0;
        let edges = fine.edges();
        // A rectangle that is not square has a second pitch on the sides
        // at distance depth/2.
        let depth_half = (self.shape == TowerShape::Rectangle
            && (self.depth_or_width() - self.width).abs() > 1e-9)
            .then(|| self.depth_or_width() / 2.0);
        // The overhang's band below the first tier, for the figures and to
        // draw (audit r3 MATH-001).
        let (band, draw_band) = if self.overhang > 0.0 {
            let g = self.overhang_slope()?;
            (
                Some(self.band(&fine, g, depth_half)?),
                Some(self.band(&draw, g, None)?),
            )
        } else {
            (None, None)
        };
        let perimeter = fine.perimeter();
        let plan_area = fine.area();
        let sharp_radii: Vec<f64> = fine
            .sharp
            .iter()
            .map(|&i| fine.points[i].x.hypot(fine.points[i].y))
            .collect();

        let mut tiers = Vec::with_capacity(self.tiers.len());
        for (ti, (t, prof)) in self.tiers.iter().zip(&fine_profiles).enumerate() {
            let (h0, z0) = prof[0];
            let (h1, z1) = prof[prof.len() - 1];
            let kind = if (h1 - h0).abs() <= EPS && !t.curved() && t.rise > EPS {
                TierKind::Wall
            } else {
                TierKind::Roof
            };
            let mut area = 0.0;
            let mut depth_area = 0.0;
            let mut hip = 0.0;
            for w in prof.windows(2) {
                let (ka, za) = (w[0].0 / half, w[0].1);
                let (kb, zb) = (w[1].0 / half, w[1].1);
                let dz = zb - za;
                let dk = kb - ka;
                for &(l, d) in &edges {
                    let a = (ka + kb) / 2.0 * l * dz.hypot(dk * d);
                    area += a;
                    if depth_half.is_some_and(|hy| (d - hy).abs() < (d - half).abs()) {
                        depth_area += a;
                    }
                }
                hip += dz.hypot(dk * sharp_radii.first().copied().unwrap_or(0.0));
            }
            let (mut bottom_height, mut bottom_perimeter) = (z0, perimeter * h0 / half);
            if let (0, Some(b)) = (ti, &band) {
                area += b.area;
                depth_area += b.depth_area;
                hip += fine
                    .sharp
                    .first()
                    .and_then(|&k| b.hips.get(k))
                    .copied()
                    .unwrap_or(0.0);
                bottom_height = b.low;
                bottom_perimeter = b.perimeter;
            }
            // Pitch of the sides at distance width/2 (all sides of a square,
            // polygon or circle; the x-facing sides of a rectangle), along
            // the tier's chord: 90° and more lean outward.
            // From the tier's own ends, the overhang's band left out: what a
            // typed pitch sets (`edit::towers::rise_for_pitch`).
            let pitch_deg = if t.rise <= EPS {
                0.0
            } else {
                ((z1 - z0).atan2(h0 - h1)).to_degrees()
            };
            let depth_sides = depth_half
                .filter(|_| kind == TierKind::Roof)
                .map(|hy| SidePitch {
                    pitch_deg: if t.rise <= EPS {
                        0.0
                    } else {
                        ((z1 - z0).atan2((h0 - h1) * hy / half)).to_degrees()
                    },
                    area: depth_area,
                });
            let hips = if kind == TierKind::Roof && t.rise > EPS {
                // All sharp corners of a regular shape are alike; a
                // rectangle's are too (they lie on its diagonals).
                fine.sharp.len()
            } else {
                0
            };
            tiers.push(TierResult {
                index: ti,
                kind,
                material: t.material,
                pitch_deg,
                area,
                depth_sides,
                bottom_height,
                top_height: z1,
                bottom_perimeter,
                top_perimeter: perimeter * h1 / half,
                hip_count: hips,
                hip_length: if hips > 0 { hip } else { 0.0 },
                rings: Vec::new(),
            });
        }

        // Rings to draw, from the coarse profile.
        let ring = |h: f64, z: f64| -> Vec<[f64; 3]> {
            draw.points
                .iter()
                .map(|&p| {
                    let q = self.place(p, h / half);
                    mm([q.x, q.y, z])
                })
                .collect()
        };
        for (tr, prof) in tiers.iter_mut().zip(&draw_profiles) {
            tr.rings = prof.iter().map(|&(h, z)| ring(h, z)).collect();
        }
        // The eave ring below the first tier's.
        let eave_ring = draw_band.as_ref().map(|b| {
            b.eave
                .iter()
                .map(|e| {
                    let q = self.place(e.p, 1.0);
                    mm([q.x, q.y, e.z])
                })
                .collect::<Vec<_>>()
        });
        if let (Some(r), Some(t)) = (&eave_ring, tiers.first_mut()) {
            t.rings.insert(0, r.clone());
        }

        // Lines: eaves where a roof tier starts above a wall or the shaft,
        // pitch breaks between roof tiers of different pitch, Pult where a
        // roof tier ends against a wall above, hips at sharp corners.
        // A tier of no size (no rise, the width of the tier below) is
        // passed over: it adds no line (audit r2 MATH-010).
        let live: Vec<usize> = (0..tiers.len())
            .filter(|&i| {
                let p = &fine_profiles[i];
                let ((h0, z0), (h1, z1)) = (p[0], p[p.len() - 1]);
                !((h1 - h0).abs() <= EPS && (z1 - z0).abs() <= EPS)
            })
            .collect();
        let mut lines = Vec::new();
        for (li, &i) in live.iter().enumerate() {
            let tr = &tiers[i];
            if tr.kind != TierKind::Roof {
                continue;
            }
            let below = li.checked_sub(1).map(|j| &tiers[live[j]]);
            let (bottom_h, bottom_z) = fine_profiles[i][0];
            match below {
                None if i == 0 && draw_band.is_some() => {
                    // The eave of the overhang, with the corners where a
                    // steeper side's eave falls to its corner.
                    let points = draw_band
                        .iter()
                        .flat_map(|b| &b.eave)
                        .flat_map(|e| {
                            let at = |p: Point2, z: f64| {
                                let q = self.place(p, 1.0);
                                mm([q.x, q.y, z])
                            };
                            let corner = at(e.p, e.z);
                            match e.hip {
                                Some((h, z, true)) => vec![at(h, z), corner],
                                Some((h, z, false)) => vec![corner, at(h, z)],
                                None => vec![corner],
                            }
                        })
                        .collect();
                    lines.push(TowerLine {
                        code: "T",
                        tier: i,
                        length: band.as_ref().map_or(0.0, |b| b.length),
                        points,
                        closed: true,
                        at_bottom: false,
                    });
                }
                None => {
                    lines.push(self.ring_line("T", i, bottom_h, bottom_z, &draw, half, perimeter))
                }
                Some(b) if b.kind == TierKind::Wall => {
                    lines.push(self.ring_line("T", i, bottom_h, bottom_z, &draw, half, perimeter))
                }
                Some(b)
                    if ((b.pitch_deg - tr.pitch_deg).abs() > 0.5 || b.area == 0.0)
                        && bottom_h > EPS =>
                {
                    let mut l = self.ring_line("c", i, bottom_h, bottom_z, &draw, half, perimeter);
                    l.at_bottom = true;
                    lines.push(l);
                }
                _ => {}
            }
            let (top_h, top_z) = fine_profiles[i][fine_profiles[i].len() - 1];
            let above = live.get(li + 1).map(|&j| &tiers[j]);
            if top_h > EPS {
                match above {
                    Some(a) if a.kind == TierKind::Wall => {
                        lines.push(self.ring_line("P", i, top_h, top_z, &draw, half, perimeter))
                    }
                    // The flat top.
                    None if tr.rise_positive() => {
                        lines.push(self.ring_line("c", i, top_h, top_z, &draw, half, perimeter))
                    }
                    _ => {}
                }
            }
            if tr.hip_count > 0 {
                for (j, &corner) in hip_corners.iter().enumerate() {
                    let mut points: Vec<[f64; 3]> = draw_profiles[i]
                        .iter()
                        .map(|&(h, z)| {
                            let q = self.place(corner, h / half);
                            mm([q.x, q.y, z])
                        })
                        .collect();
                    // Down to the eave of the overhang first.
                    let foot = fine
                        .sharp
                        .get(j)
                        .and_then(|&k| band.as_ref().filter(|_| i == 0)?.eave.get(k));
                    if let Some(e) = foot {
                        let (p, z) = e.hip.map_or((e.p, e.z), |(h, z, _)| (h, z));
                        let q = self.place(p, 1.0);
                        points.insert(0, mm([q.x, q.y, z]));
                    }
                    lines.push(TowerLine {
                        code: "G",
                        tier: i,
                        length: tr.hip_length,
                        points,
                        closed: false,
                        at_bottom: false,
                    });
                }
            }
        }

        let (last_h, last_z) = fine_profiles
            .last()
            .and_then(|p| p.last().copied())
            .unwrap_or((half, self.base_height));
        // A flat top straight on the shaft or on a vertical tier starts
        // with an eave, as a roof tier above a wall does (audit r2
        // MATH-007).
        let last_live = live.last().map(|&i| &tiers[i]);
        if last_h > EPS && last_live.is_none_or(|t| t.kind == TierKind::Wall) {
            let tier = live.last().copied().unwrap_or(0);
            lines.push(self.ring_line("T", tier, last_h, last_z, &draw, half, perimeter));
        }
        let cap = (last_h > EPS).then(|| TowerCap {
            area: plan_area * (last_h / half).powi(2),
            height: last_z,
            material: self
                .tiers
                .last()
                .map_or(DEFAULT_TOWER_MATERIAL, |t| t.material),
            ring: ring(last_h, last_z),
        });
        let result = TowerResult {
            top_height: self.top_height(),
            base_perimeter: perimeter,
            base_area: plan_area,
            tiers,
            cap,
            lines,
        };
        // A figure that is not a number is never a result (lesson
        // 2026-11-10; audit 2026-12-13 ERR-001): serde writes it as null
        // and the job no longer leaves the draft. The profile check of
        // `problems` (`tower_bulge`) refuses the non-finite points such a
        // figure would come from; this is the last guard.
        result.figures_finite().then_some(result)
    }

    /// A horizontal ring line at half width `h` and height `z`; its length
    /// from the fine outline.
    #[allow(clippy::too_many_arguments)]
    fn ring_line(
        &self,
        code: &'static str,
        tier: usize,
        h: f64,
        z: f64,
        draw: &Outline,
        half: f64,
        perimeter: f64,
    ) -> TowerLine {
        let points = draw
            .points
            .iter()
            .map(|&p| {
                let q = self.place(p, h / half);
                mm([q.x, q.y, z])
            })
            .collect();
        TowerLine {
            code,
            tier,
            length: perimeter * h / half,
            points,
            closed: true,
            at_bottom: false,
        }
    }
}

/// Strips across the overhang's band of a round or rounded outline.
pub(super) const BAND_STEPS: usize = 8;

/// The eave band of a tower with an overhang ([`Tower::band`]).
pub(super) struct Band {
    /// True area, m², and the part of it on a rectangle's depth sides.
    area: f64,
    depth_area: f64,
    /// The eave's corner at each corner of the outline.
    eave: Vec<EaveVertex>,
    /// Slope of each side's roof at the shaft.
    slopes: Vec<f64>,
    /// The eave line's true length and its plan length, m.
    length: f64,
    perimeter: f64,
    /// The lowest point of the eave, m above ground.
    low: f64,
    /// At each corner of the outline, the length of the hip from the shaft
    /// down to the eave, m.
    hips: Vec<f64>,
}

pub(super) struct EaveVertex {
    p: Point2,
    z: f64,
    /// Where the hip of a sharp corner of two slopes meets the eave of the
    /// gentler side: the point, its height, and whether that side is the
    /// one coming into the corner.
    hip: Option<(Point2, f64, bool)>,
}

/// The plan area of a polygon.
pub(super) fn plan_area(pts: &[Point2]) -> f64 {
    crate::geom::signed_area(pts).abs()
}

/// The area of a triangle in space.
pub(super) fn triangle_area(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let x = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt() / 2.0
}

/// Points of a circular arc from `a` to `b` in the profile plane
/// (half width, height) whose middle lies `bulge` from the chord, positive
/// away from the axis; `None` for more than a semicircle.
/// The profile of one tier from `a` to `b` (half width, height) with
/// `bulge`; `None` when the curve does not fit. Never across the axis, and
/// never above or below the tier's own heights: a dome would end in a
/// dimple over its top, a bell dip into the shaft (audit MATH-007).
pub(super) fn tier_points(
    a: (f64, f64),
    b: (f64, f64),
    bulge: f64,
    substeps: usize,
) -> Option<Profile> {
    // A curve below a micrometre is straight (audit 2026-12-13 ERR-001).
    let pts = if bulge.abs() < MIN_BULGE {
        vec![a, b]
    } else {
        arc_points(a, b, bulge, substeps)?
    };
    let (lo, hi) = (a.1.min(b.1) - 1e-6, a.1.max(b.1) + 1e-6);
    // `!(..)`: a point that is not a number is refused too.
    if pts
        .iter()
        .any(|&(ph, pz)| !(ph >= -1e-9 && pz >= lo && pz <= hi) || !ph.is_finite())
    {
        return None;
    }
    Some(pts.into_iter().map(|(ph, pz)| (ph.max(0.0), pz)).collect())
}
