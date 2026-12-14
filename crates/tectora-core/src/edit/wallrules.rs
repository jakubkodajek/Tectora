//! The write rules of a wall's roof definition, one place for every write
//! path (audit r25 design a): the wall bar's save and "apply to all"
//! (`commands::check_write`, `commands::check_walls`), every MCP write
//! (`commit`) and the job an MCP write merged onto the app's save
//! (`save_onto_current` after `merge3`).
//!
//! Tectora's own rules, judged before a write; none changes what the
//! calculation gets for a stored job. A rule a wall already broke in the
//! job as it was stays (an old file opens, edits, moves and copies as
//! before, with its warning); only a rule the write newly breaks is
//! refused.
//!
//! - `break_on_gable`: a pitch break on a gable without a half-hip (owner
//!   decision 1 of audit r24, UX-2301: the calculation takes it as a
//!   half-hip the wall bar does not show).
//! - `break_below_eave`, `break_duplicate`, `half_hip_below_eave`: the
//!   core's input limits of [`EdgeDef::problems`]; `break_below_eave` and
//!   `half_hip_below_eave` also hold at the eave ([`AT_EAVE`], owner
//!   decision 2026-12-01, audit 2026-12-13 HUNT-001); a stored one is
//!   calculated as before.
//! - `break_below_half_hip`: a pitch break at or below the gable's
//!   half-hip (owner decision 2 of audit r25, M-HHB): what the standard
//!   calculation makes of it is unverified, so a new one is refused and a
//!   stored one gets the warning `break_below_half_hip`.

use crate::model::{EdgeDef, GABLE_PITCH_DEG, Project};

/// Heights closer than this count as the same height (as
/// `EdgeDef::problems`: half of DACAD's 1 cm input step).
const HEIGHT_EPS: f64 = 0.005;

/// The rule codes [`check_walls_write`] judges, with their English texts.
pub const WALL_RULES: [(&str, &str); 5] = [
    (
        "break_on_gable",
        "pitch breaks apply to an eave wall or a gable with a half-hip; make the wall an eave or give it a half-hip first",
    ),
    ("break_below_eave", "pitch break lies at or below the eave"),
    ("break_duplicate", "two pitch breaks at the same height"),
    ("half_hip_below_eave", "half-hip lies at or below the eave"),
    (
        "break_below_half_hip",
        "pitch break lies at or below the half-hip",
    ),
];

/// A gable without a half-hip that carries pitch breaks: the one
/// predicate of the `break_on_gable` rule and warning.
pub fn plain_gable_with_breaks(e: &EdgeDef) -> bool {
    e.is_gable() && e.half_hip.is_none() && !e.breaks.is_empty()
}

/// A gable with a half-hip and a pitch break at or below it (M-HHB).
pub fn break_below_half_hip(e: &EdgeDef) -> bool {
    e.is_gable()
        && e.half_hip
            .as_ref()
            .is_some_and(|h| e.breaks.iter().any(|b| b.height < h.height + HEIGHT_EPS))
}

/// How close above the eave a pitch break or half-hip still counts as "at
/// the eave", in height (audit 2026-12-13 HUNT-001, owner decision
/// 2026-12-01: none at or below the eave; plan addendum 2 A3). The
/// standard calculation turns the eave line into a break line up to 2 cm
/// above the eave at every pitch (`tests/input_checks.rs` bisects it:
/// 3.0100 m at 20°, 3.0168 at 40°, 3.0201 at 60° and 80°, a half-hip
/// between 3.01 and 3.02).
pub const AT_EAVE: f64 = 0.025;

/// Whether a level at height `h` on wall `e` lies at the eave: less than
/// [`AT_EAVE`] above it (not below: that is the `*_below_eave` problem of
/// [`EdgeDef::problems`]).
fn at_eave(e: &EdgeDef, h: f64) -> bool {
    let up = h - e.eave_height;
    // 1e-9: a height typed as eave + 2.5 cm is not at the eave.
    up.is_finite() && (-HEIGHT_EPS..AT_EAVE - 1e-9).contains(&up)
}

/// A pitch break of `e` at the eave.
pub fn break_at_eave(e: &EdgeDef) -> bool {
    e.breaks.iter().any(|b| at_eave(e, b.height))
}

/// The half-hip of `e` at the eave.
pub fn half_hip_at_eave(e: &EdgeDef) -> bool {
    e.half_hip.as_ref().is_some_and(|h| at_eave(e, h.height))
}

