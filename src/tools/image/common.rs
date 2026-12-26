use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Cursor, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Context, Result};
use image::codecs::bmp::BmpEncoder;
use image::codecs::farbfeld::FarbfeldEncoder;
use image::codecs::gif::GifEncoder;
use image::codecs::hdr::HdrEncoder;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::pnm::{PnmEncoder, PnmSubtype, SampleEncoding};
use image::codecs::qoi::QoiEncoder;
use image::codecs::tga::TgaEncoder;
use image::codecs::tiff::TiffEncoder;
use image::codecs::webp::WebPEncoder;
use image::metadata::Orientation;
use image::{
    ColorType, DynamicImage, ExtendedColorType, Frame, ImageDecoder, ImageEncoder, ImageFormat,
    ImageReader, ImageResult, RgbImage, Rgba, RgbaImage,
};
use serde_json::{Map, Value, json};

use super::profile::{self, Space};
use super::{carry, formats};
use crate::output::{self, Output};
use crate::spec::{Args, Invalid};

pub const JPEG_QUALITY: u8 = 92;
pub const HEIF_QUALITY: u8 = 80;
pub const OUT_HELP: &str = "Output file, or a folder when several inputs are given";

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported_input(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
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
    Tga,
    Pnm,
    Hdr,
    Farbfeld,
    Dds,
    Avif,
    Heic,
    Psd,
    Jpeg2000,
    Exr,
    Icns,
    Jxl,
    System,
}

pub const READABLE: &str = "PNG, JPEG, WebP, AVIF, HEIC/HEIF, JPEG XL, GIF, BMP, TIFF, ICO, ICNS, PSD, JPEG 2000, OpenEXR, QOI, TGA, PNM, HDR, farbfeld or DDS";
pub const WRITABLE: &str = "png, jpg, webp, heic, avif, gif, bmp, tiff, ico, icns, qoi, tga, ppm, hdr or ff (and jp2 or psd on macOS)";
const SYSTEM_EXTENSIONS: &[&str] = &[
    "dng", "cr2", "cr3", "crw", "nef", "nrw", "nefx", "arw", "axr", "srf", "sr2", "raf", "orf",
    "rw2", "raw", "rwl", "pef", "srw", "erf", "3fr", "fff", "dcr", "mrw", "mos", "iiq", "dxo",
    "avci", "dcm", "pict", "pct", "sgi", "pic", "astc", "ktx", "ktx2", "pvr", "atx", "cur",
];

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
            ImageFormat::Tga => Self::Tga,
            ImageFormat::Pnm => Self::Pnm,
            ImageFormat::Hdr => Self::Hdr,
            ImageFormat::Farbfeld => Self::Farbfeld,
            ImageFormat::Dds => Self::Dds,
            ImageFormat::Avif => Self::Avif,
            ImageFormat::OpenExr => Self::Exr,
            _ => return None,
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "png" | "apng" => Self::Png,
            "jpg" | "jpeg" | "jpe" | "jfif" => Self::Jpeg,
            "webp" => Self::Webp,
            "gif" => Self::Gif,
            "bmp" | "dib" => Self::Bmp,
            "tif" | "tiff" => Self::Tiff,
            "ico" => Self::Ico,
            "qoi" => Self::Qoi,
            "tga" | "icb" | "vda" | "vst" => Self::Tga,
            "pnm" | "ppm" | "pgm" | "pbm" | "pam" => Self::Pnm,
            "hdr" | "rgbe" => Self::Hdr,
            "ff" | "farbfeld" => Self::Farbfeld,
            "dds" => Self::Dds,
            "avif" => Self::Avif,
            "heic" | "heif" | "hif" | "heics" | "heifs" => Self::Heic,
            "psd" | "psb" => Self::Psd,
            "jp2" | "j2k" | "j2c" | "jpc" | "jpf" | "jpx" | "jpg2" => Self::Jpeg2000,
            "exr" => Self::Exr,
            "icns" => Self::Icns,
            "jxl" => Self::Jxl,
            known if SYSTEM_EXTENSIONS.contains(&known) => Self::System,
            _ => return None,
        })
    }

    pub fn raw(name: &str) -> Option<Self> {
        Self::from_name(name)
            .filter(|format| matches!(format, Self::Qoi | Self::Pnm | Self::Farbfeld))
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
            Self::Tga => "tga",
            Self::Pnm => "ppm",
            Self::Hdr => "hdr",
            Self::Farbfeld => "ff",
            Self::Dds => "dds",
            Self::Avif => "avif",
            Self::Heic => "heic",
            Self::Psd => "psd",
            Self::Jpeg2000 => "jp2",
            Self::Exr => "exr",
            Self::Icns => "icns",
            Self::Jxl => "jxl",
            Self::System => "system",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Pnm => "pnm",
            Self::Farbfeld => "farbfeld",
            Self::Jpeg2000 => "jpeg2000",
            other => other.ext(),
        }
    }

    pub const fn alpha(self) -> bool {
        !matches!(self, Self::Jpeg | Self::Pnm | Self::Hdr)
    }

    pub const fn image_format(self) -> Option<ImageFormat> {
        Some(match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Webp => ImageFormat::WebP,
            Self::Gif => ImageFormat::Gif,
            Self::Bmp => ImageFormat::Bmp,
            Self::Tiff => ImageFormat::Tiff,
            Self::Ico => ImageFormat::Ico,
            Self::Qoi => ImageFormat::Qoi,
            Self::Tga => ImageFormat::Tga,
            Self::Pnm => ImageFormat::Pnm,
            Self::Hdr => ImageFormat::Hdr,
            Self::Farbfeld => ImageFormat::Farbfeld,
            Self::Dds => ImageFormat::Dds,
            Self::Avif => ImageFormat::Avif,
            Self::Exr => ImageFormat::OpenExr,
            Self::Heic | Self::Psd | Self::Jpeg2000 | Self::Icns | Self::Jxl | Self::System => {
                return None;
            }
        })
    }

    pub const fn writable(self) -> bool {
        if matches!(self, Self::Psd | Self::Jpeg2000) {
            cfg!(target_os = "macos")
        } else {
            !matches!(self, Self::Dds | Self::Exr | Self::System)
        }
    }

    pub const fn output_for(self, needs_alpha: bool) -> Self {
        if (needs_alpha && !self.alpha())
            || matches!(self, Self::Ico | Self::Icns)
            || !self.writable()
        {
            Self::Png
        } else {
            self
        }
    }
}

