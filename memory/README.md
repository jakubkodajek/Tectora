# Project memory

Durable, version-controlled memory shared by Jakub and every AI agent. Agents
start each session with an empty context; this folder is how knowledge
survives between sessions, tools (Claude Code, Codex, Copilot) and people.

| File | What goes in | Who writes | Loaded |
| --- | --- | --- | --- |
| `project-context.md` | Product, users, constraints, glossary | Jakub; agents only on request | Every Claude session (imported by `CLAUDE.md`) |
| `lessons-learned.md` | Short imperative rules learned from mistakes | `tectora-docs-keeper`, humans | On demand: the implementer, test engineer, planner and code reviewer read it |
| `decisions.md` | One-line log of decisions, links to ADRs in `docs/adr/` | `tectora-docs-keeper`, `tectora-adr` | On demand |
| `progress.md` | Append-only session log and handoff notes | `tectora-docs-keeper`, `tectora-handoff` | Last entries at session start |
| `audit-rounds.md` | One line per audit round: rule violations, spec gaps, rejections | `tectora-review` (step 5) | Before starting another audit round |
| `features.json` | Backlog: done and next, with a `passes` flag | Jakub adds items; agents only flip `passes` | On demand |

## Rules

- Keep the always-loaded files short (under ~60 lines each) and limited to
  what the code does not show. Long instruction files reduce adherence
  (Claude Code docs, "How Claude remembers your project",
  https://code.claude.com/docs/en/memory), and the model reads stack and
  layout from the code itself (Hallie, "Rethinking Claude Code best
  practices", https://claude.dev/blog/rethinking-claude-code-best-practices/).
- A lesson that a test, hook, deny rule or CI check now enforces is marked
  `(enforced by <check>)` in `lessons-learned.md`: the check is what holds
  it, and the next reader can skip it.
- Facts that matter for part of the code go into `.claude/rules/` with
  `paths:` frontmatter; procedures go into skills.
- `features.json` is the only plan (ROADMAP.md was retired on 2026-12-13);
  the user-facing feature list lives in `README.md` and `README.cs.md`.
- `features.json` is JSON on purpose: Anthropic found models less likely to
  rewrite JSON inappropriately than Markdown task lists
  (https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents).
- Never store secrets, customer data or DACAD material here.
