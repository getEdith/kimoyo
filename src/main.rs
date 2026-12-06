mod cli;
mod docs;
mod examples;
mod mcp;
mod output;
mod progress;
mod registry;
mod spec;
mod tools;
mod update;

fn main() -> std::process::ExitCode {
    cli::main()
}