/// The levels (height, pitch) wall `e` stores: its half-hip and its
/// pitch breaks, as a write's [`written_level_refused`] compares them.
pub fn stored_levels(e: &EdgeDef) -> Vec<(f64, f64)> {
    (e.half_hip.iter().map(|h| (h.height, h.pitch_deg)))
        .chain(e.breaks.iter().map(|b| (b.height, b.pitch_deg)))
        .collect()
}

/// Whether a level (half-hip or pitch break) written at `height` with
/// `pitch_deg` on wall `e` (as it is after the write) is refused for
/// lying at the eave: it is, unless it equals, height and pitch, a level
/// the wall had stored (`stored`, [`stored_levels`] of the wall before the
/// write). One rule for breaks and half-hips (audit 2026-12-13 round 2
/// HUNT-105, plan D7): a stored at-eave level can be kept, removed or
/// changed to a valid value, never replaced by another at-eave level.
pub fn written_level_refused(
    e: &EdgeDef,
    stored: &[(f64, f64)],
    height: f64,
    pitch_deg: f64,
) -> bool {
    at_eave(e, height) && !stored.contains(&(height, pitch_deg))
}

/// A pitch break or half-hip of `e` at the eave.
pub fn level_at_eave(e: &EdgeDef) -> bool {
    break_at_eave(e) || half_hip_at_eave(e)
}

/// The rule codes of [`WALL_RULES`] wall `e` breaks, in that order.
pub fn wall_rule_codes(e: &EdgeDef) -> Vec<&'static str> {
    let problems: Vec<&str> = e.problems().map(|(c, _)| c).collect();
    WALL_RULES
        .iter()
        .map(|(c, _)| *c)
        .filter(|c| match *c {
            "break_on_gable" => plain_gable_with_breaks(e),
            "break_below_half_hip" => break_below_half_hip(e),
            "break_below_eave" => problems.contains(c) || break_at_eave(e),
            "half_hip_below_eave" => problems.contains(c) || half_hip_at_eave(e),
            c => problems.contains(&c),
        })
        .collect()
}

/// The English text of a rule code of [`WALL_RULES`].
pub fn wall_rule_text(code: &str) -> &'static str {
    WALL_RULES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("wall rule", |(_, t)| t)
}

/// Which wall a [`WallRefusal`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WallOwner {
    /// `index` into `project.parts`.
    Part,
    /// `index` into `project.dormers`.
    Dormer,
}

/// A wall rule a write newly breaks: what the app names and translates
/// (`wall.rule.<code>`) and MCP gives as text ([`WallRefusal::text`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WallRefusal {
    pub owner: WallOwner,
    /// Index of the part or dormer.
    pub index: usize,
    /// The wall's index within it.
    pub edge: usize,
    /// One of [`WALL_RULES`].
    pub code: &'static str,
}

impl WallRefusal {
    /// `edge 0: break_below_eave: pitch break lies at or below the eave`, with
    /// the part (`part 1, edge 0: …`) when the job has more than one, or
    /// the dormer (`dormer 0, edge 2: …`).
    pub fn text(&self, after: &Project) -> String {
        let at = match self.owner {
            WallOwner::Part if after.parts.len() <= 1 => format!("edge {}", self.edge),
            WallOwner::Part => format!("part {}, edge {}", self.index, self.edge),
            WallOwner::Dormer => format!("dormer {}, edge {}", self.index, self.edge),
        };
        format!("{at}: {}: {}", self.code, wall_rule_text(self.code))
    }
}

/// The same wall's roof definition, its corner aside: a wall moved,
/// turned, mirrored or copied with its part keeps it.
fn same_definition(a: &EdgeDef, b: &EdgeDef) -> bool {
    let mut a = a.clone();
    a.start = b.start;
    a == *b
}

/// Whether wall `e`, written over its earlier state `was`, has a level at
/// the eave of rule `code` (`half_hip_below_eave` or `break_below_eave`)
/// that `was` did not store, height and pitch ([`written_level_refused`]):
/// a stored at-eave level can be kept, removed or moved above the eave,
/// never replaced by another at-eave level. The editor's save and MCP judge
/// it alike (audit r3 UX-202; round 2 HUNT-105, plan D7).
///
/// A level that moved with the wall's eave (the building's height or the
/// part's eave changed, a dormer's half-hip rebuilt at its eave + half-hip
/// height) is the stored one: the same pitch and, within [`HEIGHT_EPS`],
/// the same height above the eave (review r3 CODE-001).
fn new_level_at_eave(e: &EdgeDef, was: &EdgeDef, code: &str) -> bool {
    let stored = stored_levels(was);
    let moved_with_eave = |h: f64, p: f64| {
        stored.iter().any(|&(sh, sp)| {
            sp == p && ((h - e.eave_height) - (sh - was.eave_height)).abs() <= HEIGHT_EPS
        })
    };
    let refused =
        |(h, p): (f64, f64)| written_level_refused(e, &stored, h, p) && !moved_with_eave(h, p);
    match code {
        "half_hip_below_eave" => e.half_hip.iter().any(|h| refused((h.height, h.pitch_deg))),
        "break_below_eave" => e.breaks.iter().any(|b| refused((b.height, b.pitch_deg))),
        _ => false,
    }
}

