//! The result tools: the calculation, its breakdown, the roof at a point,
//! the line details and the export list and plan.

use serde_json::{Value, json};
use tectora_core::bundle;

use crate::args::{arg_str, opt};
use crate::present::{LINE_CODES, object_counts, quantities_of, round};
use crate::server::{ROOF_TOO_LONG, ToolResult};
use crate::tools::{id_prop, schema, summary_prop};
use crate::{Server, warning};

/// `line_names` of `export_plan`: code → name, at most 64 codes of up to 8
/// characters and names of up to 60 characters.
pub(crate) fn line_names_arg(
    args: &Value,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let names: std::collections::BTreeMap<String, String> =
        opt(args, "line_names")?.unwrap_or_default();
    if names.len() > 64
        || names
            .iter()
            .any(|(k, v)| k.chars().count() > 8 || v.chars().count() > 60)
    {
        return Err(
            "`line_names`: at most 64 codes of up to 8 characters, names up to 60 characters"
                .into(),
        );
    }
    // One line of plain text each, as every label (HUNT-303).
    for (k, v) in &names {
        tectora_core::edit::check_label("`line_names`", k)?;
        tectora_core::edit::check_label("`line_names`", v)?;
    }
    Ok(names)
}

/// `stamp` of `export_list` and `export_plan`: one line of plain text of
/// at most 40 characters (a control character made the SVG sheet invalid
/// XML, HUNT-303); default now (UTC).
pub(crate) fn stamp_arg(args: &Value) -> Result<String, String> {
    match args.get("stamp").and_then(Value::as_str) {
        Some(s) if s.chars().count() > 40 => {
            Err("`stamp` is too long (at most 40 characters)".into())
        }
        Some(s) => {
            tectora_core::edit::check_label("`stamp`", s)?;
            Ok(s.to_string())
        }
        None => Ok(tectora_core::export::utc_stamp(
            tectora_core::store::now_ms(),
        )),
    }
}

