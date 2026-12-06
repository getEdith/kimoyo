use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, anyhow};
use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde_json::{Map, Value, json};

use super::Selection;

const SERVER_NAME: &str = "kimoyo";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Agent {
    ClaudeCode,
    Codex,
    Cursor,
    VsCode,
    Windsurf,
    GeminiCli,
}

impl Agent {
    const ALL: [Self; 6] = [
        Self::ClaudeCode,
        Self::Codex,
        Self::Cursor,
        Self::VsCode,
        Self::Windsurf,
        Self::GeminiCli,
    ];

    const fn slug(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
            Self::VsCode => "vs-code",
            Self::Windsurf => "windsurf",
            Self::GeminiCli => "gemini-cli",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
            Self::VsCode => "VS Code",
            Self::Windsurf => "Windsurf",
            Self::GeminiCli => "Gemini CLI",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|agent| agent.slug() == slug)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Added,
    Updated,
    Unchanged,
    NotInstalled,
    Failed,
}

impl Outcome {
    const fn label(self) -> &'static str {
        match self {
            Self::Added => "connected",
            Self::Updated => "updated",
            Self::Unchanged => "already connected",
            Self::NotInstalled => "not installed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone)]
struct Connection {
    agent: Agent,
    outcome: Outcome,
    location: String,
    detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Launcher {
    command: String,
    args: Vec<String>,
}

pub fn command() -> Command {
    let agents: Vec<&'static str> = Agent::ALL.iter().map(|agent| agent.slug()).collect();
    Command::new("install")
        .about("Add `kimoyo mcp` to the AI agents installed on this machine")
        .arg(
            Arg::new("agent")
                .long("agent")
                .action(ArgAction::Append)
                .value_parser(PossibleValuesParser::new(agents))
                .help("Only connect these agents"),
        )
        .arg(
            Arg::new("print")
                .long("print")
                .action(ArgAction::SetTrue)
                .help("Print the configuration instead of writing it"),
        )
        .arg(super::tools_arg())
}

pub fn run(matches: &ArgMatches, json: bool) -> Result<()> {
    let selection = Selection::parse(matches.get_one::<String>("tools").map(String::as_str))?;
    let launcher = launcher(&selection)?;
    let named: Vec<Agent> = matches
        .get_many::<String>("agent")
        .map(|values| values.filter_map(|slug| Agent::from_slug(slug)).collect())
        .unwrap_or_default();
    if matches.get_flag("print") {
        let document =
            json!({ "mcpServers": { SERVER_NAME: json_entry(Agent::Cursor, &launcher) } });
        return emit(&serde_json::to_string_pretty(&document)?);
    }
    let home = home_dir().context("could not find the home directory")?;
    let agents = if named.is_empty() {
        Agent::ALL.to_vec()
    } else {
        named.clone()
    };
    let connections: Vec<Connection> = agents
        .iter()
        .map(|agent| connect_one(&home, &launcher, *agent, !named.is_empty()))
        .filter(|connection| !named.is_empty() || connection.outcome != Outcome::NotInstalled)
        .collect();
    if json {
        let items: Vec<Value> = connections
            .iter()
            .map(|connection| {
                json!({
                    "agent": connection.agent.slug(),
                    "outcome": connection.outcome.label(),
                    "location": connection.location,
                    "detail": connection.detail,
                })
            })
            .collect();
        emit(&serde_json::to_string_pretty(&Value::Array(items))?)?;
    } else {
        emit(&render(&connections))?;
    }
    if connections
        .iter()
        .any(|connection| connection.outcome == Outcome::Failed)
    {
        return Err(anyhow!("some agents could not be connected"));
    }
    Ok(())
}

fn emit(text: &str) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", text.trim_end()).context("failed to write to standard output")
}

fn connect_one(home: &Path, launcher: &Launcher, agent: Agent, named: bool) -> Connection {
    let result = match agent {
        Agent::ClaudeCode => claude_code(launcher, named),
        Agent::Codex => {
            let folder = home.join(".codex");
            (named || folder.is_dir() || on_path("codex").is_some()).then(|| {
                let path = folder.join("config.toml");
                (toml_file(&path, launcher), path.display().to_string())
            })
        }
        json_agent => json_location(home, json_agent)
            .filter(|(folder, _)| folder.is_dir() || named)
            .map(|(_, path)| {
                (
                    json_file(&path, json_agent, launcher),
                    path.display().to_string(),
                )
            }),
    };
    match result {
        None => Connection {
            agent,
            outcome: Outcome::NotInstalled,
            location: String::new(),
            detail: None,
        },
        Some((Ok(outcome), location)) => Connection {
            agent,
            outcome,
            location,
            detail: None,
        },
        Some((Err(error), location)) => Connection {
            agent,
            outcome: Outcome::Failed,
            location,
            detail: Some(format!("{error:#}")),
        },
    }
}

fn json_location(home: &Path, agent: Agent) -> Option<(PathBuf, PathBuf)> {
    let folder = match agent {
        Agent::Cursor => home.join(".cursor"),
        Agent::Windsurf => home.join(".codeium").join("windsurf"),
        Agent::GeminiCli => home.join(".gemini"),
        Agent::VsCode => vs_code_user(home)?,
        Agent::ClaudeCode | Agent::Codex => return None,
    };
    let file = match agent {
        Agent::Windsurf => "mcp_config.json",
        Agent::GeminiCli => "settings.json",
        _ => "mcp.json",
    };
    Some((folder.clone(), folder.join(file)))
}

fn vs_code_user(home: &Path) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return Some(
            home.join("Library")
                .join("Application Support")
                .join("Code")
                .join("User"),
        );
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA")
            .map(|path| PathBuf::from(path).join("Code").join("User"));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    Some(config.join("Code").join("User"))
}

fn json_entry(agent: Agent, launcher: &Launcher) -> Value {
    if agent == Agent::VsCode {
        json!({ "type": "stdio", "command": launcher.command, "args": launcher.args })
    } else {
        json!({ "command": launcher.command, "args": launcher.args })
    }
}

fn json_file(path: &Path, agent: Agent, launcher: &Launcher) -> Result<Outcome> {
    let mut document = match fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => {
            serde_json::from_str::<Value>(&text).with_context(|| {
                format!(
                    "{} is not plain JSON; add the `{SERVER_NAME}` server by hand",
                    path.display()
                )
            })?
        }
        _ => Value::Object(Map::new()),
    };
    let section = if agent == Agent::VsCode {
        "servers"
    } else {
        "mcpServers"
    };
    let root = document
        .as_object_mut()
        .with_context(|| format!("{} does not hold a JSON object", path.display()))?;
    let servers = root
        .entry(section)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .with_context(|| format!("`{section}` in {} is not an object", path.display()))?;
    let entry = json_entry(agent, launcher);
    let outcome = match servers.get(SERVER_NAME) {
        Some(existing) if *existing == entry => return Ok(Outcome::Unchanged),
        Some(_) => Outcome::Updated,
        None => Outcome::Added,
    };
    drop(servers.insert(SERVER_NAME.to_owned(), entry));
    write(path, &(serde_json::to_string_pretty(&document)? + "\n"))?;
    Ok(outcome)
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn toml_file(path: &Path, launcher: &Launcher) -> Result<Outcome> {
    let existing = fs::read_to_string(path).unwrap_or_default();
    let header = format!("[mcp_servers.{SERVER_NAME}]");
    let args: Vec<String> = launcher.args.iter().map(|arg| quoted(arg)).collect();
    let section = format!(
        "{header}\ncommand = {}\nargs = [{}]\n",
        quoted(&launcher.command),
        args.join(", ")
    );
    let lines: Vec<&str> = existing.lines().collect();
    let (text, outcome) = if let Some(start) = lines.iter().position(|line| line.trim() == header) {
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, line)| line.trim_start().starts_with('['))
            .map_or(lines.len(), |(index, _)| index);
        let current = lines.get(start..end).unwrap_or_default().join("\n");
        if current.trim_end() == section.trim_end() {
            return Ok(Outcome::Unchanged);
        }
        let mut text = lines.get(..start).unwrap_or_default().join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&section);
        let rest = lines.get(end..).unwrap_or_default().join("\n");
        if !rest.is_empty() {
            text.push('\n');
            text.push_str(&rest);
            text.push('\n');
        }
        (text, Outcome::Updated)
    } else {
        let mut text = existing.clone();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&section);
        (text, Outcome::Added)
    };
    write(path, &text)?;
    Ok(outcome)
}

