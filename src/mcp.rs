use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead as _, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde_json::{Map, Value, json};

use crate::cli::{describe_value, run_tool};
use crate::progress;
use crate::registry::{self, Category, Found, Tool};
use crate::spec::{self, Invalid};

mod install;

const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const SEARCH: &str = "search_tools";
const DESCRIBE: &str = "describe_tool";
const RUN: &str = "run_tool";

pub fn command() -> Command {
    Command::new("mcp")
        .about("Serve the tools to an AI agent over the Model Context Protocol (stdio)")
        .arg(tools_arg())
        .subcommand(install::command())
}

fn tools_arg() -> Arg {
    Arg::new("tools")
        .long("tools")
        .value_name("SET")
        .action(ArgAction::Set)
        .help(
            "Which tools to expose: `compact` (default: search_tools, describe_tool and run_tool), \
             `all`, or a comma list of categories and tool names",
        )
}

pub fn run(matches: &ArgMatches, json: bool) -> Result<()> {
    if let Some(("install", sub)) = matches.subcommand() {
        return install::run(sub, json);
    }
    let selection = Selection::parse(matches.get_one::<String>("tools").map(String::as_str))?;
    serve(selection)
}

#[derive(Debug, Clone)]
pub enum Selection {
    Compact,
    Direct(Vec<&'static Tool>),
}

impl Selection {
    pub fn parse(raw: Option<&str>) -> Result<Self> {
        let raw = raw.unwrap_or("compact").trim();
        if raw.is_empty() || raw == "compact" {
            return Ok(Self::Compact);
        }
        if raw == "all" {
            return Ok(Self::Direct(
                registry::tools()
                    .iter()
                    .filter(|tool| tool.for_agents())
                    .collect(),
            ));
        }
        let mut chosen: Vec<&'static Tool> = Vec::new();
        let mut seen = HashSet::new();
        for part in raw
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            let matched: Vec<&'static Tool> = if let Some(category) = Category::from_slug(part) {
                registry::tools()
                    .iter()
                    .filter(|tool| tool.category == category && tool.for_agents())
                    .collect()
            } else if let Some(found) = registry::find(part).filter(|found| found.tool.for_agents())
            {
                vec![found.tool]
            } else {
                return Err(anyhow::Error::new(Invalid(format!(
                    "`{part}` is not a category ({}) or a tool name",
                    Category::slugs().join(", ")
                ))));
            };
            for tool in matched {
                if seen.insert(tool.name) {
                    chosen.push(tool);
                }
            }
        }
        Ok(Self::Direct(chosen))
    }

    pub fn arg(&self) -> Option<String> {
        match self {
            Self::Compact => None,
            Self::Direct(tools) if tools.len() == registry::tools().len() => Some("all".to_owned()),
            Self::Direct(tools) => Some(
                tools
                    .iter()
                    .map(|tool| tool.name)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
        }
    }
}

fn instructions() -> String {
    let (tools, aliases) = registry::count_names();
    let mut text = format!(
        "Kimoyo runs {tools} local tools (plus {aliases} aliases) for images, PDFs, audio, video containers, \
         CSV and JSON, text, encoding, hashing, keys, colors, QR codes, calculators and more. Everything runs \
         offline on this machine; nothing is uploaded. Paths are relative to the folder the agent started in. \
         Tools that write files take an optional `output` path and report every file they wrote. \
         Arguments are validated strictly against each tool's JSON schema: unknown keys, wrong types, \
         out-of-range numbers and over-long strings are rejected with a message that says how to fix them. \
         Any long text argument can instead be read from a file by passing `<name>_file`.\nCategories: "
    );
    let parts: Vec<String> = Category::ALL
        .iter()
        .map(|category| {
            let count = registry::tools()
                .iter()
                .filter(|tool| tool.category == *category)
                .count();
            format!("{} ({count})", category.slug())
        })
        .collect();
    text.push_str(&parts.join(", "));
    text
}

