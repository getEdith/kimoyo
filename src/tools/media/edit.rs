use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read as _, Seek as _, SeekFrom, Write as _};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::common::{
    BITRATE, BITS, FORMAT, INPUT, OUTPUT, Plan, SECONDS_MAX, audio_target, empty_check, frames_at,
    invalid, json_extra, seconds, transform, written,
};
use super::decode::Source;
use super::dsp::{
    Chain, Channels, Curve, Fade, Gain, Mapping, Resample, Silence, Stage, Stretch, Trim,
    db_to_gain,
};
use super::encode::{Spec, Writer, db, round};
use super::leveler::{self, Leveler, Settings};
use super::loudness::{Limiter, Loudness, Meter};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, files, flag, float, int};
use crate::{aliases, examples, params};

const FADE_IN: Param = float("fade_in", "Fade-in length in seconds", 0.0, 60.0).default("0");
const FADE_OUT: Param = float("fade_out", "Fade-out length in seconds", 0.0, 60.0).default("0");
const CURVE: Param = choice(
    "curve",
    "Fade shape",
    &["linear", "equal-power", "exponential", "logarithmic"],
)
.default("linear");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-trimmer",
            Category::Media,
            "Cut a section out of an audio file by start and end time, with optional fades",
            params![
                INPUT,
                float("start", "Start time in seconds", 0.0, SECONDS_MAX).default("0"),
                float("end", "End time in seconds; defaults to the end of the file", 0.001, SECONDS_MAX).optional(),
                float("duration", "Length to keep in seconds, instead of `end`", 0.001, SECONDS_MAX).optional(),
                FADE_IN,
                FADE_OUT,
                CURVE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_trimmer,
        )
        .examples(examples![
            example("Keep one second from 0.5 s", r##"{"input":"{wav}","start":0.5,"end":1.5,"output":"{out}/clip.wav"}"##).expect("duration: 1.0"),
            example("Half a second with fades, as FLAC", r##"{"input":"{wav}","start":1,"duration":0.5,"fade_in":0.1,"fade_out":0.1,"output":"{out}/clip.flac"}"##).expect("frames: 22050"),
        ])
        .writes()
        .aliases(aliases![
            alias("audio-cutter", "Cut a clip out of an audio file"),
            alias("trim-audio", "Trim audio to a start and end time"),
            alias("mp3-cutter", "Cut a section out of an MP3 and save it as MP3, WAV or FLAC"),
            alias("ringtone-maker", "Cut a short clip with fades for a ringtone"),
        ]),
        Tool::new(
            "audio-fade",
            Category::Media,
            "Add a fade-in and/or fade-out to an audio file",
            params![INPUT, FADE_IN, FADE_OUT, CURVE, FORMAT, BITS, BITRATE, OUTPUT],
            audio_fade,
        )
        .examples(examples![
            example("Fade in and out", r##"{"input":"{wav}","fade_in":0.5,"fade_out":1,"output":"{out}/faded.wav"}"##).expect("duration: 2.6"),
            example("Equal-power fade-out", r##"{"input":"{wav2}","fade_out":0.5,"curve":"equal-power","output":"{out}/fade-out.wav"}"##).expect("fade_out: 0.5"),
        ])
        .writes()
        .aliases(aliases![
            alias("fade-in-audio", "Fade audio in from silence"),
            alias("fade-out-audio", "Fade audio out to silence"),
        ]),
        Tool::new(
            "audio-volume",
            Category::Media,
            "Make audio louder or quieter by a gain in dB, with optional fades",
            params![
                INPUT,
                float("gain_db", "Gain in decibels; negative values make it quieter", -60.0, 40.0),
                FADE_IN,
                FADE_OUT,
                CURVE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_volume,
        )
        .examples(examples![
            example("Make it 6 dB quieter", r##"{"input":"{wav}","gain_db":-6,"output":"{out}/quieter.wav"}"##).expect("gain_db: -6"),
            example("Boost with a short fade-in", r##"{"input":"{wav2}","gain_db":3,"fade_in":0.2,"output":"{out}/louder.flac"}"##).expect("format: FLAC 16-bit"),
        ])
        .writes()
        .aliases(aliases![
            alias("change-audio-volume", "Raise or lower the volume of an audio file"),
            alias("volume-booster", "Make quiet audio louder"),
            alias("audio-gain", "Apply a gain in dB"),
        ]),
        Tool::new(
            "normalize-audio",
            Category::Media,
            "Set the level so the loudest peak or the integrated loudness (LUFS) hits a target, or even out the loudness over time",
            params![
                INPUT,
                choice("mode", "Normalize the sample peak, the EBU R128 integrated loudness with one gain, or the loudness over time with a gain that follows the program (dynamic)", &["peak", "loudness", "dynamic"]).default("peak"),
                float("target_db", "Peak target in dBFS (peak mode)", -60.0, 0.0).default("-1"),
                float("target_lufs", "Loudness target in LUFS (loudness and dynamic modes)", -60.0, -5.0).default("-14"),
                float("range_lu", "Loudness range kept in dynamic mode, in LU: stretches louder or quieter than half of it around the target are pulled back", 1.0, 50.0).default("11"),
                float("ceiling_db", "Highest allowed peak in loudness mode, in dBFS (or dBTP with peak: true); the gain is reduced to respect it unless `limit` is set", -20.0, 0.0).default("-1"),
                choice("peak", "What the ceiling measures: the sample peak, or the true peak between samples (4x oversampled, as EBU R128 does)", &["sample", "true"]).default("sample"),
                flag("limit", "Keep the loudness target and run a true-peak limiter at the ceiling instead of lowering the gain"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            normalize_audio,
        )
        .examples(examples![
            example("Peak to -1 dBFS", r##"{"input":"{wav}","output":"{out}/normalized.wav"}"##).expect("peak_dbfs: -1"),
            example("Loudness to -16 LUFS", r##"{"input":"{wav}","mode":"loudness","target_lufs":-16,"output":"{out}/podcast.wav"}"##).expect("mode: loudness"),
            example("Even out a recording at -16 LUFS", r##"{"input":"{wav}","mode":"dynamic","target_lufs":-16,"ceiling_db":-1.5,"range_lu":11,"output":"{out}/even.wav"}"##).expect("mode: dynamic"),
            example("Hold -9 LUFS under a -9 dBTP limiter", r##"{"input":"{wav}","mode":"loudness","target_lufs":-9,"ceiling_db":-9,"peak":"true","limit":true,"bits":24,"output":"{out}/master.wav"}"##).expect("limiter: true"),
        ])
        .writes()
        .aliases(aliases![
            alias("audio-normalizer", "Normalize audio to a peak or loudness target"),
            alias("loudness-normalizer", "Normalize to a LUFS target").preset(&[("mode", "loudness")]),
            alias("lufs-normalizer", "Normalize to a LUFS target").preset(&[("mode", "loudness")]),
        ]),
        Tool::new(
            "audio-speed",
            Category::Media,
            "Speed up or slow down audio like a tape: pitch follows the speed",
            params![
                INPUT,
                float("speed", "Speed factor; 2 is twice as fast and an octave higher", 0.25, 4.0),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_speed,
        )
        .examples(examples![
            example("Twice as fast", r##"{"input":"{wav}","speed":2,"output":"{out}/fast.wav"}"##).expect("duration: 1.3"),
            example("Half speed, an octave lower", r##"{"input":"{wav2}","speed":0.5,"output":"{out}/slow.wav"}"##).expect("duration: 2.0"),
        ])
        .writes()
        .aliases(aliases![
            alias("change-audio-speed", "Change playback speed, pitch included"),
            alias("nightcore", "Speed audio up with the pitch").preset(&[("speed", "1.25")]),
            alias("slowed-audio", "Slow audio down with the pitch").preset(&[("speed", "0.8")]),
        ]),
        Tool::new(
            "audio-tempo",
            Category::Media,
            "Change the tempo of audio while keeping its pitch (WSOLA time-stretch)",
            params![
                INPUT,
                float("tempo", "Tempo factor; 1.5 is 50% faster, 0.75 is 25% slower", 0.25, 4.0),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_tempo,
        )
        .examples(examples![
            example("30% faster, same pitch", r##"{"input":"{wav}","tempo":1.3,"output":"{out}/faster.wav"}"##).expect("duration: 2.0"),
            example("Slow down to 80%", r##"{"input":"{wav2}","tempo":0.8,"output":"{out}/slower.wav"}"##).expect("duration: 1.25"),
        ])
        .writes()
        .aliases(aliases![
            alias("change-tempo", "Faster or slower audio without changing pitch"),
            alias("time-stretch", "Stretch audio in time keeping the pitch"),
        ]),
        Tool::new(
            "audio-pitch",
            Category::Media,
            "Shift the pitch of audio by semitones while keeping its length",
            params![
                INPUT,
                float("semitones", "Pitch shift in semitones; 12 is one octave up", -24.0, 24.0),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_pitch,
        )
        .examples(examples![
            example("One octave up, same length", r##"{"input":"{wav2}","semitones":12,"output":"{out}/octave.wav"}"##).expect("duration: 1.0"),
            example("Three semitones down", r##"{"input":"{wav}","semitones":-3,"output":"{out}/lower.wav"}"##).expect("semitones: -3"),
        ])
        .writes()
        .aliases(aliases![
            alias("pitch-shifter", "Shift pitch keeping the duration"),
            alias("change-pitch", "Raise or lower the pitch of audio"),
        ]),
        Tool::new(
            "reverse-audio",
            Category::Media,
            "Reverse audio so it plays backwards",
            params![INPUT, FORMAT, BITS, BITRATE, OUTPUT],
            reverse_audio,
        )
        .examples(examples![
            example("Play backwards", r##"{"input":"{wav}","output":"{out}/reversed.wav"}"##).expect("frames: 114660"),
        ])
        .writes()
        .aliases(aliases![alias("audio-reverser", "Play a recording backwards")]),
        Tool::new(
            "remove-silence",
            Category::Media,
            "Cut long pauses and silent starts and ends out of audio",
            params![
                INPUT,
                float("threshold_db", "Level below which audio counts as silence, in dBFS", -90.0, -10.0).default("-45"),
                float("min_silence", "Only remove pauses at least this long, in seconds", 0.05, 60.0).default("0.5"),
                float("padding", "Silence kept on each side of a cut, in seconds", 0.0, 2.0).default("0.1"),
                choice("cut", "pauses cuts silent starts and ends and every pause of at least `min_silence`; ends cuts only the silence before the first sound and after the last", &["pauses", "ends"]).default("pauses"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            remove_silence,
        )
        .examples(examples![
            example("Cut pauses longer than half a second", r##"{"input":"{wav}","output":"{out}/tight.wav"}"##).expect("pauses_removed: 1"),
            example("Only cut pauses of a second or more", r##"{"input":"{wav}","min_silence":1,"output":"{out}/kept.wav"}"##).expect("pauses_removed: 0"),
            example("Only trim the silent start and end", r##"{"input":"{wav}","cut":"ends","output":"{out}/ends.wav"}"##).expect("pauses_removed: 0"),
        ])
        .writes()
        .aliases(aliases![
            alias("silence-remover", "Remove pauses from a recording"),
            alias("trim-silence", "Remove silence at the start and end and long pauses"),
        ]),
        Tool::new(
            "audio-channels",
            Category::Media,
            "Mix to mono, duplicate to stereo, swap left and right, or extract one channel",
            params![
                INPUT,
                choice("mode", "mono mixes all channels, left/right keep one channel as mono, stereo makes dual-mono stereo, swap exchanges left and right", &["mono", "left", "right", "stereo", "swap"]),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_channels,
        )
        .examples(examples![
            example("Stereo to mono", r##"{"input":"{wav}","mode":"mono","output":"{out}/mono.wav"}"##).expect("channels: 1"),
            example("Mono to stereo", r##"{"input":"{wav2}","mode":"stereo","output":"{out}/stereo.wav"}"##).expect("channels: 2"),
            example("Swap left and right", r##"{"input":"{wav}","mode":"swap","output":"{out}/swapped.wav"}"##).expect("mode: swap"),
        ])
        .writes()
        .aliases(aliases![
            alias("stereo-to-mono", "Mix stereo audio down to mono").preset(&[("mode", "mono")]),
            alias("mono-to-stereo", "Duplicate mono audio to both stereo channels").preset(&[("mode", "stereo")]),
            alias("swap-channels", "Swap the left and right channels").preset(&[("mode", "swap")]),
            alias("extract-left-channel", "Keep only the left channel").preset(&[("mode", "left")]),
            alias("extract-right-channel", "Keep only the right channel").preset(&[("mode", "right")]),
        ]),
        Tool::new(
            "audio-converter",
            Category::Media,
            "Convert audio or a video's soundtrack between WAV, FLAC, AIFF, MP3, AAC (M4A), Opus and Ogg Vorbis, with a bitrate for lossy output, optionally resampled or remixed to mono or stereo; to trim, fade or copy a video's soundtrack without re-encoding, use extract-audio",
            params![
                INPUT,
                FORMAT,
                BITS,
                BITRATE,
                int("rate", "Output sample rate in Hz; defaults to the source rate", 8_000, 192_000).optional(),
                choice("channels", "Channel layout of the output", &["keep", "mono", "stereo"]).default("keep"),
                OUTPUT,
            ],
            audio_converter,
        )
        .examples(examples![
            example("WAV to FLAC", r##"{"input":"{wav}","output":"{out}/voice.flac"}"##).expect("format: FLAC 16-bit"),
            example("Resample to 22.05 kHz mono", r##"{"input":"{wav}","rate":22050,"channels":"mono","output":"{out}/small.wav"}"##).expect("sample_rate: 22050"),
            example("24-bit AIFF", r##"{"input":"{wav2}","format":"aiff","bits":"24","output":"{out}/intro.aiff"}"##).expect("format: AIFF 24-bit"),
            example("Convert to MP3 at 128 kbps", r##"{"input":"{wav}","bitrate":128,"output":"{out}/voice.mp3"}"##).expect("format: MP3 128 kbps"),
            example("Convert to AAC in M4A", r##"{"input":"{wav}","format":"aac","output":"{out}/voice.m4a"}"##).expect("format: M4A AAC"),
            example("Convert to Opus", r##"{"input":"{wav}","output":"{out}/voice.opus"}"##).expect("format: Opus"),
            example("Apple Lossless (ALAC)", r##"{"input":"{wav}","format":"alac","output":"{out}/voice-lossless.m4a"}"##).expect("format: ALAC 16-bit"),
        ])
        .writes()
        .aliases(aliases![
            alias("audio-to-wav", "Convert any audio to WAV").preset(&[("format", "wav")]),
            alias("mp3-to-wav", "Convert MP3 to WAV").preset(&[("format", "wav")]),
            alias("m4a-to-wav", "Convert M4A or AAC to WAV").preset(&[("format", "wav")]),
            alias("ogg-to-wav", "Convert Ogg Vorbis to WAV").preset(&[("format", "wav")]),
            alias("flac-to-wav", "Convert FLAC to WAV").preset(&[("format", "wav")]),
            alias("aiff-to-wav", "Convert AIFF to WAV").preset(&[("format", "wav")]),
            alias("wav-to-flac", "Compress WAV losslessly to FLAC").preset(&[("format", "flac")]),
            alias("audio-to-flac", "Convert any audio to FLAC").preset(&[("format", "flac")]),
            alias("opus-to-wav", "Convert Opus or WebM audio to WAV").preset(&[("format", "wav")]),
            alias("convert-to-mp3", "Convert any audio or video soundtrack to MP3").preset(&[("format", "mp3")]),
            alias("audio-to-mp3", "Convert any audio to MP3").preset(&[("format", "mp3")]),
            alias("wav-to-mp3", "Compress WAV to MP3").preset(&[("format", "mp3")]),
            alias("flac-to-mp3", "Convert FLAC to MP3").preset(&[("format", "mp3")]),
            alias("m4a-to-mp3", "Convert M4A or AAC to MP3").preset(&[("format", "mp3")]),
            alias("ogg-to-mp3", "Convert Ogg Vorbis or Opus to MP3").preset(&[("format", "mp3")]),
            alias("audio-to-aac", "Convert any audio to AAC in an M4A file").preset(&[("format", "aac")]),
            alias("audio-to-m4a", "Convert any audio to AAC in an M4A file").preset(&[("format", "m4a")]),
            alias("audio-to-alac", "Convert any audio to Apple Lossless (ALAC) in an M4A file").preset(&[("format", "alac")]),
            alias("flac-to-alac", "Convert FLAC to Apple Lossless for Apple Music and iTunes").preset(&[("format", "alac")]),
            alias("caf-to-wav", "Convert Core Audio (CAF) files, such as iMessage voice notes, to WAV").preset(&[("format", "wav")]),
            alias("wav-to-m4a", "Compress WAV to AAC in an M4A file").preset(&[("format", "m4a")]),
            alias("mp3-to-m4a", "Convert MP3 to AAC in an M4A file").preset(&[("format", "m4a")]),
            alias("audio-to-opus", "Convert any audio to Opus").preset(&[("format", "opus")]),
            alias("wav-to-opus", "Compress WAV to Opus").preset(&[("format", "opus")]),
            alias("audio-to-ogg", "Convert any audio to Ogg Vorbis").preset(&[("format", "ogg")]),
            alias("wav-to-ogg", "Compress WAV to Ogg Vorbis").preset(&[("format", "ogg")]),
            alias("compress-audio", "Shrink audio by converting it to a lossy format such as MP3, AAC or Opus").preset(&[("format", "mp3")]),
            alias("audio-resampler", "Change the sample rate of audio"),
        ]),
        Tool::new(
            "audio-joiner",
            Category::Media,
            "Join several audio files into one, with gaps or crossfades, resampling to a common rate",
            params![
                files("input", "Audio files to join, in order").len(2, 100).pos().streamed(),
                float("gap", "Silence between files in seconds", 0.0, 60.0).default("0"),
                float("crossfade", "Overlap between files in seconds, with an equal-power crossfade", 0.0, 30.0).default("0"),
                int("rate", "Output sample rate in Hz; defaults to the highest input rate", 8_000, 192_000).optional(),
                choice("channels", "Channel layout of the output; keep uses the most channels of any input", &["keep", "mono", "stereo"]).default("keep"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_joiner,
        )
        .examples(examples![
            example("Join with a half-second gap", r##"{"input":["{wav}","{wav2}"],"gap":0.5,"output":"{out}/joined.wav"}"##).expect("duration: 4.1"),
            example("Crossfade into the next file", r##"{"input":["{wav}","{wav2}"],"crossfade":0.5,"output":"{out}/crossfaded.flac"}"##).expect("duration: 3.1"),
        ])
        .writes()
        .aliases(aliases![
            alias("audio-merger", "Merge audio files into one"),
            alias("merge-audio", "Merge audio files into one"),
            alias("mp3-joiner", "Join MP3 files into one MP3, WAV or FLAC"),
        ]),
    ]
}

fn fades(args: &Args, source_channels: usize, rate: u32) -> Option<Box<dyn Stage>> {
    let fade_in = frames_at(args.f64("fade_in").unwrap_or(0.0), rate);
    let fade_out = frames_at(args.f64("fade_out").unwrap_or(0.0), rate);
    if fade_in == 0 && fade_out == 0 {
        return None;
    }
    let curve = Curve::parse(args.opt_str("curve").unwrap_or("linear"));
    Some(Box::new(Fade::new(
        source_channels,
        fade_in,
        fade_out,
        curve,
    )))
}

fn audio_trimmer(args: &Args) -> Result<Output> {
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
    let result = transform(args, "trimmed", |source| {
        let rate = source.rate;
        let mut stages: Vec<Box<dyn Stage>> = vec![Box::new(Trim::new(
            source.channels,
            frames_at(start, rate),
            end.map(|end| frames_at(end, rate)),
        ))];
        stages.extend(fades(args, source.channels, rate));
        Ok(Plan::same(source, stages))
    })?;
    if result.summary.frames == 0 {
        drop(fs::remove_file(&result.summary.path));
        return Err(invalid(format!(
            "`start` ({start} s) is past the end of the audio ({:.3} s)",
            result.source_duration()
        )));
    }
    Ok(written(
        &result.summary,
        json_extra(&[
            ("start", seconds(start)),
            ("end", seconds(start + result.summary.duration())),
        ]),
    ))
}

fn audio_fade(args: &Args) -> Result<Output> {
    if args.f64("fade_in")? == 0.0 && args.f64("fade_out")? == 0.0 {
        return Err(invalid("give `fade_in`, `fade_out` or both"));
    }
    let result = transform(args, "faded", |source| {
        Ok(Plan::same(
            source,
            fades(args, source.channels, source.rate)
                .into_iter()
                .collect(),
        ))
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json_extra(&[
            ("fade_in", seconds(args.f64("fade_in")?)),
            ("fade_out", seconds(args.f64("fade_out")?)),
        ]),
    ))
}

fn audio_volume(args: &Args) -> Result<Output> {
    let gain_db = args.f64("gain_db")?;
    let result = transform(args, "volume", |source| {
        let mut stages: Vec<Box<dyn Stage>> = vec![Box::new(Gain(db_to_gain(gain_db) as f32))];
        stages.extend(fades(args, source.channels, source.rate));
        Ok(Plan::same(source, stages))
    })?;
    empty_check(&result.summary)?;
    Ok(written(&result.summary, json!({ "gain_db": gain_db })))
}

pub(super) struct Measure {
    pub peak: f64,
    pub loudness: Option<f64>,
    pub true_peak: Option<f64>,
    pub range: Option<f64>,
}

pub(super) fn measure(source: &mut Source, loudness: bool) -> Result<Measure> {
    let mut meter = if loudness {
        Some(Meter::new(source.channels, source.rate)?)
    } else {
        None
    };
    let mut peak = 0f32;
    while let Some(block) = source.next_block()? {
        for &sample in block {
            peak = peak.max(sample.abs());
        }
        if let Some(meter) = meter.as_mut() {
            meter.add(block)?;
        }
    }
    let measured = meter.map(|meter| meter.finish());
    Ok(Measure {
        peak: f64::from(peak),
        loudness: measured.as_ref().and_then(|measured| measured.integrated),
        true_peak: measured.as_ref().map(|measured| measured.true_peak),
        range: measured.as_ref().and_then(|measured| measured.range),
    })
}

fn limited_pass(input: &std::path::Path, gain_db: f64, ceiling: f64) -> Result<(Loudness, f64)> {
    let mut source = Source::open(input)?;
    let mut meter = Meter::new(source.channels, source.rate)?;
    let mut gain = Gain(db_to_gain(gain_db) as f32);
    let mut limiter = Limiter::new(source.channels, source.rate, ceiling);
    let mut gained = Vec::new();
    let mut out = Vec::new();
    while let Some(block) = source.next_block()? {
        gained.clear();
        out.clear();
        gain.push(block, &mut gained)?;
        limiter.push(&gained, &mut out)?;
        meter.add(&out)?;
    }
    out.clear();
    limiter.finish(&mut out)?;
    meter.add(&out)?;
    Ok((meter.finish(), limiter.lowest_gain()))
}

struct Limited {
    gain_db: f64,
    ceiling: f64,
    result: Loudness,
    reduction_db: f64,
}

fn fit_with_limiter(
    input: &std::path::Path,
    target: f64,
    start_gain: f64,
    ceiling_db: f64,
) -> Result<Limited> {
    let mut gain_db = start_gain;
    let mut ceiling = db_to_gain(ceiling_db - 0.1);
    let mut best: Option<Limited> = None;
    for _ in 0..6 {
        let (result, lowest) = limited_pass(input, gain_db, ceiling)?;
        let integrated = result.integrated.ok_or_else(|| {
            anyhow::anyhow!("the audio is too quiet or short to measure its loudness")
        })?;
        let peak_db = db(result.true_peak);
        let pass = Limited {
            gain_db,
            ceiling,
            result,
            reduction_db: db(lowest),
        };
        let fits = (target - integrated).abs() <= 0.05 && peak_db <= ceiling_db;
        best = Some(pass);
        if fits {
            break;
        }
        if peak_db > ceiling_db {
            ceiling *= db_to_gain(ceiling_db - peak_db - 0.02);
        }
        gain_db += target - integrated;
    }
    best.ok_or_else(|| anyhow::anyhow!("the limiter did not run"))
}

const DYNAMIC_MARGIN_DB: f64 = 0.3;
const DYNAMIC_ATTACK_SECONDS: f64 = 0.01;
const DYNAMIC_RELEASE_SECONDS: f64 = 0.05;

fn normalize_dynamic(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let target = args.f64("target_lufs")?;
    let range = args.f64("range_lu")?;
    let ceiling_db = args.f64("ceiling_db")?;
    let mut source = Source::open(&input)?;
    let analysis = leveler::analyze(&mut source)?;
    if analysis.integrated.iter().all(Option::is_none) {
        return Err(anyhow::anyhow!(
            "the audio is silent or too quiet to measure its loudness, so there is nothing to normalize"
        ));
    }
    let plan = leveler::plan(&analysis, &Settings { target, range });
    let frame = analysis.frame;
    let ceiling = db_to_gain(ceiling_db - DYNAMIC_MARGIN_DB);
    let gains = &plan.gains_db;
    let result = transform(args, "normalized", |source| {
        Ok(Plan::same(
            source,
            vec![
                Box::new(Leveler::new(gains, frame, source.channels)),
                Box::new(Limiter::with_timing(
                    source.channels,
                    source.rate,
                    ceiling,
                    DYNAMIC_ATTACK_SECONDS,
                    DYNAMIC_RELEASE_SECONDS,
                )),
            ],
        ))
    })?;
    empty_check(&result.summary)?;
    let lowest = gains.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = gains.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok(written(
        &result.summary,
        json!({
            "mode": "dynamic",
            "target_lufs": target,
            "range_lu": range,
            "ceiling_dbtp": ceiling_db,
            "measured_lufs": analysis.integrated.iter().rev().flatten().next().map_or(Value::Null, |lufs| round(*lufs, 2)),
            "gain_min_db": round(lowest, 2),
            "gain_max_db": round(highest, 2),
            "faded_in": plan.faded_in,
        }),
    ))
}

fn normalize_audio(args: &Args) -> Result<Output> {
    let mode = args.str("mode")?;
    if mode == "dynamic" {
        return normalize_dynamic(args);
    }
    let input = args.path("input")?;
    let true_peak = args.str("peak")? == "true";
    let limit = args.bool("limit");
    let mut source = Source::open(&input)?;
    let measured = measure(&mut source, mode == "loudness" || true_peak)?;
    if measured.peak <= 0.0 {
        return Err(anyhow::anyhow!(
            "the audio is completely silent, so there is nothing to normalize"
        ));
    }
    let peak_db = db(if true_peak {
        measured.true_peak.unwrap_or(measured.peak)
    } else {
        measured.peak
    });
    let mut limited = false;
    let mut limiter = None;
    let gain_db = if mode == "loudness" {
        let lufs = measured
            .loudness
            .filter(|lufs| lufs.is_finite())
            .ok_or_else(|| {
                anyhow::anyhow!("the audio is too quiet or short to measure its loudness")
            })?;
        let target = args.f64("target_lufs")?;
        let wanted = target - lufs;
        let ceiling = args.f64("ceiling_db")?;
        if peak_db + wanted <= ceiling {
            wanted
        } else if limit {
            let fitted = fit_with_limiter(&input, target, wanted, ceiling)?;
            let gain = fitted.gain_db;
            limiter = Some(fitted);
            gain
        } else {
            limited = true;
            ceiling - peak_db
        }
    } else {
        args.f64("target_db")? - peak_db
    };
    let ceiling = limiter.as_ref().map(|fitted| fitted.ceiling);
    let result = transform(args, "normalized", |source| {
        let mut stages: Vec<Box<dyn Stage>> = vec![Box::new(Gain(db_to_gain(gain_db) as f32))];
        if let Some(ceiling) = ceiling {
            stages.push(Box::new(Limiter::new(
                source.channels,
                source.rate,
                ceiling,
            )));
        }
        Ok(Plan::same(source, stages))
    })?;
    empty_check(&result.summary)?;
    let mut extra = json!({
        "mode": mode,
        "peak": if true_peak { "true" } else { "sample" },
        "measured_peak_dbfs": round(db(measured.peak), 2),
        "gain_db": round(gain_db, 2),
    });
    if let Some(map) = extra.as_object_mut() {
        let mut put = |key: &str, value: Value| drop(map.insert(key.to_owned(), value));
        if let Some(peak) = measured.true_peak {
            put("measured_true_peak_dbtp", round(db(peak), 2));
        }
        if let Some(range) = measured.range {
            put("measured_range_lu", round(range, 2));
        }
        if let Some(lufs) = measured.loudness {
            put("measured_lufs", round(lufs, 2));
            put("limited_by_ceiling", json!(limited));
            put("limiter", json!(limiter.is_some()));
            if let Some(fitted) = &limiter {
                put(
                    "result_lufs",
                    fitted
                        .result
                        .integrated
                        .map_or(Value::Null, |lufs| round(lufs, 2)),
                );
                put(
                    "result_true_peak_dbtp",
                    round(db(fitted.result.true_peak), 2),
                );
                put("limiter_reduction_db", round(-fitted.reduction_db, 2));
            } else {
                put("result_lufs", round(lufs + gain_db, 2));
                if let Some(peak) = measured.true_peak {
                    put("result_true_peak_dbtp", round(db(peak) + gain_db, 2));
                }
            }
        }
    }
    Ok(written(&result.summary, extra))
}

fn audio_speed(args: &Args) -> Result<Output> {
    let speed = args.f64("speed")?;
    let result = transform(args, "speed", |source| {
        Ok(Plan::same(
            source,
            vec![Box::new(Resample::new(source.channels, 1.0 / speed)?)],
        ))
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json!({
            "speed": speed,
            "original_duration": seconds(result.source_duration()),
            "pitch_change_semitones": round(12.0 * speed.log2(), 2),
        }),
    ))
}

fn audio_tempo(args: &Args) -> Result<Output> {
    let tempo = args.f64("tempo")?;
    let result = transform(args, "tempo", |source| {
        Ok(Plan::same(
            source,
            vec![Box::new(Stretch::new(source.channels, source.rate, tempo))],
        ))
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json!({ "tempo": tempo, "original_duration": seconds(result.source_duration()) }),
    ))
}

fn audio_pitch(args: &Args) -> Result<Output> {
    let semitones = args.f64("semitones")?;
    if semitones == 0.0 {
        return Err(invalid("`semitones` must not be 0"));
    }
    let factor = 2f64.powf(semitones / 12.0);
    let result = transform(args, "pitch", |source| {
        Ok(Plan::same(
            source,
            vec![
                Box::new(Stretch::new(source.channels, source.rate, 1.0 / factor)),
                Box::new(Resample::new(source.channels, 1.0 / factor)?),
            ],
        ))
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json!({ "semitones": semitones, "frequency_ratio": round(factor, 5) }),
    ))
}

fn reverse_audio(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut source = Source::open(&input)?;
    let spec = Spec::from_args(args, source.bits, source.float)?;
    let path = audio_target(args, Some(&input), "audio", "reversed", spec)?;
    let scratch_path = path.with_extension("kimoyo-reverse.tmp");
    let channels = source.channels;
    let result = (|| -> Result<_> {
        let mut scratch = BufWriter::new(
            File::create(&scratch_path)
                .with_context(|| format!("failed to create {}", scratch_path.display()))?,
        );
        let mut frames = 0u64;
        while let Some(block) = source.next_block()? {
            frames += (block.len() / channels) as u64;
            for sample in block {
                scratch.write_all(&sample.to_le_bytes())?;
            }
        }
        scratch.flush()?;
        drop(scratch);
        let mut reader = BufReader::new(File::open(&scratch_path)?);
        let mut writer = Writer::create(&path, spec, source.rate, channels)?;
        let block_frames = 65_536u64;
        let mut end = frames;
        let mut bytes = Vec::new();
        let mut samples: Vec<f32> = Vec::new();
        while end > 0 {
            let start = end.saturating_sub(block_frames);
            let count = (end - start) as usize * channels;
            reader.seek(SeekFrom::Start(start * channels as u64 * 4))?;
            bytes.resize(count * 4, 0);
            reader.read_exact(&mut bytes)?;
            samples.clear();
            for frame in bytes.chunks_exact(4 * channels).rev() {
                for sample in frame.as_chunks::<4>().0 {
                    samples.push(f32::from_le_bytes(*sample));
                }
            }
            writer.write(&samples)?;
            end = start;
        }
        writer.finish()
    })();
    drop(fs::remove_file(&scratch_path));
    let summary = result?;
    empty_check(&summary)?;
    Ok(written(&summary, json!({})))
}

fn remove_silence(args: &Args) -> Result<Output> {
    let threshold = args.f64("threshold_db")?;
    let min_silence = args.f64("min_silence")?;
    let padding = args.f64("padding")?;
    let ends_only = args.str("cut")? == "ends";
    if !ends_only && padding * 2.0 > min_silence {
        return Err(invalid("`padding` must be at most half of `min_silence`"));
    }
    let min_silence = if ends_only {
        f64::INFINITY
    } else {
        min_silence
    };
    let input = args.path("input")?;
    let mut source = Source::open(&input)?;
    let spec = Spec::from_args(args, source.bits, source.float)?;
    let path = audio_target(args, Some(&input), "audio", "trimmed", spec)?;
    let mut writer = Writer::create(&path, spec, source.rate, source.channels)?;
    let mut stage = Silence::new(
        source.channels,
        source.rate,
        threshold,
        min_silence,
        padding,
    );
    let mut out = Vec::new();
    let mut frames = 0u64;
    let channels = source.channels;
    while let Some(block) = source.next_block()? {
        frames += (block.len() / channels) as u64;
        out.clear();
        stage.push(block, &mut out)?;
        writer.write(&out)?;
    }
    out.clear();
    stage.finish(&mut out)?;
    writer.write(&out)?;
    let summary = writer.finish()?;
    empty_check(&summary)?;
    let rate = f64::from(source.rate);
    Ok(written(
        &summary,
        json!({
            "original_duration": seconds(frames as f64 / rate),
            "removed_seconds": seconds(stage.removed as f64 / rate),
            "pauses_removed": stage.cuts,
        }),
    ))
}

fn audio_channels(args: &Args) -> Result<Output> {
    let mode = args.str("mode")?.to_owned();
    let result = transform(args, &mode, |source| {
        let from = source.channels;
        let (mapping, to) = match mode.as_str() {
            "mono" => (Mapping::Mix, 1),
            "left" | "right" if from < 2 => {
                return Err(invalid(
                    "the input is mono, so it has no separate left and right channels",
                ));
            }
            "left" => (Mapping::Pick(0), 1),
            "right" => (Mapping::Pick(1), 1),
            "stereo" => (Mapping::Duplicate, 2),
            _ if from < 2 => return Err(invalid("the input is mono, so there is nothing to swap")),
            _ => (Mapping::Swap, from),
        };
        Ok(Plan {
            stages: vec![Box::new(Channels::new(from, to, mapping))],
            rate: source.rate,
            channels: to,
        })
    })?;
    empty_check(&result.summary)?;
    Ok(written(&result.summary, json!({ "mode": mode })))
}

fn wanted_channels(choice: &str, current: usize) -> usize {
    match choice {
        "mono" => 1,
        "stereo" => 2,
        _ => current,
    }
}

fn audio_converter(args: &Args) -> Result<Output> {
    let result = transform(args, "", |source| {
        let channels = wanted_channels(args.str("channels")?, source.channels);
        let rate = args.opt_int("rate").map_or(source.rate, |rate| rate as u32);
        let mut stages: Vec<Box<dyn Stage>> = Vec::new();
        if channels != source.channels {
            stages.push(Box::new(Channels::new(
                source.channels,
                channels,
                Mapping::Fit,
            )));
        }
        if rate != source.rate {
            stages.push(Box::new(Resample::new(
                channels,
                f64::from(rate) / f64::from(source.rate),
            )?));
        }
        Ok(Plan {
            stages,
            rate,
            channels,
        })
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json!({ "source_sample_rate": result.source_rate }),
    ))
}

fn audio_joiner(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let gap = args.f64("gap")?;
    let crossfade = args.f64("crossfade")?;
    if gap > 0.0 && crossfade > 0.0 {
        return Err(invalid("use either `gap` or `crossfade`, not both"));
    }
    let mut sources = Vec::with_capacity(inputs.len());
    for input in &inputs {
        sources.push(Source::open(input)?);
    }
    let rate = args.opt_int("rate").map_or_else(
        || {
            sources
                .iter()
                .map(|source| source.rate)
                .max()
                .unwrap_or(44_100)
        },
        |rate| rate as u32,
    );
    let most = sources
        .iter()
        .map(|source| source.channels)
        .max()
        .unwrap_or(1);
    let channels = wanted_channels(args.str("channels")?, most);
    let bits = sources.iter().filter_map(|source| source.bits).max();
    let float = sources.iter().any(|source| source.float);
    let spec = Spec::from_args(args, bits, float)?;
    let first = inputs
        .first()
        .ok_or_else(|| invalid("give at least two inputs"))?;
    let path = audio_target(args, Some(first), "joined", "joined", spec)?;
    if inputs
        .iter()
        .any(|input| super::common::same_file(input, &path))
    {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let mut writer = Writer::create(&path, spec, rate, channels)?;
    let overlap = frames_at(crossfade, rate) as usize * channels;
    let gap_samples = frames_at(gap, rate) as usize * channels;
    let mut tail: Vec<f32> = Vec::new();
    let mut lengths = Vec::new();
    for (index, mut source) in sources.into_iter().enumerate() {
        let mut stages: Vec<Box<dyn Stage>> = Vec::new();
        if source.channels != channels {
            stages.push(Box::new(Channels::new(
                source.channels,
                channels,
                Mapping::Fit,
            )));
        }
        if source.rate != rate {
            stages.push(Box::new(Resample::new(
                channels,
                f64::from(rate) / f64::from(source.rate),
            )?));
        }
        let mut chain = Chain::new(stages);
        if index > 0 {
            tail.resize(tail.len() + gap_samples, 0.0);
        }
        let mut head: Vec<f32> = Vec::new();
        let mut mixed = index == 0 || overlap == 0;
        let mut length = 0u64;
        let feed = |block: &[f32],
                    tail: &mut Vec<f32>,
                    writer: &mut Writer,
                    head: &mut Vec<f32>,
                    mixed: &mut bool,
                    last: bool|
         -> Result<()> {
            if *mixed {
                tail.extend_from_slice(block);
            } else {
                head.extend_from_slice(block);
                if head.len() >= overlap || last {
                    let span = head.len().min(tail.len()) / channels;
                    let start = tail.len() - span * channels;
                    for frame in 0..span {
                        let t = (frame as f64 + 0.5) / span as f64;
                        let fade_out = (t * std::f64::consts::FRAC_PI_2).cos() as f32;
                        let fade_in = (t * std::f64::consts::FRAC_PI_2).sin() as f32;
                        for channel in 0..channels {
                            let at = start + frame * channels + channel;
                            tail[at] =
                                tail[at] * fade_out + head[frame * channels + channel] * fade_in;
                        }
                    }
                    tail.extend_from_slice(&head[span * channels..]);
                    head.clear();
                    *mixed = true;
                }
            }
            let keep = overlap.max(channels);
            if tail.len() > keep && *mixed {
                let flush = tail.len() - keep;
                writer.write(&tail[..flush])?;
                drop(tail.drain(..flush));
            }
            Ok(())
        };
        while let Some(block) = source.next_block()? {
            let processed = chain.push(block)?;
            length += (processed.len() / channels) as u64;
            feed(
                processed,
                &mut tail,
                &mut writer,
                &mut head,
                &mut mixed,
                false,
            )?;
        }
        let processed = chain.finish()?.to_vec();
        length += (processed.len() / channels) as u64;
        feed(
            &processed,
            &mut tail,
            &mut writer,
            &mut head,
            &mut mixed,
            true,
        )?;
        lengths.push(seconds(length as f64 / f64::from(rate)));
    }
    writer.write(&tail)?;
    let summary = writer.finish()?;
    empty_check(&summary)?;
    Ok(written(
        &summary,
        json!({ "input_count": inputs.len(), "input_durations": Value::Array(lengths) }),
    ))
}
