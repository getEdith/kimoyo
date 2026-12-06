use anyhow::Result;
use num_integer::Integer as _;
use serde_json::{Value, json};

use super::{bad, clean, fixed, num, one_of, report};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, float, int};
use crate::{aliases, examples, params};

const COMMON_RATIOS: &[(&str, f64)] = &[
    ("1:1", 1.0),
    ("5:4", 1.25),
    ("4:3", 4.0 / 3.0),
    ("3:2", 1.5),
    ("16:10", 1.6),
    ("5:3", 5.0 / 3.0),
    ("16:9", 16.0 / 9.0),
    ("1.85:1", 1.85),
    ("2:1", 2.0),
    ("21:9", 64.0 / 27.0),
    ("32:9", 32.0 / 9.0),
    ("4:5", 0.8),
    ("2:3", 2.0 / 3.0),
    ("3:4", 0.75),
    ("9:16", 9.0 / 16.0),
];

const NAMED: &[(u32, u32, &str)] = &[
    (640, 480, "VGA"),
    (800, 600, "SVGA"),
    (1024, 768, "XGA"),
    (1280, 720, "HD 720p"),
    (1280, 800, "WXGA"),
    (1366, 768, "HD (laptop)"),
    (1440, 900, "WXGA+"),
    (1600, 900, "HD+ 900p"),
    (1680, 1050, "WSXGA+"),
    (1920, 1080, "Full HD 1080p"),
    (1920, 1200, "WUXGA"),
    (2048, 1080, "DCI 2K"),
    (2560, 1080, "UW-FHD"),
    (2560, 1440, "QHD 1440p"),
    (2560, 1600, "WQXGA"),
    (2880, 1800, "Retina 15\""),
    (3440, 1440, "UWQHD"),
    (3840, 1600, "UW4K"),
    (3840, 2160, "4K UHD"),
    (4096, 2160, "DCI 4K"),
    (5120, 1440, "DQHD"),
    (5120, 2880, "5K"),
    (6016, 3384, "6K"),
    (7680, 4320, "8K UHD"),
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "aspect-ratio",
            Category::Utilities,
            "Simplify width x height to an aspect ratio, find the nearest standard ratio, and solve a new width or height",
            params![
                int("width", "Width in pixels or any unit", 1, 1_000_000),
                int("height", "Height", 1, 1_000_000),
                float("new_width", "Resize to this width and solve the height", 0.001, 1e7).optional(),
                float("new_height", "Resize to this height and solve the width", 0.001, 1e7).optional(),
            ],
            aspect_ratio,
        )
        .examples(examples![
            example("Resize 1080p", r##"{"width":1920,"height":1080,"new_width":1280}"##).expect("Resized:           1280 x 720"),
            example("Ultrawide", r##"{"width":3440,"height":1440}"##).expect("21:9 (approximate)"),
        ])
        .aliases(aliases![
            alias("aspect-ratio-calculator", "Aspect ratio of a size"),
            alias("image-aspect-ratio", "Keep proportions when resizing"),
        ]),
        Tool::new(
            "resolution-calculator",
            Category::Utilities,
            "Megapixels, aspect ratio, standard name, print size and uncompressed size of a resolution, with optional scaling",
            params![
                int("width", "Width in pixels", 1, 1_000_000),
                int("height", "Height in pixels", 1, 1_000_000),
                float("scale", "Scale both sides by this percent", 1.0, 10_000.0).optional(),
                int("dpi", "Print resolution for the print size", 1, 10_000).default("300"),
            ],
            resolution,
        )
        .examples(examples![
            example("4K", r##"{"width":3840,"height":2160}"##).expect("Name:                   4K UHD"),
            example("Half scale", r##"{"width":1920,"height":1080,"scale":50}"##).expect("Resolution:             960 x 540"),
        ])
        .aliases(aliases![
            alias("megapixel-calculator", "Megapixels from width and height"),
            alias("screen-resolution-calculator", "Details of a screen resolution"),
        ]),
        Tool::new(
            "dpi-calculator",
            Category::Utilities,
            "Pixel density (PPI) of a screen from its resolution and diagonal, or print size from pixels and DPI",
            params![
                int("width", "Width in pixels", 1, 1_000_000),
                int("height", "Height in pixels", 1, 1_000_000),
                float("diagonal", "Screen diagonal in inches (or give dpi)", 0.1, 1000.0).optional(),
                float("dpi", "Print resolution in dots per inch (or give diagonal)", 1.0, 10_000.0).optional(),
            ],
            dpi,
        )
        .examples(examples![
            example("27 inch 1440p monitor", r##"{"width":2560,"height":1440,"diagonal":27}"##).expect("Pixel density:       108.79 PPI"),
            example("Print size at 300 DPI", r##"{"width":3000,"height":2000,"dpi":300}"##).expect("Print size:       10.00 x 6.67 in"),
        ])
        .aliases(aliases![
            alias("ppi-calculator", "Pixels per inch of a display"),
            alias("print-size-calculator", "Print size from pixels and DPI"),
        ]),
    ]
}

fn simplify(width: u64, height: u64) -> (u64, u64) {
    let divisor = width.gcd(&height).max(1);
    (width / divisor, height / divisor)
}

fn nearest(ratio: f64) -> (&'static str, f64) {
    COMMON_RATIOS
        .iter()
        .min_by(|a, b| (a.1 - ratio).abs().total_cmp(&(b.1 - ratio).abs()))
        .map_or(("1:1", 1.0), |(name, value)| (*name, *value))
}

fn aspect_ratio(args: &Args) -> Result<Output> {
    let width = args.int("width")? as u64;
    let height = args.int("height")? as u64;
    if args.has("new_width") && args.has("new_height") {
        return Err(bad("give `new_width` or `new_height`, not both"));
    }
    let (a, b) = simplify(width, height);
    let ratio = width as f64 / height as f64;
    let (name, value) = nearest(ratio);
    let exact = (value - ratio).abs() < 0.005;
    let orientation = match width.cmp(&height) {
        std::cmp::Ordering::Greater => "landscape",
        std::cmp::Ordering::Less => "portrait",
        std::cmp::Ordering::Equal => "square",
    };
    let mut lines = vec![
        ("Aspect ratio", format!("{a}:{b}")),
        ("Decimal", format!("{}:1", fixed(ratio, 4))),
        (
            "Nearest standard",
            format!("{name}{}", if exact { "" } else { " (approximate)" }),
        ),
        ("Orientation", orientation.to_owned()),
    ];
    let mut resized = Value::Null;
    if let Some(new_width) = args.opt_f64("new_width") {
        let new_height = new_width / ratio;
        lines.push((
            "Resized",
            format!("{} x {}", num(new_width), num(new_height)),
        ));
        resized = json!({ "width": clean(new_width), "height": clean(new_height), "height_rounded": new_height.round() });
    }
    if let Some(new_height) = args.opt_f64("new_height") {
        let new_width = new_height * ratio;
        lines.push((
            "Resized",
            format!("{} x {}", num(new_width), num(new_height)),
        ));
        resized = json!({ "width": clean(new_width), "height": clean(new_height), "width_rounded": new_width.round() });
    }
    Ok(Output::with(
        report(&lines),
        json!({
            "width": width,
            "height": height,
            "ratio": format!("{a}:{b}"),
            "ratio_width": a,
            "ratio_height": b,
            "decimal": clean(ratio),
            "nearest_standard": name,
            "matches_standard": exact,
            "orientation": orientation,
            "resized": resized,
        }),
    ))
}

fn resolution(args: &Args) -> Result<Output> {
    let mut width = args.int("width")? as f64;
    let mut height = args.int("height")? as f64;
    if let Some(scale) = args.opt_f64("scale") {
        width = (width * scale / 100.0).round().max(1.0);
        height = (height * scale / 100.0).round().max(1.0);
    }
    let w = width as u64;
    let h = height as u64;
    let pixels = w * h;
    let megapixels = pixels as f64 / 1e6;
    let (a, b) = simplify(w, h);
    let (standard, _) = nearest(width / height);
    let named = NAMED
        .iter()
        .find(|(nw, nh, _)| {
            (u64::from(*nw) == w && u64::from(*nh) == h)
                || (u64::from(*nw) == h && u64::from(*nh) == w)
        })
        .map(|(_, _, name)| *name);
    let dpi = args.int("dpi")? as f64;
    let print_w = width / dpi;
    let print_h = height / dpi;
    let bytes = pixels * 3;
    let text = report(&[
        ("Resolution", format!("{w} x {h}")),
        (
            "Name",
            named.unwrap_or("not a standard display size").to_owned(),
        ),
        ("Pixels", super::group(&pixels.to_string())),
        ("Megapixels", format!("{} MP", fixed(megapixels, 2))),
        (
            "Aspect ratio",
            format!("{a}:{b} (nearest standard {standard})"),
        ),
        (
            &format!("Print size at {} DPI", num(dpi)),
            format!(
                "{} x {} in ({} x {} cm)",
                fixed(print_w, 2),
                fixed(print_h, 2),
                fixed(print_w * 2.54, 1),
                fixed(print_h * 2.54, 1)
            ),
        ),
        ("Uncompressed 24-bit", crate::output::human_bytes(bytes)),
    ]);
    Ok(Output::with(
        text,
        json!({
            "width": w,
            "height": h,
            "name": named,
            "pixels": pixels,
            "megapixels": clean(megapixels),
            "aspect_ratio": format!("{a}:{b}"),
            "nearest_standard": standard,
            "dpi": dpi,
            "print_inches": { "width": clean(print_w), "height": clean(print_h) },
            "print_cm": { "width": clean(print_w * 2.54), "height": clean(print_h * 2.54) },
            "uncompressed_bytes": bytes,
        }),
    ))
}

fn dpi(args: &Args) -> Result<Output> {
    one_of(args, &["diagonal", "dpi"])?;
    let width = args.int("width")? as f64;
    let height = args.int("height")? as f64;
    let diagonal_px = width.hypot(height);
    if let Some(diagonal) = args.opt_f64("diagonal") {
        let ppi = diagonal_px / diagonal;
        let screen_w = width / ppi;
        let screen_h = height / ppi;
        let pitch = 25.4 / ppi;
        let text = report(&[
            ("Pixel density", format!("{} PPI", fixed(ppi, 2))),
            ("Dot pitch", format!("{} mm", fixed(pitch, 4))),
            (
                "Screen size",
                format!(
                    "{} x {} in ({} x {} cm)",
                    fixed(screen_w, 2),
                    fixed(screen_h, 2),
                    fixed(screen_w * 2.54, 1),
                    fixed(screen_h * 2.54, 1)
                ),
            ),
            ("Diagonal in pixels", fixed(diagonal_px, 1)),
        ]);
        return Ok(Output::with(
            text,
            json!({ "width": width, "height": height, "diagonal": clean(diagonal), "ppi": clean(ppi), "dot_pitch_mm": clean(pitch), "screen_inches": { "width": clean(screen_w), "height": clean(screen_h) }, "diagonal_pixels": clean(diagonal_px) }),
        ));
    }
    let dpi = args.f64("dpi")?;
    let print_w = width / dpi;
    let print_h = height / dpi;
    let text = report(&[
        (
            "Print size",
            format!("{} x {} in", fixed(print_w, 2), fixed(print_h, 2)),
        ),
        (
            "Print size (cm)",
            format!(
                "{} x {} cm",
                fixed(print_w * 2.54, 2),
                fixed(print_h * 2.54, 2)
            ),
        ),
        (
            "Print diagonal",
            format!("{} in", fixed(diagonal_px / dpi, 2)),
        ),
    ]);
    Ok(Output::with(
        text,
        json!({ "width": width, "height": height, "dpi": clean(dpi), "print_inches": { "width": clean(print_w), "height": clean(print_h) }, "print_cm": { "width": clean(print_w * 2.54), "height": clean(print_h * 2.54) } }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::calc::testing::{close, run_in};

    fn run(name: &str, args: serde_json::Value) -> anyhow::Result<Output> {
        run_in(&tools(), name, args)
    }

    #[test]
    fn ratios_and_density() {
        let out = run(
            "aspect-ratio",
            json!({ "width": 1920, "height": 1080, "new_width": 1280 }),
        )
        .unwrap();
        assert_eq!(out.data["ratio"], "16:9");
        close(&out.data["resized"]["height"], 720.0, 1e-9);
        let out = run("aspect-ratio", json!({ "width": 3440, "height": 1440 })).unwrap();
        assert_eq!(out.data["ratio"], "43:18");
        assert_eq!(out.data["nearest_standard"], "21:9");
        let out = run(
            "resolution-calculator",
            json!({ "width": 3840, "height": 2160 }),
        )
        .unwrap();
        assert_eq!(out.data["name"], "4K UHD");
        close(&out.data["megapixels"], 8.2944, 1e-9);
        let out = run(
            "dpi-calculator",
            json!({ "width": 1920, "height": 1080, "diagonal": 24 }),
        )
        .unwrap();
        close(&out.data["ppi"], 91.7878, 1e-4);
        let out = run(
            "print-size-calculator",
            json!({ "width": 3000, "height": 2000, "dpi": 300 }),
        )
        .unwrap();
        close(&out.data["print_inches"]["width"], 10.0, 1e-12);
        assert!(run("dpi-calculator", json!({ "width": 10, "height": 10 })).is_err());
    }

    #[test]
    fn screen_edges() {
        let out = run("aspect-ratio", json!({ "width": 1080, "height": 1920 })).unwrap();
        assert_eq!(out.data["ratio"], "9:16");
        assert!(
            out.text.contains("Orientation:       portrait"),
            "{}",
            out.text
        );
        let out = run("aspect-ratio", json!({ "width": 1000, "height": 1000 })).unwrap();
        assert_eq!(out.data["ratio"], "1:1");
        assert!(out.text.contains("square"), "{}", out.text);
        let out = run("aspect-ratio", json!({ "width": 1, "height": 1_000_000 })).unwrap();
        assert_eq!(out.data["ratio"], "1:1000000");
        assert!(
            run(
                "aspect-ratio",
                json!({ "width": 1920, "height": 1080, "new_width": 1, "new_height": 1 })
            )
            .is_err()
        );
        let out = run(
            "dpi-calculator",
            json!({ "width": 2560, "height": 1600, "diagonal": 13.3 }),
        )
        .unwrap();
        close(&out.data["ppi"], 226.98, 0.01);
        let out = run(
            "resolution-calculator",
            json!({ "width": 1_000_000, "height": 1_000_000, "scale": 10000, "dpi": 1 }),
        )
        .unwrap();
        assert!(out.text.contains("100000000 x 100000000"), "{}", out.text);
    }
}
