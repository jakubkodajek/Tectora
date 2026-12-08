//! How a check was run (plan `target/work/auto-check/plan.md`, decision 3,
//! acceptance criteria 1, 2, 4, 5, 6 and 7): `start_check` takes an
//! optional `mode` (`subagent`, `same_chat`, `other_chat`), the check keeps
//! it, and `get_check` / `get_review` / a saved write say whether the check
//! was `independent`. The builder and its subagent share one MCP server
//! process (one client name, one session token): the freeze, the rounds
//! and the cancel rule hold for them as for two chats.
//!
//! Everything goes through `Server::call_tool`, so these tests compile
//! before `mode` exists and fail with `unknown argument mode`.

use serde_json::{Value, json};
use tectora_core::store::Store;

use super::session::{
    MINUTE, age_open_check, ai_write, allowed_during_check, answers, answers_unresolved,
    assert_code, call, check_file, check_id, check_path, checked_job, cleanup, get_check,
    job_bytes, refused, report, server, start,
};
use crate::Server;

const MODES: [&str; 3] = ["subagent", "same_chat", "other_chat"];

/// `start_check` of job `id` in `mode`.
fn start_in(s: &mut Server, id: &str, mode: &str) -> Value {
    call(
        s,
        "start_check",
        json!({ "id": id, "summary": "Checking the roof against its drawings", "mode": mode }),
    )
}

/// One whole check in `mode` with one new finding, earlier ones still open.
fn check_with_finding_in(s: &mut Server, id: &str, mode: &str) -> Value {
    let st = start_in(s, id, mode);
    report(s, &check_id(&st), "overhang");
    call(s, "finish_check", answers_unresolved(&st, &["overhang"]))
}

fn absent(v: &Value, key: &str) -> bool {
    v.get(key).is_none_or(Value::is_null)
}

// ------------------------------------------------------------------ AC 1

#[test]
fn start_check_lists_mode_with_its_three_values_and_does_not_require_it() {
    let tools = crate::tools::tools();
    let t = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "start_check")
        .unwrap();
    let mode = &t["inputSchema"]["properties"]["mode"];
    assert_eq!(mode["type"], "string", "{t:#}");
    assert_eq!(mode["enum"], json!(MODES), "{t:#}");
    let required = t["inputSchema"]["required"].as_array().unwrap();
    assert!(!required.iter().any(|r| r == "mode"), "{t:#}");
    // The description says which to pass.
    let d = t["description"].as_str().unwrap();
    for word in ["mode", "subagent", "same_chat"] {
        assert!(d.contains(word), "start_check's description: {d}");
    }
}

/// fix-r1 F6: the description does not call every check it opens
/// independent, as it also opens a same-chat check.
#[test]
fn start_check_is_not_described_as_always_independent() {
    let tools = crate::tools::tools();
    let t = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "start_check")
        .unwrap();
    let d = t["description"].as_str().unwrap();
    assert!(d.starts_with("Start a check of a job"), "{d}");
    assert!(!d.contains("Start an independent check"), "{d}");
}

#[test]
fn start_check_takes_each_mode_and_answers_with_it() {
    for mode in MODES {
        let mut s = server();
        let id = checked_job(&mut s);
        let v = start_in(&mut s, &id, mode);
        assert_eq!(v["mode"], mode, "{v:#}");
        assert!(check_id(&v).starts_with("c1-"), "{v:#}");
        assert_eq!(check_file(&s, &id)["open"]["mode"], mode);
        // A same-chat check is told it is recorded as not independent, in
        // `mode_note` (fix-r1 T1: not by a scan of the whole answer, whose
        // brief covers every mode).
        assert_eq!(
            v["mode_note"]
                .as_str()
                .is_some_and(|n| n.contains("not independent")),
            mode == "same_chat",
            "{mode}: {v:#}"
        );
        assert_eq!(v.get("mode_note").is_some(), mode == "same_chat", "{v:#}");
        // Nothing else but the brief says so.
        let mut rest = v.clone();
        let rest = rest.as_object_mut().unwrap();
        rest.remove("brief");
        rest.remove("mode_note");
        assert!(
            !Value::Object(rest.clone())
                .to_string()
                .contains("not independent"),
            "{mode}: {v:#}"
        );
        cleanup(&s);
    }
}

