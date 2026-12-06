use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::codecs::gif::GifEncoder;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::metadata::Orientation;
use image::{
    DynamicImage, ExtendedColorType, Frame, ImageDecoder, ImageEncoder, ImageFormat, ImageReader,
    Rgba, RgbaImage,
};
use serde_json::{Map, Value, json};

use crate::output::{self, Output};
use crate::spec::{Args, Invalid};

pub const JPEG_QUALITY: u8 = 92;
pub const OUT_HELP: &str = "Output file, or a folder when several inputs are given";

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
    Gif,
    Bmp,
    Tiff,
    Ico,
    Qoi,
}

impl Format {
    pub fn from_image(format: ImageFormat) -> Option<Self> {
        Some(match format {
            ImageFormat::Png => Self::Png,
            ImageFormat::Jpeg => Self::Jpeg,
            ImageFormat::WebP => Self::Webp,
            ImageFormat::Gif => Self::Gif,
            ImageFormat::Bmp => Self::Bmp,
            ImageFormat::Tiff => Self::Tiff,
            ImageFormat::Ico => Self::Ico,
            ImageFormat::Qoi => Self::Qoi,
            _ => return None,
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" | "jpe" | "jfif" => Self::Jpeg,
            "webp" => Self::Webp,
            "gif" => Self::Gif,
            "bmp" | "dib" => Self::Bmp,
            "tif" | "tiff" => Self::Tiff,
            "ico" => Self::Ico,
            "qoi" => Self::Qoi,
            _ => return None,
        })
    }

    pub const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Qoi => "qoi",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            other => other.ext(),
        }
    }

    pub const fn alpha(self) -> bool {
        !matches!(self, Self::Jpeg)
    }
}

pub fn detect(path: &Path) -> Result<Format> {
    let reader = ImageReader::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("failed to read {}", path.display()))?;
    reader
        .format()
        .and_then(Format::from_image)
        .ok_or_else(|| unsupported(path))
}

fn unsupported(path: &Path) -> anyhow::Error {
    invalid(format!(
        "{} is not a supported image (PNG, JPEG, WebP, GIF, BMP, TIFF, ICO or QOI)",
        path.display()
    ))
}

pub fn load(path: &Path) -> Result<DynamicImage> {
    let reader = ImageReader::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("failed to read {}", path.display()))?;
    if reader.format().and_then(Format::from_image).is_none() {
        return Err(unsupported(path));
    }
    let mut decoder = reader
        .into_decoder()
        .map_err(|error| invalid(format!("cannot decode {}: {error}", path.display())))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)
        .map_err(|error| invalid(format!("cannot decode {}: {error}", path.display())))?;
    image.apply_orientation(orientation);
    Ok(image)
}

pub fn load_rgba(path: &Path) -> Result<RgbaImage> {
    load(path).map(|image| image.to_rgba8())
}

