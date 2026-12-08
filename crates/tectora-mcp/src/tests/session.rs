//! The check session over MCP (plan `target/work/check-session/plan.md`,
//! design 1 to 6, acceptance criteria 1 to 9, 11 and 12; ADR 0011 draft):
//! `start_check`, `report_finding`, `finish_check`, `cancel_check`,
//! `get_check`, the write gate (`check_open`, `fix_rounds_used`), rounds,
//! expiry, the user's Accept and Revert all, finding targets across
//! reverts, and the checker's role in the live status.
//!
//! The job is the 10 × 8 m hip of `tests/check.rs` with its synthetic roof
//! plan registered at 1:100 and one reading (id 7, eave height of wall 0).
//! Everything goes through `Server::call_tool`, so these tests compile
//! before the tools exist and fail with `unknown tool`.
//!
//! The "test clock" of AC 6 is the check file's own times: a test moves
//! `open.last_call_ms` / `open.started_ms` in `.activity/<id>.check.json`
//! (the plan's `OpenCheck` field names) instead of waiting.

use serde_json::{Value, json};
use tectora_core::store::{Store, USER_ACTOR, now_ms};

use crate::Server;
use crate::tests::check::{attach, hip_job, pdf, roof_plan, roof_plan_sheet};

/// The eight checklist codes (`checksession::CHECKLIST`), in order.
const CHECKLIST: [&str; 8] = [
    "scale",
    "outline",
    "eave_heights",
    "overhang",
    "roof_form",
    "counts",
    "readings",
    "roof_check",
];
/// The four check tools that write, and the one that reads.
const CHECK_WRITES: [&str; 4] = [
    "start_check",
    "report_finding",
    "finish_check",
    "cancel_check",
];
const READING_ID: u64 = 7;
/// The builder's value of reading 7 (eave height, m).
const READING_VALUE: f64 = 3.0;
pub(super) const MINUTE: u64 = 60_000;

pub(super) fn server() -> Server {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-session-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    s.client = "Claude".into();
    s
}

pub(super) fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.call_tool(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub(super) fn refused(s: &mut Server, name: &str, args: Value) -> String {
    match s.call_tool(name, &args) {
        Ok(v) => panic!("{name}: accepted {v:#}"),
        Err(e) => e,
    }
}

pub(super) fn assert_code(e: &str, code: &str) {
    assert!(
        e.starts_with(&format!("{code}:")),
        "expected a refusal starting `{code}:`, got `{e}`"
    );
}

/// The hip job with its roof plan attached and registered at 1:100 and
/// reading 7 (eave height of wall 0, read at a sheet position).
pub(super) fn checked_job(s: &mut Server) -> String {
    let id = hip_job(s);
    attach(s, &id, "roofplan.pdf", &pdf(&roof_plan(4.0)));
    set_reading(s, &id, READING_VALUE, "+3,000");
    id
}

/// Registers the roof plan and reading 7 with `value`.
fn set_reading(s: &mut Server, id: &str, value: f64, text: &str) -> Value {
    call(
        s,
        "set_evidence",
        json!({ "id": id, "summary": "Values read from the roof plan",
                "sheets": [roof_plan_sheet("roofplan.pdf", 100.0)],
                "readings": [{ "id": READING_ID, "kind": "eave_height", "value": value, "text": text,
                               "part": 0, "wall": 0, "sheet": 0, "at_sheet_mm": [100.0, 205.0] }] }),
    )
}

pub(super) fn start(s: &mut Server, id: &str) -> Value {
    call(
        s,
        "start_check",
        json!({ "id": id, "summary": "Checking the roof against its drawings" }),
    )
}

pub(super) fn check_id(start: &Value) -> String {
    start["check_id"]
        .as_str()
        .unwrap_or_else(|| panic!("check_id: {start:#}"))
        .to_string()
}

/// A finding on wall `wall` of building 0 under checklist item `item`.
fn finding_args(check: &str, item: &str, wall: u64) -> Value {
    json!({ "check_id": check, "summary": "The overhang of wall 0 is 0,80 m on the drawing, 0,50 m in the job.",
            "severity": "error", "checklist": item, "target": { "part": 0, "wall": wall },
            "drawing": { "file": "roofplan.pdf", "page": 0, "at_sheet_mm": [100.0, 205.0] },
            "expected": 0.8, "actual": 0.5, "unit": "m" })
}

pub(super) fn report(s: &mut Server, check: &str, item: &str) -> Value {
    call(s, "report_finding", finding_args(check, item, 0))
}

/// A `finish_check` answer that passes for the check `start` opened:
/// every item `ok` with a note (items in `findings` answered `finding`),
/// the scale of the roof plan from two dimensions at 1:100, the counts of
/// the hip (none), every reading of the brief re-read at the builder's
/// value, every earlier finding answered `resolved`.
pub(super) fn answers(start: &Value, findings: &[&str]) -> Value {
    let checklist: Vec<Value> = CHECKLIST
        .iter()
        .map(|&item| {
            let result = if findings.contains(&item) {
                "finding"
            } else {
                "ok"
            };
            let mut a = json!({ "item": item, "result": result,
                                "note": format!("{item}: roofplan.pdf looked at") });
            match item {
                "scale" => {
                    a["sheet"] = json!(0);
                    a["dimensions"] = json!([{ "written_m": 10.0, "sheet_mm": 100.0 },
                                             { "written_m": 8.0, "sheet_mm": 80.0 }]);
                }
                "counts" => a["counted"] = json!({ "dormers": 0, "windows": 0, "chimneys": 0 }),
                _ => {}
            }
            a
        })
        .collect();
    let readings: Vec<Value> = start["readings"]
        .as_array()
        .unwrap_or_else(|| panic!("readings: {start:#}"))
        .iter()
        .map(|r| json!({ "id": r["id"], "value": READING_VALUE, "text": "+3,000" }))
        .collect();
    let rechecked: Vec<Value> = start["earlier_findings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|f| json!({ "finding": f["id"], "resolved": true, "note": "fixed as drawn" }))
        .collect();
    json!({ "check_id": start["check_id"], "summary": "Checked every item",
            "checklist": checklist, "readings": readings, "rechecked": rechecked })
}

/// `answers` with every earlier finding answered still open.
pub(super) fn answers_unresolved(start: &Value, findings: &[&str]) -> Value {
    let mut a = answers(start, findings);
    for r in a["rechecked"].as_array_mut().unwrap() {
        r["resolved"] = json!(false);
        r["note"] = json!("still as before");
    }
    a
}

fn item<'a>(a: &'a mut Value, name: &str) -> &'a mut Value {
    a["checklist"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["item"] == name)
        .unwrap()
}

pub(super) fn get_check(s: &mut Server, id: &str) -> Value {
    call(s, "get_check", json!({ "id": id }))
}

pub(super) fn check_path(s: &Server, id: &str) -> std::path::PathBuf {
    s.store.activity_dir().join(format!("{id}.check.json"))
}

