use std::fs::File;
use std::io::BufReader;

use anyhow::{Context, Result};
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, Delay, DynamicImage, Frame, Frames, ImageDecoder, RgbaImage};
use serde_json::json;

use super::common::{
    Encoding, Format, color_arg, detect, folder_target, invalid, load_rgba, new_folder, save, stem,
    unsupported_input,
};
use super::profile::FrameColors;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, files, flag, int, json_value, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "gif-maker",
            Category::Image,
            "Make an animated GIF from a sequence of images",
            params![
                files("input", "Frames in order").len(1, 500).pos(),
                int(
                    "delay",
                    "Time each frame is shown, in milliseconds",
                    10,
                    60_000
                )
                .default("500"),
                json_value(
                    "delays",
                    "Time each frame is shown, in milliseconds, one number per input frame in order (for example the `delays_ms` that gif-frames reports); overrides `delay`"
                )
                .optional(),
                int(
                    "loops",
                    "How many times to play; 0 loops forever",
                    0,
                    65_535
                )
                .default("0"),
                int(
                    "width",
                    "Frame width in pixels (default: the first frame's width, at most 800)",
                    1,
                    4_000
                )
                .optional(),
                int(
                    "quality",
                    "Color quantization effort, 1 (best, slowest) to 30 (fastest)",
                    1,
                    30
                )
                .default("10"),
                short(
                    "background",
                    "Fill color around frames with a different aspect ratio"
                )
                .len(1, 32)
                .default("white"),
                flag("boomerang", "Play forward then backward"),
                out("Output GIF (default: beside the first frame)"),
            ],
            gif_maker,
        )
        .examples(examples![
            example("Slideshow GIF", r##"{"input":["{image}","{photo}","{alpha}"],"delay":400,"width":320,"output":"{out}/slides.gif"}"##).expect("frames: 3"),
            example("Rebuild with per-frame timing", r##"{"input":["{image}","{photo}","{alpha}"],"delays":[100,250,400],"width":200,"output":"{out}/timed.gif"}"##).expect("duration_ms: 750"),
            example("Boomerang that plays twice", r##"{"input":["{image}","{photo}","{alpha}"],"boomerang":true,"loops":2,"width":200,"output":"{out}/boomerang.gif"}"##).expect("frames: 4"),
        ])
        .writes()
        .aliases(aliases![alias(
            "gif-maker-media",
            "Make an animated GIF from images"
        )]),
        Tool::new(
            "gif-frames",
            Category::Image,
            "Extract every frame of an animated GIF, WebP or PNG as separate PNG images, with the delay of each frame in `delays_ms` (pass it to gif-maker `delays` to rebuild the animation with the same timing)",
            params![
                super::INPUT,
                int("every", "Keep only every Nth frame", 1, 1_000).default("1"),
                int("max_frames", "Stop after this many frames", 1, 10_000).default("1000"),
                out("Output folder"),
            ],
            gif_frames,
        )
        .examples(examples![
            example("Every frame", r##"{"input":"{gif}","output":"{out}/frames"}"##).expect("frames_total: 3"),
            example("Every second frame", r##"{"input":"{gif}","every":2,"output":"{out}/some"}"##).expect("frames_written: 2"),
        ])
        .writes(),
    ]
}

fn frame_delays(args: &Args, count: usize) -> Result<Vec<u32>> {
    let Some(raw) = args.value("delays") else {
        return Ok(vec![args.uint("delay")?; count]);
    };
    let items = raw
        .as_array()
        .ok_or_else(|| invalid("`delays` must be an array of milliseconds, like [100, 250]"))?;
    if items.len() != count {
        return Err(invalid(format!(
            "`delays` holds {} values but {count} frames were given; pass one delay per frame",
            items.len()
        )));
    }
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let value = item
                .as_u64()
                .or_else(|| item.as_str().and_then(|text| text.trim().parse().ok()))
                .filter(|ms| (10..=60_000).contains(ms))
                .ok_or_else(|| {
                    invalid(format!(
                        "`delays` item {} must be a whole number of milliseconds from 10 to 60000, got {item}",
                        index + 1
                    ))
                })?;
            Ok(value as u32)
        })
        .collect()
}

fn gif_maker(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let mut delays = frame_delays(args, inputs.len())?;
    let background = color_arg(args, "background", "white")?;
    let mut frames: Vec<RgbaImage> = Vec::with_capacity(inputs.len());
    for input in &inputs {
        frames.push(load_rgba(input)?);
    }
    let first = frames.first().context("no frames")?;
    let width = args
        .opt_int("width")
        .map_or_else(|| first.width().min(800), |w| w as u32);
    let height = (f64::from(width) * f64::from(first.height()) / f64::from(first.width()))
        .round()
        .max(1.0) as u32;
    let mut sized = Vec::with_capacity(frames.len());
    for frame in &frames {
        let fitted = DynamicImage::ImageRgba8(frame.clone())
            .resize(width, height, FilterType::Lanczos3)
            .to_rgba8();
        let mut canvas = RgbaImage::from_pixel(width, height, background);
        imageops::overlay(
            &mut canvas,
            &fitted,
            i64::from((width - fitted.width()) / 2),
            i64::from((height - fitted.height()) / 2),
        );
        sized.push(canvas);
    }
    if args.bool("boomerang") && sized.len() > 2 {
        let back: Vec<RgbaImage> = sized[1..sized.len() - 1].iter().rev().cloned().collect();
        sized.extend(back);
        let back: Vec<u32> = delays[1..delays.len() - 1].iter().rev().copied().collect();
        delays.extend(back);
    }
    let loops = args.int("loops")?;
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut bytes, args.int("quality")? as i32);
        encoder
            .set_repeat(if loops == 0 {
                Repeat::Infinite
            } else {
                Repeat::Finite(loops as u16 - 1)
            })
            .context("failed to set GIF looping")?;
        for (frame, ms) in sized.iter().zip(&delays) {
            encoder
                .encode_frame(Frame::from_parts(
                    frame.clone(),
                    0,
                    0,
                    Delay::from_numer_denom_ms(*ms, 1),
                ))
                .context("failed to encode GIF frame")?;
        }
    }
    let first_input = inputs.first().cloned().unwrap_or_default();
    let target = output::target(args, Some(&first_input), "animation", "animation", "gif");
    output::write(&target, &bytes)?;
    Ok(Output::written(
        &[target],
        json!({
            "frames": sized.len(),
            "width": width,
            "height": height,
            "delays_ms": delays,
            "duration_ms": delays.iter().map(|ms| u64::from(*ms)).sum::<u64>(),
        }),
    ))
}

