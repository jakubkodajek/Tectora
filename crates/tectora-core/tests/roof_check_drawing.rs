//! The roof check's drawing rules (`roofcheck/drawing.rs`, plan
//! "Where each check lives", AC 4) with a synthetic `DrawnLines`: a list of
//! sheet segments and a sampled share (the fraction of a segment within
//! `tol_mm` of a drawn segment). No PDF is read here; the MCP crate's
//! `check.rs` runs the same roof plan through a real PDF.
//!
//! The plan places these as unit tests in `roofcheck/drawing.rs`; they are
//! an integration test so the test engineer adds no production file. They
//! go through the public `roofcheck::run`.
//!
//! Sheet transform, as `view_drawing`'s overlay: `sheet = origin + (x*k,
//! -y*k)`, `k = 1000 / scale` (sheet mm, y down).

mod support;

use std::sync::Mutex;

use serde_json::{Value, json};
use support::buildings::near;
use support::*;
use tectora_core::Project;
use tectora_core::commands;
use tectora_core::roofcheck::{DrawnLines, SheetFit, SheetLines, run};
use tectora_core::store::Attachment;

type Seg = ([f64; 2], [f64; 2]);

/// Drawn segments on the sheet (mm) and a log of every query.
struct Drawing {
    segs: Vec<Seg>,
    asked: Mutex<Vec<(Seg, f64)>>,
}

impl Drawing {
    fn new(segs: Vec<Seg>) -> Self {
        Self {
            segs,
            asked: Mutex::new(Vec::new()),
        }
    }
}

fn dist_to_seg(p: [f64; 2], (a, b): Seg) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    };
    let (x, y) = (a[0] + t * dx, a[1] + t * dy);
    (p[0] - x).hypot(p[1] - y)
}

impl DrawnLines for Drawing {
    fn share(&self, a: [f64; 2], b: [f64; 2], tol_mm: f64) -> f64 {
        self.asked.lock().unwrap().push(((a, b), tol_mm));
        const N: usize = 400;
        let on = (0..N)
            .filter(|&i| {
                let t = (i as f64 + 0.5) / N as f64;
                let p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                self.segs.iter().any(|&s| dist_to_seg(p, s) <= tol_mm)
            })
            .count();
        on as f64 / N as f64
    }
}

const ORIGIN: [f64; 2] = [50.0, 200.0];

/// Model metres to sheet mm at `scale`.
fn sheet(scale: f64, (x, y): (f64, f64)) -> [f64; 2] {
    let k = 1000.0 / scale;
    [ORIGIN[0] + x * k, ORIGIN[1] - y * k]
}

/// A model segment in metres.
type ModelSeg = ((f64, f64), (f64, f64));

fn segs(scale: f64, model: &[ModelSeg]) -> Vec<Seg> {
    model
        .iter()
        .map(|&(a, b)| (sheet(scale, a), sheet(scale, b)))
        .collect()
}

/// The 10 × 8 m hip at 40°, eaves 3 m, overhang 0.5 m.
fn hip_10x8() -> Project {
    rect(10.0, 8.0, [(40.0, 3.0, 0.5); 4])
}

/// Its roof plan: eave outline (walls pushed out 0.5 m), the ridge at
/// `ridge_y` and four hips from the eave corners to the ridge ends.
fn roof_plan(ridge_y: f64) -> Vec<((f64, f64), (f64, f64))> {
    let (x0, y0, x1, y1) = (-0.5, -0.5, 10.5, 8.5);
    let (r0, r1) = ((4.0, ridge_y), (6.0, ridge_y));
    vec![
        ((x0, y0), (x1, y0)),
        ((x1, y0), (x1, y1)),
        ((x1, y1), (x0, y1)),
        ((x0, y1), (x0, y0)),
        (r0, r1),
        ((x0, y0), r0),
        ((x0, y1), r0),
        ((x1, y0), r1),
        ((x1, y1), r1),
    ]
}

fn with_sheet(p: &Project, scale: f64) -> Project {
    let mut v = serde_json::to_value(p).unwrap();
    v["evidence"] = json!({
        "sheets": [{ "file": "roof.pdf", "page": 0, "role": "roof_plan", "title": "Roof plan",
                     "scale": scale, "origin_sheet_mm": ORIGIN }],
        "readings": [],
    });
    Project::from_json(&v.to_string()).unwrap()
}

