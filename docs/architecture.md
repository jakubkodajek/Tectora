# Architecture

Tectora is one Rust workspace with three front ends over one core. Every roof
number comes from `tectora-core`; the desktop app, the CLI and the MCP server
only call it. This file is the map; the details live in the module docs
(`//!` at the top of each file) and in the documents linked below.

```mermaid
flowchart LR
    subgraph clients[Clients]
        UI[Svelte 5 UI<br/>app/src]
        AI[AI client<br/>Claude, Codex, Gemini …]
        SH[Shell / scripts]
    end
    subgraph bin[Binaries]
        TAURI[Tauri 2 shell<br/>app/src-tauri<br/>commands + folder watcher]
        MCP[tectora-mcp<br/>MCP over stdio]
        CLI[tectora-cli<br/>tectora info, calc, mcp, schema,<br/>export-job, import-job]
    end
    CORE[tectora-core<br/>model, engine, edit ops,<br/>store, bundles, snapshots]
    LIB[(Job library folder<br/>*.tectora, .activity/,<br/>attachments)]
    SET[(settings.json<br/>per-user config dir)]

    UI -- invoke --> TAURI
    AI -- JSON-RPC stdio --> MCP
    SH --> CLI
    CLI --> MCP
    TAURI --> CORE
    MCP --> CORE
    CLI --> CORE
    CORE --> LIB
    CORE --> SET
    LIB -. notify watcher .-> TAURI
```

The installed app binary is also the MCP server: `Tectora mcp` serves MCP on
stdin/stdout and opens no window (`app/src-tauri/src/main.rs`).

## Crates and folders

| path | role | depends on |
| --- | --- | --- |
| `crates/tectora-core` | everything about roofs and jobs; pure and deterministic. Integration tests by subject in `tests/` (shared helpers in `tests/support/`, the tower tests in `tests/tower/`) | `serde`, `geo`, `schemars`, `zip`, `dirs` |
| `crates/tectora-mcp` | MCP server: JSON-RPC over stdio (`protocol.rs`), the server state, shared writes and the dispatch (`server.rs`), argument parsing (`args.rs`), answer shaping (`present.rs`), each tool's schema and handler by domain (`tools/`: library, walls, objects, results, review, helpers, files, reports, drawings, settings; `tools/mod.rs` keeps the `tools/list` order and annotations), the calculation and PDF worker (`worker.rs`), tests by subject (`src/tests/`), `guide.md` for AI clients | core |
| `crates/tectora-drawing` | reads technical drawings (PDF) for the MCP drawing tools: page info, rendered crops, vector lines, measurements; no roof code | `hayro` |
| `crates/tectora-cli` | the `tectora` binary (clap) | core, mcp |
| `crates/tectora-relay` | HTTP client for the bug-report relay (one POST, redirects followed, one deadline); no roof code | `reqwest`, `base64` |
| `app/src-tauri` | Tauri commands over the core, folder watcher, single instance, file associations | core, mcp, `notify`, Tauri plugins |
| `app/src` | Svelte 5 + TypeScript UI, three.js 3D, translations, theme tokens | Tauri API only |
| `tests/fixtures` | DACAD's own outputs the core is checked against | |
| `integrations/skills/tectora-roof` | skill end users give their AI client for drawing-to-roof | MCP tools |

No roof math lives in TypeScript. `app/src/lib/api.ts` is the only place the
UI talks to the backend. Every committed edit (a dialog's OK, a typed field, a
click that creates something) is an `edit/` operation behind a command in
`commands.rs`; forms show live figures by asking the core after a short pause
(`lib/latest.ts`, newest answer wins). What stays in TypeScript is
presentation that must answer during a pointer drag or draws calculated data,
and the migration of the older copies is not finished: ADR-0005 lists what
moved, what stays and why, and what is still to move (`transform.ts`,
`dormers.ts`, `corners.ts`), with `editparity.test.ts` guarding the copies that
remain.

## Inside `tectora-core`

