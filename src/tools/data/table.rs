use anyhow::{Context, Result};

use super::invalid;
use crate::spec::Args;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub lines: Vec<u64>,
}

pub fn delimiter_byte(name: &str) -> Option<u8> {
    match name {
        "comma" => Some(b','),
        "tab" => Some(b'\t'),
        "semicolon" => Some(b';'),
        "pipe" => Some(b'|'),
        _ => None,
    }
}

pub fn delimiter_name(byte: u8) -> &'static str {
    match byte {
        b'\t' => "tab",
        b';' => "semicolon",
        b'|' => "pipe",
        _ => "comma",
    }
}

fn counts_outside_quotes(line: &str, candidates: &[u8]) -> Vec<usize> {
    let mut counts = vec![0; candidates.len()];
    let mut quoted = false;
    for byte in line.bytes() {
        if byte == b'"' {
            quoted = !quoted;
        } else if !quoted {
            if let Some(index) = candidates.iter().position(|c| *c == byte) {
                counts[index] += 1;
            }
        }
    }
    counts
}

pub fn detect(text: &str) -> u8 {
    const CANDIDATES: [u8; 4] = *b",\t;|";
    let sample: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(20)
        .collect();
    let mut best = (b',', 0usize, 0usize);
    for (index, candidate) in CANDIDATES.iter().enumerate() {
        let counts: Vec<usize> = sample
            .iter()
            .map(|line| counts_outside_quotes(line, &CANDIDATES)[index])
            .collect();
        let first = counts.first().copied().unwrap_or(0);
        if first == 0 {
            continue;
        }
        let consistent = counts.iter().filter(|count| **count == first).count();
        if consistent > best.1 || (consistent == best.1 && first > best.2) {
            best = (*candidate, consistent, first);
        }
    }
    best.0
}

pub fn resolve_delimiter(text: &str, name: &str) -> u8 {
    delimiter_byte(name).unwrap_or_else(|| detect(text))
}

pub fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn parse(text: &str, delimiter: u8, header: bool) -> Result<Table> {
    let text = strip_bom(text);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut table = Table::default();
    let mut width = 0;
    let mut first = true;
    let mut record = csv::StringRecord::new();
    loop {
        let more = reader
            .read_record(&mut record)
            .map_err(|error| invalid(format!("CSV could not be read: {error}")))?;
        if !more {
            break;
        }
        let cells: Vec<String> = record.iter().map(str::to_owned).collect();
        width = width.max(cells.len());
        if first && header {
            table.headers = cells;
        } else {
            table
                .lines
                .push(record.position().map_or(0, csv::Position::line));
            table.rows.push(cells);
        }
        first = false;
    }
    if !header || table.headers.len() < width {
        let start = table.headers.len();
        for index in start..width {
            table.headers.push(format!("column_{}", index + 1));
        }
    }
    let width = table.headers.len();
    for row in &mut table.rows {
        row.resize(width, String::new());
    }
    Ok(table)
}

fn reader(text: &str, delimiter: u8) -> csv::Reader<&[u8]> {
    csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(strip_bom(text).as_bytes())
}

pub struct Shape {
    pub headers: Vec<String>,
    pub rows: usize,
}

pub fn shape(text: &str, delimiter: u8, header: bool) -> Result<Shape> {
    let mut reader = reader(text, delimiter);
    let mut record = csv::ByteRecord::new();
    let mut headers = Vec::new();
    let mut width = 0;
    let mut rows = 0;
    let mut first = true;
    while reader
        .read_byte_record(&mut record)
        .map_err(|error| invalid(format!("CSV could not be read: {error}")))?
    {
        width = width.max(record.len());
        if first && header {
            headers = record
                .iter()
                .map(|cell| String::from_utf8_lossy(cell).into_owned())
                .collect();
        } else {
            rows += 1;
        }
        first = false;
    }
    for index in headers.len()..width {
        headers.push(format!("column_{}", index + 1));
    }
    if headers.is_empty() {
        return Err(invalid("the CSV has no columns"));
    }
    Ok(Shape { headers, rows })
}

pub fn each_row(
    text: &str,
    delimiter: u8,
    header: bool,
    mut visit: impl FnMut(&csv::StringRecord) -> Result<()>,
) -> Result<()> {
    let mut reader = reader(text, delimiter);
    let mut record = csv::StringRecord::new();
    let mut first = header;
    while reader
        .read_record(&mut record)
        .map_err(|error| invalid(format!("CSV could not be read: {error}")))?
    {
        if first {
            first = false;
            continue;
        }
        visit(&record)?;
    }
    Ok(())
}

pub fn read(args: &Args) -> Result<(Table, u8)> {
    let text = args.str("text")?;
    let delimiter = resolve_delimiter(text, args.opt_str("delimiter").unwrap_or("auto"));
    let table = parse(text, delimiter, !args.bool("no_header"))?;
    if table.headers.is_empty() {
        return Err(invalid("the CSV has no columns"));
    }
    Ok((table, delimiter))
}

pub fn write(headers: Option<&[String]>, rows: &[Vec<String>], delimiter: u8) -> Result<String> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_writer(Vec::new());
    if let Some(headers) = headers {
        writer
            .write_record(headers)
            .context("failed to write CSV")?;
    }
    for row in rows {
        writer.write_record(row).context("failed to write CSV")?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| anyhow::anyhow!("failed to finish CSV: {error}"))?;
    String::from_utf8(bytes).context("CSV output was not UTF-8")
}

