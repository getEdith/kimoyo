use image::{Rgba, RgbaImage};

use super::blur;
use super::plan::{Area, RedactStyle};

pub struct Region {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Region {
    pub fn of(frame: Area, width: u32, height: u32) -> Option<Self> {
        let (w, h) = (f64::from(width), f64::from(height));
        let left = (frame.x * w).max(0.0);
        let top = (frame.y * h).max(0.0);
        let right = ((frame.x + frame.width) * w).min(w);
        let bottom = ((frame.y + frame.height) * h).min(h);
        if right - left < 1.0 || bottom - top < 1.0 {
            return None;
        }
        Some(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    fn columns(&self) -> std::ops::Range<u32> {
        (self.left - 0.5).ceil().max(0.0) as u32..(self.right - 0.5).ceil().max(0.0) as u32
    }

    fn rows(&self) -> std::ops::Range<u32> {
        (self.top - 0.5).ceil().max(0.0) as u32..(self.bottom - 0.5).ceil().max(0.0) as u32
    }

    fn width(&self) -> f64 {
        self.right - self.left
    }

    fn height(&self) -> f64 {
        self.bottom - self.top
    }
}

fn over(dst: Rgba<u8>, src: [f32; 4]) -> Rgba<u8> {
    let sa = src[3] / 255.0;
    let da = f32::from(dst.0[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return Rgba([0, 0, 0, 0]);
    }
    let mut out = [0u8; 4];
    for k in 0..3 {
        let value = (src[k] * sa + f32::from(dst.0[k]) * da * (1.0 - sa)) / out_a;
        out[k] = value.round().clamp(0.0, 255.0) as u8;
    }
    out[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgba(out)
}

fn premultiplied(pixel: Rgba<u8>) -> [f32; 4] {
    let alpha = f32::from(pixel.0[3]) / 255.0;
    [
        f32::from(pixel.0[0]) * alpha,
        f32::from(pixel.0[1]) * alpha,
        f32::from(pixel.0[2]) * alpha,
        f32::from(pixel.0[3]),
    ]
}

fn unpremultiplied(value: [f32; 4]) -> [f32; 4] {
    let alpha = value[3] / 255.0;
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    [
        value[0] / alpha,
        value[1] / alpha,
        value[2] / alpha,
        value[3],
    ]
}

fn bilinear(image: &RgbaImage, x: f64, y: f64) -> [f32; 4] {
    let (w, h) = (i64::from(image.width()), i64::from(image.height()));
    let fx = x - 0.5;
    let fy = y - 0.5;
    let x0 = fx.floor();
    let y0 = fy.floor();
    let tx = (fx - x0) as f32;
    let ty = (fy - y0) as f32;
    let at = |px: i64, py: i64| {
        premultiplied(*image.get_pixel(px.clamp(0, w - 1) as u32, py.clamp(0, h - 1) as u32))
    };
    let (column, row) = (x0 as i64, y0 as i64);
    let (a, b, c, d) = (
        at(column, row),
        at(column + 1, row),
        at(column, row + 1),
        at(column + 1, row + 1),
    );
    let mut out = [0.0; 4];
    for k in 0..4 {
        let top = a[k] + (b[k] - a[k]) * tx;
        let bottom = c[k] + (d[k] - c[k]) * tx;
        out[k] = top + (bottom - top) * ty;
    }
    out
}

pub fn apply(
    image: &mut RgbaImage,
    frame: Area,
    style: RedactStyle,
    strength: f64,
    color: Rgba<u8>,
) {
    let Some(region) = Region::of(frame, image.width(), image.height()) else {
        return;
    };
    let strength = strength.clamp(0.0, 1.0);
    let shorter = region.width().min(region.height());
    match style {
        RedactStyle::Solid => {
            let paint = [
                f32::from(color.0[0]),
                f32::from(color.0[1]),
                f32::from(color.0[2]),
                f32::from(color.0[3]),
            ];
            for y in region.rows() {
                for x in region.columns() {
                    let pixel = image.get_pixel_mut(x, y);
                    *pixel = over(*pixel, paint);
                }
            }
        }
        RedactStyle::Pixelate => {
            let scale = (shorter * (0.06 + 0.2 * strength)).max(4.0);
            let source = image.clone();
            let height = f64::from(image.height());
            let anchor_up = height - region.bottom;
            for y in region.rows() {
                let up = height - (f64::from(y) + 0.5);
                let cell_y = ((up - anchor_up) / scale).floor();
                let center_up = anchor_up + (cell_y + 0.5) * scale;
                let center_y = height - center_up;
                for x in region.columns() {
                    let cell_x = ((f64::from(x) + 0.5 - region.left) / scale).floor();
                    let center_x = region.left + (cell_x + 0.5) * scale;
                    let value = unpremultiplied(bilinear(&source, center_x, center_y));
                    let pixel = image.get_pixel_mut(x, y);
                    *pixel = over(*pixel, value);
                }
            }
        }
        RedactStyle::Blur => {
            let radius = (shorter * (0.08 + 0.25 * strength)).max(4.0) as f32;
            let columns = region.columns();
            let rows = region.rows();
            let (cw, ch) = (columns.len(), rows.len());
            if cw == 0 || ch == 0 {
                return;
            }
            let pad = (radius * 3.0).ceil() as usize;
            let (pw, ph) = (cw + pad * 2, ch + pad * 2);
            let mut planes = vec![vec![0.0f32; pw * ph]; 4];
            for py in 0..ph {
                let sy = (py as i64 - pad as i64).clamp(0, ch as i64 - 1) as u32 + rows.start;
                for px in 0..pw {
                    let sx =
                        (px as i64 - pad as i64).clamp(0, cw as i64 - 1) as u32 + columns.start;
                    let value = premultiplied(*image.get_pixel(sx, sy));
                    for (plane, channel) in planes.iter_mut().zip(value) {
                        plane[py * pw + px] = channel;
                    }
                }
            }
            for plane in &mut planes {
                blur::gaussian(plane, pw, ph, radius);
            }
            for (cy, y) in rows.clone().enumerate() {
                for (cx, x) in columns.clone().enumerate() {
                    let index = (cy + pad) * pw + cx + pad;
                    let value = unpremultiplied([
                        planes[0][index],
                        planes[1][index],
                        planes[2][index],
                        planes[3][index],
                    ]);
                    let pixel = image.get_pixel_mut(x, y);
                    *pixel = over(*pixel, value);
                }
            }
        }
    }
}