fn attached() -> Vec<Attachment> {
    vec![Attachment {
        name: "roof.pdf".into(),
        size: 1000,
        modified_ms: 0,
    }]
}

/// The check of `p` against `drawing` at `scale`.
fn checked(p: &Project, drawing: &Drawing, scale: f64) -> Value {
    let p = with_sheet(p, scale);
    let roofs = commands::generate(&p);
    let fit = SheetFit {
        scale,
        origin_sheet_mm: ORIGIN,
    };
    let v = serde_json::to_value(run(
        &p,
        &roofs,
        &attached(),
        &[(0, fit, SheetLines::Lines(drawing))],
    ))
    .unwrap();
    assert_eq!(v["checked"]["sheets"][0]["lines_read"], true, "{v:#}");
    v
}

fn with_code(v: &Value, code: &str) -> Vec<Value> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["code"] == code)
        .cloned()
        .collect()
}

fn kind_item(v: &Value, code: &str, kind: &str) -> Vec<Value> {
    with_code(v, code)
        .into_iter()
        .filter(|i| i["detail"] == kind)
        .collect()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("a number: {v}"))
}

// ------------------------------------------------------------------ AC 4

#[test]
fn ac4_the_exact_roof_plan_puts_every_wall_and_roof_line_on_the_drawing() {
    let d = Drawing::new(segs(100.0, &roof_plan(4.0)));
    let v = checked(&hip_10x8(), &d, 100.0);
    let outline = with_code(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4, "{v:#}");
    for i in &outline {
        assert_eq!(i["group"], "drawing");
        assert_eq!(i["status"], "ok", "{i}");
        assert!(f(&i["actual"]) >= 0.95, "{i}");
        assert_eq!(i["on"], "eave", "{i}");
        assert_eq!(i["target"]["part"], 0);
        assert_eq!(i["target"]["sheet"], 0);
        assert!(i["target"]["wall"].is_u64(), "{i}");
        near("threshold", f(&i["threshold"]), 0.5, 1e-9);
    }
    for kind in ["ridge", "hip"] {
        let agg = kind_item(&v, "roof_lines_on_drawing", kind);
        assert_eq!(agg.len(), 1, "{kind}: {v:#}");
        assert_eq!(agg[0]["status"], "ok", "{}", agg[0]);
        assert_eq!(agg[0]["below"], 0, "{}", agg[0]);
        assert!(f(&agg[0]["actual"]) >= 0.95, "{}", agg[0]);
    }
    assert_eq!(kind_item(&v, "roof_lines_on_drawing", "hip")[0]["lines"], 4);
    assert_eq!(
        kind_item(&v, "roof_lines_on_drawing", "ridge")[0]["lines"],
        1
    );
    assert!(with_code(&v, "roof_line_on_drawing").is_empty(), "{v:#}");
}

#[test]
fn ac4_a_ridge_shifted_half_a_metre_flags_the_ridge_and_all_four_hips() {
    let d = Drawing::new(segs(100.0, &roof_plan(4.5)));
    let v = checked(&hip_10x8(), &d, 100.0);
    // The outline still matches.
    for i in with_code(&v, "outline_on_drawing") {
        assert_eq!(i["status"], "ok", "{i}");
    }
    for (kind, n) in [("ridge", 1), ("hip", 4)] {
        let agg = kind_item(&v, "roof_lines_on_drawing", kind);
        assert_eq!(agg.len(), 1, "{kind}: {v:#}");
        assert_eq!(agg[0]["status"], "warning", "{}", agg[0]);
        assert_eq!(agg[0]["below"], n, "{}", agg[0]);
        let each = kind_item(&v, "roof_line_on_drawing", kind);
        assert_eq!(each.len(), n as usize, "{kind}: {v:#}");
        for i in &each {
            assert_eq!(i["status"], "warning", "{i}");
            assert!(f(&i["actual"]) < 0.5, "{i}");
            assert!(i["a"].is_array() && i["b"].is_array(), "{i}");
            assert!(f(&i["length"]) > 0.0, "{i}");
            assert_eq!(i["target"]["sheet"], 0);
        }
    }
    assert_eq!(v["status"], "warning");
}

#[test]
fn ac4_a_drawing_of_the_wall_lines_only_is_on_wall() {
    // A plan that draws the walls, not the eaves.
    let walls = vec![
        ((0.0, 0.0), (10.0, 0.0)),
        ((10.0, 0.0), (10.0, 8.0)),
        ((10.0, 8.0), (0.0, 8.0)),
        ((0.0, 8.0), (0.0, 0.0)),
    ];
    let d = Drawing::new(segs(100.0, &walls));
    let v = checked(&hip_10x8(), &d, 100.0);
    let outline = with_code(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4);
    for i in &outline {
        assert_eq!(i["status"], "ok", "{i}");
        assert_eq!(i["on"], "wall", "{i}");
    }
}

