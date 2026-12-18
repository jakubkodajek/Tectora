//! The work bound of a whole-job calculation (audit HUNTIO-004): buildings
//! saved on top of each other, inside every count limit, kept a core busy
//! for minutes (25 copies 50 s, 200 never ended) in the app, the CLI and
//! the browser preview. Counted, not timed: these tests measure steps.

use tectora_core::geom::Point2;
use tectora_core::model::{DEFAULT_MATERIAL, EdgeDef, Project, RoofPart};
use tectora_core::work::{LIMIT, TooComplex, bounded_by};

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

/// A comb: a 5 m deep building with `teeth` wings of 1 x 3 m, about
/// `4 * teeth` walls, standing at `y`.
fn comb(teeth: usize, y: f64) -> RoofPart {
    let w = teeth as f64 * 2.0;
    let mut pts = vec![(0.0, y), (w, y)];
    for t in 0..teeth {
        let x = w - 2.0 * t as f64;
        pts.extend([
            (x, y + 8.0),
            (x - 1.0, y + 8.0),
            (x - 1.0, y + 5.0),
            (x - 2.0, y + 5.0),
        ]);
    }
    pts.pop();
    pts.push((0.0, y + 5.0));
    pts.dedup();
    let edges = pts.into_iter().map(|(x, y)| edge(x, y)).collect();
    RoofPart::new(format!("C{y}"), edges)
}

/// `n` combs of `teeth` teeth side by side, 20 m apart.
fn combs(n: usize, teeth: usize) -> Project {
    let mut p = Project::new("combs");
    p.parts = (0..n).map(|i| comb(teeth, i as f64 * 20.0)).collect();
    p
}

// Four combs of 498 walls, inside every count limit, ran 7 to 23 s
// uncounted (own-core review 2026-12-18): the core's segment loops, the
// sweep's rounds and the plan checks grow with the square of the walls and
// counted nothing. Each now counts its work; in a release build a step is
// about 20 ns, so those four combs stop at the bound after about 5 s and
// one of them (0.6 s) calculates. The counts below are a 240-wall comb's
// in steps (release: core 1.3 million, sweep 3.5 million, checks 2.2
// million).

#[test]
fn the_core_counts_its_work_on_a_building_of_many_walls() {
    let p = combs(1, 60);
    p.check_limits().unwrap();
    let (r, used) = bounded_by(LIMIT, || tectora_core::engine::generate(&p).is_ok());
    assert_eq!(r, Ok(true));
    assert!(used >= 1_000_000, "{used} steps");
}

#[test]
fn the_sweep_counts_its_work_on_a_building_of_many_walls() {
    let part = comb(60, 0.0);
    let (r, used) = bounded_by(LIMIT, || {
        tectora_core::sweep::skeleton::generate(&part).faces.len()
    });
    assert!(r.unwrap() > 0);
    assert!(used >= 2_000_000, "{used} steps");
}

#[test]
fn the_checks_count_their_work_on_a_building_of_many_walls() {
    let p = combs(1, 60);
    let geos = tectora_core::calc::generate_project(&p);
    assert!(geos[0].error.is_none() && !geos[0].faces.is_empty());
    let (r, used) = bounded_by(LIMIT, || {
        tectora_core::check::check_cut(&p.parts, &geos, &[]).len()
    });
    assert_eq!(r, Ok(1));
    assert!(used >= 1_000_000, "{used} steps");
}

#[test]
fn combs_of_many_walls_stop_at_the_bound_with_their_core_sweep_and_checks_counted() {
    // Four 240-wall combs: the job and the fallback sweep of the job,
    // then each comb on its own, then the checks. A tenth of the release
    // bound is reached where only the joins counted before.
    let p = combs(4, 60);
    p.check_limits().unwrap();
    let (r, used) = bounded_by(LIMIT / 10, || {
        tectora_core::openings::generate_project(&p).len()
    });
    assert_eq!(r, Err(TooComplex), "{used} steps");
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
    // of the bound, so no real job meets it. The estate of 200 buildings
    // takes 0.75 s in a release build, which since the core and the checks
    // count their work is 15 million steps (6 % of the bound; before, only
    // the joins counted and it showed under 2 %).
    for (p, share) in [(stacked(3), 50), (separate(200), 10)] {
        p.check_limits().unwrap();
        let (r, used) = bounded_by(LIMIT, || tectora_core::openings::generate_project(&p).len());
        assert_eq!(r, Ok(p.parts.len()), "{}", p.name);
        assert!(used < LIMIT / share, "{}: {used} steps", p.name);
    }
    for name in [
        "gable", "hip", "half-hip", "pyramid", "shed", "l-shape", "t-shape", "u-shape",
    ] {
        let p = tectora_core::examples::find(name).expect(name).project();
        let (r, used) = bounded_by(LIMIT, || tectora_core::openings::generate_project(&p).len());
        assert!(r.is_ok() && used < LIMIT / 250, "{name}: {used}");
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
