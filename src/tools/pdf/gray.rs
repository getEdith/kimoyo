use anyhow::Result;
use image::DynamicImage;
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, ObjectId, Stream, dictionary};

use super::common::{load, page_ids, pdf_target, resolve, save};
use super::images::decode_image;
use crate::output::Output;
use crate::spec::Args;

pub fn luma(r: f64, g: f64, b: f64) -> f64 {
    let level = (0.299 * r + 0.587 * g + 0.114 * b).clamp(0.0, 1.0);
    (level * 10_000.0).round() / 10_000.0
}

fn cmyk_luma(c: f64, m: f64, y: f64, k: f64) -> f64 {
    luma(
        (1.0 - c) * (1.0 - k),
        (1.0 - m) * (1.0 - k),
        (1.0 - y) * (1.0 - k),
    )
}

fn numbers(operands: &[Object]) -> Option<Vec<f64>> {
    operands
        .iter()
        .map(|operand| match operand {
            Object::Integer(value) => Some(*value as f64),
            Object::Real(value) => Some(*value),
            _ => None,
        })
        .collect()
}

fn gray_operation(operation: &Operation) -> Option<Operation> {
    let stroke = matches!(operation.operator.as_str(), "RG" | "K" | "SC" | "SCN");
    let fill = matches!(operation.operator.as_str(), "rg" | "k" | "sc" | "scn");
    if !stroke && !fill {
        return None;
    }
    let values = numbers(&operation.operands)?;
    let level = match values.as_slice() {
        [r, g, b] => luma(*r, *g, *b),
        [c, m, y, k] => cmyk_luma(*c, *m, *y, *k),
        _ => return None,
    };
    Some(Operation::new(
        if stroke { "G" } else { "g" },
        vec![Object::Real(level)],
    ))
}

pub fn gray_content(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut content = Content::decode(bytes).ok()?;
    let mut changed = false;
    for operation in &mut content.operations {
        if let Some(gray) = gray_operation(operation) {
            *operation = gray;
            changed = true;
        }
    }
    if changed { content.encode().ok() } else { None }
}

fn gray_array(object: &Object) -> Option<Object> {
    let Object::Array(items) = object else {
        return None;
    };
    let values = numbers(items)?;
    let level = match values.as_slice() {
        [r, g, b] => luma(*r, *g, *b),
        [c, m, y, k] => cmyk_luma(*c, *m, *y, *k),
        _ => return None,
    };
    Some(Object::Array(vec![Object::Real(level)]))
}

fn plain_content(stream: &Stream) -> Option<Vec<u8>> {
    if stream.dict.has(b"Filter") {
        stream.decompressed_content().ok()
    } else {
        Some(stream.content.clone())
    }
}

fn page_content(doc: &Document, page: ObjectId) -> Option<Vec<u8>> {
    let contents = resolve(doc, doc.get_dictionary(page).ok()?.get(b"Contents").ok()?);
    let parts = match contents {
        Object::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    let mut bytes = Vec::new();
    for part in parts {
        let Object::Stream(stream) = resolve(doc, part) else {
            return None;
        };
        bytes.extend(plain_content(stream)?);
        bytes.push(b'\n');
    }
    Some(bytes)
}

fn has_subtype(stream: &Stream, wanted: &[u8]) -> bool {
    stream
        .dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|name| name == wanted)
}

fn is_gray_image(doc: &Document, stream: &Stream) -> bool {
    let space = stream
        .dict
        .get(b"ColorSpace")
        .ok()
        .map(|space| match space {
            Object::Reference(id) => doc.get_object(*id).cloned().unwrap_or(Object::Null),
            other => other.clone(),
        });
    matches!(space, Some(Object::Name(name)) if name == b"DeviceGray" || name == b"CalGray")
        || stream
            .dict
            .get(b"ImageMask")
            .and_then(Object::as_bool)
            .unwrap_or(false)
}

