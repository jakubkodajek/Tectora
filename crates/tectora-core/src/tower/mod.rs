//! Towers and turrets (věž, věžička): a shaft that stands through the roof
//! and carries its own roof of stacked tiers, e.g. a pyramid, a cone, a
//! bell-shaped helm, an onion dome, a lantern and a spire.
//!
//! DACAD has no such object: its help models a cone or a tower roof as a
//! polygon of walls with the same pitch (DACAD.HLP via the 2026-11-08 gap
//! analysis) and has no curved profile at all. Tectora calculates a tower
//! in closed form instead (ADR 0009, Jakub 2026-11-14: keep DACAD's
//! behaviour where it is good, improve it where it is impractical):
//!
//! - The tower's plan is a convex **shape** around its centre: a rectangle
//!   or a regular polygon, both with optional rounded corners, or a circle.
//! - Its roof is a **profile** of tiers from `base_height` up. A tier rises
//!   by `rise` and ends at `top_width`; the plan at every height is the base
//!   shape scaled about the centre (a homothety), so straight tiers are
//!   frusta whose side faces are planar trapezoids. A tier with a `bulge`
//!   follows a circular arc in the profile (positive outward like an onion,
//!   negative inward like a bell); the arc is integrated in fine steps.
//!
//! Area of the band between two levels with scale `k_a`, `k_b` and heights
//! `z_a`, `z_b`, for an outline edge of length `l` whose line lies `d` from
//! the centre: a trapezoid with parallel sides `k_a·l`, `k_b·l` and height
//! `sqrt(Δz² + (Δk·d)²)`. This is exact for straight tiers of polygonal
//! shapes; circles and rounded corners are taken as fine polygons
//! ([`FINE_ARC_STEP`], 512 steps a turn) and curved tiers as
//! [`FINE_ARC_SUBSTEPS`] chords; against Archimedes' sphere zones and the
//! cone the error stays under 1e-4 (tests below).
//!
//! The shaft is cut out of every roof it stands in like a chimney (DACAD's
//! chimney rules: plan area / cos(pitch) deducted, abutment lines WV/WH/WS),
//! see [`Tower::footprint`] and `calc::cleaned`.

// `!(x > 0.0)` and the like are deliberate: they also refuse NaN.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::f64::consts::PI;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::geom::Point2;

mod calc;
mod job;
mod outline;
mod shaft;
mod validate;
pub use job::*;
pub use outline::*;
pub use shaft::*;

/// Plan shape of a tower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TowerShape {
    /// `width` along the tower's x axis, `depth` across; corners rounded by
    /// `corner_radius`.
    #[default]
    Rectangle,
    /// Regular polygon with `sides` sides, `width` across the flats, one
    /// side parallel to the tower's x axis; corners rounded by
    /// `corner_radius`.
    Polygon,
    /// Circle of diameter `width`.
    Circle,
}

/// One tier of a tower's roof profile, from the top of the tier below (or
/// the tower's base) up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TowerTier {
    /// Height the tier rises, m (0 for a flat ledge).
    pub rise: f64,
    /// Width of the plan at the top of the tier, m, measured like the
    /// tower's `width` (0 = the tier ends in a point).
    pub top_width: f64,
    /// Curvature of the tier's profile: the arc's height over its chord,
    /// m; positive bulges outward (onion), negative inward (bell). At most
    /// half the chord (a semicircle).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub bulge: f64,
    /// Roof material, numbered as on walls (1 tiles, 2 sheet metal, …).
    #[serde(default = "default_tier_material")]
    pub material: u8,
}

