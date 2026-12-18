//! Shared helpers of the analytic and invariant tests: building roofs,
//! collecting mismatches and the structural checks every roof must pass.
//! The submodules hold the helpers of one subject's tests.
#![allow(dead_code)]

pub mod buildings;
pub mod tower;
pub mod wings;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use tectora_core::calc::{Engine, generate_project_with};
use tectora_core::check::WarningKind;
use tectora_core::geom::Point2;
use tectora_core::roof::RoofGeometry;
use tectora_core::{EdgeDef, Project, RoofPart};

// ---------------------------------------------------------------- building

pub fn edge(x: f64, y: f64, pitch_deg: f64, eave_height: f64, overhang: f64) -> EdgeDef {
    EdgeDef {
        start: Point2::new(x, y),
        pitch_deg,
        eave_height,
        overhang,
        half_hip: None,
        breaks: Vec::new(),
        priority: 0,
        direction_rad: None,
        clad: false,
        source: None,
        material: tectora_core::model::DEFAULT_MATERIAL,
    }
}

pub fn project(edges: Vec<EdgeDef>) -> Project {
    let mut p = Project::new("analytic");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges,
    });
    p
}

/// Rectangle `w × d`, edges bottom, right, top, left (counter-clockwise),
/// each edge given as `(pitch, eave height, overhang)`.
pub fn rect(w: f64, d: f64, defs: [(f64, f64, f64); 4]) -> Project {
    let corners = [(0.0, 0.0), (w, 0.0), (w, d), (0.0, d)];
    project(
        corners
            .iter()
            .zip(defs)
            .map(|(&(x, y), (p, h, o))| edge(x, y, p, h, o))
            .collect(),
    )
}

/// A polygon with one definition on every edge.
pub fn uniform(pts: &[(f64, f64)], pitch: f64, eave: f64, ov: f64) -> Project {
    project(
        pts.iter()
            .map(|&(x, y)| edge(x, y, pitch, eave, ov))
            .collect(),
    )
}

pub fn tan(deg: f64) -> f64 {
    deg.to_radians().tan()
}

pub fn cos(deg: f64) -> f64 {
    deg.to_radians().cos()
}

/// Length of a line of plan length `l` rising `h`.
pub fn slant(l: f64, h: f64) -> f64 {
    l.hypot(h)
}

// ---------------------------------------------------------------- results

pub struct Roof {
    pub geos: Vec<RoofGeometry>,
    pub lines: BTreeMap<String, f64>,
    pub area: f64,
}

impl Roof {
    pub fn line(&self, code: &str) -> f64 {
        self.lines.get(code).copied().unwrap_or(0.0)
    }

    pub fn faces(&self) -> impl Iterator<Item = &tectora_core::roof::RoofFace> {
        self.geos.iter().flat_map(|g| &g.faces)
    }

    pub fn max_z(&self) -> f64 {
        self.faces()
            .flat_map(|f| &f.polygon)
            .map(|v| v[2])
            .fold(f64::MIN, f64::max)
    }
}

// ---------------------------------------------------------------- engine

