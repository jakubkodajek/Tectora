# Accepted behaviour and open items

Reviewers and auditors read this file before filing anything. A behaviour
listed here is **not a finding**. It replaces the hand-written
`known-open.md` of each audit.

- `DEV`: what DACAD's core does and Tectora keeps (`CORE-001`). Evidence is
  in `docs/core-verification.md` unless a line says otherwise.
- `OPEN`: a known defect or a question that waits for a decision. Report it
  again only when its state changed (fixed, or worse).

When a round fixes or decides an item, edit its line in the same PR.

## DEV: DACAD behaviour that stays

### DEV-001 Mixed overhangs are not the lower envelope of the planes

An overhanging wall stays vertical up to its wall top before its plane moves
in, so hips bend at those heights; the area can be a few percent above the
envelope. 477 mixed-overhang captures are byte-identical.

- Status: enforced
- Source: DACAD captures; `docs/core-verification.md` finding 1
- Oracle: `crates/tectora-core/tests/dcore_emulator.rs::fixtures`

### DEV-002 Hips outside the building on rare mixed roofs

About 1 in 3 000 random roofs with mixed overhangs and pitches. The result
stays and `OutsideOutline` or `OverlappingFaces` warns (`GEO-010`).

- Status: enforced
- Source: DACAD core emulator; owner decision 2026-11-02
- Oracle: `crates/tectora-core/tests/check_cases.rs::hips_outside_the_building`

### DEV-003 A face's reported area comes from its own edge list

Not from the merged corners; mostly under 0.3 % apart, flagged by
`AreaMismatch` beyond its tolerance.

- Status: process
- Source: `docs/core-verification.md` finding 3

### DEV-004 float32 precision far from the origin

An L roof loses 0.05 % of area at (−120, 260) and 1.3 % at (0, −2500). The
job carries the notice `FarFromOrigin`; the core is not shifted.

- Status: enforced
- Source: `docs/core-verification.md` finding 4
- Oracle: `crates/tectora-core/tests/analytic.rs::far_from_origin_precision`

### DEV-005 Points within 2 cm merge; heights within 1 cm are one level

A corner may sit up to 2.5 cm from its exact place and a face's corner up to
`slope × 2 cm` off its plane (merged apex).

- Status: enforced
- Source: DACAD core emulator
- Oracle: `crates/tectora-core/tests/properties.rs::merged_apex_corner_is_within_dacad_tolerance`

### DEV-006 Single-line faces

Where a short wall meets its neighbours at a sharp angle the core writes a
face bounded by one line, with a 0.004 to 0.016 m² sliver area and a polygon
that reads as vertical.

- Status: enforced
- Source: DACAD core emulator
- Oracle: `crates/tectora-core/tests/properties.rs::single_line_faces_are_dacads`
- Oracle: `crates/tectora-core/tests/properties.rs::single_line_face_reads_as_vertical`

### DEV-007 Walls in line are joined before their pitches are compared

Same eave height, overhang and flag: the joined wall takes the first wall's
pitch and breaks. Tectora warns (`MergedWalls`) and keeps each wall's
material (`DEP-003`).

- Status: enforced
- Source: reverse engineering (`dcore::s1::merge`); owner decision 2026-11-21
- Oracle: `crates/tectora-core/tests/material_split.rs::the_merged_materials_warning_checks_every_pair_and_every_condition`

### DEV-008 Faces come in either orientation

As in DACAD's SO2. Geometry is built from the full extent of a polygon, never
from its first edge or an assumed winding.

- Status: process
- Source: `docs/core-verification.md` finding 6; lesson 2026-11-08

### DEV-009 Small figures of DACAD's join and cuts

Copied from the audit list of 2026-12-13, not measured again here: skewed
hips about 0.7 % off, a chimney across a hip 0.05 m², Modellverschnitt piece
areas, hipped bay slivers, a dormer abutment 6 cm, an opening side exactly on
a swept roof's ridge. Each is DACAD's figure unless a fixture differs. A
chimney deduction or any other figure that depends on where the job lies is
not covered by this line: that is `GEO-008`.

- Status: process
- Source: audit 2026-11-21 `final/known-open.md`; audit 2026-12-13 `known-open.md`

## OPEN: known, waiting

Copied from the audit list of 2026-12-13 and `memory/progress.md`; check the
state before relying on a line.

### OPEN-001 Joined roofs depend on the job's position

`GEO-008` is broken on main (audit 2026-12-13 MATH-101 to MATH-103). Fix in
PR #86.

- Status: process
- Source: audit 2026-12-13

### OPEN-002 A roof window across a hip, valley or ridge is not mirrored onto its image

Needs an owner rule.

- Status: process
- Source: `memory/progress.md`

### OPEN-003 The roof-definition "More" panel scrolls sideways below 1360 px

- Status: process
- Source: release 0.14.0 review

### OPEN-004 The export sheet foot keeps centimetre-rounded line totals

Decided, not a defect.

- Status: process
- Source: owner decision 2026-12-12

### OPEN-005 Stored jobs with a half-hip or break at or above the ridge keep their distorted roof

Named by a notice; refusing such a level on write is a follow-up.

- Status: process
- Source: audit 2026-12-13 round 2

### OPEN-006 A U house whose courtyard is too narrow for its roofs is refused

Decided: the dimensions have to change; no departure for it.

- Status: process
- Source: owner decision 2026-11-30
