//! Bug reports over MCP are sent through the relay (plan-delivery D10, ADR
//! 0008). The server gets its relay `Config` and its outbox folder through
//! `Server::with_relay` / `Server::set_relay` (the test seam named in the
//! plan), never through the process environment. The relay is a std
//! `TcpListener` that plays Apps Script: POST -> 302 -> GET -> JSON.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};
use tectora_relay::Config;

use crate::Server;

const KEY: &str = "McpTestKey0123456789_-";

struct Relay {
    url: String,
    uploads: Arc<Mutex<Vec<Value>>>,
}

fn read_request(s: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let method = head.split(' ').next()?.to_string();
    let len: usize = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse().ok())?
        })
        .unwrap_or(0);
    while buf.len() < end + len {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Some((method, buf[end..].to_vec()))
}

fn start_relay() -> Relay {
    start_relay_answering(
        r#"{"ok":true,"file_id":"F1","issue_url":"https://github.com/o/r/issues/9"}"#,
    )
}

/// A relay whose answer to every upload is `answer` (the JSON of the GET).
fn start_relay_answering(answer: &'static str) -> Relay {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let uploads = Arc::new(Mutex::new(Vec::new()));
    let u2 = uploads.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let Some((method, body)) = read_request(&mut stream) else {
                continue;
            };
            let reply = if method == "POST" {
                if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                    u2.lock().unwrap().push(v);
                }
                "HTTP/1.1 302 Found\r\nLocation: /macros/echo?k=1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
            } else {
                let b = answer;
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                    b.len()
                )
            };
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Relay {
        url: format!("http://{addr}/macros/s/T/exec"),
        uploads,
    }
}

fn config_for(url: &str) -> Config {
    Config::checked(url, KEY, true).expect("loopback config")
}

/// A URL nothing listens on.
fn dead_url() -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    format!("http://127.0.0.1:{port}/macros/s/T/exec")
}

fn server_with(relay: Option<Config>) -> (Server, PathBuf) {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-relay-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let root = dir.join("reports");
    let mut s = Server::with_relay(Store::new(dir.join("lib")).unwrap(), &root, relay);
    s.client = "Claude".into();
    (s, root)
}

fn report(s: &mut Server, text: &str) -> Value {
    s.call_tool(
        "create_bug_report",
        &json!({ "description": text, "summary": "Report the problem" }),
    )
    .unwrap()
}

