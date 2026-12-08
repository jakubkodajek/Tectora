//! The checker agent Connect AI installs next to the MCP entry (plan
//! `target/work/auto-check/plan.md`, decision 1, acceptance criteria 8, 9
//! and 10): one source rendered for Claude and Antigravity (Markdown with
//! YAML frontmatter) and Codex (TOML), a marker with a hash of the file's
//! own content, four states, and an install that never writes over a file
//! Tectora did not write.
//!
//! This file uses the new public API and does not compile before it exists
//! (its own file, so every other test keeps compiling). Assumed API, in
//! `tectora_core::assistants::agents` (`crates/tectora-core/src/assistants/agents.rs`,
//! body in `assistants/checker.md`):
//!
//! ```ignore
//! pub const NAME: &str = "tectora-roof-checker";
//! pub const DESCRIPTION: &str;            // one constant for the three files
//! pub const BODY: &str;                   // include_str!("checker.md")
//! pub const MAX_AGENT_BYTES: u64 = 64 * 1024;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
//! #[serde(rename_all = "snake_case")]
//! pub enum AgentState { Missing, Current, Outdated, Foreign, Unreadable }
//! pub fn render(a: Assistant) -> String;
//! pub fn state(a: Assistant, file: &Path) -> AgentState;
//! /// Writes `render(a)` when the file is missing or outdated (creating the
//! /// folder, through a link to where it leads): Added, Updated; current or
//! /// foreign: Unchanged, nothing written.
//! pub fn install(a: Assistant, file: &Path) -> Result<ConnectChange, ConnectError>;
//! /// The agent file of `a` for the home and variables `var` gives; None
//! /// when the app is not installed (as `config_files_with`).
//! pub fn agent_file_with(a: Assistant, var: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf>;
//! ```
//!
//! and on `Assistant`, beside `connect` and `info` (which read the real
//! environment):
//!
//! ```ignore
//! pub fn connect_with(self, command: &ServerCommand, var: &dyn Fn(&str) -> Option<PathBuf>)
//!     -> Result<ConnectChange, ConnectError>;
//! pub fn info_with(self, command: &ServerCommand, var: &dyn Fn(&str) -> Option<PathBuf>)
//!     -> AssistantInfo;   // gains `checker: Option<CheckerInfo { state, file }>`
//! ```
//!
//! Marker: `tectora-managed:<16 lower-case hex>`, the FNV-1a 64 of the
//! file's text with the marker line (and its line break) left out; the
//! last line `<!-- tectora-managed:… -->` in Markdown, the first line
//! `# tectora-managed:…` in TOML.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tectora_core::assistants::agents::{
    self, AgentState, BODY, DESCRIPTION, MAX_AGENT_BYTES, NAME,
};
use tectora_core::assistants::{Assistant, ConnectChange, ConnectError, ServerCommand};

const MARKER: &str = "tectora-managed:";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tectora-checker-agent-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The text without its marker line, and the marker's hex.
fn split_marker(text: &str) -> (String, String) {
    let mut rest = String::new();
    let mut hex = None;
    for line in text.split_inclusive('\n') {
        if let Some(at) = line.find(MARKER) {
            assert!(hex.is_none(), "two marker lines:\n{text}");
            hex = Some(
                line[at + MARKER.len()..]
                    .chars()
                    .take_while(char::is_ascii_hexdigit)
                    .collect::<String>(),
            );
        } else {
            rest.push_str(line);
        }
    }
    (rest, hex.unwrap_or_else(|| panic!("no marker:\n{text}")))
}

/// `text` with its marker set to the hash of the rest (a managed file of
/// another Tectora version).
fn remarked(text: &str) -> String {
    let (rest, hex) = split_marker(text);
    text.replace(
        &format!("{MARKER}{hex}"),
        &format!("{MARKER}{:016x}", fnv(rest.as_bytes())),
    )
}

/// The frontmatter (without its `---` lines) and the rest of a Markdown
/// agent file.
fn frontmatter(text: &str) -> (String, String) {
    let rest = text
        .strip_prefix("---\n")
        .unwrap_or_else(|| panic!("`---` is not line 1:\n{text}"));
    let (front, body) = rest
        .split_once("\n---\n")
        .unwrap_or_else(|| panic!("no closing `---`:\n{text}"));
    (front.to_string(), body.to_string())
}

