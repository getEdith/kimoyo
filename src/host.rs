use std::io::{self, IsTerminal as _, Read as _, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use anyhow::{Context, Result, anyhow};
use clap::{Arg, ArgMatches, Command};
use serde_json::{Map, Value, json};

use crate::progress::{self, Notify, Reporter};
use crate::registry::{self, Category, Found, Tool};
use crate::serve::{page, shapes, workspace};
use crate::spec::{self, Kind, Param};

pub const PROTOCOL: u32 = 1;

const IMAGE: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif", "jxl",
    "psd", "svg", "ico", "icns", "qoi", "exr", "hdr", "jp2", "dds", "tga", "pnm", "dng", "cr2",
    "cr3", "nef", "arw", "raf", "orf", "rw2", "pef", "srw",
];
pub(crate) const AUDIO: &[&str] = &[
    "wav", "flac", "aiff", "aif", "caf", "mp3", "m4a", "aac", "opus", "ogg", "oga", "wv", "ape",
    "tta", "ac3", "eac3", "ec3", "dts",
];
pub(crate) const VIDEO: &[&str] = &["mp4", "mov", "m4v", "3gp", "mkv", "webm", "avi"];

const FORMATS: &[(&str, &[&str])] = &[
    ("image", IMAGE),
    ("images", IMAGE),
    ("audio", AUDIO),
    ("video", VIDEO),
    ("pdf", &["pdf"]),
    ("docx", &["docx"]),
    ("pptx", &["pptx"]),
    ("xlsx", &["xlsx", "xls", "ods"]),
    ("excel", &["xlsx", "xls", "ods"]),
    (
        "spreadsheet",
        &["xlsx", "xlsm", "xlsb", "xls", "ods", "csv", "tsv"],
    ),
    ("csv", &["csv"]),
    ("tsv", &["tsv"]),
    ("json", &["json"]),
    ("jsonl", &["jsonl", "ndjson"]),
    ("yaml", &["yaml", "yml"]),
    ("toml", &["toml"]),
    ("xml", &["xml"]),
    ("markdown", &["md", "markdown"]),
    ("md", &["md", "markdown"]),
    ("html", &["html", "htm"]),
    ("srt", &["srt"]),
    ("vtt", &["vtt"]),
    ("svg", &["svg"]),
    ("gif", &["gif"]),
    ("png", &["png"]),
    ("jpg", &["jpg", "jpeg"]),
    ("webp", &["webp"]),
    ("heic", &["heic", "heif"]),
    ("ico", &["ico"]),
    ("zip", &["zip"]),
    ("tar", &["tar", "tgz", "gz", "xz", "bz2", "zst"]),
    ("epub", &["epub"]),
    ("rtf", &["rtf"]),
    ("ics", &["ics"]),
    ("vcf", &["vcf"]),
    ("sql", &["sql"]),
    ("env", &["env"]),
    ("ini", &["ini"]),
    ("plist", &["plist"]),
    ("cbor", &["cbor"]),
    ("msgpack", &["msgpack", "mp"]),
    ("font", &["ttf", "otf", "woff", "woff2"]),
    ("pem", &["pem", "crt", "cer", "key"]),
    ("cert", &["pem", "crt", "cer", "der"]),
    ("certificate", &["pem", "crt", "cer", "der"]),
];

const ACCEPTS: &[(&str, &[&str])] = &[
    ("extract-audio", VIDEO),
    ("mute-video", VIDEO),
    ("text-to-pdf", &["txt", "md"]),
    ("jq", &["json"]),
    ("signature-extractor", IMAGE),
    (
        "code-to-image",
        &[
            "txt", "md", "js", "ts", "py", "rs", "swift", "go", "rb", "java", "c", "cpp", "json",
            "html", "css", "sh",
        ],
    ),
    ("har-summary", &["har", "json"]),
    ("contact-sheet", IMAGE),
    ("exif-viewer", IMAGE),
    ("qr-scanner", IMAGE),
];

