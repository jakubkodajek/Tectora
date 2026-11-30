//! The towers of a job: results, quantities, line totals and the drawing
//! detail.

use super::*;

/// The most points all towers of a job are given to draw with, about 25
/// bytes each in a calculation's answer (audit r2 ARCH-003: a job at the
/// tower limits answered 12 MB and froze the editor for seconds).
pub const MAX_JOB_DRAW_POINTS: usize = 20_000;

/// The points tower `t` is drawn with at `d` (rings, ring lines, hips).
pub(super) fn draw_points(t: &Tower, d: Detail) -> usize {
    let outline = match t.shape {
        TowerShape::Circle => 32,
        _ if t.corner_radius > 0.0 => 64,
        _ => t.sides.min(MAX_SIDES) as usize,
    }
    .min(d.ring_points);
    let sharp = if t.corner_radius > 0.0 || t.shape == TowerShape::Circle {
        0
    } else if t.shape == TowerShape::Rectangle {
        4
    } else {
        t.sides.min(MAX_SIDES) as usize
    };
    let per_tier = |x: &TowerTier| if x.bulge != 0.0 { d.substeps + 1 } else { 2 };
    let rings: usize = t.tiers.iter().map(per_tier).sum::<usize>() + t.tiers.len() + 2;
    outline * rings + sharp * t.tiers.iter().map(per_tier).sum::<usize>()
}

/// The finest [`Detail`] at which all towers of `project` stay within
/// [`MAX_JOB_DRAW_POINTS`] (the coarsest when none does).
pub fn job_detail(project: &crate::Project) -> Detail {
    Detail::STEPS
        .iter()
        .copied()
        .find(|&d| {
            project
                .towers
                .iter()
                .map(|t| draw_points(t, d))
                .sum::<usize>()
                <= MAX_JOB_DRAW_POINTS
        })
        .unwrap_or(Detail::STEPS[Detail::STEPS.len() - 1])
}

/// Every tower's roof, in project order (`None` for a tower with
/// problems), drawn at the job's [`job_detail`].
pub fn results(project: &crate::Project) -> Vec<Option<TowerResult>> {
    let d = job_detail(project);
    project
        .towers
        .iter()
        .map(|t| t.calculate_drawn(d))
        .collect()
}

/// The towers' roof quantities, to add to the roofs': area per material,
/// eaves, pitch breaks, Pult lines and hips. Vertical tiers (a lantern's
/// walls) and the shafts are no roof area.
pub fn quantities(project: &crate::Project) -> crate::result::RoofQuantities {
    quantities_of(&results(project))
}

/// [`quantities`] of towers already calculated.
pub fn quantities_of(results: &[Option<TowerResult>]) -> crate::result::RoofQuantities {
    let mut q = crate::result::RoofQuantities::default();
    for r in results.iter().flatten() {
        for t in r.tiers.iter().filter(|t| t.kind == TierKind::Roof) {
            q.roof_area += t.area;
            crate::result::add_material_area(&mut q.area_by_material, t.material, t.area);
        }
        if let Some(c) = &r.cap {
            q.roof_area += c.area;
            crate::result::add_material_area(&mut q.area_by_material, c.material, c.area);
        }
        for l in &r.lines {
            match l.code {
                "T" => q.eave_length += l.length,
                "c" => q.knick_length += l.length,
                "P" => q.pult_length += l.length,
                "G" => {
                    q.hip_length += l.length;
                    q.hip_count += 1;
                }
                _ => {}
            }
        }
    }
    q
}

/// The towers' roof area per pitch (chord pitch of each tier, 0° for a
/// flat top), unrounded.
pub fn area_by_pitch(project: &crate::Project) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for r in results(project).iter().flatten() {
        for t in r.tiers.iter().filter(|t| t.kind == TierKind::Roof) {
            match t.depth_sides {
                Some(d) => {
                    out.push((t.pitch_deg, t.area - d.area));
                    out.push((d.pitch_deg, d.area));
                }
                None => out.push((t.pitch_deg, t.area)),
            }
        }
        if let Some(c) = &r.cap {
            out.push((0.0, c.area));
        }
    }
    out
}

/// The towers' line lengths by DACAD code.
pub fn line_totals(project: &crate::Project) -> Vec<(&'static str, f64)> {
    results(project)
        .iter()
        .flatten()
        .flat_map(|r| r.lines.iter().map(|l| (l.code, l.length)))
        .collect()
}

/// The towers' line lengths per material: a line counts for the material
/// of the tier it belongs to and, for a pitch break, also for the one of
/// the tier below.
pub fn lines_by_material(project: &crate::Project) -> Vec<(u8, &'static str, f64)> {
    let mut out = Vec::new();
    for (t, r) in project.towers.iter().zip(results(project)) {
        let Some(r) = r else { continue };
        let m = |i: usize| {
            crate::result::counted_material(
                t.tiers
                    .get(i)
                    .map_or(DEFAULT_TOWER_MATERIAL, |x| x.material),
            )
        };
        for l in &r.lines {
            let own = m(l.tier);
            out.push((own, l.code, l.length));
            if l.code == "c" && l.tier > 0 && l.at_bottom {
                let below = m(l.tier - 1);
                if below != own {
                    out.push((below, l.code, l.length));
                }
            }
        }
    }
    out
}
