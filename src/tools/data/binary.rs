use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Number, Value, json};

use super::formats::is_plain_number;
use super::json::{indent_unit, parse_json, render};
use super::table::{resolve_delimiter, strip_bom};
use super::{DATA_MAX, DELIMITER, OUT, emit, invalid, unsupported};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, file, flag, int, out, short, text};
use crate::{aliases, examples, params};

const INDENT: Param = int("indent", "Spaces per JSON level; 0 writes one line", 0, 8).default("2");
const BYTES: Param = choice(
    "bytes",
    "How to show binary strings in JSON",
    &["base64", "hex", "array"],
)
.default("base64");
const JSON_IN: Param = text("text", "The JSON document").pos().len(1, DATA_MAX);
const MAX_ROWS: usize = 1_048_576;
const MAX_COLUMNS: usize = 16_384;
const MAX_CELL: usize = 32_767;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "json-to-msgpack",
            Category::Data,
            "Encode JSON as a MessagePack file, reporting the size saved",
            params![JSON_IN, out("The .msgpack file to write")],
            json_to_msgpack,
        )
        .writes()
        .examples(examples![
            example("Encode a JSON file", r##"{"text_file":"{json}","output":"{out}/data.msgpack"}"##).expect("\"format\":\"msgpack\""),
            example("Encode inline JSON", r##"{"text":"{\"compact\":true,\"schema\":0}","output":"{out}/tiny.msgpack"}"##).expect("bytes: 18"),
        ])
        .aliases(aliases![alias("msgpack-encode", "Encode JSON as MessagePack")]),
        Tool::new(
            "msgpack-to-json",
            Category::Data,
            "Decode a MessagePack file (or a stream of values) to JSON, with binary, extension and timestamp values",
            params![file("input", "The MessagePack file").pos(), BYTES, INDENT, OUT],
            msgpack_to_json,
        )
        .writes()
        .examples(examples![
            example("Decode to JSON", r##"{"input":"{msgpack}","indent":0}"##).expect(r#"{"compact":true,"schema":0}"#),
        ])
        .aliases(aliases![alias("msgpack-decode", "Decode MessagePack to JSON")]),
        Tool::new(
            "json-to-cbor",
            Category::Data,
            "Encode JSON as a CBOR (RFC 8949) file, reporting the size saved",
            params![JSON_IN, out("The .cbor file to write")],
            json_to_cbor,
        )
        .writes()
        .examples(examples![
            example("Encode a JSON file", r##"{"text_file":"{json}","output":"{out}/data.cbor"}"##).expect("\"format\":\"cbor\""),
            example("Encode inline JSON", r##"{"text":"{\"a\":[1,2,3]}","output":"{out}/tiny.cbor"}"##).expect("bytes: 7"),
        ])
        .aliases(aliases![alias("cbor-encode", "Encode JSON as CBOR")]),
        Tool::new(
            "cbor-to-json",
            Category::Data,
            "Decode a CBOR file (or a CBOR sequence) to JSON, with byte strings, bignums and tags",
            params![
                file("input", "The CBOR file").pos(),
                BYTES,
                flag("keep_tags", "Wrap tagged values as {\"tag\": n, \"value\": v} instead of unwrapping them"),
                INDENT,
                OUT,
            ],
            cbor_to_json,
        )
        .writes()
        .examples(examples![
            example("Decode to JSON", r##"{"input":"{cbor}","indent":0}"##).expect(r#"{"a":[1,2,3]}"#),
        ])
        .aliases(aliases![alias("cbor-decode", "Decode CBOR to JSON")]),
        Tool::new(
            "plist-to-json",
            Category::Data,
            "Decode an Apple property list (binary, XML or old-style text, such as .plist, .webloc and .strings files) to JSON, with dates as RFC 3339 text",
            params![file("input", "The property list file").pos(), BYTES, INDENT, OUT],
            plist_to_json,
        )
        .writes()
        .examples(examples![
            example("Decode a binary plist", r##"{"input":"{plist}","indent":0}"##).expect(r#"{"name":"Kimoyo","count":3,"enabled":true"#),
        ])
        .aliases(aliases![
            alias("plist-decode", "Read a macOS or iOS property list as JSON"),
            alias("webloc-to-json", "Read the address saved in a macOS .webloc link file"),
        ]),
        Tool::new(
            "json-to-plist",
            Category::Data,
            "Encode JSON as an Apple property list, in XML or binary form",
            params![
                JSON_IN,
                choice("format", "xml writes the text form, binary the compact form macOS uses for preferences", &["xml", "binary"]).default("xml"),
                OUT,
            ],
            json_to_plist,
        )
        .writes()
        .examples(examples![
            example("JSON file to binary plist", r##"{"text_file":"{json}","format":"binary","output":"{out}/data.plist"}"##).expect("\"format\":\"plist\""),
            example("JSON to XML plist", r##"{"text":"{\"name\":\"Kimoyo\",\"count\":3}"}"##).expect("<key>count</key>"),
        ])
        .aliases(aliases![alias("plist-encode", "Write JSON as a property list")]),
        Tool::new(
            "csv-to-xlsx",
            Category::Data,
            "Convert CSV to an Excel .xlsx workbook with a bold, frozen, filterable header, real numbers and sized columns",
            params![
                text("text", "CSV data").pos().len(1, DATA_MAX),
                DELIMITER,
                flag("no_header", "The first row is data, not a header"),
                flag("text_only", "Store every cell as text instead of turning numbers and true/false into numbers and booleans"),
                short("sheet", "Worksheet name").len(1, 31).default("Sheet1"),
                out("The .xlsx file to write"),
            ],
            csv_to_xlsx,
        )
        .writes()
        .examples(examples![
            example("Convert a CSV file", r##"{"text_file":"{csv}","output":"{out}/people.xlsx"}"##).expect("rows: 6"),
            example("Name the sheet and keep text", r##"{"text":"zip,city\n02134,Boston\n94105,San Francisco\n","sheet":"Places","text_only":true,"output":"{out}/zips.xlsx"}"##).expect("sheet: Places"),
        ])
        .aliases(aliases![
            alias("csv-to-excel", "Convert CSV to an Excel workbook"),
            alias("tsv-to-xlsx", "Convert tab-separated values to Excel").preset(&[("delimiter", "tab")]),
        ]),
    ]
}

fn encoded_output(args: &Args, bytes: &[u8], json_bytes: usize, format: &str) -> Result<Output> {
    let path = output::target(args, None, "data", "", format);
    output::write(&path, bytes)?;
    let saved = if json_bytes == 0 {
        0.0
    } else {
        ((json_bytes as f64 - bytes.len() as f64) / json_bytes as f64 * 1000.0).round() / 10.0
    };
    Ok(Output::written(
        &[path],
        json!({ "format": format, "bytes": bytes.len(), "json_bytes": json_bytes, "saved_percent": saved }),
    ))
}

fn to_msgpack(value: &Value) -> rmpv::Value {
    match value {
        Value::Null => rmpv::Value::Nil,
        Value::Bool(flag) => rmpv::Value::Boolean(*flag),
        Value::Number(number) => {
            if let Some(unsigned) = number.as_u64() {
                rmpv::Value::from(unsigned)
            } else if let Some(signed) = number.as_i64() {
                rmpv::Value::from(signed)
            } else {
                rmpv::Value::F64(number.as_f64().unwrap_or_default())
            }
        }
        Value::String(text) => rmpv::Value::from(text.as_str()),
        Value::Array(items) => rmpv::Value::Array(items.iter().map(to_msgpack).collect()),
        Value::Object(map) => rmpv::Value::Map(
            map.iter()
                .map(|(key, child)| (rmpv::Value::from(key.as_str()), to_msgpack(child)))
                .collect(),
        ),
    }
}

fn json_to_msgpack(args: &Args) -> Result<Output> {
    let value = parse_json(args.str("text")?)?;
    let mut bytes = Vec::new();
    rmpv::encode::write_value(&mut bytes, &to_msgpack(&value))
        .context("failed to encode MessagePack")?;
    let json_bytes = serde_json::to_string(&value)?.len();
    encoded_output(args, &bytes, json_bytes, "msgpack")
}

fn to_cbor(value: &Value) -> ciborium::Value {
    match value {
        Value::Null => ciborium::Value::Null,
        Value::Bool(flag) => ciborium::Value::Bool(*flag),
        Value::Number(number) => {
            if let Some(unsigned) = number.as_u64() {
                ciborium::Value::Integer(unsigned.into())
            } else if let Some(signed) = number.as_i64() {
                ciborium::Value::Integer(signed.into())
            } else {
                ciborium::Value::Float(number.as_f64().unwrap_or_default())
            }
        }
        Value::String(text) => ciborium::Value::Text(text.clone()),
        Value::Array(items) => ciborium::Value::Array(items.iter().map(to_cbor).collect()),
        Value::Object(map) => ciborium::Value::Map(
            map.iter()
                .map(|(key, child)| (ciborium::Value::Text(key.clone()), to_cbor(child)))
                .collect(),
        ),
    }
}

fn json_to_cbor(args: &Args) -> Result<Output> {
    let value = parse_json(args.str("text")?)?;
    let mut bytes = Vec::new();
    ciborium::into_writer(&to_cbor(&value), &mut bytes)
        .map_err(|error| anyhow::anyhow!("failed to encode CBOR: {error}"))?;
    let json_bytes = serde_json::to_string(&value)?.len();
    encoded_output(args, &bytes, json_bytes, "cbor")
}

fn show_bytes(bytes: &[u8], mode: &str) -> Value {
    match mode {
        "hex" => Value::String(bytes.iter().fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })),
        "array" => Value::Array(bytes.iter().map(|byte| Value::from(*byte)).collect()),
        _ => Value::String(STANDARD.encode(bytes)),
    }
}

fn float_value(number: f64) -> Value {
    Number::from_f64(number).map_or_else(
        || {
            Value::String(if number.is_nan() {
                "NaN".to_owned()
            } else if number > 0.0 {
                "Infinity".to_owned()
            } else {
                "-Infinity".to_owned()
            })
        },
        Value::Number,
    )
}

fn key_text(value: Value) -> String {
    match value {
        Value::String(text) => text,
        other => other.to_string(),
    }
}

fn msgpack_timestamp(data: &[u8]) -> Option<String> {
    let (seconds, nanos) = match data.len() {
        4 => (i64::from(u32::from_be_bytes(data.try_into().ok()?)), 0),
        8 => {
            let raw = u64::from_be_bytes(data.try_into().ok()?);
            ((raw & 0x3_FFFF_FFFF) as i64, (raw >> 34) as i32)
        }
        12 => (
            i64::from_be_bytes(data[4..].try_into().ok()?),
            i32::from_be_bytes(data[..4].try_into().ok()?),
        ),
        _ => return None,
    };
    jiff::Timestamp::new(seconds, nanos)
        .ok()
        .map(|stamp| stamp.to_string())
}

fn from_msgpack(value: rmpv::Value, bytes: &str) -> Value {
    match value {
        rmpv::Value::Nil => Value::Null,
        rmpv::Value::Boolean(flag) => Value::Bool(flag),
        rmpv::Value::Integer(integer) => integer.as_u64().map_or_else(
            || integer.as_i64().map_or(Value::Null, Value::from),
            Value::from,
        ),
        rmpv::Value::F32(number) => float_value(f64::from(number)),
        rmpv::Value::F64(number) => float_value(number),
        rmpv::Value::String(text) => match text.into_str() {
            Some(text) => Value::String(text),
            None => Value::Null,
        },
        rmpv::Value::Binary(data) => show_bytes(&data, bytes),
        rmpv::Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| from_msgpack(item, bytes))
                .collect(),
        ),
        rmpv::Value::Map(entries) => Value::Object(
            entries
                .into_iter()
                .map(|(key, child)| {
                    (
                        key_text(from_msgpack(key, bytes)),
                        from_msgpack(child, bytes),
                    )
                })
                .collect(),
        ),
        rmpv::Value::Ext(kind, data) => match (kind, msgpack_timestamp(&data)) {
            (-1, Some(stamp)) => Value::String(stamp),
            _ => json!({ "ext": kind, "data": show_bytes(&data, bytes) }),
        },
    }
}

fn decoded_output(args: &Args, values: Vec<Value>, format: &str) -> Result<Output> {
    let count = values.len();
    let value = if count == 1 {
        values.into_iter().next().unwrap_or(Value::Null)
    } else {
        Value::Array(values)
    };
    let result = render(&value, indent_unit(args)?.as_deref())?;
    emit(
        args,
        result,
        "data",
        "json",
        json!({ "format": format, "values": count }),
    )
}

fn read_binary(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    if bytes.is_empty() {
        return Err(unsupported(format!("{} is empty", path.display())));
    }
    Ok(bytes)
}

fn msgpack_to_json(args: &Args) -> Result<Output> {
    let bytes = read_binary(&args.path("input")?)?;
    let mode = args.str("bytes")?;
    let mut cursor = Cursor::new(bytes.as_slice());
    let mut values = Vec::new();
    while (cursor.position() as usize) < bytes.len() {
        let at = cursor.position();
        let value = rmpv::decode::read_value(&mut cursor)
            .map_err(|error| unsupported(format!("not valid MessagePack at byte {at}: {error}")))?;
        values.push(from_msgpack(value, mode));
    }
    decoded_output(args, values, "msgpack")
}

fn cbor_integer(integer: ciborium::value::Integer) -> Value {
    let wide = i128::from(integer);
    u64::try_from(wide).map_or_else(
        |_| i64::try_from(wide).map_or_else(|_| Value::String(wide.to_string()), Value::from),
        Value::from,
    )
}

fn from_cbor(value: ciborium::Value, bytes: &str, keep_tags: bool) -> Value {
    match value {
        ciborium::Value::Integer(integer) => cbor_integer(integer),
        ciborium::Value::Bytes(data) => show_bytes(&data, bytes),
        ciborium::Value::Float(number) => float_value(number),
        ciborium::Value::Text(text) => Value::String(text),
        ciborium::Value::Bool(flag) => Value::Bool(flag),
        ciborium::Value::Tag(tag @ (2 | 3), inner)
            if matches!(*inner, ciborium::Value::Bytes(_)) =>
        {
            let ciborium::Value::Bytes(data) = *inner else {
                return Value::Null;
            };
            let magnitude = num_bigint::BigInt::from_bytes_be(num_bigint::Sign::Plus, &data);
            let number = if tag == 3 { -magnitude - 1 } else { magnitude };
            Value::String(number.to_string())
        }
        ciborium::Value::Tag(tag, inner) => {
            let inner = from_cbor(*inner, bytes, keep_tags);
            if keep_tags {
                json!({ "tag": tag, "value": inner })
            } else {
                inner
            }
        }
        ciborium::Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| from_cbor(item, bytes, keep_tags))
                .collect(),
        ),
        ciborium::Value::Map(entries) => Value::Object(
            entries
                .into_iter()
                .map(|(key, child)| {
                    (
                        key_text(from_cbor(key, bytes, keep_tags)),
                        from_cbor(child, bytes, keep_tags),
                    )
                })
                .collect(),
        ),
        _ => Value::Null,
    }
}

fn cbor_to_json(args: &Args) -> Result<Output> {
    let bytes = read_binary(&args.path("input")?)?;
    let mode = args.str("bytes")?;
    let keep_tags = args.bool("keep_tags");
    let mut cursor = Cursor::new(bytes.as_slice());
    let mut values = Vec::new();
    while (cursor.position() as usize) < bytes.len() {
        let at = cursor.position();
        let value: ciborium::Value = ciborium::from_reader(&mut cursor)
            .map_err(|error| unsupported(format!("not valid CBOR at byte {at}: {error}")))?;
        values.push(from_cbor(value, mode, keep_tags));
    }
    decoded_output(args, values, "cbor")
}

fn from_plist(value: plist::Value, bytes: &str) -> Value {
    match value {
        plist::Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| from_plist(item, bytes))
                .collect(),
        ),
        plist::Value::Dictionary(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| (key, from_plist(item, bytes)))
                .collect(),
        ),
        plist::Value::Boolean(flag) => Value::Bool(flag),
        plist::Value::Data(data) => show_bytes(&data, bytes),
        plist::Value::Date(date) => Value::String(date.to_xml_format()),
        plist::Value::Real(number) => float_value(number),
        plist::Value::Integer(integer) => integer.as_signed().map_or_else(
            || integer.as_unsigned().map_or(Value::Null, Value::from),
            Value::from,
        ),
        plist::Value::String(text) => Value::String(text),
        plist::Value::Uid(uid) => json!({ "uid": uid.get() }),
        _ => Value::Null,
    }
}

