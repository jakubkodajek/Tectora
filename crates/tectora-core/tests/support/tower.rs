//! The host roof, tiers, the church-like turret and readers of the
//! calculation's JSON, shared by the tower and arc tests.
//!
//! Two sets of helpers keep their own `tier` (and `f`, `parts`):
//! [`material_tier`] takes the tier's material, [`preset_tier`] copies the
//! pyramid's tier and reads a missing number as NaN.

use super::*;
use serde_json::Value;
use tectora_core::geom::Point2;
use tectora_core::tower::{Tower, TowerTier};

pub const PITCH: f64 = 40.0;

pub const EAVE: f64 = 8.0;

/// A hip roof 30 × 12 m, 40°, eave 8 m, no overhang: its ridge runs along
/// y = 6 from x = 6 to x = 24 at 8 + 6·tan 40° = 13.03 m.
pub fn host() -> tectora_core::Project {
    rect(30.0, 12.0, [(PITCH, EAVE, 0.0); 4])
}

pub fn tier(rise: f64, top_width: f64, bulge: f64) -> TowerTier {
    TowerTier {
        rise,
        top_width,
        bulge,
        material: 2,
    }
}

/// The turret of the drawings (profile measured from the elevation, 1:50):
/// its roof starts at 17 m on a 4.36 m shaft with 0.8 m corner radius.
pub fn turret() -> Tower {
    let mut t = Tower::pyramid(Point2::new(15.0, 6.0), 4.36, 17.0, 1.0);
    t.label = "Věž".into();
    t.corner_radius = 0.8;
    t.tiers = vec![
        tier(1.23, 3.0, -0.08), // bell helm, concave
        tier(1.54, 2.95, 0.0),  // steep upper helm
        tier(0.15, 3.2, 0.0),   // cornice under the onion, leaning out
        tier(1.49, 1.5, 0.5),   // big onion
        tier(1.95, 1.5, 0.0),   // lantern (vertical walls)
        tier(0.05, 1.95, 0.0),  // cornice
        tier(1.44, 0.8, 0.25),  // small onion
        tier(1.44, 0.0, -0.1),  // spire, concave
    ];
    t
}

pub fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

pub fn code(v: &Value, c: &str) -> f64 {
    v["codes"][c].as_f64().unwrap_or(0.0)
}

pub fn codes(t: &Tower) -> Vec<&'static str> {
    t.problems().into_iter().map(|p| p.0).collect()
}

pub fn area(pts: &[Point2]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i].x * pts[(i + 1) % n].y - pts[(i + 1) % n].x * pts[i].y)
        .sum::<f64>()
        .abs()
        / 2.0
}

pub const PI: f64 = std::f64::consts::PI;

pub fn roof(v: &Value) -> f64 {
    f(&v["totals"]["roof_area"])
}

pub fn parts(v: &Value) -> f64 {
    v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| f(&p["quantities"]["roof_area"]))
        .sum()
}

/// A tier copied from the pyramid's, and `f` (so `parts` too) reading a
/// missing number as NaN.
pub mod preset_tier {
    use super::*;

    pub fn tier(rise: f64, top_width: f64, bulge: f64) -> TowerTier {
        let mut t = Tower::pyramid(Point2::new(0.0, 0.0), 1.0, 1.0, 1.0).tiers[0].clone();
        t.rise = rise;
        t.top_width = top_width;
        t.bulge = bulge;
        t
    }

    pub fn f(v: &Value) -> f64 {
        v.as_f64().unwrap_or(f64::NAN)
    }

    pub fn parts(v: &Value) -> f64 {
        v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| f(&p["quantities"]["roof_area"]))
            .sum()
    }
}

/// A tier that takes its material.
pub mod material_tier {
    use super::*;

    pub fn tier(rise: f64, top_width: f64, bulge: f64, material: u8) -> TowerTier {
        TowerTier {
            rise,
            top_width,
            bulge,
            material,
        }
    }
}
