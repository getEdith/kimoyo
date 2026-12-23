use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use super::camera_layer::{Pip, Shape, coverage, shadow_mask};
use super::common::invalid;
use super::cursor_layer::FloatRect;
use super::h264::Picture;
use super::linear::{
    Affine, LinearCanvas, Output, linear_from_display_p3, linear_to_srgb,
    linear_to_video_gamma_extended, srgb_to_linear, ycbcr_through,
};
use super::timeline::Kind;
use super::transition_layer::blur;
use crate::tools::image::profile::Space;

const PADDING_MAX: f64 = 25.0;
const RADIUS_MAX: f64 = 50.0;
const SHADOW_MAX: f64 = 100.0;
const BLUR_MAX: f64 = 1000.0;
const BLUR_WIDTH: f64 = 1920.0;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BackdropSpec {
    #[serde(default)]
    padding: f64,
    #[serde(default)]
    radius: f64,
    #[serde(default)]
    shadow: f64,
    #[serde(default)]
    gradient: Option<String>,
    #[serde(default)]
    wallpaper: Option<String>,
    #[serde(default)]
    blur: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Frame {
    pub padding: f64,
    pub radius: f64,
    pub shadow: f64,
}

impl Frame {
    pub(super) fn shrink(&self) -> f64 {
        1.0 - 2.0 * self.padding
    }

    const fn masked(&self) -> bool {
        self.radius > 0.0 || self.shadow > 0.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Fill {
    Color([f32; 3]),
    Gradient([f32; 3], [f32; 3]),
    Wallpaper(PathBuf),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Backdrop {
    pub fill: Fill,
    pub blur: f64,
    pub frame: Frame,
}

fn within(value: f64, high: f64, name: &str) -> Result<f64> {
    if value.is_finite() && (0.0..=high).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "`backdrop.{name}` must be from 0 to {high}"
        )))
    }
}

fn linear_rgb(color: [u8; 3]) -> [f32; 3] {
    color.map(|channel| srgb_to_linear(f32::from(channel) / 255.0))
}

pub(super) fn resolve(
    spec: BackdropSpec,
    background: [u8; 3],
    source: &dyn Fn(&str) -> Option<(Kind, PathBuf)>,
) -> Result<Backdrop> {
    let frame = Frame {
        padding: within(spec.padding, PADDING_MAX, "padding")? / 100.0,
        radius: within(spec.radius, RADIUS_MAX, "radius")?,
        shadow: within(spec.shadow, SHADOW_MAX, "shadow")?,
    };
    let blur = within(spec.blur, BLUR_MAX, "blur")?;
    let fill = match (spec.gradient, spec.wallpaper) {
        (Some(_), Some(_)) => {
            return Err(invalid(
                "`backdrop` takes either `gradient` or `wallpaper`, not both",
            ));
        }
        (Some(end), None) => {
            let parsed = crate::tools::image::parse_color(&end)
                .map_err(|_| invalid(format!("`backdrop.gradient` {end:?} is not a color")))?;
            Fill::Gradient(
                linear_rgb(background),
                linear_rgb([parsed[0], parsed[1], parsed[2]]),
            )
        }
        (None, Some(id)) => {
            let (kind, path) = source(&id).ok_or_else(|| {
                invalid(format!("`backdrop.wallpaper`: no source has the id `{id}`"))
            })?;
            if kind != Kind::Image {
                return Err(invalid(format!(
                    "`backdrop.wallpaper`: source `{id}` must be a picture (kind image)"
                )));
            }
            Fill::Wallpaper(path)
        }
        (None, None) => Fill::Color(linear_rgb(background)),
    };
    Ok(Backdrop { fill, blur, frame })
}

fn solid(canvas: &mut LinearCanvas, color: [f32; 3]) {
    let height = canvas.height;
    canvas.rows(0..height, |_, row| {
        for pixel in row.iter_mut() {
            *pixel = [color[0], color[1], color[2], 1.0];
        }
    });
}

fn gradient(canvas: &mut LinearCanvas, start: [f32; 3], end: [f32; 3]) {
    let (width, height) = (canvas.width as f64, canvas.height as f64);
    let length = width.mul_add(width, height * height);
    canvas.rows(0..canvas.height, |y, row| {
        let down = (y as f64 + 0.5) * height;
        for (x, pixel) in row.iter_mut().enumerate() {
            let along = ((x as f64 + 0.5).mul_add(width, down) / length).clamp(0.0, 1.0) as f32;
            *pixel = [
                (end[0] - start[0]).mul_add(along, start[0]),
                (end[1] - start[1]).mul_add(along, start[1]),
                (end[2] - start[2]).mul_add(along, start[2]),
                1.0,
            ];
        }
    });
}

