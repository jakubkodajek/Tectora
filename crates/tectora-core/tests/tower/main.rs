//! Towers and turrets on a roof (`tectora_core::tower`), one module per
//! subject. Checked against closed forms; towers have no DACAD counterpart
//! (ADR 0009). The first case, a church-like turret on the ridge of a hip
//! roof, comes from a real job's drawings (a shaft 4.36 m square with
//! rounded corners, a bell helm, an onion, a lantern, a small onion and a
//! spire); the others from the tower audits of 2026-11-28.

#[path = "../support/mod.rs"]
mod support;

mod area;
mod editing;
mod host_roof;
mod limits;
mod lines;
mod lists;
mod overhang;
mod shaft;
mod tiny_bulge;
