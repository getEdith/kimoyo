use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::str::FromStr as _;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result, anyhow};
use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder as _, ImageEncoder as _, ImageFormat, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, fontdb};

use crate::output;
use crate::spec::{Args, Invalid};
use crate::tools::fonts;

pub const RASTER: &[&str] = &["png", "jpg", "webp"];
pub const GRAPHIC: &[&str] = &["png", "jpg", "webp", "svg"];
pub const MAX_PIXELS: u64 = 120_000_000;

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn num(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == rounded.trunc() {
        format!("{}", rounded as i64)
    } else {
        let text = format!("{rounded:.2}");
        text.trim_end_matches('0').to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(hex) = text
            .strip_prefix('#')
            .filter(|hex| matches!(hex.len(), 4 | 8))
        {
            let expanded: String = if hex.len() == 4 {
                hex.chars().flat_map(|c| [c, c]).collect()
            } else {
                hex.to_owned()
            };
            let value = u32::from_str_radix(&expanded, 16).ok()?;
            let [r, g, b, a] = value.to_be_bytes();
            return Some(Self { r, g, b, a });
        }
        let color = svgtypes::Color::from_str(text).ok()?;
        Some(Self {
            r: color.red,
            g: color.green,
            b: color.blue,
            a: color.alpha,
        })
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn css(self) -> String {
        if self.a == 255 {
            self.hex()
        } else {
            format!(
                "rgba({},{},{},{})",
                self.r,
                self.g,
                self.b,
                num(f64::from(self.a) / 255.0)
            )
        }
    }
}

pub fn color(args: &Args, key: &str) -> Result<Rgba> {
    let raw = args.str(key)?;
    Rgba::parse(raw).ok_or_else(|| {
        invalid(format!(
            "`{key}`: `{raw}` is not a color; use #rgb, #rrggbb, #rrggbbaa, rgb(), hsl() or a CSS name"
        ))
    })
}

pub fn opt_color(args: &Args, key: &str) -> Result<Option<Rgba>> {
    if args.has(key) {
        color(args, key).map(Some)
    } else {
        Ok(None)
    }
}

pub fn colors(args: &Args, key: &str, fallback: &[&str]) -> Result<Vec<Rgba>> {
    let mut raw = args.strings(key);
    if raw.is_empty() {
        raw = fallback.iter().map(|text| (*text).to_owned()).collect();
    }
    raw.iter()
        .map(|text| {
            Rgba::parse(text).ok_or_else(|| invalid(format!("`{key}`: `{text}` is not a color")))
        })
        .collect()
}

pub fn format(args: &Args, allowed: &[&str], fallback: &str) -> String {
    if let Some(chosen) = args.opt_str("format") {
        return chosen.to_owned();
    }
    let from_output = args
        .opt_path("output")
        .and_then(|path| {
            path.extension()
                .map(|ext| ext.to_string_lossy().to_lowercase())
        })
        .map(|ext| if ext == "jpeg" { "jpg".to_owned() } else { ext });
    match from_output {
        Some(ext) if allowed.contains(&ext.as_str()) => ext,
        _ => fallback.to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Sans,
    Bold,
    Mono,
}

impl Face {
    fn data(self) -> &'static [u8] {
        match self {
            Self::Sans => fonts::SANS,
            Self::Bold => fonts::SANS_BOLD,
            Self::Mono => fonts::MONO,
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            Self::Sans | Self::Bold => fonts::SANS_FAMILY,
            Self::Mono => fonts::MONO_FAMILY,
        }
    }

    pub fn attrs(self, size: f64) -> String {
        let weight = if self == Self::Bold { 700 } else { 400 };
        format!(
            "font-family=\"{}\" font-size=\"{}\" font-weight=\"{weight}\"",
            self.family(),
            num(size)
        )
    }
}

pub struct Metrics<'a> {
    face: ttf_parser::Face<'a>,
    scale: f64,
}

impl Metrics<'static> {
    pub fn new(face: Face) -> Result<Self> {
        let parsed =
            ttf_parser::Face::parse(face.data(), 0).context("embedded font is unreadable")?;
        Ok(Metrics::from_face(parsed))
    }
}

impl<'a> Metrics<'a> {
    pub fn from_face(face: ttf_parser::Face<'a>) -> Self {
        let scale = 1.0 / f64::from(face.units_per_em().max(1));
        Self { face, scale }
    }

    pub fn ascent(&self) -> f64 {
        f64::from(self.face.ascender()) * self.scale
    }

    pub fn descent(&self) -> f64 {
        -f64::from(self.face.descender()) * self.scale
    }

    pub fn cap_height(&self) -> f64 {
        self.face
            .capital_height()
            .map_or(0.7, |height| f64::from(height) * self.scale)
    }

