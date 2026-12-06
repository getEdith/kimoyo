use std::ffi::OsString;
use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};
use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use clap_complete::Shell;
use serde_json::{Map, Value, json};

use crate::output::Output;
use crate::registry::{self, Alias, Category, Found, Tool};
use crate::spec::{self, Invalid, Kind, Param};
use crate::{docs, mcp, update};

const ABOUT: &str = "Hundreds of file, image, PDF, audio, data and developer tools in one binary";

const FLAG_FORM: &str = "__flag";

fn flag_form(param: &Param) -> Arg {
    let named = Param {
        positional: false,
        ..*param
    };
    tool_arg(&named)
        .id(format!("{}{FLAG_FORM}", param.name))
        .hide(true)
        .conflicts_with(param.name)
}

fn tool_arg(param: &Param) -> Arg {
    let long = param.flag_name();
    let mut arg = Arg::new(param.name.to_owned())
        .help(param.help)
        .long_help(format!("{} [{}]", param.help, param.type_label()));
    arg = if param.positional {
        arg.value_name(param.name.to_uppercase())
    } else {
        arg.long(long).value_name(param.name.to_uppercase())
    };
    if param.name == "output" {
        arg = arg.short('o');
    }
    arg = match param.kind {
        Kind::Bool => arg.action(ArgAction::SetTrue),
        Kind::Int { .. } => arg
            .value_parser(value_parser!(i64))
            .allow_negative_numbers(true),
        Kind::Float { .. } => arg
            .value_parser(value_parser!(f64))
            .allow_negative_numbers(true),
        Kind::Choice(options) => {
            arg.value_parser(PossibleValuesParser::new(options.iter().copied()))
        }
        Kind::Files { .. } => arg.num_args(1..).action(ArgAction::Append),
        Kind::List { .. } => arg
            .num_args(1..)
            .action(ArgAction::Append)
            .allow_negative_numbers(true),
        Kind::File | Kind::Dir | Kind::Out => arg.value_hint(clap::ValueHint::AnyPath),
        Kind::Text { .. } | Kind::Json => arg.allow_hyphen_values(param.positional),
    };
    if let Some(default) = param.default.filter(|_| !matches!(param.kind, Kind::Bool)) {
        arg = arg.help(format!("{} [default: {default}]", param.help));
    }
    arg
}

fn tool_command(
    name: &'static str,
    tool: &Tool,
    summary: &'static str,
    alias_note: Option<String>,
) -> Command {
    let mut command = Command::new(name).about(summary);
    let mut after = String::new();
    if let Some(note) = alias_note {
        after.push_str(&note);
        after.push('\n');
    }
    for param in tool.params {
        command = command.arg(tool_arg(param));
        if param.positional {
            command = command.arg(flag_form(param));
        }
        if param.accepts_file() {
            command = command.arg(
                Arg::new(param.file_key())
                    .long(param.file_key().replace('_', "-"))
                    .value_name("PATH")
                    .help(format!("Read {} from this file", param.name))
                    .value_hint(clap::ValueHint::FilePath),
            );
        }
    }
    if tool
        .params
        .iter()
        .any(|param| param.accepts_file() && param.positional)
    {
        after.push_str("Text can also be piped on standard input.\n");
    }
    if !after.is_empty() {
        command = command.after_help(after);
    }
    command
}

fn base() -> Command {
    Command::new("kimoyo")
        .about(ABOUT)
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .help_template("{about-with-newline}\n{usage-heading} {usage}\n\n{all-args}{after-help}")
        .after_help(overview())
        .arg(
            Arg::new("json")
                .long("json")
                .global(true)
                .action(ArgAction::SetTrue)
                .help("Print the result as JSON"),
        )
        .subcommand(
            Command::new("list")
                .about("List tools, optionally in one category")
                .arg(
                    Arg::new("category").value_parser(PossibleValuesParser::new(Category::slugs())),
                ),
        )
        .subcommand(
            Command::new("search")
                .about("Find tools by keyword")
                .arg(Arg::new("query").num_args(1..).required(true)),
        )
        .subcommand(
            Command::new("describe")
                .about("Show a tool's parameters and JSON schema")
                .arg(Arg::new("tool").required(true)),
        )
        .subcommand(mcp::command())
        .subcommand(
            Command::new("completions")
                .about("Print a shell completion script")
                .arg(
                    Arg::new("shell")
                        .required(true)
                        .value_parser(value_parser!(Shell)),
                ),
        )
        .subcommand(update::command())
        .subcommand(
            Command::new("docs")
                .hide(true)
                .about("Write the generated tool reference")
                .arg(Arg::new("out").required(true)),
        )
}