fn integral(length: f64) -> f64 {
    (length - 1e-6).ceil()
}

fn wallpaper(canvas: &mut LinearCanvas, path: &Path, space: Space) -> Result<()> {
    let image = crate::tools::image::load_in(path, space)
        .with_context(|| format!("cannot read the backdrop wallpaper {}", path.display()))?
        .to_rgba8();
    let (paper_width, paper_height) = (image.width() as usize, image.height() as usize);
    if paper_width == 0 || paper_height == 0 {
        return Err(invalid(format!(
            "the backdrop wallpaper {} has no pixels",
            path.display()
        )));
    }
    let texels: Vec<[f32; 4]> = image
        .pixels()
        .map(|pixel| {
            let alpha = f32::from(pixel[3]) / 255.0;
            let linear = [0, 1, 2].map(|channel| srgb_to_linear(f32::from(pixel[channel]) / 255.0));
            let [red, green, blue] = if space == Space::DisplayP3 {
                linear_from_display_p3(linear)
            } else {
                linear
            };
            [red * alpha, green * alpha, blue * alpha, alpha]
        })
        .collect();
    let texel = |x: i64, y: i64| {
        let column = x.clamp(0, paper_width as i64 - 1) as usize;
        let row = y.clamp(0, paper_height as i64 - 1) as usize;
        texels[row * paper_width + column]
    };
    let (width, height) = (canvas.width as f64, canvas.height as f64);
    let scale = (width / paper_width as f64).max(height / paper_height as f64);
    let left = (width - integral(paper_width as f64 * scale)) / 2.0;
    let top =
        height / 2.0 + integral(paper_height as f64 * scale) / 2.0 - paper_height as f64 * scale;
    canvas.rows(0..canvas.height, |y, row| {
        let v = (y as f64 + 0.5 - top) / scale - 0.5;
        let (line, fy) = (v.floor(), (v - v.floor()) as f32);
        for (x, pixel) in row.iter_mut().enumerate() {
            let u = (x as f64 + 0.5 - left) / scale - 0.5;
            let (column, fx) = (u.floor(), (u - u.floor()) as f32);
            let (column, line) = (column as i64, line as i64);
            let corners = [
                (texel(column, line), (1.0 - fx) * (1.0 - fy)),
                (texel(column + 1, line), fx * (1.0 - fy)),
                (texel(column, line + 1), (1.0 - fx) * fy),
                (texel(column + 1, line + 1), fx * fy),
            ];
            *pixel = corners.iter().fold([0.0; 4], |sum, (value, weight)| {
                std::array::from_fn(|channel| value[channel].mul_add(*weight, sum[channel]))
            });
        }
    });
    Ok(())
}

pub(super) fn render(
    backdrop: &Backdrop,
    (width, height): (usize, usize),
    space: Space,
) -> Result<LinearCanvas> {
    let mut canvas = LinearCanvas::blank(width, height, Output::Rec709);
    match &backdrop.fill {
        Fill::Color(color) => solid(&mut canvas, *color),
        Fill::Gradient(start, end) => gradient(&mut canvas, *start, *end),
        Fill::Wallpaper(path) => wallpaper(&mut canvas, path, space)?,
    }
    blur(&mut canvas, backdrop.blur * width as f64 / BLUR_WIDTH);
    Ok(canvas)
}

fn bounding(forward: Affine, (width, height): (f64, f64), canvas: (usize, usize)) -> FloatRect {
    let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)]
        .map(|(x, y)| forward.apply(x as f32, y as f32));
    let pick = |axis: fn(&(f32, f32)) -> f32| {
        let low = corners.iter().map(axis).fold(f32::INFINITY, f32::min);
        let high = corners.iter().map(axis).fold(f32::NEG_INFINITY, f32::max);
        (f64::from(low), f64::from(high))
    };
    let (left, right) = pick(|point| point.0);
    let (top, bottom) = pick(|point| point.1);
    let (left, top) = (left.max(0.0), top.max(0.0));
    let (right, bottom) = (right.min(canvas.0 as f64), bottom.min(canvas.1 as f64));
    FloatRect {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}

pub(super) struct Framed<'a> {
    pub picture: &'a Picture,
    pub to_source: Affine,
    pub source: (f64, f64, f64, f64),
    pub opacity: f32,
    pub grade: &'a (dyn Fn([f32; 3]) -> [f32; 3] + Sync),
}

