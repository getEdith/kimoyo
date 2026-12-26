use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use calamine::{Data, Reader, Sheets, open_workbook_auto};
use serde_json::{Value, json};

use super::convert::typed_cell;
use super::table::{self, format_number};
use super::{invalid, unsupported};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, out, short};
use crate::{aliases, examples, params};

pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "xlsx-to-csv",
            Category::Data,
            "Convert Excel and OpenDocument spreadsheets (.xlsx, .xlsm, .xlsb, .xls, .ods) to CSV, TSV or JSON, one file per sheet",
            params![
                file("input", "The spreadsheet").pos(),
                short("sheet", "Sheet name or 1-based number; all sheets when omitted").len(1, 200).optional(),
                choice("to", "Output format", &["csv", "tsv", "json"]).default("csv"),
                flag("list_sheets", "Only list the sheets and their sizes"),
                out("Output file for one sheet, or a folder for several"),
            ],
            xlsx_to_csv,
        )
        .examples(examples![
            example("Every sheet to CSV", r##"{"input":"{xlsx}","output":"{out}"}"##).expect("Wrote "),
            example("List the sheets", r##"{"input":"{xlsx}","list_sheets":true}"##).expect("Prices"),
            example("One sheet as JSON", r##"{"input":"{xlsx}","sheet":"1","to":"json","output":"{out}/prices.json"}"##).expect("Wrote "),
        ])
        .writes()
        .aliases(aliases![
            alias("excel-to-csv", "Convert Excel sheets to CSV"),
            alias("ods-to-csv", "Convert OpenDocument sheets to CSV"),
            alias("xlsx-to-json", "Convert Excel sheets to JSON").preset(&[("to", "json")]),
            alias("excel-to-json", "Convert Excel sheets to JSON").preset(&[("to", "json")]),
        ]),
    ]
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => text.clone(),
        Data::Int(number) => number.to_string(),
        Data::Float(number) => {
            if number.fract() == 0.0 && number.abs() < 1e15 {
                format!("{number:.0}")
            } else {
                let text = number.to_string();
                if text.contains('e') {
                    format_number(*number)
                } else {
                    text
                }
            }
        }
        Data::Bool(flag) => flag.to_string(),
        Data::DateTime(datetime) => {
            let (year, month, day, hour, minute, second, milli) = datetime.to_ymd_hms_milli();
            if datetime.is_duration() {
                let total = datetime.as_f64() * 86_400.0;
                let hours = (total / 3600.0).floor();
                let minutes = ((total - hours * 3600.0) / 60.0).floor();
                let seconds = (total - hours * 3600.0 - minutes * 60.0).round();
                format!("{hours:.0}:{minutes:02.0}:{seconds:02.0}")
            } else if datetime.as_f64().fract() == 0.0 {
                format!("{year:04}-{month:02}-{day:02}")
            } else if datetime.as_f64() < 1.0 {
                format!("{hour:02}:{minute:02}:{second:02}")
            } else if milli > 0 {
                format!(
                    "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}"
                )
            } else {
                format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
            }
        }
        Data::Error(error) => format!("#{error:?}"),
    }
}

fn sheet_slug(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() {
        "sheet".to_owned()
    } else {
        slug
    }
}

fn rows_of(range: &calamine::Range<Data>) -> Vec<Vec<String>> {
    trimmed(
        range
            .rows()
            .map(|row| row.iter().map(cell_text).collect())
            .collect(),
    )
}

fn trimmed(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    for row in &mut rows {
        while row.last().is_some_and(String::is_empty) {
            drop(row.pop());
        }
    }
    while rows.last().is_some_and(Vec::is_empty) {
        drop(rows.pop());
    }
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    for row in &mut rows {
        row.resize(width, String::new());
    }
    rows
}

fn render(rows: &[Vec<String>], to: &str) -> Result<String> {
    match to {
        "json" => {
            let Some((header, body)) = rows.split_first() else {
                return Ok("[]".to_owned());
            };
            let objects: Vec<Value> = body
                .iter()
                .map(|row| {
                    Value::Object(
                        header
                            .iter()
                            .enumerate()
                            .map(|(index, name)| {
                                let key = if name.is_empty() {
                                    format!("column_{}", index + 1)
                                } else {
                                    name.clone()
                                };
                                (key, typed_cell(row.get(index).map_or("", String::as_str)))
                            })
                            .collect(),
                    )
                })
                .collect();
            Ok(serde_json::to_string_pretty(&objects)?)
        }
        "tsv" => table::write(None, rows, b'\t'),
        _ => table::write(None, rows, b','),
    }
}