/// The first wall rule `after` breaks that the same wall did not break in
/// `before` (`None`: a new job, every rule counts). The same wall: the same
/// part (or dormer) and index while the part keeps its number of walls; a
/// part whose wall count changed may break a rule no more often than
/// before; and a wall with the very roof definition of a wall of `before`
/// that broke the rule (moved, copied) keeps it. A wall that broke an
/// at-eave rule before breaks it anew when it holds an at-eave level it did
/// not store ([`new_level_at_eave`]). `known` are more walls
/// that count as the job's own (the states Undo and Redo put back). Pure:
/// no calculation.
pub fn first_new_wall_break(
    before: Option<&Project>,
    after: &Project,
    known: &[EdgeDef],
) -> Option<WallRefusal> {
    let old_walls = || {
        before
            .into_iter()
            .flat_map(|b| {
                (b.parts.iter().flat_map(|p| &p.edges))
                    .chain(b.dormers.iter().flat_map(|d| &d.edges))
            })
            .chain(known)
    };
    // A wall that had this very definition and broke `code` before.
    let carried = |e: &EdgeDef, code: &str| {
        old_walls().any(|o| same_definition(e, o) && wall_rule_codes(o).contains(&code))
    };
    let groups = |p: &Project| -> Vec<(WallOwner, usize, Vec<EdgeDef>)> {
        (p.parts.iter().enumerate())
            .map(|(i, part)| (WallOwner::Part, i, part.edges.clone()))
            .chain(
                (p.dormers.iter().enumerate())
                    .map(|(i, d)| (WallOwner::Dormer, i, d.edges.clone())),
            )
            .collect()
    };
    let old = before.map(groups).unwrap_or_default();
    for (owner, index, edges) in groups(after) {
        let was = old
            .iter()
            .find(|(o, i, _)| *o == owner && *i == index)
            .map(|(_, _, e)| e.as_slice());
        let refusal = |edge: usize, code: &'static str| WallRefusal {
            owner,
            index,
            edge,
            code,
        };
        match was {
            Some(was) if was.len() == edges.len() => {
                for (j, (e, w)) in edges.iter().zip(was).enumerate() {
                    let had = wall_rule_codes(w);
                    let replaced = |c: &str| new_level_at_eave(e, w, c);
                    if let Some(code) = (wall_rule_codes(e).into_iter())
                        .find(|c| (!had.contains(c) || replaced(c)) && !carried(e, c))
                    {
                        return Some(refusal(j, code));
                    }
                }
            }
            _ => {
                let count = |es: &[EdgeDef], code: &str| {
                    es.iter()
                        .filter(|e| wall_rule_codes(e).contains(&code))
                        .count()
                };
                for (code, _) in WALL_RULES {
                    let new = (edges.iter().enumerate())
                        .filter(|(_, e)| wall_rule_codes(e).contains(&code) && !carried(e, code))
                        .map(|(j, _)| j)
                        .collect::<Vec<_>>();
                    let had = was.map_or(0, |w| count(w, code));
                    if let Some(&j) = new.first()
                        && count(&edges, code) > had
                    {
                        return Some(refusal(j, code));
                    }
                }
            }
        }
    }
    None
}

/// [`first_new_wall_break`] as the refusal text MCP and the app's save
/// give: `edge 0: break_below_eave: pitch break lies at or below the eave`.
pub fn check_walls_write(before: Option<&Project>, after: &Project) -> Result<(), String> {
    match first_new_wall_break(before, after, &[]) {
        Some(r) => Err(r.text(after)),
        None => Ok(()),
    }
}

/// Makes `e` a gable (the wall bar's Gable button, the plan's context menu,
/// MCP `update_edges` `gable: true`). Owner decision 1 of audit r24: a
/// gable without a half-hip has no pitch breaks, so they go, also when the
/// wall is a gable already (audit r25 ARCH-2403); `keeps_half_hip`: the
/// same change gives the wall a half-hip, and the breaks stay above it.
pub fn to_gable(e: &mut EdgeDef, keeps_half_hip: bool) {
    if !keeps_half_hip && e.half_hip.is_none() {
        e.breaks.clear();
    }
    e.pitch_deg = GABLE_PITCH_DEG.ceil();
}

