# ADR-0011: The check session is a server-minted handle with findings beside the job

- **Status:** Accepted by Jakub on 2026-12-08
- **Date:** 2026-12-05
- **Deciders:** Jakub Kodajek (to accept)

## Context

ADR-0010 chose roles enforced by the server through plain MCP tools and
built step A (the deterministic roof check, evidence in the job at format
5). It decided step B only in outline: a check session by handle, findings
beside the job, AI writes refused while a check is open, at most two fix
rounds, the guide split by role and step, and no further job-format
change. It left one point open: a revert restores an older
`next_reading_id`, so a reading id can be handed out again; findings kept
beside the job must not then point at the wrong reading.

Forces:

- The three clients (Claude Desktop, Codex, Antigravity) share only MCP
  tools. Codex subagents inherit the parent's MCP connection, so neither a
  connection nor a server entry can stand for a role. The MCP
  specification of 2026-07-28 removes protocol sessions in favour of
  handles passed as arguments.
- The change log (`.activity/<id>.jsonl`) is a list of job versions; the
  review rules of ADR-0007 and older Tectoras on a shared folder walk it.
- A rule that must survive a trimmed list keeps its own state (lesson
  2026-11-24); an id and its file are written under one lock (lesson
  2026-11-14); every library file is untrusted input.
- The known failure of verifier agents is to pass without testing.
- Only the user accepts an AI's work.

## Options considered

1. **Findings in the job file** (a new field, format 6). Pros: reverted,
   copied and bundled with the job by existing code. Cons: a second
   format bump right after format 5; a revert would also revert the
   user's decisions on findings; ADR-0010 promised none.
2. **Check events and findings as entries of the change log.** Pros: one
   history. Cons: entries without a job change run through the revert and
   baseline rules of ADR-0007, are trimmed at 50, and an older Tectora
   shows them as AI changes waiting for review.
3. **A sidecar `.activity/<id>.check.json` with explicit state**, findings
   pointing at the design by index or id plus a snapshot of what they
   pointed at. Pros: no format change, no change to the review rules,
   state survives any trim, a reused reading id is detected. Cons: the
   state does not travel with a copy or bundle; one more sidecar to list
   in delete, restore and the id check; a file that gates writes can lock
   a job if it is wrong.
4. **A counter beside the job that survives reverts** (reading ids never
   reused even across reverts). Cons: `set_evidence` would depend on a
   sidecar, the job alone would no longer decide its ids, and walls and
   objects, which have no ids, would still need another answer.

## Decision

We choose **option 3**.

- **The session.** `start_check(id)` writes an open check into
  `.activity/<id>.check.json` under the job's lock and returns a
  `check_id` and the checker's brief. `report_finding(check_id, …)` adds
  findings; `finish_check(check_id, …)` closes it; `cancel_check(id)`
  ends one the user says was abandoned (the refusal the builder gets
  says to wait or ask the user, never to cancel; another client than
  the check's own only once the check had no call for 5 minutes, see
  the amendment below); `get_check(id)` reads
  the state and never
  returns the handle. The `check_id` is a handle, not a secret: it names
  a session, it does not authenticate a caller.
- **The checker is read-only by construction.** While a check is open
  every job write by an actor that is not the user or Tectora itself is
  refused (`check_open`), in the store under the lock (the logged-write
  funnel, deletes, the job's attached drawings and their restore from
  the trash) and earlier in the MCP dispatch for every write tool that
  names the job, by whatever argument. The user is never refused.
- **Findings point at the design and carry what they pointed at.** A
  finding names a part, wall, object, reading id or sheet, and the core
  stores a snapshot (the wall's ends and definition, the object's
  position, the reading's kind, value and text, the sheet's file and
  page). On every read the core resolves it: `same`, `changed`, `gone`.
  A reading id handed out again after a revert differs from the snapshot
  and resolves to `changed`; nothing is remapped and no counter outlives
  a revert. The user's confirmation of an unsure reading is stored the
  same way.
