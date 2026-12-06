//! The roof check over MCP (plan `target/work/roof-check/plan.md`, ADR
//! 0010): `set_evidence` (AC 6), `check_roof` with a synthetic PDF roof
//! plan (AC 5) and the tools' annotations (AC 9).
//!
//! The roof plan is the 10 × 8 m hip at 40° with a 0.5 m overhang (eave
//! outline, ridge, four hips) drawn at 1:100 with the model's (0, 0) at
//! sheet point (50, 200) mm: `sheet = origin + (x*k, -y*k)`, `k = 10`, as
//! `view_drawing`'s overlay places the roof.

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};

use crate::tests::SETTINGS_FILE;
use crate::{GUIDE, Server};

pub(super) const ORIGIN: [f64; 2] = [50.0, 200.0];

fn server() -> Server {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-check-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    Server::new(Store::new(dir).unwrap())
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.call_tool(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The hip job of the roof plan.
pub(super) fn hip_job(s: &mut Server) -> String {
    let r = call(
        s,
        "create_standard_roof",
        json!({ "name": "Valba", "type": "hip", "length": 10, "width": 8, "pitch_deg": 40,
                "eave_height": 3, "overhang": 0.5, "summary": "start" }),
    );
    r["id"].as_str().unwrap().to_string()
}

/// A one-page A4 PDF with `segs` (sheet mm, y down) stroked.
pub(super) fn pdf(segs: &[([f64; 2], [f64; 2])]) -> Vec<u8> {
    let mm = 72.0 / 25.4;
    let mut content = String::from("0.25 w\n");
    for (a, b) in segs {
        content += &format!(
            "{:.3} {:.3} m {:.3} {:.3} l S\n",
            a[0] * mm,
            (297.0 - a[1]) * mm,
            b[0] * mm,
            (297.0 - b[1]) * mm
        );
    }
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << >> >>",
            210.0 * mm,
            297.0 * mm
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(b"xref\n0 5\n0000000000 65535 f \n");
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

fn sheet_pt((x, y): (f64, f64)) -> [f64; 2] {
    [ORIGIN[0] + x * 10.0, ORIGIN[1] - y * 10.0]
}

/// The hip's roof plan with its ridge at `ridge_y` (4 is the roof's own).
pub(super) fn roof_plan(ridge_y: f64) -> Vec<([f64; 2], [f64; 2])> {
    let (x0, y0, x1, y1) = (-0.5, -0.5, 10.5, 8.5);
    let (r0, r1) = ((4.0, ridge_y), (6.0, ridge_y));
    [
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
    .iter()
    .map(|&(a, b)| (sheet_pt(a), sheet_pt(b)))
    .collect()
}

/// Writes `bytes` as `name` in the library folder and attaches it.
pub(super) fn attach(s: &mut Server, id: &str, name: &str, bytes: &[u8]) {
    let dir = s.store.dir.join("inbox-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    call(
        s,
        "attach_file",
        json!({ "id": id, "path": path, "summary": "The roof plan" }),
    );
}

pub(super) fn roof_plan_sheet(file: &str, scale: f64) -> Value {
    json!({ "file": file, "page": 0, "role": "roof_plan", "title": "Půdorys střechy",
            "scale": scale, "origin_sheet_mm": ORIGIN })
}

fn register(s: &mut Server, id: &str, sheets: Value, readings: Value) -> Value {
    call(
        s,
        "set_evidence",
        json!({ "id": id, "summary": "Values read from the roof plan", "sheets": sheets, "readings": readings }),
    )
}

fn with_code(v: &Value, code: &str) -> Vec<Value> {
    v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("items: {v}"))
        .iter()
        .filter(|i| i["code"] == code)
        .cloned()
        .collect()
}

fn group(v: &Value, g: &str) -> Vec<Value> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["group"] == g)
        .cloned()
        .collect()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("a number: {v}"))
}

/// A job with the roof plan attached and registered at `scale`.
fn checked_job(s: &mut Server, plan: &[u8], scale: f64) -> String {
    let id = hip_job(s);
    attach(s, &id, "roofplan.pdf", plan);
    register(
        s,
        &id,
        json!([roof_plan_sheet("roofplan.pdf", scale)]),
        json!([{ "kind": "pitch", "value": 40, "part": 0, "wall": 0, "sheet": 0 }]),
    );
    id
}

// ------------------------------------------------------------------ AC 5

/// Guard on the fixture itself: the synthetic roof plan reads back as its
/// nine lines (eave outline, ridge, four hips) through the drawing tools.
#[test]
fn the_synthetic_roof_plan_has_its_nine_lines() {
    let mut s = server();
    let path = s.store.dir.join("roofplan.pdf");
    std::fs::write(&path, pdf(&roof_plan(4.0))).unwrap();
    let r = call(
        &mut s,
        "drawing_lines",
        json!({ "path": path, "region": [0, 0, 210, 297], "min_length_mm": 15 }),
    );
    let lines = r["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 9, "{r}");
    // Sheet mm, y down: wall 0's eave line runs along y = 205 mm.
    let flat = r["lines"].to_string();
    assert!(flat.contains("205"), "{flat}");
}

#[test]
fn check_roof_finds_the_roof_on_its_registered_roof_plan() {
    let mut s = server();
    let id = checked_job(&mut s, &pdf(&roof_plan(4.0)), 100.0);
    let log = s.store.activity(&id).len();
    let before = s.store.load(&id).unwrap();
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    assert_eq!(v["id"], id.as_str());
    assert_eq!(v["checked"]["sheets"][0]["lines_read"], true, "{v:#}");
    assert_eq!(v["checked"]["sheets"][0]["file"], "roofplan.pdf");
    let outline = with_code(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4, "{v:#}");
    for i in &outline {
        assert_eq!(i["status"], "ok", "{i}");
        assert!(f(&i["actual"]) >= 0.95, "{i}");
        assert_eq!(i["on"], "eave", "{i}");
    }
    for kind in ["ridge", "hip"] {
        let agg: Vec<Value> = with_code(&v, "roof_lines_on_drawing")
            .into_iter()
            .filter(|i| i["detail"] == kind)
            .collect();
        assert_eq!(agg.len(), 1, "{kind}: {v:#}");
        assert_eq!(agg[0]["status"], "ok", "{}", agg[0]);
    }
    assert!(with_code(&v, "roof_line_on_drawing").is_empty(), "{v:#}");
    // The pitch reading matches.
    let r = with_code(&v, "evidence_reading");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0]["status"], "ok", "{}", r[0]);
    assert!(v["design_digest"].is_string());
    // A pure read: nothing saved, nothing logged.
    assert_eq!(s.store.activity(&id).len(), log);
    assert_eq!(s.store.load(&id).unwrap(), before);
}

