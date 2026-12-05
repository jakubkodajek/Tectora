//! The library tools: listing, reading, creating, copying, deleting and
//! restoring jobs, the job's data, the stored result and the file schema.

use serde_json::{Value, json};
use tectora_core::examples::{StandardRoof, standard_roof};
use tectora_core::quantities::RoofCoverage;
use tectora_core::settings::Settings;
use tectora_core::{JobStatus, Project, snapshot};

use crate::Server;
use crate::args::{arg, arg_f64, arg_str, parse_part, parse_status, text_arg};
use crate::present::{describe_part, placements_with_facts, quantities_of, round};
use crate::server::{ROOF_TOO_LONG, ToolResult, refuse_new_problems};
use crate::tools::objects::describe_dormer;
use crate::tools::walls::part_schema;
use crate::tools::{id_prop, schema, summary_prop};

/// The job data and notes a creating tool takes (`job` {number, customer,
/// address}, `notes`), as the app's New job dialog sets them.
pub(crate) fn apply_new_job_args(p: &mut Project, args: &Value) -> Result<(), String> {
    if let Some(job) = args.get("job").filter(|j| !j.is_null()) {
        for (key, slot) in [
            ("number", &mut p.job.number),
            ("customer", &mut p.job.customer),
            ("address", &mut p.job.address),
        ] {
            if let Some(s) = text_arg(job, key).map_err(|m| format!("job.{m}"))? {
                *slot = s;
            }
        }
    }
    if let Some(n) = text_arg(args, "notes")? {
        p.notes = n;
    }
    Ok(())
}

/// The `job` and `notes` properties of a creating tool's schema.
pub(crate) fn new_job_props() -> (Value, Value) {
    (
        json!({ "type": "object", "properties": {
            "number": { "type": "string" }, "customer": { "type": "string" }, "address": { "type": "string" }
        } }),
        json!({ "type": "string" }),
    )
}

pub(crate) fn list_projects_tool() -> Value {
    json!({
        "name": "list_projects",
        "description": "Search the user's library of roofs made so far (newest first by default): `projects` with id, name, job, roof area, pitch range, dormers, attached files, stored offer result, last change, `review_pending` (how many AI steps wait for the user's review, null when nothing waits), and `broken`: job files the library cannot read (code `unreadable`: damaged, `newer_format`: saved by a newer Tectora, or a file system error), which you cannot open; tell the user about them. As the library cards: `stored_area_m2` (the offer's area, which the library lists; null without a stored result), `result_differs` (the roof changed since the offer), `changed_by_ai` (the last AI change: ts_ms, actor, summary), `notes`. `foreign`: entries in the library folder that block saving (tell the user). Sorting by area uses the offer's area where one is stored, as the app does. Use it to find a past roof to start a new job from (duplicate_project with `job`).",
        "inputSchema": schema(json!({
            "query": { "type": "string", "description": "Words that must all appear in the name, job number, customer, address or notes (case and accents ignored)." },
            "status": { "type": "string", "enum": ["draft", "offer", "ordered", "done"] },
            "by_ai": { "type": "boolean", "description": "Only jobs last changed by an AI client." },
            "review_pending": { "type": "boolean", "description": "Only jobs whose AI changes wait for the user's review (Accept or Revert in the app)." },
            "modified_from": { "type": "string", "description": "Last changed on or after this day, YYYY-MM-DD." },
            "modified_to": { "type": "string", "description": "Last changed on or before this day, YYYY-MM-DD." },
            "min_area": { "type": "number", "description": "Roof area at least, m²." },
            "max_area": { "type": "number", "description": "Roof area at most, m²." },
            "sort": { "type": "string", "enum": ["modified", "name", "number", "customer", "area"] },
            "desc": { "type": "boolean", "description": "Descending; default true for modified and area, false otherwise." },
            "limit": { "type": "integer", "minimum": 1 }
        }), &[]),
    })
}