#[test]
fn start_check_refuses_any_other_mode_before_anything_is_written() {
    for bad in [
        json!("fork"),
        json!(""),
        json!("Subagent"),
        json!(1),
        json!(true),
    ] {
        let mut s = server();
        let id = checked_job(&mut s);
        let bytes = job_bytes(&s, &id);
        let e = refused(
            &mut s,
            "start_check",
            json!({ "id": id, "summary": "Check", "mode": bad }),
        );
        // Refused by the schema's enum, not as an unknown argument.
        assert!(!e.contains("unknown argument"), "{bad}: {e}");
        assert!(e.contains("mode"), "{bad}: {e}");
        assert!(!check_path(&s, &id).exists(), "{bad}: a check file");
        assert_eq!(job_bytes(&s, &id), bytes);
        cleanup(&s);
    }
}

#[test]
fn start_check_without_mode_works_and_answers_as_today() {
    let mut s = server();
    let id = checked_job(&mut s);
    let v = start(&mut s, &id);
    assert!(absent(&v, "mode"), "{v:#}");
    assert!(v.get("mode_note").is_none(), "{v:#}");
    let mut rest = v.clone();
    rest.as_object_mut().unwrap().remove("brief");
    assert!(!rest.to_string().contains("not independent"), "{v:#}");
    assert!(absent(&check_file(&s, &id)["open"], "mode"));
    let g = get_check(&mut s, &id);
    assert!(absent(&g, "independent"), "{g:#}");
    assert!(absent(&g["open"], "mode"), "{g:#}");
    cleanup(&s);
}

/// fix-r1 T8: `mode: null` is the same as no mode: not stated, nothing
/// stored, neither independent nor not.
#[test]
fn start_check_with_mode_null_is_a_check_without_a_stated_mode() {
    let mut s = server();
    let id = checked_job(&mut s);
    let v = call(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Check", "mode": null }),
    );
    assert!(v["check_id"].is_string(), "{v:#}");
    assert!(v.get("mode").is_none(), "{v:#}");
    assert!(v.get("mode_note").is_none(), "{v:#}");
    assert!(check_file(&s, &id)["open"].get("mode").is_none());
    let g = get_check(&mut s, &id);
    assert!(g.get("independent").is_none(), "{g:#}");
    assert!(g["open"].get("mode").is_none(), "{g:#}");
    cleanup(&s);
}

// ------------------------------------------------------------- AC 2 and 4

#[test]
fn get_check_shows_the_mode_of_the_open_and_the_last_check_and_on_its_events() {
    for mode in MODES {
        let independent = mode != "same_chat";
        let mut s = server();
        let id = checked_job(&mut s);
        let st = start_in(&mut s, &id, mode);
        let g = get_check(&mut s, &id);
        assert_eq!(g["open"]["mode"], mode, "{g:#}");
        assert_eq!(g["independent"], independent, "{mode}: {g:#}");
        call(&mut s, "finish_check", answers(&st, &[]));
        let g = get_check(&mut s, &id);
        assert_eq!(g["last_check"]["mode"], mode, "{g:#}");
        assert_eq!(g["independent"], independent, "{mode}: {g:#}");
        let events: Vec<&Value> = g["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["check"] == 1)
            .collect();
        assert!(events.len() >= 2, "{g:#}");
        assert!(events.iter().all(|e| e["mode"] == mode), "{g:#}");
        // Kept in the file after the check closed.
        assert_eq!(check_file(&s, &id)["checks"][0]["mode"], mode);
        // get_review's check says it too.
        let r = call(&mut s, "get_review", json!({ "id": id }));
        assert_eq!(r["check"]["independent"], independent, "{mode}: {r:#}");
        cleanup(&s);
    }
}

#[test]
fn a_cancelled_or_expired_check_keeps_its_mode() {
    let mut s = server();
    let id = checked_job(&mut s);
    start_in(&mut s, &id, "subagent");
    call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "The checker agent ended without finishing" }),
    );
    let g = get_check(&mut s, &id);
    assert_eq!(g["last_check"]["end"], "cancelled", "{g:#}");
    assert_eq!(g["last_check"]["mode"], "subagent", "{g:#}");
    start_in(&mut s, &id, "same_chat");
    age_open_check(&s, &id, 31 * MINUTE as i64, 31 * MINUTE as i64);
    let g = get_check(&mut s, &id);
    assert_eq!(g["last_check"]["end"], "expired", "{g:#}");
    assert_eq!(g["last_check"]["mode"], "same_chat", "{g:#}");
    cleanup(&s);
}

