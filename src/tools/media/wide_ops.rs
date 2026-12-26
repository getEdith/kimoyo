use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use anyhow::Result;

use super::grade::Grade;
use super::h264::{Color, Orient, Picture, box_blur, crop_plane, paste_plane, resize_plane};
use super::linear::split_rows;
use super::overlay::Overlay;
use super::stabilize::{Motion, warp, warp_plane};
use super::video_denoise::Denoiser;
use super::wide_picture::{Image, Subsampling, WidePicture};

pub trait Component: image::Primitive + Default + Send + Sync + 'static {
    const MAX: u32;
    fn value(self) -> u32;
    fn narrow(value: u32) -> Self;
}

impl Component for u8 {
    const MAX: u32 = 255;

    #[inline]
    fn value(self) -> u32 {
        u32::from(self)
    }

    #[inline]
    fn narrow(value: u32) -> Self {
        value as Self
    }
}

impl Component for u16 {
    const MAX: u32 = 65535;

    #[inline]
    fn value(self) -> u32 {
        u32::from(self)
    }

    #[inline]
    fn narrow(value: u32) -> Self {
        value as Self
    }
}

pub(super) type PlaneMut<'a, T> = (&'a mut [T], (usize, usize));

pub(super) trait Planes {
    type Sample: Component;
    fn shift(&self) -> u32;
    fn planes_mut(&mut self) -> [PlaneMut<'_, Self::Sample>; 3];
}

impl Planes for Picture {
    type Sample = u8;

    fn shift(&self) -> u32 {
        0
    }

    fn planes_mut(&mut self) -> [PlaneMut<'_, u8>; 3] {
        let chroma = self.chroma();
        [
            (&mut self.y, (self.width, self.height)),
            (&mut self.u, chroma),
            (&mut self.v, chroma),
        ]
    }
}

impl Planes for WidePicture {
    type Sample = u16;

    fn shift(&self) -> u32 {
        u32::from(self.depth - 8)
    }

    fn planes_mut(&mut self) -> [PlaneMut<'_, u16>; 3] {
        let chroma = self.chroma();
        [
            (&mut self.y, (self.width, self.height)),
            (&mut self.u, chroma),
            (&mut self.v, chroma),
        ]
    }
}

pub(super) trait Planar: Sized + Send {
    fn size(&self) -> (usize, usize);
    fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Self;
    fn scaled(self, width: usize, height: usize) -> Result<Self>;
    fn padded(self, width: usize, height: usize) -> Self;
    fn placed_on(self, canvas: Self) -> Self;
    fn blurred(self, radius: usize, passes: usize) -> Self;
    fn brightened(self, offset: f64) -> Self;
    fn limited(self, color: Color) -> Self;
    fn oriented(self, orient: Orient) -> Self;
    fn faded(self, gain: f64) -> Self;
    fn graded(self, grade: &Grade) -> Self;
    fn overlaid(self, overlay: &Overlay) -> Self;
    fn warped(&self, correction: Motion) -> Self;
    fn denoised(self, denoiser: &mut Denoiser) -> Self;

    fn fitted(self, width: usize, height: usize) -> Result<Self> {
        let (own_width, own_height) = self.size();
        if (width, height) == (own_width, own_height) {
            return Ok(self);
        }
        let scale = (width as f64 / own_width as f64).min(height as f64 / own_height as f64);
        let inner = |side: usize, limit: usize| {
            (((side as f64 * scale).round() as usize) & !1).clamp(2, limit)
        };
        let (inner_width, inner_height) = (inner(own_width, width), inner(own_height, height));
        Ok(self
            .scaled(inner_width, inner_height)?
            .padded(width, height))
    }
}

impl Planar for Picture {
    fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        Self::crop(self, x, y, width, height)
    }

    fn scaled(self, width: usize, height: usize) -> Result<Self> {
        Self::scaled(self, width, height)
    }

    fn padded(self, width: usize, height: usize) -> Self {
        Self::padded(self, width, height)
    }

    fn placed_on(self, canvas: Self) -> Self {
        Self::placed_on(self, canvas)
    }

    fn blurred(self, radius: usize, passes: usize) -> Self {
        Self::blurred(self, radius, passes)
    }

    fn brightened(self, offset: f64) -> Self {
        Self::brightened(self, offset)
    }

    fn limited(self, color: Color) -> Self {
        Self::limited(self, color)
    }

