//! The MCP server's tests, one file per subject, and what they share.

mod bounds;
mod check;
mod check_mode;
mod check_panel;
mod core_tools;
mod drawings;
mod editor_tools;
mod export_lock;
mod guide;
mod input;
mod material_names;
mod parity;
mod present;
mod relay;
mod session;
mod tool_coverage;
mod towers_and_arcs;

/// Tests that read or write the settings file (through
/// `TECTORA_CONFIG_DIR`) run one at a time, so one never sees the
/// other's half-written defaults.
pub(super) static SETTINGS_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());
