//! `tectora_guide` by role, step and topic (ADR 0011, plan design 5).
//!
//! `guide.md` stays one file ([`crate::GUIDE`]); its sections are marked by
//! comment lines `<!-- guide: topic=<name> roles=builder,checker step=3
//! steps=1,2 title="…" -->`, and a section runs to the next marker. The
//! answers never contain a marker line: no argument gives the common
//! rules and an index, `role` the role's part, `step` one builder step with
//! the drawing sections marked for it (`steps=`), `topic` one section and
//! `topic: all` the whole guide.

use std::sync::LazyLock;

use crate::GUIDE;

const MARKER: &str = "<!-- guide:";

/// One section of the guide.
pub(crate) struct Section {
    pub(crate) topic: String,
    pub(crate) title: String,
    pub(crate) roles: Vec<String>,
    /// The builder step this section is (`step=`).
    pub(crate) step: Option<u8>,
    /// The builder steps this section belongs to as well (`steps=`).
    pub(crate) steps: Vec<u8>,
    /// The text, without the marker line.
    pub(crate) body: String,
}

/// The sections of `guide.md`, in order.
pub(crate) static SECTIONS: LazyLock<Vec<Section>> = LazyLock::new(|| parse(GUIDE));

fn is_marker(line: &str) -> bool {
    line.trim_start().starts_with(MARKER)
}

/// The value of `key=` in a marker line (`title` in double quotes).
fn attr(line: &str, key: &str) -> Option<String> {
    let at = line.find(&format!(" {key}="))? + key.len() + 2;
    let rest = &line[at..];
    if let Some(q) = rest.strip_prefix('"') {
        return q.split('"').next().map(str::to_string);
    }
    rest.split_whitespace().next().map(str::to_string)
}

fn numbers(v: Option<String>) -> Vec<u8> {
    v.map(|s| s.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_default()
}

pub(crate) fn parse(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in text.lines() {
        if is_marker(line) {
            out.push(Section {
                topic: attr(line, "topic").unwrap_or_default(),
                title: attr(line, "title").unwrap_or_default(),
                roles: attr(line, "roles")
                    .map(|r| r.split(',').map(str::to_string).collect())
                    .unwrap_or_default(),
                step: numbers(attr(line, "step")).first().copied(),
                steps: numbers(attr(line, "steps")),
                body: String::new(),
            });
        } else if let Some(s) = out.last_mut() {
            s.body.push_str(line);
            s.body.push('\n');
        }
    }
    out
}

/// The topic names, in order.
pub(crate) fn topics() -> Vec<&'static str> {
    SECTIONS.iter().map(|s| s.topic.as_str()).collect()
}

/// The text of `topic`, trimmed.
pub(crate) fn section(topic: &str) -> Option<&'static str> {
    SECTIONS
        .iter()
        .find(|s| s.topic == topic)
        .map(|s| s.body.trim())
}

/// The whole guide without its marker lines.
pub(crate) fn all() -> String {
    GUIDE
        .lines()
        .filter(|l| !is_marker(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The checker's brief (`start_check` returns it).
pub(crate) fn brief() -> &'static str {
    section("checker").unwrap_or_default()
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// No argument: the common rules and an index of the guide.
fn index() -> String {
    let mut out = String::from(
        "## How to read this guide\n\n\
         Call `tectora_guide` again with what you need next:\n\
         - building a roof from drawings: `role: builder`, then `step` 1 to 6 before each step;\n\
         - asked to check a job: call `start_check` with the job `id` (its answer is your brief; `role: checker` gives the same text);\n\
         - one part of the guide: `topic` (below), or `topic: all` for the whole guide.\n\n\
         The six steps of the builder:\n",
    );
    for s in SECTIONS.iter().filter(|s| s.step.is_some()) {
        out.push_str(&format!("- `step: {}`: {}\n", s.step.unwrap_or(0), s.title));
    }
    out.push_str("\nTopics (`topic`: title; for whom; size in characters):\n");
    for s in SECTIONS.iter() {
        out.push_str(&format!(
            "- `{}`: {}; {}; {}\n",
            s.topic,
            s.title,
            s.roles.join(", "),
            s.body.trim().chars().count()
        ));
    }
    join(&[section("common").unwrap_or_default(), &out])
}

/// The answer of `tectora_guide` for its arguments (checked by the
/// caller's schema: `role` builder | checker, `step` 1 to 6, `topic` a
/// topic or `all`). The topic wins over a role; a step without a role is
/// the builder's.
pub(crate) fn answer(
    role: Option<&str>,
    step: Option<u64>,
    topic: Option<&str>,
) -> Result<String, String> {
    if let Some(t) = topic {
        if t == "all" {
            return Ok(all());
        }
        return section(t).map(str::to_string).ok_or_else(|| {
            format!(
                "guide_argument: `topic` must be one of {}, all",
                topics().join(", ")
            )
        });
    }
    if let Some(n) = step {
        if role == Some("checker") {
            return Err(
                "guide_argument: `step` is for the builder: the checker follows its brief (`role: checker`)".into(),
            );
        }
        let n = u8::try_from(n)
            .ok()
            .filter(|n| (1..=6).contains(n))
            .ok_or("guide_argument: `step` must be 1 to 6")?;
        let own = SECTIONS
            .iter()
            .find(|s| s.step == Some(n))
            .map(|s| s.body.as_str())
            .unwrap_or_default();
        let mut parts = vec![own];
        parts.extend(
            SECTIONS
                .iter()
                .filter(|s| s.steps.contains(&n))
                .map(|s| s.body.as_str()),
        );
        return Ok(join(&parts));
    }
    match role {
        None => Ok(index()),
        Some("builder") => Ok(join(&[
            section("common").unwrap_or_default(),
            section("model").unwrap_or_default(),
            section("steps").unwrap_or_default(),
            "Before each step, call `tectora_guide` with its `step` (1 to 6) for its full text; `topic` gives any other part (the index: `tectora_guide` without arguments).",
        ])),
        Some("checker") => Ok(join(&[
            section("common").unwrap_or_default(),
            section("checker").unwrap_or_default(),
        ])),
        Some(_) => Err("guide_argument: `role` must be builder or checker".into()),
    }
}
