//! `tectora_guide` by role, step and topic (plan
//! `target/work/check-session/plan.md`, design 5, acceptance criterion 10).
//!
//! `guide.md` stays one file; sections are marked by comment lines
//! `<!-- guide: topic=<name> roles=… step=… title="…" -->`, and a section
//! runs to the next marker. These tests read the markers from `GUIDE`
//! themselves and judge the tool's answers through `Server::call_tool`.
//! The answer of `tectora_guide` is a JSON string, as today.

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};

use crate::{GUIDE, Server};

const MARKER: &str = "<!-- guide:";
const CHECKLIST: [&str; 8] = [
    "scale",
    "outline",
    "eave_heights",
    "overhang",
    "roof_form",
    "counts",
    "readings",
    "roof_check",
];

fn server() -> Server {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-guide-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    Server::new(Store::new(dir).unwrap())
}

fn guide(args: Value) -> String {
    let mut s = server();
    let v = s
        .call_tool("tectora_guide", &args)
        .unwrap_or_else(|e| panic!("tectora_guide {args}: {e}"));
    let _ = std::fs::remove_dir_all(&s.store.dir);
    v.as_str()
        .unwrap_or_else(|| panic!("tectora_guide {args} answers a string: {v:#}"))
        .to_string()
}

/// The sections of `guide.md`: (topic, body without its marker line).
fn sections() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in GUIDE.lines() {
        if line.trim_start().starts_with(MARKER) {
            let topic = line
                .split_whitespace()
                .find_map(|w| w.strip_prefix("topic="))
                .unwrap_or_else(|| panic!("a marker without topic: {line}"))
                .to_string();
            out.push((topic, String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

fn section(topic: &str) -> String {
    sections()
        .into_iter()
        .find(|(t, _)| t == topic)
        .unwrap_or_else(|| panic!("guide.md has no section `{topic}`"))
        .1
}

/// `text` without its marker lines, line by line.
fn without_markers(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with(MARKER))
        .collect()
}

fn no_marker(what: &str, text: &str) {
    assert!(!text.contains(MARKER), "{what} returns a marker line");
}

#[test]
fn the_guide_starts_with_a_marker_and_its_topics_are_unique() {
    assert!(
        GUIDE.trim_start().starts_with(MARKER),
        "guide.md must start with a section marker"
    );
    let topics: Vec<String> = sections().into_iter().map(|(t, _)| t).collect();
    let mut unique = topics.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), topics.len(), "{topics:?}");
    for t in ["common", "checker", "check-session"]
        .into_iter()
        .map(String::from)
        .chain((1..=6).map(|n| format!("step-{n}")))
    {
        assert!(topics.contains(&t), "no topic `{t}` in {topics:?}");
    }
    for t in &topics {
        assert!(t != "all" && !t.is_empty(), "`{t}` cannot be a topic name");
        assert!(!section(t).trim().is_empty(), "topic `{t}` is empty");
    }
}

#[test]
fn the_guide_without_arguments_is_a_short_index_with_the_common_rules() {
    let text = guide(json!({}));
    assert!(
        text.chars().count() <= 6000,
        "{} characters",
        text.chars().count()
    );
    no_marker("{}", &text);
    assert!(
        text.contains(section("common").trim()),
        "the common rules are in the index"
    );
    for (topic, _) in sections() {
        assert!(text.contains(&topic), "the index does not name `{topic}`");
    }
    // What to call next, for both roles.
    assert!(text.contains("role"), "{text}");
    assert!(text.contains("start_check"), "{text}");
}

#[test]
fn every_builder_step_answers_with_its_own_text() {
    for n in 1..=6 {
        let text = guide(json!({ "role": "builder", "step": n }));
        no_marker(&format!("step {n}"), &text);
        assert!(
            text.contains(section(&format!("step-{n}")).trim()),
            "step {n} does not return its section"
        );
        // A step without a role is the builder's.
        assert_eq!(guide(json!({ "step": n })), text, "step {n} without role");
        // Not another step's text (TEST-007).
        for m in (1..=6).filter(|m| *m != n) {
            assert!(
                !text.contains(section(&format!("step-{m}")).trim()),
                "step {n} carries step {m}"
            );
        }
        // The sections marked for the step (`steps=`): reading drawings in
        // steps 1 and 2, from the drawing to the roof in 2 to 5, neither in
        // step 6 (merge review TEST-003).
        let tools = text.contains(section("drawing-tools").trim());
        let roof = text.contains(section("drawing-roof").trim());
        assert_eq!(tools, (1..=2).contains(&n), "step {n}: drawing-tools");
        assert_eq!(roof, (2..=5).contains(&n), "step {n}: drawing-roof");
    }
}

/// fix-r1 F9 (BUG-009): a step sent as `1.0` is step 1; a refused
/// argument carries a code, as the other refusals do.
#[test]
fn a_whole_step_as_a_float_is_that_step_and_refusals_carry_a_code() {
    assert_eq!(guide(json!({ "step": 1.0 })), guide(json!({ "step": 1 })));
    let mut s = server();
    for args in [
        json!({ "step": 7 }),
        json!({ "step": 0 }),
        json!({ "role": "checker", "step": 2 }),
    ] {
        let e = s
            .call_tool("tectora_guide", &args)
            .expect_err(&args.to_string());
        assert!(e.starts_with("guide_argument: "), "{args}: {e}");
    }
    let _ = std::fs::remove_dir_all(&s.store.dir);
    // A role or topic out of the schema's enum is refused by the schema
    // first; the guide's own answer carries the code too.
    for e in [
        crate::guide::answer(Some("inspector"), None, None).unwrap_err(),
        crate::guide::answer(None, None, Some("nothing-like-it")).unwrap_err(),
    ] {
        assert!(e.starts_with("guide_argument: "), "{e}");
    }
}

#[test]
fn the_builder_role_gives_the_common_rules_the_model_and_the_steps() {
    let text = guide(json!({ "role": "builder" }));
    no_marker("builder", &text);
    assert!(text.contains(section("common").trim()));
    assert!(text.contains(section("model").trim()));
    assert!(text.contains("step"), "{text}");
    assert!(text.len() < GUIDE.len(), "not the whole guide");
}

#[test]
fn the_checker_role_gives_the_common_rules_and_the_brief_with_every_checklist_code() {
    let text = guide(json!({ "role": "checker" }));
    no_marker("checker", &text);
    assert!(text.contains(section("common").trim()));
    assert!(text.contains(section("checker").trim()));
    let checker = section("checker");
    for code in CHECKLIST {
        assert!(
            checker.contains(&format!("`{code}`")),
            "the checker section does not name `{code}`"
        );
    }
    for tool in ["report_finding", "finish_check", "drawing_dimensions"] {
        assert!(checker.contains(&format!("`{tool}`")), "{tool}");
    }
}

#[test]
fn topic_all_is_the_whole_guide_without_markers() {
    let text = guide(json!({ "topic": "all" }));
    no_marker("all", &text);
    assert_eq!(without_markers(&text), without_markers(GUIDE));
}

#[test]
fn every_topic_answers_its_own_section_without_markers() {
    for (topic, body) in sections() {
        let text = guide(json!({ "topic": topic }));
        no_marker(&topic, &text);
        // Exactly its section, not the guide around it (TEST-007).
        assert_eq!(text.trim(), body.trim(), "topic `{topic}`");
        // The topic wins over a role.
        assert_eq!(guide(json!({ "topic": topic, "role": "checker" })), text);
    }
}

#[test]
fn start_checks_brief_is_the_checker_topic() {
    let mut s = server();
    let r = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "Sedlo", "type": "gable", "length": 10, "width": 8,
                     "pitch_deg": 40, "eave_height": 3, "summary": "start" }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let st = s
        .call_tool("start_check", &json!({ "id": id, "summary": "Checking" }))
        .unwrap_or_else(|e| panic!("start_check: {e}"));
    let brief = st["brief"].as_str().expect("brief");
    let _ = std::fs::remove_dir_all(&s.store.dir);
    no_marker("brief", brief);
    assert_eq!(brief.trim(), section("checker").trim());
    let role = guide(json!({ "role": "checker" }));
    assert!(role.contains(brief.trim()));
}

