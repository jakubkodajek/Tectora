//! Joined jobs give the same figures wherever they lie on the plan (audit
//! 2026-12-13 MATH-001, MATH-002; owner rule 2 of 2026-12-13: a figure
//! that depends on where the job lies is wrong even where the reference
//! gives it). The jobs are our own drawings in `tests/fixtures/audit_r1`;
//! the expected figures are closed forms.

mod support;

use std::collections::BTreeMap;

use tectora_core::Project;
use tectora_core::check::WarningKind;
use tectora_core::geom::Point2;
use tectora_core::openings::generate_project;
use tectora_core::roof::RoofGeometry;

fn audit_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// `p` with every wall moved by `(dx, dy)` (the jobs have no objects).
fn moved(p: &Project, dx: f64, dy: f64) -> Project {
    let mut q = p.clone();
    for e in q.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
        e.start = Point2::new(e.start.x + dx, e.start.y + dy);
    }
    q
}

fn area(g: &RoofGeometry) -> f64 {
    g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area
}

fn lines(g: &RoofGeometry) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for l in &g.lines {
        *out.entry(l.dacad_code().to_string()).or_default() += l.length();
    }
    out.retain(|_, v| v.abs() > 1e-9);
    out
}

fn job_lines(geos: &[RoofGeometry]) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for g in geos {
        for (k, v) in lines(g) {
            *out.entry(k).or_default() += v;
        }
    }
    out
}

fn kinds(g: &RoofGeometry) -> Vec<WarningKind> {
    let mut k: Vec<WarningKind> = g.warnings.iter().map(|w| w.kind).collect();
    k.sort_by_key(|k| format!("{k:?}"));
    k
}

/// What a job gives, by building: area, line totals, warning kinds.
type Figures = Vec<(f64, BTreeMap<String, f64>, Vec<WarningKind>)>;

fn figures(geos: &[RoofGeometry]) -> Figures {
    geos.iter().map(|g| (area(g), lines(g), kinds(g))).collect()
}

fn same(a: &Figures, b: &Figures) -> Result<(), String> {
    if a.len() != b.len() {
        return Err(format!("{} against {} buildings", a.len(), b.len()));
    }
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if (x.0 - y.0).abs() > 1e-6 {
            return Err(format!("building {i}: area {} against {}", x.0, y.0));
        }
        let codes: std::collections::BTreeSet<&String> = x.1.keys().chain(y.1.keys()).collect();
        for c in codes {
            let (u, v) = (
                x.1.get(c).copied().unwrap_or(0.0),
                y.1.get(c).copied().unwrap_or(0.0),
            );
            if (u - v).abs() > 1e-6 {
                return Err(format!("building {i}: {c} {u} against {v}"));
            }
        }
        if x.2 != y.2 {
            return Err(format!(
                "building {i}: warnings {:?} against {:?}",
                x.2, y.2
            ));
        }
    }
    Ok(())
}

const JOBS: [&str; 5] = ["tr_0_0", "touchb_0_0", "annex", "pyr", "twohip"];

