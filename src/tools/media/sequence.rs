use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::arrange::part_folder;
use super::common::{SECONDS_MAX, invalid, same_file, seconds, unsupported};
use super::decode::Source;
use super::encode::{Container, Depth, Spec, Writer};
use super::lossy::Codec;
use super::mp4::{Movie, Track};
use super::soundtrack::{Temp, aac_track, next_id, picture_tracks};
use super::video::{
    VIDEO, VIDEO_EXTS, VIDEO_OUT, concat_tracks, copied_ftyp, cut, input_ext, join, open_movie,
    remux, video_target,
};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, int, list, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-loop",
            Category::Media,
            "Repeat a video several times end to end, losslessly into MP4 or MOV",
            params![
                VIDEO,
                int("count", "How many times the video plays in total", 2, 100).default("2"),
                VIDEO_OUT,
            ],
            video_loop,
        )
        .examples(examples![
            example("Play a clip three times", r##"{"input":"{video}","count":3,"output":"{out}/loop.mov"}"##).expect("loops: 3"),
        ])
        .writes()
        .aliases(aliases![
            alias("loop-video", "Repeat a video several times"),
            alias("repeat-video", "Play a video several times in one file"),
        ]),
        Tool::new(
            "video-split",
            Category::Media,
            "Split a video into parts of a fixed length or a set number of parts, losslessly into MP4 or MOV",
            params![
                VIDEO,
                choice("mode", "time cuts every `segment` seconds; parts cuts into `parts` equal pieces; at cuts at each of `times`", &["time", "parts", "at"]).default("time"),
                float("segment", "Length of each part in seconds (time mode)", 0.1, SECONDS_MAX).default("60"),
                int("parts", "Number of equal parts (parts mode)", 2, 1000).default("2"),
                list("times", "Times to cut at, in seconds or m:ss (at mode)").optional(),
                choice("boundaries", "keyframe starts every part on a keyframe so parts share no frames; exact cuts at the exact times and hides the frames before each start", &["keyframe", "exact"]).default("keyframe"),
                out("Folder for the parts (default: a new folder beside the input)"),
            ],
            video_split,
        )
        .examples(examples![
            example("Cut into one-second parts", r##"{"input":"{video}","segment":1,"output":"{out}/parts"}"##).expect("parts: 3"),
            example("Cut into two equal parts", r##"{"input":"{video}","mode":"parts","parts":2,"output":"{out}/halves"}"##).expect("parts: 2"),
        ])
        .writes()
        .aliases(aliases![
            alias("split-video", "Split a video into parts"),
            alias("video-splitter", "Cut a video into pieces without re-encoding"),
        ]),
    ]
}

fn has_video(movie: &Movie) -> bool {
    movie
        .tracks
        .iter()
        .any(|track| track.is_video() && !track.samples.is_empty())
}

fn video_loop(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let count = args.usize("count")?;
    let movie = open_movie(&input)?;
    if !has_video(&movie) || concat_tracks(&movie).is_empty() {
        return Err(unsupported(
            "the file has no video track; use audio-loop for audio",
        ));
    }
    let ext = input_ext(&input);
    let path = video_target(args, &input, "loop", &ext, &VIDEO_EXTS)?;
    if same_file(&input, &path) {
        return Err(invalid("`output` must not be the input"));
    }
    let inputs = vec![input.clone(); count];
    let movies = (0..count)
        .map(|_| open_movie(&input))
        .collect::<Result<Vec<_>>>()?;
    if !movie.tracks.iter().any(Track::is_audio) {
        let joined = join(&inputs, &movies, &path)?;
        return Ok(Output::written(
            &[path],
            json!({
                "loops": count,
                "duration": joined.duration,
                "tracks": joined.tracks,
                "re_encoded": false,
            }),
        ));
    }
    let pictures = Scratch::near(&path, &ext);
    let joined = join(&inputs, &movies, &pictures.0)?;
    let sound = Temp::near(&path);
    repeated_sound(&input, count, length(&movie), &sound)?;
    let looped = open_movie(&pictures.0)?;
    let mut tracks = picture_tracks(&looped);
    tracks.push(aac_track(&sound.0, 1, next_id(&looped), looped.timescale)?);
    remux(
        &[&pictures.0, &sound.0],
        &path,
        &looped,
        copied_ftyp(&looped, &path),
        &tracks,
        &[],
    )?;
    Ok(Output::written(
        &[path],
        json!({
            "loops": count,
            "duration": joined.duration,
            "tracks": tracks.len(),
            "re_encoded": "audio",
        }),
    ))
}

struct Scratch(PathBuf);

impl Scratch {
    fn near(target: &std::path::Path, ext: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let index = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!(".kimoyo-loop-{}-{index}.{ext}", std::process::id());
        Self(target.with_file_name(name))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_file(&self.0));
    }
}