    fn oriented(self, orient: Orient) -> Self {
        Self::oriented(self, orient)
    }

    fn faded(self, gain: f64) -> Self {
        Self::faded(self, gain)
    }

    fn graded(mut self, grade: &Grade) -> Self {
        grade.apply(&mut self);
        self
    }

    fn overlaid(mut self, overlay: &Overlay) -> Self {
        overlay.apply(&mut self);
        self
    }

    fn warped(&self, correction: Motion) -> Self {
        warp(self, correction)
    }

    fn denoised(self, denoiser: &mut Denoiser) -> Self {
        denoiser.apply(self)
    }
}

fn resample_plane<T: Component>(
    source: &[T],
    (width, height): (usize, usize),
    from: Subsampling,
    to: Subsampling,
) -> Vec<T> {
    let (source_width, _) = from.chroma(width, height);
    let ((from_x, from_y), (to_x, to_y)) = (from.factors(), to.factors());
    let (out_width, out_height) = to.chroma(width, height);
    let mut out = Vec::with_capacity(out_width * out_height);
    for row in 0..out_height {
        let rows = row * to_y..((row + 1) * to_y).min(height);
        for column in 0..out_width {
            let columns = column * to_x..((column + 1) * to_x).min(width);
            let count = (rows.len() * columns.len()).max(1) as u32;
            let total: u32 = rows
                .clone()
                .flat_map(|y| columns.clone().map(move |x| (x, y)))
                .map(|(x, y)| source[y / from_y * source_width + x / from_x].value())
                .sum();
            out.push(T::narrow((total + count / 2) / count));
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Recode {
    from: u8,
    to: u8,
}

impl Recode {
    fn at(self, value: u32) -> u16 {
        if self.to >= self.from {
            return (value << (self.to - self.from)) as u16;
        }
        let shift = self.from - self.to;
        ((value + (1 << (shift - 1))) >> shift).min((1 << self.to) - 1) as u16
    }
}

fn neighbours(at: usize, length: usize, raised: bool) -> (usize, usize) {
    if !raised {
        return (at, at);
    }
    let near = at / 2;
    let far = if at.is_multiple_of(2) {
        near.saturating_sub(1)
    } else {
        (near + 1).min(length - 1)
    };
    (near, far)
}

fn cover_rows(
    (target, (width, height)): (&mut [u16], (usize, usize)),
    (layer_width, layer_height): (usize, usize),
    (x, y): (i64, i64),
    threads: usize,
    fill: impl Fn(usize, Range<usize>, &mut [u16]) + Sync,
) {
    let left = x.clamp(0, width as i64);
    let right = (x + layer_width as i64).clamp(left, width as i64);
    let top = y.clamp(0, height as i64);
    let bottom = (y + layer_height as i64).clamp(top, height as i64);
    if left == right || top == bottom {
        return;
    }
    let columns = (left - x) as usize..(right - x) as usize;
    let (left, right) = (left as usize, right as usize);
    let rows = &mut target[top as usize * width..bottom as usize * width];
    split_rows(rows, width, threads, |first, chunk| {
        for (index, row) in chunk.chunks_mut(width).enumerate() {
            let line = (top - y) as usize + first + index;
            fill(line, columns.clone(), &mut row[left..right]);
        }
    });
}

fn cover_plane<T: Component>(
    target: (&mut [u16], (usize, usize)),
    (source, size): (&[T], (usize, usize)),
    at: (i64, i64),
    recode: Recode,
    threads: usize,
) {
    cover_rows(target, size, at, threads, |row, columns, out| {
        let line = &source[row * size.0..(row + 1) * size.0];
        for (out, value) in out.iter_mut().zip(&line[columns]) {
            *out = recode.at(value.value());
        }
    });
}

impl WidePicture {
    pub const fn max(&self) -> u16 {
        ((1u32 << self.depth) - 1) as u16
    }

    const fn level(&self, eight: u16) -> u16 {
        eight << (self.depth - 8)
    }

    pub fn from_8bit(picture: Picture, depth: u8) -> Self {
        let shift = depth - 8;
        let widen = |plane: Vec<u8>| -> Vec<u16> {
            plane
                .into_iter()
                .map(|value| u16::from(value) << shift)
                .collect()
        };
        Self {
            width: picture.width,
            height: picture.height,
            depth,
            subsampling: Subsampling::Yuv420,
            y: widen(picture.y),
            u: widen(picture.u),
            v: widen(picture.v),
        }
    }

    pub fn resampled(self, subsampling: Subsampling) -> Self {
        if subsampling == self.subsampling {
            return self;
        }
        let (size, from) = ((self.width, self.height), self.subsampling);
        let convert = |plane: &[u16]| resample_plane(plane, size, from, subsampling);
        Self {
            u: convert(&self.u),
            v: convert(&self.v),
            subsampling,
            ..self
        }
    }

    pub fn cover(&mut self, layer: &Image, at: (i64, i64), threads: usize) {
        match layer {
            Image::Eight(picture) => {
                let planes = [&picture.y, &picture.u, &picture.v].map(Vec::as_slice);
                let size = (picture.width, picture.height);
                self.cover_planes(planes, (size, 8, Subsampling::Yuv420), at, threads);
            }
            Image::Wide(picture) => {
                let planes = [&picture.y, &picture.u, &picture.v].map(Vec::as_slice);
                let size = (picture.width, picture.height);
                let shape = (size, picture.depth, picture.subsampling);
                self.cover_planes(planes, shape, at, threads);
            }
        }
    }

    fn cover_planes<T: Component>(
        &mut self,
        [y, u, v]: [&[T]; 3],
        (size, depth, layout): ((usize, usize), u8, Subsampling),
        at: (i64, i64),
        threads: usize,
    ) {
        let recode = Recode {
            from: depth,
            to: self.depth,
        };
        let luma = (self.width, self.height);
        cover_plane((&mut self.y, luma), (y, size), at, recode, threads);
        let (across, down) = self.subsampling.factors();
        let at = (at.0.div_euclid(across as i64), at.1.div_euclid(down as i64));
        let (chroma, from) = (self.chroma(), layout.chroma(size.0, size.1));
        let wanted = self.subsampling.chroma(size.0, size.1);
        let coarse = layout.factors();
        let raises = (coarse.0 > across, coarse.1 > down);
        for (target, source) in [(&mut self.u, u), (&mut self.v, v)] {
            if layout == self.subsampling {
                cover_plane((target, chroma), (source, from), at, recode, threads);
            } else if raises.0 || raises.1 {
                let quarters = Recode {
                    from: depth + 2,
                    to: self.depth,
                };
                let sixteenths = Recode {
                    from: depth + 4,
                    to: self.depth,
                };
                cover_rows(
                    (target, chroma),
                    wanted,
                    at,
                    threads,
                    |row, columns, out| {
                        let (near, far) = neighbours(row, from.1, raises.1);
                        let line = |at: usize| &source[at * from.0..(at + 1) * from.0];
                        let (near, far) = (line(near), line(far));
                        if raises.0 {
                            let mixed = |at: usize| near[at].value() * 3 + far[at].value();
                            for (out, column) in out.iter_mut().zip(columns) {
                                let (near, far) = neighbours(column, from.0, true);
                                *out = sixteenths.at(mixed(near) * 3 + mixed(far));
                            }
                            return;
                        }
                        let mixed = near[columns.clone()].iter().zip(&far[columns]);
                        for (out, (near, far)) in out.iter_mut().zip(mixed) {
                            *out = quarters.at(near.value() * 3 + far.value());
                        }
                    },
                );
            } else {
                let source = resample_plane(source, size, layout, self.subsampling);
                cover_plane((target, chroma), (&source, wanted), at, recode, threads);
            }
        }
    }

    pub fn deepened(self, depth: u8) -> Self {
        if depth == self.depth {
            return self;
        }
        let from = self.depth;
        let convert = |plane: Vec<u16>| -> Vec<u16> {
            plane
                .into_iter()
                .map(|value| {
                    if depth > from {
                        value << (depth - from)
                    } else {
                        let shift = from - depth;
                        ((u32::from(value) + (1 << (shift - 1))) >> shift).min((1 << depth) - 1)
                            as u16
                    }
                })
                .collect()
        };
        Self {
            y: convert(self.y),
            u: convert(self.u),
            v: convert(self.v),
            depth,
            ..self
        }
    }

    fn with_planes(&self, (width, height): (usize, usize), [y, u, v]: [Vec<u16>; 3]) -> Self {
        Self {
            width,
            height,
            depth: self.depth,
            subsampling: self.subsampling,
            y,
            u,
            v,
        }
    }
}

impl Planar for WidePicture {
    fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        let (x, y) = (x & !1, y & !1);
        let width = width.min(self.width.saturating_sub(x));
        let height = height.min(self.height.saturating_sub(y));
        let (step_x, step_y) = self.subsampling.factors();
        let (chroma_stride, _) = self.chroma();
        let (chroma_width, chroma_height) = self.subsampling.chroma(width, height);
        let chroma = |plane: &[u16]| {
            crop_plane(
                plane,
                chroma_stride,
                x / step_x,
                y / step_y,
                chroma_width,
                chroma_height,
            )
        };
        self.with_planes(
            (width, height),
            [
                crop_plane(&self.y, self.width, x, y, width, height),
                chroma(&self.u),
                chroma(&self.v),
            ],
        )
    }

    fn scaled(self, width: usize, height: usize) -> Result<Self> {
        if (width, height) == (self.width, self.height) {
            return Ok(self);
        }
        let (size, chroma) = ((self.width, self.height), self.chroma());
        let target = self.subsampling.chroma(width, height);
        let most = self.max();
        let resize = |plane: Vec<u16>, from, to| -> Result<Vec<u16>> {
            let mut plane = resize_plane(plane, from, to)?;
            for value in &mut plane {
                *value = (*value).min(most);
            }
            Ok(plane)
        };
        Ok(Self {
            width,
            height,
            y: resize(self.y, size, (width, height))?,
            u: resize(self.u, chroma, target)?,
            v: resize(self.v, chroma, target)?,
            ..self
        })
    }

    fn padded(self, width: usize, height: usize) -> Self {
        let (chroma_width, chroma_height) = self.subsampling.chroma(width, height);
        let (black, gray) = (self.level(16), self.level(128));
        let canvas = self.with_planes(
            (width, height),
            [
                vec![black; width * height],
                vec![gray; chroma_width * chroma_height],
                vec![gray; chroma_width * chroma_height],
            ],
        );
        self.placed_on(canvas)
    }

    fn placed_on(self, mut canvas: Self) -> Self {
        let source = self.resampled(canvas.subsampling).deepened(canvas.depth);
        let (x, y) = (
            (canvas.width.saturating_sub(source.width) / 2) & !1,
            (canvas.height.saturating_sub(source.height) / 2) & !1,
        );
        let (step_x, step_y) = canvas.subsampling.factors();
        let (chroma_stride, _) = canvas.chroma();
        let (source_chroma, _) = source.chroma();
        let at = (x / step_x, y / step_y);
        paste_plane(&mut canvas.y, canvas.width, &source.y, source.width, (x, y));
        paste_plane(&mut canvas.u, chroma_stride, &source.u, source_chroma, at);
        paste_plane(&mut canvas.v, chroma_stride, &source.v, source_chroma, at);
        canvas
    }

    fn blurred(mut self, radius: usize, passes: usize) -> Self {
        for (plane, size) in self.planes_mut() {
            box_blur(plane, size, radius, passes);
        }
        self
    }

    fn brightened(mut self, offset: f64) -> Self {
        let offset = offset * f64::from(1u32 << self.shift());
        let max = f64::from(self.max());
        for value in &mut self.y {
            *value = (f64::from(*value) + offset).round().clamp(0.0, max) as u16;
        }
        self
    }

    fn limited(mut self, color: Color) -> Self {
        if !color.full() {
            return self;
        }
        let (black, gray) = (u32::from(self.level(16)), f32::from(self.level(128)));
        for value in &mut self.y {
            *value = (black + (u32::from(*value) * 219 + 127) / 255) as u16;
        }
        for value in self.u.iter_mut().chain(self.v.iter_mut()) {
            *value = (gray + (f32::from(*value) - gray) * 224.0 / 255.0).round() as u16;
        }
        self
    }

    fn oriented(self, orient: Orient) -> Self {
        if orient == Orient::IDENTITY {
            return self;
        }
        if orient.turns() && self.subsampling == Subsampling::Yuv422 {
            return self
                .resampled(Subsampling::Yuv444)
                .oriented(orient)
                .resampled(Subsampling::Yuv422);
        }
        let (chroma_width, chroma_height) = self.chroma();
        let size = orient.size(self.width, self.height);
        let planes = [
            orient.plane(&self.y, self.width, self.height),
            orient.plane(&self.u, chroma_width, chroma_height),
            orient.plane(&self.v, chroma_width, chroma_height),
        ];
        self.with_planes(size, planes)
    }

    fn faded(mut self, gain: f64) -> Self {
        if gain >= 1.0 {
            return self;
        }
        let (black, gray) = (f64::from(self.level(16)), f64::from(self.level(128)));
        for value in &mut self.y {
            *value = (black + (f64::from(*value) - black).max(0.0) * gain).round() as u16;
        }
        for value in self.u.iter_mut().chain(self.v.iter_mut()) {
            *value = (gray + (f64::from(*value) - gray) * gain).round() as u16;
        }
        self
    }

    fn graded(mut self, grade: &Grade) -> Self {
        grade.apply_wide(&mut self);
        self
    }

    fn overlaid(mut self, overlay: &Overlay) -> Self {
        overlay.apply_wide(&mut self);
        self
    }

    fn warped(&self, correction: Motion) -> Self {
        if correction == Motion::default() {
            return self.clone();
        }
        if self.subsampling == Subsampling::Yuv422 {
            return self
                .clone()
                .resampled(Subsampling::Yuv444)
                .warped(correction)
                .resampled(Subsampling::Yuv422);
        }
        let (step_x, step_y) = self.subsampling.factors();
        let scale = (1.0 / step_x as f64, 1.0 / step_y as f64);
        let chroma = self.chroma();
        let size = (self.width, self.height);
        self.with_planes(
            size,
            [
                warp_plane(&self.y, size, correction, (1.0, 1.0)),
                warp_plane(&self.u, chroma, correction, scale),
                warp_plane(&self.v, chroma, correction, scale),
            ],
        )
    }

    fn denoised(self, denoiser: &mut Denoiser) -> Self {
        denoiser.apply(self)
    }
}

impl Planar for Image {
    fn size(&self) -> (usize, usize) {
        Self::size(self)
    }

    fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        match self {
            Self::Eight(picture) => Self::Eight(Planar::crop(picture, x, y, width, height)),
            Self::Wide(picture) => Self::Wide(picture.crop(x, y, width, height)),
        }
    }

    fn scaled(self, width: usize, height: usize) -> Result<Self> {
        Ok(match self {
            Self::Eight(picture) => Self::Eight(Planar::scaled(picture, width, height)?),
            Self::Wide(picture) => Self::Wide(picture.scaled(width, height)?),
        })
    }

    fn padded(self, width: usize, height: usize) -> Self {
        self.map(
            |picture| Planar::padded(picture, width, height),
            |picture| picture.padded(width, height),
        )
    }

    fn placed_on(self, canvas: Self) -> Self {
        match (self, canvas) {
            (Self::Eight(picture), Self::Eight(canvas)) => {
                Self::Eight(Planar::placed_on(picture, canvas))
            }
            (Self::Wide(picture), Self::Wide(canvas)) => Self::Wide(picture.placed_on(canvas)),
            (Self::Eight(picture), Self::Wide(canvas)) => {
                let depth = canvas.depth;
                Self::Wide(WidePicture::from_8bit(picture, depth).placed_on(canvas))
            }
            (Self::Wide(picture), Self::Eight(canvas)) => {
                Self::Eight(Planar::placed_on(picture.to_8bit(), canvas))
            }
        }
    }

    fn blurred(self, radius: usize, passes: usize) -> Self {
        self.map(
            |picture| Planar::blurred(picture, radius, passes),
            |picture| picture.blurred(radius, passes),
        )
    }

    fn brightened(self, offset: f64) -> Self {
        self.map(
            |picture| Planar::brightened(picture, offset),
            |picture| picture.brightened(offset),
        )
    }

    fn limited(self, color: Color) -> Self {
        self.map(
            |picture| Planar::limited(picture, color),
            |picture| picture.limited(color),
        )
    }

    fn oriented(self, orient: Orient) -> Self {
        self.map(
            |picture| Planar::oriented(picture, orient),
            |picture| picture.oriented(orient),
        )
    }

    fn faded(self, gain: f64) -> Self {
        self.map(
            |picture| Planar::faded(picture, gain),
            |picture| picture.faded(gain),
        )
    }

    fn graded(self, grade: &Grade) -> Self {
        if let (Self::Eight(_), true) = (&self, grade.is_lit()) {
            let mut picture = self.into_wide(10, Subsampling::Yuv420);
            grade.apply_wide(&mut picture);
            return Self::Wide(picture);
        }
        self.map(
            |picture| picture.graded(grade),
            |picture| picture.graded(grade),
        )
    }

    fn overlaid(self, overlay: &Overlay) -> Self {
        if let (Self::Eight(_), true) = (&self, overlay.is_lit()) {
            let mut picture = self.into_wide(10, Subsampling::Yuv420);
            overlay.apply_wide(&mut picture);
            return Self::Wide(picture);
        }
        self.map(
            |picture| picture.overlaid(overlay),
            |picture| picture.overlaid(overlay),
        )
    }

    fn warped(&self, correction: Motion) -> Self {
        match self {
            Self::Eight(picture) => Self::Eight(picture.warped(correction)),
            Self::Wide(picture) => Self::Wide(picture.warped(correction)),
        }
    }

    fn denoised(self, denoiser: &mut Denoiser) -> Self {
        match self {
            Self::Eight(picture) => Self::Eight(denoiser.apply(picture)),
            Self::Wide(picture) => Self::Wide(denoiser.apply(picture)),
        }
    }
}

impl Image {
    fn map(
        self,
        eight: impl FnOnce(Picture) -> Picture,
        wide: impl FnOnce(WidePicture) -> WidePicture,
    ) -> Self {
        match self {
            Self::Eight(picture) => Self::Eight(eight(picture)),
            Self::Wide(picture) => Self::Wide(wide(picture)),
        }
    }
}

#[derive(Clone)]
pub(super) enum Op {
    Crop(usize, usize, usize, usize),
    Limit(Color),
    Grade(Arc<Grade>),
    Orient(Orient),
    Scale(usize, usize),
    Fit(usize, usize),
    Pad {
        inner: (usize, usize),
        size: (usize, usize),
    },
    Backdrop {
        inner: (usize, usize),
        area: (usize, usize, usize, usize),
        size: (usize, usize),
    },
    Overlay(Arc<Overlay>),
}

#[derive(Clone, Default)]
pub(super) struct Ops(Vec<Op>);

impl Ops {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn then(mut self, op: Op) -> Self {
        self.0.push(op);
        self
    }

    #[must_use]
    pub fn then_some(self, op: Option<Op>) -> Self {
        match op {
            Some(op) => self.then(op),
            None => self,
        }
    }

    pub fn apply<P: Planar>(&self, mut picture: P) -> Result<P> {
        for op in &self.0 {
            picture = match op {
                Op::Crop(x, y, width, height) => picture.crop(*x, *y, *width, *height),
                Op::Limit(color) => picture.limited(*color),
                Op::Grade(grade) => picture.graded(grade),
                Op::Orient(orient) => picture.oriented(*orient),
                Op::Scale(width, height) => picture.scaled(*width, *height)?,
                Op::Fit(width, height) => picture.fitted(*width, *height)?,
                Op::Pad { inner, size } => picture.scaled(inner.0, inner.1)?.padded(size.0, size.1),
                Op::Backdrop { inner, area, size } => {
                    let back = picture
                        .crop(area.0, area.1, area.2, area.3)
                        .scaled(size.0, size.1)?
                        .blurred(20, 5)
                        .brightened(-0.08 * 255.0);
                    picture.scaled(inner.0, inner.1)?.placed_on(back)
                }
                Op::Overlay(overlay) => picture.overlaid(overlay),
            };
        }
        Ok(picture)
    }
}

pub(super) struct Picks<'a, P> {
    wanted: &'a HashMap<usize, Vec<usize>>,
    pending: Vec<(usize, P)>,
}

impl<'a, P: Clone> Picks<'a, P> {
    pub fn new(wanted: &'a HashMap<usize, Vec<usize>>) -> Self {
        Self {
            wanted,
            pending: Vec::new(),
        }
    }

    pub fn next(
        &mut self,
        source: &mut impl FnMut() -> Result<Option<(usize, P)>>,
    ) -> Result<Option<(usize, P)>> {
        loop {
            if let Some(frame) = self.pending.pop() {
                return Ok(Some(frame));
            }
            let Some((index, picture)) = source()? else {
                return Ok(None);
            };
            if let Some((first, rest)) = self
                .wanted
                .get(&index)
                .and_then(|slots| slots.split_first())
            {
                for slot in rest.iter().rev() {
                    self.pending.push((*slot, picture.clone()));
                }
                self.pending.push((*first, picture));
            }
        }
    }
}
