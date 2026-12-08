//! The check session (ADR 0011): `start_check`, `report_finding`,
//! `finish_check`, `cancel_check` and `get_check`, and the early gate of
//! the dispatch that refuses an AI write to a job under check before the
//! tool runs. The rules and the file are the core's
//! ([`tectora_core::checksession`], `Store::start_check` …); the store
//! gates every logged write under the job's lock as well.

use serde_json::{Value, json};
use tectora_core::checksession::{
    self, AnswerResult, ChecklistAnswer, ChecklistItem, Counted, Dimension, DrawingRef,
    FindingTarget, FinishInput, NewFinding, ObjectKind, ObjectTarget, RecheckAnswer, Reread,
    Severity, StoredCounts, StoredItem, StoredRoofCheck, Unit,
};

use crate::Server;
use crate::args::arg_str;
use crate::server::ToolResult;
use crate::tools::{id_prop, schema, summary_prop};

/// Write tools that change a job and are refused while the job is checked
/// or handed over (`check_open`, `fix_rounds_used`), before they run. The
/// job is named by the argument [`JOB_ARGUMENT`] gives (`id` otherwise).
/// Every write tool (one with a `summary`) is here, in
/// [`ALLOWED_DURING_CHECK`] or in [`NO_JOB_WRITES`]
/// (`every_write_tool_is_registered_for_the_check`).
pub(crate) const FROZEN_BY_CHECK: &[&str] = &[
    "update_edges",
    "set_outline",
    "add_part",
    "update_job",
    "set_openings",
    "add_object",
    "revert_last_change",
    "edit_walls",
    "transform_part",
    "transform_items",
    "place_item",
    "update_opening",
    "add_shape_part",
    "delete_items",
    "face_to_part",
    "set_part_height",
    "clear_roof",
    "set_tower",
    "add_dormer",
    "update_dormer",
    "set_manual",
    "set_roof_options",
    "roof_helper",
    "revert_to",
    "delete_project",
    "attach_file",
    "remove_file",
    "store_result",
    "set_evidence",
    "restore_offer_result",
    "restore_project",
];

/// The argument that names the job of a frozen tool whose job argument is
/// not `id` (tool, argument, how it names the job).
pub(crate) const JOB_ARGUMENT: &[(&str, &str, &str)] = &[(
    "restore_project",
    "entry",
    "a removed file goes back into the job of its trash entry",
)];

/// Write tools of a job that stay allowed while it is checked, with the
/// reason.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const ALLOWED_DURING_CHECK: &[(&str, &str)] = &[
    ("duplicate_project", "reads the job and writes a new one"),
    ("export_job", "reads the job into a bundle"),
    ("export_plan", "reads the job into a sheet"),
    ("create_bug_report", "reads the job into a report"),
    ("start_check", "a check tool"),
    ("cancel_check", "a check tool"),
    ("report_finding", "a check tool (the job by its check_id)"),
    ("finish_check", "a check tool (the job by its check_id)"),
];

/// Write tools that change no existing job, with the reason.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const NO_JOB_WRITES: &[(&str, &str)] = &[
    ("update_settings", "the user's settings"),
    ("create_standard_roof", "a new job"),
    ("create_project", "a new job"),
    ("create_from_example", "a new job"),
    ("import_job", "a new job from a bundle"),
    ("send_bug_reports", "the bug reports"),
    ("discard_bug_report", "the bug reports"),
];

/// The argument naming the job of frozen tool `name`.
pub(crate) fn job_argument(name: &str) -> &'static str {
    JOB_ARGUMENT
        .iter()
        .find(|(n, _, _)| *n == name)
        .map_or("id", |(_, arg, _)| arg)
}

const SEVERITIES: [&str; 3] = ["error", "warning", "note"];
const UNITS: [&str; 4] = ["m", "m2", "deg", "count"];
const OBJECT_KINDS: [&str; 5] = ["dormer", "chimney", "window", "opening", "tower"];
const RESULTS: [&str; 3] = ["ok", "finding", "cannot_check"];
const MODES: [&str; 3] = ["subagent", "same_chat", "other_chat"];

