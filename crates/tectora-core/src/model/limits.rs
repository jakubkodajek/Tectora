//! The limits a design must keep before it is calculated or saved: counts
//! and number ranges ([`Project::check_input`]).

use super::*;

impl Project {
    /// Rejects designs with a number no real roof has (see
    /// [`MAX_ABS_VALUE`]). Such values come from a typo or a broken file,
    /// and the geometry kernel can spend minutes on them or panic, so
    /// callers check before calculating or saving input from outside.
    pub fn check_limits(&self) -> Result<(), String> {
        self.check_input().map_err(|e| e.message)
    }

    /// [`Project::check_limits`] with a code for the app: `too_many` when
    /// the design has more parts, walls or objects than [`MAX_PARTS`] and
    /// the limits beside it allow, `out_of_range` for a number out of range.
    pub fn check_input(&self) -> Result<(), InputError> {
        self.check_counts().map_err(|message| InputError {
            code: "too_many",
            message,
        })?;
        self.check_values().map_err(|message| InputError {
            code: "out_of_range",
            message,
        })
    }

    /// The counts limits (ARCH-002): the core's time grows about with the
    /// square of the parts and walls, so a file with thousands of them
    /// would block the library, the editor or the MCP server for hours.
    fn check_counts(&self) -> Result<(), String> {
        let over = |what: &str, n: usize, max: usize| {
            (n > max).then(|| format!("too many {what}: {n} (at most {max})"))
        };
        let walls: usize = self.parts.iter().map(|p| p.edges.len()).sum();
        let dormer_walls: usize = self.dormers.iter().map(|d| d.edges.len()).sum();
        let all_edges = || {
            self.parts
                .iter()
                .flat_map(|p| &p.edges)
                .chain(self.dormers.iter().flat_map(|d| &d.edges))
        };
        let breaks: usize = all_edges().map(|e| e.breaks.len()).sum();
        let wall_breaks = all_edges().map(|e| e.breaks.len()).max().unwrap_or(0);
        let mut checks = vec![
            over("parts", self.parts.len(), MAX_PARTS),
            over("walls in all parts", walls, MAX_WALLS),
            over("walls of all dormers", dormer_walls, MAX_WALLS),
            over(
                "walls of one dormer",
                self.dormers
                    .iter()
                    .map(|d| d.edges.len())
                    .max()
                    .unwrap_or(0),
                MAX_PART_WALLS,
            ),
            over("pitch breaks of one wall", wall_breaks, MAX_WALL_BREAKS),
            over("pitch breaks in all walls", breaks, MAX_BREAKS),
            over("dormers", self.dormers.len(), MAX_OBJECTS),
            over("chimneys", self.chimneys.len(), MAX_OBJECTS),
            over("roof windows", self.windows.len(), MAX_OBJECTS),
            over("roof openings", self.roof_openings.len(), MAX_OBJECTS),
            // The towers' two limits end with their own codes, as a save's
            // check does (`edit::towers::check_tower_counts`): the app then
            // says "at most 50 towers", not that the roof failed (audit r3
            // ERR-003).
            over("towers", self.towers.len(), crate::tower::MAX_TOWERS)
                .map(|m| format!("{m} ({})", crate::edit::towers::TOWER_LIMIT)),
            over(
                "tiers of one tower",
                self.towers.iter().map(|t| t.tiers.len()).max().unwrap_or(0),
                crate::tower::MAX_TIERS,
            ),
            over(
                "tiers of all towers",
                self.towers.iter().map(|t| t.tiers.len()).sum(),
                crate::tower::MAX_TIERS_TOTAL,
            )
            .map(|m| format!("{m} ({})", crate::edit::towers::TOWER_TIERS_LIMIT)),
            over("hand-drawn lines", self.manual_lines.len(), MAX_OBJECTS),
            over("hand-drawn faces", self.manual_faces.len(), MAX_OBJECTS),
        ];
        for (i, part) in self.parts.iter().enumerate() {
            checks.push(over(
                // From 0, as every MCP tool and `calc.problems` (HUNTIO-007).
                &format!("walls in part index {i}"),
                part.edges.len(),
                MAX_PART_WALLS,
            ));
        }
        let corners = self
            .chimneys
            .iter()
            .chain(&self.roof_openings)
            .map(|c| c.corners.len())
            .chain(self.manual_faces.iter().map(|f| f.points.len()))
            .max()
            .unwrap_or(0);
        checks.push(over("corners of one object", corners, MAX_PART_WALLS));
        // The stored result comes with the file as well (ARCH-303).
        checks.push(
            self.result_snapshot
                .as_ref()
                .and_then(crate::snapshot::ResultSnapshot::problem),
        );
        // The evidence the builder recorded (roof check, format 5) is
        // metadata: over its counts it does not refuse the roof (lesson
        // 2026-12-05); the roof check reads none of it and says so, and
        // `set_evidence` replaces it ([`Evidence::count_problem`]).
        // Unknown top-level keys are kept, not used: bound what they cost.
        // Their depth first, and alone: a file reads up to 128 levels, but
        // the change log and the app's command arguments wrap the project
        // two and one levels deeper (audit 2026-11-23 ERR-1202, ARCH-1201),
        // and the byte count below recurses.
        self.check_extra_depth()?;
        let extra_bytes = self
            .extra
            .iter()
            .map(|(k, v)| k.len() + v.to_string().len())
            .sum::<usize>();
        checks.push((extra_bytes > MAX_EXTRA_BYTES).then(|| {
            format!(
                "too much data in unknown keys: {extra_bytes} bytes (at most {MAX_EXTRA_BYTES})"
            )
        }));
        match checks.into_iter().flatten().next() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Refuses unknown keys nested deeper than [`MAX_EXTRA_DEPTH`], with
    /// the reason. The store reads no such job (`StoreError::TooMany`):
    /// the app could not even send it back to the core.
    pub fn check_extra_depth(&self) -> Result<(), String> {
        let depth = self.extra_depth();
        if depth > MAX_EXTRA_DEPTH {
            return Err(format!(
                "unknown keys nested too deep: {depth} levels (at most {MAX_EXTRA_DEPTH})"
            ));
        }
        Ok(())
    }

    /// How deeply the unknown keys nest: arrays and objects inside each
    /// other, 0 when every value is a plain one. Without recursion.
    pub fn extra_depth(&self) -> usize {
        let mut deepest = 0;
        let mut stack: Vec<(&serde_json::Value, usize)> =
            self.extra.values().map(|v| (v, 1)).collect();
        while let Some((v, level)) = stack.pop() {
            match v {
                serde_json::Value::Array(a) => {
                    deepest = deepest.max(level);
                    stack.extend(a.iter().map(|v| (v, level + 1)));
                }
                serde_json::Value::Object(o) => {
                    deepest = deepest.max(level);
                    stack.extend(o.values().map(|v| (v, level + 1)));
                }
                _ => {}
            }
        }
        deepest
    }

    fn check_values(&self) -> Result<(), String> {
        let mut value = serde_json::to_value(self).map_err(|e| e.to_string())?;
        // The stored result is computed output with a timestamp, not input.
        // Unknown top-level keys are not input either: the core never
        // reads them, and a CRM's millisecond time in one blocked the job
        // (audit 2026-11-23 HUNT-901). `flatten` puts exactly these keys at
        // the top level; a known field never lands in `extra`. Their size
        // stays bounded ([`MAX_EXTRA_BYTES`]) and they stay finite (no
        // JSON value holds NaN). The app's save may round an integer above
        // 2^53 in such a key (JavaScript numbers), which is allowed.
        if let Some(obj) = value.as_object_mut() {
            obj.remove("result_snapshot");
            // Evidence is metadata, never roof input (lesson 2026-11-03):
            // a value out of range in it is flagged by the roof check
            // (`cannot_check` / `out_of_range`), it does not block the roof.
            obj.remove("evidence");
            for k in self.extra.keys() {
                obj.remove(k);
            }
        }
        if let Some((path, v)) = first_out_of_range(&value, &mut String::new()) {
            return Err(format!(
                "value {} at `{path}` is out of range (allowed ±{MAX_ABS_VALUE})",
                short_number(v)
            ));
        }
        // JSON has no infinity or NaN: such a number is written as null and
        // the file can no longer be read (MATH-001), so refuse it here.
        if let Some(why) = non_finite(self) {
            return Err(format!("a value is not a finite number ({why})"));
        }
        if let Some((i, h)) = self
            .parts
            .iter()
            .enumerate()
            .find_map(|(i, p)| p.height.filter(|h| *h < 0.0).map(|h| (i, h)))
        {
            return Err(format!(
                "value {h} at `parts[{i}].height` is out of range (a building height is 0 m or more)"
            ));
        }
        Ok(())
    }
}

/// Largest absolute number accepted anywhere in a design: 100 km in
/// metres, far above any building and far below where f64 geometry breaks.
pub const MAX_ABS_VALUE: f64 = 1.0e5;

/// Most bytes the unknown top-level keys of a file may hold together
/// ([`Project::extra`]).
pub const MAX_EXTRA_BYTES: usize = 64 * 1024;

/// Most levels the unknown top-level keys may nest ([`Project::extra`]):
/// far below the 128 levels `serde_json` reads, with room for the change
/// log's and the app's wrappers around the project.
pub const MAX_EXTRA_DEPTH: usize = 32;

/// Most parts (buildings, wings) a design may have. Generous: a large
/// TERRAN job has a few dozen; 200 still calculate in a few seconds.
pub const MAX_PARTS: usize = 200;
/// Most walls of one part (a round roof uses up to 30 per arc).
pub const MAX_PART_WALLS: usize = 500;
/// Most walls of all parts together.
pub const MAX_WALLS: usize = 2000;
/// Most dormers, chimneys, windows, openings, hand-drawn lines or faces,
/// each.
pub const MAX_OBJECTS: usize = 500;
/// Most pitch breaks on one wall. A mansard has one or two; a round
/// dormer stores up to `MAX_ROUND_SEGMENTS` (30) on its front wall.
pub const MAX_WALL_BREAKS: usize = 64;
/// Most pitch breaks of all walls together (ARCH-053: the core's time grows
/// faster than linearly with the breaks of a wall, 36 000 took 15 s).
pub const MAX_BREAKS: usize = 2000;

/// Why a design is refused before it is calculated (see
/// [`Project::check_input`]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct InputError {
    /// `too_many` or `out_of_range`.
    pub code: &'static str,
    /// English, for the CLI, the MCP server and the details view.
    pub message: String,
}