fn formats(token: &str) -> Option<&'static [&'static str]> {
    FORMATS
        .iter()
        .find(|(name, _)| *name == token)
        .map(|(_, exts)| *exts)
}

fn primary(tool: &Tool) -> Option<&'static Param> {
    let files = || {
        tool.params
            .iter()
            .filter(|param| page::is_file(tool.name, param))
    };
    files()
        .find(|param| param.required && param.positional)
        .or_else(|| files().find(|param| param.required))
        .or_else(|| files().find(|param| param.positional))
}

fn text_input(tool: &Tool) -> Option<&'static Param> {
    let texts = || tool.params.iter().filter(|param| param.accepts_file());
    texts()
        .find(|param| param.positional)
        .or_else(|| texts().find(|param| param.required))
}

#[derive(Clone, Copy)]
enum Input {
    File(&'static Param),
    Text(&'static Param),
}

fn input(tool: &Tool) -> Option<Input> {
    primary(tool)
        .map(Input::File)
        .or_else(|| text_input(tool).map(Input::Text))
}

fn tokens(name: &str) -> Vec<&'static str> {
    let mut exts: Vec<&'static str> = Vec::new();
    for token in name.split('-') {
        for ext in formats(token).unwrap_or_default() {
            if !exts.contains(ext) {
                exts.push(ext);
            }
        }
    }
    exts
}

pub fn accepts(tool: &Tool) -> Vec<&'static str> {
    if input(tool).is_none() {
        return Vec::new();
    }
    if let Some((_, exts)) = ACCEPTS.iter().find(|(name, _)| *name == tool.name) {
        return exts.to_vec();
    }
    match input(tool) {
        None => return Vec::new(),
        Some(Input::Text(_)) => {
            if let Some((source, _)) = tool.name.split_once("-to-") {
                if let Some(exts) = formats(source) {
                    return exts.to_vec();
                }
            }
            let source = tool
                .name
                .split_once("-to-")
                .map_or(tool.name, |(source, _)| source);
            let exts = tokens(source);
            return if exts.is_empty() {
                vec!["txt", "md"]
            } else {
                exts
            };
        }
        Some(Input::File(_)) => {}
    }
    if let Some((source, _)) = tool.name.split_once("-to-") {
        if let Some(exts) = formats(source) {
            return exts.to_vec();
        }
    }
    match tool.category {
        Category::Pdf => return vec!["pdf"],
        Category::Image => return IMAGE.to_vec(),
        Category::Media => {
            return if tool.name.contains("video") {
                VIDEO.to_vec()
            } else {
                AUDIO.to_vec()
            };
        }
        _ => {}
    }
    let mut exts = tokens(tool.name);
    if exts.is_empty() && matches!(tool.category, Category::Design | Category::Social) {
        exts.extend_from_slice(IMAGE);
    }
    if exts.is_empty() {
        exts.push("*");
    }
    exts
}

fn input_entry(input: shapes::Input) -> Value {
    use crate::serve::shapes::Input;
    match input {
        Input::Text => json!({ "kind": "text" }),
        Input::Long => json!({ "kind": "long" }),
        Input::Number { min, max, decimals } => {
            json!({ "kind": "number", "min": min, "max": max, "decimals": decimals })
        }
        Input::Choice(options) => json!({ "kind": "choice", "options": options }),
        Input::Bool => json!({ "kind": "bool" }),
        Input::Color => json!({ "kind": "color" }),
        Input::Date => json!({ "kind": "date" }),
        Input::Page => json!({ "kind": "page" }),
        Input::File => json!({ "kind": "file" }),
    }
}

fn item_entry(item: &shapes::Item) -> Value {
    let mut value = input_entry(item.input);
    if let Some(object) = value.as_object_mut() {
        drop(object.insert("name".to_owned(), json!(item.name)));
        drop(object.insert("label".to_owned(), json!(item.label)));
        drop(object.insert("main".to_owned(), json!(item.main)));
    }
    value
}