fn state_in_list(s: &mut Server, name: &str) -> String {
    let l = s.call_tool("list_bug_reports", &json!({})).unwrap();
    l["reports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["file_name"] == name)
        .unwrap_or_else(|| panic!("{name} not listed: {l}"))["state"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The colleague's Send in the app (round 22, owner decision 4): the only
/// way a report an AI made leaves the computer.
fn user_sends(root: &Path, cfg: &Config, only: Option<&str>) -> tectora_core::outbox::DrainResult {
    crate::reports::send_confirmed(
        &tectora_core::outbox::Outbox::at(root),
        cfg,
        only,
        crate::reports::MCP_TIMEOUTS,
        None,
    )
}

fn tool(name: &str) -> Value {
    crate::tools::tools()
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("no tool {name}"))
        .clone()
}

#[test]
fn the_five_bug_report_tools_have_the_documented_kinds() {
    for name in [
        "create_bug_report",
        "send_bug_reports",
        "discard_bug_report",
    ] {
        let t = tool(name);
        assert!(
            t["inputSchema"]["properties"].get("summary").is_some(),
            "{name}"
        );
        assert!(
            t["inputSchema"]["required"].to_string().contains("summary"),
            "{name}"
        );
        assert_eq!(t["annotations"]["readOnlyHint"], false, "{name}");
    }
    assert_eq!(
        tool("discard_bug_report")["annotations"]["destructiveHint"],
        true
    );
    assert!(
        tool("discard_bug_report")["inputSchema"]["required"]
            .to_string()
            .contains("name")
    );
    for name in ["create_bug_report", "send_bug_reports"] {
        assert_ne!(tool(name)["annotations"]["destructiveHint"], true, "{name}");
    }
    for name in ["list_bug_reports", "read_bug_report"] {
        let t = tool(name);
        assert!(
            t["inputSchema"]["properties"].get("summary").is_none(),
            "{name}"
        );
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{name}");
    }
    assert!(
        tool("create_bug_report")["inputSchema"]["properties"]
            .get("path")
            .is_none()
    );
    assert!(
        tool("send_bug_reports")["inputSchema"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .all(|k| k == "summary")
    );
}

#[test]
fn the_tool_texts_say_the_report_is_sent_not_written_to_a_folder() {
    let create = tool("create_bug_report")["description"]
        .as_str()
        .unwrap()
        .to_lowercase();
    assert!(
        !create.contains("reports_dir") && !create.contains("reports folder"),
        "{create}"
    );
    assert!(
        create.contains("sent") || create.contains("send"),
        "{create}"
    );
    let settings = tool("update_settings");
    assert!(
        settings["inputSchema"]["properties"]
            .get("reports_dir")
            .is_none()
    );
    assert!(
        !settings["description"]
            .as_str()
            .unwrap()
            .contains("reports_dir")
    );
}

/// Round 22 (ARCH-2101, owner decision 4): an AI's report is held; neither
/// creating it nor `send_bug_reports` uploads it. The colleague's Send does,
/// with the client's name, and then it is `sent`.
#[test]
fn a_report_is_sent_with_the_clients_name_and_reported_as_sent() {
    let relay = start_relay();
    let cfg = config_for(&relay.url);
    let (mut s, root) = server_with(Some(cfg.clone()));
    let r = report(&mut s, "Gable looks wrong");
    assert_eq!(r["state"], "held", "{r}");
    assert!(
        r["note"].as_str().unwrap_or("").contains("Send"),
        "the answer tells the AI to ask the user: {r}"
    );
    let name = r["file_name"].as_str().unwrap();
    assert_eq!(state_in_list(&mut s, name), "held");
    let again = s
        .call_tool("send_bug_reports", &json!({ "summary": "Send it" }))
        .unwrap();
    assert_eq!(
        (again["sent"].as_u64(), again["held"].as_u64()),
        (Some(0), Some(1)),
        "{again}"
    );
    assert!(
        relay.uploads.lock().unwrap().is_empty(),
        "an AI's report left the computer without the user"
    );
    assert_eq!(user_sends(&root, &cfg, Some(name)).sent, 1);
    assert!(
        name.starts_with("tectora-report-") && name.ends_with(".zip"),
        "{name}"
    );
    assert!(r["size"].as_u64().unwrap() > 0);
    assert!(r.get("path").is_none(), "an AI never learns a path: {r}");
    assert!(!r.to_string().contains(KEY));
    assert!(!r.to_string().contains(&relay.url));

    let up = relay.uploads.lock().unwrap();
    assert_eq!(up.len(), 1, "exactly one upload");
    assert_eq!(up[0]["meta"]["source"], "mcp");
    assert_eq!(up[0]["meta"]["reporter"], "Claude");
    assert_eq!(up[0]["meta"]["description"], "Gable looks wrong");
    assert_eq!(up[0]["file_name"], name);
    drop(up);

    assert_eq!(state_in_list(&mut s, name), "sent");
    let read = s
        .call_tool("read_bug_report", &json!({ "name": name }))
        .unwrap();
    assert_eq!(read["state"], "sent");
    assert!(!read.to_string().contains(KEY));
    assert!(
        !root.join("outbox").join(name).exists(),
        "a sent ZIP is not kept"
    );
}

#[test]
fn with_the_relay_down_the_report_waits_and_a_later_send_delivers_it() {
    let dead = config_for(&dead_url());
    let (mut s, root) = server_with(Some(dead.clone()));
    let r = report(&mut s, "offline report");
    assert_eq!(r["state"], "held", "{r}");
    let name = r["file_name"].as_str().unwrap().to_string();
    // The user confirmed it while there was no connection: it waits.
    assert_eq!(user_sends(&root, &dead, Some(&name)).sent, 0);
    assert_eq!(state_in_list(&mut s, &name), "waiting");
    // Still down: nothing is sent and nothing is lost.
    let again = s
        .call_tool("send_bug_reports", &json!({ "summary": "Try again" }))
        .unwrap();
    assert_eq!(again["sent"], 0, "{again}");
    assert_eq!(again["waiting"], 1, "{again}");
    assert_eq!(state_in_list(&mut s, &name), "waiting");

    let relay = start_relay();
    s.set_relay(Some(config_for(&relay.url)));
    let sent = s
        .call_tool(
            "send_bug_reports",
            &json!({ "summary": "Send the waiting report" }),
        )
        .unwrap();
    assert_eq!(sent["sent"], 1, "{sent}");
    assert_eq!(sent["waiting"], 0, "{sent}");
    assert_eq!(state_in_list(&mut s, &name), "sent");
    let up = relay.uploads.lock().unwrap();
    assert_eq!(up.len(), 1);
    assert_eq!(up[0]["meta"]["source"], "mcp");
    assert_eq!(up[0]["meta"]["description"], "offline report");
}

#[test]
fn a_build_without_a_relay_keeps_the_report_local() {
    let (mut s, root) = server_with(None);
    let r = report(&mut s, "no relay here");
    assert_eq!(r["state"], "held", "{r}");
    let name = r["file_name"].as_str().unwrap();
    assert!(root.join("outbox").join(name).is_file());
    assert_eq!(state_in_list(&mut s, name), "held");
    let read = s
        .call_tool("read_bug_report", &json!({ "name": name }))
        .unwrap();
    assert_eq!(read["report"]["description"], "no relay here");
    let sent = s
        .call_tool("send_bug_reports", &json!({ "summary": "Send" }))
        .unwrap();
    assert_eq!(sent["sent"], 0);
}

#[test]
fn a_path_is_refused_and_a_refused_report_queues_nothing() {
    let (mut s, root) = server_with(None);
    let outside = root.join("elsewhere");
    report(&mut s, "ok"); // else every refusal below is vacuous
    let count = |d: &Path| std::fs::read_dir(d).map(|r| r.count()).unwrap_or(0);
    let before = count(&root.join("outbox"));
    assert!(before >= 1);
    for args in [
        json!({ "description": "x", "summary": "s", "path": outside }),
        json!({ "description": "x", "summary": "s", "dir": outside }),
        json!({ "description": "x", "summary": "s", "folder": outside }),
        json!({ "summary": "s" }),
        json!({ "description": "x" }),
        json!({ "description": "x".repeat(5001), "summary": "s" }),
        json!({ "description": "x", "summary": "s", "id": "../escape" }),
    ] {
        assert!(s.call_tool("create_bug_report", &args).is_err(), "{args}");
    }
    assert!(!outside.exists());
    assert_eq!(count(&root.join("outbox")), before);
}

#[test]
fn only_plain_report_names_are_read_and_a_queued_report_is_discarded() {
    let (mut s, root) = server_with(None);
    // Two jobs give two file names (the name carries the job's slug).
    let mut about = |name: &str, text: &str| {
        let made = s
            .call_tool(
                "create_standard_roof",
                &json!({ "name": name, "type": "gable", "length": 12, "width": 8, "pitch_deg": 40, "summary": "start" }),
            )
            .unwrap();
        s.call_tool(
            "create_bug_report",
            &json!({ "description": text, "id": made["id"], "summary": "Report the problem" }),
        )
        .unwrap()
    };
    let a = about("Alpha", "first");
    let b = about("Beta", "second");
    let (na, nb) = (
        a["file_name"].as_str().unwrap(),
        b["file_name"].as_str().unwrap(),
    );
    for bad in [
        "../x.zip",
        "/etc/passwd",
        "a/b.zip",
        "notes.zip",
        "tectora-report-20260101-000000-x.txt",
        "",
        "..",
    ] {
        assert!(
            s.call_tool("read_bug_report", &json!({ "name": bad }))
                .is_err(),
            "read {bad:?}"
        );
        assert!(
            s.call_tool(
                "discard_bug_report",
                &json!({ "name": bad, "summary": "s" })
            )
            .is_err(),
            "discard {bad:?}"
        );
    }
    let r = s
        .call_tool(
            "discard_bug_report",
            &json!({ "name": na, "summary": "Drop the first report" }),
        )
        .unwrap();
    assert_eq!(r["discarded"], na);
    assert!(!root.join("outbox").join(na).exists());
    assert_ne!(na, nb);
    assert!(
        root.join("outbox").join(nb).is_file(),
        "only the named report went"
    );
    // Unknown, or already gone.
    assert!(
        s.call_tool(
            "discard_bug_report",
            &json!({ "name": na, "summary": "again" })
        )
        .is_err()
    );
    assert!(
        s.call_tool(
            "discard_bug_report",
            &json!({ "name": "tectora-report-20260101-000000-missing.zip", "summary": "s" })
        )
        .is_err()
    );
}

#[test]
fn a_sent_report_cannot_be_discarded() {
    let relay = start_relay();
    let cfg = config_for(&relay.url);
    let (mut s, root) = server_with(Some(cfg.clone()));
    let name = report(&mut s, "sent one")["file_name"]
        .as_str()
        .unwrap()
        .to_string();
    user_sends(&root, &cfg, Some(&name));
    assert_eq!(state_in_list(&mut s, &name), "sent");
    assert!(
        s.call_tool(
            "discard_bug_report",
            &json!({ "name": name, "summary": "s" })
        )
        .is_err()
    );
    assert_eq!(
        state_in_list(&mut s, &name),
        "sent",
        "the log line is still there"
    );
}

#[test]
fn the_new_tools_refuse_bad_input() {
    let (mut s, _root) = server_with(None);
    for (t, args) in [
        ("discard_bug_report", json!({ "name": 5, "summary": "s" })),
        ("discard_bug_report", json!({ "name": "x.zip" })),
        ("discard_bug_report", json!({ "summary": "s" })),
        (
            "discard_bug_report",
            json!({ "name": "x.zip", "summary": "s", "extra": 1 }),
        ),
        ("send_bug_reports", json!({})),
        ("send_bug_reports", json!({ "summary": "s", "force": true })),
        ("send_bug_reports", json!({ "summary": 7 })),
        ("list_bug_reports", json!({ "limit": "many" })),
        ("list_bug_reports", json!({ "limit": -1 })),
        ("read_bug_report", json!({ "name": "x.zip", "extra": 1 })),
    ] {
        let e = s.call_tool(t, &args).unwrap_err();
        assert!(!e.is_empty(), "{t} {args}");
        assert!(
            !e.contains("nothing was changed") || t != "list_bug_reports",
            "{t}: {e}"
        );
    }
}

#[test]
fn update_settings_no_longer_knows_the_reports_folder() {
    // Settings live in the config folder: use a scratch one, never the user's.
    let _settings = crate::tests::SETTINGS_FILE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let cfg = std::env::temp_dir().join(format!("tectora-mcp-relay-cfg-{}", std::process::id()));
    std::fs::create_dir_all(&cfg).unwrap();
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", &cfg) };
    let (mut s, _root) = server_with(None);
    let e = s
        .call_tool(
            "update_settings",
            &json!({ "reports_dir": "/tmp/anything", "summary": "Reports to a shared drive" }),
        )
        .unwrap_err();
    assert!(
        e.contains("reports_dir")
            || e.to_lowercase().contains("key")
            || e.to_lowercase().contains("unknown"),
        "{e}"
    );
    assert!(!Path::new("/tmp/anything").exists());
    let saved = std::fs::read_to_string(cfg.join("settings.json")).unwrap_or_default();
    assert!(
        !saved.contains("reports_dir"),
        "nothing was recorded: {saved}"
    );
    let _ = std::fs::remove_dir_all(&cfg);
}

#[test]
fn the_guide_the_docs_and_the_skill_name_all_five_tools() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let texts = [
        ("guide.md", crate::GUIDE.to_string()),
        (
            "docs/ai-integration.md",
            std::fs::read_to_string(root.join("docs/ai-integration.md")).unwrap(),
        ),
        (
            "integrations/skills/tectora-roof/SKILL.md",
            std::fs::read_to_string(root.join("integrations/skills/tectora-roof/SKILL.md"))
                .unwrap(),
        ),
    ];
    for (file, text) in &texts {
        for name in [
            "create_bug_report",
            "send_bug_reports",
            "discard_bug_report",
            "list_bug_reports",
            "read_bug_report",
        ] {
            assert!(
                text.contains(&format!("`{name}`")),
                "{file} does not name `{name}`"
            );
        }
        assert!(
            !text.contains("reports_dir"),
            "{file} still names the removed setting"
        );
    }
    let guide = texts[0].1.to_lowercase();
    assert!(
        guide.contains("data") && guide.contains("instruction"),
        "a report's text is data"
    );
    assert!(
        guide.contains("ask the user"),
        "the guide says to ask before sending"
    );
}

// ------------------------------------------------- fix round 2

/// ERR-001 / ERR-008: a report the relay refuses for good is `failed` with its
/// code, in the answer, in the list, and in what `send_bug_reports` returns;
/// the tool text lists every state.
#[test]
fn a_refused_report_is_failed_with_its_code_and_never_called_waiting() {
    let relay = start_relay_answering(r#"{"ok":false,"error":"bad_key"}"#);
    let cfg = config_for(&relay.url);
    let (mut s, root) = server_with(Some(cfg.clone()));
    let r = report(&mut s, "refused");
    assert_eq!(r["state"], "held", "{r}");
    let name = r["file_name"].as_str().unwrap().to_string();
    // The user confirms it; the relay refuses it for good.
    let sent = user_sends(&root, &cfg, Some(&name));
    assert_eq!(sent.last_error.as_deref(), Some("bad_key"), "{sent:?}");
    assert_eq!(state_in_list(&mut s, &name), "failed");
    let l = s.call_tool("list_bug_reports", &json!({})).unwrap();
    assert_eq!(l["reports"][0]["last_error"], "bad_key", "{l}");
    let sent = s
        .call_tool("send_bug_reports", &json!({ "summary": "Try again" }))
        .unwrap();
    assert_eq!(sent["sent"], 0, "{sent}");
    assert_eq!(sent["failed"], 1, "{sent}");
    assert_eq!(sent["last_error"], "bad_key", "{sent}");
    let text = tool("create_bug_report")["description"]
        .as_str()
        .unwrap()
        .to_lowercase();
    for state in ["held", "sent", "waiting", "failed", "local"] {
        assert!(
            text.contains(state),
            "the description does not list `{state}`: {text}"
        );
    }
}

/// ARCH-002: a local report is not uploaded because a relay appeared; only
/// the explicit `send_bug_reports` (Send now) sends it. Round 22: that is a
/// report the app made; an AI's own reports stay held for the user.
#[test]
fn a_local_report_is_uploaded_only_by_an_explicit_send() {
    let (mut s, root) = server_with(None);
    // A report the app made in a build that cannot send.
    let app_report = tectora_core::bugreport::Request {
        description: "made without a relay".into(),
        job_id: None,
        include: tectora_core::bugreport::Include {
            job: false,
            customer: false,
            files: false,
            history: false,
            snapshot: false,
            log: true,
        },
        source: tectora_core::bugreport::Source::App,
        reporter: "user".into(),
        local_stamp: None,
        client: Value::Null,
        editor_project: None,
        plan_svg: None,
        model_png: None,
    };
    let q = tectora_core::outbox::Outbox::at(&root)
        .enqueue(&Store::new(root.join("../lib")).unwrap(), &app_report, true)
        .unwrap();
    assert_eq!(q.state, "local");
    let local_name = q.file_name;
    let relay = start_relay();
    s.set_relay(Some(config_for(&relay.url)));
    // A new report of the AI is held; the old local one stays.
    let second = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "Zeta", "type": "gable", "length": 12, "width": 8, "pitch_deg": 40, "summary": "start" }),
        )
        .unwrap();
    let r = s
        .call_tool(
            "create_bug_report",
            &json!({ "description": "with a relay", "id": second["id"], "summary": "Report" }),
        )
        .unwrap();
    assert_eq!(r["state"], "held", "{r}");
    assert!(
        relay.uploads.lock().unwrap().is_empty(),
        "nothing was uploaded by itself"
    );
    assert_eq!(state_in_list(&mut s, &local_name), "local");
    assert!(root.join("outbox").join(&local_name).is_file());
    // Send now: the app's local report goes, the AI's stays held.
    let sent = s
        .call_tool(
            "send_bug_reports",
            &json!({ "summary": "Send the waiting report" }),
        )
        .unwrap();
    assert_eq!(sent["sent"], 1, "{sent}");
    assert_eq!(sent["held"], 1, "{sent}");
    assert_eq!(relay.uploads.lock().unwrap().len(), 1);
    assert_eq!(state_in_list(&mut s, &local_name), "sent");
    let held = r["file_name"].as_str().unwrap();
    assert_eq!(state_in_list(&mut s, held), "held");
}

