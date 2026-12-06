//! What the app's findings panel shows, read over MCP (plan
//! `target/work/check-session/plan.md` design 7, acceptance criteria 14 and
//! 16; decisions "PR B"): `get_check` gives the user's `decision` on each
//! finding, each finding's and unsure reading's plan `mark`,
//! `unsure[].confirmed` and the events, so an AI sees what the user sees.
//! An AI can never answer for the user: no tool decides a finding,
//! confirms an unsure value or allows a fix round (the parity list marks
//! those commands `user_only`, `parity.rs`).
//!
//! The user's acts are written into the check file by hand here (the
//! plan's field names), so this file compiles against PR A and fails on
//! what `get_check` is missing.

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};

use crate::Server;
use crate::tests::check::hip_job;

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

fn server() -> Server {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-check-panel-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    s.client = "Claude".into();
    s
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.call_tool(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn cleanup(s: &Server) {
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Every item `ok` with a note (`findings` answered `finding`), the counts
/// `counted`, every reading of the brief re-read at `value`, every earlier
/// finding answered still open.
fn answers(start: &Value, findings: &[&str], counted: Value, value: f64) -> Value {
    let checklist: Vec<Value> = CHECKLIST
        .iter()
        .map(|&item| {
            let result = if findings.contains(&item) {
                "finding"
            } else {
                "ok"
            };
            let mut a =
                json!({ "item": item, "result": result, "note": format!("{item}: looked at") });
            if item == "counts" {
                a["counted"] = counted.clone();
            }
            a
        })
        .collect();
    let readings: Vec<Value> = start["readings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| json!({ "id": r["id"], "value": value }))
        .collect();
    let rechecked: Vec<Value> = start["earlier_findings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|f| json!({ "finding": f["id"], "resolved": false, "note": "still as before" }))
        .collect();
    json!({ "check_id": start["check_id"], "summary": "Checked every item",
            "checklist": checklist, "readings": readings, "rechecked": rechecked })
}

const NONE_COUNTED: fn() -> Value = || json!({ "dormers": 0, "windows": 0, "chimneys": 0 });

/// The hip job with one unsure reading (overhang of wall 1) and a
/// finished check with one finding on wall 2.
fn checked_hip(s: &mut Server) -> String {
    let id = hip_job(s);
    call(
        s,
        "set_evidence",
        json!({ "id": id, "summary": "Values read", "sheets": [],
                "readings": [{ "kind": "overhang", "value": 0.5, "text": "0,50", "part": 0, "wall": 1,
                               "unsure": true, "note": "behind the gutter" }] }),
    );
    let st = call(
        s,
        "start_check",
        json!({ "id": id, "summary": "Checking the roof" }),
    );
    call(
        s,
        "report_finding",
        json!({ "check_id": st["check_id"], "summary": "The overhang of wall 3 is 0,80 m on the drawing.",
                "severity": "error", "checklist": "overhang", "target": { "part": 0, "wall": 2 },
                "expected": 0.8, "actual": 0.5, "unit": "m" }),
    );
    let f = call(
        s,
        "finish_check",
        answers(&st, &["overhang"], NONE_COUNTED(), 0.5),
    );
    assert_eq!(f["result"], "findings", "{f:#}");
    id
}

fn check_path(s: &Server, id: &str) -> std::path::PathBuf {
    s.store.activity_dir().join(format!("{id}.check.json"))
}

fn edit_check_file(s: &Server, id: &str, edit: impl FnOnce(&mut Value)) {
    let p = check_path(s, id);
    let mut v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    edit(&mut v);
    std::fs::write(&p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
}

/// The midpoint of wall `w` of building 0, from `get_project`.
fn midpoint(s: &mut Server, id: &str, w: usize) -> [f64; 2] {
    let p = call(s, "get_project", json!({ "id": id }));
    let edges = p["parts"][0]["edges"].as_array().unwrap();
    // `get_project`'s edge table gives each wall's start as `from: [x, y]`.
    let pt = |e: &Value| {
        [
            e["from"][0].as_f64().unwrap(),
            e["from"][1].as_f64().unwrap(),
        ]
    };
    let a = pt(&edges[w]);
    let b = pt(&edges[(w + 1) % edges.len()]);
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn assert_mark_at(mark: &Value, want: [f64; 2]) {
    let at = mark["at"]
        .as_array()
        .unwrap_or_else(|| panic!("no mark.at: {mark}"));
    let (x, y) = (at[0].as_f64().unwrap(), at[1].as_f64().unwrap());
    assert!(
        (x - want[0]).abs() < 1e-9 && (y - want[1]).abs() < 1e-9,
        "{mark} is not at {want:?}"
    );
}

/// The user's decision (written by the app) and the core's plan mark
/// reach an AI through `get_check`; a dismissed finding is not open.
#[test]
fn get_check_shows_the_users_decision_and_the_findings_mark() {
    let mut s = server();
    let id = checked_hip(&mut s);
    let want = midpoint(&mut s, &id, 2);
    edit_check_file(&s, &id, |v| {
        v["findings"][0]["decision"] = json!({ "decision": "dismissed", "ts_ms": now_ms() });
    });
    let g = call(&mut s, "get_check", json!({ "id": id }));
    let f = &g["findings"][0];
    assert_eq!(f["decision"]["decision"], "dismissed", "{f:#}");
    assert_eq!(f["open"], false, "{f:#}");
    assert_eq!(g["findings_open"], 0, "{g:#}");
    assert_eq!(f["mark"]["part"], 0, "{f:#}");
    assert_eq!(f["mark"]["wall"], 2, "{f:#}");
    assert_mark_at(&f["mark"], want);
    cleanup(&s);
}

/// A value the user confirmed in the app shows as confirmed over MCP,
/// with its plan mark.
#[test]
fn get_check_shows_a_confirmed_unsure_reading_and_its_mark() {
    let mut s = server();
    let id = checked_hip(&mut s);
    let want = midpoint(&mut s, &id, 1);
    let g = call(&mut s, "get_check", json!({ "id": id }));
    let reading = g["unsure"][0]["reading"].clone();
    assert_eq!(g["unsure"][0]["confirmed"], false, "{g:#}");
    edit_check_file(&s, &id, |v| {
        v["unsure_confirmed"] = json!([{ "reading": reading, "ts_ms": now_ms(),
            "was": { "kind": "overhang", "value": 0.5, "text": "0,50", "part": 0, "wall": 1 } }]);
    });
    let g = call(&mut s, "get_check", json!({ "id": id }));
    let u = &g["unsure"][0];
    assert_eq!(u["confirmed"], true, "{u:#}");
    assert_mark_at(&u["mark"], want);
    cleanup(&s);
}

/// The panel's history rows come from `events`; the user's own acts are
/// among them, named `user`.
#[test]
fn get_check_lists_the_users_events_with_the_checkers() {
    let mut s = server();
    let id = checked_hip(&mut s);
    edit_check_file(&s, &id, |v| {
        v["events"].as_array_mut().unwrap().push(
            json!({ "ts_ms": now_ms(), "actor": "user", "kind": "round_allowed", "summary": "" }),
        );
    });
    let g = call(&mut s, "get_check", json!({ "id": id }));
    let kinds: Vec<&str> = g["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["check_started", "check_finished", "round_allowed"],
        "{g:#}"
    );
    assert_eq!(g["events"][1]["actor"], "Claude (check)");
    assert_eq!(g["events"][2]["actor"], "user");
    // The panel's finding row draws its mark; the same mark is here.
    assert!(g["findings"][0]["mark"].is_object(), "{g:#}");
    cleanup(&s);
}

/// Q4 / plan design 7: only the user answers a finding, confirms an unsure
/// value or lifts the limit of fix rounds. No MCP tool does any of it, and
/// no tool takes an argument that could (`decision`, `confirmed`).
#[test]
fn no_tool_answers_a_finding_confirms_a_value_or_allows_a_round() {
    let tools = crate::tools::tools();
    let tools = tools.as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for user_only in [
        "decide_finding",
        "confirm_unsure",
        "allow_fix_round",
        "end_check",
    ] {
        assert!(!names.contains(&user_only), "{user_only} is an MCP tool");
        // Nor reachable through the dispatch (merge review TEST-005).
        let mut s = server();
        let e = s
            .call_tool(user_only, &json!({ "id": "x", "finding": 1, "reading": 1, "decision": "confirmed", "confirmed": true, "summary": "s" }))
            .expect_err("no tool");
        assert!(e.contains("unknown tool"), "{user_only}: {e}");
        cleanup(&s);
    }
    for t in tools {
        let props = t["inputSchema"]["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for p in ["decision", "confirmed", "extra_rounds", "allow_round"] {
            assert!(
                !props.contains_key(p),
                "{} takes `{p}`: an AI could answer for the user",
                t["name"]
            );
        }
    }
}

/// Decisions "PR B": the app shows a derived finding from its code and
/// numbers, localized, never its English summary. A count mismatch must say
/// which count it is: `about` names it (`dormers`, `windows`, `chimneys`).
#[test]
fn a_count_mismatch_says_which_count_it_is() {
    let mut s = server();
    let id = hip_job(&mut s);
    let st = call(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Checking" }),
    );
    let f = call(
        &mut s,
        "finish_check",
        answers(
            &st,
            &[],
            json!({ "dormers": 1, "windows": 0, "chimneys": 2 }),
            0.0,
        ),
    );
    assert_eq!(f["result"], "findings", "{f:#}");
    let g = call(&mut s, "get_check", json!({ "id": id }));
    let mut about: Vec<(String, f64, f64)> = g["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "count_mismatch")
        .map(|f| {
            (
                f["about"].as_str().unwrap_or("").to_string(),
                f["expected"].as_f64().unwrap(),
                f["actual"].as_f64().unwrap(),
            )
        })
        .collect();
    about.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        about,
        vec![
            ("chimneys".to_string(), 2.0, 0.0),
            ("dormers".to_string(), 1.0, 0.0)
        ],
        "{g:#}"
    );
    cleanup(&s);
}
