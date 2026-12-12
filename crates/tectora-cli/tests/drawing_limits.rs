//! A hostile or broken PDF must not crash or block the MCP server
//! (ARCH-027, ARCH-028): drawing tools run in a worker process with a memory
//! and a time limit, and the session answers the next call.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::write::ZlibEncoder;
use serde_json::{Value, json};

// The drawings live in the jobs folder: an AI client reads other paths only
// after the user allowed them in the app.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tectora-limits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    dir
}

/// A PDF from numbered objects (object 1 is the catalog).
fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut p = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(p.len());
        p.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        p.extend_from_slice(o);
        p.extend_from_slice(b"\nendobj\n");
    }
    let xref = p.len();
    p.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        p.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    p.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    p
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut s = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    s.extend_from_slice(data);
    s.extend_from_slice(b"\nendstream");
    s
}

fn page_objects(contents: Vec<u8>, resources: &str) -> Vec<Vec<u8>> {
    vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << {resources} >> /Contents 4 0 R >>")
            .into_bytes(),
        contents,
    ]
}

/// Forms that each draw the next one twice: 2^depth line draws.
fn nested_forms(depth: usize) -> Vec<u8> {
    let mut o = page_objects(stream("", b"/F Do /F Do"), "/XObject << /F 5 0 R >>");
    for i in 0..depth {
        let n = 5 + i;
        o.push(if i + 1 < depth {
            stream(
                &format!("/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Resources << /XObject << /F {} 0 R >> >>", n + 1),
                b"/F Do /F Do",
            )
        } else {
            stream("/Type /XObject /Subtype /Form /BBox [0 0 200 200]", b"1 1 m 50 50 l S")
        });
    }
    pdf(&o)
}

/// A content stream of `mib` MiB of spaces, deflated (about 1000:1).
fn inflate_bomb(mib: usize) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    let chunk = vec![b' '; 1 << 20];
    for _ in 0..mib {
        z.write_all(&chunk).unwrap();
    }
    let data = z.finish().unwrap();
    pdf(&page_objects(stream("/Filter /FlateDecode", &data), ""))
}

fn plain_drawing() -> Vec<u8> {
    pdf(&page_objects(
        stream("", b"10 10 m 500 10 l 500 800 l S"),
        "",
    ))
}

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    next: u64,
}