/// A tower or turret standing through the roof (see the module docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tower {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Plan point of the tower's axis.
    pub center: Point2,
    /// Turn of the tower's x axis from the plan's x axis, degrees
    /// counter-clockwise.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub rotation_deg: f64,
    #[serde(default)]
    pub shape: TowerShape,
    /// Width of the shaft, m (rectangle: along the tower's x axis; polygon:
    /// across the flats; circle: diameter).
    pub width: f64,
    /// Depth of a rectangular shaft, m (across the tower's x axis); `None`
    /// for a square.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// Sides of a polygonal shaft.
    #[serde(default = "default_sides", skip_serializing_if = "is_default_sides")]
    pub sides: u32,
    /// Radius of the rounded corners of a rectangle or polygon at the base,
    /// m (scales with the plan up the roof).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub corner_radius: f64,
    /// Height where the tower's roof starts (top of the shaft), m above
    /// ground: the roof over the shaft's wall line.
    pub base_height: f64,
    /// Eave overhang of the tower's roof beyond the shaft, m (0: the roof
    /// ends at the wall). The first tier runs on at its own pitch to the
    /// overhang line, where the eave is, `overhang · tan(pitch)` below
    /// `base_height`, as a wall's roof meets its eave at the overhang line
    /// (audit r2 UX-001). The shaft and its cut stay the wall's.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub overhang: f64,
    /// The roof profile, bottom tier first.
    #[serde(default)]
    pub tiers: Vec<TowerTier>,
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn default_sides() -> u32 {
    8
}

fn is_default_sides(v: &u32) -> bool {
    *v == 8
}

fn default_tier_material() -> u8 {
    DEFAULT_TOWER_MATERIAL
}

/// A tower tier's default material: sheet metal (material 2), what turret
/// roofs are usually covered with. [no source — common convention]
pub const DEFAULT_TOWER_MATERIAL: u8 = 2;

/// Most tiers of one tower.
pub const MAX_TIERS: usize = 24;
/// The most tiers of all towers of a job together: with the points a ring
/// is drawn with, what bounds the size of a calculation's answer (audit
/// ARCH-001: 50 towers of 24 curved tiers answered 119 MB).
pub const MAX_TIERS_TOTAL: usize = 120;
/// The most points of a ring drawn for the editor.
pub const MAX_DRAW_POINTS: usize = 64;
/// Most towers of one job.
pub const MAX_TOWERS: usize = 50;
/// Fewest and most sides of a polygonal tower.
pub const MIN_SIDES: u32 = 3;
pub const MAX_SIDES: u32 = 64;
/// Smallest and largest shaft width or depth, m.
pub const MIN_WIDTH: f64 = 0.1;
pub const MAX_WIDTH: f64 = 100.0;
/// Largest rise of one tier, m.
pub const MAX_RISE: f64 = 100.0;
/// Largest eave overhang of a tower's roof, m.
pub const MAX_OVERHANG: f64 = 10.0;
/// The steepest a first tier may start at the shaft, on any side, under an
/// overhang, degrees: the roof runs on at that pitch to the eave, so a
/// dome or an ogee starting near vertical would hang its eave metres down
/// the shaft (audit r3 MATH-002: 0.3 m on a dome starting at 87° put the
/// eave 6.3 m below the base and quadrupled the area). A steep tower gets
/// its eave from a flatter first tier instead (a bell cast). [no source:
/// Tectora's own bound, ADR 0009]
pub const MAX_OVERHANG_PITCH_DEG: f64 = 75.0;

/// Angle step of arcs (circle, rounded corners) for areas and lengths:
/// 1/512 of a turn; the chord polygon is short of the arc by step²/24,
/// about 1.6e-6 of its length.
pub const FINE_ARC_STEP: f64 = PI / 256.0;
/// Chords of a curved tier's profile for areas and lengths.
pub const FINE_ARC_SUBSTEPS: usize = 128;
/// Angle step of arcs and chords of a curved tier for drawing and for the
/// shaft's cut in the roof (1/32 of a turn).
pub const DRAW_ARC_STEP: f64 = PI / 16.0;
pub const DRAW_ARC_SUBSTEPS: usize = 12;

/// The shortest edge of the shaft's cut in the roof, m (well above the
/// core's 2 cm point merge).
pub const MIN_SHAFT_EDGE: f64 = 0.1;
/// The most corners of the shaft's cut in the roof.
pub const MAX_SHAFT_CORNERS: usize = 32;

