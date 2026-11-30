//! The calculation helpers and the roof options.

use serde_json::{Value, json};
use tectora_core::edit::calc::{BuildUpEave, Target};
use tectora_core::edit::helper;
use tectora_core::edit::helper::{HelperRequest, HipBy, Neighbour, ParallelStep};
use tectora_core::edit::round::ArcMode;

use crate::Server;
use crate::args::{arg_f64, arg_str, edge_index, opt, part_index, req};
use crate::present::patches_json;
use crate::server::ToolResult;
use crate::tools::{id_prop, part_prop, schema, summary_prop, target_prop};

pub(crate) fn set_roof_options_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "set_roof_options",
        "description": "Whole-roof options: `flat_roof` (calculate as a flat roof at the highest eave; dormers are left out) and `material_names` (own names of materials 1, 2, …; an empty name keeps the default).",
        "inputSchema": schema(json!({
            "id": id,
            "flat_roof": { "type": "boolean" },
            "material_names": { "type": "array", "items": { "type": "string" } },
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

pub(crate) fn roof_helper_tool() -> Value {
    let id = id_prop();
    let part = part_prop();
    let target = target_prop;
    json!({
        "name": "roof_helper",
        "description": "The calculation helpers of the roof definition, for wall `edge` of a part. Returns the values they would set; with `apply: true` it also saves them. Tools: triangle (pitch from two of width, rafter, ridge height; with breaks, the top break's pitch); parallel (two facing walls meeting in a ridge: type values in `steps` as in the dialog, solve for pitch, eave, overhang or position); point (the plane through a 3D point: `point` [x, y, z] or `point_index` into the roof corner list it returns); merge (walls parallel to this one take its plane; eave, overhang or position); hip (pitches of this wall and its neighbour from a hip or valley length and both rafters or eave pieces); build_up (correct for a build-up thickness); round_roof (this wall and the facing one get the polygon of a circular arc: default, radius, ridge or length). Tool `context` saves nothing and answers what the dialog shows before anything is typed: `opposite` (facing wall), `span`, `current` (where the two roofs meet now: w, h), `breaks`, `mates` (the walls the merge tool offers) and `roof_points` with their `kind`. Every answer also gives `unchanged` (true when every value the helper gives is the wall's already) and, where they apply, `rafters` (parallel: rafter lengths of this wall and the facing one), `default_arc`, `min_radius` and `span` (round_roof); point without `point` also lists `roof_point_kinds`.",
        "inputSchema": schema(json!({
            "id": id, "part": part,
            "edge": { "type": "integer" },
            "tool": { "type": "string", "enum": ["context", "triangle", "parallel", "point", "merge", "hip", "build_up", "round_roof"] },
            "target": target(&["pitch", "eave", "overhang", "position"]),
            "width": { "type": "number" }, "rafter": { "type": "number" }, "ridge": { "type": "number" },
            "width_includes_overhang": { "type": "boolean", "description": "triangle (default false) and parallel (default true)." },
            "steps": { "type": "array", "items": { "type": "object", "properties": {
                "field": { "type": "string", "enum": ["width_a", "width_b", "rafter_a", "rafter_b", "ridge", "top"], "description": "a = this wall, b = the facing wall; top = width of a flat strip between two ridges." },
                "value": { "type": "number" }
            }, "required": ["field", "value"] } },
            "point": { "type": "array", "items": { "type": "number" } },
            "point_index": { "type": "integer" },
            "walls": { "type": "array", "items": { "type": "integer" }, "description": "merge: walls to merge (default all parallel walls facing the same way)." },
            "neighbour": { "type": "string", "enum": ["next", "prev"] },
            "hip": { "type": "number" },
            "by": { "type": "string", "enum": ["rafters", "eaves"] },
            "first": { "type": "number", "description": "hip: rafter or eave piece of this wall." },
            "second": { "type": "number", "description": "hip: rafter or eave piece of the neighbour." },
            "thickness": { "type": "number" },
            "eave": { "type": "string", "enum": ["normal", "horizontal", "vertical"] },
            "mode": { "type": "string", "enum": ["default", "radius", "ridge", "length"] },
            "value": { "type": "number" },
            "segments": { "type": "integer" },
            "eave_height": { "type": "number", "description": "round_roof: eave height of the arc (default the wall's)." },
            "overhang": { "type": "number", "description": "round_roof: overhang of the arc (default the wall's)." },
            "apply": { "type": "boolean" },
            "summary": summary_prop(),
        }), &["id", "edge", "tool"]),
    })
}

impl Server {
    pub(crate) fn set_roof_options(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let mut p = before.clone();
        if let Some(f) = opt::<bool>(args, "flat_roof")? {
            p.flat_roof = f;
        }
        if let Some(names) = opt::<Vec<String>>(args, "material_names")? {
            p.material_names = names;
            while p.material_names.last().is_some_and(|n| n.trim().is_empty()) {
                p.material_names.pop();
            }
        }
        self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)
    }

    pub(crate) fn roof_helper(&self, args: &Value) -> ToolResult {
        let (id, before) = self.load(args)?;
        let pi = part_index(args, &before)?;
        let es = &before.parts[pi].edges;
        let edge = edge_index(args, "edge", es.len())?;
        let target: Option<Target> = opt(args, "target")?;
        let need_target = || {
            target.ok_or_else(|| "missing `target` (pitch, eave, overhang or position)".to_string())
        };
        let req = match arg_str(args, "tool")? {
            "triangle" => HelperRequest::Triangle {
                width: arg_f64(args, "width")?,
                rafter: arg_f64(args, "rafter")?,
                ridge: arg_f64(args, "ridge")?,
                width_includes_overhang: opt(args, "width_includes_overhang")?.unwrap_or(false),
            },
            "parallel" => {
                let target = need_target()?;
                let steps: Vec<Value> = req(args, "steps")?;
                let mut parsed = Vec::with_capacity(steps.len());
                for s in &steps {
                    parsed.push(ParallelStep {
                        field: req(s, "field")?,
                        value: arg_f64(s, "value")?.ok_or("missing `value`")?,
                    });
                }
                HelperRequest::Parallel {
                    target,
                    steps: parsed,
                    width_includes_overhang: opt(args, "width_includes_overhang")?.unwrap_or(true),
                }
            }
            "point" => {
                let target = need_target()?;
                // The arguments first; the roof only for its corner points,
                // within the bound of a write (HUNT-1802).
                let kinded = || {
                    self.roof_of(&before)
                        .map(|geos| tectora_core::edit::probe::roof_corner_points_kinded(&geos))
                        .ok_or(crate::server::ROOF_TOO_LONG)
                };
                let corners =
                    || kinded().map(|k| k.into_iter().map(|(q, _)| q).collect::<Vec<_>>());
                let q = match (
                    opt::<Vec<f64>>(args, "point")?,
                    opt::<usize>(args, "point_index")?,
                ) {
                    (Some(v), _) if v.len() == 3 => [v[0], v[1], v[2]],
                    (Some(_), _) => return Err("`point` must be [x, y, z]".into()),
                    (None, Some(i)) => *corners()?
                        .get(i)
                        .ok_or_else(|| format!("point_index {i} out of range"))?,
                    (None, None) => {
                        // With the kind of line each lies on, as the dialog
                        // lists them (ridge, hip, valley, …).
                        let k = kinded()?;
                        return Ok(json!({
                            "roof_points": k.iter().map(|(q, _)| q).collect::<Vec<_>>(),
                            "roof_point_kinds": k.iter().map(|(_, kind)| kind).collect::<Vec<_>>(),
                        }));
                    }
                };
                HelperRequest::Point { target, point: q }
            }
            "merge" => HelperRequest::Merge {
                target: need_target()?,
                walls: opt(args, "walls")?,
            },
            "hip" => HelperRequest::Hip {
                // Refused unless one of the schema's values (ERR-005): a
                // misspelt neighbour gave the other wall's pitch.
                neighbour: opt::<Neighbour>(args, "neighbour")?.unwrap_or_default(),
                by: opt::<HipBy>(args, "by")?.unwrap_or_default(),
                hip: arg_f64(args, "hip")?.ok_or("missing `hip`")?,
                first: arg_f64(args, "first")?.ok_or("missing `first`")?,
                second: arg_f64(args, "second")?.ok_or("missing `second`")?,
            },
            "build_up" => HelperRequest::BuildUp {
                thickness: arg_f64(args, "thickness")?.ok_or("missing `thickness`")?,
                eave: opt::<BuildUpEave>(args, "eave")?.unwrap_or_default(),
            },
            "context" => {
                // What the calculation dialog knows about the wall before
                // anything is typed: the facing wall, the span, the
                // current meeting of the two roofs, whether it has pitch
                // breaks, the walls parallel to it (the merge tool's
                // list) and the roof's corner points with their kinds.
                let p = before.clone();
                let c = self
                    .bounded(&before, move || helper::context(&p, pi, edge, true))
                    .ok_or(crate::server::ROOF_TOO_LONG)??;
                let mut v = json!(c);
                v["id"] = json!(id);
                v["part"] = json!(pi);
                v["edge"] = json!(edge);
                return Ok(v);
            }
            "round_roof" => HelperRequest::RoundRoof {
                // The dialog's eave height and overhang of the arc; left
                // out, the walls' own.
                eave_height: arg_f64(args, "eave_height")?,
                overhang: arg_f64(args, "overhang")?,
                segments: opt(args, "segments")?.unwrap_or(0),
                mode: opt::<ArcMode>(args, "mode")?.unwrap_or_default(),
                value: arg_f64(args, "value")?.unwrap_or(0.0),
            },
            other => return Err(format!("unknown tool `{other}`")),
        };
        let helped = helper::run(&before, pi, edge, &req)?;
        let mut p = before.clone();
        // A helper that sets eave heights keeps the building's height, as
        // update_edges does (review ARCH-001).
        let applied = helper::apply_to_part(&mut p, pi, &helped.patches);
        // The wall bar's ranges, as the dialog's OK (ARCH-003).
        let refused = helper::check_applied(&before.parts[pi].edges, &p, pi, &applied).err();
        let apply = args.get("apply").and_then(Value::as_bool) == Some(true);
        if apply && let Some(why) = refused.clone() {
            return Err(format!("{why}; nothing was saved"));
        }
        let mut out = if apply && !applied.is_empty() {
            self.commit(Some(&id), Some(&before), &p, arg_str(args, "summary")?)?
        } else {
            json!({ "id": id, "saved": false, "note": "Not saved; call again with apply: true to save." })
        };
        if let Some(why) = refused {
            out["note"] = json!(format!("Not saved: apply would be refused, {why}."));
        }
        out["patches"] = patches_json(&applied);
        if let Some(t) = helped.triangle {
            out["triangle"] = json!(t);
        }
        if let Some(o) = helped.opposite_edge {
            out["opposite_edge"] = json!(o);
        }
        if let Some(st) = &helped.state {
            out["state"] = json!(st);
        }
        if let Some(arc) = &helped.arc {
            out["arc"] = json!(arc);
        }
        if let Some(r) = &helped.rafters {
            // The parallel tool's rafter lengths A and B, as the dialog
            // shows them live.
            out["rafters"] = json!(r);
        }
        // Every value the helper gives is the wall's already.
        let raw_any = !helped.patches.is_empty();
        out["unchanged"] = json!(raw_any && applied.is_empty());
        if matches!(req, HelperRequest::RoundRoof { .. }) {
            // The dialog's suggested arc and its smallest radius.
            let es = &before.parts[pi].edges;
            let span = tectora_core::edit::round::opposite_wall(es, edge)
                .map(|o| tectora_core::edit::round::span_between(es, edge, o));
            if let Some(span) = span {
                let e = &before.parts[pi].edges[edge];
                let input = tectora_core::edit::round::ArcInput {
                    span,
                    overhang: arg_f64(args, "overhang")?.unwrap_or(e.overhang),
                    eave_height: arg_f64(args, "eave_height")?.unwrap_or(e.eave_height),
                    segments: 0,
                    mode: tectora_core::edit::round::ArcMode::Default,
                    value: 0.0,
                };
                if let Ok(r) = tectora_core::commands::round_arc(&input) {
                    out["default_arc"] = r["default_arc"].clone();
                    out["min_radius"] = r["min_radius"].clone();
                    out["span"] = json!(span);
                }
            }
        }
        Ok(out)
    }
}
