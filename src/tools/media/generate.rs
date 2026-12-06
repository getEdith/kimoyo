use std::f64::consts::TAU;

use anyhow::Result;
use rand::rngs::StdRng;
use rand::{Rng as _, SeedableRng as _};
use serde_json::{Value, json};

use super::common::{BITRATE, BITS, FORMAT, audio_target, frames_at, invalid, seconds};
use super::dsp::db_to_gain;
use super::encode::{Spec, Writer, extend};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, float, int, short};
use crate::{aliases, examples, params};

const RATE: Param = int("rate", "Sample rate in Hz", 8_000, 192_000).default("44100");
const VOLUME: Param = float("volume_db", "Peak level in dBFS", -60.0, 0.0).default("-6");
const OUTPUT: Param = super::common::OUTPUT;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "tone-generator",
            Category::Media,
            "Generate a sine, square, sawtooth or triangle tone at any frequency",
            params![
                float(
                    "frequency",
                    "Frequency in Hz; at most half the sample rate",
                    1.0,
                    96_000.0
                )
                .default("440"),
                choice(
                    "waveform",
                    "Wave shape",
                    &["sine", "square", "sawtooth", "triangle"]
                )
                .default("sine"),
                float("duration", "Length in seconds", 0.01, 3_600.0).default("5"),
                VOLUME,
                float(
                    "fade",
                    "Fade-in and fade-out length in seconds, to avoid clicks",
                    0.0,
                    10.0
                )
                .default("0.01"),
                choice("channels", "Channel layout", &["mono", "stereo"]).default("mono"),
                RATE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            tone_generator,
        )
        .examples(examples![
            example("Two seconds of A440", r##"{"frequency":440,"duration":2,"output":"{out}/a440.wav"}"##).expect("frames: 88200"),
            example("Stereo square wave as FLAC", r##"{"frequency":1000,"waveform":"square","duration":1,"channels":"stereo","output":"{out}/square.flac"}"##).expect("channels: 2"),
        ])
        .writes()
        .aliases(aliases![
            alias("sine-wave-generator", "Generate a pure sine tone")
                .preset(&[("waveform", "sine")]),
            alias("square-wave-generator", "Generate a square wave")
                .preset(&[("waveform", "square")]),
            alias("sawtooth-wave-generator", "Generate a sawtooth wave")
                .preset(&[("waveform", "sawtooth")]),
            alias("triangle-wave-generator", "Generate a triangle wave")
                .preset(&[("waveform", "triangle")]),
            alias("test-tone", "Generate a test tone"),
        ]),
        Tool::new(
            "noise-generator",
            Category::Media,
            "Generate white, pink or brown noise for focus, sleep or acoustic testing",
            params![
                choice("color", "Noise color", &["white", "pink", "brown"]).default("white"),
                float("duration", "Length in seconds", 0.01, 3_600.0).default("30"),
                VOLUME,
                choice(
                    "channels",
                    "Mono, or independent noise in each stereo channel",
                    &["mono", "stereo"]
                )
                .default("stereo"),
                int(
                    "seed",
                    "Random seed for a reproducible result",
                    0,
                    4_294_967_295
                )
                .optional(),
                RATE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            noise_generator,
        )
        .examples(examples![
            example("Reproducible pink noise", r##"{"color":"pink","duration":3,"seed":7,"output":"{out}/pink.wav"}"##).expect("duration: 3.0"),
            example("Mono brown noise at 48 kHz", r##"{"color":"brown","duration":2,"channels":"mono","rate":48000,"output":"{out}/brown.flac"}"##).expect("sample_rate: 48000"),
        ])
        .writes()
        .aliases(aliases![
            alias("white-noise", "Generate white noise").preset(&[("color", "white")]),
            alias("pink-noise", "Generate pink noise").preset(&[("color", "pink")]),
            alias("brown-noise", "Generate brown noise").preset(&[("color", "brown")]),
        ]),
        Tool::new(
            "frequency-sweep",
            Category::Media,
            "Generate a sine sweep gliding between two frequencies, to test speakers and hearing",
            params![
                float("start_freq", "Starting frequency in Hz", 1.0, 96_000.0).default("20"),
                float("end_freq", "Ending frequency in Hz", 1.0, 96_000.0).default("20000"),
                float("duration", "Length in seconds", 0.1, 3_600.0).default("10"),
                choice(
                    "curve",
                    "Linear sweeps evenly in Hz, log evenly in octaves",
                    &["log", "linear"]
                )
                .default("log"),
                VOLUME,
                float("fade", "Fade-in and fade-out length in seconds", 0.0, 10.0).default("0.01"),
                RATE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            frequency_sweep,
        )
        .examples(examples![
            example("Five-second log sweep", r##"{"start_freq":20,"end_freq":20000,"duration":5,"output":"{out}/sweep.wav"}"##).expect("duration: 5.0"),
            example("Linear downward sweep", r##"{"start_freq":2000,"end_freq":200,"duration":2,"curve":"linear","output":"{out}/down.wav"}"##).expect("curve: linear"),
        ])
        .writes()
        .aliases(aliases![
            alias("sine-sweep", "Generate a sine sweep"),
            alias(
                "chirp-generator",
                "Generate a chirp between two frequencies"
            ),
        ]),
        Tool::new(
            "binaural-beats",
            Category::Media,
            "Generate stereo binaural beats: slightly different tones in each ear",
            params![
                float(
                    "base_freq",
                    "Carrier frequency in Hz, centered between the ears",
                    20.0,
                    1_500.0
                )
                .default("200"),
                float(
                    "beat_freq",
                    "Beat frequency in Hz: the difference between left and right",
                    0.5,
                    40.0
                )
                .default("10"),
                float("duration", "Length in seconds", 1.0, 3_600.0).default("60"),
                VOLUME,
                float("fade", "Fade-in and fade-out length in seconds", 0.0, 60.0).default("2"),
                RATE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            binaural_beats,
        )
        .examples(examples![
            example("10 Hz alpha beat", r##"{"base_freq":200,"beat_freq":10,"duration":10,"fade":1,"output":"{out}/alpha.wav"}"##).expect("left_freq: 195"),
        ])
        .writes(),
        Tool::new(
            "dtmf-generator",
            Category::Media,
            "Generate telephone keypad (DTMF) tones for a number; a comma is a half-second pause",
            params![
                short(
                    "digits",
                    "Keys to dial: 0-9, *, #, A-D, and commas for pauses"
                )
                .len(1, 200),
                float("tone", "Length of each tone in seconds", 0.04, 2.0).default("0.15"),
                float("gap", "Silence between tones in seconds", 0.02, 2.0).default("0.1"),
                VOLUME,
                RATE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            dtmf_generator,
        )
        .examples(examples![
            example("Dial a number", r##"{"digits":"5550123","output":"{out}/dial.wav"}"##).expect("digits: 5550123"),
            example("Pauses and star codes", r##"{"digits":"*67,,5550123#","tone":0.1,"gap":0.05,"output":"{out}/code.wav"}"##).expect("sample_rate: 44100"),
        ])
        .writes()
        .aliases(aliases![alias("dtmf-tones", "Telephone keypad tones")]),
        Tool::new(
            "metronome",
            Category::Media,
            "Generate an accurate metronome click track with accented downbeats, 30 to 260 BPM",
            params![
                float("bpm", "Tempo in beats per minute", 30.0, 260.0).default("120"),
                int(
                    "beats_per_bar",
                    "Beats in each bar; the first is accented",
                    1,
                    16
                )
                .default("4"),
                float(
                    "duration",
                    "Length in seconds, unless `bars` is given",
                    1.0,
                    3_600.0
                )
                .default("30"),
                int("bars", "Number of bars, instead of `duration`", 1, 2_000).optional(),
                flag("no_accent", "Make every click the same"),
                VOLUME,
                RATE,
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            metronome,
        )
        .examples(examples![
            example("Four bars at 120 BPM", r##"{"bpm":120,"bars":4,"output":"{out}/click.wav"}"##).expect("duration: 8.0"),
            example("Waltz click without accents", r##"{"bpm":90,"beats_per_bar":3,"duration":4,"no_accent":true,"output":"{out}/waltz.wav"}"##).expect("beats_per_bar: 3"),
        ])
        .writes()
        .aliases(aliases![
            alias("click-track", "Generate a click track"),
            alias("online-metronome", "Generate a metronome track"),
        ]),
    ]
}

fn generate(
    args: &Args,
    base: &str,
    rate: u32,
    channels: usize,
    frames: u64,
    mut fill: impl FnMut(u64, &mut [f32]),
    extra: Value,
) -> Result<Output> {
    let spec = Spec::from_args(args, None, false)?;
    let path = audio_target(args, None, base, "", spec)?;
    let mut writer = Writer::create(&path, spec, rate, channels)?;
    let mut block = Vec::new();
    let mut frame = vec![0f32; channels];
    let mut index = 0u64;
    while index < frames {
        let end = (index + 8_192).min(frames);
        block.clear();
        for position in index..end {
            frame.fill(0.0);
            fill(position, &mut frame);
            block.extend_from_slice(&frame);
        }
        writer.write(&block)?;
        index = end;
    }
    let summary = writer.finish()?;
    let mut facts = summary.facts();
    extend(&mut facts, extra);
    Ok(Output::written(std::slice::from_ref(&summary.path), facts))
}

fn rate(args: &Args) -> Result<u32> {
    Ok(args.int("rate")? as u32)
}

fn envelope(position: u64, frames: u64, fade: u64) -> f64 {
    if fade == 0 {
        return 1.0;
    }
    let from_start = position as f64 / fade as f64;
    let from_end = (frames - position) as f64 / fade as f64;
    from_start.min(from_end).min(1.0)
}

fn check_nyquist(frequency: f64, rate: u32, name: &str) -> Result<()> {
    if frequency > f64::from(rate) / 2.0 {
        return Err(invalid(format!(
            "`{name}` must be at most half the sample rate ({} Hz)",
            f64::from(rate) / 2.0
        )));
    }
    Ok(())
}

fn poly_blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

fn tone_generator(args: &Args) -> Result<Output> {
    let rate = rate(args)?;
    let frequency = args.f64("frequency")?;
    check_nyquist(frequency, rate, "frequency")?;
    let waveform = args.str("waveform")?.to_owned();
    let duration = args.f64("duration")?;
    let frames = frames_at(duration, rate).max(1);
    let fade = frames_at(args.f64("fade")?, rate).min(frames / 2);
    let amplitude = db_to_gain(args.f64("volume_db")?);
    let channels = if args.str("channels")? == "stereo" {
        2
    } else {
        1
    };
    let dt = frequency / f64::from(rate);
    let label = format!("{}hz", format_number(frequency));
    generate(
        args,
        &format!("tone-{waveform}-{label}"),
        rate,
        channels,
        frames,
        |position, frame| {
            let t = (position as f64 * dt).fract();
            let value = match waveform.as_str() {
                "square" => {
                    let naive = if t < 0.5 { 1.0 } else { -1.0 };
                    naive + poly_blep(t, dt) - poly_blep((t + 0.5).fract(), dt)
                }
                "sawtooth" => 2.0 * t - 1.0 - poly_blep(t, dt),
                "triangle" => 1.0 - 4.0 * (t - 0.5).abs(),
                _ => (TAU * t).sin(),
            };
            let sample = (value * amplitude * envelope(position, frames, fade)) as f32;
            frame.fill(sample);
        },
        json!({ "frequency": frequency, "waveform": waveform }),
    )
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value}").replace('.', "_")
    }
}

fn noise_generator(args: &Args) -> Result<Output> {
    let rate = rate(args)?;
    let color = args.str("color")?.to_owned();
    let frames = frames_at(args.f64("duration")?, rate).max(1);
    let amplitude = db_to_gain(args.f64("volume_db")?);
    let channels = if args.str("channels")? == "stereo" {
        2
    } else {
        1
    };
    let seed = args
        .opt_int("seed")
        .map_or_else(rand::random::<u64>, |seed| seed as u64);
    let mut rng = StdRng::seed_from_u64(seed);
    let mut pink = vec![[0f64; 7]; channels];
    let mut brown = vec![0f64; channels];
    let fade = frames_at(0.01, rate).min(frames / 2);
    generate(
        args,
        &format!("{color}-noise"),
        rate,
        channels,
        frames,
        |position, frame| {
            for (channel, slot) in frame.iter_mut().enumerate() {
                let white: f64 = rng.random_range(-1.0..1.0);
                let value = match color.as_str() {
                    "pink" => {
                        let b = &mut pink[channel];
                        b[0] = 0.99886 * b[0] + white * 0.055_517_9;
                        b[1] = 0.99332 * b[1] + white * 0.075_075_9;
                        b[2] = 0.96900 * b[2] + white * 0.153_852;
                        b[3] = 0.86650 * b[3] + white * 0.310_485_6;
                        b[4] = 0.55000 * b[4] + white * 0.532_952_2;
                        b[5] = -0.7616 * b[5] - white * 0.016_898;
                        let sum = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.5362;
                        b[6] = white * 0.115_926;
                        sum * 0.11
                    }
                    "brown" => {
                        let last = &mut brown[channel];
                        *last = (*last + 0.02 * white) / 1.02;
                        *last * 3.5
                    }
                    _ => white,
                };
                *slot =
                    (value.clamp(-1.0, 1.0) * amplitude * envelope(position, frames, fade)) as f32;
            }
        },
        json!({ "color": color, "seed": seed }),
    )
}

fn frequency_sweep(args: &Args) -> Result<Output> {
    let rate = rate(args)?;
    let start = args.f64("start_freq")?;
    let end = args.f64("end_freq")?;
    check_nyquist(start, rate, "start_freq")?;
    check_nyquist(end, rate, "end_freq")?;
    if start == end {
        return Err(invalid("`start_freq` and `end_freq` must differ"));
    }
    let duration = args.f64("duration")?;
    let frames = frames_at(duration, rate).max(1);
    let fade = frames_at(args.f64("fade")?, rate).min(frames / 2);
    let amplitude = db_to_gain(args.f64("volume_db")?);
    let log = args.str("curve")? == "log";
    let rate_f = f64::from(rate);
    let ratio = end / start;
    generate(
        args,
        &format!("sweep-{}-{}hz", format_number(start), format_number(end)),
        rate,
        1,
        frames,
        |position, frame| {
            let t = position as f64 / rate_f;
            let phase = if log {
                TAU * start * duration / ratio.ln() * (ratio.powf(t / duration) - 1.0)
            } else {
                TAU * (start * t + (end - start) * t * t / (2.0 * duration))
            };
            frame[0] = (phase.sin() * amplitude * envelope(position, frames, fade)) as f32;
        },
        json!({ "start_freq": start, "end_freq": end, "curve": if log { "log" } else { "linear" } }),
    )
}

fn binaural_beats(args: &Args) -> Result<Output> {
    let rate = rate(args)?;
    let base = args.f64("base_freq")?;
    let beat = args.f64("beat_freq")?;
    let left = base - beat / 2.0;
    let right = base + beat / 2.0;
    let frames = frames_at(args.f64("duration")?, rate).max(1);
    let fade = frames_at(args.f64("fade")?, rate).min(frames / 2);
    let amplitude = db_to_gain(args.f64("volume_db")?);
    let rate_f = f64::from(rate);
    generate(
        args,
        &format!(
            "binaural-{}hz-{}hz",
            format_number(base),
            format_number(beat)
        ),
        rate,
        2,
        frames,
        |position, frame| {
            let t = position as f64 / rate_f;
            let gain = amplitude * envelope(position, frames, fade);
            frame[0] = ((TAU * left * t).sin() * gain) as f32;
            frame[1] = ((TAU * right * t).sin() * gain) as f32;
        },
        json!({ "left_freq": left, "right_freq": right, "beat_freq": beat }),
    )
}

fn dtmf_pair(key: char) -> Option<(f64, f64)> {
    let rows = [697.0, 770.0, 852.0, 941.0];
    let columns = [1209.0, 1336.0, 1477.0, 1633.0];
    let layout = ["123A", "456B", "789C", "*0#D"];
    let key = key.to_ascii_uppercase();
    layout.iter().enumerate().find_map(|(row, keys)| {
        keys.chars()
            .position(|candidate| candidate == key)
            .map(|column| (rows[row], columns[column]))
    })
}

fn dtmf_generator(args: &Args) -> Result<Output> {
    let rate = rate(args)?;
    let digits: String = args
        .str("digits")?
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '(' | ')' | '.' | '+'))
        .collect();
    let mut segments: Vec<(Option<(f64, f64)>, u64)> = Vec::new();
    let tone = frames_at(args.f64("tone")?, rate);
    let gap = frames_at(args.f64("gap")?, rate);
    let pause = frames_at(0.5, rate);
    for key in digits.chars() {
        if key == ',' {
            segments.push((None, pause));
            continue;
        }
        let pair = dtmf_pair(key).ok_or_else(|| {
            invalid(format!(
                "`digits`: {key} is not a keypad key (use 0-9, *, #, A-D or commas)"
            ))
        })?;
        segments.push((Some(pair), tone));
        segments.push((None, gap));
    }
    if segments.iter().all(|(pair, _)| pair.is_none()) {
        return Err(invalid("`digits` must contain at least one key"));
    }
    let frames: u64 = segments.iter().map(|(_, length)| length).sum();
    let mut starts = Vec::with_capacity(segments.len());
    let mut at = 0u64;
    for (_, length) in &segments {
        starts.push(at);
        at += length;
    }
    let amplitude = db_to_gain(args.f64("volume_db")?) / 2.0;
    let rate_f = f64::from(rate);
    let ramp = frames_at(0.003, rate);
    let mut segment = 0usize;
    let keys = digits.chars().filter(|c| *c != ',').count();
    generate(
        args,
        "dtmf",
        rate,
        1,
        frames,
        |position, frame| {
            while segment + 1 < segments.len() && position >= starts[segment + 1] {
                segment += 1;
            }
            if let Some(((low, high), length)) =
                segments[segment].0.map(|pair| (pair, segments[segment].1))
            {
                let local = position - starts[segment];
                let t = local as f64 / rate_f;
                let gain = amplitude * envelope(local, length, ramp.min(length / 2));
                frame[0] = (((TAU * low * t).sin() + (TAU * high * t).sin()) * gain) as f32;
            }
        },
        json!({ "keys": keys, "digits": digits }),
    )
}

fn metronome(args: &Args) -> Result<Output> {
    let rate = rate(args)?;
    let bpm = args.f64("bpm")?;
    let per_bar = args.int("beats_per_bar")? as u64;
    let interval = 60.0 / bpm;
    let duration = match args.opt_int("bars") {
        Some(bars) => bars as f64 * per_bar as f64 * interval,
        None => args.f64("duration")?,
    };
    let frames = frames_at(duration, rate).max(1);
    let accent = !args.bool("no_accent");
    let amplitude = db_to_gain(args.f64("volume_db")?);
    let rate_f = f64::from(rate);
    let click = frames_at(0.03, rate);
    let beats = (duration / interval).ceil().max(1.0) as u64;
    let beats = (0..beats)
        .filter(|beat| frames_at(*beat as f64 * interval, rate) < frames)
        .count() as u64;
    generate(
        args,
        &format!("metronome-{}bpm", format_number(bpm)),
        rate,
        1,
        frames,
        |position, frame| {
            let beat = ((position as f64 / rate_f) / interval).floor() as u64;
            let mut index = beat;
            let mut start = frames_at(index as f64 * interval, rate);
            if start > position && index > 0 {
                index -= 1;
                start = frames_at(index as f64 * interval, rate);
            }
            let local = position - start;
            if local < click {
                let strong = accent && index.is_multiple_of(per_bar);
                let pitch = if strong { 1_600.0 } else { 1_000.0 };
                let level = if strong { 1.0 } else { 0.7 };
                let t = local as f64 / rate_f;
                let decay = (-t * 160.0).exp();
                let attack = (local as f64 / 24.0).min(1.0);
                frame[0] = ((TAU * pitch * t).sin() * decay * attack * level * amplitude) as f32;
            }
        },
        json!({
            "bpm": bpm,
            "beats": beats,
            "beats_per_bar": per_bar,
            "interval_ms": seconds(interval * 1000.0),
            "accent": accent,
        }),
    )
}