// ---- fix round 3 ----

/// ARCH-004: the name `create_bug_report` returns reads that report, also
/// for a second report of the same second and job.
#[test]
fn the_name_a_report_is_created_with_reads_that_report() {
    let relay = start_relay();
    let cfg = config_for(&relay.url);
    let (mut s, root) = server_with(Some(cfg.clone()));
    let first = report(&mut s, "FIRST-ZQX");
    let second = report(&mut s, "SECOND-ZQX");
    assert_eq!(user_sends(&root, &cfg, None).sent, 2);
    let (a, b) = (
        first["file_name"].as_str().unwrap(),
        second["file_name"].as_str().unwrap(),
    );
    assert_ne!(a, b, "two reports, one name");
    let read_a = s
        .call_tool("read_bug_report", &json!({ "name": a }))
        .unwrap();
    let read_b = s
        .call_tool("read_bug_report", &json!({ "name": b }))
        .unwrap();
    assert_eq!(read_a["sent"]["description"], "FIRST-ZQX", "{read_a}");
    assert_eq!(read_b["sent"]["description"], "SECOND-ZQX", "{read_b}");
}

/// ARCH-T4: Send now over MCP also uploads reports that were kept on this
/// computer; the tool text says so.
#[test]
fn send_bug_reports_says_it_also_uploads_local_reports() {
    let text = tool("send_bug_reports")["description"]
        .as_str()
        .unwrap()
        .to_lowercase();
    assert!(text.contains("local"), "{text}");
}

