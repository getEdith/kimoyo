use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _};
use anyhow::{Context, Result, anyhow};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ExtendedColorType, ImageEncoder as _, Rgb, RgbImage};
use serde_json::{Value, json};

use super::codec_table::{containers, decoders};
use super::common::{SECONDS_MAX, invalid, same_file};
use super::gif_palette::{Nearest, palette_of};
use super::h264::{Clip, Frames, workers_cap};
use super::tonemap::Stills;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, file, float, int, list, out, short};
use crate::tools::image::{Encoding, Format};
use crate::tools::preview::Fit;
use crate::{aliases, examples, params};

pub const VIDEO: Param = file(
    "input",
    concat!(
        "Video (",
        decoders!(short_names),
        ") in ",
        containers!(one_of)
    ),
)
.pos()
.streamed();
const IMAGE_EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
const IMAGE_FORMATS: [&str; 6] = ["png", "jpg", "webp", "qoi", "pnm", "farbfeld"];
const IMAGE_EXT_HELP: &str = ".png, .jpg, .webp, .qoi, .ppm (or .pnm, .pam) or .ff";
const CANVAS_SIDE_MAX: u32 = 16_384;
const ANIMATION_BYTES_MAX: usize = 1 << 30;
const ANIMATION_FRAMES_MAX: usize = 3_000;
const POSTER_AT: f64 = 0.1;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-frames",
            Category::Media,
            concat!("Save frames of a video (", decoders!(short_names), ") as PNG, JPEG, WebP, QOI, PNM or farbfeld images: every N seconds, at given times, or every Nth frame"),
            params![
                VIDEO,
                float("every", "Save one frame every this many seconds (the default is every second)", 0.04, 3_600.0).optional(),
                list("at", "Times to capture, in seconds or as m:ss or h:mm:ss, for example 1.5 or 0:12").len(1, 1_000).item_len(16).optional(),
                int("every_frame", "Save every Nth frame instead; 1 saves every frame", 1, 100_000).optional(),
                float("start", "Start time in seconds", 0.0, SECONDS_MAX).default("0"),
                float("end", "End time in seconds; defaults to the end", 0.001, SECONDS_MAX).optional(),
                choice("format", "Image format (default: from the output name, else png); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder", &IMAGE_FORMATS).optional(),
                int("width", "Scale frames to this width; the height keeps the aspect ratio", 16, 7_680).optional(),
                int("quality", "JPEG quality", 1, 100).default("90"),
                int("max_frames", "Refuse to write more frames than this", 1, 10_000).default("1000"),
                out("Output folder, or an image file when one frame is captured"),
            ],
            video_frames,
        )
        .examples(examples![
            example("One frame per second", r##"{"input":"{h264}","output":"{out}/frames"}"##).expect("frames_written: 3"),
            example("Frames at given times as JPEG", r##"{"input":"{h264}","at":["0.5","0:01.5"],"format":"jpg","output":"{out}/stills"}"##).expect("frames_written: 2"),
            example("Every 16th frame, 96 pixels wide", r##"{"input":"{h264}","every_frame":16,"width":96,"output":"{out}/small"}"##).expect("frames_written: 4"),
            example("One raw QOI frame for a decoder-free preview", r##"{"input":"{h264}","at":["1"],"output":"{out}/frame.qoi"}"##).expect("format: qoi"),
        ])
        .writes()
        .aliases(aliases![
            alias("extract-frames", "Pull still images out of a video"),
            alias("video-to-images", "Turn a video into a series of images"),
            alias("video-to-jpg", "Save video frames as JPEG").preset(&[("format", "jpg")]),
            alias("video-to-png", "Save video frames as PNG").preset(&[("format", "png")]),
            alias("video-screenshot", "Grab a still from a video"),
        ]),
        Tool::new(
            "video-thumbnails",
            Category::Media,
            concat!("Make a contact sheet: a grid of evenly spaced frames from a video (", decoders!(short_names), "), with their times"),
            params![
                VIDEO,
                int("columns", "Thumbnails per row", 1, 12).default("4"),
                int("rows", "Rows of thumbnails", 1, 12).default("4"),
                int("tile_width", "Width of each thumbnail in pixels", 32, 1_920).default("320"),
                int("gap", "Space between thumbnails in pixels", 0, 64).default("6"),
                short("background", "Background color, as a name or hex code").len(1, 32).default("#111111"),
                choice("times", "Print each thumbnail's time in its corner", &["show", "hide"]).default("show"),
                choice("format", "Image format (default: from the output name, else jpg); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder", &IMAGE_FORMATS).optional(),
                int("quality", "JPEG quality", 1, 100).default("90"),
                out("Output image (.png, .jpg, .webp, .qoi, .ppm or .ff), or a folder"),
            ],
            video_thumbnails,
        )
        .examples(examples![
            example("Four by four sheet", r##"{"input":"{h264}","output":"{out}/sheet.jpg"}"##).expect("tiles: 16"),
            example("Three in a row as PNG without times", r##"{"input":"{h264}","columns":3,"rows":1,"tile_width":96,"times":"hide","output":"{out}/strip.png"}"##).expect("tiles: 3"),
        ])
        .writes()
        .aliases(aliases![
            alias("video-contact-sheet", "A grid of stills from a video"),
            alias("video-thumbnail", "Thumbnails of a video in one image"),
            alias("video-storyboard", "A storyboard grid of a video's frames"),
        ]),
        Tool::new(
            "video-to-gif",
            Category::Media,
            concat!("Turn a clip of a video (", decoders!(short_names), ") into an animated GIF with an optimized palette, dithering and frame differencing"),
            params![
                VIDEO,
                float("start", "Start time in seconds", 0.0, SECONDS_MAX).default("0"),
                float("end", "End time in seconds; defaults to the end", 0.001, SECONDS_MAX).optional(),
                float("duration", "Length in seconds, instead of `end`", 0.04, SECONDS_MAX).optional(),
                float("fps", "Frames per second of the GIF", 1.0, 30.0).default("12"),
                int("width", "Width in pixels; the height keeps the aspect ratio (never larger than the video)", 16, 3_840).default("480"),
                int("colors", "Palette size", 2, 256).default("256"),
                choice("dither", "Dithering: floyd-steinberg is smoother, none is smaller and crisper", &["floyd-steinberg", "none"]).default("floyd-steinberg"),
                float("speed", "Playback speed; 2 plays twice as fast", 0.25, 4.0).default("1"),
                int("loops", "How many times to play; 0 loops forever", 0, 1_000).default("0"),
                out("Output .gif file, or a folder"),
            ],
            video_to_gif,
        )
        .examples(examples![
            example("Whole clip as a GIF", r##"{"input":"{h264}","width":128,"output":"{out}/clip.gif"}"##).expect("frames: 31"),
            example("One second at 8 fps, 64 colors", r##"{"input":"{h264}","start":0.5,"duration":1,"fps":8,"colors":64,"width":96,"output":"{out}/short.gif"}"##).expect("frames: 8"),
        ])
        .writes()
        .aliases(aliases![
            alias("mp4-to-gif", "Convert an MP4 clip to an animated GIF"),
            alias("mov-to-gif", "Convert a MOV clip to an animated GIF"),
            alias("gif-from-video", "Make a GIF from part of a video"),
        ]),
    ]
}

pub fn parse_time(raw: &str) -> Option<f64> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut total = 0.0;
    for (position, part) in parts.iter().enumerate() {
        let value: f64 = part.trim().parse().ok()?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        if position > 0 && value >= 60.0 {
            return None;
        }
        total = total * 60.0 + value;
    }
    Some(total)
}

pub fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() as u64;
    let (hours, rest) = (tenths / 36_000, tenths % 36_000);
    let (minutes, rest) = (rest / 600, rest % 600);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{:02}", rest / 10)
    } else if tenths < 600 {
        format!("0:{:02}.{}", rest / 10, rest % 10)
    } else {
        format!("{minutes}:{:02}", rest / 10)
    }
}

fn output_ext(args: &Args) -> Option<String> {
    let raw = args.opt_str("output")?;
    let path = Path::new(raw);
    if raw.ends_with('/') || path.is_dir() {
        return None;
    }
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
}

fn known_ext(ext: &str) -> bool {
    IMAGE_EXTS.contains(&ext) || Format::raw(ext).is_some()
}

fn image_format(args: &Args, fallback: &str) -> String {
    if let Some(format) = args.opt_str("format") {
        return format.to_owned();
    }
    match output_ext(args).as_deref() {
        Some("jpeg" | "jpg") => "jpg".to_owned(),
        Some(ext @ ("png" | "webp")) => ext.to_owned(),
        Some(ext) => {
            Format::raw(ext).map_or_else(|| fallback.to_owned(), |raw| raw.name().to_owned())
        }
        None => fallback.to_owned(),
    }
}

fn format_ext(format: &str) -> &str {
    Format::raw(format).map_or(format, |raw| raw.ext())
}

pub fn encode_image(image: &RgbImage, format: &str, quality: u8) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let (width, height) = image.dimensions();
    match format {
        "jpg" => JpegEncoder::new_with_quality(&mut bytes, quality.clamp(1, 100))
            .encode_image(image)
            .context("failed to encode JPEG")?,
        "webp" => WebPEncoder::new_lossless(&mut bytes)
            .encode(image.as_raw(), width, height, ExtendedColorType::Rgb8)
            .context("failed to encode WebP")?,
        other if let Some(raw) = Format::raw(other) => {
            bytes = crate::tools::image::encode(
                &DynamicImage::ImageRgb8(image.clone()),
                raw,
                Encoding::default(),
            )?;
        }
        _ => {
            PngEncoder::new_with_quality(&mut bytes, CompressionType::Default, PngFilter::Adaptive)
                .write_image(image.as_raw(), width, height, ExtendedColorType::Rgb8)
                .context("failed to encode PNG")?;
        }
    }
    Ok(bytes)
}

fn scaled_size(clip: &Clip, width: Option<usize>) -> (usize, usize) {
    match width {
        Some(width) => {
            let height = (clip.height as f64 * width as f64 / clip.width as f64).round() as usize;
            (width, height.max(1))
        }
        None => (clip.width, clip.height),
    }
}

fn new_folder(args: &Args, input: &Path, suffix: &str) -> Result<PathBuf> {
    let folder = if let Some(path) = args.opt_path("output") {
        path
    } else {
        {
            let stem = stem(input);
            let parent = input.parent().map(Path::to_path_buf).unwrap_or_default();
            (1..10_000)
                .map(|index| {
                    if index == 1 {
                        parent.join(format!("{stem}-{suffix}"))
                    } else {
                        parent.join(format!("{stem}-{suffix}-{index}"))
                    }
                })
                .find(|candidate| !candidate.exists())
                .unwrap_or_else(|| parent.join(format!("{stem}-{suffix}")))
        }
    };
    if folder.exists() && !folder.is_dir() {
        return Err(invalid(format!(
            "{} exists and is not a folder",
            folder.display()
        )));
    }
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    Ok(folder)
}

fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "video".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

fn window(args: &Args, clip: &Clip) -> Result<(f64, f64)> {
    let start = args.f64("start")?;
    let end = match (args.opt_f64("end"), args.opt_f64("duration")) {
        (Some(_), Some(_)) => return Err(invalid("give `end` or `duration`, not both")),
        (Some(end), None) => end,
        (None, Some(duration)) => start + duration,
        (None, None) => clip.end,
    };
    if start >= clip.end {
        return Err(invalid(format!(
            "`start` is {start} s but the video is only {:.3} s long",
            clip.end
        )));
    }
    if end <= start {
        return Err(invalid("`end` must be after `start`"));
    }
    Ok((start, end.min(clip.end)))
}

pub fn decode_frames<R: Send>(
    clip: &Clip,
    wanted: &[usize],
    work: &(dyn Fn(usize, &mut Frames<'_>) -> Result<R> + Sync),
) -> Result<Vec<R>> {
    let mut jobs = clip.sparse_jobs(wanted)?;
    let cap = workers_cap();
    if jobs.len() < cap {
        let mut split = Vec::new();
        for job in jobs {
            split.extend(clip.range_jobs(&job.emit, cap, false)?);
        }
        jobs = split;
    }
    clip.run(&jobs, clip.workers(jobs.len(), (0, 0)), work)
}

pub fn poster(input: &Path, time: Option<f64>, fit: Fit) -> Result<RgbImage> {
    let clip = Clip::open(input)?;
    let time = time.unwrap_or_else(|| clip.first_pts() + clip.duration() * POSTER_AT);
    let index = clip.frame_at(time);
    let (width, height) = fit.size(clip.width as f64, clip.height as f64);
    let color = clip.color;
    decode_frames(&clip, &[index], &|_, frames: &mut Frames<'_>| {
        while let Some((shown, picture)) = frames.next()? {
            if shown == index {
                return picture
                    .rgb(color, width as usize, height as usize)
                    .map(Some);
            }
        }
        Ok(None)
    })?
    .into_iter()
    .flatten()
    .next()
    .ok_or_else(|| invalid(format!("the frame at {time:.2} s could not be decoded")))
}

fn video_frames(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let chosen = [args.has("every"), args.has("at"), args.has("every_frame")]
        .iter()
        .filter(|given| **given)
        .count();
    if chosen > 1 {
        return Err(invalid("give only one of `every`, `at` or `every_frame`"));
    }
    let (start, end) = window(args, &clip)?;
    let mut picks: Vec<(f64, usize)> = Vec::new();
    if args.has("at") {
        for raw in args.strings("at") {
            let time = parse_time(&raw).ok_or_else(|| {
                invalid(format!(
                    "`{raw}` is not a time; use seconds like 12.5 or m:ss like 1:05"
                ))
            })?;
            if time > clip.end {
                return Err(invalid(format!(
                    "{raw} is past the end of the video ({:.3} s)",
                    clip.end
                )));
            }
            picks.push((time, clip.frame_at(time)));
        }
    } else if let Some(step) = args.opt_int("every_frame") {
        picks = clip
            .between(start, end)
            .into_iter()
            .step_by(step.max(1) as usize)
            .map(|index| (clip.pts[index], index))
            .collect();
    } else {
        let every = args.opt_f64("every").unwrap_or(1.0);
        let count = ((end - start) / every - 1e-9).ceil().max(1.0);
        if count > 100_000.0 {
            return Err(invalid("that would capture too many frames; raise `every`"));
        }
        picks = (0..count as usize)
            .map(|step| {
                let time = start + step as f64 * every;
                (time, clip.frame_at(time))
            })
            .collect();
    }
    let limit = args.usize("max_frames")?;
    if picks.len() > limit {
        return Err(invalid(format!(
            "that selects {} frames but `max_frames` is {limit}; raise it or pick fewer frames",
            picks.len()
        )));
    }
    if picks.is_empty() {
        return Err(invalid("no frames fall in that range"));
    }
    let format = image_format(args, "png");
    let ext = format_ext(&format);
    let quality = args.int("quality")? as u8;
    let size = scaled_size(&clip, args.opt_int("width").map(|width| width as usize));
    let single = output_ext(args).filter(|ext| known_ext(ext));
    let (folder, single_path) = if single.is_some() {
        if picks.len() > 1 {
            return Err(invalid(format!(
                "`output` names one image but {} frames are selected; give a folder instead",
                picks.len()
            )));
        }
        let path = args.path("output")?;
        (
            path.parent().map(Path::to_path_buf).unwrap_or_default(),
            Some(path),
        )
    } else {
        if let Some(ext) = output_ext(args) {
            return Err(invalid(format!(
                "cannot write `.{ext}` frames; give a folder or a {IMAGE_EXT_HELP} file"
            )));
        }
        (new_folder(args, &input, "frames")?, None)
    };
    let name = stem(&input);
    let digits = picks.len().to_string().len().max(4);
    let mut slots: BTreeMap<usize, Vec<(usize, PathBuf)>> = BTreeMap::new();
    let mut listed = Vec::new();
    for (position, (time, index)) in picks.iter().enumerate() {
        let path = single_path
            .clone()
            .unwrap_or_else(|| folder.join(format!("{name}-{:0digits$}.{ext}", position + 1)));
        if same_file(&input, &path) {
            return Err(invalid("`output` must not be the input file"));
        }
        slots
            .entry(*index)
            .or_default()
            .push((position, path.clone()));
        listed.push((path, *time, clip.pts[*index]));
    }
    let wanted: Vec<usize> = slots.keys().copied().collect();
    let stills = Stills::new(&clip);
    let written = decode_frames(&clip, &wanted, &|_, frames: &mut Frames<'_>| {
        let mut count = 0usize;
        while let Some((index, picture)) = frames.next()? {
            let Some(targets) = slots.get(&index) else {
                continue;
            };
            let image = stills.rgb(picture, size.0, size.1)?;
            let bytes = encode_image(&image, &format, quality)?;
            for (_, path) in targets {
                output::write(path, &bytes)?;
                count += 1;
            }
        }
        Ok(count)
    })?;
    let count: usize = written.iter().sum();
    if count != listed.len() {
        return Err(invalid(format!(
            "only {count} of {} frames could be decoded",
            listed.len()
        )));
    }
    let paths: Vec<PathBuf> = listed.iter().map(|(path, _, _)| path.clone()).collect();
    let times: Vec<Value> = listed
        .iter()
        .map(|(_, asked, shown)| json!({ "requested": round3(*asked), "frame_time": round3(*shown) }))
        .collect();
    Ok(Output::written(
        &paths,
        json!({
            "folder": folder.display().to_string(),
            "frames_written": paths.len(),
            "width": size.0,
            "height": size.1,
            "format": format,
            "times": times,
        }),
    ))
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn draw_label(
    canvas: &mut RgbImage,
    font: &FontRef<'_>,
    text: &str,
    right: u32,
    bottom: u32,
    size: f32,
) {
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let width: f32 = text
        .chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum();
    let pad = (size * 0.3).round();
    let box_w = width + pad * 2.0;
    let box_h = scaled.ascent() - scaled.descent() + pad;
    let left = right as f32 - box_w;
    let top = bottom as f32 - box_h;
    for y in top.max(0.0) as u32..bottom.min(canvas.height()) {
        for x in left.max(0.0) as u32..right.min(canvas.width()) {
            let pixel = canvas.get_pixel_mut(x, y);
            for channel in &mut pixel.0 {
                *channel = (f32::from(*channel) * 0.35) as u8;
            }
        }
    }
    let mut pen = left + pad;
    let baseline = top + pad * 0.5 + scaled.ascent();
    for c in text.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, baseline));
        pen += scaled.h_advance(id);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|x, y, coverage| {
                let px = bounds.min.x as i64 + i64::from(x);
                let py = bounds.min.y as i64 + i64::from(y);
                if px < 0
                    || py < 0
                    || px >= i64::from(canvas.width())
                    || py >= i64::from(canvas.height())
                {
                    return;
                }
                let pixel = canvas.get_pixel_mut(px as u32, py as u32);
                for channel in &mut pixel.0 {
                    let mixed = f32::from(*channel) * (1.0 - coverage) + 255.0 * coverage;
                    *channel = mixed.round().clamp(0.0, 255.0) as u8;
                }
            });
        }
    }
}

