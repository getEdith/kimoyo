use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::PathBuf;

use anyhow::{Context, Result};
use image::codecs::png::PngEncoder;
use image::{DynamicImage, GenericImageView, ImageFormat};
use img_parts::ImageICC;
use img_parts::jpeg::Jpeg;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::json;

use super::common::{
    file_size, folder_target, get_dict, load, name_of, number, page_ids, paper_size, pdf_target,
    resolve, round2, to_bytes, unique, unsupported,
};
use super::draw::{Canvas, multiply};
use super::raster::{Look, own_text, rasterize};
use super::render::open_pdf_bytes;
use crate::output::{self, Output, human_bytes};
use crate::spec::Args;
use crate::tools::image::profile::{differs_from_srgb, to_srgb};

pub struct Embedded {
    pub id: ObjectId,
    pub width: u32,
    pub height: u32,
    pub orientation: [f64; 6],
}

impl Embedded {
    pub fn display_size(&self) -> (f64, f64) {
        if self.orientation[0] == 0.0 {
            (f64::from(self.height), f64::from(self.width))
        } else {
            (f64::from(self.width), f64::from(self.height))
        }
    }

    pub fn draw(&self, canvas: &mut Canvas, name: &str, x: f64, y: f64, w: f64, h: f64) {
        let matrix = multiply(self.orientation, [w, 0.0, 0.0, h, x, y]);
        canvas.save();
        canvas.transform(matrix);
        canvas.raw(&format!("/{name} Do"));
        canvas.restore();
    }
}

struct JpegInfo {
    width: u32,
    height: u32,
    components: u8,
}

fn jpeg_info(bytes: &[u8]) -> Option<JpegInfo> {
    if bytes.get(..2) != Some(&[0xFF, 0xD8]) {
        return None;
    }
    let mut index = 2;
    while index + 4 < bytes.len() {
        if bytes.get(index) != Some(&0xFF) {
            index += 1;
            continue;
        }
        let marker = *bytes.get(index + 1)?;
        if marker == 0xFF || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            index += 1;
            continue;
        }
        let length = usize::from(*bytes.get(index + 2)?) << 8 | usize::from(*bytes.get(index + 3)?);
        let is_sof = (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            let precision = *bytes.get(index + 4)?;
            let height = u32::from(*bytes.get(index + 5)?) << 8 | u32::from(*bytes.get(index + 6)?);
            let width = u32::from(*bytes.get(index + 7)?) << 8 | u32::from(*bytes.get(index + 8)?);
            let components = *bytes.get(index + 9)?;
            if precision != 8 || width == 0 || height == 0 {
                return None;
            }
            return Some(JpegInfo {
                width,
                height,
                components,
            });
        }
        index += 2 + length;
    }
    None
}

fn exif_orientation(bytes: &[u8]) -> u32 {
    exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()
        .and_then(|data| {
            data.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                .and_then(|field| field.value.get_uint(0))
        })
        .unwrap_or(1)
}

