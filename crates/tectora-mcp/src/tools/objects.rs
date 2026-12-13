//! The object tools: chimneys, roof windows, openings, dormers, towers,
//! hand-drawn lines and faces, and moving, placing and deleting them.

use serde_json::{Value, json};
use tectora_core::edit::dormers;
use tectora_core::edit::dormers::{DormerKind, DormerParams, SectionTarget};
use tectora_core::edit::openings::{OpeningBox, opening_box, reshape_opening};
use tectora_core::edit::probe::{host_height_at, roof_height_at, snap_to_roof};
use tectora_core::edit::round::MAX_ROUND_SEGMENTS;
use tectora_core::edit::transform::{
    ItemKind, ItemRef, MAX_COPIES, PlanMap, follow_roof, item_centre, transform_items_on,
};
use tectora_core::geom::Point2;
use tectora_core::model::{ManualFace, ManualLine};
use tectora_core::settings::Settings;
use tectora_core::{Chimney, Project, RoofWindow};

use crate::Server;
use crate::args::{arg, arg_f64, arg_str, opt, parse_points, point, req};
use crate::present::round;
use crate::server::{ROOF_TOO_LONG, ToolResult, refuse_new_problems};
use crate::tools::{id_prop, schema, summary_prop};

/// Snap radius to the calculated roof's points, m (as the editor).
pub(crate) const ROOF_SNAP: f64 = 0.25;

/// A dormer as the parameters of the dormer dialog, with its side section
/// on `host` (the roof without dormers, [`dormers::host_roof`]).
pub(crate) fn describe_dormer(
    index: usize,
    d: &tectora_core::Dormer,
    host: &[tectora_core::roof::RoofGeometry],
) -> Value {
    let p = dormers::parse_dormer(d);
    let mut v = json!({
        "index": index,
        "kind": p.kind,
        "start": [p.start.x, p.start.y],
        "end": [d.end.x, d.end.y],
        "width": round(p.width, 3),
        "angle_deg": round(p.angle.to_degrees(), 2),
        "eave_height": p.eave_height,
        "overhang": p.overhang,
        "side_overhang": p.side_overhang,
    });
    match p.kind {
        DormerKind::Gable | DormerKind::Pointed | DormerKind::Hip | DormerKind::Round => {
            v["pitch_deg"] = json!(p.pitch_deg)
        }
        DormerKind::HalfHip => {
            v["pitch_deg"] = json!(p.pitch_deg);
            v["half_hip_height"] = json!(p.half_hip_height);
            v["half_hip_pitch_deg"] = json!(p.half_hip_pitch_deg);
        }
        DormerKind::Shed => v["front_pitch_deg"] = json!(p.front_pitch_deg),
        DormerKind::Trapezoid => {
            v["pitch_deg"] = json!(p.pitch_deg);
            v["front_pitch_deg"] = json!(p.front_pitch_deg);
        }
        DormerKind::General => v["edges"] = json!(d.edges),
    }
    if p.kind == DormerKind::Round {
        v["segments"] = json!(p.segments);
    }
    if p.material != tectora_core::model::DEFAULT_MATERIAL {
        v["material"] = json!(p.material);
    }
    if p.kind != DormerKind::General {
        v["section"] = describe_section(&p, host);
    }
    v
}

/// DACAD's dormer dialog section, rounded to mm; null off the roof.
pub(crate) fn describe_section(
    p: &DormerParams,
    host: &[tectora_core::roof::RoofGeometry],
) -> Value {
    let Some(h) = dormers::host_slope_in(host, p) else {
        return Value::Null;
    };
    let s = dormers::section(p, h);
    let r = |v: Option<f64>| v.map(|v| round(v, 3));
    // How far the dormer's top rises above the roof it stands on (the
    // dormer dialog's "m above the roof" note and the calc warning
    // `dormer_above_roof`, here per dormer).
    let (sin, cos) = p.angle.sin_cos();
    let inside = Point2::new(
        p.start.x + cos * p.width / 2.0 - sin * 0.01,
        p.start.y + sin * p.width / 2.0 + cos * 0.01,
    );
    let above = s
        .top_height
        .zip(tectora_core::edit::probe::building_top_at(host, inside))
        .and_then(|(t, b)| {
            let a = t - b;
            (a.is_finite() && a > tectora_core::check::DORMER_ABOVE_TOL).then(|| round(a, 3))
        });
    json!({
        "above_roof": above,
        "roof_height": round(h.height, 3),
        "roof_pitch_deg": round(s.host_pitch_deg, 2),
        "wall_height": round(s.wall_height, 3),
        "depth": r(s.depth),
        "ridge_height": r(s.ridge_height),
        "ridge_length": r(s.ridge_length),
        "roof_length": r(s.roof_length),
        "top_height": r(s.top_height),
        "roof_slope_length": r(s.host_length),
        "back_width": r(s.back_width),
    })
}

pub(crate) fn dormer_props() -> Value {
    json!({
        "kind": { "type": "string", "enum": ["gable", "pointed", "hip", "half_hip", "shed", "trapezoid", "round"], "description": "Dormer type: gable (Satteldach), pointed (Spitzgaube), hip (Walm), half_hip (Krüppelwalm), shed (Schleppgaube), trapezoid, round (Rundgaube)." },
        "start": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "Plan point [x, y] of the front's left corner seen from outside, on the roof." },
        "width": { "type": "number", "description": "Front width, m (default 2)." },
        "angle_deg": { "type": "number", "description": "Direction of the front wall, degrees; the dormer roof rises to its left. Default: along the nearest eave wall." },
        "eave_height": { "type": "number", "description": "Dormer eave height above ground, m. Default: roof height at `start` + 1 m; a `pointed` dormer's eave lies on the roof (front wall height 0, as the editor places it). Instead give one of wall_height, depth or ridge_length." },
        "wall_height": { "type": "number", "description": "Front wall height above the roof at the middle of the front, m (as the dormer dialog); sets eave_height." },
        "depth": { "type": "number", "description": "Horizontal distance from the front to where the dormer's ridge (shed: its roof) runs into the roof, m; sets eave_height." },
        "ridge_length": { "type": "number", "description": "Ridge length from its front end to the roof, m (not for shed); sets eave_height." },
        "pitch_deg": { "type": "number", "description": "Pitch of the cheek planes (gable, pointed, hip, half_hip, trapezoid), default 45." },
        "front_pitch_deg": { "type": "number", "description": "Pitch of the front plane (shed, trapezoid), default 15." },
        "overhang": { "type": "number", "description": "Overhang of the front and the cheeks together, m (default 0); front_overhang and side_overhang set them apart." },
        "front_overhang": { "type": "number", "description": "Overhang of the front only, m (the dialog's front overhang)." },
        "side_overhang": { "type": "number", "description": "Overhang of the cheeks only, m; the dormer roof is width + 2 × side_overhang wide." },
        "back_width": { "type": "number", "description": "trapezoid: width of the shed roof where it meets the roof, m, between 0 and width + 2 × side_overhang; sets pitch_deg (the cheek pitch), so do not give both." },
        "half_hip_height": { "type": "number", "description": "half_hip: height of the clipped part above the dormer eave, default 0.6." },
        "half_hip_pitch_deg": { "type": "number", "description": "half_hip: its pitch, default 60." },
        "segments": { "type": "integer", "description": "round: polygon segments per side; 0 = automatic. Too many for the width (the flattest segment under 2°) is refused with `dormer_segments`." },
        "material": { "type": "integer", "minimum": 1, "description": "Roof material number, default 1." }
    })
}

