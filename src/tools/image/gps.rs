use std::sync::LazyLock;

use anyhow::Result;
use img_parts::ImageEXIF;
use img_parts::jpeg::Jpeg;
use img_parts::png::{Png, PngChunk};
use img_parts::webp::WebP;
use regex::bytes::Regex;

use super::common::{Format, unsupported_input};

static ATTRIBUTE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"\s[A-Za-z][\w.-]*:GPS[A-Za-z0-9]*\s*=\s*("[^"]*"|'[^']*')"#).ok()
});
static ELEMENT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"<([A-Za-z][\w.-]*:GPS[A-Za-z0-9]*)(\s[^>]*)?>").ok());

const PACKET_START: &[u8] = b"<x:xmpmeta";
const PACKET_END: &[u8] = b"</x:xmpmeta>";

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

fn blank(bytes: &mut [u8], start: usize, end: usize) {
    if let Some(range) = bytes.get_mut(start..end) {
        for byte in range {
            if !matches!(byte, b'\n' | b'\r') {
                *byte = b' ';
            }
        }
    }
}

fn scrub_packet(packet: &mut [u8]) -> bool {
    let mut spans = Vec::new();
    if let Some(attribute) = ATTRIBUTE.as_ref() {
        spans.extend(
            attribute
                .find_iter(packet)
                .map(|found| (found.start(), found.end())),
        );
    }
    if let Some(element) = ELEMENT.as_ref() {
        for captures in element.captures_iter(packet) {
            let (Some(whole), Some(name)) = (captures.get(0), captures.get(1)) else {
                continue;
            };
            if whole.as_bytes().ends_with(b"/>") {
                spans.push((whole.start(), whole.end()));
                continue;
            }
            let mut closing = b"</".to_vec();
            closing.extend_from_slice(name.as_bytes());
            closing.push(b'>');
            if let Some(at) = find(packet, &closing, whole.end()) {
                spans.push((whole.start(), at + closing.len()));
            }
        }
    }
    for (start, end) in &spans {
        blank(packet, *start, *end);
    }
    !spans.is_empty()
}

pub fn scrub_xmp(bytes: &mut [u8]) -> bool {
    let mut changed = false;
    let mut from = 0;
    while let Some(start) = find(bytes, PACKET_START, from) {
        let Some(end) = find(bytes, PACKET_END, start) else {
            break;
        };
        let end = end + PACKET_END.len();
        if let Some(packet) = bytes.get_mut(start..end) {
            changed |= scrub_packet(packet);
        }
        from = end;
    }
    changed
}

fn scrub_exif(tiff: &[u8]) -> Option<Vec<u8>> {
    let cleaned = heifer::strip_exif_gps(tiff).ok()?;
    (cleaned != tiff).then_some(cleaned)
}

fn jpeg(bytes: &[u8]) -> Result<(Vec<u8>, bool)> {
    let mut jpeg = Jpeg::from_bytes(bytes.to_vec().into())
        .map_err(|error| unsupported_input(format!("cannot parse JPEG: {error}")))?;
    let mut changed = false;
    if let Some(cleaned) = jpeg.exif().and_then(|tiff| scrub_exif(&tiff)) {
        jpeg.set_exif(Some(cleaned.into()));
        changed = true;
    }
    let mut out = jpeg.encoder().bytes().to_vec();
    changed |= scrub_xmp(&mut out);
    Ok((out, changed))
}

fn png(bytes: &[u8]) -> Result<(Vec<u8>, bool)> {
    let mut png = Png::from_bytes(bytes.to_vec().into())
        .map_err(|error| unsupported_input(format!("cannot parse PNG: {error}")))?;
    let mut changed = false;
    if let Some(cleaned) = png.exif().and_then(|tiff| scrub_exif(&tiff)) {
        png.set_exif(Some(cleaned.into()));
        changed = true;
    }
    for chunk in png.chunks_mut() {
        if &chunk.kind() != b"iTXt" || !chunk.contents().starts_with(b"XML:com.adobe.xmp\0") {
            continue;
        }
        let mut contents = chunk.contents().to_vec();
        if scrub_xmp(&mut contents) {
            *chunk = PngChunk::new(chunk.kind(), contents.into());
            changed = true;
        }
    }
    Ok((png.encoder().bytes().to_vec(), changed))
}

fn webp(bytes: &[u8]) -> Result<(Vec<u8>, bool)> {
    let mut webp = WebP::from_bytes(bytes.to_vec().into())
        .map_err(|error| unsupported_input(format!("cannot parse WebP: {error}")))?;
    let mut changed = false;
    if let Some(cleaned) = webp.exif().and_then(|tiff| scrub_exif(&tiff)) {
        webp.set_exif(Some(cleaned.into()));
        changed = true;
    }
    let mut out = webp.encoder().bytes().to_vec();
    changed |= scrub_xmp(&mut out);
    Ok((out, changed))
}

fn heif(bytes: &[u8]) -> Result<(Vec<u8>, bool)> {
    let mut patch = heifer::MetadataPatch::default();
    patch.strip_gps = true;
    let mut out = heifer::remux_metadata(bytes, &patch)
        .map_err(|error| unsupported_input(format!("cannot clean the location: {error}")))?;
    let mut changed = out != bytes;
    changed |= scrub_xmp(&mut out);
    Ok((out, changed))
}

fn tiff(bytes: &[u8]) -> (Vec<u8>, bool) {
    let mut out = scrub_exif(bytes).unwrap_or_else(|| bytes.to_vec());
    let mut changed = out != bytes;
    changed |= scrub_xmp(&mut out);
    (out, changed)
}

pub fn strip_location(bytes: &[u8], format: Format) -> Result<(Vec<u8>, bool)> {
    match format {
        Format::Jpeg => jpeg(bytes),
        Format::Png => png(bytes),
        Format::Webp => webp(bytes),
        Format::Heic | Format::Avif => heif(bytes),
        Format::Tiff => Ok(tiff(bytes)),
        Format::Gif
        | Format::Bmp
        | Format::Qoi
        | Format::Ico
        | Format::Tga
        | Format::Pnm
        | Format::Hdr
        | Format::Farbfeld
        | Format::Dds => Ok((bytes.to_vec(), false)),
        Format::Psd
        | Format::Jpeg2000
        | Format::Exr
        | Format::Icns
        | Format::Jxl
        | Format::System => Err(crate::spec::unsupported(format!(
            "the location cannot be removed from {} files in place; convert them with image-convert to PNG or JPEG first",
            format.name().to_ascii_uppercase()
        ))),
    }
}
