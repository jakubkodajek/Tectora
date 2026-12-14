# Accepted behaviour and open items

Reviewers and auditors read this file before filing anything. A behaviour
listed here is **not a finding**. It replaces the hand-written
`known-open.md` of each audit.

- `DEV`: what DACAD's core does and the shipped engine therefore gives.
  Evidence is in `docs/core-verification.md` unless a line says otherwise.
  An `enforced` entry has a test that fails when the deviation **stops**
  occurring (`crates/tectora-core/tests/deviation_cases.rs` and the fixture
  tests), so a change of engine cannot alter these roofs unnoticed. For the
  own core (`README.md`) this list is the classes of roofs whose results
  are expected to change; each entry is then decided again.
- `OPEN`: a known defect or a question that waits for a decision (status
  `open`; these are not rules). Report it again only when its state changed
  (fixed, or worse).

When a round fixes or decides an item, edit its line in the same PR.

## DEV: DACAD behaviour that stays

### DEV-001 Mixed overhangs are not the lower envelope of the planes

An overhanging wall stays vertical up to its wall top before its plane moves
in, so hips bend at those heights; the area can be a few percent above the
envelope. 477 mixed-overhang captures are byte-identical.

- Status: enforced
- Kind: dacad-fixture
- Source: DACAD captures; `docs/core-verification.md` finding 1
- Oracle: `crates/tectora-core/tests/dcore_emulator.rs::fixtures`

### DEV-002 Hips outside the building on rare mixed roofs

About 1 in 3 000 random roofs with mixed overhangs and pitches. The result
stays and `OutsideOutline` or `OverlappingFaces` warns (`GEO-010`).

- Status: enforced
- Kind: dacad-fixture
- Source: DACAD core emulator; owner decision 2026-11-02
- Oracle: `crates/tectora-core/tests/check_cases.rs::hips_outside_the_building`

### DEV-003 A face's reported area comes from its own edge list

Not from the merged corners; mostly under 0.3 % apart, flagged by
`AreaMismatch` beyond its tolerance.

- Status: process
- Kind: dacad-fixture
- Source: `docs/core-verification.md` finding 3

### DEV-004 float32 precision far from the origin

An L roof loses 0.05 % of area at (−120, 260) and 1.3 % at (0, −2500). The
core is not shifted; from 2 500 m along x or y the building carries the
notice `FarFromOrigin` (`check::FAR_ORIGIN`).

- Status: enforced
- Kind: dacad-fixture
- Source: `docs/core-verification.md` finding 4
- Oracle: `crates/tectora-core/tests/deviation_cases.rs::dev_004_a_roof_moved_from_the_origin_changes_its_area`
- Oracle: `crates/tectora-core/tests/analytic.rs::far_from_origin_precision`

### DEV-005 Points within 2 cm merge; heights within 1 cm are one level

A corner may sit up to 2.5 cm from its exact place and a face's corner up to
`slope × 2 cm` off its plane (merged apex).

- Status: enforced
- Kind: dacad-fixture
- Source: DACAD core emulator
- Oracle: `crates/tectora-core/tests/properties.rs::merged_apex_corner_is_within_dacad_tolerance`

### DEV-006 Single-line faces

Where a short wall meets its neighbours at a sharp angle the core writes a
face bounded by one line, with a 0.004 to 0.016 m² sliver area and a polygon
that reads as vertical.

- Status: enforced
- Kind: dacad-fixture
- Source: DACAD core emulator
- Oracle: `crates/tectora-core/tests/properties.rs::single_line_faces_are_dacads`
- Oracle: `crates/tectora-core/tests/properties.rs::single_line_face_reads_as_vertical`

### DEV-007 Walls in line are joined before their pitches are compared

Same eave height, overhang and flag: the joined wall takes the first wall's
pitch and breaks. Tectora warns (`MergedWalls`) and keeps each wall's
material (`DEP-003`).

- Status: enforced
- Kind: dacad-fixture
- Source: reverse engineering (`dcore::s1::merge`); owner decision 2026-11-21
- Oracle: `crates/tectora-core/tests/material_split.rs::the_merged_materials_warning_checks_every_pair_and_every_condition`

### DEV-008 Faces come in either orientation

As in DACAD's SO2. Geometry is built from the full extent of a polygon, never
from its first edge or an assumed winding.

