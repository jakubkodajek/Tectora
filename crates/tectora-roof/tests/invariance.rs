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
        RoofError::NotCovered(_) => "not covered",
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
    priority: bool,
) {
    run_with(label, count, seed, make, gables, priority, false, 8);
}

/// With `back` the eave walls stand on their wall lines below their eaves
/// (MODEL-017); without it every wall stands on its eave line, which is
/// the sweep alone. At least `floor` tenths of the outlines give a roof.
#[allow(clippy::too_many_arguments)]
fn run_with(
    label: &str,
    count: usize,
    seed: u64,
    make: impl Fn(&mut Rng) -> Vec<(f64, f64)>,
    gables: bool,
    priority: bool,
    back: bool,
    floor: usize,
) {
    run_defs(
        label, count, seed, make, definition, gables, priority, back, floor,
    );
}

/// [`run_with`] with the walls' definitions drawn by `define`.
#[allow(clippy::too_many_arguments)]
fn run_defs(
    label: &str,
    count: usize,
    seed: u64,
    make: impl Fn(&mut Rng) -> Vec<(f64, f64)>,
    define: impl Fn(&mut Rng, bool) -> (Profile, f64),
    gables: bool,
    priority: bool,
    back: bool,
    floor: usize,
) {
    let mut rng = Rng(seed);
    let mut failures = Vec::new();
    let (mut roofs, mut refused) = (0, 0);
    let mut reasons = std::collections::BTreeMap::new();
    for case in 0..count {
        let pts = make(&mut rng);
        let defs: Vec<_> = pts.iter().map(|_| define(&mut rng, gables)).collect();
        let mut ws = build_walls(&pts, &defs);
        for w in &mut ws {
            w.eave_wall &= back;
        }
        if priority {
            for w in &mut ws {
                w.yields = rng.next().is_multiple_of(4);
            }
        }
        let base = roof(&ws);
        match &base {
            Ok(_) => roofs += 1,
            Err(e) if matches!(name(e), "courtyard" | "open" | "no planes" | "not covered") => {
                refused += 1;
                let why = match e {
                    RoofError::NotCovered(why) => why,
                    e => name(e),
                };
                *reasons.entry(why).or_insert(0usize) += 1;
            }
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
        "{label}: {roofs} roofs, {refused} refused {reasons:?}, {} failures",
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
        roofs * 10 >= count * floor,
        "{label}: only {roofs} of {count} outlines gave a roof"
    );
}

/// A definition of which every third leans outward above its first plane
/// (MODEL-023): upright from `rise` above the eave, back out by `out` over
/// half a metre, and a plane again from there.
fn leaning(rng: &mut Rng, gables: bool) -> (Profile, f64) {
    use tectora_roof::Knot;
    let ov = rng.pick(&[0.0, 0.0, 0.3, 0.5]);
    if gables && rng.next().is_multiple_of(6) {
        return (gable(), ov);
    }
    let pitch: f64 = rng.pick(&[30.0, 38.0, 45.0, 60.0]);
    let e = rng.pick(&[3.0, 3.0, 3.4]);
    if !rng.next().is_multiple_of(3) {
        return (eave(pitch, e), ov);
    }
    let slope = 1.0 / pitch.to_radians().tan();
    let rise = rng.pick(&[0.5, 1.0]);
    let out = rng.pick(&[0.25, 0.5, 1.0]) * slope * rise;
    let upper: f64 = rng.pick(&[30.0, 45.0]);
    let knots = vec![
        Knot { z: e, slope },
        Knot {
            z: e + rise,
            slope: 0.0,
        },
        Knot {
            z: e + rise + 0.5,
            slope: -out / 0.5,
        },
        Knot {
            z: e + rise + 1.0,
            slope: 1.0 / upper.to_radians().tan(),
        },
    ];
    (Profile::new(knots).unwrap(), ov)
}

/// MODEL-023: walls that lean outward on random outlines. Every roof
/// passes the self-check with the leaning faces giving back what they lie
/// over, and is the same in every pose.
#[test]
fn outlines_with_walls_that_lean_outward() {
    run_defs(
        "skylines with leaning walls",
        1500,
        0x1EA2_0023,
        skyline,
        leaning,
        true,
        false,
        false,
        5,
    );
    run_defs(
        "skylines with leaning walls above lower roofs",
        1500,
        0x1EA2_0025,
        skyline,
        leaning,
        true,
        false,
        true,
        // A leaning wall on a roof with a lower roof under an overhang
        // is refused by name, so fewer of these give a roof.
        4,
    );
    run_defs(
        "stars with leaning walls",
        1500,
        0x1EA2_0024,
        star,
        leaning,
        false,
        false,
        false,
        5,
    );
}

#[test]
fn general_outlines_with_hips_only() {
    run("stars", 1500, 0x2026_1214, star, false, false);
}

#[test]
fn general_outlines_with_gables_and_breaks() {
    run("stars with gables", 1500, 0x1214_2026, star, true, false);
}

#[test]
fn right_angled_outlines_with_hips_only() {
    run("skylines", 1500, 0x51C7_11E5, skyline, false, false);
}

#[test]
fn right_angled_outlines_with_gables_and_breaks() {
    run(
        "skylines with gables",
        1500,
        0x006A_B1E5,
        skyline,
        true,
        false,
    );
}

/// MODEL-017: with random eave heights and overhangs on every wall, lower
/// roofs run under the overhangs of higher eaves at the inside corners.
/// What the model cannot place it refuses by name.
#[test]
fn right_angled_outlines_with_overhangs_above_lower_roofs() {
    run_with(
        "skylines under overhangs",
        3000,
        0x0017_0A1E,
        skyline,
        true,
        false,
        true,
        7,
    );
}

#[test]
fn general_outlines_with_overhangs_above_lower_roofs() {
    run_with(
        "stars under overhangs",
        3000,
        0x0017_57A2,
        star,
        true,
        false,
        true,
        8,
    );
}

/// A skyline whose longer walls are cut in two, so that walls in line with
/// different definitions part, meet and catch up with each other.
fn cut_skyline(rng: &mut Rng) -> Vec<(f64, f64)> {
    let pts = skyline(rng);
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        out.push(a);
        let len = (b.0 - a.0).hypot(b.1 - a.1);
        if len >= 2.0 && rng.next().is_multiple_of(2) {
            let t = (1.0 + (rng.next() % (len as u64 - 1)) as f64) / len;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    out
}

#[test]
fn right_angled_outlines_with_walls_in_line() {
    run("walls in line", 3000, 0x0051_DE5A, cut_skyline, true, false);
}

#[test]
fn right_angled_outlines_with_walls_in_line_and_priority() {
    run(
        "walls in line with priority",
        3000,
        0x0090_17E5,
        cut_skyline,
        true,
        true,
    );
}

/// Three walls come to lie in one line at one height (MODEL-008,
/// MODEL-009): which plane goes on is settled for all of them together, so
/// the roof is the same from every start corner and mirrored.
#[test]
fn walls_that_meet_in_one_line_at_one_height() {
    let t = |deg: f64| 1.0 / tan(deg);
    // B (45°, eave 3.0, overhang 0.5) reaches the line of A (25°) and C
    // (30°), both from 3.5 without an overhang, at 3.5.
    let back: Vec<Wall> = {
        let pts = [
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 8.0),
            (8.0, 8.0),
            (4.0, 8.0),
            (0.0, 8.0),
        ];
        let defs = [
            (eave(45.0, 3.0), 0.0),
            (eave(45.0, 3.0), 0.0),
            (eave(25.0, 3.5), 0.0),
            (eave(45.0, 3.0), 0.5),
            (eave(30.0, 3.5), 0.0),
            (eave(45.0, 3.0), 0.0),
        ];
        walls(&pts, &defs)
    };
    // W1 (45°, overhang 0.3, with priority) and W3 (38°) catch up with W2
    // (60°, no overhang) at one height.
    let front: Vec<Wall> = {
        let (s1, s2, s3) = (t(45.0), t(60.0), t(38.0));
        let h = 0.3 / (s1 - s2);
        let pts = [
            (0.0, 0.0),
            (2.0, 0.0),
            (4.0, 0.0),
            (8.0, 0.0),
            (8.0, 8.0),
            (0.0, 8.0),
        ];
        let defs = [
            (eave(45.0, 3.0), 0.3),
            (eave(60.0, 3.0), 0.0),
            (eave(38.0, 3.0), (s3 - s2) * h),
            (eave(45.0, 3.0), 0.3),
            (eave(45.0, 3.0), 0.3),
            (eave(45.0, 3.0), 0.3),
        ];
        let mut ws = walls(&pts, &defs);
        ws[0].yields = true;
        ws
    };
    let mut errors = Vec::new();
    for (label, ws) in [("back", &back), ("front", &front)] {
        let n = ws.len();
        let base = figures(&roof(ws).unwrap(), false);
        for k in 0..n {
            let turned: Vec<Wall> = (0..n).map(|i| ws[(i + k) % n].clone()).collect();
            for (mirrored, v) in [(false, turned.clone()), (true, mirror(&turned))] {
                let got = figures(&roof(&v).unwrap(), mirrored);
                if got
                    .iter()
                    .zip(&base)
                    .any(|(a, b)| (a - b).abs() > 1e-6 * b.abs().max(1.0))
                {
                    errors.push(format!(
                        "{label} from corner {k}, mirrored {mirrored}: {got:?}, want {base:?}"
                    ));
                }
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

/// Two overhangs that face each other and just close a recess (MODEL-002):
/// the roof, or its refusal, is the same from every start corner and
/// mirrored (MODEL-012), with the walls on their eave lines and with the
/// higher ones standing back (MODEL-017).
#[test]
fn a_recess_the_overhangs_just_close_from_every_corner() {
    type Outline = (Vec<(f64, f64)>, Vec<(Profile, f64)>);
    let u: Outline = (
        vec![
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 8.0),
            (8.0, 8.0),
            (8.0, 3.0),
            (6.0, 3.0),
            (6.0, 8.0),
            (0.0, 8.0),
        ],
        vec![
            (eave(60.0, 4.0), 0.8),
            (gable(), 0.0),
            (eave(30.0, 4.0), 1.2),
            (eave(60.0, 1.0), 0.8),
            (eave(60.0, 1.0), 0.5),
            (eave(60.0, 3.0), 1.2),
            (gable(), 1.2),
            (eave(20.0, 2.0), 0.3),
        ],
    );
    let notch: Outline = (
        vec![
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 4.0),
            (8.0, 4.0),
            (8.0, 3.0),
            (6.0, 3.0),
            (6.0, 4.0),
            (0.0, 4.0),
        ],
        vec![
            (eave(45.0, 2.5), 0.3),
            (eave(45.0, 2.5), 0.3),
            (gable(), 0.5),
            (eave(20.0, 3.0), 1.2),
            (eave(30.0, 2.5), 0.5),
            (eave(60.0, 1.0), 0.8),
            (eave(20.0, 2.5), 0.5),
            (eave(20.0, 3.0), 1.2),
        ],
    );
    let mut failures = Vec::new();
    for (which, (pts, defs)) in [u, notch].into_iter().enumerate() {
        for back in [false, true] {
            let mut ws = walls(&pts, &defs);
            for w in &mut ws {
                w.eave_wall &= back;
            }
            let base = roof(&ws);
            let n = ws.len();
            for start in 0..n {
                let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
                for (what, v, mirrored) in [
                    ("start", turned.clone(), false),
                    ("mirrored from", mirror(&turned), true),
                ] {
                    let same = match (&base, roof(&v)) {
                        (Ok(a), Ok(b)) => figures(a, false)
                            .iter()
                            .zip(figures(&b, mirrored))
                            .all(|(x, y)| (x - y).abs() <= 1e-6 * x.abs().max(1.0)),
                        (Err(a), Err(b)) => *a == b,
                        _ => false,
                    };
                    if !same {
                        failures.push(format!("outline {which} back={back} {what} {start}"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A wall that stands back comes into the roof later only when it is
/// shorter than the overhang of the lower eave beside it (MODEL-017). One
/// that has no side in the eave outline for another reason does not: a
/// wall of 2.25 m that a slot of 0.25 m closes over, and the floor of a
/// slot. The roof, or its refusal, is the same from every start corner
/// and mirrored (MODEL-012).
#[test]
fn a_wall_without_a_side_in_the_eave_outline_from_every_corner() {
    type Outline = (Vec<(f64, f64)>, Vec<(Profile, f64)>);
    let low = || (eave(45.0, 3.0), 0.5);
    let high = || (eave(45.0, 6.0), 0.5);
    let closed: Outline = (
        vec![
            (0.0, 0.0),
            (15.25, 0.0),
            (15.25, 8.5),
            (11.25, 8.5),
            (11.25, 4.0),
            (11.0, 4.0),
            (11.0, 6.25),
            (10.0, 6.25),
            (10.0, 4.0),
            (6.0, 4.0),
            (6.0, 6.0),
            (0.0, 6.0),
        ],
        vec![
            low(),
            low(),
            (eave(30.0, 3.0), 0.5),
            (eave(60.0, 3.0), 0.5),
            low(),
            high(),
            (gable(), 0.5),
            high(),
            high(),
            low(),
            low(),
            low(),
        ],
    );
    let floor: Outline = (
        vec![
            (0.0, 0.0),
            (12.5, 0.0),
            (12.5, 6.0),
            (6.5, 6.0),
            (6.5, 3.0),
            (6.0, 3.0),
            (6.0, 3.25),
            (3.0, 3.25),
            (3.0, 3.0),
            (0.0, 3.0),
        ],
        vec![
            (eave(60.0, 3.0), 0.3),
            (eave(38.0, 3.0), 0.5),
            (eave(45.0, 3.5), 0.5),
            (eave(38.0, 3.0), 0.5),
            (eave(38.0, 3.5), 0.8),
            (eave(38.0, 6.0), 0.0),
            (eave(38.0, 3.0), 0.0),
            (eave(45.0, 3.5), 0.0),
            (gable(), 0.8),
            (eave(60.0, 6.0), 0.3),
        ],
    );
    let mut failures = Vec::new();
    for (which, (pts, defs)) in [closed, floor].into_iter().enumerate() {
        let ws = walls(&pts, &defs);
        let base = roof(&ws);
        let n = ws.len();
        for start in 0..n {
            let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
            for (what, v, mirrored) in [
                ("start", turned.clone(), false),
                ("mirrored from", mirror(&turned), true),
            ] {
                let got = roof(&v);
                let same = match (&base, &got) {
                    (Ok(a), Ok(b)) => figures(a, false)
                        .iter()
                        .zip(figures(b, mirrored))
                        .all(|(x, y)| (x - y).abs() <= 1e-6 * x.abs().max(1.0)),
                    (Err(a), Err(b)) => a == b,
                    _ => false,
                };
                if !same {
                    failures.push(format!(
                        "outline {which}, {what} corner {start}: {:?} against {:?}",
                        got.as_ref().map(|r| figures(r, mirrored)),
                        base.as_ref().map(|r| figures(r, false)),
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The lines of a roof by kind and ends in space, rounded to 1e-6, each
/// line from its lower-ordered end: what a roof is whatever the walls are
/// numbered.
fn lines_of(r: &Roof) -> Vec<(String, [i64; 6])> {
    let key = |p: [f64; 3]| p.map(|x| (x * 1e6).round() as i64);
    let mut v: Vec<_> = r
        .lines
        .iter()
        .map(|l| {
            let (a, b) = (key(l.a), key(l.b));
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            (
                format!("{:?}", l.kind),
                [a[0], a[1], a[2], b[0], b[1], b[2]],
            )
        })
        .collect();
    v.sort();
    v
}

/// MODEL-012, MODEL-017, MODEL-021: two plate roofs whose waiting walls
/// came in at another corner, or another one first, depending on the
/// wall the outline started at (their figures are derived in
/// `overhangs.rs`, `a_run_passed_round_an_inside_corner_comes_in_alike_from_every_start`
/// and `a_waiting_wall_does_not_come_in_across_a_wall_without_length`),
/// and the second outline with other overhangs, which was refused from
/// the start at the notch's back: every start gives the same lines.
#[test]
fn waiting_walls_give_the_same_lines_from_every_start() {
    // The corners and the overhangs of each outline.
    type Plate = (Vec<(f64, f64)>, Vec<f64>);
    let outlines: [Plate; 3] = [
        (
            vec![
                (0.0, 0.0),
                (0.25, 0.0),
                (0.5, 0.0),
                (0.5, -0.5),
                (1.5, -0.5),
                (1.5, 0.0),
                (6.0, 0.0),
                (6.0, 4.0),
                (0.0, 4.0),
            ],
            vec![0.01, 0.5, 1.5, 0.3, 0.5, 0.5, 0.5, 0.5, 0.8],
        ),
        (
            vec![
                (0.0, 0.0),
                (1.0, 0.0),
                (1.0, 0.5),
                (2.0, 0.5),
                (2.0, 0.0),
                (6.0, 0.0),
                (6.0, 0.25),
                (6.0, 0.5),
                (7.0, 0.5),
                (7.0, 4.0),
                (0.0, 4.0),
            ],
            vec![0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 1.0],
        ),
        // The second outline with other overhangs: the notch's west side
        // and the wall on `x = 6` wait between the same two planes, and
        // at the notch's corner the side, whose line the corner reaches,
        // comes in, not the wall five metres away (math review
        // own-core-34, MATH-004).
        (
            vec![
                (0.0, 0.0),
                (1.0, 0.0),
                (1.0, 0.5),
                (2.0, 0.5),
                (2.0, 0.0),
                (6.0, 0.0),
                (6.0, 0.25),
                (6.0, 0.5),
                (7.0, 0.5),
                (7.0, 4.0),
                (0.0, 4.0),
            ],
            vec![0.01, 0.0, 1.5, 0.3, 0.01, 0.01, 0.5, 1.5, 0.0, 0.5, 2.5],
        ),
    ];
    let mut failures = Vec::new();
    for (which, (pts, o)) in outlines.iter().enumerate() {
        let defs: Vec<_> = o.iter().map(|&o| (eave(45.0, 6.0 - o), o)).collect();
        let ws = walls(pts, &defs);
        let base = lines_of(&roof(&ws).unwrap_or_else(|e| panic!("outline {which}: {e:?}")));
        let n = ws.len();
        for start in 1..n {
            let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
            match roof(&turned) {
                Ok(r) if lines_of(&r) == base => {}
                Ok(r) => failures.push(format!(
                    "outline {which}, start {start}: {:?} against {base:?}",
                    lines_of(&r)
                )),
                Err(e) => failures.push(format!("outline {which}, start {start}: {e:?}")),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A low side wall that the overhang of the back of its notch closes
/// keeps its plane under that overhang (MODEL-017): the roof is the same
/// from every start corner and mirrored (MODEL-012). The notch of
/// `overhangs.rs::a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it`
/// 0.29, 0.30 and 0.31 deep, and that test's second roof; and the roofs
/// of `the_plane_beyond_a_notch_above_the_backs_ends_at_its_hip_with_the_low_side`,
/// `the_backs_plane_over_a_low_side_keeps_its_pitch_break` and
/// `a_back_as_drawn_one_plane_with_the_wall_beside_it_draws_no_line_between`.
#[test]
fn a_low_side_closed_by_the_overhang_of_the_back_from_every_corner() {
    let notch = |d: f64| {
        walls(
            &[
                (0.0, 0.0),
                (4.0, 0.0),
                (4.0, d),
                (6.0, d),
                (6.0, 0.0),
                (12.0, 0.0),
                (12.0, 8.0),
                (0.0, 8.0),
            ],
            &[
                (eave(45.0, 3.0), 0.5),
                (eave(45.0, 2.4), 0.5),
                (eave(45.0, 3.0), 0.8),
                (eave(45.0, 3.0), 0.5),
                (eave(45.0, 2.2), 0.5),
                (gable(), 0.0),
                (eave(45.0, 3.0), 0.5),
                (gable(), 0.0),
            ],
        )
    };
    let second = walls(
        &[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 0.8),
            (7.0, 0.8),
            (7.0, 0.0),
            (12.0, 0.0),
            (12.0, 8.0),
            (0.0, 8.0),
        ],
        &[
            (eave(37.0, 2.6), 0.5),
            (eave(60.0, 3.0), 0.3),
            (eave(45.0, 3.4), 1.2),
            (eave(45.0, 3.0), 0.5),
            (eave(30.0, 3.4), 0.0),
            (gable(), 0.3),
            (eave(45.0, 3.0), 0.5),
            (gable(), 0.0),
        ],
    );
    // MATH-001, MATH-003, MATH-005 of the math review own-core-34:
    // the plane beyond the notch above the back's, a back with a pitch
    // break, and a back one plane as drawn with the wall beside it.
    let mut beyond_above = notch(0.29);
    beyond_above[0].profile = eave(45.0, 3.3);
    let mut broken_back = notch(0.29);
    broken_back[2].profile = broken(45.0, 3.0, &[(3.4, 60.0)]);
    // A bay's lower south eave past a wall without overhang, under the
    // overhang of the wall in line beyond (overhangs.rs,
    // a_lower_eave_past_a_wall_without_overhang_runs_under_the_overhang_beyond).
    let bay = {
        let mut defs: Vec<(Profile, f64)> = (0..9).map(|_| (eave(45.0, 6.0), 0.0)).collect();
        defs[1] = (eave(45.0, 5.5), 0.5);
        defs[3] = (eave(45.0, 4.5), 1.5);
        walls(
            &[
                (0.0, 0.0),
                (6.0, 0.0),
                (6.0, 1.0),
                (6.0, 2.0),
                (6.5, 2.0),
                (6.5, 4.0),
                (6.0, 4.0),
                (6.0, 6.0),
                (0.0, 6.0),
            ],
            &defs,
        )
    };
    let mut hanging = notch(0.29);
    hanging[0].profile = eave(45.0, 2.55);
    // MATH-001 of the math review own-core-35: the plane east of the
    // notch 1 mm (4 mm) above the back's, a valley drawn on one hand only.
    let mm = |d: f64, defs: &[(Profile, f64)]| {
        walls(
            &[
                (0.0, 0.0),
                (4.0, 0.0),
                (4.0, d),
                (6.0, d),
                (6.0, 0.0),
                (12.0, 0.0),
                (12.0, 8.0),
                (0.0, 8.0),
            ],
            defs,
        )
    };
    let one_mm = mm(
        0.501,
        &[
            (eave(45.0, 3.0), 0.0),
            (eave(45.0, 3.0), 0.5),
            (eave(45.0, 3.0), 0.5),
            (eave(45.0, 3.4), 0.5),
            (eave(45.0, 2.2), 0.8),
            (gable(), 0.0),
            (eave(45.0, 2.0), 0.0),
            (gable(), 0.0),
        ],
    );
    let four_mm = mm(
        0.804,
        &[
            (eave(45.0, 3.0), 0.0),
            (eave(45.0, 3.3), 1.2),
            (eave(45.0, 3.0), 0.8),
            (eave(45.0, 3.0), 0.3),
            (eave(45.0, 2.4), 0.0),
            (eave(45.0, 2.4), 0.5),
            (eave(45.0, 3.4), 0.8),
            (eave(45.0, 3.4), 0.0),
        ],
    );
    let mut failures = Vec::new();
    for (which, ws) in [
        ("planes 1 mm apart", one_mm),
        ("planes 4 mm apart", four_mm),
        ("bay past a bare wall", bay),
        ("verge 0.46 above", hanging),
        ("0.29", notch(0.29)),
        ("0.30", notch(0.30)),
        ("0.31", notch(0.31)),
        ("second", second),
        ("west 3.3", beyond_above),
        ("broken back", broken_back),
        ("0.2999", notch(0.2999)),
    ] {
        let Ok(base) = roof(&ws) else {
            failures.push(format!("{which}: refused"));
            continue;
        };
        let n = ws.len();
        for start in 0..n {
            let turned: Vec<Wall> = (0..n).map(|i| ws[(i + start) % n].clone()).collect();
            for (what, v, mirrored) in [
                ("start", turned.clone(), false),
                ("mirrored from", mirror(&turned), true),
            ] {
                let same = roof(&v).is_ok_and(|b| {
                    figures(&base, false)
                        .iter()
                        .zip(figures(&b, mirrored))
                        .all(|(x, y)| (x - y).abs() <= 1e-6 * x.abs().max(1.0))
                });
                if !same {
                    failures.push(format!("{which} {what} {start}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Whether a face's outline in plan is a simple polygon without a slot or
/// a tab thinner than `1e-4` m (`BESIDE_EPS`): any two sides that do not
/// share a corner are at least that far apart, and no corner turns back
/// on the side before it.
fn thin_spots(r: &Roof) -> Vec<String> {
    let dist = |p: V2, a: V2, b: V2| {
        let d = b - a;
        let t = ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0);
        (p - (a + d * t)).len()
    };
    let mut out = Vec::new();
    for (k, f) in r.faces.iter().enumerate() {
        let q: Vec<V2> = f.polygon.iter().map(|p| V2::new(p[0], p[1])).collect();
        let n = q.len();
        for i in 0..n {
            let (a, b) = (q[i], q[(i + 1) % n]);
            for j in i + 2..n {
                if (j + 1) % n == i {
                    continue;
                }
                let (c, d) = (q[j], q[(j + 1) % n]);
                let gap = dist(a, c, d)
                    .min(dist(b, c, d))
                    .min(dist(c, a, b))
                    .min(dist(d, a, b));
                if gap < 1e-4 {
                    out.push(format!(
                        "face {k} (wall {}) sides {i} and {j} {gap:.2e} apart",
                        f.wall
                    ));
                }
            }
        }
    }
    out
}

/// MODEL-012, MODEL-014: the pieces of one plane joined into one face
/// leave no slot where a sliver between them was dropped. The house of the
/// pose property `mixed_eaves_mirror_swaps_verge_sides` (`tectora-core`)
/// that a chimney then refused as drawn: a face of the plane of wall 7 had
/// a slot 0.15 mm long and 0.01 mm wide (the two long sides of a sliver
/// of 1e-9 m2 that was dropped after its neighbours were cut along it).
/// Every face outline is simple, with no two sides that do not meet closer
/// than 1e-4 m, as drawn, mirrored and from every corner, and the area is
/// the same in every pose.
#[test]
fn joined_faces_keep_no_slot_of_a_dropped_sliver_in_any_pose() {
    let pts = [
        (0.0, 0.0),
        (1.1669920628065424, 0.0),
        (1.1669920628065424, 1.1),
        (4.766497360435011, 1.1),
        (4.766497360435011, 0.0),
        (10.418838200955294, 0.0),
        (10.418838200955294, 4.0),
        (0.0, 4.0),
    ];
    let defs = [
        (eave(67.0668446543814, 3.9594966224765784), 0.0),
        (gable(), 0.41547357528314294),
        (eave(45.0, 2.0), 0.7093637264536338),
        (eave(50.726914914791415, 2.0), 0.0),
        (
            eave(11.799021780764328, 4.780359483712251),
            0.6772677899114359,
        ),
        (eave(10.0, 5.811688110263863), 0.0),
        (
            eave(58.443598298367995, 4.7217006382588975),
            1.0935143505426201,
        ),
        (
            eave(29.034774388960795, 4.394108146513986),
            1.0261844004498184,
        ),
    ];
    let drawn = walls(&pts, &defs);
    let mut poses: Vec<(String, Vec<Wall>)> = Vec::new();
    for s in 0..drawn.len() {
        let mut w = drawn.clone();
        w.rotate_left(s);
        poses.push((format!("start {s}"), w.clone()));
        poses.push((format!("mirrored, start {s}"), mirror(&w)));
    }
    let mut area: Option<f64> = None;
    let mut bad = Vec::new();
    for (label, w) in &poses {
        match roof(w) {
            Ok(r) => {
                for s in thin_spots(&r) {
                    bad.push(format!("{label}: {s}"));
                }
                let a = *area.get_or_insert(r.area());
                if (r.area() - a).abs() > 1e-6 {
                    bad.push(format!("{label}: area {} want {a}", r.area()));
                }
            }
            Err(e) => bad.push(format!("{label}: {e:?}")),
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// MODEL-014: `faces::union` drops a side shorter than the distance at
/// which two corners are one (`16·POINT_EPS`, 1.6 µm) and corners that lie
/// on the straight line between their neighbours. Two such sides in a row
/// (a corner cut twice by the noise of the arithmetic) never open an
/// outline or make one that crosses itself: the result is either `None`
/// (the pieces stay separate faces) or simple counter-clockwise outlines
/// whose area is the pieces' area to `AREA_EPS` per square metre, the
/// bound `union` itself keeps. Two unit squares side by side, the outer
/// corner `(2, 1)` of the second replaced by two sides of length `t` in a
/// row, for `t` from far below to far above that distance: cut in
/// (a notch), stepped out, and cut off straight (a chamfer in two sides).
/// The squares join into one face, except where both sides are dropped
/// and the gap they leave, `t·√2` for the notch and the step, is wider
/// than that distance: there the chain is open and `union` gives `None`
/// (bounded: from `16·POINT_EPS / √2` to `16·POINT_EPS`).
#[test]
fn joining_faces_with_two_dropped_sides_in_a_row_never_opens_an_outline() {
    let area = |p: &[V2]| {
        (0..p.len())
            .map(|i| p[i].cross(p[(i + 1) % p.len()]))
            .sum::<f64>()
            / 2.0
    };
    let crossing = |r: &[V2]| {
        let n = r.len();
        let s = |p: V2, q: V2, x: V2| (q - p).cross(x - p);
        (0..n).any(|i| {
            (i + 2..n).any(|j| {
                (j + 1) % n != i && {
                    let (a, b, c, d) = (r[i], r[(i + 1) % n], r[j], r[(j + 1) % n]);
                    s(a, b, c) * s(a, b, d) < 0.0 && s(c, d, a) * s(c, d, b) < 0.0
                }
            })
        })
    };
    let first = vec![
        V2::new(0.0, 0.0),
        V2::new(1.0, 0.0),
        V2::new(1.0, 1.0),
        V2::new(0.0, 1.0),
    ];
    let mut bad = Vec::new();
    let near = 16.0 * tectora_roof::predicates::POINT_EPS;
    for k in 0..40 {
        let t = 1e-8 * 1.4f64.powi(k);
        let h = t / 2f64.sqrt();
        let corners: [(&str, [V2; 3]); 3] = [
            (
                "notch",
                [
                    V2::new(2.0, 1.0 - t),
                    V2::new(2.0 - t, 1.0 - t),
                    V2::new(2.0 - t, 1.0),
                ],
            ),
            (
                "step",
                [
                    V2::new(2.0, 1.0 - t),
                    V2::new(2.0 + t, 1.0 - t),
                    V2::new(2.0 + t, 1.0),
                ],
            ),
            (
                "chamfer",
                [
                    V2::new(2.0, 1.0 - 2.0 * h),
                    V2::new(2.0 - h, 1.0 - h),
                    V2::new(2.0 - 2.0 * h, 1.0),
                ],
            ),
        ];
        for (name, c) in corners {
            let gap = (c[2] - c[0]).len();
            let mut second = vec![V2::new(1.0, 0.0), V2::new(2.0, 0.0)];
            second.extend(c);
            second.push(V2::new(1.0, 1.0));
            let pieces = area(&first) + area(&second);
            let Some(rings) = tectora_roof::faces::union(&[first.clone(), second]) else {
                if !(t <= near && gap > near && name != "chamfer") {
                    bad.push(format!("{name} t {t:.2e}: not joined"));
                }
                continue;
            };
            if rings.len() != 1 {
                bad.push(format!("{name} t {t:.2e}: {} outlines", rings.len()));
            }
            let whole: f64 = rings.iter().map(|r| area(r)).sum();
            if (whole - pieces).abs() > 1e-6 * pieces {
                bad.push(format!("{name} t {t:.2e}: area {whole}, pieces {pieces}"));
            }
            for r in &rings {
                if r.len() < 3 || area(r) <= 0.0 || crossing(r) {
                    bad.push(format!("{name} t {t:.2e}: not a simple outline {r:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
