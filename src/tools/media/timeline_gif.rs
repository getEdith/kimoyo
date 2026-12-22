use std::fs;

use anyhow::{Context, Result};
use fast_image_resize::Resizer;
use image::RgbImage;
use serde_json::json;

use super::common::{check_output_ext, seconds};
use super::timeline::{ColorSpace, Media, Timeline, check_inputs, render_images, resample, sha256};
use crate::output::{self, Output};
use crate::spec::Args;

pub(super) struct Gif {
    pub fps: u32,
    pub size: (u32, u32),
    pub looping: bool,
    pub color: ColorSpace,
}

impl Gif {
    pub(super) fn delay(&self) -> f64 {
        1.0 / f64::from(self.fps)
    }

    pub(super) fn loop_count(&self) -> u32 {
        u32::from(!self.looping)
    }
}

pub(super) fn picks(length: u64, (num, den): (u32, u32), fps: u32) -> Vec<u64> {
    let (num, den, fps) = (u64::from(num), u64::from(den), u64::from(fps));
    let count = (length * den * fps).div_ceil(num).max(1);
    (0..count)
        .map(|index| (index * num / (fps * den)).min(length.saturating_sub(1)))
        .collect()
}

pub(super) fn scaled_size((width, height): (usize, usize), max_width: u32) -> (u32, u32) {
    let (width, height) = (width as u32, height as u32);
    if max_width == 0 || width <= max_width {
        return (width, height);
    }
    let shorter = (f64::from(height) * f64::from(max_width) / f64::from(width)).round();
    (max_width, (shorter as u32).max(1))
}

pub(super) fn shrink(
    image: RgbImage,
    (width, height): (u32, u32),
    resizer: &mut Resizer,
) -> Result<RgbImage> {
    if image.dimensions() == (width, height) {
        return Ok(image);
    }
    let size = (image.width() as usize, image.height() as usize);
    let target = (width as usize, height as usize);
    let mut scaled = RgbImage::new(width, height);
    for channel in 0..3 {
        let plane: Vec<u8> = image.pixels().map(|pixel| pixel.0[channel]).collect();
        let plane = resample(&plane, size, target, resizer)?;
        for (pixel, value) in scaled.pixels_mut().zip(plane) {
            pixel.0[channel] = value;
        }
    }
    Ok(scaled)
}

pub(super) fn render_gif(args: &Args, timeline: &Timeline) -> Result<Output> {
    check_output_ext(args, &["gif"])?;
    let path = output::target(args, None, "timeline", "", "gif");
    check_inputs(timeline, &path)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let gif = Gif {
        fps: args.uint("gif_fps")?,
        size: scaled_size((timeline.width, timeline.height), args.uint("max_width")?),
        looping: !args.bool("play_once"),
        color: timeline.color,
    };
    let picks = picks(timeline.length, timeline.rate, gif.fps);
    let mut frames = picks.clone();
    frames.dedup();
    let media = Media::open(timeline, Some(&frames))?;
    let mut writer = super::gif_writer::Writer::create(&path, &gif, picks.len())?;
    let mut resizer = Resizer::new();
    let mut next = 0;
    render_images(timeline, &media, &frames, &mut |frame, image| {
        let image = shrink(image, gif.size, &mut resizer)?;
        while picks.get(next) == Some(&frame) {
            writer.add(&image)?;
            next += 1;
        }
        Ok(())
    })?;
    writer.finish()?;
    let digest = sha256(&path)?;
    Ok(Output::written(
        &[path],
        json!({
            "mode": "gif",
            "width": gif.size.0,
            "height": gif.size.1,
            "frames": picks.len(),
            "gif_fps": gif.fps,
            "delay": gif.delay(),
            "loop_count": gif.loop_count(),
            "duration": seconds(picks.len() as f64 * gif.delay()),
            "sha256": digest,
        }),
    ))
}

#[cfg(test)]
#[path = "timeline_gif_tests.rs"]
mod tests;
