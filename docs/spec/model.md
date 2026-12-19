# The roof model

What a correct roof **is**, for Tectora's own core (`crates/tectora-roof`,
ADR-0013). Precedence and the rule format are in [`README.md`](README.md).
These rules define the surface from the walls and from nothing else; the
`GEO` rules of [`roof.md`](roof.md) are properties every result must have,
and [`deviations.md`](deviations.md) lists where DACAD's core differs from
this model.

A rule here is never written back from what the code does. Its source is
plane geometry, the published definition of the straight skeleton, roofing
practice or a dated decision, and its oracle's expected values are derived
by hand in the test.

Background: the roof over a polygon whose edges all rise at one pitch is the
straight skeleton of Aichholzer, Aurenhammer, Alberts and Gärtner, "A Novel
Type of Skeleton for Polygons" (1995). With a pitch per wall it is the
weighted straight skeleton, whose wavefront definition is ambiguous where
parallel edges of different speed become neighbours (Biedl, Held, Huber,
Kaaser, Palfrader, "Weighted straight skeletons in the plane",
<https://pmc.ncbi.nlm.nih.gov/articles/PMC4235777/>). `MODEL-008` and
`MODEL-009` are the decisions that make the definition complete.

## MODEL: the definition

### MODEL-001 A wall is a line with a profile

The input is one closed outline of straight walls, the building to the left
of each wall. Every wall has an overhang (a plan distance, zero or more) and
a profile: how far its surface has moved into the building at each height,
measured from its eave line. A profile is piecewise linear and never comes
back out past its eave line. Where it does not move the surface is upright
(a wall, a gable); where it advances `1 / tan(pitch)` per metre of height it
is a roof plane at that pitch; where it moves back out the wall leans
outward (`MODEL-023`).

- Status: enforced
- Kind: decision
- Source: Fable decision 2026-12-14 (ADR-0013); a wall's roof definition as the editor has it (`AGENTS.md`, product shape)
- Oracle: `crates/tectora-roof/src/profile.rs::offset_adds_up_the_segments`

### MODEL-002 The eave outline is the outline moved out by the overhangs

All walls move outward together, each reaching its own overhang at the same
moment. A recess no wider than the overhangs on its sides closes and is
roofed over; a wall whose neighbours close in front of it has no eave and no
plane. Where the overhangs just close a recess, the eave lines of its two
sides lie on each other and neither is an eave: no side of the recess is
left in the outline, not even as a point (`MODEL-021` is about a side that
shrinks between the walls beside its own). Where the overhangs close only
the mouth of a recess, what is left of it is a courtyard: the eaves run
round it, the roof is the roof between the outline and the courtyard's
eaves, and its planes fall into the courtyard as they fall outward (the
sweep starts from both loops, and the two fronts become one where a corner
of one reaches the other). A courtyard on a roof with a wall that stands
back (`MODEL-017`) is still refused by name, and so is one whose roof the
sweep does not bring to an end or that fails its check (a refusal by
another name keeps that name; a part of the
plan between gables with no plane over it; known and not yet explained:
some courtyards with several pitches).
An overhang that reaches a facing eave line or the facing wall within
`DRAWN_EPS` meets it: within `DRAWN_EPS` is the same place, as everywhere
else in the model. Where the overhangs of a recess's two sides together
come that close to the distance between the sides, they are put on each
other (each in its share), so the recess is the same whether they were
drawn short of each other, on each other or past (by less than
`DRAWN_EPS`), and the closure above decides; for such a roof the plate
oracle (`MODEL-017`) does not apply.
Every roof plane starts on its wall's eave line. With one pitch and
one eave height the roof is therefore the roof of the eave outline whatever
the overhangs are, and its area is the outline's area over the cosine.

DACAD's core instead keeps each wall upright to its own wall top
(`DEV-001`); the own core does not follow it.

- Status: enforced
- Kind: closed-form
- Source: plane geometry; roofing practice (the roof is set out on the eave line); Fable decision 2026-12-14; orchestrator decision 2026-12-19 (an overhang within `DRAWN_EPS` of a facing eave line or wall meets it)
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::mixed_overhangs_are_the_roof_of_the_eave_outline`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_recess_under_the_overhang_is_roofed_over`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_recess_the_overhangs_just_close_is_roofed_over`
- Oracle: `crates/tectora-roof/tests/invariance.rs::a_recess_the_overhangs_just_close_from_every_corner`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::an_overhang_that_reaches_the_facing_wall_closes_the_notch_within_drawn_eps`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_courtyard_the_overhangs_close_is_roofed_round`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_courtyard_whose_roof_does_not_come_out_is_refused_by_name`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_courtyard_the_overhangs_close_is_roofed_round_by_the_own_core`

### MODEL-003 The roof is what the eave outline sweeps as it rises

At each height the cross-section of the roof is the eave outline with every
side moved in by its wall's profile at that height. A side that loses its
length disappears; sides that close onto each other end in a horizontal
line; a corner that reaches another side splits the cross-section in two.
The surface these cross-sections sweep is the roof. For walls of one pitch
this is the straight skeleton's roof.

- Status: enforced
- Kind: closed-form
- Source: Aichholzer et al. 1995 (definition); closed forms derived in the tests
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::hip_rectangle`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::hip_rectangle_two_pitches`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::pyramid_regular_polygon`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::arms_of_one_width`

### MODEL-004 A wall stands until its eave height

Below its eave height a wall's surface is upright on its eave line; from the
eave height on its plane rises. Walls with eaves at different heights give a
roof whose lower planes run against the upright part of the higher walls.

- Status: enforced
- Kind: closed-form
- Source: plane geometry
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::gable_asymmetric`

### MODEL-005 A gable is a wall that stays upright

A gable's profile never moves: the planes of its neighbours end on it in
verges. Its overhang moves the verge out like any eave. A plane that reaches
an upright face from the front ends there in a horizontal top line (a shed
roof).

- Status: enforced
- Kind: closed-form
- Source: plane geometry
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::gable_rectangle`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::shed`

### MODEL-006 A pitch break changes the pitch at its height

From the height of a break on, the wall's plane continues at the break's
pitch from where it has got to. The line at that height is a break line, and
the parts below and above are two faces.

- Status: enforced
- Kind: closed-form
- Source: plane geometry
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::mansard_hip`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::gambrel`

### MODEL-007 A half-hip is a gable that turns into a plane

A gable with a half-hip stands upright on its eave line to the half-hip's
height and rises from there at the half-hip's pitch. The line at that height
is the eave of the clipped plane.

A gable drawn as several walls in one line is one gable. Gables in one line
with one overhang, next to each other or with only walls between them that
stay outside their line (a wing set against the gable), take the half-hip
that one of them has: given on one of the walls it clips the whole gable.
Where they have different half-hips each wall keeps what it was given.
A gable is cut into walls where a wing meets it, and no gable is built
clipped on one side of its ridge only. Two gables in one line with the
building's own outline between them (the ends of two arms) stay two gables.
DACAD gives the same on case C44 and on its sample roof TRAING01.

A half-hip belongs to a gable. Given on an eave wall it means nothing: the
wall's plane starts at its eave and no plane starts at the half-hip's
height. The port gives the same (it writes a half-hip for a gable only).

- Status: enforced
- Kind: closed-form
- Source: plane geometry; Fable decision 2026-12-14 (one gable from several walls)
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::half_hip`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_half_hip_on_one_wall_of_a_gable_clips_the_whole_gable`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_half_hip_on_one_arm_does_not_clip_the_other`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_half_hip_on_an_eave_wall_means_nothing`

### MODEL-008 Walls in line: one plane, a step, or one plane ends

Walls on one line with one overhang and one profile are one wall, and so are
any two walls whose eave lines and profiles are the same: where their
surfaces come to lie side by side they are one face.

Where two neighbours in the cross-section are parallel and their surfaces
differ, there are two cases.

- They part from one line (walls in line with different pitches or eave
  heights), or one of them is still upright and becomes a plane higher up:
  an upright step stands between them, square to both, and each plane ends
  on it in a verge.
- A plane has caught up with the line of an upright face that never becomes
  a plane (a gable, a wall): the plane goes on over the top of that face,
  across the stretch no other plane has reached yet. The top is the plane's
  lower edge there, an eave on an upright face. A wall is higher than any
  plane, so this is the next case with the steepest wall there is (DACAD
  case C69 gives the same roof). As in the next case, priority turns it
  round: a plane whose wall has priority ends on the line, level against
  the upright face (`WV`), and the face goes on along its line across the
  plane's stretch, as a cheek between what lies on its two sides (DACAD's
  sample KRUPA006: a porch roof with priority ends under the verge of the
  house on the face of its gable, `MODEL-017`). It ends there only where
  other planes roof what lies beyond the face: where the roof would stay
  open (a shed roof whose only plane meets a jog in a gable's overhang),
  the plane goes on as one without priority does. Today this is decided
  for the whole roof at once: if the roof with such endings is refused
  for any reason, it is built again with none.
- One plane has caught up with the other (a notch or a bump whose wall has
  another pitch): the two are level along a horizontal line, and one of them
  ends there while the other goes on across both stretches. The line is a
  break. The plane that ends is the steeper one, unless exactly one of the
  two walls has priority: then that wall's plane ends.
  Where more than two walls come to lie in one line at one height they are
  settled together: one plane goes on, a wall without priority before one
  with it and then the flattest, and every plane it has caught up with, or
  that has caught up with it, ends on the line over its own stretch.

A step stands only between its two walls. Once one of them has ended and a
plane with a side of its own arrives in the step's line, that plane passes
over the step's top and goes on: the top is the plane's lower edge there,
an eave on an upright cheek.

This is the model's answer to the ambiguity of the weighted straight
skeleton. The second case is DACAD's rule (priority, DACAD.HLP; cases C18 to
C23), kept because both answers are valid roofs and users know this one.

DACAD's core joins walls in line before it compares their pitches
(`DEV-007`); the own core does not follow it.

- Status: enforced
- Kind: decision
- Source: Fable decision 2026-12-14; Biedl et al. (the ambiguity); DACAD priority as the model has it (`crates/tectora-core/src/model/mod.rs`, `EdgeDef::priority`)
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::walls_in_line_with_two_pitches_part_at_a_step`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::walls_in_line_with_one_definition_are_one_plane`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_plane_that_catches_up_takes_over`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_plane_that_reaches_the_line_of_a_gable_goes_on_over_it`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_plane_with_priority_ends_on_the_gable_whose_line_it_reaches`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_plane_with_priority_ends_on_the_gable_under_whose_verge_it_runs`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_plane_with_priority_goes_on_where_nothing_else_roofs_beyond_the_gable`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_break_at_the_height_a_plane_passes_over_a_gable_is_not_counted_on_the_gable`
- Oracle: `crates/tectora-roof/tests/invariance.rs::walls_that_meet_in_one_line_at_one_height`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_plane_passes_over_the_cheek_of_a_lower_one`
- Oracle: `crates/tectora-roof/tests/invariance.rs::right_angled_outlines_with_walls_in_line_and_priority`

### MODEL-009 Everything that happens at one height is one event

All sides that lose their length, close or are reached at one height (within
`MODEL-013`) are resolved together from the cross-section at that height,
not one after another. The result does not depend on the order the walls are
stored in.

- Status: enforced
- Kind: closed-form
- Source: plane geometry (several planes through one point); Eder, Held, Palfrader, "On Implementing Straight Skeletons: Challenges and Experiences" (degenerate cases are where implementations fail)
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::pyramid_regular_polygon`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::arms_of_one_width`
- Oracle: `crates/tectora-roof/tests/invariance.rs::right_angled_outlines_with_hips_only`

### MODEL-010 Lines are named by what meets in them

| line | where | DACAD code |
| --- | --- | --- |
| eave | the bottom of a plane, where its wall stops being upright | `T` |
| ridge | two planes close in a horizontal line | `F` |
| hip | two planes meet at a corner pointing outward | `G` |
| valley | two planes meet at a corner pointing inward | `K` |
| verge, left / right | a plane ends on an upright face, on its left / right seen from outside its eave | `OL` / `OR` |
| verge, oblique | a verge not square to its plane's eave in plan | `OS` |
| wall valley | a plane runs along an upright face that rises above it | `WS` |
| break | a plane changes its pitch, or ends on a parallel plane that goes on (`MODEL-008`) | `c` |
| shed top | a plane's horizontal top against an upright face | `P` |
| gutter | the roofs of two buildings meet in a horizontal line and both rise away from it (`MODEL-018`) | `S` |
| wall abutment, front / rear | a plane ends level on the wall of another building, at its top / at its bottom, where the water runs to the wall (`MODEL-018`) | `WV` / `WH` |

The codes are DACAD's, kept because TERRAN's offers and price sheet use
them. Two upright faces meeting are no roof line.

A line is horizontal for its name when its two ends differ in height by no
more than `FLAT_RISE` and it rises by less than `FLAT_GRADE` of its plan
length (`MODEL-013`): a hip that flat is a ridge, an oblique verge that flat
is a shed top, and a line of a join that flat is level. Walls are drawn to
the centimetre, so two eaves meant parallel can be a centimetre out of it,
and the ridge between them then rises by millimetres; it is covered as a
ridge. Only the name follows this; the line's ends, its length and the faces
are the planes' own.

- Status: enforced
- Kind: decision
- Source: owner requirement 2026-11-08 (results by DACAD line code); coordinator note 2026-12-14
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::gable_rectangle`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::shed`
- Oracle: `crates/tectora-core/tests/own_cases.rs::line_codes_of_the_own_core`
- Oracle: `crates/tectora-core/tests/own_cases.rs::verge_sides_do_not_depend_on_the_way_round`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_ridge_between_eaves_a_centimetre_out_of_parallel`

### MODEL-011 A face is one plane piece and its area is its polygon's