#[test]
fn a_write_saved_while_findings_are_open_says_whether_the_check_was_independent() {
    let mut s = server();
    let id = checked_job(&mut s);
    check_with_finding_in(&mut s, &id, "same_chat");
    let v = ai_write(&mut s, &id, 35.0).unwrap();
    assert_eq!(v["check"]["findings_open"], 1, "{v:#}");
    assert_eq!(v["check"]["independent"], false, "{v:#}");
    cleanup(&s);
}

#[test]
fn a_check_without_a_mode_is_neither_claimed_nor_denied_independent() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start(&mut s, &id);
    report(&mut s, &check_id(&st), "overhang");
    call(&mut s, "finish_check", answers(&st, &["overhang"]));
    let g = get_check(&mut s, &id);
    assert!(absent(&g, "independent"), "{g:#}");
    assert!(absent(&g["last_check"], "mode"), "{g:#}");
    let r = call(&mut s, "get_review", json!({ "id": id }));
    assert!(absent(&r["check"], "independent"), "{r:#}");
    let v = ai_write(&mut s, &id, 35.0).unwrap();
    assert!(absent(&v["check"], "independent"), "{v:#}");
    cleanup(&s);
}

/// fix-r1 F3 (BUG-2): a saved write's `check` note leaves `independent`
/// out (no null) when no mode was stated, and never calls a check by the
/// chat that built the roof "the independent check".
#[test]
fn a_saved_writes_check_note_says_independent_only_when_stated_and_true() {
    for mode in [
        None,
        Some("subagent"),
        Some("other_chat"),
        Some("same_chat"),
    ] {
        let mut s = server();
        let id = checked_job(&mut s);
        match mode {
            Some(m) => {
                check_with_finding_in(&mut s, &id, m);
            }
            None => {
                let st = start(&mut s, &id);
                report(&mut s, &check_id(&st), "overhang");
                call(&mut s, "finish_check", answers(&st, &["overhang"]));
            }
        }
        let v = ai_write(&mut s, &id, 35.0).unwrap();
        let c = &v["check"];
        assert_eq!(c["findings_open"], 1, "{mode:?}: {v:#}");
        let note = c["note"].as_str().unwrap();
        match mode {
            None => assert!(c.get("independent").is_none(), "{mode:?}: {c:#}"),
            Some(m) => assert_eq!(c["independent"], m != "same_chat", "{c:#}"),
        }
        if mode == Some("same_chat") {
            assert!(!note.contains("independent check"), "{note}");
            assert!(note.contains("not independent"), "{note}");
        } else if mode.is_none() {
            // fix-r2 A5 (ERR-001, TEST-006): with no stated mode the note
            // neither claims nor denies independence.
            assert!(!note.contains("independent"), "{mode:?}: {note}");
            assert!(note.starts_with("Findings of the check are open"), "{note}");
        } else {
            assert!(!note.contains("not independent"), "{mode:?}: {note}");
        }
        assert!(note.contains("get_check"), "{note}");
        cleanup(&s);
    }
}