fn field<'a>(front: &'a str, key: &str) -> Option<&'a str> {
    front
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{key}:")))
        .map(str::trim)
}

const MARKDOWN: [Assistant; 2] = [Assistant::ClaudeDesktop, Assistant::Antigravity];

// ------------------------------------------------------------------ AC 8

#[test]
fn the_markdown_agent_files_start_with_frontmatter_and_end_with_the_marker() {
    for a in MARKDOWN {
        let text = agents::render(a);
        let (front, body) = frontmatter(&text);
        assert_eq!(field(&front, "name"), Some(NAME), "{a:?}");
        assert_eq!(NAME, "tectora-roof-checker");
        // A double-quoted string: JSON string encoding, valid YAML.
        let d = field(&front, "description").expect("a description");
        assert_eq!(
            serde_json::from_str::<String>(d).expect("a quoted string"),
            DESCRIPTION,
            "{a:?}"
        );
        // The subagent inherits the session's tools: a tools list that does
        // not resolve would stop it from launching (Claude) or hang it
        // (Antigravity).
        assert!(field(&front, "tools").is_none(), "{a:?}:\n{front}");
        let last = text.trim_end().lines().last().unwrap();
        assert!(
            last.starts_with(&format!("<!-- {MARKER}")) && last.ends_with("-->"),
            "{a:?}: the last line is `{last}`"
        );
        // The body is the one source.
        let (rest, _) = split_marker(&body);
        assert_eq!(rest.trim(), BODY.trim(), "{a:?}");
    }
    // Claude: name and description only (plus what Claude knows); no
    // mcpServers, no model.
    let (front, _) = frontmatter(&agents::render(Assistant::ClaudeDesktop));
    for key in ["mcpServers", "model"] {
        assert!(field(&front, key).is_none(), "Claude: {key}:\n{front}");
    }
    // Antigravity: the parent invokes only a subagent marked so.
    let (front, _) = frontmatter(&agents::render(Assistant::Antigravity));
    assert_eq!(field(&front, "subagent"), Some("true"), "{front}");
    // fix-r2 A1 (ARCH-001): Antigravity documents no deny list (`tools` is
    // an allow list whose misspelled name may hang the subagent): nothing.
    assert!(field(&front, "disallowedTools").is_none(), "{front}");
}

/// fix-r2 A1 (ARCH-001): the checker reads untrusted drawings, so Claude's
/// file takes away the tools it never needs (shell, file writes, web,
/// other agents). The MCP tools and Read stay: it is a deny list, not a
/// `tools` list that could fail to resolve.
#[test]
fn the_claude_checker_is_denied_the_shell_file_writes_the_web_and_other_agents() {
    let (front, _) = frontmatter(&agents::render(Assistant::ClaudeDesktop));
    assert_eq!(
        field(&front, "disallowedTools"),
        Some("Bash, PowerShell, Edit, Write, NotebookEdit, WebFetch, WebSearch, Agent"),
        "{front}"
    );
    let denied: Vec<&str> = field(&front, "disallowedTools")
        .unwrap()
        .split(", ")
        .collect();
    for kept in ["Read", "Glob", "Grep"] {
        assert!(!denied.contains(&kept), "{kept} is denied: {front}");
    }
    assert!(
        !denied.iter().any(|d| d.starts_with("mcp")),
        "an MCP tool is denied: {front}"
    );
    // One line in the frontmatter, before the closing `---`.
    assert_eq!(front.matches("disallowedTools").count(), 1, "{front}");
}

/// fix-r2 A1: a file the previous rendering wrote (no deny list for
/// Claude, no `[features]` for Codex) is Tectora's untouched file of
/// another version: `outdated`, and Connect replaces it. Antigravity's
/// rendering did not change, so its file stays `current`.
#[test]
fn a_checker_file_without_the_tool_limits_is_outdated_and_connect_updates_it() {
    let dir = scratch("tool-limits");
    for a in Assistant::ALL {
        let now = agents::render(a);
        let before = match a {
            Assistant::ClaudeDesktop => remarked(&now.replacen(
                "disallowedTools: Bash, PowerShell, Edit, Write, NotebookEdit, WebFetch, WebSearch, Agent\n",
                "",
                1,
            )),
            Assistant::Codex => {
                remarked(&now.replacen("\n[features]\nshell_tool = false\n", "", 1))
            }
            Assistant::Antigravity => now.clone(),
        };
        let file = dir.join(format!("{a:?}"));
        fs::write(&file, &before).unwrap();
        if a == Assistant::Antigravity {
            assert_eq!(agents::state(a, &file), AgentState::Current, "{a:?}");
            assert_eq!(agents::install(a, &file).unwrap(), ConnectChange::Unchanged);
            continue;
        }
        assert_ne!(before, now, "{a:?}: the limits are not in the file");
        assert_eq!(agents::state(a, &file), AgentState::Outdated, "{a:?}");
        assert_eq!(agents::install(a, &file).unwrap(), ConnectChange::Updated);
        assert_eq!(fs::read_to_string(&file).unwrap(), now, "{a:?}");
        assert_eq!(agents::state(a, &file), AgentState::Current, "{a:?}");
    }
}

