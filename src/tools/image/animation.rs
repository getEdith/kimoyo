use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result};
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::{
    AnimationDecoder, Delay, DynamicImage, Frame, Frames, ImageDecoder, RgbaImage, imageops,
};
use serde_json::{Value, json};

use super::common::{Format, parallel};
use super::profile::FrameColors;
use crate::progress::Tracker;

pub struct Animation {
    pub frames: Vec<(RgbaImage, Delay)>,
    pub repeat: Repeat,
}

pub const fn animates(format: Format) -> bool {
    matches!(format, Format::Gif | Format::Png)
}

const fn may_animate(format: Format) -> bool {
    matches!(format, Format::Gif | Format::Png | Format::Webp)
}

fn reader(path: &Path) -> Result<BufReader<File>> {
    Ok(BufReader::new(File::open(path).with_context(|| {
        format!("failed to open {}", path.display())
    })?))
}

fn undecodable(path: &Path, error: impl std::fmt::Display) -> anyhow::Error {
    crate::spec::unsupported(format!("cannot decode {}: {error}", path.display()))
}

type Colored = (Frames<'static>, Option<FrameColors>);

fn frames_of(path: &Path, format: Format) -> Result<Option<Colored>> {
    let bad = |error: image::ImageError| undecodable(path, error);
    Ok(match format {
        Format::Gif => Some((
            GifDecoder::new(reader(path)?).map_err(bad)?.into_frames(),
            None,
        )),
        Format::Webp => {
            let mut decoder = WebPDecoder::new(reader(path)?).map_err(bad)?;
            let icc = decoder.icc_profile().ok().flatten();
            decoder
                .has_animation()
                .then(|| (decoder.into_frames(), FrameColors::new(icc)))
        }
        Format::Png => {
            let mut decoder = PngDecoder::new(reader(path)?).map_err(bad)?;
            let icc = decoder.icc_profile().ok().flatten();
            if decoder.is_apng().map_err(bad)? {
                Some((
                    decoder.apng().map_err(bad)?.into_frames(),
                    FrameColors::new(icc),
                ))
            } else {
                None
            }
        }
        _ => None,
    })
}

fn gif_repeat(path: &Path) -> Repeat {
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    let Ok(mut decoder) = File::open(path)
        .map_err(|_| ())
        .and_then(|file| options.read_info(BufReader::new(file)).map_err(|_| ()))
    else {
        return Repeat::Infinite;
    };
    if decoder.next_frame_info().is_err() {
        return Repeat::Infinite;
    }
    match decoder.repeat() {
        gif::Repeat::Infinite => Repeat::Infinite,
        gif::Repeat::Finite(count) => Repeat::Finite(count),
    }
}

fn gif_frame_count(path: &Path) -> Result<usize> {
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    let mut decoder = options
        .read_info(reader(path)?)
        .map_err(|error| undecodable(path, error))?;
    let mut count = 0;
    while decoder
        .read_next_frame()
        .map_err(|error| undecodable(path, error))?
        .is_some()
    {
        count += 1;
    }
    Ok(count)
}

fn png_frame_count(path: &Path) -> Result<usize> {
    let decoder = png::Decoder::new(reader(path)?);
    let reader = decoder
        .read_info()
        .map_err(|error| undecodable(path, error))?;
    Ok(reader
        .info()
        .animation_control()
        .map_or(1, |control| control.num_frames as usize))
}

pub fn frame_count(path: &Path, format: Format) -> Result<usize> {
    match format {
        Format::Gif => gif_frame_count(path),
        Format::Png => png_frame_count(path),
        Format::Webp => match frames_of(path, format)? {
            Some((frames, _)) => Ok(frames.count()),
            None => Ok(1),
        },
        _ => Ok(1),
    }
}

pub fn read(path: &Path, format: Format) -> Result<Option<Animation>> {
    if !may_animate(format) {
        return Ok(None);
    }
    let Some((frames, colors)) = frames_of(path, format)? else {
        return Ok(None);
    };
    let mut decoded = Vec::new();
    let mut total: u64 = 0;
    for (index, frame) in frames.enumerate() {
        let frame = frame.map_err(|error| {
            crate::spec::unsupported(format!(
                "cannot decode frame {} of {}: {error}",
                index + 1,
                path.display()
            ))
        })?;
        let delay = frame.delay();
        let mut buffer = frame.into_buffer();
        if let Some(colors) = &colors {
            colors.convert(&mut buffer);
        }
        total += buffer.as_raw().len() as u64;
        if total > crate::tools::MAX_DECODE_BYTES {
            return Err(crate::spec::unsupported(format!(
                "{} has too many frames to decode: they need more than {} MB",
                path.display(),
                crate::tools::MAX_DECODE_BYTES / 1024 / 1024
            )));
        }
        decoded.push((buffer, delay));
    }
    if decoded.len() < 2 {
        return Ok(None);
    }
    let repeat = if format == Format::Gif {
        gif_repeat(path)
    } else {
        Repeat::Infinite
    };
    Ok(Some(Animation {
        frames: decoded,
        repeat,
    }))
}

pub fn delay_ms(delay: Delay) -> u32 {
    let (numer, denom) = delay.numer_denom_ms();
    numer.checked_div(denom).unwrap_or(0)
}

fn uniform(frames: Vec<(RgbaImage, Delay)>) -> Vec<(RgbaImage, Delay)> {
    let Some((width, height)) = frames.first().map(|(image, _)| image.dimensions()) else {
        return frames;
    };
    frames
        .into_iter()
        .map(|(image, delay)| {
            if image.dimensions() == (width, height) {
                (image, delay)
            } else {
                let mut canvas = RgbaImage::new(width, height);
                imageops::overlay(&mut canvas, &image, 0, 0);
                (canvas, delay)
            }
        })
        .collect()
}

pub fn encode(animation: Animation, format: Format) -> Result<Vec<u8>> {
    let frames = uniform(animation.frames);
    let mut bytes = Vec::new();
    if format == Format::Png {
        let (width, height) = frames
            .first()
            .map(|(image, _)| image.dimensions())
            .context("an animation needs at least one frame")?;
        let plays = match animation.repeat {
            Repeat::Infinite => 0,
            Repeat::Finite(count) => u32::from(count) + 1,
        };
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .set_animated(frames.len() as u32, plays)
            .context("failed to start the APNG")?;
        let mut writer = encoder
            .write_header()
            .context("failed to write the APNG header")?;
        for (image, delay) in &frames {
            let ms = delay_ms(*delay).min(u32::from(u16::MAX)) as u16;
            writer
                .set_frame_delay(ms, 1000)
                .context("failed to set an APNG frame delay")?;
            writer
                .write_image_data(image.as_raw())
                .context("failed to write an APNG frame")?;
        }
        writer.finish().context("failed to finish the APNG")?;
    } else {
        let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
        encoder
            .set_repeat(animation.repeat)
            .context("failed to set GIF looping")?;
        for (image, delay) in frames {
            encoder
                .encode_frame(Frame::from_parts(image, 0, 0, delay))
                .context("failed to encode a GIF frame")?;
        }
    }
    Ok(bytes)
}

pub struct Animated {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub frames: usize,
}

pub fn transform(
    input: &Path,
    detected: Format,
    target: Format,
    process: &(dyn Fn(DynamicImage) -> Result<DynamicImage> + Sync),
) -> Result<Option<Animated>> {
    if !animates(target) {
        return Ok(None);
    }
    let Some(animation) = read(input, detected)? else {
        return Ok(None);
    };
    let tracker = Tracker::new(animation.frames.len() as u64, "frames");
    let processed = parallel(&animation.frames, |(image, delay)| {
        let out = process(DynamicImage::ImageRgba8(image.clone()))?.to_rgba8();
        tracker.advance(1)?;
        Ok((out, *delay))
    })?;
    let frames = processed.len();
    let (width, height) = processed
        .first()
        .map(|(image, _)| image.dimensions())
        .unwrap_or_default();
    let bytes = encode(
        Animation {
            frames: processed,
            repeat: animation.repeat,
        },
        target,
    )?;
    Ok(Some(Animated {
        bytes,
        width,
        height,
        frames,
    }))
}

pub fn first_frame_warning(
    input: &Path,
    detected: Format,
    target: Format,
) -> Result<Option<String>> {
    if !may_animate(detected) {
        return Ok(None);
    }
    let count = frame_count(input, detected)?;
    if count < 2 {
        return Ok(None);
    }
    Ok(Some(format!(
        "{} has {count} frames; only the first frame was used because {} output cannot hold an animation (write a .gif or .png to keep every frame)",
        input.display(),
        target.name().to_ascii_uppercase()
    )))
}

pub fn still_warning(input: &Path) -> Option<String> {
    let format = super::common::detect(input).ok()?;
    if !may_animate(format) {
        return None;
    }
    let count = frame_count(input, format).ok()?;
    (count > 1).then(|| {
        format!(
            "{} has {count} frames; only the first frame was used",
            input.display()
        )
    })
}

pub fn still_warnings<'a>(inputs: impl IntoIterator<Item = &'a Path>) -> Vec<String> {
    inputs.into_iter().filter_map(still_warning).collect()
}

pub fn attach(extra: &mut Value, warnings: Vec<String>) {
    if warnings.is_empty() {
        return;
    }
    if let Some(object) = extra.as_object_mut() {
        drop(object.insert("warnings".to_owned(), json!(warnings)));
    }
}
