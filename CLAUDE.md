# CLAUDE.md

@AGENTS.md
@memory/project-context.md

## Claude Code

- Workflows are skills (`tectora-feature`, `tectora-review`, `tectora-test`,
  `tectora-bug-hunt`, `tectora-dacad-parity`, `tectora-ui-preview`,
  `tectora-handoff`, …); roles are agents in `.claude/agents/`. A subagent
  starts with an empty context, so pass it the slug, the files, the
  acceptance criteria and the case names.
- Models: Fable orchestrates (the `tectora-feature` and `tectora-review`
  skills) and plans, and reviews architecture and roof math; Opus does the
  rest. Each agent file pins its model, so do not override it per launch.
- `.claude/settings.json` denies what cannot be undone (force push, hard
  reset, merge, tag push, publish, reading secrets) and its hooks block
  edits of secrets, lockfiles, generated files and DACAD material. If a rule
  blocks you, ask the person instead of working around it.
- In a cloud session the Stop hook runs `scripts/check.sh --changed` before
  you finish and sends you back on a failure (three tries).
