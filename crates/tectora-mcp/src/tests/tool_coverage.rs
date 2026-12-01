//! MCP tools no other test called, or called without looking at the result
//! (TEST-004): the wrapper's arguments (`ts_ms`, `example_id`, `walls`,
//! `neighbour`, `thickness`) must reach the core operation the editor uses.

use serde_json::{Value, json};
use tectora_core::edit::calc::{BuildUpEave, Target};
use tectora_core::edit::{Patches, apply_patches, calc as hc};
use tectora_core::examples::EXAMPLES;
use tectora_core::store::{Store, now_ms};

use crate::Server;

fn server() -> Server {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-coverage-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    Server::new(Store::new(dir).unwrap())
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.call_tool(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Audit 2026-11-23 UX-1501: the user's Revert of the latest of three
/// AI steps leaves the other two waiting, and `get_review` and
/// `get_history` say so to the AI.
#[test]
fn get_review_keeps_the_steps_the_user_did_not_revert() {
    use tectora_core::store::USER_ACTOR;
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    for (field, value) in [("notes", "A1"), ("customer", "A2"), ("address", "A3")] {
        call(
            &mut s,
            "update_job",
            json!({ "id": id, field: value, "summary": value }),
        );
    }
    let log = s.store.activity(&id);
    let (a1, a2) = (log[1].ts_ms, log[2].ts_ms);
    s.store.revert_last(&id, USER_ACTOR, None).unwrap();
    let review = call(&mut s, "get_review", json!({ "id": id }));
    assert_eq!(review["pending"]["count"], 2, "{review}");
    assert_eq!(review["pending"]["steps"], json!([a1, a2]));
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let waiting: Vec<bool> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["pending_review"].as_bool().unwrap())
        .collect();
    // Newest first: the revert, A3 (reverted), A2, A1, the creation.
    assert_eq!(waiting, [false, false, true, true, false]);
}

/// Audit 2026-11-24 ARCH-1602 (design A4): `get_history` says what is
/// in the design as the app's history does: A3, which the user
/// reverted, is `undone`, the revert names it by `undid_from`, every
/// entry carries `kind` (ARCH-1601) and the creation is `created`.
#[test]
fn get_history_marks_what_a_revert_undid() {
    use tectora_core::store::USER_ACTOR;
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    for (field, value) in [("notes", "A1"), ("customer", "A2"), ("address", "A3")] {
        call(
            &mut s,
            "update_job",
            json!({ "id": id, field: value, "summary": value }),
        );
    }
    let a3 = s.store.activity(&id)[3].ts_ms;
    s.store.revert_last(&id, USER_ACTOR, None).unwrap();
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let h = history.as_array().unwrap();
    assert_eq!(h.len(), 5, "{history}");
    assert!(h.iter().all(|e| e.get("kind").is_some()), "{history}");
    assert_eq!(h[0]["kind"], "revert", "{history}");
    assert_eq!(h[0]["undid_from"], json!(a3), "{history}");
    assert!(h[0].get("undone").is_none(), "{history}");
    assert_eq!(h[1]["ts_ms"], json!(a3));
    assert_eq!(h[1]["undone"], true, "{history}");
    assert_eq!(h[1]["kind"], Value::Null, "{history}");
    for e in &h[2..4] {
        assert!(e.get("undone").is_none(), "{history}");
    }
    assert_eq!(h[4]["created"], true, "{history}");
    assert!(h[..4].iter().all(|e| e.get("created").is_none()));
    // The revert taken back (MCP `revert_to` with its ts_ms): A3
    // stands again and waits, the revert is `undone`.
    let revert = h[0]["ts_ms"].clone();
    call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": revert, "summary": "Back in" }),
    );
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let h = history.as_array().unwrap();
    assert_eq!(h[1]["ts_ms"], revert);
    assert_eq!(h[1]["undone"], true, "{history}");
    assert!(h[2].get("undone").is_none(), "{history}");
    assert_eq!(h[2]["pending_review"], true, "{history}");
}

/// Audit 2026-11-24 UX-1903: the AI's `revert_to` of the user's revert
/// puts the change back, and the live status says so (`put_back`),
/// not "reverted".
#[test]
fn a_put_back_by_revert_to_is_told_as_a_put_back() {
    use tectora_core::store::USER_ACTOR;
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "AI", "summary": "AI note" }),
    );
    s.store.revert_last(&id, USER_ACTOR, None).unwrap();
    let r = s.store.activity(&id).last().unwrap().ts_ms;
    call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": r, "summary": "Note back." }),
    );
    assert_eq!(s.store.live().unwrap().kind.as_deref(), Some("put_back"));
    let a = s.store.activity(&id).last().unwrap().ts_ms;
    let first = s.store.activity(&id)[1].ts_ms;
    call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": first, "summary": "All out." }),
    );
    assert_ne!(a, s.store.activity(&id).last().unwrap().ts_ms);
    assert_eq!(
        s.store.live().unwrap().kind.as_deref(),
        Some("reverted_changes")
    );
}