/// fix-r1 F4 (BUG-3): `get_review`'s check shows `mode`, as the guide
/// says, and leaves it out (no null) when none was stated.
#[test]
fn get_reviews_check_shows_the_mode_and_leaves_it_out_when_not_stated() {
    for mode in [
        None,
        Some("subagent"),
        Some("same_chat"),
        Some("other_chat"),
    ] {
        let mut s = server();
        let id = checked_job(&mut s);
        let st = match mode {
            Some(m) => start_in(&mut s, &id, m),
            None => start(&mut s, &id),
        };
        for phase in ["open", "finished"] {
            let r = call(&mut s, "get_review", json!({ "id": id }));
            match mode {
                Some(m) => assert_eq!(r["check"]["mode"], m, "{phase}: {r:#}"),
                None => assert!(r["check"].get("mode").is_none(), "{phase}: {r:#}"),
            }
            if phase == "open" {
                call(&mut s, "finish_check", answers(&st, &[]));
            }
        }
        cleanup(&s);
    }
}

// ------------------------------------------------------------------ AC 5

#[test]
fn a_same_chat_check_with_nothing_open_passes_and_says_it_was_not_independent() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start_in(&mut s, &id, "same_chat");
    let f = call(&mut s, "finish_check", answers(&st, &[]));
    assert_eq!(f["result"], "passed", "{f:#}");
    assert_eq!(f["next"]["code"], "tell_user_passed", "{f:#}");
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "passed", "{g:#}");
    assert_eq!(g["independent"], false, "{g:#}");
    cleanup(&s);
}

#[test]
fn every_finish_refusal_and_derived_finding_is_the_same_in_every_mode() {
    // A refusal of each kind, and answers whose re-read value and count
    // differ from the job.
    type Change = Box<dyn Fn(&mut Value)>;
    let cases: Vec<(&str, Change)> = vec![
        (
            "checklist_incomplete",
            Box::new(|a: &mut Value| {
                a["checklist"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|i| i["item"] != "roof_form")
            }),
        ),
        (
            "scale_evidence",
            Box::new(|a: &mut Value| {
                let i = a["checklist"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|i| i["item"] == "scale")
                    .unwrap();
                i["dimensions"].as_array_mut().unwrap().truncate(1);
            }),
        ),
        (
            "counts_missing",
            Box::new(|a: &mut Value| {
                let i = a["checklist"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|i| i["item"] == "counts")
                    .unwrap();
                i.as_object_mut().unwrap().remove("counted");
            }),
        ),
        (
            "readings_unanswered",
            Box::new(|a: &mut Value| a["readings"] = json!([])),
        ),
    ];
    let modes: [Option<&str>; 4] = [
        None,
        Some("subagent"),
        Some("same_chat"),
        Some("other_chat"),
    ];
    let run = |mode: Option<&str>, change: &dyn Fn(&mut Value)| -> Result<Value, String> {
        let mut s = server();
        let id = checked_job(&mut s);
        let st = match mode {
            Some(m) => start_in(&mut s, &id, m),
            None => start(&mut s, &id),
        };
        let mut a = answers(&st, &[]);
        change(&mut a);
        let out = s.call_tool("finish_check", &a);
        cleanup(&s);
        out
    };
    for (code, change) in &cases {
        let base = run(None, change.as_ref()).unwrap_err();
        assert_code(&base, code);
        for mode in modes {
            let e = run(mode, change.as_ref()).unwrap_err();
            assert_eq!(e, base, "{code} in {mode:?}");
        }
    }
    let derive = |a: &mut Value| {
        a["readings"][0]["value"] = json!(3.5);
        for i in a["checklist"].as_array_mut().unwrap() {
            if i["item"] == "counts" {
                i["counted"] = json!({ "dormers": 1, "windows": 0, "chimneys": 0 });
            }
        }
    };
    let strip = |f: &Value| {
        let mut out = Vec::new();
        for d in f["derived"].as_array().cloned().unwrap_or_default() {
            out.push(json!([
                d["code"],
                d["expected"],
                d["actual"],
                d["checklist"],
                d["summary"]
            ]));
        }
        out
    };
    let base = run(None, &derive).unwrap();
    assert_eq!(strip(&base).len(), 2, "{base:#}");
    for mode in modes {
        let f = run(mode, &derive).unwrap();
        assert_eq!(strip(&f), strip(&base), "{mode:?}");
        assert_eq!(f["result"], base["result"], "{mode:?}");
    }
}

