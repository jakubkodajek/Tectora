//! The review tools: the change log, the AI review and the reverts.

use serde_json::{Value, json};
use tectora_core::snapshot;

use crate::Server;
use crate::args::{arg_str, opt, req};
use crate::present::{coded, replaced_note};
use crate::server::ToolResult;
use crate::tools::{id_prop, schema, summary_prop};

pub(crate) fn revert_last_change_tool() -> Value {
    json!({
        "name": "revert_last_change",
        "description": "Undo the latest recorded change of a design. With `ts_ms` (from get_history) it is undone only if it is still that change: when another one was saved meanwhile nothing is undone (`revert_stale`). Refused with `busy` (nothing done, try again in a moment) while another program is saving the job.",
        "inputSchema": schema(json!({ "id": { "type": "string" }, "ts_ms": { "type": "integer", "description": "The change you expect to undo." }, "summary": summary_prop() }), &["id", "summary"]),
    })
}

pub(crate) fn get_history_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "get_history",
        "description": "The change log of a design: who changed what and when (ts_ms), newest first, at most the 50 changes a log keeps. `stored_result_recalculation: true` marks Tectora's own recalculation of an offer's stored result while the job's stored result still is that one (restore_offer_result puts the offer's figures back); `restores` on an entry is the ts_ms of the recalculation it put back. A revert has `kind: \"revert\"` and `undid_from` (the ts_ms of the oldest entry it undid); a revert also has `took_out` and `put_back`, the ts_ms of the changes it took out of the design and put back into it (oldest first, at most 20; `took_out_count` and `put_back_count` count them all): read what a revert did from these, never from its summary; an entry with `undone: true` is not in the design (a revert that stands undid it; a revert with `undone` was taken back, so its changes stand again); `created: true` marks the entry that created the job (nothing to revert it to); `pending_review` marks the changes that wait for the user's review. Each entry carries what the app's history shows: `changes` (field, part, edge, item, before, after: what it changed), `refreshed` (a recalculation's figures old -> new) and `reason`.",
        "inputSchema": schema(json!({ "id": id }), &["id"]),
    })
}

pub(crate) fn get_review_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "get_review",
        "description": "Whether the user has reviewed your changes to a design in the app. `pending` is null when every change is accepted or reverted; otherwise it gives the oldest unreviewed change (`since_ts_ms`), how many there are, their ts_ms (`steps`, oldest first: a change the user reverted by itself is no longer one of them, the others still wait), who made them and how they change the figures (`differences`: roof_area, ridge_height, line:<code>, material:<n>, before → now). Only the user accepts changes, in the app. `pending.changes` lists every field changed since the state the user approved (field, part, edge, item, before, after), as the review banner and the plan's wall notes show them; `steps_stand: false` means none of the listed steps stands in the job any more (they were reverted one by one) and only `changes` against the approved state is left to review.",
        "inputSchema": schema(json!({ "id": id }), &["id"]),
    })
}

pub(crate) fn revert_to_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "revert_to",
        "description": "Undo every change of a design made at or after `ts_ms` (from get_history). Given the ts_ms of a revert, it takes that revert back: the changes it undid stand again (and an AI's changes wait for the user's review again). Refused with `busy` (nothing done, try again in a moment) while another program is saving the job.",
        "inputSchema": schema(json!({ "id": id, "ts_ms": { "type": "integer" }, "summary": summary_prop() }), &["id", "ts_ms", "summary"]),
    })
}

pub(crate) fn restore_offer_result_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "restore_offer_result",
        "description": "Put the offer's own stored figures back in place of Tectora's recalculation of them (the entry by `tectora` that get_history marks `stored_result_recalculation`). Only the stored result changes: the design and every other change stay. The figures put back are never recalculated again. Refused with `revert_stale` when the stored result is not that recalculation (any more), and with `busy` (nothing done, try again in a moment) while another program is saving the job. Do it only when the user asks for the figures the customer was offered.",
        "inputSchema": schema(json!({ "id": id, "ts_ms": { "type": "integer", "description": "The recalculation's entry (get_history); left out: the one the stored result is." }, "summary": summary_prop() }), &["id", "summary"]),
    })
}

