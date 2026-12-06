use std::fmt::Write as _;

use anyhow::Result;
use serde_json::Value;

use crate::registry::Tool;
use crate::spec::Invalid;

mod business;
mod expr;
mod finance;
mod health;
mod math;
mod random;
mod screen;
mod time;
mod units;
mod words;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(units::tools());
    tools.extend(math::tools());
    tools.extend(expr::tools());
    tools.extend(words::tools());
    tools.extend(random::tools());
    tools.extend(finance::tools());
    tools.extend(business::tools());
    tools.extend(health::tools());
    tools.extend(screen::tools());
    tools.extend(time::tools());
    tools
}

pub(super) fn bad(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub(super) fn round_sig(x: f64, digits: i32) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let magnitude = x.abs().log10().floor() as i32;
    let decimals = digits - 1 - magnitude;
    if !(-300..=300).contains(&decimals) {
        return x;
    }
    let rounded = if decimals >= 0 {
        let factor = 10f64.powi(decimals);
        (x * factor).round() / factor
    } else {
        let factor = 10f64.powi(-decimals);
        (x / factor).round() * factor
    };
    if rounded.is_finite() { rounded } else { x }
}

pub(super) fn clean(x: f64) -> Value {
    let value = round_sig(x, 12);
    if value == 0.0 {
        return Value::from(0.0);
    }
    Value::from(value)
}

pub(super) fn round_to(x: f64, decimals: i32) -> f64 {
    let factor = 10f64.powi(decimals);
    let value = (x * factor).round() / factor;
    if value == 0.0 { 0.0 } else { value }
}

pub(super) fn num(x: f64) -> String {
    let value = round_sig(x, 12);
    if value == 0.0 {
        return "0".to_owned();
    }
    if value.abs() >= 1e15 || value.abs() < 1e-6 {
        let text = format!("{value:.11e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{mantissa}e{exponent}");
    }
    let text = format!("{value}");
    if value.abs() >= 10_000.0 {
        group(&text)
    } else {
        text
    }
}

pub(super) fn money(x: f64) -> String {
    let rounded = round_to(x, 2);
    group(&format!("{rounded:.2}"))
}

pub(super) fn fixed(x: f64, decimals: usize) -> String {
    let rounded = round_to(x, decimals as i32);
    group(&format!("{rounded:.decimals$}"))
}

pub(super) fn pct(x: f64) -> String {
    format!(
        "{}%",
        fixed(x, 2).trim_end_matches('0').trim_end_matches('.')
    )
}

pub(super) fn group(text: &str) -> String {
    let (sign, rest) = text
        .strip_prefix('-')
        .map_or(("", text), |rest| ("-", rest));
    let (int, frac) = rest
        .split_once('.')
        .map_or((rest, None), |(a, b)| (a, Some(b)));
    let digits: Vec<char> = int.chars().collect();
    let mut out = String::from(sign);
    for (index, digit) in digits.iter().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*digit);
    }
    if let Some(frac) = frac {
        out.push('.');
        out.push_str(frac);
    }
    out
}

pub(super) fn report(rows: &[(&str, String)]) -> String {
    let width = rows
        .iter()
        .map(|(label, _)| label.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for (label, value) in rows {
        let _ = writeln!(
            out,
            "{label:<width$}  {value}",
            width = width + 1,
            label = format!("{label}:")
        );
    }
    out.trim_end().to_owned()
}

pub(super) fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = header.iter().map(|cell| cell.chars().count()).collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if let Some(width) = widths.get_mut(index) {
                *width = (*width).max(cell.chars().count());
            }
        }
    }
    let mut out = String::new();
    let line = |cells: &[String], out: &mut String| {
        let parts: Vec<String> = cells
            .iter()
            .zip(&widths)
            .enumerate()
            .map(|(index, (cell, width))| {
                if index == 0 {
                    format!("{cell:<width$}")
                } else {
                    format!("{cell:>width$}")
                }
            })
            .collect();
        let _ = writeln!(out, "{}", parts.join("  ").trim_end());
    };
    let head: Vec<String> = header.iter().map(|cell| (*cell).to_owned()).collect();
    line(&head, &mut out);
    for row in rows {
        line(row, &mut out);
    }
    out.trim_end().to_owned()
}