/// Audit 2026-11-24 ARCH-1901 over MCP: the AI takes accepted work out,
/// makes 60 more changes (past the 50 entries a log keeps) and reverts
/// to one of them: `get_review` still waits, and `get_history` marks
/// exactly the listed steps.
#[test]
fn a_review_past_the_log_trim_still_waits_over_mcp() {
    use tectora_core::store::USER_ACTOR;
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "A1", "summary": "A1" }),
    );
    let a1 = s.store.activity(&id).last().unwrap().ts_ms;
    s.store.mark_reviewed(&id, a1).unwrap();
    call(
        &mut s,
        "revert_last_change",
        json!({ "id": id, "summary": "Out." }),
    );
    for i in 1..=60 {
        call(
            &mut s,
            "update_job",
            json!({ "id": id, "customer": format!("C{i}"), "summary": format!("C{i}") }),
        );
    }
    let old = s.store.activity(&id)[1].ts_ms;
    call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": old, "summary": "Back." }),
    );
    let review = call(&mut s, "get_review", json!({ "id": id }));
    let steps = review["pending"]["steps"]
        .as_array()
        .cloned()
        .expect("waits");
    assert!(!steps.is_empty(), "{review}");
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let marked: Vec<Value> = history
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["pending_review"] == true)
        .map(|e| e["ts_ms"].clone())
        .collect();
    let mut want = steps.clone();
    want.reverse();
    assert_eq!(marked, want, "{history}");
    // The user's Revert all ends at the accepted job.
    let since = review["pending"]["since_ts_ms"].as_u64().unwrap();
    let r = s.store.revert_review(&id, since, USER_ACTOR, None).unwrap();
    assert_eq!(
        (r.project.notes.as_str(), r.project.job.customer.as_str()),
        ("A1", "")
    );
}

/// ARCH-1701 / TEST-1708: the AI's `revert_to` of the user's revert of
/// a change the user accepted puts that change back, so it waits for
/// review: `get_review.pending` names the AI's entry, and
/// `get_history` says it put the change back.
#[test]
fn an_ais_take_back_of_the_users_revert_of_accepted_work_waits() {
    use tectora_core::store::USER_ACTOR;
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "AI note", "summary": "AI writes a note" }),
    );
    let a1 = s.store.activity(&id).last().unwrap().ts_ms;
    s.store.mark_reviewed(&id, a1).unwrap();
    s.store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(a1))
        .unwrap();
    let r = s.store.activity(&id).last().unwrap().ts_ms;
    let review = call(&mut s, "get_review", json!({ "id": id }));
    assert!(review["pending"].is_null(), "{review}");
    call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": r, "summary": "Putting my note back." }),
    );
    let tb = s.store.activity(&id).last().unwrap().ts_ms;
    let review = call(&mut s, "get_review", json!({ "id": id }));
    assert_eq!(review["pending"]["steps"], json!([tb]), "{review}");
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let h = history.as_array().unwrap();
    assert_eq!(h[0]["put_back"], json!([a1]), "{history}");
    assert_eq!(h[0]["took_out"], json!([]), "{history}");
    assert_eq!(h[0]["put_back_count"], json!(1), "{history}");
    assert_eq!(
        h[1]["took_out"],
        json!([a1]),
        "the user's revert: {history}"
    );
    assert!(h[2].get("took_out").is_none(), "a change: {history}");
    let listed = call(&mut s, "list_projects", json!({ "by_ai": true }));
    assert!(listed.to_string().contains(&id), "{listed}");
}

/// ARCH-1702 / TEST-1708: the user deletes the job while an MCP write
/// is between its read and its save: nothing is written, the AI is
/// told the job was deleted, and the job is not back in the library.
#[test]
fn a_write_raced_by_a_delete_does_not_bring_the_job_back() {
    use tectora_core::store::USER_ACTOR;
    let mut s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    let (_, before) = s.load(&json!({ "id": id })).unwrap();
    let mut next = before.clone();
    next.notes = "AI note".into();
    s.store.delete(&id, USER_ACTOR, "Deleted").unwrap();
    let e = s
        .save_onto_current(&id, &before, &next, "AI writes a note")
        .unwrap_err();
    assert!(
        e.contains("no design with id") && e.contains("deleted"),
        "{e}"
    );
    assert!(!s.store.exists(&id));
    assert!(s.store.activity(&id).is_empty());
    let listed = call(&mut s, "list_projects", json!({}));
    assert!(!listed.to_string().contains(&id), "{listed}");
    let e = s
        .call_tool(
            "update_job",
            &json!({ "id": id, "notes": "again", "summary": "Again" }),
        )
        .unwrap_err();
    assert!(e.contains("no design with id"), "{e}");
}

/// Audit r24 HUNT-2308: the user's app saves a chimney while an MCP write
/// that sets a tower over that place is between its read and its save.
/// The merged job is judged too: the tower is refused, nothing is saved,
/// and the file keeps the chimney without the tower.
#[test]
fn a_tower_merged_onto_a_chimney_saved_meanwhile_is_refused() {
    use tectora_core::geom::Point2;
    use tectora_core::store::USER_ACTOR;
    let s = server();
    let p = tectora_core::examples::find("gable").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    let (_, before) = s.load(&json!({ "id": id })).unwrap();
    let mut with_tower = before.clone();
    with_tower.towers.push(tectora_core::tower::Tower::pyramid(
        Point2::new(6.0, 2.0),
        1.5,
        4.0,
        2.0,
    ));
    // The user's save lands between the AI's read and its save.
    let mut with_chimney = before.clone();
    with_chimney.chimneys.push(tectora_core::model::Chimney {
        corners: [(5.8, 1.8), (6.2, 1.8), (6.2, 2.2), (5.8, 2.2)]
            .map(|(x, y)| Point2::new(x, y))
            .to_vec(),
        height: 9.0,
    });
    s.store
        .save_as(Some(id.clone()), &with_chimney, USER_ACTOR, "Chimney")
        .unwrap();
    let e = s
        .commit(Some(&id), Some(&before), &with_tower, "AI sets a tower")
        .unwrap_err();
    assert!(
        e.contains("was changed in the app while this change was made")
            && e.contains("tower_over_object: tower 0 would stand over chimney 0")
            && e.contains("nothing was saved"),
        "{e}"
    );
    let now = s.store.load(&id).unwrap();
    assert_eq!(now.chimneys.len(), 1);
    assert!(
        now.towers.is_empty(),
        "the tower was saved over the chimney"
    );
}

