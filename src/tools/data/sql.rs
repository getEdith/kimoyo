use std::collections::HashSet;

use anyhow::Result;
use serde_json::{Number, Value, json};

use super::convert::records;
use super::table::{self, is_bool, is_date, is_integer, parse_number};
use super::{DATA_MAX, DELIMITER, OUT, emit, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, short, text};
use crate::{aliases, examples, params};

pub const DIALECTS: &[&str] = &["postgres", "mysql", "sqlite", "sqlserver"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "sql-insert",
            Category::Data,
            "Generate SQL INSERT statements (and optionally CREATE TABLE) from CSV or JSON for PostgreSQL, MySQL, SQLite or SQL Server",
            params![
                text("text", "CSV data, a JSON array of objects, or JSON Lines").pos().len(1, DATA_MAX),
                choice("from", "Input format; auto detects JSON by its opening bracket", &["auto", "csv", "json"]).default("auto"),
                short("table", "Table name, optionally schema-qualified like public.users").len(1, 128).default("data"),
                choice("dialect", "SQL dialect for quoting and types", DIALECTS).default("postgres"),
                int("batch", "Rows per INSERT statement (SQL Server allows at most 1000)", 1, 10_000).default("100"),
                flag("create", "Add a CREATE TABLE statement with inferred column types"),
                flag("all_text", "Quote every CSV value as text instead of inferring numbers and booleans"),
                DELIMITER,
                OUT,
            ],
            sql_insert,
        )
        .examples(examples![
            example("CSV file with CREATE TABLE", r##"{"text_file":"{csv}","table":"people","create":true,"batch":2}"##).expect("CREATE TABLE \"people\" (\n  \"name\" TEXT NOT NULL,\n  \"age\" INTEGER NOT NULL"),
            example("JSON for SQLite", r##"{"text":"[{\"id\":1,\"ok\":true}]","dialect":"sqlite","table":"t"}"##).expect("INSERT INTO \"t\" (\"id\", \"ok\") VALUES\n  (1, 1);"),
            example("MySQL script file", r##"{"text_file":"{json}","from":"json","dialect":"mysql","table":"exports","output":"{out}/insert.sql"}"##).expect("dialect: mysql"),
        ])
        .writes()
        .aliases(aliases![
            alias("sql-insert-generator", "INSERT statements from data"),
            alias("csv-to-sql", "Convert CSV to SQL INSERT statements").preset(&[("from", "csv")]),
            alias("json-to-sql", "Convert JSON to SQL INSERT statements").preset(&[("from", "json")]),
        ]),
        Tool::new(
            "sql-in-clause",
            Category::Developer,
            "Turn a list of values into a SQL IN (...) clause with correct quoting",
            params![
                text("text", "Values separated by new lines, or by commas when there is a single line").pos().len(1, DATA_MAX),
                short("column", "Column name to put before IN").len(1, 128).optional(),
                choice("quote", "auto quotes values unless all are numbers", &["auto", "always", "never"]).default("auto"),
                choice("separator", "How values are separated; auto uses new lines when present, otherwise commas", &["auto", "newline", "comma", "tab", "space"]).default("auto"),
                choice("dialect", "SQL dialect for string quoting", DIALECTS).default("postgres"),
                flag("keep_duplicates", "Keep repeated values"),
                flag("not", "Generate NOT IN"),
                int("chunk", "Split into several IN lists of at most this many values (0 for one list)", 0, 100_000).default("0"),
            ],
            sql_in_clause,
        )
        .examples(examples![
            example("Numbers stay unquoted", r##"{"text":"1\n2\n3\n2","column":"id"}"##).expect("id IN (1, 2, 3)"),
            example("NOT IN with escaped quotes", r##"{"text":"O'Brien,Smith","column":"name","not":true}"##).expect("name NOT IN ('O''Brien', 'Smith')"),
            example("Chunks of two", r##"{"text":"1,2,3,4,5","column":"id","chunk":2}"##).expect("(id IN (1, 2)\n  OR id IN (3, 4)\n  OR id IN (5))"),
        ]),
        Tool::new(
            "sql-format",
            Category::Developer,
            "Pretty-print SQL with indentation and optional keyword case",
            params![
                text("text", "SQL to format").pos().len(1, DATA_MAX),
                int("indent", "Spaces per level", 1, 8).default("2"),
                flag("tabs", "Indent with tabs instead of spaces"),
                choice("keywords", "Keyword case", &["preserve", "upper", "lower"]).default("upper"),
                int("lines_between", "Blank lines between statements", 0, 5).default("1"),
                choice("dialect", "Syntax to recognize", &["generic", "postgres", "sqlserver"]).default("generic"),
                OUT,
            ],
            sql_format,
        )
        .examples(examples![
            example("Pretty-print a query", r##"{"text":"select id, name from users where age > 18 and active = true order by name"}"##).expect("WHERE\n  age > 18\n  AND active = TRUE"),
            example("Lowercase keywords with tabs", r##"{"text":"SELECT a FROM t","keywords":"lower","tabs":true}"##).expect("select\n\ta\nfrom\n\tt"),
        ])
        .writes()
        .aliases(aliases![
            alias("sql-formatter", "Pretty-print SQL"),
            alias("sql-beautifier", "Pretty-print SQL"),
        ]),
        Tool::new(
            "sql-minify",
            Category::Developer,
            "Minify SQL: strip comments and collapse whitespace, keeping strings and quoted names intact",
            params![
                text("text", "SQL to minify").pos().len(1, DATA_MAX),
                flag("keep_comments", "Keep /* */ and -- comments"),
                OUT,
            ],
            sql_minify,
        )
        .examples(examples![
            example("Strip comments and spaces", r##"{"text":"SELECT a, -- note\n  b\nFROM t /* x */ WHERE c = 'a  b'"}"##).expect("SELECT a,b FROM t WHERE c = 'a  b'"),
            example("Keep comments", r##"{"text":"SELECT 1 /* keep */\nFROM t","keep_comments":true}"##).expect("/* keep */"),
        ])
        .writes()
        .aliases(aliases![alias("sql-minifier", "Minify SQL")]),
    ]
}

pub fn quote_identifier(name: &str, dialect: &str) -> String {
    name.split('.')
        .map(|part| match dialect {
            "mysql" => format!("`{}`", part.replace('`', "``")),
            "sqlserver" => format!("[{}]", part.replace(']', "]]")),
            _ => format!("\"{}\"", part.replace('"', "\"\"")),
        })
        .collect::<Vec<_>>()
        .join(".")
}

pub fn quote_string(text: &str, dialect: &str) -> String {
    match dialect {
        "mysql" => {
            let mut out = String::with_capacity(text.len() + 2);
            out.push('\'');
            for c in text.chars() {
                match c {
                    '\'' => out.push_str("''"),
                    '\\' => out.push_str("\\\\"),
                    '\0' => out.push_str("\\0"),
                    other => out.push(other),
                }
            }
            out.push('\'');
            out
        }
        "sqlserver" if !text.is_ascii() => format!("N'{}'", text.replace('\'', "''")),
        _ => format!("'{}'", text.replace('\'', "''")),
    }
}

pub fn literal(value: &Value, dialect: &str) -> String {
    match value {
        Value::Null => "NULL".to_owned(),
        Value::Bool(flag) => match (dialect, flag) {
            ("sqlite" | "sqlserver", true) => "1".to_owned(),
            ("sqlite" | "sqlserver", false) => "0".to_owned(),
            (_, true) => "TRUE".to_owned(),
            (_, false) => "FALSE".to_owned(),
        },
        Value::Number(number) => number.to_string(),
        Value::String(text) => quote_string(text, dialect),
        other => quote_string(&other.to_string(), dialect),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    Integer,
    BigInteger,
    Real,
    Boolean,
    Date,
    Timestamp,
    Json,
    Text,
}

pub fn column_type(values: &[&Value]) -> ColumnType {
    let present: Vec<&&Value> = values.iter().filter(|value| !value.is_null()).collect();
    if present.is_empty() {
        return ColumnType::Text;
    }
    if present.iter().all(|value| value.is_i64() || value.is_u64()) {
        let big = present.iter().any(|value| {
            value
                .as_i64()
                .is_none_or(|number| i32::try_from(number).is_err())
        });
        return if big {
            ColumnType::BigInteger
        } else {
            ColumnType::Integer
        };
    }
    if present.iter().all(|value| value.is_number()) {
        return ColumnType::Real;
    }
    if present.iter().all(|value| value.is_boolean()) {
        return ColumnType::Boolean;
    }
    if present
        .iter()
        .all(|value| value.is_array() || value.is_object())
    {
        return ColumnType::Json;
    }
    if present.iter().all(|value| {
        value
            .as_str()
            .is_some_and(|text| is_date(text) && text.len() == 10)
    }) {
        return ColumnType::Date;
    }
    if present
        .iter()
        .all(|value| value.as_str().is_some_and(is_date))
    {
        return ColumnType::Timestamp;
    }
    ColumnType::Text
}

fn sql_type(kind: ColumnType, dialect: &str) -> &'static str {
    match (dialect, kind) {
        ("mysql" | "sqlserver", ColumnType::Integer) => "INT",
        ("sqlite", ColumnType::BigInteger | ColumnType::Boolean) | (_, ColumnType::Integer) => {
            "INTEGER"
        }
        (_, ColumnType::BigInteger) => "BIGINT",
        ("postgres", ColumnType::Real) => "DOUBLE PRECISION",
        ("mysql", ColumnType::Real) => "DOUBLE",
        ("sqlite", ColumnType::Real) => "REAL",
        (_, ColumnType::Real) => "FLOAT",
        ("sqlserver", ColumnType::Boolean) => "BIT",
        (_, ColumnType::Boolean) => "BOOLEAN",
        ("sqlite", _) => "TEXT",
        (_, ColumnType::Date) => "DATE",
        ("postgres", ColumnType::Timestamp) => "TIMESTAMP",
        ("mysql", ColumnType::Timestamp) => "DATETIME",
        (_, ColumnType::Timestamp) => "DATETIME2",
        ("postgres", ColumnType::Json) => "JSONB",
        ("mysql", ColumnType::Json) => "JSON",
        ("sqlserver", _) => "NVARCHAR(MAX)",
        (_, _) => "TEXT",
    }
}

pub struct InsertOptions<'a> {
    pub table: &'a str,
    pub dialect: &'a str,
    pub batch: usize,
    pub create: bool,
}

pub fn column_names(headers: &[String], dialect: &str) -> Vec<String> {
    headers
        .iter()
        .map(|name| name.split('.').collect::<Vec<_>>().join("_"))
        .map(|name| quote_identifier(&name, dialect))
        .collect()
}

pub fn create_table(table: &str, columns: &[(String, ColumnType, bool)], dialect: &str) -> String {
    let definitions: Vec<String> = columns
        .iter()
        .map(|(column, kind, not_null)| {
            let not_null = if *not_null { " NOT NULL" } else { "" };
            format!("  {column} {}{not_null}", sql_type(*kind, dialect))
        })
        .collect();
    format!(
        "CREATE TABLE {} (\n{}\n);",
        quote_identifier(table, dialect),
        definitions.join(",\n")
    )
}

pub struct InsertWriter {
    head: String,
    dialect: String,
    batch: usize,
    in_batch: usize,
    pending: &'static str,
}

impl InsertWriter {
    pub fn new(table: &str, columns: &[String], options: &InsertOptions<'_>) -> Self {
        let dialect = options.dialect;
        let batch = if dialect == "sqlserver" {
            options.batch.min(1000)
        } else {
            options.batch
        };
        Self {
            head: format!(
                "INSERT INTO {} ({}) VALUES\n",
                quote_identifier(table, dialect),
                columns.join(", ")
            ),
            dialect: dialect.to_owned(),
            batch: batch.max(1),
            in_batch: 0,
            pending: "",
        }
    }

    pub fn statement(&mut self, out: &mut impl std::io::Write, text: &str) -> Result<()> {
        self.close(out)?;
        out.write_all(self.pending.as_bytes())?;
        out.write_all(text.as_bytes())?;
        self.pending = "\n\n";
        Ok(())
    }

    pub fn row(&mut self, out: &mut impl std::io::Write, values: &[Value]) -> Result<()> {
        if self.in_batch == 0 {
            out.write_all(self.pending.as_bytes())?;
            out.write_all(self.head.as_bytes())?;
            out.write_all(b"  (")?;
        } else {
            out.write_all(b",\n  (")?;
        }
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                out.write_all(b", ")?;
            }
            out.write_all(literal(value, &self.dialect).as_bytes())?;
        }
        out.write_all(b")")?;
        self.in_batch += 1;
        if self.in_batch == self.batch {
            self.close(out)?;
        }
        Ok(())
    }

    pub fn close(&mut self, out: &mut impl std::io::Write) -> Result<()> {
        if self.in_batch > 0 {
            out.write_all(b";")?;
            self.in_batch = 0;
            self.pending = "\n";
        }
        Ok(())
    }
}

pub fn write_inserts(
    out: &mut impl std::io::Write,
    headers: &[String],
    rows: &[Vec<Value>],
    options: &InsertOptions<'_>,
) -> Result<()> {
    let dialect = options.dialect;
    let columns = column_names(headers, dialect);
    let mut writer = InsertWriter::new(options.table, &columns, options);
    if options.create {
        let definitions: Vec<(String, ColumnType, bool)> = columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let values: Vec<&Value> = rows.iter().filter_map(|row| row.get(index)).collect();
                let not_null = !values.is_empty() && values.iter().all(|value| !value.is_null());
                (column.clone(), column_type(&values), not_null)
            })
            .collect();
        writer.statement(out, &create_table(options.table, &definitions, dialect))?;
    }
    for row in rows {
        writer.row(out, row)?;
    }
    writer.close(out)
}

fn padded_number(cell: &str) -> bool {
    let digits = cell.trim_start_matches(['-', '+']).as_bytes();
    digits.len() > 1 && digits[0] == b'0' && digits[1].is_ascii_digit()
}

fn csv_values(
    text: &str,
    delimiter: &str,
    all_text: bool,
) -> Result<(Vec<String>, Vec<Vec<Value>>)> {
    let byte = table::resolve_delimiter(text, delimiter);
    let table = table::parse(text, byte, true)?;
    if table.headers.is_empty() {
        return Err(invalid("the CSV has no columns"));
    }
    let kinds: Vec<&str> = (0..table.headers.len())
        .map(|index| {
            if all_text {
                return "text";
            }
            let cells: Vec<&str> = table
                .rows
                .iter()
                .filter_map(|row| row.get(index))
                .map(|cell| cell.trim())
                .filter(|cell| !cell.is_empty())
                .collect();
            if cells.is_empty() || cells.iter().any(|cell| padded_number(cell)) {
                "text"
            } else if cells.iter().all(|cell| is_integer(cell)) {
                "integer"
            } else if cells.iter().all(|cell| parse_number(cell).is_some()) {
                "number"
            } else if cells.iter().all(|cell| is_bool(cell)) {
                "boolean"
            } else {
                "text"
            }
        })
        .collect();
    let rows = table
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .zip(&kinds)
                .map(|(cell, kind)| {
                    let trimmed = cell.trim();
                    if trimmed.is_empty() {
                        return Value::Null;
                    }
                    match *kind {
                        "integer" => trimmed
                            .trim_start_matches('+')
                            .parse::<i64>()
                            .map_or_else(|_| Value::String(cell.clone()), Value::from),
                        "number" => parse_number(trimmed)
                            .and_then(Number::from_f64)
                            .map_or_else(|| Value::String(cell.clone()), Value::Number),
                        "boolean" => Value::Bool(matches!(
                            trimmed.to_ascii_lowercase().as_str(),
                            "true" | "yes"
                        )),
                        _ => Value::String(cell.clone()),
                    }
                })
                .collect()
        })
        .collect();
    Ok((table.headers, rows))
}

fn sql_insert(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let from = match args.str("from")? {
        "auto" => {
            let trimmed = text.trim_start_matches('\u{feff}').trim_start();
            if trimmed.starts_with('[') || trimmed.starts_with('{') {
                "json"
            } else {
                "csv"
            }
        }
        other => other,
    };
    let (headers, rows) = if from == "json" {
        let records = records(text, true)?;
        (records.headers, records.rows)
    } else {
        csv_values(text, args.str("delimiter")?, args.bool("all_text"))?
    };
    let options = InsertOptions {
        table: args.str("table")?,
        dialect: args.str("dialect")?,
        batch: args.usize("batch")?,
        create: args.bool("create"),
    };
    let facts = json!({ "rows": rows.len(), "columns": headers.len(), "dialect": options.dialect });
    super::sink::stream(args, "insert", "sql", |sink| {
        write_inserts(sink, &headers, &rows, &options)?;
        Ok(facts)
    })
}

fn sql_in_clause(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let separator = match args.str("separator")? {
        "auto" => {
            if text.trim().contains('\n') {
                "newline"
            } else {
                "comma"
            }
        }
        other => other,
    };
    let pieces: Vec<&str> = match separator {
        "newline" => text.lines().collect(),
        "tab" => text.split('\t').collect(),
        "space" => text.split_whitespace().collect(),
        _ => text.split(',').collect(),
    };
    let mut seen = HashSet::new();
    let keep_duplicates = args.bool("keep_duplicates");
    let values: Vec<String> = pieces
        .into_iter()
        .map(|piece| {
            let piece = piece.trim();
            for quote in ['\'', '"'] {
                if piece.len() >= 2 && piece.starts_with(quote) && piece.ends_with(quote) {
                    return piece[1..piece.len() - 1].to_owned();
                }
            }
            piece.to_owned()
        })
        .filter(|value| !value.is_empty())
        .filter(|value| keep_duplicates || seen.insert(value.clone()))
        .collect();
    if values.is_empty() {
        return Err(invalid("no values found"));
    }
    let dialect = args.str("dialect")?;
    let numeric = values
        .iter()
        .all(|value| parse_number(value).is_some() && !padded_number(value));
    let quote = match args.str("quote")? {
        "always" => true,
        "never" => false,
        _ => !numeric,
    };
    let rendered: Vec<String> = values
        .iter()
        .map(|value| {
            if quote {
                quote_string(value, dialect)
            } else {
                value.clone()
            }
        })
        .collect();
    let chunk = args.usize("chunk")?;
    let size = if chunk == 0 { rendered.len() } else { chunk };
    let keyword = if args.bool("not") { "NOT IN" } else { "IN" };
    let column = args
        .opt_str("column")
        .map(|name| format!("{} ", quote_identifier_loose(name, dialect)));
    let lists: Vec<String> = rendered
        .chunks(size)
        .map(|part| {
            format!(
                "{}{keyword} ({})",
                column.as_deref().unwrap_or(""),
                part.join(", ")
            )
        })
        .collect();
    let result = if lists.len() == 1 {
        lists.into_iter().next().unwrap_or_default()
    } else if column.is_some() {
        let joiner = if args.bool("not") {
            "\n  AND "
        } else {
            "\n  OR "
        };
        format!("({})", lists.join(joiner))
    } else {
        lists.join("\n")
    };
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "count": values.len(), "quoted": quote }),
    ))
}

