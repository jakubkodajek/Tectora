//! The work bound of a whole-job calculation (audit HUNTIO-004): buildings
//! saved on top of each other, inside every count limit, kept a core busy
//! for minutes (25 copies 50 s, 200 never ended) in the app, the CLI and
//! the browser preview. Counted, not timed: these tests measure steps.

mod support;

use tectora_core::check::WarningKind;
use tectora_core::geom::Point2;
use tectora_core::model::{Chimney, DEFAULT_MATERIAL, EdgeDef, Project, RoofPart};
use tectora_core::result::CalcErrorKind;
use tectora_core::work::{CHECK_LIMIT, LIMIT, TooComplex, bounded_both, bounded_by};

fn edge(x: f64, y: f64) -> EdgeDef {
    EdgeDef {
        start: Point2::new(x, y),
        pitch_deg: 35.0,
        eave_height: 3.0,
        overhang: 0.5,
        half_hip: None,
        breaks: Vec::new(),
        priority: 0,
        direction_rad: None,
        clad: false,
        source: None,
        material: DEFAULT_MATERIAL,
    }
}

/// `n` copies of a 10-wall round building, each turned 0.01 rad: a job
/// saved onto itself, or one MCP rotate with many copies.
fn stacked(n: usize) -> Project {
    let mut p = Project::new("stacked");
    for k in 0..n {
        let edges = (0..10)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 10.0 + k as f64 * 0.01;
                edge(5.0 * a.cos(), 5.0 * a.sin())
            })
            .collect();
        p.parts.push(RoofPart::new(format!("P{k}"), edges));
    }
    p
}

/// `n` separate 10 x 8 m buildings in rows of 20 (a terraced estate).
fn separate(n: usize) -> Project {
    let mut p = Project::new("estate");
    for i in 0..n {
        let (x, y) = ((i % 20) as f64 * 15.0, (i / 20) as f64 * 12.0);
        let edges = [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)]
            .iter()
            .map(|&(dx, dy)| edge(x + dx, y + dy))
            .collect();
        p.parts.push(RoofPart::new(format!("P{i}"), edges));
    }
    p
}

#[test]
fn buildings_stacked_on_each_other_stop_at_the_bound_instead_of_running_for_minutes() {
    let p = stacked(50);
    p.check_limits().expect("inside every count limit");
    // With a small bound the calculation stops there: the joins count
    // their work, wherever it goes.
    let (r, used) = bounded_by(5_000_000, || {
        tectora_core::openings::generate_project(&p).len()
    });
    assert_eq!(r, Err(TooComplex));
    assert_eq!(used, 5_000_000);
}

#[test]
fn ordinary_jobs_stay_far_below_the_bound() {
    // A few stacked copies and a large estate calculate with a small part
    // of the bound, so no real job meets it.
    for p in [stacked(3), separate(200)] {
        p.check_limits().unwrap();
        let (r, used) = bounded_by(LIMIT, || tectora_core::openings::generate_project(&p).len());
        assert_eq!(r, Ok(p.parts.len()), "{}", p.name);
        assert!(used < LIMIT / 50, "{}: {used} steps", p.name);
    }
    for name in [
        "gable", "hip", "half-hip", "pyramid", "shed", "l-shape", "t-shape", "u-shape",
    ] {
        let p = tectora_core::examples::find(name).expect(name).project();
        let (r, used) = bounded_by(LIMIT, || tectora_core::openings::generate_project(&p).len());
        assert!(r.is_ok() && used < LIMIT / 250, "{name}: {used}");
    }
    // Round 3 ARCH-201: the checks above the core, in their own allowance,
    // keep the same distance from it.
    let examples = [
        "gable", "hip", "half-hip", "pyramid", "shed", "l-shape", "t-shape", "u-shape",
    ]
    .map(|name| tectora_core::examples::find(name).expect(name).project());
    for p in [stacked(3), separate(200)].iter().chain(&examples) {
        let (r, _, checks) = bounded_both(LIMIT, CHECK_LIMIT, || {
            tectora_core::openings::generate_project(p).len()
        });
        assert!(r.is_ok(), "{}", p.name);
        assert!(
            checks < CHECK_LIMIT / 50,
            "{}: {checks} check steps",
            p.name
        );
    }
}