/// Heights and widths closer than this are the same, m.
const EPS: f64 = 1e-9;

/// A curve whose height over its chord is below this, m, is a straight
/// tier (audit 2026-12-13 ERR-001: a subnormal curve made the arc's radius
/// infinite and every figure of the tower NaN).
pub const MIN_BULGE: f64 = 1e-6;

impl TowerTier {
    /// Whether the tier's profile is an arc: a curve of at least
    /// [`MIN_BULGE`].
    pub fn curved(&self) -> bool {
        self.bulge.abs() >= MIN_BULGE
    }
}

/// What a tier is: a roof (sloped or flat) or a vertical wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TierKind {
    Roof,
    Wall,
}

/// The profile of one tier as `(half width, height)` points from its
/// bottom to its top.
type Profile = Vec<(f64, f64)>;

impl Tower {
    /// A square tower with a pyramid roof: the editor's starting point.
    pub fn pyramid(center: Point2, width: f64, base_height: f64, rise: f64) -> Tower {
        Tower {
            label: String::new(),
            center,
            rotation_deg: 0.0,
            shape: TowerShape::Rectangle,
            width,
            depth: None,
            sides: default_sides(),
            corner_radius: 0.0,
            base_height,
            overhang: 0.0,
            tiers: vec![TowerTier {
                rise,
                top_width: 0.0,
                bulge: 0.0,
                material: DEFAULT_TOWER_MATERIAL,
            }],
        }
    }

    fn depth_or_width(&self) -> f64 {
        match self.shape {
            TowerShape::Rectangle => self.depth.unwrap_or(self.width),
            _ => self.width,
        }
    }

    /// The largest corner radius the shape allows, m.
    pub fn max_corner_radius(&self) -> f64 {
        match self.shape {
            TowerShape::Rectangle => self.width.min(self.depth_or_width()) / 2.0,
            TowerShape::Polygon => {
                let n = f64::from(self.sides.clamp(MIN_SIDES, MAX_SIDES));
                // Side length of the polygon with apothem width / 2; the
                // tangent length r / tan(θ/2) may take half of it, θ the
                // inner angle (n - 2)π / n.
                let side = self.width * (PI / n).tan();
                let half_inner = (n - 2.0) * PI / (2.0 * n);
                side / 2.0 * half_inner.tan()
            }
            TowerShape::Circle => 0.0,
        }
    }

    /// The plan point of a point of the tower's own axes at scale `k`.
    fn place(&self, p: Point2, k: f64) -> Point2 {
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        let (x, y) = (p.x * k, p.y * k);
        Point2::new(self.center.x + x * c - y * s, self.center.y + x * s + y * c)
    }

    /// The tower's highest point, m above ground.
    pub fn top_height(&self) -> f64 {
        self.base_height + self.tiers.iter().map(|t| t.rise.max(0.0)).sum::<f64>()
    }
}

impl TierResult {
    fn rise_positive(&self) -> bool {
        self.top_height - self.bottom_height > EPS
    }
}

/// The calculated roof of a tower.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TowerResult {
    pub top_height: f64,
    /// Perimeter and plan area of the shaft, m and m².
    pub base_perimeter: f64,
    pub base_area: f64,
    pub tiers: Vec<TierResult>,
    /// The flat top where the profile does not end in a point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap: Option<TowerCap>,
    pub lines: Vec<TowerLine>,
}

