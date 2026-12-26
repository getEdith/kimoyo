use std::io::{BufRead, Cursor, Seek};

use image::codecs::ico::IcoDecoder;
use image::error::{
    DecodingError, ImageFormatHint, LimitError, LimitErrorKind, ParameterError, ParameterErrorKind,
};
use image::{
    ColorType, DynamicImage, ImageBuffer, ImageDecoder, ImageError, ImageFormat, ImageReader,
    ImageResult, Rgb, Rgba,
};

use crate::tools::MAX_DECODE_BYTES;

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const JP2_MAGIC: &[u8] = b"\x00\x00\x00\x0cjP  ";
const J2C_MAGIC: &[u8] = b"\xff\x4f\xff\x51";

pub struct Decoded {
    image: DynamicImage,
    icc: Option<Vec<u8>>,
}

impl Decoded {
    fn boxed<'a>(image: DynamicImage) -> Box<dyn ImageDecoder + 'a> {
        Box::new(Self { image, icc: None })
    }
}

impl ImageDecoder for Decoded {
    fn icc_profile(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self.icc.clone())
    }

    fn dimensions(&self) -> (u32, u32) {
        (self.image.width(), self.image.height())
    }

    fn color_type(&self) -> ColorType {
        self.image.color()
    }

    fn read_image(self, buf: &mut [u8]) -> ImageResult<()> {
        let bytes = self.image.as_bytes();
        if buf.len() != bytes.len() {
            return Err(ImageError::Parameter(ParameterError::from_kind(
                ParameterErrorKind::DimensionMismatch,
            )));
        }
        buf.copy_from_slice(bytes);
        Ok(())
    }

    fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
        (*self).read_image(buf)
    }
}

fn failed(format: &str, error: impl std::fmt::Display) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Name(format.to_owned()),
        error.to_string(),
    ))
}

fn check_size(width: u64, height: u64, bytes_per_pixel: u64) -> ImageResult<()> {
    if width.saturating_mul(height).saturating_mul(bytes_per_pixel) > MAX_DECODE_BYTES {
        return Err(ImageError::Limits(LimitError::from_kind(
            LimitErrorKind::InsufficientMemory,
        )));
    }
    Ok(())
}

fn read_all<R: BufRead + Seek>(mut reader: R) -> ImageResult<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn buffer<P: image::Pixel>(
    format: &str,
    width: u32,
    height: u32,
    data: Vec<P::Subpixel>,
) -> ImageResult<ImageBuffer<P, Vec<P::Subpixel>>> {
    ImageBuffer::from_raw(width, height, data)
        .ok_or_else(|| failed(format, "the decoded pixels do not match the image size"))
}

pub fn heic<'a, R: BufRead + Seek>(reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let bytes = read_all(reader)?;
    let info = heifer::read_info(&bytes).map_err(|error| failed("HEIC", error))?;
    check_size(u64::from(info.width), u64::from(info.height), 8)?;
    let options = heifer::Options::new()
        .with_max_pixels(MAX_DECODE_BYTES / 8)
        .with_fallback_to_coded_color(true);
    let decoded = if info.has_primary_image {
        heifer::decode_srgb_with_options(&bytes, &options)
    } else {
        heifer::decode_sequence_frame_with_options(&bytes, 0, &options)
    }
    .map_err(|error| failed("HEIC", error))?;
    Ok(Decoded::boxed(heif_image(decoded)?))
}

pub fn heic_display_p3(bytes: &[u8]) -> ImageResult<DynamicImage> {
    let info = heifer::read_info(bytes).map_err(|error| failed("HEIC", error))?;
    check_size(u64::from(info.width), u64::from(info.height), 8)?;
    let options = heifer::Options::new()
        .with_max_pixels(MAX_DECODE_BYTES / 8)
        .with_fallback_to_coded_color(true);
    let decoded = heifer::decode_display_p3_with_options(bytes, &options)
        .map_err(|error| failed("HEIC", error))?;
    heif_image(decoded)
}

fn heif_image(decoded: heifer::Image) -> ImageResult<DynamicImage> {
    let (width, height, alpha) = (decoded.width, decoded.height, decoded.has_alpha);
    let max = u32::from(decoded.max_value()).max(1);
    let channels = if alpha { 4 } else { 3 };
    let pixels = decoded.data.as_chunks::<4>().0;
    if decoded.bit_depth <= 8 {
        let data: Vec<u8> = pixels
            .iter()
            .flat_map(|pixel| {
                pixel[..channels]
                    .iter()
                    .map(|&value| (u32::from(value) * 255 / max) as u8)
            })
            .collect();
        return Ok(if alpha {
            DynamicImage::ImageRgba8(buffer::<Rgba<u8>>("HEIC", width, height, data)?)
        } else {
            DynamicImage::ImageRgb8(buffer::<Rgb<u8>>("HEIC", width, height, data)?)
        });
    }
    let data: Vec<u16> = pixels
        .iter()
        .flat_map(|pixel| {
            pixel[..channels]
                .iter()
                .map(|&value| ((u32::from(value) * 65_535 + max / 2) / max) as u16)
        })
        .collect();
    Ok(if alpha {
        DynamicImage::ImageRgba16(buffer::<Rgba<u16>>("HEIC", width, height, data)?)
    } else {
        DynamicImage::ImageRgb16(buffer::<Rgb<u16>>("HEIC", width, height, data)?)
    })
}

