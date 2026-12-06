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

mod content;
mod install;
mod pipeline;

const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const SEARCH: &str = "search_tools";
const DESCRIBE: &str = "describe_tool";
const RUN: &str = "run_tool";
const PIPELINE: &str = "run_pipeline";
const ROOTS_REQUEST: &str = "kimoyo-roots";

pub fn command() -> Command {
    Command::new("mcp")
        .about("Serve the tools to an AI agent over the Model Context Protocol (stdio)")
        .arg(tools_arg())
        .arg(
            Arg::new("confine")
                .long("confine")
                .action(ArgAction::SetTrue)
                .help("Refuse to read or write files outside the client's root (or the starting folder)"),
        )
        .arg(
            Arg::new("no_previews")
                .long("no-previews")
                .action(ArgAction::SetTrue)
                .help("Do not attach image previews of images, SVGs and PDFs that tools write"),
        )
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
    spec::confine(matches.get_flag("confine"));
    serve(selection, !matches.get_flag("no_previews"))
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
    let agent_tools: Vec<&Tool> = registry::tools()
        .iter()
        .filter(|tool| tool.for_agents())
        .collect();
    let aliases: usize = agent_tools.iter().map(|tool| tool.aliases.len()).sum();
    let base = std::env::current_dir()
        .map(|dir| dir.display().to_string())
        .unwrap_or_else(|_| ".".to_owned());
    let network: Vec<&str> = agent_tools
        .iter()
        .filter(|tool| tool.network)
        .map(|tool| tool.name)
        .collect();
    let mut text = format!(
        "Kimoyo runs {} local tools (plus {aliases} aliases) for images, PDFs, audio, video, CSV and JSON, \
         text, encoding, hashing, keys, colors, QR codes, archives, calculators and more. Tools run on this \
         machine and upload nothing",
        agent_tools.len()
    );
    if network.is_empty() {
        text.push_str(".\n");
    } else {
        text.push_str(&format!(
            "; only {} make network requests, and only to the URLs you give them.\n",
            network.join(", ")
        ));
    }
    text.push_str(&format!(
        "Relative paths start at {base}; absolute paths, ~/ and file:// URIs work too. A file-list argument \
         such as `input` takes one path, a list, a folder or a glob like photos/*.jpg.\n\
         Tools that write files take an optional `output` and never replace an existing file unless \
         `overwrite` is true. Read-only tools also take `output` to save their result (.json saves the \
         structured result). Results over about 24 KB are saved to a temp file and summarized, and the first \
         image, SVG or PDF a tool writes comes back as an image preview.\n\
         Arguments are validated strictly against each tool's JSON schema; errors say `Invalid arguments` \
         (fix the call), `Unsupported input` (the file cannot be handled) or `Failed`. Any long text \
         argument can instead be read from a file by passing `<name>_file`. The kimoyo://guide resource \
         explains all of this.\nCategories: "
    ));
    let parts: Vec<String> = Category::ALL
        .iter()
        .map(|category| {
            let count = agent_tools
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
            "description": "Run a Kimoyo tool with arguments that match the schema from describe_tool. Returns the tool's text result plus structured JSON, including the paths of any files written, and an image preview of the first image, SVG or PDF written. Results over about 24 KB are saved to a file and summarized.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "minLength": 1, "maxLength": 64, "description": "Tool name, such as pdf-merge" },
                    "arguments": { "type": "object", "description": "Arguments for the tool, exactly as its inputSchema describes" },
                    "preview": { "type": "boolean", "description": "Attach a small image preview of the first image, SVG or PDF the tool writes (default true). Set true on a read-only tool such as image-metadata to see its input image." }
                },
                "required": ["name"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": registry::tools().iter().any(|tool| tool.network && tool.for_agents()) }
        }),
        json!({
            "name": PIPELINE,
            "title": "Run Kimoyo tools in sequence",
            "description": "Run several Kimoyo tools one after another, for example resize then compress then convert. In a step's arguments, the string \"$previous\" stands for the files the previous step wrote (all of them for a file list such as `input`, the first one otherwise). Intermediate files go to a temp folder; the last step writes next to the first step's input unless it has its own `output`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": pipeline::MAX_STEPS,
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string", "minLength": 1, "maxLength": 64, "description": "Tool name" },
                                "arguments": { "type": "object", "description": "The tool's arguments; use \"$previous\" for the previous step's files" }
                            },
                            "required": ["name"],
                            "additionalProperties": false
                        }
                    },
                    "preview": { "type": "boolean", "description": "Attach an image preview of the final result (default true)" }
                },
                "required": ["steps"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": registry::tools().iter().any(|tool| tool.network && tool.for_agents()) }
        }),
    ]
}

fn direct_tool(tool: &Tool) -> Value {
    json!({
        "name": tool.mcp_name(),
        "title": tool.name,
        "description": format!("{} ({})", tool.summary, tool.category.label()),
        "inputSchema": spec::input_schema(tool.params),
        "outputSchema": tool.output_schema(),
        "annotations": {
            "readOnlyHint": !tool.writes,
            "destructiveHint": tool.writes,
            "idempotentHint": !tool.writes,
            "openWorldHint": tool.network,
        }
    })
}

