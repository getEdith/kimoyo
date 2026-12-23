use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
#[cfg(target_os = "macos")]
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use serde::Deserialize;

#[cfg(not(target_os = "macos"))]
use super::camera_layer::shadow_mask;
#[cfg(target_os = "macos")]
use super::camera_layer::{BLUR_PER_WIDTH, DROP_PER_HEIGHT};
use super::camera_layer::{Pip, ShadowMask, Shape, coverage};
use super::common::invalid;
#[cfg(target_os = "macos")]
use super::core_image;
use super::cursor_layer::FloatRect;
use super::linear::{
    Affine, LinearCanvas, Mapped, Output, Planes, linear_from_display_p3, srgb_to_linear,
};
use super::timeline::Kind;
use super::transition_layer::blur;
use crate::tools::image::profile::Space;

const PADDING_MAX: f64 = 25.0;
const RADIUS_MAX: f64 = 50.0;
const SHADOW_MAX: f64 = 100.0;
const BLUR_MAX: f64 = 1000.0;
const BLUR_WIDTH: f64 = 1920.0;
const WHOLE_SLACK: f64 = 1e-3;
const WEIGHT_STEPS: f64 = 256.0;
const LINEAR_STEPS: f32 = 4095.0;
const CODE_STEPS: f32 = 16.0;
#[cfg(target_os = "macos")]
const HALF_FLOAT_SPLIT: f32 = 8193.0;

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

#[derive(Clone, Copy)]
enum PaperSampling {
    Linear,
    Encoded,
}

impl PaperSampling {
    fn texel(self, [red, green, blue, alpha]: [u8; 4]) -> [f32; 4] {
        let alpha = f32::from(alpha) / 255.0;
        let colour = [red, green, blue].map(|code| match self {
            Self::Linear => {
                (srgb_to_linear(f32::from(code) / 255.0) * LINEAR_STEPS).round() * alpha
            }
            Self::Encoded => f32::from(code) * CODE_STEPS * alpha,
        });
        [colour[0], colour[1], colour[2], alpha]
    }

    fn linear(self, [red, green, blue, alpha]: [f32; 4]) -> [f32; 4] {
        let colour = [red, green, blue].map(|value| match self {
            Self::Linear => value.round() / LINEAR_STEPS,
            Self::Encoded => {
                let shown = alpha.max(f32::EPSILON);
                srgb_to_linear(value.round() / (255.0 * CODE_STEPS) / shown) * alpha
            }
        });
        [colour[0], colour[1], colour[2], alpha]
    }
}

fn integral(length: f64) -> f64 {
    (length - 1e-6).ceil()
}

