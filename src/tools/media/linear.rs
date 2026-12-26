#![allow(dead_code)]

use std::sync::OnceLock;

use anyhow::{Result, anyhow};
use image::RgbImage;

use super::cursor_layer::{SPRITE_LEVELS, sprite_level};
use super::h264::Picture;
use super::wide_picture::{Subsampling, WidePicture};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Rec709,
    DisplayP3,
}

impl Output {
    pub fn to_linear(self, encoded: f32) -> f32 {
        match self {
            Self::Rec709 => video_gamma_to_linear(encoded),
            Self::DisplayP3 => srgb_to_linear(encoded),
        }
    }

    pub fn encode(self, linear: f32) -> f32 {
        match self {
            Self::Rec709 => linear_to_video_gamma(linear),
            Self::DisplayP3 => linear_to_srgb(linear),
        }
    }

    pub fn to_linear_quickly(self, encoded: f32) -> f32 {
        self.curves().to_linear.at(encoded)
    }

    pub fn encode_quickly(self, linear: f32) -> f32 {
        self.curves().encode.at(linear)
    }

    fn curves(self) -> &'static Curves {
        static REC709: OnceLock<Curves> = OnceLock::new();
        static P3: OnceLock<Curves> = OnceLock::new();
        let cell = match self {
            Self::Rec709 => &REC709,
            Self::DisplayP3 => &P3,
        };
        let to_linear = match self {
            Self::Rec709 => video_gamma_to_linear,
            Self::DisplayP3 => srgb_to_linear,
        };
        cell.get_or_init(|| Curves {
            to_linear: Curve::build(to_linear),
            encode: Curve::build_root(|value| self.encode(value)),
            codes: Codes::build(|value| self.encode(value)),
        })
    }
}

const CURVE_STEPS: usize = 65_536;
const CURVE_TOP: f32 = 1.25;

struct Curve {
    table: Vec<f32>,
    root: bool,
    exact: Option<fn(f32) -> f32>,
}

impl Curve {
    fn build(curve: fn(f32) -> f32) -> Self {
        Self {
            table: (0..=(CURVE_STEPS as f32 * CURVE_TOP) as usize)
                .map(|step| curve(step as f32 / CURVE_STEPS as f32))
                .collect(),
            root: false,
            exact: Some(curve),
        }
    }

    fn build_root(curve: impl Fn(f32) -> f32) -> Self {
        Self {
            table: (0..=CURVE_STEPS)
                .map(|step| {
                    let root = step as f32 / CURVE_STEPS as f32;
                    curve(root * root)
                })
                .collect(),
            root: true,
            exact: None,
        }
    }

    fn at(&self, value: f32) -> f32 {
        let value = match self.exact {
            Some(exact) if !(0.0..=CURVE_TOP).contains(&value) => return exact(value),
            Some(_) => value,
            None => value.clamp(0.0, 1.0),
        };
        let value = if self.root { value.sqrt() } else { value };
        let position = value * CURVE_STEPS as f32;
        let index = (position as usize).min(self.table.len() - 2);
        let fraction = position - index as f32;
        let low = self.table[index];
        low + (self.table[index + 1] - low) * fraction
    }
}

struct Curves {
    to_linear: Curve,
    encode: Curve,
    codes: Codes,
}

struct Codes {
    thresholds: [f32; 255],
}

