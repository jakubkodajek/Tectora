//! Tectora's own roof kernel.
//!
//! The roof of a closed wall outline, each wall with its overhang and its
//! profile (eave height, pitch, pitch breaks, gable, half-hip), computed
//! from the mathematical model in `docs/spec/model.md` and from nothing
//! else: no DACAD arithmetic, no tolerances tuned to another program's
//! output (ADR-0013).
//!
//! - [`predicates`]: every geometric decision and its tolerance.
//! - [`profile`]: a wall's offset over height.
//! - [`kernel`]: the wavefront sweep.
//! - [`roof()`]: eave outline, sweep, faces, lines and the self-check.
//! - [`join`]: several buildings as one roof.
//! - [`work`]: the bound on the work of a calculation, counted for the
//!   caller.

pub mod faces;
pub mod join;
pub mod kernel;
mod overlap;
pub mod predicates;
pub mod profile;
mod roof;
pub mod work;

pub use join::{
    Block, BlockKind, Building, Dormer, Joined, JoinedLine, Joiner, Piece, Taken, WindowCut, join,
    join_all, join_with,
};
pub use predicates::V2;
pub use profile::{Knot, Profile};
pub use roof::{Face, Line, LineKind, Roof, RoofError, Upright, Wall, roof};
