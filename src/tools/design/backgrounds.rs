use std::f64::consts::PI;
use std::fmt::Write as _;

use anyhow::Result;
use rand::rngs::StdRng;
use rand::{Rng as _, SeedableRng as _};
use serde_json::{Value, json};

use super::render::{self, GRAPHIC, Rgba, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, float, int, list, out, short};
use crate::{aliases, examples, params};

const WIDTH: Param = int("width", "Width in pixels", 1, 8_000).default("1920");
const HEIGHT: Param = int("height", "Height in pixels", 1, 8_000).default("1080");
const SEED: Param = int(
    "seed",
    "Random seed for a repeatable result (default: random)",
    0,
    4_294_967_295,
)
.optional();
const FORMAT: Param = choice(
    "format",
    "Image format (defaults to the output extension, else png)",
    GRAPHIC,
)
.optional();
const OUTPUT: Param = out("Output image file");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "gradient-image",
            Category::Design,
            "Make a linear or radial gradient image from any colors, as PNG, JPG, WebP or SVG, with the matching CSS",
            params![
                list("colors", "Two to twelve colors, evenly spaced").len(2, 12).item_len(40).default("[]"),
                choice("kind", "Gradient shape", &["linear", "radial"]).default("linear"),
                int("angle", "Direction in degrees, CSS style (0 points up, 90 right)", 0, 360).default("135"),
                WIDTH,
                HEIGHT,
                FORMAT,
                OUTPUT,
            ],
            gradient_generator,
        )
        .examples(examples![
            example("Two color diagonal gradient", r##"{"colors":["#6366f1","#ec4899"],"output":"{out}/gradient.png"}"##).expect("linear-gradient(135deg, #6366f1, #ec4899)"),
            example("Radial SVG", r##"{"colors":["#0ea5e9","#22c55e","#facc15"],"kind":"radial","width":800,"height":800,"format":"svg","output":"{out}/radial.svg"}"##).expect("radial-gradient"),
        ])
        .writes()
        .aliases(aliases![
            alias("gradient-generator", "Linear and radial gradients as images and CSS"),
            alias("gradient-wallpaper", "Make a gradient wallpaper or background image"),
        ]),
        Tool::new(
            "mesh-gradient-generator",
            Category::Design,
            "Make a soft mesh gradient of blurred color blobs, with optional film grain",
            params![
                list("colors", "Two to eight colors; the first is the base").len(2, 8).item_len(40).default("[]"),
                int("points", "Number of color blobs", 2, 16).default("6"),
                float("softness", "Blur amount, 0 crisp to 1 very soft", 0.0, 1.0).default("0.6"),
                float("grain", "Film grain strength, 0 for none", 0.0, 1.0).default("0"),
                WIDTH,
                HEIGHT,
                SEED,
                FORMAT,
                OUTPUT,
            ],
            mesh_gradient,
        )
        .examples(examples![
            example("Soft mesh", r##"{"colors":["#0f172a","#6366f1","#ec4899","#22d3ee"],"seed":7,"width":1200,"height":800,"output":"{out}/mesh.png"}"##).expect("width: 1200"),
            example("Grainy aurora", r##"{"colors":["#022c22","#10b981","#a3e635"],"points":4,"softness":0.9,"grain":0.3,"seed":3,"width":800,"height":800,"output":"{out}/aurora.jpg"}"##).expect("height: 800"),
        ])
        .writes()
        .aliases(aliases![alias("aurora-gradient", "Make a blurred aurora style background")]),
        Tool::new(
            "background-generator",
            Category::Design,
            "Make layered waves, peaks, blobs or ring backgrounds from a palette",
            params![
                choice("style", "Background style", &["waves", "peaks", "blobs", "rings"]).default("waves"),
                list("colors", "Two to eight colors; the first is the backdrop").len(2, 8).item_len(40).default("[]"),
                int("layers", "Number of layers or shapes", 1, 12).default("4"),
                WIDTH,
                HEIGHT,
                SEED,
                FORMAT,
                OUTPUT,
            ],
            background_generator,
        )
        .examples(examples![
            example("Layered waves as SVG", r##"{"style":"waves","colors":["#0f172a","#1e40af","#38bdf8"],"seed":3,"output":"{out}/waves.svg"}"##).expect("format: svg"),
            example("Blobs", r##"{"style":"blobs","colors":["#fdf2f8","#f472b6","#a78bfa"],"layers":5,"seed":11,"width":1200,"height":630,"output":"{out}/blobs.png"}"##).expect("width: 1200"),
        ])
        .writes()
        .aliases(aliases![
            alias("wave-generator", "Make layered wave backgrounds").preset(&[("style", "waves")]),
            alias("blob-background", "Make organic blob backgrounds").preset(&[("style", "blobs")]),
        ]),
        Tool::new(
            "pattern-generator",
            Category::Design,
            "Make seamless dot, grid, stripe, diagonal, checker, zigzag, cross, triangle, wave or ring patterns",
            params![
                choice("pattern", "Pattern", &["dots", "grid", "stripes", "diagonal", "checkerboard", "zigzag", "crosses", "triangles", "waves", "rings"]).default("dots"),
                int("size", "Tile size in pixels", 4, 512).default("40"),
                float("thickness", "Line width or dot radius in pixels", 0.5, 128.0).default("3"),
                short("color", "Pattern color").len(1, 40).default("#6366f1"),
                short("background", "Background color (transparent allowed)").len(1, 40).default("#eef2ff"),
                flag("tile", "Write a single seamless tile instead of a full image"),
                int("width", "Width in pixels", 1, 8_000).default("1200"),
                int("height", "Height in pixels", 1, 8_000).default("800"),
                FORMAT,
                OUTPUT,
            ],
            pattern_generator,
        )
        .examples(examples![
            example("Dot pattern", r##"{"pattern":"dots","output":"{out}/dots.png"}"##).expect("width: 1200"),
            example("One seamless checkerboard tile as SVG", r##"{"pattern":"checkerboard","size":32,"tile":true,"format":"svg","output":"{out}/checker.svg"}"##).expect("format: svg"),
        ])
        .writes()
        .aliases(aliases![alias("seamless-pattern", "Make a seamless repeating pattern")]),
        Tool::new(
            "noise-texture",
            Category::Design,
            "Make film grain, cloud or turbulence noise textures (seamless) over a base color",
            params![
                choice("kind", "Noise style", &["grain", "clouds", "turbulence"]).default("grain"),
                float("frequency", "Noise frequency per pixel (default depends on kind)", 0.0005, 4.0).optional(),
                int("octaves", "Detail layers (default depends on kind)", 1, 8).optional(),
                float("intensity", "Noise opacity over the base color", 0.0, 1.0).default("0.5"),
                short("background", "Base color (transparent allowed)").len(1, 40).default("#808080"),
                flag("color", "Colored noise instead of gray"),
                int("width", "Width in pixels", 1, 8_000).default("1024"),
                int("height", "Height in pixels", 1, 8_000).default("1024"),
                SEED,
                FORMAT,
                OUTPUT,
            ],
            noise_texture,
        )
        .examples(examples![
            example("Film grain", r##"{"kind":"grain","width":512,"height":512,"seed":1,"output":"{out}/grain.png"}"##).expect("width: 512"),
            example("Colored clouds", r##"{"kind":"clouds","color":true,"intensity":0.8,"background":"#1e293b","width":640,"height":360,"seed":5,"output":"{out}/clouds.png"}"##).expect("height: 360"),
        ])
        .writes()
        .aliases(aliases![
            alias("noise-texture-generator", "Grainy noise textures as PNG"),
            alias("film-grain-texture", "Make a film grain texture image"),
        ]),
    ]
}

fn size(args: &Args) -> Result<(u32, u32)> {
    let (width, height) = (args.uint("width")?, args.uint("height")?);
    render::check_size(width, height)?;
    Ok((width, height))
}

fn finish(
    args: &Args,
    base: &str,
    svg: &str,
    width: u32,
    height: u32,
    extra: Value,
) -> Result<Output> {
    let format = render::format(args, GRAPHIC, "png");
    let path = output::target(args, None, base, "", &format);
    render::save_graphic(&path, svg, width, height, &format)?;
    let mut data = json!({ "width": width, "height": height, "format": format });
    if let (Some(target), Value::Object(source)) = (data.as_object_mut(), extra) {
        target.extend(source);
    }
    Ok(Output::written(&[path], data))
}

fn stops(colors: &[Rgba]) -> String {
    let last = (colors.len().max(2) - 1) as f64;
    let mut out = String::new();
    for (index, color) in colors.iter().enumerate() {
        let _ = write!(
            out,
            "<stop offset=\"{}\" stop-color=\"{}\"{}/>",
            num(index as f64 / last),
            color.hex(),
            if color.a == 255 {
                String::new()
            } else {
                format!(" stop-opacity=\"{}\"", num(f64::from(color.a) / 255.0))
            }
        );
    }
    out
}

fn gradient_generator(args: &Args) -> Result<Output> {
    let colors = render::colors(args, "colors", &["#6366f1", "#ec4899"])?;
    let (width, height) = size(args)?;
    let (w, h) = (f64::from(width), f64::from(height));
    let kind = args.str("kind")?;
    let angle = args.int("angle")? as f64;
    let mut svg = render::svg_open(width, height);
    let hexes: Vec<String> = colors.iter().map(|color| color.css()).collect();
    let css = if kind == "radial" {
        let _ = write!(
            svg,
            "<defs><radialGradient id=\"g\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">{}</radialGradient></defs>",
            num(w / 2.0),
            num(h / 2.0),
            num((w * w + h * h).sqrt() / 2.0),
            stops(&colors)
        );
        format!(
            "radial-gradient(circle farthest-corner, {})",
            hexes.join(", ")
        )
    } else {
        let radians = angle.to_radians();
        let (dx, dy) = (radians.sin(), -radians.cos());
        let half = f64::midpoint((w * radians.sin()).abs(), (h * radians.cos()).abs());
        let _ = write!(
            svg,
            "<defs><linearGradient id=\"g\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{}</linearGradient></defs>",
            num(w / 2.0 - dx * half),
            num(h / 2.0 - dy * half),
            num(w / 2.0 + dx * half),
            num(h / 2.0 + dy * half),
            stops(&colors)
        );
        format!("linear-gradient({}deg, {})", angle, hexes.join(", "))
    };
    let _ = write!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"url(#g)\"/></svg>"
    );
    finish(args, "gradient", &svg, width, height, json!({ "css": css }))
}

fn grain_filter(
    id: &str,
    frequency: f64,
    octaves: i64,
    seed: u64,
    kind: &str,
    colored: bool,
) -> String {
    let matrix = if colored {
        "1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 0 0 0 0 1"
    } else {
        "0.33 0.33 0.33 0 0 0.33 0.33 0.33 0 0 0.33 0.33 0.33 0 0 0 0 0 0 1"
    };
    let (slope, intercept) = if kind == "grain" {
        ("1.8", "-0.4")
    } else {
        ("1.3", "-0.15")
    };
    format!(
        "<filter id=\"{id}\" x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" color-interpolation-filters=\"sRGB\">\
<feTurbulence type=\"{}\" baseFrequency=\"{}\" numOctaves=\"{octaves}\" seed=\"{}\" stitchTiles=\"stitch\"/>\
<feColorMatrix type=\"matrix\" values=\"{matrix}\"/>\
<feComponentTransfer><feFuncR type=\"linear\" slope=\"{slope}\" intercept=\"{intercept}\"/><feFuncG type=\"linear\" slope=\"{slope}\" intercept=\"{intercept}\"/><feFuncB type=\"linear\" slope=\"{slope}\" intercept=\"{intercept}\"/></feComponentTransfer>\
<feComposite operator=\"in\" in2=\"SourceGraphic\"/></filter>",
        if kind == "turbulence" {
            "turbulence"
        } else {
            "fractalNoise"
        },
        num_precise(frequency),
        seed % 1_000_000
    )
}

fn num_precise(value: f64) -> String {
    let text = format!("{value:.5}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn mesh_gradient(args: &Args) -> Result<Output> {
    let colors = render::colors(
        args,
        "colors",
        &["#a18cd1", "#fbc2eb", "#8fd3f4", "#ff9a9e", "#fad0c4"],
    )?;
    let (width, height) = size(args)?;
    let (w, h) = (f64::from(width), f64::from(height));
    let seed = render::seed(args);
    let mut rng = StdRng::seed_from_u64(seed);
    let points = args.int("points")?;
    let softness = args.f64("softness")?;
    let grain = args.f64("grain")?;
    let blur = w.min(h) * (0.04 + 0.16 * softness);
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<defs><filter id=\"blur\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"><feGaussianBlur stdDeviation=\"{}\"/></filter>{}</defs><rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/><g filter=\"url(#blur)\">",
        num(-w * 0.5),
        num(-h * 0.5),
        num(w * 2.0),
        num(h * 2.0),
        num(blur),
        if grain > 0.0 {
            grain_filter("grain", 0.85, 3, seed, "grain", false)
        } else {
            String::new()
        },
        colors[0].css()
    );
    let unit = w.max(h);
    for index in 0..points {
        let color = colors[1 + index as usize % (colors.len() - 1)];
        let cx = rng.random_range(-0.1..1.1) * w;
        let cy = rng.random_range(-0.1..1.1) * h;
        let rx = rng.random_range(0.22..0.5) * unit;
        let ry = rx * rng.random_range(0.6..1.2);
        let rotate = rng.random_range(0.0..180.0);
        let _ = write!(
            svg,
            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" transform=\"rotate({} {} {})\" fill=\"{}\" fill-opacity=\"0.85\"/>",
            num(cx),
            num(cy),
            num(rx),
            num(ry),
            num(rotate),
            num(cx),
            num(cy),
            color.css()
        );
    }
    svg.push_str("</g>");
    if grain > 0.0 {
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" filter=\"url(#grain)\" opacity=\"{}\" style=\"mix-blend-mode:overlay\"/>",
            num(grain * 0.6)
        );
    }
    svg.push_str("</svg>");
    finish(
        args,
        "mesh-gradient",
        &svg,
        width,
        height,
        json!({ "seed": seed }),
    )
}

fn smooth_path(points: &[(f64, f64)], closed: bool) -> String {
    let count = points.len();
    if count < 2 {
        return String::new();
    }
    let at = |index: isize| -> (f64, f64) {
        let len = count as isize;
        let wrapped = if closed {
            index.rem_euclid(len)
        } else {
            index.clamp(0, len - 1)
        };
        points[wrapped as usize]
    };
    let mut path = format!("M{} {}", num(points[0].0), num(points[0].1));
    let segments = if closed { count } else { count - 1 };
    for index in 0..segments as isize {
        let (p0, p1, p2, p3) = (at(index - 1), at(index), at(index + 1), at(index + 2));
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        let _ = write!(
            path,
            "C{} {} {} {} {} {}",
            num(c1.0),
            num(c1.1),
            num(c2.0),
            num(c2.1),
            num(p2.0),
            num(p2.1)
        );
    }
    if closed {
        path.push('Z');
    }
    path
}

fn background_generator(args: &Args) -> Result<Output> {
    let colors = render::colors(
        args,
        "colors",
        &["#0f172a", "#1e3a8a", "#2563eb", "#38bdf8", "#a5f3fc"],
    )?;
    let (width, height) = size(args)?;
    let (w, h) = (f64::from(width), f64::from(height));
    let seed = render::seed(args);
    let mut rng = StdRng::seed_from_u64(seed);
    let style = args.str("style")?;
    let layers = args.usize("layers")?;
    let palette = &colors[1..];
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
        colors[0].css()
    );
    match style {
        "waves" | "peaks" => {
            for layer in 0..layers {
                let color = palette[layer % palette.len()];
                let base = h * (0.35 + (layer as f64 + 1.0) / (2.0 * (layers as f64 + 1.0)));
                let amplitude = h * rng.random_range(0.03..0.09);
                let steps = if style == "peaks" {
                    rng.random_range(6..12)
                } else {
                    rng.random_range(3..6)
                };
                let mut points = Vec::new();
                for step in 0..=steps {
                    let x = w * step as f64 / steps as f64;
                    let jitter = if style == "peaks" {
                        rng.random_range(-1.0..1.0)
                    } else {
                        (step as f64 * PI + rng.random_range(-0.8..0.8)).sin()
                    };
                    points.push((x, base + amplitude * jitter));
                }
                let top = if style == "peaks" {
                    let mut line = format!("M{} {}", num(points[0].0), num(points[0].1));
                    for (x, y) in &points[1..] {
                        let _ = write!(line, "L{} {}", num(*x), num(*y));
                    }
                    line
                } else {
                    smooth_path(&points, false)
                };
                let _ = write!(
                    svg,
                    "<path d=\"{top}L{} {}L0 {}Z\" fill=\"{}\"/>",
                    num(w),
                    num(h),
                    num(h),
                    color.css()
                );
            }
        }
        "blobs" => {
            let unit = w.min(h);
            for layer in 0..layers {
                let color = palette[layer % palette.len()];
                let cx = rng.random_range(-0.05..1.05) * w;
                let cy = rng.random_range(-0.05..1.05) * h;
                let radius = unit * rng.random_range(0.18..0.42);
                let corners = 8;
                let points: Vec<(f64, f64)> = (0..corners)
                    .map(|index| {
                        let angle = index as f64 / corners as f64 * 2.0 * PI;
                        let r = radius * rng.random_range(0.75..1.2);
                        (cx + r * angle.cos(), cy + r * angle.sin())
                    })
                    .collect();
                let _ = write!(
                    svg,
                    "<path d=\"{}\" fill=\"{}\" fill-opacity=\"0.9\"/>",
                    smooth_path(&points, true),
                    color.css()
                );
            }
        }
        _ => {
            let corner_x = if rng.random_bool(0.5) { 0.0 } else { w };
            let corner_y = if rng.random_bool(0.5) { 0.0 } else { h };
            let reach = (w * w + h * h).sqrt();
            for layer in (0..layers).rev() {
                let color = palette[layer % palette.len()];
                let r = reach * (layer as f64 + 1.0) / (layers as f64 + 0.5);
                let _ = write!(
                    svg,
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
                    num(corner_x),
                    num(corner_y),
                    num(r),
                    color.css()
                );
            }
        }
    }
    svg.push_str("</svg>");
    finish(
        args,
        &format!("background-{style}"),
        &svg,
        width,
        height,
        json!({ "style": style, "seed": seed }),
    )
}

fn pattern_tile(pattern: &str, s: f64, t: f64, fill: &str) -> String {
    let stroke = format!(
        "fill=\"none\" stroke=\"{fill}\" stroke-width=\"{}\" stroke-linecap=\"square\"",
        num(t)
    );
    let half = s / 2.0;
    match pattern {
        "grid" => format!(
            "<path d=\"M0 0H{s}M0 {s}H{s}M0 0V{s}M{s} 0V{s}\" {stroke}/>",
            s = num(s)
        ),
        "stripes" => format!(
            "<rect width=\"{}\" height=\"{}\" fill=\"{fill}\"/>",
            num(s),
            num(t.min(s))
        ),
        "diagonal" => format!(
            "<path d=\"M0 {s}L{s} 0M{a} {b}L{b} {a}M{c} {d}L{d} {c}\" {stroke}/>",
            s = num(s),
            a = num(-s / 4.0),
            b = num(s / 4.0),
            c = num(s * 0.75),
            d = num(s * 1.25)
        ),
        "checkerboard" => format!(
            "<rect width=\"{h}\" height=\"{h}\" fill=\"{fill}\"/><rect x=\"{h}\" y=\"{h}\" width=\"{h}\" height=\"{h}\" fill=\"{fill}\"/>",
            h = num(half)
        ),
        "zigzag" => format!(
            "<path d=\"M0 {lo}L{q} {hi}L{h} {lo}L{q3} {hi}L{s} {lo}\" {}/>",
            stroke.replace("square", "round"),
            lo = num(s * 0.65),
            hi = num(s * 0.35),
            q = num(s / 4.0),
            h = num(half),
            q3 = num(s * 0.75),
            s = num(s)
        ),
        "crosses" => format!(
            "<path d=\"M{h} {a}V{b}M{a} {h}H{b}\" {stroke}/>",
            h = num(half),
            a = num(half - s * 0.18),
            b = num(half + s * 0.18)
        ),
        "triangles" => format!(
            "<path d=\"M{} {}L{} {}L{} {}Z\" fill=\"{fill}\"/>",
            num(s * 0.2),
            num(s * 0.8),
            num(half),
            num(s * 0.2),
            num(s * 0.8),
            num(s * 0.8)
        ),
        "waves" => format!(
            "<path d=\"M0 {h}Q{q} {lo} {h} {h}T{s} {h}\" {}/>",
            stroke.replace("square", "butt"),
            h = num(half),
            q = num(s / 4.0),
            lo = num(s * 0.15),
            s = num(s)
        ),
        "rings" => format!(
            "<circle cx=\"{h}\" cy=\"{h}\" r=\"{}\" {stroke}/>",
            num(s * 0.3),
            h = num(half)
        ),
        _ => format!(
            "<circle cx=\"{h}\" cy=\"{h}\" r=\"{}\" fill=\"{fill}\"/>",
            num(t.min(half)),
            h = num(half)
        ),
    }
}

fn pattern_generator(args: &Args) -> Result<Output> {
    let pattern = args.str("pattern")?;
    let tile = args.int("size")? as f64;
    let thickness = args.f64("thickness")?;
    let color = render::color(args, "color")?;
    let background = render::color(args, "background")?;
    let (width, height) = if args.bool("tile") {
        (tile as u32, tile as u32)
    } else {
        size(args)?
    };
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<defs><pattern id=\"p\" width=\"{t}\" height=\"{t}\" patternUnits=\"userSpaceOnUse\">{}</pattern></defs>",
        pattern_tile(pattern, tile, thickness, &color.css()),
        t = num(tile)
    );
    if background.a > 0 {
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
            background.css()
        );
    }
    let _ = write!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"url(#p)\"/></svg>"
    );
    finish(
        args,
        &format!("pattern-{pattern}"),
        &svg,
        width,
        height,
        json!({ "pattern": pattern, "tile": tile }),
    )
}

fn noise_texture(args: &Args) -> Result<Output> {
    let kind = args.str("kind")?;
    let (width, height) = size(args)?;
    let seed = render::seed(args);
    let frequency = args.opt_f64("frequency").unwrap_or(match kind {
        "clouds" => 0.006,
        "turbulence" => 0.012,
        _ => 0.85,
    });
    let octaves = args.opt_int("octaves").unwrap_or(match kind {
        "clouds" => 5,
        "turbulence" => 4,
        _ => 3,
    });
    let background = render::color(args, "background")?;
    let intensity = args.f64("intensity")?;
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<defs>{}</defs>",
        grain_filter("noise", frequency, octaves, seed, kind, args.bool("color"))
    );
    if background.a > 0 {
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
            background.css()
        );
    }
    let _ = write!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#fff\" filter=\"url(#noise)\" opacity=\"{}\"/></svg>",
        num(intensity)
    );
    finish(
        args,
        &format!("noise-{kind}"),
        &svg,
        width,
        height,
        json!({ "kind": kind, "frequency": frequency, "octaves": octaves, "seed": seed }),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn gradient_endpoints() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("g.png");
        let output = run(
            "gradient-image",
            json!({ "colors": ["#ff0000", "#0000ff"], "angle": 90, "width": 200, "height": 50, "output": out.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(
            output.data["css"],
            "linear-gradient(90deg, #ff0000, #0000ff)"
        );
        let image = image::open(&out).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (200, 50));
        assert!(image.get_pixel(0, 25).0[0] > 250 && image.get_pixel(199, 25).0[2] > 250);
    }

    #[test]
    fn seeded_generators_repeat() {
        let dir = tempfile::tempdir().unwrap();
        for (tool, extra) in [
            ("mesh-gradient-generator", json!({ "grain": 0.3 })),
            ("background-generator", json!({ "style": "blobs" })),
            ("background-generator", json!({ "style": "peaks" })),
            ("noise-texture", json!({})),
        ] {
            let mut first = extra.clone();
            first["seed"] = json!(7);
            first["width"] = json!(160);
            first["height"] = json!(90);
            first["output"] = json!(dir.path().join("a.png").to_string_lossy());
            let mut second = first.clone();
            second["output"] = json!(dir.path().join("b.png").to_string_lossy());
            run(tool, first).unwrap();
            run(tool, second).unwrap();
            let a = std::fs::read(dir.path().join("a.png")).unwrap();
            assert_eq!(
                a,
                std::fs::read(dir.path().join("b.png")).unwrap(),
                "{tool}"
            );
            assert_eq!(image::load_from_memory(&a).unwrap().width(), 160);
        }
    }

    #[test]
    fn pattern_tiles() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("t.png");
        run(
            "pattern-generator",
            json!({ "pattern": "checkerboard", "size": 20, "tile": true, "color": "#000", "background": "#fff", "output": out.to_string_lossy() }),
        )
        .unwrap();
        let image = image::open(&out).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (20, 20));
        assert_eq!(image.get_pixel(5, 5).0, [0, 0, 0, 255]);
        assert_eq!(image.get_pixel(15, 5).0, [255, 255, 255, 255]);
        for pattern in [
            "dots",
            "grid",
            "stripes",
            "diagonal",
            "zigzag",
            "crosses",
            "triangles",
            "waves",
            "rings",
        ] {
            let out = dir.path().join(format!("{pattern}.svg"));
            run(
                "pattern-generator",
                json!({ "pattern": pattern, "output": out.to_string_lossy() }),
            )
            .unwrap();
            let svg = std::fs::read_to_string(&out).unwrap();
            assert!(render::render(&svg, 120, 80).is_ok(), "{pattern}");
        }
    }
}
