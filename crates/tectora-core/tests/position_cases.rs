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
    // The repaired piece is booked at its outline's area.
    for f in house.faces.iter().filter(|f| f.edge == 2) {
        let own = support::norm(support::area_vector(&f.polygon));
        assert!(
            (own - f.area).abs() < 0.02,
            "repaired face: booked {} against its polygon's {own}",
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
    assert!(
        house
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
