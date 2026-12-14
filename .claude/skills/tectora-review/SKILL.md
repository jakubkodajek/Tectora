---
name: tectora-review
description: >-
  Runs a full, deep review of Tectora with six reviewer subagents that each
  start with clean context (UX, buttons and UI controls, roof calculations,
  architecture and security, tests, silent failures), share findings on one
  review board, cross-check each other, and have every serious finding
  independently verified before it reaches the user. Use when the user says
  "review the whole app", "deep review", "audit the project", "find bugs
  everywhere", "run the reviewers", or names one area: "UX review", "check
  all buttons", "check the calculations", "security review", "architecture
  review", "test gaps", "error handling". For one small diff, the
  tectora-code-reviewer agent alone is enough.
argument-hint: "[whole app | area | PR number | branch]"
model: fable
---

# tectora-review

Scope: $ARGUMENTS

You orchestrate; the reviewers do the reading. Keep their reports and the
board, not their transcripts. The design follows Anthropic's own review tooling
(https://github.com/anthropics/claude-plugins-official/tree/main/plugins):

- `code-review`: independent reviewers in parallel, only high-signal issues,
  then a separate subagent validates each issue and unvalidated ones are
  dropped.
- `pr-review-toolkit`: specialised agents (code-reviewer with a 0-100
  confidence score reported from 80, silent-failure-hunter, pr-test-analyzer,
  type-design-analyzer, …).
- `claude-security`: map the codebase first, account for every top-level
  directory, and have verifiers with different lenses try to refute each
  finding, defaulting to false positive.
- Anthropic Engineering, "How we built our multi-agent research system"
  (https://www.anthropic.com/engineering/multi-agent-research-system): give
  each subagent an objective, an output format, tool guidance and clear
  boundaries, and let it write its work to files and return a short
  reference.

## The agents (`.claude/agents/`)

| agent | area | board file |
| --- | --- | --- |
| `tectora-ux-reviewer` | whole-app user journeys, wording, flow | `ux.md` |
| `tectora-ui-reviewer` | every button and control, states, keyboard, i18n, contrast, layout, E2E | `ui.md` |
| `tectora-math-reviewer` | roof math, DACAD parity, quantities, breakdown, numerics | `math.md` |
| `tectora-arch-reviewer` | module boundaries, MCP parity, schema, security | `arch.md` |
| `tectora-test-reviewer` | behaviour no test would catch, weak tests | `test.md` |
| `tectora-error-hunter` | swallowed errors, panics, silent UI failures | `errors.md` |
| `tectora-code-reviewer` | one diff against `REVIEW.md`, all layers, one pass | `code.md` (or only its reply) |
| `tectora-finding-verifier` | tries to disprove findings through one lens | (returns verdicts) |

Models are set in each agent file: Fable for architecture and roof math,
Opus for the others (`docs/agent-workflow.md`, Roles). Do not override them
per launch unless the person asks.

They share nothing but the repository and the board in
`target/review/<run>/` (protocol: `board.md` next to this file). Each
reviewer writes only its own file and reads the others', so a hand-off
("@math: check this") reaches the right agent without the agents seeing each
other's context or yours.

## Effort

Scale to the ask and say which tier you chose:

| ask | reviewers | verification |
| --- | --- | --- |
| a small diff (one layer, no roof rule, no format change) | `tectora-code-reviewer` alone | REPRODUCE for S1 / S2 |
| a PR or a medium diff | `tectora-code-reviewer` plus the area reviewers the diff touches, scoped to the diff | step 4 |
| one area ("check the calculations") | that reviewer | step 4 |
| "whole app", "deep", before a release | all six area reviewers | step 4 |

A diff that touches `dcore/`, `modell/`, `coresol/`, `calc/`, quantities or
the file format always gets `tectora-math-reviewer` or
`tectora-arch-reviewer`, however small it is.

## Step 1: set up the run

```bash
RUN="$(date +%F)-$(git rev-parse --short HEAD)"
mkdir -p "target/review/$RUN"/{shots,tests,verify}
```

Note the branch and commit. For a diff, note the base too
(`git merge-base origin/main HEAD`) and save the file list
(`git diff --stat <base>...HEAD > target/review/$RUN/diff.txt`).

Write the round's contract to `target/review/$RUN/contract.md` before any
reviewer starts: the commit, the scope, the output of
`python3 scripts/check_spec.py --list` (the rules in force and which are
`partial`), and these three lines: a finding names the `docs/spec/` rule it
breaks; a behaviour no rule covers is a spec gap, queued and not fixed;
what `docs/spec/deviations.md` lists is not filed. Give every agent the
path. Reviewers attack the `partial` rules first: that is where the tests
are known to be thin.

If this area was reviewed before (`ls target/review/`, the audit folders the
person names, the "Blockers / open questions" of the last entries in
`memory/progress.md`), write `target/review/$RUN/known-open.md`: every
finding that is still open, was decided by the owner or was refuted, one
line each with its old ID (board.md, "Known and open"). Repeated audits
otherwise spend most of their verification on findings the person has
already seen.

If the browser preview is needed (UX, UI, error
hunter), start it once (`cd app && npm run preview` in the background) and
tell the agents it is running on http://localhost:1430, so they do not start
competing copies. Build once (`cargo build --workspace --exclude tectora-app`
in the cloud container) so the agents do not all wait on the first build.

## Edge cases are part of every run

`edge-cases.md` (next to this file) lists the bug classes users have hit:
typed values lost or applied to the wrong object, edits that do not
recalculate, a second building that changes or hides the first one's roof
(3D gables included), tools that look alike, core polygons the UI cannot
draw. Each reviewer runs the classes named for it, even when the scope is a
narrow diff, and every fix of a new user-reported bug adds its class and
guard test there. Say in `summary.md` which classes were run and passed.

## Step 2: round 1, in parallel

Launch the reviewers in one message with the Agent tool, `subagent_type` set
to the agent name (in a session that started before these files existed, use
`general-purpose` and tell it to follow `.claude/agents/<name>.md`). The
prompt carries facts, not conclusions, so each reads the code without your
bias:

> Review run folder: target/review/<RUN>. Commit <sha> on <branch>.
> Scope: <whole project | area | the diff <base>...<head>, file list in
> diff.txt, meant to do: <one sentence from the PR or the plan>>. The
> browser preview is running on http://localhost:1430 (or: not running;
> the workspace is built). Follow
> .claude/skills/tectora-review/board.md and run your classes in
> .claude/skills/tectora-review/edge-cases.md. Go deep: this is a full audit,
> not a skim. Do not modify the source tree.

## Step 3: round 2, cross-check

Only for a run with two or more area reviewers. When all are done, send each
reviewer one more message (SendMessage to the
same agent: it keeps its own context, still not yours):

> Round 2. Read all files in target/review/<RUN> again. Answer every note
> addressed to you, check findings of the others that touch your area, mark
> duplicates with "Also seen", and move anything below confidence 80 to
> "To check". Then finish as before.

Skip it if no file has notes for another reviewer.

## Step 4: verify

Every S1 and S2 finding (and any S3 the person will act on) is checked by
`tectora-finding-verifier` agents that get the finding text as written on
the board (never your opinion of it), the repository path, the commit and
one lens:

- S1: three lenses, REPRODUCE, REACHABILITY, IMPACT (security findings) or
  REPRODUCE, IMPACT, RULES (others).
- S2: two lenses, REPRODUCE and RULES.
- S3: one lens, REPRODUCE.

Launch one verifier **per lens**, in parallel, and give each the findings
that need its lens, at most eight per verifier (split a longer list). One
verifier per finding and lens is only worth it for a handful of findings:
a whole-app run with thirty findings would start about seventy agents,
and batches by lens gave the same verdicts in the audits of 2026-11
(five to eight verifiers per run).

A finding is **verified** when a majority says CONFIRMED. Its severity is the
lowest that a confirming verifier supports (verifiers can lower severity,
never raise it). Not verified → "To check" with the verifiers' reasons.
Save the verdicts in `target/review/<RUN>/verify/verdicts.md`.

## Step 5: merge

Write `target/review/<RUN>/summary.md`:

1. One table of verified findings, S1 first: ID, severity, confidence, one
   line, where, area, verifier votes. Merge duplicates under the first ID.
2. Cross-area chains (a wrong number in `math.md` that `ux.md` saw as a
   confusing result, a missing test in `test.md` for a bug in `errors.md`).
3. Coverage: what each reviewer examined and set aside, and what nobody
   could run here (native dialogs, installers, macOS / Windows).
4. "To check": unverified or low-confidence items in one line each, and
   what was skipped as known (`known-open.md`), as a count with the file.
5. Fix order: S1 first, each with the rule it breaks and the test that
   should prove the fix.
6. Spec gaps: every `GAP-…` item with its proposed rule, for a decision
   (Fable; Jakub where a roof result, a DACAD fixture or the file format
   changes). A gap is not fixed in this round; an accepted one becomes a
   rule in `docs/spec/` with its oracle first.
7. The round's three counts, appended as one line to
   `memory/audit-rounds.md` (date, run, commit): rule violations confirmed,
   spec gaps queued, findings rejected by the verifiers. Rounds converge
   when the first number falls; a round with only gaps and rejections is
   the sign to stop auditing and decide the gaps.

Do not fix anything in this skill. Report to the person: counts by severity,
the top findings, and the path to `summary.md`. Fixes go through the normal
workflows (`tectora-test` fix loop, `tectora-dacad-parity` for core changes),
each starting with a failing test.

## Keeping the agents honest

- Every finding needs evidence (board.md "Evidence rules").
- Agents are read-only on the source tree. Run `git status` after the run; if
  one edited a source file, revert it and say so.
- A finding that contradicts a project rule in `AGENTS.md` (for example
  "change the core to be geometrically exact") is rejected with the rule.
