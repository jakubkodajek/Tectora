//! The tools: their schemas in `tools/list` order and their annotations.
//! Each module holds the schemas and handlers of one domain.

use serde_json::{Value, json};

pub(crate) mod check;
pub(crate) mod drawings;
pub(crate) mod files;
pub(crate) mod helpers;
pub(crate) mod library;
pub(crate) mod objects;
pub(crate) mod reports;
pub(crate) mod results;
pub(crate) mod review;
pub(crate) mod session;
pub(crate) mod settings;
pub(crate) mod walls;

pub(crate) fn schema(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}

pub(crate) fn edge_props() -> Value {
    json!({
        "pitch_deg": { "type": "number", "description": "Roof pitch rising from the edge, degrees: 2 to below 90 for an eave (use `gable` for a gable wall). Given on a gable without `gable: true`, it makes the wall an eave and removes its half_hip (its breaks stay)." },
        "gable": { "type": "boolean", "description": "true = gable wall (no roof plane rises from it)." },
        "eave_height": { "type": "number", "description": "Eave height above ±0.00 at the overhang line, m." },
        "overhang": { "type": "number", "description": "Horizontal eave overhang, m." },
        "half_hip": {
            "type": ["object", "null"],
            "description": "Gable edges only: Krüppelwalm; its `height` lies above the eave (refused at or below it). null removes it.",
            "properties": { "height": { "type": "number" }, "pitch_deg": { "type": "number" } }
        },
        "clad": { "type": "boolean", "description": "Gable (or a wall leaning outward) covered with the roof material: its area counts as roof area (the editor's \"Clad gable\")." },
        "direction_deg": { "type": "number", "description": "Direction change walls only (zero-length markers from edit_walls insert_direction_change): the direction the roof turns to, degrees counter-clockwise from +x. Add 180 to flip it." },
        "priority": {
            "type": "integer",
            "enum": [0, 1],
            "description": "Priority. Where this plane meets a parallel plane of another pitch in a horizontal line, the plane with priority 1 ends there; with no priority the steeper plane ends."
        },
        "material": {
            "type": "integer",
            "minimum": 1,
            "description": "Roof material of the wall's faces, by number: 1 tiles (default), 2 sheet metal, 3 stone, 4 slate, 5 solar panels. Splits the roof area by material."
        },
        "breaks": {
            "type": ["array", "null"],
            "description": "Pitch breaks (Knick, e.g. mansard): from each `height` (m above ±0.00, above the eave: refused at or below it, i.e. less than 2.5 cm above it) the plane continues at `pitch_deg`. [] or null removes them. Only on an eave wall or a gable with `half_hip` (above it): refused on a plain gable and at or below the half-hip. On a wall without a half-hip, `gable: true` (without `half_hip` in the same change) clears them, also on a gable that has them stored; `half_hip: null` on a gable clears them too.",
            "items": {
                "type": "object",
                "properties": { "height": { "type": "number" }, "pitch_deg": { "type": "number" } },
                "required": ["height", "pitch_deg"]
            }
        }
    })
}

/// Edge fields plus the selection of edges, for `update_edges`.
pub(crate) fn edge_change_props() -> Value {
    let mut p = edge_props();
    p["indices"] = json!({ "type": "array", "items": { "type": "integer" } });
    p["index"] = json!({ "type": "integer" });
    p["all"] = json!({ "type": "boolean", "description": "Apply to every wall of the part. A pitch_deg given with all leaves gables and direction changes as they are." });
    p
}

pub(crate) fn summary_prop() -> Value {
    json!({ "type": "string", "description": "One sentence for the user on what you changed and why (shown in the app)." })
}

/// A job id, as most tools take it.
pub(crate) fn id_prop() -> Value {
    json!({ "type": "string" })
}

/// A part index, as the editing tools take it.
pub(crate) fn part_prop() -> Value {
    json!({ "type": "integer", "description": "Part index (default 0)." })
}

/// A string out of `list`.
pub(crate) fn target_prop(list: &[&str]) -> Value {
    json!({ "type": "string", "enum": list })
}

