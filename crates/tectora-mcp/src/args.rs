//! Reading a tool's arguments: the `arg` helpers, the wall and part
//! fields, and the check of the arguments against the tool's input schema.

use serde_json::{Value, json};
use tectora_core::geom::Point2;
use tectora_core::model::MIN_PITCH_DEG;
use tectora_core::settings::Settings;
use tectora_core::{EdgeDef, HalfHip, JobStatus, PitchBreak, Project, RoofPart};

pub(crate) fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a Value, String> {
    args.get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| format!("missing argument `{key}`"))
}

pub(crate) fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    arg(args, key)?
        .as_str()
        .ok_or_else(|| format!("`{key}` must be a string"))
}

/// An optional text argument: a string, or left out / null. Any other
/// value is refused, never dropped (HUNTIO-012, ERR-002).
pub(crate) fn text_arg(args: &Value, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(v) => Err(format!("`{key}` must be a string, not {v}")),
    }
}

pub(crate) fn arg_f64(args: &Value, key: &str) -> Result<Option<f64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|f| f.is_finite())
            .map(Some)
            .ok_or_else(|| format!("`{key}` must be a number")),
    }
}

/// A roof material number as walls and tower tiers take it: an integer
/// from 1 (DACAD numbering), at most 255; 0, which the calculation would
/// count as tiles, is refused.
pub(crate) fn material_arg(m: &Value) -> Result<u8, String> {
    match m.as_u64() {
        Some(m @ 1..=255) => Ok(m as u8),
        _ => Err("material must be a material number from 1 (1 tiles, 2 sheet metal, 3 stone, 4 slate, 5 solar panels)".into()),
    }
}

pub(crate) fn parse_status(s: &str) -> Result<JobStatus, String> {
    serde_json::from_value(json!(s)).map_err(|_| format!("unknown status `{s}`"))
}

/// Applies the optional per-edge fields of `v` to `edge`.
pub(crate) fn apply_edge_fields(edge: &mut EdgeDef, v: &Value) -> Result<(), String> {
    apply_edge_fields_with(edge, v, None)
}

