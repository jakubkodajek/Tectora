# Edge cases every review must try

Bug classes the user has hit in the real app. Every reviewer reads this file,
and the reviewer named for a class runs each check in it (in the browser
preview or the E2E harness, not only by reading code) and reports a failure
as a finding. When a new class of bug reaches the user, add it here with the
test that now guards it.

The real app runs in **WebKit on macOS** and **WebView2 on Windows**; the
preview and E2E run in Chromium. Anything that depends on the web view
(native `<input type="number">`, focus on click, locale number formats,
`window.confirm`) is checked by reading the code against both, not only by
clicking in Chromium.

## 1. A typed value must reach the object it was typed for (@ui, @errors)

Guards: `app/e2e/fields.e2e.ts`, `app/src/lib/numeric.test.ts`,
`app/e2e/audit-r2.e2e.ts` (dormer bar and dialog), `app/e2e/audit-r3-ed.e2e.ts`
(chimney / opening bar, quick steps, round-dormer segments),
`app/e2e/audit-1214-r4.e2e.ts` (a refusal left out of sight).

For every editable field (number, text, select, checkbox) in every bar,
dialog and panel, type a new value and leave the field in each of these ways,
then check the saved file (`waitForProject`) and the recalculated result:

- Enter; Tab; Escape (must restore, not store)
- a click on empty plan; on **another wall / line / object in the plan**
  (the value must stay on the first one, the second must not change)
- a click on a toolbar or bar button (e.g. "apply to all", next wall)
- closing the editor (Back) or the window right after typing
- a decimal comma and a dot (`2,5`, `2.5`), a value out of range, text that
  is not a number (refused, field marked, reason in the tooltip, file
  unchanged)
- the ▲▼ buttons and the arrow keys (then the next arrow key must step the
  field, not move the selected object)
- a button press that keeps the focus in the field (WebKit does not focus
  a clicked button): reproduce it with `dispatchEvent("pointerdown")` +
  `dispatchEvent("click")`, a real Chromium click blurs first and proves
  nothing
- an AI / outside save arriving while the user types (the typed text stays
  and is stored with the AI change)
- a value beyond the core's limit (`1e9`, mm typed for m): every field,
  also one without its own bounds, refuses it (±100 000, `MAX_VALUE`)
- Escape inside a bar's field (e.g. the footprint wall length) only undoes
  the typing, never the bar's work (the footprint drawn so far)
- a field whose value the core checks first (dormer pitch and eave, window
  size): the bar's own ▶ / PageDown right after typing, and a dialog's OK
  right after typing. The value lands on the object it was typed for, OK
  waits for the check, and a refused value keeps the dialog open with the
  reason (the check goes through `pendingEdits.track`). Do it for every bar
  of that kind (dormer, chimney, roof opening, window), not only one.
- a value out of range or one the core refuses, left by a press that also
  moves the bar to another item or takes the field away (▶, PageDown, a
  click on another wall or object, the bar closing): the field can no
  longer show the reason, so a notice "Value not stored" names the item,
  the field and the reason (`numeric.svelte.ts` `refusedOutOfSight`); the
  object dialog's OK keeps the dialog open on a refusal the press itself
  brought and a second OK closes it; a refusal already shown under its
  field before OK does not hold the dialog (`audit-1214-r4.e2e.ts` UI-401,
  UI-406; `audit-r22-b` UI-2102, `audit-r23-b` UI-2201). An edit whose item
  the user removed meanwhile stays quiet (`audit-r26` HUNT-2501).
- the same field with four quick ArrowUp presses and with a second field
  typed while the first check is still out (hold the check back with
  `page.route`): every step and both fields land, with no note. Do it for
  every field whose value the core works out: dormer bar, chimney / opening
  box (X, Y, width, depth, rotation), roof window, building height, wall
  length, the distances on the face (`audit-r4-ed.e2e.ts`).
- ArrowUp then ArrowDown, and a value typed and the old one typed back,
  while the first answer is out: the field and the file keep the last value
  the user set (`numeric.svelte.ts` `toSend`).
- an AI save that deletes an *earlier* item of the same list while the
  value is with the core (dormer 1 deleted, dormer 2 edited): the value
  lands on its own item and the bar follows it; the AI deleting or changing
  the *edited* item itself refuses the value with `editor.actionStale` and
  deselects it. Never the neighbour at the same index.

**One rule for all of these (`app/src/lib/jobedits.ts`, do not add a
per-bar variant):** an edit that waits for the core takes a *hold* on its
item at input time (`hold`, `holdRoof`), runs through `JobEdits.run` (one
after another, each on the job as the one before left it, only the typed
field taken from the user) and is refused only when an outside save changed
its own item. What an outside save changed is decided where the job is
replaced (`swapOutside` → `JobEdits.outside`) from the file before and after
the save, both in the core's form. Never compare an editor copy of an item
or of the job with a later one by `JSON.stringify` across an await: key
order and defaults differ from the file's (`half_hip: null`), and the
user's own earlier step changes it too.
- a dialog whose fields ask the core: OK asks once more for the object as
  it stands (a kind or shape change has no check of its own), and a
  refusal clears once the user types the field again

No native number inputs and no hand-made ones: every number field uses
`use:numeric` (`app/src/lib/numeric.svelte.ts`); the unit test fails on a
`type="number"` input and on a text input read with `parseFloat` / `Number`
or marked `inputmode="decimal"`. A field must land on exactly its own value
(fields.e2e "every number field" diffs the file).

## 1b. Keys and double clicks that throw work away (@ux, @ui)

Guards: `app/e2e/editor-ux.e2e.ts`, `app/e2e/fields.e2e.ts`.

- Delete / Backspace with a wall selected (focus on a ◀ ▶ button) asks
  before removing a corner; a second press of a tool button that is
  already active (Building) asks before discarding corners drawn.
