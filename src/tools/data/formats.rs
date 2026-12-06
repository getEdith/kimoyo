use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Map, Value, json};

use super::json::{flatten, indent_unit, parse_json, render, unflatten};
use super::{DATA_MAX, OUT, emit, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, text};
use crate::{aliases, examples, params};

const INDENT: Param = int("indent", "Spaces per JSON level; 0 writes one line", 0, 8).default("2");
const TYPED: Param = flag(
    "typed",
    "Turn unquoted numbers and true/false into JSON numbers and booleans",
);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "ndjson-json",
            Category::Data,
            "Convert NDJSON / JSON Lines to a JSON array, or a JSON array to one record per line",
            params![
                text("text", "JSON Lines, or a JSON array").pos().len(1, DATA_MAX),
                choice("to", "Target format; auto turns a JSON array into JSON Lines and anything else into a JSON array", &["auto", "json", "ndjson"]).default("auto"),
                INDENT,
                OUT,
            ],
            ndjson_json,
        )
        .writes()
        .examples(examples![
            example("JSON Lines to an array", r##"{"text":"{\"id\":1,\"name\":\"Ada\"}\n{\"id\":2,\"name\":\"Zoë\"}\n","indent":0}"##).expect(r#"[{"id":1,"name":"Ada"},{"id":2,"name":"Zoë"}]"#),
            example("Array to JSON Lines", r##"{"text":"[{\"id\":1},{\"id\":2},[3]]","to":"ndjson"}"##).expect("{\"id\":1}\n{\"id\":2}\n[3]"),
            example("Write a .ndjson file", r##"{"text_file":"{json}","to":"ndjson","output":"{out}/users.ndjson"}"##).expect("Wrote "),
        ])
        .aliases(aliases![
            alias("ndjson-to-json", "Convert NDJSON to a JSON array").preset(&[("to", "json")]),
            alias("jsonl-to-json", "Convert JSON Lines to a JSON array").preset(&[("to", "json")]),
            alias("json-to-ndjson", "Convert a JSON array to NDJSON").preset(&[("to", "ndjson")]),
            alias("json-to-jsonl", "Convert a JSON array to JSON Lines").preset(&[("to", "ndjson")]),
            alias("json-lines", "Convert between JSON Lines and JSON arrays"),
        ]),
        Tool::new(
            "ini-json",
            Category::Data,
            "Convert INI files to JSON or JSON to INI, with sections, quoted values and key[] arrays",
            params![
                text("text", "INI or JSON").pos().len(1, DATA_MAX),
                choice("to", "Target format; auto turns a JSON object into INI and anything else into JSON", &["auto", "json", "ini"]).default("auto"),
                TYPED,
                flag("nest_sections", "Split dotted section names like [server.http] into nested objects"),
                INDENT,
                OUT,
            ],
            ini_json,
        )
        .writes()
        .examples(examples![
            example("INI to JSON", r##"{"text":"name = demo\n\n[server]\nport = 8080\ntls = false\nhosts[] = a\nhosts[] = b\n","typed":true,"indent":0}"##).expect(r#"{"name":"demo","server":{"port":8080,"tls":false,"hosts":["a","b"]}}"#),
            example("JSON to INI", r##"{"text":"{\"title\":\"Demo; v2\",\"db\":{\"host\":\"localhost\",\"port\":5432}}"}"##).expect("title = \"Demo; v2\"\n\n[db]\nhost = localhost\nport = 5432"),
            example("Nested sections", r##"{"text":"[server.http]\nport = 80\n[server.https]\nport = 443\n","nest_sections":true,"typed":true,"indent":0}"##).expect(r#"{"server":{"http":{"port":80},"https":{"port":443}}}"#),
        ])
        .aliases(aliases![
            alias("ini-to-json", "Convert INI to JSON").preset(&[("to", "json")]),
            alias("json-to-ini", "Convert JSON to INI").preset(&[("to", "ini")]),
        ]),
        Tool::new(
            "env-json",
            Category::Data,
            "Convert .env files to JSON or JSON to .env, with quotes, multi-line values, export and ${VAR} expansion",
            params![
                text("text", ".env content or JSON").pos().len(1, DATA_MAX),
                choice("to", "Target format; auto turns a JSON object into .env and anything else into JSON", &["auto", "json", "env"]).default("auto"),
                flag("expand", "Expand ${VAR} and $VAR references to earlier keys in double-quoted and unquoted values"),
                flag("uppercase", "Uppercase keys when writing .env"),
                TYPED,
                INDENT,
                OUT,
            ],
            env_json,
        )
        .writes()
        .examples(examples![
            example("Parse a .env file", r##"{"text":"# app\nexport HOST=localhost\nPORT=8080 # web\nGREETING=\"Hello\\nWorld\"\nRAW='$HOME stays'\n","indent":0}"##).expect(r#"{"HOST":"localhost","PORT":"8080","GREETING":"Hello\nWorld","RAW":"$HOME stays"}"#),
            example("Expand references", r##"{"text":"HOST=db.local\nPORT=5432\nURL=postgres://${HOST}:$PORT/app\n","expand":true,"indent":0}"##).expect("postgres://db.local:5432/app"),
            example("JSON to .env", r##"{"text":"{\"db\":{\"host\":\"localhost\",\"password\":\"p@ss word\"},\"debug\":true}","uppercase":true}"##).expect("DB_HOST=localhost\nDB_PASSWORD=\"p@ss word\"\nDEBUG=true"),
        ])
        .aliases(aliases![
            alias("env-to-json", "Convert a .env file to JSON").preset(&[("to", "json")]),
            alias("dotenv-to-json", "Convert a .env file to JSON").preset(&[("to", "json")]),
            alias("json-to-env", "Convert JSON to a .env file").preset(&[("to", "env")]),
        ]),
        Tool::new(
            "properties-json",
            Category::Data,
            "Convert Java .properties files to JSON or JSON to .properties, with escapes, \\uXXXX and line continuations",
            params![
                text("text", ".properties content or JSON").pos().len(1, DATA_MAX),
                choice("to", "Target format; auto turns a JSON object into .properties and anything else into JSON", &["auto", "json", "properties"]).default("auto"),
                flag("nest", "Turn dotted keys like db.host into nested objects"),
                flag("ascii", "Escape non-ASCII characters as \\uXXXX when writing, for ISO-8859-1 readers"),
                TYPED,
                INDENT,
                OUT,
            ],
            properties_json,
        )
        .writes()
        .examples(examples![
            example("Parse .properties", r##"{"text":"# app\ndb.host = localhost\ndb.port: 5432\ngreeting = Gr\\u00fc\\u00dfe \\\n    aus Z\\u00fcrich\n","nest":true,"typed":true,"indent":0}"##).expect(r#"{"db":{"host":"localhost","port":5432},"greeting":"Grüße aus Zürich"}"#),
            example("JSON to .properties", r##"{"text":"{\"app\":{\"name\":\"Zoë's app\",\"tags\":[\"a\",\"b\"]},\"path\":\"C:\\\\temp\"}","ascii":true}"##).expect("app.name=Zo\\u00eb's app\napp.tags.0=a\napp.tags.1=b\npath=C:\\\\temp"),
        ])
        .aliases(aliases![
            alias("properties-to-json", "Convert Java .properties to JSON").preset(&[("to", "json")]),
            alias("json-to-properties", "Convert JSON to Java .properties").preset(&[("to", "properties")]),
        ]),
    ]
}

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn json_object_input(text: &str) -> bool {
    let trimmed = strip_bom(text).trim_start();
    trimmed.starts_with('{') && serde_json::from_str::<Value>(trimmed).is_ok_and(|v| v.is_object())
}

pub fn scalar(text: &str) -> Value {
    match text {
        "true" | "TRUE" | "True" => return Value::Bool(true),
        "false" | "FALSE" | "False" => return Value::Bool(false),
        _ => {}
    }
    if is_plain_number(text) {
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            let integer_form = !text.contains(['.', 'e', 'E']);
            if value.is_i64() || value.is_u64() || (!integer_form && value.is_f64()) {
                return value;
            }
        }
    }
    Value::String(text.to_owned())
}

pub fn is_plain_number(text: &str) -> bool {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let bytes = unsigned.as_bytes();
    let Some(first) = bytes.first() else {
        return false;
    };
    if !first.is_ascii_digit() || !bytes.last().is_some_and(u8::is_ascii_digit) {
        return false;
    }
    if bytes.len() > 1 && *first == b'0' && bytes[1].is_ascii_digit() {
        return false;
    }
    let mut seen_dot = false;
    let mut seen_exp = false;
    let mut previous = b'0';
    for &byte in bytes {
        match byte {
            b'0'..=b'9' => {}
            b'.' if !seen_dot && !seen_exp && previous.is_ascii_digit() => seen_dot = true,
            b'e' | b'E' if !seen_exp && previous.is_ascii_digit() => seen_exp = true,
            b'+' | b'-' if matches!(previous, b'e' | b'E') => {}
            _ => return false,
        }
        previous = byte;
    }
    true
}

fn ndjson_json(args: &Args) -> Result<Output> {
    let text = strip_bom(args.str("text")?);
    let to = match args.str("to")? {
        "auto" => {
            let trimmed = text.trim_start();
            if trimmed.starts_with('[')
                && serde_json::from_str::<Value>(trimmed).is_ok_and(|v| v.is_array())
            {
                "ndjson"
            } else {
                "json"
            }
        }
        other => other,
    };
    if to == "ndjson" {
        let value = parse_json(text)?;
        let items = match value {
            Value::Array(items) => items,
            other => vec![other],
        };
        let mut out = String::new();
        for item in &items {
            out.push_str(&serde_json::to_string(item)?);
            out.push('\n');
        }
        let result = out.trim_end_matches('\n').to_owned();
        return emit(
            args,
            result,
            "data",
            "ndjson",
            json!({ "records": items.len() }),
        );
    }
    let mut items = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line).map_err(|error| {
            let message = error.to_string();
            let message = message
                .rfind(" at line ")
                .map_or(message.as_str(), |at| &message[..at])
                .to_owned();
            invalid(format!(
                "line {}: invalid JSON at column {}: {message}",
                index + 1,
                error.column()
            ))
        })?;
        items.push(value);
    }
    let count = items.len();
    let result = render(&Value::Array(items), indent_unit(args)?.as_deref())?;
    emit(args, result, "data", "json", json!({ "records": count }))
}

fn insert_value(
    target: &mut Map<String, Value>,
    key: &str,
    value: Value,
    line: usize,
) -> Result<()> {
    if let Some(name) = key.strip_suffix("[]") {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid(format!("line {line}: empty key")));
        }
        match target
            .entry(name.to_owned())
            .or_insert_with(|| Value::Array(Vec::new()))
        {
            Value::Array(items) => items.push(value),
            _ => {
                return Err(invalid(format!(
                    "line {line}: `{name}[]` adds to an array, but `{name}` already holds a single value"
                )));
            }
        }
        return Ok(());
    }
    drop(target.insert(key.to_owned(), value));
    Ok(())
}

fn unescape_quoted(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some(other @ ('\\' | '"' | '\'' | '$')) => out.push(other),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn strip_inline_comment(value: &str) -> &str {
    let bytes = value.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if (*byte == b';' || *byte == b'#')
            && (index == 0 || bytes[index - 1] == b' ' || bytes[index - 1] == b'\t')
        {
            return value[..index].trim_end();
        }
    }
    value
}

fn closing_quote(text: &str, quote: char, escapes: bool) -> Option<usize> {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if escapes && c == '\\' {
            escaped = true;
        } else if c == quote {
            return Some(index);
        }
    }
    None
}

fn ini_value(raw: &str, typed: bool) -> Value {
    let raw = raw.trim();
    for (quote, escapes) in [('"', true), ('\'', false)] {
        if !raw.starts_with(quote) {
            continue;
        }
        if let Some(end) = closing_quote(raw, quote, escapes) {
            let rest = raw[end + 1..].trim_start();
            if rest.is_empty() || rest.starts_with(';') || rest.starts_with('#') {
                let inner = &raw[1..end];
                return Value::String(if escapes {
                    unescape_quoted(inner)
                } else {
                    inner.to_owned()
                });
            }
        }
    }
    let value = strip_inline_comment(raw);
    if typed {
        scalar(value)
    } else {
        Value::String(value.to_owned())
    }
}

fn section_target<'a>(
    root: &'a mut Map<String, Value>,
    name: &str,
    nest: bool,
    line: usize,
) -> Result<&'a mut Map<String, Value>> {
    let parts: Vec<&str> = if nest {
        name.split('.').map(str::trim).collect()
    } else {
        vec![name]
    };
    let mut current = root;
    for part in parts {
        if part.is_empty() {
            return Err(invalid(format!(
                "line {line}: empty section name in [{name}]"
            )));
        }
        let slot = current
            .entry(part.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        current = match slot {
            Value::Object(map) => map,
            _ => {
                return Err(invalid(format!(
                    "line {line}: section [{name}] clashes with the key `{part}`"
                )));
            }
        };
    }
    Ok(current)
}

pub fn parse_ini(text: &str, typed: bool, nest: bool) -> Result<Map<String, Value>> {
    let mut root = Map::new();
    let mut section: Option<String> = None;
    for (index, raw) in strip_bom(text).lines().enumerate() {
        let line_number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(close) = rest.find(']') else {
                return Err(invalid(format!(
                    "line {line_number}: section header is missing its closing ]"
                )));
            };
            let after = rest[close + 1..].trim();
            if !after.is_empty() && !after.starts_with(';') && !after.starts_with('#') {
                return Err(invalid(format!(
                    "line {line_number}: unexpected text after the section header"
                )));
            }
            let name = rest[..close].trim();
            if name.is_empty() {
                return Err(invalid(format!("line {line_number}: empty section name")));
            }
            section_target(&mut root, name, nest, line_number)?;
            section = Some(name.to_owned());
            continue;
        }
        let split = line.find(['=', ':']).ok_or_else(|| {
            invalid(format!(
                "line {line_number}: expected `key = value` or a [section], found `{}`",
                line.chars().take(60).collect::<String>()
            ))
        })?;
        let key = line[..split].trim();
        if key.is_empty() {
            return Err(invalid(format!("line {line_number}: empty key")));
        }
        let value = ini_value(&line[split + 1..], typed);
        let target = match &section {
            Some(name) => section_target(&mut root, name, nest, line_number)?,
            None => &mut root,
        };
        insert_value(target, key, value, line_number)?;
    }
    Ok(root)
}

fn quote_double(text: &str, escape_dollar: bool) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if escape_dollar => out.push_str("\\$"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn ini_scalar(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => {
            let needs_quotes = text.trim() != text
                || text.contains([';', '#', '\n', '\r', '\t', '\\'])
                || text.starts_with(['"', '\''])
                || text.chars().any(char::is_control);
            if needs_quotes {
                quote_double(text, false)
            } else {
                text.clone()
            }
        }
        Value::Array(_) | Value::Object(_) => quote_double(&value.to_string(), false),
        other => other.to_string(),
    }
}

fn ini_key(key: &str) -> Result<&str> {
    if key.is_empty()
        || key.trim() != key
        || key.contains(['=', ':', '[', ']', '\n', '\r'])
        || key.starts_with([';', '#'])
    {
        return Err(invalid(format!("the key `{key}` cannot be written to INI")));
    }
    Ok(key)
}

fn ini_entries(map: &Map<String, Value>, out: &mut String) -> Result<()> {
    for (key, value) in map {
        match value {
            Value::Object(_) => {}
            Value::Array(items) => {
                let key = ini_key(key)?;
                for item in items {
                    let _ = writeln!(out, "{key}[] = {}", ini_scalar(item));
                }
            }
            other => {
                let _ = writeln!(out, "{} = {}", ini_key(key)?, ini_scalar(other));
            }
        }
    }
    Ok(())
}

fn ini_sections(prefix: &str, map: &Map<String, Value>, out: &mut String) -> Result<()> {
    for (key, value) in map {
        let Value::Object(child) = value else {
            continue;
        };
        let key = ini_key(key)?;
        let name = if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}.{key}")
        };
        let has_entries = child.values().any(|value| !value.is_object());
        let has_sections = child.values().any(Value::is_object);
        if has_entries || !has_sections {
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = writeln!(out, "[{name}]");
            ini_entries(child, out)?;
        }
        ini_sections(&name, child, out)?;
    }
    Ok(())
}

