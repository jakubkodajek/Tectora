//! Where a tower's shaft meets the calculated roofs.

use super::*;

/// The height of the roof at a plan point: the highest face that holds
/// it, `None` beside the roofs.
pub fn roof_height_at(geos: &[crate::result::RoofGeometry], p: Point2) -> Option<f64> {
    roof_height_near(geos, p, p)
}

/// The height at `at` of the roof face that holds `probe` (the highest of
/// them), `None` when no face holds it: the plane of the face just outside
/// a shaft, read on the shaft's edge (audit r2 MATH-009).
pub(super) fn roof_height_near(
    geos: &[crate::result::RoofGeometry],
    probe: Point2,
    at: Point2,
) -> Option<f64> {
    let mut best: Option<f64> = None;
    for f in geos.iter().flat_map(|g| &g.faces) {
        if f.polygon.len() < 3 || f.pitch_deg >= 89.9 {
            continue;
        }
        let plan: Vec<Point2> = f.polygon.iter().map(|v| Point2::new(v[0], v[1])).collect();
        if !point_in(&plan, probe) {
            continue;
        }
        // The face's plane from Newell's normal.
        let (mut nx, mut ny, mut nz) = (0.0, 0.0, 0.0);
        let n = f.polygon.len();
        for i in 0..n {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % n]);
            nx += (a[1] - b[1]) * (a[2] + b[2]);
            ny += (a[2] - b[2]) * (a[0] + b[0]);
            nz += (a[0] - b[0]) * (a[1] + b[1]);
        }
        if nz.abs() < 1e-12 {
            continue;
        }
        let o = f.polygon[0];
        let z = o[2] - (nx * (at.x - o[0]) + ny * (at.y - o[1])) / nz;
        if z.is_finite() {
            best = Some(best.map_or(z, |b: f64| b.max(z)));
        }
    }
    best
}

pub(super) fn point_in(poly: &[Point2], p: Point2) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Where a tower's shaft meets the roofs: the roof height at each corner of
/// its footprint (just outside it; the ground, 0 m, beside the roofs) and
/// the area of the shaft's walls from there up to the tower's base.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shaft {
    /// The footprint's corners where the shaft leaves the roof or the
    /// ground.
    pub bottom: Vec<[f64; 3]>,
    /// Area of the shaft's walls above the roof, m².
    pub wall_area: f64,
    /// Whether the shaft stands in a roof at all.
    pub on_roof: bool,
    /// Whether some of the roof around it is higher than the tower's base.
    pub base_below_roof: bool,
    /// Whether the roof around it is higher than the eave its overhang
    /// carries down and out (audit r3 MATH-005).
    pub eave_below_roof: bool,
    /// The shaft stands in a building whose roof is not calculated (an
    /// error, or input the calculation left out): it is not beside the
    /// roofs, and its walls have no figure (`wall_area` is 0) until that
    /// roof is (audit ERR-005).
    pub roof_failed: bool,
}

/// Whether the shaft `fp` (or the axis `centre`) reaches a part of
/// `project` with roofed walls that has no roof face in `geos` (same order
/// as `project.parts`): its roof failed or was left out. Reaching is a
/// point within the walls or within the part's largest overhang of them
/// (audit r2 ERR-003: a turret at the wall line with its axis outside).
pub(super) fn in_failed_building(
    project: &crate::Project,
    geos: &[crate::result::RoofGeometry],
    centre: Point2,
    fp: &[Point2],
) -> bool {
    project.parts.iter().enumerate().any(|(i, part)| {
        let roofed = part.edges.iter().any(|e| !e.is_gable());
        let failed = geos
            .get(i)
            .is_none_or(|g| g.error.is_some() || g.faces.is_empty());
        if !(roofed && failed && part.edges.len() >= 3) {
            return false;
        }
        let outline = part.outline();
        let reach = part
            .edges
            .iter()
            .map(|e| e.overhang)
            .filter(|o| o.is_finite())
            .fold(0.0, f64::max)
            + 1e-6;
        let shaft: Vec<Point2> = std::iter::once(centre).chain(fp.iter().copied()).collect();
        shaft
            .iter()
            .any(|&p| point_in(&outline, p) || distance_to_outline(&outline, p) <= reach)
            // A shaft over a whole corner of the building.
            || (fp.len() >= 3 && outline.iter().any(|&c| point_in(fp, c)))
    })
}

