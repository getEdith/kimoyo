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
mod spec;
mod tools;
mod update;

fn main() -> std::process::ExitCode {
    cli::main()
}
