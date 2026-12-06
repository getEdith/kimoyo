mod cli;
mod docs;
mod examples;
mod mcp;
mod output;
mod registry;
mod spec;
mod tools;

fn main() -> std::process::ExitCode {
    cli::main()
}
