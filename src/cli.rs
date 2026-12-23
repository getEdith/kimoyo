use std::ffi::OsString;
use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::process::ExitCode;
use std::sync::{Arc, PoisonError};

use anyhow::{Context, Result, anyhow};
use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use clap_complete::Shell;
use serde_json::{Map, Value, json};

use crate::output::Output;
use crate::registry::{self, Alias, Category, Found, Tool};
use crate::spec::{self, Invalid, Kind, Param};
use crate::tools::image::profile;
use crate::{docs, host, mcp, serve, update};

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
        Kind::Bool if param.default == Some("true") => arg
            .action(ArgAction::Set)
            .num_args(0..=1)
            .require_equals(true)
            .default_missing_value("true")
            .value_parser(value_parser!(bool))
            .help(format!(
                "{} [default: true; pass --{}=false to turn it off]",
                param.help,
                param.flag_name()
            )),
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
        .subcommand(host::run_command())
        .subcommand(host::catalog_command())
        .subcommand(mcp::command())
        .subcommand(serve::command())
        .subcommand(crate::session::command())
        .subcommand(preview_command())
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
            Command::new(CHILD)
                .hide(true)
                .about(
                    "Run one tool with JSON arguments from standard input (used by the MCP server)",
                )
                .arg(Arg::new("tool").required(true)),
        )
        .subcommand(
            Command::new("docs")
                .hide(true)
                .about("Write the generated tool reference")
                .arg(Arg::new("out").required(true)),
        )
}

#[cfg(unix)]
fn preview_command() -> Command {
    crate::tools::media::preview::command()
}

#[cfg(not(unix))]
fn preview_command() -> Command {
    Command::new(PREVIEW).hide(true)
}

#[cfg(unix)]
fn preview_run(matches: &ArgMatches) -> Result<()> {
    crate::tools::media::preview::run(matches)
}

#[cfg(not(unix))]
fn preview_run(_matches: &ArgMatches) -> Result<()> {
    Err(crate::spec::unsupported(
        "timeline-preview needs macOS or Linux",
    ))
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
    let mut command = base().after_help(overview());
    for tool in registry::tools() {
        command = command.subcommand(tool_command(tool.name, tool, tool.summary, None));
        for alias in tool.aliases {
            command = command.subcommand(alias_command(tool, alias));
        }
    }
    command
}

const BUILTINS: [&str; 12] = [
    "list",
    "search",
    "describe",
    "run",
    "catalog",
    "mcp",
    "serve",
    "update",
    "docs",
    CHILD,
    PREVIEW,
    crate::session::NAME,
];

const PREVIEW: &str = "timeline-preview";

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
        Kind::Bool if param.default == Some("true") => {
            matches.get_one::<bool>(id).copied().map(Value::Bool)
        }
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