fn ftyp_brands(head: &[u8]) -> Vec<[u8; 4]> {
    if head.get(4..8) != Some(b"ftyp".as_slice()) {
        return Vec::new();
    }
    let declared = head
        .get(0..4)
        .and_then(|size| size.try_into().ok())
        .map_or(0, |size: [u8; 4]| u32::from_be_bytes(size) as usize);
    let end = declared.clamp(12, head.len().max(12)).min(head.len());
    let major = head
        .get(8..12)
        .and_then(|brand| <[u8; 4]>::try_from(brand).ok());
    let compatible = head.get(16..end).unwrap_or_default().as_chunks::<4>().0;
    major
        .into_iter()
        .chain(compatible.iter().copied())
        .collect()
}

pub fn is_avif(head: &[u8]) -> bool {
    ftyp_brands(head)
        .iter()
        .any(|brand| brand == b"avif" || brand == b"avis")
}

pub fn is_heif(head: &[u8]) -> bool {
    ftyp_brands(head).iter().any(|brand| {
        matches!(
            brand,
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
        )
    })
}

pub fn sniff(head: &[u8]) -> Option<Format> {
    if is_avif(head) {
        Some(Format::Avif)
    } else if is_heif(head) {
        Some(Format::Heic)
    } else if head.starts_with(b"8BPS") {
        Some(Format::Psd)
    } else if head.starts_with(b"\x00\x00\x00\x0cjP  ") || head.starts_with(b"\xff\x4f\xff\x51") {
        Some(Format::Jpeg2000)
    } else if head.starts_with(b"icns") {
        Some(Format::Icns)
    } else if head.starts_with(b"\xff\x0a") || head.starts_with(b"\x00\x00\x00\x0cJXL \r\n\x87\n") {
        Some(Format::Jxl)
    } else {
        image::guess_format(head).ok().and_then(Format::from_image)
    }
}

