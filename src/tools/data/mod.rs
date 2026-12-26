use anyhow::Result;
use serde_json::{Map, Value};

use crate::output::{self, Output};
use crate::registry::Tool;
use crate::spec::{Args, Invalid, Param, choice, out};

mod binary;
mod chart;
mod convert;
mod csvtools;
mod formats;
mod har;
mod json;
mod markup;
mod mock;
mod patch;
mod query;
mod schema;
pub mod sheet;
mod sink;
mod sql;
mod stats;
mod table;
mod tables;
mod yaml_out;

pub const DATA_MAX: usize = 1 << 30;

pub const OUT: Param = out("Write the result to this file instead of printing it");

pub const DELIMITER: Param = choice(
    "delimiter",
    "Field separator of the input; auto detects comma, tab, semicolon or pipe",
    &["auto", "comma", "tab", "semicolon", "pipe"],
)
.default("auto");

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(json::tools());
    tools.extend(query::tools());
    tools.extend(schema::tools());
    tools.extend(convert::tools());
    tools.extend(markup::tools());
    tools.extend(csvtools::tools());
    tools.extend(chart::tools());
    tools.extend(stats::tools());
    tools.extend(sql::tools());
    tools.extend(mock::tools());
    tools.extend(sheet::tools());
    tools.extend(formats::tools());
    tools.extend(binary::tools());
    tools.extend(patch::tools());
    tools.extend(tables::tools());
    tools.extend(har::tools());
    tools
}

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn emit(args: &Args, text: String, base: &str, ext: &str, facts: Value) -> Result<Output> {
    if args.has("output") {
        let path = output::target(args, None, base, "", ext);
        let mut body = text;
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        output::write(&path, body.as_bytes())?;
        let mut facts = facts;
        if let Some(map) = facts.as_object_mut() {
            drop(map.remove("bytes"));
        }
        return Ok(Output::written(&[path], facts));
    }
    let mut data = match facts {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    drop(data.insert("result".to_owned(), Value::String(text.clone())));
    Ok(Output::with(text, Value::Object(data)))
}

pub fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |index| index + 1);
    let column = before[start..].chars().count() + 1;
    (line, column)
}

pub fn excerpt(text: &str, line: usize, column: usize) -> String {
    let Some(source) = text.lines().nth(line.saturating_sub(1)) else {
        return String::new();
    };
    let chars: Vec<char> = source.chars().collect();
    let column = column.max(1).min(chars.len() + 1);
    let start = column.saturating_sub(40).max(1);
    let end = (start + 79).min(chars.len());
    let shown: String = chars
        .get(start - 1..end)
        .map_or_else(String::new, |slice| slice.iter().collect());
    let prefix = if start > 1 { "..." } else { "" };
    let caret = " ".repeat(prefix.len() + column - start);
    format!("{prefix}{shown}\n{caret}^")
}

#[cfg(test)]
pub fn run_tool(name: &str, args: Value) -> Result<Output> {
    let all: &'static [Tool] = Box::leak(tools().into_boxed_slice());
    let found = all
        .iter()
        .find_map(|tool| {
            if tool.name == name {
                Some(crate::registry::Found { tool, alias: None })
            } else {
                tool.aliases
                    .iter()
                    .find(|alias| alias.name == name)
                    .map(|alias| crate::registry::Found {
                        tool,
                        alias: Some(alias),
                    })
            }
        })
        .unwrap();
    let mut map = args.as_object().cloned().unwrap_or_default();
    found.apply_preset(&mut map);
    (found.tool.run)(&crate::spec::validate_tool(
        found.tool.name,
        found.tool.params,
        map,
    )?)
}