fn compact_tools() -> Vec<Value> {
    vec![
        json!({
            "name": SEARCH,
            "title": "Search Kimoyo tools",
            "description": "Find Kimoyo tools by keywords (for example \"resize image\", \"merge pdf\", \"csv to json\", \"trim audio\") and/or category. Returns tool names with one-line summaries. Call describe_tool next for the exact arguments.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "maxLength": 200, "description": "Keywords. Leave empty to list a whole category." },
                    "category": { "type": "string", "enum": Category::slugs(), "description": "Only search this category" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 25, "description": "Maximum number of results" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        }),
        json!({
            "name": DESCRIBE,
            "title": "Describe a Kimoyo tool",
            "description": "Return a Kimoyo tool's summary, whether it writes files, and the strict JSON schema of its arguments.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "minLength": 1, "maxLength": 64, "description": "Tool name from search_tools, such as image-resize" }
                },
                "required": ["name"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        }),
        json!({
            "name": RUN,
            "title": "Run a Kimoyo tool",
            "description": "Run a Kimoyo tool with arguments that match the schema from describe_tool. Returns the tool's text result plus structured JSON, including the paths of any files written.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "minLength": 1, "maxLength": 64, "description": "Tool name, such as pdf-merge" },
                    "arguments": { "type": "object", "description": "Arguments for the tool, exactly as its inputSchema describes" }
                },
                "required": ["name"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": registry::tools().iter().any(|tool| tool.network && tool.for_agents()) }
        }),
    ]
}

fn direct_tool(tool: &Tool) -> Value {
    json!({
        "name": tool.mcp_name(),
        "title": tool.name,
        "description": format!("{} ({})", tool.summary, tool.category.label()),
        "inputSchema": spec::input_schema(tool.params),
        "annotations": {
            "readOnlyHint": !tool.writes,
            "destructiveHint": false,
            "idempotentHint": !tool.writes,
            "openWorldHint": tool.network,
        }
    })
}

fn result_from(outcome: Result<crate::output::Output>) -> Value {
    match outcome {
        Ok(output) => {
            let mut content = vec![json!({ "type": "text", "text": output.text })];
            for path in &output.files {
                let absolute = std::path::absolute(path).unwrap_or_else(|_| path.clone());
                let name = absolute
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut link = json!({
                    "type": "resource_link",
                    "uri": file_uri(&absolute),
                    "name": name,
                });
                if let (Some(object), Some(mime)) = (link.as_object_mut(), mime_for(&absolute)) {
                    drop(object.insert("mimeType".to_owned(), Value::String(mime.to_owned())));
                }
                content.push(link);
            }
            let mut result = json!({
                "content": content,
                "isError": false,
            });
            if let (Some(object), Value::Object(_)) = (result.as_object_mut(), &output.data) {
                drop(object.insert("structuredContent".to_owned(), output.data));
            }
            result
        }
        Err(error) => {
            let kind = spec::ErrorKind::of(&error);
            json!({
                "content": [{ "type": "text", "text": format!("{}: {error:#}", kind.label()) }],
                "isError": true,
            })
        }
    }
}

fn file_uri(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file://");
    if !text.starts_with('/') {
        uri.push('/');
    }
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

fn mime_for(path: &std::path::Path) -> Option<&'static str> {
    mime_guess::from_path(path).first_raw()
}

fn object_arg(params: &Value, key: &str) -> Map<String, Value> {
    params
        .get(key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn not_found(name: &str) -> anyhow::Error {
    let hits = registry::search(name, None);
    let names: Vec<&str> = hits.iter().take(5).map(|hit| hit.name).collect();
    anyhow::Error::new(Invalid(if names.is_empty() {
        format!("no tool called `{name}`; call {SEARCH} to find one")
    } else {
        format!("no tool called `{name}`; closest: {}", names.join(", "))
    }))
}

fn search_tool(arguments: Map<String, Value>) -> Result<crate::output::Output> {
    let params = [
        spec::short("query", "Keywords").len(0, 200).optional(),
        spec::choice("category", "Category", CATEGORY_SLUGS).optional(),
        spec::int("limit", "Maximum results", 1, 200).default("25"),
    ];
    let args = spec::validate(&params, arguments)?;
    let category = args.opt_str("category").and_then(Category::from_slug);
    let hits: Vec<registry::Hit> =
        registry::search(args.opt_str("query").unwrap_or_default(), category)
            .into_iter()
            .filter(|hit| hit.tool.for_agents())
            .collect();
    let limit = args.usize("limit")?;
    let items: Vec<Value> = hits
        .iter()
        .take(limit)
        .map(|hit| {
            let mut item = json!({
                "name": hit.name,
                "category": hit.tool.category.slug(),
                "summary": hit.summary,
                "writesFiles": hit.tool.writes,
            });
            if let (Some(alias), Some(object)) = (hit.alias, item.as_object_mut()) {
                drop(object.insert(
                    "aliasOf".to_owned(),
                    Value::String(hit.tool.name.to_owned()),
                ));
                if !alias.preset.is_empty() {
                    let preset: Map<String, Value> = alias
                        .preset
                        .iter()
                        .map(|(key, raw)| ((*key).to_owned(), Value::String((*raw).to_owned())))
                        .collect();
                    drop(object.insert("preset".to_owned(), Value::Object(preset)));
                }
            }
            item
        })
        .collect();
    let mut text = String::new();
    for item in &items {
        text.push_str(&format!(
            "{}: {}\n",
            item["name"].as_str().unwrap_or_default(),
            item["summary"].as_str().unwrap_or_default()
        ));
    }
    if items.is_empty() {
        text.push_str("No tools matched. Try fewer or different keywords, or a category.");
    }
    Ok(crate::output::Output::with(
        text,
        json!({ "tools": items, "total": hits.len() }),
    ))
}

const CATEGORY_SLUGS: &[&str] = &[
    "image",
    "pdf",
    "media",
    "data",
    "developer",
    "text",
    "design",
    "files",
    "security",
    "business",
    "social",
    "utilities",
];

fn lookup(arguments: &Map<String, Value>) -> Result<Found> {
    let name = arguments
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty() && name.len() <= 64)
        .ok_or_else(|| {
            anyhow::Error::new(Invalid("`name` must be a tool name string".to_owned()))
        })?;
    let found = registry::find(name).ok_or_else(|| not_found(name))?;
    if found.tool.for_agents() {
        Ok(found)
    } else {
        Err(anyhow::Error::new(Invalid(format!(
            "`{name}` is interactive and only runs in a terminal, not over MCP"
        ))))
    }
}

struct Server {
    selection: Selection,
    stdout: Mutex<io::Stdout>,
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Server {
    fn send(&self, message: &Value) -> Result<()> {
        let mut text = serde_json::to_string(message)?;
        text.push('\n');
        let mut stdout = self.stdout.lock().unwrap_or_else(PoisonError::into_inner);
        stdout.write_all(text.as_bytes())?;
        stdout.flush()?;
        Ok(())
    }

    fn notified(&self, method: &str, params: &Value) {
        if method == "notifications/cancelled" {
            let Some(id) = params.get("requestId") else {
                return;
            };
            if let Some(flag) = self
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&id.to_string())
            {
                flag.store(true, Ordering::Relaxed);
            }
        }
    }

    fn progress_sink(self: &Arc<Self>, params: &Value) -> Option<progress::Notify> {
        let token = params
            .get("_meta")
            .and_then(|meta| meta.get("progressToken"))
            .filter(|token| token.is_string() || token.is_number())?
            .clone();
        let server = Arc::clone(self);
        Some(Arc::new(move |done, total, message| {
            let mut params = json!({ "progressToken": token, "progress": done });
            if let Some(object) = params.as_object_mut() {
                if let Some(total) = total {
                    drop(object.insert("total".to_owned(), json!(total)));
                }
                if let Some(message) = message {
                    drop(object.insert("message".to_owned(), json!(message)));
                }
            }
            drop(server.send(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/progress",
                "params": params,
            })));
        }))
    }

    fn list(&self) -> Value {
        let tools = match &self.selection {
            Selection::Compact => compact_tools(),
            Selection::Direct(tools) => tools.iter().map(|tool| direct_tool(tool)).collect(),
        };
        json!({ "tools": tools })
    }

    fn call(&self, params: &Value) -> Value {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let arguments = object_arg(params, "arguments");
        let outcome = match (&self.selection, name) {
            (Selection::Compact, SEARCH) => search_tool(arguments),
            (Selection::Compact, DESCRIBE) => lookup(&arguments).map(|found| {
                let value = describe_value(&found);
                crate::output::Output::with(
                    serde_json::to_string_pretty(&value).unwrap_or_default(),
                    value,
                )
            }),
            (Selection::Compact, RUN) => lookup(&arguments).and_then(|found| {
                let inner = object_arg(&Value::Object(arguments), "arguments");
                run_tool(&found, inner)
            }),
            (Selection::Direct(tools), name) => tools
                .iter()
                .find(|tool| tool.mcp_name() == name || tool.name == name)
                .map(|tool| Found { tool, alias: None })
                .ok_or_else(|| not_found(name))
                .and_then(|found| run_tool(&found, arguments)),
            (Selection::Compact, other) => Err(not_found(other)),
        };
        result_from(outcome)
    }

    fn answer(&self, method: &str, params: &Value) -> Option<Value> {
        match method {
            "initialize" => {
                let requested = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let version = PROTOCOL_VERSIONS
                    .iter()
                    .find(|version| **version == requested)
                    .copied()
                    .unwrap_or(PROTOCOL_VERSIONS[0]);
                Some(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": {
                        "name": "kimoyo",
                        "title": "Kimoyo",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": instructions(),
                }))
            }
            "ping" => Some(json!({})),
            "tools/list" => Some(self.list()),
            "resources/list" => Some(json!({ "resources": [] })),
            "resources/templates/list" => Some(json!({ "resourceTemplates": [] })),
            "prompts/list" => Some(json!({ "prompts": [] })),
            _ => None,
        }
    }
}

