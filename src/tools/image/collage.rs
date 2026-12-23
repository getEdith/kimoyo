use std::f32::consts::PI;

use anyhow::Result;
use image::{Rgba, RgbaImage};

use super::common::invalid;

const MAX_PIXELS: f64 = 250_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Frame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Frame {
    fn scaled(self, image: &RgbaImage, cover: bool) -> Self {
        let (width, height) = (f64::from(image.width()), f64::from(image.height()));
        let (across, down) = (self.width / width, self.height / height);
        let scale = if cover {
            across.max(down)
        } else {
            across.min(down)
        };
        let (width, height) = (width * scale, height * scale);
        Self {
            x: self.x + (self.width - width) / 2.0,
            y: self.y + (self.height - height) / 2.0,
            width,
            height,
        }
    }

    fn within(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self {
            x,
            y,
            width: ((self.x + self.width).min(other.x + other.width) - x).max(0.0),
            height: ((self.y + self.height).min(other.y + other.height) - y).max(0.0),
        }
    }
}

fn layout(
    ratios: &[f64],
    direction: &str,
    columns: Option<u32>,
    gap: f64,
    width: f64,
) -> (Vec<Frame>, f64) {
    let count = ratios.len();
    match direction {
        "horizontal" => {
            let height = ((width - gap * (count + 1) as f64) / ratios.iter().sum::<f64>()).max(1.0);
            let mut x = gap;
            let frames = ratios
                .iter()
                .map(|ratio| {
                    let frame = Frame {
                        x,
                        y: gap,
                        width: height * ratio,
                        height,
                    };
                    x += frame.width + gap;
                    frame
                })
                .collect();
            (frames, height + gap * 2.0)
        }
        "vertical" => {
            let column = (width - gap * 2.0).max(1.0);
            let mut y = gap;
            let frames = ratios
                .iter()
                .map(|ratio| {
                    let frame = Frame {
                        x: gap,
                        y,
                        width: column,
                        height: column / ratio,
                    };
                    y += frame.height + gap;
                    frame
                })
                .collect();
            (frames, y)
        }
        _ => {
            let columns = columns
                .map_or_else(
                    || (count as f64).sqrt().ceil() as usize,
                    |columns| columns as usize,
                )
                .clamp(1, count.max(1));
            let rows = count.div_ceil(columns);
            let cell = ((width - gap * (columns + 1) as f64) / columns as f64).max(1.0);
            let average = ratios.iter().sum::<f64>() / count.max(1) as f64;
            let height = cell / average.clamp(0.5, 2.0);
            let frames = (0..count)
                .map(|index| Frame {
                    x: gap + (index % columns) as f64 * (cell + gap),
                    y: gap + (index / columns) as f64 * (height + gap),
                    width: cell,
                    height,
                })
                .collect();
            (frames, gap + rows as f64 * (height + gap))
        }
    }
}

struct Tap {
    coverage: f32,
    first: usize,
    weights: Vec<f32>,
}

fn lanczos(x: f32) -> f32 {
    if x.abs() < 1e-6 {
        1.0
    } else if x.abs() >= 3.0 {
        0.0
    } else {
        3.0 * (PI * x).sin() * (PI * x / 3.0).sin() / (PI * PI * x * x)
    }
}

fn taps(source: u32, start: f64, length: f64, from: f64, to: f64, limit: u32) -> (u32, Vec<Tap>) {
    let first = from.floor().clamp(0.0, f64::from(limit)) as u32;
    let last = to.ceil().clamp(0.0, f64::from(limit)) as u32;
    let scale = f64::from(source) / length;
    let reach = scale.max(1.0);
    let taps = (first..last)
        .map(|index| {
            let at = f64::from(index);
            let center = (at + 0.5 - start) * scale - 0.5;
            let low = (center - 3.0 * reach).ceil() as i64;
            let high = (center + 3.0 * reach).floor() as i64;
            let top = i64::from(source) - 1;
            let begin = low.clamp(0, top);
            let mut weights = vec![0.0f32; (high.clamp(0, top) - begin + 1) as usize];
            for sample in low..=high {
                let weight = lanczos(((sample as f64 - center) / reach) as f32);
                if let Some(slot) = weights.get_mut((sample.clamp(0, top) - begin) as usize) {
                    *slot += weight;
                }
            }
            let total: f32 = weights.iter().sum();
            for weight in &mut weights {
                *weight /= total;
            }
            Tap {
                coverage: ((at + 1.0).min(to) - at.max(from)).clamp(0.0, 1.0) as f32,
                first: begin as usize,
                weights,
            }
        })
        .collect();
    (first, taps)
}

