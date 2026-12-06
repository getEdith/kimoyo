use std::fmt::Write as _;

use anyhow::Result;
use csscolorparser::Color;
use rand::rngs::StdRng;
use rand::{Rng as _, SeedableRng as _};
use serde_json::{Value, json};

use super::color::ratio;
use super::{check_selector, hex, invalid, num, parse_color, rgba};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, list, short};
use crate::{aliases, examples, params};

const POSITIONS: &[&str] = &[
    "center",
    "top",
    "bottom",
    "left",
    "right",
    "top-left",
    "top-right",
    "bottom-left",
    "bottom-right",
];

const PATTERNS: &[&str] = &[
    "dots",
    "grid",
    "horizontal-lines",
    "vertical-lines",
    "diagonal-stripes",
    "checkerboard",
    "zigzag",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "css-gradient",
            Category::Design,
            "Build linear, radial or conic CSS gradients from a list of colors",
            params![
                list(
                    "colors",
                    "Two to ten CSS colors, each optionally followed by stops, e.g. \"#f00 20%\""
                )
                .len(2, 10)
                .item_len(100)
                .pos(),
                choice("kind", "Gradient type", &["linear", "radial", "conic"]).default("linear"),
                int("angle", "Direction for linear, start angle for conic, in degrees", 0, 360)
                    .default("90"),
                choice("shape", "Radial gradient shape", &["circle", "ellipse"]).default("circle"),
                choice("position", "Center for radial and conic gradients", POSITIONS)
                    .default("center"),
                choice(
                    "interpolation",
                    "Color space to blend in",
                    &["srgb", "oklab", "oklch", "hsl"]
                )
                .default("srgb"),
                flag("repeating", "Use the repeating-* form of the gradient"),
            ],
            css_gradient,
        )
        .examples(examples![
            example("Two-color linear", r##"{"colors":["#ff0000","#0000ff"]}"##).expect("linear-gradient(90deg, #ff0000 0%, #0000ff 100%)"),
            example("Radial with stops in oklch", r##"{"colors":["#ffffff 10%","rgb(0 0 0) 50% 70%"],"kind":"radial","position":"top-left","interpolation":"oklch"}"##).expect("radial-gradient(circle at top left in oklch, #ffffff 10%, #000000 50% 70%)"),
            example("Repeating conic", r##"{"colors":["red","lime","blue"],"kind":"conic","angle":45,"repeating":true}"##).expect("repeating-conic-gradient(from 45deg at center, #ff0000 0%, #00ff00 50%, #0000ff 100%)"),
        ])
        .aliases(aliases![
            alias("css-gradient-generator", "CSS gradient generator"),
            alias("linear-gradient", "CSS linear gradient").preset(&[("kind", "linear")]),
            alias("radial-gradient", "CSS radial gradient").preset(&[("kind", "radial")]),
            alias("conic-gradient", "CSS conic gradient").preset(&[("kind", "conic")]),
        ]),
        Tool::new(
            "css-shadow",
            Category::Design,
            "Generate a CSS box-shadow, optionally as smooth stacked layers",
            params![
                int("x", "Horizontal offset in px", -200, 200).default("0"),
                int("y", "Vertical offset in px", -200, 200).default("10"),
                int("blur", "Blur radius in px", 0, 300).default("25"),
                int("spread", "Spread radius in px", -100, 100).default("-5"),
                short("color", "Shadow color, any CSS color").len(1, 200).default("#000000"),
                float("opacity", "Shadow opacity from 0 to 1", 0.0, 1.0).default("0.25"),
                int("layers", "Stacked layers for a smoother shadow", 1, 6).default("1"),
                flag("inset", "Draw the shadow inside the box"),
            ],
            css_shadow,
        )
        .examples(examples![
            example("Soft card shadow", r##"{"y":10,"blur":25}"##).expect("box-shadow: 0px 10px 25px -5px rgba(0, 0, 0, 0.25);"),
            example("Three smooth layers", r##"{"x":0,"y":8,"blur":16,"spread":0,"layers":3}"##).expect("0px 2px 4px 0px rgba(0, 0, 0, 0.125)"),
            example("Colored inset", r##"{"color":"#3b82f6","opacity":0.5,"inset":true,"y":4,"blur":12,"spread":0}"##).expect("inset 0px 4px 12px 0px rgba(59, 130, 246, 0.5)"),
        ])
        .aliases(aliases![
            alias("box-shadow-generator", "CSS box-shadow generator"),
            alias("css-box-shadow", "CSS box-shadow generator"),
            alias("shadow-generator", "CSS box-shadow generator"),
        ]),
        Tool::new(
            "border-radius",
            Category::Design,
            "Generate a CSS border-radius with per-corner values and the shortest shorthand",
            params![
                float("radius", "Radius for every corner not set separately", 0.0, 1000.0)
                    .default("12"),
                float("top_left", "Top-left radius", 0.0, 1000.0).optional(),
                float("top_right", "Top-right radius", 0.0, 1000.0).optional(),
                float("bottom_right", "Bottom-right radius", 0.0, 1000.0).optional(),
                float("bottom_left", "Bottom-left radius", 0.0, 1000.0).optional(),
                choice("unit", "CSS unit", &["px", "%", "rem", "em"]).default("px"),
            ],
            border_radius,
        )
        .examples(examples![
            example("Same radius everywhere", r##"{"radius":12}"##).expect("border-radius: 12px;"),
            example("Opposite corners only", r##"{"radius":8,"top_right":0,"bottom_left":0}"##).expect("border-radius: 8px 0;"),
            example("Pill in percent", r##"{"radius":50,"unit":"%"}"##).expect("border-radius: 50%;"),
        ])
        .aliases(aliases![
            alias("border-radius-generator", "CSS border-radius generator"),
            alias("css-border-radius", "CSS border-radius generator"),
        ]),
        Tool::new(
            "text-shadow-generator",
            Category::Design,
            "Generate CSS text-shadow: custom, glow, neon, outline or 3D",
            params![
                choice(
                    "effect",
                    "Shadow style",
                    &["custom", "glow", "neon", "outline", "3d"]
                )
                .default("custom"),
                int("x", "Horizontal offset in px (thickness for outline, depth for 3d)", -50, 50)
                    .default("2"),
                int("y", "Vertical offset in px (depth for 3d)", -50, 50).default("2"),
                int("blur", "Blur radius in px", 0, 100).default("4"),
                short("color", "Shadow color, any CSS color").len(1, 200).default("#000000"),
                float("opacity", "Shadow opacity from 0 to 1", 0.0, 1.0).default("0.5"),
            ],
            text_shadow,
        )
        .examples(examples![
            example("Simple drop shadow", r##"{"x":2,"y":2,"blur":4,"color":"#000000","opacity":0.5}"##).expect("text-shadow: 2px 2px 4px rgba(0, 0, 0, 0.5);"),
            example("Magenta neon", r##"{"effect":"neon","color":"#ff00ff","blur":5,"opacity":1}"##).expect("0 0 2px #ffffff, 0 0 5px rgb(255, 0, 255)"),
            example("One-pixel outline", r##"{"effect":"outline","x":1,"y":1,"color":"#000000","opacity":1}"##).expect("-1px -1px 0 rgb(0, 0, 0)"),
        ])
        .aliases(aliases![
            alias("css-text-shadow", "CSS text-shadow generator"),
            alias("neon-text-generator", "Neon glow text-shadow").preset(&[("effect", "neon")]),
        ]),
        Tool::new(
            "glassmorphism-generator",
            Category::Design,
            "Generate frosted-glass CSS with backdrop blur, translucent fill and a light border",
            params![
                short("color", "Glass tint, any CSS color").len(1, 200).default("#ffffff"),
                float("opacity", "Fill opacity from 0 to 1", 0.0, 1.0).default("0.2"),
                int("blur", "Backdrop blur in px", 0, 64).default("12"),
                int("saturation", "Backdrop saturation in percent", 100, 300).default("180"),
                int("radius", "Corner radius in px", 0, 200).default("16"),
                float("border_opacity", "Border opacity from 0 to 1", 0.0, 1.0).default("0.3"),
                short("selector", "CSS selector for the rule").len(1, 100).default(".glass"),
            ],
            glassmorphism,
        )
        .examples(examples![
            example("Light frosted glass", r##"{"color":"#ffffff","opacity":0.2,"blur":12}"##).expect("backdrop-filter: blur(12px) saturate(180%);"),
            example("Dark glass panel", r##"{"color":"#0f172a","opacity":0.4,"blur":20,"selector":".panel"}"##).expect("background: rgba(15, 23, 42, 0.4);"),
        ])
        .aliases(aliases![alias("glassmorphism", "Frosted-glass CSS")]),
        Tool::new(
            "neumorphism-generator",
            Category::Design,
            "Generate soft-UI (neumorphism) CSS with paired light and dark shadows",
            params![
                short("color", "Surface color, any CSS color").len(1, 200).default("#e0e0e0"),
                int("size", "Element width and height in px", 20, 1000).default("200"),
                int("radius", "Corner radius in px", 0, 500).default("50"),
                int("distance", "Shadow distance in px", 1, 100).default("20"),
                int("blur", "Shadow blur in px (default twice the distance)", 0, 200).optional(),
                float("intensity", "Shadow strength", 0.01, 0.6).default("0.15"),
                choice(
                    "shape",
                    "Surface shape",
                    &["flat", "concave", "convex", "pressed"]
                )
                .default("flat"),
                choice(
                    "light",
                    "Where the light comes from",
                    &["top-left", "top-right", "bottom-right", "bottom-left"]
                )
                .default("top-left"),
                short("selector", "CSS selector for the rule").len(1, 100).default(".neu"),
            ],
            neumorphism,
        )
        .examples(examples![
            example("Flat soft surface", r##"{"color":"#e0e0e0"}"##).expect("20px 20px 40px #bebebe"),
            example("Pressed button", r##"{"color":"#e0e0e0","shape":"pressed","distance":10}"##).expect("inset 10px 10px 20px #bebebe"),
            example("Concave lit from the top right", r##"{"color":"#e0e0e0","shape":"concave","light":"top-right"}"##).expect("linear-gradient(225deg"),
        ])
        .aliases(aliases![alias("neumorphism", "Soft-UI CSS")]),
        Tool::new(
            "neo-brutalism-generator",
            Category::Design,
            "Generate neo-brutalist CSS: thick borders, hard offset shadows and a pressable hover",
            params![
                short("background", "Fill color").len(1, 200).default("#ffde59"),
                short("border_color", "Border color").len(1, 200).default("#000000"),
                int("border_width", "Border width in px", 1, 12).default("3"),
                int("offset", "Hard shadow offset in px", 0, 30).default("6"),
                short("shadow_color", "Shadow color").len(1, 200).default("#000000"),
                int("radius", "Corner radius in px", 0, 50).default("0"),
                short("selector", "CSS selector for the rule").len(1, 100).default(".brutal"),
            ],
            neo_brutalism,
        )
        .examples(examples![
            example("Yellow card", r##"{"background":"#ffde59"}"##).expect("box-shadow: 6px 6px 0 0 #000000;"),
            example("Rounded lime card", r##"{"background":"#a3e635","offset":8,"radius":12,"selector":".card"}"##).expect("transform: translate(4px, 4px);"),
        ])
        .aliases(aliases![alias("neubrutalism-generator", "Neo-brutalist CSS")]),
        Tool::new(
            "css-button-generator",
            Category::Design,
            "Generate a styled button: CSS with hover, active and focus states plus the HTML",
            params![
                short("label", "Button text").len(1, 60).default("Click me"),
                short("background", "Main button color").len(1, 200).default("#3b82f6"),
                short("text_color", "Text color (default: black or white, whichever reads better)")
                    .len(1, 200)
                    .optional(),
                choice(
                    "variant",
                    "Button style",
                    &["solid", "outline", "soft", "gradient"]
                )
                .default("solid"),
                int("padding_x", "Horizontal padding in px", 0, 100).default("24"),
                int("padding_y", "Vertical padding in px", 0, 60).default("12"),
                int("radius", "Corner radius in px", 0, 100).default("8"),
                int("font_size", "Font size in px", 8, 72).default("16"),
                choice("font_weight", "Font weight", &["400", "500", "600", "700", "800"])
                    .default("600"),
                flag("shadow", "Add a soft drop shadow"),
                short("selector", "CSS selector for the rule").len(1, 100).default(".btn"),
            ],
            css_button,
        )
        .examples(examples![
            example("Solid blue button", r##"{"label":"Buy now","background":"#1d4ed8"}"##).expect("color: #ffffff;"),
            example("Outline variant", r##"{"label":"Cancel","background":"#1d4ed8","variant":"outline"}"##).expect("border: 2px solid #1d4ed8;"),
            example("Gradient with shadow", r##"{"label":"Start","background":"#7c3aed","variant":"gradient","shadow":true}"##).expect("linear-gradient(135deg, #7c3aed"),
        ])
        .aliases(aliases![alias("button-generator", "CSS button generator")]),
        Tool::new(
            "css-blob-generator",
            Category::Design,
            "Generate an organic blob as an SVG path and as a CSS border-radius shape",
            params![
                int("points", "Number of lobes", 3, 12).default("6"),
                int("randomness", "How irregular the blob is, in percent", 0, 100).default("40"),
                int("size", "Width and height in px", 50, 2000).default("400"),
                short("color", "Fill color").len(1, 200).default("#3b82f6"),
                int("seed", "Seed for a repeatable shape (random when omitted)", 0, 4_294_967_295)
                    .optional(),
            ],
            css_blob,
        )
        .examples(examples![
            example("Repeatable blob", r##"{"seed":7}"##).expect("border-radius: "),
            example("Spiky pink blob", r##"{"points":8,"randomness":60,"size":300,"seed":42,"color":"#f472b6"}"##).expect(r##"fill="#f472b6""##),
        ])
        .aliases(aliases![
            alias("blob-generator", "Organic SVG and CSS blob shapes"),
            alias("svg-blob-generator", "Organic SVG blob shapes"),
        ]),
        Tool::new(
            "css-noise-generator",
            Category::Design,
            "Generate a grain or noise texture as an inline SVG data URI for CSS backgrounds",
            params![
                float("frequency", "Base frequency of the noise", 0.01, 2.0).default("0.65"),
                int("octaves", "Detail levels", 1, 8).default("3"),
                float("opacity", "Noise opacity from 0 to 1", 0.0, 1.0).default("0.35"),
                int("size", "Tile size in px", 32, 1024).default("200"),
                choice("kind", "Noise type", &["fractal", "turbulence"]).default("fractal"),
                int("seed", "Noise seed", 0, 100_000).default("0"),
                flag("colored", "Keep colored noise instead of grayscale grain"),
                short("background", "Optional base color under the noise").len(1, 200).optional(),
            ],
            css_noise,
        )
        .examples(examples![
            example("Grain with four octaves", r##"{"octaves":4}"##).expect("numOctaves='4'"),
            example("Colored turbulence on slate", r##"{"kind":"turbulence","colored":true,"background":"#1e293b","opacity":0.2}"##).expect("background-color: #1e293b;"),
        ])
        .aliases(aliases![
            alias("grain-generator", "Film grain texture as CSS"),
        ]),
        Tool::new(
            "css-pattern-generator",
            Category::Design,
            "Generate pure-CSS background patterns: dots, grid, lines, stripes, checkerboard, zigzag",
            params![
                choice("pattern", "Pattern", PATTERNS).default("dots"),
                short("foreground", "Pattern color").len(1, 200).default("#3b82f6"),
                short("background", "Background color").len(1, 200).default("#ffffff"),
                int("size", "Tile size in px", 4, 400).default("24"),
                int("thickness", "Line width or dot radius in px", 1, 100).default("2"),
            ],
            css_pattern,
        )
        .examples(examples![
            example("Polka dots", r##"{"pattern":"dots"}"##).expect("radial-gradient(circle, #3b82f6 2px, transparent 2.5px)"),
            example("Checkerboard", r##"{"pattern":"checkerboard","size":20,"foreground":"#111827","background":"#f9fafb"}"##).expect("background-size: 20px 20px;"),
            example("Diagonal stripes", r##"{"pattern":"diagonal-stripes","size":16,"thickness":4}"##).expect("repeating-linear-gradient(45deg, #3b82f6 0 4px, transparent 4px 16px)"),
        ])
        .aliases(aliases![
            alias("background-pattern-generator", "Pure CSS background patterns"),
            alias("css-background-pattern", "Pure CSS background patterns"),
        ]),
    ]
}

fn is_stop(token: &str) -> bool {
    let number = ["%", "px", "deg", "turn", "rem", "em"]
        .iter()
        .find_map(|unit| token.strip_suffix(unit));
    number.is_some_and(|value| !value.is_empty() && value.parse::<f64>().is_ok())
}

fn gradient_stop(raw: &str) -> Result<(Color, Vec<String>)> {
    let mut tokens: Vec<&str> = raw.split_whitespace().collect();
    let mut stops = Vec::new();
    while stops.len() < 2 && tokens.len() > 1 && tokens.last().is_some_and(|token| is_stop(token)) {
        if let Some(token) = tokens.pop() {
            stops.insert(0, token.to_owned());
        }
    }
    let color = parse_color("colors", &tokens.join(" "))?;
    Ok((color, stops))
}

fn css_gradient(args: &Args) -> Result<Output> {
    let raw = args.strings("colors");
    let mut entries = Vec::new();
    for item in &raw {
        entries.push(gradient_stop(item)?);
    }
    let explicit = entries.iter().any(|(_, stops)| !stops.is_empty());
    let count = entries.len();
    let parts: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(index, (color, stops))| {
            if explicit {
                std::iter::once(hex(color))
                    .chain(stops.iter().cloned())
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                let at = index as f64 * 100.0 / (count as f64 - 1.0);
                format!("{} {}%", hex(color), num(at, 2))
            }
        })
        .collect();
    let kind = args.str("kind")?;
    let angle = args.int("angle")?;
    let position = args.str("position")?.replace('-', " ");
    let space = match args.str("interpolation")? {
        "srgb" => String::new(),
        other => format!(" in {other}"),
    };
    let head = match kind {
        "radial" => format!("{} at {position}{space}", args.str("shape")?),
        "conic" => format!("from {angle}deg at {position}{space}"),
        _ => format!("{angle}deg{space}"),
    };
    let prefix = if args.bool("repeating") {
        "repeating-"
    } else {
        ""
    };
    let value = format!("{prefix}{kind}-gradient({head}, {})", parts.join(", "));
    let fallback = entries
        .first()
        .map_or_else(String::new, |(color, _)| hex(color));
    let css = format!("background: {fallback};\nbackground: {value};");
    let data = json!({
        "css": css,
        "background": value,
        "fallback": fallback,
        "kind": kind,
        "stops": parts,
    });
    Ok(Output::with(css, data))
}

fn css_shadow(args: &Args) -> Result<Output> {
    let color = parse_color("color", args.str("color")?)?;
    let opacity = args.f64("opacity")? * color.a as f64;
    let layers = args.int("layers")?;
    let (x, y, blur, spread) = (
        args.int("x")? as f64,
        args.int("y")? as f64,
        args.int("blur")? as f64,
        args.int("spread")? as f64,
    );
    let inset = if args.bool("inset") { "inset " } else { "" };
    let alpha = if layers == 1 {
        opacity
    } else {
        opacity * 2.0 / (layers as f64 + 1.0)
    };
    let shadows: Vec<String> = (1..=layers)
        .map(|index| {
            let factor = 2f64.powi((index - layers) as i32);
            format!(
                "{inset}{}px {}px {}px {}px {}",
                num(x * factor, 1),
                num(y * factor, 1),
                num(blur * factor, 1),
                num(spread, 1),
                rgba(&color, alpha)
            )
        })
        .collect();
    let value = shadows.join(",\n    ");
    let css = format!("box-shadow: {value};");
    let data = json!({ "css": css, "box_shadow": shadows.join(", "), "layers": shadows });
    Ok(Output::with(css, data))
}

fn shorthand(values: [String; 4]) -> String {
    let [a, b, c, d] = values;
    if a == b && b == c && c == d {
        a
    } else if a == c && b == d {
        format!("{a} {b}")
    } else if b == d {
        format!("{a} {b} {c}")
    } else {
        format!("{a} {b} {c} {d}")
    }
}

fn border_radius(args: &Args) -> Result<Output> {
    let unit = args.str("unit")?;
    let base = args.f64("radius")?;
    let corners = ["top_left", "top_right", "bottom_right", "bottom_left"]
        .map(|key| (key, args.opt_f64(key).unwrap_or(base)));
    if unit == "%" {
        if let Some((key, value)) = corners.iter().find(|(_, value)| *value > 100.0) {
            return Err(invalid(format!(
                "`{key}`: {value}% is more than 100%; percentage radii run from 0 to 100"
            )));
        }
    }
    let format = |value: f64| {
        if value == 0.0 {
            "0".to_owned()
        } else {
            format!("{}{unit}", num(value, 3))
        }
    };
    let values = corners.map(|(_, value)| format(value));
    let value = shorthand(values.clone());
    let css = format!("border-radius: {value};");
    let data = json!({
        "css": css,
        "border_radius": value,
        "top_left": values[0],
        "top_right": values[1],
        "bottom_right": values[2],
        "bottom_left": values[3],
    });
    Ok(Output::with(css, data))
}

fn text_shadow(args: &Args) -> Result<Output> {
    let color = parse_color("color", args.str("color")?)?;
    let alpha = args.f64("opacity")? * color.a as f64;
    let shade = rgba(&color, alpha);
    let (x, y, blur) = (args.int("x")?, args.int("y")?, args.int("blur")?);
    let effect = args.str("effect")?;
    let glow = blur.max(1);
    let shadows: Vec<String> = match effect {
        "glow" => vec![
            format!("0 0 {glow}px {shade}"),
            format!("0 0 {}px {shade}", glow * 2),
        ],
        "neon" => vec![
            "0 0 2px #ffffff".to_owned(),
            format!("0 0 {glow}px {shade}"),
            format!("0 0 {}px {shade}", glow * 2),
            format!("0 0 {}px {shade}", glow * 4),
            format!("0 0 {}px {shade}", glow * 8),
        ],
        "outline" => {
            let t = x.abs().max(y.abs()).max(1);
            [
                (-t, -t),
                (0, -t),
                (t, -t),
                (t, 0),
                (t, t),
                (0, t),
                (-t, t),
                (-t, 0),
            ]
            .iter()
            .map(|(dx, dy)| format!("{dx}px {dy}px 0 {shade}"))
            .collect()
        }
        "3d" => {
            let depth = x.abs().max(y.abs()).max(1);
            let (sx, sy) = (if x < 0 { -1 } else { 1 }, if y < 0 { -1 } else { 1 });
            let mut layers: Vec<String> = (1..=depth)
                .map(|step| format!("{}px {}px 0 {shade}", step * sx, step * sy))
                .collect();
            layers.push(format!(
                "{}px {}px {blur}px rgba(0, 0, 0, 0.3)",
                (depth + 1) * sx,
                (depth + 1) * sy
            ));
            layers
        }
        _ => vec![format!("{x}px {y}px {blur}px {shade}")],
    };
    let value = shadows.join(", ");
    let css = format!("text-shadow: {value};");
    let data = json!({ "css": css, "text_shadow": value, "effect": effect, "layers": shadows });
    Ok(Output::with(css, data))
}

fn glassmorphism(args: &Args) -> Result<Output> {
    let selector = check_selector(args.str("selector")?)?;
    let color = parse_color("color", args.str("color")?)?;
    let blur = args.int("blur")?;
    let saturation = args.int("saturation")?;
    let filter = format!("blur({blur}px) saturate({saturation}%)");
    let background = rgba(&color, args.f64("opacity")?);
    let border = format!("1px solid {}", rgba(&color, args.f64("border_opacity")?));
    let radius = args.int("radius")?;
    let css = format!(
        "{selector} {{\n  background: {background};\n  backdrop-filter: {filter};\n  -webkit-backdrop-filter: {filter};\n  border-radius: {radius}px;\n  border: {border};\n  box-shadow: 0 8px 32px rgba(0, 0, 0, 0.1);\n}}"
    );
    let data = json!({
        "css": css,
        "background": background,
        "backdrop_filter": filter,
        "border": border,
        "border_radius": format!("{radius}px"),
    });
    Ok(Output::with(css, data))
}

fn luminance_shift(color: &Color, amount: f64) -> Color {
    let [r, g, b, _] = color.to_rgba8();
    let shift = |c: u8| {
        let value = c as f64;
        (value + value * amount).round().clamp(0.0, 255.0) as u8
    };
    Color::from_rgba8(shift(r), shift(g), shift(b), 255)
}

fn neumorphism(args: &Args) -> Result<Output> {
    let selector = check_selector(args.str("selector")?)?;
    let color = parse_color("color", args.str("color")?)?;
    let color = Color::new(color.r, color.g, color.b, 1.0);
    let size = args.int("size")?;
    let radius = args.int("radius")?;
    let distance = args.int("distance")?;
    let blur = args.opt_int("blur").unwrap_or(distance * 2);
    let intensity = args.f64("intensity")?;
    let shape = args.str("shape")?;
    let light = args.str("light")?;
    let dark = hex(&luminance_shift(&color, -intensity));
    let bright = hex(&luminance_shift(&color, intensity));
    let ((dx, dy), angle) = match light {
        "top-right" => ((-distance, distance), 225),
        "bottom-right" => ((-distance, -distance), 315),
        "bottom-left" => ((distance, -distance), 45),
        _ => ((distance, distance), 145),
    };
    let inset = if shape == "pressed" { "inset " } else { "" };
    let shadow = format!(
        "{inset}{dx}px {dy}px {blur}px {dark},\n    {inset}{}px {}px {blur}px {bright}",
        -dx, -dy
    );
    let base = hex(&color);
    let background = match shape {
        "concave" => format!(
            "linear-gradient({angle}deg, {}, {})",
            hex(&luminance_shift(&color, -0.1)),
            hex(&luminance_shift(&color, 0.07))
        ),
        "convex" => format!(
            "linear-gradient({angle}deg, {}, {})",
            hex(&luminance_shift(&color, 0.07)),
            hex(&luminance_shift(&color, -0.1))
        ),
        _ => base.clone(),
    };
    let css = format!(
        "{selector} {{\n  width: {size}px;\n  height: {size}px;\n  border-radius: {radius}px;\n  background: {background};\n  box-shadow: {shadow};\n}}"
    );
    let data = json!({
        "css": css,
        "surface": base,
        "background": background,
        "dark_shadow": dark,
        "light_shadow": bright,
        "box_shadow": shadow.replace(",\n    ", ", "),
    });
    Ok(Output::with(css, data))
}

fn neo_brutalism(args: &Args) -> Result<Output> {
    let selector = check_selector(args.str("selector")?)?;
    let background = hex(&parse_color("background", args.str("background")?)?);
    let border_color = hex(&parse_color("border_color", args.str("border_color")?)?);
    let shadow_color = hex(&parse_color("shadow_color", args.str("shadow_color")?)?);
    let width = args.int("border_width")?;
    let offset = args.int("offset")?;
    let radius = args.int("radius")?;
    let half = offset / 2;
    let rest = offset - half;
    let css = format!(
        "{selector} {{\n  background: {background};\n  border: {width}px solid {border_color};\n  border-radius: {radius}px;\n  box-shadow: {offset}px {offset}px 0 0 {shadow_color};\n  transition: transform 0.1s ease, box-shadow 0.1s ease;\n}}\n{selector}:hover {{\n  transform: translate({half}px, {half}px);\n  box-shadow: {rest}px {rest}px 0 0 {shadow_color};\n}}\n{selector}:active {{\n  transform: translate({offset}px, {offset}px);\n  box-shadow: none;\n}}"
    );
    let data = json!({
        "css": css,
        "box_shadow": format!("{offset}px {offset}px 0 0 {shadow_color}"),
        "border": format!("{width}px solid {border_color}"),
        "background": background,
    });
    Ok(Output::with(css, data))
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn readable_on(color: &Color) -> Color {
    let white = Color::new(1.0, 1.0, 1.0, 1.0);
    let ink = Color::from_rgba8(17, 24, 39, 255);
    if ratio(&white, color) >= ratio(&ink, color) {
        white
    } else {
        ink
    }
}

fn lighten(color: &Color, amount: f32) -> Color {
    let [h, s, l, a] = color.to_hsla();
    Color::from_hsla(h, s, (l + amount).clamp(0.0, 1.0), a)
}

fn css_button(args: &Args) -> Result<Output> {
    let selector = check_selector(args.str("selector")?)?;
    let main = parse_color("background", args.str("background")?)?;
    let main = Color::new(main.r, main.g, main.b, 1.0);
    let text = match args.opt_str("text_color") {
        Some(raw) => parse_color("text_color", raw)?,
        None => readable_on(&main),
    };
    let variant = args.str("variant")?;
    let (px, py) = (args.int("padding_x")?, args.int("padding_y")?);
    let radius = args.int("radius")?;
    let font_size = args.int("font_size")?;
    let weight = args.str("font_weight")?;
    let hover = lighten(&main, -0.08);
    let (background, color, border, hover_rules) = match variant {
        "outline" => (
            "transparent".to_owned(),
            hex(&main),
            format!("2px solid {}", hex(&main)),
            format!("  background: {};\n  color: {};", hex(&main), hex(&text)),
        ),
        "soft" => (
            rgba(&main, 0.15),
            hex(&lighten(&main, -0.15)),
            "none".to_owned(),
            format!("  background: {};", rgba(&main, 0.25)),
        ),
        "gradient" => {
            let [h, s, l, _] = main.to_hsla();
            let end = Color::from_hsla((h + 40.0) % 360.0, s, l, 1.0);
            (
                format!("linear-gradient(135deg, {}, {})", hex(&main), hex(&end)),
                hex(&text),
                "none".to_owned(),
                "  filter: brightness(1.08);".to_owned(),
            )
        }
        _ => (
            hex(&main),
            hex(&text),
            "none".to_owned(),
            format!("  background: {};", hex(&hover)),
        ),
    };
    let shadow = if args.bool("shadow") {
        "\n  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.15);"
    } else {
        ""
    };
    let css = format!(
        "{selector} {{\n  display: inline-flex;\n  align-items: center;\n  justify-content: center;\n  padding: {py}px {px}px;\n  font-size: {font_size}px;\n  font-weight: {weight};\n  line-height: 1.2;\n  color: {color};\n  background: {background};\n  border: {border};\n  border-radius: {radius}px;{shadow}\n  cursor: pointer;\n  transition: background 0.15s ease, color 0.15s ease, filter 0.15s ease, transform 0.05s ease;\n}}\n{selector}:hover {{\n{hover_rules}\n}}\n{selector}:active {{\n  transform: translateY(1px);\n}}\n{selector}:focus-visible {{\n  outline: 2px solid {};\n  outline-offset: 2px;\n}}",
        hex(&main)
    );
    let class = selector
        .strip_prefix('.')
        .filter(|name| {
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .unwrap_or("btn");
    let html = format!(
        "<button class=\"{class}\" type=\"button\">{}</button>",
        html_escape(args.str("label")?)
    );
    let data = json!({ "css": css, "html": html, "variant": variant, "text_color": color });
    Ok(Output::with(format!("{html}\n\n{css}"), data))
}

fn smooth_path(points: &[(f64, f64)]) -> String {
    let n = points.len();
    let at = |index: usize| points[index % n];
    let mut path = format!("M{},{}", num(points[0].0, 1), num(points[0].1, 1));
    for index in 0..n {
        let p0 = at(index + n - 1);
        let p1 = at(index);
        let p2 = at(index + 1);
        let p3 = at(index + 2);
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        let _ = write!(
            path,
            "C{},{} {},{} {},{}",
            num(c1.0, 1),
            num(c1.1, 1),
            num(c2.0, 1),
            num(c2.1, 1),
            num(p2.0, 1),
            num(p2.1, 1)
        );
    }
    path.push('Z');
    path
}

fn svg_data_uri(svg: &str) -> String {
    let mut out = String::from("data:image/svg+xml,");
    for c in svg.chars() {
        match c {
            '"' => out.push('\''),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '{' => out.push_str("%7B"),
            '}' => out.push_str("%7D"),
            '\n' | '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn css_blob(args: &Args) -> Result<Output> {
    let count = args.usize("points")?;
    let randomness = args.int("randomness")? as f64 / 100.0;
    let size = args.int("size")? as f64;
    let color = hex(&parse_color("color", args.str("color")?)?);
    let seed = match args.opt_int("seed") {
        Some(seed) => seed as u64,
        None => rand::rng().random_range(0..=u32::MAX as u64),
    };
    let mut rng = StdRng::seed_from_u64(seed);
    let center = size / 2.0;
    let outer = size * 0.45;
    let step = std::f64::consts::TAU / count as f64;
    let points: Vec<(f64, f64)> = (0..count)
        .map(|index| {
            let jitter: f64 = rng.random_range(-0.25..=0.25) * randomness;
            let angle = (index as f64 + jitter) * step - std::f64::consts::FRAC_PI_2;
            let pull: f64 = rng.random_range(0.0..=1.0);
            let radius = outer * (1.0 - randomness * 0.45 * pull);
            (center + radius * angle.cos(), center + radius * angle.sin())
        })
        .collect();
    let path = smooth_path(&points);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {s} {s}\" width=\"{s}\" height=\"{s}\"><path fill=\"{color}\" d=\"{path}\"/></svg>",
        s = num(size, 0)
    );
    let spread = randomness * 40.0;
    let mut pick = || -> f64 { (50.0 + rng.random_range(-1.0..=1.0) * spread).round() };
    let [top, bottom, left, right] = [pick(), pick(), pick(), pick()];
    let radius = format!(
        "{}% {}% {}% {}% / {}% {}% {}% {}%",
        top,
        100.0 - top,
        bottom,
        100.0 - bottom,
        left,
        right,
        100.0 - right,
        100.0 - left
    );
    let css = format!(
        ".blob {{\n  width: {s}px;\n  height: {s}px;\n  background: {color};\n  border-radius: {radius};\n}}",
        s = num(size, 0)
    );
    let data = json!({
        "css": css,
        "border_radius": radius,
        "svg": svg,
        "path": path,
        "data_uri": svg_data_uri(&svg),
        "seed": seed,
    });
    Ok(Output::with(format!("{css}\n\n{svg}"), data))
}

fn css_noise(args: &Args) -> Result<Output> {
    let frequency = num(args.f64("frequency")?, 4);
    let octaves = args.int("octaves")?;
    let opacity = num(args.f64("opacity")?, 3);
    let size = args.int("size")?;
    let seed = args.int("seed")?;
    let kind = if args.str("kind")? == "turbulence" {
        "turbulence"
    } else {
        "fractalNoise"
    };
    let matrix = if args.bool("colored") {
        ""
    } else {
        "<feColorMatrix type='saturate' values='0'/>"
    };
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}'><filter id='n'><feTurbulence type='{kind}' baseFrequency='{frequency}' numOctaves='{octaves}' seed='{seed}' stitchTiles='stitch'/>{matrix}</filter><rect width='100%' height='100%' filter='url(#n)' opacity='{opacity}'/></svg>"
    );
    let uri = svg_data_uri(&svg);
    let mut css = String::new();
    let background = match args.opt_str("background") {
        Some(raw) => Value::String(hex(&parse_color("background", raw)?)),
        None => Value::Null,
    };
    if let Some(color) = background.as_str() {
        let _ = writeln!(css, "background-color: {color};");
    }
    let _ = write!(
        css,
        "background-image: url(\"{uri}\");\nbackground-size: {size}px {size}px;"
    );
    let data = json!({
        "css": css,
        "svg": svg,
        "data_uri": uri,
        "background_color": background,
    });
    Ok(Output::with(css, data))
}

fn css_pattern(args: &Args) -> Result<Output> {
    let pattern = args.str("pattern")?;
    let fg = hex(&parse_color("foreground", args.str("foreground")?)?);
    let bg = hex(&parse_color("background", args.str("background")?)?);
    let size = args.int("size")?;
    let t = args.int("thickness")?;
    if t >= size {
        return Err(invalid(format!(
            "`thickness` ({t}px) must be smaller than `size` ({size}px)"
        )));
    }
    let half = size / 2;
    let (image, tile, position) = match pattern {
        "grid" => (
            format!(
                "linear-gradient({fg} {t}px, transparent {t}px),\n    linear-gradient(90deg, {fg} {t}px, transparent {t}px)"
            ),
            format!("{size}px {size}px"),
            None,
        ),
        "horizontal-lines" => (
            format!("repeating-linear-gradient(0deg, {fg} 0 {t}px, transparent {t}px {size}px)"),
            String::new(),
            None,
        ),
        "vertical-lines" => (
            format!("repeating-linear-gradient(90deg, {fg} 0 {t}px, transparent {t}px {size}px)"),
            String::new(),
            None,
        ),
        "diagonal-stripes" => (
            format!("repeating-linear-gradient(45deg, {fg} 0 {t}px, transparent {t}px {size}px)"),
            String::new(),
            None,
        ),
        "checkerboard" => (
            format!(
                "conic-gradient({fg} 90deg, {bg} 90deg 180deg, {fg} 180deg 270deg, {bg} 270deg)"
            ),
            format!("{size}px {size}px"),
            None,
        ),
        "zigzag" => (
            format!(
                "linear-gradient(135deg, {fg} 25%, transparent 25%),\n    linear-gradient(225deg, {fg} 25%, transparent 25%),\n    linear-gradient(315deg, {fg} 25%, transparent 25%),\n    linear-gradient(45deg, {fg} 25%, transparent 25%)"
            ),
            format!("{size}px {size}px"),
            Some(format!("-{half}px 0, -{half}px 0, 0 0, 0 0")),
        ),
        _ => (
            format!(
                "radial-gradient(circle, {fg} {t}px, transparent {}px)",
                t as f64 + 0.5
            ),
            format!("{size}px {size}px"),
            None,
        ),
    };
    let mut css = format!("background-color: {bg};\nbackground-image: {image};");
    if !tile.is_empty() {
        let _ = write!(css, "\nbackground-size: {tile};");
    }
    if let Some(position) = &position {
        let _ = write!(css, "\nbackground-position: {position};");
    }
    let data = json!({
        "css": css,
        "pattern": pattern,
        "background_image": image.replace(",\n    ", ", "),
        "background_size": if tile.is_empty() { Value::Null } else { Value::String(tile) },
        "background_position": position,
    });
    Ok(Output::with(css, data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{run, run_err};

    #[test]
    fn gradients() {
        let output = run("css-gradient", json!({ "colors": ["red", "blue"] }));
        assert_eq!(
            output.data["background"],
            "linear-gradient(90deg, #ff0000 0%, #0000ff 100%)"
        );
        let output = run(
            "css-gradient",
            json!({ "colors": ["#fff 10%", "rgb(0 0 0) 50% 70%"], "kind": "radial", "position": "top-left", "interpolation": "oklch" }),
        );
        assert_eq!(
            output.data["background"],
            "radial-gradient(circle at top left in oklch, #ffffff 10%, #000000 50% 70%)"
        );
        let output = run(
            "css-gradient",
            json!({ "colors": ["red", "lime", "blue"], "kind": "conic", "angle": 45, "repeating": true }),
        );
        assert_eq!(
            output.data["background"],
            "repeating-conic-gradient(from 45deg at center, #ff0000 0%, #00ff00 50%, #0000ff 100%)"
        );
        assert!(run_err("css-gradient", json!({ "colors": ["red", "nope"] })).contains("nope"));
    }

    #[test]
    fn shadows() {
        let output = run("css-shadow", json!({}));
        assert_eq!(
            output.text,
            "box-shadow: 0px 10px 25px -5px rgba(0, 0, 0, 0.25);"
        );
        let output = run(
            "css-shadow",
            json!({ "layers": 3, "x": 0, "y": 8, "blur": 16, "spread": 0 }),
        );
        let layers = output.data["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 3);
        assert_eq!(layers[0], "0px 2px 4px 0px rgba(0, 0, 0, 0.125)");
        assert_eq!(layers[2], "0px 8px 16px 0px rgba(0, 0, 0, 0.125)");
        let output = run(
            "text-shadow-generator",
            json!({ "effect": "outline", "x": 1, "y": 1 }),
        );
        assert_eq!(output.data["layers"].as_array().unwrap().len(), 8);
    }

    #[test]
    fn radius_shorthand() {
        assert_eq!(run("border-radius", json!({})).text, "border-radius: 12px;");
        let output = run(
            "border-radius",
            json!({ "radius": 8, "top_right": 0, "bottom_left": 0 }),
        );
        assert_eq!(output.text, "border-radius: 8px 0;");
        let output = run(
            "border-radius",
            json!({ "radius": 4, "bottom_right": 10, "unit": "rem" }),
        );
        assert_eq!(output.text, "border-radius: 4rem 4rem 10rem;");
        assert!(run_err("border-radius", json!({ "radius": 150, "unit": "%" })).contains("100%"));
    }

    #[test]
    fn surfaces() {
        let output = run("glassmorphism-generator", json!({}));
        assert!(
            output
                .text
                .contains("backdrop-filter: blur(12px) saturate(180%);")
        );
        assert!(
            output
                .text
                .contains("background: rgba(255, 255, 255, 0.2);")
        );
        let output = run("neumorphism-generator", json!({ "color": "#e0e0e0" }));
        assert_eq!(output.data["dark_shadow"], "#bebebe");
        assert_eq!(output.data["light_shadow"], "#ffffff");
        assert!(output.text.contains("20px 20px 40px #bebebe"));
        assert!(output.text.contains("-20px -20px 40px #ffffff"));
        let output = run("neo-brutalism-generator", json!({}));
        assert!(output.text.contains("box-shadow: 6px 6px 0 0 #000000;"));
        assert!(
            run_err("glassmorphism-generator", json!({ "selector": "a{" })).contains("selector")
        );
    }

    #[test]
    fn buttons() {
        let output = run(
            "css-button-generator",
            json!({ "label": "Buy <now>", "background": "#1d4ed8" }),
        );
        assert!(output.text.contains("&lt;now&gt;"));
        assert_eq!(output.data["text_color"], "#ffffff");
        let output = run("css-button-generator", json!({ "background": "#ffde59" }));
        assert_eq!(output.data["text_color"], "#111827");
    }

    #[test]
    fn blobs_and_noise() {
        let first = run("css-blob-generator", json!({ "seed": 7 }));
        let second = run("css-blob-generator", json!({ "seed": 7 }));
        assert_eq!(first.data["svg"], second.data["svg"]);
        assert!(first.data["path"].as_str().unwrap().ends_with('Z'));
        let output = run("css-noise-generator", json!({ "octaves": 4 }));
        let uri = output.data["data_uri"].as_str().unwrap();
        assert!(uri.starts_with("data:image/svg+xml,%3Csvg"));
        assert!(uri.contains("numOctaves='4'"));
        assert!(!uri.contains('#') && !uri.contains('<'));
    }

    #[test]
    fn patterns() {
        let output = run(
            "css-pattern-generator",
            json!({ "pattern": "checkerboard", "size": 20 }),
        );
        assert!(output.text.contains("background-size: 20px 20px;"));
        assert!(output.text.contains("conic-gradient("));
        assert!(
            run_err(
                "css-pattern-generator",
                json!({ "size": 10, "thickness": 10 })
            )
            .contains("thickness")
        );
    }

    #[test]
    fn gradient_stops_and_fallback() {
        let output = run(
            "css-gradient",
            json!({ "colors": ["#000", "#fff", "red", "blue"], "angle": 180 }),
        );
        assert_eq!(
            output.text,
            "background: #000000;\nbackground: linear-gradient(180deg, #000000 0%, #ffffff 33.33%, #ff0000 66.67%, #0000ff 100%);"
        );
        let output = run(
            "css-gradient",
            json!({ "colors": ["rgb(255 0 0) 25%", "hsl(240 100% 50%)"], "interpolation": "hsl" }),
        );
        assert_eq!(
            output.data["background"],
            "linear-gradient(90deg in hsl, #ff0000 25%, #0000ff)"
        );
        let output = run(
            "css-gradient",
            json!({ "colors": ["red", "blue"], "kind": "radial", "shape": "ellipse", "position": "bottom-right", "repeating": true }),
        );
        assert_eq!(
            output.data["background"],
            "repeating-radial-gradient(ellipse at bottom right, #ff0000 0%, #0000ff 100%)"
        );
        let output = run(
            "css-gradient",
            json!({ "colors": ["red 0deg 90deg", "blue 90deg"], "kind": "conic", "angle": 0 }),
        );
        assert_eq!(
            output.data["background"],
            "conic-gradient(from 0deg at center, #ff0000 0deg 90deg, #0000ff 90deg)"
        );
        let output = run(
            "css-gradient",
            json!({ "colors": ["rgba(0, 0, 0, 0.5)", "transparent"] }),
        );
        assert_eq!(
            output.data["stops"],
            json!(["#00000080 0%", "#00000000 100%"])
        );
    }

    #[test]
    fn shadow_layers_and_alpha() {
        let output = run("css-shadow", json!({ "layers": 2, "y": 10, "blur": 20 }));
        assert_eq!(
            output.data["box_shadow"],
            "0px 5px 10px -5px rgba(0, 0, 0, 0.167), 0px 10px 20px -5px rgba(0, 0, 0, 0.167)"
        );
        let output = run(
            "css-shadow",
            json!({ "color": "rgba(0, 0, 0, 0.5)", "opacity": 0.5, "spread": 0 }),
        );
        assert_eq!(
            output.text,
            "box-shadow: 0px 10px 25px 0px rgba(0, 0, 0, 0.25);"
        );
        let output = run(
            "css-shadow",
            json!({ "opacity": 1, "x": -4, "y": -4, "blur": 0, "spread": 0, "inset": true }),
        );
        assert_eq!(
            output.text,
            "box-shadow: inset -4px -4px 0px 0px rgb(0, 0, 0);"
        );
        let output = run("css-shadow", json!({ "opacity": 0 }));
        assert!(output.text.ends_with("rgba(0, 0, 0, 0);"));
    }

    #[test]
    fn text_shadow_effects() {
        let output = run(
            "text-shadow-generator",
            json!({ "effect": "3d", "x": 2, "y": -2 }),
        );
        assert_eq!(
            output.data["text_shadow"],
            "1px -1px 0 rgba(0, 0, 0, 0.5), 2px -2px 0 rgba(0, 0, 0, 0.5), 3px -3px 4px rgba(0, 0, 0, 0.3)"
        );
        let output = run(
            "text-shadow-generator",
            json!({ "effect": "glow", "blur": 0, "color": "#22d3ee", "opacity": 1 }),
        );
        assert_eq!(
            output.text,
            "text-shadow: 0 0 1px rgb(34, 211, 238), 0 0 2px rgb(34, 211, 238);"
        );
        let output = run(
            "text-shadow-generator",
            json!({ "effect": "outline", "x": 0, "y": 0, "opacity": 1 }),
        );
        assert_eq!(output.data["layers"][0], "-1px -1px 0 rgb(0, 0, 0)");
        let output = run("text-shadow-generator", json!({ "effect": "neon" }));
        assert_eq!(output.data["layers"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn radius_forms() {
        assert_eq!(
            run(
                "border-radius",
                json!({ "top_left": 1, "top_right": 2, "bottom_right": 3, "bottom_left": 4 })
            )
            .text,
            "border-radius: 1px 2px 3px 4px;"
        );
        assert_eq!(
            run("border-radius", json!({ "radius": 0 })).text,
            "border-radius: 0;"
        );
        assert_eq!(
            run("border-radius", json!({ "radius": 1.23456, "unit": "em" })).text,
            "border-radius: 1.235em;"
        );
        let output = run("border-radius", json!({ "radius": 100, "unit": "%" }));
        assert_eq!(output.data["top_left"], "100%");
        assert!(
            run_err(
                "border-radius",
                json!({ "radius": 10, "top_left": 101, "unit": "%" })
            )
            .contains("top_left")
        );
    }

    #[test]
    fn surface_variants() {
        let output = run(
            "neumorphism-generator",
            json!({ "light": "bottom-right", "blur": 0 }),
        );
        assert_eq!(
            output.data["box_shadow"],
            "-20px -20px 0px #bebebe, 20px 20px 0px #ffffff"
        );
        let output = run("neumorphism-generator", json!({ "shape": "convex" }));
        assert_eq!(
            output.data["background"],
            "linear-gradient(145deg, #f0f0f0, #cacaca)"
        );
        let output = run(
            "neo-brutalism-generator",
            json!({ "offset": 7, "border_width": 2, "border_color": "navy" }),
        );
        assert!(output.text.contains("transform: translate(3px, 3px);"));
        assert!(output.text.contains("box-shadow: 4px 4px 0 0 #000000;"));
        assert_eq!(output.data["border"], "2px solid #000080");
        let output = run("neo-brutalism-generator", json!({ "offset": 0 }));
        assert_eq!(output.data["box_shadow"], "0px 0px 0 0 #000000");
        let output = run(
            "glassmorphism-generator",
            json!({ "opacity": 1, "border_opacity": 0, "blur": 0, "radius": 0 }),
        );
        assert_eq!(output.data["background"], "rgb(255, 255, 255)");
        assert_eq!(output.data["border"], "1px solid rgba(255, 255, 255, 0)");
        assert_eq!(output.data["backdrop_filter"], "blur(0px) saturate(180%)");
    }

    #[test]
    fn button_variants() {
        let output = run(
            "css-button-generator",
            json!({ "variant": "soft", "background": "#3b82f6", "selector": ".my-btn" }),
        );
        assert!(
            output
                .text
                .contains("background: rgba(59, 130, 246, 0.15);")
        );
        assert_eq!(
            output.data["html"],
            "<button class=\"my-btn\" type=\"button\">Click me</button>"
        );
        let output = run(
            "css-button-generator",
            json!({ "selector": "#cta", "text_color": "#ff0", "label": "Tom & \"Jerry\"" }),
        );
        assert_eq!(
            output.data["html"],
            "<button class=\"btn\" type=\"button\">Tom &amp; &quot;Jerry&quot;</button>"
        );
        assert_eq!(output.data["text_color"], "#ffff00");
        assert!(output.text.contains("#cta:focus-visible {"));
        assert!(
            run_err("css-button-generator", json!({ "selector": ".a;b" })).contains("selector")
        );
        assert!(
            run_err("css-button-generator", json!({ "text_color": "bogus" }))
                .contains("text_color")
        );
    }

    #[test]
    fn blob_shapes() {
        let flat = run(
            "css-blob-generator",
            json!({ "randomness": 0, "seed": 1, "points": 3, "size": 100 }),
        );
        assert_eq!(
            flat.data["border_radius"],
            "50% 50% 50% 50% / 50% 50% 50% 50%"
        );
        let path = flat.data["path"].as_str().unwrap();
        assert_eq!(path.matches('C').count(), 3);
        assert!(path.starts_with("M50,5C"));
        let a = run("css-blob-generator", json!({ "seed": 1 }));
        let b = run("css-blob-generator", json!({ "seed": 2 }));
        assert_ne!(a.data["path"], b.data["path"]);
        assert_eq!(a.data["seed"], 1);
        let random = run("css-blob-generator", json!({}));
        assert!(random.data["seed"].as_u64().is_some());
    }

    #[test]
    fn noise_and_patterns() {
        let output = run(
            "css-noise-generator",
            json!({ "frequency": 0.0125, "size": 64, "seed": 9 }),
        );
        let uri = output.data["data_uri"].as_str().unwrap();
        assert!(uri.contains("baseFrequency='0.0125'"));
        assert!(uri.contains("seed='9'"));
        assert!(uri.contains("url(%23n)"));
        assert!(output.text.ends_with("background-size: 64px 64px;"));
        assert!(output.data["background_color"].is_null());
        let colored = run("css-noise-generator", json!({ "colored": true }));
        assert!(
            !colored.data["svg"]
                .as_str()
                .unwrap()
                .contains("feColorMatrix")
        );
        let output = run(
            "css-pattern-generator",
            json!({ "pattern": "zigzag", "size": 24 }),
        );
        assert!(
            output
                .text
                .contains("background-position: -12px 0, -12px 0, 0 0, 0 0;")
        );
        let output = run(
            "css-pattern-generator",
            json!({ "pattern": "horizontal-lines", "size": 10, "thickness": 1 }),
        );
        assert_eq!(
            output.text,
            "background-color: #ffffff;\nbackground-image: repeating-linear-gradient(0deg, #3b82f6 0 1px, transparent 1px 10px);"
        );
        assert!(output.data["background_size"].is_null());
        let output = run(
            "css-pattern-generator",
            json!({ "pattern": "grid", "size": 8, "thickness": 1, "foreground": "black" }),
        );
        assert_eq!(
            output.data["background_image"],
            "linear-gradient(#000000 1px, transparent 1px), linear-gradient(90deg, #000000 1px, transparent 1px)"
        );
    }
}