pub(super) fn parse_number(token: &str, name: &str) -> Result<f64> {
    let cleaned: String = token.chars().filter(|c| *c != '_').collect();
    let value: f64 = cleaned
        .trim()
        .parse()
        .map_err(|_| bad(format!("`{name}`: \"{}\" is not a number", token.trim())))?;
    if !value.is_finite() {
        return Err(bad(format!(
            "`{name}`: \"{}\" is not a finite number",
            token.trim()
        )));
    }
    Ok(value)
}

pub(super) fn split_items(text: &str) -> Vec<&str> {
    text.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect()
}

pub(super) fn parse_numbers(text: &str, name: &str, min: usize, max: usize) -> Result<Vec<f64>> {
    let values = split_items(text)
        .into_iter()
        .map(|item| parse_number(item, name))
        .collect::<Result<Vec<f64>>>()?;
    if values.len() < min || values.len() > max {
        return Err(bad(format!(
            "`{name}` must hold {min} to {max} numbers separated by commas, spaces or new lines, got {}",
            values.len()
        )));
    }
    Ok(values)
}

pub(super) fn finite(value: f64, what: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(bad(format!("{what} is too large to compute")))
    }
}

pub(super) fn one_of(args: &crate::spec::Args, names: &[&str]) -> Result<()> {
    let given = names.iter().filter(|name| args.has(name)).count();
    if given == 1 {
        Ok(())
    } else {
        let list: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
        Err(bad(format!("give exactly one of {}", list.join(" or "))))
    }
}

#[cfg(test)]
pub(super) mod testing {
    use serde_json::{Map, Value};

    use crate::output::Output;
    use crate::registry::Tool;
    use crate::spec::validate;

    pub fn run_in(tools: &[Tool], name: &str, args: Value) -> anyhow::Result<Output> {
        let tool = tools
            .iter()
            .find(|tool| tool.name == name || tool.aliases.iter().any(|alias| alias.name == name))
            .unwrap();
        let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
        let leaked: &'static Tool = Box::leak(Box::new(*tool));
        if let Some(alias) = leaked.aliases.iter().find(|alias| alias.name == name) {
            let found = crate::registry::Found {
                tool: leaked,
                alias: Some(alias),
            };
            found.apply_preset(&mut map);
        }
        (tool.run)(&validate(tool.params, map)?)
    }

    pub fn is_invalid(result: anyhow::Result<Output>) -> bool {
        result.is_err_and(|error| error.downcast_ref::<crate::spec::Invalid>().is_some())
    }

    pub fn close(actual: &Value, expected: f64, tolerance: f64) {
        let value = actual.as_f64().unwrap();
        assert!(
            (value - expected).abs() <= tolerance,
            "expected {expected}, got {value}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers() {
        assert_eq!(num(0.1 + 0.2), "0.3");
        assert_eq!(num(1234567.5), "1,234,567.5");
        assert_eq!(money(1234.006), "1,234.01");
        assert_eq!(money(-12.5), "-12.50");
        assert_eq!(pct(12.5), "12.5%");
        assert_eq!(pct(10.0), "10%");
        assert_eq!(num(-0.0), "0");
        assert_eq!(group("-1234567.89"), "-1,234,567.89");
        assert_eq!(num(6.684587122270001e-12), "6.68458712227e-12");
        assert_eq!(num(8e30), "8e30");
        assert_eq!(num(-1.5e-7), "-1.5e-7");
        assert_eq!(num(1e15), "1e15");
        assert_eq!(num(999_999_999_999_999.0), "1e15");
        assert_eq!(money(0.005), "0.01");
        assert_eq!(pct(0.0), "0%");
    }
}
