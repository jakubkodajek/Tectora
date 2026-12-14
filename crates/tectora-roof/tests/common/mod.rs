//! Builders shared by the kernel's tests.
#![allow(dead_code)]

use tectora_roof::{Knot, LineKind, Profile, Roof, RoofError, V2, Wall, roof};

pub fn tan(deg: f64) -> f64 {
    deg.to_radians().tan()
}

pub fn cos(deg: f64) -> f64 {
    deg.to_radians().cos()
}

/// A plane at `pitch` degrees from the eave height `eave`.
pub fn eave(pitch: f64, eave: f64) -> Profile {
    Profile::new(vec![Knot {
        z: eave,
        slope: 1.0 / tan(pitch),
    }])
    .unwrap()
}

/// A plane with pitch breaks `(height, pitch)` above its eave.
pub fn broken(pitch: f64, eave: f64, breaks: &[(f64, f64)]) -> Profile {
    let mut knots = vec![Knot {
        z: eave,
        slope: 1.0 / tan(pitch),
    }];
    knots.extend(breaks.iter().map(|&(z, p)| Knot {
        z,
        slope: 1.0 / tan(p),
    }));
    Profile::new(knots).unwrap()
}

pub fn gable() -> Profile {
    Profile::vertical()
}

/// Walls round `pts` (counter-clockwise), wall `i` from point `i`.
pub fn walls(pts: &[(f64, f64)], defs: &[(Profile, f64)]) -> Vec<Wall> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (profile, overhang) = defs[i % defs.len()].clone();
            Wall {
                a: V2::new(a.0, a.1),
                b: V2::new(b.0, b.1),
                overhang,
                eave_wall: profile != Profile::vertical(),
                profile,
                yields: false,
                direction: None,
            }
        })
        .collect()
}

pub fn rect(w: f64, d: f64) -> [(f64, f64); 4] {
    [(0.0, 0.0), (w, 0.0), (w, d), (0.0, d)]
}

pub fn build(pts: &[(f64, f64)], defs: &[(Profile, f64)]) -> Result<Roof, RoofError> {
    roof(&walls(pts, defs))
}

pub fn max_z(r: &Roof) -> f64 {
    r.faces
        .iter()
        .flat_map(|f| &f.polygon)
        .map(|p| p[2])
        .fold(f64::MIN, f64::max)
}

/// Collects the mismatches of one roof.
pub struct Case {
    pub label: String,
    pub errors: Vec<String>,
}

impl Case {
    pub fn new(label: String) -> Self {
        Self {
            label,
            errors: Vec::new(),
        }
    }

    /// Lengths and areas of a closed form: a micrometre, relative above a
    /// metre (MODEL-013: the kernel works to 1e-7 m).
    pub fn eq(&mut self, what: &str, got: f64, want: f64) {
        if (got - want).abs() > 1e-6 * want.abs().max(1.0) || !got.is_finite() {
            self.errors.push(format!("{what}={got:.9} want {want:.9}"));
        }
    }

    pub fn len(&mut self, r: &Roof, kind: LineKind, want: f64) {
        self.eq(&format!("{kind:?}"), r.length(kind), want);
    }

    /// No line of a kind outside `kinds`.
    pub fn only(&mut self, r: &Roof, kinds: &[LineKind]) {
        for l in &r.lines {
            if !kinds.contains(&l.kind) {
                self.errors
                    .push(format!("unexpected {:?} of {:.6}", l.kind, l.length()));
            }
        }
    }
}

#[derive(Default)]
pub struct Report {
    cases: usize,
    failures: Vec<String>,
}

impl Report {
    pub fn add(&mut self, c: Case) {
        self.cases += 1;
        if !c.errors.is_empty() {
            self.failures
                .push(format!("{}: {}", c.label, c.errors.join("; ")));
        }
    }

    pub fn finish(self, name: &str) {
        assert!(
            self.failures.is_empty(),
            "{name}: {} of {} cases failed:\n{}",
            self.failures.len(),
            self.cases,
            self.failures
                .iter()
                .take(15)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(self.cases > 0, "{name}: no cases");
    }
}

// ------------------------------------------------------- random outlines

/// A small deterministic generator (the tests must not depend on a seed
/// from outside).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.next() % of.len() as u64) as usize]
    }

    pub fn unit(&mut self) -> f64 {
        (self.next() % 1_000_000) as f64 / 1_000_000.0
    }
}

/// A star-shaped outline: corners in general position.
pub fn star(rng: &mut Rng) -> Vec<(f64, f64)> {
    let n = 3 + (rng.next() % 7) as usize;
    let mut angles: Vec<f64> = (0..n)
        .map(|i| (i as f64 + 0.15 + 0.7 * rng.unit()) / n as f64 * std::f64::consts::TAU)
        .collect();
    angles.sort_by(f64::total_cmp);
    angles
        .iter()
        .map(|a| {
            let r = 4.0 + 6.0 * rng.unit();
            (
                (r * a.cos() * 100.0).round() / 100.0,
                (r * a.sin() * 100.0).round() / 100.0,
            )
        })
        .collect()
}

/// A skyline on a metre grid: right angles and many events at one height.
pub fn skyline(rng: &mut Rng) -> Vec<(f64, f64)> {
    let cols = 1 + (rng.next() % 4) as usize;
    let mut top = Vec::new();
    let mut x = 0.0;
    let mut last = -1.0;
    for _ in 0..cols {
        let w = rng.pick(&[2.0, 3.0, 4.0, 6.0]);
        let mut h = rng.pick(&[3.0, 4.0, 6.0, 8.0]);
        if h == last {
            h += 1.0;
        }
        last = h;
        top.push((x, w, h));
        x += w;
    }
    let mut pts = vec![(0.0, 0.0), (x, 0.0)];
    for &(x0, w, h) in top.iter().rev() {
        pts.push((x0 + w, h));
        pts.push((x0, h));
    }
    pts
}
