use anyhow::{Context, Result};
use exif::{In, Tag, Value};
use img_parts::png::{Png, PngChunk};

use super::common::Format;

const INCH_IN_METERS: f64 = 0.0254;
const INCH_IN_CENTIMETERS: f64 = 2.54;
const PHYSICAL: [u8; 4] = *b"pHYs";
const METERS: u8 = 1;
const JFIF: &[u8] = b"JFIF\0";
const PER_INCH: u8 = 1;
const PER_CENTIMETER: u8 = 2;

pub fn write(bytes: Vec<u8>, format: Format, dpi: u16) -> Result<Vec<u8>> {
    match format {
        Format::Png => png(bytes, dpi),
        Format::Jpeg => Ok(jpeg(bytes, dpi)),
        _ => Ok(bytes),
    }
}

pub fn read(bytes: &[u8], format: Format) -> Option<f64> {
    let stated = match format {
        Format::Png => png_dpi(bytes),
        Format::Jpeg => jpeg_dpi(bytes),
        _ => None,
    };
    stated
        .or_else(|| exif_dpi(bytes))
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .map(|dpi| (dpi * 100.0).round() / 100.0)
}

fn png(bytes: Vec<u8>, dpi: u16) -> Result<Vec<u8>> {
    let mut png = Png::from_bytes(bytes.into()).context("failed to reopen the PNG")?;
    let per_meter = (f64::from(dpi) / INCH_IN_METERS).round() as u32;
    let mut contents = Vec::with_capacity(9);
    contents.extend_from_slice(&per_meter.to_be_bytes());
    contents.extend_from_slice(&per_meter.to_be_bytes());
    contents.push(METERS);
    png.chunks_mut().retain(|chunk| chunk.kind() != PHYSICAL);
    let at = 1.min(png.chunks().len());
    png.chunks_mut()
        .insert(at, PngChunk::new(PHYSICAL, contents.into()));
    Ok(png.encoder().bytes().to_vec())
}

fn png_dpi(bytes: &[u8]) -> Option<f64> {
    let png = Png::from_bytes(bytes.to_vec().into()).ok()?;
    let contents = png.chunk_by_type(PHYSICAL)?.contents();
    let per_meter = u32::from_be_bytes(contents.get(..4)?.try_into().ok()?);
    (*contents.get(8)? == METERS).then(|| f64::from(per_meter) * INCH_IN_METERS)
}

fn jfif(bytes: &[u8]) -> bool {
    bytes.get(..4) == Some(&[0xFF, 0xD8, 0xFF, 0xE0]) && bytes.get(6..11) == Some(JFIF)
}

fn jpeg(mut bytes: Vec<u8>, dpi: u16) -> Vec<u8> {
    let [high, low] = dpi.to_be_bytes();
    if jfif(&bytes) {
        if let Some(density) = bytes.get_mut(13..18) {
            density.copy_from_slice(&[PER_INCH, high, low, high, low]);
        }
    }
    bytes
}

fn jpeg_dpi(bytes: &[u8]) -> Option<f64> {
    if !jfif(bytes) {
        return None;
    }
    let density = f64::from(u16::from_be_bytes([*bytes.get(14)?, *bytes.get(15)?]));
    match *bytes.get(13)? {
        PER_INCH => Some(density),
        PER_CENTIMETER => Some(density * INCH_IN_CENTIMETERS),
        _ => None,
    }
}

fn exif_dpi(bytes: &[u8]) -> Option<f64> {
    let exif = super::meta::read_exif(bytes)?;
    let resolution = match &exif.get_field(Tag::XResolution, In::PRIMARY)?.value {
        Value::Rational(values) => values.first()?.to_f64(),
        _ => return None,
    };
    let unit = exif
        .get_field(Tag::ResolutionUnit, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .unwrap_or(2);
    match unit {
        2 => Some(resolution),
        3 => Some(resolution * INCH_IN_CENTIMETERS),
        _ => None,
    }
}
