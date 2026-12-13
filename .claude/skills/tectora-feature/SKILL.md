---
name: tectora-feature
description: >-
  Builds one Tectora feature with the full agent pipeline: plan, failing
  tests first, implementation across core / MCP / app / i18n, a scoped
  review by the tectora-review agents plus the bug hunter, independent
  verification, a bounded fix loop and a memory handoff. Use when the user
  asks to build, add or change a feature, or names an item from
  memory/features.json.
argument-hint: "[feature request or features.json id]"
model: fable
---

# tectora-feature

Task: $ARGUMENTS

You are the **orchestrator**. Keep your own context small: delegate the
heavy reading to subagents and keep only their handoff reports. Protocol,
roles and formats: `docs/agent-workflow.md`.

## Pick the size first

The pipeline costs many more tokens than one session (Anthropic measured
about 15x for multi-agent work,
https://www.anthropic.com/engineering/multi-agent-research-system), so use
as much of it as the change needs and say which size you chose:

| size | what it is | what runs |
| --- | --- | --- |
| small | one function or one layer, no new behaviour, no roof rule | implement it yourself with a failing test first, `make check`, then `tectora-code-reviewer` on the diff. Skip steps 1 to 6. |
| medium | two or three layers, no format change, no new roof rule | steps 1 to 3, then `tectora-code-reviewer` plus the one or two area reviewers the diff touches, step 5, one fix round |
| large | a format change, a new roof rule, a new flow, anything in `dcore/`, `modell/` or `coresol/` | every step below |

When unsure between two sizes, take the larger one for roof logic and the
file format, the smaller one for everything else.

## How to brief a subagent

A subagent starts with an empty context and sees only your prompt. Every
launch names: the slug and its folder, the goal in one sentence, the files
or the diff (`<base>...<head>`), the acceptance criteria by number, the
DACAD case or fixture names, what is already decided or ruled out, and the
report you want back. Hand over facts, not your conclusion: a reviewer told
what you expect tends to confirm it. Launch agents that do not depend on
each other in one message so they run in parallel.

To continue an agent's own work (a fix after review, a question about its
report), send it a message (`SendMessage` with its id) instead of launching
a new one: it keeps what it has read. Verifiers are the exception; they
always start fresh.

## 0. Set up

- Pick a kebab-case `<slug>`; `mkdir -p target/work/<slug>`.
- If the task is an item of `memory/features.json`, use its id; otherwise
  tell the user which item you would add (humans add items).
- Branch from the current default: `git switch -c feat/<slug>`, unless the
  session already has its working branch.
- Read the last entries of `memory/progress.md`.

## 1. Plan

Launch `tectora-planner` with the slug, the task text and pointers
(features.json id, DACAD case names the user mentioned). Read the plan.
If its open questions change the design, or roof logic has no DACAD
evidence yet, ask the user before going on.

## 2. Tests first

Launch `tectora-test-engineer` with the slug. Check that the report shows the
new tests failing for the right reason (the missing behaviour, not a compile
error or a wrong path), one test at least per acceptance criterion.

## 3. Implement

Launch `tectora-implementer` with the slug. Require the `make check` result
lines in its report, and check `git diff --stat` yourself: no test or
fixture changed by the implementer, nothing outside the plan.

## 4. Review (parallel, scoped to the diff)

In one message, launch:

- `tectora-code-reviewer` (always; the whole diff, all layers),
- `tectora-bug-hunter` (large changes, and any change that reads a file, a
  bundle or MCP input),
- the `tectora-review` reviewers whose area the diff touches, with the diff
  as scope and a run folder `target/review/<slug>-r<round>/` following
  `.claude/skills/tectora-review/board.md`:
  - roof logic, quantities, `edit/` → `tectora-math-reviewer`
  - crate boundaries, MCP, file format, bundles, Tauri, input handling →
    `tectora-arch-reviewer`
  - any Svelte or i18n change → `tectora-ui-reviewer` (and
    `tectora-ux-reviewer` for a new flow)
  - large changes → `tectora-test-reviewer` and `tectora-error-hunter`

## 5. Verify

Run the verification step of `tectora-review` (verifier lenses by severity)
over the board **and** `target/work/<slug>/findings-bugs.md`.

## 6. Fix loop (at most 3 rounds)

While verified S1 or S2 findings remain:
1. `tectora-test-engineer` writes a regression test per finding.
2. `tectora-implementer` fixes only the verified findings (message the
   same implementer; it knows the code it wrote).
3. Send the reviewers whose findings were fixed the fix delta
   (`<sha before>...<sha after>`) and ask them to check their findings and
   what the fix touched, then step 5 for anything new. A fix is a change
   like any other: it is reviewed too.

After round 3, stop and give the user the remaining findings.

## 7. Finish

- Run `make check` yourself (and `make sweeps` for UI changes) and show the
  result lines.
- For UI changes, a screenshot from the browser preview
  (`tectora-ui-preview`).
- Launch `tectora-docs-keeper` with the slug and all reports.
- Tell the user: what was built, the evidence, the remaining S3/S4 or
  unverified items, and a PR title. Open the PR when the user asked for one;
  never merge.