#[test]
fn the_app_commands_answer_too_complex_with_its_code() {
    // The bound of `commands`, lowered for this debug build; the other tests
    // here give their bound explicitly.
    // SAFETY: no other test of this binary reads or writes the environment.
    unsafe { std::env::set_var(tectora_core::work::LIMIT_ENV, "5000000") };
    let e = tectora_core::commands::calc(&stacked(50)).unwrap_err();
    assert_eq!(e.code, "too_complex", "{e}");
    assert!(e.detail.contains("too complex to calculate"), "{e}");
    // A nested guard does not swallow the stop into an empty roof.
    let e = tectora_core::commands::export_preview(
        &stacked(50),
        "x".into(),
        "01.01.2026 00:00".into(),
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(e.code, "too_complex", "{e}");
    // A small job still calculates under the same bound.
    assert!(tectora_core::commands::calc(&stacked(2)).is_ok());
}

/// A job of the audit (`tests/fixtures/audit_r1`).
fn audit_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// The building of a one-building job ends either with a calculation error
/// of the reference's kind or with a roof Tectora calculated itself that
/// passes the structural checks; never with an empty, unexplained result.
fn ends_with_error_or_own_roof(name: &str, geos: &[tectora_core::result::RoofGeometry]) {
    assert_eq!(geos.len(), 1, "{name}");
    let g = &geos[0];
    match &g.error {
        Some(e) => assert!(
            matches!(
                e.kind,
                CalcErrorKind::NoEnd
                    | CalcErrorKind::OpenFaces
                    | CalcErrorKind::NoSolution
                    | CalcErrorKind::Cut
                    | CalcErrorKind::Geometry
            ),
            "{name}: {e:?}"
        ),
        None => {
            assert!(
                g.warnings
                    .iter()
                    .any(|w| w.kind == WarningKind::NotCalculatedByCore),
                "{name}: a roof without the core's notice: {:?}",
                g.warnings
            );
            let roof = support::Roof {
                geos: geos.to_vec(),
                lines: Default::default(),
                area: g.faces.iter().map(|f| f.area).sum(),
            };
            let mut report = support::Report::default();
            let mut c = report.case();
            // The eave outline is not public: the faces' own plan area
            // (check 3 then holds by itself; the others still check).
            let plan: f64 = g
                .faces
                .iter()
                .map(|f| support::area_vector(&f.polygon)[2].abs())
                .sum();
            support::check_structure_fit(&mut c, &roof, plan, support::Fit::DacadSteps);
            c.done(name.into());
            report.finish(name);
        }
    }
}

#[test]
fn a_building_whose_faces_never_order_ends_with_an_error() {
    // Audit 2026-12-13 ERR-002: the face-ordering walk of the core moved
    // the same segments round for ever (the CLI, the MCP write tools and
    // the app spun a core until killed). Now it ends by a count.
    let p = audit_job("hang_min");
    p.check_limits().unwrap();
    let inside = p.clone();
    let geos = support::within(20, move || {
        bounded_by(LIMIT, || tectora_core::openings::generate_project(&inside)).0
    })
    .expect("ends below the work bound");
    ends_with_error_or_own_roof("hang_min (bounded)", &geos);
    // Outside a bounded calculation (MCP write tools) it ends too.
    let geos = support::within(20, move || tectora_core::openings::generate_project(&p));
    ends_with_error_or_own_roof("hang_min", &geos);
}

#[test]
fn a_building_the_fallback_cannot_roof_ends_with_its_error() {
    // Audit 2026-12-13 ERR-003: the sweep fallback of this 8-wall building
    // ran to a fixed guard and cleaned up 10 004 faces for 87 s before the
    // building got its error. Now the fallback ends by a count tied to the
    // building, and the building keeps its error.
    let p = audit_job("hang2_plain");
    p.check_limits().unwrap();
    let inside = p.clone();
    let geos = support::within(20, move || {
        bounded_by(LIMIT, || tectora_core::openings::generate_project(&inside)).0
    })
    .expect("ends below the work bound");
    ends_with_error_or_own_roof("hang2_plain (bounded)", &geos);
    assert!(geos[0].error.is_some(), "{:?}", geos[0].warnings);
    let geos = support::within(20, move || tectora_core::openings::generate_project(&p));
    ends_with_error_or_own_roof("hang2_plain", &geos);
}

/// The jobs of the round-2 audit whose roof core or fallback worked for
/// 8 to 50 s of a release build before its refusal (ERR-103, ERR-104,
/// `arch.md` work-bound notes): our own drawings in
/// `tests/fixtures/audit_r2/big`.
const BIG: [&str; 6] = [
    "star160_alone",
    "star160_plus_house",
    "star250",
    "star250_mix",
    "sub_hang2_plain_30_oh",
    "fz_j123",
];

/// How much slower than an ordinary laptop the release timings may run
/// before they fail: the nightly job runs them on shared runners (code
/// review of round 4). The seconds named in the tests are a laptop's; the
/// printed steps show whether the work grew or only the machine was slow.
const RUNNER_MARGIN: f64 = 3.0;

fn big_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r2/big")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// How a bounded calculation of `p` ends, and the steps it used.
fn ends(
    p: &Project,
) -> (
    Result<Vec<tectora_core::result::RoofGeometry>, TooComplex>,
    u64,
) {
    bounded_by(LIMIT, || tectora_core::openings::generate_project(p))
}

#[test]
#[ignore = "release timing: cargo test --release -p tectora-core --test work_bound -- --ignored --nocapture"]
fn the_big_jobs_end_within_five_seconds_of_a_release_build() {
    let mut slow = Vec::new();
    // `TECTORA_BIG=<name>` runs one job (profiling).
    let only = std::env::var("TECTORA_BIG").ok();
    for name in BIG {
        if only.as_deref().is_some_and(|o| o != name) {
            continue;
        }
        let p = big_job(name);
        let t = std::time::Instant::now();
        let (r, used) = ends(&p);
        let secs = t.elapsed().as_secs_f64();
        let how = match &r {
            Err(_) => "too_complex".to_string(),
            Ok(g) => g
                .iter()
                .map(|g| match &g.error {
                    Some(e) => format!("{:?}", e.kind),
                    None => format!("roof {:.2}", g.faces.iter().map(|f| f.area).sum::<f64>()),
                })
                .collect::<Vec<_>>()
                .join(", "),
        };
        println!("{name}: {secs:.2} s, {used} steps, {how}");
        if secs > 5.0 * RUNNER_MARGIN {
            slow.push(format!("{name}: {secs:.2} s"));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}

/// Audit 2026-12-13 round 2 ERR-104 and the work-bound notes of
/// `arch.md`: the roof core's inner comparisons, the fallback's split
/// search and its polygon booleans count, so these buildings end with
/// their own error inside the bound (they ran 8 to 18 s of a release build
/// before). `star250` and `star250_mix` reach the bound itself: the
/// release test above times them.
#[test]
fn big_buildings_end_with_their_error_inside_the_bound() {
    for (name, kind) in [
        ("star160_alone", CalcErrorKind::OpenFaces),
        ("sub_hang2_plain_30_oh", CalcErrorKind::Cut),
        ("fz_j123", CalcErrorKind::Cut),
    ] {
        let (r, used) = ends(&big_job(name));
        let geos = r.unwrap_or_else(|_| panic!("{name}: too complex after {used} steps"));
        assert_eq!(
            geos[0].error.as_ref().map(|e| e.kind),
            Some(kind),
            "{name}: {:?}",
            geos[0].warnings
        );
        assert!(used <= LIMIT, "{name}: {used}");
    }
}

/// Audit 2026-12-13 round 2 ERR-103: a building that fails slowly does
/// not take a building that joins nothing with it: the house far away
/// keeps its roof, the star its own error.
#[test]
fn a_slow_failing_building_does_not_take_a_far_house_with_it() {
    let (r, used) = ends(&big_job("star160_plus_house"));
    let geos = r.unwrap_or_else(|_| panic!("too complex after {used} steps"));
    let errors: Vec<_> = geos
        .iter()
        .map(|g| g.error.as_ref().map(|e| e.kind))
        .collect();
    assert!(
        errors.contains(&Some(CalcErrorKind::OpenFaces)),
        "{errors:?}"
    );
    assert!(
        geos.iter()
            .any(|g| g.error.is_none() && !g.faces.is_empty()),
        "{errors:?}"
    );
}

#[test]
fn stacked_buildings_are_calculated_in_one_pose() {
    // Audit 2026-12-13 round 2 TEST-105 (mutant C12): a building drawn
    // over another (a job saved onto itself) is calculated in pose 0 only,
    // not in each of the eight; two buildings side by side in all eight.
    let runs = |p: &Project| {
        let before = tectora_core::calc::pose_runs();
        tectora_core::openings::generate_project(p);
        tectora_core::calc::pose_runs() - before
    };
    assert_eq!(runs(&stacked(3)), 1, "stacked");
    let mut pair = separate(2);
    for e in &mut pair.parts[1].edges {
        e.start = Point2::new(e.start.x - 5.0, e.start.y);
    }
    assert_eq!(runs(&pair), 8, "a joined pair");
}

fn fan(n: usize) -> Project {
    support::pose::fixture("audit_r3", &format!("fan_{n}"))
}

/// What a bounded calculation gave, for the timing lines: `too_complex`,
/// or each building's area or error.
fn how(r: &Result<Vec<tectora_core::result::RoofGeometry>, TooComplex>) -> String {
    match r {
        Err(_) => "too_complex".to_string(),
        Ok(g) => g
            .iter()
            .map(|g| match &g.error {
                Some(e) => format!("{:?}", e.kind),
                None => format!("{:.3}", support::pose::area(g)),
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// The area of all roofs of a result.
fn total_area(r: &Result<Vec<tectora_core::result::RoofGeometry>, TooComplex>) -> f64 {
    r.as_ref()
        .map_or(f64::NAN, |g| g.iter().map(support::pose::area).sum())
}

/// Round 3 ARCH-201: the fans (`N` four-wall buildings each turned 180/N
/// degrees about one centre, one copy-rotate in the editor) by hand in a
/// release build: seconds, core and check steps and result of fan_12 to
/// fan_30. fan_20 took 30 s and fan_30 over 5 min before the checks above
/// the core counted their polygon overlays.
#[test]
#[ignore = "release timing: cargo test --release -p tectora-core --test work_bound -- --ignored --nocapture fans"]
fn the_fans_end_within_ten_seconds_of_a_release_build() {
    let mut slow = Vec::new();
    for n in [12, 16, 20, 24, 30] {
        let t = std::time::Instant::now();
        let (r, used, checks) = bounded_both(LIMIT, CHECK_LIMIT, || {
            tectora_core::openings::generate_project(&fan(n))
        });
        let secs = t.elapsed().as_secs_f64();
        println!(
            "fan_{n}: {secs:.2} s, {used} core steps, {checks} check steps, {}",
            how(&r)
        );
        let most = if n <= 16 { 3.0 } else { 10.0 };
        if secs > most * RUNNER_MARGIN {
            slow.push(format!("fan_{n}: {secs:.2} s"));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}

/// Round 3 ARCH-201: the checks above the core count their polygon
/// overlays in an allowance of their own and stop the calculation when it
/// is used up, without drawing on the core's.
#[test]
fn the_checks_above_the_core_count_and_stop() {
    let p = fan(12);
    let (r, used, checks) = bounded_both(LIMIT, 5_000_000, || {
        tectora_core::openings::generate_project(&p)
    });
    assert!(r.is_err(), "{}", how(&r));
    assert_eq!(checks, 5_000_000);
    assert!(used < LIMIT, "{used}");
    let (r, used, checks) = bounded_both(LIMIT, CHECK_LIMIT, || {
        tectora_core::openings::generate_project(&p)
    });
    assert_eq!(r.as_ref().map(Vec::len).ok(), Some(12), "{}", how(&r));
    assert!(
        (total_area(&r) - 146.416).abs() <= 0.001,
        "{}",
        total_area(&r)
    );
    assert!(used < LIMIT / 10, "{used}");
    assert!(checks > 0 && checks < CHECK_LIMIT / 4, "{checks}");
}

/// Round 3 ARCH-201: fan_20 gave its roof after 30 s of a release build and
/// fan_30 was too complex only after 5 min; now fan_20 gives the same roof
/// (its core needs 385 076 928 of the 400 million steps) and fan_30 is
/// too complex, each within the bound. About 2 min of a debug test build,
/// so run by hand in release.
#[test]
#[ignore = "about 2 min in debug: cargo test --release -p tectora-core --test work_bound -- --ignored a_fan_of_twenty"]
fn a_fan_of_twenty_keeps_its_roof_and_thirty_is_too_complex() {
    let (r, used, checks) = bounded_both(LIMIT, CHECK_LIMIT, || {
        tectora_core::openings::generate_project(&fan(20))
    });
    assert!((total_area(&r) - 169.089).abs() <= 0.001, "{}", how(&r));
    assert!(used <= LIMIT && checks < CHECK_LIMIT, "{used} {checks}");
    let (r, _, _) = bounded_both(LIMIT, CHECK_LIMIT, || {
        tectora_core::openings::generate_project(&fan(30))
    });
    assert!(r.is_err(), "{}", how(&r));
}

/// A building `w` x `h` m at (`x`, `y`) with every wall at `pitch` degrees,
/// eave `eave` m and overhang 0.3 m.
fn block(x: f64, y: f64, w: f64, h: f64, pitch: f64, eave: f64) -> RoofPart {
    let edges = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
        .iter()
        .map(|&(dx, dy)| support::edge(x + dx, y + dy, pitch, eave, 0.3))
        .collect();
    RoofPart::new("B", edges)
}

/// A ring of `m` corners about (`cx`, `cy`) turned by `turn`: radius `r`
/// at every corner, or `r` and `r / 2` by turns (a star, with inward
/// corners).
fn ring(cx: f64, cy: f64, r: f64, m: usize, turn: f64, star: bool) -> Chimney {
    let corners = (0..m)
        .map(|i| {
            let a = turn + std::f64::consts::TAU * i as f64 / m as f64;
            let r = if star && i % 2 == 1 { r * 0.5 } else { r };
            Point2::new(cx + a.cos() * r, cy + a.sin() * r)
        })
        .collect();
    Chimney {
        corners,
        height: 9.0,
    }
}

/// Round 4 (`discs_<on|off>_<n>_<m>` and `discs1_on_<n>_<m>` of the
/// reviews): `n` regular `m`-gons (convex, so both paths cut them) turned
/// over each other, 2 mm apart, on the roof of the first building (radius
/// 1 m at (4, 3)) or beside every building (radius 3 m at (40, 40)); on a
/// joined pair (10 x 7 m and 9 x 8 m) or on the 10 x 7 m building alone.
fn discs(joined: bool, on: bool, n: usize, m: usize) -> Project {
    let mut p = Project::new("discs");
    p.parts.push(block(0.0, 0.0, 10.0, 7.0, 40.0, 3.5));
    if joined {
        p.parts.push(block(6.0, 3.0, 9.0, 8.0, 35.0, 3.0));
    }
    let (cx, cy, r) = if on {
        (4.0, 3.0, 1.0)
    } else {
        (40.0, 40.0, 3.0)
    };
    p.chimneys = (0..n)
        .map(|i| {
            let turn = i as f64 * std::f64::consts::TAU / n as f64 / m as f64;
            ring(
                cx + 0.002 * i as f64,
                cy + 0.001 * (i % 7) as f64,
                r,
                m,
                turn,
                false,
            )
        })
        .collect();
    p
}

/// Round 4 ARCH-401/402: many-cornered chimneys lying over each other ran
/// for minutes inside the bound: the overlap check of the objects, their
/// unions and the joining of their collinear cut lines were not counted.
/// With a twentieth of each allowance (about a quarter second of a release
/// build) every such job ends within a minute of a debug build, with a
/// roof or too complex, and the checks above the core count their share.
/// The chimneys are convex, so a joined pair reaches the join and its
/// checks (a non-convex one ends at once, round 4 HUNT-302); 500 discs of
/// 500 corners beside the pair ran 16 s of a release build in the overlap
/// check when it counted nothing (code review of the round).
#[test]
fn many_chimneys_over_each_other_end_inside_the_bound() {
    let (core, checks) = (LIMIT / 20, CHECK_LIMIT / 20);
    for (name, p, stop) in [
        ("discs_on_50_60", discs(true, true, 50, 60), false),
        ("discs_off_500_500", discs(true, false, 500, 500), true),
        ("discs1_on_300_300", discs(false, true, 300, 300), true),
    ] {
        let (r, used, spent) = support::within(60, move || {
            let (r, used, spent) = bounded_both(core, checks, || {
                tectora_core::openings::generate_project(&p)
            });
            (r.map(|g| g.len()), used, spent)
        });
        println!("{name}: {r:?}, {used} core steps, {spent} check steps");
        if stop {
            assert_eq!(r, Err(TooComplex), "{name}");
        } else {
            assert_eq!(r, Ok(2), "{name}");
        }
        if name.starts_with("discs_") {
            // The join's audit and the checks between buildings ran and
            // counted: a roof after more than a million check steps, or
            // the checks' whole allowance.
            assert!(spent > 1_000_000, "{name}: {spent} check steps");
        }
        if name == "discs_off_500_500" {
            assert_eq!(spent, checks, "{name}: stopped by the checks");
        }
    }
}

/// Round 4 ARCH-401/402 by hand in a release build: seconds, steps and
/// result of the many-chimney jobs of the review, each within ten seconds.
#[test]
#[ignore = "release timing: cargo test --release -p tectora-core --test work_bound -- --ignored --nocapture chimneys"]
fn many_chimneys_end_within_ten_seconds_of_a_release_build() {
    let mut slow = Vec::new();
    for (name, p) in [
        ("discs_on_50_60", discs(true, true, 50, 60)),
        ("discs_on_200_200", discs(true, true, 200, 200)),
        ("discs_off_300_300", discs(true, false, 300, 300)),
        ("discs_off_500_500", discs(true, false, 500, 500)),
        ("discs1_on_300_300", discs(false, true, 300, 300)),
        ("discs1_on_500_100", discs(false, true, 500, 100)),
    ] {
        let t = std::time::Instant::now();
        let (r, used, checks) = bounded_both(LIMIT, CHECK_LIMIT, || {
            tectora_core::openings::generate_project(&p)
        });
        let secs = t.elapsed().as_secs_f64();
        println!(
            "{name}: {secs:.2} s, {used} core steps, {checks} check steps, {}",
            how(&r)
        );
        if secs > 10.0 * RUNNER_MARGIN {
            slow.push(format!("{name}: {secs:.2} s"));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