pub fn write_ini(map: &Map<String, Value>) -> Result<String> {
    let mut out = String::new();
    ini_entries(map, &mut out)?;
    ini_sections("", map, &mut out)?;
    Ok(out.trim_end().to_owned())
}

fn top_object(text: &str, format: &str) -> Result<Map<String, Value>> {
    match parse_json(text)? {
        Value::Object(map) => Ok(map),
        _ => Err(invalid(format!(
            "{format} needs a JSON object at the top level"
        ))),
    }
}

fn ini_json(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let to = match args.str("to")? {
        "auto" if json_object_input(text) => "ini",
        "auto" => "json",
        other => other,
    };
    if to == "ini" {
        let map = top_object(text, "INI")?;
        let result = write_ini(&map)?;
        let keys = map.len();
        return emit(args, result, "data", "ini", json!({ "keys": keys }));
    }
    let map = parse_ini(text, args.bool("typed"), args.bool("nest_sections"))?;
    let keys = map.len();
    let result = render(&Value::Object(map), indent_unit(args)?.as_deref())?;
    emit(args, result, "data", "json", json!({ "keys": keys }))
}

fn valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn expand_refs(value: &str, known: &Map<String, Value>) -> String {
    let lookup = |name: &str| -> Option<String> {
        known.get(name).map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    };
    let mut out = String::with_capacity(value.len());
    let chars: Vec<char> = value.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '\u{0}' {
            out.push('$');
            index += 1;
            continue;
        }
        if c != '$' {
            out.push(c);
            index += 1;
            continue;
        }
        if chars.get(index + 1) == Some(&'{') {
            if let Some(close) = chars[index + 2..].iter().position(|c| *c == '}') {
                let inner: String = chars[index + 2..index + 2 + close].iter().collect();
                let (name, fallback) = match inner.split_once(":-") {
                    Some((name, fallback)) => (name.to_owned(), Some(fallback.to_owned())),
                    None => (inner.clone(), None),
                };
                let resolved = lookup(&name)
                    .filter(|text| !text.is_empty() || fallback.is_none())
                    .or(fallback)
                    .unwrap_or_default();
                out.push_str(&resolved);
                index += close + 3;
                continue;
            }
        }
        let name: String = chars[index + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == '_')
            .collect();
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            out.push('$');
            index += 1;
            continue;
        }
        out.push_str(&lookup(&name).unwrap_or_default());
        index += 1 + name.chars().count();
    }
    out
}