pub fn parse_color(raw: &str) -> Result<Rgba<u8>> {
    let text = raw.trim().to_ascii_lowercase();
    let named = match text.as_str() {
        "transparent" | "none" => Some([0, 0, 0, 0]),
        "white" => Some([255, 255, 255, 255]),
        "black" => Some([0, 0, 0, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 255, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        "yellow" => Some([255, 255, 0, 255]),
        "gray" | "grey" => Some([128, 128, 128, 255]),
        _ => None,
    };
    if let Some(rgba) = named {
        return Ok(Rgba(rgba));
    }
    let hex = text.strip_prefix('#').unwrap_or(&text);
    let bad = || {
        invalid(format!(
            "`{raw}` is not a color; use #rgb, #rrggbb, #rrggbbaa or a name like white"
        ))
    };
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let digits: Vec<u8> = hex
        .chars()
        .filter_map(|c| c.to_digit(16))
        .map(|d| d as u8)
        .collect();
    let channels: Vec<u8> = match digits.len() {
        3 | 4 => digits.iter().map(|d| d * 17).collect(),
        6 | 8 => digits
            .chunks(2)
            .map(|pair| pair[0] * 16 + pair[1])
            .collect(),
        _ => return Err(bad()),
    };
    let alpha = channels.get(3).copied().unwrap_or(255);
    match channels.as_slice() {
        [r, g, b, ..] => Ok(Rgba([*r, *g, *b, alpha])),
        _ => Err(bad()),
    }
}

pub fn color_arg(args: &Args, key: &str, fallback: &str) -> Result<Rgba<u8>> {
    parse_color(args.opt_str(key).unwrap_or(fallback))
}

pub fn hex(color: Rgba<u8>) -> String {
    let [r, g, b, a] = color.0;
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

pub fn flatten(image: &RgbaImage, background: Rgba<u8>) -> RgbaImage {
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        *pixel = over(background, *pixel);
        pixel.0[3] = 255;
    }
    out
}

pub fn over(dst: Rgba<u8>, src: Rgba<u8>) -> Rgba<u8> {
    blend(dst, src, 1.0)
}

pub fn blend(dst: Rgba<u8>, src: Rgba<u8>, opacity: f32) -> Rgba<u8> {
    let sa = f32::from(src.0[3]) / 255.0 * opacity.clamp(0.0, 1.0);
    if sa <= 0.0 {
        return dst;
    }
    let da = f32::from(dst.0[3]) / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        return Rgba([0, 0, 0, 0]);
    }
    let mut out = [0u8; 4];
    for channel in 0..3 {
        let s = f32::from(src.0[channel]);
        let d = f32::from(dst.0[channel]);
        out[channel] = ((s * sa + d * da * (1.0 - sa)) / oa)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    out[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgba(out)
}

pub fn overlay(canvas: &mut RgbaImage, top: &RgbaImage, x: i64, y: i64, opacity: f32) {
    let (cw, ch) = (i64::from(canvas.width()), i64::from(canvas.height()));
    for (tx, ty, pixel) in top.enumerate_pixels() {
        let px = x + i64::from(tx);
        let py = y + i64::from(ty);
        if px < 0 || py < 0 || px >= cw || py >= ch {
            continue;
        }
        let target = canvas.get_pixel_mut(px as u32, py as u32);
        *target = blend(*target, *pixel, opacity);
    }
}

fn compact(image: &DynamicImage, allow_gray: bool) -> DynamicImage {
    let rgba = image.to_rgba8();
    let opaque = rgba.pixels().all(|pixel| pixel.0[3] == 255);
    let gray = allow_gray
        && rgba
            .pixels()
            .all(|pixel| pixel.0[0] == pixel.0[1] && pixel.0[1] == pixel.0[2]);
    match (gray, opaque) {
        (true, true) => DynamicImage::ImageLuma8(DynamicImage::ImageRgba8(rgba).to_luma8()),
        (true, false) => DynamicImage::ImageLumaA8(DynamicImage::ImageRgba8(rgba).to_luma_alpha8()),
        (false, true) => DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(rgba).to_rgb8()),
        (false, false) => DynamicImage::ImageRgba8(rgba),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Encoding {
    pub quality: u8,
    pub background: Rgba<u8>,
    pub best: bool,
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            quality: JPEG_QUALITY,
            background: Rgba([255, 255, 255, 255]),
            best: false,
        }
    }
}

pub fn encode(image: &DynamicImage, format: Format, options: Encoding) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let (width, height) = (image.width(), image.height());
    let failed = || format!("failed to encode {} image", format.name());
    match format {
        Format::Jpeg => {
            let rgb =
                DynamicImage::ImageRgba8(flatten(&image.to_rgba8(), options.background)).to_rgb8();
            JpegEncoder::new_with_quality(&mut bytes, options.quality.clamp(1, 100))
                .encode_image(&rgb)
                .with_context(failed)?;
        }
        Format::Png => {
            let image = compact(image, true);
            let compression = if options.best {
                CompressionType::Best
            } else {
                CompressionType::Default
            };
            PngEncoder::new_with_quality(&mut bytes, compression, FilterType::Adaptive)
                .write_image(image.as_bytes(), width, height, image.color().into())
                .with_context(failed)?;
        }
        Format::Webp => {
            let image = compact(image, false);
            WebPEncoder::new_lossless(&mut bytes)
                .encode(image.as_bytes(), width, height, image.color().into())
                .with_context(failed)?;
        }
        Format::Gif => {
            let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
            encoder
                .encode_frame(Frame::new(image.to_rgba8()))
                .with_context(failed)?;
        }
        Format::Ico => {
            if width > 256 || height > 256 {
                return Err(invalid(format!(
                    "ICO images are at most 256x256 pixels, this one is {width}x{height}; use image-to-ico to scale it"
                )));
            }
            let rgba = image.to_rgba8();
            let frame = IcoFrame::as_png(rgba.as_raw(), width, height, ExtendedColorType::Rgba8)
                .with_context(failed)?;
            IcoEncoder::new(&mut bytes)
                .encode_images(&[frame])
                .with_context(failed)?;
        }
        Format::Bmp | Format::Tiff | Format::Qoi => {
            let image = compact(image, false);
            let mut cursor = Cursor::new(Vec::new());
            let target = match format {
                Format::Bmp => ImageFormat::Bmp,
                Format::Tiff => ImageFormat::Tiff,
                _ => ImageFormat::Qoi,
            };
            image.write_to(&mut cursor, target).with_context(failed)?;
            bytes = cursor.into_inner();
        }
    }
    Ok(bytes)
}

pub fn save(image: &DynamicImage, path: &Path, format: Format, options: Encoding) -> Result<()> {
    let bytes = encode(image, format, options)?;
    output::write(path, &bytes)
}

pub fn requested_format(args: &Args) -> Result<Option<Format>> {
    let Some(raw) = args.opt_str("output") else {
        return Ok(None);
    };
    let path = Path::new(raw);
    if raw.ends_with('/') || path.is_dir() {
        return Ok(None);
    }
    match path.extension() {
        None => Ok(None),
        Some(ext) => Format::from_name(&ext.to_string_lossy())
            .map(Some)
            .ok_or_else(|| {
                invalid(format!(
                    "cannot write `.{}` files; use png, jpg, webp, gif, bmp, tiff, ico or qoi",
                    ext.to_string_lossy()
                ))
            }),
    }
}

pub fn pick_format(args: &Args, input: Format, needs_alpha: bool) -> Result<Format> {
    if let Some(format) = requested_format(args)? {
        return Ok(format);
    }
    Ok(if needs_alpha && !input.alpha() || input == Format::Ico {
        Format::Png
    } else {
        input
    })
}

pub fn folder_target(folder: &Path, stem: &str, suffix: &str, ext: &str) -> PathBuf {
    let mut map = Map::new();
    drop(map.insert(
        "output".to_owned(),
        Value::String(format!("{}/", folder.display())),
    ));
    let fake = folder.join(format!("{stem}.{ext}"));
    output::target(&Args::from_map(map), Some(&fake), stem, suffix, ext)
}

pub fn new_folder(args: &Args, input: &Path, suffix: &str) -> Result<PathBuf> {
    let folder = if let Some(path) = args.opt_path("output") {
        path
    } else {
        let stem = stem(input);
        let parent = input.parent().map(Path::to_path_buf).unwrap_or_default();
        (1..10_000)
            .map(|index| {
                if index == 1 {
                    parent.join(format!("{stem}-{suffix}"))
                } else {
                    parent.join(format!("{stem}-{suffix}-{index}"))
                }
            })
            .find(|candidate| !candidate.exists())
            .unwrap_or_else(|| parent.join(format!("{stem}-{suffix}")))
    };
    if folder.exists() && !folder.is_dir() {
        return Err(invalid(format!(
            "{} exists and is not a folder",
            folder.display()
        )));
    }
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    Ok(folder)
}

pub fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "image".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

pub fn single_target(args: &Args, input: &Path, suffix: &str, format: Format) -> PathBuf {
    output::target(args, Some(input), "image", suffix, format.ext())
}

pub fn map_each(
    args: &Args,
    suffix: &str,
    needs_alpha: bool,
    mut process: impl FnMut(DynamicImage, &Path) -> Result<DynamicImage>,
) -> Result<Output> {
    let inputs = match args.value("input") {
        Some(Value::String(single)) => vec![PathBuf::from(single)],
        _ => args.paths("input"),
    };
    let mut formats = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let detected = detect(input)?;
        let format = if inputs.len() == 1 {
            pick_format(args, detected, needs_alpha)?
        } else if needs_alpha && !detected.alpha() || detected == Format::Ico {
            Format::Png
        } else {
            detected
        };
        formats.push(format);
    }
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    let targets = output::targets(args, &inputs, suffix, &ext_of);
    let mut results = Vec::new();
    for ((input, target), format) in inputs.iter().zip(&targets).zip(&formats) {
        let image = load(input)?;
        let processed = process(image, input)?;
        save(&processed, target, *format, Encoding::default())?;
        results.push((processed.width(), processed.height(), *format));
    }
    Ok(Output::written(&targets, summary(&results)))
}