- A double click on every library and editor action that creates or
  deletes (Duplicate, Delete) acts once, also when the first click swaps
  the bar and a destructive button appears under the pointer (Close face
  → Delete face, `audit-r2-ui.e2e.ts`). Check it in German and at
  600×420 too: another button lands under the pointer there ("In Gebäude
  umwandeln", `audit-r3-ed.e2e.ts`); bars that replace another use
  `freshBar` (`dblclick.ts`).
- A double click on every action that waits for the core: OK of the
  building dialog (move with a copy), of the calculation helper, of the
  round roof and of the dormer window, Make it a building, Store result,
  the status select. It acts once and shows no note; the action is wrapped
  in `exclusive` (`inflight.ts`) and its button is off while it runs
  (`audit-r4-ed.e2e.ts`).
- A double click on a button that opens a dialog leaves the dialog open
  (the second press lands on the backdrop; `Modal.svelte` uses `shownNow`).
- Every way to delete a tower or a dormer asks first, the dialogs' Delete
  too, and No keeps the dialog with what was typed (round 24 UX-2302;
  `gate.scan.test.ts` lets `removeItem({ kind: "tower"` live only in
  `deleteTower`, `dialog-delete.e2e.ts`).
- Enter while drawing adds a wall only when a length or an angle was typed
  (or stepped) since the last wall, in either field; otherwise it closes
  from three points (round 24 UX-2303, owner decision 4; `audit-r24-b.e2e.ts`
  "Enter while drawing", `numeric.field.test.ts` `ontyping`).

## 2. Every edit recalculates (@errors, @test)

Guards: `app/e2e/recalc.e2e.ts` (undo, redo, AI save, merge on save,
standard roof, face to building, move, rotate, mirrored copy, window /
chimney / dormer, flat roof on and off, delete part, Revert in the banner,
round roof, calculation helper; a move or rotation compares the roof lines,
since the area does not change), `app/e2e/towers.e2e.ts` (towers and arcs:
the tower tool, undo / redo, an AI set_tower, an apse, a bend, a rounded
corner, its radius and its removal, the building height with a tower on it,
a tower nudged, dragged, copied with Ctrl+D and deleted, its overhang, a
standard roof replacing its building, a copy of its building).

After each operation that changes the job (draw, standard roof, copy,
transform, convert a manual face, undo / redo, an AI save, a merge on save)
the plan, 3D and results must show the new roof without another action.
Grep `Editor.svelte` for mutations of `project` not followed by `commit()`.

## 3. A second building (@math, @ui, @ux)

Guards: `app/e2e/joined.e2e.ts`, `crates/tectora-core/tests/check_cases.rs`
(`a_building_inside_another_is_reported_as_covered`),
`app/src/lib/scene3d.test.ts`.

Add a second building with each tool (Building, Standard roof "add",
copy, Manual face > "Make it a building") in each position relative to the
first: far apart, 0.3 m apart (overhangs overlap), touching, overlapping,
inside, identical; with the same, a lower and a higher eave height. Check:

- the new building's roof appears at once (lines in the plan, faces in 3D)
- the **first building's roof does not change shape** where the second does
  not reach it: its ridge, hips and **gables in 3D stay straight** (a gable
  cut by the other roof is concave and may start with a vertical edge)
- the plan stays readable: lines under a higher roof are dashed, the results
  name what each building is joined to, no two wall dimensions or face
  labels overlap (joined.e2e measures their screen boxes)
- the 3D view reframes so the new building is in view (`data-frame` on the
  3D host); a copy (Duplicate part) lands beside all buildings, not on one
- a building left with no visible roof face carries the `covered` warning
- the results equal the core's calculation of the saved file
- the same joined job moved on the plan (by whole metres, by a millimetre,
  far out) keeps every figure: area per building, line totals and
  warnings (audit 2026-12-13 MATH-001/002: each group is calculated with
  its lowest corner at the origin; since round 2 the area audit measures
  every face against the roof surface left over it and the line audit
  restores the abutments, valleys and verges the join leaves out,
  `join_corrected`). Guards: `position_cases.rs`, `properties.rs`
  `joined_jobs_do_not_depend_on_their_position`, `dacad_cases.rs`
  `a_piece_the_reference_books_near_its_outline_keeps_the_reference_area`
- a joined job **turned by a quarter and mirrored keeps its figures**
  (audit 2026-12-13 round 2, plan D2: the editor's Mirror of `tr_0_0` gave
  +12.7 m²; each group is calculated in its eight axis poses and keeps
  pose 0 unless another pose ranks better: errors, negative or over-cut
  faces, the area and line audits, fallback). Try the editor's Rotate
  90/180/270 and Mirror 0/90 on every building, with objects on the roof,
  and the eight poses of the reproducers: areas within 0.1 m², lines
  within 0.1 m (a mirror's OL is the job's OR), the same warning kinds.
  An odd angle (30°) is not a pose: the corners rounded to millimetres move
  areas by up to 0.08 % (`twohip`). Guards: `position_cases.rs`
  `a_joined_job_is_the_same_in_every_pose`,
  `a_joined_job_turned_or_mirrored_in_the_editor_keeps_its_figures`,
  `a_joined_job_has_the_measured_figures_in_every_pose`; `properties.rs`
  `joined_jobs_do_not_depend_on_their_orientation`,
  `two_joined_rectangles_have_the_measured_areas` (a 1 cm plan-grid
  measure)
- a **far building changes nothing**: buildings whose eave outlines are
  more than 5 cm apart are calculated each in its group (plan D1), so a
  garage 20 m away, or a 160-wall star that fails, leaves the pair's
  figures to 1e-6 and costs it no work. Guards: `position_cases.rs`
  `a_detached_building_does_not_change_a_joined_pair`; `properties.rs`
  `a_far_building_changes_nothing_of_a_joined_job`; `work_bound.rs`
  `a_slow_failing_building_does_not_take_a_far_house_with_it`
- objects of a joined job move with it: a dormer, chimney, window, tower
  and hand-drawn face, the job moved far out: every face, line, gable and
  cut-out point moved by the same offset, and a failure a tower causes
  names the tower in the pose the job keeps. Guards: `position_cases.rs`
  `a_joined_job_with_objects_lies_where_it_is_drawn_wherever_that_is`;
  `openings.rs` `a_joined_job_far_from_the_origin_names_its_tower_from_the_kept_pose`

## 4. Tools that look alike (@ux)

Guards: vitest `i18n.test.ts` "tools that look alike", `app/e2e/objects.e2e.ts`
"a manual face is drawn neutral and labelled, not like a building".

A roofer must not be able to mistake one tool for another: "Building" draws a
building with a calculated roof, "Manual face" only adds one face with a
pitch, "Flat roof" switches the whole job. Check labels and hints in all four
languages and how each result looks in the plan (a manual face is neutral and
labelled, not brick red like a building).

## 5. Core polygons drawn by the UI (@ui, @math)

Every polygon the core returns (faces, gables, clad faces, openings) must
render in plan and 3D for: a first edge of length 0 or vertical, concave
shapes, collinear corners, holes, very small and very large parts. Test the
helper that turns them into geometry with the shape the core actually
returns for the case, taken from `tectora calc`, and make sure the component
calls that helper (Roof3D draws gables through `scene3d.wallTriangles`,
which `scene3d.test.ts` covers). A roof whose core result has no gable
polygon for a gable wall (shed roof) still shows closed walls
(`wallUnderRoof`); manual faces appear in 3D; at any zoom the plan grid stays
at least 8 px apart (`grid.test.ts`).

Object bars that read a shape back from stored corners (chimney, roof
opening) must work after every way the corners can be written: placed along
a wall at any angle (corners rounded to mm), rotated, aligned to a wall,
mirrored with the part (clockwise), typed as any convex polygon over MCP.
Never fall back to "edit it in the file"; `openings.test.ts` and
`edit::openings` tests sweep all angles.

## 6. Text fields, saves and AI review (@errors, @ux)

Guards: `app/e2e/textfields.e2e.ts`, `app/e2e/saveflows.e2e.ts`,
`app/e2e/recalc.e2e.ts`, store tests `reverting_an_ai_change_keeps_the_users_later_edits`
and `revert_refuses_when_the_user_changed_the_same_value`.

- Text fields (Job tab, job title): Escape restores, typing survives an AI
  save, an empty job name is refused, Back right after typing keeps the text.
- Revert of an AI step after the user's own edits keeps those edits or
  refuses with a reason (`revert_conflict`); it never silently drops them.
- An edit that awaits the core and then writes (status change, store result)
  while an AI save replaces the project: it lands on the current project or
  is refused with a note, never on the discarded one
  (`audit-r2-status.e2e.ts`). An AI settings change revert that keeps the
  user's later value says so. The same for every editor action that awaits
  the core (typed distance, wall length, building height, Duplicate,
  Move / Rotate / Mirror, helpers, face to building): an AI save of other
  things lets it land, a change of its own object refuses it with
  `editor.actionStale` (`JobEdits.run`, `audit-r3-ed.e2e.ts`). Try each
  **after an ordinary edit** (Gable then Eave, Flat roof on and off), not
  only on a freshly opened job: the editor's copy then differs in form from
  the file, which once made every such action refuse falsely
  (`audit-r4-ed.e2e.ts`). What the action derives from the job (the new
  building's number, which part to select) must come from the job as it is
  when the core answers, not from before the await.
- Re-offer of a job that keeps an earlier stored result: a roof the core
  refuses keeps the job a draft and shows the refusal; the "keeps the
  earlier result" note names the figure that differs (a material, a line),
  never two equal areas. `offer.ts` `snapshotDifferences` and the core's
  `snapshot::compare` share `tests/fixtures/parity/snapshot_compare_cases.json`.
- Two programs changing `settings.json` at once (the app's first-start
  write and an AI client's `update_settings`): neither change is lost
  (`Settings::update`, one lock); a lost AI change is never shown for review.
- While a recalculation runs, Results, the status bar and the views mark
  the figures as pending (`calc-pending`), never show the old roof as current.
- Undo / Redo keep editor memory that a redo needs (the pitch Eave gives
  back after Gable, Undo, Redo).
- A failed save stays "not saved" through an outside change; export after a
  failed save stops.
- Follow mode opens a job only for an AI write or `show_project`, never while
  the user draws, places, drags, types or has a dialog open.
- Undo, redo, AI save, merge on save, standard roof, face → building and move
  all recalculate (class 2).
- A stored offer result an older engine made, opened from the library or by
  follow mode / `show_project`: one neutral notice leads to the history
  entry, which lists each figure old -> new; the result card says
  "recalculated <date> (Tectora a -> b)" with the offer's own date; the
  entry's button puts the offer's figures back for good
  (`app/e2e/audit-r8-ed.e2e.ts`, UX-702a-d).
- That recalculated offer, later (`app/e2e/audit-r9-recalc.e2e.ts`, round 9
  Design A): an AI save lands just before the press on "put the offer's
  figures back" (only the stored result changes, the AI's change stays;
  Revert on a stale entry answers `revert_stale`); the user stores a new
  result (no "recalculated" line, no button, also after a reopen); Undo
  across the put-back (line and button return); an AI save and its revert
  (the button stays; an opened entry stays open); an "engine" entry the
  library did not write itself (no line, no button); the job is left while
  it is read (no notice in the next editor); the notice's button at 800x600;
  line lengths changed and the area did not (the notice names the codes);
  the library after the open (still "changed by AI", the panel names Tectora).

## 7. Window size and language (@ui)

Guards: `app/e2e/shell.e2e.ts`.

- German or Slovak at 1360×860 and 1440×900 with the editor open: every
  toolbar button lies inside the window; a strip that scrolls sideways shows a
  scrollbar and scrolls with the wheel.
- Half-screen (≤ 960 px) library: double-click the lowest visible row; a click
  never moves the rows under the pointer.
- Round 24 (HUNT-2303, UI-2301..UI-2306): a 500-character job number, name,
  customer or address (MCP takes them) is cut on screen with the whole text
  in the title, in the library list, its detail pane and the editor header;
  the list never scrolls sideways. The wall bar's More panel at 1360x860 fits
  an eave wall in cs, sk, en and de, and Delete corner stays in view on a
  wall with two or three pitch breaks (`more-panel.e2e.ts`). A long tower
  label is cut in Workings and no figure parts from its unit. A problem strip
  appearing above the plan leaves every corner in view (`planfit.test.ts`,
  `audit-r24-b.e2e.ts`).

## 8. Untrusted input and UI / MCP parity (@arch, @math)

Guards: core `only_regular_files_of_a_sane_size_are_attached`,
`check_limits_refuses_more_parts_walls_or_objects_than_a_real_job_has`, CLI
`attaching_the_servers_own_input_is_refused_and_the_session_goes_on`, MCP
`every_write_tool_requires_a_summary`, `app/src/lib/editparity.test.ts` with
`crates/tectora-core/tests/edit_parity.rs`, `tests/app_commands.rs`.

- MCP paths: devices, pipes, folders, private files, huge files are refused.
- Huge part / wall / object counts are refused before the core runs.
- Unknown top-level keys: at most 64 KB and 32 levels of nesting (deeper is
  `too_many`, the job is not opened or imported; the change log and the
  app's `{ project }` argument wrap the job deeper than its file), and a key
  named `__proto__` is dropped on every read (JavaScript would set the
  prototype). Guards: `check_limits_refuses_deep_unknown_keys`,
  `deep_unknown_keys_go_through_the_command_wrapper_or_are_refused_on_open`,
  `every_change_log_line_of_the_deepest_allowed_job_parses_back`,
  `a_key_named_proto_is_dropped_from_unknown_keys_on_load`, `merge.test.ts`.
- The same editor operation gives the same value in the UI and over MCP
  (rounding at exact halves).
- Every Tauri command has a bridge counterpart reading the same arguments.
- Oversize windows, dormers off the roof and faces cut below zero carry a
  warning (`check_cases`, `result_report`); export works with dormers.
- An AI's reason shown in a dialog or card that grants or reports something
  (the folder request, the AI settings card) is quoted after "Reason given
  by <AI>:", never plain text between Tectora's own lines (UI-1604; E2E
  audit-r17-b).

## 9. Concurrent saves and building-level edits (@errors, @math)

Guards: store `a_checked_save_*`, `saves_of_one_job_wait_for_each_other`,
`revert_all_keeps_the_users_edit_between_two_ai_steps`, MCP
`a_tool_change_does_not_overwrite_a_user_edit_the_app_saved_meanwhile`,
`a_building_height_sets_every_wall_in_one_save_and_changes_the_join`, E2E
saveflows "an AI save during the autosave", joined "the building height sets
every wall…", `app/e2e/results.e2e.ts`.

- An AI save landing between the editor's read and write survives (saves are
  compare-and-swap under `.activity/<id>.lock`); a revert never overwrites an
  autosave made while it merged.
- Revert all over AI steps with a user edit between them keeps the edit or
  refuses, never drops it.
- The building height sets every wall of the part (and breaks, half-hips,
  objects on it) in one save; both joined roofs recalculate; one undo
  restores it.
- Windows, chimneys and openings off every roof face carry a warning; the
  result is unchanged. Also while another building of the job has no roof:
  only objects nearest a failing building or inside its walls (a cross
  drawn as two rectangles) go unjudged (core
  `an_object_off_the_roof_is_warned_while_another_building_fails`,
  `an_object_inside_a_failing_building_is_not_judged`, E2E
  audit-r16-b HUNT-1502). Results counts them apart ("off the roof: n"),
  and every placement made before one calculation answers is checked; Undo
  takes its toast back (audit-r16-b UI-1502).
- A save or a revert that writes over a file another program made
  unreadable says "replaced" from the store's answer (`repaired`), never
  from a flag the reload set; the notice before it stays until then and the
  status bar does not say saved (store
  `a_write_over_an_unreadable_file_says_it_replaced_it`, E2E audit-r16-b
  ERR-1502, UX-1504, TEST-1504). The "replaced" notice names the job and
  outlives the editor (Back right after an edit, ERR-1602); the notice
  before it goes with the editor (TEST-1606). A newer Tectora's write over
  the open job gets its own lasting notice and status text, never "could
  not open" or "saved", and is never written over (UI-1603, HUNT-1604);
  the status bar fits at 960x540 in German (UI-1602). E2E audit-r17-b.
- The Results area rows add up to the total, hand-drawn faces included.

## 10. One building stops every roof (@math, @errors, @ux)

Guards: core `a_wall_of_no_length_leaves_only_its_building_out_and_says_where`
(walls up to 1 cm), `a_building_the_core_fails_on_alone_leaves_the_others_their_roofs`
(`tests/result_report.rs`), `tests/modell_budget.rs` (a wing 5 mm off and
turned 0.2° once aborted the process out of memory), vitest
`corners.test.ts` "drawn footprint without repeated corners" and "a corner
added on a wall", `errors.test.ts` "names the building whose roof fails on
its own", MCP `a_write_that_leaves_a_building_without_roof_says_so_and_calc_names_it`;
fuzz `cargo run --release -p tectora-core --example join_fuzz -- 2000 <seed>`.

- Corners closer than 1 cm (a corner clicked twice, the closing corner
  snapped onto the first, a typed 3,006 for 3) never reach the core: the
  drawing drops them, and a file that has them reports `zero_length_wall`
  for that building only (the core's own rule: a wall under 0.01 m is a
  point); the other buildings keep their roof.
- A corner added by double-click lies on the wall (projected, not rounded to
  the grid), and the double-click that ends a drawing adds none.
- A core error that a building also ends with on its own leaves only that
  building without a roof; the rest is calculated without it (a deliberate
  departure from DACAD's all-or-nothing run, Jakub 2026-11-14). Export and
  the stored result stay blocked while any building has no roof or any
  input is left out.
- The join stage has an edge budget (`modell::split::MAX_POLY_EDGES`): past
  it the fallback calculates with its warning instead of the process dying.
- A join of two buildings (touching, overlapping, different eave heights,
  overhangs up to 3 m) is calculated by the core or, where the port faults
  as the original does, by the fallback with its warning; never an error
  toast or a stale roof.

## 11. A roof that is not the core's result (@math, @errors, @test)

Guards: core `tests/roof_cases.rs` (the T house turned, with a window, with
a far garage; `a_small_jog_in_a_hipped_house_keeps_the_standard_roof`,
`hipped_l_and_hipped_wing_keep_the_standard_roof`,
`a_wing_a_few_centimetres_under_the_house_plane_is_never_a_lean_to`,
`a_doubled_face_fails_the_structure_check`,
`the_measured_wall_area_is_the_wall_stages`), `check/` unit tests for
`sound`, `wing_split` unit tests (cut budget), MCP
`calc_names_merged_planes_and_wing_joined_with_edges`; dormer tries
(audit r24 MATH-2301) in `tests/real_job_cases.rs`:
`a_house_keeps_its_roof_with_25_dormers_on_another_building`,
`a_house_with_25_dormers_keeps_its_roof_without_its_one_bad_dormer`,
`a_house_keeps_its_roof_when_its_own_try_carries_only_its_own_dormers`,
`a_failing_house_joined_to_a_neighbour_puts_no_dormer_off_its_roof`.

- A departure (`merged_planes`, `wing_joined`, `not_calculated_by_core`)
  appears only where the core stops, or leaves a centimetre step, and only
  after `check::sound` accepted it. A roof the core calculates (hipped jog,
  hipped L, hipped wing) keeps its figures to the last digit.
- The same building turned by any angle and rounded to millimetres gives
  the same areas and lengths, and the same notice.
- A window, chimney, opening or dormer, or a second building standing
  clear, never changes which roof the building gets; a faulty object still
  ends in its own error.
- A wing only a few centimetres under the house plane is one face or an
  error, never a lean-to with overlapping faces.
- The number of dormers never decides whether a house keeps its roof:
  25 dormers (24 on another building) leave out the one bad dormer as 24
  do; only the retry budget ends the tries, and then `retries_skipped`
  says so. A building's own try carries only its own dormers, and a
  dormer on a failed building is never `dormer_off_roof` on another one.
- Many wings or hundreds of walls stay inside the budget (`MAX_CUTS`,
  `MAX_WALLS`, `MAX_SWEEP_WALLS`): an error within seconds, never a hang.
- A departed roof has a wall area, and an error names walls only where
  their parallel planes can be the cause.

Round 24 (owner decision 1): input the core takes in a way the user did not
mean keeps the core's figures and gets a warning of Tectora's own.

- A pitch break on a plain gable (a stored job) calculates as a half-hip at
  its height and warns `break_on_gable` with the wall's number (also on a
  clockwise building); MCP refuses new ones, and `gable: true` or
  `half_hip: null` clears them.
- A break or half-hip less than 2.5 cm above the eave: refused on write
  (`break_below_eave`, `half_hip_below_eave`, "at or below the eave"),
  `stacked_at_eave` on a stored job, figures unchanged (audit 2026-12-13
  HUNT-001). Guards: `input_checks.rs`
  `a_stored_level_at_the_eave_keeps_its_roof_and_is_warned`,
  `a_break_below_two_and_a_half_centimetres_is_refused_and_warned`,
  `every_height_where_the_core_loses_the_eave_is_at_the_eave`; MCP
  `a_break_or_half_hip_at_the_eave_is_refused`.
- A half-hip or break at or above the ridge that distorts the roof (h003:
  the gable's top goes to 19 m): the roof stays, `plain_ridge` holds the
  ridge without those levels and the notice names them (audit 2026-12-13
  HUNT-002). Guards: `input_notice_cases.rs`
  `a_half_hip_at_or_above_the_ridge_of_a_distorted_roof_is_said`,
  `a_sound_roof_with_breaks_makes_no_level_run`; MCP
  `calc_names_a_half_hip_above_the_ridge_of_a_distorted_roof`;
  `plausible.test.ts` (HUNT-002).
- A building of gables only keeps the core's error and says `no_eave_wall`;
  MCP `calc` gives that reason, not the pitch-or-length advice.
- A gable wall in line with an eave wall (bug report #3, 2026-12-12: a
  1.2 m gable stub beside an 11 m eave) stops the core with a cut error
  (or `open_faces` with a half-hip just above the eave); the building says
  `gable_in_line` with both walls, the editor's error bar names them and
  "Show" selects the gable, and MCP `calc` names them instead of the
  general advice. "In line" is the core's own rule (`dcore::num::par`,
  up to about 0.8°), not a narrower one: try walls 0.1° and 0.5° apart, a
  rotated outline rounded to millimetres, a direction marker elsewhere in
  the building, the pair over the end of the wall list, and an error of
  another object (a non-convex chimney) that must not blame the walls.
  A departure roof that runs a level edge along the in-line gable is
  refused, in every orientation and mirrored (audit 2026-12-13 MATH-003);
  a gable in line that a departure keeps as a gable (flush wing)
  calculates.
- **Overhang 0.** Try every rule above with the overhang 0 as well as
  0.3 / 0.5 m: with no overhang the eave line lies on the wall line, and
  a gable in line with an eave was roofed (79 of 312 orientations of
  `gil_oh0`, 8 of a 0.3 m stub) instead of the error (audit 2026-12-13
  round 2 MATH-105). Guard: `check_cases.rs`
  `a_gable_in_line_is_the_error_in_every_orientation` (78 angles, exact
  and rounded to millimetres, each mirrored). A round roof of 48 to 128
  walls has no `roof_open_top` and the pyramid's closed form (HUNT-104,
  `check_warning_cases.rs`).