pub(super) fn check_file(s: &Server, id: &str) -> Value {
    let p = check_path(s, id);
    serde_json::from_slice(&std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .unwrap()
}

/// The check file without the open check's `last_call_ms`: a refused
/// call with the open check's handle saves nothing else, but keeps the
/// check from expiring (fix-r1 F8, BUG-006).
fn check_file_but_last_call(s: &Server, id: &str) -> Value {
    let mut v = check_file(s, id);
    if let Some(o) = v["open"].as_object_mut() {
        o.remove("last_call_ms");
    }
    v
}

pub(super) fn job_bytes(s: &Server, id: &str) -> Vec<u8> {
    std::fs::read(s.store.path(id).unwrap()).unwrap()
}

/// An AI write that changes the job (the builder's fix).
pub(super) fn ai_write(s: &mut Server, id: &str, pitch: f64) -> Result<Value, String> {
    s.call_tool(
        "update_edges",
        &json!({ "id": id, "summary": "Pitch as on the section",
                 "changes": [{ "index": 0, "pitch_deg": pitch }] }),
    )
}

/// One whole check with one new finding (on `overhang`), every earlier
/// finding still open; returns the finish answer.
fn check_with_finding(s: &mut Server, id: &str) -> Value {
    let st = start(s, id);
    report(s, &check_id(&st), "overhang");
    call(s, "finish_check", answers_unresolved(&st, &["overhang"]))
}

pub(super) fn cleanup(s: &Server) {
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

// ------------------------------------------------------------------ AC 1

#[test]
fn start_check_returns_the_handle_round_brief_checklist_and_blind_readings() {
    let mut s = server();
    let id = checked_job(&mut s);
    let bytes = job_bytes(&s, &id);
    let log = s.store.activity(&id).len();
    let v = start(&mut s, &id);
    let handle = check_id(&v);
    let (seq, hex) = handle.split_once('-').expect("c<seq>-<hex>");
    assert_eq!(seq, "c1", "{handle}");
    assert!(
        hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()),
        "{handle}"
    );
    assert_eq!(v["id"], id.as_str());
    assert_eq!(v["round"], 1);
    assert_eq!(v["cycle"]["fix_rounds_used"], 0, "{v:#}");
    assert_eq!(v["cycle"]["fix_rounds_left"], 2, "{v:#}");
    assert!(v["brief"].as_str().is_some_and(|b| b.len() > 200), "{v:#}");
    assert_eq!(v["checklist"], json!(CHECKLIST));
    assert_eq!(v["job"]["parts"], 1, "{v:#}");
    assert_eq!(v["sheets"][0]["file"], "roofplan.pdf", "{v:#}");
    assert_eq!(v["sheets"][0]["role"], "roof_plan", "{v:#}");
    assert!(
        v["sheets"][0].get("scale").is_none(),
        "the scale is left out: {v:#}"
    );
    let readings = v["readings"].as_array().expect("readings");
    assert_eq!(readings.len(), 1, "{v:#}");
    assert_eq!(readings[0]["id"], READING_ID);
    assert_eq!(readings[0]["kind"], "eave_height");
    assert_eq!(readings[0]["wall"], 0);
    assert_eq!(readings[0]["at_sheet_mm"], json!([100.0, 205.0]));
    assert!(readings[0].get("value").is_none(), "blind re-read: {v:#}");
    assert!(readings[0].get("text").is_none(), "blind re-read: {v:#}");
    assert_eq!(v["earlier_findings"], json!([]), "{v:#}");
    // The deterministic check as check_roof gives it.
    let rc = call(&mut s, "check_roof", json!({ "id": id }));
    assert_eq!(v["roof_check"]["status"], rc["status"], "{v:#}");
    assert_eq!(v["roof_check"]["counts"], rc["counts"], "{v:#}");
    // The check file exists; the job is not written or logged.
    assert!(check_path(&s, &id).is_file());
    assert_eq!(job_bytes(&s, &id), bytes, "the job file is byte-identical");
    assert_eq!(s.store.activity(&id).len(), log, "no change-log entry");
    cleanup(&s);
}

#[test]
fn start_check_on_a_job_that_does_not_exist_is_refused() {
    let mut s = server();
    let e = refused(
        &mut s,
        "start_check",
        json!({ "id": "no-such-job", "summary": "Check it" }),
    );
    assert!(!e.contains("unknown tool"), "{e}");
    assert!(e.contains("no-such-job"), "{e}");
    assert!(!check_path(&s, "no-such-job").exists());
    cleanup(&s);
}

#[test]
fn a_second_start_check_is_refused_check_open() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let e = refused(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Check again" }),
    );
    assert_code(&e, "check_open");
    assert!(e.contains("get_check"), "{e}");
    cleanup(&s);
}