/// Audit r25 HUNT-2401: pitch breaks set on a wall here while the other
/// writer made the same wall a gable: the merged job has breaks on a plain
/// gable, which neither change alone has; refused, nothing saved.
#[test]
fn breaks_merged_onto_a_gable_saved_meanwhile_are_refused() {
    use tectora_core::store::USER_ACTOR;
    let s = server();
    let p = tectora_core::examples::find("hip").unwrap().project();
    let id = s.store.save_as(None, &p, USER_ACTOR, "Created").unwrap();
    let (_, before) = s.load(&json!({ "id": id })).unwrap();
    let mut with_breaks = before.clone();
    with_breaks.parts[0].edges[0].breaks = vec![tectora_core::model::PitchBreak {
        height: 4.5,
        pitch_deg: 20.0,
    }];
    // The other writer's `gable: true` lands between this read and save.
    let mut gable = before.clone();
    tectora_core::edit::wallrules::to_gable(&mut gable.parts[0].edges[0], false);
    s.store
        .save_as(Some(id.clone()), &gable, USER_ACTOR, "Gable")
        .unwrap();
    let e = s
        .commit(Some(&id), Some(&before), &with_breaks, "AI sets a break")
        .unwrap_err();
    assert!(
        e.contains("was changed in the app while this change was made")
            && e.contains("edge 0: break_on_gable")
            && e.contains("nothing was saved"),
        "{e}"
    );
    let now = s.store.load(&id).unwrap();
    assert!(now.parts[0].edges[0].is_gable());
    assert!(
        now.parts[0].edges[0].breaks.is_empty(),
        "the break was saved on the gable"
    );
}

fn example(s: &mut Server, example_id: &str) -> String {
    let r = call(
        s,
        "create_from_example",
        json!({ "example_id": example_id, "summary": "start" }),
    );
    r["id"].as_str().unwrap().to_string()
}

/// The patches a `roof_helper` call returned, as the core's map.
fn patches(r: &Value) -> Patches {
    r["patches"]
        .as_array()
        .unwrap_or_else(|| panic!("no patches in {r}"))
        .iter()
        .map(|p| {
            (
                p["edge"].as_u64().unwrap() as usize,
                serde_json::from_value(p["set"].clone()).unwrap(),
            )
        })
        .collect()
}

/// `patches` with only the fields that change the edge (what
/// `apply_patches` reports).
fn applied(edges: &[tectora_core::EdgeDef], patches: &Patches) -> Patches {
    let mut es = edges.to_vec();
    apply_patches(&mut es, patches)
}