/// The plan distance of `p` from the closed polygon `poly`'s edges.
pub(super) fn distance_to_outline(poly: &[Point2], p: Point2) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let l2 = dx * dx + dy * dy;
            let s = if l2 > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance(Point2::new(a.x + dx * s, a.y + dy * s))
        })
        .fold(f64::MAX, f64::min)
}

/// The shaft of tower `t` on the calculated roofs `geos` of `project`.
pub fn shaft(t: &Tower, project: &crate::Project, geos: &[crate::result::RoofGeometry]) -> Shaft {
    let fp = t.footprint();
    let n = fp.len();
    let mut on_roof = false;
    let mut below = false;
    let mut bottom = Vec::with_capacity(n);
    for &p in &fp {
        // 5 cm outside, away from the axis: the face around the hole.
        let (dx, dy) = (p.x - t.center.x, p.y - t.center.y);
        let l = dx.hypot(dy).max(1e-9);
        let q = Point2::new(p.x + dx / l * 0.05, p.y + dy / l * 0.05);
        let z = match roof_height_near(geos, q, p) {
            Some(z) => {
                on_roof = true;
                z
            }
            None => 0.0,
        };
        if z > t.base_height + 1e-6 {
            below = true;
        }
        bottom.push([p.x, p.y, z.min(t.base_height)]);
    }
    // The walls from the roof up to the base, the roof height sampled
    // every 5 cm along each side (a ridge or hip under the shaft runs
    // between its corners: audit MATH-008): the plane of the face found
    // just outside the shaft, read on the shaft's edge.
    // The same samples say whether the roof rises over the base between
    // the corners (a ridge or hip under the shaft, audit r22 MATH-2101):
    // the raw height sets `below`, the wall is measured up from the
    // height clamped to the base.
    let mut height = |p: Point2| -> f64 {
        let (dx, dy) = (p.x - t.center.x, p.y - t.center.y);
        let l = dx.hypot(dy).max(1e-9);
        let q = Point2::new(p.x + dx / l * 0.05, p.y + dy / l * 0.05);
        let raw = roof_height_near(geos, q, p).unwrap_or(0.0);
        if raw > t.base_height + 1e-6 {
            below = true;
        }
        raw.min(t.base_height)
    };
    let mut wall_area = 0.0;
    for i in 0..n {
        let (a, b) = (fp[i], fp[(i + 1) % n]);
        let len = a.distance(b);
        let k = ((len / 0.05).ceil() as usize).clamp(1, 400);
        let mut sum = 0.0;
        let mut prev = t.base_height - height(a);
        for j in 1..=k {
            let s = j as f64 / k as f64;
            let h =
                t.base_height - height(Point2::new(a.x + (b.x - a.x) * s, a.y + (b.y - a.y) * s));
            sum += (prev + h) / 2.0;
            prev = h;
        }
        wall_area += len * sum / k as f64;
    }
    let roof_failed = !on_roof && in_failed_building(project, geos, t.center, &fp);
    Shaft {
        bottom,
        wall_area: if roof_failed { 0.0 } else { wall_area },
        on_roof,
        base_below_roof: below,
        eave_below_roof: eave_below(t, geos) > 0.0,
        roof_failed,
    }
}

/// How far the roofs `geos` rise above the eave of tower `t`'s overhang at
/// its highest, m (0 when they stay under it or there is no overhang).
pub fn eave_below(t: &Tower, geos: &[crate::result::RoofGeometry]) -> f64 {
    t.eave_samples()
        .iter()
        .filter_map(|&(p, z)| roof_height_at(geos, p).map(|r| r - z))
        .filter(|d| *d > 1e-6)
        .fold(0.0, f64::max)
}