#[test]
fn check_roof_flags_a_ridge_the_drawing_has_elsewhere() {
    let mut s = server();
    let id = checked_job(&mut s, &pdf(&roof_plan(4.5)), 100.0);
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let each = with_code(&v, "roof_line_on_drawing");
    let ridges = each.iter().filter(|i| i["detail"] == "ridge").count();
    let hips = each.iter().filter(|i| i["detail"] == "hip").count();
    assert_eq!((ridges, hips), (1, 4), "{v:#}");
    assert_eq!(v["status"], "warning");
}

#[test]
fn check_roof_with_a_wrong_scale_puts_the_outline_off_the_drawing() {
    let mut s = server();
    let id = checked_job(&mut s, &pdf(&roof_plan(4.0)), 50.0);
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let outline = with_code(&v, "outline_on_drawing");
    assert!(!outline.is_empty(), "{v:#}");
    assert!(
        outline.iter().all(|i| i["status"] == "warning"),
        "{outline:#?}"
    );
}

#[test]
fn check_roof_on_an_unreadable_pdf_still_checks_the_calculation_and_the_evidence() {
    let mut s = server();
    let id = checked_job(&mut s, b"%PDF-1.4 not really a drawing", 100.0);
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let drawing = group(&v, "drawing");
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "sheet_unreadable", "{i}");
    }
    assert_eq!(v["checked"]["sheets"][0]["lines_read"], false);
    assert!(!group(&v, "calc").is_empty(), "{v:#}");
    assert_eq!(with_code(&v, "evidence_reading").len(), 1, "{v:#}");
}

#[test]
fn check_roof_on_a_page_without_lines_says_no_vector_lines() {
    let mut s = server();
    let id = checked_job(&mut s, &pdf(&[]), 100.0);
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let drawing = group(&v, "drawing");
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "no_vector_lines", "{i}");
    }
}

#[test]
fn check_roof_without_a_roof_plan_says_no_sheet() {
    let mut s = server();
    let id = hip_job(&mut s);
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let drawing = group(&v, "drawing");
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "no_sheet", "{i}");
    }
    let missing = with_code(&v, "evidence_missing");
    assert_eq!(missing.len(), 1, "{v:#}");
    assert_eq!(missing[0]["reason"], "no_evidence");
    assert_eq!(v["status"], "cannot_check");
}

#[test]
fn check_roof_takes_a_sheet_given_in_the_call() {
    // A job drawn by hand: no evidence, the attached sheet named in the call.
    let mut s = server();
    let id = hip_job(&mut s);
    attach(&mut s, &id, "roofplan.pdf", &pdf(&roof_plan(4.0)));
    let v = call(
        &mut s,
        "check_roof",
        json!({ "id": id, "sheet": { "file": "roofplan.pdf", "page": 0, "scale": 100, "origin": ORIGIN } }),
    );
    assert_eq!(v["checked"]["sheets"][0]["lines_read"], true, "{v:#}");
    let outline = with_code(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4, "{v:#}");
    assert!(outline.iter().all(|i| i["status"] == "ok"), "{outline:#?}");
    // A sheet the job does not have is refused.
    let e = s
        .call_tool(
            "check_roof",
            &json!({ "id": id, "sheet": { "file": "nope.pdf", "page": 0, "scale": 100, "origin": ORIGIN } }),
        )
        .unwrap_err();
    assert!(e.contains("nope.pdf") || e.contains("not attached"), "{e}");
}

#[test]
fn check_roof_with_a_path_outside_the_job_folders_waits_for_the_user() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!(
        "tectora-mcp-check-outside-{}-{}",
        now_ms(),
        std::process::id()
    ));
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    std::fs::create_dir_all(base.join("other")).unwrap();
    let outside = base.join("other").join("plan.pdf");
    std::fs::write(&outside, pdf(&roof_plan(4.0))).unwrap();
    let mut s = server();
    let id = hip_job(&mut s);
    let e = s
        .call_tool(
            "check_roof",
            &json!({ "id": id, "sheet": { "path": outside, "page": 0, "scale": 100, "origin": ORIGIN } }),
        )
        .unwrap_err();
    assert!(e.contains("asks the user to allow it"), "{e}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn check_roof_refuses_a_job_that_does_not_exist() {
    let mut s = server();
    let e = s
        .call_tool("check_roof", &json!({ "id": "no-such-job" }))
        .unwrap_err();
    assert!(!e.contains("unknown tool"), "{e}");
    assert!(e.contains("no-such-job") || e.contains("not found"), "{e}");
}