pub fn heif_encode(
    image: &DynamicImage,
    codec: heifer::EncodeCodec,
    quality: u8,
) -> anyhow::Result<Vec<u8>> {
    let speed = if codec == heifer::EncodeCodec::Hevc {
        heifer::EncodeSpeed::Medium
    } else {
        heifer::EncodeSpeed::Fast
    };
    let options = heifer::EncodeOptions::new()
        .with_quality(quality.min(100))
        .with_speed(speed)
        .with_codec(codec);
    let (width, height) = (image.width(), image.height());
    let deep = matches!(
        image.color(),
        ColorType::L16
            | ColorType::La16
            | ColorType::Rgb16
            | ColorType::Rgba16
            | ColorType::Rgb32F
            | ColorType::Rgba32F
    );
    let encoded = if deep {
        let rgba = image.to_rgba16();
        let alpha = rgba.pixels().any(|pixel| pixel.0[3] != u16::MAX);
        let source = heifer::Image::new(width, height, 16, alpha, rgba.into_raw());
        heifer::encode(&source, &options)
    } else {
        heifer::encode_rgba8(width, height, image.to_rgba8().as_raw(), &options)
    };
    encoded.map_err(anyhow::Error::new)
}

pub fn mac_only(format: super::common::Format) -> anyhow::Error {
    crate::spec::unsupported(format!(
        "{} files are written with Apple's ImageIO framework, so only on macOS",
        format.name().to_ascii_uppercase()
    ))
}

#[cfg(target_os = "macos")]
pub fn system<'a, R: BufRead + Seek>(reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let bytes = read_all(reader)?;
    let image =
        super::apple_imageio::decode(&bytes).map_err(|error| failed("system image", error))?;
    Ok(Decoded::boxed(image))
}

#[cfg(not(target_os = "macos"))]
pub fn system<'a, R: BufRead + Seek>(_reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    Err(failed(
        "system image",
        "camera RAW and other system formats are read with Apple's ImageIO framework, so only on macOS",
    ))
}

#[cfg(target_os = "macos")]
pub fn system_encode(
    image: &DynamicImage,
    format: super::common::Format,
    quality: u8,
    metadata: Option<&[u8]>,
) -> anyhow::Result<Vec<u8>> {
    let kind = if format == super::common::Format::Psd {
        "com.adobe.photoshop-image"
    } else {
        "public.jpeg-2000"
    };
    super::apple_imageio::encode(image, kind, quality, metadata)
}

#[cfg(not(target_os = "macos"))]
pub fn system_encode(
    _image: &DynamicImage,
    format: super::common::Format,
    _quality: u8,
    _metadata: Option<&[u8]>,
) -> anyhow::Result<Vec<u8>> {
    Err(mac_only(format))
}

pub fn psd<'a, R: BufRead + Seek>(reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let bytes = read_all(reader)?;
    let header = super::psd::header(&bytes).map_err(|error| failed("PSD", error))?;
    check_size(
        header.width as u64,
        header.height as u64,
        16 + header.channels as u64 * 4,
    )?;
    let image = super::psd::decode(&bytes).map_err(|error| failed("PSD", error))?;
    Ok(Box::new(Decoded {
        image,
        icc: super::psd::profile(&bytes),
    }))
}

fn encoded<'a>(data: &[u8], label: &str) -> ImageResult<Option<Box<dyn ImageDecoder + 'a>>> {
    let image = if data.starts_with(PNG_MAGIC) {
        let decoder =
            ImageReader::with_format(Cursor::new(data), ImageFormat::Png).into_decoder()?;
        check_size(
            u64::from(decoder.dimensions().0),
            u64::from(decoder.dimensions().1),
            8,
        )?;
        super::profile::read(decoder)?
    } else if data.starts_with(JP2_MAGIC) || data.starts_with(J2C_MAGIC) {
        let decoder = hayro_jpeg2000::integration::Jp2Decoder::new(Cursor::new(data))
            .map_err(|error| failed(label, error))?;
        check_size(
            u64::from(decoder.dimensions().0),
            u64::from(decoder.dimensions().1),
            4,
        )?;
        super::profile::read(decoder)?
    } else {
        return Ok(None);
    };
    Ok(Some(Decoded::boxed(image)))
}

pub fn jpeg2000<'a, R: BufRead + Seek>(reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let decoder = hayro_jpeg2000::integration::Jp2Decoder::new(reader)?;
    Ok(Box::new(decoder))
}

