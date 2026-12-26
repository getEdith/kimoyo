use std::ops::Range;

use anyhow::{Context, Result};
use regex::Regex;
use serde_json::json;

use super::common::{invalid, paper_size, save};
use super::draw::Rgb;
use super::flow::{Flow, Line, Setup, Span};
use super::font::Face3;
use crate::output::{self, Output};
use crate::spec::Args;
use crate::tools::data::sheet::{Sheet, read_sheets};

const FONT_SIZE: f32 = 9.0;
const MIN_FONT_SIZE: f32 = 6.0;
const TITLE_SIZE: f32 = 12.0;
const TITLE_HEIGHT: f64 = 20.0;
const PADDING: f64 = 4.0;
const MIN_COLUMN: f64 = 28.0;
const MAX_COLUMN: f64 = 220.0;
const MEASURED_ROWS: usize = 400;
const ROUNDING: f64 = 0.01;
const BORDER_WIDTH: f64 = 0.4;
const TEXT: Rgb = [0.0; 3];
const BORDER: Rgb = [0.72; 3];
const HEADER_FILL: Rgb = [0.92; 3];
const NUMERIC: &str = r"^[-+(]?[$€£¥]?\s?-?[\d,]*\.?\d+([Ee][+-]?\d+)?\s?%?\)?$";

struct Printer {
    flow: Flow,
    numeric: Regex,
    paper: (f64, f64),
    margin_x: f64,
    margin_y: f64,
    header_row: bool,
    show_titles: bool,
}

struct Row {
    cells: Vec<Vec<Line>>,
    height: f64,
    bold: bool,
}

struct Grid {
    widths: Vec<f64>,
    size: f32,
}

fn column_groups(widths: &[f64], available: f64) -> Vec<Range<usize>> {
    let total: f64 = widths.iter().sum();
    let mut groups = Vec::new();
    let mut start = 0;
    if total > available / 0.7 {
        let mut width = 0.0;
        for (index, column) in widths.iter().enumerate() {
            if index > start && width + column > available / 0.85 {
                groups.push(start..index);
                start = index;
                width = 0.0;
            }
            width += column;
        }
    }
    groups.push(start..widths.len());
    groups
}

fn fit(widths: &[f64], available: f64) -> Grid {
    let total: f64 = widths.iter().sum();
    if total <= available {
        return Grid {
            widths: widths.to_vec(),
            size: FONT_SIZE,
        };
    }
    let scale = available / total;
    Grid {
        widths: widths.iter().map(|width| width * scale).collect(),
        size: (FONT_SIZE * (scale as f32 * 1.15).min(1.0)).max(MIN_FONT_SIZE),
    }
}

fn face(bold: bool) -> Face3 {
    if bold { Face3::Bold } else { Face3::Regular }
}

impl Printer {
    fn wrap(&self, value: &str, bold: bool, size: f32, width: f64) -> Vec<Line> {
        let span = Span {
            bold,
            ..Span::plain(value)
        };
        self.flow.wrap(&[span], size, TEXT, width)
    }

