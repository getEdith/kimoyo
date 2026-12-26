use std::sync::Arc;

use image::{Rgba, RgbaImage};

use super::h264::Picture;
use super::light::{Light, wide_gamut};
use super::wide_picture::WidePicture;

#[derive(Clone)]
pub struct Overlay {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    luma: Vec<u8>,
    alpha: Vec<f32>,
    cb: Vec<u8>,
    cr: Vec<u8>,
    chroma_alpha: Vec<f32>,
    mark: RgbaImage,
    lit: Option<(Arc<Light>, Vec<[f32; 3]>)>,
}

fn luma_of(red: f32, green: f32, blue: f32) -> f32 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn limited_luma(value: f32) -> u8 {
    (16.0 + value * 219.0 / 255.0).round().clamp(16.0, 235.0) as u8
}

fn limited_chroma(value: f32) -> u8 {
    (128.0 + value * 224.0 / 255.0).round().clamp(16.0, 240.0) as u8
}

impl Overlay {
    pub fn new(mark: &RgbaImage, x: usize, y: usize, opacity: f32) -> Self {
        let (x, y) = (x & !1, y & !1);
        let (width, height) = (mark.width() as usize, mark.height() as usize);
        let mut luma = vec![0u8; width * height];
        let mut alpha = vec![0f32; width * height];
        for (column, row, pixel) in mark.enumerate_pixels() {
            let Rgba([red, green, blue, opaque]) = *pixel;
            let at = row as usize * width + column as usize;
            luma[at] = limited_luma(luma_of(f32::from(red), f32::from(green), f32::from(blue)));
            alpha[at] = f32::from(opaque) / 255.0 * opacity;
        }
        let (chroma_w, chroma_h) = (width.div_ceil(2), height.div_ceil(2));
        let mut cb = vec![128u8; chroma_w * chroma_h];
        let mut cr = vec![128u8; chroma_w * chroma_h];
        let mut chroma_alpha = vec![0f32; chroma_w * chroma_h];
        for row in 0..chroma_h {
            for column in 0..chroma_w {
                let mut weight = 0.0f32;
                let mut sum = [0.0f32; 3];
                let mut count = 0.0f32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (px, py) = (column * 2 + dx, row * 2 + dy);
                    if px >= width || py >= height {
                        continue;
                    }
                    let Rgba([red, green, blue, opaque]) = *mark.get_pixel(px as u32, py as u32);
                    let share = f32::from(opaque) / 255.0;
                    sum[0] += f32::from(red) * share;
                    sum[1] += f32::from(green) * share;
                    sum[2] += f32::from(blue) * share;
                    weight += share;
                    count += 1.0;
                }
                let at = row * chroma_w + column;
                chroma_alpha[at] = if count > 0.0 {
                    weight / count * opacity
                } else {
                    0.0
                };
                if weight > 0.0 {
                    let (red, green, blue) = (sum[0] / weight, sum[1] / weight, sum[2] / weight);
                    let value = luma_of(red, green, blue);
                    cb[at] = limited_chroma((blue - value) / 1.8556);
                    cr[at] = limited_chroma((red - value) / 1.5748);
                }
            }
        }
        Self {
            x,
            y,
            width,
            height,
            luma,
            alpha,
            cb,
            cr,
            chroma_alpha,
            mark: mark.clone(),
            lit: None,
        }
    }

    pub fn in_light(&self, light: &Arc<Light>) -> Self {
        let levels = self
            .mark
            .pixels()
            .map(|Rgba([red, green, blue, _])| wide_gamut([*red, *green, *blue]))
            .collect();
        Self {
            lit: Some((light.clone(), levels)),
            ..self.clone()
        }
    }

    pub const fn is_lit(&self) -> bool {
        self.lit.is_some()
    }

    pub fn apply(&self, picture: &mut Picture) {
        let blend = |under: u8, over: u8, share: f32| -> u8 {
            (f32::from(under) * (1.0 - share) + f32::from(over) * share).round() as u8
        };
        for row in 0..self.height {
            let target_row = self.y + row;
            if target_row >= picture.height {
                break;
            }
            for column in 0..self.width {
                let target_column = self.x + column;
                if target_column >= picture.width {
                    break;
                }
                let share = self.alpha[row * self.width + column];
                if share <= 0.0 {
                    continue;
                }
                let at = target_row * picture.width + target_column;
                picture.y[at] = blend(picture.y[at], self.luma[row * self.width + column], share);
            }
        }
        let chroma_w = self.width.div_ceil(2);
        let picture_chroma_w = picture.width.div_ceil(2);
        let picture_chroma_h = picture.height.div_ceil(2);
        for row in 0..self.height.div_ceil(2) {
            let target_row = self.y / 2 + row;
            if target_row >= picture_chroma_h {
                break;
            }
            for column in 0..chroma_w {
                let target_column = self.x / 2 + column;
                if target_column >= picture_chroma_w {
                    break;
                }
                let share = self.chroma_alpha[row * chroma_w + column];
                if share <= 0.0 {
                    continue;
                }
                let at = target_row * picture_chroma_w + target_column;
                let source = row * chroma_w + column;
                picture.u[at] = blend(picture.u[at], self.cb[source], share);
                picture.v[at] = blend(picture.v[at], self.cr[source], share);
            }
        }
    }

    pub fn apply_wide(&self, picture: &mut WidePicture) {
        if let Some((light, levels)) = &self.lit {
            let area = (self.x, self.y, self.width, self.height);
            light.edit(picture, area, |x, y, under| {
                let at = (y - self.y) * self.width + x - self.x;
                let share = self.alpha[at];
                (share > 0.0).then(|| {
                    let over = levels[at];
                    std::array::from_fn(|channel| {
                        under[channel] * (1.0 - share) + over[channel] * share
                    })
                })
            });
            return;
        }
        let scale = f32::from(1u16 << (picture.depth - 8));
        let max = f32::from(picture.max());
        let blend = |under: u16, over: u8, share: f32| -> u16 {
            (f32::from(under) * (1.0 - share) + f32::from(over) * scale * share)
                .round()
                .clamp(0.0, max) as u16
        };
        for row in 0..self.height.min(picture.height.saturating_sub(self.y)) {
            for column in 0..self.width.min(picture.width.saturating_sub(self.x)) {
                let share = self.alpha[row * self.width + column];
                if share > 0.0 {
                    let at = (self.y + row) * picture.width + self.x + column;
                    picture.y[at] =
                        blend(picture.y[at], self.luma[row * self.width + column], share);
                }
            }
        }
        let (step_x, step_y) = picture.subsampling.factors();
        let (chroma_width, chroma_height) = picture.chroma();
        let mark_chroma = self.width.div_ceil(2);
        for row in 0..chroma_height {
            let Some(mark_row) = (row * step_y).checked_sub(self.y).map(|at| at / 2) else {
                continue;
            };
            if mark_row >= self.height.div_ceil(2) {
                break;
            }
            for column in 0..chroma_width {
                let Some(mark_column) = (column * step_x).checked_sub(self.x).map(|at| at / 2)
                else {
                    continue;
                };
                if mark_column >= mark_chroma {
                    break;
                }
                let source = mark_row * mark_chroma + mark_column;
                let share = self.chroma_alpha[source];
                if share > 0.0 {
                    let at = row * chroma_width + column;
                    picture.u[at] = blend(picture.u[at], self.cb[source], share);
                    picture.v[at] = blend(picture.v[at], self.cr[source], share);
                }
            }
        }
    }
}
