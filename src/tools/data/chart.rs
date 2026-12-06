use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;

use anyhow::Result;
use serde_json::json;

use super::table::{self, format_number, parse_number};
use super::{DATA_MAX, DELIMITER, OUT, emit, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, list, short, text};
use crate::{aliases, examples, params};

const PALETTE: [&str; 10] = [
    "#4e79a7", "#f28e2b", "#e15759", "#76b7b2", "#59a14f", "#edc948", "#b07aa1", "#ff9da7",
    "#9c755f", "#bab0ac",
];

const MAX_POINTS: usize = 5_000;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "csv-chart",
            Category::Data,
            "Draw a bar, line or pie chart from CSV columns as an SVG image",
            params![
                text("text", "CSV data").pos().len(1, DATA_MAX),
                choice("chart", "Chart type", &["bar", "line", "pie"]).default("bar"),
                short("x", "Label column (name or #1, #2...); defaults to the first column").len(1, 200).optional(),
                list("y", "Value columns; defaults to every numeric column (pie uses the first)").default("[]").len(0, 10).item_len(200),
                choice("aggregate", "Combine rows that share a label: none plots every row, count counts rows per label", &["none", "sum", "mean", "count"]).default("none"),
                short("title", "Chart title").len(1, 200).optional(),
                int("width", "Image width in pixels", 200, 4000).default("800"),
                int("height", "Image height in pixels", 150, 3000).default("500"),
                DELIMITER,
                OUT,
            ],
            csv_chart,
        )
        .examples(examples![
            example("Bar chart of one column", r##"{"text_file":"{csv}","x":"name","y":["score"],"output":"{out}/scores.svg"}"##).expect("chart: bar"),
            example("Pie chart of rows per city", r##"{"text_file":"{csv}","chart":"pie","x":"city","aggregate":"count","title":"Cities","output":"{out}/cities.svg"}"##).expect("points: 5"),
            example("Line chart of two series", r##"{"text":"month,sales,costs\nJan,10,7\nFeb,14,9\nMar,9,8","chart":"line","title":"Q1","output":"{out}/q1.svg"}"##).expect(r#"series: ["sales","costs"]"#),
        ])
        .writes()
        .aliases(aliases![
            alias("csv-to-chart", "Chart CSV data as SVG"),
            alias("csv-bar-chart", "Bar chart from CSV").preset(&[("chart", "bar")]),
            alias("csv-line-chart", "Line chart from CSV").preset(&[("chart", "line")]),
            alias("csv-pie-chart", "Pie chart from CSV").preset(&[("chart", "pie")]),
        ]),
    ]
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        format!(
            "{}...",
            text.chars().take(max.saturating_sub(3)).collect::<String>()
        )
    } else {
        text.to_owned()
    }
}

fn nice_step(range: f64, ticks: f64) -> f64 {
    let raw = (range / ticks).max(f64::MIN_POSITIVE);
    let magnitude = 10f64.powf(raw.log10().floor());
    let residual = raw / magnitude;
    let factor = if residual <= 1.0 {
        1.0
    } else if residual <= 2.0 {
        2.0
    } else if residual <= 5.0 {
        5.0
    } else {
        10.0
    };
    factor * magnitude
}

struct Series {
    name: String,
    values: Vec<f64>,
}

struct Data {
    labels: Vec<String>,
    series: Vec<Series>,
}