impl Table {
    pub fn to_csv(&self, delimiter: u8) -> Result<String> {
        write(Some(&self.headers), &self.rows, delimiter)
    }

    pub fn column(&self, name: &str) -> Result<usize> {
        if let Some(index) = self.headers.iter().position(|header| header == name) {
            return Ok(index);
        }
        let trimmed = name.trim();
        if let Some(index) = self
            .headers
            .iter()
            .position(|header| header.trim().eq_ignore_ascii_case(trimmed))
        {
            return Ok(index);
        }
        if let Some(number) = trimmed
            .strip_prefix('#')
            .and_then(|digits| digits.parse::<usize>().ok())
        {
            if number >= 1 && number <= self.headers.len() {
                return Ok(number - 1);
            }
        }
        Err(invalid(format!(
            "no column named `{name}`; columns are: {}",
            self.headers
                .iter()
                .map(|header| format!("`{header}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )))
    }

    pub fn columns(&self, names: &[String]) -> Result<Vec<usize>> {
        names.iter().map(|name| self.column(name)).collect()
    }

    pub fn line(&self, row: usize) -> u64 {
        self.lines.get(row).copied().unwrap_or(0)
    }

    pub fn select(&mut self, keep: &[usize]) {
        self.headers = keep
            .iter()
            .filter_map(|index| self.headers.get(*index).cloned())
            .collect();
        for row in &mut self.rows {
            *row = keep
                .iter()
                .filter_map(|index| row.get(*index).cloned())
                .collect();
        }
    }
}

pub fn parse_number(cell: &str) -> Option<f64> {
    let trimmed = cell.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cleaned: String = trimmed.chars().filter(|c| *c != '_').collect();
    let value: f64 = cleaned.parse().ok()?;
    if value.is_finite()
        && cleaned
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
    {
        Some(value)
    } else {
        None
    }
}

pub fn is_integer(cell: &str) -> bool {
    let trimmed = cell.trim();
    let digits = trimmed.strip_prefix(['-', '+']).unwrap_or(trimmed);
    !digits.is_empty() && digits.len() <= 18 && digits.chars().all(|c| c.is_ascii_digit())
}

pub fn is_bool(cell: &str) -> bool {
    matches!(
        cell.trim().to_ascii_lowercase().as_str(),
        "true" | "false" | "yes" | "no"
    )
}

pub fn is_date(cell: &str) -> bool {
    let bytes = cell.trim().as_bytes();
    if bytes.len() < 10 {
        return false;
    }
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    let base = digits(0..4)
        && bytes[4] == b'-'
        && digits(5..7)
        && bytes[7] == b'-'
        && digits(8..10)
        && (1..=12).contains(&((bytes[5] - b'0') * 10 + bytes[6] - b'0'))
        && (1..=31).contains(&((bytes[8] - b'0') * 10 + bytes[9] - b'0'));
    base && (bytes.len() == 10 || matches!(bytes[10], b'T' | b' '))
}

pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{value:.0}");
    }
    if value.abs() >= 1e15 || value.abs() < 1e-6 {
        return format!("{value:e}");
    }
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_delimiters() {
        assert_eq!(detect("a,b\n1,2"), b',');
        assert_eq!(detect("a;b;c\n1;2,5;3"), b';');
        assert_eq!(detect("a\tb\n1\t2"), b'\t');
        assert_eq!(detect("\"x,y\"|b\n1|2"), b'|');
    }

    #[test]
    fn parses_ragged_and_quoted() {
        let table = parse("a,b\n\"1,5\",\"say \"\"hi\"\"\"\n3\n4,5,6\n", b',', true).unwrap();
        assert_eq!(table.headers, vec!["a", "b", "column_3"]);
        assert_eq!(table.rows[0], vec!["1,5", "say \"hi\"", ""]);
        assert_eq!(table.rows[1], vec!["3", "", ""]);
        assert_eq!(table.lines, vec![2, 3, 4]);
        assert_eq!(
            table.to_csv(b',').unwrap(),
            "a,b,column_3\n\"1,5\",\"say \"\"hi\"\"\",\n3,,\n4,5,6\n"
        );
    }

    #[test]
    fn finds_columns() {
        let table = parse("Name,Age\n", b',', true).unwrap();
        assert_eq!(table.column("age").unwrap(), 1);
        assert_eq!(table.column("#1").unwrap(), 0);
        assert!(table.column("nope").is_err());
    }

    #[test]
    fn recognizes_values() {
        assert_eq!(parse_number(" 3.5 "), Some(3.5));
        assert_eq!(parse_number("1e3"), Some(1000.0));
        assert_eq!(parse_number("inf"), None);
        assert_eq!(parse_number("12abc"), None);
        assert!(is_integer("-42"));
        assert!(!is_integer("4.2"));
        assert!(is_date("2024-02-29"));
        assert!(is_date("2024-02-29T10:00:00Z"));
        assert!(!is_date("2024-13-01"));
        assert_eq!(format_number(2.0), "2");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(1.0 / 3.0), "0.333333");
        assert_eq!(format_number(1e308), "1e308");
        assert_eq!(format_number(-1.5e20), "-1.5e20");
        assert_eq!(format_number(1.5e-7), "1.5e-7");
        assert_eq!(format_number(0.000001), "0.000001");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(f64::INFINITY), "inf");
    }
}