impl TowerResult {
    /// Whether every figure of the result is a finite number.
    pub(super) fn figures_finite(&self) -> bool {
        let tiers = self.tiers.iter().all(|t| {
            [
                t.pitch_deg,
                t.area,
                t.bottom_height,
                t.top_height,
                t.bottom_perimeter,
                t.top_perimeter,
                t.hip_length,
            ]
            .iter()
            .all(|v| v.is_finite())
                && t.depth_sides
                    .as_ref()
                    .is_none_or(|d| d.pitch_deg.is_finite() && d.area.is_finite())
        });
        let cap = self
            .cap
            .as_ref()
            .is_none_or(|c| c.area.is_finite() && c.height.is_finite());
        tiers
            && cap
            && [self.top_height, self.base_perimeter, self.base_area]
                .iter()
                .all(|v| v.is_finite())
            && self.lines.iter().all(|l| l.length.is_finite())
    }
    /// Area of the roof tiers and the flat top, m² (no vertical walls).
    pub fn roof_area(&self) -> f64 {
        self.tiers
            .iter()
            .filter(|t| t.kind == TierKind::Roof)
            .map(|t| t.area)
            .sum::<f64>()
            + self.cap.as_ref().map_or(0.0, |c| c.area)
    }

    /// Area of the vertical tiers (a lantern's walls), m².
    pub fn wall_area(&self) -> f64 {
        self.tiers
            .iter()
            .filter(|t| t.kind == TierKind::Wall)
            .map(|t| t.area)
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TierResult {
    pub index: usize,
    pub kind: TierKind,
    pub material: u8,
    /// Pitch of the tier's chord, degrees (over 90 leans outward).
    pub pitch_deg: f64,
    /// True area, m².
    pub area: f64,
    /// A rectangle that is not square: the pitch and area of the sides
    /// facing along its depth (at distance depth/2), which have their own
    /// pitch; `pitch_deg` is then that of the other two sides and of the
    /// rest of `area` (audit MATH-006).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth_sides: Option<SidePitch>,
    pub bottom_height: f64,
    pub top_height: f64,
    pub bottom_perimeter: f64,
    pub top_perimeter: f64,
    /// Hips at the sharp corners: how many and the length of one.
    pub hip_count: usize,
    pub hip_length: f64,
    /// Plan rings from the tier's bottom to its top, to draw.
    pub rings: Vec<Vec<[f64; 3]>>,
}

/// The pitch and area of some sides of a tier.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SidePitch {
    pub pitch_deg: f64,
    pub area: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TowerCap {
    pub area: f64,
    pub height: f64,
    pub material: u8,
    pub ring: Vec<[f64; 3]>,
}

/// A roof line of a tower: a closed ring (eave T, pitch break c, Pult P) or
/// a hip G up a sharp corner.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TowerLine {
    pub code: &'static str,
    /// The tier the line belongs to.
    pub tier: usize,
    /// Length, m, from the fine outline (the points are for drawing).
    pub length: f64,
    pub points: Vec<[f64; 3]>,
    pub closed: bool,
    /// A pitch break at the bottom of its tier (it counts for the tier
    /// below's material too), marked when written, not read back from a
    /// drawn point rounded to the millimetre (audit r3 MATH-004).
    #[serde(skip)]
    pub at_bottom: bool,
}

/// How finely a tower's rings, lines and hips are given to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detail {
    /// Most points of a ring.
    pub ring_points: usize,
    /// Chords of a curved tier.
    pub substeps: usize,
}

impl Detail {
    /// What the tower dialog's preview and a job of few towers get.
    pub const FULL: Detail = Detail {
        ring_points: MAX_DRAW_POINTS,
        substeps: DRAW_ARC_SUBSTEPS,
    };
    /// The coarser steps for a job whose towers would give more than
    /// [`MAX_JOB_DRAW_POINTS`].
    const STEPS: [Detail; 5] = [
        Detail::FULL,
        Detail {
            ring_points: 32,
            substeps: 6,
        },
        Detail {
            ring_points: 16,
            substeps: 4,
        },
        Detail {
            ring_points: 12,
            substeps: 2,
        },
        Detail {
            ring_points: 12,
            substeps: 1,
        },
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(width: f64, tiers: Vec<TowerTier>) -> Tower {
        Tower {
            tiers,
            ..Tower::pyramid(Point2::new(10.0, 5.0), width, 12.0, 1.0)
        }
    }

    fn tier(rise: f64, top_width: f64, bulge: f64) -> TowerTier {
        TowerTier {
            rise,
            top_width,
            bulge,
            material: 2,
        }
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-12)
    }