impl Mcp {
    fn start(dir: &Path, envs: &[(&str, &str)]) -> Mcp {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tectora"));
        cmd.args(["mcp", "--dir"])
            .arg(dir.join("lib"))
            .env("TECTORA_CONFIG_DIR", dir.join("config"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut m = Mcp {
            child,
            stdin,
            out,
            next: 1,
        };
        m.request(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "test" } }),
        );
        m
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        writeln!(
            self.stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
        )
        .unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line)
            .unwrap_or_else(|_| panic!("no answer to {method}: {line:?}"));
        assert_eq!(v["id"], id);
        v["result"].clone()
    }

    fn tool(&mut self, name: &str, args: Value) -> (bool, String) {
        let r = self.request("tools/call", json!({ "name": name, "arguments": args }));
        (
            r["isError"] == true,
            r["content"][0]["text"].as_str().unwrap_or("").to_string(),
        )
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_normal_drawing_is_read_through_the_worker() {
    let dir = scratch("plain");
    let path = dir.join("lib").join("plan.pdf");
    std::fs::write(&path, plain_drawing()).unwrap();
    let mut mcp = Mcp::start(&dir, &[]);
    let (err, text) = mcp.tool("drawing_info", json!({ "path": path }));
    assert!(!err, "{text}");
    assert!(text.contains("\"pages\""), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nested_forms_are_stopped_by_the_time_limit_and_the_session_goes_on() {
    let dir = scratch("nested");
    let path = dir.join("lib").join("nested.pdf");
    std::fs::write(&path, nested_forms(40)).unwrap();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_DRAWING_TIMEOUT_S", "3")]);
    let start = Instant::now();
    let (err, text) = mcp.tool("drawing_info", json!({ "path": path }));
    assert!(err, "{text}");
    assert!(text.contains("longer than 3 s"), "{text}");
    assert!(start.elapsed() < Duration::from_secs(20));
    let (err, text) = mcp.tool("list_projects", json!({}));
    assert!(!err, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_inflate_bomb_is_stopped_by_the_memory_limit_and_the_session_goes_on() {
    let dir = scratch("bomb");
    let path = dir.join("lib").join("bomb.pdf");
    std::fs::write(&path, inflate_bomb(256)).unwrap();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_DRAWING_MEMORY_MB", "64")]);
    let (err, text) = mcp.tool("drawing_info", json!({ "path": path }));
    assert!(err, "{text}");
    assert!(text.contains("more memory than allowed"), "{text}");
    let (err, text) = mcp.tool("list_projects", json!({}));
    assert!(!err, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A job of `n` separate 10 x 8 m buildings in rows of 20.
fn many_parts(n: usize) -> String {
    let parts: Vec<Value> = (0..n)
        .map(|i| {
            let (x, y) = ((i % 20) as f64 * 15.0, (i / 20) as f64 * 12.0);
            let edge = |dx: f64, dy: f64| {
                json!({ "start": { "x": x + dx, "y": y + dy }, "pitch_deg": 35.0, "eave_height": 3.0, "overhang": 0.5 })
            };
            json!({ "name": format!("P{i}"), "edges": [edge(0.0, 0.0), edge(10.0, 0.0), edge(10.0, 8.0), edge(0.0, 8.0)] })
        })
        .collect();
    json!({ "schema_version": 2, "name": format!("parts-{n}"), "parts": parts }).to_string()
}

#[test]
fn attaching_the_servers_own_input_is_refused_and_the_session_goes_on() {
    // ARCH-001: `/dev/stdin` was read until the client closed the pipe; every
    // later request became the attachment.
    let dir = scratch("stdin");
    std::fs::write(dir.join("lib").join("job.tectora"), many_parts(1)).unwrap();
    let mut mcp = Mcp::start(&dir, &[]);
    for path in ["/dev/stdin", "/dev/zero"] {
        let (err, text) = mcp.tool(
            "attach_file",
            json!({ "id": "job", "path": path, "summary": "Drawing" }),
        );
        assert!(err, "{path}: {text}");
    }
    let (err, text) = mcp.tool("list_files", json!({ "id": "job" }));
    assert!(!err && text.contains("[]"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_job_too_large_to_calculate_is_refused_or_stopped_and_the_session_goes_on() {
    // ARCH-002: 1000 parts took 77 s per calculation (release) and blocked
    // the single-threaded server; larger files, hours.
    let dir = scratch("many");
    let lib = dir.join("lib");
    std::fs::write(lib.join("huge.tectora"), many_parts(1000)).unwrap();
    std::fs::write(lib.join("big.tectora"), many_parts(200)).unwrap();
    // The part-count refusal must not depend on a busy machine: with a
    // 1 s deadline it once lost the race to "took longer than 1 s" (audit
    // r22 TEST-2109), so this call gets a deadline it never reaches. The
    // 1 s deadline is for the job at the limit below.
    let mut mcp = Mcp::start(&dir, &[("TECTORA_CALC_TIMEOUT_S", "600")]);
    // TEST-007: the clock bounds below only catch a hang (the calculation
    // used to take 77 s per call and much longer for larger files); what
    // the test proves is the answer, so a busy machine does not fail it.
    let hang = Duration::from_secs(60);
    let start = Instant::now();
    let (err, text) = mcp.tool("calc", json!({ "id": "huge" }));
    assert!(err && text.contains("too many parts"), "{text}");
    assert!(start.elapsed() < hang, "{:?}", start.elapsed());
    let (err, text) = mcp.tool("list_projects", json!({}));
    assert!(!err && text.contains("huge"), "{text}");
    drop(mcp);
    let mut mcp = Mcp::start(&dir, &[("TECTORA_CALC_TIMEOUT_S", "1")]);
    // At the limit it is allowed: either it is calculated or the deadline
    // stops it with its own message, and the session goes on.
    let start = Instant::now();
    let (err, text) = mcp.tool("calc", json!({ "id": "big" }));
    if err {
        assert!(text.contains("longer than 1 s"), "{text}");
    } else {
        assert!(text.contains("roof_area"), "{text}");
    }
    assert!(start.elapsed() < hang, "{:?}", start.elapsed());
    let (err, text) = mcp.tool("list_projects", json!({}));
    assert!(!err && text.contains("huge"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `n` copies of one 10-wall building, each turned 0.01 rad (HUNTIO-004).
fn stacked(n: usize) -> String {
    let parts: Vec<Value> = (0..n)
        .map(|k| {
            let edges: Vec<Value> = (0..10)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / 10.0 + k as f64 * 0.01;
                    json!({ "start": { "x": 5.0 * a.cos(), "y": 5.0 * a.sin() }, "pitch_deg": 35.0, "eave_height": 3.0, "overhang": 0.5 })
                })
                .collect();
            json!({ "name": format!("P{k}"), "edges": edges })
        })
        .collect();
    json!({ "schema_version": 3, "name": format!("stacked-{n}"), "parts": parts }).to_string()
}

#[test]
fn a_job_too_complex_to_calculate_is_refused_by_every_calculating_tool_and_the_session_goes_on() {
    // HUNTIO-004 / HUNTC-001: 50 stacked copies kept the server busy for
    // minutes in `calc` and the exports. The work bound is lowered for the
    // debug build; it is counted, so the answer does not depend on the
    // machine's speed.
    let dir = scratch("complex");
    std::fs::write(dir.join("lib").join("stack.tectora"), stacked(50)).unwrap();
    std::fs::write(dir.join("lib").join("small.tectora"), stacked(2)).unwrap();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_WORK_LIMIT", "5000000")]);
    for (tool, args) in [
        ("calc", json!({ "id": "stack" })),
        ("calc_breakdown", json!({ "id": "stack" })),
        ("export_list", json!({ "id": "stack" })),
        (
            "export_plan",
            json!({ "id": "stack", "format": "svg", "summary": "Sheet" }),
        ),
    ] {
        let (err, text) = mcp.tool(tool, args);
        assert!(
            err && text.contains("too complex to calculate"),
            "{tool}: {text}"
        );
    }
    let (err, text) = mcp.tool("calc", json!({ "id": "small" }));
    assert!(!err && text.contains("roof_area"), "{text}");
    let (err, text) = mcp.tool("export_list", json!({ "id": "small" }));
    assert!(!err && text.contains("\"list\""), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn placing_an_object_on_a_job_too_complex_to_calculate_does_not_calculate_for_minutes() {
    // Audit 2026-11-28 ERR-003: the on-roof and window checks of a write
    // calculated the roof outside the work bound for a job of fewer than 30
    // parts: `add_object` window took 56 s, chimney 12 s on 10 stacked
    // copies. Now they run inside the bound and a too complex job skips the
    // rule, as the commit does.
    let dir = scratch("complex-place");
    std::fs::write(dir.join("lib").join("stack.tectora"), stacked(18)).unwrap();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_WORK_LIMIT", "3000000")]);
    // The job is under 30 parts and still over the bound.
    let (err, text) = mcp.tool("calc", json!({ "id": "stack" }));
    assert!(err && text.contains("too complex to calculate"), "{text}");
    let hang = Duration::from_secs(25);
    for args in [
        json!({ "id": "stack", "kind": "window", "x": 1.0, "y": 1.0, "summary": "Window" }),
        json!({ "id": "stack", "kind": "chimney", "x": 1.0, "y": 1.0, "height": 9.0, "summary": "Chimney" }),
        json!({ "id": "stack", "kind": "roof_opening", "x": 1.0, "y": 1.0, "summary": "Opening" }),
    ] {
        let start = Instant::now();
        let (_, text) = mcp.tool("add_object", args.clone());
        assert!(
            start.elapsed() < hang,
            "{args}: {:?} {text}",
            start.elapsed()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn get_project_returns_the_walls_of_a_job_too_complex_to_calculate() {
    // Round 2 ARCH-103 / HUNT-102: `get_project` was refused like `calc`,
    // so an AI asked to remove the stacked copies could not see them.
    let dir = scratch("complex-read");
    std::fs::write(dir.join("lib").join("stack.tectora"), stacked(50)).unwrap();
    std::fs::write(dir.join("lib").join("small.tectora"), stacked(2)).unwrap();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_WORK_LIMIT", "5000000")]);
    let (err, text) = mcp.tool("get_project", json!({ "id": "stack" }));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["parts"].as_array().map(Vec::len), Some(50), "{v}");
    assert_eq!(v["parts"][7]["edges"].as_array().map(Vec::len), Some(10));
    assert_eq!(v["too_complex"], true, "{v}");
    assert!(
        v["note"]
            .as_str()
            .unwrap_or("")
            .contains("too complex to calculate"),
        "{v}"
    );
    assert!(
        v["quantities"].is_null() && v["stored_result"].is_null(),
        "{v}"
    );
    // `calc` still refuses it; a job inside the bound reads as before.
    let (err, text) = mcp.tool("calc", json!({ "id": "stack" }));
    assert!(err && text.contains("too complex to calculate"), "{text}");
    let (err, text) = mcp.tool("get_project", json!({ "id": "small" }));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("too_complex").is_none(), "{v}");
    assert!(
        v["quantities"]["roof_area_m2"].as_f64().unwrap() > 0.0,
        "{v}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_cli_refuses_a_job_too_complex_to_calculate_instead_of_running_for_minutes() {
    // HUNTIO-004: `tectora calc` on 25 stacked copies took 56 s, on 200 it
    // never returned.
    let dir = scratch("cli-complex");
    let path = dir.join("stack.tectora");
    std::fs::write(&path, stacked(50)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_tectora"))
        .args(["calc", "--summary"])
        .arg(&path)
        .env("TECTORA_WORK_LIMIT", "5000000")
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{v}");
    assert_eq!(v["ok"], false, "{v}");
    let e = v["error"].as_str().unwrap();
    assert!(
        e.starts_with("too_complex: ") && e.contains("too complex to calculate"),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// ARCH-001: a worker opens the library it is told, never the default one;
/// an unusable default folder must not stop it from answering.
#[test]
fn a_worker_does_not_open_the_default_library() {
    let dir = scratch("worker-default");
    // A default library that cannot be created: its parent is a file.
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tectora"))
        .arg("mcp")
        .env("TECTORA_CONFIG_DIR", dir.join("config"))
        .env("TECTORA_PROJECTS_DIR", blocker.join("lib"))
        .env("TECTORA_DRAWING_WORKER", dir.join("lib"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({ "name": "calc", "args": { "id": "missing" } })
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    let answer: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("no answer ({e}): {:?}", out.stdout));
    assert!(answer.get("err").is_some(), "{answer}");
    assert!(out.status.success(), "{:?}", out.status);
}

// =================================================== fix round 1 (roof-check)
//
// `check_roof` through the real drawing worker (TEST-001) and its time
// budget (BUG-1). Contract in `target/work/roof-check/fix-r1-tests.md`.

/// A one-page A4 PDF with `segs` (sheet mm, y down) stroked.
fn drawn(segs: &[([f64; 2], [f64; 2])]) -> Vec<u8> {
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
    pdf(&page_objects(stream("", content.as_bytes()), ""))
}

/// The roof plan of the 10 × 8 m hip at 40° with a 0.5 m overhang at 1:100
/// with the model's (0, 0) at sheet point (50, 200) mm: the eave outline,
/// the ridge and four hips (as `tectora-mcp` `tests/check.rs`).
fn hip_roof_plan() -> Vec<u8> {
    let pt = |(x, y): (f64, f64)| [50.0 + x * 10.0, 200.0 - y * 10.0];
    let (x0, y0, x1, y1) = (-0.5, -0.5, 10.5, 8.5);
    let (r0, r1) = ((4.0, 4.0), (6.0, 4.0));
    let segs: Vec<([f64; 2], [f64; 2])> = [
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
    .map(|&(a, b)| (pt(a), pt(b)))
    .collect();
    drawn(&segs)
}

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// The hip job over MCP with `files` (name, bytes) attached and registered
/// as roof plans at 1:100, origin (50, 200).
fn hip_with_roof_plans(mcp: &mut Mcp, dir: &Path, files: &[(&str, Vec<u8>)]) -> String {
    let (err, text) = mcp.tool(
        "create_standard_roof",
        json!({ "name": "Valba", "type": "hip", "length": 10, "width": 8, "pitch_deg": 40,
                "eave_height": 3, "overhang": 0.5, "summary": "start" }),
    );
    assert!(!err, "{text}");
    let id = value(&text)["id"].as_str().unwrap().to_string();
    let inbox = dir.join("lib").join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let mut sheets = Vec::new();
    for (name, bytes) in files {
        let path = inbox.join(name);
        if !path.exists() {
            std::fs::write(&path, bytes).unwrap();
            let (err, text) = mcp.tool(
                "attach_file",
                json!({ "id": id, "path": path, "summary": "The roof plan" }),
            );
            assert!(!err, "{text}");
        }
        sheets.push(
            json!({ "file": name, "page": 0, "role": "roof_plan", "title": "",
                            "scale": 100, "origin_sheet_mm": [50, 200] }),
        );
    }
    let (err, text) = mcp.tool(
        "set_evidence",
        json!({ "id": id, "summary": "The roof plans", "sheets": sheets, "readings": [] }),
    );
    assert!(!err, "{text}");
    id
}

fn items_with(v: &Value, code: &str) -> Vec<Value> {
    v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("items: {v}"))
        .iter()
        .filter(|i| i["code"] == code)
        .cloned()
        .collect()
}

fn drawing_items(v: &Value) -> Vec<Value> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["group"] == "drawing")
        .cloned()
        .collect()
}

#[test]
fn check_roof_reads_the_roof_plan_through_the_worker() {
    // TEST-001: the shipped binary, its `sheet_shares` worker call and its
    // argument format; the in-process tests skip the worker.
    let dir = scratch("check-roof");
    let mut mcp = Mcp::start(&dir, &[]);
    let id = hip_with_roof_plans(&mut mcp, &dir, &[("roofplan.pdf", hip_roof_plan())]);
    let (err, text) = mcp.tool("check_roof", json!({ "id": id }));
    assert!(!err, "{text}");
    let v = value(&text);
    assert_eq!(v["checked"]["sheets"][0]["lines_read"], true, "{v:#}");
    let outline = items_with(&v, "outline_on_drawing");
    assert_eq!(outline.len(), 4, "{v:#}");
    for i in &outline {
        assert_eq!(i["status"], "ok", "{i}");
        assert_eq!(i["on"], "eave", "{i}");
    }
    for kind in ["ridge", "hip"] {
        let agg: Vec<Value> = items_with(&v, "roof_lines_on_drawing")
            .into_iter()
            .filter(|i| i["detail"] == kind)
            .collect();
        assert_eq!(agg.len(), 1, "{kind}: {v:#}");
        assert_eq!(agg[0]["status"], "ok", "{}", agg[0]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_roof_on_a_broken_pdf_says_sheet_unreadable_and_the_session_goes_on() {
    // TEST-001, second case.
    let dir = scratch("check-roof-broken");
    let mut mcp = Mcp::start(&dir, &[]);
    let id = hip_with_roof_plans(
        &mut mcp,
        &dir,
        &[("broken.pdf", b"%PDF-1.4 not really a drawing".to_vec())],
    );
    let (err, text) = mcp.tool("check_roof", json!({ "id": id }));
    assert!(!err, "{text}");
    let v = value(&text);
    let drawing = drawing_items(&v);
    assert!(!drawing.is_empty(), "{v:#}");
    for i in &drawing {
        assert_eq!(i["status"], "cannot_check", "{i}");
        assert_eq!(i["reason"], "sheet_unreadable", "{i}");
    }
    let (err, text) = mcp.tool("list_projects", json!({}));
    assert!(!err, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The drawing time budget of the BUG-1 tests, seconds.
const BUDGET_S: u64 = 4;

/// A whole `check_roof` call stays within about one drawing budget: the
/// budget, plus slack for starting the worker and calculating the hip.
fn within_one_budget(elapsed: Duration) {
    assert!(
        elapsed < Duration::from_millis(BUDGET_S * 1000 * 3 / 2 + 500),
        "one check_roof call took {elapsed:?}, more than one drawing budget of {BUDGET_S} s"
    );
}

#[test]
fn bug1_four_roof_plans_on_one_slow_drawing_take_one_budget() {
    // BUG-1 (`repro/bug1.sh`): one call started one worker per sheet, each
    // with the full timeout, and read the same file once per sheet: four
    // roof plans on one drawing that never finishes took four budgets.
    let dir = scratch("check-roof-slow-one");
    let budget = BUDGET_S.to_string();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_DRAWING_TIMEOUT_S", &budget)]);
    let slow = nested_forms(40);
    let files: Vec<(&str, Vec<u8>)> = (0..4).map(|_| ("slow.pdf", slow.clone())).collect();
    let id = hip_with_roof_plans(&mut mcp, &dir, &files);
    let start = Instant::now();
    let (err, text) = mcp.tool("check_roof", json!({ "id": id }));
    let elapsed = start.elapsed();
    assert!(!err, "{text}");
    let v = value(&text);
    let drawing = drawing_items(&v);
    assert!(!drawing.is_empty(), "{v:#}");
    assert!(
        drawing.iter().all(|i| i["status"] == "cannot_check"),
        "{drawing:#?}"
    );
    within_one_budget(elapsed);
    let (err, text) = mcp.tool("list_projects", json!({}));
    assert!(!err, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bug1_two_slow_drawings_share_one_budget() {
    // BUG-1: one time budget for the whole call, not one per file.
    let dir = scratch("check-roof-slow-two");
    let budget = BUDGET_S.to_string();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_DRAWING_TIMEOUT_S", &budget)]);
    let id = hip_with_roof_plans(
        &mut mcp,
        &dir,
        &[
            ("slow-a.pdf", nested_forms(40)),
            ("slow-b.pdf", nested_forms(41)),
        ],
    );
    let start = Instant::now();
    let (err, text) = mcp.tool("check_roof", json!({ "id": id }));
    let elapsed = start.elapsed();
    assert!(!err, "{text}");
    let v = value(&text);
    assert!(
        drawing_items(&v)
            .iter()
            .all(|i| i["status"] == "cannot_check"),
        "{v:#}"
    );
    within_one_budget(elapsed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn get_project_of_a_job_too_complex_keeps_the_long_line_notice() {
    // Review 2026-12-12 TEST-004: without a calculated roof `get_project`
    // gives the notices of the input alone; a hand-drawn line of an unusual
    // length is one of them.
    let dir = scratch("complex-line");
    let mut job: Value = serde_json::from_str(&stacked(50)).unwrap();
    job["manual_lines"] = json!([
        { "a": [20.0, 0.0, 3.0], "b": [22.0, 0.0, 3.0], "code": "T" },
        { "a": [20.0, 2.0, 3.0], "b": [1270.0, 2.0, 3.0], "code": "T" }
    ]);
    std::fs::write(dir.join("lib").join("stack.tectora"), job.to_string()).unwrap();
    let mut mcp = Mcp::start(&dir, &[("TECTORA_WORK_LIMIT", "5000000")]);
    let (err, text) = mcp.tool("get_project", json!({ "id": "stack" }));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["too_complex"], true, "{v}");
    assert_eq!(
        v["input_notices"],
        json!([{ "kind": "unusual_line_length", "line": 1, "value": 1250.0 }]),
        "{v}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
