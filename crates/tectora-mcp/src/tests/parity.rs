//! UI/MCP parity guard (AGENTS.md "MCP parity"; Jakub 2026-11-28: every
//! thing the UI shows, the AI must see too). `docs/ui-mcp-parity.json`
//! lists every Tauri command and every Svelte component and TypeScript
//! module of the UI with the MCP tools that give an AI client the same
//! information and actions, or why it carries none. This test fails when
//! - a Tauri command, component or module is not listed (a new feature
//!   must say how the AI reaches it),
//! - a listed entry no longer exists (the list stays true),
//! - a named MCP tool does not exist,
//! - a `checks` path (`tool:path.to.field`) is missing from that tool's
//!   answer for a busy test job (chimney, window, opening, dormer,
//!   hand-drawn face, half-hip, clad gable, stored result, review).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};

use crate::Server;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest() -> Value {
    let path = root().join("docs/ui-mcp-parity.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("docs/ui-mcp-parity.json is JSON")
}

/// The commands the app registers (`generate_handler![…]` in the Tauri
/// shell), without a module prefix.
fn tauri_commands() -> BTreeSet<String> {
    let src = std::fs::read_to_string(root().join("app/src-tauri/src/lib.rs"))
        .expect("Tauri shell source");
    let start = src
        .find("generate_handler![")
        .expect("generate_handler! in the Tauri shell")
        + "generate_handler![".len();
    let end = start + src[start..].find(']').expect("end of generate_handler!");
    src[start..end]
        .split(',')
        .map(|s| s.trim().rsplit("::").next().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The UI's Svelte components and TypeScript modules, relative to `app/src`
/// (tests, type declarations and the browser-preview stand-in left out).
fn ui_files() -> BTreeSet<String> {
    let src = root().join("app/src");
    let mut out = BTreeSet::new();
    for (dir, prefix) in [(src.clone(), ""), (src.join("lib"), "lib/")] {
        for e in std::fs::read_dir(&dir).expect("app/src") {
            let name = e.unwrap().file_name().to_string_lossy().to_string();
            let code = name.ends_with(".svelte") || name.ends_with(".ts");
            let skip = name.ends_with(".test.ts") || name.ends_with(".d.ts") || name == "main.ts";
            if code && !skip {
                out.insert(format!("{prefix}{name}"));
            }
        }
    }
    out
}

fn tool_names() -> BTreeSet<String> {
    crate::tools::tools()
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

/// Every entry has exactly one of `mcp` (non-empty, existing tools),
/// `user_only` or `no_data` (a reason).
fn check_entry(what: &str, v: &Value, tools: &BTreeSet<String>, bad: &mut Vec<String>) {
    let reason = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .is_some_and(|s| s.trim().len() >= 5)
    };
    match (v.get("mcp"), reason("user_only"), reason("no_data")) {
        (Some(Value::Array(list)), false, false) if !list.is_empty() => {
            for t in list {
                let t = t.as_str().unwrap_or("");
                if !tools.contains(t) {
                    bad.push(format!("{what}: no MCP tool `{t}`"));
                }
            }
        }
        (None, true, false) | (None, false, true) => {}
        _ => bad.push(format!(
            "{what}: give `mcp` (the tools), or `user_only` / `no_data` with the reason"
        )),
    }
}

#[test]
fn every_tauri_command_and_ui_module_says_how_the_ai_reaches_it() {
    let m = manifest();
    let tools = tool_names();
    let mut bad = Vec::new();
    for (section, have) in [("tauri_commands", tauri_commands()), ("ui", ui_files())] {
        let listed: BTreeMap<String, Value> =
            serde_json::from_value(m[section].clone()).expect(section);
        for name in &have {
            match listed.get(name) {
                None => bad.push(format!(
                    "{section}: `{name}` is not in docs/ui-mcp-parity.json; list the MCP tools that give an AI the same, or why it carries no information"
                )),
                Some(v) => check_entry(&format!("{section}.{name}"), v, &tools, &mut bad),
            }
        }
        for name in listed.keys() {
            if !have.contains(name) {
                bad.push(format!(
                    "{section}: `{name}` is listed but no longer exists"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "UI/MCP parity:\n{}", bad.join("\n"));
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.call_tool(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// A job with something of every kind the editor shows.
fn busy_job(s: &mut Server) -> String {
    let r = call(
        s,
        "create_standard_roof",
        json!({ "name": "Parity", "type": "gable", "length": 12, "width": 8, "pitch_deg": 40,
                "eave_height": 3, "overhang": 0.5, "notes": "parity job",
                "job": { "number": "P-1", "customer": "Parity", "address": "Here" }, "summary": "start" }),
    );
    let id = r["id"].as_str().unwrap().to_string();
    // The user has seen the start, so the review lists what follows.
    let ts = s.store.activity_items(&id)[0].ts_ms;
    s.store.mark_reviewed(&id, ts).unwrap();
    call(
        s,
        "add_object",
        json!({ "id": id, "kind": "chimney", "x": 5, "y": 5, "summary": "chimney" }),
    );
    call(
        s,
        "add_object",
        json!({ "id": id, "kind": "window", "x": 8, "y": 1, "summary": "window" }),
    );
    call(
        s,
        "add_object",
        json!({ "id": id, "kind": "roof_opening", "x": 2, "y": 0.5, "summary": "opening" }),
    );
    call(
        s,
        "add_dormer",
        json!({ "id": id, "kind": "gable", "start": [3, 6.2], "angle_deg": 180, "width": 1.6, "summary": "dormer" }),
    );
    call(
        s,
        "set_manual",
        json!({ "id": id, "summary": "face", "faces": [{ "points": [[20, 0], [24, 0], [24, 3], [20, 3]], "pitch_deg": 30, "label": "porch" }] }),
    );
    // A half-hip above the ridge (an input notice) on a clad gable.
    call(
        s,
        "update_edges",
        json!({ "id": id, "summary": "gable", "changes": [{ "index": 1, "clad": true, "half_hip": { "height": 9.5, "pitch_deg": 50 } }] }),
    );
    call(s, "store_result", json!({ "id": id, "summary": "offer" }));
    // Values read from a drawing (plan roof-check): the app shows them
    // and the roof check; `get_project:evidence`, `check_roof:items`.
    call(
        s,
        "set_evidence",
        json!({ "id": id, "summary": "evidence", "sheets": [],
                "readings": [{ "kind": "pitch", "value": 40, "part": 0, "wall": 0, "unsure": true }] }),
    );
    // A finished check with one finding (plan check-session, PR B): the
    // app's findings panel, its plan marks and the unsure reading above;
    // `get_check:*`.
    finished_check(s, &id);
    id
}

/// A check of job `id` that ends with one finding on wall 0 (the counts
/// and every reading answered as the job has them).
fn finished_check(s: &mut Server, id: &str) {
    let st = call(s, "start_check", json!({ "id": id, "summary": "check" }));
    call(
        s,
        "report_finding",
        json!({ "check_id": st["check_id"], "summary": "The overhang of wall 1 differs from the drawing.",
                "severity": "error", "checklist": "overhang", "target": { "part": 0, "wall": 0 } }),
    );
    let items = [
        "scale",
        "outline",
        "eave_heights",
        "overhang",
        "roof_form",
        "counts",
        "readings",
        "roof_check",
    ];
    let checklist: Vec<Value> = items
        .iter()
        .map(|&item| {
            let mut a = json!({ "item": item, "note": "looked at",
                                "result": if item == "overhang" { "finding" } else { "ok" } });
            if item == "counts" {
                a["counted"] = json!({ "dormers": st["job"]["dormers"], "windows": st["job"]["windows"],
                                       "chimneys": st["job"]["chimneys"] });
            }
            a
        })
        .collect();
    let readings: Vec<Value> = st["readings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| json!({ "id": r["id"], "value": 40 }))
        .collect();
    let f = call(
        s,
        "finish_check",
        json!({ "check_id": st["check_id"], "summary": "checked", "checklist": checklist,
                "readings": readings, "rechecked": [] }),
    );
    assert_eq!(f["result"], "findings", "{f:#}");
}

/// The value at `path` (dot-separated keys and list indices), if present.
fn at<'a>(mut v: &'a Value, path: &str) -> Option<&'a Value> {
    for k in path.split('.').filter(|k| !k.is_empty()) {
        v = match k.parse::<usize>() {
            Ok(i) => v.get(i)?,
            Err(_) => v.get(k)?,
        };
    }
    Some(v)
}

#[test]
fn every_parity_check_path_is_in_the_tools_answer() {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-parity-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    let id = busy_job(&mut s);
    let args = |tool: &str| match tool {
        "list_projects" | "get_settings" | "list_examples" | "list_deleted" => json!({}),
        "roof_helper" => json!({ "id": id, "edge": 0, "tool": "context" }),
        "roof_at" => json!({ "id": id, "points": [[5, 2]] }),
        _ => json!({ "id": id }),
    };
    let m = manifest();
    let mut answers: BTreeMap<String, Value> = BTreeMap::new();
    let mut bad = Vec::new();
    let mut checked = 0;
    for section in ["tauri_commands", "ui"] {
        for (name, v) in m[section].as_object().unwrap() {
            for c in v
                .get("checks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let c = c.as_str().unwrap();
                let (tool, path) = c
                    .split_once(':')
                    .unwrap_or_else(|| panic!("{name}: check `{c}` is not tool:path"));
                let answer = answers.entry(tool.to_string()).or_insert_with(|| {
                    s.call_tool(tool, &args(tool))
                        .unwrap_or_else(|e| panic!("{tool}: {e}"))
                });
                checked += 1;
                if at(answer, path).is_none() {
                    bad.push(format!("{name}: `{path}` is not in the answer of {tool}"));
                }
            }
        }
    }
    assert!(
        checked >= 60,
        "only {checked} checks: the list lost its checks"
    );
    assert!(
        bad.is_empty(),
        "UI facts missing from MCP:\n{}",
        bad.join("\n")
    );
}

#[test]
fn the_busy_job_has_the_facts_the_object_editor_shows() {
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-parity-facts-{}-{}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    let id = busy_job(&mut s);
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let ch = &p["placements"]["chimneys"][0];
    // add_object: the top 1 m above the roof at the chimney's middle.
    let up = ch["above_roof"]["upper"].as_f64().unwrap();
    let down = ch["above_roof"]["lower"].as_f64().unwrap();
    assert!(up > 0.5 && up < 1.0 && down > 1.0 && down < 1.5, "{ch}");
    assert!(ch.get("top_below_roof").is_none(), "{ch}");
    let slope = ch["slope_area"].as_f64().unwrap();
    assert!(
        (slope - 0.36 / 40f64.to_radians().cos()).abs() < 1e-3,
        "{ch}"
    );
    let notices = &p["input_notices"];
    assert_eq!(notices[0]["kind"], "half_hip_above_ridge", "{notices}");
    assert_eq!(p["parts"][0]["edges"][1]["clad"], true);
    let c = call(&mut s, "calc", json!({ "id": id }));
    assert_eq!(c["objects"]["chimneys"]["on_roof"], 1, "{}", c["objects"]);
    // 4 × 3 m in plan at 30°.
    let face = c["manual_faces"][0]["area_m2"].as_f64().unwrap();
    assert!(
        (face - 12.0 / 30f64.to_radians().cos()).abs() < 0.01,
        "{face}"
    );
    let r = call(&mut s, "get_review", json!({ "id": id }));
    let changes = r["pending"]["changes"]
        .as_array()
        .expect("changes since the approved start");
    assert!(
        changes.iter().any(|c| c["field"] == "chimney"),
        "{changes:?}"
    );
}

/// Plan roof-check, AC 10: the app's roof check and its UI files name
/// `check_roof` in the parity list, and the evidence the editor keeps is
/// read over `get_project`.
#[test]
fn the_roof_check_is_listed_with_its_mcp_tool() {
    let m = manifest();
    let has = |section: &str, name: &str, tool: &str| {
        m[section][name]["mcp"]
            .as_array()
            .is_some_and(|l| l.iter().any(|t| t == tool))
    };
    assert!(
        has("tauri_commands", "roof_check", "check_roof"),
        "tauri_commands.roof_check"
    );
    assert!(
        has("ui", "lib/RoofCheck.svelte", "check_roof"),
        "ui.lib/RoofCheck.svelte"
    );
    assert!(
        has("ui", "lib/roofcheck.ts", "check_roof"),
        "ui.lib/roofcheck.ts"
    );
    let checks: Vec<String> = ["lib/RoofCheck.svelte", "lib/roofcheck.ts"]
        .iter()
        .flat_map(|n| {
            m["ui"][*n]["checks"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|c| c.as_str().map(String::from))
        .collect();
    for c in ["check_roof:items", "check_roof:counts", "check_roof:status"] {
        assert!(checks.iter().any(|x| x == c), "{c} in {checks:?}");
    }
    let all = m.to_string();
    assert!(
        all.contains("get_project:evidence"),
        "get_project:evidence is checked"
    );
}

/// The paths of `get_check` the findings panel and the plan marks read
/// (plan check-session, design 7 "Parity JSON (PR B)").
const CHECK_PANEL_PATHS: [&str; 10] = [
    "get_check:state",
    "get_check:cycle.fix_rounds_left",
    "get_check:findings.0.summary",
    "get_check:findings.0.target_state",
    "get_check:findings.0.mark",
    "get_check:findings.0.decision",
    "get_check:unsure.0.reading",
    "get_check:unsure.0.confirmed",
    "get_check:events",
    "get_check:last_check.roof_check.counts",
];

/// Plan check-session, AC 14: the five commands of the findings panel and
/// its UI files are in the parity list: reads through `get_check`, End
/// check as `cancel_check`, and the user's own answers `user_only`.
#[test]
fn the_check_panel_is_listed_with_its_mcp_tools() {
    let m = manifest();
    let has = |section: &str, name: &str, tool: &str| {
        m[section][name]["mcp"]
            .as_array()
            .is_some_and(|l| l.iter().any(|t| t == tool))
    };
    assert!(
        has("tauri_commands", "check_status", "get_check"),
        "check_status"
    );
    assert!(
        has("tauri_commands", "end_check", "cancel_check"),
        "end_check"
    );
    for c in ["decide_finding", "confirm_unsure", "allow_fix_round"] {
        let v = &m["tauri_commands"][c];
        assert!(
            v.get("mcp").is_none() && v["user_only"].as_str().is_some_and(|r| r.trim().len() >= 5),
            "{c} must be user_only with its reason: {v}"
        );
    }
    for ui in ["lib/CheckPanel.svelte", "lib/checkpanel.ts"] {
        for tool in ["get_check", "cancel_check"] {
            assert!(has("ui", ui, tool), "ui.{ui} names {tool}");
        }
    }
    for ui in ["lib/PlanView.svelte", "lib/AiPanel.svelte"] {
        assert!(has("ui", ui, "get_check"), "ui.{ui} names get_check");
    }
    let checks: Vec<String> = ["lib/CheckPanel.svelte", "lib/checkpanel.ts"]
        .iter()
        .flat_map(|n| {
            m["ui"][*n]["checks"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|c| c.as_str().map(String::from))
        .collect();
    for c in CHECK_PANEL_PATHS {
        assert!(checks.iter().any(|x| x == c), "{c} in {checks:?}");
    }
}

/// Plan check-session, AC 14: everything the panel reads is in
/// `get_check`'s answer for the busy job (a finished check with one
/// finding and one unsure reading), and the marks are there to draw.
#[test]
fn get_check_of_the_busy_job_has_what_the_check_panel_reads() {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-parity-check-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    let id = busy_job(&mut s);
    let g = call(&mut s, "get_check", json!({ "id": id }));
    let missing: Vec<&str> = CHECK_PANEL_PATHS
        .iter()
        .map(|c| c.split_once(':').unwrap().1)
        .filter(|p| at(&g, p).is_none())
        .collect();
    assert!(missing.is_empty(), "missing {missing:?} in {g:#}");
    assert_eq!(g["state"], "fix", "{g:#}");
    assert!(g["findings"][0]["mark"].is_object(), "{g:#}");
    assert!(g["unsure"][0]["mark"].is_object(), "{g:#}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// auto-check (plan decision 5, AC 16): the panel's "not independent" line
/// reads `get_check`'s `independent` and the history's mode labels its
/// `mode`, so the parity list names them; Connect AI's two commands stay
/// the user's and their notes name the checker agent file they now write.
#[test]
fn the_parity_list_names_the_checks_independence_and_the_checker_agent() {
    let m = manifest();
    let panel = m["ui"]["lib/CheckPanel.svelte"].to_string();
    assert!(
        panel.contains("independent"),
        "lib/CheckPanel.svelte: {panel}"
    );
    assert!(panel.contains("mode"), "lib/CheckPanel.svelte: {panel}");
    for cmd in ["ai_assistants", "connect_ai_assistant"] {
        let e = &m["tauri_commands"][cmd];
        let note = e["user_only"].as_str().unwrap_or_default();
        assert!(!note.is_empty(), "{cmd} stays user_only: {e}");
        assert!(
            note.contains("checker"),
            "{cmd} names the checker agent: {e}"
        );
    }
}
