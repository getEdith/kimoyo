use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use exif::{Exif, In, Tag};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder};
use img_parts::jpeg::{Jpeg, markers};
use img_parts::png::Png;
use img_parts::webp::{CHUNK_XMP, WebP};
use img_parts::{ImageEXIF, ImageICC};
use serde_json::{Map, Value, json};

use super::common::{
    Format, OUT_HELP, decode_bytes, decoder_for, detect, encode, load, parallel, unsupported_input,
};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, example};
use crate::spec::{Args, flag, out};
use crate::{examples, params};

const NEARLY_OPAQUE: u8 = 250;
const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/";
const ICC_PREFIX: &[u8] = b"ICC_PROFILE\0";
const MPF_PREFIX: &[u8] = b"MPF\0";
const PNG_TEXT: [[u8; 4]; 4] = [*b"tEXt", *b"zTXt", *b"iTXt", *b"tIME"];
const SENSITIVE: &[&str] = &[
    "Artist",
    "Copyright",
    "CameraOwnerName",
    "BodySerialNumber",
    "LensSerialNumber",
    "ImageUniqueID",
    "UserComment",
    "ImageDescription",
    "HostComputer",
    "Software",
    "DateTimeOriginal",
    "DateTimeDigitized",
    "DateTime",
    "Make",
    "Model",
];

