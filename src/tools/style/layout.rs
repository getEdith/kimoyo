use std::fmt::Write as _;

use anyhow::Result;
use rand::seq::SliceRandom as _;
use serde_json::{Value, json};

use super::{check_ident, invalid, num, round};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, short};
use crate::{aliases, examples, params};

const ROOT: crate::spec::Param =
    float("root", "Root font size in px that 1rem equals", 1.0, 100.0).default("16");

const RATIOS: &[(&str, f64)] = &[
    ("minor-second", 1.067),
    ("major-second", 1.125),
    ("minor-third", 1.2),
    ("major-third", 1.25),
    ("perfect-fourth", 1.333),
    ("augmented-fourth", 1.414),
    ("perfect-fifth", 1.5),
    ("minor-sixth", 1.6),
    ("golden", 1.618),
    ("major-sixth", 1.667),
    ("octave", 2.0),
];

const RATIO_NAMES: &[&str] = &[
    "minor-second",
    "major-second",
    "minor-third",
    "major-third",
    "perfect-fourth",
    "augmented-fourth",
    "perfect-fifth",
    "minor-sixth",
    "golden",
    "major-sixth",
    "octave",
];

const MOODS: &[&str] = &[
    "any",
    "modern",
    "classic",
    "elegant",
    "editorial",
    "playful",
    "technical",
    "bold",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "clamp-generator",
            Category::Design,
            "Fluid CSS clamp() that scales a size between two viewport widths, with sizes at common screens",
            params![
                float("min_size", "Size at the smallest viewport", 0.01, 2000.0),
                float("max_size", "Size at the largest viewport", 0.01, 2000.0),
                choice("unit", "Unit of min_size and max_size", &["px", "rem"]).default("px"),
                float("min_viewport", "Viewport width in px where scaling starts", 100.0, 10_000.0)
                    .default("375"),
                float("max_viewport", "Viewport width in px where scaling stops", 100.0, 10_000.0)
                    .default("1440"),
                ROOT,
                short("property", "CSS property to set").len(1, 60).default("font-size"),
            ],
            clamp_generator,
        )
        .examples(examples![
            example("Fluid heading from 16px to 24px", r##"{"min_size":16,"max_size":24}"##).expect("clamp(1rem, 0.8239rem + 0.7512vw, 1.5rem)"),
            example("Sizes in rem", r##"{"min_size":1,"max_size":3,"unit":"rem","min_viewport":320,"max_viewport":1280}"##).expect("clamp(1rem, 0.3333rem + 3.3333vw, 3rem)"),
            example("Fluid padding", r##"{"min_size":16,"max_size":48,"property":"padding-block"}"##).expect("padding-block: clamp("),
        ])
        .aliases(aliases![
            alias("responsive-font-calculator", "Fluid font size between two screen widths"),
            alias("css-clamp-generator", "CSS clamp() generator"),
            alias("fluid-typography-calculator", "Fluid type with clamp()"),
        ]),
        Tool::new(
            "type-scale",
            Category::Design,
            "Modular type scale from a base size and ratio, as px, rem and CSS variables",
            params![
                float("base", "Base font size in px", 4.0, 100.0).default("16"),
                choice("ratio", "Named scale ratio", RATIO_NAMES).default("major-third"),
                float("custom_ratio", "Use this ratio instead of a named one", 1.01, 3.0).optional(),
                int("steps_up", "Sizes above the base", 1, 12).default("5"),
                int("steps_down", "Sizes below the base", 0, 6).default("2"),
                ROOT,
                short("prefix", "CSS variable prefix").len(1, 40).default("step"),
            ],
            type_scale,
        )
        .examples(examples![
            example("Major third from 16px", r##"{"base":16,"ratio":"major-third"}"##).expect("--step-0: 1rem;"),
            example("Golden ratio from 18px", r##"{"base":18,"ratio":"golden","steps_up":3,"steps_down":1,"prefix":"text"}"##).expect("--text-0: 1.125rem;"),
            example("Custom ratio", r##"{"base":16,"custom_ratio":1.4}"##).expect("--step-1: 1.4rem;"),
        ])
        .aliases(aliases![
            alias("type-scale-generator", "Modular typography scale"),
            alias("modular-scale", "Modular typography scale"),
            alias("typography-scale", "Modular typography scale"),
        ]),
        Tool::new(
            "spacing-calculator",
            Category::Design,
            "Spacing scale (linear, geometric or Tailwind-style) as px, rem and CSS variables",
            params![
                float("base", "Base unit in px", 1.0, 64.0).default("4"),
                choice("method", "How the scale grows", &["linear", "geometric", "tailwind"])
                    .default("linear"),
                int("steps", "Number of steps for linear and geometric", 1, 40).default("12"),
                float("ratio", "Growth ratio for geometric", 1.05, 3.0).default("1.5"),
                ROOT,
                short("prefix", "CSS variable prefix").len(1, 40).default("space"),
            ],
            spacing_calculator,
        )
        .examples(examples![
            example("Tailwind spacing", r##"{"method":"tailwind"}"##).expect("--space-0-5: 0.125rem;"),
            example("8px linear grid", r##"{"base":8,"steps":6}"##).expect("--space-6: 3rem;"),
            example("Doubling scale", r##"{"method":"geometric","base":4,"ratio":2,"steps":5,"prefix":"gap"}"##).expect("--gap-5: 4rem;"),
        ])
        .aliases(aliases![
            alias("spacing-scale-generator", "Spacing scale as CSS variables"),
            alias("spacing-system", "Spacing scale as CSS variables"),
        ]),
        Tool::new(
            "px-to-rem",
            Category::Design,
            "Convert between px, rem and em for one or many values",
            params![
                short("values", "Values like \"24px\", \"1.5rem\" or \"12 16 24\" (bare numbers are px, or rem when converting to px)")
                    .len(1, 2000)
                    .pos(),
                choice("to", "Target unit; auto turns px into rem and rem or em into px", &["auto", "rem", "em", "px"])
                    .default("auto"),
                float("root", "Root (or parent, for em) font size in px", 1.0, 200.0).default("16"),
            ],
            px_to_rem,
        )
        .examples(examples![
            example("Mixed values", r##"{"values":"24px, 1.5rem 12"}"##).expect("24px = 1.5rem"),
            example("rem to px with a 10px root", r##"{"values":"2","to":"px","root":10}"##).expect("2rem = 20px"),
            example("px to em", r##"{"values":"18px","to":"em","root":12}"##).expect("18px = 1.5em"),
        ])
        .aliases(aliases![
            alias("rem-to-px", "Convert rem to px").preset(&[("to", "px")]),
            alias("px-to-em", "Convert px to em").preset(&[("to", "em")]),
            alias("em-to-px", "Convert em to px").preset(&[("to", "px")]),
            alias("rem-converter", "Convert between px and rem"),
        ]),
        Tool::new(
            "viewport-calculator",
            Category::Design,
            "Convert a size between px, vw, vh, vmin, vmax and rem for a given viewport",
            params![
                short("value", "Size like 24px, 5vw, 10vh, 3vmin, 2vmax or 1.5rem (bare numbers are px)")
                    .len(1, 40)
                    .pos(),
                float("viewport_width", "Viewport width in px", 1.0, 20_000.0).default("1440"),
                float("viewport_height", "Viewport height in px", 1.0, 20_000.0).default("900"),
                ROOT,
            ],
            viewport_calculator,
        )
        .examples(examples![
            example("px on a desktop viewport", r##"{"value":"72px"}"##).expect("5vw"),
            example("vw to px", r##"{"value":"10vw"}"##).expect("144px"),
            example("Half the height of a phone", r##"{"value":"50vh","viewport_width":390,"viewport_height":844}"##).expect("422px"),
        ])
        .aliases(aliases![
            alias("px-to-vw", "Convert px to vw"),
            alias("vw-to-px", "Convert vw to px"),
            alias("px-to-vh", "Convert px to vh"),
        ]),
        Tool::new(
            "grid-calculator",
            Category::Design,
            "Column and gutter widths for a layout grid, every column span, and the CSS grid rule",
            params![
                float("container", "Container width in px", 100.0, 10_000.0).default("1200"),
                int("columns", "Number of columns", 1, 48).default("12"),
                float("gutter", "Gap between columns in px", 0.0, 500.0).default("24"),
                float("margin", "Outer margin on each side in px", 0.0, 2000.0).default("0"),
            ],
            grid_calculator,
        )
        .examples(examples![
            example("12-column 1200px grid", r##"{"container":1200,"columns":12,"gutter":24}"##).expect("column 78px"),
            example("Four columns with margins", r##"{"container":1440,"columns":4,"gutter":16,"margin":20}"##).expect("column 338px"),
        ])
        .aliases(aliases![
            alias("css-grid-calculator", "Layout grid column widths"),
            alias("column-width-calculator", "Layout grid column widths"),
        ]),
        Tool::new(
            "golden-ratio",
            Category::Design,
            "Golden ratio (1.618) companions of a number: larger, smaller, split and a phi sequence",
            params![float("value", "Any positive size, e.g. a width or font size", 0.0001, 1e12).pos()],
            golden_ratio,
        )
        .examples(examples![
            example("Companions of 100", r##"{"value":100}"##).expect("100 x 1.618 = 161.8034"),
            example("Heading for 16px body text", r##"{"value":16}"##).expect("16 x 1.618 = 25.8885"),
        ])
        .aliases(aliases![alias("golden-ratio-calculator", "Golden ratio sizes")]),
        Tool::new(
            "font-pairing",
            Category::Design,
            "Curated heading and body Google Font pairs with ready @import and CSS",
            params![
                choice("mood", "Style of pairing", MOODS).default("any"),
                short("font", "Only pairs that use this font, e.g. Inter").len(1, 60).optional(),
                int("count", "How many pairs to show", 1, 30).default("5"),
                flag("shuffle", "Pick pairs in random order"),
            ],
            font_pairing,
        )
        .examples(examples![
            example("Technical pairs", r##"{"mood":"technical","count":3}"##).expect("Space Grotesk + IBM Plex Sans"),
            example("Pairs with Playfair", r##"{"font":"Playfair"}"##).expect("family=Playfair+Display:wght@700"),
            example("Two random playful pairs", r##"{"mood":"playful","shuffle":true,"count":2}"##).expect("@import url("),
        ])
        .aliases(aliases![
            alias("font-pairing-generator", "Heading and body font pairs"),
            alias("google-font-pairs", "Heading and body Google Font pairs"),
        ]),
    ]
}

fn px_rem(px: f64, root: f64) -> Value {
    json!({ "px": round(px, 3), "rem": round(px / root, 4) })
}

fn fluid_sum(fixed: &str, intercept: f64, vw: f64) -> String {
    let fluid = format!("{}vw", num(vw.abs(), 4));
    if intercept < 0.0 {
        format!("{fluid} - {fixed}")
    } else if vw < 0.0 {
        format!("{fixed} - {fluid}")
    } else {
        format!("{fixed} + {fluid}")
    }
}

fn clamp_generator(args: &Args) -> Result<Output> {
    let root = args.f64("root")?;
    let unit = args.str("unit")?;
    let scale = if unit == "rem" { root } else { 1.0 };
    let min_size = args.f64("min_size")? * scale;
    let max_size = args.f64("max_size")? * scale;
    let min_vw = args.f64("min_viewport")?;
    let max_vw = args.f64("max_viewport")?;
    if min_vw >= max_vw {
        return Err(invalid(format!(
            "`min_viewport` ({}px) must be smaller than `max_viewport` ({}px)",
            num(min_vw, 2),
            num(max_vw, 2)
        )));
    }
    if (min_size - max_size).abs() < 1e-9 {
        return Err(invalid(
            "`min_size` and `max_size` are equal, so there is nothing to scale; use the size directly",
        ));
    }
    let property = args.str("property")?.trim();
    if property.contains([':', ';', '{', '}']) {
        return Err(invalid(format!(
            "`property`: \"{property}\" is not a CSS property name"
        )));
    }
    let slope = (max_size - min_size) / (max_vw - min_vw);
    let intercept = min_size - slope * min_vw;
    let vw = slope * 100.0;
    let lower = min_size.min(max_size);
    let upper = min_size.max(max_size);
    let rem = |px: f64| format!("{}rem", num(px / root, 4));
    let preferred = fluid_sum(&rem(intercept.abs()), intercept, vw);
    let value = format!("clamp({}, {preferred}, {})", rem(lower), rem(upper));
    let preferred_px = fluid_sum(&format!("{}px", num(intercept.abs(), 4)), intercept, vw);
    let value_px = format!(
        "clamp({}px, {preferred_px}, {}px)",
        num(lower, 4),
        num(upper, 4)
    );
    let css = format!("{property}: {value};");
    let mut text = format!("{css}\n\nviewport  size\n");
    let mut table = Vec::new();
    for width in [320.0, 375.0, 414.0, 768.0, 1024.0, 1280.0, 1440.0, 1920.0] {
        let size = (intercept + slope * width).clamp(lower, upper);
        let _ = writeln!(
            text,
            "{:<9} {}px ({})",
            format!("{}px", num(width, 0)),
            num(size, 2),
            rem(size)
        );
        table
            .push(json!({ "viewport": width, "px": round(size, 3), "rem": round(size / root, 4) }));
    }
    let data = json!({
        "css": css,
        "clamp": value,
        "clamp_px": value_px,
        "slope": round(slope, 6),
        "slope_vw": round(vw, 4),
        "intercept_px": round(intercept, 4),
        "intercept_rem": round(intercept / root, 4),
        "min": px_rem(lower, root),
        "max": px_rem(upper, root),
        "sizes": table,
    });
    Ok(Output::with(text.trim_end().to_owned(), data))
}

fn type_scale(args: &Args) -> Result<Output> {
    let base = args.f64("base")?;
    let root = args.f64("root")?;
    let name = args.str("ratio")?;
    let ratio = match args.opt_f64("custom_ratio") {
        Some(value) => value,
        None => RATIOS
            .iter()
            .find(|(key, _)| *key == name)
            .map_or(1.25, |(_, value)| *value),
    };
    let prefix = check_ident("prefix", args.str("prefix")?)?;
    let up = args.int("steps_up")?;
    let down = args.int("steps_down")?;
    let mut css = String::from(":root {\n");
    let mut text = String::from("step  px       rem\n");
    let mut steps = Vec::new();
    for step in (-down..=up).rev() {
        let px = base * ratio.powi(step as i32);
        let rem = px / root;
        let _ = writeln!(css, "  --{prefix}-{step}: {}rem;", num(rem, 4));
        let _ = writeln!(text, "{step:<5} {:<8} {}", num(px, 2), num(rem, 4));
        steps.push(json!({
            "step": step,
            "name": format!("--{prefix}-{step}"),
            "px": round(px, 3),
            "rem": round(rem, 4),
        }));
    }
    css.push('}');
    let _ = write!(text, "\n{css}");
    let data = json!({
        "base": base,
        "ratio": ratio,
        "ratio_name": if args.has("custom_ratio") { "custom" } else { name },
        "steps": steps,
        "css": css,
    });
    Ok(Output::with(text, data))
}

const TAILWIND: &[f64] = &[
    0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0,
    20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0, 52.0, 56.0, 60.0, 64.0, 72.0, 80.0, 96.0,
];

fn spacing_calculator(args: &Args) -> Result<Output> {
    let base = args.f64("base")?;
    let root = args.f64("root")?;
    let method = args.str("method")?;
    let steps = args.int("steps")?;
    let ratio = args.f64("ratio")?;
    let prefix = check_ident("prefix", args.str("prefix")?)?;
    let entries: Vec<(String, f64)> = match method {
        "tailwind" => TAILWIND
            .iter()
            .map(|multiple| (num(*multiple, 1).replace('.', "-"), base * multiple))
            .collect(),
        "geometric" => (1..=steps)
            .map(|step| (step.to_string(), base * ratio.powi((step - 1) as i32)))
            .collect(),
        _ => (1..=steps)
            .map(|step| (step.to_string(), base * step as f64))
            .collect(),
    };
    let mut css = String::from(":root {\n");
    let mut text = String::from("name  px       rem\n");
    let mut items = Vec::new();
    for (key, px) in &entries {
        let _ = writeln!(css, "  --{prefix}-{key}: {}rem;", num(px / root, 4));
        let _ = writeln!(text, "{key:<5} {:<8} {}", num(*px, 2), num(px / root, 4));
        items.push(json!({
            "name": format!("--{prefix}-{key}"),
            "px": round(*px, 3),
            "rem": round(px / root, 4),
        }));
    }
    css.push('}');
    let _ = write!(text, "\n{css}");
    let data = json!({ "base": base, "method": method, "steps": items, "css": css });
    Ok(Output::with(text, data))
}

fn split_number(token: &str) -> Option<(f64, String)> {
    let index = token
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(token.len());
    let (number, unit) = token.split_at(index);
    let value = number
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())?;
    Some((value, unit.to_ascii_lowercase()))
}

fn px_to_rem(args: &Args) -> Result<Output> {
    let root = args.f64("root")?;
    let to = args.str("to")?;
    let tokens: Vec<&str> = args
        .str("values")?
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() || tokens.len() > 200 {
        return Err(invalid(format!(
            "`values` must hold 1 to 200 values, got {}",
            tokens.len()
        )));
    }
    let mut lines = Vec::new();
    let mut items = Vec::new();
    for token in tokens {
        let (value, unit) = split_number(token)
            .filter(|(_, unit)| matches!(unit.as_str(), "" | "px" | "rem" | "em"))
            .ok_or_else(|| {
                invalid(format!(
                    "`values`: \"{token}\" is not a number with an optional px, rem or em unit"
                ))
            })?;
        let unit = if unit.is_empty() {
            if to == "px" {
                "rem".to_owned()
            } else {
                "px".to_owned()
            }
        } else {
            unit
        };
        let px = if unit == "px" { value } else { value * root };
        let target = match to {
            "auto" if unit == "px" => "rem",
            "auto" => "px",
            other => other,
        };
        let result = if target == "px" { px } else { px / root };
        if !result.is_finite() || result.abs() > 1e12 {
            return Err(invalid(format!(
                "`values`: \"{token}\" is too large to convert"
            )));
        }
        let line = format!("{}{unit} = {}{target}", num(value, 4), num(result, 4));
        lines.push(line);
        items.push(json!({
            "input": token,
            "value": value,
            "unit": unit,
            "result": round(result, 4),
            "result_unit": target,
            "css": format!("{}{target}", num(result, 4)),
        }));
    }
    let data = json!({ "root": root, "items": items });
    Ok(Output::with(lines.join("\n"), data))
}

fn viewport_calculator(args: &Args) -> Result<Output> {
    let raw = args.str("value")?.trim();
    let width = args.f64("viewport_width")?;
    let height = args.f64("viewport_height")?;
    let root = args.f64("root")?;
    let (value, unit) = split_number(raw).ok_or_else(|| {
        invalid(format!(
            "`value`: \"{raw}\" is not a number with a CSS unit"
        ))
    })?;
    let min = width.min(height);
    let max = width.max(height);
    let px = match unit.as_str() {
        "" | "px" => value,
        "vw" => value * width / 100.0,
        "vh" => value * height / 100.0,
        "vmin" => value * min / 100.0,
        "vmax" => value * max / 100.0,
        "rem" | "em" => value * root,
        other => {
            return Err(invalid(format!(
                "`value`: unit \"{other}\" is not supported; use px, vw, vh, vmin, vmax or rem"
            )));
        }
    };
    if !px.is_finite() || px.abs() > 1e12 {
        return Err(invalid(format!(
            "`value`: \"{raw}\" is too large to convert"
        )));
    }
    let conversions = [
        ("px", px),
        ("rem", px / root),
        ("vw", px / width * 100.0),
        ("vh", px / height * 100.0),
        ("vmin", px / min * 100.0),
        ("vmax", px / max * 100.0),
    ];
    let mut text = format!("{raw} at a {}x{} viewport\n", num(width, 2), num(height, 2));
    let mut data = serde_json::Map::new();
    for (key, amount) in conversions {
        let _ = writeln!(text, "{key:<5} {}{key}", num(amount, 4));
        drop(data.insert(key.to_owned(), Value::from(round(amount, 4))));
    }
    drop(data.insert("input".to_owned(), Value::String(raw.to_owned())));
    drop(data.insert(
        "viewport".to_owned(),
        json!({ "width": width, "height": height }),
    ));
    Ok(Output::with(
        text.trim_end().to_owned(),
        Value::Object(data),
    ))
}

fn grid_calculator(args: &Args) -> Result<Output> {
    let container = args.f64("container")?;
    let columns = args.int("columns")?;
    let gutter = args.f64("gutter")?;
    let margin = args.f64("margin")?;
    let content = container - 2.0 * margin;
    let column = (content - gutter * (columns - 1) as f64) / columns as f64;
    if column <= 0.0 {
        return Err(invalid(format!(
            "{columns} columns with {}px gutters and {}px margins do not fit in {}px",
            num(gutter, 2),
            num(margin, 2),
            num(container, 2)
        )));
    }
    let mut text = format!(
        "column {}px, gutter {}px, content {}px\n\nspan  px         %\n",
        num(column, 3),
        num(gutter, 2),
        num(content, 2)
    );
    let mut spans = Vec::new();
    for span in 1..=columns {
        let width = column * span as f64 + gutter * (span - 1) as f64;
        let percent = width / content * 100.0;
        let _ = writeln!(text, "{span:<5} {:<10} {}%", num(width, 3), num(percent, 4));
        spans.push(json!({ "span": span, "px": round(width, 3), "percent": round(percent, 4) }));
    }
    let css = format!(
        ".container {{\n  max-width: {}px;\n  margin-inline: auto;\n  padding-inline: {}px;\n}}\n.grid {{\n  display: grid;\n  grid-template-columns: repeat({columns}, minmax(0, 1fr));\n  column-gap: {}px;\n}}",
        num(container, 2),
        num(margin, 2),
        num(gutter, 2)
    );
    let _ = write!(text, "\n{css}");
    let data = json!({
        "container": container,
        "content": round(content, 3),
        "columns": columns,
        "gutter": gutter,
        "margin": margin,
        "column": round(column, 4),
        "column_percent": round(column / content * 100.0, 4),
        "gutter_percent": round(gutter / content * 100.0, 4),
        "spans": spans,
        "css": css,
    });
    Ok(Output::with(text, data))
}

fn golden_ratio(args: &Args) -> Result<Output> {
    let value = args.f64("value")?;
    let phi = f64::midpoint(1.0, 5f64.sqrt());
    let larger = value * phi;
    let smaller = value / phi;
    let minor = value - smaller;
    let sequence: Vec<f64> = (-3..=3)
        .map(|power| round(value * phi.powi(power), 4))
        .collect();
    let text = format!(
        "{v} x 1.618 = {}\n{v} / 1.618 = {}\nSplit {v} into {} + {}\nSequence: {}",
        num(larger, 4),
        num(smaller, 4),
        num(smaller, 4),
        num(minor, 4),
        sequence
            .iter()
            .map(|item| num(*item, 4))
            .collect::<Vec<_>>()
            .join(", "),
        v = num(value, 4)
    );
    let data = json!({
        "value": value,
        "phi": phi,
        "larger": round(larger, 6),
        "smaller": round(smaller, 6),
        "split": { "major": round(smaller, 6), "minor": round(minor, 6) },
        "sequence": sequence,
    });
    Ok(Output::with(text, data))
}

struct Pair {
    heading: &'static str,
    heading_fallback: &'static str,
    heading_weight: &'static str,
    body: &'static str,
    body_fallback: &'static str,
    moods: &'static [&'static str],
}

const fn pair(
    heading: &'static str,
    heading_fallback: &'static str,
    heading_weight: &'static str,
    body: &'static str,
    body_fallback: &'static str,
    moods: &'static [&'static str],
) -> Pair {
    Pair {
        heading,
        heading_fallback,
        heading_weight,
        body,
        body_fallback,
        moods,
    }
}

const SERIF: &str = "serif";
const SANS: &str = "sans-serif";
const MONO: &str = "monospace";
const CURSIVE: &str = "cursive";

const PAIRS: &[Pair] = &[
    pair(
        "Playfair Display",
        SERIF,
        "700",
        "Source Sans 3",
        SANS,
        &["elegant", "editorial"],
    ),
    pair(
        "Montserrat",
        SANS,
        "700",
        "Merriweather",
        SERIF,
        &["modern", "classic"],
    ),
    pair(
        "Poppins",
        SANS,
        "600",
        "Lora",
        SERIF,
        &["modern", "playful"],
    ),
    pair(
        "Oswald",
        SANS,
        "600",
        "Open Sans",
        SANS,
        &["bold", "modern"],
    ),
    pair("Raleway", SANS, "700", "Roboto", SANS, &["modern"]),
    pair(
        "Libre Baskerville",
        SERIF,
        "700",
        "Source Sans 3",
        SANS,
        &["classic", "editorial"],
    ),
    pair(
        "Space Grotesk",
        SANS,
        "700",
        "IBM Plex Sans",
        SANS,
        &["technical", "modern"],
    ),
    pair("JetBrains Mono", MONO, "700", "Inter", SANS, &["technical"]),
    pair(
        "DM Serif Display",
        SERIF,
        "400",
        "DM Sans",
        SANS,
        &["editorial", "elegant"],
    ),
    pair(
        "Fraunces",
        SERIF,
        "700",
        "Manrope",
        SANS,
        &["playful", "editorial"],
    ),
    pair(
        "Abril Fatface",
        SERIF,
        "400",
        "Lato",
        SANS,
        &["bold", "editorial"],
    ),
    pair(
        "Archivo Black",
        SANS,
        "400",
        "Archivo",
        SANS,
        &["bold", "modern"],
    ),
    pair(
        "Cormorant Garamond",
        SERIF,
        "700",
        "Proza Libre",
        SANS,
        &["elegant", "classic"],
    ),
    pair("Bebas Neue", SANS, "400", "Montserrat", SANS, &["bold"]),
    pair("Fredoka", SANS, "600", "Nunito", SANS, &["playful"]),
    pair(
        "Josefin Sans",
        SANS,
        "700",
        "Lato",
        SANS,
        &["modern", "elegant"],
    ),
    pair("Syne", SANS, "700", "Inter", SANS, &["modern", "bold"]),
    pair(
        "Spectral",
        SERIF,
        "700",
        "Karla",
        SANS,
        &["editorial", "classic"],
    ),
    pair("Outfit", SANS, "700", "Work Sans", SANS, &["modern"]),
    pair(
        "EB Garamond",
        SERIF,
        "700",
        "Inter",
        SANS,
        &["classic", "elegant"],
    ),
    pair("Pacifico", CURSIVE, "400", "Quicksand", SANS, &["playful"]),
    pair(
        "Sora",
        SANS,
        "700",
        "Source Serif 4",
        SERIF,
        &["modern", "editorial"],
    ),
    pair(
        "IBM Plex Serif",
        SERIF,
        "700",
        "IBM Plex Sans",
        SANS,
        &["technical", "classic"],
    ),
    pair(
        "Roboto Slab",
        SERIF,
        "700",
        "Roboto",
        SANS,
        &["classic", "technical"],
    ),
];

fn font_pairing(args: &Args) -> Result<Output> {
    let mood = args.str("mood")?;
    let font = args.opt_str("font").map(|name| name.trim().to_lowercase());
    let count = args.usize("count")?;
    let mut matches: Vec<&Pair> = PAIRS
        .iter()
        .filter(|pair| mood == "any" || pair.moods.contains(&mood))
        .filter(|pair| {
            font.as_ref().is_none_or(|wanted| {
                pair.heading.to_lowercase().contains(wanted.as_str())
                    || pair.body.to_lowercase().contains(wanted.as_str())
            })
        })
        .collect();
    if matches.is_empty() {
        let mut known: Vec<&str> = PAIRS
            .iter()
            .flat_map(|pair| [pair.heading, pair.body])
            .collect();
        known.sort_unstable();
        known.dedup();
        return Err(invalid(format!(
            "no curated pair matches; fonts available: {}",
            known.join(", ")
        )));
    }
    if args.bool("shuffle") {
        matches.shuffle(&mut rand::rng());
    }
    let mut text = String::new();
    let mut items = Vec::new();
    for pair in matches.into_iter().take(count) {
        let family =
            |name: &str, weights: &str| format!("family={}:wght@{weights}", name.replace(' ', "+"));
        let url = format!(
            "https://fonts.googleapis.com/css2?{}&{}&display=swap",
            family(pair.heading, pair.heading_weight),
            family(pair.body, "400;700")
        );
        let import = format!("@import url('{url}');");
        let css = format!(
            "{import}\nh1, h2, h3, h4 {{\n  font-family: '{}', {};\n  font-weight: {};\n}}\nbody {{\n  font-family: '{}', {};\n}}",
            pair.heading, pair.heading_fallback, pair.heading_weight, pair.body, pair.body_fallback
        );
        let _ = write!(
            text,
            "{} + {} ({})\n{css}\n\n",
            pair.heading,
            pair.body,
            pair.moods.join(", ")
        );
        items.push(json!({
            "heading": pair.heading,
            "body": pair.body,
            "moods": pair.moods,
            "url": url,
            "link": format!("<link rel=\"stylesheet\" href=\"{}\">", url.replace('&', "&amp;")),
            "import": import,
            "css": css,
        }));
    }
    let data = json!({ "mood": mood, "count": items.len(), "pairs": items });
    Ok(Output::with(text.trim_end().to_owned(), data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{run, run_err};

    #[test]
    fn clamp_formula() {
        let output = run("clamp-generator", json!({ "min_size": 16, "max_size": 24 }));
        assert_eq!(
            output.data["clamp"],
            "clamp(1rem, 0.8239rem + 0.7512vw, 1.5rem)"
        );
        assert!(output.text.starts_with("font-size: clamp("));
        assert_eq!(output.data["sizes"][0]["px"], 16.0);
        assert_eq!(output.data["sizes"][7]["px"], 24.0);
        let output = run(
            "clamp-generator",
            json!({ "min_size": 1, "max_size": 3, "unit": "rem", "min_viewport": 320, "max_viewport": 1280 }),
        );
        assert_eq!(
            output.data["clamp"],
            "clamp(1rem, 0.3333rem + 3.3333vw, 3rem)"
        );
        let output = run(
            "clamp-generator",
            json!({ "min_size": 2.5, "max_size": 1.75, "unit": "rem" }),
        );
        assert_eq!(
            output.data["clamp"],
            "clamp(1.75rem, 2.7641rem - 1.1268vw, 2.5rem)"
        );
        let output = run(
            "clamp-generator",
            json!({ "min_size": 8, "max_size": 64, "min_viewport": 320, "max_viewport": 640 }),
        );
        assert_eq!(output.data["clamp"], "clamp(0.5rem, 17.5vw - 3rem, 4rem)");
        assert!(
            run_err(
                "clamp-generator",
                json!({ "min_size": 1, "max_size": 2, "min_viewport": 900, "max_viewport": 400 })
            )
            .contains("min_viewport")
        );
    }

    #[test]
    fn modular_scale() {
        let output = run("type-scale", json!({ "base": 16, "ratio": "major-third" }));
        let px: Vec<f64> = output.data["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| step["px"].as_f64().unwrap())
            .collect();
        assert_eq!(
            px,
            vec![48.828, 39.063, 31.25, 25.0, 20.0, 16.0, 12.8, 10.24]
        );
        assert!(output.text.contains("--step-0: 1rem;"));
        assert!(output.text.contains("--step--2: 0.64rem;"));
    }

    #[test]
    fn spacing_and_units() {
        let output = run("spacing-calculator", json!({ "method": "tailwind" }));
        assert!(output.text.contains("--space-0-5: 0.125rem;"));
        assert!(output.text.contains("--space-96: 24rem;"));
        let output = run("px-to-rem", json!({ "values": "24px, 1.5rem 12" }));
        assert_eq!(output.text, "24px = 1.5rem\n1.5rem = 24px\n12px = 0.75rem");
        let output = run(
            "px-to-rem",
            json!({ "values": "2", "to": "px", "root": 10 }),
        );
        assert_eq!(output.text, "2rem = 20px");
        assert!(run_err("px-to-rem", json!({ "values": "12pt" })).contains("12pt"));
        let output = run("viewport-calculator", json!({ "value": "72px" }));
        assert_eq!(output.data["vw"], 5.0);
        assert_eq!(output.data["vh"], 8.0);
        let output = run("viewport-calculator", json!({ "value": "10vw" }));
        assert_eq!(output.data["px"], 144.0);
    }

    #[test]
    fn grid_and_golden() {
        let output = run("grid-calculator", json!({}));
        assert_eq!(output.data["column"], 78.0);
        assert_eq!(output.data["spans"][5]["px"], 588.0);
        assert!(
            run_err(
                "grid-calculator",
                json!({ "container": 100, "columns": 48, "gutter": 10 })
            )
            .contains("do not fit")
        );
        let output = run("golden-ratio", json!({ "value": 100 }));
        assert_eq!(output.data["larger"], 161.803399);
        assert_eq!(output.data["smaller"], 61.803399);
        assert_eq!(output.data["split"]["minor"], 38.196601);
    }

    #[test]
    fn font_pairs() {
        let output = run("font-pairing", json!({ "mood": "technical", "count": 30 }));
        assert!(output.data["count"].as_u64().unwrap() >= 3);
        let output = run("font-pairing", json!({ "font": "playfair" }));
        assert_eq!(
            output.data["pairs"][0]["url"],
            "https://fonts.googleapis.com/css2?family=Playfair+Display:wght@700&family=Source+Sans+3:wght@400;700&display=swap"
        );
        assert!(
            run_err("font-pairing", json!({ "font": "Comic Sans" })).contains("fonts available")
        );
    }

    #[test]
    fn clamp_with_custom_root_and_errors() {
        let output = run(
            "clamp-generator",
            json!({ "min_size": 1, "max_size": 2, "unit": "rem", "root": 10 }),
        );
        assert_eq!(
            output.data["clamp"],
            "clamp(1rem, 0.6479rem + 0.939vw, 2rem)"
        );
        assert_eq!(
            output.data["clamp_px"],
            "clamp(10px, 6.4789px + 0.939vw, 20px)"
        );
        assert_eq!(output.data["sizes"][0]["px"], 10.0);
        assert_eq!(output.data["sizes"][3]["px"], 13.69);
        assert_eq!(output.data["min"], json!({ "px": 10.0, "rem": 1.0 }));
        assert!(
            run_err("clamp-generator", json!({ "min_size": 16, "max_size": 16 })).contains("equal")
        );
        assert!(
            run_err(
                "clamp-generator",
                json!({ "min_size": 16, "max_size": 20, "property": "color: red" })
            )
            .contains("property")
        );
        assert!(
            run_err(
                "clamp-generator",
                json!({ "min_size": 16, "max_size": 20, "min_viewport": 800, "max_viewport": 800 })
            )
            .contains("smaller")
        );
    }

    #[test]
    fn type_scale_edges() {
        let output = run(
            "type-scale",
            json!({ "base": 16, "steps_up": 1, "steps_down": 0, "custom_ratio": 2 }),
        );
        assert_eq!(output.data["ratio_name"], "custom");
        assert_eq!(
            output.data["css"],
            ":root {\n  --step-1: 2rem;\n  --step-0: 1rem;\n}"
        );
        let output = run(
            "type-scale",
            json!({ "base": 10, "ratio": "octave", "steps_up": 2, "steps_down": 1, "root": 10 }),
        );
        assert!(output.text.contains("--step-2: 4rem;"));
        assert!(output.text.contains("--step--1: 0.5rem;"));
        assert!(run_err("type-scale", json!({ "prefix": "has space" })).contains("prefix"));
    }

    #[test]
    fn spacing_methods() {
        let output = run(
            "spacing-calculator",
            json!({ "method": "tailwind", "base": 4 }),
        );
        assert_eq!(output.data["steps"].as_array().unwrap().len(), 33);
        let output = run(
            "spacing-calculator",
            json!({ "base": 6, "steps": 2, "root": 12 }),
        );
        assert_eq!(
            output.data["css"],
            ":root {\n  --space-1: 0.5rem;\n  --space-2: 1rem;\n}"
        );
        let output = run(
            "spacing-calculator",
            json!({ "method": "geometric", "base": 4, "steps": 3, "ratio": 1.5 }),
        );
        let px: Vec<f64> = output.data["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| step["px"].as_f64().unwrap())
            .collect();
        assert_eq!(px, vec![4.0, 6.0, 9.0]);
    }

    #[test]
    fn px_rem_rounding_and_units() {
        assert_eq!(
            run("px-to-rem", json!({ "values": "1px" })).text,
            "1px = 0.0625rem"
        );
        assert_eq!(
            run("px-to-rem", json!({ "values": "1px", "root": 3 })).text,
            "1px = 0.3333rem"
        );
        assert_eq!(
            run("px-to-rem", json!({ "values": "13px" })).text,
            "13px = 0.8125rem"
        );
        assert_eq!(
            run("px-to-rem", json!({ "values": "0.5em" })).text,
            "0.5em = 8px"
        );
        assert_eq!(
            run("px-to-rem", json!({ "values": "10px", "to": "px" })).text,
            "10px = 10px"
        );
        assert_eq!(
            run("px-to-rem", json!({ "values": "-8px" })).text,
            "-8px = -0.5rem"
        );
        assert_eq!(
            run("px-to-rem", json!({ "values": "24PX" })).text,
            "24px = 1.5rem"
        );
        assert_eq!(
            run(
                "px-to-rem",
                json!({ "values": "1rem;2rem", "to": "em", "root": 20 })
            )
            .text,
            "1rem = 1em\n2rem = 2em"
        );
        assert!(run_err("px-to-rem", json!({ "values": "1e309px" })).contains("1e309px"));
        assert!(
            run_err("px-to-rem", json!({ "values": "99999999999999999px" })).contains("too large")
        );
        assert!(run_err("px-to-rem", json!({ "values": ", ;" })).contains("1 to 200"));
        let many = vec!["1"; 201].join(" ");
        assert!(run_err("px-to-rem", json!({ "values": many })).contains("got 201"));
    }

    #[test]
    fn viewport_units() {
        let phone = json!({ "viewport_width": 390, "viewport_height": 844 });
        let with = |value: &str| {
            let mut args = phone.clone();
            args["value"] = json!(value);
            run("viewport-calculator", args)
        };
        assert_eq!(with("10vmin").data["px"], 39.0);
        assert_eq!(with("10vmax").data["px"], 84.4);
        assert_eq!(with("2rem").data["px"], 32.0);
        assert_eq!(with("39").data["vmin"], 10.0);
        assert!(with("390px").text.contains("vw    100vw"));
        assert!(run_err("viewport-calculator", json!({ "value": "5pt" })).contains("pt"));
        assert!(run_err("viewport-calculator", json!({ "value": "px" })).contains("CSS unit"));
        assert!(
            run_err(
                "viewport-calculator",
                json!({ "value": "99999999999999vw" })
            )
            .contains("too large")
        );
    }

    #[test]
    fn grid_edges() {
        let output = run(
            "grid-calculator",
            json!({ "container": 960, "columns": 1, "gutter": 30, "margin": 30 }),
        );
        assert_eq!(output.data["column"], 900.0);
        assert_eq!(output.data["spans"][0]["percent"], 100.0);
        let output = run(
            "grid-calculator",
            json!({ "container": 1000, "columns": 3, "gutter": 0 }),
        );
        assert_eq!(output.data["column"], 333.3333);
        assert_eq!(output.data["spans"][2]["px"], 1000.0);
        assert!(
            output
                .text
                .contains("grid-template-columns: repeat(3, minmax(0, 1fr));")
        );
        assert!(
            run_err("grid-calculator", json!({ "container": 100, "margin": 50 }))
                .contains("do not fit")
        );
    }

    #[test]
    fn golden_sequence() {
        let output = run("golden-ratio", json!({ "value": 1 }));
        assert_eq!(
            output.data["larger"],
            (std::f64::consts::GOLDEN_RATIO * 1e6).round() / 1e6
        );
        assert_eq!(
            output.data["sequence"],
            json!([0.2361, 0.382, 0.618, 1.0, 1.618, 2.618, 4.2361])
        );
        assert!(
            output
                .text
                .starts_with("1 x 1.618 = 1.618\n1 / 1.618 = 0.618")
        );
        let output = run("golden-ratio", json!({ "value": 1e12 }));
        assert_eq!(output.data["larger"], 1_618_033_988_749.895);
    }

    #[test]
    fn font_pair_filters() {
        let output = run("font-pairing", json!({ "font": "inter", "count": 30 }));
        let pairs = output.data["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 3);
        assert!(pairs.iter().all(|pair| pair["body"] == "Inter"));
        let output = run("font-pairing", json!({ "mood": "playful", "count": 1 }));
        assert_eq!(output.data["count"], 1);
        assert_eq!(output.data["pairs"][0]["heading"], "Poppins");
        assert!(
            output.data["pairs"][0]["link"]
                .as_str()
                .unwrap()
                .contains("&amp;family=Lora")
        );
        let shuffled = run("font-pairing", json!({ "shuffle": true, "count": 30 }));
        assert_eq!(shuffled.data["count"], 24);
        assert!(
            run_err(
                "font-pairing",
                json!({ "mood": "technical", "font": "Pacifico" })
            )
            .contains("no curated pair")
        );
    }
}
