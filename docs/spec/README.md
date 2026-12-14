# Tectora specification

The single place that says what correct behaviour is. Code, tests, reviews
and audits are measured against these rules, not against what an agent finds
plausible. If two documents disagree, this folder wins; fix the other one.

| file | rules | covers |
| --- | --- | --- |
| [`roof.md`](roof.md) | `CORE`, `GEO`, `DEP` | the DACAD core port, geometry above it, Tectora's departures |
| [`app.md`](app.md) | `INP`, `DATA`, `PAR`, `UI` | untrusted input, job files, MCP parity, product rules |
| [`deviations.md`](deviations.md) | `DEV`, `OPEN` | accepted DACAD behaviour and known open items: never file these as findings |

## Which truth applies where

Read top down; the first line that applies decides.

| # | where | what is correct | who may change it |
| --- | --- | --- | --- |
| 1 | anywhere | an owner decision written in this folder (the newest dated one) | Jakub |
| 2 | inside `dcore/`, `modell/`, `coresol/` | DACAD's output, byte for byte, quirks included (`CORE` rules) | nobody; a changed DACAD fixture is Jakub's decision in the PR |
| 3 | everything above the port (`calc/`, `check/`, `engine/`, `openings`, quantities, results, editor, MCP, UI) | the `GEO`, `DEP`, `INP`, `DATA`, `PAR`, `UI` rules. DACAD's behaviour is evidence here, not authority: DACAD has bugs too | the rule's source |
| 4 | no rule applies | undefined. This is a **spec gap**, not a bug | Fable proposes the rule and decides (Jakub, 2026-12-13); it is written here with its date before any code changes |

A result DACAD gets wrong (for example a figure that depends on where the job
lies on the plan) is corrected in a layer above the port and marked with a
notice or warning. The port itself is never changed towards "better
geometry".

## Rule format

```markdown
### GEO-003 One pitch: area is the plan area over the cosine

Statement in one or two sentences, testable, with its tolerance.

- Status: enforced
- Source: closed form; `docs/core-verification.md`
- Oracle: `crates/tectora-core/tests/invariants.rs::one_pitch_area_is_plan_over_cos`
```

- **Status** is `enforced` (an oracle fails when the rule breaks), `partial`
  (an oracle exists but does not cover the whole statement; say what is
  missing), `unenforced` (no oracle yet: a listed gap in the tests) or
  `process` (a rule for people and agents that no test can check).
- **Source** is one of: a DACAD fixture or measured case, an owner decision
  with its date, an ADR, a closed form, or "Fable decision" with its date.
- **Oracle** is `path::test_name` (or a path for a whole suite or script).
  `scripts/check_spec.py`, part of `make check`, fails when an ID is
  duplicated, a field is missing, or an oracle names a file or test that
  does not exist.
- IDs are never reused or renumbered. A retired rule keeps its heading with
  `- Status: retired` and the rule that replaced it.

## How agents use it

- **Building** (`tectora-feature`): the plan lists the rule IDs the change
  touches. A behaviour change adds or edits its rule first, then the oracle
  that fails, then the code.
- **Reviewing and auditing** (`tectora-review`, `tectora-code-reviewer`,
  `tectora-bug-hunt`): every finding names the rule it breaks in a `Rule:`
  field. A behaviour that breaks no rule is filed as `Rule: gap` with the
  proposed rule text; it is a question for the spec, has no severity and is
  not fixed until the rule exists. A behaviour listed in `deviations.md` is
  not filed at all.
- **Verifying** (`tectora-finding-verifier`): a finding without a rule it
  really breaks is not confirmed.
- **Done** for an audit means: every oracle is green and no verified S1 or S2
  finding against a rule is open. Spec gaps are decided, not looped on.

## Changing the spec

A new or changed rule goes in the same PR as its oracle. Rules that change a
roof result, a DACAD fixture or a file format name Jakub's decision; other
rules name Fable's decision and its date. Lines in `memory/decisions.md`
stay the log of why; the rule here is what is in force.