A face is a connected piece of one wall's plane at one pitch. Pieces of one
plane that touch only in a point are separate faces. A face's area is the
area of its polygon in space; no other figure is reported for it.

DACAD's core takes a face's area from its edge list (`DEV-003`); the own
core does not follow it.

- Status: enforced
- Kind: closed-form
- Source: plane geometry
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::arms_of_one_width`

### MODEL-012 The figures do not depend on the pose

Moving the building, turning it by any angle, mirroring it or drawing it
from another corner changes no area, no line total and no face count by more
than 1e-6 of its value (1e-6 below one unit). This is `GEO-008` for one
building under the own core.

Move, turn, mirror and start corner are exact invariances; scaling holds
when no drawn difference crosses a tolerance. The tolerances of
`MODEL-013` are lengths and do not scale with the drawing: scaling plan and
heights by `k` scales the area by `k²` only when no difference the model
decides by is carried across `DRAWN_EPS` by `k`: no `d` with
`(d <= DRAWN_EPS) != (k d <= DRAWN_EPS)` between two heights (eave, pitch
break and half-hip heights), two overhangs or an overhang and none, the
lines of two parallel walls, or their eave lines (each moved out by its
overhang). The scaling properties of
`crates/tectora-core/tests/properties.rs`, run by the own core, reject
such drawings for the drawn `k` instead of measuring them.

- Status: enforced
- Kind: metamorphic
- Source: first principles (a roof is a rigid body); Segura et al., "A Survey on Metamorphic Testing"; orchestrator decision 2026-12-19 (scaling holds when no drawn difference crosses a tolerance)
- Oracle: `crates/tectora-roof/tests/invariance.rs::general_outlines_with_hips_only`
- Oracle: `crates/tectora-roof/tests/invariance.rs::general_outlines_with_gables_and_breaks`
- Oracle: `crates/tectora-roof/tests/invariance.rs::right_angled_outlines_with_gables_and_breaks`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_cheek_line_through_a_corner_of_the_kept_plan_is_kept_wherever_the_job_lies`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_whose_front_middle_lies_on_the_eave_outline_has_its_host_in_every_pose`
- Oracle: `crates/tectora-core/tests/properties.rs::moving_a_dormer_job_changes_no_total`

### MODEL-013 One table of tolerances

Every geometric decision of the own core's kernel is made in
`crates/tectora-roof/src/predicates.rs` with these tolerances and no others:

| name | value | decides |
| --- | --- | --- |
| `POINT_EPS` | 1e-7 m | two points are one; in the eave outline the side of a wall without length is a point while it has not come to this length when the walls have taken their places (`MODEL-021`) |
| `HEIGHT_EPS` | 1e-9 m | two heights are one level |
| `PARALLEL_EPS` | 1e-9 | two unit directions are parallel, two planes have one gradient |
| `RATE_EPS`, `SLOPE_EPS` | 1e-12 | a rate is zero, two slopes are one |
| `SURFACE_EPS` | 1e-6 m | a point lies in a roof plane (`MODEL-017`, `MODEL-018`) |
| `BESIDE_EPS` | 1e-4 m | how far beside a line its two sides are looked at (`MODEL-018`) |
| `LEVEL_EPS` | 1e-9 m | two eaves are at one height: neither wall stands back for the other, and their overhangs are put on together (`MODEL-017`) |
| `ALIGNED_EPS` | 1e-7 | two edges of pieces of one plane lie on one line, when their ends do |
| `AREA_EPS` | 1e-6 | two areas are one, as a part of the larger or of 1 m²: the checks of what the faces cover (`MODEL-014`) |
| `FLAT_RISE`, `FLAT_GRADE` | 5e-3 m, 1e-2 | a line is horizontal for its name (`MODEL-010`): half the centimetre walls are drawn to, and below the grade of any line between two roof planes that are not nearly opposite |
| `SEAM_EPS` | 1e-4 m | two faces on the two sides of an upright line are one plane (`MODEL-021`); heights and pitches come with four decimals |
| `DRAWN_EPS` | 5e-3 m | an overhang reaches a facing eave line or the facing wall (`MODEL-002`); two parallel faces are one plane as drawn where a line between them is at stake, and the eave line of a wall without length passes the corner of the two eave lines beside it (`MODEL-021`); an eave is lower than another only by more than this (`MODEL-017`); an eave or an overhang typed to the centimetre is up to half of one off |
| `MARKER_LEN` | 1e-2 m | a wall that says its direction and is drawn no longer is a wall without length (`MODEL-021`, `tectora_core::own`) |

The adapter `crates/tectora-core/src/own.rs` decides with these of its own,
each for one step it takes outside the kernel:

| name | value | decides |
| --- | --- | --- |
| `MARKER_EPS` | 1e-7 m | a wall of a dormer has no length; a dormer's line crosses a side of the eave outline ahead of its front, and two such crossings are one (`MODEL-020`) |
| `KEEP_EPS` | 1e-9 m | a point lies on the border of the plan a dormer's roof is kept in, and a corner of that plan on a line cut by it (`MODEL-020`); the point a dormer's host is looked for lies on a face's border, and two faces are as high there (`MODEL-020`) |
| `HOST_PROBE` | 1e-3 m | how far behind the middle of its front a dormer's host is looked for (`MODEL-020`) |
| `SIDE_PROBE` | 1e-4 m | a hair before and behind that point, where the face under the front is told from the face behind it; either side of a dormer's end line, where its own face and the roof under the line are looked for (`MODEL-020`) |
| `SNAP_EPS` | 1e-6 m | a corner of what the plan clipping cuts is put back on the corner it comes from; a piece no wider is no piece; a dormer's line lies on its host plane and comes off the roof under it (`MODEL-020`) |
| `GABLE_EPS` | 1e-9 ° | a pitch is a gable |
| `CLAD_EPS` | 1e-6 m | a roof edge lies over a gable's eave line (`MODEL-022`) |
| `STRETCH_EPS` | 1e-6 m | a dormer's host plane stays on one stretch of its wall's profile (`MODEL-020`) |
| `OUTLINE_EPS` | 1e-9 m, relative | points of one face outline are one; a face lost nothing (`MODEL-025`) |
| `JOIN_EPS` | 1e-4 m² | two buildings are joined (`MODEL-025`) |
| `CORNER_EPS` | 1e-7 m | two corners of the pieces of one face are one, and a corner lies on a side of another piece (`MODEL-025`) |
| `CELL` | 1e-6 m | the grid that finds those corners (it only speeds the search) |
| `LOST_NEAR` | 1e-6 m | how far beyond what a dormer cut a piece of the roof counts for its footprint, and a strip for that dormer (`MODEL-018`, `MODEL-025`) |
| `CROSS_EPS` | 1e-12, relative | two lines are parallel (the cross product of their directions against their lengths); a quadratic whose leading coefficient is that small against the others is linear |
| `NOISE_EPS` | 1e-12 m, fraction or m² | float noise: two breaks along a line or two points of a ring are one; a crossing this far past a side's end is on it; a face with no more plan is upright |
| `ALONG_EPS` | 1e-9, fraction of a side | a crossing this far past a side's end lies on it; a dormer's run is followed to this fraction short of where it leaves its walls (`MODEL-020`) |
| `RUN_FLOOR` | 1e-3 m/m | the slowest a dormer's line is taken to move: it only bounds how far the run is followed (`MODEL-020`) |
| `BORDER_EPS` | 1e-6 m | a side of what is kept of a dormer's roof lies on a side of the plan it is kept in; a wall's corner is the one a dormer's wall names; a footprint's corner is put back on a corner this near (`MODEL-020`, `MODEL-025`) |
| `UPRIGHT_EPS` | 1e-6 m | along a gable under its building's roof: two points, stretches and heights are one |

The dormer's run is followed without a tolerance of its own: no front
tolerance, no test for parallel cheeks and no tolerance behind the front
decide how a dormer ends (`MODEL-020`).

Where two lines are nearly parallel the point they meet in is known only
along them, to the tolerance over the sine of their angle. A corner of the
front between two such lines is judged by its distance from each of them,
not by its distance from that point: a plane may reach an upright face that
is parallel to it but for the rounding of a drawing.

Arithmetic is float64. The tolerances that decide geometry are far below
the centimetre the user types and far above float64 noise at building size;
`FLAT_RISE` decides only a name and is of the size of the user's rounding.
None is tuned to any other program's output.
Being lengths, they make the figures exact under moving, turning,
mirroring and the start corner, but not under scaling: a drawn difference
that a scale carries across one of them changes what the drawing means
(`MODEL-012`).

- Status: process
- Kind: decision
- Source: Fable decision 2026-12-14; CGAL, "Robustness Issues" ("Encapsulate basic arithmetic in predicates and constructions"), <https://doc.cgal.org/6.0/Manual/devman_robustness.html>
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_ring_drawn_to_four_decimals`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::planes_reach_an_upright_face_nearly_parallel_to_them`

### MODEL-014 A roof that fails its own check is never returned

Before a roof leaves the core it is checked: every number finite, every
plane with a positive plan area, and the planes covering the eave outline
exactly once (to 1e-6 of its area). An outline the model does not cover is
refused by name (a courtyard closed by the overhangs on a roof with a wall
that stands back, no plane at all, a
roof that never closes); the core never panics and stops at a bound of
events.

- Status: enforced
- Kind: invariant
- Source: first principles; owner decision 2026-11-14 ("an error is better than a wrong roof")
- Oracle: `crates/tectora-roof/tests/invariance.rs::general_outlines_with_gables_and_breaks`
- Oracle: `crates/tectora-roof/tests/invariance.rs::right_angled_outlines_with_gables_and_breaks`

### MODEL-015 Not yet in the model

Outside the model today, refused by name by the own core and calculated by
the port until a rule defines them: a courtyard closed by the overhangs on
a roof with a wall that stands back (`MODEL-002`), a wall that leans out past
its eave line above a plane, or leans outward above a plane with another
building, a dormer, a chimney or an opening under the leaning face or on a
roof with roof windows
(`MODEL-023`), and a clad gable that another building or a dormer stands
against (`MODEL-022`).

Also refused by name: an overhang of a higher eave that would lie below
the roof under it, a wall the roof closes below that comes to carry a
plane once its overhang is left out, and a roof put together from
several sweeps that fails its check (`MODEL-017`).

Not refused, and not yet as the model wants it: at the inside corner of a
gable with an overhang and an eave wall with an overhang, whose eave is
below the planes over the gable there but not below their eave, the two
overhangs meet at the corner of their eave lines instead of the lower one
running under the verge (`MODEL-017`).

- Status: proposed
- Kind: decision
- Source: Fable decision 2026-12-14 (ADR-0013, follow-ups)
- Oracle: `crates/tectora-core/tests/own_cases.rs::the_own_core_refuses_what_the_model_does_not_cover`

### MODEL-016 Every difference from DACAD is listed with its reason

The own core is compared with DACAD's stored results on every fixture case
and with the port on random plain roofs. A case is the same (line totals by
code and the area, to 6 mm against DACAD's files and 2 cm against the port),
refused by name (`MODEL-015`), or stands in a closed list with the figures
that differ and one of three reasons: DACAD's figure is wrong, the model
decided otherwise, or not classified yet. A class of roof moves to the own
core only when none of its cases is unclassified.

The kernel is also compared with CGAL's weighted straight skeleton (CGAL
6.2.1, exact predicates), a program it shares nothing with, on 4000 random
outlines of eave walls without overhang
(`crates/tectora-roof/tests/cgal_oracle.rs`, built by
`scripts/cgal_oracle.sh`; it runs where `TECTORA_CGAL_ORACLE` is set). The two
must agree to 1e-6 except where parallel walls of two pitches meet
(`MODEL-008`), where the skeleton is ambiguous and CGAL decides its own way.
On 2026-12-14: 3880 the same, 120 of that one class.

State on 2026-12-14, 76 cases: 61 the same, 14 listed (7 DACAD defects, 7
decisions, none unclassified), 1 refused by name; 598 of 600 random plain
roofs the same, 2 listed as the port's point and level merge (`DEV-005`).

- Status: enforced
- Kind: dacad-fixture
- Source: `tests/fixtures/dacad_cases` (DACAD's own results); coordinator note 2026-12-14 (classify every difference)
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::own_core_differs_from_dacad_only_where_listed`
- Oracle: `crates/tectora-core/tests/own_cases.rs::own_core_agrees_with_the_port_on_random_plain_roofs`

### MODEL-017 A lower roof runs under the overhang of a higher eave

Below its eave a wall stands on its wall line; its overhang is there from
its eave up. The eave of an eave wall is where its plane starts, on its
eave line. A gable has no plane of its own at its foot: its overhang is the
verge of the planes that pass over it, and its eave is the lowest eave of
those planes.

Where a roof whose eave is lower than that runs into such a wall at an
inside corner it does not stop at the wall's eave line. It runs on under
the overhang to the wall and ends there in an abutment (`WS`), up to the
height at which the higher wall's own plane is over its wall line: an eave
at height `e` with overhang `v` and pitch `q` reaches its wall line at
`e + v·tan q`. The overhang starts on its eave line all the same. So over
the strip between the wall line and the eave line two surfaces lie: the
lower roof and, above it, the overhang. The overhang ends where the lower
roof comes up to it: in a valley that starts on the eave line, where the
lower roof has the height of the higher eave, and has reached the wall line
where the higher plane is over it. Both surfaces are roof and both count;
`Roof::under_overhangs` is the plan area roofed more than once. Where
instead the lower roof comes up to a plane that goes on over it (under a
verge, where the plane beyond the lower ridge is the one above), it ends on
the underside of that plane and there is no line: a line is where a surface
ends on top of another or where two meet that both end there. As with
every upright face of the sweep (`MODEL-008`), the wall's face goes on
along its line past the end of the wall, as a cheek on the lower roof, as
far as that roof is below the higher plane; the abutment runs along it
(DACAD case C45: the abutment goes on 0.715 m past the end of the wall).
Under the verge beside a gable the lower roof runs to the gable wall in
the same way.