- Status: process
- Kind: dacad-fixture
- Source: `docs/core-verification.md` finding 6; lesson 2026-11-08

### DEV-009 Small figures of DACAD's join and cuts

Copied from the audit list of 2026-12-13, not measured again here: skewed
hips about 0.7 % off, a chimney across a hip 0.05 m², Modellverschnitt piece
areas, hipped bay slivers, a dormer abutment 6 cm, an opening side exactly on
a swept roof's ridge. Each is DACAD's figure unless a fixture differs. A
chimney deduction or any other figure that depends on where the job lies is
not covered by this line: that is `GEO-008`.

- Status: process
- Kind: dacad-fixture
- Source: audit 2026-11-21 `final/known-open.md`; audit 2026-12-13 `known-open.md`

### DEV-010 The core's result depends on position, turn, mirror, scale and start corner

DACAD's tolerances are absolute and near-simultaneous events follow the
input order, so the same building moved, turned, mirrored, scaled or entered
from another corner can differ: a 7-wall hip roof moved by (39.68, −15.09)
gives 123.0159 against 123.0571 m², mirrored roofs differ by up to 10 cm of
hip or valley and up to 2 m of wall abutment. Each failing case run in the
emulator is byte-identical to DACAD. The properties that would forbid it
(`rotation_does_not_matter`, `start_vertex_does_not_matter`,
`mirror_swaps_verge_sides`, `translation_does_not_matter`, `scaling` in
`tests/properties.rs`) are ignored for that reason. How much of this a
whole job may show is `GEO-008`. The move is a fixed case (`DEV-004`); a
turn, a mirror and a start corner have no fixed case yet.

- Status: process
- Kind: dacad-fixture
- Source: DACAD core emulator; ignore reasons in `crates/tectora-core/tests/properties.rs`

### DEV-011 Hips cross at low pitch and centimetre overhangs are shortened

A 4-gon at 15° with a 2.5 cm overhang gives faces of 14.5 m² instead of
10.29; 4 × 15.09 m at 15° with a 3 cm overhang gives 127.40 m² instead of
63.69; an overhang of 1.15 cm is shortened. Confirmed in DACAD; the wider
one-pitch properties in `tests/properties.rs` are ignored for it. Such roofs
must carry a `GEO-010` warning.

- Status: partial (the long narrow roof is a fixed case; the 4-gon and the
  shortened centimetre overhang are not)
- Kind: dacad-fixture
- Source: DACAD; ignore reasons in `crates/tectora-core/tests/properties.rs`
- Oracle: `crates/tectora-core/tests/deviation_cases.rs::dev_011_hips_cross_on_a_long_narrow_roof_at_low_pitch`

## OPEN: known, waiting

Copied from the audit list of 2026-12-13 and `memory/progress.md`; check the
state before relying on a line.

### OPEN-001 Joined roofs depend on the job's position

Audit 2026-12-13 MATH-101 to MATH-103. Whether it is a defect waits for
`GEO-008`; PR #86 carries a fix.

- Status: open
- Source: audit 2026-12-13

### OPEN-002 A roof window across a hip, valley or ridge is not mirrored onto its image

Needs an owner rule.

- Status: open
- Source: `memory/progress.md`

### OPEN-003 The roof-definition "More" panel scrolls sideways below 1360 px

- Status: open
- Source: release 0.14.0 review

### OPEN-004 The export sheet foot keeps centimetre-rounded line totals

Decided, not a defect.

- Status: open
- Source: owner decision 2026-12-12

### OPEN-005 Stored jobs with a half-hip or break at or above the ridge keep their distorted roof

Named by a notice; refusing such a level on write is a follow-up.

- Status: open
- Source: audit 2026-12-13 round 2

### OPEN-006 A U house whose courtyard is too narrow for its roofs is refused

Decided: the dimensions have to change; no departure for it.

- Status: open
- Source: owner decision 2026-11-30

### OPEN-007 Deductions can exceed their face

A window or chimney can take more than its face holds ("known bug #8",
`properties.rs::face_areas_are_not_negative`, ignored), and a joined job
can show a negative building total as complete (audit 2026-12-13 MATH-102).
The face carries `CutExceedsFace` (`GEO-005`); what the result should be is
not decided.

- Status: open
- Source: `crates/tectora-core/tests/properties.rs`; audit 2026-12-13
