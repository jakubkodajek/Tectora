# ADR-0014: The own core becomes the shipping engine, the port its fallback and second opinion

- **Status:** Proposed (drafted by the planner 2026-12-17; only Jakub accepts)
- **Date:** 2026-12-17
- **Deciders:** Jakub Kodajek

## Context
ADR-0013 built Tectora's own roof core and said it "is switched on per class
of roof, by a rule in the spec", once every difference from the port is
classified (`MODEL-016`). It does not say where the engine is chosen, what a
roof the own core refuses (`MODEL-015`) gets, what happens to stored results,
or how the switch is taken back. On 2026-12-17 the own core calculates every
captured reference roof (2,044) with no unexplained difference and none
refused, and the owner asked for the switch. Offers get made with the new
figures, so the way it is done is hard to reverse.

## Options considered
1. **One engine choice in `calc`, port default, a user-only setting for the
   trial, then the default flipped in a release** - one seam, each step
   revertible, no format change; two machines can differ during the trial.
2. **A per-job field** - deterministic per job; costs a format version,
   older builds refuse the files, a transition aid becomes format.
3. **A compile-time switch only** - simplest; no trial in an installed build.
4. **Class by class in code** - a job mixes cores by rules no user sees.

## Decision
Option 1. `calc::Engine::{Port, Own}` is resolved in one place; with `Own` a
job the own core refuses or stops on is calculated by the port path as
today and says so in a localized notice. The class rule is one spec rule
(`DEP-006`): the own core's roof ships wherever it gives one. The setting is
the user's only (an AI reads it, never writes it) and is removed one release
after the default flips. No file-format change: a stored result names its
core in `engine_version` as build metadata (`+own`). Stored results follow
the owner decision of 2026-11-21 unchanged. The port is not run beside the
own core in the app; the second opinion stays in tests and in
`tectora calc --engine`. The default flips only after the gates of the
switch plan (`own-core-switch`: coverage, speed, consumers, warnings,
work bound, both-engine suites), recorded with their outputs in the PR
that flips it.

## Consequences
- Positive: one seam and one rule; older files and older builds unaffected;
  roofs the port stops on are calculated.
- Negative / risks: figures of existing jobs change in the classes
  `MODEL-016` lists; two cores stay in the shipping path until `MODEL-015`
  is empty; `DEP-001` to `DEP-003` and the "standard calculation" texts are
  reworded.
- Follow-ups: remove the setting; decide when the port leaves the shipping
  path; `sweep/` removal (ADR-0013).

## Sources
- ADR-0013; `docs/spec/model.md` (`MODEL-015`, `MODEL-016`, `MODEL-017`);
  `docs/spec/roof.md` (`DEP-001` to `DEP-003`, `DEP-006` proposed);
  `MODEL-024` (proposed); owner decisions 2026-11-21,
  2026-12-14, 2026-12-17 (`memory/decisions.md`).