    pub fn covers(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some()
    }

    pub fn width(&self, text: &str, size: f64) -> f64 {
        let mut total = 0.0;
        for c in text.chars() {
            let advance = self
                .face
                .glyph_index(c)
                .and_then(|id| self.face.glyph_hor_advance(id))
                .map_or(if c.is_whitespace() { 0.3 } else { 1.0 }, |units| {
                    f64::from(units) * self.scale
                });
            total += advance;
        }
        total * size
    }

    pub fn wrap(&self, text: &str, size: f64, max_width: f64) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut current = String::new();
            for word in paragraph.split_whitespace() {
                let candidate = if current.is_empty() {
                    word.to_owned()
                } else {
                    format!("{current} {word}")
                };
                if self.width(&candidate, size) <= max_width {
                    current = candidate;
                    continue;
                }
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                if self.width(word, size) <= max_width {
                    word.clone_into(&mut current);
                } else {
                    for c in word.chars() {
                        let mut next = current.clone();
                        next.push(c);
                        if self.width(&next, size) > max_width && !current.is_empty() {
                            lines.push(std::mem::take(&mut current));
                            current.push(c);
                        } else {
                            current = next;
                        }
                    }
                }
            }
            lines.push(current);
        }
        while lines.len() > 1 && lines.last().is_some_and(String::is_empty) {
            drop(lines.pop());
        }
        lines
    }

    pub fn fit(
        &self,
        text: &str,
        max_width: f64,
        max_lines: usize,
        max_size: f64,
        min_size: f64,
    ) -> (f64, Vec<String>) {
        let mut size = max_size;
        while size > min_size {
            let lines = self.wrap(text, size, max_width);
            if lines.len() <= max_lines {
                return (size, lines);
            }
            size = (size * 0.94).max(min_size);
        }
        let mut lines = self.wrap(text, min_size, max_width);
        if lines.len() > max_lines {
            lines.truncate(max_lines);
            if let Some(last) = lines.last_mut() {
                let mut shortened = format!("{last}\u{2026}");
                while self.width(&shortened, min_size) > max_width && last.pop().is_some() {
                    shortened = format!("{}\u{2026}", last.trim_end());
                }
                *last = shortened;
            }
        }
        (min_size, lines)
    }
}

fn base_db() -> &'static Arc<fontdb::Database> {
    static DB: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_font_data(fonts::SANS.to_vec());
        db.load_font_data(fonts::SANS_BOLD.to_vec());
        db.load_font_data(fonts::MONO.to_vec());
        db.set_sans_serif_family(fonts::SANS_FAMILY);
        db.set_serif_family(fonts::SANS_FAMILY);
        db.set_monospace_family(fonts::MONO_FAMILY);
        db.set_cursive_family(fonts::SANS_FAMILY);
        db.set_fantasy_family(fonts::SANS_FAMILY);
        Arc::new(db)
    })
}

const FALLBACK_FONTS: &[&str] = &[
    "/System/Library/Fonts/Apple Color Emoji.ttc",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "C:\\Windows\\Fonts\\seguiemj.ttf",
    "C:\\Windows\\Fonts\\arialuni.ttf",
    "C:\\Windows\\Fonts\\segoeui.ttf",
];

fn needs_fallback(text: &str) -> bool {
    let Ok(sans) = Metrics::new(Face::Sans) else {
        return false;
    };
    text.chars()
        .any(|c| !c.is_ascii() && !c.is_whitespace() && !sans.covers(c))
}

pub fn font_db(text: &str, extra: Option<Vec<u8>>) -> Arc<fontdb::Database> {
    let base = base_db();
    if extra.is_none() && !needs_fallback(text) {
        return Arc::clone(base);
    }
    let mut db = (**base).clone();
    if let Some(data) = extra {
        db.load_font_data(data);
    }
    if needs_fallback(text) {
        for path in FALLBACK_FONTS {
            if let Ok(data) = fs::read(path) {
                db.load_font_data(data);
            }
        }
    }
    Arc::new(db)
}

pub fn tree(svg: &str, db: Arc<fontdb::Database>) -> Result<usvg::Tree> {
    let options = usvg::Options {
        font_family: fonts::SANS_FAMILY.to_owned(),
        fontdb: db,
        ..usvg::Options::default()
    };
    usvg::Tree::from_str(svg, &options)
        .map_err(|error| unsupported(format!("cannot read SVG: {error}")))
}

pub fn check_size(width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(invalid(format!(
            "image size {width}x{height} is out of range (at most {MAX_PIXELS} pixels)"
        )));
    }
    Ok(())
}