/// Whether the project reads back from its own JSON; `serde_json` writes an
/// infinite or NaN number as null, which no `f64` field accepts.
pub(super) fn non_finite(p: &Project) -> Option<String> {
    let v = serde_json::to_value(p).ok()?;
    serde_json::from_value::<Project>(v)
        .err()
        .map(|e| e.to_string())
}

pub(super) fn first_out_of_range(
    v: &serde_json::Value,
    path: &mut String,
) -> Option<(String, f64)> {
    use serde_json::Value;
    match v {
        Value::Number(n) => n
            .as_f64()
            .filter(|f| !f.is_finite() || f.abs() > MAX_ABS_VALUE)
            .map(|f| (path.clone(), f)),
        Value::Array(items) => items.iter().enumerate().find_map(|(i, item)| {
            let len = path.len();
            path.push_str(&format!("[{i}]"));
            let found = first_out_of_range(item, path);
            path.truncate(len);
            found
        }),
        Value::Object(map) => map.iter().find_map(|(key, item)| {
            let len = path.len();
            if !path.is_empty() {
                path.push('.');
            }
            path.push_str(key);
            let found = first_out_of_range(item, path);
            path.truncate(len);
            found
        }),
        _ => None,
    }
}

/// A number for a refusal text: as it is up to a million, in exponent form
/// above (`1e308`, not 309 digits before the path that says where it is;
/// audit r25 ERR-2404).
fn short_number(v: f64) -> String {
    if v.abs() > 1e6 {
        format!("{v:e}")
    } else {
        format!("{v}")
    }
}