fn orientation_matrix(orientation: u32) -> [f64; 6] {
    match orientation {
        2 => [-1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        3 => [-1.0, 0.0, 0.0, -1.0, 1.0, 1.0],
        4 => [1.0, 0.0, 0.0, -1.0, 0.0, 1.0],
        5 => [0.0, -1.0, -1.0, 0.0, 1.0, 1.0],
        6 => [0.0, -1.0, 1.0, 0.0, 0.0, 1.0],
        7 => [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        8 => [0.0, 1.0, -1.0, 0.0, 1.0, 0.0],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    }
}

fn flate(dict: Dictionary, data: Vec<u8>) -> Stream {
    let mut stream = Stream::new(dict, data);
    drop(stream.compress());
    stream
}

pub fn decode_any(bytes: &[u8], label: &str) -> Result<DynamicImage> {
    let format = crate::tools::image::identify(bytes, std::path::Path::new(label));
    let Some(format) = format else {
        return Err(unsupported(format!(
            "{label} is not a supported image; use {}",
            crate::tools::image::READABLE
        )));
    };
    crate::tools::image::decoder_for(Cursor::new(bytes), format)
        .and_then(|decoder| {
            crate::tools::image::profile::read_named(
                decoder,
                label,
                crate::tools::image::profile::Space::Srgb,
            )
        })
        .map_err(|error| unsupported(format!("{label} is not a supported image: {error}")))
}

fn jpeg_profile(bytes: &[u8], color: bool) -> Option<Vec<u8>> {
    let icc = Jpeg::from_bytes(bytes.to_vec().into())
        .ok()?
        .icc_profile()?;
    differs_from_srgb(&icc, color).then(|| icc.to_vec())
}

fn stored_profile(doc: &Document, dict: &Dictionary) -> Option<Vec<u8>> {
    let Object::Array(items) = resolve(doc, dict.get(b"ColorSpace").ok()?) else {
        return None;
    };
    if items.first().and_then(name_of)? != "ICCBased" {
        return None;
    }
    match resolve(doc, items.get(1)?) {
        Object::Stream(stream) => stream
            .decompressed_content()
            .ok()
            .or_else(|| Some(stream.content.clone())),
        _ => None,
    }
}

pub fn embed_image(doc: &mut Document, bytes: &[u8], label: &str) -> Result<Embedded> {
    if let Some(info) = jpeg_info(bytes).filter(|info| matches!(info.components, 1 | 3)) {
        let space = if info.components == 1 {
            "DeviceGray"
        } else {
            "DeviceRGB"
        };
        let space = jpeg_profile(bytes, info.components == 3).map_or_else(
            || space.into(),
            |icc| {
                let profile = flate(
                    dictionary! { "N" => i64::from(info.components), "Alternate" => space },
                    icc,
                );
                Object::Array(vec!["ICCBased".into(), doc.add_object(profile).into()])
            },
        );
        let stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => i64::from(info.width),
                "Height" => i64::from(info.height),
                "ColorSpace" => space,
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            bytes.to_vec(),
        )
        .with_compression(false);
        let id = doc.add_object(stream);
        return Ok(Embedded {
            id,
            width: info.width,
            height: info.height,
            orientation: orientation_matrix(exif_orientation(bytes)),
        });
    }
    let image = decode_any(bytes, label)?;
    let orientation = if jpeg_info(bytes).is_some() {
        orientation_matrix(exif_orientation(bytes))
    } else {
        orientation_matrix(1)
    };
    let id = embed_pixels(doc, &image);
    Ok(Embedded {
        id,
        width: image.width(),
        height: image.height(),
        orientation,
    })
}

pub fn embed_pixels(doc: &mut Document, image: &DynamicImage) -> ObjectId {
    let (width, height) = image.dimensions();
    let alpha: Option<Vec<u8>> = image
        .color()
        .has_alpha()
        .then(|| {
            image
                .to_rgba8()
                .pixels()
                .map(|p| p.0[3])
                .collect::<Vec<u8>>()
        })
        .filter(|alpha| alpha.iter().any(|a| *a < 255));
    let gray = !image.color().has_color();
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => i64::from(width),
        "Height" => i64::from(height),
        "BitsPerComponent" => 8,
    };
    if let Some(alpha) = alpha {
        let mask = flate(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => i64::from(width),
                "Height" => i64::from(height),
                "ColorSpace" => "DeviceGray",
                "BitsPerComponent" => 8,
            },
            alpha,
        );
        dict.set("SMask", doc.add_object(mask));
    }
    let data = if gray {
        dict.set("ColorSpace", "DeviceGray");
        image.to_luma8().into_raw()
    } else {
        dict.set("ColorSpace", "DeviceRGB");
        image.to_rgb8().into_raw()
    };
    doc.add_object(flate(dict, data))
}

