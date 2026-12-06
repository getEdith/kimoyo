use std::collections::HashMap;
use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Value, json};

use super::table::{self, format_number, parse_number};
use super::{DATA_MAX, DELIMITER, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, float, list, short, text};
use crate::{aliases, examples, params};

const NUMBERS_IN: Param = text(
    "text",
    "Numbers separated by spaces, commas, semicolons or new lines; or CSV data when `column` is given",
)
.pos()
.len(1, DATA_MAX);

const COLUMN: Param = short(
    "column",
    "Read the numbers from this CSV column (name or #1, #2...)",
)
.len(1, 200)
.optional();

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "statistics",
            Category::Data,
            "Descriptive statistics: count, sum, mean, median, mode, range, variance, standard deviation, quartiles, IQR and outliers",
            params![NUMBERS_IN, COLUMN, DELIMITER],
            statistics,
        )
        .examples(examples![
            example("Numbers separated by spaces", r##"{"text":"4 8 15 16 23 42"}"##).expect("Std dev (sample)          13.490738"),
            example("One CSV column", r##"{"text_file":"{csv}","column":"age"}"##).expect("Mean                      41.5"),
        ])
        .aliases(aliases![
            alias("standard-deviation", "Sample and population standard deviation"),
            alias("standard-deviation-calculator", "Population and sample standard deviation"),
            alias("statistics-calculator", "Mean, median, mode, standard deviation, percentiles and outliers"),
            alias("descriptive-statistics", "Descriptive statistics for a list of numbers or a CSV column"),
        ]),
        Tool::new(
            "percentile",
            Category::Data,
            "Percentiles of a list of numbers, and the percentile rank of a value",
            params![
                NUMBERS_IN,
                list("p", "Percentiles to compute, 0 to 100; defaults to 10, 25, 50, 75, 90, 95, 99").default("[]").len(0, 100).item_len(20),
                choice("method", "linear interpolates like Excel PERCENTILE.INC and NumPy; exclusive is PERCENTILE.EXC; nearest is the nearest-rank method", &["linear", "exclusive", "nearest"]).default("linear"),
                float("rank", "Also report the percentile rank of this value", -1e300, 1e300).optional(),
                COLUMN,
                DELIMITER,
            ],
            percentile,
        )
        .examples(examples![
            example("Chosen percentiles and a rank", r##"{"text":"1 2 3 4 5 6 7 8 9 10","p":["50","90"],"rank":7}"##).expect("p50: 5.5\np90: 9.1\n7 is at percentile rank 65"),
            example("Nearest rank on a CSV column", r##"{"text_file":"{csv}","column":"score","method":"nearest","p":["50"]}"##).expect("p50: 91.5"),
        ])
        .aliases(aliases![
            alias("percentile-calculator", "Percentiles and percentile rank"),
        ]),
    ]
}

pub fn numbers(args: &Args) -> Result<Vec<f64>> {
    let text = args.str("text")?;
    let mut values = Vec::new();
    if let Some(column) = args.opt_str("column") {
        let delimiter = table::resolve_delimiter(text, args.str("delimiter")?);
        let table = table::parse(text, delimiter, true)?;
        let index = table.column(column)?;
        for (row, cells) in table.rows.iter().enumerate() {
            let cell = cells.get(index).map_or("", String::as_str).trim();
            if cell.is_empty() {
                continue;
            }
            values.push(parse_number(cell).ok_or_else(|| {
                invalid(format!(
                    "line {}: `{cell}` in column `{}` is not a number",
                    table.line(row),
                    table.headers[index]
                ))
            })?);
        }
    } else {
        for (position, token) in text
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '|'))
            .filter(|token| !token.is_empty())
            .enumerate()
        {
            values.push(parse_number(token).ok_or_else(|| {
                invalid(format!("item {}: `{token}` is not a number", position + 1))
            })?);
        }
    }
    if values.is_empty() {
        return Err(invalid("no numbers found"));
    }
    Ok(values)
}

pub fn quantile(sorted: &[f64], fraction: f64, method: &str) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return f64::NAN;
    }
    let at = |index: usize| sorted[index.min(n - 1)];
    match method {
        "nearest" => {
            let rank = (fraction * n as f64).ceil().max(1.0) as usize;
            at(rank - 1)
        }
        "exclusive" => {
            let h = ((n + 1) as f64 * fraction - 1.0).clamp(0.0, (n - 1) as f64);
            let low = h.floor() as usize;
            at(low) + (h - low as f64) * (at(low + 1) - at(low))
        }
        _ => {
            let h = (n - 1) as f64 * fraction;
            let low = h.floor() as usize;
            at(low) + (h - low as f64) * (at(low + 1) - at(low))
        }
    }
}