fn plist_text(bytes: &[u8]) -> Option<String> {
    let utf16 = |big: bool| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if big {
                    u16::from_be_bytes([pair[0], pair[1]])
                } else {
                    u16::from_le_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xff, 0xfe, ..] => utf16(false),
        [0xfe, 0xff, ..] => utf16(true),
        _ => std::str::from_utf8(bytes)
            .ok()
            .map(|text| text.trim_start_matches('\u{feff}').to_owned()),
    }
}

fn ascii_plist(text: &str) -> Option<plist::Value> {
    let parse = |source: &str| {
        plist::Value::from_reader_ascii(source.as_bytes())
            .ok()
            .filter(|value| matches!(value, plist::Value::Dictionary(_) | plist::Value::Array(_)))
    };
    parse(text).or_else(|| {
        (text.contains('=') && text.contains(';'))
            .then(|| parse(&format!("{{{text}\n}}")))
            .flatten()
    })
}

fn plist_to_json(args: &Args) -> Result<Output> {
    let bytes = read_binary(&args.path("input")?)?;
    let value = match plist::Value::from_reader(Cursor::new(&bytes)) {
        Ok(value) => value,
        Err(error) => plist_text(&bytes)
            .filter(|text| !text.trim_start().starts_with('<'))
            .and_then(|text| ascii_plist(&text))
            .ok_or_else(|| unsupported(format!("not a valid property list: {error}")))?,
    };
    let value = from_plist(value, args.str("bytes")?);
    let keys = value.as_object().map_or(0, serde_json::Map::len);
    let result = render(&value, indent_unit(args)?.as_deref())?;
    emit(
        args,
        result,
        "data",
        "json",
        json!({ "format": "plist", "keys": keys }),
    )
}

