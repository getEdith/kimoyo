use std::io::Write as _;

use anyhow::{Context, Result};
use serde::Deserialize as _;
use serde_json::{Map, Number, Value, json};

use super::json::{indent_unit, parse_json, parse_samples, render, unflatten};
use super::sink::ArrayWriter;
use super::table;
use super::{DATA_MAX, DELIMITER, OUT, emit, invalid, line_col};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, text};
use crate::{aliases, examples, params};

const INDENT: Param = int("indent", "Spaces per JSON level; 0 writes one line", 0, 8).default("2");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "yaml-json",
            Category::Data,
            "Convert YAML to JSON or JSON to YAML, with multi-document YAML and merge keys",
            params![
                text("text", "YAML or JSON").pos().len(1, DATA_MAX),
                choice("to", "Target format; auto turns JSON into YAML and anything else into JSON", &["auto", "json", "yaml"]).default("auto"),
                INDENT,
                OUT,
            ],
            yaml_json,
        )
        .examples(examples![
            example("YAML file to one-line JSON", r##"{"text_file":"{yaml}","indent":0}"##).expect(r#"{"name":"kimoyo","version":1,"features":["images","pdf"],"server":{"port":8080,"tls":false}}"#),
            example("JSON file to YAML", r##"{"text_file":"{json}","to":"yaml"}"##).expect("users:\n- id: 1\n  name: Ada"),
            example("Resolve anchors and merge keys", r##"{"text":"base: &b\n  port: 80\nweb:\n  <<: *b\n  host: a","indent":0}"##).expect(r#""web":{"host":"a","port":80}"#),
        ])
        .writes()
        .aliases(aliases![
            alias("yaml-to-json", "Convert YAML to JSON").preset(&[("to", "json")]),
            alias("json-to-yaml", "Convert JSON to YAML").preset(&[("to", "yaml")]),
            alias("yaml-json-converter", "Convert between YAML and JSON"),
        ]),
        Tool::new(
            "yaml-format",
            Category::Data,
            "Validate and normalize YAML, reporting the line and column of syntax errors",
            params![
                text("text", "The YAML document").pos().len(1, DATA_MAX),
                flag("sort_keys", "Sort mapping keys alphabetically at every level"),
                OUT,
            ],
            yaml_format,
        )
        .examples(examples![
            example("Sort keys", r##"{"text":"b: 1\na: [1, 2]","sort_keys":true}"##).expect("a:\n- 1\n- 2\nb: 1"),
            example("Normalize a file", r##"{"text_file":"{yaml}","output":"{out}/clean.yaml"}"##).expect("Wrote "),
        ])
        .writes()
        .aliases(aliases![
            alias("yaml-formatter", "Format YAML"),
            alias("yaml-validator", "Check YAML for syntax errors"),
        ]),
        Tool::new(
            "toml-json",
            Category::Data,
            "Convert TOML to JSON or JSON to TOML",
            params![
                text("text", "TOML or JSON").pos().len(1, DATA_MAX),
                choice("to", "Target format; auto turns JSON into TOML and anything else into JSON", &["auto", "json", "toml"]).default("auto"),
                INDENT,
                OUT,
            ],
            toml_json,
        )
        .examples(examples![
            example("TOML file to JSON", r##"{"text_file":"{toml}","indent":0}"##).expect(r#"{"package":{"name":"demo","version":"0.1.0"},"dependencies":{"serde":"1"}}"#),
            example("JSON to TOML", r##"{"text":"{\"server\":{\"port\":8080,\"hosts\":[\"a\",\"b\"]}}"}"##).expect("[server]\nport = 8080\nhosts = [\"a\", \"b\"]"),
        ])
        .writes()
        .aliases(aliases![
            alias("toml-to-json", "Convert TOML to JSON").preset(&[("to", "json")]),
            alias("json-to-toml", "Convert JSON to TOML").preset(&[("to", "toml")]),
        ]),
        Tool::new(
            "json-to-csv",
            Category::Data,
            "Convert a JSON array of objects (or JSON Lines) to CSV, flattening nested objects into dotted columns",
            params![
                text("text", "JSON array of objects, a single object, or JSON Lines").pos().len(1, DATA_MAX),
                choice("delimiter", "Field separator to write", &["comma", "tab", "semicolon", "pipe"]).default("comma"),
                flag("no_flatten", "Keep nested objects as JSON text instead of dotted columns"),
                OUT,
            ],
            json_to_csv,
        )
        .examples(examples![
            example("Nested objects become dotted columns", r##"{"text":"[{\"id\":1,\"user\":{\"name\":\"Ada\"}},{\"id\":2,\"user\":{\"name\":\"Linus\"}}]"}"##).expect("id,user.name\n1,Ada\n2,Linus"),
            example("JSON Lines to TSV", r##"{"text":"{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"c\":true}","delimiter":"tab"}"##).expect("a\tb\tc\n1\tx\t\n2\t\ttrue"),
            example("Write a CSV file", r##"{"text_file":"{json}","output":"{out}/data.csv"}"##).expect("rows: 1"),
        ])
        .writes()
        .aliases(aliases![alias("json-to-tsv", "Convert JSON to tab-separated values").preset(&[("delimiter", "tab")])]),
        Tool::new(
            "csv-to-json",
            Category::Data,
            "Convert CSV to JSON objects, arrays or JSON Lines, optionally typing numbers, booleans and nulls",
            params![
                text("text", "CSV data").pos().len(1, DATA_MAX),
                DELIMITER,
                flag("no_header", "The first row is data; name columns column_1, column_2, ..."),
                flag("typed", "Turn numbers, true/false and empty cells into JSON numbers, booleans and null"),
                flag("unflatten", "Turn dotted headers like user.name into nested objects"),
                choice("layout", "objects: one object per row; arrays: header row then value rows; ndjson: one object per line", &["objects", "arrays", "ndjson"]).default("objects"),
                INDENT,
                OUT,
            ],
            csv_to_json,
        )
        .examples(examples![
            example("Typed objects", r##"{"text_file":"{csv}","typed":true,"indent":0}"##).expect(r#"{"name":"Zoë","age":23,"city":"Zürich","score":null}"#),
            example("JSON Lines into a file", r##"{"text_file":"{csv}","layout":"ndjson","output":"{out}/data.ndjson"}"##).expect("rows: 6"),
            example("Dotted headers to nested objects", r##"{"text":"id,user.name,user.city\n1,Ada,London","unflatten":true,"typed":true,"indent":0}"##).expect(r#"[{"id":1,"user":{"name":"Ada","city":"London"}}]"#),
        ])
        .writes()
        .aliases(aliases![alias("tsv-to-json", "Convert tab-separated values to JSON").preset(&[("delimiter", "tab")])]),
    ]
}

fn yaml_key(value: &yaml_serde::Value) -> String {
    match value {
        yaml_serde::Value::String(text) => text.clone(),
        yaml_serde::Value::Null => "null".to_owned(),
        yaml_serde::Value::Bool(flag) => flag.to_string(),
        yaml_serde::Value::Number(number) => number.to_string(),
        yaml_serde::Value::Tagged(tagged) => yaml_key(&tagged.value),
        other => yaml_serde::to_string(other)
            .map_or_else(|_| String::new(), |text| text.trim().to_owned()),
    }
}

fn yaml_to_value(value: yaml_serde::Value) -> Value {
    match value {
        yaml_serde::Value::Null => Value::Null,
        yaml_serde::Value::Bool(flag) => Value::Bool(flag),
        yaml_serde::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Value::from(integer)
            } else if let Some(integer) = number.as_u64() {
                Value::from(integer)
            } else {
                number
                    .as_f64()
                    .and_then(Number::from_f64)
                    .map_or_else(|| Value::String(number.to_string()), Value::Number)
            }
        }
        yaml_serde::Value::String(text) => Value::String(text),
        yaml_serde::Value::Sequence(items) => {
            Value::Array(items.into_iter().map(yaml_to_value).collect())
        }
        yaml_serde::Value::Mapping(mapping) => Value::Object(
            mapping
                .into_iter()
                .map(|(key, value)| (yaml_key(&key), yaml_to_value(value)))
                .collect(),
        ),
        yaml_serde::Value::Tagged(tagged) => yaml_to_value(tagged.value),
    }
}

fn yaml_error(error: &yaml_serde::Error) -> anyhow::Error {
    let message = error.to_string();
    let message = message
        .rfind(" at line ")
        .map_or(message.as_str(), |index| &message[..index])
        .to_owned();
    match error.location() {
        Some(location) => invalid(format!(
            "invalid YAML at line {}, column {}: {message}",
            location.line(),
            location.column()
        )),
        None => invalid(format!("invalid YAML: {message}")),
    }
}

pub fn parse_yaml(text: &str) -> Result<Vec<yaml_serde::Value>> {
    let mut documents = Vec::new();
    for document in yaml_serde::Deserializer::from_str(text) {
        let mut value = yaml_serde::Value::deserialize(document).map_err(|e| yaml_error(&e))?;
        value.apply_merge().map_err(|e| yaml_error(&e))?;
        documents.push(value);
    }
    Ok(documents)
}

fn yaml_from_json(value: &Value) -> Result<String> {
    let text = yaml_serde::to_string(value).context("failed to write YAML")?;
    Ok(text.trim_end().to_owned())
}

fn yaml_json(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let to = match args.str("to")? {
        "auto" => {
            let trimmed = text.trim_start_matches('\u{feff}').trim_start();
            if (trimmed.starts_with('{') || trimmed.starts_with('['))
                && serde_json::from_str::<Value>(trimmed).is_ok()
            {
                "yaml"
            } else {
                "json"
            }
        }
        other => other,
    };
    if to == "yaml" {
        let values = parse_samples(text)?;
        let parts: Vec<String> = values.iter().map(yaml_from_json).collect::<Result<_>>()?;
        let result = parts.join("\n---\n");
        return emit(
            args,
            result,
            "data",
            "yaml",
            json!({ "documents": values.len() }),
        );
    }
    let documents = parse_yaml(text)?;
    let count = documents.len();
    let mut values: Vec<Value> = documents.into_iter().map(yaml_to_value).collect();
    let value = if values.len() == 1 {
        values.remove(0)
    } else {
        Value::Array(values)
    };
    let result = render(&value, indent_unit(args)?.as_deref())?;
    emit(args, result, "data", "json", json!({ "documents": count }))
}

fn sort_yaml(value: &mut yaml_serde::Value) {
    match value {
        yaml_serde::Value::Mapping(mapping) => {
            let mut entries: Vec<(yaml_serde::Value, yaml_serde::Value)> =
                std::mem::take(mapping).into_iter().collect();
            entries.sort_by_key(|(key, _)| yaml_key(key));
            for (key, mut child) in entries {
                sort_yaml(&mut child);
                drop(mapping.insert(key, child));
            }
        }
        yaml_serde::Value::Sequence(items) => items.iter_mut().for_each(sort_yaml),
        yaml_serde::Value::Tagged(tagged) => sort_yaml(&mut tagged.value),
        _ => {}
    }
}

fn yaml_format(args: &Args) -> Result<Output> {
    let mut documents = parse_yaml(args.str("text")?)?;
    if args.bool("sort_keys") {
        documents.iter_mut().for_each(sort_yaml);
    }
    let parts: Vec<String> = documents
        .iter()
        .map(|document| {
            yaml_serde::to_string(document)
                .map(|text| text.trim_end().to_owned())
                .context("failed to write YAML")
        })
        .collect::<Result<_>>()?;
    let result = parts.join("\n---\n");
    emit(
        args,
        result,
        "formatted",
        "yaml",
        json!({ "documents": documents.len() }),
    )
}

fn toml_to_value(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text),
        toml::Value::Integer(integer) => Value::from(integer),
        toml::Value::Float(float) => {
            Number::from_f64(float).map_or_else(|| Value::String(float.to_string()), Value::Number)
        }
        toml::Value::Boolean(flag) => Value::Bool(flag),
        toml::Value::Datetime(datetime) => Value::String(datetime.to_string()),
        toml::Value::Array(items) => Value::Array(items.into_iter().map(toml_to_value).collect()),
        toml::Value::Table(table) => Value::Object(
            table
                .into_iter()
                .map(|(key, value)| (key, toml_to_value(value)))
                .collect(),
        ),
    }
}

fn value_to_toml(value: &Value, path: &str) -> Result<toml::Value> {
    Ok(match value {
        Value::Null => {
            return Err(invalid(format!(
                "TOML has no null; remove or replace the value at {path}"
            )));
        }
        Value::Bool(flag) => toml::Value::Boolean(*flag),
        Value::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(integer), _) => toml::Value::Integer(integer),
            (None, _) if number.is_u64() => {
                return Err(invalid(format!(
                    "TOML integers must fit in 64-bit signed range; {number} at {path} is too large"
                )));
            }
            (None, float) => toml::Value::Float(float.unwrap_or_default()),
        },
        Value::String(text) => toml::Value::String(text.clone()),
        Value::Array(items) => toml::Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| value_to_toml(item, &format!("{path}[{index}]")))
                .collect::<Result<_>>()?,
        ),
        Value::Object(map) => {
            let mut table = toml::Table::new();
            for (key, child) in map {
                drop(table.insert(
                    key.clone(),
                    value_to_toml(child, &super::json::path_key(path, key))?,
                ));
            }
            toml::Value::Table(table)
        }
    })
}

fn toml_json(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let to = match args.str("to")? {
        "auto" => {
            if serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).is_ok() {
                "toml"
            } else {
                "json"
            }
        }
        other => other,
    };
    if to == "toml" {
        let value = parse_json(text)?;
        let toml::Value::Table(table) = value_to_toml(&value, "$")? else {
            return Err(invalid("TOML needs a JSON object at the top level"));
        };
        let result = toml::to_string(&table).context("failed to write TOML")?;
        let keys = table.len();
        return emit(
            args,
            result.trim_end().to_owned(),
            "data",
            "toml",
            json!({ "keys": keys }),
        );
    }
    let table: toml::Table = toml::from_str(text).map_err(|error| {
        let message = error.message().to_owned();
        match error.span() {
            Some(span) => {
                let (line, column) = line_col(text, span.start);
                invalid(format!(
                    "invalid TOML at line {line}, column {column}: {message}"
                ))
            }
            None => invalid(format!("invalid TOML: {message}")),
        }
    })?;
    let keys = table.len();
    let value = toml_to_value(toml::Value::Table(table));
    let result = render(&value, indent_unit(args)?.as_deref())?;
    emit(args, result, "data", "json", json!({ "keys": keys }))
}

pub struct Records {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

fn describe_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

pub fn records(text: &str, flatten_nested: bool) -> Result<Records> {
    let values = parse_samples(text)?;
    let items: Vec<Value> = if values.len() == 1 {
        match values.into_iter().next() {
            Some(Value::Array(items)) => items,
            Some(other) => vec![other],
            None => Vec::new(),
        }
    } else {
        values
    };
    if items.is_empty() {
        return Err(invalid("the JSON holds no records"));
    }
    if items.iter().all(Value::is_array) {
        let width = items
            .iter()
            .filter_map(Value::as_array)
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        let headers = (1..=width).map(|index| format!("column_{index}")).collect();
        let rows = items
            .into_iter()
            .map(|item| match item {
                Value::Array(mut cells) => {
                    cells.resize(width, Value::Null);
                    cells
                }
                other => vec![other],
            })
            .collect();
        return Ok(Records { headers, rows });
    }
    if items
        .iter()
        .all(|item| !item.is_object() && !item.is_array())
    {
        return Ok(Records {
            headers: vec!["value".to_owned()],
            rows: items.into_iter().map(|item| vec![item]).collect(),
        });
    }
    let mut headers: Vec<String> = Vec::new();
    let mut positions: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut maps = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let Value::Object(map) = item else {
            return Err(invalid(format!(
                "record {} is {}; every record must be an object",
                index + 1,
                describe_kind(&item)
            )));
        };
        let map = flatten_record(map, flatten_nested);
        for key in map.keys() {
            if !positions.contains_key(key) {
                positions.insert(key.clone(), headers.len());
                headers.push(key.clone());
            }
        }
        maps.push(map);
    }
    let rows = maps
        .into_iter()
        .map(|map| {
            let mut row = vec![Value::Null; headers.len()];
            for (key, value) in map {
                if let Some(slot) = positions.get(&key).and_then(|index| row.get_mut(*index)) {
                    *slot = value;
                }
            }
            row
        })
        .collect();
    Ok(Records { headers, rows })
}

fn flatten_objects(value: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    if let Value::Object(map) = value {
        for (key, child) in map {
            match child {
                Value::Object(inner) if !inner.is_empty() => {
                    for (path, leaf) in flatten_objects(child) {
                        out.push((format!("{key}.{path}"), leaf));
                    }
                }
                other => out.push((key.clone(), other.clone())),
            }
        }
    }
    out
}

pub fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn flatten_record(map: Map<String, Value>, flatten_nested: bool) -> Map<String, Value> {
    if !flatten_nested {
        return map;
    }
    let mut flat = Map::new();
    for (key, value) in map {
        match value {
            Value::Object(inner) if !inner.is_empty() => {
                for (path, leaf) in flatten_objects(&Value::Object(inner)) {
                    drop(flat.insert(format!("{key}.{path}"), leaf));
                }
            }
            other => drop(flat.insert(key, other)),
        }
    }
    flat
}

fn walk(
    map: &Map<String, Value>,
    flatten_nested: bool,
    prefix: &str,
    visit: &mut dyn FnMut(String, &Value),
) {
    for (key, value) in map {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            Value::Object(inner) if flatten_nested && !inner.is_empty() => {
                walk(inner, true, &path, visit);
            }
            other => visit(path, other),
        }
    }
}

struct EachItem<'a> {
    visit: &'a mut dyn FnMut(Value) -> Result<()>,
    failure: Option<anyhow::Error>,
}

