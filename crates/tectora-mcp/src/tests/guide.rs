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

// ------------------------------------------ auto-check (plan AC 11, 12)
//
// The builder starts the checker itself: a subagent with a fresh context
// named `tectora-roof-checker` (or a general one), passes only the job id
// and the user's language, waits, reads `get_check`, fixes, at most three
// checks in one go; without subagents it checks in the same chat
// (`mode` `same_chat`), recorded as not independent. A new chat stays a
// manual option, never the only way.

/// `text` with every run of white space one space and the Markdown
/// emphasis left out, so a test does not depend on line breaks.
fn flat(text: &str) -> String {
    text.replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn skill(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("integrations/skills").join(name).join("SKILL.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What the builder's check step must say, in `text` (`what` names it):
/// `mode`, the subagent `tectora-roof-checker` and not a fork, the one-line
/// answer, `get_check`, the limit of three checks and the same-chat
/// fallback (AC 12).
fn says_the_automatic_check(what: &str, text: &str) {
    let t = flat(text);
    for needle in [
        "tectora-roof-checker",
        "subagent",
        "`get_check`",
        "`same_chat`",
        "`mode`",
        // fix-r1 T2 (TEST-002): sentences, not words the text had before.
        "fork or copy of this conversation",
        "one line",
        "At most three checks in one go: the first and one after each of the two fix rounds.",
        "\"Check job `<id>` in Tectora. The user's language: `<language>`.\"",
    ] {
        assert!(t.contains(needle), "{what} does not say `{needle}`");
    }
    for gone in [
        "must not check it itself",
        "a chat must not check its own roof",
        "tell the user to open a new chat",
        "Then wait for the user",
    ] {
        assert!(!t.contains(gone), "{what} still says `{gone}`");
    }
}

#[test]
fn step_6_has_the_builder_start_the_checker_itself_and_check_in_the_same_chat_without_one() {
    let step = section("step-6");
    says_the_automatic_check("guide.md step 6", &step);
    let t = flat(&step);
    // The checker has no chat to take the user's language from: the
    // subagent's prompt names it (fix-r1 T2: the prompt, not the word).
    assert!(
        t.contains("Its whole prompt is \"Check job `<id>` in Tectora. The user's language: `<language>`.\""),
        "{t}"
    );
    // The subagent gets the job id and the language, nothing else.
    assert!(t.contains("nothing else"), "{t}");
    // The builder relies on get_check, not on what the subagent wrote.
    assert!(t.contains("not on what"), "{t}");
    // The one cancel of a check its own subagent left open.
    assert!(t.contains("`cancel_check` once"), "{t}");
    // A new chat stays an option for the user.
    assert!(t.contains("new chat"), "{t}");
}

#[test]
fn the_check_session_topic_names_the_mode_and_a_checker_with_a_fresh_context() {
    let t = flat(&section("check-session"));
    for needle in [
        "`mode`",
        "`subagent`",
        "`same_chat`",
        "`other_chat`",
        "`independent`",
        "fresh context",
    ] {
        assert!(t.contains(needle), "check-session does not say {needle}");
    }
    assert!(
        !t.contains("checked by a second AI chat"),
        "check-session still says a second AI chat checks"
    );
    // A fix round no longer needs a new chat.
    assert!(
        !t.contains("then a new check in a new chat answers"),
        "check-session: {t}"
    );
    assert!(!t.contains("Then tell the user to check the job again in a new chat."));
}

#[test]
fn the_checkers_brief_covers_a_check_in_the_chat_that_built_the_roof() {
    let brief = section("checker");
    let t = flat(&brief);
    // "You did not build it" holds only for a checker with a fresh context.
    assert!(
        !t.starts_with("You are the checker of this job. You did not build it."),
        "{t}"
    );
    for needle in ["`same_chat`", "not independent", "re-read"] {
        assert!(t.contains(needle), "the brief does not say {needle}");
    }
}

#[test]
fn the_builders_skill_starts_the_checker_itself() {
    let s = skill("tectora-roof");
    says_the_automatic_check("tectora-roof/SKILL.md", &s);
    let t = flat(&s);
    // One line per client, without a client tool name in backticks.
    for client in ["Claude", "Codex", "Antigravity"] {
        assert!(t.contains(client), "tectora-roof/SKILL.md: {client}");
    }
}

#[test]
fn the_checkers_skill_names_its_three_ways_to_run() {
    let t = flat(&skill("tectora-roof-check"));
    for mode in ["`subagent`", "`same_chat`", "`other_chat`", "`mode`"] {
        assert!(t.contains(mode), "tectora-roof-check/SKILL.md: {mode}");
    }
    assert!(
        !t.contains("Do not start a check in the chat that built the roof"),
        "tectora-roof-check/SKILL.md still forbids the same chat"
    );
    assert!(
        !t.contains("usually in a new chat after another chat built the roof"),
        "the description still names only a new chat"
    );
}

#[test]
fn the_guide_names_the_rule_for_a_check_its_own_subagent_left_open() {
    // The builder may cancel once, without the user's word, a check its own
    // subagent left open after it ended; otherwise only on the user's word.
    let t = flat(GUIDE);
    assert!(t.contains("tectora-roof-checker"), "guide.md");
    let step = flat(&section("step-6"));
    assert!(
        step.contains("Still `open`") || step.contains("still `open`"),
        "step 6 says what to do when the subagent ended with the check open: {step}"
    );
}

/// fix-r2 A3 (TEST-002): when the checker subagent answers `check not
/// run` (no Tectora tools in it, or `start_check` refused), the builder
/// checks in this chat with `same_chat`, except on a refusal that stops
/// every check.
fn says_what_to_do_when_the_check_did_not_run(what: &str, text: &str) {
    let t = flat(text);
    for needle in [
        "or it answers `check not run` (no Tectora tools in it, or `start_check` refused), or `get_check` shows no check newer than the one before, check the job yourself in this chat:",
        "`start_check` with `mode` `same_chat`",
        "A `check not run` with the refusal `check_open`, `fix_rounds_used` or `io` is the exception: stop and tell the user.",
    ] {
        assert!(t.contains(needle), "{what} does not say `{needle}`:\n{t}");
    }
}

#[test]
fn step_6_and_the_skill_fall_back_to_a_same_chat_check_when_the_check_did_not_run() {
    says_what_to_do_when_the_check_did_not_run("guide.md step 6", &section("step-6"));
    says_what_to_do_when_the_check_did_not_run("tectora-roof/SKILL.md", &skill("tectora-roof"));
}

/// fix-r2 A4 (TEST-003): after an `incomplete` check the builder finds
/// the reason in `get_check`'s `last_check.result` (the fields
/// `check_mode.rs` pins) and asks the user for what is missing, instead
/// of passing on the bare `next` code.
fn says_where_an_incomplete_checks_reason_is(what: &str, text: &str) {
    let t = flat(text);
    for needle in [
        "the reason is in `get_check`'s `last_check.result`: `missing_evidence` (`roof_plan`: no roof plan sheet, so the scale was not checked; `readings`: no readings to re-read) and the `checklist` items answered `cannot_check`, each with its `note`.",
        "Tell the user what could not be checked and why, and ask for what is missing (a readable roof plan with its dimensions, the values from the drawings); register what they give with `set_evidence` and have the job checked again the same way.",
    ] {
        assert!(t.contains(needle), "{what} does not say `{needle}`:\n{t}");
    }
    for gone in [
        "stop and tell the user what `get_check`'s `next` says",
        "`check_again` after an `incomplete` check, or a refusal `fix_rounds_used`: stop",
    ] {
        assert!(!t.contains(gone), "{what} still says `{gone}`");
    }
}

#[test]
fn step_6_and_the_skill_say_where_an_incomplete_checks_reason_is_and_what_to_ask() {
    says_where_an_incomplete_checks_reason_is("guide.md step 6", &section("step-6"));
    says_where_an_incomplete_checks_reason_is("tectora-roof/SKILL.md", &skill("tectora-roof"));
}

// ------------------------------------------------ guide-fixes (2026-12-08)

/// The `tectora_guide` tool's `role` description.
fn role_description() -> String {
    let tools = crate::tools::tools();
    let t = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "tectora_guide")
        .unwrap()
        .clone();
    t["inputSchema"]["properties"]["role"]["description"]
        .as_str()
        .unwrap()
        .to_string()
}

/// guide-fixes G1: since ADR 0012 the builder starts the checker as a
/// subagent; another chat is only the user's option. The rules for every
/// role and the guide tool's `role` say so, not that a new chat checks.
#[test]
fn the_rules_for_every_role_have_the_builder_start_the_checker_as_a_subagent() {
    let common = flat(&section("common"));
    let role = role_description();
    for (what, t) in [
        ("guide.md common", common.as_str()),
        ("role", role.as_str()),
    ] {
        for gone in [
            "checks a job another chat built",
            "in a new chat of its own",
        ] {
            assert!(!t.contains(gone), "{what} still says `{gone}`: {t}");
        }
        assert!(
            t.contains("subagent"),
            "{what} does not name the subagent: {t}"
        );
    }
    assert!(
        common
            .contains("in step 6 it starts the checker itself, as a subagent with a fresh context"),
        "{common}"
    );
    // Another chat stays the user's option.
    assert!(
        common.contains("another chat when the user asks for one"),
        "{common}"
    );
}

/// guide-fixes G2: after an incomplete check the builder finds in
/// `last_check.result.not_checked` which items were not counted as
/// checked and why, and a check incomplete only for a `finding` answered
/// with notes is not taken for a findings limit.
fn says_what_not_checked_means(what: &str, text: &str) {
    let t = flat(text);
    for needle in [
        "`not_checked` names each item the check did not count as checked, with its `reason`:",
        "`finding_only_notes` (answered `finding` with only notes of it: nothing to fix, have the job checked again the same way)",
        "When `not_checked` and `missing_evidence` are empty, a findings limit was reached: stop and tell the user.",
    ] {
        assert!(t.contains(needle), "{what} does not say `{needle}`:\n{t}");
    }
    assert!(
        !t.contains("When both are empty, a findings limit was reached"),
        "{what} still takes any other incomplete check for a findings limit"
    );
}

#[test]
fn step_6_and_the_skill_name_the_items_not_checked_and_why() {
    says_what_not_checked_means("guide.md step 6", &section("step-6"));
    says_what_not_checked_means("tectora-roof/SKILL.md", &skill("tectora-roof"));
}

/// guide-fixes G2: the checker answers an item `finding` only with a
/// warning or error of it; with only a note it answers `ok` and keeps the
/// note. The brief, the checker's skill and `finish_check` say so.
#[test]
fn the_checker_answers_finding_only_with_a_warning_or_error() {
    let rule = "Answer an item `finding` only when you reported at least one warning or error of it; if all you have is a note, answer `ok` and keep the note.";
    let brief = flat(&section("checker"));
    assert!(brief.contains(rule), "checker brief: {brief}");
    let s = flat(&skill("tectora-roof-check"));
    assert!(s.contains(rule), "tectora-roof-check/SKILL.md: {s}");
    let tools = crate::tools::tools();
    let d = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "finish_check")
        .unwrap()["description"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        d.contains("finding only where you reported a warning or error of that item (a note alone: answer ok)"),
        "{d}"
    );
    assert!(d.contains("`not_checked`"), "{d}");
}

/// guide-fixes G3: the third case of a finding (the checker is right that
/// job and drawing differ, but the drawing contradicts itself or lacks the
/// value) is never "fixed" by bending the roof; a fix's `summary` names
/// the finding; nothing reads "undecided" as "change the roof".
fn says_the_three_cases_of_a_finding(what: &str, text: &str) {
    let t = flat(text);
    for needle in [
        "the fix's `summary` names the finding",
        "the drawing contradicts itself or lacks the value: never bend the roof to it; leave the finding open, write the question for the user into the job notes (`update_job` `notes`) and tell the user.",
    ] {
        assert!(t.contains(needle), "{what} does not say `{needle}`:\n{t}");
    }
    assert!(!t.contains("undecided"), "{what} still says `undecided`");
}

#[test]
fn step_6_and_the_skill_say_what_to_do_with_a_finding_the_drawing_cannot_decide() {
    says_the_three_cases_of_a_finding("guide.md step 6", &section("step-6"));
    says_the_three_cases_of_a_finding("tectora-roof/SKILL.md", &skill("tectora-roof"));
    let t = flat(&section("check-session"));
    assert!(
        !t.contains("undecided"),
        "check-session still says `undecided`"
    );
}

/// guide-fixes G4: half the builders recorded overall dimensions and wall
/// lengths along the roof edge; the roof check measures them on the wall
/// lines. Step 6, the evidence topic, the builder's skill and
/// `set_evidence` say so, with the overhang relation.
#[test]
fn extents_and_wall_lengths_are_recorded_on_the_wall_lines() {
    let sentence = "`extent_x`, `extent_y` and `wall_length` are measured on the wall lines, not along the roof edge: a dimension of the roof edge is the wall-line value plus the overhang at both ends (roof edge 21.90 m = walls 20.42 m + 2 × 0.74 m), so record the wall-line value.";
    for (what, text) in [
        ("guide.md step 6", section("step-6")),
        ("guide.md roof-check", section("roof-check")),
        ("tectora-roof/SKILL.md", skill("tectora-roof")),
    ] {
        assert!(flat(&text).contains(sentence), "{what}: {}", flat(&text));
    }
    let tools = crate::tools::tools();
    let t = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "set_evidence")
        .unwrap();
    let d = t["description"].as_str().unwrap();
    assert!(d.contains(sentence), "{d}");
    let kind =
        t["inputSchema"]["properties"]["readings"]["items"]["properties"]["kind"]["description"]
            .as_str()
            .unwrap_or_default();
    assert!(
        kind.contains("extent_x, extent_y and wall_length on the wall lines, not the roof edge"),
        "{t:#}"
    );
}