fn video_thumbnails(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let columns = args.usize("columns")?;
    let rows = args.usize("rows")?;
    let tile_width = args.usize("tile_width")?;
    let gap = args.usize("gap")?;
    let tile_height =
        ((clip.height as f64 * tile_width as f64 / clip.width as f64).round() as usize).max(1);
    let canvas_width = columns * tile_width + (columns + 1) * gap;
    let canvas_height = rows * tile_height + (rows + 1) * gap;
    if canvas_width > CANVAS_SIDE_MAX as usize || canvas_height > CANVAS_SIDE_MAX as usize {
        return Err(invalid(format!(
            "the sheet would be {canvas_width}x{canvas_height} pixels; at most {CANVAS_SIDE_MAX} on a side, so use fewer or smaller tiles"
        )));
    }
    let background = csscolorparser::parse(args.str("background")?)
        .map_err(|_| {
            invalid("`background` is not a color; use a name like black or a hex code like #202020")
        })?
        .to_rgba8();
    let format = image_format(args, "jpg");
    if let Some(ext) = output_ext(args) {
        if !known_ext(&ext) {
            return Err(invalid(format!("`output` must end in {IMAGE_EXT_HELP}")));
        }
    }
    let ext = format_ext(&format);
    let target = output::target(args, Some(&input), "video", "thumbnails", ext);
    if same_file(&input, &target) {
        return Err(invalid("`output` must not be the input file"));
    }
    let count = (columns * rows).min(clip.order.len());
    let first = clip.first_pts();
    let span = clip.duration();
    let picks: Vec<(f64, usize)> = (0..count)
        .map(|slot| {
            let time = first + span * (slot as f64 + 0.5) / count as f64;
            (time, clip.frame_at(time))
        })
        .collect();
    let mut slots: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (slot, (_, index)) in picks.iter().enumerate() {
        slots.entry(*index).or_default().push(slot);
    }
    let wanted: Vec<usize> = slots.keys().copied().collect();
    let stills = Stills::new(&clip);
    let tiles = decode_frames(&clip, &wanted, &|_, frames: &mut Frames<'_>| {
        let mut done = Vec::new();
        while let Some((index, picture)) = frames.next()? {
            if slots.contains_key(&index) {
                done.push((index, stills.rgb(picture, tile_width, tile_height)?));
            }
        }
        Ok(done)
    })?;
    let tiles: BTreeMap<usize, RgbImage> = tiles.into_iter().flatten().collect();
    let mut canvas = RgbImage::from_pixel(
        canvas_width as u32,
        canvas_height as u32,
        Rgb([background[0], background[1], background[2]]),
    );
    let font = FontRef::try_from_slice(crate::tools::fonts::SANS)
        .map_err(|_| anyhow!("the bundled font is damaged"))?;
    let label_size = (tile_height as f32 * 0.13).clamp(9.0, 36.0);
    for (slot, (time, index)) in picks.iter().enumerate() {
        let Some(tile) = tiles.get(index) else {
            return Err(invalid(format!(
                "the frame at {time:.2} s could not be decoded"
            )));
        };
        let x = gap + (slot % columns) * (tile_width + gap);
        let y = gap + (slot / columns) * (tile_height + gap);
        image::imageops::replace(&mut canvas, tile, x as i64, y as i64);
        if args.str("times")? == "show" {
            draw_label(
                &mut canvas,
                &font,
                &clock(clip.pts[*index]),
                (x + tile_width) as u32,
                (y + tile_height) as u32,
                label_size,
            );
        }
    }
    let bytes = encode_image(&canvas, &format, args.int("quality")? as u8)?;
    output::write(&target, &bytes)?;
    Ok(Output::written(
        &[target],
        json!({
            "tiles": picks.len(),
            "columns": columns,
            "rows": rows,
            "width": canvas_width,
            "height": canvas_height,
            "format": format,
            "times": picks.iter().map(|(_, index)| round3(clip.pts[*index])).collect::<Vec<_>>(),
        }),
    ))
}

