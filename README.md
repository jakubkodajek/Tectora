<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/tectora-logo-dark.svg">
    <img src="docs/assets/tectora-logo-light.svg" alt="Tectora" width="360">
  </picture>
</p>

<p align="center">
  Roof design and calculation for roofers, on macOS and Windows.
</p>

<p align="center">
  English · <a href="README.cs.md">Čeština</a>
</p>

---

Tectora calculates a roof from the outline of a building. You draw the walls,
set the roof on each wall (eave or gable, pitch, eave height, overhang) and
Tectora builds the roof faces, their areas and the lengths of every ridge,
hip, valley, eave and verge. The results go straight into an offer.

It was built for TERRAN, a roofing company, and is used there to price roofs.

## Features

**Roof editor**
- Walls drawn in the plan or typed as coordinates and lengths; rectangles,
  regular polygons, arcs and rounded corners.
- Standard roofs (gable, hip, half-hip, shed, pyramid) in one step.
- Per-wall roof settings: eave or gable, pitch, eave height, overhang,
  half-hip, pitch breaks, priority, material.
- Dormers of seven kinds, chimneys, roof windows, roof openings, towers and
  turrets.
- Several buildings in one job, joined into one roof.
- Calculation helpers for pitch, eave height and overhang.
- Plan and 3D view; move, rotate, mirror and copy parts; drag objects
  directly in the plan or in 3D.

**Results and export**
- Area per face and per pitch, line lengths by type, quantities by material.
- A step-by-step breakdown of how each figure was calculated.
- Export of the plan drawing with dimensions, areas and pitches (PDF, SVG),
  and a text list for spreadsheets.
- Plausibility warnings for roofs that are probably entered wrong.

**Job library**
- Every roof is a job with customer, address, status (draft, offer,
  ordered, done), attached drawings and a change history.
- The figures an offer was made with are stored with the job.
- Jobs are plain `.tectora` files in a folder and can be moved between
  computers as `.tectorajob` bundles.

**AI assistance**
- A built-in [MCP](https://modelcontextprotocol.io) server lets an AI client
  (Claude Desktop, Codex, Antigravity) do everything the editor does,
  including reading dimensions from PDF drawings.
- The open app reloads every change the AI saves, highlights it and offers
  Accept or Revert, so a colleague only reviews the roof.
- A second AI session can check the finished roof against the drawings
  before it reaches the colleague.

**General**
- User interface in Czech, Slovak, English and German; light and dark theme.
- Works offline. The app updates itself when a new version is published.

## Installation

Download the installer for your system from
[Releases](https://github.com/jakubkodajek/Tectora/releases/latest):

| System | File |
| --- | --- |
| macOS (Apple silicon and Intel) | `Tectora_universal.dmg` |
| Windows (64-bit) | `Tectora_x64-setup.exe` |

Jobs are kept in `Documents/Tectora`. To use another folder, set the
`TECTORA_PROJECTS_DIR` environment variable.

## Connecting an AI client

Open **Connect AI** in the app. It lists the supported AI apps installed on
the computer and connects each one with a single click. After restarting
the AI app, it can open, build and check jobs in your library while you
watch in Tectora.

The server can also be started by hand: `Tectora mcp` (the installed app)
or `tectora mcp --dir <folder>` (the command-line tool).
See [docs/ai-integration.md](docs/ai-integration.md) for the tools and the
review flow.

## Development

Requirements: Rust 1.97 (pinned in `rust-toolchain.toml`), Node.js 22, and
the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for
your system.

```sh
make setup      # install UI dependencies
make dev        # run the desktop app
make check      # formatting, lints, all tests and the UI build (the CI gate)
make preview    # the UI in a browser on the real core, http://localhost:1430
```

Command-line tool:

```sh
cargo run -p tectora-cli -- calc path/to/job.tectora --summary
cargo run -p tectora-cli -- mcp --dir path/to/library
```

### Repository layout

| Path | Contents |
| --- | --- |
| `crates/tectora-core` | Roof model, roof engine, calculation, quantities, exports, job library, editor operations |
| `crates/tectora-mcp` | MCP server for AI clients |
| `crates/tectora-drawing` | Reader for PDF drawings behind the MCP drawing tools |
| `crates/tectora-relay` | Client for sending bug reports |
| `crates/tectora-cli` | The `tectora` command-line tool |
| `app/` | Desktop app: Tauri 2 shell (`src-tauri`), Svelte 5 UI (`src`), end-to-end tests (`e2e`) |
| `tests/fixtures` | Reference results the roof engine is checked against |
| `eval/drawings` | Evaluation of AI drawing-to-roof builds against real offers |
| `integrations/` | Skills for AI clients and the bug-report relay script |
| `docs/` | Architecture, file format schema, decisions (`adr/`), release process |

All roof logic lives in `tectora-core`. The app, the CLI and the MCP server
call the same operations, so they always report the same numbers.

### Further reading

- [Architecture](docs/architecture.md): components, calculation pipeline,
  data flow.
- [Core verification](docs/core-verification.md): how the roof engine is
  tested.
- [Architecture decisions](docs/adr/).
- [Releasing](docs/releasing.md): versioning, signed installers, updates.
- [Contributing](CONTRIBUTING.md): workflow, rules and AI coding agents.

## Status

Tectora is in active use at TERRAN. Job files carry a format version and
older files are migrated when they are opened.

## License

Proprietary. Copyright (c) 2026 Jakub Kodajek, all rights reserved; see
[LICENSE](LICENSE). Use is licensed by separate agreement.