#[test]
fn the_codex_agent_file_is_toml_with_exactly_its_three_keys_and_the_marker_first() {
    let text = agents::render(Assistant::Codex);
    let first = text.lines().next().unwrap();
    assert!(
        first.starts_with(&format!("# {MARKER}")),
        "the first line is `{first}`"
    );
    let doc: toml_edit::DocumentMut = text.parse().expect("TOML");
    let keys: Vec<&str> = doc.iter().map(|(k, _)| k).collect();
    // fix-r2 A1 (ARCH-001): plus `features.shell_tool = false`, the one
    // capability key Codex documents for a custom agent (no shell for a
    // checker that reads untrusted drawings).
    assert_eq!(
        keys,
        ["name", "description", "developer_instructions", "features"],
        "{text}"
    );
    let features = doc["features"].as_table().expect("a [features] table");
    let feature_keys: Vec<&str> = features.iter().map(|(k, _)| k).collect();
    assert_eq!(feature_keys, ["shell_tool"], "{text}");
    assert_eq!(features["shell_tool"].as_bool(), Some(false), "{text}");
    assert_eq!(doc["name"].as_str(), Some(NAME));
    assert_eq!(doc["description"].as_str(), Some(DESCRIPTION));
    assert_eq!(
        doc["developer_instructions"].as_str().map(str::trim),
        Some(BODY.trim())
    );
}

#[test]
fn every_rendered_agent_file_carries_the_hash_of_its_own_content() {
    for a in Assistant::ALL {
        let text = agents::render(a);
        let (rest, hex) = split_marker(&text);
        assert_eq!(hex.len(), 16, "{a:?}: {hex}");
        assert!(
            hex.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        );
        assert_eq!(hex, format!("{:016x}", fnv(rest.as_bytes())), "{a:?}");
        // Rendering is stable.
        assert_eq!(agents::render(a), text, "{a:?}");
    }
}

#[test]
fn the_agent_files_name_no_reference_program_and_no_write_tool() {
    // What the AI client reads: name, description and body. The check tools
    // are the only write tools it may name; `tectora_guide` and `get_check`
    // read.
    let allowed = [
        "start_check",
        "report_finding",
        "finish_check",
        "cancel_check",
        "get_check",
        "tectora_guide",
    ];
    let verbs = [
        "get_",
        "list_",
        "delete_",
        "create_",
        "update_",
        "add_",
        "remove_",
        "revert_",
        "export_",
        "import_",
        "show_",
        "place_",
        "transform_",
        "duplicate_",
        "restore_",
        "view_",
        "measure_",
        "trace_",
        "set_",
        "start_",
        "finish_",
        "report_",
        "cancel_",
        "tectora_",
        "store_",
        "attach_",
        "edit_",
        "clear_",
        "face_",
        "roof_",
    ];
    for a in Assistant::ALL {
        let text = agents::render(a);
        let lower = text.to_lowercase();
        for word in ["dacad", "coin gmbh"] {
            assert!(!lower.contains(word), "{a:?} names `{word}`");
        }
        for (i, quoted) in text.split('`').enumerate() {
            let word = quoted.trim();
            let is_name = i % 2 == 1
                && !word.is_empty()
                && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            if is_name && verbs.iter().any(|v| word.starts_with(v)) {
                assert!(allowed.contains(&word), "{a:?} names the tool `{word}`");
            }
        }
    }
    assert!(!DESCRIPTION.to_lowercase().contains("dacad"));
    assert!(DESCRIPTION.contains("job id"), "{DESCRIPTION}");
}

// ------------------------------------------------------------------ AC 9

