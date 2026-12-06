use anyhow::Result;
use csscolorparser::Color;

use crate::registry::Tool;
use crate::spec::Invalid;

mod color;
mod css;
mod layout;

pub fn tools() -> Vec<Tool> {
    let mut tools = color::tools();
    tools.extend(css::tools());
    tools.extend(layout::tools());
    tools
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

fn parse_color(name: &str, raw: &str) -> Result<Color> {
    let trimmed = raw.trim();
    if let Ok(color) = csscolorparser::parse(trimmed) {
        return Ok(color);
    }
    let bare_hex = matches!(trimmed.len(), 3 | 4 | 6 | 8)
        && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit());
    if bare_hex {
        if let Ok(color) = csscolorparser::parse(&format!("#{trimmed}")) {
            return Ok(color);
        }
    }
    Err(invalid(format!(
        "`{name}`: \"{trimmed}\" is not a CSS color; try #3b82f6, rgb(59 130 246), hsl(217 91% 60%), oklch(62% 0.19 260) or a name like rebeccapurple"
    )))
}

fn round(value: f64, decimals: i32) -> f64 {
    let factor = 10f64.powi(decimals);
    let rounded = (value * factor).round() / factor;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn num(value: f64, decimals: i32) -> String {
    let rounded = round(value, decimals);
    let text = format!("{rounded:.prec$}", prec = decimals.max(0) as usize);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn clamped(color: &Color) -> Color {
    Color::new(
        color.r.clamp(0.0, 1.0),
        color.g.clamp(0.0, 1.0),
        color.b.clamp(0.0, 1.0),
        color.a.clamp(0.0, 1.0),
    )
}

fn hex(color: &Color) -> String {
    clamped(color).to_string()
}

fn rgba(color: &Color, alpha: f64) -> String {
    let [r, g, b, _] = clamped(color).to_rgba8();
    let alpha = round(alpha.clamp(0.0, 1.0), 3);
    if alpha >= 1.0 {
        format!("rgb({r}, {g}, {b})")
    } else {
        format!("rgba({r}, {g}, {b}, {})", num(alpha, 3))
    }
}

fn check_selector(selector: &str) -> Result<&str> {
    let selector = selector.trim();
    if selector.is_empty() || selector.contains(['{', '}', ';', '\n', '\r']) {
        return Err(invalid(format!(
            "`selector`: \"{selector}\" is not a usable CSS selector; use something like .card or #hero"
        )));
    }
    Ok(selector)
}

fn check_ident(name: &str, value: &str) -> Result<String> {
    let value = value.trim().trim_start_matches("--").to_owned();
    let ok = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !value.starts_with(|c: char| c.is_ascii_digit());
    if ok {
        Ok(value)
    } else {
        Err(invalid(format!(
            "`{name}`: \"{value}\" must be a CSS identifier of letters, digits, - and _ that does not start with a digit"
        )))
    }
}

#[cfg(test)]
fn run(name: &str, args: serde_json::Value) -> crate::output::Output {
    let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
    let map = args.as_object().cloned().unwrap();
    (tool.run)(&crate::spec::validate(tool.params, map).unwrap()).unwrap()
}

#[cfg(test)]
fn run_err(name: &str, args: serde_json::Value) -> String {
    let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
    let map = args.as_object().cloned().unwrap();
    match crate::spec::validate(tool.params, map).and_then(|args| (tool.run)(&args)) {
        Ok(_) => String::new(),
        Err(error) => {
            assert!(error.downcast_ref::<Invalid>().is_some(), "{error}");
            error.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_format() {
        assert_eq!(num(1.50, 2), "1.5");
        assert_eq!(num(2.0, 3), "2");
        assert_eq!(num(-0.0001, 2), "0");
        assert_eq!(hex(&parse_color("c", "3b82f6").unwrap()), "#3b82f6");
        assert_eq!(
            rgba(&parse_color("c", "black").unwrap(), 0.25),
            "rgba(0, 0, 0, 0.25)"
        );
        assert!(parse_color("c", "nope").is_err());
        assert!(check_selector(".a { }").is_err());
        assert_eq!(check_ident("p", "--brand").unwrap(), "brand");
    }

    #[test]
    fn names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for tool in tools() {
            assert!(seen.insert(tool.name));
            for alias in tool.aliases {
                assert!(seen.insert(alias.name), "{}", alias.name);
            }
        }
    }

    #[test]
    fn selectors_and_identifiers() {
        assert_eq!(check_selector("  .card  ").unwrap(), ".card");
        assert_eq!(check_selector("#hero > p").unwrap(), "#hero > p");
        for bad in ["", "   ", "a}", "a;b", "a\nb"] {
            assert!(check_selector(bad).is_err(), "{bad:?}");
        }
        assert_eq!(check_ident("p", "brand_2").unwrap(), "brand_2");
        for bad in ["", "--", "9lives", "a b", "a.b"] {
            assert!(check_ident("p", bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn number_formatting() {
        assert_eq!(num(0.12345, 4), "0.1235");
        assert_eq!(num(100.0, 0), "100");
        assert_eq!(num(-2.50, 2), "-2.5");
        assert_eq!(round(1.0005, 3), 1.001);
        assert_eq!(round(-0.0004, 3), 0.0);
        assert_eq!(
            rgba(&parse_color("c", "#3b82f6").unwrap(), 1.0),
            "rgb(59, 130, 246)"
        );
        assert_eq!(
            rgba(&parse_color("c", "white").unwrap(), 1.5),
            "rgb(255, 255, 255)"
        );
        assert_eq!(
            rgba(&parse_color("c", "white").unwrap(), -1.0),
            "rgba(255, 255, 255, 0)"
        );
        assert_eq!(
            hex(&csscolorparser::Color::new(1.4, -0.2, 0.5, 1.0)),
            "#ff0080"
        );
    }
}