    fn wrap_within(&self, value: &str, bold: bool, size: f32, width: f64, limit: f64) -> Vec<Line> {
        let mut lines = self.wrap(value, bold, size, width);
        let font = self.flow.fonts.get(face(bold));
        let visible = ((limit / f64::from(font.line_height(size))) as usize).max(1);
        if lines.len() <= visible {
            return lines;
        }
        lines.truncate(visible);
        if let Some(last) = lines.pop() {
            let mut text = last
                .words
                .iter()
                .map(|(word, _)| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            while !text.is_empty() && f64::from(font.width(&format!("{text}…"), size)) > width {
                text.pop();
            }
            lines.extend(
                self.wrap(&format!("{text}…"), bold, size, width)
                    .into_iter()
                    .take(1),
            );
        }
        lines
    }

    fn natural_widths(&self, rows: &[Vec<String>]) -> Vec<f64> {
        let mut widths = vec![MIN_COLUMN; rows.iter().map(Vec::len).max().unwrap_or(0)];
        for (index, row) in rows.iter().take(MEASURED_ROWS).enumerate() {
            for (width, value) in widths.iter_mut().zip(row) {
                let measured = self
                    .wrap(value, index == 0, FONT_SIZE, f64::INFINITY)
                    .iter()
                    .map(|line| line.width)
                    .fold(0.0, f64::max);
                *width = width.max(measured + 2.0 * PADDING).min(MAX_COLUMN);
            }
        }
        widths
    }

    fn lay_out(&self, row: &[String], grid: &Grid, bold: bool, limit: f64) -> Row {
        let cells: Vec<Vec<Line>> = row
            .iter()
            .zip(&grid.widths)
            .map(|(value, width)| {
                let room = width - 2.0 * PADDING + ROUNDING;
                self.wrap_within(value, bold, grid.size, room, limit)
            })
            .collect();
        let lines = cells.iter().map(Vec::len).max().unwrap_or(1);
        let line_height = f64::from(self.flow.fonts.get(face(bold)).line_height(grid.size));
        Row {
            height: (lines as f64 * line_height + 2.0 * PADDING).ceil(),
            cells,
            bold,
        }
    }

    fn draw_line(&mut self, line: &Line, x: f64, baseline: f64) {
        for (word, offset) in &line.words {
            self.flow.draw_word(word, x + offset, baseline);
        }
    }

    fn draw_row(&mut self, row: &Row, values: &[String], grid: &Grid, top: f64) {
        let font = self.flow.fonts.get(face(row.bold));
        let ascent = f64::from(font.ascent(grid.size));
        let line_height = f64::from(font.line_height(grid.size));
        let bottom = top - row.height;
        let mut left = self.margin_x;
        if row.bold {
            let total = grid.widths.iter().sum();
            self.flow
                .canvas()
                .rect(left, bottom, total, row.height, HEADER_FILL);
        }
        for ((lines, value), width) in row.cells.iter().zip(values).zip(&grid.widths) {
            self.flow
                .canvas()
                .frame(left, bottom, *width, row.height, BORDER_WIDTH, BORDER);
            let numeric = self.numeric.is_match(value.trim());
            let mut baseline = top - PADDING - ascent;
            for line in lines {
                let x = if numeric {
                    left + width - PADDING - line.width
                } else {
                    left + PADDING
                };
                self.draw_line(line, x, baseline);
                baseline -= line_height;
            }
            left += width;
        }
    }

    fn print_columns(&mut self, sheet: &Sheet, columns: &Range<usize>, grid: &Grid) {
        let cells = |row: &'_ [String]| row[columns.clone()].to_vec();
        let (header, body) = match sheet.rows.split_first() {
            Some((first, rest)) if self.header_row => (Some(cells(first)), rest),
            _ => (None, sheet.rows.as_slice()),
        };
        let mut body = body.iter().map(|row| cells(row)).peekable();
        loop {
            self.flow.new_page();
            let bottom = self.margin_y;
            let mut y = self.flow.setup.height - self.margin_y;
            if self.show_titles {
                let width = self.flow.setup.width - 2.0 * self.margin_x;
                let ascent = f64::from(self.flow.fonts.bold.ascent(TITLE_SIZE));
                for line in self.wrap_within(&sheet.name, true, TITLE_SIZE, width, 0.0) {
                    self.draw_line(&line, self.margin_x, y - ascent);
                }
                y -= TITLE_HEIGHT;
            }
            if let Some(header) = &header {
                let limit = (y - bottom) / 2.0 - 2.0 * PADDING;
                let row = self.lay_out(header, grid, true, limit);
                self.draw_row(&row, header, grid, y);
                y -= row.height;
            }
            let limit = y - bottom - 12.0;
            let mut fresh = true;
            while let Some(values) = body.peek() {
                let row = self.lay_out(values, grid, false, limit);
                if y - row.height < bottom && !fresh {
                    break;
                }
                self.draw_row(&row, values, grid, y);
                y -= row.height;
                fresh = false;
                drop(body.next());
            }
            if body.peek().is_none() {
                return;
            }
        }
    }

    fn print(&mut self, sheet: &Sheet) {
        let natural = self.natural_widths(&sheet.rows);
        let (short, long) = self.paper;
        let landscape = natural.iter().sum::<f64>() > short - 2.0 * self.margin_x;
        let (width, height) = if landscape {
            (long, short)
        } else {
            (short, long)
        };
        self.flow.setup.width = width;
        self.flow.setup.height = height;
        let available = width - 2.0 * self.margin_x;
        for columns in column_groups(&natural, available) {
            let grid = fit(&natural[columns.clone()], available);
            self.print_columns(sheet, &columns, &grid);
        }
    }
}

pub fn spreadsheet_to_pdf(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut sheets = read_sheets(&input)?;
    sheets.retain(|sheet| sheet.rows.iter().flatten().any(|cell| !cell.is_empty()));
    if sheets.is_empty() {
        return Err(invalid("The spreadsheet has no cells to print."));
    }
    let paper = paper_size(args.str("page_size")?).context("unknown page size")?;
    let margin = args.opt_f64("margin");
    let margin_x = margin.unwrap_or(36.0);
    let margin_y = margin.unwrap_or(42.0);
    let mut printer = Printer {
        flow: Flow::new(Setup {
            width: paper.0,
            height: paper.1,
            margin: margin_x,
            size: FONT_SIZE,
            mono: false,
            page_numbers: false,
            title: input
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned()),
        })?,
        numeric: Regex::new(NUMERIC)?,
        paper,
        margin_x,
        margin_y,
        header_row: args.bool("header_row"),
        show_titles: sheets.len() > 1,
    };
    for sheet in &sheets {
        printer.print(sheet);
    }
    let (mut doc, pages) = printer.flow.finish()?;
    let path = output::target(args, Some(&input), "spreadsheet", "", "pdf");
    save(&mut doc, &path)?;
    Ok(Output::written(&[path], json!({ "pages": pages })))
}