pub fn render_tree(
    tree: &usvg::Tree,
    width: u32,
    height: u32,
    background: Option<Rgba>,
) -> Result<RgbaImage> {
    check_size(width, height)?;
    let mut pixmap = Pixmap::new(width, height).context("cannot allocate the image")?;
    if let Some(fill) = background {
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(
            fill.r, fill.g, fill.b, fill.a,
        ));
    }
    let size = tree.size();
    let transform =
        Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
    resvg::render(tree, transform, &mut pixmap.as_mut());
    let mut data = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        data.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    RgbaImage::from_raw(width, height, data).context("cannot build the image")
}

pub fn render(svg: &str, width: u32, height: u32) -> Result<RgbaImage> {
    let parsed = tree(svg, font_db(svg, None))?;
    render_tree(&parsed, width, height, None)
}

pub fn encode(image: &RgbaImage, format: &str, quality: u8) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let (width, height) = image.dimensions();
    match format {
        "jpg" => {
            let flat = flatten(image, Rgba::rgb(255, 255, 255));
            JpegEncoder::new_with_quality(&mut bytes, quality)
                .write_image(&flat, width, height, image::ExtendedColorType::Rgb8)
                .context("cannot encode JPEG")?;
        }
        "webp" => {
            WebPEncoder::new_lossless(&mut bytes)
                .write_image(image, width, height, image::ExtendedColorType::Rgba8)
                .context("cannot encode WebP")?;
        }
        _ => {
            PngEncoder::new_with_quality(&mut bytes, CompressionType::Default, PngFilter::Adaptive)
                .write_image(image, width, height, image::ExtendedColorType::Rgba8)
                .context("cannot encode PNG")?;
        }
    }
    Ok(bytes)
}

pub fn flatten(image: &RgbaImage, background: Rgba) -> Vec<u8> {
    let mut out = Vec::with_capacity(image.as_raw().len() / 4 * 3);
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = u32::from(a);
        let blend = |fg: u8, bg: u8| {
            ((u32::from(fg) * alpha + u32::from(bg) * (255 - alpha) + 127) / 255) as u8
        };
        out.extend_from_slice(&[
            blend(r, background.r),
            blend(g, background.g),
            blend(b, background.b),
        ]);
    }
    out
}

pub fn save_graphic(path: &Path, svg: &str, width: u32, height: u32, format: &str) -> Result<()> {
    if format == "svg" {
        return output::write(path, svg.as_bytes());
    }
    let image = render(svg, width, height)?;
    output::write(path, &encode(&image, format, 92)?)
}

pub fn svg_open(width: u32, height: u32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    )
}

