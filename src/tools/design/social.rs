use std::fmt::Write as _;

use anyhow::Result;
use serde_json::json;

use super::render::{self, Face, GRAPHIC, Metrics, Photo, RASTER, Rgba, esc, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, float, int, out, short};
use crate::{aliases, examples, params};

pub struct Platform {
    pub key: &'static str,
    pub width: u32,
    pub height: u32,
    pub safe: [f64; 4],
}

pub const PLATFORMS: &[Platform] = &[
    Platform {
        key: "og",
        width: 1200,
        height: 630,
        safe: [0.0, 0.0, 1200.0, 630.0],
    },
    Platform {
        key: "instagram-post",
        width: 1080,
        height: 1080,
        safe: [0.0, 0.0, 1080.0, 1080.0],
    },
    Platform {
        key: "instagram-portrait",
        width: 1080,
        height: 1350,
        safe: [0.0, 0.0, 1080.0, 1350.0],
    },
    Platform {
        key: "instagram-story",
        width: 1080,
        height: 1920,
        safe: [0.0, 250.0, 1080.0, 1420.0],
    },
    Platform {
        key: "x-post",
        width: 1600,
        height: 900,
        safe: [0.0, 0.0, 1600.0, 900.0],
    },
    Platform {
        key: "x-header",
        width: 1500,
        height: 500,
        safe: [380.0, 40.0, 1080.0, 330.0],
    },
    Platform {
        key: "linkedin-post",
        width: 1200,
        height: 627,
        safe: [0.0, 0.0, 1200.0, 627.0],
    },
    Platform {
        key: "linkedin-banner",
        width: 1584,
        height: 396,
        safe: [470.0, 30.0, 1084.0, 336.0],
    },
    Platform {
        key: "youtube-thumbnail",
        width: 1280,
        height: 720,
        safe: [0.0, 0.0, 1150.0, 720.0],
    },
    Platform {
        key: "youtube-banner",
        width: 2560,
        height: 1440,
        safe: [507.0, 508.5, 1546.0, 423.0],
    },
    Platform {
        key: "facebook-cover",
        width: 1640,
        height: 624,
        safe: [260.0, 40.0, 1120.0, 544.0],
    },
    Platform {
        key: "pinterest-pin",
        width: 1000,
        height: 1500,
        safe: [0.0, 0.0, 1000.0, 1500.0],
    },
];

const PLATFORM_KEYS: &[&str] = &[
    "og",
    "instagram-post",
    "instagram-portrait",
    "instagram-story",
    "x-post",
    "x-header",
    "linkedin-post",
    "linkedin-banner",
    "youtube-thumbnail",
    "youtube-banner",
    "facebook-cover",
    "pinterest-pin",
];

pub fn platform(key: &str) -> &'static Platform {
    PLATFORMS
        .iter()
        .find(|platform| platform.key == key)
        .unwrap_or(&PLATFORMS[0])
}

struct Theme {
    bg: &'static str,
    bg2: &'static str,
    fg: &'static str,
    accent: &'static str,
}

const THEMES: &[&str] = &[
    "midnight", "light", "sunset", "ocean", "forest", "grape", "mono",
];

