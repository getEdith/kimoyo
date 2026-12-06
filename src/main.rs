#![allow(
    dead_code,
    reason = "shared tool helpers are consumed by the tool modules as they land"
)]

mod cli;
mod docs;
mod mcp;
mod output;
mod registry;
mod spec;
mod tools;

fn main() -> std::process::ExitCode {
    cli::main()
}