| module | what it does |
| --- | --- |
| `model/` | `Project` and its parts, walls (`EdgeDef`), dormers, chimneys, windows, openings, job info, `guarded` (catch panics), JSON schema (`mod.rs`); `limits` (`check_input`, `check_limits`, counts and ranges), `problems` (`Project::problems` and the wall-loop geometry), `migrate` (older file formats) |
| `walls` | chains DACAD-style wall lists into closed roof parts and open dormer polylines |
| `calc/` | the calculation pipeline: `calc::generate_project` (cleaning, towers' shafts, blame), `departure` (the departures where the core stops and the checked fallback), `wall_area` (DACAD's wall area) |
| `result` | the result every path gives: `RoofGeometry`, `RoofFace`, `RoofLine`, `LineKind`, `CalcError`, `RoofQuantities` (also under the former path `roof::*`) |
| `engine/` | the main path: project → DACAD RD2 (`rd2_write`) → `dcore` → core SOL (one roof) or core SOL + INT + W3D → `modell` (several roofs) → `RoofGeometry` per part (`sol_result`) |
| `dcore/` | 1:1 port of DACAD's roof core, validated against an emulator of the original (`dcore/PORTING.md`) |
| `modell/` | port of DACAD's Modellverschnitt, which joins several roofs; float32 quirks kept on purpose |
| `coresol/` | DACAD's intermediate files: RD2 reader, core SOL, INT and W3D writers |
| `sweep/` (`skeleton`, `raised`, `join`, `gable_wall`, `producer`, `assemble`) | Tectora's own weighted straight-skeleton sweep engine: used when the core path fails for a reason of ours, and, for a building standing clear of the others, as the last departure after a DACAD error (decision 2026-11-14, `.claude/rules/core.md`) |
| `openings`, `dormer`, `flat` | windows, chimneys, openings, dormers and flat roofs applied as DACAD does; `openings::generate_project` (a re-export of `calc::generate_project`) is the entry point for every caller |
| `tower/` | towers and turrets (ADR 0009): a closed-form roof of tiers over a convex shaft, added to the totals, lines and list; the shaft is cut out of the roofs as a chimney (`calc::with_tower_shafts`). `mod.rs` (types, limits), `validate` (`Tower::problems`), `outline` (shape, rounded corners, arcs), `calc` (tiers, eave band), `job` (results, quantities, line totals, drawing detail), `shaft` (where the shaft meets the roofs) |
| `check/` | plausibility warnings for roofs that are DACAD-identical but geometrically odd; `check::sound`, the self-check every departure from the core's result must pass. `mod.rs` (`WarningKind`, `RoofWarning`, `check`, `check_cut`, `job_warnings`, tolerances, shared geometry helpers), `outline` (eave outline, `measure`), `joins` (between buildings), `objects` (windows, chimneys, openings, towers, dormers), `manual` (hand-drawn faces), `planes` (parallel and merged planes), `sound` (`Fit`, `sound`) |
| `roofcheck/` | the roof check shared by the app (`commands::roof_check`) and MCP `check_roof`: `calc` (calculation errors, warnings, model problems), `evidence` (readings recorded with `edit::evidence::set_evidence` against the calculated values), `drawing` (wall and roof lines against a roof plan's vector lines through the `DrawnLines` trait, which the MCP drawing worker answers), `process` (attachments, job data); `mod.rs` (`RoofCheck`, `CheckItem`, status, item cap, non-finite guard) |
| `export/` | the offer exports: `list` (the price-sheet text list), `summary` (its rows as numbers), `sheet` (the plan sheet layout), `labels` (label placement), `svg`, `pdf`; `mod.rs` holds the checked entry points (`checked*`, `preview`) |
| `coplanar`, `wing_split` | the two departures tried where the core stops: parallel planes joined into one face, a low wing calculated as a lean-to against the house wall |
| `quantities`, `report` | quantities by DACAD line code and by material; `report::calc` builds what the UI, CLI and MCP show |
| `edit/` | editor operations shared by the UI and MCP: dormer kinds, transforms, round roof, calculation helpers (`edit::helper` is the one entry the dialog and MCP `roof_helper` call), returning `Patches` |
| `commands` | the bodies of the app's Tauri commands (calc, helpers, shape operations), shared with the browser preview's bridge and tested in the core crate |
| `checksession/` | the check session of an independent AI checker (ADR 0011): the sidecar file's types, limits and cleaning (`mod.rs`, read fail-open: damaged, oversized or newer reads as no check), the checklist, finding targets with a snapshot resolved as same / changed / gone (`targets`), the rules (`rules`: start, report, strict finish with derived scale, count and reading findings, cancel, expiry 30 min after the last call with the handle or 2 h, two fix rounds then hand-over, `incomplete` when nothing measurable was checked, Accept, Revert all and the user's own edit; open findings never trimmed, every text limited in bytes so the file stays under 2 MiB) and the read view (`status`); the store's `check.rs` runs them under the job's lock and gates AI writes (a file the system cannot read refuses them `io`); the user's save, Accept and Revert all update the file after the act, best effort, and say a failure in the live status (`check_not_reset`) |
| `store/` | the job library: one `.tectora` per job, attachments, activity log with previous versions, `live.json`. One file per responsibility: `mod.rs` (the `Store`, paths, actors, locks), `error`, `fsio` (synced writes, bounded reads, foreign entries, lock files), `version`, `ids`, `summary` (library cards), `activity` (change log), `save`, `recalc` (stored result), `revert/` (`chain`: log analysis), `review/` (`legacy` walk), `baseline` (ADR 0007), `trash`, `files` (attachments), `live`; tests by topic in `store/tests/` |
| `bundle`, `snapshot`, `diff`, `settings`, `examples` | `.tectorajob` ZIPs, stored result, change lists for review, user settings, example gallery |
| `assistants` (`agents`) | Connect AI: writes Tectora's MCP entry into Claude Desktop's, Codex's and Antigravity's configuration, then the checker agent `tectora-roof-checker` into their agent folders (ADR 0012), rendered at run time from one source (`assistants/checker.md`) with a marker hashing its own content; a file Tectora did not write, or one edited since, is never written over |

