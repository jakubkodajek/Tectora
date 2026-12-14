//! The protocol, the settings, the library and the calculation tools.

use serde_json::{Value, json};
use tectora_core::geom::Point2;
use tectora_core::model::GABLE_PITCH_DEG;
use tectora_core::settings::Settings;
use tectora_core::store::{Store, StoreError, now_ms};
use tectora_core::{Project, RoofPart, RoofWindow};

use crate::present::{coded, replaced_note};
use crate::protocol::client_actor;
use crate::tests::SETTINGS_FILE;
use crate::tools::tools;
use crate::{GUIDE, Server, calc_error, warning};

#[test]
fn nothing_an_ai_client_reads_names_the_reference_program() {
    // Owner decision 2026-12-05: the reference program's name is gone from
    // the end-user skills, the guide and every tool description, the same
    // rule the app's own texts follow.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../integrations/skills");
    // What `initialize` tells the client too (merge review TEST-004).
    let init = server()
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                         "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                                     "clientInfo": { "name": "Claude", "version": "1" } } }))
        .expect("initialize answers");
    let instructions = init["result"]["instructions"]
        .as_str()
        .expect("initialize carries instructions")
        .to_string();
    let mut texts = vec![
        ("guide.md".to_string(), GUIDE.to_string()),
        ("tools/list".to_string(), tools().to_string()),
        ("initialize".to_string(), instructions),
    ];
    for skill in ["tectora-roof", "tectora-roof-check"] {
        let path = root.join(skill).join("SKILL.md");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        texts.push((format!("{skill}/SKILL.md"), text));
    }
    for (name, text) in texts {
        let lower = text.to_lowercase();
        for word in ["dacad", "coin gmbh"] {
            // Field names of answers (`lines_by_dacad_code_m`) are data
            // keys, not prose; they are not in these texts today either.
            assert!(!lower.contains(word), "{name} names `{word}`");
        }
    }
}

#[test]
fn every_tool_the_guide_and_the_skill_name_exists() {
    // Round 2 HUNT-102: the guide sent the AI to `delete_part` and
    // `undo`, which do not exist. A backticked name with a tool's verb
    // must be a tool.
    let names: Vec<String> = tools()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str().map(String::from))
        .collect();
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
        // The check session (plan `check-session`): `start_check`,
        // `finish_check`, `report_finding`, `cancel_check`.
        "start_",
        "finish_",
        "report_",
        "cancel_",
    ];
    // The checker's skill is read at run time: a missing file fails this
    // test, not the build of every other one.
    let check_skill = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../integrations/skills/tectora-roof-check/SKILL.md"),
    )
    .expect("integrations/skills/tectora-roof-check/SKILL.md");
    for (file, text) in [
        ("guide.md", GUIDE),
        (
            "tectora-roof/SKILL.md",
            include_str!("../../../../integrations/skills/tectora-roof/SKILL.md"),
        ),
        ("tectora-roof-check/SKILL.md", check_skill.as_str()),
    ] {
        for (i, quoted) in text.split('`').enumerate() {
            let word = quoted.trim();
            let is_name = i % 2 == 1
                && !word.is_empty()
                && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            if is_name && (word == "undo" || verbs.iter().any(|v| word.starts_with(v))) {
                assert!(
                    names.iter().any(|n| n == word),
                    "{file}: `{word}` is not a tool"
                );
            }
        }
    }
}

#[test]
fn every_registered_tool_is_named_in_the_ai_integration_doc() {
    // Skill audit (fix-r2 B): the doc lists every tool the server offers.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let doc = std::fs::read_to_string(root.join("docs/ai-integration.md")).unwrap();
    let missing: Vec<String> = tools()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .filter(|n| !doc.contains(&format!("`{n}`")))
        .map(String::from)
        .collect();
    assert!(
        missing.is_empty(),
        "docs/ai-integration.md does not name {missing:?}"
    );
}

#[test]
fn every_warning_kind_is_explained_in_the_guide() {
    // Skill audit (fix-r2 B): the skill points at the guide's "Warnings and
    // errors" instead of copying it, so the guide names every kind (the
    // variants of `check::WarningKind`, as they serialize).
    let src = include_str!("../../../tectora-core/src/check/mod.rs");
    let start = src.find("pub enum WarningKind {").expect("WarningKind");
    let body = &src[start..];
    let body = &body[..body.find("\n}").expect("end of WarningKind")];
    let kinds: Vec<String> = body
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .map(|l| {
            let mut out = String::new();
            for (i, c) in l.trim_end_matches(',').chars().enumerate() {
                if c.is_ascii_uppercase() {
                    if i > 0 {
                        out.push('_');
                    }
                    out.push(c.to_ascii_lowercase());
                } else {
                    out.push(c);
                }
            }
            out
        })
        .collect();
    assert!(kinds.len() > 30, "{kinds:?}");
    assert!(kinds.contains(&"merged_materials".to_string()), "{kinds:?}");
    for k in &kinds {
        assert!(
            GUIDE.contains(&format!("`{k}`")),
            "guide.md does not explain `{k}`"
        );
    }
}

#[test]
fn every_end_user_skill_has_a_name_and_a_short_description() {
    // Skill audit (fix-r2 B): the agent-skill frontmatter rules: `name`
    // equals the folder, `description` is non-empty and at most 1024
    // characters.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../integrations/skills");
    let mut seen = 0;
    for entry in std::fs::read_dir(&root).unwrap() {
        let dir = entry.unwrap().path();
        let Ok(text) = std::fs::read_to_string(dir.join("SKILL.md")) else {
            continue;
        };
        seen += 1;
        let folder = dir.file_name().unwrap().to_string_lossy().to_string();
        let front = text
            .strip_prefix("---\n")
            .and_then(|t| t.split_once("\n---\n"))
            .map(|(f, _)| f)
            .unwrap_or_else(|| panic!("{folder}: no frontmatter"));
        let field = |key: &str| {
            front
                .lines()
                .find_map(|l| l.strip_prefix(&format!("{key}:")))
                .map(|v| v.trim().trim_matches('"').to_string())
        };
        assert_eq!(field("name").as_deref(), Some(folder.as_str()), "{folder}");
        let description = field("description").unwrap_or_default();
        assert!(!description.is_empty(), "{folder}: empty description");
        assert!(
            description.chars().count() <= 1024,
            "{folder}: description of {} characters",
            description.chars().count()
        );
    }
    assert!(seen >= 1, "no skill under {}", root.display());
}

#[test]
fn a_client_named_user_is_still_reviewed() {
    // HUNTIO-003: its saves were logged as the user's own.
    // Audit 2026-11-23 ARCH-901: and like a received engine entry.
    for name in [
        "user",
        "User",
        "  USER ",
        "",
        "tectora",
        "Tectora",
        "tectora (received)",
        " Tectora (Received) ",
    ] {
        let mut s = server();
        s.handle(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": name } }
        }));
        let r = s
            .call_tool(
                "create_standard_roof",
                &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "x" }),
            )
            .unwrap();
        let id = r["id"].as_str().unwrap();
        let log = s.store.activity(id);
        assert!(!log.is_empty());
        assert!(
            log.iter()
                .all(|e| !tectora_core::store::is_reserved_actor(&e.actor)
                    && e.actor != tectora_core::store::USER_ACTOR
                    && e.actor != tectora_core::store::ENGINE_ACTOR
                    && !e.actor.is_empty()),
            "{name:?}: {:?}",
            log.iter().map(|e| &e.actor).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&s.store.dir);
    }
    assert_eq!(client_actor("Claude Desktop"), "Claude Desktop");
    // Hunt R2 BUG-1: a client named like the engine's recalculation
    // would skip the AI review.
    for name in ["tectora", "Tectora", " TECTORA "] {
        assert_ne!(
            client_actor(name).to_lowercase(),
            tectora_core::store::ENGINE_ACTOR,
            "{name:?}"
        );
    }
    assert_eq!(client_actor(&"x".repeat(500)).chars().count(), 60);
}

fn server() -> Server {
    // Tests run in parallel and remove their folder, so each needs its own.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    s.handle(&json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": "test-agent" } }
    }));
    s
}

#[test]
fn a_bad_line_or_a_batch_gets_an_answer_and_the_session_goes_on() {
    let mut s = server();
    let r = s.respond_line(b"\xff\xfe").unwrap();
    assert_eq!(r["error"]["code"], -32700);
    let r = s.respond_line(b"{ not json").unwrap();
    assert_eq!(r["error"]["code"], -32700);
    assert!(s.respond_line(b"  ").is_none());
    let r = s
        .respond_line(br#"[{"jsonrpc":"2.0","id":7,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":8,"method":"ping"}]"#)
        .unwrap();
    let ids: Vec<_> = r
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].clone())
        .collect();
    assert_eq!(ids, [json!(7), json!(8)]);
    assert_eq!(s.respond_line(b"[]").unwrap()["error"]["code"], -32600);
    let r = s
        .respond_line(br#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#)
        .unwrap();
    assert_eq!(r["id"], 9);
}

#[test]
fn lists_tools() {
    let mut s = server();
    let r = s
        .handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
        .unwrap();
    let names: Vec<&str> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"create_project") && names.contains(&"update_edges"));
    // Annotations let clients group the permission prompt: reads can be
    // allowed once, every write keeps its summary.
    let tool = |n: &str| {
        r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == n)
            .unwrap()["annotations"]
            .clone()
    };
    assert_eq!(tool("calc")["readOnlyHint"], true);
    assert_eq!(tool("list_projects")["readOnlyHint"], true);
    assert_eq!(tool("update_edges")["readOnlyHint"], false);
    assert_eq!(tool("update_edges")["destructiveHint"], false);
    assert_eq!(tool("delete_project")["destructiveHint"], true);
    // Exactly the two tools that upload a report reach outside.
    let open: Vec<&str> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["annotations"]["openWorldHint"] == true)
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(open, ["create_bug_report", "send_bug_reports"]);
    assert!(
        r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["annotations"]["openWorldHint"].is_boolean())
    );
}

