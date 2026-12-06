use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::PathBuf;

use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, ImageFormat};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::json;

use super::common::{
    file_size, folder_target, get_dict, invalid, load, name_of, number, paper_size, pdf_target,
    resolve, round2, unique,
};
use super::draw::{Canvas, multiply};
use crate::output::{self, Output, human_bytes};
use crate::spec::Args;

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

pub fn embed_image(doc: &mut Document, bytes: &[u8], label: &str) -> Result<Embedded> {
    if let Some(info) = jpeg_info(bytes).filter(|info| matches!(info.components, 1 | 3)) {
        let space = if info.components == 1 {
            "DeviceGray"
        } else {
            "DeviceRGB"
        };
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
    let image = image::load_from_memory(bytes)
        .map_err(|error| invalid(format!("{label} is not a supported image: {error}")))?;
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
    let has_alpha = image.color().has_alpha() && image.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let gray = !image.color().has_color();
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => i64::from(width),
        "Height" => i64::from(height),
        "BitsPerComponent" => 8,
    };
    if has_alpha {
        let alpha: Vec<u8> = image.to_rgba8().pixels().map(|p| p.0[3]).collect();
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
    let inputs = args.paths("inputs");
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
    let mut rgb = Vec::with_capacity(width * height * 3);
    let max = ((1u32 << bpc.min(8)) - 1) as f64;
    for row in data.chunks(row_bytes).take(height) {
        let samples: Vec<u8> = match bpc {
            8 => row.iter().take(width * comps).copied().collect(),
            16 => row
                .chunks(2)
                .take(width * comps)
                .map(|pair| pair.first().copied().unwrap_or(0))
                .collect(),
            _ => unpack(row, bpc, width * comps),
        };
        for pixel in samples.chunks(comps).take(width) {
            if let Some((base, hival, lookup)) = &indexed {
                let index = usize::from(pixel.first().copied().unwrap_or(0)).min(*hival);
                let n = match base {
                    Space::Gray => 1,
                    Space::Rgb => 3,
                    Space::Cmyk => 4,
                };
                let entry = lookup
                    .get(index * n..index * n + n)
                    .unwrap_or(&[0, 0, 0, 0]);
                rgb.extend_from_slice(&to_rgb(*base, entry));
            } else {
                let scaled: Vec<u8> = pixel
                    .iter()
                    .map(|v| {
                        let value = if bpc == 8 || bpc == 16 {
                            f64::from(*v)
                        } else {
                            f64::from(*v) * 255.0 / max
                        };
                        let value = value.round() as u8;
                        if inverted { 255 - value } else { value }
                    })
                    .collect();
                rgb.extend_from_slice(&to_rgb(space, &scaled));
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
    let doc = load(&input)?;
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
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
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

fn recompress_images(doc: &mut Document, max_side: u32, quality: u8, all: bool) -> usize {
    let candidates: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter_map(|(id, object)| object.as_stream().ok().map(|s| (*id, s)))
        .filter(|(_, s)| s.dict.get(b"Subtype").ok().and_then(name_of).as_deref() == Some("Image"))
        .filter(|(_, s)| {
            !s.dict.has(b"Mask") && !s.dict.has(b"Decode") && !s.dict.has(b"ImageMask")
        })
        .map(|(id, _)| id)
        .collect();
    let mut changed = 0;
    for id in candidates {
        let Some(Object::Stream(stream)) = doc.objects.get(&id) else {
            continue;
        };
        let filters = stream.filters().unwrap_or_default();
        let jpeg = filters.len() == 1 && (filters[0] == b"DCTDecode" || filters[0] == b"DCT");
        let flate = filters.is_empty() || (filters.len() == 1 && filters[0] == b"FlateDecode");
        if !jpeg && !flate {
            continue;
        }
        let Some((space, None)) = stream
            .dict
            .get(b"ColorSpace")
            .ok()
            .and_then(|c| space_of(doc, c))
        else {
            continue;
        };
        if space == Space::Cmyk {
            continue;
        }
        let Some(image) = decode_image(doc, stream) else {
            continue;
        };
        let (w, h) = image.dimensions();
        let too_big = w.max(h) > max_side;
        if !(jpeg || all || too_big || is_photo(&image)) {
            continue;
        }
        let resized = if too_big {
            image.resize(max_side, max_side, image::imageops::FilterType::Triangle)
        } else {
            image
        };
        let photo = jpeg || all || is_photo(&resized);
        let (nw, nh) = resized.dimensions();
        let gray = space == Space::Gray;
        let (data, filter) = if photo {
            let mut bytes = Vec::new();
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
            let ok = if gray {
                resized.to_luma8().write_with_encoder(encoder).is_ok()
            } else {
                resized.to_rgb8().write_with_encoder(encoder).is_ok()
            };
            if !ok {
                continue;
            }
            (bytes, "DCTDecode")
        } else {
            let raw = if gray {
                resized.to_luma8().into_raw()
            } else {
                resized.to_rgb8().into_raw()
            };
            let mut stream = Stream::new(Dictionary::new(), raw);
            if stream.compress().is_err() {
                continue;
            }
            (stream.content, "FlateDecode")
        };
        if data.len() >= stream.content.len() * 9 / 10 {
            continue;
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
        doc.objects.insert(
            id,
            Object::Stream(Stream::new(dict, data).with_compression(false)),
        );
        changed += 1;
    }
    changed
}

pub fn compress(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(&input)?;
    let before = file_size(&input);
    let level = args.str("level")?;
    let images = match level {
        "lossless" => 0,
        "strong" => recompress_images(&mut doc, 1200, 55, true),
        _ => recompress_images(&mut doc, 2000, 75, false),
    };
    let duplicates = dedupe(&mut doc);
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
    let kept_original = bytes.len() as u64 >= before;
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
            "level": level,
        }),
    );
    out.text.push_str(&if kept_original {
        "\nThe file is already compact; wrote an unchanged copy".to_owned()
    } else {
        format!("\n{} -> {}", human_bytes(before), human_bytes(after))
    });
    Ok(out)
}
