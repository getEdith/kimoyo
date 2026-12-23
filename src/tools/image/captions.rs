use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};

use super::common::{OUT_HELP, color_arg, invalid, load_rgba, map_each, overlay};
use super::text_draw::{Align, Face, Mask, Styled, block_size, fit_size, paint, wrap};
use super::typeset::{self, FontSet};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, float, int, out, short};
use crate::tools::fonts;
use crate::{aliases, examples, params};

const POSITIONS: &[&str] = &[
    "top-left",
    "top",
    "top-right",
    "left",
    "center",
    "right",
    "bottom-left",
    "bottom",
    "bottom-right",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "meme-generator",
            Category::Image,
            "Make a classic meme: bold white text with a black outline at the top and bottom of an image",
            params![
                super::INPUT,
                short("top", "Top text").len(1, 300).optional(),
                short("bottom", "Bottom text").len(1, 300).optional(),
                int("size", "Font size in pixels (default: as large as fits)", 8, 1_000).optional(),
                short("color", "Text color").len(1, 32).default("white"),
                short("outline", "Outline color").len(1, 32).default("black"),
                flag("keep_case", "Keep the text's case instead of using capitals"),
                short("font", "Typeface: sans, bold or mono for the bundled Geist faces, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file (default: the bundled bold face)").len(1, 1_000).optional(),
                super::QUALITY,
                super::KEEP_METADATA,
                out("Output image"),
            ],
            meme,
        )
        .examples(examples![
            example("Top and bottom text", r##"{"input":"{photo}","top":"one does not simply","bottom":"resize a photo","output":"{out}/meme.jpg"}"##).expect("width: 800"),
            example("Bottom only, yellow, keep case", r##"{"input":"{image}","bottom":"When the build passes","color":"#facc15","keep_case":true,"output":"{out}/meme.png"}"##).expect("height: 400"),
        ])
        .writes(),
        Tool::new(
            "add-caption",
            Category::Image,
            "Add a caption bar with text above or below images",
            params![
                super::INPUTS,
                short("text", "Caption text").len(1, 1_000),
                choice("position", "Where the caption bar goes", &["bottom", "top"]).default("bottom"),
                int("size", "Font size in pixels (default: 4.5% of the image width)", 6, 1_000).optional(),
                short("color", "Text color").len(1, 32).default("black"),
                short("background", "Caption bar color").len(1, 32).default("white"),
                choice("align", "Text alignment", &["center", "left", "right"]).default("center"),
                flag("bold", "Use the bold font"),
                out(OUT_HELP),
            ],
            add_caption,
        )
        .examples(examples![
            example("Caption bar below", r##"{"input":["{image}"],"text":"Sunset over the bay","output":"{out}/captioned.png"}"##).expect("width: 640"),
            example("Bold dark bar on top", r##"{"input":["{photo}"],"text":"Figure 1","position":"top","bold":true,"background":"#111827","color":"white","output":"{out}/figure.jpg"}"##).expect("format: jpeg"),
        ])
        .writes(),
        Tool::new(
            "add-text",
            Category::Image,
            "Draw text anywhere on images, with size, color, opacity, outline and wrapping",
            params![
                super::INPUTS,
                short("text", "Text to draw; use \\n for new lines").len(1, 2_000),
                choice("position", "Where to place the text", POSITIONS).default("center"),
                int("x", "Left edge in pixels (overrides the horizontal position)", -20_000, 20_000).optional(),
                int("y", "Top edge in pixels (overrides the vertical position)", -20_000, 20_000).optional(),
                int("size", "Font size in pixels (default: 6% of the image width)", 6, 2_000).optional(),
                short("color", "Text color").len(1, 32).default("white"),
                float("opacity", "Text opacity in percent", 1.0, 100.0).default("100"),
                int("stroke", "Outline thickness in pixels", 0, 50).default("0"),
                short("stroke_color", "Outline color").len(1, 32).default("black"),
                short("font", "Typeface: sans, bold or mono for the bundled Geist faces, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file").len(1, 1_000).default("bold"),
                flag("italic", "Use the italic face of the font, or slant it when it has none"),
                int("margin", "Distance from the edges in pixels (default: 4% of the shorter side)", 0, 5_000).optional(),
                int("max_width", "Wrap lines longer than this many pixels (default: the image width minus margins)", 10, 20_000).optional(),
                out(OUT_HELP),
            ],
            add_text,
        )
        .examples(examples![
            example("Outlined label in a corner", r##"{"input":["{image}"],"text":"SALE 50% OFF","position":"bottom-right","size":48,"stroke":3,"output":"{out}/sale.png"}"##).expect("width: 640"),
            example("Semi-transparent mono text at a point", r##"{"input":["{photo}"],"text":"Draft","x":40,"y":40,"color":"#ff0055","opacity":60,"font":"mono","output":"{out}/draft.jpg"}"##).expect("height: 600"),
        ])
        .writes()
        .aliases(aliases![alias("add-text-to-image", "Write text on top of a picture")]),
        Tool::new(
            "image-watermark",
            Category::Image,
            "Watermark images with text or a logo, in a corner or tiled across the whole image",
            params![
                super::INPUTS,
                short("text", "Watermark text").len(1, 200).optional(),
                file("logo", "Watermark image, such as a transparent PNG logo").optional(),
                choice("position", "Where to place the watermark", &["bottom-right", "bottom-left", "top-right", "top-left", "center", "top", "bottom", "left", "right", "tile"]).default("bottom-right"),
                float("opacity", "Watermark opacity in percent", 1.0, 100.0).default("50"),
                float("scale", "Watermark width as a percentage of the image width (logo) or font size as a percentage of the image width (text)", 1.0, 100.0).optional(),
                short("color", "Text color").len(1, 32).default("white"),
                short("font", "Typeface for text: sans, bold or mono for the bundled Geist faces, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file (default: the bundled face)").len(1, 1_000).optional(),
                flag("bold", "Use the bold face for text").default("true"),
                float("angle", "Rotation in degrees (counter-clockwise); tiled text defaults to 30", -180.0, 180.0).optional(),
                int("margin", "Distance from the edges in pixels (default: 3% of the shorter side)", 0, 5_000).optional(),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            watermark,
        )
        .examples(examples![
            example("Text in the corner", r##"{"input":["{photo}"],"text":"© Kimoyo","output":"{out}/marked.jpg"}"##).expect("format: jpeg"),
            example("Logo at the top left", r##"{"input":["{image}"],"logo":"{alpha}","position":"top-left","scale":15,"opacity":80,"output":"{out}/branded.png"}"##).expect("width: 640"),
            example("Tiled diagonal text", r##"{"input":["{photo}"],"text":"CONFIDENTIAL","position":"tile","opacity":25,"output":"{out}/tiled.jpg"}"##).expect("width: 800"),
        ])
        .writes(),
    ]
}

fn face(name: &str) -> Face {
    match name {
        "sans" => Face::Regular,
        "mono" => Face::Mono,
        _ => Face::Bold,
    }
}

fn place(position: &str, canvas: (u32, u32), block: (u32, u32), margin: i64) -> (i64, i64) {
    let (cw, ch) = (i64::from(canvas.0), i64::from(canvas.1));
    let (bw, bh) = (i64::from(block.0), i64::from(block.1));
    let x = if position.ends_with("left") || position == "left" {
        margin
    } else if position.ends_with("right") || position == "right" {
        cw - bw - margin
    } else {
        (cw - bw) / 2
    };
    let y = if position.starts_with("top") {
        margin
    } else if position.starts_with("bottom") {
        ch - bh - margin
    } else {
        (ch - bh) / 2
    };
    (x, y)
}

fn meme(args: &Args) -> Result<Output> {
    let top = args.opt_str("top");
    let bottom = args.opt_str("bottom");
    if top.is_none() && bottom.is_none() {
        return Err(invalid("give `top` and/or `bottom` text"));
    }
    let keep_case = args.bool("keep_case");
    let fill = color_arg(args, "color", "white")?;
    let outline = color_arg(args, "outline", "black")?;
    let size = args.opt_int("size").map(|v| v as f32);
    if let Some(name) = args.opt_str("font") {
        let fonts = typeset::font_for(name, false, false)?;
        return meme_with(args, &fonts, [top, bottom], keep_case, fill, outline, size);
    }
    let font = Face::Bold.font()?;
    map_each(args, "meme", false, |image, _| {
        let mut canvas = image.to_rgba8();
        let (w, h) = canvas.dimensions();
        let max_width = w as f32 * 0.94;
        let max_height = h as f32 * 0.3;
        for (text, at_top) in [(top, true), (bottom, false)] {
            let Some(text) = text else { continue };
            let text = if keep_case {
                text.to_owned()
            } else {
                text.to_uppercase()
            };
            let (font_size, lines) = match size {
                Some(size) => (size, wrap(&font, size, &text, Some(max_width))),
                None => fit_size(&font, &text, max_width, max_height, h as f32 / 7.0),
            };
            let stroke = (font_size / 14.0).round().max(1.0) as u32;
            let styled = Styled {
                font: &font,
                size: font_size,
                lines,
                align: Align::Center,
                stroke,
            };
            let (fill_mask, outline_mask) = styled.masks();
            let margin = i64::from(h / 40);
            let x = (i64::from(w) - i64::from(fill_mask.width)) / 2;
            let y = if at_top {
                margin
            } else {
                i64::from(h) - i64::from(fill_mask.height) - margin
            };
            if let Some(outline_mask) = outline_mask {
                paint(&mut canvas, &outline_mask, x, y, outline, 1.0);
            }
            paint(&mut canvas, &fill_mask, x, y, fill, 1.0);
        }
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}

fn meme_with(
    args: &Args,
    fonts: &FontSet,
    texts: [Option<&str>; 2],
    keep_case: bool,
    fill: Rgba<u8>,
    outline: Rgba<u8>,
    size: Option<f32>,
) -> Result<Output> {
    map_each(args, "meme", false, |image, _| {
        let mut canvas = image.to_rgba8();
        let (w, h) = canvas.dimensions();
        let max_width = w as f32 * 0.94;
        let max_height = h as f32 * 0.3;
        for (text, at_top) in texts.into_iter().zip([true, false]) {
            let Some(text) = text else { continue };
            let text = if keep_case {
                text.to_owned()
            } else {
                text.to_uppercase()
            };
            let block = match size {
                Some(size) => fonts.layout(&text, size, Some(max_width)),
                None => typeset::fit(fonts, &text, max_width, max_height, h as f32 / 7.0),
            };
            let stroke = (block.size / 14.0).round().max(1.0);
            let mark = typeset::text_image(
                fonts,
                &block,
                typeset::Align::Center,
                fill,
                Some((outline, stroke)),
            );
            let margin = i64::from(h / 40);
            let x = (i64::from(w) - i64::from(mark.width())) / 2;
            let y = if at_top {
                margin
            } else {
                i64::from(h) - i64::from(mark.height()) - margin
            };
            overlay(&mut canvas, &mark, x, y, 1.0);
        }
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}

fn typeset_align(align: Align) -> typeset::Align {
    match align {
        Align::Left => typeset::Align::Left,
        Align::Center => typeset::Align::Center,
        Align::Right => typeset::Align::Right,
    }
}

fn add_caption(args: &Args) -> Result<Output> {
    let text = args.str("text")?.replace("\\n", "\n");
    let at_top = args.str("position")? == "top";
    let color = color_arg(args, "color", "black")?;
    let background = color_arg(args, "background", "white")?;
    let align = match args.str("align")? {
        "left" => Align::Left,
        "right" => Align::Right,
        _ => Align::Center,
    };
    let font = if args.bool("bold") {
        Face::Bold
    } else {
        Face::Regular
    }
    .font()?;
    let fixed = args.opt_int("size").map(|v| v as f32);
    map_each(args, "caption", background.0[3] < 255, |image, _| {
        let source = image.to_rgba8();
        let (w, h) = source.dimensions();
        let size = fixed.unwrap_or_else(|| (w as f32 * 0.045).max(10.0));
        let padding = (size * 0.8).round() as u32;
        let max_width = (w as f32 - padding as f32 * 2.0).max(size);
        let lines = wrap(&font, size, &text, Some(max_width));
        let styled = Styled {
            font: &font,
            size,
            lines,
            align,
            stroke: 0,
        };
        let (mask, _) = styled.masks();
        let bar = mask.height + padding * 2;
        let mut canvas = RgbaImage::from_pixel(w, h + bar, background);
        let image_y = if at_top { bar } else { 0 };
        imageops::replace(&mut canvas, &source, 0, i64::from(image_y));
        let bar_y = if at_top { 0 } else { h };
        let x = match align {
            Align::Left => i64::from(padding),
            Align::Right => i64::from(w) - i64::from(mask.width) - i64::from(padding),
            Align::Center => (i64::from(w) - i64::from(mask.width)) / 2,
        };
        let y = i64::from(bar_y) + (i64::from(bar) - i64::from(mask.height)) / 2;
        paint(&mut canvas, &mask, x, y, color, 1.0);
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}

fn add_text(args: &Args) -> Result<Output> {
    let text = args.str("text")?.replace("\\n", "\n");
    let position = args.str("position")?.to_owned();
    let color = color_arg(args, "color", "white")?;
    let stroke_color = color_arg(args, "stroke_color", "black")?;
    let opacity = args.f64("opacity")? as f32 / 100.0;
    let stroke = args.uint("stroke")?;
    let font_name = args.str("font")?;
    let italic = args.bool("italic");
    let align = if position.ends_with("left") || position == "left" {
        Align::Left
    } else if position.ends_with("right") || position == "right" {
        Align::Right
    } else {
        Align::Center
    };
    let modern = if fonts::is_bundled(font_name) && !italic {
        None
    } else {
        Some(typeset::font_for(font_name, false, italic)?)
    };
    let font = face(font_name).font()?;
    map_each(args, "text", false, |image, _| {
        let mut canvas = image.to_rgba8();
        let (w, h) = canvas.dimensions();
        let size = args
            .opt_int("size")
            .map_or_else(|| (w as f32 * 0.06).max(10.0), |v| v as f32);
        let margin = args
            .opt_int("margin")
            .unwrap_or_else(|| i64::from(w.min(h) / 25));
        let max_width = args
            .opt_int("max_width")
            .map_or_else(|| (w as f32 - margin as f32 * 2.0).max(size), |v| v as f32);
        if let Some(fonts) = &modern {
            let block = fonts.layout(&text, size, Some(max_width));
            let mark = typeset::text_image(
                fonts,
                &block,
                typeset_align(align),
                color,
                (stroke > 0).then_some((stroke_color, stroke as f32)),
            );
            let (mut x, mut y) = place(&position, (w, h), mark.dimensions(), margin);
            if let Some(fx) = args.opt_int("x") {
                x = fx;
            }
            if let Some(fy) = args.opt_int("y") {
                y = fy;
            }
            overlay(&mut canvas, &mark, x, y, opacity);
            return Ok(DynamicImage::ImageRgba8(canvas));
        }
        let lines = wrap(&font, size, &text, Some(max_width));
        let styled = Styled {
            font: &font,
            size,
            lines,
            align,
            stroke,
        };
        let (fill, outline) = styled.masks();
        let (mut x, mut y) = place(&position, (w, h), (fill.width, fill.height), margin);
        if let Some(fx) = args.opt_int("x") {
            x = fx;
        }
        if let Some(fy) = args.opt_int("y") {
            y = fy;
        }
        if let Some(outline) = outline {
            paint(&mut canvas, &outline, x, y, stroke_color, opacity);
        }
        paint(&mut canvas, &fill, x, y, color, opacity);
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}

fn mask_image(mask: &Mask, color: Rgba<u8>) -> RgbaImage {
    RgbaImage::from_fn(mask.width, mask.height, |x, y| {
        Rgba([
            color.0[0],
            color.0[1],
            color.0[2],
            super::common::to_u8(mask.get(x, y) * f32::from(color.0[3])),
        ])
    })
}

fn rotate_mark(mark: &RgbaImage, degrees: f64) -> RgbaImage {
    if degrees == 0.0 {
        return mark.clone();
    }
    super::geometry::rotate_any(mark, -degrees, Rgba([0, 0, 0, 0]))
}

fn watermark(args: &Args) -> Result<Output> {
    let text = args.opt_str("text").map(str::to_owned);
    let logo = args.opt_path("logo");
    let logo_image = match (&text, &logo) {
        (Some(_), Some(_)) => return Err(invalid("give either `text` or `logo`, not both")),
        (None, None) => return Err(invalid("give watermark `text` or a `logo` image")),
        (None, Some(path)) => Some(load_rgba(path)?),
        (Some(_), None) => None,
    };
    let position = args.str("position")?.to_owned();
    let tiled = position == "tile";
    let opacity = args.f64("opacity")? as f32 / 100.0;
    let color = color_arg(args, "color", "white")?;
    let angle = args
        .opt_f64("angle")
        .unwrap_or(if tiled && text.is_some() { 30.0 } else { 0.0 });
    let bold = args
        .value("bold")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let modern = match args.opt_str("font") {
        Some(name) if text.is_some() => Some(typeset::font_for(name, bold, false)?),
        _ => None,
    };
    let font = if bold { Face::Bold } else { Face::Regular }.font()?;
    map_each(args, "watermarked", false, |image, _| {
        let mut canvas = image.to_rgba8();
        let (w, h) = canvas.dimensions();
        let margin = args
            .opt_int("margin")
            .unwrap_or_else(|| i64::from(w.min(h) * 3 / 100));
        let mark = match (&text, &logo_image) {
            (Some(text), _) => {
                let percent = args
                    .opt_f64("scale")
                    .unwrap_or(if tiled { 4.0 } else { 5.0 });
                let size = (w as f32 * percent as f32 / 100.0).max(8.0);
                if let Some(fonts) = &modern {
                    let block = fonts.layout(text, size, None);
                    if block.width() > w as f32 * 2.0 && !tiled {
                        return Err(invalid(
                            "the watermark text is far wider than the image; lower `scale`",
                        ));
                    }
                    let shadow = typeset::text_image(
                        fonts,
                        &block,
                        typeset::Align::Center,
                        Rgba([0, 0, 0, 90]),
                        None,
                    );
                    let fill =
                        typeset::text_image(fonts, &block, typeset::Align::Center, color, None);
                    let offset = (size / 24.0).ceil().max(1.0) as i64;
                    let mut composed =
                        RgbaImage::new(fill.width() + offset as u32, fill.height() + offset as u32);
                    overlay(&mut composed, &shadow, offset, offset, 1.0);
                    overlay(&mut composed, &fill, 0, 0, 1.0);
                    composed
                } else {
                    let lines = wrap(&font, size, text, None);
                    let (bw, _) = block_size(&font, size, &lines);
                    if bw > w as f32 * 2.0 && !tiled {
                        return Err(invalid(
                            "the watermark text is far wider than the image; lower `scale`",
                        ));
                    }
                    let styled = Styled {
                        font: &font,
                        size,
                        lines,
                        align: Align::Center,
                        stroke: 0,
                    };
                    let (mask, _) = styled.masks();
                    let shadow = mask_image(&mask, Rgba([0, 0, 0, 90]));
                    let fill = mask_image(&mask, color);
                    let offset = (size / 24.0).ceil().max(1.0) as i64;
                    let mut composed =
                        RgbaImage::new(fill.width() + offset as u32, fill.height() + offset as u32);
                    overlay(&mut composed, &shadow, offset, offset, 1.0);
                    overlay(&mut composed, &fill, 0, 0, 1.0);
                    composed
                }
            }
            (None, Some(logo)) => {
                let percent = args
                    .opt_f64("scale")
                    .unwrap_or(if tiled { 15.0 } else { 20.0 });
                let target_width = ((f64::from(w) * percent / 100.0).round() as u32).max(1);
                let target_height = ((f64::from(logo.height()) * f64::from(target_width)
                    / f64::from(logo.width()))
                .round() as u32)
                    .max(1);
                imageops::resize(logo, target_width, target_height, FilterType::Lanczos3)
            }
            (None, None) => return Err(invalid("nothing to watermark with")),
        };
        let mark = rotate_mark(&mark, angle);
        if tiled {
            let step_x = i64::from(mark.width()) + i64::from(mark.width() / 2).max(margin);
            let step_y = i64::from(mark.height()) + margin;
            let mut row = 0;
            let mut y = -i64::from(mark.height()) / 2;
            while y < i64::from(h) {
                let shift = if row % 2 == 0 { 0 } else { step_x / 2 };
                let mut x = -i64::from(mark.width()) / 2 - shift;
                while x < i64::from(w) {
                    overlay(&mut canvas, &mark, x, y, opacity);
                    x += step_x;
                }
                y += step_y;
                row += 1;
            }
        } else {
            let (x, y) = place(&position, (w, h), mark.dimensions(), margin);
            overlay(&mut canvas, &mark, x, y, opacity);
        }
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}