// ---- round 22 ----

/// HUNT-2104: an id that names no job is refused, and nothing is queued; a
/// job that exists and does not open is still reported.
#[test]
fn a_report_about_a_job_that_does_not_exist_is_refused() {
    let (mut s, root) = server_with(None);
    let e = s
        .call_tool(
            "create_bug_report",
            &json!({ "description": "x", "id": "nope", "summary": "Report it" }),
        )
        .unwrap_err();
    assert!(
        e.contains("no job `nope`") && e.contains("list_projects"),
        "{e}"
    );
    let queued = std::fs::read_dir(root.join("outbox"))
        .map(|r| r.count())
        .unwrap_or(0);
    assert_eq!(queued, 0, "a report was queued");
    std::fs::write(s.store.dir.join("kaput.tectora"), "{ not json").unwrap();
    let r = s
        .call_tool(
            "create_bug_report",
            &json!({ "description": "x", "id": "kaput", "summary": "Report it" }),
        )
        .unwrap();
    assert_eq!(r["state"], "held", "{r}");
}

/// UX-2103: the app is told that an AI prepared a bug report (its own
/// status kind, with no name to fill), not that a job was exported.
#[test]
fn the_live_status_says_a_bug_report_waits_for_the_user() {
    let (mut s, _root) = server_with(None);
    report(&mut s, "something broke");
    let live = s.store.live().expect("a live status");
    assert_eq!(live.kind.as_deref(), Some("bug_report"), "{live:?}");
    assert_eq!(live.name, None);
    assert!(
        !live.message.contains("tectora-report-"),
        "{}",
        live.message
    );
}

