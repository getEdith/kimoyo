use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};
use image::{Rgb, RgbImage};
use serde_json::json;

use super::common::{invalid, same_file, seconds, unsupported};
use super::decode::Source;
use super::dsp::{Chain, Channels, Gain, Mapping, Resample, Stage, db_to_gain};
use super::encode::{Container, Depth, Spec, Writer};
use super::frame_encoder::{FrameEncoder, write_mp4};
use super::h264::Picture;
use super::lossy::Codec;
use super::mp4::{self, Movie, OutTrack, Track};
use super::video::{
    VIDEO, VIDEO_EXTS, VIDEO_OUT, copied_ftyp, input_ext, open_movie, remux, video_target,
};
use super::waveform::{Style, Wave, Waveform};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, file, flag, float, int, short};
use crate::{aliases, examples, params};

const BITRATE: Param =
    int("bitrate", "AAC bitrate in kbps for the new audio", 32, 320).default("160");
const WIDTH_MAX: usize = 3840;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-volume",
            Category::Media,
            "Make a video's sound louder or quieter; the picture is copied and the audio re-encoded to AAC",
            params![
                VIDEO,
                choice("mode", "adjust changes the sound by `volume_db`; normalize evens it out to `target_lufs`", &["adjust", "normalize"]).default("adjust"),
                float("volume_db", "Gain in dB; negative is quieter, positive is louder (adjust mode)", -60.0, 30.0).default("0"),
                float("target_lufs", "Loudness to reach in LUFS (normalize mode)", -40.0, -5.0).default("-16"),
                BITRATE,
                VIDEO_OUT,
            ],
            video_volume,
        )
        .examples(examples![
            example("Turn the sound down", r##"{"input":"{video}","volume_db":-6,"output":"{out}/quiet.mov"}"##).expect("volume_db: -6"),
        ])
        .writes()
        .aliases(aliases![
            alias("video-louder", "Make a video's sound louder").preset(&[("volume_db", "6")]),
            alias("normalize-video-audio", "Even out a video's loudness").preset(&[("mode", "normalize")]),
            alias("video-quieter", "Make a video's sound quieter").preset(&[("volume_db", "-6")]),
        ]),
        Tool::new(
            "video-add-audio",
            Category::Media,
            "Put an audio file on a video, replacing its sound or mixed with it; the picture is copied",
            params![
                VIDEO,
                file("audio", "Audio file to add").streamed(),
                choice("mode", "replace drops the video's own sound; mix plays both together", &["replace", "mix"]).default("replace"),
                float("audio_volume_db", "Gain for the added audio in dB", -60.0, 30.0).default("0"),
                float("video_volume_db", "Gain for the video's own sound in dB (mix mode)", -60.0, 30.0).default("0"),
                flag("loop", "Repeat the added audio until the video ends"),
                float("fade_out", "Fade the added audio out over this many seconds at the end", 0.0, 60.0).default("0"),
                BITRATE,
                VIDEO_OUT,
            ],
            video_add_audio,
        )
        .examples(examples![
            example("Replace the soundtrack", r##"{"input":"{h264}","audio":"{wav}","output":"{out}/scored.mp4"}"##).expect("mode: replace"),
        ])
        .writes()
        .aliases(aliases![
            alias("add-music-to-video", "Put music on a video"),
            alias("replace-video-audio", "Swap a video's soundtrack").preset(&[("mode", "replace")]),
            alias("mix-audio-into-video", "Mix music under a video's own sound").preset(&[("mode", "mix")]),
        ]),
        Tool::new(
            "audio-to-video",
            Category::Media,
            "Turn an audio file into an MP4 video with a still picture or a moving waveform",
            params![
                file("input", "Audio file").pos().streamed(),
                file("image", "Picture to show for the whole video; without it the video shows a moving waveform").optional(),
                int("width", "Video width in pixels; a picture keeps its shape within it", 64, WIDTH_MAX as i64).default("1280"),
                int("height", "Video height in pixels; a picture is fitted inside width x height with black bars, and a waveform video defaults to 16:9", 64, WIDTH_MAX as i64).optional(),
                int("fps", "Frames per second; defaults to 2 with a picture and 25 for a waveform", 1, 60).optional(),
                choice("wave", "bars draws a centred bar per column like FFmpeg's showwaves cline mode; line draws the sound as a line", &["bars", "line"]).default("bars"),
                short("color", "Waveform color, any CSS color").len(3, 40).default("#D97757"),
                short("background", "Color behind the waveform, any CSS color").len(3, 40).default("#111114"),
                BITRATE,
                VIDEO_OUT,
            ],
            audio_to_video,
        )
        .examples(examples![
            example("Make a video from a song and a cover", r##"{"input":"{wav}","image":"{image}","output":"{out}/song.mp4"}"##).expect("fps: 2"),
            example("A moving waveform for a podcast clip", r##"{"input":"{wav}","width":1280,"height":720,"color":"#D97757","output":"{out}/wave.mp4"}"##).expect("style: waveform"),
        ])
        .writes()
        .aliases(aliases![
            alias("audio-to-mp4", "Make an MP4 from audio and a picture"),
            alias("podcast-to-video", "Turn an episode into a video with cover art"),
            alias("audio-waveform-video", "Turn audio into a video of its moving waveform"),
        ]),
    ]
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) struct Temp(pub PathBuf);

impl Temp {
    pub(super) fn near(target: &Path) -> Self {
        let folder = target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let index = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        Self(folder.join(format!(".kimoyo-audio-{}-{index}.m4a", std::process::id())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        drop(fs::remove_file(&self.0));
    }
}

pub(super) fn spec(args: &Args) -> Result<Spec> {
    Ok(Spec {
        container: Container::Lossy(Codec::M4a),
        depth: Depth::I16,
        kbps: Some(args.uint("bitrate")?),
    })
}

pub(super) fn next_id(movie: &Movie) -> u32 {
    movie.tracks.iter().map(|track| track.id).max().unwrap_or(0) + 1
}

pub(super) fn aac_track(m4a: &Path, source: usize, id: u32, timescale: u32) -> Result<OutTrack> {
    let movie = mp4::read(m4a)?;
    let track = movie
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .context("the encoded audio has no track")?;
    let mut out = OutTrack::from_track(track);
    for sample in &mut out.samples {
        sample.offset = mp4::from_source(source, sample.offset);
    }
    for (duration, _) in &mut out.edits {
        *duration = mp4::scale(*duration, movie.timescale, timescale);
    }
    mp4::set_track_id(&mut out.node, id);
    Ok(out)
}

pub(super) fn picture_tracks(movie: &Movie) -> Vec<OutTrack> {
    movie
        .tracks
        .iter()
        .filter(|track| !track.is_audio() && !track.samples.is_empty())
        .map(OutTrack::from_track)
        .collect()
}

fn video_seconds(movie: &Movie) -> f64 {
    movie
        .tracks
        .iter()
        .filter(|track| track.is_video() && !track.samples.is_empty())
        .map(|track| track.presented_seconds(movie.timescale))
        .fold(0.0, f64::max)
}

fn has_video(movie: &Movie) -> bool {
    movie
        .tracks
        .iter()
        .any(|track| track.is_video() && !track.samples.is_empty())
}

pub(super) fn finish_movie(input: &Path, movie: &Movie, audio: &Temp, path: &Path) -> Result<()> {
    let mut tracks = picture_tracks(movie);
    tracks.push(aac_track(&audio.0, 1, next_id(movie), movie.timescale)?);
    remux(
        &[input, &audio.0],
        path,
        movie,
        copied_ftyp(movie, path),
        &tracks,
        &[],
    )
}

fn video_volume(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let movie = open_movie(&input)?;
    if !has_video(&movie) {
        return Err(unsupported(
            "the file has no video track; use audio-volume for audio",
        ));
    }
    if !movie.tracks.iter().any(Track::is_audio) {
        return Err(unsupported("This video has no sound."));
    }
    let ext = input_ext(&input);
    let path = video_target(args, &input, "volume", &ext, &VIDEO_EXTS)?;
    if same_file(&input, &path) {
        return Err(invalid("`output` must not be the input"));
    }
    let gain = if args.str("mode")? == "normalize" {
        let target = args.f64("target_lufs")?;
        let measured = super::edit::measure(&mut Source::open(&input)?, true)?;
        let headroom = if measured.peak > 0.0 {
            -1.5 - 20.0 * measured.peak.log10()
        } else {
            0.0
        };
        measured
            .loudness
            .filter(|lufs| lufs.is_finite() && measured.peak > 0.0)
            .map_or(0.0_f64.min(headroom), |lufs| (target - lufs).min(headroom))
    } else {
        args.f64("volume_db")?
    };
    let mut source = Source::open(&input)?;
    let temp = Temp::near(&path);
    let mut writer = Writer::create(&temp.0, spec(args)?, source.rate, source.channels)?;
    let mut chain = Chain::new(vec![Box::new(Gain(db_to_gain(gain) as f32))]);
    while let Some(block) = source.next_block()? {
        writer.write(chain.push(block)?)?;
    }
    writer.write(chain.finish()?)?;
    let summary = writer.finish()?;
    finish_movie(&input, &movie, &temp, &path)?;
    Ok(Output::written(
        &[path],
        json!({
            "mode": args.str("mode")?,
            "volume_db": (gain * 100.0).round() / 100.0,
            "audio_codec": "AAC",
            "peak_dbfs": peak_db(summary.peak),
            "re_encoded": "audio",
        }),
    ))
}

fn peak_db(peak: f32) -> f64 {
    if peak <= 0.0 {
        return -120.0;
    }
    (20.0 * f64::from(peak).log10() * 10.0).round() / 10.0
}

fn conform(
    from_channels: usize,
    from_rate: u32,
    channels: usize,
    rate: u32,
    gain: f32,
) -> Result<Chain> {
    let mut stages: Vec<Box<dyn Stage>> = Vec::new();
    if from_channels != channels {
        let mapping = if from_channels > channels {
            Mapping::Mix
        } else {
            Mapping::Duplicate
        };
        stages.push(Box::new(Channels::new(from_channels, channels, mapping)));
    }
    if from_rate != rate {
        stages.push(Box::new(Resample::new(
            channels,
            f64::from(rate) / f64::from(from_rate),
        )?));
    }
    stages.push(Box::new(Gain(gain)));
    Ok(Chain::new(stages))
}

struct Feed {
    path: PathBuf,
    source: Source,
    chain: Chain,
    queue: VecDeque<f32>,
    ended: bool,
    repeat: bool,
    target: (usize, u32, f32),
    produced: bool,
    delivered: usize,
}

impl Feed {
    fn fill(&mut self, wanted: usize) -> Result<()> {
        while self.queue.len() < wanted && !self.ended {
            if let Some(block) = self.source.next_block()? {
                let processed = self.chain.push(block)?;
                self.produced |= !processed.is_empty();
                self.queue.extend(processed.iter().copied());
            } else {
                let rest = self.chain.finish()?;
                self.produced |= !rest.is_empty();
                self.queue.extend(rest.iter().copied());
                if self.repeat && self.produced {
                    self.produced = false;
                    self.source = Source::open(&self.path)?;
                    let (channels, rate, gain) = self.target;
                    self.chain =
                        conform(self.source.channels, self.source.rate, channels, rate, gain)?;
                } else {
                    self.ended = true;
                }
            }
        }
        Ok(())
    }

    fn take(&mut self, count: usize, out: &mut Vec<f32>) -> Result<()> {
        self.fill(count)?;
        let available = count.min(self.queue.len());
        self.delivered += available;
        out.extend(self.queue.drain(..available));
        out.resize(out.len() + count - available, 0.0);
        Ok(())
    }
}

fn video_add_audio(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let audio = args.path("audio")?;
    let movie = open_movie(&input)?;
    if !has_video(&movie) {
        return Err(unsupported(
            "This file has no picture; video-add-audio needs a video.",
        ));
    }
    let ext = input_ext(&input);
    let path = video_target(args, &input, "with-audio", &ext, &VIDEO_EXTS)?;
    if same_file(&input, &path) || same_file(&audio, &path) {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let added_gain = db_to_gain(args.f64("audio_volume_db")?) as f32;
    let own_gain = db_to_gain(args.f64("video_volume_db")?) as f32;
    let mixing = args.str("mode")? == "mix" && movie.tracks.iter().any(Track::is_audio);
    let added = Source::open(&audio)?;
    let own = if mixing {
        Some(Source::open(&input)?)
    } else {
        None
    };
    let (rate, channels) = own
        .as_ref()
        .map_or((added.rate, added.channels), |own| (own.rate, own.channels));
    let length = video_seconds(&movie);
    let total = (length * f64::from(rate)).round() as usize * channels;
    let mut feed = Feed {
        path: audio.clone(),
        chain: conform(added.channels, added.rate, channels, rate, added_gain)?,
        source: added,
        queue: VecDeque::new(),
        ended: false,
        repeat: args.bool("loop"),
        target: (channels, rate, added_gain),
        produced: false,
        delivered: 0,
    };
    let fade = (args.f64("fade_out")? * f64::from(rate)).round() as usize * channels;
    let fade_from = total.saturating_sub(fade);
    let temp = Temp::near(&path);
    let mut writer = Writer::create(&temp.0, spec(args)?, rate, channels)?;
    let mut written = 0usize;
    let mut block = Vec::new();
    if let Some(mut own) = own {
        let mut own_chain = Chain::new(vec![Box::new(Gain(own_gain))]);
        let mut own_ended = false;
        while written < total {
            let mine = if own_ended {
                None
            } else if let Some(raw) = own.next_block()? {
                Some(own_chain.push(raw)?.to_vec())
            } else {
                own_ended = true;
                None
            };
            let mine = mine.unwrap_or_else(|| vec![0.0; (4096 * channels).min(total - written)]);
            let count = mine.len().min(total - written);
            block.clear();
            feed.take(count, &mut block)?;
            fade_tail(&mut block, written, fade_from, fade, channels);
            for (sum, sample) in block.iter_mut().zip(&mine[..count]) {
                *sum += sample;
            }
            writer.write(&block)?;
            written += count;
        }
    } else {
        let step = 4096 * channels;
        while written < total {
            let count = step.min(total - written);
            block.clear();
            feed.take(count, &mut block)?;
            fade_tail(&mut block, written, fade_from, fade, channels);
            writer.write(&block)?;
            written += count;
        }
    }
    let summary = writer.finish()?;
    if feed.delivered == 0 {
        return Err(unsupported(format!(
            "{} has no sound to add",
            audio.display()
        )));
    }
    finish_movie(&input, &movie, &temp, &path)?;
    Ok(Output::written(
        &[path],
        json!({
            "mode": if mixing { "mix" } else { "replace" },
            "looped": args.bool("loop"),
            "duration": seconds(length),
            "audio_seconds": seconds(summary.frames as f64 / f64::from(summary.rate)),
            "peak_dbfs": peak_db(summary.peak),
            "re_encoded": "audio",
        }),
    ))
}

fn fade_tail(block: &mut [f32], start: usize, from: usize, length: usize, channels: usize) {
    if length == 0 {
        return;
    }
    for (offset, sample) in block.iter_mut().enumerate() {
        let at = start + offset;
        if at >= from {
            let frame = (at - from) / channels;
            let frames = (length / channels).max(1);
            *sample *= 1.0 - (frame as f32 / frames as f32).min(1.0);
        }
    }
}

pub(super) fn planes(image: &RgbImage) -> Picture {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut y = vec![0u8; width * height];
    let (chroma_w, chroma_h) = (width.div_ceil(2), height.div_ceil(2));
    let mut u = vec![0u8; chroma_w * chroma_h];
    let mut v = vec![0u8; chroma_w * chroma_h];
    let luma = |r: f32, g: f32, b: f32| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    for row in 0..height {
        for column in 0..width {
            let [r, g, b] = image.get_pixel(column as u32, row as u32).0;
            let value = luma(f32::from(r), f32::from(g), f32::from(b));
            y[row * width + column] =
                (16.0 + value * 219.0 / 255.0).round().clamp(16.0, 235.0) as u8;
        }
    }
    for row in 0..chroma_h {
        for column in 0..chroma_w {
            let mut sum = [0.0f32; 3];
            let mut count = 0.0;
            for dy in 0..2 {
                for dx in 0..2 {
                    let (x, y_at) = (column * 2 + dx, row * 2 + dy);
                    if x < width && y_at < height {
                        let [r, g, b] = image.get_pixel(x as u32, y_at as u32).0;
                        sum[0] += f32::from(r);
                        sum[1] += f32::from(g);
                        sum[2] += f32::from(b);
                        count += 1.0;
                    }
                }
            }
            let (r, g, b) = (sum[0] / count, sum[1] / count, sum[2] / count);
            let value = luma(r, g, b);
            let cb = (b - value) / 1.8556;
            let cr = (r - value) / 1.5748;
            u[row * chroma_w + column] =
                (128.0 + cb * 224.0 / 255.0).round().clamp(16.0, 240.0) as u8;
            v[row * chroma_w + column] =
                (128.0 + cr * 224.0 / 255.0).round().clamp(16.0, 240.0) as u8;
        }
    }
    Picture {
        width,
        height,
        y,
        u,
        v,
    }
}

fn fitted(image: RgbImage, limit: usize) -> RgbImage {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let scale = (limit as f64 / width as f64).min(1.0);
    let even = |value: f64| ((value.round() as usize).max(2) / 2 * 2) as u32;
    let (w, h) = (even(width as f64 * scale), even(height as f64 * scale));
    if (w as usize, h as usize) == (width, height) {
        return image;
    }
    image::imageops::resize(&image, w, h, image::imageops::FilterType::Lanczos3)
}

fn letterboxed(image: &RgbImage, width: usize, height: usize) -> RgbImage {
    let (width, height) = (
        (width / 2 * 2).max(2) as u32,
        (height / 2 * 2).max(2) as u32,
    );
    let scale = (f64::from(width) / f64::from(image.width()))
        .min(f64::from(height) / f64::from(image.height()));
    let (w, h) = (
        ((f64::from(image.width()) * scale).round() as u32).clamp(1, width),
        ((f64::from(image.height()) * scale).round() as u32).clamp(1, height),
    );
    let picture = image::imageops::resize(image, w, h, image::imageops::FilterType::Lanczos3);
    let mut canvas = RgbImage::new(width, height);
    image::imageops::overlay(
        &mut canvas,
        &picture,
        i64::from((width - w) / 2),
        i64::from((height - h) / 2),
    );
    canvas
}

fn audio_to_video(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let picture_path = args.opt_path("image");
    let path = video_target(args, &input, "video", "mp4", &["mp4"])?;
    if same_file(&input, &path)
        || picture_path
            .as_ref()
            .is_some_and(|picture| same_file(picture, &path))
    {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let fps = match args.opt_int("fps") {
        Some(fps) => fps as u32,
        None if picture_path.is_some() => 2,
        None => 25,
    };
    let still = match &picture_path {
        Some(picture_path) => {
            let picture_image = crate::tools::image::load(picture_path)?.to_rgb8();
            let image = match args.opt_int("height") {
                Some(height) => letterboxed(&picture_image, args.usize("width")?, height as usize),
                None => fitted(picture_image, args.usize("width")?),
            };
            Some(planes(&image))
        }
        None => None,
    };
    let (width, height) = if let Some(picture) = &still {
        (picture.width, picture.height)
    } else {
        let width = args.usize("width")? / 2 * 2;
        let height = args
            .opt_int("height")
            .map_or(width * 9 / 16, |height| height as usize);
        (width, (height / 2 * 2).max(2))
    };
    let mut source = Source::open(&input)?;
    let temp = Temp::near(&path);
    let mut writer = Writer::create(&temp.0, spec(args)?, source.rate, source.channels)?;
    let mut encoder = FrameEncoder::new(width, height, fps)?;
    let mut wave = if still.is_some() {
        None
    } else {
        let parse = |key: &str| -> Result<Rgb<u8>> {
            let color = crate::tools::image::parse_color(args.str(key)?)?;
            Ok(Rgb([color[0], color[1], color[2]]))
        };
        let style = Style {
            wave: if args.str("wave")? == "line" {
                Wave::Line
            } else {
                Wave::Bars
            },
            color: parse("color")?,
            background: parse("background")?,
        };
        Some(Waveform::new(
            width,
            height,
            source.rate,
            fps,
            source.channels,
            style,
        ))
    };
    while let Some(block) = source.next_block()? {
        writer.write(block)?;
        if let Some(wave) = &mut wave {
            wave.feed(block, &mut encoder)?;
        }
    }
    let summary = writer.finish()?;
    if summary.frames == 0 {
        return Err(unsupported(format!("{} has no sound", input.display())));
    }
    let length = summary.frames as f64 / f64::from(summary.rate);
    match (&mut wave, &still) {
        (Some(wave), _) => wave.finish(summary.frames, &mut encoder)?,
        (None, Some(picture)) => {
            let frames = (length * f64::from(fps)).ceil().max(1.0) as usize;
            let tracker = crate::progress::Tracker::new(frames as u64, "frames");
            for _ in 0..frames {
                encoder.push(picture)?;
                tracker.advance(1)?;
            }
        }
        (None, None) => {}
    }
    let frames = encoder.frames();
    let (video, data) = encoder.finish(length)?;
    write_mp4(&path, video, &data, Some(&temp.0))?;
    Ok(Output::written(
        &[path],
        json!({
            "duration": seconds(length),
            "width": width,
            "height": height,
            "fps": fps,
            "frames": frames,
            "style": if wave.is_some() { "waveform" } else { "cover" },
        }),
    ))
}

#[cfg(test)]
#[path = "soundtrack_tests.rs"]
pub(crate) mod tests;