#[test]
fn a_role_step_or_topic_that_does_not_exist_is_refused() {
    let mut s = server();
    for args in [
        json!({ "role": "inspector" }),
        json!({ "step": 7 }),
        json!({ "step": 0 }),
        json!({ "topic": "nothing-like-it" }),
    ] {
        let e = s
            .call_tool("tectora_guide", &args)
            .expect_err(&args.to_string());
        assert!(!e.contains("unknown argument"), "{args}: {e}");
    }
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn the_guide_tool_offers_role_step_and_topic_and_points_a_checker_at_start_check() {
    let tools = crate::tools::tools();
    let t = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "tectora_guide")
        .unwrap();
    let props = &t["inputSchema"]["properties"];
    assert_eq!(
        props["role"]["enum"],
        json!(["builder", "checker"]),
        "{t:#}"
    );
    assert!(props["step"].is_object(), "{t:#}");
    let topics = props["topic"]["enum"].as_array().expect("topic enum");
    assert!(topics.iter().any(|v| v == "all"), "{t:#}");
    for (topic, _) in sections() {
        assert!(
            topics.iter().any(|v| v == topic.as_str()),
            "{topic} not in the enum"
        );
    }
    assert_eq!(t["annotations"]["readOnlyHint"], true);
    let d = t["description"].as_str().unwrap();
    assert!(d.contains("start_check"), "{d}");
}

#[test]
fn the_checkers_skill_names_no_write_tool_but_the_check_tools() {
    // The checker reads everything and changes nothing (Q8, design 9).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let skill =
        std::fs::read_to_string(root.join("integrations/skills/tectora-roof-check/SKILL.md"))
            .expect("integrations/skills/tectora-roof-check/SKILL.md");
    let tools = crate::tools::tools();
    let allowed = [
        "start_check",
        "report_finding",
        "finish_check",
        "cancel_check",
    ];
    for t in tools.as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        let writes = t["inputSchema"]["properties"].get("summary").is_some();
        if writes && !allowed.contains(&name) {
            assert!(
                !skill.contains(&format!("`{name}`")),
                "the checker's skill names the write tool `{name}`"
            );
        }
    }
    for name in [
        "start_check",
        "report_finding",
        "finish_check",
        "list_projects",
    ] {
        assert!(skill.contains(&format!("`{name}`")), "{name}");
    }
    assert!(
        skill.contains("checker"),
        "points at the guide's checker topic"
    );
}