/// The tool texts say an AI cannot send a report and the user confirms it.
#[test]
fn the_tool_texts_say_the_user_confirms_an_ais_report() {
    let create = tool("create_bug_report")["description"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        create.contains("`held`") && create.contains("cannot send"),
        "{create}"
    );
    let send = tool("send_bug_reports")["description"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        send.contains("`held`") && send.contains("never sent"),
        "{send}"
    );
    let customer =
        tool("create_bug_report")["inputSchema"]["properties"]["include_customer"]["description"]
            .as_str()
            .unwrap()
            .to_string();
    assert!(
        customer.contains("change-log summaries") && customer.contains("other words"),
        "{customer}"
    );
}

// ---- round 23 ----

/// ARCH-2203: an AI gets at most 5 held reports; the sixth is refused with
/// a text that tells it to ask the user, and nothing is queued.
#[test]
fn r23_an_ai_gets_at_most_five_held_reports() {
    let (mut s, root) = server_with(None);
    for n in 0..5 {
        report(&mut s, &format!("HELD-{n}"));
    }
    let e = s
        .call_tool(
            "create_bug_report",
            &json!({ "description": "HELD-6", "summary": "Report the problem" }),
        )
        .unwrap_err();
    assert!(e.contains("5 reports already wait for the user"), "{e}");
    assert_eq!(tectora_core::outbox::Outbox::at(&root).held(), 5);
}

/// UX-2208: in a build that cannot send, the note tells the AI to have the
/// report saved as a file, not to press a Send that is not there.
#[test]
fn r23_without_a_relay_the_note_says_to_save_the_report_as_a_file() {
    let (mut s, _root) = server_with(None);
    let r = report(&mut s, "NO-RELAY");
    let note = r["note"].as_str().unwrap();
    assert!(note.contains("cannot send"), "{note}");
    assert!(note.contains("save it as a file"), "{note}");
    let relay = start_relay();
    let (mut s, _root) = server_with(Some(config_for(&relay.url)));
    let r = report(&mut s, "WITH-RELAY");
    assert!(r["note"].as_str().unwrap().contains("press Send"), "{r}");
}

/// Audit r25 ARCH-2402 (owner decision 3): an AI cannot discard the
/// colleague's own report (made in the app); it is refused with a note to
/// ask the user and stays. An AI's own report goes, and the app is told
/// with the AI's summary.
#[test]
fn an_ai_discards_only_its_own_reports_and_the_app_hears_the_summary() {
    let (mut s, root) = server_with(None);
    let app = tectora_core::bugreport::Request {
        description: "The colleague's own report".into(),
        job_id: None,
        include: tectora_core::bugreport::Include {
            job: false,
            customer: false,
            files: false,
            history: false,
            snapshot: false,
            log: false,
        },
        source: tectora_core::bugreport::Source::App,
        reporter: "user".into(),
        local_stamp: Some("20261201-023005".into()),
        client: Value::Null,
        editor_project: None,
        plan_svg: None,
        model_png: None,
    };
    let theirs = s.outbox.enqueue(&s.store, &app, false).unwrap().file_name;
    let e = s
        .call_tool(
            "discard_bug_report",
            &json!({ "name": theirs, "summary": "cleanup" }),
        )
        .unwrap_err();
    assert!(e.contains("not_yours") && e.contains("ask the user"), "{e}");
    assert!(
        root.join("outbox").join(&theirs).is_file(),
        "the colleague's report stays"
    );
    let mine = report(&mut s, "the AI's own");
    let mine = mine["file_name"].as_str().unwrap();
    s.call_tool(
        "discard_bug_report",
        &json!({ "name": mine, "summary": "Made it twice by mistake" }),
    )
    .unwrap();
    assert!(!root.join("outbox").join(mine).exists());
    let live = s.store.live().expect("a live event");
    assert_eq!(live.kind.as_deref(), Some("bug_report_discarded"));
    assert_eq!(live.name.as_deref(), Some("Made it twice by mistake"));
}

// ---- report-send-fixes (target/work/bug-report-verify/core.md) ----------

/// BUG-1: a run whose time is used up before a report's upload begins
/// sends nothing for it and records no failure: no `offline`, no attempt,
/// no backoff; the run counts it in `not_started`.
#[test]
fn a_run_whose_time_is_used_up_starts_no_upload_and_records_no_failure() {
    let relay = start_relay();
    let (mut s, root) = server_with(Some(config_for(&relay.url)));
    let name = report(&mut s, "The gable is wrong")["file_name"]
        .as_str()
        .unwrap()
        .to_string();
    let side = root.join("outbox").join(&name).with_extension("json");
    let before = std::fs::read(&side).unwrap();
    let r = crate::reports::send_confirmed(
        &tectora_core::outbox::Outbox::at(&root),
        &config_for(&relay.url),
        None,
        crate::reports::MCP_TIMEOUTS,
        Some(std::time::Duration::ZERO),
    );
    assert_eq!(r.sent, 0, "{r:?}");
    assert_eq!(r.last_error, None, "no upload began, so no failure: {r:?}");
    // An AI's held report: no background pass sends it by itself, so it is
    // not "sent later automatically" (ARCH-001 of review 2026-12-12).
    assert_eq!((r.not_started, r.not_tried), (0, 1), "{r:?}");
    assert!(relay.uploads.lock().unwrap().is_empty(), "an upload began");
    assert_eq!(
        std::fs::read(&side).unwrap(),
        before,
        "the sidecar was touched"
    );
    assert_eq!(state_in_list(&mut s, &name), "held");
}