fn serve(selection: Selection) -> Result<()> {
    let server = Arc::new(Server {
        selection,
        stdout: Mutex::new(io::stdout()),
        running: Mutex::new(HashMap::new()),
    });
    let mut calls: Vec<thread::JoinHandle<()>> = Vec::new();
    for line in io::stdin().lock().lines() {
        let line = line.context("failed to read from the MCP client")?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            server.send(&json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "the message was not valid JSON" },
            }))?;
            continue;
        };
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            server.notified(method, message.get("params").unwrap_or(&Value::Null));
            continue;
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        if method == "tools/call" {
            let server = Arc::clone(&server);
            calls.retain(|call| !call.is_finished());
            let key = id.to_string();
            let cancel = Arc::new(AtomicBool::new(false));
            drop(
                server
                    .running
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key.clone(), Arc::clone(&cancel)),
            );
            calls.push(
                thread::Builder::new()
                    .name("kimoyo-call".to_owned())
                    .stack_size(16 * 1024 * 1024)
                    .spawn(move || {
                        let reporter = progress::Reporter::new(
                            Arc::clone(&cancel),
                            server.progress_sink(&params),
                        );
                        let result = progress::scope(reporter, || server.call(&params));
                        drop(
                            server
                                .running
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .remove(&key),
                        );
                        if !cancel.load(Ordering::Relaxed) {
                            drop(
                                server
                                    .send(&json!({ "jsonrpc": "2.0", "id": id, "result": result })),
                            );
                        }
                    })
                    .context("failed to start a tool call")?,
            );
            continue;
        }
        let reply = server.answer(method, &params).map_or_else(
            || {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("method not found: {method}") },
                })
            },
            |result| json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        );
        server.send(&reply)?;
    }
    for call in calls {
        drop(call.join());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(selection: Selection) -> Server {
        Server {
            selection,
            stdout: Mutex::new(io::stdout()),
            running: Mutex::new(HashMap::new()),
        }
    }

    #[test]
    fn compact_lists_three_tools() {
        let list = server(Selection::Compact).list();
        assert_eq!(list["tools"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn direct_schemas_are_objects() {
        let list = server(Selection::parse(Some("all")).unwrap()).list();
        for tool in list["tools"].as_array().unwrap() {
            assert_eq!(tool["inputSchema"]["type"], "object");
            let name = tool["name"].as_str().unwrap();
            assert!(
                name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            );
        }
    }

    #[test]
    fn rejects_bad_arguments_as_tool_errors() {
        let result = server(Selection::Compact).call(&json!({
            "name": RUN,
            "arguments": { "name": "no-such-tool-xyz", "arguments": {} }
        }));
        assert_eq!(result["isError"], true);
    }

    #[test]
    fn category_slugs_match() {
        assert_eq!(CATEGORY_SLUGS.to_vec(), Category::slugs());
    }

    #[test]
    fn initialize_negotiates() {
        let reply = server(Selection::Compact)
            .answer("initialize", &json!({ "protocolVersion": "2025-06-18" }))
            .unwrap();
        assert_eq!(reply["protocolVersion"], "2025-06-18");
    }
}