pub(crate) fn start_check_tool() -> Value {
    json!({
        "name": "start_check",
        "description": "Start a check of a job, as its checker (asked to \"check job …\"; find the job with list_projects). Returns the `check_id` to pass to report_finding and finish_check, the `round` of the check, the checker's `brief` (follow it), the eight `checklist` codes to answer, the job's facts, its evidence `sheets` and `readings` (where each value was read, not the value: re-read them yourself), the `earlier_findings` this check must answer, and the deterministic `roof_check`. While the check is open every AI write to the job is refused (`check_open`). The check expires 30 minutes after its last report_finding or finish_check call with the `check_id` (a refused one counts too), and 2 hours after the start at the latest. Refused `check_open` while another check is open, `fix_rounds_used` when the job's fix rounds are used, `check_newer_format`. `mode` says how you run, as the guide says: `subagent` (an agent with a fresh context that the builder started), `same_chat` (the chat that built the roof checks it itself: recorded and shown to the user as not independent) or `other_chat` (another chat than the one that built the roof); it is kept with the check and `get_check` shows it.",
        "inputSchema": schema(json!({
            "id": id_prop(),
            "summary": summary_prop(),
            "mode": {
                "type": "string",
                "enum": MODES,
                "description": "How this check runs: subagent, same_chat or other_chat."
            }
        }), &["id", "summary"]),
    })
}

pub(crate) fn report_finding_tool() -> Value {
    let point =
        json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 });
    json!({
        "name": "report_finding",
        "description": "Record one finding of your open check (`check_id` from start_check): `summary` is the finding in one sentence for the user, in the user's language. `checklist` the item it belongs to, `severity` error (the roof contradicts the drawing), warning (probably wrong, or cannot be verified) or note. `target`: what it is about, as indices from 0 (`part`, `wall` of that part, `object` {kind, index}, `reading` id, `sheet` of the evidence); Tectora keeps what it was (`was`) and later says whether it changed. `drawing` {file, page, at_sheet_mm} where you saw it; `expected` (the drawing's value) and `actual` (the job's) with their `unit`; `detail` for more. Changes nothing in the job. Refused `check_unknown`, `check_closed`, `finding_target`, `finding_file`, `finding_limit` (50 per check: finish this check, the next one continues; or the job's check file keeps no more open findings: the user accepts or reverts; the check can then no longer pass), `out_of_range`, `check_arguments` (an argument missing, misspelled or of the wrong type); a refused call saves nothing of the finding (it keeps the check from expiring).",
        "inputSchema": schema(json!({
            "check_id": { "type": "string" },
            "summary": summary_prop(),
            "severity": { "type": "string", "enum": SEVERITIES },
            "checklist": { "type": "string", "enum": checksession::checklist_codes() },
            "target": {
                "type": "object",
                "properties": {
                    "part": { "type": "integer" },
                    "wall": { "type": "integer" },
                    "object": {
                        "type": "object",
                        "properties": {
                            "kind": { "type": "string", "enum": OBJECT_KINDS },
                            "index": { "type": "integer" }
                        },
                        "required": ["kind", "index"]
                    },
                    "reading": { "type": "integer" },
                    "sheet": { "type": "integer" }
                }
            },
            "drawing": {
                "type": "object",
                "properties": {
                    "file": { "type": "string" },
                    "page": { "type": "integer" },
                    "at_sheet_mm": point
                },
                "required": ["file"]
            },
            "expected": { "type": "number" },
            "actual": { "type": "number" },
            "unit": { "type": "string", "enum": UNITS },
            "detail": { "type": "string" },
            "about": { "type": "string", "description": "A roof-check item code the finding is about, e.g. evidence_reading." }
        }), &["check_id", "summary", "severity", "checklist"]),
    })
}

