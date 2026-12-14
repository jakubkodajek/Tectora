# Lessons learned

Short imperative rules learned the hard way. Add one when the same mistake
happens twice or a review finding would have been prevented by a rule.
Newest first. Format: `- YYYY-MM-DD: <rule> (why: <one line, with the commit or PR>)`

- 2026-12-14: Tidy the result of every incremental polygon union (doubled corners, zero-width spikes) and count its input; the overlay library turns nanometre spikes into thousands of polygons (why: round 3 ARCH-201, the covered region of fan_30 grew to 1.5 million corners and ran minutes; audit-r3-core r3b).
- 2026-12-14: Run the private sample test before and after any change above the core and paste its count line; a plan that moves or regroups a job names the samples it will change before it is built (why: audit round 2 TEST-101, the frames of efc3cb4 moved HINT04 and TRAING06 while the PR said "29/34 as before"; audit-r2-core 02d3789).
- 2026-12-05: Never write a file the store's own reader would refuse: run the reader's checks and size limit before every write, because a fail-open reader turns a writer bug into silent data loss (why: check-session round 1, BUG-001/002, the check file outgrew its own 2 MiB limit and read back as no check; 3d3d194).
- 2026-12-05: A sidecar file beside the job never fails or blocks the user's own save, Accept or Revert: do the user's act first, update the sidecar best effort and report a failure beside the success; and never let an unreadable sidecar leave an AI freer than the user (why: check-session round 2, ARCH-001..003, BUG-104; c8a4bdd).
- 2026-12-05: Treat fields that are not roof input as metadata: limits on their counts only, never refuse the roof for their values, and decide at design time how a job refused for them gets repaired (why: roof-check fix rounds 1-2, evidence values refused whole jobs (ERR-005, ce1c2e8) and a counter at u32::MAX from a file had no repair (ARCH-001, 8923e25)).
- 2026-12-05: A file-format bump also regenerates the edit parity cases (`TECTORA_WRITE_EDIT_CASES=1`), not only the schema; follow the bump list in `.claude/rules/core.md` (why: format 5 needed a follow-up commit for `tests/fixtures/edit/parity.json`, 7fc5e6a).
- 2026-11-28: Register new code in the scan tests and never rename it to dodge them; a scan that fails is a finding to fix (why: two review rounds of the bug report, an implementer renamed code past `app_commands` and `gate.scan`; aad380c and fix-r2).
- 2026-11-24: In E2E wait for a gate (a held route, an answer, an event), never a fixed hold or sleep; and click covered or inert controls with the real mouse (why: fixed holds flaked in audit-r7-drag, r19-b and r20-b; `inert` and overlays were missed by `.click()` until real-mouse tests, PR #55 rounds 18-21).
- 2026-11-24: A rule that must survive a trimmed log keeps its own state file, not a walk over the log (why: four rounds of log-walk review fixes broke on the 50-entry trim; ADR 0007 baseline file, PR #55).
- 2026-11-14: Draw 3D walls up to the roof over the wall line, never to the eave or building height; the eave is measured at the overhang line (why: gaps under every roof with an overhang and stacked walls, f5d9531).
- 2026-11-14: Pick a new id and write its file under one lock, and never reuse an id that still has leftovers (why: TEST-001 and ERR-005, two jobs became one and a new job inherited old drawings).
- 2026-11-10: Check every number a closed form returns with `is_finite` before it reaches the project; serde_json writes inf/NaN as null and the job no longer opens (why: MATH-001 in the dormer-window review, `check_values` now round-trips the project).
- 2026-11-08: Number fields only through `use:numeric`, never native `type="number"`; commit before the press that changes the selection (why: typed values were lost or landed on the next wall in WebKit; e7e6b5f, `numeric.test.ts` guards it).
- 2026-11-08: When fixing a bug a user hit, add its class and guard test to `.claude/skills/tectora-review/edge-cases.md` (why: the same input / second-building / 3D-gable bugs reached the user one after another).
- 2026-11-08: Turn core polygons into geometry from their full extent, never from the first edge (why: a gable cut by a second roof starts with a vertical edge and was drawn skewed; 426516a).
- 2026-11-07: Run `make check` and show its result lines before calling anything done (why: agents tend to declare success early; the gate is cheap).
- 2026-11-03: When adding a field to the project, check it against `check_limits`; scan only input geometry, not metadata (why: 23a7ac6, the stored result's timestamp made every non-draft job "out of range").
- 2026-11-02: Validate the size of every number from a file before it reaches the core (why: 298c06a, x = -1e308 from the JSON fuzz passed validation and panicked in the polygon clipper; now `model::MAX_COORD`).
- 2026-11-02: Before calling a roof deviation a bug, run it through the DACAD core emulator (why: 298c06a, all 73 "wrong" roofs from the property tests were byte-identical to DACAD).
- 2026-11-02: Use one term per concept in every language and keep German DACAD labels out of the UI (why: 66b7030 had to unify zakázka/návrh and replace literal DACAD labels; the i18n test now enforces it).
- 2026-11-02: Keep `.DAD` reading in dev tools only (why: 911032e removed DACAD import from the app, CLI and MCP; the reader lives in `examples/support/`).
- Always: `await window.confirm` under Tauri (why: with the dialog plugin it returns a Promise, which is always truthy; rule in `AGENTS.md`).