pub(crate) fn apply_dormer_fields(p: &mut DormerParams, args: &Value) -> Result<(), String> {
    if let Some(k) = opt::<DormerKind>(args, "kind")? {
        if k == DormerKind::General {
            return Err(
                "kind must be one of gable, pointed, hip, half_hip, shed, trapezoid, round".into(),
            );
        }
        p.kind = k;
    }
    if let Some(s) = point(args, "start")? {
        p.start = s;
    }
    if let Some(a) = arg_f64(args, "angle_deg")? {
        p.angle = a.to_radians();
    }
    for (key, slot) in [
        ("width", &mut p.width),
        ("eave_height", &mut p.eave_height),
        ("pitch_deg", &mut p.pitch_deg),
        ("front_pitch_deg", &mut p.front_pitch_deg),
        ("half_hip_height", &mut p.half_hip_height),
        ("half_hip_pitch_deg", &mut p.half_hip_pitch_deg),
    ] {
        if let Some(v) = arg_f64(args, key)? {
            *slot = v;
        }
    }
    if let Some(v) = arg_f64(args, "overhang")? {
        p.overhang = v;
        p.side_overhang = v;
    }
    if let Some(v) = arg_f64(args, "front_overhang")? {
        p.overhang = v;
    }
    if let Some(v) = arg_f64(args, "side_overhang")? {
        p.side_overhang = v;
    }
    for (name, v) in [("overhang", p.overhang), ("side_overhang", p.side_overhang)] {
        if !(v.is_finite() && v >= 0.0) {
            return Err(format!("{name} must be 0 or more"));
        }
    }
    if let Some(s) = opt::<u32>(args, "segments")? {
        if s > MAX_ROUND_SEGMENTS {
            return Err(format!("`segments` must be 0 to {MAX_ROUND_SEGMENTS}"));
        }
        p.segments = s;
    }
    if let Some(m) = opt::<u8>(args, "material")? {
        p.material = m.max(1);
    }
    if p.width.is_nan() || p.width <= 0.0 {
        return Err("width must be positive".into());
    }
    for (name, v) in [
        ("pitch_deg", p.pitch_deg),
        ("front_pitch_deg", p.front_pitch_deg),
        ("half_hip_pitch_deg", p.half_hip_pitch_deg),
    ] {
        if !(0.0 < v && v < 90.0) {
            return Err(format!("{name} must be between 0 and 90"));
        }
    }
    Ok(())
}

pub(crate) fn manual_line(
    v: &Value,
    geos: &[tectora_core::roof::RoofGeometry],
) -> Result<ManualLine, String> {
    let end = |key: &str| -> Result<[f64; 3], String> {
        let c: Vec<f64> = req(v, key)?;
        match c.as_slice() {
            [x, y, z] => Ok([*x, *y, *z]),
            [x, y] => Ok(snap_to_roof(geos, Point2::new(*x, *y), ROOF_SNAP)),
            _ => Err(format!("`{key}` must be [x, y] or [x, y, z]")),
        }
    };
    let code = v
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("M")
        .to_string();
    const CODES: [&str; 15] = tectora_core::model::MANUAL_LINE_CODES;
    if !CODES.contains(&code.as_str()) {
        return Err(format!("code `{code}` is not one of {}", CODES.join(", ")));
    }
    let length = arg_f64(v, "length")?;
    if let Some(l) = length {
        tectora_core::edit::check_manual_line_length(l)?;
    }
    Ok(ManualLine {
        a: end("a")?,
        b: end("b")?,
        code,
        length,
        label: v
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
}

pub(crate) fn set_openings_tool() -> Value {
    json!({
        "name": "set_openings",
        "description": "Replace the roof windows, chimneys and/or roof openings of a design (omit a list to keep it). Windows deduct width × height from their roof face; a window larger than what is left of its face is refused (check cm vs m and width vs height). Chimneys deduct their plan area / cos(pitch) and add wall-abutment lines WV/WH/WS; roof openings (holes) deduct like chimneys but their sides become an eave (uphill), a Pult (downhill) and verges.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "windows": {
                "type": "array",
                "description": "Roof windows. x, y = plan point of the lower corner at the start of the eave (left end seen from outside); width along the eave and height up the slope, in the roof plane, m.",
                "items": {
                    "type": "object",
                    "properties": { "x": { "type": "number" }, "y": { "type": "number" }, "width": { "type": "number" }, "height": { "type": "number" } },
                    "required": ["x", "y", "width", "height"]
                }
            },
            "chimneys": {
                "type": "array",
                "description": "Chimneys as convex plan polygons (`corners`), or as a rectangle: corner `x`, `y`, `width`, `depth` (all four required) and `rotation_deg`.",
                "items": {
                    "type": "object",
                    "properties": {
                        "corners": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } },
                        "x": { "type": "number" }, "y": { "type": "number" },
                        "width": { "type": "number" }, "depth": { "type": "number" }, "rotation_deg": { "type": "number" },
                        "height": { "type": "number", "description": "Top height, m above ground (drawn in 3D only; a chimney is calculated as a chimney whatever its height). Left out: 1 m above the roof at the chimney's middle, as add_object, listed in the answer's `chimney_heights_defaulted`." }
                    }
                }
            },
            "roof_openings": {
                "type": "array",
                "description": "Holes in the roof as convex plan polygons.",
                "items": {
                    "type": "object",
                    "properties": {
                        "corners": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } }
                    },
                    "required": ["corners"]
                }
            },
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

pub(crate) fn add_object_tool() -> Value {
    json!({
        "name": "add_object",
        "description": "Add one chimney, roof window or roof opening at a plan point, as the editor's toolbar places it, keeping the others (set_openings replaces whole lists). Defaults as in the editor: a chimney 0.6 × 0.6 m with its top 1 m above the roof there, an opening 1 × 1 m, both turned along the nearest eave wall (`rotation_deg` overrides); a window 0.78 × 1.18 m (width along the face, height up the slope) with its lower left corner at the point. Returns `added` {kind, index}; get_project then gives its placement and facts.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "kind": { "type": "string", "enum": ["chimney", "roof_opening", "window"] },
            "x": { "type": "number" }, "y": { "type": "number" },
            "width": { "type": "number" },
            "depth": { "type": "number", "description": "chimney and roof_opening: size across the width." },
            "height": { "type": "number", "description": "chimney: top height above ground, m (default roof + 1 m); window: length up the slope." },
            "rotation_deg": { "type": "number", "description": "chimney and roof_opening: direction of the width side (default along the nearest eave wall)." },
            "summary": summary_prop(),
        }), &["id", "kind", "x", "y", "summary"]),
    })
}

pub(crate) fn transform_items_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "transform_items",
        "description": "Move, rotate or copy single objects on the roof (not their part): dormers, chimneys, roof windows, roof openings, hand-drawn lines and faces, towers, as the user drags them in the plan or picks Duplicate / Rotate in their context menu. `rotate` turns each item about its own centre unless `centre` is given (a window keeps its anchor and only moves). With `copies` > 0 the items stay and that many copies of each are added, each one the transform applied once more; the reply lists the new indices. On a move, `follow_roof` (default true) keeps chimney tops, dormer eaves and line ends at the same height above the roof.",
        "inputSchema": schema(json!({
            "id": id,
            "items": { "type": "array", "minItems": 1, "items": { "type": "object", "properties": {
                "kind": { "type": "string", "enum": ["dormer", "chimney", "window", "roof_opening", "manual_line", "manual_face", "tower"] },
                "index": { "type": "integer", "minimum": 0 }
            }, "required": ["kind", "index"] } },
            "op": { "type": "string", "enum": ["move", "rotate", "align"], "description": "align: turn each chimney or roof opening by the smallest angle that lines its first side up with the nearest eave wall (the context menu's Align to wall)." },
            "dx": { "type": "number" }, "dy": { "type": "number" },
            "deg": { "type": "number", "description": "rotate: angle, counter-clockwise." },
            "centre": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "rotate: one pivot [x, y] for all items." },
            "copies": { "type": "integer", "minimum": 0, "maximum": 50 },
            "follow_roof": { "type": "boolean" },
            "summary": summary_prop(),
        }), &["id", "items", "op", "summary"]),
    })
}