fn items_entry(items: &[shapes::Item]) -> Value {
    Value::Array(items.iter().map(item_entry).collect())
}

fn add_shape(object: &mut Map<String, Value>, tool: &Tool, param: &Param) {
    use crate::serve::shapes::Shape;
    let Some(shape) = shapes::shape(tool.name, param.name) else {
        return;
    };
    let slug = match shape {
        Shape::Tags => "tags",
        Shape::Options(_) => "options",
        Shape::Colors { .. } => "colors",
        Shape::Numbers { .. } => "numbers",
        Shape::Pairs { .. } => "pairs",
        Shape::FormFields => "form-fields",
        Shape::Files => "files",
        Shape::Record(items) => {
            drop(object.insert("fields".to_owned(), items_entry(items)));
            "record"
        }
        Shape::Rows {
            key,
            template,
            canvas,
            variants,
        } => {
            let variants: Vec<Value> = variants
                .iter()
                .map(|variant| {
                    json!({
                        "value": variant.value,
                        "label": variant.label,
                        "mark": variant.mark.slug(),
                        "fields": items_entry(variant.fields),
                    })
                })
                .collect();
            drop(object.insert(
                "rows".to_owned(),
                json!({
                    "key": key,
                    "template": template,
                    "canvas": canvas.slug(),
                    "variants": variants,
                }),
            ));
            "rows"
        }
    };
    drop(object.insert("shape".to_owned(), json!(slug)));
    if let Some(help) = shapes::help(tool.name, param.name) {
        drop(object.insert("help".to_owned(), json!(help)));
    }
}

fn param_entry(tool: &Tool, param: &Param, input: Option<&Param>) -> Value {
    let mut value = crate::serve::field(param);
    if let Some(object) = value.as_object_mut() {
        drop(object.insert("label".to_owned(), json!(page::label(param.name))));
        drop(object.insert("positional".to_owned(), json!(param.positional)));
        drop(object.insert(
            "input".to_owned(),
            json!(input.is_some_and(|input| input.name == param.name)),
        ));
        if param.accepts_file() {
            drop(object.insert("file_alternative".to_owned(), json!(param.file_key())));
        }
        add_shape(object, tool, param);
    }
    value
}

pub fn tool_entry(tool: &'static Tool) -> Value {
    let found = Found { tool, alias: None };
    let given = input(tool);
    let input = given.map(|given| match given {
        Input::File(param) | Input::Text(param) => param,
    });
    let params: Vec<Value> = tool
        .params
        .iter()
        .map(|param| param_entry(tool, param, input))
        .collect();
    let aliases: Vec<Value> = tool
        .aliases
        .iter()
        .map(|alias| {
            let found = Found {
                tool,
                alias: Some(alias),
            };
            json!({
                "name": alias.name,
                "title": page::title(alias.name),
                "summary": alias.summary,
                "preset": found.preset_values(),
            })
        })
        .collect();
    let (input_min, input_max) = match input.map(|param| param.kind) {
        Some(Kind::Files { min, max }) => (min, max),
        Some(_) => (1, 1),
        None => (0, 0),
    };
    json!({
        "name": tool.name,
        "title": page::title(tool.name),
        "category": tool.category.slug(),
        "summary": tool.summary,
        "workspace": workspace::kind(&found).slug(),
        "writes_files": tool.writes,
        "network": tool.network,
        "terminal": tool.terminal,
        "input": input.map(|param| param.name),
        "input_mode": given.map(|given| match given {
            Input::File(_) => "file",
            Input::Text(_) => "text",
        }),
        "input_file_key": given.and_then(|given| match given {
            Input::Text(param) => Some(param.file_key()),
            Input::File(_) => None,
        }),
        "input_min": input_min,
        "input_max": input_max,
        "accepts": accepts(tool),
        "params": params,
        "input_schema": spec::input_schema(tool.params),
        "result_fields": tool.result_fields(),
        "aliases": aliases,
    })
}

