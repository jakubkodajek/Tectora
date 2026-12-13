//! The wall tools: outlines, parts, wall edits, part transforms, shaped
//! parts and building heights. The geometry comes from [`tectora_core::edit`],
//! the same code the app's dialogs use.

use serde_json::{Value, json};
use tectora_core::RoofPart;
use tectora_core::edit::corners::corner_group;
use tectora_core::edit::plain_edge;
use tectora_core::edit::transform::{
    MAX_COPIES, MAX_POLYGON_SIDES, PlanMap, offset_wall, part_centre, regular_polygon,
    transform_part_judged,
};
use tectora_core::examples::{StandardRoof, standard_roof};
use tectora_core::geom::Point2;
use tectora_core::settings::Settings;

use crate::Server;
use crate::args::{
    apply_edge_fields, apply_edge_fields_with, arc_segments, arg, arg_f64, arg_str, default_edge,
    edge_index, edge_indices, opt, parse_part, parse_points, part_arg, part_index, point, req,
};
use crate::present::round;
use crate::server::{ROOF_TOO_LONG, ToolResult, refuse_new_problems};
use crate::tools::{edge_change_props, edge_props, id_prop, part_prop, schema, summary_prop};

pub(crate) fn update_edges_tool() -> Value {
    json!({
        "name": "update_edges",
        "description": "Change roof definitions of edges (pitch, gable, eave height, overhang, half-hip, breaks, priority, material). Select the edges of each change with one of `indices`, `index` or `all: true` (two in one change are refused).",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "part": { "type": "integer", "description": "Part index (default 0)." },
            "changes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": edge_change_props()
                }
            },
            "summary": summary_prop(),
        }), &["id", "changes", "summary"]),
    })
}

pub(crate) fn set_outline_tool() -> Value {
    let part_schema = part_schema();
    json!({
        "name": "set_outline",
        "description": "Replace the footprint points of a part. Edge definitions are kept by index; new edges copy the previous last edge or `defaults`. Towers of the part left standing on no building are deleted with the old outline.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "part": { "type": "integer" },
            "points": part_schema["properties"]["points"].clone(),
            "defaults": { "type": "object", "properties": edge_props() },
            "summary": summary_prop(),
        }), &["id", "points", "summary"]),
    })
}

pub(crate) fn add_part_tool() -> Value {
    let part_schema = part_schema();
    json!({
        "name": "add_part",
        "description": "Add another roof part (e.g. a wing or garage) to an existing design.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "part": part_schema,
            "summary": summary_prop(),
        }), &["id", "part", "summary"]),
    })
}

pub(crate) fn edit_walls_tool() -> Value {
    let id = id_prop();
    let part = part_prop();
    json!({
        "name": "edit_walls",
        "description": "Edit the walls of a part step by step, as in the plan editor. Operations, applied in order: move_point {index, x, y}; insert_point {after, x, y} (new corner on wall `after`, which keeps its roof definition); delete_point {index} (a part keeps at least 3 walls); set_length {index, length} (the angles stay: the end corner and the corners after it up to the next parallel wall move along the wall, so a rectangle stays a rectangle; with no parallel wall only the end corner moves); insert_direction_change {index} (a zero-length marker wall at the wall's start that turns the roof); shift_wall {index, distance} (moves the wall parallel, + outward, its neighbours stretched); round_corner {index, radius, segments?} (rounds the corner at the start of wall `index` into an arc of short walls tangent to both walls; the arc walls carry the roof definition of the wall before the corner); bend_wall {index, bulge, segments?} (bends wall `index` into an arc whose middle stands `bulge` m off the wall, + outward, at most half the wall; the arc walls keep its roof definition, but a gable becomes eaves like its neighbour: an apse). Arcs get 11.25° steps, 15° where a step would be under 0.4 m, unless `segments` (2-64) is given; the roof is calculated on the walls as for any polygon. An arc is refused (the reason ends with its code) when its walls would be under 0.15 m (`arc_too_short`), its corners turn under 2° (`arc_flat`: too many walls or too slight a bend; a tangent arc meets its walls at half a step), it would touch another wall (`arc_touches`), the bend is under 0.005 m or over half the wall (`arc_bulge`) or the radius under 0.01 m or too large for the walls (`arc_radius_min`, `arc_radius_max`). Wall indices after an arc shift by the walls it added. straighten_arc {index} (the arc wall `index` belongs to, found by its shape: at least 3 consecutive walls of one length whose corners turn alike by 2° to 60°; a rounded corner, an arc meeting both walls beside it tangentially where those walls run on to meet, becomes that sharp corner again, each wall keeping its roof definition; any other arc becomes one straight wall from its start to its end with the roof definition of its first wall, so a gable bent into an apse comes back as that eave: set the gable again; refused with `arc_none` when the wall is no part of an arc; an arc of 2 walls is not recognised); reshape_arc {index, bulge, segments?} (change an arc: straighten_arc, then bend_wall on the straight wall with the new bulge; the arc's first wall keeps its index; get_project's walls do not mark arcs); change_corner_radius {index, radius, segments?} (give the rounded corner wall `index` belongs to a new radius: the sharp corner restored, then round_corner with the new radius; refused with `arc_none` when the wall is no part of a rounded corner). rename {name}. A point moved onto a neighbouring corner merges into it, as a corner dragged there in the plan (the walls after it move down by one index).",
        "inputSchema": schema(json!({
            "id": id, "part": part,
            "operations": { "type": "array", "items": { "type": "object", "properties": {
                "op": { "type": "string", "enum": ["move_point", "insert_point", "delete_point", "set_length", "insert_direction_change", "shift_wall", "round_corner", "bend_wall", "straighten_arc", "reshape_arc", "change_corner_radius", "rename"] },
                "index": { "type": "integer" }, "after": { "type": "integer" },
                "x": { "type": "number" }, "y": { "type": "number" },
                "radius": { "type": "number" }, "bulge": { "type": "number" }, "segments": { "type": "integer", "minimum": 2, "maximum": 64 },
                "length": { "type": "number" }, "distance": { "type": "number" }, "name": { "type": "string" }
            }, "required": ["op"] } },
            "summary": summary_prop(),
        }), &["id", "operations", "summary"]),
    })
}