thread_local! {
    /// The roof core this thread's calculations of these helpers run by
    /// (plan `own-core-switch` step 5): the port unless a test says
    /// otherwise through [`by_engine`].
    static ENGINE: std::cell::Cell<Engine> = const { std::cell::Cell::new(Engine::Port) };
    /// How many calculations on this thread the own core gave a roof for.
    static BY_OWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The roof core [`generate_project`] and [`calc`] calculate by on this
/// thread.
pub fn engine() -> Engine {
    ENGINE.with(std::cell::Cell::get)
}

/// Runs `test` with every calculation of these helpers by `engine`, and
/// puts the port back afterwards, also when `test` fails. By the own core
/// at least one of its calculations must have been the own core's, so a
/// test that only ever falls back to the port does not pass for one of
/// the own core.
pub fn by_engine(engine: Engine, test: impl FnOnce()) {
    struct Back(Engine);
    impl Drop for Back {
        fn drop(&mut self) {
            ENGINE.with(|e| e.set(self.0));
        }
    }
    let _back = Back(ENGINE.with(|e| e.replace(engine)));
    let before = BY_OWN.with(std::cell::Cell::get);
    test();
    if engine == Engine::Own {
        assert!(
            BY_OWN.with(std::cell::Cell::get) > before,
            "no calculation of this test was the own core's"
        );
    }
}

/// The calculation of a job (`calc::generate_project_with`) by the roof
/// core of this thread ([`engine`]): the port's, which is
/// `openings::generate_project`, unless the test runs by the own core.
pub fn generate_project(p: &Project) -> Vec<RoofGeometry> {
    let geos = generate_project_with(p, engine());
    if geos.iter().any(|g| g.calculated_by == Engine::Own) {
        BY_OWN.with(|n| n.set(n.get() + 1));
    }
    geos
}

/// The tests of a suite once more by Tectora's own core (plan
/// `own-core-switch` step 5): each `name` (a test of the suite, or
/// `name = path` for one in a module) becomes a test of the module
/// `by_the_own_core` that runs it with [`by_engine`]`(Engine::Own, ..)`.
/// A test of the suite that is not run this way is listed with its reason
/// in the suite's `NOT_BY_THE_OWN_CORE`, which
/// [`every_test_runs_by_both_cores_or_says_why`] checks.
#[macro_export]
macro_rules! by_the_own_core {
    ($($name:ident $(= $path:path)?),* $(,)?) => {
        mod by_the_own_core {
            /// The tests run by the own core.
            pub const RUN: &[&str] = &[$($crate::by_the_own_core!(@name $name $(= $path)?)),*];
            $(
                #[test]
                fn $name() {
                    $crate::support::by_engine(
                        tectora_core::calc::Engine::Own,
                        $crate::by_the_own_core!(@path $name $(= $path)?),
                    );
                }
            )*
        }
    };
    (@path $name:ident = $path:path) => { $path };
    (@name $name:ident = $path:path) => { stringify!($path) };
    (@name $name:ident) => { stringify!($name) };
    (@path $name:ident) => { super::$name };
}

/// The names of the tests a suite's source declares: `#[test]` functions
/// and the functions of its `proptest!` blocks (they take `x in ..`).
pub fn test_names(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let name_of = |line: &str| {
        let t = line.trim_start();
        let rest = t.strip_prefix("fn ")?;
        let end = rest.find('(')?;
        Some(rest[..end].trim().to_string())
    };
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t == "#[test]" {
            if let Some(n) = lines[i + 1..].iter().take(4).find_map(|l| name_of(l)) {
                out.push(n);
            }
        } else if let Some(n) = name_of(line) {
            // A proptest function: its first argument is `x in strategy`.
            let args = t.split_once('(').map(|x| x.1).unwrap_or("");
            let next = lines.get(i + 1).map(|l| l.trim()).unwrap_or("");
            if args.contains(" in ") || (args.is_empty() && next.contains(" in ")) {
                out.push(n);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Every test of a suite (`source`) runs by the own core too (`run`, the
/// names given to [`by_the_own_core!`]) or is listed in `not` with its
/// reason, no name is in both, and every name is a test of the suite. A
/// test of a module a macro makes once per generator is named by its path
/// (`level_eaves::mirror_swaps_verge_sides`); the source has it by its
/// last part.
pub fn every_test_runs_by_both_cores_or_says_why(source: &str, run: &[&str], not: &[(&str, &str)]) {
    let all = test_names(source);
    let path = |n: &str| {
        n.split("::")
            .map(str::trim)
            .filter(|p| *p != "super")
            .collect::<Vec<_>>()
            .join("::")
    };
    let last = |n: &str| n.rsplit("::").next().unwrap_or(n).trim().to_string();
    let run: Vec<String> = run.iter().map(|n| path(n)).collect();
    let not: Vec<(String, &str)> = not.iter().map(|(n, w)| (path(n), *w)).collect();
    let mut errors = Vec::new();
    for n in &all {
        if !run
            .iter()
            .chain(not.iter().map(|(m, _)| m))
            .any(|m| last(m) == *n)
        {
            errors.push(format!(
                "{n}: neither run by the own core nor listed with its reason"
            ));
        }
    }
    for (n, why) in &not {
        if run.iter().any(|m| {
            m.trim_start_matches("call::") == n.as_str() || path(&m.replace("::call::", "::")) == *n
        }) {
            errors.push(format!("{n}: run by the own core and listed as not"));
        }
        if why.trim().is_empty() {
            errors.push(format!("{n}: no reason given"));
        }
    }
    for n in run.iter().chain(not.iter().map(|(n, _)| n)) {
        if !all.iter().any(|m| *m == last(n)) {
            errors.push(format!("{n}: no such test in the suite"));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

pub fn calc(p: &Project) -> Roof {
    let geos = generate_project(p);
    let mut lines: BTreeMap<String, f64> = BTreeMap::new();
    for l in geos.iter().flat_map(|g| &g.lines) {
        *lines.entry(l.dacad_code().to_string()).or_default() += l.length();
    }
    for (code, len) in geos.iter().flat_map(|g| &g.minus_lines) {
        *lines.entry(code.clone()).or_default() -= len;
    }
    lines.retain(|_, v| v.abs() > 1e-9);
    let area = geos
        .iter()
        .map(|g| g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area)
        .sum();
    Roof { geos, lines, area }
}

/// The pitch of a gable wall.
pub const G: f64 = 90.0;

/// The kinds of the warnings on building `part`.
pub fn kinds(roof: &Roof, part: usize) -> Vec<WarningKind> {
    roof.geos[part].warnings.iter().map(|w| w.kind).collect()
}

/// Collects mismatches of one grid so a failing test reports all of them.
#[derive(Default)]
pub struct Report {
    pub cases: usize,
    pub failures: Vec<String>,
}

impl Report {
    pub fn case(&mut self) -> Case<'_> {
        self.cases += 1;
        Case {
            report: self,
            errors: String::new(),
        }
    }

    pub fn finish(self, name: &str) {
        eprintln!(
            "{name}: {} cases, {} failing",
            self.cases,
            self.failures.len()
        );
        assert!(
            self.failures.is_empty(),
            "{name}: {} of {} cases failed:\n{}",
            self.failures.len(),
            self.cases,
            self.failures
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

pub struct Case<'a> {
    report: &'a mut Report,
    errors: String,
}

/// Lengths: 1 mm plus float32 noise. The engine works in float32 like
/// DACAD's core (about 1e-7 relative per operation).
pub fn tol(want: f64) -> f64 {
    1e-3 + 2e-5 * want.abs()
}

impl Case<'_> {
    pub fn eq(&mut self, what: &str, got: f64, want: f64) {
        self.eq_tol(what, got, want, tol(want));
    }

    /// `got` within `tol` of `want`; NaN never is.
    pub fn eq_tol(&mut self, what: &str, got: f64, want: f64, tol: f64) {
        let off = (got - want).abs();
        if off.is_nan() || off > tol {
            let _ = write!(self.errors, " {what}={got:.5} want {want:.5};");
        }
    }

    pub fn ok(&mut self, what: &str, cond: bool) {
        if !cond {
            let _ = write!(self.errors, " {what};");
        }
    }

    /// Lines of a code the roof must not have (pieces under a millimetre
    /// are DACAD's own rounding remainders).
    pub fn none(&mut self, roof: &Roof, codes: &[&str]) {
        for c in codes {
            let l = roof.line(c);
            if l.abs() > 1e-3 {
                let _ = write!(self.errors, " unexpected {c}={l:.5};");
            }
        }
    }

    pub fn only(&mut self, roof: &Roof, codes: &[&str]) {
        for (c, l) in &roof.lines {
            if !codes.contains(&c.as_str()) && l.abs() > 1e-3 {
                let _ = write!(self.errors, " unexpected {c}={l:.5};");
            }
        }
    }

    /// No mismatch so far.
    pub fn clean(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn done(self, label: String) {
        if let Some(e) = self.errors.strip_prefix(' ') {
            self.report.failures.push(format!("{label}: {e}"));
        }
    }
}

// ---------------------------------------------------------------- structure

pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Area vector of a 3D polygon (Newell): its length is the area.
pub fn area_vector(poly: &[[f64; 3]]) -> [f64; 3] {
    let n = poly.len();
    let mut s = [0.0; 3];
    for i in 0..n {
        let c = cross(poly[i], poly[(i + 1) % n]);
        s = [s[0] + c[0], s[1] + c[1], s[2] + c[2]];
    }
    [s[0] / 2.0, s[1] / 2.0, s[2] / 2.0]
}

/// Distance of `p` from segment `ab` in 3D and the position along it.
pub fn seg_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> (f64, f64) {
    let ab = sub(b, a);
    let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if l2 == 0.0 {
        return (norm(sub(p, a)), 0.0);
    }
    let ap = sub(p, a);
    let t = ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / l2).clamp(0.0, 1.0);
    let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
    (norm(sub(p, q)), t)
}

/// Line codes that separate two roof faces; all others bound one face.
pub const INNER: [&str; 4] = ["F", "G", "K", "c"];

/// How closely a roof must follow its own geometry.
#[derive(Clone, Copy, PartialEq)]
pub enum Fit {
    /// Closed-form roofs: everything to a millimetre.
    Exact,
    /// Random roofs: DACAD's core merges points within 2 cm (POINT_EPS),
    /// takes events within 1 cm of height as one sweep level, and takes a
    /// face's area from its own edge list rather than from the merged
    /// corners. Lines may then end up to 2.5 cm from a face corner and a
    /// face's area may differ from its polygon by a sliver along its
    /// outline. The polygons themselves stay exact (checked elsewhere).
    Dacad,
    /// As `Dacad`, for roofs with eaves at different heights: a higher
    /// roof's overhang lies over a lower roof (a wing whose eave is lower
    /// than the house's runs on under the house's eave), so the faces may
    /// cover the eave outline more than once there (up to `OVER_COVER`).
    /// They must still cover all of it. Notices do not count as warnings.
    DacadSteps,
    /// As `DacadSteps`, for roofs joined from several buildings by the
    /// Modellverschnitt: it snaps corners to float32 grid points of the
    /// joined model, which leaves faces up to a few millimetres out of
    /// their plane (pitch up to 0.1° off on a 3 m wing; the same join
    /// of two buildings drawn by hand gives the same faces).
    DacadJoined,
}

/// The most of the eave outline's plan area the faces of a roof with eaves
/// at different heights may cover, as a share of it.
pub const OVER_COVER: f64 = 1.03;

/// Structural checks every roof without openings must pass:
///
/// 1. every face is planar and sloped at the pitch it reports,
/// 2. its area equals the area of its 3D polygon,
/// 3. the faces' plan areas add up to `plan` (they tile the eave outline
///    without gaps or overlaps, given that every face lies inside it),
/// 4. every face side lies on a roof line and every roof line on a face
///    side,
/// 5. without gables, the face sides add up to twice the inner lines
///    (ridge, hip, valley, break: two faces each) plus the outer ones
///    (eave, verge, wall: one face each). A gable rising above a lower
///    face makes a valley against the gable wall, which has no face.
pub fn check_structure(c: &mut Case<'_>, roof: &Roof, plan: f64) {
    check_structure_fit(c, roof, plan, Fit::Exact);
}

pub fn check_structure_fit(c: &mut Case<'_>, roof: &Roof, plan: f64, fit: Fit) {
    let (near, sliver) = match fit {
        Fit::Exact => (2e-3, 0.0),
        Fit::Dacad | Fit::DacadSteps | Fit::DacadJoined => (0.025, 0.02),
    };
    // A sound roof gets no plausibility warning (tectora_core::check).
    // `PlaneOverWall` is a hint about the input on a roof that is the
    // standard result, and never counts. The notices of a roof Tectora
    // calculated where the standard calculation stops (planes joined, a
    // wing against the house) count for the closed-form and level fits,
    // whose roofs are all standard results; only the two fits of roofs
    // with eaves at different heights let them pass.
    let stepped = matches!(fit, Fit::DacadSteps | Fit::DacadJoined);
    for g in &roof.geos {
        let warnings: Vec<_> = g
            .warnings
            .iter()
            .filter(|w| {
                let hint = w.kind == tectora_core::check::WarningKind::PlaneOverWall;
                !(hint || (stepped && w.kind.is_notice()))
            })
            .collect();
        c.ok(
            &format!("plausibility warnings {warnings:?}"),
            warnings.is_empty(),
        );
    }
    let mut plan_sum = 0.0;
    let mut sides = 0.0;
    let mut segs: Vec<([f64; 3], [f64; 3])> = Vec::new();
    let lines: Vec<_> = roof.geos.iter().flat_map(|g| &g.lines).collect();
    let along = |a: [f64; 3], b: [f64; 3], p: [f64; 3], q: [f64; 3]| {
        // Segment pq runs along segment ab: its midpoint is on ab and the
        // two are parallel.
        let len = norm(sub(q, p));
        let m = [
            (p[0] + q[0]) / 2.0,
            (p[1] + q[1]) / 2.0,
            (p[2] + q[2]) / 2.0,
        ];
        len > 0.0
            && seg_dist(m, a, b).0 < near
            && norm(cross(sub(b, a), sub(q, p))) <= near * norm(sub(b, a))
    };
    for f in roof.faces() {
        let av = area_vector(&f.polygon);
        let a3 = norm(av);
        let n = f.polygon.len();
        let perim: f64 = (0..n)
            .map(|i| norm(sub(f.polygon[(i + 1) % n], f.polygon[i])))
            .sum();
        c.eq_tol(
            &format!("face {} area vs polygon", f.edge),
            f.area + f.deducted,
            a3,
            1e-4 * a3 + 5e-4 + sliver * perim,
        );
        // Faces come in either orientation, like DACAD's SO2 faces.
        plan_sum += av[2].abs();
        if a3 > 1e-6 {
            let pitch = (av[2].abs() / a3).clamp(-1.0, 1.0).acos().to_degrees();
            let (pitch_tol, planar_tol) = if fit == Fit::DacadJoined {
                (0.1, 3e-3)
            } else {
                (0.01, 1e-3)
            };
            c.eq_tol("face pitch", pitch, f.pitch_deg, pitch_tol);
            let nrm = [av[0] / a3, av[1] / a3, av[2] / a3];
            let o = f.polygon[0];
            let off = f
                .polygon
                .iter()
                .map(|v| {
                    let d = sub(*v, o);
                    (d[0] * nrm[0] + d[1] * nrm[1] + d[2] * nrm[2]).abs()
                })
                .fold(0.0, f64::max);
            c.ok(
                &format!("face {} not planar ({off:.2e} m)", f.edge),
                off < planar_tol,
            );
        }
        for i in 0..n {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % n]);
            let len = norm(sub(b, a));
            if len < 1e-4 {
                continue;
            }
            sides += len;
            segs.push((a, b));
            let covered = lines.iter().any(|l| along(l.a, l.b, a, b));
            c.ok(
                &format!("face {} side {a:?}-{b:?} has no line", f.edge),
                len < near || covered,
            );
        }
    }
    for l in &lines {
        let len = l.length();
        let covered = len < near
            || segs
                .iter()
                .any(|&(a, b)| along(a, b, l.a, l.b) || along(l.a, l.b, a, b));
        c.ok(
            &format!("{} line {:?}-{:?} bounds no face", l.dacad_code(), l.a, l.b),
            covered,
        );
    }
    // Merged corners leave slivers of overlap or gap along the face sides.
    let tiling = match fit {
        Fit::Exact => 1e-4 * plan.max(1.0),
        // Up to 1 mm on average along every side; the largest seen, each
        // byte-identical to DACAD in its core emulator, is 0.6 mm.
        Fit::Dacad | Fit::DacadSteps | Fit::DacadJoined => 1e-4 * plan.max(1.0) + 1e-3 * sides,
    };
    if stepped {
        c.ok(
            &format!("plan not covered: {plan_sum:.4} of {plan:.4}"),
            plan_sum >= plan - tiling,
        );
        // A higher roof's overhang over a lower roof covers a strip twice:
        // at most 2.6 % of the plan in 150 measured wing roofs. A face
        // emitted twice is far beyond that.
        c.ok(
            &format!("plan covered more than once: {plan_sum:.4} of {plan:.4}"),
            plan_sum <= plan * OVER_COVER + tiling,
        );
    } else {
        c.eq_tol("plan tiling", plan_sum, plan, tiling);
    }
    let gables = roof.geos.iter().any(|g| !g.gables.is_empty());
    if !gables {
        let want_sides: f64 = roof
            .lines
            .iter()
            .map(|(code, l)| {
                if INNER.contains(&code.as_str()) {
                    2.0 * l
                } else {
                    *l
                }
            })
            .sum();
        let t = match fit {
            Fit::Exact => 2e-3 * (1.0 + want_sides / 100.0),
            Fit::Dacad | Fit::DacadSteps | Fit::DacadJoined => 0.1 + 2e-3 * want_sides / 10.0,
        };
        c.eq_tol("face sides vs lines", sides, want_sides, t);
    }
}

pub fn no_error(c: &mut Case<'_>, roof: &Roof) {
    for g in &roof.geos {
        c.ok(
            &format!("calculation error {:?}", g.error),
            g.error.is_none(),
        );
    }
}

// ---------------------------------------------------------------- helpers

/// Pushes a counter-clockwise polygon out by `d` with mitred corners.
pub fn offset(pts: &[(f64, f64)], d: f64) -> Vec<Point2> {
    let n = pts.len();
    let p = |i: usize| Point2::new(pts[i % n].0, pts[i % n].1);
    let line = |i: usize| {
        let (a, b) = (p(i), p(i + 1));
        let len = a.distance(b);
        let (nx, ny) = ((b.y - a.y) / len, -(b.x - a.x) / len);
        (
            Point2::new(a.x + nx * d, a.y + ny * d),
            (b.x - a.x, b.y - a.y),
        )
    };
    (0..n)
        .map(|i| {
            let (p0, d0) = line(i + n - 1);
            let (p1, d1) = line(i);
            let den = d0.0 * d1.1 - d0.1 * d1.0;
            let t = ((p1.x - p0.x) * d1.1 - (p1.y - p0.y) * d1.0) / den;
            Point2::new(p0.x + d0.0 * t, p0.y + d0.1 * t)
        })
        .collect()
}

/// Distance from `p` to the closed plan outline `poly`.
fn to_outline(poly: &[Point2], p: Point2) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
        })
        .fold(f64::INFINITY, f64::min)
}

fn in_plan(poly: &[Point2], p: Point2) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            c = !c;
        }
    }
    c
}