    #[test]
    fn a_square_pyramid_has_four_triangles_and_four_hips() {
        // Square a = 4, height h = 3: each triangle has base 4 and slant
        // height sqrt(3² + 2²); hips sqrt(3² + 2·2²).
        let t = square(4.0, vec![tier(3.0, 0.0, 0.0)]);
        let r = t.calculate().unwrap();
        let slant = (9.0f64 + 4.0).sqrt();
        assert!(close(r.roof_area(), 4.0 * 0.5 * 4.0 * slant, 1e-12));
        let tr = &r.tiers[0];
        assert_eq!(tr.hip_count, 4);
        assert!(close(tr.hip_length, (9.0f64 + 8.0).sqrt(), 1e-12));
        assert!(close(tr.pitch_deg, 3.0f64.atan2(2.0).to_degrees(), 1e-12));
        assert!(r.cap.is_none());
        let eave: f64 = r
            .lines
            .iter()
            .filter(|l| l.code == "T")
            .map(|l| l.length)
            .sum();
        assert!(close(eave, 16.0, 1e-12));
        assert_eq!(r.lines.iter().filter(|l| l.code == "G").count(), 4);
        assert!(close(r.top_height, 15.0, 1e-12));
    }

    #[test]
    fn a_cone_matches_pi_r_s() {
        let t = Tower {
            shape: TowerShape::Circle,
            ..square(4.0, vec![tier(5.0, 0.0, 0.0)])
        };
        let r = t.calculate().unwrap();
        let exact = PI * 2.0 * (25.0f64 + 4.0).sqrt();
        assert!(
            close(r.roof_area(), exact, 5e-5),
            "{} vs {exact}",
            r.roof_area()
        );
        assert!(r.lines.iter().all(|l| l.code != "G"));
        let eave: f64 = r
            .lines
            .iter()
            .filter(|l| l.code == "T")
            .map(|l| l.length)
            .sum();
        assert!(close(eave, PI * 4.0, 5e-5));
    }

    #[test]
    fn a_frustum_with_a_flat_top_has_a_cap_and_a_pitch_break() {
        // Square 4 → 2 over 1 m: trapezoids (4 + 2)/2 × sqrt(1 + 1), cap 4.
        let t = square(4.0, vec![tier(1.0, 2.0, 0.0)]);
        let r = t.calculate().unwrap();
        assert!(close(r.tiers[0].area, 4.0 * 3.0 * 2f64.sqrt(), 1e-12));
        assert!(close(r.cap.as_ref().unwrap().area, 4.0, 1e-12));
        assert!(close(r.roof_area(), 12.0 * 2f64.sqrt() + 4.0, 1e-12));
        let k: Vec<_> = r.lines.iter().filter(|l| l.code == "c").collect();
        assert_eq!(k.len(), 1);
        assert!(close(k[0].length, 8.0, 1e-12));
    }

    #[test]
    fn a_hemisphere_dome_matches_two_pi_r_squared() {
        // Circle of radius 2, one tier rising 2 to a point with a bulge of
        // half the chord: a quarter circle in the profile, a hemisphere.
        // The quarter circle through (2, 0) and (0, 2) centred on the axis
        // stands r - r·cos 45° off its chord.
        let sagitta = 2.0 - 2.0 * (PI / 4.0).cos();
        let t = Tower {
            shape: TowerShape::Circle,
            ..square(4.0, vec![tier(2.0, 0.0, sagitta)])
        };
        let r = t.calculate().unwrap();
        let exact = 2.0 * PI * 4.0;
        assert!(
            close(r.roof_area(), exact, 1e-4),
            "{} vs {exact}",
            r.roof_area()
        );
    }

