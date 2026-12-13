//! JSON-RPC over stdio: the messages, the lines and the client's name.

use std::io;
use std::io::{BufRead, Write};

use serde_json::{Value, json};
use tectora_core::store::Store;

use crate::tools::{drawings, tools};
use crate::{Server, worker};

pub(crate) const SUPPORTED_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// The code words a tool's error may begin with (`code: …`) that the log
/// takes as they are: the store's, the file errors' and the tools' own
/// codes. Anything else before a `:` may be a job id, a file name or a
/// path (a job named "Novak" has the id `novak`, review 2026-12-12
/// ARCH-001) and is never logged. A new code that is not listed here is
/// logged as `error`: add it.
const CODES: &[&str] = &[
    // StoreError::code
    "invalid_id",
    "not_found",
    "unreadable",
    "newer_format",
    "permission_denied",
    "disk_full",
    "foreign_entry",
    "io",
    "nothing_to_revert",
    "revert_created",
    "no_such_change",
    "revert_conflict",
    "revert_stale",
    "busy",
    "too_many",
    "revert_out_of_limits",
    "revert_out_of_limits_damaged",
    "revert_outside",
    "check_open",
    "fix_rounds_used",
    "check_file_limit",
    // FileError codes (store, bundles, outbox, bug reports)
    "file_not_found",
    "not_a_file",
    "not_a_folder",
    "not_absolute",
    "not_writable",
    "not_attachable",
    "unsupported_type",
    "too_large",
    "invalid_name",
    "invalid_input",
    "invalid_value",
    "internal",
    "outbox_full",
    "not_yours",
    "labels_cut",
    "result_dropped",
    "figures_too_large",
    // the calculation and the editor's refusals
    "too_complex",
    "not_calculated",
    "no_building",
    "out_of_range",
    "object_off_roof",
    "tower_over_object",
    "dormer_in_tower",
    "walls_cross",
    "walls_overlap",
    "zero_length_wall",
    "wall_rule",
    "refused",
    "dormer_below_roof",
    "dormer_pitch",
    "dormer_segments",
    "scale_mismatch",
    "count_mismatch",
    "reading_mismatch",
    "readings_unanswered",
    // check sessions and assistants
    "check_arguments",
    "check_id",
    "finding_file",
    "finding_target",
    "finding_unknown",
    "expired",
    "cancelled",
    "finished",
    "ai_agent_io",
    "ai_config_invalid",
    "ai_config_io",
    "ai_not_installed",
    // the tools' own
    "guide_argument",
    "bad_argument",
    "asked_user",
    "ask_not_stored",
    "relative_path",
    "not_pdf",
    "no_page",
    "region_outside",
    "encode",
    "no_job",
];

/// Whether `c` is a code word the log may name ([`CODES`], and the codes of
/// a wall's input and wall rules).
fn known_code(c: &str) -> bool {
    CODES.contains(&c)
        || tectora_core::EdgeDef::PROBLEMS.iter().any(|(p, _)| *p == c)
        || tectora_core::edit::wallrules::WALL_RULES
            .iter()
            .any(|(r, _)| *r == c)
}

/// A short reason for the log from a tool's error text: its leading
/// `code:` when that is a known code word ([`CODES`]; the file tools put
/// the core's code there, `present::coded_file`), else a code for one of
/// the tools' own fixed texts (most of these begin with the path, bug
/// report #2 of 2026-12-05 logged six `drawing_info failed: error`), else
/// the operating system's error number, else `error`. Never any other
/// part of the text, which may name jobs, files and paths.
pub(crate) fn error_code(e: &str) -> String {
    if let Some((c, _)) = e.split_once(':')
        && known_code(c)
    {
        return c.to_string();
    }
    // Fixed texts of the tools, which hold no user data.
    const KNOWN: [(&str, &str); 9] = [
        ("so Tectora now asks the user to allow it", "asked_user"),
        (
            "the request to the user could not be stored",
            "ask_not_stored",
        ),
        ("`path` must be an absolute path", "relative_path"),
        ("not a readable PDF file", "not_pdf"),
        ("the PDF file is larger than", "too_large"),
        ("does not exist (the drawing has", "no_page"),
        ("the region lies outside the page", "region_outside"),
        ("cannot encode the image", "encode"),
        ("no design with id", "no_job"),
    ];
    if let Some((_, code)) = KNOWN.iter().find(|(text, _)| e.contains(text)) {
        return (*code).to_string();
    }
    // An error of the file system: its number, never its (localized) text.
    if let Some(n) = e
        .rsplit_once("(os error ")
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(n, _)| n)
        .filter(|n| (1..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return format!("os_error_{n}");
    }
    if e.starts_with('`') {
        return "bad_argument".into();
    }
    "error".into()
}

/// The log line of a failed tool call: the tool's name when it is one of
/// [`tools`] (a client may send any text as a name, ARCH-001), else
/// `unknown_tool`, and [`error_code`] of its error.
pub(crate) fn failure_line(name: &str, e: &str) -> String {
    let known = tools()
        .as_array()
        .is_some_and(|t| t.iter().any(|t| t["name"].as_str() == Some(name)));
    let name = if known { name } else { "unknown_tool" };
    format!("tool {name} failed: {}", error_code(e))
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
                        // The tool's name and a code only: what it was given
                        // may be the user's.
                        tectora_core::applog::line("WARN", &failure_line(name, &e));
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

/// Serves MCP in the folder `store` (`--dir`), whatever the settings say.
pub fn run_stdio(store: Store) -> io::Result<()> {
    if worker::run_if_worker() {
        return Ok(());
    }
    serve(Server::new(store))
}

/// Serves MCP in the jobs folder of the settings and follows it when the
/// user changes it, as the app does (ARCH-001, 2026-12-13 r1): how Connect
/// AI starts the server.
pub fn run_stdio_from_settings() -> io::Result<()> {
    if worker::run_if_worker() {
        return Ok(());
    }
    serve(Server::from_settings()?)
}

fn serve(mut server: Server) -> io::Result<()> {
    tectora_core::applog::init("mcp");
    tectora_core::applog::install_panic_hook();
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

#[cfg(test)]
mod tests {
    use super::error_code;

    /// Bug report #2 (2026-12-05): errors that begin with a path were all
    /// logged as `error`; the log now names the reason, never the path.
    #[test]
    fn the_log_names_why_a_tool_failed_without_the_path() {
        assert_eq!(error_code("too_many: 9 parts"), "too_many");
        let asked = "C:\\Users\\x\\a.pdf is outside the jobs folder and the drawings inbox, so Tectora now asks the user to allow it. Tell the user";
        assert_eq!(error_code(asked), "asked_user");
        assert_eq!(
            error_code("C:\\x\\a.pdf: not a readable PDF file"),
            "not_pdf"
        );
        assert_eq!(
            error_code("C:\\x\\a.pdf: Přístup byl odepřen. (os error 5)"),
            "os_error_5"
        );
        assert_eq!(
            error_code("`page` must be a whole number from 0"),
            "bad_argument"
        );
        assert_eq!(error_code("C:\\x\\a.pdf: something else"), "error");
        for e in [asked, "C:\\x\\a.pdf: (os error 5)"] {
            assert!(!error_code(e).contains("Users") && !error_code(e).contains("a.pdf"));
        }
    }
}