## Calculation pipeline

```mermaid
flowchart TD
    P[Project] --> V{validate each part,<br/>drop invalid extras}
    V --> F{flat roof?}
    F -- yes --> FL[flat::generate_project]
    F -- no --> E[engine::generate]
    E -- Ok --> G[RoofGeometry per part]
    E -- Failure::Dacad --> D{building stands alone:<br/>merged planes, lean-to wing<br/>or sweep passes check::sound?}
    D -- yes --> N[roof with a notice]
    D -- no --> ERR[DACAD's error per part,<br/>no roof]
    N --> G
    E -- Failure::Ours --> MR[sweep fallback]
    MR --> G
    FL --> G
    G --> C[check: plausibility warnings]
    C --> R[report::calc<br/>geometry, quantities, line codes, problems]
```

Entry point: `openings::generate_project`, a re-export of `calc::generate_project`
(`crates/tectora-core/src/calc/mod.rs`).
A `Failure::Dacad` is a result, not a bug: DACAD ends with the same error.

**Departures.** Where the core stops on a building that stands clear of the
others, `calc::generate_valid` tries, on the building without its
objects, `coplanar::merged` (two parallel wall planes a few centimetres
apart calculated as one face), `wing_split::split_roof` (a wing whose eave
is too low to reach the house roof, calculated as a lean-to against the
house wall) and then the sweep engine. The first result that passes
`check::sound` is used: faces planar at their walls' pitches and eave
heights, a simple outline each, the plan covered once, every line on a
face side, no plausibility warning. Windows, chimneys, openings and dormers
are then applied as on any roof, and the part carries the notice
`merged_planes`, `wing_joined` or `not_calculated_by_core`. If none passes,
DACAD's error stays: an error is better than a wrong roof. A roof the core
does calculate is never replaced, with one exception: a building alone whose
two planes are one plane but for a centimetre step gets the merged face
(`merged_planes`). The wall area of a departed roof comes from
`calc::wall_area::wall_area_under`, which repeats the core's wall stage on the
departed faces. Limits: one wing per building (`wing_split::MAX_CUTS`
candidates), 64 walls for the split and 256 for the sweep.

**High gables.** Before those ways, where the core stops (or cannot run)
and a building whose own roof does not close has gable walls with their
eave above every eave wall's (a lean-to garage drawn at the default
height whose eave wall was then lowered), `calc::departure::gables_lowered`
calculates the job with those gables at its highest eave. A gable's eave
changes no figure of a single closed roof (joined to another building the
verge may differ by a few centimetres); clad gables, whose height sets the
cladding area, are never lowered. The building must then pass
`check::sound` alone and the whole job must calculate by the core; the
building carries the notice `gables_lowered` (gable walls, eave height).
Buildings whose roof closes keep their high gables (a gable wall standing
above a lower roof, KRUPA006).