pub(crate) fn place_item_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "place_item",
        "description": "Put a dormer, chimney, roof window or roof opening at given distances on the roof face it stands on, as the editor's dimension fields (\"From eave\", \"From left\" / \"From right\"): `from_eave` is measured along the slope from the lowest edge of the face (the eave at the overhang, or a pitch break) to the object's lowest point; `from_left` or `from_right` level along the eave from the face's edge (verge, hip, valley) to the object, at the height of its lowest point, left and right as seen looking up the slope. An omitted `from_eave` keeps the distance from the eave; omitted side values keep the place along the eave (on a hip or valley face, whose sides slant, the side distances then change). The object must stay on the same face with each given value reached, else nothing is saved and the error says why (distances are 0 or more). The object keeps its height above the roof. get_project lists each object's current `placement`.",
        "inputSchema": schema(json!({
            "id": id,
            "kind": { "type": "string", "enum": ["dormer", "chimney", "window", "roof_opening"] },
            "index": { "type": "integer", "minimum": 0 },
            "from_eave": { "type": "number", "description": "m along the slope from the eave edge of the face." },
            "from_left": { "type": "number", "description": "m from the left edge of the face (give this or from_right)." },
            "from_right": { "type": "number", "description": "m from the right edge of the face." },
            "summary": summary_prop(),
        }), &["id", "kind", "index", "summary"]),
    })
}

pub(crate) fn update_opening_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "update_opening",
        "description": "Change the position or size of one chimney, roof opening or roof window, as the object bar of the editor does. A chimney or roof opening is edited through its box: the smallest box around its plan polygon that lines up with its first side, with corner `x`, `y`, `width` along the first side, `depth` across it and `rotation_deg` (direction of the first side); every corner keeps its place in the box, so a rectangle stays a rectangle and any other shape is stretched. `height` is a chimney's top (m) or a window's height up the slope. Omitted fields keep their value; the reply has the new box.",
        "inputSchema": schema(json!({
            "id": id,
            "kind": { "type": "string", "enum": ["chimney", "roof_opening", "window"] },
            "index": { "type": "integer", "minimum": 0 },
            "x": { "type": "number" }, "y": { "type": "number" },
            "width": { "type": "number" }, "depth": { "type": "number" },
            "rotation_deg": { "type": "number" },
            "height": { "type": "number" },
            "summary": summary_prop(),
        }), &["id", "kind", "index", "summary"]),
    })
}

pub(crate) fn delete_items_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "delete_items",
        "description": "Delete parts, dormers, chimneys, roof windows, roof openings, hand-drawn lines or faces, or towers by index (indices as get_project lists them, all before the delete). A part goes with the towers standing on it (their centre in its walls and in no other building's) and with the dormers, chimneys, roof windows and roof openings on its roof (the face they stand on belongs to it; where no calculated face holds one, by the plan: a roof window by its corner, any other object by its centre, within the part's walls plus overhang and no other part's); hand-drawn lines and faces stay. The answer's `removed_with_parts` lists what went with the parts, by their indices before the delete, as the editor's Delete building question names them; where the roof could not be calculated (too complex here, or failed) and the plan decided for an object, `removed_with_parts_note` says so. Every item is checked before anything is calculated.",
        "inputSchema": schema(json!({
            "id": id,
            "items": { "type": "array", "items": { "type": "object", "properties": {
                "kind": { "type": "string", "enum": ["part", "dormer", "chimney", "window", "roof_opening", "manual_line", "manual_face", "tower"] },
                "index": { "type": "integer" }
            }, "required": ["kind", "index"] } },
            "summary": summary_prop(),
        }), &["id", "items", "summary"]),
    })
}

pub(crate) fn face_to_part_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "face_to_part",
        "description": "Turn a hand-drawn face (`set_manual` faces, index from 0 as get_project lists them) into a building with the same outline, in one change, as the editor's \"Make it a building\": a hand-drawn face only adds its area and calculates no roof; the new part gets every wall as an eave with `pitch_deg`, `eave_height` and `overhang` (default: the user's roof defaults). Use it when a footprint was traced as a face.",
        "inputSchema": schema(json!({
            "id": id,
            "index": { "type": "integer", "minimum": 0, "description": "The hand-drawn face." },
            "name": { "type": "string", "description": "Name of the new part (default Main for the first part, else Part N)." },
            "pitch_deg": { "type": "number" },
            "eave_height": { "type": "number" },
            "overhang": { "type": "number" },
            "summary": summary_prop(),
        }), &["id", "index", "summary"]),
    })
}

pub(crate) fn clear_roof_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "clear_roof",
        "description": "Remove everything drawn (parts, dormers, chimneys, roof windows, roof openings, towers, hand-drawn lines and faces) and leave an empty canvas, as the editor's Clear. Job data, notes, roof options and the stored result stay; the change can be reverted like any other.",
        "inputSchema": schema(json!({
            "id": id,
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

pub(crate) fn set_tower_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "set_tower",
        "description": "Add a tower or turret standing through the roof, or change one (`index`). A tower is a shaft of a plan `shape` (rectangle `width` × `depth`, regular `polygon` with `sides` and `width` across the flats, or `circle` of diameter `width`; rectangles and polygons may have rounded corners `corner_radius`) around `center`, turned by `rotation_deg`, whose own roof starts at `base_height` (m above ground, like eave heights) and is a stack of `tiers` from the bottom up. Each tier rises `rise` m and ends `top_width` wide (measured like `width`; 0 = a point); the plan at every height is the base shape scaled about the centre. `bulge` (m, at most half the tier's chord) curves the tier's profile: positive outward (onion), negative inward (bell). A tier with the same width at bottom and top is a vertical wall (a lantern): listed as wall area, not roof area. `material` per tier as on walls (default 2, sheet metal). The shaft is cut out of the roofs it stands in like a chimney (deduction and abutment lines WV/WH/WS), and the tower's roof adds its area, eaves (T), pitch breaks (c), Pult lines (P) and hips (G) to the totals; calc lists every tower's tiers. Without `tiers`, `preset` gives a profile in proportion to the width: pyramid, octagon, cone, helm (bell-shaped), onion, baroque (helm, onion, lantern, small onion, spire). Read heights from the section drawing: base_height is where the shaft's walls end and the tower's roof begins (over the wall line); `overhang` carries the roof on beyond the shaft to its eave. Limits: shaft width and depth 0.1-100 m, 3-64 sides, a tier rises 0-100 m and ends 0-200 m wide, at most 24 tiers a tower, 50 towers and 120 tiers of all towers in a job; each refusal ends with its code in parentheses (`tower_size`, `tower_tier_size`, `tower_overhang`, `tower_limit`, `tower_tiers_limit`, `tower_label`, …). A tower moves, is copied and is deleted with the building its centre stands in, and rises with it when the building's height changes. A new or moved tower whose shaft would stand over a chimney, roof window, opening or dormer of the job is refused with `tower_over_object: tower T would stand over <object> N (… m²)`: place it clear of them, or move the object first.",
        "inputSchema": schema(json!({
            "id": id,
            "index": { "type": "integer", "minimum": 0, "description": "Tower to change; omit to add one." },
            "preset": { "type": "string", "enum": ["pyramid", "octagon", "cone", "helm", "onion", "baroque"] },
            "label": { "type": "string" },
            "center": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
            "shape": { "type": "string", "enum": ["rectangle", "polygon", "circle"] },
            "width": { "type": "number" }, "depth": { "type": "number" },
            "sides": { "type": "integer", "minimum": 3, "maximum": 64 },
            "corner_radius": { "type": "number" }, "rotation_deg": { "type": "number" },
            "base_height": { "type": "number" },
            "overhang": { "type": "number", "minimum": 0, "maximum": tectora_core::tower::MAX_OVERHANG, "description": "Eave overhang of the tower's roof beyond the shaft, m (default 0): the first tier runs on at its pitch to the overhang line, where the eave is, overhang · tan(pitch) below base_height. For a cone on a round building with an overhang." },
            "tiers": { "type": "array", "items": { "type": "object", "properties": {
                "rise": { "type": "number" }, "top_width": { "type": "number" },
                "pitch_deg": { "type": "number", "description": "In place of `rise`: the tier's pitch along its chord (0-90° narrowing, 90-180° a tier leaning outward), the rise worked out from the width below it and `top_width`; refused with `tower_tier_pitch` when no rise of 0-100 m gives it." },
                "bulge": { "type": "number" }, "material": { "type": "integer", "minimum": 1, "description": "Roof material as on walls: 1 tiles, 2 sheet metal (default), 3 stone, 4 slate, 5 solar panels." }
            }, "required": ["top_width"] } },
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

pub(crate) fn add_dormer_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "add_dormer",
        "description": "Place a dormer on the roof. The front's left corner is `start`; get_project lists dormers with these parameters.",
        "inputSchema": schema({
            let mut p = dormer_props();
            p["id"] = id.clone();
            p["summary"] = summary_prop();
            p
        }, &["id", "kind", "start", "summary"]),
    })
}

pub(crate) fn update_dormer_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "update_dormer",
        "description": "Change a dormer: any of the add_dormer parameters; the rest is kept. Changing `kind` converts it.",
        "inputSchema": schema({
            let mut p = dormer_props();
            p["id"] = id.clone();
            p["index"] = json!({ "type": "integer" });
            p["summary"] = summary_prop();
            p
        }, &["id", "index", "summary"]),
    })
}

