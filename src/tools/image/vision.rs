use std::path::{Path, PathBuf};

use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, Rgba, RgbaImage};
use serde_json::{Value, json};

use super::animation::{self, Animation};
use super::common::{
    Encoding, Format, OUT_HELP, color_arg, detect, flatten, inputs_of, load, over, parallel,
    pick_format, save, summary,
};
use crate::output::{self, Output};
use crate::progress::Tracker;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, out, short};
use crate::{aliases, examples, params};

#[cfg(target_os = "macos")]
use super::apple_vision as backend;

pub const MAX_SIDE: u32 = 6000;

pub const LANGUAGES: &[&str] = &[
    "auto", "en-US", "es-ES", "fr-FR", "de-DE", "it-IT", "pt-BR", "nl-NL", "zh-Hans", "zh-Hant",
    "ja-JP", "ko-KR", "ru-RU", "uk-UA", "ar-SA", "th-TH", "vi-VT",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn from_bottom_left(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y: 1.0 - y - height,
            width,
            height,
        }
    }

    fn mid_y(self) -> f64 {
        self.y + self.height / 2.0
    }

    fn bottom(self) -> f64 {
        self.y + self.height
    }

    fn clamped(self) -> Self {
        let x0 = self.x.clamp(0.0, 1.0);
        let y0 = self.y.clamp(0.0, 1.0);
        let x1 = (self.x + self.width).clamp(0.0, 1.0);
        let y1 = (self.y + self.height).clamp(0.0, 1.0);
        Self {
            x: x0,
            y: y0,
            width: (x1 - x0).max(0.0),
            height: (y1 - y0).max(0.0),
        }
    }

    fn grown(self, margin: f64) -> Self {
        Self {
            x: self.x - self.width * margin,
            y: self.y - self.height * margin,
            width: self.width * margin.mul_add(2.0, 1.0),
            height: self.height * margin.mul_add(2.0, 1.0),
        }
        .clamped()
    }

    fn json(self) -> Value {
        let rect = self.clamped();
        json!({
            "x": round(rect.x),
            "y": round(rect.y),
            "width": round(rect.width),
            "height": round(rect.height),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub rect: Rect,
    pub confidence: f32,
}

fn round(value: f64) -> f64 {
    (value * 1_000_000.0).round() / 1_000_000.0
}

#[cfg(not(target_os = "macos"))]
mod backend {
    use anyhow::Result;
    use image::{GrayImage, RgbaImage};

    use super::{Line, Rect};

    pub fn require(feature: &str) -> Result<()> {
        Err(super::unavailable(feature))
    }

    pub fn recognize_text(_: &RgbaImage, _: Option<&str>, _: bool) -> Result<Vec<Line>> {
        Err(super::unavailable("Text recognition"))
    }

    pub fn faces(_: &RgbaImage) -> Result<Vec<Rect>> {
        Err(super::unavailable("Face detection"))
    }

    pub fn text_regions(_: &RgbaImage) -> Result<Vec<Rect>> {
        Err(super::unavailable("Text detection"))
    }

    pub fn subject_mask(_: &RgbaImage) -> Result<Option<GrayImage>> {
        Err(super::unavailable("Subject detection"))
    }
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn unavailable(feature: &str) -> anyhow::Error {
    crate::spec::unsupported(format!(
        "{feature} uses Apple's on-device Vision framework, which is only available on macOS"
    ))
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-to-text",
            Category::Image,
            "Recognize the text in an image (OCR) on device with Apple's Vision framework, laid out in reading order with a box and confidence for every line (macOS only)",
            params![
                super::INPUT,
                choice("language", "Language to recognize; auto detects it", LANGUAGES).default("auto"),
                choice("accuracy", "accurate is slower and corrects words with a language model; fast is quicker and reads characters as they are", &["accurate", "fast"]).default("accurate"),
            ],
            image_to_text,
        )
        .macos()
        .examples(examples![
            example("Read the text in a screenshot", r##"{"input":"{image}"}"##).expect("lines"),
            example("Fast recognition of English text", r##"{"input":"{scan}","language":"en-US","accuracy":"fast"}"##).expect("width"),
        ])
        .aliases(aliases![
            alias("ocr", "Recognize the text in an image (OCR)"),
            alias("image-ocr", "Extract the text from a photo, scan or screenshot"),
            alias("extract-text-from-image", "Copy the text out of an image"),
        ]),
        Tool::new(
            "detect-faces",
            Category::Image,
            "Find the faces in an image, and optionally its text areas, on device with Apple's Vision framework; boxes are fractions of the image with the origin at the top left (macOS only)",
            params![
                super::INPUT,
                flag("text", "Also find text areas such as signs, documents and license plates"),
            ],
            detect_faces,
        )
        .macos()
        .examples(examples![
            example("Find faces", r##"{"input":"{photo}"}"##).expect("faces"),
            example("Find faces and text", r##"{"input":"{image}","text":true}"##).expect("text"),
        ])
        .aliases(aliases![alias("face-detection", "Locate the faces in a photo")]),
        Tool::new(
            "blur-faces",
            Category::Image,
            "Hide faces, and optionally text and license plates, by blurring, pixelating or covering them, found on device with Apple's Vision framework; animations stay animated and images with nothing to hide are copied unchanged (macOS only)",
            params![
                super::INPUTS,
                choice("style", "How to hide each area", &["blur", "pixelate", "box"]).default("blur"),
                float("strength", "How strongly to blur or pixelate, in percent", 1.0, 100.0).default("70"),
                float("margin", "Grow each face box by this share of its size on every side, in percent, so hair and edges are covered", 0.0, 60.0).default("20"),
                flag("text", "Also hide text and license plates"),
                short("color", "Fill color for style=box").len(1, 32).default("black"),
                out(OUT_HELP),
            ],
            blur_faces,
        )
        .macos()
        .examples(examples![
            example("Blur the faces in a photo", r##"{"input":["{photo}"],"output":"{out}/blurred.jpg"}"##).expect("faces"),
            example("Pixelate faces and text", r##"{"input":["{image}"],"style":"pixelate","text":true,"output":"{out}/hidden.png"}"##).expect("text"),
        ])
        .writes()
        .aliases(aliases![
            alias("anonymize-faces", "Blur every face in photos before sharing them"),
            alias("pixelate-faces", "Pixelate the faces in photos").preset(&[("style", "pixelate")]),
        ]),
    ]
}

pub fn require(feature: &str) -> Result<()> {
    backend::require(feature)
}

pub fn analysis_image(image: &RgbaImage) -> Option<RgbaImage> {
    let (width, height) = image.dimensions();
    if width <= 2 || height <= 2 {
        return None;
    }
    let flat = flatten(image, Rgba([255, 255, 255, 255]));
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return Some(flat);
    }
    let scale = f64::from(MAX_SIDE) / f64::from(longest);
    let w = ((f64::from(width) * scale).round() as u32).clamp(1, MAX_SIDE);
    let h = ((f64::from(height) * scale).round() as u32).clamp(1, MAX_SIDE);
    Some(imageops::resize(&flat, w, h, FilterType::Triangle))
}

pub fn subject_mask(image: &RgbaImage) -> Result<Option<GrayImage>> {
    let Some(analysis) = analysis_image(image) else {
        return Ok(None);
    };
    let Some(mask) = backend::subject_mask(&analysis)? else {
        return Ok(None);
    };
    if mask.pixels().all(|pixel| pixel.0[0] == 0) {
        return Ok(None);
    }
    let (width, height) = image.dimensions();
    if mask.dimensions() == (width, height) {
        return Ok(Some(mask));
    }
    Ok(Some(imageops::resize(
        &mask,
        width,
        height,
        FilterType::Triangle,
    )))
}

fn above(a: &Line, b: &Line) -> bool {
    let (ra, rb) = (a.rect, b.rect);
    if (ra.mid_y() - rb.mid_y()).abs() > ra.height.min(rb.height) * 0.5 {
        ra.mid_y() < rb.mid_y()
    } else {
        ra.x < rb.x
    }
}

pub fn reading_order(mut lines: Vec<Line>) -> Vec<Line> {
    for index in 1..lines.len() {
        let mut at = index;
        while at > 0 && above(&lines[at], &lines[at - 1]) {
            lines.swap(at, at - 1);
            at -= 1;
        }
    }
    lines
}

pub fn layout(ordered: &[Line]) -> String {
    let mut output: Vec<String> = Vec::new();
    let mut previous: Option<&Line> = None;
    for line in ordered {
        match (previous, output.last_mut()) {
            (Some(last), Some(current))
                if (last.rect.mid_y() - line.rect.mid_y()).abs()
                    <= last.rect.height.min(line.rect.height) * 0.5 =>
            {
                current.push_str("  ");
                current.push_str(&line.text);
            }
            _ => {
                if let Some(last) = previous {
                    if line.rect.y - last.rect.bottom() > last.rect.height * 1.2 {
                        output.push(String::new());
                    }
                }
                output.push(line.text.clone());
            }
        }
        previous = Some(line);
    }
    output.join("\n")
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn image_to_text(args: &Args) -> Result<Output> {
    require("Text recognition")?;
    let input = args.path("input")?;
    let language = args.str("language")?;
    let accurate = args.str("accuracy")? == "accurate";
    let image = load(&input)?.to_rgba8();
    let (width, height) = image.dimensions();
    let lines = match analysis_image(&image) {
        Some(analysis) => backend::recognize_text(
            &analysis,
            (language != "auto").then_some(language),
            accurate,
        )?,
        None => Vec::new(),
    };
    let ordered = reading_order(lines);
    let text = layout(&ordered);
    let entries: Vec<Value> = ordered
        .iter()
        .map(|line| {
            let mut entry = line.rect.json();
            if let Some(object) = entry.as_object_mut() {
                drop(object.insert("text".to_owned(), json!(line.text)));
                drop(object.insert(
                    "confidence".to_owned(),
                    json!(round(f64::from(line.confidence))),
                ));
            }
            entry
        })
        .collect();
    Ok(Output::with(
        text,
        json!({ "width": width, "height": height, "lines": entries }),
    ))
}

fn detect_faces(args: &Args) -> Result<Output> {
    require("Face detection")?;
    let input = args.path("input")?;
    let with_text = args.bool("text");
    let image = load(&input)?.to_rgba8();
    let (width, height) = image.dimensions();
    let (faces, texts) = match analysis_image(&image) {
        Some(analysis) => {
            let faces = backend::faces(&analysis)?;
            let texts = if with_text {
                backend::text_regions(&analysis)?
            } else {
                Vec::new()
            };
            (faces, texts)
        }
        None => (Vec::new(), Vec::new()),
    };
    let mut text = format!("Found {}", plural(faces.len(), "face", "faces"));
    if with_text {
        text.push_str(&format!(
            " and {}",
            plural(texts.len(), "text area", "text areas")
        ));
    }
    text.push_str(&format!(" in {}", input.display()));
    Ok(Output::with(
        text,
        json!({
            "width": width,
            "height": height,
            "faces": faces.iter().map(|rect| rect.json()).collect::<Vec<_>>(),
            "text": texts.iter().map(|rect| rect.json()).collect::<Vec<_>>(),
        }),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Blur,
    Pixelate,
    Fill(Rgba<u8>),
}

#[derive(Debug, Clone, Copy)]
pub struct Redaction {
    pub style: Style,
    pub strength: f64,
}

#[derive(Debug, Default)]
struct Found {
    rects: Vec<Rect>,
    faces: usize,
    texts: usize,
}

fn regions(image: &RgbaImage, margin: f64, with_text: bool) -> Result<Found> {
    let Some(analysis) = analysis_image(image) else {
        return Ok(Found::default());
    };
    let faces = backend::faces(&analysis)?;
    let mut rects: Vec<Rect> = faces.iter().map(|rect| rect.grown(margin)).collect();
    let mut texts = 0;
    if with_text {
        let found = backend::text_regions(&analysis)?;
        texts = found.len();
        rects.extend(found.iter().map(|rect| rect.grown(0.15)));
    }
    Ok(Found {
        rects,
        faces: faces.len(),
        texts,
    })
}

fn pixel_area(rect: Rect, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let rect = rect.clamped();
    let x0 = (rect.x * f64::from(width)).floor().max(0.0) as u32;
    let y0 = (rect.y * f64::from(height)).floor().max(0.0) as u32;
    let x1 = (((rect.x + rect.width) * f64::from(width)).ceil() as u32).min(width);
    let y1 = (((rect.y + rect.height) * f64::from(height)).ceil() as u32).min(height);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

fn average(image: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> Rgba<u8> {
    let mut sums = [0u64; 4];
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let pixel = image.get_pixel(x, y);
            for (sum, value) in sums.iter_mut().zip(pixel.0) {
                *sum += u64::from(value);
            }
            count += 1;
        }
    }
    let count = count.max(1);
    Rgba(sums.map(|sum| ((sum + count / 2) / count) as u8))
}

pub fn redact(image: &mut RgbaImage, rect: Rect, redaction: Redaction) {
    let (width, height) = image.dimensions();
    let Some((x, y, w, h)) = pixel_area(rect, width, height) else {
        return;
    };
    let strength = redaction.strength.clamp(0.0, 1.0);
    let short = f64::from(w.min(h));
    match redaction.style {
        Style::Fill(color) => {
            for py in y..y + h {
                for px in x..x + w {
                    let pixel = image.get_pixel_mut(px, py);
                    *pixel = over(*pixel, color);
                }
            }
        }
        Style::Pixelate => {
            let block = (short * 0.2f64.mul_add(strength, 0.06)).max(4.0);
            let bottom = f64::from(y + h);
            let left = f64::from(x);
            let columns = (f64::from(w) / block).ceil() as u32;
            let rows = (f64::from(h) / block).ceil() as u32;
            let source = image.clone();
            for row in 0..rows {
                let cell_y1 = (bottom - f64::from(row) * block)
                    .round()
                    .clamp(0.0, f64::from(height)) as u32;
                let cell_y0 = (bottom - f64::from(row + 1) * block)
                    .round()
                    .clamp(0.0, f64::from(height)) as u32;
                for column in 0..columns {
                    let cell_x0 = (left + f64::from(column) * block)
                        .round()
                        .clamp(0.0, f64::from(width)) as u32;
                    let cell_x1 = (left + f64::from(column + 1) * block)
                        .round()
                        .clamp(0.0, f64::from(width)) as u32;
                    if cell_x1 <= cell_x0 || cell_y1 <= cell_y0 {
                        continue;
                    }
                    let color = average(&source, cell_x0, cell_y0, cell_x1, cell_y1);
                    for py in cell_y0.max(y)..cell_y1.min(y + h) {
                        for px in cell_x0.max(x)..cell_x1.min(x + w) {
                            image.put_pixel(px, py, color);
                        }
                    }
                }
            }
        }
        Style::Blur => {
            let radius = (short * 0.25f64.mul_add(strength, 0.08)).max(4.0);
            let region = imageops::crop_imm(image, x, y, w, h).to_image();
            let blurred = imageops::fast_blur(&region, radius as f32);
            imageops::replace(image, &blurred, i64::from(x), i64::from(y));
        }
    }
}

struct Hidden {
    image: RgbaImage,
    faces: usize,
    texts: usize,
}

fn hide(image: RgbaImage, margin: f64, with_text: bool, redaction: Redaction) -> Result<Hidden> {
    let found = regions(&image, margin, with_text)?;
    let mut image = image;
    for rect in &found.rects {
        redact(&mut image, *rect, redaction);
    }
    Ok(Hidden {
        image,
        faces: found.faces,
        texts: found.texts,
    })
}

struct Blurred {
    width: u32,
    height: u32,
    format: Format,
    frames: usize,
    faces: usize,
    texts: usize,
    warning: Option<String>,
}

fn copy_unchanged(input: &Path, target: &Path, detected: Format, format: Format) -> Result<()> {
    if detected == format {
        let bytes = std::fs::read(input)
            .map_err(|error| anyhow::anyhow!("failed to read {}: {error}", input.display()))?;
        return output::write(target, &bytes);
    }
    if let Some(animation) = animation::read(input, detected)? {
        if animation::animates(format) {
            return output::write(target, &animation::encode(animation, format)?);
        }
    }
    save(&load(input)?, target, format, Encoding::default())
}

fn blur_one(
    input: &Path,
    target: &Path,
    detected: Format,
    format: Format,
    margin: f64,
    with_text: bool,
    redaction: Redaction,
) -> Result<Blurred> {
    if animation::animates(format) {
        if let Some(source) = animation::read(input, detected)? {
            let tracker = Tracker::new(source.frames.len() as u64, "frames");
            let mut frames = Vec::with_capacity(source.frames.len());
            let (mut faces, mut texts) = (0, 0);
            for (image, delay) in source.frames {
                let hidden = hide(image, margin, with_text, redaction)?;
                faces = faces.max(hidden.faces);
                texts = texts.max(hidden.texts);
                frames.push((hidden.image, delay));
                tracker.advance(1)?;
            }
            let count = frames.len();
            let (width, height) = frames
                .first()
                .map(|(image, _)| image.dimensions())
                .unwrap_or_default();
            if faces + texts == 0 {
                copy_unchanged(input, target, detected, format)?;
            } else {
                let bytes = animation::encode(
                    Animation {
                        frames,
                        repeat: source.repeat,
                    },
                    format,
                )?;
                output::write(target, &bytes)?;
            }
            return Ok(Blurred {
                width,
                height,
                format,
                frames: count,
                faces,
                texts,
                warning: None,
            });
        }
    }
    let warning = animation::first_frame_warning(input, detected, format)?;
    let hidden = hide(load(input)?.to_rgba8(), margin, with_text, redaction)?;
    let (width, height) = hidden.image.dimensions();
    if hidden.faces + hidden.texts == 0 && warning.is_none() {
        copy_unchanged(input, target, detected, format)?;
    } else {
        save(
            &DynamicImage::ImageRgba8(hidden.image),
            target,
            format,
            Encoding::default(),
        )?;
    }
    Ok(Blurred {
        width,
        height,
        format,
        frames: 1,
        faces: hidden.faces,
        texts: hidden.texts,
        warning,
    })
}

fn output_format(args: &Args, input: &Path, detected: Format, single: bool) -> Result<Format> {
    if single {
        if let Some(format) = super::common::requested_format(args)? {
            return Ok(format);
        }
    }
    if detected == Format::Webp && animation::frame_count(input, detected)? > 1 {
        return Ok(Format::Png);
    }
    Ok(if single {
        pick_format(args, detected, false)?
    } else {
        detected.output_for(false)
    })
}

fn blur_faces(args: &Args) -> Result<Output> {
    require("Face detection")?;
    let style = match args.str("style")? {
        "pixelate" => Style::Pixelate,
        "box" => Style::Fill(color_arg(args, "color", "black")?),
        _ => Style::Blur,
    };
    let redaction = Redaction {
        style,
        strength: args.f64("strength")? / 100.0,
    };
    let margin = args.f64("margin")? / 100.0;
    let with_text = args.bool("text");
    let inputs = inputs_of(args);
    let single = inputs.len() == 1;
    let mut detected = Vec::with_capacity(inputs.len());
    let mut formats = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let found = detect(input)?;
        formats.push(output_format(args, input, found, single)?);
        detected.push(found);
    }
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    let targets = output::targets(args, &inputs, "blurred", &ext_of)?;
    let jobs: Vec<(&PathBuf, &PathBuf, Format, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(detected.iter().copied().zip(formats.iter().copied()))
        .map(|((input, target), (found, format))| (input, target, found, format))
        .collect();
    let results = parallel(&jobs, |(input, target, found, format)| {
        blur_one(input, target, *found, *format, margin, with_text, redaction)
    })?;
    let sizes: Vec<(u32, u32, Format)> = results
        .iter()
        .map(|result| (result.width, result.height, result.format))
        .collect();
    let mut extra = summary(&sizes);
    if let Some(object) = extra.as_object_mut() {
        let pick = |values: Vec<usize>| match values.as_slice() {
            [single] => json!(single),
            many => json!(many),
        };
        drop(object.insert(
            "faces".to_owned(),
            pick(results.iter().map(|result| result.faces).collect()),
        ));
        drop(object.insert(
            "text".to_owned(),
            pick(results.iter().map(|result| result.texts).collect()),
        ));
        if results.iter().any(|result| result.frames > 1) {
            drop(object.insert(
                "frames".to_owned(),
                pick(results.iter().map(|result| result.frames).collect()),
            ));
        }
    }
    let warnings = results
        .into_iter()
        .filter_map(|result| result.warning)
        .collect();
    animation::attach(&mut extra, warnings);
    Ok(Output::written(&targets, extra))
}
