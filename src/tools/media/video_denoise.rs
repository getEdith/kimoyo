use std::sync::Arc;

use anyhow::Result;
use serde_json::json;

use super::common::invalid;
use super::frames::VIDEO;
use super::h264::{Clip, Frames, Picture};
use super::reencode::{AUDIO, Geometry, OUT, QUALITY, SPEED, container, qp_of, reencode};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, float};
use crate::{aliases, examples, params};

pub(super) const PRIME_FRAMES: usize = 8;
const SHIFT: i32 = 4;
const SPAN: i32 = 256 << (8 - SHIFT);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-denoise",
            Category::Media,
            "Clean up grain and sensor noise in a video with a spatial and temporal denoiser that keeps edges, and re-encode it as H.264",
            params![
                VIDEO,
                float("luma_spatial", "Spatial smoothing of brightness; 4 is moderate, 8 is strong", 0.0, 100.0).default("4"),
                float("chroma_spatial", "Spatial smoothing of color; defaults to three quarters of `luma_spatial`", 0.0, 100.0).optional(),
                float("luma_temporal", "Smoothing of brightness across frames; defaults to 1.5 times `luma_spatial`", 0.0, 100.0).optional(),
                float("chroma_temporal", "Smoothing of color across frames; defaults to `luma_temporal` scaled like the color", 0.0, 100.0).optional(),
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
        let chroma_temporal = chroma_temporal.unwrap_or_else(|| {
            if luma_spatial > 0.0 {
                luma_temporal * chroma_spatial / luma_spatial
            } else {
                0.0
            }
        });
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
    let size = (2 * SPAN + 1) as usize;
    if strength <= 0.0 {
        return vec![0; size];
    }
    let distance = strength.min(252.0) / 255.0;
    let gamma = 0.25f64.ln() / (1.0 - distance - 0.00001).ln();
    (0..size)
        .map(|index| {
            let difference = f64::from((index as i32 - SPAN) << SHIFT) / 256.0;
            let similarity = (1.0 - difference.abs() / 255.0).max(0.0);
            (similarity.powf(gamma) * difference * 256.0).round() as i32
        })
        .collect()
}

#[inline]
fn lowpass(previous: i32, current: i32, table: &[i32]) -> i32 {
    let index = ((previous - current) >> SHIFT) + SPAN;
    current + table[index.clamp(0, 2 * SPAN) as usize]
}

#[derive(Default)]
struct Plane {
    line: Vec<i32>,
    frame: Vec<i32>,
}

impl Plane {
    fn filter(
        &mut self,
        pixels: &mut [u8],
        (width, height): (usize, usize),
        spatial: &[i32],
        temporal: &[i32],
    ) {
        if width == 0 || height == 0 || pixels.len() < width * height {
            return;
        }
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
            let mut left = i32::from(pixels[0]) << 8;
            for column in 0..width {
                let current = i32::from(pixels[column]) << 8;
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
                pixels[column] = ((output + 128) >> 8).clamp(0, 255) as u8;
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

    pub fn apply(&mut self, mut picture: Picture) -> Picture {
        let luma = (picture.width, picture.height);
        let chroma = picture.chroma();
        let tables = &self.tables;
        self.y.filter(
            &mut picture.y,
            luma,
            &tables.luma_spatial,
            &tables.luma_temporal,
        );
        self.u.filter(
            &mut picture.u,
            chroma,
            &tables.chroma_spatial,
            &tables.chroma_temporal,
        );
        self.v.filter(
            &mut picture.v,
            chroma,
            &tables.chroma_spatial,
            &tables.chroma_temporal,
        );
        picture
    }
}

pub(super) fn prime(
    denoiser: &mut Denoiser,
    lead: usize,
    frames: &mut Frames<'_>,
    shape: &dyn Fn(Picture) -> Result<Picture>,
) -> Result<()> {
    for _ in 0..lead {
        match frames.next()? {
            Some((_, picture)) => drop(denoiser.apply(shape(picture)?)),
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