fn alias_command(tool: &Tool, alias: &Alias) -> Command {
    let note = if alias.preset.is_empty() {
        format!("Same as `kimoyo {}`.", tool.name)
    } else {
        let preset: Vec<String> = alias
            .preset
            .iter()
            .map(|(key, value)| format!("--{} {value}", key.replace('_', "-")))
            .collect();
        format!("Same as `kimoyo {} {}`.", tool.name, preset.join(" "))
    };
    tool_command(alias.name, tool, alias.summary, Some(note)).hide(true)
}

fn root() -> Command {
    let mut command = base();
    for tool in registry::tools() {
        command = command.subcommand(tool_command(tool.name, tool, tool.summary, None));
        for alias in tool.aliases {
            command = command.subcommand(alias_command(tool, alias));
        }
    }
    command
}

const BUILTINS: [&str; 6] = ["list", "search", "describe", "mcp", "update", "docs"];

fn root_for(args: &[OsString]) -> Command {
    let mut words = args.iter().skip(1).map(|arg| arg.to_str());
    let Some(first) = words.find(|word| word.is_none_or(|word| !word.starts_with('-'))) else {
        let flags: Vec<Option<&str>> = args.iter().skip(1).map(|arg| arg.to_str()).collect();
        let version_only = flags
            .iter()
            .any(|flag| matches!(flag, Some("-V" | "--version")))
            && flags
                .iter()
                .all(|flag| matches!(flag, Some("-V" | "--version" | "--json")));
        return if version_only { base() } else { root() };
    };
    let Some(name) = first else {
        return root();
    };
    if BUILTINS.contains(&name) {
        return base();
    }
    match registry::find(name) {
        Some(Found { tool, alias: None }) if tool.name == name => {
            base().subcommand(tool_command(tool.name, tool, tool.summary, None))
        }
        Some(Found {
            tool,
            alias: Some(alias),
        }) if alias.name == name => base().subcommand(alias_command(tool, alias)),
        _ => root(),
    }
}

fn overview() -> String {
    let (tools, aliases) = registry::count_names();
    let mut text = format!("Tools ({tools}, plus {aliases} aliases):\n");
    for category in Category::ALL {
        let count = registry::tools()
            .iter()
            .filter(|tool| tool.category == category)
            .count();
        if count > 0 {
            text.push_str(&format!(
                "  {:<11} {:>3}  {}\n",
                category.slug(),
                count,
                category.label()
            ));
        }
    }
    text.push_str(
        "\nRun `kimoyo list <category>` to see tools, `kimoyo <tool> --help` for one tool,\n\
         `kimoyo mcp install` to connect your AI agents, and `kimoyo update` to update.",
    );
    text
}

fn value_of(param: &Param, matches: &ArgMatches, id: &str) -> Result<Option<Value>> {
    Ok(match param.kind {
        Kind::Bool => matches.get_flag(id).then_some(Value::Bool(true)),
        Kind::Int { .. } => matches.get_one::<i64>(id).map(|value| Value::from(*value)),
        Kind::Float { .. } => matches.get_one::<f64>(id).map(|value| Value::from(*value)),
        Kind::Files { .. } | Kind::List { .. } => matches
            .get_many::<String>(id)
            .map(|values| Value::Array(values.map(|value| Value::String(value.clone())).collect())),
        Kind::Json => match matches.get_one::<String>(id) {
            Some(raw) => Some(serde_json::from_str(raw).map_err(|error| {
                anyhow::Error::new(Invalid(format!("`{id}` is not valid JSON: {error}")))
            })?),
            None => None,
        },
        _ => matches
            .get_one::<String>(id)
            .map(|value| Value::String(value.clone())),
    })
}

fn collect(found: &Found, matches: &ArgMatches) -> Result<Map<String, Value>> {
    let mut map = Map::new();
    for param in found.tool.params {
        let id = param.name;
        let mut value = value_of(param, matches, id)?;
        if value.is_none() && param.positional {
            value = value_of(param, matches, &format!("{id}{FLAG_FORM}"))?;
        }
        if let Some(value) = value {
            drop(map.insert(id.to_owned(), value));
        }
        if param.accepts_file() {
            if let Some(path) = matches.get_one::<String>(&param.file_key()) {
                drop(map.insert(param.file_key(), Value::String(path.clone())));
            }
        }
    }
    if let Some(param) = found
        .tool
        .params
        .iter()
        .find(|param| param.accepts_file() && param.positional)
    {
        let given = map.contains_key(param.name) || map.contains_key(&param.file_key());
        if !given && !io::stdin().is_terminal() {
            let mut text = String::new();
            io::stdin()
                .read_to_string(&mut text)
                .context("failed to read standard input")?;
            if !text.is_empty() {
                drop(map.insert(param.name.to_owned(), Value::String(text)));
            }
        }
    }
    found.apply_preset(&mut map);
    Ok(map)
}