fn claude_code(launcher: &Launcher, named: bool) -> Option<(Result<Outcome>, String)> {
    let Some(claude) = on_path("claude") else {
        return named.then(|| {
            (
                Err(anyhow!("the `claude` command is not on PATH")),
                "claude mcp (user scope)".to_owned(),
            )
        });
    };
    let location = "claude mcp (user scope)".to_owned();
    let run = |args: &[&str]| {
        std::process::Command::new(&claude)
            .args(args)
            .stdin(Stdio::null())
            .output()
    };
    let existing = run(&["mcp", "get", SERVER_NAME]).ok();
    let present = existing
        .as_ref()
        .is_some_and(|output| output.status.success());
    let wanted = format!("{} {}", launcher.command, launcher.args.join(" "));
    if present
        && existing
            .as_ref()
            .is_some_and(|output| String::from_utf8_lossy(&output.stdout).contains(wanted.trim()))
    {
        return Some((Ok(Outcome::Unchanged), location));
    }
    if present {
        drop(run(&["mcp", "remove", "--scope", "user", SERVER_NAME]));
    }
    let mut add = vec![
        "mcp",
        "add",
        "--scope",
        "user",
        SERVER_NAME,
        "--",
        &launcher.command,
    ];
    add.extend(launcher.args.iter().map(String::as_str));
    let result = run(&add)
        .context("failed to run claude")
        .and_then(|output| {
            if output.status.success() {
                Ok(if present {
                    Outcome::Updated
                } else {
                    Outcome::Added
                })
            } else {
                Err(anyhow!(
                    "claude mcp add failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ))
            }
        });
    Some((result, location))
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(path, text).with_context(|| format!("failed to write {}", path.display()))
}

fn launcher(selection: &Selection) -> Result<Launcher> {
    let running = std::env::current_exe().context("could not find the running kimoyo")?;
    let canonical = fs::canonicalize(&running).unwrap_or_else(|_| running.clone());
    let from_npm = canonical
        .components()
        .any(|part| part.as_os_str() == "node_modules");
    let on_path_matches = on_path("kimoyo")
        .is_some_and(|found| fs::canonicalize(found).is_ok_and(|found| found == canonical));
    let command = if from_npm {
        canonical.display().to_string()
    } else if on_path_matches {
        "kimoyo".to_owned()
    } else {
        running.display().to_string()
    };
    let mut args = vec!["mcp".to_owned()];
    if let Some(set) = selection.arg() {
        args.push("--tools".to_owned());
        args.push(set);
    }
    Ok(Launcher { command, args })
}

fn on_path(program: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![
            format!("{program}.exe"),
            format!("{program}.cmd"),
            program.to_owned(),
        ]
    } else {
        vec![program.to_owned()]
    };
    std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .flat_map(|directory| names.iter().map(move |name| directory.join(name)))
        .find(|candidate| candidate.is_file())
}

fn home_dir() -> Option<PathBuf> {
    ["HOME", "USERPROFILE"]
        .iter()
        .filter_map(std::env::var_os)
        .find(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn render(connections: &[Connection]) -> String {
    if connections.is_empty() {
        return "No supported AI agents were found. Run `kimoyo mcp install --print` for the configuration to add by hand.".to_owned();
    }
    let mut lines = Vec::new();
    for connection in connections {
        let line = format!(
            "{:<12} {:<17}",
            connection.agent.label(),
            connection.outcome.label()
        );
        lines.push(if connection.location.is_empty() {
            line.trim_end().to_owned()
        } else {
            format!("{line}  {}", connection.location)
        });
        if let Some(detail) = &connection.detail {
            lines.push(format!("             {detail}"));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher() -> Launcher {
        Launcher {
            command: "kimoyo".to_owned(),
            args: vec!["mcp".to_owned()],
        }
    }

    #[test]
    fn json_config_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp.json");
        fs::write(&path, r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
        assert_eq!(
            json_file(&path, Agent::Cursor, &launcher()).unwrap(),
            Outcome::Added
        );
        assert_eq!(
            json_file(&path, Agent::Cursor, &launcher()).unwrap(),
            Outcome::Unchanged
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("other") && text.contains("kimoyo"));
    }

    #[test]
    fn toml_config_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "model = \"x\"\n").unwrap();
        assert_eq!(toml_file(&path, &launcher()).unwrap(), Outcome::Added);
        assert_eq!(toml_file(&path, &launcher()).unwrap(), Outcome::Unchanged);
        assert!(fs::read_to_string(&path).unwrap().starts_with("model"));
    }
}
