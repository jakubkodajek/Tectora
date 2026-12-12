//! The calculation group: errors, warnings and notices of the calculated
//! roof, the input notices and the inputs the calculation cannot use.

use crate::check::RoofWarning;
use crate::commands::CommandError;
use crate::model::{ProblemItem, Project};
use crate::result::RoofGeometry;

use super::{CheckItem, CheckTarget, ObjectRef, Status};

const GROUP: &str = "calc";

/// The stable name of a serde enum value (`merged_walls`).
fn code_of<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

pub(super) fn items(
    project: &Project,
    roofs: &Result<Vec<RoofGeometry>, CommandError>,
    out: &mut Vec<CheckItem>,
) {
    let geos = match roofs {
        Ok(g) => g,
        Err(e) => {
            out.push(CheckItem {
                detail: Some(e.code.to_string()),
                ..CheckItem::cannot("not_calculated", GROUP, "not_calculated")
            });
            return;
        }
    };
    let mut found = false;
    for p in project.problems() {
        found = true;
        let target = match p.item {
            ProblemItem::Part => CheckTarget {
                part: Some(p.index),
                wall: p.edge,
                ..Default::default()
            },
            other => CheckTarget {
                object: Some(ObjectRef {
                    kind: match other {
                        ProblemItem::Dormer => "dormer",
                        ProblemItem::Chimney => "chimney",
                        ProblemItem::Opening => "opening",
                        ProblemItem::Window => "window",
                        _ => "tower",
                    },
                    index: p.index,
                }),
                ..Default::default()
            },
        };
        out.push(CheckItem {
            detail: Some(p.code.to_string()),
            target: Some(target),
            ..CheckItem::new("model_problem", GROUP, Status::Warning)
        });
    }
    for (pi, g) in geos.iter().enumerate().take(project.parts.len()) {
        if let Some(e) = &g.error {
            found = true;
            out.push(CheckItem {
                detail: Some(code_of(&e.kind)),
                target: Some(CheckTarget {
                    part: Some(pi),
                    walls: (!e.edges.is_empty()).then(|| e.edges.clone()),
                    ..Default::default()
                }),
                ..CheckItem::new("calc_error", GROUP, Status::Warning)
            });
        }
        for w in &g.warnings {
            if !w.kind.is_notice() {
                found = true;
            }
            out.push(warning_item(Some(pi), w));
        }
    }
    for w in crate::check::job_warnings(project, geos) {
        if !w.kind.is_notice() {
            found = true;
        }
        out.push(warning_item(None, &w));
    }
    for n in crate::notices::input_notices(project, geos) {
        out.push(CheckItem {
            detail: Some(n.kind.to_string()),
            target: Some(CheckTarget {
                part: n.part,
                wall: n.edge,
                object: n.line.map(|index| ObjectRef {
                    kind: "manual_line",
                    index,
                }),
                ..Default::default()
            }),
            actual: Some(super::round(n.value, 3)),
            brk: n.brk,
            ..CheckItem::new("input_notice", GROUP, Status::Ok)
        });
    }
    if !found {
        out.insert(0, CheckItem::new("calc_ok", GROUP, Status::Ok));
    }
}

/// A warning (or a notice, `ok`) of the calculated roof of part `part`.
fn warning_item(part: Option<usize>, w: &RoofWarning) -> CheckItem {
    let detail = code_of(&w.kind);
    let object = if let Some(d) = w.dormer {
        Some(ObjectRef {
            kind: "dormer",
            index: d,
        })
    } else if let Some(i) = w.item {
        let kind = if detail.starts_with("window") {
            "window"
        } else if detail.starts_with("chimney") {
            "chimney"
        } else if detail.starts_with("opening") {
            "opening"
        } else if detail.starts_with("dormer") {
            "dormer"
        } else {
            "object"
        };
        Some(ObjectRef { kind, index: i })
    } else if let Some(f) = w.face {
        Some(ObjectRef {
            kind: "manual_face",
            index: f,
        })
    } else {
        w.towers.first().map(|&t| ObjectRef {
            kind: "tower",
            index: t,
        })
    };
    let (code, status) = if w.kind.is_notice() {
        ("calc_notice", Status::Ok)
    } else {
        ("calc_warning", Status::Warning)
    };
    CheckItem {
        target: Some(CheckTarget {
            part,
            walls: (!w.edges.is_empty()).then(|| w.edges.clone()),
            object,
            ..Default::default()
        }),
        actual: Some(super::round(w.value, 3)),
        detail: Some(detail),
        warning: Some(w.clone()),
        ..CheckItem::new(code, GROUP, status)
    }
}