impl<'de> serde::de::Visitor<'de> for &mut EachItem<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON array")
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(item) = seq.next_element::<Value>()? {
            if let Err(error) = (self.visit)(item) {
                self.failure = Some(error);
                return Err(serde::de::Error::custom("stopped"));
            }
        }
        Ok(())
    }
}

fn stream_items(text: &str, visit: &mut dyn FnMut(Value) -> Result<()>) -> Result<bool> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim_start().starts_with('[') {
        let mut each = EachItem {
            visit,
            failure: None,
        };
        let mut deserializer = serde_json::Deserializer::from_str(text);
        let parsed = serde::Deserializer::deserialize_seq(&mut deserializer, &mut each)
            .and_then(|()| deserializer.end());
        if let Some(error) = each.failure {
            return Err(error);
        }
        return Ok(parsed.is_ok());
    }
    let mut seen = false;
    for item in serde_json::Deserializer::from_str(text).into_iter::<Value>() {
        let Ok(item) = item else {
            return Ok(false);
        };
        seen = true;
        visit(item)?;
    }
    Ok(seen)
}

#[derive(Default)]
struct Layout {
    count: usize,
    arrays: usize,
    scalars: usize,
    width: usize,
    headers: Vec<String>,
    positions: std::collections::HashMap<String, usize>,
    stray: Option<(usize, &'static str)>,
}

impl Layout {
    fn observe(&mut self, item: Value, flatten_nested: bool) {
        self.count += 1;
        match item {
            Value::Array(cells) => {
                self.arrays += 1;
                self.width = self.width.max(cells.len());
                self.stray.get_or_insert((self.count, "an array"));
            }
            Value::Object(map) => {
                let mut add = |key: String, _: &Value| {
                    if !self.positions.contains_key(&key) {
                        self.positions.insert(key.clone(), self.headers.len());
                        self.headers.push(key);
                    }
                };
                walk(&map, flatten_nested, "", &mut add);
            }
            other => {
                self.scalars += 1;
                self.stray
                    .get_or_insert((self.count, describe_kind(&other)));
            }
        }
    }