/// MCP parity for "put the offer's figures back" (audit 2026-11-22
/// Design A item 3): get_history marks the recalculation the stored
/// result is, restore_offer_result puts the offer's figures back with
/// the AI's summary and nothing else, and revert_last_change can name
/// the change it expects (item 4, ERR-801).
#[test]
fn restore_offer_result_puts_only_the_offer_figures_back() {
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    // No recalculation yet: nothing to put back.
    let e = s
        .call_tool("restore_offer_result", &json!({ "id": id, "summary": "x" }))
        .unwrap_err();
    assert!(e.contains("not a recalculation"), "{e}");
    // As if engine 0.0.1 had stored figures 2 m2 off; the user accepted
    // the AI's changes and opens the offer in the app.
    let file = s.store.dir.join(format!("{id}.tectora"));
    let mut p = s.store.load(&id).unwrap();
    let offer = {
        let r = p
            .result_snapshot
            .as_mut()
            .expect("the offer stored a result");
        r.engine_version = "0.0.1".into();
        r.roof_area += 2.0;
        r.clone()
    };
    std::fs::write(&file, p.to_json().unwrap()).unwrap();
    let origins = s.store.activity_dir().join(format!("{id}.result.json"));
    let text = std::fs::read_to_string(&origins)
        .unwrap()
        .replace(tectora_core::snapshot::ENGINE_VERSION, "0.0.1");
    std::fs::write(&origins, text).unwrap();
    s.store.mark_reviewed(&id, now_ms() + 1000).unwrap();
    let done = s.store.refresh_entry(&id).unwrap().expect("recalculated");

    let history = call(&mut s, "get_history", json!({ "id": id }));
    let marked: Vec<&Value> = history
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["stored_result_recalculation"] == true)
        .collect();
    assert_eq!(marked.len(), 1, "{history}");
    assert_eq!(marked[0]["ts_ms"], done.entry_ts_ms);
    assert_eq!(marked[0]["actor"], "tectora");

    // An AI save after it stays; a stale revert_last_change is refused.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "Call the customer", "summary": "Note" }),
    );
    let e = s
        .call_tool(
            "revert_last_change",
            &json!({ "id": id, "ts_ms": done.entry_ts_ms, "summary": "x" }),
        )
        .unwrap_err();
    assert!(e.starts_with("revert_stale"), "{e}");
    let e = s
        .call_tool(
            "revert_last_change",
            &json!({ "id": id, "ts_ms": "now", "summary": "x" }),
        )
        .unwrap_err();
    assert!(e.contains("ts_ms"), "{e}");
    assert_eq!(s.store.load(&id).unwrap().notes, "Call the customer");

    // The summary is required, as for every write.
    assert!(
        s.call_tool("restore_offer_result", &json!({ "id": id }))
            .is_err()
    );
    let r = call(
        &mut s,
        "restore_offer_result",
        json!({ "id": id, "summary": "The customer signed these figures" }),
    );
    assert_eq!(r["restored"], true);
    assert_eq!(r["stored_result"]["roof_area"], offer.roof_area);
    let now = s.store.load(&id).unwrap();
    assert_eq!(now.result_snapshot, Some(offer));
    assert_eq!(now.notes, "Call the customer");
    let entry = s.store.activity(&id).last().unwrap().clone();
    assert_eq!(entry.restores, Some(done.entry_ts_ms));
    assert_ne!(entry.actor, tectora_core::store::USER_ACTOR);
    assert!(
        entry
            .summary
            .ends_with("(reason: The customer signed these figures)"),
        "{}",
        entry.summary
    );
    let history = call(&mut s, "get_history", json!({ "id": id }));
    assert_eq!(history[0]["restores"], done.entry_ts_ms, "{history}");
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e.get("stored_result_recalculation").is_none()),
        "{history}"
    );
    // Again, by the entry: no longer that recalculation.
    let e = s
        .call_tool(
            "restore_offer_result",
            &json!({ "id": id, "ts_ms": done.entry_ts_ms, "summary": "x" }),
        )
        .unwrap_err();
    assert!(e.starts_with("revert_stale"), "{e}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// The job's stored result set back as if engine 0.0.1 had stored it
/// 2 m2 off, the AI's changes accepted: the app's next open
/// recalculates it. Returns the offer's result.
fn make_old(s: &Server, id: &str) -> tectora_core::snapshot::ResultSnapshot {
    let file = s.store.dir.join(format!("{id}.tectora"));
    let mut p = s.store.load(id).unwrap();
    let offer = {
        let r = p.result_snapshot.as_mut().expect("a stored result");
        r.engine_version = "0.0.1".into();
        r.roof_area += 2.0;
        r.clone()
    };
    std::fs::write(&file, p.to_json().unwrap()).unwrap();
    let origins = s.store.activity_dir().join(format!("{id}.result.json"));
    let text = std::fs::read_to_string(&origins)
        .unwrap()
        .replace(tectora_core::snapshot::ENGINE_VERSION, "0.0.1");
    std::fs::write(&origins, text).unwrap();
    s.store.mark_reviewed(id, now_ms() + 1000).unwrap();
    offer
}

/// An offer whose stored result the app's open recalculated.
fn recalculated_offer(
    s: &mut Server,
) -> (
    String,
    tectora_core::snapshot::ResultSnapshot,
    tectora_core::store::RefreshedEntry,
) {
    let id = example(s, "gable");
    call(
        s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    let offer = make_old(s, &id);
    let done = s.store.refresh_entry(&id).unwrap().expect("recalculated");
    (id, offer, done)
}

/// Audit 2026-11-23 ERR-1104: export_job of an offer whose stored
/// result Tectora recalculated says which figures the bundle carries,
/// which stay behind, and the way to send the offer's own; a job
/// without a recalculation gets no note.
#[test]
fn exporting_a_recalculated_offer_names_the_figures_that_stay_behind() {
    let mut s = server();
    let (id, offer, _) = recalculated_offer(&mut s);
    let fresh = s.store.load(&id).unwrap().result_snapshot.unwrap();
    let out = call(
        &mut s,
        "export_job",
        json!({ "id": id, "summary": "To Petr" }),
    );
    let note = out["note"].as_str().expect("a note");
    for part in [
        format!(
            "recalculated result (Tectora {}, {:.2} m2)",
            fresh.engine_version, fresh.roof_area
        ),
        format!(
            "offer's own figures (Tectora 0.0.1, {:.2} m2)",
            offer.roof_area
        ),
        "restore_offer_result".to_string(),
    ] {
        assert!(note.contains(&part), "{part:?} in {note}");
    }
    let other = example(&mut s, "gable");
    let out = call(&mut s, "export_job", json!({ "id": other, "summary": "s" }));
    assert!(out.get("note").is_none(), "{out}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 ARCH-1201, ERR-1202: a job whose unknown keys nest
/// deeper than 32 levels is refused as the app refuses it, with its
/// code and the reason; nothing is written or logged for it.
#[test]
fn a_job_with_too_deep_unknown_keys_is_refused_with_its_code() {
    let mut s = server();
    let id = example(&mut s, "gable");
    // A logged change, so the revert tools have one to undo (TEST-1303:
    // they refuse the file, they do not "repair" it from the log).
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "AI note", "summary": "Note" }),
    );
    let ts = s.store.activity(&id).last().unwrap().ts_ms;
    let mut v = serde_json::to_value(s.store.load(&id).unwrap()).unwrap();
    let mut deep = json!([]);
    for _ in 0..40 {
        deep = Value::Array(vec![deep]);
    }
    v["crm"] = deep;
    let file = s.store.dir.join(format!("{id}.tectora"));
    std::fs::write(&file, v.to_string()).unwrap();
    let log = s.store.activity(&id).len();
    for (tool, args) in [
        ("get_project", json!({ "id": id })),
        (
            "update_job",
            json!({ "id": id, "notes": "x", "summary": "Notes" }),
        ),
        ("revert_last_change", json!({ "id": id, "summary": "Undo" })),
        (
            "revert_last_change",
            json!({ "id": id, "ts_ms": ts, "summary": "Undo" }),
        ),
        (
            "revert_to",
            json!({ "id": id, "ts_ms": ts, "summary": "Undo" }),
        ),
        (
            "restore_offer_result",
            json!({ "id": id, "ts_ms": ts, "summary": "Back" }),
        ),
    ] {
        let e = s.call_tool(tool, &args).unwrap_err().to_string();
        assert!(
            e.contains("(too_many)") && e.contains("nested too deep"),
            "{tool}: {e}"
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            v.to_string(),
            "{tool}"
        );
    }
    assert_eq!(s.store.activity(&id).len(), log);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 ARCH-1203: a description is the AI client's
/// contract. export_plan of a recalculated offer answers without a
/// `note`, so its description promises none and says what the sheet
/// shows; a description promising a `note` belongs to a tool whose
/// test above receives one.
#[test]
fn only_tools_that_answer_with_a_note_promise_one() {
    // create_bug_report: tests::relay::a_report_is_sent_with_the_clients_name_and_reported_as_sent
    // receives its `note` (round 22, the report waits for the user).
    // import_job: tests::editor_tools::a_long_job_exports_and_its_bundle_imported_twice_is_a_named_copy
    // receives its `note` (audit r24 UX-2306, a bundle imported again).
    const NOTE_TESTED: &[&str] = &["export_job", "create_bug_report", "import_job"];
    let tools = crate::tools::tools();
    for t in tools.as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        let d = t["description"].as_str().unwrap_or_default();
        if d.contains("a `note`") {
            assert!(NOTE_TESTED.contains(&name), "{name} promises a note: {d}");
        }
        if name == "export_plan" {
            assert!(
                d.contains("The sheet shows the current calculation, not a stored offer result."),
                "{d}"
            );
            assert!(!d.contains("bundle"), "{d}");
        }
    }
    let mut s = server();
    let (id, _, _) = recalculated_offer(&mut s);
    let out = call(
        &mut s,
        "export_plan",
        json!({ "id": id, "format": "svg", "summary": "Sheet" }),
    );
    let mut keys: Vec<&str> = out
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(keys, ["id", "path"], "{out}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 HUNT-902: get_project names the recalculation the
/// stored result is, so an AI can put the offer's figures back after
/// the engine's entry left the change log.
#[test]
fn the_offer_figures_go_back_after_the_change_log_dropped_the_recalculation() {
    let mut s = server();
    let (id, offer, done) = recalculated_offer(&mut s);
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(
        p["result_recalculation"]["entry_ts_ms"], done.entry_ts_ms,
        "{p}"
    );
    for i in 0..55 {
        call(
            &mut s,
            "update_job",
            json!({ "id": id, "notes": format!("note {i}"), "summary": "Note" }),
        );
    }
    let history = call(&mut s, "get_history", json!({ "id": id }));
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["ts_ms"] != done.entry_ts_ms),
        "the engine's entry is trimmed"
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    let ts = p["result_recalculation"]["entry_ts_ms"].clone();
    assert_eq!(ts, done.entry_ts_ms, "{p}");
    let r = call(
        &mut s,
        "restore_offer_result",
        json!({ "id": id, "ts_ms": ts, "summary": "The customer signed these figures" }),
    );
    assert_eq!(r["restored"], true);
    assert_eq!(s.store.load(&id).unwrap().result_snapshot, Some(offer));
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(p["result_recalculation"], Value::Null, "{p}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 TEST-903: restore_offer_result refuses a ts_ms
/// that is no entry time and writes nothing, tells the app live, and
/// get_history marks only the recalculation the stored result is now.
#[test]
fn restore_offer_result_checks_its_input_tells_the_app_and_marks_one_entry() {
    let mut s = server();
    let (id, _, first) = recalculated_offer(&mut s);
    // The user stores an own result, an older engine's again, and the
    // app recalculates it once more: two engine entries.
    std::thread::sleep(std::time::Duration::from_millis(5));
    call(
        &mut s,
        "store_result",
        json!({ "id": id, "summary": "Store the figures" }),
    );
    make_old(&s, &id);
    let second = s.store.refresh_entry(&id).unwrap().expect("recalculated");
    assert_ne!(first.entry_ts_ms, second.entry_ts_ms);
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let marked: Vec<&Value> = history
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["stored_result_recalculation"] == true)
        .collect();
    assert_eq!(marked.len(), 1, "{history}");
    assert_eq!(marked[0]["ts_ms"], second.entry_ts_ms);
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["ts_ms"] == first.entry_ts_ms),
        "{history}"
    );

    let file = s.store.dir.join(format!("{id}.tectora"));
    let bytes = std::fs::read(&file).unwrap();
    let entries = s.store.activity(&id).len();
    for ts in [
        json!(-1),
        json!("x"),
        json!(1.5),
        json!([second.entry_ts_ms]),
        json!({}),
    ] {
        let e = s
            .call_tool(
                "restore_offer_result",
                &json!({ "id": id, "ts_ms": ts, "summary": "x" }),
            )
            .unwrap_err();
        assert!(e.contains("ts_ms"), "{ts}: {e}");
    }
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert_eq!(s.store.activity(&id).len(), entries);

    s.call_tool("list_projects", &json!({})).unwrap();
    call(
        &mut s,
        "restore_offer_result",
        json!({ "id": id, "ts_ms": second.entry_ts_ms, "summary": "Signed figures" }),
    );
    let live = s.store.live().unwrap();
    assert_eq!(live.kind.as_deref(), Some("changed"));
    assert_eq!(live.project_id.as_deref(), Some(id.as_str()));
    assert!(live.follow);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 ARCH-902: a stored result with an impossible date
/// is left out when the job is read; over MCP the read and the write
/// that then saves the job without it say so.
#[test]
fn mcp_says_when_a_stored_result_was_left_out() {
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    let file = s.store.dir.join(format!("{id}.tectora"));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["result_snapshot"]["taken_ms"] = json!(8_640_000_000_000_001u64);
    std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(p["load_warnings"][0]["code"], "result_dropped", "{p}");
    assert!(
        p["load_warnings"][0]["detail"]
            .as_str()
            .unwrap()
            .contains("8640000000000001"),
        "{p}"
    );
    let r = call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "AI note", "summary": "Note" }),
    );
    assert_eq!(r["load_warnings"][0]["code"], "result_dropped", "{r}");
    assert!(r["note"].as_str().unwrap().contains("left out"), "{r}");
    // Saved without it: nothing more to say.
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert!(p.get("load_warnings").is_none(), "{p}");
    let r = call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "AI note 2", "summary": "Note" }),
    );
    assert!(r.get("load_warnings").is_none(), "{r}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit r24 ARCH-2301 / TEST-2304: a job whose building name was cut on
/// load (300 characters) is told as cut names, never as lost offer
/// figures, with and without a stored result; the stored result stays.
#[test]
fn mcp_says_cut_names_are_cut_not_that_offer_figures_are_lost() {
    for offer in [false, true] {
        let mut s = server();
        let id = example(&mut s, "gable");
        if offer {
            call(
                &mut s,
                "update_job",
                json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
            );
        }
        let file = s.store.dir.join(format!("{id}.tectora"));
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let taken = v["result_snapshot"]["taken_ms"].clone();
        assert_eq!(taken.is_null(), !offer, "{v}");
        v["parts"][0]["name"] = json!("N".repeat(300));
        std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
        let p = call(&mut s, "get_project", json!({ "id": id }));
        assert_eq!(p["load_warnings"][0]["code"], "labels_cut", "{p}");
        let r = call(
            &mut s,
            "update_job",
            json!({ "id": id, "notes": "AI note", "summary": "Note" }),
        );
        assert_eq!(r["load_warnings"][0]["code"], "labels_cut", "{r}");
        let note = r["note"].as_str().unwrap();
        assert!(note.contains("were cut when the job was read"), "{note}");
        assert!(
            !note.contains("impossible date")
                && !note.contains("lost")
                && !note.contains("store_result"),
            "{note}"
        );
        let after: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(after["result_snapshot"]["taken_ms"], taken, "offer {offer}");
        assert_eq!(
            after["parts"][0]["name"].as_str().unwrap().chars().count(),
            200
        );
        let _ = std::fs::remove_dir_all(&s.store.dir);
    }
}

/// Audit 2026-11-23 ERR-1002: while another program holds the job's
/// lock, the revert tools and the put-back answer `busy` after a short
/// wait, with nothing done, so the AI knows to try again.
#[test]
fn mcp_reverts_answer_busy_while_the_job_is_being_saved() {
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "AI note", "summary": "Note" }),
    );
    let dir = s.store.dir.clone();
    s.store = Store::at(dir.clone()).with_action_wait(std::time::Duration::from_millis(100));
    let ts = s.store.activity(&id).last().unwrap().ts_ms;
    let log = s.store.activity(&id).len();
    let held = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join(".activity").join(format!("{id}.lock")))
        .unwrap();
    held.lock().unwrap();
    for (tool, args) in [
        ("revert_last_change", json!({ "id": id, "summary": "Undo" })),
        (
            "revert_to",
            json!({ "id": id, "ts_ms": ts, "summary": "Undo" }),
        ),
        (
            "restore_offer_result",
            json!({ "id": id, "ts_ms": ts, "summary": "Back" }),
        ),
    ] {
        let e = s.call_tool(tool, &args).unwrap_err();
        assert!(e.starts_with("busy: "), "{tool}: {e}");
        assert!(e.contains("try again"), "{tool}: {e}");
    }
    assert_eq!(s.store.activity(&id).len(), log);
    drop(held);
    call(
        &mut s,
        "revert_last_change",
        json!({ "id": id, "summary": "Undo" }),
    );
    assert_eq!(s.store.load(&id).unwrap().notes, "");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Audit 2026-11-23 ERR-1001: when the write that follows a dropped
