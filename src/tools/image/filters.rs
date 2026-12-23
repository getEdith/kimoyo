use anyhow::Result;
use image::imageops;
use image::{DynamicImage, GrayImage, Luma, Rgba, RgbaImage};
use rand::rngs::StdRng;
use rand::{Rng as _, SeedableRng as _};

use super::common::{OUT_HELP, invalid, luma, map_each, parse_color, to_u8};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, int, out, short};
use crate::{aliases, examples, params};

const FILTERS: &[&str] = &[
    "grayscale",
    "sepia",
    "invert",
    "posterize",
    "threshold",
    "emboss",
    "edges",
    "sketch",
    "solarize",
    "blur",
    "sharpen",
    "gamma",
    "hue",
    "vignette",
    "grain",
    "colorize",
    "duotone",
];

const OPTIONAL: &[&str] = &[
    "strength", "radius", "levels", "level", "gamma", "degrees", "color", "dark", "light", "seed",
];

fn allowed(filter: &str) -> &'static [&'static str] {
    match filter {
        "grayscale" | "sepia" | "emboss" | "vignette" | "edges" => &["strength"],
        "posterize" => &["levels"],
        "threshold" | "solarize" => &["level"],
        "sketch" | "blur" => &["radius"],
        "sharpen" => &["radius", "strength"],
        "gamma" => &["gamma"],
        "hue" => &["degrees"],
        "grain" => &["strength", "seed"],
        "colorize" => &["color", "strength"],
        "duotone" => &["dark", "light"],
        _ => &[],
    }
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-filter",
            Category::Image,
            "Apply a photo filter or effect: grayscale, sepia, invert, posterize, threshold, emboss, edges, sketch, solarize, blur, sharpen, gamma, hue shift, vignette, film grain, colorize or duotone",
            params![
                super::INPUTS,
                choice("filter", "Which filter to apply", FILTERS),
                float("strength", "Effect strength in percent (grayscale, sepia, emboss, edges, vignette, grain, colorize: default 100, vignette 50, grain 25; sharpen amount: default 100)", 0.0, 500.0).optional(),
                float("radius", "Radius in pixels for blur (default 4), sharpen (default 1.5) and sketch (default 10)", 0.1, 200.0).optional(),
                int("levels", "Color levels per channel for posterize (default 4)", 2, 64).optional(),
                int("level", "Cut-off brightness 0 to 255 for threshold and solarize (default 128)", 0, 255).optional(),
                float("gamma", "Gamma value; above 1 brightens midtones, below 1 darkens them (default 1.5)", 0.1, 10.0).optional(),
                float("degrees", "Hue rotation in degrees (default 90)", -360.0, 360.0).optional(),
                short("color", "Tint color for colorize (default #3b82f6)").len(1, 32).optional(),
                short("dark", "Shadow color for duotone (default #1e1b4b)").len(1, 32).optional(),
                short("light", "Highlight color for duotone (default #fbbf24)").len(1, 32).optional(),
                int("seed", "Random seed for reproducible film grain", 0, 4_294_967_295).optional(),
                out(OUT_HELP),
            ],
            image_filter,
        )
        .examples(examples![
            example("Black and white", r##"{"input":["{photo}"],"filter":"grayscale","output":"{out}/gray.jpg"}"##).expect("format: jpeg"),
            example("Soft blur", r##"{"input":["{image}"],"filter":"blur","radius":6,"output":"{out}/blur.png"}"##).expect("width: 640"),
            example("Duotone", r##"{"input":["{image}"],"filter":"duotone","dark":"#1e1b4b","light":"#f472b6","output":"{out}/duotone.png"}"##).expect("height: 400"),
        ])
        .writes()
        .aliases(aliases![
            alias("image-filters", "Apply photo filters to images"),
            alias("image-effects", "Apply visual effects to images"),
            alias("grayscale-image", "Convert images to black and white").preset(&[("filter", "grayscale")]),
            alias("sepia-filter", "Give images a warm vintage sepia tone").preset(&[("filter", "sepia")]),
            alias("invert-image", "Invert image colors to a negative").preset(&[("filter", "invert")]),
            alias("posterize-image", "Reduce images to a few flat color levels").preset(&[("filter", "posterize")]),
            alias("threshold-image", "Turn images into pure black and white at a brightness cut-off").preset(&[("filter", "threshold")]),
            alias("emboss-image", "Give images a raised, embossed relief look").preset(&[("filter", "emboss")]),
            alias("edge-detection", "Find edges in images with a Sobel filter").preset(&[("filter", "edges")]),
            alias("photo-to-sketch", "Turn photos into pencil sketches").preset(&[("filter", "sketch")]),
            alias("solarize-image", "Invert tones above a brightness level for a solarized look").preset(&[("filter", "solarize")]),
            alias("blur-image", "Blur images with a Gaussian blur").preset(&[("filter", "blur")]),
            alias("sharpen-image", "Sharpen images with an unsharp mask").preset(&[("filter", "sharpen")]),
            alias("gamma-correction", "Adjust image gamma to brighten or darken midtones").preset(&[("filter", "gamma")]),
            alias("hue-shift", "Rotate the hue of every color in an image").preset(&[("filter", "hue")]),
            alias("vignette-effect", "Darken the edges of images with a soft vignette").preset(&[("filter", "vignette")]),
            alias("film-grain", "Add analog film grain noise to images").preset(&[("filter", "grain")]),
            alias("colorize-image", "Tint images with a single color").preset(&[("filter", "colorize")]),
            alias("duotone-generator", "Map image tones onto two colors").preset(&[("filter", "duotone")]),
        ]),
        Tool::new(
            "image-adjust",
            Category::Image,
            "Adjust brightness, contrast, saturation, vibrance, exposure, temperature, tint, highlights and shadows",
            params![
                super::INPUTS,
                float("brightness", "Brightness, -100 to 100", -100.0, 100.0).default("0"),
                float("contrast", "Contrast, -100 to 100", -100.0, 100.0).default("0"),
                float("saturation", "Saturation, -100 (gray) to 100", -100.0, 100.0).default("0"),
                float("vibrance", "Vibrance: boosts muted colors more than saturated ones, -100 to 100", -100.0, 100.0).default("0"),
                float("exposure", "Exposure in stops, -5 to 5", -5.0, 5.0).default("0"),
                float("temperature", "Color temperature: negative is cooler (blue), positive warmer (orange)", -100.0, 100.0).default("0"),
                float("tint", "Tint: negative is greener, positive more magenta", -100.0, 100.0).default("0"),
                float("highlights", "Recover (negative) or boost (positive) highlights", -100.0, 100.0).default("0"),
                float("shadows", "Lift (positive) or deepen (negative) shadows", -100.0, 100.0).default("0"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            image_adjust,
        )
        .examples(examples![
            example("Brighter and punchier", r##"{"input":["{photo}"],"brightness":10,"contrast":15,"saturation":20,"output":"{out}/edited.jpg"}"##).expect("height: 600"),
            example("Warm tones, lifted shadows", r##"{"input":["{image}"],"temperature":40,"shadows":25,"output":"{out}/warm.png"}"##).expect("width: 640"),
        ])
        .writes()
        .aliases(aliases![alias("photo-editor", "Edit photos: brightness, contrast, saturation, exposure, temperature and more")]),
    ]
}

fn map_rgb(image: &mut RgbaImage, f: impl Fn([f32; 3]) -> [f32; 3]) {
    for pixel in image.pixels_mut() {
        let [r, g, b, _] = pixel.0;
        let out = f([f32::from(r), f32::from(g), f32::from(b)]);
        pixel.0[0] = to_u8(out[0]);
        pixel.0[1] = to_u8(out[1]);
        pixel.0[2] = to_u8(out[2]);
    }
}

fn mix(a: [f32; 3], b: [f32; 3], amount: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * amount,
        a[1] + (b[1] - a[1]) * amount,
        a[2] + (b[2] - a[2]) * amount,
    ]
}

fn lum3(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

pub fn rgb_to_hsl(c: [f32; 3]) -> (f32, f32, f32) {
    let r = c[0] / 255.0;
    let g = c[1] / 255.0;
    let b = c[2] / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = f32::midpoint(max, min);
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f32::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    let h = h.rem_euclid(360.0) / 360.0;
    if s <= 0.0 {
        return [l * 255.0; 3];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        v * 255.0
    };
    [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
}

fn gray_of(image: &RgbaImage) -> GrayImage {
    GrayImage::from_fn(image.width(), image.height(), |x, y| {
        Luma([to_u8(luma(*image.get_pixel(x, y)))])
    })
}

fn color_param(args: &Args, key: &str, fallback: &str) -> Result<Rgba<u8>> {
    parse_color(args.opt_str(key).unwrap_or(fallback))
}

pub fn apply(filter: &str, image: DynamicImage, args: &Args) -> Result<DynamicImage> {
    let strength = |default: f64| (args.opt_f64("strength").unwrap_or(default) / 100.0) as f32;
    let mut rgba = image.to_rgba8();
    match filter {
        "grayscale" => {
            let amount = strength(100.0).min(1.0);
            map_rgb(&mut rgba, |c| mix(c, [lum3(c); 3], amount));
        }
        "sepia" => {
            let amount = strength(100.0).min(1.0);
            map_rgb(&mut rgba, |c| {
                let sepia = [
                    0.393 * c[0] + 0.769 * c[1] + 0.189 * c[2],
                    0.349 * c[0] + 0.686 * c[1] + 0.168 * c[2],
                    0.272 * c[0] + 0.534 * c[1] + 0.131 * c[2],
                ];
                mix(c, sepia, amount)
            });
        }
        "invert" => map_rgb(&mut rgba, |c| [255.0 - c[0], 255.0 - c[1], 255.0 - c[2]]),
        "posterize" => {
            let steps = (args.opt_int("levels").unwrap_or(4) - 1) as f32;
            map_rgb(&mut rgba, |c| {
                c.map(|v| (v / 255.0 * steps).round() / steps * 255.0)
            });
        }
        "threshold" => {
            let level = args.opt_int("level").unwrap_or(128) as f32;
            map_rgb(&mut rgba, |c| {
                [if lum3(c) >= level { 255.0 } else { 0.0 }; 3]
            });
        }
        "solarize" => {
            let level = args.opt_int("level").unwrap_or(128) as f32;
            map_rgb(&mut rgba, |c| {
                c.map(|v| if v > level { 255.0 - v } else { v })
            });
        }
        "gamma" => {
            let gamma = args.opt_f64("gamma").unwrap_or(1.5) as f32;
            let table: Vec<f32> = (0..256)
                .map(|v| 255.0 * (v as f32 / 255.0).powf(1.0 / gamma))
                .collect();
            map_rgb(&mut rgba, |c| {
                c.map(|v| table.get(v as usize).copied().unwrap_or(v))
            });
        }
        "hue" => {
            let degrees = args.opt_f64("degrees").unwrap_or(90.0) as f32;
            map_rgb(&mut rgba, |c| {
                let (h, s, l) = rgb_to_hsl(c);
                hsl_to_rgb(h + degrees, s, l)
            });
        }
        "colorize" => {
            let tint = color_param(args, "color", "#3b82f6")?;
            let (h, s, _) = rgb_to_hsl([
                f32::from(tint.0[0]),
                f32::from(tint.0[1]),
                f32::from(tint.0[2]),
            ]);
            let amount = strength(100.0).min(1.0);
            map_rgb(&mut rgba, |c| {
                mix(c, hsl_to_rgb(h, s, lum3(c) / 255.0), amount)
            });
        }
        "duotone" => {
            let dark = color_param(args, "dark", "#1e1b4b")?;
            let light = color_param(args, "light", "#fbbf24")?;
            let d = [
                f32::from(dark.0[0]),
                f32::from(dark.0[1]),
                f32::from(dark.0[2]),
            ];
            let l = [
                f32::from(light.0[0]),
                f32::from(light.0[1]),
                f32::from(light.0[2]),
            ];
            map_rgb(&mut rgba, |c| mix(d, l, lum3(c) / 255.0));
        }
        "vignette" => {
            let amount = strength(50.0).min(1.0);
            let (w, h) = (rgba.width() as f32, rgba.height() as f32);
            for (x, y, pixel) in rgba.enumerate_pixels_mut() {
                let dx = (x as f32 + 0.5 - w / 2.0) / (w / 2.0);
                let dy = (y as f32 + 0.5 - h / 2.0) / (h / 2.0);
                let distance = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
                let t = ((distance - 0.35) / 0.65).clamp(0.0, 1.0);
                let factor = 1.0 - amount * t * t * (3.0 - 2.0 * t);
                for value in pixel.0.iter_mut().take(3) {
                    *value = to_u8(f32::from(*value) * factor);
                }
            }
        }
        "grain" => {
            let amount = strength(25.0).min(1.0) * 80.0;
            let mut rng = match args.opt_int("seed") {
                Some(seed) => StdRng::seed_from_u64(seed as u64),
                None => StdRng::from_os_rng(),
            };
            for pixel in rgba.pixels_mut() {
                let noise: f32 = (rng.random::<f32>() + rng.random::<f32>() + rng.random::<f32>()
                    - 1.5)
                    * amount;
                for value in pixel.0.iter_mut().take(3) {
                    *value = to_u8(f32::from(*value) + noise);
                }
            }
        }
        "blur" => {
            let radius = args.opt_f64("radius").unwrap_or(4.0) as f32;
            rgba = blur_rgba(&rgba, radius);
        }
        "sharpen" => {
            let radius = args.opt_f64("radius").unwrap_or(1.5) as f32;
            let amount = strength(100.0);
            let blurred = imageops::blur(&rgba, radius);
            for (pixel, soft) in rgba.pixels_mut().zip(blurred.pixels()) {
                for channel in 0..3 {
                    let v = f32::from(pixel.0[channel]);
                    let s = f32::from(soft.0[channel]);
                    pixel.0[channel] = to_u8(v + (v - s) * amount);
                }
            }
        }
        "emboss" => {
            let amount = strength(100.0);
            let gray = gray_of(&rgba);
            let kernel = [-2.0f32, -1.0, 0.0, -1.0, 1.0, 1.0, 0.0, 1.0, 2.0];
            let (w, h) = gray.dimensions();
            for (x, y, pixel) in rgba.enumerate_pixels_mut() {
                let mut sum = 0.0;
                for (index, weight) in kernel.iter().enumerate() {
                    let sx = (x as i64 + index as i64 % 3 - 1).clamp(0, i64::from(w) - 1) as u32;
                    let sy = (y as i64 + index as i64 / 3 - 1).clamp(0, i64::from(h) - 1) as u32;
                    sum += weight * f32::from(gray.get_pixel(sx, sy).0[0]);
                }
                let center = f32::from(gray.get_pixel(x, y).0[0]);
                let value = 128.0 + (sum - center) * amount;
                pixel.0[0] = to_u8(value);
                pixel.0[1] = to_u8(value);
                pixel.0[2] = to_u8(value);
            }
        }
        "edges" => {
            let amount = strength(100.0);
            let gradients = imageproc::gradients::sobel_gradients(&gray_of(&rgba));
            for (pixel, edge) in rgba.pixels_mut().zip(gradients.pixels()) {
                let value = to_u8(f32::from(edge.0[0]) / 2.0 * amount);
                pixel.0[0] = value;
                pixel.0[1] = value;
                pixel.0[2] = value;
            }
        }
        "sketch" => {
            let radius = args.opt_f64("radius").unwrap_or(10.0) as f32;
            let gray = gray_of(&rgba);
            let mut inverted = gray.clone();
            imageops::invert(&mut inverted);
            let blurred = imageops::fast_blur(&inverted, radius);
            for ((pixel, g), b) in rgba.pixels_mut().zip(gray.pixels()).zip(blurred.pixels()) {
                let base = f32::from(g.0[0]);
                let top = f32::from(b.0[0]);
                let value = if top >= 255.0 {
                    255.0
                } else {
                    (base * 255.0 / (255.0 - top)).min(255.0)
                };
                pixel.0[0] = to_u8(value);
                pixel.0[1] = to_u8(value);
                pixel.0[2] = to_u8(value);
            }
        }
        other => return Err(invalid(format!("unknown filter {other}"))),
    }
    Ok(DynamicImage::ImageRgba8(rgba))
}

pub fn blur_rgba(image: &RgbaImage, radius: f32) -> RgbaImage {
    let premultiplied = super::common::premultiply(image);
    let mut blurred = if radius > 12.0 {
        imageops::fast_blur(&premultiplied, radius)
    } else {
        imageops::blur(&premultiplied, radius)
    };
    super::common::unpremultiply(&mut blurred);
    blurred
}

fn image_filter(args: &Args) -> Result<Output> {
    let filter = args.str("filter")?.to_owned();
    let permitted = allowed(&filter);
    if let Some(extra) = OPTIONAL
        .iter()
        .find(|key| args.has(key) && !permitted.contains(key))
    {
        let hint = if permitted.is_empty() {
            "it takes no settings".to_owned()
        } else {
            format!("it takes: {}", permitted.join(", "))
        };
        return Err(invalid(format!(
            "`{extra}` does not apply to the {filter} filter; {hint}"
        )));
    }
    for key in ["color", "dark", "light"] {
        if let Some(raw) = args.opt_str(key) {
            parse_color(raw)?;
        }
    }
    map_each(args, &filter, false, |image, _| apply(&filter, image, args))
}

fn image_adjust(args: &Args) -> Result<Output> {
    let get = |key: &str| args.f64(key).map(|v| v as f32);
    let brightness = get("brightness")? / 100.0;
    let contrast = get("contrast")? / 100.0;
    let saturation = get("saturation")? / 100.0;
    let vibrance = get("vibrance")? / 100.0;
    let exposure = get("exposure")?;
    let temperature = get("temperature")? / 100.0;
    let tint = get("tint")? / 100.0;
    let highlights = get("highlights")? / 100.0;
    let shadows = get("shadows")? / 100.0;
    if [
        brightness,
        contrast,
        saturation,
        vibrance,
        exposure,
        temperature,
        tint,
        highlights,
        shadows,
    ]
    .iter()
    .all(|value| *value == 0.0)
    {
        return Err(invalid("nothing to do: set at least one adjustment"));
    }
    let gain = 2f32.powf(exposure);
    let contrast_factor = if contrast >= 0.0 {
        1.0 + contrast * 2.0
    } else {
        1.0 + contrast
    };
    map_each(args, "adjusted", false, |image, _| {
        let mut rgba = image.to_rgba8();
        map_rgb(&mut rgba, |c| {
            let mut v = c.map(|x| x / 255.0 * gain);
            v[0] += temperature * 0.12;
            v[2] -= temperature * 0.12;
            v[1] -= tint * 0.08;
            v[0] += tint * 0.04;
            v[2] += tint * 0.04;
            let l = (0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]).clamp(0.0, 1.0);
            let shadow_weight = (1.0 - l / 0.5).clamp(0.0, 1.0);
            let highlight_weight = ((l - 0.5) / 0.5).clamp(0.0, 1.0);
            let lift = shadows * 0.4 * shadow_weight * shadow_weight
                + highlights * 0.4 * highlight_weight * highlight_weight;
            v = v.map(|x| x + lift + brightness * 0.5);
            v = v.map(|x| (x - 0.5) * contrast_factor + 0.5);
            let l = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
            let max = v[0].max(v[1]).max(v[2]);
            let min = v[0].min(v[1]).min(v[2]);
            let chroma = (max - min).clamp(0.0, 1.0);
            let sat = 1.0 + saturation + vibrance * (1.0 - chroma);
            v.map(|x| ((l + (x - l) * sat.max(0.0)) * 255.0).clamp(0.0, 255.0))
        });
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}