pub(crate) fn get_project_tool() -> Value {
    json!({
        "name": "get_project",
        "description": "Full design: parts with an edge table (index, from, to, length, eave/gable, pitch, eave height, overhang, half-hip, breaks, priority, material, `clad` for a clad gable, `direction_change` + `direction_deg` for a direction-change marker), job data and quantities. `dormers[].section`: the dormer's section as the dormer dialog shows it (roof height and pitch under it, wall height, depth, ridge length, top height). `placements`: for every dormer, chimney, roof opening and window (null when off the roof) what the object editor shows: `part`, `edge` (wall), `face` and `pitch_deg` of the face it stands on, `from_eave` (along the slope; `measured_from`: eave or pitch_break), `from_eave_plan`, `from_left`, `from_right`, the dimension lines, `plan_area` and `slope_area` (the plan area laid on its face), for chimneys and openings `deducted_m2` (what the calculated roof loses to it over every face it cuts; quote this one), for chimneys `above_roof` {upper, lower} (top above the roof on its upper and lower side) and `top_below_roof`, for chimneys and openings `box` {x, y, width, depth, rotation_deg} (as update_opening takes it), for windows `outline` in plan. `result_recalculation`: Tectora's recalculation the stored result is (its `entry_ts_ms` for restore_offer_result), or null. `load_warnings`: what reading the job left out or cut (`result_dropped`: a stored result with an impossible date, left out; `labels_cut`: names of buildings, towers, lines, faces or materials over 200 characters, cut; the next save stores the cut names); tell the user.",
        "inputSchema": schema(json!({ "id": { "type": "string" } }), &["id"]),
    })
}

pub(crate) fn create_standard_roof_tool() -> Value {
    json!({
        "name": "create_standard_roof",
        "description": "Create a new design from a rectangle, like DACAD's Standard-Dach: gable, shed, hip, pyramid or half_hip. The long side `length` runs along x.",
        "inputSchema": schema(json!({
            "name": { "type": "string" },
            "type": { "type": "string", "enum": ["gable", "shed", "hip", "pyramid", "half_hip"] },
            "length": { "type": "number", "description": "Wall length along x, m." },
            "width": { "type": "number", "description": "Wall width along y, m (ignored for pyramid)." },
            "pitch_deg": { "type": "number" },
            "eave_height": { "type": "number" },
            "overhang": { "type": "number" },
            "job": new_job_props().0,
            "notes": new_job_props().1,
            "summary": summary_prop(),
        }), &["name", "type", "length", "width", "pitch_deg", "summary"]),
    })
}

pub(crate) fn create_project_tool() -> Value {
    let part_schema = part_schema();
    json!({
        "name": "create_project",
        "description": "Create a new design from footprint points with per-edge roof definitions (any shape, several parts). `parts: []` creates an empty job to draw on, as the app's New job \"Draw the footprint\". `job` and `notes` set the job data in the same change.",
        "inputSchema": schema(json!({
            "name": { "type": "string" },
            "parts": { "type": "array", "items": part_schema },
            "job": { "type": "object", "properties": {
                "number": { "type": "string" }, "customer": { "type": "string" }, "address": { "type": "string" }
            } },
            "notes": { "type": "string" },
            "summary": summary_prop(),
        }), &["name", "parts", "summary"]),
    })
}

pub(crate) fn update_job_tool() -> Value {
    json!({
        "name": "update_job",
        "description": "Change the design name, notes or job data (number, customer, address, status: draft | offer | ordered | done). When the status leaves draft, the current result is stored as the job's result (see store_result).",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "name": { "type": "string" }, "notes": { "type": "string" },
            "number": { "type": "string" }, "customer": { "type": "string" }, "address": { "type": "string" },
            "status": { "type": "string", "enum": ["draft", "offer", "ordered", "done"] },
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

pub(crate) fn show_project_tool() -> Value {
    json!({
        "name": "show_project",
        "description": "Bring a design to the front in the user's Tectora app.",
        "inputSchema": schema(json!({ "id": { "type": "string" } }), &["id"]),
    })
}

pub(crate) fn list_examples_tool() -> Value {
    json!({
        "name": "list_examples",
        "description": "The example roofs a new design can start from.",
        "inputSchema": schema(json!({}), &[]),
    })
}

pub(crate) fn create_from_example_tool() -> Value {
    json!({
        "name": "create_from_example",
        "description": "Create a new design from an example roof; `job` and `notes` set the job data in the same change, as the app's New job dialog.",
        "inputSchema": schema(json!({ "example_id": { "type": "string" }, "name": { "type": "string" }, "job": crate::tools::library::new_job_props().0, "notes": crate::tools::library::new_job_props().1, "summary": summary_prop() }), &["example_id", "summary"]),
    })
}

pub(crate) fn duplicate_project_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "duplicate_project",
        "description": "Copy a design under a new name as a new draft (no stored offer result). Pass `job` to start a new job for another customer from a past roof; attached files are copied unless `with_files` is false.",
        "inputSchema": schema(json!({
            "id": id,
            "name": { "type": "string" },
            "job": {
                "type": "object",
                "description": "Job data of the new job; omitted fields are empty. Without `job` the old job data is kept.",
                "properties": {
                    "number": { "type": "string" }, "customer": { "type": "string" }, "address": { "type": "string" }
                }
            },
            "with_files": { "type": "boolean", "description": "Copy the attached drawings and photos (default true)." },
            "summary": summary_prop()
        }), &["id", "name", "summary"]),
    })
}

