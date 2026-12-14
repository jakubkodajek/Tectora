---
paths:
  - "crates/tectora-core/src/**"
  - "crates/tectora-mcp/src/**"
  - "crates/tectora-cli/src/**"
---

# Rules for the roof core and its callers

- `docs/spec/roof.md` is the normative list (`CORE`, `GEO`, `DEP`); the
  lines below are how to work with the code. A behaviour change edits its
  rule and oracle first.

- `dcore/`, `modell/` and `coresol/` are faithful ports of DACAD: keep float32
  reads, DACAD's tolerances, evaluation order, list order and first-match
  rules. Do not tidy, reorder or "simplify" them; line codes hinge on
  knife-edge cases. Read `dcore/PORTING.md` before changing a stage.
- A rule change in the roof logic needs DACAD evidence (fixture, DACAD.HLP,
  a measured case) named in the commit or the PR.
- A roof the port calculates stays as DACAD gives it, even when it is
  geometrically odd; add a plausibility warning in `check/` instead. A
  figure that is wrong for the user is a question for the spec (`GEO-008`,
  proposed; `OPEN-007`): once decided it is a departure above the port,
  never a change in the port.
- Errors that DACAD also ends with are `engine::Failure::Dacad`; anything
  else is `Failure::Ours` and falls back to the sweep engine. Do not blur
  the two.
- A departure from DACAD exists only in `calc::generate_valid`: after a
  `Failure::Dacad` (or a centimetre step between two planes that are one) a
  building standing clear of the others is tried as `coplanar::merged`,
  `wing_split::split_roof`, then the sweep, without its objects. A result
  is used only when `check::sound` accepts it and it carries its notice
  (`MergedPlanes`, `WingJoined`, `NotCalculatedByCore`); otherwise DACAD's
  error stays. Never loosen `sound` to let a case through: an error is
  better than a wrong roof. A roof the core calculates is not replaced.
  Before them, `calc::departure::gables_lowered` recalculates a job whose failing
  buildings have gables above all their eaves with those gables at the
  highest eave (notice `GablesLowered`), then `calc::departure::dormers_left_out`
  drops dormers that each stop the core alone (warning
  `DormerNotCalculated`).
- Everything reachable from a job file, bundle, Tauri command or MCP call
  runs inside `model::guarded` after the limits check: no `unwrap`, slice
  indexing or unbounded loop on untrusted data.
- An editor operation lives in `edit/` and is called by both the Tauri
  command and the MCP tool; every MCP write takes a `summary`.
- A model change updates `docs/tectora.schema.json` (step 4 below).
- Expected values (`tests/fixtures/`, the schema) are never rewritten from
  the code they check without the rule and the reason: the bash hook wants
  `TECTORA_WRITE_REASON`, the branch wants an `Expected-values:` trailer.
- Format-version bump (ADR 0004: every model field raises it), in this
  order:
  1. raise `SCHEMA_VERSION` in `crates/tectora-core/src/model/mod.rs`;
  2. add the migration from the old version in `model/migrate.rs`, so older
     files open;
  3. record the new version's hash in `tests/fixtures/schema_versions.json`
     (the `schema` test prints it; the older entries stay);
  4. `TECTORA_WRITE_REASON='DATA-001 <why>' TECTORA_WRITE_SCHEMA=1 cargo test -p tectora-core --test schema`;
  5. `TECTORA_WRITE_REASON='DATA-001 <why>' TECTORA_WRITE_EDIT_CASES=1 cargo test -p tectora-core --test edit_parity`
     (the edit parity cases carry the version);
     the commit carries `Expected-values: DATA-001 <why>`
     (`scripts/check_expected.py`);
  6. check the new field against `check_limits` (`model/limits.rs`): only
     roof input is scanned; metadata gets limits on its counts and never
     refuses the roof for its values.
- `cargo fmt --all --check` stays clean; add no new `cargo clippy --workspace --all-targets` warnings (33 existed on 2026-11-07, most of them `neg_cmp_op_on_partial_ord` in `edit/calc.rs`).