pub fn catalog() -> Value {
    let categories: Vec<Value> = Category::ALL
        .iter()
        .map(|category| json!({ "slug": category.slug(), "label": category.label() }))
        .collect();
    let tools: Vec<Value> = registry::tools().iter().map(tool_entry).collect();
    json!({
        "protocol": PROTOCOL,
        "version": env!("CARGO_PKG_VERSION"),
        "categories": categories,
        "tools": tools,
    })
}

pub fn catalog_command() -> Command {
    Command::new("catalog")
        .about("Print every tool with its parameters as one JSON document for host apps")
}

pub fn run_command() -> Command {
    Command::new("run")
        .about("Run one tool with JSON arguments and stream progress and the result as JSON lines")
        .arg(Arg::new("tool").required(true).help("Tool or alias name"))
        .arg(
            Arg::new("args")
                .long("args")
                .value_name("JSON")
                .help("Arguments as a JSON object; read from standard input when omitted"),
        )
}

struct Events {
    out: Mutex<io::Stdout>,
}

impl Events {
    fn send(&self, value: &Value) {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        let mut line = value.to_string();
        line.push('\n');
        drop(out.write_all(line.as_bytes()).and_then(|()| out.flush()));
    }
}

fn arguments(matches: &ArgMatches) -> Result<Map<String, Value>> {
    let raw = match matches.get_one::<String>("args") {
        Some(raw) => raw.clone(),
        None if !io::stdin().is_terminal() => {
            let mut text = String::new();
            io::stdin()
                .read_to_string(&mut text)
                .context("failed to read the arguments from standard input")?;
            text
        }
        None => String::new(),
    };
    if raw.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&raw) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(spec::invalid("the arguments must be a JSON object")),
        Err(error) => Err(spec::invalid(format!(
            "the arguments are not valid JSON: {error}"
        ))),
    }
}

#[cfg(unix)]
fn watch_signals(cancel: &Arc<AtomicBool>) {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use signal_hook::flag;
    let status = i32::from(spec::ErrorKind::Cancelled.exit_code());
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        drop(flag::register_conditional_shutdown(
            signal,
            status,
            Arc::clone(cancel),
        ));
        drop(flag::register(signal, Arc::clone(cancel)));
    }
}

#[cfg(not(unix))]
fn watch_signals(cancel: &Arc<AtomicBool>) {
    use std::sync::atomic::AtomicU8;
    let cancel = Arc::clone(cancel);
    let signals = AtomicU8::new(0);
    drop(ctrlc::set_handler(move || {
        cancel.store(true, Ordering::Relaxed);
        if signals.fetch_add(1, Ordering::Relaxed) > 0 {
            std::process::exit(i32::from(spec::ErrorKind::Cancelled.exit_code()));
        }
    }));
}

pub fn failure(error: &anyhow::Error) -> Value {
    let kind = match spec::ErrorKind::of(error) {
        spec::ErrorKind::Invalid => "invalid",
        spec::ErrorKind::Unsupported => "unsupported",
        spec::ErrorKind::Cancelled => "cancelled",
        spec::ErrorKind::Failed => "failed",
    };
    let report = json!({
        "event": "error",
        "kind": kind,
        "message": format!("{error:#}"),
    });
    spec::describe_failure(error, report)
}