- **Rounds.** The file holds the cycle's counters as explicit fields. A
  finished check with open findings opens a fix round; after two fix
  rounds a third check that still has findings hands the job over: AI
  writes and further checks are refused (`fix_rounds_used`) until the
  user accepts, reverts all or saves their own edit of the job (the user
  took it over); allowing another round comes with the app's check UI. A
  check that passes resets the cycle. A check that leaves nothing open
  but could not check the measurable items (the scale with a roof plan,
  the counts, the readings: `cannot_check`, or `finding` backed only by
  notes, or `readings` ok with no value re-read) is `incomplete`: it does
  not pass, uses no round and resolves nothing. A check refused a
  finding because the file is full, or because it reached the 50
  findings one check may report, cannot pass either; the first goes to
  the user, the second to a new check. A `note` is never an open finding.
  Cancelled and expired checks do not count.
- **Expiry and failure.** An open check 30 minutes after the last
  `report_finding` or `finish_check` call with its handle (a refused one
  counts; `get_check` only reads), 2 hours after its start, or stamped in
  the future, is closed as expired when next looked at; the brief says
  so. A damaged file or an unknown format reads as no check: the gate
  fails open. The writer keeps the reader's limits: every text has a
  limit in bytes as it stands in the file, so a file at every limit stays
  under the 2 MiB the reader takes, and a file the reader would refuse is
  never written (`check_file_limit`). An open finding is never trimmed;
  a report the file has no room for is refused. A file the system cannot
  read is never written over, and refuses every AI write and check tool
  (`io`), never the user.
- **The user's actions.** The user's edits are always saved and mark the
  check as made on a changed job, and a handed-over job becomes the
  user's; Accept resets the cycle; Revert all cancels an open check and
  archives the cycle's findings. The check file is metadata beside the
  job: the user's save, Accept and Revert all are done first and the
  check is updated after them as best effort; a check file that cannot
  be read or written never fails them, leaves the check as it was and
  is reported in the live status (`check_not_reset`) and by a lasting
  notice: a small marker beside the check file
  (`.activity/<id>.check.notice.json`, a list of `{act, at_ms}`: every
  lost act with its own time unless a later lost act covers it; untrusted
  input read with a size cap, known acts only and at most 8 entries, moved
  with the job), shown in the findings panel and in `get_check`'s
  `notice` (the lost act that resets the most). It is written best
  effort; when it cannot be written either, the fading live line is the
  only notice, which stays a known limitation. The next check write made
  for the user (save, Accept, Revert all, End check, an answer to a
  finding or unsure value, Allow another round) first applies the lost
  acts, oldest first, each only to the findings and checks that existed
  before it (never to anything found or started later), and only then
  clears the notice; a
  later Accept or Revert all covers a lost Accept or save, and Revert
  all every notice. End check is offered for any notice. A save without
  a notice still applies a lost Accept the review mark shows. Allow another round
  stops at the reader's limit of extra rounds, and the file keeps the
  check records its open findings need. Confirm and
  dismiss of a finding, confirming an unsure value and allowing another
  round are the user's only: they exist as app commands, not as MCP
  tools.
- **Against passing without testing.** `finish_check` is refused until
  every item of a fixed checklist has an answer with a note, the scale
  has two measured dimensions, the dormers, windows and chimneys are
  counted, every recorded reading has been re-read (the brief gives where
  it was read, not its value) and every earlier finding is answered; an
  earlier finding is resolved only with a note and only when its target
  or the job (its design, evidence or attached drawings) changed since it
  was found. The
  server compares these numbers itself and records the mismatches as
  findings.
- **The guide** stays one file with section markers; `tectora_guide`
  returns an index and the common rules without arguments and one part
  by `role`, `step` or `topic`; `topic: all` returns everything.
- **The role** is `<client> (check)` in the live status, the check's
  events and its findings. Check events are not entries of the change
  log; the app draws them between the history entries.
- The job file format stays 5. The check file has its own `format`; it
  is moved to the trash and back with the job and is not copied,
  bundled or sent in a bug report.

## Consequences

- Positive: the builder / checker flow works in any client that can call
  tools, with a fresh chat as the fresh context; the freeze, the rounds
  and the checklist are testable server rules; the user sees each
  finding on the wall or object it is about and answers it; unsure
  readings get the same treatment; no format bump, no change to the
  review rules of ADR-0007.