fn open(path: &Path) -> Result<Sheets<BufReader<File>>> {
    open_workbook_auto(path).map_err(|error| {
        unsupported(format!(
            "{} could not be read as a spreadsheet: {error}",
            path.display()
        ))
    })
}

fn read_sheet(workbook: &mut Sheets<BufReader<File>>, name: String) -> Result<Sheet> {
    let range = workbook
        .worksheet_range(&name)
        .map_err(|error| unsupported(format!("sheet `{name}` could not be read: {error}")))?;
    Ok(Sheet {
        rows: rows_of(&range),
        name,
    })
}

pub fn read_sheets(path: &Path) -> Result<Vec<Sheet>> {
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(extension.as_str(), "csv" | "tsv") {
        let mut workbook = open(path)?;
        return workbook
            .sheet_names()
            .into_iter()
            .map(|name| read_sheet(&mut workbook, name))
            .collect();
    }
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| unsupported(format!("{} is not UTF-8 text", path.display())))?;
    let delimiter = if extension == "tsv" {
        b'\t'
    } else {
        table::detect(&text)
    };
    Ok(vec![Sheet {
        name: path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default(),
        rows: trimmed(table::parse(&text, delimiter, false)?.rows),
    }])
}

fn xlsx_to_csv(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut workbook = open(&input)?;
    let names = workbook.sheet_names();
    if names.is_empty() {
        return Err(unsupported(format!("{} has no sheets", input.display())));
    }
    let selected: Vec<String> = match args.opt_str("sheet") {
        Some(wanted) => {
            let found = names
                .iter()
                .find(|name| *name == wanted)
                .or_else(|| names.iter().find(|name| name.eq_ignore_ascii_case(wanted)))
                .or_else(|| {
                    wanted
                        .parse::<usize>()
                        .ok()
                        .and_then(|number| number.checked_sub(1))
                        .and_then(|index| names.get(index))
                })
                .ok_or_else(|| {
                    invalid(format!(
                        "no sheet `{wanted}`; sheets are: {}",
                        names
                            .iter()
                            .map(|name| format!("`{name}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                })?;
            vec![found.clone()]
        }
        None => names.clone(),
    };
    let sheets: Vec<Sheet> = selected
        .into_iter()
        .map(|name| read_sheet(&mut workbook, name))
        .collect::<Result<_>>()?;
    if args.bool("list_sheets") {
        let lines: Vec<String> = sheets
            .iter()
            .map(|Sheet { name, rows }| {
                format!(
                    "{name}: {} rows, {} columns",
                    rows.len(),
                    rows.first().map_or(0, Vec::len)
                )
            })
            .collect();
        let data: Vec<Value> = sheets
            .iter()
            .map(|Sheet { name, rows }| json!({ "name": name, "rows": rows.len(), "columns": rows.first().map_or(0, Vec::len) }))
            .collect();
        return Ok(Output::with(lines.join("\n"), json!({ "sheets": data })));
    }
    let to = args.str("to")?;
    let many = sheets.len() > 1;
    if many {
        if let Some(folder) = args.opt_path("output") {
            fs::create_dir_all(&folder)
                .with_context(|| format!("failed to create {}", folder.display()))?;
        }
    }
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut facts = Vec::new();
    for Sheet { name, rows } in &sheets {
        let suffix = if many {
            sheet_slug(name)
        } else {
            String::new()
        };
        let path = output::target(args, Some(&input), "sheet", &suffix, to);
        output::write(&path, render(rows, to)?.as_bytes())?;
        facts.push(json!({ "sheet": name, "rows": rows.len(), "columns": rows.first().map_or(0, Vec::len) }));
        paths.push(path);
    }
    Ok(Output::written(&paths, json!({ "sheets": facts })))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, body) in entries {
            let offset = out.len() as u32;
            let crc = crc32(body.as_bytes());
            let size = body.len() as u32;
            let header = |signature: u32, central: bool| {
                let mut h = Vec::new();
                h.extend_from_slice(&signature.to_le_bytes());
                if central {
                    h.extend_from_slice(&20u16.to_le_bytes());
                }
                h.extend_from_slice(&20u16.to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                h.extend_from_slice(&0x21u16.to_le_bytes());
                h.extend_from_slice(&crc.to_le_bytes());
                h.extend_from_slice(&size.to_le_bytes());
                h.extend_from_slice(&size.to_le_bytes());
                h.extend_from_slice(&(name.len() as u16).to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                if central {
                    h.extend_from_slice(&0u16.to_le_bytes());
                    h.extend_from_slice(&0u16.to_le_bytes());
                    h.extend_from_slice(&0u16.to_le_bytes());
                    h.extend_from_slice(&0u32.to_le_bytes());
                    h.extend_from_slice(&offset.to_le_bytes());
                }
                h.extend_from_slice(name.as_bytes());
                h
            };
            out.extend(header(0x0403_4b50, false));
            out.extend_from_slice(body.as_bytes());
            central.extend(header(0x0201_4b50, true));
        }
        let start = out.len() as u32;
        let length = central.len() as u32;
        out.extend(central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    pub fn sample_xlsx() -> Vec<u8> {
        let sheet = |rows: &str| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows}</sheetData></worksheet>"
            )
        };
        let first = sheet(
            "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\" t=\"s\"><v>2</v></c><c r=\"B2\"><v>3.5</v></c></row><row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>Zoë, \"Z\"</t></is></c><c r=\"B3\"><v>12</v></c></row>",
        );
        let second = sheet("<row r=\"1\"><c r=\"A1\" t=\"b\"><v>1</v></c></row>");
        zip(&[
            (
                "[Content_Types].xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/worksheets/sheet2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/></Types>",
            ),
            (
                "_rels/.rels",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>",
            ),
            (
                "xl/workbook.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Prices\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Flags &amp; More\" sheetId=\"2\" r:id=\"rId2\"/></sheets></workbook>",
            ),
            (
                "xl/_rels/workbook.xml.rels",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet2.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>",
            ),
            (
                "xl/sharedStrings.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"3\" uniqueCount=\"3\"><si><t>item</t></si><si><t>price</t></si><si><t>apple</t></si></sst>",
            ),
            ("xl/worksheets/sheet1.xml", first.as_str()),
            ("xl/worksheets/sheet2.xml", second.as_str()),
        ])
    }

    fn run(args: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn converts_sheets() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book.xlsx");
        fs::write(&book, sample_xlsx()).unwrap();
        let listed = run(json!({ "input": book.to_string_lossy(), "list_sheets": true })).unwrap();
        assert_eq!(
            listed.text,
            "Prices: 3 rows, 2 columns\nFlags & More: 1 rows, 1 columns"
        );
        let one = run(json!({ "input": book.to_string_lossy(), "sheet": "prices" })).unwrap();
        assert_eq!(one.files, vec![dir.path().join("book.csv")]);
        assert_eq!(
            fs::read_to_string(dir.path().join("book.csv")).unwrap(),
            "item,price\napple,3.5\n\"Zoë, \"\"Z\"\"\",12\n"
        );
        let all = run(json!({ "input": book.to_string_lossy(), "to": "json", "output": dir.path().join("out").to_string_lossy() })).unwrap();
        assert_eq!(all.files.len(), 2);
        assert_eq!(
            fs::read_to_string(dir.path().join("out/book-Prices.json")).unwrap(),
            "[\n  {\n    \"item\": \"apple\",\n    \"price\": 3.5\n  },\n  {\n    \"item\": \"Zoë, \\\"Z\\\"\",\n    \"price\": 12\n  }\n]"
        );
        assert!(dir.path().join("out/book-Flags---More.json").exists());
        let missing = run(json!({ "input": book.to_string_lossy(), "sheet": "Nope" })).unwrap_err();
        assert_eq!(
            missing.to_string(),
            "no sheet `Nope`; sheets are: `Prices`, `Flags & More`"
        );
        let not_sheet = dir.path().join("x.xlsx");
        fs::write(&not_sheet, "hello").unwrap();
        assert!(
            run(json!({ "input": not_sheet.to_string_lossy() }))
                .unwrap_err()
                .downcast_ref::<crate::spec::Unsupported>()
                .is_some()
        );
    }
}