// ------------------------------------------------------------------ AC 6

fn valid_evidence() -> (Value, Value) {
    (
        json!([roof_plan_sheet("D.1.1.06.pdf", 100.0),
               { "file": "rez.pdf", "page": 1, "role": "section", "title": "Řez A-A" }]),
        json!([
            { "kind": "area_by_pitch", "value": 184.2, "pitch_deg": 38, "text": "184,2 m²",
              "sheet": 0, "at_sheet_mm": [640, 92] },
            { "kind": "eave_height", "value": 5.81, "text": "+5,810", "sheet": 1, "part": 0, "wall": 2 },
            { "kind": "overhang", "value": 0.5, "part": 0, "wall": 0, "unsure": true,
              "note": "not dimensioned, used the default" },
        ]),
    )
}

#[test]
fn set_evidence_without_a_summary_is_refused() {
    let mut s = server();
    let id = hip_job(&mut s);
    let (sheets, readings) = valid_evidence();
    let before = s.store.load(&id).unwrap();
    let e = s
        .call_tool(
            "set_evidence",
            &json!({ "id": id, "sheets": sheets, "readings": readings }),
        )
        .unwrap_err();
    assert!(e.contains("`summary`"), "{e}");
    assert_eq!(s.store.load(&id).unwrap(), before);
}

