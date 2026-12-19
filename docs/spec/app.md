# Input, data, parity and product rules

Precedence and the rule format are in [`README.md`](README.md).

## INP: untrusted input

### INP-001 Limits are checked before anything is calculated or written

Job files, bundles, Tauri commands and MCP calls are untrusted. Ids, counts,
sizes and coordinate ranges (`model::MAX_COORD`, `model/limits.rs`) are
checked first; everything after runs inside `model::guarded`.

- Status: enforced
- Kind: invariant
- Source: `AGENTS.md` rules; lessons 2026-11-02
- Oracle: `crates/tectora-core/tests/invariants.rs::huge_coordinates_are_rejected`
- Oracle: `crates/tectora-core/tests/schema.rs::unknown_keys_are_bounded_and_never_reach_the_calculation`
- Oracle: `crates/tectora-core/tests/input_checks.rs`

### INP-002 The wall rules run on every write

No pitch break on a plain gable, none at or below the eave or the half-hip,
no half-hip below the eave. One core check (`edit::wallrules`) refuses a
write that introduces a violation, from the app, the bars, apply-to-all, MCP
and merged saves. A stored violation only warns, and Undo back to it is
never refused.

- Status: partial ("at" the eave is accepted on main: audit 2026-12-13
  HUNT-001)
- Kind: decision
- Source: owner decision 2026-12-01
- Oracle: `crates/tectora-core/src/edit/wallrules.rs::each_rule_a_write_introduces_is_refused`
- Oracle: `crates/tectora-core/src/edit/wallrules.rs::a_stored_break_passes_an_unrelated_edit_a_move_and_a_copy`

### INP-003 Metadata never refuses the roof

Fields that are not roof input (evidence, stored results, timestamps) have
limits on their counts only. Their values never stop a job from opening or
calculating.

- Status: partial (the oracle covers the evidence values; stored results
  and timestamps have no test of their own)
- Kind: decision
- Source: lessons 2026-11-03 and 2026-12-05
- Oracle: `crates/tectora-core/tests/evidence_cases.rs`

### INP-004 Every calculation an app command or MCP tool starts is bounded

The work is counted, not timed (`work::LIMIT` steps), so a job gives the
same answer on every machine; over the bound the calculation ends with
`too_complex`. Tectora's own roof core (`tectora-roof`) counts its steps
the same way: every loop of its sweep, faces and join whose length depends
on the input counts them, `own` charges them to the same bound, and a job
over it under `Engine::Own` ends with `too_complex` as on the port's path,
without a second calculation. The count never changes a roof that
finishes. A roof with as many objects as the limits allow, each standing
apart (500 dormers, or 250 dormers and 250 chimneys, on one roof), finishes
under the bound by the own core. Its indexes by place hold a bounded
number of entries whatever the boxes, so a job inside the limits whose
faces span many squares (200 buildings of 120 m) is held in bounded
memory too.

- Status: enforced
- Kind: invariant
- Source: Fable decision (audit 2026-11-21); for the own core Fable decision 2026-12-18
- Oracle: `crates/tectora-core/tests/app_commands.rs::no_app_command_calculates_a_roof_outside_the_work_bound`
- Oracle: `crates/tectora-core/tests/work_bound.rs::ordinary_jobs_stay_far_below_the_bound`
- Oracle: `crates/tectora-core/tests/own_bound.rs::hostile_jobs_stop_at_the_bound_on_the_own_core`
- Oracle: `crates/tectora-core/tests/own_bound.rs::ordinary_jobs_stay_far_below_the_bound_on_the_own_core`
- Oracle: `crates/tectora-core/tests/own_bound.rs::the_count_changes_no_roof_that_finishes`
- Oracle: `crates/tectora-core/tests/own_bound.rs::five_hundred_dormers_on_one_roof_finish_under_the_bound`
- Oracle: `crates/tectora-core/tests/own_bound.rs::dormers_and_chimneys_by_the_hundred_finish_under_the_bound`
- Oracle: `crates/tectora-core/tests/own_bound.rs::no_degenerate_input_panics_the_own_core`
- Oracle: `crates/tectora-core/tests/own_bound.rs::an_estate_of_large_buildings_is_held_in_bounded_memory`
- Oracle: `crates/tectora-core/tests/own_bound.rs::a_comb_of_long_buildings_is_held_in_bounded_memory`
- Oracle: `crates/tectora-core/tests/own_bound.rs::many_sided_dormers_on_each_other_stop_at_the_bound`
- Oracle: `crates/tectora-roof/src/join.rs::lines_side_by_side_count_the_pairs_they_compare`
- Oracle: `crates/tectora-roof/src/join.rs::lines_out_of_reach_in_x_are_not_compared`
- Oracle: `crates/tectora-core/tests/app_commands.rs::every_own_core_calculation_is_charged_to_the_work_bound`

## DATA: job files and the library

### DATA-001 Every model change raises the format version and migrates

Older files open and save in the current format; a file from a newer Tectora
is neither read nor overwritten.

- Status: enforced
- Kind: invariant
- Source: ADR-0004
- Oracle: `crates/tectora-core/tests/schema.rs::every_model_change_has_a_format_version`
- Oracle: `crates/tectora-core/tests/schema.rs::an_older_format_migrates_and_a_newer_one_is_refused`
- Oracle: `crates/tectora-core/tests/schema.rs::files_saved_by_older_releases_open_resave_and_calculate`
- Oracle: `crates/tectora-core/tests/schema.rs::committed_schema_matches_the_model`