    fn finish(mut self) -> Result<Self> {
        if self.count == 0 {
            return Err(invalid("the JSON holds no records"));
        }
        if self.arrays == self.count {
            self.headers = (1..=self.width)
                .map(|index| format!("column_{index}"))
                .collect();
        } else if self.scalars == self.count {
            self.headers = vec!["value".to_owned()];
        } else if let Some((index, kind)) = self.stray {
            return Err(invalid(format!(
                "record {index} is {kind}; every record must be an object"
            )));
        }
        Ok(self)
    }

    fn cells(&self, item: Value, flatten_nested: bool) -> Vec<String> {
        match item {
            Value::Array(cells) => {
                let mut row: Vec<String> = cells.iter().map(cell_text).collect();
                row.resize(self.width, String::new());
                row
            }
            Value::Object(map) => {
                let mut row = vec![String::new(); self.headers.len()];
                walk(&map, flatten_nested, "", &mut |key, value| {
                    if let Some(slot) = self
                        .positions
                        .get(&key)
                        .and_then(|index| row.get_mut(*index))
                    {
                        *slot = cell_text(value);
                    }
                });
                row
            }
            other => vec![cell_text(&other)],
        }
    }
}

fn json_to_csv(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let flatten_nested = !args.bool("no_flatten");
    let delimiter = table::delimiter_byte(args.str("delimiter")?).unwrap_or(b',');
    let ext = if delimiter == b'\t' { "tsv" } else { "csv" };
    let mut layout = Layout::default();
    if !stream_items(text, &mut |item| {
        layout.observe(item, flatten_nested);
        Ok(())
    })? {
        let records = records(text, flatten_nested)?;
        return super::sink::stream(args, "data", ext, |sink| {
            write_rows(
                sink,
                delimiter,
                &records.headers,
                records
                    .rows
                    .iter()
                    .map(|row| row.iter().map(cell_text).collect()),
            )?;
            Ok(json!({ "rows": records.rows.len(), "columns": records.headers.len() }))
        });
    }
    let layout = layout.finish()?;
    let facts = json!({ "rows": layout.count, "columns": layout.headers.len() });
    super::sink::stream(args, "data", ext, |sink| {
        let mut writer = csv::WriterBuilder::new()
            .delimiter(delimiter)
            .flexible(true)
            .from_writer(sink);
        writer
            .write_record(&layout.headers)
            .context("failed to write CSV")?;
        stream_items(text, &mut |item| {
            writer
                .write_record(layout.cells(item, flatten_nested))
                .context("failed to write CSV")
        })?;
        writer.flush().context("failed to write CSV")?;
        Ok(facts)
    })
}

fn write_rows(
    sink: &mut super::sink::Sink,
    delimiter: u8,
    headers: &[String],
    rows: impl Iterator<Item = Vec<String>>,
) -> Result<()> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_writer(sink);
    writer
        .write_record(headers)
        .context("failed to write CSV")?;
    for row in rows {
        writer.write_record(&row).context("failed to write CSV")?;
    }
    writer.flush().context("failed to write CSV")
}