pub struct Animation {
    pub width: usize,
    pub height: usize,
    pub frames: Vec<(RgbImage, f64)>,
}

pub fn collect_animation(
    clip: &Clip,
    start: f64,
    end: f64,
    fps: f64,
    width: usize,
) -> Result<Animation> {
    let width = width.min(clip.width).max(2);
    let height = ((clip.height as f64 * width as f64 / clip.width as f64).round() as usize).max(2);
    let steps = ((end - start) * fps - 1e-6).ceil().max(1.0) as usize;
    if steps > ANIMATION_FRAMES_MAX {
        return Err(invalid(format!(
            "that is {steps} frames; at most {ANIMATION_FRAMES_MAX}, so shorten the clip or lower `fps`"
        )));
    }
    let mut timeline: Vec<(usize, f64)> = Vec::new();
    for step in 0..steps {
        let time = start + step as f64 / fps;
        let index = clip.frame_at(time);
        let next = (start + (step + 1) as f64 / fps).min(end);
        match timeline.last_mut() {
            Some((last, until)) if *last == index => *until = next,
            _ => timeline.push((index, next)),
        }
    }
    let bytes = timeline.len() * width * height * 3;
    if bytes > ANIMATION_BYTES_MAX {
        return Err(invalid(format!(
            "{} frames at {width}x{height} need too much memory; shorten the clip, lower `fps` or `width`",
            timeline.len()
        )));
    }
    let wanted: Vec<usize> = timeline.iter().map(|(index, _)| *index).collect();
    let stills = Stills::new(clip);
    let decoded = decode_frames(clip, &wanted, &|_, frames: &mut Frames<'_>| {
        let mut done = Vec::new();
        while let Some((index, picture)) = frames.next()? {
            done.push((index, stills.rgb(picture, width, height)?));
        }
        Ok(done)
    })?;
    let mut images: BTreeMap<usize, RgbImage> = decoded.into_iter().flatten().collect();
    let mut frames = Vec::with_capacity(timeline.len());
    let mut shown = start;
    for (position, (index, until)) in timeline.iter().enumerate() {
        let later = timeline[position + 1..]
            .iter()
            .any(|(other, _)| other == index);
        let image = if later {
            images.get(index).cloned()
        } else {
            images.remove(index)
        }
        .ok_or_else(|| invalid(format!("the frame at {shown:.2} s could not be decoded")))?;
        frames.push((image, until - shown));
        shown = *until;
    }
    Ok(Animation {
        width,
        height,
        frames,
    })
}