fn to_plist(value: &Value, path: &str) -> Result<plist::Value> {
    Ok(match value {
        Value::Null => {
            return Err(invalid(format!(
                "property lists have no null, found one at {path}; remove it or use a string"
            )));
        }
        Value::Bool(flag) => plist::Value::Boolean(*flag),
        Value::Number(number) => {
            if let Some(signed) = number.as_i64() {
                plist::Value::Integer(signed.into())
            } else if let Some(unsigned) = number.as_u64() {
                plist::Value::Integer(unsigned.into())
            } else {
                plist::Value::Real(number.as_f64().unwrap_or_default())
            }
        }
        Value::String(text) => plist::Value::String(text.clone()),
        Value::Array(items) => plist::Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| to_plist(item, &format!("{path}[{index}]")))
                .collect::<Result<_>>()?,
        ),
        Value::Object(map) => {
            let mut dictionary = plist::Dictionary::new();
            for (key, item) in map {
                drop(dictionary.insert(key.clone(), to_plist(item, &format!("{path}.{key}"))?));
            }
            plist::Value::Dictionary(dictionary)
        }
    })
}

fn json_to_plist(args: &Args) -> Result<Output> {
    let source = parse_json(args.str("text")?)?;
    let value = to_plist(&source, "$")?;
    let mut bytes = Vec::new();
    if args.str("format")? == "binary" {
        value
            .to_writer_binary(&mut bytes)
            .context("failed to encode the property list")?;
        let json_bytes = serde_json::to_string(&source)?.len();
        return encoded_output(args, &bytes, json_bytes, "plist");
    }
    value
        .to_writer_xml(&mut bytes)
        .context("failed to encode the property list")?;
    let text = String::from_utf8(bytes).context("the property list is not UTF-8")?;
    emit(args, text, "data", "plist", json!({ "format": "plist" }))
}