pub(crate) fn delete_project_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "delete_project",
        "description": "Delete a design with its history and attached files. Only when the user asked for it. The job goes to the library's trash (kept 30 days): restore_project with the returned `trash.entry` brings it back.",
        "inputSchema": schema(json!({ "id": id, "summary": summary_prop() }), &["id", "summary"]),
    })
}

pub(crate) fn list_deleted_tool() -> Value {
    json!({
        "name": "list_deleted",
        "description": "Jobs and attached files deleted in the last 30 days (by the user in the app or by an AI client), newest first: `entry` (pass it to restore_project), job id and name, `file` for a removed attachment, who deleted it, when (ts_ms) and why (summary).",
        "inputSchema": schema(json!({}), &[]),
    })
}

pub(crate) fn restore_project_tool() -> Value {
    json!({
        "name": "restore_project",
        "description": "Bring a deleted job (with its history and files) or a removed attached file back from the trash. A job whose id is taken by now comes back under a new id; returns the id.",
        "inputSchema": schema(json!({ "entry": { "type": "string", "description": "`entry` from list_deleted or from the delete_project / remove_file reply." }, "summary": summary_prop() }), &["entry", "summary"]),
    })
}

pub(crate) fn store_result_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "store_result",
        "description": "Store the current result as the job's result (the figures for the offer), replacing the stored one. The result is stored by itself when the job leaves the draft status.",
        "inputSchema": schema(json!({ "id": id, "summary": summary_prop() }), &["id", "summary"]),
    })
}

pub(crate) fn get_schema_tool() -> Value {
    json!({
        "name": "get_schema",
        "description": "JSON Schema of the .tectora project file.",
        "inputSchema": schema(json!({}), &[]),
    })
}

impl Server {
    pub(crate) fn list_projects(&self, args: &Value) -> ToolResult {
        self.live("browsing", None, "Browsing the design library".into(), None);
        let mut q: tectora_core::library::Query =
            serde_json::from_value(args.clone()).map_err(|e| format!("invalid search: {e}"))?;
        if let Some(text) = args.get("query").and_then(Value::as_str) {
            q.text = text.to_string();
        }
        let (all, broken) = self.store.scan()?;
        let list: Vec<Value> = tectora_core::library::search(all, &q)?
            .into_iter()
            .map(|p| {
                json!({
                    "id": p.id, "name": p.name, "job": p.job,
                    // A roof the core refused has no area, not 0 m² (ERRU-005).
                    // Hand-drawn faces are a roof too (ERR-202); a
                    // job with nothing has no figure.
                    "roof_area_m2": matches!(
                        p.coverage(),
                        Some(RoofCoverage::Complete | RoofCoverage::Partial)
                    )
                    .then(|| round(p.roof_area, 2)),
                    "roof_state": p.coverage(),
                    "figures_pending": p.figures_pending, "parts": p.parts,
                    "parts_without_roof": p.parts_failed, "too_complex": p.too_complex,
                    "pitch_range_deg": p.pitch_range.map(|[a, b]| [round(a, 2), round(b, 2)]),
                    "dormers": p.dormers, "files": p.files, "has_result": p.has_result,
                    "modified_ms": p.modified_ms, "last_change": p.last_activity,
                    "review_pending": p.review_pending,
                    // The library card's offer figures and AI tag.
                    "stored_area_m2": p.stored_area.filter(|_| p.has_result).map(|a| round(a, 2)),
                    "result_differs": p.has_result && p.result_differs,
                    "changed_by_ai": p.changed_by_ai,
                    "notes": p.notes,
                })
            })
            .collect();
        // Files the library cannot read, as the app's library lists
        // them: the user should hear about them, not miss them.
        let broken: Vec<Value> = broken
            .iter()
            .map(|b| json!({ "id": b.id, "code": b.code, "detail": b.detail }))
            .collect();
        // Entries in the library folder that block saving (the
        // library's warning list).
        let foreign = self.store.foreign_entries();
        let mut out = json!({ "projects": list, "broken": broken });
        if !foreign.is_empty() {
            out["foreign"] = json!(foreign);
        }
        Ok(out)
    }

