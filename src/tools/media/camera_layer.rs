use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde_json::Value;

use super::common::invalid;
use super::cursor_layer::{FloatRect, Scene, sprite_level};
use super::h264::{Clip, Frames, Picture};
use super::linear::{
    Encoding, FrameTime, Layer, LinearCanvas, Output, Region, Texture, code_value, gaussian_alpha,
};
use super::zoom::Lens;

const TICKS_PER_SECOND: f64 = 600.0;
const PTS_SLACK: f64 = 1e-6;
const EASE_SECONDS: f64 = 0.25;
const RADIUS_PERCENT: f64 = 12.0;
const RADIUS_MAX: f64 = 50.0;
const SHADOW_MAX: f64 = 100.0;
pub(super) const BLUR_PER_WIDTH: f64 = 70.0;
pub(super) const DROP_PER_HEIGHT: f64 = 100.0;
const CHUNK: usize = 120;
const AHEAD: usize = 2;

fn twelve() -> f64 {
    RADIUS_PERCENT
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraSpec {
    feeds: Vec<FeedSpec>,
    #[serde(default)]
    layout: LayoutSpec,
    #[serde(default)]
    mask: MaskSpec,
    #[serde(default)]
    mirror: bool,
    #[serde(default)]
    shadow: f64,
    #[serde(default)]
    fullscreen: Vec<FullscreenSpec>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum LayoutSpec {
    #[default]
    Pip,
    None,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FeedSpec {
    source: String,
    follows: String,
    #[serde(default)]
    offset: f64,
    rect: Option<RectSpec>,
    shrink_on_zoom: Option<ShrinkSpec>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShrinkSpec {
    center: PointSpec,
    width: f64,
    margin: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointSpec {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RectSpec {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaskSpec {
    #[serde(default)]
    shape: Shape,
    #[serde(default = "twelve")]
    radius: f64,
}

impl Default for MaskSpec {
    fn default() -> Self {
        Self {
            shape: Shape::Rectangle,
            radius: RADIUS_PERCENT,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Shape {
    #[default]
    Rectangle,
    Rounded,
    Circle,
    Square,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FullscreenSpec {
    start: f64,
    end: f64,
    ease_in: Option<f64>,
    ease_out: Option<f64>,
    window: Option<WindowSpec>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowSpec {
    start: f64,
    end: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub layer: usize,
    pub start: u64,
    pub end: u64,
    pub from: f64,
    pub speed: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Timing {
    pub spans: Vec<Span>,
    pub offset: f64,
}

impl Timing {
    fn span(&self, frame: u64) -> Option<&Span> {
        self.spans
            .iter()
            .rev()
            .find(|span| frame >= span.start && frame < span.end)
    }

    pub(super) fn camera_seconds(&self, frame: u64, (num, den): (u32, u32)) -> Option<f64> {
        let span = self.span(frame)?;
        let into = (frame - span.start) as f64;
        let source = span.from + into * f64::from(den) / f64::from(num) * span.speed;
        let seconds = source - self.offset;
        (seconds >= 0.0).then(|| (seconds * TICKS_PER_SECOND).round() / TICKS_PER_SECOND)
    }
}

pub(super) fn shown(times: &[f64], seconds: f64) -> usize {
    times
        .partition_point(|time| *time <= seconds + PTS_SLACK)
        .saturating_sub(1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fullscreen {
    pub start: f64,
    pub end: f64,
    pub ease_in: f64,
    pub ease_out: f64,
    pub window: Option<(f64, f64)>,
}

fn ramp(done: f64, length: f64) -> f64 {
    if length > 0.0 {
        (done / length).clamp(0.0, 1.0)
    } else if done >= 0.0 {
        1.0
    } else {
        0.0
    }
}

impl Fullscreen {
    pub(super) fn strength(&self, frame: f64) -> f64 {
        if let Some((start, end)) = self.window
            && (frame < start || frame >= end)
        {
            return 0.0;
        }
        let entering = ramp(frame - self.start + self.ease_in, self.ease_in);
        let leaving = ramp(self.end + self.ease_out - frame, self.ease_out);
        let strength = entering.min(leaving);
        strength * strength * (3.0 - 2.0 * strength)
    }
}

pub(super) fn fullscreen_amount(entries: &[Fullscreen], frame: f64) -> f64 {
    entries
        .iter()
        .map(|entry| entry.strength(frame))
        .fold(0.0, f64::max)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pip {
    pub rect: FloatRect,
    pub shape: Shape,
    pub radius: f64,
    pub mirror: bool,
    pub shadow: f64,
}

impl Pip {
    pub(super) fn mask(&self) -> (FloatRect, f64) {
        let rect = self.rect;
        let side = rect.width.min(rect.height);
        let mask = match self.shape {
            Shape::Square | Shape::Circle => FloatRect {
                x: rect.x + rect.width / 2.0 - side / 2.0,
                y: rect.y + rect.height / 2.0 - side / 2.0,
                width: side,
                height: side,
            },
            Shape::Rectangle | Shape::Rounded => rect,
        };
        let percent = match self.shape {
            Shape::Circle => RADIUS_MAX,
            Shape::Rounded => self.radius,
            Shape::Rectangle | Shape::Square => 0.0,
        };
        (mask, mask.width.min(mask.height) * percent / 100.0)
    }
}

pub(super) fn coverage(mask: FloatRect, radius: f64, x: f64, y: f64) -> f32 {
    let (half_width, half_height) = (mask.width / 2.0, mask.height / 2.0);
    let radius = radius.clamp(0.0, half_width.min(half_height));
    let qx = (x - mask.x - half_width).abs() - (half_width - radius);
    let qy = (y - mask.y - half_height).abs() - (half_height - radius);
    let distance = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0) as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shrink {
    pub center: (f64, f64),
    pub width: f64,
    pub margin: f64,
    pub aspect: f64,
}

impl Shrink {
    pub(super) fn rect(&self, (width, height): (f64, f64), zoom: f64) -> FloatRect {
        let margin = self.margin;
        let pip_width = (self.width / zoom.sqrt()).min((height - 2.0 * margin) * self.aspect);
        let pip_height = pip_width / self.aspect;
        FloatRect {
            x: margin.max((width - margin - pip_width).min(self.center.0 - pip_width / 2.0)),
            y: (height - margin - pip_height).min(margin.max(self.center.1 - pip_height / 2.0)),
            width: pip_width,
            height: pip_height,
        }
    }
}

#[cfg(test)]
pub(super) fn studio_rect(
    canvas: (f64, f64),
    camera: (f64, f64),
    size_percent: f64,
    (cx, cy): (f64, f64),
    margin_percent: f64,
) -> FloatRect {
    Shrink {
        center: (canvas.0 * cx, canvas.1 * cy),
        width: canvas.0 * size_percent / 100.0,
        margin: canvas.0.min(canvas.1) * margin_percent / 100.0,
        aspect: camera.0 / camera.1,
    }
    .rect(canvas, 1.0)
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShadowMask {
    pub coverage: Vec<f32>,
    pub size: (usize, usize),
    pub origin: (i64, i64),
}

pub(super) fn shadow_mask((width, height): (usize, usize), pip: &Pip) -> ShadowMask {
    let (mask, radius) = pip.mask();
    let sigma = width as f64 / BLUR_PER_WIDTH;
    let dropped = FloatRect {
        y: mask.y + height as f64 / DROP_PER_HEIGHT,
        ..mask
    };
    let reach = (sigma * 3.0).ceil() + 2.0;
    let left = (dropped.x - reach).floor() as i64;
    let top = (dropped.y - reach).floor() as i64;
    let right = (dropped.x + dropped.width + reach).ceil() as i64;
    let bottom = (dropped.y + dropped.height + reach).ceil() as i64;
    let size = (
        (right - left).max(0) as usize,
        (bottom - top).max(0) as usize,
    );
    let mut shape = Vec::with_capacity(size.0 * size.1);
    for row in 0..size.1 {
        let y = (top + row as i64) as f64 + 0.5;
        for column in 0..size.0 {
            let x = (left + column as i64) as f64 + 0.5;
            shape.push(coverage(dropped, radius, x, y));
        }
    }
    ShadowMask {
        coverage: gaussian_alpha(&shape, size, sigma as f32),
        size,
        origin: (left, top),
    }
}

const GENERATOR_MATRIX: [[f32; 4]; 3] = [
    [0.9979, -0.0012, 1.5695, -0.0013],
    [0.9995, -0.1861, -0.4665, 0.0017],
    [0.9975, 1.8449, 0.0020, -0.0011],
];

fn cosited(plane: &[u8], (width, height): (usize, usize), x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |column: f32, row: f32| {
        let column = (column as usize).min(width - 1);
        let row = (row as usize).min(height - 1);
        f32::from(plane[row * width + column])
    };
    at(x0, y0) * (1.0 - fx) * (1.0 - fy)
        + at(x0 + 1.0, y0) * fx * (1.0 - fy)
        + at(x0, y0 + 1.0) * (1.0 - fx) * fy
        + at(x0 + 1.0, y0 + 1.0) * fx * fy
}

fn camera_texture(clip: &Clip, picture: Picture) -> Result<Texture> {
    match clip.source_colors {
        Some(colors) => generator_texture(&picture, |samples| colors.rgb(samples)),
        None => generator_texture(&picture.limited(clip.color), generator_rgb),
    }
}

fn generator_rgb([luma, blue, red]: [f32; 3]) -> [f32; 3] {
    let luma = (luma - 16.0) / 219.0;
    let cb = (blue - 128.0) / 224.0;
    let cr = (red - 128.0) / 224.0;
    GENERATOR_MATRIX.map(|[from_luma, from_cb, from_cr, offset]| {
        from_luma * luma + from_cb * cb + from_cr * cr + offset
    })
}

fn generator_texture(picture: &Picture, rgb: impl Fn([f32; 3]) -> [f32; 3]) -> Result<Texture> {
    let (width, height) = (picture.width, picture.height);
    let chroma = picture.chroma();
    let mut bytes = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        for column in 0..width {
            let luma = f32::from(picture.y[row * width + column]);
            let (x, y) = (column as f32 / 2.0, row as f32 / 2.0);
            let blue = cosited(&picture.u, chroma, x, y);
            let red = cosited(&picture.v, chroma, x, y);
            bytes.extend(rgb([luma, blue, red]).map(code_value));
            bytes.push(u8::MAX);
        }
    }
    Texture::from_rgba8_premultiplied(width, height, &bytes, Encoding::Output)
}

struct Shot<'a> {
    texture: Cow<'a, Texture>,
    step: f64,
    output: Option<Output>,
}

impl<'a> Shot<'a> {
    fn new(texture: &'a Texture, output: Output, scale: f64) -> Self {
        let level = sprite_level(scale);
        if level == 0 {
            return Self {
                texture: Cow::Borrowed(texture),
                step: 1.0,
                output: Some(output),
            };
        }
        let mut reduced = texture
            .halved()
            .linearized(&|texel| linear_texel(texel, output));
        for _ in 1..level {
            reduced = reduced.halved();
        }
        Self {
            texture: Cow::Owned(reduced),
            step: f64::from(1u32 << level),
            output: None,
        }
    }

    fn at(&self, u: f64, v: f64) -> [f32; 4] {
        let (u, v) = (u / self.step - 0.5, v / self.step - 0.5);
        let texel = self.texture.sample(u as f32, v as f32);
        self.output
            .map_or(texel, |output| linear_texel(texel, output))
    }
}

fn linear_texel([red, green, blue, alpha]: [f32; 4], output: Output) -> [f32; 4] {
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    [
        output.to_linear(red),
        output.to_linear(green),
        output.to_linear(blue),
        alpha,
    ]
}

fn covered_span(start: f64, length: f64, limit: usize) -> std::ops::Range<usize> {
    let low = (start.floor() - 1.0).clamp(0.0, limit as f64) as usize;
    let high = ((start + length).ceil() + 1.0).clamp(0.0, limit as f64) as usize;
    low..high.max(low)
}

pub(super) fn paint_pip(
    canvas: &mut LinearCanvas,
    texture: &Texture,
    pip: &Pip,
    shadow: Option<&ShadowMask>,
) {
    if let Some(shade) = shadow {
        let opacity = (pip.shadow / SHADOW_MAX) as f32;
        canvas.fill(
            &shade.coverage,
            shade.size,
            shade.origin,
            [0.0, 0.0, 0.0, opacity],
        );
    }
    let (mask, radius) = pip.mask();
    let rect = pip.rect;
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let (texture_width, texture_height) = (texture.width as f64, texture.height as f64);
    let shot = Shot::new(texture, canvas.output, rect.width / texture_width);
    let columns = covered_span(mask.x, mask.width, canvas.width);
    let lines = covered_span(mask.y, mask.height, canvas.height);
    canvas.rows(lines, |row_index, row| {
        let y = row_index as f64 + 0.5;
        let v = (y - rect.y) * texture_height / rect.height;
        for column in columns.clone() {
            let x = column as f64 + 0.5;
            let weight = coverage(mask, radius, x, y);
            if weight <= 0.0 {
                continue;
            }
            let mut u = (x - rect.x) * texture_width / rect.width;
            if pip.mirror {
                u = texture_width - u;
            }
            let over = shot.at(u, v);
            let under = row[column];
            row[column] = std::array::from_fn(|channel| {
                over[channel] * weight + under[channel] * (1.0 - weight)
            });
        }
    });
}

pub(super) fn paint_fullscreen(
    canvas: &mut LinearCanvas,
    texture: &Texture,
    mirror: bool,
    amount: f32,
) {
    if amount <= 0.0 || texture.width == 0 || texture.height == 0 {
        return;
    }
    let (texture_width, texture_height) = (texture.width as f64, texture.height as f64);
    let (width, height) = (canvas.width as f64, canvas.height as f64);
    let scale = (width / texture_width).max(height / texture_height);
    let left = (width - texture_width * scale) / 2.0;
    let top = (height - texture_height * scale) / 2.0;
    let shot = Shot::new(texture, canvas.output, scale);
    let columns = canvas.width;
    canvas.rows(0..canvas.height, |row_index, row| {
        let v = (row_index as f64 + 0.5 - top) / scale;
        for (column, under) in row.iter_mut().enumerate().take(columns) {
            let mut u = (column as f64 + 0.5 - left) / scale;
            if mirror {
                u = texture_width - u;
            }
            let over = shot.at(u, v);
            if over[3] <= 0.0 {
                continue;
            }
            let keep = 1.0 - over[3] * amount;
            for (value, add) in under.iter_mut().zip(over) {
                *value = add * amount + *value * keep;
            }
        }
    });
}

pub(super) fn pip_region(
    canvas: (usize, usize),
    pip: &Pip,
    shadow: Option<&ShadowMask>,
) -> Option<Region> {
    let rect = pip.rect;
    let body = Region::covering(
        rect.x - 1.0,
        rect.y - 1.0,
        rect.width + 2.0,
        rect.height + 2.0,
        canvas,
    );
    let shade = shadow.and_then(|shade| {
        Region::covering(
            shade.origin.0 as f64,
            shade.origin.1 as f64,
            shade.size.0 as f64,
            shade.size.1 as f64,
            canvas,
        )
    });
    match (body, shade) {
        (Some(body), Some(shade)) => Some(body.union(shade)),
        (body, shade) => body.or(shade),
    }
}

struct Reel {
    rx: Receiver<Result<(usize, Picture)>>,
    next: usize,
    end: usize,
}

#[derive(Default)]
struct Decoding {
    reel: Option<Reel>,
    texture: Option<(usize, Arc<Texture>)>,
}

struct Feed {
    timing: Timing,
    pip: Option<Pip>,
    shrink: Option<Shrink>,
    clip: Arc<Clip>,
    order: Vec<usize>,
    times: Vec<f64>,
    shadow: Mutex<Option<(Pip, Arc<ShadowMask>)>>,
    decoding: Mutex<Decoding>,
}

impl Feed {
    fn position(&self, frame: u64, rate: (u32, u32)) -> Option<usize> {
        self.timing
            .camera_seconds(frame, rate)
            .map(|seconds| shown(&self.times, seconds))
    }

    fn shadow(&self, canvas: (usize, usize), pip: &Pip) -> Option<Arc<ShadowMask>> {
        if pip.shadow <= 0.0 {
            return None;
        }
        let mut kept = self.shadow.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((drawn, mask)) = &*kept
            && drawn == pip
        {
            return Some(Arc::clone(mask));
        }
        let mask = Arc::new(shadow_mask(canvas, pip));
        *kept = Some((*pip, Arc::clone(&mask)));
        Some(mask)
    }

    fn start(&self, position: usize) -> Result<Reel> {
        let end = (position + CHUNK).min(self.order.len());
        let wanted = self.order[position..end].to_vec();
        let jobs = self.clip.sparse_jobs(&wanted)?;
        let (tx, rx) = sync_channel(AHEAD);
        let clip = Arc::clone(&self.clip);
        std::thread::Builder::new()
            .name("camera-decoder".to_owned())
            .spawn(move || {
                let outcome = clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
                    while let Some(item) = frames.next()? {
                        tx.send(Ok(item))
                            .map_err(|_| anyhow!("the camera layer stopped asking for frames"))?;
                    }
                    Ok(())
                });
                if let Err(error) = outcome {
                    drop(tx.send(Err(error)));
                }
            })
            .context("cannot start the camera decoder")?;
        Ok(Reel {
            rx,
            next: position,
            end,
        })
    }

    fn texture(&self, position: usize) -> Result<Arc<Texture>> {
        let mut state = self
            .decoding
            .lock()
            .map_err(|_| anyhow!("internal error: the camera decoder failed earlier"))?;
        if let Some((at, texture)) = &state.texture
            && *at == position
        {
            return Ok(Arc::clone(texture));
        }
        let wanted = *self
            .order
            .get(position)
            .context("internal error: no such camera frame")?;
        let reusable = state
            .reel
            .as_ref()
            .is_some_and(|reel| position >= reel.next && position < reel.end);
        if !reusable {
            state.reel = Some(self.start(position)?);
        }
        let reel = state
            .reel
            .as_mut()
            .context("internal error: the camera decoder is missing")?;
        let picture = loop {
            let (index, picture) = reel.rx.recv().map_err(|_| {
                anyhow!("the camera decoder stopped before the frame the timeline needs")
            })??;
            reel.next += 1;
            if index == wanted {
                break picture;
            }
        };
        let texture = Arc::new(camera_texture(&self.clip, picture)?);
        state.texture = Some((position, Arc::clone(&texture)));
        Ok(texture)
    }
}

struct Camera {
    width: usize,
    height: usize,
    rate: (u32, u32),
    mirror: bool,
    feeds: Vec<Feed>,
    fullscreen: Vec<Fullscreen>,
    lens: Option<Arc<Lens>>,
}

impl Camera {
    fn pip(&self, feed: &Feed, frame: u64) -> Option<Pip> {
        let pip = feed.pip?;
        let Some(shrink) = feed.shrink else {
            return Some(pip);
        };
        let layer = feed.timing.span(frame)?.layer;
        let zoom = self
            .lens
            .as_ref()
            .map_or(1.0, |lens| lens.state(layer, frame).scale);
        Some(Pip {
            rect: shrink.rect((self.width as f64, self.height as f64), zoom),
            ..pip
        })
    }

    fn amount(&self, frame: u64) -> f64 {
        fullscreen_amount(&self.fullscreen, frame as f64)
    }

    fn pips(&self, frame: u64) -> impl Iterator<Item = (&Feed, Pip, usize)> {
        self.feeds.iter().filter_map(move |feed| {
            let pip = self.pip(feed, frame)?;
            Some((feed, pip, feed.position(frame, self.rate)?))
        })
    }

    fn showing(&self, frame: u64) -> impl Iterator<Item = (&Feed, usize)> {
        self.feeds
            .iter()
            .filter_map(move |feed| Some((feed, feed.position(frame, self.rate)?)))
    }
}

pub struct PipLayer {
    camera: Arc<Camera>,
}

pub struct FullscreenLayer {
    camera: Arc<Camera>,
}

impl Layer for PipLayer {
    fn active(&self, time: FrameTime) -> bool {
        self.camera.pips(time.frame).next().is_some()
    }

    fn bounds(&self, time: FrameTime) -> Option<Region> {
        let camera = &self.camera;
        let canvas = (camera.width, camera.height);
        camera
            .pips(time.frame)
            .filter_map(|(feed, pip, _)| {
                pip_region(canvas, &pip, feed.shadow(canvas, &pip).as_deref())
            })
            .reduce(Region::union)
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()> {
        let size = (self.camera.width, self.camera.height);
        for (feed, pip, position) in self.camera.pips(time.frame) {
            let texture = feed.texture(position)?;
            paint_pip(canvas, &texture, &pip, feed.shadow(size, &pip).as_deref());
        }
        Ok(())
    }
}

impl Layer for FullscreenLayer {
    fn active(&self, time: FrameTime) -> bool {
        self.camera.amount(time.frame) > 0.0 && self.camera.showing(time.frame).next().is_some()
    }

    fn bounds(&self, time: FrameTime) -> Option<Region> {
        self.active(time).then_some(Region {
            x: 0,
            y: 0,
            width: self.camera.width,
            height: self.camera.height,
        })
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()> {
        let amount = self.camera.amount(time.frame) as f32;
        if amount <= 0.0 {
            return Ok(());
        }
        for (feed, position) in self.camera.showing(time.frame) {
            let texture = feed.texture(position)?;
            paint_fullscreen(canvas, &texture, self.camera.mirror, amount);
        }
        Ok(())
    }
}

fn finite(value: f64) -> bool {
    value.is_finite()
}

fn fullscreen_entry(
    index: usize,
    spec: &FullscreenSpec,
    (num, den): (u32, u32),
) -> Result<Fullscreen> {
    let owner = format!("camera fullscreen {index}");
    let quarter = EASE_SECONDS * f64::from(num) / f64::from(den);
    let ease_in = spec.ease_in.unwrap_or(quarter);
    let ease_out = spec.ease_out.unwrap_or(quarter);
    if !finite(spec.start) || !finite(spec.end) || spec.end <= spec.start {
        return Err(invalid(format!(
            "{owner}: `end` must be a frame after `start`"
        )));
    }
    for (name, value) in [("ease_in", ease_in), ("ease_out", ease_out)] {
        if !finite(value) || value < 0.0 {
            return Err(invalid(format!("{owner}: `{name}` must be 0 or more")));
        }
    }
    let window = match spec.window {
        Some(window) => {
            if !finite(window.start) || !finite(window.end) || window.end <= window.start {
                return Err(invalid(format!(
                    "{owner}: `window.end` must be a frame after `window.start`"
                )));
            }
            Some((window.start, window.end))
        }
        None => None,
    };
    Ok(Fullscreen {
        start: spec.start,
        end: spec.end,
        ease_in,
        ease_out,
        window,
    })
}

fn pip_rect(owner: &str, rect: Option<RectSpec>) -> Result<FloatRect> {
    let rect =
        rect.ok_or_else(|| invalid(format!("{owner}: a picture-in-picture needs a `rect`")))?;
    if ![rect.x, rect.y, rect.width, rect.height]
        .into_iter()
        .all(finite)
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return Err(invalid(format!(
            "{owner}: `rect` needs finite numbers and a width and height above 0"
        )));
    }
    Ok(FloatRect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    })
}

fn shrink(owner: &str, spec: ShrinkSpec, rect: FloatRect) -> Result<Shrink> {
    let ShrinkSpec {
        center,
        width,
        margin,
    } = spec;
    if ![center.x, center.y, width, margin].into_iter().all(finite) || width <= 0.0 || margin < 0.0
    {
        return Err(invalid(format!(
            "{owner}: `shrink_on_zoom` needs finite numbers, a `width` above 0 and a `margin` of 0 or more"
        )));
    }
    Ok(Shrink {
        center: (center.x, center.y),
        width,
        margin,
        aspect: rect.width / rect.height,
    })
}

struct CheckedFeed {
    owner: String,
    path: PathBuf,
    pip: Option<Pip>,
    shrink: Option<Shrink>,
}

struct Checked {
    spec: CameraSpec,
    fullscreen: Vec<Fullscreen>,
    pip_shown: bool,
    feeds: Vec<CheckedFeed>,
}

fn checked(plan_camera: &Value, videos: &[(String, PathBuf)], rate: (u32, u32)) -> Result<Checked> {
    let spec: CameraSpec = serde_json::from_value(plan_camera.clone())
        .map_err(|error| invalid(format!("`camera` is not valid: {error}")))?;
    if spec.feeds.is_empty() {
        return Err(invalid("`camera.feeds` needs at least one feed"));
    }
    if !finite(spec.mask.radius) || !(0.0..=RADIUS_MAX).contains(&spec.mask.radius) {
        return Err(invalid(format!(
            "`camera.mask.radius` must be from 0 to {RADIUS_MAX}"
        )));
    }
    if !finite(spec.shadow) || !(0.0..=SHADOW_MAX).contains(&spec.shadow) {
        return Err(invalid(format!(
            "`camera.shadow` must be from 0 to {SHADOW_MAX}"
        )));
    }
    let fullscreen = spec
        .fullscreen
        .iter()
        .enumerate()
        .map(|(index, entry)| fullscreen_entry(index, entry, rate))
        .collect::<Result<Vec<_>>>()?;
    let pip_shown = spec.layout == LayoutSpec::Pip;
    let video = |owner: &str, id: &str| {
        videos
            .iter()
            .find(|(source, _)| source == id)
            .map(|(_, path)| path.clone())
            .ok_or_else(|| invalid(format!("{owner}: no video source has the id `{id}`")))
    };
    let mut followed = HashSet::new();
    let mut checked = Vec::with_capacity(spec.feeds.len());
    for (index, feed) in spec.feeds.iter().enumerate() {
        let owner = format!("camera feed {index}");
        let path = video(&owner, &feed.source)?;
        video(&owner, &feed.follows)?;
        if feed.source == feed.follows {
            return Err(invalid(format!(
                "{owner}: `follows` must name the screen source, not the camera itself"
            )));
        }
        if !followed.insert(feed.follows.as_str()) {
            return Err(invalid(format!(
                "{owner}: another feed already follows source `{}`",
                feed.follows
            )));
        }
        if !finite(feed.offset) {
            return Err(invalid(format!(
                "{owner}: `offset` must be a finite number"
            )));
        }
        let pip = if pip_shown {
            Some(Pip {
                rect: pip_rect(&owner, feed.rect)?,
                shape: spec.mask.shape,
                radius: spec.mask.radius,
                mirror: spec.mirror,
                shadow: spec.shadow,
            })
        } else {
            None
        };
        let shrink = match (feed.shrink_on_zoom, pip) {
            (Some(spec), Some(pip)) => Some(shrink(&owner, spec, pip.rect)?),
            _ => None,
        };
        checked.push(CheckedFeed {
            owner,
            path,
            pip,
            shrink,
        });
    }
    Ok(Checked {
        spec,
        fullscreen,
        pip_shown,
        feeds: checked,
    })
}

pub fn scale_rects(plan_camera: &mut Value, scale: f64) {
    let Some(feeds) = plan_camera.get_mut("feeds").and_then(Value::as_array_mut) else {
        return;
    };
    let fields = [
        "/rect/x",
        "/rect/y",
        "/rect/width",
        "/rect/height",
        "/shrink_on_zoom/center/x",
        "/shrink_on_zoom/center/y",
        "/shrink_on_zoom/width",
        "/shrink_on_zoom/margin",
    ];
    for feed in feeds {
        for path in fields {
            if let Some(field) = feed.pointer_mut(path)
                && let Some(number) = field.as_f64()
            {
                *field = Value::from(number * scale);
            }
        }
    }
}

pub fn check(plan_camera: &Value, videos: &[(String, PathBuf)], rate: (u32, u32)) -> Result<()> {
    checked(plan_camera, videos, rate).map(drop)
}

pub(super) fn layers(
    plan_camera: &Value,
    scene: &Scene,
    lens: Option<Arc<Lens>>,
) -> Result<Vec<Box<dyn Layer>>> {
    let Checked {
        spec,
        fullscreen,
        pip_shown,
        feeds: checked,
    } = checked(plan_camera, &scene.videos, scene.rate)?;
    if !pip_shown && fullscreen.is_empty() {
        return Ok(Vec::new());
    }
    let mut feeds = Vec::with_capacity(checked.len());
    for (checked, feed) in checked.into_iter().zip(&spec.feeds) {
        let CheckedFeed {
            owner,
            path,
            pip,
            shrink,
        } = checked;
        if let Some(shrink) = shrink
            && 2.0 * shrink.margin >= scene.width.min(scene.height) as f64
        {
            return Err(invalid(format!(
                "{owner}: `shrink_on_zoom.margin` leaves no room on the canvas"
            )));
        }
        let clip = Clip::open(&path).map_err(|error| {
            invalid(format!(
                "{owner}: cannot read the camera video {}: {error:#}",
                path.display()
            ))
        })?;
        if clip.order.is_empty() || clip.width == 0 || clip.height == 0 {
            return Err(invalid(format!(
                "{owner}: the camera video {} has no pictures",
                path.display()
            )));
        }
        let first = clip.first_pts();
        let times = clip
            .order
            .iter()
            .map(|&index| clip.pts[index] - first)
            .collect();
        let spans = scene
            .clips
            .iter()
            .filter(|clip| clip.source == feed.follows)
            .map(|clip| Span {
                layer: clip.layer,
                start: clip.start,
                end: clip.end,
                from: clip.from,
                speed: clip.speed,
            })
            .collect();
        feeds.push(Feed {
            timing: Timing {
                spans,
                offset: feed.offset,
            },
            pip,
            shrink,
            order: clip.order.clone(),
            times,
            clip: Arc::new(clip),
            shadow: Mutex::new(None),
            decoding: Mutex::new(Decoding::default()),
        });
    }
    let camera = Arc::new(Camera {
        width: scene.width,
        height: scene.height,
        rate: scene.rate,
        mirror: spec.mirror,
        feeds,
        fullscreen,
        lens,
    });
    let mut out: Vec<Box<dyn Layer>> = Vec::with_capacity(2);
    if pip_shown {
        out.push(Box::new(PipLayer {
            camera: Arc::clone(&camera),
        }));
    }
    if !camera.fullscreen.is_empty() {
        out.push(Box::new(FullscreenLayer { camera }));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "camera_layer_tests.rs"]
mod tests;
