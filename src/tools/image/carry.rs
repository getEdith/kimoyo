use std::fs::{self, File};
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result};
use exif::{Field, In, Tag, Value};
use image::{DynamicImage, ImageDecoder};
use img_parts::ImageEXIF;
use img_parts::jpeg::{Jpeg, JpegSegment, markers};
use img_parts::png::{Png, PngChunk};
use img_parts::riff::{RiffChunk, RiffContent};
use img_parts::webp::{CHUNK_XMP, WebP};
use num_traits::WrappingSub;
use regex::bytes::Regex;

use super::common::{Format, compact, decoder_for};

const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const TAG_XMP: u16 = 700;
const TAG_ICC: u16 = 34675;
const TAG_TILE_WIDTH: u16 = 322;
const TAG_TILE_LENGTH: u16 = 323;
const EXTRA_SAMPLES: Tag = Tag(exif::Context::Tiff, 338);
const PREDICTOR: Tag = Tag(exif::Context::Tiff, 317);

static XMP_ORIENTATION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(tiff:Orientation\s*=\s*["']|<tiff:Orientation>)[1-8]"#).ok());

#[derive(Debug, Default, Clone)]
pub struct Carried {
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

impl Carried {
    pub fn is_empty(&self) -> bool {
        self.exif.is_none() && self.xmp.is_none()
    }
}

pub const fn holds_metadata(format: Format) -> bool {
    matches!(
        format,
        Format::Jpeg
            | Format::Png
            | Format::Webp
            | Format::Heic
            | Format::Avif
            | Format::Tiff
            | Format::Jpeg2000
            | Format::Psd
    )
}

#[cfg(target_os = "macos")]
fn system(path: &Path) -> Carried {
    Carried {
        exif: fs::read(path)
            .ok()
            .and_then(|bytes| super::apple_imageio::exif(&bytes)),
        ..Carried::default()
    }
}

#[cfg(not(target_os = "macos"))]
fn system(_path: &Path) -> Carried {
    Carried::default()
}

fn holder(carried: &Carried) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut bytes)
        .encode_image(&image::RgbImage::new(8, 8))
        .context("failed to prepare the metadata")?;
    jpeg(bytes, carried)
}

fn tiff_only(raw: Vec<u8>) -> Option<Vec<u8>> {
    let raw = match raw.strip_prefix(b"Exif\0\0") {
        Some(rest) => rest.to_vec(),
        None => raw,
    };
    (raw.starts_with(b"II*\0") || raw.starts_with(b"MM\0*")).then_some(raw)
}

fn upright_exif(mut tiff: Vec<u8>) -> Vec<u8> {
    let little = tiff.starts_with(b"II");
    let read16 = |bytes: &[u8], at: usize| -> Option<u16> {
        let pair: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    };
    let read32 = |bytes: &[u8], at: usize| -> Option<u32> {
        let quad: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(quad)
        } else {
            u32::from_be_bytes(quad)
        })
    };
    let Some(ifd) = read32(&tiff, 4).map(|offset| offset as usize) else {
        return tiff;
    };
    let count = read16(&tiff, ifd).unwrap_or(0) as usize;
    for index in 0..count {
        let entry = ifd + 2 + index * 12;
        if read16(&tiff, entry) == Some(0x0112) && read16(&tiff, entry + 2) == Some(3) {
            let one = if little { [1, 0] } else { [0, 1] };
            if let Some(slot) = tiff.get_mut(entry + 8..entry + 10) {
                slot.copy_from_slice(&one);
            }
        }
    }
    tiff
}

fn upright_xmp(mut xmp: Vec<u8>) -> Vec<u8> {
    if let Some(pattern) = XMP_ORIENTATION.as_ref() {
        let digits: Vec<usize> = pattern
            .find_iter(&xmp)
            .map(|found| found.end() - 1)
            .collect();
        for at in digits {
            if let Some(digit) = xmp.get_mut(at) {
                *digit = b'1';
            }
        }
    }
    xmp
}