/// guide-fixes G5: `fix_rounds_used` is 1 right after the first check that
/// found something, before any fix; the guide, the skill and `get_check`
/// say a round is counted when a check ends with open findings.
#[test]
fn fix_rounds_used_is_explained_as_counted_when_a_check_ends_with_open_findings() {
    let sentence = "`fix_rounds_used` in `get_check`'s `cycle` counts the checks that ended with open findings: it is 1 right after the first such check, before anything is fixed, because that check starts the round in which you fix.";
    for (what, text) in [
        ("guide.md step 6", section("step-6")),
        ("guide.md check-session", section("check-session")),
        ("tectora-roof/SKILL.md", skill("tectora-roof")),
    ] {
        assert!(flat(&text).contains(sentence), "{what}: {}", flat(&text));
    }
    let tools = crate::tools::tools();
    let d = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "get_check")
        .unwrap()["description"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        d.contains("fix_rounds_used: the checks of this cycle that ended with open findings, counted when such a check ends, before the fix"),
        "{d}"
    );
}

/// guide-fixes G6: a ridge label is often the top of the covering; with
/// the pitch and the eave height read from the drawing and agreeing with
/// the outline, a ridge label up to about 0.25 m above the calculated
/// ridge is a note with that explanation, not a warning, for the builder
/// (step 6 and the evidence topic) and the checker (its brief). The roof
/// check's tolerance does not change.
#[test]
fn a_ridge_label_on_top_of_the_covering_is_a_note_not_a_warning() {
    let when = "When the pitch and the eave height are read from the drawing and agree with the outline, a ridge label up to about 0.25 m above the calculated ridge is the top of the covering (ridge tiles), not a roof error:";
    let builder = "leave the roof as it is and say so in the reading's `note` and in the job notes; the checker reports it as a note.";
    let checker = "report it as a `note` with that explanation, not as a warning.";
    for (what, text, then) in [
        ("guide.md step 6", section("step-6"), builder),
        ("guide.md roof-check", section("roof-check"), builder),
        ("tectora-roof/SKILL.md", skill("tectora-roof"), builder),
        ("guide.md checker", section("checker"), checker),
        (
            "tectora-roof-check/SKILL.md",
            skill("tectora-roof-check"),
            checker,
        ),
    ] {
        let t = flat(&text);
        assert!(t.contains(&format!("{when} {then}")), "{what}: {t}");
    }
}