// fix-r1 F2 (ERR-002): a file Tectora cannot read as its own text (not
// UTF-8, over the size cap, a folder) is `unreadable`, apart from a
// readable file the user wrote or edited (`foreign`); both are kept.
#[test]
fn the_agent_state_is_missing_current_outdated_or_foreign() {
    let dir = scratch("states");
    for a in Assistant::ALL {
        let ext = if a == Assistant::Codex { "toml" } else { "md" };
        let file = dir.join(format!("{a:?}.{ext}"));
        let current = agents::render(a);
        assert_eq!(agents::state(a, &file), AgentState::Missing, "{a:?}");
        fs::write(&file, &current).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Current, "{a:?}");
        // An untouched file of another Tectora version: its marker matches
        // its own content.
        let older = remarked(&current.replacen("Tectora", "Tectora 0.12", 1));
        assert_ne!(older, current);
        fs::write(&file, &older).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Outdated, "{a:?}");
        // Edited by the user since: the marker no longer matches.
        let edited = current.replacen("Tectora", "Tectora (mine)", 1);
        fs::write(&file, &edited).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Foreign, "{a:?} edited");
        // No marker at all.
        let (bare, _) = split_marker(&current);
        fs::write(&file, &bare).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Foreign, "{a:?} bare");
        // A copy with Windows line breaks is another text.
        fs::write(&file, current.replace('\n', "\r\n")).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Foreign, "{a:?} CRLF");
        // Not UTF-8.
        let mut bytes = current.clone().into_bytes();
        bytes.extend([0xff, 0xfe]);
        fs::write(&file, &bytes).unwrap();
        assert_eq!(
            agents::state(a, &file),
            AgentState::Unreadable,
            "{a:?} bytes"
        );
        // Over the size cap, even with a matching marker.
        let big = remarked(&current.replacen(
            "Tectora",
            &format!("Tectora{}", " ".repeat(MAX_AGENT_BYTES as usize)),
            1,
        ));
        fs::write(&file, &big).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Unreadable, "{a:?} big");
        // A folder at the path.
        fs::remove_file(&file).unwrap();
        fs::create_dir_all(&file).unwrap();
        assert_eq!(
            agents::state(a, &file),
            AgentState::Unreadable,
            "{a:?} folder"
        );
        fs::remove_dir_all(&file).unwrap();
    }
    let s: Vec<Value> = [
        AgentState::Missing,
        AgentState::Current,
        AgentState::Outdated,
        AgentState::Foreign,
    ]
    .iter()
    .map(|s| serde_json::to_value(s).unwrap())
    .collect();
    assert_eq!(
        s,
        [
            json!("missing"),
            json!("current"),
            json!("outdated"),
            json!("foreign")
        ]
    );
}