/// Takes the half-hip off `e` (the bar's half-hip tick, MCP `half_hip:
/// null`). On a gable its breaks go with it (owner decision 1 of audit
/// r24), also when it had no half-hip left (ARCH-2403); an eave keeps
/// them.
pub fn half_hip_off(e: &mut EdgeDef) {
    if e.is_gable() {
        e.breaks.clear();
    }
    e.half_hip = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point2;
    use crate::model::{HalfHip, PitchBreak, RoofPart};

    fn wall(x: f64, y: f64, pitch: f64) -> EdgeDef {
        EdgeDef {
            start: Point2::new(x, y),
            pitch_deg: pitch,
            eave_height: 3.0,
            overhang: 0.5,
            half_hip: None,
            breaks: vec![],
            priority: 0,
            direction_rad: None,
            clad: false,
            material: 1,
            source: None,
        }
    }

    fn job() -> Project {
        let mut p = Project::new("t");
        p.parts.push(RoofPart::new(
            "a",
            vec![
                wall(0.0, 0.0, 40.0),
                wall(10.0, 0.0, 90.0),
                wall(10.0, 8.0, 40.0),
                wall(0.0, 8.0, 90.0),
            ],
        ));
        p
    }

    fn brk(h: f64) -> Vec<PitchBreak> {
        vec![PitchBreak {
            height: h,
            pitch_deg: 20.0,
        }]
    }

    #[test]
    fn each_rule_a_write_introduces_is_refused() {
        let before = job();
        type Change = fn(&mut EdgeDef);
        let cases: [(&str, Change); 5] = [
            ("break_on_gable", |e| e.breaks = brk(4.5)),
            ("break_below_eave", |e| {
                e.pitch_deg = 40.0;
                e.breaks = brk(2.0);
            }),
            ("break_duplicate", |e| {
                e.pitch_deg = 40.0;
                e.breaks = [brk(4.5), brk(4.5)].concat();
            }),
            ("half_hip_below_eave", |e| {
                e.half_hip = Some(HalfHip {
                    height: 2.0,
                    pitch_deg: 50.0,
                })
            }),
            ("break_below_half_hip", |e| {
                e.half_hip = Some(HalfHip {
                    height: 4.5,
                    pitch_deg: 50.0,
                });
                e.breaks = brk(4.0);
            }),
        ];
        for (code, change) in cases {
            let mut after = before.clone();
            change(&mut after.parts[0].edges[1]);
            let err = check_walls_write(Some(&before), &after).unwrap_err();
            assert!(
                err.starts_with(&format!("edge 1: {code}: ")),
                "{code}: {err}"
            );
            // A new job breaks it too.
            assert!(check_walls_write(None, &after).is_err(), "{code}");
        }
    }

    #[test]
    fn a_break_or_half_hip_at_the_eave_is_refused() {
        // Audit 2026-12-13 HUNT-001 (owner decision 2026-12-01: "none at
        // or below the eave"): at the eave the core makes the eave line a
        // break line. 1 cm above still counts, 3 cm above does not.
        let before = job();
        for (h, refused) in [(3.0, true), (3.004, true), (3.01, true), (3.03, false)] {
            let mut after = before.clone();
            after.parts[0].edges[0].breaks = brk(h);
            let r = check_walls_write(Some(&before), &after);
            assert_eq!(r.is_err(), refused, "break at {h}: {r:?}");
            if refused {
                assert!(r.unwrap_err().starts_with("edge 0: break_below_eave: "));
            }
            let mut after = before.clone();
            after.parts[0].edges[1].half_hip = Some(HalfHip {
                height: h,
                pitch_deg: 50.0,
            });
            let r = check_walls_write(Some(&before), &after);
            assert_eq!(r.is_err(), refused, "half-hip at {h}: {r:?}");
            if refused {
                assert!(r.unwrap_err().starts_with("edge 1: half_hip_below_eave: "));
            }
        }
        // 2.4 cm above is refused, 2.5 cm passes (height only).
        for (h, refused) in [(3.024, true), (3.025, false)] {
            let mut after = before.clone();
            after.parts[0].edges[0].breaks = brk(h);
            assert_eq!(
                check_walls_write(Some(&before), &after).is_err(),
                refused,
                "{h}"
            );
        }
        // A break 10 cm above the eave of an 80° wall is a sound roof.
        let mut base = before.clone();
        base.parts[0].edges[0].pitch_deg = 80.0;
        let mut after = base.clone();
        after.parts[0].edges[0].breaks = brk(3.1);
        assert_eq!(check_walls_write(Some(&base), &after), Ok(()));
    }

    #[test]
    fn a_stored_break_at_the_eave_passes_an_unrelated_edit() {
        let mut stored = job();
        stored.parts[0].edges[0].breaks = brk(3.0);
        let mut edit = stored.clone();
        edit.parts[0].edges[2].material = 2;
        assert_eq!(check_walls_write(Some(&stored), &edit), Ok(()));
    }

    #[test]
    fn a_stored_break_passes_an_unrelated_edit_a_move_and_a_copy() {
        let mut stored = job();
        stored.parts[0].edges[1].breaks = brk(4.5);
        stored.parts[0].edges[0].breaks = brk(2.0);
        // An unrelated edit: the other walls' material.
        let mut edit = stored.clone();
        edit.parts[0].edges[2].material = 2;
        assert_eq!(check_walls_write(Some(&stored), &edit), Ok(()));
        // A move of the whole building.
        let mut moved = stored.clone();
        for e in &mut moved.parts[0].edges {
            e.start.x += 20.0;
        }
        assert_eq!(check_walls_write(Some(&stored), &moved), Ok(()));
        // A copy of the building.
        let mut copied = stored.clone();
        copied.parts.push(moved.parts[0].clone());
        assert_eq!(check_walls_write(Some(&stored), &copied), Ok(()));
        // A corner inserted: the part's count of each rule stays.
        let mut more = stored.clone();
        let mut w = wall(5.0, 0.0, 40.0);
        w.material = 3;
        more.parts[0].edges.insert(1, w);
        assert_eq!(check_walls_write(Some(&stored), &more), Ok(()));
        // But a further break below the eave on another wall is new.
        let mut worse = stored.clone();
        worse.parts[0].edges[2].breaks = brk(2.5);
        let err = check_walls_write(Some(&stored), &worse).unwrap_err();
        assert!(err.starts_with("edge 2: break_below_eave"), "{err}");
    }

    #[test]
    fn the_refusal_names_the_part_and_the_dormer() {
        let before = {
            let mut p = job();
            p.parts.push(job().parts[0].clone());
            p
        };
        let mut after = before.clone();
        after.parts[1].edges[0].eave_height = 5.0;
        after.parts[1].edges[0].breaks = brk(4.0);
        let r = first_new_wall_break(Some(&before), &after, &[]).unwrap();
        assert_eq!(
            (r.owner, r.index, r.edge, r.code),
            (WallOwner::Part, 1, 0, "break_below_eave")
        );
        assert_eq!(
            r.text(&after),
            "part 1, edge 0: break_below_eave: pitch break lies at or below the eave"
        );
    }

    #[test]
    fn a_restored_wall_counts_as_the_jobs_own() {
        let mut was = job();
        was.parts[0].edges[1].breaks = brk(4.5);
        let fixed = job();
        assert_eq!(
            first_new_wall_break(Some(&fixed), &was, &[]).map(|r| r.code),
            Some("break_on_gable")
        );
        let known = was.parts[0].edges.clone();
        assert_eq!(first_new_wall_break(Some(&fixed), &was, &known), None);
    }

    #[test]
    fn the_switch_to_gable_and_half_hip_off_clear_breaks_on_a_gable() {
        // An eave with breaks made a gable.
        let mut e = wall(0.0, 0.0, 40.0);
        e.breaks = brk(4.5);
        to_gable(&mut e, false);
        assert!(e.is_gable() && e.breaks.is_empty());
        // A gable with stored breaks made a gable again (ARCH-2403).
        let mut g = wall(0.0, 0.0, 90.0);
        g.breaks = brk(4.5);
        to_gable(&mut g, false);
        assert!(g.breaks.is_empty());
        // The same call gives it a half-hip: the breaks stay.
        let mut h = wall(0.0, 0.0, 40.0);
        h.breaks = brk(4.5);
        to_gable(&mut h, true);
        assert_eq!(h.breaks.len(), 1);
        // Half-hip off on a gable without one (ARCH-2403).
        let mut g = wall(0.0, 0.0, 90.0);
        g.breaks = brk(4.5);
        half_hip_off(&mut g);
        assert!(g.breaks.is_empty());
        // An eave keeps its breaks.
        let mut e = wall(0.0, 0.0, 40.0);
        e.breaks = brk(4.5);
        half_hip_off(&mut e);
        assert_eq!(e.breaks.len(), 1);
    }
}