fn column_name(mut index: usize) -> String {
    let mut name = Vec::new();
    loop {
        name.push(b'A' + (index % 26) as u8);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).unwrap_or_default()
}

fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    for (index, c) in chars.iter().enumerate() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(*c),
            '_' if chars.get(index + 1) == Some(&'x')
                && chars.get(index + 6) == Some(&'_')
                && chars[index + 2..index + 6]
                    .iter()
                    .all(char::is_ascii_hexdigit) =>
            {
                out.push_str("_x005F_");
            }
            c if (*c as u32) < 0x20 || matches!(*c, '\u{fffe}' | '\u{ffff}') => {
                let _ = write!(out, "_x{:04X}_", *c as u32);
            }
            other => out.push(*other),
        }
    }
    out
}

enum Cell<'a> {
    Number(&'a str),
    Bool(bool),
    Text(&'a str),
}

fn classify(cell: &str, text_only: bool) -> Option<Cell<'_>> {
    if cell.is_empty() {
        return None;
    }
    if text_only {
        return Some(Cell::Text(cell));
    }
    let digits = cell.bytes().filter(u8::is_ascii_digit).count();
    if is_plain_number(cell) && digits <= 15 && cell.parse::<f64>().is_ok_and(f64::is_finite) {
        return Some(Cell::Number(cell));
    }
    match cell {
        "true" | "TRUE" | "True" => Some(Cell::Bool(true)),
        "false" | "FALSE" | "False" => Some(Cell::Bool(false)),
        _ => Some(Cell::Text(cell)),
    }
}