pub(crate) fn calc_tool() -> Value {
    json!({
        "name": "calc",
        "description": "Compute the roof: area, ridge height and line lengths by line code (T eave, F ridge, G hip, K valley, OL/OR/OS verge left/right/oblique, P shed top edge, c pitch break), per part and in total (`line_groups_m`: the O and W rows, each the sum of its codes as listed); a part's line lengths are net of deductions like the totals. Each part may carry `warnings` (`kind`, `value`, `message`, and `edges`, `dormer`, `item`, `face`, `other_face`, `towers` or `code` where they apply): `outside_outline`, `overlapping_faces`, `area_mismatch` (the roof looks geometrically wrong), `merged_walls` (two walls in line calculated as one, so one wall's pitch is not used), `merged_materials` (two walls in line of different materials joined into one plane that could not be split per wall, e.g. cut by another building: the area per material is off; normally such a plane is split square to the wall at the corner and each strip has its wall's material), `covered` (no roof of its own: another part covers it; move or delete one), `cut_exceeds_face` (a face lost more than it has, e.g. a window larger than its face), `dormer_off_roof` (a dormer on no roof face, left out of the result), `dormer_not_calculated` (a dormer that stops the roof calculation on its own, e.g. reaching over a valley; the roof is calculated without it), `window_off_roof`, `chimney_off_roof`, `opening_off_roof` (that object, `item` index, on no roof face, left out), `chimney_too_small`, `opening_too_small` (that object, `item` index, narrower than 1 mm: its corners run together, it cuts nothing and is left out; enter its real size or delete it), `doubled_line` (joined roofs: a line lies on another one, `value` m counted twice), `no_roof_area` (roofed walls, 0 m² of roof: a chimney or opening took all of it, or eaves at 100 m), `objects_overlap` (`value` pairs of windows, chimneys, openings, dormers or tower shafts on top of each other, also a dormer whose roof runs into a tower's shaft, each still deducted), `dormer_above_roof` (a dormer `value` m above the roof it sits on: area and lines too large), `manual_face_crosses` (the hand-drawn face `face` index has an outline that crosses itself, corners out of order, so its area counts the difference of its two lobes; redraw it with the corners in order), `manual_faces_overlap` (hand-drawn faces `face` and `other_face` lie on each other over `value` m2 of plan, counted twice: ask whether one was drawn twice), `uncovered_plan` (joined buildings: `value` m2 of plan within this building's eave outline has no roof over it, the area is too small), `roof_open_top` (a building on its own: `value` m2 of its plan has no roof over it, the roof does not close at the top; usually a pitch break too steep, lower its pitch), `hidden_under_neighbour` (joined buildings: `value` m2 of this roof lies inside another building's walls under its roof, hidden yet counted; usually the overhang on a shared wall, which the user can set to 0), `inside_another` (a building wholly within another one's walls whose roof leaves the other roof's planes still adds area; keep a building that marks part of a face and give it the roof's pitch and eave height), `tower_base_below_roof` (the roof of the tower in `towers` starts `value` m below this building's roof around its shaft: part of it lies inside the roof yet is counted; raise its base_height), `tower_eave_below_roof` (the eave of the tower in `towers`, which its overhang carries down and out, lies `value` m below this building's roof around it: that part of it lies inside the roof yet is counted; reduce its overhang or raise its base_height), `line_length_negative` (the lines of `code` on this building come to `value` m net, below zero: a chimney, opening or tower shaft a few millimetres longer than the roof line its edge lies on takes off its whole edge; the figures are kept, tell the user to check that object's size), `not_calculated_by_core` (the standard calculation stops on this roof and Tectora's own engine calculated it, result self-checked: its figures may differ from the standard result, so check the roof), `retries_skipped` (beside an `error`: the job is too large for Tectora's tries without single dormers, so the error may not name the real cause; check that building's dormers), `break_on_gable` (gable walls `edges` with pitch breaks and no half-hip: the first break is calculated as a half-hip; remove the breaks or set the half-hip meant), `break_below_half_hip` (gable walls `edges` with a pitch break at or below their half-hip: the break is not used; move it above the half-hip or remove it), `stacked_at_eave` (walls `edges` with a pitch break or half-hip at the eave height: no eave line on them, the eave length is missing; raise it or remove it), `no_eave_wall` (beside an `error`: every wall is a gable without a half-hip, so no roof plane rises; make the walls the roof rises from eaves), `gable_in_line` (beside a `cut` or `open_faces` `error`, which then names the walls too: gable wall `edges`[0] lies in line with eave wall `edges`[1] (within about 0.6°), so the planes never meet at their corner; make both eaves or both gables, or move the corner to a clear angle), `manual_face_too_few_corners` (hand-drawn face `face` has `value` corners, fewer than three: no area, left out; set it again or remove it); and these notices, which say the roof is sound as calculated: `join_corrected` (joined buildings: where the join left a roof face open, Tectora measured `value` m2 of its area from the face's outline, `code` names the roof edges it added and `recoded` the codes of lines it counted under their right code, e.g. `F` for a ridge the join had booked as two shed tops; the figures given already hold the correction, nothing to change: pass it on), `far_from_origin` (the building and those joined with it span `value` m, 2.5 km or more, where the area is exact to about 1 % only; usually a typing error, check the wall lengths), `manual_face_over_roof` (the hand-drawn face `face` lies over `value` m2 of the calculated roof and adds its area: right for a roof drawn over the main roof), `plane_over_wall` (a wing's plane runs on over the house's eave: no ridge of its own), and two of a roof that is not the standard result because the standard calculation stops on it: `merged_planes` (two parallel planes within 10 cm calculated as one face) and `wing_joined` (a low wing calculated as a lean-to against the house); and `gables_lowered` (`edges` gable walls that stood above every eave of the building, calculated at its highest eave `value` m; no figure changes). Tell the user about every warning and notice. A part the calculation gave no roof for carries `error` (`kind`, `message`). `joined_with` lists the parts (`part` index, `name`) the calculation actually joined this part's roof with. A `warnings` list beside `parts` holds the warnings that belong to no building (a hand-drawn face whose outline crosses itself, or two lying on each other, in a job without a building). `input_notices` (also in get_project) lists what the wall bar marks and the results list: `unusual_overhang` (over 3 m), `unusual_height` (an eave height over 30 m), `unusual_length` (a wall over 200 m), `unusual_building_height` (over 30 m), `unusual_line_length` (the hand-drawn line `line`, index as get_project lists it, counts over 200 m: its typed `length`, else its drawn length), each usually a lost decimal comma, and `half_hip_above_ridge` / `break_above_ridge` (`edge`, `break`, `value` = the ridge height: it changes nothing; a new half-hip starts halfway between eave and ridge at 50°, a new break 1.5 m above the last one but below the ridge at the pitch below less 20°). `manual_faces` gives each hand-drawn face's area. `objects` counts the dormers, chimneys, windows and openings on and off the roof (`off_roof` indices; a dormer left out of the roof calculation, or a chimney or opening narrower than 1 mm, counts as off the roof). `non_convex_openings` lists chimneys and openings (`kind`, `index`) that are not convex, which the calculation cannot cut: make them convex.",
        "inputSchema": schema(json!({ "id": { "type": "string" } }), &["id"]),
    })
}

