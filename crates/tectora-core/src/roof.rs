//! The result types under their former path: [`crate::result`] holds them
//! and [`crate::sweep`] the sweep engine. Callers in other crates and the
//! tests use `tectora_core::roof::*`.

pub use crate::result::*;
pub use crate::sweep::generate;