#[test]
fn two_checkers_starting_at_once_get_exactly_one_check() {
    // The seq and the file are picked under the job's lock (lesson
    // 2026-11-14): two servers (two clients) on one library.
    let mut s = server();
    let id = checked_job(&mut s);
    let dir = s.store.dir.clone();
    let results: Vec<Result<Value, String>> = (0..2)
        .map(|i| {
            let (dir, id) = (dir.clone(), id.clone());
            std::thread::spawn(move || {
                let mut t = Server::new(Store::new(dir).unwrap());
                t.client = format!("Client {i}");
                t.call_tool("start_check", &json!({ "id": id, "summary": "Check" }))
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect();
    let won = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(won, 1, "{results:?}");
    let lost = results.iter().find_map(|r| r.as_ref().err()).unwrap();
    assert!(
        lost.starts_with("check_open:") || lost.starts_with("busy:"),
        "{lost}"
    );
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 2

/// Write tools that take a job `id` and stay allowed while the job is
/// checked: the registry's own list (`ALLOWED_DURING_CHECK`, plan design
/// 3; one list for the code and the test, ARCH-005). (`roof_helper` takes
/// an optional `summary`: it is a write when it applies, so it is frozen
/// with the others.)
pub(super) fn allowed_during_check() -> Vec<&'static str> {
    crate::tools::session::ALLOWED_DURING_CHECK
        .iter()
        .map(|(n, _)| *n)
        .collect()
}

#[test]
fn every_write_tool_on_a_job_under_check_is_refused_check_open() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let bytes = job_bytes(&s, &id);
    let log = s.store.activity(&id).len();
    let files = s.store.attachments(&id).len();
    let tools = crate::tools::tools();
    let writes_with_id: Vec<String> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| {
            let p = &t["inputSchema"]["properties"];
            p.get("summary").is_some() && p.get("id").is_some()
        })
        .filter_map(|t| t["name"].as_str().map(String::from))
        .collect();
    assert!(writes_with_id.len() > 25, "{writes_with_id:?}");
    let mut wrong = Vec::new();
    let allowed = allowed_during_check();
    for name in writes_with_id
        .iter()
        .filter(|n| !allowed.contains(&n.as_str()))
    {
        match s.call_tool(name, &json!({ "id": id, "summary": "A change" })) {
            Ok(v) => wrong.push(format!("{name}: accepted {v}")),
            Err(e) if !e.starts_with("check_open:") => wrong.push(format!("{name}: `{e}`")),
            Err(e) => {
                if !e.contains("get_check") || !e.contains("cancel_check") {
                    wrong.push(format!(
                        "{name}: the refusal names neither get_check nor cancel_check: `{e}`"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(job_bytes(&s, &id), bytes, "the job file is unchanged");
    assert_eq!(s.store.activity(&id).len(), log, "nothing logged");
    assert_eq!(s.store.attachments(&id).len(), files, "no file changed");
    assert!(s.store.exists(&id));
    cleanup(&s);
}

#[test]
fn a_real_ai_edit_of_a_job_under_check_is_refused_and_the_same_edit_of_another_job_saves() {
    let mut s = server();
    let id = checked_job(&mut s);
    let other = hip_job(&mut s);
    start(&mut s, &id);
    let bytes = job_bytes(&s, &id);
    let e = ai_write(&mut s, &id, 35.0).unwrap_err();
    assert_code(&e, "check_open");
    assert!(e.contains("Claude (check)"), "names the checker: {e}");
    assert_eq!(job_bytes(&s, &id), bytes);
    let v = ai_write(&mut s, &other, 35.0).unwrap();
    assert_eq!(v["saved"], true, "{v:#}");
    cleanup(&s);
}

#[test]
fn a_second_server_on_the_same_library_is_gated_too() {
    // The store layer: another client's MCP server process.
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let mut other = Server::new(Store::new(s.store.dir.clone()).unwrap());
    other.client = "Codex".into();
    let e = ai_write(&mut other, &id, 35.0).unwrap_err();
    assert_code(&e, "check_open");
    cleanup(&s);
}

#[test]
fn the_check_tools_are_not_frozen_by_their_own_check() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    report(&mut s, &check_id(&st), "overhang");
    get_check(&mut s, &id);
    call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "The check chat was closed" }),
    );
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 3

#[test]
fn report_finding_stores_a_finding_with_a_rising_id_and_a_snapshot() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    let a = report(&mut s, &c, "overhang");
    let first = a["finding"]["id"]
        .as_u64()
        .unwrap_or_else(|| panic!("{a:#}"));
    let was = &a["finding"]["target"]["was"];
    let ends = was["wall"]
        .as_array()
        .unwrap_or_else(|| panic!("was.wall: {a:#}"));
    assert_eq!(ends.len(), 2, "{a:#}");
    assert!(was["wall_def"].is_object(), "{a:#}");
    assert_eq!(a["findings"], 1, "{a:#}");
    assert_eq!(a["design_changed"], false, "{a:#}");
    let b = call(
        &mut s,
        "report_finding",
        json!({ "check_id": c, "summary": "Reading 7 is the cornice, not the eave.",
                "severity": "warning", "checklist": "eave_heights", "target": { "reading": READING_ID } }),
    );
    let second = b["finding"]["id"].as_u64().unwrap();
    assert!(second > first, "{first} then {second}");
    assert_eq!(
        b["finding"]["target"]["was"]["reading"]["kind"], "eave_height",
        "{b:#}"
    );
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "open", "{g:#}");
    assert_eq!(g["findings"].as_array().map(Vec::len), Some(2), "{g:#}");
    assert_eq!(g["findings"][0]["target_state"], "same", "{g:#}");
    assert_eq!(g["findings"][0]["source"], "checker", "{g:#}");
    cleanup(&s);
}

#[test]
fn get_check_never_gives_the_check_handle() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    report(&mut s, &c, "overhang");
    let g = get_check(&mut s, &id);
    let text = g.to_string();
    assert!(!text.contains(&c), "{g:#}");
    assert!(
        g["open"].get("check_id").is_none_or(Value::is_null),
        "{g:#}"
    );
    assert_eq!(g["open"]["actor"], "Claude (check)", "{g:#}");
    cleanup(&s);
}

#[test]
fn report_finding_refusals_carry_their_code_and_save_nothing() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    let before = check_file_but_last_call(&s, &id);
    let cases: Vec<(&str, Value, &str)> = vec![
        (
            "unknown check id",
            {
                let mut a = finding_args("c9-00000000", "overhang", 0);
                a["check_id"] = json!("c9-00000000");
                a
            },
            "check_unknown",
        ),
        (
            "wall not in the job",
            finding_args(&c, "overhang", 9),
            "finding_target",
        ),
        (
            "building not in the job",
            {
                let mut a = finding_args(&c, "outline", 0);
                a["target"] = json!({ "part": 3 });
                a
            },
            "finding_target",
        ),
        (
            "reading not in the job",
            {
                let mut a = finding_args(&c, "readings", 0);
                a["target"] = json!({ "reading": 99 });
                a
            },
            "finding_target",
        ),
        (
            "sheet not in the job",
            {
                let mut a = finding_args(&c, "scale", 0);
                a["target"] = json!({ "sheet": 4 });
                a
            },
            "finding_target",
        ),
        (
            "drawing file name",
            {
                let mut a = finding_args(&c, "overhang", 0);
                a["drawing"] = json!({ "file": "../../etc/passwd", "page": 0 });
                a
            },
            "finding_file",
        ),
        (
            "number out of range",
            {
                let mut a = finding_args(&c, "overhang", 0);
                a["expected"] = json!(1.0e300);
                a
            },
            "out_of_range",
        ),
        (
            "position out of range",
            {
                let mut a = finding_args(&c, "overhang", 0);
                a["drawing"] =
                    json!({ "file": "roofplan.pdf", "page": 0, "at_sheet_mm": [1.0e300, 0.0] });
                a
            },
            "out_of_range",
        ),
    ];
    let mut wrong = Vec::new();
    for (what, args, code) in cases {
        match s.call_tool("report_finding", &args) {
            Ok(v) => wrong.push(format!("{what}: accepted {v}")),
            Err(e) if !e.starts_with(&format!("{code}:")) => {
                wrong.push(format!("{what}: `{e}` lacks {code}"))
            }
            Err(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(
        check_file_but_last_call(&s, &id),
        before,
        "a refused call saves nothing"
    );
    cleanup(&s);
}

#[test]
fn the_51st_finding_of_a_check_is_refused_finding_limit() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    for _ in 0..50 {
        report(&mut s, &c, "overhang");
    }
    let mut before = check_file_but_last_call(&s, &id);
    let e = refused(&mut s, "report_finding", finding_args(&c, "overhang", 0));
    assert_code(&e, "finding_limit");
    // fix-r2 G6: the refusal is remembered, so the check cannot pass;
    // fix-r3 H3: as the per-check limit, not a full file.
    before["open"]["findings_capped"] = json!(true);
    assert_eq!(check_file_but_last_call(&s, &id), before);
    cleanup(&s);
}

#[test]
fn a_finding_for_a_closed_check_is_refused_check_closed() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "The check chat was closed" }),
    );
    let e = refused(&mut s, "report_finding", finding_args(&c, "overhang", 0));
    assert_code(&e, "check_closed");
    assert!(e.contains("cancel"), "the text says how it closed: {e}");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 4