pub fn decoder_for<'a, R: BufRead + Seek + 'a>(
    reader: R,
    format: Format,
) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    match format {
        Format::Avif => Ok(Box::new(super::avif::AvifDecoder::new(reader)?)),
        Format::Heic => formats::heic(reader),
        Format::System => formats::system(reader),
        Format::Psd => formats::psd(reader),
        Format::Jpeg2000 => formats::jpeg2000(reader),
        Format::Exr => formats::linear(reader, ImageFormat::OpenExr),
        Format::Hdr => formats::linear(reader, ImageFormat::Hdr),
        Format::Icns => formats::icns(reader),
        Format::Jxl => Ok(Box::new(jxl_oxide::integration::JxlDecoder::new(reader)?)),
        Format::Ico => formats::ico(reader),
        other => match other.image_format() {
            Some(known) => Ok(Box::new(
                ImageReader::with_format(reader, known).into_decoder()?,
            )),
            None => Err(image::ImageError::Unsupported(
                image::error::UnsupportedError::from_format_and_kind(
                    image::error::ImageFormatHint::Unknown,
                    image::error::UnsupportedErrorKind::GenericFeature(other.name().to_owned()),
                ),
            )),
        },
    }
}

pub fn decode_bytes(bytes: &[u8], format: Format) -> ImageResult<DynamicImage> {
    profile::read(decoder_for(Cursor::new(bytes), format)?)
}

pub fn from_path(path: &Path) -> Option<Format> {
    path.extension()
        .and_then(|ext| Format::from_name(&ext.to_string_lossy()))
}

pub fn identify(head: &[u8], path: &Path) -> Option<Format> {
    let named = from_path(path);
    if named == Some(Format::System) {
        return named;
    }
    sniff(head).or(named)
}

#[cfg(target_os = "macos")]
fn system_decoder(path: &Path) -> Option<(Format, Box<dyn ImageDecoder>)> {
    let file = File::open(path).ok()?;
    let decoder = formats::system(BufReader::new(file)).ok()?;
    Some((Format::System, decoder))
}

#[cfg(not(target_os = "macos"))]
const fn system_decoder(_path: &Path) -> Option<(Format, Box<dyn ImageDecoder>)> {
    None
}

fn open_decoder(path: &Path) -> Result<(Format, Box<dyn ImageDecoder>)> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let head = reader
        .fill_buf()
        .with_context(|| format!("failed to read {}", path.display()))?;
    let Some(format) = identify(head, path) else {
        return system_decoder(path).ok_or_else(|| unsupported(path));
    };
    match decoder_for(reader, format) {
        Ok(decoder) => Ok((format, decoder)),
        Err(error) if format == Format::Heic && !matches!(error, image::ImageError::Limits(_)) => {
            system_decoder(path).ok_or_else(|| undecodable(path, &error))
        }
        Err(error) => Err(undecodable(path, &error)),
    }
}

pub fn detect(path: &Path) -> Result<Format> {
    open_decoder(path).map(|(format, _)| format)
}

fn undecodable(path: &Path, error: &image::ImageError) -> anyhow::Error {
    if let image::ImageError::Limits(_) = error {
        return invalid(format!(
            "{} is too large to decode: {error}",
            path.display()
        ));
    }
    crate::spec::unsupported(format!("cannot decode {}: {error}", path.display()))
}

fn unsupported(path: &Path) -> anyhow::Error {
    crate::spec::unsupported(format!(
        "{} is not a supported image ({READABLE})",
        path.display()
    ))
}

fn jpeg_complete(bytes: &[u8]) -> bool {
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return false;
        }
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xD9 {
            return true;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            at += 2;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if marker == 0xDA {
            return bytes
                .get(at + 2 + length..)
                .is_some_and(|rest| rest.windows(2).any(|pair| pair == [0xFF, 0xD9]));
        }
        at += 2 + length;
    }
    false
}