pub(crate) fn finish_check_tool() -> Value {
    json!({
        "name": "finish_check",
        "description": "Finish your open check with your answers. `checklist`: every item of the brief once, `result` ok | finding | cannot_check, and its `note` naming the sheet and the values you looked at; `scale` answered ok takes two measured `dimensions` [{written_m, sheet_mm}], `counts` answered ok takes `counted` {dormers, windows, chimneys}; finding only where you reported a warning or error of that item (a note alone: answer ok). `readings`: every reading of the brief re-read at its sheet position, {id, value, text} or {id, cannot_read: true, note}. `rechecked`: every earlier finding of the brief, {finding, resolved, note}; `resolved: true` needs a note, and only a finding whose target or job (its drawings too) changed since can be resolved. Tectora compares the scale, the counts and the re-read values with the job and adds findings where they differ, then closes the check: `result` passed, findings, or incomplete (nothing open, but `scale`, `counts` or `readings` could not be checked, or were answered finding with only notes, or `readings` was answered ok with no value re-read, or a report_finding was refused finding_limit: not passed, no fix round used; get_check's `last_check.result` then lists `not_checked`, each item with its `reason`), the `cycle`, and `next`, what to tell the user. Refused, with the check left open and nothing of the answers saved (the call keeps the check from expiring): `checklist_incomplete`, `checklist_mismatch`, `scale_evidence`, `counts_missing`, `readings_unanswered`, `findings_unanswered`, `finding_unknown`, `finding_unchanged`, `out_of_range`, `check_arguments` (an argument missing, misspelled or of the wrong type), `check_closed`, `check_unknown`.",
        "inputSchema": schema(json!({
            "check_id": { "type": "string" },
            "summary": summary_prop(),
            "checklist": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "item": { "type": "string", "enum": checksession::checklist_codes() },
                        "result": { "type": "string", "enum": RESULTS },
                        "note": { "type": "string" },
                        "sheet": { "type": "integer" },
                        "dimensions": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "written_m": { "type": "number" },
                                    "sheet_mm": { "type": "number" }
                                },
                                "required": ["written_m", "sheet_mm"]
                            }
                        },
                        "counted": {
                            "type": "object",
                            "properties": {
                                "dormers": { "type": "integer" },
                                "windows": { "type": "integer" },
                                "chimneys": { "type": "integer" }
                            },
                            "required": ["dormers", "windows", "chimneys"]
                        }
                    },
                    "required": ["item", "result", "note"]
                }
            },
            "readings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "value": { "type": ["number", "null"] },
                        "text": { "type": "string" },
                        "cannot_read": { "type": "boolean" },
                        "note": { "type": "string" }
                    },
                    "required": ["id"]
                }
            },
            "rechecked": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "finding": { "type": "integer" },
                        "resolved": { "type": "boolean" },
                        "note": { "type": "string" }
                    },
                    "required": ["finding", "resolved"]
                }
            }
        }), &["check_id", "summary", "checklist"]),
    })
}

pub(crate) fn cancel_check_tool() -> Value {
    json!({
        "name": "cancel_check",
        "description": "End the open check of a job before it is finished, only when the user tells you its checker's chat was abandoned, or once when the checker subagent you started has ended and the check is still open (otherwise wait: it expires by itself 30 minutes after the checker's last call). It is recorded with your name and shown to the user. Any chat other than the one that started the check (another client, or another chat of the same app) is refused `check_open` until the check has had no call for 5 minutes: wait, or ask the user, who can end it in Tectora's AI tab. The check's findings stay, marked as from an unfinished check; it does not count as a check of the fix rounds. Refused `check_none` when no check is open.",
        "inputSchema": schema(json!({ "id": id_prop(), "summary": summary_prop() }), &["id", "summary"]),
    })
}

pub(crate) fn get_check_tool() -> Value {
    json!({
        "name": "get_check",
        "description": "The state of a job's independent check, for the builder and the checker: `state` (open, fix, handed_over, incomplete, passed, none), the open check (who, since when, when it expires; never its check_id), `design_changed` (the job changed since the open check began, or, with none open, since the last check that passed, which then reads `none` with `next` check_again), the `cycle` (fix_rounds_used: the checks of this cycle that ended with open findings, counted when such a check ends, before the fix; fix_rounds_left, handed_over), `next` (wait, fix_and_recheck, hand_to_user, check_again, none; after an incomplete check it says what that check's finish said), the `findings` with the user's `decision`, a later check's `recheck`, `target_state` (same, changed, gone, none) and `mark` (where the app marks it in the plan; a derived count_mismatch says which count in `about`), the evidence's `unsure` readings (`confirmed` when the user confirmed the value), the `last_check` (its `result` after an incomplete check: `missing_evidence` and `not_checked`, the items not counted as checked, each with its `reason`: no_roof_plan, no_readings, cannot_check, nothing_reread, finding_only_notes), the `events`, `mode` on the open check, the last check and each event of a kept check (subagent, same_chat, other_chat, as the checker declared it), `independent` (true for subagent and other_chat, false for same_chat: of the open check, else of the newest finished check; left out when not stated), how the check `file` read (ok, none, damaged, newer, unreadable), and `notice` (the check could not be updated after the user's accept, revert, save or end of the check; null when not). Reads only: it does not keep an open check from expiring.",
        "inputSchema": schema(json!({ "id": id_prop() }), &["id"]),
    })
}

/// An index argument: a whole number from 0.
fn index(v: Option<&Value>, what: &str) -> Result<Option<usize>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|n| *n <= 1_000_000)
            .map(|n| Some(n as usize))
            .ok_or_else(|| {
                format!("finding_target: `{what}` must be a whole number from 0; nothing was saved")
            }),
    }
}