struct EnvValue {
    text: String,
    quoted: bool,
    expandable: bool,
}

fn env_double(chars: &[char], start: usize, line: usize) -> Result<(String, usize)> {
    let mut out = String::new();
    let mut index = start;
    while index < chars.len() {
        match chars[index] {
            '"' => return Ok((out, index + 1)),
            '\\' => {
                index += 1;
                match chars.get(index) {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('$') => out.push('\u{0}'),
                    Some(other @ ('\\' | '"' | '\'' | '`')) => out.push(*other),
                    Some(other) => {
                        out.push('\\');
                        out.push(*other);
                    }
                    None => out.push('\\'),
                }
            }
            other => out.push(other),
        }
        index += 1;
    }
    Err(invalid(format!(
        "line {line}: the double-quoted value never closes"
    )))
}

fn env_single(chars: &[char], start: usize, quote: char, line: usize) -> Result<(String, usize)> {
    chars[start..]
        .iter()
        .position(|c| *c == quote)
        .map(|end| (chars[start..start + end].iter().collect(), start + end + 1))
        .ok_or_else(|| {
            invalid(format!(
                "line {line}: the {quote}-quoted value never closes"
            ))
        })
}

pub fn parse_env(text: &str, expand: bool, typed: bool) -> Result<Map<String, Value>> {
    let chars: Vec<char> = strip_bom(text).chars().collect();
    let mut map = Map::new();
    let mut index = 0;
    let mut line = 1;
    let count_lines =
        |from: usize, to: usize| chars[from..to].iter().filter(|c| **c == '\n').count();
    while index < chars.len() {
        let line_end = chars[index..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(chars.len(), |offset| index + offset);
        let raw: String = chars[index..line_end].iter().collect();
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            index = line_end + 1;
            line += 1;
            continue;
        }
        let leading = raw.chars().take_while(|c| c.is_whitespace()).count();
        let mut cursor = index + leading;
        let body: String = chars[cursor..line_end].iter().collect();
        if let Some(rest) = body.strip_prefix("export") {
            if rest.starts_with([' ', '\t']) {
                cursor += 6 + rest.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            }
        }
        let Some(equals) = chars[cursor..line_end].iter().position(|c| *c == '=') else {
            return Err(invalid(format!(
                "line {line}: expected KEY=value, found `{}`",
                trimmed.chars().take(60).collect::<String>()
            )));
        };
        let key: String = chars[cursor..cursor + equals].iter().collect();
        let key = key.trim().to_owned();
        if !valid_env_key(&key) {
            return Err(invalid(format!(
                "line {line}: `{key}` is not a valid variable name"
            )));
        }
        cursor += equals + 1;
        while cursor < line_end && matches!(chars[cursor], ' ' | '\t') {
            cursor += 1;
        }
        let start_line = line;
        let (value, after) = match chars.get(cursor) {
            Some('"') => {
                let (text, after) = env_double(&chars, cursor + 1, start_line)?;
                (
                    EnvValue {
                        text,
                        quoted: true,
                        expandable: true,
                    },
                    after,
                )
            }
            Some(quote @ ('\'' | '`')) => {
                let (text, after) = env_single(&chars, cursor + 1, *quote, start_line)?;
                (
                    EnvValue {
                        text,
                        quoted: true,
                        expandable: false,
                    },
                    after,
                )
            }
            _ => {
                let rest: String = chars[cursor..line_end].iter().collect();
                let cut = if rest.starts_with('#') {
                    ""
                } else {
                    strip_env_comment(&rest)
                };
                (
                    EnvValue {
                        text: cut.trim().to_owned(),
                        quoted: false,
                        expandable: true,
                    },
                    line_end,
                )
            }
        };
        let tail_end = chars[after.min(chars.len())..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(chars.len(), |offset| after + offset);
        let tail: String = chars[after.min(chars.len())..tail_end].iter().collect();
        let tail = tail.trim();
        if !tail.is_empty() && !tail.starts_with('#') {
            return Err(invalid(format!(
                "line {}: unexpected text after the closing quote",
                start_line + count_lines(index, after.min(chars.len()))
            )));
        }
        let mut text = value.text;
        if expand && value.expandable {
            text = expand_refs(&text, &map);
        } else {
            text = text.replace('\u{0}', "$");
        }
        let json_value = if typed && !value.quoted {
            scalar(&text)
        } else {
            Value::String(text)
        };
        drop(map.insert(key, json_value));
        line += count_lines(index, tail_end.min(chars.len())) + 1;
        index = tail_end + 1;
    }
    Ok(map)
}

fn strip_env_comment(value: &str) -> &str {
    let bytes = value.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'#' && index > 0 && matches!(bytes[index - 1], b' ' | b'\t') {
            return &value[..index];
        }
    }
    value
}