fn png_complete(bytes: &[u8]) -> bool {
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let length = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        if &bytes[at + 4..at + 8] == b"IEND" {
            return true;
        }
        at += 12 + length as usize;
    }
    false
}

pub fn ensure_complete(path: &Path, format: Format) -> Result<()> {
    let check: fn(&[u8]) -> bool = match format {
        Format::Jpeg => jpeg_complete,
        Format::Png => png_complete,
        _ => return Ok(()),
    };
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    if check(&bytes) {
        return Ok(());
    }
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    Err(invalid(format!(
        "{name} is incomplete. It may not have finished downloading or copying."
    )))
}

pub fn load(path: &Path) -> Result<DynamicImage> {
    load_in(path, Space::Srgb)
}

pub fn load_in(path: &Path, space: Space) -> Result<DynamicImage> {
    if space == Space::DisplayP3 && detect(path)? == Format::Heic {
        let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        return formats::heic_display_p3(&bytes).map_err(|error| undecodable(path, &error));
    }
    load_with(path, |decoder| {
        profile::read_named(decoder, &path.display().to_string(), space)
    })
}

fn load_with(
    path: &Path,
    read: impl FnOnce(Box<dyn ImageDecoder>) -> ImageResult<DynamicImage>,
) -> Result<DynamicImage> {
    let (format, mut decoder) = open_decoder(path)?;
    ensure_complete(path, format)?;
    crate::tools::guard_decoder(&mut decoder, &path.display().to_string())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let printed = if format == Format::Jpeg {
        printed_jpeg(path, decoder.icc_profile().ok().flatten().as_deref())?
    } else {
        None
    };
    let mut image = match printed {
        Some(image) => image,
        None => read(decoder).map_err(|error| undecodable(path, &error))?,
    };
    image.apply_orientation(orientation);
    Ok(image)
}

fn printed_jpeg(path: &Path, icc: Option<&[u8]>) -> Result<Option<DynamicImage>> {
    let Some(inks) = icc.and_then(profile::Inks::new) else {
        return Ok(None);
    };
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    Ok(inks.jpeg(&bytes).map(DynamicImage::ImageRgb8))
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
        if pixel.0[3] != 255 {
            *pixel = over(background, *pixel);
            pixel.0[3] = 255;
        }
    }
    out
}

pub fn flatten_rgb(image: &DynamicImage, background: Rgba<u8>) -> Result<RgbImage> {
    if !image.color().has_alpha() {
        return Ok(image.to_rgb8());
    }
    let converted;
    let rgba = if let DynamicImage::ImageRgba8(rgba) = image {
        rgba
    } else {
        converted = image.to_rgba8();
        &converted
    };
    let mut data = Vec::with_capacity(rgba.as_raw().len() / 4 * 3);
    for pixel in rgba.pixels() {
        let solid = if pixel.0[3] == 255 {
            *pixel
        } else {
            over(background, *pixel)
        };
        data.extend_from_slice(&solid.0[..3]);
    }
    RgbImage::from_raw(rgba.width(), rgba.height(), data).context("failed to flatten the image")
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

fn opaque(image: &DynamicImage) -> bool {
    match image {
        DynamicImage::ImageRgba8(rgba) => {
            rgba.as_raw().as_chunks::<4>().0.iter().all(|p| p[3] == 255)
        }
        DynamicImage::ImageLumaA8(gray) => {
            gray.as_raw().as_chunks::<2>().0.iter().all(|p| p[1] == 255)
        }
        other if !other.color().has_alpha() => true,
        other => other
            .to_rgba8()
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 255),
    }
}

