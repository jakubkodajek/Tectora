//! The checker agent Connect AI installs beside the MCP entry (ADR 0012):
//! one source ([`BODY`], `checker.md`, with [`NAME`] and [`DESCRIPTION`])
//! rendered at run time for each AI app's agent folder:
//!
//! - Claude (the Code tab of Claude Desktop): Markdown with YAML
//!   frontmatter in `~/.claude/agents/` ("Create custom subagents",
//!   https://code.claude.com/docs/en/sub-agents). No `tools`: the subagent
//!   inherits the session's MCP tools, and a list that does not resolve
//!   would stop it from launching. `disallowedTools` ([`CLAUDE_DENIED`])
//!   takes away what a checker of untrusted drawings never needs (shell,
//!   file writes, web, other agents); the MCP tools and Read stay.
//! - Antigravity: the same Markdown with `subagent: true` (the parent only
//!   invokes subagents marked so) in `~/.gemini/config/agents/`
//!   (https://antigravity.google/docs/subagents). No `tools`: a misspelled
//!   tool name may hang the subagent, and there is no documented deny list
//!   (ADR 0012, risks).
//! - Codex: a TOML role file in `<CODEX_HOME or ~/.codex>/agents/` with
//!   exactly `name`, `description`, `developer_instructions` and
//!   `features.shell_tool = false`, the one capability key Codex documents
//!   for a custom agent (Codex reads role files with unknown keys refused).
//!   File edits and the web are not limited there (ADR 0012, risks).
//!
//! Every file carries a marker `tectora-managed:<16 hex>`, the FNV-1a 64 of
//! the file's text without the marker line (the last line in Markdown, the
//! first in TOML). It tells Tectora's own untouched file from one the user
//! wrote or edited ([`AgentState::Foreign`]); neither that nor a file
//! Tectora cannot read as text ([`AgentState::Unreadable`]) is ever
//! written over.
//!
//! The files in those folders are untrusted: read with a size cap
//! ([`MAX_AGENT_BYTES`]), as text only.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{Assistant, ConnectChange, ConnectError, linked_file, write_keeping_mode};

/// The agent's name, the same in every app (and its file name).
pub const NAME: &str = "tectora-roof-checker";
/// What the app's planner reads to decide when to start the agent.
pub const DESCRIPTION: &str = "Checks one roof job in the Tectora app against its drawings with a fresh context, right after it was built. Use it when the Tectora guide or the tectora-roof skill asks for the check of a job; the prompt names the job id.";
/// The agent's instructions: a thin launcher; the checker's rules are the
/// guide's brief that `start_check` returns.
pub const BODY: &str = include_str!("checker.md");
/// The tools Claude's checker is denied (`disallowedTools`): it reads
/// untrusted drawings and only calls Tectora's tools (fix-r2 A1,
/// ARCH-001).
pub const CLAUDE_DENIED: &str =
    "Bash, PowerShell, Edit, Write, NotebookEdit, WebFetch, WebSearch, Agent";
/// Largest agent file Tectora reads; a larger one is the user's.
pub const MAX_AGENT_BYTES: u64 = 64 * 1024;

const MARKER: &str = "tectora-managed:";

/// How an app's checker agent file stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    /// No file.
    Missing,
    /// The file this Tectora writes.
    Current,
    /// An untouched file of another Tectora version: replaced on connect.
    Outdated,
    /// A readable text file Tectora did not write, or one the user edited
    /// since (no marker, or the marker no longer matches): never written
    /// over.
    Foreign,
    /// Something at the path Tectora cannot read as an agent file: not a
    /// file (a folder, a link to nowhere), not UTF-8 text, over
    /// [`MAX_AGENT_BYTES`], or the system refused to read it. Never
    /// written over.
    Unreadable,
}

/// The checker agent of an app as the Connect dialog lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckerInfo {
    pub state: AgentState,
    pub file: String,
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The Markdown frontmatter of `a`'s file.
fn frontmatter(a: Assistant) -> String {
    let description =
        serde_json::to_string(DESCRIPTION).expect("a string serializes as a JSON string");
    let mut out = format!("---\nname: {NAME}\ndescription: {description}\n");
    match a {
        Assistant::Antigravity => out.push_str("subagent: true\n"),
        Assistant::ClaudeDesktop => {
            out.push_str(&format!("disallowedTools: {CLAUDE_DENIED}\n"));
        }
        Assistant::Codex => {}
    }
    out.push_str("---\n");
    out
}

/// The agent file of `a`, marker included.
pub fn render(a: Assistant) -> String {
    let body = BODY.trim();
    match a {
        Assistant::ClaudeDesktop | Assistant::Antigravity => {
            let rest = format!("{}\n{body}\n\n", frontmatter(a));
            format!("{rest}<!-- {MARKER}{:016x} -->\n", fnv(rest.as_bytes()))
        }
        Assistant::Codex => {
            let mut doc = toml_edit::DocumentMut::new();
            doc["name"] = toml_edit::value(NAME);
            doc["description"] = toml_edit::value(DESCRIPTION);
            doc["developer_instructions"] = toml_edit::value(format!("{body}\n"));
            let mut features = toml_edit::Table::new();
            features["shell_tool"] = toml_edit::value(false);
            doc["features"] = toml_edit::Item::Table(features);
            let rest = doc.to_string();
            format!("# {MARKER}{:016x}\n{rest}", fnv(rest.as_bytes()))
        }
    }
}

