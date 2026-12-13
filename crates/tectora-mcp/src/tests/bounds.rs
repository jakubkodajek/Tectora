//! Audit 2026-11-24 HUNT-1802: every roof calculation of an MCP tool stays
//! within a bound. A tool that snaps to the roof or needs a dormer's host
//! answers within the write's bound on a job too complex to calculate:
//! with a note (the lines saved as given, the items moved without following
//! the roof) or with the "takes too long" error; a refused argument answers
//! at once, before any calculation.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tectora_core::geom::Point2;
use tectora_core::store::{Store, now_ms};

use crate::server::ToolResult;
use crate::{Server, worker};

/// A job of 51 hip roofs stacked on one another (what `transform_part`
/// with 50 copies and no offset makes) with a chimney: within every input
/// limit, far too complex to calculate within a write. The commit timeout
/// is short, so the first calculation gives up at once and every later one
/// sees it still running.
fn heavy() -> (Server, String) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-bound-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    s.commit_timeout = Duration::from_millis(50);
    let mut p = tectora_core::examples::find("hip").unwrap().project();
    let part = p.parts[0].clone();
    for _ in 0..50 {
        p.parts.push(part.clone());
    }
    assert!(p.parts.len() >= Server::HEAVY_PARTS);
    p.chimneys.push(tectora_core::model::Chimney {
        corners: [(2.0, 2.0), (2.6, 2.0), (2.6, 2.6), (2.0, 2.6)]
            .iter()
            .map(|&(x, y)| Point2::new(x, y))
            .collect(),
        height: 9.0,
    });
    p.check_limits().unwrap();
    let id = s.store.save(None, &p).unwrap();
    (s, id)
}

/// The answer of `name` and how long it took.
fn timed(s: &mut Server, name: &str, args: Value) -> (ToolResult, Duration) {
    let t = Instant::now();
    let r = s.call_tool(name, &args);
    (r, t.elapsed())
}

/// Well under the minutes a snap took before; the bound is the commit
/// timeout, the rest is the save of a 51-building job in a debug build.
const QUICK: Duration = Duration::from_secs(20);

