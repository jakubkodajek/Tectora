//! A wall's profile: how far its line has moved into the building at each
//! height (MODEL-001). Vertical where the slope is zero, a roof plane where
//! it is positive.

use crate::predicates::{HEIGHT_EPS, same_slope};

/// From `z` upward the line advances `slope` metres per metre of height
/// (`1 / tan(pitch)`; 0 is a vertical face).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Knot {
    pub z: f64,
    pub slope: f64,
}

/// A piecewise-linear offset over height, never decreasing from the first
/// knot on. Below the first knot the line stands still: at offset 0, or
/// set back by [`Profile::under`] (a wall that stands behind its own eave
/// line until the eave, MODEL-017).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    knots: Vec<Knot>,
    under: f64,
}

impl Profile {
    /// A wall that stands vertical at every height (a gable).
    pub fn vertical() -> Self {
        Self::default()
    }

    /// `knots` in any order; knots at one height keep the last one, and a
    /// knot that does not change the slope is dropped. `None` when a value
    /// is not finite or a slope is negative.
    pub fn new(mut knots: Vec<Knot>) -> Option<Self> {
        if knots
            .iter()
            .any(|k| !k.z.is_finite() || !k.slope.is_finite() || k.slope < 0.0)
        {
            return None;
        }
        knots.sort_by(|a, b| a.z.total_cmp(&b.z));
        let mut out: Vec<Knot> = Vec::new();
        for k in knots {
            match out.last_mut() {
                Some(last) if (k.z - last.z).abs() <= HEIGHT_EPS => last.slope = k.slope,
                _ => out.push(k),
            }
        }
        let mut slope = 0.0;
        out.retain(|k| {
            let keep = !same_slope(k.slope, slope);
            if keep {
                slope = k.slope;
            }
            keep
        });
        Some(Self {
            knots: out,
            under: 0.0,
        })
    }

    /// The same profile standing `under` behind its line below the first
    /// knot. Without a knot, or with a value that is not positive and
    /// finite, the profile is unchanged.
    pub fn set_back(mut self, under: f64) -> Self {
        if under.is_finite() && under > 0.0 && !self.knots.is_empty() {
            self.under = under;
        }
        self
    }

    /// The same line seen from `by` further in: it stands still until
    /// this profile has come `by` forward, and moves with it from there.
    /// With the profile, the height at which it starts and the number of
    /// segments of this profile that lie below that height. `None` when
    /// the profile never comes that far.
    pub fn delayed(&self, by: f64) -> Option<(Self, f64, usize)> {
        let mut d = 0.0;
        for (i, k) in self.knots.iter().enumerate() {
            let top = self.knots.get(i + 1).map(|n| n.z);
            let reach = top.map_or(f64::INFINITY, |t| d + k.slope * (t - k.z));
            if k.slope > 0.0 && reach >= by {
                let z = k.z + (by - d) / k.slope;
                let mut knots = vec![Knot { z, slope: k.slope }];
                knots.extend(self.knots[i + 1..].iter().copied());
                // Where the profile comes that far exactly at a knot the
                // line starts on the segment above it.
                let below = self
                    .knots
                    .iter()
                    .filter(|k| k.z <= z + HEIGHT_EPS)
                    .count()
                    .saturating_sub(1);
                return Self::new(knots).map(|p| (p, z, below));
            }
            d = reach;
        }
        None
    }

    /// How far the line stands behind its place below the first knot.
    pub fn under(&self) -> f64 {
        self.under
    }

    /// The height at which a line set back comes forward, if it is.
    pub fn release(&self) -> Option<f64> {
        (self.under > 0.0)
            .then(|| self.knots.first().map(|k| k.z))
            .flatten()
    }

    pub fn knots(&self) -> &[Knot] {
        &self.knots
    }

    /// The segment in force just above `z`: 0 below the first knot, `k`
    /// above knot `k - 1`.
    pub fn segment_after(&self, z: f64) -> usize {
        self.knots.iter().filter(|k| k.z <= z + HEIGHT_EPS).count()
    }

    /// The slope of segment `seg`.
    pub fn slope_of(&self, seg: usize) -> f64 {
        match seg {
            0 => 0.0,
            s => self.knots.get(s - 1).map_or(0.0, |k| k.slope),
        }
    }

    pub fn slope_after(&self, z: f64) -> f64 {
        self.slope_of(self.segment_after(z))
    }

    /// The slope in force just below `z`.
    pub fn slope_before(&self, z: f64) -> f64 {
        self.slope_of(self.knots.iter().filter(|k| k.z < z - HEIGHT_EPS).count())
    }

    /// The offset at height `z`.
    pub fn offset(&self, z: f64) -> f64 {
        if self.release().is_some_and(|r| z < r - HEIGHT_EPS) {
            return self.under;
        }
        let mut d = 0.0;
        for (i, k) in self.knots.iter().enumerate() {
            if k.z >= z {
                break;
            }
            let top = self.knots.get(i + 1).map_or(z, |n| n.z.min(z));
            d += k.slope * (top - k.z);
        }
        d
    }

    /// The offset just below `z`: differs from [`Profile::offset`] only at
    /// the height a line set back comes forward.
    pub fn offset_before(&self, z: f64) -> f64 {
        if self.release().is_some_and(|r| z <= r + HEIGHT_EPS) {
            return self.under;
        }
        self.offset(z)
    }

    /// The first knot above `z`.
    pub fn next_knot(&self, z: f64) -> Option<f64> {
        self.knots.iter().map(|k| k.z).find(|&k| k > z + HEIGHT_EPS)
    }

    /// The knot at height `z`, as `(segment below, segment above)`.
    pub fn knot_at(&self, z: f64) -> Option<(usize, usize)> {
        self.knots
            .iter()
            .position(|k| (k.z - z).abs() <= HEIGHT_EPS)
            .map(|i| (i, i + 1))
    }

    /// The lowest height at which the line moves.
    pub fn first_knot(&self) -> Option<f64> {
        self.knots.first().map(|k| k.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_adds_up_the_segments() {
        let p = Profile::new(vec![
            Knot { z: 3.0, slope: 1.0 },
            Knot { z: 5.0, slope: 2.0 },
        ])
        .unwrap();
        assert_eq!(p.offset(2.0), 0.0);
        assert_eq!(p.offset(4.0), 1.0);
        assert_eq!(p.offset(6.0), 4.0);
        assert_eq!(p.segment_after(3.0), 1);
        assert_eq!(p.next_knot(3.0), Some(5.0));
        assert_eq!(p.knot_at(5.0), Some((1, 2)));
    }

    #[test]
    fn a_knot_that_changes_nothing_is_dropped() {
        let p = Profile::new(vec![
            Knot { z: 1.0, slope: 0.5 },
            Knot { z: 2.0, slope: 0.5 },
        ])
        .unwrap();
        assert_eq!(p.knots().len(), 1);
        assert!(
            Profile::new(vec![Knot {
                z: 1.0,
                slope: -1.0
            }])
            .is_none()
        );
    }
}