fn draw(canvas: &mut RgbaImage, image: &RgbaImage, target: Frame, clip: Frame) {
    let clip = clip.within(target);
    let (left, across) = taps(
        image.width(),
        target.x,
        target.width,
        clip.x,
        clip.x + clip.width,
        canvas.width(),
    );
    let (top, down) = taps(
        image.height(),
        target.y,
        target.height,
        clip.y,
        clip.y + clip.height,
        canvas.height(),
    );
    let (Some(first), Some(last)) = (
        down.iter().map(|tap| tap.first).min(),
        down.iter().map(|tap| tap.first + tap.weights.len()).max(),
    ) else {
        return;
    };
    let stride = image.width() as usize * 4;
    let rows: Vec<Vec<[f32; 4]>> = image
        .as_raw()
        .chunks_exact(stride)
        .skip(first)
        .take(last - first)
        .map(|row| {
            let source = row.as_chunks::<4>().0;
            across
                .iter()
                .map(|tap| {
                    let mut sum = [0.0f32; 4];
                    for (pixel, weight) in source.iter().skip(tap.first).zip(&tap.weights) {
                        let alpha = f32::from(pixel[3]) / 255.0 * weight;
                        for (channel, slot) in sum.iter_mut().take(3).enumerate() {
                            *slot += f32::from(pixel[channel]) * alpha;
                        }
                        sum[3] += alpha;
                    }
                    sum
                })
                .collect()
        })
        .collect();
    for (tap, y) in down.iter().zip(top..) {
        for ((column, edge), x) in across.iter().enumerate().zip(left..) {
            let mut sum = [0.0f32; 4];
            for (row, weight) in rows.iter().skip(tap.first - first).zip(&tap.weights) {
                for (slot, value) in sum.iter_mut().zip(row[column]) {
                    *slot += value * weight;
                }
            }
            let coverage = tap.coverage * edge.coverage;
            let behind = 1.0 - sum[3].clamp(0.0, 1.0) * coverage;
            let pixel = canvas.get_pixel_mut(x, y);
            for (channel, slot) in pixel.0.iter_mut().take(3).enumerate() {
                *slot = (sum[channel] * coverage + f32::from(*slot) * behind)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            pixel.0[3] = 255 - ((255.0 - f32::from(pixel.0[3])) * behind).round() as u8;
        }
    }
}

pub fn render(
    images: &[RgbaImage],
    direction: &str,
    columns: Option<u32>,
    fill: bool,
    gap: u32,
    background: Rgba<u8>,
    width: u32,
) -> Result<RgbaImage> {
    let ratios: Vec<f64> = images
        .iter()
        .map(|image| f64::from(image.width()) / f64::from(image.height().max(1)))
        .collect();
    let (frames, height) = layout(
        &ratios,
        direction,
        columns,
        f64::from(gap),
        f64::from(width),
    );
    let rounded = height.round().max(1.0);
    if f64::from(width) * rounded >= MAX_PIXELS {
        return Err(invalid(
            "The collage would be too large. Choose a smaller width.",
        ));
    }
    let mut canvas = RgbaImage::from_pixel(width, rounded as u32, background);
    for (image, frame) in images.iter().zip(frames) {
        let cell = Frame {
            y: frame.y + rounded - height,
            ..frame
        };
        let target = if direction == "grid" {
            cell.scaled(image, fill)
        } else {
            cell
        };
        draw(&mut canvas, image, target, cell);
    }
    Ok(canvas)
}
