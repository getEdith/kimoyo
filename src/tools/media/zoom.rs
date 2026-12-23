use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use serde::Deserialize;

use super::clip_effects::{self, Crop, Place};
use super::common::invalid;
use super::cursor_layer::{self, Sample};
use super::linear::Affine;
use super::timeline::{Layer, Rect, Scaling};

pub(super) const SCALE_MIN: f64 = 1.0;
pub(super) const SCALE_MAX: f64 = 16.0;
const RAMP_MS: f64 = 250.0;

pub(super) type Track = Vec<Sample>;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Focus {
    x: f64,
    y: f64,
}

impl Default for Focus {
    fn default() -> Self {
        Self { x: 0.5, y: 0.5 }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ZoomSpec {
    start: u64,
    end: u64,
    scale: f64,
    #[serde(default)]
    focus: Focus,
    #[serde(default)]
    follow_cursor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Zoom {
    pub start: u64,
    pub end: u64,
    pub start_ms: f64,
    pub end_ms: f64,
    pub scale: f64,
    pub focus: (f64, f64),
    pub follow_cursor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct State {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

impl State {
    pub(super) const IDENTITY: Self = Self {
        scale: 1.0,
        x: 0.5,
        y: 0.5,
    };
}

pub(super) fn milliseconds((num, den): (u32, u32), frame: u64) -> f64 {
    frame as f64 * 1000.0 * f64::from(den) / f64::from(num)
}

pub(super) fn zooms(specs: &[ZoomSpec], rate: (u32, u32), length: u64) -> Result<Vec<Zoom>> {
    let mut zooms = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let owner = format!("zoom {index}");
        if spec.start >= spec.end {
            return Err(invalid(format!("{owner}: `start` must be before `end`")));
        }
        if spec.end > length {
            return Err(invalid(format!(
                "{owner}: `end` {} is past the end of the {length} frame timeline",
                spec.end
            )));
        }
        if !spec.scale.is_finite() || !(SCALE_MIN..=SCALE_MAX).contains(&spec.scale) {
            return Err(invalid(format!(
                "{owner}: `scale` must be from {SCALE_MIN} to {SCALE_MAX}"
            )));
        }
        let Focus { x, y } = spec.focus;
        if ![x, y].iter().all(|value| (0.0..=1.0).contains(value)) {
            return Err(invalid(format!(
                "{owner}: `focus.x` and `focus.y` must be from 0 to 1"
            )));
        }
        zooms.push(Zoom {
            start: spec.start,
            end: spec.end,
            start_ms: milliseconds(rate, spec.start),
            end_ms: milliseconds(rate, spec.end),
            scale: spec.scale,
            focus: (x, y),
            follow_cursor: spec.follow_cursor,
        });
    }
    zooms.sort_by_key(|zoom| zoom.start);
    Ok(zooms)
}

fn ease(fraction: f64) -> f64 {
    let value = fraction.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn mix(from: State, to: State, fraction: f64) -> State {
    let weight = ease(fraction);
    State {
        scale: from.scale + (to.scale - from.scale) * weight,
        x: from.x + (to.x - from.x) * weight,
        y: from.y + (to.y - from.y) * weight,
    }
}

fn half(zoom: &Zoom) -> f64 {
    RAMP_MS.min((zoom.end_ms - zoom.start_ms).max(0.0) / 4.0)
}

fn connected(left: &Zoom, right: &Zoom) -> bool {
    (right.start_ms - left.end_ms).abs() <= half(left) + half(right)
}

pub(super) fn sample(time_ms: f64, zooms: &[Zoom], cursor: Option<(f64, f64)>) -> State {
    let state = |zoom: &Zoom| {
        let (x, y) = match cursor {
            Some(point) if zoom.follow_cursor => point,
            _ => zoom.focus,
        };
        State {
            scale: zoom.scale,
            x,
            y,
        }
    };
    let between = |left: &Zoom, right: &Zoom| {
        let beginning = left.end_ms - half(left);
        let ending = right.start_ms + half(right);
        (ending > beginning && time_ms >= beginning && time_ms <= ending).then(|| {
            mix(
                state(left),
                state(right),
                (time_ms - beginning) / (ending - beginning),
            )
        })
    };
    for (index, zoom) in zooms.iter().enumerate() {
        let previous = index.checked_sub(1).map(|before| &zooms[before]);
        let next = zooms.get(index + 1);
        let margin = half(zoom);
        match previous {
            Some(previous) if connected(previous, zoom) => {
                if let Some(blended) = between(previous, zoom) {
                    return blended;
                }
            }
            _ if margin > 0.0
                && time_ms >= zoom.start_ms - margin
                && time_ms <= zoom.start_ms + margin =>
            {
                return mix(
                    State::IDENTITY,
                    state(zoom),
                    (time_ms - zoom.start_ms + margin) / (2.0 * margin),
                );
            }
            _ => {}
        }
        match next {
            Some(next) if connected(zoom, next) => {
                if let Some(blended) = between(zoom, next) {
                    return blended;
                }
            }
            _ if margin > 0.0
                && time_ms >= zoom.end_ms - margin
                && time_ms <= zoom.end_ms + margin =>
            {
                return mix(
                    state(zoom),
                    State::IDENTITY,
                    (time_ms - zoom.end_ms + margin) / (2.0 * margin),
                );
            }
            _ => {}
        }
        if time_ms >= zoom.start_ms && time_ms <= zoom.end_ms {
            return state(zoom);
        }
    }
    State::IDENTITY
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Framing {
    pub crop: (f64, f64, f64, f64),
    pub scale: (f64, f64),
    pub origin: (f64, f64),
}

impl Framing {
    pub(super) fn new(source: (usize, usize), rect: (f64, f64, f64, f64), fit: Scaling) -> Self {
        let (width, height) = (source.0.max(1) as f64, source.1.max(1) as f64);
        let (x, y, rect_w, rect_h) = rect;
        let whole = (0.0, 0.0, width, height);
        match fit {
            Scaling::Stretch => Self {
                crop: whole,
                scale: (rect_w / width, rect_h / height),
                origin: (x, y),
            },
            Scaling::Fit => {
                let scale = (rect_w / width).min(rect_h / height);
                Self {
                    crop: whole,
                    scale: (scale, scale),
                    origin: (
                        x + (rect_w - width * scale) / 2.0,
                        y + (rect_h - height * scale) / 2.0,
                    ),
                }
            }
            Scaling::Fill => {
                let aspect = rect_w / rect_h;
                let (crop_w, crop_h) = if width / height > aspect {
                    (height * aspect, height)
                } else {
                    (width, width / aspect)
                };
                let scale = rect_w / crop_w;
                Self {
                    crop: (
                        (width - crop_w) / 2.0,
                        (height - crop_h) / 2.0,
                        crop_w,
                        crop_h,
                    ),
                    scale: (scale, scale),
                    origin: (x, y),
                }
            }
        }
    }

    pub(super) fn crop_of(self, (width, height): (usize, usize)) -> Crop {
        let (width, height) = (width.max(1) as f64, height.max(1) as f64);
        let (x, y, crop_width, crop_height) = self.crop;
        Crop {
            x: x / width,
            y: y / height,
            width: crop_width / width,
            height: crop_height / height,
        }
    }

    pub(super) fn through(self, state: State) -> Affine {
        let (crop_x, crop_y, crop_w, crop_h) = self.crop;
        let (fit_x, fit_y) = self.scale;
        let (scale_x, scale_y) = (fit_x * state.scale, fit_y * state.scale);
        let anchor = (crop_x + crop_w * state.x, crop_y + crop_h * state.y);
        let centre = (
            self.origin.0 + crop_w * fit_x / 2.0,
            self.origin.1 + crop_h * fit_y / 2.0,
        );
        Affine {
            a: (1.0 / scale_x) as f32,
            b: 0.0,
            c: 0.0,
            d: (1.0 / scale_y) as f32,
            tx: (anchor.0 - centre.0 / scale_x) as f32,
            ty: (anchor.1 - centre.1 / scale_y) as f32,
        }
    }
}

pub(super) fn cursor_samples(file: &Path) -> Result<Track> {
    if !file.exists() {
        return Ok(Vec::new());
    }
    cursor_layer::read_samples(file, "a zoom that follows the cursor")
}

pub(super) fn cursor_at(samples: &[Sample], source_ms: f64) -> Option<(f64, f64)> {
    cursor_layer::lookup(samples, source_ms, false)
        .current
        .map(|sample| (sample.x, sample.y))
}

#[derive(Debug)]
pub(super) struct LensClip {
    pub layer: Layer,
    pub picture: Option<(usize, usize)>,
    pub cursor: Arc<Track>,
}

#[derive(Debug)]
pub(super) struct Lens {
    pub zooms: Vec<Zoom>,
    pub rate: (u32, u32),
    pub canvas: (usize, usize),
    pub clips: Vec<LensClip>,
}

impl Lens {
    pub(super) fn state(&self, index: usize, frame: u64) -> State {
        let Some(clip) = self.clips.get(index).filter(|_| !self.zooms.is_empty()) else {
            return State::IDENTITY;
        };
        let source_ms = clip.layer.source_time(frame, self.rate) * 1000.0;
        let cursor = cursor_at(&clip.cursor, source_ms);
        sample(milliseconds(self.rate, frame), &self.zooms, cursor)
    }

    pub(super) fn picture_view(
        &self,
        index: usize,
        frame: u64,
        picture: (usize, usize),
    ) -> Option<Affine> {
        let layer = &self.clips.get(index)?.layer;
        if layer.effects.is_some() {
            return None;
        }
        let state = self.state(index, frame);
        (state != State::IDENTITY)
            .then(|| Framing::new(picture, bounds(layer.rect), layer.fit).through(state))
    }

    pub(super) fn placing(&self, index: usize, frame: u64) -> Option<(Affine, f64)> {
        let state = self.state(index, frame);
        let clip = self.clips.get(index)?;
        let layer = &clip.layer;
        if state == State::IDENTITY && layer.effects.is_none() {
            return None;
        }
        let (width, height) = clip.picture?;
        let from_fraction = Affine {
            a: width as f32,
            d: height as f32,
            ..Affine::IDENTITY
        };
        let to_canvas = match &layer.effects {
            Some(effects) => {
                let place = Place {
                    rect: layer.rect,
                    fit: layer.fit,
                    time: layer.effect_time(frame, self.rate),
                    opacity: 1.0,
                };
                let size = (width as f64, height as f64);
                let (forward, crop) =
                    clip_effects::zoomed_placement(size, effects, place, self.canvas, state);
                forward.after(Affine {
                    tx: -crop.0 as f32,
                    ty: -crop.1 as f32,
                    ..Affine::IDENTITY
                })
            }
            None => Framing::new((width, height), bounds(layer.rect), layer.fit)
                .through(state)
                .inverse()?,
        };
        Some((to_canvas.after(from_fraction), state.scale))
    }
}

pub(super) fn bounds(rect: Rect) -> (f64, f64, f64, f64) {
    (
        rect.x as f64,
        rect.y as f64,
        f64::from(rect.width),
        f64::from(rect.height),
    )
}
