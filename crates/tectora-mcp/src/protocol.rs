//! JSON-RPC over stdio: the messages, the lines and the client's name.

use std::io;
use std::io::{BufRead, Write};

use serde_json::{Value, json};
use tectora_core::store::Store;

use crate::tools::{drawings, tools};
use crate::{Server, worker};

pub(crate) const SUPPORTED_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// A short reason for the log from a tool's error text: its leading
/// `code:` when it has one, else `error`. Never the text itself, which may
/// name jobs and paths.
pub(crate) fn error_code(e: &str) -> String {
    match e.split_once(':') {
        Some((c, _))
            if (2..=32).contains(&c.len())
                && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') =>
        {
            c.to_string()
        }
        _ => "error".into(),
    }
}

impl Server {
    /// Handles one JSON-RPC message; returns the response for requests.
    pub fn handle(&mut self, msg: &Value) -> Option<Value> {
        // A message that is not an object, or a request without a method,
        // is an invalid request (JSON-RPC 2.0, -32600): it is answered, with
        // id null when it has none, instead of left without an answer
        // (HUNTIO-007).
        let invalid = |id: Value, why: &str| {
            Some(json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": -32600, "message": format!("invalid request: {why}") }
            }))
        };
        if !msg.is_object() {
            return invalid(Value::Null, "a message must be a JSON object");
        }
        if msg.get("method").is_none()
            && (msg.get("result").is_some() || msg.get("error").is_some())
        {
            // A response from the client: this server sends no requests.
            return None;
        }
        if !msg.get("method").is_some_and(Value::is_string) {
            return invalid(
                msg.get("id").cloned().unwrap_or(Value::Null),
                "`method` is missing or not a string",
            );
        }
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => {
                if let Some(name) = params.pointer("/clientInfo/name").and_then(Value::as_str) {
                    self.client = client_actor(name);
                }
                let requested = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let version = SUPPORTED_VERSIONS
                    .iter()
                    .find(|v| **v == requested)
                    .unwrap_or(&SUPPORTED_VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "tectora", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "Tectora roof design. Call tectora_guide first, with no argument: it gives the rules and an index (to build a roof: role builder, then each step). Asked to check a job someone built: call start_check with the job's id and follow its brief. Every save is shown live to the user in the Tectora app, so pass a clear `summary`.",
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call_tool(name, &args) {
                    Ok(Value::Object(mut o)) if o.contains_key(drawings::CONTENT_KEY) => {
                        json!({ "content": o.remove(drawings::CONTENT_KEY).unwrap_or_default() })
                    }
                    Ok(Value::String(text)) => {
                        json!({ "content": [{ "type": "text", "text": text }] })
                    }
                    Ok(v) => json!({
                        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }],
                    }),
                    Err(e) => {
                        // The tool's name only: what it was given may be the user's.
                        tectora_core::applog::line(
                            "WARN",
                            &format!("tool {name} failed: {}", error_code(&e)),
                        );
                        json!({ "content": [{ "type": "text", "text": e }], "isError": true })
                    }
                })
            }
            m if m.starts_with("notifications/") => return None,
            _ => Err((-32601, format!("method not found: {method}"))),
        };
        let id = id?;
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, message)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
            }
        })
    }
}

impl Server {
    /// Answers one line read from the client. A line that is not UTF-8 or
    /// not JSON gets a parse error instead of ending the session (audit
    /// 2026-11-15 ERR-002), and a JSON-RPC batch gets one answer per
    /// request instead of none, which left the client waiting (ERR-003).
    pub fn respond_line(&mut self, line: &[u8]) -> Option<Value> {
        let parse_error = |e: String| {
            Some(json!({
                "jsonrpc": "2.0", "id": null,
                "error": { "code": -32700, "message": format!("parse error: {e}") }
            }))
        };
        let text = match std::str::from_utf8(line) {
            Ok(t) => t,
            Err(e) => return parse_error(format!("the message is not UTF-8 ({e})")),
        };
        if text.trim().is_empty() {
            return None;
        }
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Array(batch)) if batch.is_empty() => Some(json!({
                "jsonrpc": "2.0", "id": null,
                "error": { "code": -32600, "message": "invalid request: empty batch" }
            })),
            Ok(Value::Array(batch)) => {
                let answers: Vec<Value> = batch.iter().filter_map(|m| self.handle(m)).collect();
                (!answers.is_empty()).then_some(Value::Array(answers))
            }
            Ok(msg) => self.handle(&msg),
            Err(e) => parse_error(e.to_string()),
        }
    }
}

/// The actor name a client's writes are logged under. The name comes from
/// the client; one that reads as the user ("user", any case) would make its
/// saves count as the user's own and skip the review, so it is given a
/// different name; an empty name is "AI", and the length is capped
/// (HUNTIO-003).
/// The role suffix of the checker's actor (`<client> (check)`).
const CHECK_SUFFIX: &str = "(check)";

pub(crate) fn client_actor(name: &str) -> String {
    // The text rules of a received change log's actor (ARCH-306 item 1):
    // no control, invisible or line-breaking characters, and a name of
    // blank-looking characters only is no name.
    let mut clean = tectora_core::edit::clean_line(name, tectora_core::edit::MAX_ACTOR_CHARS)
        .trim()
        .to_string();
    // The checker's role suffix is set by the server only, for a check
    // tool call (ADR 0011): a client named "X (check)" is logged as X.
    while clean.len() >= CHECK_SUFFIX.len()
        && clean
            .get(clean.len() - CHECK_SUFFIX.len()..)
            .is_some_and(|s| s.eq_ignore_ascii_case(CHECK_SUFFIX))
    {
        clean.truncate(clean.len() - CHECK_SUFFIX.len());
        clean = clean.trim_end().to_string();
    }
    if !tectora_core::edit::has_visible(&clean) {
        "AI".into()
    } else if tectora_core::store::is_reserved_actor(&clean) {
        // One list of the names only Tectora writes (audit 2026-11-23
        // ARCH-901: `tectora (received)` was missing).
        format!("AI ({clean})")
    } else {
        clean
    }
}

pub fn run_stdio(store: Store) -> io::Result<()> {
    if worker::run_if_worker() {
        return Ok(());
    }
    tectora_core::applog::init("mcp");
    tectora_core::applog::install_panic_hook();
    let mut server = Server::new(store);
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if stdin.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        let text = line.strip_suffix(b"\n").unwrap_or(&line);
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        if let Some(r) = server.respond_line(text) {
            writeln!(stdout, "{r}")?;
            stdout.flush()?;
        }
    }
}