#[test]
fn finish_check_refusals_carry_their_code_and_leave_the_check_open() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    report(&mut s, &c, "overhang");
    let ok = || answers(&st, &["overhang"]);
    let mut cases: Vec<(&str, Value, &str)> = Vec::new();
    cases.push((
        "an item missing",
        {
            let mut a = ok();
            a["checklist"]
                .as_array_mut()
                .unwrap()
                .retain(|i| i["item"] != "roof_form");
            a
        },
        "checklist_incomplete",
    ));
    cases.push((
        "an empty note",
        {
            let mut a = ok();
            item(&mut a, "outline")["note"] = json!("  ");
            a
        },
        "checklist_incomplete",
    ));
    cases.push((
        "ok with a finding of that item",
        {
            let mut a = ok();
            item(&mut a, "overhang")["result"] = json!("ok");
            a
        },
        "checklist_mismatch",
    ));
    cases.push((
        "finding without a finding of that item",
        {
            let mut a = ok();
            item(&mut a, "outline")["result"] = json!("finding");
            a
        },
        "checklist_mismatch",
    ));
    cases.push((
        "scale ok without dimensions",
        {
            let mut a = ok();
            item(&mut a, "scale")
                .as_object_mut()
                .unwrap()
                .remove("dimensions");
            a
        },
        "scale_evidence",
    ));
    cases.push((
        "scale ok with one dimension",
        {
            let mut a = ok();
            item(&mut a, "scale")["dimensions"] = json!([{ "written_m": 10.0, "sheet_mm": 100.0 }]);
            a
        },
        "scale_evidence",
    ));
    cases.push(("scale ok with a zero dimension", {
        let mut a = ok();
        item(&mut a, "scale")["dimensions"] =
            json!([{ "written_m": 10.0, "sheet_mm": 100.0 }, { "written_m": 0.0, "sheet_mm": 80.0 }]);
        a
    }, "scale_evidence"));
    cases.push((
        "counts ok without counted",
        {
            let mut a = ok();
            item(&mut a, "counts")
                .as_object_mut()
                .unwrap()
                .remove("counted");
            a
        },
        "counts_missing",
    ));
    cases.push((
        "a reading not answered",
        {
            let mut a = ok();
            a["readings"] = json!([]);
            a
        },
        "readings_unanswered",
    ));
    cases.push((
        "cannot_read without a note",
        {
            let mut a = ok();
            a["readings"] = json!([{ "id": READING_ID, "cannot_read": true }]);
            a
        },
        "readings_unanswered",
    ));
    cases.push((
        "a re-read out of range",
        {
            let mut a = ok();
            a["readings"] = json!([{ "id": READING_ID, "value": 1.0e300 }]);
            a
        },
        "out_of_range",
    ));
    let before = check_file_but_last_call(&s, &id);
    let mut wrong = Vec::new();
    for (what, args, code) in cases {
        match s.call_tool("finish_check", &args) {
            Ok(v) => wrong.push(format!("{what}: accepted {v}")),
            Err(e) if !e.starts_with(&format!("{code}:")) => {
                wrong.push(format!("{what}: `{e}` lacks {code}"))
            }
            Err(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(check_file_but_last_call(&s, &id), before, "nothing saved");
    assert_eq!(get_check(&mut s, &id)["state"], "open");
    cleanup(&s);
}

#[test]
fn checklist_incomplete_lists_what_is_missing() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    a["checklist"]
        .as_array_mut()
        .unwrap()
        .retain(|i| i["item"] != "roof_form" && i["item"] != "counts");
    let e = refused(&mut s, "finish_check", a);
    assert_code(&e, "checklist_incomplete");
    assert!(e.contains("roof_form") && e.contains("counts"), "{e}");
    cleanup(&s);
}

#[test]
fn a_recheck_must_answer_every_earlier_finding() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    let st = start(&mut s, &id);
    let earlier = st["earlier_findings"]
        .as_array()
        .unwrap_or_else(|| panic!("{st:#}"));
    assert_eq!(earlier.len(), 1, "{st:#}");
    assert_eq!(st["round"], 2, "{st:#}");
    let mut a = answers(&st, &[]);
    a["rechecked"] = json!([]);
    let e = refused(&mut s, "finish_check", a);
    assert_code(&e, "findings_unanswered");
    assert_eq!(get_check(&mut s, &id)["state"], "open");
    cleanup(&s);
}

#[test]
fn a_valid_finish_without_findings_passes_and_closes_the_check() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let f = call(&mut s, "finish_check", answers(&st, &[]));
    assert_eq!(f["result"], "passed", "{f:#}");
    assert_eq!(
        f["next"]["code"].as_str().or(f["next"].as_str()),
        Some("tell_user_passed"),
        "{f:#}"
    );
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "passed", "{g:#}");
    assert_eq!(g["last_check"]["end"], "finished", "{g:#}");
    // The job is free again.
    assert_eq!(ai_write(&mut s, &id, 35.0).unwrap()["saved"], true);
    cleanup(&s);
}

/// The findings `source: server` of the newest check, from `get_check`.
fn server_findings(g: &Value) -> Vec<Value> {
    g["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("findings: {g:#}"))
        .iter()
        .filter(|f| f["source"] == "server")
        .cloned()
        .collect()
}

#[test]
fn a_reread_value_outside_the_tolerance_makes_one_reading_mismatch() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    // Eave height tolerance 0.02 m (roofcheck::evidence::HEIGHT_TOL_M).
    a["readings"] = json!([{ "id": READING_ID, "value": READING_VALUE + 0.05, "text": "+3,050" }]);
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "findings", "{f:#}");
    let g = get_check(&mut s, &id);
    let derived = server_findings(&g);
    assert_eq!(derived.len(), 1, "{g:#}");
    assert_eq!(derived[0]["checklist"], "readings");
    assert_eq!(derived[0]["severity"], "warning");
    assert!(
        derived[0].to_string().contains("reading_mismatch"),
        "{:#}",
        derived[0]
    );
    assert_eq!(derived[0]["target"]["reading"], READING_ID);
    cleanup(&s);
}

#[test]
fn a_reread_value_inside_the_tolerance_makes_no_finding() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    a["readings"] = json!([{ "id": READING_ID, "value": READING_VALUE + 0.01, "text": "+3,010" }]);
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "passed", "{f:#}");
    assert!(server_findings(&get_check(&mut s, &id)).is_empty());
    cleanup(&s);
}

#[test]
fn a_reading_the_checker_cannot_read_needs_a_note_and_makes_no_finding() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    a["readings"] = json!([{ "id": READING_ID, "cannot_read": true, "note": "outlined text" }]);
    let f = call(&mut s, "finish_check", a);
    // fix-r3 H1: with no value re-read the readings were not checked.
    assert_eq!(f["result"], "incomplete", "{f:#}");
    cleanup(&s);
}

#[test]
fn a_wrong_count_makes_one_count_mismatch() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    item(&mut a, "counts")["counted"] = json!({ "dormers": 1, "windows": 0, "chimneys": 0 });
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "findings", "{f:#}");
    let derived = server_findings(&get_check(&mut s, &id));
    assert_eq!(derived.len(), 1, "{derived:#?}");
    assert_eq!(derived[0]["checklist"], "counts");
    assert!(
        derived[0].to_string().contains("count_mismatch"),
        "{:#}",
        derived[0]
    );
    cleanup(&s);
}

#[test]
fn two_dimensions_at_1_50_against_evidence_at_1_100_make_one_scale_mismatch() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    item(&mut a, "scale")["dimensions"] =
        json!([{ "written_m": 5.0, "sheet_mm": 100.0 }, { "written_m": 4.0, "sheet_mm": 80.0 }]);
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "findings", "{f:#}");
    let derived = server_findings(&get_check(&mut s, &id));
    assert_eq!(derived.len(), 1, "{derived:#?}");
    assert_eq!(derived[0]["checklist"], "scale");
    assert!(
        derived[0].to_string().contains("scale_mismatch"),
        "{:#}",
        derived[0]
    );
    cleanup(&s);
}

#[test]
fn two_dimensions_within_one_percent_of_the_evidence_scale_make_no_finding() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    // 1:100.5 and 1:99.6: inside 1 % of 1:100 and of each other.
    item(&mut a, "scale")["dimensions"] =
        json!([{ "written_m": 12.5, "sheet_mm": 124.4 }, { "written_m": 8.0, "sheet_mm": 80.3 }]);
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "passed", "{f:#}");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 5

#[test]
fn after_two_fix_rounds_ai_writes_and_new_checks_are_refused_fix_rounds_used() {
    let mut s = server();
    let id = checked_job(&mut s);
    // Check 1 with a finding, a fix, check 2 with a finding, a fix.
    let f1 = check_with_finding(&mut s, &id);
    assert_eq!(f1["result"], "findings", "{f1:#}");
    // Fix round 1 of 2 runs now.
    assert_eq!(f1["cycle"]["fix_rounds_used"], 1, "{f1:#}");
    assert_eq!(f1["cycle"]["fix_rounds_left"], 1, "{f1:#}");
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    let f2 = check_with_finding(&mut s, &id);
    // Fix round 2 of 2 runs now.
    assert_eq!(f2["cycle"]["fix_rounds_used"], 2, "{f2:#}");
    assert_eq!(f2["cycle"]["fix_rounds_left"], 0, "{f2:#}");
    assert!(ai_write(&mut s, &id, 36.0).is_ok());
    // Check 3 with a finding: the rest is the user's.
    let f3 = check_with_finding(&mut s, &id);
    assert_eq!(f3["cycle"]["fix_rounds_left"], 0, "{f3:#}");
    let next = f3["next"].to_string();
    assert!(next.contains("tell_user_handed_over"), "{f3:#}");
    let bytes = job_bytes(&s, &id);
    let e = ai_write(&mut s, &id, 37.0).unwrap_err();
    assert_code(&e, "fix_rounds_used");
    assert_eq!(job_bytes(&s, &id), bytes);
    let e = refused(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Check 4" }),
    );
    assert_code(&e, "fix_rounds_used");
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "handed_over", "{g:#}");
    assert_eq!(g["cycle"]["fix_rounds_left"], 0, "{g:#}");
    assert_eq!(g["cycle"]["handed_over"], true, "{g:#}");
    assert_eq!(g["next"], "hand_to_user", "{g:#}");
    cleanup(&s);
}

