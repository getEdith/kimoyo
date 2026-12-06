use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use anyhow::Result;
use heck::ToSnakeCase;
use regex::Regex;
use serde_json::{Value, json};
use unicode_width::UnicodeWidthStr as _;

use super::table::{self, Table, format_number, is_bool, is_date, is_integer, parse_number};
use super::{DATA_MAX, DELIMITER, OUT, emit, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, list, short, text};
use crate::{aliases, examples, params};

const CSV_IN: Param = text("text", "CSV data").pos().len(1, DATA_MAX);
const NO_HEADER: Param = flag(
    "no_header",
    "The first row is data; name columns column_1, column_2, ...",
);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "csv-analyze",
            Category::Data,
            "Profile every CSV column: type, filled and empty counts, unique values, min, max, mean and median",
            params![CSV_IN, DELIMITER, NO_HEADER],
            csv_analyze,
        )
        .examples(examples![
            example("Profile a file", r##"{"text_file":"{csv}"}"##).expect("age     integer       6      0       5     23     85   41.5      36"),
            example("Semicolon data", r##"{"text":"a;b\n1;x\n2;y","delimiter":"semicolon"}"##).expect("2 rows, 2 columns, semicolon separated"),
        ])
        .aliases(aliases![
            alias("csv-analyzer", "Profile CSV columns"),
            alias("csv-profile", "Profile CSV columns"),
        ]),
        Tool::new(
            "csv-clean",
            Category::Data,
            "Trim cells, drop empty rows and columns, remove duplicate rows and normalize headers; with no step flags every step runs",
            params![
                CSV_IN,
                DELIMITER,
                flag("trim", "Trim spaces around every cell and header"),
                flag("drop_empty_rows", "Remove rows where every cell is empty"),
                flag("drop_empty_columns", "Remove columns where every cell is empty"),
                flag("dedupe", "Remove exact duplicate rows, keeping the first"),
                flag("normalize_headers", "Turn headers into unique snake_case names"),
                OUT,
            ],
            csv_clean,
        )
        .examples(examples![
            example("Every cleanup step", r##"{"text":"  Name ,Age\n Ada , 36\n,\nAda,36\n"}"##).expect("name,age\nAda,36\n"),
            example("Only remove duplicate rows", r##"{"text_file":"{csv}","dedupe":true,"output":"{out}/clean.csv"}"##).expect("Wrote "),
        ])
        .writes()
        .aliases(aliases![alias("csv-cleaner", "Clean up messy CSV")]),
        Tool::new(
            "csv-duplicates",
            Category::Data,
            "Find, remove or extract duplicate CSV rows, comparing all columns or chosen ones",
            params![
                CSV_IN,
                DELIMITER,
                NO_HEADER,
                list("columns", "Columns to compare (names or #1, #2...); all columns when empty").default("[]").len(0, 1000).item_len(200),
                choice("action", "report lists duplicate groups; remove keeps the first of each; extract keeps only rows that repeat", &["report", "remove", "extract"]).default("report"),
                flag("ignore_case", "Treat values that differ only in case as equal"),
                flag("trim", "Ignore spaces around values when comparing"),
                OUT,
            ],
            csv_duplicates,
        )
        .examples(examples![
            example("Report duplicate rows", r##"{"text_file":"{csv}"}"##).expect("lines 2, 6: Ada, 36, London, 91.5"),
            example("Keep the first row per name", r##"{"text_file":"{csv}","action":"remove","columns":["name"]}"##).expect("Zoë,23,Zürich,\nGrace,85,Arlington,99"),
            example("Rows whose email repeats in any case", r##"{"text":"email\nA@x.com\na@x.com\nb@x.com","action":"extract","ignore_case":true}"##).expect("email\nA@x.com\na@x.com\n"),
        ])
        .writes()
        .aliases(aliases![alias("csv-dedupe", "Remove duplicate CSV rows").preset(&[("action", "remove")])]),
        Tool::new(
            "csv-missing",
            Category::Data,
            "Report, drop or fill missing CSV values (empty, NA, N/A, null, None, NaN, -)",
            params![
                CSV_IN,
                DELIMITER,
                NO_HEADER,
                list("columns", "Columns to check; all columns when empty").default("[]").len(0, 1000).item_len(200),
                choice("action", "What to do with missing values", &["report", "drop", "fill"]).default("report"),
                choice("fill", "How to fill: a fixed value, the column mean, median or mode, or the previous value", &["value", "mean", "median", "mode", "previous"]).default("value"),
                short("value", "Replacement used by fill=value").len(0, 200).default(""),
                flag("strict", "Only count empty cells as missing"),
                OUT,
            ],
            csv_missing,
        )
        .examples(examples![
            example("Report missing values", r##"{"text_file":"{csv}"}"##).expect("score: 1 missing (16.7%) on line 5"),
            example("Fill with the column mean", r##"{"text_file":"{csv}","action":"fill","fill":"mean","columns":["score"]}"##).expect("Zoë,23,Zürich,89.45"),
            example("Drop incomplete rows", r##"{"text_file":"{csv}","action":"drop","output":"{out}/complete.csv"}"##).expect("Wrote "),
        ])
        .writes()
        .aliases(aliases![alias("csv-missing-values", "Find and fill missing CSV values")]),
        Tool::new(
            "csv-split-column",
            Category::Data,
            "Split one CSV column into several by a separator",
            params![
                CSV_IN,
                DELIMITER,
                short("column", "Column to split (name or #1, #2...)").len(1, 200),
                short("separator", "Text to split on").len(1, 20).default(","),
                list("into", "Names for the new columns; the last one keeps any remainder").default("[]").len(0, 100).item_len(200),
                flag("keep", "Keep the original column"),
                flag("keep_spaces", "Do not trim the split parts"),
                OUT,
            ],
            csv_split_column,
        )
        .examples(examples![
            example("Split full names", r##"{"text":"id,full\n1,Ada Lovelace\n2,Linus Torvalds","column":"full","separator":" ","into":["first","last"]}"##).expect("id,first,last\n1,Ada,Lovelace\n2,Linus,Torvalds"),
            example("Keep the original column", r##"{"text":"tags\na;b","column":"tags","separator":";","keep":true}"##).expect("tags,tags_1,tags_2\na;b,a,b"),
        ])
        .writes(),
        Tool::new(
            "csv-merge-columns",
            Category::Data,
            "Join several CSV columns into one with a separator",
            params![
                CSV_IN,
                DELIMITER,
                list("columns", "Columns to merge, in order").len(2, 100).item_len(200),
                short("separator", "Text placed between values").len(0, 20).default(" "),
                short("name", "Name of the merged column; defaults to the joined names").len(1, 200).optional(),
                flag("keep", "Keep the original columns"),
                flag("skip_empty", "Leave out empty values instead of adding extra separators"),
                OUT,
            ],
            csv_merge_columns,
        )
        .examples(examples![
            example("Join first and last name", r##"{"text":"first,last,age\nAda,Lovelace,36","columns":["first","last"],"name":"full"}"##).expect("full,age\nAda Lovelace,36"),
            example("Address without empty parts", r##"{"text":"street,city,zip\nMain St,,10001","columns":["street","city","zip"],"separator":", ","skip_empty":true,"name":"address"}"##).expect("address\n\"Main St, 10001\""),
        ])
        .writes(),
        Tool::new(
            "csv-sort-filter",
            Category::Data,
            "Sort CSV rows by columns, filter them with conditions like `age >= 18` or `name contains ann`, and pick columns",
            params![
                CSV_IN,
                DELIMITER,
                NO_HEADER,
                list("sort", "Sort keys like `price`, `price:desc` or `name:asc`, most important first").default("[]").len(0, 20).item_len(200),
                list("where", "Conditions: column = != > >= < <= value, or column contains|startswith|endswith|matches value, or column empty|notempty").default("[]").len(0, 50).item_len(500),
                flag("any", "Keep rows matching any condition instead of all"),
                list("select", "Columns to output, in order; all when empty").default("[]").len(0, 1000).item_len(200),
                int("limit", "Keep at most this many rows (0 for no limit)", 0, 100_000_000).default("0"),
                OUT,
            ],
            csv_sort_filter,
        )
        .examples(examples![
            example("Filter, sort and select", r##"{"text_file":"{csv}","where":["age >= 30"],"sort":["age:desc"],"select":["name","age"]}"##).expect("name,age\nGrace,85\n\"Doe, Jane\",41\nAda,36"),
            example("First city containing on", r##"{"text_file":"{csv}","where":["city contains on"],"limit":1}"##).expect("name,age,city,score\nAda,36,London,91.5\n"),
            example("Match any condition", r##"{"text_file":"{csv}","where":["score empty","name startswith G"],"any":true,"select":["name"]}"##).expect("name\nZoë\nGrace"),
        ])
        .writes()
        .aliases(aliases![
            alias("csv-studio", "Sort, filter and select CSV columns"),
            alias("csv-sort", "Sort CSV rows by columns"),
            alias("csv-filter", "Filter CSV rows with conditions"),
        ]),
        Tool::new(
            "csv-delimiter",
            Category::Data,
            "Change the field separator of CSV data (comma, tab, semicolon, pipe) with correct quoting",
            params![
                CSV_IN,
                DELIMITER,
                choice("to", "Separator to write", &["comma", "tab", "semicolon", "pipe"]).default("comma"),
                OUT,
            ],
            csv_delimiter,
        )
        .examples(examples![
            example("Comma to semicolon", r##"{"text_file":"{csv}","to":"semicolon"}"##).expect("name;age;city;score\nAda;36;London;91.5"),
            example("TSV to CSV with quoting", r##"{"text":"a\tb\n1\tx,y","delimiter":"tab","to":"comma"}"##).expect("a,b\n1,\"x,y\""),
        ])
        .writes()
        .aliases(aliases![
            alias("csv-delimiter-converter", "Change the CSV separator"),
            alias("tsv-to-csv", "Convert tab-separated values to CSV").preset(&[("delimiter", "tab"), ("to", "comma")]),
            alias("csv-to-tsv", "Convert CSV to tab-separated values").preset(&[("to", "tab")]),
        ]),
        Tool::new(
            "csv-validate",
            Category::Data,
            "Check CSV for ragged rows, quoting problems, blank lines and bad headers, with line numbers",
            params![
                CSV_IN,
                DELIMITER,
                NO_HEADER,
                int("max_issues", "Most issues to list", 1, 10_000).default("100"),
            ],
            csv_validate,
        )
        .examples(examples![
            example("Find ragged rows and blank lines", r##"{"text":"a,b\n1,2,3\n\n4\n"}"##).expect("line 2: error: row has 3 fields, expected 2\nline 3: warning: blank line"),
            example("A clean file", r##"{"text_file":"{csv}"}"##).expect("Valid CSV: 6 rows, 4 columns, comma separated"),
        ])
        .aliases(aliases![
            alias("csv-validator", "Find problems in CSV"),
            alias("csv-lint", "Find problems in CSV"),
        ]),
        Tool::new(
            "csv-format",
            Category::Data,
            "Render CSV as an aligned text table or a Markdown table",
            params![
                CSV_IN,
                DELIMITER,
                NO_HEADER,
                choice("style", "Output style", &["table", "markdown"]).default("table"),
                int("max_width", "Cut cells longer than this many characters (0 for no limit)", 0, 1000).default("0"),
                OUT,
            ],
            csv_format,
        )
        .examples(examples![
            example("Aligned text table", r##"{"text_file":"{csv}"}"##).expect("Doe, Jane   41  New York   77.25"),
            example("Markdown table", r##"{"text_file":"{csv}","style":"markdown"}"##).expect("| --------- | --: | --------- | ----: |"),
            example("Cut long cells", r##"{"text":"id,note\n1,a very long note indeed","max_width":8}"##),
        ])
        .writes()
        .aliases(aliases![
            alias("csv-formatter", "Align CSV as a readable table"),
            alias("csv-to-markdown", "Convert CSV to a Markdown table").preset(&[("style", "markdown")]),
        ]),
    ]
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

fn csv_result(args: &Args, table: &Table, delimiter: u8, extra: Value) -> Result<Output> {
    let text = table.to_csv(delimiter)?;
    let mut facts = json!({ "rows": table.rows.len(), "columns": table.headers.len() });
    if let (Some(target), Value::Object(source)) = (facts.as_object_mut(), extra) {
        target.extend(source);
    }
    let ext = if delimiter == b'\t' { "tsv" } else { "csv" };
    emit(args, text, "data", ext, facts)
}

fn kind_of(values: &[&str]) -> &'static str {
    if values.is_empty() {
        "empty"
    } else if values.iter().all(|value| is_integer(value)) {
        "integer"
    } else if values.iter().all(|value| parse_number(value).is_some()) {
        "number"
    } else if values.iter().all(|value| is_bool(value)) {
        "boolean"
    } else if values.iter().all(|value| is_date(value)) {
        "date"
    } else {
        "text"
    }
}

fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        f64::midpoint(sorted[n / 2 - 1], sorted[n / 2])
    }
}

fn csv_analyze(args: &Args) -> Result<Output> {
    let (table, delimiter) = table::read(args)?;
    let mut details = Vec::new();
    let mut lines = vec![
        [
            "column", "type", "filled", "empty", "unique", "min", "max", "mean", "median",
        ]
        .map(str::to_owned)
        .to_vec(),
    ];
    for (index, name) in table.headers.iter().enumerate() {
        let values: Vec<&str> = table
            .rows
            .iter()
            .filter_map(|row| row.get(index))
            .map(|cell| cell.trim())
            .filter(|cell| !cell.is_empty())
            .collect();
        let empty = table.rows.len() - values.len();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for value in &values {
            *counts.entry(value).or_insert(0) += 1;
        }
        let top = counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(value, count)| json!({ "value": value, "count": count }));
        let kind = kind_of(&values);
        let mut detail = json!({
            "name": name,
            "type": kind,
            "filled": values.len(),
            "empty": empty,
            "unique": counts.len(),
            "top": top,
        });
        let (min, max, mean, mid) = match kind {
            "integer" | "number" => {
                let mut numbers: Vec<f64> = values.iter().filter_map(|v| parse_number(v)).collect();
                numbers.sort_by(f64::total_cmp);
                let sum: f64 = numbers.iter().sum();
                let mean = sum / numbers.len() as f64;
                let mid = median(&numbers);
                let (lo, hi) = (
                    numbers.first().copied().unwrap_or(0.0),
                    numbers.last().copied().unwrap_or(0.0),
                );
                detail["min"] = json!(lo);
                detail["max"] = json!(hi);
                detail["mean"] = json!(mean);
                detail["median"] = json!(mid);
                detail["sum"] = json!(sum);
                (
                    format_number(lo),
                    format_number(hi),
                    format_number(mean),
                    format_number(mid),
                )
            }
            "date" => {
                let lo = values.iter().min().copied().unwrap_or_default();
                let hi = values.iter().max().copied().unwrap_or_default();
                detail["min"] = json!(lo);
                detail["max"] = json!(hi);
                (lo.to_owned(), hi.to_owned(), String::new(), String::new())
            }
            "text" => {
                let lengths: Vec<usize> = values.iter().map(|v| v.chars().count()).collect();
                let lo = lengths.iter().min().copied().unwrap_or(0);
                let hi = lengths.iter().max().copied().unwrap_or(0);
                detail["min_length"] = json!(lo);
                detail["max_length"] = json!(hi);
                (
                    format!("len {lo}"),
                    format!("len {hi}"),
                    String::new(),
                    String::new(),
                )
            }
            _ => Default::default(),
        };
        lines.push(vec![
            name.clone(),
            kind.to_owned(),
            values.len().to_string(),
            empty.to_string(),
            counts.len().to_string(),
            min,
            max,
            mean,
            mid,
        ]);
        details.push(detail);
    }
    let mut text = format!(
        "{} rows, {} columns, {} separated\n\n",
        table.rows.len(),
        table.headers.len(),
        table::delimiter_name(delimiter)
    );
    text.push_str(&align(
        &lines,
        &[false, false, true, true, true, true, true, true, true],
    ));
    Ok(Output::with(
        text.trim_end().to_owned(),
        json!({
            "rows": table.rows.len(),
            "columns": table.headers.len(),
            "delimiter": table::delimiter_name(delimiter),
            "details": details,
        }),
    ))
}

fn align(lines: &[Vec<String>], right: &[bool]) -> String {
    let width = lines.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..width)
        .map(|index| {
            lines
                .iter()
                .filter_map(|line| line.get(index))
                .map(|cell| cell.width())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    for (row, line) in lines.iter().enumerate() {
        let mut cells = Vec::new();
        for (index, cell) in line.iter().enumerate() {
            let pad = widths[index].saturating_sub(cell.width());
            if right.get(index).copied().unwrap_or(false) && row > 0 {
                cells.push(format!("{}{cell}", " ".repeat(pad)));
            } else {
                cells.push(format!("{cell}{}", " ".repeat(pad)));
            }
        }
        out.push_str(cells.join("  ").trim_end());
        out.push('\n');
        if row == 0 {
            let rule: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
            out.push_str(&rule.join("  "));
            out.push('\n');
        }
    }
    out
}

fn unique_headers(headers: &[String]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            let mut name = header.trim().to_snake_case();
            if name.is_empty() {
                name = format!("column_{}", index + 1);
            }
            let count = seen.entry(name.clone()).or_insert(0);
            *count += 1;
            if *count == 1 {
                name
            } else {
                format!("{name}_{count}")
            }
        })
        .collect()
}

fn csv_clean(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let delimiter = table::resolve_delimiter(text, args.str("delimiter")?);
    let mut table = table::parse(text, delimiter, true)?;
    let steps = [
        "trim",
        "drop_empty_rows",
        "drop_empty_columns",
        "dedupe",
        "normalize_headers",
    ];
    let all = steps.iter().all(|step| !args.bool(step));
    let on = |step: &str| all || args.bool(step);
    let mut trimmed = 0;
    if on("trim") {
        for cell in table
            .headers
            .iter_mut()
            .chain(table.rows.iter_mut().flatten())
        {
            let clean = cell.trim();
            if clean.len() != cell.len() {
                *cell = clean.to_owned();
                trimmed += 1;
            }
        }
    }
    if on("normalize_headers") {
        table.headers = unique_headers(&table.headers);
    }
    let before_rows = table.rows.len();
    if on("drop_empty_rows") {
        table
            .rows
            .retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    }
    let empty_rows = before_rows - table.rows.len();
    let before_columns = table.headers.len();
    if on("drop_empty_columns") {
        let keep: Vec<usize> = (0..table.headers.len())
            .filter(|index| {
                table
                    .rows
                    .iter()
                    .any(|row| row.get(*index).is_some_and(|cell| !cell.trim().is_empty()))
            })
            .collect();
        table.select(&keep);
    }
    let empty_columns = before_columns - table.headers.len();
    let before_dedupe = table.rows.len();
    if on("dedupe") {
        let mut seen = HashSet::new();
        table.rows.retain(|row| seen.insert(row.clone()));
    }
    let duplicates = before_dedupe - table.rows.len();
    csv_result(
        args,
        &table,
        delimiter,
        json!({
            "trimmed_cells": trimmed,
            "empty_rows_removed": empty_rows,
            "empty_columns_removed": empty_columns,
            "duplicates_removed": duplicates,
        }),
    )
}

fn key_columns(table: &Table, args: &Args) -> Result<Vec<usize>> {
    let names = args.strings("columns");
    if names.is_empty() {
        Ok((0..table.headers.len()).collect())
    } else {
        table.columns(&names)
    }
}

fn csv_duplicates(args: &Args) -> Result<Output> {
    let (mut table, delimiter) = table::read(args)?;
    let columns = key_columns(&table, args)?;
    let (ignore_case, trim) = (args.bool("ignore_case"), args.bool("trim"));
    let keys: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .map(|index| {
                    let cell = row.get(*index).map_or("", String::as_str);
                    let cell = if trim { cell.trim() } else { cell };
                    if ignore_case {
                        cell.to_lowercase()
                    } else {
                        cell.to_owned()
                    }
                })
                .collect()
        })
        .collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut index_of: HashMap<&Vec<String>, usize> = HashMap::new();
    for (row, key) in keys.iter().enumerate() {
        if let Some(group) = index_of.get(key) {
            groups[*group].push(row);
        } else {
            index_of.insert(key, groups.len());
            groups.push(vec![row]);
        }
    }
    let repeated: Vec<&Vec<usize>> = groups.iter().filter(|group| group.len() > 1).collect();
    let duplicate_rows: usize = repeated.iter().map(|group| group.len() - 1).sum();
    match args.str("action")? {
        "remove" => {
            let keep: HashSet<usize> = groups.iter().map(|group| group[0]).collect();
            let mut index = 0;
            table.rows.retain(|_| {
                index += 1;
                keep.contains(&(index - 1))
            });
            csv_result(
                args,
                &table,
                delimiter,
                json!({ "removed": duplicate_rows }),
            )
        }
        "extract" => {
            let keep: HashSet<usize> = repeated
                .iter()
                .flat_map(|group| group.iter().copied())
                .collect();
            let mut index = 0;
            table.rows.retain(|_| {
                index += 1;
                keep.contains(&(index - 1))
            });
            csv_result(args, &table, delimiter, json!({ "groups": repeated.len() }))
        }
        _ => {
            let mut text = if repeated.is_empty() {
                format!("No duplicates among {}", plural(table.rows.len(), "row"))
            } else {
                format!(
                    "{} in {} (of {}):\n",
                    plural(duplicate_rows, "duplicate row"),
                    plural(repeated.len(), "group"),
                    plural(table.rows.len(), "row")
                )
            };
            let mut report = Vec::new();
            for group in repeated.iter().take(1000) {
                let lines: Vec<u64> = group.iter().map(|row| table.line(*row)).collect();
                let values: Vec<String> = columns
                    .iter()
                    .map(|index| {
                        table.rows[group[0]]
                            .get(*index)
                            .cloned()
                            .unwrap_or_default()
                    })
                    .collect();
                let mut shown: Vec<String> =
                    lines.iter().take(10).map(ToString::to_string).collect();
                if lines.len() > 10 {
                    shown.push(format!("... {} more", lines.len() - 10));
                }
                let _ = writeln!(
                    text,
                    "lines {}: {}",
                    shown.join(", "),
                    preview(&values.join(", "))
                );
                report.push(json!({ "lines": lines, "values": values }));
            }
            Ok(Output::with(
                text.trim_end().to_owned(),
                json!({ "rows": table.rows.len(), "duplicates": duplicate_rows, "groups": report }),
            ))
        }
    }
}

fn preview(text: &str) -> String {
    let flat = text.replace(['\n', '\r'], " ");
    if flat.chars().count() > 80 {
        format!("{}...", flat.chars().take(77).collect::<String>())
    } else {
        flat
    }
}

fn is_missing(cell: &str, strict: bool) -> bool {
    let value = cell.trim();
    value.is_empty()
        || (!strict
            && matches!(
                value.to_ascii_lowercase().as_str(),
                "na" | "n/a" | "null" | "none" | "nan" | "-" | "?" | "nil" | "#n/a"
            ))
}

fn csv_missing(args: &Args) -> Result<Output> {
    let (mut table, delimiter) = table::read(args)?;
    let columns = key_columns(&table, args)?;
    let strict = args.bool("strict");
    let missing_at = |table: &Table, column: usize| -> Vec<usize> {
        table
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| is_missing(row.get(column).map_or("", String::as_str), strict))
            .map(|(index, _)| index)
            .collect()
    };
    match args.str("action")? {
        "drop" => {
            let before = table.rows.len();
            table.rows.retain(|row| {
                !columns
                    .iter()
                    .any(|index| is_missing(row.get(*index).map_or("", String::as_str), strict))
            });
            let removed = before - table.rows.len();
            csv_result(args, &table, delimiter, json!({ "removed": removed }))
        }
        "fill" => {
            let method = args.str("fill")?;
            let mut filled = 0;
            for column in columns {
                let gaps = missing_at(&table, column);
                if gaps.is_empty() {
                    continue;
                }
                let present: Vec<String> = table
                    .rows
                    .iter()
                    .filter_map(|row| row.get(column))
                    .filter(|cell| !is_missing(cell, strict))
                    .map(|cell| cell.trim().to_owned())
                    .collect();
                let replacement = match method {
                    "mean" | "median" => {
                        let mut numbers = Vec::with_capacity(present.len());
                        for value in &present {
                            numbers.push(parse_number(value).ok_or_else(|| {
                                invalid(format!(
                                    "column `{}` is not numeric (found `{value}`); use fill=mode or fill=value",
                                    table.headers[column]
                                ))
                            })?);
                        }
                        if numbers.is_empty() {
                            None
                        } else if method == "mean" {
                            Some(format_number(
                                numbers.iter().sum::<f64>() / numbers.len() as f64,
                            ))
                        } else {
                            numbers.sort_by(f64::total_cmp);
                            Some(format_number(median(&numbers)))
                        }
                    }
                    "mode" => {
                        let mut counts: HashMap<&str, usize> = HashMap::new();
                        for value in &present {
                            *counts.entry(value.as_str()).or_insert(0) += 1;
                        }
                        let best = counts.values().max().copied().unwrap_or(0);
                        present
                            .iter()
                            .find(|value| counts.get(value.as_str()) == Some(&best))
                            .cloned()
                    }
                    "previous" => None,
                    _ => Some(args.str("value")?.to_owned()),
                };
                if method == "previous" {
                    let mut last: Option<String> = None;
                    for row in &mut table.rows {
                        let Some(cell) = row.get_mut(column) else {
                            continue;
                        };
                        if is_missing(cell, strict) {
                            if let Some(value) = &last {
                                cell.clone_from(value);
                                filled += 1;
                            }
                        } else {
                            last = Some(cell.clone());
                        }
                    }
                    continue;
                }
                if let Some(value) = replacement {
                    for row in gaps {
                        if let Some(cell) = table.rows[row].get_mut(column) {
                            cell.clone_from(&value);
                            filled += 1;
                        }
                    }
                }
            }
            csv_result(args, &table, delimiter, json!({ "filled": filled }))
        }
        _ => {
            let mut report = Vec::new();
            let mut text = String::new();
            let mut rows_with_missing = HashSet::new();
            for column in columns {
                let gaps = missing_at(&table, column);
                rows_with_missing.extend(gaps.iter().copied());
                let lines: Vec<u64> = gaps.iter().map(|row| table.line(*row)).collect();
                let percent = if table.rows.is_empty() {
                    0.0
                } else {
                    gaps.len() as f64 * 100.0 / table.rows.len() as f64
                };
                if !gaps.is_empty() {
                    let shown: Vec<String> =
                        lines.iter().take(20).map(ToString::to_string).collect();
                    let more = if lines.len() > 20 {
                        format!(", ... {} more", lines.len() - 20)
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        text,
                        "{}: {} missing ({}%) on {} {}{more}",
                        table.headers[column],
                        gaps.len(),
                        format_number((percent * 10.0).round() / 10.0),
                        if lines.len() == 1 { "line" } else { "lines" },
                        shown.join(", ")
                    );
                }
                report.push(json!({
                    "column": table.headers[column],
                    "missing": gaps.len(),
                    "percent": (percent * 10.0).round() / 10.0,
                    "lines": lines,
                }));
            }
            let summary = if rows_with_missing.is_empty() {
                format!("No missing values in {}", plural(table.rows.len(), "row"))
            } else {
                format!(
                    "{} of {} {} missing values",
                    rows_with_missing.len(),
                    plural(table.rows.len(), "row"),
                    if rows_with_missing.len() == 1 {
                        "has"
                    } else {
                        "have"
                    }
                )
            };
            let text = if text.is_empty() {
                summary
            } else {
                format!("{summary}\n\n{}", text.trim_end())
            };
            Ok(Output::with(
                text,
                json!({ "rows": table.rows.len(), "rows_with_missing": rows_with_missing.len(), "columns": report }),
            ))
        }
    }
}

fn csv_split_column(args: &Args) -> Result<Output> {
    let (mut table, delimiter) = table::read(args)?;
    let source = table.column(args.str("column")?)?;
    let separator = args.str("separator")?;
    let names = args.strings("into");
    let trim = !args.bool("keep_spaces");
    let split = |cell: &str| -> Vec<String> {
        let parts: Vec<&str> = if names.is_empty() {
            cell.splitn(100, separator).collect()
        } else {
            cell.splitn(names.len(), separator).collect()
        };
        parts
            .into_iter()
            .map(|part| {
                if trim {
                    part.trim().to_owned()
                } else {
                    part.to_owned()
                }
            })
            .collect()
    };
    let pieces: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| split(row.get(source).map_or("", String::as_str)))
        .collect();
    let count = if names.is_empty() {
        pieces.iter().map(Vec::len).max().unwrap_or(1)
    } else {
        names.len()
    };
    let new_headers: Vec<String> = if names.is_empty() {
        (1..=count)
            .map(|index| format!("{}_{index}", table.headers[source]))
            .collect()
    } else {
        names.clone()
    };
    let keep = args.bool("keep");
    let insert_at = if keep { source + 1 } else { source };
    let splice = |cells: &mut Vec<String>, added: Vec<String>| {
        if !keep {
            drop(cells.remove(source));
        }
        let tail = cells.split_off(insert_at);
        cells.extend(added);
        cells.extend(tail);
    };
    splice(&mut table.headers, new_headers);
    for (row, mut parts) in table.rows.iter_mut().zip(pieces) {
        parts.resize(count, String::new());
        splice(row, parts);
    }
    csv_result(args, &table, delimiter, json!({ "new_columns": count }))
}

fn csv_merge_columns(args: &Args) -> Result<Output> {
    let (mut table, delimiter) = table::read(args)?;
    let columns = table.columns(&args.strings("columns"))?;
    let separator = args.str("separator").unwrap_or("");
    let skip_empty = args.bool("skip_empty");
    let name = args.opt_str("name").map_or_else(
        || {
            columns
                .iter()
                .map(|index| table.headers[*index].clone())
                .collect::<Vec<_>>()
                .join("_")
        },
        str::to_owned,
    );
    let first = columns.iter().copied().min().unwrap_or(0);
    let keep = args.bool("keep");
    let merge = |cells: &[String]| -> String {
        columns
            .iter()
            .map(|index| cells.get(*index).map_or("", String::as_str))
            .filter(|value| !skip_empty || !value.trim().is_empty())
            .collect::<Vec<_>>()
            .join(separator)
    };
    let remove: HashSet<usize> = if keep {
        HashSet::new()
    } else {
        columns.iter().copied().collect()
    };
    let rebuild = |cells: &[String], merged: String| -> Vec<String> {
        let mut out = Vec::with_capacity(cells.len() + 1);
        for (index, cell) in cells.iter().enumerate() {
            if index == first && !keep {
                out.push(merged.clone());
            }
            if !remove.contains(&index) {
                out.push(cell.clone());
            }
            if index == first && keep {
                out.push(merged.clone());
            }
        }
        out
    };
    let rows: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| rebuild(row, merge(row)))
        .collect();
    table.headers = rebuild(&table.headers, name);
    table.rows = rows;
    csv_result(args, &table, delimiter, Value::Null)
}

#[derive(Debug)]
enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
    StartsWith,
    EndsWith,
    Matches(Regex),
    Empty,
    NotEmpty,
}

#[derive(Debug)]
struct Condition {
    column: usize,
    op: Op,
    value: String,
}

fn unquote(value: &str) -> &str {
    let value = value.trim();
    for quote in ['"', '\''] {
        if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
            return &value[1..value.len() - 1];
        }
    }
    value
}

fn parse_condition(raw: &str, table: &Table) -> Result<Condition> {
    let lower = raw.to_ascii_lowercase();
    for word in [" contains ", " startswith ", " endswith ", " matches "] {
        if let Some(position) = lower.find(word) {
            let column = table.column(unquote(&raw[..position]))?;
            let value = unquote(&raw[position + word.len()..]).to_owned();
            let op = match word.trim() {
                "contains" => Op::Contains,
                "startswith" => Op::StartsWith,
                "endswith" => Op::EndsWith,
                _ => Op::Matches(Regex::new(&value).map_err(|error| {
                    invalid(format!(
                        "`where`: `{value}` is not a valid pattern: {error}"
                    ))
                })?),
            };
            return Ok(Condition { column, op, value });
        }
    }
    for (word, empty) in [
        (" notempty", false),
        (" not empty", false),
        (" empty", true),
    ] {
        if lower.trim_end().ends_with(word) {
            let column = raw.trim_end();
            let column = &column[..column.len() - word.len()];
            let column = column.trim().strip_suffix(" is").unwrap_or(column.trim());
            return Ok(Condition {
                column: table.column(unquote(column))?,
                op: if empty { Op::Empty } else { Op::NotEmpty },
                value: String::new(),
            });
        }
    }
    for (symbol, op) in [
        ("!=", Op::Ne),
        (">=", Op::Ge),
        ("<=", Op::Le),
        ("==", Op::Eq),
        ("=", Op::Eq),
        (">", Op::Gt),
        ("<", Op::Lt),
    ] {
        if let Some(position) = raw.find(symbol) {
            let column = table.column(unquote(&raw[..position]))?;
            let value = unquote(&raw[position + symbol.len()..]).to_owned();
            return Ok(Condition { column, op, value });
        }
    }
    Err(invalid(format!(
        "`where`: cannot read condition `{raw}`; use forms like `age >= 18`, `name contains ann` or `email notempty`"
    )))
}

fn compare_cells(a: &str, b: &str) -> Ordering {
    match (parse_number(a), parse_number(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a
            .trim()
            .to_lowercase()
            .cmp(&b.trim().to_lowercase())
            .then_with(|| a.cmp(b)),
    }
}

impl Condition {
    fn test(&self, row: &[String]) -> bool {
        let cell = row.get(self.column).map_or("", String::as_str);
        let lower = || cell.to_lowercase();
        let needle = || self.value.to_lowercase();
        match &self.op {
            Op::Eq => match (parse_number(cell), parse_number(&self.value)) {
                (Some(a), Some(b)) => a == b,
                _ => cell.trim() == self.value,
            },
            Op::Ne => match (parse_number(cell), parse_number(&self.value)) {
                (Some(a), Some(b)) => a != b,
                _ => cell.trim() != self.value,
            },
            Op::Gt => {
                !cell.trim().is_empty() && compare_cells(cell, &self.value) == Ordering::Greater
            }
            Op::Ge => !cell.trim().is_empty() && compare_cells(cell, &self.value) != Ordering::Less,
            Op::Lt => !cell.trim().is_empty() && compare_cells(cell, &self.value) == Ordering::Less,
            Op::Le => {
                !cell.trim().is_empty() && compare_cells(cell, &self.value) != Ordering::Greater
            }
            Op::Contains => lower().contains(&needle()),
            Op::StartsWith => lower().starts_with(&needle()),
            Op::EndsWith => lower().ends_with(&needle()),
            Op::Matches(pattern) => pattern.is_match(cell),
            Op::Empty => cell.trim().is_empty(),
            Op::NotEmpty => !cell.trim().is_empty(),
        }
    }
}

fn csv_sort_filter(args: &Args) -> Result<Output> {
    let (mut table, delimiter) = table::read(args)?;
    let conditions: Vec<Condition> = args
        .strings("where")
        .iter()
        .map(|raw| parse_condition(raw, &table))
        .collect::<Result<_>>()?;
    let any = args.bool("any");
    let before = table.rows.len();
    if !conditions.is_empty() {
        let mut lines = std::mem::take(&mut table.lines).into_iter();
        let rows = std::mem::take(&mut table.rows);
        for row in rows {
            let line = lines.next().unwrap_or(0);
            let keep = if any {
                conditions.iter().any(|condition| condition.test(&row))
            } else {
                conditions.iter().all(|condition| condition.test(&row))
            };
            if keep {
                table.rows.push(row);
                table.lines.push(line);
            }
        }
    }
    let mut keys = Vec::new();
    for raw in args.strings("sort") {
        let (name, descending) = match raw.rsplit_once(':') {
            Some((name, order)) if order.eq_ignore_ascii_case("desc") => (name.to_owned(), true),
            Some((name, order)) if order.eq_ignore_ascii_case("asc") => (name.to_owned(), false),
            _ => (raw.clone(), false),
        };
        keys.push((table.column(&name)?, descending));
    }
    if !keys.is_empty() {
        table.rows.sort_by(|a, b| {
            for (column, descending) in &keys {
                let (x, y) = (
                    a.get(*column).map_or("", String::as_str),
                    b.get(*column).map_or("", String::as_str),
                );
                let ordering = match (x.trim().is_empty(), y.trim().is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => {
                        let ordering = compare_cells(x, y);
                        if *descending {
                            ordering.reverse()
                        } else {
                            ordering
                        }
                    }
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            Ordering::Equal
        });
    }
    let limit = args.usize("limit")?;
    if limit > 0 {
        table.rows.truncate(limit);
    }
    let select = args.strings("select");
    if !select.is_empty() {
        let keep = table.columns(&select)?;
        table.select(&keep);
    }
    csv_result(
        args,
        &table,
        delimiter,
        json!({ "matched": table.rows.len(), "of": before }),
    )
}

fn csv_delimiter(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let from = table::resolve_delimiter(text, args.str("delimiter")?);
    let to = table::delimiter_byte(args.str("to")?).unwrap_or(b',');
    let table = table::parse(text, from, false)?;
    let result = table::write(None, &table.rows, to)?;
    let ext = if to == b'\t' { "tsv" } else { "csv" };
    emit(
        args,
        result,
        "data",
        ext,
        json!({ "rows": table.rows.len(), "from": table::delimiter_name(from), "to": table::delimiter_name(to) }),
    )
}

#[derive(Debug, Clone)]
struct Issue {
    line: usize,
    field: Option<usize>,
    severity: &'static str,
    message: String,
}

struct Scan {
    records: Vec<(usize, Vec<String>)>,
    issues: Vec<Issue>,
}

fn scan(text: &str, delimiter: char) -> Scan {
    let mut records = Vec::new();
    let mut issues = Vec::new();
    let mut chars = text.chars().peekable();
    let mut line = 1;
    let mut record_line = 1;
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut at_start = true;
    let mut quoted = false;
    let mut quote_line = 0;
    let mut stray_reported = false;
    let finish_record = |fields: &mut Vec<String>,
                         field: &mut String,
                         records: &mut Vec<(usize, Vec<String>)>,
                         issues: &mut Vec<Issue>,
                         record_line: usize| {
        fields.push(std::mem::take(field));
        let record = std::mem::take(fields);
        if record.len() == 1 && record[0].is_empty() {
            issues.push(Issue {
                line: record_line,
                field: None,
                severity: "warning",
                message: "blank line".to_owned(),
            });
        } else {
            records.push((record_line, record));
        }
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                    match chars.peek() {
                        None | Some('\n' | '\r') => {}
                        Some(next) if *next == delimiter => {}
                        Some(_) => issues.push(Issue {
                            line,
                            field: Some(fields.len() + 1),
                            severity: "error",
                            message: "text after the closing quote of a quoted field".to_owned(),
                        }),
                    }
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                field.push(c);
            }
            continue;
        }
        if c == delimiter {
            fields.push(std::mem::take(&mut field));
            at_start = true;
            stray_reported = false;
            continue;
        }
        if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            finish_record(
                &mut fields,
                &mut field,
                &mut records,
                &mut issues,
                record_line,
            );
            line += 1;
            record_line = line;
            at_start = true;
            stray_reported = false;
            continue;
        }
        if c == '"' {
            if at_start {
                quoted = true;
                quote_line = line;
                at_start = false;
                continue;
            }
            if !stray_reported {
                issues.push(Issue {
                    line,
                    field: Some(fields.len() + 1),
                    severity: "error",
                    message: "quote character inside an unquoted field; wrap the field in quotes and double the inner quote".to_owned(),
                });
                stray_reported = true;
            }
        }
        at_start = false;
        field.push(c);
    }
    if quoted {
        issues.push(Issue {
            line: quote_line,
            field: Some(fields.len() + 1),
            severity: "error",
            message: "quoted field is never closed; everything after this quote was swallowed"
                .to_owned(),
        });
    }
    if !field.is_empty() || !fields.is_empty() {
        finish_record(
            &mut fields,
            &mut field,
            &mut records,
            &mut issues,
            record_line,
        );
    }
    Scan { records, issues }
}

fn csv_validate(args: &Args) -> Result<Output> {
    let raw = args.str("text")?;
    let text = table::strip_bom(raw);
    let delimiter = table::resolve_delimiter(text, args.str("delimiter")?);
    let Scan {
        records,
        mut issues,
    } = scan(text, char::from(delimiter));
    let header = !args.bool("no_header");
    let expected = records.first().map_or(0, |(_, fields)| fields.len());
    if header {
        if let Some((line, names)) = records.first() {
            let mut seen = HashSet::new();
            for (index, name) in names.iter().enumerate() {
                if name.trim().is_empty() {
                    issues.push(Issue {
                        line: *line,
                        field: Some(index + 1),
                        severity: "warning",
                        message: format!("header {} is empty", index + 1),
                    });
                } else if !seen.insert(name.trim().to_lowercase()) {
                    issues.push(Issue {
                        line: *line,
                        field: Some(index + 1),
                        severity: "error",
                        message: format!("duplicate header `{}`", name.trim()),
                    });
                }
            }
        }
    }
    for (line, fields) in records.iter().skip(1) {
        if fields.len() != expected {
            issues.push(Issue {
                line: *line,
                field: None,
                severity: "error",
                message: format!(
                    "row has {}, expected {expected}",
                    plural(fields.len(), "field")
                ),
            });
        }
    }
    issues.sort_by_key(|issue| (issue.line, issue.field.unwrap_or(0)));
    let errors = issues
        .iter()
        .filter(|issue| issue.severity == "error")
        .count();
    let warnings = issues.len() - errors;
    let rows = records.len().saturating_sub(usize::from(header));
    let max = args.usize("max_issues")?;
    let mut text_out = if errors == 0 {
        format!(
            "Valid CSV: {rows} rows, {expected} columns, {} separated",
            table::delimiter_name(delimiter)
        )
    } else {
        format!(
            "Invalid CSV: {} in {} ({expected} columns expected, {} separated)",
            plural(errors, "error"),
            plural(rows, "row"),
            table::delimiter_name(delimiter)
        )
    };
    if warnings > 0 {
        let _ = write!(text_out, ", {}", plural(warnings, "warning"));
    }
    for issue in issues.iter().take(max) {
        let place = issue.field.map_or_else(
            || format!("line {}", issue.line),
            |field| format!("line {}, field {field}", issue.line),
        );
        let _ = write!(text_out, "\n{place}: {}: {}", issue.severity, issue.message);
    }
    if issues.len() > max {
        let _ = write!(text_out, "\n... {} more issues", issues.len() - max);
    }
    let listed: Vec<Value> = issues
        .iter()
        .take(max)
        .map(|issue| {
            json!({ "line": issue.line, "field": issue.field, "severity": issue.severity, "message": issue.message })
        })
        .collect();
    Ok(Output::with(
        text_out,
        json!({
            "valid": errors == 0,
            "rows": rows,
            "columns": expected,
            "delimiter": table::delimiter_name(delimiter),
            "errors": errors,
            "warnings": warnings,
            "issues": listed,
        }),
    ))
}

fn clip(cell: &str, max: usize) -> String {
    let flat = cell.replace("\r\n", "\\n").replace(['\n', '\r'], "\\n");
    if max > 0 && flat.chars().count() > max {
        let keep = max.saturating_sub(3).max(1);
        format!("{}...", flat.chars().take(keep).collect::<String>())
    } else {
        flat
    }
}

fn csv_format(args: &Args) -> Result<Output> {
    let (table, _) = table::read(args)?;
    let max = args.usize("max_width")?;
    let numeric: Vec<bool> = (0..table.headers.len())
        .map(|index| {
            let mut values = table
                .rows
                .iter()
                .filter_map(|row| row.get(index))
                .filter(|cell| !cell.trim().is_empty())
                .peekable();
            values.peek().is_some() && values.all(|cell| parse_number(cell).is_some())
        })
        .collect();
    let mut lines: Vec<Vec<String>> =
        vec![table.headers.iter().map(|cell| clip(cell, max)).collect()];
    lines.extend(
        table
            .rows
            .iter()
            .map(|row| row.iter().map(|cell| clip(cell, max)).collect()),
    );
    let result = if args.str("style")? == "markdown" {
        let widths: Vec<usize> = (0..table.headers.len())
            .map(|index| {
                lines
                    .iter()
                    .filter_map(|line| line.get(index))
                    .map(|cell| cell.replace('|', "\\|").width())
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let mut out = String::new();
        for (row, line) in lines.iter().enumerate() {
            let cells: Vec<String> = line
                .iter()
                .enumerate()
                .map(|(index, cell)| {
                    let cell = cell.replace('|', "\\|");
                    let pad = widths[index].saturating_sub(cell.width());
                    if numeric[index] && row > 0 {
                        format!("{}{cell}", " ".repeat(pad))
                    } else {
                        format!("{cell}{}", " ".repeat(pad))
                    }
                })
                .collect();
            let _ = writeln!(out, "| {} |", cells.join(" | "));
            if row == 0 {
                let rule: Vec<String> = widths
                    .iter()
                    .enumerate()
                    .map(|(index, width)| {
                        if numeric[index] {
                            format!("{}:", "-".repeat(width - 1))
                        } else {
                            "-".repeat(*width)
                        }
                    })
                    .collect();
                let _ = writeln!(out, "| {} |", rule.join(" | "));
            }
        }
        out
    } else {
        align(&lines, &numeric)
    };
    emit(
        args,
        result.trim_end().to_owned(),
        "table",
        if args.str("style")? == "markdown" {
            "md"
        } else {
            "txt"
        },
        json!({ "rows": table.rows.len(), "columns": table.headers.len() }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    const PEOPLE: &str = "name,age,city,joined\nAda,36,London,2020-01-05\nbob,17,,2021-03-01\nCy,52,Paris,2019-12-31\nAda,36,London,2020-01-05\n";

    #[test]
    fn analyzes_columns() {
        let output = run("csv-analyze", json!({ "text": PEOPLE })).unwrap();
        let age = &output.data["details"][1];
        assert_eq!(age["type"], "integer");
        assert_eq!(age["min"], 17.0);
        assert_eq!(age["max"], 52.0);
        assert_eq!(age["mean"], 35.25);
        assert_eq!(age["median"], 36.0);
        assert_eq!(age["unique"], 3);
        let city = &output.data["details"][2];
        assert_eq!(city["type"], "text");
        assert_eq!(city["empty"], 1);
        assert_eq!(output.data["details"][3]["type"], "date");
        assert_eq!(output.data["details"][3]["min"], "2019-12-31");
        assert!(
            output
                .text
                .starts_with("4 rows, 4 columns, comma separated\n\ncolumn  type")
        );
    }

    #[test]
    fn cleans() {
        let messy = " First Name ,Age,Notes\n Ada , 36 ,\n,,\nAda,36,\n";
        let output = run("csv-clean", json!({ "text": messy })).unwrap();
        assert_eq!(output.text, "first_name,age\nAda,36\n");
        assert_eq!(output.data["duplicates_removed"], 1);
        let only_trim = run("csv-clean", json!({ "text": messy, "trim": true })).unwrap();
        assert_eq!(
            only_trim.text,
            "First Name,Age,Notes\nAda,36,\n,,\nAda,36,\n"
        );
    }

    #[test]
    fn finds_duplicates() {
        let report = run("csv-duplicates", json!({ "text": PEOPLE })).unwrap();
        assert_eq!(
            report.text,
            "1 duplicate row in 1 group (of 4 rows):\nlines 2, 5: Ada, 36, London, 2020-01-05"
        );
        let removed = run(
            "csv-duplicates",
            json!({ "text": PEOPLE, "action": "remove", "columns": ["name"], "ignore_case": true }),
        )
        .unwrap();
        assert_eq!(removed.data["removed"], 1);
        assert_eq!(removed.text.lines().count(), 4);
        let bad = run(
            "csv-duplicates",
            json!({ "text": PEOPLE, "columns": ["nope"] }),
        )
        .unwrap_err();
        assert_eq!(
            bad.to_string(),
            "no column named `nope`; columns are: `name`, `age`, `city`, `joined`"
        );
    }

    #[test]
    fn handles_missing() {
        let data = "a,b\n1,x\nNA,\n3,x\n";
        let report = run("csv-missing", json!({ "text": data })).unwrap();
        assert_eq!(
            report.text,
            "1 of 3 rows has missing values\n\na: 1 missing (33.3%) on line 3\nb: 1 missing (33.3%) on line 3"
        );
        let mean = run(
            "csv-missing",
            json!({ "text": data, "action": "fill", "fill": "mean", "columns": ["a"] }),
        )
        .unwrap();
        assert_eq!(mean.text, "a,b\n1,x\n2,\n3,x\n");
        let mode = run(
            "csv-missing",
            json!({ "text": data, "action": "fill", "fill": "mode" }),
        )
        .unwrap();
        assert_eq!(mode.text, "a,b\n1,x\n1,x\n3,x\n");
        let dropped = run("csv-missing", json!({ "text": data, "action": "drop" })).unwrap();
        assert_eq!(dropped.text, "a,b\n1,x\n3,x\n");
        let not_numeric = run(
            "csv-missing",
            json!({ "text": data, "action": "fill", "fill": "mean" }),
        )
        .unwrap_err();
        assert!(
            not_numeric
                .to_string()
                .contains("column `b` is not numeric")
        );
    }

    #[test]
    fn splits_and_merges() {
        let data = "id,name\n1,\"Smith, John\"\n2,Solo\n";
        let split = run(
            "csv-split-column",
            json!({ "text": data, "column": "name", "into": ["last", "first"] }),
        )
        .unwrap();
        assert_eq!(split.text, "id,last,first\n1,Smith,John\n2,Solo,\n");
        let auto = run(
            "csv-split-column",
            json!({ "text": data, "column": "name", "keep": true }),
        )
        .unwrap();
        assert_eq!(
            auto.text,
            "id,name,name_1,name_2\n1,\"Smith, John\",Smith,John\n2,Solo,Solo,\n"
        );
        let merged = run("csv-merge-columns", json!({ "text": split.text, "columns": ["first", "last"], "name": "full", "skip_empty": true })).unwrap();
        assert_eq!(merged.text, "id,full\n1,John Smith\n2,Solo\n");
    }

    #[test]
    fn sorts_and_filters() {
        let output = run(
            "csv-sort-filter",
            json!({ "text": PEOPLE, "where": ["age >= 18", "city notempty"], "sort": ["age:desc", "name"], "select": ["name", "age"] }),
        )
        .unwrap();
        assert_eq!(output.text, "name,age\nCy,52\nAda,36\nAda,36\n");
        let any = run(
            "csv-sort-filter",
            json!({ "text": PEOPLE, "where": ["name contains B", "city = Paris"], "any": true, "sort": ["name"] }),
        )
        .unwrap();
        assert_eq!(
            any.text,
            "name,age,city,joined\nbob,17,,2021-03-01\nCy,52,Paris,2019-12-31\n"
        );
        let bad = run(
            "csv-sort-filter",
            json!({ "text": PEOPLE, "where": ["age about 3"] }),
        )
        .unwrap_err();
        assert!(bad.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn converts_delimiters() {
        let tsv = run(
            "csv-delimiter",
            json!({ "text": "a,b\n\"x\ty\",\"q,\"\"r\"\"\"\n", "to": "tab" }),
        )
        .unwrap();
        assert_eq!(tsv.text, "a\tb\n\"x\ty\"\t\"q,\"\"r\"\"\"\n");
        let back = run(
            "csv-delimiter",
            json!({ "text": tsv.text, "delimiter": "tab" }),
        )
        .unwrap();
        assert_eq!(back.text, "a,b\nx\ty,\"q,\"\"r\"\"\"\n");
    }

    #[test]
    fn validates_with_line_numbers() {
        let data = "id,name,id\n1,\"multi\nline\",x\n2,bad\"quote,y\n3,\"closed\"extra,z\n\n4,short\n5,\"never closed,z\n";
        let output = run("csv-validate", json!({ "text": data })).unwrap();
        assert_eq!(output.data["valid"], false);
        let issues: Vec<(u64, String)> = output.data["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|issue| {
                (
                    issue["line"].as_u64().unwrap(),
                    issue["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(issues[0], (1, "duplicate header `id`".to_owned()));
        assert_eq!(issues[1].0, 4);
        assert!(issues[1].1.starts_with("quote character inside"));
        assert_eq!(
            issues[2],
            (
                5,
                "text after the closing quote of a quoted field".to_owned()
            )
        );
        assert_eq!(issues[3], (6, "blank line".to_owned()));
        assert_eq!(issues[4], (7, "row has 2 fields, expected 3".to_owned()));
        assert_eq!(issues[5], (8, "row has 2 fields, expected 3".to_owned()));
        assert_eq!(issues[6].0, 8);
        assert!(issues[6].1.starts_with("quoted field is never closed"));
        assert_eq!(issues.len(), 7);
        let good = run("csv-validate", json!({ "text": "a;b\n1;2\n" })).unwrap();
        assert_eq!(
            good.text,
            "Valid CSV: 1 rows, 2 columns, semicolon separated"
        );
    }

    #[test]
    fn formats_tables() {
        let data = "item,qty\napple,3\n\"pipe|fruit\",12\n";
        let table = run("csv-format", json!({ "text": data })).unwrap();
        assert_eq!(
            table.text,
            "item        qty\n----------  ---\napple         3\npipe|fruit   12"
        );
        let markdown = run("csv-format", json!({ "text": data, "style": "markdown" })).unwrap();
        assert_eq!(
            markdown.text,
            "| item        | qty |\n| ----------- | --: |\n| apple       |   3 |\n| pipe\\|fruit |  12 |"
        );
    }

    fn text_of(name: &str, args: Value) -> String {
        run(name, args).unwrap().text
    }

    #[test]
    fn pluralizes_messages() {
        assert_eq!(
            text_of("csv-validate", json!({ "text": "a,b\n1\n" })),
            "Invalid CSV: 1 error in 1 row (2 columns expected, comma separated)\nline 2: error: row has 1 field, expected 2"
        );
        assert_eq!(
            text_of("csv-duplicates", json!({ "text": "a\n1\n2\n" })),
            "No duplicates among 2 rows"
        );
        assert_eq!(
            text_of("csv-duplicates", json!({ "text": "a\n1\n" })),
            "No duplicates among 1 row"
        );
        assert_eq!(
            text_of("csv-missing", json!({ "text": "a,b\n1,2\n" })),
            "No missing values in 1 row"
        );
    }

    #[test]
    fn validates_crlf_bom_and_quotes() {
        assert_eq!(
            text_of(
                "csv-validate",
                json!({ "text": "\u{feff}a,b\r\n1,2\r\n\"x\r\ny\",3\r\n" })
            ),
            "Valid CSV: 2 rows, 2 columns, comma separated"
        );
        let unclosed = run("csv-validate", json!({ "text": "a,b\n\"1,2\n3,4\n" })).unwrap();
        assert!(
            unclosed.text.starts_with("Invalid CSV"),
            "{}",
            unclosed.text
        );
        assert!(unclosed.data["errors"].as_u64().unwrap() >= 1);
    }

    #[test]
    fn formats_wide_characters_by_display_width() {
        assert_eq!(
            text_of("csv-format", json!({ "text": "名前,v\n太郎,1\nab,22\n" })),
            "名前  v\n----  --\n太郎   1\nab    22"
        );
        assert_eq!(
            text_of(
                "csv-format",
                json!({ "text": "名前,v\n太郎,1\n", "style": "markdown" })
            ),
            "| 名前 | v   |\n| ---- | --: |\n| 太郎 |   1 |"
        );
        assert_eq!(
            text_of(
                "csv-format",
                json!({ "text": "id,note\n1,a very long note indeed\n", "max_width": 8 })
            ),
            "id  note\n--  --------\n 1  a ver..."
        );
    }

    #[test]
    fn sorts_numbers_naturally_and_filters_unicode() {
        assert_eq!(
            text_of(
                "csv-sort-filter",
                json!({ "text": "v\n10\n9\n-2\n1.5\n", "sort": ["v"] })
            ),
            "v\n-2\n1.5\n9\n10\n"
        );
        assert_eq!(
            text_of(
                "csv-sort-filter",
                json!({ "text": "city\nZürich\nzug\nÅre\n", "where": ["city startswith z"] })
            ),
            "city\nZürich\nzug\n"
        );
        let bad = run(
            "csv-sort-filter",
            json!({ "text": "a\n1\n", "where": ["missing > 3"] }),
        )
        .unwrap_err();
        assert!(bad.downcast_ref::<crate::spec::Invalid>().is_some());
        assert!(
            bad.to_string().starts_with("no column named `missing`"),
            "{bad}"
        );
    }

    #[test]
    fn converts_delimiters_with_quoting() {
        assert_eq!(
            text_of(
                "csv-delimiter",
                json!({ "text": "a;b\n\"x;y\";\"q\"\"t\"\n", "delimiter": "semicolon", "to": "pipe" })
            ),
            "a|b\nx;y|\"q\"\"t\"\n"
        );
        assert_eq!(
            text_of("tsv-to-csv", json!({ "text": "a\tb\n1\t\"x,y\"\n" })),
            "a,b\n1,\"x,y\"\n"
        );
    }

    #[test]
    fn split_and_merge_edge_cases() {
        assert_eq!(
            text_of(
                "csv-split-column",
                json!({ "text": "p\na-b-c\nx\n", "column": "p", "separator": "-", "into": ["one", "rest"] })
            ),
            "one,rest\na,b-c\nx,\n"
        );
        assert_eq!(
            text_of(
                "csv-merge-columns",
                json!({ "text": "a,b,c\n1,,3\n", "columns": ["a", "b", "c"], "separator": "-" })
            ),
            "a_b_c\n1--3\n"
        );
    }
}