#[test]
fn a_joined_job_gives_the_same_figures_wherever_it_lies() {
    let offsets = [
        (0.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (0.0, 1e-7),
        (10.0, 0.0),
        (37.5, -12.25),
        (-20.0, -20.0),
        (0.003, 0.007),
        (1234.56, -789.01),
    ];
    let mut bad = Vec::new();
    for name in JOBS {
        let p = audit_job(name);
        let want = figures(&generate_project(&p));
        for (dx, dy) in offsets {
            let got = figures(&generate_project(&moved(&p, dx, dy)));
            if let Err(e) = same(&got, &want) {
                bad.push(format!("{name} moved by ({dx}, {dy}): {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_face_cut_by_the_annex_has_the_area_of_its_outline() {
    let geos = generate_project(&audit_job("tr_0_0"));
    let house = &geos[0];
    // The whole face of wall 2 less the polygon the annex cuts from it.
    let want = 64.4974 - 18.604;
    let face: f64 = house
        .faces
        .iter()
        .filter(|f| f.edge == 2)
        .map(|f| f.area)
        .sum();
    assert!((face - want).abs() < 0.02, "{face} against {want}");
    // Since round 2 D2 the job keeps the pose whose join agrees with its
    // own geometry: each piece is the join's own figure, within the
    // join's centimetre of its outline (measured 0.025; addendum r2e).
    for f in house.faces.iter().filter(|f| f.edge == 2) {
        let own = support::norm(support::area_vector(&f.polygon));
        assert!(
            (own - f.area).abs() < 0.05,
            "face of wall 2: booked {} against its polygon's {own}",
            f.area
        );
    }
    // No joined face of the five jobs is booked more than the repair's
    // tolerance (0.25 m², plan addendum 1 A1) off its own outline.
    for name in JOBS {
        for g in &generate_project(&audit_job(name)) {
            for f in &g.faces {
                let own = support::norm(support::area_vector(&f.polygon));
                assert!(
                    (own - f.area).abs() < 0.25 + 0.02,
                    "{name}, face of wall {}: booked {} against its polygon's {own}",
                    f.edge,
                    f.area
                );
            }
        }
    }
    let os: Vec<f64> = geos
        .iter()
        .flat_map(|g| &g.lines)
        .filter(|l| l.dacad_code() == "OS")
        .map(|l| l.length())
        .collect();
    assert!(
        !os.iter().any(|l| (l - 2.06).abs() < 0.01),
        "the spur under the annex is still a line: {os:?}"
    );
    // A pose whose join agrees with its geometry exists and is kept: no
    // correction was needed (round 2 D2, rank 3; round 1 pinned the
    // correction of the drawn position).
    assert!(
        !house
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::JoinCorrected),
        "{:?}",
        house.warnings
    );
}

#[test]
fn a_verge_over_the_annex_roof_is_counted() {
    let geos = generate_project(&audit_job("touchb_0_0"));
    let house = lines(&geos[0]);
    let verge = house.get("OL").copied().unwrap_or(0.0) + house.get("OR").copied().unwrap_or(0.0);
    assert!(
        (verge - 4.0 * 5.874).abs() < 0.02,
        "house verge {verge}: {house:?}"
    );
    let job = job_lines(&geos);
    for code in ["OL", "OR"] {
        let v = job.get(code).copied().unwrap_or(0.0);
        assert!((v - 20.24).abs() < 0.02, "{code} {v}: {job:?}");
    }
}

#[test]
fn an_annex_in_front_of_the_house_has_no_hidden_overhang() {
    let geos = generate_project(&audit_job("annex"));
    let total: f64 = geos.iter().map(area).sum();
    assert!((total - 179.49).abs() < 0.02, "{total}");
    let job = job_lines(&geos);
    assert!(
        (job.get("WH").copied().unwrap_or(0.0) - 4.0).abs() < 0.02,
        "{job:?}"
    );
    assert!(!job.contains_key("OS"), "{job:?}");
    for g in &geos {
        assert!(
            !kinds(g).contains(&WarningKind::HiddenUnderNeighbour),
            "{:?}",
            g.warnings
        );
    }

    let geos = generate_project(&audit_job("pyr"));
    let total: f64 = geos.iter().map(area).sum();
    let want = 17.0 * 9.0 / 40f64.to_radians().cos();
    assert!((total - want).abs() < 1.0, "{total} against {want}");
    for g in &geos {
        assert!(
            !kinds(g).contains(&WarningKind::UncoveredPlan),
            "{:?}",
            g.warnings
        );
    }
}

// ------------------------------------------------- orientation (round 2)
//
// Audit 2026-12-13 round 2 (MATH-101 to 104, HUNT-101 to 103, HUNT-106;
// plan `audit-r2-core` D1 to D4): a joined job gives one result in its
// eight axis poses (quarter turns, each mirrored) and under moves, and
// that result is right against an independent measure. The jobs are our
// own drawings in `tests/fixtures/audit_r2`; the figures are the
// reviewers' grid recomputation (`truth.py`) or closed forms.

use support::pose;

fn r2(name: &str) -> Project {
    pose::fixture("audit_r2", name)
}

/// The house and annex of `h101/pair_only` with a dormer on the back
/// face, a chimney on the east face and a roof window on the west face:
/// a joined job with every kind of object for the pose maps.
fn pair_with_objects() -> Project {
    use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
    let mut p = r2("h101/pair_only");
    let d = default_params(
        DormerKind::Gable,
        Point2::new(5.0, 7.0),
        std::f64::consts::PI,
        4.5,
    );
    p.dormers.push(build_dormer(&d));
    p.chimneys.push(tectora_core::Chimney {
        corners: vec![
            Point2::new(6.0, 3.0),
            Point2::new(6.6, 3.0),
            Point2::new(6.6, 3.6),
            Point2::new(6.0, 3.6),
        ],
        height: 9.0,
    });
    p.windows.push(tectora_core::RoofWindow {
        x: 0.8,
        y: 3.0,
        width: 0.8,
        height: 1.2,
    });
    p
}

/// `tr_0_0` (round 1) with a chimney on the house's eave face.
fn tr_with_chimney() -> Project {
    let mut p = audit_job("tr_0_0");
    p.chimneys.push(tectora_core::Chimney {
        corners: vec![
            Point2::new(3.0, 2.0),
            Point2::new(3.6, 2.0),
            Point2::new(3.6, 2.6),
            Point2::new(3.0, 2.6),
        ],
        height: 9.0,
    });
    p
}

/// Every reproducer of round 2 (one job of each family: the eight poses
/// cover its turned and mirrored files) and the five of round 1.
fn pose_jobs() -> Vec<(String, Project)> {
    let mut jobs: Vec<(String, Project)> = [
        "cut_r136_0",
        "hid_overlap_side_0",
        "hid_overlap_side_60",
        "hidden_false_r149",
        "hidden_false_r63",
        "neg_r143_0",
        "neg_r25_0",
        "neg_r25_15",
        "tr_0_0_mirrored_x",
        "verge_03apart_0",
        "wv_r124_0",
        "h101/pair_only",
        "h101/garage_at_-20.001",
        "h102/four_buildings",
        "h102/high_annex",
        "h103/four_buildings_clean_before",
        "h103/rotated_annex",
        "step_ridge",
        "cross_gable_leanto",
        "turned_1_145",
        "deep_3_12",
        "three_1_125",
        "pitch_3_97",
        "pitch_3_278",
    ]
    .iter()
    .map(|n| (n.to_string(), r2(n)))
    .collect();
    jobs.extend(JOBS.iter().map(|n| (format!("r1/{n}"), audit_job(n))));
    jobs.push(("pair_with_objects".into(), pair_with_objects()));
    jobs.push(("tr_with_chimney".into(), tr_with_chimney()));
    // Round 3 MATH-001: a ridge just above a neighbour's roof.
    jobs.extend(
        RIDGE_JOBS
            .iter()
            .map(|(n, _, _)| n.to_string())
            .chain(RIDGE_SCAN.iter().map(|d| format!("ridge_scan_dy{d}")))
            .map(|n| (format!("r3/{n}"), pose::fixture("audit_r3", &n))),
    );
    jobs
}

/// Runs `f` over `jobs` on a few threads and collects the failures.
fn over_jobs(
    jobs: Vec<(String, Project)>,
    f: impl Fn(&str, &Project) -> Vec<String> + Sync,
) -> Vec<String> {
    let jobs = std::sync::Mutex::new(jobs);
    let bad = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let Some((name, p)) = jobs.lock().unwrap().pop() else {
                        break;
                    };
                    let b = f(&name, &p);
                    bad.lock().unwrap().extend(b);
                }
            });
        }
    });
    let mut b = bad.into_inner().unwrap();
    b.sort();
    b
}