/// The hex of a marker line `line` in the shape of `a`'s files, if it is
/// one.
fn marker_in(a: Assistant, line: &str) -> Option<&str> {
    let line = line.strip_suffix('\n')?;
    let hex = match a {
        Assistant::Codex => line.strip_prefix("# ")?.strip_prefix(MARKER)?,
        _ => line
            .strip_prefix("<!-- ")?
            .strip_suffix(" -->")?
            .strip_prefix(MARKER)?,
    };
    (hex.len() == 16 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then_some(hex)
}

/// Whether `text` carries a marker, in its place for `a`, whose hash is that
/// of the rest of the text: a file Tectora wrote and nobody changed since.
fn untouched(a: Assistant, text: &str) -> bool {
    let (marker, rest) = match a {
        Assistant::Codex => match text.split_once('\n') {
            Some((first, rest)) => (format!("{first}\n"), rest.to_string()),
            None => return false,
        },
        _ => {
            let Some(body) = text.strip_suffix('\n') else {
                return false;
            };
            let at = body.rfind('\n').map_or(0, |i| i + 1);
            (text[at..].to_string(), text[..at].to_string())
        }
    };
    if rest.contains(MARKER) {
        return false;
    }
    marker_in(a, &marker).is_some_and(|hex| hex == format!("{:016x}", fnv(rest.as_bytes())))
}

/// The text of the agent file `file`: `Ok(None)` when it is not there,
/// `Err` when it is not a readable text file within [`MAX_AGENT_BYTES`].
fn read_agent(file: &Path) -> Result<Option<String>, ()> {
    // Nothing at the path (or its folder is not one): missing, so connecting
    // tries to write it and reports why it cannot.
    if fs::symlink_metadata(file).is_err() {
        return Ok(None);
    }
    // Something is there: a link to nowhere or a file that cannot be read
    // is still the user's.
    let meta = fs::metadata(file).map_err(|_| ())?;
    if !meta.is_file() || meta.len() > MAX_AGENT_BYTES {
        return Err(());
    }
    let mut bytes = Vec::new();
    fs::File::open(file)
        .and_then(|f| f.take(MAX_AGENT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| ())?;
    if bytes.len() as u64 > MAX_AGENT_BYTES {
        return Err(());
    }
    String::from_utf8(bytes).map(Some).map_err(|_| ())
}

/// How `a`'s agent file at `file` stands.
pub fn state(a: Assistant, file: &Path) -> AgentState {
    match read_agent(file) {
        Ok(None) => AgentState::Missing,
        Ok(Some(text)) if text == render(a) => AgentState::Current,
        Ok(Some(text)) if untouched(a, &text) => AgentState::Outdated,
        Ok(Some(_)) => AgentState::Foreign,
        Err(()) => AgentState::Unreadable,
    }
}

/// Writes `a`'s agent file at `file` when it is missing (`Added`) or
/// outdated (`Updated`), making its folder; a current, a foreign or an
/// unreadable file is left as it is (`Unchanged`, not an error). Through a link, the file the
/// link leads to is written, so the link stays.
pub fn install(a: Assistant, file: &Path) -> Result<ConnectChange, ConnectError> {
    let change = match state(a, file) {
        AgentState::Missing => ConnectChange::Added,
        AgentState::Outdated => ConnectChange::Updated,
        AgentState::Current | AgentState::Foreign | AgentState::Unreadable => {
            return Ok(ConnectChange::Unchanged);
        }
    };
    write_keeping_mode(&linked_file(file), &render(a))?;
    Ok(change)
}

/// The agent file of `a` for the home and variables `var` gives; `None`
/// when the app is not installed (its configuration files are not found).
pub fn agent_file_with(a: Assistant, var: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if a.config_files_with(var).is_empty() {
        return None;
    }
    let home = || var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match a {
        Assistant::ClaudeDesktop => Some(
            home()?
                .join(".claude")
                .join("agents")
                .join(format!("{NAME}.md")),
        ),
        Assistant::Antigravity => Some(
            home()?
                .join(".gemini")
                .join("config")
                .join("agents")
                .join(format!("{NAME}.md")),
        ),
        Assistant::Codex => Some(
            var("CODEX_HOME")
                .or_else(|| home().map(|h| h.join(".codex")))?
                .join("agents")
                .join(format!("{NAME}.toml")),
        ),
    }
}

/// The checker of `a` as the Connect dialog lists it; `None` when the app
/// is not installed.
pub fn info_with(a: Assistant, var: &dyn Fn(&str) -> Option<PathBuf>) -> Option<CheckerInfo> {
    agent_file_with(a, var).map(|file| CheckerInfo {
        state: state(a, &file),
        file: file.display().to_string(),
    })
}
