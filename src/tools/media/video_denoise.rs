use std::sync::Arc;

use anyhow::Result;
use serde_json::json;

use super::common::invalid;
use super::frames::VIDEO;
use super::h264::{Clip, Frames};
use super::reencode::{
    AUDIO, Geometry, HDR_CODEC, OUT, QUALITY, SPEED, container, qp_of, reencode,
};
use super::wide_ops::{Component, Planar, Planes};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, float};
use crate::{aliases, examples, params};

pub(super) const PRIME_FRAMES: usize = 12;
const FRACTION: u32 = 6;
const ONE: i32 = 1 << FRACTION;
const STEP: u32 = 2;
const REACH: i32 = (255 << FRACTION) >> STEP;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-denoise",
            Category::Media,
            "Clean up grain and sensor noise in a video with a spatial and temporal denoiser that keeps edges, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source",
            params![
                VIDEO,
                float("luma_spatial", "Spatial smoothing of brightness; 4 is moderate, 8 is strong", 0.0, 100.0).default("4"),
                float("chroma_spatial", "Spatial smoothing of color; defaults to three quarters of `luma_spatial`", 0.0, 100.0).optional(),
                float("luma_temporal", "Smoothing of brightness across frames; defaults to 1.5 times `luma_spatial`", 0.0, 100.0).optional(),
                float("chroma_temporal", "Smoothing of color across frames; defaults to `luma_temporal` scaled like the color", 0.0, 100.0).optional(),
                HDR_CODEC,
                QUALITY,
                SPEED,
                AUDIO,
                OUT,
            ],
            video_denoise,
        )
        .examples(examples![
            example("Moderate cleanup", r##"{"input":"{h264}","output":"{out}/clean.mp4"}"##).expect("luma_spatial: 4"),
            example("Strong cleanup for low light", r##"{"input":"{h264}","luma_spatial":8,"chroma_spatial":6,"luma_temporal":12,"chroma_temporal":9,"output":"{out}/clean-strong.mp4"}"##).expect("luma_temporal: 12"),
        ])
        .writes()
        .aliases(aliases![
            alias("reduce-video-noise", "Remove grain from low-light video"),
            alias("denoise-video", "Denoise a video"),
            alias("remove-video-grain", "Smooth out film grain and sensor noise"),
        ]),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Strength {
    pub luma_spatial: f64,
    pub chroma_spatial: f64,
    pub luma_temporal: f64,
    pub chroma_temporal: f64,
}

impl Strength {
    pub fn derive(
        luma_spatial: f64,
        chroma_spatial: Option<f64>,
        luma_temporal: Option<f64>,
        chroma_temporal: Option<f64>,
    ) -> Self {
        let chroma_spatial = chroma_spatial.unwrap_or(luma_spatial * 0.75);
        let luma_temporal = luma_temporal.unwrap_or(luma_spatial * 1.5);
        let derived_temporal = if luma_spatial > 0.0 {
            luma_temporal * chroma_spatial / luma_spatial
        } else {
            0.0
        };
        let chroma_temporal = chroma_temporal.unwrap_or(derived_temporal);
        Self {
            luma_spatial,
            chroma_spatial,
            luma_temporal,
            chroma_temporal,
        }
    }
}

pub(super) struct Tables {
    luma_spatial: Vec<i32>,
    chroma_spatial: Vec<i32>,
    luma_temporal: Vec<i32>,
    chroma_temporal: Vec<i32>,
}

impl Tables {
    pub fn new(strength: Strength) -> Arc<Self> {
        Arc::new(Self {
            luma_spatial: table(strength.luma_spatial),
            chroma_spatial: table(strength.chroma_spatial),
            luma_temporal: table(strength.luma_temporal),
            chroma_temporal: table(strength.chroma_temporal),
        })
    }
}

fn table(strength: f64) -> Vec<i32> {
    let size = (2 * REACH + 1) as usize;
    if strength <= 0.0 {
        return vec![0; size];
    }
    (0..size)
        .map(|slot| {
            let step = (slot as i32 - REACH) << STEP;
            let ratio = f64::from(step) / f64::from(ONE) / strength;
            let weight = 1.0 / (1.0 + 3.0 * ratio * ratio);
            (weight * f64::from(step)).round() as i32
        })
        .collect()
}

#[inline]
fn lowpass(previous: i32, current: i32, table: &[i32]) -> i32 {
    let slot = ((previous - current) >> STEP) + REACH;
    current + table[slot.clamp(0, 2 * REACH) as usize]
}

#[derive(Default)]
struct Plane {
    line: Vec<i32>,
    frame: Vec<i32>,
}

impl Plane {
    fn filter<T: Component>(
        &mut self,
        pixels: &mut [T],
        (width, height): (usize, usize),
        (spatial, temporal): (&[i32], &[i32]),
        shift: u32,
    ) {
        if width == 0 || height == 0 || pixels.len() < width * height {
            return;
        }
        let limit = (256 << shift) - 1;
        let first = self.frame.len() != width * height;
        if first {
            self.frame.clear();
            self.frame.resize(width * height, 0);
        }
        self.line.resize(width, 0);
        for row in 0..height {
            let start = row * width;
            let pixels = &mut pixels[start..start + width];
            let history = &mut self.frame[start..start + width];
            let mut left = (pixels[0].value() << FRACTION >> shift) as i32;
            for column in 0..width {
                let current = (pixels[column].value() << FRACTION >> shift) as i32;
                left = lowpass(left, current, spatial);
                let vertical = if row == 0 {
                    left
                } else {
                    lowpass(self.line[column], left, spatial)
                };
                self.line[column] = vertical;
                let output = if first {
                    vertical
                } else {
                    lowpass(history[column], vertical, temporal)
                };
                history[column] = output;
                pixels[column] =
                    T::narrow((((output << shift) + ONE / 2) >> FRACTION).clamp(0, limit) as u32);
            }
        }
    }
}

pub(super) struct Denoiser {
    tables: Arc<Tables>,
    y: Plane,
    u: Plane,
    v: Plane,
}

impl Denoiser {
    pub fn new(tables: Arc<Tables>) -> Self {
        Self {
            tables,
            y: Plane::default(),
            u: Plane::default(),
            v: Plane::default(),
        }
    }

    pub fn apply<P: Planes>(&mut self, mut picture: P) -> P {
        let tables = &self.tables;
        let luma = (&tables.luma_spatial[..], &tables.luma_temporal[..]);
        let chroma = (&tables.chroma_spatial[..], &tables.chroma_temporal[..]);
        let shift = picture.shift();
        let [(y, luma_size), (u, chroma_size), (v, _)] = picture.planes_mut();
        self.y.filter(y, luma_size, luma, shift);
        self.u.filter(u, chroma_size, chroma, shift);
        self.v.filter(v, chroma_size, chroma, shift);
        picture
    }
}

pub(super) fn prime<P: Planar>(
    denoiser: &mut Denoiser,
    lead: usize,
    frames: &mut Frames<'_, P>,
    shape: &dyn Fn(P) -> Result<P>,
) -> Result<()> {
    for _ in 0..lead {
        match frames.next()? {
            Some((_, picture)) => drop(shape(picture)?.denoised(denoiser)),
            None => break,
        }
    }
    Ok(())
}

fn video_denoise(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let strength = Strength::derive(
        args.f64("luma_spatial")?,
        args.opt_f64("chroma_spatial"),
        args.opt_f64("luma_temporal"),
        args.opt_f64("chroma_temporal"),
    );
    if strength == Strength::derive(0.0, Some(0.0), Some(0.0), Some(0.0)) {
        return Err(invalid("these settings leave the picture unchanged"));
    }
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: None,
        tone: None,
        captions: None,
        denoise: Some(Tables::new(strength)),
        width: clip.width,
        height: clip.height,
        overlay: None,
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    let (path, mut extra) = reencode(args, &clip, &geometry, "denoised", (qp, 0), &format)?;
    if let Some(map) = extra.as_object_mut() {
        drop(map.insert("luma_spatial".to_owned(), json!(strength.luma_spatial)));
        drop(map.insert("chroma_spatial".to_owned(), json!(strength.chroma_spatial)));
        drop(map.insert("luma_temporal".to_owned(), json!(strength.luma_temporal)));
        drop(map.insert(
            "chroma_temporal".to_owned(),
            json!(strength.chroma_temporal),
        ));
    }
    Ok(Output::written(&[path], extra))
}

#[cfg(test)]
#[path = "video_denoise_tests.rs"]
mod tests;
