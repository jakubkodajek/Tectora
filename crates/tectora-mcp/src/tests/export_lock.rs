//! The export is the user's (Jakub, 2026-12-18): the text list his dad
//! pastes into the Excel price sheet follows fixed rules, and no AI may
//! change it. An AI builds, checks, edits and deletes the roof; it reads the
//! list with `export_list`, and nothing it passes there or to any other
//! tool shapes the list's text. These tests fail when a tool that writes or
//! shapes an export comes back.

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};

use crate::Server;

fn server() -> Server {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-export-lock-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    Server::new(Store::new(dir).unwrap())
}

fn hip_job(s: &mut Server) -> String {
    let r = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "Hip", "type": "hip", "length": 12, "width": 8, "pitch_deg": 35, "summary": "start" }),
        )
        .unwrap();
    r["id"].as_str().unwrap().to_string()
}

/// Tools whose name speaks of an export, and why each may stay: the list
/// is read only, and the job bundle carries the job, not an export.
const EXPORT_TOOLS: &[(&str, &str)] = &[
    (
        "export_list",
        "reads the text list; takes nothing but the job",
    ),
    (
        "export_job",
        "the job as a .tectorajob bundle to send, not the price list or the sheet",
    ),
];

/// Argument names that would shape an export's text or file: its date,
/// title, names, precision or format.
const SHAPING_ARGUMENTS: &[&str] = &[
    "stamp",
    "line_names",
    "decimals",
    "precision",
    "list_title",
    "list_format",
    "export_format",
    "group_names",
    "material_words",
];

fn property_names(schema: &Value, out: &mut Vec<String>) {
    match schema {
        Value::Object(o) => {
            if let Some(Value::Object(props)) = o.get("properties") {
                out.extend(props.keys().cloned());
            }
            for v in o.values() {
                property_names(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| property_names(v, out)),
        _ => {}
    }
}

#[test]
fn no_tool_writes_an_export_and_the_list_is_read_only() {
    let tools = crate::tools::tools();
    let tools = tools.as_array().unwrap();
    for t in tools {
        let name = t["name"].as_str().unwrap();
        let d = t["description"].as_str().unwrap_or_default();
        if name.contains("export") || name.contains("sheet") || name.contains("price") {
            assert!(
                EXPORT_TOOLS.iter().any(|(n, _)| *n == name),
                "{name}: no MCP tool may write or shape an export (Jakub, 2026-12-18): {d}"
            );
        }
    }
    let list = tools.iter().find(|t| t["name"] == "export_list").unwrap();
    assert_eq!(list["annotations"]["readOnlyHint"], true, "{list}");
    let props: Vec<&String> = list["inputSchema"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(props, ["id"], "export_list takes the job only: {list}");
    for gone in ["export_plan", "export_sheet", "set_export", "update_export"] {
        assert!(!tools.iter().any(|t| t["name"] == gone), "{gone} is back");
    }
}

#[test]
fn no_tool_takes_an_argument_that_shapes_an_export() {
    for t in crate::tools::tools().as_array().unwrap() {
        let mut names = Vec::new();
        property_names(&t["inputSchema"], &mut names);
        for n in &names {
            assert!(
                !SHAPING_ARGUMENTS.contains(&n.as_str()),
                "{}: `{n}` would let an AI shape an export",
                t["name"]
            );
        }
    }
}

#[test]
fn a_removed_export_tool_or_argument_is_refused() {
    let mut s = server();
    let id = hip_job(&mut s);
    let e = s
        .call_tool(
            "export_plan",
            &json!({ "id": id, "format": "svg", "summary": "Sheet" }),
        )
        .unwrap_err();
    assert!(e.contains("export_plan"), "{e}");
    assert!(
        !s.store.dir.join("exports").exists(),
        "nothing was written to the exports folder"
    );
    for extra in [
        ("stamp", json!("01.01.2000 00:00")),
        ("line_names", json!({ "T": "Okapy" })),
        ("decimals", json!(2)),
        ("title", json!("x")),
    ] {
        let mut args = json!({ "id": id });
        args[extra.0] = extra.1;
        let e = s.call_tool("export_list", &args).unwrap_err();
        assert!(e.contains("unknown argument"), "{args}: {e}");
    }
}

/// The list over MCP is the core's list of the stored job, byte for byte,
/// with the time of the call in its header: the same text the app's
/// Export dialog copies (`tectora_core::export`).
#[test]
fn the_list_is_the_cores_list_of_the_stored_job() {
    let mut s = server();
    let id = hip_job(&mut s);
    let out = s.call_tool("export_list", &json!({ "id": id })).unwrap();
    let list = out["list"].as_str().unwrap();
    let head = list.lines().next().unwrap();
    let stamp: String = head
        .chars()
        .rev()
        .take(16)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let b = stamp.as_bytes();
    assert!(
        b.len() == 16
            && b[2] == b'.'
            && b[5] == b'.'
            && b[10] == b' '
            && b[13] == b':'
            && stamp.chars().filter(char::is_ascii_digit).count() == 12,
        "the header ends with the call's date: {head:?}"
    );
    let p = s.store.load(&id).unwrap();
    let opts = tectora_core::export::ListOptions::new(p.name.clone(), stamp);
    let (core, _) = tectora_core::export::checked_list_with_summary(&p, &opts).unwrap();
    assert_eq!(list, core);
}

/// Job details an AI may change (notes, customer, status) leave the list's
/// figures as they are: only the roof changes them.
#[test]
fn job_details_leave_the_list_alone() {
    let mut s = server();
    let id = hip_job(&mut s);
    let body = |s: &mut Server| -> String {
        let out = s.call_tool("export_list", &json!({ "id": id })).unwrap();
        let list = out["list"].as_str().unwrap().to_string();
        list.split_once('\n').map(|(_, b)| b.to_string()).unwrap()
    };
    let before = body(&mut s);
    s.call_tool(
        "update_job",
        &json!({ "id": id, "notes": "Use red tiles", "customer": "Novák", "status": "offer", "summary": "Details" }),
    )
    .unwrap();
    assert_eq!(body(&mut s), before);
}