pub fn run_tool(found: &Found, map: Map<String, Value>) -> Result<Output> {
    let started = std::time::Instant::now();
    let mut map = map;
    found.apply_preset(&mut map);
    let args = spec::validate(found.tool.params, map)?;
    let mut output = (found.tool.run)(&args)?;
    output.finish(started.elapsed());
    Ok(output)
}

fn print(text: &str) -> Result<()> {
    let mut stdout = io::stdout().lock();
    let result = stdout
        .write_all(text.as_bytes())
        .and_then(|()| {
            if text.ends_with('\n') || text.is_empty() {
                Ok(())
            } else {
                stdout.write_all(b"\n")
            }
        })
        .and_then(|()| stdout.flush());
    match result {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other.context("failed to write to standard output"),
    }
}

fn print_json(value: &Value) -> Result<()> {
    print(&serde_json::to_string_pretty(value)?)
}

fn list(category: Option<Category>, json: bool) -> Result<()> {
    let tools: Vec<&Tool> = registry::tools()
        .iter()
        .filter(|tool| category.is_none_or(|wanted| wanted == tool.category))
        .collect();
    if json {
        let items: Vec<Value> = tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "category": tool.category.slug(),
                    "summary": tool.summary,
                    "aliases": tool.aliases.iter().map(|alias| alias.name).collect::<Vec<_>>(),
                })
            })
            .collect();
        return print_json(&Value::Array(items));
    }
    let width = tools.iter().map(|tool| tool.name.len()).max().unwrap_or(10);
    let mut text = String::new();
    let mut current = None;
    for tool in tools {
        if current != Some(tool.category) {
            if current.is_some() {
                text.push('\n');
            }
            text.push_str(&format!("{}\n", tool.category.label()));
            current = Some(tool.category);
        }
        text.push_str(&format!("  {:<width$}  {}\n", tool.name, tool.summary));
    }
    print(&text)
}

fn search(query: &str, json: bool) -> Result<()> {
    let hits = registry::search(query, None);
    if json {
        let items: Vec<Value> = hits
            .iter()
            .take(50)
            .map(|hit| {
                json!({
                    "name": hit.name,
                    "tool": hit.tool.name,
                    "category": hit.tool.category.slug(),
                    "summary": hit.summary,
                })
            })
            .collect();
        return print_json(&Value::Array(items));
    }
    if hits.is_empty() {
        return print(&format!("No tool matches \"{query}\". Try `kimoyo list`."));
    }
    let width = hits
        .iter()
        .take(30)
        .map(|hit| hit.name.len())
        .max()
        .unwrap_or(10);
    let mut text = String::new();
    for hit in hits.iter().take(30) {
        text.push_str(&format!("{:<width$}  {}\n", hit.name, hit.summary));
    }
    print(&text)
}

pub fn describe_value(found: &Found) -> Value {
    let tool = found.tool;
    let mut value = json!({
        "name": found.alias.map_or(tool.name, |alias| alias.name),
        "category": tool.category.slug(),
        "summary": found.alias.map_or(tool.summary, |alias| alias.summary),
        "writesFiles": tool.writes,
        "inputSchema": spec::input_schema(tool.params),
    });
    let examples: Vec<Value> = tool
        .examples
        .iter()
        .filter_map(|example| {
            let arguments = crate::examples::display_args(example).ok()?;
            let mut item = json!({
                "title": example.title,
                "arguments": arguments,
                "cli": crate::examples::cli(tool, example).ok()?,
            });
            if let (false, Some(object)) = (example.expect.is_empty(), item.as_object_mut()) {
                drop(object.insert(
                    "outputIncludes".to_owned(),
                    Value::String(example.expect.to_owned()),
                ));
            }
            Some(item)
        })
        .collect();
    if let (false, Some(object)) = (examples.is_empty(), value.as_object_mut()) {
        drop(object.insert("examples".to_owned(), Value::Array(examples)));
    }
    if let (Some(alias), Some(object)) = (found.alias, value.as_object_mut()) {
        drop(object.insert("aliasOf".to_owned(), Value::String(tool.name.to_owned())));
        let preset: Map<String, Value> = alias
            .preset
            .iter()
            .map(|(key, raw)| ((*key).to_owned(), Value::String((*raw).to_owned())))
            .collect();
        drop(object.insert("preset".to_owned(), Value::Object(preset)));
    }
    value
}