/// [`apply_edge_fields`]; `eave_fallback` is the pitch a gable turned into
/// an eave without a `pitch_deg` gets (`edit::eave_pitch`: the nearest eave
/// wall's, as in the editor), else the user's default pitch (ARCH-005).
pub(crate) fn apply_edge_fields_with(
    edge: &mut EdgeDef,
    v: &Value,
    eave_fallback: Option<f64>,
) -> Result<(), String> {
    let was_gable = edge.is_gable();
    // The levels the wall had before this write (HUNT-105, plan D7).
    let stored = tectora_core::edit::wallrules::stored_levels(edge);
    if let Some(p) = arg_f64(v, "pitch_deg")? {
        // The editor's wall bar refuses the same values (UX-010).
        tectora_core::edit::check_eave_pitch(p, MIN_PITCH_DEG)?;
        edge.pitch_deg = p;
    }
    let gable = match v.get("gable") {
        None | Some(Value::Null) => None,
        Some(g) => Some(g.as_bool().ok_or("gable must be true or false")?),
    };
    // Owner decision 1 of audit r24 (UX-2301): a gable without a half-hip
    // has no pitch breaks; `gable: true` drops them unless the same call
    // gives it a half-hip, also on a wall that is a gable already (one
    // rule with the wall bar, `edit::wallrules::to_gable`, audit r25
    // ARCH-2403).
    let sets_half_hip = v.get("half_hip").is_some_and(|h| !h.is_null());
    match gable {
        Some(true) => tectora_core::edit::wallrules::to_gable(edge, sets_half_hip),
        Some(false) if edge.is_gable() => {
            edge.pitch_deg = match arg_f64(v, "pitch_deg")? {
                Some(p) => p,
                None => eave_fallback.unwrap_or_else(|| Settings::load().roof_defaults.pitch_deg),
            };
            edge.half_hip = None;
        }
        _ => {}
    }
    // A `pitch_deg` alone that turns a gable into an eave drops its
    // half-hip, as `gable: false` and the app's Eave button do; breaks
    // stay, an eave may have them (audit r26 MATH-2502).
    if was_gable && !edge.is_gable() && gable != Some(true) {
        edge.half_hip = None;
    }
    if let Some(h) = arg_f64(v, "eave_height")? {
        if h < 0.0 {
            return Err(format!("eave_height {h} must be zero or positive"));
        }
        edge.eave_height = h;
    }
    if let Some(o) = arg_f64(v, "overhang")? {
        if o < 0.0 {
            return Err("overhang must not be negative".into());
        }
        edge.overhang = o;
    }
    match v.get("half_hip") {
        // Half-hip off on a gable: its breaks go with it (owner decision 1
        // of audit r24, `edit::wallrules::half_hip_off`); an eave keeps
        // them.
        Some(Value::Null) => tectora_core::edit::wallrules::half_hip_off(edge),
        Some(h) => {
            let hh: HalfHip =
                serde_json::from_value(h.clone()).map_err(|e| format!("half_hip: {e}"))?;
            // Checked like `breaks` (HUNTIO-012): a half-hip is a roof plane.
            if !edge.is_gable() {
                return Err("half_hip applies only to a gable wall; set `gable` first".into());
            }
            let (hh_height, hh_pitch) = (hh.height, hh.pitch_deg);
            edge.half_hip = Some(hh);
            // The core's own limits (pitch 2..90, not below the eave).
            if let Some((code, why)) = edge
                .problems()
                .find(|(c, _)| ["pitch_range", "stacked_nan", "half_hip_below_eave"].contains(c))
            {
                return Err(format!("half_hip: {code}: {why}"));
            }
            // Nor at the eave (owner decision 2026-12-01, audit
            // 2026-12-13 HUNT-001), unless it is the stored one (round 2
            // HUNT-105: one rule with the breaks).
            if tectora_core::edit::wallrules::written_level_refused(
                edge, &stored, hh_height, hh_pitch,
            ) {
                let code = "half_hip_below_eave";
                let why = tectora_core::edit::wallrules::wall_rule_text(code);
                return Err(format!("half_hip: {code}: {why}"));
            }
        }
        None => {}
    }
    if let Some(m) = v.get("material") {
        edge.material = material_arg(m)?;
    }
    if let Some(p) = v.get("priority") {
        edge.priority = match p.as_u64().or_else(|| p.as_bool().map(u64::from)) {
            Some(0) => 0,
            Some(1) => 1,
            _ => return Err("priority must be 0 or 1".into()),
        };
    }
    if let Some(c) = v.get("clad") {
        edge.clad = c.as_bool().ok_or("clad must be true or false")?;
    }
    if let Some(d) = arg_f64(v, "direction_deg")? {
        if edge.direction_rad.is_none() {
            return Err("direction_deg applies only to a direction change (a zero-length marker wall from edit_walls insert_direction_change)".into());
        }
        edge.direction_rad = Some(d.rem_euclid(360.0).to_radians());
    }
    match v.get("breaks") {
        Some(Value::Null) => edge.breaks.clear(),
        Some(b) => {
            let breaks: Vec<PitchBreak> =
                serde_json::from_value(b.clone()).map_err(|e| format!("breaks: {e}"))?;
            if let Some(bad) = breaks
                .iter()
                .find(|b| !(MIN_PITCH_DEG..=90.0).contains(&b.pitch_deg))
            {
                return Err(format!(
                    "breaks: pitch_deg {} must be between {MIN_PITCH_DEG} and 90",
                    bad.pitch_deg
                ));
            }
            // A break on a gable is calculated as a half-hip; given here
            // it is refused (owner decision 1 of audit r24, UX-2301). One a
            // stored job already has stays, with a `break_on_gable` warning.
            edge.breaks = breaks;
            // None at the eave, unless it is a stored one (audit
            // 2026-12-13 round 2 HUNT-105, plan D7; owner decision
            // 2026-12-01).
            if edge.breaks.iter().any(|b| {
                tectora_core::edit::wallrules::written_level_refused(
                    edge,
                    &stored,
                    b.height,
                    b.pitch_deg,
                )
            }) {
                let code = "break_below_eave";
                let why = tectora_core::edit::wallrules::wall_rule_text(code);
                return Err(format!("breaks: {code}: {why}"));
            }
            if !edge.breaks.is_empty()
                && tectora_core::edit::wallrules::plain_gable_with_breaks(edge)
            {
                return Err(
                    "breaks apply to an eave wall or a gable with half_hip; set `gable: false` or a `half_hip` first (break_on_gable)"
                        .into(),
                );
            }
        }
        None => {}
    }
    // The same input limits the editor and the engine use (DACAD's).
    if let Some((code, msg)) = edge.problems().next() {
        return Err(format!("{code}: {msg}"));
    }
    Ok(())
}