fn grayish(image: &DynamicImage) -> bool {
    let rgb = |p: &[u8; 3]| p[0] == p[1] && p[1] == p[2];
    let rgba = |p: &[u8; 4]| p[0] == p[1] && p[1] == p[2];
    match image {
        DynamicImage::ImageLuma8(_)
        | DynamicImage::ImageLumaA8(_)
        | DynamicImage::ImageLuma16(_)
        | DynamicImage::ImageLumaA16(_) => true,
        DynamicImage::ImageRgb8(pixels) => pixels.as_raw().as_chunks::<3>().0.iter().all(rgb),
        DynamicImage::ImageRgba8(pixels) => pixels.as_raw().as_chunks::<4>().0.iter().all(rgba),
        other => other.to_rgb8().as_raw().as_chunks::<3>().0.iter().all(rgb),
    }
}

pub fn compact(image: &DynamicImage, allow_gray: bool, deep: bool) -> Cow<'_, DynamicImage> {
    let color = image.color();
    let wide = matches!(
        color,
        ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16
    );
    let gray_source = matches!(color, ColorType::L16 | ColorType::La16);
    if deep && wide && (allow_gray || !gray_source) {
        return Cow::Borrowed(image);
    }
    let gray = allow_gray && grayish(image);
    let wanted = match (gray, opaque(image)) {
        (true, true) => ColorType::L8,
        (true, false) => ColorType::La8,
        (false, true) => ColorType::Rgb8,
        (false, false) => ColorType::Rgba8,
    };
    if color == wanted {
        return Cow::Borrowed(image);
    }
    Cow::Owned(match wanted {
        ColorType::L8 => DynamicImage::ImageLuma8(image.to_luma8()),
        ColorType::La8 => DynamicImage::ImageLumaA8(image.to_luma_alpha8()),
        ColorType::Rgb8 => DynamicImage::ImageRgb8(image.to_rgb8()),
        _ => DynamicImage::ImageRgba8(image.to_rgba8()),
    })
}

pub fn write_tiff(image: &DynamicImage, icc: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out);
    if let Some(icc) = icc {
        encoder
            .set_icc_profile(icc)
            .context("failed to keep the color profile")?;
    }
    image
        .write_with_encoder(encoder)
        .context("failed to encode tiff image")?;
    Ok(out.into_inner())
}

pub fn save_png(image: &RgbImage, path: &Path) -> Result<()> {
    let mut bytes = Vec::new();
    image
        .write_with_encoder(PngEncoder::new(&mut bytes))
        .context("failed to encode PNG")?;
    fs::write(path, bytes).with_context(|| format!("failed to write {}", path.display()))
}

#[derive(Debug, Clone, Copy)]
pub struct Encoding {
    pub quality: Option<u8>,
    pub background: Rgba<u8>,
    pub best: bool,
    pub every_size: bool,
    pub lzw: bool,
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            quality: None,
            background: Rgba([255, 255, 255, 255]),
            best: false,
            every_size: false,
            lzw: false,
        }
    }
}

