# Roof rules

Precedence and the rule format are in [`README.md`](README.md). Test paths are
relative to the repository root.

## CORE: the DACAD core port

Applies to `crates/tectora-core/src/{dcore,modell,coresol}` only.

### CORE-001 The port's output equals DACAD's

For every captured case the port writes what DACAD wrote: SO2, SOL, INT and
W3D byte for byte, line and area totals as DACAD calculated them.

- Status: enforced
- Kind: dacad-fixture
- Source: ADR-0003; owner decision 2026-12-13 ("the DACAD core should match")
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::engine_matches_dacad`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::joined_roofs_match_dacad`
- Oracle: `crates/tectora-core/tests/modell_cases.rs::captured_case_is_byte_exact`
- Oracle: `crates/tectora-core/tests/coresol_cases.rs::w3d_and_wall_sol_match_dacad`
- Oracle: `crates/tectora-core/tests/dcore_emulator.rs::fixtures`

### CORE-002 The port keeps DACAD's arithmetic

float32 reads, DACAD's tolerances (POLYG 0.02, VALUE 0.01, ANGLE 0.5°, POINT
0.02, INTSCT 0.05), evaluation order, list order and first-match rules stay
as ported. No tidying, reordering or simplifying; `dcore/PORTING.md` is read
before a stage changes.

- Status: process
- Kind: decision
- Source: `.claude/rules/core.md`; ADR-0003

### CORE-003 A DACAD fixture changes only by the owner's decision

An expected output under `tests/fixtures` that comes from DACAD is never
edited, deleted, ignored or loosened without Jakub's decision written in the
PR.

- Status: process
- Kind: decision
- Source: `AGENTS.md` working rule 4

### CORE-004 DACAD's errors stay DACAD's errors

An error DACAD also ends with is `engine::Failure::Dacad`; anything else that
stops the core path is `Failure::Ours` and falls back to the sweep engine.
The two are never blurred: only a `Failure::Dacad` may start a departure of
`DEP-003`.

- Status: process
- Kind: decision
- Source: `.claude/rules/core.md`; `crates/tectora-core/src/engine/mod.rs`

### CORE-005 No input panics, hangs or returns a non-finite number

Any project that passes the limits (`INP-001`) gives a result or an error in
bounded time. Every number in a result is finite.

