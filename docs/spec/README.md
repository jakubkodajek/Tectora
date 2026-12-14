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
| 4 | no rule applies | undefined. This is a **spec gap**, not a bug | Fable proposes the rule and decides (owner decision 2026-12-14); a rule that changes a roof result, a DACAD fixture or the file format is Jakub's. It is written here with its date before any code changes |

The port is byte-exact **for a given input**. Which input Tectora feeds it
(the pose of the job, the walls as straightened, the buildings it is run
on) is decided above the port, by `DEP` rules. That is how a rule about a
whole job can hold without touching float32 parity.

Where DACAD's result is wrong for the user, the correction is a departure:
it lives in a layer above the port, is listed in `DEP-003` with the decision
behind it, and is marked with a notice or warning. Until such a rule is in
force the core's result stands (`DEP-001`). The port itself is never changed
towards "better geometry".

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
  missing in brackets), `unenforced` (no oracle yet: a listed gap in the
  tests), `process` (a rule for people and agents that no test can check),
  `proposed` (not in force: it waits for the decision its text names; no
  finding may cite it as broken) or `open` (an `OPEN` item, not a rule).
- **Source** is one of: a DACAD fixture or measured case, an owner decision
  with its date, an ADR, a closed form, or "Fable decision" with its date.
  It lies outside the code under test: a rule written back from what the
  implementation happens to do has no authority and is `proposed` at most.
  Expected values in a test come from the source too, never regenerated
  from the code they check without the rule ID and the reason in the PR.
- **Oracle** is `path::test_name` (or a path for a whole suite or script).
  `scripts/check_spec.py`, part of `make check`, fails when an ID is
  duplicated, a field is missing or repeated, an oracle names a file or a
  `#[test]` that does not exist, or a test that is `#[ignore]`d (an ignored
  test proves nothing; a test ignored for only some generators may back a
  `partial` rule).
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
  Each round logs three counts: rule violations confirmed, spec gaps
  queued, findings rejected. Falling counts are the sign of convergence.

## Changing the spec

A new or changed rule goes in the same PR as its oracle. Rules that change a
roof result, a DACAD fixture or a file format name Jakub's decision; other
rules name Fable's decision and its date. Lines in `memory/decisions.md`
stay the log of why; the rule here is what is in force.