pub(crate) fn tools() -> Value {
    let mut list = Value::Array(vec![
        settings::tectora_guide_tool(),
        settings::get_settings_tool(),
        settings::update_settings_tool(),
        library::list_projects_tool(),
        library::get_project_tool(),
        library::create_standard_roof_tool(),
        library::create_project_tool(),
        walls::update_edges_tool(),
        walls::set_outline_tool(),
        walls::add_part_tool(),
        library::update_job_tool(),
        objects::set_openings_tool(),
        results::calc_tool(),
        results::calc_breakdown_tool(),
        objects::add_object_tool(),
        results::roof_at_tool(),
        results::line_details_tool(),
        library::show_project_tool(),
        review::revert_last_change_tool(),
        walls::edit_walls_tool(),
        walls::transform_part_tool(),
        objects::transform_items_tool(),
        objects::place_item_tool(),
        objects::update_opening_tool(),
        walls::add_shape_part_tool(),
        objects::delete_items_tool(),
        objects::face_to_part_tool(),
        walls::set_part_height_tool(),
        objects::clear_roof_tool(),
        objects::set_tower_tool(),
        objects::add_dormer_tool(),
        objects::update_dormer_tool(),
        objects::set_manual_tool(),
        helpers::set_roof_options_tool(),
        helpers::roof_helper_tool(),
        review::get_history_tool(),
        review::get_review_tool(),
        review::revert_to_tool(),
        library::list_examples_tool(),
        library::create_from_example_tool(),
        library::duplicate_project_tool(),
        library::delete_project_tool(),
        library::list_deleted_tool(),
        library::restore_project_tool(),
        files::list_files_tool(),
        files::attach_file_tool(),
        files::remove_file_tool(),
        files::export_job_tool(),
        results::export_list_tool(),
        results::export_plan_tool(),
        files::import_job_tool(),
        library::store_result_tool(),
        check::set_evidence_tool(),
        check::check_roof_tool(),
        session::start_check_tool(),
        session::report_finding_tool(),
        session::finish_check_tool(),
        session::cancel_check_tool(),
        session::get_check_tool(),
        review::restore_offer_result_tool(),
        library::get_schema_tool(),
        reports::create_bug_report_tool(),
        reports::send_bug_reports_tool(),
        reports::discard_bug_report_tool(),
        reports::list_bug_reports_tool(),
        reports::read_bug_report_tool(),
    ]);
    if let Value::Array(a) = &mut list {
        a.extend(drawings::tools());
        for t in a.iter_mut() {
            let name = t["name"].as_str().unwrap_or_default().to_string();
            let ann = annotations(&name, t);
            t["annotations"] = ann;
        }
    }
    list
}

/// Tools that delete or overwrite something the activity log cannot bring
/// back with Revert (a job, a file, the folders in the settings).
pub(crate) const DESTRUCTIVE: &[&str] = &[
    "delete_project",
    "remove_file",
    "export_job",
    "export_plan",
    "update_settings",
    "clear_roof",
    "delete_items",
    "discard_bug_report",
];

/// Tools that reach outside this computer: they upload a bug report to the
/// developers' relay (`openWorldHint`).
pub(crate) const SENDS: &[&str] = &["create_bug_report", "send_bug_reports"];

/// MCP tool annotations (spec 2025-06-18, `ToolAnnotations`). Clients use
/// them to group tools for their permission prompts: Claude Desktop offers
/// "Always allow" per group of read-only and write tools, so a user can stop
/// the prompts for everything that only reads. A tool reads only when it
/// takes no `summary` (every write needs one, `AGENTS.md`). Everything is
/// local, except the tools in [`SENDS`], which upload a bug report to the
/// developers and say so with `openWorldHint`.
pub(crate) fn annotations(name: &str, tool: &Value) -> Value {
    let writes = tool["inputSchema"]["properties"].get("summary").is_some();
    let mut title: String = name.replace('_', " ");
    if let Some(c) = title.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    let mut a = json!({
        "title": title,
        "readOnlyHint": !writes,
        "openWorldHint": SENDS.contains(&name),
    });
    if writes {
        a["destructiveHint"] = json!(DESTRUCTIVE.contains(&name));
    }
    a
}

/// The note of `delete_items` when the plan decided what went with a part
/// because the roof could not be calculated (`removal_judged`).
pub(crate) const BY_PLAN_DELETE_NOTE: &str = "the roof of this job takes too long to calculate here or fails, so what went with the buildings was judged by the plan: a roof window by its corner, any other object by its centre, within a building's eaves and no other building's (one within several stays); tell the user";

/// The note of `transform_part` when the plan decided what went with the
/// part because the roof could not be calculated.
pub(crate) const BY_PLAN_TRANSFORM_NOTE: &str = "the roof of this job takes too long to calculate here or fails, so the objects on the building went with it by the plan: a roof window by its corner, any other object by its centre, within its eaves and no other building's (one within several stays); tell the user";
