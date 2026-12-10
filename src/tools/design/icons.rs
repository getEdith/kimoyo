use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::RgbaImage;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use serde_json::json;

use super::render::{self, Face, GRAPHIC, Metrics, Photo, Rgba, esc, invalid, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, files, int, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "favicon-generator",
            Category::Design,
            "Turn an image or SVG into favicon.ico, PNG icons, an Apple touch icon and a web manifest",
            params![
                file("input", "Square-ish logo image or SVG").pos(),
                short("background", "Fill behind the image (default transparent; the Apple icon uses white)").len(1, 40).optional(),
                int("padding", "Space around the image, in percent of the icon size", 0, 40).default("0"),
                choice("fit", "contain keeps the whole image; cover fills the square and crops", &["contain", "cover"]).default("contain"),
                short("name", "App name for the web manifest").len(1, 60).default("My site"),
                short("theme_color", "Theme color for the web manifest").len(1, 40).default("#ffffff"),
                out("Output folder"),
            ],
            favicon_generator,
        )
        .examples(examples![
            example("Favicons from a PNG logo", r##"{"input":"{alpha}","output":"{out}/favicons"}"##).expect("favicon.ico"),
            example("From an SVG with padding on white", r##"{"input":"{svg}","padding":10,"background":"#ffffff","name":"Kimoyo","theme_color":"#0070f3","output":"{out}/icons"}"##).expect("Wrote 7 files"),
        ])
        .writes()
        .aliases(aliases![alias("ico-generator", "Make favicon.ico and PNG icons from an image")]),
        Tool::new(
            "text-favicon",
            Category::Design,
            "Make a favicon set from a letter, initials or an emoji on a colored shape",
            params![
                short("text", "One to three letters or an emoji").len(1, 12).pos(),
                choice("shape", "Background shape", &["square", "rounded", "circle", "none"]).default("rounded"),
                short("background", "Shape color").len(1, 40).default("#111827"),
                short("color", "Text color").len(1, 40).default("#ffffff"),
                int("font_size", "Text size in percent of the icon", 20, 100).default("62"),
                choice("weight", "Font weight", &["bold", "regular"]).default("bold"),
                short("name", "App name for the web manifest").len(1, 60).default("My site"),
                out("Output folder"),
            ],
            text_favicon,
        )
        .examples(examples![
            example("Single letter on a rounded square", r##"{"text":"K","output":"{out}/letter"}"##).expect("Wrote 8 files"),
            example("Initials in a circle", r##"{"text":"PK","shape":"circle","background":"#6366f1","color":"#ffffff","font_size":50,"name":"Pulkit","output":"{out}/initials"}"##).expect("favicon.ico"),
        ])
        .writes()
        .aliases(aliases![
            alias("emoji-favicon", "Make a favicon from an emoji"),
            alias("letter-favicon", "Make a favicon from a letter or initials"),
        ]),
        Tool::new(
            "app-icon-generator",
            Category::Design,
            "Make every iOS (AppIcon.appiconset with Contents.json), macOS (AppIcon.icns) and Android launcher icon size from one image",
            params![
                file("input", "Square app icon image or SVG, ideally 1024x1024").pos(),
                choice("platform", "Which platforms to export", &["all", "ios", "macos", "android"]).default("all"),
                short("background", "Fill behind the image; iOS icons are always opaque and default to white").len(1, 40).optional(),
                int("padding", "Space around the image, in percent of the icon size", 0, 40).default("0"),
                out("Output folder"),
            ],
            app_icon_generator,
        )
        .examples(examples![
            example("iOS, macOS and Android icons from an SVG", r##"{"input":"{svg}","output":"{out}/appicons"}"##).expect("Wrote 28 files"),
            example("iOS only on white", r##"{"input":"{alpha}","platform":"ios","background":"#ffffff","padding":8,"output":"{out}/ios"}"##).expect("Contents.json"),
        ])
        .writes()
        .aliases(aliases![
            alias("ios-app-icon", "Make all iOS app icon sizes").preset(&[("platform", "ios")]),
            alias("android-app-icon", "Make all Android launcher icon sizes").preset(&[("platform", "android")]),
            alias("macos-app-icon", "Make a macOS AppIcon.icns with every size from 16 to 1024 pixels").preset(&[("platform", "macos")]),
        ]),
        Tool::new(
            "sprite-sheet-generator",
            Category::Design,
            "Pack images into one PNG sprite sheet with matching CSS classes and a JSON frame map",
            params![
                files("input", "Images to pack").len(1, 500).pos(),
                choice("layout", "How to arrange the images", &["packed", "grid", "row", "column"]).default("packed"),
                int("padding", "Gap between images in pixels", 0, 64).default("2"),
                int("columns", "Columns for the grid layout (default: square-ish)", 1, 100).optional(),
                short("prefix", "CSS class prefix").len(1, 40).default("sprite"),
                out("Output PNG file; the .css and .json files are written beside it"),
            ],
            sprite_sheet,
        )
        .examples(examples![
            example("Packed sheet with CSS and JSON", r##"{"input":["{alpha}","{image}","{photo}"],"output":"{out}/sprites.png"}"##).expect("count: 3"),
            example("Grid layout with a custom prefix", r##"{"input":["{alpha}","{alpha}","{image}","{photo}"],"layout":"grid","columns":2,"padding":4,"prefix":"icon","output":"{out}/grid.png"}"##).expect("count: 4"),
        ])
        .writes()
        .aliases(aliases![alias("css-sprite-generator", "Combine icons into a CSS sprite")]),
        Tool::new(
            "placeholder-image",
            Category::Design,
            "Make a placeholder image of any size with its dimensions or custom text, as PNG, JPG, WebP or SVG",
            params![
                int("width", "Width in pixels", 1, 8_000).default("1200"),
                int("height", "Height in pixels", 1, 8_000).default("630"),
                short("text", "Label (default: WIDTHxHEIGHT)").len(1, 120).optional().pos(),
                short("background", "Background color").len(1, 40).default("#e5e7eb"),
                short("color", "Text color").len(1, 40).default("#6b7280"),
                choice("format", "Image format (defaults to the output extension, else png)", GRAPHIC).optional(),
                out("Output image file"),
            ],
            placeholder_image,
        )
        .examples(examples![
            example("800x450 placeholder", r##"{"width":800,"height":450,"output":"{out}/placeholder.png"}"##).expect("height: 450"),
            example("Labeled SVG banner", r##"{"text":"Hero image","width":1200,"height":630,"background":"#0f172a","color":"#e2e8f0","format":"svg","output":"{out}/hero.svg"}"##).expect("format: svg"),
        ])
        .writes()
        .aliases(aliases![alias("dummy-image", "Make a dummy image of any size")]),
    ]
}

fn save_png(path: &Path, image: &RgbaImage) -> Result<()> {
    output::write(path, &render::encode(image, "png", 0)?)
}

fn flatten_rgba(image: &RgbaImage, background: Rgba) -> RgbaImage {
    let flat = render::flatten(
        image,
        Rgba {
            a: 255,
            ..background
        },
    );
    let mut out = RgbaImage::new(image.width(), image.height());
    for (pixel, [r, g, b]) in out.pixels_mut().zip(flat.as_chunks::<3>().0) {
        pixel.0 = [*r, *g, *b, 255];
    }
    out
}

fn ico_bytes(images: &[RgbaImage]) -> Result<Vec<u8>> {
    let mut encoded = Vec::new();
    for image in images {
        encoded.push((render::encode(image, "png", 0)?, image.width()));
    }
    let frames: Vec<IcoFrame<'_>> = encoded
        .iter()
        .map(|(bytes, size)| {
            IcoFrame::with_encoded(
                bytes.as_slice(),
                *size,
                *size,
                image::ExtendedColorType::Rgba8,
            )
        })
        .collect::<Result<_, _>>()
        .context("cannot build ICO frames")?;
    let mut out = Vec::new();
    IcoEncoder::new(&mut out)
        .encode_images(&frames)
        .context("cannot encode ICO")?;
    Ok(out)
}

struct FaviconSet<'a> {
    draw: &'a dyn Fn(u32) -> Result<RgbaImage>,
    apple_background: Rgba,
    svg: Option<&'a str>,
    name: &'a str,
    theme: Rgba,
}

fn write_favicons(dir: &Path, set: &FaviconSet<'_>) -> Result<(Vec<PathBuf>, String)> {
    let mut written = Vec::new();
    let small: Vec<RgbaImage> = [16, 32, 48]
        .into_iter()
        .map(|size| (set.draw)(size))
        .collect::<Result<_>>()?;
    let ico = dir.join("favicon.ico");
    output::write(&ico, &ico_bytes(&small)?)?;
    written.push(ico);
    for (image, name) in small.iter().zip(["favicon-16x16.png", "favicon-32x32.png"]) {
        let path = dir.join(name);
        save_png(&path, image)?;
        written.push(path);
    }
    let apple = dir.join("apple-touch-icon.png");
    save_png(
        &apple,
        &flatten_rgba(&(set.draw)(180)?, set.apple_background),
    )?;
    written.push(apple);
    for size in [192, 512] {
        let path = dir.join(format!("android-chrome-{size}x{size}.png"));
        save_png(&path, &(set.draw)(size)?)?;
        written.push(path);
    }
    if let Some(svg) = set.svg {
        let path = dir.join("favicon.svg");
        output::write(&path, svg.as_bytes())?;
        written.push(path);
    }
    let short_name: String = set.name.chars().take(12).collect();
    let manifest = json!({
        "name": set.name,
        "short_name": short_name,
        "icons": [
            { "src": "/android-chrome-192x192.png", "sizes": "192x192", "type": "image/png" },
            { "src": "/android-chrome-512x512.png", "sizes": "512x512", "type": "image/png" },
        ],
        "theme_color": set.theme.hex(),
        "background_color": set.theme.hex(),
        "display": "standalone",
    });
    let manifest_path = dir.join("site.webmanifest");
    output::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest)
            .context("cannot write manifest")?
            .as_bytes(),
    )?;
    written.push(manifest_path);
    let mut html = String::from("<link rel=\"icon\" href=\"/favicon.ico\" sizes=\"48x48\">\n");
    if set.svg.is_some() {
        html.push_str("<link rel=\"icon\" href=\"/favicon.svg\" type=\"image/svg+xml\">\n");
    }
    html.push_str(
        "<link rel=\"icon\" type=\"image/png\" sizes=\"32x32\" href=\"/favicon-32x32.png\">\n\
<link rel=\"icon\" type=\"image/png\" sizes=\"16x16\" href=\"/favicon-16x16.png\">\n\
<link rel=\"apple-touch-icon\" sizes=\"180x180\" href=\"/apple-touch-icon.png\">\n\
<link rel=\"manifest\" href=\"/site.webmanifest\">",
    );
    let _ = write!(
        html,
        "\n<meta name=\"theme-color\" content=\"{}\">",
        set.theme.hex()
    );
    Ok((written, html))
}

fn padded(
    photo: &Photo,
    size: u32,
    padding: i64,
    cover: bool,
    background: Option<Rgba>,
) -> Result<RgbaImage> {
    let inner = ((f64::from(size) * (1.0 - 2.0 * padding as f64 / 100.0)).round() as u32).max(1);
    let fitted = photo.square(inner, cover)?;
    let mut canvas = RgbaImage::from_pixel(
        size,
        size,
        image::Rgba(background.map_or([0, 0, 0, 0], |c| [c.r, c.g, c.b, c.a])),
    );
    let offset = i64::from((size - inner) / 2);
    image::imageops::overlay(&mut canvas, &fitted, offset, offset);
    Ok(canvas)
}

fn favicon_generator(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let photo = Photo::open(&input)?;
    let background = render::opt_color(args, "background")?;
    let padding = args.int("padding")?;
    let cover = args.str("fit")? == "cover";
    let theme = render::color(args, "theme_color")?;
    let draw = |size: u32| padded(&photo, size, padding, cover, background);
    let dir = render::out_dir(args, Some(&input), "favicons")?;
    let svg_text = match (&photo.picture, padding, background) {
        (render::Picture::Vector(text, _), 0, None) => Some(text.as_str()),
        _ => None,
    };
    let (written, html) = write_favicons(
        &dir,
        &FaviconSet {
            draw: &draw,
            apple_background: background.unwrap_or(Rgba::rgb(255, 255, 255)),
            svg: svg_text,
            name: args.str("name")?,
            theme,
        },
    )?;
    let mut result = Output::written(
        &written,
        json!({ "folder": dir.display().to_string(), "html": html, "ico_sizes": [16, 32, 48] }),
    );
    result.text = format!(
        "Wrote {} files to {}\n\nAdd to <head>:\n{html}",
        written.len(),
        dir.display()
    );
    Ok(result)
}

pub fn shape_path(shape: &str, size: f64, fill: &str) -> String {
    match shape {
        "circle" => format!(
            "<circle cx=\"{0}\" cy=\"{0}\" r=\"{0}\" fill=\"{fill}\"/>",
            num(size / 2.0)
        ),
        "rounded" => format!(
            "<rect width=\"{0}\" height=\"{0}\" rx=\"{1}\" fill=\"{fill}\"/>",
            num(size),
            num(size * 0.22)
        ),
        "square" => format!(
            "<rect width=\"{0}\" height=\"{0}\" fill=\"{fill}\"/>",
            num(size)
        ),
        _ => String::new(),
    }
}

pub fn text_icon_svg(
    text: &str,
    shape: &str,
    background: Rgba,
    color: Rgba,
    percent: f64,
    bold: bool,
) -> Result<String> {
    let face = if bold { Face::Bold } else { Face::Sans };
    let metrics = Metrics::new(face)?;
    let covered = text.chars().all(|c| c.is_whitespace() || metrics.covers(c));
    let mut size = 512.0 * percent / 100.0;
    let width = metrics.width(text, size);
    let limit = if shape == "circle" { 360.0 } else { 420.0 };
    if covered && width > limit {
        size *= limit / width;
    }
    if !covered {
        size *= if shape == "circle" { 0.78 } else { 0.85 };
    }
    let baseline = if covered {
        256.0 + metrics.cap_height() * size / 2.0
    } else {
        256.0 + size * 0.34
    };
    Ok(format!(
        "{}{}<text x=\"256\" y=\"{}\" text-anchor=\"middle\" {} fill=\"{}\">{}</text></svg>",
        render::svg_open(512, 512),
        shape_path(shape, 512.0, &background.css()),
        num(baseline),
        face.attrs(size),
        color.css(),
        esc(text)
    ))
}

fn text_favicon(args: &Args) -> Result<Output> {
    let text = args.str("text")?.trim();
    if text.is_empty() {
        return Err(invalid("`text` is blank"));
    }
    let shape = args.str("shape")?;
    let background = render::color(args, "background")?;
    let color = render::color(args, "color")?;
    let svg = text_icon_svg(
        text,
        shape,
        background,
        color,
        args.int("font_size")? as f64,
        args.str("weight")? == "bold",
    )?;
    let tree = render::tree(&svg, render::font_db(&svg, None))?;
    let draw = |size: u32| render::render_tree(&tree, size, size, None);
    let dir = render::out_dir(args, None, "favicons")?;
    let (written, html) = write_favicons(
        &dir,
        &FaviconSet {
            draw: &draw,
            apple_background: if shape == "none" {
                Rgba::rgb(255, 255, 255)
            } else {
                background
            },
            svg: Some(&svg),
            name: args.str("name")?,
            theme: background,
        },
    )?;
    let mut result = Output::written(
        &written,
        json!({ "folder": dir.display().to_string(), "html": html, "text": text }),
    );
    result.text = format!(
        "Wrote {} files to {}\n\nAdd to <head>:\n{html}",
        written.len(),
        dir.display()
    );
    Ok(result)
}

const IOS_ICONS: &[(&str, &str, u32, &str)] = &[
    ("iphone", "20", 2, "40"),
    ("iphone", "20", 3, "60"),
    ("iphone", "29", 2, "58"),
    ("iphone", "29", 3, "87"),
    ("iphone", "40", 2, "80"),
    ("iphone", "40", 3, "120"),
    ("iphone", "60", 2, "120"),
    ("iphone", "60", 3, "180"),
    ("ipad", "20", 1, "20"),
    ("ipad", "20", 2, "40"),
    ("ipad", "29", 1, "29"),
    ("ipad", "29", 2, "58"),
    ("ipad", "40", 1, "40"),
    ("ipad", "40", 2, "80"),
    ("ipad", "76", 1, "76"),
    ("ipad", "76", 2, "152"),
    ("ipad", "83.5", 2, "167"),
    ("ios-marketing", "1024", 1, "1024"),
];

const ANDROID_ICONS: &[(&str, u32)] = &[
    ("mdpi", 48),
    ("hdpi", 72),
    ("xhdpi", 96),
    ("xxhdpi", 144),
    ("xxxhdpi", 192),
];

fn circle_mask(image: &RgbaImage) -> RgbaImage {
    let mut out = image.clone();
    let size = f64::from(image.width());
    let radius = size / 2.0;
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let dx = f64::from(x) + 0.5 - radius;
        let dy = f64::from(y) + 0.5 - radius;
        let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        pixel.0[3] = (f64::from(pixel.0[3]) * coverage).round() as u8;
    }
    out
}

fn app_icon_generator(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let photo = Photo::open(&input)?;
    let platform = args.str("platform")?;
    let background = render::opt_color(args, "background")?;
    let padding = args.int("padding")?;
    let dir = render::out_dir(args, Some(&input), "app-icons")?;
    let mut written = Vec::new();
    let mut counts = serde_json::Map::new();
    if matches!(platform, "all" | "ios") {
        let set = dir.join("ios").join("AppIcon.appiconset");
        let fill = background.unwrap_or(Rgba::rgb(255, 255, 255));
        let mut images = Vec::new();
        let mut done = HashSet::new();
        for (idiom, points, scale, pixels) in IOS_ICONS {
            let name = format!("Icon-{points}@{scale}x.png");
            if done.insert(name.clone()) {
                let size: u32 = pixels.parse().context("bad icon size")?;
                let image = flatten_rgba(&padded(&photo, size, padding, false, Some(fill))?, fill);
                let path = set.join(&name);
                save_png(&path, &image)?;
                written.push(path);
            }
            images.push(json!({
                "size": format!("{points}x{points}"),
                "idiom": idiom,
                "filename": name,
                "scale": format!("{scale}x"),
            }));
        }
        let contents = json!({ "images": images, "info": { "version": 1, "author": "xcode" } });
        let path = set.join("Contents.json");
        output::write(
            &path,
            serde_json::to_string_pretty(&contents)
                .context("cannot write Contents.json")?
                .as_bytes(),
        )?;
        written.push(path);
        drop(counts.insert("ios".to_owned(), json!(done.len())));
    }
    if matches!(platform, "all" | "macos") {
        let image = padded(&photo, 1024, padding, false, background)?;
        let bytes = crate::tools::image::encode(
            &image::DynamicImage::ImageRgba8(image),
            crate::tools::image::Format::Icns,
            crate::tools::image::Encoding::default(),
        )?;
        let path = dir.join("macos").join("AppIcon.icns");
        output::write(&path, &bytes)?;
        written.push(path);
        drop(counts.insert("macos".to_owned(), json!(10)));
    }
    if matches!(platform, "all" | "android") {
        let root = dir.join("android");
        for (density, size) in ANDROID_ICONS {
            let image = padded(&photo, *size, padding, false, background)?;
            let folder = root.join(format!("mipmap-{density}"));
            let square = folder.join("ic_launcher.png");
            save_png(&square, &image)?;
            let round = folder.join("ic_launcher_round.png");
            save_png(
                &round,
                &circle_mask(&padded(&photo, *size, padding, true, background)?),
            )?;
            written.extend([square, round]);
        }
        let store = root.join("playstore-icon.png");
        save_png(&store, &padded(&photo, 512, padding, false, background)?)?;
        written.push(store);
        drop(counts.insert("android".to_owned(), json!(ANDROID_ICONS.len() * 2 + 1)));
    }
    let mut result = Output::written(
        &written,
        json!({ "folder": dir.display().to_string(), "icons": counts }),
    );
    result.text = format!("Wrote {} files to {}", written.len(), dir.display());
    Ok(result)
}

fn css_name(path: &Path, used: &mut HashSet<String>) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut name: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    name = name.trim_matches('-').to_string();
    if name.is_empty() {
        name = String::from("image");
    }
    let base = name.clone();
    let mut index = 2;
    while !used.insert(name.clone()) {
        name = format!("{base}-{index}");
        index += 1;
    }
    name
}

struct Placed {
    name: String,
    image: RgbaImage,
    x: u32,
    y: u32,
}

fn pack(images: &mut [Placed], layout: &str, padding: u32, columns: Option<usize>) -> (u32, u32) {
    match layout {
        "row" => {
            let mut x = 0;
            let mut height = 0;
            for item in images.iter_mut() {
                item.x = x;
                item.y = 0;
                x += item.image.width() + padding;
                height = height.max(item.image.height());
            }
            (x.saturating_sub(padding).max(1), height.max(1))
        }
        "column" => {
            let mut y = 0;
            let mut width = 0;
            for item in images.iter_mut() {
                item.x = 0;
                item.y = y;
                y += item.image.height() + padding;
                width = width.max(item.image.width());
            }
            (width.max(1), y.saturating_sub(padding).max(1))
        }
        "grid" => {
            let count = images.len();
            let columns = columns
                .unwrap_or_else(|| (count as f64).sqrt().ceil() as usize)
                .clamp(1, count.max(1));
            let cell_w = images
                .iter()
                .map(|item| item.image.width())
                .max()
                .unwrap_or(1);
            let cell_h = images
                .iter()
                .map(|item| item.image.height())
                .max()
                .unwrap_or(1);
            for (index, item) in images.iter_mut().enumerate() {
                item.x = (index % columns) as u32 * (cell_w + padding);
                item.y = (index / columns) as u32 * (cell_h + padding);
            }
            let rows = count.div_ceil(columns) as u32;
            (
                columns as u32 * (cell_w + padding) - padding,
                rows * (cell_h + padding) - padding,
            )
        }
        _ => {
            let area: u64 = images
                .iter()
                .map(|item| {
                    u64::from(item.image.width() + padding)
                        * u64::from(item.image.height() + padding)
                })
                .sum();
            let widest = images
                .iter()
                .map(|item| item.image.width())
                .max()
                .unwrap_or(1);
            let target = ((area as f64).sqrt().ceil() as u32).max(widest);
            let mut order: Vec<usize> = (0..images.len()).collect();
            order.sort_by(|a, b| {
                images[*b]
                    .image
                    .height()
                    .cmp(&images[*a].image.height())
                    .then(a.cmp(b))
            });
            let (mut x, mut y, mut shelf, mut width) = (0, 0, 0, 0);
            for index in order {
                let item = &mut images[index];
                if x > 0 && x + item.image.width() > target {
                    x = 0;
                    y += shelf + padding;
                    shelf = 0;
                }
                item.x = x;
                item.y = y;
                x += item.image.width() + padding;
                shelf = shelf.max(item.image.height());
                width = width.max(x - padding);
            }
            (width.max(1), (y + shelf).max(1))
        }
    }
}

fn sprite_sheet(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let padding = args.uint("padding")?;
    let prefix = args.str("prefix")?;
    if !prefix
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(invalid("`prefix` may hold only letters, digits, - and _"));
    }
    let mut used = HashSet::new();
    let mut images = Vec::new();
    for path in &inputs {
        images.push(Placed {
            name: css_name(path, &mut used),
            image: render::load_rgba(path)?,
            x: 0,
            y: 0,
        });
    }
    let (width, height) = pack(
        &mut images,
        args.str("layout")?,
        padding,
        args.opt_int("columns").map(|value| value as usize),
    );
    render::check_size(width, height)?;
    let mut sheet = RgbaImage::new(width, height);
    for item in &images {
        image::imageops::overlay(
            &mut sheet,
            &item.image,
            i64::from(item.x),
            i64::from(item.y),
        );
    }
    let png = output::target(args, None, "sprite-sheet", "", "png");
    let css_path = png.with_extension("css");
    let json_path = png.with_extension("json");
    let file_name = png
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut css = format!(
        ".{prefix} {{\n  display: inline-block;\n  background-image: url(\"{file_name}\");\n  background-repeat: no-repeat;\n}}\n"
    );
    let mut frames = serde_json::Map::new();
    for item in &images {
        let (w, h) = item.image.dimensions();
        let _ = write!(
            css,
            "\n.{prefix}-{} {{\n  width: {w}px;\n  height: {h}px;\n  background-position: {} {};\n}}\n",
            item.name,
            if item.x == 0 {
                "0".to_owned()
            } else {
                format!("-{}px", item.x)
            },
            if item.y == 0 {
                "0".to_owned()
            } else {
                format!("-{}px", item.y)
            },
        );
        drop(frames.insert(
            item.name.clone(),
            json!({ "x": item.x, "y": item.y, "w": w, "h": h }),
        ));
    }
    let map = json!({ "image": file_name, "width": width, "height": height, "frames": frames });
    save_png(&png, &sheet)?;
    output::write(&css_path, css.as_bytes())?;
    output::write(
        &json_path,
        serde_json::to_string_pretty(&map)
            .context("cannot write JSON")?
            .as_bytes(),
    )?;
    Ok(Output::written(
        &[png, css_path, json_path],
        json!({ "width": width, "height": height, "count": images.len() }),
    ))
}

pub fn placeholder_svg(
    width: u32,
    height: u32,
    label: &str,
    background: Rgba,
    color: Rgba,
) -> Result<String> {
    let metrics = Metrics::new(Face::Bold)?;
    let (w, h) = (f64::from(width), f64::from(height));
    let (size, lines) = metrics.fit(label, w * 0.84, 3, (w.min(h) * 0.16).max(6.0), 4.0);
    let line_height = size * 1.2;
    let block = line_height * lines.len() as f64;
    let first = h / 2.0 - block / 2.0 + line_height / 2.0 + metrics.cap_height() * size / 2.0;
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
        background.css()
    );
    for (index, line) in lines.iter().enumerate() {
        let _ = write!(
            svg,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" {} fill=\"{}\">{}</text>",
            num(w / 2.0),
            num(first + index as f64 * line_height),
            Face::Bold.attrs(size),
            color.css(),
            esc(line)
        );
    }
    svg.push_str("</svg>");
    Ok(svg)
}

fn placeholder_image(args: &Args) -> Result<Output> {
    let width = args.uint("width")?;
    let height = args.uint("height")?;
    let label = args
        .opt_str("text")
        .map_or_else(|| format!("{width}\u{d7}{height}"), str::to_owned);
    let svg = placeholder_svg(
        width,
        height,
        &label,
        render::color(args, "background")?,
        render::color(args, "color")?,
    )?;
    let format = render::format(args, GRAPHIC, "png");
    let path = output::target(
        args,
        None,
        &format!("placeholder-{width}x{height}"),
        "",
        &format,
    );
    render::save_graphic(&path, &svg, width, height, &format)?;
    Ok(Output::written(
        &[path],
        json!({ "width": width, "height": height, "format": format, "text": label }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    fn logo(dir: &Path) -> PathBuf {
        let path = dir.join("logo.png");
        let image = RgbaImage::from_fn(300, 200, |x, _| {
            if x < 150 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        image.save(&path).unwrap();
        path
    }

    #[test]
    fn favicons_from_image() {
        let dir = tempfile::tempdir().unwrap();
        let input = logo(dir.path());
        let out = dir.path().join("icons");
        let output = run(
            "favicon-generator",
            json!({ "input": input.to_string_lossy(), "output": out.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.files.len(), 7);
        let ico = std::fs::read(out.join("favicon.ico")).unwrap();
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 3);
        let sizes: Vec<u8> = (0..3).map(|index| ico[6 + index * 16]).collect();
        assert_eq!(sizes, vec![16, 32, 48]);
        let apple = image::open(out.join("apple-touch-icon.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!(apple.dimensions(), (180, 180));
        assert_eq!(apple.get_pixel(5, 5).0, [255, 255, 255, 255]);
        assert_eq!(apple.get_pixel(40, 90).0, [255, 0, 0, 255]);
        let manifest: Value =
            serde_json::from_slice(&std::fs::read(out.join("site.webmanifest")).unwrap()).unwrap();
        assert_eq!(manifest["icons"][1]["sizes"], "512x512");
        assert!(
            output.data["html"]
                .as_str()
                .unwrap()
                .contains("apple-touch-icon")
        );
    }

    #[test]
    fn text_favicon_and_app_icons() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("fav");
        let output = run(
            "text-favicon",
            json!({ "text": "K", "output": out.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.files.len(), 8);
        let big = image::open(out.join("android-chrome-512x512.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!(big.get_pixel(2, 2).0[3], 0);
        assert_eq!(big.get_pixel(60, 256).0, [17, 24, 39, 255]);
        let input = logo(dir.path());
        let icons = dir.path().join("app");
        let output = run(
            "app-icon-generator",
            json!({ "input": input.to_string_lossy(), "output": icons.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.data["icons"]["ios"], 15);
        assert_eq!(output.data["icons"]["android"], 11);
        assert_eq!(output.data["icons"]["macos"], 10);
        let icns = crate::tools::image::load(&icons.join("macos/AppIcon.icns")).unwrap();
        assert_eq!(icns.width(), 1024);
        let marketing = image::open(icons.join("ios/AppIcon.appiconset/Icon-1024@1x.png")).unwrap();
        assert_eq!(marketing.width(), 1024);
        let round = image::open(icons.join("android/mipmap-xxxhdpi/ic_launcher_round.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!(round.dimensions(), (192, 192));
        assert_eq!(round.get_pixel(0, 0).0[3], 0);
        let contents: Value = serde_json::from_slice(
            &std::fs::read(icons.join("ios/AppIcon.appiconset/Contents.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(contents["images"].as_array().unwrap().len(), 18);
    }

    #[test]
    fn packs_sprites() {
        let dir = tempfile::tempdir().unwrap();
        let mut inputs = Vec::new();
        for (index, (w, h)) in [(32, 32), (16, 48), (64, 20)].into_iter().enumerate() {
            let path = dir.path().join(format!("icon {index}.png"));
            RgbaImage::from_pixel(w, h, image::Rgba([index as u8 * 80, 10, 10, 255]))
                .save(&path)
                .unwrap();
            inputs.push(path.to_string_lossy().into_owned());
        }
        let out = dir.path().join("sheet.png");
        let output = run("sprite-sheet-generator", json!({ "input": inputs, "layout": "row", "padding": 0, "output": out.to_string_lossy() })).unwrap();
        assert_eq!(output.data["width"], 112);
        assert_eq!(output.data["height"], 48);
        let css = std::fs::read_to_string(dir.path().join("sheet.css")).unwrap();
        assert!(css.contains(
            ".sprite-icon-1 {\n  width: 16px;\n  height: 48px;\n  background-position: -32px 0;"
        ));
        let packed = run("sprite-sheet-generator", json!({ "input": inputs })).unwrap();
        let map: Value = serde_json::from_slice(&std::fs::read(&packed.files[2]).unwrap()).unwrap();
        let sheet = image::open(&packed.files[0]).unwrap().to_rgba8();
        for (name, color) in [("icon-0", 0u8), ("icon-1", 80), ("icon-2", 160)] {
            let frame = &map["frames"][name];
            let pixel = sheet.get_pixel(
                frame["x"].as_u64().unwrap() as u32,
                frame["y"].as_u64().unwrap() as u32,
            );
            assert_eq!(pixel.0[0], color, "{name}");
        }
        std::fs::remove_file(&packed.files[0]).ok();
    }

    #[test]
    fn placeholder_sizes() {
        let dir = tempfile::tempdir().unwrap();
        for format in ["png", "jpg", "webp", "svg"] {
            let out = dir.path().join(format!("p.{format}"));
            run(
                "placeholder-image",
                json!({ "width": 320, "height": 100, "output": out.to_string_lossy() }),
            )
            .unwrap();
            if format == "svg" {
                assert!(
                    std::fs::read_to_string(&out)
                        .unwrap()
                        .contains("320\u{d7}100")
                );
            } else {
                let image = image::open(&out).unwrap();
                assert_eq!((image.width(), image.height()), (320, 100));
            }
        }
    }
}