pub fn typed_cell(cell: &str) -> Value {
    let trimmed = cell.trim();
    match trimmed {
        "" | "null" | "NULL" => return Value::Null,
        "true" | "TRUE" | "True" => return Value::Bool(true),
        "false" | "FALSE" | "False" => return Value::Bool(false),
        _ => {}
    }
    let bytes = trimmed.as_bytes();
    let unsigned = trimmed.strip_prefix('-').unwrap_or(trimmed);
    let leading_zero = unsigned.len() > 1
        && unsigned.starts_with('0')
        && !unsigned.starts_with("0.")
        && !unsigned.starts_with("0e")
        && !unsigned.starts_with("0E");
    let numeric_shape = !unsigned.is_empty()
        && unsigned.as_bytes()[0].is_ascii_digit()
        && bytes.last().is_some_and(u8::is_ascii_digit)
        && trimmed.len() == cell.len();
    let integer_digits = unsigned.bytes().all(|byte| byte.is_ascii_digit());
    if numeric_shape && !leading_zero {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            if value.is_i64() || value.is_u64() || (value.is_f64() && !integer_digits) {
                return value;
            }
        }
    }
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            return value;
        }
    }
    Value::String(cell.to_owned())
}

fn cell_value(cell: &str, typed: bool) -> Value {
    if typed {
        typed_cell(cell)
    } else {
        Value::String(cell.to_owned())
    }
}