    #[test]
    fn a_spherical_zone_of_an_onion_matches_archimedes() {
        // Archimedes: a spherical zone of height H on a sphere of radius R
        // has the area 2πRH. A hemisphere of radius 2 in two tiers, split
        // 30° up the sphere.
        let r0 = 2.0f64;
        let a1 = PI / 6.0; // 30° up the sphere
        let (h1, z1) = (r0 * a1.cos(), r0 * a1.sin());
        let sag = |c: f64| r0 - r0 * (c / 2.0).cos();
        let t = Tower {
            shape: TowerShape::Circle,
            base_height: 0.0,
            ..square(
                2.0 * r0,
                vec![
                    tier(z1, 2.0 * h1, sag(a1)),
                    tier(r0 - z1, 0.0, sag(PI / 2.0 - a1)),
                ],
            )
        };
        let r = t.calculate().unwrap();
        assert!(close(r.tiers[0].area, 2.0 * PI * r0 * z1, 1e-4));
        assert!(close(r.tiers[1].area, 2.0 * PI * r0 * (r0 - z1), 1e-4));
        // The chords differ, so a pitch break (a seam of the cover) is
        // listed where the tiers meet.
        assert_eq!(r.lines.iter().filter(|l| l.code == "c").count(), 1);
    }

    #[test]
    fn a_lantern_wall_is_not_roof_and_its_roof_starts_with_an_eave() {
        let t = square(
            4.0,
            vec![
                tier(1.0, 2.0, 0.0),
                tier(2.0, 2.0, 0.0),
                tier(2.0, 0.0, 0.0),
            ],
        );
        let r = t.calculate().unwrap();
        assert_eq!(r.tiers[1].kind, TierKind::Wall);
        assert!(close(r.wall_area(), 8.0 * 2.0, 1e-12));
        let codes: Vec<&str> = r
            .lines
            .iter()
            .filter(|l| l.code != "G")
            .map(|l| l.code)
            .collect();
        assert_eq!(codes, ["T", "P", "T"]);
        assert!(r.cap.is_none());
    }

    #[test]
    fn rounded_corners_shorten_the_eave_by_the_corners() {
        // Square 4 with corner radius 1: perimeter 4·(4 - 2) + 2π·1.
        let t = Tower {
            corner_radius: 1.0,
            ..square(4.0, vec![tier(3.0, 0.0, 0.0)])
        };
        let r = t.calculate().unwrap();
        assert!(close(r.base_perimeter, 8.0 + 2.0 * PI, 3e-5));
        assert!(close(r.base_area, 16.0 - 4.0 + PI, 3e-5));
        assert!(r.lines.iter().all(|l| l.code != "G"));
    }

    #[test]
    fn a_regular_polygon_pyramid_matches_its_triangles() {
        // Octagon across flats 4: side 4·tan(22.5°), apothem 2; height 3.
        let t = Tower {
            shape: TowerShape::Polygon,
            sides: 8,
            ..square(4.0, vec![tier(3.0, 0.0, 0.0)])
        };
        let r = t.calculate().unwrap();
        let side = 4.0 * (PI / 8.0).tan();
        let exact = 8.0 * 0.5 * side * (9.0f64 + 4.0).sqrt();
        assert!(close(r.roof_area(), exact, 1e-12));
        assert_eq!(r.tiers[0].hip_count, 8);
    }

    #[test]
    fn a_rectangle_tent_matches_its_four_triangles() {
        // 6 × 4, height 3 to a point: x-facing triangles base 4, slant
        // sqrt(9 + 9); y-facing base 6, slant sqrt(9 + 4).
        let t = Tower {
            depth: Some(4.0),
            ..square(6.0, vec![tier(3.0, 0.0, 0.0)])
        };
        let r = t.calculate().unwrap();
        let exact = 2.0 * 0.5 * 4.0 * 18f64.sqrt() + 2.0 * 0.5 * 6.0 * 13f64.sqrt();
        assert!(close(r.roof_area(), exact, 1e-12));
        assert!(close(
            r.tiers[0].hip_length,
            (9.0f64 + 9.0 + 4.0).sqrt(),
            1e-12
        ));
    }

