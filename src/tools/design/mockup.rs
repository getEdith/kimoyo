use std::fmt::Write as _;

use anyhow::Result;
use serde_json::json;

use super::render::{self, Face, GRAPHIC, Metrics, Photo, esc, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, int, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![Tool::new(
        "screenshot-mockup",
        Category::Design,
        "Frame a screenshot in a browser window, macOS or Windows window, phone or laptop, on a backdrop with a shadow",
        params![
            file("input", "Screenshot image").pos(),
            choice("frame", "Device or window frame", &["browser", "macos", "windows", "phone", "laptop"]).default("browser"),
            choice("theme", "Frame color scheme", &["light", "dark"]).default("light"),
            short("title", "Window title, or the address shown in the browser bar").len(1, 200).optional(),
            short("background", "Backdrop color (transparent allowed)").len(1, 40).default("#c7d2fe"),
            short("background2", "Second backdrop color for a gradient").len(1, 40).default("#fbcfe8"),
            int("padding", "Backdrop padding in pixels (default: 8 percent of the frame)", 0, 2_000).optional(),
            flag("no_shadow", "Leave out the drop shadow"),
            choice("format", "Image format (defaults to the output extension, else png)", GRAPHIC).optional(),
            out("Output image file"),
        ],
        screenshot_mockup,
    )
         .examples(examples![
             example("Browser window", r##"{"input":"{image}","title":"kimoyo.pulkit.page","output":"{out}/browser.png"}"##).expect("frame: browser"),
             example("Dark phone without a shadow", r##"{"input":"{photo}","frame":"phone","theme":"dark","no_shadow":true,"output":"{out}/phone.jpg"}"##).expect("frame: phone"),
         ])
    .writes()
    .aliases(aliases![
        alias("browser-mockup", "Put a screenshot in a browser window").preset(&[("frame", "browser")]),
        alias("macos-window-frame", "Put a screenshot in a macOS window").preset(&[("frame", "macos")]),
        alias("windows-window-frame", "Put a screenshot in a Windows 11 window").preset(&[("frame", "windows")]),
        alias("phone-mockup", "Put a screenshot on a phone").preset(&[("frame", "phone")]),
        alias("laptop-mockup", "Put a screenshot on a laptop").preset(&[("frame", "laptop")]),
        alias("device-mockup", "Put a screenshot in a device frame"),
    ])]
}

struct Colors {
    bar: &'static str,
    border: &'static str,
    text: &'static str,
    field: &'static str,
    icon: &'static str,
}

const LIGHT: Colors = Colors {
    bar: "#f3f4f6",
    border: "#d1d5db",
    text: "#374151",
    field: "#ffffff",
    icon: "#6b7280",
};

const DARK: Colors = Colors {
    bar: "#27272a",
    border: "#3f3f46",
    text: "#e4e4e7",
    field: "#18181b",
    icon: "#a1a1aa",
};

struct Frame {
    width: f64,
    height: f64,
    body: String,
}

fn traffic_lights(x: f64, cy: f64, s: f64) -> String {
    let mut out = String::new();
    for (index, color) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        let _ = write!(
            out,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{color}\"/>",
            num(x + 6.0 * s + index as f64 * 20.0 * s),
            num(cy),
            num(6.0 * s)
        );
    }
    out
}

fn fitted_text(text: &str, face: Face, size: f64, max_width: f64) -> Result<(f64, String)> {
    let (size, lines) = Metrics::new(face)?.fit(text, max_width.max(10.0), 1, size, 6.0);
    Ok((size, lines.into_iter().next().unwrap_or_default()))
}

fn window_frame(
    kind: &str,
    uri: &str,
    w: f64,
    h: f64,
    title: Option<&str>,
    colors: &Colors,
) -> Result<Frame> {
    let s = (w / 1280.0).clamp(0.6, 3.0);
    let bar = match kind {
        "browser" => 52.0 * s,
        "windows" => 36.0 * s,
        _ => 40.0 * s,
    };
    let radius = if kind == "windows" { 8.0 * s } else { 11.0 * s };
    let height = bar + h;
    let mut body = format!(
        "<clipPath id=\"window\"><rect width=\"{}\" height=\"{}\" rx=\"{}\"/></clipPath><g clip-path=\"url(#window)\"><rect width=\"{}\" height=\"{}\" fill=\"{}\"/><image x=\"0\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" href=\"{uri}\"/><rect y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/></g>",
        num(w),
        num(height),
        num(radius),
        num(w),
        num(height),
        colors.bar,
        num(bar),
        num(w),
        num(h),
        num(bar - s.max(1.0)),
        num(w),
        num(s.max(1.0)),
        colors.border
    );
    let cy = bar / 2.0;
    let text_size = 13.0 * s;
    match kind {
        "browser" => {
            body.push_str(&traffic_lights(14.0 * s, cy, s));
            let icon = format!(
                "stroke=\"{}\" stroke-width=\"{}\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\"",
                colors.icon,
                num(1.6 * s)
            );
            let arrows_x = 90.0 * s;
            let _ = write!(
                body,
                "<path d=\"M{} {}l-{} {}l{} {}\" {icon}/><path d=\"M{} {}l{} {}l-{} {}\" {icon}/>",
                num(arrows_x + 5.0 * s),
                num(cy - 6.0 * s),
                num(6.0 * s),
                num(6.0 * s),
                num(6.0 * s),
                num(6.0 * s),
                num(arrows_x + 28.0 * s),
                num(cy - 6.0 * s),
                num(6.0 * s),
                num(6.0 * s),
                num(6.0 * s),
                num(6.0 * s),
            );
            let field_x = 140.0 * s;
            let field_w = (w - field_x - 24.0 * s).max(40.0 * s);
            let field_h = 30.0 * s;
            let _ = write!(
                body,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                num(field_x),
                num(cy - field_h / 2.0),
                num(field_w),
                num(field_h),
                num(field_h / 2.0),
                colors.field,
                colors.border,
                num(s.max(1.0))
            );
            let lock_x = field_x + 16.0 * s;
            let _ = write!(
                body,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"/><path d=\"M{} {}v-{}a{} {} 0 0 1 {} 0v{}\" {icon}/>",
                num(lock_x),
                num(cy - 1.5 * s),
                num(9.0 * s),
                num(7.5 * s),
                num(1.5 * s),
                colors.icon,
                num(lock_x + 1.8 * s),
                num(cy - 1.5 * s),
                num(2.5 * s),
                num(2.7 * s),
                num(2.7 * s),
                num(5.4 * s),
                num(2.5 * s),
            );
            let address = title.unwrap_or("example.com");
            let (size, line) = fitted_text(address, Face::Sans, text_size, field_w - 48.0 * s)?;
            let _ = write!(
                body,
                "<text x=\"{}\" y=\"{}\" {} fill=\"{}\">{}</text>",
                num(lock_x + 18.0 * s),
                num(cy + size * 0.36),
                Face::Sans.attrs(size),
                colors.text,
                esc(&line)
            );
        }
        "macos" => {
            body.push_str(&traffic_lights(14.0 * s, cy, s));
            if let Some(title) = title {
                let (size, line) = fitted_text(title, Face::Bold, text_size, w - 180.0 * s)?;
                let _ = write!(
                    body,
                    "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" {} fill=\"{}\">{}</text>",
                    num(w / 2.0),
                    num(cy + size * 0.36),
                    Face::Bold.attrs(size),
                    colors.text,
                    esc(&line)
                );
            }
        }
        _ => {
            let button = 46.0 * s;
            let glyph = format!(
                "stroke=\"{}\" stroke-width=\"{}\" fill=\"none\"",
                colors.text,
                num(s.max(1.0))
            );
            let g = 5.0 * s;
            let close = w - button / 2.0;
            let maximize = w - button * 1.5;
            let minimize = w - button * 2.5;
            let _ = write!(
                body,
                "<path d=\"M{} {}h{}\" {glyph}/><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" {glyph}/><path d=\"M{} {}l{} {}M{} {}l-{} {}\" {glyph}/>",
                num(minimize - g),
                num(cy),
                num(g * 2.0),
                num(maximize - g),
                num(cy - g),
                num(g * 2.0),
                num(g * 2.0),
                num(s),
                num(close - g),
                num(cy - g),
                num(g * 2.0),
                num(g * 2.0),
                num(close + g),
                num(cy - g),
                num(g * 2.0),
                num(g * 2.0),
            );
            if let Some(title) = title {
                let (size, line) =
                    fitted_text(title, Face::Sans, 12.0 * s, w - button * 3.0 - 32.0 * s)?;
                let _ = write!(
                    body,
                    "<text x=\"{}\" y=\"{}\" {} fill=\"{}\">{}</text>",
                    num(14.0 * s),
                    num(cy + size * 0.36),
                    Face::Sans.attrs(size),
                    colors.text,
                    esc(&line)
                );
            }
        }
    }
    let _ = write!(
        body,
        "<rect x=\"{0}\" y=\"{0}\" width=\"{1}\" height=\"{2}\" rx=\"{3}\" fill=\"none\" stroke=\"{4}\" stroke-width=\"{5}\"/>",
        num(s.max(1.0) / 2.0),
        num(w - s.max(1.0)),
        num(height - s.max(1.0)),
        num(radius),
        colors.border,
        num(s.max(1.0))
    );
    Ok(Frame {
        width: w,
        height,
        body,
    })
}

fn phone_frame(photo: &Photo, dark: bool) -> Result<Frame> {
    let screen_w = f64::from(photo.width).clamp(320.0, 1320.0);
    let screen_h = screen_w / photo.aspect().clamp(9.0 / 21.0, 9.0 / 16.0);
    let bezel = screen_w * 0.045;
    let body_w = screen_w + bezel * 2.0;
    let body_h = screen_h + bezel * 2.0;
    let side = screen_w * 0.012;
    let width = body_w + side * 2.0;
    let scale = (screen_w / f64::from(photo.width)).max(screen_h / f64::from(photo.height));
    let uri = photo.uri(scale)?;
    let (body_color, edge, button) = if dark {
        ("#1c1c1e", "#3a3a3c", "#2c2c2e")
    } else {
        ("#e5e5ea", "#c7c7cc", "#d1d1d6")
    };
    let mut body = String::new();
    for (x, y, h) in [
        (0.0, body_h * 0.2, body_h * 0.05),
        (0.0, body_h * 0.28, body_h * 0.08),
        (0.0, body_h * 0.38, body_h * 0.08),
        (width - side * 1.6, body_h * 0.3, body_h * 0.12),
    ] {
        let _ = write!(
            body,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{button}\"/>",
            num(x),
            num(y),
            num(side * 1.6),
            num(h),
            num(side * 0.6)
        );
    }
    let screen_radius = screen_w * 0.115;
    let _ = write!(
        body,
        "<rect x=\"{}\" y=\"0\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{body_color}\" stroke=\"{edge}\" stroke-width=\"{}\"/>\
<clipPath id=\"screen\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"/></clipPath>\
<g clip-path=\"url(#screen)\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#000\"/><image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"xMidYMin slice\" href=\"{uri}\"/></g>\
<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"#000\"/>",
        num(side),
        num(body_w),
        num(body_h),
        num(screen_radius + bezel),
        num(screen_w * 0.006),
        num(side + bezel),
        num(bezel),
        num(screen_w),
        num(screen_h),
        num(screen_radius),
        num(side + bezel),
        num(bezel),
        num(screen_w),
        num(screen_h),
        num(side + bezel),
        num(bezel),
        num(screen_w),
        num(screen_h),
        num(side + body_w / 2.0 - screen_w * 0.15),
        num(bezel + screen_w * 0.03),
        num(screen_w * 0.3),
        num(screen_w * 0.085),
        num(screen_w * 0.0425),
    );
    Ok(Frame {
        width,
        height: body_h,
        body,
    })
}

fn laptop_frame(photo: &Photo, dark: bool) -> Result<Frame> {
    let screen_w = f64::from(photo.width).clamp(480.0, 2560.0);
    let screen_h = screen_w / photo.aspect().clamp(4.0 / 3.0, 2.0);
    let bezel = screen_w * 0.028;
    let lid_w = screen_w + bezel * 2.0;
    let lid_h = screen_h + bezel * 2.4;
    let base_w = lid_w * 1.16;
    let base_h = screen_w * 0.032;
    let width = base_w;
    let lid_x = (base_w - lid_w) / 2.0;
    let scale = (screen_w / f64::from(photo.width)).max(screen_h / f64::from(photo.height));
    let uri = photo.uri(scale)?;
    let (lid, base, shade) = if dark {
        ("#18181b", "#3f3f46", "#27272a")
    } else {
        ("#1f2937", "#d1d5db", "#9ca3af")
    };
    let mut body = String::new();
    let _ = write!(
        body,
        "<rect x=\"{}\" y=\"0\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{lid}\"/>\
<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#374151\"/>\
<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#000\"/>\
<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"xMidYMin slice\" href=\"{uri}\"/>\
<path d=\"M0 {}h{}v{}a{} {} 0 0 1 -{} {}h-{}a{} {} 0 0 1 -{} -{}z\" fill=\"{base}\"/>\
<path d=\"M{} {}h{}a{} {} 0 0 1 -{} {}h-{}a{} {} 0 0 1 -{} -{}z\" fill=\"{shade}\"/>",
        num(lid_x),
        num(lid_w),
        num(lid_h),
        num(bezel * 0.9),
        num(base_w / 2.0),
        num(bezel * 0.55),
        num(bezel * 0.16),
        num(lid_x + bezel),
        num(bezel),
        num(screen_w),
        num(screen_h),
        num(lid_x + bezel),
        num(bezel),
        num(screen_w),
        num(screen_h),
        num(lid_h),
        num(base_w),
        num(base_h * 0.55),
        num(base_h * 0.45),
        num(base_h * 0.45),
        num(base_h * 0.45),
        num(base_h * 0.45),
        num(base_w - base_h * 0.9),
        num(base_h * 0.45),
        num(base_h * 0.45),
        num(base_h * 0.45),
        num(base_h * 0.45),
        num(base_w / 2.0 - screen_w * 0.07),
        num(lid_h),
        num(screen_w * 0.14),
        num(base_h * 0.3),
        num(base_h * 0.3),
        num(base_h * 0.3),
        num(base_h * 0.3),
        num(screen_w * 0.14 - base_h * 0.6),
        num(base_h * 0.3),
        num(base_h * 0.3),
        num(base_h * 0.3),
        num(base_h * 0.3),
    );
    Ok(Frame {
        width,
        height: lid_h + base_h,
        body,
    })
}

fn screenshot_mockup(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let photo = Photo::open(&input)?;
    let kind = args.str("frame")?;
    let dark = args.str("theme")? == "dark";
    let title = args.opt_str("title");
    let frame = match kind {
        "phone" => phone_frame(&photo, dark)?,
        "laptop" => laptop_frame(&photo, dark)?,
        _ => {
            let (w, h) = (f64::from(photo.width), f64::from(photo.height));
            window_frame(
                kind,
                &photo.uri(1.0)?,
                w,
                h,
                title,
                if dark { &DARK } else { &LIGHT },
            )?
        }
    };
    let padding = args.opt_int("padding").map_or_else(
        || (frame.width.max(frame.height) * 0.08).round(),
        |value| value as f64,
    );
    let width = (frame.width + padding * 2.0).ceil() as u32;
    let height = (frame.height + padding * 2.0).ceil() as u32;
    let bg = render::color(args, "background")?;
    let bg2 = render::color(args, "background2")?;
    let shadow = !args.bool("no_shadow") && padding > 0.0;
    let unit = frame.width.max(frame.height);
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<defs><linearGradient id=\"bg\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient>\
<filter id=\"shadow\" x=\"-30%\" y=\"-30%\" width=\"160%\" height=\"160%\"><feDropShadow dx=\"0\" dy=\"{}\" stdDeviation=\"{}\" flood-color=\"#000\" flood-opacity=\"0.28\"/></filter></defs>",
        bg.css(),
        bg2.css(),
        num(unit * 0.012),
        num((unit * 0.018).min(padding * 0.45))
    );
    if bg.a > 0 || bg2.a > 0 {
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"url(#bg)\"/>"
        );
    }
    let _ = write!(
        svg,
        "<g transform=\"translate({} {})\"{}>{}</g></svg>",
        num(padding),
        num(padding),
        if shadow {
            " filter=\"url(#shadow)\""
        } else {
            ""
        },
        frame.body
    );
    let format = render::format(args, GRAPHIC, "png");
    let path = output::target(args, Some(&input), "image", kind, &format);
    render::save_graphic(&path, &svg, width, height, &format)?;
    Ok(Output::written(
        &[path],
        json!({ "frame": kind, "width": width, "height": height, "format": format }),
    ))
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn frames_screenshots() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("shot.png");
        RgbaImage::from_pixel(800, 500, image::Rgba([255, 0, 0, 255]))
            .save(&input)
            .unwrap();
        for frame in ["browser", "macos", "windows", "phone", "laptop"] {
            let output = run(
                "screenshot-mockup",
                json!({ "input": input.to_string_lossy(), "frame": frame, "padding": 40, "title": "kimoyo.dev" }),
            )
            .unwrap();
            let image = image::open(&output.files[0]).unwrap().to_rgba8();
            assert_eq!(
                image.width(),
                output.data["width"].as_u64().unwrap() as u32,
                "{frame}"
            );
            let center = image.get_pixel(image.width() / 2, image.height() / 2).0;
            assert_eq!(center, [255, 0, 0, 255], "{frame}");
        }
        let output = run(
            "screenshot-mockup",
            json!({ "input": input.to_string_lossy(), "padding": 0, "frame": "macos" }),
        )
        .unwrap();
        let image = image::open(&output.files[0]).unwrap();
        assert_eq!(image.width(), 800);
    }
}