Over a gable the planes from round its outside corners pass, and they rise
along it. So at its other end, an inside corner, what counts is not their
eave but how high they are there: an eave wall round that corner whose
eave is below them comes in under the verge, however its eave compares
with theirs. Where that wall has no overhang of its own the gable's face
goes on from the corner along its wall line, as the cheek between the two
roofs, and the verge goes on above it over the lower roof. Where it has
an overhang the two overhangs cross at the corner, and the wall still
counts by the eaves alone (open: `MODEL-015`).

An eave is lower than another only by more than `DRAWN_EPS`: an eave
height typed to the centimetre, or taken from a plane carried on to where
a wall was drawn, is millimetres off, and a roof that low under an
overhang is not built. The two planes then meet as planes from eaves at
one height do; each still starts at the height it was given.

A lower roof that comes in under an overhang of its own building no more
than `DRAWN_EPS` below it, measured square to the two parallel planes, is
one plane with it as drawn (`MODEL-018`, `MODEL-021`): what of it lies
under that overhang is not built, so that plan is roofed once, by the
overhang, and the overhang's eave over it and the abutment the lower roof
would end in on the wall are no lines. The roof is the building joined
with itself (`MODEL-018`), whether it has objects or not. Farther below
the overhang, both surfaces are roof as above.

Only what comes in under the edge of an overhang lies under it: a piece
of a plane, with everything of that plane beside it, lies under an
overhang only if along a stretch of the wall's eave line it is below the
overhang. Two planes from eaves at one height at an inside corner only
meet at the corner of their eave lines: they never lie over each other,
they meet in the valley from that corner. Round an outside corner nothing
runs under either: the plane beside it meets the wall's plane from the
eave line on, and a lower one passes over the wall and ends in a verge on
the wall's eave line.

A gable without length (`MODEL-021`) where the eave of a wall line steps
is such a wall too: the higher roof ends in a verge its overhang beyond
the step and the lower roof runs under that verge to the step. Under the
verge may lie a plane from an eave as low as the plane above it: where
the higher roof's far plane goes on past the lower ridge, the lower
plane on this side runs under it.

An eave wall without length there is such a wall as well: its plane starts
its overhang beyond the step, and below its eave it stands on the step, so
the lower roof runs under its overhang to the step and ends on it. Where
such a wall never comes to carry a plane (`MODEL-021`) nothing is refused
for it.

A wall that goes on in the line of a wall standing on its wall line, with
that wall's overhang and its eave at that wall's height, and with nothing
between the two or only walls without length, stands on the wall line with
it. Its overhang is put on from its eave like the other's. A cross wing
whose wall goes on in the line of a gable is such a wall: taken on its
eave line beside a gable on its wall line it would be parted from the
gable by a step, and a wall without length between the two, which carries
the main plane on, would have no point to start from. Such a wall is not
refused for having no plane where the roof closes below its eave: that
refusal is for a wall a lower eave runs into itself.

A wall with an overhang in the line of a wall that stands back, with a
wing between the two (walls that all stay on the outer side of that line)
none of whose eaves is above the lower of the two walls' eaves and at
least one of whose eaves is below it by more than `DRAWN_EPS`, stands back
too, whatever its own overhang and pitch: the house wall goes on above the
wing's roof from the one piece to the other, and a plane of the wing that
reaches the wall line between them ends on it. Its overhang is put on from
its own eave. Like the ending of a plane with priority (`MODEL-008`) this
holds on a roof that then comes out; on one that would be refused the wall
stays on its eave line as before. A wing whose eaves are all at the
height of the lower wall is no lower roof for the house wall to go on
above: that wall keeps its eave line and meets the wing in a valley. Two walls in one line that both stand
back and have one definition are one plane, and one of them that a lower
overhang passes still comes into the roof by itself.

The roof is put together from sweeps of one building, each checked by
itself (`MODEL-014`):

- The roof below the overhangs: the sweep of the outline in which every
  wall that a lower eave runs into at an inside corner stands on its wall
  line until its plane is over it (a gable for good).
- The overhangs, eave height by eave height from the lowest: the sweep in
  which the walls of that height and of every lower one stand on their eave
  lines, and the higher ones on their wall lines. Of it the roof takes
  what lies between the wall line and the eave line of a wall of that
  height and is not part of the roof already: the wall's own plane down to
  its eave, and the verge strip of a plane that passes over the wall. An
  overhang lies above whatever is under it; where it would lie below, the
  roof is refused. Where the strip of a wall of that height is also the
  strip of a higher wall (two gables in one line with eaves at two
  heights), only the planes of the eave walls of that height are taken
  there; everything else is taken with the higher wall, from the sweep in
  which both stand on their eave lines. The strip of a wall reaches along
  its line as far as the sweep of its height has lines in it without a
  gap round the wall, no further.
- What then lies under an overhang without coming in under its edge is
  no roof and goes. The edge is where the overhang's sweep has a line on
  the eave line of a wall of that height.

The lines are those of the sweeps along the pieces taken from each; a line
with one plane going on on both sides is none. The roof put together is
checked again: every face lies within the eave outline, the faces cover all
of it, and where two lie over each other the upper one is an overhang and
lies above the lower one.

A wall that stands back and is shorter than the overhang of the lower
eave beside it has no side in the eave outline of that height: the lower
overhang ends square at the end of its own wall, on the line of the
higher wall, and passes that wall's end. Such a wall comes into the roof
where the corner of the planes beside it reaches its line, and from there
on it bounds the lower roof like any wall that stands back. Only such a
wall between two walls that have their sides does: a wall without a side
for another reason (a slot that the overhangs close, two such walls in a
row) is left as it was. Between two parallel walls, a short jog, the
planes beside such a wall have no corner that could reach its line: there
it comes in where the lower plane has come back to its end, on its own
line, and its face is the cheek the lower roof ends on. The step the
lower overhang leaves beside it lies on its wall line. A wall whose end
is drawn no more than `DRAWN_EPS` off that step's direction is along it. A waiting wall that
still never comes in makes the roof one without that wall: refused by
name.

