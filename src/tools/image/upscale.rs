use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};

use super::common::{OUT_HELP, invalid, map_each, premultiply, to_u8, unpremultiply};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, flag, float, out};
use crate::{aliases, examples, params};

const MAX_PIXELS: u64 = 200_000_000;
const DENOISE_SIGMA: f32 = 10.0;
const SHARPEN_AMOUNT: f32 = 0.45;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-upscale",
            Category::Image,
            "Enlarge images 1.5 to 4 times with Lanczos resampling, light edge-preserving noise reduction first and gentle sharpening after; animations stay animated",
            params![
                super::INPUTS,
                float("scale", "How many times larger to make each side", 1.5, 4.0).default("2"),
                flag("denoise", "Smooth light noise before scaling, keeping edges").default("true"),
                flag("sharpen", "Sharpen after scaling with an unsharp mask (radius 1.2 x scale pixels, amount 45%)").default("true"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            image_upscale,
        )
        .examples(examples![
            example("Double the size of a photo", r##"{"input":["{photo}"],"output":"{out}/large.jpg"}"##).expect("width: 1600"),
            example("Enlarge 3 times without denoising", r##"{"input":["{image}"],"scale":3,"denoise":false,"output":"{out}/large.png"}"##).expect("width: 1920"),
        ])
        .writes()
        .aliases(aliases![
            alias("upscale-image", "Make an image larger while keeping it sharp"),
            alias("enlarge-image", "Enlarge a small image"),
        ]),
    ]
}

fn denoise(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    let weight_of = |difference: f32| {
        (-(difference * difference) / (2.0 * DENOISE_SIGMA * DENOISE_SIGMA)).exp()
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let center = image.get_pixel(x, y).0;
        let mut sums = [0f32; 4];
        let mut total = 0f32;
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                let nx = (i64::from(x) + dx).clamp(0, i64::from(w) - 1) as u32;
                let ny = (i64::from(y) + dy).clamp(0, i64::from(h) - 1) as u32;
                let pixel = image.get_pixel(nx, ny).0;
                let difference = (0..4)
                    .map(|channel| (f32::from(pixel[channel]) - f32::from(center[channel])).abs())
                    .fold(0.0, f32::max);
                let spatial = if dx == 0 && dy == 0 {
                    1.0
                } else if dx == 0 || dy == 0 {
                    0.6
                } else {
                    0.36
                };
                let weight = spatial * weight_of(difference);
                for (sum, value) in sums.iter_mut().zip(pixel) {
                    *sum += weight * f32::from(value);
                }
                total += weight;
            }
        }
        Rgba(sums.map(|sum| to_u8(sum / total)))
    })
}

fn sharpen(image: &RgbaImage, radius: f32) -> RgbaImage {
    let blurred = imageops::fast_blur(image, radius);
    let mut out = image.clone();
    for (pixel, soft) in out.pixels_mut().zip(blurred.pixels()) {
        for channel in 0..3 {
            let value = f32::from(pixel.0[channel]);
            let detail = value - f32::from(soft.0[channel]);
            pixel.0[channel] = to_u8(value + SHARPEN_AMOUNT * detail).min(pixel.0[3]);
        }
    }
    out
}

pub fn upscale(image: &RgbaImage, scale: f64, smooth: bool, crisp: bool) -> RgbaImage {
    let (w, h) = image.dimensions();
    let width = ((f64::from(w) * scale).round() as u32).max(1);
    let height = ((f64::from(h) * scale).round() as u32).max(1);
    let mut working = premultiply(image);
    if smooth {
        working = denoise(&working);
    }
    let mut out = imageops::resize(&working, width, height, FilterType::Lanczos3);
    if crisp {
        out = sharpen(&out, (1.2 * scale) as f32);
    }
    unpremultiply(&mut out);
    out
}

pub fn oversized(width: u32, height: u32, scale: f64) -> Option<(u64, u64)> {
    let w = (f64::from(width) * scale).round() as u64;
    let h = (f64::from(height) * scale).round() as u64;
    (w * h > MAX_PIXELS).then_some((w, h))
}

fn image_upscale(args: &Args) -> Result<Output> {
    let scale = args.f64("scale")?;
    let smooth = args.bool("denoise");
    let crisp = args.bool("sharpen");
    map_each(args, "upscaled", false, |image, input| {
        if let Some((width, height)) = oversized(image.width(), image.height(), scale) {
            return Err(invalid(format!(
                "{} would be {width}x{height} pixels after upscaling, more than {} megapixels; choose a smaller `scale`",
                input.display(),
                MAX_PIXELS / 1_000_000
            )));
        }
        Ok(DynamicImage::ImageRgba8(upscale(
            &image.to_rgba8(),
            scale,
            smooth,
            crisp,
        )))
    })
}