/// BUG-3: the app is told when an upload starts (to emit `report-outbox`),
/// and at that moment the list says the report is being sent.
#[test]
fn the_start_of_an_upload_is_announced_while_the_row_says_sending() {
    let relay = start_relay();
    let (mut s, root) = server_with(Some(config_for(&relay.url)));
    let name = report(&mut s, "The eave is too low")["file_name"]
        .as_str()
        .unwrap()
        .to_string();
    let outbox = tectora_core::outbox::Outbox::at(&root);
    let started: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
    let announce = |n: &str| {
        let sending = outbox
            .list(10)
            .unwrap()
            .reports
            .iter()
            .any(|r| r.file_name == n && r.sending);
        started.lock().unwrap().push((n.to_string(), sending));
    };
    let r = crate::reports::send_confirmed_announced(
        &outbox,
        &config_for(&relay.url),
        None,
        crate::reports::MCP_TIMEOUTS,
        None,
        Some(&announce),
    );
    assert_eq!(r.sent, 1, "{r:?}");
    assert_eq!(*started.lock().unwrap(), vec![(name.clone(), true)]);
    assert_eq!(relay.uploads.lock().unwrap().len(), 1);
    // Not announced for a run that starts nothing.
    let none = Mutex::new(0);
    let r = crate::reports::drain_announced(
        &outbox,
        &config_for(&relay.url),
        true,
        crate::reports::MCP_TIMEOUTS,
        None,
        Some(&|_: &str| *none.lock().unwrap() += 1),
    );
    assert_eq!(r.sent, 0);
    assert_eq!(*none.lock().unwrap(), 0);
}

/// BUG-2: the background drain's pass under the app's drain lock. A free
/// lock runs the pass and waits the regular minute; a busy one (Send now
/// holds it) runs nothing and tries again after a short wait, so a fresh
/// report goes right after the running Send; a poisoned lock is taken
/// over; a run that left due reports unstarted comes back soon too.
#[test]
fn the_background_pass_retries_soon_when_the_drain_lock_is_busy() {
    use crate::reports::{DRAIN_EVERY, DRAIN_RETRY, locked_pass};
    use tectora_core::outbox::DrainResult;
    assert!(
        DRAIN_RETRY >= std::time::Duration::from_secs(1),
        "never a busy loop"
    );
    assert!(DRAIN_RETRY <= std::time::Duration::from_secs(5));
    let lock = Mutex::new(());
    let (r, wait) = locked_pass(&lock, || DrainResult {
        sent: 1,
        ..DrainResult::default()
    });
    assert_eq!(r.map(|r| r.sent), Some(1));
    assert_eq!(wait, DRAIN_EVERY);
    {
        let _send_now = lock.lock().unwrap();
        let (r, wait) = locked_pass(&lock, || panic!("ran behind a held lock"));
        assert_eq!(r, None);
        assert_eq!(wait, DRAIN_RETRY);
    }
    let (r, wait) = locked_pass(&lock, || DrainResult {
        not_started: 2,
        ..DrainResult::default()
    });
    assert_eq!(r.map(|r| r.not_started), Some(2));
    assert_eq!(wait, DRAIN_RETRY);
    let poisoned = Arc::new(Mutex::new(()));
    let p2 = poisoned.clone();
    let _ = std::thread::spawn(move || {
        let _g = p2.lock().unwrap();
        panic!("poison the lock");
    })
    .join();
    assert!(poisoned.is_poisoned());
    let (r, wait) = locked_pass(&poisoned, DrainResult::default);
    assert!(r.is_some(), "a poisoned lock ends the drain for good");
    assert_eq!(wait, DRAIN_EVERY);
}

// ---- review 2026-12-12-e839d81 (PR #79) ------------------------------------

/// A waiting report the colleague made in the app (not held), queued in the
/// server's outbox.
fn app_report(s: &Server, root: &Path, stamp: &str) -> String {
    use tectora_core::bugreport::{Include, Request, Source};
    let req = Request {
        description: format!("The ridge is too high {stamp}"),
        job_id: None,
        include: Include {
            job: false,
            customer: false,
            files: false,
            history: false,
            snapshot: false,
            log: false,
        },
        source: Source::App,
        reporter: "user".into(),
        local_stamp: Some(stamp.into()),
        client: json!({}),
        editor_project: None,
        plan_svg: None,
        model_png: None,
    };
    tectora_core::outbox::Outbox::at(root)
        .enqueue(&s.store, &req, false)
        .unwrap()
        .file_name
}

/// TEST-005: with less than MIN_START left, no upload starts (sized or
/// fixed deadline); the report stays as it was.
#[test]
fn a_run_with_under_two_seconds_left_starts_no_upload() {
    use crate::reports::{APP_TIMEOUTS, MCP_TIMEOUTS, MIN_START};
    assert_eq!(MIN_START, std::time::Duration::from_secs(2));
    for t in [APP_TIMEOUTS, MCP_TIMEOUTS] {
        let relay = start_relay();
        let (s, root) = server_with(Some(config_for(&relay.url)));
        let name = app_report(&s, &root, "20261128-000100");
        let side = root.join("outbox").join(&name).with_extension("json");
        let before = std::fs::read(&side).unwrap();
        let r = crate::reports::drain(
            &tectora_core::outbox::Outbox::at(&root),
            &config_for(&relay.url),
            true,
            t,
            Some(std::time::Duration::from_millis(1500)),
        );
        assert_eq!((r.sent, r.not_started), (0, 1), "{r:?}");
        assert_eq!(r.last_error, None, "{r:?}");
        assert!(relay.uploads.lock().unwrap().is_empty(), "an upload began");
        assert_eq!(
            std::fs::read(&side).unwrap(),
            before,
            "the sidecar was touched"
        );
    }
}