pub(crate) fn set_manual_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "set_manual",
        "description": "Replace the lines and/or faces drawn by hand on the calculated roof (omit a list to keep it). A line end given as [x, y] snaps to the nearest roof point within 0.25 m, else lies at height 0; [x, y, z] is taken as it is. A line of a counted code adds to that code's totals; M (dimension) and X do not. A face is a plan polygon with its pitch (default 30°) and adds its sloped area; give its corners in order around the face: an outline that crosses itself (a bow tie), touches itself at a corner or folds back along an edge is refused. A line whose ends lie on one point is refused (the editor cannot draw one), unless the job already holds it as it is. A line counting over 200 m (typed `length`, else drawn) gets the input notice `unusual_line_length` in calc and get_project.",
        "inputSchema": schema(json!({
            "id": id,
            "lines": { "type": "array", "items": { "type": "object", "properties": {
                "a": { "type": "array", "items": { "type": "number" } },
                "b": { "type": "array", "items": { "type": "number" } },
                "code": { "type": "string", "enum": ["M", "T", "F", "G", "K", "P", "OL", "OR", "OS", "c", "S", "WV", "WH", "WS", "X"] },
                "length": { "type": "number", "minimum": 0, "description": "Length to count instead of the measured one (0 or more)." },
                "label": { "type": "string" }
            }, "required": ["a", "b"] } },
            "faces": { "type": "array", "items": { "type": "object", "properties": {
                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
                "pitch_deg": { "type": "number", "minimum": 0, "maximum": 89.9 }, "label": { "type": "string" }
            }, "required": ["points"] } },
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

impl Server {
    pub(crate) fn set_openings(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        if let Some(w) = args.get("windows") {
            p.windows = serde_json::from_value::<Vec<RoofWindow>>(w.clone())
                .map_err(|e| format!("windows: {e}"))?;
            // A window larger than its face makes the face area
            // negative: refused, as in the editor.
            self.check_windows_bounded(&p)?;
        }
        // Chimneys given without a height get the editor's (and
        // `add_object`'s) default, 1 m above the roof at their middle, and
        // the answer says so (audit r25 ERR-2401: they were 0 m).
        let mut defaulted: Vec<Value> = Vec::new();
        if let Some(c) = args.get("chimneys") {
            let raw: Vec<Value> = serde_json::from_value(c.clone())
                .map_err(|_| "chimneys must be a list".to_string())?;
            let mut missing = Vec::new();
            p.chimneys = raw
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let height = match arg_f64(c, "height")? {
                        Some(h) => h,
                        None => {
                            missing.push(i);
                            0.0
                        }
                    };
                    // Corners and a rectangle together: one was dropped
                    // without a word (HUNT-004, 2026-12-13 r1).
                    let rect = ["x", "y", "width", "depth", "rotation_deg"]
                        .into_iter()
                        .find(|k| c.get(*k).is_some());
                    if let (Some(_), Some(k)) = (c.get("corners"), rect) {
                        return Err(format!(
                            "chimney index {i}: give `corners` or the rectangle `x`, `y`, `width`, `depth`, not both (`{k}` given beside `corners`)"
                        ));
                    }
                    if c.get("corners").is_none() {
                        let field = |k: &str| {
                            arg_f64(c, k)?.ok_or_else(|| {
                                format!(
                                    "chimney index {i}: a chimney needs `corners` or `x`, `y`, `width` and `depth` (`{k}` is missing)"
                                )
                            })
                        };
                        return Ok(tectora_core::edit::probe::chimney_from_rect(
                            field("x")?,
                            field("y")?,
                            field("width")?,
                            field("depth")?,
                            arg_f64(c, "rotation_deg")?.unwrap_or(0.0),
                            height,
                        ));
                    }
                    let corners = parse_points(arg(c, "corners")?)?;
                    Ok(Chimney { corners, height })
                })
                .collect::<Result<_, String>>()?;
            if !missing.is_empty() {
                let geos = self.roof_of(&p).ok_or(ROOF_TOO_LONG)?;
                for i in missing {
                    let Some(c) = p.chimneys.get_mut(i) else {
                        continue;
                    };
                    let base = tectora_core::edit::probe::chimney_default_base(&geos, &c.corners)
                        .unwrap_or(Settings::load().roof_defaults.eave_height);
                    c.height = round(base + 1.0, 2);
                    defaulted.push(json!({ "index": i, "height": c.height }));
                }
            }
        }
        if let Some(o) = args.get("roof_openings") {
            let raw: Vec<Value> = serde_json::from_value(o.clone())
                .map_err(|_| "roof_openings must be a list".to_string())?;
            p.roof_openings = raw
                .iter()
                .map(|o| {
                    let corners = parse_points(arg(o, "corners")?)?;
                    Ok(Chimney {
                        corners,
                        height: 0.0,
                    })
                })
                .collect::<Result<_, String>>()?;
        }
        // A chimney or opening without plan area (width 0 for an
        // unknown size) would take the whole roof face away.
        let flat = |list: &[Chimney], what: &str| {
            list.iter().position(|c| c.corners.len() >= 3 && !c.has_area()).map(|i| {
                format!(
                    "{what} index {i} has no plan area: give it its real width and depth (at least 1 cm each), or leave it out and tell the user its size is unknown"
                )
            })
        };
        if let Some(e) = flat(&p.chimneys, "chimney").or(flat(&p.roof_openings, "roof opening")) {
            return Err(e);
        }
        // A window of size 0 would block later edits (HUNTC-005).
        refuse_new_problems(&before, &p)?;
        let mut out = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        if !defaulted.is_empty() {
            out["chimney_heights_defaulted"] = json!(defaulted);
            let said = "chimneys given without `height` were set 1 m above the roof at their middle (chimney_heights_defaulted); tell the user, or set their heights";
            out["note"] = match out["note"].as_str() {
                Some(n) => json!(format!("{n} {said}")),
                None => json!(said),
            };
        }
        Ok(out)
    }

    pub(crate) fn add_object(&self, args: &Value) -> ToolResult {
        // The editor's toolbar Chimney / Window / Opening, placed at
        // a plan point with the editor's defaults (Editor.svelte
        // placeChimney / placeWindow / placeHole).
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let kind = arg_str(args, "kind")?;
        let x = arg_f64(args, "x")?.ok_or("missing `x`")?;
        let y = arg_f64(args, "y")?.ok_or("missing `y`")?;
        let lim = tectora_core::model::MAX_COORD;
        if !(x.is_finite() && y.is_finite() && x.abs() <= lim && y.abs() <= lim) {
            return Err("`x` or `y` is out of range".into());
        }
        let rotation = match arg_f64(args, "rotation_deg")? {
            Some(r) => r,
            None => {
                let a = tectora_core::edit::dormers::nearest_wall_angle(
                    &p.parts,
                    tectora_core::geom::Point2::new(x, y),
                );
                round(a.to_degrees(), 2)
            }
        };
        let index = match kind {
            "chimney" => {
                let w = arg_f64(args, "width")?.unwrap_or(0.6);
                let d = arg_f64(args, "depth")?.unwrap_or(0.6);
                let mut c = tectora_core::edit::probe::chimney_from_rect(x, y, w, d, rotation, 0.0);
                c.height = match arg_f64(args, "height")? {
                    Some(h) => h,
                    None => {
                        // 1 m above the roof at the chimney's middle.
                        let geos = self.roof_of(&p).ok_or(ROOF_TOO_LONG)?;
                        let base =
                            tectora_core::edit::probe::chimney_default_base(&geos, &c.corners)
                                .unwrap_or(Settings::load().roof_defaults.eave_height);
                        round(base + 1.0, 2)
                    }
                };
                p.chimneys.push(c);
                p.chimneys.len() - 1
            }
            "roof_opening" => {
                if args.get("height").is_some_and(|h| !h.is_null()) {
                    return Err("a roof opening has no height".into());
                }
                let w = arg_f64(args, "width")?.unwrap_or(1.0);
                let d = arg_f64(args, "depth")?.unwrap_or(1.0);
                p.roof_openings
                    .push(tectora_core::edit::probe::chimney_from_rect(
                        x, y, w, d, rotation, 0.0,
                    ));
                p.roof_openings.len() - 1
            }
            "window" => {
                if args.get("rotation_deg").is_some_and(|h| !h.is_null()) {
                    return Err("a roof window follows its face; it has no rotation".into());
                }
                p.windows.push(RoofWindow {
                    x,
                    y,
                    width: arg_f64(args, "width")?.unwrap_or(0.78),
                    height: arg_f64(args, "height")?.unwrap_or(1.18),
                });
                self.check_windows_bounded(&p)?;
                p.windows.len() - 1
            }
            other => {
                return Err(format!(
                    "`kind` must be chimney, roof_opening or window, not `{other}`"
                ));
            }
        };
        let flat = p
            .chimneys
            .last()
            .filter(|_| kind == "chimney")
            .or(p.roof_openings.last().filter(|_| kind == "roof_opening"))
            .is_some_and(|c| !c.has_area());
        if flat {
            return Err(
                "the object has no plan area: give it a width and depth of at least 1 cm".into(),
            );
        }
        refuse_new_problems(&before, &p)?;
        let mut out = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        out["added"] = json!({ "kind": kind, "index": index });
        Ok(out)
    }

    pub(crate) fn place_item(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let kind: tectora_core::edit::transform::ItemKind = serde_json::from_value(
            args.get("kind").cloned().unwrap_or(Value::Null),
        )
        .map_err(|_| "`kind` must be dormer, chimney, window or roof_opening".to_string())?;
        let index: usize = req(args, "index")?;
        let it = tectora_core::edit::transform::ItemRef { kind, index };
        let (fe, fl, fr) = (
            arg_f64(args, "from_eave")?,
            arg_f64(args, "from_left")?,
            arg_f64(args, "from_right")?,
        );
        // Kind, index and distances at once, before any roof
        // (HUNT-2001); the move and its new placement within the
        // work bound, and for a heavy job within the commit timeout.
        tectora_core::edit::position::check_place(&p, it, fe, fl, fr)?;
        let q = p.clone();
        let (moved, q) = self
            .bounded(&p, move || {
                let mut q = q;
                tectora_core::work::calculate(|| {
                    let moved = tectora_core::edit::position::place(&mut q, it, fe, fl, fr);
                    let pl = tectora_core::edit::position::placement(&q, it);
                    (moved, pl)
                })
                .map(|r| (r, q))
            })
            .ok_or(crate::server::ROOF_TOO_LONG)?
            .map_err(|e| match e {
                tectora_core::work::Refusal::TooComplex => crate::server::ROOF_TOO_LONG.to_string(),
                tectora_core::work::Refusal::Failed(d) => d,
            })?;
        let (moved, pl) = moved;
        if !moved? {
            return Err("the object already is at these distances".into());
        }
        p = q;
        refuse_new_problems(&before, &p)?;
        let r = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        Ok(json!({ "saved": r, "placement": pl }))
    }

    pub(crate) fn face_to_part(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let index: usize = req(args, "index")?;
        let preset = tectora_core::settings::Settings::load().roof_defaults;
        let n = p.parts.len();
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if n == 0 {
                    "Main".into()
                } else {
                    format!("Part {}", n + 1)
                }
            });
        tectora_core::edit::face_to_part(
            &mut p,
            index,
            &name,
            arg_f64(args, "pitch_deg")?.unwrap_or(preset.pitch_deg),
            arg_f64(args, "eave_height")?.unwrap_or(preset.eave_height),
            arg_f64(args, "overhang")?.unwrap_or(preset.overhang),
        )?;
        refuse_new_problems(&before, &p)?;
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn clear_roof(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        if !tectora_core::edit::clear_roof(&mut p) {
            return Err("the job has nothing drawn to clear".into());
        }
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn transform_items(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let items: Vec<ItemRef> = serde_json::from_value(arg(args, "items")?.clone())
            .map_err(|e| format!("items: {e}"))?;
        if items.is_empty() {
            return Err("`items` is empty".into());
        }
        if items.len() > 500 {
            return Err("at most 500 items".into());
        }
        let mut seen = std::collections::HashSet::new();
        if let Some(d) = items.iter().find(|it| !seen.insert(**it)) {
            return Err(format!("{:?} {} is listed twice", d.kind, d.index));
        }
        let copies: u32 = opt(args, "copies")?.unwrap_or(0);
        if copies > MAX_COPIES {
            return Err(format!("at most {MAX_COPIES} copies"));
        }
        let moved = match arg_str(args, "op")? {
            "move" => {
                let (dx, dy) = (
                    arg_f64(args, "dx")?.unwrap_or(0.0),
                    arg_f64(args, "dy")?.unwrap_or(0.0),
                );
                if !(dx.is_finite() && dy.is_finite() && dx.abs() < 1e4 && dy.abs() < 1e4) {
                    return Err("dx and dy must be finite and under 10 km".into());
                }
                let from: Vec<Point2> =
                    items.iter().filter_map(|&it| item_centre(&p, it)).collect();
                // A move or turn reads no roof.
                let out =
                    transform_items_on(&mut p, &items, PlanMap::Move { dx, dy }, copies, &[])?;
                if opt::<bool>(args, "follow_roof")?.unwrap_or(true) {
                    // Too complex to calculate here: moved as given, said (HUNT-1802).
                    let Some(geos) = self.roof_of(&before) else {
                        return self.items_reply(&id, &before, &p, args, out, true);
                    };
                    let n = items.len();
                    let pairs: Vec<_> = out
                        .iter()
                        .enumerate()
                        .map(|(j, &r)| {
                            let a = from[j % n];
                            let k = (j / n + 1) as f64;
                            (r, a, Point2::new(a.x + dx * k, a.y + dy * k))
                        })
                        .collect();
                    follow_roof(&mut p, &pairs, |q| host_height_at(&geos, q));
                }
                out
            }
            "rotate" => {
                let deg = arg_f64(args, "deg")?.ok_or("missing `deg`")?;
                if !deg.is_finite() {
                    return Err("`deg` must be finite".into());
                }
                match point(args, "centre")? {
                    Some(c) => transform_items_on(
                        &mut p,
                        &items,
                        PlanMap::Rotate { centre: c, deg },
                        copies,
                        &[],
                    )?,
                    None => {
                        let mut out = Vec::new();
                        for &it in &items {
                            let c = item_centre(&p, it).ok_or_else(|| {
                                format!("{:?} {} does not exist", it.kind, it.index)
                            })?;
                            out.extend(transform_items_on(
                                &mut p,
                                &[it],
                                PlanMap::Rotate { centre: c, deg },
                                copies,
                                &[],
                            )?);
                        }
                        out
                    }
                }
            }
            "align" => {
                let mut out = Vec::new();
                for &it in &items {
                    let corners = match it.kind {
                        ItemKind::Chimney => p.chimneys.get(it.index),
                        ItemKind::RoofOpening => p.roof_openings.get(it.index),
                        _ => return Err("align turns only chimneys and roof openings".into()),
                    }
                    .ok_or_else(|| format!("{:?} {} does not exist", it.kind, it.index))?
                    .corners
                    .clone();
                    let c = item_centre(&p, it)
                        .ok_or_else(|| format!("{:?} {} does not exist", it.kind, it.index))?;
                    if corners.len() < 2 {
                        continue;
                    }
                    let now = (corners[1].y - corners[0].y)
                        .atan2(corners[1].x - corners[0].x)
                        .to_degrees();
                    let want = dormers::nearest_wall_angle(&p.parts, c).to_degrees();
                    // Any quarter turn of a rectangle lines up the same.
                    let mut d = (want - now).rem_euclid(90.0);
                    if d > 45.0 {
                        d -= 90.0;
                    }
                    let d = (d * 1e4).round() / 1e4;
                    if d.abs() < 1e-6 {
                        continue;
                    }
                    out.extend(transform_items_on(
                        &mut p,
                        &[it],
                        PlanMap::Rotate { centre: c, deg: d },
                        0,
                        &[],
                    )?);
                }
                out
            }
            other => return Err(format!("unknown op `{other}`")),
        };
        self.items_reply(&id, &before, &p, args, moved, false)
    }

    /// The commit of [`Server::transform_items`] with the items it made;
    /// `unfollowed`: a move that could not follow the roof (too complex to
    /// calculate here, HUNT-1802) says so.
    pub(crate) fn items_reply(
        &self,
        id: &str,
        before: &Project,
        p: &Project,
        args: &Value,
        moved: Vec<ItemRef>,
        unfollowed: bool,
    ) -> ToolResult {
        // Copies of towers over their limits, as set_tower refuses them.
        tectora_core::edit::towers::check_tower_counts(p)
            .map_err(|e| format!("{e}; nothing was saved"))?;
        let mut reply = self.commit(Some(id), Some(before), p, arg_str(args, "summary")?)?;
        if let Some(o) = reply.as_object_mut() {
            o.insert("items".into(), json!(moved));
            if unfollowed {
                o.insert(
                    "follow_roof_note".into(),
                    json!("the roof of this job takes too long to calculate here, so the items were moved as given, without following the roof (chimney tops and dormer eaves keep their heights); tell the user"),
                );
            }
        }
        Ok(reply)
    }

    pub(crate) fn update_opening(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let index: usize = req(args, "index")?;
        let kind = arg_str(args, "kind")?;
        let num = |k: &str| -> Result<Option<f64>, String> {
            match arg_f64(args, k)? {
                Some(v) if !v.is_finite() => Err(format!("`{k}` must be a finite number")),
                v => Ok(v),
            }
        };
        let reply_box = match kind {
            "window" => {
                if num("depth")?.is_some() || num("rotation_deg")?.is_some() {
                    return Err("a roof window has x, y, width and height (up the slope)".into());
                }
                let w = p
                    .windows
                    .get_mut(index)
                    .ok_or_else(|| format!("window {index} does not exist"))?;
                w.x = num("x")?.unwrap_or(w.x);
                w.y = num("y")?.unwrap_or(w.y);
                w.width = num("width")?.unwrap_or(w.width);
                w.height = num("height")?.unwrap_or(w.height);
                if !(w.width >= 0.01 && w.height >= 0.01 && w.width <= 100.0 && w.height <= 100.0) {
                    return Err("width and height must be between 0.01 and 100 m".into());
                }
                let out = json!({ "x": w.x, "y": w.y, "width": w.width, "height": w.height });
                self.check_windows_bounded(&p)?;
                out
            }
            "chimney" | "roof_opening" => {
                let list = if kind == "chimney" {
                    &mut p.chimneys
                } else {
                    &mut p.roof_openings
                };
                let c = list
                    .get_mut(index)
                    .ok_or_else(|| format!("{kind} {index} does not exist"))?;
                let was = opening_box(&c.corners)
                    .ok_or_else(|| format!("{kind} {index} has no area to resize"))?;
                let to = OpeningBox {
                    x: num("x")?.unwrap_or(was.x),
                    y: num("y")?.unwrap_or(was.y),
                    width: num("width")?.unwrap_or(was.width),
                    depth: num("depth")?.unwrap_or(was.depth),
                    rotation_deg: num("rotation_deg")?.unwrap_or(was.rotation_deg),
                };
                c.corners = reshape_opening(&c.corners, &to)?;
                if let Some(h) = num("height")? {
                    if kind != "chimney" {
                        return Err("a roof opening has no height".into());
                    }
                    c.height = h;
                }
                json!(opening_box(&c.corners))
            }
            other => return Err(format!("unknown kind `{other}`")),
        };
        let mut reply = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        if let Some(o) = reply.as_object_mut() {
            o.insert("box".into(), reply_box);
        }
        Ok(reply)
    }

    /// `set_tower`: adds a tower from a preset, or changes tower `index`;
    /// fields given override the preset or the tower's own.
    pub(crate) fn set_tower(&self, args: &Value) -> ToolResult {
        use tectora_core::edit::towers::{TowerPreset, preset, set_tower};
        use tectora_core::tower::{TowerShape, TowerTier};
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        // A negative or broken index is said as such, as for `edit_walls`
        // (audit r23, rest of r22 HUNT-2105), not with serde's words.
        let index: Option<usize> = match args.get("index") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .filter(|&i| i < 1 << 32)
                    .ok_or_else(|| format!("`index` must be a tower index from 0, not {v}"))?
                    as usize,
            ),
        };
        let mut t = match index {
            Some(i) => p.towers.get(i).cloned().ok_or_else(|| {
                format!("tower {i} does not exist (the job has {})", p.towers.len())
            })?,
            None => {
                let center = point(args, "center")?.ok_or("missing `center` [x, y]")?;
                let width = arg_f64(args, "width")?.ok_or("missing `width`")?;
                let base = arg_f64(args, "base_height")?.ok_or("missing `base_height`")?;
                let kind: TowerPreset = opt(args, "preset")?.unwrap_or(TowerPreset::Pyramid);
                preset(kind, center, width, base)
            }
        };
        if index.is_some() {
            if let Some(c) = point(args, "center")? {
                t.center = c;
            }
            if let Some(w) = arg_f64(args, "width")? {
                t.width = w;
            }
            if let Some(b) = arg_f64(args, "base_height")? {
                t.base_height = b;
            }
            if let Some(kind) = opt::<TowerPreset>(args, "preset")? {
                // A preset on an existing tower replaces its profile, sized
                // to its width, the new one when given in the same call
                // (audit ARCH-003; `tiers` below still wins).
                let fresh = preset(kind, t.center, t.width, t.base_height);
                t.shape = fresh.shape;
                t.sides = fresh.sides;
                t.corner_radius = fresh.corner_radius;
                t.tiers = fresh.tiers;
            }
        }
        if let Some(shape) = opt::<TowerShape>(args, "shape")? {
            t.shape = shape;
        }
        if args.get("depth").is_some() {
            t.depth = arg_f64(args, "depth")?;
        }
        if let Some(n) = opt::<u32>(args, "sides")? {
            t.sides = n;
        }
        if let Some(r) = arg_f64(args, "corner_radius")? {
            t.corner_radius = r;
        }
        if let Some(r) = arg_f64(args, "rotation_deg")? {
            t.rotation_deg = r;
        }
        if let Some(o) = arg_f64(args, "overhang")? {
            t.overhang = o;
        }
        if let Some(l) = opt::<String>(args, "label")? {
            t.label = l;
        }
        if let Some(tiers) = opt::<Vec<Value>>(args, "tiers")? {
            // A tier's `pitch_deg` in place of `rise`, as the tower dialog's
            // pitch column (audit r2 UX-010): from the width below it.
            let mut below = t.width;
            t.tiers = tiers
                .iter()
                .enumerate()
                .map(|(k, v)| {
                    let at = |m: String| format!("tier {k}: {m}");
                    let top_width =
                        arg_f64(v, "top_width")?.ok_or_else(|| at("missing `top_width`".into()))?;
                    let rise = match (arg_f64(v, "rise")?, arg_f64(v, "pitch_deg")?) {
                        (Some(_), Some(_)) => {
                            return Err(at("give `rise` or `pitch_deg`, not both".into()));
                        }
                        (Some(r), None) => r,
                        (None, Some(p)) => {
                            tectora_core::edit::towers::rise_for_pitch(below, top_width, p)
                                .map_err(at)?
                        }
                        (None, None) => return Err(at("missing `rise` or `pitch_deg`".into())),
                    };
                    below = top_width;
                    Ok(TowerTier {
                        rise,
                        top_width,
                        bulge: arg_f64(v, "bulge")?.unwrap_or(0.0),
                        // As on walls (audit: 0 counted as tiles).
                        material: match v.get("material") {
                            None | Some(Value::Null) => tectora_core::tower::DEFAULT_TOWER_MATERIAL,
                            Some(m) => crate::args::material_arg(m).map_err(at)?,
                        },
                    })
                })
                .collect::<Result<_, String>>()?;
        }
        let i = set_tower(&mut p, index, t)?;
        let r = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        let calc = p.towers[i].calculate();
        Ok(json!({
            "saved": r,
            "index": i,
            "roof_area_m2": calc.as_ref().map(|c| round(c.roof_area(), 2)),
            "wall_area_m2": calc.as_ref().map(|c| round(c.wall_area(), 2)),
            "top_height_m": calc.as_ref().map(|c| round(c.top_height, 3)),
        }))
    }

    pub(crate) fn delete_items(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let items: Vec<Value> = req(args, "items")?;
        let mut list: Vec<(String, usize)> = items
            .iter()
            .map(|v| Ok((arg_str(v, "kind")?.to_string(), req::<usize>(v, "index")?)))
            .collect::<Result<_, String>>()?;
        list.sort();
        list.dedup();
        let mut gone: std::collections::BTreeMap<&str, std::collections::BTreeSet<usize>> =
            Default::default();
        for (kind, i) in &list {
            let len = match kind.as_str() {
                "part" => p.parts.len(),
                "dormer" => p.dormers.len(),
                "chimney" => p.chimneys.len(),
                "window" => p.windows.len(),
                "roof_opening" => p.roof_openings.len(),
                "manual_line" => p.manual_lines.len(),
                "manual_face" => p.manual_faces.len(),
                "tower" => p.towers.len(),
                other => return Err(format!("unknown kind `{other}`")),
            };
            if *i >= len {
                return Err(format!("{kind} {i} does not exist"));
            }
            gone.entry(kind.as_str()).or_default().insert(*i);
        }
        // Every argument is checked; now the buildings' towers and the
        // objects on their roofs (the rule of the editor's Delete building,
        // edit::transform::removed_by_delete, toolbar check C2) are judged
        // on the job as it is, before anything is removed, from the roof
        // calculated within the bound (review ARCH-001); too complex to
        // calculate here, by the plan alone.
        let parts: Vec<usize> = gone
            .get("part")
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default();
        let mut by_plan = false;
        let with = if parts.is_empty() {
            None
        } else {
            let objects =
                p.dormers.len() + p.chimneys.len() + p.windows.len() + p.roof_openings.len();
            let roof = if objects == 0 {
                Some(Vec::new())
            } else {
                self.bare_roof_of(&p)
            };
            let (r, plan) = tectora_core::edit::transform::removal_judged(
                &p,
                &parts,
                roof.as_deref().unwrap_or(&[]),
            )?;
            by_plan = plan;
            Some(r)
        };
        let listed = |kind: &str| -> Vec<usize> {
            gone.get(kind)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default()
        };
        let joined = |kind: &str, also: Option<&Vec<usize>>| -> Vec<usize> {
            let mut v = listed(kind);
            v.extend(also.into_iter().flatten().copied());
            v
        };
        // One removal with the editor's Delete building (ARCH-003).
        let all = tectora_core::edit::transform::Removal {
            towers: joined("tower", with.as_ref().map(|w| &w.towers)),
            dormers: joined("dormer", with.as_ref().map(|w| &w.dormers)),
            chimneys: joined("chimney", with.as_ref().map(|w| &w.chimneys)),
            windows: joined("window", with.as_ref().map(|w| &w.windows)),
            roof_openings: joined("roof_opening", with.as_ref().map(|w| &w.roof_openings)),
        };
        tectora_core::edit::transform::apply_removal(&mut p, &parts, &all)?;
        fn take<T>(v: &mut Vec<T>, idx: Option<&std::collections::BTreeSet<usize>>) {
            // Highest index first, so the others keep theirs.
            for &i in idx.into_iter().flatten().rev() {
                if i < v.len() {
                    v.remove(i);
                }
            }
        }
        take(&mut p.manual_lines, gone.get("manual_line"));
        take(&mut p.manual_faces, gone.get("manual_face"));
        let mut out = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        if let (Some(w), Some(o)) = (with, out.as_object_mut()) {
            o.insert(
                "removed_with_parts".into(),
                serde_json::to_value(&w).map_err(|e| e.to_string())?,
            );
            if by_plan {
                o.insert(
                    "removed_with_parts_note".into(),
                    json!(crate::tools::BY_PLAN_DELETE_NOTE),
                );
            }
        }
        Ok(out)
    }

    pub(crate) fn dormer(&self, args: &Value, add: bool) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        let (index, mut params) = if add {
            let start = point(args, "start")?.ok_or("missing `start`")?;
            let kind: DormerKind = req(args, "kind")?;
            let angle = dormers::nearest_wall_angle(&p.parts, start);
            // The eave height is filled in from the roof once the
            // arguments are checked (HUNT-1802).
            (
                p.dormers.len(),
                dormers::default_params(kind, start, angle, f64::NAN),
            )
        } else {
            let i: usize = req(args, "index")?;
            let d = p
                .dormers
                .get(i)
                .ok_or_else(|| format!("dormer {i} does not exist"))?;
            let mut params = dormers::parse_dormer(d);
            if params.kind == DormerKind::General && args.get("kind").is_none() {
                return Err(format!(
                    "dormer {i} is not one of the standard kinds; give `kind` to rebuild it"
                ));
            }
            if params.kind == DormerKind::General {
                params.kind = DormerKind::Gable;
            }
            (i, params)
        };
        apply_dormer_fields(&mut params, args)?;
        let targets: Vec<SectionTarget> = [
            (
                "wall_height",
                SectionTarget::WallHeight as fn(f64) -> SectionTarget,
            ),
            ("depth", SectionTarget::Depth),
            ("ridge_length", SectionTarget::RidgeLength),
        ]
        .into_iter()
        .filter_map(|(k, f)| arg_f64(args, k).transpose().map(|v| v.map(f)))
        .collect::<Result<_, _>>()?;
        let target = match targets.as_slice() {
            [] => None,
            [t] => {
                if args.get("eave_height").is_some() {
                    return Err(
                        "give eave_height or one of wall_height, depth, ridge_length, not both"
                            .into(),
                    );
                }
                Some(*t)
            }
            _ => return Err("give only one of wall_height, depth, ridge_length".into()),
        };
        let back_width = arg_f64(args, "back_width")?;
        if back_width.is_some() {
            if params.kind != DormerKind::Trapezoid {
                return Err("back_width is only for a trapezoid dormer".into());
            }
            if args.get("pitch_deg").is_some() {
                return Err(
                    "give back_width or pitch_deg, not both: the back width sets the cheek pitch"
                        .into(),
                );
            }
        }
        // The arguments are checked: now the roof, within the bound of a
        // write (HUNT-1802). The roof without the dormers: a dormer already
        // standing at this start is no roof to place on (MATH-004 r1).
        let host_roof = self.host_roof_of(&p).ok_or(crate::server::ROOF_TOO_LONG)?;
        // A kind whose eave has its own place (a pointed dormer's lies on
        // the roof) is solved for it when nothing else sets the eave and
        // the kind is given (MATH-004, 2026-12-13 r1).
        let target = match target {
            None if args.get("eave_height").is_none()
                && args.get("kind").is_some()
                && dormers::host_slope_in(&host_roof, &params).is_some() =>
            {
                dormers::default_target(params.kind)
            }
            t => t,
        };
        if params.eave_height.is_nan() {
            // The roof height just inside the front, as the editor places it.
            let (start, angle) = (params.start, params.angle);
            let inside = Point2::new(start.x - angle.sin() * 0.01, start.y + angle.cos() * 0.01);
            let host = roof_height_at(&host_roof, inside).unwrap_or(3.0);
            params.eave_height = round(host + 1.0, 2);
        }
        if target.is_some() || back_width.is_some() {
            let host = dormers::host_slope_in(&host_roof, &params)
                .ok_or("the dormer's front is not on the roof, so wall_height, depth, ridge_length and back_width cannot be used; give eave_height and pitch_deg")?;
            params = dormers::solve(&params, host, target, back_width)?;
        }
        // The pitch and eave rules of the editor's dormer bar (MATH-001,
        // MATH-003): a dormer flatter than 2° or below the roof is left out
        // or takes the building's roof with it.
        let host = dormers::host_slope_in(&host_roof, &params);
        dormers::check_params(&params, host).map_err(|(code, why)| format!("{code}: {why}"))?;
        let mut d = dormers::build_dormer(&params);
        if let Some(old) = p.dormers.get(index) {
            d.host_wall = old.host_wall;
            p.dormers[index] = d;
        } else {
            p.dormers.push(d);
        }
        let mut out = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        // The host is the roof without the dormers: the same as before the save.
        out["dormer"] = describe_dormer(index, &p.dormers[index], &host_roof);
        Ok(out)
    }

    pub(crate) fn set_manual(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        if let Some(faces) = opt::<Vec<Value>>(args, "faces")? {
            p.manual_faces = faces
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let points =
                        parse_points(arg(v, "points")?).map_err(|m| format!("face {i}: {m}"))?;
                    let pitch_deg = arg_f64(v, "pitch_deg")?.unwrap_or(30.0);
                    tectora_core::edit::check_manual_face_pitch(pitch_deg)
                        .map_err(|m| format!("face {i}: {m}"))?;
                    let face = ManualFace {
                        points,
                        pitch_deg,
                        label: v
                            .get("label")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    };
                    // Corners out of order (a bow tie) are refused (HUNT-1801).
                    tectora_core::edit::check_manual_face(&face)
                        .map_err(|(_, m)| format!("face {i}: {m}"))?;
                    Ok(face)
                })
                .collect::<Result<_, String>>()?;
        }
        // The faces are checked before the lines snap to the roof, so a
        // refused face answers at once (HUNT-1802).
        let mut unsnapped = false;
        if let Some(lines) = opt::<Vec<Value>>(args, "lines")? {
            let parse = |geos: &[tectora_core::roof::RoofGeometry]| {
                lines
                    .iter()
                    .enumerate()
                    .map(|(i, v)| manual_line(v, geos).map_err(|m| format!("line {i}: {m}")))
                    .collect::<Result<Vec<_>, _>>()
            };
            // Every line checked without the roof first (HUNT-1802).
            parse(&[])?;
            // Snap to the roof as it is without the hand-drawn lines; too
            // complex to calculate here: saved as given, said (HUNT-1802).
            let geos = if lines.is_empty() {
                Vec::new()
            } else {
                self.roof_of(&p).unwrap_or_else(|| {
                    unsnapped = true;
                    Vec::new()
                })
            };
            p.manual_lines = parse(&geos)?;
            // A line without length, which the editor cannot draw, is
            // refused (toolbar check C7); one the job already holds as it
            // is stays, so a job with one remains editable.
            for (i, l) in p.manual_lines.iter().enumerate() {
                if let Err(m) = tectora_core::edit::check_manual_line_ends(l.a, l.b)
                    && !before.manual_lines.iter().any(|o| o.a == l.a && o.b == l.b)
                {
                    return Err(format!("line {i}: {m}"));
                }
            }
        }
        let mut out = self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?;
        if unsnapped {
            out["snap_note"] = json!(
                "the roof of this job takes too long to calculate here, so the lines were saved as given, without snapping to the roof (an end given as [x, y] lies at height 0); tell the user"
            );
        }
        Ok(out)
    }
}
