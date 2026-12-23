#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod api;
mod cli;
mod cpu;
mod docs;
mod examples;
mod host;
mod mcp;
mod output;
mod progress;
mod registry;
mod serve;
mod session;
mod spec;
mod tools;
mod update;

pub use anyhow::{Error, Result};
pub use api::*;

#[doc(hidden)]
pub fn cli_main() -> std::process::ExitCode {
    cli::main()
}