fn gather(args: &Args) -> Result<Data> {
    let (table, _) = table::read(args)?;
    let x = match args.opt_str("x") {
        Some(name) => table.column(name)?,
        None => 0,
    };
    let aggregate = args.str("aggregate")?;
    let requested = args.strings("y");
    let numeric = |index: usize| {
        let mut cells = table
            .rows
            .iter()
            .filter_map(|row| row.get(index))
            .filter(|cell| !cell.trim().is_empty())
            .peekable();
        cells.peek().is_some() && cells.all(|cell| parse_number(cell).is_some())
    };
    let ys: Vec<usize> = if aggregate == "count" {
        Vec::new()
    } else if requested.is_empty() {
        (0..table.headers.len())
            .filter(|index| *index != x && numeric(*index))
            .collect()
    } else {
        table.columns(&requested)?
    };
    if aggregate != "count" && ys.is_empty() {
        return Err(invalid(
            "no numeric columns to plot; name them with `y` or use aggregate=count",
        ));
    }
    let mut raw: Vec<(String, Vec<f64>)> = Vec::with_capacity(table.rows.len());
    for (row_index, row) in table.rows.iter().enumerate() {
        let label = row
            .get(x)
            .map(|cell| cell.trim())
            .filter(|cell| !cell.is_empty())
            .unwrap_or("(empty)")
            .to_owned();
        let mut values = Vec::with_capacity(ys.len());
        for column in &ys {
            let cell = row.get(*column).map_or("", String::as_str);
            let value = if cell.trim().is_empty() {
                0.0
            } else {
                parse_number(cell).ok_or_else(|| {
                    invalid(format!(
                        "line {}: `{}` in column `{}` is not a number",
                        table.line(row_index),
                        cell.trim(),
                        table.headers[*column]
                    ))
                })?
            };
            values.push(value);
        }
        raw.push((label, values));
    }
    let names: Vec<String> = if aggregate == "count" {
        vec!["count".to_owned()]
    } else {
        ys.iter()
            .map(|index| table.headers[*index].clone())
            .collect()
    };
    let (labels, rows): (Vec<String>, Vec<Vec<f64>>) = if aggregate == "none" {
        raw.into_iter().unzip()
    } else {
        let mut order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, (usize, Vec<f64>)> = HashMap::new();
        for (label, values) in raw {
            let entry = groups.entry(label.clone()).or_insert_with(|| {
                order.push(label);
                (0, vec![0.0; values.len()])
            });
            entry.0 += 1;
            for (total, value) in entry.1.iter_mut().zip(values) {
                *total += value;
            }
        }
        order
            .into_iter()
            .map(|label| {
                let (count, totals) = groups.remove(&label).unwrap_or_default();
                let values = match aggregate {
                    "count" => vec![count as f64],
                    "mean" => totals.iter().map(|total| total / count as f64).collect(),
                    _ => totals,
                };
                (label, values)
            })
            .unzip()
    };
    if labels.is_empty() {
        return Err(invalid("the CSV has no data rows to plot"));
    }
    if labels.len() > MAX_POINTS {
        return Err(invalid(format!(
            "{} points is too many to chart (limit {MAX_POINTS}); aggregate or filter first",
            labels.len()
        )));
    }
    let series = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| Series {
            name,
            values: rows
                .iter()
                .map(|row| row.get(index).copied().unwrap_or(0.0))
                .collect(),
        })
        .collect();
    Ok(Data { labels, series })
}

struct Canvas {
    width: f64,
    height: f64,
    svg: String,
}

impl Canvas {
    fn new(width: f64, height: f64, title: Option<&str>) -> Self {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"12\">\n<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n"
        );
        if let Some(title) = title {
            let _ = writeln!(
                svg,
                "<text x=\"{}\" y=\"28\" text-anchor=\"middle\" font-size=\"18\" font-weight=\"bold\" fill=\"#222\">{}</text>",
                width / 2.0,
                escape(title)
            );
        }
        Self { width, height, svg }
    }

    fn legend(&mut self, entries: &[(String, &str)], x: f64, y: f64) {
        for (index, (name, color)) in entries.iter().enumerate() {
            let row = y + index as f64 * 20.0;
            let _ = writeln!(
                self.svg,
                "<rect x=\"{x:.1}\" y=\"{:.1}\" width=\"12\" height=\"12\" fill=\"{color}\"/><text x=\"{:.1}\" y=\"{:.1}\" fill=\"#333\">{}</text>",
                row - 10.0,
                x + 18.0,
                row,
                escape(&shorten(name, 28))
            );
        }
    }

    fn finish(mut self) -> String {
        self.svg.push_str("</svg>\n");
        self.svg
    }
}