fn describe(name: &str, json: bool) -> Result<()> {
    let found = registry::find(name).ok_or_else(|| unknown(name))?;
    if json {
        return print_json(&describe_value(&found));
    }
    let tool = found.tool;
    let mut text = format!(
        "{} ({})\n{}\n",
        found.alias.map_or(tool.name, |alias| alias.name),
        tool.category.slug(),
        found.alias.map_or(tool.summary, |alias| alias.summary)
    );
    if let Some(alias) = found.alias {
        text.push_str(&format!("Alias of {}\n", tool.name));
        for (key, value) in alias.preset {
            text.push_str(&format!("  preset {key} = {value}\n"));
        }
    }
    text.push_str("\nParameters:\n");
    for param in tool.params {
        let required = if param.required {
            "required"
        } else {
            "optional"
        };
        let default = param
            .default
            .map(|value| format!(", default {value}"))
            .unwrap_or_default();
        text.push_str(&format!(
            "  {:<16} {} ({required}{default})\n  {:<16} {}\n",
            param.name,
            param.help,
            "",
            param.type_label()
        ));
    }
    print(&text)
}

fn unknown(name: &str) -> anyhow::Error {
    let hits = registry::search(name, None);
    let suggestions: Vec<&str> = hits.iter().take(5).map(|hit| hit.name).collect();
    if suggestions.is_empty() {
        anyhow::Error::new(Invalid(format!("no tool called `{name}`")))
    } else {
        anyhow::Error::new(Invalid(format!(
            "no tool called `{name}`; did you mean: {}",
            suggestions.join(", ")
        )))
    }
}

fn dispatch(matches: &ArgMatches) -> Result<()> {
    let json = matches.get_flag("json");
    let Some((name, sub)) = matches.subcommand() else {
        return Err(anyhow!("no command given"));
    };
    match name {
        "list" => list(
            sub.get_one::<String>("category")
                .and_then(|slug| Category::from_slug(slug)),
            json,
        ),
        "search" => {
            let words: Vec<String> = sub
                .get_many::<String>("query")
                .map(|values| values.cloned().collect())
                .unwrap_or_default();
            search(&words.join(" "), json)
        }
        "describe" => describe(
            sub.get_one::<String>("tool").map_or("", String::as_str),
            json,
        ),
        "mcp" => mcp::run(sub, json),
        "completions" => {
            let shell = sub
                .get_one::<Shell>("shell")
                .copied()
                .context("missing shell")?;
            let mut command = root();
            let mut buffer = Vec::new();
            clap_complete::generate(shell, &mut command, "kimoyo", &mut buffer);
            print(&String::from_utf8_lossy(&buffer))
        }
        "update" => update::run(sub, json),
        "docs" => docs::write(
            sub.get_one::<String>("out")
                .map_or("docs/tools", String::as_str),
        ),
        tool_name => {
            let found = registry::find(tool_name).ok_or_else(|| unknown(tool_name))?;
            let map = collect(&found, sub)?;
            let output = run_tool(&found, map)?;
            if json {
                print_json(&output.data)
            } else {
                print(&output.text)?;
                if output.files.is_empty() && io::stderr().is_terminal() {
                    let mut stderr = io::stderr().lock();
                    drop(writeln!(
                        stderr,
                        "\x1b[2mdone in {}\x1b[0m",
                        crate::output::elapsed(output.elapsed)
                    ));
                }
                Ok(())
            }
        }
    }
}

pub fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    let matches = match root_for(&args).try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error) => {
            let code = error.exit_code();
            drop(error.print());
            return ExitCode::from(u8::try_from(code).unwrap_or(2));
        }
    };
    match dispatch(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let invalid = error.downcast_ref::<Invalid>().is_some();
            if matches.get_flag("json") {
                drop(print_json(&json!({ "error": format!("{error:#}") })));
            } else {
                let mut stderr = io::stderr().lock();
                drop(writeln!(stderr, "error: {error:#}"));
            }
            ExitCode::from(if invalid { 2 } else { 1 })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_tree_is_valid() {
        root().debug_assert();
    }
}
