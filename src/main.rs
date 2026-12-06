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
