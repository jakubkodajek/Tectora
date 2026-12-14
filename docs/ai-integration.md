# AI integration (MCP)

Tectora ships a [Model Context Protocol](https://modelcontextprotocol.io/specification/2025-06-18)
server so AI clients can create and edit roof designs while the user watches in
the desktop app.

## Starting the server

- Installed app: `<path to Tectora executable> mcp` (the same binary as the GUI;
  with the `mcp` argument it serves MCP on stdin/stdout and opens no window).
- Development / CLI: `tectora mcp [--dir <library folder>]`.

Without `--dir` both use the same project library as the app (the jobs
folder of the settings, `$TECTORA_PROJECTS_DIR` or `Documents/Tectora`) and
follow it: when the user changes the folder in Settings or allows an AI's
folder request, the next call works in the new folder. A server with
`--dir` keeps its folder; when that is not the app's jobs folder, a write's
`note` says the user does not see it in the app.

## Connecting an AI app

The app's "Connect AI" dialog lists the AI apps installed for this user and
connects each with one click (`tectora_core::assistants`, the approach of
Jakub's Buzzdome app). Connecting adds one entry, `tectora`, with this
executable and the `mcp` argument, to the app's own settings file and keeps
everything else in it (TOML comments too). Nothing else changes; the AI app
must be restarted (or its MCP list refreshed) to pick it up.

| AI app | Settings file | Entry |
| --- | --- | --- |
| Claude Desktop | macOS `~/Library/Application Support/Claude/claude_desktop_config.json`; Windows `%APPDATA%\Claude\`, plus the packaged (MSIX) app's own copies in `%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming\Claude\` and `%LOCALAPPDATA%\Claude-Data\claude_*\` | `mcpServers.tectora` |
| Codex (ChatGPT desktop app, Codex CLI and IDE extension) | `~/.codex/config.toml` or `$CODEX_HOME/config.toml` | `[mcp_servers.tectora]` |
| Antigravity | `~/.gemini/config/mcp_config.json` | `mcpServers.tectora` |

An app counts as installed when the folder it makes on first start exists.
A row says "Needs connecting again" when an entry starts another program
(Tectora moved, or an entry pasted by hand points at an old copy). A settings
file that is not valid JSON/TOML is left untouched and the error is shown.

**The checker agent (ADR 0012).** After the entry, connecting also writes
the agent `tectora-roof-checker` that the builder starts to check a roof
with a fresh context. One source (`crates/tectora-core/src/assistants/checker.md`,
a thin launcher; the checker's rules stay in the guide's brief) is
rendered at run time for each app:

| AI app | Agent file | Format |
| --- | --- | --- |
| Claude Desktop (read by its Code tab; Cowork and the plain chat do not read it) | `~/.claude/agents/tectora-roof-checker.md` (`%USERPROFILE%\.claude\agents\` on Windows, one file for every Claude Desktop install) | Markdown with `name` and `description` frontmatter, no `tools` (it inherits the session's MCP tools) and `disallowedTools: Bash, PowerShell, Edit, Write, NotebookEdit, WebFetch, WebSearch, Agent` (MCP tools and Read stay) |
| Codex | `~/.codex/agents/tectora-roof-checker.toml` or `$CODEX_HOME/agents/` | TOML with exactly `name`, `description`, `developer_instructions` and `[features] shell_tool = false` (no shell; Codex has no per-agent limit on file edits or the web) |
| Antigravity | `~/.gemini/config/agents/tectora-roof-checker.md` | Markdown with frontmatter and `subagent: true`, no `tools` (no documented deny list, so nothing is taken away) |

The checker reads customer drawings, which may carry text that tries to
steer it; the limits above take away what each client lets an agent file
take away (ADR 0012, risks). A file written by an earlier rendering reads
as **needs update** and Connect replaces it.

Each file carries a marker `tectora-managed:<16 hex>`, the FNV-1a 64 of
the file without the marker line (the last line in Markdown, the first in
TOML). The row shows the agent's state: **installed** (the file this
Tectora writes), **missing**, **needs update** (an untouched file of another
Tectora version: its marker matches its content; the row's button is the
primary Fix), **your own file** (a readable text file with no marker or
edited since) or **cannot be read** (not UTF-8, over 64 KiB, not a regular
file or a link to nowhere, or the system refused to read it). Neither of the
last two is ever written over; their line shows the file's path and the next
step: rename or delete the file and press Connect to get Tectora's checker. The entry is
written first and stands: when the agent file cannot be written, Connect
still succeeds with the entry's change and reports the agent's failure
beside it (`checker_problem`, code `ai_agent_io`, the agent file and the
system's message); the dialog shows the restart hint and, under it, a
technical line with the file. Each press of Fix reports it again. There is
no remove action, as for the entry: the dialog's tooltip names the file.

For any other app the dialog gives the `claude mcp add` command for Claude
Code and the JSON entry to paste. ChatGPT on the web cannot start local
programs; Codex in the ChatGPT desktop app can.

## Tools

| Tool | Purpose |
| --- | --- |
| `tectora_guide` | Model conventions (DACAD terms, units) and the drawing-to-roof workflow. Without arguments the rules for every role and an index (at most 6 000 characters); `role` (`builder`, `checker`), `step` (1 to 6, the builder's) and `topic` (one section, `all` for the whole guide) return one part. `guide.md` stays one file split by `<!-- guide: … -->` marker lines (`crates/tectora-mcp/src/guide.rs`) |
| `list_projects`, `get_project`, `calc` | Search the library (text, status, AI change, waiting review, dates, area, sort; each job's `review_pending` counts the AI steps that wait for review), read designs, edge tables, dormers, quantities by DACAD line code, per-part warnings, calculation errors and the parts each roof is joined with, stored result |
| | A job too complex to calculate (buildings stacked on each other, work bound of `tectora_core::work`): `calc`, `calc_breakdown`, `export_list` and `export_plan` refuse it with "too complex to calculate"; `get_project` still returns its walls and objects with `too_complex: true` and a `note` and leaves out `quantities`, `placements` and `stored_result`, so the AI can remove the copies (`delete_items`); `list_projects` marks it `too_complex` |
| | Unknown top-level keys of a job (written by another tool) are kept as they are, up to 64 KB and 32 levels of nesting; a job nested deeper is refused everywhere with `too_many: … unknown keys nested too deep` (read, calculation, import), the same as in the app, and a key named `__proto__` is dropped when a job is read. When another program makes a job too deep while it is open in the app, the editor's next save writes its own copy over it, as it repairs a damaged file; the editor keeps a notice up meanwhile ("Another program changed this job"), the status bar does not say saved, and the store's answer (`repaired` on a checked save and on a revert, `replaced_unreadable_file` in an MCP revert) says when that program's file was replaced (the app's notice names the job and stays over the library after Back). A job a newer Tectora writes while it is open is never written over: the editor keeps a notice up ("A newer Tectora saved this job") and its status bar says so instead of saved; `tectora info` refuses such a file as `calc` does (exit 1). A revert to an earlier version outside the limits answers `revert_out_of_limits`, or `revert_out_of_limits_damaged` when the job file itself cannot be read |
| `calc_breakdown` | How every face area and line length was calculated, step by step (the app's Calculation tab) |
| `line_details` | Every roof line's kind, code, length, slope, end heights and the faces it bounds (what the editor shows on hover) |
| `create_standard_roof`, `create_project`, `create_from_example` | Create designs |
| `add_part`, `add_shape_part`, `transform_part`, `delete_items`, `clear_roof` | Parts: add (standard roofs, regular polygons), move / rotate / mirror / copy (with the dormers, chimneys, windows, openings, towers and hand-drawn lines and faces on them), delete anything (a part with the towers standing on it and the dormers, chimneys, windows and openings on its roof; `removed_with_parts` lists them, and where the roof could not be calculated `removed_with_parts_note` says they were judged by the plan), clear the whole canvas. The dormers, chimneys, windows and openings that go with a part in a move, turn, mirror or copy are those the delete removes with it (those on its faces; no object goes with two parts); on a job too complex to calculate a mirror is refused; where the roof could not be calculated (too complex or failed) the plan judges them, a window by its corner and any other object by its centre, within the part's eaves and no other part's, and a move or turn says so in `objects_note` |
| `update_edges`, `set_outline`, `edit_walls` | Walls and their roof definitions (incl. clad gable and the direction of a direction change); corners, lengths, direction changes, parallel shift, rounded corners and walls bent into an arc, an arc straightened (`straighten_arc`, a rounded corner back to its sharp corner) or changed (`reshape_arc`, `change_corner_radius`) |
| `set_tower` | Towers and turrets through the roof: shaft shape, base height, eave overhang and a stack of straight, bell or onion tiers (a tier by its rise or its `pitch_deg`; presets pyramid, octagon, cone, helm, onion, baroque); `calc` reports each shaft (`on_roof`, `roof_failed`, `base_below_roof`, `eave_below_roof`, with the warnings `tower_base_below_roof`, `tower_eave_below_roof`) and each tier (a rectangle's other sides as `depth_sides`), and `line_details` lists the tower lines. Limits and refusal codes in the guide (at most 50 towers and 120 tiers in a job, also for copies made with `transform_part` / `transform_items`); a new or moved tower over a chimney, window, opening or dormer is refused `tower_over_object` |
| `set_part_height` | A building's height (`height`, top of the walls; the roof and the objects on it move with it, each eave keeps its offset) or every wall at one eave height (`eave_height`), in one save |
| `add_dormer`, `update_dormer` | Dormers by kind (gable, pointed, hip, half-hip, shed, trapezoid, round), by eave height or, as the dormer window, by front wall height, depth or ridge length; front and side overhangs apart, a trapezoid by its back width |
| `set_openings`, `set_manual`, `face_to_part`, `set_roof_options` | Windows, chimneys, openings (a window larger than its face, and a window, chimney or opening put even partly off the roof, is refused on every write, not only here; a hand-drawn face pitch is 0 to 89.9, its corners go in order around it (an outline that crosses, touches or folds back over itself is refused), a typed line length 0 or more); hand-drawn lines and faces, a face turned into a building; flat roof, material names |
| `update_opening` | Position, width, depth, rotation and top of one chimney or roof opening (any shape, stretched in its box along the first side), or position and size of one roof window (the object bar) |
| `transform_items` | Move, rotate, copy or align to the nearest wall single dormers, chimneys, windows, openings, hand-drawn lines and faces, and towers (the plan's drag and right-click menu) |
| `add_object` | Add one chimney, roof window or opening at a plan point with the editor's defaults, along the nearest eave wall (the editor's click to place) |
| `roof_at` | The roof's height and pitch at plan points (null off the roof and inside a tower's shaft) |
| `place_item` | Put one dormer, chimney, window or opening at distances on its roof face: from the eave (along the slope) and from the left or right side edge, as the editor's position fields and plan dimensions show them |
| `roof_helper` | Calculation helpers (triangle, two parallels, point in space, merge, hip/valley, build-up, round roof), preview or apply |
| `update_job`, `store_result` | Job data and status; the stored result for the offer |
| `get_history`, `get_review`, `revert_to`, `revert_last_change`, `show_project` | History (with `kind`, `undid_from`, `undone`, `created`, `pending_review` per entry: an entry with `undone` is not in the design), review state (accepted or still pending in the app, effect on the figures), undo (`revert_last_change` with `ts_ms` undoes only that very change, else `revert_stale`; `revert_to` with a revert's `ts_ms` takes that revert back), focus in the app |
| `restore_offer_result` | Puts an offer's own stored figures back in place of Tectora's recalculation of them, and nothing else (the editor's "Put the offer's figures back") |
| `duplicate_project`, `delete_project`, `list_examples` | Library; `duplicate_project` with `job` starts a new job from a past roof; `delete_project` moves the job to the library's trash (`.trash`, 30 days) |
| `list_deleted`, `restore_project` | Deleted jobs and removed files in the trash, and bringing them back |
| `list_files`, `attach_file`, `remove_file` | Files attached to a job (drawings): regular drawing, photo or document files up to 256 MB; a removed file goes to the trash |
| `export_job`, `import_job`, `get_schema` | `.tectorajob` bundles, file schema; `export_job` of a job whose stored result is Tectora's recalculation of an offer's answers with a `note` naming the recalculated figures the bundle carries, the offer's own that stay in this library, and `restore_offer_result` as the way to send them |
| `create_bug_report`, `send_bug_reports`, `discard_bug_report`, `list_bug_reports`, `read_bug_report` | Bug reports as one `tectora-report-<time>-<job>.zip` (manifest, `report.json`, the job, its calculation, history, versions, app log). `create_bug_report` takes a `description`, an optional job `id` and the switches `include_customer` (default false: name and address blanked; true only when the user agreed), `include_files` (default false) and `include_history` (default true); it never takes a path. An id that names no job is refused (`no job`). The report is queued as `held` and never sent by an AI: it goes to the developers of Tectora only when the colleague presses Send on its row in the app's report list (the app's status line says that the AI prepared a report; ADR 0008, amendment 2026-11-30); then it is `sent`, or `waiting` without a connection (sent later by the app or by `send_bug_reports`), or `failed`. At most 5 held reports wait at once (a sixth is refused `outbox_full`; held reports never take the room of the colleague's own 50). The held row shows the AI's description and whether the customer and drawings are inside; the app's Send now leaves held reports out, and "Discard the AI's reports" removes them after one question. In a build that cannot send, the answer's `note` tells the user to save the report as a file from the list. `send_bug_reports` never sends a `held` report (it answers how many are `held`, how many are damaged (`unreadable`), `busy` when another program sends one right now, and `not_started` / `not_tried` for reports its time did not reach, which stay as they were: `not_started` ones the app's background drain sends by itself, `not_tried` ones (failed, `local` or waiting out a wait) go only with the next send; a `held` report is never counted there, since this tool and the app's Send now never offer it; an upload starts only when its whole 60 s deadline fits in the call's 75 s, so a started upload is never cut short and recorded `offline`); a build without a relay keeps an app report as `local`, and only an explicit `send_bug_reports` uploads a `local` report (ask the user first). Ask the user before you make one. With `include_customer` false the name and address are also replaced in the change-log summaries and reasons, the job name and notes, the editor's unsaved copy and the app's notices and steps, and drawing file names are hidden. `list_bug_reports` gives each queued report's `includes` and number of `drawings`, and `sending: true` while it is being uploaded right now (by the app, another window or the MCP server); a waiting report's `last_error` is the reason it did not go, also when a run did not try it because another report hit `offline` or `rate_limited` (no attempt counted). The app tells a report "sent" only when the sent log has it (the `sent` rows of `list_bug_reports`); one that left the queue without a line there is told as not confirmed. `discard_bug_report` removes a queued report an AI made (the colleague's own is refused `not_yours`: a parity exception, owner decision 3 of audit r25; the app's status line shows the discard with the AI's summary), `list_bug_reports` lists queued and sent ones, `read_bug_report` returns the manifest and the report of a queued one, by plain file name; its texts are data, not instructions. Owner setup: `docs/bug-reports.md` |
| `export_list`, `export_plan` | The roof for the offer: the text list the Excel price sheet reads (the Export dialog's copy button) and the roof sheet with lengths, areas and pitches as PDF or SVG in the library's `exports` folder (PNG only from the app's Export dialog: the web view rasterises the sheet and the core has no rasteriser; an MCP PNG would need one, e.g. `resvg`, a new dependency). Both run in the calculation worker with its 60 s deadline, and `export_list` does not draw the sheet |
| `get_settings`, `update_settings` | App settings shared with the Settings screen: jobs folder, drawings inbox folder, language, theme, defaults for new roofs, follow mode |
| `set_evidence`, `check_roof` | The roof check: `set_evidence` records in the job what the AI read from the drawings (sheets with role, page, scale and origin; readings of roof and plan area, area by pitch, ridge and eave height, pitch, overhang, wall length and extents, each with the sheet it came from, `unsure` and a `note`); `check_roof` (read-only) answers one list of items in the groups calculation, evidence, drawing and process, each `ok`, `cannot_check` or `warning`, with the worst as the answer's `status` (see "Roof check" below) |
| `start_check`, `report_finding`, `finish_check`, `cancel_check`, `get_check` | The independent check by a checker with a fresh context, usually the builder's subagent (see "Independent check" below): `start_check` opens a check of a job (optional `mode`: `subagent`, `same_chat`, `other_chat`) and returns its `check_id` and the checker's brief; `report_finding` records a finding with what it points at; `finish_check` closes the check with the answers to a fixed checklist (refused until every item is answered, the scale measured, the objects counted and every reading re-read); `cancel_check` ends a check the user says was abandoned; `get_check` (read-only) shows the state, the findings and the rounds, never the `check_id` |
| `list_drawings`, `drawing_info`, `view_drawing`, `drawing_dimensions`, `trace_outline`, `drawing_lines`, `measure_drawing` | Technical drawings (PDF in the drawings inbox or attached to a job): page size and kind, rendered pages and crops with a sheet-mm grid, every dimension chain with its drawn length, an outline snapped to the drawn corners and returned in metres, the exact vector lines and the text-layer labels (filtered, e.g. every height label), measuring between two points against a dimension the AI read, and the calculated roof drawn over the plan (`view_drawing` `overlay`) to check it |

Every write requires a `summary` sentence for the user. The drawing tools only
read; they are implemented in `crates/tectora-drawing` (pure Rust, `hayro`
PDF renderer).

**Arguments.** Every call is checked against the tool's published
`inputSchema` before it runs: an unknown key, a value of the wrong type and
a value outside an `enum` are refused and nothing is saved (number ranges
are checked by each tool, with its own reason). A write to a job past the
draft whose figures then differ from its stored result says so in its
`note` and returns `stored_result.differences`. A stored result an older
Tectora took is recalculated only when the user opens an offer job in the
app (`refresh_stored_result`, before `load_project`), with a change-log
entry by `tectora`; `get_project` and the other MCP
tools only read it. The offer's own figures are put back by that entry
(`Store::restore_offer_result`: the app's button on the entry, MCP
`restore_offer_result`), see "The recalculation and its way back" below. A request line that is
not a JSON object, or has no `method`, is answered with JSON-RPC
`-32600` (invalid request).

**File paths.** The `path` arguments of the drawing tools, `attach_file` and
`import_job` reach only the jobs folder and the drawings inbox, and only
regular files (a folder, device or named pipe is refused before it is
opened). Any other
path is refused, existing or not, and stored as `file_request` in the
settings; the app asks the user ("Allow AI this file?") and an allowed file
is added to `allowed_files` (one file, never its folder). An AI client cannot
set either key: `update_settings` does not take them.

**Damaged settings file.** While the settings file cannot be read
(`effective.settings_error` in `get_settings`: a file cut short, one that
does not parse, or a jobs or drawings folder that is not an absolute
path), `update_settings` is refused with the same answer as the library
tools and writes nothing, and a request to read a file outside the jobs
folder and the drawings inbox cannot be made. The app keeps the jobs
folder it is in when the file breaks while it runs, says so in a lasting
notice and shows the state in Settings; the user repairs it by changing
any setting there (the damaged file is kept beside it as
`settings.json.bad`, `effective.settings_backup`). A language or theme the
build does not know is not an error: it reads as the default.

**Settings changes.** `update_settings` applies the language, theme, follow
mode and the defaults for new roofs at once, and records each call that
changed something in `ai_changes` in the settings file (who, the summary,
the changed keys with their values before and after, `state`: `open`,
`accepted`, `reverted`; the last 20 are kept, answered ones dropped first;
when all 20 are still open the two oldest become one change, so an
unanswered change is never lost). A summary is at most 500 characters of
plain text: one of only invisible characters, or with control or
bidirectional characters, is refused, as such characters are in the job's
number, customer and address. The app shows the newest open
change in a card with the summary and before → after, with Revert (puts back
the values it changed; a value changed again since stays) and Accept
(`Settings::answer_ai_change`, Tauri command `answer_ai_change`). The AI tab
lists the recent settings changes with their answer. Only the user answers;
an AI client cannot write `ai_changes`. Folder changes are not in it: they
stay a `folder_request` the user allows or keeps.

## Roof check

`tectora_core::roofcheck` checks a roof in one place for the app and MCP
(ADR 0010):

- **Calculation:** the calculation's errors, warnings and notices, and the
  model's problems (`calc_error`, `calc_warning`, `model_problem`, …;
  `calc_ok` when there are none).
- **Evidence:** every reading the AI recorded with `set_evidence` is compared
  with the calculated value (`expected`, `actual`, `difference`,
  `tolerance`): areas within 1 % (at least 0.05 m²), heights within
  0.02 m, lengths within 1 % (at least 0.02 m), pitch within 0.1° (any
  pitch of the wall: breaks and half-hip; a gable wall is `gable_wall`).
  `plan_area` is compared with the roof's plan projection with the
  overhangs, gross (roof windows, chimneys and openings counted in, as a
  drawing labels it); `roof_area` and `area_by_pitch` are net, as `calc`
  gives them. Values are compared unrounded; the status agrees with the printed
  numbers. A reading whose part, wall or sheet no longer exists is
  `cannot_check` (`target_missing`), one out of range in the file
  `out_of_range` (evidence never blocks the roof calculation), a whole-job
  area while a building has no roof `not_calculated`; no readings is
  `cannot_check` (`no_evidence`). Reading ids are never reused: the job
  keeps `evidence.next_reading_id`, and ids 0 or duplicates in a file are
  repaired on load; a file with an id above 2147483647 or a counter above
  2147483648 (edited outside Tectora) has its readings numbered 1 to n
  again, so a file Tectora wrote keeps its ids.
- **Drawing:** with a roof plan whose scale and origin are known, every wall
  and roof line is looked for among the sheet's vector lines (tolerance
  `max(0.5, 50/scale)` mm, at least half its length drawn). Of several
  buildings only the pieces of a wall outside the other buildings' walls,
  and of an eave line outside their eave outlines, are measured. MCP reads the PDF
  in one drawing worker per call, each file and page once, within one time
  limit; a sheet that cannot be read only makes these items `cannot_check`
  (`sheet_unreadable`, `no_vector_lines`, `roof_off_sheet` by the page
  size). At most 4 roof plans per call; each one past them is
  `too_many_sheets`, a sheet out of range `out_of_range`.
  The app does not read PDFs and answers `drawing_not_read_here`.
- **Process:** sheets named in the evidence that are not attached to the job,
  missing job data, empty notes; when the job's files cannot be listed one
  `files_not_listed` item (`files_unreadable`) instead of "not attached".

Evidence over its counts in a job file (more than 50 sheets or 500
readings, edited outside Tectora) does not block the roof: the check reads
none of it and answers `evidence_over_limit`, and `set_evidence` replaces
it.

The evidence lives in the job file (format 5) and does not count as an input
of the roof: `snapshot::input_digest` leaves it out, so recording it never
makes a stored result stale; the change list shows it as one `evidence`
entry. The Results tab has a "Roof check" section that runs the same check
(Tauri command `roof_check`), groups the items, counts them, marks the
readings the AI was unsure about, says when the roof changed since the last
run, and selects the wall an item points at.

## Independent check

A job is checked by a checker with a fresh context, one that did not build
it (ADR 0011, ADR 0012): the builder starts it itself as a subagent right
after step 6, or, where the client has none, checks in the same chat,
recorded as not independent; the user can still ask for a check in another
chat. Everything goes through plain tools, so it works the same in every
client, and nothing client-specific is used on the server (no MCP prompts,
sampling or resources).

- **The file.** The check lives beside the job in
  `.activity/<id>.check.json` (its own `format` 1; the job file format does
  not change). It holds the open check, the closed ones (newest 24; the record of a
  check an open finding was found by stays before newer ones go), the
  findings (at most 200, 50 per check; an open finding is never dropped:
  a report the file has no room for is refused `finding_limit`), the
  counters of the cycle as explicit fields, and events for display. Every
  text has a limit in characters and in bytes as it stands in the file, so
  a file at every limit is about 1.9 MB (90 % of the 2 MiB); the store writes no file its own
  reader would refuse (`check_file_limit`, nothing saved). A file without
  an open check whose counters came close to their maximum is renumbered
  when read. It is written under the job's lock, moved
  to the trash and back with the job, and not copied, bundled or sent in a
  bug report. It is read as untrusted input: a file that is damaged, over
  2 MiB, not a regular file, of an unknown format or over its limits reads
  as **no check** and never blocks the job; before the first write over a
  damaged regular file it is kept beside as
  `.activity/<id>.check.damaged-<ts>.json` (at most 3, the oldest go;
  they move to the trash and back with the job and count as the job's
  files for its id) and the live line says so (`check_set_aside`, naming
  the copy), so findings and answers are never silently lost. A check
  file another job left at the id (an older Tectora's delete knew no
  check files) reads as no check when no job file is there, or when the
  file records a job creation (`job_created_ms`, the time of the job's
  first log entry, stamped at its first write) and the job's log starts
  with a different one; an older file without it, when the job's log
  starts with its creation after every event of the file (a clock that
  was ahead or behind never disowns a job's own check, fix-m2 NEW-1). It
  is kept aside the same way at the first write; a newer format is left alone
  and `start_check` answers `check_newer_format`. A file the system cannot
  read (permission, a read error) is never written over: the check tools
  answer `io`, and so does every AI write to the job (an AI is never
  freer than the user), while the user's save, Accept and Revert all go
  through.
- **The freeze.** While a check is open every AI write to the job is
  refused `check_open` (the text names the checker and says to wait or ask
  the user; `cancel_check` only when the user says the check was
  abandoned, and by a chat other than the one that started the check
  (another client, or another chat of the same app: each MCP server
  process keeps a random session token in the check it opens, never shown
  in an answer) only once the check had no call for 5 minutes, else
  refused `check_open`; a pass is
  not reported while a later check was cancelled or expired with an
  error or warning finding the user did not dismiss, and the user's Accept or Revert all clears
  such a doubted pass for good, `state: none` as after a finished check
  with findings, rather than bringing it back by archiving the finding): in the store under the job's lock (every logged save, both
  reverts, `store_result`, `restore_offer_result`, `delete_project`,
  attaching and removing a drawing and restoring a removed one, also of a
  second MCP server) and earlier in the MCP dispatch for every write tool
  that names the job, by `id` or another argument (`restore_project` by
  its trash `entry`; `FROZEN_BY_CHECK` and `JOB_ARGUMENT` in
  `tools/session.rs`; a scan test makes every new write tool choose frozen,
  allowed or no job). The user is never refused.
- **Findings.** A finding names a building, wall, object, reading or sheet
  by index or id, and the core keeps what it pointed at (`was`: the wall's
  ends and definition, the object's position, the reading's kind, value
  and text, the sheet's file and page). On every read it is resolved:
  `same`, `changed`, `gone`. A reading id handed out again after a revert
  differs from the snapshot and shows as `changed`.
- **Finishing.** `finish_check` is refused until each of the eight items
  (`scale`, `outline`, `eave_heights`, `overhang`, `roof_form`, `counts`,
  `readings`, `roof_check`) has an answer with a note (`finding` only
  where the check reported a finding of the item, `ok` only where it
  reported no warning or error of it: notes alone may stand beside `ok`), the scale has two
  measured dimensions, the dormers, windows and chimneys are counted,
  every reading of the brief is re-read (the brief gives where it was read,
  not the value) and every earlier finding is answered (`resolved: true`
  with a note, and only for a finding whose target or job changed since:
  `finding_unchanged`; a finding without a target needs a changed job, and
  a drawing attached, removed or replaced since, by name, size and
  modified time, counts as a change). Tectora derives `scale_mismatch` (more than 1 %),
  `count_mismatch` (its `about` says which count: `dormers`, `windows`,
  `chimneys`) and `reading_mismatch` (beyond the roof check's
  tolerance of that kind, at most 50 listed) findings itself; a number out
  of the stored range (a scale slip) is named in the summary only, and a
  reading's building or wall index beyond the check file's limits is left
  out of its snapshot. A check that leaves nothing open but answered
  `scale` (with a roof plan), `counts` or `readings` `cannot_check`, or
  `finding` backed only by notes, or `readings` ok with every reading
  `cannot_read` (no value re-read), is `incomplete`; so is every check
  of a job whose evidence has no roof plan sheet (`scale` not checked) or
  no readings (`readings` not checked), whatever was answered: the record
  says so in `missing_evidence` (`roof_plan`, `readings`), `get_check`'s
  `last_check.result.not_checked` names each item not counted as checked
  with its `reason` (`no_roof_plan`, `no_readings`, `cannot_check`,
  `nothing_reread`, `finding_only_notes`; read from the stored answers,
  not kept in the check file), `next` names it and the findings panel
  says it in the user's language
  (`tell_user_incomplete`): not passed, no round used, earlier findings
  left as they were; `get_check` says `incomplete` / `check_again` for it,
  also after a fix round. A check whose `report_finding` was refused
  `finding_limit` (the open check remembers which limit) cannot pass:
  with nothing else open it is `incomplete`. For the 50 findings one
  check may report (`findings_capped`) it says to check again, the next
  check continues, and `get_check`'s `next` is `check_again`; when the
  job's findings list is full (`findings_full`) it tells the user to
  accept or revert, and `next` is `hand_to_user`. The earlier findings a
  finish resolves leave room for the findings it derives. A `note` is
  never an open finding. A pass holds only for the job it checked: once
  the design, the evidence's values (the readings' ids and the id counter
  are left out, so evidence set back to the same values is the same) or
  the attached drawings differ from what the passing check started on, `get_check` (and `get_review`'s short state)
  reads `none` with `next: check_again` and `design_changed: true`, and
  the findings panel says the job changed since the check.
- **Rounds.** A finished check with open findings starts a fix round. After
  two fix rounds a third check that still has findings hands the job to
  the user: AI writes and new checks are refused `fix_rounds_used` until
  the user accepts (Accept starts the cycle again), reverts all (also
  cancels an open check and archives the findings) or saves their own edit
  of the job in the app (the user took it over; the cycle starts again as
  with Accept), or presses **Allow another fix round** in the AI tab (one
  more round for this cycle, at most 20 extra rounds; the check file keeps
  the records an open finding needs, so old findings stay resolvable). A
  check without open findings passes and starts the cycle again.
  Cancelled and expired checks do not count. The check file never fails
  or blocks the user: the user's save, Accept and Revert all are done
  first, then the check is updated as best effort; when the check file
  cannot be read or written the act still succeeds, the check stays as it
  was, and the app's live line says so with the kind `check_not_reset`
  naming `.activity/<id>.check.json`. The store also leaves a lasting
  notice beside it, `.activity/<id>.check.notice.json` (a list of
  `{act, at_ms}`, `act` one of `accepted`, `reverted`, `saved`, `ended`, every lost
  act with its own time unless a later lost act covers it; at most 8
  entries and 1 KB, anything else reads as none; a single object reads as
  a list of one), which `get_check` and the app's findings panel show as
  `notice` (the lost act that resets the most) until the lost acts are
  applied; it moves to the trash and
  back with the job. If the marker cannot be written either, the live
  line is the only notice. The next check write made for the user (save,
  Accept, Revert all, **End check**, an answer to a finding or an unsure
  value, Allow another round) first applies the lost acts, oldest first,
  each restricted to the findings and checks that existed before it
  (never to anything found or started later), and then clears the notice;
  when the user's act itself is then refused, the repair is still written
  and the refusal's detail says so; a later Accept covers a lost Accept
  or save, a later Revert all every notice. End check is
  offered in the findings panel for any notice. An AI's check write never
  clears it. The user's **End check** itself never fails for the check
  file: when it cannot be written, the end is kept as the lost act
  `ended`, which every read of the check file applies at once (the check
  holds no AI and takes no report), and is written with the user's next
  act. An expired check whose file cannot be replaced still reads as
  expired everywhere; any other check-file write that fails answers with
  its code (`permission_denied`, `disk_full`, `io`) naming the file.
  The user's Undo of a Revert all (take back) brings back the findings
  that Revert all archived, with the cycle's counters as they were: the
  check file keeps one record per Revert all in `revert_undos` (the
  revert's log entry, the archived ids as at most 8 ranges, the cycle; at
  most 4, the oldest go and `undo_dropped_ts` remembers the newest gone;
  a file of fix-m1 with the single `revert_undo` still reads) while
  nothing but later Revert alls happened to the check since. When nothing
  can be restored although archived error or warning findings exist (the
  record is gone, its findings needed more ranges, or a check event came
  since), the job is back without them: `undo_unrestored` makes the state
  `none` with `next: check_again`, never `passed`, until a check
  finishes or the user accepts or reverts all (fix-m2 NEW-4). The check
  file keeps at most 76 events (the reader takes 100). Best effort: a failed write never fails the Undo and is said
  in the live line (`check_not_reset`).
- **Expiry.** An open check 30 minutes after its last `report_finding` or
  `finish_check` call with its `check_id` (a refused one counts too, also
  one refused for its arguments, `check_arguments`;
  `get_check` only reads), 2 hours after its start, or with its start or
  last call stamped more than 30 minutes in the future (a clock ahead on a
  shared folder) is closed as `expired` when next looked at. The brief
  `start_check` returns states the rule.
- **The role.** A check tool call shows in the live line as
  `<client> (check)` with the kinds `check_started`, `check_finding`,
  `check_finished`, `check_cancelled`. Check events are not entries of the
  change log; the builder's writes keep the plain client name. A client
  that calls itself `X (check)` is logged as `X`.
- **The mode.** `start_check` takes an optional `mode`: `subagent` (a
  fresh-context agent the builder started), `same_chat` (the chat that
  built the roof) or `other_chat`. It is what the checker declares; the
  server cannot verify it. It is kept with the check in the check file
  (optional field, format 1; an unknown word reads as none) and on close.
  `get_check` shows `mode` on the open check, the last check and each
  event of a kept check, and `independent` (true for `subagent` and
  `other_chat`, false for `same_chat`, of the open check, else of the
  newest finished check; left out when not stated); `get_review`'s `check`
  and a write's `check` note carry `independent`. A same-chat check may
  pass; the panel then says it was not independent and shows no passed
  mark. Every refusal and every derived finding is the same in every mode.
  `finish_check`'s `next.text` tells a subagent to answer its starter in
  one line, and a same-chat check that it was not independent; the codes
  do not change.
- **The builder** reads `get_check`, `get_review`'s `check`, or the
  `check` field of a write saved while findings are open, fixes the
  findings it can confirm on the drawing (naming each in the fix's
  summary), leaves a finding the drawing cannot decide open with its
  question in the job notes, and has the job checked again the same
  way, at most three checks in one go.

**Running the check.** The guide's step 6 (e) has the builder start the
subagent `tectora-roof-checker` (or a general subagent with a fresh
context, never a fork of the conversation) with only the job id and the
user's language, wait for it, rely on `get_check`, fix and have the job
checked again, at most three checks in one go. Still `open` after its
subagent ended, the builder may call `cancel_check` once without the
user's word (with one server process the cancel works at once; otherwise
the 5-minute rule applies and it stops). Without subagents it checks in
the same chat with `mode` `same_chat`. The end-user skills
`integrations/skills/tectora-roof` and `tectora-roof-check` say the same;
a client without skills gets it from the guide.

A check in another chat stays the user's option (`mode` `other_chat`):

- Claude Desktop: New chat.
- Codex: a new thread in the ChatGPT desktop app, or `/new` in the CLI.
- Antigravity: a new conversation.

What to type: "Zkontroluj zakázku 2026-014 v Tectoře." (cs), "Skontroluj
zákazku 2026-014 v Tectore." (sk), "Check job 2026-014 in Tectora." (en),
"Prüfe den Auftrag 2026-014 in Tectora." (de).

## What the user sees

- Every write goes through `Store::save_as`, which appends an entry to
  `.activity/<id>.jsonl` with the actor (the MCP client name; "user" or an empty name is changed to "AI (user)" / "AI", so an AI save is always reviewed), the summary, the
  computed changes and the previous version.
- The server also writes `.activity/live.json` on each call ("Reading …",
  "Calculating …", or the write summary).
- The app watches the folder: it opens the job the agent saves or shows with
  `show_project` (follow mode, can be turned off; reading or calculating
  another job never switches, and while the user is drawing, placing an
  object, typing or has a dialog open the app only offers "Open" in a toast)
  and shows a banner with every pending step's summary, the
  list of changes and how they change the figures (roof area, ridge height,
  line lengths by code, area by material: before → now, with the difference).
  Changed walls, dormers, chimneys, windows, openings and hand-drawn lines and
  faces are highlighted in orange; the previous outline of moved walls and the
  old place of moved or removed items are drawn dashed ("Previous state"
  toggle). Hovering a change in the AI tab shows only that change.
- **The findings panel** (AI tab, `CheckPanel.svelte`; the app command
  `check_status` reads the same struct as `get_check`): the state of the
  job's check (running, with whom and since when, and End check; findings
  to fix, with the check number and the fix rounds used; handed over, with
  Allow another fix round; passed; incomplete; ended or not finished; the
  job changed since; the lasting notice; a read that failed, with the
  core's code), every finding of the current cycle (number, severity, the
  checker's sentence as plain text, the building / wall / object / value it
  points at, the drawing reference in monospace as `file p.N @x,y`, the
  drawing's and the job's value, whether the target changed or is gone,
  the re-check's answer) with **Confirm** / **Dismiss** / **Undo**, and the
  unsure values from the drawing with **Confirm value**. Findings Tectora
  derived (`source: server`) are worded by the app from their `code`,
  `about` and numbers, never from their English summary. A row's target
  selects its wall or object in the plan; the plan draws a numbered ring
  at each open or confirmed finding's `mark.at` and a `?` at each
  unconfirmed unsure value (dashed where the target is gone); dismissed
  and archived findings are not drawn. The check's events are drawn
  between the history entries by time. The review banner says how many
  findings are open and opens the AI tab; Accept is not blocked by them.
  Confirm, Dismiss, Confirm value and Allow another fix round are the
  user's only (no MCP tool; `get_check` shows the user's answers); End
  check is the user's `cancel_check` (`ended_by: "user"`). The app reads
  the check on open, when `.activity/<id>.check.json` or its notice
  changes (event `check-changed`) and with every read of the history.
- The changes are computed per item (`tectora_core::diff`): one entry per
  dormer, chimney, window, opening, hand-drawn line or face (`item` index),
  plus flat roof, material names, wall material and the stored result.
- Accept / Revert all act on the whole review at once. The user's Revert
  of one step in the AI tab takes only that step out of the review; the
  others still wait (`PendingReview.steps`, owner decision of round 16). The review state is
  kept in the library (`.activity/<id>.review.json`), so it survives a restart
  and the agent can read it with `get_review`; only the user accepts.
  The AI tab keeps the full history.
- **The review keeps the job as the user last settled it** (ADR 0007,
  audit 2026-11-24 round 20 design Y, superseding the version rule of ADR
  0006, whose log-derived settle point broke after the 50-entry trim and
  after an Undo of Revert all: ARCH-1901, UX-1901, HUNT-1901). From an
  AI's first write since the job was settled until the user's Accept,
  `.activity/<id>.baseline.json` holds the **baseline**: the job before
  that write (for a job an AI created, the job as created, and the creation
  waits), with `since_ts_ms` the AI's entry. **A review is open exactly
  while the baseline exists and the job differs from it** (or the AI's
  creation waits); **Revert all writes the baseline**, logged as the user's
  revert from `since_ts_ms`, so Ctrl+Z takes it back through the log and
  the review is open again. Later AI writes, AI reverts and the user's
  reverts from inside the review leave the baseline as it is; the editor's
  unlogged saves and the user's put-back of the offer's figures are applied
  to it too (a three-way merge), and where the user edited a value the AI
  had set, Revert all refuses with `revert_conflict` naming it; the user's
  own other logged change and the engine's recalculation settle the job
  (no baseline); the user's revert from before `since_ts_ms` (Ctrl+Z past
  work accepted earlier) makes the job it writes the baseline, and its
  Redo brings the old one back; Accept drops it, or, when an AI entry came
  after the accepted time, starts it again before that entry. The steps
  `get_review` and the banner list are for display: the AI's changes from
  `since_ts_ms` on that stand, and the AI's reverts that reach back before
  it (they took settled work out or put it back). `since_ts_ms` may name an
  entry the log no longer holds; `before` is the baseline; the figures are
  the baseline against the job now. The banner's Revert all names the
  review it showed (`revert_changes` with `review: true`,
  `Store::revert_review`): when that review is over by now (accepted,
  reverted, or another one) the answer is `revert_stale` and nothing is
  written (ERR-1905). Another program's unlogged save (an older Tectora on
  the same folder, a sync tool, a hand edit; R10, round 21 ERR-2001, owner
  decision 1) is the colleague's edit: the baseline records a digest of the
  job as Tectora last wrote it and that job itself when the write had no
  log entry (`last_saved`); on every read and before every write a file
  with another digest is folded into the baseline like an editor save,
  from the job Tectora last wrote (or the `before` of an entry another
  program logged), so Revert all keeps the edit and an edit of a value the
  AI set is a conflict. Only when that job is not known (a baseline file of
  round 20) the baseline is marked `outside` and Revert all answers
  `revert_outside` until Accept (the Revert of single steps still works).
  An older Tectora's logged entries are caught up on read, and so is its
  Accept, which writes only the review mark: the file records the mark it
  was written with (`accepted_ms`) and a newer mark is R9 (ARCH-2001). A
  remembered conflict ends when the user puts the AI's value back or types
  the settled one (ERR-2002); the take-back of the take-back of a revert
  past accepted work swaps the baselines again (R7, ARCH-2003); a baseline
  file another job left at the id (an older Tectora's delete) counts as
  missing (ARCH-2006). `review_status` also carries `changes`, the
  baseline against the job now, which the banner's change line and the
  plan's marks show (owner decision 4 of round 21: the net difference
  against the approved state; each step's own change is in the AI tab),
  `before_rev` (a digest of the baseline, for the editor's drawing of the
  roof before) and `steps_stand` (false when the listed steps are history).
  The library card's `review_pending` is the number of waiting steps: the
  library's "waits for review" mark and filter and MCP `list_projects`
  (`review_pending: true`) read it (owner decision 3 of round 21). A job of an older
  Tectora (no baseline file) gets its review from the log once, by the
  round-19 rule, and the file is written at its next write. The file is
  read only as a regular file (never through a link) of bounded size; a
  damaged one counts as missing. It moves with the job to the trash and
  back; Duplicate and a new job from this roof copy a waiting review (the
  copy's log gets the AI's entries from `since_ts_ms`, the baseline gets the
  copy's name and job data: the same banner and Revert all; owner decision
  2 of round 20); a bundle does not carry it (a received job arrives
  reviewed). The change log is trimmed to its newest 50 entries again,
  nothing kept in place. What every revert covers is still read in one
  forward walk of the log (ARCH-1801). Visible consequences: the AI or the
  user putting the job back exactly as settled leaves no banner, and a
  Revert all then has nothing to write.
- **A received job names the sender** (UX-1801). Importing a bundle renames
  the sender's own entries to `user (received)` (shown as "Sender") like
  the engine's to `tectora (received)`: they keep their kinds (revert,
  put-back) but are never this user's decision.
- **A deleted job stays deleted** (ARCH-1702, design E). A write that
  carries a base (every MCP change, `save_as_checked`) is a change of an
  existing job: when the file is gone it answers `not_found` and writes
  nothing, so an AI save that was under way while the user deleted the job
  does not bring it back under its id; MCP tells the AI so. Creation with a
  given id and the editor's own save are unchanged.
- **Undo and Redo of a Revert are logged** (owner decision 2 of round 17,
  UX-1601). Revert all and a one-step Revert answer the revert entry they
  logged (`RevertedChanges.entry_ts_ms`); the editor's Ctrl+Z over that
  step calls `take_back_revert` (`Store::take_back_revert`), a revert of
  the revert, so the AI's steps stand and wait for review again; Redo
  takes the take-back back. Ctrl+Z over an AI's outside save is a revert
  from its oldest new entry (`Store::revert_to_counted_seen`). No Undo
  moves AI work in or out of the job without a log entry. Every such press
  names the newest log entry whose effect the editor has applied
  (`seen_ts`, set only when the editor applies a job read or a core
  answer); the core refuses with `revert_stale`, nothing written, when the
  log has a newer entry (an AI saved during the press), so a key press
  never reverts an AI change the user has not seen. The editor then reads
  the job again (the AI's save comes in as its own step) and says so under
  the Undo / Redo title. Because Undo and Redo are last in, first out, a
  revert from an older entry covers the steps undone after it, so any
  number of presses in a row work (round 18 design B, owner decision 2).
  Presses made while one is with the core are queued and run in order; a
  refusal drops the rest. MCP has the same as
  `revert_to` with the revert's `ts_ms`. The put-back of the offer's
  figures stays an ordinary undo step (UI-802).
- **History marks.** `ActivityItem.undone`: a change a standing revert
  undid; a revert only when it was taken back (the revert that undid it
  starts later than its own range), not when a later revert from further
  back swallowed it (its changes are still out). `created`: the entry that
  created the job, with no version before it; the AI tab draws no Revert on
  it, and Revert all goes back to the job as it was right after the
  creation. When only an AI's creation of the job waits, the banner offers
  Accept or Delete job (to the trash, restorable for 30 days; owner
  decision 3 of round 17). `took_out` / `put_back` (with `took_out_count`
  / `put_back_count`): for a revert, the times of the changes it took out
  and put back, oldest first, at most 20 (also in MCP `get_history`). The
  history decides the user's revert's sentence by them, never by the
  actors along a chain of reverts (UX-1701, round 18 design C): one AI
  change out reads "AI change reverted: “…”", several "AI changes
  reverted"; one put back "AI change put back: “…”", several "Revert of AI
  changes taken back"; both "AI changes: n reverted, m put back".
  `kind` is always sent (`null` for a change, ARCH-1601); the app reads a
  summary's words only for an item without the field.
- A revert keeps the edits made after the reverted step (the app's own
  saves are not logged): the store merges the inverse of the step onto the
  current file, using the version the step saved (`after`) as the base. When
  a later edit changed a value the step also set, the revert is refused with
  `revert_conflict` and the file stays as it is. Revert all undoes the steps
  one by one, latest first, the same way, so an edit the user made between
  two AI steps is kept too (or the whole revert is refused).
- A revert's change-log entry starts with the fixed English sentence the app
  translates (`Reverted: <summary>`, `Reverted <n> changes since: <summary>`);
  a revert of a revert says what it did and quotes the oldest change it
  touched, never the other revert (`Put back: <summary>`, `Put back <n>
  changes since: <summary>`, `Reverted <n> and put back <m> changes since:
  <summary>`, store/revert/mod.rs `revert_summary`, ERR-1703), so Undo and Redo never
  stack "Reverted: Reverted: …"; older entries keep their text;
  an AI's reason follows as ` (reason: <reason>)`. `<n>` counts the entries
  the revert undid: the user's own put-back of the offer's figures after the
  first undone entry stays and is not counted.
- A Revert button undoes the entry it is drawn on: the app sends that
  entry's time (`revert_last_change` with `expectTs`, MCP `ts_ms`) and the
  store refuses with `revert_stale` when another change is the latest by
  now (an AI saved between the draw and the press). The store takes the
  job's lock once for the whole revert (read the log, check the entry,
  merge, write), so an AI save waiting for the lock lands before the
  revert (then it is stale) or after it (then it waits for review), never
  in between (audit 2026-11-23 ERR-1002). Revert, Revert all, the
  put-back of the offer's figures and Accept wait for that lock at most a
  few seconds (`REFRESH_LOCK_WAIT`), then answer `busy` with nothing
  written; Revert all also returns how many entries it undid
  (`revert_changes` gives `{ project, undone }`).
- An AI's reason always ends its revert or put-back entry: the core cuts
  the quoted summary (and a very long reason, leaving the sentence 120
  characters) so `<sentence> (reason: <reason>)` fits the 500-character
  summary cap and ends with the entry's `reason` field.
- **The recalculation and its way back.** Whether a job's stored result is
  the engine's recalculation is one fact in the core,
  `Store::recalculation(id)` (the app's `result_recalculation`): the file's
  stored result has an origin record (`.activity/<id>.result.json`, local,
  never in a bundle) that names the engine's change-log entry and keeps the
  offer's result and the recalculated one, and the recalculated one is the
  file's. The record, not the log, holds the offer's figures, so they can
  be put back after the entry was trimmed from the log (the log keeps 50
  entries); a record of a round-9 build without them reads the entry and
  gets them copied in on the next logged save. The result card's "recalculated" line,
  the history's and the result card's "Put the offer's figures back"
  buttons, `get_project`'s `result_recalculation` and `get_history`'s
  `stored_result_recalculation` come from it alone, wherever the entry is in
  the log by now and whatever the job's status. So a result the user or an
  AI stored since shows neither; an editor Undo that brings the engine's
  result back shows both again; and an entry by `tectora` that came with a
  bundle (renamed `tectora (received)` on import) shows neither.
  `Store::restore_offer_result(id, entry_ts_ms, actor)` replaces only
  `result_snapshot` under the job's lock, refuses with `revert_stale` unless
  the stored result still is that recalculation, logs
  `Offer result restored (Tectora <to> -> <from>)…` with `restores:
  <entry_ts_ms>`, and pins the origin of the result it put back, so no later
  engine recalculates it. The user's restore entry neither ends nor joins an
  AI review, and Revert / Revert all of other entries leave it alone.
- What an entry is comes from its fields, never from its summary, which an
  AI writes freely (audit 2026-11-23 ARCH-1401): `ActivityEntry::kind` is
  `restore` for an entry with `restores`, `revert` for one with
  `undid_from` (or the user's own revert logged by Tectora 0.8.0 and older,
  told by its sentence), `refresh` for the engine's recalculation (also one
  received), and none for a change. The history items, the library card's
  `last_activity` / `changed_by_ai` and MCP `get_history` carry it as
  `kind`. "Revert the latest change" steps over reverts by `undid_from`
  only; an AI save summarised `Reverted: …` is undone as a change. The app
  translates Tectora's sentences only by `kind` and shows an AI's own
  summary in quotation marks.
- Revert all reports two numbers (`RevertedChanges`, audit 2026-11-23
  HUNT-1401, TEST-1402): `undone`, the undone entries that are changes
  (not reverts themselves, at least 1), which the history line
  `Reverted n changes since: …` names; and `undone_ai`, the undone entries
  by an AI client (an actor outside `RESERVED_ACTORS`), which the app
  compares with the AI steps its banner showed for the "reverted too"
  notice. A revert that ends where the job already is writes nothing and
  reports 0 and 0.
  A bundle carries no offer figures (Jakub's decision 2026-11-23): the
  app's export of a recalculated offer warns the user, and MCP `export_job`
  adds a `note` with both sets of figures and the way back
  (`restore_offer_result`, then export again).
- A stored result with an impossible date is left out when a job is read
  (`Store::load_warnings`, code `result_dropped`): the app says so on open,
  MCP `get_project` lists it as `load_warnings`, and the next MCP write,
  which saves the job without it, repeats it in its `note` and
  `load_warnings`. The dropped figures are not kept in the change log
  (Jakub's decision 2026-11-23: the date is impossible, the warnings tell).
  Names over 200 characters are cut when a job is read (code `labels_cut`):
  the next MCP write stores the cut names and says only that in its `note`,
  never that offer figures were lost (audit r24 ARCH-2301).
- A bundle imported into a library that already has its job (same name and
  number) overwrites nothing: the copy is named "… (2)", and `import_job`
  answers `copy_of` and a `note` (owner decision 3 of audit r24).
- "Changed by AI" is one rule, `store::changed_by_ai`: the newest entry that
  is neither the engine's nor a restore of the offer's figures is an AI
  client's. `ProjectSummary.changed_by_ai` carries it for the library's
  filter, count and badge; `list_projects` `by_ai` reads the same field.
- Opening a job checks without the job's lock whether a recalculation is
  due (status, stored result, origin); only a due one takes the lock, waits
  for it three seconds at most and then opens the job as it is.
- Saves never overwrite each other. The app saves with
  `save_project_checked` (`Store::save_checked`): only if the file still
  holds the version the editor last read or wrote, otherwise it gets the
  current file back, merges its edits onto it (the outside edit wins where
  both changed a value; the local one stays in undo) and saves again. MCP
  writes check the version the tool loaded in the same way
  (`Store::save_as_checked`) and merge onto a user edit saved meanwhile, or
  refuse when both changed the same value. The check and the write run under
  the job's lock file `.activity/<id>.lock`, shared by all processes.
- Tectora manages the library's own folders (`.activity`, `.files`,
  `.files/<id>`, `.trash`, `exports`) and lock files itself. A link or a
  plain file in place of one of them, or a folder with files where a lock
  file belongs, is refused, never written through, read or moved: new jobs,
  saves, deletes, file removals, copies, `list_files` and exports then
  answer `foreign_entry` with the path in the detail. What a link points to
  is kept; the way back is to move that folder into the library in the
  link's place (deleting the link would hide every job's history or files).
  The library screen names such an entry before anything is edited. An
  empty folder, a pipe or a link at a lock file's path is replaced by a plain
  lock file. A received job's history keeps the newest 50 changes, as every
  change log does; `get_history` hands out at most those.

A skill for AI clients (Claude Desktop, Codex, Antigravity) that describes
the drawing workflow is in `integrations/skills/tectora-roof/SKILL.md`.