pub fn tools() -> Vec<Tool> {
    let strip_params = params![
        super::INPUTS,
        flag(
            "strip_icc",
            "Also remove the embedded color profile (colors can look paler; TIFF files are converted to sRGB instead)"
        ),
        flag(
            "strip_orientation",
            "Also drop the orientation tag, which is otherwise kept so photos stay upright"
        ),
        flag(
            "location_only",
            "Remove only the GPS location (the EXIF GPS block and XMP GPS fields) and keep every other tag"
        ),
        out(OUT_HELP),
    ];
    vec![
        Tool::new(
            "image-metadata",
            Category::Image,
            "Show an image's format, dimensions, color type, file size, EXIF fields and other embedded metadata",
            params![
                super::INPUT,
                flag(
                    "check_transparency",
                    "Decode the pixels and report in `transparent` whether any of them is see-through, not only whether the file has an alpha channel"
                ),
            ],
            image_metadata,
        )
        .examples(examples![
            example("Photo dimensions and EXIF", r##"{"input":"{photo}"}"##).expect("JPEG 800x600"),
            example("Animated GIF frames", r##"{"input":"{gif}"}"##).expect("3 frame(s)"),
            example("Transparent PNG", r##"{"input":"{alpha}"}"##).expect("RGBA, 8-bit"),
        ])
        .aliases(crate::aliases![crate::registry::alias(
            "image-dimensions",
            "Get the width, height, aspect ratio and megapixels of an image"
        )]),
        Tool::new(
            "exif-viewer",
            Category::Security,
            "Read every EXIF field in a photo and flag privacy-sensitive ones such as GPS location and serial numbers",
            params![super::INPUT],
            exif_viewer,
        )
        .examples(examples![
            example("Read EXIF and flag private fields", r##"{"input":"{photo}"}"##).expect("Privacy-sensitive: Make"),
            example("Image without EXIF", r##"{"input":"{image}"}"##).expect("No EXIF data"),
        ]),
        Tool::new(
            "remove-metadata",
            Category::Image,
            "Remove EXIF (GPS location, camera serials, dates), XMP, IPTC, comments and text chunks from images before sharing them, without re-encoding JPEG, PNG, WebP, GIF, HEIC or AVIF pixels; the orientation tag and color profile are kept unless you ask",
            strip_params,
            remove_metadata,
        )
        .examples(examples![
            example("Strip a JPEG without re-encoding", r##"{"input":["{photo}"],"output":"{out}/clean.jpg"}"##).expect("lossless: true"),
            example("Clean a batch, color profiles too", r##"{"input":["{photo}","{image}"],"strip_icc":true,"output":"{out}"}"##).expect("Wrote 2 files"),
            example("Make a photo safe to share", r##"{"input":["{photo}"],"output":"{out}/shareable.jpg"}"##).expect("removed: [\"EXIF\"]"),
            example("Remove only the location", r##"{"input":["{photo}"],"location_only":true,"output":"{out}/no-location.jpg"}"##).expect("lossless: true"),
        ])
        .writes()
        .aliases(crate::aliases![crate::registry::alias(
            "exif-remover",
            "Strip GPS location, camera serials and all other EXIF/XMP metadata from photos losslessly before sharing them"
        )]),
    ]
}

pub fn read_exif(bytes: &[u8]) -> Option<Exif> {
    exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()
}

fn orientation_of(exif: &Exif) -> Option<u32> {
    exif.get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
}

fn gps(exif: &Exif) -> Option<Value> {
    let coordinate = |tag: Tag, reference: Tag| -> Option<f64> {
        let field = exif.get_field(tag, In::PRIMARY)?;
        let exif::Value::Rational(parts) = &field.value else {
            return None;
        };
        let degrees = parts.first()?.to_f64();
        let minutes = parts.get(1).map_or(0.0, exif::Rational::to_f64);
        let seconds = parts.get(2).map_or(0.0, exif::Rational::to_f64);
        let mut value = degrees + minutes / 60.0 + seconds / 3600.0;
        let sign = exif
            .get_field(reference, In::PRIMARY)
            .map(|field| field.display_value().to_string())
            .unwrap_or_default();
        if sign.contains('S') || sign.contains('W') {
            value = -value;
        }
        value.is_finite().then_some(value)
    };
    let latitude = coordinate(Tag::GPSLatitude, Tag::GPSLatitudeRef)?;
    let longitude = coordinate(Tag::GPSLongitude, Tag::GPSLongitudeRef)?;
    let round = |value: f64| (value * 1_000_000.0).round() / 1_000_000.0;
    Some(json!({
        "latitude": round(latitude),
        "longitude": round(longitude),
        "map": format!("https://www.openstreetmap.org/?mlat={:.6}&mlon={:.6}", latitude, longitude),
    }))
}

fn exif_fields(exif: &Exif) -> Map<String, Value> {
    let mut map = Map::new();
    for field in exif.fields() {
        if field.tag == Tag::MakerNote {
            continue;
        }
        let mut name = field.tag.to_string();
        if field.ifd_num == In::THUMBNAIL {
            name = format!("Thumbnail{name}");
        }
        let mut value = field.display_value().with_unit(exif).to_string();
        if matches!(field.value, exif::Value::Ascii(_))
            && value.len() >= 2
            && value.starts_with('"')
            && value.ends_with('"')
        {
            value.pop();
            value.remove(0);
        }
        if value.chars().count() > 200 {
            value = format!("{}...", value.chars().take(197).collect::<String>());
        }
        drop(map.insert(name, Value::String(value)));
    }
    map
}

pub fn blocks(bytes: &[u8], format: Format) -> Vec<&'static str> {
    let mut found = Vec::new();
    let mut add = |name: &'static str| {
        if !found.contains(&name) {
            found.push(name);
        }
    };
    match format {
        Format::Jpeg => {
            if let Ok(jpeg) = Jpeg::from_bytes(bytes.to_vec().into()) {
                for segment in jpeg.segments() {
                    let contents = segment.contents();
                    match segment.marker() {
                        markers::APP1 if contents.starts_with(b"Exif\0\0") => add("EXIF"),
                        markers::APP1 if contents.starts_with(XMP_PREFIX) => add("XMP"),
                        markers::APP1 => add("XMP"),
                        markers::APP2 if contents.starts_with(ICC_PREFIX) => add("ICC profile"),
                        markers::APP2 if contents.starts_with(MPF_PREFIX) => {}
                        markers::APP13 => add("IPTC"),
                        markers::COM => add("comment"),
                        markers::APP0 | markers::APP14 => {}
                        marker if (markers::APP2..=markers::APP15).contains(&marker) => {
                            add("other app data");
                        }
                        _ => {}
                    }
                }
            }
        }
        Format::Png => {
            if let Ok(png) = Png::from_bytes(bytes.to_vec().into()) {
                for chunk in png.chunks() {
                    match &chunk.kind() {
                        b"eXIf" => add("EXIF"),
                        b"iCCP" => add("ICC profile"),
                        b"tIME" => add("timestamp"),
                        kind if PNG_TEXT.contains(kind) => {
                            if chunk.contents().starts_with(b"XML:com.adobe.xmp") {
                                add("XMP");
                            } else {
                                add("text chunks");
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Format::Webp => {
            if let Ok(webp) = WebP::from_bytes(bytes.to_vec().into()) {
                if webp.exif().is_some() {
                    add("EXIF");
                }
                if webp.has_chunk(CHUNK_XMP) {
                    add("XMP");
                }
                if webp.icc_profile().is_some() {
                    add("ICC profile");
                }
            }
        }
        Format::Gif => {
            if bytes.windows(2).any(|pair| pair == [0x21, 0xFE]) {
                add("comment");
            }
            if bytes.windows(11).any(|window| window == b"XMP DataXMP") {
                add("XMP");
            }
        }
        Format::Tiff => add("EXIF"),
        Format::Heic => {
            if let Ok(metadata) = heifer::read_metadata(bytes) {
                if metadata.exif.is_some() {
                    add("EXIF");
                }
                if metadata.xmp.is_some() {
                    add("XMP");
                }
                if metadata.iptc.is_some() {
                    add("IPTC");
                }
                if metadata.icc_profile.is_some() {
                    add("ICC profile");
                }
            }
        }
        Format::Avif => {
            if let Ok(mut decoder) = super::avif::AvifDecoder::new(bytes) {
                if decoder.exif_metadata().ok().flatten().is_some() {
                    add("EXIF");
                }
                if decoder.xmp_metadata().ok().flatten().is_some() {
                    add("XMP");
                }
                if decoder.has_profile() {
                    add("ICC profile");
                }
            }
        }
        _ => {}
    }
    found
}

fn friendly_color(color: image::ColorType) -> &'static str {
    use image::ColorType;
    match color {
        ColorType::L8 => "grayscale, 8-bit",
        ColorType::La8 => "grayscale with alpha, 8-bit",
        ColorType::Rgb8 => "RGB, 8-bit",
        ColorType::Rgba8 => "RGBA, 8-bit",
        ColorType::L16 => "grayscale, 16-bit",
        ColorType::La16 => "grayscale with alpha, 16-bit",
        ColorType::Rgb16 => "RGB, 16-bit",
        ColorType::Rgba16 => "RGBA, 16-bit",
        ColorType::Rgb32F => "RGB, 32-bit float",
        ColorType::Rgba32F => "RGBA, 32-bit float",
        _ => "other",
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

fn frame_count(bytes: &[u8]) -> Result<usize> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut decoder = options
        .read_info(Cursor::new(bytes))
        .map_err(|error| unsupported_input(format!("cannot read GIF: {error}")))?;
    let mut count = 0;
    while decoder
        .read_next_frame()
        .map_err(|error| unsupported_input(format!("cannot read GIF: {error}")))?
        .is_some()
    {
        count += 1;
    }
    Ok(count)
}

fn image_metadata(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let format = detect(&path)?;
    let bytes = fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let decoder = decoder_for(Cursor::new(&bytes), format).map_err(|error| {
        crate::spec::unsupported(format!("cannot decode {}: {error}", path.display()))
    })?;
    let (stored_width, stored_height) = decoder.dimensions();
    let color = decoder.color_type();
    let exif = read_exif(&bytes);
    let orientation = exif.as_ref().and_then(orientation_of).unwrap_or(1);
    let (width, height) = if orientation >= 5 && format != Format::Heic {
        (stored_height, stored_width)
    } else {
        (stored_width, stored_height)
    };
    let divisor = gcd(width, height);
    let megapixels = (f64::from(width) * f64::from(height) / 10_000.0).round() / 100.0;
    let mut data = json!({
        "path": path.display().to_string(),
        "format": format.name(),
        "width": width,
        "height": height,
        "aspect_ratio": format!("{}:{}", width / divisor, height / divisor),
        "megapixels": megapixels,
        "color": friendly_color(color),
        "has_alpha": color.has_alpha(),
        "bytes": bytes.len(),
        "orientation": orientation,
        "metadata": blocks(&bytes, format),
    });
    let mut lines = vec![
        format!(
            "{} {}x{} ({} MP, {})",
            format.name().to_uppercase(),
            width,
            height,
            megapixels,
            friendly_color(color)
        ),
        format!("Aspect ratio {}:{}", width / divisor, height / divisor),
        format!("File size {}", output::human_bytes(bytes.len() as u64)),
    ];
    if let Some(object) = data.as_object_mut() {
        if args.bool("check_transparency") {
            let transparent = color.has_alpha()
                && load(&path)?
                    .to_rgba8()
                    .pixels()
                    .any(|pixel| pixel.0[3] < NEARLY_OPAQUE);
            drop(object.insert("transparent".to_owned(), json!(transparent)));
        }
        if let Some(dpi) = super::density::read(&bytes, format) {
            drop(object.insert("dpi".to_owned(), json!(dpi)));
            lines.push(format!("{dpi} DPI"));
        }
        if format == Format::Gif {
            let frames = frame_count(&bytes)?;
            drop(object.insert("frames".to_owned(), json!(frames)));
            lines.push(format!("{frames} frame(s)"));
        }
        if let Some(exif) = &exif {
            let fields = exif_fields(exif);
            lines.push(format!("EXIF: {} field(s)", fields.len()));
            for (key, value) in fields.iter().take(40) {
                lines.push(format!("  {key}: {}", value.as_str().unwrap_or_default()));
            }
            drop(object.insert("exif".to_owned(), Value::Object(fields)));
            if let Some(location) = gps(exif) {
                lines.push(format!(
                    "GPS: {}, {}",
                    location["latitude"], location["longitude"]
                ));
                drop(object.insert("gps".to_owned(), location));
            }
        }
    }
    Ok(Output::with(lines.join("\n"), data))
}

fn exif_viewer(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let format = detect(&path)?;
    let bytes = fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let found = blocks(&bytes, format);
    let Some(exif) = read_exif(&bytes) else {
        let text = if found.is_empty() {
            "No EXIF data and no other metadata found.".to_owned()
        } else {
            format!("No EXIF data. Other metadata present: {}", found.join(", "))
        };
        return Ok(Output::with(
            text,
            json!({ "has_exif": false, "fields": {}, "sensitive": [], "metadata": found }),
        ));
    };
    let fields = exif_fields(&exif);
    let location = gps(&exif);
    let mut sensitive: Vec<String> = fields
        .keys()
        .filter(|key| SENSITIVE.contains(&key.as_str()))
        .cloned()
        .collect();
    if fields.keys().any(|key| key.starts_with("GPS")) {
        sensitive.insert(0, "GPS location".to_owned());
    }
    let mut lines = vec![format!("{} EXIF field(s)", fields.len())];
    if let Some(location) = &location {
        lines.push(format!(
            "Location: {}, {} ({})",
            location["latitude"],
            location["longitude"],
            location["map"].as_str().unwrap_or_default()
        ));
    }
    if !sensitive.is_empty() {
        lines.push(format!("Privacy-sensitive: {}", sensitive.join(", ")));
    }
    for (key, value) in &fields {
        lines.push(format!("{key}: {}", value.as_str().unwrap_or_default()));
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({
            "has_exif": true,
            "fields": fields,
            "gps": location,
            "sensitive": sensitive,
            "metadata": found,
        }),
    ))
}

fn orientation_exif(orientation: u16) -> Result<Vec<u8>> {
    let field = exif::Field {
        tag: Tag::Orientation,
        ifd_num: In::PRIMARY,
        value: exif::Value::Short(vec![orientation]),
    };
    let mut writer = exif::experimental::Writer::new();
    writer.push_field(&field);
    let mut cursor = Cursor::new(Vec::new());
    writer
        .write(&mut cursor, false)
        .context("failed to write orientation tag")?;
    Ok(cursor.into_inner())
}

fn kept_orientation(bytes: &[u8], keep: bool) -> Option<u16> {
    if !keep {
        return None;
    }
    read_exif(bytes)
        .as_ref()
        .and_then(orientation_of)
        .filter(|value| (2..=8).contains(value))
        .map(|value| value as u16)
}

fn strip_jpeg(bytes: &[u8], keep_icc: bool, orientation: Option<u16>) -> Result<Vec<u8>> {
    let mut jpeg = Jpeg::from_bytes(bytes.to_vec().into())
        .map_err(|error| unsupported_input(format!("cannot parse JPEG: {error}")))?;
    jpeg.segments_mut().retain(|segment| {
        let contents = segment.contents();
        match segment.marker() {
            markers::APP2 if contents.starts_with(ICC_PREFIX) => keep_icc,
            markers::APP2 if contents.starts_with(MPF_PREFIX) => true,
            markers::APP0 | markers::APP14 => true,
            markers::COM => false,
            marker => !(markers::APP1..=markers::APP15).contains(&marker),
        }
    });
    if let Some(orientation) = orientation {
        jpeg.set_exif(Some(orientation_exif(orientation)?.into()));
    }
    Ok(jpeg.encoder().bytes().to_vec())
}

fn strip_png(bytes: &[u8], keep_icc: bool, orientation: Option<u16>) -> Result<Vec<u8>> {
    let mut png = Png::from_bytes(bytes.to_vec().into())
        .map_err(|error| unsupported_input(format!("cannot parse PNG: {error}")))?;
    png.chunks_mut().retain(|chunk| {
        let kind = chunk.kind();
        !(PNG_TEXT.contains(&kind) || &kind == b"eXIf" || (&kind == b"iCCP" && !keep_icc))
    });
    if let Some(orientation) = orientation {
        png.set_exif(Some(orientation_exif(orientation)?.into()));
    }
    Ok(png.encoder().bytes().to_vec())
}

fn strip_webp(bytes: &[u8], keep_icc: bool, orientation: Option<u16>) -> Result<Vec<u8>> {
    let mut webp = WebP::from_bytes(bytes.to_vec().into())
        .map_err(|error| unsupported_input(format!("cannot parse WebP: {error}")))?;
    webp.remove_chunks_by_id(CHUNK_XMP);
    if !keep_icc {
        webp.set_icc_profile(None);
    }
    match orientation {
        Some(orientation) => webp.set_exif(Some(orientation_exif(orientation)?.into())),
        None => webp.set_exif(None),
    }
    Ok(webp.encoder().bytes().to_vec())
}

pub fn strip_gif(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut decoder = options
        .read_info(Cursor::new(bytes))
        .map_err(|error| unsupported_input(format!("cannot read GIF: {error}")))?;
    let palette = decoder
        .global_palette()
        .map(<[u8]>::to_vec)
        .unwrap_or_default();
    let repeat = decoder.repeat();
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, decoder.width(), decoder.height(), &palette)
            .context("failed to start GIF")?;
        if repeat != gif::Repeat::Finite(0) {
            encoder
                .set_repeat(repeat)
                .context("failed to write GIF loop")?;
        }
        while let Some(frame) = decoder
            .read_next_frame()
            .map_err(|error| unsupported_input(format!("cannot read GIF frame: {error}")))?
        {
            encoder
                .write_frame(frame)
                .context("failed to write GIF frame")?;
        }
    }
    Ok(out)
}

fn strip_tiff(bytes: &[u8], keep_icc: bool, orientation: Option<u16>) -> Result<Vec<u8>> {
    let bad = |error: image::ImageError| unsupported_input(format!("cannot decode TIFF: {error}"));
    let mut decoder = decoder_for(Cursor::new(bytes), Format::Tiff).map_err(bad)?;
    let icc = decoder.icc_profile().ok().flatten();
    let color = decoder.color_type().has_color();
    let kept = icc.filter(|icc| keep_icc && super::profile::describes(icc, color));
    let mut image = if kept.is_some() {
        DynamicImage::from_decoder(decoder)
    } else {
        super::profile::read(decoder)
    }
    .map_err(bad)?;
    if let Some(upright) = orientation.and_then(|value| Orientation::from_exif(value as u8)) {
        image.apply_orientation(upright);
    }
    if kept.is_some() {
        super::common::write_tiff(&image, kept)
    } else {
        encode(&image, Format::Tiff, super::common::Encoding::default())
    }
}

fn strip_heic(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut patch = heifer::MetadataPatch::default();
    patch.exif = heifer::MetadataAction::Remove;
    patch.xmp = heifer::MetadataAction::Remove;
    patch.iptc = heifer::MetadataAction::Remove;
    heifer::remux_metadata(bytes, &patch)
        .map_err(|error| unsupported_input(format!("cannot clean HEIC: {error}")))
}

pub fn strip(
    bytes: &[u8],
    format: Format,
    keep_icc: bool,
    keep_orientation: bool,
) -> Result<(Vec<u8>, bool)> {
    let orientation = kept_orientation(bytes, keep_orientation);
    Ok(match format {
        Format::Jpeg => (strip_jpeg(bytes, keep_icc, orientation)?, true),
        Format::Png => (strip_png(bytes, keep_icc, orientation)?, true),
        Format::Webp => (strip_webp(bytes, keep_icc, orientation)?, true),
        Format::Gif => (strip_gif(bytes)?, true),
        Format::Bmp
        | Format::Qoi
        | Format::Ico
        | Format::Tga
        | Format::Pnm
        | Format::Hdr
        | Format::Farbfeld
        | Format::Dds => (bytes.to_vec(), true),
        Format::Avif => (super::avif_meta::strip(bytes, keep_icc)?, true),
        Format::Heic => (strip_heic(bytes)?, true),
        Format::Psd
        | Format::Jpeg2000
        | Format::Exr
        | Format::Icns
        | Format::Jxl
        | Format::System => {
            return Err(crate::spec::unsupported(format!(
                "metadata cannot be removed from {} files in place; convert them with image-convert to PNG or JPEG first",
                format.name().to_ascii_uppercase()
            )));
        }
        Format::Tiff => (strip_tiff(bytes, keep_icc, orientation)?, false),
    })
}

struct Cleaned {
    found: Vec<&'static str>,
    remaining: Vec<&'static str>,
    exact: bool,
    oriented: bool,
    before: u64,
    after: u64,
}

fn remove_location(args: &Args, inputs: &[PathBuf], formats: &[Format]) -> Result<Output> {
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    let targets = output::targets(args, inputs, "clean", &ext_of)?;
    let jobs: Vec<(&PathBuf, &PathBuf, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(formats.iter().copied())
        .map(|((input, target), format)| (input, target, format))
        .collect();
    let cleaned = parallel(&jobs, |(input, target, format)| {
        let bytes =
            fs::read(input).with_context(|| format!("failed to read {}", input.display()))?;
        super::common::ensure_complete(input, *format)?;
        let (clean, changed) = super::gps::strip_location(&bytes, *format)?;
        if changed {
            drop(load_check(&clean, *format, input)?);
        }
        output::write(target, &clean)?;
        Ok((changed, bytes.len() as u64, clean.len() as u64))
    })?;
    let removed: Vec<&str> = if cleaned.iter().any(|(changed, _, _)| *changed) {
        vec!["GPS location"]
    } else {
        Vec::new()
    };
    Ok(Output::written(
        &targets,
        json!({
            "removed": removed,
            "lossless": true,
            "bytes_before": cleaned.iter().map(|(_, before, _)| before).sum::<u64>(),
            "bytes_after": cleaned.iter().map(|(_, _, after)| after).sum::<u64>(),
        }),
    ))
}

fn remove_metadata(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let location_only = args.bool("location_only");
    if location_only && (args.bool("strip_icc") || args.bool("strip_orientation")) {
        return Err(crate::spec::invalid(
            "`location_only` keeps every other tag; leave out `strip_icc` and `strip_orientation`",
        ));
    }
    let mut formats = Vec::new();
    for input in &inputs {
        formats.push(detect(input)?);
    }
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    if location_only {
        return remove_location(args, &inputs, &formats);
    }
    let targets = output::targets(args, &inputs, "clean", &ext_of)?;
    let keep_icc = !args.bool("strip_icc");
    let keep_orientation = !args.bool("strip_orientation");
    let jobs: Vec<(&PathBuf, &PathBuf, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(formats.iter().copied())
        .map(|((input, target), format)| (input, target, format))
        .collect();
    let cleaned = parallel(&jobs, |(input, target, format)| {
        let bytes =
            fs::read(input).with_context(|| format!("failed to read {}", input.display()))?;
        super::common::ensure_complete(input, *format)?;
        let found = blocks(&bytes, *format);
        let (clean, exact) = strip(&bytes, *format, keep_icc, keep_orientation)?;
        if exact {
            drop(load_check(&clean, *format, input)?);
        }
        let remaining = blocks(&clean, *format);
        let oriented = remaining.contains(&"EXIF") && kept_orientation(&clean, true).is_some();
        output::write(target, &clean)?;
        Ok(Cleaned {
            found,
            remaining,
            exact,
            oriented,
            before: bytes.len() as u64,
            after: clean.len() as u64,
        })
    })?;
    let mut removed_all: Vec<&'static str> = Vec::new();
    for file in &cleaned {
        let trimmed_exif = file.found.contains(&"EXIF") && file.remaining.contains(&"EXIF");
        for name in &file.found {
            let name = if trimmed_exif && *name == "EXIF" {
                "EXIF (all but orientation)"
            } else {
                name
            };
            if !file.remaining.contains(&name) && !removed_all.contains(&name) {
                removed_all.push(name);
            }
        }
    }
    let lossless = cleaned.iter().all(|file| file.exact);
    let orientation_kept = cleaned.iter().any(|file| file.oriented);
    let before: u64 = cleaned.iter().map(|file| file.before).sum();
    let after: u64 = cleaned.iter().map(|file| file.after).sum();
    let mut extra = json!({
        "removed": removed_all,
        "lossless": lossless,
        "bytes_before": before,
        "bytes_after": after,
    });
    if let Some(object) = extra.as_object_mut() {
        if orientation_kept {
            drop(object.insert(
                "kept".to_owned(),
                json!("EXIF orientation tag only, so photos stay upright (use `strip_orientation` to drop it)"),
            ));
        }
    }
    Ok(Output::written(&targets, extra))
}

fn load_check(bytes: &[u8], format: Format, input: &Path) -> Result<DynamicImage> {
    decode_bytes(bytes, format).map_err(|error| {
        anyhow::anyhow!(
            "cleaning {} produced an unreadable image: {error}",
            input.display()
        )
    })
}