impl Server {
    pub(crate) fn revert_last_change(&self, args: &Value) -> ToolResult {
        let (id, _) = self.load(args)?;
        let summary = arg_str(args, "summary")?;
        let expect: Option<u64> = match args.get("ts_ms") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .ok_or("`ts_ms` must be a whole number (from get_history)")?,
            ),
        };
        let r = self
            .store
            .revert_last_reported(&id, &self.client, Some(summary), expect)
            .map_err(coded)?;
        let p = &r.project;
        self.live_follow(
            "reverted",
            Some(&p.name),
            format!("Reverted the latest change: {summary}"),
            &id,
        );
        let mut out = json!({ "id": id, "reverted": true });
        self.quantities_into(&mut out, p);
        replaced_note(&mut out, r.repaired);
        Ok(out)
    }

    pub(crate) fn get_history(&self, args: &Value) -> ToolResult {
        self.load(args).map(|(id, _)| {
            // The steps the banner lists: an AI step a standing revert
            // undid waits no more (audit 2026-11-23 UX-1501). Built
            // from the history the app shows, with its marks: an entry
            // with `undone` is not in the design (audit 2026-11-24
            // ARCH-1602).
            let steps = self
                .store
                .pending_review(&id)
                .map(|r| r.steps)
                .unwrap_or_default();
            let recalculation = self.store.recalculation(&id).map(|r| r.entry_ts_ms);
            json!(
                self.store
                    .activity_items(&id)
                    .iter()
                    .map(|e| {
                        let mut v = json!({
                            "ts_ms": e.ts_ms,
                            "actor": e.actor,
                            "summary": e.summary,
                            "kind": e.kind,
                        });
                        v["pending_review"] = json!(steps.contains(&e.ts_ms));
                        if recalculation == Some(e.ts_ms) {
                            v["stored_result_recalculation"] = json!(true);
                        }
                        if let Some(ts) = e.restores {
                            v["restores"] = json!(ts);
                        }
                        if let Some(ts) = e.undid_from {
                            v["undid_from"] = json!(ts);
                        }
                        if e.undone {
                            v["undone"] = json!(true);
                        }
                        if e.created {
                            v["created"] = json!(true);
                        }
                        // What the history's "show changes" lists (field,
                        // part, edge, item, before -> after), the
                        // recalculation's figures old -> new and the
                        // reason, as the app's history shows them.
                        if !e.changes.is_empty() {
                            v["changes"] = json!(e.changes);
                        }
                        if let Some(r) = &e.refreshed {
                            v["refreshed"] = json!(r);
                        }
                        if let Some(r) = &e.reason {
                            v["reason"] = json!(r);
                        }
                        // What a revert did, by entry time (audit
                        // 2026-11-24 UX-1701): never read from its words.
                        if let (Some(out), Some(back)) = (&e.took_out, &e.put_back) {
                            v["took_out"] = json!(out);
                            v["took_out_count"] = json!(e.took_out_count);
                            v["put_back"] = json!(back);
                            v["put_back_count"] = json!(e.put_back_count);
                        }
                        v
                    })
                    .collect::<Vec<_>>()
            )
        })
    }

    pub(crate) fn get_review(&self, args: &Value) -> ToolResult {
        let (id, current) = self.load(args)?;
        let pending = self.store.pending_review(&id);
        // The figures of `Store::review_status`, within the bound of
        // a heavy job too: a job too complex to calculate gives
        // `differences: null` ("not available") in seconds instead
        // of no answer (audit 2026-11-24 HUNT-1903).
        let differences = match &pending {
            Some(pr) => {
                let before = pr.before.clone();
                let after = current.clone();
                self.bounded(&current, move || {
                    snapshot::change_in_figures(before.as_ref(), &after)
                })
                .flatten()
            }
            None => None,
        };
        Ok(json!({
            "id": id,
            "accepted_ms": self.store.reviewed_at(&id),
            // How the independent check of the job stands (ADR 0011).
            "check": self.store.check_summary(&id),
            "pending": pending.map(|s| json!({
                "since_ts_ms": s.since_ts_ms,
                "count": s.count,
                "actors": s.actors,
                "steps": s.steps,
                "steps_stand": s.steps_stand,
                "differences": differences,
                // What the banner and the plan's wall notes show:
                // every field changed since the approved state
                // (null when the changes created the job).
                "changes": s.before.as_ref().map(|b| tectora_core::diff::diff(b, &current)),
            })),
        }))
    }

    pub(crate) fn revert_to(&self, args: &Value) -> ToolResult {
        let (id, _) = self.load(args)?;
        let ts: u64 = req(args, "ts_ms")?;
        let summary = arg_str(args, "summary")?;
        let r = self
            .store
            .revert_to_counted(&id, ts, &self.client, Some(summary))
            .map_err(coded)?;
        let p = &r.project;
        // A revert of a revert that only put changes back says so
        // (audit 2026-11-24 UX-1903).
        if tectora_core::store::only_put_back(&self.store.activity(&id), r.entry_ts_ms) {
            self.live_follow(
                "put_back",
                Some(&p.name),
                format!("Put back changes: {summary}"),
                &id,
            );
        } else {
            self.live_follow(
                "reverted_changes",
                Some(&p.name),
                format!("Reverted changes: {summary}"),
                &id,
            );
        }
        let mut out = json!({ "id": id, "reverted": true });
        self.quantities_into(&mut out, p);
        replaced_note(&mut out, r.repaired);
        Ok(out)
    }

    pub(crate) fn restore_offer_result(&self, args: &Value) -> ToolResult {
        let (id, _) = self.load(args)?;
        let summary = arg_str(args, "summary")?;
        let ts: u64 = match opt(args, "ts_ms")? {
            Some(ts) => ts,
            None => self
                .store
                .recalculation(&id)
                .map(|r| r.entry_ts_ms)
                .ok_or("the job's stored result is not a recalculation by Tectora: there are no offer figures to put back (see get_history)")?,
        };
        let p = self
            .store
            .restore_offer_result(&id, ts, &self.client, Some(summary))
            .map_err(|e| format!("{}: {e}", e.code()))?;
        self.live_follow("changed", Some(&p.name), summary.to_string(), &id);
        Ok(json!({
            "id": id,
            "restored": true,
            "stored_result": p.result_snapshot,
        }))
    }
}
