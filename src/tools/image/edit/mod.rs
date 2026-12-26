use std::path::Path;

use anyhow::Result;
use image::{DynamicImage, RgbaImage};
use serde_json::{Value, json};

use super::common::{
    Encoding, Format, detect, encode, invalid, load, requested_format, single_target,
};
use super::typeset::{self, FontSet};
use super::{animation, carry};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, int, out, text};
use crate::{aliases, examples, params};

pub mod adjust;
mod blur;
pub mod frame;
pub mod geometry;
pub mod layers;
pub mod plan;
pub mod presets;
pub mod redact;

#[cfg(test)]
mod tests;

use plan::{Content, Plan};

const FORMATS: &[&str] = &[
    "jpeg", "png", "webp", "heic", "avif", "tiff", "bmp", "gif", "qoi", "pnm", "farbfeld",
];
const LAYER_IMAGE_MAX: u32 = 2048;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-edit",
            Category::Image,
            "Render a photo edit plan: rotate, flip, straighten and crop, adjust light and color, apply a film look, redact areas, add text, shapes, drawings, stickers and pictures, and frame the result",
            params![
                file("input", "Source image").pos(),
                text("plan", "Edit plan as JSON: {version: 1, turns: 0-3, flip_horizontal, flip_vertical, straighten: -45..45 degrees clockwise, crop: {x, y, width, height} (0..1, top-left origin), adjust: {exposure, brightness, contrast, saturation, vibrance, warmth, tint, highlights, shadows: -1..1; sharpness, vignette, grain: 0..1}, preset: none|mono|noir|chrome|fade|instant|process|tonal|transfer|sepia|vivid|warm|cool|vintage, preset_strength: 0..1, layers: [{kind: redact|text|shape|drawing|sticker|image, frame: {x, y, width, height}, rotation, opacity, ...}], frame: {style: solid|rounded|polaroid|shadow, width, color, radius}}. See docs/image-edit-plan.md"),
                int("max_size", "Fit the result within this many pixels on its longest side; the source is scaled down first, so previews render fast", 16, 20_000).optional(),
                choice("format", "Output format (default: from the output extension, else the source format, else PNG)", FORMATS).optional(),
                int("quality", "Quality for JPEG, WebP, HEIC and AVIF output", 1, 100).default("92"),
                super::KEEP_METADATA,
                out("Output image"),
            ],
            image_edit,
        )
        .examples(examples![
            example("Quarter turn and a warm look", r##"{"input":"{photo}","plan":"{\"version\":1,\"turns\":1,\"preset\":\"warm\"}","output":"{out}/edited.jpg"}"##).expect("width: 600"),
            example("Crop, adjust and caption", r##"{"input":"{image}","plan":"{\"version\":1,\"crop\":{\"x\":0.1,\"y\":0.1,\"width\":0.8,\"height\":0.8},\"adjust\":{\"exposure\":0.2,\"contrast\":0.3},\"layers\":[{\"kind\":\"text\",\"text\":\"Hello\",\"frame\":{\"x\":0.1,\"y\":0.7,\"width\":0.8,\"height\":0.2}}]}","output":"{out}/caption.png"}"##).expect("width: 512"),
            example("Small preview with a polaroid frame", r##"{"input":"{photo}","plan":"{\"version\":1,\"frame\":{\"style\":\"polaroid\"}}","max_size":300,"output":"{out}/preview.png"}"##).expect("width: 300"),
        ])
        .writes()
        .aliases(aliases![
            alias("photo-edit", "Apply a photo edit plan to an image"),
            alias("render-image-edit", "Render an image edit plan"),
        ]),
    ]
}

pub struct Prepared {
    pub plan: Plan,
    pub assets: layers::Assets,
}

impl Prepared {
    pub fn new(plan: Plan) -> Result<Self> {
        let mut fonts = Vec::with_capacity(plan.layers.len());
        let mut images = Vec::with_capacity(plan.layers.len());
        let mut sticker = None;
        for (index, layer) in plan.layers.iter().enumerate() {
            fonts.push(match &layer.content {
                Content::Text(style) => {
                    Some(typeset::font_for(&style.font, style.bold, style.italic)?)
                }
                _ => None,
            });
            images.push(match &layer.content {
                Content::Image(path) => Some(layer_image(path, index)?),
                _ => None,
            });
            if matches!(layer.content, Content::Sticker(_)) && sticker.is_none() {
                sticker = Some(FontSet::emoji_only()?);
            }
        }
        Ok(Self {
            plan,
            assets: layers::Assets {
                fonts,
                sticker,
                images,
            },
        })
    }

    pub fn render(&self, source: RgbaImage, max_size: Option<u32>) -> Result<RgbaImage> {
        let plan = &self.plan;
        let scaled = geometry::preview_source(source, plan, max_size)?;
        let oriented = geometry::orient(scaled, plan);
        let cropped = geometry::crop(&oriented, plan.crop)
            .ok_or_else(|| invalid("plan `crop` is empty: it leaves no pixels of the image"))?;
        let mut pixels = adjust::Pixels::from_image(&cropped);
        adjust::adjust(&mut pixels, &plan.adjust, plan.preset, plan.preset_strength)?;
        let mut adjusted = pixels.to_image();
        for layer in plan.layers.iter().filter(|layer| layer.is_redaction()) {
            if let Content::Redact {
                style,
                strength,
                color,
            } = &layer.content
            {
                redact::apply(&mut adjusted, layer.frame, *style, *strength, *color);
            }
        }
        let drawn: Vec<(usize, &plan::Layer)> = plan
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| !layer.is_redaction())
            .collect();
        let mut composed = if drawn.is_empty() && plan.frame.is_none() {
            adjusted
        } else {
            let mut canvas = layers::to_canvas(&adjusted)?;
            layers::draw_layers(&mut canvas, &drawn, &self.assets)?;
            if let Some(style) = &plan.frame {
                canvas = frame::apply(style, &canvas)?;
            }
            typeset::from_pixmap(&canvas)
        };
        if let Some(max) = max_size {
            composed = geometry::fitted(composed, max)?;
        }
        Ok(composed)
    }
}