fn env_key(raw: &str, uppercase: bool) -> String {
    let mut key: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if key.is_empty() || key.starts_with(|c: char| c.is_ascii_digit()) {
        key.insert(0, '_');
    }
    if uppercase {
        key.make_ascii_uppercase();
    }
    key
}

fn env_flatten(prefix: &str, value: &Value, out: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, child) in map {
                let name = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}_{key}")
                };
                env_flatten(&name, child, out);
            }
        }
        other => out.push((prefix.to_owned(), other.clone())),
    }
}

fn env_scalar(value: &Value) -> String {
    let text = match value {
        Value::Null => return String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let plain = text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_./:@,+%=-".contains(c));
    if plain {
        text
    } else {
        quote_double(&text, true)
    }
}

pub fn write_env(map: &Map<String, Value>, uppercase: bool) -> Result<String> {
    let mut entries = Vec::new();
    for (key, value) in map {
        env_flatten(key, value, &mut entries);
    }
    let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut out = String::new();
    for (raw, value) in entries {
        let key = env_key(&raw, uppercase);
        if let Some(previous) = seen.insert(key.clone(), raw.clone()) {
            return Err(invalid(format!(
                "`{previous}` and `{raw}` would both become {key}"
            )));
        }
        let _ = writeln!(out, "{key}={}", env_scalar(&value));
    }
    Ok(out.trim_end().to_owned())
}

fn env_json(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let to = match args.str("to")? {
        "auto" if json_object_input(text) => "env",
        "auto" => "json",
        other => other,
    };
    if to == "env" {
        let map = top_object(text, ".env")?;
        let result = write_env(&map, args.bool("uppercase"))?;
        let keys = result.lines().count();
        return emit(args, result, "data", "env", json!({ "keys": keys }));
    }
    let map = parse_env(text, args.bool("expand"), args.bool("typed"))?;
    let keys = map.len();
    let result = render(&Value::Object(map), indent_unit(args)?.as_deref())?;
    emit(args, result, "data", "json", json!({ "keys": keys }))
}

fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for (index, raw) in strip_bom(text).split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let piece = raw.trim_start_matches([' ', '\t', '\u{c}']);
        let (number, mut buffer) = if let Some(open) = current.take() {
            open
        } else {
            if piece.is_empty() || piece.starts_with('#') || piece.starts_with('!') {
                continue;
            }
            (index + 1, String::new())
        };
        let trailing = piece.chars().rev().take_while(|c| *c == '\\').count();
        if trailing % 2 == 1 {
            buffer.push_str(&piece[..piece.len() - 1]);
            current = Some((number, buffer));
        } else {
            buffer.push_str(piece);
            out.push((number, buffer));
        }
    }
    if let Some(open) = current {
        out.push(open);
    }
    out
}