fn theme(name: &str) -> Theme {
    match name {
        "light" => Theme {
            bg: "#ffffff",
            bg2: "#eef2ff",
            fg: "#0f172a",
            accent: "#4f46e5",
        },
        "sunset" => Theme {
            bg: "#f97316",
            bg2: "#db2777",
            fg: "#ffffff",
            accent: "#fde68a",
        },
        "ocean" => Theme {
            bg: "#0ea5e9",
            bg2: "#1e3a8a",
            fg: "#ffffff",
            accent: "#a5f3fc",
        },
        "forest" => Theme {
            bg: "#065f46",
            bg2: "#14532d",
            fg: "#ecfdf5",
            accent: "#6ee7b7",
        },
        "grape" => Theme {
            bg: "#7c3aed",
            bg2: "#312e81",
            fg: "#ffffff",
            accent: "#f0abfc",
        },
        "mono" => Theme {
            bg: "#111111",
            bg2: "#111111",
            fg: "#fafafa",
            accent: "#a3a3a3",
        },
        _ => Theme {
            bg: "#0f172a",
            bg2: "#1e1b4b",
            fg: "#f8fafc",
            accent: "#818cf8",
        },
    }
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "social-image-maker",
            Category::Social,
            "Design Open Graph, Instagram, X, LinkedIn, YouTube and other social graphics from a title, subtitle, logo and background (a background photo is darkened so the text stays legible); to only resize or crop a photo to a platform size without text, use social-image-resizer",
            params![
                short("title", "Headline").len(1, 200).pos(),
                choice("platform", "Target size and safe area", PLATFORM_KEYS).default("og"),
                short("subtitle", "Smaller text under the title").len(1, 300).optional(),
                short("label", "Small label above the title, such as a site or category").len(1, 60).optional(),
                short("footer", "Text at the bottom, such as a domain or handle").len(1, 80).optional(),
                choice("theme", "Color theme", THEMES).default("midnight"),
                short("background", "Background color (overrides the theme)").len(1, 40).optional(),
                short("background2", "Second background color for a gradient").len(1, 40).optional(),
                short("color", "Text color (overrides the theme)").len(1, 40).optional(),
                short("accent", "Accent color for the label and rule").len(1, 40).optional(),
                file("image", "Background photo, darkened for legibility").optional(),
                file("logo", "Logo image or SVG shown above the text").optional(),
                choice("align", "Text alignment", &["left", "center"]).default("left"),
                choice("format", "Image format (defaults to the output extension, else png)", GRAPHIC).optional(),
                out("Output image file"),
            ],
            social_image_maker,
        )
        .examples(examples![
            example("Open Graph card", r##"{"title":"Ship faster with Kimoyo","subtitle":"383 local tools in one binary","label":"Release","footer":"kimoyo.pulkit.page","logo":"{alpha}","output":"{out}/og.png"}"##).expect("width: 1200"),
            example("Instagram post with a photo and logo", r##"{"title":"Big news","platform":"instagram-post","image":"{photo}","logo":"{svg}","align":"center","output":"{out}/post.jpg"}"##).expect("width: 1080"),
            example("YouTube thumbnail with a custom gradient", r##"{"title":"I tried 383 tools","platform":"youtube-thumbnail","background":"#7c3aed","background2":"#db2777","color":"#ffffff","format":"svg","output":"{out}/thumb.svg"}"##).expect("height: 720"),
        ])
        .writes()
        .aliases(aliases![
            alias("og-image-maker", "Make a 1200x630 Open Graph image").preset(&[("platform", "og")]),
            alias("instagram-post-image", "Design a 1080x1080 Instagram post graphic with a title; to fit a photo as is, use social-image-resizer").preset(&[("platform", "instagram-post")]),
            alias("instagram-story-image", "Make a 1080x1920 Instagram story image with safe areas").preset(&[("platform", "instagram-story")]),
            alias("x-post-image", "Make a 1600x900 X (Twitter) post image").preset(&[("platform", "x-post")]),
            alias("x-header-image", "Make a 1500x500 X (Twitter) header").preset(&[("platform", "x-header")]),
            alias("linkedin-post-image", "Make a 1200x627 LinkedIn post image").preset(&[("platform", "linkedin-post")]),
            alias("linkedin-banner-image", "Make a 1584x396 LinkedIn banner").preset(&[("platform", "linkedin-banner")]),
            alias("youtube-thumbnail-image", "Make a 1280x720 YouTube thumbnail").preset(&[("platform", "youtube-thumbnail")]),
            alias("youtube-banner-image", "Make a 2560x1440 YouTube channel banner with the safe area").preset(&[("platform", "youtube-banner")]),
            alias("open-graph-image", "Make a social preview image for a link").preset(&[("platform", "og")]),
        ]),
        Tool::new(
            "social-image-resizer",
            Category::Social,
            "Fit a photo to a social platform size (Instagram post or story, X, LinkedIn, YouTube and more) with a blurred or solid background, or crop it, keeping the photo unchanged otherwise, with optional safe-area guides; to add a headline or logo, use social-image-maker",
            params![
                file("input", "Photo to fit").pos(),
                choice("platform", "Target size", PLATFORM_KEYS).default("instagram-post"),
                choice("mode", "blur fills with a blurred copy, solid with a color, crop fills by cropping", &["blur", "solid", "crop"]).default("blur"),
                short("background", "Fill color for solid mode").len(1, 40).default("#000000"),
                flag("guides", "Draw the platform safe area"),
                choice("format", "Image format (defaults to the output extension, else jpg)", RASTER).optional(),
                out("Output image file"),
            ],
            social_image_resizer,
        )
        .examples(examples![
            example("Instagram story with a blurred fill", r##"{"input":"{photo}","platform":"instagram-story","output":"{out}/story.jpg"}"##).expect("height: 1920"),
            example("YouTube thumbnail by cropping, with guides", r##"{"input":"{image}","platform":"youtube-thumbnail","mode":"crop","guides":true,"output":"{out}/thumb.png"}"##).expect("width: 1280"),
        ])
        .writes()
        .aliases(aliases![alias("social-media-resizer", "Resize a photo for a social platform")]),
        Tool::new(
            "profile-picture-maker",
            Category::Social,
            "Crop a photo into a circle, rounded or square profile picture with optional ring and background",
            params![
                file("input", "Photo").pos(),
                int("size", "Output width and height in pixels", 64, 4_096).default("1024"),
                choice("shape", "Picture shape", &["circle", "rounded", "square"]).default("circle"),
                float("zoom", "Zoom into the photo", 1.0, 5.0).default("1"),
                float("focus_x", "Horizontal center of the crop, 0 left to 1 right", 0.0, 1.0).default("0.5"),
                float("focus_y", "Vertical center of the crop, 0 top to 1 bottom", 0.0, 1.0).default("0.5"),
                short("background", "Fill behind the photo and outside the shape").len(1, 40).optional(),
                short("ring", "Ring color around the picture").len(1, 40).optional(),
                int("ring_width", "Ring width in percent of the size", 1, 20).default("4"),
                choice("format", "Image format (defaults to the output extension, else png)", RASTER).optional(),
                out("Output image file"),
            ],
            profile_picture,
        )
        .examples(examples![
            example("Round 512 pixel avatar", r##"{"input":"{photo}","size":512,"output":"{out}/avatar.png"}"##).expect("size: 512"),
            example("Rounded square with a ring, zoomed", r##"{"input":"{image}","shape":"rounded","ring":"#6366f1","zoom":1.5,"focus_x":0.4,"size":256,"output":"{out}/profile.webp"}"##).expect("format: webp"),
        ])
        .writes()
        .aliases(aliases![alias("avatar-maker", "Make a round avatar from a photo")]),
    ]
}

fn rect_contain(box_x: f64, box_y: f64, box_w: f64, box_h: f64, aspect: f64) -> [f64; 4] {
    let (w, h) = if box_w / box_h > aspect {
        (box_h * aspect, box_h)
    } else {
        (box_w, box_w / aspect)
    };
    [box_x + (box_w - w) / 2.0, box_y + (box_h - h) / 2.0, w, h]
}

fn image_tag(uri: &str, rect: [f64; 4], ratio: &str, extra: &str) -> String {
    format!(
        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{ratio}\" {extra} href=\"{uri}\"/>",
        num(rect[0]),
        num(rect[1]),
        num(rect[2]),
        num(rect[3])
    )
}

fn text_line(
    (x, y, anchor): (f64, f64, &str),
    face: Face,
    size: f64,
    fill: &str,
    extra: &str,
    text: &str,
) -> String {
    format!(
        "<text x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\" {} fill=\"{fill}\"{extra}>{}</text>",
        num(x),
        num(y),
        face.attrs(size),
        esc(text)
    )
}

fn social_image_maker(args: &Args) -> Result<Output> {
    let target = platform(args.str("platform")?);
    let base = theme(args.str("theme")?);
    let parse = |key: &str, fallback: &str| -> Result<Rgba> {
        Ok(render::opt_color(args, key)?
            .unwrap_or(Rgba::parse(fallback).unwrap_or(Rgba::rgb(0, 0, 0))))
    };
    let bg = parse("background", base.bg)?;
    let bg2 = if args.has("background2") {
        render::color(args, "background2")?
    } else if args.has("background") {
        bg
    } else {
        parse("background2", base.bg2)?
    };
    let fg = parse("color", base.fg)?;
    let accent = parse("accent", base.accent)?;
    let (width, height) = (target.width, target.height);
    let (w, h) = (f64::from(width), f64::from(height));
    let pad = (w.min(h) * 0.075).round();
    let [sx, sy, sw, sh] = target.safe;
    let (left, top, inner_w, inner_h) = (sx + pad, sy + pad, sw - pad * 2.0, sh - pad * 2.0);
    let center = args.str("align")? == "center";
    let anchor = if center { "middle" } else { "start" };
    let text_x = if center { left + inner_w / 2.0 } else { left };
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<defs><linearGradient id=\"bg\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient>\
<linearGradient id=\"shade\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#000\" stop-opacity=\"0.35\"/><stop offset=\"1\" stop-color=\"#000\" stop-opacity=\"0.8\"/></linearGradient></defs>\
<rect width=\"{width}\" height=\"{height}\" fill=\"url(#bg)\"/>",
        bg.css(),
        bg2.css()
    );
    if let Some(path) = args.opt_path("image") {
        let photo = Photo::open(&path)?;
        let scale = (w / f64::from(photo.width)).max(h / f64::from(photo.height));
        svg.push_str(&image_tag(
            &photo.uri(scale)?,
            [0.0, 0.0, w, h],
            "xMidYMid slice",
            "",
        ));
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"url(#shade)\"/>"
        );
    } else {
        let _ = write!(
            svg,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" fill-opacity=\"0.10\"/><circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" fill-opacity=\"0.07\"/>",
            num(w * 0.92),
            num(h * 0.1),
            num(w.max(h) * 0.28),
            accent.css(),
            num(w * 0.05),
            num(h * 1.02),
            num(w.max(h) * 0.22),
            accent.css()
        );
    }
    let mut block_top = top;
    let mut block_bottom = top + inner_h;
    let unit = inner_w.min(inner_h * 1.6);
    if let Some(path) = args.opt_path("logo") {
        let photo = Photo::open(&path)?;
        let logo_h = (unit * 0.09).max(24.0);
        let logo_w = (logo_h * photo.aspect()).min(inner_w * 0.5);
        let rect = rect_contain(
            if center {
                left + (inner_w - logo_w) / 2.0
            } else {
                left
            },
            top,
            logo_w,
            logo_h,
            photo.aspect(),
        );
        let scale = (rect[2] / f64::from(photo.width)) * 2.0;
        svg.push_str(&image_tag(&photo.uri(scale)?, rect, "xMidYMid meet", ""));
        block_top += logo_h + pad * 0.5;
    }
    let sans = Metrics::new(Face::Sans)?;
    let bold = Metrics::new(Face::Bold)?;
    let muted = Rgba { a: 200, ..fg }.css();
    if let Some(footer) = args.opt_str("footer") {
        let size = (unit * 0.034).max(14.0);
        let (size, lines) = sans.fit(footer, inner_w, 1, size, 10.0);
        let baseline = top + inner_h;
        if let Some(line) = lines.first() {
            svg.push_str(&text_line(
                (text_x, baseline, anchor),
                Face::Sans,
                size,
                &muted,
                "",
                line,
            ));
        }
        block_bottom -= size * 1.2 + pad * 0.5;
    }
    let available = (block_bottom - block_top).max(40.0);
    let title = args.str("title")?;
    let label = args.opt_str("label");
    let subtitle = args.opt_str("subtitle");
    let max_lines = if h > w * 1.2 {
        6
    } else if h < w * 0.4 {
        2
    } else {
        4
    };
    let mut title_max = (unit * 0.13).min(available * 0.4);
    let (mut title_size, mut title_lines, mut subtitle_size, mut subtitle_lines, mut label_size);
    loop {
        (title_size, title_lines) = bold.fit(
            title,
            inner_w,
            max_lines,
            title_max,
            (title_max * 0.4).max(12.0),
        );
        subtitle_size = (title_size * 0.42).max(12.0);
        subtitle_lines = subtitle.map_or_else(Vec::new, |text| {
            sans.fit(text, inner_w, 3, subtitle_size, subtitle_size).1
        });
        label_size = (title_size * 0.3).max(12.0);
        let total = block_height(
            title_size,
            title_lines.len(),
            subtitle_size,
            subtitle_lines.len(),
            label.map(|_| label_size),
        );
        if total <= available || title_max < 14.0 {
            break;
        }
        title_max *= 0.9;
    }
    let total = block_height(
        title_size,
        title_lines.len(),
        subtitle_size,
        subtitle_lines.len(),
        label.map(|_| label_size),
    );
    let mut cursor = block_top + ((available - total) / 2.0).max(0.0);
    if let Some(text) = label {
        let (size, lines) = bold.fit(&text.to_uppercase(), inner_w, 1, label_size, 10.0);
        cursor += size * bold.cap_height();
        if let Some(line) = lines.first() {
            svg.push_str(&text_line(
                (text_x, cursor, anchor),
                Face::Bold,
                size,
                &accent.css(),
                " letter-spacing=\"1.5\"",
                line,
            ));
        }
        let rule_w = (size * 2.4).round();
        let rule_x = if center {
            text_x - rule_w / 2.0
        } else {
            text_x
        };
        let _ = write!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"/>",
            num(rule_x),
            num(cursor + size * 0.55),
            num(rule_w),
            num((size * 0.16).max(2.0)),
            num((size * 0.08).max(1.0)),
            accent.css()
        );
        cursor += size * 1.6;
    }
    let title_line = title_size * 1.12;
    for (index, line) in title_lines.iter().enumerate() {
        let baseline = cursor + bold.cap_height() * title_size + index as f64 * title_line;
        svg.push_str(&text_line(
            (text_x, baseline, anchor),
            Face::Bold,
            title_size,
            &fg.css(),
            " letter-spacing=\"-0.5\"",
            line,
        ));
    }
    cursor +=
        bold.cap_height() * title_size + (title_lines.len().saturating_sub(1)) as f64 * title_line;
    if !subtitle_lines.is_empty() {
        cursor += subtitle_size * 1.1;
        let line_height = subtitle_size * 1.35;
        for (index, line) in subtitle_lines.iter().enumerate() {
            let baseline = cursor + sans.cap_height() * subtitle_size + index as f64 * line_height;
            svg.push_str(&text_line(
                (text_x, baseline, anchor),
                Face::Sans,
                subtitle_size,
                &muted,
                "",
                line,
            ));
        }
    }
    svg.push_str("</svg>");
    let format = render::format(args, GRAPHIC, "png");
    let path = output::target(args, None, &format!("{}-image", target.key), "", &format);
    render::save_graphic(&path, &svg, width, height, &format)?;
    Ok(Output::written(
        &[path],
        json!({
            "platform": target.key,
            "width": width,
            "height": height,
            "title_lines": title_lines,
            "title_size": (title_size * 10.0).round() / 10.0,
            "format": format,
        }),
    ))
}

fn block_height(
    title_size: f64,
    title_lines: usize,
    subtitle_size: f64,
    subtitle_lines: usize,
    label: Option<f64>,
) -> f64 {
    let mut total = 0.0;
    if let Some(size) = label {
        total += size * 0.75 + size * 1.6;
    }
    total += title_size * 0.75
        + title_lines.saturating_sub(1) as f64 * title_size * 1.12
        + title_size * 0.25;
    if subtitle_lines > 0 {
        total += subtitle_size * 1.1
            + subtitle_size * 0.75
            + (subtitle_lines - 1) as f64 * subtitle_size * 1.35;
    }
    total
}

fn guides(target: &Platform) -> String {
    let [x, y, w, h] = target.safe;
    let stroke = (f64::from(target.width.max(target.height)) / 400.0).max(2.0);
    format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#22d3ee\" stroke-width=\"{}\" stroke-dasharray=\"{} {}\"/>",
        num(x + stroke / 2.0),
        num(y + stroke / 2.0),
        num(w - stroke),
        num(h - stroke),
        num(stroke),
        num(stroke * 6.0),
        num(stroke * 4.0)
    )
}

fn social_image_resizer(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let photo = Photo::open(&input)?;
    let target = platform(args.str("platform")?);
    let mode = args.str("mode")?;
    let (width, height) = (target.width, target.height);
    let (w, h) = (f64::from(width), f64::from(height));
    let contain = (w / f64::from(photo.width)).min(h / f64::from(photo.height));
    let cover = (w / f64::from(photo.width)).max(h / f64::from(photo.height));
    let mut svg = render::svg_open(width, height);
    match mode {
        "crop" => svg.push_str(&image_tag(
            &photo.uri(cover)?,
            [0.0, 0.0, w, h],
            "xMidYMid slice",
            "",
        )),
        "solid" => {
            let fill = render::color(args, "background")?;
            let _ = write!(
                svg,
                "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
                fill.css()
            );
            svg.push_str(&image_tag(
                &photo.uri(contain)?,
                [0.0, 0.0, w, h],
                "xMidYMid meet",
                "",
            ));
        }
        _ => {
            let blur = w.max(h) * 0.035;
            let _ = write!(
                svg,
                "<defs><filter id=\"soft\" x=\"-20%\" y=\"-20%\" width=\"140%\" height=\"140%\" color-interpolation-filters=\"sRGB\"><feGaussianBlur stdDeviation=\"{}\"/></filter></defs><rect width=\"{width}\" height=\"{height}\" fill=\"#000\"/>",
                num(blur)
            );
            let spill = 0.12;
            svg.push_str(&image_tag(
                &photo.uri(cover * 0.25)?,
                [
                    -w * spill,
                    -h * spill,
                    w * (1.0 + 2.0 * spill),
                    h * (1.0 + 2.0 * spill),
                ],
                "xMidYMid slice",
                "filter=\"url(#soft)\"",
            ));
            let _ = write!(
                svg,
                "<rect width=\"{width}\" height=\"{height}\" fill=\"#000\" fill-opacity=\"0.18\"/>"
            );
            svg.push_str(&image_tag(
                &photo.uri(contain)?,
                [0.0, 0.0, w, h],
                "xMidYMid meet",
                "",
            ));
        }
    }
    if args.bool("guides") {
        svg.push_str(&guides(target));
    }
    svg.push_str("</svg>");
    let format = render::format(args, RASTER, "jpg");
    let path = output::target(args, Some(&input), "image", target.key, &format);
    render::save_graphic(&path, &svg, width, height, &format)?;
    Ok(Output::written(
        &[path],
        json!({ "platform": target.key, "width": width, "height": height, "mode": mode, "format": format }),
    ))
}

fn profile_picture(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let photo = Photo::open(&input)?;
    let size = args.uint("size")?;
    let s = f64::from(size);
    let shape = args.str("shape")?;
    let zoom = args.f64("zoom")?;
    let (pw, ph) = (f64::from(photo.width), f64::from(photo.height));
    let side = pw.min(ph) / zoom;
    let cx = (args.f64("focus_x")? * pw).clamp(side / 2.0, pw - side / 2.0);
    let cy = (args.f64("focus_y")? * ph).clamp(side / 2.0, ph - side / 2.0);
    let scale = s / side;
    let rect = [
        -(cx - side / 2.0) * scale,
        -(cy - side / 2.0) * scale,
        pw * scale,
        ph * scale,
    ];
    let background = render::opt_color(args, "background")?;
    let ring = render::opt_color(args, "ring")?;
    let ring_width = if ring.is_some() {
        s * args.f64("ring_width")? / 100.0
    } else {
        0.0
    };
    let clip = match shape {
        "circle" => format!("<circle cx=\"{0}\" cy=\"{0}\" r=\"{0}\"/>", num(s / 2.0)),
        "rounded" => format!(
            "<rect width=\"{0}\" height=\"{0}\" rx=\"{1}\"/>",
            num(s),
            num(s * 0.18)
        ),
        _ => format!("<rect width=\"{0}\" height=\"{0}\"/>", num(s)),
    };
    let mut svg = render::svg_open(size, size);
    let _ = write!(svg, "<defs><clipPath id=\"shape\">{clip}</clipPath></defs>");
    if let Some(fill) = background {
        let _ = write!(
            svg,
            "<rect width=\"{size}\" height=\"{size}\" fill=\"{}\"/>",
            fill.css()
        );
    }
    let _ = write!(
        svg,
        "<g clip-path=\"url(#shape)\">{}{}</g>",
        background.map_or_else(String::new, |fill| format!(
            "<rect width=\"{size}\" height=\"{size}\" fill=\"{}\"/>",
            fill.css()
        )),
        image_tag(&photo.uri(scale)?, rect, "none", "")
    );
    if let Some(color) = ring {
        let inset = ring_width / 2.0;
        let stroke = format!(
            "fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"",
            color.css(),
            num(ring_width)
        );
        let _ = match shape {
            "circle" => write!(
                svg,
                "<circle cx=\"{0}\" cy=\"{0}\" r=\"{1}\" {stroke}/>",
                num(s / 2.0),
                num(s / 2.0 - inset)
            ),
            "rounded" => write!(
                svg,
                "<rect x=\"{0}\" y=\"{0}\" width=\"{1}\" height=\"{1}\" rx=\"{2}\" {stroke}/>",
                num(inset),
                num(s - ring_width),
                num(s * 0.18 - inset)
            ),
            _ => write!(
                svg,
                "<rect x=\"{0}\" y=\"{0}\" width=\"{1}\" height=\"{1}\" {stroke}/>",
                num(inset),
                num(s - ring_width)
            ),
        };
    }
    svg.push_str("</svg>");
    let format = render::format(args, RASTER, "png");
    let path = output::target(args, Some(&input), "image", "profile", &format);
    render::save_graphic(&path, &svg, size, size, &format)?;
    Ok(Output::written(
        &[path],
        json!({ "size": size, "shape": shape, "format": format }),
    ))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use image::RgbaImage;
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    fn photo(dir: &Path) -> PathBuf {
        let path = dir.join("photo.png");
        RgbaImage::from_fn(400, 300, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 120, 255])
        })
        .save(&path)
        .unwrap();
        path
    }

    #[test]
    fn makes_every_platform_size() {
        let dir = tempfile::tempdir().unwrap();
        for target in PLATFORMS {
            let out = dir.path().join(format!("{}.png", target.key));
            let output = run(
                "social-image-maker",
                json!({ "title": "Ship faster with local tools", "subtitle": "Kimoyo runs everywhere", "label": "Blog", "platform": target.key, "output": out.to_string_lossy() }),
            )
            .unwrap();
            let image = image::open(&out).unwrap();
            assert_eq!(
                (image.width(), image.height()),
                (target.width, target.height),
                "{}",
                target.key
            );
            assert_ne!(output.data["title_lines"].as_array().unwrap().len(), 0);
        }
    }

    #[test]
    fn resizes_and_crops_photos() {
        let dir = tempfile::tempdir().unwrap();
        let input = photo(dir.path());
        let output = run("social-image-resizer", json!({ "input": input.to_string_lossy(), "platform": "instagram-story", "mode": "solid", "background": "#ff0000", "format": "png" })).unwrap();
        let image = image::open(&output.files[0]).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (1080, 1920));
        assert_eq!(image.get_pixel(540, 10).0, [255, 0, 0, 255]);
        assert!(output.files[0].ends_with("photo-instagram-story.png"));
        let output = run(
            "profile-picture-maker",
            json!({ "input": input.to_string_lossy(), "size": 256, "ring": "#00ff00" }),
        )
        .unwrap();
        let image = image::open(&output.files[0]).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (256, 256));
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert_eq!(image.get_pixel(128, 3).0, [0, 255, 0, 255]);
    }
}
