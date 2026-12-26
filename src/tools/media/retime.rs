use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use image::{Rgba, RgbaImage, imageops};
use serde_json::json;

use super::common::{check_output_ext, invalid, same_file, unsupported};
use super::decode::Source;
use super::encode::Writer;
use super::h264::{
    self, Clip, Frames, Parts, Picture, Settings, encode_pictures, write_movie, write_timed,
};
use super::mp4::{self, OutTrack};
use super::out_codec::{tone_mapped, with_warning};
use super::overlay::Overlay;
use super::reencode::{
    AUDIO, Geometry, HDR_CODEC, QUALITY, SPEED, container, even, finish, qp_of, reencode,
};
use super::soundtrack::{Temp, aac_track, spec};
use super::video::{VIDEO, VIDEO_OUT, copied_ftyp, remux};
use super::wide_ops::{Op, Ops, Picks};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, file, float, int, short};
use crate::tools::image::text_draw::{Align, Face, dilate, paint, render, wrap};
use crate::{aliases, examples, params};

const BITRATE: Param = int(
    "bitrate",
    "AAC bitrate in kbps for re-encoded audio",
    32,
    320,
)
.default("160");
const JOB_BUDGET: usize = 1 << 30;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-watermark",
            Category::Media,
            "Burn a text or image watermark into every frame of a video, re-encoded as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, where white is drawn at SDR white rather than at peak brightness",
            params![
                VIDEO,
                short("text", "Watermark text").optional(),
                file("image", "Watermark image, such as a logo with transparency").optional(),
                choice("position", "Where the watermark sits", &["bottom-right", "bottom-left", "top-right", "top-left", "center"]).default("bottom-right"),
                float("size", "Size in percent: text height of the frame height (default 5), or image width of the frame width (default 20)", 1.0, 100.0).optional(),
                float("opacity", "Opacity from 0 to 1", 0.05, 1.0).default("0.8"),
                short("color", "Text color").default("#FFFFFF"),
                choice("weight", "Text weight", &["bold", "regular"]).default("bold"),
                HDR_CODEC,
                QUALITY,
                SPEED,
                AUDIO,
                VIDEO_OUT,
            ],
            video_watermark,
        )
        .examples(examples![
            example("Stamp a label in the corner", r##"{"input":"{h264}","text":"Kimoyo","output":"{out}/marked.mp4"}"##).expect("watermark: text"),
            example("Put a logo in the top left corner", r##"{"input":"{h264}","image":"{alpha}","position":"top-left","output":"{out}/logo.mp4"}"##).expect("watermark: image"),
        ])
        .writes()
        .aliases(aliases![
            alias("watermark-video", "Burn a watermark into a video"),
            alias("video-logo", "Put a logo on a video"),
        ]),
        Tool::new(
            "video-reverse",
            Category::Media,
            "Play a video backwards, re-encoded to H.264 MP4, with its sound reversed too; an HDR (PQ or HLG) picture is tone-mapped to SDR (BT.709)",
            params![
                VIDEO,
                choice("audio", "reverse plays the sound backwards as well; drop removes it", &["reverse", "drop"]).default("reverse"),
                QUALITY,
                SPEED,
                BITRATE,
                VIDEO_OUT,
            ],
            video_reverse,
        )
        .examples(examples![
            example("Play a clip backwards", r##"{"input":"{h264}","output":"{out}/backwards.mp4"}"##).expect("reversed: true"),
        ])
        .writes()
        .aliases(aliases![
            alias("reverse-video", "Play a video backwards"),
            alias("rewind-video", "Make a rewind effect from a clip"),
        ]),
        Tool::new(
            "video-fps",
            Category::Media,
            "Change a video's frame rate by repeating or dropping frames, keeping its length and sound; the video is re-encoded as H.264, with an HDR (PQ or HLG) picture tone-mapped to SDR (BT.709)",
            params![
                VIDEO,
                float("fps", "New frame rate", 1.0, 120.0),
                QUALITY,
                SPEED,
                AUDIO,
                VIDEO_OUT,
            ],
            video_fps,
        )
        .examples(examples![
            example("Bring a clip to 12 fps", r##"{"input":"{h264}","fps":12,"output":"{out}/12fps.mp4"}"##).expect("fps: 12"),
        ])
        .writes()
        .aliases(aliases![
            alias("change-frame-rate", "Convert a video to another frame rate"),
            alias("video-frame-rate", "Set a video's frames per second"),
        ]),
    ]
}

fn scaled_to(clip: &Clip, (width, height): (usize, usize)) -> Ops {
    Ops::new()
        .then(Op::Limit(clip.color))
        .then(Op::Scale(width, height))
}

fn frame_size(clip: &Clip) -> (usize, usize) {
    (
        even(clip.width as f64).min(clip.width & !1).max(2),
        even(clip.height as f64).min(clip.height & !1).max(2),
    )
}

fn text_mark(args: &Args, text: &str, frame: (usize, usize)) -> Result<RgbaImage> {
    let font = if args.str("weight")? == "regular" {
        Face::Regular.font()?
    } else {
        Face::Bold.font()?
    };
    let percent = args.opt_f64("size").unwrap_or(5.0);
    let size = (frame.1 as f64 * percent / 100.0).max(8.0) as f32;
    let lines = wrap(&font, size, text, Some(frame.0 as f32 * 0.9));
    let fill = render(&font, size, &lines, Align::Left);
    let radius = ((size / 14.0).round() as u32).max(1);
    let outline = dilate(&fill, radius);
    let color = csscolorparser::parse(args.str("color")?)
        .map_err(|_| invalid("`color` is not a CSS color; try #ffffff or white"))?
        .to_rgba8();
    let mut canvas = RgbaImage::new(outline.width, outline.height);
    paint(&mut canvas, &outline, 0, 0, Rgba([0, 0, 0, 255]), 0.55);
    paint(
        &mut canvas,
        &fill,
        i64::from(radius),
        i64::from(radius),
        Rgba(color),
        1.0,
    );
    Ok(canvas)
}

fn image_mark(args: &Args, path: &Path, frame: (usize, usize)) -> Result<RgbaImage> {
    let logo = crate::tools::image::load(path)?.to_rgba8();
    let percent = args.opt_f64("size").unwrap_or(20.0);
    let width = ((frame.0 as f64 * percent / 100.0).round() as u32).clamp(2, frame.0 as u32);
    let height = ((f64::from(logo.height()) * f64::from(width) / f64::from(logo.width())).round()
        as u32)
        .clamp(2, frame.1 as u32);
    Ok(imageops::resize(
        &logo,
        width,
        height,
        imageops::FilterType::Lanczos3,
    ))
}

fn place(position: &str, frame: (usize, usize), mark: (usize, usize)) -> (usize, usize) {
    let margin = (frame.0.min(frame.1) as f64 * 0.03).round() as usize;
    let right = frame.0.saturating_sub(mark.0 + margin);
    let bottom = frame.1.saturating_sub(mark.1 + margin);
    match position {
        "top-left" => (margin, margin),
        "top-right" => (right, margin),
        "bottom-left" => (margin, bottom),
        "center" => (
            frame.0.saturating_sub(mark.0) / 2,
            frame.1.saturating_sub(mark.1) / 2,
        ),
        _ => (right, bottom),
    }
}

fn video_watermark(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let text = args.opt_str("text").map(str::to_owned);
    let logo = args.opt_path("image");
    if text.is_some() == logo.is_some() {
        return Err(invalid("give either `text` or `image`"));
    }
    let clip = Clip::open(&input)?;
    let frame = frame_size(&clip);
    let mark = match (&text, &logo) {
        (Some(text), _) => text_mark(args, text, frame)?,
        (None, Some(path)) => image_mark(args, path, frame)?,
        (None, None) => return Err(invalid("give either `text` or `image`")),
    };
    let size = (mark.width() as usize, mark.height() as usize);
    let (x, y) = place(args.str("position")?, frame, size);
    let opacity = args.f64("opacity")? as f32;
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: None,
        tone: None,
        captions: None,
        denoise: None,
        width: frame.0,
        height: frame.1,
        overlay: Some(Arc::new(Overlay::new(&mark, x, y, opacity))),
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    let mut output = finish(reencode(
        args,
        &clip,
        &geometry,
        "watermarked",
        (qp, 0),
        &format,
    ))?;
    if let Some(object) = output.data.as_object_mut() {
        drop(object.insert(
            "watermark".to_owned(),
            json!(if text.is_some() { "text" } else { "image" }),
        ));
        drop(object.insert("mark_width".to_owned(), json!(size.0)));
        drop(object.insert("mark_height".to_owned(), json!(size.1)));
    }
    output.text.push_str(&format!(
        "\nwatermark: {}",
        if text.is_some() { "text" } else { "image" }
    ));
    Ok(output)
}

fn settings(args: &Args, clip: &Clip, size: (usize, usize), fps: f64) -> Result<Settings> {
    Ok(Settings {
        width: size.0,
        height: size.1,
        qp: qp_of(args.str("quality")?),
        bitrate: 0,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset(args.str("speed")?),
        fps: if fps > 0.0 { fps } else { clip.fps() },
        hardware: h264::hardware(args.str("speed")?, size.0, size.1),
        codec: super::out_codec::Codec::H264,
        depth: 8,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    })
}

fn target(args: &Args, input: &Path, suffix: &str) -> Result<std::path::PathBuf> {
    check_output_ext(args, &["mp4", "mov", "m4v"])?;
    let path = output::target(args, Some(input), "video", suffix, "mp4");
    if same_file(input, &path) {
        return Err(invalid("`output` must not be the input file"));
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    Ok(path)
}

fn reversed_audio(input: &Path, args: &Args, temp: &Temp, length: f64) -> Result<bool> {
    let Ok(mut source) = Source::open(input) else {
        return Ok(false);
    };
    let spool_path = temp.0.with_extension("raw");
    let spool = Temp(spool_path.clone());
    let mut frames = 0u64;
    {
        let mut out = BufWriter::new(
            File::create(&spool.0)
                .with_context(|| format!("failed to create {}", spool.0.display()))?,
        );
        while let Some(block) = source.next_block()? {
            for sample in block {
                out.write_all(&sample.to_le_bytes())?;
            }
            frames += (block.len() / source.channels) as u64;
        }
        out.flush()?;
    }
    let frames = frames.min((length * f64::from(source.rate)).round() as u64);
    if frames == 0 {
        return Ok(false);
    }
    let channels = source.channels;
    let mut writer = Writer::create(&temp.0, spec(args)?, source.rate, channels)?;
    let mut reader = BufReader::new(File::open(&spool.0)?);
    let chunk = 65_536u64;
    let mut end = frames;
    let mut bytes = Vec::new();
    let mut block = Vec::new();
    while end > 0 {
        let start = end.saturating_sub(chunk);
        let count = (end - start) as usize * channels;
        reader.seek(SeekFrom::Start(start * channels as u64 * 4))?;
        bytes.resize(count * 4, 0);
        reader.read_exact(&mut bytes)?;
        block.clear();
        for frame in bytes.chunks_exact(4 * channels).rev() {
            for sample in frame.as_chunks::<4>().0 {
                block.push(f32::from_le_bytes(*sample));
            }
        }
        writer.write(&block)?;
        end = start;
    }
    writer.finish()?;
    Ok(true)
}

fn video_reverse(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let path = target(args, &input, "reversed")?;
    let size = frame_size(&clip);
    let jobs = clip.range_jobs(&clip.order, clip.order.len().max(1), false)?;
    let frame_bytes = size.0 * size.1 * 3 / 2;
    let largest = jobs.iter().map(|job| job.emit.len()).max().unwrap_or(0);
    if largest * frame_bytes > JOB_BUDGET {
        return Err(unsupported(format!(
            "keyframes are {largest} frames apart, too far to reverse in memory; re-encode with video-converter first to add keyframes"
        )));
    }
    let workers = clip
        .workers(jobs.len(), size)
        .min((2 * JOB_BUDGET / (largest * frame_bytes).max(1)).max(1));
    let video_only = path.with_extension("kimoyo-video.mp4");
    let video_temp = Temp(video_only.clone());
    let parts = Parts::new(&video_only, jobs.len());
    let warning = tone_mapped(&clip, "H.264");
    let clip = clip.encoded_at(8);
    let encode = settings(args, &clip, size, 0.0)?;
    let ops = scaled_to(&clip, size);
    let shape = move |picture: Picture| ops.apply(picture);
    let mut segments = clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
        let mut pictures = Vec::new();
        while let Some(frame) = frames.next()? {
            pictures.push(frame);
        }
        let mut backwards = pictures.into_iter().rev();
        encode_pictures(
            &mut || Ok(backwards.next()),
            &encode,
            parts.path(index)?,
            &shape,
        )
    })?;
    segments.reverse();
    let rank: std::collections::HashMap<usize, usize> = clip
        .order
        .iter()
        .enumerate()
        .map(|(rank, &sample)| (sample, rank))
        .collect();
    let mut ascending = clip.order.iter();
    for segment in &mut segments {
        let mut shown: Vec<usize> = (0..segment.samples.len()).collect();
        shown.sort_by_key(|&position| {
            std::cmp::Reverse(rank.get(&segment.samples[position].2).copied())
        });
        for position in shown {
            segment.samples[position].2 = *ascending
                .next()
                .context("internal error: more encoded frames than source frames")?;
        }
    }
    let mov = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mov"));
    let written = write_movie(&clip, &segments, size, Vec::new(), &video_only, mov)?;
    drop(parts);
    let audio_temp = Temp::near(&path);
    let with_audio = args.str("audio")? == "reverse"
        && reversed_audio(&input, args, &audio_temp, written.duration)?;
    let movie = mp4::read(&video_only)?;
    let mut tracks: Vec<OutTrack> = movie.tracks.iter().map(OutTrack::from_track).collect();
    if with_audio {
        tracks.push(aac_track(&audio_temp.0, 1, 2, movie.timescale)?);
        remux(
            &[&video_only, &audio_temp.0],
            &path,
            &movie,
            copied_ftyp(&movie, &path),
            &tracks,
            &[],
        )?;
    } else {
        fs::rename(&video_only, &path)
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    drop(video_temp);
    Ok(Output::written(
        &[path],
        with_warning(
            json!({
                "frames": written.frames,
                "duration": (written.duration * 1000.0).round() / 1000.0,
                "width": written.width,
                "height": written.height,
                "audio": if with_audio { "reversed" } else { "none" },
                "reversed": true,
            }),
            warning,
        ),
    ))
}

fn video_fps(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let rate = args.f64("fps")?;
    let clip = Clip::open(&input)?;
    let format = container(args, &clip, None)?;
    if format != "mp4" && format != "mov" {
        return Err(invalid("video-fps writes MP4 or MOV"));
    }
    let mov = format == "mov";
    let path = output::target(args, Some(&input), "video", &format!("{rate}fps"), &format);
    if same_file(&input, &path) {
        return Err(invalid("`output` must not be the input file"));
    }
    let start = clip.first_pts();
    let length = clip.duration();
    let count = ((length * rate).round() as usize).max(1);
    let times: Vec<f64> = clip.order.iter().map(|index| clip.pts[*index]).collect();
    let mut wanted: HashMap<usize, Vec<usize>> = HashMap::new();
    for slot in 0..count {
        let at = start + slot as f64 / rate + 1e-6;
        let position = times.partition_point(|time| *time <= at).max(1) - 1;
        wanted.entry(clip.order[position]).or_default().push(slot);
    }
    let size = frame_size(&clip);
    let (jobs, workers) = clip.segments(0, size)?;
    let parts = Parts::new(&path, jobs.len());
    let warning = tone_mapped(&clip, "H.264");
    let clip = clip.encoded_at(8);
    let encode = settings(args, &clip, size, rate)?;
    let ops = scaled_to(&clip, size);
    let shape = move |picture: Picture| ops.apply(picture);
    let segments = clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
        let mut picks = Picks::new(&wanted);
        let mut next = || picks.next(&mut || frames.next());
        encode_pictures(&mut next, &encode, parts.path(index)?, &shape)
    })?;
    let audio = if args.str("audio")? == "keep" {
        h264::audio_tracks(&clip, mov)?
    } else {
        Vec::new()
    };
    let step = 1.0 / rate;
    let written = write_timed(
        &clip,
        &segments,
        size,
        audio,
        &path,
        mov,
        &h264::Timing {
            timescale: None,
            at: &|slot| (start + slot as f64 * step, step),
        },
    )?;
    drop(parts);
    Ok(Output::written(
        &[path],
        with_warning(
            json!({
                "fps": rate,
                "source_fps": (clip.fps() * 1000.0).round() / 1000.0,
                "frames": written.frames,
                "source_frames": clip.order.len(),
                "duration": (written.duration * 1000.0).round() / 1000.0,
                "width": written.width,
                "height": written.height,
            }),
            warning,
        ),
    ))
}

#[cfg(test)]
#[path = "retime_tests.rs"]
mod tests;

#[cfg(test)]
mod placement {
    use super::place;

    #[test]
    fn marks_sit_inside_the_frame_with_a_margin() {
        assert_eq!(place("bottom-right", (200, 100), (40, 20)), (157, 77));
        assert_eq!(place("top-left", (200, 100), (40, 20)), (3, 3));
        assert_eq!(place("center", (200, 100), (40, 20)), (80, 40));
        assert_eq!(place("bottom-left", (200, 100), (300, 300)), (3, 0));
    }
}
