use std::fmt::Write as _;

use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};
use serde_json::json;

use super::common::{OUT_HELP, color_arg, invalid, load_rgba, luma, map_each, to_u8};
use super::filters::blur_rgba;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, list, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-pixelate",
            Category::Image,
            "Pixelate whole images into large square blocks",
            params![
                super::INPUTS,
                int("block", "Block size in pixels", 2, 1_000).default("16"),
                out(OUT_HELP),
            ],
            image_pixelate,
        )
        .examples(examples![
            example("20 pixel blocks", r##"{"input":["{image}"],"block":20,"output":"{out}/pixelated.png"}"##).expect("width: 640"),
        ])
        .writes(),
        Tool::new(
            "pixel-art",
            Category::Image,
            "Turn images into pixel art with chunky pixels and a limited color palette",
            params![
                super::INPUTS,
                int("block", "Size of each art pixel in output pixels", 2, 256).default("8"),
                int("colors", "Number of palette colors", 2, 256).default("16"),
                flag(
                    "small",
                    "Output one pixel per block instead of the scaled-up image"
                ),
                out(OUT_HELP),
            ],
            pixel_art,
        )
        .examples(examples![
            example("Chunky 12 color art", r##"{"input":["{photo}"],"block":10,"colors":12,"output":"{out}/pixel.png"}"##).expect("width: 800"),
            example("One pixel per block, for sprites", r##"{"input":["{image}"],"block":8,"colors":16,"small":true,"output":"{out}/sprite.png"}"##).expect("height: 50"),
        ])
        .writes()
        .aliases(aliases![alias(
            "pixel-art-maker",
            "Make pixel art from any picture"
        )]),
        Tool::new(
            "halftone",
            Category::Image,
            "Recreate images as a halftone dot pattern, in black and white or color",
            params![
                super::INPUTS,
                int("cell", "Dot grid spacing in pixels", 3, 200).default("10"),
                float("angle", "Grid angle in degrees", 0.0, 90.0).default("45"),
                choice(
                    "mode",
                    "Black dots on white, or dots in each area's color",
                    &["mono", "color"]
                )
                .default("mono"),
                short("background", "Paper color")
                    .len(1, 32)
                    .default("white"),
                out(OUT_HELP),
            ],
            halftone,
        )
        .examples(examples![
            example("Black and white dots", r##"{"input":["{image}"],"cell":8,"output":"{out}/halftone.png"}"##).expect("width: 640"),
            example("Color dots at 15 degrees", r##"{"input":["{photo}"],"mode":"color","cell":12,"angle":15,"output":"{out}/dots.jpg"}"##).expect("format: jpeg"),
        ])
        .writes()
        .aliases(aliases![alias(
            "halftone-generator",
            "Make halftone dot art from images"
        )]),
        Tool::new(
            "image-redact",
            Category::Image,
            "Hide sensitive areas of images with solid boxes, pixelation or blur",
            params![
                super::INPUTS,
                list(
                    "regions",
                    "Rectangles to hide as x,y,width,height in pixels, for example 10,20,200,40"
                )
                .len(1, 100)
                .item_len(48),
                choice(
                    "style",
                    "How to hide each region",
                    &["box", "pixelate", "blur"]
                )
                .default("box"),
                short("color", "Box color").len(1, 32).default("black"),
                int("strength", "Pixel block size or blur radius", 2, 200).default("16"),
                out(OUT_HELP),
            ],
            image_redact,
        )
        .examples(examples![
            example("Black box over an area", r##"{"input":["{image}"],"regions":["200,120,240,160"],"output":"{out}/redacted.png"}"##).expect("width: 640"),
            example("Pixelate two areas", r##"{"input":["{photo}"],"regions":["100,100,200,80","400,300,120,120"],"style":"pixelate","strength":12,"output":"{out}/hidden.jpg"}"##).expect("height: 600"),
            example("Blur a strip", r##"{"input":["{image}"],"regions":["0,0,640,60"],"style":"blur","strength":10,"output":"{out}/blurred.png"}"##).expect("format: png"),
        ])
        .writes(),
        Tool::new(
            "image-to-ascii",
            Category::Image,
            "Turn an image into ASCII art as plain text, Unicode shade blocks or colored HTML",
            params![
                super::INPUT,
                int("columns", "Characters per line", 10, 400).default("100"),
                choice("style", "Output style", &["plain", "blocks", "html"]).default("plain"),
                flag(
                    "invert",
                    "Use dense characters for light areas, for light text on dark backgrounds"
                ),
            ],
            image_to_ascii,
        )
        .examples(examples![
            example("60 column ASCII art", r##"{"input":"{image}","columns":60}"##).expect("\"rows\":19"),
            example("Unicode shade blocks", r##"{"input":"{alpha}","columns":40,"style":"blocks"}"##).expect("▒"),
            example("Colored HTML", r##"{"input":"{photo}","columns":40,"style":"html"}"##).expect("<pre"),
        ]),
    ]
}

fn pixelate_region(image: &mut RgbaImage, x0: u32, y0: u32, width: u32, height: u32, block: u32) {
    let x1 = (x0 + width).min(image.width());
    let y1 = (y0 + height).min(image.height());
    let mut by = y0;
    while by < y1 {
        let bh = block.min(y1 - by);
        let mut bx = x0;
        while bx < x1 {
            let bw = block.min(x1 - bx);
            let mut sum = [0u64; 4];
            for y in by..by + bh {
                for x in bx..bx + bw {
                    let pixel = image.get_pixel(x, y);
                    let alpha = u64::from(pixel.0[3]);
                    for channel in 0..3 {
                        sum[channel] += u64::from(pixel.0[channel]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = u64::from(bw * bh);
            let channel = |index: usize| {
                sum[index]
                    .checked_div(sum[3])
                    .map_or(0, |value| value as u8)
            };
            let average = Rgba([channel(0), channel(1), channel(2), (sum[3] / count) as u8]);
            for y in by..by + bh {
                for x in bx..bx + bw {
                    image.put_pixel(x, y, average);
                }
            }
            bx += bw;
        }
        by += bh;
    }
}

fn image_pixelate(args: &Args) -> Result<Output> {
    let block = args.uint("block")?;
    map_each(args, "pixelated", false, |image, _| {
        let mut rgba = image.to_rgba8();
        let (w, h) = rgba.dimensions();
        pixelate_region(&mut rgba, 0, 0, w, h, block);
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}

fn pixel_art(args: &Args) -> Result<Output> {
    let block = args.uint("block")?;
    let colors = args.usize("colors")?;
    let small = args.bool("small");
    map_each(args, "pixel-art", false, |image, _| {
        let (w, h) = (image.width(), image.height());
        let sw = w.div_ceil(block).max(1);
        let sh = h.div_ceil(block).max(1);
        let mut tiny = image.resize_exact(sw, sh, FilterType::Triangle).to_rgba8();
        let quant = color_quant::NeuQuant::new(10, colors, tiny.as_raw());
        let palette = quant.color_map_rgba();
        for pixel in tiny.pixels_mut() {
            let index = quant.index_of(&pixel.0) * 4;
            if let Some([r, g, b, a]) = palette
                .get(index..index + 4)
                .map(|s| [s[0], s[1], s[2], s[3]])
            {
                *pixel = Rgba([r, g, b, a]);
            }
        }
        Ok(if small {
            DynamicImage::ImageRgba8(tiny)
        } else {
            let big = imageops::resize(&tiny, sw * block, sh * block, FilterType::Nearest);
            DynamicImage::ImageRgba8(imageops::crop_imm(&big, 0, 0, w, h).to_image())
        })
    })
}

fn halftone(args: &Args) -> Result<Output> {
    let cell = args.uint("cell")? as f32;
    let angle = (args.f64("angle")? as f32).to_radians();
    let color_mode = args.str("mode")? == "color";
    let paper = color_arg(args, "background", "white")?;
    map_each(args, "halftone", false, |image, _| {
        let source = blur_rgba(&image.to_rgba8(), cell / 3.0);
        let (w, h) = source.dimensions();
        let (sin, cos) = angle.sin_cos();
        let mut out = RgbaImage::from_pixel(w, h, paper);
        let samples = 3;
        for (x, y, pixel) in out.enumerate_pixels_mut() {
            let mut coverage = 0.0;
            let mut ink = [0.0f32; 3];
            for sy in 0..samples {
                for sx in 0..samples {
                    let px = x as f32 + (sx as f32 + 0.5) / samples as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / samples as f32;
                    let u = px * cos + py * sin;
                    let v = -px * sin + py * cos;
                    let cu = ((u / cell).floor() + 0.5) * cell;
                    let cv = ((v / cell).floor() + 0.5) * cell;
                    let cx = cu * cos - cv * sin;
                    let cy = cu * sin + cv * cos;
                    let sample = *source.get_pixel(
                        (cx.max(0.0) as u32).min(w - 1),
                        (cy.max(0.0) as u32).min(h - 1),
                    );
                    let darkness = 1.0 - luma(sample) / 255.0;
                    let darkness = if color_mode {
                        let max = sample.0[..3].iter().copied().max().unwrap_or(0);
                        let min = sample.0[..3].iter().copied().min().unwrap_or(0);
                        darkness.max(f32::from(max - min) / 255.0)
                    } else {
                        darkness
                    };
                    let radius = dot_radius(cell, darkness);
                    if (u - cu).hypot(v - cv) <= radius {
                        coverage += 1.0;
                        for channel in 0..3 {
                            ink[channel] += f32::from(sample.0[channel]);
                        }
                    }
                }
            }
            if coverage > 0.0 {
                let amount = coverage / (samples * samples) as f32;
                let color = if color_mode {
                    Rgba([
                        to_u8(ink[0] / coverage),
                        to_u8(ink[1] / coverage),
                        to_u8(ink[2] / coverage),
                        255,
                    ])
                } else {
                    Rgba([0, 0, 0, 255])
                };
                *pixel = super::common::blend(*pixel, color, amount);
            }
        }
        Ok(DynamicImage::ImageRgba8(out))
    })
}

fn dot_radius(cell: f32, darkness: f32) -> f32 {
    let quarter = std::f32::consts::FRAC_PI_4;
    if darkness <= quarter {
        cell * (darkness / std::f32::consts::PI).sqrt()
    } else {
        let t = (darkness - quarter) / (1.0 - quarter);
        cell * (0.5 + t * (std::f32::consts::FRAC_1_SQRT_2 - 0.5))
    }
}

fn parse_region(raw: &str) -> Result<(u32, u32, u32, u32)> {
    let parts: Vec<u32> = raw
        .split(',')
        .map(|part| part.trim().parse::<u32>())
        .collect::<Result<_, _>>()
        .map_err(|_| {
            invalid(format!(
                "region `{raw}` must be four whole numbers x,y,width,height"
            ))
        })?;
    match parts.as_slice() {
        [x, y, w, h] if *w > 0 && *h > 0 => Ok((*x, *y, *w, *h)),
        _ => Err(invalid(format!(
            "region `{raw}` must be x,y,width,height with a positive width and height"
        ))),
    }
}

fn image_redact(args: &Args) -> Result<Output> {
    let regions = args
        .strings("regions")
        .iter()
        .map(|raw| parse_region(raw))
        .collect::<Result<Vec<_>>>()?;
    let style = args.str("style")?.to_owned();
    let color = color_arg(args, "color", "black")?;
    let strength = args.uint("strength")?;
    map_each(args, "redacted", false, |image, input| {
        let mut rgba = image.to_rgba8();
        let (w, h) = rgba.dimensions();
        for (x, y, rw, rh) in &regions {
            if *x >= w || *y >= h {
                return Err(invalid(format!(
                    "region {x},{y},{rw},{rh} lies outside {} ({w}x{h})",
                    input.display()
                )));
            }
            let rw = (*rw).min(w - x);
            let rh = (*rh).min(h - y);
            match style.as_str() {
                "pixelate" => pixelate_region(&mut rgba, *x, *y, rw, rh, strength),
                "blur" => {
                    let pad = strength * 3;
                    let px = x.saturating_sub(pad);
                    let py = y.saturating_sub(pad);
                    let pw = (x + rw + pad).min(w) - px;
                    let ph = (y + rh + pad).min(h) - py;
                    let patch = imageops::crop_imm(&rgba, px, py, pw, ph).to_image();
                    let blurred = blur_rgba(&patch, strength as f32);
                    let inner = imageops::crop_imm(&blurred, x - px, y - py, rw, rh).to_image();
                    imageops::replace(&mut rgba, &inner, i64::from(*x), i64::from(*y));
                }
                _ => {
                    let solid = Rgba([color.0[0], color.0[1], color.0[2], 255]);
                    for yy in *y..y + rh {
                        for xx in *x..x + rw {
                            rgba.put_pixel(xx, yy, solid);
                        }
                    }
                }
            }
        }
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}

const RAMP: &[char] = &[' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
const SHADES: &[char] = &[' ', '░', '▒', '▓', '█'];

fn image_to_ascii(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let columns = args.uint("columns")?;
    let style = args.str("style")?;
    let invert = args.bool("invert");
    let image = super::common::flatten(&load_rgba(&path)?, Rgba([255, 255, 255, 255]));
    let rows = ((f64::from(image.height()) / f64::from(image.width()) * f64::from(columns) * 0.5)
        .round() as u32)
        .max(1);
    let small = imageops::resize(&image, columns, rows, FilterType::Triangle);
    let ramp = if style == "blocks" { SHADES } else { RAMP };
    let mut text = String::new();
    if style == "html" {
        text.push_str(
            "<pre style=\"font-family:monospace;font-size:8px;line-height:1;background:#fff\">\n",
        );
    }
    for y in 0..rows {
        for x in 0..columns {
            let pixel = *small.get_pixel(x, y);
            let mut darkness = 1.0 - luma(pixel) / 255.0;
            if invert {
                darkness = 1.0 - darkness;
            }
            let index = ((darkness * (ramp.len() - 1) as f32).round() as usize).min(ramp.len() - 1);
            let c = ramp.get(index).copied().unwrap_or(' ');
            if style == "html" {
                let glyph = match c {
                    ' ' => "&nbsp;".to_owned(),
                    other => other.to_string(),
                };
                let [r, g, b, _] = pixel.0;
                let _ = write!(
                    text,
                    "<span style=\"color:#{r:02x}{g:02x}{b:02x}\">{glyph}</span>"
                );
            } else {
                text.push(c);
            }
        }
        if style != "html" {
            while text.ends_with(' ') {
                text.pop();
            }
        }
        text.push('\n');
    }
    if style == "html" {
        text.push_str("</pre>\n");
    }
    let mut data = json!({ "result": text, "columns": columns, "rows": rows, "style": style });
    super::animation::attach(
        &mut data,
        super::animation::still_warnings([path.as_path()]),
    );
    Ok(Output::with(text, data))
}
