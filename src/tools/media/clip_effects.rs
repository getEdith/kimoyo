use anyhow::Result;
use serde::Deserialize;

use super::backdrop_layer::{self, Frame};
use super::common::invalid;
use super::linear::{
    Affine, LinearCanvas, Output, Planes, Reductions, Region, linear_to_srgb,
    linear_to_video_gamma, reduced_step, srgb_to_linear, video_gamma_to_linear,
};
use super::timeline::{Rect, Scaling};
use super::transition_layer::blur;
use super::zoom::State;

const EXPOSURE_MAX: f64 = 10.0;
const LEVEL_MAX: f64 = 4.0;
const FFMPEG_SATURATION_MAX: f64 = 3.0;
const SCALE_MAX: f64 = 100.0;
const OFFSET_MAX: f64 = 100.0;
const ROTATION_MAX: f64 = 36_000.0;
const KEYFRAMES_MAX: usize = 10_000;
const BLUR_MAX: f64 = 1000.0;
const CROP_SIDE_MIN: f64 = 0.01;
const LUMA: [f32; 3] = [0.2125, 0.7154, 0.0721];
pub(super) const TO_DISPLAY_P3: [[f32; 3]; 3] = [
    [0.822_462, 0.177_538, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_6, 0.072_397_4, 0.910_519_9],
];

fn one() -> f64 {
    1.0
}