/// Puts a 10 cm window on a 0.7 m grid over the first building of `base`
/// (its own windows removed), wherever it lies 15 cm inside one sloped
/// face, and checks that exactly that face loses the window's area and
/// that the window's cut names it. The faces' order changes when the
/// calculation joins faces of one plane or splits off wings; a window
/// deducted by a stale index lands on another face. Returns how many
/// windows were placed and what went wrong.
#[allow(dead_code)]
pub fn windows_stay_on_their_face(name: &str, base: &Project) -> (usize, Vec<String>) {
    let mut base = base.clone();
    base.windows.clear();
    let bare = calc(&base);
    assert!(
        bare.geos[0].error.is_none(),
        "{name}: {:?}",
        bare.geos[0].error
    );
    let faces = &bare.geos[0].faces;
    let plans: Vec<Vec<Point2>> = faces
        .iter()
        .map(|f| f.polygon.iter().map(|v| Point2::new(v[0], v[1])).collect())
        .collect();
    let (x0, x1, y0, y1) = plans.iter().flatten().fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), q| (a.min(q.x), b.max(q.x), c.min(q.y), d.max(q.y)),
    );
    let (side, step) = (0.1, 0.7);
    let (mut tried, mut bad) = (0, Vec::new());
    let mut y = y0 + 0.35;
    while y < y1 {
        let mut x = x0 + 0.35;
        while x < x1 {
            let corners = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)]
                .map(|(dx, dy)| Point2::new(x + dx, y + dy));
            let host: Vec<usize> = (0..plans.len())
                .filter(|&k| {
                    faces[k].edge != usize::MAX
                        && faces[k].pitch_deg > 0.0
                        && corners
                            .iter()
                            .all(|&c| in_plan(&plans[k], c) && to_outline(&plans[k], c) > 0.15)
                })
                .collect();
            if let [k] = host[..] {
                tried += 1;
                let mut p = base.clone();
                p.windows.push(tectora_core::model::RoofWindow {
                    x,
                    y,
                    width: side,
                    height: side,
                });
                let roof = calc(&p);
                let g = &roof.geos[0];
                let moved: Vec<usize> = (0..g.faces.len())
                    .filter(|&j| {
                        faces
                            .get(j)
                            .is_none_or(|f| (f.area - g.faces[j].area).abs() > 1e-9)
                    })
                    .collect();
                let cut: Vec<usize> = g.window_cuts.iter().map(|c| c.face).collect();
                if g.faces.len() != faces.len() || moved != [k] || cut != [k] {
                    bad.push(format!(
                        "{name}: window at ({x:.2}, {y:.2}) on face {k}: area changed on {moved:?}, cut on {cut:?}"
                    ));
                }
            }
            x += step;
        }
        y += step;
    }
    (tried, bad)
}
