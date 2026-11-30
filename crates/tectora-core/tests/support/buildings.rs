//! Rectangular buildings with gable or hip roofs, chimneys and a `near`
//! check, shared by the warning, join and figure cases.

use super::*;
use tectora_core::geom::Point2;
use tectora_core::model::Chimney;
use tectora_core::{Project, RoofPart};

/// A rectangle `w × d` at `(x0, y0)`, walls front, right, back, left, each
/// `(pitch, eave height, overhang)`.
pub fn block(name: &str, x0: f64, y0: f64, w: f64, d: f64, defs: [(f64, f64, f64); 4]) -> RoofPart {
    let corners = [(x0, y0), (x0 + w, y0), (x0 + w, y0 + d), (x0, y0 + d)];
    RoofPart {
        height: None,
        name: name.into(),
        edges: corners
            .iter()
            .zip(defs)
            .map(|(&(x, y), (p, h, o))| edge(x, y, p, h, o))
            .collect(),
    }
}

/// A gable roof: front and back eaves at `pitch`, the ends gables.
pub fn gable(name: &str, x0: f64, y0: f64, w: f64, d: f64, pitch: f64, eave: f64) -> RoofPart {
    let (e, g) = ((pitch, eave, 0.5), (G, eave, 0.5));
    block(name, x0, y0, w, d, [e, g, e, g])
}

/// A hip roof with one pitch.
pub fn hip(name: &str, x0: f64, y0: f64, w: f64, d: f64, pitch: f64, eave: f64) -> RoofPart {
    block(name, x0, y0, w, d, [(pitch, eave, 0.5); 4])
}

pub fn job(parts: Vec<RoofPart>) -> Project {
    let mut p = Project::new("audit");
    p.parts = parts;
    p
}

pub fn square(x: f64, y: f64, w: f64, d: f64, height: f64) -> Chimney {
    Chimney {
        corners: vec![
            Point2::new(x, y),
            Point2::new(x + w, y),
            Point2::new(x + w, y + d),
            Point2::new(x, y + d),
        ],
        height,
    }
}

pub fn near(what: &str, got: f64, want: f64, tol: f64) {
    assert!(
        (got - want).abs() <= tol,
        "{what}: got {got}, want {want} (tolerance {tol})"
    );
}