fn open(path: &std::path::Path) -> Result<BufReader<File>> {
    Ok(BufReader::new(File::open(path).with_context(|| {
        format!("failed to open {}", path.display())
    })?))
}

fn frames_of(
    path: &std::path::Path,
    format: Format,
) -> Result<(Frames<'static>, Option<FrameColors>)> {
    let bad = |error: image::ImageError| {
        unsupported_input(format!("cannot decode {}: {error}", path.display()))
    };
    let mut icc = None;
    let frames = match format {
        Format::Gif => GifDecoder::new(open(path)?).map_err(bad)?.into_frames(),
        Format::Webp => {
            let mut decoder = WebPDecoder::new(open(path)?).map_err(bad)?;
            icc = decoder.icc_profile().ok().flatten();
            decoder.into_frames()
        }
        Format::Png => {
            let mut decoder = PngDecoder::new(open(path)?).map_err(bad)?;
            icc = decoder.icc_profile().ok().flatten();
            if !decoder.is_apng().map_err(bad)? {
                return Err(invalid(format!(
                    "{} is a still PNG, not an animation",
                    path.display()
                )));
            }
            decoder.apng().map_err(bad)?.into_frames()
        }
        other => {
            return Err(unsupported_input(format!(
                "{} is a {} image; frames can be extracted from GIF, WebP or APNG",
                path.display(),
                other.name()
            )));
        }
    };
    Ok((frames, FrameColors::new(icc)))
}

fn gif_frames(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let format = detect(&input)?;
    let every = args.usize("every")?;
    let limit = args.usize("max_frames")?;
    let (frames, colors) = frames_of(&input, format)?;
    let folder = new_folder(args, &input, "frames")?;
    let name = stem(&input);
    let mut paths = Vec::new();
    let mut delays = Vec::new();
    let mut absorbing = false;
    let mut total = 0usize;
    let mut size = (0, 0);
    for (index, frame) in frames.enumerate() {
        let frame = frame.map_err(|error| {
            unsupported_input(format!("cannot decode frame {}: {error}", index + 1))
        })?;
        total += 1;
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay = numer.checked_div(denom).unwrap_or(0);
        if index % every != 0 {
            if let Some(last) = delays.last_mut().filter(|_| absorbing) {
                *last += delay;
            }
            continue;
        }
        if paths.len() >= limit {
            absorbing = false;
            continue;
        }
        absorbing = true;
        delays.push(delay);
        let mut buffer = frame.into_buffer();
        if let Some(colors) = &colors {
            colors.convert(&mut buffer);
        }
        size = buffer.dimensions();
        let path = folder_target(&folder, &name, &format!("{:04}", index + 1), "png");
        save(
            &DynamicImage::ImageRgba8(buffer),
            &path,
            Format::Png,
            Encoding::default(),
        )?;
        paths.push(path);
    }
    if total == 0 {
        return Err(unsupported_input(format!(
            "{} has no frames",
            input.display()
        )));
    }
    Ok(Output::written(
        &paths,
        json!({
            "folder": folder.display().to_string(),
            "frames_total": total,
            "frames_written": paths.len(),
            "width": size.0,
            "height": size.1,
            "delays_ms": delays,
        }),
    ))
}