The same holds for a wall that does not stand back: one without an
overhang, whose eave is on its wall line, and one with its eave at the
height of the eave that passes it (an inside corner of two walls with one
eave height, the one shorter than the other's overhang). It has no side in
the eave outline and comes into the roof where the corner of the planes
beside it reaches its line; only the refusal is not for it. A wall whose
side in the eave outline is a point is an edge of the sweep by itself,
also where a wall in its line is one plane with it: that wall has its
side, and the point is none of its.

The back wall of a notch whose overhang is deeper than the notch passes
both side walls this way: the overhang runs out of the notch between the
two higher eaves, each side wall's line goes on along it as far as a
higher plane is above it, and beyond that it ends in verges. Out there the
plane hangs in the open: it goes on to its own wall whatever lines it
crosses.

A plane that has come in over its own wall and reaches the line of walls
that stand back on both sides of it, while their faces are still upright,
ends on that line (`WV`): the higher building lies behind it, and the
face goes on across the gap between the two walls. That is the end plane
of a hipped wing so short or so wide that it reaches the higher wall
before the wing's sides have met; the sides end on the face in abutments
(`WS`). A higher wall without an overhang is such a wall as it is: below
its eave it stands upright on its line. With such a wall on one side only
(a step in a wall line) the plane has its own ground ahead and goes on
beside the wall. Walls in one line are one wall to the sweep only where
both stand back or neither does. Open: of two flanking walls whose planes
differ, the face across the gap is that of the one that starts lowest;
and the rule looks only at the two walls beside the plane, not at how far
the higher building reaches behind them. A house `[0, 8] x [0, 8]` with eaves at 5 and overhangs of 0.5 and
a bay `[-1, 0] x [4, 7]` whose north wall has the house's eave and no
overhang and whose other walls have eaves at 2 has its bay's end plane end
on `x = 0` in a `WV` whatever overhang the house wall north of the bay has
(until 2026-12-15 only without one; the cause of the three random roofs
that an earlier attempt turned wrong was the passed wall that did not come
in, above). Open: over the wing the eave of two pieces with different
overhangs is that of the piece a lower eave runs into, to the other piece's
end; nothing says which it should be. Open: of the
line of a passed wall the stretch beyond the wall's end that no higher
plane covers is booked as a verge although the lower roof ends on the
cheek there (5 cm in the oracle below, summed with the abutments there).

A wall beside one that stands back keeps, below the overhangs, the side
it has in the eave outline: where it has a side there and its plane has
no region in the roof of the eave lines, the rest of its eave line, up to
the line of the wall that stands back, is a step and not its eave.
Otherwise the upright face between two parallel planes would stand on
that wall's eave line under the overhang and further out beyond it, with
a level edge between.

A wall without a region whose side the eave outline does not have at all
keeps its whole eave line below the overhangs: there the overhang of the
wall that stands back beside it has closed it (its eave line lies in
front of the eave line beside it, the back of a notch whose overhang is
deeper than the notch). Where its eave is lower than that wall's it runs
in under the overhang to the wall like any lower roof, and over it the
overhang is that wall's own plane, as far as that plane lies above it.
The sweep of the overhang's height puts there instead the plane of the
wall beyond, in the same direction, whose eave line the overhang
reaches out to or passes: that plane lies beside the overhang, not over
the lower roof. The wall beyond is one beside the overhang along the
outline: a wall in the line of the wall that stands back, or past the
sides that turn away from it (not back against it) the first wall in its
direction again. A wall in that direction further on stands elsewhere,
and its plane is not put there (before, the side of a step five metres
away put its plane over a notch, a face at 11 m on a roof 8 m high, by
start wall). The plane beyond lies beside the overhang, as it does where the lower wall still has its side and
parts the two. The overhang ends at the eave outline in an eave and
where the lower roof ends against the plane beyond in a verge over that
line. Over the lower roof's face that plane goes, whether it lies
above the wall's own plane or below it: the wall beyond meets the lower
wall round an outside corner and ends at its hip with the lower plane.
The wall's own plane is put only where it is above the lower roof,
segment by segment of its profile, the break line drawn where a pitch
break lies in the overhang (`MODEL-006`); where the lower roof is above
it, between that hip and the valley of the wall's plane with the lower
plane, the lower roof is open, and the side of the overhang on that
valley is a valley, not a verge. A plane beyond no more than
`DRAWN_EPS` from the wall's own (parallel) is that plane as drawn: it is
carried over the lower roof as it is, and no line lies between the two,
as where they are one plane. That holds for the surfaces, not for the
eave segments alone: a wall with a pitch break above its eave keeps its
own segments over the lower roof however close its eave segment is to
the plane beyond, and within its own strip, along the wall, its
overhang is its own surface, so a plane beyond that its steeper segment
rises over does not come in under it (with the back broken at 3.4,
before, from 5 mm on the plane beyond was carried unbroken: a level eave
of 1.4 m on the back's wall line and 1.0 m of break lost; and with the
wall west of the notch at 3.3 a strip 4 mm wide of its plane lay in the
back's strip with an eave of 1.0 m). A line of a plane is drawn only
beside a piece of that plane: one 5 mm above it, one as drawn, parts or
hides it but draws none of it (the eave of the plane west of the notch
ends at its hip, not under the back's piece). A line that ends under a plane going on over it is
hidden only under that very plane, asked from either side of the line,
so a roof and its mirror image get the same lines (`MODEL-012`; before,
with the plane east of a notch 1 mm or 4 mm above the back's, a valley
0.87 m or 2.08 m long was drawn on one hand only). Two planes exactly `DRAWN_EPS` apart may
fall either way by the noise of the arithmetic; that is accepted. The
overhang is built as drawn: the verge of the wall's plane over the hip
beyond is not cut by height, however far above the plane beyond it hangs
(0.46 m in the oracle below); it is a verge wherever the two planes are
more than `DRAWN_EPS` apart. So nothing jumps when the eave line of the wall that stands back
passes the one beside it. In the house of the oracle below with the
notch 0.29, 0.30 and 0.31 deep the low side keeps its plane under the
overhang, the area changes by hundredths of a square metre and the eaves
come to `24.5 m` plus the depth. The two planes 1 cm apart are parted
behind the wall's line by one upright face, on the line where the lower
roof reaches the wall's line: there the plane beyond has come up to the
wall's line while the wall still stands (`MODEL-008`). Taking the plane
beyond as the overhang instead would lose the lower plane (it would come
in under no edge) or end the overhang on the wall's line a centimetre
below the wall's plane, in a level edge; losing it changed the area by
1.1 m² between 0.29 and 0.30. Open: a lower wall that has a side in the
eave outline but no region there, beside a wall whose eave line lies
behind the eave line beyond it, still has only its side below the
overhangs (the west side of the second roof of that oracle). Open: where
the back's overhang reaches past the wall east of the notch, its plane
can end in a level eave on the back's wall line, over the roof east of
the notch, a few millimetres before it is one plane as drawn with that
roof. With the wall east of the notch at eave 3 like the west one, at
`d = 0.29` the roof has `Eave 25.56333`, of it `0.77333` level at
`y = 0.29`, `z = 3.8`, with a hip, an oblique verge and wall valleys of
13.55 m that are gone at `d = 0.2951` (`Eave 24.79510`); by hand the
eaves are about `24.79`. With the back's overhang 1.0 the same level
eave is 0.18 m at `d = 0.49` and 0.20 m at `d = 0.5`, gone at `0.5001`
(eaves 25.20 to 25.0001). Which plane is the roof over that strip is not
derived by hand yet.

The line of a wall that stands back runs on past the wall's end as far as
the next eave line. Round an outside corner that turns little (the sides
of a bay) it can cut a short wall there off: that wall has its side in the
eave outline and none in the roof below the overhangs. It comes into that
roof the same way, where the corner of the planes beside it reaches its
line; if it never does, it has no part below the overhangs. Open: what
such a roof must be is not derived by hand yet (11 of 40,000 random
roofs); the test only holds that it is not refused.

Several walls in one line that the overhangs beside them pass together
wait the same way, each between the walls that have a side and those of
the run that came in before it: the overhang that passes a wall is at
least as long as all of the run from its end to that wall's far end. Of several
walls waiting between the same two edges, one whose line the corner of
the two has reached comes in before one whose line the corner has
passed (a wall five metres away does not come in at a notch whose side
waits there), then of a run the one furthest from the overhang that
passes them, then the one whose line is nearest. Walls of a run that
are one plane are one edge, which comes in as the first of them,
whichever of them the outline names first: a notch's side in three walls
0.25 m from the corner comes in before the side of a step 4.25 m away
that waits between the same two planes, however the outline is
numbered. So the roof does not depend on the wall the outline starts at
(`MODEL-012`). Only an overhang round an
inside corner passes the run: the wall round an outside corner at its
other end moves away from the run's line, however long its overhang. A
run between two eave lines that are one line (a wing's side wall whose
overhang passes the run exactly, its eave line on the line of the house
wall beyond the run) has no corner to reach its line: the two planes part
from one line, and the upright step between them (`MODEL-008`) stands on
the line of the run's first wall, the one furthest from the overhang that
passes it. That wall comes in as the step: below its eave the step is its
face, above it its plane goes on from its wall line, as the roof without
overhangs has it. The walls of the run whose lines it has reached by then
lie in its face and do not come in. Before, the step stayed upright to
the top and the plane of the house wall went on over the wing. Only the
walls of that run come in with it: a second run passed exactly in the
same line elsewhere waits and comes in by itself (a wing `[0.5, 5.5] x
[8, 9]` on a house `[0, 6] x [0, 8]` with such a run at each end: hips
`17·√3`, valleys `5·√3`; before, every waiting wall of that plane was
dropped and they were `14.75·√3` and `2.75·√3`). Open: the step is also
taken where the run is not passed exactly (a 12-wall roof of the review,
repro 4702: ridge 2.5, by hand 3.0). Holding it to a waiting wall whose
step edge stands, or whose overhang is gone, turned 80 right plate roofs
refused and 33 wrong; holding it to a waiting wall that is at its wall
line turned 3 of 3,000 refused and 1 wrong (plate mode 1, seed 1, cases
2, 159, 1196, 1432). Open: where a bay's eave line falls on the eave line
of a house wall beside it, a wall of the bay squeezed to a point side
keeps that side as drawn and not mirrored, and mirrored it waits, never
comes in and the roof falls back to one without it (plate seed 3, mode 0,
case 1085: 97.6656 m² as drawn, 0.8 under, 96.5342 m² mirrored, neither
with the hip `(8.5, 1, 6)-(7, 2.5, 7.5)` of the roof without overhangs).
Accepting a woken wall of the same plane for the waiting one did not
change it.

A wall in the line of one that stands back, right beside it, stands back
with it in two more cases, both because the wall between has no side in
the eave outline otherwise. One: its own eave is lower and its overhang
is longer than that wall, so the overhang passes the whole wall. Two:
a lower eave meets that wall itself at an inside corner at its other end,
with an overhang longer than the wall and an eave below this wall's by
more than `DRAWN_EPS`, so the lower roof runs on past the wall and under
this wall's overhang too. The wall it meets may be one without an
overhang: it stands on its wall line, and the lower roof runs past it all
the same, on under this wall's overhang. In front of a wall drawn without
an overhang there is no roof but a lower roof's own overhang: this wall's
overhang ends square at the end of its wall, where the wall without an
overhang in its line begins, in a verge above the lower roof, and the
lower roof runs on under it to the wall; the wall without an overhang
keeps its eave on its wall line above the lower roof (a bay's south eave
past a stretch of the house wall without overhang, under the overhang of
the stretch beyond: that overhang ends at the stretch's end, plan 38.25,
eaves 25; before, its plane was carried on in front of the stretch
without overhang to its valley with the bay's south plane, plan 38.625,
eaves 24.5; the bay's east plane is not over the low side). Only the stretch in
front of the wall without an overhang is left out of the strip: beyond
that wall's far end the strip goes on as before, so a bay there keeps its
roof within the walls (its ridge 0.5 long, not 0.25: plate seed 3, mode
4, case 3725). The
pieces of one plane that lie side by side are one face. Within the walls
a lower roof under a higher overhang has two covers, the lower roof and
the overhang over it; that is right. What is wrong is a plane carried,
within the walls, into the strip of another eave wall of that height.
Open: no rule for that strip is in force. Taken all along the wall's
line, the strip takes out of 133 wrong plate roofs (seeds 1, 3, 9) the
plane that did not belong there, for example a house `[0, 8] x [0, 8]`
with a wing `[7, 7.5] x [8, 8.5]` (45 degrees, eaves at `6 - overhang`;
overhangs from `(0, 0)` anticlockwise 0.3, 0.3, 0.8, 0.5, 0, 0, 1.5,
0.8, 1.5), where the wing's east plane runs on over the strip of the
house wall `x` 7.5 to 7.75 to `(7, 8, 6.5)` and the wing's ridge is 0.25
long instead of 0.5 (plate seed 3, mode 0, case 2056); but it also takes
out the plane of a bay's front past the end of the bay's higher side
wall, where DACAD keeps it (R1_0077, R1_0155, R1_0179, R1_0368, R2_0813,
R2_0900), and a strip bounded by the wall and run on only past a
neighbour without overhang keeps neither. Open: the general rule for
passed walls. Inside the walls every eave wall would stand on its wall
line with its plane at `e + v·tan q` there, outside them each wall's own
plane would run over its drawn overhang, with `MODEL-002`'s closure and
the strip cut as above. Tried as it stands (every eave wall with an
overhang standing back, every strip ended at its wall's ends inside or in
line), on 1,500 plate roofs (seed 3, mode 0; 26 of them wrong before) it
turned 22 wrong roofs right but 68 right ones refused ("the overhang
...", not covered) and 10 right ones wrong, so it is not in force; the
refusals come from strips that then no sweep covers. The same strip
problem is why a strip ended for its whole band (not only in front of the
wall without an overhang) put 31 more wrong plate roofs right in the
gate of 54,000 but one right one wrong (the bay of plate seed 3, mode 4,
case 3725). Open: a wall without an
overhang that a lower eave meets passes standing back on only to the
wall beside it the lower roof runs to, and not where a wall in that
wall's line with its definition stands back already (plate seed 3, mode
0, case 3613: a west wing, walls `(0, 5.75)-(0, 5.5)` and
`(0, 1.5)-(0, 0)`, both 0.01 overhang, one plane edge across the wing;
standing back together they put the house's north plane over the wing);
what the roof is when both should stand back is not derived by hand. The
rule is live: a house `[0, 8] x [0, 6]` with a west wing
`[-1.2, 0] x [2.2, 5.4]` (45 degrees, eaves at `6 - overhang`; overhangs
from `(0, 0)` anticlockwise 0, 0, 0, 0, 0.02 on `(0, 5.7)-(0, 5.4)`, 0.4,
0, 1.4 on the wing's south wall, 0, 0.02 on `(0, 1.2)-(0, 0)`) is
76.3902 m² with nothing under an overhang with it and 76.4295 m², 0.0278
under, without it, in every pose. By the rule for a wall drawn without an
overhang (above) neither is right: the strip of `(0, 1.2)-(0, 0)` ends at
`y = 1.2` in a verge over the wing's south overhang (0.008 under it), the
strip of `(0, 5.7)-(0, 5.4)` is there over the wing's north overhang (in
neither result), so plan `51.84 + 0.48 + 0.0058 + 1.68 + 0.024 = 54.0298`,
area `54.0298·√2 = 76.4093`, 0.0138 under. The kernel instead carries the
south strip on to `y = 2.18` in front of `(0, 2.2)-(0, 1.2)`, which has no
overhang, because both walls stand back (the strips of walls that stand
back come from the sweep, not from the bounded strip); this belongs to
the general rule for passed walls (open, above). A wall that stands back for either reason, and
one that stands back with it as one eave, does not carry that on across a
wing. Like the wall beyond a wing, these two
hold only on a roof that then comes out: a roof that would be refused
with them is calculated without them, and without the wall beyond a wing
if it is refused again. A wall that waits is passed by an eave that
stands on its eave line in that sweep, whether or not it stands back in
another. Open: two roofs in 36,000 random ones that were right are wrong
with these rules (a wing whose side wall's eave line lies 1 cm from the
house's; a bay beside a wall 0.5 m long with overhangs of 1.5 and 2.5 m),
and of the roofs refused before about one in sixteen of those now
calculated is wrong.

A wall without length that waits this way (`MODEL-021`) and comes in where
the roof cannot be put together afterwards is refused by name ("the
overhang of a higher eave ends above a lower roof"): before, such a roof
was given without that wall's plane.

A wall with an overhang that a lower eave runs into and whose own eave is
so high that the roof closes below it carries no plane: the lower roof
has run along the whole of it before its plane would start. Its overhang
would be the lower end of a plane that is not there, so the roof is the
roof of that wall without its overhang: it stands on its wall line, the
planes that pass over it end there in a verge and the lower roof beside it
ends on its face. The eave outline has no strip for it; where the
overhangs of the walls beside it close the recess it is the back of, the
recess is roofed over as `MODEL-002` has it. `Roof::without_overhang`
names such walls. A recess counts as closed where the walls beside its
back face each other no further apart than their overhangs together and
each is at least as long as the back's eave line moves before theirs
meet (its overhang times their distance over their overhangs together).
Refused by name ("the overhang of a higher eave has no plane") stays a
wall that comes to carry a plane after all once its overhang is left
out, and one that carries none while the roof along it is not below its
plane's start (or no face lies along it) and its recess is not closed.
Before, every such roof was refused. Open: no closed form is known for a
roof that stays refused, so that refusal is held by random plate roofs
only (about 45 % of them stay refused). None of 36,000 plate roofs
(seeds 1, 3 and 9 of the plate generator) depends on the wall the
outline starts at (`MODEL-012`; the 37 that did until 2026-12-17 had
waiting walls come in at the wrong one of two corners or in the wrong
order, `MODEL-021` and the run above). Open: a run of three in one line
between two bays, passed round inside corners at both ends (outline
`(0, 0), (0, -0.5), (1, -0.5), (1, 0), (1.25, 0), (1.5, 0), (1.75, 0),
(1.75, -0.5), (2.75, -0.5), (2.75, 0), (6, 0), (6, 4), (0, 4)`, 45
degrees, eaves at `6 - overhang`, overhangs 0.5, 0, 2.5, 2.5, 1.5, 2.5,
0, 0, 0, 2.5, 0.8, 0.5, 0.8), gives one of three roofs by start wall and
hand (ridge 1.75 or 2.5), none of them the roof without overhangs that
the walls carry (ridge 3, valleys `1.5·√3` above the walls); and a run of
three in one line whose middle wall has another overhang but the same
plane as the two beside it (outline `(0, 0), (0.2, 0), (0.4, 0), (0.6,
0), (0.6, -0.5), (1.6, -0.5), (1.6, 0), (6, 0), (6, 4), (0, 4)`,
overhangs 2.5, 0.8, 2.5, 0.8, 0, 0, 0.5, 0.5, 2.5, 0) is refused as
drawn and from every start mirrored: the middle wall never comes in,
though its plane is the one the two beside it bring (math review
own-core-34). DACAD lets the plane
of such a wall start in mid-roof, on the extension of its wall line,
wherever it is below the planes there (captures R2_0236, R2_0850); no
wall is under that plane and the own core does not follow it.

Open, by mechanism: of the 54,000 plate roofs (modes 0, 1 and 4, seeds
1, 3 and 9, 6,000 each) 39,666 have a notch, bay or wing; 34,344 of
them are right, 1,763 wrong and 3,559 refused (2026-12-19). Every plate
has its eaves at `6 - overhang` and 45 degrees, so every plane is at 6
on its wall line and the roof inside the walls is the roof of the walls
without their overhangs; that is the plate oracle. Each wrong or refused
roof was put in the first class below whose trace (an instrumented copy
of the kernel, not kept) fits it. The example is the one with fewest
walls; outlines run anticlockwise, overhangs follow the walls from the
first point. The lines given are those of the walls' roof, derived by
hand as a wavefront from the walls (heights above ground):

| Mechanism | Wrong | Refused | Smallest example (mode/seed/case) | The walls' roof by hand |
|---|---:|---:|---|---|
| A wall taken without its overhang (the roof closes below its eave in its sweep) still carries a plane ("the overhang of a higher eave has no plane") | 0 | 1,388 | 4/1/1557: `(0,0) (8,0) (8,6) (0,6) (0,4) (-1,4) (-1,3.5) (0,3.5)`, overhangs 0.5, 0.4, 0, 1, 3, 0, 0, 1.5 | ridge `(3,3)-(5,3)` at 9; wing ridge `(-0.75,3.75)-(0.25,3.75)` at 6.25 (1.0 long), valleys from `(0,3.5)` and `(0,4)` to `(0.25,3.75)` |
| An overhang reaches exactly to a facing eave line or to the building: `MODEL-002`'s closure decides (judged below) | 90 | 491 | 1/3/1412: `(0,0) (3,0) (6,0) (6,8) (5.5,8) (5.5,7.6) (5,7.6) (5,8) (0,8)`, overhangs 0, 1.5, 2.5, 2.5, 0.5, 2.5, 0, 0.3, 0.5 | the east side's eave line meets the west side's wall line `x = 5` as the back's eave (at `y = 10.1`) has passed the west main wall's (8.3) but not the east one's (10.5); with the eaves of `MODEL-017` under the notch not derived |
| An overhang would lie below the roof under it ("ENDS", refused as outside the model, below) | 0 | 1,006 | 4/3/1396: `(0,0) (10,0) (10,6) (0,6) (0,4) (-0.25,4) (-0.25,2) (0,2)`, overhangs 1.5, 3, 0, 2, 2.25, 0.25, 0.75, 3 | ridge `(3,3)-(7,3)` at 9; bay ridge `(0.75,3)-(1,3)` at 7 (0.25 long), hips from `(-0.25,2)`, `(-0.25,4)` and valleys from `(0,2)`, `(0,4)` to its ends |
| A wall taken without its overhang carries no plane, but its recess is not closed and the roof along it is not below its plane's start | 0 | 553 | 1/1/351: `(0,0) (10,0) (10,8) (9,8) (9,8.4) (8,8.4) (8,8) (7,8) (0,8)`, overhangs 2.5, 1.5, 0.8, 0.01, 0, 2.5, 0.5, 2.5, 1.5 | ridge `(4,4)-(6,4)` at 10; bay ridge `(8.5,7.5)-(8.5,7.9)` at 6.5 (0.4 long) |
| A wall without a side in the eave outline is not put to wait (passed by an overhang that is not beside it, or by a run not in one line) | 494 | 51 | 1/1/5494: `(0,0) (0.25,0) (0.5,0) (0.5,-0.25) (1,-0.25) (1,0) (6,0) (6,8) (0,8)`, overhangs 2.5, 0, 1.5, 0.3, 1.5, 0.01, 0.5, 1.5, 1.5 | ridge `(3,3)-(3,5)` at 9; bay ridge `(0.75,0)-(0.75,0.25)` at 6.25 |
| A piece of an overhang's sweep is taken inside the walls, in the strip of a wall that stands back | 324 | 9 | 4/1/697: `(0,0) (0.5,0) (0.5,-1.5) (2.5,-1.5) (2.5,0) (6,0) (6,8) (0,8)`, overhangs 2, 1, 1.5, 1, 0.4, 0, 0.25, 0 | ridge `(3,3)-(3,5)` at 9; bay ridge `(1.5,-0.5)-(1.5,1)` at 7 (1.5 long; ridges 3.5 in all, the kernel gives 3.35) |
| A passed wall that stands back waits and never comes in (refused) | 0 | 123 | 0/3/4364: `(0,0) (0.25,0) (0.5,0) (0.5,-3) (2.5,-3) (2.5,0) (8,0) (8,6) (0,6)`, overhangs 1.5, 0.5, 0.8, 1.5, 0, 1.5, 0.8, 0.5, 0.01 | ridge `(3,3)-(5,3)` at 9; bay ridge `(1.5,-2)-(1.5,1)` at 7 |
| A wall with a side in the eave outline loses it to the overhangs before its plane is over its wall line | 12 | 71 | 1/9/2905: `(0,0) (8,0) (8,0.5) (9,0.5) (9,3.5) (8,3.5) (8,4.5) (8,6) (0,6)`, overhangs 0.5, 1.5, 1.5, 0, 1.5, 0.8, 0, 0.01, 0 | ridge `(3,3)-(5,3)` at 9; bay ridge `(6.5,2)-(7.5,2)` at 7.5 |
| A passed wall waits and never comes in, and the roof is built without it | 31 | 48 | 0/3/1466: `(0,0) (10,0) (10,0.25) (10,0.5) (13,0.5) (13,2.5) (10,2.5) (10,6) (0,6)`, overhangs 0, 1.5, 0, 0.5, 1.5, 1.5, 0.5, 0.01, 0.5 | ridge `(3,3)-(7,3)` at 9; wing ridge `(9,1.5)-(12,1.5)` at 7 (the kernel's ridges come to 7.25 in all) |
| The roof below the overhangs is right at the walls' height, but its lines are put together wrong | 3 | 0 | 1/9/5121: `(0,0) (0.25,0) (0.5,0) (0.5,-1) (1.5,-1) (1.5,0) (2.5,0) (8,0) (8,2) (8.75,2) (8.75,5) (8,5) (8,6) (7,6) (0,6)`, overhangs 0.5, 0.01, 0.5, 0.01, 0.5, 2.5, 0.01, 0.5, 2.5, 1.5, 0.8, 2.5, 0.5, 0.5, 0 | ridges `(3,3)-(5,3)` at 9, `(1,-0.5)-(1,0.5)` at 6.5, `(6.5,3.5)-(7.25,3.5)` at 7.5 (3.75 in all; the kernel gives 4) |
| Other refusal of a wall taken without its overhang | 0 | 1 | 4/1/2040 (18 walls) | not derived |

The first three classes are refusals that a closure or a wall taken
without its overhang leads to, the next five the general rule for passed
walls (above). Tried on 2026-12-19 and not in force: a band whose pieces
run past the ends of its own eave walls keeps there, inside the walls,
only its own plane (and a plane beside it parallel to its own), and gives
the rest up. On the plates it put 327 wrong roofs right, none right
wrong or refused, one refused wrong (mode 0, seed 3, case 1916, 17 walls);
but it changed 6,125 of the 30,000 mixed roofs (area down in 4,691, up in
494), gave 81 more of them a spike in the outline, and gave 11 captured
DACAD roofs other lines (R1_0077, R1_0155, R1_0179, R1_0368, R1_0402,
R1_0543, R2_0170, R2_0467, R2_0813, R2_0900, R2_0989), among them the
plane of a bay's front past the end of the bay's higher side wall, which
DACAD keeps (above).

Decided 2026-12-19 for the class of an overhang that reaches exactly to a
facing eave line or to the building: within `DRAWN_EPS` it meets it
(`MODEL-002`), and the plate oracle does not apply. Such a plate is
judged by the roof of its outline with the closed recess filled (its
mouth bridged in line), the walls' roof that the closure gives where
every plane is at 6 on its wall line; where the eave of the recess's
back reaches out past the nearer main eave line before its sides meet,
the sides vanish and the back's overhang stays out, and the plate is
judged by the walls' roof as before. So judged, of the 1,427 such open
plates 846 are right (642 closed, 204 with the back out first), 93 wrong
(74 neither roof, 19 the walls' roof where the closed one is wanted)
and 488 refused; before, by the plate oracle alone, 720 were counted
wrong and 219 right. Of all 39,666 open plates that makes 34,971 right,
1,136 wrong and 3,559 refused. The smallest right ones, 1/3/2907 and
1/9/2406, are derived by hand in the oracle named in `MODEL-002`, with
the overhang drawn 3 mm short, on and 3 mm past the facing wall: before
2026-12-19 a notch whose sides' overhangs fell 3 mm short stayed open
(ridges 2.75 instead of 2 in the first). The wrong ones are not local
to the closure: in 1/3/1412 the back's eave passes one main eave line
and not the other, and the eaves under the overhangs (above) decide.

A finished roof is bounded by its walls' own planes over their wall
lines: just inside an eave wall's wall line, wherever its eave line is a
side of the eave outline, no face is above that wall's own plane (its
plane at `e + v·tan q` there) by more than `DRAWN_EPS`, but the wall's own
overhang over its own strip (along it as far as the overhangs of the
walls beside it). Every plane is swept in from its eave line, so the
first plane to reach a point of a wall's line is at most that wall's
own. The bound is not asked within `DRAWN_EPS` of a wall's ends, at a
point that two faces lie over (an overhang over a lower roof: roof
twice), at a point on the edge of a face, of a wall that a parallel plane
of another pitch takes over (`MODEL-008`), of a wall with priority or a
lean, of a wall without a face of its own (closed in front, passed, or
taken without its overhang), nor of the back of a recess the overhangs
close and its sides (`MODEL-002`). A roof that breaks it is refused by
name ("the roof is above a wall's own plane over its wall line"); it
holds for any pitches and eave heights. Measured 2026-12-19 on the plate
roofs it refuses 182 of the 1,136 wrong ones (by mechanism: 71 of 83 that
lose a side before the plane is over the wall line, 48 of 79 whose passed
wall never comes in, 51 of 545 not put to wait, 9 of 333 with a piece of
an overhang's sweep in the strip of a wall that stands back, 3 of 93 of
an overhang that reaches exactly) and one counted right by the plate
oracle that is wrong: plate 4/1/4559, where the front of a bay `[0.5, 1]
x [-0.25, 0]` lies at 6.25 on the house wall `(0, 0)-(0.5, 0)` just west
of the bay, where the walls' roof is at 6 along every wall line; of the
30,000 mixed roofs it refuses 73, among them 2/22/1363, whose west plane
rises to 14.4 m over a north wall whose plane is at 8.33 on its line. No
captured roof and no oracle of the repository is refused by it. Tried
first without the exceptions for two faces, for a face's edge, for a
wall's ends and for a closed recess, it refused oracles of the
repository (the notch whose back's overhang lies over the low side 1 cm
above it; skyline roofs under overhangs, in turned poses only). A wall's
faces are those labelled with its plane's label (walls in one line with
one profile carry one plane, labelled with the first of them): asked by
the wall's own number, the bound depended on the wall drawn first and
made 11 more of 30,000 roofs depend on their pose; a plane taken over
within `DRAWN_EPS` is no breach up to `DRAWN_EPS` plus `SURFACE_EPS`,
which made 2 more depend on a turn.

Refused by name, as outside the model for now: an overhang that would lie
below the roof under it and a roof put together that fails that check.

- Status: enforced
- Kind: closed-form
- Source: Fable decision 2026-12-14 (Jakub: the own core is to replace the port in full; tested on every roof at hand); geometry of two planes and a wall, derived in the tests named below; DACAD cases C45, C57, C58, C74, C75 give the same lines and area
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_cut_off_below_the_overhangs_that_never_comes_in_does_not_refuse_the_roof`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_lower_roof_runs_under_the_overhang_of_a_higher_eave`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::the_valley_of_a_higher_eave_starts_under_its_overhang`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wing_runs_under_the_verge_of_the_gable_it_meets`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_higher_eave_between_an_inside_and_an_outside_corner`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::eaves_at_one_height_do_not_run_under_each_other`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_lower_roof_runs_under_the_verge_at_a_step_in_the_eaves`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_without_length_at_a_step_in_the_eaves_stands_back`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::the_cheek_beyond_a_gable_stays_on_its_wall_line`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::two_gables_in_line_with_eaves_at_two_heights_share_one_verge`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_gable_without_length_keeps_the_verge_of_the_higher_eave_beside_it`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_in_line_with_a_gable_that_stands_back_stands_back_with_it`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_that_stands_back_with_its_neighbour_is_not_refused_for_having_no_plane`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_plane_passes_over_a_higher_wall_beside_it`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::an_overhang_stays_inside_the_eave_outline`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_shorter_than_the_overhang_of_a_lower_eave_beside_it_comes_into_the_roof`
- Oracle: `crates/tectora-roof/tests/invariance.rs::a_wall_without_a_side_in_the_eave_outline_from_every_corner`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_passed_by_a_lower_overhang_comes_in_as_the_cheek_the_lower_roof_ends_on`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_deep_overhang_out_of_a_notch_runs_between_two_higher_eaves`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_notch_drawn_millimetres_askew_keeps_its_deep_overhang`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::an_overhang_out_of_a_shallow_notch_goes_on_to_its_own_wall`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_hipped_wing_that_reaches_the_higher_wall_before_it_closes_ends_on_it`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_hipped_wing_ends_on_a_higher_wall_without_an_overhang`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_side_wall_under_the_overhang_beside_it_has_no_plane_below_it_either`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_low_side_closed_by_the_overhang_of_the_back_keeps_its_plane_under_it`
- Oracle: `crates/tectora-roof/tests/invariance.rs::a_low_side_closed_by_the_overhang_of_the_back_from_every_corner`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::the_plane_beyond_a_notch_above_the_backs_ends_at_its_hip_with_the_low_side`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::the_backs_plane_over_a_low_side_keeps_its_pitch_break`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_broken_back_one_plane_as_drawn_with_the_wall_beside_it_keeps_its_break`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_back_as_drawn_one_plane_with_the_wall_beside_it_draws_no_line_between`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_lower_eave_past_a_wall_without_overhang_runs_under_the_overhang_beyond`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::the_backs_plane_over_a_low_side_ends_in_a_verge_however_high_it_hangs`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_run_passed_exactly_between_eave_lines_in_one_line_comes_in_on_its_wall_line`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::walls_waiting_between_the_same_planes_come_in_nearest_first`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_plane_beside_an_overhang_is_that_of_a_wall_beside_it_not_one_far_off`
- Oracle: `crates/tectora-roof/tests/invariance.rs::waiting_walls_give_the_same_lines_from_every_start`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_plane_goes_on_beside_a_single_wall_that_stands_back`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::walls_in_line_of_which_one_stands_back_give_one_roof_from_every_wall`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_house_wall_goes_on_above_a_bay_whatever_the_overhangs_of_its_pieces`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_does_not_stand_back_across_a_wing_as_high_as_itself`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_shorter_than_the_overhang_beside_it_comes_into_the_roof`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_passed_by_an_eave_at_its_own_height_comes_into_the_roof`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::walls_side_by_side_in_one_line_do_not_stand_back_for_each_other`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_passed_wall_in_line_with_another_that_stands_back_comes_into_the_roof`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::an_overhang_past_the_whole_wall_that_stands_back_beside_it_stands_back_too`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::walls_in_one_line_that_overhangs_pass_together_all_come_into_the_roof`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_stands_back_for_a_short_wall_beside_it_only_where_the_roof_needs_it`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_stands_back_for_the_short_wall_beside_it_whatever_meets_that_wall`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_wall_that_waits_is_passed_by_a_wall_that_stands_back_elsewhere`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::walls_of_one_line_come_in_alike_from_every_start`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_run_passed_round_an_inside_corner_comes_in_alike_from_every_start`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_roof_above_a_walls_own_plane_over_its_wall_line_is_refused`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_roof_above_a_walls_own_plane_is_found_whichever_wall_labels_the_plane`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::an_overhang_whose_eave_is_above_the_roof_is_left_out`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_short_wall_whose_eave_the_roof_closes_below_has_no_overhang`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_recess_closed_by_its_sides_overhangs_is_roofed_over_whatever_its_depth`
- Oracle: `crates/tectora-roof/tests/invariance.rs::right_angled_outlines_with_overhangs_above_lower_roofs`
- Oracle: `crates/tectora-roof/tests/points.rs::an_eave_millimetres_below_another_is_no_lower_roof_under_its_overhang`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::own_core_differs_from_dacad_only_where_listed`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_wing_plane_millimetres_under_the_house_overhang_is_one_plane_with_it`

### MODEL-018 Several buildings are one roof

Every building is a solid: its walls, filled up to its roof. Its overhangs
are surface only, also the overhang of a higher eave over a lower roof of
the same building (`MODEL-017`): there the solid ends at the lower roof. Each building's roof is the roof it has alone
(`MODEL-001` to `MODEL-017`), and of it there stays:

- A point of a roof stays unless it lies inside the solid of another
  building: inside that building's walls and below its roof.
- A roof that runs under the overhang of another roof stays, as far as the
  other building's wall (`MODEL-017`). Only where two overhangs from eaves
  at one height cross each other (over the plan they share each is the
  higher one somewhere) does each end on the other: they meet in a valley
  from the corner of their eaves, the way they do on one building, and in a
  gutter where they meet level. Overhangs from eaves at two heights cut
  nothing: each runs on under the other as far as that building's wall,
  and its eave is counted there (DACAD's sample 3D_TIE: a turret's roof
  under the verge overhang of the house beside it).
- Where faces of two buildings are one plane as drawn, the common part is
  counted once: with the building whose face lies within the other's in
  plan (a box drawn in the house's own roof plane keeps its face, and the
  house's face is what lies around it), and where neither lies within the
  other (or each does: the same face twice), with the building that comes
  first. No line runs between them. A line both have is counted once, with
  the building that comes first. Two parallel
  faces no more than `DRAWN_EPS` apart, measured square to them, are one
  surface as drawn (`MODEL-021`: an eave height typed to the centimetre),
  and a line of one building that lies that close to such a surface with
  the surface on both sides of it is no line. Lines of two buildings are
  one line only where they lie on each other, or where two of them that
  are no edges of a roof run side by side, no more than `DRAWN_EPS` apart
  in space, over more than `DRAWN_EPS` (one roof meets the other within
  that of the other building's wall; two lines that cross within that
  stretch, or meet at an end of it, or beyond it where each line goes on
  in pieces, run apart from there and are no such pair): the strip between them is narrower
  than drawn and is not built, and of the two the line of the kind named
  first in `MODEL-010` stays (a gutter, not the rear abutment 1.7 mm
  beside it). What is drawn farther apart is built as drawn. A face is one surface with
  an earlier building's only where that building's face is counted, so
  that no plan is left without a roof; a face that lies within a later
  building's is cut by the whole of that face. Open: where three buildings give
  one plane step by step, each within the tolerance of the next and the
  first and last not, the area is right but which of them is counted
  where, and so which of their lines are left, depends on their order.

The lines follow from what stays. Where a roof ends on another roof the line
is a valley; level, with both planes rising away from it, a gutter (`S`),
and with one plane going on at another pitch a break. Where a roof ends on
another building's wall the line is a wall abutment: `WS` on a slope, level
at the top of the plane `WV`, level at its bottom `WH`. So is an eave that
lies on the wall of another building where that building stands above it
(just outside the eave is inside its walls, under a roof that is more
than `DRAWN_EPS` above the eave on the eave's own line): a rear abutment, no eave. DACAD books an
eave there. Two eaves of two
buildings on one line, facing each other, are one gutter. An eave that
lies on the roof of another building, no more than `DRAWN_EPS` above it
and level along it, where that roof rises away from it is a gutter too: a roof drawn to the
centimetre to end on another one (DACAD's sample TRAING07, 3 mm above);
over a roof that goes on down from it, or farther above it, it stays an
eave. A line of a roof
stays where it is not inside another solid (a line on the wall or on the
roof of another solid lies on it, not in it) and where the joined roof does
not go on in one plane on both of its sides with no other plane ending on
it: a house cut in two has no line on the cut. A line with no roof left
beside it is gone. Of two lines of two buildings that lie on each other one stays:
the edge of a roof on a line within another roof is that line, otherwise
the line of the kind named first in `MODEL-010`.

The buildings may be given in any order: only what two roofs share is
reported with the first of them.

Open: a random probe of two to four overlapping L- and T-shaped buildings
with roofs of `MODEL-017` (2026-12-14, 9600 sets) still finds about seven
sets whose wall abutments or valleys depend on the order, all with three
buildings on each other or one building standing inside another; and two
hip roofs wall to wall with overhangs report the line over the shared wall
as `WH` where without overhangs it is a gutter. Both are to be settled
before the join is switched on (`MODEL-016`).

Against DACAD's join on 350 captured sets of two and three buildings
(2026-12-15) the survey `own_core_on_roofs_outside_the_repository` counts
by kind what differs and is decided here: lines where the roofs of two
buildings lie over each other, under the overhang of one and under the
overhang or within the walls of the other (DACAD lets both overhangs run on
to the other's wall and counts both, and draws on a line that lies below
the other roof); a level line on another building's wall, which DACAD books as
a gutter, a rear abutment, an eave or not at all and the own core as the
rear abutment it is; a line DACAD draws without a code and so counts
nowhere; a line it draws on through a chimney (`MODEL-019`); an eave it
draws out of level through a point its join moved, compared within what it
is out of level by; and the sets where DACAD's join leaves an oblique verge
inside the roof, on a line the own core has between two faces or from one
of its lines to another, which is no closed roof to compare with. Also an
eave up to a centimetre above another building's roof, which DACAD's merge
in height makes a gutter and the own core only within `DRAWN_EPS`. The
area is compared with a roof window taken off whole, as DACAD does
(`MODEL-019`). Ten more are listed one by one, each with the hand
calculation or the decision behind it. None of the 350 is open.

Faces of two buildings that are one plane as drawn and lie side by side
no more than `DRAWN_EPS` apart in plan are one surface too: the edge
between them is no line of the roof, as far along it as an edge of the other
face runs along it (turning from it by no more than 1 in 2) within that
distance, measured square to the edge asked. A face that only meets the
edge's end round a corner is not beside it (sample 3314_A: a canopy that goes on
as the second building's lean-to, the two drawn up to 3 mm apart; DACAD
books a verge there).

This is what DACAD's join of several roofs builds (cases C46 to C56, C60 to
C66), and per building what the port gives where a box lies in the house's
plane: C60 125.32 / 3.92 m², C63 117.49 / 11.75 m², C66 126.30 / 2.94 m²
(a box across the ridge, C64 and C65, lies within no face of the house and
is counted with the house). It differs in one figure: DACAD drops the eave
under a second building that lies in the plane of the first once that
building reaches the ridge (C63 to C65), and keeps it when the building is
shorter (C60, C66); the roof ends at that eave in both.

- Status: enforced
- Kind: closed-form
- Source: plane geometry (the union of solids); Fable decision 2026-12-14; DACAD's results on its own cases as the second opinion; orchestrator decision 2026-12-18 under the owner's delegation (a face within another of one plane is counted with its own building)
- Oracle: `crates/tectora-roof/tests/join.rs::two_hip_roofs_cross_in_four_valleys`
- Oracle: `crates/tectora-roof/tests/join.rs::a_roof_ends_on_the_wall_of_a_higher_building`
- Oracle: `crates/tectora-roof/tests/join.rs::two_eaves_on_one_line_are_one_gutter`
- Oracle: `crates/tectora-roof/tests/join.rs::an_eave_on_the_wall_of_a_higher_building_is_a_rear_abutment`
- Oracle: `crates/tectora-roof/tests/join.rs::a_building_given_twice_is_counted_once`
- Oracle: `crates/tectora-roof/tests/join.rs::a_wing_given_as_a_second_building_is_the_roof_of_the_whole_outline`
- Oracle: `crates/tectora-roof/tests/join.rs::the_pieces_are_the_points_the_definition_keeps`
- Oracle: `crates/tectora-roof/tests/join.rs::a_building_far_from_an_eave_leaves_its_length`
- Oracle: `crates/tectora-roof/tests/join.rs::an_eave_lying_on_another_roof_that_rises_away_from_it_is_a_gutter`
- Oracle: `crates/tectora-roof/tests/join.rs::a_house_cut_in_two_is_the_roof_of_the_whole_house`
- Oracle: `crates/tectora-roof/tests/join.rs::a_building_with_walls_above_its_roof_given_twice_is_counted_once`
- Oracle: `crates/tectora-roof/tests/join.rs::faces_of_one_plane_side_by_side_millimetres_apart_have_no_line_between_them`
- Oracle: `crates/tectora-roof/tests/join.rs::faces_of_one_plane_whose_gap_widens_have_a_line_only_where_they_are_apart`
- Oracle: `crates/tectora-roof/tests/join.rs::the_order_of_the_buildings_does_not_change_the_roof`
- Oracle: `crates/tectora-roof/tests/join.rs::random_buildings_give_the_same_roof_in_any_order`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::own_core_differs_from_dacad_only_where_listed`
- Oracle: `crates/tectora-roof/tests/join.rs::a_plane_given_again_millimetres_above_another_buildings_is_that_plane`
- Oracle: `crates/tectora-roof/tests/join.rs::planes_given_again_step_by_step_leave_no_plan_without_a_roof`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_gutter_millimetres_beside_a_rear_abutment_is_one_line`
- Oracle: `crates/tectora-roof/src/join.rs::lines_that_meet_at_an_end_are_not_side_by_side`
- Oracle: `crates/tectora-roof/tests/join.rs::a_box_in_the_house_plane_is_counted_with_the_box`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::a_box_in_the_house_plane_is_counted_with_the_box_by_the_own_core`
- Oracle: `crates/tectora-core/tests/own_bound.rs::a_comb_of_long_buildings_is_held_in_bounded_memory`
- Oracle: `crates/tectora-roof/src/join.rs::lines_are_paired_as_the_sweep_paired_them`
- Oracle: `crates/tectora-roof/src/join.rs::lines_that_meet_and_run_apart_in_pieces_are_not_side_by_side`
- Oracle: `crates/tectora-roof/src/join.rs::lines_that_cross_where_they_run_beside_each_other_are_not_side_by_side`

### MODEL-019 Chimneys, openings and roof windows

A chimney is an upright solid over its plan outline that stands through
every roof: of the joined roof (`MODEL-018`) there stays what lies outside
it, and a roof line stays outside it. Where a plane ends on a chimney the
line is a wall abutment as on another building's wall: `WS` on a slope,
`WV` level where the plane rises towards the chimney, `WH` level where it
falls towards it. A chimney on a ridge has two `WV` and no `WH`. One that
stands against a ridge, a hip or a valley from one side leaves no such line
along its side: the plane on the other side ends on its wall there (DACAD's
sample TRAING05: `WV` along a chimney whose side is the ridge). Chimneys
that overlap are one. A chimney's height changes nothing. A side of a
chimney or an opening is named as one line in each plane it lies in: level
or sloped as the whole side is in that plane (`MODEL-010`), however the
join cut the face along it, so that a side that rises a few millimetres is
named the same in every pose (`MODEL-012`).

An opening is a hole with the same cut, but its sides are edges of the
roof: the lower edge of the roof above it is an eave, the top of the roof
below it a shed top (`P`), the roof beside it ends in a verge (left or
right as seen from the eave of its plane, `MODEL-010`). An opening whose
side is the ridge leaves the top edge of the other plane there, a shed top.

A roof window cuts nothing and has no lines. It lies on the face that holds
its lower corner at the start of the eave, `width` along the eave and
`height` up the slope, both in the roof plane, and what of that rectangle
lies on the face is taken off the face's area. Where the corner lies on a
line of the roof, the face is the one of those meeting there that holds
most of the window, so the corner a building is drawn from changes nothing
(`MODEL-012`). A window without a size, or of which nothing lies on a
face, is no window: also one that lies inside a chimney or an opening,
which has taken the roof there. DACAD takes the whole
`width x height` off also where the window reaches over a ridge, hip or
valley; on its own cases every window lies on its face and the two agree.

An object without plan area is no input for the roof.

A tower's shaft stands through the roofs as a chimney does: its plan
outline (the tower's own outline as a convex polygon of the same area) is
cut out of the joined roof with a chimney's lines, and a tower beside the
roofs cuts nothing. A tower that has a problem of its own is no input for
the roof. The tower's own roof is not part of the roof core.

What a chimney or opening takes off a face is what of the face lay in it
and in none of the objects before it; it is told per object and deducted
on its face.

Open: a chimney side that lies on a roof line (a chimney built against the
ridge) leaves the line as it was, where one plane now ends on the chimney;
a window across the seam of two buildings joined in one plane is deducted
only on its own building; the joins of a roof with many objects are not
bounded in time beyond the limit on their number.

Every chimney and opening is listed with what it takes off the faces,
of a building or of a dormer it stands on (booked with the building the
dormer stands on), and with the strips of `MODEL-018` it leaves beside a
line of the roof closer than drawn: a strip goes to the objects that took
off its face, by what they took, else to the object near it. So what the
openings list adds up to what the faces lose (`GEO-009`).

This is what DACAD gives on all of its cases with objects (C24 to C28, C32
to C38).

- Status: enforced
- Kind: closed-form
- Source: plane geometry; Fable decision 2026-12-14 (a window is deducted as far as it lies on its face); DACAD's results on its own cases as the second opinion
- Oracle: `crates/tectora-roof/tests/objects.rs::a_chimney_in_a_plane_is_cut_out_with_abutments_all_round`
- Oracle: `crates/tectora-roof/tests/objects.rs::a_chimney_on_the_ridge_has_two_fronts_and_no_rear`
- Oracle: `crates/tectora-roof/tests/objects.rs::a_chimney_on_the_eave_takes_the_eave_it_covers`
- Oracle: `crates/tectora-roof/tests/objects.rs::chimneys_that_overlap_are_one`
- Oracle: `crates/tectora-roof/tests/objects.rs::an_opening_is_cut_out_with_roof_edges_all_round`
- Oracle: `crates/tectora-roof/tests/objects.rs::a_roof_window_takes_what_lies_on_its_face`
- Oracle: `crates/tectora-roof/tests/objects.rs::a_window_with_its_corner_on_a_hip_does_not_depend_on_the_start_corner`
- Oracle: `crates/tectora-roof/tests/objects.rs::a_window_without_a_size_is_no_window`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_window_inside_a_chimney_deducts_nothing`
- Oracle: `crates/tectora-roof/tests/objects.rs::every_block_tells_what_it_took`
- Oracle: `crates/tectora-core/tests/own_cases.rs::objects_of_the_own_core`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_tower_shaft_is_cut_out_of_the_own_core_like_a_chimney`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_tower_with_a_problem_cuts_nothing_out_of_the_roof`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::own_core_differs_from_dacad_only_where_listed`
- Oracle: `crates/tectora-roof/tests/objects.rs::a_chimney_against_the_ridge_leaves_an_abutment_and_no_ridge_along_it`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_chimney_side_is_named_by_the_whole_side_in_every_pose`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_chimney_on_a_dormer_face_is_listed_with_what_it_takes`
- Oracle: `crates/tectora-core/tests/properties.rs::what_the_faces_lose_is_listed`

### MODEL-020 A dormer stands on one plane of the roof

A dormer is given as an open chain of walls: its front and its cheeks (a
wall without length in the chain only gives a cheek its direction). Its
first and last walls run back behind the roof and a gable closes them; the
roof of that outline alone (`MODEL-001` to `MODEL-017`) gives the dormer's
planes. A dormer's roof runs back from its front to the first of two
places: where it comes down to its host plane, and where it leaves the
eave outline of the building it stands on. The second is taken along the
lines of the dormer's run: from every point of its front path (the
straight line from the first cheek's foot to the last's, carried on past
each cheek square to it as far as that cheek's overhang) one line runs
back, its direction changing evenly from the first cheek's to the last's
across the front and the cheek's own beyond it, so that cheeks that are
not parallel need no rule of their own. Along each line the dormer's roof
lies from its front to where the line leaves the eave outline; a line
that enters the outline only behind the front starts there, less the
dormer's own front overhang. What of the dormer's planes lies along those
lines stays (its drawn front overhang with it), and upright gables close
it where it ends on the outline. A line that never passes over the
outline has no roof: a dormer hanging past its building's side has no
roof beside the building, and the roof says so with the finding
`DormerBesideBuilding` on that dormer, its value how wide that part is
along the front (m): a width, a kind of its own, never the height of
`DormerAboveRoof`. A dormer has at most one finding of each kind, with
the largest value. So a dormer that never comes down to its host plane (a
shed dormer at the host's pitch, or valleys that run parallel to the
ridge and never close), or comes down to it only beyond the outline, ends
at the outline. This place is given by the dormer and its building alone:
it does not depend on where the job lies (`MODEL-012`), and what the
dormer adds changes continuously with its pitch, its position and its
turn, also where a corner of its front crosses the eave it runs back to
and where its cheeks are a hair off parallel, while the dormer's front
stays over one host plane. Where every line between
the cheeks runs from the front over the building, the dormer's solid
(below) is closed along the outline; otherwise, or where that outline
gives no roof, by the gable behind everything it keeps, which leaves its
roof as it is. DACAD runs a dormer that comes down beyond the outline on
to where it meets its plane, over the eave into the air (its capture
R2_0243: a shed dormer over the ridge meeting the house's plane 0.24 m
past its rear eave, in a break). A dormer none of whose lines passes
over the outline (it stands wholly beside or beyond its building's eave
outline) is refused by name.
The dormer stands on one plane of the roof, its host: the plane of
the wall it was placed on, else the plane of the roof just behind the
middle of its first wall (`HOST_PROBE`), on a face's border too: of the
faces there the highest, and of two as high (on a ridge, hip or valley)
the one under the front, so that where the job lies decides nothing. That plane counts beyond its face, also past the ridge: there it
still ends the dormer's roof. Where the line in which a dormer face ends
on its host plane lies on the roof of its building (the buildings' faces
without dormers, and the other dormers' faces), it is a valley (or a
break); where it comes off that roof and rises more than `DRAWN_EPS`
above it, past the edge of the host face, that stretch is no valley: an
upright face closes the dormer from it down to that roof, the line is
named by its geometry as the dormer's end at the eave outline is: where it
slopes a verge (OS; OL or OR where it runs along the fall line); where it
is level an eave (T) where the dormer's face rises from it and a shed top
(P) where the face falls to it, and the roof carries
`DormerAboveRoof` on that dormer with the largest height (m). The line is
taken whole, however the join parts it where other lines meet it, and
named once per stretch; the roof under it is the roof beside it on the
side away from the dormer's own face (`SIDE_PROBE`), so a face that ends
on the line counts where it lies on that side and never on the dormer's,
and neither the height nor the name depends on the pose (`MODEL-012`).
Areas and extents stay as they are.
Open: where the middle of a dormer's front crosses a ridge, its host
changes from one plane to the other and what it adds jumps. A shed dormer
2.36 m wide at 20°, its front from x = 4 at y = 5.3 deep into a house
12 × 8.41 m at 15° (eave 4.2 m, overhang 0.3 m, ridge at y = 4.205)
grows 0.235068 m² with the front's middle at y = 4.19 and 0.232483 m² at
y = 4.20 on the south plane, and 0.295518 m² at 4.21 on the north plane.
A rule tried for it (the host plane ends only the dormer's upper end, and
its lower part stands on the real roof face by face) gives
2.36 · (8.71 − Y) · (1/cos 20° − 1/cos 15°) with Y where the dormer's
plane meets the north plane: 0.29631, 0.29591 and 0.29552 m², continuous.
It is not in force: it would stand a level lower edge that lies in the
air on the roof below it, against the eave the rule above gives it, and
it needs a different join of the dormer with its building.

- Of the dormer there is what lies above its host plane, and nothing of it
  inside a building.
- Within its walls, where its roof lies above its host plane, the dormer is
  a solid like a building (`MODEL-018`): the roof under it is gone, on
  every face; the roof under its overhang stays. So does a roof that lies
  under an overhang of its building there (`MODEL-017`), the roof of
  another building too: the dormer stands on that overhang, and what is
  under the overhang is not under the dormer. What stays keeps its faces
  and its lines, and the dormer's footprint is the plan it takes, for one
  building or several.
- Where a dormer plane meets the host plane the line is a valley; level,
  with the roof going on above it at its own pitch, a break (a shed
  dormer). Where the roof ends on the dormer's walls the lines are wall
  abutments: `WS` along the cheeks, `WV` under a front set back from the
  eave. A front on the eave takes that stretch of eave.
- A line of the roof inside the dormer is gone, as inside any solid. DACAD
  keeps it (the house's ridge between the cheeks of C42).

On a host wall with pitch breaks or a half-hip the dormer stands on the
plane of one stretch of that wall's profile: the stretch all of its walls
stand over. A dormer whose walls stand over more than one stretch, or
whose roof runs on beyond the stretch it stands on, would stand on two
planes: it is refused by name, and so is a dormer that stands on no roof
plane.

This is what DACAD gives on its dormer cases (C29 to C31, C39 to C41, C76,
C77), with two figures listed: the ridge inside the dormer of C42, and the
lower edge of a half-hip on a dormer's front, an eave in C76 and C77 and a
break in C78 (an eave here). C71 (a front leaning outward) is refused by
name (`MODEL-023`).

- Status: enforced
- Kind: closed-form
- Source: plane geometry; DACAD's results on its own cases as the second opinion; Fable decision 2026-12-14 (roof lines inside a dormer are gone); orchestrator decision 2026-12-18 (a dormer's roof never runs on behind); orchestrator decision 2026-12-19 (it ends at the first of where it meets its host plane and its building's eave outline; GAP-MATH-002: no roof beside its building, with a finding; GAP-MATH-001: its end above the roof past the host face is a verge with an upright face)
- Oracle: `crates/tectora-roof/tests/dormers.rs::a_gable_dormer_meets_the_roof_in_two_valleys`
- Oracle: `crates/tectora-roof/tests/dormers.rs::a_shed_dormer_meets_the_roof_in_a_break`
- Oracle: `crates/tectora-roof/tests/dormers.rs::a_dormer_on_the_eave_takes_the_eave_under_its_front`
- Oracle: `crates/tectora-roof/tests/dormers.rs::a_dormer_above_the_ridge_ends_on_the_plane_it_stands_on`
- Oracle: `crates/tectora-roof/tests/dormers.rs::a_dormer_on_an_overhang_leaves_the_roof_under_the_overhang`
- Oracle: `crates/tectora-roof/tests/dormers.rs::a_dormer_on_an_overhang_does_not_depend_on_where_the_house_stands`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_dormer_stands_on_the_plane_of_a_host_wall_with_an_overhang`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_dormer_stands_on_one_stretch_of_a_host_wall_with_a_pitch_break`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_parallel_to_its_roof_ends_at_the_host_outline`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_whose_valleys_never_close_ends_at_the_host_outline`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_ends_at_the_host_outline_wherever_the_job_lies`
- Oracle: `crates/tectora-core/tests/own_joined.rs::what_a_dormer_adds_is_continuous_in_its_pitch`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_ends_at_the_host_outline_in_every_pose`
- Oracle: `crates/tectora-core/tests/own_joined.rs::footprints_of_dormers_side_by_side_are_their_plan_in_either_order`
- Oracle: `crates/tectora-core/tests/own_joined.rs::footprints_of_a_dormer_over_an_earlier_one_are_the_plan_it_takes`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_hanging_past_the_side_ends_where_its_other_cheek_leaves_the_outline`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_turned_against_the_eave_ends_on_it_all_along`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_whose_front_corner_crosses_the_eave_it_runs_back_to_changes_continuously`
- Oracle: `crates/tectora-core/tests/own_joined.rs::cheeks_a_hair_off_parallel_end_where_each_line_leaves_the_outline`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_beside_its_building_has_no_roof_there_and_says_so`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_beside_its_building_and_above_the_roof_has_one_finding_of_each_kind`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_end_above_the_roof_past_the_ridge_is_a_verge`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_end_above_the_roof_is_as_high_in_every_pose`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_end_above_the_roof_is_named_as_a_whole_in_every_pose`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_level_dormer_end_above_the_roof_that_its_face_rises_from_is_an_eave`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_level_dormer_end_above_the_roof_that_its_face_falls_to_is_a_shed_top`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_dormer_leaves_a_lower_buildings_roof_under_the_overhang_it_stands_on`
- Oracle: `crates/tectora-core/tests/own_joined.rs::what_the_dormers_take_adds_up_to_what_the_faces_lose`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::own_core_differs_from_dacad_only_where_listed`

### MODEL-021 A wall without length is a plane from a point

A wall may have no length and still say which way it runs. It is the wall
it would be with any length however small: its plane starts from the point,
moved out by its overhang, at its eave height, and rises to the left of
its direction. In the outline its side is a point, and the side stays as
long as it is about to grow between the two sides beside it; a side that
would only shrink is gone at once and its wall carries no plane. Where
nothing moves yet, what happens at the next knot of the three profiles
decides. A wall without length that runs on in the line of the wall before
it with that wall's roof is that wall; one without a direction is no wall.

A wall without length that stands back (`MODEL-017`) beside a lower eave
whose overhang passes its point has no side while the walls move out
alike, and has an eave all the same: its eave line lies outside the corner
of the eave lines beside it, and its plane comes into the roof where that
corner, going up the lower plane, reaches its line. From there its eave
runs to where the lower plane has risen to it (DACAD's sample E009: the
south plane of a wing, given from a point, 1.34 m of eave). Only a wall
whose side the front can have between the two beside it waits: the front
turns from the one to the other by way of it. A plane that rises out of
the building turns the long way round, and its wall carries no plane.

A wall with a length whose side has come down to a point in the eave
outline (`MODEL-002`), because the overhangs beside it are larger by its
length, is such a point too: its plane starts there. Eave walls of 10 cm
at the notched corners of four gables make a cross gable roof this way.

A point that stays is a side of the front however short: the two planes
beside it are not in line across it, even where they are the planes of
walls in one line. A wall that waits to come in between those two planes
(`MODEL-017`) comes in only where they meet, not across such a point
(the sides of a notch whose back's overhang just reaches the mouth, with
the same two planes meeting again elsewhere).

Such walls carry a cross gable (two of them at the ends of a gable wall,
running out of the building and back) and carry a roof plane on down
beside a wing.

Where the faces on the two sides of an upright line are one plane, to
`SEAM_EPS`, the upright face between them has no height: there is no line,
as far as the two lines that would say so lie on each other. Two faces of
one plane that different walls carry stay two faces.

The same holds for a plane without width. Where a plane is given by two
walls, typed to four decimals, the two are apart by less than `SEAM_EPS`,
and a third plane that ended between them would go on as a strip without
width: a valley on one side of it and a hip on the other, on each other.
Where the faces beyond the two lines are one plane, there is no line.

Whether two lines lie on each other, and whether both lie in the faces
beyond, is asked to `DRAWN_EPS`: an eave height typed to the centimetre
puts a plane up to 5 mm beside the one it is meant to be, and a step that
low between two parallel faces is not built. The step is measured between
the two faces, square to them. The two lines of a plane without width lie
farther apart than that, by how flat the plane crosses the faces: they
count as lying on each other up to four times `DRAWN_EPS`. The faces
themselves stay as they are given; only the line goes.

DACAD gives the same on C59 and C72. On C73 the plane from the point lies
0.37 m above the roof beside it, and the lower one ends on that upright
cheek: a wall abutment here, a valley in DACAD (as C18, `MODEL-010`).

A wall without length whose overhang differs from its neighbours' has the
side its eave line cuts off the corner of the two eave lines beside it.
Where its eave line passes that corner closer than `DRAWN_EPS`, on either
side, the three eaves meet in one point as drawn: the plane starts from
that corner, and its overhang is what reaches it. An overhang typed to the
centimetre for a wall that runs askew to its neighbours is such a case;
taken as typed, the plane would be gone where its line lies beyond the
corner, and would have an eave of millimetres where it lies short of it.

In the eave outline such a side stays a point as long as it has not come
to a length of `POINT_EPS` by the time the walls have taken their places;
where two of the three eave lines are all but parallel their crossing is
known far worse than the lines, and the roof must not depend on it
(`MODEL-012`).

Open: a roof with such a wall and, elsewhere, a gable without length in
line with a gable whose overhang differs by millimetres is refused
(`Open`), as it was with the overhang typed exactly.

A wall that says which way it runs and is drawn no longer than a
centimetre is a wall without length at its start (only a wall without
length says a direction, and points are typed to the centimetre, so the
mark and the corner it belongs to can lie 7 mm apart), and the wall after it
starts there (after several such walls in a row, where the first of them
starts): a mark set a few millimetres beside the corner it belongs to
is not a wall of that length running back along its neighbour (samples
HPS01, 2.4 mm, and 3314_A, 5.9 mm; DACAD merges such points up to 2 cm). Open: the
model's check of walls lying on each other and the sweep fallback take
such a mark as a point only under 5 mm (`model::MARKER_SNAP`), so one
that runs 5 to 10 mm straight back along the wall before it is refused
as overlapping walls before it reaches this rule; the shipping path has
no rule for these marks yet.

A wall without length that says no direction is refused by name.

- Status: enforced
- Kind: closed-form
- Source: the limit of a wall whose length goes to nothing (`MODEL-003`); plane geometry; DACAD's results on its own cases as the second opinion
- Oracle: `crates/tectora-roof/tests/points.rs::walls_without_length_carry_a_cross_gable`
- Oracle: `crates/tectora-roof/tests/points.rs::the_start_wall_does_not_change_a_roof_with_walls_without_length`
- Oracle: `crates/tectora-roof/tests/points.rs::a_wall_without_length_starts_its_plane_from_the_corner_of_the_eaves_beside_it`
- Oracle: `crates/tectora-roof/tests/points.rs::an_overhang_typed_to_the_centimetre_still_starts_the_plane_from_the_corner`
- Oracle: `crates/tectora-roof/tests/points.rs::a_plane_from_the_corner_of_two_walls_does_not_depend_on_how_the_house_stands`
- Oracle: `crates/tectora-roof/tests/points.rs::a_plane_from_a_corner_of_lines_all_but_parallel_does_not_depend_on_the_pose`
- Oracle: `crates/tectora-roof/tests/points.rs::a_wall_without_length_in_its_neighbours_line_changes_nothing`
- Oracle: `crates/tectora-roof/tests/points.rs::a_wall_without_length_that_cannot_grow_is_no_plane`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_wall_drawn_millimetres_long_that_says_its_direction_is_a_point`
- Oracle: `crates/tectora-roof/tests/points.rs::a_plane_from_a_point_carries_the_roof_beside_it_on`
- Oracle: `crates/tectora-roof/tests/points.rs::eave_walls_that_end_as_points_carry_a_cross_gable_roof`
- Oracle: `crates/tectora-roof/tests/points.rs::a_plane_without_width_between_two_faces_of_one_plane_is_no_line`
- Oracle: `crates/tectora-roof/tests/points.rs::one_plane_given_by_two_walls_has_no_line_where_it_goes_on`
- Oracle: `crates/tectora-roof/tests/points.rs::one_plane_given_twice_to_the_centimetre_has_no_line_where_it_goes_on`
- Oracle: `crates/tectora-roof/tests/points.rs::a_step_between_two_parallel_faces_is_measured_square_to_them`
- Oracle: `crates/tectora-roof/tests/points.rs::a_plane_from_a_point_above_a_lower_eave_has_its_eave_where_the_lower_plane_has_risen`
- Oracle: `crates/tectora-roof/tests/points.rs::a_higher_plane_from_a_point_that_rises_out_of_the_house_is_no_plane`
- Oracle: `crates/tectora-roof/tests/overhangs.rs::a_waiting_wall_does_not_come_in_across_a_wall_without_length`
- Oracle: `crates/tectora-roof/tests/invariance.rs::waiting_walls_give_the_same_lines_from_every_start`
- Oracle: `crates/tectora-core/tests/dacad_cases.rs::own_core_differs_from_dacad_only_where_listed`

### MODEL-022 A clad gable counts its upright face

A gable that carries the roof material (clad) counts as roof what of it
stands over its eave line, from its own eave height up to the edge of the
roof over that line: also below the eaves beside it where its own eave
height is lower, and out to the eave lines of the walls round its corners.
Where the wall goes on beyond its end as a cheek between two planes (one
plane ends on its line below the other), the face goes on with it, from
the lower plane up.
The area is reported beside the roof area with the gable's material, not
in it; the roof, its faces and its lines are the roof without the
cladding, and chimneys, openings and windows take nothing off a gable.
Of a gable drawn as several walls each wall counts its own stretch from
its own eave height, and only the walls that are clad count.

The port gives the same on a gable that is one triangle (probe of the
tenth review). On a gable of another shape it does not cut the face at the gable's eave
height, and of a gable drawn as two walls it counts both from the lower
eave height; neither follows from what is clad.

Not in the model yet: what of a clad gable stays where another building
or a dormer stands against it. Such a gable is one whose face reaches
into the box round the other building's eave outline or round the dormer;
it is refused by name (`MODEL-015`).

- Status: partial (a clad gable another building or a dormer stands against is refused by name)
- Kind: closed-form
- Source: plane geometry; the port books the same face (`engine/sol_result.rs`, a vertical face with the material flag)
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_clad_gable_counts_its_upright_face`
- Oracle: `crates/tectora-core/tests/own_cases.rs::each_wall_of_a_clad_gable_counts_its_own_stretch`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_clad_gable_reaches_to_the_eave_lines_of_higher_eaves_beside_it`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_clad_gable_goes_on_as_the_cheek_between_two_planes`

### MODEL-023 A wall may lean outward

A pitch over 90° in a wall's profile (a pitch break, a half-hip) moves its
surface back out, by `1 / tan(180° - pitch)` per metre of height. The
surface there is a face that leans outward: like an upright face it is no
roof, has no area in the roof's figures, and its meeting with another
upright or leaning face is no roof line. The plane below ends on it as on
an upright face that rises above it (a break line where it is the same
wall's). A plane that starts above it starts in an eave: it is the bottom
of a plane, and the water drips off there.

The planes above a leaning face lie over the planes below it in plan, so
the faces together cover more than the eave outline; the self-check
(`MODEL-014`) counts the plan area of a leaning face as negative, and the
sum is the eave outline again.

A wall whose first pitch is over 90° is a gable that leans outward from
its eave line (the front of a pointed dormer, a hood over a gable). It has
no plane; the planes beside it go on out with it, past the wall's line, and
end on it in verges that are not square to their eaves (`OS`). Nothing of
its own building lies under it, so it may stand on a roof with dormers
and objects, and a dormer's front may lean (beside a second building it
is refused by name for now: the join takes a building's solid from its
wall outline). A gable in line with it keeps its own profile (`MODEL-007`
shares a half-hip, not a lean): the roof the
dormer stands on ends under such a front as under an upright one (`WV`;
DACAD books none there, cases C71 and ZACH1). A half-hip or a pitch break
above such a lean is refused by name.

Above a plane a surface never comes out past its eave line: a wall whose
profile leans further out than it has come in is refused by name. So is,
for now:

- a wall that leans outward above a plane where another building, a
  dormer, a chimney or an opening lies in plan under the leaning face:
  there the lower and the upper plane of the building lie over each
  other, and the join takes one roof over every point. Clear of the
  leaning faces they stand as on any roof. A roof window on such a roof
  and a dormer whose own wall leans above its plane are refused;
- a wall that leans outward at a height where the roof has parted in two
  or a wall is no longer in it (its plane has closed, another wall in its
  line has taken it over by `MODEL-008`, or it still waits by
  `MODEL-017`): the sweep follows a front that grows only while it is one
  loop with every wall in it, for it sees no meeting of two parts and
  brings no wall back;
- a wall that leans outward and itself stands back behind the overhang of
  its higher eave (`MODEL-017`), or whose lean changes which walls stand
  back, asked of the walls without their lean. Where the walls that lean
  are others than those that stand back, the lower roof runs under the
  overhang as without the lean; of the two planes at a leaning face both
  lie under the overhang, and `Roof::under_overhangs` counts that plan
  once. That holds for the roof below the overhangs; a leaning face that
  lies in the overhang of a higher eave itself is refused by name;

The port gives the same faces, area, hips and break lines on a house whose
walls lean outward above a first plane; it books no eave where the upper
planes start.

- Status: partial (refused by name: a wall that leans out past its eave line above a plane; one that leans outward above a plane with a building, dormer, chimney or opening under the leaning face, on a roof with roof windows, where the roof has parted or a wall has closed, or that itself stands back behind its overhang)
- Kind: closed-form
- Source: Fable decision 2026-12-15 (Jakub 2026-12-14: every function the app had before the own core); plane geometry, derived in the tests named below; the port on the house of the first oracle of `own_cases.rs` (area 117·√2, `G` 22·√3, `c` 32, and `T` 40 where the rule gives 76)
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_wall_that_leans_outward_carries_the_roof_above_it_back_out`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_gable_that_leans_outward_from_its_eave_line_carries_its_planes_out`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_dormer_front_that_leans_outward_carries_the_dormer_roof_out`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_lean_from_the_eave_line_is_not_taken_by_the_gable_in_line_with_it`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_gable_leaning_from_its_eave_line_beside_another_building_is_refused`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_wall_that_leans_outward_is_refused_where_the_sweep_cannot_follow_it`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_lower_roof_with_walls_that_lean_runs_under_the_overhang_of_a_higher_eave`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_leaning_wing_with_a_hip_end_ends_on_the_higher_wall`
- Oracle: `crates/tectora-roof/tests/closed_forms.rs::a_leaning_face_in_the_overhang_of_a_higher_eave_is_refused`
- Oracle: `crates/tectora-roof/tests/invariance.rs::outlines_with_walls_that_lean_outward`
- Oracle: `crates/tectora-roof/src/profile.rs::a_line_that_leans_outward_past_its_start_is_known`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_wall_leaning_outward_above_a_plane`

### MODEL-024 A wall taken without its overhang is named

Where the roof closes below a wall's eave and the wall is calculated
without its overhang (`MODEL-017`, `Roof::without_overhang`), the building's
result names every such wall that was given an overhang greater than 0, as
a notice (`overhang_left_out`): the roof is sound, the figures are kept. A
dormer's wall is named with its dormer. A wall given no overhang is not
named. The notice is in `calc`'s answer and in the app in cs, sk, en and de.
Open: that a dormer's wall is named has no oracle (no dormer whose wall is
taken without its overhang has been found; the wording is tested on a
warning made by hand); and the walls are named from each building's roof
alone, before the buildings are joined.

- Status: enforced
- Kind: decision
- Source: owner decision 2026-12-17 (notice for a left-out overhang); `MODEL-017`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_wall_taken_without_its_overhang_is_named`
- Oracle: `crates/tectora-core/src/own.rs::left_out_names_every_wall_of_the_group_of_a_lead`

### MODEL-025 A face is reported once, with the outline it has without objects

In the result every consumer reads (`RoofGeometry`: 3D view, plan labels,
breakdown rows, list export, MCP face indices, the checks of `GEO-010`) a
face of the own core is what the port reports as one: one `RoofFace` per
connected piece of a plane (`MODEL-011`), whatever pieces the join
(`MODEL-018`) cut it into; a piece of a plane with a hole in it (another
building standing through it) stays in its pieces. A face is reported under the
wall it rises from: where walls in line share one plane, under the first
of them that lies under its lowest edge (two faces of a front parted by a
notch are each its own wall's). Its outline is the one
it has in the joined roof without chimneys, openings, roof windows and
dormers; what those take of it is deducted on it (`MODEL-019`,
`MODEL-020`), so its area and its deduction together are its outline's
area, as with the port (`GEO-004`). A dormer's plan on the roof, what it
takes away of the buildings' roof, is its footprint on the building it
stands on. A gable, a dormer's too, stands up to the edges its building's
faces have over it in the joined roof (none where its building's roof is
hidden there). Two buildings are joined where the join takes away of one's
roof what lies over the other's eave outline.

- Status: enforced
- Kind: decision
- Source: plan `own-core-switch` gaps 1 to 4 (2026-12-17); the port's result as the consumers read it (`result.rs`)
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_plane_with_objects_on_it_is_one_face_with_its_whole_outline`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_plane_of_a_joined_roof_is_one_face`
- Oracle: `crates/tectora-core/tests/own_joined.rs::a_plane_two_walls_in_line_share_names_each_face_by_its_own_wall`
- Oracle: `crates/tectora-core/tests/own_cases.rs::the_gables_of_a_joined_roof_stand_and_its_joins_are_named`
- Oracle: `crates/tectora-core/tests/own_cases.rs::a_dormer_leaves_its_footprint_on_its_host`
- Oracle: `crates/tectora-core/tests/engine_choice.rs::an_own_roof_with_objects_carries_no_warning`