    pub(crate) fn get_project(&self, args: &Value) -> ToolResult {
        // A read: the stored result stays as it is. Only the app's
        // open recalculates an older engine's result (Jakub's
        // decision 2026-11-22, audit UX-702h).
        let (id, p) = self.load(args)?;
        self.live(
            "reading",
            Some(&p.name),
            format!("Reading “{}”", p.name),
            Some(&id),
        );
        // The roof figures in the work bound: a job too complex to
        // calculate is still read, walls and objects, so the AI can
        // repair it (ARCH-103); only its figures are left out.
        let calculated = tectora_core::work::calculate(|| {
            let host = if p.dormers.is_empty() {
                Vec::new()
            } else {
                tectora_core::edit::dormers::host_roof(&p)
            };
            let geos = tectora_core::openings::generate_project(&p);
            (
                host,
                // Each object's distances from the eave and the sides
                // of its face, as place_item takes them, with the
                // facts the object editor shows beside them.
                {
                    let any = !p.dormers.is_empty()
                        || !p.chimneys.is_empty()
                        || !p.roof_openings.is_empty()
                        || !p.windows.is_empty();
                    if any {
                        placements_with_facts(&p, &tectora_core::edit::position::bare_roof(&p))
                    } else {
                        json!(tectora_core::edit::position::Placements::default())
                    }
                },
                json!(tectora_core::snapshot::status_of(&geos, &p)),
                quantities_of(&geos, &p),
                tectora_core::notices::input_notices(&p, &geos),
            )
        });
        let (host, placements, stored_result, quantities, notices, refusal) = match calculated {
            Ok((h, pl, st, q, n)) => (h, pl, st, q, n, None),
            Err(r) => (
                Vec::new(),
                Value::Null,
                Value::Null,
                Value::Null,
                tectora_core::notices::unusual_values(&p),
                Some(r),
            ),
        };
        let dormers: Vec<Value> = p
            .dormers
            .iter()
            .enumerate()
            .map(|(i, d)| describe_dormer(i, d, &host))
            .collect();
        let mut v = json!({
            "id": id,
            "name": p.name,
            "notes": p.notes,
            "job": p.job,
            "parts": p.parts.iter().map(describe_part).collect::<Vec<_>>(),
            "chimneys": p.chimneys,
            "windows": p.windows,
            "roof_openings": p.roof_openings,
            "dormers": dormers,
            "placements": placements,
            "manual_lines": p.manual_lines,
            "manual_faces": p.manual_faces,
            // Towers as set_tower takes them (audit MATH-009).
            "towers": p.towers,
            "flat_roof": p.flat_roof,
            // What the builder read from the drawings (set_evidence).
            "evidence": p.evidence,
            "materials": (1..=tectora_core::model::DACAD_MATERIALS).map(|m| json!({ "material": m, "name": p.material_label(m) })).collect::<Vec<_>>(),
            "files": self.store.attachments(&id).iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
            "stored_result": stored_result,
            "quantities": quantities,
            // The recalculation the stored result is (its entry
            // for restore_offer_result), also once the change log
            // no longer holds the entry (audit 2026-11-23 HUNT-902).
            "result_recalculation": self.store.recalculation(&id),
        });
        // What reading the job left out, as the app says it on
        // open (audit 2026-11-23 ARCH-902).
        let warnings = self.load_warnings(&id);
        if !warnings.is_empty() {
            v["load_warnings"] = Value::Array(warnings);
        }
        if !notices.is_empty() {
            v["input_notices"] = json!(notices);
        }
        match refusal {
            None => {}
            Some(tectora_core::work::Refusal::TooComplex) => {
                v["too_complex"] = json!(true);
                v["note"] = json!(format!(
                    "{}. The walls and objects are listed; the roof, its figures, placements and the stored result's status are not calculated",
                    tectora_core::work::TOO_COMPLEX
                ));
            }
            Some(tectora_core::work::Refusal::Failed(d)) => {
                v["calc_error"] = json!(d);
                v["note"] = json!(
                    "the roof could not be calculated; the walls and objects are listed, its figures are not"
                );
            }
        }
        Ok(v)
    }

