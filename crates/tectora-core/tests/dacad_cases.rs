//! Parity with roofs calculated by DACAD itself.
//!
//! Each fixture in `tests/fixtures/dacad_cases` holds the walls with their
//! stacked roof definitions and the line and area totals the real DACAD
//! (`DACAD DE.exe` under Wine) computed for them. `tests/fixtures/dacad_norms`
//! holds the same cases measured to DIN, ÖNORM and SIA.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tectora_core::own::OwnError;

use serde_json::Value;
use tectora_core::geom::Point2;
use tectora_core::model::GABLE_PITCH_DEG;
use tectora_core::openings::generate_project;
use tectora_core::walls::{PlanWall, WallList};
use tectora_core::{Chimney, HalfHip, PitchBreak, Project, RoofWindow};

/// Half a unit of DACAD's 2-decimal output plus float32 noise.
const TOL: f64 = 0.006;
/// DACAD's area group for material 1 (tiles), as named in this DACAD build.
const TILES: &str = "Škridla - ";

fn fixtures() -> Vec<(String, Value)> {
    fixtures_in("dacad_cases")
}

fn fixtures_in(sub: &str) -> Vec<(String, Value)> {
    read_fixtures(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures")
            .join(sub),
    )
}

fn read_fixtures(dir: &std::path::Path) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = std::fs::read_dir(dir)
        .expect("fixture dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            (name, v)
        })
        // A capture folder may hold other files, such as a run's status.
        .filter(|(_, v)| v["input"]["walls"].is_array())
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn pt(v: &Value) -> Point2 {
    Point2::new(v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

/// One wall with its stacked DACAD definitions, as the V1 importer reads
/// it: a gable followed by a sloped definition is a Krüppelwalm, further
/// definitions are pitch breaks.
fn wall(id: usize, w: &Value) -> PlanWall {
    let defs = w["definitions"].as_array().unwrap();
    let d0 = &defs[0];
    let pitch_deg = d0["pitch_deg"].as_f64().unwrap();
    let stacked = |d: &Value| PitchBreak {
        height: d["eave_height_m"].as_f64().unwrap(),
        pitch_deg: d["pitch_deg"].as_f64().unwrap(),
    };
    let mut rest = defs[1..].iter();
    let half_hip = if (pitch_deg - 90.0).abs() <= 90.0 - GABLE_PITCH_DEG {
        rest.next().map(|d| {
            let b = stacked(d);
            HalfHip {
                height: b.height,
                pitch_deg: b.pitch_deg,
            }
        })
    } else {
        None
    };
    let (start, end) = (pt(&w["start"]), pt(&w["end"]));
    let length = start.distance(end);
    // The direction as DACAD stored it (e.g. 270 rather than -90), which
    // it writes into the RD2.
    let stored = w["direction_deg"].as_f64();
    let angle_rad = if length > 1e-6 {
        let a = (end.y - start.y).atan2(end.x - start.x);
        stored
            .map(f64::to_radians)
            .filter(|s| {
                ((s - a).rem_euclid(std::f64::consts::TAU) + 1e-4) % std::f64::consts::TAU < 2e-4
            })
            .unwrap_or(a)
    } else {
        stored.unwrap_or(0.0).to_radians()
    };
    PlanWall {
        id: id as u16 + 1,
        group: d0["roof_no"].as_u64().unwrap_or(1) as u16,
        start,
        length,
        stored_length: length as f32 as f64,
        angle_rad,
        eave_height: d0["eave_height_m"].as_f64().unwrap(),
        overhang: d0["overhang_m"].as_f64().unwrap(),
        pitch_deg,
        priority: u8::from(d0["priority"].as_f64().unwrap_or(0.0) > 0.5),
        half_hip,
        breaks: rest.map(stacked).collect(),
        clad: pitch_deg >= GABLE_PITCH_DEG && d0["material"].as_u64().unwrap_or(0) != 0,
        material: tectora_core::model::DEFAULT_MATERIAL,
    }
}

/// The case as the V1 importer would turn it into a project: closed wall
/// loops become roof parts, open chains dormers.
fn project(name: &str, case: &Value) -> Project {
    let input = &case["input"];
    let mut file = WallList::default();
    for (i, w) in input["walls"].as_array().unwrap().iter().enumerate() {
        file.walls.push(wall(i, w));
    }
    for w in input["windows"].as_array().into_iter().flatten() {
        file.windows.push(RoofWindow {
            x: w["x"].as_f64().unwrap(),
            y: w["y"].as_f64().unwrap(),
            width: w["width"].as_f64().unwrap(),
            height: w["height"].as_f64().unwrap(),
        });
    }
    for c in input["chimneys"].as_array().into_iter().flatten() {
        file.chimneys.push(Chimney {
            corners: c["corners"].as_array().unwrap().iter().map(pt).collect(),
            height: c["height_m"].as_f64().unwrap_or(0.0),
        });
    }
    // In V1 files the roof record names a dormer's host wall; the V2
    // export's record means something else.
    if case["input_format"]
        .as_str()
        .is_some_and(|f| f.contains("V1"))
    {
        for (r, roof) in input["roofs"].as_object().into_iter().flatten() {
            let host = roof["kind"].as_u64().unwrap_or(0) as u16;
            file.roofs.push((r.parse().unwrap_or(0), host));
        }
    }
    file.to_project(name)
}

/// DACAD's line group names in this (Slovak) build and their codes.
const LINE_GROUPS: [(&str, &str); 13] = [
    ("1 Hreben -", "F"),
    ("2 Nárožie -", "G"),
    ("3 Úžlabie -", "K"),
    ("4 Krajné lavé -", "OL"),
    ("5 Krajné pravé -", "OR"),
    ("6 Odkvap -", "T"),
    ("7 Pult -", "P"),
    ("91 Predné napojenie -", "WV"),
    ("92 Bocné napojenie -", "WS"),
    ("93 Zadné napojenie -", "WH"),
    ("94 Krajné šikmo -", "OS"),
    ("Zlom -", "c"),
    ("Schlucht -", "S"),
];

#[test]
fn norm_groups_match_dacad() {
    use tectora_core::quantities::{Norm, norm_totals};
    let mut failures = Vec::new();
    let mut count = 0;
    for (dir, norm) in [
        ("DIN", Norm::Din),
        ("ONORM", Norm::Onorm),
        ("SIA", Norm::Sia),
    ] {
        for (name, case) in fixtures_in(&format!("dacad_norms/{dir}")) {
            count += 1;
            let ours = norm_totals(&project(&name, &case), norm);
            let r = &case["dacad_results"];
            // DACAD stores a "-Norm" group only when it differs from the base.
            let group = |base: &Value, key: &str| {
                base.get(format!("{key}-Norm"))
                    .or_else(|| base.get(key))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
            };
            let area = group(&r["area_groups"], TILES);
            if (ours.roof_area - area).abs() > TOL {
                failures.push(format!(
                    "{dir} {name}: area ours {:.4} DACAD {area:.4}",
                    ours.roof_area
                ));
            }
            for (key, code) in LINE_GROUPS {
                let want = group(&r["line_groups"], key);
                let got = ours.lines_by_type.get(code).copied().unwrap_or(0.0);
                if (got - want).abs() > 0.011 {
                    failures.push(format!(
                        "{dir} {name}: {code} ours {got:.4} DACAD {want:.4}"
                    ));
                }
            }
        }
    }
    assert!(count >= 33, "norm fixtures missing");
    assert!(
        failures.is_empty(),
        "differences from DACAD:\n{}",
        failures.join("\n")
    );
}

#[test]
fn engine_matches_dacad() {
    let cases = fixtures();
    assert!(cases.len() >= 51, "fixtures missing");
    let failures = compare(cases);
    assert!(
        failures.is_empty(),
        "differences from DACAD:\n{}",
        failures.join("\n")
    );
}

/// Audit 2026-11-24 HUNT-2002: the hand-drawn face checks (Tectora's own,
/// not DACAD's) never speak on a job without hand-drawn faces: no DACAD case,
/// joined-roofs case or built-in example gets one of their warnings, so the
/// parity of every fixture stays as it is.
#[test]
fn no_case_without_hand_drawn_faces_gets_a_hand_drawn_face_warning() {
    use tectora_core::check::WarningKind as W;
    let mine = |k: W| {
        matches!(
            k,
            W::ManualFaceCrosses | W::ManualFacesOverlap | W::ManualFaceOverRoof
        )
    };
    let mut projects: Vec<(String, Project)> = fixtures()
        .into_iter()
        .chain(fixtures_in("multiroof"))
        .map(|(name, case)| {
            let p = project(&name, &case);
            (name, p)
        })
        .collect();
    assert!(projects.len() >= 68, "fixtures missing");
    projects.extend(
        tectora_core::examples::EXAMPLES
            .iter()
            .map(|e| (e.id.to_string(), e.project())),
    );
    for (name, p) in projects {
        assert!(p.manual_faces.is_empty(), "{name}");
        let geos = generate_project(&p);
        let bad: Vec<_> = geos
            .iter()
            .flat_map(|g| g.warnings.iter())
            .chain(tectora_core::check::job_warnings(&p, &geos).iter())
            .filter(|w| mine(w.kind))
            .map(|w| w.kind)
            .collect();
        assert!(bad.is_empty(), "{name}: {bad:?}");
    }
}

/// The port named as the engine (`calc::Engine::Port`, ADR-0014
/// proposed) is the calculation every fixture case is checked by: the
/// same roofs, errors and warnings as `generate_project`, none of them
/// naming its core in the JSON.
#[test]
fn the_port_engine_is_todays_calculation_on_every_fixture() {
    use tectora_core::calc::{Engine, generate_project_with};
    let cases: Vec<(String, Value)> = fixtures()
        .into_iter()
        .chain(fixtures_in("multiroof"))
        .collect();
    assert!(cases.len() >= 68, "fixtures missing");
    for (name, case) in cases {
        let p = project(&name, &case);
        let port = generate_project_with(&p, Engine::Port);
        assert_eq!(port, generate_project(&p), "{name}");
        for g in &port {
            let json = serde_json::to_value(g).unwrap();
            assert!(json.get("calculated_by").is_none(), "{name}");
        }
    }
}

/// Random projects of two or three roofs of our own (the mr3 stress set),
/// calculated by DACAD: joined by the Modellverschnitt.
#[test]
fn joined_roofs_match_dacad() {
    let cases = fixtures_in("multiroof");
    assert!(cases.len() >= 17, "fixtures missing");
    let failures = compare(cases);
    assert!(
        failures.is_empty(),
        "differences from DACAD:\n{}",
        failures.join("\n")
    );
}

/// The INT Tectora hands to the Modellverschnitt for three of them is the
/// one DACAD's core wrote, to the last printed digit but for signs of zero
/// and float noise.
#[test]
fn int_matches_dacad() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/multiroof");
    let mut n = 0;
    for (name, case) in fixtures_in("multiroof") {
        let Ok(want) = std::fs::read_to_string(dir.join(format!("{name}.INT"))) else {
            continue;
        };
        let mut p = project(&name, &case);
        for part in &mut p.parts {
            part.normalize_ccw();
        }
        let files = tectora_core::sweep::producer::files_with(
            &p,
            &tectora_core::sweep::producer::SweepProducer,
        )
        .expect("files");
        if let Err(d) = tectora_core::modell::compare_sol(&files.int, &want, 2e-5) {
            panic!(
                "{name}: INT differs at token {}: ours {:?} DACAD {:?}",
                d.token, d.a, d.b
            );
        }
        n += 1;
    }
    assert_eq!(n, 3);
}

/// DACAD's own sample roofs, recalculated with the current DACAD. They are
/// derived from third-party files and stay outside the repository; point
/// `DACAD_SAMPLES` at their directory to run this.
#[test]
#[ignore = "needs DACAD_SAMPLES (private DACAD material outside the repository)"]
fn samples_match_dacad() {
    let dir = std::env::var("DACAD_SAMPLES").expect("DACAD_SAMPLES");
    let cases = read_fixtures(std::path::Path::new(&dir));
    let only = std::env::var("DACAD_ONLY").ok();
    let mut bad = Vec::new();
    let mut total = 0;
    for (name, case) in cases {
        if only
            .as_deref()
            .is_some_and(|o| !o.split(',').any(|x| x == name))
        {
            continue;
        }
        total += 1;
        let n = name.clone();
        let Ok(f) = std::panic::catch_unwind(move || compare_tol(vec![(n, case)], sample_tol))
        else {
            println!("{name}: not supported");
            bad.push(name);
            continue;
        };
        if f.is_empty() {
            println!("{name}: ok");
        } else {
            println!("{}", f.join("\n"));
            bad.push(name);
        }
    }
    println!("{} of {total} match", total - bad.len());
    assert!(bad.is_empty(), "{bad:?}");
}

fn compare(cases: Vec<(String, Value)>) -> Vec<String> {
    compare_tol(cases, |_| TOL)
}

/// DACAD snaps the vertices of joined buildings to whole centimetres, which
/// the engine does not yet; allow for it on the samples.
fn sample_tol(v: f64) -> f64 {
    std::env::var("DACAD_TOL")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(0.03f64)
        .max(v.abs() * 0.002)
}

fn compare_tol(cases: Vec<(String, Value)>, tol: fn(f64) -> f64) -> Vec<String> {
    let mut failures = Vec::new();
    for (name, case) in cases {
        let project = project(&name, &case);
        let geos = generate_project(&project);
        // DACAD_FILES=<dir> writes the RD2 the engine hands to DACAD's
        // core, for comparing with DACAD's.
        if let Ok(dir) = std::env::var("DACAD_FILES") {
            let mut p = project.clone();
            for part in &mut p.parts {
                part.normalize_ccw();
            }
            match tectora_core::engine::rd2_text(&p) {
                Ok((rd2, _)) => std::fs::write(format!("{dir}/{name}.RD2"), rd2).unwrap(),
                Err(e) => println!("{name}: no RD2: {e}"),
            }
            if let Err(e) = tectora_core::engine::generate(&p) {
                println!("{name}: {e}");
            }
        }
        if std::env::var("DACAD_PARTS").is_ok() {
            for p in &project.parts {
                println!("part {}", p.name);
                for e in &p.edges {
                    println!(
                        "  ({:.3},{:.3}) {:.2} eave {:.4} ov {:.2} dir {:?}",
                        e.start.x,
                        e.start.y,
                        e.pitch_deg,
                        e.eave_height,
                        e.overhang,
                        e.direction_rad
                    );
                }
            }
        }
        if std::env::var("DACAD_DUMP").is_ok() {
            for (gi, g) in geos.iter().enumerate() {
                for l in &g.lines {
                    let f = |p: [f64; 3]| format!("({:.3},{:.3},{:.3})", p[0], p[1], p[2]);
                    println!(
                        "{gi} {:3} {:7.3} {} {}",
                        l.dacad_code(),
                        l.length(),
                        f(l.a),
                        f(l.b)
                    );
                }
                for f in &g.faces {
                    println!("{gi} face edge {} area {:.4}", f.edge, f.area);
                }
            }
        }
        let mut ours: BTreeMap<String, f64> = BTreeMap::new();
        for l in geos.iter().flat_map(|g| &g.lines) {
            *ours.entry(l.dacad_code().to_string()).or_default() += l.length();
        }
        for (code, len) in geos.iter().flat_map(|g| &g.minus_lines) {
            *ours.entry(code.clone()).or_default() -= len;
        }
        ours.retain(|_, v| *v > TOL);
        let results = &case["dacad_results"];
        let theirs: BTreeMap<String, f64> = results["lines_by_type"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
            .filter(|(_, v)| *v > TOL)
            .collect();
        let codes: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
        for code in codes {
            let a = ours.get(code).copied().unwrap_or(0.0);
            let b = theirs.get(code).copied().unwrap_or(0.0);
            if (a - b).abs() > tol(b) {
                failures.push(format!("{name}: {code} ours {a:.4} DACAD {b:.4}"));
            }
        }
        let area: f64 = geos
            .iter()
            .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
            .sum();
        // No tiles group when DACAD gave no roof (non-convex chimney).
        let dacad_area = results["area_groups"][TILES].as_f64().unwrap_or(0.0);
        if (area - dacad_area).abs() > tol(dacad_area) {
            failures.push(format!("{name}: area ours {area:.4} DACAD {dacad_area:.4}"));
        }
    }
    failures
}

/// The step-by-step calculation the app shows adds up to the results for
/// every DACAD case, and every face's `plan area / cos(pitch) - deducted`
/// gives its area (joined roofs: within 1 %, flagged per face).
#[test]
fn breakdown_adds_up_for_every_case() {
    let mut failures = Vec::new();
    for sub in ["dacad_cases", "multiroof"] {
        for (name, case) in fixtures_in(sub) {
            let p = project(&name, &case);
            let b = tectora_core::breakdown::breakdown(&p);
            let t = tectora_core::quantities::roof_totals(&p);
            if (b.roof_area - t.roof_area).abs() > 1e-9 {
                failures.push(format!("{name}: area {} vs {}", b.roof_area, t.roof_area));
            }
            let codes = tectora_core::quantities::dacad_line_totals(&p);
            let mine: BTreeMap<String, f64> =
                b.lines.iter().map(|g| (g.code.clone(), g.total)).collect();
            if mine != codes {
                failures.push(format!("{name}: lines {mine:?} vs {codes:?}"));
            }
            // The results by line type (the Results panel) take the same
            // pieces off as the totals by code (a ridge through a chimney).
            let code = |c: &str| codes.get(c).copied().unwrap_or(0.0);
            for (what, by_type, by_code) in [
                ("eave", t.eave_length, code("T")),
                ("ridge", t.ridge_length, code("F")),
                ("hip", t.hip_length, code("G")),
                ("valley", t.valley_length, code("K")),
                (
                    "verge",
                    t.verge_length,
                    code("O") + code("OL") + code("OR") + code("OS"),
                ),
            ] {
                if (by_type - by_code).abs() > 0.016 {
                    failures.push(format!("{name}: {what} {by_type} vs codes {by_code}"));
                }
            }
            for part in &b.parts {
                // The faces' deductions are the openings plus the other
                // cut-outs of joined roofs, so the app can explain them.
                let ded: f64 = part.faces.iter().map(|f| f.deducted).sum();
                let listed: f64 =
                    part.openings.iter().map(|o| o.area).sum::<f64>() + part.other_cuts;
                if (ded - listed).abs() > 1e-6 {
                    failures.push(format!(
                        "{name}/{}: deducted {ded} vs listed {listed}",
                        part.name
                    ));
                }
                // The clad gables listed one by one make up the clad area.
                let clad: f64 = part.clad.iter().map(|c| c.1).sum();
                let listed: f64 = part.clad_faces.iter().map(|c| c.area).sum();
                if (clad - listed).abs() > 1e-9 {
                    failures.push(format!(
                        "{name}/{}: clad {clad} vs listed {listed}",
                        part.name
                    ));
                }
                for c in &part.clad_faces {
                    if let Some(fa) = c.formula_area {
                        failures.push(format!(
                            "{name}/{}: clad wall {:?} corners {fa} vs core {}",
                            part.name, c.wall, c.area
                        ));
                    }
                }
                for f in &part.faces {
                    // Where roofs are joined, the core's area (DACAD's) and the
                    // face polygon differ slightly (M3_0001, M3_0011, M3_0013:
                    // up to 0.4 %); the app shows both numbers. Single roofs
                    // match the formula.
                    if let Some(e) = f.engine_gross {
                        let rel = (f.gross - e).abs() / e.max(1e-9);
                        if sub != "multiroof" || rel > 0.01 {
                            failures.push(format!(
                                "{name}/{}: face {} pitch {} formula {:.4} engine {e:.4}",
                                part.name, f.no, f.pitch_deg, f.gross
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Audit of the detailed steps the app shows: from the numbers as shown
/// (rounded to `breakdown::DECIMALS`), every step redone by hand gives the
/// next number shown to within one unit of its last decimal (plus half a
/// unit per term of a sum), and the chain ends within 0.005 of the result.
/// Runs over every example and every DACAD case.
#[test]
fn displayed_steps_recompute() {
    use tectora_core::breakdown::{Breakdown, DECIMALS as D};
    fn r(v: f64, d: u32) -> f64 {
        let k = 10f64.powi(d as i32);
        (v * k).round() / k
    }
    fn unit(d: u32) -> f64 {
        10f64.powi(-(d as i32))
    }
    fn audit(name: &str, b: &Breakdown, out: &mut Vec<String>) {
        let mut check = |what: String, got: f64, shown: f64, tol: f64| {
            // Float noise of the f64 values themselves aside.
            if (got - shown).abs() > tol + 1e-12 * shown.abs().max(1.0) {
                out.push(format!("{name}: {what}: recomputed {got} shown {shown}"));
            }
        };
        for (pi, part) in b.parts.iter().enumerate() {
            for f in &part.faces {
                let id = |s: &str| format!("part {pi} face {} {s}", f.no);
                let n = f.polygon.len();
                let c: Vec<[f64; 2]> = f
                    .polygon
                    .iter()
                    .map(|p| [r(p[0], D.coord), r(p[1], D.coord)])
                    .collect();
                let mut sum = 0.0;
                for i in 0..n {
                    let (a, bb) = (c[i], c[(i + 1) % n]);
                    let shown = [
                        r(f.products[i][0], D.product),
                        r(f.products[i][1], D.product),
                    ];
                    check(
                        id(&format!("x{i}*y{}", i + 1)),
                        r(a[0] * bb[1], D.product),
                        shown[0],
                        unit(D.product),
                    );
                    check(
                        id(&format!("x{}*y{i}", i + 1)),
                        r(bb[0] * a[1], D.product),
                        shown[1],
                        unit(D.product),
                    );
                    sum += shown[0] - shown[1];
                }
                let shown_sum = r(f.cross_sum, D.plan);
                // Half a unit per rounded product (2 per corner).
                check(
                    id("cross sum"),
                    r(sum, D.plan),
                    shown_sum,
                    unit(D.plan) * (1.0 + n as f64),
                );
                let shown_plan = r(f.plan_area, D.plan);
                check(
                    id("plan"),
                    r(shown_sum.abs() / 2.0, D.plan),
                    shown_plan,
                    unit(D.plan),
                );
                let shown_pitch = r(f.pitch_deg, D.pitch);
                let shown_cos = r(f.cos_pitch, f.cos_digits);
                check(
                    id("cos"),
                    r(shown_pitch.to_radians().cos(), f.cos_digits),
                    shown_cos,
                    unit(f.cos_digits),
                );
                if shown_cos.abs() < 1e-6 {
                    continue;
                }
                let shown_k = r(f.factor, D.factor);
                check(
                    id("1/cos"),
                    r(1.0 / shown_cos.abs(), D.factor),
                    shown_k,
                    unit(D.factor),
                );
                // Steps 4 and 5 are shown with the face's own decimals.
                let d = f.digits;
                let shown_gross = r(f.gross, d);
                check(
                    id("gross"),
                    r(shown_plan * shown_k, d),
                    shown_gross,
                    unit(d) + 2e-6,
                );
                let base = f.engine_gross.map_or(shown_gross, |e| r(e, d));
                let shown_area = r(f.area, d);
                let step = base - r(f.deducted, d);
                check(id("area"), r(step, d), shown_area, unit(d));
                // Rounding the numbers shown to hundredths gives the result
                // (no double rounding).
                check(id("hundredths"), r(shown_area, 2), r(f.area, 2), 0.0);
                check(id("step hundredths"), r(step, 2), r(f.area, 2), 0.0);
                if f.deducted.abs() < 1e-12 {
                    check(id("base hundredths"), r(base, 2), r(f.area, 2), 0.0);
                }
                // The chain from the first numbers shown lands on the result.
                let chain = (sum.abs() / 2.0) / shown_pitch.to_radians().cos().abs();
                if f.engine_gross.is_none() {
                    check(id("chain"), chain - f.deducted, f.area, 0.005);
                }
            }
        }
        for (pi, part) in b.parts.iter().enumerate() {
            for (ci, c) in part.clad_faces.iter().enumerate() {
                for (k, piece) in c.pieces.iter().enumerate() {
                    let id = |s: &str| format!("part {pi} clad {ci} piece {k} {s}");
                    let n = piece.uz.len();
                    let uz: Vec<[f64; 2]> = piece
                        .uz
                        .iter()
                        .map(|q| [r(q[0], D.coord), r(q[1], D.coord)])
                        .collect();
                    let mut sum = 0.0;
                    for i in 0..n {
                        let (a, bb) = (uz[i], uz[(i + 1) % n]);
                        let shown = [
                            r(piece.products[i][0], D.product),
                            r(piece.products[i][1], D.product),
                        ];
                        check(
                            id("u*z"),
                            r(a[0] * bb[1], D.product),
                            shown[0],
                            unit(D.product),
                        );
                        check(
                            id("u*z'"),
                            r(bb[0] * a[1], D.product),
                            shown[1],
                            unit(D.product),
                        );
                        sum += shown[0] - shown[1];
                    }
                    let shown_sum = r(piece.cross_sum, D.plan);
                    check(
                        id("sum"),
                        r(sum, D.plan),
                        shown_sum,
                        unit(D.plan) * (1.0 + n as f64),
                    );
                    check(
                        id("area"),
                        r(shown_sum.abs() / 2.0, D.area),
                        r(piece.area, D.area),
                        unit(D.area),
                    );
                    // u is the horizontal distance along the wall: the plan
                    // distance between corners equals the difference of u.
                    for i in 0..n {
                        let (p, q) = (piece.polygon[i], piece.polygon[(i + 1) % n]);
                        let plan = (q[0] - p[0]).hypot(q[1] - p[1]);
                        check(
                            id("u along wall"),
                            (piece.uz[(i + 1) % n][0] - piece.uz[i][0]).abs(),
                            plan,
                            1e-6,
                        );
                    }
                }
            }
        }
        // Every sum in the panel adds up as shown with its decimals.
        let mut sum_check = |what: String, terms: Vec<f64>, total: f64, d: u32| {
            // 0: shown with "≈" at `sum_max` decimals, off by float noise only.
            let (d, tol) = if d == 0 {
                (D.sum_max, unit(D.sum_max) * terms.len() as f64)
            } else {
                (d, 0.0)
            };
            let shown: f64 = terms.iter().map(|&t| r(t, d)).sum();
            check(format!("sum {what}"), r(shown, d), r(total, d), tol);
            check(
                format!("sum {what} hundredths"),
                r(r(total, d), 2),
                r(total, 2),
                0.0,
            );
        };
        for (pi, part) in b.parts.iter().enumerate() {
            let terms = part
                .faces
                .iter()
                .map(|f| f.area)
                .chain(part.clad_faces.iter().map(|c| c.area))
                .collect();
            sum_check(format!("part {pi}"), terms, part.roof_area, part.digits);
        }
        for m in &b.materials {
            sum_check(
                format!("material {}", m.material),
                m.items.iter().map(|i| i.area).collect(),
                m.area,
                m.digits,
            );
        }
        for g in &b.lines {
            let terms = g
                .items
                .iter()
                .map(|l| l.length)
                .chain(std::iter::once(-g.deducted))
                .collect();
            sum_check(format!("line {}", g.code), terms, g.sum, g.digits);
            sum_check(format!("line {} total", g.code), vec![g.sum], g.total, 2);
        }
        sum_check(
            "roof".into(),
            b.parts
                .iter()
                .map(|p| p.roof_area)
                .chain(b.manual_faces.iter().map(|f| f.area))
                .collect(),
            b.roof_area,
            b.digits,
        );
        for g in &b.lines {
            for (li, l) in g.items.iter().enumerate() {
                if l.typed {
                    continue;
                }
                let id = |s: &str| format!("line {} #{li} {s}", g.code);
                let mut sum = 0.0;
                for k in 0..3 {
                    let d = r(r(l.b[k], D.coord) - r(l.a[k], D.coord), D.coord);
                    let shown_d = r(l.delta[k], D.coord);
                    check(id(&format!("delta{k}")), d, shown_d, unit(D.coord));
                    let sq = l.sq_digits;
                    let shown_sq = r(l.squares[k], sq);
                    check(
                        id(&format!("sq{k}")),
                        r(shown_d * shown_d, sq),
                        shown_sq,
                        unit(sq),
                    );
                    sum += shown_sq;
                }
                let shown_sum = r(l.sum_sq, l.sq_digits);
                check(
                    id("sum"),
                    r(sum, l.sq_digits),
                    shown_sum,
                    unit(l.sq_digits) * 2.5,
                );
                let dl = l.digits;
                let shown_len = r(l.length, dl);
                check(id("sqrt"), r(shown_sum.sqrt(), dl), shown_len, unit(dl));
                check(id("hundredths"), r(shown_len, 2), r(l.length, 2), 0.0);
                check(id("chain"), sum.sqrt(), l.length, 0.005);
            }
        }
        for f in &b.manual_faces {
            let n = f.points.len();
            let mut sum = 0.0;
            for i in 0..n {
                let (a, bb) = (f.points[i], f.points[(i + 1) % n]);
                let p = |v: f64| r(v, D.coord);
                sum += r(p(a[0]) * p(bb[1]), D.product) - r(p(bb[0]) * p(a[1]), D.product);
            }
            let id = |s: &str| format!("manual face {} {s}", f.no);
            let shown_plan = r(f.plan_area, D.plan);
            check(
                id("plan"),
                r(sum.abs() / 2.0, D.plan),
                shown_plan,
                unit(D.plan) * (1.0 + n as f64),
            );
            if f.pitch_out_of_range {
                check(id("out of range"), f.area, 0.0, 0.0);
                continue;
            }
            let shown_cos = r(f.cos_pitch, f.cos_digits);
            check(
                id("cos"),
                r(r(f.pitch_deg, D.pitch).to_radians().cos(), f.cos_digits),
                shown_cos,
                unit(f.cos_digits),
            );
            let shown_k = r(f.factor, D.factor);
            check(
                id("1/cos"),
                r(1.0 / shown_cos, D.factor),
                shown_k,
                unit(D.factor),
            );
            let d = f.digits;
            check(
                id("area"),
                r(shown_plan * shown_k, d),
                r(f.area, d),
                unit(d),
            );
            check(id("hundredths"), r(r(f.area, d), 2), r(f.area, 2), 0.0);
        }
    }

    let mut failures = Vec::new();
    for ex in tectora_core::examples::EXAMPLES {
        let p = ex.project();
        audit(
            ex.id,
            &tectora_core::breakdown::breakdown(&p),
            &mut failures,
        );
    }
    // Standard roofs of random size and pitch, placed up to 2 km from the
    // origin (large coordinates make the products and squares long), with
    // a chimney and hand-added faces and lines.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut rnd = move |lo: f64, hi: f64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        lo + (hi - lo) * (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    use tectora_core::examples::{StandardRoof, standard_roof};
    let kinds = [
        StandardRoof::Gable,
        StandardRoof::Hip,
        StandardRoof::Shed,
        StandardRoof::HalfHip,
        StandardRoof::Pyramid,
    ];
    for i in 0..400 {
        let kind = kinds[i % kinds.len()];
        let (l, w) = (rnd(6.0, 40.0), rnd(6.0, 20.0));
        let mut part = standard_roof(kind, l, w, rnd(5.0, 75.0), rnd(2.0, 8.0), rnd(0.0, 1.0));
        let (ox, oy) = if i % 2 == 0 {
            (rnd(-2000.0, 2000.0), rnd(-2000.0, 2000.0))
        } else {
            (rnd(0.0, 300.0), rnd(0.0, 300.0))
        };
        for e in &mut part.edges {
            e.start = Point2::new(e.start.x + ox, e.start.y + oy);
        }
        let mut p = tectora_core::examples::find("gable").unwrap().project();
        p.parts = vec![part];
        if i % 4 == 1 {
            // A chimney somewhere on the roof, on the ridge every 8th roof.
            let cx = ox + l * rnd(0.25, 0.7);
            let cy = if i % 8 == 1 {
                oy + w / 2.0 - 0.4
            } else {
                oy + w * rnd(0.1, 0.7)
            };
            p.chimneys.push(Chimney {
                corners: vec![
                    Point2::new(cx, cy),
                    Point2::new(cx + 0.8, cy),
                    Point2::new(cx + 0.8, cy + 0.8),
                    Point2::new(cx, cy + 0.8),
                ],
                height: 12.0,
            });
        }
        if i % 3 == 0 {
            let (cx, cy) = (ox + l * rnd(0.2, 0.8), oy + w * rnd(0.2, 0.8));
            p.manual_faces.push(tectora_core::model::ManualFace {
                points: vec![
                    Point2::new(cx, cy),
                    Point2::new(cx + 2.0, cy),
                    Point2::new(cx + 2.0, cy + 1.5),
                ],
                pitch_deg: [rnd(0.0, 80.0), 89.9999, 95.0, 90.0][i / 3 % 4],
                label: String::new(),
            });
        }
        audit(
            &format!("random {i} {kind:?} at ({ox:.1}, {oy:.1})"),
            &tectora_core::breakdown::breakdown(&p),
            &mut failures,
        );
    }
    for sub in ["dacad_cases", "multiroof"] {
        for (name, case) in fixtures_in(sub) {
            let p = project(&name, &case);
            audit(
                &name,
                &tectora_core::breakdown::breakdown(&p),
                &mut failures,
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ------------------------------------------------------------- own core

/// Why a case's figures differ between the own core and DACAD
/// (`docs/spec/model.md`, MODEL-016).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Differs {
    /// DACAD's figure is wrong; the own core's stands.
    DacadDefect,
    /// Both describe the same roof; the model decided otherwise than DACAD.
    Decision,
    /// Not classified yet: the class of roof stays with the port. No case
    /// is open today; the kind stays for the next one.
    #[allow(dead_code)]
    Open,
}

/// The cases the own core calculates otherwise than DACAD, with the codes
/// that differ. The list is closed: a case that differs without standing
/// here fails, and so does a case that stands here and no longer differs
/// in exactly these figures.
const OWN_DIFFERS: [(&str, Differs, &[&str], &str); 15] = [
    (
        "C71_dormer_front_100",
        Differs::Decision,
        &["WV"],
        "the roof ends under a dormer's front whether the front stands upright or leans outward (MODEL-023): a wall abutment 2 m long. DACAD books it under an upright front and none under one that leans",
    ),
    (
        "C18_notch50",
        Differs::Decision,
        &["K", "WS"],
        "the line of a plane along an upright cheek is a wall abutment (MODEL-010); DACAD books it as a valley",
    ),
    (
        "C19_notch50_back1",
        Differs::Decision,
        &["K", "WS"],
        "as C18",
    ),
    (
        "C20_notch50_sides1",
        Differs::Decision,
        &["K", "WS"],
        "as C18",
    ),
    ("C21_bump20", Differs::Decision, &["K", "WS"], "as C18"),
    (
        "C22_bump20_front1",
        Differs::Decision,
        &["K", "WS"],
        "as C18",
    ),
    (
        "C23_bump20_sides1",
        Differs::Decision,
        &["K", "WS"],
        "as C18",
    ),
    (
        "C42_dormer_over_ridge",
        Differs::DacadDefect,
        &["F", "K", "OS"],
        "DACAD keeps the 2 m of the house's ridge that lie inside the dormer, between its cheeks; no roof is left beside them (MODEL-020). And past the ridge DACAD books the dormer's end on its host plane carried on as valley (K) where it lies above the roof behind the ridge; the own core books that stretch as an oblique verge (OS) with an upright face under it, by decision (MODEL-020, GAP-MATH-001)",
    ),
    (
        "C63_box_same_plane_to_ridge",
        Differs::DacadDefect,
        &["T"],
        "DACAD drops the 2 m of eave along which the two roofs lie in one plane once the second building reaches the ridge; with a shorter one (C60, C66) it keeps it. The roof ends there, so the eave is there",
    ),
    (
        "C64_box_same_plane_across_ridge",
        Differs::DacadDefect,
        &["T"],
        "as C63",
    ),
    (
        "C65_box_same_plane_ov1_across_ridge",
        Differs::DacadDefect,
        &["T"],
        "as C63",
    ),
    (
        "C73_wing_stub_marker_offplane",
        Differs::Decision,
        &["K", "WS"],
        "as C18: the roof beside the plane from a point ends on the cheek that plane stands 0.37 m above it (MODEL-021)",
    ),
    (
        "C78_dormer_half_hip_front_on_face",
        Differs::DacadDefect,
        &["T", "c"],
        "the lower edge of the half-hip on the dormer's front is an eave, as DACAD itself books it in C76 and C77; here it books the same edge as a break",
    ),
    (
        "C79_gable_wall_hits_straight_wall",
        Differs::DacadDefect,
        &["OR"],
        "DACAD ends the verge above the lower plane at the gable's own height, 0.50 m short of the ridge it runs to",
    ),
    (
        "C80_gable_wall_hits_collinear_point",
        Differs::DacadDefect,
        &["OR"],
        "as C79",
    ),
];

/// What the own core refuses by name (MODEL-015), and on how many cases.
const OWN_NOT_COVERED: [(&str, usize); 0] = [];

/// The figures of the own core that differ from DACAD's for one case: the
/// line codes whose totals differ by more than `TOL`, and `area`.
fn own_against_dacad(name: &str, case: &Value) -> Result<Vec<String>, OwnError> {
    own_figures_against_dacad(name, case).map(|(codes, _)| codes)
}

/// The difference of a roof whose area differs from DACAD's by exactly
/// what its windows have beyond their faces.
const WINDOW: &str = "area by the windows beyond their faces";

/// A line in space with its length's sign: DACAD lists what it takes off a
/// line (a chimney on a ridge) as a line of negative length.
type Stretch = ([f64; 3], [f64; 3]);

// A roof of the survey outside the repository whose lines differ from
// DACAD's only within the width of a dormer is counted apart (MODEL-020):
// the roof's own lines inside a dormer are gone and the roof ends on the
// dormer's walls where they stand, while DACAD keeps the lines and books
// the cheeks on the host plane alone.

/// What is left of `line` without the stretches of `others` that lie
/// along it within 3 cm; pieces up to 3 cm long are dropped.
fn left_of(line: &Stretch, others: &[Stretch]) -> Vec<Stretch> {
    left_of_within(line, others, 0.03)
}

/// The same with the distance allowed between the two given.
fn left_of_within(line: &Stretch, others: &[Stretch], near: f64) -> Vec<Stretch> {
    const NEAR: f64 = 0.03;
    let (a, b) = *line;
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len <= NEAR {
        return Vec::new();
    }
    let u = [d[0] / len, d[1] / len, d[2] / len];
    let place = |p: [f64; 3]| {
        let v = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
        let t = v[0] * u[0] + v[1] * u[1] + v[2] * u[2];
        let off = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2] - t * t)
            .max(0.0)
            .sqrt();
        (t, off)
    };
    let mut cuts: Vec<(f64, f64)> = others
        .iter()
        .filter_map(|o| {
            let ((s, ds), (t, dt)) = (place(o.0), place(o.1));
            (ds <= near && dt <= near).then(|| (s.min(t), s.max(t)))
        })
        .collect();
    cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
    let at = |t: f64| [a[0] + u[0] * t, a[1] + u[1] * t, a[2] + u[2] * t];
    let (mut out, mut from) = (Vec::new(), 0.0f64);
    for (lo, hi) in cuts {
        if lo.min(len) > from + NEAR {
            out.push((at(from), at(lo.min(len))));
        }
        from = from.max(hi);
    }
    if from < len - NEAR {
        out.push((at(from), at(len)));
    }
    out
}

/// The roof of a captured case by the own core, and every stretch of a
/// line of the codes `differing` that only one of the two has.
fn only_one_has(
    name: &str,
    case: &Value,
    differing: &[String],
) -> Option<(
    tectora_core::Project,
    Vec<tectora_core::result::RoofGeometry>,
    Vec<Stretch>,
)> {
    let c = compared(name, case, differing)?;
    let only = c.only.iter().map(|o| o.2).collect();
    Some((c.project, c.geos, only))
}

/// Whether the plan point lies at building `j`: within its walls or no
/// further from them than its widest overhang, 3 cm allowed.
fn beside(project: &tectora_core::Project, p: [f64; 2], j: usize) -> bool {
    let part = &project.parts[j];
    let n = part.edges.len();
    let reach = part.edges.iter().map(|e| e.overhang).fold(0.0, f64::max) + NEAR;
    let mut within = false;
    let mut nearest = f64::INFINITY;
    for k in 0..n {
        let (a, b) = (part.edges[k].start, part.edges[(k + 1) % n].start);
        if (a.y > p[1]) != (b.y > p[1]) && p[0] < a.x + (p[1] - a.y) / (b.y - a.y) * (b.x - a.x) {
            within = !within;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p[0] - a.x) * dx + (p[1] - a.y) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        nearest = nearest.min((p[0] - a.x - t * dx).hypot(p[1] - a.y - t * dy));
    }
    within || nearest <= reach
}

/// A wall with an overhang: its building, its ends, the overhang, the pitch.
type Eaved = (usize, [f64; 2], [f64; 2], f64, f64);

/// A captured case beside the own core's roof of it.
struct Compared {
    project: tectora_core::Project,
    geos: Vec<tectora_core::result::RoofGeometry>,
    /// Every stretch of a line of the codes asked that only one of the two
    /// has: its code, whether it is the own core's, the stretch.
    only: Vec<(String, bool, Stretch)>,
    /// The lines of each by code; DACAD's without what it takes off.
    ours: BTreeMap<String, Vec<Stretch>>,
    theirs: BTreeMap<String, Vec<Stretch>>,
    /// The lines DACAD drew without a code: they are in none of its
    /// figures.
    uncoded: Vec<Stretch>,
}

fn compared(name: &str, case: &Value, differing: &[String]) -> Option<Compared> {
    let mut project = project(name, case);
    for part in &mut project.parts {
        part.normalize_ccw();
    }
    let Ok(geos) = tectora_core::own::generate_project(&project) else {
        return None;
    };
    let results = &case["dacad_results"];
    let p3 = |v: &Value| -> [f64; 3] {
        [
            v[0].as_f64().unwrap_or(0.0),
            v[1].as_f64().unwrap_or(0.0),
            v[2].as_f64().unwrap_or(0.0),
        ]
    };
    let mut ours: BTreeMap<String, Vec<Stretch>> = BTreeMap::new();
    for l in geos.iter().flat_map(|g| &g.lines) {
        ours.entry(l.dacad_code().to_string())
            .or_default()
            .push((l.a, l.b));
    }
    let (mut theirs, mut taken): (
        BTreeMap<String, Vec<Stretch>>,
        BTreeMap<String, Vec<Stretch>>,
    ) = Default::default();
    let mut uncoded: Vec<Stretch> = Vec::new();
    for l in results["lines"].as_array().into_iter().flatten() {
        let code = l["type"].as_str().unwrap_or("?").to_string();
        // Lines DACAD lists without a code are in none of its figures.
        if code.starts_with('?') {
            uncoded.push((p3(&l["a"]), p3(&l["b"])));
            continue;
        }
        let list = if l["length"].as_f64().unwrap_or(0.0) < 0.0 {
            &mut taken
        } else {
            &mut theirs
        };
        list.entry(code)
            .or_default()
            .push((p3(&l["a"]), p3(&l["b"])));
    }
    let none = Vec::new();
    let codes: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
    let mut only: Vec<(String, bool, Stretch)> = Vec::new();
    let mut left: BTreeMap<String, Vec<Stretch>> = BTreeMap::new();
    for code in codes {
        let o = ours.get(code).unwrap_or(&none);
        let net: Vec<Stretch> = theirs
            .get(code)
            .unwrap_or(&none)
            .iter()
            .flat_map(|t| left_of(t, taken.get(code).unwrap_or(&none)))
            .collect();
        if differing.contains(code) {
            only.extend(
                net.iter()
                    .flat_map(|t| left_of(t, o))
                    .map(|s| (code.clone(), false, s)),
            );
            only.extend(
                o.iter()
                    .flat_map(|l| left_of(l, &net))
                    .map(|s| (code.clone(), true, s)),
            );
        }
        left.insert(code.clone(), net);
    }
    Some(Compared {
        project,
        geos,
        only,
        ours,
        theirs: left,
        uncoded,
    })
}

/// Whether the roof has dormers and every stretch of a line of the codes
/// `differing` that only one of the two has (there is one) lies, in plan, within the width of one of
/// its dormers and behind that dormer's front, 3 cm and the dormer's
/// overhangs allowed.
fn only_within_dormers(name: &str, case: &Value, differing: &[String]) -> bool {
    let Some((project, geos, only)) = only_one_has(name, case, differing) else {
        return false;
    };
    let results = &case["dacad_results"];
    let strips: Vec<_> = project
        .dormers
        .iter()
        .filter_map(|d| {
            let a = d.edges.first()?.start;
            let (dx, dy) = (d.end.x - a.x, d.end.y - a.y);
            let len = dx.hypot(dy);
            let out = d.edges.iter().map(|e| e.overhang).fold(0.0, f64::max) + 0.03;
            (len > 1e-9).then_some((a, (dx / len, dy / len), len, out))
        })
        .collect();
    let inside = |s: &Stretch| {
        strips.iter().any(|(a, u, len, out)| {
            [s.0, s.1].iter().all(|p| {
                let (x, y) = (p[0] - a.x, p[1] - a.y);
                let (along, behind) = (x * u.0 + y * u.1, y * u.0 - x * u.1);
                along >= -out && along <= len + out && behind >= -out
            })
        })
    };
    // Under a dormer the roof is gone on every face it stands over; DACAD
    // takes the whole of it off the host plane, also past the ridge. The
    // port says how much that is.
    let dormers = |gs: &[tectora_core::result::RoofGeometry]| -> f64 {
        gs.iter()
            .flat_map(|g| &g.openings)
            .filter(|o| o.kind == tectora_core::result::OpeningKind::Dormer)
            .map(|o| o.area)
            .sum()
    };
    let area = |gs: &[tectora_core::result::RoofGeometry]| -> f64 {
        gs.iter()
            .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
            .sum()
    };
    let port = tectora_core::calc::generate_project(&project);
    let dacad_area = results["area_groups"][TILES].as_f64().unwrap_or(0.0);
    let same_under = !differing.iter().any(|c| c == "area")
        || ((area(&port) - dacad_area).abs() <= TOL
            && (area(&geos) + dormers(&geos) - dacad_area - dormers(&port)).abs() <= TOL);
    !only.is_empty() && only.iter().all(inside) && same_under
}

/// Whether the roof is of several buildings and every stretch of a line of
/// the codes `differing` that only one of the two has (there is one, or
/// only the area differs) is of one of two kinds (MODEL-018); `Some(true)`
/// when all are of the first.
///
/// It lies, in plan, where the overhangs of two buildings cross: no
/// further from a wall of each of two buildings than that wall's overhang,
/// 3 cm allowed; or where the overhang of one reaches over the walls of
/// another, whose roof hides what is below it. There the own core lets two overhangs from eaves at one
/// height meet in a valley from the corner of their eaves, as on one
/// building, and DACAD lets each run on to the other building's wall and
/// counts both.
///
/// Or it is a level line on the wall line of a building that the two book
/// differently: a gutter or a rear wall abutment that the other has as
/// the other of those two, or a rear wall abutment of the own core that
/// DACAD leaves out or has as an eave. Where a plane ends level at its
/// bottom on another building's wall the own core books a rear abutment;
/// DACAD books a gutter along the wall, an abutment, an eave or nothing.
/// An eave up to a centimetre above another building's roof is DACAD's
/// gutter and the own core's eave (a gutter within `DRAWN_EPS` only).
///
/// The area may differ by no more than the plan the overhang strips of
/// two buildings share, on the slope of the steepest.
fn only_where_buildings_meet(name: &str, case: &Value, differing: &[String]) -> Option<bool> {
    let Compared {
        project,
        geos,
        only,
        ours,
        theirs,
        uncoded,
    } = compared(name, case, differing)?;
    if project.parts.len() < 2 || (only.is_empty() && differing.iter().any(|c| c != "area")) {
        return None;
    }
    // Walls with an overhang: building, ends, overhang, pitch.
    let mut walls: Vec<Eaved> = Vec::new();
    for (i, part) in project.parts.iter().enumerate() {
        let n = part.edges.len();
        for k in 0..n {
            let (e, next) = (&part.edges[k], &part.edges[(k + 1) % n]);
            if e.overhang > 1e-9 {
                walls.push((
                    i,
                    [e.start.x, e.start.y],
                    [next.start.x, next.start.y],
                    e.overhang,
                    e.pitch_deg,
                ));
            }
        }
    }
    let near = |p: &[f64; 3], w: &Eaved| {
        let (dx, dy) = (w.2[0] - w.1[0], w.2[1] - w.1[1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p[0] - w.1[0]) * dx + (p[1] - w.1[1]) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p[0] - w.1[0] - t * dx).hypot(p[1] - w.1[1] - t * dy) <= w.3 * 2f64.sqrt() + NEAR
    };
    // Within the walls of a building: `Some(false)` on a wall, 3 cm
    // allowed.
    let within = |p: &[f64; 3], j: usize| -> Option<bool> {
        let part = &project.parts[j];
        let n = part.edges.len();
        let mut within = false;
        for k in 0..n {
            let (a, b) = (part.edges[k].start, part.edges[(k + 1) % n].start);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((p[0] - a.x) * dx + (p[1] - a.y) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if (p[0] - a.x - t * dx).hypot(p[1] - a.y - t * dy) <= NEAR {
                return Some(false);
            }
            if (a.y > p[1]) != (b.y > p[1]) && p[0] < a.x + (p[1] - a.y) / dy * dx {
                within = !within;
            }
        }
        within.then_some(true)
    };
    let under = |p: &[f64; 3]| -> BTreeSet<usize> {
        walls.iter().filter(|w| near(p, w)).map(|w| w.0).collect()
    };
    // Where the overhangs of two buildings cross.
    let inside = |s: &Stretch| [s.0, s.1].iter().all(|p| under(p).len() >= 2);
    // The own core's roof over a plan point: the highest of its faces
    // there.
    let surface = |p: &[f64; 3]| -> Option<f64> {
        geos.iter()
            .flat_map(|g| &g.faces)
            .filter_map(|f| {
                let n = f.polygon.len();
                let mut odd = false;
                let mut normal = [0.0f64; 3];
                for k in 0..n {
                    let (a, b) = (f.polygon[k], f.polygon[(k + 1) % n]);
                    if (a[1] > p[1]) != (b[1] > p[1])
                        && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
                    {
                        odd = !odd;
                    }
                    normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
                    normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
                    normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
                }
                let a = f.polygon.first()?;
                (odd && normal[2].abs() > 1e-9).then(|| {
                    a[2] - (normal[0] * (p[0] - a[0]) + normal[1] * (p[1] - a[1])) / normal[2]
                })
            })
            .reduce(f64::max)
    };
    // Where the overhang of one building reaches over the walls of
    // another: the stretch is within that one's walls, not along them,
    // and outside the walls of the one whose overhang it is under. A line
    // only DACAD has there is one the roof hides: it lies more than a
    // millimetre below the own core's roof.
    let over = |(_, own, s): &(String, bool, Stretch)| {
        let mid = [
            0.5 * (s.0[0] + s.1[0]),
            0.5 * (s.0[1] + s.1[1]),
            0.5 * (s.0[2] + s.1[2]),
        ];
        (*own || surface(&mid).is_some_and(|z| mid[2] < z - 1e-3))
            && (0..project.parts.len()).any(|j| {
                within(&mid, j) == Some(true)
                    && [s.0, s.1].iter().all(|p| {
                        within(p, j).is_some()
                            && under(p)
                                .iter()
                                .any(|i| *i != j && within(p, *i) != Some(true))
                    })
            })
    };
    // On the wall line of a building, where another building stands at
    // it: the middle of the stretch lies within that one's walls or no
    // further from them than its widest overhang, 3 cm allowed.
    let beside = |p: [f64; 2], j: usize| beside(&project, p, j);
    // An end may lie beyond the wall's end by `past`.
    let widest = walls.iter().map(|w| w.3).fold(0.0, f64::max);
    let on_wall = |s: &Stretch, past: f64| {
        let mid = [0.5 * (s.0[0] + s.1[0]), 0.5 * (s.0[1] + s.1[1])];
        project.parts.iter().enumerate().any(|(i, part)| {
            let n = part.edges.len();
            (0..project.parts.len()).any(|j| j != i && beside(mid, j))
                && (0..n).any(|k| {
                    let (a, b) = (part.edges[k].start, part.edges[(k + 1) % n].start);
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let len = dx.hypot(dy);
                    // The stretch runs along the wall's line with its
                    // middle on the wall.
                    let place = |p: [f64; 2]| {
                        let (x, y) = (p[0] - a.x, p[1] - a.y);
                        ((x * dx + y * dy) / len, (x * dy - y * dx) / len)
                    };
                    let along = place(mid).0;
                    len > 1e-9
                        && along >= -NEAR
                        && along <= len + NEAR
                        && [[s.0[0], s.0[1]], [s.1[0], s.1[1]]].iter().all(|p| {
                            let (along, off) = place(*p);
                            off.abs() <= NEAR && along >= -NEAR - past && along <= len + NEAR + past
                        })
                })
        })
    };
    let level = |lines: &BTreeMap<String, Vec<Stretch>>| -> Vec<Stretch> {
        ["S", "WH"]
            .iter()
            .flat_map(|c| lines.get(*c).into_iter().flatten())
            .copied()
            .collect()
    };
    let (own_level, their_level) = (level(&ours), level(&theirs));
    let none: Vec<Stretch> = Vec::new();
    let own_eaves = ours.get("T").unwrap_or(&none);
    // DACAD's gutters, and the breaks it books on an eave under another
    // building's overhang.
    let their_gutters: Vec<Stretch> = ["S", "c"]
        .iter()
        .flat_map(|c| theirs.get(*c).into_iter().flatten())
        .copied()
        .collect();
    // What is left of a stretch beside the lines given lies where the
    // overhangs cross, or is no longer than the 3 cm allowed.
    let length = |s: &Stretch| {
        (0..3)
            .map(|k| (s.0[k] - s.1[k]).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    let covered = |s: &Stretch, by: &[Stretch]| {
        left_of(s, by)
            .iter()
            .all(|rest| inside(rest) || length(rest) <= NEAR + 1e-6)
    };
    // Within the plan outline of a chimney, 3 cm allowed (their outlines
    // are convex).
    let in_chimney = |s: &Stretch| {
        project.chimneys.iter().any(|c| {
            let n = c.corners.len();
            let turn: f64 = (0..n)
                .map(|k| {
                    let (a, b) = (c.corners[k], c.corners[(k + 1) % n]);
                    a.x * b.y - a.y * b.x
                })
                .sum();
            let mid = [0.5 * (s.0[0] + s.1[0]), 0.5 * (s.0[1] + s.1[1]), 0.0];
            // The ends within 3 cm of it, the middle inside it.
            n >= 3
                && [(s.0, -NEAR), (s.1, -NEAR), (mid, 1e-3)]
                    .iter()
                    .all(|(p, least)| {
                        (0..n).all(|k| {
                            let (a, b) = (c.corners[k], c.corners[(k + 1) % n]);
                            let (dx, dy) = (b.x - a.x, b.y - a.y);
                            let side =
                                (dx * (p[1] - a.y) - dy * (p[0] - a.x)) / dx.hypot(dy).max(1e-12);
                            side * turn.signum() >= *least
                        })
                    })
        })
    };
    let rise = |s: &Stretch| (s.0[2] - s.1[2]).abs();
    let tilted: Vec<Stretch> = theirs
        .get("T")
        .into_iter()
        .flatten()
        .filter(|s| rise(s) > 0.01)
        .copied()
        .collect();
    // DACAD's tilted eaves beside a level one of the own core, or the
    // reverse; the allowance is what DACAD's are out of level by.
    let beside_tilted = |s: &Stretch, own: bool| {
        let (by, tilt): (Vec<Stretch>, f64) = if own {
            (tilted.clone(), tilted.iter().map(&rise).fold(0.0, f64::max))
        } else {
            (
                own_eaves
                    .iter()
                    .filter(|o| rise(o) <= 0.01)
                    .copied()
                    .collect(),
                rise(s),
            )
        };
        (rise(s) <= 0.01) == own
            && !by.is_empty()
            && left_of_within(s, &by, NEAR + tilt)
                .iter()
                .all(|rest| inside(rest) || length(rest) <= NEAR + 1e-6)
    };
    let booked = |(code, own, s): &(String, bool, Stretch)| {
        let level = (s.0[2] - s.1[2]).abs() <= NEAR;
        ((["S", "WH"].contains(&code.as_str()) || (!*own && code == "T"))
            && level
            // DACAD's line may run on into the corner beyond the wall's
            // end, no further than the widest overhang.
            && on_wall(s, if *own { 0.0 } else { widest })
            && covered(s, if *own { &their_level } else { &own_level }))
            || (*own && ["WH", "WS"].contains(&code.as_str()) && on_wall(s, 0.0))
            || (*own && covered(s, &uncoded))
            // An eave up to a centimetre above the roof of another
            // building, which DACAD's merge in height makes a gutter; to
            // the own core it lies on that roof within 5 mm only.
            || (level && *own && code == "T" && covered(s, &their_gutters))
            // An eave DACAD drew out of level, through a point its join
            // moved: no eave is, so the two are compared within what
            // it is out of level by.
            || (code == "T" && beside_tilted(s, *own))
            // A line DACAD draws on through a chimney: no roof is there
            // (MODEL-019). Not an abutment, which lies on the chimney.
            || (!*own && !code.starts_with('W') && in_chimney(s))
            || (level && !*own && ["S", "c"].contains(&code.as_str()) && covered(s, own_eaves))
    };
    // The strip of a wall with the corners beyond its ends, and what two
    // such strips share.
    let strip = |w: &Eaved| -> Vec<[f64; 2]> {
        let (dx, dy) = (w.2[0] - w.1[0], w.2[1] - w.1[1]);
        let len = dx.hypot(dy).max(1e-12);
        let (ux, uy) = (dx / len, dy / len);
        // Outward is to the right of a counter-clockwise outline.
        let (nx, ny) = (uy, -ux);
        let o = w.3;
        vec![
            [w.1[0] - ux * o, w.1[1] - uy * o],
            [w.1[0] - ux * o + nx * o, w.1[1] - uy * o + ny * o],
            [w.2[0] + ux * o + nx * o, w.2[1] + uy * o + ny * o],
            [w.2[0] + ux * o, w.2[1] + uy * o],
        ]
    };
    let shared = |a: &[[f64; 2]], b: &[[f64; 2]]| -> f64 {
        let mut poly = a.to_vec();
        for i in 0..b.len() {
            let (p, q) = (b[i], b[(i + 1) % b.len()]);
            let side = |x: [f64; 2]| (q[0] - p[0]) * (x[1] - p[1]) - (q[1] - p[1]) * (x[0] - p[0]);
            let mut out = Vec::new();
            for j in 0..poly.len() {
                let (c, d) = (poly[j], poly[(j + 1) % poly.len()]);
                let (sc, sd) = (side(c), side(d));
                if sc >= 0.0 {
                    out.push(c);
                }
                if (sc < 0.0) != (sd < 0.0) && (sc - sd).abs() > 1e-15 {
                    let t = sc / (sc - sd);
                    out.push([c[0] + (d[0] - c[0]) * t, c[1] + (d[1] - c[1]) * t]);
                }
            }
            poly = out;
            if poly.len() < 3 {
                return 0.0;
            }
        }
        let n = poly.len();
        0.5 * (0..n)
            .map(|i| poly[i][0] * poly[(i + 1) % n][1] - poly[i][1] * poly[(i + 1) % n][0])
            .sum::<f64>()
            .abs()
    };
    let steepest: Vec<f64> = project
        .parts
        .iter()
        .map(|part| {
            part.edges
                .iter()
                .map(|e| e.pitch_deg)
                .filter(|p| *p < 89.0)
                .fold(0.0, f64::max)
        })
        .collect();
    let mut twice = 0.0;
    for (i, a) in walls.iter().enumerate() {
        for b in &walls[i + 1..] {
            if a.0 != b.0 {
                // A gable has no plane of its own: the planes over its
                // strip are those of its building's eaves.
                let pitch = |w: &Eaved| if w.4 < 89.0 { w.4 } else { steepest[w.0] };
                let steep = pitch(a).max(pitch(b)).min(89.0).to_radians().cos();
                twice += shared(&strip(a), &strip(b)) / steep;
            }
        }
    }
    let area: f64 = geos
        .iter()
        .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
        .sum();
    let dacad_area = case["dacad_results"]["area_groups"][TILES]
        .as_f64()
        .unwrap_or(0.0);
    // DACAD's point merge moves the area too (`merge_allowance`), and so
    // do the lines the two book differently, which it merges up to 3 cm
    // from where the own core has them.
    let moved: f64 = only
        .iter()
        .map(|o| {
            (0..3)
                .map(|k| (o.2.0[k] - o.2.1[k]).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .sum();
    let merge =
        merge_allowance(&geos).max(drawn_allowance(&case["dacad_results"])) + 0.5 * NEAR * moved;
    // DACAD deducts a roof window whole, the own core what of it lies on
    // its face (MODEL-019).
    let beyond: f64 = project
        .windows
        .iter()
        .map(|w| w.width * w.height)
        .sum::<f64>()
        - geos
            .iter()
            .flat_map(|g| &g.openings)
            .filter(|o| o.kind == tectora_core::result::OpeningKind::Window)
            .map(|o| o.area)
            .sum::<f64>();
    let within = !differing.iter().any(|c| c == "area")
        || (area - beyond - dacad_area).abs() <= twice + merge + TOL;
    if !within || !only.iter().all(|o| inside(&o.2) || over(o) || booked(o)) {
        return None;
    }
    Some(only.iter().all(|o| inside(&o.2) || over(o)))
}

/// Whether DACAD's roof of several buildings has an oblique verge (`OS`)
/// where the own core's has no verge at all: its join left the edge of a
/// face open inside the roof, so what it drew is not one closed roof and
/// its figures are no reference for this one (MODEL-018: the joined roof
/// is the surface of the union of the buildings, which has no free edge
/// but its eaves and verges).
fn left_open(name: &str, case: &Value, differing: &[String]) -> bool {
    let Some(c) = compared(name, case, &["OS".to_string()]) else {
        return false;
    };
    // Every such verge lies where two buildings stand, or on a line the
    // own core has between two faces (DACAD books some hips of a joined
    // roof as the verges of their two faces); what of it is on no own
    // line is hidden where two buildings stand, or it runs from one point
    // of the own core's lines to another (a sliver its join left beside a
    // hip).
    let closed: Vec<Stretch> = c.ours.values().flatten().copied().collect();
    let on_line = |p: &[f64; 3]| {
        closed.iter().any(|(a, b)| {
            let d: Vec<f64> = (0..3).map(|k| b[k] - a[k]).collect();
            let len2: f64 = d.iter().map(|v| v * v).sum();
            let t = if len2 > 0.0 {
                ((0..3).map(|k| (p[k] - a[k]) * d[k]).sum::<f64>() / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (0..3)
                .map(|k| (p[k] - a[k] - t * d[k]).powi(2))
                .sum::<f64>()
                .sqrt()
                <= NEAR
        })
    };
    let joint = |s: &Stretch| {
        let mid = [0.5 * (s.0[0] + s.1[0]), 0.5 * (s.0[1] + s.1[1])];
        (0..c.project.parts.len())
            .filter(|j| beside(&c.project, mid, *j))
            .count()
            >= 2
    };
    c.project.parts.len() >= 2
        && differing.iter().any(|d| d == "OS")
        && !c.ours.contains_key("OS")
        && c.only.iter().any(|o| !o.1)
        && c.only.iter().filter(|o| !o.1).all(|o| {
            joint(&o.2)
                || left_of(&o.2, &closed).iter().all(joint)
                || (on_line(&o.2.0) && on_line(&o.2.1))
        })
}

/// Whether the two have the same lines under the same codes, each
/// stretch of the one within 3 cm of the other's, and an area within what
/// DACAD's point merge can move it by: the totals differ only by the ends
/// that merge moved.
fn same_lines(name: &str, case: &Value, differing: &[String]) -> bool {
    let Some(c) = compared(name, case, differing) else {
        return false;
    };
    let length = |s: &Stretch| {
        (0..3)
            .map(|k| (s.0[k] - s.1[k]).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    // The own core's lines of those codes with an end DACAD has nowhere
    // within a millimetre: the ones its merge moved.
    let ends: Vec<[f64; 3]> = c
        .theirs
        .values()
        .flatten()
        .flat_map(|l| [l.0, l.1])
        .collect();
    let kept = |p: &[f64; 3]| {
        ends.iter()
            .any(|q| (0..3).all(|k| (p[k] - q[k]).abs() <= 1e-3))
    };
    let moved: f64 = differing
        .iter()
        .filter_map(|code| c.ours.get(code))
        .flatten()
        .filter(|l| !(kept(&l.0) && kept(&l.1)))
        .map(length)
        .sum();
    // No line counted twice: the totals of a code differ by no more than
    // 3 cm at either end of each of its lines.
    let none = Vec::new();
    let totals = differing.iter().filter(|d| *d != "area").all(|code| {
        let (o, t) = (
            c.ours.get(code).unwrap_or(&none),
            c.theirs.get(code).unwrap_or(&none),
        );
        let (a, b): (f64, f64) = (o.iter().map(length).sum(), t.iter().map(length).sum());
        (a - b).abs() <= 2.0 * NEAR * o.len().max(t.len()) as f64
    });
    let area: f64 = c
        .geos
        .iter()
        .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
        .sum();
    let results = &case["dacad_results"];
    let dacad_area = results["area_groups"][TILES].as_f64().unwrap_or(0.0);
    c.only.is_empty()
        && totals
        && (!differing.iter().any(|d| d == "area")
            || (area - dacad_area).abs()
                <= merge_allowance(&c.geos).max(drawn_allowance(results))
                    + 0.5 * NEAR * moved
                    + TOL)
}

/// How far apart points lie that DACAD's point merge can make one, with
/// the survey's allowance.
const NEAR: f64 = 0.03;

/// What DACAD's point merge can change the area by: half of 3 cm times the
/// length of the own core's lines that end within 3 cm of a point where
/// two of its line ends lie up to 3 cm apart without being one point.
fn merge_allowance(geos: &[tectora_core::result::RoofGeometry]) -> f64 {
    let lines: Vec<([f64; 3], [f64; 3])> = geos
        .iter()
        .flat_map(|g| &g.lines)
        .map(|l| (l.a, l.b))
        .collect();
    moved_by_merge(&lines, 1e-6)
}

/// The same from the lines DACAD drew: where the ends of two of them lie
/// 2 mm to 3 cm apart, it left one point of the roof in two places (it
/// writes millimetres), and the faces it measured end at either.
fn drawn_allowance(results: &Value) -> f64 {
    let p3 = |v: &Value| -> [f64; 3] {
        [
            v[0].as_f64().unwrap_or(0.0),
            v[1].as_f64().unwrap_or(0.0),
            v[2].as_f64().unwrap_or(0.0),
        ]
    };
    let lines: Vec<([f64; 3], [f64; 3])> = results["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| !l["type"].as_str().unwrap_or("?").starts_with('?'))
        .map(|l| (p3(&l["a"]), p3(&l["b"])))
        .collect();
    moved_by_merge(&lines, 2e-3)
}

/// Half of 3 cm times the length of the lines that end within 3 cm of a
/// point where two line ends lie more than `apart_from` and up to 3 cm
/// apart.
fn moved_by_merge(lines: &[([f64; 3], [f64; 3])], apart_from: f64) -> f64 {
    let apart = |p: [f64; 3], q: [f64; 3]| {
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    let ends: Vec<[f64; 3]> = lines.iter().flat_map(|l| [l.0, l.1]).collect();
    let merged: Vec<[f64; 3]> = ends
        .iter()
        .filter(|p| {
            ends.iter().any(|q| {
                let d = apart(**p, *q);
                d > apart_from && d <= NEAR
            })
        })
        .copied()
        .collect();
    let moved: f64 = lines
        .iter()
        .filter(|l| {
            merged
                .iter()
                .any(|m| apart(l.0, *m) <= NEAR || apart(l.1, *m) <= NEAR)
        })
        .map(|l| apart(l.0, l.1))
        .sum();
    0.5 * NEAR * moved
}

/// The same with the largest of the differences, in metres (square metres
/// for the area).
fn own_figures_against_dacad(name: &str, case: &Value) -> Result<(Vec<String>, f64), OwnError> {
    let mut worst = 0.0f64;
    let mut project = project(name, case);
    for part in &mut project.parts {
        part.normalize_ccw();
    }
    let geos = tectora_core::own::generate_project(&project)?;
    let mut ours: BTreeMap<String, f64> = BTreeMap::new();
    for l in geos.iter().flat_map(|g| &g.lines) {
        *ours.entry(l.dacad_code().to_string()).or_default() += l.length();
    }
    let results = &case["dacad_results"];
    if std::env::var("TECTORA_OWN_LINES").is_ok_and(|n| n == name) {
        print_unmatched_lines(name, &geos, results);
    }
    let theirs: BTreeMap<String, f64> = results["lines_by_type"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
        .collect();
    let mut out = Vec::new();
    let codes: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
    for code in codes {
        let a = ours.get(code).copied().unwrap_or(0.0);
        let b = theirs.get(code).copied().unwrap_or(0.0);
        if (a - b).abs() > TOL {
            if std::env::var("TECTORA_OWN_FIGURES").is_ok() {
                println!("{name}: {code} own {a:.4} DACAD {b:.4}");
            }
            out.push(code.clone());
            worst = worst.max((a - b).abs());
        }
    }
    // DACAD's area counts the clad gables (MODEL-022), as the port's does.
    let area: f64 = geos
        .iter()
        .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
        .sum();
    let dacad_area = results["area_groups"][TILES].as_f64().unwrap_or(0.0);
    // A roof window is deducted as far as it lies on its face (MODEL-019,
    // decided 2026-12-15); DACAD deducts its whole width x height also
    // where it reaches over a hip, a ridge, a chimney or the roof's edge.
    let drawn: f64 = project.windows.iter().map(|w| w.width * w.height).sum();
    let taken: f64 = geos
        .iter()
        .flat_map(|g| &g.openings)
        .filter(|o| o.kind == tectora_core::result::OpeningKind::Window)
        .map(|o| o.area)
        .sum();
    if (area - dacad_area).abs() > TOL {
        if std::env::var("TECTORA_OWN_FIGURES").is_ok() {
            println!(
                "{name}: area own {area:.4} DACAD {dacad_area:.4} windows drawn {drawn:.4} deducted {taken:.4}"
            );
        }
        if (area - (drawn - taken) - dacad_area).abs() <= TOL {
            out.push(WINDOW.to_string());
        } else {
            out.push("area".to_string());
            // DACAD's point merge moves the lines that end at the points
            // it merges, and the area with them: by no more than half the
            // merge distance times the length of those lines.
            // So do the lines whose totals differ by no more than that
            // distance.
            let by = (area - dacad_area).abs();
            let shifted: f64 = if worst <= NEAR {
                out.iter().filter_map(|c| ours.get(c)).sum()
            } else {
                0.0
            };
            worst = worst.max(
                if by <= merge_allowance(&geos).max(drawn_allowance(results)) + 0.5 * NEAR * shifted
                {
                    by.min(TOL)
                } else {
                    by
                },
            );
        }
    }
    Ok((out, worst))
}

/// A look at one roof (`TECTORA_OWN_LINES=<name>`): the lines of the own
/// core and of DACAD that have no partner of the same code with both ends
/// within 3 cm.
fn print_unmatched_lines(name: &str, geos: &[tectora_core::result::RoofGeometry], results: &Value) {
    let p3 = |v: &Value| -> [f64; 3] {
        [
            v[0].as_f64().unwrap_or(0.0),
            v[1].as_f64().unwrap_or(0.0),
            v[2].as_f64().unwrap_or(0.0),
        ]
    };
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= 0.03);
    let theirs: Vec<(String, [f64; 3], [f64; 3])> = results["lines"]
        .as_array()
        .map(|ls| {
            ls.iter()
                .map(|l| {
                    (
                        l["type"].as_str().unwrap_or("?").to_string(),
                        p3(&l["a"]),
                        p3(&l["b"]),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let show = |who: &str, code: &str, a: [f64; 3], b: [f64; 3]| {
        let len = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        println!(
            "{name}: only {who} {code:3} {len:8.4}  ({:.3}, {:.3}, {:.3}) - ({:.3}, {:.3}, {:.3})",
            a[0], a[1], a[2], b[0], b[1], b[2]
        );
    };
    // Pieces of one code that follow each other straight on are one line.
    type Seg = (String, [f64; 3], [f64; 3]);
    let joined = |mut segs: Vec<Seg>| -> Vec<Seg> {
        let dir = |a: [f64; 3], b: [f64; 3]| {
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-12);
            [d[0] / l, d[1] / l, d[2] / l]
        };
        segs.retain(|s| !near(s.1, s.2));
        loop {
            let mut hit = None;
            'find: for i in 0..segs.len() {
                for j in 0..segs.len() {
                    if i == j || segs[i].0 != segs[j].0 {
                        continue;
                    }
                    for (pi, pj) in [(2, 1), (2, 2), (1, 1)] {
                        let end = |s: &Seg, k: usize| if k == 1 { s.1 } else { s.2 };
                        let far = |s: &Seg, k: usize| if k == 1 { s.2 } else { s.1 };
                        if !near(end(&segs[i], pi), end(&segs[j], pj)) {
                            continue;
                        }
                        let (u, v) = (
                            dir(far(&segs[i], pi), end(&segs[i], pi)),
                            dir(end(&segs[j], pj), far(&segs[j], pj)),
                        );
                        if u[0] * v[0] + u[1] * v[1] + u[2] * v[2] > 0.9999 {
                            hit = Some((i, j, far(&segs[i], pi), far(&segs[j], pj)));
                            break 'find;
                        }
                    }
                }
            }
            let Some((i, j, a, b)) = hit else { break };
            segs[i].1 = a;
            segs[i].2 = b;
            segs.swap_remove(j);
        }
        segs
    };
    let ours: Vec<Seg> = joined(
        geos.iter()
            .flat_map(|g| &g.lines)
            .map(|l| (l.dacad_code().to_string(), l.a, l.b))
            .collect(),
    );
    let mut theirs = joined(
        theirs
            .into_iter()
            .filter(|t| !t.0.starts_with('?'))
            .collect(),
    );
    // `TECTORA_OWN_ALL` lists every line of both first.
    if std::env::var("TECTORA_OWN_ALL").is_ok() {
        for (who, lines) in [("own", &ours), ("DACAD", &theirs)] {
            for (code, a, b) in lines {
                println!(
                    "{name}: all {who:5} {code:3} ({:.3}, {:.3}, {:.3}) - ({:.3}, {:.3}, {:.3})",
                    a[0], a[1], a[2], b[0], b[1], b[2]
                );
            }
        }
    }
    for (code, a, b) in ours {
        let hit = theirs.iter().position(|(c, ta, tb)| {
            *c == code && ((near(a, *ta) && near(b, *tb)) || (near(a, *tb) && near(b, *ta)))
        });
        match hit {
            Some(i) => {
                theirs.swap_remove(i);
            }
            None => show("own  ", &code, a, b),
        }
    }
    for (code, a, b) in &theirs {
        show("DACAD", code, *a, *b);
    }
}

/// MODEL-018: a box in the house's own roof plane whose face lies within
/// the house's face is counted with the box, so the box has a roof and
/// no `Covered` warning. The house is 10 x 8 m, gable ends, eaves front
/// and back at 3 m, 40 degrees, overhang 0.5: its front face is 11 m by
/// 4.5 m in plan, its whole roof 11 x 9 / cos 40 = 129.2358 m². The box's
/// front is an eave in that plane (overhang 0.5), its other walls gables
/// without overhang, so its face is its width by its depth plus 0.5:
/// - C60, box 2 x 1: 2 x 1.5 / cos 40 = 3.9162, house 125.3196;
/// - C63, box 2 x 4 up to the ridge: 2 x 4.5 / cos 40 = 11.7487, house
///   117.4871;
/// - C66, box 1.5 x 1 at the gable's verge: 1.5 x 1.5 / cos 40 = 2.9372,
///   house 126.2986.
#[test]
fn a_box_in_the_house_plane_is_counted_with_the_box_by_the_own_core() {
    use tectora_core::calc::{Engine, generate_project_with};
    use tectora_core::check::WarningKind;
    let cos = 40f64.to_radians().cos();
    let cases = [
        ("C60_box_same_plane_inside", 2.0 * 1.5),
        ("C63_box_same_plane_to_ridge", 2.0 * 4.5),
        ("C66_box_same_plane_to_gable_edge", 1.5 * 1.5),
    ];
    let all = fixtures();
    for (name, box_plan) in cases {
        let case = &all.iter().find(|(n, _)| n == name).expect(name).1;
        let mut p = project(name, case);
        for part in &mut p.parts {
            part.normalize_ccw();
        }
        let geos = generate_project_with(&p, Engine::Own);
        assert!(
            geos.iter().all(|g| g.calculated_by == Engine::Own),
            "{name}"
        );
        let area = |i: usize| geos[i].faces.iter().map(|f| f.area).sum::<f64>();
        let (house, b) = (area(0), area(1));
        let want_box = box_plan / cos;
        assert!(
            (b - want_box).abs() < 1e-3,
            "{name}: box {b} want {want_box}"
        );
        let want_house = 11.0 * 9.0 / cos - want_box;
        assert!(
            (house - want_house).abs() < 1e-3,
            "{name}: house {house} want {want_house}"
        );
        assert!(
            geos.iter()
                .flat_map(|g| &g.warnings)
                .all(|w| w.kind != WarningKind::Covered),
            "{name}: {:?}",
            geos.iter().map(|g| &g.warnings).collect::<Vec<_>>()
        );
    }
}

/// MODEL-016: on every DACAD case the own core either gives DACAD's line
/// totals and area, differs in exactly the figures the closed list names,
/// or refuses the case by name. It never stops for another reason.
#[test]
fn own_core_differs_from_dacad_only_where_listed() {
    let mut errors = Vec::new();
    let mut refused: BTreeMap<&'static str, usize> = BTreeMap::new();
    let (mut same, mut listed) = (0, 0);
    for (name, case) in fixtures() {
        let expected = OWN_DIFFERS.iter().find(|d| d.0 == name);
        match own_against_dacad(&name, &case) {
            Ok(codes) => match expected {
                None if codes.is_empty() => same += 1,
                None => errors.push(format!("{name}: differs in {codes:?} and is not listed")),
                Some(d) if codes == d.2 => listed += 1,
                Some(d) => errors.push(format!(
                    "{name}: listed as differing in {:?} ({:?}), differs in {codes:?}",
                    d.2, d.1
                )),
            },
            Err(OwnError::NotCovered(what)) => {
                if expected.is_some() {
                    errors.push(format!("{name}: listed as differing, refused: {what}"));
                }
                *refused.entry(what).or_default() += 1;
            }
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    let names: BTreeSet<String> = fixtures().into_iter().map(|(n, _)| n).collect();
    for d in OWN_DIFFERS {
        if !names.contains(d.0) {
            errors.push(format!("{}: listed and not among the cases", d.0));
        }
    }
    let want: BTreeMap<&str, usize> = OWN_NOT_COVERED.into_iter().collect();
    if refused != want {
        errors.push(format!("refused {refused:?}, want {want:?}"));
    }
    println!(
        "own core on DACAD's cases: {same} the same, {listed} differ as listed, {} refused by name",
        refused.values().sum::<usize>()
    );
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert!(same >= 61, "only {same} cases the same");
}

/// The own core on DACAD roofs kept outside the repository (its own sample
/// roofs and captures, in the format of `tests/fixtures/dacad_cases`):
/// point `TECTORA_OWN_ROOFS` at their directories, separated by `:`. A
/// survey, not a gate: it prints which roofs come out the same, which
/// differ and in what, and which are refused by name, and fails only when
/// the own core stops for another reason. A roof whose figures all lie
/// within `MERGE_TOL` of DACAD's is counted apart: DACAD merges points
/// that lie within 2 cm of each other in plan (`DEV-005`), which moves the
/// ends of its lines by up to that much, and the own core does not.
#[test]
#[ignore = "needs TECTORA_OWN_ROOFS (private DACAD material outside the repository)"]
fn own_core_on_roofs_outside_the_repository() {
    let dirs = std::env::var("TECTORA_OWN_ROOFS").expect("TECTORA_OWN_ROOFS");
    /// The largest difference a roof may have and still count as DACAD's
    /// point merge, m (m² for the area).
    const MERGE_TOL: f64 = 0.025;
    /// The roofs looked at line by line whose difference is classified:
    /// the figures that differ and why (`MODEL-016`).
    const LISTED: [(&str, &[&str], &str); 84] = [
        (
            "TRAING06",
            &["F"],
            "decision (MODEL-017): under the verge at the step in the north eave the south plane goes on over the lower ridge, so the lower north plane ends on its underside and there is no ridge (0.4 m); DACAD books it here and leaves the same stretch out on STEFFNER (0.5 m)",
        ),
        (
            "HINT04",
            &["OL", "OR"],
            "DACAD defect: it books no verges on the north one of the four gables of the cross gable roof (2 x 8.73 m), whose walls its file lists out of order; the other three gables have theirs",
        ),
        (
            "DACHBRUC",
            &["K", "WS"],
            "decision, as C18: the two lines of the main planes along the cheeks of the bump with priority (2 x 2.04 m) are wall abutments (MODEL-010); DACAD books them as valleys",
        ),
        (
            "TRAING05",
            &["F", "OL", "OR", "T", "WS", "WV", "area"],
            "DACAD defect: under the front of one of the four gable dormers given as roofs of their own, the one that stands half on the house wall, it books an eave (2.0 m) on top of the wall abutment it books under all four; no roof ends there. The other figures differ by its point merge (up to 2.3 cm)",
        ),
        (
            "TRAING09",
            &["F", "G", "S", "T", "WS", "area"],
            "DACAD's point merge, summed: every line of the one has its line of the other with both ends within 3 cm (one wall abutment ends 3.0 cm apart); over 116 m of hips the ends moved by the merge add up to 4.8 cm, over 462 m2 to 0.05 m2",
        ),
        (
            "91021421",
            &["F", "G", "T", "c"],
            "DACAD defect, as C78: the lower edge of the half-hip on the front of the east helper roof (2.19 m) is an eave, as DACAD itself books the same edge on the south one; here it books a break. Ridges and hips differ by its point merge (up to 1.9 cm)",
        ),
        (
            "E009",
            &["G", "K", "OL", "OR", "OS", "P", "T", "WS", "area"],
            "DACAD defect: of the 26 hips of the two many-sided roofs given as roofs of their own it books four (87 m missing), while it books all seven on the bay of the main roof. Decision (MODEL-018): the helper roof's plane ends on the tower's wall in a wall abutment (0.73 m) where DACAD books a verge. The tower's roof stands up to 4 cm above the main east eave over 0.48 m: two valleys (0.50 m) and that much less eave, which DACAD's point merge takes away. The other figures differ by that merge (up to 2 cm a figure; the area by 0.10 m2 of 295, on the many-sided roofs, not traced face by face)",
        ),
        (
            "PRIORITY",
            &["F", "G", "K", "OL", "OR", "WS", "c", "area"],
            "decision, as C18: the eight lines of the main planes along the cheeks of the four roofs with priority (4 x 1.46 m, 4 x 1.97 m) are wall abutments (MODEL-010); DACAD books them as valleys. The other figures differ by its point merge: two of its verges end 3 cm short and one has a fragment of 3.6 cm",
        ),
        (
            "HPS01",
            &["K", "area"],
            "DACAD's point merge: it puts the two corners the wing's valleys start from 2 mm outside the wing's eave lines (x 11.502 and 5.098 for eave lines at 11.5 and 5.1), so each valley is 3.7 mm longer and the area 0.04 m2 larger than plan 313.28 m2 at 30 degrees gives (361.745)",
        ),
        (
            "ZWEIPULT",
            &["F", "OL", "OR", "OS", "P", "T", "WS", "WV", "area"],
            "decision, a drawing trick: helper roof 3 repeats the plane of the main roof's wall without length and is drawn to x = 9.98, 5 mm past the ridge at 9.975, where it stands 1 cm above the east plane. As drawn its top is a shed top of 1.0 m with a wall front of 1.0 m under it and the ridge is 1.0 m shorter; DACAD's point merge (2 cm) makes one ridge of it. The other lines differ by that merge (up to 1.5 cm); the area differs by 0.11 m2 of 249: plane by plane against the port, in strips up to 5 mm wide along the ridge and the edges that merge moves (its ridge runs askew from x = 9.97 to 9.98), nowhere else",
        ),
        (
            "E010",
            &["K", "OS", "WS", "area"],
            "decision, as drawn: the second building fills the V notch of the main roof with two planes from walls without length whose direction is typed 77.7 degrees where 78.1 would put them on the main roof's planes along the notch. As drawn they lie 0 to 2.8 cm below those planes there: two roofs that end on one wall line, a verge of each on both sides (4 x 6.5 m). DACAD books a valley on the east side and one verge on the west",
        ),
        (
            "ZACH1",
            &["WV"],
            "decision, as C71: the porch roof ends under the front of the pointed dormer that leans outward (3.7 m of wall abutment); DACAD books the abutment under the upright front of the other dormer of this roof (2 m) and none here",
        ),
        (
            "E008",
            &["OL", "OR", "T", "WS", "WV", "c", "area"],
            "decision (MODEL-023): the upper roof starts above the soffit of the storey in an eave (2 x 24.2 m), where DACAD books no line; under the fronts of the eight dormers that stand on the break line at 13.8 the roof below ends in a wall abutment (8 x 1.6 m), where DACAD books the break line through. A drawing trick: the skirt roofs at both ends are drawn 0.5 m longer than the wall they stand against, and DACAD books that stretch twice (4 x 0.81 m of abutment, 2 x 0.81 m of each verge, 2.0 m of eave and of break line, 1.62 m2). The other 0.085 m2 of 709 lie, plane by plane against the port, in strips 2 mm wide along the break lines at 13.8 (planes at 30 and 35 degrees): the dormer fronts are drawn at y = 1.710 and 11.490, the break lines run at 1.712 and 11.488, and the own core takes both as drawn",
        ),
        (
            "3314_A",
            &["F", "OL", "P", "T", "WS"],
            "DACAD defects. The canopy of the main roof (an overhang of 4.67 m out of a notch) and the lean-to of the second building are one plane, drawn 2 mm apart in height and up to 3 mm in plan along their common edge. No line belongs there (MODEL-018: one surface); DACAD books the lean-to's verge on it (2.31 m, OL). Of the lean-to's top against the main building's wall (3.23 m, P) it books the two ends (2 x 0.54 m) and nothing between. F, T and WS differ by DACAD's point merge alone (0.7, 1.4 and 1.2 cm in sum)",
        ),
        (
            "92091101",
            &["G", "T", "WV"],
            "DACAD defect: on the back walls of three notches that a second building stands in it books an eave (4.55 m) and a wall abutment across (4.55 m) where no roof is left beside the line; the own core keeps the abutments beside the notches only; the hips differ by its point merge (2 cm)",
        ),
        (
            "R1_0077",
            &["G"],
            "decision (MODEL-019): a chimney takes a line off only where it stands on it. One side of the turned chimney runs 6 cm beside the south-east hip, along it; DACAD takes 0.62 m of that hip off, the own core none. The hip through the other chimney differs by its point merge (2.6 cm)",
        ),
        (
            "R1_0166",
            &["c"],
            "DACAD defect: the south wall's two definitions have one pitch (25 and 25 degrees), so its plane goes on without a break; DACAD books a break line of 13.05 m there, beside the real one of the north wall (57 to 33 degrees)",
        ),
        (
            "R1_0197",
            &["c"],
            "DACAD defect, as R1_0166: the north wall's two definitions have one pitch (30 and 30 degrees) and DACAD books a break line of 12.10 m where the plane goes on",
        ),
        (
            "R1_0459",
            &["F", "G", "K", "OL", "P", "T", "WS", "area"],
            "DACAD defect: the west wall of the porch has its eave 0.6 m above the others and no overhang, and the porch's east plane reaches its line 4.6 cm below that eave, so that wall has no plane (the planes would meet 4 cm outside it). DACAD starts its plane from the wall's line drawn on into the house: an eave of 0.5 m at 3.7 inside the building, a valley and a hip of 5.44 m from it across the south plane and a ridge of 0.5 m. The own core ends the porch's plane on that wall (0.55 m) and lets it go on between the two south planes, which lie 0.28 m apart in height (one has an overhang of 0.5, the other none, at one eave height), to the ridge",
        ),
        (
            "R1_0625",
            &["F"],
            "DACAD's point merge: the north side of a chimney lies 7.5 mm below the ridge; DACAD takes it for standing on the ridge and takes 0.6 m of ridge off, the own core leaves the ridge whole as drawn",
        ),
        (
            "R1_0808",
            &["G"],
            "DACAD defect: under the chimney that stands on the south-east hip it takes the stretch of the hip (0.78 m) off twice, once on each of two lines 5 cm apart; the own core takes it off once",
        ),
        (
            "R1_0888",
            &["K"],
            "DACAD defect: in the notch of the south wall, whose side walls have overhangs deeper than the notch, the valleys from the two corners of the eave lines to the break line are mirror images (0.17 m and 0.16 m by the pitches of 54 and 59 degrees); DACAD books the west one and leaves the east one out",
        ),
        (
            "R1_0114",
            &["F", "G", "K", "OL", "OR", "OS", "area"],
            "decision (MODEL-020): the dormer on the south wall rises to 6.17, over the house's ridge at 4.78. Both cores cut it against the planes it stands on carried on past the ridge; the own core also takes away the roof's lines inside the dormer (2.0 m of ridge, the tops of two hips), DACAD keeps them. A dormer end more than DRAWN_EPS above the roof under it is a verge with an upright face (OS), not a valley (MODEL-020). The south plane (27 degrees, z = 3.457 + 0.5095 y) and the north plane (z = 6.107 - 0.5095 y) meet in the ridge on y = 2.60. DACAD books the whole cut of the dormer with the south plane carried past the ridge as valley, up to the apex (3.575, 5.333, 6.174); past y = 2.48 (west, where it crosses the hip on to the west plane, and over the north plane from y = 2.65) and 2.60 (east, over the north plane) that cut lies above the roof beyond its host face, up to 6.174 - (6.107 - 0.5095 * 5.333) = 2.78 above it at the apex, so the own core books it there as OS",
        ),
        (
            "R1_0124",
            &["F", "G", "K"],
            "DACAD's point merge: the two ridges lie 2 cm apart in height and end 4 cm from each other, joined by a hip of 4 cm. DACAD has no such hip and carries both ridges on through each other, 4 and 5 cm too long",
        ),
        (
            "R1_0135",
            &["F", "G"],
            "DACAD's point merge: the ridge is 2 cm long. DACAD drops it and moves the ends of the two northern hips 7 mm to either side, so that they cross",
        ),
        (
            "R1_0254",
            &["WS", "WV"],
            "DACAD's point merge: one corner of the turned chimney lies 2 cm below the break line. DACAD puts the corner on the line and books the 4.5 cm of the break line inside the chimney as WV; the own core has the chimney's sides down to that corner in full (WS, 6.8 cm more)",
        ),
        (
            "R1_0295",
            &["F", "G", "K", "area"],
            "DACAD's point merge: the two ridges lie 1.5 cm apart in height and end 2 cm from each other. DACAD carries both on through each other (each 2.6 cm too long) and its planes overlap there; the own core joins them with the short piece of hip between their ends",
        ),
        (
            "R1_0301",
            &["G", "OL", "OR", "area"],
            "DACAD's point merge in height: the north gable's plane starts at 4.400 and the ridge of the east wing lies at 4.3925. DACAD puts both at 4.393, which moves the ends of the gable's verges by 1.2 cm in plan; the own core keeps 4.400",
        ),
        (
            "R1_0350",
            &["F", "G", "K", "OL", "OR", "T", "WS", "area"],
            "DACAD defect: its planes overlap. The eave outline is 135.87 m2 and every plane is at 21 degrees, so one layer of roof is 145.54 m2; DACAD has 150.44 m2, with a valley and a hip that are one line drawn twice 0.77 m apart beside the wall with priority. The own core parts the house's plane and the bay's plane, which are parallel and 0.30 m apart, on the eave line of that wall (verge and wall abutment) and has 145.68 m2: one layer, less the two chimneys (0.81 and 0.48 m2 in plan, 1.37 m2 on the slope), plus the lowest plane under the overhang of the bay's high side wall (MODEL-017: in plan 0.3 wide between the wall on x = 8.7 and its eave line, 4.86 long on one side and 4.56 on the other, 1.51 m2 on the slope)",
        ),
        (
            "R1_0373",
            &["WS"],
            "DACAD's point merge: one side of the turned chimney runs along the north-east hip and crosses it at a slight angle next to the ridge's end. Ridge and hip are the same in both; the chimney's sides differ by 2.6 cm in all",
        ),
        (
            "R1_0612",
            &["G", "K", "OL", "OR", "P", "T", "WS", "area"],
            "DACAD defect: its planes overlap. The eave outline is 119.40 m2 and every plane is at 37 degrees, so one layer of roof is 149.50 m2; DACAD has 157.59 m2, with a valley and a hip that are one line drawn twice 0.73 m apart at the notch whose back wall has priority and an overhang deeper than the notch. The own core has 150.64 m2: one layer and 1.13 m2 of the notch's low side plane under the back wall's overhang (a trapezoid 0.73 to 1.53 wide and 0.8 deep in plan, on the slope). It parts the two parallel planes 0.55 m apart with one straight upright face on the eave line of the notch's other side wall (x = 3.55), whose plane has no region (MODEL-017): the lower plane's edge is a verge in front of the back wall's line and an abutment behind it, and the west plane ends on the face's top (0.73 m)",
        ),
        (
            "R1_0681",
            &["WS", "area"],
            "decision (MODEL-019) and DACAD's point merge: the roof window lies partly beyond its face (0.56 m2 of it is not taken off), and the sides of the turned chimney on the ridge differ by 2.4 cm and 0.01 m2",
        ),
        (
            "R1_0745",
            &["WS", "area by the windows beyond their faces"],
            "DACAD defect: it books the 0.96 m of the valley inside the chimney as a wall abutment (WS) as well as taking it off the valley; a chimney's abutment is its sides. The window is MODEL-019",
        ),
        (
            "R1_0826",
            &["F", "G", "K", "OS", "area"],
            "decision (MODEL-020): the dormer on the south wall rises to 5.28, over the ridge at 5.12 behind it. The own core takes the ridge away inside the dormer (0.31 m), DACAD keeps it; hips and area differ by what the dormer's planes cut past the ridge (1.5 cm, 0.02 m2). A dormer end more than DRAWN_EPS above the roof under it is a verge with an upright face (OS), not a valley (MODEL-020). The south plane (43 degrees, z = 3.300 + 0.932 y) and the north plane (z = 6.999 - 0.965 y) meet in the ridge on y = 1.950 at 5.117. DACAD books the cut of the dormer with the south plane carried past the ridge as valley up to the apex (4.1, 2.121, 5.278); from x = 3.944 to 4.256 that cut lies over the north plane, up to 5.278 - (6.999 - 0.965 * 2.121) = 0.33 above it at the apex, so the own core books it there as OS",
        ),
        (
            "R2_0130",
            &["F", "G", "K", "OL", "OR", "T", "WS", "area"],
            "DACAD defect: its planes overlap beside the notch, where planes at one pitch start from eaves at several heights. The eave outline is 96.11 m2 and every plane is at 21 degrees, so one layer of roof is 102.95 m2; DACAD has 110.56 m2. The own core has one layer less the chimney (102.13 m2) and parts the parallel planes with a verge and a wall abutment on the line of the notch's side wall",
        ),
        (
            "R2_0140",
            &["WS", "area"],
            "DACAD's point merge: a turned chimney stands on the south-east hip. The hip is the same in both (4.61 m beside the chimney); the chimney's sides differ by 4.8 cm in all and the area by 0.02 m2",
        ),
        (
            "R2_0152",
            &["F", "G", "K", "OL", "OR", "T", "c", "area"],
            "DACAD defect: its roof runs away. The upper plane of the west gable starts at 5.25, above where the roof closes, and DACAD carries lines from it out to x = 59.5 m and z = 66.9 m and gives 14,591 m2 for a house of 18 by 12 m",
        ),
        (
            "R2_0250",
            &["F", "G", "K", "OL", "OR", "T", "c", "area"],
            "DACAD defect: its roof runs away. The upper plane of the west gable starts at 5.10, above where the roof closes, and DACAD carries lines from it out to z = 57.2 m and gives 17,257 m2 for a house of 15 by 6 m",
        ),
        (
            "R2_0360",
            &["G"],
            "decision (MODEL-019): a chimney takes a line off only where it stands on it. One side of the turned chimney runs 3.5 cm beside the south-west hip, along it; DACAD takes 0.82 m of that hip off, the own core none",
        ),
        (
            "R2_0411",
            &["c"],
            "DACAD defect: the south wall's upper definition has the pitch of the lower one (28 degrees), so there is no break at 4.95; DACAD books one of 9.82 m",
        ),
        (
            "R2_0527",
            &["F", "G", "K", "OL", "OR", "WH", "WS", "WV", "area"],
            "DACAD defect: its planes overlap beside the notch, where planes at one pitch start from eaves at several heights. The eave outline is 70.03 m2 and every plane is at 21 degrees, so one layer of roof is 75.01 m2; DACAD has 77.81 m2. The own core has one layer less the chimney (74.72 m2)",
        ),
        (
            "R2_0641",
            &["F", "G", "K"],
            "as drawn: the plane of the wall with the overhang (eave 2.25, 0.8 out) is 1 cm below the planes of the walls beside it in its line (eave 2.65 on the wall), so the own core has a step of 1 cm between them, which runs beside the valley for 1.8 m. DACAD's point merge in height makes them one plane",
        ),
        (
            "R2_0645",
            &["G", "OL", "OR", "area"],
            "DACAD's point merge in height, as on R1_0301: the upper planes of the two gables start within a centimetre of the ridges beside them and DACAD puts them at one height (verges 1.1 cm, hips 2.7 cm in all); the area differs by 0.12 m2, not traced further",
        ),
        (
            "R2_0653",
            &["F", "G", "K", "OL", "OR", "S", "T", "WS", "area"],
            "decision (MODEL-002): the overhangs of the notch's side walls (0.5 and 0.6 m) meet over the notch (1.1 m wide), so the eave outline has no notch and the own core roofs it over; the two south planes, 0.30 m apart in height, are parted by a verge and a wall abutment on the line where the overhangs meet. DACAD gives the side walls their planes, with two valleys that drain into a gutter 0.5 m long in a slot without width",
        ),
        (
            "R2_0053",
            &["F", "G", "K", "OL", "T", "WS", "area"],
            "decision (MODEL-002, MODEL-017): the overhangs of the notch's side walls (0.5 and 0.5 m) meet over the notch (1.0 m wide), so its back wall has no eave and no plane and the own core roofs the notch over; one side's eave is 0.45 m below the back wall's, which does not change that. DACAD gives the three walls their planes in a slot without width",
        ),
        (
            "R2_0236",
            &["F", "G", "K", "OL", "OR", "T", "WS", "c", "area"],
            "decision (MODEL-017): the bay's east wall (0.55 m) has its eave 1 m above the others; the bay's front plane has run along the whole of it at 3.87, below that eave (4.45), so the wall carries no plane and no overhang and the front plane ends over it in a verge. DACAD starts that wall's plane in mid-roof, on its wall line drawn on into the house, with no wall under it (area 227.19 against 191.73 m2)",
        ),
        (
            "R2_0613",
            &["F", "G", "K", "OL", "OR", "P", "T", "WS", "area"],
            "decision (MODEL-002, MODEL-017): the overhangs of the notch's side walls (0.5 and 0.8 m) meet over the notch (1.3 m wide), so its back wall has no eave and no plane and the own core roofs the notch over; one side's eave is 0.85 m below the back wall's. DACAD gives the three walls their planes in a slot without width, with a parapet line of 0.85 m",
        ),
        (
            "R2_0754",
            &["G"],
            "DACAD defect: under the turned chimney on the north-east hip it takes the stretch of the hip (0.48 m) off twice, on two lines 3.5 cm apart; the own core takes it off once",
        ),
        (
            "R2_0850",
            &[
                "F", "G", "K", "OL", "OR", "T", "WH", "WS", "WV", "c", "area",
            ],
            "decision (MODEL-017): the notch's west wall (0.5 m) has its eave at 3.95, 0.45 m above the walls beside it; the south plane has run along the whole of it at 3.97, below the height at which its own plane would be over it (4.42), so it carries no plane and no overhang and stands as the face between the two south planes. DACAD starts its plane in mid-roof on its wall line drawn on into the house",
        ),
        (
            "R2_0836",
            &["G", "OL", "OR", "T", "WS", "WV", "area"],
            "as drawn: the plane of the higher south wall (eave 4.30, 0.8 out) is 1 cm above the bay's south plane (eave 3.80, 1.5 out from that wall's line), so its overhang ends in a verge over the bay's roof where the bay's east plane rises through it. DACAD's point merge in height makes the two one plane and carries the bay's hip on to the wall",
        ),
        (
            "R2_0909",
            &["F", "G", "K", "OL", "OR", "T", "WS", "area"],
            "DACAD defect: its roof runs away. The upper planes of the two gables start at 5.90 and 6.45, above the ridge at 5.77, and DACAD carries lines from them out to z = 16.3 m and gives 896.5 m2 for a house of 15 by 9 m",
        ),
        (
            "R2_0937",
            &["WS", "WV"],
            "DACAD's point merge: the sides of a turned chimney differ by 4.0 cm in all and DACAD books 2.2 cm of them as WV; not traced to the corner it moves",
        ),
        (
            "R2_0958",
            &["c"],
            "DACAD defect: the south wall's upper definition has the pitch of the lower one (33 degrees), so there is no break at 4.40; DACAD books one of 9.45 m",
        ),
        (
            "S02_hip_near_pyramid_k1",
            &["F", "G", "area"],
            "DACAD defect: a hip roof of four pitches and four overhangs whose ridge is 1.7 cm long. The own core gives 60.0648 m2 for the outline however it is turned, mirrored or moved; DACAD gives 60.11, 59.91, 66.16, 44.61 and 68.54 m2 for the same roof turned, mirrored and moved by 1000 m, and a ridge of 0 or 2.9 cm",
        ),
        (
            "S02_hip_near_pyramid_k1_o1000",
            &["F", "G", "area"],
            "DACAD defect: a hip roof of four pitches and four overhangs whose ridge is 1.7 cm long. The own core gives 60.0648 m2 for the outline however it is turned, mirrored or moved; DACAD gives 60.11, 59.91, 66.16, 44.61 and 68.54 m2 for the same roof turned, mirrored and moved by 1000 m, and a ridge of 0 or 2.9 cm",
        ),
        (
            "S02_hip_near_pyramid_k3",
            &["F", "G", "area"],
            "DACAD defect: a hip roof of four pitches and four overhangs whose ridge is 1.7 cm long. The own core gives 60.0648 m2 for the outline however it is turned, mirrored or moved; DACAD gives 60.11, 59.91, 66.16, 44.61 and 68.54 m2 for the same roof turned, mirrored and moved by 1000 m, and a ridge of 0 or 2.9 cm",
        ),
        (
            "S02_hip_near_pyramid_k3_o1000",
            &["F", "G", "area"],
            "DACAD defect: a hip roof of four pitches and four overhangs whose ridge is 1.7 cm long. The own core gives 60.0648 m2 for the outline however it is turned, mirrored or moved; DACAD gives 60.11, 59.91, 66.16, 44.61 and 68.54 m2 for the same roof turned, mirrored and moved by 1000 m, and a ridge of 0 or 2.9 cm",
        ),
        (
            "S02_hip_near_pyramid_m",
            &["F", "G", "area"],
            "DACAD defect: a hip roof of four pitches and four overhangs whose ridge is 1.7 cm long. The own core gives 60.0648 m2 for the outline however it is turned, mirrored or moved; DACAD gives 60.11, 59.91, 66.16, 44.61 and 68.54 m2 for the same roof turned, mirrored and moved by 1000 m, and a ridge of 0 or 2.9 cm",
        ),
        (
            "S02_hip_near_pyramid_m_o1000",
            &["F", "G", "area"],
            "DACAD defect: a hip roof of four pitches and four overhangs whose ridge is 1.7 cm long. The own core gives 60.0648 m2 for the outline however it is turned, mirrored or moved; DACAD gives 60.11, 59.91, 66.16, 44.61 and 68.54 m2 for the same roof turned, mirrored and moved by 1000 m, and a ridge of 0 or 2.9 cm",
        ),
        (
            "S03_notch_gables_k0",
            &["K", "WS"],
            "decision (MODEL-017): the plane of the notch's north wall ends at x = 3.72 on the upright face under the edge of the west plane, which lies 0.26 to 2.3 m above it there. The two planes do not meet in that line, so it is a wall abutment on a slope and not the valley DACAD books (4.06 m, same line)",
        ),
        (
            "S03_notch_gables_k3",
            &["K", "WS"],
            "decision (MODEL-017): the plane of the notch's north wall ends at x = 3.72 on the upright face under the edge of the west plane, which lies 0.26 to 2.3 m above it there. The two planes do not meet in that line, so it is a wall abutment on a slope and not the valley DACAD books (4.06 m, same line)",
        ),
        (
            "S03_notch_gables_m",
            &["K", "WS"],
            "decision (MODEL-017): the plane of the notch's north wall ends at x = 3.72 on the upright face under the edge of the west plane, which lies 0.26 to 2.3 m above it there. The two planes do not meet in that line, so it is a wall abutment on a slope and not the valley DACAD books (4.06 m, same line)",
        ),
        (
            "S05_short_edge_overhang_o50",
            &["T", "area"],
            "DACAD defect: the eave lines of the two walls beside the short south wall (no overhangs) meet 0.47 m in front of it, before its own eave line at 0.5 m: the roof is the triangle of three planes at 30 degrees, plan 5.36 m2, 6.19 m2. DACAD runs the east eave 4 cm past that corner and back (an outline that crosses itself) and gives 6.39 m2",
        ),
        (
            "S06_notch_crossing_overhangs_x100",
            &["F", "K", "T", "WS", "area"],
            "decision (MODEL-002): the overhangs of the notch's sides (0.317 and 1.152 m) are together wider than the notch (1.227 m), so they close it and it is roofed over. DACAD draws both eaves across each other inside the notch, with a ridge and valleys between them",
        ),
        (
            "S06_notch_crossing_overhangs_x102",
            &["F", "K", "T", "WS", "area"],
            "decision (MODEL-002): the overhangs of the notch's sides (0.317 and 1.152 m) are together wider than the notch (1.227 m), so they close it and it is roofed over. DACAD draws both eaves across each other inside the notch, with a ridge and valleys between them",
        ),
        (
            "S06_notch_crossing_overhangs_x104",
            &["F", "K", "T", "WS", "area"],
            "decision (MODEL-002): the overhangs of the notch's sides (0.317 and 1.152 m) are together wider than the notch (1.227 m), so they close it and it is roofed over. DACAD draws both eaves across each other inside the notch, with a ridge and valleys between them",
        ),
        (
            "S06_notch_crossing_overhangs_x120",
            &["F", "K", "T", "WS", "area"],
            "decision (MODEL-002): the overhangs of the notch's sides (0.317 and 1.152 m) are together wider than the notch (1.227 m), so they close it and it is roofed over. DACAD draws both eaves across each other inside the notch, with a ridge and valleys between them",
        ),
        (
            "M3_0087",
            &["G", "S", "T"],
            "decision (MODEL-018): the overhang of the second building (eave 2.40 on y = 7.79, 32 degrees) rises over the first building's north eave (2.63 on y = 8.24) and meets its north plane 5 cm inside that eave, at 2.649: the gutter is there, and the eave stays under the overhang. DACAD draws the gutter on the eave line itself and no eave",
        ),
        (
            "M3_0158",
            &["G", "K", "P", "S", "T", "WH", "WS", "area"],
            "decision (MODEL-018): the first building's east plane is 3.54 high on the shared wall x = 15.26, 6 cm above the second building's eave (3.48) there, and meets that building's plane 2.6 cm on in a gutter at 3.499; the eave under it is a rear abutment on the first building's wall. DACAD ends the first plane on the wall at 3.54 as an abutment and keeps the eave; the third building's eave on the second's wall is an abutment the same way",
        ),
        (
            "M3_0238",
            &["G", "K", "S", "T", "WH", "area"],
            "decision (MODEL-018): the eave of the second building's overhang (3.39 on y = 5.95) lies 2.4 cm under the first building's north plane, inside that building; the two planes meet 1.5 cm on at 3.409 in a gutter. DACAD keeps the eave",
        ),
        (
            "M3_0313",
            &["G", "K", "S", "T", "WH", "area"],
            "decision (MODEL-018): the eave of the second building's overhang (4.41 on y = 8.50) lies 4.8 cm under the first building's north plane, inside that building; the two planes meet 3 cm on at 4.427 in a gutter. DACAD keeps the eave",
        ),
        (
            "M3_0341",
            &["G", "T", "WS", "WV", "area"],
            "DACAD defect: the first building's north overhang ends on the second building's wall y = 9.62, 0.26 m under that building's eave (a rear abutment both book). DACAD also books the eave of that overhang on y = 9.92 over the 6.55 m inside the second building, and a front abutment on the same line",
        ),
        (
            "M3_0099",
            &["G", "K", "T", "WS", "WV", "area"],
            "decision (MODEL-018): the second building stands across the first one's north wall with all eaves at 3.91, so their overhangs meet in valleys from the corners of their eaves, which run on between the two roofs. DACAD runs each overhang on to the other building's wall and books abutments there; the lines differ beyond the strip where the overhangs cross",
        ),
        (
            "M3_0178",
            &["G", "T", "WS", "area"],
            "DACAD defect: the second building's west eave (2.40 on x = -0.04) runs under the first building's higher overhang to y = 9.55, where a hip of 10 cm leads to the first building's wall at (0, 9.634, 2.437). DACAD draws the eave straight to that point, 4 cm aside and 3.7 cm higher over 6 m: an eave that is not level",
        ),
        (
            "M3_0202",
            &["G", "K", "S", "area"],
            "DACAD defect: the first building's north plane (48 degrees from 3.5 on y = 9.46) meets the second one's south hip plane (54 degrees from 2.56 on y = 3.88) on y = 6.7498 at 6.510, where that plane is 5 cm wide, 2.5 cm in plan before its tip at the ridge's end (4.755, 6.775, 6.545): a gutter of 5 cm and two hips of 5 cm. DACAD merges the tip into one line of 5.5 cm and starts the ridge 0.7 cm lower",
        ),
        (
            "M3_0286",
            &["F", "G", "WH", "WS", "WV", "area"],
            "DACAD defect: the first building's hip between its east plane (50 degrees from 2.7 on x = 9.89) and its north plane (20 degrees from 2.7 on y = 9.34) meets the second building's wall y = 4.52 at x = 9.89 - 4.82 tan 20 / tan 50 = 8.418, height 4.454. DACAD ends it at x = 8.444, 2.6 cm along the wall and 3 cm lower",
        ),
        (
            "M3_0309",
            &["G", "K", "WS", "area"],
            "DACAD defect: the first building's north plane (46 degrees from 3.42 on y = 7.34) runs up the second building's wall x = 8.93 until that one's east plane (52 degrees from 3.42 on x = 9.23) comes out over the wall at 3.42 + 0.3 tan 52 = 3.804, on y = 7.34 - 0.3 tan 52 / tan 46 = 6.969; from there the two meet in a valley. DACAD runs the abutment on to (8.918, 6.92, 3.855), 3.5 cm above the east plane",
        ),
        (
            "R1_0018",
            &["F", "G", "K", "OL", "OR", "OS", "T", "WS", "WV", "area"],
            "decision (MODEL-020): the gable dormer (49 degrees from 3.65 on y = 1, 2.15 m wide) stands over the east wing's ridge and closes with the south plane (21 degrees from 2.5 on y = -0.5) carried past the ridge on y = 5.72, 1.42 m past the wing's north eave on y = 4.3. The own core ends it at that eave with a gable; DACAD runs it on into the air to where it closes. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 21), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch. A dormer end more than DRAWN_EPS above the roof under it is a verge with an upright face (OS), not a valley (MODEL-020). The wing's south plane (z = 2.5 + tan 21 (y + 0.5)) and its north plane (eave 2.5 on y = 4.3, no overhang) meet in the ridge on y = 1.9 at 3.421, below the dormer's eave at 3.65; the dormer's cheeks reach the south plane carried past the ridge on y = 2.496. DACAD books its cut with that carried plane as valley; all of it lies over the north plane, 3.65 - (2.5 + tan 21 * 1.804) = 0.46 above it at the cheeks' feet and 1.84 above at the wing's north eave, so the own core books it as OS",
        ),
        (
            "R1_0501",
            &["F", "OL", "OR", "P", "T", "WS", "c", "area"],
            "decision (MODEL-020): the shed dormer (15 degrees from 4.45 on y = 0.5) passes over the east wing's ridge and comes down to the south plane (25 degrees from 3.5 on y = 0) carried past the ridge on y = 4.11, 6 cm past the wing's north eave on y = 4.05. The own core ends it at that eave with a gable; DACAD runs it on to where it meets the plane. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 25), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch",
        ),
        (
            "R1_0759",
            &["F", "K", "OL", "OR", "OS", "P", "T", "area"],
            "decision (MODEL-020): the gable dormer (50 degrees from 4.95 on y = 1, from x = 4.35 to 7.25) closes with the south plane (28 degrees from 3.55 on y = 0) on y = 5.88. East of the west wing (x > 5.65) the house's eave outline ends on the east wing's north eave, y = 4.75, 1.13 m before: the own core ends the dormer there with gables along that eave and along x = 5.65; DACAD runs it on over the notch to where it closes. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 28), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch. A dormer end more than DRAWN_EPS above the roof under it is a verge with an upright face (OS), not a valley (MODEL-020). The south plane (z = 3.55 + 0.5317 y) and the north plane (z = 7.679 - 0.869 y) meet in the ridge on y = 2.949 at 5.117; DACAD books the cut of the dormer with the south plane carried past the ridge as valley. From the ridge on, that cut lies over the north plane and the west wing's east plane (z = 8.637 - 0.900 x), 0.94 above at x = 6.811 and 2.95 above at (5.65, 5.547), so the own core books it as OS",
        ),
        (
            "R1_0997",
            &["G", "K", "P", "T", "WH", "WS", "WV", "c", "area"],
            "decision (MODEL-020): the shed dormer (20 degrees from 4.8 on y = 0.5, from x = 9.75 to 11.3) comes down to the south plane (24 degrees from 3.5 on y = -0.3) on y = 12.12. East of the wing's eave (x > 10.15) the house's eave outline ends on the east part's north eave, y = 7.05: the own core ends the dormer there with gables along that eave and along x = 10.15; DACAD runs it on over the notch to where it meets the plane. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 24), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch",
        ),
        (
            "R2_0243",
            &[
                "F", "G", "OL", "OR", "P", "T", "WH", "WS", "WV", "c", "area",
            ],
            "decision (MODEL-020): the shed dormer (16 degrees from 5.35 on y = 1) passes over the ridge and comes down to the south plane (22 degrees from 3.9 on y = -0.3) carried past the ridge on y = 8.89, 0.24 m past the north eave on y = 8.65. The own core ends it at that eave with a gable; DACAD runs it on to where it meets the plane, in a break. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 22), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch",
        ),
        (
            "R2_0758",
            &["F", "G", "K", "OL", "OR", "P", "T", "WH", "WS", "c", "area"],
            "decision (MODEL-020): the shed dormer (19 degrees from 4.9 on y = 1, from x = 5.45 to 8.0) comes down to the south plane (21 degrees from 3.65 on y = -0.8) only on y = 15.14. The own core ends it on the house's eave outline, with gables along the north eave y = 5.7 west of the wing (x < 6.85), along the wing's west wall and along the wing's north eave y = 10.75; DACAD runs it on, past the house into the air, to where it meets the plane. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 21), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch",
        ),
        (
            "R2_0972",
            &["F", "K", "P", "T", "WH", "WS", "c", "area"],
            "decision (MODEL-020): the shed dormer (14 degrees from 3.95 on y = 0.5, from x = 4.8 to 7.65) comes down to the south plane (21 degrees from 2.55 on y = -0.3) on y = 8.62. East of the west wing's eave (x > 4.9) the house's eave outline ends on the eave of the notch between the wings, y = 6.25: the own core ends the dormer there with gables along that eave and along x = 4.9; DACAD runs it on over the notch to where it meets the plane. The area: DACAD's is the house's roof plus the dormer's faces run on to where they meet the host plane, less the dormer's whole plan at the host's pitch (/ cos 21), wherever that plan lies, over other faces and in the air; the own core's is the faces it keeps, each losing what the dormer covers of it at its own pitch",
        ),
    ];
    let (mut same, mut differ, mut total) = (0, Vec::new(), 0);
    let (mut merged, mut listed) = (Vec::new(), Vec::new());
    let mut refused: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut stopped = Vec::new();
    let (mut windows, mut dormers, mut crossing, mut abutting, mut open) = (0, 0, 0, 0, 0);
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        for (name, case) in read_fixtures(std::path::Path::new(dir)) {
            total += 1;
            let (n, c) = (name.clone(), case.clone());
            match std::panic::catch_unwind(move || own_figures_against_dacad(&n, &c)) {
                Ok(Ok((codes, _))) if codes.is_empty() => same += 1,
                Ok(Ok((codes, _)))
                    if LISTED
                        .iter()
                        .any(|l| l.0 == name && l.1.iter().eq(codes.iter())) =>
                {
                    let why = LISTED.iter().find(|l| l.0 == name).map_or("", |l| l.2);
                    listed.push(format!("{name}: {codes:?}: {why}"))
                }
                Ok(Ok((codes, _))) if codes.iter().all(|c| c == WINDOW) => windows += 1,

                Ok(Ok((codes, worst))) if worst <= MERGE_TOL => merged.push(format!(
                    "{name}: {codes:?} by up to {:.1} cm",
                    worst * 100.0
                )),
                Ok(Ok((codes, worst))) if same_lines(&name, &case, &codes) => merged.push(format!(
                    "{name}: {codes:?} by up to {:.1} cm, every line within 3 cm of the other's",
                    worst * 100.0
                )),
                Ok(Ok((codes, _))) if only_within_dormers(&name, &case, &codes) => dormers += 1,
                Ok(Ok((codes, _))) if only_where_buildings_meet(&name, &case, &codes).is_some() => {
                    match only_where_buildings_meet(&name, &case, &codes) {
                        Some(true) => crossing += 1,
                        _ => abutting += 1,
                    }
                }
                Ok(Ok((codes, _))) if left_open(&name, &case, &codes) => open += 1,
                Ok(Ok((codes, _))) => differ.push(format!("{name}: {codes:?}")),
                Ok(Err(OwnError::NotCovered(what))) => refused.entry(what).or_default().push(name),
                Ok(Err(e)) => stopped.push(format!("{name}: {e}")),
                Err(_) => stopped.push(format!("{name}: panic")),
            }
        }
    }
    println!(
        "own core on {total} roofs: {same} the same, {windows} differ in area by the windows beyond their faces (MODEL-019), {dormers} differ by lines within a dormer's width (MODEL-020), {crossing} differ by lines where the overhangs of two buildings cross and {abutting} by how a level line on another building's wall is booked (MODEL-018), {open} have no closed roof from DACAD to compare with (its join leaves an oblique edge open), {} the same to DACAD's point merge, {} differ as listed, {} differ, {} refused by name, {} stopped",
        merged.len(),
        listed.len(),
        differ.len(),
        refused.values().map(Vec::len).sum::<usize>(),
        stopped.len()
    );
    for m in &merged {
        println!("  merge    {m}");
    }
    for l in &listed {
        println!("  listed   {l}");
    }
    for d in &differ {
        println!("  differs  {d}");
    }
    for (what, names) in &refused {
        println!("  refused  {what}: {}", names.join(", "));
    }
    for s in &stopped {
        println!("  stopped  {s}");
    }
    assert!(stopped.is_empty(), "{}", stopped.join("\n"));
}

/// How long the own core takes against the port on the roofs both
/// calculate: the fixture cases, and the roofs of `TECTORA_OWN_ROOFS` when
/// set. A measurement, not a check: run it by hand in a release build,
/// `cargo test --release -p tectora-core --test dacad_cases own_core_speed -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, run by hand in a release build"]
fn own_core_speed_against_the_port() {
    const RUNS: u32 = 5;
    let mut cases = fixtures();
    if let Ok(dirs) = std::env::var("TECTORA_OWN_ROOFS") {
        for dir in dirs.split(':').filter(|d| !d.is_empty()) {
            cases.extend(read_fixtures(std::path::Path::new(dir)));
        }
    }
    let (mut port_all, mut own_all, mut both) = (0.0f64, 0.0f64, 0);
    let mut rows = Vec::new();
    for (name, case) in cases {
        let mut project = project(&name, &case);
        for part in &mut project.parts {
            part.normalize_ccw();
        }
        let (p, q) = (project.clone(), project.clone());
        let Ok(own_ok) =
            std::panic::catch_unwind(move || tectora_core::own::generate_project(&p).is_ok())
        else {
            continue;
        };
        if !own_ok || std::panic::catch_unwind(move || generate_project(&q)).is_err() {
            continue;
        }
        let time = |f: &dyn Fn()| {
            let t = std::time::Instant::now();
            for _ in 0..RUNS {
                f();
            }
            t.elapsed().as_secs_f64() * 1e3 / f64::from(RUNS)
        };
        let port = time(&|| {
            let _ = generate_project(&project);
        });
        let own = time(&|| {
            let _ = tectora_core::own::generate_project(&project);
        });
        port_all += port;
        own_all += own;
        both += 1;
        rows.push((own / port.max(1e-9), name, port, own));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "own core against the port on {both} roofs, ms per roof: port {port_all:.1} in all, own {own_all:.1} in all"
    );
    for (ratio, name, port, own) in rows.iter().take(10) {
        println!(
            "  slowest against the port  {name}: port {port:.2} ms, own {own:.2} ms ({ratio:.1}x)"
        );
    }
    for (ratio, name, port, own) in rows.iter().rev().take(5) {
        println!(
            "  fastest against the port  {name}: port {port:.2} ms, own {own:.2} ms ({ratio:.2}x)"
        );
    }
    rows.sort_by(|a, b| (b.3 - b.2).total_cmp(&(a.3 - a.2)));
    for (ratio, name, port, own) in rows.iter().take(10) {
        println!(
            "  most time lost to the port  {name}: port {port:.2} ms, own {own:.2} ms ({ratio:.1}x)"
        );
    }
}

/// The two engines through the whole pipeline
/// (`calc::generate_project_with`, plan `own-core-switch` step 5, gaps 9
/// and 10): every fixture case, the multi-roof cases, the check fixtures,
/// the edit fixture job, every built-in example and the roofs of
/// `TECTORA_OWN_ROOFS` when set (directories separated by `:`). A survey,
/// not a gate: it prints how many jobs the own core calculates and why it
/// hands the others to the port, every warning kind that is on an own roof
/// and not (as often) on the port's roof of the same job, and the time
/// each engine takes; it fails only when either engine panics. Run it in a
/// release build:
/// `cargo test --release -p tectora-core --test dacad_cases engine_survey -- --ignored --nocapture`.
#[test]
#[ignore = "a survey and a measurement, run by hand in a release build"]
fn engine_survey_through_the_pipeline() {
    use std::time::Instant;
    use tectora_core::calc::{Engine, generate_project_with};
    use tectora_core::check::job_warnings;
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut jobs: Vec<(String, Project)> = Vec::new();
    for sub in ["dacad_cases", "multiroof"] {
        for (name, case) in fixtures_in(sub) {
            let p = project(&name, &case);
            jobs.push((format!("{sub}/{name}"), p));
        }
    }
    for (sub, ext) in [("check", "json"), ("edit", "tectora")] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(fixture_dir.join(sub))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == ext))
            .collect();
        files.sort();
        for f in files {
            let Ok(p) = Project::from_json(&std::fs::read_to_string(&f).unwrap()) else {
                continue;
            };
            let name = f.file_stem().unwrap().to_string_lossy().into_owned();
            jobs.push((format!("{sub}/{name}"), p));
        }
    }
    for ex in tectora_core::examples::EXAMPLES {
        jobs.push((format!("example/{}", ex.id), ex.project()));
    }
    if let Ok(dirs) = std::env::var("TECTORA_OWN_ROOFS") {
        for (i, dir) in dirs.split(':').filter(|d| !d.is_empty()).enumerate() {
            // A set by its folder and its place in the list (two sets can
            // end in the same folder name).
            let last = dir.trim_end_matches('/').rsplit('/').next().unwrap_or(dir);
            let set = format!("{last}#{}", i + 1);
            println!("set {set}: {dir}");
            for (name, case) in read_fixtures(std::path::Path::new(dir)) {
                let p = project(&name, &case);
                jobs.push((format!("{set}/{name}"), p));
            }
        }
    }
    let counts = |geos: &[tectora_core::result::RoofGeometry], p: &Project| {
        let mut c: BTreeMap<String, usize> = BTreeMap::new();
        for w in geos
            .iter()
            .flat_map(|g| g.warnings.iter())
            .chain(job_warnings(p, geos).iter())
        {
            *c.entry(format!("{:?}", w.kind)).or_default() += 1;
        }
        c
    };
    let (mut t_port, mut t_own, mut t_both_own) = (0.0f64, 0.0f64, 0.0f64);
    let mut t_both_port = 0.0f64;
    let (mut own_all, mut fell_back, mut mixed, mut flat) = (0, 0, 0, 0);
    let mut why: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut only_own: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut only_port: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut structure: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut panics = Vec::new();
    let mut slow: Vec<(f64, String, f64, f64)> = Vec::new();
    for (name, p) in &jobs {
        let run = |engine: Engine| {
            let q = p.clone();
            let t = Instant::now();
            let r = std::panic::catch_unwind(move || generate_project_with(&q, engine));
            (r, t.elapsed().as_secs_f64() * 1e3)
        };
        let (port, tp) = run(Engine::Port);
        let (own, to) = run(Engine::Own);
        let (Ok(port), Ok(own)) = (port, own) else {
            panics.push(name.clone());
            continue;
        };
        t_port += tp;
        t_own += to;
        if p.flat_roof {
            flat += 1;
            continue;
        }
        let by_own = own
            .iter()
            .filter(|g| g.calculated_by == Engine::Own)
            .count();
        if by_own == own.len() && !own.is_empty() {
            own_all += 1;
            t_both_own += to;
            t_both_port += tp;
            slow.push((to - tp, name.clone(), tp, to));
        } else if by_own == 0 {
            fell_back += 1;
            let q = p.clone();
            let reason = match std::panic::catch_unwind(move || {
                tectora_core::own::generate_project(&q).map(|_| ())
            }) {
                Ok(Ok(())) => "own core gives a roof alone, not in the pipeline".to_string(),
                Ok(Err(OwnError::NotCovered(what))) => format!("NotCovered: {what}"),
                Ok(Err(OwnError::Roof(e))) => {
                    let s = format!("{e:?}");
                    format!("Roof: {}", s.split(['(', ' ', '{']).next().unwrap_or(&s))
                }
                Err(_) => "own core panics alone".to_string(),
            };
            why.entry(reason).or_default().push(name.clone());
        } else {
            mixed += 1;
        }
        if by_own == 0 {
            continue;
        }
        // The result's structure against the port's (MODEL-025): faces per
        // wall, gable area, joins, dormer footprints.
        if by_own == own.len() && port.iter().all(|g| g.error.is_none()) {
            let per_wall = |geos: &[tectora_core::result::RoofGeometry]| {
                let mut m: BTreeMap<(usize, usize), usize> = BTreeMap::new();
                for (k, g) in geos.iter().enumerate() {
                    // A face without an outline (the port's) is none.
                    for f in g.faces.iter().filter(|f| f.polygon.len() >= 3) {
                        *m.entry((k, f.edge)).or_default() += 1;
                    }
                }
                m
            };
            let gables = |geos: &[tectora_core::result::RoofGeometry]| -> f64 {
                geos.iter()
                    .flat_map(|g| &g.gables)
                    .map(|q| {
                        let n = q.len();
                        let mut c = [0.0f64; 3];
                        for i in 0..n {
                            let (a, b) = (q[i], q[(i + 1) % n]);
                            c[0] += a[1] * b[2] - a[2] * b[1];
                            c[1] += a[2] * b[0] - a[0] * b[2];
                            c[2] += a[0] * b[1] - a[1] * b[0];
                        }
                        0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
                    })
                    .sum()
            };
            let joins = |geos: &[tectora_core::result::RoofGeometry]| {
                geos.iter()
                    .map(|g| g.joined_with.clone())
                    .collect::<Vec<_>>()
            };
            let feet = |geos: &[tectora_core::result::RoofGeometry]| {
                geos.iter().map(|g| g.footprints.len()).sum::<usize>()
            };
            for (what, differs) in [
                ("faces per wall", per_wall(&own) != per_wall(&port)),
                ("gable area", (gables(&own) - gables(&port)).abs() > 0.01),
                ("joined_with", joins(&own) != joins(&port)),
                ("number of dormer footprints", feet(&own) != feet(&port)),
            ] {
                if differs {
                    structure.entry(what).or_default().push(name.clone());
                }
            }
        }
        let (cp, co) = (counts(&port, p), counts(&own, p));
        for (k, &n) in &co {
            if n > cp.get(k).copied().unwrap_or(0) {
                let e = only_own.entry(k.clone()).or_default();
                e.0 += 1;
                e.1.push(name.clone());
            }
        }
        for (k, &n) in &cp {
            if n > co.get(k).copied().unwrap_or(0) {
                let e = only_port.entry(k.clone()).or_default();
                e.0 += 1;
                e.1.push(name.clone());
            }
        }
    }
    println!(
        "engine survey on {} jobs: own core calculates {own_all}, hands {fell_back} to the port, {mixed} mixed, {flat} flat roofs (own calculation), {} panics",
        jobs.len(),
        panics.len()
    );
    for (reason, names) in &why {
        let ex: Vec<_> = names.iter().take(3).cloned().collect();
        println!(
            "  falls back  {reason}: {} ({})",
            names.len(),
            ex.join(", ")
        );
    }
    for (kind, (n, names)) in &only_own {
        let ex: Vec<_> = names.iter().take(3).cloned().collect();
        println!("  own only    {kind}: {n} jobs ({})", ex.join(", "));
    }
    for (kind, (n, names)) in &only_port {
        let ex: Vec<_> = names.iter().take(3).cloned().collect();
        println!("  port only   {kind}: {n} jobs ({})", ex.join(", "));
    }
    for (what, names) in &structure {
        let ex: Vec<_> = names.iter().take(3).cloned().collect();
        println!(
            "  structure   {what} differs from the port's: {} jobs ({})",
            names.len(),
            ex.join(", ")
        );
    }
    println!(
        "  time through the pipeline, ms: all jobs port {t_port:.1}, own {t_own:.1} ({:.2}x); jobs the own core calculates port {t_both_port:.1}, own {t_both_own:.1} ({:.2}x)",
        t_own / t_port.max(1e-9),
        t_both_own / t_both_port.max(1e-9)
    );
    slow.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, name, tp, to) in slow.iter().take(10) {
        println!("  most time lost  {name}: port {tp:.2} ms, own {to:.2} ms");
    }
    for name in &panics {
        println!("  panics      {name}");
    }
    assert!(panics.is_empty(), "{}", panics.join("\n"));
}