pub(crate) fn transform_part_tool() -> Value {
    let id = id_prop();
    let part = part_prop();
    json!({
        "name": "transform_part",
        "description": "Move, rotate or mirror a part together with the dormers, chimneys, roof windows, openings, towers and hand-drawn lines and faces on it; with `copies` > 0 the part stays and that many copies are added, each one the transform applied once more (copy, copy-rotate, copy-mirror). The dormers, chimneys, roof windows and roof openings that go with the part are those delete_items would remove with it (the face they stand on; no object goes with two parts), the towers those on it and no other part, the hand-drawn lines and faces those within its walls and no other part's; a mirror puts each window on the mirror image of its outline. On a job too complex to calculate here a mirror is refused; where the plan decided for an object because the roof could not be calculated, `objects_note` says so.",
        "inputSchema": schema(json!({
            "id": id, "part": part,
            "op": { "type": "string", "enum": ["move", "rotate", "mirror"] },
            "dx": { "type": "number" }, "dy": { "type": "number" },
            "centre": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "rotate/mirror: pivot or a point on the mirror line [x, y]; default the part's centre." },
            "deg": { "type": "number", "description": "rotate: angle, counter-clockwise; mirror: direction of the mirror line." },
            "copies": { "type": "integer", "minimum": 0, "maximum": 50, "description": "Copies to add (a mirror: 0 or 1)." },
            "summary": summary_prop(),
        }), &["id", "op", "summary"]),
    })
}

pub(crate) fn add_shape_part_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "add_shape_part",
        "description": "Add a part from a shape: a standard roof on a rectangle (gable, shed, hip, pyramid, half_hip) or a regular polygon with a hip roof on every wall. Without `at`, a standard roof is placed 2 m right of the existing parts (as in the app). With `replace_part` it replaces that part instead, and without `at` the new roof takes the old part's place (the lowest x and y of its corners on the old part's); towers of the old part that stand on no building then are deleted with it.",
        "inputSchema": schema(json!({
            "id": id,
            "shape": { "type": "string", "enum": ["gable", "shed", "hip", "pyramid", "half_hip", "regular_polygon"] },
            "length": { "type": "number" }, "width": { "type": "number" },
            "sides": { "type": "integer", "minimum": 3, "maximum": 64, "description": "regular_polygon: number of walls." },
            "side": { "type": "number", "description": "regular_polygon: wall length, m." },
            "rotation_deg": { "type": "number" },
            "at": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "Standard roof: its first corner; polygon: its centre [x, y]. Default: 2 m right of the parts (a polygon: 0, 0); with `replace_part`, the replaced part's place." },
            "pitch_deg": { "type": "number" }, "eave_height": { "type": "number" }, "overhang": { "type": "number" },
            "name": { "type": "string" },
            "replace_part": { "type": "integer", "description": "Index of the part the new roof replaces (its name and place are kept unless `name` or `at` is given)." },
            "summary": summary_prop(),
        }), &["id", "shape", "summary"]),
    })
}