    pub(crate) fn create_standard_roof(&self, args: &Value) -> ToolResult {
        let kind: StandardRoof = serde_json::from_value(arg(args, "type")?.clone())
            .map_err(|_| "type must be gable, shed, hip, pyramid or half_hip".to_string())?;
        let length = arg_f64(args, "length")?.ok_or("missing `length`")?;
        let width = arg_f64(args, "width")?.unwrap_or(length);
        let pitch = arg_f64(args, "pitch_deg")?.ok_or("missing `pitch_deg`")?;
        let preset = Settings::load().roof_defaults;
        // The pitch is checked with the other wall values below, with
        // its real lower limit (HUNT-108).
        if length <= 0.0 || width <= 0.0 {
            return Err("length and width must be positive".into());
        }
        let eave = arg_f64(args, "eave_height")?.unwrap_or(preset.eave_height);
        let overhang = arg_f64(args, "overhang")?.unwrap_or(preset.overhang);
        // One check for every creating command (ARCH-007).
        tectora_core::edit::check_new_wall(pitch, eave, overhang)?;
        // The standard-roof form's bounds (ARCH-001): 4 mm typed for
        // 4 m gave a job without a roof.
        tectora_core::edit::check_standard_size(length, width)?;
        tectora_core::edit::check_job_name(arg_str(args, "name")?)?;
        let empty = Project::new(arg_str(args, "name")?);
        let mut p = empty.clone();
        p.parts
            .push(standard_roof(kind, length, width, pitch, eave, overhang));
        // The New job dialog's job data with the roof, in one change.
        apply_new_job_args(&mut p, args)?;
        refuse_new_problems(&empty, &p)?;
        self.commit(None, None, &p, arg_str(args, "summary")?)
    }

    pub(crate) fn create_project(&self, args: &Value) -> ToolResult {
        tectora_core::edit::check_job_name(arg_str(args, "name")?)?;
        let mut p = Project::new(arg_str(args, "name")?);
        let parts = arg(args, "parts")?
            .as_array()
            .ok_or("`parts` must be a list")?;
        // No parts is an empty job to draw on, as the app's New
        // job "Draw the footprint" makes.
        for (i, v) in parts.iter().enumerate() {
            p.parts
                .push(parse_part(v, i).map_err(|m| format!("part {i}: {m}"))?);
        }
        apply_new_job_args(&mut p, args)?;
        self.commit(None, None, &p, arg_str(args, "summary")?)
    }