- Status: partial (the work bound does not tick inside every `dcore` and
  sweep loop on main: audit 2026-12-13 ERR-002 and ERR-003, fixed in PR #86)
- Kind: invariant
- Source: `AGENTS.md` rules; lessons 2026-11-02 and 2026-11-10
- Oracle: `crates/tectora-core/tests/properties.rs::never_panics_and_stays_finite`
- Oracle: `crates/tectora-core/tests/properties.rs::degenerate_input_never_panics`
- Oracle: `crates/tectora-core/tests/invariants.rs::polygon_soup_never_panics`
- Oracle: `crates/tectora-core/tests/invariants.rs::mutated_project_json_never_panics`
- Oracle: `crates/tectora-core/tests/work_bound.rs::buildings_stacked_on_each_other_stop_at_the_bound_instead_of_running_for_minutes`

## GEO: what a calculated roof must satisfy

These hold for every result the user sees, whichever path produced it,
except where a `DEV` entry of `deviations.md` records that DACAD's core does
otherwise: there the core's result stands (`CORE-001`, `DEP-001`) and the
rule's status says so. Lengths compare to 1 mm, areas to 0.01 m², unless the
rule says otherwise.

### GEO-001 Standard roofs equal their closed forms

Gable, hip, pyramid, two pitches, asymmetric gable, mansard, gambrel,
half-hip, L, T, U and cross shapes, a chimney and a roof window in a slope
match the hand-derived formulas for every line total, face area, ridge height
and face count.

- Status: enforced
- Kind: closed-form
- Source: closed forms; `docs/core-verification.md`
- Oracle: `crates/tectora-core/tests/analytic.rs`
- Oracle: `crates/tectora-core/tests/roof_cases.rs::dormers_have_their_closed_form_area`

### GEO-002 A convex roof with one eave height is the lower envelope of its planes

Without overhangs, or with one pitch and one overhang. Mixed overhangs follow
DACAD's model instead (`DEV-001`).

- Status: enforced
- Kind: invariant
- Source: first principles; `docs/core-verification.md`
- Oracle: `crates/tectora-core/tests/invariants.rs::convex_roof_is_lower_envelope`

### GEO-003 One pitch: area is the plan area over the cosine

On an outline of right angles with one eave height, one pitch of 20° to 65°
and one overhang. Outside that domain DACAD's core does not keep it: hips
cross at low pitch and centimetre overhangs are shortened (`DEV-011`).

- Status: partial (the oracle's domain only; three wider properties in
  `properties.rs` are ignored as DACAD's own behaviour)
- Kind: closed-form
- Source: closed form
- Oracle: `crates/tectora-core/tests/invariants.rs::one_pitch_area_is_plan_over_cos`

### GEO-004 Faces are planar, lie at their pitch and tile the eave outline

Each face lies in its wall's plane, its area is its 3D polygon's area, the
faces cover the eave outline once, every face side is on a roof line and
every roof line on a face side. Not for the faces of `DEV-002`, `DEV-005`
and `DEV-006`.

- Status: partial (with unequal overhangs at sharp corners the flatness
  property is ignored: `DEV-006`)
- Kind: invariant
- Source: first principles
- Oracle: `crates/tectora-core/tests/properties.rs::faces_lie_in_their_edge_planes`
- Oracle: `crates/tectora-core/tests/invariants.rs::mixed_roof_structure`
- Oracle: `crates/tectora-core/tests/roof_cases.rs::a_doubled_face_fails_the_structure_check`

### GEO-005 A negative face area always carries its warning

A face whose deductions exceed it carries `CutExceedsFace`. Whether a
deduction may exceed its face at all, and whether a negative building total
may be shown as a complete result, is not decided (`OPEN-007`).

- Status: enforced
- Kind: invariant
- Source: first principles
- Oracle: `crates/tectora-core/tests/properties.rs::a_negative_face_area_always_carries_cut_exceeds_face`

### GEO-006 Objects only remove area

A chimney, roof window or opening never raises the roof area, and stays
deducted whichever path calculated the roof.

- Status: enforced
- Kind: invariant
- Source: first principles
- Oracle: `crates/tectora-core/tests/properties.rs::openings_only_remove_area`
- Oracle: `crates/tectora-core/tests/calc_consistency.rs::chimneys_stay_deducted_when_the_sweep_joins_faces_of_one_plane`

### GEO-007 One building: the drawing direction does not matter

The same outline drawn clockwise or counter-clockwise gives the same roof.
Moving, turning, mirroring or scaling the building, or starting at another
corner, does change the core's result within its absolute tolerances
(`DEV-010`); that is DACAD's own and stands.

- Status: enforced
- Kind: metamorphic
- Source: first principles; DACAD core emulator for the limits
- Oracle: `crates/tectora-core/tests/properties.rs::orientation_does_not_matter`
- Oracle: `crates/tectora-core/tests/roof_cases.rs::the_t_house_turned_gives_the_same_roof`

### GEO-008 A whole job: the figures do not depend on where it lies

Proposed. Moving a job, turning it by a quarter turn, mirroring it or
listing its buildings in another order changes no area and no line total
beyond a stated tolerance. DACAD's own core and join do not keep this
(`DEV-010`; audit 2026-12-13 MATH-101 to MATH-103: a joined building's area
of 131.62 to 134.71 m² over four quarter turns), so enforcing it is a
departure: a result the core calculates would be replaced, against
`DEP-001` as it stands, unless it is done by choosing the input the port is
run on (the job's pose), which leaves the port byte-exact. Before this rule
is in force it needs: the
tolerance that separates `DEV-010` noise from a defect, its scope (joined
groups only, or every job), which pose is the reference, and its line in
`DEP-003`. PR #86 implements one answer (an area audit of 0.25 m² and eight
axis poses per joined group).

- Status: proposed
- Kind: metamorphic
- Source: owner statement 2026-12-13 (`memory/decisions.md`); needs the
  owner's decision on the points above

### GEO-009 Totals are sums and every surface shows the same figures

A job total is the sum of its buildings, a building of its faces; rounding
happens once, at the end. The app, the CLI, the MCP tools, the export and the
calculation breakdown report the same numbers from the core; no roof figure
is computed in TypeScript.

- Status: enforced
- Kind: invariant
- Source: `AGENTS.md` (MCP parity, no roof math in TypeScript)
- Oracle: `crates/tectora-core/tests/calc_consistency.rs::example_roofs_show_the_same_figures_everywhere`
- Oracle: `crates/tectora-core/tests/calc_consistency.rs::generated_roofs_show_the_same_figures_everywhere`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::breakdown_adds_up_for_every_case`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::displayed_steps_recompute`

### GEO-010 A suspicious roof is flagged, never silently shown as sound

A roof whose faces leave the outline, overlap, or whose reported area
disagrees with its polygons carries the matching warning
(`OutsideOutline`, `OverlappingFaces`, `AreaMismatch`). A warning that tells
the user something false is a defect as much as a missing one. This is the
rule that makes the `DEV` behaviour acceptable: the result stands, the user
is told.

- Status: partial (single buildings are enforced; `AreaMismatch` is off for
  joined roofs and `hidden_under_neighbour` over-reports: audit 2026-12-13
  MATH-001, MATH-104)
- Kind: invariant
- Source: owner decision 2026-11-02
- Oracle: `crates/tectora-core/tests/invariants.rs::roofs_leaving_their_outline_are_flagged`
- Oracle: `crates/tectora-core/tests/check_cases.rs::hips_outside_the_building`
- Oracle: `crates/tectora-core/tests/check_cases.rs::built_in_examples_are_sound`

## DEP: Tectora's departures from DACAD

### DEP-001 A roof the core calculates is not replaced

Tectora calculates another way only where the core stops with a DACAD error,
leaves a centimetre step between two planes that are one, or the core path
fails for a reason of ours (`CORE-004`). Otherwise the core's roof stands,
odd or not, and `GEO-010` warns. `GEO-008` (proposed) would add an exception;
until it is in force there is none.

- Status: enforced
- Kind: decision
- Source: owner decisions 2026-11-02 and 2026-11-14; `.claude/rules/core.md`
- Oracle: `crates/tectora-core/tests/departure_cases.rs::a_cm_turned_t_the_core_calculates_is_not_straightened`
- Oracle: `crates/tectora-core/tests/roof_cases.rs::hipped_l_and_hipped_wing_keep_the_standard_roof`

### DEP-002 A departure is shown only when it is sound and marked

A departed roof is used only when `check::sound` accepts it and it carries
its notice or warning. Otherwise DACAD's error stays: an error is better than
a wrong roof. `sound` is never loosened to let a case through.

- Status: enforced
- Kind: decision
- Source: owner decision 2026-11-14
- Oracle: `crates/tectora-core/tests/departure_cases.rs::five_low_wings_keep_the_core_error`
- Oracle: `crates/tectora-core/tests/departure_cases.rs::a_low_wing_and_a_wing_in_the_house_plane_keep_the_error_or_are_sound`
- Oracle: `crates/tectora-core/tests/roof_cases.rs::a_non_convex_chimney_stays_an_error_on_a_house_with_a_low_wing`

### DEP-003 The departures are a closed list

All of them live in `calc::generate_valid`, `calc::departure`,
`material_split` and `straighten`; the order they are tried in is the
code's, not restated here:

| departure | when | marked by |
| --- | --- | --- |
| gables lowered | failing buildings have gables above all their eaves | `GablesLowered` |
| dormers left out | each of those dormers alone stops the core | `DormerNotCalculated` |
| planes merged | stepped or coplanar parallel planes | `MergedPlanes` |
| wing joined | a low wing is a lean-to against the house wall | `WingJoined` |
| sweep engine | nothing above applies; without the building's objects | `NotCalculatedByCore` |
| building left out | one building fails alone; the others keep their roofs | the building's error |
| material split | walls in line roofed as one plane keep their own materials | none: areas and lines unchanged |
| straightening | centimetre-rounded turns of a building the core refuses | none: the unturned roof |

A new departure needs a rule here and Jakub's or Fable's dated decision.

- Status: enforced
- Kind: decision
- Source: owner decisions 2026-11-14, 2026-11-21, 2026-11-29
- Oracle: `crates/tectora-core/tests/departure_cases.rs`
- Oracle: `crates/tectora-core/tests/material_split.rs::walls_in_line_with_two_materials_split_the_plane_per_wall`
- Oracle: `crates/tectora-core/tests/result_report.rs::a_building_the_core_fails_on_alone_leaves_the_others_their_roofs`

### DEP-004 A departed roof does not depend on where the building stands

The departures' fixed cases (stepped planes, low wings, the T house) give
the same roof moved and turned. This is narrower than a rule for every
building: the core a departure runs on keeps `DEV-010`.

- Status: enforced
- Kind: metamorphic
- Source: first principles; plan `core-leftovers`
- Oracle: `crates/tectora-core/tests/departure_cases.rs::a_departed_roof_does_not_depend_on_where_the_building_stands`
- Oracle: `crates/tectora-core/tests/departure_cases.rs::a_stepped_roof_is_merged_wherever_the_building_stands`
- Oracle: `crates/tectora-core/tests/departure_cases.rs::turned_buildings_with_two_low_wings_get_the_same_roof`

### DEP-005 The ways tried share one budget of core runs

Trying departures never multiplies the calculation time without bound.

- Status: partial (the budget is per building, not per joined group: audit
  2026-12-13 HUNT-303)
- Kind: invariant
- Source: Fable decision, plan `core-leftovers`
- Oracle: `crates/tectora-core/tests/departure_cases.rs::the_ways_tried_for_one_building_share_one_budget_of_core_runs`

### DEP-006 The own core's roof ships where it gives one

With the own core as the engine (`calc::Engine::Own`), the roof of a job is
the own core's wherever it gives one (`MODEL-015` names what it refuses).
A job it refuses or stops on is calculated by the port path as without it,
with that path's errors, departures (`DEP-001` to `DEP-005`) and warnings,
and says so (the notice for it is not written yet: `Engine::Own` falls
back without one). The port stays the engine that ships until this rule is in
force; until then `Engine::Own` is reached only by tests and tools.

- Status: proposed
- Kind: decision
- Source: ADR-0014 (proposed; owner decision pending)