fn collect(found: &Found, matches: &ArgMatches, stdin: bool) -> Result<Map<String, Value>> {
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
        if stdin && !given && !io::stdin().is_terminal() {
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

pub static ISOLATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const CHILD: &str = "__call";

fn isolated_call(found: &Found, map: &Map<String, Value>) -> Result<Output> {
    use std::process::{Command as Process, Stdio};
    let started = std::time::Instant::now();
    let exe = std::env::current_exe().context("cannot find the kimoyo binary")?;
    let mut child = Process::new(exe)
        .arg(CHILD)
        .arg(found.alias.map_or(found.tool.name, |alias| alias.name))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot start a separate kimoyo process")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(serde_json::to_string(map)?.as_bytes())?;
    }
    let mut reader = child
        .stdout
        .take()
        .context("no output from the kimoyo process")?;
    let collector = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        drop(std::io::Read::read_to_end(&mut reader, &mut bytes));
        bytes
    });
    let watcher = crate::progress::Tracker::new(0, "");
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if watcher.cancelled() {
            drop(child.kill());
            drop(child.wait());
            return Err(anyhow::Error::new(crate::progress::Cancelled));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let bytes = collector
        .join()
        .map_err(|_| anyhow!("lost the output of the kimoyo process"))?;
    let reply: Value = serde_json::from_slice(&bytes).map_err(|_| {
        anyhow!(
            "`{}` crashed ({status}); the input or program may recurse without end or need more memory than allowed",
            found.tool.name
        )
    })?;
    if let Some(message) = reply.get("error").and_then(Value::as_str) {
        let message = message.to_owned();
        return Err(match reply.get("kind").and_then(Value::as_str) {
            Some("invalid") => anyhow::Error::new(Invalid(message)),
            Some("unsupported") => anyhow::Error::new(spec::Unsupported(message)),
            _ => anyhow!(message),
        });
    }
    let mut output = Output::with(
        reply["text"].as_str().unwrap_or_default().to_owned(),
        reply["data"].clone(),
    );
    output.files = reply["files"]
        .as_array()
        .map(|files| {
            files
                .iter()
                .filter_map(Value::as_str)
                .map(std::path::PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    if let Some(object) = output.data.as_object_mut() {
        drop(object.remove("elapsed_ms"));
    }
    output.finish(started.elapsed());
    Ok(output)
}

fn child_call(name: &str) -> Result<()> {
    let found = registry::find(name).ok_or_else(|| unknown(name))?;
    let mut text = String::new();
    io::Read::read_to_string(&mut io::stdin(), &mut text)?;
    let map: Map<String, Value> = serde_json::from_str(&text)?;
    let reply = match run_tool(&found, map) {
        Ok(output) => json!({
            "text": output.text,
            "data": output.data,
            "files": output.files.iter().map(|path| path.display().to_string()).collect::<Vec<_>>(),
        }),
        Err(error) => json!({
            "error": format!("{error:#}"),
            "kind": match spec::ErrorKind::of(&error) {
                spec::ErrorKind::Invalid => "invalid",
                spec::ErrorKind::Unsupported => "unsupported",
                _ => "failed",
            },
        }),
    };
    print(&serde_json::to_string(&reply)?)
}

pub fn invoke(tool: &str, args: &[OsString]) -> Result<Value> {
    let found = registry::find(tool).ok_or_else(|| unknown(tool))?;
    let argv: Vec<OsString> = [OsString::from("kimoyo"), OsString::from(tool)]
        .into_iter()
        .chain(args.iter().cloned())
        .collect();
    let matches = root_for(&argv)
        .try_get_matches_from(argv)
        .map_err(|error| anyhow::Error::new(Invalid(error.render().to_string())))?;
    let sub = matches
        .subcommand_matches(tool)
        .ok_or_else(|| unknown(tool))?;
    let map = collect(&found, sub, false)?;
    Ok(run_tool(&found, map)?.data)
}

pub fn call(tool: &str, map: Map<String, Value>) -> Result<Output> {
    let found = registry::find(tool).ok_or_else(|| unknown(tool))?;
    run_tool(&found, map)
}

pub fn run_tool(found: &Found, map: Map<String, Value>) -> Result<Output> {
    if found.tool.isolated && ISOLATE.load(std::sync::atomic::Ordering::Relaxed) {
        let mut checked = map.clone();
        found.apply_preset(&mut checked);
        drop(spec::validate_tool(
            found.tool.name,
            found.tool.params,
            checked,
        )?);
        return isolated_call(found, &map);
    }
    let started = std::time::Instant::now();
    let mut map = map;
    found.apply_preset(&mut map);
    let args = spec::validate_tool(found.tool.name, found.tool.params, map)?;
    let target = args.opt_path("output");
    if let Some(target) = target.as_ref().filter(|target| target.is_file()) {
        if !args.bool("overwrite") {
            return Err(anyhow::Error::new(Invalid(format!(
                "`output` {} already exists; pass `overwrite: true` to replace it, or choose another name",
                target.display()
            ))));
        }
    }
    let seen = profile::Notes::default();
    let noting = profile::noting(Some(Arc::clone(&seen)));
    let result = (found.tool.run)(&args);
    drop(noting);
    let mut output = result?;
    if let (true, Some(target)) = (found.tool.saves, target) {
        output = crate::output::save_result(&output, &target)?;
    }
    let mut notes = args.notes().to_vec();
    notes.append(&mut seen.lock().unwrap_or_else(PoisonError::into_inner));
    output.note(&notes);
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
    let (text, data) = registry::search(query, None).render(30);
    if json {
        return print_json(&data);
    }
    print(&text)
}

pub fn describe_value(found: &Found) -> Value {
    let tool = found.tool;
    let mut value = json!({
        "name": found.alias.map_or(tool.name, |alias| alias.name),
        "category": tool.category.slug(),
        "summary": found.alias.map_or(tool.summary, |alias| alias.summary),
        "writes_files": tool.writes,
        "input_schema": alias_schema(found),
        "result_fields": tool.result_fields(),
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
                    "output_includes".to_owned(),
                    Value::String(example.expect.to_owned()),
                ));
            }
            Some(item)
        })
        .collect();
    if let (false, Some(object)) = (examples.is_empty(), value.as_object_mut()) {
        drop(object.insert("examples".to_owned(), Value::Array(examples)));
    }
    if let (Some(_), Some(object)) = (found.alias, value.as_object_mut()) {
        drop(object.insert("alias_of".to_owned(), Value::String(tool.name.to_owned())));
        drop(object.insert("preset".to_owned(), Value::Object(found.preset_values())));
    }
    value
}