#[test]
fn a_joined_job_is_the_same_in_every_pose() {
    let bad = over_jobs(pose_jobs(), |name, p| {
        let mut bad = Vec::new();
        let want = pose::figures(&generate_project(p));
        for k in 1..8 {
            let got = pose::figures(&generate_project(&pose::pose(p, k)));
            // A mirrored job's left verges are the job's right ones.
            let got = if k >= 4 { pose::unmirrored(&got) } else { got };
            if let Err(e) = pose::same(&got, &want, 0.1, 0.1) {
                bad.push(format!("{name} pose {k}: {e}"));
            }
        }
        for (dx, dy) in [(13.0, -7.25), (-0.001, 0.0), (250.125, 99.5)] {
            let got = pose::figures(&generate_project(&pose::moved(p, dx, dy)));
            if let Err(e) = pose::same(&got, &want, 1e-6, 1e-6) {
                bad.push(format!("{name} moved by ({dx}, {dy}): {e}"));
            }
        }
        bad
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Building `part`'s area, line totals and kinds in each of the 8 poses,
/// as figures of the job (a mirrored pose's left verges are the job's
/// right ones).
fn in_poses(p: &Project) -> Vec<pose::Figures> {
    (0..8)
        .map(|k| {
            let f = pose::figures(&generate_project(&pose::pose(p, k)));
            if k >= 4 { pose::unmirrored(&f) } else { f }
        })
        .collect()
}

/// Checks `ok` on each pose of job `name`; collects what fails.
fn each_pose(
    name: &str,
    p: &Project,
    ok: impl Fn(&pose::Figures) -> Result<(), String>,
) -> Vec<String> {
    in_poses(p)
        .iter()
        .enumerate()
        .filter_map(|(k, f)| ok(f).err().map(|e| format!("{name} pose {k}: {e}")))
        .collect()
}

fn near(what: &str, got: f64, want: f64, tol: f64) -> Result<(), String> {
    if (got - want).abs() <= tol {
        Ok(())
    } else {
        Err(format!("{what} {got:.3}, want {want} ± {tol}"))
    }
}

fn line(f: &pose::Figures, part: usize, code: &str) -> f64 {
    f[part].1.get(code).copied().unwrap_or(0.0)
}

fn job_line(f: &pose::Figures, code: &str) -> f64 {
    (0..f.len()).map(|i| line(f, i, code)).sum()
}

fn no_negative_or_overcut(f: &pose::Figures) -> Result<(), String> {
    for (i, b) in f.iter().enumerate() {
        if b.0 < 0.0 {
            return Err(format!("building {i} area {:.3} below 0", b.0));
        }
        if b.2.contains(&WarningKind::CutExceedsFace) {
            return Err(format!("building {i} cut_exceeds_face"));
        }
    }
    Ok(())
}

#[test]
fn a_joined_job_has_the_measured_figures_in_every_pose() {
    type Check = Box<dyn Fn(&pose::Figures) -> Result<(), String> + Sync>;
    let cases: Vec<(&str, Check)> = vec![
        (
            "cut_r136_0",
            Box::new(|f| near("house", f[0].0, 134.7, 0.2)),
        ),
        (
            "hid_overlap_side_60",
            Box::new(|f| near("house", f[0].0, 110.5, 0.3)),
        ),
        (
            "neg_r143_0",
            Box::new(|f| {
                near("house", f[0].0, 96.5, 0.2)?;
                near("annex", f[1].0, 71.7, 0.2)?;
                no_negative_or_overcut(f)
            }),
        ),
        (
            "neg_r25_15",
            Box::new(|f| {
                near("annex", f[1].0, 54.9, 0.3)?;
                no_negative_or_overcut(f)
            }),
        ),
        (
            // Closed form of the annex alone (3 x 3, three walls at 20°,
            // gable in front, no overhang; nothing of it inside the
            // house's walls): two trapezoids (3 + 1.5) / 2 x 1.5 / cos 20°
            // = 3.5916 and a triangle 3 x 1.5 / 2 / cos 20° = 2.3944,
            // 9.5776 (plan addendum r2d; the review's 9.48 used a wrong
            // face polygon).
            "h106/high_annex",
            Box::new(|f| {
                near("annex", f[1].0, 9.578, 0.05)?;
                near("house", f[0].0, 209.55, 0.05)
            }),
        ),
        (
            "h103/rotated_annex",
            Box::new(|f| {
                near("annex", f[1].0, 49.72, 0.1)?;
                if f.iter().any(|b| !b.2.is_empty()) {
                    return Err(format!(
                        "warnings {:?}",
                        f.iter().map(|b| &b.2).collect::<Vec<_>>()
                    ));
                }
                Ok(())
            }),
        ),
        (
            "tr_0_0_mirrored_x",
            Box::new(|f| near("house", f[0].0, 110.4, 0.3)),
        ),
        (
            "wv_r124_0",
            Box::new(|f| near("WV", job_line(f, "WV"), 7.91, 0.1)),
        ),
        (
            "hidden_false_r149",
            Box::new(|f| {
                near("K", job_line(f, "K"), 14.06, 0.1)?;
                near("OL + OR", job_line(f, "OL") + job_line(f, "OR"), 37.2, 0.1)?;
                if f.iter()
                    .any(|b| b.2.contains(&WarningKind::HiddenUnderNeighbour))
                {
                    return Err("hidden_under_neighbour".into());
                }
                Ok(())
            }),
        ),
        (
            "verge_03apart_0",
            Box::new(|f| near("OR", job_line(f, "OR"), 20.63, 0.1)),
        ),
    ];
    let mut bad = Vec::new();
    std::thread::scope(|s| {
        let hs: Vec<_> = cases
            .iter()
            .map(|(name, ok)| s.spawn(move || each_pose(name, &r2(name), |f| ok(f))))
            .collect();
        for h in hs {
            bad.extend(h.join().unwrap());
        }
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_high_annex_books_its_mirror_image_walls_alike() {
    let mut bad = Vec::new();
    let p = r2("h106/high_annex");
    for k in 0..8 {
        let geos = generate_project(&pose::pose(&p, k));
        let wall = |e: usize| -> f64 {
            geos[1]
                .faces
                .iter()
                .filter(|f| f.edge == e)
                .map(|f| f.area)
                .sum()
        };
        // A mirrored pose lists the walls backwards (`pose::mirrored`):
        // drawn walls 1 and 3 are its walls 2 and 0.
        let (a, b) = if k >= 4 { (2, 0) } else { (1, 3) };
        if (wall(a) - wall(b)).abs() > 0.01 || wall(a) < 2.0 {
            bad.push(format!(
                "pose {k}: walls 1 and 3 {:.3} / {:.3}",
                wall(a),
                wall(b)
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// HUNT-101: a garage that touches nothing changes nothing of the
/// joined house and annex, wherever it stands.
#[test]
fn a_detached_building_does_not_change_a_joined_pair() {
    let pair = pose::figures(&generate_project(&r2("h101/pair_only")));
    let mut bad = Vec::new();
    for g in [
        "garage_at_-20.000",
        "garage_at_-20.001",
        "garage_at_-23.655_-17.065",
        "garage_at_-38.275_-25.325",
        "garage_at_-45.585_-29.455",
    ] {
        let got = pose::figures(&generate_project(&r2(&format!("h101/{g}"))));
        if let Err(e) = pose::same(&got[..2].to_vec(), &pair, 1e-6, 1e-6) {
            bad.push(format!("{g}: {e}"));
        }
        if (got[2].0 - 13.348).abs() > 0.001 {
            bad.push(format!("{g}: garage {:.4}", got[2].0));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ------------------------------------- reference samples decided (r2b)
//
// Plan addendum r2b: two private reference samples no longer match the
// reference by decision (owner rule 2): their figure there depends on
// where the job lies. These look-alikes of our own carry the same shape
// and pin the geometric figure in every pose and under moves.

/// The moves of addendum r2b's tests.
const R2B_MOVES: [(f64, f64); 4] = [(7.0, 5.0), (15.0, 7.0), (102.0, 100.0), (0.37, 0.11)];

/// Job `p` in its 8 poses and moved by [`R2B_MOVES`], each with a name.
fn r2b_variants(p: &Project) -> Vec<(String, Project)> {
    (0..8)
        .map(|k| (format!("pose {k}"), pose::pose(p, k)))
        .chain(
            R2B_MOVES
                .iter()
                .map(|&(dx, dy)| (format!("moved by ({dx}, {dy})"), pose::moved(p, dx, dy))),
        )
        .collect()
}

/// TRAING06's shape: the top of the lower wing's face under the verge
/// overhang of the higher roof, which runs on in one plane over it, is
/// no ridge: the house alone has F 11.8 + 3.0.
#[test]
fn a_ridge_under_the_overhang_of_the_higher_roof_is_not_counted() {
    let alone = pose::figures(&generate_project(&r2("step_alone")));
    near("step_alone F", line(&alone, 0, "F"), 14.80, 0.02).unwrap();
    let mut bad = Vec::new();
    for (how, p) in r2b_variants(&r2("step_ridge")) {
        let geos = generate_project(&p);
        let f = pose::figures(&geos);
        let area: f64 = f.iter().map(|b| b.0).sum();
        let r = near("house F", line(&f, 0, "F"), 14.80, 0.02)
            .and(near("annex F", line(&f, 1, "F"), 2.00, 0.02))
            .and(near("house WS", line(&f, 0, "WS"), 6.40, 0.02))
            .and(near("area", area, 178.84, 0.05))
            .and(if f.iter().any(|b| b.3) {
                Err("an error".into())
            } else {
                Ok(())
            });
        if let Err(e) = r {
            bad.push(format!("{how}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    // The join itself has the knife edge: where the job lies at (7, 5) its
    // own result counts the 0.40 m as ridge. This pins the join, not a
    // wanted figure.
    let drawn = pose::figures(&tectora_core::calc::generate_project_as_drawn(
        &pose::moved(&r2("step_ridge"), 7.0, 5.0),
    ));
    near("as drawn house F", line(&drawn, 0, "F"), 15.20, 0.02).unwrap();
}

/// HINT04's shape: the two verges of a gable over a lean-to are free roof
/// edges (the lean-to meets the gable plane metres below them) and are
/// counted in every pose and wherever the job lies.
#[test]
fn the_verges_of_a_gable_over_a_lean_to_are_counted() {
    let alone = pose::figures(&generate_project(&r2("cross_gable")));
    near("cross_gable OL", line(&alone, 0, "OL"), 32.72, 0.03).unwrap();
    near("cross_gable OR", line(&alone, 0, "OR"), 32.72, 0.03).unwrap();
    let mut bad = Vec::new();
    for (how, p) in r2b_variants(&r2("cross_gable_leanto")) {
        let f = pose::figures(&generate_project(&p));
        let r = near(
            "house OL + OR",
            line(&f, 0, "OL") + line(&f, 0, "OR"),
            65.43,
            0.05,
        )
        .and(near("house OL", line(&f, 0, "OL"), 32.72, 0.03))
        .and(near("house OR", line(&f, 0, "OR"), 32.72, 0.03))
        .and(near("lean-to OL", line(&f, 1, "OL"), 3.299, 0.01))
        .and(near("lean-to OR", line(&f, 1, "OR"), 3.299, 0.01))
        .and(near("WV", job_line(&f, "WV"), 3.10, 0.02))
        .and(near("K", job_line(&f, "K"), 40.40, 0.02));
        if let Err(e) = r {
            bad.push(format!("{how}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A box whose eave face lies in the house's roof plane (plan addendum
/// r2c): the shared region is counted once and belongs to the building
/// later in the job's list, in every pose and wherever the job lies, with
/// nothing to correct and nothing hidden. Total: the house's two faces,
/// 2 x 12.8 x 5.0 / cos 40° (the box's 3 x 0.7 m beyond the ridge lies
/// over the house's north face and replaces that part of it).
#[test]
fn a_roof_plane_shared_by_two_buildings_is_counted_once() {
    use tectora_core::check::WarningKind;
    let total = 2.0 * 12.8 * 5.0 / 40f64.to_radians().cos();
    assert!((total - 167.093).abs() < 0.01, "{total}");
    let mut bad = Vec::new();
    for (name, house, other, want) in [
        ("box_same_plane", 0, 1, (144.770, 22.323)),
        ("box_same_plane_first", 1, 0, (164.351, 2.741)),
    ] {
        for (how, p) in r2b_variants(&r2(name)) {
            let f = pose::figures(&generate_project(&p));
            let sum: f64 = f.iter().map(|b| b.0).sum();
            let kinds: Vec<WarningKind> = f.iter().flat_map(|b| b.2.clone()).collect();
            let r = near("house", f[house].0, want.0, 0.05)
                .and(near("box", f[other].0, want.1, 0.03))
                .and(near("total", sum, total, 0.05))
                .and(
                    match kinds.iter().find(|k| {
                        matches!(
                            k,
                            WarningKind::JoinCorrected | WarningKind::HiddenUnderNeighbour
                        )
                    }) {
                        Some(k) => Err(format!("{k:?}")),
                        None => Ok(()),
                    },
                );
            if let Err(e) = r {
                bad.push(format!("{name} {how}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// `p` with every building mapped by the editor's own Rotate / Mirror
/// ([`transform_part`], as the app and the MCP do it).
fn in_editor(p: &Project, m: tectora_core::edit::transform::PlanMap) -> Project {
    let mut q = p.clone();
    for i in 0..q.parts.len() {
        tectora_core::edit::transform::transform_part(&mut q, i, m, 0);
    }
    q
}

#[test]
fn a_joined_job_turned_or_mirrored_in_the_editor_keeps_its_figures() {
    // Audit 2026-12-13 round 2 TEST-102: the editor's Mirror of `tr_0_0`
    // gave 171.92 m² against 159.25 m². Every building through the
    // editor's Rotate 90 / 180 / 270 and Mirror 0 / 90 about the origin:
    // the figures of the job within the classes of the poses (0.1 m², 0.1
    // m, the same warning kinds; a mirror's left verges are the right ones).
    use tectora_core::edit::transform::PlanMap;
    let o = Point2::new(0.0, 0.0);
    let maps = [
        PlanMap::Rotate {
            centre: o,
            deg: 90.0,
        },
        PlanMap::Rotate {
            centre: o,
            deg: 180.0,
        },
        PlanMap::Rotate {
            centre: o,
            deg: 270.0,
        },
        PlanMap::Mirror {
            centre: o,
            deg: 0.0,
        },
        PlanMap::Mirror {
            centre: o,
            deg: 90.0,
        },
    ];
    // The editor has no single operation that turns a whole job: the test
    // turns each building in turn. The jobs have no objects: in between,
    // an object on the first building can lie on the second's old place,
    // and the rule "what lies on it goes along" rightly takes it.
    let jobs = JOBS.iter().map(|n| (n.to_string(), audit_job(n))).collect();
    let bad = over_jobs(jobs, |name, p| {
        let want = pose::figures(&generate_project(p));
        maps.iter()
            .filter_map(|m| {
                let got = pose::figures(&generate_project(&in_editor(p, *m)));
                let got = if m.flips() {
                    pose::unmirrored(&got)
                } else {
                    got
                };
                pose::same(&got, &want, 0.1, 0.1)
                    .err()
                    .map(|e| format!("{name} {m:?}: {e}"))
            })
            .collect()
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Every plan point a building's result holds (faces, lines, gables, clad
/// gable pieces, places of line deductions, dormer footprints, cut-out
/// plans), each moved back by `(dx, dy)`.
fn result_points(g: &RoofGeometry, dx: f64, dy: f64) -> Vec<[f64; 3]> {
    let back = |v: &[f64; 3]| [v[0] - dx, v[1] - dy, v[2]];
    let plan = |v: &Point2| [v.x - dx, v.y - dy, 0.0];
    let mut out: Vec<[f64; 3]> = Vec::new();
    out.extend(g.faces.iter().flat_map(|f| f.polygon.iter().map(back)));
    out.extend(g.lines.iter().flat_map(|l| [back(&l.a), back(&l.b)]));
    out.extend(g.gables.iter().flat_map(|p| p.iter().map(back)));
    // Round 4 TEST-406 (mutant M1): the clad gable pieces and the places
    // of the line deductions are moved back from the frame too.
    out.extend(
        g.clad_faces
            .iter()
            .flat_map(|c| c.pieces.iter().flatten().map(back)),
    );
    out.extend(
        g.minus_at
            .iter()
            .flatten()
            .flat_map(|(a, b)| [back(a), back(b)]),
    );
    out.extend(g.footprints.iter().flat_map(|p| p.iter().map(plan)));
    out.extend(g.cut_plans.iter().flat_map(|p| p.iter().map(plan)));
    out
}

#[test]
fn a_joined_job_with_objects_lies_where_it_is_drawn_wherever_that_is() {
    // Audit 2026-12-13 round 2 TEST-103: the move of dormers, towers and
    // hand-drawn faces into the calculation's frame, and the move back of
    // gables and dormer footprints, could be dropped with every test green
    // (every joined test job started at the origin). The house and annex
    // with a dormer, a chimney, a roof window, a tower on the annex and a
    // hand-drawn face, moved: the same figures and every point of the
    // result moved with the job.
    let mut p = pair_with_objects();
    p.towers.push(tectora_core::tower::Tower::pyramid(
        Point2::new(3.75, -2.0),
        1.5,
        6.0,
        2.0,
    ));
    p.manual_faces.push(tectora_core::model::ManualFace {
        points: vec![
            Point2::new(12.0, 1.0),
            Point2::new(14.0, 1.0),
            Point2::new(14.0, 3.0),
            Point2::new(12.0, 3.0),
        ],
        pitch_deg: 30.0,
        label: String::new(),
    });
    // The dormer of `pair_with_objects` (eave 4.5) lies below the roof at
    // its front; this one stands on it and gives the house its gables.
    use tectora_core::edit::dormers::{DormerKind, build_dormer, default_params};
    let d = default_params(
        DormerKind::Gable,
        Point2::new(5.0, 7.0),
        std::f64::consts::PI,
        5.6,
    );
    p.dormers = vec![build_dormer(&d)];
    let want = generate_project(&p);
    assert!(
        !want[0].gables.is_empty(),
        "the dormer gives the house gables"
    );
    // Round 3 TEST-201: a frame that drops an object drops it at every
    // place alike, so the figures each object makes are pinned too (from
    // the job without that object): the tower cuts the annex (34.241
    // without it) and gives the house 3.92 m of WS and 3.0 m of WV; the
    // dormer gives the house its valleys K (none without it, 92.964 m²);
    // the chimney 0.6 m of WH (93.825 m² without it); the window 0.96 m²
    // (94.315 m² without it).
    let f = pose::figures(&want);
    let mut bad = Vec::new();
    for (what, got, pinned) in [
        ("house area", f[0].0, 93.355),
        ("annex area", f[1].0, 31.304),
        ("house WS", line(&f, 0, "WS"), 9.399),
        ("house WV", line(&f, 0, "WV"), 5.600),
        ("house K", line(&f, 0, "K"), 3.697),
        ("house WH", line(&f, 0, "WH"), 6.100),
    ] {
        if let Err(e) = near(what, got, pinned, 0.001) {
            bad.push(e);
        }
    }
    for (dx, dy) in [(37.5, -12.25), (1234.56, -789.01)] {
        let got = generate_project(&pose::moved(&p, dx, dy));
        if let Err(e) = pose::same(&pose::figures(&got), &pose::figures(&want), 1e-6, 1e-6) {
            bad.push(format!("moved by ({dx}, {dy}): {e}"));
        }
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            let (a, b) = (result_points(g, dx, dy), result_points(w, 0.0, 0.0));
            let off = a.len() != b.len()
                || a.iter()
                    .zip(&b)
                    .any(|(u, v)| (0..3).any(|k| (u[k] - v[k]).abs() > 1e-6));
            if off {
                bad.push(format!(
                    "moved by ({dx}, {dy}): building {i}'s points do not move with it"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn roofs_nearly_in_one_plane_are_counted_once() {
    // Plan addendum r2f, point 1: a house whose verge overhang lies over an
    // annex's parallel south face, the annex's eave raised by `d`. From 2
    // to 6.5 cm above (5 cm square to the face) the core does not build
    // the house's overhang there: the strip is counted once, on the
    // annex. That 53.848 row is the reference's own reading, pinned on
    // purpose (accepted in r2f). At 1.7 cm the strip was counted by
    // neither roof (a roof hides another only where it is itself
    // counted); within the one-plane limit the later building keeps its
    // whole face (r2c).
    let base = r2("near_plane");
    let rows: [(f64, [f64; 2]); 5] = [
        (-0.030, [54.827, 18.276]),
        (0.0, [53.848, 18.276]),
        (0.021, [52.216, 19.581]),
        (0.030, [52.216, 19.581]),
        (0.060, [53.838, 19.566]),
    ];
    let mut bad = Vec::new();
    for (d, want) in rows {
        let mut p = base.clone();
        for e in &mut p.parts[1].edges {
            e.eave_height += d;
        }
        let f = pose::figures(&generate_project(&p));
        for (i, w) in want.iter().enumerate() {
            if (f[i].0 - w).abs() > 0.01 {
                bad.push(format!("d {d}: building {i} area {:.3}, want {w}", f[i].0));
            }
        }
        for k in 1..8 {
            let got = pose::figures(&generate_project(&pose::pose(&p, k)));
            let got = if k >= 4 { pose::unmirrored(&got) } else { got };
            if let Err(e) = pose::same(&got, &f, 0.1, 0.1) {
                bad.push(format!("d {d} pose {k}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_joined_job_turned_by_an_odd_angle_keeps_its_area_within_a_seventh_of_a_percent() {
    // Plan addendum r2f, point 4 (TEST-102, odd half): an odd angle is no
    // pose. The core's own pieces differ at odd angles, each face within
    // the audit's 0.25 m²: up to about 0.1 % of the area (twohip at 45°,
    // +0.28 m² of 253.25). Bound 0.15 %; every building calculated, the
    // same warning kinds.
    use tectora_core::edit::transform::PlanMap;
    let o = Point2::new(0.0, 0.0);
    let jobs = JOBS.iter().map(|n| (n.to_string(), audit_job(n))).collect();
    let bad = over_jobs(jobs, |name, p| {
        let want = pose::figures(&generate_project(p));
        let total = |f: &pose::Figures| f.iter().map(|b| b.0).sum::<f64>();
        let mut bad = Vec::new();
        for deg in [17.0, 30.0, 45.0, 63.0] {
            let got = pose::figures(&generate_project(&in_editor(
                p,
                PlanMap::Rotate { centre: o, deg },
            )));
            let off = (total(&got) - total(&want)) / total(&want);
            if off.abs() > 0.0015 {
                bad.push(format!(
                    "{name} at {deg}°: area off by {:.4} %",
                    100.0 * off
                ));
            }
            for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                if g.3 || g.2 != w.2 {
                    bad.push(format!(
                        "{name} at {deg}°: building {i} error {} kinds {:?} vs {:?}",
                        g.3, g.2, w.2
                    ));
                }
            }
        }
        bad
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn merged_walls_name_the_kept_wall_first_in_a_mirrored_job() {
    // Review of b19e171 CODE-001: the mirrored drawings of a house whose
    // back wall is two walls in line (40° and 25°): `merged_walls` names
    // the wall whose pitch the roof takes (40°) first, then the one it
    // absorbs, in every pose.
    let mut bad = Vec::new();
    for k in 4..8 {
        let p = r2(&format!("mw{k}"));
        let g = &generate_project(&p)[0];
        let Some(w) = g
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::MergedWalls)
        else {
            bad.push(format!("mw{k}: no merged_walls"));
            continue;
        };
        let pitches: Vec<f64> = w
            .edges
            .iter()
            .map(|&e| p.parts[0].edges[e].pitch_deg)
            .collect();
        if pitches != [40.0, 25.0] {
            bad.push(format!("mw{k}: edges {:?}, pitches {pitches:?}", w.edges));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Review of b19e171 MATH-002: the reviewer's jobs whose kept pose lost
/// part of a roof, with the building and its own measure.
const OWN_JOBS: [(&str, usize, f64); 5] = [
    ("turned_1_145", 0, 101.70),
    ("deep_3_12", 0, 99.87),
    ("three_1_125", 0, 104.39),
    ("pitch_3_97", 0, 139.43),
    ("pitch_3_278", 1, 34.49),
];

#[test]
fn the_kept_pose_is_the_one_its_own_roof_confirms() {
    // Plan addendum r2g, step 9 (MATH-002): of the eight poses the job
    // keeps one whose areas its buildings' own roofs (less what covers
    // them) confirm; before, four poses that lost 0.9 m² of the house of
    // turned_1_145 (and booked its ridge as S) outranked them.
    let mut bad = Vec::new();
    for (name, b, want) in OWN_JOBS {
        let f = pose::figures(&generate_project(&r2(name)));
        if let Err(e) = near(&format!("{name} building {b}"), f[b].0, want, 0.05) {
            bad.push(e);
        }
    }
    let f = pose::figures(&generate_project(&r2("turned_1_145")));
    if (line(&f, 0, "F") - 8.46).abs() > 0.01
        || line(&f, 0, "S").abs() > 1e-6
        || line(&f, 0, "P").abs() > 1e-6
    {
        bad.push(format!("turned_1_145 house lines {:?}", f[0].1));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_group_with_a_building_inside_another_is_calculated_as_drawn() {
    // Plan addendum r2g, MATH-004: the own measure does not hold for a
    // building inside another's walls, so such a group stays in pose 0;
    // turned or mirrored it can differ (deep_3_76: 6.41 m back abutment
    // or gorge, ± 0.2 m²). Pinned as drawn, calculated once.
    let p = r2("deep_3_76");
    let before = tectora_core::calc::pose_runs();
    let f = pose::figures(&generate_project(&p));
    assert_eq!(tectora_core::calc::pose_runs() - before, 1);
    assert!(
        (f[0].0 - 75.792).abs() < 0.01 && (f[1].0 - 2.462).abs() < 0.01,
        "{f:?}"
    );
    assert!((job_line(&f, "WH") - 6.41).abs() < 0.01, "{f:?}");
    assert!(f[1].2.contains(&WarningKind::InsideAnother), "{f:?}");
}

#[test]
fn a_turned_rectangular_tower_on_a_joined_annex_is_the_same_in_every_pose() {
    // Round 3 TEST-201 (mutant M35): a rectangular tower turned by 30°
    // on the annex of the joined pair: its rotation turns with each pose,
    // so all eight give pose 0's figures, and the shaft cuts the annex.
    let mut p = r2("h101/pair_only");
    let bare = pose::figures(&generate_project(&p))[1].0;
    let mut t = tectora_core::tower::Tower::pyramid(Point2::new(3.75, -2.0), 2.0, 6.0, 2.0);
    t.depth = Some(1.0);
    t.rotation_deg = 30.0;
    p.towers.push(t);
    let want = pose::figures(&generate_project(&p));
    assert!(
        want[1].0 < bare - 1.0,
        "annex {:.3} against {bare:.3} without the tower",
        want[1].0
    );
    let mut bad = Vec::new();
    for k in 1..8 {
        let got = pose::figures(&generate_project(&pose::pose(&p, k)));
        let got = if k >= 4 { pose::unmirrored(&got) } else { got };
        if let Err(e) = pose::same(&got, &want, 0.1, 0.1) {
            bad.push(format!("pose {k}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_chimney_on_a_joined_verge_keeps_its_side_in_every_pose() {
    // Round 3 TEST-202: the house of the joined pair with a gable on its
    // west wall and a chimney on that gable's verge: OL and OR (the
    // verges of that gable) are pose 0's in all eight poses, a mirror's
    // swapped back.
    let mut p = r2("h101/pair_only");
    p.parts[0].edges[3].pitch_deg = 90.0;
    p.chimneys = vec![tectora_core::Chimney {
        corners: vec![
            Point2::new(-0.3, 4.0),
            Point2::new(0.3, 4.0),
            Point2::new(0.3, 4.6),
            Point2::new(-0.3, 4.6),
        ],
        height: 9.0,
    }];
    let want = pose::figures(&generate_project(&p));
    assert!(
        line(&want, 0, "OL") > 1.0 && line(&want, 0, "OR") > 1.0,
        "{want:?}"
    );
    let mut bad = Vec::new();
    for k in 1..8 {
        let got = pose::figures(&generate_project(&pose::pose(&p, k)));
        let got = if k >= 4 { pose::unmirrored(&got) } else { got };
        for code in ["OL", "OR"] {
            if let Err(e) = near(
                &format!("pose {k} {code}"),
                line(&got, 0, code),
                line(&want, 0, code),
                0.1,
            ) {
                bad.push(e);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_far_building_listed_first_keeps_the_pairs_joined_numbers() {
    // Round 3 TEST-205: a far house listed before the joined pair: each
    // roof of the pair names the other by the job's numbers.
    let pair = r2("h101/pair_only");
    let mut p = pair.clone();
    let mut far = pair.parts[0].clone();
    for e in &mut far.edges {
        e.start = Point2::new(e.start.x + 100.0, e.start.y);
    }
    p.parts.insert(0, far);
    let g = generate_project(&p);
    let joined: Vec<Vec<usize>> = g.iter().map(|g| g.joined_with.clone()).collect();
    assert_eq!(joined, [vec![], vec![2], vec![1]]);
}

fn r3(name: &str) -> Project {
    pose::fixture("audit_r3", name)
}

#[test]
fn a_single_building_gives_the_same_figures_wherever_it_lies() {
    // Round 3 HUNT-202: a job of one building was calculated where it is
    // drawn, and the core's booked area grew with the distance from the
    // origin (0.017 m² per metre for this L-house turned by an odd angle).
    // Now every job is calculated from its own lowest corner: the same
    // figures at every place, and every point of the result moved with it.
    let p = r3("l_37_moved_to_origin");
    let want = generate_project(&p);
    let f = pose::figures(&want);
    let mut bad = Vec::new();
    if let Err(e) = near("area", f[0].0, 192.223, 1e-3) {
        bad.push(e);
    }
    if want[0]
        .warnings
        .iter()
        .any(|w| w.kind == WarningKind::AreaMismatch)
    {
        bad.push("area_mismatch at the origin".into());
    }
    for (dx, dy) in [
        (10.0, 3.0),
        (37.5, 12.25),
        (100.0, 0.0),
        (300.0, 0.0),
        (1000.0, 1000.0),
        (-5000.0, 3000.0),
    ] {
        let got = generate_project(&pose::moved(&p, dx, dy));
        if let Err(e) = pose::same(&pose::figures(&got), &f, 1e-6, 1e-6) {
            bad.push(format!("moved by ({dx}, {dy}): {e}"));
        }
        if got[0]
            .warnings
            .iter()
            .any(|w| w.kind == WarningKind::AreaMismatch)
        {
            bad.push(format!("moved by ({dx}, {dy}): area_mismatch"));
        }
        let (a, b) = (
            result_points(&got[0], dx, dy),
            result_points(&want[0], 0.0, 0.0),
        );
        let off = a.len() != b.len()
            || a.iter()
                .zip(&b)
                .any(|(u, v)| (0..3).any(|k| (u[k] - v[k]).abs() > 1e-6));
        if off {
            bad.push(format!(
                "moved by ({dx}, {dy}): the points do not move with it"
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_far_building_does_not_change_a_single_building() {
    // Round 3 HUNT-202: adding a garage 400 m away changed the house's
    // figures, and removing it changed them back. The house alone and the
    // house beside the far garage give the same figures.
    let alone = generate_project(&r3("l_37_alone"));
    let with = r3("l_37_with_far_garage");
    let both = generate_project(&with);
    let mut removed = with.clone();
    removed.parts.truncate(1);
    let removed = generate_project(&removed);
    let mut bad = Vec::new();
    let house = pose::figures(&alone);
    if let Err(e) = pose::same(&pose::figures(&both[..1]), &house, 1e-6, 1e-6) {
        bad.push(format!("garage added: {e}"));
    }
    if let Err(e) = pose::same(&pose::figures(&removed), &house, 1e-6, 1e-6) {
        bad.push(format!("garage removed: {e}"));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Round 3 MATH-001: jobs whose building (index) has a ridge the join
/// booked as two shed-top lines, and that ridge's length in m.
const RIDGE_JOBS: [(&str, usize, f64); 6] = [
    ("ridge_as_pent_touching", 1, 8.23),
    ("ridge_as_pent_overlap_oh0", 1, 7.63),
    ("ridge_as_pent_9cm", 1, 8.23),
    ("ridge_as_pent_o5_721", 1, 6.50),
    ("ridge_as_pent_o5_870", 1, 4.12),
    ("ridge_as_pent_7cm_over_eave_slope", 2, 8.23),
];

/// The annex of `ridge_as_pent_touching` moved along the house's gable
/// wall by these metres (the verifier's scan).
const RIDGE_SCAN: [&str; 9] = [
    "-0.3", "-0.1", "-0.05", "-0.02", "0", "0.02", "0.05", "0.1", "0.3",
];

#[test]
fn a_ridge_just_above_a_neighbours_roof_is_a_ridge() {
    // Round 3 MATH-001 (rule 5a): where an annex's ridge passes 0 to 7 cm
    // above the house's roof, the join snaps a face corner and books the
    // ridge as two shed-top lines (P about twice its length, F 0). The
    // building's own ridge says it is a ridge: F its length, no P, and the
    // correction is said (`join_corrected`), in every pose.
    let mut bad = Vec::new();
    for (name, part, ridge) in RIDGE_JOBS {
        bad.extend(each_pose(name, &r3(name), |f| {
            near(
                &format!("building {part} F"),
                line(f, part, "F"),
                ridge,
                0.05,
            )?;
            near("P", job_line(f, "P"), 0.0, 1e-6)?;
            if !f[part].2.contains(&WarningKind::JoinCorrected) {
                return Err(format!("building {part} without join_corrected"));
            }
            Ok(())
        }));
    }
    // The scan: the ridge is 7.93 m (annex reaching into the house) or
    // 8.23 m long, never missing, never a shed top.
    for d in RIDGE_SCAN {
        let name = format!("ridge_scan_dy{d}");
        let f = pose::figures(&generate_project(&r3(&name)));
        let got = line(&f, 1, "F");
        if (got - 7.93).abs() > 0.05 && (got - 8.23).abs() > 0.05 {
            bad.push(format!("{name}: annex F {got:.3}, want 7.93 or 8.23"));
        }
        if let Err(e) = near(&format!("{name} P"), job_line(&f, "P"), 0.0, 1e-6) {
            bad.push(e);
        }
    }
    // At -0.05 the house's level gorge of 0.30 m, (10.30, 4.82, 5.44) to
    // (10.00, 4.82, 5.44), lies on the annex's ridge (9.70 to 17.93 at
    // y 4.84): the notice stays, now on the ridge (before, on the shed top
    // the ridge was booked as); no other kind.
    let f = pose::figures(&generate_project(&r3("ridge_scan_dy-0.05")));
    let kinds: Vec<Vec<WarningKind>> = f.iter().map(|b| b.2.clone()).collect();
    if kinds
        != [
            vec![WarningKind::DoubledLine],
            vec![WarningKind::DoubledLine, WarningKind::JoinCorrected],
        ]
    {
        bad.push(format!("ridge_scan_dy-0.05 kinds {kinds:?}"));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_ridge_booked_as_shed_tops_is_named_as_a_recoded_ridge() {
    // Round 4 ERR-402: rule 5a changes the two shed-top lines the join
    // booked into the ridge; it adds no roof edge. Its notice names the
    // ridge as recoded (`recoded`), not as a restored edge (`code`), and
    // has no area clause (`value` 0: nothing was measured).
    let mut bad = Vec::new();
    for (name, part, _) in RIDGE_JOBS {
        let geos = generate_project(&r3(name));
        let Some(w) = geos[part]
            .warnings
            .iter()
            .find(|w| w.kind == WarningKind::JoinCorrected)
        else {
            bad.push(format!("{name}: no join_corrected"));
            continue;
        };
        if w.recoded.as_deref() != Some("F") {
            bad.push(format!("{name}: recoded {:?}, want F", w.recoded));
        }
        if w.code
            .as_deref()
            .is_some_and(|c| c.split(", ").any(|c| c == "F"))
        {
            bad.push(format!("{name}: ridge named as an added edge {:?}", w.code));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_wall_leaning_over_a_neighbour_joins_it() {
    // Round 3 HUNT-201: a wall over 90° makes its roof reach out beyond
    // the eave outline; a neighbour 1 or 2 m away was a group of its own,
    // and the leaning roof was booked whole over the neighbour's roof
    // (`hidden_under_neighbour`). Grouped by their reach the two are
    // joined again: the round-2 figures of house A.
    let mut bad = Vec::new();
    for (name, area, ws) in [
        ("lean_g1.0_p120", 78.81, 4.85),
        ("lean_g1.0_p135", 79.36, 6.44),
        ("lean_g2.0_p135", 84.25, 3.33),
    ] {
        let f = pose::figures(&generate_project(&r3(name)));
        for e in [
            near(&format!("{name} A area"), f[0].0, area, 0.05),
            near(&format!("{name} A WS"), line(&f, 0, "WS"), ws, 0.05),
        ] {
            if let Err(e) = e {
                bad.push(e);
            }
        }
        if f[0].2.contains(&WarningKind::HiddenUnderNeighbour) {
            bad.push(format!("{name}: hidden_under_neighbour"));
        }
    }
    // A lean that does not reach the neighbour changes nothing.
    let f = pose::figures(&generate_project(&r3("lean_g0.3_p100")));
    if let Err(e) = near("lean_g0.3_p100 A area", f[0].0, 74.192, 0.001) {
        bad.push(e);
    }
    // Whether the neighbour's eave overhang reaches house A's box or not,
    // house A is the same.
    let a = pose::figures(&generate_project(&r3("lean_g1.0_p120_Boh0.0")));
    let b = pose::figures(&generate_project(&r3("lean_g1.0_p120_Boh0.66")));
    if let Err(e) = near("Boh0.0 against Boh0.66 A area", a[0].0, b[0].0, 0.05) {
        bad.push(e);
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_self_crossing_chimney_leaves_no_plan_without_roof() {
    // Review of baa62a2, CODE-001: the plan check joins every face and
    // cut-out in one union by winding, where a bow-tie chimney's second
    // lobe counts -1 and became a hole: 0.667 m² of plan without roof on
    // a house and annex that have none.
    let g = generate_project(&r3("chim_bowtie"));
    for (i, g) in g.iter().enumerate() {
        let kinds = pose::kinds(g);
        assert!(
            !kinds.contains(&WarningKind::UncoveredPlan)
                && !kinds.contains(&WarningKind::RoofOpenTop),
            "building {i}: {kinds:?}"
        );
    }
}

/// The house of `chim_bowtie` (10 x 8 m, 40°) alone, or joined with its
/// annex, with `object` as its only chimney or (`hole`) roof opening.
fn house_with(joined: bool, object: &[(f64, f64)], hole: bool) -> Project {
    let mut p = r3("chim_bowtie");
    if !joined {
        p.parts.truncate(1);
    }
    let c = tectora_core::model::Chimney {
        corners: object.iter().map(|&(x, y)| Point2::new(x, y)).collect(),
        height: 9.0,
    };
    p.chimneys.clear();
    p.roof_openings.clear();
    if hole {
        p.roof_openings.push(c);
    } else {
        p.chimneys.push(c);
    }
    p
}

/// Each building's area and line lengths by code, or its error.
fn object_figures(p: &Project) -> Vec<String> {
    generate_project(p)
        .iter()
        .map(|g| match &g.error {
            Some(e) => format!("{:?}", e.kind),
            None => {
                let mut lines: BTreeMap<&str, f64> = BTreeMap::new();
                for l in &g.lines {
                    *lines.entry(l.dacad_code()).or_default() += l.length();
                }
                let lines: Vec<String> = lines.iter().map(|(k, v)| format!("{k} {v:.4}")).collect();
                format!("{:.4} {}", pose::area(g), lines.join(" "))
            }
        })
        .collect()
}

#[test]
fn a_repeated_object_corner_is_one_corner_alone_and_joined() {
    // Round 4 HUNT-301: a chimney whose first corner was given twice was
    // left out of a lone building's roof without a word (119.00 m², no
    // flashing lines) and counted when the building was joined; MCP said
    // it was on the roof. Repeated corners (also across the seam, and a
    // corner again within 1 mm) are one corner on both paths.
    let square = [(3.0, 3.0), (5.0, 3.0), (5.0, 5.0), (3.0, 5.0)];
    let variants: [&[(f64, f64)]; 4] = [
        &[(3.0, 3.0), (3.0, 3.0), (5.0, 3.0), (5.0, 5.0), (3.0, 5.0)],
        &[(3.0, 3.0), (5.0, 3.0), (5.0, 5.0), (5.0, 5.0), (3.0, 5.0)],
        &[(3.0, 3.0), (5.0, 3.0), (5.0, 5.0), (3.0, 5.0), (3.0, 3.0)],
        &[
            (3.0, 3.0),
            (3.0005, 3.0),
            (5.0, 3.0),
            (5.0, 5.0),
            (3.0, 5.0),
        ],
    ];
    for joined in [false, true] {
        for hole in [false, true] {
            let want = object_figures(&house_with(joined, &square, hole));
            assert!(
                want[0] != object_figures(&house_with(joined, &[], hole))[0],
                "joined {joined}, hole {hole}: the square is cut: {want:?}"
            );
            for (k, v) in variants.iter().enumerate() {
                assert_eq!(
                    object_figures(&house_with(joined, v, hole)),
                    want,
                    "joined {joined}, hole {hole}, variant {k}"
                );
            }
        }
    }
}

#[test]
fn a_self_crossing_or_inward_cornered_object_is_refused_alone_and_joined() {
    // Round 4 HUNT-302: a bow-tie chimney took the whole roof of a lone
    // building (non_convex_opening) and was deducted without a word when
    // the building was joined. Both paths refuse it now, as they refuse
    // an object with an inward corner, on every building they calculate
    // together.
    let bowtie = [(3.0, 3.0), (7.0, 5.0), (7.0, 3.0), (3.0, 4.0)];
    let inward = [(3.0, 3.0), (6.0, 3.0), (6.0, 5.0), (4.5, 4.0), (3.0, 5.0)];
    for joined in [false, true] {
        for hole in [false, true] {
            for (name, o) in [("bow-tie", &bowtie[..]), ("inward", &inward[..])] {
                let got = object_figures(&house_with(joined, o, hole));
                assert!(
                    got.iter().all(|f| f == "NonConvexOpening"),
                    "joined {joined}, hole {hole}, {name}: {got:?}"
                );
            }
        }
    }
}

#[test]
fn clad_gables_lie_where_the_building_is_drawn() {
    // Round 4 TEST-406 (mutant M1): since round 3 every building is
    // calculated in a frame and moved back; nothing checked the clad gable
    // pieces. The house of `chim_bowtie` with two clad gables and a
    // chimney over its ridge, alone and joined with its annex, moved.
    let chimney = [(4.5, 3.5), (5.5, 3.5), (5.5, 4.5), (4.5, 4.5)];
    for joined in [false, true] {
        let mut p = house_with(joined, &chimney, false);
        for k in [1, 3] {
            let e = &mut p.parts[0].edges[k];
            e.pitch_deg = 90.0;
            e.clad = true;
        }
        let want = generate_project(&p);
        assert!(want[0].error.is_none(), "{:?}", want[0].error);
        let pieces: usize = want[0].clad_faces.iter().map(|c| c.pieces.len()).sum();
        assert!(pieces >= 2, "joined {joined}: clad pieces: {pieces}");
        let mut bad = Vec::new();
        for (dx, dy) in [(37.5, -12.25), (1234.56, -789.01)] {
            let got = generate_project(&pose::moved(&p, dx, dy));
            if let Err(e) = pose::same(&pose::figures(&got), &pose::figures(&want), 1e-6, 1e-6) {
                bad.push(format!("moved by ({dx}, {dy}): {e}"));
            }
            for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                let (a, b) = (result_points(g, dx, dy), result_points(w, 0.0, 0.0));
                let off = a.len() != b.len()
                    || a.iter()
                        .zip(&b)
                        .any(|(u, v)| (0..3).any(|k| (u[k] - v[k]).abs() > 1e-6));
                if off {
                    bad.push(format!(
                        "moved by ({dx}, {dy}): building {i}'s points do not move with it"
                    ));
                }
            }
        }
        assert!(bad.is_empty(), "joined {joined}: {}", bad.join("\n"));
    }
}