#[test]
fn a_check_with_no_open_finding_passes_and_resets_the_cycle() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    assert_eq!(get_check(&mut s, &id)["cycle"]["fix_rounds_used"], 1);
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    // The re-check finds the earlier finding resolved and nothing new.
    let st = start(&mut s, &id);
    let f = call(&mut s, "finish_check", answers(&st, &[]));
    assert_eq!(f["result"], "passed", "{f:#}");
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "passed", "{g:#}");
    assert_eq!(g["cycle"]["fix_rounds_used"], 0, "{g:#}");
    assert_eq!(g["cycle"]["fix_rounds_left"], 2, "{g:#}");
    cleanup(&s);
}

#[test]
fn a_cancelled_check_changes_no_counter() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    let before = get_check(&mut s, &id)["cycle"].clone();
    start(&mut s, &id);
    let c = call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "The check chat was closed" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    let g = get_check(&mut s, &id);
    assert_eq!(g["cycle"], before, "{g:#}");
    assert_eq!(g["last_check"]["end"], "cancelled", "{g:#}");
    cleanup(&s);
}

#[test]
fn the_counters_survive_25_further_checks_and_the_kept_list_is_trimmed() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    for _ in 0..25 {
        start(&mut s, &id);
        call(
            &mut s,
            "cancel_check",
            json!({ "id": id, "summary": "Ended early" }),
        );
    }
    let st = start(&mut s, &id);
    assert!(check_id(&st).starts_with("c27-"), "{st:#}");
    let file = check_file(&s, &id);
    let kept = file["checks"].as_array().unwrap().len();
    // The cap is above the most checks of a cycle with open findings
    // (decisions PR B 2: 24, was 20).
    assert!(
        kept <= tectora_core::checksession::MAX_CHECKS_KEPT,
        "{kept} checks kept"
    );
    assert!(kept < 26, "the list is trimmed: {kept} checks kept");
    assert_eq!(file["cycle"]["checks_finished"], 1, "{file:#}");
    assert_eq!(st["cycle"]["fix_rounds_used"], 1, "{st:#}");
    // Finding ids never come back after the trim.
    let f = report(&mut s, &check_id(&st), "overhang");
    assert!(f["finding"]["id"].as_u64().unwrap() >= 2, "{f:#}");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 6

/// Moves the open check's times in its file (the test clock).
pub(super) fn age_open_check(s: &Server, id: &str, started_ago: i64, idle: i64) {
    let mut v = check_file(s, id);
    let now = now_ms() as i64;
    v["open"]["started_ms"] = json!(now - started_ago);
    v["open"]["last_call_ms"] = json!(now - idle);
    std::fs::write(check_path(s, id), serde_json::to_vec(&v).unwrap()).unwrap();
}

#[test]
fn a_check_idle_for_31_minutes_expires_and_an_ai_write_succeeds() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    age_open_check(&s, &id, 40 * MINUTE as i64, 31 * MINUTE as i64);
    let v = ai_write(&mut s, &id, 35.0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(v["saved"], true);
    let g = get_check(&mut s, &id);
    assert_ne!(g["state"], "open", "{g:#}");
    assert_eq!(g["last_check"]["end"], "expired", "{g:#}");
    cleanup(&s);
}

#[test]
fn a_check_whose_last_call_is_a_day_ahead_expires() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let day = 24 * 60 * MINUTE as i64;
    age_open_check(&s, &id, -day, -day);
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    assert_eq!(get_check(&mut s, &id)["last_check"]["end"], "expired");
    cleanup(&s);
}

#[test]
fn get_check_shows_when_an_open_check_expires() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let g = get_check(&mut s, &id);
    let open = &g["open"];
    let started = open["started_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("{g:#}"));
    let expires = open["expires_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("{g:#}"));
    assert!(
        expires > started && expires <= started + 120 * MINUTE,
        "{g:#}"
    );
    assert_eq!(g["next"], "wait", "{g:#}");
    cleanup(&s);
}

#[test]
fn cancel_check_closes_an_open_check_and_is_refused_check_none_without_one() {
    let mut s = server();
    let id = checked_job(&mut s);
    let e = refused(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "End it" }),
    );
    assert_code(&e, "check_none");
    start(&mut s, &id);
    // Any AI may end an abandoned check (Q6), once it idles for
    // CANCEL_BY_OTHER_IDLE_MS when it is another client's (fix-m1 BUG-3).
    let mut other = Server::new(Store::new(s.store.dir.clone()).unwrap());
    other.client = "Codex".into();
    age_open_check(&s, &id, 6 * MINUTE as i64, 6 * MINUTE as i64);
    let c = call(
        &mut other,
        "cancel_check",
        json!({ "id": id, "summary": "The check chat was closed" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    let g = get_check(&mut s, &id);
    assert_eq!(g["last_check"]["end"], "cancelled", "{g:#}");
    assert!(g["events"].to_string().contains("check_cancelled"), "{g:#}");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 7

#[test]
fn accept_during_an_open_check_keeps_it_open_and_resets_the_cycle() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    start(&mut s, &id);
    s.store.mark_reviewed(&id, now_ms()).unwrap();
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "open", "{g:#}");
    assert_eq!(g["cycle"]["fix_rounds_used"], 0, "{g:#}");
    let file = check_file(&s, &id);
    let findings = file["findings"].as_array().unwrap();
    assert!(!findings.is_empty());
    assert!(
        findings.iter().all(|f| f["archived"] == true),
        "the cycle's findings are archived: {file:#}"
    );
    cleanup(&s);
}

#[test]
fn revert_all_cancels_the_open_check_and_archives_the_findings() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    start(&mut s, &id);
    let since = s
        .store
        .pending_review(&id)
        .expect("a pending review")
        .since_ts_ms;
    s.store.revert_review(&id, since, USER_ACTOR, None).unwrap();
    let g = get_check(&mut s, &id);
    assert_ne!(g["state"], "open", "{g:#}");
    assert_eq!(g["last_check"]["end"], "cancelled", "{g:#}");
    assert_eq!(g["cycle"]["fix_rounds_used"], 0, "{g:#}");
    let file = check_file(&s, &id);
    assert!(file["open"].is_null(), "{file:#}");
    assert!(
        file["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["archived"] == true),
        "{file:#}"
    );
    cleanup(&s);
}

#[test]
fn a_user_save_during_an_open_check_is_saved_and_the_next_answer_says_design_changed() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let a = report(&mut s, &check_id(&st), "overhang");
    assert_eq!(a["design_changed"], false, "{a:#}");
    let mut p = s.store.load(&id).unwrap();
    p.parts[0].edges[0].pitch_deg = 30.0;
    s.store
        .save_as(Some(id.clone()), &p, USER_ACTOR, "My own change")
        .unwrap();
    assert_eq!(s.store.load(&id).unwrap(), p);
    let b = report(&mut s, &check_id(&st), "overhang");
    assert_eq!(b["design_changed"], true, "{b:#}");
    assert_eq!(get_check(&mut s, &id)["design_changed"], true);
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 8

fn finding_state(g: &Value, id: u64) -> Value {
    g["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("findings: {g:#}"))
        .iter()
        .find(|f| f["id"] == id)
        .unwrap_or_else(|| panic!("finding {id}: {g:#}"))
        .clone()
}

#[test]
fn a_finding_on_a_reading_whose_id_is_reused_after_a_revert_is_changed() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let f = call(
        &mut s,
        "report_finding",
        json!({ "check_id": check_id(&st), "summary": "Reading 7 is the cornice.",
                "severity": "error", "checklist": "eave_heights", "target": { "reading": READING_ID } }),
    );
    let fid = f["finding"]["id"].as_u64().unwrap();
    call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "Ended" }),
    );
    assert_eq!(
        finding_state(&get_check(&mut s, &id), fid)["target_state"],
        "same"
    );
    // The evidence is reverted; a new reading gets id 7 with another value.
    call(
        &mut s,
        "revert_last_change",
        json!({ "id": id, "summary": "Undo the evidence" }),
    );
    set_reading(&mut s, &id, 3.4, "+3,400");
    let g = get_check(&mut s, &id);
    let f = finding_state(&g, fid);
    assert_eq!(f["target_state"], "changed", "{f:#}");
    assert_eq!(
        f["target"]["was"]["reading"]["value"], READING_VALUE,
        "{f:#}"
    );
    cleanup(&s);
}

#[test]
fn a_finding_on_a_deleted_wall_is_gone_and_keeps_its_snapshot() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let f = call(
        &mut s,
        "report_finding",
        finding_args(&check_id(&st), "overhang", 3),
    );
    let fid = f["finding"]["id"].as_u64().unwrap();
    let was = f["finding"]["target"]["was"]["wall"].clone();
    assert!(was.is_array(), "{f:#}");
    call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "Ended" }),
    );
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "Remove the last corner",
                "operations": [{ "op": "delete_point", "index": 3 }] }),
    );
    let g = get_check(&mut s, &id);
    let f = finding_state(&g, fid);
    assert_eq!(f["target_state"], "gone", "{f:#}");
    assert_eq!(f["target"]["was"]["wall"], was, "{f:#}");
    cleanup(&s);
}