pub fn read(path: &Path, format: Format) -> Carried {
    let mut carried = match format {
        Format::System | Format::Psd | Format::Jpeg2000 => system(path),
        Format::Heic | Format::Avif => fs::read(path)
            .ok()
            .and_then(|bytes| heifer::read_metadata(&bytes).ok())
            .map(|metadata| Carried {
                exif: metadata.exif,
                xmp: metadata.xmp,
            })
            .unwrap_or_default(),
        _ => File::open(path)
            .ok()
            .and_then(|file| decoder_for(BufReader::new(file), format).ok())
            .map(|mut decoder| Carried {
                exif: decoder.exif_metadata().ok().flatten(),
                xmp: decoder.xmp_metadata().ok().flatten(),
            })
            .unwrap_or_default(),
    };
    carried.exif = carried.exif.and_then(tiff_only).map(upright_exif);
    carried.xmp = carried.xmp.filter(|xmp| !xmp.is_empty()).map(upright_xmp);
    carried
}

fn jpeg(bytes: Vec<u8>, carried: &Carried) -> Result<Vec<u8>> {
    let mut jpeg = Jpeg::from_bytes(bytes.into()).context("failed to reopen the JPEG")?;
    if let Some(exif) = &carried.exif {
        jpeg.set_exif(Some(exif.clone().into()));
    }
    if let Some(xmp) = &carried.xmp {
        if xmp.len() + XMP_PREFIX.len() < 65_000 {
            let mut contents = XMP_PREFIX.to_vec();
            contents.extend_from_slice(xmp);
            let at = jpeg
                .segments()
                .iter()
                .position(|segment| !matches!(segment.marker(), markers::APP0 | markers::APP1))
                .unwrap_or(0);
            jpeg.segments_mut().insert(
                at,
                JpegSegment::new_with_contents(markers::APP1, contents.into()),
            );
        }
    }
    Ok(jpeg.encoder().bytes().to_vec())
}

fn png(bytes: Vec<u8>, carried: &Carried) -> Result<Vec<u8>> {
    let mut png = Png::from_bytes(bytes.into()).context("failed to reopen the PNG")?;
    if let Some(exif) = &carried.exif {
        png.set_exif(Some(exif.clone().into()));
    }
    if let Some(xmp) = &carried.xmp {
        let mut contents = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
        contents.extend_from_slice(xmp);
        let at = 1.min(png.chunks().len());
        png.chunks_mut()
            .insert(at, PngChunk::new(*b"iTXt", contents.into()));
    }
    Ok(png.encoder().bytes().to_vec())
}

fn webp(bytes: Vec<u8>, carried: &Carried) -> Result<Vec<u8>> {
    let mut webp = WebP::from_bytes(bytes.into()).context("failed to reopen the WebP")?;
    if let Some(xmp) = &carried.xmp {
        webp.chunks_mut().push(RiffChunk::new(
            CHUNK_XMP,
            RiffContent::Data(xmp.clone().into()),
        ));
    }
    webp.set_exif(carried.exif.clone().map(Into::into));
    Ok(webp.encoder().bytes().to_vec())
}

fn heif(bytes: Vec<u8>, carried: &Carried) -> Result<Vec<u8>> {
    let mut patch = heifer::MetadataPatch::default();
    if let Some(exif) = &carried.exif {
        patch.exif = heifer::MetadataAction::Replace(exif);
    }
    if let Some(xmp) = &carried.xmp {
        patch.xmp = heifer::MetadataAction::Replace(xmp);
    }
    heifer::remux_metadata(&bytes, &patch).context("failed to write the metadata")
}

fn baseline(tag: Tag, value: Value) -> Field {
    Field {
        tag,
        ifd_num: In::PRIMARY,
        value,
    }
}

fn differences<T: Copy + WrappingSub>(mut pixels: Vec<T>, stride: usize, samples: usize) -> Vec<T> {
    for row in pixels.chunks_exact_mut(stride) {
        for at in (samples..row.len()).rev() {
            row[at] = row[at].wrapping_sub(&row[at - samples]);
        }
    }
    pixels
}