pub(crate) fn calc_breakdown_tool() -> Value {
    json!({
        "name": "calc_breakdown",
        "description": "How the roof's quantities were calculated, step by step, as the app's Calculation tab shows it: per part the walls entered (length, pitch, eave height, overhang, material), every roof face as plan_area / cos(pitch) = gross, minus windows/chimneys = area (`engine_gross` is set where the core's own area differs from that formula by over 1 dm²), clad gables and openings; area per material with the faces it sums; every line by code as sqrt(dx²+dy²+dz²), minus deductions = total. Use it to explain or check a result for the user. `part` (index from 0) limits the parts listed; totals stay for the whole roof.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "part": { "type": "integer", "minimum": 0, "description": "Only this part's walls, faces and lines." }
        }), &["id"]),
    })
}

pub(crate) fn roof_at_tool() -> Value {
    json!({
        "name": "roof_at",
        "description": "Heights of the calculated roof at plan points, as the editor uses them when it places an object or shows a chimney's height above the roof: per point `roof_height` (the highest roof face over it, dormers included), `host_height` and `pitch_deg` (the building's roof without dormer faces: what a chimney or dormer stands on), or null off the roof or inside a tower's shaft. Saves nothing.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "points": { "type": "array", "minItems": 1, "maxItems": 200, "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "description": "Plan points [x, y], m." }
        }), &["id", "points"]),
    })
}

pub(crate) fn line_details_tool() -> Value {
    json!({
        "name": "line_details",
        "description": "Details of every calculated roof line, as the editor shows them when the user points at or clicks a line in the plan or 3D: `kind` (eave, verge, ridge, hip, valley, pult, knick, gorge, abutment…), line `code`, end points `a`/`b` (x, y, z in m), true `length` and `plan_length`, the line's own `slope_deg`, the heights `z_low`/`z_high` of its ends above the ground, and the roof `faces` it bounds (`part`, `face`, `wall` index, `pitch_deg`, `material`). `part` (index from 0) limits the parts, `code` the line codes (e.g. \"F\" for ridges; \"O\" matches OL, OR and OS, \"W\" all abutments). `length` is the line as drawn; `counted_length` is what the results count (less the parts on or under chimneys, openings and dormers), and summed per code it gives `calc`'s line totals without hand-drawn lines. Each tower's roof lines follow the buildings' with `tower` and `tier` (index from 0) instead of `part` and `faces`, and `closed` for a ring around the tower (eave T, pitch break c, P; `a` = `b`, its first point) as against a hip G; giving `part` leaves them out. Buildings the calculation gave no roof are listed in `not_calculated` (`part`, `name`, `error`); when no line is left the call fails with that reason.",
        "inputSchema": schema(json!({
            "id": { "type": "string" },
            "part": { "type": "integer", "minimum": 0, "description": "Only this part's lines." },
            "code": { "type": "string", "description": format!("Only lines of this line code, one of {}; \"O\" also matches OL, OR and OS, \"W\" also WV, WH and WS.", LINE_CODES.join(", ")) }
        }), &["id"]),
    })
}