fn gray_image(doc: &Document, stream: &Stream) -> Option<Stream> {
    if is_gray_image(doc, stream) {
        return None;
    }
    let picture = decode_image(doc, stream)?;
    let luma = DynamicImage::ImageLuma8(picture.to_luma8());
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => i64::from(luma.width()),
        "Height" => i64::from(luma.height()),
        "ColorSpace" => "DeviceGray",
        "BitsPerComponent" => 8,
    };
    for key in [&b"SMask"[..], b"Mask", b"Interpolate", b"Intent"] {
        if let Ok(value) = stream.dict.get(key) {
            dict.set(key.to_vec(), value.clone());
        }
    }
    let jpeg = stream
        .filters()
        .is_ok_and(|filters| filters.iter().any(|filter| filter == b"DCTDecode"));
    if jpeg {
        let mut bytes = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85);
        luma.write_with_encoder(encoder).ok()?;
        dict.set("Filter", "DCTDecode");
        return Some(Stream::new(dict, bytes).with_compression(false));
    }
    let mut gray = Stream::new(dict, luma.into_bytes());
    gray.compress().ok()?;
    Some(gray)
}

pub fn grayscale(doc: &mut Document) -> Result<usize> {
    let mut changed = 0;
    for page in page_ids(doc) {
        let Some(gray) = page_content(doc, page).and_then(|bytes| gray_content(&bytes)) else {
            continue;
        };
        let mut stream = Stream::new(dictionary! {}, gray);
        drop(stream.compress());
        let contents = doc.add_object(stream);
        doc.get_dictionary_mut(page)?.set("Contents", contents);
        changed += 1;
    }
    for object in doc.objects.values_mut() {
        if let Object::Stream(stream) = object
            && has_subtype(stream, b"Form")
            && let Some(gray) = plain_content(stream).and_then(|bytes| gray_content(&bytes))
        {
            stream.set_plain_content(gray);
            drop(stream.compress());
            changed += 1;
        }
    }
    let images: Vec<(ObjectId, Stream)> = doc
        .objects
        .iter()
        .filter_map(|(id, object)| match object {
            Object::Stream(stream) if has_subtype(stream, b"Image") => {
                gray_image(doc, stream).map(|gray| (*id, gray))
            }
            _ => None,
        })
        .collect();
    changed += images.len();
    for (id, gray) in images {
        doc.objects.insert(id, Object::Stream(gray));
    }
    for object in doc.objects.values_mut() {
        let Object::Dictionary(dict) = object else {
            continue;
        };
        if !dict.has(b"Rect") {
            continue;
        }
        for key in [&b"C"[..], b"IC"] {
            if let Some(gray) = dict.get(key).ok().and_then(gray_array) {
                dict.set(key.to_vec(), gray);
            }
        }
        if let Ok(Object::Dictionary(look)) = dict.get_mut(b"MK") {
            for key in [&b"BG"[..], b"BC"] {
                if let Some(gray) = look.get(key).ok().and_then(gray_array) {
                    look.set(key.to_vec(), gray);
                }
            }
        }
    }
    Ok(changed)
}

pub fn tool(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let changed = grayscale(&mut doc)?;
    let path = pdf_target(args, &input, "grayscale");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        serde_json::json!({ "pages": page_ids(&doc).len(), "streams_converted": changed }),
    ))
}

#[cfg(test)]
mod tests {
    use super::{gray_content, luma};

    #[test]
    fn colors_become_their_luminance() {
        let out =
            gray_content(b"1 0 0 rg 0 0 1 RG 0 0 0 1 k 0.5 0.5 0.5 sc /P0 scn 0.2 g").unwrap();
        let text = String::from_utf8(out).unwrap();
        let ops: Vec<&str> = text.lines().collect();
        assert_eq!(ops[0], "0.299 g");
        assert_eq!(ops[1], "0.114 G");
        assert_eq!(ops[2], "0.0 g");
        assert_eq!(ops[3], "0.5 g");
        assert_eq!(ops[4], "/P0 scn");
        assert_eq!(ops[5], "0.2 g");
        assert_eq!(luma(1.0, 1.0, 1.0), 1.0);
        assert!(gray_content(b"0.3 g 0 0 m 10 10 l S").is_none());
    }
}
