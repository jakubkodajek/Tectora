# ADR-0010: The roof check and the builder / checker roles are plain MCP tools

- **Status:** Accepted by Jakub on 2026-12-08
- **Date:** 2026-12-05
- **Deciders:** Jakub Kodajek (to accept)

## Context

The goal for AI (2026-11-02) is that an AI builds the roof from technical
drawings and a colleague only reviews it. Today one AI client builds the
roof and checks its own work: step 6 of the guide's six-step order is a
look at the overlay and a comparison written as free text into the job
notes. Nothing in Tectora can tell whether that check happened, what was
read from which sheet, or what the builder was unsure about (ROADMAP,
"Review flow").

Jakub asked (2026-12-05) for two roles working in the app over MCP, one
that builds and one that validates, and set the constraint: **it must work
in every client** the colleagues use (Claude Desktop, Codex, Antigravity).

Forces:

- An agent never runs in the MCP server; it runs in the client. The server
  can only offer tools and return text.
- The three clients share exactly one MCP feature: **tools**. Prompts are
  not supported by Codex and Antigravity; sampling (the server asking the
  client's model) is deprecated in the MCP specification of 2026-07-28;
  skills delivered over MCP have no host support yet.
- Tectora is offline first and calls no LLM API (`memory/project-context.md`).
- All roof logic is in `tectora-core`; every value the app shows is readable
  over MCP and the reverse for every editor operation (MCP parity).
- PDFs are read only in a child process with a memory and time cap
  (`tectora-mcp/src/worker.rs`); the core has no PDF dependency.
- Every model field raises the file format version (ADR-0004).

## Options considered

1. **Client-side roles only** (two prompts or subagent packs per client: a
   builder and a checker). Pros: no server change. Cons: three packs to
   keep in step, nothing enforces that the check ran or that the checker
   did not edit, no trace in the job, and no help for a client without
   subagents.
2. **Server asks a model** (MCP sampling, or an LLM API key inside the
   app). Pros: the server could run the checker itself. Cons: sampling is
   deprecated and not offered by all three clients; an in-app model needs
   a network, a key and a provider choice, against "offline first"; the
   result would not be reproducible.
3. **MCP prompts per role.** Cons: two of the three clients do not support
   prompts.
4. **Roles enforced by the server through tools, deterministic check
   first.** The server offers (a) a deterministic check with no model in
   it, computed in the core, and (b) later a check session by handle: a
   tool mints a `check_id`, the checker passes it as an ordinary argument,
   may only read and report findings, and the server refuses AI writes to
   that job while the session is open. Roles are what the tools allow, not
   what a client promises. Pros: works in every client, testable,
   reproducible, visible in the app. Cons: the server cannot know that two
   different agents hold the two roles; it can only make the checker's
   path read-only and record who did what.

## Decision

We choose **option 4**, in two steps.

**Step A (this change): a deterministic roof check and recorded evidence.**

- `tectora_core::roofcheck` checks a job without any model and returns
  items with a stable `code`, a `status` (`ok`, `warning`, `cannot_check`),
  the numbers behind it and its target (part, wall, object, reading,
  sheet). Groups: the calculation (errors, warnings, notices, input
  notices), the fit of the walls and of the ridges, hips and valleys to
  the drawn lines of the roof plan, the recorded readings against the
  calculation, and a few facts about the job (sheets attached, job data,
  notes).
- The builder records **evidence** in the job: the sheets it used (file,
  page, role, measured scale, sheet origin of the model) and every value it
  read (kind, value, text as printed, sheet and position, the part or wall
  it belongs to, `unsure`, a note). It is a top-level field of the job
  file (`evidence`, format version 5), so it is saved, reviewed, reverted,
  copied and exported with the job by the existing code. It is not roof
  input: it never makes a stored offer result stale, and a value out of
  range in it never blocks the roof calculation (the check flags it).
- Reading ids are stable through a counter in the evidence
  (`next_reading_id`, amendment of fix round 1): a new reading gets the
  counter, which only goes up, so an id is never handed out again after
  its reading was removed (also not after the evidence was emptied: the
  counter stays); ids are u32 from 1; a file with id 0 or duplicate ids
  is repaired on load (the first keeps its id, the others get new ones in
  file order). Step B's findings can therefore name a reading by its id
  for the life of the job. Amendment of fix round 2: ids and the counter
  stay at most 2^31 − 1 (`MAX_READING_ID`); a file with a counter or an
  id above it is renumbered 1 to n in file order on load, and
  `set_evidence` refuses a given id above it and refuses rather than
  saturates when the counter would pass it. Amendment of fix round 3:
  the counter may stand one above the highest id (2^31), so a file
  `set_evidence` wrote is never renumbered; only a counter above 2^31 or
  an id above 2^31 − 1 is. A revert restores the
  evidence with its counter, so an id handed out in a reverted save can
  be handed out again; the job itself never holds it twice. Step B must
  decide whether findings kept beside the job need a counter that
  survives a revert.
  Amendment (check session, ADR-0011): step B does not need a counter
  that survives a revert. A finding stores the reading's id together
  with its kind, value and text, and the core resolves it on every read;
  a reading that got the id again after a revert differs from that
  snapshot and the finding shows as changed. The job never holds an id
  twice, which is all step A guarantees and all step B relies on.
- The rules of the drawing checks are core code; the drawn lines reach
  them through a trait (`roofcheck::DrawnLines`) that `tectora-mcp`
  implements with `tectora-drawing`. The core keeps no PDF dependency and
  the app reads no PDF in its own process.
- MCP tools: `set_evidence` (a write, with `summary`) and `check_roof` (a
  read). The app shows the same check in the results panel; there the two
  drawing checks answer `cannot_check`.
- Step 6 of the six-step order becomes: record evidence, run `check_roof`,
  resolve its warnings in at most two rounds, hand the rest to the user.
- The check works for jobs drawn by hand as well (it is a core operation).

**Step B (next change, decided here in outline so step A does not block
it):** a check session with a server-minted `check_id` passed as a tool
argument; a checker that only reads and calls `report_finding`; findings
kept beside the job (`.activity/<id>.check.json`), shown in the app as
marks on walls and objects that the user confirms or dismisses; AI writes
to the job refused while a check is open; `tectora_guide` split by role
and step; the role recorded in the actor of the live status and of the
check's own events and findings (ADR-0011: check events are not entries
of the change log); at most two fix rounds
by the builder, then the human. Findings refer to the design by the same
targets and codes as step A's items and to readings by their stable `id`,
so step B needs no further change of the job file format.