pub(crate) fn parse_points(v: &Value) -> Result<Vec<Point2>, String> {
    let pts: Vec<[f64; 2]> = serde_json::from_value(v.clone())
        .map_err(|_| "`points` must be [[x, y], …]".to_string())?;
    if pts.len() < 3 {
        return Err("a footprint needs at least 3 points".into());
    }
    let mut pts: Vec<Point2> = pts.into_iter().map(|[x, y]| Point2::new(x, y)).collect();
    // A closed polygon as most tools write it, the first corner repeated
    // at the end: that corner is dropped, not made a wall of no length
    // that leaves the building out (HUNT-108).
    if pts.len() > 3 && pts[0].distance(pts[pts.len() - 1]) < tectora_core::model::MIN_WALL_LENGTH {
        pts.pop();
    }
    Ok(pts)
}

/// A new wall: every edge field given in `defaults`; pitch, eave height and
/// overhang otherwise from the user's settings (Settings › New roofs).
pub(crate) fn default_edge(defaults: &Value) -> Result<EdgeDef, String> {
    let preset = Settings::load().roof_defaults;
    let edge = EdgeDef {
        start: Point2::new(0.0, 0.0),
        pitch_deg: arg_f64(defaults, "pitch_deg")?.unwrap_or(preset.pitch_deg),
        eave_height: arg_f64(defaults, "eave_height")?.unwrap_or(preset.eave_height),
        overhang: arg_f64(defaults, "overhang")?.unwrap_or(preset.overhang),
        half_hip: None,
        direction_rad: None,
        breaks: Vec::new(),
        priority: 0,
        clad: false,
        material: tectora_core::model::DEFAULT_MATERIAL,
        source: None,
    };
    if let Some((code, msg)) = edge.problems().next() {
        return Err(format!("defaults: {code}: {msg}"));
    }
    // Every other field of an edge (gable, breaks, half_hip, material,
    // priority, clad) applies to every edge too, as the schema says.
    let mut edge = edge;
    let basic = ["pitch_deg", "eave_height", "overhang"];
    let more = defaults
        .as_object()
        .is_some_and(|o| o.keys().any(|k| !basic.contains(&k.as_str())));
    if more {
        apply_edge_fields(&mut edge, defaults).map_err(|m| format!("defaults: {m}"))?;
    }
    Ok(edge)
}

/// Builds a part from `{name?, points, defaults?, edges?}`.
pub(crate) fn parse_part(v: &Value, index: usize) -> Result<RoofPart, String> {
    let raw = arg(v, "points")?;
    let points = parse_points(raw)?;
    let defaults = v.get("defaults").cloned().unwrap_or(json!({}));
    let base = default_edge(&defaults)?;
    let mut specs = v
        .get("edges")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // The entry of a dropped closing corner went with it.
    if raw.as_array().is_some_and(|a| a.len() == points.len() + 1)
        && specs.len() == points.len() + 1
    {
        specs.pop();
    }
    if !specs.is_empty() && specs.len() != points.len() {
        return Err(format!(
            "`edges` has {} entries but there are {} points (one edge per point)",
            specs.len(),
            points.len()
        ));
    }
    let mut edges = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        let mut e = base.clone();
        e.start = *p;
        if let Some(spec) = specs.get(i) {
            apply_edge_fields(&mut e, spec).map_err(|m| format!("edge {i}: {m}"))?;
        }
        edges.push(e);
    }
    let mut part = RoofPart {
        height: None,
        name: v
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if index == 0 {
                    "Main".into()
                } else {
                    format!("Part {}", index + 1)
                }
            }),
        edges,
    };
    part.normalize_ccw();
    Ok(part)
}

