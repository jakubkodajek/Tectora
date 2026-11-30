//! Tectora's own roof engine, a weighted straight-skeleton sweep: used
//! where the core path fails for a reason of ours and, for a building
//! standing clear of the others, as the last departure after a DACAD
//! error (`.claude/rules/core.md`).
//!
//! * [`skeleton`]: one roof from its walls ([`generate`]);
//! * [`raised`]: the two generations of a part with raised walls combined;
//! * `gable_wall`: gables standing as walls above a lower roof;
//! * [`join`]: several buildings under one roof, joined like solids;
//! * [`producer`]: the sweep's roofs joined in the Modellverschnitt;
//! * `assemble`: the fallback's roofs of every part.

pub(crate) mod assemble;
pub(crate) mod gable_wall;
pub mod join;
pub mod producer;
pub mod raised;
pub mod skeleton;

pub use skeleton::generate;
