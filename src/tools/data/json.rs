use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Map, Value, json};

use super::{DATA_MAX, OUT, emit, excerpt, invalid, line_col};
use crate::output::{Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, short, text};
use crate::{aliases, examples, params};

const JSON_IN: Param = text("text", "The JSON document").pos().len(1, DATA_MAX);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "json-format",
            Category::Data,
            "Pretty-print or minify JSON with any indent, tabs and optional recursive key sorting",
            params![
                JSON_IN,
                int("indent", "Spaces per level; 0 minifies to one line", 0, 8).default("2"),
                flag("tabs", "Indent with tabs instead of spaces"),
                flag("sort_keys", "Sort object keys alphabetically at every level"),
                OUT,
            ],
            json_format,
        )
        .examples(examples![
            example("Pretty-print a file with 4 spaces", r##"{"text_file":"{json}","indent":4}"##).expect("{\n    \"users\": ["),
            example("Minify and sort keys", r##"{"text":"{\"b\": [1, 2], \"a\": {\"d\": 1, \"c\": null}}","indent":0,"sort_keys":true}"##).expect(r#"{"a":{"c":null,"d":1},"b":[1,2]}"#),
            example("Indent with tabs into a file", r##"{"text_file":"{json}","tabs":true,"output":"{out}/pretty.json"}"##).expect("Wrote "),
        ])
        .writes()
        .aliases(aliases![
            alias("json-formatter", "Pretty-print JSON"),
            alias("json-beautifier", "Pretty-print JSON"),
            alias("json-studio", "Format, minify and sort JSON"),
            alias("json-minifier", "Minify JSON to a single line").preset(&[("indent", "0")]),
            alias("json-minify", "Minify JSON to a single line").preset(&[("indent", "0")]),
            alias("json-sort-keys", "Sort JSON object keys recursively").preset(&[("sort_keys", "true")]),
        ]),
        Tool::new(
            "json-validate",
            Category::Data,
            "Check JSON and report the line and column of the first error with a readable message",
            params![JSON_IN],
            json_validate,
        )
        .examples(examples![
            example("Validate a file", r##"{"text_file":"{json}"}"##).expect("Valid JSON: an object with 2 keys, depth 5, 19 values"),
            example("Locate a trailing comma", r##"{"text":"{\"a\": 1,}"}"##).expect("Invalid JSON at line 1, column 9: trailing comma"),
        ])
        .aliases(aliases![
            alias("json-validator", "Validate JSON"),
            alias("json-lint", "Find the first error in JSON"),
        ]),
        Tool::new(
            "json-tree",
            Category::Data,
            "Show JSON as an indented tree with the type and size of every node",
            params![
                JSON_IN,
                int("max_depth", "Deepest level to show", 1, 128).default("32"),
                int("max_items", "Children to show per object or array before summarizing", 1, 100_000).default("100"),
            ],
            json_tree,
        )
        .examples(examples![
            example("Top two levels of a file", r##"{"text_file":"{json}","max_depth":2}"##).expect("`-- meta: object, 2 keys, 46 B"),
            example("Types of mixed values", r##"{"text":"[1,\"two\",null,{\"k\":true}]"}"##).expect("|-- [1]: string, 3 chars = \"two\""),
        ])
        .aliases(aliases![alias("json-viewer", "Explore JSON as a tree with types and sizes")]),
        Tool::new(
            "json-diff",
            Category::Data,
            "Structural diff of two JSON documents with the JSON path of every change",
            params![
                text("before", "The original JSON").len(1, DATA_MAX),
                text("after", "The changed JSON").len(1, DATA_MAX),
            ],
            json_diff,
        )
        .examples(examples![
            example("Changed, added and removed values", r##"{"before":"{\"a\":1,\"b\":[1,2]}","after":"{\"a\":2,\"b\":[1,2,3],\"c\":true}"}"##).expect("~ $.a: 1 -> 2\n+ $.b[2]: 3\n+ $.c: true"),
            example("Compare a file with an edited copy", r##"{"before_file":"{json}","after":"{\"users\":[],\"meta\":{\"count\":0}}"}"##).expect("0 added, 3 removed, 1 changed"),
            example("Formatting differences are ignored", r##"{"before":"{\"x\":[1,2]}","after":"{ \"x\": [1, 2] }"}"##).expect("No differences"),
        ])
        .aliases(aliases![alias("json-compare", "Compare two JSON documents")]),
        Tool::new(
            "json-flatten",
            Category::Data,
            "Flatten nested JSON into a single object of path keys",
            params![
                JSON_IN,
                short("separator", "Text between path segments").len(1, 5).default("."),
                flag("brackets", "Write array indexes as [0] instead of .0"),
                OUT,
            ],
            json_flatten,
        )
        .examples(examples![
            example("Flatten with bracket indexes", r##"{"text_file":"{json}","brackets":true}"##).expect("\"users[0].tags[1]\": \"code\""),
            example("Custom separator", r##"{"text":"{\"a\":{\"b\":{\"c\":1}}}","separator":"/"}"##).expect("\"a/b/c\": 1"),
        ])
        .writes(),
        Tool::new(
            "json-unflatten",
            Category::Data,
            "Rebuild nested JSON from an object of path keys like a.b[0].c",
            params![
                JSON_IN,
                short("separator", "Text between path segments").len(1, 5).default("."),
                OUT,
            ],
            json_unflatten,
        )
        .examples(examples![
            example("Rebuild nested objects and arrays", r##"{"text":"{\"user.name\":\"Ada\",\"user.tags[0]\":\"math\"}"}"##).expect("\"tags\": [\n      \"math\"\n    ]"),
            example("Slash-separated keys into a file", r##"{"text":"{\"a/b\":1,\"a/c\":2}","separator":"/","output":"{out}/nested.json"}"##).expect("Wrote "),
        ])
        .writes(),
        Tool::new(
            "json-escape",
            Category::Developer,
            "Escape text into a JSON string literal, or unescape a JSON string back to text",
            params![
                text("text", "The text to escape, or the JSON string to unescape").pos().len(1, DATA_MAX),
                choice("mode", "Escape or unescape", &["escape", "unescape"]).default("escape"),
                flag("wrap", "Wrap escaped output in double quotes"),
            ],
            json_escape,
        )
        .examples(examples![
            example("Escape quotes and new lines", r##"{"text":"He said \"hi\"\nnext"}"##).expect(r#"He said \"hi\"\nnext"#),
            example("Unescape a JSON string", r##"{"text":"\"caf\\u00e9\\nbar\"","mode":"unescape"}"##).expect("café\nbar"),
            example("Wrap in quotes", r##"{"text":"tab\there","wrap":true}"##).expect(r#""tab\there""#),
        ])
        .aliases(aliases![
            alias("json-unescape", "Turn an escaped JSON string back into text").preset(&[("mode", "unescape")]),
            alias("json-stringify", "Escape text as a JSON string").preset(&[("wrap", "true")]),
        ]),
        Tool::new(
            "json-path",
            Category::Data,
            "Query JSON with a JSONPath expression (RFC 9535), like $.store.book[?@.price < 10].title",
            params![
                JSON_IN,
                short("query", "JSONPath expression starting with $").len(1, 2000),
                flag("paths", "Return the normalized path of every match with its value"),
            ],
            json_path,
        )
        .examples(examples![
            example("Filter with a condition", r##"{"text_file":"{json}","query":"$.users[?@.active == true].name"}"##).expect("[\n  \"Ada\"\n]"),
            example("Every id with its path", r##"{"text_file":"{json}","query":"$..id","paths":true}"##).expect("$['users'][1]['manager']['id']"),
        ])
        .aliases(aliases![
            alias("jsonpath", "Query JSON with JSONPath"),
            alias("json-query", "Query JSON with JSONPath"),
        ]),
    ]
}

pub fn parse_json(text: &str) -> Result<Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|error| invalid(describe_error(text, &error)))
}

pub fn parse_samples(text: &str) -> Result<Vec<Value>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match serde_json::from_str::<Value>(text) {
        Ok(value) => Ok(vec![value]),
        Err(error) => {
            let values: Result<Vec<Value>, _> = serde_json::Deserializer::from_str(text)
                .into_iter::<Value>()
                .collect();
            match values {
                Ok(values) if values.len() > 1 => Ok(values),
                _ => Err(invalid(describe_error(text, &error))),
            }
        }
    }
}

fn error_message(error: &serde_json::Error) -> String {
    let full = error.to_string();
    match full.rfind(" at line ") {
        Some(index) => full[..index].to_owned(),
        None => full,
    }
}

struct JsonProblem {
    line: usize,
    column: usize,
    message: String,
    hint: Option<&'static str>,
}

fn locate(text: &str, error: &serde_json::Error) -> JsonProblem {
    let line = error.line().max(1);
    let line_start: usize = text
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let line_text = text[line_start.min(text.len())..]
        .split('\n')
        .next()
        .unwrap_or("");
    let byte_column = error.column().saturating_sub(1).min(line_text.len());
    let offset = if error.column() == 0 && line_start > 0 {
        text[..line_start].trim_end_matches(['\n', '\r']).len()
    } else {
        line_start + byte_column
    };
    let (line, column) = line_col(text, offset);
    let at = text[offset.min(text.len())..].chars().next();
    let message = error_message(error);
    let hint = match at {
        Some('\'') => Some("JSON strings and keys must use double quotes"),
        Some('/') => Some("JSON does not allow comments"),
        Some('}' | ']') if message.contains("trailing comma") => {
            Some("remove the comma before the closing bracket")
        }
        Some(c) if c.is_alphabetic() && message.contains("key must be a string") => {
            Some("object keys must be quoted with double quotes")
        }
        _ if message.contains("EOF while parsing") => {
            Some("the document ends early; a bracket or quote is probably missing")
        }
        _ => None,
    };
    JsonProblem {
        line,
        column,
        message,
        hint,
    }
}

fn describe_error(text: &str, error: &serde_json::Error) -> String {
    let problem = locate(text, error);
    let mut message = format!(
        "invalid JSON at line {}, column {}: {}",
        problem.line, problem.column, problem.message
    );
    if let Some(hint) = problem.hint {
        let _ = write!(message, " ({hint})");
    }
    message
}

pub fn indent_unit(args: &Args) -> Result<Option<String>> {
    let indent = args.usize("indent")?;
    Ok(if args.bool("tabs") {
        Some("\t".to_owned())
    } else if indent == 0 {
        None
    } else {
        Some(" ".repeat(indent))
    })
}

pub fn render(value: &Value, indent: Option<&str>) -> Result<String> {
    match indent {
        None => Ok(serde_json::to_string(value)?),
        Some(unit) => {
            let mut buffer = Vec::new();
            let formatter = serde_json::ser::PrettyFormatter::with_indent(unit.as_bytes());
            let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
            serde::Serialize::serialize(value, &mut serializer)?;
            Ok(String::from_utf8(buffer)?)
        }
    }
}

pub fn reindent(text: &str, indent: Option<&str>) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut depth = 0usize;
    let mut chars = text.chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        if let Some(unit) = indent {
            out.push('\n');
            for _ in 0..depth {
                out.push_str(unit);
            }
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push('"');
                while let Some(inner) = chars.next() {
                    out.push(inner);
                    if inner == '\\' {
                        if let Some(escaped) = chars.next() {
                            out.push(escaped);
                        }
                    } else if inner == '"' {
                        break;
                    }
                }
            }
            '{' | '[' => {
                let close = if c == '{' { '}' } else { ']' };
                while chars.peek().is_some_and(|next| next.is_whitespace()) {
                    chars.next();
                }
                if chars.peek() == Some(&close) {
                    chars.next();
                    out.push(c);
                    out.push(close);
                } else {
                    out.push(c);
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(',');
                newline(&mut out, depth);
            }
            ':' => {
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
            }
            c if c.is_whitespace() || c == '\u{feff}' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn sort_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            for (key, mut child) in entries {
                sort_keys(&mut child);
                drop(map.insert(key, child));
            }
        }
        Value::Array(items) => items.iter_mut().for_each(sort_keys),
        _ => {}
    }
}

fn json_format(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut value = parse_json(text)?;
    let unit = indent_unit(args)?;
    let result = if args.bool("sort_keys") {
        sort_keys(&mut value);
        render(&value, unit.as_deref())?
    } else {
        reindent(text, unit.as_deref())
    };
    let facts = json!({ "type": type_name(&value), "bytes": result.len() });
    emit(args, result, "formatted", "json", facts)
}

pub fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_f64() => "number",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn depth_and_nodes(value: &Value) -> (usize, usize) {
    match value {
        Value::Array(items) => items.iter().fold((1, 1), |(depth, nodes), child| {
            let (d, n) = depth_and_nodes(child);
            (depth.max(d + 1), nodes + n)
        }),
        Value::Object(map) => map.values().fold((1, 1), |(depth, nodes), child| {
            let (d, n) = depth_and_nodes(child);
            (depth.max(d + 1), nodes + n)
        }),
        _ => (1, 1),
    }
}

fn json_validate(args: &Args) -> Result<Output> {
    let raw = args.str("text")?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    match serde_json::from_str::<Value>(text) {
        Ok(value) => {
            let (depth, nodes) = depth_and_nodes(&value);
            let summary = match &value {
                Value::Object(map) => format!("an object with {} keys", map.len()),
                Value::Array(items) => format!("an array of {} items", items.len()),
                other => format!("a single {}", type_name(other)),
            };
            Ok(Output::with(
                format!("Valid JSON: {summary}, depth {depth}, {nodes} values"),
                json!({ "valid": true, "type": type_name(&value), "depth": depth, "nodes": nodes }),
            ))
        }
        Err(error) => {
            let problem = locate(text, &error);
            let mut message = format!(
                "Invalid JSON at line {}, column {}: {}",
                problem.line, problem.column, problem.message
            );
            if let Some(hint) = problem.hint {
                let _ = write!(message, "\nHint: {hint}");
            }
            let snippet = excerpt(text, problem.line, problem.column);
            if !snippet.is_empty() {
                let _ = write!(message, "\n\n{snippet}");
            }
            Ok(Output::with(
                message,
                json!({
                    "valid": false,
                    "line": problem.line,
                    "column": problem.column,
                    "message": problem.message,
                    "hint": problem.hint,
                }),
            ))
        }
    }
}

fn preview(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 60 {
        let cut: String = text.chars().take(57).collect();
        format!("{cut}...")
    } else {
        text
    }
}

fn node_label(value: &Value) -> String {
    match value {
        Value::Object(map) => format!(
            "object, {} {}, {}",
            map.len(),
            if map.len() == 1 { "key" } else { "keys" },
            human_bytes(value.to_string().len() as u64)
        ),
        Value::Array(items) => format!(
            "array, {} {}, {}",
            items.len(),
            if items.len() == 1 { "item" } else { "items" },
            human_bytes(value.to_string().len() as u64)
        ),
        Value::String(text) => format!(
            "string, {} {} = {}",
            text.chars().count(),
            if text.chars().count() == 1 {
                "char"
            } else {
                "chars"
            },
            preview(value)
        ),
        other => format!("{} = {other}", type_name(other)),
    }
}

struct TreeLimits {
    max_depth: usize,
    max_items: usize,
}

fn tree_lines(value: &Value, prefix: &str, depth: usize, limits: &TreeLimits, out: &mut String) {
    let children: Vec<(String, &Value)> = match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, child)| (key.clone(), child))
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, child)| (format!("[{index}]"), child))
            .collect(),
        _ => return,
    };
    if children.is_empty() {
        return;
    }
    if depth >= limits.max_depth {
        let _ = writeln!(out, "{prefix}`-- ...");
        return;
    }
    let shown = children.len().min(limits.max_items);
    for (index, (key, child)) in children.iter().take(shown).enumerate() {
        let last = index + 1 == shown && shown == children.len();
        let branch = if last { "`-- " } else { "|-- " };
        let _ = writeln!(out, "{prefix}{branch}{key}: {}", node_label(child));
        let next = format!("{prefix}{}", if last { "    " } else { "|   " });
        tree_lines(child, &next, depth + 1, limits, out);
    }
    if shown < children.len() {
        let _ = writeln!(out, "{prefix}`-- ... {} more", children.len() - shown);
    }
}

fn json_tree(args: &Args) -> Result<Output> {
    let value = parse_json(args.str("text")?)?;
    let limits = TreeLimits {
        max_depth: args.usize("max_depth")?,
        max_items: args.usize("max_items")?,
    };
    let mut out = format!("$: {}\n", node_label(&value));
    tree_lines(&value, "", 0, &limits, &mut out);
    let (depth, nodes) = depth_and_nodes(&value);
    let trimmed = out.trim_end().to_owned();
    Ok(Output::with(
        trimmed.clone(),
        json!({ "type": type_name(&value), "depth": depth, "nodes": nodes, "bytes": value.to_string().len(), "tree": trimmed }),
    ))
}

pub fn path_key(parent: &str, key: &str) -> String {
    let simple = !key.is_empty()
        && key
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    if simple {
        format!("{parent}.{key}")
    } else {
        format!(
            "{parent}[{}]",
            serde_json::to_string(key).unwrap_or_default()
        )
    }
}

fn diff(before: &Value, after: &Value, path: &str, changes: &mut Vec<Value>) {
    match (before, after) {
        (Value::Object(left), Value::Object(right)) => {
            for (key, value) in left {
                let child = path_key(path, key);
                match right.get(key) {
                    Some(other) => diff(value, other, &child, changes),
                    None => {
                        changes.push(json!({ "op": "removed", "path": child, "before": value }));
                    }
                }
            }
            for (key, value) in right {
                if !left.contains_key(key) {
                    changes.push(
                        json!({ "op": "added", "path": path_key(path, key), "after": value }),
                    );
                }
            }
        }
        (Value::Array(left), Value::Array(right)) => {
            for index in 0..left.len().max(right.len()) {
                let child = format!("{path}[{index}]");
                match (left.get(index), right.get(index)) {
                    (Some(a), Some(b)) => diff(a, b, &child, changes),
                    (Some(a), None) => {
                        changes.push(json!({ "op": "removed", "path": child, "before": a }));
                    }
                    (None, Some(b)) => {
                        changes.push(json!({ "op": "added", "path": child, "after": b }));
                    }
                    (None, None) => {}
                }
            }
        }
        (a, b) if a == b => {}
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => {}
        (a, b) => changes.push(json!({ "op": "changed", "path": path, "before": a, "after": b })),
    }
}

fn json_diff(args: &Args) -> Result<Output> {
    let before =
        parse_json(args.str("before")?).map_err(|error| invalid(format!("`before`: {error}")))?;
    let after =
        parse_json(args.str("after")?).map_err(|error| invalid(format!("`after`: {error}")))?;
    let mut changes = Vec::new();
    diff(&before, &after, "$", &mut changes);
    let count = |op: &str| changes.iter().filter(|change| change["op"] == op).count();
    let (added, removed, changed) = (count("added"), count("removed"), count("changed"));
    let text = if changes.is_empty() {
        "No differences".to_owned()
    } else {
        let mut lines: Vec<String> = changes
            .iter()
            .map(|change| {
                let path = change["path"].as_str().unwrap_or("$");
                match change["op"].as_str() {
                    Some("added") => format!("+ {path}: {}", preview(&change["after"])),
                    Some("removed") => format!("- {path}: {}", preview(&change["before"])),
                    _ => format!(
                        "~ {path}: {} -> {}",
                        preview(&change["before"]),
                        preview(&change["after"])
                    ),
                }
            })
            .collect();
        lines.push(format!(
            "\n{added} added, {removed} removed, {changed} changed"
        ));
        lines.join("\n")
    };
    Ok(Output::with(
        text,
        json!({
            "equal": changes.is_empty(),
            "added": added,
            "removed": removed,
            "changed": changed,
            "changes": changes,
        }),
    ))
}

fn flatten_into(
    value: &Value,
    prefix: &str,
    separator: &str,
    brackets: bool,
    out: &mut Map<String, Value>,
) {
    let join = |segment: &str, index: bool| {
        if prefix.is_empty() {
            if index && brackets {
                format!("[{segment}]")
            } else {
                segment.to_owned()
            }
        } else if index && brackets {
            format!("{prefix}[{segment}]")
        } else {
            format!("{prefix}{separator}{segment}")
        }
    };
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, child) in map {
                flatten_into(child, &join(key, false), separator, brackets, out);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for (index, child) in items.iter().enumerate() {
                flatten_into(
                    child,
                    &join(&index.to_string(), true),
                    separator,
                    brackets,
                    out,
                );
            }
        }
        other => drop(out.insert(prefix.to_owned(), other.clone())),
    }
}

pub fn flatten(value: &Value, separator: &str, brackets: bool) -> Map<String, Value> {
    let mut out = Map::new();
    match value {
        Value::Object(map) if map.is_empty() => {}
        Value::Array(items) if items.is_empty() => {}
        Value::Object(_) | Value::Array(_) => {
            flatten_into(value, "", separator, brackets, &mut out);
        }
        other => drop(out.insert(String::new(), other.clone())),
    }
    out
}

fn json_flatten(args: &Args) -> Result<Output> {
    let value = parse_json(args.str("text")?)?;
    if !value.is_object() && !value.is_array() {
        return Err(invalid("json-flatten needs a JSON object or array"));
    }
    let flat = flatten(&value, args.str("separator")?, args.bool("brackets"));
    let keys = flat.len();
    let result = serde_json::to_string_pretty(&Value::Object(flat))?;
    emit(args, result, "flat", "json", json!({ "keys": keys }))
}

#[derive(Debug, Clone, PartialEq)]
enum Segment {
    Key(String),
    Index(usize),
}

fn split_path(key: &str, separator: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    for part in key.split(separator) {
        let mut rest = part;
        let name_end = rest.find('[').unwrap_or(rest.len());
        let name = &rest[..name_end];
        rest = &rest[name_end..];
        let mut indexes = Vec::new();
        let mut valid = true;
        while let Some(inner) = rest.strip_prefix('[') {
            match inner.find(']') {
                Some(close) if inner[..close].parse::<usize>().is_ok() => {
                    indexes.push(inner[..close].parse::<usize>().unwrap_or(0));
                    rest = &inner[close + 1..];
                }
                _ => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid || !rest.is_empty() {
            segments.push(Segment::Key(part.to_owned()));
            continue;
        }
        if !name.is_empty() || indexes.is_empty() {
            segments.push(Segment::Key(name.to_owned()));
        }
        segments.extend(indexes.into_iter().map(Segment::Index));
    }
    segments
}

fn insert_path(target: &mut Value, segments: &[Segment], value: Value, key: &str) -> Result<()> {
    let Some((first, rest)) = segments.split_first() else {
        return Ok(());
    };
    let name = match first {
        Segment::Key(name) => name.clone(),
        Segment::Index(index) => index.to_string(),
    };
    let Value::Object(map) = target else {
        return Err(invalid(format!(
            "key `{key}` puts a child under a path that already holds a value"
        )));
    };
    if rest.is_empty() {
        if map
            .get(&name)
            .is_some_and(|existing| existing.as_object().is_some_and(|inner| !inner.is_empty()))
        {
            return Err(invalid(format!(
                "key `{key}` sets a value where other keys need an object"
            )));
        }
        drop(map.insert(name, value));
        return Ok(());
    }
    let child = map.entry(name).or_insert_with(|| Value::Object(Map::new()));
    insert_path(child, rest, value, key)
}

fn arrays_from_indexes(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let sequential = !map.is_empty()
                && map.keys().all(|key| {
                    key.parse::<usize>().is_ok() && (key == "0" || !key.starts_with('0'))
                })
                && {
                    let mut indexes: Vec<usize> =
                        map.keys().filter_map(|key| key.parse().ok()).collect();
                    indexes.sort_unstable();
                    indexes.iter().enumerate().all(|(i, n)| i == *n)
                };
            if sequential {
                let mut items: Vec<(usize, Value)> = map
                    .into_iter()
                    .filter_map(|(key, child)| {
                        key.parse::<usize>()
                            .ok()
                            .map(|index| (index, arrays_from_indexes(child)))
                    })
                    .collect();
                items.sort_by_key(|(index, _)| *index);
                Value::Array(items.into_iter().map(|(_, child)| child).collect())
            } else {
                Value::Object(
                    map.into_iter()
                        .map(|(key, child)| (key, arrays_from_indexes(child)))
                        .collect(),
                )
            }
        }
        other => other,
    }
}

pub fn unflatten(map: &Map<String, Value>, separator: &str) -> Result<Value> {
    let mut root = Value::Object(Map::new());
    for (key, value) in map {
        let segments = split_path(key, separator);
        insert_path(&mut root, &segments, value.clone(), key)?;
    }
    Ok(arrays_from_indexes(root))
}

fn json_unflatten(args: &Args) -> Result<Output> {
    let value = parse_json(args.str("text")?)?;
    let Value::Object(map) = value else {
        return Err(invalid(
            "json-unflatten needs a JSON object whose keys are paths",
        ));
    };
    let result = unflatten(&map, args.str("separator")?)?;
    let text = serde_json::to_string_pretty(&result)?;
    emit(args, text, "nested", "json", json!({ "keys": map.len() }))
}

fn json_escape(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    if args.str("mode")? == "escape" {
        let quoted = serde_json::to_string(text)?;
        let result = if args.bool("wrap") {
            quoted
        } else {
            quoted[1..quoted.len() - 1].to_owned()
        };
        return Ok(Output::text(result));
    }
    let trimmed = text.trim_end_matches(['\n', '\r']);
    let source = if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed.to_owned()
    } else {
        format!("\"{trimmed}\"")
    };
    let value: String = serde_json::from_str(&source).map_err(|error| {
        invalid(format!(
            "not a valid JSON string: {} near column {}",
            error_message(&error),
            error.column()
        ))
    })?;
    Ok(Output::text(value))
}

fn json_path(args: &Args) -> Result<Output> {
    let value = parse_json(args.str("text")?)?;
    let query = args.str("query")?;
    let path = serde_json_path::JsonPath::parse(query)
        .map_err(|error| invalid(format!("`query` is not valid JSONPath: {error}")))?;
    let located = path.query_located(&value);
    let count = located.len();
    let matches = if args.bool("paths") {
        Value::Array(
            located
                .iter()
                .map(|node| json!({ "path": node.location().to_string(), "value": node.node() }))
                .collect(),
        )
    } else {
        Value::Array(located.iter().map(|node| node.node().clone()).collect())
    };
    let text = serde_json::to_string_pretty(&matches)?;
    Ok(Output::with(
        text,
        json!({ "count": count, "matches": matches }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    #[test]
    fn written_format_reports_bytes_once() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.json");
        let written = run(
            "json-format",
            json!({ "text": "{\"a\":1}", "output": target.display().to_string() }),
        )
        .unwrap();
        assert!(written.data.get("bytes").is_none());
        assert_eq!(
            written.data["files"][0]["bytes"],
            std::fs::metadata(&target).unwrap().len()
        );
    }

    #[test]
    fn formats_and_minifies_preserving_numbers() {
        let input = "{\"b\": [1.50, 12345678901234567890123, {}], \"a\": {\"x\": \"q\\\"uote\"}}";
        let pretty = run("json-format", json!({ "text": input, "indent": 4 })).unwrap();
        assert_eq!(
            pretty.text,
            "{\n    \"b\": [\n        1.50,\n        12345678901234567890123,\n        {}\n    ],\n    \"a\": {\n        \"x\": \"q\\\"uote\"\n    }\n}"
        );
        let minified = run("json-format", json!({ "text": pretty.text, "indent": 0 })).unwrap();
        assert_eq!(
            minified.text,
            "{\"b\":[1.50,12345678901234567890123,{}],\"a\":{\"x\":\"q\\\"uote\"}}"
        );
        let tabs = run("json-format", json!({ "text": "[1]", "tabs": true })).unwrap();
        assert_eq!(tabs.text, "[\n\t1\n]");
    }

    #[test]
    fn sorts_keys_recursively() {
        let output = run(
            "json-format",
            json!({ "text": "{\"b\":1,\"a\":{\"z\":1,\"y\":[{\"d\":1,\"c\":2}]}}", "indent": 0, "sort_keys": true }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "{\"a\":{\"y\":[{\"c\":2,\"d\":1}],\"z\":1},\"b\":1}"
        );
    }

    #[test]
    fn validator_reports_position() {
        let output = run(
            "json-validate",
            json!({ "text": "{\n  \"a\": 1,\n  \"b\": 2,\n}" }),
        )
        .unwrap();
        assert_eq!(output.data["valid"], false);
        assert_eq!(output.data["line"], 4);
        assert_eq!(output.data["column"], 1);
        assert_eq!(output.data["message"], "trailing comma");
        let output = run("json-validate", json!({ "text": "{'a': 1}" })).unwrap();
        assert_eq!(output.data["line"], 1);
        assert_eq!(output.data["column"], 2);
        assert!(output.text.contains("double quotes"));
        let output = run("json-validate", json!({ "text": "[1, 2]" })).unwrap();
        assert_eq!(output.data["valid"], true);
        assert_eq!(
            output.text,
            "Valid JSON: an array of 2 items, depth 2, 3 values"
        );
        let error = run("json-format", json!({ "text": "{\"é\": tru}" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        assert!(error.to_string().contains("line 1, column 10"), "{error}");
    }

    #[test]
    fn draws_tree() {
        let output = run(
            "json-tree",
            json!({ "text": "{\"name\":\"Ada\",\"tags\":[1,true],\"x\":null}" }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "$: object, 3 keys, 39 B\n|-- name: string, 3 chars = \"Ada\"\n|-- tags: array, 2 items, 8 B\n|   |-- [0]: integer = 1\n|   `-- [1]: boolean = true\n`-- x: null = null"
        );
    }

    #[test]
    fn diffs_structures() {
        let output = run(
            "json-diff",
            json!({
                "before": "{\"a\":1,\"b\":{\"c\":[1,2,3]},\"weird key\":true}",
                "after": "{\"a\":2,\"b\":{\"c\":[1,2]},\"d\":\"x\",\"weird key\":true}",
            }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "~ $.a: 1 -> 2\n- $.b.c[2]: 3\n+ $.d: \"x\"\n\n1 added, 1 removed, 1 changed"
        );
        assert_eq!(output.data["equal"], false);
        let same = run("json-diff", json!({ "before": "[1.0]", "after": "[1]" })).unwrap();
        assert_eq!(same.data["equal"], true);
    }

    #[test]
    fn flatten_round_trip() {
        let input = json!({ "a": { "b": [1, { "c": "x" }], "e": {} }, "f": [], "g": null, "h": { "007": 1 } });
        let flat = flatten(&input, ".", true);
        assert_eq!(
            Value::Object(flat.clone()),
            json!({ "a.b[0]": 1, "a.b[1].c": "x", "a.e": {}, "f": [], "g": null, "h.007": 1 })
        );
        assert_eq!(unflatten(&flat, ".").unwrap(), input);
        let dotted = flatten(&input, "/", false);
        assert_eq!(dotted.get("a/b/1/c"), Some(&json!("x")));
        assert_eq!(unflatten(&dotted, "/").unwrap(), input);
        let clash = run("json-unflatten", json!({ "text": "{\"a\":1,\"a.b\":2}" })).unwrap_err();
        assert!(clash.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn escapes_both_ways() {
        let escaped = run("json-escape", json!({ "text": "say \"hi\"\n\tbye é" })).unwrap();
        assert_eq!(escaped.text, "say \\\"hi\\\"\\n\\tbye é");
        let back = run(
            "json-escape",
            json!({ "text": escaped.text, "mode": "unescape" }),
        )
        .unwrap();
        assert_eq!(back.text, "say \"hi\"\n\tbye é");
        let wrapped = run("json-escape", json!({ "text": "a", "wrap": true })).unwrap();
        assert_eq!(wrapped.text, "\"a\"");
        let unicode = run(
            "json-escape",
            json!({ "text": "\"\\u00e9\"", "mode": "unescape" }),
        )
        .unwrap();
        assert_eq!(unicode.text, "é");
    }

    #[test]
    fn queries_paths() {
        let doc = json!({ "store": { "book": [
            { "title": "A", "price": 8 },
            { "title": "B", "price": 12 },
            { "title": "C", "price": 5 }
        ] } })
        .to_string();
        let output = run(
            "json-path",
            json!({ "text": doc, "query": "$.store.book[?@.price < 10].title" }),
        )
        .unwrap();
        assert_eq!(output.data["matches"], json!(["A", "C"]));
        let located = run(
            "json-path",
            json!({ "text": doc, "query": "$..price", "paths": true }),
        )
        .unwrap();
        assert_eq!(located.data["count"], 3);
        assert_eq!(
            located.data["matches"][1]["path"],
            "$['store']['book'][1]['price']"
        );
        let bad = run("json-path", json!({ "text": doc, "query": "$[" })).unwrap_err();
        assert!(bad.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn json_edges() {
        assert_eq!(
            run("json-format", json!({ "text": "\u{feff}{\"é\":\"🚀\",\"n\":123456789012345678901234567890}", "indent": 0 }))
                .unwrap()
                .text,
            r#"{"é":"🚀","n":123456789012345678901234567890}"#
        );
        let surrogate = run(
            "json-escape",
            json!({ "text": "\"\\ud800\"", "mode": "unescape" }),
        )
        .unwrap_err();
        assert!(surrogate.downcast_ref::<crate::spec::Invalid>().is_some());
        assert_eq!(
            run(
                "json-escape",
                json!({ "text": "\"\\ud83d\\ude80\"", "mode": "unescape" })
            )
            .unwrap()
            .text,
            "🚀"
        );
        let query = run("json-path", json!({ "text": "{}", "query": "$[?" })).unwrap_err();
        assert!(query.downcast_ref::<crate::spec::Invalid>().is_some());
        assert_eq!(
            run("json-diff", json!({ "before": "[1,2,3]", "after": "[1]" }))
                .unwrap()
                .text,
            "- $[1]: 2\n- $[2]: 3\n\n0 added, 2 removed, 0 changed"
        );
        let mut deep = String::from("0");
        for _ in 0..120 {
            deep = format!("[{deep}]");
        }
        let valid = run("json-validate", json!({ "text": deep })).unwrap();
        assert!(
            valid.text.starts_with("Valid JSON: an array"),
            "{}",
            valid.text
        );
    }
}