pub fn run(matches: &ArgMatches) -> Result<u8> {
    let events = Arc::new(Events {
        out: Mutex::new(io::stdout()),
    });
    let cancel = Arc::new(AtomicBool::new(false));
    watch_signals(&cancel);
    let name = matches.get_one::<String>("tool").map_or("", String::as_str);
    let prepared = registry::find(name)
        .filter(|found| found.tool.for_agents())
        .ok_or_else(|| spec::invalid(format!("no tool called `{name}`")))
        .and_then(|found| {
            events.send(&json!({ "event": "started", "tool": found.tool.name }));
            Ok((found, arguments(matches)?))
        });
    let (found, map) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            events.send(&failure(&error));
            return Ok(spec::ErrorKind::of(&error).exit_code());
        }
    };
    let sink = Arc::clone(&events);
    let notify: Notify = Arc::new(move |done, total, message| {
        sink.send(&json!({
            "event": "progress",
            "done": done,
            "total": total,
            "message": message,
        }));
    });
    let reporter = Reporter::new(Arc::clone(&cancel), Some(notify));
    let worker = thread::Builder::new()
        .name("kimoyo-run".to_owned())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || progress::scope(reporter, || crate::cli::run_tool(&found, map)))
        .context("failed to start the tool")?;
    let result = worker
        .join()
        .map_err(|_| anyhow!("the tool stopped unexpectedly"))?;
    let result = match result {
        Ok(_) if cancel.load(Ordering::Relaxed) => Err(anyhow::Error::new(progress::Cancelled)),
        other => other,
    };
    Ok(match result {
        Ok(output) => {
            let files: Vec<String> = output
                .files
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            events.send(&json!({
                "event": "result",
                "text": output.text,
                "data": output.data,
                "files": files,
            }));
            0
        }
        Err(error) => {
            events.send(&failure(&error));
            spec::ErrorKind::of(&error).exit_code()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> &'static Tool {
        registry::find(name).unwrap().tool
    }

    #[test]
    fn every_tool_with_a_file_input_says_what_it_accepts() {
        for tool in registry::tools() {
            let accepted = accepts(tool);
            assert_eq!(
                input(tool).is_some(),
                !accepted.is_empty(),
                "{}: {accepted:?}",
                tool.name
            );
        }
    }

    #[test]
    fn accepted_formats_follow_the_tool() {
        assert_eq!(accepts(tool("pdf-merge")), vec!["pdf"]);
        assert_eq!(accepts(tool("docx-to-pdf")), vec!["docx"]);
        assert!(accepts(tool("spreadsheet-to-pdf")).contains(&"csv"));
        assert!(accepts(tool("image-resize")).contains(&"heic"));
        assert!(accepts(tool("video-trim")).contains(&"webm"));
        assert!(accepts(tool("audio-trimmer")).contains(&"flac"));
        assert!(accepts(tool("extract-audio")).contains(&"mkv"));
        assert!(accepts(tool("csv-to-json")).contains(&"csv"));
        assert_eq!(accepts(tool("uuid")), Vec::<&str>::new());
        assert!(accepts(tool("signature-extractor")).contains(&"png"));
        assert!(!accepts(tool("code-to-image")).contains(&"png"));
        assert_eq!(accepts(tool("html-table-to-csv")), vec!["html", "htm"]);
        assert_eq!(accepts(tool("sql-insert-to-csv")), vec!["sql"]);
        assert_eq!(accepts(tool("cbor-to-json")), vec!["cbor"]);
    }

    #[test]
    fn the_catalog_describes_every_tool_once() {
        let value = catalog();
        assert_eq!(value["protocol"], json!(PROTOCOL));
        let tools = value["tools"].as_array().unwrap();
        assert_eq!(tools.len(), registry::tools().len());
        for entry in tools {
            assert!(
                entry["title"]
                    .as_str()
                    .is_some_and(|title| !title.is_empty())
            );
            assert!(entry["input_schema"].is_object(), "{}", entry["name"]);
            for param in entry["params"].as_array().unwrap() {
                assert!(param["kind"].is_string(), "{}: {param}", entry["name"]);
                assert!(param["label"].is_string(), "{}: {param}", entry["name"]);
            }
        }
        let merge = tools
            .iter()
            .find(|entry| entry["name"] == "pdf-merge")
            .unwrap();
        assert_eq!(merge["input"], json!("input"));
        assert!(merge["input_max"].as_u64().unwrap() > 1);
    }
}