impl Codes {
    fn build(encode: impl Fn(f32) -> f32) -> Self {
        let code = |bits: u32| code_value(encode(f32::from_bits(bits)));
        let mut thresholds = [0.0; 255];
        for (index, threshold) in thresholds.iter_mut().enumerate() {
            let wanted = index as u8 + 1;
            let (mut low, mut high) = (0u32, 1.0f32.to_bits());
            while low < high {
                let middle = low + (high - low) / 2;
                if code(middle) >= wanted {
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            *threshold = f32::from_bits(low);
        }
        Self { thresholds }
    }

    fn at(&self, linear: f32) -> u8 {
        let linear = linear.clamp(0.0, 1.0);
        self.thresholds
            .partition_point(|threshold| *threshold <= linear) as u8
    }
}

fn srgb_curve() -> &'static Curve {
    static SRGB: OnceLock<Curve> = OnceLock::new();
    SRGB.get_or_init(|| Curve::build(srgb_to_linear))
}

thread_local! {
    static BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

pub fn with_thread_budget<R>(threads: usize, work: impl FnOnce() -> R) -> R {
    let before = BUDGET.replace(Some(threads.max(1)));
    let result = work();
    BUDGET.set(before);
    result
}

pub(super) fn default_threads() -> usize {
    BUDGET.get().unwrap_or_else(crate::cpu::threads)
}

#[cfg(test)]
static DRAWING_NOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static DRAWING_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
fn counted<R>(work: impl FnOnce() -> R) -> R {
    use std::sync::atomic::Ordering;
    let now = DRAWING_NOW.fetch_add(1, Ordering::SeqCst) + 1;
    DRAWING_PEAK.fetch_max(now, Ordering::SeqCst);
    let result = work();
    DRAWING_NOW.fetch_sub(1, Ordering::SeqCst);
    result
}

#[cfg(not(test))]
fn counted<R>(work: impl FnOnce() -> R) -> R {
    work()
}

#[cfg(test)]
fn drawing_peak() -> usize {
    DRAWING_PEAK.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
thread_local! {
    static BLENDED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn blending(pixels: usize) {
    BLENDED.set(BLENDED.get() + pixels);
}

#[cfg(not(test))]
const fn blending(_pixels: usize) {}

#[cfg(test)]
pub(super) fn blended_pixels(work: impl FnOnce()) -> usize {
    let before = BLENDED.replace(0);
    work();
    BLENDED.replace(before)
}

pub(super) fn split_rows<T: Send>(
    data: &mut [T],
    row_len: usize,
    threads: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) {
    let rows = data.len() / row_len.max(1);
    let threads = threads.min(rows.div_ceil(ROWS_PER_THREAD)).max(1);
    if threads == 1 || row_len == 0 {
        work(0, data);
        return;
    }
    let band = rows.div_ceil(threads);
    std::thread::scope(|scope| {
        for (index, chunk) in data.chunks_mut(band * row_len).enumerate() {
            let work = &work;
            scope.spawn(move || counted(|| work(index * band, chunk)));
        }
    });
}

pub fn srgb_to_linear(value: f32) -> f32 {
    let magnitude = value.abs();
    let linear = if magnitude <= 0.040_45 {
        magnitude / 12.92
    } else {
        ((magnitude + 0.055) / 1.055).powf(2.4)
    };
    linear.copysign(value)
}

pub fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

const VIDEO_GAMMA: f32 = 1.960_937_5;
const VIDEO_TOE_SLOPE: f32 = 1.0 / 16.0;

fn video_toe() -> f32 {
    static TOE: OnceLock<f32> = OnceLock::new();
    *TOE.get_or_init(|| VIDEO_TOE_SLOPE.powf(1.0 / (VIDEO_GAMMA - 1.0)))
}

pub fn video_gamma_to_linear(value: f32) -> f32 {
    if value < video_toe() {
        value * VIDEO_TOE_SLOPE
    } else {
        value.powf(VIDEO_GAMMA)
    }
}

pub fn linear_to_video_gamma(value: f32) -> f32 {
    if value < video_toe() * VIDEO_TOE_SLOPE {
        value.max(0.0) / VIDEO_TOE_SLOPE
    } else {
        value.powf(1.0 / VIDEO_GAMMA)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTime {
    pub frame: u64,
    pub seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Region {
    pub const fn whole(width: usize, height: usize) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    pub fn covering(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        canvas: (usize, usize),
    ) -> Option<Self> {
        let left = ((x.floor() as i64).div_euclid(2) * 2).clamp(0, canvas.0 as i64);
        let top = ((y.floor() as i64).div_euclid(2) * 2).clamp(0, canvas.1 as i64);
        let right = (((x + width).ceil() as i64 + 1).div_euclid(2) * 2).clamp(0, canvas.0 as i64);
        let bottom = (((y + height).ceil() as i64 + 1).div_euclid(2) * 2).clamp(0, canvas.1 as i64);
        (right > left && bottom > top).then(|| Self {
            x: left as usize,
            y: top as usize,
            width: (right - left) as usize,
            height: (bottom - top) as usize,
        })
    }

    pub fn drawn(
        to_canvas: Affine,
        (width, height): (f32, f32),
        edge: f32,
        canvas: (usize, usize),
    ) -> Option<Self> {
        let corners = [
            (-edge, -edge),
            (width + edge, -edge),
            (-edge, height + edge),
            (width + edge, height + edge),
        ]
        .map(|(x, y)| to_canvas.apply(x, y));
        let span = |pick: fn(&(f32, f32)) -> f32, limit: usize| {
            let limit = limit as f64;
            let low = corners.iter().map(pick).fold(f32::INFINITY, f32::min);
            let high = corners.iter().map(pick).fold(f32::NEG_INFINITY, f32::max);
            (
                (f64::from(low) - 1.0).clamp(0.0, limit),
                (f64::from(high) + 1.0).clamp(0.0, limit),
            )
        };
        let (left, right) = span(|point| point.0, canvas.0);
        let (top, bottom) = span(|point| point.1, canvas.1);
        if left >= right || top >= bottom {
            return None;
        }
        Self::covering(left, top, right - left, bottom - top, canvas)
    }

    pub fn hidden(
        to_canvas: Affine,
        (width, height): (f32, f32),
        edge: f32,
        canvas: (usize, usize),
    ) -> Option<Self> {
        if to_canvas.b != 0.0 || to_canvas.c != 0.0 || to_canvas.a <= 0.0 || to_canvas.d <= 0.0 {
            return None;
        }
        let (left, top) = to_canvas.apply(0.0, 0.0);
        let (right, bottom) = to_canvas.apply(width, height);
        let (across, down) = (canvas.0 as f32, canvas.1 as f32);
        if left <= EDGE_SLACK
            && top <= EDGE_SLACK
            && right >= across - EDGE_SLACK
            && bottom >= down - EDGE_SLACK
        {
            return Some(Self::whole(canvas.0, canvas.1));
        }
        let inner = |low: f32, high: f32, scale: f32, limit: f32| {
            let rim = edge * scale + 1.0;
            let start = (low + rim).ceil().clamp(0.0, limit) as usize;
            let end = (high - rim).floor().clamp(0.0, limit) as usize;
            (end > start).then_some((start, end - start))
        };
        let (x, width) = inner(left, right, to_canvas.a, across)?;
        let (y, height) = inner(top, bottom, to_canvas.d, down)?;
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }

    pub fn area(self) -> usize {
        self.width * self.height
    }
}

pub trait Layer: Send + Sync {
    fn active(&self, _time: FrameTime) -> bool {
        true
    }

    fn bounds(&self, _time: FrameTime) -> Option<Region> {
        None
    }

    fn view(&self, _time: FrameTime) -> Option<Affine> {
        None
    }

    fn reads_frame(&self, _time: FrameTime) -> bool {
        false
    }

    fn draw(&self, time: FrameTime, canvas: &mut LinearCanvas) -> Result<()>;

    fn draw_through(
        &self,
        time: FrameTime,
        view: Affine,
        unzoomed: Option<&mut LinearCanvas>,
        canvas: &mut LinearCanvas,
    ) -> Result<()> {
        let mut above = LinearCanvas::blank(canvas.width, canvas.height, canvas.output);
        self.draw(time, &mut above)?;
        canvas.paint_canvas_through(&above, view);
        unzoomed.map_or(Ok(()), |unzoomed| self.draw(time, unzoomed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub fn placing(x: f32, y: f32, width: f32, height: f32, texture: (usize, usize)) -> Self {
        let sx = texture.0 as f32 / width;
        let sy = texture.1 as f32 / height;
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            tx: -x * sx,
            ty: -y * sy,
        }
    }

    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.tx,
            self.b * x + self.d * y + self.ty,
        )
    }

    pub fn after(self, first: Self) -> Self {
        Self {
            a: self.a * first.a + self.c * first.b,
            b: self.b * first.a + self.d * first.b,
            c: self.a * first.c + self.c * first.d,
            d: self.b * first.c + self.d * first.d,
            tx: self.a * first.tx + self.c * first.ty + self.tx,
            ty: self.b * first.tx + self.d * first.ty + self.ty,
        }
    }

    pub fn scale(self) -> f64 {
        f64::from(self.a.hypot(self.b).min(self.c.hypot(self.d)))
    }

    pub fn inverse(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < f32::EPSILON {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Self {
            a,
            b,
            c,
            d,
            tx: -(a * self.tx + c * self.ty),
            ty: -(b * self.tx + d * self.ty),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Srgb,
    OpaqueSrgb,
    Output,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub width: usize,
    pub height: usize,
    pub encoding: Encoding,
    display_p3: bool,
    texels: Vec<[f32; 4]>,
}

impl Texture {
    pub fn from_rgba8_premultiplied(
        width: usize,
        height: usize,
        bytes: &[u8],
        encoding: Encoding,
    ) -> Result<Self> {
        if bytes.len() != width * height * 4 {
            return Err(anyhow!(
                "internal error: a {width}x{height} texture needs {} bytes, got {}",
                width * height * 4,
                bytes.len()
            ));
        }
        let texels = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| {
                [
                    f32::from(px[0]) / 255.0,
                    f32::from(px[1]) / 255.0,
                    f32::from(px[2]) / 255.0,
                    f32::from(px[3]) / 255.0,
                ]
            })
            .collect();
        Ok(Self {
            width,
            height,
            encoding,
            display_p3: false,
            texels,
        })
    }

    pub fn from_texels(
        width: usize,
        height: usize,
        texels: Vec<[f32; 4]>,
        encoding: Encoding,
    ) -> Self {
        Self {
            width,
            height,
            encoding,
            display_p3: false,
            texels,
        }
    }

    #[must_use]
    pub const fn in_display_p3(mut self, display_p3: bool) -> Self {
        self.display_p3 = display_p3;
        self
    }

    pub fn from_picture(picture: &Picture) -> Self {
        let mut texels = Vec::with_capacity(picture.width * picture.height);
        for row in 0..picture.height {
            for column in 0..picture.width {
                let [r, g, b] = ycbcr_at(picture, column, row);
                texels.push([r, g, b, 1.0]);
            }
        }
        Self {
            width: picture.width,
            height: picture.height,
            encoding: Encoding::Output,
            display_p3: false,
            texels,
        }
    }

    pub fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return [0.0; 4];
        }
        self.texels[y as usize * self.width + x as usize]
    }

    pub fn halved(&self) -> Self {
        let (width, height) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut texels = Vec::with_capacity(width * height);
        for y in 0..height as i64 {
            for x in 0..width as i64 {
                let mut sum = [0.0f32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let texel = self.texel(2 * x + dx, 2 * y + dy);
                    for (total, value) in sum.iter_mut().zip(texel) {
                        *total += value * 0.25;
                    }
                }
                texels.push(sum);
            }
        }
        Self::from_texels(width, height, texels, self.encoding)
    }

    pub fn linearized(&self, linearize: &dyn Fn([f32; 4]) -> [f32; 4]) -> Self {
        let texels = self.texels.iter().map(|&texel| linearize(texel)).collect();
        Self::from_texels(self.width, self.height, texels, self.encoding)
    }

    fn mixed(&self, across: Tap, down: Tap) -> [f32; 3] {
        let (fx, fy) = (across.fraction, down.fraction);
        let (top, bottom) = (down.near * self.width, down.far * self.width);
        let corners = [
            (top + across.near, (1.0 - fx) * (1.0 - fy)),
            (top + across.far, fx * (1.0 - fy)),
            (bottom + across.near, (1.0 - fx) * fy),
            (bottom + across.far, fx * fy),
        ];
        let mut out = [0.0f32; 3];
        for (at, weight) in corners {
            let texel = self.texels[at];
            for channel in 0..3 {
                out[channel] += texel[channel] * weight;
            }
        }
        out
    }

    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (x0, y0) = (u.floor(), v.floor());
        let (fx, fy) = (u - x0, v - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let corners = [
            (self.texel(x0, y0), (1.0 - fx) * (1.0 - fy)),
            (self.texel(x0 + 1, y0), fx * (1.0 - fy)),
            (self.texel(x0, y0 + 1), (1.0 - fx) * fy),
            (self.texel(x0 + 1, y0 + 1), fx * fy),
        ];
        let mut out = [0.0f32; 4];
        for (texel, weight) in corners {
            for channel in 0..4 {
                out[channel] += texel[channel] * weight;
            }
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Tap {
    near: usize,
    far: usize,
    fraction: f32,
    weight: f32,
}

#[derive(Debug)]
pub struct Reduced {
    texture: Texture,
    step: f64,
}

impl Reduced {
    pub fn new(half: Texture, level: usize) -> Self {
        let mut texture = half;
        for _ in 1..level {
            texture = texture.halved();
        }
        Self {
            texture,
            step: f64::from(1u32 << level),
        }
    }

    pub fn at(&self, u: f64, v: f64) -> [f32; 4] {
        let (u, v) = (u / self.step - 0.5, v / self.step - 0.5);
        self.texture.sample(u as f32, v as f32)
    }

    fn within(&self, position: f32, side: usize) -> f64 {
        f64::from(position).clamp(self.step / 2.0, (side as f64 - 0.5) * self.step)
    }

    fn tap(&self, position: f32, side: usize, weight: f32) -> Tap {
        let texel = (self.within(position, side) / self.step - 0.5) as f32;
        let near = texel.floor();
        Tap {
            near: near as usize,
            far: (near as usize + 1).min(side - 1),
            fraction: texel - near,
            weight,
        }
    }

    fn inside(&self, u: f32, v: f32) -> [f32; 3] {
        let [red, green, blue, _] = self.at(
            self.within(u, self.texture.width),
            self.within(v, self.texture.height),
        );
        [red, green, blue]
    }
}

pub fn reduced_step(scale: f64) -> f32 {
    (1u32 << sprite_level(scale)) as f32
}

#[derive(Debug, Default)]
pub struct Reductions([OnceLock<Reduced>; SPRITE_LEVELS]);

impl Reductions {
    pub fn drawn_at(
        &self,
        scale: f64,
        canvas: &LinearCanvas,
        picture: &impl Planes,
    ) -> Option<&Reduced> {
        let level = sprite_level(scale);
        let copy = self.0.get(level).filter(|_| level > 0)?;
        Some(copy.get_or_init(|| canvas.reduce(picture, level)))
    }
}

pub trait Planes: Sync {
    const SAMPLE_STEPS: f32;

    fn size(&self) -> (usize, usize);
    fn chroma_size(&self) -> (usize, usize);
    fn chroma_steps(&self) -> (f32, f32);
    fn luma(&self, at: usize) -> f32;
    fn blue(&self, at: usize) -> f32;
    fn red(&self, at: usize) -> f32;
}

impl Planes for Picture {
    const SAMPLE_STEPS: f32 = 16.0;

    fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn chroma_size(&self) -> (usize, usize) {
        self.chroma()
    }

    fn chroma_steps(&self) -> (f32, f32) {
        (2.0, 2.0)
    }

    fn luma(&self, at: usize) -> f32 {
        f32::from(self.y[at])
    }

    fn blue(&self, at: usize) -> f32 {
        f32::from(self.u[at])
    }

    fn red(&self, at: usize) -> f32 {
        f32::from(self.v[at])
    }
}

impl WidePicture {
    fn in_8bit_units(&self, sample: u16) -> f32 {
        f32::from(sample) / f32::from(1u16 << (self.depth - 8))
    }
}

impl Planes for WidePicture {
    const SAMPLE_STEPS: f32 = 256.0;

    fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn chroma_size(&self) -> (usize, usize) {
        self.chroma()
    }

    fn chroma_steps(&self) -> (f32, f32) {
        let (across, down) = self.subsampling.factors();
        (across as f32, down as f32)
    }

    fn luma(&self, at: usize) -> f32 {
        self.in_8bit_units(self.y[at])
    }

    fn blue(&self, at: usize) -> f32 {
        self.in_8bit_units(self.u[at])
    }

    fn red(&self, at: usize) -> f32 {
        self.in_8bit_units(self.v[at])
    }
}

pub(super) fn chroma_at(
    plane: impl Fn(usize) -> f32,
    (width, height): (usize, usize),
    x: f32,
    y: f32,
) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |column: f32, row: f32| {
        let column = (column as i64).clamp(0, width as i64 - 1) as usize;
        let row = (row as i64).clamp(0, height as i64 - 1) as usize;
        plane(row * width + column)
    };
    at(x0, y0) * (1.0 - fx) * (1.0 - fy)
        + at(x0 + 1.0, y0) * fx * (1.0 - fy)
        + at(x0, y0 + 1.0) * (1.0 - fx) * fy
        + at(x0 + 1.0, y0 + 1.0) * fx * fy
}

const FILTER_STEPS: f32 = 256.0;

fn filtered<P: Planes>(
    plane: impl Fn(usize) -> f32,
    (width, height): (usize, usize),
    x: f32,
    y: f32,
) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let fx = ((x - left) * FILTER_STEPS).round() / FILTER_STEPS;
    let fy = ((y - top) * FILTER_STEPS).round() / FILTER_STEPS;
    let at = |column: f32, row: f32| {
        let column = (column as i64).clamp(0, width as i64 - 1) as usize;
        let row = (row as i64).clamp(0, height as i64 - 1) as usize;
        plane(row * width + column)
    };
    let mixed = at(left, top) * (1.0 - fx) * (1.0 - fy)
        + at(left + 1.0, top) * fx * (1.0 - fy)
        + at(left, top + 1.0) * (1.0 - fx) * fy
        + at(left + 1.0, top + 1.0) * fx * fy;
    (mixed * P::SAMPLE_STEPS).round() / P::SAMPLE_STEPS
}

const EDGE_SLACK: f32 = 1e-3;

#[derive(Clone, Copy)]
struct Fades {
    low: bool,
    high: bool,
}

impl Fades {
    fn of(low_edge: f32, high_edge: f32, side: usize) -> Self {
        let within = |edge: f32| edge > EDGE_SLACK && edge < side as f32 - EDGE_SLACK;
        Self {
            low: within(low_edge),
            high: within(high_edge),
        }
    }
}

fn coverage(position: f32, size: f32, fades: Fades) -> f32 {
    if (!fades.low && position < 0.0) || (!fades.high && position > size) {
        return 0.0;
    }
    let texel = position - 0.5;
    let left = texel.floor();
    let fraction = ((texel - left) * FILTER_STEPS).round() / FILTER_STEPS;
    let inside = |index: f32| (index >= 0.0 || !fades.low) && (index < size || !fades.high);
    let mut weight = 0.0;
    if inside(left) {
        weight += 1.0 - fraction;
    }
    if inside(left + 1.0) {
        weight += fraction;
    }
    weight
}

pub(super) fn ycbcr_through<P: Planes>(picture: &P, u: f32, v: f32) -> [f32; 3] {
    let chroma = picture.chroma_size();
    let size = picture.size();
    let luma = (filtered::<P>(|at| picture.luma(at), size, u - 0.5, v - 0.5) - 16.0) / 219.0;
    let steps = picture.chroma_steps();
    let (x, y) = (u / steps.0 - 0.5, v / steps.1 - 0.5);
    let cb = (filtered::<P>(|at| picture.blue(at), chroma, x, y) - 128.0) / 224.0;
    let cr = (filtered::<P>(|at| picture.red(at), chroma, x, y) - 128.0) / 224.0;
    rgb_of(luma, cb, cr)
}

fn rgb_of(luma: f32, cb: f32, cr: f32) -> [f32; 3] {
    let red = luma + 1.5748 * cr;
    let blue = luma + 1.8556 * cb;
    let green = (luma - 0.2126 * red - 0.0722 * blue) / 0.7152;
    [red, green, blue]
}

fn ycbcr_halved<P: Planes>(picture: &P, column: usize, row: usize) -> [f32; 3] {
    let (width, height) = picture.size();
    let stepped = |value: f32| (value * P::SAMPLE_STEPS).round() / P::SAMPLE_STEPS;
    let (left, right) = (2 * column, (2 * column + 1).min(width - 1));
    let (top, bottom) = (2 * row * width, (2 * row + 1).min(height - 1) * width);
    let luma = stepped(
        picture.luma(top + left) * 0.25
            + picture.luma(top + right) * 0.25
            + picture.luma(bottom + left) * 0.25
            + picture.luma(bottom + right) * 0.25,
    );
    let chroma = row * picture.chroma_size().0 + column;
    rgb_of(
        (luma - 16.0) / 219.0,
        (stepped(picture.blue(chroma)) - 128.0) / 224.0,
        (stepped(picture.red(chroma)) - 128.0) / 224.0,
    )
}

pub(super) fn ycbcr_at(picture: &impl Planes, column: usize, row: usize) -> [f32; 3] {
    let chroma = picture.chroma_size();
    let luma = (picture.luma(row * picture.size().0 + column) - 16.0) / 219.0;
    let steps = picture.chroma_steps();
    let x = (column as f32 + 0.5) / steps.0 - 0.5;
    let y = (row as f32 + 0.5) / steps.1 - 0.5;
    let cb = (chroma_at(|at| picture.blue(at), chroma, x, y) - 128.0) / 224.0;
    let cr = (chroma_at(|at| picture.red(at), chroma, x, y) - 128.0) / 224.0;
    rgb_of(luma, cb, cr)
}

const ROWS_PER_THREAD: usize = 32;
const OPAQUE: f32 = 1.0 - 1e-4;

pub fn code_value(value: f32) -> u8 {
    (value * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

fn blend(under: &mut [f32; 4], over: [f32; 4]) {
    let keep = 1.0 - over[3];
    for channel in 0..4 {
        under[channel] = over[channel] + under[channel] * keep;
    }
}

pub(super) fn linearize(output: Output, sample: [f32; 4], encoding: Encoding) -> [f32; 4] {
    let alpha = sample[3];
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let table = match encoding {
        Encoding::Srgb | Encoding::OpaqueSrgb => srgb_curve(),
        Encoding::Output => &output.curves().to_linear,
    };
    let curve = |value: f32| table.at(value);
    if encoding == Encoding::OpaqueSrgb {
        return [curve(sample[0]), curve(sample[1]), curve(sample[2]), alpha];
    }
    [
        curve(sample[0] / alpha) * alpha,
        curve(sample[1] / alpha) * alpha,
        curve(sample[2] / alpha) * alpha,
        alpha,
    ]
}

fn clamp_span(low: f32, high: f32, limit: usize) -> std::ops::Range<usize> {
    let start = (low.floor() - 1.0).max(0.0) as usize;
    let end = ((high.ceil() + 1.0).max(0.0) as usize).min(limit);
    start.min(end)..end
}

pub fn gaussian_alpha(mask: &[f32], (width, height): (usize, usize), sigma: f32) -> Vec<f32> {
    if sigma <= 0.0 || mask.len() != width * height {
        return mask.to_vec();
    }
    let radius = (sigma * 3.0).ceil() as i64;
    let kernel: Vec<f32> = (-radius..=radius)
        .map(|offset| (-(offset * offset) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f32 = kernel.iter().sum();
    let kernel: Vec<f32> = kernel.iter().map(|weight| weight / total).collect();
    let pass = |source: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0.0; source.len()];
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0.0;
                for (tap, weight) in kernel.iter().enumerate() {
                    let offset = tap as i64 - radius;
                    let (sx, sy) = if horizontal {
                        (x as i64 + offset, y as i64)
                    } else {
                        (x as i64, y as i64 + offset)
                    };
                    if sx >= 0 && sy >= 0 && (sx as usize) < width && (sy as usize) < height {
                        sum += source[sy as usize * width + sx as usize] * weight;
                    }
                }
                out[y * width + x] = sum;
            }
        }
        out
    };
    pass(&pass(mask, true), false)
}

#[derive(Clone, Debug)]
pub struct LinearCanvas {
    pub width: usize,
    pub height: usize,
    pub output: Output,
    pictures: Output,
    threads: usize,
    pixels: Vec<[f32; 4]>,
}

const FROM_DISPLAY_P3: [[f32; 3]; 3] = [
    [1.224_940_1, -0.224_940_13, 0.0],
    [-0.042_056_955, 1.042_056_9, 0.0],
    [-0.019_637_515, -0.078_636_01, 1.098_273_6],
];

pub fn linear_from_display_p3(linear: [f32; 3]) -> [f32; 3] {
    FROM_DISPLAY_P3.map(|row| row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2])
}

struct Decode {
    curve: &'static Curve,
    from_display_p3: bool,
}

impl Decode {
    fn at(&self, encoded: [f32; 3]) -> [f32; 3] {
        let linear = encoded.map(|value| self.curve.at(value));
        if !self.from_display_p3 {
            return linear;
        }
        linear_from_display_p3(linear)
    }
}

pub struct Mapped<'a, P> {
    picture: &'a P,
    reduced: Option<&'a Reduced>,
    to_source: Affine,
    source: (f32, f32, f32, f32),
    opacity: f32,
    grade: &'a (dyn Fn([f32; 3]) -> [f32; 3] + Sync),
    decode: Decode,
    covers: bool,
    cropped: bool,
}

impl<'a, P: Planes> Mapped<'a, P> {
    #[must_use]
    pub const fn with_reduced(mut self, reduced: Option<&'a Reduced>) -> Self {
        self.reduced = reduced;
        self
    }

    fn step(&self) -> f32 {
        self.reduced.map_or(1.0, |reduced| reduced.step as f32)
    }

    pub fn at(&self, x: usize, y: usize) -> Option<[f32; 4]> {
        let (left, top, width, height) = self.source;
        let (u, v) = self.to_source.apply(x as f32 + 0.5, y as f32 + 0.5);
        let step = self.step();
        let faded = |position: f32, length: f32| {
            (0.5 + position.min(length - position) / step).clamp(0.0, 1.0)
        };
        let alpha = if self.covers {
            1.0
        } else {
            faded(u, width) * faded(v, height)
        };
        if alpha <= 0.0 || self.opacity <= 0.0 {
            return None;
        }
        let linear = if let Some(reduced) = self.reduced {
            reduced.inside(u + left, v + top)
        } else {
            let encoded = ycbcr_through(self.picture, u + left, v + top);
            if alpha >= 1.0 || self.cropped {
                self.decode.at(encoded)
            } else {
                self.decode
                    .at(encoded.map(|value| value * alpha))
                    .map(|value| value / alpha)
            }
        };
        let alpha = alpha * self.opacity;
        let [red, green, blue] = (self.grade)(linear).map(|value| value * alpha);
        Some([red, green, blue, alpha])
    }
}

impl LinearCanvas {
    pub fn filled(width: usize, height: usize, output: Output, encoded: [f32; 3]) -> Self {
        blending(width * height);
        let pixel = [
            output.to_linear(encoded[0]),
            output.to_linear(encoded[1]),
            output.to_linear(encoded[2]),
            1.0,
        ];
        Self {
            width,
            height,
            output,
            pictures: output,
            threads: default_threads(),
            pixels: vec![pixel; width * height],
        }
    }

    pub fn blank(width: usize, height: usize, output: Output) -> Self {
        Self {
            width,
            height,
            output,
            pictures: output,
            threads: default_threads(),
            pixels: vec![[0.0; 4]; width * height],
        }
    }

    pub fn load(&mut self, picture: &impl Planes, region: Region) {
        self.load_around(picture, region, None);
    }

    pub fn load_around(&mut self, picture: &impl Planes, region: Region, hidden: Option<Region>) {
        blending(region.area() - hidden.map_or(0, Region::area).min(region.area()));
        let curve = &self.output.curves().to_linear;
        let (width, height) = picture.size();
        let columns = region.x..(region.x + region.width).min(width).min(self.width);
        self.rows(region.y..region.y + region.height, |y, row| {
            if y >= height {
                return;
            }
            let skipped = hidden
                .filter(|hidden| (hidden.y..hidden.y + hidden.height).contains(&y))
                .map_or(columns.end..columns.end, |hidden| {
                    let start = hidden.x.clamp(columns.start, columns.end);
                    start..(hidden.x + hidden.width).clamp(start, columns.end)
                });
            row[skipped.clone()].fill([0.0; 4]);
            for x in (columns.start..skipped.start).chain(skipped.end..columns.end) {
                let [r, g, b] = ycbcr_at(picture, x, y).map(|value| curve.at(value));
                row[x] = [r, g, b, 1.0];
            }
        });
    }

    pub fn store(&self, picture: &mut Picture, region: Region) {
        let columns = region.x..(region.x + region.width).min(self.width).min(picture.width);
        let pairs = region.y / 2
            ..(region.y + region.height)
                .div_ceil(2)
                .min(picture.height.div_ceil(2));
        let size = (picture.width, picture.height);
        let planes = [&mut picture.y, &mut picture.u, &mut picture.v].map(Vec::as_mut_slice);
        self.encode_rows(planes, size, Subsampling::Yuv420, columns, pairs, &|code| {
            code.round().clamp(0.0, 255.0) as u8
        });
    }

    pub fn store_wide(&self, picture: &mut WidePicture, region: Region) {
        let (_, down) = picture.subsampling.factors();
        let (width, height) = (picture.width, picture.height);
        let columns = region.x..(region.x + region.width).min(self.width).min(width);
        let rows = region.y / down
            ..(region.y + region.height)
                .div_ceil(down)
                .min(picture.chroma().1);
        let scale = f32::from(1u16 << (picture.depth - 8));
        let subsampling = picture.subsampling;
        let planes = [&mut picture.y, &mut picture.u, &mut picture.v].map(Vec::as_mut_slice);
        self.encode_rows(
            planes,
            (width, height),
            subsampling,
            columns,
            rows,
            &|code| (code * scale).round().clamp(0.0, 256.0 * scale - 1.0) as u16,
        );
    }

    pub const fn pictures(&self) -> Output {
        self.pictures
    }

    pub fn set_pictures(&mut self, pictures: Output) {
        self.pictures = pictures;
    }

    fn decode(&self) -> Decode {
        Decode {
            curve: &self.pictures.curves().to_linear,
            from_display_p3: self.pictures == Output::DisplayP3 && self.output == Output::Rec709,
        }
    }

    #[must_use]
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads.max(1);
        self
    }

    pub fn paint_picture(&mut self, picture: &impl Planes, at: (i64, i64), opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        let span = |origin: i64, length: usize, limit: usize| {
            let start = origin.clamp(0, limit as i64) as usize;
            let end = (origin + length as i64).clamp(0, limit as i64) as usize;
            start..end
        };
        let columns = span(at.0, picture.size().0, self.width);
        let lines = span(at.1, picture.size().1, self.height);
        let decode = self.decode();
        self.rows(lines, |y, row| {
            let source_row = (y as i64 - at.1) as usize;
            for x in columns.clone() {
                let encoded = ycbcr_at(picture, (x as i64 - at.0) as usize, source_row);
                let [r, g, b] = decode.at(encoded).map(|value| value * opacity);
                blend(&mut row[x], [r, g, b, opacity]);
            }
        });
    }

    pub fn show_canvas_through(&mut self, above: &Self, canvas_to_above: Affine) {
        self.pixels.fill([0.0; 4]);
        self.paint_canvas_through(above, canvas_to_above);
    }

    pub fn paint_canvas_through(&mut self, above: &Self, canvas_to_above: Affine) {
        let (width, height) = (above.width as i64, above.height as i64);
        let texel = |x: i64, y: i64| {
            if x < 0 || y < 0 || x >= width || y >= height {
                [0.0; 4]
            } else {
                above.pixels[y as usize * above.width + x as usize]
            }
        };
        let lines = 0..self.height;
        self.rows(lines, |y, row| {
            for (x, pixel) in row.iter_mut().enumerate() {
                let (u, v) = canvas_to_above.apply(x as f32 + 0.5, y as f32 + 0.5);
                let (u, v) = (u - 0.5, v - 0.5);
                let (left, top) = (u.floor(), v.floor());
                let (fx, fy) = (u - left, v - top);
                let (column, line) = (left as i64, top as i64);
                let mut over = [0.0f32; 4];
                for (dx, dy, weight) in [
                    (0, 0, (1.0 - fx) * (1.0 - fy)),
                    (1, 0, fx * (1.0 - fy)),
                    (0, 1, (1.0 - fx) * fy),
                    (1, 1, fx * fy),
                ] {
                    let sample = texel(column + dx, line + dy);
                    for (total, value) in over.iter_mut().zip(sample) {
                        *total += value * weight;
                    }
                }
                if over[3] > 0.0 {
                    blend(pixel, over);
                }
            }
        });
    }

    pub fn mapped<'a, P: Planes>(
        &self,
        picture: &'a P,
        to_source: Affine,
        source: (f64, f64, f64, f64),
        opacity: f32,
        grade: &'a (dyn Fn([f32; 3]) -> [f32; 3] + Sync),
    ) -> Mapped<'a, P> {
        let (left, top, width, height) = source;
        let (left, top, width, height) = (left as f32, top as f32, width as f32, height as f32);
        let (right, bottom) = (self.width as f32, self.height as f32);
        let covers = [(0.0, 0.0), (right, 0.0), (0.0, bottom), (right, bottom)]
            .into_iter()
            .all(|(x, y)| {
                let (u, v) = to_source.apply(x, y);
                (-EDGE_SLACK..=width + EDGE_SLACK).contains(&u)
                    && (-EDGE_SLACK..=height + EDGE_SLACK).contains(&v)
            });
        Mapped {
            picture,
            reduced: None,
            to_source,
            source: (left, top, width, height),
            opacity,
            grade,
            decode: self.decode(),
            covers,
            cropped: width < picture.size().0 as f32 || height < picture.size().1 as f32,
        }
    }

    pub fn paint_mapped(&mut self, mapped: &Mapped<'_, impl Planes>) {
        let size = (self.width, self.height);
        let reach = match mapped.to_source.inverse() {
            Some(to_canvas) => {
                let source = (mapped.source.2, mapped.source.3);
                Region::drawn(to_canvas, source, mapped.step(), size)
            }
            None => Some(Region::whole(size.0, size.1)),
        };
        let Some(reach) = reach else {
            return;
        };
        self.paint_inside(reach, |x, y, pixel| {
            if let Some(over) = mapped.at(x, y) {
                blend(pixel, over);
            }
        });
    }

    fn paint_inside(&mut self, reach: Region, paint: impl Fn(usize, usize, &mut [f32; 4]) + Sync) {
        blending(reach.area());
        let columns = reach.x..reach.x + reach.width;
        self.rows(reach.y..reach.y + reach.height, |y, row| {
            for (x, pixel) in columns.clone().zip(&mut row[columns.clone()]) {
                paint(x, y, pixel);
            }
        });
    }

    pub fn sample_mapped(
        &mut self,
        picture: &impl Planes,
        reduced: Option<&Reduced>,
        to_source: Affine,
        convert: &(dyn Fn([f32; 3]) -> [f32; 3] + Sync),
    ) {
        let decode = self.decode();
        let lines = 0..self.height;
        self.rows(lines, |y, row| {
            for (x, pixel) in row.iter_mut().enumerate() {
                let (u, v) = to_source.apply(x as f32 + 0.5, y as f32 + 0.5);
                let linear = reduced.map_or_else(
                    || decode.at(ycbcr_through(picture, u, v)),
                    |reduced| reduced.inside(u, v),
                );
                let [r, g, b] = convert(linear);
                *pixel = [r, g, b, 1.0];
            }
        });
    }

    pub fn paint_picture_through(
        &mut self,
        picture: &impl Planes,
        canvas_to_picture: Affine,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let (width, height) = picture.size();
        let (width, height) = (width as f32, height as f32);
        let Some(to_canvas) = canvas_to_picture.inverse() else {
            return;
        };
        let (left, top) = to_canvas.apply(0.0, 0.0);
        let (right, bottom) = to_canvas.apply(width, height);
        let across = Fades::of(left.min(right), left.max(right), self.width);
        let down = Fades::of(top.min(bottom), top.max(bottom), self.height);
        let decode = self.decode();
        let canvas = (self.width, self.height);
        let Some(reach) = Region::drawn(to_canvas, (width, height), 1.0, canvas) else {
            return;
        };
        self.paint_inside(reach, |x, y, pixel| {
            let (u, v) = canvas_to_picture.apply(x as f32 + 0.5, y as f32 + 0.5);
            let covered = coverage(u, width, across) * coverage(v, height, down);
            if covered <= 0.0 {
                return;
            }
            let encoded = ycbcr_through(picture, u, v);
            let [r, g, b] = decode
                .at(encoded.map(|value| value * covered))
                .map(|value| value * opacity);
            blend(pixel, [r, g, b, covered * opacity]);
        });
    }

    pub fn reduce(&self, picture: &impl Planes, level: usize) -> Reduced {
        let decode = self.decode();
        let (width, height) = picture.size();
        let (width, height) = (width.div_ceil(2), height.div_ceil(2));
        blending(width * height);
        let shared_chroma = picture.chroma_steps() == (2.0, 2.0);
        let mut texels = vec![[0.0f32; 4]; width * height];
        split_rows(&mut texels, width, self.threads, |first, chunk| {
            for (index, texel) in chunk.iter_mut().enumerate() {
                let (x, y) = (index % width, first + index / width);
                let (u, v) = (2.0 * x as f32 + 1.0, 2.0 * y as f32 + 1.0);
                let [red, green, blue] = decode.at(if shared_chroma {
                    ycbcr_halved(picture, x, y)
                } else {
                    ycbcr_through(picture, u, v)
                });
                *texel = [red, green, blue, 1.0];
            }
        });
        Reduced::new(
            Texture::from_texels(width, height, texels, Encoding::Output),
            level,
        )
    }

    pub fn paint_reduced_through(
        &mut self,
        reduced: &Reduced,
        canvas_to_picture: Affine,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let Some(to_canvas) = canvas_to_picture.inverse() else {
            return;
        };
        let step = reduced.step as f32;
        let (width, height) = (reduced.texture.width as f32, reduced.texture.height as f32);
        let (left, top) = to_canvas.apply(0.0, 0.0);
        let (right, bottom) = to_canvas.apply(width * step, height * step);
        let across = Fades::of(left.min(right), left.max(right), self.width);
        let down = Fades::of(top.min(bottom), top.max(bottom), self.height);
        let canvas = (self.width, self.height);
        let drawn = (width * step, height * step);
        let Some(reach) = Region::drawn(to_canvas, drawn, step, canvas) else {
            return;
        };
        if canvas_to_picture.b == 0.0 && canvas_to_picture.c == 0.0 {
            let columns: Vec<Tap> = (0..reach.width)
                .map(|x| {
                    let (u, _) = canvas_to_picture.apply((reach.x + x) as f32 + 0.5, 0.0);
                    let weight = coverage(u / step, width, across);
                    reduced.tap(u, reduced.texture.width, weight)
                })
                .collect();
            let lines: Vec<Tap> = (0..reach.height)
                .map(|y| {
                    let (_, v) = canvas_to_picture.apply(0.0, (reach.y + y) as f32 + 0.5);
                    let weight = coverage(v / step, height, down);
                    reduced.tap(v, reduced.texture.height, weight)
                })
                .collect();
            self.paint_inside(reach, |x, y, pixel| {
                let (column, line) = (columns[x - reach.x], lines[y - reach.y]);
                let weight = column.weight * line.weight * opacity;
                if weight <= 0.0 {
                    return;
                }
                let [red, green, blue] = reduced
                    .texture
                    .mixed(column, line)
                    .map(|value| value * weight);
                blend(pixel, [red, green, blue, weight]);
            });
            return;
        }
        self.paint_inside(reach, |x, y, pixel| {
            let (u, v) = canvas_to_picture.apply(x as f32 + 0.5, y as f32 + 0.5);
            let weight =
                coverage(u / step, width, across) * coverage(v / step, height, down) * opacity;
            if weight <= 0.0 {
                return;
            }
            let [red, green, blue] = reduced.inside(u, v).map(|value| value * weight);
            blend(pixel, [red, green, blue, weight]);
        });
    }

    pub fn from_picture(picture: &Picture, output: Output) -> Self {
        let mut pixels = Vec::with_capacity(picture.width * picture.height);
        for row in 0..picture.height {
            for column in 0..picture.width {
                let [r, g, b] = ycbcr_at(picture, column, row);
                pixels.push([
                    output.to_linear(r),
                    output.to_linear(g),
                    output.to_linear(b),
                    1.0,
                ]);
            }
        }
        Self {
            width: picture.width,
            height: picture.height,
            output,
            pictures: output,
            threads: default_threads(),
            pixels,
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> [f32; 4] {
        self.pixels[y * self.width + x]
    }

    #[cfg(target_os = "macos")]
    pub(super) fn pixels_mut(&mut self) -> &mut [[f32; 4]] {
        &mut self.pixels
    }

    pub fn over(&mut self, x: usize, y: usize, linear: [f32; 4]) {
        blend(&mut self.pixels[y * self.width + x], linear);
    }

    pub fn linearize(&self, sample: [f32; 4], encoding: Encoding) -> [f32; 4] {
        linearize(self.output, sample, encoding)
    }

    pub fn rows(
        &mut self,
        range: std::ops::Range<usize>,
        paint: impl Fn(usize, &mut [[f32; 4]]) + Sync,
    ) {
        let range = range.start.min(self.height)..range.end.min(self.height);
        if range.is_empty() {
            return;
        }
        let width = self.width;
        let pixels = &mut self.pixels[range.start * width..range.end * width];
        let threads = self
            .threads
            .min(range.len().div_ceil(ROWS_PER_THREAD))
            .max(1);
        if threads == 1 {
            for (offset, row) in pixels.chunks_mut(width).enumerate() {
                paint(range.start + offset, row);
            }
            return;
        }
        let band = range.len().div_ceil(threads);
        std::thread::scope(|scope| {
            for (index, chunk) in pixels.chunks_mut(band * width).enumerate() {
                let paint = &paint;
                let first = range.start + index * band;
                scope.spawn(move || {
                    counted(|| {
                        for (offset, row) in chunk.chunks_mut(width).enumerate() {
                            paint(first + offset, row);
                        }
                    });
                });
            }
        });
    }

    pub fn draw(&mut self, texture: &Texture, canvas_to_texture: Affine, opacity: f32) {
        self.draw_masked(texture, canvas_to_texture, opacity, |_, _| 1.0);
    }

    pub fn draw_masked(
        &mut self,
        texture: &Texture,
        canvas_to_texture: Affine,
        opacity: f32,
        coverage: impl Fn(f32, f32) -> f32 + Sync,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let Some(texture_to_canvas) = canvas_to_texture.inverse() else {
            return;
        };
        let (w, h) = (texture.width as f32, texture.height as f32);
        let corners =
            [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|(x, y)| texture_to_canvas.apply(x, y));
        let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for (x, y) in corners {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        let columns = clamp_span(left, right, self.width);
        let lines = clamp_span(top, bottom, self.height);
        let output = self.output;
        self.rows(lines, |y, row| {
            for x in columns.clone() {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let (u, v) = canvas_to_texture.apply(cx, cy);
                let sample = texture.sample(u - 0.5, v - 0.5);
                if sample[3] <= 0.0 {
                    continue;
                }
                let weight = opacity * coverage(cx, cy);
                if weight <= 0.0 {
                    continue;
                }
                let mut linear = linearize(output, sample, texture.encoding);
                if texture.display_p3 && output == Output::Rec709 {
                    let [red, green, blue] =
                        linear_from_display_p3([linear[0], linear[1], linear[2]]);
                    linear = [red, green, blue, linear[3]];
                }
                for channel in &mut linear {
                    *channel *= weight;
                }
                blend(&mut row[x], linear);
            }
        });
    }

    pub fn fill(
        &mut self,
        coverage: &[f32],
        (width, height): (usize, usize),
        origin: (i64, i64),
        linear_premultiplied: [f32; 4],
    ) {
        if coverage.len() != width * height {
            return;
        }
        let span = |origin: i64, length: usize, limit: usize| {
            let start = origin.clamp(0, limit as i64) as usize;
            let end = (origin + length as i64).clamp(0, limit as i64) as usize;
            start..end
        };
        let columns = span(origin.0, width, self.width);
        let lines = span(origin.1, height, self.height);
        self.rows(lines, |y, row| {
            let mask_row = (y as i64 - origin.1) as usize;
            for x in columns.clone() {
                let mask_column = (x as i64 - origin.0) as usize;
                let Some(&weight) = coverage.get(mask_row * width + mask_column) else {
                    continue;
                };
                if weight <= 0.0 {
                    continue;
                }
                blend(
                    &mut row[x],
                    linear_premultiplied.map(|channel| channel * weight),
                );
            }
        });
    }

    fn encoded(curve: &Curve, pixel: [f32; 4]) -> [f32; 3] {
        let alpha = pixel[3].max(f32::EPSILON);
        let shown = if alpha >= OPAQUE { 1.0 } else { alpha };
        [
            shown * curve.at(pixel[0] / alpha),
            shown * curve.at(pixel[1] / alpha),
            shown * curve.at(pixel[2] / alpha),
        ]
    }

    pub fn to_rgb8(&self) -> Result<RgbImage> {
        let width = self.width;
        let curves = self.output.curves();
        let mut raw = vec![0u8; width * self.height * 3];
        split_rows(&mut raw, width * 3, self.threads, |first, chunk| {
            for (offset, out) in chunk.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let pixel = self.pixels[first * width + offset];
                let alpha = pixel[3].max(f32::EPSILON);
                *out = if alpha >= OPAQUE {
                    [0, 1, 2].map(|channel| curves.codes.at(pixel[channel] / alpha))
                } else {
                    [0, 1, 2]
                        .map(|channel| code_value(alpha * curves.encode.at(pixel[channel] / alpha)))
                };
            }
        });
        RgbImage::from_raw(width as u32, self.height as u32, raw)
            .ok_or_else(|| anyhow!("internal error: the frame has the wrong size"))
    }

    pub fn to_picture(&self) -> Picture {
        let (width, height) = (self.width, self.height);
        let chroma = width.div_ceil(2) * height.div_ceil(2);
        let mut picture = Picture {
            width,
            height,
            y: vec![0; width * height],
            u: vec![0; chroma],
            v: vec![0; chroma],
        };
        self.store(&mut picture, Region::whole(width, height));
        picture
    }

    pub fn to_wide_picture(&self, depth: u8, subsampling: Subsampling) -> Result<WidePicture> {
        let (width, height) = (self.width, self.height);
        let (chroma_width, chroma_height) = subsampling.chroma(width, height);
        let chroma = chroma_width * chroma_height;
        let planes = [width * height, chroma, chroma].map(|samples| vec![0u16; samples]);
        let mut picture = WidePicture::new((width, height), depth, subsampling, planes)?;
        self.store_wide(&mut picture, Region::whole(width, height));
        Ok(picture)
    }

    fn encode_rows<S: Send>(
        &self,
        [y_plane, u_plane, v_plane]: [&mut [S]; 3],
        (width, height): (usize, usize),
        subsampling: Subsampling,
        columns: std::ops::Range<usize>,
        chroma_rows: std::ops::Range<usize>,
        code: &(impl Fn(f32) -> S + Sync),
    ) {
        if columns.is_empty() || chroma_rows.is_empty() {
            return;
        }
        blending(columns.len() * chroma_rows.len() * subsampling.factors().1);
        let (across, down) = subsampling.factors();
        let (chroma_w, _) = subsampling.chroma(width, height);
        let curve = &self.output.curves().encode;
        let threads = self
            .threads
            .min((chroma_rows.len() * down).div_ceil(ROWS_PER_THREAD))
            .max(1);
        let band = chroma_rows.len().div_ceil(threads);
        let first_row = chroma_rows.start;
        let last_line = (chroma_rows.end * down).min(height);
        let y_rows = &mut y_plane[first_row * down * width..last_line * width];
        let u_rows = &mut u_plane[first_row * chroma_w..chroma_rows.end * chroma_w];
        let v_rows = &mut v_plane[first_row * chroma_w..chroma_rows.end * chroma_w];
        let encode_band = |band_first: usize, y: &mut [S], u: &mut [S], v: &mut [S]| {
            for (index, (u_row, v_row)) in u
                .chunks_mut(chroma_w)
                .zip(v.chunks_mut(chroma_w))
                .enumerate()
            {
                let mut cb = vec![0f32; chroma_w];
                let mut cr = vec![0f32; chroma_w];
                let mut count = vec![0f32; chroma_w];
                for line in 0..down {
                    let row = (band_first + index) * down + line;
                    if row >= height {
                        break;
                    }
                    let local = (index * down + line) * width;
                    for column in columns.clone() {
                        let [r, g, b] =
                            Self::encoded(curve, self.pixels[row * self.width + column]);
                        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        y[local + column] = code(16.0 + 219.0 * luma);
                        cb[column / across] += (b - luma) / 1.8556;
                        cr[column / across] += (r - luma) / 1.5748;
                        count[column / across] += 1.0;
                    }
                }
                for at in columns.start / across..columns.end.div_ceil(across) {
                    let n = count[at].max(1.0);
                    u_row[at] = code(128.0 + 224.0 * cb[at] / n);
                    v_row[at] = code(128.0 + 224.0 * cr[at] / n);
                }
            }
        };
        std::thread::scope(|scope| {
            for (index, ((y, u), v)) in y_rows
                .chunks_mut(band * down * width)
                .zip(u_rows.chunks_mut(band * chroma_w))
                .zip(v_rows.chunks_mut(band * chroma_w))
                .enumerate()
            {
                let encode_band = &encode_band;
                scope.spawn(move || counted(|| encode_band(first_row + index * band, y, u, v)));
            }
        });
    }
}

#[cfg(test)]
#[path = "linear_tests.rs"]
mod tests;