    pub(crate) fn update_job(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        // A present key of the wrong type is refused, not ignored
        // (HUNTIO-012).
        let text = |key: &str| text_arg(args, key);
        if let Some(s) = text("name")? {
            tectora_core::edit::check_job_name(&s)?;
            p.name = s;
        }
        if let Some(s) = text("notes")? {
            p.notes = s;
        }
        for (key, slot) in [
            ("number", &mut p.job.number),
            ("customer", &mut p.job.customer),
            ("address", &mut p.job.address),
        ] {
            if let Some(s) = text(key)? {
                *slot = s;
            }
        }
        if let Some(s) = text("status")? {
            let s = s.as_str();
            let status = parse_status(s)?;
            // Leaving the draft stores the result as the offer's
            // figures: refused for a roof that cannot be calculated,
            // with the app's check (JobPanel `takeSnapshot`), also
            // when the job keeps a result stored for an earlier
            // offer, which is not of this roof (HUNT-504, ERR-303).
            // The kept result stays the offer's.
            if p.job.status == JobStatus::Draft && status != JobStatus::Draft {
                // Within the bound of a heavy job too (HUNT-1903).
                let q = p.clone();
                let fresh = self
                    .bounded(&p, move || tectora_core::snapshot::take_checked(&q))
                    .ok_or(ROOF_TOO_LONG)?
                    .map_err(|e| e.to_string())?;
                p.result_snapshot.get_or_insert(fresh);
            }
            p.set_status(status);
        }
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn show_project(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        self.live_follow(
            "showing",
            Some(&p.name),
            format!("Showing “{}”", p.name),
            &id,
        );
        Ok(json!({ "id": id, "shown": true }))
    }

    pub(crate) fn create_from_example(&self, args: &Value) -> ToolResult {
        let ex_id = arg_str(args, "example_id")?;
        let ex = tectora_core::examples::find(ex_id)
            .ok_or_else(|| format!("no example `{ex_id}`; see list_examples"))?;
        let mut p = ex.project();
        if let Some(n) = args.get("name").and_then(Value::as_str) {
            p.name = n.to_string();
        }
        // The New job dialog's job data with the roof, in one change.
        crate::tools::library::apply_new_job_args(&mut p, args)?;
        self.commit(None, None, &p, arg_str(args, "summary")?)
    }

    pub(crate) fn duplicate_project(&self, args: &Value) -> ToolResult {
        let (id, mut p) = self.load(args)?;
        let job = match args.get("job") {
            None | Some(Value::Null) => None,
            Some(j) => {
                // A number sent as a JSON number is refused, not dropped (ERR-002).
                let field = |k: &str| {
                    crate::args::text_arg(j, k)
                        .map(Option::unwrap_or_default)
                        .map_err(|m| format!("job.{m}"))
                };
                Some(tectora_core::JobInfo {
                    number: field("number")?,
                    customer: field("customer")?,
                    address: field("address")?,
                    status: tectora_core::JobStatus::Draft,
                })
            }
        };
        tectora_core::edit::check_job_name(arg_str(args, "name")?)?;
        let original = p.clone();
        tectora_core::library::prepare_copy(&mut p, arg_str(args, "name")?, job);
        // The copy's new job texts keep the rules of `update_job`
        // (ARCH-202); what the original had is copied as it is.
        tectora_core::edit::check_texts_change(Some(&original), &p)?;
        let summary = arg_str(args, "summary")?;
        let with_files = args
            .get("with_files")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        // A refused copy leaves no new job (ARCH-602).
        let new_id = self
            .store
            .copy_job(&id, &p, with_files, Some((&self.client, summary)))?;
        self.live_follow(
            "copied",
            Some(&p.name),
            format!("Copied “{}”", p.name),
            &new_id,
        );
        Ok(json!({ "id": new_id }))
    }

    pub(crate) fn delete_project(&self, args: &Value) -> ToolResult {
        let id = arg_str(args, "id")?.to_string();
        let summary = arg_str(args, "summary")?;
        // A damaged job can be deleted too, so it is not loaded first.
        let entry = self.store.delete(&id, &self.client, summary)?;
        self.live(
            "deleted",
            Some(&entry.name),
            format!("Deleted “{}”: {summary}", entry.name),
            None,
        );
        Ok(json!({
            "id": id, "deleted": true, "trash": entry,
            "note": "Moved to the library's trash for 30 days; restore_project with trash.entry brings it back.",
        }))
    }

    pub(crate) fn restore_project(&self, args: &Value) -> ToolResult {
        let entry = arg_str(args, "entry")?;
        let summary = arg_str(args, "summary")?;
        let id = self
            .store
            .restore_as(entry, &self.client)
            .map_err(crate::present::coded)?;
        let name = self
            .store
            .load(&id)
            .map(|p| p.name)
            .unwrap_or_else(|_| id.clone());
        self.live_follow(
            "restored",
            Some(&name),
            format!("Restored “{name}”: {summary}"),
            &id,
        );
        Ok(json!({ "id": id, "restored": true }))
    }

    pub(crate) fn store_result(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        // Within the bound of a heavy job too (HUNT-1903).
        let q = p.clone();
        p.result_snapshot = Some(
            self.bounded(&p, move || snapshot::take_checked(&q))
                .ok_or(crate::server::ROOF_TOO_LONG)?
                .map_err(|e| e.to_string())?,
        );
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }
}