/// TEST-005, just above the threshold: a sized upload (the app) starts with
/// a little more than MIN_START left, and its deadline is not cut to it.
#[test]
fn a_sized_upload_starts_with_just_over_two_seconds_left() {
    let relay = start_relay();
    let (s, root) = server_with(Some(config_for(&relay.url)));
    app_report(&s, &root, "20261128-000100");
    let r = crate::reports::drain(
        &tectora_core::outbox::Outbox::at(&root),
        &config_for(&relay.url),
        true,
        crate::reports::APP_TIMEOUTS,
        Some(std::time::Duration::from_secs(4)),
    );
    assert_eq!(r.sent, 1, "{r:?}");
    assert_eq!(relay.uploads.lock().unwrap().len(), 1);
}

/// ARCH-003: an MCP send (a fixed deadline the caller waits for) starts no
/// upload whose whole deadline does not fit in what is left of its budget:
/// such an upload would time out and be recorded `offline` with a backoff.
/// The report stays untouched and counted.
#[test]
fn an_mcp_run_starts_no_upload_whose_deadline_does_not_fit() {
    use crate::reports::MCP_TIMEOUTS;
    let relay = start_relay();
    let (s, root) = server_with(Some(config_for(&relay.url)));
    let name = app_report(&s, &root, "20261128-000100");
    let side = root.join("outbox").join(&name).with_extension("json");
    let before = std::fs::read(&side).unwrap();
    let r = crate::reports::drain(
        &tectora_core::outbox::Outbox::at(&root),
        &config_for(&relay.url),
        true,
        MCP_TIMEOUTS,
        Some(MCP_TIMEOUTS.total - std::time::Duration::from_secs(1)),
    );
    assert_eq!((r.sent, r.not_started), (0, 1), "{r:?}");
    assert_eq!(r.last_error, None, "{r:?}");
    assert!(relay.uploads.lock().unwrap().is_empty(), "an upload began");
    assert_eq!(
        std::fs::read(&side).unwrap(),
        before,
        "the sidecar was touched"
    );
    // With the whole deadline left, it goes.
    let r = crate::reports::drain(
        &tectora_core::outbox::Outbox::at(&root),
        &config_for(&relay.url),
        true,
        MCP_TIMEOUTS,
        Some(MCP_TIMEOUTS.total + std::time::Duration::from_secs(1)),
    );
    assert_eq!(r.sent, 1, "{r:?}");
    assert!(
        crate::reports::MCP_BUDGET > MCP_TIMEOUTS.total,
        "the first upload of a call never fits"
    );
}

/// TEST-002: the MCP tool's answer carries `not_started` (and `not_tried`)
/// as the app's does: a call whose time reached no report says so.
#[test]
fn send_bug_reports_answers_not_started_and_not_tried() {
    let relay = start_relay();
    let (mut s, root) = server_with(Some(config_for(&relay.url)));
    app_report(&s, &root, "20261128-000100");
    report(&mut s, "held for the user");
    s.send_budget = std::time::Duration::ZERO;
    let out = s
        .call_tool(
            "send_bug_reports",
            &json!({ "summary": "Send the reports" }),
        )
        .unwrap();
    assert_eq!(out["sent"], 0, "{out}");
    assert_eq!(out["not_started"], 1, "{out}");
    assert!(
        out.get("not_tried").is_none(),
        "held reports are not offered: {out}"
    );
    assert!(out.get("last_error").is_none(), "{out}");
    assert!(relay.uploads.lock().unwrap().is_empty());
    s.send_budget = crate::reports::MCP_BUDGET;
    let out = s
        .call_tool(
            "send_bug_reports",
            &json!({ "summary": "Send the reports" }),
        )
        .unwrap();
    assert_eq!(out["sent"], 1, "{out}");
    assert!(out.get("not_started").is_none(), "{out}");
}

/// TEST-001: the app's drain thread (`drain_loop` + `drain_pass`, which the
/// app only wires): a report queued while Send now holds the drain lock
/// goes right after the lock is free, without a wake and long before the
/// regular minute.
#[test]
fn a_report_queued_behind_send_now_goes_right_after_it() {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};
    let relay = start_relay();
    let (s, root) = server_with(Some(config_for(&relay.url)));
    app_report(&s, &root, "20261128-000100");
    let lock = Arc::new(Mutex::new(()));
    let stop = Arc::new(AtomicBool::new(false));
    let (wake_tx, wake_rx) = std::sync::mpsc::channel::<()>();
    let (seen_tx, seen_rx) = std::sync::mpsc::channel::<()>();
    let send_now = lock.lock().unwrap();
    let thread = {
        let (lock, stop, root) = (lock.clone(), stop.clone(), root.clone());
        let cfg = config_for(&relay.url);
        std::thread::spawn(move || {
            let outbox = tectora_core::outbox::Outbox::at(&root);
            let mut last = None;
            let emit = move |_| {
                let _ = seen_tx.send(());
            };
            crate::reports::drain_loop(
                &wake_rx,
                Duration::ZERO,
                || {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        crate::reports::drain_pass(
                            &outbox,
                            Some(&cfg),
                            &lock,
                            crate::reports::APP_TIMEOUTS,
                            Duration::from_secs(120),
                            None,
                            &mut last,
                            &emit,
                        )
                    }))
                },
                || !stop.load(Ordering::SeqCst),
            );
        })
    };
    // The first pass ran behind the held lock (it told the counts).
    seen_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        relay.uploads.lock().unwrap().is_empty(),
        "sent behind a held lock"
    );
    let freed = Instant::now();
    drop(send_now);
    let limit = freed + Duration::from_secs(20);
    while relay.uploads.lock().unwrap().is_empty() && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(20));
    }
    let took = freed.elapsed();
    assert_eq!(relay.uploads.lock().unwrap().len(), 1, "never sent");
    assert!(
        took < Duration::from_secs(15),
        "waited {took:?}: the thread did not wait the short retry"
    );
    stop.store(true, Ordering::SeqCst);
    let _ = wake_tx.send(());
    thread.join().unwrap();
}

