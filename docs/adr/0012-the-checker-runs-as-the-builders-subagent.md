# ADR-0012: The checker runs as the builder's subagent, and a check records how it was run

- **Status:** Accepted by Jakub on 2026-12-08
- **Date:** 2026-12-08
- **Deciders:** Jakub Kodajek (to accept)

## Context

ADR-0011 built the check session over plain MCP tools and left the
independence of the checker to the workflow text: the builder told the user
to open a second chat. The owner did not want that (2026-12-08): one request
should build the roof and have another agent check it automatically. ADR-0011
already lists "client subagent packs on top of the tools" as a follow-up.

Forces:

- Three clients (Claude Desktop, Codex, Antigravity) have subagents with a
  fresh context, each with its own file format and folder; a plain chat may
  have none.
- A subagent uses the parent's MCP server, so the server sees one client name
  and, when the process is shared, one session token. It cannot tell a
  subagent from the chat that built the roof.
- A check by the chat that built the roof knows the values it should re-read
  blind; the user must see that.
- Tectora must never write over an agent file it did not write, on macOS and
  Windows alike.
- No job-file format change, no version bump; older check files still read.

## Options considered

1. **Keep the second chat** and only reword the texts. Pros: nothing to
   build. Cons: not what the owner asked for; two chats for every job.
2. **The server starts the checker itself** (MCP sampling, or an LLM call
   from Tectora). Pros: independence by construction. Cons: Tectora calls no
   LLM today (offline first); sampling is not supported alike in the three
   clients; ADR-0010 chose plain tools.
3. **The builder starts the checker as a subagent; where there is none the
   same chat checks; the check records how it was run.** Pros: one request,
   fresh context where the client has it, works in every client, no new
   protocol feature. Cons: the mode is declared by the caller, not proven;
   three file formats to follow.
4. As 3, with the three agent files **generated at build time** into the
   repository and checked by a test. Cons against rendering at run time:
   copies that can drift, a script to run, and nothing gained, because the
   files are written by the app anyway.

## Decision

We choose **option 3**, rendered at run time.

- **Orchestration.** The guide's check step tells the builder to start the
  subagent `tectora-roof-checker` (or a general subagent with a fresh
  context, never a fork of the conversation) with the job id and the user's
  language only, to wait for it, to read `get_check`, to fix and have the
  job checked again, at most three checks in one go; without subagents it
  checks in the same chat. A second chat stays possible.
- **The mode.** `start_check` takes an optional `mode`: `subagent`,
  `same_chat` or `other_chat`. It is kept with the check in the check file
  (optional field, format 1, read leniently). *Independent* means the
  checker did not have the builder's context (`subagent`, `other_chat`); it
  is what the caller declared, not something the server verified.
  `get_check` and `get_review` show it (`mode`, `independent`); the app
  shows a same-chat check as not independent in the findings panel and the
  history. A same-chat check may pass, with that qualifier.
- **Nothing else moves.** The freeze, the rounds, the expiry, the 5-minute
  cancel rule and every `finish_check` refusal and derived finding are the
  same for every mode. The builder may cancel, once and without the user's
  word, a check its own subagent left open after it ended.
- **Agent files.** One source in the core (a thin launcher; the checker's
  rules stay in the guide's brief that `start_check` returns) is rendered
  for Claude (`~/.claude/agents/tectora-roof-checker.md`), Codex
  (`<CODEX_HOME>/agents/tectora-roof-checker.toml`) and Antigravity
  (`~/.gemini/config/agents/tectora-roof-checker.md`, with
  `subagent: true`; no `tools` and no `mcpServers` in any of them, so the
  subagent inherits the session's MCP tools; whether Antigravity's
  subagent does is to be confirmed in the owner's manual run). The checker
  reads untrusted drawings, so each file takes away what its client lets
  an agent file take away: Claude's denies `Bash, PowerShell, Edit, Write,
  NotebookEdit, WebFetch, WebSearch, Agent` (`disallowedTools`, which
  removes tools from the inherited list; the MCP tools and Read stay),
  Codex's sets `[features] shell_tool = false`. Connect AI writes the
  file beside the MCP entry. Each file carries a marker with a hash of its
  own content: a file without it, or edited since, is the user's and is
  never written over. Connect AI shows the state: missing, installed, needs
  update, your own file.

## Consequences

- Positive: one request builds and checks; the check has a fresh context in
  the clients that have subagents; the user sees when it had none; the flow
  lives in the guide, so it works without any skill installed; no format
  change.
- Negative / risks:
  - The mode is honest by instruction. A builder can declare `subagent` and
    check itself; only the derived checks and the measurement stand against
    it.
  - A subagent shares the builder's model and its blind spots; it is fresher,
    not a second opinion of another kind.
  - Three clients' agent formats can change under us; a broken file falls
    back to a general subagent and then to the same-chat check.
  - Claude's agent file serves the Code tab; Cowork and the plain chat do
    not read it.
  - The checker reads customer drawings, which can carry text that tries to
    steer it. Only Claude's file limits its tools to what a checker needs
    (MCP and reading). Codex documents only `features.shell_tool` for a
    custom agent and no read-only sandbox, so a Codex checker keeps file
    edits and the web. Antigravity's `tools` is an allow list (default
    none), its docs give no deny list and do not say whether the parent's
    MCP servers are inherited, and a misspelled name may hang the subagent,
    so its file limits nothing. In both the limit is the instructions only.
  - Builder and subagent share the session token, so the builder can cancel
    the running check at once; a cancelled check never passes.
  - Up to three full checks per request cost time and tokens.
- Follow-ups: measure builder alone, builder with rules, builder with
  checker (subagent and same chat) on `eval/drawings`; the skills' own
  install; a plugin for Cowork; whether one MCP server process is one chat
  in each client (ADR-0011's token rule assumes it).

## Sources

- The owner's request of 2026-12-08 and the auto-check plan (working
  notes, not in the repository).
- ADR-0010, ADR-0011 and its amendment of 2026-12-06.
- Claude Code docs, "Create custom subagents"
  (https://code.claude.com/docs/en/sub-agents.md), "Skills"
  (https://code.claude.com/docs/en/skills.md) and the Desktop reference
  (https://code.claude.com/docs/en/desktop.md), read 2026-12-08.
- Codex: openai/codex at 44bad11, `codex-rs/agent-roles/src/`
  (`agent_role_config.rs`, `loader.rs`) and `codex-rs/core/src/agent/role.rs`,
  read 2026-12-08; its docs page
  (https://learn.chatgpt.com/docs/agent-configuration/subagents.md) as quoted
  in the brief, to be re-read before this ADR is accepted.
- Antigravity docs, "Custom subagents"
  (https://antigravity.google/docs/subagents.md) as quoted in the brief, to
  be re-read before this ADR is accepted.
- `crates/tectora-core/src/assistants.rs`, `checksession/`,
  `crates/tectora-mcp/src/tools/session.rs`, `guide.md`.