/// stored result stores the current figures (store_result, a status
/// change), the note says so and never tells the AI to call
/// store_result.
#[test]
fn mcp_says_when_a_dropped_stored_result_was_replaced_by_this_write() {
    let drop_result = |s: &mut Server, id: &str| {
        let file = s.store.dir.join(format!("{id}.tectora"));
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        v["result_snapshot"]["taken_ms"] = json!(8_640_000_000_000_001u64);
        std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
    };
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    drop_result(&mut s, &id);
    let r = call(
        &mut s,
        "store_result",
        json!({ "id": id, "summary": "Store the figures" }),
    );
    assert_eq!(r["load_warnings"][0]["code"], "result_dropped", "{r}");
    let note = r["note"].as_str().unwrap();
    assert!(note.contains("left out"), "{r}");
    assert!(note.contains("stored the current figures"), "{r}");
    assert!(!note.contains("call store_result"), "{r}");
    assert!(!note.contains("without it"), "{r}");
    assert!(s.store.load(&id).unwrap().result_snapshot.is_some());
    // A job leaving the draft status stores the current result as well.
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "draft", "summary": "Back to draft" }),
    );
    drop_result(&mut s, &id);
    let r = call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    assert_eq!(r["load_warnings"][0]["code"], "result_dropped", "{r}");
    let note = r["note"].as_str().unwrap();
    assert!(note.contains("stored the current figures"), "{r}");
    assert!(!note.contains("call store_result"), "{r}");
    assert!(s.store.load(&id).unwrap().result_snapshot.is_some());
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn revert_to_undoes_every_change_since_the_given_step() {
    let mut s = server();
    let id = example(&mut s, "gable");
    let original = s.store.load(&id).unwrap();
    for (k, pitch) in [35.0, 36.0, 37.0].into_iter().enumerate() {
        // One millisecond apart: the log tells changes apart by ts_ms.
        std::thread::sleep(std::time::Duration::from_millis(3));
        call(
            &mut s,
            "update_edges",
            json!({ "id": id, "changes": [{ "index": k, "pitch_deg": pitch }], "summary": format!("step {k}") }),
        );
    }
    let history = call(&mut s, "get_history", json!({ "id": id }));
    let steps = history.as_array().unwrap();
    // Newest first: step 2, step 1, step 0, start.
    assert_eq!(steps[2]["summary"], "step 0", "{history}");
    let first = steps[2]["ts_ms"].as_u64().unwrap();
    let r = call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": first, "summary": "Back to the example" }),
    );
    assert_eq!(r["reverted"], true);
    let p = s.store.load(&id).unwrap();
    assert_eq!(
        serde_json::to_value(&p.parts).unwrap(),
        serde_json::to_value(&original.parts).unwrap()
    );
    let log = s.store.activity(&id);
    assert_eq!(log.len(), 5, "start, 3 steps, one revert");
    let last = &log[4].summary;
    assert!(last.contains("Reverted 3 changes since: step 0"), "{last}");
    assert!(last.contains("Back to the example"), "{last}");
    // An unknown step changes nothing.
    let e = s
        .call_tool(
            "revert_to",
            &json!({ "id": id, "ts_ms": 1u64, "summary": "x" }),
        )
        .unwrap_err();
    assert!(e.contains("no recorded change at 1"), "{e}");
    assert_eq!(s.store.activity(&id).len(), 5);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// Audit 2026-11-23 ARCH-1401: a write summarised like the core's revert