pub(crate) fn export_list_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "export_list",
        "description": "The roof as the text list TERRAN's Excel price sheet reads (the text the user copies with the copy button in the app's Export dialog): faces with pitch, area and rafter length, wall area and area by material, and line lengths by line type. Read-only. Give it to the user verbatim; do not translate or reformat it, the price sheet parses it. `summary` holds the same figures as data, as the Export dialog's tables show them (faces with pitch, area, deducted area and rafter length, windows, wall area, materials, lines).",
        "inputSchema": schema(json!({
            "id": id,
            "stamp": { "type": "string", "description": "Date in the header, e.g. \"08.11.2026 14:30\"; default: now (UTC)." },
        }), &["id"]),
    })
}

pub(crate) fn export_plan_tool() -> Value {
    let id = id_prop();
    json!({
        "name": "export_plan",
        "description": "Write the roof sheet (A4 landscape plan with line lengths, face areas, pitches and totals; the picture the user adds to the Excel price sheet) to the `exports` folder of the job library as PDF or SVG (a PNG can only be saved from the app's Export dialog; there is no PNG here). The file is named after the job (or `name`); an existing file is never replaced. Returns the path to give the user. The sheet shows the current calculation, not a stored offer result.",
        "inputSchema": schema(json!({
            "id": id,
            "format": { "type": "string", "enum": ["pdf", "svg"], "description": "Default: pdf." },
            "name": { "type": "string", "description": "File name without folder or extension, at most 100 bytes (about 50 to 100 characters with accents: č, ž, ü take two bytes); default: the job's id (cut at a `-` to 100 characters)." },
            "stamp": { "type": "string", "description": "Date on the sheet; default: now (UTC)." },
            "line_names": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Names of the line codes for the legend at the sheet's foot, in the user's language, e.g. {\"T\": \"Okapy\", \"WV\": \"Napojení čelní\"}; codes without a name are listed without one. Default: no legend." },
            "summary": summary_prop(),
        }), &["id", "summary"]),
    })
}