fn axis_chart(data: &Data, kind: &str, canvas: &mut Canvas, top: f64) {
    let legend_width = if data.series.len() > 1 { 170.0 } else { 0.0 };
    let count = data.labels.len();
    let rotate = count > 8;
    let longest = data
        .labels
        .iter()
        .map(|label| shorten(label, 18).chars().count())
        .max()
        .unwrap_or(0) as f64;
    let bottom = if rotate { 30.0 + longest * 5.0 } else { 40.0 };
    let (left, right) = (70.0, 20.0 + legend_width);
    let plot_width = (canvas.width - left - right).max(10.0);
    let plot_height = (canvas.height - top - bottom).max(10.0);
    let values = data
        .series
        .iter()
        .flat_map(|series| series.values.iter().copied());
    let (mut low, mut high) = values.fold((0.0f64, 0.0f64), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if (high - low).abs() < f64::EPSILON {
        high = low + 1.0;
    }
    let step = nice_step(high - low, 5.0);
    low = (low / step).floor() * step;
    high = (high / step).ceil() * step;
    let y_of = |value: f64| top + plot_height - (value - low) / (high - low) * plot_height;
    let mut tick = low;
    while tick <= high + step / 2.0 {
        let y = y_of(tick);
        let _ = writeln!(
            canvas.svg,
            "<line x1=\"{left}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#e5e5e5\"/><text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#555\">{}</text>",
            left + plot_width,
            left - 8.0,
            y + 4.0,
            format_number((tick / step).round() * step)
        );
        tick += step;
    }
    let baseline = y_of(0.0);
    let _ = writeln!(
        canvas.svg,
        "<line x1=\"{left}\" y1=\"{baseline:.1}\" x2=\"{:.1}\" y2=\"{baseline:.1}\" stroke=\"#888\"/><line x1=\"{left}\" y1=\"{top}\" x2=\"{left}\" y2=\"{:.1}\" stroke=\"#888\"/>",
        left + plot_width,
        top + plot_height
    );
    let slot = plot_width / count as f64;
    let label_every = (count as f64 / 40.0).ceil().max(1.0) as usize;
    for (index, label) in data.labels.iter().enumerate() {
        if index % label_every != 0 {
            continue;
        }
        let x = left + slot * (index as f64 + 0.5);
        let y = top + plot_height + 16.0;
        let text = escape(&shorten(label, 18));
        if rotate {
            let _ = writeln!(
                canvas.svg,
                "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"end\" fill=\"#555\" transform=\"rotate(-45 {x:.1} {y:.1})\">{text}</text>"
            );
        } else {
            let _ = writeln!(
                canvas.svg,
                "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" fill=\"#555\">{text}</text>"
            );
        }
    }
    let series_count = data.series.len() as f64;
    for (series_index, series) in data.series.iter().enumerate() {
        let color = PALETTE[series_index % PALETTE.len()];
        if kind == "line" {
            let points: Vec<String> = series
                .values
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    format!(
                        "{:.1},{:.1}",
                        left + slot * (index as f64 + 0.5),
                        y_of(*value)
                    )
                })
                .collect();
            let _ = writeln!(
                canvas.svg,
                "<polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" points=\"{}\"/>",
                points.join(" ")
            );
            if count <= 100 {
                for point in &points {
                    if let Some((x, y)) = point.split_once(',') {
                        let _ = writeln!(
                            canvas.svg,
                            "<circle cx=\"{x}\" cy=\"{y}\" r=\"3\" fill=\"{color}\"/>"
                        );
                    }
                }
            }
        } else {
            let group = slot * 0.8;
            let bar = group / series_count;
            for (index, value) in series.values.iter().enumerate() {
                let x = left + slot * index as f64 + slot * 0.1 + bar * series_index as f64;
                let y = y_of(*value);
                let (y_top, height) = if y < baseline {
                    (y, baseline - y)
                } else {
                    (baseline, y - baseline)
                };
                let _ = writeln!(
                    canvas.svg,
                    "<rect x=\"{x:.1}\" y=\"{y_top:.1}\" width=\"{:.1}\" height=\"{height:.1}\" fill=\"{color}\"><title>{}: {}</title></rect>",
                    (bar - 1.0).max(0.5),
                    escape(&data.labels[index]),
                    format_number(*value)
                );
            }
        }
    }
    if data.series.len() > 1 {
        let entries: Vec<(String, &str)> = data
            .series
            .iter()
            .enumerate()
            .map(|(index, series)| (series.name.clone(), PALETTE[index % PALETTE.len()]))
            .collect();
        canvas.legend(&entries, canvas.width - legend_width + 10.0, top + 10.0);
    }
}