fn edge_coverage(position: f32, length: f32) -> f32 {
    (0.5 + position.min(length - position)).clamp(0.0, 1.0)
}

fn encode_extended(output: Output, linear: f32) -> f32 {
    match output {
        Output::Rec709 => linear_to_video_gamma_extended(linear),
        Output::DisplayP3 => linear_to_srgb(linear),
    }
}

fn sampled(
    framed: &Framed<'_>,
    (output, pictures): (Output, Output),
    x: usize,
    y: usize,
) -> Option<[f32; 4]> {
    let (left, top, width, height) = framed.source;
    let (width, height) = (width as f32, height as f32);
    let (u, v) = framed.to_source.apply(x as f32 + 0.5, y as f32 + 0.5);
    let alpha = edge_coverage(u, width) * edge_coverage(v, height);
    if alpha <= 0.0 || framed.opacity <= 0.0 {
        return None;
    }
    let column = u.clamp(0.5, (width - 0.5).max(0.5)) + left as f32;
    let line = v.clamp(0.5, (height - 0.5).max(0.5)) + top as f32;
    let encoded = ycbcr_through(framed.picture, column, line);
    let linear = encoded.map(|value| pictures.to_linear(value));
    let linear = (framed.grade)(
        if pictures == Output::DisplayP3 && output == Output::Rec709 {
            linear_from_display_p3(linear)
        } else {
            linear
        },
    );
    let premultiplied = if alpha < 1.0 {
        linear.map(|value| output.to_linear(encode_extended(output, value) * alpha))
    } else {
        linear
    };
    let opacity = framed.opacity;
    Some([
        premultiplied[0] * opacity,
        premultiplied[1] * opacity,
        premultiplied[2] * opacity,
        alpha * opacity,
    ])
}

fn span(low: f64, high: f64, limit: usize) -> std::ops::Range<usize> {
    let start = (low.floor().max(0.0) as usize).min(limit);
    let end = (high.ceil().max(0.0) as usize).clamp(start, limit);
    start..end
}

pub(super) fn paint_framed(canvas: &mut LinearCanvas, framed: &Framed<'_>, frame: Frame) {
    let size = (canvas.width, canvas.height);
    let spaces = (canvas.output, canvas.pictures());
    let Some(forward) = framed.to_source.inverse() else {
        return;
    };
    let rect = bounding(forward, (framed.source.2, framed.source.3), size);
    if !frame.masked() {
        let fringe =
            0.5 * f64::from(
                forward
                    .a
                    .abs()
                    .max(forward.b.abs())
                    .max(forward.c.abs())
                    .max(forward.d.abs()),
            ) + 1.0;
        let columns = span(rect.x - fringe, rect.x + rect.width + fringe, size.0);
        let lines = span(rect.y - fringe, rect.y + rect.height + fringe, size.1);
        canvas.rows(lines, |y, row| {
            for x in columns.clone() {
                if let Some(over) = sampled(framed, spaces, x, y) {
                    let keep = 1.0 - over[3];
                    row[x] = std::array::from_fn(|channel| over[channel] + row[x][channel] * keep);
                }
            }
        });
        return;
    }
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let pip = Pip {
        rect,
        shape: Shape::Rounded,
        radius: frame.radius,
        mirror: false,
        shadow: frame.shadow,
    };
    if frame.shadow > 0.0 {
        let shade = shadow_mask(size, &pip);
        let opacity = (frame.shadow / SHADOW_MAX) as f32;
        canvas.fill(
            &shade.coverage,
            shade.size,
            shade.origin,
            [0.0, 0.0, 0.0, opacity],
        );
    }
    let (mask, radius) = pip.mask();
    let columns = span(mask.x, mask.x + mask.width, size.0);
    let lines = span(mask.y, mask.y + mask.height, size.1);
    canvas.rows(lines, |y, row| {
        let centre_y = y as f64 + 0.5;
        for x in columns.clone() {
            let weight = coverage(mask, radius, x as f64 + 0.5, centre_y);
            if weight <= 0.0 {
                continue;
            }
            let over = sampled(framed, spaces, x, y).unwrap_or([0.0; 4]);
            row[x] = std::array::from_fn(|channel| {
                over[channel] * weight + row[x][channel] * (1.0 - weight)
            });
        }
    });
}

#[cfg(test)]
#[path = "backdrop_layer_tests.rs"]
mod tests;
