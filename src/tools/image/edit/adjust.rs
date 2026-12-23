use image::RgbaImage;

use super::blur;
use super::plan::{Adjust, Preset};
use super::presets;

pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub data: Vec<[f32; 4]>,
}

impl Pixels {
    pub fn from_image(image: &RgbaImage) -> Self {
        Self {
            width: image.width() as usize,
            height: image.height() as usize,
            data: image
                .pixels()
                .map(|pixel| {
                    [
                        f32::from(pixel.0[0]) / 255.0,
                        f32::from(pixel.0[1]) / 255.0,
                        f32::from(pixel.0[2]) / 255.0,
                        f32::from(pixel.0[3]) / 255.0,
                    ]
                })
                .collect(),
        }
    }

    pub fn to_image(&self) -> RgbaImage {
        let mut raw = Vec::with_capacity(self.data.len() * 4);
        for pixel in &self.data {
            for value in pixel {
                raw.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        RgbaImage::from_raw(self.width as u32, self.height as u32, raw).unwrap_or_default()
    }

    pub fn map(&mut self, f: impl Fn([f32; 3]) -> [f32; 3] + Sync) {
        parallel(&mut self.data, |_, pixel| {
            let [r, g, b] = f([pixel[0], pixel[1], pixel[2]]);
            pixel[0] = r;
            pixel[1] = g;
            pixel[2] = b;
        });
    }
}

pub fn parallel(data: &mut [[f32; 4]], f: impl Fn(usize, &mut [f32; 4]) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let chunk = data.len().div_ceil(threads.max(1)).max(4096);
    std::thread::scope(|scope| {
        for (part, pixels) in data.chunks_mut(chunk).enumerate() {
            let f = &f;
            scope.spawn(move || {
                for (offset, pixel) in pixels.iter_mut().enumerate() {
                    f(part * chunk + offset, pixel);
                }
            });
        }
    });
}

pub const LUMA: [f32; 3] = [0.2125, 0.7154, 0.0721];

fn luma(rgb: [f32; 3]) -> f32 {
    rgb[0] * LUMA[0] + rgb[1] * LUMA[1] + rgb[2] * LUMA[2]
}

fn color_controls(rgb: [f32; 3], saturation: f32, brightness: f32, contrast: f32) -> [f32; 3] {
    let gray = luma(rgb);
    rgb.map(|value| {
        let saturated = gray + (value - gray) * saturation;
        (saturated - 0.5) * contrast + 0.5 + brightness
    })
}

pub fn temperature(rgb: [f32; 3], warmth: f32, tint: f32) -> [f32; 3] {
    let matrix = presets::temperature_matrix(warmth, tint);
    [
        matrix[0] * rgb[0] + matrix[1] * rgb[1] + matrix[2] * rgb[2],
        matrix[3] * rgb[0] + matrix[4] * rgb[1] + matrix[5] * rgb[2],
        matrix[6] * rgb[0] + matrix[7] * rgb[1] + matrix[8] * rgb[2],
    ]
}

fn sharpen(pixels: &mut Pixels, sharpness: f32, sigma: f32) {
    let (width, height) = (pixels.width, pixels.height);
    let pad = (sigma * 3.0).ceil() as usize;
    let planes: Vec<Vec<f32>> = (0..4)
        .map(|channel| {
            pixels
                .data
                .iter()
                .map(|pixel| pixel[channel] * if channel == 3 { 1.0 } else { pixel[3] })
                .collect()
        })
        .collect();
    let blurred: Vec<(Vec<f32>, usize)> = std::thread::scope(|scope| {
        let handles: Vec<_> = planes
            .iter()
            .map(|plane| {
                scope.spawn(move || {
                    let (soft, padded_width, _) =
                        blur::gaussian_padded(plane, width, height, sigma, pad);
                    (soft, padded_width)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or_default())
            .collect()
    });
    parallel(&mut pixels.data, |index, pixel| {
        let (x, y) = (index % width, index / width);
        let mut sharp = [0.0; 4];
        for (channel, value) in sharp.iter_mut().enumerate() {
            let (soft, padded_width) = &blurred[channel];
            let Some(soft) = soft.get((y + pad) * padded_width + x + pad) else {
                return;
            };
            let original = planes[channel][index];
            *value = original + (original - soft) * sharpness;
        }
        let alpha = sharp[3].clamp(0.0, 1.0);
        pixel[3] = alpha;
        for channel in 0..3 {
            pixel[channel] = if alpha > 0.0 {
                sharp[channel] / alpha
            } else {
                sharp[channel]
            };
        }
    });
}

const VIGNETTE_POWER: f32 = 1.55;

pub fn vignette(pixels: &mut Pixels, intensity: f32, radius: f32) {
    let (w, h) = (pixels.width as f32, pixels.height as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let reach = cx.min(cy).max(0.5);
    let spread = 0.6475 + (radius - 1.5) * 0.295;
    let width = pixels.width;
    parallel(&mut pixels.data, |index, pixel| {
        let x = (index % width) as f32 + 0.5;
        let y = (index / width) as f32 + 0.5;
        let distance = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / reach;
        let angle = (distance * spread).min(std::f32::consts::FRAC_PI_2);
        let factor = angle.cos().max(0.0).powf(VIGNETTE_POWER * intensity);
        for channel in &mut pixel[..3] {
            *channel *= factor;
        }
    });
}

fn grain(pixels: &mut Pixels, amount: f32) {
    let weight = amount * 0.25;
    let width = pixels.width;
    parallel(&mut pixels.data, |index, pixel| {
        let noise = presets::noise((index % width) as u32, (index / width) as u32);
        for channel in &mut pixel[..3] {
            *channel += noise * weight;
        }
    });
}

pub fn adjust(pixels: &mut Pixels, adjust: &Adjust, preset: Preset, strength: f64) {
    let a = adjust;
    if a.exposure.abs() > 0.001 {
        let gain = (a.exposure as f32 * 2.0).exp2();
        pixels.map(|rgb| rgb.map(|value| value * gain));
    }
    if a.brightness.abs() > 0.001 || a.contrast.abs() > 0.001 || a.saturation.abs() > 0.001 {
        let saturation = 1.0 + a.saturation as f32;
        let brightness = a.brightness as f32 * 0.25;
        let contrast = 1.0 + a.contrast as f32 * 0.5;
        pixels.map(|rgb| color_controls(rgb, saturation, brightness, contrast));
    }
    if a.vibrance.abs() > 0.001 {
        let amount = a.vibrance as f32;
        pixels.map(|rgb| presets::vibrance(rgb, amount));
    }
    if a.warmth.abs() > 0.001 || a.tint.abs() > 0.001 {
        let (warmth, tint) = (a.warmth as f32, a.tint as f32);
        pixels.map(|rgb| temperature(rgb, warmth, tint));
    }
    if a.highlights < -0.001 || a.shadows.abs() > 0.001 {
        let highlight = 1.0 + (a.highlights.min(0.0) as f32) * 0.8;
        let shadow = a.shadows as f32;
        pixels.map(|rgb| presets::highlight_shadow(rgb, highlight, shadow));
    }
    if a.highlights > 0.001 {
        if let Some(curve) = presets::tone_curve(a.highlights as f32) {
            pixels.map(|rgb| rgb.map(&curve));
        }
    }
    if a.sharpness > 0.001 {
        sharpen(pixels, a.sharpness as f32 * 1.2, 1.6);
    }
    presets::apply(pixels, preset, strength as f32);
    if a.vignette > 0.001 {
        vignette(pixels, a.vignette as f32 * 1.6, 1.6);
    }
    if a.grain > 0.001 {
        grain(pixels, a.grain as f32);
    }
}