/// sentence is a change: `revert_last_change` undoes that write, and
/// `get_history` gives `kind` only to the real revert.
#[test]
fn a_summary_that_reads_like_a_revert_is_undone_as_a_change() {
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "notes": "Call the customer", "summary": "Notes" }),
    );
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "customer": "Evil s.r.o.", "summary": "Reverted: Notes" }),
    );
    let history = call(&mut s, "get_history", json!({ "id": id }));
    assert_eq!(history[0]["summary"], "Reverted: Notes", "{history}");
    // No kind: sent as `null`, never left out (audit 2026-11-24 ARCH-1601).
    assert!(history[0]["kind"].is_null(), "{history}");
    let spoof = history[0]["ts_ms"].as_u64().unwrap();
    let r = call(
        &mut s,
        "revert_last_change",
        json!({ "id": id, "ts_ms": spoof, "summary": "Wrong customer" }),
    );
    assert_eq!(r["reverted"], true, "{r}");
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.job.customer, "");
    assert_eq!(p.notes, "Call the customer");
    let history = call(&mut s, "get_history", json!({ "id": id }));
    assert_eq!(history[0]["kind"], "revert", "{history}");
    assert!(history[1]["kind"].is_null(), "{history}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// TEST-1401 through MCP: `revert_to` with the time of the user's
/// put-back of the offer's figures undoes that put-back alone (the
/// recalculated figures are back). `revert_last_change` steps over
/// the user's put-back by design (`latest_undone`), so the time is
/// given.
#[test]
fn revert_to_a_put_back_by_itself_brings_the_recalculation_back() {
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    let file = s.store.dir.join(format!("{id}.tectora"));
    let mut p = s.store.load(&id).unwrap();
    {
        let r = p
            .result_snapshot
            .as_mut()
            .expect("the offer stored a result");
        r.engine_version = "0.0.1".into();
        r.roof_area += 2.0;
    }
    std::fs::write(&file, p.to_json().unwrap()).unwrap();
    let origins = s.store.activity_dir().join(format!("{id}.result.json"));
    let text = std::fs::read_to_string(&origins)
        .unwrap()
        .replace(tectora_core::snapshot::ENGINE_VERSION, "0.0.1");
    std::fs::write(&origins, text).unwrap();
    s.store.mark_reviewed(&id, now_ms() + 1000).unwrap();
    let done = s.store.refresh_entry(&id).unwrap().expect("recalculated");
    let recalculated = s.store.load(&id).unwrap().result_snapshot;
    s.store
        .restore_offer_result(&id, done.entry_ts_ms, tectora_core::store::USER_ACTOR, None)
        .unwrap();
    let put_back = s.store.activity(&id).last().unwrap().ts_ms;
    let r = call(
        &mut s,
        "revert_to",
        json!({ "id": id, "ts_ms": put_back, "summary": "The new figures are right" }),
    );
    assert_eq!(r["reverted"], true, "{r}");
    assert_eq!(s.store.load(&id).unwrap().result_snapshot, recalculated);
    let last = s.store.activity(&id).last().unwrap().clone();
    assert!(
        last.summary.starts_with("Reverted: Offer result restored"),
        "{}",
        last.summary
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

/// HUNT-1402: an earlier version outside today's limits is refused with
/// its own code by both revert tools, and the job is not touched.
#[test]
fn a_revert_to_a_version_outside_the_limits_says_so_and_changes_nothing() {
    let mut s = server();
    let id = example(&mut s, "gable");
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "changes": [{ "index": 0, "pitch_deg": 35.0 }], "summary": "step" }),
    );
    let log = s.store.dir.join(".activity").join(format!("{id}.jsonl"));
    let text: Vec<String> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            if v["before"].is_object() {
                v["before"]["parts"][0]["edges"][0]["start"]["x"] = json!(1e9);
            }
            v.to_string()
        })
        .collect();
    std::fs::write(&log, text.join("\n") + "\n").unwrap();
    let file = std::fs::read(s.store.dir.join(format!("{id}.tectora"))).unwrap();
    let ts = s.store.activity(&id).last().unwrap().ts_ms;
    for (tool, args) in [
        (
            "revert_to",
            json!({ "id": id, "ts_ms": ts, "summary": "back" }),
        ),
        ("revert_last_change", json!({ "id": id, "summary": "back" })),
    ] {
        let e = s.call_tool(tool, &args).unwrap_err();
        assert!(e.starts_with("revert_out_of_limits: "), "{tool}: {e}");
        assert!(e.contains("outside the current limits"), "{e}");
        assert!(e.contains("the job itself is unchanged"), "{e}");
    }
    assert_eq!(
        std::fs::read(s.store.dir.join(format!("{id}.tectora"))).unwrap(),
        file
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn create_from_example_makes_the_example_job() {
    let mut s = server();
    let list = call(&mut s, "list_examples", json!({}));
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    let want: Vec<&str> = EXAMPLES.iter().map(|e| e.id).collect();
    assert_eq!(ids, want);
    for ex in EXAMPLES {
        let id = example(&mut s, ex.id);
        let p = s.store.load(&id).unwrap();
        let core = tectora_core::examples::find(ex.id).unwrap().project();
        assert_eq!(p.name, core.name, "{}", ex.id);
        assert_eq!(
            serde_json::to_value(&p.parts).unwrap(),
            serde_json::to_value(&core.parts).unwrap(),
            "{}",
            ex.id
        );
    }
    let r = call(
        &mut s,
        "create_from_example",
        json!({ "example_id": "hip", "name": "Novák", "summary": "s" }),
    );
    let p = s.store.load(r["id"].as_str().unwrap()).unwrap();
    assert_eq!(p.name, "Novák");
    let e = s
        .call_tool(
            "create_from_example",
            &json!({ "example_id": "nope", "summary": "s" }),
        )
        .unwrap_err();
    assert!(e.contains("list_examples"), "{e}");
    assert_eq!(
        s.store.list().len(),
        EXAMPLES.len() + 1,
        "the unknown example made no job"
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn roof_helper_merge_sets_the_core_values() {
    let mut s = server();
    // L-shape: walls 2 and 4 both face north; wall 4 (the outer one)
    // is the reference, wall 2 lies 7 m further in and takes its plane.
    let id = example(&mut s, "l-shape");
    let mut p = s.store.load(&id).unwrap();
    p.parts[0].edges[2].eave_height -= 0.8;
    p.parts[0].edges[2].pitch_deg = 30.0;
    s.store.save(Some(id.clone()), &p).unwrap();
    let es = p.parts[0].edges.clone();
    assert_eq!(hc::same_way(&es, 4), vec![2, 4]);
    for target in ["eave", "overhang"] {
        let t: Target = serde_json::from_value(json!(target)).unwrap();
        let want = applied(&es, &hc::merge_onto(&es, 4, &[2], t));
        assert!(!want.is_empty(), "{target}");
        // Default walls (all parallel ones facing the same way) and the
        // explicit list give the same.
        for walls in [Value::Null, json!([2])] {
            let mut args = json!({ "id": id, "edge": 4, "tool": "merge", "target": target });
            if !walls.is_null() {
                args["walls"] = walls;
            }
            let r = call(&mut s, "roof_helper", args);
            assert_eq!(r["saved"], false);
            assert_eq!(patches(&r), want, "{target}");
        }
    }
    let want = applied(&es, &hc::merge_by_moving(&es, 4, &[2]).unwrap());
    let r = call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 4, "tool": "merge", "target": "position", "walls": [2] }),
    );
    assert_eq!(patches(&r), want);
    let r = call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 4, "tool": "merge", "target": "eave", "apply": true, "summary": "One plane" }),
    );
    assert_eq!(r["saved"], true);
    let saved = s.store.load(&id).unwrap();
    let want = applied(&es, &hc::merge_onto(&es, 4, &[2], Target::Eave));
    let wall2 = want[&2].eave_height.unwrap();
    assert!((saved.parts[0].edges[2].eave_height - wall2).abs() < 1e-9);
    assert_eq!(saved.parts[0].edges[2].pitch_deg, es[4].pitch_deg);
    assert!(
        s.call_tool(
            "roof_helper",
            &json!({ "id": id, "edge": 4, "tool": "merge", "target": "pitch" })
        )
        .unwrap_err()
        .contains("eave, overhang or position")
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn roof_helper_hip_sets_the_core_values() {
    let mut s = server();
    let id = example(&mut s, "hip");
    let es = s.store.load(&id).unwrap().parts[0].edges.clone();
    let n = es.len();
    // Measured case of hip_pitches_from_eaves: hip 7.5, pieces 5 and 4.5.
    type Hip = fn(&[tectora_core::EdgeDef], usize, usize, f64, f64, f64) -> Option<Patches>;
    let cases: [(&str, f64, f64, Hip); 2] = [
        ("rafters", 6.0, 5.5, hc::hip_pitches),
        ("eaves", 5.0, 4.5, hc::hip_pitches_from_eaves),
    ];
    for (by, a, b, f) in cases {
        for (neighbour, other) in [("next", 1), ("prev", n - 1)] {
            let want = applied(&es, &f(&es, 0, other, 7.5, a, b).unwrap());
            let r = call(
                &mut s,
                "roof_helper",
                json!({ "id": id, "edge": 0, "tool": "hip", "neighbour": neighbour,
                        "hip": 7.5, "by": by, "first": a, "second": b }),
            );
            let got = patches(&r);
            assert_eq!(got, want, "{by} {neighbour}");
            assert_eq!(
                got.keys().copied().collect::<Vec<_>>(),
                {
                    let mut k = vec![0, other];
                    k.sort_unstable();
                    k
                },
                "{by} {neighbour}: this wall and the named neighbour"
            );
        }
    }
    let e = s
        .call_tool(
            "roof_helper",
            &json!({ "id": id, "edge": 0, "tool": "hip", "hip": 7.5, "first": 5 }),
        )
        .unwrap_err();
    assert!(e.contains("second"), "{e}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn roof_helper_build_up_returns_the_core_patch() {
    let mut s = server();
    let id = example(&mut s, "gable");
    let es = s.store.load(&id).unwrap().parts[0].edges.clone();
    for (eave, e) in [
        ("normal", BuildUpEave::Normal),
        ("horizontal", BuildUpEave::Horizontal),
        ("vertical", BuildUpEave::Vertical),
    ] {
        let core = hc::build_up(&es[0], 0.2, e).unwrap();
        let want = applied(&es, &Patches::from([(0, core)]));
        let r = call(
            &mut s,
            "roof_helper",
            json!({ "id": id, "edge": 0, "tool": "build_up", "thickness": 0.2, "eave": eave }),
        );
        assert_eq!(patches(&r), want, "{eave}");
    }
    let gable = es.iter().position(|e| e.is_gable()).unwrap();
    assert!(
        s.call_tool(
            "roof_helper",
            &json!({ "id": id, "edge": gable, "tool": "build_up", "thickness": 0.2 })
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}