**Dormers left out.** Next, where the job calculates without its dormers
and some dormers each stop the core on their own (a dormer
set on an inner corner, reaching over the valley into the other wing),
`calc::departure::dormers_left_out` calculates the job without those dormers.
The roof and the other dormers stay the core's result; the building
nearest each dormer left out carries the warning `dormer_not_calculated`
(its area and lines are missing, so the user has to move it). Each dormer
is tried on its own building and the buildings joined with it, not on the
whole job; the result is used only when the whole job with the kept
dormers is the core's roof. These tries are counted against a budget of
wall-runs (`openings::retry`); a try refused on it ends that departure
only, and a building that keeps the core's error then also says
`retries_skipped`. That budget is the one bound: there is no count of
dormers per job (audit r24 MATH-2301). With several buildings, a
building that fails on its own is tried with only its own dormers (those
nearest to it), and a dormer whose building fails is not reported as off
the roof of another building.

**A failure of ours.** Where the core path cannot run at all
(`Failure::Ours`), `calc::departure::fallback_checked` gives each building that
stands clear of the others its own calculation: the core on that building
alone where it runs, else the sweep, which must pass `check::sound` too
(`not_calculated_by_core`). A building with no sound roof carries an error
of its own ("the roof faces do not close", kind `open_faces`) and the
others keep their roofs. Buildings that touch each other are joined by the
fallback without the self-check and each says `not_calculated_by_core`.

**Joined buildings** (audit 2026-12-13 round 2, `calc/groups.rs`,
`calc/poses.rs`, `engine/join_repair.rs`). Buildings whose eave outlines
overlap or lie within 5 cm form a group; each group, of one building or
more (also a job of one building), is calculated on its own from its own
origin, its lowest wall corner, so its figures do not depend on where the
job lies (round 3 HUNT-202). A group of two or more is calculated in its eight axis poses (quarter
turns, each mirrored, lowest corner at the origin), each result is mapped
back and audited: the area audit books a face by its walked loops less
what covers it where the join's figure is more than 0.25 m² off, the line
audit restores lost abutments, valleys and verges. The rank, lower first:
errors; negative or over-cut faces; how far the buildings' final areas lie
from their own roofs less what covers them (in steps of 0.15 m² above the
least of the poses: the kept pose is the one the buildings' own roofs
confirm); the m² and lines the audits changed; `uncovered_plan` and
`doubled_line`; departures; a shape key that only breaks ties. Pose 0 is
kept when it gives the same figures as the best. Groups with recorded
walls, over 120 walls, or a building covered by or inside another are
calculated in pose 0 only.

How the core is proven: `docs/core-verification.md` (fixtures, closed forms,
invariants, properties) and `dcore/PORTING.md` (emulator).

## Job library and live AI review

```mermaid
sequenceDiagram
    participant AI as AI client
    participant M as tectora mcp
    participant S as core::Store (job folder)
    participant W as app watcher (notify)
    participant U as Svelte UI
    AI->>M: tools/call update_edges {summary}
    M->>S: write .activity/live.json ("Calculating …")
    M->>S: save_as(project, actor, summary)
    S->>S: append .activity/<id>.jsonl (changes + previous version)
    S-->>W: file events
    W-->>U: reload job, list of changes
    U->>U: banner with summary, changed walls in orange
    U->>S: Accept, or Revert (revert_last_change / revert_changes)
```

The library folder is `$TECTORA_PROJECTS_DIR` or `Documents/Tectora`;
settings are in the per-user config folder (`TECTORA_CONFIG_DIR` overrides
it). Details: `docs/ai-integration.md`, `crates/tectora-core/src/store/`.

