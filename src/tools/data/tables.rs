use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use anyhow::Result;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde_json::{Map, Value, json};

use super::table;
use super::{DATA_MAX, OUT, emit, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, short, text};
use crate::{aliases, examples, params};

const TO: Param = choice("to", "Output format", &["csv", "tsv", "json"]).default("csv");
const TABLE_INDEX: Param = int(
    "table",
    "Which table to convert, counting from 1 in document order",
    1,
    100_000,
)
.default("1");
const LIST: Param = flag(
    "list",
    "Only list the tables found, with their size and header",
);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "html-table-to-csv",
            Category::Data,
            "Extract a table from HTML to CSV, TSV or JSON, expanding colspan and rowspan and decoding entities",
            params![
                text("text", "HTML containing one or more <table> elements").pos().len(1, DATA_MAX),
                TABLE_INDEX,
                choice("header", "auto uses the first row when it is all <th> cells", &["auto", "first-row", "none"]).default("auto"),
                choice("spans", "Fill cells covered by colspan or rowspan with the spanning value or leave them empty", &["repeat", "empty"]).default("repeat"),
                TO,
                LIST,
                OUT,
            ],
            html_table_to_csv,
        )
        .writes()
        .examples(examples![
            example("Table to CSV", r##"{"text":"<table><tr><th>Name</th><th>Score</th></tr><tr><td>Zoë &amp; Ada</td><td>91.5</td></tr><tr><td colspan=\"2\">Total</td></tr></table>"}"##).expect("Name,Score\nZoë & Ada,91.5\nTotal,Total"),
            example("List the tables on a page", r##"{"text":"<table><caption>Prices</caption><tr><th>Item</th></tr><tr><td>Tea</td></tr></table><table><tr><td>x</td></tr></table>","list":true}"##).expect("2 tables"),
            example("Second table as JSON", r##"{"text":"<table><tr><td>skip</td></tr></table><table><thead><tr><th>id</th><th>city</th></tr></thead><tbody><tr><td>1</td><td>Zürich</td></tr></tbody></table>","table":2,"to":"json"}"##).expect(r#""city": "Zürich""#),
        ])
        .aliases(aliases![
            alias("html-table-to-json", "Extract an HTML table as JSON").preset(&[("to", "json")]),
            alias("html-table-extractor", "Pull tables out of HTML"),
        ]),
        Tool::new(
            "markdown-table-to-csv",
            Category::Data,
            "Convert a GitHub-flavored Markdown table to CSV, TSV or JSON, with inline formatting stripped",
            params![
                text("text", "Markdown containing one or more pipe tables").pos().len(1, DATA_MAX),
                TABLE_INDEX,
                TO,
                LIST,
                OUT,
            ],
            markdown_table_to_csv,
        )
        .writes()
        .examples(examples![
            example("Table to CSV", r##"{"text":"| Tool | Speed |\n| :--- | ---: |\n| **kimoyo** | `fast` |\n| a \\| b | 2 |\n"}"##).expect("Tool,Speed\nkimoyo,fast\na | b,2"),
            example("Table from a file as JSON", r##"{"text_file":"{md}","to":"json"}"##).expect(r#""Bug": "Crash""#),
        ])
        .aliases(aliases![
            alias("markdown-table-to-json", "Convert a Markdown table to JSON").preset(&[("to", "json")]),
            alias("md-table-to-csv", "Convert a Markdown table to CSV"),
        ]),
        Tool::new(
            "sql-insert-to-csv",
            Category::Data,
            "Turn SQL INSERT statements (MySQL, PostgreSQL, SQLite dumps) back into CSV, TSV or typed JSON rows",
            params![
                text("text", "SQL containing INSERT INTO ... VALUES statements").pos().len(1, DATA_MAX),
                short("table", "Table to extract when the SQL inserts into several").len(1, 200).optional(),
                choice("backslash", "Whether backslashes escape characters inside strings; auto treats them as escapes when the dump uses MySQL backticks", &["auto", "escape", "literal"]).default("auto"),
                TO,
                LIST,
                OUT,
            ],
            sql_insert_to_csv,
        )
        .writes()
        .examples(examples![
            example("Inserts to CSV", r##"{"text":"INSERT INTO users (id, name, email) VALUES (1, 'Ada', 'ada@example.com'), (2, 'O''Brien', NULL);"}"##).expect("id,name,email\n1,Ada,ada@example.com\n2,O'Brien,"),
            example("Typed JSON from a MySQL dump", r##"{"text":"INSERT INTO `orders` VALUES (7,'Zoë',19.99,TRUE,NOW());","to":"json"}"##).expect(r#""column_5": "NOW()""#),
            example("Pick one table", r##"{"text":"INSERT INTO a (x) VALUES (1);\nINSERT INTO b (y) VALUES ('two');","table":"b"}"##).expect("y\ntwo"),
        ])
        .aliases(aliases![
            alias("sql-to-csv", "Convert SQL INSERT statements to CSV"),
            alias("sql-insert-to-json", "Convert SQL INSERT statements to JSON").preset(&[("to", "json")]),
        ]),
    ]
}

struct Grid {
    caption: String,
    headers: Vec<String>,
    rows: Vec<Vec<Value>>,
}

fn unique_headers(headers: Vec<String>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    headers
        .into_iter()
        .enumerate()
        .map(|(index, header)| {
            let base = if header.trim().is_empty() {
                format!("column_{}", index + 1)
            } else {
                header
            };
            let count = seen.entry(base.clone()).or_insert(0);
            *count += 1;
            if *count == 1 {
                base
            } else {
                format!("{base}_{count}")
            }
        })
        .collect()
}

fn cell_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn emit_grid(args: &Args, grid: &Grid, mut facts: Map<String, Value>) -> Result<Output> {
    drop(facts.insert("rows".to_owned(), json!(grid.rows.len())));
    drop(facts.insert("columns".to_owned(), json!(grid.headers.len())));
    let to = args.str("to")?;
    if to == "json" {
        let headers = unique_headers(grid.headers.clone());
        let objects: Vec<Value> = grid
            .rows
            .iter()
            .map(|row| {
                Value::Object(
                    headers
                        .iter()
                        .cloned()
                        .zip(row.iter().cloned().chain(std::iter::repeat(Value::Null)))
                        .collect(),
                )
            })
            .collect();
        let result = serde_json::to_string_pretty(&objects)?;
        return emit(args, result, "table", "json", Value::Object(facts));
    }
    let delimiter = if to == "tsv" { b'\t' } else { b',' };
    let rows: Vec<Vec<String>> = grid
        .rows
        .iter()
        .map(|row| row.iter().map(cell_string).collect())
        .collect();
    let result = table::write(Some(&grid.headers), &rows, delimiter)?;
    emit(args, result, "table", to, Value::Object(facts))
}

fn list_grids(grids: &[Grid], kind: &str) -> Output {
    let mut lines = vec![format!(
        "{} {kind}{}",
        grids.len(),
        if grids.len() == 1 { "" } else { "s" }
    )];
    let mut items = Vec::new();
    for (index, grid) in grids.iter().enumerate() {
        let mut line = format!(
            "{}. {} rows x {} columns",
            index + 1,
            grid.rows.len(),
            grid.headers.len()
        );
        if !grid.caption.is_empty() {
            let _ = write!(line, ", \"{}\"", grid.caption);
        }
        let preview: Vec<&str> = grid.headers.iter().take(8).map(String::as_str).collect();
        if !preview.is_empty() {
            let _ = write!(line, ": {}", preview.join(" | "));
        }
        lines.push(line);
        items.push(json!({
            "index": index + 1,
            "caption": grid.caption,
            "rows": grid.rows.len(),
            "columns": grid.headers.len(),
            "headers": grid.headers,
        }));
    }
    let text = lines.join("\n");
    Output::with(text, json!({ "count": grids.len(), "tables": items }))
}

fn pick(mut grids: Vec<Grid>, args: &Args, kind: &str) -> Result<(Grid, usize)> {
    let count = grids.len();
    if count == 0 {
        return Err(invalid(format!("no {kind}s found")));
    }
    let index = args.usize("table")?;
    if index > count {
        return Err(invalid(format!(
            "asked for {kind} {index}, but there {} only {count}",
            if count == 1 { "is" } else { "are" }
        )));
    }
    Ok((grids.swap_remove(index - 1), count))
}

#[derive(Default)]
struct HtmlCell {
    text: String,
    colspan: usize,
    rowspan: usize,
    header: bool,
}

#[derive(Default)]
struct HtmlTable {
    order: usize,
    caption: String,
    in_caption: bool,
    rows: Vec<Vec<HtmlCell>>,
    row_open: bool,
    cell: Option<HtmlCell>,
}

impl HtmlTable {
    fn close_cell(&mut self) {
        if let Some(cell) = self.cell.take() {
            if !self.row_open {
                self.rows.push(Vec::new());
                self.row_open = true;
            }
            if let Some(row) = self.rows.last_mut() {
                row.push(cell);
            }
        }
    }

    fn close_row(&mut self) {
        self.close_cell();
        self.row_open = false;
    }
}

#[derive(Default)]
struct HtmlState {
    open: Vec<HtmlTable>,
    done: Vec<HtmlTable>,
    started: usize,
    raw: Option<String>,
}

struct HtmlSink(RefCell<HtmlState>);

fn span_attr(tag: &html5ever::tokenizer::Tag, name: &str, max: usize) -> usize {
    tag.attrs
        .iter()
        .find(|attr| &*attr.name.local == name)
        .and_then(|attr| attr.value.trim().parse::<usize>().ok())
        .map_or(1, |value| value.clamp(1, max))
}

impl TokenSink for HtmlSink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut state = self.0.borrow_mut();
        match token {
            Token::TagToken(tag) => {
                let name: &str = &tag.name;
                if let Some(raw) = &state.raw {
                    if tag.kind == TagKind::EndTag && raw == name {
                        state.raw = None;
                    }
                    return TokenSinkResult::Continue;
                }
                let start = tag.kind == TagKind::StartTag;
                match (name, start) {
                    ("script" | "style" | "textarea" | "title", true) if !tag.self_closing => {
                        state.raw = Some(name.to_owned());
                        let kind = match name {
                            "script" => RawKind::ScriptData,
                            "style" => RawKind::Rawtext,
                            _ => RawKind::Rcdata,
                        };
                        return TokenSinkResult::RawData(kind);
                    }
                    ("table", true) => {
                        let order = state.started;
                        state.started += 1;
                        state.open.push(HtmlTable {
                            order,
                            ..HtmlTable::default()
                        });
                    }
                    ("table", false) => {
                        if let Some(mut table) = state.open.pop() {
                            table.close_row();
                            state.done.push(table);
                        }
                    }
                    ("tr", true) => {
                        if let Some(table) = state.open.last_mut() {
                            table.close_row();
                            table.rows.push(Vec::new());
                            table.row_open = true;
                        }
                    }
                    ("tr" | "thead" | "tbody" | "tfoot", false) => {
                        if let Some(table) = state.open.last_mut() {
                            table.close_row();
                        }
                    }
                    ("td" | "th", true) => {
                        if let Some(table) = state.open.last_mut() {
                            table.close_cell();
                            table.cell = Some(HtmlCell {
                                text: String::new(),
                                colspan: span_attr(&tag, "colspan", 1000),
                                rowspan: span_attr(&tag, "rowspan", 65_534),
                                header: name == "th",
                            });
                        }
                    }
                    ("td" | "th", false) => {
                        if let Some(table) = state.open.last_mut() {
                            table.close_cell();
                        }
                    }
                    ("caption", start) => {
                        if let Some(table) = state.open.last_mut() {
                            table.in_caption = start;
                        }
                    }
                    ("br", _) => {
                        if let Some(cell) = state.open.last_mut().and_then(|t| t.cell.as_mut()) {
                            cell.text.push('\n');
                        }
                    }
                    (
                        "p" | "div" | "li" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6",
                        _,
                    ) => {
                        if let Some(cell) = state.open.last_mut().and_then(|t| t.cell.as_mut()) {
                            cell.text.push(' ');
                        }
                    }
                    _ => {}
                }
            }
            Token::CharacterTokens(chars) => {
                if state.raw.is_some() {
                    return TokenSinkResult::Continue;
                }
                if let Some(table) = state.open.last_mut() {
                    if let Some(cell) = table.cell.as_mut() {
                        cell.text.push_str(&chars);
                    } else if table.in_caption {
                        table.caption.push_str(&chars);
                    }
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn clean_cell(text: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let joined = lines.join("\n");
    joined.trim_matches('\n').to_owned()
}

fn html_grid(table: HtmlTable, header_mode: &str, repeat: bool) -> Grid {
    let mut occupied: BTreeMap<(usize, usize), String> = BTreeMap::new();
    let mut first_all_header = false;
    let mut width = 0;
    let row_count = table.rows.len();
    for (row_index, row) in table.rows.iter().enumerate() {
        if row_index == 0 {
            first_all_header = !row.is_empty() && row.iter().all(|cell| cell.header);
        }
        let mut column = 0;
        for cell in row {
            while occupied.contains_key(&(row_index, column)) {
                column += 1;
            }
            let text = clean_cell(&cell.text);
            let rows_down = cell.rowspan.min(row_count.saturating_sub(row_index).max(1));
            for down in 0..rows_down {
                for across in 0..cell.colspan {
                    let value = if repeat || (down == 0 && across == 0) {
                        text.clone()
                    } else {
                        String::new()
                    };
                    occupied.insert((row_index + down, column + across), value);
                }
            }
            column += cell.colspan;
            width = width.max(column);
        }
    }
    let mut rows: Vec<Vec<Value>> = (0..row_count)
        .map(|row| {
            (0..width)
                .map(|column| {
                    Value::String(occupied.get(&(row, column)).cloned().unwrap_or_default())
                })
                .collect()
        })
        .collect();
    let use_header = match header_mode {
        "first-row" => !rows.is_empty(),
        "none" => false,
        _ => first_all_header,
    };
    let headers = if use_header {
        rows.remove(0).iter().map(cell_string).collect()
    } else {
        (1..=width).map(|index| format!("column_{index}")).collect()
    };
    Grid {
        caption: clean_cell(&table.caption),
        headers,
        rows,
    }
}

fn parse_html_tables(html: &str, header_mode: &str, repeat: bool) -> Vec<Grid> {
    let sink = HtmlSink(RefCell::new(HtmlState::default()));
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    let mut state = tokenizer.sink.0.take();
    while let Some(mut table) = state.open.pop() {
        table.close_row();
        state.done.push(table);
    }
    state.done.sort_by_key(|table| table.order);
    state
        .done
        .into_iter()
        .map(|table| html_grid(table, header_mode, repeat))
        .collect()
}

fn html_table_to_csv(args: &Args) -> Result<Output> {
    let grids = parse_html_tables(
        args.str("text")?,
        args.str("header")?,
        args.str("spans")? == "repeat",
    );
    if args.bool("list") {
        return Ok(list_grids(&grids, "table"));
    }
    let (grid, count) = pick(grids, args, "table")?;
    let mut facts = Map::new();
    drop(facts.insert("tables".to_owned(), json!(count)));
    emit_grid(args, &grid, facts)
}

fn parse_markdown_tables(text: &str) -> Vec<Grid> {
    let mut grids = Vec::new();
    let mut current: Option<(Vec<String>, Vec<Vec<Value>>)> = None;
    let mut row: Vec<String> = Vec::new();
    let mut cell: Option<String> = None;
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Table(_)) => current = Some((Vec::new(), Vec::new())),
            Event::End(TagEnd::Table) => {
                if let Some((headers, rows)) = current.take() {
                    let width = rows
                        .iter()
                        .map(Vec::len)
                        .max()
                        .unwrap_or(0)
                        .max(headers.len());
                    let mut headers = headers;
                    for index in headers.len()..width {
                        headers.push(format!("column_{}", index + 1));
                    }
                    let rows = rows
                        .into_iter()
                        .map(|mut cells| {
                            cells.resize(width, Value::String(String::new()));
                            cells
                        })
                        .collect();
                    grids.push(Grid {
                        caption: String::new(),
                        headers,
                        rows,
                    });
                }
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => row.clear(),
            Event::End(TagEnd::TableHead) => {
                if let Some((headers, _)) = current.as_mut() {
                    *headers = std::mem::take(&mut row);
                }
            }
            Event::End(TagEnd::TableRow) => {
                if let Some((_, rows)) = current.as_mut() {
                    rows.push(
                        std::mem::take(&mut row)
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    );
                }
            }
            Event::Start(Tag::TableCell) => cell = Some(String::new()),
            Event::End(TagEnd::TableCell) => {
                if let Some(text) = cell.take() {
                    row.push(text.trim().to_owned());
                }
            }
            Event::Text(part) | Event::Code(part) | Event::InlineMath(part) => {
                if let Some(text) = cell.as_mut() {
                    text.push_str(&part);
                }
            }
            Event::InlineHtml(html) => {
                if let Some(text) = cell.as_mut() {
                    let tag = html.trim().to_ascii_lowercase();
                    if tag.starts_with("<br") {
                        text.push('\n');
                    }
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(text) = cell.as_mut() {
                    text.push(' ');
                }
            }
            _ => {}
        }
    }
    grids
}

fn markdown_table_to_csv(args: &Args) -> Result<Output> {
    let grids = parse_markdown_tables(args.str("text")?);
    if args.bool("list") {
        return Ok(list_grids(&grids, "table"));
    }
    let (grid, count) = pick(grids, args, "table")?;
    let mut facts = Map::new();
    drop(facts.insert("tables".to_owned(), json!(count)));
    emit_grid(args, &grid, facts)
}

#[derive(Debug, Clone, PartialEq)]
enum Lexeme {
    Word(String),
    Quoted(String),
    Str(String),
    Number(String),
    Punct(char),
}

#[derive(Debug, Clone)]
struct Token2 {
    lexeme: Lexeme,
    start: usize,
    end: usize,
}

fn line_of(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

fn lex_sql(text: &str, backslash: bool) -> Result<Vec<Token2>> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        let start = index;
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' => index += 1,
            b'-' if bytes.get(index + 1) == Some(&b'-') => {
                index = text[index..]
                    .find('\n')
                    .map_or(bytes.len(), |end| index + end);
            }
            b'#' => {
                index = text[index..]
                    .find('\n')
                    .map_or(bytes.len(), |end| index + end);
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = text[index + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |end| index + 2 + end + 2);
            }
            b'\'' => {
                let mut value = String::new();
                index += 1;
                let mut closed = false;
                while index < bytes.len() {
                    let c = bytes[index];
                    if c == b'\'' {
                        if bytes.get(index + 1) == Some(&b'\'') {
                            value.push('\'');
                            index += 2;
                            continue;
                        }
                        index += 1;
                        closed = true;
                        break;
                    }
                    if c == b'\\' && backslash && index + 1 < bytes.len() {
                        let next = bytes[index + 1];
                        match next {
                            b'n' => value.push('\n'),
                            b'r' => value.push('\r'),
                            b't' => value.push('\t'),
                            b'0' => value.push('\0'),
                            b'b' => value.push('\u{8}'),
                            b'Z' => value.push('\u{1a}'),
                            _ => {
                                let ch = text[index + 1..].chars().next().unwrap_or('\\');
                                value.push(ch);
                                index += 1 + ch.len_utf8();
                                continue;
                            }
                        }
                        index += 2;
                        continue;
                    }
                    let ch = text[index..].chars().next().unwrap_or('\u{fffd}');
                    value.push(ch);
                    index += ch.len_utf8();
                }
                if !closed {
                    return Err(invalid(format!(
                        "line {}: a quoted string never closes",
                        line_of(text, start)
                    )));
                }
                tokens.push(Token2 {
                    lexeme: Lexeme::Str(value),
                    start,
                    end: index,
                });
            }
            b'"' | b'`' | b'[' => {
                let close = match byte {
                    b'[' => b']',
                    other => other,
                };
                let mut value = String::new();
                index += 1;
                let mut closed = false;
                while index < bytes.len() {
                    if bytes[index] == close {
                        if close != b']' && bytes.get(index + 1) == Some(&close) {
                            value.push(close as char);
                            index += 2;
                            continue;
                        }
                        index += 1;
                        closed = true;
                        break;
                    }
                    let ch = text[index..].chars().next().unwrap_or('\u{fffd}');
                    value.push(ch);
                    index += ch.len_utf8();
                }
                if !closed {
                    return Err(invalid(format!(
                        "line {}: a quoted name never closes",
                        line_of(text, start)
                    )));
                }
                tokens.push(Token2 {
                    lexeme: Lexeme::Quoted(value),
                    start,
                    end: index,
                });
            }
            b'0'..=b'9' | b'.'
                if byte != b'.' || bytes.get(index + 1).is_some_and(u8::is_ascii_digit) =>
            {
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric()
                        || bytes[index] == b'.'
                        || ((bytes[index] == b'+' || bytes[index] == b'-')
                            && matches!(bytes[index - 1], b'e' | b'E')))
                {
                    index += 1;
                }
                tokens.push(Token2 {
                    lexeme: Lexeme::Number(text[start..index].to_owned()),
                    start,
                    end: index,
                });
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 => {
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric()
                        || bytes[index] == b'_'
                        || bytes[index] == b'$'
                        || bytes[index] >= 0x80)
                {
                    index += 1;
                }
                if index < bytes.len() && bytes[index] == b'\'' {
                    let prefix = &text[start..index];
                    if matches!(prefix, "E" | "e" | "N" | "n") {
                        continue;
                    }
                    if matches!(prefix, "X" | "x" | "B" | "b") {
                        let close = text[index + 1..].find('\'').ok_or_else(|| {
                            invalid(format!(
                                "line {}: a quoted string never closes",
                                line_of(text, start)
                            ))
                        })?;
                        index += close + 2;
                        tokens.push(Token2 {
                            lexeme: Lexeme::Word(text[start..index].to_owned()),
                            start,
                            end: index,
                        });
                        continue;
                    }
                }
                tokens.push(Token2 {
                    lexeme: Lexeme::Word(text[start..index].to_owned()),
                    start,
                    end: index,
                });
            }
            _ => {
                let ch = text[index..].chars().next().unwrap_or('?');
                index += ch.len_utf8();
                tokens.push(Token2 {
                    lexeme: Lexeme::Punct(ch),
                    start,
                    end: index,
                });
            }
        }
    }
    Ok(tokens)
}

fn word_is(token: Option<&Token2>, word: &str) -> bool {
    matches!(token, Some(Token2 { lexeme: Lexeme::Word(text), .. }) if text.eq_ignore_ascii_case(word))
}

fn punct_is(token: Option<&Token2>, wanted: char) -> bool {
    matches!(token, Some(Token2 { lexeme: Lexeme::Punct(c), .. }) if *c == wanted)
}

fn name_part(token: Option<&Token2>) -> Option<String> {
    match token.map(|token| &token.lexeme) {
        Some(Lexeme::Word(text) | Lexeme::Quoted(text)) => Some(text.clone()),
        _ => None,
    }
}

fn number_value(raw: &str) -> Value {
    let plain = !raw.contains(['.', 'e', 'E']);
    match serde_json::from_str::<Value>(raw) {
        Ok(value) if value.is_i64() || value.is_u64() => value,
        Ok(value) if !plain && value.is_f64() => value,
        _ => Value::String(raw.to_owned()),
    }
}

fn sql_value(text: &str, tokens: &[Token2]) -> Value {
    match tokens {
        [] => Value::Null,
        [single] => match &single.lexeme {
            Lexeme::Str(text) | Lexeme::Quoted(text) => Value::String(text.clone()),
            Lexeme::Number(raw) => number_value(raw),
            Lexeme::Word(word) if word.eq_ignore_ascii_case("null") => Value::Null,
            Lexeme::Word(word) if word.eq_ignore_ascii_case("true") => Value::Bool(true),
            Lexeme::Word(word) if word.eq_ignore_ascii_case("false") => Value::Bool(false),
            _ => Value::String(text[single.start..single.end].to_owned()),
        },
        [sign, number] if matches!(sign.lexeme, Lexeme::Punct('-' | '+')) => {
            if let Lexeme::Number(raw) = &number.lexeme {
                let joined = if matches!(sign.lexeme, Lexeme::Punct('-')) {
                    format!("-{raw}")
                } else {
                    raw.clone()
                };
                number_value(&joined)
            } else {
                Value::String(text[sign.start..number.end].to_owned())
            }
        }
        [first, .., last] => Value::String(text[first.start..last.end].to_owned()),
    }
}

#[derive(Default)]
struct SqlTable {
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

fn read_tuple(text: &str, tokens: &[Token2], mut at: usize) -> Result<(Vec<Value>, usize)> {
    let open = tokens.get(at).map_or(text.len(), |token| token.start);
    at += 1;
    let mut values = Vec::new();
    let mut current: Vec<Token2> = Vec::new();
    let mut depth = 0usize;
    while let Some(token) = tokens.get(at) {
        match token.lexeme {
            Lexeme::Punct('(') => depth += 1,
            Lexeme::Punct(')') if depth > 0 => depth -= 1,
            Lexeme::Punct(')') => {
                values.push(sql_value(text, &current));
                return Ok((values, at + 1));
            }
            Lexeme::Punct(',') if depth == 0 => {
                values.push(sql_value(text, &current));
                current.clear();
                at += 1;
                continue;
            }
            _ => {}
        }
        current.push(token.clone());
        at += 1;
    }
    Err(invalid(format!(
        "line {}: a VALUES row never closes",
        line_of(text, open)
    )))
}

fn parse_inserts(text: &str, backslash: bool) -> Result<(Vec<(String, SqlTable)>, usize)> {
    let tokens = lex_sql(text, backslash)?;
    let mut tables: Vec<(String, SqlTable)> = Vec::new();
    let mut statements = 0;
    let mut at = 0;
    while at < tokens.len() {
        let is_insert = word_is(tokens.get(at), "insert") || word_is(tokens.get(at), "replace");
        let statement_start = at == 0 || punct_is(tokens.get(at - 1), ';');
        if !is_insert || !statement_start {
            at += 1;
            continue;
        }
        at += 1;
        while [
            "ignore",
            "low_priority",
            "delayed",
            "high_priority",
            "or",
            "replace",
            "rollback",
            "abort",
            "fail",
        ]
        .iter()
        .any(|word| word_is(tokens.get(at), word))
        {
            at += 1;
        }
        if word_is(tokens.get(at), "into") {
            at += 1;
        }
        let Some(mut name) = name_part(tokens.get(at)) else {
            continue;
        };
        at += 1;
        while punct_is(tokens.get(at), '.') {
            if let Some(part) = name_part(tokens.get(at + 1)) {
                name = part;
                at += 2;
            } else {
                break;
            }
        }
        let mut columns: Vec<String> = Vec::new();
        if punct_is(tokens.get(at), '(') {
            at += 1;
            while let Some(token) = tokens.get(at) {
                at += 1;
                match &token.lexeme {
                    Lexeme::Punct(')') => break,
                    Lexeme::Word(text) | Lexeme::Quoted(text) => columns.push(text.clone()),
                    _ => {}
                }
            }
        }
        if !(word_is(tokens.get(at), "values") || word_is(tokens.get(at), "value")) {
            continue;
        }
        at += 1;
        statements += 1;
        let position =
            if let Some(position) = tables.iter().position(|(existing, _)| *existing == name) {
                position
            } else {
                tables.push((name.clone(), SqlTable::default()));
                tables.len() - 1
            };
        let (_, table) = &mut tables[position];
        loop {
            if !punct_is(tokens.get(at), '(') {
                break;
            }
            let line = line_of(text, tokens.get(at).map_or(0, |token| token.start));
            let (values, next) = read_tuple(text, &tokens, at)?;
            at = next;
            let names: Vec<String> = if columns.is_empty() {
                (1..=values.len())
                    .map(|index| format!("column_{index}"))
                    .collect()
            } else if columns.len() == values.len() {
                columns.clone()
            } else {
                return Err(invalid(format!(
                    "line {line}: a row for {name} has {} values but {} columns",
                    values.len(),
                    columns.len()
                )));
            };
            let mut row = vec![Value::Null; table.columns.len()];
            for (column, value) in names.into_iter().zip(values) {
                let slot = if let Some(slot) = table
                    .columns
                    .iter()
                    .position(|existing| *existing == column)
                {
                    slot
                } else {
                    table.columns.push(column);
                    for previous in &mut table.rows {
                        previous.push(Value::Null);
                    }
                    row.push(Value::Null);
                    table.columns.len() - 1
                };
                row[slot] = value;
            }
            table.rows.push(row);
            if punct_is(tokens.get(at), ',') {
                at += 1;
            } else {
                break;
            }
        }
    }
    Ok((tables, statements))
}

fn sql_insert_to_csv(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let backslash = match args.str("backslash")? {
        "escape" => true,
        "literal" => false,
        _ => text.contains('`'),
    };
    let (mut tables, statements) = parse_inserts(text, backslash)?;
    if args.bool("list") {
        let grids: Vec<Grid> = tables
            .into_iter()
            .map(|(name, table)| Grid {
                caption: name,
                headers: table.columns,
                rows: table.rows,
            })
            .collect();
        return Ok(list_grids(&grids, "table"));
    }
    if tables.is_empty() {
        return Err(invalid("no INSERT ... VALUES statements found"));
    }
    let position = match args.opt_str("table") {
        Some(wanted) => tables
            .iter()
            .position(|(name, _)| name == wanted)
            .or_else(|| {
                tables
                    .iter()
                    .position(|(name, _)| name.eq_ignore_ascii_case(wanted))
            })
            .ok_or_else(|| {
                invalid(format!(
                    "no inserts into `{wanted}`; found {}",
                    tables
                        .iter()
                        .map(|(name, _)| name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })?,
        None if tables.len() > 1 => {
            return Err(invalid(format!(
                "the SQL inserts into {} tables ({}); pass `table` to pick one",
                tables.len(),
                tables
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        None => 0,
    };
    let (name, table) = tables.swap_remove(position);
    let grid = Grid {
        caption: name.clone(),
        headers: table.columns,
        rows: table.rows,
    };
    let mut facts = Map::new();
    drop(facts.insert("table".to_owned(), json!(name)));
    drop(facts.insert("statements".to_owned(), json!(statements)));
    emit_grid(args, &grid, facts)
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
    fn html_spans_and_nesting() {
        let html = "<html><head><title><table>not</table></title><style>td{color:red}</style><script>var t = '<table><tr><td>x</td></tr></table>';</script></head><body>
            <table id=outer>
              <caption> Quarterly   <b>results</b> </caption>
              <thead><tr><th>Region</th><th colspan=2>Q1 &amp; Q2</th></tr></thead>
              <tbody>
                <tr><td rowspan=2>North</td><td>1</td><td>2<br>two</td></tr>
                <tr><td>3</td><td><table><tr><td>inner</td></tr></table>4</td></tr>
                <tr><td>South<p>East</p></td><td colspan=\"0\">5</td>
              </tbody>
            </table></body></html>";
        let grids = parse_html_tables(html, "auto", true);
        assert_eq!(grids.len(), 2);
        assert_eq!(grids[0].caption, "Quarterly results");
        assert_eq!(grids[0].headers, vec!["Region", "Q1 & Q2", "Q1 & Q2"]);
        let rows: Vec<Vec<String>> = grids[0]
            .rows
            .iter()
            .map(|row| row.iter().map(cell_string).collect())
            .collect();
        assert_eq!(
            rows,
            vec![
                vec!["North", "1", "2\ntwo"],
                vec!["North", "3", "4"],
                vec!["South East", "5", ""],
            ]
        );
        assert_eq!(grids[1].rows, vec![vec![json!("inner")]]);
        let empty = parse_html_tables(html, "auto", false);
        assert_eq!(empty[0].rows[1][0], json!(""));
        assert_eq!(empty[0].headers, vec!["Region", "Q1 & Q2", ""]);
    }

    #[test]
    fn html_tool_modes() {
        let html = "<table><tr><td>a</td><td>b</td></tr><tr><td>1</td></tr></table>";
        let csv = run("html-table-to-csv", json!({ "text": html })).unwrap();
        assert_eq!(csv.text, "column_1,column_2\na,b\n1,\n");
        let first = run(
            "html-table-to-csv",
            json!({ "text": html, "header": "first-row", "to": "tsv" }),
        )
        .unwrap();
        assert_eq!(first.text, "a\tb\n1\t\n");
        let json_out = run(
            "html-table-to-json",
            json!({ "text": html, "header": "first-row" }),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&json_out.text).unwrap(),
            json!([{ "a": "1", "b": "" }])
        );
        let missing = run("html-table-to-csv", json!({ "text": html, "table": 3 })).unwrap_err();
        assert!(is_invalid(&missing));
        assert_eq!(
            missing.to_string(),
            "asked for table 3, but there is only 1"
        );
        let none = run("html-table-to-csv", json!({ "text": "<p>no tables</p>" })).unwrap_err();
        assert_eq!(none.to_string(), "no tables found");
        let listed = run("html-table-to-csv", json!({ "text": html, "list": true })).unwrap();
        assert_eq!(
            listed.text,
            "1 table\n1. 2 rows x 2 columns: column_1 | column_2"
        );
        let unclosed = run(
            "html-table-to-csv",
            json!({ "text": "<table><tr><td>open" }),
        )
        .unwrap();
        assert_eq!(unclosed.text, "column_1\nopen\n");
    }

    #[test]
    fn markdown_tables() {
        let text = "Intro\n\n| A | B | C |\n|---|:-:|--:|\n| *x* | [link](https://e.com) | `a\\|b` |\n| only |\n| 1 | 2 | 3 | 4 |\n\nText\n\n| One |\n| --- |\n| ü<br>v |\n";
        let grids = parse_markdown_tables(text);
        assert_eq!(grids.len(), 2);
        assert_eq!(grids[0].headers, vec!["A", "B", "C"]);
        let rows: Vec<Vec<String>> = grids[0]
            .rows
            .iter()
            .map(|row| row.iter().map(cell_string).collect())
            .collect();
        assert_eq!(
            rows,
            vec![
                vec!["x", "link", "a|b"],
                vec!["only", "", ""],
                vec!["1", "2", "3"]
            ]
        );
        let second = run("markdown-table-to-csv", json!({ "text": text, "table": 2 })).unwrap();
        assert_eq!(second.text, "One\n\"ü\nv\"\n");
        let none = run("markdown-table-to-csv", json!({ "text": "a | b" })).unwrap_err();
        assert!(is_invalid(&none));
        let listed = run(
            "markdown-table-to-csv",
            json!({ "text": text, "list": true }),
        )
        .unwrap();
        assert_eq!(
            listed.text,
            "2 tables\n1. 3 rows x 3 columns: A | B | C\n2. 1 rows x 1 columns: One"
        );
    }

    #[test]
    fn sql_dumps() {
        let dump = "-- MySQL dump\n/*!40101 SET NAMES utf8 */;\nINSERT INTO `db`.`users` (`id`,`name`,`bio`) VALUES (1,'Zoë','line\\nbreak \\'q\\''),(2,'O''Hara',NULL);\nINSERT IGNORE INTO `users` (`name`,`id`,`extra`) VALUES ('Ada',-3,0x1F);\nINSERT INTO `logs` VALUES (1.5e3, 18446744073709551616, 'a;b', CONCAT('x', 'y'), +7);\nSELECT 'INSERT INTO fake VALUES (1)';\n";
        let users = run(
            "sql-insert-to-csv",
            json!({ "text": dump, "table": "users" }),
        )
        .unwrap();
        assert_eq!(
            users.text,
            "id,name,bio,extra\n1,Zoë,\"line\nbreak 'q'\",\n2,O'Hara,,\n-3,Ada,,0x1F\n"
        );
        assert_eq!(users.data["statements"], 3);
        let logs = run(
            "sql-insert-to-json",
            json!({ "text": dump, "table": "LOGS" }),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&logs.text).unwrap(),
            json!([{ "column_1": 1500.0, "column_2": "18446744073709551616", "column_3": "a;b", "column_4": "CONCAT('x', 'y')", "column_5": 7 }])
        );
        let several = run("sql-insert-to-csv", json!({ "text": dump })).unwrap_err();
        assert!(is_invalid(&several));
        assert_eq!(
            several.to_string(),
            "the SQL inserts into 2 tables (users, logs); pass `table` to pick one"
        );
        let listed = run("sql-insert-to-csv", json!({ "text": dump, "list": true })).unwrap();
        assert_eq!(
            listed.text,
            "2 tables\n1. 3 rows x 4 columns, \"users\": id | name | bio | extra\n2. 1 rows x 5 columns, \"logs\": column_1 | column_2 | column_3 | column_4 | column_5"
        );
    }

    #[test]
    fn sql_postgres_and_errors() {
        let pg = "INSERT INTO public.\"Items\" (\"path\", qty) VALUES ('C:\\temp', 2), (E'x', 3), (X'1F', B'01') ON CONFLICT DO NOTHING;";
        let out = run("sql-insert-to-csv", json!({ "text": pg })).unwrap();
        assert_eq!(out.text, "path,qty\nC:\\temp,2\nx,3\nX'1F',B'01'\n");
        let escaped = run(
            "sql-insert-to-csv",
            json!({ "text": "INSERT INTO t VALUES ('a\\'b');", "backslash": "escape" }),
        )
        .unwrap();
        assert_eq!(escaped.text, "column_1\na'b\n");
        for (bad, message) in [
            (
                "INSERT INTO t (a, b) VALUES (1);",
                "line 1: a row for t has 1 values but 2 columns",
            ),
            (
                "INSERT INTO t VALUES ('open);",
                "line 1: a quoted string never closes",
            ),
            (
                "INSERT INTO t VALUES (1,\n(2;",
                "line 1: a VALUES row never closes",
            ),
            ("SELECT 1;", "no INSERT ... VALUES statements found"),
            ("INSERT INTO t VALUES (1);", "no inserts into `x`; found t"),
        ] {
            let mut args = json!({ "text": bad });
            if message.contains("`x`") {
                args["table"] = json!("x");
            }
            let error = run("sql-insert-to-csv", args).unwrap_err();
            assert!(is_invalid(&error), "{bad}");
            assert_eq!(error.to_string(), message);
        }
    }
}