/// Selected edge indices: `indices: [..]`, `all: true`, or `index`.
pub(crate) fn edge_indices(v: &Value, n: usize) -> Result<Vec<usize>, String> {
    // `n - 1` of an empty part read "0..18446744073709551615" (ERR-007).
    if n == 0 {
        return Err("the part has no walls; give it an outline with set_outline first".to_string());
    }
    // One change names its walls one way only: a second selector beside
    // the first was dropped without a word (HUNT-004, 2026-12-13 r1).
    let all = v.get("all").and_then(Value::as_bool) == Some(true);
    let given = usize::from(all)
        + usize::from(v.get("index").is_some())
        + usize::from(v.get("indices").is_some());
    if given > 1 {
        return Err(
            "give one of `all: true`, `index` or `indices` per change, not several".to_string(),
        );
    }
    if all {
        return Ok((0..n).collect());
    }
    let list: Vec<usize> = if let Some(i) = v.get("index") {
        let i = i
            .as_u64()
            .ok_or_else(|| format!("`index` must be an edge number from 0, not {i}"))?;
        vec![i as usize]
    } else {
        serde_json::from_value(arg(v, "indices")?.clone())
            .map_err(|_| "`indices` must be a list of edge numbers".to_string())?
    };
    if let Some(bad) = list.iter().find(|&&i| i >= n) {
        return Err(format!(
            "edge {bad} does not exist (the part has {n} edges, 0..{})",
            n - 1
        ));
    }
    Ok(list)
}

/// The `part` argument: a part index from 0, 0 when left out. A string,
/// a fraction or a negative number is refused instead of editing part 0
/// (ERR-007).
pub(crate) fn part_arg(args: &Value) -> Result<usize, String> {
    match args.get("part") {
        None | Some(Value::Null) => Ok(0),
        Some(v) => v
            .as_u64()
            .map(|i| i as usize)
            .ok_or_else(|| format!("`part` must be a part index from 0, not {v}")),
    }
}

/// Collects the keys of `value` that `schema` does not name, as paths
/// (`changes[0].pitch`). Objects without `properties`, or that allow
/// additional ones, take any key.
pub(crate) fn unknown_keys(schema: &Value, value: &Value, path: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            let Some(props) = schema.get("properties").and_then(Value::as_object) else {
                return;
            };
            if schema
                .get("additionalProperties")
                .is_some_and(|a| a != false)
            {
                return;
            }
            for (k, v) in map {
                let here = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                match props.get(k) {
                    Some(sub) => unknown_keys(sub, v, &here, out),
                    None => out.push(format!("`{here}`")),
                }
            }
        }
        Value::Array(items) => {
            if let Some(sub) = schema.get("items") {
                for (i, v) in items.iter().enumerate() {
                    unknown_keys(sub, v, &format!("{path}[{i}]"), out);
                }
            }
        }
        _ => {}
    }
}

/// Argument paths whose enum the tool checks with its own explanation
/// (`export_plan` says why `png` is not available over MCP).
pub(crate) const ENUMS_EXPLAINED_BY_TOOL: &[&str] = &["format"];