**Editor edits while the job reloads.** An edit that waits for the core (a
typed building height, a dormer width the core checks, Duplicate, a status
change that stores the result) may still be out when an AI save reloads the
job. One rule covers all of them (`app/src/lib/jobedits.ts`): the edit
holds the item it was made for from the moment of input; edits run one
after another, each on the job as the one before left it; when the job is
replaced from outside (reload, merge on a save conflict, Revert) the editor
compares the file before and after that save (both in the core's form) and
moves every hold with its item, or lets it go when the save changed or
removed the item. An edit whose item was let go is refused with a warning
that names the object (the field stays marked until the next input); an
AI save of other things never refuses it, nor does the user's own earlier
step, and an edit whose item the user deleted himself ends quietly. While
the user drags an object, a building or a corner no answer is applied (a
drag rebuilds the job from its start, or changes it, at every step); the
edit is asked again on the dragged job once the drag ends.

**A drag is one transaction** (`app/src/lib/dragsession.ts`, rule 7 of
`jobedits.ts`): from the press on an object, the selected building or a
corner until its result is in the history, the drag is the only writer of
the job. The session has one state (idle, armed, moving, settling) and one
way out, which ends the pause of the core's answers. While it is open the
user's input is refused, not replayed: keys do nothing, the toolbar, bars,
dock and header are `inert`, another pointer is ignored by the plan (every
`onpointerdown` of the plan goes through one `press`); only Escape (cancel,
the job goes back to the press) and F3 pass. What is not the user's waits
for the end of the drag: answers of the core, an outside save of this job
(the reload runs once, after the drop), follow mode (the editor counts as
busy). While the drop is with the core (a building's move, a corner's merge)
the editor stays closed and the status bar says saving; Undo and Redo
pressed then run right after it, so one Undo undoes exactly the drop.
Leaving the job ends the drag where it is. A write that slips past these
guards throws in the dev build and ends the drag where the job is in a
release. Undo and Redo also wait for edits still with the core. A number field reused for the next
item (PageDown in a bar) forgets what it sent for the one before (its
`key`). The bars' selection follows its item the same way.

Revert, Revert all and the put-back of the offer's figures are the same kind
of transaction (`CoreAction`, dragsession.ts), in two phases. The press first
waits, input still open and at most 3 s, for the edits still with the core
and for the save, then claims the call in the same tick; past 3 s it answers
`busy` and changes nothing. While the call is out every writer path is
refused: the editor's own DOM refusal, plus one module gate
(`anyWriterOpen()`, `gatedKeys()`) asked by every window-level listener,
the window presses that commit a field and toast actions;
`gate.scan.test.ts` fails on a new entry point that does not ask it.
`commit()` and the undo step refuse a write while the call is out (throw in
the dev build, dropped with a notice in a release). Leaving waits for the
answer, and a failure is told also after the editor is gone, naming the job.

**The independent check** (ADR 0011, ADR 0012). A checker with a fresh
context, usually a subagent the builder starts itself after step 6 (else
the same chat, recorded as not independent, or another chat; `start_check`'s
`mode`, kept with the check and shown as `independent`), checks a roof the
builder made: `start_check` opens a check session in
`.activity/<id>.check.json` under the job's lock and returns a `check_id`
handle; while it is open every AI write to that job is refused
`check_open`, in the store (`log_and_write`, `delete`, attaching, removing
and restoring a drawing) and earlier in the MCP dispatch
(`tools/session.rs`, a scan test registers every write tool and its job
argument). The checker reports findings with a target snapshot and ends
with a strict `finish_check`. After two fix rounds with findings, AI writes
are refused `fix_rounds_used` until the user's Accept, Revert all (which
also cancels an open check), the user's own save of the job or the user's
Allow another fix round.
The user and Tectora's own actors are never gated. The checker's actor is
`<client> (check)`, shown in the live line, check events and findings.
The user's side is in the app: the store's `check_user.rs`
(`decide_finding`, `confirm_unsure`, `end_check`, `allow_fix_round`, each
under the job's brief lock, no MCP tool) behind the Tauri commands of the
same names and `check_status`; `checksession::status` computes each
finding's and unsure value's plan `mark` (no geometry in the app). The
AI tab's findings panel (`CheckPanel.svelte`, pure `checkpanel.ts`) and
the plan marks read that status on open, on the watcher's `check-changed`
event (a changed check file or notice marker) and with every history
read. When the check cannot be updated after the user's act, a small
marker `.activity/<id>.check.notice.json` keeps a lasting notice until a
later reset or the user's End check applies it.

The settings file is changed only through `Settings::update` (read, change
and write under one lock file), so the app and an MCP server writing at the
same moment do not drop each other's change.

## Files

| file | format | written by |
| --- | --- | --- |
| `*.tectora` | JSON, `docs/tectora.schema.json`, versioned with migrations on load, newer neither read nor overwritten; unknown top-level keys kept (at most 64 KB and 32 levels deep, a key named `__proto__` dropped) | core `store` |
| `*.tectorajob` | ZIP: `manifest.json`, `project.tectora`, `history.jsonl`, `preview.svg`, `files/` | core `bundle` |
| `.activity/<id>.jsonl`, `.activity/live.json` | change log with previous versions; current AI activity | core `store`, MCP |
| `.activity/<id>.check.json` | the check session (own `format`, at most 2 MiB, read fail-open; the store never writes a file its reader refuses), moved with the job to the trash, not copied or bundled | core `store`, MCP, the app's findings panel |
| `.activity/<id>.check.notice.json` | lasting notice that the check could not be updated after the user's act (`{act, at_ms}`, at most 1 KB, unknown acts read as none), moved with the job | core `store` |
| `settings.json` | user settings, unknown keys kept | core `settings` |
| `<config>/reports/outbox/*.zip` and sidecars, `sent.jsonl` | bug reports waiting to be sent or sent (ZIP with `report.json`) | core `outbox`, `bugreport` |

All of them are untrusted input: ids, sizes and coordinate ranges are checked
before anything is calculated or written, and calculations run inside
`model::guarded`. A calculation of a whole job (the app's commands, the
browser preview, `tectora calc`, the MCP calculating and export tools) also
runs in `work::calculate`: the joins of several buildings count their work
and stop at `work::LIMIT` with `too_complex`, so buildings stacked on top of
each other, though inside the count limits, cannot keep a core busy for
minutes. It is counted, not timed, and the same on every machine. PDF drawings (MCP drawing tools) are read in a child
process of the same executable with a heap cap and a time limit
(`tectora-mcp/src/worker.rs`), because the PDF reader itself has no limit
on inflated streams or nested forms.

## Bug reports: outbox and relay

"Report a bug" (app) and `create_bug_report` (MCP) build a ZIP in
`tectora-core::bugreport` (job bundle, `report.json`, plan SVG, 3D PNG, redacted
log tails, `manifest.json` with `left_out`). The ZIP is written into the outbox
and never sent by the builder itself:

```mermaid
sequenceDiagram
    participant U as App button / MCP tool
    participant O as core::outbox (config folder)
    participant R as tectora-relay
    participant G as Apps Script relay (owner's account)
    U->>O: create: ZIP + sidecar, state waiting (local without a relay, held from MCP)
    O-->>U: sending / held (the command never waits for the network)
    O->>R: drain (background thread woken by the app's create, or the user's Send): one POST, key, meta
    R->>G: POST (302 followed with GET)
    G->>G: Drive file in the owner's folder, GitHub issue from meta
    G-->>R: ok, issue url / error code
    R-->>O: Receipt or Retry / Permanent
    O->>O: sent.jsonl line, or backoff in the sidecar
```

- Location: `<config>/reports/outbox/` (`settings::config_dir()`); sent
  reports are listed in `sent.jsonl` (lock around append and trim). The
  `reports_dir` setting no longer exists.
- States: `waiting` (retried with backoff, at most 6 h apart), `sent`,
  `failed` (permanent refusal, shown with its code and "Save as"), `local`
  (made by a build without a relay key; uploaded only by an explicit Send
  now), `held` (made over MCP: sent only by the colleague's Send in the app,
  `Outbox::drain_as` with `user`; never by an MCP tool or the background
  drain). A `bad_key` refusal recorded by another app version is tried once
  more by itself. The drain stops at the first offline error and never
  blocks the commands: the app's `create_bug_report` only queues and wakes
  the drain thread, send-now uses `try_lock`.
- The relay (`integrations/report-relay/Code.gs`) checks the key, size and
  day/minute limits, keeps the report id idempotent, writes the ZIP to Drive
  and opens one issue from the allow-listed `meta`, only in a private
  `GITHUB_REPO` (checked with GitHub). The issue carries no customer data,
  job name or reporter name.
- Endpoint and key come from `option_env!` (`TECTORA_REPORT_URL`,
  `TECTORA_REPORT_KEY`, GitHub Actions secrets) and are checked by
  `tectora-relay` `Config::checked`; `examples/check-config.rs` checks them
  in the release workflow. Decision: ADR-0008.

## Development and CI

- Browser preview: `npm run preview` runs `crates/tectora-core/examples/ui_bridge.rs`
  (the Tauri commands over a real library in `target/ui-preview-library`)
  with Vite and `app/src/dev/tauri-mock.ts`. A new Tauri command must be
  added there too.
- `.github/workflows/build.yml`: tests on Ubuntu, then macOS universal
  `.dmg` and Windows NSIS `.exe`; `release.yml` publishes signed installers
  and the in-app update from an annotated tag `v<version>`
  (`docs/releasing.md`). `e2e.yml` runs the Playwright suite in `app/e2e`.
- `.github/workflows/core-stress.yml`: nightly property and invariant tests
  with 20 000 cases.
- `.github/workflows/agent-config.yml`: agent files in sync, hooks behave,
  JSON valid.

## Key decisions

`docs/adr/` (ADR-0002 stack, ADR-0003 DACAD core as engine) and
`memory/decisions.md`.
