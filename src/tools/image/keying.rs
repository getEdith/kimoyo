use std::collections::VecDeque;
use std::path::Path;

use anyhow::Result;
use image::{DynamicImage, GrayImage, Luma, Rgba, RgbaImage};

use super::common::{OUT_HELP, color_arg, hex, invalid, luma, map_each, over, parse_color, to_u8};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "remove-background",
            Category::Image,
            "Remove an image's background: key out a flat color picked from the edges (or yours) with soft, feathered edges, or on macOS cut out people, pets and objects with Apple's on-device Vision; keep the cut-out on transparency, white, a color or the blurred original",
            params![
                super::INPUTS,
                short("color", "Background color to remove (default: detected from the image border)").len(1, 32).optional(),
                float("tolerance", "How different a pixel may be from the background color and still be removed, in percent", 0.0, 100.0).default("12"),
                float("feather", "Width of the soft transition band, in percent of color distance", 0.0, 50.0).default("6"),
                choice("mode", "connected removes only background touching the edges; global removes the color everywhere; subject finds the main subject with Apple's Vision and needs macOS", &["connected", "global", "subject"]).default("connected"),
                choice("fill", "What goes behind the cut-out: transparency, white, `fill_color` or the original image blurred", &["transparent", "white", "color", "blur"]).default("transparent"),
                short("fill_color", "Background color for fill=color").len(1, 32).default("#4A90E2"),
                flag("trim", "Crop to the cut-out afterwards (subject mode keeps a 2% margin)"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            remove_background,
        )
        .examples(examples![
            example("Detect and remove a flat background", r##"{"input":["{scan}"],"output":"{out}/cut.png"}"##).expect("format: png"),
            example("Remove an exact color and trim", r##"{"input":["{greenscreen}"],"color":"#00b140","trim":true,"output":"{out}/subject.png"}"##).expect("width: 120"),
            example("Put the cut-out on white", r##"{"input":["{greenscreen}"],"color":"#00b140","fill":"white","output":"{out}/white.jpg"}"##).expect("format: jpeg"),
        ])
        .writes()
        .aliases(aliases![
            alias("remove-white-background", "Make white backgrounds transparent").preset(&[("color", "white"), ("mode", "global")]),
            alias("cut-out-subject", "Cut the main subject out of a photo on macOS").preset(&[("mode", "subject")]),
        ]),
        Tool::new(
            "green-screen-remover",
            Category::Image,
            "Remove a green or blue screen (chroma key) with soft edges and color spill suppression",
            params![
                super::INPUTS,
                choice("key", "Screen color; custom uses `color`", &["green", "blue", "custom"]).default("green"),
                short("color", "Exact screen color for key=custom, for example #00b140").len(1, 32).optional(),
                float("tolerance", "How much of the screen color to remove: higher also removes weaker, shadowed screen areas, in percent", 1.0, 99.0).default("50"),
                float("softness", "Width of the semi-transparent edge band, in percent", 0.0, 50.0).default("25"),
                float("spill", "How strongly to remove the screen's color cast from the subject, in percent", 0.0, 100.0).default("60"),
                out(OUT_HELP),
            ],
            green_screen,
        )
        .examples(examples![
            example("Key out a green screen", r##"{"input":["{greenscreen}"],"output":"{out}/keyed.png"}"##).expect("width: 320"),
            example("Custom key color with strong spill removal", r##"{"input":["{greenscreen}"],"key":"custom","color":"#00b140","spill":80,"softness":10,"output":"{out}/custom.png"}"##).expect("format: png"),
        ])
        .writes(),
        Tool::new(
            "signature-extractor",
            Category::Business,
            "Lift a handwritten signature off a photo or scan onto a transparent background, cropped tight",
            params![
                super::INPUTS,
                int("threshold", "Brightness below which a pixel counts as ink (default: automatic)", 1, 254).optional(),
                short("color", "Recolor the ink, for example #000000 or #1a3a8f (default: keep the ink's own color)").len(1, 32).optional(),
                int("padding", "Transparent margin kept around the signature in pixels", 0, 500).default("12"),
                flag("no_trim", "Keep the full canvas instead of cropping to the signature"),
                out(OUT_HELP),
            ],
            signature_extractor,
        )
        .examples(examples![
            example("Lift a signature off paper", r##"{"input":["{scan}"],"output":"{out}/signature.png"}"##).expect("format: png"),
            example("Recolor the ink blue", r##"{"input":["{scan}"],"color":"#1a3a8f","padding":4,"output":"{out}/blue.png"}"##).expect("format: png"),
        ])
        .writes(),
    ]
}

fn distance(a: Rgba<u8>, b: Rgba<u8>) -> f32 {
    let dr = f32::from(a.0[0]) - f32::from(b.0[0]);
    let dg = f32::from(a.0[1]) - f32::from(b.0[1]);
    let db = f32::from(a.0[2]) - f32::from(b.0[2]);
    (dr * dr + dg * dg + db * db).sqrt() / (255.0 * 3f32.sqrt()) * 100.0
}

pub fn border_color(image: &RgbaImage) -> Rgba<u8> {
    let (w, h) = image.dimensions();
    let mut channels: [Vec<u8>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut push = |pixel: &Rgba<u8>| {
        for (index, list) in channels.iter_mut().enumerate() {
            list.push(pixel.0[index]);
        }
    };
    for x in 0..w {
        push(image.get_pixel(x, 0));
        push(image.get_pixel(x, h - 1));
    }
    for y in 0..h {
        push(image.get_pixel(0, y));
        push(image.get_pixel(w - 1, y));
    }
    let mut out = [0u8, 0, 0, 255];
    for (index, list) in channels.iter_mut().enumerate() {
        list.sort_unstable();
        out[index] = list.get(list.len() / 2).copied().unwrap_or(0);
    }
    Rgba(out)
}

fn ramp(value: f32, start: f32, width: f32) -> f32 {
    if width <= 0.0 {
        if value <= start { 0.0 } else { 1.0 }
    } else {
        ((value - start) / width).clamp(0.0, 1.0)
    }
}

fn decontaminate(pixel: &mut Rgba<u8>, background: Rgba<u8>, alpha: f32) {
    if alpha <= 0.0 || alpha >= 1.0 {
        return;
    }
    for channel in 0..3 {
        let observed = f32::from(pixel.0[channel]);
        let bg = f32::from(background.0[channel]);
        pixel.0[channel] = to_u8((observed - (1.0 - alpha) * bg) / alpha);
    }
}

pub fn alpha_bounds(image: &RgbaImage, padding: u32) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = image.dimensions();
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel.0[3] > 8 {
            bounds = Some(match bounds {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    let (x0, y0, x1, y1) = bounds?;
    let x0 = x0.saturating_sub(padding);
    let y0 = y0.saturating_sub(padding);
    let x1 = (x1 + padding).min(w - 1);
    let y1 = (y1 + padding).min(h - 1);
    Some((x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

pub fn trim(image: &RgbaImage, padding: u32) -> Option<RgbaImage> {
    let (x, y, w, h) = alpha_bounds(image, padding)?;
    Some(image::imageops::crop_imm(image, x, y, w, h).to_image())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Transparent,
    Solid(Rgba<u8>),
    Blur,
}

impl Fill {
    fn from_args(args: &Args) -> Result<Self> {
        Ok(match args.str("fill")? {
            "white" => Self::Solid(Rgba([255, 255, 255, 255])),
            "color" => Self::Solid(color_arg(args, "fill_color", "#4A90E2")?),
            "blur" => Self::Blur,
            _ => Self::Transparent,
        })
    }

    fn apply(self, original: &RgbaImage, cut: RgbaImage) -> RgbaImage {
        let mut base = match self {
            Self::Transparent => return cut,
            Self::Solid(color) => RgbaImage::from_pixel(cut.width(), cut.height(), color),
            Self::Blur => {
                let sigma = original.width().max(original.height()) as f32 * 0.02;
                if sigma < 0.5 {
                    original.clone()
                } else {
                    image::imageops::fast_blur(original, sigma)
                }
            }
        };
        for (below, top) in base.pixels_mut().zip(cut.pixels()) {
            *below = over(*below, *top);
        }
        base
    }
}

fn subject_bounds(mask: &GrayImage) -> Option<(u32, u32, u32, u32)> {
    let (full_w, full_h) = mask.dimensions();
    let longest = full_w.max(full_h);
    let small = if longest > 512 {
        let scale = 512.0 / f64::from(longest);
        let w = ((f64::from(full_w) * scale).round() as u32).max(1);
        let h = ((f64::from(full_h) * scale).round() as u32).max(1);
        image::imageops::resize(mask, w, h, image::imageops::FilterType::Triangle)
    } else {
        mask.clone()
    };
    let (w, h) = small.dimensions();
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in small.enumerate_pixels() {
        if pixel.0[0] > 127 {
            found = Some(match found {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    let (min_x, min_y, max_x, max_y) = found?;
    let pad = 0.02;
    let (w, h) = (f64::from(w), f64::from(h));
    let x = (f64::from(min_x) / w - pad).max(0.0);
    let y = (f64::from(min_y) / h - pad).max(0.0);
    let width = (f64::from(max_x - min_x + 1) / w + pad * 2.0).min(1.0 - x);
    let height = (f64::from(max_y - min_y + 1) / h + pad * 2.0).min(1.0 - y);
    let px = ((x * f64::from(full_w)).round() as u32).min(full_w - 1);
    let py = ((y * f64::from(full_h)).round() as u32).min(full_h - 1);
    let pw = ((width * f64::from(full_w)).round() as u32).clamp(1, full_w - px);
    let ph = ((height * f64::from(full_h)).round() as u32).clamp(1, full_h - py);
    Some((px, py, pw, ph))
}

type Cut = (RgbaImage, Option<(u32, u32, u32, u32)>);

fn subject_cut(original: &RgbaImage, input: &Path) -> Result<Cut> {
    let Some(mask) = super::vision::subject_mask(original)? else {
        return Err(invalid(format!(
            "No clear subject was found in {}.",
            input.file_name().map_or_else(
                || input.display().to_string(),
                |name| name.to_string_lossy().into_owned()
            )
        )));
    };
    let mut cut = original.clone();
    for (pixel, level) in cut.pixels_mut().zip(mask.pixels()) {
        pixel.0[3] = ((u16::from(pixel.0[3]) * u16::from(level.0[0]) + 127) / 255) as u8;
    }
    let bounds = subject_bounds(&mask);
    Ok((cut, bounds))
}

fn remove_background(args: &Args) -> Result<Output> {
    let subject = args.str("mode")? == "subject";
    if subject {
        super::vision::require("Subject detection")?;
        if args.has("color") {
            return Err(invalid(
                "`color` picks the color to key out and does not apply to mode=subject",
            ));
        }
    }
    let fixed = args.opt_str("color").map(parse_color).transpose()?;
    let tolerance = args.f64("tolerance")? as f32;
    let feather = args.f64("feather")? as f32;
    let connected = args.str("mode")? == "connected";
    let do_trim = args.bool("trim");
    let fill = Fill::from_args(args)?;
    map_each(args, "nobg", fill == Fill::Transparent, |image, input| {
        let original = image.to_rgba8();
        let (cut, bounds) = if subject {
            subject_cut(&original, input)?
        } else {
            let cut = key_out(&original, fixed, tolerance, feather, connected, input)?;
            let bounds = alpha_bounds(&cut, 0);
            (cut, bounds)
        };
        let mut result = fill.apply(&original, cut);
        if do_trim {
            if let Some((x, y, w, h)) = bounds {
                result = image::imageops::crop_imm(&result, x, y, w, h).to_image();
            }
        }
        Ok(DynamicImage::ImageRgba8(result))
    })
}

fn key_out(
    original: &RgbaImage,
    fixed: Option<Rgba<u8>>,
    tolerance: f32,
    feather: f32,
    connected: bool,
    input: &Path,
) -> Result<RgbaImage> {
    let mut rgba = original.clone();
    let (w, h) = rgba.dimensions();
    let background = fixed.unwrap_or_else(|| border_color(&rgba));
    let limit = tolerance + feather;
    let alpha_of = |pixel: Rgba<u8>| ramp(distance(pixel, background), tolerance, feather);
    let mut region = vec![!connected; (w * h) as usize];
    if connected {
        let mut queue = VecDeque::new();
        let seed = |x: u32, y: u32, region: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32)>| {
            let index = (y * w + x) as usize;
            if region.get(index) == Some(&false)
                && distance(*rgba.get_pixel(x, y), background) < limit.max(0.5)
            {
                if let Some(cell) = region.get_mut(index) {
                    *cell = true;
                }
                queue.push_back((x, y));
            }
        };
        for x in 0..w {
            seed(x, 0, &mut region, &mut queue);
            seed(x, h - 1, &mut region, &mut queue);
        }
        for y in 0..h {
            seed(0, y, &mut region, &mut queue);
            seed(w - 1, y, &mut region, &mut queue);
        }
        while let Some((x, y)) = queue.pop_front() {
            if x > 0 {
                seed(x - 1, y, &mut region, &mut queue);
            }
            if y > 0 {
                seed(x, y - 1, &mut region, &mut queue);
            }
            if x + 1 < w {
                seed(x + 1, y, &mut region, &mut queue);
            }
            if y + 1 < h {
                seed(x, y + 1, &mut region, &mut queue);
            }
        }
    }
    let mut removed = 0u64;
    for (index, pixel) in rgba.pixels_mut().enumerate() {
        if !region.get(index).copied().unwrap_or(false) {
            continue;
        }
        let alpha = alpha_of(*pixel);
        if alpha < 1.0 {
            decontaminate(pixel, background, alpha);
            pixel.0[3] = to_u8(f32::from(pixel.0[3]) * alpha);
            if alpha <= 0.0 {
                removed += 1;
            }
        }
    }
    if removed == 0 {
        return Err(anyhow::anyhow!(
            "no background matching {} was found in {}; raise `tolerance` or pass `color`",
            hex(background),
            input.display()
        ));
    }
    Ok(rgba)
}

fn chroma(pixel: Rgba<u8>) -> (f32, f32) {
    let r = f32::from(pixel.0[0]);
    let g = f32::from(pixel.0[1]);
    let b = f32::from(pixel.0[2]);
    let cb = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
    let cr = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    (cb, cr)
}

fn dominance(pixel: Rgba<u8>, channel: usize) -> f32 {
    let others = (0..3)
        .filter(|other| *other != channel)
        .map(|other| f32::from(pixel.0[other]))
        .fold(0.0, f32::max);
    f32::from(pixel.0[channel]) - others
}

fn green_screen(args: &Args) -> Result<Output> {
    let mode = args.str("key")?.to_owned();
    let key = match mode.as_str() {
        "blue" => Rgba([0, 71, 187, 255]),
        "custom" => parse_color(
            args.opt_str("color")
                .ok_or_else(|| invalid("key=custom needs a `color`"))?,
        )?,
        _ => Rgba([0, 177, 64, 255]),
    };
    if mode != "custom" && args.has("color") {
        return Err(invalid("`color` only applies with key=custom"));
    }
    let clear_from = 1.0 - args.f64("tolerance")? as f32 / 100.0;
    let softness = args.f64("softness")? as f32 / 100.0;
    let spill = args.f64("spill")? as f32 / 100.0;
    let dominant = match mode.as_str() {
        "green" => 1,
        "blue" => 2,
        _ if key.0[1] >= key.0[0] && key.0[1] >= key.0[2] => 1,
        _ if key.0[2] >= key.0[0] => 2,
        _ => 0,
    };
    let (kb, kr) = chroma(key);
    let key_strength = kb.hypot(kr);
    if mode == "custom" && key_strength < 8.0 {
        return Err(invalid(format!(
            "{} is too close to gray to use as a chroma key; use remove-background instead",
            hex(key)
        )));
    }
    let key_dominance = dominance(key, dominant).max(1.0);
    map_each(args, "keyed", true, |image, _| {
        let mut rgba = image.to_rgba8();
        for pixel in rgba.pixels_mut() {
            let score = if mode == "custom" {
                let (cb, cr) = chroma(*pixel);
                let along = (cb * kb + cr * kr) / (key_strength * key_strength);
                let across = (cb - along * kb).hypot(cr - along * kr) / key_strength;
                along - across
            } else {
                dominance(*pixel, dominant) / key_dominance
            };
            let alpha = 1.0 - ramp(score, clear_from - softness, softness);
            if spill > 0.0 && alpha > 0.0 {
                let excess = dominance(*pixel, dominant);
                if excess > 0.0 {
                    let value = f32::from(pixel.0[dominant]);
                    pixel.0[dominant] = to_u8(value - excess * spill);
                }
            }
            pixel.0[3] = to_u8(f32::from(pixel.0[3]) * alpha);
        }
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}

fn ink_range(gray: &GrayImage) -> (f32, f32) {
    let level = imageproc::contrast::otsu_level(gray);
    let mut sums = [0f64; 2];
    let mut counts = [0f64; 2];
    for pixel in gray.pixels() {
        let class = usize::from(pixel.0[0] > level);
        sums[class] += f64::from(pixel.0[0]);
        counts[class] += 1.0;
    }
    let ink = if counts[0] > 0.0 {
        sums[0] / counts[0]
    } else {
        0.0
    };
    let paper = if counts[1] > 0.0 {
        sums[1] / counts[1]
    } else {
        255.0
    };
    let gap = (paper - ink).max(4.0);
    ((ink + gap * 0.2) as f32, (paper - gap * 0.25) as f32)
}

fn signature_extractor(args: &Args) -> Result<Output> {
    let fixed = args.opt_int("threshold").map(|v| v as f32);
    let recolor = args.opt_str("color").map(parse_color).transpose()?;
    let padding = args.uint("padding")?;
    let keep_canvas = args.bool("no_trim");
    map_each(args, "signature", true, |image, input| {
        let mut rgba = super::common::flatten(&image.to_rgba8(), Rgba([255, 255, 255, 255]));
        let gray = GrayImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            Luma([to_u8(luma(*rgba.get_pixel(x, y)))])
        });
        let (solid, clear) = match fixed {
            Some(threshold) => (threshold - 10.0, threshold + 10.0),
            None => ink_range(&gray),
        };
        let mut ink_pixels = 0u64;
        for (pixel, level) in rgba.pixels_mut().zip(gray.pixels()) {
            let l = f32::from(level.0[0]);
            let alpha = ((clear - l) / (clear - solid).max(1.0)).clamp(0.0, 1.0);
            if alpha > 0.5 {
                ink_pixels += 1;
            }
            let paper = Rgba([255, 255, 255, 255]);
            decontaminate(pixel, paper, alpha);
            if let Some(color) = recolor {
                pixel.0[0] = color.0[0];
                pixel.0[1] = color.0[1];
                pixel.0[2] = color.0[2];
            }
            pixel.0[3] = to_u8(alpha * 255.0);
        }
        let total = u64::from(rgba.width()) * u64::from(rgba.height());
        if ink_pixels == 0 || ink_pixels * 2 > total {
            return Err(anyhow::anyhow!(
                "could not separate ink from paper in {}; try setting `threshold`",
                input.display()
            ));
        }
        if !keep_canvas {
            if let Some(trimmed) = trim(&rgba, padding) {
                rgba = trimmed;
            }
        }
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}