/// A number argument within ±`MAX_ABS_VALUE`.
fn number(v: Option<&Value>, what: &str) -> Result<Option<f64>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite() && x.abs() <= tectora_core::model::MAX_ABS_VALUE)
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "out_of_range: `{what}` must be a finite number within ±{}; nothing was saved",
                    tectora_core::model::MAX_ABS_VALUE
                )
            }),
    }
}

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn parse_enum<T: serde::de::DeserializeOwned>(v: &Value, what: &str) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|_| format!("`{what}` is not one of its values"))
}

/// A check call's refusal for its arguments with its code: the code it
/// has (`out_of_range: …`), else `check_arguments` (ARCH-004).
fn with_code(e: String) -> String {
    let coded = e.split_once(": ").is_some_and(|(code, _)| {
        !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
    });
    if coded {
        e
    } else {
        format!("check_arguments: {e}")
    }
}

fn parse_finding(args: &Value) -> Result<NewFinding, String> {
    let severity: Severity = parse_enum(args.get("severity").unwrap_or(&Value::Null), "severity")?;
    let checklist = args
        .get("checklist")
        .and_then(Value::as_str)
        .and_then(ChecklistItem::from_code)
        .ok_or("`checklist` must be one of the checklist codes")?;
    let mut target = FindingTarget::default();
    if let Some(t) = args.get("target").filter(|v| !v.is_null()) {
        target.part = index(t.get("part"), "target.part")?;
        target.wall = index(t.get("wall"), "target.wall")?;
        target.sheet = index(t.get("sheet"), "target.sheet")?;
        target.reading = index(t.get("reading"), "target.reading")?
            .map(|r| u32::try_from(r).unwrap_or(u32::MAX));
        if let Some(o) = t.get("object").filter(|v| !v.is_null()) {
            let kind = o
                .get("kind")
                .and_then(Value::as_str)
                .and_then(ObjectKind::from_code)
                .ok_or(
                    "finding_target: `target.object.kind` is not an object kind; nothing was saved",
                )?;
            let index = index(o.get("index"), "target.object.index")?
                .ok_or("finding_target: `target.object.index` is missing; nothing was saved")?;
            target.object = Some(ObjectTarget { kind, index });
        }
    }
    let drawing = match args.get("drawing").filter(|v| !v.is_null()) {
        None => None,
        Some(d) => {
            let file = d.get("file").and_then(Value::as_str).unwrap_or_default();
            if !tectora_core::store::valid_file_name(file) {
                return Err(format!(
                    "finding_file: `drawing.file` `{}` is not a plain file name (an attached drawing, see list_files); nothing was saved",
                    tectora_core::edit::clean_line(file, 80)
                ));
            }
            let page = match d.get("page") {
                None | Some(Value::Null) => 0,
                Some(p) => p
                    .as_u64()
                    .filter(|p| *p <= u64::from(tectora_core::model::MAX_SHEET_PAGE))
                    .ok_or("out_of_range: `drawing.page` must be 0 to 9999; nothing was saved")?
                    as u32,
            };
            let at = match d.get("at_sheet_mm") {
                None | Some(Value::Null) => None,
                Some(p) => {
                    let a = p.as_array().filter(|a| a.len() == 2).ok_or(
                        "out_of_range: `drawing.at_sheet_mm` must be [x, y]; nothing was saved",
                    )?;
                    let x = number(a.first(), "drawing.at_sheet_mm")?.unwrap_or_default();
                    let y = number(a.get(1), "drawing.at_sheet_mm")?.unwrap_or_default();
                    Some([x, y])
                }
            };
            Some(DrawingRef {
                file: tectora_core::nfc::nfc(file).into_owned(),
                page,
                at_sheet_mm: at,
            })
        }
    };
    let unit: Option<Unit> = match args.get("unit") {
        None | Some(Value::Null) => None,
        Some(u) => Some(parse_enum(u, "unit")?),
    };
    let about = args
        .get("about")
        .and_then(Value::as_str)
        .map(|a| tectora_core::edit::clean_line(a, checksession::MAX_CODE_CHARS))
        .filter(|a| tectora_core::edit::has_visible(a));
    Ok(NewFinding {
        severity,
        checklist,
        summary: arg_str(args, "summary")?.to_string(),
        detail: text(args.get("detail")),
        about,
        target,
        drawing,
        expected: number(args.get("expected"), "expected")?,
        actual: number(args.get("actual"), "actual")?,
        unit,
    })
}