fn push_char(out: &mut String, pending_high: &mut Option<u32>, c: char) {
    if pending_high.take().is_some() {
        out.push('\u{fffd}');
    }
    out.push(c);
}

fn unescape_properties(raw: &str, line: usize) -> Result<String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    let mut pending_high: Option<u32> = None;
    while let Some(c) = chars.next() {
        if c != '\\' {
            push_char(&mut out, &mut pending_high, c);
            continue;
        }
        let Some(next) = chars.next() else {
            break;
        };
        let decoded = match next {
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            'f' => '\u{c}',
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                let code = (hex.len() == 4)
                    .then(|| u32::from_str_radix(&hex, 16).ok())
                    .flatten()
                    .ok_or_else(|| invalid(format!("line {line}: malformed \\u{hex} escape")))?;
                if (0xD800..0xDC00).contains(&code) {
                    if pending_high.replace(code).is_some() {
                        out.push('\u{fffd}');
                    }
                    continue;
                }
                if (0xDC00..0xE000).contains(&code) {
                    let combined = pending_high
                        .take()
                        .and_then(|high| {
                            char::from_u32(0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00))
                        })
                        .unwrap_or('\u{fffd}');
                    out.push(combined);
                    continue;
                }
                char::from_u32(code).unwrap_or('\u{fffd}')
            }
            other => other,
        };
        push_char(&mut out, &mut pending_high, decoded);
    }
    if pending_high.is_some() {
        out.push('\u{fffd}');
    }
    Ok(out)
}