#[test]
fn ac4_a_wall_on_no_drawn_line_is_a_warning() {
    // The left eave missing from the drawing.
    let mut plan = roof_plan(4.0);
    plan.remove(3);
    let d = Drawing::new(segs(100.0, &plan));
    let v = checked(&hip_10x8(), &d, 100.0);
    let bad: Vec<Value> = with_code(&v, "outline_on_drawing")
        .into_iter()
        .filter(|i| i["status"] == "warning")
        .collect();
    assert_eq!(bad.len(), 1, "{v:#}");
    assert_eq!(bad[0]["target"]["wall"], 3, "{}", bad[0]);
    assert!(f(&bad[0]["actual"]) < 0.5);
}

#[test]
fn ac4_zero_length_direction_walls_are_skipped() {
    // A direction wall (zero length, < 0.01 m) between walls 1 and 2.
    let mut p = hip_10x8();
    let marker = p.parts[0].edges[1].clone();
    p.parts[0].edges.insert(2, {
        let mut m = marker;
        m.start = tectora_core::geom::Point2::new(10.0, 8.0);
        m
    });
    let d = Drawing::new(segs(100.0, &roof_plan(4.0)));
    let v = checked(&p, &d, 100.0);
    let outline = with_code(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4, "the zero-length wall has no item: {v:#}");
    let mut walls: Vec<u64> = outline
        .iter()
        .map(|i| i["target"]["wall"].as_u64().unwrap())
        .collect();
    walls.sort_unstable();
    // Wall 2 runs from (10, 8) to (10, 8); the walls keep their indices.
    assert_eq!(walls, [0, 1, 3, 4]);
    for i in &outline {
        assert_eq!(i["status"], "ok", "{i}");
    }
}

#[test]
fn ac4_the_sheet_transform_is_the_overlays() {
    // Wall 0 runs from (0, 0) to (10, 0): on the sheet at 1:100 from the
    // origin to origin + (100, 0); its eave candidate 0.5 m out (5 mm
    // further down the sheet).
    let d = Drawing::new(Vec::new());
    let _ = checked(&hip_10x8(), &d, 100.0);
    let asked = d.asked.lock().unwrap().clone();
    let close = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
    let is = |(a, b): Seg, p: [f64; 2], q: [f64; 2]| {
        (close(a, p) && close(b, q)) || (close(a, q) && close(b, p))
    };
    assert!(
        asked
            .iter()
            .any(|&(s, _)| is(s, [50.0, 200.0], [150.0, 200.0])),
        "wall 0 on the sheet: {asked:?}"
    );
    assert!(
        asked
            .iter()
            .any(|&(s, _)| is(s, [45.0, 205.0], [155.0, 205.0])),
        "wall 0's eave line on the sheet: {asked:?}"
    );
}

#[test]
fn ac4_the_tolerance_is_5_cm_in_reality_and_at_least_half_a_millimetre() {
    for (scale, want) in [(100.0, 0.5), (50.0, 1.0), (20.0, 2.5), (200.0, 0.5)] {
        let d = Drawing::new(Vec::new());
        let _ = checked(&hip_10x8(), &d, scale);
        let asked = d.asked.lock().unwrap().clone();
        assert!(!asked.is_empty());
        for (_, tol) in asked {
            near(&format!("tolerance at 1:{scale}"), tol, want, 1e-9);
        }
    }
}

#[test]
fn ac4_a_wrong_scale_puts_the_outline_off_the_drawing() {
    // The roof plan drawn at 1:100, checked as if it were 1:50.
    let d = Drawing::new(segs(100.0, &roof_plan(4.0)));
    let v = checked(&hip_10x8(), &d, 50.0);
    let outline = with_code(&v, "outline_on_drawing");
    assert!(!outline.is_empty());
    assert!(
        outline.iter().all(|i| i["status"] == "warning"),
        "{outline:#?}"
    );
}