pub fn images_to_pdf(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let paper = args.str("page_size")?;
    let margin = args.f64("margin")?;
    let dpi = args.int("dpi")? as f64;
    let orientation = args.str("orientation")?;
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for path in &inputs {
        let bytes =
            std::fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let image = embed_image(&mut doc, &bytes, &path.display().to_string())?;
        let (iw, ih) = image.display_size();
        let (natural_w, natural_h) = (iw * 72.0 / dpi, ih * 72.0 / dpi);
        let (mut page_w, mut page_h) = match paper_size(paper) {
            Some(size) => size,
            None => (natural_w + 2.0 * margin, natural_h + 2.0 * margin),
        };
        let landscape = match orientation {
            "landscape" => true,
            "portrait" => false,
            _ => iw > ih,
        };
        if paper != "fit" && landscape != (page_w > page_h) {
            std::mem::swap(&mut page_w, &mut page_h);
        }
        let avail_w = (page_w - 2.0 * margin).max(1.0);
        let avail_h = (page_h - 2.0 * margin).max(1.0);
        let scale = (avail_w / iw).min(avail_h / ih);
        let (w, h) = (iw * scale, ih * scale);
        let x = (page_w - w) / 2.0;
        let y = (page_h - h) / 2.0;
        let mut canvas = Canvas::default();
        image.draw(&mut canvas, "Im1", x, y, w, h);
        let content = doc.add_object(Stream::new(Dictionary::new(), canvas.into_bytes()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(round2(page_w)), Object::Real(round2(page_h))],
            "Contents" => content,
            "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => image.id } },
        });
        kids.push(Object::Reference(page));
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let first = inputs.first().context("no images given")?;
    let path = output::target(args, Some(first), "output", "", "pdf");
    let path = if inputs.len() > 1 && args.opt_str("output").is_none() {
        unique(path.with_file_name(format!(
            "{}-images.pdf",
            first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
        )))
    } else {
        path
    };
    super::common::save(&mut doc, &path)?;
    Ok(Output::written(&[path], json!({ "pages": inputs.len() })))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Space {
    Gray,
    Rgb,
    Cmyk,
}

type Palette = (Space, usize, Vec<u8>);

fn space_of(doc: &Document, object: &Object) -> Option<(Space, Option<Palette>)> {
    let object = resolve(doc, object);
    let simple = |name: &str| match name {
        "DeviceGray" | "CalGray" | "G" => Some(Space::Gray),
        "DeviceRGB" | "CalRGB" | "RGB" => Some(Space::Rgb),
        "DeviceCMYK" | "CMYK" => Some(Space::Cmyk),
        _ => None,
    };
    match object {
        Object::Name(name) => simple(&String::from_utf8_lossy(name)).map(|s| (s, None)),
        Object::Array(items) => {
            let family = items.first().and_then(name_of)?;
            match family.as_str() {
                "ICCBased" => {
                    let n = items
                        .get(1)
                        .and_then(|s| get_dict(doc, s))
                        .and_then(|d| d.get(b"N").ok())
                        .and_then(|n| number(doc, n))? as i64;
                    match n {
                        1 => Some((Space::Gray, None)),
                        3 => Some((Space::Rgb, None)),
                        4 => Some((Space::Cmyk, None)),
                        _ => None,
                    }
                }
                "CalRGB" => Some((Space::Rgb, None)),
                "CalGray" => Some((Space::Gray, None)),
                "Indexed" | "I" => {
                    let (base, _) = space_of(doc, items.get(1)?)?;
                    let hival = items.get(2).and_then(|h| number(doc, h))? as usize;
                    let lookup = match resolve(doc, items.get(3)?) {
                        Object::String(bytes, _) => bytes.clone(),
                        Object::Stream(stream) => stream.decompressed_content().ok()?,
                        _ => return None,
                    };
                    Some((base, Some((base, hival, lookup))))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn to_rgb(space: Space, pixel: &[u8]) -> [u8; 3] {
    match (space, pixel) {
        (Space::Gray, [g, ..]) => [*g, *g, *g],
        (Space::Rgb, [r, g, b, ..]) => [*r, *g, *b],
        (Space::Cmyk, [c, m, y, k, ..]) => {
            let k = 255 - u16::from(*k);
            let channel = |v: u8| ((255 - u16::from(v)) * k / 255) as u8;
            [channel(*c), channel(*m), channel(*y)]
        }
        _ => [0, 0, 0],
    }
}

fn unpack(row: &[u8], bpc: usize, count: usize) -> Vec<u8> {
    let mut values = Vec::with_capacity(count);
    let per_byte = 8 / bpc;
    let mask = (1u16 << bpc) - 1;
    for index in 0..count {
        let byte = row.get(index / per_byte).copied().unwrap_or(0);
        let shift = 8 - bpc * (index % per_byte + 1);
        values.push(((u16::from(byte) >> shift) & mask) as u8);
    }
    values
}

pub fn decode_image(doc: &Document, stream: &Stream) -> Option<DynamicImage> {
    let dict = &stream.dict;
    let width = dict.get(b"Width").ok().and_then(|w| number(doc, w))? as usize;
    let height = dict.get(b"Height").ok().and_then(|h| number(doc, h))? as usize;
    if width == 0 || height == 0 || width.saturating_mul(height) > 200_000_000 {
        return None;
    }
    let filters = stream.filters().unwrap_or_default();
    if filters
        .last()
        .is_some_and(|f| *f == b"DCTDecode" || *f == b"DCT")
    {
        if filters.len() != 1 {
            return None;
        }
        return image::load_from_memory_with_format(&stream.content, ImageFormat::Jpeg).ok();
    }
    let data = stream.decompressed_content().ok()?;
    let mask = dict.get(b"ImageMask").ok().and_then(|m| m.as_bool().ok()) == Some(true);
    let bpc = if mask {
        1
    } else {
        dict.get(b"BitsPerComponent")
            .ok()
            .and_then(|b| number(doc, b))? as usize
    };
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let (space, indexed) = if mask {
        (Space::Gray, None)
    } else {
        space_of(doc, dict.get(b"ColorSpace").ok()?)?
    };
    let comps = if indexed.is_some() {
        1
    } else {
        match space {
            Space::Gray => 1,
            Space::Rgb => 3,
            Space::Cmyk => 4,
        }
    };
    let row_bytes = (width * comps * bpc).div_ceil(8);
    if data.len() < row_bytes * height {
        return None;
    }
    let inverted = dict
        .get(b"Decode")
        .ok()
        .and_then(|d| d.as_array().ok())
        .and_then(|d| d.first())
        .and_then(|first| number(doc, first))
        .is_some_and(|first| first > 0.5);
    if bpc == 8 && indexed.is_none() && !inverted && space != Space::Cmyk {
        let used = width * comps;
        let mut raw = Vec::with_capacity(used * height);
        for row in data.chunks(row_bytes).take(height) {
            raw.extend_from_slice(row.get(..used)?);
        }
        return if space == Space::Gray {
            image::GrayImage::from_raw(width as u32, height as u32, raw)
                .map(DynamicImage::ImageLuma8)
        } else {
            image::RgbImage::from_raw(width as u32, height as u32, raw).map(DynamicImage::ImageRgb8)
        };
    }
    let mut rgb = Vec::with_capacity(width * height * 3);
    let max = ((1u32 << bpc.min(8)) - 1) as f64;
    let mut samples: Vec<u8> = Vec::with_capacity(width * comps);
    let lookup_width = match indexed.as_ref().map(|(base, ..)| *base) {
        Some(Space::Gray) => 1,
        Some(Space::Cmyk) => 4,
        _ => 3,
    };
    for row in data.chunks(row_bytes).take(height) {
        samples.clear();
        match bpc {
            8 => samples.extend(row.iter().take(width * comps)),
            16 => samples.extend(
                row.chunks(2)
                    .take(width * comps)
                    .map(|pair| pair.first().copied().unwrap_or(0)),
            ),
            _ => samples.extend(unpack(row, bpc, width * comps)),
        }
        for pixel in samples.chunks(comps).take(width) {
            if let Some((base, hival, lookup)) = &indexed {
                let index = usize::from(pixel.first().copied().unwrap_or(0)).min(*hival);
                let entry = lookup
                    .get(index * lookup_width..index * lookup_width + lookup_width)
                    .unwrap_or(&[0, 0, 0, 0]);
                rgb.extend_from_slice(&to_rgb(*base, entry));
            } else {
                let mut scaled = [0u8; 4];
                for (slot, v) in scaled.iter_mut().zip(pixel) {
                    let value = if bpc == 8 || bpc == 16 {
                        *v
                    } else {
                        (f64::from(*v) * 255.0 / max).round() as u8
                    };
                    *slot = if inverted { 255 - value } else { value };
                }
                rgb.extend_from_slice(&to_rgb(space, &scaled[..comps]));
            }
        }
    }
    let buffer = image::RgbImage::from_raw(width as u32, height as u32, rgb)?;
    let image = DynamicImage::ImageRgb8(buffer);
    Some(if space == Space::Gray && indexed.is_none() {
        DynamicImage::ImageLuma8(image.to_luma8())
    } else {
        image
    })
}

fn masks(doc: &Document) -> HashSet<ObjectId> {
    doc.objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .filter(|stream| {
            stream
                .dict
                .get(b"Subtype")
                .ok()
                .and_then(name_of)
                .as_deref()
                == Some("Image")
        })
        .flat_map(|stream| {
            [&b"SMask"[..], b"Mask"]
                .into_iter()
                .filter_map(|key| {
                    stream
                        .dict
                        .get(key)
                        .ok()
                        .and_then(|m| m.as_reference().ok())
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn extract_images(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let min = args.int("min_size")? as f64;
    let as_png = args.str("format")? == "png";
    let masks = masks(&doc);
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut planned: Vec<(ObjectId, &Stream)> = doc
        .objects
        .iter()
        .filter(|(id, _)| !masks.contains(id))
        .filter_map(|(id, object)| object.as_stream().ok().map(|s| (*id, s)))
        .filter(|(_, s)| s.dict.get(b"Subtype").ok().and_then(name_of).as_deref() == Some("Image"))
        .filter(|(_, s)| {
            let w = s
                .dict
                .get(b"Width")
                .ok()
                .and_then(|w| number(&doc, w))
                .unwrap_or(0.0);
            let h = s
                .dict
                .get(b"Height")
                .ok()
                .and_then(|h| number(&doc, h))
                .unwrap_or(0.0);
            w >= min && h >= min
        })
        .collect();
    planned.sort_by_key(|(id, _)| *id);
    if planned.is_empty() {
        return Ok(Output::with(
            "No embedded images found",
            json!({ "count": 0, "skipped": 0, "images": [] }),
        ));
    }
    let folder = folder_target(args, &input, "images")?;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    for (index, (id, stream)) in planned.iter().enumerate() {
        let filters: Vec<String> = stream
            .filters()
            .unwrap_or_default()
            .iter()
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .collect();
        let base = format!("{stem}-image-{}", index + 1);
        let (bytes, ext) = if !as_png
            && filters.len() == 1
            && (filters[0] == "DCTDecode" || filters[0] == "DCT")
        {
            (stream.content.clone(), "jpg")
        } else if filters.len() == 1 && filters[0] == "JPXDecode" {
            (stream.content.clone(), "jp2")
        } else if let Some(mut image) = decode_image(&doc, stream) {
            if let Some(icc) = stored_profile(&doc, &stream.dict) {
                to_srgb(&mut image, &icc);
            }
            if let Some(alpha) = stream
                .dict
                .get(b"SMask")
                .ok()
                .and_then(|m| m.as_reference().ok())
                .and_then(|m| doc.get_object(m).ok())
                .and_then(|m| m.as_stream().ok())
                .and_then(|m| decode_image(&doc, m))
                .filter(|m| m.dimensions() == image.dimensions())
            {
                let mut rgba = image.to_rgba8();
                for (pixel, a) in rgba.pixels_mut().zip(alpha.to_luma8().pixels()) {
                    pixel.0[3] = a.0[0];
                }
                image = DynamicImage::ImageRgba8(rgba);
            }
            let mut bytes = Vec::new();
            image
                .write_with_encoder(PngEncoder::new(&mut bytes))
                .context("failed to encode PNG")?;
            (bytes, "png")
        } else {
            skipped.push(json!({ "object": id.0, "filters": filters }));
            continue;
        };
        let path = unique(folder.join(format!("{base}.{ext}")));
        output::write(&path, &bytes)?;
        items.push(json!({
            "path": path.display().to_string(),
            "object": id.0,
            "width": stream.dict.get(b"Width").ok().and_then(|w| number(&doc, w)),
            "height": stream.dict.get(b"Height").ok().and_then(|h| number(&doc, h)),
            "format": ext,
        }));
        paths.push(path);
    }
    let mut output = Output::written(
        &paths,
        json!({ "count": items.len(), "skipped": skipped.len(), "images": items }),
    );
    if !skipped.is_empty() {
        output.data["skipped_images"] = json!(skipped);
        output.text.push_str(&format!(
            "\n{} image(s) use encodings that cannot be exported (for example CCITT or JBIG2)",
            skipped.len()
        ));
    }
    Ok(output)
}

fn replace_refs(object: &mut Object, map: &HashMap<ObjectId, ObjectId>) {
    match object {
        Object::Reference(id) => {
            if let Some(target) = map.get(id) {
                *id = *target;
            }
        }
        Object::Array(items) => items.iter_mut().for_each(|item| replace_refs(item, map)),
        Object::Dictionary(dict) => dict
            .iter_mut()
            .for_each(|(_, value)| replace_refs(value, map)),
        Object::Stream(stream) => stream
            .dict
            .iter_mut()
            .for_each(|(_, value)| replace_refs(value, map)),
        _ => {}
    }
}

fn dedupe(doc: &mut Document) -> usize {
    let mut seen: HashMap<u64, Vec<ObjectId>> = HashMap::new();
    let mut map = HashMap::new();
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in ids {
        let Some(Object::Stream(stream)) = doc.objects.get(&id) else {
            continue;
        };
        let mut hasher = DefaultHasher::new();
        stream.content.hash(&mut hasher);
        let mut dict_bytes = Vec::new();
        drop(lopdf::Writer::write_object(
            &mut dict_bytes,
            &Object::Dictionary(stream.dict.clone()),
        ));
        dict_bytes.hash(&mut hasher);
        let key = hasher.finish();
        let bucket = seen.entry(key).or_default();
        let twin = bucket.iter().copied().find(|other| {
            matches!((doc.objects.get(other), doc.objects.get(&id)), (Some(Object::Stream(a)), Some(Object::Stream(b))) if a.content == b.content && a.dict == b.dict)
        });
        match twin {
            Some(twin) => drop(map.insert(id, twin)),
            None => bucket.push(id),
        }
    }
    if map.is_empty() {
        return 0;
    }
    for object in doc.objects.values_mut() {
        replace_refs(object, &map);
    }
    for (_, value) in &mut doc.trailer {
        replace_refs(value, &map);
    }
    for id in map.keys() {
        drop(doc.objects.remove(id));
    }
    map.len()
}

fn is_photo(image: &DynamicImage) -> bool {
    let rgb = image.to_rgb8();
    let total = rgb.pixels().len().max(1);
    let step = (total / 4096).max(1);
    let mut colors = HashSet::new();
    for pixel in rgb.pixels().step_by(step) {
        colors.insert(pixel.0);
        if colors.len() > 600 {
            return true;
        }
    }
    false
}

type Matrix = [f64; 6];

type Resize = ((u32, u32), (u32, u32));

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

struct UsageScan<'a> {
    doc: &'a Document,
    sizes: HashMap<ObjectId, (f64, f64)>,
    budget: usize,
}

fn matrix_of(doc: &Document, object: Option<&Object>) -> Matrix {
    let Some(Object::Array(items)) = object.map(|o| resolve(doc, o)) else {
        return IDENTITY;
    };
    let values: Vec<f64> = items.iter().filter_map(|v| number(doc, v)).collect();
    match values.as_slice() {
        [a, b, c, d, e, f] => [*a, *b, *c, *d, *e, *f],
        _ => IDENTITY,
    }
}

impl UsageScan<'_> {
    fn content(&mut self, bytes: &[u8], resources: &Dictionary, start: Matrix, depth: usize) {
        if depth > 8 || self.budget == 0 {
            return;
        }
        let Ok(content) = lopdf::content::Content::decode(bytes) else {
            return;
        };
        let xobjects = resources
            .get(b"XObject")
            .ok()
            .and_then(|x| get_dict(self.doc, x))
            .cloned()
            .unwrap_or_default();
        let mut ctm = start;
        let mut stack: Vec<Matrix> = Vec::new();
        for operation in &content.operations {
            if self.budget == 0 {
                return;
            }
            self.budget -= 1;
            match operation.operator.as_str() {
                "q" => stack.push(ctm),
                "Q" => ctm = stack.pop().unwrap_or(start),
                "cm" => {
                    let values: Vec<f64> = operation
                        .operands
                        .iter()
                        .filter_map(|v| number(self.doc, v))
                        .collect();
                    if let [a, b, c, d, e, f] = values.as_slice() {
                        ctm = multiply([*a, *b, *c, *d, *e, *f], ctm);
                    }
                }
                "Do" => {
                    let Some(name) = operation.operands.first().and_then(|n| n.as_name().ok())
                    else {
                        continue;
                    };
                    let Ok(Object::Reference(id)) = xobjects.get(name) else {
                        continue;
                    };
                    self.draw(*id, ctm, &resources.clone(), depth);
                }
                _ => {}
            }
        }
    }

    fn draw(&mut self, id: ObjectId, ctm: Matrix, outer: &Dictionary, depth: usize) {
        let Ok(Object::Stream(stream)) = self.doc.get_object(id) else {
            return;
        };
        match stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(name_of)
            .as_deref()
        {
            Some("Image") => {
                let width = ctm[0].hypot(ctm[1]);
                let height = ctm[2].hypot(ctm[3]);
                let slot = self.sizes.entry(id).or_insert((0.0, 0.0));
                slot.0 = slot.0.max(width);
                slot.1 = slot.1.max(height);
            }
            Some("Form") => {
                let matrix = matrix_of(self.doc, stream.dict.get(b"Matrix").ok());
                let resources = stream
                    .dict
                    .get(b"Resources")
                    .ok()
                    .and_then(|r| get_dict(self.doc, r))
                    .cloned()
                    .unwrap_or_else(|| outer.clone());
                let Ok(bytes) = stream.decompressed_content() else {
                    return;
                };
                self.content(&bytes, &resources, multiply(matrix, ctm), depth + 1);
            }
            _ => {}
        }
    }
}

fn image_usage(doc: &Document) -> HashMap<ObjectId, (f64, f64)> {
    let mut scan = UsageScan {
        doc,
        sizes: HashMap::new(),
        budget: 5_000_000,
    };
    for (_, page) in doc.get_pages() {
        let bytes = super::draw::page_content(doc, page);
        let resources = super::draw::page_resources(doc, page);
        scan.content(&bytes, &resources, IDENTITY, 0);
    }
    scan.sizes
}

#[derive(Clone, Copy)]
struct Plan {
    dpi: f64,
    max_side: u32,
    quality: u8,
    all: bool,
}

fn target_size(width: u32, height: u32, drawn: Option<(f64, f64)>, plan: Plan) -> (u32, u32) {
    let mut scale: f64 = 1.0;
    if let Some((w_pt, h_pt)) = drawn.filter(|(w, h)| *w > 0.01 && *h > 0.01) {
        let wanted = (w_pt / 72.0 * plan.dpi / f64::from(width))
            .max(h_pt / 72.0 * plan.dpi / f64::from(height));
        if wanted < 0.8 {
            scale = wanted;
        }
    }
    let side = f64::from(width.max(height)) * scale;
    if side > f64::from(plan.max_side) {
        scale *= f64::from(plan.max_side) / side;
    }
    if scale >= 1.0 {
        return (width, height);
    }
    (
        ((f64::from(width) * scale).round() as u32).max(1),
        ((f64::from(height) * scale).round() as u32).max(1),
    )
}

struct Recoded {
    id: ObjectId,
    stream: Stream,
    size: (u32, u32),
}

fn recode(
    doc: &Document,
    id: ObjectId,
    drawn: Option<(f64, f64)>,
    plan: Plan,
    mask_size: Option<(u32, u32)>,
) -> Option<Recoded> {
    let Ok(Object::Stream(stream)) = doc.get_object(id) else {
        return None;
    };
    let filters = stream.filters().unwrap_or_default();
    let jpeg = filters.len() == 1 && (filters[0] == b"DCTDecode" || filters[0] == b"DCT");
    let flate = filters.is_empty() || (filters.len() == 1 && filters[0] == b"FlateDecode");
    if !jpeg && !flate {
        return None;
    }
    let (space, indexed) = stream
        .dict
        .get(b"ColorSpace")
        .ok()
        .and_then(|c| space_of(doc, c))?;
    if indexed.is_some() || space == Space::Cmyk {
        return None;
    }
    let image = decode_image(doc, stream)?;
    let (w, h) = image.dimensions();
    let (nw, nh) = match mask_size {
        Some(size) => size,
        None => target_size(w, h, drawn, plan),
    };
    let resized = (nw, nh) != (w, h);
    let is_mask = mask_size.is_some();
    if !(jpeg || resized || (!is_mask && (plan.all || is_photo(&image)))) {
        return None;
    }
    let image = if resized {
        image.resize_exact(nw, nh, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let gray = space == Space::Gray;
    let photo = !is_mask && (jpeg || plan.all || is_photo(&image));
    let (data, filter) = if photo {
        let mut bytes = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, plan.quality);
        let encoded = if gray {
            image.to_luma8().write_with_encoder(encoder)
        } else {
            image.to_rgb8().write_with_encoder(encoder)
        };
        encoded.ok()?;
        (bytes, "DCTDecode")
    } else {
        let raw = if gray {
            image.to_luma8().into_raw()
        } else {
            image.to_rgb8().into_raw()
        };
        let mut stream = Stream::new(Dictionary::new(), raw);
        stream.compress().ok()?;
        (stream.content, "FlateDecode")
    };
    if !resized && data.len() >= stream.content.len() * 9 / 10 {
        return None;
    }
    let mut dict = stream.dict.clone();
    for key in [&b"Filter"[..], b"DecodeParms", b"Length", b"DL"] {
        drop(dict.remove(key));
    }
    dict.set("Width", i64::from(nw));
    dict.set("Height", i64::from(nh));
    dict.set("BitsPerComponent", 8);
    dict.set("Filter", filter);
    if !matches!(
        dict.get(b"ColorSpace"),
        Ok(Object::Array(_) | Object::Reference(_))
    ) {
        dict.set("ColorSpace", if gray { "DeviceGray" } else { "DeviceRGB" });
    }
    Some(Recoded {
        id,
        stream: Stream::new(dict, data).with_compression(false),
        size: (nw, nh),
    })
}

fn in_parallel<T: Sync, R: Send>(items: &[T], work: &(dyn Fn(&T) -> Option<R> + Sync)) -> Vec<R> {
    let workers = crate::cpu::workers(items.len());
    if workers <= 1 {
        return items.iter().filter_map(work).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            break;
                        };
                        if let Some(result) = work(item) {
                            done.push(result);
                        }
                    }
                    done
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

fn recompress_images(doc: &mut Document, plan: Plan) -> usize {
    let usage = image_usage(doc);
    let mut parents: HashMap<ObjectId, ObjectId> = HashMap::new();
    let mut candidates = Vec::new();
    for (id, object) in &doc.objects {
        let Object::Stream(stream) = object else {
            continue;
        };
        if stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(name_of)
            .as_deref()
            != Some("Image")
        {
            continue;
        }
        if let Ok(mask) = stream.dict.get(b"SMask").and_then(Object::as_reference) {
            parents.insert(mask, *id);
        }
        if stream.dict.has(b"Mask") || stream.dict.has(b"Decode") || stream.dict.has(b"ImageMask") {
            continue;
        }
        candidates.push(*id);
    }
    let (masks, images): (Vec<ObjectId>, Vec<ObjectId>) = candidates
        .into_iter()
        .partition(|id| parents.contains_key(id));
    let shared: &Document = doc;
    let recoded = in_parallel(&images, &|id| {
        recode(shared, *id, usage.get(id).copied(), plan, None)
    });
    let original_size = |id: &ObjectId| -> Option<(u32, u32)> {
        let Ok(Object::Stream(stream)) = shared.get_object(*id) else {
            return None;
        };
        let w = stream
            .dict
            .get(b"Width")
            .ok()
            .and_then(|w| number(shared, w))?;
        let h = stream
            .dict
            .get(b"Height")
            .ok()
            .and_then(|h| number(shared, h))?;
        Some((w as u32, h as u32))
    };
    let new_sizes: HashMap<ObjectId, Resize> = recoded
        .iter()
        .filter_map(|r| Some((r.id, (original_size(&r.id)?, r.size))))
        .collect();
    let mask_jobs: Vec<(ObjectId, (u32, u32))> = masks
        .iter()
        .filter_map(|mask| {
            let parent = parents.get(mask)?;
            let (before, after) = new_sizes.get(parent)?;
            (before != after && original_size(mask) == Some(*before)).then_some((*mask, *after))
        })
        .collect();
    let recoded_masks = in_parallel(&mask_jobs, &|(id, size)| {
        recode(shared, *id, None, plan, Some(*size))
    });
    let mut changed = 0;
    for item in recoded.into_iter().chain(recoded_masks) {
        doc.objects.insert(item.id, Object::Stream(item.stream));
        changed += 1;
    }
    changed
}

fn recompress_flate(doc: &mut Document) -> usize {
    let mut improved = 0;
    for object in doc.objects.values_mut() {
        let Object::Stream(stream) = object else {
            continue;
        };
        let only_flate =
            matches!(stream.filters().as_deref(), Ok([filter]) if *filter == b"FlateDecode");
        if !only_flate || stream.dict.has(b"DecodeParms") || stream.content.len() < 256 {
            continue;
        }
        let Ok(raw) = stream.decompressed_content() else {
            continue;
        };
        let mut fresh = Stream::new(Dictionary::new(), raw);
        if fresh.compress().is_err() || !fresh.dict.has(b"Filter") {
            continue;
        }
        if fresh.content.len() + 16 < stream.content.len() {
            stream.set_content(fresh.content);
            improved += 1;
        }
    }
    improved
}

pub fn compress(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let before = file_size(&input);
    let level = args.str("level")?;
    let gray = args.bool("grayscale");
    let mut rasterized = 0;
    if level == "extreme" {
        let pdf = open_pdf_bytes(
            to_bytes(&mut doc.clone())?,
            None,
            &input.display().to_string(),
        )?;
        let mask = vec![true; page_ids(&doc).len()];
        let look = Look {
            dpi: 110.0,
            quality: 50,
            gray,
        };
        let tracker = crate::progress::Tracker::new(mask.len() as u64, "pages");
        rasterized = rasterize(
            &mut doc,
            &pdf,
            &mask,
            look,
            &mut |_, page| Ok(own_text(page)),
            &mut || tracker.advance(1),
        )?;
    } else if gray {
        super::gray::grayscale(&mut doc)?;
    }
    let mut duplicates = dedupe(&mut doc);
    let images = match level {
        "lossless" | "extreme" => 0,
        "strong" => recompress_images(
            &mut doc,
            Plan {
                dpi: 110.0,
                max_side: 1600,
                quality: 55,
                all: true,
            },
        ),
        _ => recompress_images(
            &mut doc,
            Plan {
                dpi: 150.0,
                max_side: 2400,
                quality: 75,
                all: false,
            },
        ),
    };
    if images > 0 {
        duplicates += dedupe(&mut doc);
    }
    let restreamed = recompress_flate(&mut doc);
    if args.bool("strip_metadata") {
        drop(doc.trailer.remove(b"Info"));
        if let Ok(catalog) = doc.catalog_mut() {
            drop(catalog.remove(b"Metadata"));
        }
    }
    drop(doc.prune_objects());
    for object in doc.objects.values_mut() {
        if let Object::Stream(stream) = object {
            if stream.filters().unwrap_or_default().is_empty() {
                drop(stream.compress());
            }
        }
    }
    let mut bytes = Vec::new();
    doc.save_modern(&mut bytes)
        .context("failed to write the compressed PDF")?;
    let path = pdf_target(args, &input, "compressed");
    let kept_original = !gray && bytes.len() as u64 >= before;
    if kept_original {
        let original =
            std::fs::read(&input).with_context(|| format!("failed to read {}", input.display()))?;
        output::write(&path, &original)?;
    } else {
        output::write(&path, &bytes)?;
    }
    let after = file_size(&path);
    let saved = before.saturating_sub(after);
    let mut out = Output::written(
        &[path],
        json!({
            "original_bytes": before,
            "compressed_bytes": after,
            "saved_bytes": saved,
            "saved_percent": round2(saved as f64 * 100.0 / before.max(1) as f64),
            "images_recompressed": images,
            "duplicate_streams_merged": duplicates,
            "streams_recompressed": restreamed,
            "level": level,
            "grayscale": gray,
            "pages_rasterized": rasterized,
        }),
    );
    out.text.push_str(&if kept_original {
        "\nThe file is already compact; wrote an unchanged copy".to_owned()
    } else {
        format!("\n{} -> {}", human_bytes(before), human_bytes(after))
    });
    Ok(out)
}