pub fn parse_properties(text: &str, typed: bool, nest: bool) -> Result<Value> {
    let mut map = Map::new();
    for (line, logical) in logical_lines(text) {
        let mut key_end = logical.len();
        let mut escaped = false;
        for (index, c) in logical.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '=' | ':' | ' ' | '\t' | '\u{c}' => {
                    key_end = index;
                    break;
                }
                _ => {}
            }
        }
        let key = unescape_properties(&logical[..key_end], line)?;
        let mut rest = logical[key_end..].trim_start_matches([' ', '\t', '\u{c}']);
        if let Some(after) = rest.strip_prefix(['=', ':']) {
            rest = after.trim_start_matches([' ', '\t', '\u{c}']);
        }
        let value = unescape_properties(rest, line)?;
        let value = if typed {
            scalar(&value)
        } else {
            Value::String(value)
        };
        drop(map.insert(key, value));
    }
    if nest {
        unflatten(&map, ".")
    } else {
        Ok(Value::Object(map))
    }
}

fn escape_properties(text: &str, is_key: bool, ascii: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, c) in text.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            ' ' if is_key || index == 0 => out.push_str("\\ "),
            '=' | ':' | '#' | '!' if is_key => {
                out.push('\\');
                out.push(c);
            }
            '#' | '!' if index == 0 => {
                out.push('\\');
                out.push(c);
            }
            c if (ascii && !c.is_ascii()) || c.is_control() => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            other => out.push(other),
        }
    }
    out
}

