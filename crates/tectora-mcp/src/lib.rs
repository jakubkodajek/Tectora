//! Model Context Protocol server for Tectora (stdio transport).
//!
//! AI clients (Claude, ChatGPT, Gemini, …) call these tools to create and
//! edit roof designs in the user's project library. Every write goes through
//! [`Store::save_as`](tectora_core::store::Store::save_as), so the open desktop app hot-reloads it and shows the
//! user what changed, with the agent's summary and an option to revert.
//!
//! Spec: <https://modelcontextprotocol.io/specification/2025-06-18>.

mod args;
mod guide;
mod present;
mod protocol;
pub mod reports;
mod server;
#[cfg(test)]
mod tests;
mod tools;
mod worker;

pub use present::{calc_error, calc_error_in, warning};
pub use protocol::{run_stdio, run_stdio_from_settings};
pub use server::Server;

pub const GUIDE: &str = include_str!("guide.md");

/// Serves MCP over stdin/stdout (one JSON-RPC message per line) until EOF.
/// Runs as a calculation or drawing worker when the environment says so
/// (see `worker`): answers its one call on stdin and returns true. A worker
/// opens the library it is told, so the entry points call this before they
/// open any library of their own (ARCH-001): an unusable default folder
/// must not break `--dir`.
pub fn run_worker_if_requested() -> bool {
    worker::run_if_worker()
}