Unchanged: only the user accepts an AI's work (`accept_changes` stays user
only), and only a human decides what leaves draft.

Not chosen: sampling, MCP prompts and an in-app LLM, for the reasons under
options 2 and 3. Client subagent packs (option 1) may be added later on top
of the tools, after the check has been measured on `eval/drawings`.

## Consequences

- Positive: one check that every client and the app share, with stable
  codes that tests, the evaluation scorer and step B can build on; what the
  AI read, and what it was unsure about, is in the job in a structured form
  instead of free text; the roles need no client feature beyond tools.
- Negative / risks:
  - File format version 5: colleagues must update before they can open
    jobs saved by this release (ADR-0004).
  - An `ok` from the drawing checks is not a proof: the measure counts any
    drawn segment along a line (tile hatching), and its thresholds are
    starting values until measured on `eval/drawings`.
  - The readings are the builder's own claim. A builder can record values
    that equal its calculation; step A only shows them with sheet and
    position. The independent second reading is step B.
  - The server cannot verify that the builder and the checker are
    different agents; it enforces what each tool may do and records the
    actor.
  - Readings target parts and walls by index; inserting or deleting walls
    after recording can leave a reading on the wrong wall until the
    evidence is recorded again.
  - In the app the fit to the drawing is not measured in step A.
- Follow-ups: step B; calibrate the thresholds and tolerances on
  `eval/drawings`; evidence editing and confirm / dismiss of unsure marks
  in the app; decide whether to remap reading targets on structural edits;
  client subagent packs.

## Sources

- `target/work/roof-check/brief.md` and `plan.md` (owner request and
  approved order, 2026-12-05).
- `crates/tectora-mcp/src/guide.md`, "The six steps"; `ROADMAP.md`,
  section "AI", bullet "Review flow".
- `crates/tectora-mcp/src/worker.rs` (PDFs only in a capped child process);
  `crates/tectora-drawing/src/lib.rs` `PageContent::drawn_share`.
- ADR-0004 (format version), ADR-0006 / ADR-0007 (the AI review and its
  baseline), `docs/ui-mcp-parity.md`.
- MCP client support for tools, prompts and sampling as stated in the
  brief; to be re-checked against each client's documentation when step B
  is planned.