#[test]
fn a_changed_wall_makes_its_finding_changed() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let f = call(
        &mut s,
        "report_finding",
        finding_args(&check_id(&st), "overhang", 0),
    );
    let fid = f["finding"]["id"].as_u64().unwrap();
    call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "Ended" }),
    );
    s.call_tool(
        "update_edges",
        &json!({ "id": id, "summary": "Overhang as dimensioned",
                 "changes": [{ "index": 0, "overhang": 0.8 }] }),
    )
    .unwrap();
    let f = finding_state(&get_check(&mut s, &id), fid);
    assert_eq!(f["target_state"], "changed", "{f:#}");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 9

#[test]
fn start_check_on_a_check_file_of_a_newer_format_is_refused_and_leaves_it() {
    let mut s = server();
    let id = checked_job(&mut s);
    std::fs::create_dir_all(s.store.activity_dir()).unwrap();
    let newer = br#"{"format":99,"something":"from a newer Tectora"}"#;
    std::fs::write(check_path(&s, &id), newer).unwrap();
    let e = refused(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Check" }),
    );
    assert_code(&e, "check_newer_format");
    assert_eq!(std::fs::read(check_path(&s, &id)).unwrap(), newer);
    // It never blocks a write.
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    cleanup(&s);
}

#[test]
fn a_damaged_check_file_reads_as_no_check() {
    let mut s = server();
    let id = checked_job(&mut s);
    std::fs::create_dir_all(s.store.activity_dir()).unwrap();
    std::fs::write(check_path(&s, &id), b"{\"format\":1,\"open\":{\"seq\":").unwrap();
    assert_eq!(get_check(&mut s, &id)["state"], "none");
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    // A new check starts over it.
    let st = start(&mut s, &id);
    assert!(st["check_id"].is_string(), "{st:#}");
    cleanup(&s);
}

#[test]
fn get_check_of_a_job_never_checked_says_none() {
    let mut s = server();
    let id = checked_job(&mut s);
    let g = get_check(&mut s, &id);
    assert_eq!(g["id"], id.as_str());
    assert_eq!(g["state"], "none", "{g:#}");
    assert_eq!(g["next"], "none", "{g:#}");
    assert_eq!(g["findings"], json!([]), "{g:#}");
    assert!(!check_path(&s, &id).exists(), "a read writes no file");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 11

#[test]
fn the_check_tools_are_listed_with_their_annotations() {
    let tools = crate::tools::tools();
    let find = |n: &str| {
        tools
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == n)
            .cloned()
            .unwrap_or_else(|| panic!("`{n}` is not in tools/list"))
    };
    for name in CHECK_WRITES {
        let t = find(name);
        let required = t["inputSchema"]["required"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(required.iter().any(|r| r == "summary"), "{name}: {t:#}");
        assert_eq!(t["annotations"]["readOnlyHint"], false, "{name}");
        assert_eq!(t["annotations"]["destructiveHint"], false, "{name}");
        assert_eq!(t["annotations"]["openWorldHint"], false, "{name}");
    }
    let g = find("get_check");
    assert_eq!(g["annotations"]["readOnlyHint"], true);
    assert!(g["inputSchema"]["properties"].get("summary").is_none());
    for (name, key) in [
        ("report_finding", "check_id"),
        ("finish_check", "check_id"),
        ("start_check", "id"),
        ("cancel_check", "id"),
    ] {
        let t = find(name);
        let required = t["inputSchema"]["required"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(
            required.iter().any(|r| r == key),
            "{name} requires `{key}`: {t:#}"
        );
    }
}

#[test]
fn every_check_tool_is_named_in_the_guide_and_in_a_skill() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let skills: String = ["tectora-roof", "tectora-roof-check"]
        .iter()
        .map(|d| {
            std::fs::read_to_string(root.join("integrations/skills").join(d).join("SKILL.md"))
                .unwrap_or_default()
        })
        .collect();
    for name in CHECK_WRITES.iter().chain(&["get_check"]) {
        let quoted = format!("`{name}`");
        assert!(
            crate::GUIDE.contains(&quoted),
            "guide.md does not name {quoted}"
        );
        assert!(skills.contains(&quoted), "no end-user skill names {quoted}");
    }
}

#[test]
fn a_check_tool_call_publishes_the_live_status_as_the_client_in_its_check_role() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let live = s.store.live().expect("a live status");
    assert_eq!(live.actor, "Claude (check)");
    assert_eq!(live.kind.as_deref(), Some("check_started"));
    assert_eq!(live.project_id.as_deref(), Some(id.as_str()));
    report(&mut s, &check_id(&st), "overhang");
    let live = s.store.live().unwrap();
    assert_eq!(live.actor, "Claude (check)");
    assert_eq!(live.kind.as_deref(), Some("check_finding"));
    let f = call(&mut s, "finish_check", answers(&st, &["overhang"]));
    assert_eq!(f["result"], "findings", "{f:#}");
    assert_eq!(
        s.store.live().unwrap().kind.as_deref(),
        Some("check_finished")
    );
    // Check events are not entries of the change log.
    assert!(
        s.store
            .activity(&id)
            .iter()
            .all(|e| !e.actor.ends_with("(check)")),
        "a check event became a change-log entry"
    );
    // The builder's own writes keep the plain client name.
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    assert_eq!(s.store.activity(&id).last().unwrap().actor, "Claude");
    assert_eq!(s.store.live().unwrap().actor, "Claude");
    // The check and its findings carry the role.
    let g = get_check(&mut s, &id);
    assert!(g["events"].to_string().contains("Claude (check)"), "{g:#}");
    cleanup(&s);
}

