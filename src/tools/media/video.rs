use std::fs::{self, OpenOptions};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

use super::common::{
    AUDIO_EXTS, BITRATE, BITS, SECONDS_MAX, check_output_ext, frames_at, invalid, same_file,
    seconds, transform, written,
};
use super::copy::{self as stream_copy, CopyAs};
use super::decode::{AudioFormat, Packets, Source};
use super::dsp::{Chain, Curve, Fade, Resample, Stage, Stretch, Trim};
use super::encode::{Writer, round};
use super::h264::{self as decoded, Clip, Orient};
use super::mp4::{self, GENERATED, Layout, Movie, Node, OutTrack, Sample, Track};
use super::out_codec::{BIT_DEPTH, Encoding, PRORES_PROFILE, RECODE_CODEC, reencode_only};
use super::picture_format::PictureFormat;
use super::recode::{self, Recode};
use super::soundtrack::Temp;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, file, files, flag, float, int, out};
use crate::{aliases, examples, params};

pub(super) const VIDEO: Param = file(
    "input",
    "Video file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS or animated GIF",
)
.pos()
.streamed();
const INSPECTED_MEDIA: Param = file(
    "input",
    "Video or audio file: MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS, MPEG-PS, Ogg or DV video, or an audio-only file such as MP3, WAV, FLAC, AIFF, M4A (AAC or ALAC), Opus, Ogg Vorbis, WavPack, APE, TTA, AC-3, DTS, AMR, CAF or MKA",
)
.pos()
.streamed();
pub(super) const VIDEO_OUT: Param = out("Output video file, or a folder");
const UPRIGHT: Param = flag(
    "upright",
    "Re-encode the video (H.264, or HEVC Main 10 for a 10-bit or HDR source; see `codec`) with any rotation or mirroring applied to the pixels and the size rounded down to even numbers, so it plays upright with rotation 0",
);
pub(super) const VIDEO_EXTS: [&str; 4] = ["mp4", "mov", "m4v", "3gp"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-inspector",
            Category::Media,
            "Show a video's (MP4, MOV, MKV, WebM, AVI, MPEG-TS, MPEG-PS) duration, tracks, codecs, resolution, frame rate (also as a fraction), bitrate, rotation, creation time, pixel format, bit depth, chroma subsampling, colour primaries, transfer, matrix, range, HDR and its mastering display and light levels; audio-only files are read from their headers without decoding",
            params![INSPECTED_MEDIA],
            video_inspector,
        )
        .examples(examples![
            example("Inspect a MOV file", r##"{"input":"{video}"}"##).expect("frame_rate: 30.0"),
            example("Inspect an audio-only file", r##"{"input":"{wav}"}"##).expect("audio_codec: PCM"),
        ])
        .aliases(aliases![
            alias("video-info", "Technical details of a video file"),
            alias("video-metadata", "Read the metadata of a video file"),
            alias("mp4-inspector", "Inspect the tracks of an MP4 file"),
        ]),
        Tool::new(
            "extract-audio",
            Category::Media,
            "Extract the audio from an MP4, MOV, MKV, WebM or AVI video as WAV, FLAC, AIFF, MP3, AAC (M4A), Opus or Ogg Vorbis, copying the original stream when it already has that codec",
            params![
                file("input", "Video file: MP4, MOV, M4V, 3GP, MKV, WebM or AVI").pos().streamed(),
                choice("format", "Output format; m4a/aac, mp3 and opus copy the original audio without re-encoding when the video already holds AAC, MP3 or Opus and no fades or bitrate are asked for, everything else is decoded and encoded; alac writes Apple Lossless; defaults to the output extension, otherwise WAV", &["wav", "flac", "aiff", "alac", "mp3", "aac", "m4a", "opus", "ogg"]).optional(),
                BITS,
                BITRATE,
                float("start", "Start time in seconds", 0.0, SECONDS_MAX).default("0"),
                float("end", "End time in seconds; defaults to the end", 0.001, SECONDS_MAX).optional(),
                float("fade_in", "Fade-in length in seconds (forces re-encoding)", 0.0, 60.0).default("0"),
                float("fade_out", "Fade-out length in seconds (forces re-encoding)", 0.0, 60.0).default("0"),
                choice("channels", "Channel layout of the output; mono or stereo downmixes surround sound (forces re-encoding)", &["keep", "mono", "stereo"]).default("keep"),
                out("Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder"),
            ],
            extract_audio,
        )
        .examples(examples![
            example("Soundtrack to WAV", r##"{"input":"{video}","output":"{out}/soundtrack.wav"}"##).expect("sample_rate: 8000"),
            example("One second as FLAC", r##"{"input":"{video}","start":1,"end":2,"format":"flac","output":"{out}/middle.flac"}"##).expect("frames: 8000"),
            example("Soundtrack to AIFF with fades", r##"{"input":"{video}","fade_in":0.5,"fade_out":0.5,"output":"{out}/soundtrack.aiff"}"##).expect("format: AIFF 16-bit"),
        ])
        .writes()
        .aliases(aliases![
            alias("video-to-audio", "Pull the soundtrack out of a video"),
            alias("mp4-to-wav", "Save the audio of an MP4 as WAV").preset(&[("format", "wav")]),
            alias("mp4-to-m4a", "Copy the audio of an MP4 to M4A without re-encoding").preset(&[("format", "m4a")]),
            alias("video-to-wav", "Save the audio of a video as WAV").preset(&[("format", "wav")]),
            alias("video-to-mp3", "Save the audio of a video as MP3").preset(&[("format", "mp3")]),
            alias("mp4-to-mp3", "Save the audio of an MP4 as MP3").preset(&[("format", "mp3")]),
            alias("mkv-to-mp3", "Save the audio of an MKV as MP3").preset(&[("format", "mp3")]),
            alias("webm-to-mp3", "Save the audio of a WebM video as MP3").preset(&[("format", "mp3")]),
            alias("webm-to-opus", "Copy the Opus audio of a WebM video without re-encoding").preset(&[("format", "opus")]),
            alias("mkv-to-wav", "Save the audio of an MKV or WebM video as WAV").preset(&[("format", "wav")]),
            alias("avi-to-wav", "Save the audio of an AVI video as WAV").preset(&[("format", "wav")]),
        ]),
        Tool::new(
            "mute-video",
            Category::Media,
            "Remove the audio from a video (MP4, MOV, MKV, WebM, AVI) losslessly into MP4 or MOV, without re-encoding",
            params![VIDEO, VIDEO_OUT],
            mute_video,
        )
        .examples(examples![
            example("Remove the soundtrack", r##"{"input":"{video}","output":"{out}/silent.mov"}"##).expect("audio_tracks_removed: 1"),
        ])
        .writes()
        .aliases(aliases![
            alias("remove-audio-from-video", "A silent copy of a video"),
            alias("silent-video", "Strip the soundtrack from a video"),
        ]),
        Tool::new(
            "video-rotate",
            Category::Media,
            "Rotate or mirror a video (MP4 or MOV output): losslessly by setting its display matrix, or by turning the pixels themselves and re-encoding as H.264, or as HEVC Main 10 for a 10-bit or HDR source",
            params![
                VIDEO,
                choice("rotate", "Clockwise rotation in degrees", &["0", "90", "180", "270"]).default("90"),
                choice("flip", "Mirror the picture", &["none", "horizontal", "vertical"]).default("none"),
                flag("absolute", "Replace the current orientation instead of adding to it"),
                choice("mode", "metadata sets the display matrix without re-encoding; pixels turns the picture itself, applying any rotation the file already has, and re-encodes it with even dimensions and rotation 0", &["metadata", "pixels"]).default("metadata"),
                RECODE_CODEC,
                PRORES_PROFILE,
                BIT_DEPTH,
                VIDEO_OUT,
            ],
            video_rotate,
        )
        .examples(examples![
            example("Rotate 90 degrees clockwise", r##"{"input":"{video}","rotate":"90","output":"{out}/rotated.mov"}"##).expect("rotation: 90"),
            example("Mirror horizontally", r##"{"input":"{video}","rotate":"0","flip":"horizontal","output":"{out}/mirrored.mov"}"##).expect("mirrored: true"),
            example("Turn the pixels a quarter turn", r##"{"input":"{h264}","rotate":"90","mode":"pixels","output":"{out}/turned.mp4"}"##).expect("width: 108"),
        ])
        .writes()
        .aliases(aliases![
            alias("rotate-video", "Turn a sideways video upright"),
            alias("flip-video", "Mirror a video").preset(&[("rotate", "0"), ("flip", "horizontal")]),
            alias("mirror-video", "Mirror a video horizontally").preset(&[("rotate", "0"), ("flip", "horizontal")]),
        ]),
        Tool::new(
            "video-trim",
            Category::Media,
            "Cut a clip out of a video (MP4, MOV, MKV, WebM, AVI) into MP4 or MOV, losslessly without re-encoding, or re-encoded upright with even dimensions",
            params![
                VIDEO,
                float("start", "Start time in seconds", 0.0, SECONDS_MAX).default("0"),
                float("end", "End time in seconds; defaults to the end", 0.001, SECONDS_MAX).optional(),
                float("duration", "Length to keep in seconds, instead of `end`", 0.001, SECONDS_MAX).optional(),
                choice("start_mode", "exact starts at `start` using an edit list (frames back to the previous keyframe are stored but hidden, and the result reports them); keyframe moves the start back to that keyframe", &["exact", "keyframe"]).default("exact"),
                UPRIGHT,
                RECODE_CODEC,
                PRORES_PROFILE,
                BIT_DEPTH,
                VIDEO_OUT,
            ],
            video_trim,
        )
        .examples(examples![
            example("Cut from 1.5 s to 2.5 s", r##"{"input":"{video}","start":1.5,"end":2.5,"output":"{out}/cut.mov"}"##).expect("keyframe: 1.0"),
            example("Start on the previous keyframe", r##"{"input":"{video}","start":1.5,"duration":1,"start_mode":"keyframe","output":"{out}/keyframe.mov"}"##).expect("start: 1.0"),
            example("Cut upright with even dimensions", r##"{"input":"{h264}","start":0.4,"end":1.4,"upright":true,"output":"{out}/upright.mp4"}"##).expect("frames: 25"),
        ])
        .writes()
        .aliases(aliases![
            alias("trim-video", "Cut a clip out of a video"),
            alias("video-cutter", "Cut a section out of a video"),
            alias("mp4-cutter", "Cut a section out of an MP4 without re-encoding"),
        ]),
        Tool::new(
            "video-speed",
            Category::Media,
            "Speed up or slow down a video (MP4 or MOV output) by rescaling its timestamps, re-encoding only when the frame rate would pass `max_fps` or `upright` is set; the audio is time-stretched with its pitch kept",
            params![
                VIDEO,
                float("speed", "Speed factor; 2 is twice as fast", 0.25, 4.0),
                choice("audio", "keep time-stretches the soundtrack (pitch kept) into 16-bit PCM in a .mov file; drop removes it", &["keep", "drop"]).default("keep"),
                float("max_fps", "Highest output frame rate; a speed-up that would pass it re-encodes the video at this rate, keeping evenly spaced frames", 1.0, 240.0).default("60"),
                UPRIGHT,
                RECODE_CODEC,
                PRORES_PROFILE,
                BIT_DEPTH,
                VIDEO_OUT,
            ],
            video_speed,
        )
        .examples(examples![
            example("Twice as fast without sound", r##"{"input":"{video}","speed":2,"audio":"drop","output":"{out}/fast.mov"}"##).expect("duration: 1.5"),
            example("Half speed, pitch kept", r##"{"input":"{video}","speed":0.5,"output":"{out}/slow.mov"}"##).expect("duration: 6.0"),
            example("Four times as fast at 60 fps at most", r##"{"input":"{h264}","speed":4,"audio":"drop","output":"{out}/quick.mp4"}"##).expect("fps: 60"),
        ])
        .writes()
        .aliases(aliases![
            alias("change-video-speed", "Make a video faster or slower"),
            alias("speed-up-video", "Make a video faster").preset(&[("speed", "2")]),
            alias("slow-motion-video", "Make a video slower").preset(&[("speed", "0.5")]),
        ]),
        Tool::new(
            "video-concat",
            Category::Media,
            "Join videos end to end into MP4 or MOV: losslessly when every file shares the same codecs and encoding settings, or re-encoded to H.264 (HEVC Main 10 when a clip is 10-bit or HDR) and AAC so any clips fit together",
            params![
                files("input", "Videos to join, in order").len(2, 100).pos().streamed(),
                choice("mode", "copy joins without re-encoding and needs identical encoding settings; reencode scales and pads every clip upright to the first clip's size (rounded down to even), keeping its shape, and cuts or pads each clip's sound with silence to the length of its picture", &["copy", "reencode"]).default("copy"),
                int("width", "Frame width of the re-encoded video in pixels, rounded down to even; set it with `height` (default: the first clip's width)", 16, 8192).optional(),
                int("height", "Frame height of the re-encoded video in pixels, rounded down to even; set it with `width` (default: the first clip's height)", 16, 8192).optional(),
                RECODE_CODEC,
                PRORES_PROFILE,
                BIT_DEPTH,
                VIDEO_OUT,
            ],
            video_concat,
        )
        .examples(examples![
            example("Join two clips", r##"{"input":["{video}","{video}"],"output":"{out}/joined.mov"}"##).expect("duration: 6.0"),
            example("Re-encode clips into one", r##"{"input":["{h264}","{h264}"],"mode":"reencode","output":"{out}/merged.mp4"}"##).expect("re_encoded: true"),
            example("Re-encode clips into one 1280x720 video", r##"{"input":["{h264}","{h264}"],"mode":"reencode","width":1280,"height":720,"output":"{out}/merged-720p.mp4"}"##).expect("width: 1280"),
        ])
        .writes()
        .aliases(aliases![
            alias("video-joiner", "Join video clips into one file"),
            alias("merge-videos", "Merge videos without re-encoding"),
            alias("mp4-joiner", "Join MP4 files without re-encoding"),
        ]),
    ]
}

pub(super) fn open_movie(path: &Path) -> Result<Movie> {
    super::demux::open(path)
}

pub(super) fn with_source_warnings(mut extra: Value, movies: &[Movie]) -> Value {
    let mut notes: Vec<&String> = Vec::new();
    for note in movies.iter().flat_map(|movie| &movie.warnings) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    if let (false, Some(object)) = (notes.is_empty(), extra.as_object_mut()) {
        if let Some(list) = object
            .entry("warnings")
            .or_insert_with(|| json!([]))
            .as_array_mut()
        {
            list.extend(notes.into_iter().map(|note| json!(note)));
        }
    }
    extra
}

fn check_copyable(movie: &Movie, tracks: &[OutTrack]) -> Result<()> {
    let stsd = |node: &Node| {
        node.find(&[b"mdia", b"minf", b"stbl", b"stsd"])
            .map(|stsd| stsd.payload.clone())
    };
    for out in tracks {
        let Some(wanted) = stsd(&out.node) else {
            continue;
        };
        if let Some(track) = movie
            .tracks
            .iter()
            .find(|track| !track.copyable && stsd(&track.node).as_ref() == Some(&wanted))
        {
            let codec = track
                .source_codec
                .clone()
                .unwrap_or_else(|| mp4::codec_name(track.codec).to_owned());
            let hint = if track.is_video()
                && track.scattered.is_some()
                && matches!(&track.codec, b"avc1" | b"hvc1")
            {
                "copy it into MP4 with video-remux, or re-encode it with video-converter"
            } else if track.is_video() && super::h264::decodable(track.codec) {
                "re-encode it with video-converter instead"
            } else if track.is_video() {
                "Kimoyo cannot decode this codec, so it cannot re-encode it either"
            } else {
                "remove it with mute-video, or re-encode the video with video-converter and `audio` drop"
            };
            return Err(crate::spec::unsupported(format!(
                "the {} track ({codec}) in this {} file cannot be copied into an MP4 or MOV file without re-encoding; {hint}",
                track_kind(track),
                container_name(movie)
            )));
        }
    }
    Ok(())
}

pub(super) fn input_ext(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .filter(|ext| VIDEO_EXTS.contains(&ext.as_str()))
        .unwrap_or_else(|| "mp4".to_owned())
}

pub(super) fn video_target(
    args: &Args,
    input: &Path,
    suffix: &str,
    ext: &str,
    allowed: &[&str],
) -> Result<PathBuf> {
    check_output_ext(args, allowed)?;
    let path = output::target(args, Some(input), "video", suffix, ext);
    if same_file(input, &path) || path == input {
        return Err(invalid("`output` must not be the input file"));
    }
    Ok(path)
}

fn container_name(movie: &Movie) -> String {
    if let Some(name) = movie.container {
        return name.to_owned();
    }
    let name = container_brand(movie);
    if movie.fragmented {
        format!("{name}, fragmented")
    } else {
        name
    }
}

fn container_brand(movie: &Movie) -> String {
    match movie.brand.as_str() {
        "qt" => "QuickTime (MOV)".to_owned(),
        "M4A" | "M4B" => format!("MPEG-4 audio ({})", movie.brand),
        "M4V" | "M4VH" | "M4VP" => format!("MPEG-4 video, iTunes ({})", movie.brand),
        brand if brand.starts_with("3g") => format!("3GPP ({brand})"),
        "" => "MPEG-4 / QuickTime".to_owned(),
        brand => format!("MPEG-4 ({brand})"),
    }
}

fn frame_rate(track: &Track) -> Option<(f64, bool)> {
    let first = track.samples.first()?.duration;
    let total = track.total_duration();
    if total == 0 || first == 0 {
        return None;
    }
    let constant = track
        .samples
        .iter()
        .take(track.samples.len().saturating_sub(1))
        .all(|sample| sample.duration == first);
    let rate = if constant {
        f64::from(track.timescale) / f64::from(first)
    } else {
        track.samples.len() as f64 * f64::from(track.timescale) / total as f64
    };
    Some((rate, constant))
}

pub(super) fn track_kind(track: &Track) -> &'static str {
    match &track.handler {
        b"vide" => "video",
        b"soun" => "audio",
        b"text" | b"sbtl" | b"subt" | b"clcp" => "subtitle",
        b"tmcd" => "timecode",
        b"meta" => "metadata",
        b"hint" => "hint",
        _ => "other",
    }
}

const STANDARD_FRAME_RATES: [(u32, u32); 15] = [
    (24_000, 1001),
    (24, 1),
    (25, 1),
    (30_000, 1001),
    (30, 1),
    (48_000, 1001),
    (48, 1),
    (50, 1),
    (60_000, 1001),
    (60, 1),
    (100, 1),
    (120_000, 1001),
    (120, 1),
    (15, 1),
    (12, 1),
];
const COARSE_TIMESCALE: u32 = 1000;
const SNAP_TOLERANCE: f64 = 0.005;

fn greatest_common_divisor(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

pub(super) fn rational_frame_rate(timescale: u32, durations: &[u32]) -> Option<(u32, u32)> {
    let counted = &durations[..durations
        .len()
        .saturating_sub(1)
        .max(1)
        .min(durations.len())];
    let mut tally: Vec<(u32, usize)> = Vec::new();
    for &duration in counted.iter().filter(|duration| **duration > 0) {
        match tally.iter_mut().find(|(seen, _)| *seen == duration) {
            Some((_, count)) => *count += 1,
            None => tally.push((duration, 1)),
        }
    }
    let &(dominant, _) = tally
        .iter()
        .max_by_key(|(duration, count)| (*count, std::cmp::Reverse(*duration)))?;
    if timescale == 0 {
        return None;
    }
    if tally.len() > 1 && timescale <= COARSE_TIMESCALE {
        let total: u64 = counted.iter().map(|duration| u64::from(*duration)).sum();
        let mean = counted.len() as f64 * f64::from(timescale) / total as f64;
        let nearest = STANDARD_FRAME_RATES
            .iter()
            .map(|&(num, den)| {
                (
                    (num, den),
                    (f64::from(num) / f64::from(den) - mean).abs() / mean,
                )
            })
            .filter(|(_, distance)| *distance <= SNAP_TOLERANCE)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((rate, _)) = nearest {
            return Some(rate);
        }
    }
    let divisor = greatest_common_divisor(timescale, dominant).max(1);
    Some((timescale / divisor, dominant / divisor))
}

fn video_inspector(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    match open_movie(&input) {
        Ok(movie) if movie.tracks.iter().any(Track::is_video) => Ok(movie_report(&input, &movie)),
        Ok(movie) => Ok(audio_report(&input).unwrap_or_else(|_| movie_report(&input, &movie))),
        Err(error) if mp4::is_truncation(&error) => Err(error),
        Err(error) => audio_report(&input).map_err(|_| error),
    }
}

fn audio_report(input: &Path) -> Result<Output> {
    let format = AudioFormat::probe(input)?;
    let size = fs::metadata(input)
        .with_context(|| format!("failed to read {}", input.display()))?
        .len();
    let duration = format.seconds().filter(|seconds| *seconds > 0.0);
    let bitrate = duration.map_or(Value::Null, |seconds| {
        round(size as f64 * 8.0 / seconds / 1000.0, 1)
    });
    let duration_value = duration.map_or(Value::Null, seconds);
    let mut track = Map::new();
    let mut add = |key: &str, value: Value| drop(track.insert(key.to_owned(), value));
    add("id", json!(1));
    add("type", json!("audio"));
    add("codec", json!(format.codec_id));
    add("codec_name", json!(format.codec));
    add("duration", duration_value.clone());
    add("bitrate_kbps", bitrate.clone());
    add("channels", json!(format.channels));
    add("sample_rate", json!(format.rate));
    add(
        "bit_depth",
        format.bits.map_or(Value::Null, |bits| json!(bits)),
    );
    let mut data = Map::new();
    let mut put = |key: &str, value: Value| drop(data.insert(key.to_owned(), value));
    put("file", json!(input.display().to_string()));
    put("size_bytes", json!(size));
    put("container", json!(format.container));
    put("duration", duration_value);
    put("bitrate_kbps", bitrate);
    put("created", Value::Null);
    put("audio_codec", json!(format.codec));
    put("tracks", json!([Value::Object(track)]));
    Ok(report(data))
}

fn movie_report(input: &Path, movie: &Movie) -> Output {
    let mut duration = movie.duration as f64 / f64::from(movie.timescale);
    if duration <= 0.0 {
        duration = movie
            .tracks
            .iter()
            .map(|track| track.presented_seconds(movie.timescale))
            .fold(0.0, f64::max);
    }
    let mut tracks = Vec::new();
    let mut data = Map::new();
    let put = |data: &mut Map<String, Value>, key: &str, value: Value| {
        drop(data.insert(key.to_owned(), value));
    };
    put(&mut data, "file", json!(input.display().to_string()));
    put(&mut data, "size_bytes", json!(movie.file_size));
    put(&mut data, "container", json!(container_name(movie)));
    put(&mut data, "duration", seconds(duration));
    put(
        &mut data,
        "bitrate_kbps",
        if duration > 0.0 {
            round(movie.file_size as f64 * 8.0 / duration / 1000.0, 1)
        } else {
            Value::Null
        },
    );
    put(
        &mut data,
        "created",
        mp4::seconds_since_1904_to_iso(movie.created).map_or(Value::Null, Value::String),
    );
    let mut summary = Map::new();
    for track in &movie.tracks {
        let track_seconds = track.presented_seconds(movie.timescale);
        let mut entry = Map::new();
        let mut add = |key: &str, value: Value| drop(entry.insert(key.to_owned(), value));
        add("id", json!(track.id));
        add("type", json!(track_kind(track)));
        add(
            "codec",
            json!(
                track
                    .source_codec
                    .clone()
                    .unwrap_or_else(|| mp4::kind_text(track.codec))
            ),
        );
        add("codec_name", json!(mp4::track_codec_name(track)));
        add("duration", seconds(track_seconds));
        add(
            "bitrate_kbps",
            if track_seconds > 0.0 {
                round(track.bytes() as f64 * 8.0 / track_seconds / 1000.0, 1)
            } else {
                Value::Null
            },
        );
        if !track.language.is_empty() {
            add("language", json!(track.language));
        }
        if track.is_video() {
            let (width, height) = track
                .coded_size
                .map_or((track.width, track.height), |(w, h)| {
                    (f64::from(w), f64::from(h))
                });
            let rotation = track.rotation();
            add("width", json!(width.round() as u64));
            add("height", json!(height.round() as u64));
            let (display_width, display_height) = if rotation % 180 == 90 {
                (track.height, track.width)
            } else {
                (track.width, track.height)
            };
            add("display_width", json!(display_width.round() as u64));
            add("display_height", json!(display_height.round() as u64));
            add("rotation", json!(rotation));
            add("mirrored", json!(track.mirrored()));
            add("frames", json!(track.samples.len()));
            add(
                "keyframes",
                json!(track.samples.iter().filter(|sample| sample.sync).count()),
            );
            if let Some((fps, constant)) = frame_rate(track) {
                add("frame_rate", round(fps, 3));
                add("constant_frame_rate", json!(constant));
                let durations: Vec<u32> =
                    track.samples.iter().map(|sample| sample.duration).collect();
                if let Some((num, den)) = rational_frame_rate(track.timescale, &durations) {
                    add("frame_rate_num", json!(num));
                    add("frame_rate_den", json!(den));
                }
            }
            for (key, value) in PictureFormat::of_track(input, track).fields() {
                add(key, value);
            }
            let first_cts = track.samples.first().map_or(0, |sample| sample.cts);
            add(
                "b_frames",
                json!(track.samples.iter().any(|sample| sample.cts != first_cts)),
            );
            if !summary.contains_key("video_codec") {
                drop(summary.insert(
                    "video_codec".to_owned(),
                    json!(mp4::codec_name(track.codec)),
                ));
                drop(summary.insert("width".to_owned(), json!(width.round() as u64)));
                drop(summary.insert("height".to_owned(), json!(height.round() as u64)));
                drop(summary.insert("rotation".to_owned(), json!(rotation)));
                if let Some((fps, _)) = frame_rate(track) {
                    drop(summary.insert("frame_rate".to_owned(), round(fps, 3)));
                }
            }
        }
        if track.is_audio() {
            add(
                "channels",
                track.channels.map_or(Value::Null, |count| json!(count)),
            );
            let rate = track
                .sample_rate
                .filter(|rate| *rate > 0)
                .unwrap_or(track.timescale);
            add("sample_rate", json!(rate));
            if !summary.contains_key("audio_codec") {
                drop(summary.insert(
                    "audio_codec".to_owned(),
                    json!(mp4::track_codec_name(track)),
                ));
            }
        }
        tracks.push(Value::Object(entry));
    }
    for (key, value) in summary {
        put(&mut data, &key, value);
    }
    put(&mut data, "tracks", Value::Array(tracks));
    report(data)
}

fn report(data: Map<String, Value>) -> Output {
    let tracks = data
        .get("tracks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut text = String::new();
    for (key, value) in &data {
        if key == "tracks" {
            continue;
        }
        let shown = match value {
            Value::String(text) => text.clone(),
            Value::Null => "unknown".to_owned(),
            other => other.to_string(),
        };
        text.push_str(&format!("{key}: {shown}\n"));
    }
    for track in &tracks {
        if let Some(map) = track.as_object() {
            let parts: Vec<String> = map
                .iter()
                .filter(|(key, _)| key.as_str() != "id")
                .map(|(key, value)| match value {
                    Value::String(text) => format!("{key}={text}"),
                    other => format!("{key}={other}"),
                })
                .collect();
            text.push_str(&format!(
                "track {}: {}\n",
                map.get("id").cloned().unwrap_or_default(),
                parts.join(", ")
            ));
        }
    }
    Output::with(text.trim_end().to_owned(), Value::Object(data))
}

pub(super) fn copied_ftyp(movie: &Movie, target: &Path) -> Vec<u8> {
    let quicktime = |ftyp: &Vec<u8>| ftyp.get(8..12) == Some(b"qt  ".as_slice());
    let mov = target
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mov"));
    if mov && !movie.ftyp.as_ref().is_some_and(quicktime) {
        return mp4::ftyp_box(*b"qt  ", &[b"qt  "]);
    }
    movie
        .ftyp
        .clone()
        .unwrap_or_else(|| mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"mp41"]))
}

pub(super) fn remux(
    input: &[&Path],
    target: &Path,
    movie: &Movie,
    ftyp: Vec<u8>,
    tracks: &[OutTrack],
    generated: &[&[u8]],
) -> Result<()> {
    let sizes: Vec<u64> = input
        .iter()
        .map(|path| fs::metadata(path).map_or(0, |meta| meta.len()))
        .collect();
    for track in tracks {
        for sample in &track.samples {
            if sample.offset == GENERATED {
                continue;
            }
            let index = (sample.offset >> mp4::SOURCE_SHIFT) as usize;
            let start = sample.offset & ((1 << mp4::SOURCE_SHIFT) - 1);
            let size = sizes.get(index).copied().unwrap_or(0);
            if start + u64::from(sample.size) > size {
                let name = input
                    .get(index)
                    .map_or_else(String::new, |path| path.display().to_string());
                return Err(super::common::unsupported(format!(
                    "{name} is truncated: its media data runs past the end of the file"
                )));
            }
        }
    }
    check_copyable(movie, tracks)?;
    let mut moov = movie.moov.clone();
    let next_id = tracks
        .iter()
        .filter_map(|track| track.node.child(*b"tkhd"))
        .filter_map(|tkhd| {
            let at = if tkhd.payload.first() == Some(&1) {
                20
            } else {
                12
            };
            tkhd.payload
                .get(at..at + 4)
                .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        })
        .chain(movie.tracks.iter().map(|track| track.id))
        .max()
        .unwrap_or(0)
        + 1;
    if let Some(mvhd) = moov.child_mut(*b"mvhd") {
        let length = mvhd.payload.len();
        if length >= 4 {
            mvhd.payload[length - 4..].copy_from_slice(&next_id.to_be_bytes());
        }
    }
    let layout = Layout {
        ftyp,
        moov,
        timescale: movie.timescale,
        duration: None,
    };
    mp4::write(input, target, &layout, tracks, generated)?;
    Ok(())
}

fn mute_video(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let movie = open_movie(&input)?;
    if !movie.tracks.iter().any(Track::is_audio) {
        return Err(super::common::unsupported("the video has no audio track"));
    }
    let kept: Vec<OutTrack> = movie
        .tracks
        .iter()
        .filter(|track| !track.is_audio())
        .map(OutTrack::from_track)
        .collect();
    if kept.is_empty() {
        return Err(super::common::unsupported(
            "the file has only audio, so muting would leave nothing",
        ));
    }
    let ext = input_ext(&input);
    let path = video_target(args, &input, "muted", &ext, &VIDEO_EXTS)?;
    remux(
        &[&input],
        &path,
        &movie,
        copied_ftyp(&movie, &path),
        &kept,
        &[],
    )?;
    let removed = movie.tracks.iter().filter(|track| track.is_audio()).count();
    Ok(Output::written(
        &[path],
        with_source_warnings(
            json!({ "audio_tracks_removed": removed, "tracks": kept.len(), "re_encoded": false }),
            std::slice::from_ref(&movie),
        ),
    ))
}

type Matrix2 = [i64; 4];

fn multiply(a: Matrix2, b: Matrix2) -> Matrix2 {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
    ]
}

fn orientation(track: &Track) -> Matrix2 {
    let unit = |value: i32| -> i64 {
        if value >= 32_768 {
            1
        } else if value <= -32_768 {
            -1
        } else {
            0
        }
    };
    let m = [
        unit(track.matrix[0]),
        unit(track.matrix[1]),
        unit(track.matrix[3]),
        unit(track.matrix[4]),
    ];
    if m[0] * m[3] - m[1] * m[2] == 0 {
        [1, 0, 0, 1]
    } else {
        m
    }
}

fn rotate_pixels(args: &Args, input: &Path, turn: Matrix2, absolute: bool) -> Result<Output> {
    let clip = Clip::open(input)?;
    let current = orientation(clip.video());
    let extra = if absolute {
        multiply([current[0], current[2], current[1], current[3]], turn)
    } else {
        turn
    };
    let fixed = |value: i64| (value * 65_536) as i32;
    let orient = Orient::from_matrix(&[
        fixed(extra[0]),
        fixed(extra[1]),
        0,
        fixed(extra[2]),
        fixed(extra[3]),
        0,
        0,
        0,
        0x4000_0000,
    ]);
    let size = recode::even_size(orient.size(clip.width, clip.height));
    let ext = recode_ext(args, upright_ext(input, &clip.movie));
    let path = video_target(args, input, "rotated", &ext, &VIDEO_EXTS)?;
    let encoding = Encoding::choose(args, &[&clip], size, &path_ext(&path))?;
    let mov = ext == "mov" || encoding.codec.is_prores();
    let audio = super::h264::audio_tracks(&clip, mov)?;
    let picks = clip.order.clone();
    let written = recode::recode(
        &Recode {
            clip: &clip,
            picks: picks.clone(),
            size,
            turn: orient,
            letterbox: false,
            fps: clip.fps(),
            codec: encoding.codec,
            depth: encoding.depth,
        },
        audio,
        &path,
        mov,
        &decoded::Timing {
            timescale: None,
            at: &|slot| (clip.pts[picks[slot]], clip.sample_seconds(picks[slot])),
        },
    )?;
    Ok(Output::written(
        &[path],
        encoding.describe(json!({
            "rotation": 0,
            "mirrored": false,
            "width": written.width,
            "height": written.height,
            "frames": written.frames,
            "duration": seconds(written.duration),
            "re_encoded": true,
        })),
    ))
}

fn video_rotate(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let movie = open_movie(&input)?;
    let videos: Vec<&Track> = movie
        .tracks
        .iter()
        .filter(|track| track.is_video())
        .collect();
    if videos.is_empty() {
        return Err(super::common::unsupported("the file has no video track"));
    }
    let degrees: i64 = args.str("rotate")?.parse().context("bad rotation")?;
    let flip = args.str("flip")?;
    let absolute = args.bool("absolute");
    if degrees == 0 && flip == "none" && !absolute {
        return Err(invalid("choose a `rotate` angle or a `flip`"));
    }
    let rotation: Matrix2 = match degrees {
        90 => [0, 1, -1, 0],
        180 => [-1, 0, 0, -1],
        270 => [0, -1, 1, 0],
        _ => [1, 0, 0, 1],
    };
    let mirror: Matrix2 = match flip {
        "horizontal" => [-1, 0, 0, 1],
        "vertical" => [1, 0, 0, -1],
        _ => [1, 0, 0, 1],
    };
    if args.str("mode")? == "pixels" {
        return rotate_pixels(args, &input, multiply(rotation, mirror), absolute);
    }
    reencode_only(args, "set `mode` to pixels")?;
    let mut matrices = Vec::new();
    let mut final_rotation = 0;
    let mut mirrored = false;
    for track in &videos {
        let current = if absolute {
            [1, 0, 0, 1]
        } else {
            orientation(track)
        };
        let m = multiply(multiply(current, rotation), mirror);
        let (w, h) = (track.width, track.height);
        let xs = [
            0.0,
            m[0] as f64 * w,
            m[2] as f64 * h,
            m[0] as f64 * w + m[2] as f64 * h,
        ];
        let ys = [
            0.0,
            m[1] as f64 * w,
            m[3] as f64 * h,
            m[1] as f64 * w + m[3] as f64 * h,
        ];
        let tx = -xs.iter().copied().fold(0.0, f64::min);
        let ty = -ys.iter().copied().fold(0.0, f64::min);
        let fixed = |value: i64| (value * 65_536) as i32;
        let matrix = [
            fixed(m[0]),
            fixed(m[1]),
            0,
            fixed(m[2]),
            fixed(m[3]),
            0,
            (tx * 65_536.0).round() as i32,
            (ty * 65_536.0).round() as i32,
            0x4000_0000,
        ];
        matrices.push((track.id, matrix));
        let mut probe = (*track).clone();
        probe.matrix = matrix;
        final_rotation = probe.rotation();
        mirrored = probe.mirrored();
    }
    let data = json!({ "rotation": final_rotation, "mirrored": mirrored, "re_encoded": false });
    let Some(moov_start) = movie.moov_start else {
        let ext = args
            .opt_path("output")
            .and_then(|path| {
                path.extension()
                    .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            })
            .or_else(|| (input_ext(&input) == "mov").then(|| "mov".to_owned()))
            .unwrap_or_else(|| "mp4".to_owned());
        let path = video_target(args, &input, "rotated", &ext, &super::remux::OUTPUTS)?;
        super::remux::copy_into(&input, &movie, &path, ext == "mov", &|out| {
            set_matrix(out, &matrices);
        })?;
        return Ok(Output::written(
            &[path],
            with_source_warnings(data, std::slice::from_ref(&movie)),
        ));
    };
    let ext = input_ext(&input);
    let path = video_target(args, &input, "rotated", &ext, &VIDEO_EXTS)?;
    let ftyp = copied_ftyp(&movie, &path);
    if movie.ftyp.as_ref().is_some_and(|source| *source != ftyp) {
        let mut outs: Vec<OutTrack> = movie.tracks.iter().map(OutTrack::from_track).collect();
        for out in &mut outs {
            set_matrix(out, &matrices);
        }
        remux(&[&input], &path, &movie, ftyp, &outs, &[])?;
        return Ok(Output::written(&[path], data));
    }
    let mut patches = Vec::new();
    for track in &videos {
        let tkhd = track
            .node
            .child(*b"tkhd")
            .ok_or_else(|| super::common::unsupported("damaged video track"))?;
        if let Some((_, matrix)) = matrices.iter().find(|(id, _)| *id == track.id) {
            let offset = moov_start + tkhd.start as u64 + mp4::matrix_offset(tkhd) as u64;
            patches.push((offset, mp4::matrix_bytes(matrix)));
        }
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::copy(&input, &path).with_context(|| format!("failed to write {}", path.display()))?;
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new().write(true).open(&path)?;
        for (offset, bytes) in &patches {
            file.seek(SeekFrom::Start(*offset))?;
            file.write_all(bytes)?;
        }
        file.flush()?;
        Ok(())
    })();
    if let Err(error) = result {
        drop(fs::remove_file(&path));
        return Err(error.context(format!("failed to write {}", path.display())));
    }
    Ok(Output::written(&[path], data))
}

fn set_matrix(out: &mut OutTrack, matrices: &[(u32, [i32; 9])]) {
    let Some(tkhd) = out.node.child_mut(*b"tkhd") else {
        return;
    };
    let at = if tkhd.payload.first() == Some(&1) {
        20
    } else {
        12
    };
    let Some(id) = tkhd
        .payload
        .get(at..at + 4)
        .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    else {
        return;
    };
    let Some((_, matrix)) = matrices.iter().find(|(track, _)| *track == id) else {
        return;
    };
    let offset = mp4::matrix_offset(tkhd);
    if let Some(slot) = tkhd.payload.get_mut(offset..offset + 36) {
        slot.copy_from_slice(&mp4::matrix_bytes(matrix));
    }
}

struct Timing {
    empty: f64,
    media_time: i64,
    end: f64,
}

fn timing(track: &Track, movie_timescale: u32) -> Timing {
    let empty = track.edit.empty as f64 / f64::from(movie_timescale);
    let media_time = if track.edit.duration.is_some() {
        track.edit.media_time
    } else {
        0
    };
    let end = track.presented_end(movie_timescale);
    Timing {
        empty,
        media_time,
        end,
    }
}

fn presentation_times(track: &Track, timing: &Timing) -> Vec<f64> {
    let scale = f64::from(track.timescale);
    let mut dts = 0i64;
    track
        .samples
        .iter()
        .map(|sample| {
            let time =
                timing.empty + (dts + i64::from(sample.cts) - timing.media_time) as f64 / scale;
            dts += i64::from(sample.duration);
            time
        })
        .collect()
}

pub(super) struct Cut {
    pub tracks: Vec<OutTrack>,
    pub start: f64,
    pub end: f64,
    pub keyframe: f64,
}

pub(super) fn cut(
    movie: &Movie,
    keep: &dyn Fn(&Track) -> bool,
    start: f64,
    end: Option<f64>,
    exact: bool,
) -> Result<Cut> {
    let chosen: Vec<&Track> = movie
        .tracks
        .iter()
        .filter(|track| keep(track) && !track.samples.is_empty())
        .collect();
    if chosen.is_empty() {
        return Err(super::common::unsupported("there is no track to cut"));
    }
    let movie_end = chosen
        .iter()
        .map(|track| timing(track, movie.timescale).end)
        .fold(0.0, f64::max);
    let reference = chosen.iter().find(|track| track.is_video()).copied();
    let mut keyframe = start;
    if let Some(track) = reference {
        let times = presentation_times(track, &timing(track, movie.timescale));
        let best = track
            .samples
            .iter()
            .zip(&times)
            .filter(|(sample, time)| sample.sync && **time <= start + 1e-6)
            .map(|(_, time)| *time)
            .fold(f64::NEG_INFINITY, f64::max);
        keyframe = if best.is_finite() {
            best
        } else {
            times.iter().copied().fold(f64::INFINITY, f64::min)
        };
    }
    let begin = if exact {
        start.max(keyframe)
    } else {
        keyframe.min(start)
    };
    let finish = end.unwrap_or(movie_end).min(movie_end);
    if begin >= finish - 1e-6 {
        return Err(invalid(format!(
            "`start` ({start} s) is at or past the end ({finish:.3} s)"
        )));
    }
    let mut tracks = Vec::new();
    for track in chosen {
        let timing = timing(track, movie.timescale);
        let track_start = begin.max(timing.empty);
        let track_end = finish.min(timing.end);
        if track_start >= track_end - 1e-6 {
            continue;
        }
        let scale = f64::from(track.timescale);
        let times = presentation_times(track, &timing);
        if let Some(frame_bytes) = track.pcm_frame {
            let start_frame =
                ((track_start - timing.empty) * scale).round() as i64 + timing.media_time;
            let end_frame = ((track_end - timing.empty) * scale).round() as i64 + timing.media_time;
            let mut samples = Vec::new();
            let mut position = 0i64;
            for sample in &track.samples {
                let length = i64::from(sample.duration);
                let from = start_frame.max(position);
                let to = end_frame.min(position + length);
                if to > from {
                    let skip = (from - position) as u64;
                    let frames = (to - from) as u32;
                    samples.push(Sample {
                        offset: sample.offset + skip * u64::from(frame_bytes),
                        size: frames * frame_bytes,
                        duration: frames,
                        cts: 0,
                        sync: true,
                    });
                }
                position += length;
            }
            let mut edits = Vec::new();
            let lead = ((track_start - begin) * f64::from(movie.timescale)).round() as u64;
            if lead > 0 {
                edits.push((lead, -1));
            }
            let total: u64 = samples
                .iter()
                .map(|sample| u64::from(sample.duration))
                .sum();
            edits.push((mp4::scale(total, track.timescale, movie.timescale), 0));
            tracks.push(OutTrack {
                node: track.node.clone(),
                samples,
                timescale: track.timescale,
                pcm_frame: Some(frame_bytes),
                edits,
                ctts_signed: false,
            });
            continue;
        }
        let all_sync = track.samples.iter().all(|sample| sample.sync);
        let anchor = track
            .samples
            .iter()
            .zip(&times)
            .enumerate()
            .filter(|(_, (sample, time))| (all_sync || sample.sync) && **time <= track_start + 1e-6)
            .map(|(index, _)| index)
            .max()
            .unwrap_or(0);
        let first = if track.is_audio() && all_sync {
            anchor.saturating_sub(if &track.codec == b"mp4a" { 3 } else { 1 })
        } else {
            anchor
        };
        let last = times
            .iter()
            .enumerate()
            .skip(first)
            .filter(|(_, time)| **time < track_end - 1e-9)
            .map(|(index, _)| index + 1)
            .max()
            .unwrap_or(first + 1);
        let samples = track.samples[first..last].to_vec();
        let dts_first: i64 = track.samples[..first]
            .iter()
            .map(|sample| i64::from(sample.duration))
            .sum();
        let media_time =
            (((track_start - timing.empty) * scale).round() as i64 + timing.media_time - dts_first)
                .max(0);
        let mut edits = Vec::new();
        let lead = ((track_start - begin) * f64::from(movie.timescale)).round() as u64;
        if lead > 0 {
            edits.push((lead, -1));
        }
        let available: i64 = samples
            .iter()
            .map(|sample| i64::from(sample.duration))
            .sum::<i64>()
            + samples
                .iter()
                .map(|sample| i64::from(sample.cts))
                .max()
                .unwrap_or(0)
            - media_time;
        let wanted = ((track_end - track_start) * f64::from(movie.timescale)).round() as u64;
        let ceiling = mp4::scale(available.max(0) as u64, track.timescale, movie.timescale);
        edits.push((wanted.min(ceiling.max(1)), media_time));
        tracks.push(OutTrack {
            node: track.node.clone(),
            samples,
            timescale: track.timescale,
            pcm_frame: None,
            edits,
            ctts_signed: track.ctts_signed,
        });
    }
    if tracks.is_empty() {
        return Err(invalid("nothing is left in that time range"));
    }
    Ok(Cut {
        tracks,
        start: begin,
        end: finish,
        keyframe,
    })
}

fn recode_ext(args: &Args, ext: String) -> String {
    if args.opt_str("codec") == Some("prores") && super::reencode::output_ext(args).is_none() {
        "mov".to_owned()
    } else {
        ext
    }
}

fn path_ext(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn upright_ext(input: &Path, movie: &Movie) -> String {
    let ext = match input_ext(input).as_str() {
        "3gp" => "mp4".to_owned(),
        other => other.to_owned(),
    };
    let awkward = movie.tracks.iter().any(|track| {
        track.is_audio()
            && (!super::h264::mp4_audio(track)
                || mp4::sound_entry(track).is_some_and(|entry| entry.version != 0))
    });
    if awkward { "mov".to_owned() } else { ext }
}

fn trim_upright(args: &Args, input: &Path, start: f64, end: Option<f64>) -> Result<Output> {
    let clip = Clip::open(input)?;
    let finish = end.unwrap_or(clip.end).min(clip.end);
    if start >= finish - 1e-6 {
        return Err(invalid(format!(
            "`start` ({start} s) is at or past the end ({finish:.3} s)"
        )));
    }
    let picks = recode::display_order(&clip, start, finish);
    if picks.is_empty() {
        return Err(invalid("nothing is left in that time range"));
    }
    let ext = recode_ext(args, upright_ext(input, &clip.movie));
    let path = video_target(args, input, "trimmed", &ext, &VIDEO_EXTS)?;
    let size = recode::even_size((clip.width, clip.height));
    let encoding = Encoding::choose(args, &[&clip], size, &path_ext(&path))?;
    let audio = if clip.movie.tracks.iter().any(Track::is_audio) {
        cut(&clip.movie, &Track::is_audio, start, Some(finish), true)
            .map(|cut| cut.tracks)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let tracks = 1 + audio.len();
    let fps = clip.fps();
    let written = recode::recode(
        &Recode {
            clip: &clip,
            picks: picks.clone(),
            size,
            turn: Orient::IDENTITY,
            letterbox: false,
            fps,
            codec: encoding.codec,
            depth: encoding.depth,
        },
        audio,
        &path,
        ext == "mov" || encoding.codec.is_prores(),
        &decoded::Timing {
            timescale: None,
            at: &|slot| {
                let index = picks[slot];
                let at = clip.pts[index];
                let length = clip.sample_seconds(index).min(finish - at);
                ((at - start).max(0.0), length.max(1e-3))
            },
        },
    )?;
    Ok(Output::written(
        &[path],
        encoding.describe(json!({
            "start": seconds(start),
            "end": seconds(finish),
            "duration": seconds(written.duration),
            "frames": written.frames,
            "width": written.width,
            "height": written.height,
            "tracks": tracks,
            "re_encoded": true,
        })),
    ))
}

fn video_trim(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let start = args.f64("start")?;
    let end = match (args.opt_f64("end"), args.opt_f64("duration")) {
        (Some(_), Some(_)) => return Err(invalid("pass either `end` or `duration`, not both")),
        (Some(end), None) => Some(end),
        (None, Some(duration)) => Some(start + duration),
        (None, None) => None,
    };
    if end.is_some_and(|end| end <= start) {
        return Err(invalid("`end` must be after `start`"));
    }
    let movie = open_movie(&input)?;
    if !movie.tracks.iter().any(Track::is_video) {
        return Err(super::common::unsupported(
            "the file has no video track; use audio-trimmer for audio",
        ));
    }
    if args.bool("upright") {
        return trim_upright(args, &input, start, end);
    }
    reencode_only(args, "set `upright`")?;
    let exact = args.str("start_mode")? == "exact";
    let cut = cut(
        &movie,
        &|track: &Track| track.is_video() || track.is_audio(),
        start,
        end,
        exact,
    )?;
    let ext = input_ext(&input);
    let path = video_target(args, &input, "trimmed", &ext, &VIDEO_EXTS)?;
    remux(
        &[&input],
        &path,
        &movie,
        copied_ftyp(&movie, &path),
        &cut.tracks,
        &[],
    )?;
    let hidden = movie
        .tracks
        .iter()
        .find(|track| track.is_video() && !track.samples.is_empty())
        .map_or(0, |track| {
            presentation_times(track, &timing(track, movie.timescale))
                .iter()
                .filter(|time| **time >= cut.keyframe - 1e-6 && **time < cut.start - 1e-6)
                .count()
        });
    let mut extra = json!({
        "start": seconds(cut.start),
        "end": seconds(cut.end),
        "duration": seconds(cut.end - cut.start),
        "keyframe": seconds(cut.keyframe),
        "stored_from": seconds(cut.keyframe.min(cut.start)),
        "hidden_frames": hidden,
        "tracks": cut.tracks.len(),
        "re_encoded": false,
    });
    if hidden > 0 {
        if let Some(object) = extra.as_object_mut() {
            drop(object.insert(
                "warnings".to_owned(),
                json!([format!(
                    "the file also stores {hidden} hidden frame{} from the keyframe at {:.3} s up to {:.3} s, because a lossless cut must start decoding at a keyframe; players start at {:.3} s, so the file is larger than the visible {:.3} s needs. Use start_mode keyframe to start the clip at that keyframe instead",
                    if hidden == 1 { "" } else { "s" },
                    cut.keyframe,
                    cut.start,
                    cut.start,
                    cut.end - cut.start
                )]),
            ));
        }
    }
    Ok(Output::written(
        &[path],
        with_source_warnings(extra, std::slice::from_ref(&movie)),
    ))
}

fn extract_audio(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let start = args.f64("start")?;
    let end = args.opt_f64("end");
    if end.is_some_and(|end| end <= start) {
        return Err(invalid("`end` must be after `start`"));
    }
    let from_ext = args
        .opt_path("output")
        .filter(|path| !path.is_dir())
        .and_then(|path| {
            path.extension()
                .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        });
    let format = args
        .opt_str("format")
        .map(str::to_owned)
        .or(from_ext
            .clone()
            .filter(|ext| AUDIO_EXTS.contains(&ext.as_str())))
        .unwrap_or_else(|| "wav".to_owned());
    let layout = args.str("channels")?;
    let reencode = layout != "keep"
        || args.f64("fade_in")? > 0.0
        || args.f64("fade_out")? > 0.0
        || args.opt_int("bitrate").is_some()
        || from_ext.as_deref() == Some("aac");
    let copy_as = CopyAs::for_format(&format).filter(|_| !reencode);
    if copy_as == Some(CopyAs::M4a) && mp4::is_mp4(&input) {
        if let Some(output) = copy_mp4_audio(args, &input, start, end)? {
            return Ok(output);
        }
    } else if let Some(kind) = copy_as.filter(|_| start == 0.0 && end.is_none()) {
        let packets = Packets::open(&input).ok();
        if let Some(packets) = packets.filter(|packets| stream_copy::copyable(packets, kind)) {
            check_output_ext(
                args,
                &[
                    kind.ext(),
                    if kind == CopyAs::Opus {
                        "ogg"
                    } else {
                        kind.ext()
                    },
                ],
            )?;
            let path = output::target(args, Some(&input), "audio", "audio", kind.ext());
            if same_file(&input, &path) || path == input {
                return Err(invalid("`output` must not be the input file"));
            }
            let facts = stream_copy::copy(packets, kind, &input, &path)?;
            return Ok(Output::written(&[path], facts));
        }
    }
    let result = transform(args, "audio", |source| {
        let rate = source.rate;
        let mut stages: Vec<Box<dyn Stage>> = Vec::new();
        if start > 0.0 || end.is_some() {
            stages.push(Box::new(Trim::new(
                source.channels,
                frames_at(start, rate),
                end.map(|end| frames_at(end, rate)),
            )));
        }
        let fade_in = frames_at(args.f64("fade_in")?, rate);
        let fade_out = frames_at(args.f64("fade_out")?, rate);
        if fade_in > 0 || fade_out > 0 {
            stages.push(Box::new(Fade::new(
                source.channels,
                fade_in,
                fade_out,
                Curve::Linear,
            )));
        }
        let channels = match layout {
            "mono" => 1,
            "stereo" => 2,
            _ => source.channels,
        };
        if channels != source.channels {
            stages.push(Box::new(super::dsp::Channels::new(
                source.channels,
                channels,
                super::dsp::Mapping::Fit,
            )));
        }
        Ok(super::common::Plan {
            stages,
            rate,
            channels,
        })
    })?;
    if result.summary.frames == 0 {
        drop(fs::remove_file(&result.summary.path));
        return Err(invalid("the selected range holds no audio"));
    }
    Ok(written(
        &result.summary,
        json!({ "start": seconds(start), "re_encoded": true }),
    ))
}

fn copy_mp4_audio(
    args: &Args,
    input: &Path,
    start: f64,
    end: Option<f64>,
) -> Result<Option<Output>> {
    let input = input.to_path_buf();
    let movie = open_movie(&input)?;
    let track = movie
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .ok_or_else(|| invalid("the video has no audio track"))?;
    if !matches!(
        &track.codec,
        b"mp4a" | b"alac" | b"ac-3" | b"ec-3" | b"Opus" | b"fLaC"
    ) {
        return Ok(None);
    }
    let id = track.id;
    let entry = mp4::sound_entry(track)
        .ok_or_else(|| invalid("the audio track has an unreadable sample description"))?;
    if entry.version != 0 && (&track.codec != b"mp4a" || entry.decoder_config().is_none()) {
        return Ok(None);
    }
    let mut cut = cut(
        &movie,
        &|candidate: &Track| candidate.id == id,
        start,
        end,
        true,
    )?;
    if entry.version != 0 {
        let stsd = entry.iso_stsd(track.codec);
        if let Some(node) = cut
            .tracks
            .first_mut()
            .and_then(|out| out.node.find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"]))
        {
            node.payload = stsd;
        }
    }
    let path = video_target(args, &input, "audio", "m4a", &["m4a"])?;
    remux(
        &[&input],
        &path,
        &movie,
        mp4::ftyp_box(*b"M4A ", &[b"M4A ", b"mp42", b"isom"]),
        &cut.tracks,
        &[],
    )?;
    Ok(Some(Output::written(
        &[path],
        json!({
            "codec": mp4::codec_name(track.codec),
            "duration": seconds(cut.end - cut.start),
            "re_encoded": false,
        }),
    )))
}

pub(super) enum SoundEntry {
    Sowt { channels: u16 },
    Lpcm24 { channels: u32 },
}

impl SoundEntry {
    fn node(&self, rate: u32) -> Node {
        let mut entry = Vec::new();
        entry.extend_from_slice(&[0; 6]);
        entry.extend_from_slice(&1u16.to_be_bytes());
        match self {
            Self::Sowt { channels } => {
                entry.extend_from_slice(&[0; 8]);
                entry.extend_from_slice(&channels.to_be_bytes());
                entry.extend_from_slice(&16u16.to_be_bytes());
                entry.extend_from_slice(&[0; 4]);
                entry.extend_from_slice(&(rate << 16).to_be_bytes());
                Node::leaf(*b"sowt", entry)
            }
            Self::Lpcm24 { channels } => {
                entry.extend_from_slice(&2u16.to_be_bytes());
                entry.extend_from_slice(&[0; 6]);
                entry.extend_from_slice(&3u16.to_be_bytes());
                entry.extend_from_slice(&16u16.to_be_bytes());
                entry.extend_from_slice(&(-2i16).to_be_bytes());
                entry.extend_from_slice(&[0; 2]);
                entry.extend_from_slice(&0x0001_0000u32.to_be_bytes());
                entry.extend_from_slice(&72u32.to_be_bytes());
                entry.extend_from_slice(&f64::from(rate).to_be_bytes());
                for value in [*channels, 0x7F00_0000, 24, 0xC, channels * 3, 1] {
                    entry.extend_from_slice(&value.to_be_bytes());
                }
                Node::leaf(*b"lpcm", entry)
            }
        }
    }
}

pub(super) fn pcm_trak(
    id: u32,
    rate: u32,
    channels: u16,
    frames: u64,
    movie_timescale: u32,
) -> Node {
    sound_trak(
        id,
        rate,
        frames,
        movie_timescale,
        &SoundEntry::Sowt { channels },
    )
}

pub(super) fn sound_trak(
    id: u32,
    rate: u32,
    frames: u64,
    movie_timescale: u32,
    entry: &SoundEntry,
) -> Node {
    let now = mp4::now_1904() as u32;
    let duration = mp4::scale(frames, rate, movie_timescale) as u32;
    let mut tkhd = vec![0, 0, 0, 3];
    tkhd.extend_from_slice(&now.to_be_bytes());
    tkhd.extend_from_slice(&now.to_be_bytes());
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 4]);
    tkhd.extend_from_slice(&duration.to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&1u16.to_be_bytes());
    tkhd.extend_from_slice(&0x0100u16.to_be_bytes());
    tkhd.extend_from_slice(&[0; 2]);
    tkhd.extend_from_slice(&mp4::matrix_bytes(&[
        0x0001_0000,
        0,
        0,
        0,
        0x0001_0000,
        0,
        0,
        0,
        0x4000_0000,
    ]));
    tkhd.extend_from_slice(&[0; 8]);
    let mut mdhd = vec![0, 0, 0, 0];
    mdhd.extend_from_slice(&now.to_be_bytes());
    mdhd.extend_from_slice(&now.to_be_bytes());
    mdhd.extend_from_slice(&rate.to_be_bytes());
    mdhd.extend_from_slice(&(frames as u32).to_be_bytes());
    mdhd.extend_from_slice(&0x55c4u16.to_be_bytes());
    mdhd.extend_from_slice(&[0; 2]);
    let mut hdlr = vec![0, 0, 0, 0];
    hdlr.extend_from_slice(b"mhlr");
    hdlr.extend_from_slice(b"soun");
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"SoundHandler\0");
    let mut dinf_hdlr = vec![0, 0, 0, 0];
    dinf_hdlr.extend_from_slice(b"dhlr");
    dinf_hdlr.extend_from_slice(b"url ");
    dinf_hdlr.extend_from_slice(&[0; 12]);
    dinf_hdlr.extend_from_slice(b"DataHandler\0");
    let mut dref = vec![0, 0, 0, 0];
    dref.extend_from_slice(&1u32.to_be_bytes());
    dref.extend_from_slice(&12u32.to_be_bytes());
    dref.extend_from_slice(b"url ");
    dref.extend_from_slice(&[0, 0, 0, 1]);
    let mut sample_entry = Vec::new();
    entry.node(rate).encode(&mut sample_entry);
    let mut stsd = vec![0, 0, 0, 0];
    stsd.extend_from_slice(&1u32.to_be_bytes());
    stsd.extend_from_slice(&sample_entry);
    Node::parent(
        *b"trak",
        vec![
            Node::leaf(*b"tkhd", tkhd),
            Node::parent(
                *b"mdia",
                vec![
                    Node::leaf(*b"mdhd", mdhd),
                    Node::leaf(*b"hdlr", hdlr),
                    Node::parent(
                        *b"minf",
                        vec![
                            Node::leaf(*b"smhd", vec![0; 8]),
                            Node::leaf(*b"hdlr", dinf_hdlr),
                            Node::leaf(*b"dinf", {
                                let mut bytes = Vec::new();
                                Node::leaf(*b"dref", dref).encode(&mut bytes);
                                bytes
                            }),
                            Node::parent(*b"stbl", vec![Node::leaf(*b"stsd", stsd)]),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn stretched_audio(input: &Path, tempo: f64) -> Result<Option<(u32, u16, Vec<u8>)>> {
    let mut source = match Source::open(input) {
        Ok(source) => source,
        Err(error)
            if matches!(
                crate::spec::ErrorKind::of(&error),
                crate::spec::ErrorKind::Invalid | crate::spec::ErrorKind::Unsupported
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let channels = source.channels.min(2);
    let rate = if source.rate > 65_535 {
        48_000
    } else {
        source.rate
    };
    let mut stages: Vec<Box<dyn Stage>> = Vec::new();
    if source.channels != channels {
        stages.push(Box::new(super::dsp::Channels::new(
            source.channels,
            channels,
            super::dsp::Mapping::Fit,
        )));
    }
    if rate != source.rate {
        stages.push(Box::new(Resample::new(
            channels,
            f64::from(rate) / f64::from(source.rate),
        )?));
    }
    stages.push(Box::new(Stretch::new(channels, rate, tempo)));
    let mut chain = Chain::new(stages);
    let mut bytes = Vec::new();
    let push = |samples: &[f32], bytes: &mut Vec<u8>| -> Result<()> {
        if bytes.len() > (1 << 30) {
            return Err(super::common::unsupported(
                "the soundtrack is too long to time-stretch in memory; use `audio` drop",
            ));
        }
        for &sample in samples {
            let value = (f64::from(sample) * 32_768.0)
                .round()
                .clamp(-32_768.0, 32_767.0) as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        Ok(())
    };
    while let Some(block) = source.next_block()? {
        let out = chain.push(block)?;
        push(out, &mut bytes)?;
    }
    let tail = chain.finish()?;
    push(tail, &mut bytes)?;
    Ok(Some((rate, channels as u16, bytes)))
}

fn stretched_track(
    id: u32,
    (rate, channels, length): (u32, u16, usize),
    lead: u64,
    movie_timescale: u32,
) -> OutTrack {
    let frame = u32::from(channels) * 2;
    let frames = length as u64 / u64::from(frame);
    let chunk = u64::from(rate / 2).max(1);
    let mut samples = Vec::new();
    let mut done = 0u64;
    while done < frames {
        let count = chunk.min(frames - done);
        samples.push(Sample {
            offset: GENERATED,
            size: (count * u64::from(frame)) as u32,
            duration: count as u32,
            cts: 0,
            sync: true,
        });
        done += count;
    }
    let mut edits = Vec::new();
    if lead > 0 {
        edits.push((lead, -1));
    }
    edits.push((mp4::scale(frames, rate, movie_timescale), 0));
    OutTrack {
        node: pcm_trak(id, rate, channels, frames, movie_timescale),
        samples,
        timescale: rate,
        pcm_frame: Some(frame),
        edits,
        ctts_signed: false,
    }
}

fn source_rate(track: &Track) -> Option<(u64, u64)> {
    let durations: Vec<u32> = track.samples.iter().map(|sample| sample.duration).collect();
    rational_frame_rate(track.timescale, &durations)
        .map(|(num, den)| (u64::from(num), u64::from(den)))
}

fn video_speed(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let speed = args.f64("speed")?;
    let keep_audio = args.str("audio")? == "keep";
    let max_fps = args.f64("max_fps")?;
    let movie = open_movie(&input)?;
    let videos: Vec<&Track> = movie
        .tracks
        .iter()
        .filter(|track| track.is_video() && !track.samples.is_empty())
        .collect();
    if videos.is_empty() {
        return Err(super::common::unsupported(
            "the file has no video track; use audio-speed or audio-tempo for audio",
        ));
    }
    let factor = recode::rational(speed);
    let natural = videos
        .first()
        .and_then(|track| source_rate(track))
        .map(|(num, den)| recode::reduce(num * factor.0, den * factor.1));
    let too_fast = natural.is_some_and(|(num, den)| num as f64 / den as f64 > max_fps + 1e-6);
    if args.bool("upright") || too_fast || natural.is_none() {
        let rate = natural.filter(|_| !too_fast);
        return speed_reencoded(args, &input, speed, keep_audio, rate.ok_or(max_fps));
    }
    reencode_only(args, "set `upright`, or speed up past `max_fps`")?;
    let has_audio = movie.tracks.iter().any(Track::is_audio);
    let mut tracks = Vec::new();
    for track in &videos {
        let mut out = OutTrack::from_track(track);
        let durations: Vec<u32> = out.samples.iter().map(|sample| sample.duration).collect();
        let (timescale, ticks) = paced_durations(track.timescale, &durations, factor);
        let source_ticks: u64 = durations.iter().map(|duration| u64::from(*duration)).sum();
        let media: u64 = ticks.iter().map(|duration| u64::from(*duration)).sum();
        for (sample, duration) in out.samples.iter_mut().zip(&ticks) {
            sample.duration = *duration;
        }
        let ratio = media as f64 / source_ticks.max(1) as f64;
        for sample in &mut out.samples {
            sample.cts = (f64::from(sample.cts) * ratio).round() as i32;
        }
        for edit in &mut out.edits {
            if edit.1 >= 0 {
                edit.1 = (edit.1 as f64 * ratio).round() as i64;
            }
            edit.0 = (edit.0 as f64 / speed).round() as u64;
        }
        out.timescale = timescale;
        tracks.push(out);
    }
    let mut generated: Vec<u8> = Vec::new();
    let mut audio_facts = json!("none");
    let mut ext = input_ext(&input);
    if has_audio && keep_audio {
        if let Some((rate, channels, bytes)) = stretched_audio(&input, speed)? {
            let id = movie.tracks.iter().map(|track| track.id).max().unwrap_or(0) + 1;
            let lead = videos
                .iter()
                .map(|track| track.edit.empty)
                .min()
                .unwrap_or(0);
            let lead = (lead as f64 / speed).round() as u64;
            tracks.push(stretched_track(
                id,
                (rate, channels, bytes.len()),
                lead,
                movie.timescale,
            ));
            generated = bytes;
            audio_facts = json!("time-stretched to 16-bit PCM");
            "mov".clone_into(&mut ext);
        }
    } else if has_audio {
        audio_facts = json!("removed");
    }
    let allowed: &[&str] = if ext == "mov" { &["mov"] } else { &VIDEO_EXTS };
    let path = video_target(args, &input, "speed", &ext, allowed)?;
    let ftyp = copied_ftyp(&movie, &path);
    let mut sources: Vec<&[u8]> = vec![&[]; tracks.len()];
    if let Some(last) = sources.last_mut() {
        *last = &generated;
    }
    remux(&[&input], &path, &movie, ftyp, &tracks, &sources)?;
    let duration = tracks
        .iter()
        .map(|track| {
            track
                .edits
                .iter()
                .map(|(duration, _)| *duration)
                .sum::<u64>() as f64
                / f64::from(movie.timescale)
        })
        .fold(0.0, f64::max);
    let fps = natural.map_or(Value::Null, |(num, den)| round(num as f64 / den as f64, 3));
    Ok(Output::written(
        &[path],
        with_source_warnings(
            json!({
                "speed": round(speed, 5),
                "duration": seconds(duration),
                "fps": fps,
                "audio": audio_facts,
                "video_re_encoded": false,
            }),
            std::slice::from_ref(&movie),
        ),
    ))
}

fn paced_durations(timescale: u32, durations: &[u32], (num, den): (u64, u64)) -> (u32, Vec<u32>) {
    let (scaled, step) = recode::reduce(u64::from(timescale) * num, den);
    let exact: Option<Vec<u32>> = durations
        .iter()
        .map(|duration| u32::try_from(u64::from(*duration) * step).ok())
        .collect();
    if let (Ok(scaled), Some(ticks)) = (u32::try_from(scaled), exact) {
        return (scaled, ticks);
    }
    let speed = num as f64 / den as f64;
    let ticks = durations
        .iter()
        .map(|duration| ((f64::from(*duration) / speed).round() as u32).max(1))
        .collect();
    (timescale, ticks)
}

fn speed_reencoded(
    args: &Args,
    input: &Path,
    speed: f64,
    keep_audio: bool,
    rate: std::result::Result<(u64, u64), f64>,
) -> Result<Output> {
    let clip = Clip::open(input)?;
    let (num, den) =
        rate.unwrap_or_else(|max_fps| recode::rational((clip.fps() * speed).min(max_fps)));
    let (timescale, _) = recode::pace_timescale((num, den)).ok_or_else(|| {
        invalid("the output frame rate cannot be stored; pick a rounder `max_fps`")
    })?;
    let step = den as f64 / num as f64;
    let start = clip.first_pts();
    let count = ((clip.duration() / speed / step).round() as usize).max(1);
    let times: Vec<f64> = clip.order.iter().map(|&index| clip.pts[index]).collect();
    let picks: Vec<usize> = (0..count)
        .map(|slot| {
            let at = start + slot as f64 * step * speed + 1e-6;
            clip.order[times.partition_point(|time| *time <= at).max(1) - 1]
        })
        .collect();
    let has_audio = clip.movie.tracks.iter().any(Track::is_audio);
    let stretched = if has_audio && keep_audio {
        stretched_audio(input, speed)?
    } else {
        None
    };
    let ext = if stretched.is_some() {
        "mov".to_owned()
    } else {
        recode_ext(args, input_ext(input))
    };
    let allowed: &[&str] = if ext == "mov" { &["mov"] } else { &VIDEO_EXTS };
    let path = video_target(args, input, "speed", &ext, allowed)?;
    let size = recode::even_size((clip.width, clip.height));
    let encoding = Encoding::choose(args, &[&clip], size, &path_ext(&path))?;
    let mov = ext == "mov" || encoding.codec.is_prores();
    let staged = Temp(path.with_extension("kimoyo-video.mp4"));
    let written = recode::recode(
        &Recode {
            clip: &clip,
            picks,
            size,
            turn: Orient::IDENTITY,
            letterbox: false,
            fps: num as f64 / den as f64,
            codec: encoding.codec,
            depth: encoding.depth,
        },
        Vec::new(),
        &staged.0,
        mov,
        &decoded::Timing {
            timescale: Some(timescale),
            at: &|slot| (slot as f64 * step, step),
        },
    )?;
    let video = mp4::read(&staged.0)?;
    let mut tracks: Vec<OutTrack> = video.tracks.iter().map(OutTrack::from_track).collect();
    let mut generated: Vec<u8> = Vec::new();
    let audio_facts = match stretched {
        Some((rate, channels, bytes)) => {
            let id = video.tracks.iter().map(|track| track.id).max().unwrap_or(0) + 1;
            tracks.push(stretched_track(
                id,
                (rate, channels, bytes.len()),
                0,
                video.timescale,
            ));
            generated = bytes;
            "time-stretched to 16-bit PCM"
        }
        None if has_audio && keep_audio => "none",
        None if has_audio => "removed",
        None => "none",
    };
    let ftyp = copied_ftyp(&video, &path);
    let mut sources: Vec<&[u8]> = vec![&[]; tracks.len()];
    if let Some(last) = sources.last_mut().filter(|_| !generated.is_empty()) {
        *last = &generated;
    }
    remux(&[&staged.0], &path, &video, ftyp, &tracks, &sources)?;
    drop(staged);
    Ok(Output::written(
        &[path],
        encoding.describe(json!({
            "speed": round(speed, 5),
            "duration": seconds(written.duration),
            "fps": round(num as f64 / den as f64, 3),
            "frames": written.frames,
            "width": written.width,
            "height": written.height,
            "audio": audio_facts,
            "video_re_encoded": true,
        })),
    ))
}

pub(super) fn stsd_of(track: &Track) -> Option<&[u8]> {
    track
        .node
        .find(&[b"mdia", b"minf", b"stbl", b"stsd"])
        .map(|node| node.payload.as_slice())
}

pub(super) fn concat_tracks(movie: &Movie) -> Vec<&Track> {
    movie
        .tracks
        .iter()
        .filter(|track| (track.is_video() || track.is_audio()) && !track.samples.is_empty())
        .collect()
}

fn push_edit(
    edits: &mut Vec<(u64, i64)>,
    duration: u64,
    media_time: i64,
    timescale: u32,
    movie_timescale: u32,
) {
    if duration == 0 {
        return;
    }
    if let Some(last) = edits.last_mut() {
        if media_time < 0 && last.1 < 0 {
            last.0 += duration;
            return;
        }
        if media_time >= 0 && last.1 >= 0 {
            let follows = last.1 + mp4::scale(last.0, movie_timescale, timescale) as i64;
            if (media_time - follows).abs() <= 1 {
                last.0 += duration;
                return;
            }
        }
    }
    edits.push((duration, media_time));
}

fn sound_format(clips: &[Clip]) -> Option<(u32, usize)> {
    clips
        .iter()
        .find_map(|clip| Source::open(&clip.path).ok())
        .map(|source| {
            let rate = if source.rate > 65_535 {
                48_000
            } else {
                source.rate
            };
            (rate, source.channels.clamp(1, 2))
        })
}

fn write_fitted(
    writer: &mut Writer,
    path: &Path,
    (rate, channels): (u32, usize),
    frames: u64,
) -> Result<()> {
    let mut remaining = frames as usize * channels;
    let take = |samples: &[f32], writer: &mut Writer, remaining: &mut usize| -> Result<()> {
        let count = samples.len().min(*remaining);
        writer.write(&samples[..count])?;
        *remaining -= count;
        Ok(())
    };
    if let Ok(mut source) = Source::open(path) {
        let mut stages: Vec<Box<dyn Stage>> = Vec::new();
        if source.channels != channels {
            stages.push(Box::new(super::dsp::Channels::new(
                source.channels,
                channels,
                super::dsp::Mapping::Fit,
            )));
        }
        if source.rate != rate {
            stages.push(Box::new(Resample::new(
                channels,
                f64::from(rate) / f64::from(source.rate),
            )?));
        }
        let mut chain = Chain::new(stages);
        while remaining > 0 {
            let Some(block) = source.next_block()? else {
                break;
            };
            let out = chain.push(block)?;
            take(out, writer, &mut remaining)?;
        }
        if remaining > 0 {
            let tail = chain.finish()?;
            take(tail, writer, &mut remaining)?;
        }
    }
    let silence = vec![0.0f32; 4_096 * channels];
    while remaining > 0 {
        let count = remaining.min(silence.len());
        writer.write(&silence[..count])?;
        remaining -= count;
    }
    Ok(())
}

fn concat_reencoded(args: &Args, inputs: &[PathBuf], path: &Path) -> Result<Output> {
    let clips: Vec<Clip> = inputs
        .iter()
        .map(|input| Clip::open(input))
        .collect::<Result<_>>()?;
    let first = clips
        .first()
        .ok_or_else(|| invalid("give at least two videos"))?;
    let size = match (args.opt_int("width"), args.opt_int("height")) {
        (Some(width), Some(height)) => recode::even_size((
            usize::try_from(width).context("`width` is out of range")?,
            usize::try_from(height).context("`height` is out of range")?,
        )),
        (None, None) => recode::even_size((first.width, first.height)),
        _ => return Err(invalid("set `width` and `height` together")),
    };
    let fps = first.fps();
    let all: Vec<&Clip> = clips.iter().collect();
    let encoding = Encoding::choose(args, &all, size, &path_ext(path))?;
    let mov = path_ext(path) == "mov";
    let mut parts = Vec::with_capacity(clips.len());
    let mut lengths = Vec::with_capacity(clips.len());
    for (index, clip) in clips.iter().enumerate() {
        let part = Temp(path.with_extension(format!("kimoyo-part{index}.mp4")));
        let picks = clip.order.clone();
        let origin = clip.first_pts();
        let written = recode::recode(
            &Recode {
                clip,
                picks: picks.clone(),
                size,
                turn: Orient::IDENTITY,
                letterbox: true,
                fps,
                codec: encoding.codec,
                depth: encoding.depth,
            },
            Vec::new(),
            &part.0,
            mov,
            &decoded::Timing {
                timescale: Some(90_000),
                at: &|slot| {
                    let index = picks[slot];
                    (
                        (clip.pts[index] - origin).max(0.0),
                        clip.sample_seconds(index),
                    )
                },
            },
        )?;
        lengths.push(written.duration);
        parts.push(part);
    }
    let paths: Vec<PathBuf> = parts.iter().map(|part| part.0.clone()).collect();
    let movies: Vec<Movie> = paths
        .iter()
        .map(|part| mp4::read(part))
        .collect::<Result<_>>()?;
    let sound = sound_format(&clips);
    let joined_path = Temp(path.with_extension("kimoyo-joined.mp4"));
    let target = if sound.is_some() {
        joined_path.0.as_path()
    } else {
        path
    };
    let joined = join(&paths, &movies, target)?;
    drop(parts);
    let mut audio_note = "none";
    if let Some(format) = sound {
        let audio = Temp::near(path);
        let spec = super::encode::Spec {
            container: super::encode::Container::Lossy(super::lossy::Codec::M4a),
            depth: super::encode::Depth::I16,
            kbps: Some(192),
        };
        let mut writer = Writer::create(&audio.0, spec, format.0, format.1)?;
        let mut done = 0u64;
        let mut elapsed = 0.0;
        for (clip, length) in clips.iter().zip(&lengths) {
            elapsed += length;
            let end = (elapsed * f64::from(format.0)).round() as u64;
            write_fitted(&mut writer, &clip.path, format, end.saturating_sub(done))?;
            done = end.max(done);
        }
        drop(writer.finish()?);
        let movie = mp4::read(&joined_path.0)?;
        super::soundtrack::finish_movie(&joined_path.0, &movie, &audio, path)?;
        audio_note = "fitted to each clip and encoded as AAC";
    }
    Ok(Output::written(
        &[path.to_path_buf()],
        encoding.describe(json!({
            "input_count": inputs.len(),
            "duration": joined.duration,
            "input_durations": Value::Array(lengths.iter().map(|length| seconds(*length)).collect()),
            "width": size.0,
            "height": size.1,
            "audio": audio_note,
            "tracks": joined.tracks + usize::from(sound.is_some()),
            "re_encoded": true,
        })),
    ))
}

fn video_concat(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let first_input = inputs
        .first()
        .ok_or_else(|| invalid("give at least two videos"))?;
    if args.str("mode")? == "reencode" {
        let ext = recode_ext(args, input_ext(first_input));
        let path = video_target(args, first_input, "joined", &ext, &VIDEO_EXTS)?;
        if inputs.iter().any(|input| same_file(input, &path)) {
            return Err(invalid("`output` must not be one of the inputs"));
        }
        return concat_reencoded(args, &inputs, &path);
    }
    reencode_only(args, "set `mode` to reencode")?;
    if args.has("width") || args.has("height") {
        return Err(invalid(
            "`width` and `height` apply only when the videos are re-encoded; set `mode` to reencode",
        ));
    }
    let movies: Vec<Movie> = inputs
        .iter()
        .map(|input| open_movie(input))
        .collect::<Result<_>>()?;
    let base = &movies[0];
    let reference = concat_tracks(base);
    if reference.is_empty() {
        return Err(super::common::unsupported(format!(
            "{} has no video or audio track",
            first_input.display()
        )));
    }
    for (input, movie) in inputs.iter().zip(&movies).skip(1) {
        let tracks = concat_tracks(movie);
        if tracks.len() != reference.len() {
            return Err(super::common::unsupported(format!(
                "{} has {} video and audio tracks but {} has {}; every file needs the same tracks",
                input.display(),
                tracks.len(),
                first_input.display(),
                reference.len()
            )));
        }
        for (index, (track, wanted)) in tracks.iter().zip(&reference).enumerate() {
            let same = track.handler == wanted.handler
                && track.codec == wanted.codec
                && track.timescale == wanted.timescale
                && track.pcm_frame == wanted.pcm_frame
                && stsd_of(track) == stsd_of(wanted);
            if !same {
                return Err(super::common::unsupported(format!(
                    "track {} of {} ({} {}) is encoded differently from {} ({} {}); joining without re-encoding needs identical codec settings",
                    index + 1,
                    input.display(),
                    track_kind(track),
                    mp4::codec_name(track.codec),
                    first_input.display(),
                    track_kind(wanted),
                    mp4::codec_name(wanted.codec)
                )));
            }
        }
    }
    let ext = input_ext(first_input);
    let path = video_target(args, first_input, "joined", &ext, &VIDEO_EXTS)?;
    if inputs.iter().any(|input| same_file(input, &path)) {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let joined = join(&inputs, &movies, &path)?;
    Ok(Output::written(
        &[path],
        with_source_warnings(
            json!({
                "input_count": inputs.len(),
                "duration": joined.duration,
                "input_durations": Value::Array(joined.durations),
                "tracks": joined.tracks,
                "re_encoded": false,
            }),
            &movies,
        ),
    ))
}

pub(super) struct Joined {
    pub duration: Value,
    pub durations: Vec<Value>,
    pub tracks: usize,
}

pub(super) fn join(inputs: &[PathBuf], movies: &[Movie], path: &Path) -> Result<Joined> {
    let base = &movies[0];
    let reference = concat_tracks(base);
    let out_scale = base.timescale;
    let mut outs: Vec<OutTrack> = reference
        .iter()
        .map(|track| OutTrack {
            node: track.node.clone(),
            samples: Vec::new(),
            timescale: track.timescale,
            pcm_frame: track.pcm_frame,
            edits: Vec::new(),
            ctts_signed: false,
        })
        .collect();
    let mut media_base = vec![0i64; outs.len()];
    let mut durations = Vec::with_capacity(movies.len());
    for (file_index, movie) in movies.iter().enumerate() {
        let tracks = concat_tracks(movie);
        let presented: Vec<u64> = tracks
            .iter()
            .map(|track| {
                (track.presented_seconds(movie.timescale) * f64::from(out_scale)).round() as u64
            })
            .zip(&tracks)
            .map(|(presented, track)| {
                presented + mp4::scale(track.edit.empty, movie.timescale, out_scale)
            })
            .collect();
        let file_length = presented.iter().copied().max().unwrap_or(0);
        durations.push(seconds(file_length as f64 / f64::from(out_scale)));
        let last_file = file_index + 1 == movies.len();
        for (index, track) in tracks.iter().enumerate() {
            let out = &mut outs[index];
            let base_time = media_base[index];
            let empty = mp4::scale(track.edit.empty, movie.timescale, out_scale);
            push_edit(&mut out.edits, empty, -1, track.timescale, out_scale);
            let (length, media_time) = match track.edit.duration {
                Some(duration) => (
                    mp4::scale(duration, movie.timescale, out_scale),
                    track.edit.media_time,
                ),
                None => (
                    mp4::scale(track.total_duration(), track.timescale, out_scale),
                    0,
                ),
            };
            push_edit(
                &mut out.edits,
                length,
                media_time.max(0) + base_time,
                track.timescale,
                out_scale,
            );
            if !last_file && presented[index] < file_length {
                push_edit(
                    &mut out.edits,
                    file_length - presented[index],
                    -1,
                    track.timescale,
                    out_scale,
                );
            }
            out.ctts_signed |= track.ctts_signed;
            out.samples
                .extend(track.samples.iter().map(|sample| Sample {
                    offset: mp4::from_source(file_index, sample.offset),
                    ..*sample
                }));
            media_base[index] += track.total_duration() as i64;
        }
    }
    let sources: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    remux(&sources, path, base, copied_ftyp(base, path), &outs, &[])?;
    let total = outs
        .iter()
        .map(|track| {
            track
                .edits
                .iter()
                .map(|(duration, _)| *duration)
                .sum::<u64>()
        })
        .max()
        .unwrap_or(0);
    Ok(Joined {
        duration: seconds(total as f64 / f64::from(out_scale)),
        durations,
        tracks: outs.len(),
    })
}

#[cfg(test)]
#[path = "video_tests.rs"]
pub(crate) mod tests;
