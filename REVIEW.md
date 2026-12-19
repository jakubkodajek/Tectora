# REVIEW.md

Guidance for automated and human reviewers of Tectora changes. Read by the
`tectora-review` agents, the `code-review` plugin in CI, and people.

`docs/spec/` defines what is correct. A finding names the rule it breaks
(`Rule: GEO-008`); a behaviour that breaks no rule is filed as a spec gap
(`Rule: gap`, with the proposed rule), and a behaviour listed in
`docs/spec/deviations.md` is not filed.

## What to flag, in priority order

1. **Roof results.** Any result that breaks a `CORE`, `GEO` or `DEP` rule;
   any change in a roof, area, line length or line code that no rule,
   DACAD fixture or measured case backs; any edit of a fixture's expected
   output; any "tidying" of `dcore/`, `modell/` or `coresol/` arithmetic or
   ordering.
2. **Untrusted input.** Job files, bundles, settings and MCP calls reaching
   the core without id, size and coordinate-range checks; `unwrap`, slice
   indexing or unbounded loops on that data; ZIP path traversal; panics
   outside `model::guarded`.
3. **Data safety.** A save that can lose a job, its attachments or its
   history; a format change without a migration; newer files not refused.
4. **MCP parity.** A UI feature without its MCP tool; an MCP write without
   `summary`; a Tauri command missing from `examples/ui_bridge.rs`.
5. **Product rules.** DACAD, COIN or German DACAD terms in UI text; a string
   missing in one of cs, sk, en, de; colours outside the tokens in
   `app/src/app.css`; an un-awaited `window.confirm`; an API or path that
   works on only one of macOS and Windows.
6. **Tests.** Changed behaviour without a test that fails on the old code;
   tests deleted, ignored, loosened, or made non-deterministic.
7. **DACAD material.** Any `.DAD`, DACAD binary, DLL, help file, licence key
   or decompiled code in the diff.

## What not to flag

- Formatting (rustfmt owns it) and import order.
- Anything in `docs/spec/deviations.md`. A roof the core port calculates
  that is odd but byte-identical to DACAD's is not a core bug; a missing or
  false warning for it is a finding (`GEO-010`). A figure that looks wrong
  for the user but breaks no rule in force (`proposed` rules do not count)
  is a spec gap.
- Style preferences no linter enforces, and issues with no concrete failing
  input.

## Severity

| | means |
| --- | --- |
| S1 | roof result breaks a `CORE`, `GEO` or `DEP` rule, data loss, crash or hang, a job cannot open, a security hole an untrusted file or MCP input can reach. Blocks merge. |
| S2 | a feature broken with no workaround, MCP cannot do what the UI does, a user can easily do the wrong thing without noticing. Fix before merge. |
| S3 | broken with a workaround, wrong or missing translation, layout broken at a supported size, confusing flow. Can follow up. |
| S4 | cosmetic, naming, small inconsistency. Report at most three. |

Every finding needs its rule ID, `file:line`, a concrete failure (input, expected,
actual), evidence (command output, failing test, screenshot) and a fix
suggestion. The same scale is used in `tectora-test` and the review board.

## Rounds

The agent that wrote a change fixes every finding it is given, so a
finding without a concrete failure starts a fix round for nothing. Report
only what you can prove. When nothing at S1-S3 is left, say "No findings"
and stop. Do not raise again a finding the author answered with evidence,
and after the third round report only S1 and S2; a person decides the rest.
