use std::fmt::Write as _;

use anyhow::Result;
use csscolorparser::{Color, NAMED_COLORS};
use rand::Rng as _;
use serde_json::{Value, json};

use super::{check_ident, clamped, hex, invalid, num, parse_color, round};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "color-tools",
            Category::Design,
            "Convert any CSS color to hex, rgb, hsl, hsv, hwb, cmyk, lab, lch, oklab and oklch, with the nearest named color",
            params![
                short(
                    "color",
                    "Any CSS color: #hex, rgb(), hsl(), hwb(), lab(), lch(), oklab(), oklch(), a named color, or cmyk(c, m, y, k)"
                )
                .len(1, 200)
                .pos()
            ],
            color_tools,
        )
        .examples(examples![
            example("Hex to every format", r##"{"color":"#3b82f6"}"##).expect("rgb(59 130 246)"),
            example("Name an hsl() color", r##"{"color":"hsl(0 100% 50%)"}"##).expect("red (exact)"),
            example("From CMYK print values", r##"{"color":"cmyk(0%, 100%, 100%, 0%)"}"##).expect("#ff0000"),
        ])
        .aliases(aliases![
            alias("color-converter", "Convert a color between every CSS color format"),
            alias("hex-to-rgb", "Convert a hex color to rgb()"),
            alias("rgb-to-hex", "Convert rgb() to a hex color"),
            alias("hex-to-hsl", "Convert a hex color to hsl()"),
            alias("hsl-to-hex", "Convert hsl() to a hex color"),
            alias("rgb-to-hsl", "Convert rgb() to hsl()"),
            alias("hex-to-cmyk", "Convert a hex color to CMYK percentages"),
            alias("cmyk-to-hex", "Convert CMYK values to a hex color"),
            alias("hex-to-oklch", "Convert a hex color to oklch()"),
            alias("color-name-finder", "Find the nearest CSS named color"),
            alias("color-picker", "Inspect a color in every format"),
        ]),
        Tool::new(
            "contrast-checker",
            Category::Design,
            "WCAG 2 contrast ratio of two colors with AA and AAA results, and a passing color suggestion",
            params![
                short("foreground", "Text color, any CSS color").len(1, 200).pos(),
                short("background", "Background color, any CSS color")
                    .len(1, 200)
                    .default("#ffffff"),
                choice(
                    "target",
                    "Level the suggested color must reach",
                    &["aa", "aa-large", "aaa", "aaa-large"]
                )
                .default("aa"),
            ],
            contrast_checker,
        )
        .examples(examples![
            example("Black on white", r##"{"foreground":"#000000","background":"#ffffff"}"##).expect("Contrast ratio 21:1"),
            example("Gray text that just fails AA", r##"{"foreground":"#777777","background":"#ffffff"}"##).expect("Contrast ratio 4.48:1"),
            example("Blue on navy for AAA", r##"{"foreground":"#3b82f6","background":"#0f172a","target":"aaa"}"##).expect("Suggested foreground for AAA"),
        ])
        .aliases(aliases![
            alias("color-contrast-checker", "Check text and background contrast"),
            alias("wcag-contrast-checker", "WCAG AA and AAA contrast check"),
            alias("accessible-color", "Find an accessible text color"),
        ]),
        Tool::new(
            "palette-generator",
            Category::Design,
            "Build color harmonies, tints, shades or a 50 to 950 scale from one color, as hex and CSS variables",
            params![
                short("color", "Base color, any CSS color").len(1, 200).pos(),
                choice("scheme", "Kind of palette", SCHEMES).default("scale"),
                int(
                    "count",
                    "Colors for analogous, monochromatic, tints and shades",
                    2,
                    12
                )
                .default("5"),
                short("name", "CSS variable prefix, e.g. brand gives --brand-500")
                    .len(1, 40)
                    .default("color"),
            ],
            palette_generator,
        )
        .examples(examples![
            example("Tailwind-style scale", r##"{"color":"#3b82f6","name":"brand"}"##).expect("--brand-500: #3b82f6;"),
            example("Complementary pair", r##"{"color":"#ff0000","scheme":"complementary"}"##).expect("#ff0000 #00ffff"),
            example("Four tints", r##"{"color":"#000080","scheme":"tints","count":4}"##).expect("#8080c0"),
        ])
        .aliases(aliases![
            alias("color-palette-generator", "Generate a color palette from one color"),
            alias("color-scale-generator", "A 50 to 950 color scale as CSS variables")
                .preset(&[("scheme", "scale")]),
            alias("tailwind-color-generator", "A Tailwind-style 50 to 950 shade scale")
                .preset(&[("scheme", "scale")]),
            alias("complementary-colors", "The complementary color")
                .preset(&[("scheme", "complementary")]),
            alias("analogous-colors", "Neighboring hues on the color wheel")
                .preset(&[("scheme", "analogous")]),
            alias("triadic-colors", "Three evenly spaced hues").preset(&[("scheme", "triadic")]),
            alias("tetradic-colors", "Four hues forming a rectangle")
                .preset(&[("scheme", "tetradic")]),
            alias("split-complementary-colors", "Base plus the two hues beside its complement")
                .preset(&[("scheme", "split-complementary")]),
            alias("monochromatic-colors", "One hue at several lightness levels")
                .preset(&[("scheme", "monochromatic")]),
            alias("tint-generator", "Mix a color toward white").preset(&[("scheme", "tints")]),
            alias("shade-generator", "Mix a color toward black").preset(&[("scheme", "shades")]),
        ]),
        Tool::new(
            "random-color",
            Category::Design,
            "Generate random colors from a secure random source",
            params![
                int("count", "How many colors", 1, 100).default("1"),
                choice("format", "Output format", &["hex", "rgb", "hsl", "oklch"]).default("hex"),
                choice(
                    "mood",
                    "Restrict the colors to a look",
                    &["any", "pastel", "vivid", "dark", "light", "gray"]
                )
                .default("any"),
            ],
            random_color,
        )
        .examples(examples![
            example("Five pastel colors", r##"{"count":5,"mood":"pastel"}"##).expect("#"),
            example("Three colors as oklch()", r##"{"count":3,"format":"oklch"}"##).expect("oklch("),
        ])
        .aliases(aliases![alias("random-color-generator", "Random hex colors")]),
    ]
}

const SCHEMES: &[&str] = &[
    "scale",
    "complementary",
    "analogous",
    "triadic",
    "tetradic",
    "square",
    "split-complementary",
    "monochromatic",
    "tints",
    "shades",
];

fn parse_unit(raw: &str) -> Option<(f64, bool)> {
    let raw = raw.trim();
    if let Some(number) = raw.strip_suffix('%') {
        number
            .trim()
            .parse::<f64>()
            .ok()
            .map(|value| (value / 100.0, true))
    } else {
        raw.parse::<f64>().ok().map(|value| (value, false))
    }
}

fn parse_cmyk(raw: &str) -> Option<Result<Color>> {
    let lower = raw.trim().to_ascii_lowercase();
    let inner = lower
        .strip_prefix("device-cmyk(")
        .or_else(|| lower.strip_prefix("cmyk("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect();
    let error = || {
        invalid(format!(
            "`color`: \"{}\" must be cmyk(c, m, y, k) with four values as percentages (76%) or fractions (0.76)",
            raw.trim()
        ))
    };
    if parts.len() != 4 {
        return Some(Err(error()));
    }
    let mut values = Vec::with_capacity(4);
    for part in &parts {
        let Some(value) = parse_unit(part) else {
            return Some(Err(error()));
        };
        values.push(value);
    }
    let plain_percent = values
        .iter()
        .any(|(value, percent)| !percent && *value > 1.0);
    let scaled: Vec<f64> = values
        .iter()
        .map(|(value, percent)| {
            if !percent && plain_percent {
                value / 100.0
            } else {
                *value
            }
        })
        .collect();
    if scaled.iter().any(|value| !(0.0..=1.0).contains(value)) {
        return Some(Err(error()));
    }
    let [c, m, y, k] = [scaled[0], scaled[1], scaled[2], scaled[3]];
    Some(Ok(Color::new(
        ((1.0 - c) * (1.0 - k)) as f32,
        ((1.0 - m) * (1.0 - k)) as f32,
        ((1.0 - y) * (1.0 - k)) as f32,
        1.0,
    )))
}

fn parse_any(name: &str, raw: &str) -> Result<Color> {
    match parse_cmyk(raw) {
        Some(result) => result,
        None => parse_color(name, raw),
    }
}

fn in_gamut(color: &Color) -> bool {
    [color.r, color.g, color.b]
        .iter()
        .all(|channel| (-0.0005..=1.0005).contains(channel))
}

fn hue(radians: f32, chroma: f64) -> f64 {
    if chroma < 1e-4 {
        return 0.0;
    }
    let degrees = (radians as f64).to_degrees();
    round(degrees.rem_euclid(360.0), 2) % 360.0
}

fn cmyk(color: &Color) -> [f64; 4] {
    let [r, g, b, _] = color.to_rgba8();
    let [r, g, b] = [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0];
    let k = 1.0 - r.max(g).max(b);
    if k >= 1.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [
        (1.0 - r - k) / (1.0 - k),
        (1.0 - g - k) / (1.0 - k),
        (1.0 - b - k) / (1.0 - k),
        k,
    ]
}

fn oklab_of(color: &Color) -> [f64; 3] {
    let [l, a, b, _] = color.to_oklaba();
    [l as f64, a as f64, b as f64]
}

fn nearest_name(color: &Color) -> (&'static str, [u8; 3], f64) {
    let target = oklab_of(color);
    let mut best = ("black", [0u8, 0, 0], f64::MAX);
    for (name, rgb) in NAMED_COLORS.entries() {
        let candidate = oklab_of(&Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255));
        let distance = target
            .iter()
            .zip(candidate.iter())
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        if distance < best.2 {
            best = (name.as_str(), *rgb, distance);
        }
    }
    best
}

fn alpha_suffix(alpha: f64) -> String {
    if alpha < 1.0 {
        format!(" / {}", num(alpha, 3))
    } else {
        String::new()
    }
}

fn css_rgb(color: &Color) -> String {
    let [r, g, b, _] = clamped(color).to_rgba8();
    format!("rgb({r} {g} {b}{})", alpha_suffix(color.a as f64))
}

fn css_hsl(color: &Color) -> String {
    let [h, s, l, a] = color.to_hsla();
    format!(
        "hsl({} {}% {}%{})",
        num(h as f64, 1),
        num(s as f64 * 100.0, 1),
        num(l as f64 * 100.0, 1),
        alpha_suffix(a as f64)
    )
}

fn css_oklch(color: &Color) -> String {
    let [l, c, h, a] = color.to_oklcha();
    format!(
        "oklch({}% {} {}{})",
        num(l as f64 * 100.0, 2),
        num(c as f64, 4),
        num(hue(h, c as f64), 2),
        alpha_suffix(a as f64)
    )
}

fn describe(color: &Color) -> Value {
    let color = clamped(color);
    let alpha = round(color.a as f64, 3);
    let [r, g, b, _] = color.to_rgba8();
    let [h, s, l, _] = color.to_hsla();
    let [hv, sv, vv, _] = color.to_hsva();
    let [hw, ww, bw, _] = color.to_hwba();
    let [c, m, y, k] = cmyk(&color);
    let [lab_l, lab_a, lab_b, _] = color.to_laba();
    let [lch_l, lch_c, lch_h, _] = color.to_lcha();
    let [ok_l, ok_a, ok_b, _] = color.to_oklaba();
    let [okc_l, okc_c, okc_h, _] = color.to_oklcha();
    let (name, name_rgb, distance) = nearest_name(&color);
    let suffix = alpha_suffix(alpha);
    let css = json!({
        "hex": hex(&color),
        "rgb": css_rgb(&color),
        "hsl": css_hsl(&color),
        "hsv": format!("hsv({} {}% {}%)", num(hv as f64, 1), num(sv as f64 * 100.0, 1), num(vv as f64 * 100.0, 1)),
        "hwb": format!("hwb({} {}% {}%{suffix})", num(hw as f64, 1), num(ww as f64 * 100.0, 1), num(bw as f64 * 100.0, 1)),
        "cmyk": format!("cmyk({}%, {}%, {}%, {}%)", num(c * 100.0, 1), num(m * 100.0, 1), num(y * 100.0, 1), num(k * 100.0, 1)),
        "lab": format!("lab({}% {} {}{suffix})", num(lab_l as f64, 2), num(lab_a as f64, 2), num(lab_b as f64, 2)),
        "lch": format!("lch({}% {} {}{suffix})", num(lch_l as f64, 2), num(lch_c as f64, 2), num(hue(lch_h, lch_c as f64), 2)),
        "oklab": format!("oklab({}% {} {}{suffix})", num(ok_l as f64 * 100.0, 2), num(ok_a as f64, 4), num(ok_b as f64, 4)),
        "oklch": css_oklch(&color),
    });
    json!({
        "hex": hex(&color),
        "alpha": alpha,
        "rgb": { "r": r, "g": g, "b": b },
        "hsl": { "h": round(h as f64, 2), "s": round(s as f64 * 100.0, 2), "l": round(l as f64 * 100.0, 2) },
        "hsv": { "h": round(hv as f64, 2), "s": round(sv as f64 * 100.0, 2), "v": round(vv as f64 * 100.0, 2) },
        "hwb": { "h": round(hw as f64, 2), "w": round(ww as f64 * 100.0, 2), "b": round(bw as f64 * 100.0, 2) },
        "cmyk": { "c": round(c * 100.0, 2), "m": round(m * 100.0, 2), "y": round(y * 100.0, 2), "k": round(k * 100.0, 2) },
        "lab": { "l": round(lab_l as f64, 3), "a": round(lab_a as f64, 3), "b": round(lab_b as f64, 3) },
        "lch": { "l": round(lch_l as f64, 3), "c": round(lch_c as f64, 3), "h": hue(lch_h, lch_c as f64) },
        "oklab": { "l": round(ok_l as f64, 4), "a": round(ok_a as f64, 4), "b": round(ok_b as f64, 4) },
        "oklch": { "l": round(okc_l as f64, 4), "c": round(okc_c as f64, 4), "h": hue(okc_h, okc_c as f64) },
        "luminance": round(luminance(&color), 4),
        "name": {
            "nearest": name,
            "hex": format!("#{:02x}{:02x}{:02x}", name_rgb[0], name_rgb[1], name_rgb[2]),
            "exact": distance < 1e-6,
            "distance": round(distance, 4),
        },
        "css": css,
    })
}

fn color_tools(args: &Args) -> Result<Output> {
    let raw = args.str("color")?;
    let parsed = parse_any("color", raw)?;
    let gamut = in_gamut(&parsed);
    let mut data = describe(&parsed);
    let mut text = String::new();
    if let Some(css) = data["css"].as_object() {
        for (key, value) in css {
            let _ = writeln!(text, "{key:<6} {}", value.as_str().unwrap_or_default());
        }
    }
    let name = &data["name"];
    let _ = writeln!(
        text,
        "name   {}{}",
        name["nearest"].as_str().unwrap_or_default(),
        if name["exact"].as_bool().unwrap_or_default() {
            " (exact)".to_owned()
        } else {
            format!(" (nearest, {})", name["hex"].as_str().unwrap_or_default())
        }
    );
    if !gamut {
        text.push_str(
            "note   the input is outside sRGB and was clipped to the nearest sRGB color\n",
        );
    }
    if let Some(object) = data.as_object_mut() {
        drop(object.insert("input".to_owned(), Value::String(raw.trim().to_owned())));
        drop(object.insert("in_gamut".to_owned(), Value::Bool(gamut)));
    }
    Ok(Output::with(text.trim_end().to_owned(), data))
}

fn linear(channel: u8) -> f64 {
    let value = channel as f64 / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: &Color) -> f64 {
    let [r, g, b, _] = clamped(color).to_rgba8();
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

pub(super) fn ratio(a: &Color, b: &Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn over(top: &Color, bottom: &Color) -> Color {
    let alpha = top.a.clamp(0.0, 1.0);
    let mix = |t: f32, b: f32| t * alpha + b * (1.0 - alpha);
    Color::new(
        mix(top.r, bottom.r),
        mix(top.g, bottom.g),
        mix(top.b, bottom.b),
        1.0,
    )
}

fn target_ratio(target: &str) -> f64 {
    match target {
        "aaa" => 7.0,
        "aa" | "aaa-large" => 4.5,
        _ => 3.0,
    }
}

fn search_lightness(
    foreground: &Color,
    background: &Color,
    goal: f64,
    darker: bool,
) -> Option<Color> {
    let [h, s, l, _] = foreground.to_hsla();
    let end = if darker { 0.0f32 } else { 1.0 };
    let candidate = |lightness: f32| Color::from_hsla(h, s, lightness, 1.0);
    if ratio(&candidate(end), background) < goal {
        return None;
    }
    let (mut near, mut far) = (l, end);
    for _ in 0..40 {
        let mid = f32::midpoint(near, far);
        if ratio(&candidate(mid), background) >= goal {
            far = mid;
        } else {
            near = mid;
        }
    }
    let mut found = candidate(far);
    let [r, g, b, _] = found.to_rgba8();
    found = Color::from_rgba8(r, g, b, 255);
    let step: i16 = if darker { -1 } else { 1 };
    let mut guard = 0;
    while ratio(&found, background) < goal && guard < 255 {
        let [r, g, b, _] = found.to_rgba8();
        let shift = |c: u8| (c as i16 + step).clamp(0, 255) as u8;
        found = Color::from_rgba8(shift(r), shift(g), shift(b), 255);
        guard += 1;
    }
    (ratio(&found, background) >= goal).then_some(found)
}

fn contrast_checker(args: &Args) -> Result<Output> {
    let background_raw = parse_color("background", args.str("background")?)?;
    let background = over(&background_raw, &Color::new(1.0, 1.0, 1.0, 1.0));
    let foreground_raw = parse_color("foreground", args.str("foreground")?)?;
    let foreground = over(&foreground_raw, &background);
    let value = ratio(&foreground, &background);
    let target = args.str("target")?;
    let goal = target_ratio(target);
    let checks = [
        ("aa_normal", "AA normal text", 4.5),
        ("aa_large", "AA large text", 3.0),
        ("aaa_normal", "AAA normal text", 7.0),
        ("aaa_large", "AAA large text", 4.5),
        ("ui_components", "UI components and graphics", 3.0),
    ];
    let mut text = format!(
        "Contrast ratio {}:1 ({} on {})\n",
        num(value, 2),
        hex(&foreground),
        hex(&background)
    );
    let mut results = serde_json::Map::new();
    for (key, label, need) in checks {
        let pass = value >= need;
        let _ = writeln!(
            text,
            "{label:<27} {} (needs {}:1)",
            if pass { "pass" } else { "fail" },
            num(need, 1)
        );
        drop(results.insert(key.to_owned(), Value::Bool(pass)));
    }
    let suggestion = if value >= goal {
        Value::Null
    } else {
        let options: Vec<(Color, &str)> = [(true, "darker"), (false, "lighter")]
            .into_iter()
            .filter_map(|(darker, label)| {
                search_lightness(&foreground, &background, goal, darker).map(|color| (color, label))
            })
            .collect();
        let start = foreground.to_hsla()[2];
        let best = options.into_iter().min_by(|a, b| {
            let da = (a.0.to_hsla()[2] - start).abs();
            let db = (b.0.to_hsla()[2] - start).abs();
            da.total_cmp(&db)
        });
        let (color, direction) = best.unwrap_or_else(|| {
            let black = Color::new(0.0, 0.0, 0.0, 1.0);
            let white = Color::new(1.0, 1.0, 1.0, 1.0);
            if ratio(&black, &background) >= ratio(&white, &background) {
                (black, "fallback")
            } else {
                (white, "fallback")
            }
        });
        let reached = ratio(&color, &background);
        if direction == "fallback" {
            let _ = writeln!(
                text,
                "No shade of this hue reaches {}; use {} ({}:1)",
                target.to_ascii_uppercase(),
                hex(&color),
                num(reached, 2)
            );
        } else {
            let _ = writeln!(
                text,
                "Suggested foreground for {}: {} ({direction}, {}:1)",
                target.to_ascii_uppercase(),
                hex(&color),
                num(reached, 2)
            );
        }
        json!({
            "hex": hex(&color),
            "direction": direction,
            "ratio": round(reached, 2),
        })
    };
    let data = json!({
        "foreground": hex(&foreground),
        "background": hex(&background),
        "ratio": round(value, 2),
        "ratio_exact": round(value, 4),
        "foreground_luminance": round(luminance(&foreground), 4),
        "background_luminance": round(luminance(&background), 4),
        "results": results,
        "target": target,
        "target_ratio": goal,
        "suggestion": suggestion,
    });
    Ok(Output::with(text.trim_end().to_owned(), data))
}

fn rotate(color: &Color, degrees: f64) -> Color {
    let [h, s, l, a] = color.to_hsla();
    Color::from_hsla(((h as f64 + degrees).rem_euclid(360.0)) as f32, s, l, a)
}

const SCALE_STEPS: [(u32, f64, f64); 11] = [
    (50, 0.971, 0.14),
    (100, 0.936, 0.3),
    (200, 0.885, 0.55),
    (300, 0.808, 0.8),
    (400, 0.704, 0.95),
    (500, 0.637, 1.0),
    (600, 0.577, 0.97),
    (700, 0.505, 0.87),
    (800, 0.444, 0.74),
    (900, 0.396, 0.6),
    (950, 0.282, 0.45),
];

fn fit_oklch(l: f64, c: f64, h: f64) -> Color {
    let make = |chroma: f64| Color::from_oklcha(l as f32, chroma as f32, h as f32, 1.0);
    if in_gamut(&make(c)) {
        return clamped(&make(c));
    }
    let (mut low, mut high) = (0.0, c);
    for _ in 0..30 {
        let mid = f64::midpoint(low, high);
        if in_gamut(&make(mid)) {
            low = mid;
        } else {
            high = mid;
        }
    }
    clamped(&make(low))
}

fn scale(base: &Color) -> (Vec<(String, Color)>, u32) {
    let [l, c, h, _] = base.to_oklcha();
    let (l, c, h) = (l as f64, c as f64, h as f64);
    let anchor = SCALE_STEPS
        .iter()
        .min_by(|a, b| (a.1 - l).abs().total_cmp(&(b.1 - l).abs()))
        .map_or(500, |step| step.0);
    let colors = SCALE_STEPS
        .iter()
        .map(|(step, lightness, factor)| {
            let color = if *step == anchor {
                clamped(base)
            } else {
                fit_oklch(*lightness, c * factor, h)
            };
            (step.to_string(), color)
        })
        .collect();
    (colors, anchor)
}

fn palette(base: &Color, scheme: &str, count: usize) -> Vec<(String, Color)> {
    let base = Color::new(base.r, base.g, base.b, 1.0);
    let hues = |offsets: &[f64]| -> Vec<(String, Color)> {
        offsets
            .iter()
            .enumerate()
            .map(|(index, offset)| ((index + 1).to_string(), rotate(&base, *offset)))
            .collect()
    };
    let numbered = |colors: Vec<Color>| -> Vec<(String, Color)> {
        colors
            .into_iter()
            .enumerate()
            .map(|(index, color)| ((index + 1).to_string(), clamped(&color)))
            .collect()
    };
    match scheme {
        "complementary" => hues(&[0.0, 180.0]),
        "triadic" => hues(&[0.0, 120.0, 240.0]),
        "tetradic" => hues(&[0.0, 60.0, 180.0, 240.0]),
        "square" => hues(&[0.0, 90.0, 180.0, 270.0]),
        "split-complementary" => hues(&[0.0, 150.0, 210.0]),
        "analogous" => {
            let offsets: Vec<f64> = (0..count)
                .map(|index| (index as f64 - (count as f64 - 1.0) / 2.0) * 30.0)
                .collect();
            hues(&offsets)
        }
        "monochromatic" => {
            let [h, s, _, _] = base.to_hsla();
            numbered(
                (0..count)
                    .map(|index| {
                        let lightness = 0.9 - 0.75 * index as f64 / (count as f64 - 1.0);
                        Color::from_hsla(h, s, lightness as f32, 1.0)
                    })
                    .collect(),
            )
        }
        "tints" | "shades" => {
            let toward = if scheme == "tints" {
                Color::new(1.0, 1.0, 1.0, 1.0)
            } else {
                Color::new(0.0, 0.0, 0.0, 1.0)
            };
            numbered(
                (0..count)
                    .map(|index| base.interpolate_rgb(&toward, index as f32 / count as f32))
                    .collect(),
            )
        }
        _ => scale(&base).0,
    }
}

fn palette_generator(args: &Args) -> Result<Output> {
    let base = parse_color("color", args.str("color")?)?;
    let scheme = args.str("scheme")?;
    let count = args.usize("count")?;
    let name = check_ident("name", args.str("name")?)?;
    let colors = palette(&base, scheme, count);
    let mut css = String::from(":root {\n");
    let mut items = Vec::new();
    for (key, color) in &colors {
        let _ = writeln!(css, "  --{name}-{key}: {};", hex(color));
        items.push(json!({
            "name": format!("--{name}-{key}"),
            "step": key,
            "hex": hex(color),
            "rgb": css_rgb(color),
            "hsl": css_hsl(color),
            "oklch": css_oklch(color),
        }));
    }
    css.push('}');
    let swatches: Vec<String> = colors.iter().map(|(_, color)| hex(color)).collect();
    let mut data = json!({
        "base": hex(&base),
        "scheme": scheme,
        "colors": swatches,
        "items": items,
        "css": css,
    });
    if scheme == "scale" {
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("base_step".to_owned(), Value::from(scale(&base).1)));
        }
    }
    let text = format!("{}\n\n{css}", swatches.join(" "));
    Ok(Output::with(text, data))
}

fn random_color(args: &Args) -> Result<Output> {
    let count = args.usize("count")?;
    let format = args.str("format")?;
    let mood = args.str("mood")?;
    let mut rng = rand::rng();
    let mut colors = Vec::with_capacity(count);
    for _ in 0..count {
        let h: f32 = rng.random_range(0.0..360.0);
        let color = match mood {
            "pastel" => Color::from_hsla(
                h,
                rng.random_range(0.5..0.9),
                rng.random_range(0.78..0.9),
                1.0,
            ),
            "vivid" => Color::from_hsla(
                h,
                rng.random_range(0.8..1.0),
                rng.random_range(0.45..0.6),
                1.0,
            ),
            "dark" => Color::from_hsla(
                h,
                rng.random_range(0.3..0.9),
                rng.random_range(0.08..0.3),
                1.0,
            ),
            "light" => Color::from_hsla(
                h,
                rng.random_range(0.3..0.9),
                rng.random_range(0.75..0.95),
                1.0,
            ),
            "gray" => {
                let level: u8 = rng.random();
                Color::from_rgba8(level, level, level, 255)
            }
            _ => {
                let [r, g, b]: [u8; 3] = rng.random();
                Color::from_rgba8(r, g, b, 255)
            }
        };
        let [r, g, b, _] = color.to_rgba8();
        colors.push(Color::from_rgba8(r, g, b, 255));
    }
    let shown: Vec<String> = colors
        .iter()
        .map(|color| match format {
            "rgb" => css_rgb(color),
            "hsl" => css_hsl(color),
            "oklch" => css_oklch(color),
            _ => hex(color),
        })
        .collect();
    let hexes: Vec<String> = colors.iter().map(hex).collect();
    let data = json!({ "colors": shown, "hex": hexes, "format": format, "mood": mood });
    Ok(Output::with(shown.join("\n"), data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{run, run_err};
    use super::*;

    #[test]
    fn converts_formats() {
        let output = run("color-tools", json!({ "color": "#ff0000" }));
        assert_eq!(output.data["hex"], "#ff0000");
        assert_eq!(output.data["hsl"]["h"], 0.0);
        assert_eq!(output.data["css"]["hsl"], "hsl(0 100% 50%)");
        assert_eq!(output.data["css"]["cmyk"], "cmyk(0%, 100%, 100%, 0%)");
        assert_eq!(output.data["name"]["nearest"], "red");
        assert_eq!(output.data["name"]["exact"], true);
        let l = output.data["oklch"]["l"].as_f64().unwrap();
        let c = output.data["oklch"]["c"].as_f64().unwrap();
        let h = output.data["oklch"]["h"].as_f64().unwrap();
        assert!((l - 0.628).abs() < 0.001, "{l}");
        assert!((c - 0.2577).abs() < 0.001, "{c}");
        assert!((h - 29.23).abs() < 0.05, "{h}");
        let lab_l = output.data["lab"]["l"].as_f64().unwrap();
        assert!((lab_l - 54.29).abs() < 0.1, "{lab_l}");
    }

    #[test]
    fn hex_hsl_round_trip() {
        for raw in ["#3b82f6", "#10b981", "#777777", "#f59e0b", "#7c3aed"] {
            let hsl = run("color-tools", json!({ "color": raw })).data["css"]["hsl"]
                .as_str()
                .unwrap()
                .to_owned();
            let back = run("color-tools", json!({ "color": hsl }));
            assert_eq!(back.data["hex"], raw, "{hsl}");
        }
    }

    #[test]
    fn parses_cmyk_and_bare_hex() {
        let output = run(
            "color-tools",
            json!({ "color": "cmyk(0%, 100%, 100%, 0%)" }),
        );
        assert_eq!(output.data["hex"], "#ff0000");
        let output = run("color-tools", json!({ "color": "cmyk(0, 0, 0, 1)" }));
        assert_eq!(output.data["hex"], "#000000");
        let output = run("color-tools", json!({ "color": "3b82f6" }));
        assert_eq!(output.data["rgb"]["b"], 246);
        assert!(run_err("color-tools", json!({ "color": "cmyk(1, 2)" })).contains("cmyk"));
        assert!(run_err("color-tools", json!({ "color": "notacolor" })).contains("CSS color"));
    }

    #[test]
    fn wcag_contrast() {
        let output = run(
            "contrast-checker",
            json!({ "foreground": "#777", "background": "#fff" }),
        );
        assert_eq!(output.data["ratio"], 4.48);
        assert_eq!(output.data["results"]["aa_normal"], false);
        assert_eq!(output.data["results"]["aa_large"], true);
        let suggestion = output.data["suggestion"]["hex"].as_str().unwrap();
        let check = run("contrast-checker", json!({ "foreground": suggestion }));
        assert!(check.data["ratio_exact"].as_f64().unwrap() >= 4.5);
        assert_eq!(output.data["suggestion"]["direction"], "darker");
        let output = run(
            "contrast-checker",
            json!({ "foreground": "black", "background": "white" }),
        );
        assert_eq!(output.data["ratio"], 21.0);
        assert!(output.data["suggestion"].is_null());
    }

    #[test]
    fn palettes() {
        let output = run(
            "palette-generator",
            json!({ "color": "#ff0000", "scheme": "complementary" }),
        );
        assert_eq!(output.data["colors"], json!(["#ff0000", "#00ffff"]));
        let output = run(
            "palette-generator",
            json!({ "color": "#ff0000", "scheme": "triadic" }),
        );
        assert_eq!(
            output.data["colors"],
            json!(["#ff0000", "#00ff00", "#0000ff"])
        );
        let output = run(
            "palette-generator",
            json!({ "color": "#3b82f6", "scheme": "scale", "name": "brand" }),
        );
        let colors = output.data["colors"].as_array().unwrap();
        assert_eq!(colors.len(), 11);
        assert!(output.text.contains("--brand-50: "));
        assert!(output.text.contains("--brand-950: "));
        let step = output.data["base_step"].as_u64().unwrap();
        assert!(output.text.contains(&format!("--brand-{step}: #3b82f6;")));
        let lightness: Vec<f64> = colors
            .iter()
            .map(|c| parse_color("c", c.as_str().unwrap()).unwrap().to_oklaba()[0] as f64)
            .collect();
        assert!(lightness.windows(2).all(|pair| pair[0] > pair[1]));
        let output = run(
            "palette-generator",
            json!({ "color": "#000080", "scheme": "tints", "count": 4 }),
        );
        assert_eq!(output.data["colors"][0], "#000080");
        assert_eq!(output.data["colors"][2], "#8080c0");
    }

    #[test]
    fn random_colors() {
        let output = run("random-color", json!({ "count": 5, "mood": "pastel" }));
        let colors = output.data["colors"].as_array().unwrap();
        assert_eq!(colors.len(), 5);
        for color in colors {
            let parsed = parse_color("c", color.as_str().unwrap()).unwrap();
            assert!(parsed.to_hsla()[2] > 0.7);
        }
    }

    fn hex_of(raw: &str) -> String {
        run("color-tools", json!({ "color": raw })).data["hex"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn parses_every_hex_length() {
        assert_eq!(hex_of("#f00"), "#ff0000");
        assert_eq!(hex_of("#f008"), "#ff000088");
        assert_eq!(hex_of("#3b82f6"), "#3b82f6");
        assert_eq!(hex_of("#3b82f680"), "#3b82f680");
        assert_eq!(hex_of("  #FFF  "), "#ffffff");
        assert_eq!(hex_of("fff"), "#ffffff");
        assert_eq!(hex_of("3b82f680"), "#3b82f680");
        let output = run("color-tools", json!({ "color": "#3b82f680" }));
        assert_eq!(output.data["alpha"], 0.502);
        assert_eq!(output.data["css"]["rgb"], "rgb(59 130 246 / 0.502)");
        assert!(run_err("color-tools", json!({ "color": "#12345" })).contains("CSS color"));
        assert!(run_err("color-tools", json!({ "color": "ff" })).contains("CSS color"));
    }

    #[test]
    fn parses_functional_syntaxes() {
        assert_eq!(hex_of("rgb(59, 130, 246)"), "#3b82f6");
        assert_eq!(hex_of("rgb(59 130 246)"), "#3b82f6");
        assert_eq!(hex_of("rgba(59, 130, 246, 0.5)"), "#3b82f680");
        assert_eq!(hex_of("rgb(59 130 246 / 50%)"), "#3b82f680");
        assert_eq!(hex_of("rgb(100% 0% 0%)"), "#ff0000");
        assert_eq!(hex_of("hsl(217 91% 60%)"), "#3c83f6");
        assert_eq!(hex_of("hsl(217, 91%, 60%)"), "#3c83f6");
        assert_eq!(hex_of("hsla(0, 100%, 50%, 0.5)"), "#ff000080");
        assert_eq!(hex_of("hwb(0 0% 0%)"), "#ff0000");
        assert_eq!(hex_of("hwb(120 0% 50%)"), "#008000");
        assert_eq!(hex_of("oklch(100% 0 0)"), "#ffffff");
        assert_eq!(hex_of("oklch(0% 0 0)"), "#000000");
        assert_eq!(hex_of("lab(100% 0 0)"), "#ffffff");
        assert_eq!(hex_of("oklab(0% 0 0)"), "#000000");
        assert!(run_err("color-tools", json!({ "color": "rgb(1, 2)" })).contains("CSS color"));
    }

    #[test]
    fn names_and_keywords() {
        let output = run("color-tools", json!({ "color": "rebeccapurple" }));
        assert_eq!(output.data["hex"], "#663399");
        assert_eq!(output.data["name"]["nearest"], "rebeccapurple");
        assert!(output.text.contains("name   rebeccapurple (exact)"));
        assert_eq!(hex_of("transparent"), "#00000000");
        let output = run("color-tools", json!({ "color": "#3b82f6" }));
        assert_eq!(output.data["name"]["exact"], false);
        assert!(output.text.contains("(nearest, #"));
        for raw in ["oklch(62.8% 0.2577 29.23)", "lab(54.29% 80.8 69.89)"] {
            let output = run("color-tools", json!({ "color": raw }));
            assert_eq!(output.data["name"]["nearest"], "red", "{raw}");
        }
    }

    #[test]
    fn cmyk_variants_and_gamut() {
        assert_eq!(hex_of("device-cmyk(0 0 0 0)"), "#ffffff");
        assert_eq!(hex_of("cmyk(76, 47, 0, 4)"), "#3b82f5");
        assert_eq!(hex_of("cmyk(0.76, 0.47, 0, 0.04)"), "#3b82f5");
        assert!(run_err("color-tools", json!({ "color": "cmyk(150%, 0, 0, 0)" })).contains("cmyk"));
        assert!(run_err("color-tools", json!({ "color": "cmyk(a, b, c, d)" })).contains("cmyk"));
        let output = run("color-tools", json!({ "color": "#000000" }));
        assert_eq!(output.data["css"]["cmyk"], "cmyk(0%, 0%, 0%, 100%)");
        assert_eq!(output.data["oklch"]["h"], 0.0);
        let output = run("color-tools", json!({ "color": "oklch(70% 0.4 150)" }));
        assert_eq!(output.data["in_gamut"], false);
        assert!(output.text.contains("outside sRGB"));
        let output = run("color-tools", json!({ "color": "#808080" }));
        assert_eq!(output.data["in_gamut"], true);
        assert_eq!(output.data["css"]["hsl"], "hsl(0 0% 50.2%)");
    }

    #[test]
    fn contrast_edge_cases() {
        let same = run(
            "contrast-checker",
            json!({ "foreground": "#ffffff", "background": "#ffffff" }),
        );
        assert_eq!(same.data["ratio"], 1.0);
        assert_eq!(same.data["results"]["ui_components"], false);
        assert_eq!(same.data["suggestion"]["direction"], "darker");
        let flipped = run(
            "contrast-checker",
            json!({ "foreground": "#ffffff", "background": "#000000" }),
        );
        assert_eq!(flipped.data["ratio"], 21.0);
        assert!(
            flipped
                .text
                .starts_with("Contrast ratio 21:1 (#ffffff on #000000)")
        );
        let blended = run(
            "contrast-checker",
            json!({ "foreground": "rgba(0, 0, 0, 0.5)", "background": "#ffffff" }),
        );
        assert_eq!(blended.data["foreground"], "#808080");
        assert_eq!(blended.data["ratio"], 3.95);
        assert_eq!(blended.data["results"]["aa_large"], true);
        assert_eq!(blended.data["results"]["aa_normal"], false);
        let unreachable = run(
            "contrast-checker",
            json!({ "foreground": "#777777", "background": "#777777", "target": "aaa" }),
        );
        assert_eq!(unreachable.data["suggestion"]["direction"], "fallback");
        assert_eq!(unreachable.data["suggestion"]["hex"], "#000000");
        assert!(
            unreachable
                .text
                .contains("No shade of this hue reaches AAA")
        );
        let large = run(
            "contrast-checker",
            json!({ "foreground": "#949494", "background": "#ffffff", "target": "aa-large" }),
        );
        assert!(large.data["ratio_exact"].as_f64().unwrap() >= 3.0);
        assert!(large.data["suggestion"].is_null());
        assert!(
            run_err(
                "contrast-checker",
                json!({ "foreground": "#000", "background": "nope" })
            )
            .contains("background")
        );
    }

    #[test]
    fn harmony_schemes() {
        let colors = |scheme: &str, count: u32| {
            run(
                "palette-generator",
                json!({ "color": "#ff0000", "scheme": scheme, "count": count }),
            )
            .data["colors"]
                .clone()
        };
        assert_eq!(
            colors("square", 5),
            json!(["#ff0000", "#80ff00", "#00ffff", "#8000ff"])
        );
        assert_eq!(
            colors("split-complementary", 5),
            json!(["#ff0000", "#00ff80", "#0080ff"])
        );
        assert_eq!(
            colors("analogous", 3),
            json!(["#ff0080", "#ff0000", "#ff8000"])
        );
        assert_eq!(colors("shades", 2), json!(["#ff0000", "#800000"]));
        assert_eq!(colors("monochromatic", 2).as_array().unwrap().len(), 2);
        assert_eq!(colors("tetradic", 5).as_array().unwrap().len(), 4);
        let output = run(
            "palette-generator",
            json!({ "color": "rgba(255, 0, 0, 0.3)", "scheme": "complementary", "name": "--accent" }),
        );
        assert_eq!(output.data["base"], "#ff00004d");
        assert_eq!(output.data["colors"][0], "#ff0000");
        assert!(output.text.contains("--accent-2: #00ffff;"));
        assert!(
            run_err(
                "palette-generator",
                json!({ "color": "red", "name": "1bad" })
            )
            .contains("name")
        );
    }

    #[test]
    fn random_color_formats() {
        let output = run("random-color", json!({ "count": 20, "mood": "gray" }));
        for raw in output.data["hex"].as_array().unwrap() {
            let raw = raw.as_str().unwrap();
            assert_eq!(&raw[1..3], &raw[3..5]);
            assert_eq!(&raw[3..5], &raw[5..7]);
        }
        let output = run("random-color", json!({ "count": 4, "format": "hsl" }));
        assert!(output.text.lines().all(|line| line.starts_with("hsl(")));
        let output = run(
            "random-color",
            json!({ "count": 4, "format": "rgb", "mood": "dark" }),
        );
        assert_eq!(output.text.lines().count(), 4);
        assert!(output.text.lines().all(|line| line.starts_with("rgb(")));
    }
}