pub fn ico<'a, R: BufRead + Seek + 'a>(reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let bytes = read_all(reader)?;
    let count = bytes
        .get(4..6)
        .map_or(0, |raw| usize::from(u16::from_le_bytes([raw[0], raw[1]])));
    let best = (0..count)
        .filter_map(|index| {
            let entry = bytes.get(6 + index * 16..22 + index * 16)?;
            let side = |value: u8| if value == 0 { 256 } else { u32::from(value) };
            let size = side(entry[0]) * side(entry[1]);
            let depth = u16::from_le_bytes([entry[6], entry[7]]);
            let length = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
            let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
            Some(((size, depth), offset, length))
        })
        .max_by_key(|(rank, _, _)| *rank);
    if let Some((_, offset, length)) = best {
        if let Some(data) = bytes.get(offset..offset.saturating_add(length)) {
            if data.starts_with(PNG_MAGIC) {
                if let Some(decoder) = encoded(data, "ICO")? {
                    return Ok(decoder);
                }
            }
        }
    }
    Ok(Box::new(IcoDecoder::new(Cursor::new(bytes))?))
}

pub fn icns<'a, R: BufRead + Seek>(reader: R) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let family = icns::IconFamily::read(reader).map_err(|error| failed("ICNS", error))?;
    let mut types: Vec<icns::IconType> = family
        .available_icons()
        .into_iter()
        .filter(|kind| !kind.is_mask())
        .collect();
    types.sort_by_key(|kind| std::cmp::Reverse((kind.pixel_width(), kind.pixel_density())));
    let mut last = None;
    for kind in types {
        let ostype = kind.ostype();
        if let Some(element) = family
            .elements
            .iter()
            .find(|element| element.ostype == ostype)
        {
            if let Some(decoder) = encoded(&element.data, "ICNS")? {
                return Ok(decoder);
            }
        }
        match family.get_icon_with_type(kind) {
            Ok(icon) => {
                let (width, height) = (icon.width(), icon.height());
                let rgba = icon
                    .convert_to(icns::PixelFormat::RGBA)
                    .into_data()
                    .into_vec();
                return Ok(Decoded::boxed(DynamicImage::ImageRgba8(
                    buffer::<Rgba<u8>>("ICNS", width, height, rgba)?,
                )));
            }
            Err(error) => last = Some(error),
        }
    }
    Err(failed(
        "ICNS",
        last.map_or_else(
            || "the file holds no icon images".to_owned(),
            |error| error.to_string(),
        ),
    ))
}

const ICNS_TYPES: [icns::IconType; 10] = [
    icns::IconType::RGBA32_16x16,
    icns::IconType::RGBA32_16x16_2x,
    icns::IconType::RGBA32_32x32,
    icns::IconType::RGBA32_32x32_2x,
    icns::IconType::RGBA32_128x128,
    icns::IconType::RGBA32_128x128_2x,
    icns::IconType::RGBA32_256x256,
    icns::IconType::RGBA32_256x256_2x,
    icns::IconType::RGBA32_512x512,
    icns::IconType::RGBA32_512x512_2x,
];

pub fn icns_encode(image: &DynamicImage, every_size: bool) -> anyhow::Result<Vec<u8>> {
    let side = image.width().max(image.height());
    let mut square = image::RgbaImage::new(side, side);
    image::imageops::overlay(
        &mut square,
        &image.to_rgba8(),
        i64::from((side - image.width()) / 2),
        i64::from((side - image.height()) / 2),
    );
    let mut family = icns::IconFamily::new();
    for kind in ICNS_TYPES {
        let size = kind.pixel_width();
        if !every_size && size > side.max(16) {
            continue;
        }
        let scaled =
            image::imageops::resize(&square, size, size, image::imageops::FilterType::Lanczos3);
        let icon = icns::Image::from_data(icns::PixelFormat::RGBA, size, size, scaled.into_raw())?;
        family.add_icon_with_type(&icon, kind)?;
    }
    let mut bytes = Vec::new();
    family.write(&mut bytes)?;
    Ok(bytes)
}

fn srgb(linear: f32) -> f32 {
    let value = linear.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

pub fn to_linear(srgb: f32) -> f32 {
    if srgb <= 0.040_45 {
        srgb / 12.92
    } else {
        ((srgb + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear<'a, R: BufRead + Seek>(
    reader: R,
    format: ImageFormat,
) -> ImageResult<Box<dyn ImageDecoder + 'a>> {
    let decoder = ImageReader::with_format(reader, format).into_decoder()?;
    let (width, height) = decoder.dimensions();
    check_size(u64::from(width), u64::from(height), 16)?;
    let linear = DynamicImage::from_decoder(decoder)?;
    let alpha = linear.color().has_alpha();
    let mut rgba = linear.into_rgba32f();
    for pixel in rgba.pixels_mut() {
        for value in pixel.0.iter_mut().take(3) {
            *value = srgb(*value);
        }
        pixel.0[3] = pixel.0[3].clamp(0.0, 1.0);
    }
    let deep = DynamicImage::ImageRgba32F(rgba);
    let image = if alpha {
        DynamicImage::ImageRgba16(deep.to_rgba16())
    } else {
        DynamicImage::ImageRgb16(deep.to_rgb16())
    };
    Ok(Decoded::boxed(image))
}