impl Server {
    pub(crate) fn calc(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        self.live(
            "calculating",
            Some(&p.name),
            format!("Calculating “{}”", p.name),
            Some(&id),
        );
        let geos = tectora_core::openings::generate_project(&p);
        let parts: Vec<Value> = p
            .parts
            .iter()
            .zip(&geos)
            .map(|(part, geo)| {
                // Net of the core's negative lines, as the totals.
                let q = tectora_core::quantities::part_quantities(geo);
                let mut v = json!({ "name": part.name, "quantities": q });
                if !geo.warnings.is_empty() {
                    v["warnings"] = geo.warnings.iter().map(warning).collect();
                }
                if let Some(e) = &geo.error {
                    v["error"] = crate::present::calc_error_in(e, Some(part), &geo.warnings);
                }
                if !geo.joined_with.is_empty() {
                    v["joined_with"] = geo
                        .joined_with
                        .iter()
                        .map(|&j| json!({ "part": j, "name": p.parts.get(j).map(|x| x.name.as_str()) }))
                        .collect();
                }
                v
            })
            .collect();
        let mut out = json!({
            "id": id,
            "total": quantities_of(&geos, &p),
            "parts": parts,
            "engine_version": tectora_core::snapshot::ENGINE_VERSION,
            "stored_result": tectora_core::snapshot::status_of(&geos, &p),
        });
        // Towers: each one's roof (already in the totals), walls,
        // tiers and shaft, without the rings the editor draws.
        if !p.towers.is_empty() {
            out["towers"] = p
                .towers
                .iter()
                .map(|t| {
                    let r = t.calculate();
                    let sh = tectora_core::tower::shaft(t, &p, &geos);
                    json!({
                        "label": t.label,
                        "roof_area_m2": r.as_ref().map(|r| round(r.roof_area(), 2)),
                        "wall_area_m2": r.as_ref().map(|r| round(r.wall_area(), 2)),
                        "top_height_m": r.as_ref().map(|r| round(r.top_height, 3)),
                        "tiers": r.as_ref().map(|r| r.tiers.iter().map(|k| {
                            let mut v = json!({
                                "kind": k.kind,
                                "pitch_deg": round(k.pitch_deg, 2),
                                "area_m2": round(k.area, 2),
                                "material": k.material,
                                "top_height_m": round(k.top_height, 3),
                            });
                            // A rectangle's other pair of sides
                            // (audit r2 MATH-006); `pitch_deg` is
                            // then that of the width's sides.
                            if let Some(d) = k.depth_sides {
                                v["depth_sides"] = json!({
                                    "pitch_deg": round(d.pitch_deg, 2),
                                    "area_m2": round(d.area, 2),
                                });
                            }
                            v
                        }).collect::<Vec<_>>()),
                        "flat_top_m2": r.as_ref().and_then(|r| r.cap.as_ref()).map(|c| round(c.area, 2)),
                        // In a building whose roof failed the
                        // shaft's walls have no figure (ERR-005).
                        "shaft": {
                            "wall_area_m2": (!sh.roof_failed).then(|| round(sh.wall_area, 2)),
                            "on_roof": sh.on_roof,
                            "roof_failed": sh.roof_failed,
                            "base_below_roof": sh.base_below_roof,
                        },
                    })
                })
                .collect();
        }
        // Input the calculation left out (a building with a wall
        // under 1 cm, …): its figures are missing from the totals.
        let problems = p.problems();
        if !problems.is_empty() {
            out["problems"] = serde_json::to_value(&problems).unwrap_or(Value::Null);
        }
        // Each hand-drawn face's area (in the totals already) and
        // the objects on and off the roof, as the Results panel
        // lists them.
        if !p.manual_faces.is_empty() {
            out["manual_faces"] = p
                .manual_faces
                .iter()
                .enumerate()
                .map(|(i, f)| json!({ "index": i, "label": f.label, "pitch_deg": f.pitch_deg, "area_m2": round(f.area(), 2) }))
                .collect();
        }
        out["objects"] = object_counts(&p, &geos);
        // Chimneys and openings the calculation cannot cut (not
        // convex), by index: the editor's banner names them.
        let bad: Vec<Value> = [("chimney", &p.chimneys), ("roof_opening", &p.roof_openings)]
            .into_iter()
            .flat_map(|(kind, list)| {
                list.iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        c.corners.len() >= 3 && !tectora_core::openings::dacad_convex(&c.corners)
                    })
                    .map(move |(i, _)| json!({ "kind": kind, "index": i }))
            })
            .collect();
        if !bad.is_empty() {
            out["non_convex_openings"] = Value::Array(bad);
        }
        // What the wall bar marks and the Results panel lists:
        // unusually large values (a lost decimal comma) and
        // half-hips / pitch breaks at or above the ridge.
        let notices = tectora_core::notices::input_notices(&p, &geos);
        if !notices.is_empty() {
            out["input_notices"] = json!(notices);
        }
        // Warnings that belong to no building (ERR-1901).
        let job = tectora_core::check::job_warnings(&p, &geos);
        if !job.is_empty() {
            out["warnings"] = job.iter().map(warning).collect();
        }
        // The one rule of the CLI, `calc` and the library card:
        // hand-drawn faces are a roof (audit 2026-11-21 ERR-202).
        let failed = tectora_core::quantities::parts_without_roof(&geos, &p);
        out["roof_state"] = json!(tectora_core::quantities::RoofCoverage::of(&p, failed));
        Ok(out)
    }

    pub(crate) fn calc_breakdown(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        let only = match args.get("part") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let i = v.as_u64().ok_or("`part` must be a part index from 0")? as usize;
                if i >= p.parts.len() {
                    return Err(format!(
                        "`part` {i} out of range: the design has {} parts",
                        p.parts.len()
                    ));
                }
                Some(i)
            }
        };
        self.live(
            "explaining",
            Some(&p.name),
            format!("Explaining the calculation of “{}”", p.name),
            Some(&id),
        );
        let b = tectora_core::breakdown::breakdown(&p);
        let mut v = serde_json::to_value(&b).map_err(|e| e.to_string())?;
        if let Some(i) = only {
            v["parts"] = json!([{ "index": i, "part": v["parts"][i].take() }]);
            for g in v["lines"].as_array_mut().into_iter().flatten() {
                if let Some(items) = g["items"].as_array_mut() {
                    items.retain(|l| l["part"].as_u64() == Some(i as u64));
                }
            }
        }
        v["id"] = json!(id);
        Ok(v)
    }

    pub(crate) fn roof_at(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        let pts: Vec<Vec<f64>> =
            serde_json::from_value(args.get("points").cloned().unwrap_or(Value::Null))
                .map_err(|_| "`points` must be a list of [x, y]".to_string())?;
        if pts.is_empty() || pts.len() > 200 {
            return Err("`points` must hold 1 to 200 points".into());
        }
        let mut plan = Vec::with_capacity(pts.len());
        for q in &pts {
            let [x, y] = q[..] else {
                return Err("each point must be [x, y]".into());
            };
            if !(x.is_finite() && y.is_finite())
                || x.abs() > tectora_core::model::MAX_COORD
                || y.abs() > tectora_core::model::MAX_COORD
            {
                return Err("a point is out of range".into());
            }
            plan.push(tectora_core::geom::Point2::new(x, y));
        }
        let geos = self.roof_of(&p).ok_or(ROOF_TOO_LONG)?;
        use tectora_core::edit::probe::{host_plane_at, roof_height_at};
        // Inside a tower's shaft there is no roof: the buildings'
        // faces under it do not count (MATH-003).
        let shafts = tectora_core::edit::probe::tower_shafts(&p);
        let at: Vec<Value> = plan
            .iter()
            .map(|&q| match roof_height_at(&geos, q) {
                Some(_) if tectora_core::edit::probe::tower_at(&shafts, q).is_some() => {
                    Value::Null
                }
                None => Value::Null,
                Some(z) => {
                    let host = host_plane_at(&geos, q);
                    json!({
                        "x": q.x, "y": q.y,
                        "roof_height": round(z, 3),
                        "host_height": host.map(|(h, _)| round(h, 3)),
                        "pitch_deg": host.map(|(_, g)| round(g[0].hypot(g[1]).atan().to_degrees(), 2)),
                    })
                }
            })
            .collect();
        Ok(json!({ "id": id, "points": at }))
    }

    pub(crate) fn line_details(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        let only = match args.get("part") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let i = v.as_u64().ok_or("`part` must be a part index from 0")? as usize;
                if i >= p.parts.len() {
                    return Err(format!(
                        "`part` {i} out of range: the design has {} parts",
                        p.parts.len()
                    ));
                }
                Some(i)
            }
        };
        let code = match args.get("code") {
            None | Some(Value::Null) => None,
            Some(_) => {
                let c = arg_str(args, "code")?;
                // Case does not matter ("t" is T); an unknown code is
                // refused rather than answered with no lines.
                let known = LINE_CODES
                    .iter()
                    .find(|k| k.eq_ignore_ascii_case(c))
                    .ok_or_else(|| {
                        format!(
                            "`code` {c:?} is no line code; use one of {}",
                            LINE_CODES.join(", ")
                        )
                    })?;
                Some(known.to_string())
            }
        };
        self.live(
            "calculating",
            Some(&p.name),
            format!("Reading the roof lines of “{}”", p.name),
            Some(&id),
        );
        let (geos, lines, tower_lines) = tectora_core::model::guarded(|| {
            let geos = tectora_core::openings::generate_project(&p);
            let lines = tectora_core::lineinfo::line_details_of(&p, &geos);
            (geos, lines, tectora_core::lineinfo::tower_line_details(&p))
        })?;
        // Buildings without a roof have no lines: say so instead of
        // an empty list that reads as "no such lines".
        let missing: Vec<Value> = geos
            .iter()
            .enumerate()
            .filter(|(i, _)| only.is_none_or(|k| k == *i))
            .filter_map(|(i, g)| {
                let input: Vec<String> = p
                    .problems()
                    .iter()
                    .filter(|q| {
                        q.item == tectora_core::model::ProblemItem::Part && q.index == i
                    })
                    .map(|q| p.describe(q))
                    .collect();
                let why = match &g.error {
                    Some(e) => crate::present::calc_error_in(e, p.parts.get(i), &g.warnings),
                    // Left out for its input, as `calc.problems` says.
                    None if !input.is_empty() => json!({
                        "kind": "input",
                        "message": format!("the building is left out because of its input: {}", input.join("; ")),
                    }),
                    None if g.faces.is_empty() => json!({
                        "message": "no roof faces: every wall is a gable, or the roof is covered by another building"
                    }),
                    None => return None,
                };
                Some(json!({
                    "part": i,
                    "name": p.parts.get(i).map(|x| x.name.clone()),
                    "error": why,
                }))
            })
            .collect();
        let keep = |c: &str| code.as_deref().is_none_or(|k| c.starts_with(k));
        let mut lines: Vec<Value> = lines
            .into_iter()
            .filter(|l| only.is_none_or(|i| l.part == i))
            .filter(|l| keep(l.code))
            .map(|l| serde_json::to_value(l).unwrap_or(Value::Null))
            .collect();
        // The towers' lines (audit MATH-013), with their tower and
        // tier and no part: a tower belongs to no building.
        if only.is_none() {
            lines.extend(
                tower_lines
                    .into_iter()
                    .filter(|l| keep(l.code))
                    .map(|l| serde_json::to_value(l).unwrap_or(Value::Null)),
            );
        }
        if lines.is_empty() && !missing.is_empty() {
            return Err(format!(
                "the roof is not calculated, so it has no lines: {}",
                missing
                    .iter()
                    .map(|m| format!(
                        "part {}: {}",
                        m["part"],
                        m["error"]["message"].as_str().unwrap_or("")
                    ))
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
        }
        let mut out = json!({ "id": id, "lines": lines });
        if !missing.is_empty() {
            out["not_calculated"] = Value::Array(missing);
        }
        Ok(out)
    }

    pub(crate) fn export_list(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        let stamp = stamp_arg(args)?;
        let title = if p.name.is_empty() {
            id.clone()
        } else {
            p.name.clone()
        };
        let opts = tectora_core::export::ListOptions::new(title, stamp);
        p.check_limits()?;
        crate::present::export_ready(&p)?;
        // The list alone: the sheet is not drawn (HUNTC-001).
        // With the tables the Export dialog shows beside it.
        let (list, summary) = tectora_core::export::checked_list_with_summary(&p, &opts)?;
        Ok(json!({ "id": id, "list": list, "summary": summary }))
    }

    pub(crate) fn export_plan(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        let summary = arg_str(args, "summary")?;
        p.check_limits()?;
        crate::present::export_ready(&p)?;
        if args.get("path").is_some() {
            return Err("`path` is not accepted: sheets are written to the library's exports folder; pass `name` for the file name".into());
        }
        let format = args.get("format").and_then(Value::as_str).unwrap_or("pdf");
        if format.eq_ignore_ascii_case("png") {
            // The app rasterises the sheet in its web view; the core has no
            // rasteriser (ARCH-009).
            return Err("`png` is not available over MCP: the app draws the PNG in its own window. Use `svg` (the same sheet, opens in any browser or image program) or `pdf`, or tell the user to press PNG in the app's Export dialog".into());
        }
        if format != "pdf" && format != "svg" {
            return Err(format!("`format` must be pdf or svg, not `{format}`"));
        }
        let stamp = stamp_arg(args)?;
        let name = match args.get("name").and_then(Value::as_str) {
            Some(n) => n.trim().trim_end_matches(&format!(".{format}")).to_string(),
            // The id, cut to the folder's 100 bytes (audit r24 HUNT-2307).
            None => bundle::default_export_name(&id),
        };
        // Checked before the sheet is drawn (a bad name, a linked folder).
        bundle::export_path_with(&self.store, &name, format).map_err(crate::present::coded_file)?;
        let line_names = line_names_arg(args)?;
        let bytes =
            tectora_core::export::checked_sheet_file_named(&p, &stamp, format, &line_names)?;
        // Never through a link at the name (ARCH-603).
        let path = bundle::write_export(&self.store, &name, format, &bytes)
            .map_err(crate::present::coded_file)?;
        self.live(
            "exported_sheet",
            Some(&path.display().to_string()),
            format!("Exported sheet to {}: {summary}", path.display()),
            Some(&id),
        );
        Ok(json!({ "id": id, "path": path.display().to_string() }))
    }
}
