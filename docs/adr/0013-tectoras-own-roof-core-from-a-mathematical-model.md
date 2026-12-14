# ADR-0013: Tectora's own roof core, built from a mathematical model

- **Status:** Accepted (owner decision 2026-12-14); supersedes ADR-0003
- **Date:** 2026-12-14
- **Deciders:** Jakub Kodajek

## Context

ADR-0003 made a 1:1 port of DACAD's core the roof engine. The port is
byte-exact, and that is its limit: DACAD's own core stops on ordinary roofs
(209 of 2 000 fuzzed edits, `memory` 2026-11-14), gives roofs that differ
from geometry (`docs/spec/deviations.md`, DEV-001 to DEV-011) and depends on
where the building stands and how it is turned (DEV-010). None of this can
be repaired inside a faithful port, and each repair above it (the
departures of `DEP-003`) is a special case. Jakub, 2026-12-14: "the engine
was meant to be a port of DACAD, but there really are errors in it that are
hard to fix; it will be better to make our own that builds on it", in
whatever language is best.

Tectora had an own engine before (`sweep/`). It failed because it was tuned
case by case to DACAD's outputs instead of being built from a definition.

## Options considered

1. **Keep the port and add departures** - no new core; but every wrong roof
   needs its own detection and repair, and the pose dependence stays.
2. **CGAL's weighted straight skeleton (C++)** - a mature library; but the
   package is GPL ("License: GPL"), which a proprietary product cannot link
   without a commercial licence; it takes positive weights only ("with the
   restriction that all weights must be positive"), so gables, eave heights,
   breaks and half-hips would still be ours; and a C++ part means a sidecar
   binary per target ("a binary with the same name and a `-$TARGET_TRIPLE`
   suffix must exist") or an FFI build on macOS and Windows.
3. **An existing Rust crate** - `straight-skeleton` works on an `i16`
   lattice without weights; `geo-buffer` has no weights and says of the
   algorithm it implements "It has been shown that the algorithm presented
   in this paper is incorrect".
4. **An own kernel in Rust, built from a written model** - no dependency,
   called directly by the app, the CLI and the MCP server; the definition
   is ours to complete where the literature leaves it open; cost: we
   implement and prove it ourselves.

## Decision

Option 4. The roof is defined by the `MODEL` rules of `docs/spec/model.md`:
every wall is a line with a profile over height, the eave outline is the
outline moved out by the overhangs, and the roof is what that outline sweeps
as it rises. Eave heights, gables, pitch breaks and half-hips are profiles,
not special cases. The kernel is its own crate, `crates/tectora-roof`,
without dependencies and without access to `tectora-core`, so that nothing
of DACAD's arithmetic can leak into it. It works in float64 with one module
of predicates and named tolerances, resolves everything that happens at one
height as one event, and returns no roof that fails its own cover check.

DACAD stays in three roles: its line codes and its list export are kept as
conventions users depend on; the port stays byte-exact as the second
opinion; and its behaviour is evidence when a model rule is written.

The own core is switched on per class of roof, by a rule in the spec, once
the comparison with the port on the fixtures, the real jobs and generated
roofs shows every difference classified as DACAD's deviation (a `DEV`
entry), DACAD's convention (decided) or a defect of the own core (fixed).
Until then the port's result ships (`DEP-001`) and the own core runs only
where it is asked for (`tectora_core::own`, `TECTORA_ENGINE=own` in tests
and tools).

## Consequences

- Positive: one definition of a correct roof with oracles from geometry;
  figures independent of the pose; roofs DACAD's core refuses can be
  calculated; no licence or packaging burden.
- Negative / risks: two cores live side by side during the switch; results
  will differ from DACAD where DACAD deviates from geometry, and each such
  class needs a decision before it ships; the model does not yet cover
  everything the port does (`MODEL-015`).
- CGAL stays out of the product (GPL) and is used as a test oracle only:
  `scripts/cgal_oracle.sh` builds a small program against CGAL 6.2.1 on the
  developer's machine, and `crates/tectora-roof/tests/cgal_oracle.rs`
  compares the kernel with it (owner request 2026-12-14). Nothing of CGAL is
  linked into, bundled with or shipped beside Tectora.
- Follow-ups: the objects on a roof (chimneys, windows, openings, dormers),
  the join of several buildings as a union of solids, courtyards, the strip
  of a lower plane under a higher wall's overhang, and the switch rules per
  class; `sweep/` is removed once the own core covers its fallback role.

## Sources

- Owner decision 2026-12-14 (`memory/decisions.md`); `docs/spec/README.md`,
  "The own core".
- CGAL 2D Straight Skeleton, package reference (licence):
  <https://doc.cgal.org/6.0/Straight_skeleton_2/group__PkgStraightSkeleton2Ref.html>;
  CGAL blog, "Weighted Straight Skeletons and Straight Skeleton Extrusion":
  <https://www.cgal.org/2023/05/09/improved_straight_skeleton/>.
- `straight-skeleton` crate: <https://docs.rs/straight-skeleton>;
  `geo-buffer` crate: <https://docs.rs/geo-buffer>.
- Tauri 2, "Embedding External Binaries": <https://v2.tauri.app/develop/sidecar>.
- Biedl, Held, Huber, Kaaser, Palfrader, "Weighted straight skeletons in
  the plane": <https://pmc.ncbi.nlm.nih.gov/articles/PMC4235777/>.
- Eder, Held, Palfrader, "On Implementing Straight Skeletons: Challenges
  and Experiences": <https://core.ac.uk/download/326319667.pdf>.