fn sheet_name(raw: &str) -> Result<&str> {
    let name = raw.trim();
    if name.is_empty()
        || name.contains(['[', ']', ':', '*', '?', '/', '\\'])
        || name.starts_with('\'')
        || name.ends_with('\'')
        || name.eq_ignore_ascii_case("history")
    {
        return Err(invalid(format!(
            "`{raw}` is not a valid sheet name; avoid [ ] : * ? / \\ and leading or trailing quotes"
        )));
    }
    Ok(name)
}

fn csv_reader(text: &str, delimiter: u8) -> csv::Reader<&[u8]> {
    csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes())
}

struct Shape {
    rows: usize,
    columns: usize,
    widths: Vec<usize>,
}

fn measure(text: &str, delimiter: u8) -> Result<Shape> {
    let mut reader = csv_reader(text, delimiter);
    let mut record = csv::StringRecord::new();
    let mut shape = Shape {
        rows: 0,
        columns: 0,
        widths: Vec::new(),
    };
    while reader
        .read_record(&mut record)
        .map_err(|error| invalid(format!("CSV could not be read: {error}")))?
    {
        shape.rows += 1;
        if shape.rows > MAX_ROWS {
            return Err(invalid(format!(
                "Excel sheets hold at most {MAX_ROWS} rows"
            )));
        }
        if record.len() > MAX_COLUMNS {
            return Err(invalid(format!(
                "row {} has {} columns; Excel sheets hold at most {MAX_COLUMNS}",
                shape.rows,
                record.len()
            )));
        }
        shape.columns = shape.columns.max(record.len());
        if shape.widths.len() < record.len() {
            shape.widths.resize(record.len(), 0);
        }
        for (index, cell) in record.iter().enumerate() {
            let length = cell.chars().count();
            if length > MAX_CELL {
                return Err(invalid(format!(
                    "row {}, column {} holds {length} characters; Excel cells hold at most {MAX_CELL}",
                    shape.rows,
                    index + 1
                )));
            }
            let widest = cell
                .lines()
                .map(|line| line.chars().count())
                .max()
                .unwrap_or(0);
            shape.widths[index] = shape.widths[index].max(widest);
        }
    }
    Ok(shape)
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;

const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;

fn write_sheet<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    text: &str,
    delimiter: u8,
    shape: &Shape,
    header: bool,
    text_only: bool,
) -> Result<()> {
    let last = format!(
        "{}{}",
        column_name(shape.columns.max(1) - 1),
        shape.rows.max(1)
    );
    let mut head = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    );
    let _ = write!(head, r#"<dimension ref="A1:{last}"/>"#);
    if header && shape.rows > 1 {
        head.push_str(r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#);
    }
    if !shape.widths.is_empty() {
        head.push_str("<cols>");
        for (index, width) in shape.widths.iter().enumerate() {
            let width = (*width).clamp(6, 60) + 2;
            let _ = write!(
                head,
                r#"<col min="{0}" max="{0}" width="{width}" customWidth="1"/>"#,
                index + 1
            );
        }
        head.push_str("</cols>");
    }
    head.push_str("<sheetData>");
    zip.write_all(head.as_bytes())?;
    let mut reader = csv_reader(text, delimiter);
    let mut record = csv::StringRecord::new();
    let mut number = 0usize;
    let mut row = String::new();
    while reader
        .read_record(&mut record)
        .map_err(|error| invalid(format!("CSV could not be read: {error}")))?
    {
        number += 1;
        row.clear();
        let _ = write!(row, r#"<row r="{number}">"#);
        let bold = header && number == 1;
        for (index, cell) in record.iter().enumerate() {
            let reference = format!("{}{number}", column_name(index));
            let classified = if bold {
                (!cell.is_empty()).then_some(Cell::Text(cell))
            } else {
                classify(cell, text_only)
            };
            match classified {
                None => {}
                Some(Cell::Number(value)) => {
                    let _ = write!(row, r#"<c r="{reference}"><v>{value}</v></c>"#);
                }
                Some(Cell::Bool(flag)) => {
                    let _ = write!(
                        row,
                        r#"<c r="{reference}" t="b"><v>{}</v></c>"#,
                        u8::from(flag)
                    );
                }
                Some(Cell::Text(value)) => {
                    let style = if bold {
                        r#" s="1""#
                    } else if value.contains('\n') {
                        r#" s="2""#
                    } else {
                        ""
                    };
                    let _ = write!(
                        row,
                        r#"<c r="{reference}"{style} t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                        xml_text(value)
                    );
                }
            }
        }
        row.push_str("</row>");
        zip.write_all(row.as_bytes())?;
    }
    let mut tail = String::from("</sheetData>");
    if header && shape.rows > 1 && shape.columns > 0 {
        let _ = write!(tail, r#"<autoFilter ref="A1:{last}"/>"#);
    }
    tail.push_str("</worksheet>");
    zip.write_all(tail.as_bytes())?;
    Ok(())
}

fn write_xlsx(
    path: &PathBuf,
    text: &str,
    delimiter: u8,
    sheet: &str,
    header: bool,
    text_only: bool,
) -> Result<Shape> {
    let text = strip_bom(text);
    let shape = measure(text, delimiter)?;
    if shape.rows == 0 {
        return Err(invalid("the CSV has no rows"));
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let file =
        fs::File::create(path).with_context(|| format!("failed to write {}", path.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let workbook = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets>{}</workbook>"#,
        xml_text(sheet),
        if header && shape.rows > 1 {
            format!(
                r#"<definedNames><definedName name="_xlnm._FilterDatabase" localSheetId="0" hidden="1">'{}'!$A$1:${}${}</definedName></definedNames>"#,
                xml_text(&sheet.replace('\'', "''")),
                column_name(shape.columns.max(1) - 1),
                shape.rows
            )
        } else {
            String::new()
        }
    );
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("xl/workbook.xml", workbook.as_str()),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS),
        ("xl/styles.xml", STYLES),
    ] {
        zip.start_file(name, options)?;
        zip.write_all(body.as_bytes())?;
    }
    zip.start_file("xl/worksheets/sheet1.xml", options)?;
    write_sheet(&mut zip, text, delimiter, &shape, header, text_only)?;
    let mut writer = zip.finish().context("failed to finish the workbook")?;
    writer.flush()?;
    Ok(shape)
}

fn csv_to_xlsx(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let sheet = sheet_name(args.str("sheet")?)?;
    let delimiter = resolve_delimiter(strip_bom(text), args.str("delimiter")?);
    let path = output::target(args, None, "data", "", "xlsx");
    let header = !args.bool("no_header");
    let shape = write_xlsx(
        &path,
        text,
        delimiter,
        sheet,
        header,
        args.bool("text_only"),
    )?;
    let data_rows = if header { shape.rows - 1 } else { shape.rows };
    Ok(Output::written(
        &[path],
        json!({ "sheet": sheet, "rows": data_rows, "columns": shape.columns }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{Data, Reader, open_workbook_auto};

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    fn is_invalid(error: &anyhow::Error) -> bool {
        error.downcast_ref::<crate::spec::Invalid>().is_some()
    }

    fn is_unsupported(error: &anyhow::Error) -> bool {
        error.downcast_ref::<crate::spec::Unsupported>().is_some()
    }

    fn path_arg(path: &Path) -> String {
        path.display().to_string()
    }

    #[test]
    fn msgpack_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("x.msgpack");
        let source = json!({ "id": 18446744073709551615u64, "neg": -9223372036854775808i64, "pi": 3.25, "name": "Zoë 🎉", "tags": [], "nested": { "ok": true, "none": null } });
        let written = run(
            "json-to-msgpack",
            json!({ "text": source.to_string(), "output": path_arg(&target) }),
        )
        .unwrap();
        assert!(written.text.starts_with("Wrote "), "{}", written.text);
        assert_eq!(written.data["format"], "msgpack");
        let bytes = fs::read(&target).unwrap();
        assert_eq!(written.data["bytes"], bytes.len());
        assert_eq!(bytes[0], 0x86);
        let back = run(
            "msgpack-to-json",
            json!({ "input": path_arg(&target), "indent": 0 }),
        )
        .unwrap();
        let parsed: Value = serde_json::from_str(&back.text).unwrap();
        assert_eq!(parsed, source);
    }

    #[test]
    fn msgpack_special_values() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("special.msgpack");
        let mut bytes = Vec::new();
        let values = [
            rmpv::Value::Map(vec![
                (rmpv::Value::from(7), rmpv::Value::Binary(vec![0, 255])),
                (rmpv::Value::Boolean(true), rmpv::Value::F32(f32::NAN)),
                (
                    rmpv::Value::from("when"),
                    rmpv::Value::Ext(-1, 1_700_000_000u32.to_be_bytes().to_vec()),
                ),
                (rmpv::Value::from("ext"), rmpv::Value::Ext(5, vec![1, 2])),
            ]),
            rmpv::Value::from(1),
        ];
        for value in &values {
            rmpv::encode::write_value(&mut bytes, value).unwrap();
        }
        fs::write(&target, &bytes).unwrap();
        let hex = run(
            "msgpack-to-json",
            json!({ "input": path_arg(&target), "bytes": "hex", "indent": 0 }),
        )
        .unwrap();
        assert_eq!(
            hex.text,
            r#"[{"7":"00ff","true":"NaN","when":"2023-11-14T22:13:20Z","ext":{"ext":5,"data":"0102"}},1]"#
        );
        assert_eq!(hex.data["values"], 2);
        let array = run(
            "msgpack-to-json",
            json!({ "input": path_arg(&target), "bytes": "array", "indent": 0 }),
        )
        .unwrap();
        assert!(array.text.starts_with(r#"[{"7":[0,255]"#), "{}", array.text);
        fs::write(&target, [0x92, 0x01]).unwrap();
        let truncated = run("msgpack-to-json", json!({ "input": path_arg(&target) })).unwrap_err();
        assert!(is_unsupported(&truncated));
        assert!(
            truncated
                .to_string()
                .starts_with("not valid MessagePack at byte 0"),
            "{truncated}"
        );
        fs::write(&target, []).unwrap();
        let empty = run("msgpack-to-json", json!({ "input": path_arg(&target) })).unwrap_err();
        assert!(is_unsupported(&empty));
    }

    #[test]
    fn cbor_round_trip_and_specials() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("x.cbor");
        let written = run(
            "json-to-cbor",
            json!({ "text": "{\"a\":[1,2,3]}", "output": path_arg(&target) }),
        )
        .unwrap();
        assert_eq!(
            fs::read(&target).unwrap(),
            vec![0xa1, 0x61, 0x61, 0x83, 0x01, 0x02, 0x03]
        );
        assert_eq!(written.data["bytes"], 7);
        assert_eq!(written.data["json_bytes"], 13);
        assert_eq!(written.data["saved_percent"], 46.2);
        let source = json!({ "big": 18446744073709551615u64, "neg": -5, "f": 1.5, "s": "日本", "n": null, "list": [true, false] });
        run(
            "json-to-cbor",
            json!({ "text": source.to_string(), "output": path_arg(&target) }),
        )
        .unwrap();
        let back = run(
            "cbor-to-json",
            json!({ "input": path_arg(&target), "indent": 0 }),
        )
        .unwrap();
        assert_eq!(serde_json::from_str::<Value>(&back.text).unwrap(), source);
        let tagged = [
            0x83, 0xc2, 0x49, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0xc3, 0x41, 0x00, 0xc1, 0x1a, 0x65,
            0x53, 0xf1, 0x00, 0x44, 0xde, 0xad, 0xbe, 0xef,
        ];
        fs::write(&target, tagged).unwrap();
        let unwrapped = run(
            "cbor-to-json",
            json!({ "input": path_arg(&target), "indent": 0 }),
        )
        .unwrap();
        assert_eq!(
            unwrapped.text,
            r#"[["18446744073709551616",-1,1700000000],"3q2+7w=="]"#
        );
        let kept = run(
            "cbor-to-json",
            json!({ "input": path_arg(&target), "indent": 0, "keep_tags": true, "bytes": "hex" }),
        )
        .unwrap();
        assert_eq!(
            kept.text,
            r#"[["18446744073709551616",-1,{"tag":1,"value":1700000000}],"deadbeef"]"#
        );
        fs::write(&target, [0xff, 0xff]).unwrap();
        let bad = run("cbor-to-json", json!({ "input": path_arg(&target) })).unwrap_err();
        assert!(is_unsupported(&bad));
    }

    #[test]
    fn xlsx_round_trip_with_calamine() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("book.xlsx");
        let csv = "\u{feff}name,score,zip,ok,note\r\nZoë,91.5,02134,true,\"multi\nline\"\nA & B <c>,1e3,9,FALSE,_x0041_\n\u{1}ctl,,123456789012345678,yes,=SUM(A1)\n";
        let written = run(
            "csv-to-xlsx",
            json!({ "text": csv, "sheet": "Data's", "output": path_arg(&target) }),
        )
        .unwrap();
        assert!(written.text.starts_with("Wrote "), "{}", written.text);
        assert_eq!(written.data["rows"], 3);
        assert_eq!(written.data["columns"], 5);
        let mut book = open_workbook_auto(&target).unwrap();
        assert_eq!(book.sheet_names(), vec!["Data's".to_owned()]);
        let range = book.worksheet_range("Data's").unwrap();
        let rows: Vec<Vec<Data>> = range.rows().map(<[Data]>::to_vec).collect();
        assert_eq!(rows[0][0], Data::String("name".to_owned()));
        assert_eq!(rows[1][0], Data::String("Zoë".to_owned()));
        assert_eq!(rows[1][1], Data::Float(91.5));
        assert_eq!(rows[1][2], Data::String("02134".to_owned()));
        assert_eq!(rows[1][3], Data::Bool(true));
        assert_eq!(rows[1][4], Data::String("multi\nline".to_owned()));
        assert_eq!(rows[2][0], Data::String("A & B <c>".to_owned()));
        assert_eq!(rows[2][1], Data::Float(1000.0));
        assert_eq!(rows[2][3], Data::Bool(false));
        assert_eq!(rows[2][4], Data::String("_x0041_".to_owned()));
        assert_eq!(rows[3][0], Data::String("\u{1}ctl".to_owned()));
        assert_eq!(rows[3][1], Data::Empty);
        assert_eq!(rows[3][2], Data::String("123456789012345678".to_owned()));
        assert_eq!(rows[3][4], Data::String("=SUM(A1)".to_owned()));
    }

    #[test]
    fn xlsx_options_and_errors() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("plain.xlsx");
        run(
            "tsv-to-xlsx",
            json!({ "text": "1\t2\n3\t4\t5\n", "no_header": true, "text_only": true, "output": path_arg(&target) }),
        )
        .unwrap();
        let mut book = open_workbook_auto(&target).unwrap();
        let range = book.worksheet_range("Sheet1").unwrap();
        let rows: Vec<Vec<Data>> = range.rows().map(<[Data]>::to_vec).collect();
        assert_eq!(
            rows[0],
            vec![
                Data::String("1".to_owned()),
                Data::String("2".to_owned()),
                Data::Empty
            ]
        );
        assert_eq!(rows[1][2], Data::String("5".to_owned()));
        let bad = run(
            "csv-to-xlsx",
            json!({ "text": "a\n1\n", "sheet": "a/b", "output": path_arg(&dir.path().join("x.xlsx")) }),
        )
        .unwrap_err();
        assert!(is_invalid(&bad));
        let long = run(
            "csv-to-xlsx",
            json!({ "text": format!("a\n{}\n", "x".repeat(MAX_CELL + 1)), "output": path_arg(&dir.path().join("y.xlsx")) }),
        )
        .unwrap_err();
        assert_eq!(
            long.to_string(),
            "row 2, column 1 holds 32768 characters; Excel cells hold at most 32767"
        );
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(16_383), "XFD");
    }

    #[test]
    fn plist_round_trips_through_binary_and_xml() {
        let dir = tempfile::tempdir().unwrap();
        let source = json!({ "name": "Zoë", "count": -3, "big": 18446744073709551615u64, "ratio": 2.5, "on": true, "list": [1, "x"], "nested": { "a": [] } });
        for format in ["binary", "xml"] {
            let target = dir.path().join(format!("{format}.plist"));
            let written = run(
                "json-to-plist",
                json!({ "text": source.to_string(), "format": format, "output": path_arg(&target) }),
            )
            .unwrap();
            assert!(written.text.starts_with("Wrote "), "{}", written.text);
            let bytes = fs::read(&target).unwrap();
            assert_eq!(bytes.starts_with(b"bplist00"), format == "binary");
            let back = run(
                "plist-to-json",
                json!({ "input": path_arg(&target), "indent": 0 }),
            )
            .unwrap();
            assert_eq!(serde_json::from_str::<Value>(&back.text).unwrap(), source);
        }
        let printed = run("json-to-plist", json!({ "text": "{\"a\":1}" })).unwrap();
        assert!(printed.text.contains("<key>a</key>"), "{}", printed.text);
        let null = run("json-to-plist", json!({ "text": "{\"a\":[null]}" })).unwrap_err();
        assert!(is_invalid(&null), "{null:#}");
        assert!(null.to_string().contains("$.a[0]"), "{null}");
    }

    #[test]
    fn plist_reads_dates_data_and_text_forms() {
        let dir = tempfile::tempdir().unwrap();
        let mut dictionary = plist::Dictionary::new();
        let date = plist::Date::from_xml_format("2024-01-01T00:00:00Z").unwrap();
        drop(dictionary.insert("when".to_owned(), plist::Value::Date(date)));
        drop(dictionary.insert("blob".to_owned(), plist::Value::Data(vec![0, 255])));
        drop(dictionary.insert("ref".to_owned(), plist::Value::Uid(plist::Uid::new(7))));
        let binary = dir.path().join("special.plist");
        plist::Value::Dictionary(dictionary)
            .to_file_binary(&binary)
            .unwrap();
        let decoded = run(
            "plist-to-json",
            json!({ "input": path_arg(&binary), "bytes": "hex", "indent": 0 }),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&decoded.text).unwrap(),
            json!({ "when": "2024-01-01T00:00:00Z", "blob": "00ff", "ref": { "uid": 7 } })
        );
        let strings = dir.path().join("Localizable.strings");
        fs::write(&strings, "/* greeting */\n\"Hello\" = \"Bonjour\";\n").unwrap();
        let utf16 = dir.path().join("utf16.strings");
        let mut wide = vec![0xff, 0xfe];
        for unit in "\"Bye\" = \"Au revoir\";".encode_utf16() {
            wide.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&utf16, wide).unwrap();
        for (path, expected) in [
            (&strings, json!({ "Hello": "Bonjour" })),
            (&utf16, json!({ "Bye": "Au revoir" })),
        ] {
            let decoded = run(
                "plist-to-json",
                json!({ "input": path_arg(path), "indent": 0 }),
            )
            .unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&decoded.text).unwrap(),
                expected
            );
        }
        let junk = dir.path().join("junk.plist");
        fs::write(&junk, "just words").unwrap();
        let error = run("plist-to-json", json!({ "input": path_arg(&junk) })).unwrap_err();
        assert!(is_unsupported(&error), "{error:#}");
    }
}