pub(crate) fn set_part_height_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "set_part_height",
        "description": "Set the height of a building (part) in one change, as the editor's \"Building height\" and \"Eave height\" fields. Give `height` for the building height (top of the walls, m above ground): the roof moves with it, every wall's eave height, pitch breaks and half-hips shift by the change, and so do the dormers, chimneys, towers (their base_height) and hand-drawn lines on it; each wall keeps its own eave below or above the wall top. The building height itself changes no roof figure (the roof is calculated from the eave heights; an eave is measured at the overhang line and is usually lower than the building). Give `eave_height` instead to put every wall of the part at that eave height (breaks, half-hips and objects move with them) and keep the building height. Where buildings of different heights meet, the roofs are joined by their eave heights, so use it to make a wing lower or higher than the main roof. To change only some walls, use update_edges.",
        "inputSchema": schema(json!({
            "id": id,
            "part": { "type": "integer", "minimum": 0, "description": "Part index (as get_project lists them)." },
            "height": { "type": "number", "minimum": tectora_core::edit::height::MIN_PART_HEIGHT, "maximum": tectora_core::edit::height::MAX_PART_HEIGHT, "description": "Building height (top of the walls), m above ground. Give this or eave_height." },
            "eave_height": { "type": "number", "minimum": tectora_core::edit::height::MIN_PART_HEIGHT, "maximum": tectora_core::edit::height::MAX_PART_HEIGHT, "description": "Eave height of every wall, m above ground. Give this or height." },
            "summary": summary_prop(),
        }), &["id", "part", "summary"]),
    })
}

/// The schema of one part (`create_project`, `set_outline`, `add_part`).
pub(crate) fn part_schema() -> Value {
    json!({
    "type": "object",
    "properties": {
        "name": { "type": "string" },
        "points": {
            "type": "array",
            "description": "Wall-line footprint corners [[x, y], …] in metres, in order.",
            "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }
        },
        "defaults": { "type": "object", "description": "Values for every edge.", "properties": edge_props() },
        "edges": {
            "type": "array",
            "description": "Optional per-edge overrides; edge i runs from points[i] to points[i+1].",
            "items": { "type": "object", "properties": edge_props() }
        }
    },
    "required": ["points"]
    })
}