- A stored hand-drawn face of fewer than three corners warns
  `manual_face_too_few_corners`, on the building or at job level.

Guards: `check_cases.rs` `a_stored_break_on_a_plain_gable_warns_and_counts_as_a_half_hip`,
`a_building_of_gables_only_says_it_has_no_eave_wall`, `a_stored_face_of_two_corners_is_said`,
`a_gable_in_line_with_an_eave_names_both_walls`, `gable_in_line_needs_walls_in_line`,
`walls_a_tenth_of_a_degree_apart_are_in_line`, `walls_half_a_degree_apart_are_in_line`,
`a_direction_marker_does_not_hide_a_gable_in_line`, `an_error_of_another_object_does_not_blame_the_walls`,
`a_gable_in_line_with_an_eave_is_the_error_in_every_orientation`, `an_eave_before_the_gable_in_line_is_the_error_too`,
`walls_in_line_that_stop_nothing_are_not_named`;
MCP `tests::input` `breaks_go_with_a_switch_to_gable_and_are_refused_on_a_plain_gable`,
`a_building_of_gables_only_is_told_it_has_no_eave_wall`, `a_gable_in_line_with_an_eave_is_named`,
`open_faces_beside_a_gable_in_line_name_both_walls`, `a_chimney_error_does_not_blame_walls_in_line`;
vitest `results.test.ts` (every kind), `errors.gableinline.test.ts` (the error bar).
These notes never make a roof unsound, a clockwise building names its walls
in order, and a break on a gable counts as a roof plane (r25 TEST-2406):
`input_notice_cases.rs`.

Round 25: a wall rule holds on every write path (tool, merge, apply to
all, file). One rule module, `edit/wallrules.rs`: a write may not leave a
wall with a break on a plain gable, below the eave or the half-hip, two
breaks at one height or a half-hip below the eave, unless the same wall
broke that rule before (stored jobs stay editable, movable and copyable).

- The app's save (`commands::check_write`, also after Undo with the walls
  it put back), MCP `commit`, and the job MCP merged onto the app's save
  (`save_onto_current` after `merge3`) all refuse it; the bar asks
  `check_wall_rules` before "apply height and overhang to all".
- `gable: true` and `half_hip: null` clear breaks also on a gable that has
  them stored (one rule: `to_gable`, `half_hip_off`); an eave pitch of
  89.9995° is refused like 90°.
- Tectora's own engine takes a plain gable's first break as its half-hip,
  as the standard calculation does; a stored break below a half-hip warns
  `break_below_half_hip`.

Guards: `edit::wallrules::tests`; `commands::tests::a_save_that_puts_a_break_below_the_eave_is_refused`;
`check_cases.rs` `a_break_on_a_plain_gable_is_its_half_hip_in_the_own_engine_too`,
`a_stored_break_below_the_half_hip_is_said`; MCP `tests::tool_coverage`
`breaks_merged_onto_a_gable_saved_meanwhile_are_refused`, `tests::input`
`gable_true_and_half_hip_null_clear_the_breaks_a_gable_has_stored`,
`an_eave_pitch_the_core_takes_for_a_gable_is_refused`,
`a_new_break_below_the_half_hip_is_refused`.

Round 26 (MATH-2502): every way a gable becomes an eave drops its
half-hip, as the app's Eave button does: MCP `gable: false` and a
`pitch_deg` alone; only `gable: true` in the same change keeps it. A
hidden half-hip on an eave would refuse every eave height above it.
Guards: MCP `tests::editor_tools`
`a_pitch_that_makes_a_half_hip_gable_an_eave_drops_the_half_hip`,
`a_pitch_sent_with_gable_true_keeps_the_half_hip`.

Round 25, MCP input: a point is exactly `[x, y]` (`centre: [6]` is
refused, never (6, 0)); a chimney box needs `x`, `y`, `width` and `depth`,
and one without `height` gets the editor's default, said in the answer.
Guard: MCP `tests::input` `a_point_without_both_coordinates_is_refused`.

## 12. A building that is not closed in 3D (@ui)

Reviewers: ui. Guards: vitest `scene3d.test.ts` "a closed building in 3D",
"wallUnderRoof", "dormerFaces"; look at every roof from the four low corner
orbits, not only from above.

- The eave height is measured at the overhang line, so the roof passes over
  the wall line higher than the eave: every wall goes from the ground to the
  underside of the roof over its line (`scene3d.wallUnderRoof`), never to the
  eave or building height. Neighbouring walls meet at one height.
- The calculation's gable stands in the verge plane; beside a wall drawn up
  to the roof it is left out (`gableShownByWall`), or it hangs in front of
  the building.
- Walls end on the roof, so they sit further back in depth than the roof
  (polygon offset) and their top edges never show through it.
- Dormers one behind the other share cheek lines: each face belongs to the
  dormer whose front wall it touches (`dormerFaces`).

## 13. Labels of several buildings (@ux, @ui)