pub fn encode(image: &DynamicImage, format: Format, options: Encoding) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let (width, height) = (image.width(), image.height());
    let failed = || format!("failed to encode {} image", format.name());
    match format {
        Format::Jpeg => {
            let mut encoder = JpegEncoder::new_with_quality(
                &mut bytes,
                options.quality.unwrap_or(JPEG_QUALITY).clamp(1, 100),
            );
            match image {
                DynamicImage::ImageRgb8(rgb) => encoder.encode_image(rgb),
                DynamicImage::ImageLuma8(gray) => encoder.encode_image(gray),
                other => encoder.encode_image(&flatten_rgb(other, options.background)?),
            }
            .with_context(failed)?;
        }
        Format::Png => {
            let image = compact(image, true, true);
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
            let image = compact(image, false, false);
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
        Format::Bmp => {
            compact(image, false, false)
                .write_with_encoder(BmpEncoder::new(&mut bytes))
                .with_context(failed)?;
        }
        Format::Tiff => {
            bytes = if options.lzw {
                carry::tiff(image, &carry::Carried::default(), None)?
            } else {
                write_tiff(&compact(image, false, true), None)?
            };
        }
        Format::Qoi => {
            compact(image, false, false)
                .write_with_encoder(QoiEncoder::new(&mut bytes))
                .with_context(failed)?;
        }
        Format::Tga => {
            compact(image, true, false)
                .write_with_encoder(TgaEncoder::new(&mut bytes))
                .with_context(failed)?;
        }
        Format::Farbfeld => {
            let deep = DynamicImage::ImageRgba16(image.to_rgba16());
            deep.write_with_encoder(FarbfeldEncoder::new(&mut bytes))
                .with_context(failed)?;
        }
        Format::Pnm => {
            let rgb = flatten_rgb(image, options.background)?;
            PnmEncoder::new(&mut bytes)
                .with_subtype(PnmSubtype::Pixmap(SampleEncoding::Binary))
                .write_image(rgb.as_raw(), width, height, ExtendedColorType::Rgb8)
                .with_context(failed)?;
        }
        Format::Hdr => {
            let mut linear = if opaque(image) {
                image.to_rgb32f()
            } else {
                DynamicImage::ImageRgb8(flatten_rgb(image, options.background)?).to_rgb32f()
            };
            for value in linear.iter_mut() {
                *value = formats::to_linear(*value);
            }
            DynamicImage::ImageRgb32F(linear)
                .write_with_encoder(HdrEncoder::new(&mut bytes))
                .with_context(failed)?;
        }
        Format::Heic | Format::Avif => {
            let codec = if format == Format::Heic {
                heifer::EncodeCodec::Hevc
            } else {
                heifer::EncodeCodec::Av1
            };
            bytes = formats::heif_encode(image, codec, options.quality.unwrap_or(HEIF_QUALITY))
                .with_context(failed)?;
        }
        Format::Icns => {
            bytes = formats::icns_encode(image, options.every_size).with_context(failed)?;
        }
        Format::Psd | Format::Jpeg2000 => {
            bytes = formats::system_encode(
                image,
                format,
                options.quality.unwrap_or(JPEG_QUALITY),
                None,
            )?;
        }
        Format::Dds | Format::Exr | Format::Jxl | Format::System => {
            return Err(invalid(format!(
                "{} can be read but not written; use one of {WRITABLE}",
                format.name().to_ascii_uppercase()
            )));
        }
    }
    Ok(bytes)
}

pub fn save(image: &DynamicImage, path: &Path, format: Format, options: Encoding) -> Result<()> {
    let bytes = encode(
        image,
        format,
        Encoding {
            lzw: true,
            ..options
        },
    )?;
    output::write(path, &bytes)
}

pub fn save_as(
    args: &Args,
    image: &DynamicImage,
    source: (&Path, Format),
    target: &Path,
    format: Format,
) -> Result<()> {
    let options = Encoding {
        quality: args.opt_int("quality").map(|quality| quality as u8),
        lzw: true,
        ..Encoding::default()
    };
    let mut bytes = encode(image, format, options)?;
    if args.bool("keep_metadata") && carry::holds_metadata(format) {
        bytes = carry::apply(
            bytes,
            image,
            format,
            options.quality.unwrap_or(JPEG_QUALITY),
            &carry::read(source.0, source.1),
        )?;
    }
    output::write(target, &bytes)
}

pub fn copy_unchanged(input: &Path, target: &Path, detected: Format, format: Format) -> Result<()> {
    if detected == format {
        let bytes =
            fs::read(input).with_context(|| format!("failed to read {}", input.display()))?;
        return output::write(target, &bytes);
    }
    if let Some(animation) = super::animation::read(input, detected)? {
        if super::animation::animates(format) {
            return output::write(target, &super::animation::encode(animation, format)?);
        }
    }
    save(&load(input)?, target, format, Encoding::default())
}

pub fn requested_format(args: &Args) -> Result<Option<Format>> {
    let Some(raw) = args.opt_str("output") else {
        return Ok(None);
    };
    let path = Path::new(raw);
    if raw.ends_with('/') || path.is_dir() {
        return Ok(None);
    }
    let Some(ext) = path.extension() else {
        return Ok(None);
    };
    match Format::from_name(&ext.to_string_lossy()) {
        Some(format) if format.writable() => Ok(Some(format)),
        Some(format @ (Format::Psd | Format::Jpeg2000)) => Err(formats::mac_only(format)),
        _ => Err(invalid(format!(
            "cannot write `.{}` files; use {WRITABLE}",
            ext.to_string_lossy()
        ))),
    }
}

