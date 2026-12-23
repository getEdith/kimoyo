use anyhow::{Context, Result};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::Rect;
use image::{DynamicImage, GrayImage};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use serde_json::json;

use super::common::{
    get_dict, name_of, open_bytes, page_ids, password, pdf_target, save, unsupported,
};
use super::draw::{Geometry, apply, fmt, rect_object, rect_of};
use super::font::{Face3, Font};
use super::locate::{LaidWord, page_text, union};
use super::ops::{annots, set_annots};
use super::render::{Renderer, encode, open_pdf_bytes};
use crate::output::Output;
use crate::spec::Args;

const ASCENT: f64 = 0.9;
const DESCENT: f64 = 0.24;

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub text: String,
    pub start: [f64; 2],
    pub length: f64,
    pub size: f64,
    pub angle: i32,
}

impl Layer {
    fn over(words: &[&LaidWord], angle: i32) -> Self {
        let (sin, cos) = f64::from(angle).to_radians().sin_cos();
        let mut from = f64::INFINITY;
        let mut to = f64::NEG_INFINITY;
        let mut baseline = f64::NEG_INFINITY;
        let mut size = 0.0_f64;
        for word in words {
            let height = (ASCENT + DESCENT) * word.size;
            size = size.max(word.size);
            for [x, y, w, h] in &word.chars {
                let (middle_x, middle_y) = (x + w / 2.0, y + h / 2.0);
                let along = middle_x * cos + middle_y * sin;
                let across = middle_y * cos - middle_x * sin;
                let advance = if cos.abs() >= sin.abs() {
                    (w - height * sin.abs()) / cos.abs()
                } else {
                    (h - height * cos.abs()) / sin.abs()
                };
                let half = advance.max(0.0) / 2.0;
                from = from.min(along - half);
                to = to.max(along + half);
                baseline = baseline.max(across + (ASCENT - DESCENT) / 2.0 * word.size);
            }
        }
        Self {
            text: words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            start: [from * cos - baseline * sin, from * sin + baseline * cos],
            length: to - from,
            size,
            angle,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub dpi: f64,
    pub quality: u8,
    pub gray: bool,
}

pub fn own_text(page: &Page<'_>) -> Vec<Layer> {
    page_text(page, false)
        .layout()
        .iter()
        .map(|line| Layer::over(&line.words.iter().collect::<Vec<_>>(), line.angle))
        .collect()
}

pub fn text_outside(page: &Page<'_>, holes: &[Rect]) -> Vec<Layer> {
    let mut layers = Vec::new();
    for line in page_text(page, false).layout() {
        let touches = |word: &LaidWord| {
            let [mut x, mut y, mut w, mut h] = union(&word.chars);
            match line.angle {
                0 | 180 => (y, h) = (y + h * 0.15, h * 0.7),
                90 | 270 => (x, w) = (x + w * 0.15, w * 0.7),
                _ => {}
            }
            let word = Rect::new(x, y, x + w, y + h);
            holes.iter().any(|hole| hole.overlaps(word))
        };
        let words: Vec<&LaidWord> = line.words.iter().collect();
        for run in words.split(|word| touches(word)) {
            if !run.is_empty() {
                layers.push(Layer::over(run, line.angle));
            }
        }
    }
    layers
}

pub fn invisible_text(font: &mut Font, layers: &[Layer], page_height: f64) -> String {
    let mut ops = String::new();
    for layer in layers {
        if layer.text.trim().is_empty() || layer.length <= 0.0 || layer.size <= 0.0 {
            continue;
        }
        let natural = f64::from(font.width(&layer.text, layer.size as f32));
        let stretch = if natural > 0.0 {
            (layer.length / natural * 100.0).clamp(10.0, 1000.0)
        } else {
            100.0
        };
        let (sin, cos) = f64::from(layer.angle).to_radians().sin_cos();
        let hex = font.encode(&layer.text);
        ops.push_str(&format!(
            "BT 3 Tr /KimoyoText {} Tf {} Tz {} {} {} {} {} {} Tm {hex} Tj ET\n",
            fmt(layer.size),
            fmt(stretch),
            fmt(cos),
            fmt(-sin),
            fmt(sin),
            fmt(cos),
            fmt(layer.start[0]),
            fmt(page_height - layer.start[1])
        ));
    }
    ops
}

fn picture(image: &image::RgbaImage, look: Look) -> Result<Vec<u8>> {
    if !look.gray {
        return encode(image, "jpg", look.quality);
    }
    let luma: GrayImage = DynamicImage::ImageRgba8(image.clone()).to_luma8();
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, look.quality);
    DynamicImage::ImageLuma8(luma)
        .write_with_encoder(encoder)
        .context("failed to encode the page picture")?;
    Ok(bytes)
}

fn keep_links(doc: &mut Document, page: ObjectId, matrix: [f64; 6]) -> Result<()> {
    let mut kept = Vec::new();
    for item in annots(doc, page) {
        let Some(mut link) = get_dict(doc, &item).cloned() else {
            continue;
        };
        let rect = link.get(b"Rect").ok().and_then(|rect| rect_of(doc, rect));
        let is_link = link.get(b"Subtype").ok().and_then(name_of).as_deref() == Some("Link");
        let (true, Some(rect)) = (is_link, rect) else {
            continue;
        };
        let (ax, ay) = apply(matrix, rect[0], rect[1]);
        let (bx, by) = apply(matrix, rect[2], rect[3]);
        link.set(
            "Rect",
            rect_object([ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]),
        );
        if let Ok(id) = item.as_reference() {
            doc.objects.insert(id, Object::Dictionary(link));
            kept.push(item);
        } else {
            kept.push(Object::Dictionary(link));
        }
    }
    set_annots(doc, page, kept)
}

pub fn rasterize(
    doc: &mut Document,
    pdf: &Pdf,
    mask: &[bool],
    look: Look,
    layers: &mut dyn FnMut(usize, &Page<'_>) -> Result<Vec<Layer>>,
    step: &mut dyn FnMut() -> Result<()>,
) -> Result<usize> {
    let ids = page_ids(doc);
    let pages = pdf.pages();
    let renderer = Renderer::new();
    let mut font = Font::new(doc, Face3::Regular)?;
    let mut done = 0;
    for (index, (id, page)) in ids.iter().zip(pages.iter()).enumerate() {
        if !mask.get(index).copied().unwrap_or(false) {
            continue;
        }
        let geometry = Geometry::of(doc, *id);
        let (width, height) = (geometry.width, geometry.height);
        let rendered = renderer.page(page, look.dpi / 72.0)?;
        let bytes = picture(&rendered, look)?;
        let image = doc.add_object(
            Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => i64::from(rendered.width()),
                    "Height" => i64::from(rendered.height()),
                    "ColorSpace" => if look.gray { "DeviceGray" } else { "DeviceRGB" },
                    "BitsPerComponent" => 8,
                    "Filter" => "DCTDecode",
                },
                bytes,
            )
            .with_compression(false),
        );
        let text = invisible_text(&mut font, &layers(index, page)?, height);
        let content = format!(
            "q {} 0 0 {} 0 0 cm /KimoyoPage Do Q\n{text}",
            fmt(width),
            fmt(height)
        );
        let contents = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        keep_links(doc, *id, geometry.to_visual())?;
        let resources = dictionary! {
            "XObject" => dictionary! { "KimoyoPage" => image },
            "Font" => dictionary! { "KimoyoText" => font.id },
        };
        let dict: &mut Dictionary = doc
            .get_dictionary_mut(*id)
            .context("page object is not a dictionary")?;
        dict.set("Contents", contents);
        dict.set("Resources", Object::Dictionary(resources));
        dict.set("MediaBox", rect_object([0.0, 0.0, width, height]));
        for key in [
            &b"CropBox"[..],
            b"TrimBox",
            b"BleedBox",
            b"ArtBox",
            b"Group",
        ] {
            drop(dict.remove(key));
        }
        dict.set("Rotate", Object::Integer(0));
        done += 1;
        step()?;
    }
    font.embed(doc)?;
    Ok(done)
}

