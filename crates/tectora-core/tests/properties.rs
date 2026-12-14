//! Property-based tests of the roof engine.
//!
//! These check invariants that hold whatever DACAD does: the engine never
//! panics, its output is finite, closed-form roofs have their textbook
//! quantities, and the result does not depend on how the same roof is
//! entered (start vertex, orientation, position, rotation, mirroring).
//! DACAD parity itself is tested in `dacad_cases.rs`.

mod support;

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::panic::{AssertUnwindSafe, catch_unwind};

use proptest::prelude::*;
use tectora_core::geom::{Point2, signed_area};
use tectora_core::openings::generate_project;
use tectora_core::roof::RoofGeometry;
use tectora_core::{Chimney, EdgeDef, Project, RoofPart, RoofWindow};

fn edge(start: Point2, pitch_deg: f64, eave_height: f64, overhang: f64) -> EdgeDef {
    EdgeDef {
        start,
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

fn project(edges: Vec<EdgeDef>) -> Project {
    let mut part = RoofPart {
        height: None,
        name: "P".into(),
        edges,
    };
    part.normalize_ccw();
    let mut p = Project::new("prop");
    p.parts.push(part);
    p
}

/// One line per edge: `(x, y) pitch eave overhang`, plus openings.
fn describe(p: &Project) -> String {
    let mut s = String::new();
    for part in &p.parts {
        for e in &part.edges {
            s += &format!(
                "  ({:?}, {:?}) p={:?} h={:?} o={:?} dir={:?}\n",
                e.start.x, e.start.y, e.pitch_deg, e.eave_height, e.overhang, e.direction_rad
            );
        }
    }
    for c in &p.chimneys {
        s += &format!(
            "  chimney {:?}\n",
            c.corners.iter().map(|v| (v.x, v.y)).collect::<Vec<_>>()
        );
    }
    for w in &p.windows {
        s += &format!("  window {:?}\n", (w.x, w.y, w.width, w.height));
    }
    s
}

/// Runs the engine and turns a panic into an `Err` carrying the input.
fn run(p: &Project) -> Result<Vec<RoofGeometry>, String> {
    catch_unwind(AssertUnwindSafe(|| generate_project(p)))
        .map_err(|_| format!("engine panicked on\n{}", describe(p)))
}

/// Line totals by DACAD code (minus the negative lines) and the roof area.
fn totals(geos: &[RoofGeometry]) -> (BTreeMap<String, f64>, f64) {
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
    (lines, area)
}

/// Runs the engine and rejects the case when DACAD itself reports an
/// error for it (the roof then has no faces or lines): the properties
/// below are about roofs DACAD calculates. Which inputs DACAD refuses is
/// its own behaviour, checked in `dacad_cases.rs`.
fn roof(p: &Project) -> Result<Vec<RoofGeometry>, TestCaseError> {
    let geos = run(p).map_err(|e| fail(p, e))?;
    if let Some(e) = geos.iter().find_map(|g| g.error.as_ref()) {
        return Err(TestCaseError::reject(format!("DACAD error {e}")));
    }
    Ok(geos)
}

fn fail(p: &Project, e: String) -> TestCaseError {
    TestCaseError::fail(format!("{e}\ninput:\n{}", describe(p)))
}

fn finite(geos: &[RoofGeometry]) -> Result<(), String> {
    for g in geos {
        for f in &g.faces {
            if !f.area.is_finite() || f.polygon.iter().flatten().any(|v| !v.is_finite()) {
                return Err(format!("non-finite face {f:?}"));
            }
        }
        for l in &g.lines {
            if l.a.iter().chain(&l.b).any(|v| !v.is_finite()) {
                return Err(format!("non-finite line {l:?}"));
            }
        }
        if !g.clad_area.is_finite() {
            return Err("non-finite clad area".into());
        }
    }
    Ok(())
}

/// Totals of one roof entered in two ways may differ by DACAD's own
/// resolution: near-simultaneous sweep events within its centimetre
/// tolerances are taken in input order (see core-stress/findings.md).
const LINE_TOL: f64 = 0.011;
const AREA_TOL: f64 = 0.02;

/// Relative tolerance of closed-form quantities: DACAD's core reads the
/// RD2 with four decimals and writes its results as f32.
const CLOSED_TOL: f64 = 3e-4;

/// Compares two totals; `swap` exchanges OL and OR (a mirrored roof).
fn same_totals(
    x: &(BTreeMap<String, f64>, f64),
    y: &(BTreeMap<String, f64>, f64),
    swap: bool,
) -> Result<(), String> {
    if (x.1 - y.1).abs() > AREA_TOL {
        return Err(format!("area {} vs {}", x.1, y.1));
    }
    let map = |c: &str| -> String {
        match (swap, c) {
            (true, "OL") => "OR".into(),
            (true, "OR") => "OL".into(),
            _ => c.into(),
        }
    };
    let ym: BTreeMap<String, f64> = y.0.iter().map(|(k, v)| (map(k), *v)).collect();
    for code in x.0.keys().chain(ym.keys()) {
        let a = x.0.get(code).copied().unwrap_or(0.0);
        let b = ym.get(code).copied().unwrap_or(0.0);
        if (a - b).abs() > LINE_TOL {
            return Err(format!("{code}: {a} vs {b}\n{:?}\n{:?}", x.0, ym));
        }
    }
    Ok(())
}

fn transform(p: &Project, f: impl Fn(Point2) -> Point2, dir: impl Fn(f64) -> f64) -> Project {
    let mut q = p.clone();
    for part in &mut q.parts {
        for e in &mut part.edges {
            e.start = f(e.start);
            e.direction_rad = e.direction_rad.map(&dir);
        }
    }
    for c in q.chimneys.iter_mut().chain(&mut q.roof_openings) {
        for v in &mut c.corners {
            *v = f(*v);
        }
    }
    for w in &mut q.windows {
        let v = f(Point2::new(w.x, w.y));
        (w.x, w.y) = (v.x, v.y);
    }
    for d in &mut q.dormers {
        for e in &mut d.edges {
            e.start = f(e.start);
            e.direction_rad = e.direction_rad.map(&dir);
        }
        d.end = f(d.end);
    }
    q
}

/// Reverses the order of every part's edges and mirrors it in x, which
/// keeps the outline counter-clockwise.
fn mirrored(p: &Project) -> Project {
    let mut q = transform(p, |v| Point2::new(-v.x, v.y), |a| PI - a);
    for part in &mut q.parts {
        let n = part.edges.len();
        let starts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
        let mut edges = Vec::with_capacity(n);
        for i in (0..n).rev() {
            let mut e = part.edges[i].clone();
            e.start = starts[(i + 1) % n];
            e.direction_rad = e.direction_rad.map(|a| a + PI);
            edges.push(e);
        }
        part.edges = edges;
    }
    q
}

// ---------------------------------------------------------------- inputs

fn pitch() -> impl Strategy<Value = f64> {
    prop_oneof![
        6 => 10.0..70.0f64,
        2 => Just(90.0),
        1 => prop_oneof![Just(30.0), Just(45.0), Just(60.0)],
    ]
}

/// An orthogonal outline: a rectangle with notches cut into its sides,
/// counter-clockwise, all edges at least `min_edge` long.
fn orthogonal_outline() -> impl Strategy<Value = Vec<Point2>> {
    (
        4.0..20.0f64,
        4.0..16.0f64,
        prop::collection::vec((0.15..0.85f64, 0.1..0.4f64, 0.1..0.45f64), 0..3),
    )
        .prop_map(|(w, h, notches)| {
            // Notches only on the bottom side, left to right, not overlapping.
            let mut pts = vec![Point2::new(0.0, 0.0)];
            let mut x0 = 0.0;
            let mut ns = notches;
            ns.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (c, half, depth) in ns {
                let a = (c - half / 2.0) * w;
                let b = (c + half / 2.0) * w;
                if a < x0 + 1.0 || b > w - 1.0 || b - a < 1.0 {
                    continue;
                }
                // Whole decimetres: notch backs a centimetre apart fall under
                // DACAD's step-snapping rule (core-stress/cases/S04).
                let d = (depth * h * 10.0).round() / 10.0;
                pts.push(Point2::new(a, 0.0));
                pts.push(Point2::new(a, d));
                pts.push(Point2::new(b, d));
                pts.push(Point2::new(b, 0.0));
                x0 = b;
            }
            pts.push(Point2::new(w, 0.0));
            pts.push(Point2::new(w, h));
            pts.push(Point2::new(0.0, h));
            pts
        })
}

/// A convex outline with vertices at random angles on an ellipse.
fn convex_outline() -> impl Strategy<Value = Vec<Point2>> {
    (
        3.0..12.0f64,
        3.0..12.0f64,
        prop::collection::btree_set(0u32..360, 3..9),
    )
        .prop_filter_map("vertices too close", |(rx, ry, angles)| {
            let pts: Vec<Point2> = angles
                .iter()
                .map(|&a| {
                    let t = f64::from(a).to_radians();
                    Point2::new(rx * t.cos(), ry * t.sin())
                })
                .collect();
            let n = pts.len();
            let ok =
                (0..n).all(|i| pts[i].distance(pts[(i + 1) % n]) > 0.5) && signed_area(&pts) > 4.0;
            ok.then_some(pts)
        })
}

/// Any edge definitions on an outline.
fn defs(pts: Vec<Point2>) -> impl Strategy<Value = Vec<EdgeDef>> {
    let n = pts.len();
    prop::collection::vec((pitch(), 2.0..6.0f64, 0.0..1.2f64), n).prop_map(move |d| {
        pts.iter()
            .zip(d)
            .map(|(&p, (pitch, eave, ov))| edge(p, pitch, eave, ov))
            .collect()
    })
}

fn chimney() -> impl Strategy<Value = Chimney> {
    (0.5..10.0f64, 0.5..8.0f64, 0.3..1.5f64, 0.3..1.5f64, 0.0..PI).prop_map(
        |(cx, cy, w, h, rot)| {
            let (s, c) = rot.sin_cos();
            let corners = [(-w, -h), (w, -h), (w, h), (-w, h)]
                .iter()
                .map(|&(x, y)| Point2::new(cx + (x * c - y * s) / 2.0, cy + (x * s + y * c) / 2.0))
                .collect();
            Chimney {
                corners,
                height: 9.0,
            }
        },
    )
}

fn window() -> impl Strategy<Value = RoofWindow> {
    (0.5..10.0f64, 0.5..8.0f64, 0.4..1.6f64, 0.4..1.8f64).prop_map(|(x, y, width, height)| {
        RoofWindow {
            x,
            y,
            width,
            height,
        }
    })
}

/// A general project: orthogonal or convex outline, mixed definitions,
/// optional chimneys and windows.
fn any_project() -> impl Strategy<Value = Project> {
    let outline = prop_oneof![orthogonal_outline(), convex_outline()];
    (
        outline.prop_flat_map(defs),
        prop::collection::vec(chimney(), 0..2),
        prop::collection::vec(window(), 0..2),
    )
        .prop_map(|(edges, chimneys, windows)| {
            let mut p = project(edges);
            p.chimneys = chimneys;
            p.windows = windows;
            p
        })
}

/// Like [`any_project`] with one eave height and overhang, pitches of
/// 30°, 45° or a gable and no openings: no near-simultaneous sweep events.
fn regular_project() -> impl Strategy<Value = Project> {
    (
        any_project(),
        2.0..6.0f64,
        0.0..0.45f64,
        prop::collection::vec(prop_oneof![Just(30.0), Just(45.0), Just(90.0)], 16),
    )
        .prop_map(|(mut p, h, ov, pitches)| {
            p.chimneys.clear();
            p.windows.clear();
            for (e, pitch) in p.parts[0].edges.iter_mut().zip(pitches) {
                e.eave_height = h;
                e.overhang = ov;
                e.pitch_deg = pitch;
            }
            p
        })
}

/// Like [`any_project`] with every eave at one height.
fn level_project() -> impl Strategy<Value = Project> {
    (any_project(), 2.0..6.0f64).prop_map(|(mut p, h)| {
        for e in &mut p.parts[0].edges {
            e.eave_height = h;
        }
        p
    })
}

/// Like [`level_project`] with no overhang reaching past its neighbours:
/// each one at most 0.45 × the shortest of its own and adjacent edges, so
/// overhangs never cross another eave or each other. `uniform` gives every
/// edge one overhang, limited by the shortest edge.
fn tidy_project(uniform: bool) -> impl Strategy<Value = Project> {
    level_project().prop_map(move |mut p| {
        let pts = p.parts[0].outline();
        let n = pts.len();
        let len = |i: usize| pts[i % n].distance(pts[(i + 1) % n]);
        let shortest = (0..n).map(len).fold(f64::MAX, f64::min);
        let first = p.parts[0].edges[0].overhang.min(0.45 * shortest);
        for (i, e) in p.parts[0].edges.iter_mut().enumerate() {
            e.overhang = if uniform {
                first
            } else {
                e.overhang
                    .min(0.45 * len(i + n - 1).min(len(i)).min(len(i + 1)))
            };
        }
        p
    })
}

/// Degenerate input: tiny and near-collinear edges, pitches at the
/// borders, very large overhangs, coordinates far from the origin.
fn degenerate_project() -> impl Strategy<Value = Project> {
    let tiny = prop_oneof![
        Just(0.0),
        1e-9..1e-6f64,
        1e-4..0.03f64,
        Just(0.01),
        Just(0.02),
        Just(0.05)
    ];
    let wild_pitch = prop_oneof![
        Just(0.0),
        0.0..1.0f64,
        Just(89.999),
        Just(89.9989),
        89.99..90.01f64,
        Just(90.0),
        90.0..120.0f64,
        Just(85.0),
        10.0..70.0f64,
    ];
    let off = prop_oneof![Just(0.0), Just(1e3), Just(-2.5e4), Just(1e5)];
    (
        4.0..15.0f64,
        3.0..10.0f64,
        tiny,
        prop::collection::vec((wild_pitch, 0.0..8.0f64, 0.0..6.0f64), 6),
        off.clone(),
        off,
        0usize..6,
    )
        .prop_map(|(w, h, t, d, ox, oy, rot)| {
            // A rectangle with a tiny step and a near-collinear vertex.
            let raw = [
                Point2::new(0.0, 0.0),
                Point2::new(w / 2.0, t),
                Point2::new(w, 0.0),
                Point2::new(w, h),
                Point2::new(w / 2.0 + t, h),
                Point2::new(0.0, h),
            ];
            let mut edges: Vec<EdgeDef> = raw
                .iter()
                .zip(d)
                .map(|(&p, (pitch, eave, ov))| {
                    edge(Point2::new(p.x + ox, p.y + oy), pitch, eave, ov)
                })
                .collect();
            edges.rotate_left(rot);
            project(edges)
        })
}

/// Seed of the property runs (see [`config`]).
const SEED: u64 = 20261103;

fn config(cases: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(cases);
    ProptestConfig {
        cases,
        // Inputs DACAD refuses are rejected, not failed; with many cases
        // their count outgrows proptest's default limit of 1024.
        max_global_rejects: cases * 4,
        max_local_rejects: 1 << 20,
        // A fixed seed unless PROPTEST_RNG_SEED is set, so a pull request's
        // checks do not depend on which rare roof a random seed draws (PR
        // #16 drew P16_merged_apex). The nightly run explores new seeds.
        rng_seed: std::env::var("PROPTEST_RNG_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or(
                proptest::test_runner::RngSeed::Fixed(SEED),
                proptest::test_runner::RngSeed::Fixed,
            ),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

// ---------------------------------------------------------------- properties

proptest! {
    #![proptest_config(config(256))]

    /// Any reasonable roof: no panic, finite output.
    #[test]
    fn never_panics_and_stays_finite(p in any_project()) {
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        finite(&geos).map_err(|e| fail(&p, e))?;
    }

    /// Half-hips and pitch breaks of any pitch (0 to 120 deg) on any wall,
    /// also below the eave (audit TEST-009): no panic, finite output, and
    /// a wall whose definition is out of range is reported as a problem and
    /// its part is not calculated.
    #[test]
    fn half_hips_and_breaks_never_panic_and_bad_ones_are_reported(
        mut p in any_project(),
        extras in prop::collection::vec(
            (
                prop::option::of((
                    -2.0..8.0f64,
                    prop_oneof![Just(0.0), Just(1e-9), Just(1.9), 5.0..85.0f64, Just(90.0), Just(120.0)],
                )),
                prop::collection::vec(
                    (0.0..10.0f64, prop_oneof![Just(0.0), 0.0..95.0f64, Just(90.0)]),
                    0..3,
                ),
            ),
            16,
        ),
    ) {
        for (e, (hh, breaks)) in p.parts[0].edges.iter_mut().zip(extras) {
            e.half_hip = hh.map(|(height, pitch_deg)| tectora_core::HalfHip { height, pitch_deg });
            e.breaks = breaks
                .into_iter()
                .map(|(height, pitch_deg)| tectora_core::PitchBreak { height, pitch_deg })
                .collect();
        }
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        finite(&geos).map_err(|e| fail(&p, e))?;
        if p.parts[0].edges.iter().any(|e| e.problems().next().is_some()) {
            prop_assert!(
                !p.problems().is_empty(),
                "edge problem not listed by Project::problems\n{}",
                describe(&p)
            );
            prop_assert!(
                geos[0].faces.is_empty() && geos[0].lines.is_empty(),
                "part with a problem was calculated\n{}",
                describe(&p)
            );
        }
    }

    /// Openings never take away more than a face holds.
    #[test]
    #[ignore = "known bug #8: window and chimney deductions can exceed the face"]
    fn face_areas_are_not_negative(p in any_project()) {
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        for f in geos.iter().flat_map(|g| &g.faces) {
            prop_assert!(f.area >= -1e-9, "negative face area {f:?}\n{}", describe(&p));
        }
    }

    /// Degenerate geometry must not panic or produce NaN either.
    #[test]
    fn degenerate_input_never_panics(p in degenerate_project()) {
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        finite(&geos).map_err(|e| fail(&p, e))?;
    }
}

/// Face geometry checks, for one overhang everywhere or one per edge.
macro_rules! face_tests {
    ($name:ident, uniform: $uniform:expr, flat: [$($attr:meta),*], planes: [$($pattr:meta),*]) => {
        mod $name {
            use super::*;

            proptest! {
                #![proptest_config(config(256))]

            /// Every face is a flat polygon at its own pitch (Newell normal).
            #[test]
            $(#[$attr])*
            fn faces_are_flat_at_their_pitch(p in tidy_project($uniform)) {
                let geos = roof(&p)?;
                for f in geos.iter().flat_map(|g| &g.faces) {
                    // Collapsed faces (zero area, two points) carry nothing.
                    if f.pitch_deg >= 89.0 || f.area < 1e-3 {
                        continue;
                    }
                    prop_assert!(f.polygon.len() >= 3, "face {} has {} points\n{}", f.edge, f.polygon.len(), describe(&p));
                    let n = newell(&f.polygon);
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if single_line_face(f) {
                        continue;
                    }
                    let c = f.polygon[0];
                    for v in &f.polygon {
                        let d = ((v[0] - c[0]) * n[0] + (v[1] - c[1]) * n[1] + (v[2] - c[2]) * n[2]) / len;
                        prop_assert!(d.abs() < 0.01, "face {} point {v:?} {d} off its plane\n{}", f.edge, describe(&p));
                    }
                    let pitch = n[0].hypot(n[1]).atan2(n[2].abs()).to_degrees();
                    prop_assert!((pitch - f.pitch_deg).abs() < 0.5, "face {} at {pitch}° says {}°\n{}", f.edge, f.pitch_deg, describe(&p));
                }
            }

            /// A face at its edge's pitch lies in the edge's plane
            /// (see [`edge_plane_misfits`]).
            #[test]
            $(#[$pattr])*
            fn faces_lie_in_their_edge_planes(p in tidy_project($uniform)) {
                let geos = roof(&p)?;
                let bad = edge_plane_misfits(&p, &geos);
                prop_assert!(bad.is_empty(), "{}\n{}", bad.join("\n"), describe(&p));
            }
            }
        }
    };
}

/// A face DACAD's core writes bounded by a single line: its polygon has no
/// area (two of its three corners coincide) but its reported area, taken
/// from its edge list, is a sliver of a few hundredths of a square metre.
/// It has no plane to be flat in (cases `F5_*`, `F6_*`, `F8_*`, `G6_*`, SO2
/// byte-identical to DACAD's; see `single_line_faces_are_dacads`).
fn single_line_face(f: &tectora_core::roof::RoofFace) -> bool {
    // Corners within a millimetre are one (the coinciding pair can differ
    // in the last float32 digit).
    let mut corners: Vec<[f64; 3]> = Vec::new();
    for v in &f.polygon {
        if !corners
            .iter()
            .any(|c| (0..3).all(|k| (c[k] - v[k]).abs() < 1e-3))
        {
            corners.push(*v);
        }
    }
    corners.len() < 3 && f.area < 0.05
}

/// DACAD's point merge distance in plan (POINT_EPS, 2 cm).
const POINT_EPS: f64 = 0.02;

/// The face corners that are off their edge's plane: through the eave line
/// (the edge pushed out by its overhang) at eave height. DACAD takes events
/// within 1 cm of height as one sweep level and merges points within 2 cm
/// in plan, so where several planes nearly meet in one point a corner may
/// be the merged point of its neighbours, off the face's own plane by up
/// to `slope * POINT_EPS` (case `P16_merged_apex`, SO2 byte-identical to
/// DACAD's). Where overhangs differ, the eave corners between them follow
/// DACAD's own rules, so the tolerance also grows by what the overhang step
/// can lift.
fn edge_plane_misfits(p: &Project, geos: &[RoofGeometry]) -> Vec<String> {
    let edges = &p.parts[0].edges;
    let ovs = edges.iter().map(|e| e.overhang);
    let step = ovs.clone().fold(0.0, f64::max) - ovs.fold(f64::MAX, f64::min);
    let mut bad = Vec::new();
    for f in geos.iter().flat_map(|g| &g.faces) {
        let e = &edges[f.edge];
        if e.pitch_deg >= 89.0
            || (f.pitch_deg - e.pitch_deg).abs() > 1e-6
            || e.half_hip.is_some()
            || !e.breaks.is_empty()
            || e.direction_rad.is_some()
        {
            continue;
        }
        let b = edges[(f.edge + 1) % edges.len()].start;
        let (dx, dy) = (b.x - e.start.x, b.y - e.start.y);
        let len = dx.hypot(dy);
        let slope = e.pitch_deg.to_radians().tan();
        for v in &f.polygon {
            let inward = ((v[0] - e.start.x) * -dy + (v[1] - e.start.y) * dx) / len;
            let z = e.eave_height + slope * (inward + e.overhang);
            let tol = 0.01 + slope * (step + POINT_EPS);
            if (v[2] - z).abs() >= tol {
                bad.push(format!(
                    "face {} point {v:?} off its plane (z {z}, tolerance {tol})",
                    f.edge
                ));
            }
        }
    }
    bad
}

face_tests!(faces_uniform_overhang, uniform: true, flat: [], planes: []);

/// The counterexample a random seed drew on PR #16: on a 5-gon with one
/// overhang, four roof planes nearly meet at the top and DACAD merges their
/// corners there, so a corner of the 45° face is the merged point of its
/// neighbours, 1.16 cm off its own plane. The engine's SO2 is byte-identical
/// to DACAD's (DACAD core emulator), so this is DACAD's behaviour within its
/// point tolerance, not a port bug.
/// The engine writes the RD2 DACAD was run on and gives DACAD's SO2 (from
/// the DACAD core emulator) for fixture `name` in `tests/fixtures/check`.
fn dacad_fixture(name: &str) -> Project {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/check");
    let read = |ext: &str| std::fs::read(dir.join(format!("{name}.{ext}"))).unwrap();
    let p: Project = serde_json::from_slice(&read("json")).unwrap();
    let (rd2, _) = tectora_core::engine::rd2_text(&p).unwrap();
    assert_eq!(rd2.as_bytes(), read("RD2").as_slice(), "{name} RD2");
    let out = tectora_core::dcore::pipeline::Run::new(0x4a8)
        .run(&read("RD2"))
        .unwrap();
    assert!(out.sol == read("SO2"), "{name} SO2 differs from DACAD's");
    p
}

/// Counterexamples of `faces_are_flat_at_their_pitch` under other seeds:
/// with one overhang, where a short wall meets its neighbours at a sharp
/// angle DACAD writes a face bounded by a single line (zero polygon area,
/// a reported sliver of 0.004 to 0.016 m2).
#[test]
fn single_line_faces_are_dacads() {
    for (name, edge) in [
        ("F5_single_line_face", 3),
        ("F6_single_line_face", 0),
        ("F8_single_line_face", 1),
        ("G6_single_line_face", 0),
        ("V6_vertical_single_line_face", 0),
    ] {
        let p = dacad_fixture(name);
        let geos = generate_project(&p);
        let f = geos[0].faces.iter().find(|f| f.edge == edge).unwrap();
        assert!(single_line_face(f), "{name}: {f:?}");
        assert!(f.area > 1e-3, "{name}: {f:?}");
    }
}

/// The PR #18 CI counterexample of `faces_are_flat_at_their_pitch` (before
/// single-line faces were skipped): the face's Newell normal is horizontal,
/// so the polygon reads as vertical while DACAD labels it with its edge's
/// pitch. Its two distinct corners make one line, so the normal has no
/// direction; same class as `single_line_faces_are_dacads`.
#[test]
fn single_line_face_reads_as_vertical() {
    let p = dacad_fixture("V6_vertical_single_line_face");
    let geos = generate_project(&p);
    let f = geos[0].faces.iter().find(|f| f.edge == 0).unwrap();
    let n = newell(&f.polygon);
    let pitch = n[0].hypot(n[1]).atan2(n[2].abs()).to_degrees();
    assert!(pitch > 89.0, "{pitch} {f:?}");
    assert!(
        (f.pitch_deg - p.parts[0].edges[0].pitch_deg).abs() < 1e-4,
        "{f:?}"
    );
    assert!(single_line_face(f), "{f:?}");
}

#[test]
fn merged_apex_corner_is_within_dacad_tolerance() {
    let p = dacad_fixture("P16_merged_apex");

    let geos = generate_project(&p);
    // The case's chimney (x 1.9..3.2, y 5.1..6.2) lies beside the roof,
    // which ends at x 0.98: DACAD cuts nothing for it, and the result says
    // so. No other warning.
    let kinds: Vec<_> = geos[0].warnings.iter().map(|w| (w.kind, w.item)).collect();
    assert_eq!(
        kinds,
        [(tectora_core::check::WarningKind::ChimneyOffRoof, Some(0))],
        "{:?}",
        geos[0].warnings
    );
    assert_eq!(edge_plane_misfits(&p, &geos), Vec::<String>::new());
    // The corner itself: on faces 0 and 1, 1.16 cm above face 4's plane.
    let e = &p.parts[0].edges[4];
    let b = p.parts[0].edges[0].start;
    let (dx, dy) = (b.x - e.start.x, b.y - e.start.y);
    let face = geos[0].faces.iter().find(|f| f.edge == 4).unwrap();
    let off = face
        .polygon
        .iter()
        .map(|v| {
            let inward = ((v[0] - e.start.x) * -dy + (v[1] - e.start.y) * dx) / dx.hypot(dy);
            (v[2] - (e.eave_height + inward + e.overhang)).abs()
        })
        .fold(0.0, f64::max);
    assert!((off - 0.0116).abs() < 2e-4, "{off}");
}
face_tests!(
    faces_mixed_overhang,
    uniform: false,
    flat: [ignore = "DACAD-dependent: with unequal overhangs at sharp corners DACAD's core writes faces bounded by a single line (confirmed: SO2 byte-identical to DACAD's)"],
    // Passes (audit TEST-002); the reason above holds only for the flatness test.
    planes: []
);

/// Invariance tests, instantiated for a generator; `$attr` lets known bugs
/// be ignored for one generator only.
macro_rules! invariance_tests {
    ($name:ident, $gen:expr, order: [$($order:meta),*], placement: [$($place:meta),*], moved: [$($moved:meta),*]) => {
        mod $name {
            use super::*;

            proptest! {
                #![proptest_config(config(256))]

            /// The same roof entered from another start vertex gives the same totals.
            #[test]
            $(#[$order])*
            fn start_vertex_does_not_matter(p in $gen, k in 1usize..12) {
                let a = totals(&roof(&p)?);
                let mut q = p.clone();
                let n = q.parts[0].edges.len();
                q.parts[0].edges.rotate_left(k % n);
                let b = totals(&roof(&q)?);
                same_totals(&a, &b, false).map_err(|e| fail(&p, e))?;
            }

            /// Entering the outline clockwise is normalised to the same roof.
            #[test]
            $(#[$place])*
            fn orientation_does_not_matter(p in $gen) {
                let a = totals(&roof(&p)?);
                let mut q = p.clone();
                let part = &mut q.parts[0];
                let n = part.edges.len();
                let starts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
                let mut edges = Vec::with_capacity(n);
                for i in (0..n).rev() {
                    let mut e = part.edges[i].clone();
                    e.start = starts[(i + 1) % n];
                    edges.push(e);
                }
                part.edges = edges;
                part.normalize_ccw();
                let b = totals(&roof(&q)?);
                same_totals(&a, &b, false).map_err(|e| fail(&p, e))?;
            }

            /// Moving the roof changes nothing. Offsets stay near the origin:
            /// the engine snaps in absolute f32 like DACAD, so at ~1000 m a merge
            /// can flip (DACAD's own areas drift there too) and that is not a bug.
            #[test]
            $(#[$moved])*
            fn translation_does_not_matter(
                p in $gen,
                dx in -50.0..50.0f64,
                dy in -50.0..50.0f64,
            ) {
                let a = totals(&roof(&p)?);
                let q = transform(&p, |v| Point2::new(v.x + dx, v.y + dy), |a| a);
                let b = totals(&roof(&q)?);
                same_totals(&a, &b, false).map_err(|e| fail(&p, e))?;
            }

            /// Turning the roof in plan changes nothing.
            #[test]
            $(#[$order])*
            fn rotation_does_not_matter(p in $gen, deg in prop_oneof![Just(90.0), Just(180.0), Just(270.0), 0.0..360.0f64]) {
                let a = totals(&roof(&p)?);
                let (s, c) = deg.to_radians().sin_cos();
                let q = transform(&p, |v| Point2::new(v.x * c - v.y * s, v.x * s + v.y * c), |a| a + deg.to_radians());
                let b = totals(&roof(&q)?);
                same_totals(&a, &b, false).map_err(|e| fail(&p, e))?;
            }

            /// A mirrored roof has the same totals with left and right verges swapped.
            #[test]
            $(#[$order])*
            fn mirror_swaps_verge_sides(p in $gen) {
                // A window extends from its corner along the eave, so it is not
                // mirror-symmetric; leave windows out.
                let mut p = p;
                p.windows.clear();
                let a = totals(&roof(&p)?);
                let b = totals(&roof(&mirrored(&p))?);
                same_totals(&a, &b, true).map_err(|e| fail(&p, e))?;
            }

            /// Scaling plan and heights by k scales the area by k². Line totals are
            /// not compared: the engine drops pieces below DACAD's centimetre
            /// thresholds, which do not scale.
            #[test]
            $(#[$moved])*
            fn scaling(p in $gen, k in 0.5..3.0f64) {
                // Chimneys near a line follow absolute DACAD thresholds.
                let mut p = p;
                p.chimneys.clear();
                p.windows.clear();
                let a = totals(&roof(&p)?);
                let mut q = transform(&p, |v| Point2::new(v.x * k, v.y * k), |a| a);
                for e in q.parts.iter_mut().flat_map(|p| &mut p.edges) {
                    e.eave_height *= k;
                    e.overhang *= k;
                }
                for w in &mut q.windows {
                    w.width *= k;
                    w.height *= k;
                }
                let b = totals(&roof(&q)?);
                let want = a.1 * k * k;
                // Merges at DACAD's absolute tolerance shift the area by mm².
                prop_assert!(
                    (b.1 - want).abs() <= AREA_TOL.max(1e-4 * want),
                    "area {} want {want}\n{}",
                    b.1,
                    describe(&p)
                );
            }
            }
        }
    };
}

// The "order" tests (start vertex, mirror, rotation) compare one roof
// entered differently. DACAD itself is not invariant there: its tolerances
// are per coordinate and its sweep takes near-simultaneous events in input
// order (core-stress S02, P3), so failures near the centimetre threshold
// are expected; larger ones need a DACAD run before they count as bugs.
// Orientation must hold. The "moved" tests (translation, scale) do not
// hold for DACAD either: its core reads the RD2 coordinates with four
// decimals and merges at absolute tolerances, and confirmed DACAD runs of
// failing cases give the same totals as ours (a 7-wall hip roof moved by
// (39.68, -15.09): 123.0159 and 123.0571 m², as in DACAD's SO2; RD2s
// identical). They stay to be run with --ignored.
invariance_tests!(
    regular,
    regular_project(),
    order: [ignore = "DACAD-dependent (12 mirrored failures run in the emulator: SO2 byte-equal to ours in both orientations): G/K differ by up to 10 cm, and DACAD leaves one WS segment uncoded (00) in one orientation, so WS differs by up to 2 m"],
    placement: [],
    moved: [ignore = "DACAD-dependent: its tolerances are absolute, so moved or scaled roofs differ (confirmed in DACAD)"]
);
invariance_tests!(
    regular_with_openings,
    (regular_project(), prop::collection::vec(chimney(), 1..3), prop::collection::vec(window(), 0..2))
        .prop_map(|(mut p, c, w)| {
            p.chimneys = c;
            p.windows = w;
            p
        }),
    order: [ignore = "DACAD-dependent: chimney side tests use the line's stored direction"],
    placement: [],
    moved: [ignore = "DACAD-dependent: its tolerances are absolute, so moved or scaled roofs differ (confirmed in DACAD)"]
);
invariance_tests!(
    level_eaves,
    level_project(),
    order: [ignore = "DACAD-dependent: near-simultaneous events follow input order"],
    placement: [],
    moved: [ignore = "DACAD-dependent: its tolerances are absolute, so moved or scaled roofs differ (confirmed in DACAD)"]
);
// Mixed eave heights (raised eaves, walls standing above the roof).
invariance_tests!(
    mixed_eaves,
    any_project(),
    order: [ignore = "DACAD-dependent: near-simultaneous events follow input order"],
    placement: [],
    moved: [ignore = "DACAD-dependent: its tolerances are absolute, so moved or scaled roofs differ (confirmed in DACAD)"]
);

proptest! {
    #![proptest_config(config(256))]

    /// A hip roof with one pitch, eave and overhang on a convex outline:
    /// its plan is the outline pushed out by the overhang (mitred), every
    /// face's area is its plan area / cos(pitch), and the eave runs round
    /// the pushed-out outline.
    #[test]
    #[ignore = "DACAD-dependent: at low pitch with a small overhang DACAD's core lets hips cross (confirmed in DACAD: a 4-gon at 15 deg, overhang 0.025, gives G 14.546 and 14.675 m2 instead of 10.29)"]
    fn uniform_hip_on_convex_outline(
        pts in convex_outline(),
        pitch in 15.0..65.0f64,
        eave in 2.0..6.0f64,
        ov in 0.0..1.2f64,
    ) {
        let p = project(pts.iter().map(|&v| edge(v, pitch, eave, ov)).collect());
        let geos = roof(&p)?;
        let (lines, area) = totals(&geos);
        let off = offset(&p.parts[0].outline(), ov);
        let plan = signed_area(&off);
        let want = plan / pitch.to_radians().cos();
        prop_assert!((area - want).abs() < CLOSED_TOL * want.max(1.0), "area {area} want {want}");
        let eave_len: f64 = (0..off.len()).map(|i| off[i].distance(off[(i + 1) % off.len()])).sum();
        let t = lines.get("T").copied().unwrap_or(0.0);
        prop_assert!((t - eave_len).abs() < CLOSED_TOL * eave_len.max(1.0), "T {t} want {eave_len}");
        for code in ["K", "OL", "OR", "OS", "WV", "WH", "WS", "P", "c", "S"] {
            // Pieces below DACAD's line resolution are tolerated.
            let len = lines.get(code).copied().unwrap_or(0.0);
            prop_assert!(len < LINE_TOL, "{code} on a uniform hip roof: {lines:?}");
        }
        // Every face is planar at its pitch and its 3D outline matches its area.
        for f in geos.iter().flat_map(|g| &g.faces) {
            let a3 = area3(&f.polygon);
            prop_assert!((a3 - f.area).abs() < 1e-3, "face {} area {} vs polygon {}", f.edge, f.area, a3);
            for v in &f.polygon {
                prop_assert!(v[2] >= eave - 1e-6 - ov * pitch.to_radians().tan(), "vertex below eave {v:?}");
            }
        }
    }

    /// Orthogonal outline with notches, uniform hip roof: mitred offset area
    /// is A + o·P + 4o² and the eave is P + 8o.
    #[test]
    #[ignore = "DACAD-dependent: DACAD's core lets hips cross on long narrow roofs and refuses some notches (confirmed in DACAD: 4 x 15.09 m at 15 deg, overhang 0.03, gives 127.40 m2 instead of 63.69)"]
    fn uniform_hip_on_orthogonal_outline(
        pts in orthogonal_outline(),
        pitch in 15.0..65.0f64,
        eave in 2.0..6.0f64,
        // Notches are at least 1 m wide: a larger overhang closes them.
        ov in 0.0..0.45f64,
    ) {
        let p = project(pts.iter().map(|&v| edge(v, pitch, eave, ov)).collect());
        let geos = roof(&p)?;
        let (lines, area) = totals(&geos);
        let outline = p.parts[0].outline();
        let a = signed_area(&outline);
        let per: f64 = (0..outline.len()).map(|i| outline[i].distance(outline[(i + 1) % outline.len()])).sum();
        let plan = a + ov * per + 4.0 * ov * ov;
        let want = plan / pitch.to_radians().cos();
        prop_assert!((area - want).abs() < AREA_TOL, "area {area} want {want}");
        let t = lines.get("T").copied().unwrap_or(0.0);
        prop_assert!((t - (per + 8.0 * ov)).abs() < LINE_TOL, "T {t} want {}", per + 8.0 * ov);
    }

    /// Gable roof on a rectangle: closed forms for every quantity.
    #[test]
    #[ignore = "DACAD-dependent: DACAD's core shortens overhangs of about a centimetre (confirmed in DACAD: 2 x 2 m at 10 deg, eave overhang 0.0115, gives 4.0851 m2 instead of 4.1085)"]
    fn gable_rectangle_closed_form(
        w in 2.0..20.0f64,
        d in 2.0..14.0f64,
        pitch in 10.0..70.0f64,
        eave in 2.0..6.0f64,
        ov_eave in 0.0..1.2f64,
        ov_gable in 0.0..1.2f64,
    ) {
        let pts = [(0.0, 0.0), (w, 0.0), (w, d), (0.0, d)];
        let edges = pts.iter().enumerate().map(|(i, &(x, y))| {
            if i % 2 == 0 {
                edge(Point2::new(x, y), pitch, eave, ov_eave)
            } else {
                edge(Point2::new(x, y), 90.0, eave, ov_gable)
            }
        }).collect();
        let p = project(edges);
        let geos = roof(&p)?;
        let (lines, area) = totals(&geos);
        let c = pitch.to_radians().cos();
        let len = w + 2.0 * ov_gable;
        let slope = (d / 2.0 + ov_eave) / c;
        let want_area = 2.0 * len * slope;
        prop_assert!((area - want_area).abs() < CLOSED_TOL * want_area.max(1.0), "area {area} want {want_area}");
        let get = |k: &str| lines.get(k).copied().unwrap_or(0.0);
        prop_assert!((get("F") - len).abs() < CLOSED_TOL * len.max(1.0), "F {} want {len}", get("F"));
        prop_assert!((get("T") - 2.0 * len).abs() < CLOSED_TOL * len.max(1.0), "T {} want {}", get("T"), 2.0 * len);
        let verges = get("OL") + get("OR");
        prop_assert!((verges - 4.0 * slope).abs() < CLOSED_TOL * slope.max(1.0), "verges {verges} want {}", 4.0 * slope);
        prop_assert!((get("OL") - get("OR")).abs() < CLOSED_TOL * slope.max(1.0), "OL {} OR {}", get("OL"), get("OR"));
        prop_assert!(get("G") == 0.0 && get("K") == 0.0, "{lines:?}");
    }

    /// Shed roof on a rectangle (gables on the sides, wall at the top).
    #[test]
    fn shed_rectangle_closed_form(
        w in 2.0..20.0f64,
        d in 2.0..10.0f64,
        pitch in 5.0..60.0f64,
        ov in 0.0..1.0f64,
    ) {
        let edges = vec![
            edge(Point2::new(0.0, 0.0), pitch, 3.0, ov),
            edge(Point2::new(w, 0.0), 90.0, 3.0, ov),
            edge(Point2::new(w, d), 90.0, 3.0, ov),
            edge(Point2::new(0.0, d), 90.0, 3.0, ov),
        ];
        let p = project(edges);
        let geos = roof(&p)?;
        let (lines, area) = totals(&geos);
        let c = pitch.to_radians().cos();
        let len = w + 2.0 * ov;
        let slope = (d + 2.0 * ov) / c;
        prop_assert!((area - len * slope).abs() < CLOSED_TOL * area.max(1.0), "area {area} want {}", len * slope);
        let get = |k: &str| lines.get(k).copied().unwrap_or(0.0);
        prop_assert!((get("T") - len).abs() < CLOSED_TOL * len.max(1.0), "{lines:?}");
        prop_assert!((get("P") - len).abs() < CLOSED_TOL * len.max(1.0), "{lines:?}");
    }

    /// Adding a chimney or window never adds roof area.
    #[test]
    fn openings_only_remove_area(p in any_project()) {
        let mut bare = p.clone();
        bare.chimneys.clear();
        bare.windows.clear();
        let with = totals(&roof(&p)?).1;
        let without = totals(&roof(&bare)?).1;
        prop_assert!(with <= without + 1e-6, "with openings {with} > without {without}");
    }
}

/// Pushes a CCW polygon out by `d` with mitred corners.
fn offset(pts: &[Point2], d: f64) -> Vec<Point2> {
    let n = pts.len();
    let line = |i: usize| {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let len = a.distance(b);
        let (nx, ny) = ((b.y - a.y) / len, -(b.x - a.x) / len);
        (
            Point2::new(a.x + nx * d, a.y + ny * d),
            Point2::new(b.x - a.x, b.y - a.y),
        )
    };
    (0..n)
        .map(|i| {
            let (p0, d0) = line((i + n - 1) % n);
            let (p1, d1) = line(i);
            let den = d0.x * d1.y - d0.y * d1.x;
            let t = ((p1.x - p0.x) * d1.y - (p1.y - p0.y) * d1.x) / den;
            Point2::new(p0.x + d0.x * t, p0.y + d0.y * t)
        })
        .collect()
}

/// Area of a planar 3D polygon.
fn newell(poly: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for (i, a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn area3(poly: &[[f64; 3]]) -> f64 {
    let n = poly.len();
    let mut s = [0.0; 3];
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        s[0] += a[1] * b[2] - a[2] * b[1];
        s[1] += a[2] * b[0] - a[0] * b[2];
        s[2] += a[0] * b[1] - a[1] * b[0];
    }
    (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt() / 2.0
}

// ------------------------------------------- deductions larger than a face

/// A roof window of up to 6 x 6 m: larger than many faces, so its
/// deduction (the full `width x height`, as DACAD deducts it) can leave a
/// face with a negative area.
fn large_window() -> impl Strategy<Value = RoofWindow> {
    (0.5..10.0f64, 0.5..8.0f64, 0.4..6.0f64, 0.4..6.0f64).prop_map(|(x, y, width, height)| {
        RoofWindow {
            x,
            y,
            width,
            height,
        }
    })
}

/// Like [`any_project`], with windows up to 6 x 6 m.
fn overcut_project() -> impl Strategy<Value = Project> {
    (any_project(), prop::collection::vec(large_window(), 1..4)).prop_map(|(mut p, windows)| {
        p.windows = windows;
        p
    })
}

/// TEST-002: a face may end below zero (DACAD deducts a window's full
/// `width x height` whatever the face holds), but never silently. For each
/// part: some face is below `-OVERCUT_TOL` exactly when the part carries
/// `cut_exceeds_face`, the warning's value is the area missing below zero,
/// and it names the walls of those faces. This replaces what the ignored
/// `face_areas_are_not_negative` meant to guard (it forbids the DACAD
/// behaviour `cut_exceeds_face` documents, and its generator never draws a
/// window larger than a face, so it passes and guards nothing). The run
/// must draw negative faces, or it would guard nothing either.
#[test]
fn a_negative_face_area_always_carries_cut_exceeds_face() {
    use std::cell::Cell;
    use tectora_core::check::{OVERCUT_TOL, WarningKind};

    let mut runner = proptest::test_runner::TestRunner::new(config(256));
    let negative = Cell::new(0usize);
    let result = runner.run(&overcut_project(), |p| {
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        for (i, g) in geos.iter().enumerate() {
            let below: Vec<_> = g.faces.iter().filter(|f| f.area < -OVERCUT_TOL).collect();
            let warned: Vec<_> = g
                .warnings
                .iter()
                .filter(|w| w.kind == WarningKind::CutExceedsFace)
                .collect();
            if below.is_empty() {
                prop_assert!(
                    warned.is_empty(),
                    "part {i}: cut_exceeds_face {warned:?} with no face below zero\n{}",
                    describe(&p)
                );
                continue;
            }
            negative.set(negative.get() + 1);
            prop_assert_eq!(
                warned.len(),
                1,
                "part {}: faces {:?} below zero, warnings {:?}\n{}",
                i,
                below.iter().map(|f| f.area).collect::<Vec<_>>(),
                g.warnings,
                describe(&p)
            );
            let missing: f64 = below.iter().map(|f| -f.area).sum();
            prop_assert!(
                (warned[0].value - missing).abs() < 1e-9,
                "part {i}: warning value {} but {missing} m2 missing",
                warned[0].value
            );
            for f in below.iter().filter(|f| f.edge != usize::MAX) {
                prop_assert!(
                    warned[0].edges.contains(&f.edge),
                    "part {i}: wall {} of a face below zero not named in {:?}",
                    f.edge,
                    warned[0].edges
                );
            }
        }
        Ok(())
    });
    if let Err(e) = result {
        panic!("{e}");
    }
    assert!(
        negative.get() > 0,
        "no case drew a face below zero: the property guards nothing"
    );
}

// ------------------------------------------------------ check session file

/// Plan `check-session`, AC 9: whatever lies in a job's check file
/// (`.activity/<id>.check.json`: arbitrary bytes, or the plan's shape with
/// arbitrary values), an AI save never panics and is refused only with the
/// check session's own codes; a damaged or impossible file never locks the
/// job (fail open), and the job still loads afterwards.
fn check_file_value() -> impl Strategy<Value = serde_json::Value> {
    let num = prop_oneof![
        any::<u64>().prop_map(serde_json::Value::from),
        any::<i64>().prop_map(serde_json::Value::from),
        any::<f64>()
            .prop_filter("finite", |f| f.is_finite())
            .prop_map(serde_json::Value::from),
        Just(serde_json::Value::Null),
        ".{0,40}".prop_map(serde_json::Value::from),
    ];
    (
        num.clone(),
        num.clone(),
        num.clone(),
        num.clone(),
        any::<bool>(),
        any::<bool>(),
        0usize..300,
    )
        .prop_map(|(format, next, started, last, open, handed, findings)| {
            let finding = serde_json::json!({ "id": next, "check": 1, "summary": "x" });
            serde_json::json!({
                "format": format,
                "next_check": next,
                "next_finding": next,
                "cycle": { "checks_finished": next, "extra_rounds": 0, "handed_over": handed, "since_ms": started },
                "open": if open {
                    serde_json::json!({ "seq": next, "check_id": "c1-0123abcd", "actor": "Claude (check)",
                                        "started_ms": started, "last_call_ms": last,
                                        "design_digest": "", "evidence_digest": "", "summary": "s", "roof_check": null })
                } else { serde_json::Value::Null },
                "checks": [],
                "findings": vec![finding; findings],
                "unsure_confirmed": [],
                "events": []
            })
        })
}

fn save_beside_check_file(bytes: &[u8]) -> Result<(), TestCaseError> {
    use tectora_core::store::{CheckedSave, Store};
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-prop-check-file-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::new(dir.clone()).unwrap();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = store.save(None, &p).unwrap();
    std::fs::create_dir_all(store.activity_dir()).unwrap();
    std::fs::write(store.activity_dir().join(format!("{id}.check.json")), bytes).unwrap();
    let mut next = p.clone();
    next.parts[0].edges[0].overhang += 0.1;
    let r = catch_unwind(AssertUnwindSafe(|| {
        store.save_as_checked(&id, &next, "Claude", "Wider overhang", Some(&p))
    }));
    let _ = std::fs::remove_dir_all(&dir);
    match r {
        Err(_) => Err(TestCaseError::fail("the save panicked")),
        Ok(Ok(CheckedSave::Saved { .. })) => Ok(()),
        Ok(Ok(CheckedSave::Conflict { .. })) => Err(TestCaseError::fail("conflict")),
        Ok(Err(e)) if ["check_open", "fix_rounds_used"].contains(&e.code()) => Ok(()),
        Ok(Err(e)) => Err(TestCaseError::fail(format!("refused {}: {e}", e.code()))),
    }
}

proptest! {
    #![proptest_config(config(64))]

    #[test]
    fn any_bytes_as_check_file_never_panic_or_lock_the_job(
        bytes in proptest::collection::vec(any::<u8>(), 0..2048),
    ) {
        save_beside_check_file(&bytes)?;
    }

    #[test]
    fn any_check_file_shaped_json_never_panics_a_save(v in check_file_value()) {
        save_beside_check_file(&serde_json::to_vec(&v).unwrap())?;
    }
}

// ------------------------------------- check session: legal calls at limits

/// One call of the check session, with what it carries.
#[derive(Debug, Clone)]
enum CheckOp {
    Start,
    /// A finding with every text at `chars` characters of `ch`, on a
    /// target of kind `target` (0 none, 1 wall, 2 the out-of-range
    /// reading, 3 the sheet).
    Report {
        chars: usize,
        ch: char,
        target: u8,
        note: bool,
    },
    /// A finish: 0 passes, 1 a scale slip (`sheet_mm` 0.5), 2 every
    /// reading off, 3 counts off, 4 the scale not checked; earlier
    /// findings answered `resolved` when `resolve`.
    Finish {
        how: u8,
        resolve: bool,
        chars: usize,
        ch: char,
    },
    Cancel,
    Accept,
    UserSave,
    AiSave,
}

fn check_op() -> impl Strategy<Value = CheckOp> {
    let ch = prop_oneof![Just('\u{1F3E0}'), Just('"'), Just('ř'), Just('a')];
    prop_oneof![
        3 => Just(CheckOp::Start),
        6 => (0usize..2500, ch.clone(), 0u8..4, any::<bool>())
            .prop_map(|(chars, ch, target, note)| CheckOp::Report { chars, ch, target, note }),
        3 => (0u8..5, any::<bool>(), 0usize..1200, ch)
            .prop_map(|(how, resolve, chars, ch)| CheckOp::Finish { how, resolve, chars, ch }),
        1 => Just(CheckOp::Cancel),
        1 => Just(CheckOp::Accept),
        1 => Just(CheckOp::UserSave),
        1 => Just(CheckOp::AiSave),
    ]
}

/// The job of the property: the gable with a roof plan at 1:100, a reading
/// kept and flagged out of its range (300 000) and 60 more readings.
fn check_property_job() -> Project {
    use tectora_core::model::{Evidence, EvidenceSheet, Reading, ReadingKind, SheetRole};
    let mut p = tectora_core::examples::find("gable").unwrap().project();
    let reading = |id: u32, kind: ReadingKind, value: f64| Reading {
        id,
        kind,
        value,
        text: format!("{value}"),
        sheet: Some(0),
        at_sheet_mm: Some([100.0, 200.0]),
        part: Some(0),
        wall: Some(0),
        pitch_deg: None,
        unsure: false,
        note: String::new(),
    };
    let mut readings = vec![reading(1, ReadingKind::EaveHeight, 300_000.0)];
    readings.extend((2..=61).map(|id| reading(id, ReadingKind::RoofArea, 100.0)));
    p.evidence = Some(Evidence {
        sheets: vec![EvidenceSheet {
            file: "roofplan.pdf".into(),
            page: 0,
            role: SheetRole::RoofPlan,
            title: String::new(),
            scale: Some(100.0),
            origin_sheet_mm: None,
        }],
        readings,
        next_reading_id: 62,
    });
    p
}

fn run_check_ops(ops: &[CheckOp]) -> Result<(), TestCaseError> {
    use tectora_core::checksession::*;
    use tectora_core::store::{Store, now_ms};
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("tectora-prop-check-ops-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::new(dir.clone()).unwrap();
    let id = store.save(None, &check_property_job()).unwrap();
    let mut handle: Option<String> = None;
    let mut readings: Vec<u32> = Vec::new();
    let mut result = Ok(());
    for op in ops {
        let ok = match op.clone() {
            CheckOp::Start => store
                .start_check(&id, "Claude (check)", "Checking")
                .map(|s| {
                    readings = s
                        .project
                        .evidence
                        .as_ref()
                        .map(|e| e.readings.iter().map(|r| r.id).collect())
                        .unwrap_or_default();
                    handle = Some(s.check.check_id);
                })
                .is_ok(),
            CheckOp::Report {
                chars,
                ch,
                target,
                note,
            } => {
                let Some(h) = handle.clone() else { continue };
                let text: String = std::iter::repeat_n(ch, chars).collect();
                let mut t = FindingTarget::default();
                match target {
                    1 => {
                        t.part = Some(0);
                        t.wall = Some(0);
                    }
                    2 => t.reading = Some(1),
                    3 => t.sheet = Some(0),
                    _ => {}
                }
                store
                    .report_finding(
                        &h,
                        NewFinding {
                            severity: if note {
                                Severity::Note
                            } else {
                                Severity::Error
                            },
                            checklist: ChecklistItem::Outline,
                            summary: text.clone(),
                            detail: text.clone(),
                            about: Some(text.clone()),
                            target: t,
                            drawing: Some(DrawingRef {
                                file: text.clone(),
                                page: 9999,
                                at_sheet_mm: Some([-99_999.123_456_789, 99_999.987_654_321]),
                            }),
                            expected: Some(-99_999.123_456_789_02),
                            actual: Some(99_999.987_654_321),
                            unit: Some(Unit::M),
                        },
                    )
                    .is_ok()
            }
            CheckOp::Finish {
                how,
                resolve,
                chars,
                ch,
            } => {
                let Some(h) = handle.clone() else { continue };
                let text: String = std::iter::repeat_n(ch, chars.max(1)).collect();
                let file = match store.read_check(&id) {
                    CheckRead::File(f) => *f,
                    _ => continue,
                };
                let reported: Vec<ChecklistItem> = file
                    .findings
                    .iter()
                    .filter(|f| file.open.as_ref().is_some_and(|o| o.seq == f.check))
                    .map(|f| f.checklist)
                    .collect();
                let checklist = CHECKLIST
                    .iter()
                    .map(|&item| ChecklistAnswer {
                        item,
                        result: if reported.contains(&item) {
                            AnswerResult::Finding
                        } else if how == 4 && item == ChecklistItem::Scale {
                            AnswerResult::CannotCheck
                        } else {
                            AnswerResult::Ok
                        },
                        note: text.clone(),
                        sheet: Some(0),
                        dimensions: if how == 1 {
                            vec![
                                Dimension {
                                    written_m: 100.0,
                                    sheet_mm: 0.5,
                                },
                                Dimension {
                                    written_m: 10.0,
                                    sheet_mm: 100.0,
                                },
                            ]
                        } else {
                            vec![
                                Dimension {
                                    written_m: 10.0,
                                    sheet_mm: 100.0,
                                },
                                Dimension {
                                    written_m: 8.0,
                                    sheet_mm: 80.0,
                                },
                            ]
                        },
                        counted: Some(Counted {
                            dormers: if how == 3 { 7 } else { 0 },
                            windows: 0,
                            chimneys: 0,
                        }),
                    })
                    .collect();
                let input = FinishInput {
                    summary: text.clone(),
                    checklist,
                    readings: readings
                        .iter()
                        .map(|&r| Reread {
                            id: r,
                            value: Some(if how == 2 {
                                3.0
                            } else if r == 1 {
                                99_999.0
                            } else {
                                100.0
                            }),
                            text: text.clone(),
                            cannot_read: false,
                            note: text.clone(),
                        })
                        .collect(),
                    rechecked: file
                        .earlier_findings()
                        .iter()
                        .map(|f| RecheckAnswer {
                            finding: f.id,
                            resolved: resolve,
                            note: text.clone(),
                        })
                        .collect(),
                };
                store
                    .finish_check(&h, input)
                    .map(|o| {
                        let stored = store
                            .read_check(&id)
                            .file()
                            .map(|f| f.open_findings().count());
                        assert_eq!(
                            stored,
                            Some(o.outcome.findings_open),
                            "findings_open is what is stored"
                        );
                    })
                    .is_ok()
            }
            CheckOp::Cancel => store.cancel_check(&id, "Codex", "chat closed").is_ok(),
            CheckOp::Accept => store.mark_reviewed(&id, now_ms()).is_ok(),
            CheckOp::UserSave => {
                let base = store.load(&id).unwrap();
                let mut next = base.clone();
                next.parts[0].edges[1].overhang += 0.01;
                store.save_checked(&id, &next, &base).is_ok()
            }
            CheckOp::AiSave => {
                let base = store.load(&id).unwrap();
                let mut next = base.clone();
                next.parts[0].edges[0].overhang += 0.01;
                store
                    .save_as_checked(&id, &next, "Claude", "Wider overhang", Some(&base))
                    .is_ok()
            }
        };
        let read = store.read_check(&id);
        match (&read, ok) {
            (CheckRead::Missing, _) => {}
            (CheckRead::File(f), _) => {
                if f.findings.len() > MAX_FINDINGS_KEPT
                    || f.findings.iter().any(|x| x.id >= f.next_finding)
                {
                    result = Err(TestCaseError::fail(format!("after {op:?}: limits broken")));
                    break;
                }
            }
            (other, _) => {
                result = Err(TestCaseError::fail(format!(
                    "after {op:?} (ok: {ok}) the check file reads as {other:?}"
                )));
                break;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    result
}

proptest! {
    #![proptest_config(config(24))]

    /// fix-r1 F1 (TEST-001, ARCH-001, ERR-001): whatever sequence of legal
    /// check calls, texts at their limits in 4-byte characters and escaped
    /// quotes, a scale slip, a job reading out of its range: after every
    /// call the check file the store wrote reads back as a file, within its
    /// limits, and `findings_open` of a finish is what the file holds.
    #[test]
    fn any_sequence_of_check_calls_writes_a_file_that_reads_back(
        ops in proptest::collection::vec(check_op(), 1..40),
    ) {
        run_check_ops(&ops)?;
    }
}

// ------------------------------------------------- joined jobs on the plan

/// One building of [`joined_job`]: a rectangle or an L at `(x, y)`,
/// `w × d`, eave `h`, walls 40° or (on the ends) gables.
fn joined_building(
    (x, y, w, d, h): (f64, f64, f64, f64, f64),
    l_shape: bool,
    gables: (bool, bool),
) -> RoofPart {
    let pts: Vec<(f64, f64)> = if l_shape {
        vec![
            (x, y),
            (x + w, y),
            (x + w, y + d / 2.0),
            (x + w / 2.0, y + d / 2.0),
            (x + w / 2.0, y + d),
            (x, y + d),
        ]
    } else {
        vec![(x, y), (x + w, y), (x + w, y + d), (x, y + d)]
    };
    let n = pts.len();
    let edges = pts
        .iter()
        .enumerate()
        .map(|(i, &(px, py))| {
            // The rectangle's ends (walls 1 and 3) may be gables.
            let gable = !l_shape && ((i == 1 && gables.0) || (i == 3 && gables.1));
            edge(Point2::new(px, py), if gable { 90.0 } else { 40.0 }, h, 0.5)
        })
        .collect::<Vec<_>>();
    debug_assert_eq!(edges.len(), n);
    RoofPart {
        height: None,
        name: "B".into(),
        edges,
    }
}

/// Two or three buildings, the others touching or overlapping the first,
/// turned by `turn` degrees and rounded to millimetres.
fn joined_job() -> impl Strategy<Value = Project> {
    let size = (6.0..14.0f64, 5.0..10.0f64, 2.0..5.0f64);
    (
        size.clone(),
        (
            3.0..8.0f64,
            3.0..8.0f64,
            2.0..5.0f64,
            -1.0..1.5f64,
            -2.0..6.0f64,
        ),
        prop::option::of((3.0..6.0f64, 3.0..6.0f64, 2.0..5.0f64, -1.0..1.0f64)),
        (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()),
        0.0..360.0f64,
    )
        .prop_map(
            |((w, d, h), (w2, d2, h2, overlap, dy), third, (l1, l2, g1, g2), turn)| {
                let mut p = Project::new("joined");
                p.parts
                    .push(joined_building((0.0, 0.0, w, d, h), l1, (g1, g2)));
                // The second one at the first's right wall, touching it or
                // reaching into it by `overlap`.
                p.parts.push(joined_building(
                    (w - overlap.max(0.0), dy, w2, d2, h2),
                    l2,
                    (g2, g1),
                ));
                if let Some((w3, d3, h3, over)) = third {
                    // The third one on the first's back wall.
                    p.parts.push(joined_building(
                        (w / 4.0, d - over.max(0.0), w3, d3, h3),
                        false,
                        (g1, false),
                    ));
                }
                let (s, c) = turn.to_radians().sin_cos();
                let mm = |v: f64| (v * 1000.0).round() / 1000.0;
                for e in p.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
                    let (x, y) = (e.start.x, e.start.y);
                    e.start = Point2::new(mm(x * c - y * s), mm(x * s + y * c));
                }
                p
            },
        )
}

/// What a joined job gives, by building: area, line totals, warning kinds
/// (`far_from_origin` left out: it says where the job lies).
fn joined_figures(geos: &[RoofGeometry]) -> Vec<(f64, BTreeMap<String, f64>, Vec<String>)> {
    geos.iter()
        .map(|g| {
            let (lines, area) = totals(std::slice::from_ref(g));
            let mut kinds: Vec<String> = g
                .warnings
                .iter()
                .filter(|w| w.kind != tectora_core::check::WarningKind::FarFromOrigin)
                .map(|w| format!("{:?}", w.kind))
                .collect();
            kinds.sort();
            (area, lines, kinds)
        })
        .collect()
}

proptest! {
    #![proptest_config(config(64))]

    /// Audit 2026-12-13 MATH-001/MATH-002: a joined job gives the same
    /// figures wherever it lies on the plan (any real offset within
    /// ±5 km), building by building.
    #[test]
    fn joined_jobs_do_not_depend_on_their_position(
        p in joined_job(),
        dx in -5000.0..5000.0f64,
        dy in -5000.0..5000.0f64,
    ) {
        let a = joined_figures(&run(&p).map_err(|e| fail(&p, e))?);
        let mut q = p.clone();
        for e in q.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
            e.start = Point2::new(e.start.x + dx, e.start.y + dy);
        }
        let b = joined_figures(&run(&q).map_err(|e| fail(&q, e))?);
        prop_assert_eq!(a.len(), b.len());
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            prop_assert!((x.0 - y.0).abs() < 1e-6, "building {}: area {} vs {} moved by ({}, {})\n{}", i, x.0, y.0, dx, dy, describe(&p));
            let codes: std::collections::BTreeSet<&String> = x.1.keys().chain(y.1.keys()).collect();
            for c in codes {
                let (u, v) = (x.1.get(c).copied().unwrap_or(0.0), y.1.get(c).copied().unwrap_or(0.0));
                prop_assert!((u - v).abs() < 1e-6, "building {}: {} {} vs {} moved by ({}, {})\n{}", i, c, u, v, dx, dy, describe(&p));
            }
            prop_assert_eq!(&x.2, &y.2, "building {} moved by ({}, {})\n{}", i, dx, dy, describe(&p));
        }
    }
}

/// One building of 4 to 10 walls ([`orthogonal_outline`], any
/// definitions), turned by any angle and rounded to the millimetre.
fn one_building() -> impl Strategy<Value = Project> {
    (
        orthogonal_outline()
            .prop_filter("4 to 10 walls", |pts| pts.len() <= 10)
            .prop_flat_map(defs),
        0.0..360.0f64,
    )
        .prop_map(|(edges, turn)| {
            let mut p = project(edges);
            let (s, c) = turn.to_radians().sin_cos();
            let mm = |v: f64| (v * 1000.0).round() / 1000.0;
            for e in p.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
                let (x, y) = (e.start.x, e.start.y);
                e.start = Point2::new(mm(x * c - y * s), mm(x * s + y * c));
            }
            p
        })
}

proptest! {
    #![proptest_config(config(64))]

    /// Round 3 HUNT-202: a job of one building gives the same figures
    /// wherever it lies (any offset within ±2 km); it was calculated where
    /// drawn and its area grew with the distance from the origin.
    #[test]
    fn a_single_building_does_not_depend_on_its_position(
        p in one_building(),
        dx in -2000.0..2000.0f64,
        dy in -2000.0..2000.0f64,
    ) {
        let a = joined_figures(&run(&p).map_err(|e| fail(&p, e))?);
        let mut q = p.clone();
        for e in q.parts.iter_mut().flat_map(|part| part.edges.iter_mut()) {
            e.start = Point2::new(e.start.x + dx, e.start.y + dy);
        }
        let b = joined_figures(&run(&q).map_err(|e| fail(&q, e))?);
        prop_assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            prop_assert!((x.0 - y.0).abs() < 1e-6, "area {} vs {} moved by ({}, {})\n{}", x.0, y.0, dx, dy, describe(&p));
            let codes: std::collections::BTreeSet<&String> = x.1.keys().chain(y.1.keys()).collect();
            for c in codes {
                let (u, v) = (x.1.get(c).copied().unwrap_or(0.0), y.1.get(c).copied().unwrap_or(0.0));
                prop_assert!((u - v).abs() < 1e-6, "{} {} vs {} moved by ({}, {})\n{}", c, u, v, dx, dy, describe(&p));
            }
            prop_assert_eq!(&x.2, &y.2, "moved by ({}, {})\n{}", dx, dy, describe(&p));
        }
    }
}

/// The job as JSON, for a failure's message: the shrunk job can be saved
/// as a `.tectora` file from it.
fn job_json(p: &Project) -> String {
    serde_json::to_string(p).unwrap_or_default()
}

proptest! {
    #![proptest_config(config(32))]

    /// Audit 2026-12-13 round 2 (plan D2, property b): a joined job gives
    /// the same figures building by building in each of its eight axis
    /// poses (quarter turns, each mirrored): areas within 0.1 m², line
    /// totals within 0.1 m, the same warning kinds (a mirror's left verges
    /// are the job's right ones).
    #[test]
    fn joined_jobs_do_not_depend_on_their_orientation(p in joined_job()) {
        use support::pose;
        let want = pose::figures(&run(&p).map_err(|e| fail(&p, e))?);
        for k in 1..8 {
            let q = pose::pose(&p, k);
            let got = pose::figures(&run(&q).map_err(|e| fail(&q, e))?);
            let got = if k >= 4 { pose::unmirrored(&got) } else { got };
            if let Err(e) = pose::same(&got, &want, 0.1, 0.1) {
                return Err(fail(&p, format!("pose {k}: {e}\n{}", job_json(&p))));
            }
        }
    }

    /// Plan D1, property c: a building far from a joined job (its own
    /// group) changes nothing of the job's figures.
    #[test]
    fn a_far_building_changes_nothing_of_a_joined_job(
        p in joined_job(),
        (fx, fy) in (40.0..200.0f64, -200.0..200.0f64),
        (w, d, h) in (4.0..12.0f64, 4.0..9.0f64, 2.0..5.0f64),
        gables in (any::<bool>(), any::<bool>()),
    ) {
        use support::pose;
        let want = pose::figures(&run(&p).map_err(|e| fail(&p, e))?);
        let mut q = p.clone();
        q.parts.push(joined_building((fx, fy, w, d, h), false, gables));
        let got = pose::figures(&run(&q).map_err(|e| fail(&q, e))?);
        let n = want.len();
        if let Err(e) = pose::same(&got[..n].to_vec(), &want, 1e-6, 1e-6) {
            return Err(fail(&q, format!("{e}\n{}", job_json(&q))));
        }
    }
}

// ------------------------------------- the oracle: a plan-grid measure

/// One building of [`truth`]: its eave outline (walls widened by the
/// overhangs), its walls and its eave planes (side, outline edge, slope);
/// a gable has no plane.
struct Measured {
    dom: [f64; 4],
    walls: [f64; 4],
    planes: Vec<(usize, f64, f64, f64)>,
}

/// The height and `1 / cos(pitch)` of the building's roof over a plan
/// point: the lowest of its eave planes.
fn roof_at(b: &Measured, x: f64, y: f64) -> (f64, f64) {
    let mut best = (f64::INFINITY, 1.0);
    for &(side, h, tan, sec) in &b.planes {
        let d = match side {
            0 => y - b.dom[2],
            1 => b.dom[1] - x,
            2 => b.dom[3] - y,
            _ => x - b.dom[0],
        };
        let z = h + d * tan;
        if z < best.0 {
            best = (z, sec);
        }
    }
    best
}

fn measured(part: &RoofPart) -> Measured {
    let pts: Vec<Point2> = part.edges.iter().map(|e| e.start).collect();
    let (x0, x1) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.x), a.1.max(p.x)));
    let (y0, y1) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
    let mut ov = [0.0; 4];
    let mut planes = Vec::new();
    for (i, e) in part.edges.iter().enumerate() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        // 0 bottom, 1 right, 2 top, 3 left.
        let side = if (a.y - b.y).abs() < 1e-9 {
            if (a.y - y0).abs() < 1e-9 { 0 } else { 2 }
        } else if (a.x - x0).abs() < 1e-9 {
            3
        } else {
            1
        };
        ov[side] = e.overhang;
        if e.pitch_deg < 89.99 {
            let r = e.pitch_deg.to_radians();
            planes.push((side, e.eave_height, r.tan(), 1.0 / r.cos()));
        }
    }
    Measured {
        dom: [x0 - ov[3], x1 + ov[1], y0 - ov[0], y1 + ov[2]],
        walls: [x0, x1, y0, y1],
        planes,
    }
}

/// The roof area of each building of a job of axis-parallel rectangles,
/// measured on a plan grid of about 1 cm (a port of the round-2
/// reviewers' `tests/math/truth.py`): a building's roof is the lowest of
/// its eave planes over its eave outline, and a point of it is not counted
/// where it lies inside another building's walls and under that
/// building's roof. The cells tile each eave outline exactly.
fn truth(p: &Project) -> Vec<f64> {
    let bs: Vec<Measured> = p.parts.iter().map(measured).collect();
    let mut out = Vec::new();
    for (i, b) in bs.iter().enumerate() {
        let nx = ((b.dom[1] - b.dom[0]) / 0.01).round().max(1.0) as usize;
        let ny = ((b.dom[3] - b.dom[2]) / 0.01).round().max(1.0) as usize;
        let (hx, hy) = (
            (b.dom[1] - b.dom[0]) / nx as f64,
            (b.dom[3] - b.dom[2]) / ny as f64,
        );
        let mut sum = 0.0;
        for ix in 0..nx {
            let x = b.dom[0] + (ix as f64 + 0.5) * hx;
            for iy in 0..ny {
                let y = b.dom[2] + (iy as f64 + 0.5) * hy;
                let (z, sec) = roof_at(b, x, y);
                let hidden = bs.iter().enumerate().any(|(j, o)| {
                    j != i
                        && x >= o.walls[0]
                        && x <= o.walls[1]
                        && y >= o.walls[2]
                        && y <= o.walls[3]
                        && z < roof_at(o, x, y).0
                });
                if !hidden {
                    sum += sec;
                }
            }
        }
        out.push(sum * hx * hy);
    }
    out
}

/// A building's eave planes as `z = c + gx x + gy y`: `(gx, gy, c)`.
fn plane_terms(b: &Measured) -> Vec<(f64, f64, f64)> {
    b.planes
        .iter()
        .map(|&(side, h, tan, _)| match side {
            0 => (0.0, tan, h - b.dom[2] * tan),
            1 => (-tan, 0.0, h + b.dom[1] * tan),
            2 => (0.0, -tan, h + b.dom[3] * tan),
            _ => (tan, 0.0, h - b.dom[0] * tan),
        })
        .collect()
}

/// Plan addendum r2f: true when a plane of one building and a plane of
/// another have the same gradient, lie at most 0.10 m apart in height and
/// the two eave outlines overlap in plan. There the core reads a roof
/// hovering within 5 cm (square to the face) over another as not built
/// and counts the plan once, where the grid measure counts both layers;
/// `roofs_nearly_in_one_plane_are_counted_once` pins those figures.
fn nearly_one_plane(p: &Project) -> bool {
    let bs: Vec<Measured> = p.parts.iter().map(measured).collect();
    bs.iter().enumerate().any(|(i, a)| {
        bs.iter().enumerate().skip(i + 1).any(|(_, b)| {
            let overlap = a.dom[0].max(b.dom[0]) < a.dom[1].min(b.dom[1])
                && a.dom[2].max(b.dom[2]) < a.dom[3].min(b.dom[3]);
            overlap
                && plane_terms(a).iter().any(|u| {
                    plane_terms(b).iter().any(|v| {
                        (u.0 - v.0).abs() <= 1e-6
                            && (u.1 - v.1).abs() <= 1e-6
                            && (u.2 - v.2).abs() <= 0.10
                    })
                })
        })
    })
}

/// Two axis-parallel rectangles of [`joined_job`] (not turned, no L).
fn two_rectangles() -> impl Strategy<Value = Project> {
    (
        (6.0..14.0f64, 5.0..10.0f64, 2.0..5.0f64),
        (
            3.0..8.0f64,
            3.0..8.0f64,
            2.0..5.0f64,
            -1.0..1.5f64,
            -2.0..6.0f64,
        ),
        (any::<bool>(), any::<bool>()),
    )
        .prop_map(|((w, d, h), (w2, d2, h2, overlap, dy), (g1, g2))| {
            let mm = |v: f64| (v * 1000.0).round() / 1000.0;
            let mut p = Project::new("joined");
            p.parts.push(joined_building(
                (0.0, 0.0, mm(w), mm(d), mm(h)),
                false,
                (g1, g2),
            ));
            p.parts.push(joined_building(
                (mm(w - overlap.max(0.0)), mm(dy), mm(w2), mm(d2), mm(h2)),
                false,
                (g2, g1),
            ));
            p
        })
}

proptest! {
    #![proptest_config(config(8))]

    /// Plan D3, property d (the oracle): for two axis-parallel rectangles
    /// each building's area is the plan-grid measure of [`truth`] within
    /// 0.5 m². Jobs with roofs nearly in one plane ([`nearly_one_plane`])
    /// are left out: the core counts the plan there once, by its own
    /// reading, pinned in `position_cases.rs`
    /// `roofs_nearly_in_one_plane_are_counted_once`.
    #[test]
    fn two_joined_rectangles_have_the_measured_areas(p in two_rectangles()) {
        prop_assume!(!nearly_one_plane(&p));
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        let want = truth(&p);
        for (i, (g, w)) in geos.iter().zip(&want).enumerate() {
            let a = support::pose::area(g);
            if g.error.is_some() || (a - w).abs() > 0.5 {
                return Err(fail(&p, format!(
                    "building {i}: area {a:.3}, measured {w:.3}, error {:?}\n{}",
                    g.error, job_json(&p)
                )));
            }
        }
    }
}

proptest! {
    #![proptest_config(config(64))]

    /// Round 3 MATH-001 (rule 5a): two gabled or hipped rectangles carry
    /// no shed-top line (P) of 0.5 m or more; a ridge the join booked as
    /// two shed tops is a ridge. A gable on a long wall makes the roof a
    /// shed roof with its own shed top (P), so gables stand on short walls
    /// only.
    #[test]
    fn two_gabled_or_hipped_rectangles_have_no_shed_top(p in two_rectangles()) {
        prop_assume!(p.parts.iter().all(|part| {
            let n = part.edges.len();
            let len = |i: usize| part.edges[i].start.distance(part.edges[(i + 1) % n].start);
            (0..n).all(|i| part.edges[i].pitch_deg < 90.0 || len(i) <= len((i + 1) % n) + 1e-9)
        }));
        let geos = run(&p).map_err(|e| fail(&p, e))?;
        for (i, g) in geos.iter().enumerate() {
            if let Some(l) = g.lines.iter().find(|l| l.dacad_code() == "P" && l.length() >= 0.5) {
                return Err(fail(&p, format!(
                    "building {i}: P {:.3} m from {:?} to {:?}\n{}",
                    l.length(), l.a, l.b, job_json(&p)
                )));
            }
        }
    }
}

#[test]
fn the_grid_measure_of_one_hipped_house_is_its_plan_over_the_cosine() {
    // A uniform pitch: the roof's area is the eave outline's area over
    // cos(pitch), whatever the faces.
    let mut p = Project::new("one");
    p.parts.push(joined_building(
        (0.0, 0.0, 9.0, 6.0, 3.0),
        false,
        (false, false),
    ));
    let want = 10.0 * 7.0 / 40f64.to_radians().cos();
    let got = truth(&p)[0];
    assert!((got - want).abs() < 1e-6, "{got} vs {want}");
}

#[test]
fn the_oracle_leaves_out_roofs_nearly_in_one_plane() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/audit_r2/near_plane.tectora"
    );
    let p: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert!(nearly_one_plane(&p));
    let mut apart = p.clone();
    for e in &mut apart.parts[1].edges {
        e.eave_height -= 0.2;
    }
    assert!(!nearly_one_plane(&apart));
}
