use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use anyhow::{Context, Result};
use image::{GrayImage, Luma, Rgba, RgbaImage};
use imageproc::distance_transform::euclidean_squared_distance_transform;

use super::common::blend;
use crate::tools::fonts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Bold,
    Mono,
}

impl Face {
    pub fn font(self) -> Result<FontRef<'static>> {
        let bytes = match self {
            Self::Regular => fonts::SANS,
            Self::Bold => fonts::SANS_BOLD,
            Self::Mono => fonts::MONO,
        };
        FontRef::try_from_slice(bytes).context("the embedded font could not be read")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl Mask {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0.0; width as usize * height as usize],
        }
    }

    pub fn get(&self, x: u32, y: u32) -> f32 {
        self.data
            .get(y as usize * self.width as usize + x as usize)
            .copied()
            .unwrap_or(0.0)
    }

    fn raise(&mut self, x: i64, y: i64, value: f32) {
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return;
        }
        let index = y as usize * self.width as usize + x as usize;
        if let Some(cell) = self.data.get_mut(index) {
            *cell = cell.max(value.clamp(0.0, 1.0));
        }
    }
}

pub fn line_width(font: &FontRef<'_>, size: f32, line: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    let mut width = 0.0;
    let mut previous = None;
    for c in line.chars() {
        let id = scaled.glyph_id(c);
        if let Some(prev) = previous {
            width += scaled.kern(prev, id);
        }
        width += scaled.h_advance(id);
        previous = Some(id);
    }
    width
}

pub fn line_height(font: &FontRef<'_>, size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    scaled.ascent() - scaled.descent() + scaled.line_gap()
}

pub fn wrap(font: &FontRef<'_>, size: f32, text: &str, max_width: Option<f32>) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let Some(limit) = max_width else {
            lines.push(paragraph.to_owned());
            continue;
        };
        let mut current = String::new();
        for word in paragraph.split(' ') {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if current.is_empty() || line_width(font, size, &candidate) <= limit {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                word.clone_into(&mut current);
            }
        }
        lines.push(current);
    }
    lines
}

pub fn block_size(font: &FontRef<'_>, size: f32, lines: &[String]) -> (f32, f32) {
    let width = lines
        .iter()
        .map(|line| line_width(font, size, line))
        .fold(0.0, f32::max);
    (width, line_height(font, size) * lines.len() as f32)
}

pub fn render(font: &FontRef<'_>, size: f32, lines: &[String], align: Align) -> Mask {
    let scaled = font.as_scaled(PxScale::from(size));
    let (block_width, block_height) = block_size(font, size, lines);
    let pad = (size * 0.1).ceil() as u32 + 2;
    let mut mask = Mask::new(
        block_width.ceil() as u32 + pad * 2,
        block_height.ceil() as u32 + pad * 2,
    );
    let height = line_height(font, size);
    for (index, line) in lines.iter().enumerate() {
        let width = line_width(font, size, line);
        let mut x = pad as f32
            + match align {
                Align::Left => 0.0,
                Align::Center => (block_width - width) / 2.0,
                Align::Right => block_width - width,
            };
        let baseline = pad as f32 + height * index as f32 + scaled.ascent();
        let mut previous = None;
        for c in line.chars() {
            let id = scaled.glyph_id(c);
            if let Some(prev) = previous {
                x += scaled.kern(prev, id);
            }
            let glyph = id.with_scale_and_position(PxScale::from(size), point(x, baseline));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    mask.raise(
                        bounds.min.x as i64 + i64::from(gx),
                        bounds.min.y as i64 + i64::from(gy),
                        coverage,
                    );
                });
            }
            x += scaled.h_advance(id);
            previous = Some(id);
        }
    }
    mask
}

pub fn dilate(mask: &Mask, radius: u32) -> Mask {
    if radius == 0 {
        return mask.clone();
    }
    let width = mask.width + radius * 2;
    let height = mask.height + radius * 2;
    let inside = |x: u32, y: u32| -> f32 {
        if x < radius || y < radius {
            return 0.0;
        }
        mask.get(x - radius, y - radius)
    };
    let seeds = GrayImage::from_fn(width, height, |x, y| {
        Luma([if inside(x, y) >= 0.5 { 255 } else { 0 }])
    });
    let distances = euclidean_squared_distance_transform(&seeds);
    let mut out = Mask::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let distance = distances.get_pixel(x, y).0[0].sqrt() as f32;
            let ring = (radius as f32 + 0.5 - distance).clamp(0.0, 1.0);
            out.raise(i64::from(x), i64::from(y), ring.max(inside(x, y)));
        }
    }
    out
}

pub fn paint(canvas: &mut RgbaImage, mask: &Mask, x: i64, y: i64, color: Rgba<u8>, opacity: f32) {
    let (cw, ch) = (i64::from(canvas.width()), i64::from(canvas.height()));
    for my in 0..mask.height {
        let py = y + i64::from(my);
        if py < 0 || py >= ch {
            continue;
        }
        for mx in 0..mask.width {
            let px = x + i64::from(mx);
            if px < 0 || px >= cw {
                continue;
            }
            let coverage = mask.get(mx, my);
            if coverage <= 0.0 {
                continue;
            }
            let target = canvas.get_pixel_mut(px as u32, py as u32);
            *target = blend(*target, color, coverage * opacity);
        }
    }
}

pub struct Styled<'a> {
    pub font: &'a FontRef<'a>,
    pub size: f32,
    pub lines: Vec<String>,
    pub align: Align,
    pub stroke: u32,
}

impl Styled<'_> {
    pub fn masks(&self) -> (Mask, Option<Mask>) {
        let fill = render(self.font, self.size, &self.lines, self.align);
        if self.stroke == 0 {
            return (fill, None);
        }
        let outline = dilate(&fill, self.stroke);
        let mut padded = Mask::new(outline.width, outline.height);
        for y in 0..fill.height {
            for x in 0..fill.width {
                padded.raise(
                    i64::from(x + self.stroke),
                    i64::from(y + self.stroke),
                    fill.get(x, y),
                );
            }
        }
        (padded, Some(outline))
    }
}

pub fn fit_size(
    font: &FontRef<'_>,
    text: &str,
    max_width: f32,
    max_height: f32,
    largest: f32,
) -> (f32, Vec<String>) {
    let mut size = largest.max(6.0);
    loop {
        let lines = wrap(font, size, text, Some(max_width));
        let (width, height) = block_size(font, size, &lines);
        if (width <= max_width && height <= max_height) || size <= 6.0 {
            return (size, lines);
        }
        size = (size * 0.92).max(6.0);
    }
}