fn round(value: f64) -> f64 {
    if value.is_finite() {
        (value * 1e10).round() / 1e10
    } else {
        value
    }
}

fn statistics(args: &Args) -> Result<Output> {
    let mut values = numbers(args)?;
    let n = values.len() as f64;
    let sum: f64 = values.iter().sum();
    let mean = sum / n;
    let squares: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
    let population_variance = squares / n;
    let sample_variance = if values.len() > 1 {
        squares / (n - 1.0)
    } else {
        f64::NAN
    };
    let mut counts: HashMap<u64, (usize, f64, usize)> = HashMap::new();
    for (index, value) in values.iter().enumerate() {
        let entry = counts.entry(value.to_bits()).or_insert((0, *value, index));
        entry.0 += 1;
    }
    let best = counts.values().map(|entry| entry.0).max().unwrap_or(0);
    let mut modes: Vec<(usize, f64)> = counts
        .values()
        .filter(|entry| best > 1 && entry.0 == best)
        .map(|entry| (entry.2, entry.1))
        .collect();
    modes.sort_by_key(|entry| entry.0);
    let modes: Vec<f64> = modes.into_iter().map(|entry| entry.1).collect();
    values.sort_by(f64::total_cmp);
    let min = values[0];
    let max = values[values.len() - 1];
    let median = quantile(&values, 0.5, "linear");
    let q1 = quantile(&values, 0.25, "linear");
    let q3 = quantile(&values, 0.75, "linear");
    let iqr = q3 - q1;
    let (low_fence, high_fence) = (q1 - 1.5 * iqr, q3 + 1.5 * iqr);
    let outliers: Vec<f64> = values
        .iter()
        .copied()
        .filter(|value| *value < low_fence || *value > high_fence)
        .collect();
    let sample_sd = sample_variance.sqrt();
    let population_sd = population_variance.sqrt();
    let standard_error = sample_sd / n.sqrt();
    let cv = if mean == 0.0 {
        f64::NAN
    } else {
        sample_sd / mean.abs() * 100.0
    };
    let number = |value: f64| {
        if value.is_finite() {
            json!(round(value))
        } else {
            Value::Null
        }
    };
    let data = json!({
        "count": values.len(),
        "sum": number(sum),
        "mean": number(mean),
        "median": number(median),
        "mode": modes.iter().map(|value| round(*value)).collect::<Vec<_>>(),
        "min": number(min),
        "max": number(max),
        "range": number(max - min),
        "variance_sample": number(sample_variance),
        "variance_population": number(population_variance),
        "std_dev_sample": number(sample_sd),
        "std_dev_population": number(population_sd),
        "standard_error": number(standard_error),
        "coefficient_of_variation_percent": number(cv),
        "q1": number(q1),
        "q3": number(q3),
        "iqr": number(iqr),
        "lower_fence": number(low_fence),
        "upper_fence": number(high_fence),
        "outliers": outliers.iter().map(|value| round(*value)).collect::<Vec<_>>(),
    });
    let show = |value: f64| {
        if value.is_finite() {
            format_number(value)
        } else {
            "n/a".to_owned()
        }
    };
    let list = |items: &[f64]| {
        if items.is_empty() {
            "none".to_owned()
        } else {
            items
                .iter()
                .map(|v| format_number(*v))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    let mut text = String::new();
    for (label, value) in [
        ("Count", values.len().to_string()),
        ("Sum", show(sum)),
        ("Mean", show(mean)),
        ("Median", show(median)),
        ("Mode", list(&modes)),
        ("Min", show(min)),
        ("Max", show(max)),
        ("Range", show(max - min)),
        ("Variance (sample)", show(sample_variance)),
        ("Variance (population)", show(population_variance)),
        ("Std dev (sample)", show(sample_sd)),
        ("Std dev (population)", show(population_sd)),
        ("Standard error", show(standard_error)),
        ("Coefficient of variation", format!("{}%", show(cv))),
        ("Q1", show(q1)),
        ("Q3", show(q3)),
        ("IQR", show(iqr)),
        (
            "Fences",
            format!("{} to {}", show(low_fence), show(high_fence)),
        ),
        ("Outliers", list(&outliers)),
    ] {
        let _ = writeln!(text, "{label:<26}{value}");
    }
    Ok(Output::with(text.trim_end().to_owned(), data))
}

fn percentile(args: &Args) -> Result<Output> {
    let mut values = numbers(args)?;
    values.sort_by(f64::total_cmp);
    let method = args.str("method")?;
    let requested = args.strings("p");
    let points: Vec<f64> = if requested.is_empty() {
        vec![10.0, 25.0, 50.0, 75.0, 90.0, 95.0, 99.0]
    } else {
        requested
            .iter()
            .map(|raw| {
                raw.trim()
                    .trim_start_matches(['p', 'P'])
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .filter(|p| (0.0..=100.0).contains(p))
                    .ok_or_else(|| {
                        invalid(format!(
                            "`p`: `{raw}` is not a percentile between 0 and 100"
                        ))
                    })
            })
            .collect::<Result<_>>()?
    };
    let mut text = String::new();
    let mut results = Vec::new();
    for p in &points {
        let value = quantile(&values, p / 100.0, method);
        let _ = writeln!(text, "p{}: {}", format_number(*p), format_number(value));
        results.push(json!({ "p": p, "value": round(value) }));
    }
    let mut data = json!({ "count": values.len(), "method": method, "percentiles": results });
    if let Some(target) = args.opt_f64("rank") {
        let below = values.iter().filter(|value| **value < target).count() as f64;
        let equal = values.iter().filter(|value| **value == target).count() as f64;
        let rank = (below + 0.5 * equal) / values.len() as f64 * 100.0;
        let _ = writeln!(
            text,
            "{} is at percentile rank {}",
            format_number(target),
            format_number((rank * 100.0).round() / 100.0)
        );
        data["rank"] = json!({ "value": target, "percentile": round(rank) });
    }
    Ok(Output::with(text.trim_end().to_owned(), data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    #[test]
    fn computes_known_statistics() {
        let output = run("statistics", json!({ "text": "2, 4, 4, 4, 5, 5, 7, 9" })).unwrap();
        let data = &output.data;
        assert_eq!(data["count"], 8);
        assert_eq!(data["sum"], 40.0);
        assert_eq!(data["mean"], 5.0);
        assert_eq!(data["median"], 4.5);
        assert_eq!(data["mode"], json!([4.0]));
        assert_eq!(data["std_dev_population"], 2.0);
        assert_eq!(data["variance_population"], 4.0);
        assert_eq!(data["variance_sample"], 4.5714285714);
        assert_eq!(data["std_dev_sample"], 2.1380899353);
        assert_eq!(data["q1"], 4.0);
        assert_eq!(data["q3"], 5.5);
        assert_eq!(data["iqr"], 1.5);
        assert_eq!(data["outliers"], json!([9.0]));
        assert!(output.text.starts_with("Count                     8\nSum                       40\nMean                      5\nMedian                    4.5\nMode                      4\n"));
    }

    #[test]
    fn reads_csv_columns() {
        let output = run(
            "statistics",
            json!({ "text": "name,score\na,10\nb,\nc,20\n", "column": "score" }),
        )
        .unwrap();
        assert_eq!(output.data["mean"], 15.0);
        let bad = run(
            "statistics",
            json!({ "text": "name,score\na,10\nb,x\n", "column": "score" }),
        )
        .unwrap_err();
        assert_eq!(
            bad.to_string(),
            "line 3: `x` in column `score` is not a number"
        );
    }

    #[test]
    fn computes_percentiles() {
        let values = "15 20 35 40 50";
        let linear = run("percentile", json!({ "text": values, "p": ["40", "p90"] })).unwrap();
        assert_eq!(linear.text, "p40: 29\np90: 46");
        let nearest = run(
            "percentile",
            json!({ "text": values, "p": ["30", "100"], "method": "nearest" }),
        )
        .unwrap();
        assert_eq!(nearest.text, "p30: 20\np100: 50");
        let exclusive = run(
            "percentile",
            json!({ "text": values, "p": ["25"], "method": "exclusive", "rank": 35.0 }),
        )
        .unwrap();
        assert_eq!(exclusive.text, "p25: 17.5\n35 is at percentile rank 50");
        let bad = run("percentile", json!({ "text": values, "p": ["101"] })).unwrap_err();
        assert!(bad.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn extreme_magnitudes_stay_readable() {
        let output = run("statistics", json!({ "text": "1e308 1e308 -1e308" })).unwrap();
        assert!(
            output.text.contains("Max                       1e308"),
            "{}",
            output.text
        );
        assert!(
            output.text.contains("Min                       -1e308"),
            "{}",
            output.text
        );
        let tiny = run("statistics", json!({ "text": "0.0000001 0.0000003" })).unwrap();
        assert!(
            tiny.text.contains("Mean                      2e-7"),
            "{}",
            tiny.text
        );
        let single = run("statistics", json!({ "text": "42" })).unwrap();
        assert!(
            single.text.contains("Count                     1"),
            "{}",
            single.text
        );
        let rank = run(
            "percentile",
            json!({ "text": "5", "p": ["0", "100"], "rank": 5 }),
        )
        .unwrap();
        assert!(rank.text.starts_with("p0: 5\np100: 5"), "{}", rank.text);
    }
}
