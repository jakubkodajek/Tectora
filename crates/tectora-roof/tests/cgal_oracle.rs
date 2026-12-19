//! The kernel against CGAL's weighted straight skeleton, an implementation
//! it shares nothing with. Where every wall carries one plane from one eave
//! height and there is no overhang, the roof of the model is the straight
//! skeleton of the outline with each wall moving at `1 / tan(pitch)`
//! (MODEL-003), which CGAL 6 computes with exact predicates.
//!
//! Where parallel walls of two pitches come to lie in one line the weighted
//! straight skeleton is ambiguous (Biedl et al.); the model decides it in
//! MODEL-008 and CGAL in its own way, so those roofs may differ and are
//! only counted. Everywhere else the two must agree to 1e-6: area, total
//! length of hips, valleys and ridges, and the top height.
//!
//! CGAL is a tool of this test only: it is GPL, and nothing of it is linked
//! into or shipped with Tectora (ADR-0013). The test needs the oracle
//! program built by `scripts/cgal_oracle.sh`; its path comes in
//! `TECTORA_CGAL_ORACLE`, and without it the test says so and passes.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::*;
use tectora_roof::LineKind::*;

const EAVE: f64 = 3.0;

/// A sample where parallel walls of two pitches come to lie in one line at
/// the very height at which the walls between them lose their length. The
/// model takes all of it as one event (MODEL-009), and the roof it gives
/// shows neither a step nor a break; CGAL resolves the tie its own way.
const TIES: [usize; 1] = [1899];

struct Sample {
    class: &'static str,
    pts: Vec<(f64, f64)>,
    pitches: Vec<f64>,
}

fn samples() -> Vec<Sample> {
    let mut rng = Rng(0x0C6A_1D0C);
    let mut out = Vec::new();
    for i in 0..4000 {
        let general = i % 2 == 0;
        let mixed = i % 4 >= 2;
        let pts = if general {
            star(&mut rng)
        } else {
            skyline(&mut rng)
        };
        let one = rng.pick(&[15.0, 22.0, 30.0, 38.0, 45.0, 60.0]);
        let pitches = (0..pts.len())
            .map(|_| {
                if mixed {
                    rng.pick(&[15.0, 22.0, 30.0, 38.0, 45.0, 60.0])
                } else {
                    one
                }
            })
            .collect();
        let class = match (general, mixed) {
            (true, false) => "general outline, one pitch",
            (true, true) => "general outline, mixed pitches",
            (false, false) => "right angles, one pitch",
            (false, true) => "right angles, mixed pitches",
        };
        out.push(Sample {
            class,
            pts,
            pitches,
        });
    }
    out
}

/// CGAL's area, total length of hips, valleys and ridges, and top height
/// above the eave for every sample; `None` where it gives no skeleton.
fn cgal(oracle: &str, samples: &[Sample]) -> Vec<Option<[f64; 3]>> {
    let mut input = String::new();
    for s in samples {
        input.push_str(&format!("{}\n", s.pts.len()));
        for (p, pitch) in s.pts.iter().zip(&s.pitches) {
            input.push_str(&format!("{} {} {:.17}\n", p.0, p.1, 1.0 / tan(*pitch)));
        }
    }
    let mut child = Command::new(oracle)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the CGAL oracle starts");
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let out = child.wait_with_output().expect("the CGAL oracle ends");
    writer.join().unwrap().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<Option<[f64; 3]>> = text
        .lines()
        .map(|l| {
            let v: Vec<f64> = l
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            // The fourth figure is the oracle's own check that its faces
            // agree on the height of every shared point.
            (v.len() == 4 && v[3] < 1e-9).then(|| [v[0], v[1], v[2]])
        })
        .collect();
    assert_eq!(rows.len(), samples.len(), "one answer per sample");
    rows
}

#[test]
fn the_kernel_agrees_with_cgals_weighted_straight_skeleton() {
    let Ok(oracle) = std::env::var("TECTORA_CGAL_ORACLE") else {
        println!("TECTORA_CGAL_ORACLE is not set: the comparison with CGAL did not run");
        return;
    };
    let samples = samples();
    let theirs = cgal(&oracle, &samples);
    let mut stats: std::collections::BTreeMap<&str, [usize; 4]> = Default::default();
    let mut errors = Vec::new();
    for (i, (s, theirs)) in samples.iter().zip(theirs).enumerate() {
        let defs: Vec<_> = s.pitches.iter().map(|p| (eave(*p, EAVE), 0.0)).collect();
        let st = stats.entry(s.class).or_default();
        let (Ok(roof), Some(t)) = (build(&s.pts, &defs), theirs) else {
            st[3] += 1;
            errors.push(format!("{i} {}: no answer", s.class));
            continue;
        };
        let ours = [
            roof.area(),
            roof.length(Hip) + roof.length(Valley) + roof.length(Ridge) + roof.length(Break),
            max_z(&roof) - EAVE,
        ];
        // The ambiguous class, told from the input: two walls that face
        // the same way at different pitches. Of those, a roof may differ
        // only where the model's answer shows (a step or a break).
        let facing = (0..s.pts.len()).any(|a| {
            (0..a).any(|b| {
                let dir = |k: usize| {
                    let (p, q) = (s.pts[k], s.pts[(k + 1) % s.pts.len()]);
                    let l = (q.0 - p.0).hypot(q.1 - p.1);
                    ((q.0 - p.0) / l, (q.1 - p.1) / l)
                };
                let (u, v) = (dir(a), dir(b));
                u.0 * v.0 + u.1 * v.1 > 1.0 - 1e-9 && s.pitches[a] != s.pitches[b]
            })
        });
        let parallel =
            facing && (roof.uprights.iter().any(|u| u.area > 1e-9) || roof.length(Break) > 0.0);
        if (0..3).all(|k| (ours[k] - t[k]).abs() <= 1e-6 * t[k].abs().max(1.0)) {
            st[0] += 1;
        } else if s.class == "right angles, mixed pitches" && (parallel || TIES.contains(&i)) {
            st[1] += 1;
        } else {
            st[2] += 1;
            errors.push(format!(
                "{i} {}: ours {ours:?} CGAL {t:?} {:?} {:?}",
                s.class, s.pts, s.pitches
            ));
        }
    }
    println!(
        "against CGAL [the same, parallel walls of two pitches meet, differ otherwise, no answer]:"
    );
    for (class, st) in &stats {
        println!("  {class}: {st:?}");
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let same: usize = stats.values().map(|s| s[0]).sum();
    // Both counts are pinned: a roof that moves between the two classes
    // is a change of behaviour to look at.
    let excused: usize = stats.values().map(|s| s[1]).sum();
    assert_eq!((same, excused), (3880, 120), "the same, excused");
}