const INLINE_LIMIT: usize = 24_000;
const PREVIEW_TEXT: usize = 6_000;
const PREVIEW_ITEMS: usize = 20;
const PREVIEW_STRING: usize = 500;

#[derive(Debug, Clone, Default)]
struct Call {
    tool: String,
    previews: bool,
    inputs: Vec<std::path::PathBuf>,
}

pub(crate) fn spill_dir() -> Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join("kimoyo-results");
    std::fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    Ok(dir)
}

fn text_only(data: &Value) -> bool {
    data.as_object().is_some_and(|object| {
        object.contains_key("result")
            && object
                .keys()
                .all(|key| key == "result" || key == "elapsed_ms")
    })
}

fn head(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end]
        .rfind('\n')
        .map_or(&text[..end], |line| &text[..line])
}

fn shrink(value: &Value) -> Value {
    match value {
        Value::String(text) if text.len() > PREVIEW_STRING => {
            Value::String(format!("{}...", head(text, PREVIEW_STRING)))
        }
        Value::Array(items) => {
            let mut kept: Vec<Value> = items.iter().take(PREVIEW_ITEMS).map(shrink).collect();
            if items.len() > PREVIEW_ITEMS {
                kept.push(Value::String(format!(
                    "... {} more items",
                    items.len() - PREVIEW_ITEMS
                )));
            }
            Value::Array(kept)
        }
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| (key.clone(), shrink(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn bound(call: &Call, mut output: crate::output::Output) -> Result<crate::output::Output> {
    let structured = serde_json::to_string(&output.data)?;
    if output.text.len() + structured.len() <= INLINE_LIMIT {
        return Ok(output);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_millis())
        .unwrap_or_default();
    let as_text = text_only(&output.data);
    let name = if call.tool.is_empty() {
        "result"
    } else {
        call.tool.as_str()
    };
    let path = spill_dir()?.join(format!(
        "{name}-{stamp}.{}",
        if as_text { "txt" } else { "json" }
    ));
    let bytes = if as_text {
        output.text.clone().into_bytes()
    } else {
        serde_json::to_vec_pretty(&output.data)?
    };
    crate::output::write(&path, &bytes)?;
    let size = crate::output::human_bytes(bytes.len() as u64);
    let shown = head(&output.text, PREVIEW_TEXT);
    output.text = format!(
        "{shown}\n\n[Truncated: showing {} of {} characters. The full result ({size}) is in {}. Read that file, or pass `output` to save results like this where you want them.]",
        shown.len(),
        output.text.len(),
        path.display()
    );
    let mut preview = shrink(&output.data);
    if serde_json::to_string(&preview).map_or(true, |text| text.len() > INLINE_LIMIT / 2) {
        preview = Value::Null;
    }
    let mut data = json!({
        "truncated": true,
        "full_result": path.display().to_string(),
        "full_bytes": bytes.len(),
    });
    if let (Some(object), false) = (data.as_object_mut(), preview.is_null()) {
        drop(object.insert("preview".to_owned(), preview));
    }
    output.data = data;
    Ok(output)
}

fn preview_block(call: &Call, files: &[std::path::PathBuf]) -> Option<Value> {
    if !call.previews {
        return None;
    }
    let path = files
        .iter()
        .chain(&call.inputs)
        .find(|path| crate::tools::preview::previewable(path))?;
    let (bytes, mime) = crate::tools::preview::encode(path).ok()?;
    Some(json!({
        "type": "image",
        "data": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes),
        "mimeType": mime,
    }))
}

fn result_from(call: &Call, outcome: Result<crate::output::Output>) -> Value {
    match outcome.and_then(|output| bound(call, output)) {
        Ok(output) => {
            let mut content = vec![json!({ "type": "text", "text": output.text })];
            if let Some(block) = preview_block(call, &output.files) {
                content.push(block);
            }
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
    let names = registry::search(name, None).names(5);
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
    let mut result = registry::search(args.opt_str("query").unwrap_or_default(), category);
    result.hits.retain(|hit| hit.tool.for_agents());
    let (text, data) = result.render(args.usize("limit")?);
    Ok(crate::output::Output::with(text, data))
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
    initialized: AtomicBool,
    roots: AtomicBool,
    previews: bool,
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
        if method == "notifications/initialized" || method == "notifications/roots/list_changed" {
            self.ask_roots();
            return;
        }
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
        let mut call = Call {
            tool: name.to_owned(),
            previews: false,
            inputs: Vec::new(),
        };
        let outcome = match (&self.selection, name) {
            (Selection::Compact, SEARCH) => search_tool(arguments),
            (Selection::Compact, DESCRIBE) => lookup(&arguments).map(|found| {
                let value = describe_value(&found);
                crate::output::Output::with(
                    serde_json::to_string(&value).unwrap_or_default(),
                    value,
                )
            }),
            (Selection::Compact, RUN) => {
                let preview = arguments.get("preview").and_then(Value::as_bool);
                lookup(&arguments).and_then(|found| {
                    let inner = object_arg(&Value::Object(arguments), "arguments");
                    call = self.plan(&found, &inner, preview);
                    run_tool(&found, inner)
                })
            }
            (Selection::Compact, PIPELINE) => {
                call.previews = arguments
                    .get("preview")
                    .and_then(Value::as_bool)
                    .unwrap_or(self.previews);
                let steps = arguments
                    .get("steps")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                pipeline::run(&steps, &lookup)
            }
            (Selection::Direct(tools), name) => tools
                .iter()
                .find(|tool| tool.mcp_name() == name || tool.name == name)
                .map(|tool| Found { tool, alias: None })
                .ok_or_else(|| not_found(name))
                .and_then(|found| {
                    call = self.plan(&found, &arguments, None);
                    run_tool(&found, arguments)
                }),
            (Selection::Compact, other) => Err(not_found(other)),
        };
        result_from(&call, outcome)
    }

    fn plan(&self, found: &Found, arguments: &Map<String, Value>, preview: Option<bool>) -> Call {
        let inputs = if preview == Some(true) && !found.tool.writes {
            match arguments.get("input") {
                Some(Value::String(path)) => {
                    vec![std::path::PathBuf::from(spec::normalize_path(path))]
                }
                Some(Value::Array(items)) => items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|path| std::path::PathBuf::from(spec::normalize_path(path)))
                    .collect(),
                _ => Vec::new(),
            }
        } else {
            Vec::new()
        };
        Call {
            tool: found.tool.name.to_owned(),
            previews: preview.unwrap_or(self.previews),
            inputs,
        }
    }

    fn answer(&self, method: &str, params: &Value) -> std::result::Result<Value, (i64, String)> {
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
                let roots = params
                    .get("capabilities")
                    .and_then(|capabilities| capabilities.get("roots"))
                    .is_some_and(|roots| !roots.is_null());
                self.roots.store(roots, Ordering::Relaxed);
                self.initialized.store(true, Ordering::Relaxed);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "listChanged": false, "subscribe": false },
                        "prompts": { "listChanged": false },
                        "completions": {},
                        "logging": {},
                    },
                    "serverInfo": {
                        "name": "kimoyo",
                        "title": "Kimoyo",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": instructions(),
                }))
            }
            "ping" => Ok(json!({})),
            _ if !self.initialized.load(Ordering::Relaxed) => Err((
                -32002,
                "the server is not initialized; send initialize first".to_owned(),
            )),
            "tools/list" => Ok(self.list()),
            "resources/list" => Ok(content::list_resources()),
            "resources/templates/list" => Ok(content::list_templates()),
            "resources/read" => {
                let uri = params
                    .get("uri")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                content::read_resource(uri)
                    .ok_or_else(|| (-32002, format!("resource not found: {uri}")))
            }
            "prompts/list" => Ok(content::list_prompts()),
            "prompts/get" => content::get_prompt(params).ok_or_else(|| {
                (
                    -32602,
                    format!(
                        "unknown prompt: {}",
                        params
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                    ),
                )
            }),
            "completion/complete" => Ok(content::complete(params)),
            "logging/setLevel" => Ok(json!({})),
            _ => Err((-32601, format!("method not found: {method}"))),
        }
    }

    fn ask_roots(&self) {
        if self.roots.load(Ordering::Relaxed) {
            drop(self.send(&json!({
                "jsonrpc": "2.0",
                "id": ROOTS_REQUEST,
                "method": "roots/list",
            })));
        }
    }

    fn answered(message: &Value) {
        if message.get("id").and_then(Value::as_str) != Some(ROOTS_REQUEST) {
            return;
        }
        let folder = message
            .get("result")
            .and_then(|result| result.get("roots"))
            .and_then(Value::as_array)
            .and_then(|roots| roots.first())
            .and_then(|root| root.get("uri"))
            .and_then(Value::as_str)
            .map(spec::normalize_path)
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_dir());
        if let Some(folder) = folder {
            drop(std::env::set_current_dir(folder));
        }
    }
}

fn serve(selection: Selection, previews: bool) -> Result<()> {
    crate::cli::ISOLATE.store(true, Ordering::Relaxed);
    let server = Arc::new(Server {
        initialized: AtomicBool::new(false),
        roots: AtomicBool::new(false),
        previews,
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
            Server::answered(&message);
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            server.notified(method, message.get("params").unwrap_or(&Value::Null));
            continue;
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        if method == "tools/call" && server.initialized.load(Ordering::Relaxed) {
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
        let reply = match server.answer(method, &params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, message)) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": code, "message": message },
            }),
        };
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
            initialized: AtomicBool::new(true),
            roots: AtomicBool::new(false),
            previews: true,
            selection,
            stdout: Mutex::new(io::stdout()),
            running: Mutex::new(HashMap::new()),
        }
    }

    #[test]
    fn compact_lists_four_tools() {
        let list = server(Selection::Compact).list();
        assert_eq!(list["tools"].as_array().unwrap().len(), 4);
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
        assert!(reply["capabilities"]["resources"].is_object());
        assert_eq!(reply["protocolVersion"], "2025-06-18");
    }
}