pub fn pick_format(args: &Args, input: Format, needs_alpha: bool) -> Result<Format> {
    Ok(requested_format(args)?.unwrap_or_else(|| input.output_for(needs_alpha)))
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

pub fn parallel<T, R>(items: &[T], work: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>>
where
    T: Sync,
    R: Send,
{
    let threads = crate::cpu::workers(items.len());
    if threads == 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let notes = profile::notes();
    let mut done: Vec<(usize, Result<R>)> = Vec::with_capacity(items.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let _noting = profile::noting(notes.clone());
                    let mut finished = Vec::new();
                    while !failed.load(Ordering::Relaxed) {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            break;
                        };
                        let result = work(item);
                        if result.is_err() {
                            failed.store(true, Ordering::Relaxed);
                        }
                        finished.push((index, result));
                    }
                    finished
                })
            })
            .collect();
        for handle in handles {
            match handle.join() {
                Ok(finished) => done.extend(finished),
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
    });
    done.sort_by_key(|(index, _)| *index);
    let mut results = Vec::with_capacity(done.len());
    for (_, result) in done {
        results.push(result?);
    }
    if results.len() == items.len() {
        Ok(results)
    } else {
        Err(anyhow::anyhow!("a batch worker stopped early"))
    }
}

pub fn inputs_of(args: &Args) -> Vec<PathBuf> {
    match args.value("input") {
        Some(Value::String(single)) => vec![PathBuf::from(single)],
        _ => args.paths("input"),
    }
}

pub fn map_each(
    args: &Args,
    suffix: &str,
    needs_alpha: bool,
    process: impl Fn(DynamicImage, &Path) -> Result<DynamicImage> + Sync,
) -> Result<Output> {
    let inputs = inputs_of(args);
    let mut formats = Vec::with_capacity(inputs.len());
    let mut sources = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let detected = detect(input)?;
        let format = if inputs.len() == 1 {
            pick_format(args, detected, needs_alpha)?
        } else {
            detected.output_for(needs_alpha)
        };
        formats.push(format);
        sources.push(detected);
    }
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    let targets = output::targets(args, &inputs, suffix, &ext_of)?;
    let jobs: Vec<(&PathBuf, &PathBuf, Format, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(formats.iter().copied().zip(sources.iter().copied()))
        .map(|((input, target), (format, detected))| (input, target, format, detected))
        .collect();
    let results = parallel(&jobs, |(input, target, format, detected)| {
        let per_frame = |image: DynamicImage| process(image, input);
        if let Some(animated) = super::animation::transform(input, *detected, *format, &per_frame)?
        {
            output::write(target, &animated.bytes)?;
            return Ok((
                (animated.width, animated.height, *format),
                animated.frames,
                None,
            ));
        }
        let warning = super::animation::first_frame_warning(input, *detected, *format)?;
        let processed = process(load(input)?, input)?;
        save_as(args, &processed, (input, *detected), target, *format)?;
        Ok(((processed.width(), processed.height(), *format), 1, warning))
    })?;
    let sizes: Vec<(u32, u32, Format)> = results.iter().map(|(size, _, _)| *size).collect();
    let mut extra = summary(&sizes);
    let frames: Vec<usize> = results.iter().map(|(_, frames, _)| *frames).collect();
    if frames.iter().any(|count| *count > 1) {
        if let Some(object) = extra.as_object_mut() {
            let value = match frames.as_slice() {
                [single] => json!(single),
                many => json!(many),
            };
            drop(object.insert("frames".to_owned(), value));
        }
    }
    let warnings = results
        .into_iter()
        .filter_map(|(_, _, warning)| warning)
        .collect();
    super::animation::attach(&mut extra, warnings);
    Ok(Output::written(&targets, extra))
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