fn parse_finish(args: &Value) -> Result<FinishInput, String> {
    let list = |key: &str| {
        args.get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let mut checklist = Vec::new();
    for a in list("checklist") {
        let Some(item) = a
            .get("item")
            .and_then(Value::as_str)
            .and_then(ChecklistItem::from_code)
        else {
            continue;
        };
        let result: AnswerResult = parse_enum(a.get("result").unwrap_or(&Value::Null), "result")?;
        let mut dimensions = Vec::new();
        for d in a
            .get("dimensions")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            dimensions.push(Dimension {
                written_m: number(d.get("written_m"), "dimensions.written_m")?.unwrap_or(0.0),
                sheet_mm: number(d.get("sheet_mm"), "dimensions.sheet_mm")?.unwrap_or(0.0),
            });
        }
        let counted = match a.get("counted").filter(|v| !v.is_null()) {
            None => None,
            Some(c) => {
                let n = |k: &str| {
                    c.get(k)
                        .and_then(Value::as_u64)
                        .filter(|n| *n <= u64::from(checksession::MAX_COUNTED))
                        .map(|n| n as u32)
                        .ok_or_else(|| {
                            format!("out_of_range: `counted.{k}` must be a whole number from 0; nothing was saved")
                        })
                };
                Some(Counted {
                    dormers: n("dormers")?,
                    windows: n("windows")?,
                    chimneys: n("chimneys")?,
                })
            }
        };
        checklist.push(ChecklistAnswer {
            item,
            result,
            note: text(a.get("note")),
            sheet: index(a.get("sheet"), "checklist.sheet").map_err(
                |_| "out_of_range: `checklist.sheet` must be a sheet index; nothing was saved",
            )?,
            dimensions,
            counted,
        });
    }
    let mut readings = Vec::new();
    for r in list("readings") {
        let id = r
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|i| u32::try_from(i).ok())
            .ok_or("readings_unanswered: every reading needs its `id`; nothing was saved")?;
        readings.push(Reread {
            id,
            value: number(r.get("value"), &format!("readings: value of {id}"))?,
            text: text(r.get("text")),
            cannot_read: r
                .get("cannot_read")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            note: text(r.get("note")),
        });
    }
    let mut rechecked = Vec::new();
    for r in list("rechecked") {
        rechecked.push(RecheckAnswer {
            finding: r
                .get("finding")
                .and_then(Value::as_u64)
                .and_then(|i| u32::try_from(i).ok())
                .ok_or("finding_unknown: every `rechecked` answer needs its `finding` id; nothing was saved")?,
            resolved: r.get("resolved").and_then(Value::as_bool).unwrap_or(false),
            note: text(r.get("note")),
        });
    }
    Ok(FinishInput {
        summary: arg_str(args, "summary")?.to_string(),
        checklist,
        readings,
        rechecked,
    })
}

/// The compact form of `check_roof`'s answer kept with the check.
fn stored_roof_check(v: &Value) -> Option<StoredRoofCheck> {
    let counts = &v["counts"];
    let n = |k: &str| counts.get(k).and_then(Value::as_u64).unwrap_or(0);
    let line = |s: Option<&str>| {
        s.map(|s| tectora_core::edit::clean_line(s, checksession::MAX_CODE_CHARS))
    };
    Some(StoredRoofCheck {
        status: line(v["status"].as_str())?,
        counts: StoredCounts {
            ok: n("ok"),
            warning: n("warning"),
            cannot_check: n("cannot_check"),
            unsure: n("unsure"),
        },
        items: non_ok(v)
            .take(checksession::MAX_STORED_ITEMS)
            .filter_map(|i| {
                Some(StoredItem {
                    code: line(i["code"].as_str())?,
                    status: line(i["status"].as_str())?,
                    detail: i["detail"]
                        .as_str()
                        .map(|d| tectora_core::edit::clean_line(d, checksession::MAX_NOTE_CHARS)),
                    reason: line(i["reason"].as_str()),
                })
            })
            .collect(),
    })
}

fn non_ok(v: &Value) -> impl Iterator<Item = &Value> {
    v["items"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|i| i["status"] != "ok")
}

impl Server {
    /// The actor of a check tool call: the client in its checker role.
    pub(crate) fn check_actor(&self) -> String {
        let base: String = self
            .client
            .chars()
            .take(tectora_core::edit::MAX_ACTOR_CHARS)
            .collect();
        format!("{base} (check)")
    }