#[test]
fn create_update_and_revert() {
    let mut s = server();
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "L dům",
                "summary": "Footprint from drawing",
                "parts": [{
                    "points": [[0, 0], [14, 0], [14, 7], [7, 7], [7, 14], [0, 14]],
                    "defaults": { "pitch_deg": 38, "eave_height": 3.2, "overhang": 0.6 }
                }]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    assert!(r["quantities"]["roof_area_m2"].as_f64().unwrap() > 100.0);

    let r = s
        .call_tool(
            "update_edges",
            &json!({ "id": id, "summary": "Gable at the west", "changes": [{ "index": 5, "gable": true }] }),
        )
        .unwrap();
    assert_eq!(r["changes"][0]["field"], "pitch_deg");
    assert_eq!(r["parts"][0]["edges"][5]["type"], "gable");

    let log = s.store.activity(&id);
    assert_eq!(log.len(), 2);
    assert_eq!(log[1].actor, "test-agent");
    let live = s.store.live().unwrap();
    assert_eq!(live.project_id.as_deref(), Some(id.as_str()));
    assert!(live.follow, "a write may be followed in the app");
    // Reading or calculating a job never makes the app switch to it (UX-001).
    for tool in ["get_project", "calc", "calc_breakdown", "line_details"] {
        s.call_tool(tool, &json!({ "id": id })).unwrap();
        let live = s.store.live().unwrap();
        assert_eq!(live.project_id.as_deref(), Some(id.as_str()), "{tool}");
        assert!(!live.follow, "{tool} must not be followed");
    }
    s.call_tool("show_project", &json!({ "id": id })).unwrap();
    assert!(s.store.live().unwrap().follow, "show_project is followed");

    s.call_tool(
        "revert_last_change",
        &json!({ "id": id, "summary": "The west wall is not a gable" }),
    )
    .unwrap();
    let last = s.store.activity(&id).pop().unwrap();
    // The fixed sentence the app translates, then the AI's reason (UX-002).
    assert_eq!(
        last.summary,
        "Reverted: Gable at the west (reason: The west wall is not a gable)"
    );
    assert!(!s.store.load(&id).unwrap().parts[0].edges[5].is_gable());
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn settings_read_and_update() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("tectora-mcp-cfg-{}", std::process::id()));
    // Tests touching the settings file hold SETTINGS_FILE, so the env var is safe here.
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    let mut s = server();
    let r = s.call_tool("get_settings", &json!({})).unwrap();
    assert_eq!(r["settings"]["theme"], "system");
    let inbox = base.join("inbox");
    let r = s
        .call_tool(
            "update_settings",
            &json!({ "drawings_dir": inbox.to_string_lossy(), "roof_defaults": { "pitch_deg": 35 }, "summary": "Drawings inbox as the user asked" }),
        )
        .unwrap();
    // The folder waits for the user (ARCH-052, Jakub 2026-11-10: the app
    // asks); the other keys apply at once.
    assert_ne!(r["effective"]["drawings_dir"], json!(inbox));
    assert_eq!(
        r["settings"]["folder_request"]["changes"]["drawings_dir"],
        json!(inbox.to_string_lossy())
    );
    assert!(r["note"].as_str().unwrap().contains("waits for the user"));
    assert_eq!(r["settings"]["roof_defaults"]["pitch_deg"], 35.0);
    let shown = Settings::load().folder_request.unwrap().changes;
    Settings::update(|s| s.answer_folder_request(&shown, true)).unwrap();
    let r = s.call_tool("get_settings", &json!({})).unwrap();
    assert_eq!(r["effective"]["drawings_dir"], json!(inbox));
    assert!(r["settings"].get("folder_request").is_none());
    assert!(
        s.call_tool(
            "update_settings",
            &json!({ "locale": "fr", "summary": "s" })
        )
        .is_err()
    );
    // Like every write, a settings change carries a summary (ARCH-005).
    assert!(
        s.call_tool("update_settings", &json!({ "theme": "dark" }))
            .is_err()
    );
    let r = s.call_tool("get_settings", &json!({})).unwrap();
    assert_eq!(r["settings"]["roof_defaults"]["pitch_deg"], 35.0);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn an_ai_settings_change_is_recorded_for_the_user_to_revert() {
    // UX-003: update_settings changed the roof defaults with no record,
    // no before -> after and no way back.
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("tectora-mcp-aichange-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    // Tests touching the settings file hold SETTINGS_FILE, so the env var is safe here.
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    let mut s = server();
    let r = s
        .call_tool(
            "update_settings",
            &json!({ "roof_defaults": { "pitch_deg": 25, "overhang": 0.9 }, "summary": "Company defaults from the drawings" }),
        )
        .unwrap();
    assert!(r["note"].as_str().unwrap().contains("Revert"), "{r}");
    let saved = Settings::load();
    let change = saved.open_ai_change().cloned().expect("recorded");
    assert_eq!(change.summary, "Company defaults from the drawings");
    assert_eq!(change.before["roof_defaults.pitch_deg"], 40.0);
    assert_eq!(change.after["roof_defaults.pitch_deg"], 25.0);
    assert_eq!(change.before["roof_defaults.overhang"], 0.5);
    assert_eq!(change.after["roof_defaults.overhang"], 0.9);
    assert_eq!(
        r["settings"]["ai_changes"][0]["id"],
        json!(change.id),
        "the AI sees the record too"
    );
    // The user reverts it in the app.
    Settings::update(|s| s.answer_ai_change(change.id, true)).unwrap();
    let r = s.call_tool("get_settings", &json!({})).unwrap();
    assert_eq!(r["settings"]["roof_defaults"]["pitch_deg"], 40.0);
    assert_eq!(r["settings"]["roof_defaults"]["overhang"], 0.5);
    assert_eq!(r["settings"]["ai_changes"][0]["state"], "reverted");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_tool_change_does_not_overwrite_a_user_edit_the_app_saved_meanwhile() {
    // The app autosaves the user's edit after the tool loaded the job
    // and before it saves: both stay.
    let s = server();
    let p = tectora_core::examples::find("hip").unwrap().project();
    let id = s.store.save(None, &p).unwrap();
    let before = s.store.load(&id).unwrap();
    let mut user = before.clone();
    user.parts[0].edges[0].overhang = 0.77;
    s.store.save(Some(id.clone()), &user).unwrap();
    let mut ai = before.clone();
    ai.parts[0].edges[2].pitch_deg = 41.0;
    let r = s.commit(Some(&id), Some(&before), &ai, "AI B").unwrap();
    let saved = s.store.load(&id).unwrap();
    assert_eq!(saved.parts[0].edges[0].overhang, 0.77, "user edit kept");
    assert_eq!(saved.parts[0].edges[2].pitch_deg, 41.0, "AI change saved");
    // The reply and the log name only the AI's own change.
    assert_eq!(r["changes"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(s.store.activity(&id)[0].before.as_ref(), Some(&user));

    // Both changed the same value: nothing saved, the AI is told why.
    let mut user2 = saved.clone();
    user2.parts[0].edges[2].pitch_deg = 30.0;
    s.store.save(Some(id.clone()), &user2).unwrap();
    let mut ai2 = saved.clone();
    ai2.parts[0].edges[2].pitch_deg = 45.0;
    let e = s.commit(Some(&id), Some(&saved), &ai2, "AI C").unwrap_err();
    assert!(e.contains("changed in the app"), "{e}");
    assert_eq!(s.store.load(&id).unwrap(), user2);
    assert_eq!(s.store.activity(&id).len(), 1);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_breakdown_explains_every_face_and_line() {
    let mut s = server();
    let p = tectora_core::examples::find("l-shape").unwrap().project();
    let id = s.store.save(None, &p).unwrap();
    let total = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let r = s.call_tool("calc_breakdown", &json!({ "id": id })).unwrap();
    let area = r["roof_area"].as_f64().unwrap();
    assert!(
        (area - total["total"]["roof_area_m2"].as_f64().unwrap()).abs() < 0.01,
        "{r}"
    );
    let f = &r["parts"][0]["faces"][0];
    let k = 1.0 / f["pitch_deg"].as_f64().unwrap().to_radians().cos();
    assert!((f["factor"].as_f64().unwrap() - k).abs() < 1e-9);
    assert!(
        r["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["code"] == "T")
    );

    let one = s
        .call_tool("calc_breakdown", &json!({ "id": id, "part": 0 }))
        .unwrap();
    assert_eq!(one["parts"].as_array().unwrap().len(), 1);
    assert_eq!(one["parts"][0]["index"], 0);
    assert!(
        s.call_tool("calc_breakdown", &json!({ "id": id, "part": 9 }))
            .is_err()
    );
}

#[test]
fn line_details_give_each_lines_heights_and_faces() {
    let mut s = server();
    let p = tectora_core::examples::find("hip").unwrap().project();
    let id = s.store.save(None, &p).unwrap();
    let r = s.call_tool("line_details", &json!({ "id": id })).unwrap();
    let lines = r["lines"].as_array().unwrap();
    // 4 eaves, 4 hips, 1 ridge.
    assert_eq!(lines.len(), 9, "{r}");
    let ridge = s
        .call_tool("line_details", &json!({ "id": id, "code": "F" }))
        .unwrap();
    let ridge = &ridge["lines"].as_array().unwrap()[..];
    assert_eq!(ridge.len(), 1);
    // 3 m eave at the 0.5 m overhang, 4.5 m up the 35° slope.
    let z = 3.0 + 4.5 * 35f64.to_radians().tan();
    assert!(
        (ridge[0]["z_high"].as_f64().unwrap() - z).abs() < 1e-3,
        "{ridge:?}"
    );
    assert_eq!(ridge[0]["faces"].as_array().unwrap().len(), 2);
    assert_eq!(ridge[0]["kind"], "ridge");
    let one = s
        .call_tool("line_details", &json!({ "id": id, "part": 0, "code": "G" }))
        .unwrap();
    assert_eq!(one["lines"].as_array().unwrap().len(), 4);
    assert!(
        s.call_tool("line_details", &json!({ "id": id, "part": 3 }))
            .is_err()
    );
    assert!(
        s.call_tool("line_details", &json!({ "id": id, "code": "" }))
            .is_err()
    );
}

/// The `part` and `code` filters keep exactly the lines asked for, a
/// chimney on the eave shows in `counted_length`, and a building
/// without a roof is named instead of giving an empty list.
#[test]
fn line_details_filter_count_and_name_buildings_without_a_roof() {
    use tectora_core::examples::{StandardRoof, standard_roof};
    let mut s = server();
    let mut p = Project::new("two");
    p.parts
        .push(standard_roof(StandardRoof::Hip, 12.0, 8.0, 35.0, 3.0, 0.5));
    let mut b = standard_roof(StandardRoof::Gable, 10.0, 8.0, 38.0, 3.0, 0.3);
    for e in b.edges.iter_mut() {
        e.start.x += 20.0;
    }
    p.parts.push(b);
    p.chimneys.push(tectora_core::Chimney {
        corners: vec![
            Point2::new(5.0, -0.5),
            Point2::new(6.0, -0.5),
            Point2::new(6.0, 0.5),
            Point2::new(5.0, 0.5),
        ],
        height: 9.0,
    });
    let id = s.store.save(None, &p).unwrap();
    let all = s.call_tool("line_details", &json!({ "id": id })).unwrap();
    let all = all["lines"].as_array().unwrap().clone();
    let on = |part: u64| all.iter().filter(|l| l["part"] == part).count();
    assert!(on(0) > 0 && on(1) > 0);

    let one = s
        .call_tool("line_details", &json!({ "id": id, "part": 1 }))
        .unwrap();
    let one = one["lines"].as_array().unwrap();
    assert_eq!(one.len(), on(1));
    assert!(one.iter().all(|l| l["part"] == 1));

    // "O": the gable roof's verges only, OL and OR, nothing else.
    let verges = s
        .call_tool("line_details", &json!({ "id": id, "code": "O" }))
        .unwrap();
    let verges = verges["lines"].as_array().unwrap();
    assert_eq!(verges.len(), 4, "{verges:?}");
    assert!(
        verges
            .iter()
            .all(|l| l["part"] == 1 && matches!(l["code"].as_str(), Some("OL" | "OR")))
    );

    // The chimney on the hip roof's front eave (13 m): 12 m counted,
    // whether the joined calculation cut the line or the count does.
    let eaves = s
        .call_tool("line_details", &json!({ "id": id, "part": 0, "code": "T" }))
        .unwrap();
    let front: f64 = eaves["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["a"][1].as_f64().unwrap() < 0.0 && l["b"][1].as_f64().unwrap() < 0.0)
        .map(|l| l["counted_length"].as_f64().unwrap())
        .sum();
    assert!((front - 12.0).abs() < 1e-3, "{eaves}");
    assert!(eaves.get("not_calculated").is_none());

    // A code in lower case is that code; an unknown one is refused, not
    // answered with no lines.
    let lower = s
        .call_tool("line_details", &json!({ "id": id, "code": "t" }))
        .unwrap();
    let upper = s
        .call_tool("line_details", &json!({ "id": id, "code": "T" }))
        .unwrap();
    assert!(!upper["lines"].as_array().unwrap().is_empty());
    assert_eq!(lower["lines"], upper["lines"]);
    for bad in ["zz", "X", "TT"] {
        let e = s
            .call_tool("line_details", &json!({ "id": id, "code": bad }))
            .unwrap_err();
        assert!(e.contains("no line code"), "{bad}: {e}");
    }

    // A building with too few walls is left out for its input, and
    // said so (not "every wall is a gable").
    let mut short = p.clone();
    short.parts[1].edges.truncate(2);
    let sid = s.store.save(None, &short).unwrap();
    let r = s.call_tool("line_details", &json!({ "id": sid })).unwrap();
    let missing = r["not_calculated"].as_array().unwrap();
    assert_eq!(missing.len(), 1, "{r}");
    assert_eq!(missing[0]["error"]["kind"], "input", "{r}");
    let why = missing[0]["error"]["message"].as_str().unwrap();
    assert!(why.contains("input") && !why.contains("gable"), "{why}");

    // A non-convex chimney: no roof at all, so the call fails and says why.
    let mut gables = p.clone();
    for e in gables.parts[1].edges.iter_mut() {
        e.pitch_deg = 90.0;
    }
    // Every wall of the second building a gable: no roof there. Its
    // lines are not silently missing: the building is named, with the
    // reason in English (never the calculation's own German text).
    let id = s.store.save(None, &gables).unwrap();
    let r = s.call_tool("line_details", &json!({ "id": id })).unwrap();
    let missing = r["not_calculated"].as_array().unwrap();
    assert_eq!(missing.len(), 1, "{r}");
    assert_eq!(missing[0]["part"], 1);
    let why = missing[0]["error"]["message"].as_str().unwrap();
    assert!(
        !why.is_empty() && !why.contains("Nicht") && !why.contains("E0"),
        "{why}"
    );
    let e = s
        .call_tool("line_details", &json!({ "id": id, "part": 1 }))
        .unwrap_err();
    assert!(e.contains("not calculated"), "{e}");
    let mut bad = p.clone();
    bad.parts.truncate(1);
    bad.chimneys[0].corners = vec![
        Point2::new(5.0, 1.0),
        Point2::new(7.0, 1.0),
        Point2::new(6.0, 1.5),
        Point2::new(7.0, 2.0),
        Point2::new(5.0, 2.0),
    ];
    let id = s.store.save(None, &bad).unwrap();
    let e = s
        .call_tool("line_details", &json!({ "id": id }))
        .unwrap_err();
    assert!(e.contains("not calculated"), "{e}");
}

#[test]
fn calc_reports_roofs_that_look_wrong() {
    let mut s = server();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/check/C1_hips_outside.json");
    let p: Project = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let id = s.store.save(None, &p).unwrap();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let w = r["parts"][0]["warnings"].as_array().unwrap();
    assert_eq!(w[0]["kind"], "outside_outline");
    assert!(w[0]["message"].as_str().unwrap().contains("3.69 m"));

    let mut ok = p.clone();
    for e in &mut ok.parts[0].edges {
        e.overhang = 0.0;
    }
    let id = s.store.save(None, &ok).unwrap();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert!(r["parts"][0].get("warnings").is_none(), "{r}");
}

/// Audit 2026-11-21 HUNT-106: a write answers with the roof's warnings
/// as calc gives them, and an outline drawn round twice is a problem.
#[test]
fn a_write_answers_with_the_roof_warnings_and_a_doubled_outline_is_refused() {
    let mut s = server();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/check/C1_hips_outside.json");
    let p: Project = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let id = s.store.save(None, &p).unwrap();
    let r = s
        .call_tool(
            "update_job",
            &json!({ "id": id, "number": "2026-7", "summary": "Job number from the order" }),
        )
        .unwrap();
    let w = r["warnings"].as_array().expect("warnings in the answer");
    assert_eq!(w[0]["kind"], "outside_outline", "{r}");
    assert_eq!(w[0]["part"], 0);

    let r = s
        .call_tool(
            "create_project",
            &json!({ "name": "twice", "summary": "Footprint from the drawing",
                     "parts": [{ "points": [[0, 0], [12, 0], [12, 8], [0, 8], [0, 0], [12, 0], [12, 8], [0, 8]],
                                 "defaults": { "pitch_deg": 35, "eave_height": 3, "overhang": 0.5 } }] }),
        )
        .unwrap();
    let problems = r["roof_trouble"]["problems"]
        .as_array()
        .expect("roof_trouble");
    assert!(
        problems
            .iter()
            .any(|q| q["code"] == "walls_overlap" && q["edge"] == 4),
        "{r}"
    );
}

fn gable_job(s: &mut Server, pitch: f64) -> String {
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "gable", "summary": "Footprint",
                "parts": [{
                    "points": [[0, 0], [12, 0], [12, 8], [0, 8]],
                    "defaults": { "pitch_deg": pitch, "eave_height": 3, "overhang": 0 },
                    "edges": [{}, { "gable": true }, {}, { "gable": true }]
                }]
            }),
        )
        .unwrap();
    r["id"].as_str().unwrap().to_string()
}

#[test]
fn every_field_in_defaults_reaches_every_edge() {
    // Drawing check B1: `defaults` kept only pitch, eave height and
    // overhang, so a mansard came out as a plain hip roof and
    // `gable: true` as eaves.
    let mut s = server();
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "mansard", "summary": "Footprint",
                "parts": [{
                    "points": [[0, 0], [12, 0], [12, 8], [0, 8]],
                    "defaults": {
                        "pitch_deg": 60, "eave_height": 3, "overhang": 0.3,
                        "breaks": [{ "height": 5, "pitch_deg": 25 }],
                        "material": 2, "priority": 1
                    }
                }]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let p = s.store.load(&id).unwrap();
    for e in &p.parts[0].edges {
        assert_eq!(e.breaks.len(), 1, "{e:?}");
        assert_eq!((e.material, e.priority), (2, 1), "{e:?}");
    }
    let r = s
        .call_tool(
            "add_part",
            &json!({
                "id": id, "summary": "Garage",
                "part": {
                    "points": [[20, 0], [26, 0], [26, 6], [20, 6]],
                    "defaults": { "gable": true }
                }
            }),
        )
        .unwrap();
    assert!(r.get("error").is_none(), "{r}");
    let p = s.store.load(&id).unwrap();
    assert!(p.parts[1].edges.iter().all(|e| e.is_gable()));
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn live_status_is_a_code_and_a_name_the_app_translates() {
    // UX-002: the app shows the sentence in the user's language.
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let live = s.store.live().unwrap();
    assert_eq!(
        (live.kind.as_deref(), live.message.as_str()),
        (Some("changed"), "Footprint")
    );
    s.call_tool("calc", &json!({ "id": id })).unwrap();
    let live = s.store.live().unwrap();
    assert_eq!(live.kind.as_deref(), Some("calculating"));
    assert_eq!(live.name.as_deref(), Some("gable"));
    assert_eq!(live.project_id.as_deref(), Some(id.as_str()));
    s.call_tool("list_projects", &json!({})).unwrap();
    let live = s.store.live().unwrap();
    assert_eq!(
        (live.kind.as_deref(), live.project_id),
        (Some("browsing"), None)
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// UX-2003 (owner decision 3 of round 21): the card says how many AI
/// steps wait for the user's review, and `review_pending` finds them;
/// a job the user saved has none.
#[test]
fn list_projects_names_and_finds_the_jobs_waiting_for_review() {
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let mine = s.store.save_as(None, &p, "user", "Created").unwrap();
    let theirs = s.store.save_as(None, &p, "user", "Created").unwrap();
    for n in ["A1", "A2"] {
        s.call_tool(
            "update_job",
            &json!({ "id": theirs, "notes": n, "summary": n }),
        )
        .unwrap();
    }
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    let card = |id: &str| {
        r["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(card(&theirs)["review_pending"], 2);
    assert!(card(&mine)["review_pending"].is_null());
    let r = s
        .call_tool("list_projects", &json!({ "review_pending": true }))
        .unwrap();
    let ids: Vec<&str> = r["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![theirs.as_str()]);
}

#[test]
fn list_projects_gives_no_area_for_a_roof_the_core_refused() {
    // ERRU-005: a refused roof was listed as 0 m², like an empty roof.
    let mut s = server();
    let walls: Vec<Value> = [(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)]
        .iter()
        .map(|&(x, y)| json!({ "start": { "x": x, "y": y }, "pitch_deg": 35.0, "eave_height": 3.0, "overhang": 0.5 }))
        .collect();
    let corners: Vec<Value> = [
        (4.0, 3.0),
        (6.0, 3.0),
        (6.0, 4.0),
        (5.0, 4.0),
        (5.0, 5.0),
        (4.0, 5.0),
    ]
    .iter()
    .map(|&(x, y)| json!({ "x": x, "y": y }))
    .collect();
    let p = json!({
        "schema_version": 2, "name": "refused",
        "parts": [{ "name": "A", "edges": walls }],
        "chimneys": [{ "corners": corners, "height": 9.0 }],
    });
    let id = s
        .store
        .save(None, &Project::from_json(&p.to_string()).unwrap())
        .unwrap();
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    let card = r["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id.as_str())
        .unwrap()
        .clone();
    assert!(card["roof_area_m2"].is_null(), "{card}");
    assert_eq!(card["parts_without_roof"], 1, "{card}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_and_the_card_count_hand_drawn_faces_as_a_roof() {
    // Audit 2026-11-21 ERR-202: a broken building plus a hand-drawn
    // face was listed without an area while `calc` gave one; HUNT-203:
    // the area per pitch left the face out.
    let mut s = server();
    let p = json!({
        "schema_version": 3, "name": "faces",
        "parts": [{ "name": "A", "edges": [
            { "start": { "x": 0, "y": 0 }, "pitch_deg": 35, "eave_height": 3, "overhang": 0.5 },
            { "start": { "x": 5, "y": 0 }, "pitch_deg": 35, "eave_height": 3, "overhang": 0.5 }
        ] }],
        "manual_faces": [{ "points": [{"x": 0, "y": 0}, {"x": 5, "y": 0}, {"x": 5, "y": 4}, {"x": 0, "y": 4}], "pitch_deg": 30 }],
    });
    let id = s
        .store
        .save(None, &Project::from_json(&p.to_string()).unwrap())
        .unwrap();
    let empty = s
        .store
        .save(
            None,
            &Project::from_json(r#"{"name": "nothing", "parts": []}"#).unwrap(),
        )
        .unwrap();
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    let card = |id: &str| {
        r["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    };
    let c = card(&id);
    assert_eq!(c["roof_state"], "partial", "{c}");
    assert!(c["roof_area_m2"].as_f64().unwrap() > 23.0, "{c}");
    let c = card(&empty);
    assert_eq!(c["roof_state"], "no_building", "{c}");
    assert!(c["roof_area_m2"].is_null(), "{c}");
    let calc = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert_eq!(calc["roof_state"], "partial", "{calc}");
    let total = &calc["total"];
    let sum: f64 = total["area_by_pitch_m2"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["area"].as_f64().unwrap())
        .sum();
    assert!(
        (sum - total["roof_area_m2"].as_f64().unwrap()).abs() < 0.02,
        "{calc}"
    );
    let calc = s.call_tool("calc", &json!({ "id": empty })).unwrap();
    assert_eq!(calc["roof_state"], "no_building", "{calc}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn edge_input_outside_dacad_limits_is_refused() {
    // DACAD: pitch 2-178°, eave height >= 0, no pitch break below the
    // eave or twice at one height.
    let mut s = server();
    let part = |defaults: Value, edges: Value| {
        json!({ "name": "limits", "summary": "Footprint",
            "parts": [{ "points": [[0, 0], [12, 0], [12, 8], [0, 8]], "defaults": defaults, "edges": edges }] })
    };
    let none = json!([]);
    let cases = [
        (part(json!({ "pitch_deg": 1 }), none.clone()), "pitch_range"),
        (
            part(json!({ "pitch_deg": 40, "eave_height": -1 }), none.clone()),
            "eave_negative",
        ),
        (
            part(
                json!({ "pitch_deg": 40, "eave_height": 3 }),
                json!([{ "breaks": [{ "height": 2, "pitch_deg": 30 }] }, {}, {}, {}]),
            ),
            "break_below_eave",
        ),
        (
            part(
                json!({ "pitch_deg": 40, "eave_height": 3 }),
                json!([{ "breaks": [{ "height": 5, "pitch_deg": 30 }, { "height": 5, "pitch_deg": 20 }] }, {}, {}, {}]),
            ),
            "break_duplicate",
        ),
        (
            part(
                json!({ "pitch_deg": 40, "eave_height": 3 }),
                json!([{ "gable": true, "half_hip": { "height": 5, "pitch_deg": 0 }, "breaks": [{ "height": 4, "pitch_deg": 30 }] }, {}, {}, {}]),
            ),
            "pitch_range",
        ),
        (
            part(
                json!({ "pitch_deg": 40, "eave_height": 3 }),
                json!([{ "gable": true, "half_hip": { "height": 2, "pitch_deg": 50 } }, {}, {}, {}]),
            ),
            "half_hip_below_eave",
        ),
    ];
    for (args, code) in cases {
        let e = s.call_tool("create_project", &args).unwrap_err();
        assert!(e.contains(code), "{code}: {e}");
    }
    let ok = s
        .call_tool(
            "create_project",
            &part(json!({ "pitch_deg": 2, "eave_height": 0 }), none),
        )
        .unwrap();
    assert!(ok["id"].is_string(), "{ok}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_reports_a_roof_the_calculation_refused() {
    // MATH-003: a roof the core cannot close ends in its open-faces
    // error. (A 1° hip used to be the example; DACAD refuses pitches
    // under 2°, so now it never reaches the core.) Here one wall's eave
    // lies far above the ridge of the others.
    let mut s = server();
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "flat hip", "summary": "Footprint",
                "parts": [{ "points": [[0, 0], [12, 0], [12, 8], [0, 8]],
                    "defaults": { "pitch_deg": 40, "eave_height": 3, "overhang": 0.5 },
                    "edges": [{}, {}, {}, { "eave_height": 20 }] }]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let e = &r["parts"][0]["error"];
    assert_eq!(e["kind"], "open_faces", "{r}");
    let msg = e["message"].as_str().unwrap();
    assert!(msg.contains("cannot be calculated"), "{msg}");
    // No German text of the calculation reaches the AI.
    let text = r.to_string();
    for german in ["Fläche", "Nicht", "DACAD", "E0000"] {
        assert!(!text.contains(german), "{german} in {text}");
    }
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Jakub's T: house 15 × 5, wing 5 × 2.5 between two gables, the
/// wing's front eave at `front`; `garage` adds a building 40 m away.
fn t_house(s: &mut Server, front: f64, garage: bool) -> String {
    let g = json!({ "gable": true });
    let mut parts = vec![json!({
        "points": [[5, 0], [10, 0], [10, 2.5], [15, 2.5], [15, 7.5], [0, 7.5], [0, 2.5], [5, 2.5]],
        "defaults": { "pitch_deg": 40, "eave_height": 5, "overhang": 0.5 },
        "edges": [{ "eave_height": front }, g, {}, g, {}, g, {}, g]
    })];
    if garage {
        parts.push(json!({
            "points": [[40, 0], [46, 0], [46, 5], [40, 5]],
            "defaults": { "pitch_deg": 30, "eave_height": 3, "overhang": 0.5 }
        }));
    }
    let r = s
        .call_tool(
            "create_project",
            &json!({ "name": "T", "summary": "Footprint", "parts": parts }),
        )
        .unwrap();
    r["id"].as_str().unwrap().to_string()
}

#[test]
fn calc_names_merged_planes_and_wing_joined_with_edges() {
    // TEST-007: the notices of a roof that is not the standard result.
    let mut s = server();
    for (front, kind, edges, says) in [
        (2.9, "merged_planes", json!([0, 2]), "0.2 cm apart"),
        (2.0, "wing_joined", json!([0, 1, 7]), "edges [0, 1, 7]"),
    ] {
        for garage in [false, true] {
            let id = t_house(&mut s, front, garage);
            let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
            let part = &r["parts"][0];
            assert!(part.get("error").is_none(), "{front} {garage}: {r}");
            let w = &part["warnings"];
            assert_eq!(w.as_array().map(Vec::len), Some(1), "{front}: {w}");
            assert_eq!(w[0]["kind"], kind, "{front}: {w}");
            assert_eq!(w[0]["edges"], edges, "{front}: {w}");
            let msg = w[0]["message"].as_str().unwrap();
            assert!(msg.contains(says), "{msg}");
            assert!(msg.contains("0-based"), "{msg}");
            if garage {
                assert!(r["parts"][1].get("error").is_none(), "{r}");
                assert!(r["parts"][1].get("warnings").is_none(), "{r}");
            }
            assert!(!r.to_string().contains("DACAD"), "{r}");
        }
    }
    // A hip roof with one corner moved: Tectora's own engine, said.
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "quad", "summary": "Footprint",
                "parts": [{ "points": [[0, 0.2], [12, 0], [12, 8], [0, 8]],
                    "defaults": { "pitch_deg": 35, "eave_height": 3, "overhang": 0.5 } }]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let w = &r["parts"][0]["warnings"];
    assert_eq!(w[0]["kind"], "not_calculated_by_core", "{r}");
    assert!(
        w[0]["message"].as_str().unwrap().contains("self-check"),
        "{w}"
    );
    assert!(r["total"]["roof_area_m2"].as_f64().unwrap() > 100.0, "{r}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit ERR-005: an error or a 0 m² roof that a tower's shaft causes
/// names the tower, not a chimney the job does not have.
#[test]
fn a_failure_a_towers_shaft_causes_names_the_tower() {
    use tectora_core::roof::{CalcError, CalcErrorKind};
    let mut e = CalcError {
        kind: CalcErrorKind::NonConvexOpening,
        code: None,
        message_id: None,
        message: String::new(),
        parts: Vec::new(),
        edges: Vec::new(),
        towers: Vec::new(),
    };
    let chimney = calc_error(&e);
    assert!(chimney.get("towers").is_none(), "{chimney}");
    e.towers = vec![2];
    let v = calc_error(&e);
    assert_eq!(v["towers"], json!([2]));
    let msg = v["message"].as_str().unwrap();
    assert!(msg.contains("tower 2 (0-based)"), "{msg}");
    assert!(!msg.contains("chimney"), "{msg}");

    let mut w =
        tectora_core::check::RoofWarning::new(tectora_core::check::WarningKind::NoRoofArea, 0.0);
    w.towers = vec![0];
    let v = warning(&w);
    assert_eq!(v["towers"], json!([0]));
    let msg = v["message"].as_str().unwrap();
    assert!(msg.contains("tower 0 (0-based)"), "{msg}");
    assert!(!msg.contains("chimney"), "{msg}");

    // calc: the shaft of a tower in a building without a roof has no
    // cladding figure and is not "beside the roofs".
    // A wall under 1 cm leaves the building out (as a job file can).
    let mut s = server();
    let mut p = tectora_core::examples::find("hip").unwrap().project();
    let mut e = p.parts[0].edges[0].clone();
    e.start.x += 0.005;
    p.parts[0].edges.insert(1, e);
    let id = s.store.save(None, &p).unwrap();
    s.call_tool(
        "set_tower",
        &json!({ "id": id, "summary": "t", "center": [6, 4], "width": 2, "base_height": 12 }),
    )
    .unwrap();
    let c = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let sh = &c["towers"][0]["shaft"];
    assert_eq!(sh["roof_failed"], true, "{c}");
    assert_eq!(sh["on_roof"], false, "{c}");
    assert!(sh["wall_area_m2"].is_null(), "{c}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_error_keeps_every_sentence() {
    // ERR-005: the parallel-walls sentence and the failing-buildings
    // sentence add up; ARCH-006: no walls for an object's error.
    use tectora_core::roof::{CalcError, CalcErrorKind};
    let e = |kind, edges: &[usize], parts: &[usize]| CalcError {
        kind,
        code: None,
        message_id: None,
        message: String::new(),
        parts: parts.to_vec(),
        edges: edges.to_vec(),
        towers: Vec::new(),
    };
    let v = calc_error(&e(CalcErrorKind::Cut, &[0, 2], &[1]));
    let msg = v["message"].as_str().unwrap();
    assert!(msg.starts_with("two roof planes never meet"), "{msg}");
    assert!(
        msg.contains("edges 0 and 2 (0-based) are parallel"),
        "{msg}"
    );
    assert!(msg.contains("failing_parts"), "{msg}");
    assert_eq!(v["edges"], json!([0, 2]));
    assert_eq!(v["failing_parts"], json!([1]));
    let v = calc_error(&e(CalcErrorKind::Cut, &[], &[]));
    assert!(v.get("edges").is_none() && v.get("failing_parts").is_none());
    assert_eq!(
        v["message"],
        "two roof planes never meet, so no roof is calculated; check pitches and short walls"
    );

    // A shallow wing 3 cm under the house's plane beside a garage:
    // the error of building 0 names its walls and says it fails alone.
    let mut s = server();
    let g = json!({ "gable": true, "overhang": 0 });
    let front = 12.0 - 25f64.to_radians().tan() * 0.3 - 0.03;
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "shallow", "summary": "Footprint",
                "parts": [{
                    "points": [[5, 0], [10, 0], [10, 0.6], [15, 0.6], [15, 5.6], [0, 5.6], [0, 0.6], [5, 0.6]],
                    "defaults": { "pitch_deg": 25, "eave_height": 12, "overhang": 0.5 },
                    "edges": [{ "eave_height": front, "overhang": 0.2 }, g, {}, g, {}, g, {}, g]
                }, {
                    "points": [[40, 0], [46, 0], [46, 5], [40, 5]],
                    "defaults": { "pitch_deg": 30, "eave_height": 3, "overhang": 0.5 }
                }]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let err = &r["parts"][0]["error"];
    assert_eq!(err["edges"], json!([0, 2]), "{r}");
    assert_eq!(err["failing_parts"], json!([0]), "{r}");
    let msg = err["message"].as_str().unwrap();
    assert!(msg.contains("edges 0 and 2"), "{msg}");
    assert!(msg.contains("fail on their own"), "{msg}");
    // The garage keeps its roof.
    assert!(r["parts"][1].get("error").is_none(), "{r}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn set_openings_refuses_a_window_larger_than_its_face() {
    // MATH-001: 10 × 9 m on a face of 12 × 5.22 m.
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let err = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "Window", "windows": [{ "x": 1, "y": 0, "width": 10, "height": 9 }] }),
        )
        .unwrap_err();
    assert!(
        err.contains("larger than what is left of the roof face"),
        "{err}"
    );
    assert!(s.store.load(&id).unwrap().windows.is_empty());
    s.call_tool(
        "set_openings",
        &json!({ "id": id, "summary": "Window", "windows": [{ "x": 1, "y": 0, "width": 0.78, "height": 1.18 }] }),
    )
    .unwrap();
    assert_eq!(s.store.load(&id).unwrap().windows.len(), 1);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn set_openings_refuses_a_chimney_or_opening_without_area() {
    // ERR-002: width 0 was saved and the whole roof came out as 0 m².
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let err = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "Chimney", "chimneys": [{ "x": 2, "y": 2, "width": 0, "depth": 0, "height": 6 }] }),
        )
        .unwrap_err();
    assert!(err.contains("chimney index 0 has no plan area"), "{err}");
    let line = json!([[2, 2], [3, 2], [4, 2]]);
    let err = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "Opening", "roof_openings": [{ "corners": line }] }),
        )
        .unwrap_err();
    assert!(
        err.contains("roof opening index 0 has no plan area"),
        "{err}"
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.chimneys.is_empty() && p.roof_openings.is_empty());
    s.call_tool(
        "set_openings",
        &json!({ "id": id, "summary": "Chimney", "chimneys": [{ "x": 2, "y": 2, "width": 0.4, "depth": 0.4, "height": 6 }] }),
    )
    .unwrap();
    assert_eq!(s.store.load(&id).unwrap().chimneys.len(), 1);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_warns_about_a_face_that_lost_more_than_it_has() {
    // A file with an oversize window (written before the check, or by
    // hand) still calculates as DACAD books it, with a warning.
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let mut p = s.store.load(&id).unwrap();
    p.windows.push(RoofWindow {
        x: 1.0,
        y: 0.0,
        width: 10.0,
        height: 9.0,
    });
    s.store.save(Some(id.clone()), &p).unwrap();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let w = r["parts"][0]["warnings"].as_array().unwrap();
    assert!(
        w.iter()
            .any(|w| w["kind"] == "cut_exceeds_face" && w["edges"] == json!([0])),
        "{r}"
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 ARCH-1504 / TEST-1505: the `calc` description
/// lists every warning kind of the core, the notices after "these
/// notices" and the rest before, as `WarningKind::is_notice` splits
/// them.
#[test]
fn calc_description_splits_warnings_and_notices_as_the_core_does() {
    let check = include_str!("../../../tectora-core/src/check/mod.rs");
    let body = |from: &str, to: &str| {
        let at = check.find(from).unwrap() + from.len();
        &check[at..at + check[at..].find(to).unwrap()]
    };
    let snake = |s: &str| {
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if c.is_ascii_uppercase() {
                if i > 0 {
                    out.push('_');
                }
                out.push(c.to_ascii_lowercase());
            } else {
                out.push(c);
            }
        }
        out
    };
    let kinds: Vec<String> = body("pub enum WarningKind {", "\n}")
        .lines()
        .map(str::trim)
        .filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .map(|l| snake(l.trim_end_matches(',')))
        .collect();
    let notices: Vec<String> = body("pub fn is_notice(self) -> bool {", "\n    }")
        .split("WarningKind::")
        .skip(1)
        .map(|w| {
            snake(
                w.split(|c: char| !c.is_ascii_alphanumeric())
                    .next()
                    .unwrap(),
            )
        })
        .collect();
    assert!(
        kinds.len() > 10 && notices.len() >= 4,
        "{kinds:?} {notices:?}"
    );
    let tools = tools();
    let calc = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "calc")
        .unwrap()["description"]
        .as_str()
        .unwrap();
    let (warnings, notes) = calc.split_once("these notices").unwrap();
    for k in &kinds {
        let named = format!("`{k}`");
        let (in_warnings, in_notes) = (warnings.contains(&named), notes.contains(&named));
        assert!(in_warnings != in_notes, "{k}: named once, in one list");
        assert_eq!(in_notes, notices.contains(k), "{k}");
    }
}

#[test]
fn calc_warns_about_a_window_on_no_roof_face() {
    // Re-check of ERR-011: the window was saved and left out silently.
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let area =
        s.call_tool("calc", &json!({ "id": id })).unwrap()["quantities"]["roof_area_m2"].clone();
    // No tool places a window off the roof any more (edit::onroof); a
    // job saved before that rule, or whose walls moved from under it,
    // still carries one.
    let off = json!({ "id": id, "summary": "Window", "windows": [{ "x": -50, "y": -50, "width": 0.78, "height": 1.18 }] });
    let e = s.call_tool("set_openings", &off).unwrap_err();
    assert!(e.starts_with("object_off_roof: roof window 0"), "{e}");
    let mut p = s.store.load(&id).unwrap();
    p.windows = vec![tectora_core::model::RoofWindow {
        x: -50.0,
        y: -50.0,
        width: 0.78,
        height: 1.18,
    }];
    s.store.save(Some(id.clone()), &p).unwrap();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert_eq!(r["quantities"]["roof_area_m2"], area, "result unchanged");
    let w = &r["parts"][0]["warnings"][0];
    assert_eq!(w["kind"], "window_off_roof", "{r}");
    assert_eq!(w["item"], 0, "{r}");
    assert!(
        w["message"].as_str().unwrap().contains("roof window 0"),
        "{w}"
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 HUNT-1502: a window on no roof face beside a
/// building that calculated is named while another building of the
/// job has no roof; one over the failing building is not.
#[test]
fn set_openings_names_a_window_off_the_roof_while_another_building_fails() {
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let mut p = s.store.load(&id).unwrap();
    let mut b = p.parts[0].clone();
    b.name = "B".into();
    for (e, (x, y)) in b
        .edges
        .iter_mut()
        .zip([(40.0, 0.0), (46.0, 0.0), (46.0, 6.0), (40.0, 6.0)])
    {
        e.start = Point2::new(x, y);
        e.pitch_deg = GABLE_PITCH_DEG;
    }
    p.parts.push(b);
    s.store.save(Some(id.clone()), &p).unwrap();
    let r = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "Windows", "windows": [
                { "x": 6, "y": -5, "width": 0.78, "height": 1.18 },
                { "x": 43, "y": 3, "width": 0.78, "height": 1.18 }
            ] }),
        )
        .unwrap();
    assert!(r.to_string().contains("window_off_roof"), "{r}");
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert!(r["parts"][1]["error"].is_object(), "B has no roof: {r}");
    let warned: Vec<&Value> = r["parts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["warnings"].as_array().into_iter().flatten())
        .filter(|w| w["kind"] == "window_off_roof")
        .collect();
    assert_eq!(warned.len(), 1, "{r}");
    assert_eq!(warned[0]["item"], 0, "{r}");
    assert!(
        r["parts"][0]["warnings"]
            .as_array()
            .is_some_and(|w| w.iter().any(|w| w["kind"] == "window_off_roof")),
        "{r}"
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// ARCH-1503 / ERR-1502: the revert codes an AI acts on keep their
/// code in front, and a revert over an unreadable file says so.
#[test]
fn a_damaged_out_of_limits_revert_keeps_its_code_and_a_replaced_file_is_named() {
    let e = coded(StoreError::RevertOutOfLimitsDamaged {
        id: "j".into(),
        detail: "x".into(),
    });
    assert!(e.starts_with("revert_out_of_limits_damaged: "), "{e}");
    assert!(e.contains("cannot be read"), "{e}");
    let mut out = json!({ "reverted": true });
    replaced_note(&mut out, false);
    assert_eq!(out, json!({ "reverted": true }));
    replaced_note(&mut out, true);
    assert_eq!(out["replaced_unreadable_file"], true);
    assert!(out["note"].as_str().unwrap().contains("replaced"), "{out}");
}

#[test]
fn calc_names_the_joined_parts_by_the_jobs_numbers_after_a_far_building() {
    // Round 3 TEST-205: a far building listed before the joined pair is
    // its own group; the pair's roofs still name each other by the job's
    // numbers.
    let mut s = server();
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "far first", "summary": "Footprint",
                "parts": [
                    { "name": "Shed", "points": [[100, 0], [106, 0], [106, 4], [100, 4]] },
                    { "name": "Main", "points": [[0, 0], [12, 0], [12, 8], [0, 8]] },
                    { "name": "Wing", "points": [[10, 2], [18, 2], [18, 6], [10, 6]] }
                ]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert!(r["parts"][0].get("joined_with").is_none(), "{r}");
    assert_eq!(
        r["parts"][1]["joined_with"],
        json!([{ "part": 2, "name": "Wing" }]),
        "{r}"
    );
    assert_eq!(
        r["parts"][2]["joined_with"],
        json!([{ "part": 1, "name": "Main" }]),
        "{r}"
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_names_the_parts_a_roof_is_joined_with() {
    // ARCH-008: from the calculation's own join, not a plan guess.
    let mut s = server();
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "two", "summary": "Footprint",
                "parts": [
                    { "name": "Main", "points": [[0, 0], [12, 0], [12, 8], [0, 8]] },
                    { "name": "Wing", "points": [[10, 2], [18, 2], [18, 6], [10, 6]] },
                    { "name": "Shed", "points": [[40, 0], [46, 0], [46, 4], [40, 4]] }
                ]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert_eq!(
        r["parts"][0]["joined_with"],
        json!([{ "part": 1, "name": "Wing" }]),
        "{r}"
    );
    assert_eq!(
        r["parts"][1]["joined_with"],
        json!([{ "part": 0, "name": "Main" }])
    );
    assert!(r["parts"][2].get("joined_with").is_none());
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn bad_input_is_a_tool_error_not_a_crash() {
    let mut s = server();
    let r = s
        .handle(&json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "update_edges", "arguments": { "id": "missing", "changes": [], "summary": "x" } }
        }))
        .unwrap();
    assert_eq!(r["result"]["isError"], true);
}

#[test]
fn absurd_values_are_rejected() {
    let mut s = server();
    let err = s
        .call_tool(
            "create_project",
            &json!({
                "name": "x", "summary": "x",
                "parts": [{ "points": [[0, 0], [1e300, 0], [10, 8]] }]
            }),
        )
        .unwrap_err();
    assert!(err.contains("out of range"), "{err}");
    assert!(s.list_projects_empty());
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// BUG-2 (fix round 1): the MCP log carries the reason of a failed tool
/// but no job name, also while a report about that job is queued. (The
/// reports-folder parts of this test went with `reports_dir`, ADR 0008.)
#[test]
fn the_log_has_codes_but_no_job_names() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("tectora-mcp-r1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("logs")).unwrap();
    unsafe {
        std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg"));
        std::env::set_var("TECTORA_LOG_DIR", base.join("logs"));
    }
    tectora_core::applog::init("mcp");
    let mut s = Server::with_relay(
        Store::new(base.join("lib")).unwrap(),
        &base.join("reports"),
        None,
    );
    let id = {
        let r = s
            .call_tool(
                "create_project",
                &json!({ "name": "Tajny-Zakaznik-Dum", "summary": "s",
                "parts": [{ "points": [[0, 0], [10, 0], [10, 8], [0, 8]] }] }),
            )
            .unwrap();
        r["id"].as_str().unwrap().to_string()
    };
    let made = s
        .call_tool(
            "create_bug_report",
            &json!({ "description": "d", "id": id, "summary": "Report" }),
        )
        .unwrap();
    assert!(made["file_name"].is_string(), "{made}");
    // A failed tool leaves its reason, no arguments, no job names.
    let line = s
        .respond_line(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_project","arguments":{"id":"gibt-es-nicht"}}}"#)
        .unwrap();
    assert_eq!(line["result"]["isError"], true, "{line}");
    let log = std::fs::read_to_string(base.join("logs").join("mcp.log")).unwrap();
    let failed = log
        .lines()
        .find(|l| l.contains("tool get_project failed"))
        .expect(&log);
    let reason = failed
        .split("failed")
        .nth(1)
        .unwrap_or("")
        .trim_start_matches(':')
        .trim();
    assert!(!reason.is_empty(), "no reason in {failed:?}");
    let lower = log.to_lowercase();
    for secret in ["tajny-zakaznik", "gibt-es-nicht"] {
        assert!(!lower.contains(secret), "the log names {secret}: {log}");
    }
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn a_file_outside_the_job_folders_waits_for_the_user() {
    // ARCH-002: drawing tools, attach_file and import_job took any path.
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("tectora-mcp-file-{}", std::process::id()));
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    std::fs::create_dir_all(base.join("other")).unwrap();
    let outside = base.join("other").join("contract.pdf");
    std::fs::write(&outside, b"%PDF-1.4 not a drawing").unwrap();
    let missing = base.join("other").join("missing.pdf");
    let mut s = server();
    let id = gable_job(&mut s, 40.0);
    let words = |e: &str, p: &std::path::Path| e.replace(&p.display().to_string(), "<path>");
    let there = s
        .call_tool("drawing_info", &json!({ "path": outside }))
        .unwrap_err();
    assert!(there.contains("asks the user to allow it"), "{there}");
    let gone = s
        .call_tool("drawing_info", &json!({ "path": missing }))
        .unwrap_err();
    // No way to tell an existing file from a missing one.
    assert_eq!(words(&there, &outside), words(&gone, &missing));
    for (tool, args) in [
        ("drawing_lines", json!({ "path": outside })),
        (
            "attach_file",
            json!({ "id": id, "path": outside, "summary": "Drawing" }),
        ),
        ("import_job", json!({ "path": outside, "summary": "Job" })),
    ] {
        let e = s.call_tool(tool, &args).unwrap_err();
        assert!(e.contains("asks the user to allow it"), "{tool}: {e}");
    }
    assert!(s.store.attachments(&id).is_empty());
    // The request names the file and who asked; the user says yes.
    let asked = Settings::load();
    let req = asked.file_request.clone().unwrap();
    assert_eq!(req.purpose, "import");
    assert!(req.path.ends_with("other/contract.pdf"), "{:?}", req.path);
    Settings::update(|s| Ok(s.answer_file_request(&req.path, true))).unwrap();
    s.call_tool(
        "attach_file",
        &json!({ "id": id, "path": outside, "summary": "Drawing" }),
    )
    .unwrap();
    assert_eq!(s.store.attachments(&id).len(), 1);
    // Only that file: its neighbour still waits.
    assert!(
        s.call_tool("drawing_info", &json!({ "path": missing }))
            .is_err()
    );
    // An AI client cannot allow a file for itself.
    assert!(
        s.call_tool(
            "update_settings",
            &json!({ "allowed_files": [missing], "summary": "s" })
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn set_outline_repairs_a_part_without_edges() {
    // ERR-010: a stored part with no walls (the app flags it
    // `too_few_edges`); the tool meant to repair it must not panic.
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = server();
    let mut p = Project::new("Empty");
    p.parts.push(RoofPart {
        height: None,
        name: "A".into(),
        edges: Vec::new(),
    });
    let id = s.store.save(None, &p).unwrap();
    let r = s
        .call_tool(
            "set_outline",
            &json!({ "id": id, "part": 0, "points": [[0, 0], [5, 0], [5, 4], [0, 4]], "summary": "Outline from the drawing" }),
        )
        .unwrap();
    assert_eq!(r["parts"][0]["edges"].as_array().unwrap().len(), 4, "{r}");
    let preset = Settings::load().roof_defaults;
    assert_eq!(r["parts"][0]["edges"][0]["pitch_deg"], preset.pitch_deg);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn a_calculation_that_overruns_does_not_block_the_write() {
    // ERR-011: a write on a job that needs over a minute waited for it.
    let mut s = server();
    s.commit_timeout = std::time::Duration::from_millis(50);
    let slow = || std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(s.within(slow), None, "answers after the timeout");
    assert_eq!(s.within(|| 1), None, "no second one beside the running one");
    // Free again once the running one has finished, also after a panic
    // (the panic hook may print a backtrace first, so wait for it).
    let free_within = |s: &Server, v: u8| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(x) = s.within(move || v) {
                return Some(x);
            }
            if std::time::Instant::now() > until {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        free_within(&s, 1),
        Some(1),
        "free again when it has finished"
    );
    assert_eq!(s.within(|| -> u8 { panic!("kernel") }), None);
    assert_eq!(free_within(&s, 2), Some(2), "a panic frees it too");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

impl Server {
    fn list_projects_empty(&self) -> bool {
        self.store.list().is_empty()
    }
}

// ------------------------------------------ auto-check (plan AC 8, 11)

/// The one source of the checker agent Connect AI installs for Claude,
/// Codex and Antigravity (`crates/tectora-core/src/assistants/checker.md`),
/// read at run time so a missing file fails this test only.
fn checker_agent_body() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tectora-core/src/assistants/checker.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_checker_agent_names_no_reference_program() {
    let lower = checker_agent_body().to_lowercase();
    for word in ["dacad", "coin gmbh"] {
        assert!(!lower.contains(word), "checker.md names `{word}`");
    }
}

#[test]
fn the_checker_agent_names_only_existing_tools_and_no_write_tool_but_the_check_tools() {
    let body = checker_agent_body();
    let tools = tools();
    let names: Vec<&str> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    let check_tools = [
        "start_check",
        "report_finding",
        "finish_check",
        "cancel_check",
    ];
    // Every backticked word with a tool's shape is a tool; mode values and
    // fields are not tool-shaped (no verb prefix) and pass.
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
    ];
    for (i, quoted) in body.split('`').enumerate() {
        let word = quoted.trim();
        let is_name = i % 2 == 1
            && !word.is_empty()
            && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
        if is_name && verbs.iter().any(|v| word.starts_with(v)) {
            assert!(names.contains(&word), "checker.md: `{word}` is not a tool");
        }
    }
    for t in tools.as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        let writes = t["inputSchema"]["properties"].get("summary").is_some();
        if writes && !check_tools.contains(&name) {
            assert!(
                !body.contains(&format!("`{name}`")),
                "checker.md names the write tool `{name}`"
            );
        }
    }
    for name in ["start_check", "report_finding", "finish_check"] {
        assert!(body.contains(&format!("`{name}`")), "checker.md: {name}");
    }
    // It starts its check as a subagent, and answers in one line.
    assert!(body.contains("`subagent`"), "checker.md: mode subagent");
    assert!(body.contains("one line"), "checker.md: one-line answer");
}

/// Every property name and enum word in a JSON schema, at any depth.
fn schema_words(schema: &Value, out: &mut Vec<String>) {
    match schema {
        Value::Object(o) => {
            if let Some(Value::Object(props)) = o.get("properties") {
                out.extend(props.keys().cloned());
            }
            if let Some(Value::Array(e)) = o.get("enum") {
                out.extend(e.iter().filter_map(Value::as_str).map(str::to_string));
            }
            for v in o.values() {
                schema_words(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| schema_words(v, out)),
        _ => {}
    }
}

/// fix-r2 A2 (TEST-001): every backticked word of `checker.md` is a
/// registered tool, an argument or enum value of the check tools' input
/// schemas, a field the check tools' answers really carry (taken from a
/// real `start_check`, `report_finding` and `finish_check`), or on the
/// short list below. A renamed tool, argument or field fails here.
#[test]
fn every_backticked_word_of_the_checker_agent_is_a_tool_an_argument_or_an_answer_field() {
    use super::session::{answers, call, check_id, checked_job, cleanup, report, server};
    let body = checker_agent_body();
    let tools = tools();
    let check_tools = [
        "start_check",
        "report_finding",
        "finish_check",
        "cancel_check",
    ];
    let mut known: Vec<String> = Vec::new();
    for t in tools.as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        known.push(name.to_string());
        if check_tools.contains(&name) {
            schema_words(&t["inputSchema"], &mut known);
        }
    }
    // The fields of the answers, from a real subagent check.
    let mut s = server();
    let id = checked_job(&mut s);
    let st = call(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Checking the roof", "mode": "subagent" }),
    );
    let rep = report(&mut s, &check_id(&st), "overhang");
    let fin = call(&mut s, "finish_check", answers(&st, &["overhang"]));
    cleanup(&s);
    for answer in [&st, &rep, &fin] {
        known.extend(answer.as_object().unwrap().keys().cloned());
    }
    // Not a tool, argument or field: the MCP server's name in the AI app,
    // and the three one-line answers the agent gives its starter.
    let listed = [
        "tectora",
        "check not run: no Tectora tools",
        "check not run:",
        "check <result>: <n> open findings",
    ];
    let mut seen = 0;
    for (i, quoted) in body.split('`').enumerate() {
        if i % 2 == 0 {
            continue;
        }
        seen += 1;
        let word = quoted.trim();
        assert!(
            listed.contains(&word) || known.iter().any(|k| k == word),
            "checker.md: `{word}` is no tool, argument, enum value or answer field"
        );
    }
    assert!(seen > 10, "checker.md has {seen} backticked words");
    // The pair that starts the check: `mode` `subagent`, an argument of
    // start_check and a value of its enum.
    assert!(
        body.contains("`mode` `subagent`"),
        "checker.md: mode subagent"
    );
    let start = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "start_check")
        .unwrap();
    let mode = &start["inputSchema"]["properties"]["mode"];
    assert!(
        mode["enum"]
            .as_array()
            .is_some_and(|e| e.iter().any(|v| v == "subagent")),
        "{start:#}"
    );
    // The two fields of the one-line answer come from finish_check.
    for field in ["result", "findings_open"] {
        assert!(body.contains(&format!("`{field}`")), "checker.md: {field}");
        assert!(fin.get(field).is_some(), "finish_check: {field}: {fin:#}");
    }
}

#[test]
fn the_checker_agent_is_a_thin_launcher_and_its_rules_stay_in_the_guide() {
    // The heavy text has one home (the guide's checker topic, which
    // start_check returns as the brief): the agent body is short.
    let body = checker_agent_body();
    assert!(
        body.chars().count() < 2500,
        "checker.md has {} characters",
        body.chars().count()
    );
    assert!(!body.starts_with("---"), "the body carries no frontmatter");
    assert!(
        !body.contains("tectora-managed"),
        "the marker is not in the source"
    );
}

/// ARCH-001 (2026-12-13 r1): a server that works in the jobs folder of the
/// settings (Connect AI starts it so) follows a change of that folder: the
/// next write lands in the folder the app now shows, not the old one.
#[test]
fn a_server_on_the_settings_folder_follows_a_folder_change() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!(
        "tectora-mcp-follow-{}-{}",
        now_ms(),
        std::process::id()
    ));
    // Tests touching the settings file hold SETTINGS_FILE, so the env var is safe here.
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    let (old, new) = (base.join("libOld"), base.join("libNew"));
    let set_dir = |d: &std::path::Path| {
        Settings::update(|s| s.patched(&json!({ "projects_dir": d.to_string_lossy() }))).unwrap();
    };
    set_dir(&old);
    let mut s = Server::from_settings();
    assert_eq!(s.store.dir, old);
    let a = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "A" }),
        )
        .unwrap();
    assert!(
        old.join(format!("{}.tectora", a["id"].as_str().unwrap()))
            .exists()
    );
    // The user moves the jobs folder (Settings, or allows the AI's request).
    set_dir(&new);
    let b = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "B", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "B" }),
        )
        .unwrap();
    let file = format!("{}.tectora", b["id"].as_str().unwrap());
    assert!(new.join(&file).exists(), "B is not in the new folder");
    assert!(!old.join(&file).exists(), "B landed in the old folder");
    assert!(
        b["note"]
            .as_str()
            .unwrap()
            .contains("visible in the Tectora app"),
        "{b}"
    );
    let list = s.call_tool("list_projects", &json!({})).unwrap();
    let ids: Vec<&str> = list["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(ids, [b["id"].as_str().unwrap()], "{list}");
    let _ = std::fs::remove_dir_all(&base);
}

/// ARCH-001 (2026-12-13 r1): a server given its own folder (`--dir`) keeps
/// it, and a write there does not claim the app shows it when the app's
/// jobs folder is another one.
#[test]
fn a_write_outside_the_apps_jobs_folder_does_not_claim_to_be_visible() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!(
        "tectora-mcp-elsewhere-{}-{}",
        now_ms(),
        std::process::id()
    ));
    // Tests touching the settings file hold SETTINGS_FILE, so the env var is safe here.
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    let app = base.join("app-lib");
    Settings::update(|s| s.patched(&json!({ "projects_dir": app.to_string_lossy() }))).unwrap();
    let mut s = Server::new(Store::new(base.join("own")).unwrap());
    let r = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "A" }),
        )
        .unwrap();
    let note = r["note"].as_str().unwrap();
    assert!(!note.contains("is now visible"), "{note}");
    assert!(note.contains("own"), "{note}");
    assert_eq!(s.store.dir, base.join("own"));
    let _ = std::fs::remove_dir_all(&base);
}

/// Review r1 (ARCH-001 follow-up): a jobs folder from the settings that
/// cannot be opened fails only the tools that use the job library, and says
/// why; the settings, the guide and the bug reports still answer.
#[test]
fn a_jobs_folder_that_cannot_be_opened_fails_only_the_library_tools() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!(
        "tectora-mcp-badfolder-{}-{}",
        now_ms(),
        std::process::id()
    ));
    // Tests touching the settings file hold SETTINGS_FILE, so the env var is safe here.
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    let old = base.join("libOld");
    let set_dir = |d: &std::path::Path| {
        Settings::update(|s| s.patched(&json!({ "projects_dir": d.to_string_lossy() }))).unwrap();
    };
    set_dir(&old);
    let mut s = Server::from_settings();
    // A plain file where the folder would be: it cannot be created.
    let blocker = base.join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    // Written as a hand edit or another machine would (Settings refuses it).
    Settings::update(|s| {
        let mut n = s.clone();
        n.projects_dir = Some(blocker.join("lib"));
        Ok(n)
    })
    .unwrap();
    for tool in ["get_settings", "tectora_guide", "list_bug_reports"] {
        assert!(s.call_tool(tool, &json!({})).is_ok(), "{tool}");
    }
    let e = s.call_tool("list_projects", &json!({})).unwrap_err();
    assert!(
        e.contains("cannot be opened") && e.contains("blocker"),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A fresh folder under the temp dir and the settings file in it
/// (`TECTORA_CONFIG_DIR`); the caller holds SETTINGS_FILE.
fn settings_sandbox(tag: &str) -> std::path::PathBuf {
    let base = std::env::temp_dir().join(format!(
        "tectora-mcp-{tag}-{}-{}",
        now_ms(),
        std::process::id()
    ));
    // Tests touching the settings file hold SETTINGS_FILE, so the env var is safe here.
    unsafe { std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg")) };
    base
}

/// The user choosing the jobs folder in the app's Settings, which may write
/// over a damaged settings file (audit r3 ERR-301).
fn set_jobs_dir(d: &std::path::Path) {
    Settings::update_over_damaged(d, |s| {
        s.patched(&json!({ "projects_dir": d.to_string_lossy() }))
    })
    .unwrap();
}

/// ERR-101 (2026-12-13 r2): `tectora mcp` without `--dir` starts even when
/// the jobs folder of the settings cannot be opened at start (a share that
/// is not mounted): the library tools then name the folder, the settings,
/// the guide and the bug reports answer.
#[test]
fn a_server_starts_when_the_settings_folder_cannot_be_opened() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("badstart");
    std::fs::create_dir_all(&base).unwrap();
    let blocker = base.join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    // Written as a hand edit or another machine would (Settings refuses it).
    Settings::update(|s| {
        let mut n = s.clone();
        n.projects_dir = Some(blocker.join("lib"));
        Ok(n)
    })
    .unwrap();
    let mut s = Server::from_settings();
    for tool in ["get_settings", "tectora_guide", "list_bug_reports"] {
        assert!(s.call_tool(tool, &json!({})).is_ok(), "{tool}");
    }
    let e = s.call_tool("list_projects", &json!({})).unwrap_err();
    assert!(
        e.contains("cannot be opened") && e.contains("blocker"),
        "{e}"
    );
    // The folder becomes usable (the share is mounted): the server opens it.
    let good = base.join("good");
    set_jobs_dir(&good);
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    assert!(r["projects"].is_array(), "{r}");
    assert_eq!(s.store.dir, good);
    let _ = std::fs::remove_dir_all(&base);
}

/// TEST-104 (2026-12-13 r2): every tool that needs no job library answers
/// while the jobs folder of the settings cannot be opened, the server
/// started so; `update_settings` above all, the AI's way to repair it. Once
/// the folder is good again the library tools answer from it.
#[test]
fn every_library_free_tool_answers_while_the_jobs_folder_cannot_be_opened() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("libfree");
    std::fs::create_dir_all(&base).unwrap();
    let blocker = base.join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    Settings::update(|s| {
        let mut n = s.clone();
        n.projects_dir = Some(blocker.join("lib"));
        Ok(n)
    })
    .unwrap();
    let mut s = Server::from_settings();
    let good = base.join("good");
    for tool in crate::server::LIBRARY_FREE_TOOLS {
        let args = match tool {
            "update_settings" => {
                json!({ "roof_defaults": { "pitch_deg": 33 }, "summary": "Pitch default" })
            }
            _ => json!({}),
        };
        if let Err(e) = s.call_tool(tool, &args) {
            assert!(
                !e.contains("cannot be opened") && !e.contains("blocker"),
                "{tool}: {e}"
            );
        }
    }
    assert_eq!(Settings::load().roof_defaults.pitch_deg, 33.0);
    // The AI asks for another folder; the user allows it.
    s.call_tool(
        "update_settings",
        &json!({ "projects_dir": good.to_string_lossy(), "summary": "A folder that exists" }),
    )
    .unwrap();
    set_jobs_dir(&good);
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    assert!(r["projects"].is_array(), "{r}");
    assert_eq!(s.store.dir, good);
    let _ = std::fs::remove_dir_all(&base);
}

/// TEST-104 / ERR-102 (2026-12-13 r2): a server started while the settings
/// file cannot be read opens no folder (never the built-in one) and refuses
/// the library tools with the settings error until the file reads again.
#[test]
fn a_server_started_on_damaged_settings_opens_no_folder() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("damagedstart");
    let lib = base.join("lib");
    set_jobs_dir(&lib);
    std::fs::write(
        tectora_core::settings::settings_path(),
        b"{\"projects_dir\": ",
    )
    .unwrap();
    let mut s = Server::from_settings();
    assert!(!s.store_open, "opened {}", s.store.dir.display());
    let e = s.call_tool("list_projects", &json!({})).unwrap_err();
    assert!(e.contains("settings file cannot be read"), "{e}");
    assert!(s.call_tool("get_settings", &json!({})).is_ok());
    set_jobs_dir(&lib);
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    assert!(
        r["projects"].is_array() && r.get("folder_changed").is_none(),
        "{r}"
    );
    assert_eq!(s.store.dir, lib);
    let _ = std::fs::remove_dir_all(&base);
}

/// ERR-102 (2026-12-13 r2): a settings file that cannot be read does not
/// move a following server to the built-in folder: it keeps its folder,
/// refuses the library tools with the settings error, and writes nothing.
#[test]
fn a_damaged_settings_file_keeps_the_folder_and_says_so() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("damaged");
    let lib_a = base.join("jobsA");
    set_jobs_dir(&lib_a);
    let mut s = Server::from_settings();
    let a = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "A" }),
        )
        .unwrap();
    assert!(
        a["note"]
            .as_str()
            .unwrap()
            .contains("visible in the Tectora app")
    );
    let good = std::fs::read(tectora_core::settings::settings_path()).unwrap();
    std::fs::write(
        tectora_core::settings::settings_path(),
        b"{\"projects_dir\": ",
    )
    .unwrap();
    let e = s.call_tool("list_projects", &json!({})).unwrap_err();
    assert!(e.contains("settings") && e.contains("jobsA"), "{e}");
    let e = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "B", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "B" }),
        )
        .unwrap_err();
    assert!(!e.contains("visible"), "{e}");
    assert_eq!(s.store.dir, lib_a);
    let files = std::fs::read_dir(&lib_a)
        .unwrap()
        .filter(|f| {
            f.as_ref()
                .is_ok_and(|f| f.path().extension().is_some_and(|x| x == "tectora"))
        })
        .count();
    assert_eq!(files, 1, "only A is in jobsA");
    let s_get = s.call_tool("get_settings", &json!({}));
    assert!(s_get.is_ok(), "{s_get:?}");
    // Read cleanly again: the server goes on in jobsA, with no switch.
    std::fs::write(tectora_core::settings::settings_path(), good).unwrap();
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    assert_eq!(r["projects"].as_array().unwrap().len(), 1, "{r}");
    assert!(r.get("folder_changed").is_none(), "{r}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Audit r3 HUNT-203 (`set1.py`, `set2.py`): a relative jobs folder in the
/// settings file (`rel_lib`, `~/Tectora`) was opened under the server's own
/// working directory and every save said "visible in the Tectora app". It
/// is a settings error now: no folder is opened and the library tools say why.
#[test]
fn a_relative_jobs_folder_in_the_settings_opens_no_folder() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    for dir in ["rel_lib", "~/Tectora"] {
        let base = settings_sandbox("relsettings");
        std::fs::create_dir_all(base.join("cfg")).unwrap();
        std::fs::write(
            tectora_core::settings::settings_path(),
            json!({ "projects_dir": dir }).to_string(),
        )
        .unwrap();
        let mut s = Server::from_settings();
        assert!(!s.store_open, "{dir}: opened {}", s.store.dir.display());
        let e = s
            .call_tool(
                "create_project",
                &json!({ "name": "x", "parts": [], "summary": "s" }),
            )
            .unwrap_err();
        assert!(e.contains("settings file cannot be read"), "{dir}: {e}");
        assert!(e.contains("absolute"), "{dir}: {e}");
        let g = s.call_tool("get_settings", &json!({})).unwrap();
        assert!(g["effective"]["settings_error"].is_string(), "{dir}: {g}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Review r3 (readable_path): over a damaged settings file the request to
/// read a file outside the folders cannot be stored. Nothing was asked, so
/// the app is not told it was, and the AI is told to have the settings
/// repaired in the app, not pointed at the default inbox get_settings shows.
#[test]
fn a_file_outside_the_folders_over_damaged_settings_asks_nothing() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("damagedread");
    std::fs::create_dir_all(base.join("cfg")).unwrap();
    let s = server();
    std::fs::write(
        tectora_core::settings::settings_path(),
        b"{\"projects_dir\": ",
    )
    .unwrap();
    let outside = base.join("plan.pdf");
    let e = s.readable_path(&outside, "read_drawing").unwrap_err();
    assert!(e.contains("settings file cannot be read"), "{e}");
    assert!(
        e.contains("repair") || e.contains("check the settings in the app"),
        "{e}"
    );
    assert!(!e.contains("get_settings"), "{e}");
    assert!(
        s.store
            .live()
            .is_none_or(|l| l.kind.as_deref() != Some("settings")),
        "{:?}",
        s.store.live()
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
    let _ = std::fs::remove_dir_all(&base);
}

/// Audit r3 ERR-301 (`follow3.py damaged_then_update`): `update_settings`
/// over a damaged settings file wrote the defaults plus the patch, so the
/// jobs folder became the built-in one and the next call blamed the user.
/// It is refused like the library tools, and nothing is written.
#[test]
fn update_settings_over_a_damaged_settings_file_is_refused() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("damagedupdate");
    let lib_a = base.join("jobsA");
    set_jobs_dir(&lib_a);
    let mut s = Server::from_settings();
    s.call_tool(
        "create_standard_roof",
        &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "A" }),
    )
    .unwrap();
    let path = tectora_core::settings::settings_path();
    let good = std::fs::read(&path).unwrap();
    let damaged = format!("{{\"projects_dir\": {:?}, \"locale\": \"cs\"", lib_a);
    std::fs::write(&path, &damaged).unwrap();
    let refused = s.call_tool("list_projects", &json!({})).unwrap_err();
    let e = s
        .call_tool(
            "update_settings",
            &json!({ "theme": "dark", "summary": "Dark theme." }),
        )
        .unwrap_err();
    assert!(e.contains("settings file cannot be read"), "{e}");
    assert!(e.contains("jobsA") && e.contains("nothing was done"), "{e}");
    // The same words as the library tools' refusal.
    assert_eq!(e, refused);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
    assert!(!path.with_extension("json.bad").exists());
    assert_eq!(s.store.dir, lib_a);
    // Read cleanly again: still jobsA, no folder change to report.
    std::fs::write(&path, good).unwrap();
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    assert_eq!(r["projects"].as_array().unwrap().len(), 1, "{r}");
    assert!(r.get("folder_changed").is_none(), "{r}");
    let _ = std::fs::remove_dir_all(&base);
}

/// ARCH-101 (2026-12-13 r2): after the jobs folder changes, the first
/// library call by id is refused with both folders named, so a job of the
/// same id in the new folder is never changed by surprise; a call without
/// an id runs and carries `folder_changed`.
#[test]
fn the_first_call_by_id_after_a_folder_change_is_refused() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("switch");
    let (lib_a, lib_b) = (base.join("libA"), base.join("libB"));
    let create = |s: &mut Server| {
        s.call_tool(
            "create_standard_roof",
            &json!({ "name": "Novak", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "N" }),
        )
        .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    set_jobs_dir(&lib_a);
    let mut s = Server::from_settings();
    let id = create(&mut s);
    let mut other = Server::new(Store::new(lib_b.clone()).unwrap());
    assert_eq!(create(&mut other), id, "the same id in both folders");
    let file_b = lib_b.join(format!("{id}.tectora"));
    let before = std::fs::read(&file_b).unwrap();
    set_jobs_dir(&lib_b);
    let update = json!({ "id": id, "name": "Changed", "summary": "rename" });
    let e = s.call_tool("update_job", &update).unwrap_err();
    assert!(
        e.contains("jobs folder changed") && e.contains("libA") && e.contains("libB"),
        "{e}"
    );
    assert_eq!(std::fs::read(&file_b).unwrap(), before, "B's job changed");
    // Told once: the next call by id runs.
    assert!(s.call_tool("update_job", &update).is_ok());

    // A call without an id after the next switch runs and says so.
    set_jobs_dir(&lib_a);
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    let fc = &r["folder_changed"];
    assert!(
        fc["from"].as_str().unwrap().contains("libB")
            && fc["to"].as_str().unwrap().contains("libA"),
        "{r}"
    );
    let r = s.call_tool("list_projects", &json!({})).unwrap();
    assert!(r.get("folder_changed").is_none(), "{r}");
    let _ = std::fs::remove_dir_all(&base);
}

/// ARCH-102 (2026-12-13 r2): the project's own preview server (`.mcp.json`
/// sets `TECTORA_PREVIEW_LIBRARY` to its `--dir`) does not tell the agent
/// that the user cannot see its writes: the browser preview shows them.
#[test]
fn the_preview_server_does_not_call_its_writes_invisible() {
    let _settings = SETTINGS_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let base = settings_sandbox("preview");
    set_jobs_dir(&base.join("app-lib"));
    let own = base.join("preview-lib");
    let mut s = Server::new(Store::new(own.clone()).unwrap());
    // Under SETTINGS_FILE, like the settings env var.
    unsafe { std::env::set_var("TECTORA_PREVIEW_LIBRARY", &own) };
    let r = s.call_tool(
        "create_standard_roof",
        &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "A" }),
    );
    unsafe { std::env::remove_var("TECTORA_PREVIEW_LIBRARY") };
    let note = r.unwrap()["note"].as_str().unwrap().to_string();
    assert!(note.contains("visible"), "{note}");
    assert!(!note.contains("does not see"), "{note}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A building of `pts` with every wall an eave of `pitch`, eave height 3,
/// no overhang and roof material `material`, from the hip example's wall.
fn building(
    template: &tectora_core::EdgeDef,
    name: &str,
    pts: &[[f64; 2]],
    pitch: f64,
    material: u8,
) -> RoofPart {
    RoofPart {
        height: None,
        name: name.into(),
        edges: pts
            .iter()
            .map(|&[x, y]| {
                let mut e = template.clone();
                e.start = Point2::new(x, y);
                e.pitch_deg = pitch;
                e.eave_height = 3.0;
                e.overhang = 0.0;
                e.material = material;
                e.breaks.clear();
                e.direction_rad = None;
                e
            })
            .collect(),
    }
}

/// TEST-003 (review 2026-12-13 r1): MCP calc's figures are the core's, not
/// only present: totals, ridge height, hips and valleys, areas by material,
/// line codes, heights, and each building's own quantities, on a job of a
/// hipped house with a joined hipped wing and a gable garage apart in
/// another material.
#[test]
fn calc_figures_equal_the_cores() {
    let s = server();
    let mut p = tectora_core::examples::find("hip").unwrap().project();
    let t = p.parts[0].edges[0].clone();
    p.parts = vec![
        building(
            &t,
            "House",
            &[[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]],
            35.0,
            1,
        ),
        building(
            &t,
            "Wing",
            &[[10.0, 2.0], [14.0, 2.0], [14.0, 6.0], [10.0, 6.0]],
            35.0,
            1,
        ),
        building(
            &t,
            "Garage",
            &[[20.0, 0.0], [26.0, 0.0], [26.0, 5.0], [20.0, 5.0]],
            40.0,
            2,
        ),
    ];
    // The garage's short walls are gables: a ridge along it, no hips.
    for i in [1, 3] {
        p.parts[2].edges[i].pitch_deg = GABLE_PITCH_DEG;
    }
    let id = s.store.save(None, &p).unwrap();
    let mut s = s;
    let r = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let p = s.store.load(&id).unwrap();
    let geos = tectora_core::openings::generate_project(&p);
    let core = tectora_core::quantities::roof_totals_of(&geos, &p);
    let r2 = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
    let total = &r["total"];
    assert_eq!(total["roof_area_m2"], json!(r2(core.roof_area)), "{total}");
    assert_eq!(
        total["ridge_height_m"],
        json!(r2(core.ridge_height)),
        "{total}"
    );
    assert_eq!(total["hip_count"], json!(core.hip_count), "{total}");
    assert_eq!(total["valley_count"], json!(core.valley_count), "{total}");
    // The house's hip roof: ridge at eave + half its width × tan 35°.
    let ridge = 3.0 + 4.0 * 35f64.to_radians().tan();
    assert!(
        (total["ridge_height_m"].as_f64().unwrap() - r2(ridge)).abs() < 0.011,
        "{total}"
    );
    assert!(core.hip_count >= 4, "{core:?}");
    let by_material: Vec<(u64, f64)> = total["area_by_material_m2"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["material"].as_u64().unwrap(), m["area"].as_f64().unwrap()))
        .collect();
    let want: Vec<(u64, f64)> = core
        .area_by_material
        .iter()
        .map(|&(m, a)| (u64::from(m), r2(a)))
        .collect();
    assert_eq!(by_material, want);
    assert_eq!(by_material.len(), 2, "{by_material:?}");
    assert_eq!(
        total["lines_by_dacad_code_m"],
        serde_json::to_value(tectora_core::quantities::dacad_line_totals_of(&geos, &p)).unwrap()
    );
    let heights = tectora_core::quantities::heights_of(&geos, &p);
    let shown = total["heights_m"].as_array().unwrap();
    assert_eq!(shown.len(), heights.len());
    for (h, v) in heights.iter().zip(shown) {
        assert_eq!(v["part"], json!(h.part), "{v}");
        assert_eq!(v["eaves"], json!(h.eaves), "{v}");
        assert_eq!(v["pitch_breaks"], json!(h.pitch_breaks), "{v}");
        assert_eq!(v["top"], h.top.map_or(Value::Null, |t| json!(r2(t))), "{v}");
    }
    // The garage's own top: eave + 2.5 m × tan 40°.
    let garage_top = 3.0 + 2.5 * 40f64.to_radians().tan();
    assert!(
        (shown[2]["top"].as_f64().unwrap() - r2(garage_top)).abs() < 0.011,
        "{}",
        shown[2]
    );
    // Every building's own quantities, the second and third included.
    let parts = r["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 3);
    for (i, (part, geo)) in parts.iter().zip(&geos).enumerate() {
        let q = serde_json::to_value(tectora_core::quantities::part_quantities(geo)).unwrap();
        assert_eq!(part["quantities"], q, "part {i}");
    }
    assert_ne!(parts[0]["quantities"], parts[2]["quantities"]);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn calc_gives_a_house_the_same_figures_after_a_far_garage_is_added() {
    // Round 3 HUNT-202: a job of one building was calculated where it is
    // drawn and the same house in a job with a far garage from its own
    // corner; adding the garage changed the house's area by 0.5 m².
    let mut s = server();
    let r = s
        .call_tool(
            "create_project",
            &json!({
                "name": "L house", "summary": "Footprint",
                "parts": [{ "name": "House", "points": [
                    [37.5, 12.25], [44.3891, 24.7812], [37.3786, 28.6352], [34.8976, 24.1222],
                    [31.3924, 26.0493], [29.4654, 22.544], [32.9706, 20.617], [30.4895, 16.104]
                ] }]
            }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let before = s.call_tool("calc", &json!({ "id": id })).unwrap();
    s.call_tool(
        "add_shape_part",
        &json!({ "id": id, "shape": "hip", "length": 6, "width": 6, "at": [329.4654, 312.25], "summary": "Garage" }),
    )
    .unwrap();
    let after = s.call_tool("calc", &json!({ "id": id })).unwrap();
    assert_eq!(after["parts"].as_array().map(Vec::len), Some(2), "{after}");
    assert_eq!(
        after["parts"][0]["quantities"], before["parts"][0]["quantities"],
        "{before}\n{after}"
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}