#[test]
fn the_snapping_tools_answer_within_the_bound_on_a_job_too_complex_to_calculate() {
    let (mut s, id) = heavy();
    let saved = s.store.load(&id).unwrap();

    // set_manual with a line: saved as given, said.
    let (r, t) = timed(
        &mut s,
        "set_manual",
        json!({ "id": id, "summary": "line", "lines": [{ "a": [0, 0], "b": [12, 0], "code": "T" }] }),
    );
    let r = r.unwrap();
    assert!(t < QUICK, "set_manual took {t:?}");
    assert!(
        r["snap_note"].as_str().unwrap().contains("takes too long"),
        "{r}"
    );
    assert_eq!(s.store.load(&id).unwrap().manual_lines.len(), 1);

    // transform_items move (follow_roof by default): moved as given, said.
    let (r, t) = timed(
        &mut s,
        "transform_items",
        json!({ "id": id, "summary": "move", "items": [{ "kind": "chimney", "index": 0 }], "op": "move", "dx": 0.1, "dy": 0 }),
    );
    let r = r.unwrap();
    assert!(t < QUICK, "transform_items took {t:?}");
    assert!(
        r["follow_roof_note"]
            .as_str()
            .unwrap()
            .contains("takes too long"),
        "{r}"
    );
    let moved = s.store.load(&id).unwrap().chimneys[0].corners[0].x;
    assert!((moved - 2.1).abs() < 1e-9, "{moved}");

    // add_dormer and roof_helper need the roof: the error, nothing saved.
    let before = s.store.load(&id).unwrap();
    for (tool, args) in [
        (
            "add_dormer",
            json!({ "id": id, "summary": "dormer", "kind": "gable", "start": [3, 0] }),
        ),
        (
            "roof_helper",
            json!({ "id": id, "edge": 0, "tool": "point", "target": "pitch" }),
        ),
        // HUNT-2001: placing by distances calculates the bare roof.
        (
            "place_item",
            json!({ "id": id, "summary": "place", "kind": "chimney", "index": 0, "from_eave": 1.0 }),
        ),
    ] {
        let (r, t) = timed(&mut s, tool, args);
        assert!(t < QUICK, "{tool} took {t:?}");
        let e = r.unwrap_err();
        assert!(e.contains("takes too long"), "{tool}: {e}");
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
    let _ = saved;
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn a_refused_argument_answers_before_any_roof_calculation() {
    let (mut s, id) = heavy();
    let before = s.store.load(&id).unwrap();
    for (tool, args, want) in [
        (
            "set_manual",
            json!({ "id": id, "summary": "x", "faces": [{ "points": [[0, 0]] }],
                "lines": [{ "a": [0, 0], "b": [12, 0], "code": "T" }] }),
            "face 0",
        ),
        (
            "set_manual",
            json!({ "id": id, "summary": "x", "lines": [{ "a": [0], "b": [12, 0], "code": "T" }] }),
            "line 0",
        ),
        (
            "add_dormer",
            json!({ "id": id, "summary": "x", "kind": "round", "start": [3, 0], "segments": 1_000_000 }),
            "0 to 30",
        ),
        (
            "roof_helper",
            json!({ "id": id, "edge": 0, "tool": "point", "target": "pitch", "point": [1, 2] }),
            "[x, y, z]",
        ),
        // HUNT-2001: a wrong index or distance before the bare roof.
        (
            "place_item",
            json!({ "id": id, "summary": "x", "kind": "window", "index": 0, "from_eave": 1.0 }),
            "does not exist",
        ),
        (
            "place_item",
            json!({ "id": id, "summary": "x", "kind": "chimney", "index": 0, "from_eave": 1e9 }),
            "out of range",
        ),
        // Review ARCH-001: every item of delete_items before the cascade.
        (
            "delete_items",
            json!({ "id": id, "summary": "x", "items": [{ "kind": "part", "index": 0 }, { "kind": "chimney", "index": 9 }] }),
            "does not exist",
        ),
        (
            "delete_items",
            json!({ "id": id, "summary": "x", "items": [{ "kind": "part", "index": 0 }, { "kind": "shed", "index": 0 }] }),
            "must be one of",
        ),
    ] {
        let (r, t) = timed(&mut s, tool, args);
        let e = r.unwrap_err();
        assert!(e.contains(want), "{tool}: {e}");
        // No calculation was started: the next one is not refused as busy.
        assert!(t < QUICK, "{tool} took {t:?}");
        assert!(
            !s.calc_busy.load(std::sync::atomic::Ordering::SeqCst),
            "{tool} calculated before refusing"
        );
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Every `generate_project(` and `host_roof(` of the MCP server's own code
/// (not its tests) is in [`Server::roof_of`] / [`Server::host_roof_of`], in a
/// `work::calculate` closure, or in a tool that `worker::bounds_whole_call`
/// bounds as a whole (its arm in the dispatch or the handler that arm calls); `roof_trouble` only through `export_ready`, which only
/// such tools call. A new unbounded call fails here.
#[test]
fn every_roof_calculation_of_a_tool_is_bounded() {
    let files = [
        ("lib.rs", include_str!("../lib.rs")),
        ("args.rs", include_str!("../args.rs")),
        ("present.rs", include_str!("../present.rs")),
        ("protocol.rs", include_str!("../protocol.rs")),
        ("server.rs", include_str!("../server.rs")),
        ("tools/mod.rs", include_str!("../tools/mod.rs")),
        ("tools/check.rs", include_str!("../tools/check.rs")),
        ("tools/drawings.rs", include_str!("../tools/drawings.rs")),
        ("tools/files.rs", include_str!("../tools/files.rs")),
        ("tools/helpers.rs", include_str!("../tools/helpers.rs")),
        ("tools/library.rs", include_str!("../tools/library.rs")),
        ("tools/objects.rs", include_str!("../tools/objects.rs")),
        ("tools/reports.rs", include_str!("../tools/reports.rs")),
        ("tools/results.rs", include_str!("../tools/results.rs")),
        ("tools/review.rs", include_str!("../tools/review.rs")),
        ("tools/settings.rs", include_str!("../tools/settings.rs")),
        ("tools/walls.rs", include_str!("../tools/walls.rs")),
        ("worker.rs", include_str!("../worker.rs")),
    ];
    // The code before the file's test modules.
    let code = |src: &'static str| -> Vec<&'static str> {
        let mut out = Vec::new();
        let lines: Vec<&str> = src.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            if lines[i].trim() == "#[cfg(test)]"
                && lines
                    .get(i + 1)
                    .is_some_and(|l| l.trim_start().starts_with("mod "))
            {
                // Skip to the module's closing brace at column 0 (or a `mod x;`).
                if lines[i + 1].trim_end().ends_with(';') {
                    i += 2;
                    continue;
                }
                i += 2;
                while i < lines.len() && lines[i] != "}" {
                    out.push("");
                    i += 1;
                }
                i += 1;
                continue;
            }
            out.push(lines[i]);
            i += 1;
        }
        out
    };
    let fn_of = |lines: &[&str], at: usize| -> String {
        lines[..=at]
            .iter()
            .rev()
            .find_map(|l| {
                let t = l.trim_start();
                let t = t
                    .strip_prefix("pub(crate) ")
                    .or(t.strip_prefix("pub "))
                    .unwrap_or(t);
                t.strip_prefix("fn ")
                    .map(|r| r.split(['(', '<']).next().unwrap_or("").to_string())
            })
            .unwrap_or_default()
    };
    // The tool arm (`"name" =>`) the line is in, when it is in one.
    let arm_of = |lines: &[&str], at: usize| -> Option<String> {
        lines[..=at].iter().rev().take(80).find_map(|l| {
            let t = l.trim_start();
            let rest = t.strip_prefix('"')?;
            let (name, tail) = rest.split_once('"')?;
            (tail.trim_start().starts_with("=>") && !name.contains(' ')).then(|| name.to_string())
        })
    };
    // The tool a method handles: the dispatch (server.rs) calls a tool's
    // handler from its arm, `"name" => self.method(args)`.
    let tool_of = |f: &str| -> Option<String> {
        include_str!("../server.rs").lines().find_map(|l| {
            let rest = l.trim_start().strip_prefix('"')?;
            let (name, tail) = rest.split_once('"')?;
            let call = tail.trim_start().strip_prefix("=>")?.trim_start();
            let method = call.strip_prefix("self.")?.split('(').next()?;
            (method == f && !name.contains(' ')).then(|| name.to_string())
        })
    };
    let mut bad = Vec::new();
    let mut calls = 0;
    for (file, src) in files {
        let lines = code(src);
        for (i, l) in lines.iter().enumerate() {
            let t = l.trim_start();
            if t.starts_with("//") {
                continue;
            }
            for what in [
                "generate_project(",
                "host_roof(",
                "roof_trouble(",
                "export_ready(",
                // The review's figures and a stored result (HUNT-1903).
                "take_checked(",
                "change_in_figures(",
                "review_status(",
                "snapshot::take(",
                // Placing by distances calculates the bare roof (HUNT-2001).
                "position::place(",
                "position::placement(",
                "position::placements(",
                "bare_roof(",
                // The write checks calculate the bare roof (ERR-003).
                "check_object_write(",
                "check_objects_write(",
                "check_windows(",
                "check_windows_write(",
                // The delete cascade and a building's transform read the
                // faces of the objects (review ARCH-001, TEST-007).
                "removed_by_delete(",
                "delete_parts(",
                "window_alongs(",
                "transform_part(",
                // A mirrored window's face (review fix80 MATH-004).
                "transform_items(",
            ] {
                if !l.contains(what)
                    || l.contains(&format!("fn {what}"))
                    // The dispatch calling a tool's handler of that name.
                    || l.contains(&format!("self.{what}"))
                {
                    continue;
                }
                calls += 1;
                let f = fn_of(&lines, i);
                let in_closure = lines[i.saturating_sub(8)..=i]
                    .iter()
                    .any(|l| l.contains("work::calculate("));
                let whole = arm_of(&lines, i).is_some_and(|a| worker::bounds_whole_call(&a))
                    || tool_of(&f).is_some_and(|a| worker::bounds_whole_call(&a));
                let ok = match what {
                    "generate_project(" | "host_roof(" => {
                        matches!(f.as_str(), "roof_of" | "host_roof_of" | "roof_trouble")
                            || in_closure
                            || whole
                    }
                    "roof_trouble(" => f == "export_ready",
                    "position::place("
                    | "position::placement("
                    | "position::placements("
                    | "bare_roof("
                    | "check_object_write("
                    | "check_objects_write("
                    | "check_windows("
                    | "check_windows_write("
                    | "removed_by_delete("
                    | "delete_parts("
                    | "window_alongs("
                    | "transform_part("
                    | "transform_items(" => inside_calculate(&lines, i, what) || whole,
                    // Bounded in the core by work; a heavy job also within
                    // the commit timeout (`Server::bounded`).
                    "take_checked(" | "change_in_figures(" | "review_status("
                    | "snapshot::take(" => {
                        lines[i.saturating_sub(8)..=i]
                            .iter()
                            .any(|l| l.contains(".bounded(") || l.contains("fn roof_of"))
                            || whole
                    }
                    _ => whole,
                };
                if !ok {
                    bad.push(format!("{file}:{} in fn {f}: {}", i + 1, t));
                }
            }
        }
    }
    assert!(
        calls >= 6,
        "the scan found {calls} calls: it no longer reads the code"
    );
    assert!(
        bad.is_empty(),
        "roof calculations outside the bound:\n{}",
        bad.join("\n")
    );
}

/// Whether every call `what` on line `at` lies inside a `work::calculate(`
/// closure: one that opens on the same line before the call and is still
/// open at it, or one that opens at most 40 lines above, in the same
/// function, and is still open at the line. A `//` comment does not count
/// (review fix80 MATH-004: a call before the closure, or chained after it,
/// or the closure in a comment passed the earlier same-line rule).
fn inside_calculate(lines: &[&str], at: usize, what: &str) -> bool {
    let line = lines[at];
    let line = line.find("//").map_or(line, |c| &line[..c]);
    let open = "work::calculate(";
    // Whether the call starting at byte `k` lies inside a closure opened
    // earlier on the line.
    let in_line = |k: usize| {
        let mut from = 0;
        while let Some(c) = line[from..].find(open).map(|c| c + from) {
            if c >= k {
                return false;
            }
            let mut depth = 1i64;
            let mut closed = false;
            for ch in line[c + open.len()..k].chars() {
                match ch {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    closed = true;
                    break;
                }
            }
            if !closed {
                return true;
            }
            from = c + open.len();
        }
        false
    };
    let above = || {
        let mut depth: i64 = 0;
        for j in (at.saturating_sub(40)..at).rev() {
            let l = lines[j];
            depth += l.matches(['{', '(']).count() as i64 - l.matches(['}', ')']).count() as i64;
            if l.contains(open) {
                return depth > 0;
            }
            let t = l.trim_start();
            if t.starts_with("fn ") || t.starts_with("pub fn ") || t.starts_with("pub(crate) fn ") {
                return false;
            }
        }
        false
    };
    let calls: Vec<usize> = line.match_indices(what).map(|(k, _)| k).collect();
    if calls.is_empty() {
        // Only in a comment: nothing is called here.
        return true;
    }
    calls.iter().all(|&k| in_line(k)) || above()
}

/// Review fix80 MATH-004: the scan's closure rule takes a call only inside
/// the closure, not one before it, chained after it or beside a closure in
/// a comment (the review's counter-examples, `tests/scan_port.py`).
#[test]
fn the_scan_takes_a_call_only_inside_the_bounding_closure() {
    let check = |lines: &[&str], what: &str| inside_calculate(lines, lines.len() - 1, what);
    let header = "    pub(crate) fn f(&self, args: &Value) -> ToolResult {";
    assert!(check(
        &[
            "    pub(crate) fn bare_roof_of(&self, project: &Project) -> Option<Vec<RoofGeometry>> {",
            "        self.bounded(project, move || {",
            "            tectora_core::work::calculate(|| tectora_core::edit::position::bare_roof(&p)).ok()",
        ],
        "bare_roof(",
    ));
    assert!(check(
        &[
            header,
            "        let r = work::calculate(|| f(g(1), removed_by_delete(&p, &parts)))?;"
        ],
        "removed_by_delete(",
    ));
    assert!(check(
        &[
            header,
            "        let r = work::calculate(|| {",
            "            let n = transform_part(&mut p, pi, m, copies).len();",
        ],
        "transform_part(",
    ));
    for (line, what) in [
        (
            "        let (with, ok) = (removed_by_delete(&p, &parts)?, work::calculate(|| check(&p)).is_ok());",
            "removed_by_delete(",
        ),
        (
            "        let n = transform_part(&mut p, pi, m, copies).len() + work::calculate(|| 0).unwrap_or(0);",
            "transform_part(",
        ),
        (
            "        let with = removed_by_delete(&p, &parts)?; // was work::calculate(|| removed_by_delete(..))",
            "removed_by_delete(",
        ),
        (
            "        let n = work::calculate(|| 0).unwrap_or(0) + transform_items(&mut p, &items, m, 0)?.len();",
            "transform_items(",
        ),
        (
            "        let (a, b) = (work::calculate(|| bare_roof(&p)), bare_roof(&q));",
            "bare_roof(",
        ),
    ] {
        assert!(!check(&[header, line], what), "accepted: {line}");
    }
}

/// Audit 2026-11-24 HUNT-1903: the review, store_result and update_job
/// leaving the draft answer within the bound on a job too complex to
/// calculate: the review without figures, the other two with the error, and
/// nothing saved.
#[test]
fn the_review_and_the_stored_result_answer_within_the_bound_on_a_heavy_job() {
    let (mut s, id) = heavy();
    let mut p = s.store.load(&id).unwrap();
    p.notes = "AI note".into();
    s.store
        .save_as(Some(id.clone()), &p, "claude", "AI note")
        .unwrap();
    let (r, t) = timed(&mut s, "get_review", json!({ "id": id }));
    let r = r.unwrap();
    assert!(t < QUICK, "get_review took {t:?}");
    assert_eq!(r["pending"]["count"], 1, "{r}");
    assert!(r["pending"]["differences"].is_null(), "{r}");
    let before = s.store.load(&id).unwrap();
    for (tool, args) in [
        ("store_result", json!({ "id": id, "summary": "figures" })),
        (
            "update_job",
            json!({ "id": id, "summary": "offer", "status": "offer" }),
        ),
    ] {
        let (r, t) = timed(&mut s, tool, args);
        assert!(t < QUICK, "{tool} took {t:?}");
        let e = r.unwrap_err();
        assert!(
            e.contains("takes too long") || e.contains("too complex"),
            "{tool}: {e}"
        );
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Plan roof-check: `check_roof` runs inside the work bound. On a job too
/// complex to calculate it answers within the bound, the calculation group
/// as `cannot_check` / `not_calculated`, not as an error, and saves nothing.
#[test]
fn check_roof_answers_not_calculated_within_the_bound_on_a_heavy_job() {
    let (mut s, id) = heavy();
    let before = s.store.load(&id).unwrap();
    let (r, t) = timed(&mut s, "check_roof", json!({ "id": id }));
    assert!(t < QUICK, "check_roof took {t:?}");
    let r = r.unwrap_or_else(|e| panic!("an answer, not an error: {e}"));
    let calc: Vec<&Value> = r["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["group"] == "calc")
        .collect();
    assert!(!calc.is_empty(), "{r}");
    assert!(
        calc.iter()
            .any(|i| i["code"] == "not_calculated" && i["status"] == "cannot_check"),
        "{r}"
    );
    assert_eq!(r["checked"]["calculation"], false, "{r}");
    assert_eq!(s.store.load(&id).unwrap(), before);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Review ARCH-001 / ERR-002: Delete building and a building's mirror or
/// move read the faces of the objects from the roof; on a job too complex
/// to calculate they answer within the bound: the delete with the objects
/// judged by the plan (said), the move with the windows by the plan
/// (said), the mirror with the error and nothing saved.
#[test]
fn deleting_and_transforming_a_building_answer_within_the_bound_on_a_heavy_job() {
    let (mut s, id) = heavy();
    let mut p = s.store.load(&id).unwrap();
    p.windows.push(tectora_core::model::RoofWindow {
        x: 3.0,
        y: 1.0,
        width: 0.78,
        height: 1.18,
    });
    s.store.save(Some(id.clone()), &p).unwrap();
    let before = s.store.load(&id).unwrap();
    let (r, t) = timed(
        &mut s,
        "transform_part",
        json!({ "id": id, "summary": "mirror", "part": 1, "op": "mirror", "deg": 90 }),
    );
    assert!(t < QUICK, "mirror took {t:?}");
    let e = r.unwrap_err();
    assert!(e.contains("takes too long"), "{e}");
    assert_eq!(s.store.load(&id).unwrap(), before);
    // Wait for the abandoned calculation, so the next one starts.
    let start = Instant::now();
    while s.calc_busy.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(start.elapsed() < Duration::from_secs(600), "never freed");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (r, t) = timed(
        &mut s,
        "transform_part",
        json!({ "id": id, "summary": "move", "part": 50, "op": "move", "dx": 30, "dy": 0 }),
    );
    assert!(t < QUICK, "move took {t:?}");
    let r = r.unwrap();
    assert!(
        r["objects_note"]
            .as_str()
            .unwrap()
            .contains("takes too long"),
        "{r}"
    );
    let start = Instant::now();
    while s.calc_busy.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(start.elapsed() < Duration::from_secs(600), "never freed");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (r, t) = timed(
        &mut s,
        "delete_items",
        json!({ "id": id, "summary": "delete", "items": [{ "kind": "part", "index": 50 }] }),
    );
    assert!(t < QUICK, "delete_items took {t:?}");
    let r = r.unwrap();
    assert!(
        r["removed_with_parts_note"]
            .as_str()
            .unwrap()
            .contains("takes too long"),
        "{r}"
    );
    assert_eq!(s.store.load(&id).unwrap().parts.len(), 50);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// A job of the audit (`tests/fixtures/audit_r1`) saved into a new library.
fn audit_job_server(name: &str) -> (Server, String) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    let p = tectora_core::Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-audit-{name}-{}-{}",
        now_ms(),
        std::process::id()
    ));
    let s = Server::new(Store::new(dir).unwrap());
    let id = s.store.save(None, &p).unwrap();
    (s, id)
}

/// Audit 2026-12-13 ERR-002 / ERR-003: a write on a job whose roof the
/// core (or the fallback) never finished kept the tool from answering.
/// Each runs on its own thread under a clock bound, so a hang fails the
/// test instead of stalling the suite.
#[test]
fn a_write_on_a_job_whose_roof_never_finished_answers() {
    for name in ["hang_min", "hang2_plain"] {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, id) = audit_job_server(name);
            let r = s.call_tool(
                "update_job",
                &json!({ "id": id, "notes": "checked", "summary": "note" }),
            );
            let saved = s.store.load(&id).map(|p| p.notes);
            let _ = std::fs::remove_dir_all(&s.store.dir);
            let _ = tx.send((r.map(|v| v.to_string()), saved));
        });
        let (r, saved) = rx
            .recv_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| panic!("{name}: update_job still calculating after 60 s"));
        assert!(r.is_ok(), "{name}: {r:?}");
        assert_eq!(saved.unwrap(), "checked", "{name}");
    }
}

/// Audit 2026-12-13 HUNT-002 (plan addendum 2, A4): `calc` on a job whose
/// half-hips lie above the ridge and distort the roof names them, with the
/// ridge of the roof without them (7.195 m).
#[test]
fn calc_names_a_half_hip_above_the_ridge_of_a_distorted_roof() {
    let (mut s, id) = audit_job_server("h003_halfhip_above_ridge_oh0");
    let c = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let _ = std::fs::remove_dir_all(&s.store.dir);
    let n: Vec<_> = (c["input_notices"].as_array().unwrap().iter())
        .filter(|n| n["kind"] == "half_hip_above_ridge")
        .collect();
    assert_eq!(
        n.iter().map(|n| n["edge"].as_u64()).collect::<Vec<_>>(),
        [Some(1), Some(3)],
        "{c}"
    );
    for x in n {
        assert!((x["value"].as_f64().unwrap() - 7.195).abs() < 0.005, "{x}");
    }
}