/// fix-r1 F2 (ERR-002): `unreadable` has its own word, and install
/// leaves such a file as it is (no error, nothing written).
#[test]
fn an_unreadable_agent_file_is_its_own_state_and_never_written_over() {
    assert_eq!(
        serde_json::to_value(AgentState::Unreadable).unwrap(),
        json!("unreadable")
    );
    let dir = scratch("unreadable");
    for a in Assistant::ALL {
        let file = dir.join(format!("{a:?}"));
        let mut bytes = agents::render(a).into_bytes();
        bytes.extend([0xff, 0xfe]);
        fs::write(&file, &bytes).unwrap();
        assert_eq!(agents::state(a, &file), AgentState::Unreadable, "{a:?}");
        let r = agents::install(a, &file);
        assert!(matches!(r, Ok(ConnectChange::Unchanged)), "{a:?}: {r:?}");
        assert_eq!(fs::read(&file).unwrap(), bytes, "{a:?}");
        let folder = dir.join(format!("{a:?}-folder"));
        fs::create_dir_all(folder.join("inside")).unwrap();
        assert_eq!(agents::state(a, &folder), AgentState::Unreadable, "{a:?}");
        assert!(matches!(
            agents::install(a, &folder),
            Ok(ConnectChange::Unchanged)
        ));
        assert!(folder.join("inside").is_dir(), "{a:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_nowhere_at_the_agent_path_is_unreadable_and_kept() {
    use std::os::unix::fs::symlink;
    let dir = scratch("dangling");
    let link = dir.join("tectora-roof-checker.md");
    symlink(dir.join("gone").join("x.md"), &link).unwrap();
    let a = Assistant::ClaudeDesktop;
    assert_eq!(agents::state(a, &link), AgentState::Unreadable);
    assert!(matches!(
        agents::install(a, &link),
        Ok(ConnectChange::Unchanged)
    ));
    assert!(!dir.join("gone").exists());
}

#[test]
fn install_writes_a_missing_or_outdated_file_with_its_folder_and_nothing_else() {
    for a in Assistant::ALL {
        let dir = scratch(&format!("install-{a:?}"));
        let file = dir
            .join("deep")
            .join("agents")
            .join("tectora-roof-checker.x");
        assert_eq!(agents::install(a, &file).unwrap(), ConnectChange::Added);
        assert_eq!(fs::read_to_string(&file).unwrap(), agents::render(a));
        assert_eq!(agents::state(a, &file), AgentState::Current);
        let before = fs::read(&file).unwrap();
        assert_eq!(agents::install(a, &file).unwrap(), ConnectChange::Unchanged);
        assert_eq!(fs::read(&file).unwrap(), before, "{a:?}: rewritten");
        let older = remarked(&agents::render(a).replacen("Tectora", "Tectora 0.12", 1));
        fs::write(&file, &older).unwrap();
        assert_eq!(agents::install(a, &file).unwrap(), ConnectChange::Updated);
        assert_eq!(agents::state(a, &file), AgentState::Current, "{a:?}");
        // No temporary file is left beside it.
        let left: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 1, "{a:?}: {left:?}");
    }
}

#[test]
fn install_never_writes_over_the_users_own_file() {
    let dir = scratch("foreign");
    for a in Assistant::ALL {
        let file = dir.join(format!("{a:?}"));
        for text in [
            "---\nname: tectora-roof-checker\ndescription: mine\n---\nMy own checker.\n"
                .to_string(),
            agents::render(a).replacen("Tectora", "Tectora (mine)", 1),
        ] {
            fs::write(&file, &text).unwrap();
            assert_eq!(agents::state(a, &file), AgentState::Foreign);
            let r = agents::install(a, &file);
            assert!(
                matches!(r, Ok(ConnectChange::Unchanged)),
                "{a:?}: a foreign file is not an error: {r:?}"
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), text, "{a:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn install_through_a_link_keeps_the_link() {
    use std::os::unix::fs::symlink;
    let dir = scratch("link");
    let dotfiles = dir.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let a = Assistant::ClaudeDesktop;
    let (real, link) = (
        dotfiles.join("tectora-roof-checker.md"),
        dir.join("agents").join("tectora-roof-checker.md"),
    );
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    fs::write(
        &real,
        remarked(&agents::render(a).replacen("Tectora", "Tectora 0.12", 1)),
    )
    .unwrap();
    symlink(&real, &link).unwrap();
    assert_eq!(agents::state(a, &link), AgentState::Outdated);
    assert_eq!(agents::install(a, &link).unwrap(), ConnectChange::Updated);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), agents::render(a));
}

#[test]
fn an_agent_folder_that_cannot_be_made_is_reported_with_its_path() {
    let dir = scratch("blocked");
    // A file where the `agents` folder should be.
    fs::write(dir.join("agents"), "not a folder").unwrap();
    let file = dir.join("agents").join("tectora-roof-checker.md");
    match agents::install(Assistant::ClaudeDesktop, &file) {
        Err(e @ ConnectError::Io { .. }) => {
            assert_eq!(e.code(), "ai_config_io");
            assert!(e.to_string().contains("agents"), "{e}");
        }
        other => panic!("expected an I/O error, got {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(dir.join("agents")).unwrap(),
        "not a folder"
    );
}

#[cfg(unix)]
#[test]
fn an_unwritable_agent_folder_is_reported_and_nothing_is_changed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("readonly");
    let agents_dir = dir.join("agents");
    fs::create_dir_all(&agents_dir).unwrap();
    fs::set_permissions(&agents_dir, fs::Permissions::from_mode(0o500)).unwrap();
    // Root writes anyway: then there is nothing to test here.
    let probe = agents_dir.join(".probe");
    if fs::write(&probe, "x").is_ok() {
        let _ = fs::remove_file(&probe);
        fs::set_permissions(&agents_dir, fs::Permissions::from_mode(0o700)).unwrap();
        eprintln!("skipped: this user writes into a read-only folder");
        return;
    }
    let file = agents_dir.join("tectora-roof-checker.md");
    let r = agents::install(Assistant::ClaudeDesktop, &file);
    fs::set_permissions(&agents_dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(r, Err(ConnectError::Io { .. })), "{r:?}");
    assert!(!file.exists());
}

// --------------------------------------------------------------- paths

/// A home with a space and diacritics, as on a Czech Windows or macOS.
fn home(name: &str) -> PathBuf {
    let h = scratch(name).join("Jan Novák");
    fs::create_dir_all(&h).unwrap();
    h
}

/// The variables of a user with home `home` (macOS `HOME`, Windows
/// `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`), `CODEX_HOME` when given.
/// The home variable this platform does not use names a decoy folder
/// (fix-r1 T5), so a path built from the wrong one fails the tests.
fn vars(home: &Path, codex_home: Option<&Path>) -> impl Fn(&str) -> Option<PathBuf> {
    let (home, codex_home) = (home.to_path_buf(), codex_home.map(Path::to_path_buf));
    let (real, decoy) = if cfg!(windows) {
        ("USERPROFILE", "HOME")
    } else {
        ("HOME", "USERPROFILE")
    };
    let wrong = home.parent().unwrap_or(&home).join("wrong home");
    move |name| match name {
        n if n == real => Some(home.clone()),
        n if n == decoy => Some(wrong.clone()),
        "APPDATA" => Some(home.join("AppData").join("Roaming")),
        "LOCALAPPDATA" => Some(home.join("AppData").join("Local")),
        "CODEX_HOME" => codex_home.clone(),
        _ => None,
    }
}

/// Makes Claude Desktop's folder where this platform's build looks for it.
fn install_claude(home: &Path) {
    for folder in [
        home.join("Library")
            .join("Application Support")
            .join("Claude"),
        home.join(".config").join("Claude"),
        home.join("AppData").join("Roaming").join("Claude"),
    ] {
        fs::create_dir_all(folder).unwrap();
    }
}

#[test]
fn each_agent_file_is_in_its_apps_agent_folder_under_the_users_home() {
    let h = home("paths");
    let var = vars(&h, None);
    for a in Assistant::ALL {
        assert_eq!(
            agents::agent_file_with(a, &var),
            None,
            "{a:?} is not installed"
        );
    }
    install_claude(&h);
    fs::create_dir_all(h.join(".codex")).unwrap();
    fs::create_dir_all(h.join(".gemini")).unwrap();
    assert_eq!(
        agents::agent_file_with(Assistant::ClaudeDesktop, &var),
        Some(
            h.join(".claude")
                .join("agents")
                .join("tectora-roof-checker.md")
        )
    );
    assert_eq!(
        agents::agent_file_with(Assistant::Codex, &var),
        Some(
            h.join(".codex")
                .join("agents")
                .join("tectora-roof-checker.toml")
        )
    );
    assert_eq!(
        agents::agent_file_with(Assistant::Antigravity, &var),
        Some(
            h.join(".gemini")
                .join("config")
                .join("agents")
                .join("tectora-roof-checker.md")
        )
    );
}

#[test]
fn codex_home_moves_the_codex_agent_file() {
    let h = home("codex-home");
    let codex_home = h.join("elsewhere").join("codex");
    fs::create_dir_all(&codex_home).unwrap();
    let var = vars(&h, Some(&codex_home));
    assert_eq!(
        agents::agent_file_with(Assistant::Codex, &var),
        Some(codex_home.join("agents").join("tectora-roof-checker.toml"))
    );
}

// ----------------------------------------------------------------- AC 10

#[test]
fn connecting_writes_the_entry_and_the_checker_and_the_list_shows_it() {
    let h = home("connect");
    fs::create_dir_all(h.join(".codex")).unwrap();
    let var = vars(&h, None);
    let cmd = ServerCommand::new(Path::new(
        "/Applications/Tectora.app/Contents/MacOS/tectora-app",
    ));
    let agent = h
        .join(".codex")
        .join("agents")
        .join("tectora-roof-checker.toml");
    let info = serde_json::to_value(Assistant::Codex.info_with(&cmd, &var)).unwrap();
    assert_eq!(info["state"], "not_connected", "{info:#}");
    assert_eq!(info["checker"]["state"], "missing", "{info:#}");
    assert_eq!(
        info["checker"]["file"],
        agent.display().to_string(),
        "{info:#}"
    );
    assert_eq!(
        Assistant::Codex.connect_with(&cmd, &var).unwrap().change,
        ConnectChange::Added
    );
    assert!(
        fs::read_to_string(h.join(".codex").join("config.toml"))
            .unwrap()
            .contains("[mcp_servers.tectora]")
    );
    assert_eq!(
        fs::read_to_string(&agent).unwrap(),
        agents::render(Assistant::Codex)
    );
    let info = serde_json::to_value(Assistant::Codex.info_with(&cmd, &var)).unwrap();
    assert_eq!(info["state"], "connected", "{info:#}");
    assert_eq!(info["checker"]["state"], "current", "{info:#}");
    // An app that is not installed lists no checker.
    let info = serde_json::to_value(Assistant::Antigravity.info_with(&cmd, &var)).unwrap();
    assert_eq!(info["state"], "not_installed", "{info:#}");
    assert!(info.get("checker").is_none_or(Value::is_null), "{info:#}");
}

#[test]
fn connecting_keeps_the_users_own_checker_and_is_no_error() {
    let h = home("connect-foreign");
    fs::create_dir_all(h.join(".gemini").join("config").join("agents")).unwrap();
    let agent = h
        .join(".gemini")
        .join("config")
        .join("agents")
        .join("tectora-roof-checker.md");
    let mine = "---\nname: tectora-roof-checker\ndescription: my own\n---\nMine.\n";
    fs::write(&agent, mine).unwrap();
    let var = vars(&h, None);
    let cmd = ServerCommand::new(Path::new("C:/Program Files/Tectora/tectora-app.exe"));
    let connected = Assistant::Antigravity.connect_with(&cmd, &var).unwrap();
    // fix-r2 A7 (TEST-004): the new entry is the change; the kept file
    // neither hides it nor is a problem.
    assert_eq!(connected.change, ConnectChange::Added);
    assert!(connected.checker_problem.is_none());
    assert_eq!(fs::read_to_string(&agent).unwrap(), mine);
    let again = Assistant::Antigravity.connect_with(&cmd, &var).unwrap();
    assert_eq!(again.change, ConnectChange::Unchanged);
    assert_eq!(fs::read_to_string(&agent).unwrap(), mine);
    let info = serde_json::to_value(Assistant::Antigravity.info_with(&cmd, &var)).unwrap();
    assert_eq!(info["state"], "connected", "{info:#}");
    assert_eq!(info["checker"]["state"], "foreign", "{info:#}");
}

/// fix-r1 F1 (ERR-001): the entry's change is the success, the checker's
/// write failure is reported beside it with its own code and the agent
/// file's path (lesson 2026-12-05: a sidecar never fails the user's act).
#[test]
fn an_agent_file_that_cannot_be_written_is_reported_beside_the_written_entry() {
    let h = home("connect-io");
    fs::create_dir_all(h.join(".codex")).unwrap();
    // A file where the `agents` folder should be.
    fs::write(h.join(".codex").join("agents"), "not a folder").unwrap();
    let var = vars(&h, None);
    let cmd = ServerCommand::new(Path::new("/opt/tectora/tectora-app"));
    let done = Assistant::Codex.connect_with(&cmd, &var).unwrap();
    assert_eq!(done.change, ConnectChange::Added, "{done:?}");
    let e = done
        .checker_problem
        .as_ref()
        .expect("the checker's failure");
    assert_eq!(e.code, "ai_agent_io", "{e:?}");
    assert!(e.detail.contains("agents"), "{e:?}");
    let agent = h
        .join(".codex")
        .join("agents")
        .join("tectora-roof-checker.toml");
    assert_eq!(e.file, agent.display().to_string(), "{e:?}");
    let v = serde_json::to_value(&done).unwrap();
    assert_eq!(v["change"], "added", "{v:#}");
    assert_eq!(v["checker_problem"]["code"], "ai_agent_io", "{v:#}");
    // The entry came first and stays.
    let info = serde_json::to_value(Assistant::Codex.info_with(&cmd, &var)).unwrap();
    assert_eq!(info["state"], "connected", "{info:#}");
    // A second press reports the same failure again (not a silent loop),
    // and the entry is unchanged.
    let again = Assistant::Codex.connect_with(&cmd, &var).unwrap();
    assert_eq!(again.change, ConnectChange::Unchanged, "{again:?}");
    assert_eq!(
        again.checker_problem.as_ref().map(|p| p.code),
        Some("ai_agent_io")
    );
}

/// fix-r1 F1: a connect without a checker problem says so in its answer.
#[test]
fn a_connect_whose_checker_was_written_has_no_checker_problem() {
    let h = home("connect-ok");
    fs::create_dir_all(h.join(".codex")).unwrap();
    let var = vars(&h, None);
    let cmd = ServerCommand::new(Path::new("/opt/tectora/tectora-app"));
    let done = Assistant::Codex.connect_with(&cmd, &var).unwrap();
    assert!(done.checker_problem.is_none(), "{done:?}");
    let v = serde_json::to_value(&done).unwrap();
    assert!(v.get("checker_problem").is_none_or(Value::is_null), "{v:#}");
}

/// fix-r1 T4 (TEST-004): the upgrade path of every existing user: the
/// entry is already there, the checker is missing or outdated; Connect
/// installs it (Added, then Updated), then changes nothing (Unchanged,
/// the bytes as they were).
#[test]
fn reconnecting_an_app_already_connected_installs_a_missing_or_outdated_checker() {
    let h = home("reconnect");
    fs::create_dir_all(h.join(".codex")).unwrap();
    let var = vars(&h, None);
    let cmd = ServerCommand::new(Path::new("/opt/tectora/tectora-app"));
    let agent = h
        .join(".codex")
        .join("agents")
        .join("tectora-roof-checker.toml");
    let a = Assistant::Codex;
    assert_eq!(
        a.connect_with(&cmd, &var).unwrap().change,
        ConnectChange::Added
    );
    let config = fs::read(h.join(".codex").join("config.toml")).unwrap();
    // The checker is gone, the entry stays: Connect puts the checker back.
    fs::remove_file(&agent).unwrap();
    let info = serde_json::to_value(a.info_with(&cmd, &var)).unwrap();
    assert_eq!(info["state"], "connected", "{info:#}");
    assert_eq!(info["checker"]["state"], "missing", "{info:#}");
    let done = a.connect_with(&cmd, &var).unwrap();
    assert_eq!(done.change, ConnectChange::Added, "{done:?}");
    assert!(done.checker_problem.is_none(), "{done:?}");
    assert_eq!(fs::read_to_string(&agent).unwrap(), agents::render(a));
    // An untouched file of another Tectora version: updated.
    fs::write(
        &agent,
        remarked(&agents::render(a).replacen("Tectora", "Tectora 0.12", 1)),
    )
    .unwrap();
    assert_eq!(agents::state(a, &agent), AgentState::Outdated);
    let done = a.connect_with(&cmd, &var).unwrap();
    assert_eq!(done.change, ConnectChange::Updated, "{done:?}");
    assert_eq!(fs::read_to_string(&agent).unwrap(), agents::render(a));
    // All in place: nothing changes.
    let before = fs::read(&agent).unwrap();
    let done = a.connect_with(&cmd, &var).unwrap();
    assert_eq!(done.change, ConnectChange::Unchanged, "{done:?}");
    assert_eq!(fs::read(&agent).unwrap(), before);
    assert_eq!(
        fs::read(h.join(".codex").join("config.toml")).unwrap(),
        config
    );
}

/// fix-r1 T6 (TEST-006): a write that fails inside an existing agent
/// folder, on every platform and also as root: a folder stands at the
/// temporary name the writer uses. The failure names that path, no agent
/// file is left and the folder's listing is as it was.
#[test]
fn a_write_that_fails_inside_the_agent_folder_is_reported_and_leaves_nothing() {
    let dir = scratch("tmp-blocked");
    let agents_dir = dir.join("agents");
    let tmp = agents_dir.join(format!(
        ".tectora-roof-checker.md.tectora-{}.tmp",
        std::process::id()
    ));
    fs::create_dir_all(tmp.join("inside")).unwrap();
    let listing = || {
        let mut l: Vec<_> = fs::read_dir(&agents_dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        l.sort();
        l
    };
    let before = listing();
    let file = agents_dir.join("tectora-roof-checker.md");
    match agents::install(Assistant::ClaudeDesktop, &file) {
        Err(e @ ConnectError::Io { .. }) => {
            assert!(e.to_string().contains(".tmp"), "{e}");
        }
        other => panic!("expected an I/O error, got {other:?}"),
    }
    assert!(!file.exists());
    assert_eq!(listing(), before);
    assert!(tmp.join("inside").is_dir());
}
