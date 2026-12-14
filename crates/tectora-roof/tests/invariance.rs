//! MODEL-012: the figures of a roof do not depend on where the building
//! stands, how it is turned or mirrored, or which corner it is drawn from;
//! and MODEL-014: every outline gives a roof that passes the self-check or
//! a named refusal, never a contradiction of the kernel.

mod common;

use common::*;
use tectora_roof::LineKind::*;
use tectora_roof::{LineKind, Profile, Roof, RoofError, V2, Wall, roof};

fn definition(rng: &mut Rng, gables: bool) -> (Profile, f64) {
    let ov = rng.pick(&[0.0, 0.0, 0.3, 0.5, 0.8]);
    if gables && rng.next().is_multiple_of(5) {
        return (gable(), ov);
    }
    let pitch: f64 = rng.pick(&[15.0, 25.0, 30.0, 30.0, 38.0, 45.0, 60.0]);
    let e = rng.pick(&[3.0, 3.0, 3.0, 3.4, 4.0]);
    match rng.next() % 6 {
        0 => (broken(pitch.max(45.0), e, &[(e + 1.0, 20.0)]), ov),
        _ => (eave(pitch, e), ov),
    }
}

fn build_walls(pts: &[(f64, f64)], defs: &[(Profile, f64)]) -> Vec<Wall> {
    walls(pts, defs)
}

fn map(ws: &[Wall], f: impl Fn(V2) -> V2) -> Vec<Wall> {
    ws.iter()
        .map(|w| Wall {
            a: f(w.a),
            b: f(w.b),
            ..w.clone()
        })
        .collect()
}

/// Mirrors in the y axis; the walls are turned round so the outline stays
/// counter-clockwise.
fn mirror(ws: &[Wall]) -> Vec<Wall> {
    ws.iter()
        .rev()
        .map(|w| Wall {
            a: V2::new(-w.b.x, w.b.y),
            b: V2::new(-w.a.x, w.a.y),
            ..w.clone()
        })
        .collect()
}

const KINDS: [LineKind; 10] = [
    Eave,
    Ridge,
    Hip,
    Valley,
    VergeLeft,
    VergeRight,
    VergeOblique,
    WallValley,
    Break,
    ShedTop,
];

fn figures(r: &Roof, mirrored: bool) -> Vec<f64> {
    let mut v = vec![r.area(), r.faces.len() as f64];
    for k in KINDS {
        let k = match (k, mirrored) {
            (VergeLeft, true) => VergeRight,
            (VergeRight, true) => VergeLeft,
            (k, _) => k,
        };
        v.push(r.length(k));
    }
    v
}

fn name(e: &RoofError) -> &'static str {
    match e {
        RoofError::Input(_) => "input",
        RoofError::Courtyard => "courtyard",
        RoofError::NoPlanes => "no planes",
        RoofError::Open => "open",
        RoofError::Budget => "budget",
        RoofError::NotFinite => "not finite",
        RoofError::Internal(_) => "internal",
        RoofError::Unsound { .. } => "unsound",
    }
}

fn run(
    label: &str,
    count: usize,
    seed: u64,
    make: impl Fn(&mut Rng) -> Vec<(f64, f64)>,
    gables: bool,
) {
    let mut rng = Rng(seed);
    let mut failures = Vec::new();
    let (mut roofs, mut refused) = (0, 0);
    for case in 0..count {
        let pts = make(&mut rng);
        let defs: Vec<_> = pts.iter().map(|_| definition(&mut rng, gables)).collect();
        let ws = build_walls(&pts, &defs);
        let base = roof(&ws);
        match &base {
            Ok(_) => roofs += 1,
            Err(e) if matches!(name(e), "courtyard" | "open" | "no planes") => refused += 1,
            Err(e) => {
                failures.push(format!("case {case}: {e:?} on {pts:?}"));
                continue;
            }
        }
        let (sin, cos) = 0.6435011087932844f64.sin_cos();
        let n = ws.len();
        let shift = 1 + case % (n - 1);
        let variants: Vec<(&str, Vec<Wall>, bool)> = vec![
            (
                "moved",
                map(&ws, |p| V2::new(p.x + 1234.5, p.y - 987.25)),
                false,
            ),
            ("quarter turn", map(&ws, |p| V2::new(-p.y, p.x)), false),
            (
                "turned",
                map(&ws, |p| {
                    V2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos)
                }),
                false,
            ),
            ("mirrored", mirror(&ws), true),
            (
                "other start",
                (0..n).map(|i| ws[(i + shift) % n].clone()).collect(),
                false,
            ),
        ];
        for (what, v, mirrored) in variants {
            match (&base, roof(&v)) {
                (Ok(a), Ok(b)) => {
                    for (i, (x, y)) in figures(a, false)
                        .iter()
                        .zip(figures(&b, mirrored))
                        .enumerate()
                    {
                        if (x - y).abs() > 1e-6 * x.abs().max(1.0) {
                            failures.push(format!(
                                "case {case} {what}: figure {i} {x:.7} became {y:.7} on {pts:?}"
                            ));
                        }
                    }
                }
                (Err(a), Err(b)) if name(a) == name(&b) => {}
                (a, b) => failures.push(format!(
                    "case {case} {what}: {:?} became {:?} on {pts:?}",
                    a.as_ref().map(|r| r.area()),
                    b.as_ref().map(|r| r.area())
                )),
            }
        }
    }
    eprintln!(
        "{label}: {roofs} roofs, {refused} refused, {} failures",
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{label}: {} failures of {count} cases:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        roofs * 10 >= count * 8,
        "{label}: only {roofs} of {count} outlines gave a roof"
    );
}

#[test]
fn general_outlines_with_hips_only() {
    run("stars", 1500, 0x2026_1214, star, false);
}

#[test]
fn general_outlines_with_gables_and_breaks() {
    run("stars with gables", 1500, 0x1214_2026, star, true);
}

#[test]
fn right_angled_outlines_with_hips_only() {
    run("skylines", 1500, 0x51C7_11E5, skyline, false);
}

#[test]
fn right_angled_outlines_with_gables_and_breaks() {
    run("skylines with gables", 1500, 0x006A_B1E5, skyline, true);
}