/// Checks `value` against the types, enums and item counts of `schema`
/// (the tool's published `inputSchema`): a value of the wrong type or
/// outside an enum used to be dropped or replaced by a default, and the
/// tool still answered "Saved" (ERR-002, ERR-005). `null` counts as left
/// out, as every tool reads it. Number ranges stay with each tool, which
/// says why a value is out of range. Returns the first mismatch, with its
/// path.
pub(crate) fn schema_mismatch(schema: &Value, value: &Value, path: &str) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // Enums a tool answers itself with a better reason.
    if ENUMS_EXPLAINED_BY_TOOL.contains(&path) && value.is_string() {
        return None;
    }
    // The value as the client sent it, cut so an answer never echoes a
    // whole document.
    let shown: String = {
        let t = value.to_string();
        if t.chars().count() > 60 {
            format!("{}…", t.chars().take(60).collect::<String>())
        } else {
            t
        }
    };
    let at = if path.is_empty() {
        "the arguments".to_string()
    } else {
        format!("`{path}`")
    };
    let is = |t: &str| match t {
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "number" => value.is_number(),
        "integer" => {
            value.is_i64()
                || value.is_u64()
                || value
                    .as_f64()
                    .is_some_and(|f| f.is_finite() && f.fract() == 0.0)
        }
        "null" => value.is_null(),
        _ => true,
    };
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !types.is_empty() && !types.iter().any(|t| is(t)) {
        let want: Vec<&str> = types.iter().copied().filter(|t| *t != "null").collect();
        return Some(format!("{at} must be {}, not {shown}", want.join(" or ")));
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        let list: Vec<String> = options
            .iter()
            .filter(|o| !o.is_null())
            .map(|o| o.as_str().map_or_else(|| o.to_string(), str::to_string))
            .collect();
        return Some(format!(
            "{at} must be one of {}, not {shown}",
            list.join(", ")
        ));
    }
    match value {
        Value::Object(map) => {
            let props = schema.get("properties").and_then(Value::as_object);
            let extra = schema.get("additionalProperties").filter(|a| a.is_object());
            for (k, v) in map {
                let here = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                if let Some(sub) = props.and_then(|p| p.get(k)).or(extra)
                    && let Some(m) = schema_mismatch(sub, v, &here)
                {
                    return Some(m);
                }
            }
            None
        }
        Value::Array(items) => {
            let n = items.len() as u64;
            if let Some(min) = schema.get("minItems").and_then(Value::as_u64)
                && n < min
            {
                return Some(format!("{at} must have at least {min} entries, not {n}"));
            }
            if let Some(max) = schema.get("maxItems").and_then(Value::as_u64)
                && n > max
            {
                return Some(format!("{at} must have at most {max} entries, not {n}"));
            }
            let sub = schema.get("items")?;
            items
                .iter()
                .enumerate()
                .find_map(|(i, v)| schema_mismatch(sub, v, &format!("{path}[{i}]")))
        }
        _ => None,
    }
}

pub(crate) fn opt<T: serde::de::DeserializeOwned>(
    args: &Value,
    key: &str,
) -> Result<Option<T>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| format!("`{key}`: {e}")),
    }
}

pub(crate) fn req<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    opt(args, key)?.ok_or_else(|| format!("missing argument `{key}`"))
}

/// An optional point `[x, y]`: exactly two finite numbers, never a missing
/// coordinate taken as 0 (audit r25 ERR-2401: `centre: [6]` turned the
/// building about (6, 0)).
pub(crate) fn point(args: &Value, key: &str) -> Result<Option<Point2>, String> {
    match opt::<Vec<f64>>(args, key)?.as_deref() {
        None => Ok(None),
        Some(&[x, y]) if x.is_finite() && y.is_finite() => Ok(Some(Point2::new(x, y))),
        Some(_) => Err(format!("`{key}` must be [x, y]: two numbers")),
    }
}

pub(crate) fn part_index(args: &Value, p: &Project) -> Result<usize, String> {
    let pi = crate::args::part_arg(args)?;
    if pi >= p.parts.len() {
        return Err(format!(
            "part {pi} does not exist (the design has {} parts)",
            p.parts.len()
        ));
    }
    Ok(pi)
}

/// `segments` of an arc operation: absent for DACAD's steps.
pub(crate) fn arc_segments(op: &Value) -> Result<Option<usize>, String> {
    match op.get("segments") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(|n| Some(n as usize))
            .ok_or_else(|| "`segments` must be a whole number".into()),
    }
}

pub(crate) fn edge_index(args: &Value, key: &str, n: usize) -> Result<usize, String> {
    let v = match args.get(key) {
        None | Some(Value::Null) => return Err(format!("missing argument `{key}`")),
        Some(v) => v,
    };
    // A negative or broken number is no missing argument (audit r22
    // HUNT-2105): say what is wrong with the one sent.
    let i = v
        .as_u64()
        .or_else(|| {
            v.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0 && *f < 1e15)
                .map(|f| f as u64)
        })
        .ok_or_else(|| format!("`{key}` must be a wall index from 0, not {v}"))?
        as usize;
    if i >= n {
        return Err(format!(
            "edge {i} does not exist (the part has {n} edges, 0..{})",
            n - 1
        ));
    }
    Ok(i)
}