pub fn png_uri(image: &RgbaImage) -> Result<String> {
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, PngFilter::Adaptive)
        .write_image(
            image,
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .context("cannot encode PNG")?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub enum Picture {
    Raster(DynamicImage),
    Vector(String, Vec<u8>),
}

pub struct Photo {
    pub picture: Picture,
    pub width: u32,
    pub height: u32,
}

fn looks_like_svg(path: &Path, bytes: &[u8]) -> bool {
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "svg" {
        return true;
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    head.trim_start().starts_with('<') && head.contains("<svg")
}

impl Photo {
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        if looks_like_svg(path, &bytes) {
            let text = String::from_utf8(bytes.clone())
                .map_err(|_| unsupported(format!("{} is not UTF-8 SVG text", path.display())))?;
            let parsed = tree(&text, font_db(&text, None))?;
            let size = parsed.size();
            return Ok(Self {
                picture: Picture::Vector(text, bytes),
                width: size.width().ceil().max(1.0) as u32,
                height: size.height().ceil().max(1.0) as u32,
            });
        }
        let image = decode(path, &bytes)?;
        Ok(Self {
            width: image.width(),
            height: image.height(),
            picture: Picture::Raster(image),
        })
    }

    pub fn aspect(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }

    pub fn uri(&self, scale: f64) -> Result<String> {
        match &self.picture {
            Picture::Vector(_, bytes) => Ok(format!(
                "data:image/svg+xml;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )),
            Picture::Raster(image) => {
                if scale < 0.999 {
                    let width = (f64::from(self.width) * scale).ceil().max(1.0) as u32;
                    let height = (f64::from(self.height) * scale).ceil().max(1.0) as u32;
                    png_uri(
                        &image
                            .resize_exact(width, height, FilterType::Lanczos3)
                            .to_rgba8(),
                    )
                } else {
                    png_uri(&image.to_rgba8())
                }
            }
        }
    }

    pub fn rgba(&self) -> Result<RgbaImage> {
        match &self.picture {
            Picture::Raster(image) => Ok(image.to_rgba8()),
            Picture::Vector(text, _) => render(text, self.width, self.height),
        }
    }

    pub fn square(&self, size: u32, cover: bool) -> Result<RgbaImage> {
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        let scale = if cover {
            (f64::from(size) / width).max(f64::from(size) / height)
        } else {
            (f64::from(size) / width).min(f64::from(size) / height)
        };
        let fit_width = (width * scale).round().max(1.0) as u32;
        let fit_height = (height * scale).round().max(1.0) as u32;
        let scaled = match &self.picture {
            Picture::Raster(image) => image
                .resize_exact(fit_width, fit_height, FilterType::Lanczos3)
                .to_rgba8(),
            Picture::Vector(text, _) => render(text, fit_width, fit_height)?,
        };
        let mut canvas = RgbaImage::new(size, size);
        let x = (i64::from(size) - i64::from(fit_width)) / 2;
        let y = (i64::from(size) - i64::from(fit_height)) / 2;
        image::imageops::overlay(&mut canvas, &scaled, x, y);
        Ok(canvas)
    }
}

pub fn decode(path: &Path, bytes: &[u8]) -> Result<DynamicImage> {
    let unreadable = |error: &dyn std::fmt::Display| {
        unsupported(format!(
            "{} is not a readable image: {error}",
            path.display()
        ))
    };
    let Some(format) = crate::tools::image::sniff(bytes).or_else(|| {
        path.extension()
            .and_then(|ext| crate::tools::image::Format::from_name(&ext.to_string_lossy()))
    }) else {
        return Err(unsupported(format!(
            "{} is not a supported image ({} or SVG)",
            path.display(),
            crate::tools::image::READABLE
        )));
    };
    let mut decoder = crate::tools::image::decoder_for(Cursor::new(bytes), format)
        .map_err(|error| unreadable(&error))?;
    crate::tools::guard_decoder(&mut decoder, "the image")?;
    let (width, height) = decoder.dimensions();
    check_size(width, height).map_err(|error| unsupported(error.to_string()))?;
    let orientation = decoder.orientation().ok();
    let mut image = crate::tools::image::profile::read_named(
        decoder,
        &path.display().to_string(),
        crate::tools::image::profile::Space::Srgb,
    )
    .map_err(|error| unreadable(&error))?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image)
}

pub fn load_rgba(path: &Path) -> Result<RgbaImage> {
    Photo::open(path)?.rgba()
}

pub fn image_format(path: &Path) -> Option<ImageFormat> {
    ImageFormat::from_path(path).ok()
}

pub fn out_dir(args: &Args, input: Option<&Path>, base: &str) -> Result<PathBuf> {
    let dir = if let Some(path) = args.opt_path("output") {
        path
    } else {
        let stem = input.and_then(Path::file_stem).map_or_else(
            || base.to_owned(),
            |stem| format!("{}-{base}", stem.to_string_lossy()),
        );
        let parent = input
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let first = parent.join(&stem);
        if first.exists() {
            (2..10_000)
                .map(|index| parent.join(format!("{stem}-{index}")))
                .find(|candidate| !candidate.exists())
                .ok_or_else(|| anyhow!("no free folder name for {stem}"))?
        } else {
            first
        }
    };
    if dir.exists() && !dir.is_dir() {
        return Err(invalid(format!(
            "`output`: {} is a file, not a folder",
            dir.display()
        )));
    }
    fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    Ok(dir)
}

pub fn seed(args: &Args) -> u64 {
    args.opt_int("seed")
        .map_or_else(|| u64::from(rand::random::<u32>()), |value| value as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colors() {
        assert_eq!(Rgba::parse("#f00").unwrap(), Rgba::rgb(255, 0, 0));
        assert_eq!(Rgba::parse("teal").unwrap().hex(), "#008080");
        assert_eq!(Rgba::parse("#00000080").unwrap().css(), "rgba(0,0,0,0.5)");
        assert!(Rgba::parse("nope").is_none());
    }

    #[test]
    fn wraps_and_fits() {
        let metrics = Metrics::new(Face::Bold).unwrap();
        let lines = metrics.wrap("hello world this is a long line", 40.0, 200.0);
        assert!(lines.len() > 1);
        for line in &lines {
            assert!(metrics.width(line, 40.0) <= 200.0);
        }
        let (size, lines) = metrics.fit("Short", 1000.0, 2, 120.0, 20.0);
        assert_eq!(size, 120.0);
        assert_eq!(lines, vec!["Short"]);
    }

    #[test]
    fn renders_text_with_embedded_fonts() {
        let svg = format!(
            "{}<rect width=\"200\" height=\"80\" fill=\"#fff\"/><text x=\"10\" y=\"60\" {} fill=\"#000\">Hi</text></svg>",
            svg_open(200, 80),
            Face::Bold.attrs(50.0)
        );
        let image = render(&svg, 200, 80).unwrap();
        let dark = image.pixels().filter(|p| p.0[0] < 100).count();
        assert!(dark > 200, "text did not render: {dark}");
    }
}
