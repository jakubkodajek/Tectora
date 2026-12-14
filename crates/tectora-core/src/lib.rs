//! Tectora core: roof project model, geometry and file formats.
//!
//! Everything here is pure and deterministic so the desktop app, the CLI
//! and the MCP server all share exactly the same behaviour.

pub mod applog;
pub mod assistants;
pub mod breakdown;
mod budget;
pub mod bugreport;
pub mod bundle;
pub mod calc;
pub mod check;
pub mod checksession;
pub mod commands;
pub mod coplanar;
pub mod coresol;
pub mod dcore;
pub mod diff;
pub mod dormer;
pub mod edit;
pub mod engine;
pub mod examples;
pub mod export;
pub mod flat;
pub mod geom;
pub mod library;
pub mod lineinfo;
mod material_split;
pub mod merge;
pub mod model;
pub mod modell;
pub mod nfc;
mod nfc_pairs;
mod nfc_singletons;
pub mod notices;
pub mod openings;
pub mod outbox;
pub mod own;
pub mod quantities;
pub mod report;
pub mod result;
pub mod roof;
pub mod roofcheck;
pub mod settings;
pub mod snapshot;
pub mod store;
mod straighten;
pub mod sweep;
pub mod tower;
pub mod walls;
pub mod wing_split;
pub mod work;

pub use model::{
    Chimney, Dormer, EdgeDef, HalfHip, JobInfo, JobStatus, PitchBreak, Project, RoofPart,
    RoofWindow,
};