fn row_object(
    headers: &[String],
    record: &csv::StringRecord,
    typed: bool,
    nest: bool,
) -> Result<Value> {
    let mut map = Map::with_capacity(headers.len());
    for (index, header) in headers.iter().enumerate() {
        let cell = record.get(index).unwrap_or_default();
        drop(map.insert(header.clone(), cell_value(cell, typed)));
    }
    if nest {
        unflatten(&map, ".")
    } else {
        Ok(Value::Object(map))
    }
}

fn csv_to_json(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let delimiter = table::resolve_delimiter(text, args.str("delimiter")?);
    let header = !args.bool("no_header");
    let shape = table::shape(text, delimiter, header)?;
    let typed = args.bool("typed");
    let nest = args.bool("unflatten");
    let unit = indent_unit(args)?;
    let layout = args.str("layout")?;
    let ext = if layout == "ndjson" { "ndjson" } else { "json" };
    let facts = json!({ "rows": shape.rows, "columns": shape.headers.len() });
    let headers = &shape.headers;
    super::sink::stream(args, "data", ext, |sink| {
        match layout {
            "ndjson" => {
                let mut first = true;
                table::each_row(text, delimiter, header, |record| {
                    if !first {
                        sink.write_all(b"\n")?;
                    }
                    first = false;
                    serde_json::to_writer(&mut *sink, &row_object(headers, record, typed, nest)?)?;
                    Ok(())
                })?;
            }
            "arrays" => {
                let mut writer = ArrayWriter::new(unit.as_deref());
                let names = Value::Array(headers.iter().cloned().map(Value::String).collect());
                writer.item(sink, &names)?;
                table::each_row(text, delimiter, header, |record| {
                    let cells = (0..headers.len())
                        .map(|index| cell_value(record.get(index).unwrap_or_default(), typed))
                        .collect();
                    writer.item(sink, &Value::Array(cells))
                })?;
                writer.finish(sink)?;
            }
            _ => {
                let mut writer = ArrayWriter::new(unit.as_deref());
                table::each_row(text, delimiter, header, |record| {
                    writer.item(sink, &row_object(headers, record, typed, nest)?)
                })?;
                writer.finish(sink)?;
            }
        }
        Ok(facts)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    #[test]
    fn json_csv_json_round_trip() {
        let original = json!([
            { "id": 1, "name": "Ada, \"the\" first", "tags": ["a", "b"], "meta": { "score": 1.5, "ok": true }, "zip": "007", "note": null },
            { "id": 2, "name": "Zoë\nLine", "tags": [], "meta": { "score": -2, "ok": false }, "zip": "02134", "note": "x" }
        ]);
        let csv = run("json-to-csv", json!({ "text": original.to_string() })).unwrap();
        assert_eq!(
            csv.text,
            "id,name,tags,meta.score,meta.ok,zip,note\n1,\"Ada, \"\"the\"\" first\",\"[\"\"a\"\",\"\"b\"\"]\",1.5,true,007,\n2,\"Zoë\nLine\",[],-2,false,02134,x\n"
        );
        let back = run(
            "csv-to-json",
            json!({ "text": csv.text, "typed": true, "unflatten": true, "indent": 0 }),
        )
        .unwrap();
        let parsed: Value = serde_json::from_str(&back.text).unwrap();
        assert_eq!(parsed, original);
    }

    #[test]
    fn csv_to_json_layouts() {
        let csv = "a;b\n1;x\n";
        let objects = run("csv-to-json", json!({ "text": csv, "indent": 0 })).unwrap();
        assert_eq!(objects.text, "[{\"a\":\"1\",\"b\":\"x\"}]");
        let arrays = run(
            "csv-to-json",
            json!({ "text": csv, "indent": 0, "layout": "arrays", "typed": true }),
        )
        .unwrap();
        assert_eq!(arrays.text, "[[\"a\",\"b\"],[1,\"x\"]]");
        let lines = run(
            "csv-to-json",
            json!({ "text": "a\n1\n2\n", "layout": "ndjson", "no_header": true }),
        )
        .unwrap();
        assert_eq!(
            lines.text,
            "{\"column_1\":\"a\"}\n{\"column_1\":\"1\"}\n{\"column_1\":\"2\"}"
        );
    }

    #[test]
    fn yaml_json_yaml_round_trip() {
        let yaml = "base: &base\n  port: 80\n  host: example.com\nservice:\n  <<: *base\n  port: 8080\nlist:\n- 1\n- two\n- true\n- null\n1: numeric key\n";
        let json_out = run("yaml-json", json!({ "text": yaml, "indent": 0 })).unwrap();
        assert_eq!(
            json_out.text,
            "{\"base\":{\"port\":80,\"host\":\"example.com\"},\"service\":{\"port\":8080,\"host\":\"example.com\"},\"list\":[1,\"two\",true,null],\"1\":\"numeric key\"}"
        );
        let back = run("yaml-json", json!({ "text": json_out.text })).unwrap();
        assert_eq!(
            back.text,
            "base:\n  port: 80\n  host: example.com\nservice:\n  port: 8080\n  host: example.com\nlist:\n- 1\n- two\n- true\n- null\n'1': numeric key"
        );
        let again = run(
            "yaml-json",
            json!({ "text": back.text, "to": "json", "indent": 0 }),
        )
        .unwrap();
        assert_eq!(again.text, json_out.text);
    }

    #[test]
    fn yaml_documents_and_errors() {
        let docs = run(
            "yaml-json",
            json!({ "text": "a: 1\n---\nb: 2\n", "to": "json", "indent": 0 }),
        )
        .unwrap();
        assert_eq!(docs.text, "[{\"a\":1},{\"b\":2}]");
        let error = run("yaml-format", json!({ "text": "a: 1\nb: [1, 2\nc: 3\n" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        assert!(
            error.to_string().starts_with("invalid YAML at line"),
            "{error}"
        );
        let sorted = run(
            "yaml-format",
            json!({ "text": "b: 1\na:\n  d: 1\n  c: 2\n", "sort_keys": true }),
        )
        .unwrap();
        assert_eq!(sorted.text, "a:\n  c: 2\n  d: 1\nb: 1");
    }

    #[test]
    fn toml_round_trip() {
        let toml_text = "title = \"Demo\"\n\n[server]\nport = 8080\nratio = 0.5\nhosts = [\"a\", \"b\"]\nstarted = 1979-05-27T07:32:00Z\n";
        let json_out = run("toml-json", json!({ "text": toml_text, "indent": 0 })).unwrap();
        assert_eq!(
            json_out.text,
            "{\"title\":\"Demo\",\"server\":{\"port\":8080,\"ratio\":0.5,\"hosts\":[\"a\",\"b\"],\"started\":\"1979-05-27T07:32:00Z\"}}"
        );
        let back = run("toml-json", json!({ "text": "{\"title\":\"Demo\",\"server\":{\"port\":8080,\"hosts\":[\"a\",\"b\"]}}" })).unwrap();
        assert_eq!(
            back.text,
            "title = \"Demo\"\n\n[server]\nport = 8080\nhosts = [\"a\", \"b\"]"
        );
        let null = run(
            "toml-json",
            json!({ "text": "{\"a\":{\"b\":null}}", "to": "toml" }),
        )
        .unwrap_err();
        assert_eq!(
            null.to_string(),
            "TOML has no null; remove or replace the value at $.a.b"
        );
        let bad = run("toml-json", json!({ "text": "a = \nb = 2", "to": "json" })).unwrap_err();
        assert!(
            bad.to_string().starts_with("invalid TOML at line 1"),
            "{bad}"
        );
    }

    #[test]
    fn types_cells() {
        assert_eq!(typed_cell("42"), json!(42));
        assert_eq!(typed_cell("-1.5e3"), json!(-1500.0));
        assert_eq!(typed_cell("007"), json!("007"));
        assert_eq!(typed_cell("0.5"), json!(0.5));
        assert_eq!(typed_cell(" 4"), json!(" 4"));
        assert_eq!(typed_cell(""), Value::Null);
        assert_eq!(typed_cell("TRUE"), json!(true));
        assert_eq!(typed_cell("[1,2]"), json!([1, 2]));
        assert_eq!(typed_cell("1.2.3"), json!("1.2.3"));
    }

    fn csv_json(text: &str, extra: Value) -> String {
        let mut args = json!({ "text": text, "indent": 0 });
        if let (Some(target), Value::Object(more)) = (args.as_object_mut(), extra) {
            target.extend(more);
        }
        run("csv-to-json", args).unwrap().text
    }

    fn invalid_message(name: &str, args: Value) -> String {
        let error = run(name, args).unwrap_err();
        assert!(
            error.downcast_ref::<crate::spec::Invalid>().is_some(),
            "{error:#}"
        );
        error.to_string()
    }

    #[test]
    fn csv_to_json_handles_bom_crlf_and_quoted_newlines() {
        assert_eq!(
            csv_json("\u{feff}a,b\r\n1,2\r\n", json!({})),
            r#"[{"a":"1","b":"2"}]"#
        );
        assert_eq!(
            csv_json("a,b\n\"x\ny\",\"say \"\"hi\"\"\"\n", json!({})),
            r#"[{"a":"x\ny","b":"say \"hi\""}]"#
        );
        assert_eq!(
            csv_json("a,b\r\n\"line\r\nbreak\",2", json!({})),
            r#"[{"a":"line\r\nbreak","b":"2"}]"#
        );
    }

    #[test]
    fn csv_to_json_pads_ragged_rows() {
        assert_eq!(
            csv_json("a,b\n1\n2,3,4\n", json!({})),
            r#"[{"a":"1","b":"","column_3":""},{"a":"2","b":"3","column_3":"4"}]"#
        );
        assert_eq!(
            csv_json("a,b\n1\n", json!({ "layout": "arrays" })),
            r#"[["a","b"],["1",""]]"#
        );
        assert_eq!(
            csv_json("x\n1,2\n", json!({ "no_header": true, "layout": "arrays" })),
            r#"[["column_1","column_2"],["x",""],["1","2"]]"#
        );
    }

    #[test]
    fn csv_to_json_edge_inputs() {
        assert_eq!(csv_json("a,b\n", json!({})), "[]");
        assert_eq!(csv_json("a,b\n", json!({ "layout": "ndjson" })), "");
        assert_eq!(
            csv_json("a,b\n", json!({ "layout": "arrays", "indent": 2 })),
            "[\n  [\n    \"a\",\n    \"b\"\n  ]\n]"
        );
        assert_eq!(
            csv_json("名前;ville\n太郎;Zürich 🚀\n", json!({})),
            r#"[{"名前":"太郎","ville":"Zürich 🚀"}]"#
        );
        assert_eq!(
            csv_json(
                "n,m,z\n123456789012345678901234567890,18446744073709551615,-0.5e-3\n",
                json!({ "typed": true })
            ),
            r#"[{"n":"123456789012345678901234567890","m":18446744073709551615,"z":-0.0005}]"#
        );
        assert_eq!(
            csv_json("a|b\n1|2\n", json!({ "typed": true })),
            r#"[{"a":1,"b":2}]"#
        );
        assert_eq!(
            csv_json("a,b\n1,2\n", json!({ "indent": 2 })),
            "[\n  {\n    \"a\": \"1\",\n    \"b\": \"2\"\n  }\n]"
        );
        let nested = csv_json(
            "a.b,a.c\n1,\n",
            json!({ "typed": true, "unflatten": true, "layout": "ndjson" }),
        );
        assert_eq!(nested, r#"{"a":{"b":1,"c":null}}"#);
    }

    #[test]
    fn csv_to_json_streams_into_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut text = String::from("id,name\n");
        for index in 0..5000 {
            text.push_str(&format!("{index},\"n,{index}\"\n"));
        }
        let path = dir.path().join("rows.json");
        let output = run(
            "csv-to-json",
            json!({ "text": text, "typed": true, "output": path.display().to_string() }),
        )
        .unwrap();
        assert!(output.text.starts_with("Wrote "), "{}", output.text);
        assert_eq!(output.data["rows"], 5000);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.ends_with("}\n]\n"));
        let parsed: Vec<Value> = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed.len(), 5000);
        assert_eq!(parsed[4999], json!({ "id": 4999, "name": "n,4999" }));
        let printed = run("csv-to-json", json!({ "text": text, "typed": true })).unwrap();
        assert_eq!(format!("{}\n", printed.text), written);
    }

    #[test]
    fn csv_to_json_rejects_bad_input() {
        assert_eq!(
            invalid_message(
                "csv-to-json",
                json!({ "text": "a,b\n1,2", "unflatten": true, "text_file": "x" })
            ),
            "pass either `text` or `text_file`, not both"
        );
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("bad.csv");
        std::fs::write(&binary, [b'a', b',', 0xff, b'\n']).unwrap();
        let message = invalid_message(
            "csv-to-json",
            json!({ "text_file": binary.display().to_string() }),
        );
        assert!(message.ends_with("is not UTF-8 text"), "{message}");
        let clash = invalid_message(
            "csv-to-json",
            json!({ "text": "a,a.b\n1,2", "unflatten": true }),
        );
        assert_ne!(clash, "");
    }

    fn json_csv(text: &str) -> String {
        run("json-to-csv", json!({ "text": text })).unwrap().text
    }

    #[test]
    fn json_to_csv_shapes() {
        assert_eq!(json_csv("[[1,2],[3]]"), "column_1,column_2\n1,2\n3,\n");
        assert_eq!(json_csv("[1,\"a\",null,true]"), "value\n1\na\n\"\"\ntrue\n");
        assert_eq!(json_csv("{\"a\":1}"), "a\n1\n");
        assert_eq!(json_csv("7"), "value\n7\n");
        assert_eq!(json_csv("[1,2][3]"), "column_1,column_2\n1,2\n3,\n");
        assert_eq!(
            json_csv("\u{feff}{\"a\":1}\n\n{\"b\":\"ü\"}\n"),
            "a,b\n1,\n,ü\n"
        );
        assert_eq!(
            json_csv("[{\"a.b\":1,\"a\":{\"b\":2,\"c\":{}}}]"),
            "a.b,a.c\n2,{}\n"
        );
        assert_eq!(
            run(
                "json-to-csv",
                json!({ "text": "[{\"a\":{\"b\":1}}]", "no_flatten": true, "delimiter": "semicolon" })
            )
            .unwrap()
            .text,
            "a\n\"{\"\"b\"\":1}\"\n"
        );
    }

    #[test]
    fn json_to_csv_errors() {
        assert_eq!(
            invalid_message("json-to-csv", json!({ "text": "[]" })),
            "the JSON holds no records"
        );
        assert_eq!(
            invalid_message("json-to-csv", json!({ "text": "[{\"a\":1},2]" })),
            "record 2 is a number; every record must be an object"
        );
        assert_eq!(
            invalid_message("json-to-csv", json!({ "text": "[{\"a\":1},[2]]" })),
            "record 2 is an array; every record must be an object"
        );
        let broken = invalid_message("json-to-csv", json!({ "text": "[{\"a\":1},{\"b\":}]" }));
        assert!(
            broken.starts_with("invalid JSON at line 1, column 15"),
            "{broken}"
        );
    }

    #[test]
    fn json_to_csv_deep_and_large() {
        let mut deep = String::from("1");
        for _ in 0..100 {
            deep = format!("{{\"k\":{deep}}}");
        }
        let csv = json_csv(&format!("[{deep}]"));
        let header = csv.lines().next().unwrap();
        assert_eq!(header, vec!["k"; 100].join("."));
        assert!(csv.ends_with("\n1\n"));
        let mut too_deep = String::from("1");
        for _ in 0..200 {
            too_deep = format!("[{too_deep}]");
        }
        let message = invalid_message("json-to-csv", json!({ "text": too_deep }));
        assert!(message.contains("recursion limit"), "{message}");
        let rows: Vec<Value> = (0..20_000)
            .map(
                |index| json!({ "id": index, "tags": [index], "meta": { "even": index % 2 == 0 } }),
            )
            .collect();
        let big = run(
            "json-to-csv",
            json!({ "text": Value::Array(rows).to_string() }),
        )
        .unwrap();
        assert_eq!(big.data["rows"], 20_000);
        assert_eq!(big.text.lines().count(), 20_001);
        assert_eq!(big.text.lines().nth(20_000), Some("19999,[19999],false"));
    }

    #[test]
    fn yaml_and_toml_edges() {
        assert_eq!(
            run(
                "yaml-json",
                json!({ "text": "a: ü\nb: \"\\u263A\"\n", "indent": 0 })
            )
            .unwrap()
            .text,
            r#"{"a":"ü","b":"☺"}"#
        );
        assert_eq!(
            run("yaml-json", json!({ "text": "\u{feff}[1, 2]" }))
                .unwrap()
                .text,
            "- 1\n- 2"
        );
        let huge = invalid_message(
            "yaml-json",
            json!({ "text": "n: 123456789012345678901234567890" }),
        );
        assert!(huge.starts_with("invalid YAML at line 1"), "{huge}");
        assert_eq!(
            invalid_message(
                "toml-json",
                json!({ "text": "{\"a\":18446744073709551615}" })
            ),
            "TOML integers must fit in 64-bit signed range; 18446744073709551615 at $.a is too large"
        );
        assert_eq!(
            invalid_message("toml-json", json!({ "text": "[1, 2]", "to": "toml" })),
            "TOML needs a JSON object at the top level"
        );
        let big = invalid_message("toml-json", json!({ "text": "a = 99999999999999999999" }));
        assert!(big.starts_with("invalid TOML at line 1"), "{big}");
        assert_eq!(
            run(
                "toml-json",
                json!({ "text": "{\"a\":1.5,\"b\":-9223372036854775808}" })
            )
            .unwrap()
            .text,
            "a = 1.5\nb = -9223372036854775808"
        );
    }
}
