//! The browser preview's bridge (`examples/ui_bridge.rs`) must answer every
//! Tauri command of the desktop app (`app/src-tauri/src/lib.rs`) under the
//! same name and read the same arguments, and the UI may only call commands
//! the app has: the end-to-end tests drive the UI through the bridge, so a
//! command missing there, renamed or reading another argument would pass
//! every E2E run and fail in the shipped app (TEST-008). The app crate needs
//! WebKitGTK and is not built in the Linux CI container, so this reads the
//! sources.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(rel: &str) -> String {
    let p = Path::new(ROOT).join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Commands of the bridge that exist only as stubs there: they need the
/// operating system (open a file or folder, install an update, the file the
/// app was started with), so the bridge answers without reading arguments.
const PREVIEW_STUBS: &[&str] = &[
    "open_attachment",
    "open_folder",
    "show_bug_report",
    "update_install",
    "take_pending_open",
    "startup_warnings",
];

/// The command names in `tauri::generate_handler![...]`, without module paths.
fn tauri_commands(lib: &str) -> Vec<String> {
    let start = lib
        .find("generate_handler![")
        .expect("generate_handler! in lib.rs")
        + 18;
    let end = start + lib[start..].find(']').expect("end of generate_handler!");
    lib[start..end]
        .split(',')
        .map(|s| s.trim().rsplit("::").next().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The parameters of `fn name(...)` that come from the UI (not the app's
/// state or handle), in the camelCase the UI sends them as.
fn ui_params(src: &str, name: &str) -> Vec<String> {
    let at = [format!("fn {name}("), format!("fn {name}<")]
        .iter()
        .find_map(|p| src.find(p.as_str()))
        .unwrap_or_else(|| panic!("fn {name} not found"));
    let open = at + src[at..].find('(').unwrap() + 1;
    let mut depth = 1;
    let mut close = open;
    for (i, ch) in src[open..].char_indices() {
        match ch {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' if depth > 1 => depth -= 1,
            ')' => {
                close = open + i;
                break;
            }
            _ => {}
        }
    }
    // Split at top-level commas.
    let mut params = Vec::new();
    let (mut depth, mut cur) = (0, String::new());
    for ch in src[open..close].chars() {
        match ch {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                params.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    params.push(cur);
    params
        .iter()
        .filter_map(|p| {
            let (name, ty) = p.split_once(':')?;
            let ty = ty.trim();
            if ty.contains("State<") || ty.contains("AppHandle") || ty.contains("Window") {
                return None;
            }
            Some(camel(name.trim().trim_start_matches("mut ").trim()))
        })
        .collect()
}

fn camel(s: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for ch in s.chars() {
        if ch == '_' {
            up = true;
        } else if up {
            out.extend(ch.to_uppercase());
            up = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// The bridge's match arms by command name: the text of every arm that
/// names it (a command can be answered in more than one function).
fn bridge_arms(src: &str) -> BTreeMap<String, String> {
    let lines: Vec<&str> = src.lines().collect();
    let names_of = |line: &str| -> Option<Vec<String>> {
        let t = line.trim();
        let (head, _) = t.split_once("=>")?;
        let names: Option<Vec<String>> = head
            .split('|')
            .map(|n| {
                let n = n.trim();
                let inner = n.strip_prefix('"')?.strip_suffix('"')?;
                inner
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_')
                    .then(|| inner.to_string())
            })
            .collect();
        names.filter(|n| !n.is_empty())
    };
    let starts: Vec<(usize, Vec<String>)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| names_of(l).map(|n| (i, n)))
        .collect();
    let mut arms: BTreeMap<String, String> = BTreeMap::new();
    for (k, (i, names)) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(lines.len(), |s| s.0);
        // An arm ends at the next arm or where its match ends.
        let body: String = lines[*i..end]
            .iter()
            .take_while(|l| !l.trim_start().starts_with("_ =>"))
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        // Arguments read before the `match` of the enclosing function (e.g.
        // `store_command` reads `id` once) count for each of its arms.
        let prologue: String = lines[..*i]
            .iter()
            .rposition(|l| l.trim_start().starts_with("fn ") || l.contains(" fn "))
            .map(|f| {
                let m = (f..*i).find(|&j| lines[j].contains("match ")).unwrap_or(*i);
                lines[f..m].join("\n")
            })
            .unwrap_or_default();
        for n in names {
            let arm = arms.entry(n.clone()).or_default();
            arm.push_str(&prologue);
            arm.push_str(&body);
        }
    }
    arms
}

fn ui_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("app/src").flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if name != "dev" {
                ui_sources(&p, out);
            }
        } else if (name.ends_with(".ts") || name.ends_with(".svelte"))
            && !name.ends_with(".test.ts")
        {
            out.push(p);
        }
    }
}

/// Command names the UI passes to `invoke`.
fn invoked(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find("invoke") {
        rest = &rest[i + 6..];
        // invoke("name" or invoke<T>("name"
        let Some(open) = rest.find("(\"") else { break };
        let between = &rest[..open];
        let generic = between.starts_with('<') && between.ends_with('>') && !between.contains('\n');
        if !(between.is_empty() || generic) {
            continue;
        }
        let name: String = rest[open + 2..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '_')
            .collect();
        if rest[open + 2 + name.len()..].starts_with('"') && !name.is_empty() {
            out.push(name);
        }
    }
    out
}

#[test]
fn the_bridge_answers_every_tauri_command_with_the_same_arguments() {
    let lib = read("app/src-tauri/src/lib.rs");
    let updates = read("app/src-tauri/src/updates.rs");
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let commands = tauri_commands(&lib);
    assert!(commands.len() > 30, "{commands:?}");
    let arms = bridge_arms(&bridge);

    let missing: Vec<&String> = commands.iter().filter(|c| !arms.contains_key(*c)).collect();
    assert!(
        missing.is_empty(),
        "Tauri commands the bridge does not answer: {missing:?}"
    );
    let tauri: BTreeSet<&String> = commands.iter().collect();
    let extra: Vec<&String> = arms.keys().filter(|c| !tauri.contains(c)).collect();
    assert!(
        extra.is_empty(),
        "bridge commands the app does not have: {extra:?}"
    );

    let mut wrong = Vec::new();
    for c in &commands {
        if PREVIEW_STUBS.contains(&c.as_str()) {
            continue;
        }
        let src = if lib.contains(&format!("fn {c}(")) {
            &lib
        } else {
            &updates
        };
        let arm = &arms[c];
        for p in ui_params(src, c) {
            let read = arm.contains(&format!("\"{p}\"")) || arm.contains(&format!("{p}()"));
            if !read {
                wrong.push(format!("{c}: argument {p}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "arguments of Tauri commands the bridge does not read: {wrong:?}"
    );
}

#[test]
fn the_ui_calls_only_commands_the_app_has() {
    let commands: BTreeSet<String> = tauri_commands(&read("app/src-tauri/src/lib.rs"))
        .into_iter()
        .collect();
    let mut files = Vec::new();
    ui_sources(&Path::new(ROOT).join("app/src"), &mut files);
    let mut calls = BTreeSet::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        for name in invoked(&src) {
            calls.insert((name, f.display().to_string()));
        }
    }
    assert!(
        calls.iter().any(|(n, _)| n == "calc"),
        "found no invoke(\"calc\") in app/src"
    );
    let unknown: Vec<_> = calls
        .iter()
        .filter(|(n, _)| !commands.contains(n))
        .collect();
    assert!(
        unknown.is_empty(),
        "the UI invokes commands the app does not register: {unknown:?}"
    );
}

#[test]
fn the_parser_reads_parameters() {
    let src = "fn a(state: State<AppState>, id: String, ts_ms: u64, job: Option<tectora_core::JobInfo>) -> X {}";
    assert_eq!(ui_params(src, "a"), vec!["id", "tsMs", "job"]);
    assert_eq!(
        invoked("invoke<Project>(\"load_project\", { id })"),
        vec!["load_project"]
    );
    assert_eq!(invoked("await invoke(\"calc\", { project })"), vec!["calc"]);
}

/// Audit 2026-11-24 HUNT-1903: no app command (and no command of the
/// preview's bridge) calculates a roof outside the work bound: every
/// calculation goes through `tectora_core::commands` (bounded with
/// `work::calculate`), a store call that bounds its own figures
/// (`review_status`, `refresh_result`), or a `work::calculate` closure. A
/// direct call of the kernel would keep the app's command busy for minutes
/// on a job too complex to calculate.
#[test]
fn no_app_command_calculates_a_roof_outside_the_work_bound() {
    let direct = [
        "generate_project(",
        "host_roof(",
        "snapshot::take(",
        "take_checked(",
        "change_in_figures(",
        "breakdown::breakdown(",
        "report::calc_of(",
        // Placing by distances calculates the bare roof (HUNT-2001): only
        // through `commands::item_placement` / `commands::place_item`.
        "position::place(",
        "position::placement(",
        "position::placements(",
        "bare_roof(",
        // The write checks calculate the bare roof (ERR-003): an app
        // command goes through `commands::check_write` / `check_windows`.
        "edit::check_write(",
        "edit::check_object_write(",
        "edit::check_windows(",
        "edit::check_windows_write(",
        "check_objects_write(",
    ];
    let mut bad = Vec::new();
    for file in [
        "app/src-tauri/src/lib.rs",
        "crates/tectora-core/examples/ui_bridge.rs",
    ] {
        let src = read(file);
        let lines: Vec<&str> = src.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let t = l.trim_start();
            if t.starts_with("//") {
                continue;
            }
            for what in direct {
                if !l.contains(what) || l.contains(&format!("fn {what}")) {
                    continue;
                }
                let bounded = lines[i.saturating_sub(8)..=i]
                    .iter()
                    .any(|l| l.contains("work::calculate("));
                if !bounded {
                    bad.push(format!("{file}:{}: {t}", i + 1));
                }
            }
        }
        // The scan reads the commands: the review read is one of them.
        assert!(src.contains("review_status"), "{file}: no review_status");
    }
    // The commands themselves run the write checks inside the bound.
    let src = read("crates/tectora-core/src/commands.rs");
    let code: Vec<&str> = src
        .lines()
        .take_while(|l| l.trim() != "#[cfg(test)]")
        .collect();
    let mut seen = 0;
    for (i, l) in code.iter().enumerate() {
        if l.trim_start().starts_with("//") {
            continue;
        }
        // `check_write` itself is the bounded wrapper (its callers, such as
        // `check_write_restoring`, need no bound of their own).
        for what in [
            "check_object_write(",
            "check_objects_write(",
            "check_windows(",
            "check_windows_write(",
        ] {
            if !l.contains(what) || l.contains(&format!("fn {what}")) {
                continue;
            }
            seen += 1;
            let bounded = code[i.saturating_sub(8)..=i]
                .iter()
                .any(|l| l.contains("work::calculate(") || l.contains("calculating("));
            if !bounded {
                bad.push(format!("commands.rs:{}: {}", i + 1, l.trim_start()));
            }
        }
    }
    assert!(
        seen >= 2,
        "the scan found {seen} write checks in commands.rs"
    );
    assert!(
        bad.is_empty(),
        "roof calculations outside the bound:\n{}",
        bad.join("\n")
    );
}

// ---- bug reports go through the relay (plan-delivery D11, ADR 0008) ----

const REPORT_COMMANDS: [&str; 7] = [
    "create_bug_report",
    "bug_report_name",
    "show_bug_report",
    "bug_report_outbox",
    "send_bug_reports",
    "save_queued_bug_report",
    "discard_bug_report",
];

#[test]
fn the_report_commands_are_in_the_app_and_answered_by_the_bridge() {
    let lib = read("app/src-tauri/src/lib.rs");
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let commands = tauri_commands(&lib);
    let arms = bridge_arms(&bridge);
    for c in REPORT_COMMANDS {
        assert!(
            commands.iter().any(|x| x == c),
            "{c} is not in generate_handler!"
        );
        assert!(arms.contains_key(c), "the bridge does not answer {c}");
        assert!(lib.contains(&format!("fn {c}(")), "no fn {c}");
    }
}

#[test]
fn the_report_commands_that_use_the_network_or_the_disk_run_off_the_main_thread() {
    let lib = read("app/src-tauri/src/lib.rs");
    for c in [
        "create_bug_report",
        "bug_report_outbox",
        "send_bug_reports",
        "save_queued_bug_report",
        "discard_bug_report",
    ] {
        let at = lib
            .find(&format!("fn {c}("))
            .unwrap_or_else(|| panic!("no fn {c}"));
        let before: Vec<&str> = lib[..at].lines().rev().take(3).collect();
        assert!(
            before
                .iter()
                .any(|l| l.contains("#[tauri::command(async)]")),
            "{c} must be #[tauri::command(async)], saw {before:?}"
        );
    }
}

#[test]
fn the_reports_folder_is_gone_from_the_app_and_the_bridge() {
    let lib = read("app/src-tauri/src/lib.rs");
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let at = lib.find("fn open_folder(").expect("fn open_folder");
    let body = &lib[at..at + lib[at..].find("\n}\n").expect("end of open_folder")];
    assert!(
        !body.contains("\"reports\""),
        "open_folder still accepts \"reports\""
    );
    for (name, src) in [("lib.rs", &lib), ("ui_bridge.rs", &bridge)] {
        assert!(
            !src.contains("reports_dir"),
            "{name} still mentions reports_dir"
        );
        assert!(!src.contains("ensure_library_reports"), "{name}");
    }
}

// ---- fix round 2 (target/work/bug-report/fix-r2.md) ----

/// The text of `fn name` up to the closing brace at column 0 (or the next
/// item); the sources are read, not compiled (WebKitGTK).
fn fn_text(src: &str, name: &str) -> String {
    let at = src
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no fn {name}"));
    let rest = &src[at..];
    let end = rest.find("\n}\n").map_or(rest.len(), |e| e + 3);
    rest[..end].to_string()
}

/// `text` without its comments: whole `//` lines and a trailing ` // …`, so
/// a scan that asks for code is never met by a word in a comment (TEST-007
/// of review 2026-12-12). For the scans that require code; the scans that
/// forbid text keep reading the comments too.
fn code_only(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .map(|l| l.find(" // ").map_or(l, |i| &l[..i]))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn code_only_drops_comments_and_keeps_code() {
    let t =
        "a();\n    // reports::locked_pass(&state.drain_lock\nb(); // c()\nlet u = \"https://x\";";
    let c = code_only(t);
    assert!(!c.contains("locked_pass") && !c.contains("c()"), "{c}");
    assert!(
        c.contains("a();") && c.contains("b();") && c.contains("https://x"),
        "{c}"
    );
}

/// ERR-002: Send in the dialog and Send now never wait behind the
/// background drain: `try_lock`, and the report is queued as waiting.
/// Round 22 (ERR-2101): the dialog's Send no longer sends at all - it queues
/// the report and wakes the drain - so it must not touch the drain lock
/// (stricter than the `try_lock` it was held to before); Send now keeps
/// `try_lock`.
#[test]
fn sending_a_report_never_blocks_behind_the_background_drain() {
    let lib = read("app/src-tauri/src/lib.rs");
    let create = fn_text(&lib, "create_bug_report");
    assert!(
        !create.contains("drain_lock"),
        "create_bug_report takes the drain lock"
    );
    assert!(
        !create.contains("send_confirmed") && !create.contains("reports::drain"),
        "create_bug_report sends while the dialog waits"
    );
    assert!(
        create.contains("drain_wake"),
        "create_bug_report does not wake the background drain"
    );
    let send = fn_text(&lib, "send_bug_reports");
    assert!(
        send.contains("try_lock"),
        "send_bug_reports must use try_lock on the drain lock"
    );
    assert!(
        !send.contains("drain_lock.lock()"),
        "send_bug_reports waits for the drain lock with a blocking lock()"
    );
}

/// ERR-007: the background drain survives a poisoned lock and a panic in one
/// pass, and a thread that cannot start is logged.
#[test]
fn the_background_drain_survives_a_poisoned_lock_a_panic_and_a_failed_spawn() {
    let lib = read("app/src-tauri/src/lib.rs");
    let body = fn_text(&lib, "start_report_drain");
    let code = code_only(&body);
    // The pass runs under `reports::drain_pass`, whose `locked_pass` takes a
    // poisoned lock over (run with a really poisoned mutex in tectora-mcp,
    // `the_background_pass_retries_soon_when_the_drain_lock_is_busy`): the
    // call with the drain lock, not a word in a comment (TEST-007).
    assert!(
        code.contains("Poisoned")
            || code.contains("into_inner")
            || (code.contains("tectora_mcp::reports::drain_pass(")
                && code.contains("&state.drain_lock,")),
        "a poisoned drain lock ends the thread's work for good"
    );
    assert!(
        body.contains("catch_unwind"),
        "a panic in one pass ends the thread"
    );
    assert!(
        !body.contains("let _ = std::thread::Builder"),
        "a spawn failure is dropped without a log line"
    );
    assert!(
        body.contains("applog"),
        "nothing is logged by the drain thread"
    );
}

/// BUG-2 of the send review (target/work/bug-report-verify/core.md): the
/// drain thread runs its pass through `reports::locked_pass` and waits what
/// it returns (a short retry when Send now holds the lock), never a fixed
/// minute after a skipped pass. BUG-1 / BUG-3: the app and the bridge
/// announce the start of an upload (`report-outbox`) and pass on the count
/// of reports a run did not reach (`not_started`).
#[test]
fn the_drain_retries_soon_behind_send_now_and_uploads_are_announced() {
    let lib = read("app/src-tauri/src/lib.rs");
    let body = fn_text(&lib, "start_report_drain");
    let code = code_only(&body);
    // TEST-001 of review 2026-12-12: the loop (waiting what each pass
    // returns) and the pass are `reports::drain_loop` / `drain_pass`, run by
    // tectora-mcp's tests; the thread only wires them and waits nowhere
    // itself.
    assert!(
        code.contains("tectora_mcp::reports::drain_loop(\n                &wake,"),
        "the drain thread does not run reports::drain_loop on its wake channel"
    );
    assert!(
        code.contains("tectora_mcp::reports::drain_pass("),
        "the drain thread does not run reports::drain_pass"
    );
    for own in [
        "recv_timeout",
        "thread::sleep",
        "wait(",
        "loop {",
        "DRAIN_EVERY",
    ] {
        assert!(
            !code.contains(own),
            "the drain thread waits by itself ({own}), not what the pass returned"
        );
    }
    assert!(
        !body.contains("wait(std::time::Duration::from_secs(60))"),
        "the drain thread waits a fixed minute after every pass, also a skipped one"
    );
    assert!(
        code.contains("let announce = |_: &str| push_outbox(&app);")
            && code.contains("Some(&announce),"),
        "the drain thread does not announce the start of an upload"
    );
    assert!(
        code.contains("app.emit(\"report-outbox\", counts)"),
        "the drain thread does not tell the counts"
    );
    let send = fn_text(&lib, "send_bug_reports");
    let send_code = code_only(&send);
    assert!(
        send.contains("reports::send_confirmed_announced(")
            && send.contains("reports::drain_announced("),
        "Send now does not announce the start of an upload"
    );
    // TEST-002: both runs of Send now announce through push_outbox.
    assert!(
        send_code.contains("let announce = |_: &str| push_outbox(&app);")
            && send_code.matches("Some(&announce),").count() == 2,
        "Send now does not announce the start of every upload"
    );
    assert!(
        send.contains("not_started"),
        "send_bug_reports drops the count of reports it did not reach"
    );
    // TEST-002: one answer for the app, the bridge and the MCP tool, which
    // carries not_started / not_tried (tests/outbox.rs
    // `the_send_answer_carries_not_started_only_when_some_were_left`).
    assert!(
        send_code.contains("Ok(tectora_core::outbox::send_answer(&result))"),
        "send_bug_reports answers without outbox::send_answer"
    );
    // ARCH-001: what Send now left for the background goes within seconds.
    assert!(
        send_code.contains("if result.not_started > 0 {") && send_code.contains(".drain_wake"),
        "Send now does not wake the drain for the reports it left"
    );
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let arms = bridge_arms(&bridge);
    let arm = arms
        .get("send_bug_reports")
        .expect("the bridge answers send_bug_reports");
    assert!(arm.contains("not_started"), "the bridge drops not_started");
    assert!(
        code_only(arm).contains("outbox::send_answer(&r)"),
        "the bridge answers without outbox::send_answer"
    );
    let mcp = read("crates/tectora-mcp/src/tools/reports.rs");
    assert!(
        code_only(&fn_text(&mcp, "send_bug_reports")).contains("outbox::send_answer(&r)"),
        "the MCP tool answers without outbox::send_answer"
    );
    // Review fix79 note 3: the counts pushed to the UI never come from a
    // failed read of the outbox (zeros would hide the waiting reports).
    let push = code_only(&fn_text(&lib, "push_outbox"));
    assert!(
        push.contains("state.outbox.try_counts()") && !push.contains("outbox.counts()"),
        "push_outbox tells zero counts from an unreadable outbox"
    );
    // ERR-003: the list's answer carries the sent log (the proof of a send).
    assert!(
        code_only(&fn_text(&lib, "bug_report_outbox")).contains("state.outbox.queue_view("),
        "the app's list answer has no sent log"
    );
    let outbox_arm = arms
        .get("bug_report_outbox")
        .expect("the bridge answers bug_report_outbox");
    assert!(
        code_only(outbox_arm).contains(".queue_view("),
        "the bridge's list answer has no sent log"
    );
    assert!(
        fn_text(&bridge, "send_reports").contains("OUTBOX_PASS"),
        "the bridge does not announce the start of an upload"
    );
}

/// ERR-001 / UI-003: `failed` reaches the UI as `failed`, in the app and in
/// the preview bridge, never as `waiting`.
#[test]
fn a_failed_report_is_reported_as_failed_by_the_app_and_the_bridge() {
    let lib = read("app/src-tauri/src/lib.rs");
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let app = fn_text(&lib, "create_bug_report");
    assert!(
        app.contains("\"failed\"")
            || lib.contains("fn result_state")
                && fn_text(&lib, "result_state").contains("\"failed\""),
        "create_bug_report maps `failed` to something else"
    );
    assert!(
        fn_text(&bridge, "report_state").contains("\"failed\""),
        "the bridge's report_state maps `failed` to `waiting`"
    );
}

/// ARCH-002: the preview and the end-to-end run never use the user's own
/// outbox (their reports would be `local` there and could be sent later).
#[test]
fn the_preview_bridge_and_the_e2e_use_a_scratch_config_folder() {
    let preview = read("app/scripts/preview.mjs");
    assert!(
        preview.contains("TECTORA_CONFIG_DIR"),
        "preview.mjs does not set a scratch TECTORA_CONFIG_DIR for the bridge"
    );
    let serve = read("app/e2e/serve.mjs");
    assert!(serve.contains("TECTORA_CONFIG_DIR"));
}

// ---- the roof check (plan roof-check, AC 10) -----------------------------

/// The app's `roof_check` command is registered, runs off the main thread
/// (`#[tauri::command(async)]`), takes the job `id` and the editor's
/// `project`, and the preview's bridge answers it reading both; the UI
/// calls it.
#[test]
fn the_roof_check_command_is_in_the_app_the_bridge_and_the_ui() {
    let lib = read("app/src-tauri/src/lib.rs");
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    assert!(
        tauri_commands(&lib).iter().any(|c| c == "roof_check"),
        "roof_check is not in generate_handler!"
    );
    assert!(
        lib.contains("#[tauri::command(async)]\nfn roof_check("),
        "roof_check must be #[tauri::command(async)]"
    );
    assert_eq!(ui_params(&lib, "roof_check"), vec!["id", "project"]);
    let arms = bridge_arms(&bridge);
    let arm = arms
        .get("roof_check")
        .expect("the bridge answers roof_check");
    for p in ["id", "project"] {
        assert!(arm.contains(&format!("\"{p}\"")), "the bridge reads {p}");
    }
    let mut files = Vec::new();
    ui_sources(&Path::new(ROOT).join("app/src"), &mut files);
    let called = files.iter().any(|f| {
        invoked(&std::fs::read_to_string(f).unwrap())
            .iter()
            .any(|n| n == "roof_check")
    });
    assert!(called, "the UI invokes roof_check");
}

// ---- the findings panel (plan check-session, PR B, AC 14) -----------------

/// The five commands of the findings panel and the UI arguments each reads
/// (plan design 7): `decision` is `"confirmed"`, `"dismissed"` or null
/// (Undo); `confirmed` a bool.
const CHECK_COMMANDS: [(&str, &[&str]); 5] = [
    ("check_status", &["id"]),
    ("decide_finding", &["id", "finding", "decision"]),
    ("confirm_unsure", &["id", "reading", "confirmed"]),
    ("end_check", &["id"]),
    ("allow_fix_round", &["id"]),
];

/// AC 14: each command is registered in the app with its arguments, the
/// preview's bridge answers it reading the same ones, and the UI calls it.
#[test]
fn the_check_panel_commands_are_in_the_app_the_bridge_and_the_ui() {
    let lib = read("app/src-tauri/src/lib.rs");
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let commands = tauri_commands(&lib);
    let arms = bridge_arms(&bridge);
    let mut files = Vec::new();
    ui_sources(&Path::new(ROOT).join("app/src"), &mut files);
    let called: BTreeSet<String> = files
        .iter()
        .flat_map(|f| invoked(&std::fs::read_to_string(f).unwrap()))
        .collect();
    for (c, params) in CHECK_COMMANDS {
        assert!(
            commands.iter().any(|x| x == c),
            "{c} is not in generate_handler!"
        );
        assert!(lib.contains(&format!("fn {c}(")), "no fn {c} in lib.rs");
        assert_eq!(ui_params(&lib, c), params.to_vec(), "{c}'s arguments");
        let arm = arms
            .get(c)
            .unwrap_or_else(|| panic!("the bridge does not answer {c}"));
        for p in params {
            assert!(
                arm.contains(&format!("\"{p}\"")),
                "the bridge's {c} reads {p}"
            );
        }
        assert!(called.contains(c), "the UI never invokes {c}");
    }
}

/// `check_status` loads the job to resolve the findings' targets: off the
/// window's main thread, like the other reads that load a job.
#[test]
fn check_status_runs_off_the_main_thread() {
    let lib = read("app/src-tauri/src/lib.rs");
    assert!(
        lib.contains("#[tauri::command(async)]\nfn check_status("),
        "check_status must be #[tauri::command(async)]"
    );
}

/// fix-b1 TEST-008: every command of the findings panel runs off the
/// window's main thread, as its neighbours do: the read loads the job and
/// the four acts wait up to `REFRESH_LOCK_WAIT` for the job's lock.
#[test]
fn the_check_panel_commands_run_off_the_main_thread() {
    let lib = read("app/src-tauri/src/lib.rs");
    for (c, _) in CHECK_COMMANDS {
        assert!(
            lib.contains(&format!("#[tauri::command(async)]\nfn {c}(")),
            "{c} must be #[tauri::command(async)], as accept_changes"
        );
        assert!(
            lib.contains(&format!("            \"{c}\",\n")),
            "{c} is not in slow_commands_run_off_the_main_thread"
        );
    }
}

/// Plan design 7 "Watcher": a change of `.activity/<id>.check.json` emits
/// `check-changed` with the job ids, in the app's watcher and in the
/// bridge's polled events, and the UI listens for it.
#[test]
fn a_changed_check_file_is_announced_as_check_changed() {
    let lib = read("app/src-tauri/src/lib.rs");
    let watcher = fn_text(&lib, "start_watcher");
    assert!(
        watcher.contains("\"check-changed\""),
        "the app's watcher does not emit check-changed"
    );
    assert!(
        watcher.contains(".check.json"),
        "the app's watcher does not look at the check files"
    );
    assert!(
        watcher.contains(".check.notice.json"),
        "the app's watcher does not look at the lasting notices (fix-b1 TEST-008)"
    );
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let events = fn_text(&bridge, "events");
    assert!(
        events.contains("\"check-changed\""),
        "the bridge's events do not announce check-changed"
    );
    let api = read("app/src/lib/api.ts");
    assert!(
        api.contains("\"check-changed\""),
        "api.ts does not listen for check-changed"
    );
}

/// Round 4 ERR-401: the app's folder watcher read a changed settings file
/// with `Settings::load` (the defaults on a damaged file) and switched to
/// the built-in jobs folder without a word. It now asks
/// `Settings::after_file_change`, which keeps the library on a damaged
/// file, and says so (`settings_unreadable` on `app-warning`); the
/// preview's bridge does the same, and the UI listens.
#[test]
fn a_damaged_settings_file_seen_by_the_watcher_keeps_the_library_and_is_said() {
    let lib = read("app/src-tauri/src/lib.rs");
    let watcher = code_only(&fn_text(&lib, "start_watcher"));
    assert!(
        watcher.contains("Settings::after_file_change("),
        "the app's watcher does not read the settings with after_file_change"
    );
    assert!(
        !watcher.contains("Settings::load()"),
        "the app's watcher reads the settings with the defaults on a damaged file"
    );
    assert!(
        watcher.contains("switch_to") && watcher.contains("\"app-warning\""),
        "the app's watcher switches without switch_to or does not say a damaged file"
    );
    assert!(
        code_only(&fn_text(&lib, "get_settings")).contains("Settings::view_in_use("),
        "the app's get_settings does not show the folder in use on a damaged file"
    );
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let events = code_only(&fn_text(&bridge, "events"));
    assert!(
        events.contains("Settings::after_file_change(") && events.contains("\"app-warning\""),
        "the bridge's events do not read the settings as the app does"
    );
    let arms = bridge_arms(&bridge);
    assert!(
        arms["get_settings"].contains("Settings::view_in_use("),
        "the bridge's get_settings does not show the folder in use"
    );
    let api = read("app/src/lib/api.ts");
    assert!(
        api.contains("\"app-warning\""),
        "api.ts does not listen for app-warning"
    );
}

/// Round 4 TEST-402: the user's own save in Settings is the one settings
/// write that may replace a damaged file (round 3 ERR-301); an AI's
/// answer commands and the MCP server must not.
#[test]
fn the_settings_writers_that_may_replace_a_damaged_file_are_the_users_own() {
    let lib = read("app/src-tauri/src/lib.rs");
    assert!(
        code_only(&fn_text(&lib, "update_settings")).contains("Settings::update_over_damaged("),
        "the app's update_settings no longer writes over a damaged file"
    );
    let bridge = read("crates/tectora-core/examples/ui_bridge.rs");
    let arms = bridge_arms(&bridge);
    assert!(
        code_only(&arms["update_settings"]).contains("Settings::update_over_damaged("),
        "the bridge's update_settings no longer writes over a damaged file"
    );
    for cmd in [
        "answer_folder_request",
        "answer_file_request",
        "answer_ai_change",
    ] {
        assert!(
            !fn_text(&lib, cmd).contains("update_over_damaged"),
            "the app's {cmd} writes over a damaged settings file"
        );
        assert!(
            !arms[cmd].contains("update_over_damaged"),
            "the bridge's {cmd} writes over a damaged settings file"
        );
    }
    let mut mcp = Vec::new();
    ui_sources_rs(&Path::new(ROOT).join("crates/tectora-mcp/src"), &mut mcp);
    for f in mcp {
        if f.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(
            !text.contains("update_over_damaged"),
            "{} writes over a damaged settings file",
            f.display()
        );
    }
}

/// The `.rs` files under `dir`.
fn ui_sources_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            ui_sources_rs(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}
