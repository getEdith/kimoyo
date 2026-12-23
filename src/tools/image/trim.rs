use std::path::{Path, PathBuf};

use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, RgbaImage};
use serde_json::json;

use super::animation::{self, Animation};
use super::common::{
    Format, copy_unchanged, detect, inputs_of, load, parallel, pick_format, save_as, summary,
};
use crate::output::{self, Output};
use crate::spec::Args;

const SAMPLE: u32 = 1200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Bounds {
    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    fn is_full(self) -> bool {
        self.x <= 0.0 && self.y <= 0.0 && self.width >= 1.0 && self.height >= 1.0
    }

    fn pixels(self, width: u32, height: u32) -> (u32, u32, u32, u32) {
        let start = |value: f64, size: u32| {
            ((value * f64::from(size) + 1e-6).floor().max(0.0) as u32).min(size - 1)
        };
        let end = |value: f64, size: u32, from: u32| {
            ((value * f64::from(size) - 1e-6).ceil().max(0.0) as u32).clamp(from + 1, size)
        };
        let x0 = start(self.x, width);
        let y0 = start(self.y, height);
        let x1 = end(self.x + self.width, width, x0);
        let y1 = end(self.y + self.height, height, y0);
        (x0, y0, x1 - x0, y1 - y0)
    }
}

pub fn content_bounds(image: &RgbaImage, tolerance: f64) -> Option<Bounds> {
    let (full_w, full_h) = image.dimensions();
    if full_w == 0 || full_h == 0 {
        return None;
    }
    let longest = full_w.max(full_h);
    let sample = if longest > SAMPLE {
        let scale = f64::from(SAMPLE) / f64::from(longest);
        let w = ((f64::from(full_w) * scale).round() as u32).max(1);
        let h = ((f64::from(full_h) * scale).round() as u32).max(1);
        imageops::resize(image, w, h, FilterType::Triangle)
    } else {
        image.clone()
    };
    let (w, h) = sample.dimensions();
    let reference = sample.get_pixel(0, 0).0;
    let limit = (tolerance * 255.0) as i32;
    let mut found: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in sample.enumerate_pixels() {
        let differs = pixel
            .0
            .iter()
            .zip(reference)
            .any(|(value, base)| (i32::from(*value) - i32::from(base)).abs() > limit);
        if differs {
            found = Some(match found {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    let (min_x, min_y, max_x, max_y) = found?;
    Some(Bounds {
        x: f64::from(min_x) / f64::from(w),
        y: f64::from(min_y) / f64::from(h),
        width: f64::from(max_x - min_x + 1) / f64::from(w),
        height: f64::from(max_y - min_y + 1) / f64::from(h),
    })
}

pub fn frames_bounds<'a>(
    frames: impl IntoIterator<Item = &'a RgbaImage>,
    tolerance: f64,
) -> Option<Bounds> {
    frames
        .into_iter()
        .filter_map(|frame| content_bounds(frame, tolerance))
        .reduce(Bounds::union)
        .filter(|bounds| !bounds.is_full())
}

fn crop(image: &RgbaImage, bounds: Bounds) -> RgbaImage {
    let (x, y, w, h) = bounds.pixels(image.width(), image.height());
    imageops::crop_imm(image, x, y, w, h).to_image()
}

struct Trimmed {
    width: u32,
    height: u32,
    format: Format,
    frames: usize,
    changed: bool,
    warning: Option<String>,
}

fn trim_one(
    args: &Args,
    input: &Path,
    target: &Path,
    detected: Format,
    format: Format,
    tolerance: f64,
) -> Result<Trimmed> {
    if animation::animates(format) {
        if let Some(source) = animation::read(input, detected)? {
            let count = source.frames.len();
            let Some(bounds) =
                frames_bounds(source.frames.iter().map(|(image, _)| image), tolerance)
            else {
                let (width, height) = source
                    .frames
                    .first()
                    .map(|(image, _)| image.dimensions())
                    .unwrap_or_default();
                copy_unchanged(input, target, detected, format)?;
                return Ok(Trimmed {
                    width,
                    height,
                    format,
                    frames: count,
                    changed: false,
                    warning: None,
                });
            };
            let frames: Vec<_> = source
                .frames
                .iter()
                .map(|(image, delay)| (crop(image, bounds), *delay))
                .collect();
            let (width, height) = frames
                .first()
                .map(|(image, _)| image.dimensions())
                .unwrap_or_default();
            let bytes = animation::encode(
                Animation {
                    frames,
                    repeat: source.repeat,
                },
                format,
            )?;
            output::write(target, &bytes)?;
            return Ok(Trimmed {
                width,
                height,
                format,
                frames: count,
                changed: true,
                warning: None,
            });
        }
    }
    let warning = animation::first_frame_warning(input, detected, format)?;
    let image = load(input)?.to_rgba8();
    let bounds = frames_bounds([&image], tolerance);
    let result = match bounds {
        Some(bounds) => crop(&image, bounds),
        None => image,
    };
    let (width, height) = result.dimensions();
    if bounds.is_none() && warning.is_none() {
        copy_unchanged(input, target, detected, format)?;
    } else {
        save_as(
            args,
            &DynamicImage::ImageRgba8(result),
            (input, detected),
            target,
            format,
        )?;
    }
    Ok(Trimmed {
        width,
        height,
        format,
        frames: 1,
        changed: bounds.is_some(),
        warning,
    })
}

pub fn trim_borders(args: &Args, tolerance: f64) -> Result<Output> {
    let inputs = inputs_of(args);
    let single = inputs.len() == 1;
    let mut detected = Vec::with_capacity(inputs.len());
    let mut formats = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let found = detect(input)?;
        formats.push(if single {
            pick_format(args, found, false)?
        } else {
            found.output_for(false)
        });
        detected.push(found);
    }
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    let targets = output::targets(args, &inputs, "cropped", &ext_of)?;
    let jobs: Vec<(&PathBuf, &PathBuf, Format, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(detected.iter().copied().zip(formats.iter().copied()))
        .map(|((input, target), (found, format))| (input, target, found, format))
        .collect();
    let results = parallel(&jobs, |(input, target, found, format)| {
        trim_one(args, input, target, *found, *format, tolerance)
    })?;
    let sizes: Vec<(u32, u32, Format)> = results
        .iter()
        .map(|result| (result.width, result.height, result.format))
        .collect();
    let mut extra = summary(&sizes);
    if let Some(object) = extra.as_object_mut() {
        let trimmed: Vec<bool> = results.iter().map(|result| result.changed).collect();
        drop(object.insert(
            "trimmed".to_owned(),
            match trimmed.as_slice() {
                [single] => json!(single),
                many => json!(many),
            },
        ));
        let frames: Vec<usize> = results.iter().map(|result| result.frames).collect();
        if frames.iter().any(|count| *count > 1) {
            drop(object.insert(
                "frames".to_owned(),
                match frames.as_slice() {
                    [single] => json!(single),
                    many => json!(many),
                },
            ));
        }
    }
    let warnings = results
        .into_iter()
        .filter_map(|result| result.warning)
        .collect();
    animation::attach(&mut extra, warnings);
    Ok(Output::written(&targets, extra))
}