fn changed(a: &[u8], b: &[u8], threshold: i32) -> bool {
    a.iter()
        .zip(b)
        .any(|(x, y)| (i32::from(*x) - i32::from(*y)).abs() > threshold)
}

pub fn write_gif(
    animation: &Animation,
    path: &Path,
    colors: usize,
    dither: bool,
    speed: f64,
    loops: u16,
) -> Result<usize> {
    let (width, height) = (animation.width, animation.height);
    let pixels = width * height;
    let total: usize = animation.frames.len() * pixels;
    let stride = (total / 400_000).max(1);
    let mut training = Vec::with_capacity(total / stride + 1);
    let mut counter = 0usize;
    for (image, _) in &animation.frames {
        for pixel in image.as_raw().as_chunks::<3>().0 {
            if counter.is_multiple_of(stride) {
                training.push(*pixel);
            }
            counter += 1;
        }
    }
    let drawn_colors = colors.clamp(2, 255);
    let palette = palette_of(&training, drawn_colors);
    let mut nearest = Nearest::new(&palette);
    let transparent = palette.len() as u8;
    let mut palette = palette.into_flattened();
    palette.extend_from_slice(&[0, 0, 0]);
    let file =
        File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
    let mut encoder =
        gif::Encoder::new(BufWriter::new(file), width as u16, height as u16, &palette)
            .context("failed to start the GIF")?;
    match loops {
        0 => encoder.set_repeat(gif::Repeat::Infinite),
        1 => Ok(()),
        count => encoder.set_repeat(gif::Repeat::Finite(count - 1)),
    }
    .context("failed to set GIF looping")?;
    let mut drawn: Vec<u8> = vec![0; pixels * 3];
    let mut indices = vec![transparent; pixels];
    let mut errors = vec![[0f32; 3]; (width + 2) * 2];
    let threshold = if dither { 5 } else { 2 };
    let mut pending: Option<(gif::Frame<'static>, f64)> = None;
    let mut written = 0usize;
    let mut clock_cs = 0i64;
    let mut elapsed = 0.0f64;
    let mut emit = |frame: gif::Frame<'static>,
                    length: f64,
                    encoder: &mut gif::Encoder<BufWriter<File>>|
     -> Result<()> {
        elapsed += length / speed;
        let until = (elapsed * 100.0).round() as i64;
        let mut frame = frame;
        frame.delay = (until - clock_cs).clamp(1, i64::from(u16::MAX)) as u16;
        clock_cs += i64::from(frame.delay);
        encoder
            .write_frame(&frame)
            .context("failed to write a GIF frame")?;
        Ok(())
    };
    for (number, (image, length)) in animation.frames.iter().enumerate() {
        let source = image.as_raw();
        let mut bounds: Option<(usize, usize, usize, usize)> = None;
        errors.fill([0.0; 3]);
        for y in 0..height {
            let reverse = dither && y % 2 == 1;
            let (current, next) = errors.split_at_mut(width + 2);
            let (current, next) = if y % 2 == 0 {
                (current, next)
            } else {
                (next, current)
            };
            for slot in next.iter_mut() {
                *slot = [0.0; 3];
            }
            for step in 0..width {
                let x = if reverse { width - 1 - step } else { step };
                let at = y * width + x;
                let pixel = &source[at * 3..at * 3 + 3];
                if number > 0 && !changed(pixel, &drawn[at * 3..at * 3 + 3], threshold) {
                    indices[at] = transparent;
                    continue;
                }
                let carried = current[x + 1];
                let wanted = [
                    (f32::from(pixel[0]) + carried[0]).clamp(0.0, 255.0),
                    (f32::from(pixel[1]) + carried[1]).clamp(0.0, 255.0),
                    (f32::from(pixel[2]) + carried[2]).clamp(0.0, 255.0),
                ];
                let probe = [wanted[0] as u8, wanted[1] as u8, wanted[2] as u8];
                let index = usize::from(nearest.index_of(probe));
                indices[at] = index as u8;
                drawn[at * 3..at * 3 + 3].copy_from_slice(pixel);
                bounds = Some(match bounds {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
                if dither {
                    let chosen = &palette[index * 3..index * 3 + 3];
                    let error = [
                        wanted[0] - f32::from(chosen[0]),
                        wanted[1] - f32::from(chosen[1]),
                        wanted[2] - f32::from(chosen[2]),
                    ];
                    let (ahead, behind) = if reverse { (x, x + 2) } else { (x + 2, x) };
                    for channel in 0..3 {
                        current[ahead][channel] += error[channel] * 7.0 / 16.0;
                        next[behind][channel] += error[channel] * 3.0 / 16.0;
                        next[x + 1][channel] += error[channel] * 5.0 / 16.0;
                        next[ahead][channel] += error[channel] / 16.0;
                    }
                }
            }
        }
        let Some((x0, y0, x1, y1)) = bounds else {
            if let Some((_, waiting)) = pending.as_mut() {
                *waiting += length;
            }
            continue;
        };
        let (frame_width, frame_height) = (x1 - x0 + 1, y1 - y0 + 1);
        let mut buffer = Vec::with_capacity(frame_width * frame_height);
        for row in y0..=y1 {
            buffer.extend_from_slice(&indices[row * width + x0..=row * width + x1]);
        }
        let frame = gif::Frame {
            delay: 0,
            dispose: gif::DisposalMethod::Keep,
            transparent: (number > 0).then_some(transparent),
            left: x0 as u16,
            top: y0 as u16,
            width: frame_width as u16,
            height: frame_height as u16,
            buffer: Cow::Owned(buffer),
            ..gif::Frame::default()
        };
        if let Some((frame, waiting)) = pending.take() {
            emit(frame, waiting, &mut encoder)?;
            written += 1;
        }
        pending = Some((frame, *length));
    }
    if let Some((frame, waiting)) = pending.take() {
        emit(frame, waiting, &mut encoder)?;
        written += 1;
    }
    let mut writer = encoder.into_inner().context("failed to finish the GIF")?;
    writer.flush()?;
    Ok(written)
}

fn video_to_gif(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let (start, end) = window(args, &clip)?;
    super::common::check_output_ext(args, &["gif"])?;
    let target = output::target(args, Some(&input), "video", "", "gif");
    if same_file(&input, &target) {
        return Err(invalid("`output` must not be the input file"));
    }
    let fps = args.f64("fps")?;
    let animation = collect_animation(&clip, start, end, fps, args.usize("width")?)?;
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let speed = args.f64("speed")?;
    let frames = write_gif(
        &animation,
        &target,
        args.usize("colors")?,
        args.str("dither")? == "floyd-steinberg",
        speed,
        args.int("loops")? as u16,
    )
    .inspect_err(|_| drop(fs::remove_file(&target)))?;
    Ok(Output::written(
        &[target],
        json!({
            "frames": frames,
            "width": animation.width,
            "height": animation.height,
            "start": round3(start),
            "duration": round3((end - start) / speed),
            "fps": fps,
        }),
    ))
}

fn webp_bitstream(image: &RgbImage) -> Result<Vec<u8>> {
    let file = encode_image(image, "webp", 100)?;
    let mut position = 12;
    while position + 8 <= file.len() {
        let kind = &file[position..position + 4];
        let size = u32::from_le_bytes([
            file[position + 4],
            file[position + 5],
            file[position + 6],
            file[position + 7],
        ]) as usize;
        let end = position + 8 + size;
        if end > file.len() {
            break;
        }
        if kind == b"VP8L" || kind == b"VP8 " {
            let mut bitstream = file[position..end].to_vec();
            if size % 2 == 1 {
                bitstream.push(0);
            }
            return Ok(bitstream);
        }
        position = end + (size & 1);
    }
    Err(anyhow!(
        "internal error: the WebP encoder wrote no image data"
    ))
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&kind);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

fn u24(value: usize) -> [u8; 3] {
    let bytes = (value as u32).to_le_bytes();
    [bytes[0], bytes[1], bytes[2]]
}

pub fn write_webp(animation: &Animation, path: &Path, loops: u16) -> Result<usize> {
    let (width, height) = (animation.width, animation.height);
    let mut body = b"WEBP".to_vec();
    let mut header = vec![0x02, 0, 0, 0];
    header.extend_from_slice(&u24(width - 1));
    header.extend_from_slice(&u24(height - 1));
    chunk(&mut body, *b"VP8X", &header);
    let mut anim = vec![0, 0, 0, 0];
    anim.extend_from_slice(&loops.to_le_bytes());
    chunk(&mut body, *b"ANIM", &anim);
    let mut previous: Option<&RgbImage> = None;
    let mut pending: Option<(Vec<u8>, f64)> = None;
    let mut written = 0usize;
    let mut clock_ms = 0i64;
    let mut elapsed = 0.0f64;
    let mut flush = |frame: Vec<u8>, length: f64, body: &mut Vec<u8>| {
        elapsed += length;
        let until = (elapsed * 1000.0).round() as i64;
        let duration = (until - clock_ms).clamp(1, 0xff_ffff);
        clock_ms += duration;
        let mut frame = frame;
        frame[12..15].copy_from_slice(&u24(duration as usize));
        chunk(body, *b"ANMF", &frame);
    };
    for (image, length) in &animation.frames {
        let region = match previous {
            None => Some((0, 0, width - 1, height - 1)),
            Some(before) => {
                let mut bounds: Option<(usize, usize, usize, usize)> = None;
                for (at, (a, b)) in image
                    .as_raw()
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(before.as_raw().as_chunks::<3>().0)
                    .enumerate()
                {
                    if changed(a, b, 0) {
                        let (x, y) = (at % width, at / width);
                        bounds = Some(match bounds {
                            None => (x, y, x, y),
                            Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                        });
                    }
                }
                bounds
            }
        };
        let Some((x0, y0, x1, y1)) = region else {
            if let Some((_, waiting)) = pending.as_mut() {
                *waiting += length;
            }
            continue;
        };
        let (x0, y0) = (x0 & !1, y0 & !1);
        let part = image::imageops::crop_imm(
            image,
            x0 as u32,
            y0 as u32,
            (x1 - x0 + 1) as u32,
            (y1 - y0 + 1) as u32,
        )
        .to_image();
        let mut frame = Vec::new();
        frame.extend_from_slice(&u24(x0 / 2));
        frame.extend_from_slice(&u24(y0 / 2));
        frame.extend_from_slice(&u24(part.width() as usize - 1));
        frame.extend_from_slice(&u24(part.height() as usize - 1));
        frame.extend_from_slice(&u24(0));
        frame.push(0x02);
        frame.extend_from_slice(&webp_bitstream(&part)?);
        if let Some((ready, waiting)) = pending.take() {
            flush(ready, waiting, &mut body);
            written += 1;
        }
        pending = Some((frame, *length));
        previous = Some(image);
    }
    if let Some((ready, waiting)) = pending.take() {
        flush(ready, waiting, &mut body);
        written += 1;
    }
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend_from_slice(&body);
    output::write(path, &file)?;
    Ok(written)
}
