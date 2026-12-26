use anyhow::Result;
use serde::Deserialize;

use super::common::invalid;
use super::linear::{Affine, FrameTime, Layer, LinearCanvas};

const BLUR_SHARE: f64 = 0.025;
const ZOOM_GAIN: f64 = 0.2;
const DURATION_MAX: f64 = 3600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Fade,
    Flash,
    Blur,
    Zoom,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransitionSpec {
    at: u64,
    kind: Kind,
    duration: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Edge {
    pub at: u64,
    pub cut: f64,
    pub half: f64,
    pub kind: Kind,
}

impl Edge {
    pub(super) fn intensity(&self, seconds: f64) -> Option<f64> {
        let distance = (seconds - self.cut).abs();
        (distance < self.half).then_some(1.0 - distance / self.half)
    }
}

pub struct TransitionLayer {
    size: (usize, usize),
    edges: Vec<Edge>,
}

pub(super) fn seconds((num, den): (u32, u32), frame: u64) -> f64 {
    (frame as f64 * f64::from(den)) / f64::from(num)
}

pub(super) fn edges(specs: &[TransitionSpec], rate: (u32, u32), length: u64) -> Result<Vec<Edge>> {
    let mut edges = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let owner = format!("transition {index}");
        if !spec.duration.is_finite() || spec.duration <= 0.0 || spec.duration > DURATION_MAX {
            return Err(invalid(format!(
                "{owner}: `duration` must be more than 0 and at most {DURATION_MAX} seconds"
            )));
        }
        if spec.at >= length {
            return Err(invalid(format!(
                "{owner}: `at` {} is past the end of the {length} frame timeline",
                spec.at
            )));
        }
        edges.push(Edge {
            at: spec.at,
            cut: seconds(rate, spec.at),
            half: spec.duration / 2.0,
            kind: spec.kind,
        });
    }
    edges.sort_by_key(|edge| edge.at);
    if let Some(pair) = edges.windows(2).find(|pair| pair[0].at == pair[1].at) {
        return Err(invalid(format!(
            "two transitions sit on frame {}",
            pair[0].at
        )));
    }
    Ok(edges)
}

pub(super) fn layer(edges: &[Edge], size: (usize, usize)) -> Option<Box<dyn Layer>> {
    (!edges.is_empty()).then(|| {
        Box::new(TransitionLayer {
            size,
            edges: edges.to_vec(),
        }) as Box<dyn Layer>
    })
}

impl TransitionLayer {
    pub(super) fn find(&self, time: FrameTime) -> Option<(Edge, f64)> {
        self.edges
            .iter()
            .find_map(|edge| edge.intensity(time.seconds).map(|amount| (*edge, amount)))
    }
}

impl Layer for TransitionLayer {
    fn active(&self, time: FrameTime) -> bool {
        self.find(time).is_some()
    }

    fn view(&self, time: FrameTime) -> Option<Affine> {
        let (edge, intensity) = self.find(time)?;
        (edge.kind == Kind::Zoom).then(|| zoom_view(self.size, 1.0 + ZOOM_GAIN * eased(intensity)))
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()> {
        if let Some((edge, intensity)) = self.find(time) {
            apply(canvas, edge.kind, intensity)?;
        }
        Ok(())
    }
}

pub(super) fn eased(intensity: f64) -> f64 {
    let amount = intensity.clamp(0.0, 1.0);
    amount * amount * (3.0 - 2.0 * amount)
}

pub(super) fn apply(canvas: &mut LinearCanvas, kind: Kind, intensity: f64) -> Result<()> {
    let amount = intensity.clamp(0.0, 1.0);
    let eased = eased(amount);
    if kind == Kind::Blur {
        let longest = canvas.width.max(canvas.height) as f64;
        blur(canvas, longest * BLUR_SHARE * eased)?;
    }
    let target = if kind == Kind::Flash { 1.0 } else { 0.0 };
    dissolve(canvas, target, amount as f32);
    Ok(())
}

pub(super) fn zoom_view((width, height): (usize, usize), scale: f64) -> Affine {
    let (centre_x, centre_y) = (width as f64 / 2.0, height as f64 / 2.0);
    Affine {
        a: (1.0 / scale) as f32,
        b: 0.0,
        c: 0.0,
        d: (1.0 / scale) as f32,
        tx: (centre_x - centre_x / scale) as f32,
        ty: (centre_y - centre_y / scale) as f32,
    }
}

pub(super) fn dissolve(canvas: &mut LinearCanvas, target: f32, amount: f32) {
    if amount <= 0.0 {
        return;
    }
    let keep = 1.0 - amount;
    let height = canvas.height;
    let goal = [target, target, target, 1.0];
    canvas.rows(0..height, |_, row| {
        for pixel in row.iter_mut() {
            for (channel, aim) in pixel.iter_mut().zip(goal) {
                *channel = *channel * keep + aim * amount;
            }
        }
    });
}

pub(super) fn blur_kernel(radius: f64) -> Vec<f32> {
    blur_kernel_reaching(radius, 3.0)
}

pub(super) fn blur_kernel_reaching(sigma: f64, sigmas: f64) -> Vec<f32> {
    let reach = (sigma * sigmas).ceil() as i64;
    let below = |x: f64| libm::erf(x / (sigma * std::f64::consts::SQRT_2));
    let weights: Vec<f64> = (-reach..=reach)
        .map(|offset| below(offset as f64 + 0.5) - below(offset as f64 - 0.5))
        .collect();
    let total: f64 = weights.iter().sum();
    weights
        .iter()
        .map(|weight| (weight / total) as f32)
        .collect()
}

pub(super) fn blur(canvas: &mut LinearCanvas, radius: f64) -> Result<()> {
    if radius > 0.0 {
        gaussian(canvas, radius)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn gaussian(canvas: &mut LinearCanvas, radius: f64) -> Result<()> {
    let size = (canvas.width, canvas.height);
    super::core_image::blur(canvas.pixels_mut(), size, radius)
}

#[cfg(not(target_os = "macos"))]
#[expect(clippy::unnecessary_wraps, reason = "Core Image can fail on macOS")]
fn gaussian(canvas: &mut LinearCanvas, radius: f64) -> Result<()> {
    let kernel = blur_kernel(radius);
    let reach = (kernel.len() / 2) as i64;
    let (width, height) = (canvas.width, canvas.height);
    let source = canvas.clone();
    let mut across = source.clone();
    across.rows(0..height, |y, row| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let mut sum = [0.0f32; 4];
            for (tap, weight) in kernel.iter().enumerate() {
                let column = (x as i64 + tap as i64 - reach).clamp(0, width as i64 - 1) as usize;
                let texel = source.pixel(column, y);
                for (total, value) in sum.iter_mut().zip(texel) {
                    *total += value * weight;
                }
            }
            *pixel = sum;
        }
    });
    canvas.rows(0..height, |y, row| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let mut sum = [0.0f32; 4];
            for (tap, weight) in kernel.iter().enumerate() {
                let line = (y as i64 + tap as i64 - reach).clamp(0, height as i64 - 1) as usize;
                let texel = across.pixel(x, line);
                for (total, value) in sum.iter_mut().zip(texel) {
                    *total += value * weight;
                }
            }
            *pixel = sum;
        }
    });
    Ok(())
}

#[cfg(test)]
#[path = "transition_layer_tests.rs"]
mod tests;