fn blur_default() -> f64 {
    65.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradeMode {
    #[default]
    Native,
    Ffmpeg709,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Domain {
    #[default]
    Srgb,
    Bt709,
    Bt709ToSrgb,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    #[default]
    Linear,
    Smooth,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Framing {
    Fit,
    #[default]
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropSpec {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyframeSpec {
    time: f64,
    #[serde(default = "one")]
    scale: f64,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    #[serde(default)]
    rotation: f64,
    #[serde(default)]
    ease: Ease,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradeSpec {
    #[serde(default)]
    exposure: f64,
    #[serde(default)]
    brightness: f64,
    #[serde(default = "one")]
    contrast: f64,
    #[serde(default = "one")]
    saturation: f64,
    #[serde(default)]
    mode: GradeMode,
    #[serde(default)]
    domain: Domain,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundSpec {
    #[serde(default)]
    fit: Framing,
    #[serde(default = "blur_default")]
    blur: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time: f64,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub rotation: f64,
    pub ease: Ease,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grade {
    pub exposure: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub mode: GradeMode,
    pub domain: Domain,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            mode: GradeMode::Native,
            domain: Domain::Srgb,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Background {
    pub fit: Framing,
    pub blur: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Effects {
    pub crop: Option<Crop>,
    pub keyframes: Vec<Keyframe>,
    pub grade: Grade,
    pub background: Option<Background>,
    pub frame: Option<Frame>,
}

fn finite(value: f64, owner: &str, name: &str) -> anyhow::Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{owner}: `{name}` must be a finite number"
        )))
    }
}

fn within(value: f64, low: f64, high: f64, owner: &str, name: &str) -> anyhow::Result<f64> {
    let value = finite(value, owner, name)?;
    if (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{owner}: `{name}` must be from {low} to {high}"
        )))
    }
}

pub(super) fn crop(spec: CropSpec, owner: &str) -> anyhow::Result<Crop> {
    let x = within(spec.x, 0.0, 1.0, owner, "crop.x")?;
    let y = within(spec.y, 0.0, 1.0, owner, "crop.y")?;
    let width = within(spec.width, CROP_SIDE_MIN, 1.0, owner, "crop.width")?;
    let height = within(spec.height, CROP_SIDE_MIN, 1.0, owner, "crop.height")?;
    if x + width > 1.0 + 1e-9 || y + height > 1.0 + 1e-9 {
        return Err(invalid(format!(
            "{owner}: `crop` must stay inside the picture: x + width and y + height at most 1"
        )));
    }
    Ok(Crop {
        x,
        y,
        width,
        height,
    })
}

pub(super) fn keyframes(specs: &[KeyframeSpec], owner: &str) -> anyhow::Result<Vec<Keyframe>> {
    if specs.len() > KEYFRAMES_MAX {
        return Err(invalid(format!(
            "{owner}: at most {KEYFRAMES_MAX} `keyframes`"
        )));
    }
    let mut out: Vec<Keyframe> = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let name = |field: &str| format!("keyframes[{index}].{field}");
        let time = finite(spec.time, owner, &name("time"))?;
        if time < 0.0 {
            return Err(invalid(format!(
                "{owner}: `{}` must not be negative",
                name("time")
            )));
        }
        if out.last().is_some_and(|last| last.time >= time) {
            return Err(invalid(format!("{owner}: `keyframes` times must increase")));
        }
        let scale = finite(spec.scale, owner, &name("scale"))?;
        if scale <= 0.0 || scale > SCALE_MAX {
            return Err(invalid(format!(
                "{owner}: `{}` must be more than 0 and at most {SCALE_MAX}",
                name("scale")
            )));
        }
        out.push(Keyframe {
            time,
            scale,
            x: within(spec.x, -OFFSET_MAX, OFFSET_MAX, owner, &name("x"))?,
            y: within(spec.y, -OFFSET_MAX, OFFSET_MAX, owner, &name("y"))?,
            rotation: within(
                spec.rotation,
                -ROTATION_MAX,
                ROTATION_MAX,
                owner,
                &name("rotation"),
            )?,
            ease: spec.ease,
        });
    }
    Ok(out)
}

pub(super) fn grade(spec: GradeSpec, owner: &str) -> anyhow::Result<Grade> {
    let grade = Grade {
        exposure: within(
            spec.exposure,
            -EXPOSURE_MAX,
            EXPOSURE_MAX,
            owner,
            "grade.exposure",
        )?,
        brightness: within(spec.brightness, -1.0, 1.0, owner, "grade.brightness")?,
        contrast: within(spec.contrast, 0.0, LEVEL_MAX, owner, "grade.contrast")?,
        saturation: within(spec.saturation, 0.0, LEVEL_MAX, owner, "grade.saturation")?,
        mode: spec.mode,
        domain: spec.domain,
    };
    if grade.mode == GradeMode::Ffmpeg709 && grade.saturation > FFMPEG_SATURATION_MAX {
        return Err(invalid(format!(
            "{owner}: `grade.saturation` must be at most {FFMPEG_SATURATION_MAX} with mode ffmpeg709"
        )));
    }
    if grade.mode == GradeMode::Native && grade.domain != Domain::Srgb {
        return Err(invalid(format!(
            "{owner}: `grade.domain` other than srgb needs mode ffmpeg709"
        )));
    }
    Ok(grade)
}

pub(super) fn background(spec: BackgroundSpec, owner: &str) -> anyhow::Result<Background> {
    Ok(Background {
        fit: spec.fit,
        blur: within(spec.blur, 0.0, BLUR_MAX, owner, "background.blur")?,
    })
}

impl Effects {
    pub(super) fn sample(&self, time: f64) -> Keyframe {
        let still = Keyframe {
            time,
            scale: 1.0,
            x: 0.0,
            y: 0.0,
            rotation: 0.0,
            ease: Ease::Linear,
        };
        let Some(first) = self.keyframes.first() else {
            return still;
        };
        if time <= first.time {
            return *first;
        }
        for pair in self.keyframes.windows(2) {
            let (left, right) = (pair[0], pair[1]);
            if time <= right.time {
                let fraction = ((time - left.time) / (right.time - left.time)).clamp(0.0, 1.0);
                let weight = match left.ease {
                    Ease::Smooth => fraction * fraction * (3.0 - 2.0 * fraction),
                    Ease::Linear => fraction,
                };
                let mix = |a: f64, b: f64| a + (b - a) * weight;
                return Keyframe {
                    time,
                    scale: mix(left.scale, right.scale),
                    x: mix(left.x, right.x),
                    y: mix(left.y, right.y),
                    rotation: mix(left.rotation, right.rotation),
                    ease: Ease::Linear,
                };
            }
        }
        self.keyframes.last().copied().unwrap_or(*first)
    }

    pub(super) fn scaled(&mut self, factor: f64) {
        if let Some(background) = &mut self.background {
            background.blur *= factor;
        }
    }
}

impl Grade {
    pub(super) fn native(&self) -> Option<NativeGrade> {
        let gain = 2f32.powf(self.exposure as f32);
        let controls = self.mode == GradeMode::Native
            && (self.brightness != 0.0 || self.contrast != 1.0 || self.saturation != 1.0);
        (gain != 1.0 || controls).then(|| NativeGrade {
            gain,
            controls: controls.then_some((
                self.brightness as f32,
                self.contrast as f32,
                self.saturation as f32,
            )),
        })
    }

    pub(super) fn coefficients(&self) -> [f32; 4] {
        let contrast = f64::from(self.contrast as f32);
        let brightness = f64::from(self.brightness as f32);
        let saturation = f64::from(self.saturation as f32);
        let luma_scale = (contrast * 4096.0) as i64;
        let chroma_scale = (saturation * 4096.0) as i64;
        let luma_offset = if contrast == 1.0 && brightness == 0.0 {
            0
        } else {
            (100.0 * brightness + 100.0) as i64 * 511 / 200 - 128 - luma_scale / 32
        };
        let chroma_offset = if saturation == 1.0 {
            0
        } else {
            127 - chroma_scale / 32
        };
        [luma_scale, luma_offset, chroma_scale, chroma_offset].map(|value| value as f32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct NativeGrade {
    gain: f32,
    controls: Option<(f32, f32, f32)>,
}

impl NativeGrade {
    pub(super) fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let mut rgb = rgb.map(|value| value * self.gain);
        if let Some((brightness, contrast, saturation)) = self.controls {
            let luma = rgb[0] * LUMA[0] + rgb[1] * LUMA[1] + rgb[2] * LUMA[2];
            rgb = rgb.map(|value| {
                let saturated = luma + (value - luma) * saturation;
                (saturated - 0.5) * contrast + 0.5 + brightness
            });
        }
        rgb
    }
}

pub(super) fn eq709(
    rgb: [f32; 3],
    [luma_scale, luma_offset, chroma_scale, chroma_offset]: [f32; 4],
) -> [f32; 3] {
    let [r, g, b] = rgb.map(|value| (value.clamp(0.0, 1.0) * 255.0 + 0.5).floor());
    let y = ((r * 5983.0 + g * 20127.0 + b * 2032.0 + 540_928.5) / 32768.0).floor();
    let u = ((r * -3298.0 + g * -11094.0 + b * 14392.0 + 4_210_944.5) / 32768.0).floor();
    let v = ((r * 14392.0 + g * -13073.0 + b * -1320.0 + 4_210_944.5) / 32768.0).floor();
    let y = ((y * luma_scale / 4096.0).floor() + luma_offset).clamp(0.0, 255.0);
    let u = ((u * chroma_scale / 4096.0).floor() + chroma_offset).clamp(0.0, 255.0);
    let v = ((v * chroma_scale / 4096.0).floor() + chroma_offset).clamp(0.0, 255.0);
    let luma = (y - 16.0) * 9539.0 + 4096.0;
    let fixed = [
        luma + (v - 128.0) * 14686.0,
        luma - (u - 128.0) * 1747.0 - (v - 128.0) * 4366.0,
        luma + (u - 128.0) * 17305.0,
    ];
    fixed.map(|value| {
        if value >= 4_194_304.0 {
            0.0
        } else {
            (value / 8192.0).floor().clamp(0.0, 255.0) / 255.0
        }
    })
}

pub(super) fn apply_eq709(canvas: &mut LinearCanvas, grade: &Grade) {
    let coefficients = grade.coefficients();
    let domain = grade.domain;
    let height = canvas.height;
    canvas.rows(0..height, |_, row| {
        for pixel in row.iter_mut() {
            let alpha = pixel[3];
            if alpha <= 0.0 {
                continue;
            }
            let straight = [pixel[0], pixel[1], pixel[2]].map(|value| value / alpha);
            let encoded = straight.map(|value| match domain {
                Domain::Srgb => linear_to_srgb(value),
                Domain::Bt709 | Domain::Bt709ToSrgb => linear_to_video_gamma(value),
            });
            let graded = eq709(encoded, coefficients).map(|value| match domain {
                Domain::Bt709 => video_gamma_to_linear(value),
                Domain::Srgb | Domain::Bt709ToSrgb => srgb_to_linear(value),
            });
            for (channel, value) in graded.into_iter().enumerate() {
                pixel[channel] = value * alpha;
            }
        }
    });
}

pub(super) fn to_display_p3(canvas: &mut LinearCanvas) {
    let height = canvas.height;
    canvas.rows(0..height, |_, row| {
        for pixel in row.iter_mut() {
            let rgb = [pixel[0], pixel[1], pixel[2]];
            for (channel, weights) in TO_DISPLAY_P3.iter().enumerate() {
                pixel[channel] = weights[0] * rgb[0] + weights[1] * rgb[1] + weights[2] * rgb[2];
            }
        }
    });
    canvas.output = Output::DisplayP3;
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    pub rect: Rect,
    pub fit: Scaling,
    pub time: f64,
    pub opacity: f32,
}

fn base_scale(fit: Scaling, source: (f64, f64), target: (f64, f64)) -> (f64, f64) {
    let (x, y) = (target.0 / source.0, target.1 / source.1);
    match fit {
        Scaling::Fit => (x.min(y), x.min(y)),
        Scaling::Fill => (x.max(y), x.max(y)),
        Scaling::Stretch => (x, y),
    }
}

fn placing(
    source: (f64, f64),
    scale: (f64, f64),
    rotation: f64,
    (anchor, centre): ((f64, f64), (f64, f64)),
) -> Affine {
    let (sin, cos) = rotation.to_radians().sin_cos();
    let a = cos * scale.0;
    let b = -sin * scale.0;
    let c = sin * scale.1;
    let d = cos * scale.1;
    let (anchor_x, anchor_y) = (source.0 * anchor.0, source.1 * anchor.1);
    Affine {
        a: a as f32,
        b: b as f32,
        c: c as f32,
        d: d as f32,
        tx: (centre.0 - a * anchor_x - c * anchor_y) as f32,
        ty: (centre.1 - b * anchor_x - d * anchor_y) as f32,
    }
}

fn then(first: Affine, second: Affine) -> Affine {
    Affine {
        a: second.a * first.a + second.c * first.b,
        b: second.b * first.a + second.d * first.b,
        c: second.a * first.c + second.c * first.d,
        d: second.b * first.c + second.d * first.d,
        tx: second.a * first.tx + second.c * first.ty + second.tx,
        ty: second.b * first.tx + second.d * first.ty + second.ty,
    }
}

fn cropped((width, height): (f64, f64), crop: Option<Crop>) -> (f64, f64, f64, f64) {
    crop.map_or((0.0, 0.0, width, height), |crop| {
        (
            crop.x * width,
            crop.y * height,
            crop.width * width,
            crop.height * height,
        )
    })
}

#[cfg(test)]
pub(super) fn clip_placement(
    picture: &impl Planes,
    effects: &Effects,
    place: Place,
    canvas: (usize, usize),
) -> (Affine, (f64, f64, f64, f64)) {
    let (width, height) = picture.size();
    let size = (width as f64, height as f64);
    zoomed_placement(size, effects, place, canvas, State::IDENTITY)
}

pub(super) fn zoomed_placement(
    size: (f64, f64),
    effects: &Effects,
    place: Place,
    canvas: (usize, usize),
    zoom: State,
) -> (Affine, (f64, f64, f64, f64)) {
    let source = cropped(size, effects.crop);
    let rect = place.rect;
    let target = (f64::from(rect.width), f64::from(rect.height));
    let shrink = effects.frame.map_or(1.0, |frame| frame.shrink());
    let fitted = base_scale(place.fit, (source.2, source.3), target);
    let base = (fitted.0 * shrink, fitted.1 * shrink);
    let key = effects.sample(place.time);
    let centre = (
        rect.x as f64 + target.0 / 2.0 + key.x * canvas.0 as f64,
        rect.y as f64 + target.1 / 2.0 + key.y * canvas.1 as f64,
    );
    let forward = placing(
        (source.2, source.3),
        (
            base.0 * key.scale * zoom.scale,
            base.1 * key.scale * zoom.scale,
        ),
        key.rotation,
        ((zoom.x, zoom.y), centre),
    );
    (forward, source)
}

pub(super) fn scale(
    effects: &Effects,
    place: Place,
    (width, height): (usize, usize),
    canvas: (usize, usize),
) -> f64 {
    let size = (width as f64, height as f64);
    zoomed_placement(size, effects, place, canvas, State::IDENTITY)
        .0
        .scale()
}

pub(super) fn reach(
    effects: &Effects,
    place: Place,
    (width, height): (usize, usize),
    canvas: (usize, usize),
    zoom: State,
) -> Option<Region> {
    if effects.background.is_some()
        || effects.frame.is_some()
        || effects.grade.mode == GradeMode::Ffmpeg709
    {
        return Some(Region::whole(canvas.0, canvas.1));
    }
    let size = (width as f64, height as f64);
    let (forward, source) = zoomed_placement(size, effects, place, canvas, zoom);
    let edge = reduced_step(forward.scale());
    Region::drawn(forward, (source.2 as f32, source.3 as f32), edge, canvas)
}

pub(super) fn hidden(
    effects: &Effects,
    place: Place,
    (width, height): (usize, usize),
    canvas: (usize, usize),
    zoom: State,
) -> Option<Region> {
    if place.opacity < 1.0 || effects.background.is_some() || effects.frame.is_some() {
        return None;
    }
    let size = (width as f64, height as f64);
    let (forward, source) = zoomed_placement(size, effects, place, canvas, zoom);
    let edge = reduced_step(forward.scale());
    Region::hidden(forward, (source.2 as f32, source.3 as f32), edge, canvas)
}

pub(super) fn paint_clip(
    canvas: &mut LinearCanvas,
    (picture, reductions): (&impl Planes, &Reductions),
    effects: &Effects,
    place: Place,
    view: Option<Affine>,
    zoom: State,
) -> Result<()> {
    let size = (canvas.width, canvas.height);
    if let Some(background) = effects.background {
        paint_background(canvas, (picture, reductions), effects, background, view)?;
    }
    let (width, height) = picture.size();
    let picture_size = (width as f64, height as f64);
    let (forward, source) = zoomed_placement(picture_size, effects, place, size, zoom);
    let grade = effects.grade.native();
    let graded = |rgb: [f32; 3]| grade.map_or(rgb, |grade| grade.apply(rgb));
    if let Some(to_source) = forward.inverse() {
        let to_source = view.map_or(to_source, |view| then(view, to_source));
        let reduced = reductions.drawn_at(forward.scale(), canvas, picture);
        let mapped = canvas
            .mapped(picture, to_source, source, place.opacity, &graded)
            .with_reduced(reduced);
        if let Some(frame) = effects.frame {
            let size = (source.2, source.3);
            backdrop_layer::paint_framed(canvas, &mapped, forward, size, frame, view)?;
        } else {
            canvas.paint_mapped(&mapped);
        }
    }
    if effects.grade.mode == GradeMode::Ffmpeg709 {
        apply_eq709(canvas, &effects.grade);
    }
    Ok(())
}

fn paint_background(
    canvas: &mut LinearCanvas,
    (picture, reductions): (&impl Planes, &Reductions),
    effects: &Effects,
    background: Background,
    view: Option<Affine>,
) -> Result<()> {
    let (width, height) = (canvas.width, canvas.height);
    let (source_width, source_height) = picture.size();
    let source = (source_width as f64, source_height as f64);
    let fit = match background.fit {
        Framing::Fit => Scaling::Fit,
        Framing::Fill => Scaling::Fill,
    };
    let base = base_scale(fit, source, (width as f64, height as f64));
    let centre = (width as f64 / 2.0, height as f64 / 2.0);
    let forward = placing(source, base, 0.0, ((0.5, 0.5), centre));
    let Some(to_source) = forward.inverse() else {
        return Ok(());
    };
    let to_source = view.map_or(to_source, |view| then(view, to_source));
    let grade = effects.grade.native();
    let reduced = reductions.drawn_at(forward.scale(), canvas, picture);
    let graded = |rgb: [f32; 3]| grade.map_or(rgb, |grade| grade.apply(rgb));
    if background.blur <= 0.0 {
        let whole = (0.0, 0.0, source.0, source.1);
        let mapped = canvas
            .mapped(picture, to_source, whole, 1.0, &graded)
            .with_reduced(reduced);
        canvas.paint_mapped(&mapped);
        return Ok(());
    }
    let corners = [
        (0.0, 0.0),
        (source.0, 0.0),
        (0.0, source.1),
        (source.0, source.1),
    ]
    .map(|(x, y)| forward.apply(x as f32, y as f32));
    let span = |pick: fn(&(f32, f32)) -> f32, limit: usize| {
        let low = corners.iter().map(pick).fold(f32::INFINITY, f32::min);
        let high = corners.iter().map(pick).fold(f32::NEG_INFINITY, f32::max);
        let low = (low.floor().max(0.0) as usize).min(limit);
        let high = (high.ceil().max(0.0) as usize).min(limit);
        (low, high)
    };
    let (left, right) = span(|point| point.0, width);
    let (top, bottom) = span(|point| point.1, height);
    if right <= left || bottom <= top {
        return Ok(());
    }
    let shift = Affine {
        tx: left as f32,
        ty: top as f32,
        ..Affine::IDENTITY
    };
    let mut layer = LinearCanvas::blank(right - left, bottom - top, Output::Rec709);
    layer.sample_mapped(picture, reduced, then(shift, to_source), &|rgb| {
        graded(rgb).map(|value| linear_to_srgb(value.clamp(0.0, 1.0)))
    });
    blur(&mut layer, background.blur)?;
    canvas.rows(top..bottom, |y, row| {
        for (x, pixel) in row[left..right].iter_mut().enumerate() {
            let blurred = layer.pixel(x, y - top);
            *pixel = [
                srgb_to_linear(blurred[0]),
                srgb_to_linear(blurred[1]),
                srgb_to_linear(blurred[2]),
                1.0,
            ];
        }
    });
    Ok(())
}

#[cfg(test)]
#[path = "clip_effects_tests.rs"]
mod tests;