fn blank_pages(pdf: &Pdf) -> Document {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    let sizes = pdf.pages().iter().map(Page::render_dimensions);
    for (width, height) in sizes {
        let id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => rect_object([0.0, 0.0, f64::from(width), f64::from(height)]),
        });
        kids.push(Object::Reference(id));
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc
}

pub fn repair(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let path = pdf_target(args, &input, "repaired");
    let label = input.display().to_string();
    let bytes = std::fs::read(&input).with_context(|| format!("failed to read {label}"))?;
    if let Ok(mut doc) = open_bytes(&bytes, password(args), &label) {
        let pages = page_ids(&doc).len();
        save(&mut doc, &path)?;
        return Ok(Output::written(
            &[path],
            json!({ "pages": pages, "method": "rebuilt", "pages_as_pictures": 0 }),
        ));
    }
    let pdf = open_pdf_bytes(bytes, password(args), &label)?;
    let mut doc = blank_pages(&pdf);
    let mask = vec![true; pdf.pages().len()];
    if mask.is_empty() {
        return Err(unsupported(format!("{label} has no pages left to recover")));
    }
    let look = Look {
        dpi: 200.0,
        quality: 85,
        gray: false,
    };
    let tracker = crate::progress::Tracker::new(mask.len() as u64, "pages");
    let done = rasterize(
        &mut doc,
        &pdf,
        &mask,
        look,
        &mut |_, page| Ok(own_text(page)),
        &mut || tracker.advance(1),
    )?;
    save(&mut doc, &path)?;
    let mut out = Output::written(
        &[path],
        json!({ "pages": done, "method": "pictures", "pages_as_pictures": done }),
    );
    out.text.push_str(
        "\nThe file structure was too damaged to rebuild, so each page was saved as a picture with its text kept searchable",
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use lopdf::Document;

    use super::{Layer, invisible_text};
    use crate::tools::pdf::font::{Face3, Font};
    use crate::tools::pdf::locate::{LaidWord, union};

    #[test]
    fn invisible_text_stretches_each_line_over_its_box() {
        let mut doc = Document::with_version("1.7");
        let mut font = Font::new(&mut doc, Face3::Regular).unwrap();
        let layers = [
            Layer {
                text: "Hello world".to_owned(),
                start: [72.0, 118.0],
                length: 200.0,
                size: 20.0,
                angle: 0,
            },
            Layer {
                text: "Sideways".to_owned(),
                start: [300.0, 100.0],
                length: 80.0,
                size: 20.0,
                angle: 90,
            },
            Layer {
                text: " ".to_owned(),
                start: [0.0, 10.0],
                length: 10.0,
                size: 10.0,
                angle: 0,
            },
        ];
        let ops = invisible_text(&mut font, &layers, 792.0);
        assert_eq!(ops.lines().count(), 2);
        assert!(ops.starts_with("BT 3 Tr /KimoyoText 20 Tf "), "{ops}");
        assert!(ops.contains(" 1 0 0 1 72 674 Tm "), "{ops}");
        assert!(ops.contains(" 0 -1 1 0 300 692 Tm "), "{ops}");
    }

    #[test]
    fn layers_follow_the_line_at_any_angle() {
        for angle in [0, 30, 90, 180, 200, 270] {
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            let chars = (0..4)
                .map(|index| {
                    let from = f64::from(index) * 9.0;
                    let corners = [
                        (from, -18.0),
                        (from + 9.0, -18.0),
                        (from, 4.8),
                        (from + 9.0, 4.8),
                    ]
                    .map(|(x, y)| {
                        [
                            300.0 + x * cos - y * sin,
                            400.0 + x * sin + y * cos,
                            0.0,
                            0.0,
                        ]
                    });
                    union(&corners)
                })
                .collect();
            let word = LaidWord {
                text: "word".to_owned(),
                chars,
                size: 20.0,
                font: None,
            };
            let layer = Layer::over(&[&word], angle);
            assert!((layer.start[0] - 300.0).abs() < 1e-6, "{angle}: {layer:?}");
            assert!((layer.start[1] - 400.0).abs() < 1e-6, "{angle}: {layer:?}");
            assert!((layer.length - 36.0).abs() < 1e-6, "{angle}: {layer:?}");
        }
    }
}