fn repeated_sound(input: &std::path::Path, count: usize, seconds: f64, sound: &Temp) -> Result<()> {
    let first = Source::open(input)?;
    let spec = Spec {
        container: Container::Lossy(Codec::M4a),
        depth: Depth::I16,
        kbps: Some(192),
    };
    let (rate, channels) = (first.rate, first.channels);
    let mut writer = Writer::create(&sound.0, spec, rate, channels)?;
    drop(first);
    let per_copy = (seconds * f64::from(rate)).round() as usize * channels;
    for _ in 0..count {
        let mut source = Source::open(input)?;
        let mut written = 0usize;
        while written < per_copy {
            let Some(block) = source.next_block()? else {
                break;
            };
            let take = block.len().min(per_copy - written);
            writer.write(&block[..take])?;
            written += take;
        }
        if written < per_copy {
            writer.write(&vec![0.0; per_copy - written])?;
        }
    }
    writer.finish()?;
    Ok(())
}

fn length(movie: &Movie) -> f64 {
    movie
        .tracks
        .iter()
        .filter(|track| (track.is_video() || track.is_audio()) && !track.samples.is_empty())
        .map(|track| track.presented_seconds(movie.timescale))
        .fold(0.0, f64::max)
}

fn keep(track: &Track) -> bool {
    track.is_video() || track.is_audio()
}

fn starts(args: &Args, movie: &Movie, total: f64) -> Result<Vec<f64>> {
    let mode = args.str("mode")?;
    let raw: Vec<f64> = if mode == "at" {
        let mut times = vec![0.0];
        for item in args.strings("times") {
            times.push(clock(&item)?);
        }
        if times.len() == 1 {
            return Err(invalid("at mode needs `times`, such as 0:30 and 1:15"));
        }
        times.sort_by(f64::total_cmp);
        times
    } else if mode == "parts" {
        let parts = args.usize("parts")?;
        (0..parts)
            .map(|index| total * index as f64 / parts as f64)
            .collect()
    } else {
        let segment = args.f64("segment")?;
        let count = (total / segment).ceil().max(1.0) as usize;
        if count > 1000 {
            return Err(invalid(format!(
                "`segment` {segment} s would make {count} parts; the limit is 1000"
            )));
        }
        (0..count).map(|index| segment * index as f64).collect()
    };
    let exact = args.str("boundaries")? == "exact";
    let mut chosen: Vec<f64> = Vec::with_capacity(raw.len());
    for time in raw {
        let start = if exact || time <= 0.0 {
            time
        } else {
            cut(movie, &keep, time, None, false)?.keyframe
        };
        if chosen.last().is_none_or(|last| start > last + 1e-3) && start < total - 1e-3 {
            chosen.push(start);
        }
    }
    if chosen.is_empty() {
        chosen.push(0.0);
    }
    Ok(chosen)
}

fn clock(text: &str) -> Result<f64> {
    let mut total = 0.0;
    for part in text.trim().split(':') {
        let value: f64 = part
            .trim()
            .parse()
            .map_err(|_| invalid(format!("`{text}` is not a time; use seconds or m:ss")))?;
        total = total * 60.0 + value;
    }
    if !(0.0..=SECONDS_MAX).contains(&total) {
        return Err(invalid(format!("`{text}` is out of range")));
    }
    Ok(total)
}

fn video_split(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    if args.opt_path("output").is_some_and(|path| path.is_file()) {
        return Err(invalid("`output` must be a folder for the parts"));
    }
    let movie = open_movie(&input)?;
    if !has_video(&movie) {
        return Err(unsupported(
            "the file has no video track; use audio-split for audio",
        ));
    }
    let total = length(&movie);
    let starts = starts(args, &movie, total)?;
    let exact = args.str("boundaries")? == "exact";
    let folder = part_folder(args, &input);
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    let ext = input_ext(&input);
    let stem = input.file_stem().map_or_else(
        || "video".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let mut written: Vec<PathBuf> = Vec::with_capacity(starts.len());
    let mut ranges: Vec<Value> = Vec::with_capacity(starts.len());
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied();
        let piece = cut(&movie, &keep, *start, end, exact)?;
        let path = folder.join(format!("{stem}-{:03}.{ext}", index + 1));
        if path.exists() && !args.bool("overwrite") {
            return Err(invalid(format!(
                "{} already exists; pass `overwrite: true` to replace it",
                path.display()
            )));
        }
        remux(
            &[&input],
            &path,
            &movie,
            copied_ftyp(&movie, &path),
            &piece.tracks,
            &[],
        )?;
        ranges.push(json!({
            "start": seconds(piece.start),
            "end": seconds(piece.end),
        }));
        written.push(path);
    }
    let mut extra = json!({
        "parts": written.len(),
        "folder": folder.display().to_string(),
        "ranges": Value::Array(ranges),
        "re_encoded": false,
    });
    let requested = if args.str("mode")? == "parts" {
        args.usize("parts")?
    } else if args.str("mode")? == "at" {
        args.strings("times").len() + 1
    } else {
        (total / args.f64("segment")?).ceil().max(1.0) as usize
    };
    if written.len() < requested {
        if let Some(object) = extra.as_object_mut() {
            drop(object.insert(
                "warnings".to_owned(),
                json!([format!(
                    "made {} parts instead of {requested} because the keyframes are too far apart; pass boundaries exact to cut at the exact times",
                    written.len()
                )]),
            ));
        }
    }
    Ok(Output::written(&written, extra))
}

#[cfg(test)]
#[path = "sequence_tests.rs"]
mod tests;