- Negative / risks:
  - The server still cannot tell whether two different agents hold the
    two roles; one chat can start a check on its own work. Only the
    workflow text (open a new chat) addresses it. ADR-0012 (Accepted)
    replaces the second chat with a checker subagent the builder starts
    itself, and records how each check was run (`mode`, `independent`).
  - A checker can type plausible notes and can read the builder's values
    with `get_project`; the checklist raises the cost of a careless pass,
    it does not prove an independent reading.
  - Check state does not travel with a copied or exported job.
  - An older Tectora's MCP server on a shared folder ignores the file
    and can write during a check.
  - An older Tectora's delete leaves the check file at the id (it knows
    no check files); the next job there must not inherit it. A check file
    reads as none when no job file is at the id, or when the job's log
    starts with a creation after every event of the file; the first
    write keeps it aside (amendment below). A job whose log does not
    start with its creation (a hand-placed file) still inherits it.
  - Targets by index are not remapped on structural edits; such a
    finding shows as `changed`.
  - `tectora_guide` without arguments no longer returns the whole guide;
    a client that stops there builds with less. To be measured on
    `eval/drawings`.
- Follow-ups: measure builder and checker on `eval/drawings`; client
  subagent packs on top of the tools (variant C); a check mark on the
  library cards; findings in bundles if colleagues ask for it; remapping
  of targets on structural edits.

## Amendment 2026-12-06 (merge review, fix-m1)

Decision Q6 ("any AI may cancel") let a builder end the checker's
working check and write, after which `get_check` still read the earlier
pass. Changed, the status stays Proposed:

- `cancel_check` from a client other than the one that started the
  check (the client is the actor name without the role suffix
  ` (check)`) is refused `check_open`, with a text saying to wait or ask
  the user, until the check had no check-tool call for
  `CANCEL_BY_OTHER_IDLE_MS` (5 minutes). The check's own client may
  cancel at once; the user's End check always works.
- A pass is not reported while a later check was cancelled or expired
  with a finding of severity error or warning (`state: none`,
  `next: check_again`); the user's Accept or Revert all clears such a
  doubted pass for good (`cleared_pass` in the check file, `state: none`
  as after a finished check with findings, fix-m2 NEW-3) instead of
  bringing it back by archiving the finding; nor once the job, its evidence or its drawings
  changed after it (fix-m1 BUG-2).
- A check file left by an older Tectora's delete is not the next job's
  (fix-m1 ARCH-001): it reads as no check when no job file is at the id
  or the job's log starts with a different creation than the one the
  file recorded at its first write (`job_created_ms`, fix-m2 NEW-1: no
  clock comparison, so a clock that was ahead never disowns a job's own
  check); a file without that record falls back to a creation after
  every event of the file. The first write keeps such a file aside like
  a damaged one.
- A damaged check file is never silently replaced (fix-m1 BUG-6): before
  the first write over it, it is kept as `<id>.check.damaged-<ts>.json`
  (at most 3, moved and deleted with the job) and the live status says
  so.
- The user's Undo of a Revert all restores what that Revert all set
  aside from one record per Revert all (at most 4, fix-m2 NEW-4; fix-m1
  kept one, so two Revert alls undone in turn lost the first one's
  findings). When an Undo cannot restore them while archived error or
  warning findings exist, the state reads `none` with `next:
  check_again`, never `passed`, until a check finishes or the user
  accepts or reverts all. The writer keeps 76 events (was 80) to leave
  room for the records in the size bound.
- Two chats of the same client app carry the same client name, so the
  client name alone does not separate a builder and a checker in one app
  (fix-m2 NEW-2): each MCP server process (one chat) makes a random
  session token, kept in the check it opens (`session`, optional in the
  check file, validated on read, dropped when the check closes and never
  shown by `get_check`, `get_review` or the live status). Only the same
  client with the same token cancels at once; another chat of the same
  app, or a check whose file recorded no token, waits the 5 minutes like
  any other client. The workflow text still asks the builder to cancel
  only on the user's word.

## Sources

- `target/work/check-session/brief.md` and `plan.md` (owner request of
  2026-12-05, design).
- ADR-0010 (step B in outline, the open point on reading ids), ADR-0007
  (the review baseline), ADR-0004 (format version).
- `crates/tectora-core/src/store/save.rs` (`log_and_write`),
  `store/baseline.rs`, `store/ids.rs` (`id_used`), `store/trash.rs`;
  `crates/tectora-mcp/src/protocol.rs` (`client_actor`), `tools/mod.rs`
  (`annotations`), `guide.md`.
- `memory/lessons-learned.md` entries of 2026-11-14 and 2026-11-24.
- MCP client support for tools, prompts and sampling as stated in the
  brief; to be re-checked against each client's documentation before
  this ADR is accepted.