    /// The early gate: a write tool of [`FROZEN_BY_CHECK`] on a job under
    /// check or handed over is refused before it runs. The store gates the
    /// same writes again under the job's lock.
    pub(crate) fn check_gate(&self, name: &str, args: &Value) -> Result<(), String> {
        if !FROZEN_BY_CHECK.contains(&name) {
            return Ok(());
        }
        let Some(id) = self.job_of(name, args) else {
            return Ok(());
        };
        // A check file the system cannot read keeps every AI out with
        // the code `io` (fix-r2 G3, BUG-104).
        self.store
            .check_gate(&id, &self.client)
            .map_err(|e| match e.code() {
                "io" => format!("io: {e}"),
                _ => crate::present::coded(e),
            })
    }

    /// The job a frozen write tool changes, by its job argument.
    fn job_of(&self, name: &str, args: &Value) -> Option<String> {
        let arg = job_argument(name);
        let value = args.get(arg).and_then(Value::as_str)?;
        match arg {
            "entry" => self.store.trash_file_job(value),
            _ => Some(value.to_string()),
        }
    }

    /// The `check` field of a write saved while findings of the job are
    /// open; `None` otherwise.
    pub(crate) fn check_note(&self, id: &str) -> Option<Value> {
        let s = self.store.check_summary(id);
        (s.findings_open > 0).then(|| {
            // fix-r1 F3: `independent` only when the checker stated a mode,
            // and a check by the building chat is not called independent.
            // fix-r2 A5 (ERR-001): with no stated mode it is "the check".
            let note = match s.independent {
                Some(false) => {
                    "Findings of the check by the chat that built the roof (not independent) are open on this job: get_check lists them; fix those you confirm on the drawing and name the finding in each fix's summary; leave one the drawing cannot decide open, with your question in the job notes, and tell the user."
                }
                Some(true) => {
                    "Findings of the independent check are open on this job: get_check lists them; fix those you confirm on the drawing and name the finding in each fix's summary; leave one the drawing cannot decide open, with your question in the job notes, and tell the user."
                }
                None => {
                    "Findings of the check are open on this job: get_check lists them; fix those you confirm on the drawing and name the finding in each fix's summary; leave one the drawing cannot decide open, with your question in the job notes, and tell the user."
                }
            };
            let mut c = json!({
                "state": s.state,
                "findings_open": s.findings_open,
                "fix_rounds_left": s.fix_rounds_left,
                "note": note,
            });
            if let Some(i) = s.independent {
                c["independent"] = json!(i);
            }
            c
        })
    }