#[test]
fn a_client_named_with_the_check_suffix_is_logged_without_it() {
    let mut s = server();
    s.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                      "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                                  "clientInfo": { "name": "X (check)", "version": "1" } } }));
    assert_eq!(s.client, "X");
    let id = hip_job(&mut s);
    assert_eq!(s.store.activity(&id).last().unwrap().actor, "X");
    cleanup(&s);
}

#[test]
fn the_initialize_instructions_send_a_checker_to_start_check() {
    let mut s = server();
    let r = s
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                         "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                                     "clientInfo": { "name": "Claude", "version": "1" } } }))
        .unwrap();
    let text = r["result"]["instructions"].as_str().unwrap();
    assert!(text.contains("tectora_guide"), "{text}");
    assert!(text.contains("start_check"), "{text}");
    cleanup(&s);
}

// ------------------------------------------------------------------ AC 12

#[test]
fn get_review_says_how_the_check_of_the_job_stands() {
    let mut s = server();
    let id = checked_job(&mut s);
    let r = call(&mut s, "get_review", json!({ "id": id }));
    assert_eq!(r["check"]["state"], "none", "{r:#}");
    check_with_finding(&mut s, &id);
    let r = call(&mut s, "get_review", json!({ "id": id }));
    let c = &r["check"];
    assert_eq!(c["state"], "fix", "{r:#}");
    assert_eq!(c["findings_open"], 1, "{r:#}");
    assert_eq!(c["fix_rounds_left"], 1, "{r:#}");
    assert_eq!(c["handed_over"], false, "{r:#}");
    cleanup(&s);
}

#[test]
fn an_ai_write_saved_while_findings_are_open_says_so() {
    let mut s = server();
    let id = checked_job(&mut s);
    // No check: no `check` field.
    let v = ai_write(&mut s, &id, 34.0).unwrap();
    assert!(v.get("check").is_none(), "{v:#}");
    check_with_finding(&mut s, &id);
    let v = ai_write(&mut s, &id, 35.0).unwrap();
    assert_eq!(v["saved"], true);
    assert_eq!(v["check"]["findings_open"], 1, "{v:#}");
    assert_eq!(v["check"]["fix_rounds_left"], 1, "{v:#}");
    cleanup(&s);
}

// ------------------------------------------------ fix round 1 (fix-r1.md)

/// fix-r1 F2 (TEST-004): a check that opens between the dispatch's early
/// gate and the save (another process) is refused by the store under the
/// job's lock, and the answer carries its code; the same for a hand-over.
#[test]
fn a_check_opened_between_the_gate_and_the_save_is_refused_with_its_code() {
    let mut s = server();
    let id = checked_job(&mut s);
    let base = s.store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].pitch_deg += 1.0;
    // The early gate let the call through; then another chat starts a check.
    let mut other = Server::new(Store::new(s.store.dir.clone()).unwrap());
    other.client = "Codex".into();
    start(&mut other, &id);
    let bytes = job_bytes(&s, &id);
    let e = s
        .commit(Some(&id), Some(&base), &next, "Steeper eave")
        .unwrap_err();
    assert_code(&e, "check_open");
    assert_eq!(job_bytes(&s, &id), bytes);
    // The file tools, called past the early gate.
    let path = s.store.dir.join("inbox-test").join("roofplan.pdf");
    let e = s
        .attach_file(&json!({ "id": id, "path": path, "summary": "Again" }))
        .unwrap_err();
    assert_code(&e, "check_open");
    let e = s
        .remove_file(&json!({ "id": id, "name": "roofplan.pdf", "summary": "Gone" }))
        .unwrap_err();
    assert_code(&e, "check_open");
    // A handed-over cycle.
    let mut v = check_file(&s, &id);
    v["open"] = Value::Null;
    v["cycle"]["checks_finished"] = json!(3);
    v["cycle"]["handed_over"] = json!(true);
    std::fs::write(check_path(&s, &id), serde_json::to_vec(&v).unwrap()).unwrap();
    let e = s
        .save_onto_current(&id, &base, &next, "Steeper eave")
        .unwrap_err();
    assert_code(&e, "fix_rounds_used");
    assert_eq!(job_bytes(&s, &id), bytes);
    cleanup(&s);
}

/// fix-r1 F2 (ARCH-003, TEST-005, BUG-003): `restore_project` of a removed
/// drawing names the job by its trash entry; it is refused `check_open`
/// while the job is checked, and the job's files stay as they were. A
/// deleted job (an entry of its own) is not frozen by another job's check.
#[test]
fn restoring_a_drawing_into_a_job_under_check_is_refused() {
    let mut s = server();
    let id = checked_job(&mut s);
    let r = call(
        &mut s,
        "remove_file",
        json!({ "id": id, "name": "roofplan.pdf", "summary": "Not this plan" }),
    );
    let entry = r["trash"]["entry"].as_str().unwrap().to_string();
    start(&mut s, &id);
    let e = refused(
        &mut s,
        "restore_project",
        json!({ "entry": entry, "summary": "The plan back" }),
    );
    assert_code(&e, "check_open");
    assert!(s.store.attachments(&id).is_empty(), "no file came back");
    // Past the early gate, the store refuses it too.
    let e = s
        .restore_project(&json!({ "entry": entry, "summary": "The plan back" }))
        .unwrap_err();
    assert_code(&e, "check_open");
    assert!(s.store.attachments(&id).is_empty());
    cleanup(&s);
}

/// fix-r1 F4 (BUG-005): a check that answered every measurable item
/// `cannot_check` and called an unchanged finding resolved does not pass:
/// the resolve is refused, and without it the result is `incomplete`.
#[test]
fn a_check_that_checked_nothing_does_not_pass() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding(&mut s, &id);
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    for item in ["scale", "counts", "readings"] {
        let x = super::session::item(&mut a, item);
        x["result"] = json!("cannot_check");
    }
    a["readings"] = json!([{ "id": READING_ID, "cannot_read": true, "note": "not shown" }]);
    let mut blank = a.clone();
    blank["rechecked"][0]["note"] = json!("");
    assert_code(
        &refused(&mut s, "finish_check", blank),
        "findings_unanswered",
    );
    let e = refused(&mut s, "finish_check", a.clone());
    assert_code(&e, "finding_unchanged");
    // Answered as still open: findings, a round used.
    let mut open = a.clone();
    open["rechecked"][0]["resolved"] = json!(false);
    let f = call(&mut s, "finish_check", open);
    assert_eq!(f["result"], "findings", "{f:#}");
    // After a fix of that wall, nothing open but nothing measured either.
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    let st = start(&mut s, &id);
    let mut a = answers(&st, &[]);
    super::session::item(&mut a, "scale")["result"] = json!("cannot_check");
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "incomplete", "{f:#}");
    assert_eq!(f["next"]["code"], "tell_user_incomplete", "{f:#}");
    assert_eq!(
        f["cycle"]["fix_rounds_used"], 2,
        "no round used, none reset: {f:#}"
    );
    let g = get_check(&mut s, &id);
    assert_eq!(g["last_check"]["result"]["incomplete"], true, "{g:#}");
    cleanup(&s);
}

/// fix-r1 F5 (ERR-002): handed over with no AI change pending (the user
/// had accepted the builder's roof), the user's own save in the app takes
/// the job over and AI writes work again; the refusal names only what
/// exists in this version.
#[test]
fn a_handed_over_job_with_nothing_pending_is_freed_by_the_users_save() {
    let mut s = server();
    let id = checked_job(&mut s);
    s.store.mark_reviewed(&id, now_ms()).unwrap();
    for _ in 0..3 {
        check_with_finding(&mut s, &id);
    }
    let e = ai_write(&mut s, &id, 37.0).unwrap_err();
    assert_code(&e, "fix_rounds_used");
    assert!(!e.contains("another round"), "{e}");
    assert!(e.contains("save their own edit"), "{e}");
    let r = call(&mut s, "get_review", json!({ "id": id }));
    assert!(r["pending"].is_null(), "nothing to accept: {r:#}");
    // The user edits the job in the app.
    let base = s.store.load(&id).unwrap();
    let mut mine = base.clone();
    mine.parts[0].edges[1].overhang += 0.1;
    s.store.save_checked(&id, &mine, &base).unwrap();
    assert!(ai_write(&mut s, &id, 37.0).is_ok());
    assert_eq!(get_check(&mut s, &id)["state"], "none");
    cleanup(&s);
}