fn words(values: Vec<u16>) -> Vec<u8> {
    values.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn lzw(image: DynamicImage) -> Result<Vec<u8>> {
    let samples = usize::from(image.color().channel_count());
    let stride = image.width() as usize * samples;
    let bytes = match image {
        DynamicImage::ImageRgb16(deep) => words(differences(deep.into_raw(), stride, samples)),
        DynamicImage::ImageRgba16(deep) => words(differences(deep.into_raw(), stride, samples)),
        other => differences(other.into_bytes(), stride, samples),
    };
    weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
        .encode(&bytes)
        .context("failed to compress the TIFF")
}

pub fn tiff(image: &DynamicImage, carried: &Carried, dpi: Option<u16>) -> Result<Vec<u8>> {
    let image = compact(image, false, true).into_owned();
    let alpha = image.color().has_alpha();
    let (width, height) = (image.width(), image.height());
    let samples = u16::from(image.color().channel_count());
    let bits = image.color().bits_per_pixel() / samples;
    let structural = [
        Tag::ImageWidth,
        Tag::ImageLength,
        Tag::BitsPerSample,
        Tag::Compression,
        PREDICTOR,
        Tag::PhotometricInterpretation,
        Tag::SamplesPerPixel,
        Tag::RowsPerStrip,
        Tag::StripOffsets,
        Tag::StripByteCounts,
        Tag::PlanarConfiguration,
        Tag(exif::Context::Tiff, TAG_TILE_WIDTH),
        Tag(exif::Context::Tiff, TAG_TILE_LENGTH),
        Tag::TileOffsets,
        Tag::TileByteCounts,
        Tag::JPEGInterchangeFormat,
        Tag::JPEGInterchangeFormatLength,
    ];
    let source: Vec<Field> = carried
        .exif
        .as_ref()
        .and_then(|tiff| {
            exif::Reader::new()
                .read_raw(tiff.clone())
                .ok()
                .map(|exif| exif.fields().cloned().collect())
        })
        .unwrap_or_default();
    let mut fields = vec![
        baseline(Tag::ImageWidth, Value::Long(vec![width])),
        baseline(Tag::ImageLength, Value::Long(vec![height])),
        baseline(
            Tag::BitsPerSample,
            Value::Short(vec![bits; usize::from(samples)]),
        ),
        baseline(Tag::Compression, Value::Short(vec![5])),
        baseline(PREDICTOR, Value::Short(vec![2])),
        baseline(Tag::PhotometricInterpretation, Value::Short(vec![2])),
        baseline(Tag::SamplesPerPixel, Value::Short(vec![samples])),
        baseline(Tag::RowsPerStrip, Value::Long(vec![height])),
        baseline(Tag::PlanarConfiguration, Value::Short(vec![1])),
    ];
    if alpha {
        fields.push(baseline(EXTRA_SAMPLES, Value::Short(vec![2])));
    }
    if let Some(dpi) = dpi {
        let resolution = exif::Rational {
            num: u32::from(dpi),
            denom: 1,
        };
        fields.push(baseline(
            Tag::XResolution,
            Value::Rational(vec![resolution]),
        ));
        fields.push(baseline(
            Tag::YResolution,
            Value::Rational(vec![resolution]),
        ));
        fields.push(baseline(Tag::ResolutionUnit, Value::Short(vec![2])));
    }
    let density = [Tag::XResolution, Tag::YResolution, Tag::ResolutionUnit];
    fields.extend(source.into_iter().filter(|field| {
        field.ifd_num == In::PRIMARY
            && !(dpi.is_some() && density.contains(&field.tag))
            && !structural.contains(&field.tag)
            && field.tag != EXTRA_SAMPLES
            && field.tag.number() != TAG_XMP
            && field.tag.number() != TAG_ICC
    }));
    if let Some(xmp) = &carried.xmp {
        fields.push(baseline(
            Tag(exif::Context::Tiff, TAG_XMP),
            Value::Byte(xmp.clone()),
        ));
    }
    let packed = lzw(image)?;
    let strips: [&[u8]; 1] = [&packed];
    let mut writer = exif::experimental::Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    writer.set_strips(&strips, In::PRIMARY);
    let mut cursor = Cursor::new(Vec::new());
    writer
        .write(&mut cursor, true)
        .context("failed to write the TIFF with its metadata")?;
    Ok(cursor.into_inner())
}

pub fn apply(
    bytes: Vec<u8>,
    image: &DynamicImage,
    format: Format,
    quality: u8,
    carried: &Carried,
) -> Result<Vec<u8>> {
    if carried.is_empty() {
        return Ok(bytes);
    }
    match format {
        Format::Jpeg => jpeg(bytes, carried),
        Format::Png => png(bytes, carried),
        Format::Webp => webp(bytes, carried),
        Format::Heic | Format::Avif => heif(bytes, carried),
        Format::Tiff => tiff(image, carried, None),
        Format::Psd | Format::Jpeg2000 => {
            super::formats::system_encode(image, format, quality, Some(&holder(carried)?))
        }
        _ => Ok(bytes),
    }
}
