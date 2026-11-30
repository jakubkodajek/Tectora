//! The checks of a tower's input ([`Tower::problems`]).

use super::*;

impl Tower {
    /// Codes and English messages of [`Tower::problems`].
    pub const PROBLEMS: [(&'static str, &'static str); 11] = [
        ("tower_nan", "a value is not a number or out of range"),
        (
            "tower_size",
            "width and depth must be between 0.1 m and 100 m",
        ),
        ("tower_sides", "a polygon needs 3 to 64 sides"),
        (
            "tower_corner_radius",
            "the corner radius must be 0 or more and fit the sides",
        ),
        ("tower_base", "the base height must be 0 m or more"),
        ("tower_no_tiers", "needs at least one roof tier"),
        ("tower_tiers", "at most 24 tiers"),
        (
            "tower_tier_size",
            "a tier rises 0 to 100 m and ends 0 to 200 m wide",
        ),
        ("tower_flat_bulge", "a flat tier cannot be curved"),
        (
            "tower_bulge",
            "a curve may be at most half its chord and must stay within its tier's heights and not cross the tower's axis",
        ),
        (
            "tower_overhang",
            "the overhang must be 0 to 10 m, its first tier must slope down outward from the shaft at 75° or less and its eave stay above the ground",
        ),
    ];

    /// What is wrong with the tower, as `(code, English message)`; the
    /// messages are those of [`Tower::PROBLEMS`], `tower_bulge`'s with the
    /// tier and the largest curve it takes appended, `tower_overhang`'s
    /// with the condition that failed.
    pub fn problems(&self) -> Vec<(&'static str, String)> {
        self.problem_list()
            .into_iter()
            .map(|(code, msg)| {
                let msg = match code {
                    "tower_bulge" => match self.bulge_limit() {
                        Some((k, max)) => {
                            format!("{msg}: tier {} takes a curve of at most {max:.3} m", k + 1)
                        }
                        None => msg.to_string(),
                    },
                    // Which of the conditions failed (audit r3 MATH-002).
                    "tower_overhang" => match self.overhang_reason() {
                        Some(why) => format!("{msg}: {why}"),
                        None => msg.to_string(),
                    },
                    _ => msg.to_string(),
                };
                (code, msg)
            })
            .collect()
    }

    fn problem_list(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        let finite = [
            self.center.x,
            self.center.y,
            self.rotation_deg,
            self.width,
            self.depth.unwrap_or(1.0),
            self.corner_radius,
            self.base_height,
            self.overhang,
        ]
        .iter()
        .all(|v| v.is_finite() && v.abs() <= crate::model::MAX_COORD)
            && self.tiers.iter().all(|t| {
                [t.rise, t.top_width, t.bulge]
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= crate::model::MAX_COORD)
            });
        if !finite {
            out.push(("tower_nan", "a value is not a number or out of range"));
            return out;
        }
        let size_ok = |v: f64| (MIN_WIDTH..=MAX_WIDTH).contains(&v);
        if !size_ok(self.width) || !size_ok(self.depth_or_width()) {
            out.push((
                "tower_size",
                "width and depth must be between 0.1 m and 100 m",
            ));
        }
        if self.shape == TowerShape::Polygon && !(MIN_SIDES..=MAX_SIDES).contains(&self.sides) {
            out.push(("tower_sides", "a polygon needs 3 to 64 sides"));
        }
        if self.corner_radius < 0.0
            || (self.shape != TowerShape::Circle
                && self.corner_radius > self.max_corner_radius() + 1e-9)
        {
            out.push((
                "tower_corner_radius",
                "the corner radius must be 0 or more and fit the sides",
            ));
        }
        if self.base_height < 0.0 {
            out.push(("tower_base", "the base height must be 0 m or more"));
        }
        if self.tiers.is_empty() {
            out.push(("tower_no_tiers", "needs at least one roof tier"));
        }
        if self.tiers.len() > MAX_TIERS {
            out.push(("tower_tiers", "at most 24 tiers"));
        }
        for t in &self.tiers {
            if !(0.0..=MAX_RISE).contains(&t.rise)
                || !(0.0..=2.0 * MAX_WIDTH).contains(&t.top_width)
            {
                out.push((
                    "tower_tier_size",
                    "a tier rises 0 to 100 m and ends 0 to 200 m wide",
                ));
                break;
            }
        }
        if self.tiers.iter().any(|t| t.rise <= EPS && t.bulge != 0.0) {
            out.push(("tower_flat_bulge", "a flat tier cannot be curved"));
        }
        if out.is_empty() && self.bare_profiles(FINE_ARC_SUBSTEPS).is_none() {
            out.push((
                "tower_bulge",
                "a curve may be at most half its chord and must stay within its tier's heights and not cross the tower's axis",
            ));
        }
        if out.is_empty() && self.overhang_reason().is_some() {
            out.push((
                "tower_overhang",
                "the overhang must be 0 to 10 m, its first tier must slope down outward from the shaft at 75° or less and its eave stay above the ground",
            ));
        }
        out
    }

    /// The slope (tangent of the pitch) of the first tier at the shaft on
    /// the sides at half the width; `None` when it does not slope down
    /// outward from the shaft.
    pub(super) fn overhang_slope(&self) -> Option<f64> {
        let (dh, dz) = self.base_direction()?;
        if !(-dh > 1e-9) || dz < -1e-9 {
            return None;
        }
        let g = dz.max(0.0) / -dh;
        g.is_finite().then_some(g)
    }

    /// Why the overhang cannot be (the end of `tower_overhang`'s message),
    /// `None` when it can: out of 0 to [`MAX_OVERHANG`], a first tier that
    /// does not slope down outward, one steeper than
    /// [`MAX_OVERHANG_PITCH_DEG`] at the shaft on some side (audit r3
    /// MATH-002: a dome's skirt hung metres down the shaft), or an eave
    /// under the ground.
    fn overhang_reason(&self) -> Option<String> {
        if self.overhang == 0.0 {
            return None;
        }
        if !(0.0..=MAX_OVERHANG).contains(&self.overhang) {
            return Some(format!("it is {:.3} m", self.overhang));
        }
        let Some(g) = self.overhang_slope() else {
            return Some("the first tier does not slope down outward at the shaft".into());
        };
        let Some(fine) = self.outline(FINE_ARC_STEP) else {
            return Some("the shaft has no outline".into());
        };
        let nearest = fine
            .edges()
            .iter()
            .filter(|e| e.0 > 0.0)
            .map(|e| e.1)
            .fold(f64::INFINITY, f64::min);
        if !(nearest > EPS && nearest.is_finite()) {
            return Some("the shaft has no outline".into());
        }
        let steepest = g * (self.width / 2.0) / nearest;
        let deg = steepest.atan().to_degrees();
        if deg > MAX_OVERHANG_PITCH_DEG + 1e-9 {
            return Some(format!(
                "the first tier starts at {deg:.1}° at the shaft, steeper than {MAX_OVERHANG_PITCH_DEG}°: give the tower a flatter first tier as its eave"
            ));
        }
        let z = self.base_height - self.overhang * steepest;
        if !(z >= 0.0) {
            return Some(format!("the eave would be at {z:.3} m, below the ground"));
        }
        None
    }
}