fn alias_schema(found: &Found) -> Value {
    let mut schema = spec::input_schema(found.tool.params);
    let preset = found.preset_values();
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        for (key, value) in preset {
            if let Some(property) = properties.get_mut(&key).and_then(Value::as_object_mut) {
                drop(property.insert("default".to_owned(), value));
            }
        }
    }
    schema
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
    let suggestions = registry::search(name, None).names(5);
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
        "catalog" => print(&serde_json::to_string(&host::catalog())?),
        "mcp" => mcp::run(sub, json),
        "serve" => serve::run(sub, json),
        crate::session::NAME => crate::session::run(),
        PREVIEW => preview_run(sub),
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
        CHILD => child_call(sub.get_one::<String>("tool").map_or("", String::as_str)),
        "docs" => docs::write(
            sub.get_one::<String>("out")
                .map_or("docs/tools", String::as_str),
        ),
        tool_name => {
            let found = registry::find(tool_name).ok_or_else(|| unknown(tool_name))?;
            let map = collect(&found, sub, true)?;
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
    if let Some(("run", sub)) = matches.subcommand() {
        return match host::run(sub) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                drop(writeln!(io::stderr().lock(), "error: {error:#}"));
                ExitCode::FAILURE
            }
        };
    }
    match dispatch(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let kind = spec::ErrorKind::of(&error);
            if matches.get_flag("json") {
                let report = json!({ "error": format!("{error:#}") });
                drop(print_json(&spec::describe_failure(&error, report)));
            } else {
                let mut stderr = io::stderr().lock();
                drop(writeln!(stderr, "error: {error:#}"));
            }
            ExitCode::from(kind.exit_code())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: Value) -> Result<Output> {
        let found = registry::find(name).unwrap();
        run_tool(&found, args.as_object().cloned().unwrap())
    }

    fn png(path: &std::path::Path) {
        image::RgbImage::from_pixel(40, 30, image::Rgb([200, 30, 30]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn folders_globs_and_single_strings_expand_to_files() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.txt", "b.txt", "c.md"] {
            std::fs::write(dir.path().join(name), name).unwrap();
        }
        let folder = call("file-hash", json!({ "input": dir.path() })).unwrap();
        assert_eq!(
            folder.data["files"].as_array().unwrap().len(),
            3,
            "{}",
            folder.data
        );
        let pattern = format!("{}/*.txt", dir.path().display());
        let globbed = call("file-hash", json!({ "input": pattern })).unwrap();
        assert_eq!(
            globbed.data["files"].as_array().unwrap().len(),
            2,
            "{}",
            globbed.data
        );
        let uri = url::Url::from_file_path(dir.path().join("c.md")).unwrap();
        let single = call("file-hash", json!({ "input": uri.as_str() })).unwrap();
        assert_eq!(
            single.data["files"].as_array().unwrap().len(),
            1,
            "{}",
            single.data
        );
        let missing = call("file-hash", json!({ "input": "nowhere/*.txt" })).unwrap_err();
        assert!(
            format!("{missing:#}").contains("no files match"),
            "{missing:#}"
        );
    }

    #[test]
    fn output_never_replaces_a_file_unless_asked() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.png");
        png(&photo);
        let before = std::fs::read(&photo).unwrap();
        let error = call(
            "image-resize",
            json!({ "input": photo, "width": 10, "output": photo }),
        )
        .unwrap_err();
        assert_eq!(spec::ErrorKind::of(&error), spec::ErrorKind::Invalid);
        assert!(format!("{error:#}").contains("overwrite"), "{error:#}");
        assert_eq!(std::fs::read(&photo).unwrap(), before);
        call(
            "image-resize",
            json!({ "input": photo, "width": 10, "output": photo, "overwrite": true }),
        )
        .unwrap();
        assert_eq!(image::image_dimensions(&photo).unwrap(), (10, 8));
    }

    #[test]
    fn output_names_follow_what_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.png");
        let other = dir.path().join("other.png");
        png(&photo);
        png(&other);
        let named = call(
            "image-resize",
            json!({ "input": photo, "width": 10, "output": dir.path().join("small") }),
        )
        .unwrap();
        assert_eq!(named.files, vec![dir.path().join("small.png")]);
        let error = call(
            "image-resize",
            json!({ "input": [photo, other], "width": 10, "output": dir.path().join("out/multi.png") }),
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("must be a folder"),
            "{error:#}"
        );
    }

    #[test]
    fn read_only_tools_can_save_their_result() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("note.txt");
        std::fs::write(&note, "hello").unwrap();
        let text = dir.path().join("hash.txt");
        let saved = call("file-hash", json!({ "input": note, "output": text })).unwrap();
        assert_eq!(saved.files, vec![text.clone()]);
        assert!(std::fs::read_to_string(&text).unwrap().contains("note.txt"));
        let data = dir.path().join("hash.json");
        call("file-hash", json!({ "input": note, "output": data })).unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(&data).unwrap()).unwrap();
        assert!(value.is_object());
    }

    #[test]
    fn every_built_in_command_skips_the_full_tree() {
        for command in base().get_subcommands() {
            let name = command.get_name();
            assert!(
                BUILTINS.contains(&name) || name == "completions",
                "`{name}` is missing from BUILTINS"
            );
        }
    }

    #[test]
    fn the_small_tree_parses_like_the_full_tree() {
        let args = |line: &str| -> Vec<OsString> { line.split(' ').map(OsString::from).collect() };
        for line in [
            "kimoyo kebab-case hello",
            "kimoyo --json uuid",
            "kimoyo jpg-to-png photo.jpg -o out.png",
            "kimoyo list pdf",
            "kimoyo __call uuid",
        ] {
            let small = root_for(&args(line))
                .try_get_matches_from(args(line))
                .unwrap();
            let full = root().try_get_matches_from(args(line)).unwrap();
            assert_eq!(small.subcommand_name(), full.subcommand_name(), "{line}");
            assert_eq!(small.get_flag("json"), full.get_flag("json"), "{line}");
        }
        assert!(
            root_for(&args("kimoyo kebab-case"))
                .find_subcommand("uuid")
                .is_none()
        );
    }

    #[test]
    fn command_tree_is_valid() {
        root().debug_assert();
    }
}