#[test]
fn ac4_lines_unavailable_make_the_drawing_items_cannot_check() {
    let p = with_sheet(&hip_10x8(), 100.0);
    let roofs = commands::generate(&p);
    let fit = SheetFit {
        scale: 100.0,
        origin_sheet_mm: ORIGIN,
    };
    let v = serde_json::to_value(run(
        &p,
        &roofs,
        &attached(),
        &[(0, fit, SheetLines::Unavailable("sheet_unreadable"))],
    ))
    .unwrap();
    let drawing: Vec<&Value> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["group"] == "drawing")
        .collect();
    assert!(!drawing.is_empty(), "{v:#}");
    for i in drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "sheet_unreadable", "{i}");
    }
    assert_eq!(v["checked"]["sheets"][0]["lines_read"], false);
    // The calculation group is still there.
    assert!(
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["group"] == "calc"),
        "{v:#}"
    );
}

#[test]
fn ac4_a_roof_far_off_the_sheet_is_roof_off_sheet_not_a_long_loop() {
    // R4: a hostile scale or origin answers roof_off_sheet at once.
    let p = with_sheet(&hip_10x8(), 100.0);
    let roofs = commands::generate(&p);
    let d = Drawing::new(segs(100.0, &roof_plan(4.0)));
    let fit = SheetFit {
        scale: 1.0,
        origin_sheet_mm: [1e5, -1e5],
    };
    let t = std::time::Instant::now();
    let v = serde_json::to_value(run(
        &p,
        &roofs,
        &attached(),
        &[(0, fit, SheetLines::Lines(&d))],
    ))
    .unwrap();
    assert!(t.elapsed() < std::time::Duration::from_secs(10));
    let drawing: Vec<&Value> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["group"] == "drawing")
        .collect();
    assert!(!drawing.is_empty(), "{v:#}");
    assert!(
        drawing
            .iter()
            .all(|i| i["status"] == "cannot_check" && i["reason"] == "roof_off_sheet"),
        "{drawing:#?}"
    );
}

// =================================================== fix round 1 (roof-check)

/// Answers one share for every query.
struct Constant(f64);

impl DrawnLines for Constant {
    fn share(&self, _: [f64; 2], _: [f64; 2], _: f64) -> f64 {
        self.0
    }
}

#[test]
fn ac4_a_clockwise_building_has_the_same_eave_lines() {
    // TEST-004 (mutant D1): the hip's corners in clockwise order. Every
    // wall lies on the drawn eave outline, and wall (0,0)-(10,0) is asked
    // at its eave line 0.5 m out, as for the counter-clockwise outline.
    let ccw = hip_10x8();
    let mut cw = ccw.clone();
    cw.parts[0].edges.reverse();
    let d = Drawing::new(segs(100.0, &roof_plan(4.0)));
    let v = checked(&cw, &d, 100.0);
    let outline = with_code(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4, "{v:#}");
    for i in &outline {
        assert_eq!(i["status"], "ok", "{i}");
        assert_eq!(i["on"], "eave", "{i}");
    }
    let asked = d.asked.lock().unwrap().clone();
    let close = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
    assert!(
        asked.iter().any(
            |&((a, b), _)| (close(a, [45.0, 205.0]) && close(b, [155.0, 205.0]))
                || (close(a, [155.0, 205.0]) && close(b, [45.0, 205.0]))
        ),
        "the eave line of (0,0)-(10,0) on the sheet: {asked:?}"
    );
}

#[test]
fn math004_a_share_at_the_threshold_is_printed_on_its_side() {
    // A share of 0.496 was written as 0.5 beside `threshold` 0.5 with the
    // status `warning`. Contract: `warning` exactly when the printed
    // `actual` is under the printed `threshold`.
    for share in [0.494, 0.496, 0.4996, 0.5, 0.5004] {
        let p = with_sheet(&hip_10x8(), 100.0);
        let roofs = commands::generate(&p);
        let fit = SheetFit {
            scale: 100.0,
            origin_sheet_mm: ORIGIN,
        };
        let c = Constant(share);
        let v = serde_json::to_value(run(
            &p,
            &roofs,
            &attached(),
            &[(0, fit, SheetLines::Lines(&c))],
        ))
        .unwrap();
        let measured: Vec<Value> = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| {
                i["group"] == "drawing" && i["actual"].is_number() && i["threshold"].is_number()
            })
            .cloned()
            .collect();
        assert!(!measured.is_empty(), "{v:#}");
        for i in &measured {
            let under = f(&i["actual"]) < f(&i["threshold"]);
            assert_eq!(
                i["status"] == "warning",
                under,
                "share {share}: printed numbers contradict the status: {i}"
            );
        }
    }
}