    #[test]
    fn bad_towers_are_problems_not_results() {
        let ok = square(4.0, vec![tier(3.0, 0.0, 0.0)]);
        assert!(ok.problems().is_empty());
        let codes = |t: Tower| t.problems().into_iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(
            codes(Tower {
                width: 0.0,
                ..ok.clone()
            }),
            ["tower_size"]
        );
        assert_eq!(
            codes(Tower {
                tiers: vec![],
                ..ok.clone()
            }),
            ["tower_no_tiers"]
        );
        assert_eq!(
            codes(Tower {
                corner_radius: 2.1,
                ..ok.clone()
            }),
            ["tower_corner_radius"]
        );
        assert_eq!(
            codes(Tower {
                tiers: vec![tier(1.0, 0.0, 5.0)],
                ..ok.clone()
            }),
            ["tower_bulge"]
        );
        assert_eq!(
            codes(Tower {
                tiers: vec![tier(0.0, 2.0, 0.5)],
                ..ok.clone()
            }),
            ["tower_flat_bulge"]
        );
        assert_eq!(
            codes(Tower {
                base_height: f64::NAN,
                ..ok.clone()
            }),
            ["tower_nan"]
        );
        // A bell curving inward past the axis.
        assert_eq!(
            codes(Tower {
                tiers: vec![tier(4.0, 0.2, -2.0)],
                ..ok.clone()
            }),
            ["tower_bulge"]
        );
        assert!(Tower { width: 0.0, ..ok }.calculate().is_none());
    }

    /// Audit r2: a curve too large names its tier and the largest curve
    /// the tier takes, and that value is taken while a little more is not.
    #[test]
    fn a_curve_too_large_names_the_largest_it_may_be() {
        let ok = square(4.0, vec![tier(3.0, 0.0, 0.0)]);
        for bulge in [5.0, -2.0, 0.9] {
            let t = Tower {
                tiers: vec![tier(1.0, 2.0, 0.0), tier(2.0, 0.2, bulge)],
                ..ok.clone()
            };
            let probs = t.problems();
            let Some((_, msg)) = probs.iter().find(|p| p.0 == "tower_bulge") else {
                assert!(bulge.abs() < 1.0, "{bulge}: {probs:?}");
                continue;
            };
            let (_, max) = msg
                .rsplit_once("tier 2 takes a curve of at most ")
                .unwrap_or_else(|| panic!("{msg}"));
            let max: f64 = max.trim_end_matches(" m").parse().unwrap();
            assert!(max > 0.0 && max < bulge.abs(), "{bulge}: {max}");
            let with = |b: f64| Tower {
                tiers: vec![tier(1.0, 2.0, 0.0), tier(2.0, 0.2, b * bulge.signum())],
                ..ok.clone()
            };
            assert!(with(max).problems().is_empty(), "{bulge}: {max}");
            assert!(!with(max + 0.002).problems().is_empty(), "{bulge}: {max}");
        }
    }

    #[test]
    fn the_footprint_is_the_rotated_base_outline() {
        let t = Tower {
            rotation_deg: 90.0,
            depth: Some(2.0),
            ..square(4.0, vec![tier(3.0, 0.0, 0.0)])
        };
        let f = t.footprint();
        assert_eq!(f.len(), 4);
        // Width 4 along the tower's x axis, turned 90°: 2 along x, 4 along y.
        let xs: Vec<f64> = f.iter().map(|p| p.x).collect();
        let ys: Vec<f64> = f.iter().map(|p| p.y).collect();
        let span = |v: &[f64]| {
            v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
        };
        assert!(close(span(&xs), 2.0, 1e-12));
        assert!(close(span(&ys), 4.0, 1e-12));
        assert!(crate::geom::signed_area(&f) > 0.0);
    }
}