### DATA-002 No edit is dropped silently

Saves are compare-and-swap under the job's lock. A revert merges onto the
current file and is refused as stale or on conflict; neither the user's nor
the AI's edits disappear without a message.

- Status: enforced
- Kind: decision
- Source: owner decision 2026-11-08; ADR-0006, ADR-0007
- Oracle: `crates/tectora-core/src/store/tests/save.rs`
- Oracle: `crates/tectora-core/src/store/tests/revert.rs`
- Oracle: `crates/tectora-core/src/store/tests/review_baseline.rs`

### DATA-003 A delete goes to the trash for 30 days

- Status: enforced
- Kind: decision
- Source: owner decision 2026-11-08
- Oracle: `crates/tectora-core/src/store/tests/trash.rs`

### DATA-004 A sidecar file never blocks the user's own act

Save, Accept and Revert happen first; the sidecar (check file, baseline,
summary) is updated best effort and its failure is reported beside the
success. Tectora never writes a file its own reader would refuse.

- Status: partial (tested for the check file; the baseline and the summary
  have no such test)
- Kind: decision
- Source: lessons 2026-12-05
- Oracle: `crates/tectora-core/tests/check_file.rs`
- Oracle: `crates/tectora-core/tests/properties.rs::any_sequence_of_check_calls_writes_a_file_that_reads_back`

### DATA-005 A new id and its file are taken under one lock

An id that still has leftovers is never reused.

- Status: enforced
- Kind: decision
- Source: lesson 2026-11-14
- Oracle: `crates/tectora-core/src/store/tests/ids.rs`

## PAR: MCP parity

### PAR-001 Everything the editor can do, an MCP tool can do

Every editor operation lives in `tectora_core::edit` and is called by both
the Tauri command and the MCP tool. Every value the UI shows is readable over
MCP. Exceptions are listed, with their reason, in `docs/ui-mcp-parity.json`.

- Status: enforced
- Kind: invariant
- Source: owner decision 2026-11-02; ADR-0005
- Oracle: `crates/tectora-mcp/src/tests/parity.rs::every_tauri_command_and_ui_module_says_how_the_ai_reaches_it`
- Oracle: `crates/tectora-core/tests/edit_parity.rs::every_operation_has_cases`
- Oracle: `crates/tectora-core/tests/edit_parity.rs::edit_cases_match_the_core`

### PAR-002 Every MCP write carries a non-empty summary

- Status: enforced
- Kind: invariant
- Source: owner decision 2026-11-08
- Oracle: `crates/tectora-mcp/src/tests/editor_tools.rs::every_write_tool_requires_a_summary`
- Oracle: `crates/tectora-mcp/src/tests/editor_tools.rs::an_empty_or_blank_summary_is_refused_by_every_write_tool`

### PAR-003 The browser preview answers every Tauri command

- Status: enforced
- Kind: invariant
- Source: `AGENTS.md` (browser preview)
- Oracle: `crates/tectora-core/tests/app_commands.rs::the_bridge_answers_every_tauri_command_with_the_same_arguments`
- Oracle: `crates/tectora-core/tests/app_commands.rs::the_ui_calls_only_commands_the_app_has`

## PROD: product rules

### PROD-001 Every message exists in cs, sk, en and de, and none names DACAD

The UI never shows DACAD, COIN, a raw core error code or a German DACAD
string in another language. The price-sheet list export is the one intended
exception: its Slovak section heads, line and material names stay as TERRAN's
sheet reads them, in every UI language.

- Status: enforced (`scripts/i18n_sweep.py` runs in `make sweeps`, which CI
  runs; `make check` does not)
- Kind: invariant
- Source: owner decision 2026-11-02; `crates/tectora-core/src/export/mod.rs`
- Oracle: `crates/tectora-core/src/export/mod.rs::the_list_is_terrans_dacad_list`
- Oracle: `crates/tectora-core/tests/ui_texts.rs::every_warning_error_and_problem_code_has_a_text_in_every_language`
- Oracle: `crates/tectora-core/tests/ui_texts.rs::the_ui_translates_every_error_code_of_the_core`
- Oracle: `scripts/i18n_sweep.py`

### PROD-002 A typed value reaches the object it was typed for

Number fields go through `use:numeric`, never a native `type="number"`. The
value is committed before the press that changes the selection, however the
field is left (`.claude/skills/tectora-review/edge-cases.md`, class 1).

- Status: enforced
- Kind: decision
- Source: lesson 2026-11-08
- Oracle: `app/src/lib/numeric.test.ts`
- Oracle: `app/e2e/fields.e2e.ts`

### PROD-003 Colours only through the theme tokens, with contrast

- Status: enforced (`scripts/contrast.py` runs in `make sweeps`, which CI
  runs; `make check` does not)
- Kind: invariant
- Source: `AGENTS.md` (branding)
- Oracle: `scripts/contrast.py`

### PROD-004 Errors and notices are minimal and technical

Small status mark, neutral surface, monospace code and details. No tinted
panels, big icons or coloured side bars.

- Status: process
- Kind: decision
- Source: owner decision 2026-11-02

### PROD-005 Both platforms are first-class

No API, path or shortcut that works on only one of macOS and Windows;
`window.confirm` is always awaited.

- Status: process
- Kind: decision
- Source: `AGENTS.md`