// ------------------------------------------------------------------ AC 6

#[test]
fn finish_check_tells_a_subagent_to_answer_its_starter_in_one_line() {
    let mut s = server();
    let id = checked_job(&mut s);
    let f = check_with_finding_in(&mut s, &id, "subagent");
    assert_eq!(f["next"]["code"], "tell_user_fix", "{f:#}");
    let text = f["next"]["text"].as_str().unwrap();
    assert!(text.contains("one line"), "{text}");
    assert!(text.contains("get_check"), "{text}");
    assert!(!text.contains("new chat"), "{text}");
    cleanup(&s);
}

#[test]
fn finish_check_of_another_chat_says_what_it_says_without_a_mode() {
    let texts = |mode: Option<&str>| {
        let mut s = server();
        let id = checked_job(&mut s);
        let st = match mode {
            Some(m) => start_in(&mut s, &id, m),
            None => start(&mut s, &id),
        };
        report(&mut s, &check_id(&st), "overhang");
        let f = call(&mut s, "finish_check", answers(&st, &["overhang"]));
        cleanup(&s);
        f["next"].clone()
    };
    assert_eq!(texts(Some("other_chat")), texts(None));
}

// ------------------------------------------------------------------ AC 7

/// The builder and the subagent it started: one server, one client name,
/// one session token. Every frozen write of the builder is refused.
#[test]
fn a_subagents_check_freezes_the_builders_writes_in_the_same_server() {
    let mut s = server();
    let id = checked_job(&mut s);
    start_in(&mut s, &id, "subagent");
    let bytes = job_bytes(&s, &id);
    let allowed = allowed_during_check();
    let writes: Vec<String> = crate::tools::tools()
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| {
            let p = &t["inputSchema"]["properties"];
            p.get("summary").is_some() && p.get("id").is_some()
        })
        .filter_map(|t| t["name"].as_str().map(String::from))
        .filter(|n| !allowed.contains(&n.as_str()))
        .collect();
    assert!(writes.len() > 25, "{writes:?}");
    let mut wrong = Vec::new();
    for name in &writes {
        match s.call_tool(name, &json!({ "id": id, "summary": "A change" })) {
            Ok(v) => wrong.push(format!("{name}: accepted {v}")),
            Err(e) if !e.starts_with("check_open:") => wrong.push(format!("{name}: `{e}`")),
            Err(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(job_bytes(&s, &id), bytes);
    cleanup(&s);
}

#[test]
fn subagent_checks_count_the_rounds_as_today() {
    let mut s = server();
    let id = checked_job(&mut s);
    let f1 = check_with_finding_in(&mut s, &id, "subagent");
    assert_eq!(f1["cycle"]["fix_rounds_used"], 1, "{f1:#}");
    assert!(ai_write(&mut s, &id, 35.0).is_ok());
    let f2 = check_with_finding_in(&mut s, &id, "subagent");
    assert_eq!(f2["cycle"]["fix_rounds_used"], 2, "{f2:#}");
    assert!(ai_write(&mut s, &id, 36.0).is_ok());
    let f3 = check_with_finding_in(&mut s, &id, "subagent");
    assert_eq!(f3["next"]["code"], "tell_user_handed_over", "{f3:#}");
    assert_code(&ai_write(&mut s, &id, 37.0).unwrap_err(), "fix_rounds_used");
    let e = refused(
        &mut s,
        "start_check",
        json!({ "id": id, "summary": "Check 4", "mode": "subagent" }),
    );
    assert_code(&e, "fix_rounds_used");
    cleanup(&s);
}

/// The builder may cancel, once, the check its own subagent left open: the
/// same server (token) cancels at once; a server with another token (also
/// of the same client) only after 5 minutes without a call.
#[test]
fn the_builder_cancels_its_own_subagents_open_check_at_once_another_chat_waits() {
    let mut s = server();
    let id = checked_job(&mut s);
    start_in(&mut s, &id, "subagent");
    let mut other = Server::new(Store::new(s.store.dir.clone()).unwrap());
    other.client = s.client.clone();
    let e = refused(
        &mut other,
        "cancel_check",
        json!({ "id": id, "summary": "Not needed" }),
    );
    assert_code(&e, "check_open");
    age_open_check(&s, &id, 4 * MINUTE as i64, 4 * MINUTE as i64);
    assert_code(
        &refused(
            &mut other,
            "cancel_check",
            json!({ "id": id, "summary": "Not needed" }),
        ),
        "check_open",
    );
    let c = call(
        &mut s,
        "cancel_check",
        json!({ "id": id, "summary": "The checker agent ended without finishing" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    assert_eq!(get_check(&mut s, &id)["last_check"]["mode"], "subagent");
    // The builder starts one more; another chat may end it after 5 minutes.
    start_in(&mut s, &id, "subagent");
    age_open_check(&s, &id, 6 * MINUTE as i64, 6 * MINUTE as i64);
    let c = call(
        &mut other,
        "cancel_check",
        json!({ "id": id, "summary": "Abandoned" }),
    );
    assert_eq!(c["cancelled"], true, "{c:#}");
    cleanup(&s);
}

/// The checklist answer for `name` in a `finish_check` answer.
fn item_of<'a>(a: &'a mut Value, name: &str) -> &'a mut Value {
    a["checklist"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["item"] == name)
        .unwrap()
}

/// fix-r2 A4 (TEST-003): after an incomplete subagent check the builder
/// tells the user what is missing. The reason is in `get_check`'s
/// `last_check.result`: `missing_evidence` and the checklist items
/// answered `cannot_check` with their `note` (the guide's step 6 and the
/// skill point there).
#[test]
fn an_incomplete_subagent_checks_reason_is_in_get_checks_last_check_result() {
    let mut s = server();
    let id = checked_job(&mut s);
    // Evidence replaced by none: no roof plan sheet, no readings.
    call(
        &mut s,
        "set_evidence",
        json!({ "id": id, "summary": "No sheets and no readings", "readings": [] }),
    );
    let st = start_in(&mut s, &id, "subagent");
    let mut a = answers(&st, &[]);
    a["readings"] = json!([]);
    let x = item_of(&mut a, "readings");
    x["result"] = json!("cannot_check");
    x["note"] = json!("the job has no readings");
    let x = item_of(&mut a, "scale");
    x["result"] = json!("cannot_check");
    x["note"] = json!("the roof plan has no dimension");
    x.as_object_mut().unwrap().remove("dimensions");
    let f = call(&mut s, "finish_check", a);
    assert_eq!(f["result"], "incomplete", "{f:#}");
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "incomplete", "{g:#}");
    assert_eq!(g["next"], "check_again", "{g:#}");
    let r = &g["last_check"]["result"];
    assert_eq!(r["incomplete"], true, "{g:#}");
    assert_eq!(
        r["missing_evidence"],
        json!(["roof_plan", "readings"]),
        "{g:#}"
    );
    let cannot: Vec<(&str, &str)> = r["checklist"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["result"] == "cannot_check")
        .map(|i| (i["item"].as_str().unwrap(), i["note"].as_str().unwrap()))
        .collect();
    assert!(
        cannot.contains(&("scale", "the roof plan has no dimension")),
        "{g:#}"
    );
    assert!(
        cannot.contains(&("readings", "the job has no readings")),
        "{g:#}"
    );
    cleanup(&s);
}

/// guide-fixes G2 (the measured case of 2026-12-08): the checker answered
/// `counts` `finding` with only a note of it, so the check ended
/// `incomplete` with no `missing_evidence` and no `cannot_check` item.
/// `get_check`'s `last_check.result.not_checked` names the item and why,
/// and `next` says it too.
#[test]
fn an_incomplete_checks_items_not_checked_and_why_are_in_get_checks_last_check_result() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start_in(&mut s, &id, "subagent");
    let c = check_id(&st);
    call(
        &mut s,
        "report_finding",
        json!({ "check_id": c, "summary": "The chimney matches the 360 mm dimension.",
                "severity": "note", "checklist": "counts" }),
    );
    let f = call(&mut s, "finish_check", answers(&st, &["counts"]));
    assert_eq!(f["result"], "incomplete", "{f:#}");
    let next = f["next"]["text"].as_str().unwrap();
    assert!(
        next.contains("counts (answered finding with only notes of it and no warning or error)"),
        "{next}"
    );
    let g = get_check(&mut s, &id);
    assert_eq!(g["state"], "incomplete", "{g:#}");
    let r = &g["last_check"]["result"];
    assert!(r.get("missing_evidence").is_none(), "{g:#}");
    assert_eq!(
        r["not_checked"],
        json!([{ "item": "counts", "reason": "finding_only_notes" }]),
        "{g:#}"
    );
    cleanup(&s);
}

/// guide-fixes G2: a note of an item answered `ok` is accepted, as the
/// brief now says; the check passes.
#[test]
fn finish_check_takes_ok_for_an_item_with_only_a_note() {
    let mut s = server();
    let id = checked_job(&mut s);
    let st = start_in(&mut s, &id, "subagent");
    let c = check_id(&st);
    call(
        &mut s,
        "report_finding",
        json!({ "check_id": c, "summary": "The ridge label is the top of the ridge tiles.",
                "severity": "note", "checklist": "roof_check" }),
    );
    let f = call(&mut s, "finish_check", answers(&st, &[]));
    assert_eq!(f["result"], "passed", "{f:#}");
    let g = get_check(&mut s, &id);
    assert!(
        g["last_check"]["result"].get("not_checked").is_none(),
        "{g:#}"
    );
    cleanup(&s);
}

/// guide-fixes G3: the note of a write saved while findings are open
/// cannot be read as "change the roof where only the user can decide".
#[test]
fn a_saved_writes_check_note_leaves_what_the_drawing_cannot_decide_to_the_user() {
    for mode in [None, Some("subagent"), Some("same_chat")] {
        let mut s = server();
        let id = checked_job(&mut s);
        match mode {
            Some(m) => {
                check_with_finding_in(&mut s, &id, m);
            }
            None => {
                let st = start(&mut s, &id);
                report(&mut s, &check_id(&st), "overhang");
                call(&mut s, "finish_check", answers(&st, &["overhang"]));
            }
        }
        let v = ai_write(&mut s, &id, 35.0).unwrap();
        let note = v["check"]["note"].as_str().unwrap();
        assert!(!note.contains("undecided"), "{mode:?}: {note}");
        assert!(
            note.ends_with("fix those you confirm on the drawing and name the finding in each fix's summary; leave one the drawing cannot decide open, with your question in the job notes, and tell the user."),
            "{mode:?}: {note}"
        );
        cleanup(&s);
    }
}

/// guide-fixes G3: a same-chat check that leaves findings open tells the
/// chat to leave a finding the drawing cannot decide open, with its
/// question in the job notes, and to name the finding in each fix.
#[test]
fn a_same_chat_checks_fix_text_leaves_what_the_drawing_cannot_decide_to_the_user() {
    let mut s = server();
    let id = checked_job(&mut s);
    let f = check_with_finding_in(&mut s, &id, "same_chat");
    let t = f["next"]["text"].as_str().unwrap();
    assert_eq!(f["next"]["code"], "tell_user_fix", "{f:#}");
    for needle in [
        "named in its summary",
        "leave one the drawing cannot decide (it contradicts itself or lacks the value) open, with your question in the job notes, and tell the user",
    ] {
        assert!(t.contains(needle), "{t}");
    }
    cleanup(&s);
}