/// fix-r1 F8 (BUG-006, ARCH-004): a refused finish_check or report_finding
/// with the open check's handle keeps it from idling; get_check only reads.
#[test]
fn every_call_with_the_handle_keeps_the_check_open_and_get_check_does_not() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    let c = check_id(&st);
    let last = |s: &Server| check_file(s, &id)["open"]["last_call_ms"].as_u64().unwrap();
    age_open_check(&s, &id, 29 * MINUTE as i64, 29 * MINUTE as i64);
    let aged = last(&s);
    get_check(&mut s, &id);
    assert_eq!(last(&s), aged, "get_check reads only");
    let e = refused(
        &mut s,
        "finish_check",
        json!({ "check_id": c, "summary": "Done", "checklist": [] }),
    );
    assert_code(&e, "checklist_incomplete");
    assert!(last(&s) >= aged + 29 * MINUTE, "a refused finish refreshes");
    age_open_check(&s, &id, 29 * MINUTE as i64, 29 * MINUTE as i64);
    let aged = last(&s);
    let mut a = finding_args(&c, "overhang", 0);
    a["expected"] = json!(1.0e300);
    assert_code(&refused(&mut s, "report_finding", a), "out_of_range");
    assert!(last(&s) >= aged + 29 * MINUTE, "a refused report refreshes");
    // The brief states the rule.
    let note = st["note"].as_str().unwrap();
    assert!(
        note.contains("30 minutes") && note.contains("2 hours"),
        "{note}"
    );
    assert!(st["brief"].as_str().unwrap().contains("30 minutes"));
    cleanup(&s);
}

/// fix-r1 F7 (ARCH-002): the builder refused `check_open` is told to wait
/// or ask the user, and to cancel only when the user says so.
#[test]
fn the_check_open_refusal_sends_the_builder_to_the_user() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let e = ai_write(&mut s, &id, 35.0).unwrap_err();
    assert_code(&e, "check_open");
    assert!(e.contains("ask the user"), "{e}");
    assert!(e.contains("only when the user tells you"), "{e}");
    cleanup(&s);
}

/// fix-r2 G9 (BUG-108, ARCH-004): a report_finding or finish_check that
/// the input schema refuses keeps the open check from idling too, and its
/// refusal carries a code like every other check refusal.
#[test]
fn a_check_call_refused_by_its_schema_keeps_the_check_open_with_a_code() {
    let mut s = server();
    let id = checked_job(&mut s);
    let c = check_id(&start(&mut s, &id));
    let last = |s: &Server| check_file(s, &id)["open"]["last_call_ms"].as_u64().unwrap();
    let cases = [
        (
            "report_finding",
            json!({ "check_id": c, "summary": "x", "severity": "bogus", "checklist": "outline" }),
        ),
        (
            "report_finding",
            json!({ "check_id": c, "severity": "error", "checklist": "outline" }),
        ),
        (
            "report_finding",
            json!({ "check_id": c, "summary": "x", "severity": "error", "checklist": "outline", "expected": "3" }),
        ),
        (
            "report_finding",
            json!({ "check_id": c, "summary": "x", "severity": "error", "checklist": "outline", "nope": 1 }),
        ),
        (
            "report_finding",
            json!({ "check_id": c, "summary": " ", "severity": "error", "checklist": "outline" }),
        ),
        (
            "finish_check",
            json!({ "check_id": c, "summary": "x", "checklist": [{ "item": "scale", "result": "maybe", "note": "n" }] }),
        ),
    ];
    for (tool, args) in cases
        .into_iter()
        .chain([("finish_check", json!({ "check_id": c, "summary": "x" }))])
    {
        age_open_check(&s, &id, 29 * MINUTE as i64, 29 * MINUTE as i64);
        let aged = last(&s);
        let e = refused(&mut s, tool, args.clone());
        // Without a checklist the check itself refuses it.
        let code = if args.get("checklist").is_none() && tool == "finish_check" {
            "checklist_incomplete"
        } else {
            "check_arguments"
        };
        assert_code(&e, code);
        assert!(
            last(&s) >= aged + 29 * MINUTE,
            "{tool} {args}: not refreshed"
        );
    }
    // A malformed call with a handle that is not open says so, as a call
    // the tool refuses does.
    let e = refused(
        &mut s,
        "report_finding",
        json!({ "check_id": "c9-12345678", "summary": "x", "severity": "bogus", "checklist": "outline" }),
    );
    assert_code(&e, "check_unknown");
    cleanup(&s);
}

/// fix-m1 BUG-3: another client's `cancel_check` of a working check is
/// refused `check_open` and says to wait or ask the user; the check's own
/// client may cancel it at once.
#[test]
fn cancel_check_by_another_client_waits_for_the_check_to_idle() {
    let mut s = server();
    let id = checked_job(&mut s);
    start(&mut s, &id);
    let mut other = Server::new(Store::new(s.store.dir.clone()).unwrap());
    other.client = "Codex".into();
    let e = refused(
        &mut other,
        "cancel_check",
        json!({ "id": id, "summary": "Not needed" }),
    );
    assert_code(&e, "check_open");
    assert!(e.contains("ask the user"), "{e}");
    assert_eq!(get_check(&mut s, &id)["state"], "open");
    let c = call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "Abandoned" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    cleanup(&s);
}

// ------------------------------------------- merge review 2 (fix-m2.md)

/// NEW-2: a second chat of the same client app (another MCP server
/// process with the same client name) is another client for
/// `cancel_check`: refused `check_open` until the check idles; the chat
/// that started the check cancels at once. The token that tells the two
/// apart is in the check file only: never in `get_check`, `get_review` or
/// the live status.
#[test]
fn a_second_chat_of_the_same_app_waits_before_it_cancels() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    report(&mut s, &check_id(&st), "overhang");
    let mut other = Server::new(Store::new(s.store.dir.clone()).unwrap());
    other.client = s.client.clone();
    let e = refused(
        &mut other,
        "cancel_check",
        json!({ "id": id, "summary": "Not needed" }),
    );
    assert_code(&e, "check_open");
    assert!(e.contains("ask the user"), "{e}");
    assert_eq!(get_check(&mut s, &id)["state"], "open");
    let token = check_file(&s, &id)["open"]["session"]
        .as_str()
        .expect("the open check keeps its chat's token")
        .to_string();
    assert!(token.len() >= 16, "{token}");
    for (what, text) in [
        ("get_check", get_check(&mut other, &id).to_string()),
        (
            "get_review",
            call(&mut other, "get_review", json!({ "id": id })).to_string(),
        ),
        (
            "live status",
            serde_json::to_string(&s.store.live().unwrap()).unwrap(),
        ),
        ("refusal", e.clone()),
    ] {
        assert!(!text.contains(&token), "{what} shows the token: {text}");
    }
    // After the idle window the other chat may.
    age_open_check(&s, &id, 6 * MINUTE as i64, 6 * MINUTE as i64);
    let c = call(
        &mut other,
        "cancel_check",
        json!({ "id": id, "summary": "Abandoned" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    // The chat that started a check cancels it at once.
    start(&mut s, &id);
    let c = call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "Not needed" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    cleanup(&s);
}
