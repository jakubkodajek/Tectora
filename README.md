# Tectora

A modern replacement for DACAD, the roof design software: draw the walls of a
building, define the roof on each wall as in DACAD and get the roof, its area
and its line lengths. The roof calculation is a 1:1 port of DACAD's own core,
checked against the files DACAD itself writes.

Desktop app for macOS and Windows (Tauri 2 + Svelte), UI in Czech, Slovak,
English and German.

## Layout

- `crates/tectora-core` — roof project model (`.tectora` JSON), DACAD's roof
  core (`dcore`) and multi-roof join (`modell`), dormers, chimneys, roof
  windows and openings, quantities by DACAD line code and by material, job
  library with change log and attached files, job bundles (`.tectorajob`),
  stored results, editor operations (`edit`) shared with the MCP server.
  The project file format is described by
  [docs/tectora.schema.json](docs/tectora.schema.json).
- `crates/tectora-mcp` — MCP server for AI clients (Claude, Gemini, …); see
  [docs/ai-integration.md](docs/ai-integration.md).
- `crates/tectora-drawing` — reads technical drawings (PDF) for the AI
  drawing-to-roof flow: page info, rendered crops, vector lines and
  measurements; used by the MCP drawing tools.
- `crates/tectora-relay` — HTTP client for the bug-report relay (Apps Script, see [docs/bug-reports.md](docs/bug-reports.md)).
- `crates/tectora-cli` — the `tectora` binary (`info`, `calc`, `mcp`, `schema`, `export-job`, `import-job`).
- `app/` — the desktop app: job library, DACAD-style editor (plan + 3D and
  front / back / side / top views, roof definition bar, standard roofs and
  regular polygons, dormers, chimneys, roof windows, openings, calculation
  helpers, round roofs, flat roofs, hand-drawn roof lines and faces, roof
  materials, move / rotate / mirror / copy of parts) and live review of AI
  changes. A "Report a bug" button builds a ZIP for the owner; reports
  are queued and sent through the owner's relay (ADR-0008).
- `tests/fixtures` — DACAD's own results the core is checked against.
- `integrations/` — the bug-report relay script (`report-relay`, tested in
  `report-relay/test`) and the drawing-to-roof skill for AI clients.
- `eval/drawings` — drawing-to-roof evaluation: labels in `data/`, scripts in `tools/`.
- `scripts/` — agent-file sync, hook tests, the i18n and contrast sweeps
  (`make sweeps`), the UI screenshot matrix and the NFC table generators.

## Build and test

```bash
cargo test --workspace
cargo run -p tectora-cli -- calc path/to/design.tectora --summary
cd app && npm ci && npm test && npx tauri dev
```

DACAD example files are third-party data and are not committed to this repository.

## Working with AI coding agents

`AGENTS.md` holds the instructions every coding agent follows (Claude Code
reads it through `CLAUDE.md`; Codex and Copilot read it directly).
`make check` is the gate. The agent pipeline (planner, test engineer,
implementer, bug hunter, reviewers, verifier, docs keeper) is described in
[docs/agent-workflow.md](docs/agent-workflow.md), the system map in
[docs/architecture.md](docs/architecture.md), decisions in `docs/adr/`, and
the project memory agents keep between sessions in `memory/`.
