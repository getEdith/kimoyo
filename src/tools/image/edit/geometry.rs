use anyhow::{Context, Result};
use fast_image_resize::images::{TypedImage, TypedImageRef};
use fast_image_resize::pixels::U8x4;
use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
use image::{RgbaImage, imageops};

use super::plan::{Area, Plan};

pub fn straighten_scale(width: f64, height: f64, degrees: f64) -> f64 {
    let angle = degrees.abs().to_radians();
    if angle <= 0.0001 || width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    let first = width / (width * angle.cos() + height * angle.sin());
    let second = height / (width * angle.sin() + height * angle.cos());
    first.min(second)
}

pub fn oriented_size(plan: &Plan, width: u32, height: u32) -> (u32, u32) {
    if plan.turns.is_multiple_of(2) {
        (width, height)
    } else {
        (height, width)
    }
}

pub fn geometry_size(plan: &Plan, width: u32, height: u32) -> (u32, u32) {
    let (w, h) = oriented_size(plan, width, height);
    if plan.straighten.abs() <= 0.01 {
        return (w, h);
    }
    let scale = straighten_scale(f64::from(w), f64::from(h), plan.straighten);
    (
        (f64::from(w) * scale).round() as u32,
        (f64::from(h) * scale).round() as u32,
    )
}

pub fn canvas_size(plan: &Plan, width: u32, height: u32) -> (u32, u32) {
    let (w, h) = geometry_size(plan, width, height);
    plan.crop
        .pixels(w, h)
        .map_or((w, h), |(_, _, cw, ch)| (cw, ch))
}

pub fn orient(image: RgbaImage, plan: &Plan) -> RgbaImage {
    let mut image = match plan.turns % 4 {
        1 => imageops::rotate90(&image),
        2 => imageops::rotate180(&image),
        3 => imageops::rotate270(&image),
        _ => image,
    };
    if plan.flip_horizontal {
        imageops::flip_horizontal_in_place(&mut image);
    }
    if plan.flip_vertical {
        imageops::flip_vertical_in_place(&mut image);
    }
    if plan.straighten.abs() > 0.01 {
        image = straighten(&image, plan.straighten);
    }
    image
}

fn sample(image: &RgbaImage, x: f64, y: f64) -> [f32; 4] {
    let (w, h) = (i64::from(image.width()), i64::from(image.height()));
    let fx = x - 0.5;
    let fy = y - 0.5;
    let x0 = fx.floor();
    let y0 = fy.floor();
    let tx = (fx - x0) as f32;
    let ty = (fy - y0) as f32;
    let raw = image.as_raw();
    let at = |px: i64, py: i64| -> [f32; 4] {
        let cx = px.clamp(0, w - 1) as usize;
        let cy = py.clamp(0, h - 1) as usize;
        let index = (cy * w as usize + cx) * 4;
        let alpha = f32::from(raw[index + 3]) / 255.0;
        [
            f32::from(raw[index]) * alpha,
            f32::from(raw[index + 1]) * alpha,
            f32::from(raw[index + 2]) * alpha,
            f32::from(raw[index + 3]),
        ]
    };
    let (column, row) = (x0 as i64, y0 as i64);
    let a = at(column, row);
    let b = at(column + 1, row);
    let c = at(column, row + 1);
    let d = at(column + 1, row + 1);
    let mut out = [0.0; 4];
    for k in 0..4 {
        let top = a[k] + (b[k] - a[k]) * tx;
        let bottom = c[k] + (d[k] - c[k]) * tx;
        out[k] = top + (bottom - top) * ty;
    }
    out
}

pub fn straighten(image: &RgbaImage, degrees: f64) -> RgbaImage {
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    let scale = straighten_scale(w, h, degrees);
    let out_w = (w * scale).round().max(1.0);
    let out_h = (h * scale).round().max(1.0);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let min_x = cx - out_w / 2.0;
    let min_y = cy - out_h / 2.0;
    let (sin, cos) = (-degrees.to_radians()).sin_cos();
    let mut out = RgbaImage::new(out_w as u32, out_h as u32);
    let width = out.width() as usize;
    let rows = (out.height() as usize)
        .div_ceil(crate::cpu::threads())
        .max(1);
    let buffer: &mut [u8] = &mut out;
    std::thread::scope(|scope| {
        for (part, chunk) in buffer.chunks_mut(rows * width * 4).enumerate() {
            scope.spawn(move || {
                for (offset, pixel) in chunk.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let index = part * rows * width + offset;
                    let i = (index % width) as f64;
                    let j = (index / width) as f64;
                    let px = min_x + i + 0.5 - cx;
                    let py = min_y + j + 0.5 - cy;
                    let sx = cx + px * cos - py * sin;
                    let sy = cy + px * sin + py * cos;
                    let value = sample(image, sx, sy);
                    let alpha = value[3];
                    let un = |v: f32| {
                        if alpha <= 0.0 {
                            0
                        } else {
                            (v / alpha * 255.0).round().clamp(0.0, 255.0) as u8
                        }
                    };
                    pixel.copy_from_slice(&[
                        un(value[0]),
                        un(value[1]),
                        un(value[2]),
                        alpha.round().clamp(0.0, 255.0) as u8,
                    ]);
                }
            });
        }
    });
    out
}

pub fn crop(image: &RgbaImage, area: Area) -> Option<RgbaImage> {
    let (x, y, w, h) = area.pixels(image.width(), image.height())?;
    Some(imageops::crop_imm(image, x, y, w, h).to_image())
}

pub fn resize(image: &RgbaImage, width: u32, height: u32) -> Result<RgbaImage> {
    if image.width() == width && image.height() == height {
        return Ok(image.clone());
    }
    let (width, height) = (width.max(1), height.max(1));
    let source = TypedImageRef::<U8x4>::from_buffer(image.width(), image.height(), image.as_raw())
        .context("the image could not be prepared for resizing")?;
    let mut result = RgbaImage::new(width, height);
    let mut target = TypedImage::<U8x4>::from_buffer(width, height, &mut result)
        .context("the resized image has the wrong size")?;
    let filter = if width < image.width() && height < image.height() {
        FilterType::Lanczos3
    } else {
        FilterType::CatmullRom
    };
    Resizer::new()
        .resize_typed(
            &source,
            &mut target,
            &ResizeOptions::new().resize_alg(ResizeAlg::Convolution(filter)),
        )
        .context("the image could not be resized")?;
    Ok(result)
}

pub fn fitted(image: RgbaImage, max: u32) -> Result<RgbaImage> {
    let longest = image.width().max(image.height());
    if max == 0 || longest <= max {
        return Ok(image);
    }
    let scale = f64::from(max) / f64::from(longest);
    let width = ((f64::from(image.width()) * scale).round() as u32).max(1);
    let height = ((f64::from(image.height()) * scale).round() as u32).max(1);
    resize(&image, width, height)
}

pub fn preview_source(image: RgbaImage, plan: &Plan, max: Option<u32>) -> Result<RgbaImage> {
    let Some(max) = max.filter(|max| *max > 0) else {
        return Ok(image);
    };
    let (cw, ch) = canvas_size(plan, image.width(), image.height());
    let longest = f64::from(cw.max(ch));
    if longest <= f64::from(max) {
        return Ok(image);
    }
    let scale = f64::from(max) / longest;
    let target = (f64::from(image.width().max(image.height())) * scale).round() as u32;
    fitted(image, target.max(1))
}
