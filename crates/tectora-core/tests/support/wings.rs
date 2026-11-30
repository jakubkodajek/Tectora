//! A house with low wings, the T house and the departed roofs built from
//! them, shared by the departure and off-roof cases.

use super::*;
use tectora_core::Project;
use tectora_core::check::WarningKind;

pub fn has_height(mut p: Project) -> Project {
    p.parts[0].height = Some(5.0);
    p
}

/// How the wings' sides are drawn.
#[derive(Clone, Copy, Debug)]
pub enum Side {
    Gable,
    Hip,
}

/// A house `w` wide (y 2.5 to 7.5, ends gables, front and back 40°, eave 5,
/// overhang 0.5) with 5 m wide low wings, 2.5 deep, in front of it at the
/// `xs`; wing fronts at the eave heights `fronts`. Walls: 4 per wing
/// (front, side, house piece, side), then end, back, end, house piece,
/// side.
pub fn wings_front(w: f64, xs: &[f64], fronts: &[f64], side: Side) -> Project {
    let sd = |i: usize| match side {
        Side::Gable => (G, 5.0),
        Side::Hip => (40.0, fronts[i]),
    };
    let n = xs.len();
    let mut e2 = Vec::new();
    for i in 0..n {
        let x = xs[i];
        let (p, h) = sd(i);
        e2.push(edge(x, 0.0, 40.0, fronts[i], 0.5));
        e2.push(edge(x + 5.0, 0.0, p, h, 0.5));
        e2.push(edge(x + 5.0, 2.5, 40.0, 5.0, 0.5));
        if i + 1 < n {
            let (p, h) = sd(i + 1);
            e2.push(edge(xs[i + 1], 2.5, p, h, 0.5));
        }
    }
    e2.push(edge(w, 2.5, G, 5.0, 0.5));
    e2.push(edge(w, 7.5, 40.0, 5.0, 0.5));
    e2.push(edge(0.0, 7.5, G, 5.0, 0.5));
    e2.push(edge(0.0, 2.5, 40.0, 5.0, 0.5));
    let (p, h) = sd(0);
    e2.push(edge(xs[0], 2.5, p, h, 0.5));
    has_height(project(e2))
}

/// Two wings in front (criterion 1, 2).
pub fn two_wings(front: f64, side: Side) -> Project {
    wings_front(20.0, &[2.5, 12.5], &[front, front], side)
}

/// One L-shaped low wing between two inner corners (criterion 6).
pub fn l_wing() -> Project {
    let defs: Vec<(f64, f64, f64, f64)> = vec![
        (5.0, -5.0, 40.0, 2.0),
        (15.0, -5.0, G, 5.0),
        (15.0, -1.0, 40.0, 2.0),
        (10.0, -1.0, 40.0, 2.0),
        (10.0, 2.5, 40.0, 5.0),
        (15.0, 2.5, G, 5.0),
        (15.0, 7.5, 40.0, 5.0),
        (0.0, 7.5, G, 5.0),
        (0.0, 2.5, 40.0, 5.0),
        (5.0, 2.5, 40.0, 2.0),
    ];
    has_height(project(
        defs.iter()
            .map(|&(x, y, p, h)| edge(x, y, p, h, 0.5))
            .collect(),
    ))
}

pub fn near(what: &str, got: f64, want: f64, tol: f64) {
    assert!(
        (got - want).abs() <= tol,
        "{what}: {got} want {want} +- {tol}"
    );
}

pub fn jakub_t(front: f64) -> Project {
    let pts = [
        (5.0, 0.0),
        (10.0, 0.0),
        (10.0, 2.5),
        (15.0, 2.5),
        (15.0, 7.5),
        (0.0, 7.5),
        (0.0, 2.5),
        (5.0, 2.5),
    ];
    has_height(project(
        pts.iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                edge(
                    x,
                    y,
                    if i % 2 == 1 { G } else { 40.0 },
                    if i == 0 { front } else { 5.0 },
                    0.5,
                )
            })
            .collect(),
    ))
}

/// One of the 12 hip roofs (corner moved) the standard calculation stops
/// on.
pub fn departed_hip() -> Project {
    let corners = [(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)];
    for c in 0..4 {
        for (dx, dy) in [(0.2, 0.0), (-0.2, 0.0), (0.0, 0.2), (0.0, -0.2), (0.2, 0.2)] {
            let mut pts = corners;
            pts[c] = (pts[c].0 + dx, pts[c].1 + dy);
            let p = uniform(&pts, 35.0, 3.0, 0.5);
            if tectora_core::engine::generate(&p).is_err() {
                return p;
            }
        }
    }
    panic!("no departed hip roof");
}

pub fn departed(roof: &Roof) -> bool {
    roof.geos[0].warnings.iter().any(|w| {
        matches!(
            w.kind,
            WarningKind::MergedPlanes | WarningKind::WingJoined | WarningKind::NotCalculatedByCore
        )
    })
}