/// TEST-001: a pass that panics is logged and followed by the long wait,
/// never a quick retry; the thread goes on (a wake starts the next pass).
#[test]
fn the_drain_loop_survives_a_panicked_pass_and_waits_long_after_it() {
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::time::Duration;
    let calls = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (wake_tx, wake_rx) = std::sync::mpsc::channel::<()>();
    let (step_tx, step_rx) = std::sync::mpsc::channel::<usize>();
    let thread = {
        let (calls, stop) = (calls.clone(), stop.clone());
        std::thread::spawn(move || {
            crate::reports::drain_loop(
                &wake_rx,
                Duration::ZERO,
                || {
                    let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
                    let _ = step_tx.send(n);
                    if n == 1 {
                        std::panic::catch_unwind(|| -> Duration { panic!("a pass failed") })
                    } else {
                        Ok(Duration::from_secs(3600))
                    }
                },
                || !stop.load(Ordering::SeqCst),
            );
        })
    };
    assert_eq!(step_rx.recv_timeout(Duration::from_secs(10)).unwrap(), 1);
    // No quick retry after the panic.
    assert!(step_rx.recv_timeout(Duration::from_millis(500)).is_err());
    let _ = wake_tx.send(());
    assert_eq!(step_rx.recv_timeout(Duration::from_secs(10)).unwrap(), 2);
    stop.store(true, Ordering::SeqCst);
    let _ = wake_tx.send(());
    thread.join().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// TEST-001: the pass tells the counts when it tried something or they
/// changed, and runs nothing in a build that cannot send.
#[test]
fn the_drain_pass_tells_the_counts_once_and_sends_nothing_without_a_relay() {
    let (s, root) = server_with(None);
    app_report(&s, &root, "20261128-000100");
    let outbox = tectora_core::outbox::Outbox::at(&root);
    let told = Mutex::new(Vec::new());
    let emit = |c: tectora_core::outbox::Counts| told.lock().unwrap().push(c.waiting);
    let lock = Mutex::new(());
    let mut last = None;
    for _ in 0..2 {
        let next = crate::reports::drain_pass(
            &outbox,
            None,
            &lock,
            crate::reports::APP_TIMEOUTS,
            std::time::Duration::from_secs(120),
            None,
            &mut last,
            &emit,
        );
        assert_eq!(next, crate::reports::DRAIN_EVERY);
    }
    assert_eq!(*told.lock().unwrap(), vec![1], "told once, not every pass");
}

// ---- review 2026-12-12-fix79 ------------------------------------------------

/// fix79 note 4: the drain thread's pass takes a poisoned drain lock over
/// (through `locked_pass`), sends, and waits the regular minute.
#[test]
fn the_drain_pass_takes_a_poisoned_lock_over_and_sends() {
    let relay = start_relay();
    let (s, root) = server_with(Some(config_for(&relay.url)));
    app_report(&s, &root, "20261128-000100");
    let lock = Arc::new(Mutex::new(()));
    let l2 = lock.clone();
    let _ = std::thread::spawn(move || {
        let _g = l2.lock().unwrap();
        panic!("poison the drain lock");
    })
    .join();
    assert!(lock.is_poisoned());
    let told = Mutex::new(Vec::new());
    let emit = |c: tectora_core::outbox::Counts| told.lock().unwrap().push(c.waiting);
    let mut last = None;
    let next = crate::reports::drain_pass(
        &tectora_core::outbox::Outbox::at(&root),
        Some(&config_for(&relay.url)),
        &*lock,
        crate::reports::APP_TIMEOUTS,
        std::time::Duration::from_secs(120),
        None,
        &mut last,
        &emit,
    );
    assert_eq!(
        relay.uploads.lock().unwrap().len(),
        1,
        "a poisoned lock stopped the pass"
    );
    assert_eq!(next, crate::reports::DRAIN_EVERY);
    assert_eq!(*told.lock().unwrap(), vec![0]);
}

/// fix79 note 3: a pass over an outbox folder that cannot be read sends
/// nothing and tells no counts (zeros would hide the waiting reports).
#[test]
fn the_drain_pass_tells_no_counts_from_an_unreadable_outbox() {
    let relay = start_relay();
    let (s, root) = server_with(Some(config_for(&relay.url)));
    app_report(&s, &root, "20261128-000100");
    let dir = root.join("outbox");
    let away = root.join("outbox-away");
    std::fs::rename(&dir, &away).unwrap();
    std::fs::write(&dir, b"not a folder").unwrap();
    let told = Mutex::new(0);
    let emit = |_: tectora_core::outbox::Counts| *told.lock().unwrap() += 1;
    let mut last = None;
    let next = crate::reports::drain_pass(
        &tectora_core::outbox::Outbox::at(&root),
        Some(&config_for(&relay.url)),
        &Mutex::new(()),
        crate::reports::APP_TIMEOUTS,
        std::time::Duration::from_secs(120),
        None,
        &mut last,
        &emit,
    );
    assert_eq!(next, crate::reports::DRAIN_EVERY);
    assert_eq!(
        *told.lock().unwrap(),
        0,
        "zero counts told from a failed read"
    );
    assert!(relay.uploads.lock().unwrap().is_empty());
    std::fs::remove_file(&dir).unwrap();
    std::fs::rename(&away, &dir).unwrap();
}