#[test]
fn err002_a_fifth_roof_plan_is_reported_not_dropped() {
    // ERR-002 / BUG-3 through `run`, as the MCP server calls it with the
    // roof plans it read (`registered_roof_plans`, at most four).
    let mut v = serde_json::to_value(hip_10x8()).unwrap();
    v["evidence"] = json!({
        "sheets": (0..5).map(|i| json!({ "file": format!("p{i}.pdf"), "page": 0, "role": "roof_plan",
            "title": "", "scale": 100.0, "origin_sheet_mm": ORIGIN })).collect::<Vec<_>>(),
        "readings": [],
    });
    let p = Project::from_json(&v.to_string()).unwrap();
    let roofs = commands::generate(&p);
    let d = Drawing::new(segs(100.0, &roof_plan(4.0)));
    let regs = tectora_core::roofcheck::drawing::registered_roof_plans(&p);
    let sheets: Vec<(usize, SheetFit, SheetLines)> = regs
        .iter()
        .map(|&(i, fit)| (i, fit, SheetLines::Lines(&d as &dyn DrawnLines)))
        .collect();
    let files: Vec<Attachment> = (0..5)
        .map(|i| Attachment {
            name: format!("p{i}.pdf"),
            size: 1000,
            modified_ms: 0,
        })
        .collect();
    let v = serde_json::to_value(run(&p, &roofs, &files, &sheets)).unwrap();
    let over: Vec<Value> = with_code(&v, "drawing_not_checked")
        .into_iter()
        .filter(|i| i["reason"] == "too_many_sheets")
        .collect();
    assert_eq!(over.len(), 1, "{v:#}");
    assert_eq!(over[0]["target"]["sheet"], 4, "{}", over[0]);
    assert_eq!(over[0]["file"], "p4.pdf", "{}", over[0]);
}

#[test]
fn math001_a_wing_wall_inside_the_other_building_is_not_a_warning() {
    // MATH-001 (release-0.13.0 review): A 12 x 8 gable, B a 4 m wide wing
    // to the front, joined. The roof plan draws the outline of the whole
    // roof (one eave line around both) and every ridge and valley: no wall
    // may warn. B's back wall (8,3)-(4,3) lies inside A and is on no roof
    // plan; A's front eave runs under the wing for 5 of its 13 m.
    use support::G;
    use support::buildings::{block, gable, job};
    use tectora_core::result::LineKind;
    let (e, g) = ((40.0, 3.0, 0.5), (G, 3.0, 0.5));
    let p = job(vec![
        gable("A", 0.0, 0.0, 12.0, 8.0, 40.0, 3.0),
        block("B", 4.0, -5.0, 4.0, 8.0, [g, e, g, e]),
    ]);
    let roofs = commands::generate(&p).unwrap();
    assert_eq!(
        roofs[0].joined_with,
        vec![1],
        "the two buildings are joined"
    );
    let mut plan: Vec<ModelSeg> = vec![
        ((-0.5, -0.5), (3.5, -0.5)),
        ((3.5, -0.5), (3.5, -5.5)),
        ((3.5, -5.5), (8.5, -5.5)),
        ((8.5, -5.5), (8.5, -0.5)),
        ((8.5, -0.5), (12.5, -0.5)),
        ((12.5, -0.5), (12.5, 8.5)),
        ((12.5, 8.5), (-0.5, 8.5)),
        ((-0.5, 8.5), (-0.5, -0.5)),
    ];
    for r in &roofs {
        for l in &r.lines {
            if matches!(l.kind, LineKind::Ridge | LineKind::Hip | LineKind::Valley) {
                plan.push(((l.a[0], l.a[1]), (l.b[0], l.b[1])));
            }
        }
    }
    let d = Drawing::new(segs(100.0, &plan));
    let v = checked(&p, &d, 100.0);
    let outline = with_code(&v, "outline_on_drawing");
    for i in &outline {
        assert_eq!(i["status"], "ok", "{i}");
        assert!(f(&i["actual"]) >= 0.95, "{i}");
    }
    // B's back wall and its eave lie wholly inside A: not measured.
    assert!(
        !outline
            .iter()
            .any(|i| i["target"]["part"] == 1 && i["target"]["wall"] == 2),
        "{v:#}"
    );
    // Every other wall is measured (4 of A, 3 of B).
    assert_eq!(outline.len(), 7, "{v:#}");
}