    pub(crate) fn start_check(&self, args: &Value) -> ToolResult {
        let summary = arg_str(args, "summary")?;
        // The input schema's enum refuses any other word before this runs;
        // checked again here so no other caller can store one.
        let mode = match args.get("mode") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_str()
                    .and_then(checksession::CheckMode::parse)
                    .ok_or_else(|| {
                        format!("`mode` must be one of {}, not {v}", MODES.join(", "))
                    })?,
            ),
        };
        let (id, _) = self.load(args)?;
        let actor = self.check_actor();
        let started = self
            .store
            .start_check_in(&id, &actor, &self.session, summary, mode)?;
        let p = &started.project;
        let check_id = started.check.check_id.clone();
        // The deterministic check, as check_roof gives it; a failure leaves
        // it out and never fails the start.
        let roof = self.check_roof(&json!({ "id": id })).ok();
        // Kept with the check for get_check; the brief carries it anyway.
        let roof_check_stored = match roof.as_ref().and_then(stored_roof_check) {
            Some(stored) => self.store.set_check_roof(&id, &check_id, stored).is_ok(),
            None => false,
        };
        self.publish_as(
            &actor,
            "check_started",
            Some(&p.name),
            format!("Checking “{}”", p.name),
            Some(&id),
        );
        let attached: Vec<String> = self
            .store
            .try_attachments(&id)
            .unwrap_or_default()
            .iter()
            .map(|a| tectora_core::nfc::nfc(&a.name).into_owned())
            .collect();
        let ev = p.evidence.clone().unwrap_or_default();
        let sheets: Vec<Value> = ev
            .sheets
            .iter()
            .enumerate()
            .map(|(i, s)| {
                // The scale is left out: the checker measures it itself.
                json!({
                    "sheet": i,
                    "file": s.file,
                    "page": s.page,
                    "role": s.role,
                    "title": s.title,
                    "attached": attached.iter().any(|a| *a == tectora_core::nfc::nfc(&s.file)),
                })
            })
            .collect();
        // Where each value was read, not what it was: a blind re-read.
        let readings: Vec<Value> = ev
            .readings
            .iter()
            .map(|r| {
                let mut v = json!({ "id": r.id, "kind": r.kind, "unsure": r.unsure });
                for (k, x) in [
                    ("part", r.part.map(|x| json!(x))),
                    ("wall", r.wall.map(|x| json!(x))),
                    ("sheet", r.sheet.map(|x| json!(x))),
                    ("at_sheet_mm", r.at_sheet_mm.map(|x| json!(x))),
                    ("pitch_deg", r.pitch_deg.map(|x| json!(x))),
                ] {
                    if let Some(x) = x {
                        v[k] = x;
                    }
                }
                v
            })
            .collect();
        let earlier: Vec<Value> = started
            .earlier
            .iter()
            .map(|f| {
                json!({
                    "id": f.finding.id,
                    "check": f.finding.check,
                    "source": f.finding.source,
                    "checklist": f.finding.checklist,
                    "severity": f.finding.severity,
                    "summary": f.finding.summary,
                    "code": f.finding.code,
                    "target": f.finding.target,
                    "target_state": f.target_state,
                    "decision": f.finding.decision,
                    "recheck": f.finding.recheck,
                })
            })
            .collect();
        let roof_check = roof.as_ref().map(|r| {
            json!({
                "status": r["status"],
                "counts": r["counts"],
                "items": non_ok(r).take(checksession::MAX_STORED_ITEMS).collect::<Vec<_>>(),
            })
        });
        let mut answer = json!({
            "check_id": check_id,
            "id": id,
            "round": started.round,
            "cycle": started.cycle,
            "brief": crate::guide::brief(),
            "checklist": checksession::checklist_codes(),
            "job": {
                "name": p.name,
                "number": p.job.number,
                "parts": p.parts.len(),
                "dormers": p.dormers.len(),
                "windows": p.windows.len(),
                "chimneys": p.chimneys.len(),
                "openings": p.roof_openings.len(),
                "towers": p.towers.len(),
            },
            "sheets": sheets,
            "readings": readings,
            "earlier_findings": earlier,
            "roof_check": roof_check,
            "roof_check_stored": roof_check_stored,
            "note": "Your check is open: no AI may change this job until you call finish_check. Follow the brief; pass `check_id` to report_finding and finish_check. The check expires 30 minutes after your last report_finding or finish_check call with this check_id (a refused one counts too), and 2 hours after this start at the latest.",
        });
        if let Some(m) = mode {
            answer["mode"] = json!(m.code());
            if !m.independent() {
                answer["mode_note"] = json!(
                    "This check is made by the chat that built the roof: Tectora records it as not independent and shows that to the user. Re-read every value on the sheet as if you had not seen it."
                );
            }
        }
        Ok(answer)
    }

    /// The refusal `e` of a call that did not pass the dispatch's checks
    /// of its arguments (summary, keys, input schema): for `report_finding`
    /// and `finish_check` with a `check_id` it is answered as one the tool
    /// refuses for its arguments ([`Server::touched`]: the open check is
    /// kept from idling, the refusal carries the code `check_arguments`,
    /// ARCH-004, BUG-108); other tools answer `e`.
    pub(crate) fn check_call_refused(&self, name: &str, args: &Value, e: String) -> String {
        if !matches!(name, "report_finding" | "finish_check") {
            return e;
        }
        match args.get("check_id").and_then(Value::as_str) {
            Some(check_id) => self.touched(check_id, e),
            None => with_code(e),
        }
    }

    /// The refusal `e` of a check call whose arguments did not parse: the
    /// open check of `check_id` is kept from idling (BUG-006); a handle
    /// that is not open, or a failed write, is the answer instead.
    fn touched(&self, check_id: &str, e: String) -> String {
        match self.store.touch_check(check_id) {
            Ok(()) => with_code(e),
            Err(t) => t.into(),
        }
    }

    pub(crate) fn report_finding(&self, args: &Value) -> ToolResult {
        let check_id = arg_str(args, "check_id")?;
        let finding = match parse_finding(args) {
            Ok(f) => f,
            Err(e) => return Err(self.touched(check_id, e)),
        };
        let r = self.store.report_finding(check_id, finding)?;
        let name = self.store.load(&r.id).map(|p| p.name).unwrap_or_default();
        self.publish_as(
            &r.finding.actor,
            "check_finding",
            Some(&name),
            format!("Finding in “{name}”: {}", r.finding.summary),
            Some(&r.id),
        );
        let mut out = json!({
            "id": r.id,
            "finding": r.finding,
            "findings": r.findings,
            "design_changed": r.design_changed,
        });
        if r.design_changed {
            out["note"] = json!(
                "The job changed since your check started (the user edited it): read it again (get_project) before you report more."
            );
        }
        Ok(out)
    }

    pub(crate) fn finish_check(&self, args: &Value) -> ToolResult {
        let check_id = arg_str(args, "check_id")?;
        let input = match parse_finish(args) {
            Ok(i) => i,
            Err(e) => return Err(self.touched(check_id, e)),
        };
        let actor = self.check_actor();
        let f = self.store.finish_check(check_id, input)?;
        self.publish_as(
            &actor,
            "check_finished",
            Some(&f.name),
            format!("Check of “{}” finished: {}", f.name, f.outcome.result),
            Some(&f.id),
        );
        Ok(json!({
            "id": f.id,
            "check_id": check_id,
            "result": f.outcome.result,
            "findings_open": f.outcome.findings_open,
            "derived": f.outcome.derived,
            "derived_left_out": f.outcome.derived_left_out,
            "cycle": f.outcome.cycle,
            "next": f.outcome.next,
            "design_changed": f.design_changed,
        }))
    }

    pub(crate) fn cancel_check(&self, args: &Value) -> ToolResult {
        let summary = arg_str(args, "summary")?;
        let (id, p) = self.load(args)?;
        let seq = self
            .store
            .cancel_check_in(&id, &self.client, &self.session, summary)?;
        self.live(
            "check_cancelled",
            Some(&p.name),
            format!("Ended the check of “{}”: {summary}", p.name),
            Some(&id),
        );
        let cycle = self
            .store
            .read_check(&id)
            .file()
            .unwrap_or_default()
            .cycle_view();
        Ok(json!({ "id": id, "cancelled": true, "check": seq, "cycle": cycle }))
    }

    pub(crate) fn get_check(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        let status = self.store.check_status(&id)?;
        self.live(
            "reading",
            Some(&p.name),
            format!("Reading the check of “{}”", p.name),
            Some(&id),
        );
        serde_json::to_value(status).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every write tool (one with a `summary`) is frozen while a job is
    /// checked, allowed with a reason, or changes no job: a new tool fails
    /// here until it is registered (plan design 3), whatever its job
    /// argument is called (ARCH-003, TEST-005). A frozen tool's job
    /// argument must be in its schema.
    #[test]
    fn every_write_tool_is_registered_for_the_check() {
        let tools = crate::tools::tools();
        let mut missing = Vec::new();
        for t in tools.as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            let p = &t["inputSchema"]["properties"];
            if p.get("summary").is_none() {
                continue;
            }
            let frozen = FROZEN_BY_CHECK.contains(&name);
            let allowed = ALLOWED_DURING_CHECK.iter().any(|(n, _)| *n == name);
            let no_job = NO_JOB_WRITES.iter().any(|(n, _)| *n == name);
            if [frozen, allowed, no_job].iter().filter(|x| **x).count() != 1 {
                missing.push(format!("{name}: register it in exactly one list"));
            }
            if frozen && p.get(job_argument(name)).is_none() {
                missing.push(format!(
                    "{name}: frozen, but its job argument `{}` is not in its schema (JOB_ARGUMENT)",
                    job_argument(name)
                ));
            }
        }
        assert!(missing.is_empty(), "register for the check: {missing:#?}");
        // No stale names.
        let names: Vec<String> = tools
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str().map(String::from))
            .collect();
        for n in FROZEN_BY_CHECK
            .iter()
            .chain(ALLOWED_DURING_CHECK.iter().map(|(n, _)| n))
            .chain(NO_JOB_WRITES.iter().map(|(n, _)| n))
            .chain(JOB_ARGUMENT.iter().map(|(n, _, _)| n))
        {
            assert!(names.iter().any(|x| x == n), "`{n}` is not a tool");
        }
    }

    #[test]
    fn the_checkers_actor_is_the_client_with_the_role() {
        let mut s = Server::new(tectora_core::store::Store::at(
            std::env::temp_dir().join(format!("tectora-check-actor-{}", std::process::id())),
        ));
        s.client = "x".repeat(200);
        let a = s.check_actor();
        assert!(a.ends_with(" (check)"));
        assert!(a.chars().count() <= checksession::MAX_CHECK_ACTOR_CHARS);
    }
}