#[test]
fn set_evidence_refusals_carry_their_code_and_change_nothing() {
    let mut s = server();
    let id = hip_job(&mut s);
    let r = |v: Value| json!([v]);
    let sheet = |file: &str| json!({ "file": file, "page": 0, "role": "roof_plan", "title": "" });
    let many_sheets: Vec<Value> = (0..51).map(|i| sheet(&format!("s{i}.pdf"))).collect();
    let many_readings: Vec<Value> = (0..501)
        .map(|_| json!({ "kind": "roof_area", "value": 100 }))
        .collect();
    let cases: Vec<(&str, Value, Value, Option<&str>)> = vec![
        (
            "value out of range",
            json!([]),
            r(json!({ "kind": "roof_area", "value": 2.0e5 })),
            Some("out_of_range"),
        ),
        (
            "scale out of range",
            json!([{ "file": "a.pdf", "page": 0, "role": "roof_plan", "title": "", "scale": 0.5 }]),
            json!([]),
            Some("out_of_range"),
        ),
        (
            "origin out of range",
            json!([{ "file": "a.pdf", "page": 0, "role": "roof_plan", "title": "", "scale": 100,
                     "origin_sheet_mm": [2.0e5, 0] }]),
            json!([]),
            Some("out_of_range"),
        ),
        (
            "51 sheets",
            json!(many_sheets),
            json!([]),
            Some("evidence_limit"),
        ),
        (
            "501 readings",
            json!([]),
            json!(many_readings),
            Some("evidence_limit"),
        ),
        (
            "sheet index out of range",
            json!([sheet("a.pdf")]),
            r(json!({ "kind": "roof_area", "value": 100, "sheet": 1 })),
            Some("evidence_sheet"),
        ),
        (
            "wall not in the job",
            json!([]),
            r(json!({ "kind": "pitch", "value": 40, "part": 0, "wall": 4 })),
            Some("evidence_target"),
        ),
        (
            "part not in the job",
            json!([]),
            r(json!({ "kind": "ridge_height", "value": 7, "part": 1 })),
            Some("evidence_target"),
        ),
        (
            "pitch without a wall",
            json!([]),
            r(json!({ "kind": "pitch", "value": 40, "part": 0 })),
            Some("evidence_target"),
        ),
        (
            "area by pitch without a pitch",
            json!([]),
            r(json!({ "kind": "area_by_pitch", "value": 40 })),
            Some("evidence_target"),
        ),
        (
            "invalid file name",
            json!([sheet("../../etc/passwd.pdf")]),
            json!([]),
            Some("evidence_file"),
        ),
        (
            "duplicate id",
            json!([]),
            json!([{ "id": 3, "kind": "roof_area", "value": 100 },
                   { "id": 3, "kind": "plan_area", "value": 80 }]),
            None,
        ),
        (
            "unknown kind",
            json!([]),
            r(json!({ "kind": "chimney_height", "value": 1 })),
            None,
        ),
        (
            "unknown role",
            json!([{ "file": "a.pdf", "page": 0, "role": "photo", "title": "" }]),
            json!([]),
            None,
        ),
    ];
    let before = s.store.load(&id).unwrap();
    let log = s.store.activity(&id).len();
    let mut wrong = Vec::new();
    for (what, sheets, readings, code) in cases {
        match s.call_tool(
            "set_evidence",
            &json!({ "id": id, "summary": "Evidence", "sheets": sheets, "readings": readings }),
        ) {
            Ok(r) => wrong.push(format!("{what}: accepted {r}")),
            Err(e) => {
                if let Some(code) = code
                    && !e.contains(code)
                {
                    wrong.push(format!("{what}: `{e}` lacks {code}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(s.store.load(&id).unwrap(), before, "nothing written");
    assert_eq!(s.store.activity(&id).len(), log, "nothing logged");
}

#[test]
fn set_evidence_is_logged_reviewed_and_reverted_like_any_change() {
    let mut s = server();
    let id = hip_job(&mut s);
    let ts = s.store.activity(&id).last().unwrap().ts_ms;
    s.store.mark_reviewed(&id, ts).unwrap();
    let (sheets, readings) = valid_evidence();
    let r = call(
        &mut s,
        "set_evidence",
        json!({ "id": id, "summary": "Values read from D.1.1.06", "sheets": sheets, "readings": readings }),
    );
    assert_eq!(
        r["evidence"],
        json!({ "sheets": 2, "readings": 3, "unsure": 1 }),
        "{r}"
    );
    // Neither sheet is attached yet: the answer says so.
    let note = r["note"].as_str().unwrap_or_else(|| panic!("a note: {r}"));
    assert!(
        note.contains("D.1.1.06.pdf") && note.contains("rez.pdf"),
        "{note}"
    );

    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(p["evidence"]["sheets"].as_array().unwrap().len(), 2, "{p}");
    assert_eq!(p["evidence"]["readings"].as_array().unwrap().len(), 3);
    assert_eq!(p["evidence"]["readings"][1]["kind"], "eave_height");
    assert_eq!(p["evidence"]["readings"][2]["unsure"], true);

    let history = call(&mut s, "get_history", json!({ "id": id }));
    let last = &history[0];
    assert_eq!(last["summary"], "Values read from D.1.1.06", "{last}");
    let changes = last["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{last}");
    assert_eq!(changes[0]["field"], "evidence");
    assert_eq!(changes[0]["kind"], "added");
    assert_eq!(changes[0]["after"], json!({ "sheets": 2, "readings": 3 }));
    assert_eq!(last["pending_review"], true);

    let review = call(&mut s, "get_review", json!({ "id": id }));
    assert_eq!(review["pending"]["count"], 1, "{review}");
    assert!(
        review["pending"]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["field"] == "evidence"),
        "{review}"
    );

    call(
        &mut s,
        "revert_last_change",
        json!({ "id": id, "summary": "The readings were wrong" }),
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert!(p["evidence"].is_null(), "{}", p["evidence"]);
    assert!(
        serde_json::to_value(s.store.load(&id).unwrap()).unwrap()["evidence"].is_null(),
        "the file has no evidence"
    );
}

#[test]
fn a_revert_puts_the_previous_evidence_back_and_a_copy_carries_it() {
    let mut s = server();
    let id = hip_job(&mut s);
    register(
        &mut s,
        &id,
        json!([]),
        json!([{ "kind": "roof_area", "value": 100 }]),
    );
    register(
        &mut s,
        &id,
        json!([]),
        json!([{ "kind": "roof_area", "value": 120 }, { "kind": "plan_area", "value": 80 }]),
    );
    call(
        &mut s,
        "revert_last_change",
        json!({ "id": id, "summary": "Back to the first readings" }),
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let readings = p["evidence"]["readings"].as_array().unwrap();
    assert_eq!(readings.len(), 1, "{p}");
    assert_eq!(readings[0]["value"], 100.0);

    let copy = call(
        &mut s,
        "duplicate_project",
        json!({ "id": id, "name": "Kopie", "summary": "A copy" }),
    );
    let copy_id = copy["id"].as_str().unwrap();
    let q = call(&mut s, "get_project", json!({ "id": copy_id }));
    assert_eq!(q["evidence"], p["evidence"]);
}

#[test]
fn set_evidence_mints_ids_after_the_highest_and_keeps_given_ones() {
    let mut s = server();
    let id = hip_job(&mut s);
    register(
        &mut s,
        &id,
        json!([]),
        json!([
            { "kind": "roof_area", "value": 100 },
            { "id": 7, "kind": "plan_area", "value": 80 },
            { "kind": "extent_x", "value": 10 },
        ]),
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let ids: Vec<u64> = p["evidence"]["readings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_u64().expect("every reading has an id"))
        .collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(ids[1], 7, "a given id is kept: {ids:?}");
    assert!(ids.iter().all(|&i| i >= 1), "{ids:?}");
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 3, "unique: {ids:?}");
    // Minted ids come after the highest one the job has.
    assert!(ids[2] > 7 || ids[0] > 7, "{ids:?}");
    // A later call keeps identities it is given back.
    register(
        &mut s,
        &id,
        json!([]),
        json!([{ "id": 7, "kind": "plan_area", "value": 81 }, { "kind": "extent_y", "value": 8 }]),
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let r = &p["evidence"]["readings"];
    assert_eq!(r[0]["id"], 7);
    assert!(r[1]["id"].as_u64().unwrap() > 7, "{r}");
}

#[test]
fn set_evidence_cleans_its_texts_like_job_texts() {
    let mut s = server();
    let id = hip_job(&mut s);
    register(
        &mut s,
        &id,
        json!([{ "file": "plan.pdf", "page": 0, "role": "plan", "title": "Půdorys\u{202e}\u{0007} 1.NP" }]),
        json!([{ "kind": "roof_area", "value": 100, "sheet": 0, "text": "120\u{200f} m²\u{0000}",
                 "note": "read\u{2066} from\u{001b} the plan" }]),
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let ev = &p["evidence"];
    for text in [
        ev["sheets"][0]["title"].as_str().unwrap(),
        ev["readings"][0]["text"].as_str().unwrap(),
        ev["readings"][0]["note"].as_str().unwrap(),
    ] {
        assert!(
            !text.chars().any(|c| c.is_control()
                || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
            "{text:?}"
        );
    }
    assert!(
        ev["sheets"][0]["title"]
            .as_str()
            .unwrap()
            .contains("Půdorys")
    );
}

#[test]
fn set_evidence_with_empty_lists_clears_the_evidence() {
    let mut s = server();
    let id = hip_job(&mut s);
    let (sheets, readings) = valid_evidence();
    register(&mut s, &id, sheets, readings);
    let r = register(&mut s, &id, json!([]), json!([]));
    assert_eq!(
        r["evidence"],
        json!({ "sheets": 0, "readings": 0, "unsure": 0 }),
        "{r}"
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    // Fix round 1, ARCH-003: the reading-id counter is kept, so the
    // cleared evidence may stay as an empty one holding only it.
    let ev = &p["evidence"];
    assert!(
        ev.is_null()
            || (ev["sheets"].as_array().is_none_or(Vec::is_empty)
                && ev["readings"].as_array().is_none_or(Vec::is_empty)),
        "{ev}"
    );
}

#[test]
fn set_evidence_leaves_the_stored_offer_result_current() {
    // AC 8 over MCP: evidence is no roof input, so recording it in a job
    // with an offer says nothing about the stored figures (a roof edit
    // answers `stored_result.differences` and a note, `input.rs`).
    let mut s = server();
    let id = hip_job(&mut s);
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "offer" }),
    );
    let stored = s.store.load(&id).unwrap().result_snapshot.clone();
    assert!(stored.is_some());
    let (sheets, readings) = valid_evidence();
    let r = register(&mut s, &id, sheets, readings);
    let diffs = &r["stored_result"]["differences"];
    assert!(
        diffs.is_null() || diffs.as_array().is_some_and(Vec::is_empty),
        "{r}"
    );
    assert!(
        !r["note"]
            .as_str()
            .unwrap_or("")
            .contains("stored offer figures"),
        "{r}"
    );
    assert_eq!(s.store.load(&id).unwrap().result_snapshot, stored);
}

// ------------------------------------------------------------------ AC 9

#[test]
fn the_check_tools_are_listed_annotated_and_in_the_guide() {
    let tools = crate::tools::tools();
    let tool = |name: &str| -> Value {
        tools
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("{name} is not in tools/list"))
    };
    let check = tool("check_roof");
    assert_eq!(check["annotations"]["readOnlyHint"], true);
    assert!(
        !check["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "summary"),
        "check_roof is a read"
    );
    let set = tool("set_evidence");
    assert_eq!(set["annotations"]["readOnlyHint"], false);
    let required: Vec<&str> = set["inputSchema"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for k in ["id", "summary", "readings"] {
        assert!(
            required.contains(&k),
            "set_evidence requires {k}: {required:?}"
        );
    }
    for name in ["`check_roof`", "`set_evidence`"] {
        assert!(GUIDE.contains(name), "the guide names {name}");
        assert!(
            include_str!("../../../../integrations/skills/tectora-roof/SKILL.md").contains(name),
            "the skill names {name}"
        );
    }
}

// =================================================== fix round 1 (roof-check)
//
// Regression tests of the verified review findings
// (`target/work/roof-check/fix-r1.md`, contract in `fix-r1-tests.md`).

fn reading_ids(s: &mut Server, id: &str) -> Vec<u64> {
    let p = call(s, "get_project", json!({ "id": id }));
    p["evidence"]["readings"]
        .as_array()
        .map(|a| a.iter().map(|r| r["id"].as_u64().unwrap()).collect())
        .unwrap_or_default()
}

#[test]
fn bug2_a_roof_wholly_off_the_page_is_roof_off_sheet() {
    // `repro/bug2.json`: the roof placed outside the A4 page (but inside
    // the old fixed 10 m sheet) got four wall warnings.
    let mut s = server();
    let id = hip_job(&mut s);
    attach(&mut s, &id, "roofplan.pdf", &pdf(&roof_plan(4.0)));
    // TEST-004: also a roof wholly before the page.
    for origin in [[400.0, 600.0], [9000.0, 9000.0], [-2000.0, -2000.0]] {
        let v = call(
            &mut s,
            "check_roof",
            json!({ "id": id, "sheet": { "file": "roofplan.pdf", "page": 0, "scale": 100, "origin": origin } }),
        );
        let drawing = group(&v, "drawing");
        assert!(!drawing.is_empty(), "{v:#}");
        assert!(
            drawing
                .iter()
                .all(|i| i["status"] == "cannot_check" && i["reason"] == "roof_off_sheet"),
            "origin {origin:?}: {drawing:#?}"
        );
    }
}

#[test]
fn err002_check_roof_reports_a_fifth_roof_plan() {
    // ERR-002 / BUG-3 (`repro/bug3.json`): five registered roof plans.
    let mut s = server();
    let id = hip_job(&mut s);
    let plan = pdf(&roof_plan(4.0));
    let mut sheets = Vec::new();
    for i in 0..5 {
        let name = format!("p{i}.pdf");
        attach(&mut s, &id, &name, &plan);
        sheets.push(roof_plan_sheet(&name, 100.0));
    }
    register(&mut s, &id, json!(sheets), json!([]));
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let over: Vec<Value> = with_code(&v, "drawing_not_checked")
        .into_iter()
        .filter(|i| i["reason"] == "too_many_sheets")
        .collect();
    assert_eq!(over.len(), 1, "{v:#}");
    assert_eq!(over[0]["target"]["sheet"], 4, "{}", over[0]);
    assert_eq!(over[0]["file"], "p4.pdf", "{}", over[0]);
}

#[test]
fn arch003_set_evidence_never_hands_out_a_removed_id_again() {
    // ARCH-003: remove the highest reading, add one: it gets a new id.
    let mut s = server();
    let id = hip_job(&mut s);
    register(
        &mut s,
        &id,
        json!([]),
        json!([{ "kind": "roof_area", "value": 100 }, { "kind": "plan_area", "value": 80 },
               { "kind": "extent_x", "value": 10 }]),
    );
    let first = reading_ids(&mut s, &id);
    assert_eq!(first.len(), 3);
    let highest = *first.iter().max().unwrap();
    let keep: Vec<Value> = first
        .iter()
        .filter(|&&i| i != highest)
        .map(|&i| json!({ "id": i, "kind": "roof_area", "value": 100 }))
        .collect();
    register(&mut s, &id, json!([]), json!(keep));
    let mut again = keep.clone();
    again.push(json!({ "kind": "extent_y", "value": 8 }));
    register(&mut s, &id, json!([]), json!(again));
    let now = reading_ids(&mut s, &id);
    assert!(
        now[2] > highest,
        "the removed id {highest} was handed out again: {now:?}"
    );
    // Cleared and recorded again: still a new id.
    register(&mut s, &id, json!([]), json!([]));
    register(
        &mut s,
        &id,
        json!([]),
        json!([{ "kind": "roof_area", "value": 100 }]),
    );
    let after = reading_ids(&mut s, &id);
    assert!(after[0] > now[2], "{after:?} after {now:?}");
}

/// The gable example with `evidence` written into the library as `name`.
fn file_job(s: &mut Server, name: &str, evidence: Value) -> String {
    let p = tectora_core::examples::find("gable").unwrap().project();
    let mut v = serde_json::to_value(&p).unwrap();
    v["evidence"] = evidence;
    std::fs::create_dir_all(&s.store.dir).unwrap();
    std::fs::write(s.store.dir.join(format!("{name}.tectora")), v.to_string()).unwrap();
    name.to_string()
}

#[test]
fn err005_a_job_with_an_out_of_range_reading_calculates_and_can_be_repaired() {
    // ERR-005 (`tests/evidence-value-1e7.tectora`): the bad reading
    // refused the roof (`out_of_range`), and `set_evidence` could not
    // replace it because the job was refused on load.
    let mut s = server();
    let id = file_job(
        &mut s,
        "bad",
        json!({ "sheets": [], "readings": [{ "id": 1, "kind": "roof_area", "value": 1.0e7 }] }),
    );
    let c = s.call_tool("calc", &json!({ "id": id }));
    assert!(c.is_ok(), "{c:?}");
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let r = with_code(&v, "evidence_reading");
    assert_eq!(r.len(), 1, "{v:#}");
    assert_eq!(r[0]["status"], "cannot_check", "{}", r[0]);
    assert_eq!(r[0]["reason"], "out_of_range", "{}", r[0]);
    register(
        &mut s,
        &id,
        json!([]),
        json!([{ "id": 1, "kind": "roof_area", "value": 100 }]),
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(p["evidence"]["readings"][0]["value"], 100.0, "{p}");
}

#[test]
fn bug5_a_job_file_with_zero_and_duplicate_ids_opens_with_unique_ids() {
    // BUG-5 (`repro/bug5.json`): ids 0 and duplicates were accepted on
    // load and refused on write. Contract: repaired on load.
    let mut s = server();
    let id = file_job(
        &mut s,
        "dup",
        json!({ "sheets": [], "readings": [
            { "id": 7, "kind": "roof_area", "value": 100.0 },
            { "id": 7, "kind": "plan_area", "value": 80.0 },
            { "id": 0, "kind": "extent_x", "value": 10.0 } ] }),
    );
    assert_eq!(reading_ids(&mut s, &id), [7, 8, 9]);
    // Passed back as they are, they are accepted.
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let back = p["evidence"]["readings"].clone();
    register(&mut s, &id, json!([]), back);
    assert_eq!(reading_ids(&mut s, &id), [7, 8, 9]);
}

#[test]
fn arch002_a_sheet_file_from_a_job_file_reaches_the_ai_cleaned() {
    // ARCH-002 / BUG-6 (`repro/bug6.json`).
    let mut s = server();
    let long = format!("x\u{202e}fdp.exe\n\u{7}{}", "A".repeat(300_000));
    let id = file_job(
        &mut s,
        "hostile",
        json!({ "sheets": [
            { "file": "faktura\u{202e}fdp.exe", "page": 0, "role": "plan", "title": "" },
            { "file": long, "page": 0, "role": "roof_plan", "title": "", "scale": 100, "origin_sheet_mm": [50, 200] } ],
            "readings": [] }),
    );
    let bad = |t: &str| {
        t.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        }) || t.chars().count() > 255
    };
    let p = call(&mut s, "get_project", json!({ "id": id }));
    for sh in p["evidence"]["sheets"].as_array().unwrap() {
        let f = sh["file"].as_str().unwrap();
        assert!(!bad(f), "{:?}", &f[..f.len().min(60)]);
    }
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    for i in v["items"].as_array().unwrap() {
        if let Some(f) = i["file"].as_str() {
            assert!(!bad(f), "{:?}", &f[..f.len().min(60)]);
        }
    }
}

// ---------------------------------------------------------------- TEST-006

#[test]
fn set_evidence_refuses_out_of_range_targets_with_their_code_and_every_write_calculates() {
    let mut s = server();
    let id = hip_job(&mut s);
    let before = s.store.load(&id).unwrap();
    let cases: Vec<(Value, Value, &str)> = vec![
        (
            json!([]),
            json!([{ "id": 0, "kind": "roof_area", "value": 1 }]),
            "out_of_range",
        ),
        (
            json!([]),
            json!([{ "kind": "area_by_pitch", "value": 1, "pitch_deg": 91 }]),
            "out_of_range",
        ),
        (
            json!([]),
            json!([{ "kind": "area_by_pitch", "value": 1, "pitch_deg": -1 }]),
            "out_of_range",
        ),
        (
            json!([{ "file": "a.pdf", "role": "plan" }]),
            json!([{ "kind": "roof_area", "value": 1, "sheet": 0, "at_sheet_mm": [2e5, 0] }]),
            "out_of_range",
        ),
        (
            json!([{ "file": "a.pdf", "role": "plan", "page": 10000 }]),
            json!([]),
            "out_of_range",
        ),
        (
            json!([]),
            json!([{ "kind": "extent_x", "value": 1, "wall": 0 }]),
            "evidence_target",
        ),
        (
            json!([]),
            json!([{ "id": 3, "kind": "roof_area", "value": 1 }, { "id": 3, "kind": "plan_area", "value": 1 }]),
            "evidence_duplicate_id",
        ),
    ];
    for (sheets, readings, code) in cases {
        let e = s
            .call_tool(
                "set_evidence",
                &json!({ "id": id, "summary": "Evidence", "sheets": sheets, "readings": readings }),
            )
            .unwrap_err();
        assert!(e.ends_with(&format!("({code})")), "{readings}: {e}");
        assert_eq!(s.store.load(&id).unwrap(), before, "{readings}");
    }
    // Every accepted write leaves a job that passes the input check.
    let (sheets, readings) = valid_evidence();
    register(&mut s, &id, sheets, readings);
    assert!(s.store.load(&id).unwrap().check_input().is_ok());
}

// ---------------------------------------------------------------- TEST-007

#[test]
fn check_roof_refuses_a_bad_sheet_argument() {
    let mut s = server();
    let id = hip_job(&mut s);
    attach(&mut s, &id, "roofplan.pdf", &pdf(&roof_plan(4.0)));
    let path = s.store.dir.join("inbox-test").join("roofplan.pdf");
    let before = s.store.load(&id).unwrap();
    for sheet in [
        json!({ "file": "roofplan.pdf", "scale": 0, "origin": ORIGIN }),
        json!({ "file": "roofplan.pdf", "scale": 20000, "origin": ORIGIN }),
        json!({ "file": "roofplan.pdf", "scale": "100", "origin": ORIGIN }),
        json!({ "file": "roofplan.pdf", "scale": 100, "origin": [1e9, 0] }),
        json!({ "file": "roofplan.pdf", "scale": 100, "origin": [1] }),
        json!({ "file": "roofplan.pdf", "scale": 100, "origin": ORIGIN, "page": -1 }),
        json!({ "file": "roofplan.pdf", "scale": 100, "origin": ORIGIN, "page": 10000 }),
        json!({ "file": "roofplan.pdf", "path": path, "scale": 100, "origin": ORIGIN }),
        json!({ "scale": 100, "origin": ORIGIN }),
    ] {
        let r = s.call_tool("check_roof", &json!({ "id": id, "sheet": sheet }));
        assert!(r.is_err(), "{sheet}: {r:?}");
        assert_eq!(s.store.load(&id).unwrap(), before);
    }
}

#[test]
fn check_roof_on_a_registered_sheet_that_is_not_attached_says_so() {
    let mut s = server();
    let id = hip_job(&mut s);
    register(
        &mut s,
        &id,
        json!([roof_plan_sheet("missing.pdf", 100.0)]),
        json!([]),
    );
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let drawing = group(&v, "drawing");
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "sheet_not_attached", "{i}");
    }
    assert_eq!(with_code(&v, "sheet_not_attached").len(), 1, "{v:#}");
}

#[test]
fn check_roof_on_a_page_the_pdf_does_not_have_is_sheet_unreadable() {
    let mut s = server();
    let id = hip_job(&mut s);
    attach(&mut s, &id, "roofplan.pdf", &pdf(&roof_plan(4.0)));
    let v = call(
        &mut s,
        "check_roof",
        json!({ "id": id, "sheet": { "file": "roofplan.pdf", "page": 7, "scale": 100, "origin": ORIGIN } }),
    );
    let drawing = group(&v, "drawing");
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["reason"], "sheet_unreadable", "{i}");
    }
}

// ------------------------------------------- release-0.13.0 review, round 3

#[test]
fn err003_r3_unlistable_files_are_cannot_check_not_sheet_not_attached() {
    // ERR-003: when the job's files folder cannot be listed (a file stands
    // where its folder belongs), the check said "not attached" and told
    // the AI to attach the drawing.
    let mut s = server();
    let id = checked_job(&mut s, &pdf(&roof_plan(4.0)), 100.0);
    let files = s.store.dir.join(".files").join(&id);
    std::fs::remove_dir_all(&files).unwrap();
    std::fs::write(&files, b"not a folder").unwrap();
    assert!(s.store.try_attachments(&id).is_err());
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    assert!(with_code(&v, "sheet_not_attached").is_empty(), "{v:#}");
    let drawing = with_code(&v, "drawing_not_checked");
    assert_eq!(drawing.len(), 1, "{v:#}");
    assert_eq!(drawing[0]["reason"], "files_unreadable", "{}", drawing[0]);
    let listed = with_code(&v, "files_not_listed");
    assert_eq!(listed.len(), 1, "{v:#}");
    assert_eq!(listed[0]["status"], "cannot_check", "{}", listed[0]);
    assert_eq!(listed[0]["reason"], "files_unreadable", "{}", listed[0]);
    assert_eq!(listed[0]["group"], "process", "{}", listed[0]);
    // set_evidence does not ask to attach a file it cannot see.
    let r = register(
        &mut s,
        &id,
        json!([roof_plan_sheet("roofplan.pdf", 100.0)]),
        json!([]),
    );
    let note = r["note"].as_str().unwrap_or("");
    assert!(!note.contains("Not attached"), "{note}");
    assert!(note.contains("could not be listed"), "{note}");
}

#[test]
fn evidence_over_its_limits_in_a_file_does_not_block_the_roof_and_can_be_replaced() {
    // arch.md "To check": 501 readings or 51 sheets planted in a job file
    // refused the job in every tool, set_evidence included. Evidence is
    // metadata (lesson 2026-12-05): the roof calculates, the check answers
    // one cannot_check item without walking the readings, and set_evidence
    // replaces it.
    let mut s = server();
    let readings: Vec<Value> = (1..=501)
        .map(|i| json!({ "id": i, "kind": "pitch", "value": 40, "part": 0, "wall": 0 }))
        .collect();
    let sheets: Vec<Value> = (0..51)
        .map(|i| {
            json!({ "file": format!("s{i}.pdf"), "page": 0, "role": "roof_plan", "title": "",
                         "scale": 100, "origin_sheet_mm": ORIGIN })
        })
        .collect();
    for (name, ev) in [
        (
            "many_readings",
            json!({ "sheets": [], "readings": readings }),
        ),
        ("many_sheets", json!({ "sheets": sheets, "readings": [] })),
    ] {
        let id = file_job(&mut s, name, ev);
        let c = s.call_tool("calc", &json!({ "id": id }));
        assert!(c.is_ok(), "{name}: {c:?}");
        let v = call(&mut s, "check_roof", json!({ "id": id }));
        assert!(
            with_code(&v, "evidence_reading").is_empty(),
            "{name}: {v:#}"
        );
        assert!(
            with_code(&v, "sheet_not_attached").is_empty(),
            "{name}: {v:#}"
        );
        let over = with_code(&v, "evidence_over_limit");
        assert_eq!(over.len(), 1, "{name}: {v:#}");
        assert_eq!(over[0]["status"], "cannot_check", "{}", over[0]);
        assert_eq!(over[0]["reason"], "evidence_over_limit", "{}", over[0]);
        let drawing = with_code(&v, "drawing_not_checked");
        assert_eq!(drawing.len(), 1, "{name}: {v:#}");
        assert_eq!(
            drawing[0]["reason"], "evidence_over_limit",
            "{}",
            drawing[0]
        );
        assert!(with_code(&v, "calc_ok").len() == 1, "{name}: {v:#}");
        // The repair path: set_evidence replaces it.
        register(
            &mut s,
            &id,
            json!([]),
            json!([{ "kind": "roof_area", "value": 100 }]),
        );
        let v = call(&mut s, "check_roof", json!({ "id": id }));
        assert!(
            with_code(&v, "evidence_over_limit").is_empty(),
            "{name}: {v:#}"
        );
        assert_eq!(with_code(&v, "evidence_reading").len(), 1, "{name}: {v:#}");
    }
}

// TEST-001 (release-0.13.0 review): each roof plan gets its own shares when
// check_roof reads more than one sheet (reviewer's `tests/gap_multi_sheet.rs`).

fn sheet_items(v: &Value, sheet: u64, code: &str) -> Vec<Value> {
    with_code(v, code)
        .into_iter()
        .filter(|i| i["target"]["sheet"] == sheet)
        .collect()
}

/// Two roof plans in two files whose path order is the reverse of the
/// evidence order: each sheet's items come from its own file.
#[test]
fn test001_two_roof_plans_each_get_their_own_files_shares() {
    let mut s = server();
    let id = hip_job(&mut s);
    attach(&mut s, &id, "z-exact.pdf", &pdf(&roof_plan(4.0)));
    attach(&mut s, &id, "a-shifted.pdf", &pdf(&roof_plan(3.0)));
    register(
        &mut s,
        &id,
        json!([
            roof_plan_sheet("z-exact.pdf", 100.0),
            roof_plan_sheet("a-shifted.pdf", 100.0)
        ]),
        json!([]),
    );
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let ridge = |sheet| {
        sheet_items(&v, sheet, "roof_lines_on_drawing")
            .into_iter()
            .find(|i| i["detail"] == "ridge")
            .unwrap_or_else(|| panic!("ridge of sheet {sheet}: {v:#}"))
    };
    assert_eq!(ridge(0)["status"], "ok", "sheet 0 is the exact plan: {v:#}");
    assert_eq!(
        ridge(1)["status"],
        "warning",
        "sheet 1 has its ridge elsewhere: {v:#}"
    );
}

/// Two sheets on the same file and page with different origins: the second
/// sheet's items are its own, not the first's.
#[test]
fn test001_two_sheets_on_one_page_each_get_their_own_shares() {
    let mut s = server();
    let id = hip_job(&mut s);
    attach(&mut s, &id, "roofplan.pdf", &pdf(&roof_plan(4.0)));
    let mut off = roof_plan_sheet("roofplan.pdf", 100.0);
    off["origin_sheet_mm"] = json!([ORIGIN[0] + 7.0, ORIGIN[1] - 7.0]);
    register(
        &mut s,
        &id,
        json!([roof_plan_sheet("roofplan.pdf", 100.0), off]),
        json!([]),
    );
    let v = call(&mut s, "check_roof", json!({ "id": id }));
    let walls0 = sheet_items(&v, 0, "outline_on_drawing");
    let walls1 = sheet_items(&v, 1, "outline_on_drawing");
    assert_eq!(walls0.len(), 4, "{v:#}");
    assert_eq!(walls1.len(), 4, "{v:#}");
    assert!(walls0.iter().all(|i| i["status"] == "ok"), "{walls0:#?}");
    assert!(
        walls1.iter().all(|i| i["status"] == "warning"),
        "{walls1:#?}"
    );
}