impl Server {
    pub(crate) fn update_edges(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let pi = part_arg(args)?;
        let part = p
            .parts
            .get_mut(pi)
            .ok_or_else(|| format!("part {pi} does not exist"))?;
        let changes = arg(args, "changes")?
            .as_array()
            .ok_or("`changes` must be a list")?;
        // A wall's eave is not the building height: the building
        // keeps the height it shows (RoofPart::freeze_height).
        if changes.iter().any(|c| c.get("eave_height").is_some()) {
            part.freeze_height();
        }
        for c in changes {
            // As the editor's "apply to all walls": a pitch for every
            // wall leaves gables and direction changes as they are,
            // unless the same change turns the gables into eaves
            // (then they take that pitch, ERR-020).
            let all = c.get("all").and_then(Value::as_bool) == Some(true);
            let to_eave = c.get("gable").and_then(Value::as_bool) == Some(false);
            let mut no_pitch = c.clone();
            if let Some(o) = no_pitch.as_object_mut() {
                o.remove("pitch_deg");
            }
            let preset = Settings::load().roof_defaults.pitch_deg;
            for i in edge_indices(c, part.edges.len())? {
                let e = &part.edges[i];
                let keep = all && ((e.is_gable() && !to_eave) || e.direction_rad.is_some());
                let fallback = tectora_core::edit::eave_pitch(&part.edges, i, None, preset);
                apply_edge_fields_with(
                    &mut part.edges[i],
                    if keep { &no_pitch } else { c },
                    Some(fallback),
                )
                .map_err(|m| format!("edge {i}: {m}"))?;
            }
        }
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn set_outline(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let pi = part_arg(args)?;
        let old = p
            .parts
            .get(pi)
            .ok_or_else(|| format!("part {pi} does not exist"))?
            .clone();
        let points = parse_points(arg(args, "points")?)?;
        // A part stored without walls (ERR-010) takes the new-roof
        // defaults, as `add_part` does.
        let mut template = match old.edges.last() {
            Some(e) => e.clone(),
            None => default_edge(&json!({}))?,
        };
        template.half_hip = None;
        template.direction_rad = None;
        if let Some(d) = args.get("defaults") {
            apply_edge_fields(&mut template, d)?;
        }
        let edges = points
            .iter()
            .enumerate()
            .map(|(i, pt)| {
                let mut e = old
                    .edges
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| template.clone());
                e.start = *pt;
                e.direction_rad = None;
                e
            })
            .collect();
        let mut part = RoofPart {
            // A new outline keeps the building's height (review ARCH-001).
            height: old.height,
            name: old.name,
            edges,
        };
        part.normalize_ccw();
        // Towers left standing on no building go with the old
        // outline (audit r2 UX-003).
        tectora_core::edit::transform::replace_part(&mut p, pi, part)?;
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn add_part(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let part = parse_part(arg(args, "part")?, p.parts.len())?;
        p.parts.push(part);
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn set_part_height(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let part: usize = req(args, "part")?;
        match (arg_f64(args, "height")?, arg_f64(args, "eave_height")?) {
            (Some(h), None) => {
                if !tectora_core::edit::height::set_part_height(&mut p, part, h)? {
                    return Err(format!("part {part} already is {h} m high"));
                }
            }
            (None, Some(h)) => {
                if !tectora_core::edit::height::set_part_eave_height(&mut p, part, h)? {
                    return Err(format!(
                        "every wall of part {part} already has eave height {h} m"
                    ));
                }
            }
            _ => {
                return Err("give one of `height` (building) or `eave_height` (every wall)".into());
            }
        }
        refuse_new_problems(&before, &p)?;
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn edit_walls(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let pi = part_index(args, &p)?;
        let ops = arg(args, "operations")?
            .as_array()
            .ok_or("`operations` must be a list")?;
        for (k, op) in ops.iter().enumerate() {
            let at = |m: String| format!("operation {k}: {m}");
            let part = &mut p.parts[pi];
            let n = part.edges.len();
            let xy = || -> Result<Point2, String> {
                Ok(Point2::new(
                    arg_f64(op, "x")?.ok_or("missing `x`")?,
                    arg_f64(op, "y")?.ok_or("missing `y`")?,
                ))
            };
            match arg_str(op, "op").map_err(at)? {
                "move_point" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let to = xy().map_err(at)?;
                    // As a corner drag in the plan: direction changes on the
                    // corner move with it.
                    for j in corner_group(&part.edges, i) {
                        part.edges[j].start = to;
                    }
                    // A corner dropped onto its neighbour merges into it,
                    // as at the end of a corner drag in the plan (the
                    // later operations' indices count without it).
                    tectora_core::edit::corners::merge_dropped_corner(&mut part.edges, i);
                }
                "insert_point" => {
                    let i = edge_index(op, "after", n).map_err(at)?;
                    let mut e = part.edges[i].clone();
                    e.start = xy().map_err(at)?;
                    e.half_hip = None;
                    e.direction_rad = None;
                    e.source = None;
                    part.edges.insert(i + 1, e);
                }
                "delete_point" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let real = part
                        .edges
                        .iter()
                        .filter(|e| e.direction_rad.is_none())
                        .count();
                    if part.edges[i].direction_rad.is_none() && real <= 3 {
                        return Err(at("a part keeps at least 3 walls".into()));
                    }
                    part.edges.remove(i);
                }
                "set_length" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let len = arg_f64(op, "length")?
                        .filter(|l| *l > 0.0)
                        .ok_or_else(|| at("`length` must be positive".into()))?;
                    // As the wall bar's length field: the angles stay (UX-005).
                    if !tectora_core::edit::corners::set_wall_length(&mut part.edges, i, len) {
                        return Err(at("the wall is a direction change or has no length".into()));
                    }
                }
                "insert_direction_change" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let e = part.edges[i].clone();
                    let ang = tectora_core::edit::corners::default_direction(&part.edges, i);
                    // The wall's own definition, as the editor's "Direction
                    // change" button makes it; a gable's marker gets the
                    // pitch for new roofs from the settings.
                    let mut marker = e.clone();
                    marker.half_hip = None;
                    marker.breaks.clear();
                    marker.clad = false;
                    if e.is_gable() {
                        marker.pitch_deg = tectora_core::settings::Settings::load()
                            .roof_defaults
                            .pitch_deg;
                    }
                    marker.direction_rad = Some(ang);
                    part.edges.insert(i, marker);
                }
                "shift_wall" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let d =
                        arg_f64(op, "distance")?.ok_or_else(|| at("missing `distance`".into()))?;
                    if !offset_wall(part, i, d) {
                        return Err(at(
                            "a neighbouring wall runs parallel; no corner can be found".into(),
                        ));
                    }
                }
                "rename" => part.name = arg_str(op, "name").map_err(at)?.to_string(),
                "round_corner" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let r = arg_f64(op, "radius")?.ok_or_else(|| at("missing `radius`".into()))?;
                    let segs = arc_segments(op).map_err(at)?;
                    tectora_core::edit::arcs::round_corner(part, i, r, segs).map_err(at)?;
                }
                "bend_wall" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let b = arg_f64(op, "bulge")?.ok_or_else(|| at("missing `bulge`".into()))?;
                    let segs = arc_segments(op).map_err(at)?;
                    tectora_core::edit::arcs::bend_wall(part, i, b, segs).map_err(at)?;
                }
                "straighten_arc" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    tectora_core::edit::arcs::straighten(part, i).map_err(at)?;
                }
                "reshape_arc" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let b = arg_f64(op, "bulge")?.ok_or_else(|| at("missing `bulge`".into()))?;
                    let segs = arc_segments(op).map_err(at)?;
                    tectora_core::edit::arcs::reshape(part, i, b, segs).map_err(at)?;
                }
                "change_corner_radius" => {
                    let i = edge_index(op, "index", n).map_err(at)?;
                    let r = arg_f64(op, "radius")?.ok_or_else(|| at("missing `radius`".into()))?;
                    let segs = arc_segments(op).map_err(at)?;
                    tectora_core::edit::arcs::change_corner_radius(part, i, r, segs).map_err(at)?;
                }
                other => return Err(at(format!("unknown op `{other}`"))),
            }
        }
        // An arc that makes the outline invalid is refused, as in the
        // editor (audit ARCH-005).
        let arcs = ops.iter().any(|o| {
            matches!(
                o.get("op").and_then(Value::as_str),
                Some(
                    "round_corner"
                        | "bend_wall"
                        | "straighten_arc"
                        | "reshape_arc"
                        | "change_corner_radius"
                )
            )
        });
        if arcs && let Some(e) = tectora_core::edit::arcs::outline_spoiled(&before, &p) {
            return Err(format!("{e}; nothing was saved"));
        }
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn transform(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let pi = part_index(args, &p)?;
        let centre = point(args, "centre")?.unwrap_or_else(|| part_centre(&p.parts[pi]));
        let m = match arg_str(args, "op")? {
            "move" => PlanMap::Move {
                dx: arg_f64(args, "dx")?.unwrap_or(0.0),
                dy: arg_f64(args, "dy")?.unwrap_or(0.0),
            },
            "rotate" => PlanMap::Rotate {
                centre,
                deg: arg_f64(args, "deg")?.ok_or("missing `deg`")?,
            },
            "mirror" => PlanMap::Mirror {
                centre,
                deg: arg_f64(args, "deg")?.ok_or("missing `deg`")?,
            },
            other => return Err(format!("unknown op `{other}`")),
        };
        let copies: u32 = opt(args, "copies")?.unwrap_or(0);
        if copies > MAX_COPIES {
            return Err(format!("at most {MAX_COPIES} copies"));
        }
        // The second mirror image is the part itself, stacked on it (HUNTC-001).
        if matches!(m, PlanMap::Mirror { .. }) && copies > 1 {
            return Err("a mirror adds at most 1 copy (a second mirror image lies on the building itself); use copies 0 or 1, or `rotate` / `move` with copies for a row".into());
        }
        // What stands on the building (by the face, Delete building's
        // rule) and for a mirror which way each window's width runs come
        // from the roof without objects, within the bound (review
        // ARCH-001). Too complex to calculate here: a move or turn takes the
        // objects by the plan and says so; a mirror cannot turn a window
        // over without its face.
        let objects = p.dormers.len() + p.chimneys.len() + p.windows.len() + p.roof_openings.len();
        let roof = if objects == 0 {
            Some(Vec::new())
        } else {
            self.bare_roof_of(&p)
        };
        if roof.is_none() && m.flips() {
            return Err(ROOF_TOO_LONG.into());
        }
        let (_, by_plan) =
            transform_part_judged(&mut p, pi, m, copies, roof.as_deref().unwrap_or(&[]));
        tectora_core::edit::towers::check_tower_counts(&p)
            .map_err(|e| format!("{e}; nothing was saved"))?;
        let mut out = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        if by_plan && let Some(o) = out.as_object_mut() {
            o.insert(
                "objects_note".into(),
                json!(crate::tools::BY_PLAN_TRANSFORM_NOTE),
            );
        }
        Ok(out)
    }

    pub(crate) fn add_shape_part(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let preset = tectora_core::settings::Settings::load().roof_defaults;
        let pitch = arg_f64(args, "pitch_deg")?.unwrap_or(preset.pitch_deg);
        let eave = arg_f64(args, "eave_height")?.unwrap_or(preset.eave_height);
        let overhang = arg_f64(args, "overhang")?.unwrap_or(preset.overhang);
        tectora_core::edit::check_new_wall(pitch, eave, overhang)?;
        let at = point(args, "at")?;
        let shape = arg_str(args, "shape")?;
        let mut part = if shape == "regular_polygon" {
            let sides: usize = req(args, "sides")?;
            let side = arg_f64(args, "side")?.ok_or("missing `side`")?;
            if !(3..=MAX_POLYGON_SIDES).contains(&sides) || side.is_nan() || side <= 0.0 {
                return Err(format!(
                    "a polygon needs 3 to {MAX_POLYGON_SIDES} sides of positive length"
                ));
            }
            // The standard-roof form's side bounds (HUNTC-007): a side of
            // 1 cm left walls without length after the corners' rounding.
            tectora_core::edit::check_standard_size(side, side)
                .map_err(|m| m.replacen("length", "side", 1))?;
            let c = at.unwrap_or(Point2::new(0.0, 0.0));
            let pts = regular_polygon(
                c,
                sides,
                side,
                arg_f64(args, "rotation_deg")?.unwrap_or(0.0),
            );
            RoofPart {
                height: None,
                name: String::new(),
                edges: pts
                    .into_iter()
                    .map(|q| plain_edge(q, pitch, eave, overhang))
                    .collect(),
            }
        } else {
            let kind: StandardRoof = serde_json::from_value(json!(shape))
                .map_err(|_| format!("unknown shape `{shape}`"))?;
            let length = arg_f64(args, "length")?.ok_or("missing `length`")?;
            let width = arg_f64(args, "width")?.unwrap_or(length);
            if !(length > 0.0 && width > 0.0) {
                return Err("length and width must be positive".into());
            }
            tectora_core::edit::check_standard_size(length, width)?;
            let mut part = standard_roof(kind, length, width, pitch, eave, overhang);
            let (dx, dy) = match at {
                Some(q) => (q.x, q.y),
                None if args.get("replace_part").is_none() => {
                    let max_x = p
                        .parts
                        .iter()
                        .flat_map(|q| q.edges.iter().map(|e| e.start.x))
                        .reduce(f64::max);
                    (max_x.map_or(0.0, |x| x + 2.0), 0.0)
                }
                None => (0.0, 0.0),
            };
            for e in &mut part.edges {
                e.start = Point2::new(round(e.start.x + dx, 3), round(e.start.y + dy, 3));
            }
            part
        };
        let replace: Option<usize> = opt(args, "replace_part")?;
        // Replacing without `at`: the new roof takes the old one's place
        // (its lowest corner x and y), as the editor's "Replace the
        // selected building" (toolbar check C3; it was put at 0,0).
        if at.is_none()
            && let Some(old) = replace.and_then(|r| p.parts.get(r))
        {
            tectora_core::edit::transform::put_in_place_of(&mut part, old);
        }
        part.name = match (args.get("name").and_then(Value::as_str), replace) {
            (Some(n), _) => n.to_string(),
            (None, Some(r)) => p.parts.get(r).map(|q| q.name.clone()).unwrap_or_default(),
            (None, None) if p.parts.is_empty() => "Main".into(),
            (None, None) => format!("Part {}", p.parts.len() + 1),
        };
        part.normalize_ccw();
        match replace {
            // Towers left standing on no building go with it (audit r2
            // UX-003), as in the editor.
            Some(r) => {
                tectora_core::edit::transform::replace_part(&mut p, r, part)?;
            }
            None => p.parts.push(part),
        }
        // As every other creating tool: no new input problem (HUNTC-007).
        refuse_new_problems(&before, &p)?;
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }
}