fn layer_image(path: &str, index: usize) -> Result<resvg::tiny_skia::Pixmap> {
    let file = Path::new(path);
    if !file.is_file() {
        return Err(invalid(format!(
            "plan `layers[{index}].path`: the image {path} does not exist"
        )));
    }
    let image = load(file)?.to_rgba8();
    let image = geometry::fitted(image, LAYER_IMAGE_MAX)?;
    typeset::to_pixmap(&image)
        .ok_or_else(|| invalid(format!("plan `layers[{index}].path`: {path} is empty")))
}

fn output_format(args: &Args, detected: Format, needs_alpha: bool) -> Result<Format> {
    let from_extension = requested_format(args)?;
    match args.opt_str("format") {
        Some(name) => {
            let format = Format::from_name(name)
                .ok_or_else(|| invalid(format!("unknown format `{name}`")))?;
            if let Some(other) = from_extension.filter(|other| *other != format) {
                return Err(invalid(format!(
                    "`format` is {} but the output file ends in .{}; make them agree",
                    format.name(),
                    other.ext()
                )));
            }
            Ok(format)
        }
        None => Ok(from_extension.unwrap_or_else(|| detected.output_for(needs_alpha))),
    }
}

fn image_edit(args: &Args) -> Result<Output> {
    let plan = Plan::parse(args.str("plan")?)?;
    let input = args.path("input")?;
    let detected = detect(&input)?;
    let format = output_format(args, detected, plan.needs_alpha())?;
    let quality = args.int("quality")?.clamp(1, 100) as u8;
    let max_size = args.opt_int("max_size").map(|value| value as u32);
    let prepared = Prepared::new(plan)?;
    let target = single_target(args, &input, "edited", format);
    let per_frame = |image: DynamicImage| -> Result<DynamicImage> {
        Ok(DynamicImage::ImageRgba8(
            prepared.render(image.to_rgba8(), max_size)?,
        ))
    };
    if let Some(animated) = animation::transform(&input, detected, format, &per_frame)? {
        output::write(&target, &animated.bytes)?;
        return Ok(Output::written(
            &[target],
            json!({
                "width": animated.width,
                "height": animated.height,
                "format": format.name(),
                "frames": animated.frames,
            }),
        ));
    }
    let warning = animation::first_frame_warning(&input, detected, format)?;
    let rendered = per_frame(load(&input)?)?;
    let mut bytes = encode(
        &rendered,
        format,
        Encoding {
            quality: Some(quality),
            ..Encoding::default()
        },
    )?;
    if args.bool("keep_metadata") && carry::holds_metadata(format) {
        let carried = carry::read(&input, detected);
        bytes = carry::apply(bytes, &rendered, format, quality, &carried)?;
    }
    output::write(&target, &bytes)?;
    let mut extra: Value = json!({
        "width": rendered.width(),
        "height": rendered.height(),
        "format": format.name(),
    });
    animation::attach(&mut extra, warning.into_iter().collect());
    Ok(Output::written(&[target], extra))
}