fn in_canvas_space(space: Space, [red, green, blue, alpha]: [f32; 4]) -> [f32; 4] {
    if space != Space::DisplayP3 {
        return [red, green, blue, alpha];
    }
    let [red, green, blue] = linear_from_display_p3([red, green, blue]);
    [red, green, blue, alpha]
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
    let (width, height) = (canvas.width as f64, canvas.height as f64);
    let scale = (width / paper_width as f64).max(height / paper_height as f64);
    let (wide, tall) = (paper_width as f64 * scale, paper_height as f64 * scale);
    let spill = (wide - width).max(tall - height);
    let sampling = if spill > 1e-6 && spill < 1.0 {
        PaperSampling::Encoded
    } else {
        PaperSampling::Linear
    };
    let texels: Vec<[f32; 4]> = image
        .pixels()
        .map(|pixel| sampling.texel(pixel.0))
        .collect();
    let texel = |x: i64, y: i64| {
        let column = x.clamp(0, paper_width as i64 - 1) as usize;
        let row = y.clamp(0, paper_height as i64 - 1) as usize;
        texels[row * paper_width + column]
    };
    let left = (width - integral(wide)) / 2.0;
    let top = height / 2.0 + integral(tall) / 2.0 - tall;
    let place = |at: usize, start: f64, side: f64| {
        let first = -start / scale;
        let last = ((side - start) / scale - 1.0).max(first);
        let along = ((at as f64 + 0.5 - start) / scale - 0.5).clamp(first, last);
        let part = ((along - along.floor()) * WEIGHT_STEPS).round() / WEIGHT_STEPS;
        (along.floor() as i64, part as f32)
    };
    canvas.rows(0..canvas.height, |y, row| {
        let (line, fy) = place(y, top, height);
        for (x, pixel) in row.iter_mut().enumerate() {
            let (column, fx) = place(x, left, width);
            let corners = [
                (texel(column, line), (1.0 - fx) * (1.0 - fy)),
                (texel(column + 1, line), fx * (1.0 - fy)),
                (texel(column, line + 1), (1.0 - fx) * fy),
                (texel(column + 1, line + 1), fx * fy),
            ];
            let mixed = corners.iter().fold([0.0; 4], |sum, (value, weight)| {
                std::array::from_fn(|channel| value[channel].mul_add(*weight, sum[channel]))
            });
            *pixel = in_canvas_space(space, sampling.linear(mixed));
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
    blur(&mut canvas, backdrop.blur * width as f64 / BLUR_WIDTH)?;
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
    let outward = |low: f64, high: f64, side: usize| {
        (
            (low + WHOLE_SLACK).floor().max(0.0),
            (high - WHOLE_SLACK).ceil().min(side as f64),
        )
    };
    let (left, right) = outward(left, right, canvas.0);
    let (top, bottom) = outward(top, bottom, canvas.1);
    FloatRect {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}

fn span(low: f64, high: f64, limit: usize) -> std::ops::Range<usize> {
    let start = (low.floor().max(0.0) as usize).min(limit);
    let end = (high.ceil().max(0.0) as usize).clamp(start, limit);
    start..end
}

#[cfg(target_os = "macos")]
fn half_float(value: f32) -> f32 {
    let split = value * HALF_FLOAT_SPLIT;
    split - (split - value)
}

#[cfg(target_os = "macos")]
fn upright((_, height): (usize, usize), mask: FloatRect) -> CGRect {
    CGRect::new(
        CGPoint::new(mask.x, height as f64 - mask.y - mask.height),
        CGSize::new(mask.width, mask.height),
    )
}

#[cfg(target_os = "macos")]
fn drawn_mask(canvas: (usize, usize), pip: &Pip) -> Result<Option<Vec<f32>>> {
    let (mask, radius) = pip.mask();
    core_image::rounded(upright(canvas, mask), radius, canvas).map(Some)
}

#[cfg(not(target_os = "macos"))]
#[expect(clippy::unnecessary_wraps, reason = "Core Image can fail on macOS")]
fn drawn_mask(_: (usize, usize), _: &Pip) -> Result<Option<Vec<f32>>> {
    Ok(None)
}

#[cfg(target_os = "macos")]
fn shade(canvas: (usize, usize), pip: &Pip, opacity: f64) -> Result<ShadowMask> {
    let (mask, radius) = pip.mask();
    let drop = canvas.1 as f64 / DROP_PER_HEIGHT;
    let margin = drop.ceil();
    let shadow = core_image::shadow(
        upright(canvas, mask),
        radius,
        (opacity, canvas.0 as f64 / BLUR_PER_WIDTH),
        (canvas.0, canvas.1 + 2 * margin as usize),
        margin,
    )?;
    let part = (((margin - drop) * WEIGHT_STEPS).round() / WEIGHT_STEPS) as f32;
    let coverage = (0..canvas.0 * canvas.1)
        .map(|index| half_float(shadow[index] * (1.0 - part) + shadow[index + canvas.0] * part))
        .collect();
    Ok(ShadowMask {
        coverage,
        size: canvas,
        origin: (0, 0),
    })
}

#[cfg(not(target_os = "macos"))]
#[expect(clippy::unnecessary_wraps, reason = "Core Image can fail on macOS")]
fn shade(canvas: (usize, usize), pip: &Pip, opacity: f64) -> Result<ShadowMask> {
    let mut shade = shadow_mask(canvas, pip);
    for weight in &mut shade.coverage {
        *weight *= opacity as f32;
    }
    Ok(shade)
}

pub(super) fn paint_framed(
    canvas: &mut LinearCanvas,
    mapped: &Mapped<'_, impl Planes>,
    placed: Affine,
    source: (f64, f64),
    frame: Frame,
    view: Option<Affine>,
) -> Result<()> {
    let size = (canvas.width, canvas.height);
    if !frame.masked() {
        let forward = view
            .and_then(Affine::inverse)
            .map_or(placed, |zoomed| zoomed.after(placed));
        let rect = bounding(forward, source, size);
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
                if let Some(over) = mapped.at(x, y) {
                    let keep = 1.0 - over[3];
                    row[x] = std::array::from_fn(|channel| over[channel] + row[x][channel] * keep);
                }
            }
        });
        return Ok(());
    }
    let rect = bounding(placed, source, size);
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return Ok(());
    }
    let pip = Pip {
        rect,
        shape: Shape::Rounded,
        radius: frame.radius,
        mirror: false,
        shadow: frame.shadow,
    };
    if frame.shadow > 0.0 {
        let shade = shade(size, &pip, frame.shadow / SHADOW_MAX)?;
        let shadow = [0.0, 0.0, 0.0, 1.0];
        if let Some(view) = view {
            let mut above = LinearCanvas::blank(size.0, size.1, canvas.output);
            above.fill(&shade.coverage, shade.size, shade.origin, shadow);
            canvas.paint_canvas_through(&above, view);
        } else {
            canvas.fill(&shade.coverage, shade.size, shade.origin, shadow);
        }
    }
    let (mask, radius) = pip.mask();
    let to_mask = view.unwrap_or(Affine::IDENTITY);
    let drawn = if view.is_none() {
        drawn_mask(size, &pip)?
    } else {
        None
    };
    let (columns, lines) = if view.is_some() || drawn.is_some() {
        (0..size.0, 0..size.1)
    } else {
        (
            span(mask.x, mask.x + mask.width, size.0),
            span(mask.y, mask.y + mask.height, size.1),
        )
    };
    canvas.rows(lines, |y, row| {
        for x in columns.clone() {
            let weight = drawn.as_ref().map_or_else(
                || {
                    let (mask_x, mask_y) = to_mask.apply(x as f32 + 0.5, y as f32 + 0.5);
                    coverage(mask, radius, f64::from(mask_x), f64::from(mask_y))
                },
                |drawn| drawn[y * size.0 + x],
            );
            if weight <= 0.0 {
                continue;
            }
            let over = mapped.at(x, y).unwrap_or([0.0; 4]);
            row[x] = std::array::from_fn(|channel| {
                over[channel] * weight + row[x][channel] * (1.0 - weight)
            });
        }
    });
    Ok(())
}

#[cfg(test)]
#[path = "backdrop_layer_tests.rs"]
mod tests;
