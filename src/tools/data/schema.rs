use std::collections::HashMap;
use std::fmt::Write as _;

use anyhow::Result;
use heck::ToUpperCamelCase;
use serde_json::{Map, Value, json};

use super::json::parse_samples;
use super::{DATA_MAX, OUT, emit};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, short, text};
use crate::{aliases, examples, params};

const SAMPLES_IN: Param = text(
    "text",
    "A JSON sample; JSON Lines or several concatenated documents count as separate samples",
)
.pos()
.len(1, DATA_MAX);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "json-schema",
            Category::Data,
            "Generate a JSON Schema (draft 2020-12) from one or more JSON samples",
            params![
                SAMPLES_IN,
                flag("each", "Treat the items of a top-level array as separate samples"),
                short("title", "Schema title").len(1, 200).optional(),
                flag("no_formats", "Do not detect string formats like date-time, email, uri and uuid"),
                OUT,
            ],
            json_schema,
        )
        .examples(examples![
            example("Schema with formats and a title", r##"{"text":"{\"id\":1,\"email\":\"a@b.co\",\"tags\":[\"x\"]}","title":"User"}"##).expect("\"format\": \"email\""),
            example("Each array item is a sample", r##"{"text":"[{\"id\":1,\"name\":\"a\"},{\"id\":2}]","each":true}"##).expect("\"required\": [\n    \"id\"\n  ]"),
            example("Schema of a file into a file", r##"{"text_file":"{json}","output":"{out}/schema.json"}"##).expect("Wrote "),
        ])
        .writes()
        .aliases(aliases![alias("json-schema-generator", "Infer a JSON Schema from sample data")]),
        Tool::new(
            "json-to-typescript",
            Category::Developer,
            "Generate TypeScript interfaces from JSON samples, with optional fields and union types",
            params![
                SAMPLES_IN,
                short("root", "Name of the top-level type").len(1, 100).default("Root"),
                choice("style", "Declare object shapes as interfaces or type aliases", &["interface", "type"]).default("interface"),
                flag("each", "Treat the items of a top-level array as separate samples"),
                flag("no_export", "Do not add the export keyword"),
                OUT,
            ],
            json_to_typescript,
        )
        .examples(examples![
            example("Interfaces for a file", r##"{"text_file":"{json}"}"##).expect("manager?: Manager;"),
            example("Optional fields as a type alias", r##"{"text":"[{\"id\":1,\"name\":\"a\"},{\"id\":2}]","each":true,"root":"User","style":"type"}"##).expect("export type User = {\n  id: number;\n  name?: string;\n};"),
        ])
        .writes()
        .aliases(aliases![
            alias("json-to-ts", "TypeScript types from JSON"),
            alias("json-to-interface", "TypeScript interfaces from JSON"),
        ]),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    DateTime,
    Date,
    Email,
    Uri,
    Uuid,
}

impl Format {
    const fn name(self) -> &'static str {
        match self {
            Self::DateTime => "date-time",
            Self::Date => "date",
            Self::Email => "email",
            Self::Uri => "uri",
            Self::Uuid => "uuid",
        }
    }

    fn detect(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let digits = |range: std::ops::Range<usize>| {
            bytes
                .get(range)
                .is_some_and(|slice| slice.iter().all(u8::is_ascii_digit))
        };
        let date = bytes.len() >= 10
            && digits(0..4)
            && bytes[4] == b'-'
            && digits(5..7)
            && bytes[7] == b'-'
            && digits(8..10);
        if date && bytes.len() == 10 {
            return Some(Self::Date);
        }
        if date
            && bytes.len() >= 19
            && matches!(bytes[10], b'T' | b't' | b' ')
            && digits(11..13)
            && bytes[13] == b':'
            && digits(14..16)
            && bytes[16] == b':'
            && digits(17..19)
        {
            let zone = &text[19..];
            let zone = zone.strip_prefix('.').map_or(zone, |rest| {
                rest.trim_start_matches(|c: char| c.is_ascii_digit())
            });
            let zoned = zone.eq_ignore_ascii_case("z")
                || (zone.len() == 6
                    && matches!(zone.as_bytes()[0], b'+' | b'-')
                    && zone.as_bytes()[3] == b':');
            if zoned {
                return Some(Self::DateTime);
            }
        }
        if text.len() == 36
            && text.char_indices().all(|(index, c)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    c == '-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
        {
            return Some(Self::Uuid);
        }
        if let Some((user, domain)) = text.split_once('@') {
            if !user.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !text.chars().any(char::is_whitespace)
                && !domain.contains('@')
            {
                return Some(Self::Email);
            }
        }
        let lower = text.to_ascii_lowercase();
        if (lower.starts_with("http://") || lower.starts_with("https://"))
            && text.len() > 8
            && !text.chars().any(char::is_whitespace)
        {
            return Some(Self::Uri);
        }
        None
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Formats {
    #[default]
    Unseen,
    Same(Option<Format>),
}

#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)]
struct Shape {
    null: bool,
    boolean: bool,
    integer: bool,
    number: bool,
    string: bool,
    format: Formats,
    object: Option<ObjectShape>,
    array: Option<Box<Shape>>,
}

#[derive(Debug, Clone, Default)]
struct ObjectShape {
    seen: usize,
    fields: Vec<(String, usize, Shape)>,
    index: HashMap<String, usize>,
}

impl Shape {
    fn observe(&mut self, value: &Value) {
        match value {
            Value::Null => self.null = true,
            Value::Bool(_) => self.boolean = true,
            Value::Number(number) => {
                if number.is_f64() {
                    self.number = true;
                } else {
                    self.integer = true;
                }
            }
            Value::String(text) => {
                self.string = true;
                let detected = Format::detect(text);
                self.format = match self.format {
                    Formats::Unseen => Formats::Same(detected),
                    Formats::Same(previous) if previous == detected => Formats::Same(previous),
                    Formats::Same(_) => Formats::Same(None),
                };
            }
            Value::Array(items) => {
                let shape = self.array.get_or_insert_with(Box::default);
                for item in items {
                    shape.observe(item);
                }
            }
            Value::Object(map) => {
                let object = self.object.get_or_insert_with(ObjectShape::default);
                object.seen += 1;
                for (key, child) in map {
                    let slot = if let Some(slot) = object.index.get(key) {
                        *slot
                    } else {
                        object.fields.push((key.clone(), 0, Shape::default()));
                        let slot = object.fields.len() - 1;
                        object.index.insert(key.clone(), slot);
                        slot
                    };
                    if let Some(field) = object.fields.get_mut(slot) {
                        field.1 += 1;
                        field.2.observe(child);
                    }
                }
            }
        }
    }

    fn is_empty(&self) -> bool {
        !self.null
            && !self.boolean
            && !self.integer
            && !self.number
            && !self.string
            && self.object.is_none()
            && self.array.is_none()
    }
}

fn samples(args: &Args) -> Result<Vec<Value>> {
    let mut values = parse_samples(args.str("text")?)?;
    if args.bool("each") && values.len() == 1 {
        if let Some(Value::Array(items)) = values.pop() {
            return Ok(items);
        }
    }
    Ok(values)
}

fn infer(values: &[Value]) -> Shape {
    let mut shape = Shape::default();
    for value in values {
        shape.observe(value);
    }
    shape
}

fn schema_of(shape: &Shape, formats: bool) -> Value {
    let mut variants: Vec<Value> = Vec::new();
    let mut simple: Vec<&str> = Vec::new();
    if shape.string {
        simple.push("string");
    }
    if shape.number {
        simple.push("number");
    } else if shape.integer {
        simple.push("integer");
    }
    if shape.boolean {
        simple.push("boolean");
    }
    if let Some(object) = &shape.object {
        let mut properties = Map::new();
        let mut required = Vec::new();
        for (key, count, child) in &object.fields {
            drop(properties.insert(key.clone(), schema_of(child, formats)));
            if *count == object.seen {
                required.push(Value::String(key.clone()));
            }
        }
        let mut schema = json!({ "type": "object", "properties": properties });
        if !required.is_empty() {
            schema["required"] = Value::Array(required);
        }
        variants.push(schema);
    }
    if let Some(items) = &shape.array {
        let mut schema = json!({ "type": "array" });
        if !items.is_empty() {
            schema["items"] = schema_of(items, formats);
        }
        variants.push(schema);
    }
    if shape.null {
        simple.push("null");
    }
    let format = match shape.format {
        Formats::Same(format) => format,
        Formats::Unseen => None,
    }
    .filter(|_| formats && shape.string && simple.len() <= 2);
    let simple_schema = || {
        let mut schema = if simple.len() == 1 {
            json!({ "type": simple[0] })
        } else {
            json!({ "type": simple })
        };
        if let Some(format) = format {
            schema["format"] = Value::String(format.name().to_owned());
        }
        schema
    };
    match (variants.len(), simple.len()) {
        (0, 0) => json!({}),
        (0, _) => simple_schema(),
        (1, 0) => variants.remove(0),
        (1, 1) if simple == ["null"] => {
            let mut schema = variants.remove(0);
            let kind = schema["type"].as_str().unwrap_or("object").to_owned();
            schema["type"] = json!([kind, "null"]);
            schema
        }
        _ => {
            if !simple.is_empty() {
                variants.push(simple_schema());
            }
            json!({ "anyOf": variants })
        }
    }
}

fn json_schema(args: &Args) -> Result<Output> {
    let values = samples(args)?;
    let shape = infer(&values);
    let body = schema_of(&shape, !args.bool("no_formats"));
    let mut schema = Map::new();
    drop(schema.insert(
        "$schema".to_owned(),
        json!("https://json-schema.org/draft/2020-12/schema"),
    ));
    if let Some(title) = args.opt_str("title") {
        drop(schema.insert("title".to_owned(), json!(title)));
    }
    if let Value::Object(map) = body {
        schema.extend(map);
    }
    let text = serde_json::to_string_pretty(&Value::Object(schema))?;
    emit(
        args,
        text,
        "schema",
        "json",
        json!({ "samples": values.len() }),
    )
}

fn singular(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with("ies") && name.len() > 3 {
        format!("{}y", &name[..name.len() - 3])
    } else if lower.ends_with("sses")
        || lower.ends_with("xes")
        || lower.ends_with("ches")
        || lower.ends_with("shes")
    {
        name[..name.len() - 2].to_owned()
    } else if lower.ends_with('s') && !lower.ends_with("ss") && name.len() > 1 {
        name[..name.len() - 1].to_owned()
    } else {
        format!("{name}Item")
    }
}

fn type_name(hint: &str) -> String {
    let name = hint.to_upper_camel_case();
    let name: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    match name.chars().next() {
        None => "Item".to_owned(),
        Some(first) if first.is_ascii_digit() => format!("T{name}"),
        Some(_) => name,
    }
}

fn property_name(key: &str) -> String {
    let identifier = key
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    if identifier {
        key.to_owned()
    } else {
        serde_json::to_string(key).unwrap_or_default()
    }
}

struct TypeScript {
    style: String,
    export: bool,
    declarations: Vec<(String, String)>,
    used: HashMap<String, usize>,
}

impl TypeScript {
    fn expression(&mut self, shape: &Shape, hint: &str) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(object) = &shape.object {
            parts.push(self.declare(object, hint));
        }
        if let Some(items) = &shape.array {
            let inner = if items.is_empty() {
                "unknown".to_owned()
            } else {
                self.expression(items, &singular(hint))
            };
            if inner.contains(' ') {
                parts.push(format!("({inner})[]"));
            } else {
                parts.push(format!("{inner}[]"));
            }
        }
        if shape.string {
            parts.push("string".to_owned());
        }
        if shape.integer || shape.number {
            parts.push("number".to_owned());
        }
        if shape.boolean {
            parts.push("boolean".to_owned());
        }
        if shape.null {
            parts.push("null".to_owned());
        }
        if parts.is_empty() {
            return "unknown".to_owned();
        }
        parts.join(" | ")
    }

    fn declare(&mut self, object: &ObjectShape, hint: &str) -> String {
        let base = type_name(hint);
        let slot = self.declarations.len();
        self.declarations.push((String::new(), String::new()));
        let mut body = String::new();
        for (key, count, child) in &object.fields {
            let optional = if *count < object.seen { "?" } else { "" };
            let expression = self.expression(child, key);
            let _ = writeln!(body, "  {}{optional}: {expression};", property_name(key));
        }
        if let Some(existing) = self
            .declarations
            .iter()
            .find(|(name, existing)| {
                (name == &base
                    || name
                        .strip_prefix(&base)
                        .is_some_and(|rest| rest.parse::<usize>().is_ok()))
                    && existing == &body
            })
            .map(|(name, _)| name.clone())
        {
            self.declarations[slot] = (String::new(), String::new());
            return existing;
        }
        let count = self.used.entry(base.clone()).or_insert(0);
        *count += 1;
        let name = if *count == 1 {
            base
        } else {
            format!("{base}{count}")
        };
        self.declarations[slot] = (name.clone(), body);
        name
    }

    fn render(&self) -> String {
        let export = if self.export { "export " } else { "" };
        self.declarations
            .iter()
            .filter(|(name, _)| !name.is_empty())
            .map(|(name, body)| {
                if self.style == "type" {
                    format!("{export}type {name} = {{\n{body}}};\n")
                } else {
                    format!("{export}interface {name} {{\n{body}}}\n")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn typescript(values: &[Value], root: &str, style: &str, export: bool) -> String {
    let shape = infer(values);
    let mut generator = TypeScript {
        style: style.to_owned(),
        export,
        declarations: Vec::new(),
        used: HashMap::new(),
    };
    let root_name = type_name(root);
    let expression = generator.expression(&shape, &root_name);
    let mut out = generator.render();
    if expression != root_name {
        if !out.is_empty() {
            out.push('\n');
        }
        let keyword = if export { "export " } else { "" };
        let _ = writeln!(out, "{keyword}type {root_name} = {expression};");
    }
    out.trim_end().to_owned()
}

fn json_to_typescript(args: &Args) -> Result<Output> {
    let values = samples(args)?;
    let text = typescript(
        &values,
        args.str("root")?,
        args.str("style")?,
        !args.bool("no_export"),
    );
    emit(
        args,
        text,
        "types",
        "ts",
        json!({ "samples": values.len() }),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Output {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
    }

    #[test]
    fn infers_schema_from_samples() {
        let output = run(
            "json-schema",
            json!({
                "text": "{\"id\":1,\"email\":\"a@b.co\",\"tags\":[\"x\"],\"when\":\"2024-01-02T03:04:05Z\"}\n{\"id\":2.5,\"email\":\"c@d.org\",\"tags\":[],\"note\":null}",
                "title": "Thing",
            }),
        );
        let schema: Value = serde_json::from_str(&output.text).unwrap();
        assert_eq!(
            schema,
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Thing",
                "type": "object",
                "properties": {
                    "id": { "type": "number" },
                    "email": { "type": "string", "format": "email" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "when": { "type": "string", "format": "date-time" },
                    "note": { "type": "null" }
                },
                "required": ["id", "email", "tags"]
            })
        );
    }

    #[test]
    fn schema_handles_mixed_arrays() {
        let output = run(
            "json-schema",
            json!({ "text": "[{\"a\":1},{\"a\":\"x\",\"b\":true},null]", "each": true }),
        );
        let schema: Value = serde_json::from_str(&output.text).unwrap();
        assert_eq!(schema["type"], json!(["object", "null"]));
        assert_eq!(
            schema["properties"]["a"]["type"],
            json!(["string", "integer"])
        );
        assert_eq!(schema["required"], json!(["a"]));
    }

    #[test]
    fn generates_typescript() {
        let output = run(
            "json-to-typescript",
            json!({
                "text": "{\"id\":1,\"user\":{\"name\":\"Ada\",\"tags\":[\"x\"]},\"items\":[{\"sku\":\"a\",\"qty\":2},{\"sku\":\"b\",\"note\":null}],\"first-name\":\"q\",\"mixed\":[1,\"a\"]}",
            }),
        );
        assert_eq!(
            output.text,
            "export interface Root {\n  id: number;\n  user: User;\n  items: Item[];\n  \"first-name\": string;\n  mixed: (string | number)[];\n}\n\nexport interface User {\n  name: string;\n  tags: string[];\n}\n\nexport interface Item {\n  sku: string;\n  qty?: number;\n  note?: null;\n}"
        );
        let array = run(
            "json-to-typescript",
            json!({ "text": "[{\"a\":1},{\"a\":2}]", "root": "rows", "style": "type", "no_export": true }),
        );
        assert_eq!(
            array.text,
            "type Row = {\n  a: number;\n};\n\ntype Rows = Row[];"
        );
    }
}
