use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use serde::Deserialize;
use serde_json::Value;

use super::annotation_raster::{
    self, Align, Anchor, Arrow, CaptionRasters, CaptionStyle, Gradient, Outline, PlainText, Raster,
    Shadow,
};
use super::common::invalid;
use super::linear::{
    Affine, Encoding, FrameTime, Layer, LinearCanvas, Region, linear_to_srgb, srgb_to_linear,
};
use super::transition_layer::{blur_kernel, blur_kernel_reaching};
use crate::tools::image::profile::Space;

const CACHED: usize = 8;
const BLUR_MAX: f64 = 1000.0;
const FONT_MAX: f64 = 2048.0;

fn fifty() -> f64 {
    50.0
}

fn eighty() -> f64 {
    80.0
}

fn thirty() -> f64 {
    30.0
}

fn twenty() -> f64 {
    20.0
}

fn sixteen() -> f64 {
    16.0
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    #[serde(default = "fifty")]
    x: f64,
    #[serde(default = "eighty")]
    y: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Extent {
    #[serde(default = "thirty")]
    width: f64,
    #[serde(default = "twenty")]
    height: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnnotationSpec {
    start: u64,
    end: u64,
    #[serde(default)]
    position: Option<Point>,
    #[serde(default)]
    size: Option<Extent>,
    #[serde(default)]
    text: Option<TextSpec>,
    #[serde(default)]
    blur: Option<BlurSpec>,
    #[serde(default)]
    image: Option<ImageSpec>,
    #[serde(default)]
    arrow: Option<ArrowSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextSpec {
    content: String,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    background: Option<String>,
    #[serde(default)]
    font_size: Option<f64>,
    #[serde(default)]
    highlight: bool,
    #[serde(default)]
    words: Vec<WordSpec>,
    #[serde(default)]
    style: Option<CaptionSpec>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct WordSpec {
    start: f64,
    end: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum BlurMode {
    #[default]
    Gaussian,
    Mosaic,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlurSpec {
    #[serde(default)]
    mode: BlurMode,
    #[serde(default = "sixteen")]
    amount: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageSpec {
    source: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArrowSpec {
    #[serde(default)]
    color: Option<String>,
}

fn canvas_width() -> f64 {
    2160.0
}

fn canvas_height() -> f64 {
    3840.0
}

fn arial() -> String {
    "Arial".to_owned()
}

fn bold_italic() -> String {
    "Bold Italic".to_owned()
}

fn caption_size() -> f64 {
    104.0
}

fn caption_advance() -> f64 {
    150.0
}

fn caption_x() -> f64 {
    1080.0
}

fn caption_y() -> f64 {
    2780.0
}

fn caption_width() -> f64 {
    2000.0
}

fn white() -> String {
    "#ffffff".to_owned()
}

fn black() -> String {
    "#000000".to_owned()
}

fn one() -> f64 {
    1.0
}

fn faint() -> String {
    "rgba(0, 0, 0, 0.274509803921569)".to_owned()
}

fn shadow_x() -> f64 {
    3.0
}

fn shadow_y() -> f64 {
    7.0
}

fn shadow_blur() -> f64 {
    9.0
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum AlignSpec {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum AnchorSpec {
    #[default]
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Metrics {
    #[default]
    Typographic,
    FontBounds,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CaptionSpec {
    #[serde(default = "canvas_width")]
    canvas_width: f64,
    #[serde(default = "canvas_height")]
    canvas_height: f64,
    #[serde(default = "arial")]
    font_family: String,
    #[serde(default = "bold_italic")]
    font_style: String,
    #[serde(default = "caption_size")]
    font_size: f64,
    #[serde(default = "caption_advance")]
    line_advance: f64,
    #[serde(default)]
    alignment: AlignSpec,
    #[serde(default)]
    anchor: AnchorSpec,
    #[serde(default)]
    metrics: Metrics,
    #[serde(default = "caption_x")]
    x: f64,
    #[serde(default = "caption_y")]
    y: f64,
    #[serde(default = "caption_width")]
    width: f64,
    #[serde(default = "white")]
    fill: String,
    #[serde(default)]
    outline: Option<OutlineSpec>,
    #[serde(default)]
    shadow: Option<ShadowSpec>,
    #[serde(default)]
    gradient: Option<GradientSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutlineSpec {
    #[serde(default = "one")]
    width: f64,
    #[serde(default = "faint")]
    color: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShadowSpec {
    #[serde(default = "shadow_x")]
    x: f64,
    #[serde(default = "shadow_y")]
    y: f64,
    #[serde(default = "shadow_blur")]
    blur: f64,
    #[serde(default)]
    stroke_width: f64,
    #[serde(default = "black")]
    color: String,
    #[serde(default)]
    stroke_color: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GradientSpec {
    start_y: f64,
    end_y: f64,
    stops: Vec<StopSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopSpec {
    location: f64,
    color: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Box2 {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Drawing {
    Text {
        content: String,
        color: [f64; 3],
        plate: Option<[f64; 3]>,
        font_size: f64,
        highlight: bool,
        words: Vec<(f64, f64)>,
    },
    Caption {
        content: String,
        style: Box<CaptionStyle>,
    },
    Gaussian(f64),
    Mosaic(f64),
    Image(PathBuf),
    Arrow([f64; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub start: u64,
    pub end: u64,
    position: (f64, f64),
    extent: (f64, f64),
    drawing: Drawing,
}

pub struct AnnotationLayer {
    size: (usize, usize),
    rate: (u32, u32),
    items: Vec<Item>,
    pictures: Space,
    cache: Mutex<Vec<(Key, Arc<Prepared>)>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    item: usize,
    word: Option<usize>,
}

enum Prepared {
    Texture(super::linear::Texture),
    Encoded(Raster),
}

fn color3(raw: &str, owner: &str) -> Result<[f64; 3]> {
    let color = crate::tools::image::parse_color(raw)
        .map_err(|_| invalid(format!("{owner}: {raw:?} is not a color")))?;
    Ok([0, 1, 2].map(|channel| f64::from(color[channel]) / 255.0))
}

fn color4(raw: &str, owner: &str) -> Result<[f64; 4]> {
    let color = csscolorparser::parse(raw)
        .map_err(|_| invalid(format!("{owner}: {raw:?} is not a color")))?;
    Ok([
        f64::from(color.r),
        f64::from(color.g),
        f64::from(color.b),
        f64::from(color.a),
    ])
}

fn finite(value: f64, low: f64, high: f64, what: &str) -> Result<f64> {
    if value.is_finite() && (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!("{what} must be from {low} to {high}")))
    }
}

fn caption_style(spec: &CaptionSpec, owner: &str) -> Result<CaptionStyle> {
    let owner = format!("{owner}: `text.style`");
    let canvas_width = finite(
        spec.canvas_width,
        2.0,
        16384.0,
        &format!("{owner}.canvas_width"),
    )?;
    let canvas_height = finite(
        spec.canvas_height,
        2.0,
        16384.0,
        &format!("{owner}.canvas_height"),
    )?;
    let font_size = finite(spec.font_size, 1.0, FONT_MAX, &format!("{owner}.font_size"))?;
    let line_advance = finite(
        spec.line_advance,
        1.0,
        4096.0,
        &format!("{owner}.line_advance"),
    )?;
    let width = finite(spec.width, 1.0, canvas_width, &format!("{owner}.width"))?;
    let x = finite(spec.x, 0.0, canvas_width, &format!("{owner}.x"))?;
    let y = finite(spec.y, 0.0, canvas_height, &format!("{owner}.y"))?;
    if spec.font_family.is_empty() || spec.font_family.len() > 200 {
        return Err(invalid(format!(
            "{owner}.font_family must be 1 to 200 bytes"
        )));
    }
    if spec.font_style.is_empty() || spec.font_style.len() > 200 {
        return Err(invalid(format!(
            "{owner}.font_style must be 1 to 200 bytes"
        )));
    }
    let outline = spec
        .outline
        .as_ref()
        .map(|outline| -> Result<Outline> {
            Ok(Outline {
                width: finite(outline.width, 0.0, 128.0, &format!("{owner}.outline.width"))?,
                color: color4(&outline.color, &format!("{owner}.outline.color"))?,
            })
        })
        .transpose()?;
    let shadow = spec
        .shadow
        .as_ref()
        .map(|shadow| -> Result<Shadow> {
            Ok(Shadow {
                x: finite(shadow.x, -2048.0, 2048.0, &format!("{owner}.shadow.x"))?,
                y: finite(shadow.y, -2048.0, 2048.0, &format!("{owner}.shadow.y"))?,
                blur: finite(shadow.blur, 0.0, 256.0, &format!("{owner}.shadow.blur"))?,
                stroke_width: finite(
                    shadow.stroke_width,
                    0.0,
                    128.0,
                    &format!("{owner}.shadow.stroke_width"),
                )?,
                color: color4(&shadow.color, &format!("{owner}.shadow.color"))?,
                stroke_color: shadow
                    .stroke_color
                    .as_deref()
                    .map(|color| color4(color, &format!("{owner}.shadow.stroke_color")))
                    .transpose()?,
            })
        })
        .transpose()?;
    let gradient = spec
        .gradient
        .as_ref()
        .map(|gradient| -> Result<Gradient> {
            let stops = gradient
                .stops
                .iter()
                .map(|stop| -> Result<(f64, [f64; 4])> {
                    Ok((
                        stop.location,
                        color4(&stop.color, &format!("{owner}.gradient.stops"))?,
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            let increasing = stops.windows(2).all(|pair| pair[0].0 < pair[1].0);
            if !(gradient.start_y.is_finite()
                && gradient.end_y.is_finite()
                && gradient.start_y >= 0.0
                && gradient.end_y <= canvas_height
                && gradient.start_y < gradient.end_y
                && (2..=16).contains(&stops.len())
                && stops.first().is_some_and(|stop| stop.0 == 0.0)
                && stops.last().is_some_and(|stop| stop.0 == 1.0)
                && increasing)
            {
                return Err(invalid(format!(
                    "{owner}.gradient must fit the reference canvas, with 2 to 16 strictly increasing stops from 0 to 1"
                )));
            }
            Ok(Gradient {
                start_y: gradient.start_y,
                end_y: gradient.end_y,
                stops,
            })
        })
        .transpose()?;
    Ok(CaptionStyle {
        canvas: (canvas_width, canvas_height),
        font_family: spec.font_family.clone(),
        font_style: spec.font_style.clone(),
        font_size,
        line_advance,
        alignment: match spec.alignment {
            AlignSpec::Left => Align::Left,
            AlignSpec::Center => Align::Center,
            AlignSpec::Right => Align::Right,
        },
        anchor: match spec.anchor {
            AnchorSpec::Top => Anchor::Top,
            AnchorSpec::Center => Anchor::Center,
            AnchorSpec::Bottom => Anchor::Bottom,
        },
        font_bounds: spec.metrics == Metrics::FontBounds,
        x,
        y,
        width,
        fill: color4(&spec.fill, &format!("{owner}.fill"))?,
        outline,
        shadow,
        gradient,
    })
}

fn text_drawing(spec: &TextSpec, owner: &str) -> Result<Drawing> {
    if spec.content.chars().count() > 10_000 {
        return Err(invalid(format!(
            "{owner}: `text.content` must be at most 10000 characters"
        )));
    }
    if let Some(style) = &spec.style {
        if spec.color.is_some()
            || spec.background.is_some()
            || spec.font_size.is_some()
            || spec.highlight
            || !spec.words.is_empty()
        {
            return Err(invalid(format!(
                "{owner}: `text.style` replaces `color`, `background`, `font_size`, `highlight` and `words`"
            )));
        }
        let style = caption_style(style, owner)?;
        annotation_raster::check_caption(&spec.content, &style)
            .map_err(|error| invalid(format!("{owner}: {error}")))?;
        return Ok(Drawing::Caption {
            content: spec.content.clone(),
            style: Box::new(style),
        });
    }
    let font_size = finite(
        spec.font_size.unwrap_or(32.0),
        1.0,
        FONT_MAX,
        &format!("{owner}: `text.font_size`"),
    )?;
    let words = spec
        .words
        .iter()
        .map(|word| {
            if word.start.is_finite() && word.end.is_finite() {
                Ok((word.start, word.end))
            } else {
                Err(invalid(format!(
                    "{owner}: `text.words` start and end must be finite numbers"
                )))
            }
        })
        .collect::<Result<Vec<_>>>()?;
    if !words.is_empty() && !spec.highlight {
        return Err(invalid(format!("{owner}: `text.words` needs `highlight`")));
    }
    Ok(Drawing::Text {
        content: spec.content.clone(),
        color: color3(
            spec.color.as_deref().unwrap_or("#ffffff"),
            &format!("{owner}: `text.color`"),
        )?,
        plate: spec
            .background
            .as_deref()
            .map(|plate| color3(plate, &format!("{owner}: `text.background`")))
            .transpose()?,
        font_size,
        highlight: spec.highlight,
        words,
    })
}

fn items(plan: &Value, images: &[(String, PathBuf)], length: u64) -> Result<Vec<Item>> {
    let specs: Vec<AnnotationSpec> = serde_json::from_value(plan.clone())
        .map_err(|error| invalid(format!("`annotations` is not valid: {error}")))?;
    let mut items = Vec::with_capacity(specs.len());
    for (index, spec) in specs.into_iter().enumerate() {
        let owner = format!("annotation {index}");
        if spec.end <= spec.start {
            return Err(invalid(format!("{owner}: `end` must be after `start`")));
        }
        if spec.start >= length {
            return Err(invalid(format!(
                "{owner}: `start` must be before the timeline's last frame {length}"
            )));
        }
        let position = spec.position.unwrap_or(Point { x: 50.0, y: 80.0 });
        let extent = spec.size.unwrap_or(Extent {
            width: 30.0,
            height: 20.0,
        });
        for (value, name, low, high) in [
            (position.x, "position.x", -1000.0, 1000.0),
            (position.y, "position.y", -1000.0, 1000.0),
            (extent.width, "size.width", 0.01, 1000.0),
            (extent.height, "size.height", 0.01, 1000.0),
        ] {
            finite(value, low, high, &format!("{owner}: `{name}`"))?;
        }
        let kinds = [
            spec.text.is_some(),
            spec.blur.is_some(),
            spec.image.is_some(),
            spec.arrow.is_some(),
        ];
        if kinds.iter().filter(|present| **present).count() != 1 {
            return Err(invalid(format!(
                "{owner}: set exactly one of `text`, `blur`, `image` and `arrow`"
            )));
        }
        let drawing = if let Some(text) = &spec.text {
            text_drawing(text, &owner)?
        } else if let Some(blur) = &spec.blur {
            let amount = finite(
                blur.amount,
                0.0,
                BLUR_MAX,
                &format!("{owner}: `blur.amount`"),
            )?;
            match blur.mode {
                BlurMode::Gaussian => Drawing::Gaussian(amount),
                BlurMode::Mosaic => {
                    if amount < 1.0 {
                        return Err(invalid(format!(
                            "{owner}: a mosaic `blur.amount` must be at least 1"
                        )));
                    }
                    Drawing::Mosaic(amount)
                }
            }
        } else if let Some(image) = &spec.image {
            let path = images
                .iter()
                .find(|(id, _)| *id == image.source)
                .map(|(_, path)| path.clone())
                .ok_or_else(|| {
                    invalid(format!(
                        "{owner}: no image source has the id `{}`",
                        image.source
                    ))
                })?;
            Drawing::Image(path)
        } else {
            let color = spec
                .arrow
                .as_ref()
                .and_then(|arrow| arrow.color.as_deref())
                .unwrap_or("#34B27B");
            Drawing::Arrow(color3(color, &format!("{owner}: `arrow.color`"))?)
        };
        items.push(Item {
            start: spec.start,
            end: spec.end,
            position: (position.x, position.y),
            extent: (extent.width, extent.height),
            drawing,
        });
    }
    Ok(items)
}

pub fn check(plan: &Value, images: &[(String, PathBuf)], length: u64) -> Result<()> {
    items(plan, images, length).map(drop)
}

pub(super) fn resolved(plan: &Value, images: &[(String, PathBuf)], length: u64) -> Vec<Item> {
    items(plan, images, length).unwrap_or_default()
}

pub fn layer(
    plan: &Value,
    images: &[(String, PathBuf)],
    size: (usize, usize),
    rate: (u32, u32),
    length: u64,
    pictures: Space,
) -> Result<Option<Box<dyn Layer>>> {
    let items = items(plan, images, length)?;
    Ok((!items.is_empty()).then(|| {
        Box::new(AnnotationLayer {
            size,
            rate,
            items,
            pictures,
            cache: Mutex::new(Vec::new()),
        }) as Box<dyn Layer>
    }))
}

impl Item {
    const fn reads_frame(&self) -> bool {
        matches!(self.drawing, Drawing::Gaussian(_) | Drawing::Mosaic(_))
    }

    const fn covers(&self, frame: u64) -> bool {
        frame >= self.start && frame < self.end
    }

    fn region(&self, (width, height): (usize, usize)) -> Box2 {
        let (width, height) = (width as f64, height as f64);
        let centre_x = width * self.position.0 / 100.0;
        let centre_y = height * (1.0 - self.position.1 / 100.0);
        let x = centre_x - width * self.extent.0 / 200.0;
        let low = centre_y - height * self.extent.1 / 200.0;
        let region_width = width * self.extent.0 / 100.0;
        let region_height = height * self.extent.1 / 100.0;
        Box2 {
            x,
            y: height - (low + region_height),
            width: region_width,
            height: region_height,
        }
    }

    fn text_size(&self, (width, height): (usize, usize)) -> (usize, usize) {
        let across = (width as f64 * self.extent.0 / 100.0) as i64;
        let down = (height as f64 * self.extent.1 / 100.0) as i64;
        (across.max(16) as usize, down.max(16) as usize)
    }

    fn text_origin(&self, size: (usize, usize)) -> (f64, f64) {
        let (width, height) = (size.0 as f64, size.1 as f64);
        let centre_x = width * self.position.0 / 100.0;
        let centre_y = height * (1.0 - self.position.1 / 100.0);
        let x = centre_x - width * self.extent.0 / 200.0;
        let low = centre_y - height * self.extent.1 / 200.0;
        let raster = self.text_size(size);
        (x, height - (low + raster.1 as f64))
    }
}

fn active_word(
    item: &Item,
    words: &[(f64, f64)],
    content: &str,
    time_ms: f64,
    rate: (u32, u32),
) -> Option<usize> {
    let frame_ms = |frame: u64| frame as f64 * f64::from(rate.1) / f64::from(rate.0) * 1000.0;
    let (start, end) = (frame_ms(item.start), frame_ms(item.end - 1));
    let fraction = ((time_ms - start) / (end - start).max(1.0)).clamp(0.0, 0.999);
    let count = annotation_raster::words(content).len();
    let active = words
        .iter()
        .position(|(from, to)| fraction >= *from && fraction < *to)
        .unwrap_or_else(|| ((fraction * count as f64) as usize).min(count.saturating_sub(1)));
    (active < count).then_some(active)
}

fn premultiplied(image: &image::RgbaImage) -> Vec<[f32; 4]> {
    image
        .pixels()
        .map(|pixel| {
            let alpha = f32::from(pixel.0[3]) / 255.0;
            [
                f32::from(pixel.0[0]) / 255.0 * alpha,
                f32::from(pixel.0[1]) / 255.0 * alpha,
                f32::from(pixel.0[2]) / 255.0 * alpha,
                alpha,
            ]
        })
        .collect()
}

fn encode(value: f32) -> f32 {
    linear_to_srgb(value.abs()).copysign(value)
}

fn to_encoded(pixel: [f32; 4]) -> [f32; 4] {
    let alpha = pixel[3];
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    [
        encode(pixel[0] / alpha) * alpha,
        encode(pixel[1] / alpha) * alpha,
        encode(pixel[2] / alpha) * alpha,
        alpha,
    ]
}

fn to_linear(pixel: [f32; 4]) -> [f32; 4] {
    let alpha = pixel[3];
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    [
        srgb_to_linear(pixel[0] / alpha) * alpha,
        srgb_to_linear(pixel[1] / alpha) * alpha,
        srgb_to_linear(pixel[2] / alpha) * alpha,
        alpha,
    ]
}

fn over(top: [f32; 4], under: [f32; 4]) -> [f32; 4] {
    let keep = 1.0 - top[3];
    [0, 1, 2, 3].map(|channel| top[channel] + under[channel] * keep)
}

fn texels(raster: &Raster) -> Vec<[f32; 4]> {
    raster
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px.map(|value| f32::from(value) / 255.0))
        .collect()
}

fn blur_plane(
    pixels: &[[f32; 4]],
    (width, height): (usize, usize),
    (sigma_x, sigma_y): (f64, f64),
) -> Vec<[f32; 4]> {
    let pass = |source: &[[f32; 4]], sigma: f64, horizontal: bool| -> Vec<[f32; 4]> {
        if sigma <= 0.0 {
            return source.to_vec();
        }
        let kernel = blur_kernel(sigma);
        let reach = (kernel.len() / 2) as i64;
        let mut out = vec![[0.0f32; 4]; source.len()];
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0.0f32; 4];
                for (tap, weight) in kernel.iter().enumerate() {
                    let offset = tap as i64 - reach;
                    let (sx, sy) = if horizontal {
                        (x as i64 + offset, y as i64)
                    } else {
                        (x as i64, y as i64 + offset)
                    };
                    if sx < 0 || sy < 0 || sx >= width as i64 || sy >= height as i64 {
                        continue;
                    }
                    let texel = source[sy as usize * width + sx as usize];
                    for (total, value) in sum.iter_mut().zip(texel) {
                        *total += value * weight;
                    }
                }
                out[y * width + x] = sum;
            }
        }
        out
    };
    pass(&pass(pixels, sigma_x, true), sigma_y, false)
}

fn shifted(
    pixels: &[[f32; 4]],
    (width, height): (usize, usize),
    (dx, dy): (f64, f64),
) -> Vec<[f32; 4]> {
    let texel = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
            [0.0; 4]
        } else {
            pixels[y as usize * width + x as usize]
        }
    };
    let mut out = vec![[0.0f32; 4]; pixels.len()];
    for y in 0..height {
        for x in 0..width {
            let (u, v) = (x as f64 - dx, y as f64 - dy);
            let (left, top) = (u.floor(), v.floor());
            let (fx, fy) = ((u - left) as f32, (v - top) as f32);
            let (column, line) = (left as i64, top as i64);
            let mut sum = [0.0f32; 4];
            for (ox, oy, weight) in [
                (0, 0, (1.0 - fx) * (1.0 - fy)),
                (1, 0, fx * (1.0 - fy)),
                (0, 1, (1.0 - fx) * fy),
                (1, 1, fx * fy),
            ] {
                if weight <= 0.0 {
                    continue;
                }
                for (total, value) in sum.iter_mut().zip(texel(column + ox, line + oy)) {
                    *total += value * weight;
                }
            }
            out[y * width + x] = sum;
        }
    }
    out
}

fn caption_raster(rasters: &CaptionRasters, style: &CaptionStyle, size: (usize, usize)) -> Raster {
    let mut backdrop: Vec<[f32; 4]> = texels(&rasters.gradient);
    if let (Some(shadow), Some(spec)) = (&rasters.shadow, &style.shadow) {
        let (sx, sy) = (
            size.0 as f64 / style.canvas.0,
            size.1 as f64 / style.canvas.1,
        );
        let shade: Vec<[f32; 4]> = texels(shadow).into_iter().map(to_linear).collect();
        let blurred = blur_plane(&shade, size, (spec.blur * sx, spec.blur * sy));
        let moved = if spec.x == 0.0 && spec.y == 0.0 {
            blurred
        } else {
            shifted(&blurred, size, (spec.x * sx, spec.y * sy))
        };
        for (under, shade) in backdrop.iter_mut().zip(moved) {
            *under = over(to_encoded(shade), *under);
        }
    }
    let text = texels(&rasters.text);
    let rgba = backdrop
        .iter()
        .zip(text)
        .flat_map(|(under, top)| {
            over(top, *under).map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
        })
        .collect();
    Raster {
        width: size.0,
        height: size.1,
        rgba,
    }
}

fn bilinear(u: f64, v: f64, texel: impl Fn(i64, i64) -> [f32; 4]) -> [f32; 4] {
    let (u, v) = (u - 0.5, v - 0.5);
    let (left, top) = (u.floor(), v.floor());
    let (fx, fy) = ((u - left) as f32, (v - top) as f32);
    let (column, line) = (left as i64, top as i64);
    let mut sum = [0.0f32; 4];
    for (dx, dy, weight) in [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        if weight <= 0.0 {
            continue;
        }
        for (total, value) in sum.iter_mut().zip(texel(column + dx, line + dy)) {
            *total += value * weight;
        }
    }
    sum
}

fn mapped(view: Affine, x: usize, y: usize) -> (f64, f64) {
    let (u, v) = view.apply(x as f32 + 0.5, y as f32 + 0.5);
    (f64::from(u), f64::from(v))
}

fn paint_encoded(canvas: &mut LinearCanvas, raster: &Raster, view: Affine) {
    let texel = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= raster.width as i64 || y >= raster.height as i64 {
            return [0.0; 4];
        }
        let at = (y as usize * raster.width + x as usize) * 4;
        [0, 1, 2, 3].map(|channel| f32::from(raster.rgba[at + channel]) / 255.0)
    };
    let height = canvas.height;
    canvas.rows(0..height, |y, row| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let (u, v) = mapped(view, x, y);
            let top = bilinear(u, v, texel);
            if top[3] <= 0.0 {
                continue;
            }
            *pixel = to_linear(over(top, to_encoded(*pixel)));
        }
    });
}

fn coverage(start: f64, end: f64, centre: f64) -> f32 {
    (end.min(centre + 0.5) - start.max(centre - 0.5)).clamp(0.0, 1.0) as f32
}

fn crop_span(start: f64, end: f64, limit: usize) -> std::ops::Range<usize> {
    let low = start.floor().clamp(0.0, limit as f64) as usize;
    let high = end.ceil().clamp(0.0, limit as f64) as usize;
    low..high.max(low)
}

fn paint_cropped(
    canvas: &mut LinearCanvas,
    region: Box2,
    view: Affine,
    filtered: &(dyn Fn(f64, f64) -> [f32; 4] + Sync),
) {
    let Some(forward) = view.inverse() else {
        return;
    };
    let (left, top) = forward.apply(region.x as f32 - 1.0, region.y as f32 - 1.0);
    let (right, bottom) = forward.apply(
        (region.x + region.width) as f32 + 1.0,
        (region.y + region.height) as f32 + 1.0,
    );
    let columns = crop_span(f64::from(left), f64::from(right), canvas.width);
    let lines = crop_span(f64::from(top), f64::from(bottom), canvas.height);
    canvas.rows(lines, |y, row| {
        for x in columns.clone() {
            let (u, v) = mapped(view, x, y);
            let weight = coverage(region.x, region.x + region.width, u)
                * coverage(region.y, region.y + region.height, v);
            if weight <= 0.0 {
                continue;
            }
            let top = filtered(u, v).map(|value| value * weight);
            row[x] = over(top, row[x]);
        }
    });
}

fn gaussian(
    canvas: &mut LinearCanvas,
    source: Option<&LinearCanvas>,
    region: Box2,
    radius: f64,
    view: Affine,
) {
    let source = source.unwrap_or(canvas);
    let (width, height) = (source.width, source.height);
    let kernel = blur_kernel_reaching(radius.max(f64::EPSILON), BLUR_REACH);
    let reach = (kernel.len() / 2) as i64;
    let columns = crop_span(region.x - 1.0, region.x + region.width + 1.0, width);
    let lines = crop_span(region.y - 1.0, region.y + region.height + 1.0, height);
    if columns.is_empty() || lines.is_empty() {
        return;
    }
    let first = (lines.start as i64 - reach).max(0) as usize;
    let last = (lines.end as i64 + reach).min(height as i64) as usize;
    let mut across = vec![[0.0f32; 4]; (last - first) * columns.len()];
    for y in first..last {
        for (index, x) in columns.clone().enumerate() {
            let mut sum = [0.0f32; 4];
            for (tap, weight) in kernel.iter().enumerate() {
                let column = (x as i64 + tap as i64 - reach).clamp(0, width as i64 - 1);
                for (total, value) in sum.iter_mut().zip(source.pixel(column as usize, y)) {
                    *total += value * weight;
                }
            }
            across[(y - first) * columns.len() + index] = sum;
        }
    }
    let stride = columns.len();
    let left = columns.start;
    let blurred = |x: i64, y: i64| {
        let mut sum = [0.0f32; 4];
        let column = x.clamp(left as i64, columns.end as i64 - 1) as usize - left;
        for (tap, weight) in kernel.iter().enumerate() {
            let line = (y + tap as i64 - reach).clamp(first as i64, last as i64 - 1);
            let texel = across[(line as usize - first) * stride + column];
            for (total, value) in sum.iter_mut().zip(texel) {
                *total += value * weight;
            }
        }
        sum
    };
    paint_cropped(canvas, region, view, &|u, v| bilinear(u, v, blurred));
}

const PIXELLATE_CENTRE: f64 = 150.0;
const BLUR_REACH: f64 = 4.0;

fn mosaic(
    canvas: &mut LinearCanvas,
    source: Option<&LinearCanvas>,
    region: Box2,
    scale: f64,
    view: Affine,
) {
    let source = source.unwrap_or(canvas).clone();
    let (width, height) = (source.width as i64, source.height as i64);
    let texel = |x: i64, y: i64| {
        source.pixel(
            x.clamp(0, width - 1) as usize,
            y.clamp(0, height - 1) as usize,
        )
    };
    let flip = source.height as f64;
    let block = |value: f64| {
        ((value - PIXELLATE_CENTRE) / scale).floor() * scale + PIXELLATE_CENTRE + scale / 2.0
    };
    paint_cropped(canvas, region, view, &|u, v| {
        bilinear(block(u), flip - block(flip - v), texel)
    });
}

impl AnnotationLayer {
    fn prepared(&self, key: Key, make: impl FnOnce() -> Result<Prepared>) -> Result<Arc<Prepared>> {
        if let Some((_, found)) = self
            .cache
            .lock()
            .map_err(|_| anyhow!("internal error: the annotation cache is poisoned"))?
            .iter()
            .find(|(cached, _)| *cached == key)
        {
            return Ok(Arc::clone(found));
        }
        let made = Arc::new(make()?);
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| anyhow!("internal error: the annotation cache is poisoned"))?;
        if cache.len() >= CACHED {
            cache.remove(0);
        }
        cache.push((key, Arc::clone(&made)));
        Ok(made)
    }

    fn draw_item(
        &self,
        index: usize,
        item: &Item,
        time: FrameTime,
        view: Affine,
        source: Option<&LinearCanvas>,
        canvas: &mut LinearCanvas,
    ) -> Result<()> {
        let size = self.size;
        match &item.drawing {
            Drawing::Text {
                content,
                color,
                plate,
                font_size,
                highlight,
                words,
            } => {
                let word = highlight
                    .then(|| active_word(item, words, content, time.seconds * 1000.0, self.rate))
                    .flatten();
                let prepared = self.prepared(Key { item: index, word }, || {
                    let raster = annotation_raster::plain_text(&PlainText {
                        text: content.clone(),
                        font_size: (size.0 as f64 / 1280.0 * font_size).max(12.0),
                        color: *color,
                        plate: *plate,
                        highlight: word
                            .and_then(|word| annotation_raster::word_range(content, word)),
                        size: item.text_size(size),
                    })?;
                    Ok(Prepared::Texture(
                        super::linear::Texture::from_rgba8_premultiplied(
                            raster.width,
                            raster.height,
                            &raster.rgba,
                            Encoding::Srgb,
                        )?,
                    ))
                })?;
                if let Prepared::Texture(texture) = &*prepared {
                    let (left, top) = item.text_origin(size);
                    canvas.draw(
                        texture,
                        Affine {
                            tx: -left as f32,
                            ty: -top as f32,
                            ..Affine::IDENTITY
                        }
                        .after(view),
                        1.0,
                    );
                }
            }
            Drawing::Caption { content, style } => {
                let prepared = self.prepared(
                    Key {
                        item: index,
                        word: None,
                    },
                    || {
                        let rasters = annotation_raster::caption(content, style, size)?;
                        Ok(Prepared::Encoded(caption_raster(&rasters, style, size)))
                    },
                )?;
                if let Prepared::Encoded(raster) = &*prepared {
                    paint_encoded(canvas, raster, view);
                }
            }
            Drawing::Gaussian(radius) => {
                gaussian(canvas, source, item.region(size), *radius, view);
            }
            Drawing::Mosaic(scale) => {
                mosaic(canvas, source, item.region(size), *scale, view);
            }
            Drawing::Image(path) => {
                let prepared = self.prepared(
                    Key {
                        item: index,
                        word: None,
                    },
                    || {
                        let picture =
                            crate::tools::image::load_in(path, self.pictures).map_err(|error| {
                                anyhow!("cannot read the picture {}: {error}", path.display())
                            })?;
                        let encoding = if picture.color().has_alpha() {
                            Encoding::Srgb
                        } else {
                            Encoding::OpaqueSrgb
                        };
                        let image = picture.to_rgba8();
                        Ok(Prepared::Texture(
                            super::linear::Texture::from_texels(
                                image.width() as usize,
                                image.height() as usize,
                                premultiplied(&image),
                                encoding,
                            )
                            .in_display_p3(self.pictures == Space::DisplayP3),
                        ))
                    },
                )?;
                if let Prepared::Texture(texture) = &*prepared {
                    let region = item.region(size);
                    canvas.draw(
                        texture,
                        Affine::placing(
                            region.x as f32,
                            region.y as f32,
                            region.width as f32,
                            region.height as f32,
                            (texture.width, texture.height),
                        )
                        .after(view),
                        1.0,
                    );
                }
            }
            Drawing::Arrow(color) => {
                let prepared = self.prepared(
                    Key {
                        item: index,
                        word: None,
                    },
                    || {
                        let region = item.region(size);
                        let raster = annotation_raster::arrow(&Arrow {
                            canvas: size,
                            region: [
                                region.x,
                                size.1 as f64 - region.y - region.height,
                                region.width,
                                region.height,
                            ],
                            color: *color,
                            line_width: (size.0 as f64 / 300.0).max(2.0),
                        })?;
                        Ok(Prepared::Texture(
                            super::linear::Texture::from_rgba8_premultiplied(
                                raster.width,
                                raster.height,
                                &raster.rgba,
                                Encoding::Srgb,
                            )?,
                        ))
                    },
                )?;
                if let Prepared::Texture(texture) = &*prepared {
                    canvas.draw(texture, view, 1.0);
                }
            }
        }
        Ok(())
    }

    fn reach(&self, item: &Item) -> Region {
        let size = self.size;
        let whole = Region {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        };
        let region = item.region(size);
        let margin = match &item.drawing {
            Drawing::Caption { .. } | Drawing::Arrow(_) => return whole,
            Drawing::Text { .. } => {
                let (left, top) = item.text_origin(size);
                let (width, height) = item.text_size(size);
                return Region::covering(
                    left - 1.0,
                    top - 1.0,
                    width as f64 + 2.0,
                    height as f64 + 2.0,
                    size,
                )
                .unwrap_or(whole);
            }
            Drawing::Gaussian(radius) => (radius * BLUR_REACH).ceil() + 2.0,
            Drawing::Mosaic(scale) => scale + 2.0,
            Drawing::Image(_) => 2.0,
        };
        Region::covering(
            region.x - margin,
            region.y - margin,
            region.width + 2.0 * margin,
            region.height + 2.0 * margin,
            size,
        )
        .unwrap_or(whole)
    }
}

impl Layer for AnnotationLayer {
    fn active(&self, time: FrameTime) -> bool {
        self.items.iter().any(|item| item.covers(time.frame))
    }

    fn reads_frame(&self, time: FrameTime) -> bool {
        self.items
            .iter()
            .any(|item| item.covers(time.frame) && item.reads_frame())
    }

    fn bounds(&self, time: FrameTime) -> Option<Region> {
        self.items
            .iter()
            .filter(|item| item.covers(time.frame))
            .map(|item| self.reach(item))
            .reduce(Region::union)
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()> {
        for (index, item) in self.items.iter().enumerate() {
            if item.covers(time.frame) {
                self.draw_item(index, item, time, Affine::IDENTITY, None, canvas)?;
            }
        }
        Ok(())
    }

    fn draw_through(
        &self,
        time: FrameTime,
        view: Affine,
        mut unzoomed: Option<&mut LinearCanvas>,
        canvas: &mut LinearCanvas,
    ) -> Result<()> {
        for (index, item) in self.items.iter().enumerate() {
            if item.covers(time.frame) {
                if let Some(unzoomed) = unzoomed.as_deref().filter(|_| item.reads_frame()) {
                    canvas.paint_canvas_through(unzoomed, view);
                }
                self.draw_item(index, item, time, view, unzoomed.as_deref(), canvas)?;
                if let Some(unzoomed) = unzoomed.as_deref_mut() {
                    self.draw_item(index, item, time, Affine::IDENTITY, None, unzoomed)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "annotation_layer_tests.rs"]
mod tests;