pub fn summary(results: &[(u32, u32, Format)]) -> Value {
    match results {
        [(width, height, format)] => {
            json!({ "width": width, "height": height, "format": format.name() })
        }
        many => json!({
            "count": many.len(),
            "sizes": many.iter().map(|(w, h, _)| format!("{w}x{h}")).collect::<Vec<_>>(),
        }),
    }
}

pub fn luma(pixel: Rgba<u8>) -> f32 {
    0.2126 * f32::from(pixel.0[0]) + 0.7152 * f32::from(pixel.0[1]) + 0.0722 * f32::from(pixel.0[2])
}

pub fn to_u8(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

pub fn premultiply(image: &RgbaImage) -> RgbaImage {
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        let a = f32::from(pixel.0[3]) / 255.0;
        for value in pixel.0.iter_mut().take(3) {
            *value = to_u8(f32::from(*value) * a);
        }
    }
    out
}

pub fn unpremultiply(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let a = f32::from(pixel.0[3]) / 255.0;
        if a > 0.0 {
            for value in pixel.0.iter_mut().take(3) {
                *value = to_u8(f32::from(*value) / a);
            }
        }
    }
}

pub fn rounded_alpha(px: f32, py: f32, width: f32, height: f32, radius: f32) -> f32 {
    let radius = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let qx = (px - width / 2.0).abs() - (width / 2.0 - radius);
    let qy = (py - height / 2.0).abs() - (height / 2.0 - radius);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    let distance = outside + inside - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

pub fn round_corners(image: &mut RgbaImage, radius: f32) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let coverage = rounded_alpha(x as f32 + 0.5, y as f32 + 0.5, width, height, radius);
        if coverage < 1.0 {
            pixel.0[3] = to_u8(f32::from(pixel.0[3]) * coverage);
        }
    }
}

pub fn resize_to_fit(image: &DynamicImage, max_width: u32, max_height: u32) -> DynamicImage {
    if image.width() <= max_width && image.height() <= max_height {
        return image.clone();
    }
    image.resize(max_width, max_height, image::imageops::FilterType::Lanczos3)
}