Reviewers: ux, ui. Guards: vitest `planlabels.test.ts` ("labels of several
buildings keep off roof lines and walls", "chooseLabels (UX-018)",
"wallNumber"), `app/e2e/planflow.e2e.ts` ("two buildings side by side",
"wall lengths keep off the ridge and face labels off the walls"),
`app/e2e/joined.e2e.ts` (UX-012). Put a second building 0.3 m beside the
first, touching it and drawn into it, at 1360x860 and 600x420.

- Wall numbers carry the building ("2.3") once there are several.
- No wall length sits on another building; the length of a wall facing the
  other building moves inside, and off the ridge or a hip when a spot along
  the wall is free (only a wall with no free spot keeps its middle).
- No face label overlaps a wall length or crosses a wall; a rotated label
  on a narrow face falls back to the pitch alone.
- In an AI review the change beside a wall ("40° → 35°") stays inside the
  plan and clear of the other labels.
- A selected dormer, chimney, window or opening at 600x420: its distances
  (from the eave, left, right) overlap neither each other nor a face label
  (`audit-r3-ui.e2e.ts` UI-209, vitest "placement dimension labels").

## 14. Lengths while drawing (@ux, @ui)

Reviewers: ux, ui. Guards: `app/e2e/planflow.e2e.ts` ("walls drawn so far
show their lengths while drawing", "a wall by length and typed angle").

- Every wall drawn so far shows its length (`draft-wall-dim`) and the wall
  under the pointer its running length, in the UI language's decimal format.
- A length typed in the draw bar, with an arrow key or an angle (absolute or
  from the previous wall), gives a wall of exactly that length; the label
  shows it.
- The labels stay readable in German and Slovak at 600x420 (the draw bar's
  angle field and the PlaceBar do not clip).
- A mistyped long wall (99 m) removed with the draw bar's undo: the plan
  fits the drawing that is left again (`audit-r3-ui.e2e.ts` UX-203).

## 15. Edits waiting for the core while the user keeps working (@ui, @errors, @ux)

Round 24 (ERR-2302, ERR-2303, ERR-2301): a view that shows a calculation
of its own (Workings, the Export preview, Results' deductions) marks its
figures as the roof before the edit while its call is out, drops them when
the call fails, and Copy, PNG and PDF wait for the answer; the plan shows no
face numbers of the old roof. Edit building, a building drag and Duplicate
that carry a tower over another building's object are refused before they
are shown, the dialog keeping the reason beside OK (`audit-r24-b.e2e.ts`,
`towers.e2e.ts` "r24 ERR-2301").

Reviewers: ui, errors, ux. Guards: `app/src/lib/jobedits.test.ts`,
`app/src/lib/numeric.field.test.ts`, `app/e2e/audit-r4-ed.e2e.ts`,
`app/e2e/audit-r5-ed.e2e.ts`, `app/e2e/audit-r6-ed.e2e.ts`,
`app/e2e/audit-r7-drag.e2e.ts`, `app/src/lib/dragsession.test.ts`,
`app/src/lib/planpress.test.ts`. Hold the core's
answer back (Playwright `page.route` on the bridge, 0.3 to 3 s) for every
case, and assert that it really came while the pointer was down.

- A value typed on one item, then PageDown and the same value (or one arrow
  step) on the next item of the same size, lands once on each item; the
  field never shows a value the file does not have (UI-403).
- A width or height typed just before a drag of another object or of the
  building survives the drag; nothing is written back at the drop (ERR-401).
- A confirmed delete (corner, dormer, building) still happens after an AI
  save or the user's own edit landed while the question was open (UI-401).
- The user's own delete of an item whose edit is with the core ends quietly;
  only a change from outside gives the refusal, and the refusal names the
  object and stays marked on the field (UX-401, UX-402).
- Holding an arrow key shows the newest step, never an earlier one coming
  back (UX-403).
- A refused helper or round-roof dialog stays open with its values.
- A drag is one transaction (`app/src/lib/dragsession.ts`, rule 7 of
  `jobedits.ts`): from the press until its result is in the history the drag
  is the only writer of the job. Run the matrix of
  `app/e2e/audit-r7-drag.e2e.ts`: drag kind (object, building, corner) x
  phase (pressed and not moved, moving, drop held with the core) x intruder.
  - User input is refused, not replayed (owner decision, ERR-602): Delete,
    Ctrl+Z, an arrow, Tab + Enter on a bar button, a mouse click on a bar
    button during a touch drag, a typed value do nothing and nothing of them
    happens after the drop; the pressed object is the one that moves, never
    its neighbour (UI-603, UI-605, ERR-604). Escape cancels (the job goes
    back to the press, nothing is saved, the plan hint says so: UX-604), F3
    switches the view.
  - A second finger, the pen or a mouse button on an item, a roof line, a
    wall, a corner or the background during a touch drag (CDP
    `Input.dispatchTouchEvent`) is ignored: every `onpointerdown` of the plan
    goes through `press` (`planpress.test.ts`; ERR-501, UI-601).
  - What is not the user's waits for the end: an answer of the core (a
    corner drag holds the edits like an object drag, UI-502), an AI save of
    this job (reloaded once after the drop, both kept), follow mode (the
    editor stays on the job, also during a corner drag: ERR-601).
  - Undo right after a building's drop, its core move still out, undoes
    exactly the drop and Redo brings it back (ERR-603). A drop the core
    refuses is put back, its toast names the move, and an Undo pressed
    while it settled undoes nothing (ERR-701, TEST-701).
  - Ctrl/Cmd+, (App's settings shortcut, outside the editor) opens nothing
    during a drag (HUNT-702); an AI save during a drag that ends with
    Escape or a press that never moved is read then (TEST-702).
  - A press on a ridge, hip or valley line selects and drags the building
    under it (UI-701); a finger or pen held still on the plan opens its
    menu, + / − beside Fit zoom without a wheel (UX-703).
  - After every cell: the file holds exactly the drop, a value typed
    afterwards lands within 3 s, the status says saved, Back leaves; no
    autosave writes a half-dragged job; leaving mid-drag ends it where it is.
- Undo right after Enter undoes the value just typed, Redo brings it back
  (UX-501); the status bar says saving while an edit is with the core
  (UX-502; hold the answer until the sampling ends, never for a fixed
  time, TEST-706); a dialog's OK keeps the focus while it waits (UI-503); a
  dialog's own core checks run one after another (the dormer dialog).
- Revert, Revert all and the put-back of the offer's figures (AI tab and
  result card) are a short transaction like a drag (owner decision
  2026-11-23, design A1; retracts the round-10 rule "an edit typed while
  Revert waits is kept", which lost or resurrected edits: HUNT-1001,
  UX-1001, UX-1002, ERR-1004). A value being typed is stored and saved
  before the call; while the call is out (another process holds the job's
  lock) every edit is refused: same field + Enter, another field + Enter,
  a value typed without Enter, a confirmed building delete, Ctrl+Z; the
  status says "Vracím…". The answer is the job (no merge); the file and
  the screen agree whenever the status says saved (sample it every 50 ms,
  TEST-1003); the value typed afterwards lands within 3 s; a `busy` answer
  changes nothing and keeps the button (`coreaction.test.ts`,
  `app/e2e/audit-r11-ed.e2e.ts`, ERR-901 in `audit-r10-ed.e2e.ts`). Hold
  the lock until the intruder was tried, never for a fixed time. No key
  shortcut acts while the job is still being read (HUNT-908).
- One writer gate (round 12, fix design 1): the press of Revert / the
  put-back first waits, input still open and at most 3 s, for every edit
  still with the core and for the save, then claims the call in the same
  tick; past 3 s it answers `busy` under its own title, changes nothing and
  the editor stays usable (HUNT-1101, ERR-1102). Everything outside the
  editor's DOM refusal asks `anyWriterOpen()` / `gatedKeys()`
  (dragsession.ts): window keys (App's Ctrl/Cmd+, , the draw bar, PageUp /
  PageDown, dialogs, the context menu), the window presses that commit a
  field, toast actions (the press does nothing, the toast stays). `commit()`
  and `restore()` refuse while the call is out (`CoreAction.foreign`: throws
  in dev and tests, else drops the edit with a notice). Leaving waits for the
  answer; a failure is told also after the editor is gone and names the job
  (ERR-1105). `app/src/lib/gate.scan.test.ts` lists every window / document
  listener, toast action and `mayLeave` site: a new one fails until it is
  gated or marked passive with a reason. Intruders of
  `app/e2e/audit-r12-ed.e2e.ts`, each with the answer held at the browser
  (`hold()` of review.ts): `draw-enter`, `async-answer-status`,
  `async-answer-store`, `toast-action`, `settings-key`, `leave-open`
  (busy, a notice names the job), `ai-save` (the AI's change on screen =
  file, for revert, revert all and the put-back; TEST-1101),
  `presave-held-lock`. Limit: the preview bridge answers one request at a
  time (TEST-1102), so a command sent while the call waits for the lock is
  answered only after it; a class-15 guard therefore holds the answer at the
  browser (`hold()`, `page.route`) to make the order of the real app, never
  relies on the bridge's timing. Accept keeps the banner until the core
  answered (ERR-1103); the banner's buttons keep the keyboard's focus
  (UI-1103).
- The prepare phase ends only on a quiet editor (round 13, design A): the
  field focused at the press is stored once, before the loop, and never
  blurred by it (UI-1201); the claim waits while a field holds typed text, a
  confirm-then-edit is open (`asking`), the context menu or any dialog is
  open, and gives up after 3 s with `busy_edits` (the editor's own edits,
  not `busy`, which is the core's lock: UX-1201). Back pressed meanwhile
  waits for the whole press (`reviewPress`, ERR-1203); a press cut by a
  teardown says `left_before_action`. The menu's entries and `restore` refuse
  while the call is out, and a refused restore keeps the history whole. The
  backstop's release branch is `dropForeign` (coreaction.test.ts). Allowing
  an AI's folder request asks `mayLeave` before the switch (HUNT-1201).
  Intruders of `app/e2e/audit-r13-ed.e2e.ts`, each acting while the earlier
  edit's answer is held: `prepare-typing` (with and without Enter),
  `prepare-half-typed`, `prepare-menu`, `prepare-dialog`, `prepare-confirm`,
  `prepare-leave`, `own-slow-edit`, plus the folder request with a failed
  save, a footprint being drawn and a Revert out. `gate.scan.test.ts` counts
  listeners per file, receiver and event in every shape, requires the gate
  first in each gated handler, counts toast actions of every shape and lists
  every `openId =` and `libraryChanged` use in App.svelte with its reason.
- A toast action after its editor is gone (round 14, HUNT-1302): every
  editor toast whose button edits the job is one of the editor's own
  (`ownToasts`, closed in `onDestroy`) and names the job in its title; the
  panel's `current()` answers null once the editor is destroyed. Show the
  Job tab's "keeps the result stored earlier" toast, then: an unrelated edit
  (it stays), Back (it is gone at once, not by its timer: hover it first),
  Back and another job opened (no toast, the left job's stored result
  unchanged), the dock moved to Results (its button still stores).
  `app/e2e/audit-r14-ed.e2e.ts`.
- The prepare phase says what held it (round 14, UX-1301, TEST-1301): with
  the edits saved and only a menu, dialog or question open at the deadline
  the notice is `busy_open`, else `busy_edits`; a dialog opened and closed
  before the press holds nothing (`modalcount.ts`, its release counts
  once). Revert all refused is titled in the plural (`err.action.revertAll`,
  UI-1301). `gate.scan.test.ts` lists every `await confirm(` of the editor
  by its function (inside `asking`, or passive with a reason), requires
  `asking`'s `finally`, and refuses a spread inside a `notify(` literal
  (TEST-1303, TEST-1305). A test whose steps inside the 3 s budget are
  wall-clock sets the dev build's `window.__e2e.prepareMs` (TEST-1306).
- The editor is live again after every transaction (round 19, UI-1801):
  after the banner's Revert, Revert all, the AI tab's Revert, Ctrl+Z /
  Ctrl+Y through the core and the offer put-back, a real mouse click on a
  wall selects it and a 3D view button reacts. `inertBut` sets every child
  on each update (off opens all, whatever `keep` names). E2E presses here
  use `page.mouse.click` on a point no other element covers, never
  `dispatchEvent` (it reaches inert elements) and never a swallowed click
  failure. `inertbut.test.ts`, `app/e2e/audit-r19-b.e2e.ts`.

## 16. Huge but valid jobs reach every view (@arch, @ui)

Reviewers: arch, ui. Guards: `store::tests::summary::the_card_of_a_job_at_the_face_and_corner_limits_is_bounded`,
`thumbbox.test.ts`, `extent.test.ts` (scans app/src for spreads into
Math.min / Math.max and push), `planscale.test.ts` and the 200-building
test in `app/e2e/audit-r6-ed.e2e.ts` (the plan stays interactive, UI-501).

- A job at the limits (500 hand-drawn faces of 500 corners, 200 buildings)
  received as a bundle or saved by the AI: the library lists every job, the
  editor and the 3D view open it (ARCH-402).
- In such a job a click on a wall or an object only recolours the 3D view
  (`data-builds` on the 3D host stays the same; UI-602), and a zoom or pan
  step places only the labels in the window (`data-label-work` on the plan
  stays in the thousands; UX-602). Count work, not time: `planscale.test.ts`,
  `planlabels.test.ts`, and the 200-building and 500-face tests in
  `app/e2e/audit-r6-ed.e2e.ts`.
- A change log of large entries (notes near 1M characters, 50+ saves) stays
  at 50 entries and Revert all still returns to the version before the AI
  (ARCH-401).
- A small received bundle with a long history imports in under a second
  (HUNT-401).
- A bundle imported into a full library reads only each job's name and
  number, never a card or a roof (r25 ARCH-2401: 21 s into 20 large jobs);
  imports of one bundle at once each get their own "… (2)", "… (3)" name,
  picked and written under the one lock that picks the new id (HUNT-2403).
  Count work, not time. Guards: `bundle::tests`
  `an_import_into_a_full_library_calculates_no_roof`,
  `six_imports_of_one_bundle_at_once_get_six_names`; `open_files.rs`
  `a_copy_of_a_job_named_at_the_limit_keeps_a_name_within_it`; CLI
  `import_job.rs`; `audit-r24-b.e2e.ts` "a bundle imported again" (the
  notice names the number only when there is one, owner decision 6).
- A pipe, link or device in place of a lock file, the change log or
  `settings.json` never hangs a save and never writes outside the folder
  (HUNT-402, HUNT-403); a `settings.json` with a byte order mark loads
  (HUNT-404).
- A big job with one dormer the core cannot calculate (round 23, owner
  decision 3): the retries run per building group, so unrelated buildings
  never take that house's roof; over the budget the error stays and
  `retries_skipped` says so. Guards: `real_job_cases.rs`
  `unrelated_buildings_do_not_take_the_roof_of_a_house_with_a_bad_dormer`,
  `a_big_job_still_leaves_out_its_one_bad_dormer`,
  `a_job_over_the_retry_budget_keeps_the_error_and_says_so`,
  `a_job_of_1900_walls_makes_at_most_three_whole_job_runs`.
- A label of 30 000 characters in a tower, building, line or face from a
  library file: the editor opens at once (HUNT-2203, `audit-r23-b.e2e.ts`).

## 17. An entry that only says what it is (@arch, @ux, @test)

Reviewers: arch, ux, test. Guards: store tests
`an_ai_summary_that_reads_like_a_revert_is_a_change`,
`an_entry_is_a_recalculation_or_a_put_back_by_its_fields`,
`a_revert_counts_the_changes_and_the_ai_steps_it_undid`,
`t1401_a_put_back_reverted_by_itself_is_undone_and_counted`; bundle test
`a_received_log_keeps_its_reverts_and_put_backs`; MCP tests
`a_summary_that_reads_like_a_revert_is_undone_as_a_change`,
`revert_to_a_put_back_by_itself_brings_the_recalculation_back`;
`app/src/lib/live.test.ts` (quoted AI words in all four languages, no
component calls `entrySummary`); `app/e2e/audit-r15-kinds.e2e.ts`.

- An AI summary worded like Tectora's own sentences (`Reverted: …`,
  `Reverted 2 changes since: …`, `Stored result recalculated (Tectora …`,
  `Offer result restored (Tectora …`), in English or already in the UI's
  language: the banner, the history, the library card and the top bar show
  it as the AI's words in quotation marks, and Revert / MCP
  `revert_last_change` undo exactly that save (ARCH-1401). What an entry
  is comes from its fields (`kind`, `undid_from`, `restores`, the engine's
  actor), never from its text.
- Revert all over a mixed log (the AI's own revert, the user's revert from a
  second Tectora on the same folder, the user's put-back, engine and
  received entries): the history line counts changes, the "reverted too"
  notice counts AI entries only, and a revert that writes nothing reports 0
  (HUNT-1401, TEST-1401, TEST-1402).
- A Revert button is drawn on the entry the core will undo (store/revert/chain.rs
  `undone_by`, the one walk for `latest_undone`, the review's steps,
  `undone_ai` and `ActivityItem.undone`): never on an AI's own revert, and
  after A1 A2 Ar(A2) on A1; the user's Revert of one of several AI steps
  keeps the others in review (UX-1501, UX-1505, UI-1501). A revert whose
  `undid_from` names no entry (a received log, a hand-edited one) is read
  by time and blocks nothing before it (HUNT-1501, DANGLING). The AI's
  words inside a revert sentence are quoted unless the undone entry is
  found and is Tectora's own (ARCH-1501). Guards: store tests
  `a_users_revert_of_one_ai_step_keeps_the_review_of_the_others`,
  `the_latest_change_and_the_undone_marks_follow_one_walk`,
  `a_revert_naming_no_entry_is_read_by_time`; bundle tests
  `a_received_log_from_a_clock_ahead_keeps_its_links`,
  `a_received_revert_whose_version_was_left_out_still_leaves_the_change_before_it`;
  MCP `get_review_keeps_the_steps_the_user_did_not_revert`;
  `app/e2e/audit-r16-review.e2e.ts`.

## 18. Review state changed outside Accept / Revert (@ux, @arch, @test)

The change log is the only record of what is in a job, and the review reads
it one way: an AI change waits exactly while it stands (round 17 design A).
Anything that puts AI work back into the job, or takes it out, must be a
logged revert, and every view must use the one predicate (`store::waits`).

- Ctrl+Z right after Revert all, or after the AI tab's one-step Revert: the
  revert is taken back through the core (`take_back_revert`, logged), the
  banner comes back with the same steps, the rows are no longer muted, the
  file has the AI values; Ctrl+Shift+Z takes them out again, logged
  (UX-1601). Ctrl+Z over an AI's outside save is the banner's Revert from
  its oldest new entry, logged (design A3).
- An AI's own revert of its only step: no banner, no AI mark on the card;
  Revert all would write nothing and says "nothing to revert" (ERR-1601).
- A, B, the user's revert of B, Revert all: the revert-of-B row is not
  marked undone (UI-1601); the user's one-step revert names its step
  (UX-1603); `get_history` carries `undone` / `undid_from` (ARCH-1602).
- Three AI steps, the user's revert of one: the job stays in "changed by
  AI" (UX-1602); after Revert all it leaves.
- A job the AI created: no Revert on the creation entry, Revert all goes to
  the job right after the creation, the lone creation offers Delete job
  (HUNT-1601).
- A received log with one entry dated far ahead keeps distinct, increasing
  times and its links (HUNT-1602).
- Undo / Redo through the core name the newest entry the editor has
  applied (`seenTs`, round 18 design B): Undo, Undo, Redo, Redo over two AI
  saves ends with both in the job and waiting; two review Reverts then
  Ctrl+Z twice bring both back; an AI save that lands during the press is
  never reverted unseen (`revert_stale`, a note under the Undo title, the
  save arrives as its own step); an AI save while Revert is out comes in as
  a step whose Ctrl+Z is logged; Ctrl+Z pressed twice fast runs both
  (ARCH-1703, ERR-1704, ERR-1702, UI-1704).
- Delete job: an AI step that came in during the question is not deleted;
  the notice offers Restore; a failed delete reads the job again (UI-1702,
  UX-1703, HUNT-1706).

Guards: store tests `an_ais_own_revert_of_its_only_step_ends_the_review`,
`t1701_revert_all_over_an_ais_own_revert_ends_the_review`,
`an_ais_revert_of_an_accepted_change_is_a_step`,
`taking_back_a_review_revert_brings_the_steps_back`,
`a_revert_that_a_later_revert_swallowed_is_not_marked_undone`,
`the_creation_is_marked_and_the_ai_mark_follows_what_stands`; bundle test
`a_received_log_with_one_entry_far_ahead_keeps_distinct_times`; MCP
`get_history_marks_what_a_revert_undid`; `live.test.ts` "historyText of
reverts of AI steps"; `app/e2e/audit-r17-review.e2e.ts`; round 18 (editor):
store tests `undo_undo_redo_redo_over_two_ai_saves_brings_both_back`,
`an_undo_from_an_entry_refuses_when_a_newer_ai_change_came_in`,
`t1801_a_take_back_names_its_revert_even_when_the_newest_is_another_revert`,
`app/e2e/audit-r18-ed.e2e.ts`.

Round 18 (a revert is read by what it did, `store::revert_effect`):

- A1 accepted, the user's revert of A1, then the AI's `revert_to` of that
  revert: A1 is back, so the AI's entry is a step, the banner comes up and
  Revert all takes A1 out again (ARCH-1701). Also the AI's revert of the
  user's take-back, and a take-back over a later AI step (Revert all starts
  at the step it took out, never at the user's revert).
- The AI's revert of accepted work: the card has the AI mark and the by-AI
  filter lists the job while it waits (HUNT-1702).
- A Revert when the job already is as before (the user typed the old value
  back, the AI set and reset it): logged, the banner goes (ERR-1701).
- Undo / Redo chains: no summary reads "Reverted: Reverted: …"; the
  history says "AI change put back" / "AI change reverted" by
  `took_out` / `put_back` (ERR-1703, UX-1701).
- A write after a delete: an MCP change whose job was deleted meanwhile is
  refused (`not_found`), nothing is written, the job stays in the trash
  (ARCH-1702).

Guards: store tests `r18_*`, `t1801_*`, `t1802_*`, `t1803_*`; bundle test
`a_received_dangling_link_dated_ahead_is_moved_back_with_the_log`; MCP
`an_ais_take_back_of_the_users_revert_of_accepted_work_waits`,
`a_write_raced_by_a_delete_does_not_bring_the_job_back`; `live.test.ts`
"historyText by what a revert did"; `app/e2e/audit-r18-a.e2e.ts`.

## 19. The review by the job's version (@arch, @test, @errors)

- Random mixes of AI changes, AI reverts and take-backs, the user's
  reverts, Undo, Accept, Revert all and the editor's unlogged saves: Revert
  all always ends at the job the user last settled and keeps the unlogged
  edit; one Accept ends the review; an AI step that changes the settled job
  always waits; card, by-AI filter and banner agree (TEST-1801, ARCH-1802,
  HUNT-1803, ERR-1801).
- The AI takes a change out and puts it back exactly: no banner.
- A long foreign log (100 000 reverts naming missing times, in and out of
  time order) costs linear work (ARCH-1801).
- A received job's own user entries are the sender's, never "you"
  (UX-1801).

Guards: store tests `t1901_*` to `t1907_*` (t1905 seeded, `T1905_SEED` /
`T1905_RUNS` / `T1905_STEPS` for more), `t19_*`; bundle test
`a_received_log_keeps_its_reverts_and_put_backs`; `live.test.ts` "the
mixed revert sentence with n ≠ m", "actorLabel of a received user entry";
`app/e2e/audit-r19-a.e2e.ts`.

## 20. The review's baseline (@arch, @test, @errors, @ux)

- More AI steps in one review than the log keeps (50): an AI revert, the
  user's Revert all and Accept still see every change; accepted work is
  never taken out with no banner (ARCH-1901, TEST-1902).
- Revert all over an AI's revert of accepted work, then Ctrl+Z: the banner
  is back with the same steps (UX-1901, TEST-1901).
- The AI takes accepted work out, then makes and reverts another change:
  the banner lists the revert that took the accepted work out, and its
  figures are the settled job against now (HUNT-1901).
- A banner read that lands after Accept: its Revert all is refused as
  stale, nothing written (ERR-1905).
- Duplicate / new job from this roof of a job with a waiting AI change: the
  copy has the same banner and Revert all (UX-1905).
- The AI puts back a change the user reverted: the live status says "put
  back", not "reverted" (UX-1903).
- A job of an older Tectora (log, no baseline file), a damaged, linked or
  hostile baseline file, an older Tectora's unlogged save while the review
  waits (`revert_outside`), delete and restore of a job with a waiting
  review.

Guards: store tests `t2001_*` (`T2001_SEED` / `T2001_RUNS` /
`T2001_STEPS`), `t2002_*`, `t2003_*`, `t2004_*`, `arch1901_shape{1,2}_trim`,
`hunt1901_shape`, `t1905_long_mixes_cross_the_log_trim`, `y_*`; MCP tests
`a_put_back_by_revert_to_is_told_as_a_put_back`,
`a_review_past_the_log_trim_still_waits_over_mcp`; E2E
`app/e2e/audit-r20-review.e2e.ts`.

## 21. Reads that answer out of order, figures over the work bound, faces that touch themselves (@errors, @hunt, @ux, @ui)

Round 20 (HUNT-1903, ERR-1902 to ERR-1906, HUNT-1902, ERR-1901, UX-1902,
UI-1901). Check each:

- Hold the first answer of every shown read with `page.route` (library
  list, trash, a job's files, Export preview, `load_project`,
  `review_status`) while a newer one is asked: the older answer never
  replaces the newer one; Accept or Revert while a review read is out never
  brings the banner back; a failed history or review read keeps the banner.
- A job too complex to calculate: the review banner, MCP `get_review`,
  `store_result` and `update_job` leaving the draft answer within the work
  bound, and the editor opens the job without waiting for the review.
- A hand-drawn face whose bow-tie centre is clicked twice (also 0.5 mm off),
  an edge folded back along another, corners on one line: refused when new,
  warned about when stored; in a job without a building the warning is in
  `calc`'s job-level `warnings`.
- Ctrl+Z while corners are placed removes the last corner only.
- At 600x420 a real click on every field of the wall and dormer bars lands
  in the field (nothing sticky lies over it), in all four languages.

Guards: `order.scan.test.ts`, `latest.test.ts`, `results.test.ts` (faces
only), `keys.test.ts` (draftKey); core `snapshot::tests::the_review_figures_and_a_stored_result_stay_in_the_work_bound`,
`app_commands::no_app_command_calculates_a_roof_outside_the_work_bound`,
`check_cases::manual_face_crossing::*`; MCP `tests::bounds` (scan and heavy
job), `set_manual_refuses_a_face_that_touches_or_folds_over_itself`,
`calc_warns_about_a_crossing_face_in_a_job_without_a_building`;
`app/e2e/audit-r20-b.e2e.ts`, `editor-ux.e2e.ts` "corners being placed".

## 22. Calculations behind a tool, faces on each other, one key press more (@hunt, @errors, @ux, @ui, @test)

Round 21 (HUNT-2001, HUNT-2002, UX-2002, UX-2004, UI-2001, UI-2002,
OPENFAIL, TEST-2001 to TEST-2012; ERR-2001's class is section 20 plus the
line below). Check each:

- Every core function a tool or app command calls that calculates the roof
  inside (`bare_roof`, `position::place` / `placement` / `placements`, a
  host roof), not only the direct kernel calls: on a job too complex to
  calculate it answers within the work bound, and a wrong kind, index or
  distance answers at once, before any roof (MCP `place_item`, the dormer
  dialog's `item_placement`, the distance fields' `place_item`).
- Two hand-drawn faces on each other (the same face twice, one inside
  another, a sliver at an edge, faces sharing an edge), and a hand-drawn
  face over the calculated roof: a warning, a note, nothing; the areas never
  change; in a job without a building the warning is job-level, marks the
  Results tab and is in the CLI's `--summary`. A job without hand-drawn
  faces never gets one of these kinds (every DACAD case).
- A corner touching the middle of another edge (a T touch), also 0.5 mm off.
- While corners are placed, one press more than there are corners
  (Ctrl+Z, Redo with a redo step waiting, Backspace) and Delete do nothing;
  picking a drawing tool ends the selection, so no wall is deleted.
- An empty section heading (Results and Postup of a job of faces only);
  a bar tip at the reference size 1360x860 in all four languages, whole.
- A review read that fails at the open, once and always: the retry brings
  the banner and the AI tab, or a notice says the review could not be read.
- Accept is sent up to the newest step the banner's review lists, also when
  the history read is older than the review read.
- Another program (an older Tectora, a sync tool, a hand edit) saves the job
  while an AI review waits: Revert all keeps that edit or refuses, never
  removes it silently (ERR-2001).
- A guard test must fail with its guard removed: hold the answer it orders,
  switch file events off (`**/__events` answered empty) where a later read
  would hide the stale one, keep a toast open under the pointer when it may
  only go by a read, and never end with a fixed wait.

Guards: core `position::tests::an_object_that_does_not_exist_is_refused_before_the_roof_is_calculated`,
`work_bound_entries::placing_an_object_on_a_job_too_complex_answers_too_complex`,
`app_commands::no_app_command_calculates_a_roof_outside_the_work_bound`
(placing tokens), `check_cases::manual_faces_overlap::*`,
`dacad_cases::no_case_without_hand_drawn_faces_gets_a_hand_drawn_face_warning`;
MCP `tests::bounds` (place_item, scan); CLI
`calc_cli::the_summary_carries_the_job_level_warnings_of_a_job_of_faces_only`;
vitest `keys.test.ts` (draftKey at 0 corners, Delete), `results.test.ts`
(UI-2002, HUNT-2002 texts), `reviewstatus.test.ts` (acceptTs);
`app/e2e/audit-r21-b.e2e.ts`, `editor-ux.e2e.ts` "one press more",
`audit-r20-review.e2e.ts` (TEST-2001), `audit-r20-b.e2e.ts` (ERR-1906,
ERR-1905, UI-1901), `audit-r19-b.e2e.ts` (HUNT-1805).

## 23. Objects stay on the roof (@ux, @hunt, @test)

Jakub 2026-11-28: a roof window and similar things must not go outside the
roof (core `edit::onroof`). Check each way an object moves:

- Click placement at the roof's edge (window, chimney, opening), drag over
  a verge or the eave, arrow nudges, a copy, a turn and Align, a typed corner,
  width, depth or rotation, a typed distance (`place_item`), and every MCP
  write (`set_openings`, `transform_items`, `place_item`): refused with the
  localized reason, the object stays where it was, the field shows its
  stored value.
- A job that already has an object off the roof (an old job, walls moved
  from under it): other edits, its chimney top and Undo go on; moving it
  onto the roof works.
- A corner exactly on the eave or a verge is on the roof; a job whose roof
  does not calculate refuses nothing.
- Undo and Redo put an object back where the job had it, also off the roof
  (an old job; ERR-001 of review 2026-11-28): the restore saves, and so does
  every later edit. The editor's save sends the restored objects
  (`check_write_restoring`); MCP writes stay judged as always.

Guard tests: `edit::onroof::tests`,
`commands::tests::a_save_and_the_editor_refuse_a_chimney_put_off_the_roof`,
MCP `more::tests::no_tool_puts_a_window_chimney_or_opening_off_the_roof`
and `a_window_a_job_already_has_off_the_roof_can_be_moved_onto_it`,
`app/e2e/object-editor.e2e.ts` "objects stay on the roof",
`app/e2e/objects-undo.e2e.ts` (Undo across an off-roof object),
`commands::tests::a_save_after_undo_does_not_judge_the_restored_object_again`,
`app/e2e/objects-held.e2e.ts` (a second box value while the off-roof answer is held).

Towers (round 22, Jakub 2026-11-30): a tower's shaft is no roof.

- A window, chimney or opening over a shaft, and a dormer that runs into
  one (by placement, `add_dormer`, `transform_items` or a typed value):
  refused with the localized reason (`dormer_in_tower`). A stored job that
  already has such a dormer opens, calculates and lists `objects_overlap`.
- A chimney 5 cm over the eave is off the roof, 1 cm is not.
- A chimney a few millimetres longer than the ridge under it: the figures
  stay as the core gives them and `line_length_negative` names the code.
- Plan labels (face tags, Postup face numbers) never land on a tower.
- A tower whose roof does not calculate marks the library card as partly
  calculated, and the per-material lines subtract what lies under a shaft.
- A tower's base under the roof is found from the shaft's side samples
  (a ridge under the shaft away from its corners and axis).

Guard tests: `edit::onroof::tests::a_dormer_running_into_a_towers_shaft_is_refused`,
`a_chimney_five_centimetres_over_the_eave_is_off_the_roof`, MCP
`tests::input::a_dormer_into_a_towers_shaft_is_refused`, `check_cases.rs`
`a_dormer_running_into_a_towers_shaft_is_an_overlap` and
`a_chimney_a_few_millimetres_longer_than_the_ridge_is_warned_about`,
`tower/host_roof.rs` `a_ridge_under_the_shaft_above_the_towers_base_is_a_warning` and
`tower/lines.rs` `one_materials_lines_equal_the_totals_with_a_shaft_over_the_ridge`,
`store::tests::summary::the_listing_marks_a_job_with_an_uncalculated_tower_as_partly_calculated`,
vitest `planlabels.test.ts`, E2E `audit-r22-b.e2e.ts`.

Round 23 (owner decisions 1, 2, 6 and 7 of 2026-11-30): both ways and the
whole history.

- A new or moved tower over a chimney, window, opening or dormer (the tower
  dialog's OK, `set_tower`, a move or copy of the building): refused with
  `tower_over_object`, naming the object, beside the dialog's OK.
- A job that already has such an overlap: any edit passes unless the overlap
  grows (move, turn, copy, material, a narrower dormer); widening a dormer
  into the shaft is refused, also by a few tenths of a m².
- Undo and Redo are never refused: the restored dormers and towers travel
  with the save (`RestoredObjects`), like windows and chimneys.
- Delete on a tower asks first, with its number and name, like a dormer.
- A label over 200 characters in a library file is cut on load with a
  notice (`labels_cut`), and the editor opens at once.
- The breakdown names each chimney, opening and tower shaft; a face whose
  cut is not told apart per object names no row.

Guard tests: `edit::onroof::tests` `a_tower_set_over_an_object_is_refused_and_names_it`,
`a_stored_overlap_of_a_dormer_and_a_shaft_keeps_the_job_editable`,
`a_stored_overlap_of_a_chimney_or_window_and_a_shaft_does_not_block_a_move`,
`a_dormer_just_reaching_into_a_shaft_is_refused`; `commands::tests`
`undo_puts_a_dormer_back_into_a_shaft_it_already_stood_in`,
`undo_puts_a_tower_back_over_a_chimney`, `the_tower_dialog_refuses_a_tower_over_a_chimney`;
`input_checks::the_dormer_bar_check_names_the_tower`; MCP `input_tests`
`a_tower_over_a_chimney_is_refused`, `a_stored_dormer_under_a_tower_stays_editable`;
`js_round_trip::a_library_job_with_a_huge_label_opens_with_it_cut_and_says_so`;
`export::tests::the_breakdown_names_each_chimney_and_tower_shaft`; vitest
`r23b.test.ts`, `gate.scan.test.ts` (`deleteTower` asks inside `asking()`);
E2E `audit-r23-b.e2e.ts`.

Round 24: the rule holds on every path.

- A tower over the back of a deep dormer (its roof runs metres up the slope
  from its front walls): refused like one over its front.
- A building moved, turned or copied with its tower onto another building's
  chimney: `transform_part` itself refuses it with the save's answer, so the
  editor never adopts a job it cannot save.
- Two writers at once (the app's save, a second MCP client) whose merged job
  puts a tower over an object: the merge is judged too and refused.
- A second object moved a little into a shaft that another object already
  overlaps more: judged against its own overlap. The dormer bar keeps a
  stored overlap editable.

Guards: `edit::onroof::tests` `a_tower_over_the_back_of_a_deep_dormer_is_refused`,
`a_second_chimney_moved_a_little_into_a_shaft_is_refused`; `commands::tests`
`a_building_moved_with_its_tower_onto_another_buildings_chimney_is_refused`;
`input_checks::the_dormer_bar_keeps_a_stored_dormer_in_a_shaft_editable`; MCP
`tool_coverage::a_tower_merged_onto_a_chimney_saved_meanwhile_is_refused`;
`js_round_trip::every_long_label_kind_is_cut_on_load`, MCP
`tool_coverage::mcp_says_cut_names_are_cut_not_that_offer_figures_are_lost`.

## 24. A bug report leaves the computer (@arch, @errors, @test)

Guards: `crates/tectora-core/tests/bugreport_cases.rs` (`leaving_the_customer_out_blanks_name_and_address_everywhere`,
`control_and_bidi_characters_never_reach_the_report`, `each_include_flag_leaves_its_entries_out_and_the_report_says_so`),
`crates/tectora-core/tests/outbox.rs` (drain stops at the first offline error, a `local` entry is never uploaded without
force, a sidecar `next_try_ms` far ahead is due, two drains keep every `sent.jsonl` line),
`crates/tectora-relay/tests/relay.rs` (one deadline for POST, redirects and body; a dripping answer ends `offline`; the key
is hidden in `Debug`), `crates/tectora-core/tests/app_commands.rs` (report commands use `try_lock`, the drain survives a
poisoned lock and a panic), `integrations/report-relay/test/relayscript.test.mjs` (refused GitHub calls are recorded as `error:<status>`; a
failing first write leaves one Drive file and at most one issue). Round 22: `relayscript.test.mjs` (no `GITHUB_REPO` or a
public one: no issue; every issue field cleaned), `bugreport_cases.rs` `r22_*` (summaries, notes, paths and file names
without the customer), `outbox.rs` `r22_*` (an AI's report is held; `bad_key` after an update; unreadable on Send now),
`crates/tectora-mcp/src/tests/relay.rs` (MCP never sends a held report; unknown job id refused), E2E `bugreport.e2e.ts` (a held relay never
holds the dialog; the AI's report waits in the list with Send). Round 23: `bugreport_cases.rs` `r23_*` (revert reason,
an earlier customer, the customer inside the job name, the editor copy's own customer, the app's notices / steps / screen
name), `outbox.rs` `r23_*` (a sixth held report refused, held reports leave the app's room, a damaged report never hides
the relay's code, a claim of a process that is gone is taken over at once, a live claim is `busy`, the list says what a
report includes), `tests/relay.rs` `r23_*` (5 held per AI; the no-relay note), vitest `reportr23.test.ts`, E2E
`bugreport.e2e.ts` round-23 block (held row shows description and contents, Send now leaves it, the library pill opens
the list, 600x420 Send now twice, Discard the AI's reports, focus after a row's Send). Round 24 (ARCH-2302): a held
row's description ends in "…" when cut and opens to the whole text before its Send (vitest `r24b.test.ts`, E2E
`bugreport.e2e.ts` "r24 ARCH-2302").

For every report made from the app and from MCP, check the ZIP and the send:

- Unticking "customer data" (the default, in the app and over MCP) blanks the customer and address in the job and the
  change log and replaces every spelling of them in the change-log summaries and reasons, the job name and notes;
  drawings not packed are listed as `file-<n>.<ext>`. The issue never carries the job name or the reporter's name
  (`meta` has neither; they are in the ZIP).
- The relay opens issues only in a private `GITHUB_REPO` (no default; GitHub is asked). An AI's `create_bug_report` is
  `held`: no MCP tool and no background drain sends it, only the colleague's Send in the app; the live status names it.
- The report dialog never waits for the network: it closes once the report is queued, and the outcome is a toast.
- Unticking the technical record drops steps and notices from `report.json`, not only from the UI.
- A ticked part that could not be packed (refused attachment, unreadable history, oversize snapshot) is listed in
  `left_out` with a reason code, and `included.<part>` is false.
- Absolute paths in every string and in the log tails become `<library>`, `<reports>` or `<home>`; control and
  bidi characters never reach `report.json`.
- A report made without a relay key stays `local`; only an explicit Send now uploads it.
- A permanently refused report is `failed` with its code and "Save as", never announced as waiting.
- A send that hangs or dribbles its answer ends at the single deadline, and a drain never blocks create or send-now.
- A second send of the same id creates no second Drive file and no second issue.
- Without the customer, every free text of `report.json` the app adds (notices, steps, screen name) is scrubbed with the
  same names as the job; the editor's unsaved copy adds its own customer to those names.
- An AI cannot crowd out the colleague: at most 5 held reports, never counted against the colleague's room; the list
  offers "Discard the AI's reports". A held row shows the description and what it contains before its Send; Send now
  never sends a held report. A build without a relay never promises a Send it does not offer.
- Send now's answer matches what happened: never "nothing was sent" after a report went, never "discard it" for a
  report another process is sending (`busy`) or one whose send was cut by quitting the app (taken over at the next
  start, not after 15 minutes). Inside the open list the answer is a status line, not a toast over its buttons.
- An AI discards only the reports an AI made (`not_yours` for the colleague's, owner decision 3 of r25) and the app
  hears its summary; a `held.lock` that is a folder or dated in the future never blocks the AI's reports for good; a
  description's line breaks are spaces on the held row. Guards: `outbox.rs` `r25_an_ai_discards_only_the_reports_an_ai_made`,
  `r25_a_held_lock_folder_or_from_the_future_is_taken_over`; MCP `tests::relay`
  `an_ai_discards_only_its_own_reports_and_the_app_hears_the_summary`; `bugreport_cases.rs`
  `one_line_of_a_description_keeps_its_words_apart`.
- "Sent" is told only from proof of a send (the sent log), never from a report's absence in the queue; an outbox
  folder that cannot be read is an error, not an empty queue; a report gone without a sent line is told as not
  confirmed, never with the thanks (ERR-003 of review 2026-12-12-e839d81). Guards: `outbox.rs`
  `an_unreadable_outbox_folder_is_an_error_not_an_empty_list`, `the_queue_view_tells_a_sent_report_from_one_that_is_only_gone`;
  vitest `reportproof.test.ts` "ERR-003", `reportsending.test.ts` "a report in neither list is not told as sent".
- The proof of a send is kept before the report is removed: when the sent line cannot be written the report stays
  queued with the receipt in its sidecar (listed sent, counted nowhere, never uploaded again) until a pass writes the
  line; a sent log that exists but cannot be read is an error, and a failed read of the queue ends the "sending" sign
  with a warning, never zero counts (review fix79). Guards: `outbox.rs`
  `a_report_the_relay_took_keeps_its_proof_when_the_sent_line_cannot_be_written`,
  `the_counts_of_an_unreadable_outbox_are_an_error`; MCP `tests::relay`
  `the_drain_pass_tells_no_counts_from_an_unreadable_outbox`, `the_drain_pass_takes_a_poisoned_lock_over_and_sends`;
  vitest `reportproof.test.ts` "fix79 note 3".
- A report a run decided not to try carries a reason the UI can read: parked behind another's `rate_limited` or left
  after an `offline`, its `last_error` is that code (no attempt counted), so the "sending" sign ends at once (ERR-001).
  Guards: `outbox.rs` `a_report_parked_behind_a_rate_limit_carries_the_reason`,
  `a_report_left_behind_an_offline_failure_carries_the_reason`; vitest `reportproof.test.ts` "ERR-001".
- What Send now did not reach is "sent later automatically" only when the background pass takes it by itself
  (`not_started`); failed, local, held and backed-off ones are `not_tried`, and Send now wakes the drain (ARCH-001).
  Guards: `outbox.rs` `not_started_counts_only_what_the_next_background_pass_takes`; vitest `reportproof.test.ts`
  "ARCH-001"; scan `the_drain_retries_soon_behind_send_now_and_uploads_are_announced`.
- A "being sent" mark is read again: when the list opens, every 5 s while a row says it, and an older answer never
  replaces a newer one (ARCH-002). Guard: vitest `reportproof.test.ts` "ARCH-002".
- A report sent while the report list is open is told in the list's status line (a live region), or by a toast when
  the list closes because nothing is left (ERR-004). Guard: vitest `reportlistopen.test.ts`.
- The drain thread's loop and pass are tested code (`reports::drain_loop` / `drain_pass`): a report queued behind Send
  now goes within seconds, a panicked pass is followed by the full minute; the app's shell only wires them, and scans
  read code without comments (TEST-001, TEST-007). Guards: MCP `tests::relay`
  `a_report_queued_behind_send_now_goes_right_after_it`, `the_drain_loop_survives_a_panicked_pass_and_waits_long_after_it`;
  `app_commands.rs` `code_only_drops_comments_and_keeps_code`.
- One Send answer for the app, the bridge and the MCP tool (`outbox::send_answer`), so `not_started` / `not_tried`
  reach every caller (TEST-002). Guards: `outbox.rs` `the_send_answer_carries_not_started_only_when_some_were_left`;
  MCP `send_bug_reports_answers_not_started_and_not_tried`.
- Inert controls of a row being sent (Send, Discard) are clicked with the real mouse in E2E, and the dialog's sending
  toast keeps its size, start time and stickiness (TEST-003, TEST-004, TEST-010). Guard: E2E `bugreport.e2e.ts`
  "review 2026-12-12" block.

## 25. Roof faces cut by a neighbouring building (@math, @hunt, @test)

Guards: `edit::probe::tests::a_face_starting_with_corners_on_one_line_keeps_its_plane`,
`input_checks::a_shed_dormer_beside_a_lower_offset_wing_finds_the_roof_under_it`,
vitest `dormers.plane.test.ts`.

A face of a joined roof often starts with several corners on the join, on
one line in plan and nearly on one line in 3D (float32 corners differ by
0.25 µm). Anything that reads a face's plane, slope or height (dormer and
chimney placement, the dormer bar's front wall, snapping, labels, 3D) must
take it from the whole face (Newell normal), never from the first corners.
Try: a house with a lower wing set off at its gable (Vacková job: wing
0.89 m north, eaves 0.75 m lower), a shed dormer on each slope with its
cheek on the wing's wall, placed by click in the plan and over MCP
`add_dormer`; the front wall height must be the eave over the roof at the
wall, never kilometres.

## 26. A value the bar hides still counts (@ux, @ui, @math)

Round 24 (UX-2301, owner decision 1). Guards: vitest `walltype.test.ts`
(the Gable switch and the half-hip untick go through `gablePatch` /
`halfHipOffPatch`), E2E `audit-r24-b.e2e.ts` "pitch breaks on a gable".

A field the bar hides for the wall's current type (breaks on a gable, a
half-hip on an eave) must not stay in the file and change the roof unseen. Switch every wall type with the field set, from
the bar, the context menu and MCP: the switch clears it (Undo brings it
back), or the bar keeps showing it with a way to remove it. A stored one
from a file or an AI save is shown and can be removed.
Round 25 (UX-2402): a gable's half-hip takes its wall's material, so the
Material select and its "to all" button show on a half-hip gable too
(E2E `audit-r25-b.e2e.ts` "UX-2402").

## 27. The app's merge with an outside save keeps the save's rules (@errors, @hunt, @test)

Round 25 (ERR-2403, owner decision 5). Guards: E2E `audit-r25-b.e2e.ts`
"ERR-2403" (the held save's conflict path, the reload path after a failed
save, Undo offered beside Try again), vitest `wallrules.test.ts`.

Unsaved edits merged with an AI's save must pass the same checks a save
makes (objects on the roof, towers over objects, the wall rules), or every
save after it fails while the plan shows a roof the file does not have.
Try: an edit waiting to be saved (hold `save_project_checked`) or a failed
save, then an MCP write that conflicts with it at one spot; the saved
version must win, the user be told, and a later edit reach the file.

## 28. Keys and focus that follow the user, not the last field (@ux, @ui, @test)

Round 25 (UX-2401, UI-2402, HUNT-2408). Guards: vitest `wallstep.test.ts`,
`modalcount.test.ts`, E2E `audit-r25-b.e2e.ts` "UX-2401", "UI-2402",
"HUNT-2408".

A key that steps, closes or confirms must act on what the user meant: the
wall step keeps the field the user started from over a wall where it is
disabled (pitch over a gable); a dialog an AI opens over the user's dialog
takes the focus, and only the top dialog takes Escape and Tab; Escape that
takes typing back also takes back its "typed" state (Enter while drawing).
Try every keyboard pass over a wall type that disables its field, two
stacked dialogs, and type-then-Escape-then-Enter in each field.

## 29. Fixed controls never cover the scrolled ones (@ui, @hunt, @test)

Round 25 (UI-2401, HUNT-2409, UI-2407, UI-2403, UI-2404). Guards: E2E
`audit-r25-b.e2e.ts` "UI-2401", "HUNT-2409", "UI-2407", "UI-2403",
"UI-2404".

A control kept in view (Delete corner, the AI settings card, the plan's
hint line) sits beside what scrolls or moves, never over it: hit-test the
centre of every control of a long row (three pitch breaks, cs and de at
1360x860, the strip at 960x540), the wall navigation under an AI card,
the review's change notes at 600x420, and the library's columns with one
job's 400-character texts and a row selected. A line that is recalculated
keeps its place while it waits.

## 30. A count is a whole number (@ui, @test)

Round 25 (UI-2406). Guards: vitest `numeric.counts.test.ts`, E2E
`audit-r25-b.e2e.ts` "UI-2406".

Every field that counts things (sides, segments, copies) sets `integer:
true`: 5,5 is refused on the field, never sent to the core (an
"unexpected error") nor rounded quietly.

## 31. An edit that waits for the core is made on the item as it is at its turn (@errors, @hunt, @ui, @test)

Round 26 (ERR-2501, HUNT-2501, HUNT-2502, UI-2502). Guards: E2E
`audit-r26.e2e.ts` (all with `check_wall_rules` held by `page.route`),
vitest `modalcount.test.ts` "the dialog stack paints in its order".

A value typed and then a second press inside the check's answer time:
the second change is worked out from the wall as the first left it (a
break height, then its pitch, Add break or the half-hip pitch), never from
the bar's props at the press; a wall found by its index at the press is
found again by the wall count, else by its start, else the edit ends
quietly (type an eave, then Delete corner); "to all" after a refused typed
value does nothing. Try each with the check held, then released. A dialog
opened later (an AI's folder request over Settings or Report a bug) is the
one painted on top at its own centre, not only the one with the keys.

## 32. A network send gets the time its size needs on a slow line (@errors, @arch, @test)

Dad's bug report with drawings never arrived (2026-12-05): every try was
cut at the run's 120 s budget and logged only `offline`. Guards:
`tectora-relay` unit test `a_sized_deadline_grows_with_the_body_and_never_shrinks_the_base`
and `tests/relay.rs` `a_sized_deadline_outlasts_a_short_base_for_a_slow_relay`.

Any upload or download in the background: work out the deadline from the
size at a slow rate (256 kbit/s), let a run budget decide only whether a
transfer starts, and log the reason of a failure (timeout, tls, dns,
connect, status) with the size and the time, never only a code.

## 33. A key or a tool switch acts only where the user is (@ux, @ui, @test)

Toolbar check 2026-12-12 (U1, U2, U3). Guards: vitest `gate.scan.test.ts`
"no window-level key listener acts behind an open dialog", E2E
`toolbar.e2e.ts` "U1", "U2", "U3".

A key pressed in a dialog never reaches what lies behind it: Enter on the
dialog's Cancel, Escape and Backspace leave a footprint being drawn alone,
and Ctrl/Cmd+Z in a dialog undoes no field behind it (the browser's text
undo is one stack for the page: refuse `historyUndo` outside the top
dialog). Every window-level key listener asks `dialogOpen()`
(`modalcount.ts`). A switch between two tools that collect points (roof
line, manual face) starts with no points. Try each with a footprint or a
draft half drawn and a number typed in a bar just before.

## 34. A building's edit takes what stands on it, and the roof it reads is bounded (@math, @arch, @errors, @test)

Review 2026-12-12-e3990e2 (MATH-001, MATH-002, ERR-001, ERR-002, ARCH-001,
ARCH-002). Guards: core `edit::transform` tests
"a_window_over_a_wall_line_follows_its_building_through_two_mirrors",
"every_edit_of_a_building_takes_the_same_windows",
"a_window_on_a_flat_roof_is_mirrored_onto_its_image",
"a_window_on_the_north_face_mirrored_with_its_building"; `commands` tests
"a_building_of_a_job_too_complex_is_deleted_with_its_objects_judged_by_the_plan",
"a_mirror_of_a_job_too_complex_is_refused_and_a_move_goes_by_the_plan",
"a_replacing_roof_is_put_in_place_by_the_core",
"a_job_too_complex_keeps_a_window_with_the_building_it_stands_on",
"a_building_that_cannot_be_roofed_is_edited_with_the_plan_flag";
`edit::transform` tests "every_edit_of_a_building_takes_what_its_delete_removes",
"a_window_judged_by_the_plan_goes_by_its_corner",
"objects_on_a_roof_that_fails_are_judged_by_the_plan_and_flagged",
"a_replacing_building_keeps_its_typed_lengths"; `work_bound_entries.rs`
"deleting_a_building_of_a_job_too_complex_answers_with_the_objects_judged_by_the_plan";
MCP `bounds.rs` "deleting_and_transforming_a_building_answer_within_the_bound_on_a_heavy_job"
and the scan `every_roof_calculation_of_a_tool_is_bounded` with its own
test "the_scan_takes_a_call_only_inside_the_bounding_closure"; edit parity
cases `transform_part` with `with` (and without, the drag's drawing),
`put_in_place_of`; vitest
`adopt.test.ts`; E2E `toolbar.e2e.ts` "Delete building removes the job's
only roof opening".

- Mirror with objects: a building with windows on a north or hip face, in
  the eave overhang (corner outside the walls) and on a flat roof; mirror
  it twice: the job comes back, the roof area does not change, each
  window covers the image of its outline after one mirror. Then move,
  turn, copy and delete it: the same objects of every kind (dormers,
  chimneys, windows, openings) go with it every time (the face they stand
  on, the plan only for an object on no face), also a chimney or opening
  in the eave overhang; on two joined or nested buildings no object goes
  with both. Judged by the plan a window counts by its corner, never by a
  level rectangle that can reach over a neighbour.
- Delete cascade: delete the building that carries the job's only roof
  opening, window, chimney or tower: the saved file has none left, the
  editor shows none, Undo brings them back. An answer of the core leaves
  an emptied list out; a missing list is empty.
- Replace in place: the replacing roof is placed by the core
  (`put_in_place_of`), never in TypeScript: corners at an exact half
  millimetre (9.9995) land where MCP puts them, and a typed 8 x 5 roof
  stays 8 x 5 (the shift is rounded, not each corner).
- Work bound of every new calculating entry: any command or tool that
  reads the roof (delete cascade, a building's transform, a question
  before a delete) runs inside `work::calculate` (MCP: `Server::bounded`
  too) and answers on a job too complex to calculate (`TECTORA_WORK_LIMIT`
  low): Delete building still deletes (objects by the plan, said), a
  mirror is refused `too_complex`, a move goes on by the plan. A roof that
  fails for another reason (an all-gable building) is said the same way.
  Register the call in the scan tests; the scan takes a call only inside
  the bounding closure.
- To do (owner): a roof window whose width crosses a hip, valley or ridge
  is not mirrored onto its image and a second mirror does not bring it
  back (MATH-003): a window is placed by its corner on one face, so the
  image of one drawn across a roof line has no anchor on the image of
  that face. No rule decided yet.
A run budget never cuts a started upload short, and a transfer whose fixed
deadline does not fit in what is left of the budget is not started
(`NotStarted`, untouched), so a cut deadline is never recorded as the
report's own `offline` with a backoff (ARCH-003 of review 2026-12-12).
Guards: MCP `tests::relay` `an_mcp_run_starts_no_upload_whose_deadline_does_not_fit`,
`a_run_with_under_two_seconds_left_starts_no_upload`,
`a_sized_upload_starts_with_just_over_two_seconds_left`.
