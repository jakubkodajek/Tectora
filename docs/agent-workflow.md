# Agent workflow

How the AI agents in this repository divide work, hand it off and check each
other. Adopted from `jakubkodajek/dev_template` and fitted to Tectora: roof
logic is proven against DACAD, MCP parity is a rule, and the reviewers of
`tectora-review` do the review step.

## Principles

1. **Separation of duties.** Planning, testing, implementing, reviewing and
   verifying run in different subagents with fresh contexts; a reviewer that
   did not write the code is not biased toward it (Claude Code best
   practices, https://code.claude.com/docs/en/best-practices).
2. **Test first, by a different agent.** `tectora-test-engineer` writes
   failing tests; `tectora-implementer` may not edit them.
3. **DACAD is the oracle.** Roof logic is right when it equals DACAD's
   output on a fixture, not when it looks right (`AGENTS.md`, ADR-0003).
4. **Find, verify, rank.** Reviewers report in parallel; independent
   verifiers try to refute every serious finding before anyone fixes it (the
   structure of Anthropic's `code-review` plugin,
   https://github.com/anthropics/claude-plugins-official/tree/main/plugins/code-review).
5. **Bounded fix loop.** Fix, re-review, re-verify, at most 3 rounds, then a
   human decides (evaluator-optimizer pattern, Anthropic "Building effective
   agents", https://www.anthropic.com/engineering/building-effective-agents).
6. **Evidence, not claims.** Every report carries the commands and their
   output; `make check` is the gate.
7. **Deterministic guardrails.** What must never happen is blocked by deny
   rules, hooks, tests and CI, not only by prompts (see Guardrails below).
8. **State on disk.** Progress lives in `memory/` and git so a fresh session
   can resume (Anthropic, "Effective harnesses for long-running agents",
   https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents).

## Roles

| agent | writes to | model | purpose |
| --- | --- | --- | --- |
| `tectora-planner` | `target/work/`, `docs/adr/` | fable | layers touched, DACAD evidence, acceptance criteria, test plan, risks, size |
| `tectora-test-engineer` | tests and fixtures | opus | failing tests first; regression tests for confirmed bugs |
| `tectora-implementer` | `crates/`, `app/` | opus | make the tests pass across core, MCP, Tauri, ui_bridge, UI, i18n |
| `tectora-code-reviewer` | `target/review/`, `target/work/` | opus | one diff against `REVIEW.md`, all layers, one pass |
| `tectora-bug-hunter` | `target/work/` | opus | runs hostile inputs; keeps only reproduced failures |
| `tectora-math-reviewer`, `tectora-arch-reviewer` | `target/review/<run>/` | fable | read-only review of roof math, architecture and security |
| `tectora-ux-reviewer`, `tectora-ui-reviewer`, `tectora-test-reviewer`, `tectora-error-hunter` | `target/review/<run>/` | opus | read-only review by area (`tectora-review`) |
| `tectora-finding-verifier` | nothing (returns verdicts) | opus | tries to disprove findings through one lens, in batches by lens |
| `tectora-docs-keeper` | `memory/`, docs | opus | progress, decisions, lessons, feature status, README |

Models follow the owner's rule of 2026-12-13: Fable for architecture and
other important decisions and for orchestration (the `tectora-feature` and
`tectora-review` skills set `model: fable`), Opus for the rest. Change
`model:` per agent; `scripts/sync_agents.py` refuses a value that is not a
Claude Code alias or a `claude-*` id.

The "writes to" column is enforced for the planner, the bug hunter and
every reviewer: a `PreToolUse` hook in the agent's frontmatter
(`.claude/hooks/scratch-only.sh`) blocks `Edit` and `Write` outside those
folders. It does not see shell redirection, so `tectora-review` still runs
`git status` after a run.

## Pipeline (`tectora-feature`)

```mermaid
flowchart TD
    U[Request or features.json item] --> P[tectora-planner<br/>plan.md]
    P --> T[tectora-test-engineer<br/>failing tests]
    T --> I[tectora-implementer<br/>make check green]
    I --> R{review, scoped to the diff}
    R --> CR[tectora-code-reviewer]
    R --> BH[tectora-bug-hunter]
    R --> RV[tectora-review reviewers<br/>by area touched]
    CR & BH & RV --> V[tectora-finding-verifier<br/>lenses by severity]
    V -->|verified S1/S2, round < 3| F[regression test + fix]
    F --> R
    V -->|clean or round = 3| D[tectora-docs-keeper<br/>memory + docs]
    D --> PR[PR, human review and merge]
```

The pipeline has three sizes (`tectora-feature`, "Pick the size first"): a
small change is implemented directly and reviewed by `tectora-code-reviewer`
alone; a medium one gets the plan, the tests and a scoped review; only a
large one (format change, new roof rule, new flow) runs every step.

Other entry points: `tectora-review` (audit without building),
`tectora-bug-hunt` (break one area), `tectora-test` (test a change end to
end), `tectora-dacad-parity` (roof logic against DACAD), `tectora-handoff`
(end a session).

## Guardrails

The setup follows "Rethinking Claude Code best practices" (Hallie,
https://claude.dev/blog/rethinking-claude-code-best-practices/): an
instruction in `AGENTS.md` is still up to the model, so every rule that must
hold is also a deny rule, a hook, a test or a CI check. `AGENTS.md` keeps one
plain sentence per rule, with its reason, because project threads and auto
mode read it.

| rule | enforced by |
| --- | --- |
| no force push, hard reset, `git clean` / `restore` / `checkout --`, dropped stash, `--no-verify` | deny rules in `.claude/settings.json`; `guard-bash.sh` (`git restore` only with `--staged`) |
| only the owner merges, pushes tags and publishes | deny rules for the plain spellings; `guard-bash.sh` matches the rest (`gh api …/merge`, `auto_merge`, `--follow-tags`, `HEAD:refs/tags/…`, `gh release create`); branch protection |
| no reading or editing secrets | deny rules (`Read(.env)`, keys); `protect-files.sh` |
| lockfiles, schema and generated agent copies are not edited by hand | `protect-files.sh`; `sync_agents.py --check` in CI |
| DACAD material never enters git | `.gitignore`; `guard-bash.sh`, `protect-files.sh`; `scripts/guard_pr.py` in CI |
| tests are not weakened | `scripts/guard_pr.py` (label `human-approved:tests`; an `#[ignore = "needs <ENV_VAR> …"]` test for private DACAD material is allowed) |
| expected values change only with a rule and a reason | `scripts/check_expected.py` (`Expected-values:` trailer) |
| guardrails (settings, hooks, agents, CI, `Makefile`, the gate) change only with the owner | `scripts/guard_pr.py` (label `human-approved:guardrails`); `.github/CODEOWNERS` |
| work is not called done on a red gate | Stop hook `on-stop.sh` (cloud sessions); `build.yml`, `spec.yml`, `guard.yml` on every PR |
| reviewers and the planner write only scratch files | `scratch-only.sh` in their frontmatter |
| MCP parity, awaited `confirm`, `use:numeric`, no DACAD strings in the UI | tests: `parity.rs`, `dialogs.test.ts`, `numeric.test.ts`, `make sweeps` |
| untrusted input, platform parity, design and roof judgment | judgment: `REVIEW.md` and the reviewers |

A label counts only when the repository owner added it: `guard.yml` reads
the PR's label events, and `guard-bash.sh` refuses agents the commands that
set labels. CI runs the base branch's copy of `guard_pr.py`, so a PR cannot
loosen the guard that judges it; for a change of `guard.yml` itself only
code-owner review holds.
Project threads may not load the repository's deny rules and hooks, so the
CI checks are the layer that holds for every session; mark `check`,
`spec` and `guard` as required checks on `main` and require code-owner
review there (repository settings, owner only).

### The Stop hook

`.claude/hooks/on-stop.sh` runs when Claude is about to end its turn in a
cloud session (`CLAUDE_CODE_REMOTE=true`; locally only with
`TECTORA_STOP_CHECK=1`). It runs `scripts/check.sh --changed`, which picks
the parts of `make check` the branch's changes can break, skips the run when
nothing changed since the last pass (`target/check/passed`), and on a
failure exits 2 with the log's tail so Claude keeps working. After three
failed stops in a row it lets Claude stop, tells the person, and does not
run again until the files change. The hook time-out is ten minutes; a cold
container can need longer (a cold `make check` took about nine minutes), and
a hook that times out lets Claude stop unchecked, so CI stays the last word.

### Your own machine

These settings belong in `~/.claude/settings.json`, not in the repository,
because they differ per machine. Native Windows has no sandbox; on macOS
run `make check` once in a new session to see what the sandbox breaks:

```json
{
  "sandbox": {
    "enabled": true,
    "allowUnsandboxedCommands": false,
    "credentials": { "envVars": [{ "name": "TECTORA_REPORT_KEY", "mode": "deny" }] }
  },
  "permissions": { "deny": ["Read(~/.ssh/**)", "Read(~/.aws/**)"] }
}
```

Auto mode is the default permission mode; the allow rules in the
repository's settings are specific commands (tests, lint, build), so they
skip the classifier only for those. Run `/doctor prompt-audit` after a model
change, and `/permissions` in a new session after changing the deny list.

## Scratch folders

Both are under `target/`, which git ignores.

| folder | producer | consumer |
| --- | --- | --- |
| `target/work/<slug>/plan.md` | planner | everyone |
| `target/work/<slug>/attacks.md`, `repro/`, `findings-bugs.md` | bug hunter | verifiers, test engineer |
| `target/review/<run>/*.md`, `shots/`, `verify/`, `summary.md` | reviewers, verifiers (`board.md`) | implementer, human |

Anything worth keeping goes to `memory/` or `docs/` through the docs keeper.

## Handoff report

Every subagent ends with this; the orchestrator keeps only this, not the
transcript.

```markdown
### Handoff: <agent> - <slug>
- **Status:** done | blocked | needs-decision
- **Summary:** 1-3 sentences
- **Artifacts:** paths written
- **Evidence:** commands run + relevant output (trimmed)
- **Findings:** count by severity, or n/a
- **Open questions / next step:**
```

Severities are S1-S4 everywhere (`REVIEW.md`, `tectora-test`, `board.md`).

## Cross-tool mapping

| concept | Claude Code | OpenAI Codex | GitHub Copilot |
| --- | --- | --- | --- |
| project instructions | `CLAUDE.md` (imports `AGENTS.md`) | `AGENTS.md` | `AGENTS.md`, `.github/copilot-instructions.md` |
| subagents | `.claude/agents/*.md` (source) | `.codex/agents/*.toml` (generated) | `.github/agents/*.agent.md` (generated) |
| skills | `.claude/skills/*/SKILL.md` (source) | `.agents/skills/` (generated) | - |
| guardrails | `.claude/settings.json` hooks | sandbox and approval policy | repository rulesets |

Edit only the sources, then `python3 scripts/sync_agents.py`; CI fails when
the generated copies are stale. Claude-only frontmatter (`tools:`, `model:`,
`hooks:` of an agent; `model:`, `argument-hint:` and the like of a skill)
is not carried over, so Codex and Copilot rely on their own sandbox settings.

The sync also checks what Claude Code would not: it ignores a frontmatter
field it does not know without an error
(https://code.claude.com/docs/en/sub-agents), so the script refuses unknown
fields, unknown model and effort values, a skill description longer than
the 1,536 characters the skill listing keeps
(https://code.claude.com/docs/en/skills), and an agent or hook script that
a file names but that does not exist.

## Cost

Multi-agent runs use many more tokens than one chat; Anthropic measured
about 15x for their research system
(https://www.anthropic.com/engineering/multi-agent-research-system). Use
`tectora-feature` for real features; for a small fix implement it directly,
run `make check`, and launch `tectora-code-reviewer` on the diff. Verifiers
run one per lens over a batch of findings, not one per finding.