fn pie_chart(data: &Data, canvas: &mut Canvas, top: f64) -> Result<()> {
    let series = data
        .series
        .first()
        .ok_or_else(|| invalid("nothing to plot"))?;
    if let Some(index) = series.values.iter().position(|value| *value < 0.0) {
        return Err(invalid(format!(
            "a pie chart cannot show the negative value {} for `{}`",
            format_number(series.values[index]),
            data.labels[index]
        )));
    }
    let mut slices: Vec<(String, f64)> = data
        .labels
        .iter()
        .cloned()
        .zip(series.values.iter().copied())
        .filter(|(_, value)| *value > 0.0)
        .collect();
    if slices.len() > 10 {
        let mut sorted = slices.clone();
        sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
        let other: f64 = sorted[9..].iter().map(|(_, value)| value).sum();
        sorted.truncate(9);
        sorted.push(("Other".to_owned(), other));
        slices = sorted;
    }
    let total: f64 = slices.iter().map(|(_, value)| value).sum();
    if total <= 0.0 {
        return Err(invalid("a pie chart needs at least one positive value"));
    }
    let legend_width = 220.0;
    let radius = ((canvas.width - legend_width).min(canvas.height - top) / 2.0 - 20.0).max(20.0);
    let cx = (canvas.width - legend_width) / 2.0;
    let cy = top + (canvas.height - top) / 2.0;
    let mut angle = -PI / 2.0;
    let mut entries = Vec::new();
    for (index, (label, value)) in slices.iter().enumerate() {
        let color = PALETTE[index % PALETTE.len()];
        let share = value / total;
        let sweep = share * 2.0 * PI;
        if slices.len() == 1 {
            let _ = writeln!(
                canvas.svg,
                "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{radius:.1}\" fill=\"{color}\"/>"
            );
        } else {
            let (x1, y1) = (cx + radius * angle.cos(), cy + radius * angle.sin());
            let end = angle + sweep;
            let (x2, y2) = (cx + radius * end.cos(), cy + radius * end.sin());
            let large = i32::from(sweep > PI);
            let _ = writeln!(
                canvas.svg,
                "<path d=\"M{cx:.1},{cy:.1} L{x1:.1},{y1:.1} A{radius:.1},{radius:.1} 0 {large} 1 {x2:.1},{y2:.1} Z\" fill=\"{color}\" stroke=\"#fff\" stroke-width=\"1\"><title>{}: {}</title></path>",
                escape(label),
                format_number(*value)
            );
        }
        let percent = share * 100.0;
        if percent >= 4.0 {
            let middle = angle + sweep / 2.0;
            let _ = writeln!(
                canvas.svg,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#fff\" font-weight=\"bold\">{}%</text>",
                cx + radius * 0.65 * middle.cos(),
                cy + radius * 0.65 * middle.sin() + 4.0,
                format_number((percent * 10.0).round() / 10.0)
            );
        }
        entries.push((
            format!(
                "{} ({}%)",
                shorten(label, 18),
                format_number((percent * 10.0).round() / 10.0)
            ),
            color,
        ));
        angle += sweep;
    }
    canvas.legend(&entries, canvas.width - legend_width + 10.0, top + 20.0);
    Ok(())
}

fn render_chart(
    data: &Data,
    kind: &str,
    title: Option<&str>,
    width: f64,
    height: f64,
) -> Result<String> {
    let mut canvas = Canvas::new(width, height, title);
    let top = if title.is_some() { 50.0 } else { 20.0 };
    if kind == "pie" {
        pie_chart(data, &mut canvas, top)?;
    } else {
        axis_chart(data, kind, &mut canvas, top);
    }
    Ok(canvas.finish())
}

fn csv_chart(args: &Args) -> Result<Output> {
    let data = gather(args)?;
    let kind = args.str("chart")?;
    let svg = render_chart(
        &data,
        kind,
        args.opt_str("title"),
        args.f64("width")?,
        args.f64("height")?,
    )?;
    let facts = json!({
        "chart": kind,
        "points": data.labels.len(),
        "series": data.series.iter().map(|series| series.name.clone()).collect::<Vec<_>>(),
    });
    emit(args, svg, "chart", "svg", facts)
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(args: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    const SALES: &str = "month,north,south\nJan,10,7\nFeb,14,9\nMar,-3,12\n";

    #[test]
    fn draws_bars() {
        let output = run(json!({ "text": SALES, "title": "Sales & <more>" })).unwrap();
        let svg = &output.text;
        let document = roxmltree::Document::parse(svg).unwrap();
        let bars = document
            .descendants()
            .filter(|node| node.has_tag_name("rect") && node.attribute("fill") != Some("#ffffff"))
            .filter(|node| node.children().any(|child| child.has_tag_name("title")))
            .count();
        assert_eq!(bars, 6);
        assert!(svg.contains("Sales &amp; &lt;more&gt;"));
        assert_eq!(output.data["series"], json!(["north", "south"]));
        assert!(svg.contains(">-5<") && svg.contains(">15<"));
    }

    #[test]
    fn draws_lines_and_pies() {
        let line = run(json!({ "text": SALES, "chart": "line", "y": ["south"] })).unwrap();
        assert_eq!(line.text.matches("<polyline").count(), 1);
        assert_eq!(line.text.matches("<circle").count(), 3);
        let pie =
            run(json!({ "text": "kind,n\na,1\nb,1\na,2\n", "chart": "pie", "aggregate": "sum" }))
                .unwrap();
        assert_eq!(pie.text.matches("<path").count(), 2);
        assert!(pie.text.contains("a (75%)") && pie.text.contains("b (25%)"));
        let negative = run(json!({ "text": SALES, "chart": "pie", "y": ["north"] })).unwrap_err();
        assert!(negative.to_string().contains("negative value -3"));
        let counted = run(json!({ "text": "kind\nx\ny\nx\n", "aggregate": "count" })).unwrap();
        assert_eq!(counted.data["points"], 2);
    }
}