pub fn write_properties(value: &Value, ascii: bool) -> String {
    let flat = flatten(value, ".", false);
    let mut out = String::new();
    for (key, leaf) in &flat {
        let text = match leaf {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let _ = writeln!(
            out,
            "{}={}",
            escape_properties(key, true, ascii),
            escape_properties(&text, false, ascii)
        );
    }
    out.trim_end_matches('\n').to_owned()
}

fn properties_json(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let to = match args.str("to")? {
        "auto" if json_object_input(text) => "properties",
        "auto" => "json",
        other => other,
    };
    if to == "properties" {
        let map = top_object(text, ".properties")?;
        let value = Value::Object(map);
        let result = write_properties(&value, args.bool("ascii"));
        let keys = flatten(&value, ".", false).len();
        return emit(args, result, "data", "properties", json!({ "keys": keys }));
    }
    let value = parse_properties(text, args.bool("typed"), args.bool("nest"))?;
    let keys = value.as_object().map_or(0, Map::len);
    let result = render(&value, indent_unit(args)?.as_deref())?;
    emit(args, result, "data", "json", json!({ "keys": keys }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    fn is_invalid(error: &anyhow::Error) -> bool {
        error.downcast_ref::<crate::spec::Invalid>().is_some()
    }

    #[test]
    fn ndjson_both_ways() {
        let lines = "\u{feff}{\"a\":1}\r\n\r\n{\"b\":\"Zoë 🎉\"}\n  [1,2]  \n";
        let json_out = run("ndjson-json", json!({ "text": lines, "indent": 0 })).unwrap();
        assert_eq!(json_out.text, "[{\"a\":1},{\"b\":\"Zoë 🎉\"},[1,2]]");
        assert_eq!(json_out.data["records"], 3);
        let back = run("ndjson-json", json!({ "text": json_out.text })).unwrap();
        assert_eq!(back.text, "{\"a\":1}\n{\"b\":\"Zoë 🎉\"}\n[1,2]");
        let single = run(
            "json-to-ndjson",
            json!({ "text": "{\"x\":[1,{\"y\":null}]}" }),
        )
        .unwrap();
        assert_eq!(single.text, "{\"x\":[1,{\"y\":null}]}");
        let empty = run("json-to-ndjson", json!({ "text": "[]" })).unwrap();
        assert_eq!(empty.text, "");
        let pretty = run("ndjson-to-json", json!({ "text": "{\"a\":1}" })).unwrap();
        assert_eq!(pretty.text, "[\n  {\n    \"a\": 1\n  }\n]");
        let huge = run(
            "ndjson-to-json",
            json!({ "text": "18446744073709551615\n-9223372036854775808", "indent": 0 }),
        )
        .unwrap();
        assert_eq!(huge.text, "[18446744073709551615,-9223372036854775808]");
    }

    #[test]
    fn ndjson_errors_name_the_line() {
        let error = run(
            "ndjson-to-json",
            json!({ "text": "{\"a\":1}\n{\"a\":2,}\n" }),
        )
        .unwrap_err();
        assert!(is_invalid(&error));
        assert!(
            error.to_string().starts_with("line 2: invalid JSON"),
            "{error}"
        );
        let blank = run("ndjson-to-json", json!({ "text": "\n \n", "indent": 0 })).unwrap();
        assert_eq!(blank.text, "[]");
        let bad_array = run("json-to-ndjson", json!({ "text": "[1," })).unwrap_err();
        assert!(is_invalid(&bad_array));
    }

    #[test]
    fn ini_parsing() {
        let ini = "\u{feff}; comment\nroot = top\n[db]\nhost = \"local host\" ; why\nport = 5432\nurl = http://x.com/#frag\nnote = a ; trailing\nempty =\npath = 'C:\\temp'\nratio: 0.5\nzip = 007\nlist[] = 1\nlist[] = two\n[db]\nextra = yes\n";
        let map = parse_ini(ini, true, false).unwrap();
        assert_eq!(
            Value::Object(map),
            json!({ "root": "top", "db": { "host": "local host", "port": 5432, "url": "http://x.com/#frag", "note": "a", "empty": "", "path": "C:\\temp", "ratio": 0.5, "zip": "007", "list": [1, "two"], "extra": "yes" } })
        );
        let untyped = parse_ini("a = 1\nb = true", false, false).unwrap();
        assert_eq!(Value::Object(untyped), json!({ "a": "1", "b": "true" }));
    }

    #[test]
    fn ini_errors() {
        for (bad, message) in [
            (
                "[open\na=1",
                "line 1: section header is missing its closing ]",
            ),
            ("[]\n", "line 1: empty section name"),
            (
                "just text",
                "line 1: expected `key = value` or a [section], found `just text`",
            ),
            ("= 1", "line 1: empty key"),
            (
                "a = 1\na[] = 2",
                "line 2: `a[]` adds to an array, but `a` already holds a single value",
            ),
            (
                "a = 1\n[a]\n",
                "line 2: section [a] clashes with the key `a`",
            ),
        ] {
            let error = parse_ini(bad, false, false).unwrap_err();
            assert!(is_invalid(&error));
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn ini_round_trip() {
        let original = json!({
            "name": "Zoë",
            "tags": ["a", "b; c"],
            "server": { "port": 8080, "host": " padded ", "http": { "enabled": true } },
            "only": { "nested": { "deep": 1 } }
        });
        let ini = write_ini(original.as_object().unwrap()).unwrap();
        assert_eq!(
            ini,
            "name = Zoë\ntags[] = a\ntags[] = \"b; c\"\n\n[server]\nport = 8080\nhost = \" padded \"\n\n[server.http]\nenabled = true\n\n[only.nested]\ndeep = 1"
        );
        let back = parse_ini(&ini, true, true).unwrap();
        assert_eq!(Value::Object(back), original);
        let bad = write_ini(json!({ "a=b": 1 }).as_object().unwrap()).unwrap_err();
        assert_eq!(bad.to_string(), "the key `a=b` cannot be written to INI");
        let not_object = run("json-to-ini", json!({ "text": "[1]" })).unwrap_err();
        assert_eq!(
            not_object.to_string(),
            "INI needs a JSON object at the top level"
        );
    }

    #[test]
    fn env_parsing() {
        let env = "\u{feff}# header\r\nexport A=1\r\nB = two words # comment\nC=\"multi\nline \\\"q\\\" \\$A\"\nD='single $A # not comment'\nE=`tick`\nF=\nG=#nothing\nH=x#y\nI=${A}-$B-${MISSING:-fallback}-$\n";
        let plain = parse_env(env, false, false).unwrap();
        assert_eq!(
            Value::Object(plain),
            json!({ "A": "1", "B": "two words", "C": "multi\nline \"q\" $A", "D": "single $A # not comment", "E": "tick", "F": "", "G": "", "H": "x#y", "I": "${A}-$B-${MISSING:-fallback}-$" })
        );
        let expanded = parse_env(env, true, true).unwrap();
        assert_eq!(expanded["A"], json!(1));
        assert_eq!(expanded["C"], json!("multi\nline \"q\" $A"));
        assert_eq!(expanded["D"], json!("single $A # not comment"));
        assert_eq!(expanded["I"], json!("1-two words-fallback-$"));
    }

    #[test]
    fn env_errors() {
        for (bad, message) in [
            (
                "A=1\nnot a pair",
                "line 2: expected KEY=value, found `not a pair`",
            ),
            ("1A=x", "line 1: `1A` is not a valid variable name"),
            (
                "A=\"open\nstill",
                "line 1: the double-quoted value never closes",
            ),
            ("A='open", "line 1: the '-quoted value never closes"),
            (
                "A=1\nB=\"x\nY\" junk",
                "line 3: unexpected text after the closing quote",
            ),
        ] {
            let error = parse_env(bad, false, false).unwrap_err();
            assert!(is_invalid(&error));
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn env_round_trip() {
        let original = json!({ "db": { "host": "h", "pass": "p w\"$x\n" }, "n": 3, "ok": false, "none": null, "list": [1, 2], "ünï-code": "日本" });
        let text = write_env(original.as_object().unwrap(), true).unwrap();
        assert_eq!(
            text,
            "DB_HOST=h\nDB_PASS=\"p w\\\"\\$x\\n\"\nN=3\nOK=false\nNONE=\nLIST=\"[1,2]\"\n_N__CODE=\"日本\""
        );
        let back = parse_env(&text, true, false).unwrap();
        assert_eq!(back["DB_PASS"], json!("p w\"$x\n"));
        assert_eq!(back["_N__CODE"], json!("日本"));
        let clash =
            write_env(json!({ "a-b": 1, "a_b": 2 }).as_object().unwrap(), false).unwrap_err();
        assert_eq!(clash.to_string(), "`a-b` and `a_b` would both become a_b");
    }

    #[test]
    fn properties_parsing() {
        let text = "# c\n! c2\nkey1=value1\nkey2 : value2\nkey3 value3\n  spaced\\ key = v\\\n    continued \\\\\nunicode=\\u00e9\\uD83C\\uDF89\ntab=a\\tb\nempty\ncolon\\:key=x\r\nlast=end\\";
        let value = parse_properties(text, false, false).unwrap();
        assert_eq!(
            value,
            json!({ "key1": "value1", "key2": "value2", "key3": "value3", "spaced key": "vcontinued \\", "unicode": "é🎉", "tab": "a\tb", "empty": "", "colon:key": "x", "last": "end" })
        );
        let bad = parse_properties("a=\\u12", false, false).unwrap_err();
        assert!(is_invalid(&bad));
        assert_eq!(bad.to_string(), "line 1: malformed \\u12 escape");
        let nested = parse_properties("a.b=1\na.c=x", true, true).unwrap();
        assert_eq!(nested, json!({ "a": { "b": 1, "c": "x" } }));
    }

    #[test]
    fn properties_round_trip() {
        let original =
            json!({ "a b": " lead", "k=v": "#hash", "emoji": "🎉", "path": "C:\\x", "n": 1.5 });
        let ascii = write_properties(&original, true);
        assert_eq!(
            ascii,
            "a\\ b=\\ lead\nk\\=v=\\#hash\nemoji=\\ud83c\\udf89\npath=C:\\\\x\nn=1.5"
        );
        let back = parse_properties(&ascii, true, false).unwrap();
        assert_eq!(back, original);
        let utf8 = write_properties(&json!({ "e": "é" }), false);
        assert_eq!(utf8, "e=é");
    }

    #[test]
    fn scalars() {
        assert_eq!(scalar("42"), json!(42));
        assert_eq!(scalar("-1.5e3"), json!(-1500.0));
        assert_eq!(scalar("007"), json!("007"));
        assert_eq!(scalar("1."), json!("1."));
        assert_eq!(scalar("1e"), json!("1e"));
        assert_eq!(scalar("0"), json!(0));
        assert_eq!(scalar(""), json!(""));
        assert_eq!(scalar("TRUE"), json!(true));
        assert_eq!(scalar("1e999"), json!("1e999"));
        assert_eq!(
            scalar("99999999999999999999"),
            json!("99999999999999999999")
        );
    }
}