fn quote_identifier_loose(name: &str, dialect: &str) -> String {
    let plain = name.split('.').all(|part| {
        part.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    if plain {
        name.to_owned()
    } else {
        quote_identifier(name, dialect)
    }
}

fn sql_format(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let indent = if args.bool("tabs") {
        sqlformat::Indent::Tabs
    } else {
        sqlformat::Indent::Spaces(u8::try_from(args.usize("indent")?).unwrap_or(2))
    };
    let options = sqlformat::FormatOptions {
        indent,
        uppercase: match args.str("keywords")? {
            "upper" => Some(true),
            "lower" => Some(false),
            _ => None,
        },
        lines_between_queries: u8::try_from(args.usize("lines_between")? + 1).unwrap_or(2),
        dialect: match args.str("dialect")? {
            "postgres" => sqlformat::Dialect::PostgreSql,
            "sqlserver" => sqlformat::Dialect::SQLServer,
            _ => sqlformat::Dialect::Generic,
        },
        ..sqlformat::FormatOptions::default()
    };
    let result = sqlformat::format(text, &sqlformat::QueryParams::None, &options);
    let lines = result.lines().count();
    emit(args, result, "formatted", "sql", json!({ "lines": lines }))
}

pub fn minify_sql(text: &str, keep_comments: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    let mut index = 0;
    let push_token = |out: &mut String, pending: &mut bool, token: &str| {
        let first = token.chars().next().unwrap_or(' ');
        if *pending && !out.is_empty() {
            let last = out.chars().last().unwrap_or(' ');
            let tight = matches!(last, '(' | ',' | ';') || matches!(first, ')' | ',' | ';');
            if !tight {
                out.push(' ');
            }
        }
        *pending = false;
        out.push_str(token);
    };
    while index < chars.len() {
        let c = chars[index];
        let next = chars.get(index + 1).copied();
        if c.is_whitespace() {
            pending_space = true;
            index += 1;
            continue;
        }
        if c == '-' && next == Some('-') {
            let end = chars[index..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(chars.len(), |offset| index + offset);
            if keep_comments {
                let comment: String = chars[index..end].iter().collect();
                push_token(&mut out, &mut pending_space, &comment);
                out.push('\n');
            } else {
                pending_space = true;
            }
            index = end;
            continue;
        }
        if c == '/' && next == Some('*') {
            let end = (index + 2..chars.len().saturating_sub(1))
                .find(|at| chars[*at] == '*' && chars[*at + 1] == '/')
                .map_or(chars.len(), |at| at + 2);
            let hint = matches!(chars.get(index + 2), Some('!' | '+'));
            if keep_comments || hint {
                let comment: String = chars[index..end].iter().collect();
                push_token(&mut out, &mut pending_space, &comment);
            } else {
                pending_space = true;
            }
            index = end;
            continue;
        }
        if matches!(c, '\'' | '"' | '`') {
            let mut end = index + 1;
            while end < chars.len() {
                if chars[end] == c {
                    if chars.get(end + 1) == Some(&c) {
                        end += 2;
                        continue;
                    }
                    break;
                }
                end += 1;
            }
            let end = (end + 1).min(chars.len());
            let token: String = chars[index..end].iter().collect();
            push_token(&mut out, &mut pending_space, &token);
            index = end;
            continue;
        }
        if c == '$' {
            let tag_end = chars[index + 1..]
                .iter()
                .position(|c| !(c.is_alphanumeric() || *c == '_'))
                .map(|offset| index + 1 + offset);
            if let Some(tag_end) = tag_end.filter(|at| chars[*at] == '$') {
                let tag: String = chars[index..=tag_end].iter().collect();
                let rest: String = chars[tag_end + 1..].iter().collect();
                if let Some(close) = rest.find(&tag) {
                    let body_chars = rest[..close].chars().count();
                    let end = tag_end + 1 + body_chars + tag.chars().count();
                    let token: String = chars[index..end].iter().collect();
                    push_token(&mut out, &mut pending_space, &token);
                    index = end;
                    continue;
                }
            }
        }
        let mut end = index + 1;
        while end < chars.len() {
            let d = chars[end];
            if d.is_whitespace() || matches!(d, '\'' | '"' | '`' | '(' | ')' | ',' | ';') {
                break;
            }
            if (d == '-' && chars.get(end + 1) == Some(&'-'))
                || (d == '/' && chars.get(end + 1) == Some(&'*'))
            {
                break;
            }
            if matches!(c, '(' | ')' | ',' | ';') {
                break;
            }
            end += 1;
        }
        let token: String = chars[index..end].iter().collect();
        push_token(&mut out, &mut pending_space, &token);
        index = end;
    }
    out
}

fn sql_minify(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result = minify_sql(text, args.bool("keep_comments"));
    let saved = text.len().saturating_sub(result.len());
    emit(
        args,
        result,
        "minified",
        "sql",
        json!({ "bytes": text.len(), "saved_bytes": saved }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    #[test]
    fn quotes_per_dialect() {
        let tricky = "O'Brien \\ Zoë";
        assert_eq!(quote_string(tricky, "postgres"), "'O''Brien \\ Zoë'");
        assert_eq!(quote_string(tricky, "sqlite"), "'O''Brien \\ Zoë'");
        assert_eq!(quote_string(tricky, "mysql"), "'O''Brien \\\\ Zoë'");
        assert_eq!(quote_string(tricky, "sqlserver"), "N'O''Brien \\ Zoë'");
        assert_eq!(quote_string("plain", "sqlserver"), "'plain'");
        assert_eq!(
            quote_identifier("public.my \"t\"", "postgres"),
            "\"public\".\"my \"\"t\"\"\""
        );
        assert_eq!(quote_identifier("a`b", "mysql"), "`a``b`");
        assert_eq!(quote_identifier("a]b", "sqlserver"), "[a]]b]");
        assert_eq!(literal(&json!(true), "sqlite"), "1");
        assert_eq!(literal(&json!(false), "postgres"), "FALSE");
    }

    #[test]
    fn inserts_from_csv() {
        let csv = "id,name,price,active,zip,joined\n1,Ada,9.5,true,007,2024-01-02\n2,O'Neil,,false,10001,2024-02-03\n";
        let output = run(
            "csv-to-sql",
            json!({ "text": csv, "table": "users", "create": true }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "CREATE TABLE \"users\" (\n  \"id\" INTEGER NOT NULL,\n  \"name\" TEXT NOT NULL,\n  \"price\" DOUBLE PRECISION,\n  \"active\" BOOLEAN NOT NULL,\n  \"zip\" TEXT NOT NULL,\n  \"joined\" DATE NOT NULL\n);\n\nINSERT INTO \"users\" (\"id\", \"name\", \"price\", \"active\", \"zip\", \"joined\") VALUES\n  (1, 'Ada', 9.5, TRUE, '007', '2024-01-02'),\n  (2, 'O''Neil', NULL, FALSE, '10001', '2024-02-03');"
        );
        let mysql = run(
            "csv-to-sql",
            json!({ "text": csv, "dialect": "mysql", "batch": 1 }),
        )
        .unwrap();
        assert_eq!(
            mysql.text,
            "INSERT INTO `data` (`id`, `name`, `price`, `active`, `zip`, `joined`) VALUES\n  (1, 'Ada', 9.5, TRUE, '007', '2024-01-02');\nINSERT INTO `data` (`id`, `name`, `price`, `active`, `zip`, `joined`) VALUES\n  (2, 'O''Neil', NULL, FALSE, '10001', '2024-02-03');"
        );
    }

    #[test]
    fn inserts_from_json() {
        let output = run(
            "json-to-sql",
            json!({ "text": "[{\"id\":1,\"tags\":[\"a\"],\"user\":{\"name\":\"Zoë\"},\"ok\":true}]", "dialect": "sqlserver", "create": true, "table": "t" }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "CREATE TABLE [t] (\n  [id] INT NOT NULL,\n  [tags] NVARCHAR(MAX) NOT NULL,\n  [user_name] NVARCHAR(MAX) NOT NULL,\n  [ok] BIT NOT NULL\n);\n\nINSERT INTO [t] ([id], [tags], [user_name], [ok]) VALUES\n  (1, '[\"a\"]', N'Zoë', 1);"
        );
    }

    #[test]
    fn builds_in_clauses() {
        let output = run(
            "sql-in-clause",
            json!({ "text": "a\nb\n'c'\na\n" , "column": "code"}),
        )
        .unwrap();
        assert_eq!(output.text, "code IN ('a', 'b', 'c')");
        let numbers = run(
            "sql-in-clause",
            json!({ "text": "1, 2, 3, 4, 5", "chunk": 2, "column": "id", "not": true }),
        )
        .unwrap();
        assert_eq!(
            numbers.text,
            "(id NOT IN (1, 2)\n  AND id NOT IN (3, 4)\n  AND id NOT IN (5))"
        );
        let zips = run("sql-in-clause", json!({ "text": "007,10001" })).unwrap();
        assert_eq!(zips.text, "IN ('007', '10001')");
    }

    #[test]
    fn formats_and_minifies() {
        let sql = "select a, b from t where x = 'it''s -- fine' and y in (1,2) -- trailing\n/* block */ order by a;";
        let formatted = run("sql-format", json!({ "text": sql })).unwrap();
        assert_eq!(
            formatted.text,
            "SELECT\n  a,\n  b\nFROM\n  t\nWHERE\n  x = 'it''s -- fine'\n  AND y IN (1, 2) -- trailing\n  /* block */\nORDER BY\n  a;"
        );
        let minified = run("sql-minify", json!({ "text": formatted.text })).unwrap();
        assert_eq!(
            minified.text,
            "SELECT a,b FROM t WHERE x = 'it''s -- fine' AND y IN (1,2) ORDER BY a;"
        );
        assert_eq!(
            minify_sql("select $$ a  b $$, /*+ hint */ \"x  y\"  from [t]", false),
            "select $$ a  b $$,/*+ hint */ \"x  y\" from [t]"
        );
    }

    #[test]
    fn insert_batches_and_empty_tables() {
        let three = "id\n1\n2\n3\n";
        assert_eq!(
            run(
                "sql-insert",
                json!({ "text": three, "batch": 2, "table": "t" })
            )
            .unwrap()
            .text,
            "INSERT INTO \"t\" (\"id\") VALUES\n  (1),\n  (2);\nINSERT INTO \"t\" (\"id\") VALUES\n  (3);"
        );
        assert_eq!(
            run(
                "sql-insert",
                json!({ "text": three, "batch": 3, "table": "t" })
            )
            .unwrap()
            .text,
            "INSERT INTO \"t\" (\"id\") VALUES\n  (1),\n  (2),\n  (3);"
        );
        assert_eq!(
            run(
                "sql-insert",
                json!({ "text": "id,name\n", "create": true, "table": "s.t" })
            )
            .unwrap()
            .text,
            "CREATE TABLE \"s\".\"t\" (\n  \"id\" TEXT,\n  \"name\" TEXT\n);"
        );
        let rows = (0..1500).fold(String::new(), |mut rows, index| {
            rows.push_str(&index.to_string());
            rows.push('\n');
            rows
        });
        let server = run(
            "sql-insert",
            json!({ "text": format!("n\n{rows}"), "dialect": "sqlserver", "batch": 5000 }),
        )
        .unwrap();
        assert_eq!(
            server
                .text
                .matches("INSERT INTO [data] ([n]) VALUES")
                .count(),
            2
        );
        assert!(server.text.ends_with("  (1499);"));
    }

    #[test]
    fn insert_quotes_unicode_and_big_numbers() {
        let output = run(
            "sql-insert",
            json!({ "text": "[{\"name\":\"Zoë O'Neil\",\"n\":9223372036854775807,\"tags\":[1]}]", "dialect": "sqlserver", "create": true }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "CREATE TABLE [data] (\n  [name] NVARCHAR(MAX) NOT NULL,\n  [n] BIGINT NOT NULL,\n  [tags] NVARCHAR(MAX) NOT NULL\n);\n\nINSERT INTO [data] ([name], [n], [tags]) VALUES\n  (N'Zoë O''Neil', 9223372036854775807, '[1]');"
        );
        let mysql = run(
            "sql-insert",
            json!({ "text": "a\nback\\slash\n", "dialect": "mysql" }),
        )
        .unwrap();
        assert!(mysql.text.ends_with("('back\\\\slash');"), "{}", mysql.text);
        let padded = run("sql-insert", json!({ "text": "zip\n007\n12\n" })).unwrap();
        assert!(
            padded.text.ends_with("  ('007'),\n  ('12');"),
            "{}",
            padded.text
        );
    }
}
