use std::f64::consts::TAU;

use anyhow::Result;
use serde_json::json;

use super::common::{
    BITRATE, BITS, FORMAT, INPUT, OUTPUT, Plan, empty_check, invalid, transform, written,
};
use super::dsp::Stage;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, int};
use crate::{aliases, examples, params};

pub const MODES: [&str; 7] = [
    "lowpass",
    "highpass",
    "bandpass",
    "notch",
    "peak",
    "lowshelf",
    "highshelf",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-filter",
            Category::Media,
            "Filter or equalize audio: low-pass, high-pass, band-pass, notch, peaking and shelving EQ",
            params![
                INPUT,
                choice("mode", "Filter type; peak and the shelves boost or cut by `gain_db`", &MODES),
                float("frequency", "Cutoff or center frequency in Hz; below half the sample rate", 10.0, 96_000.0).default("1000"),
                float("q", "Resonance (Q); 0.707 is flat, higher is narrower", 0.1, 20.0).default("0.707"),
                float("gain_db", "Boost (positive) or cut (negative) in dB for peak and shelf modes", -30.0, 30.0).default("0"),
                int("stages", "Run the filter this many times for a steeper slope (12 dB per octave each)", 1, 8).default("1"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_filter,
        )
        .writes()
        .examples(examples![
            example("Remove rumble below 120 Hz", r##"{"input":"{wav}","mode":"highpass","frequency":120,"stages":2,"output":"{out}/clean.wav"}"##).expect("sample_rate: 44100"),
            example("Muffle everything above 800 Hz", r##"{"input":"{wav2}","mode":"lowpass","frequency":800,"output":"{out}/muffled.flac"}"##).expect("format: FLAC 16-bit"),
            example("Boost the bass by 6 dB", r##"{"input":"{wav}","mode":"lowshelf","frequency":200,"gain_db":6,"output":"{out}/bass.wav"}"##).expect("mode: lowshelf"),
        ])
        .aliases(aliases![
            alias("low-pass-filter", "Keep only the low frequencies").preset(&[("mode", "lowpass")]),
            alias("high-pass-filter", "Remove low rumble and hum").preset(&[("mode", "highpass")]),
            alias("band-pass-filter", "Keep a band around one frequency").preset(&[("mode", "bandpass")]),
            alias("notch-filter", "Remove one frequency, like mains hum").preset(&[("mode", "notch")]),
            alias("audio-equalizer", "Boost or cut a frequency band").preset(&[("mode", "peak")]),
            alias("bass-boost", "Boost the low end").preset(&[("mode", "lowshelf"), ("frequency", "150"), ("gain_db", "6")]),
            alias("treble-boost", "Boost the high end").preset(&[("mode", "highshelf"), ("frequency", "6000"), ("gain_db", "6")]),
        ]),
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct Coefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefficients {
    pub fn design(mode: &str, frequency: f64, rate: u32, q: f64, gain_db: f64) -> Self {
        let w0 = TAU * frequency / f64::from(rate);
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let a = 10f64.powf(gain_db / 40.0);
        let root = 2.0 * a.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = match mode {
            "highpass" => (
                f64::midpoint(1.0, cos),
                -(1.0 + cos),
                f64::midpoint(1.0, cos),
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            "bandpass" => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            "notch" => (1.0, -2.0 * cos, 1.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
            "peak" => (
                alpha.mul_add(a, 1.0),
                -2.0 * cos,
                (-alpha).mul_add(a, 1.0),
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            ),
            "lowshelf" => (
                a * ((a + 1.0) - (a - 1.0) * cos + root),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - root),
                (a + 1.0) + (a - 1.0) * cos + root,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - root,
            ),
            "highshelf" => (
                a * ((a + 1.0) + (a - 1.0) * cos + root),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - root),
                (a + 1.0) - (a - 1.0) * cos + root,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - root,
            ),
            _ => (
                (1.0 - cos) / 2.0,
                1.0 - cos,
                (1.0 - cos) / 2.0,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
        };
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

pub struct Biquad {
    coefficients: Coefficients,
    stages: usize,
    channels: usize,
    state: Vec<[f64; 2]>,
}

impl Biquad {
    pub fn new(coefficients: Coefficients, stages: usize, channels: usize) -> Self {
        Self {
            coefficients,
            stages,
            channels,
            state: vec![[0.0; 2]; stages * channels],
        }
    }
}

impl Stage for Biquad {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        let c = self.coefficients;
        out.reserve(input.len());
        for frame in input.chunks_exact(self.channels) {
            for (channel, &sample) in frame.iter().enumerate() {
                let mut value = f64::from(sample);
                for stage in 0..self.stages {
                    let state = &mut self.state[stage * self.channels + channel];
                    let result = c.b0.mul_add(value, state[0]);
                    state[0] = c.b1.mul_add(value, (-c.a1).mul_add(result, state[1]));
                    state[1] = c.b2.mul_add(value, -c.a2 * result);
                    value = result;
                }
                out.push(value as f32);
            }
        }
        Ok(())
    }
}

fn audio_filter(args: &Args) -> Result<Output> {
    let mode = args.str("mode")?.to_owned();
    let frequency = args.f64("frequency")?;
    let q = args.f64("q")?;
    let gain_db = args.f64("gain_db")?;
    let stages = args.usize("stages")?;
    if matches!(mode.as_str(), "peak" | "lowshelf" | "highshelf") && gain_db == 0.0 {
        return Err(invalid(format!("mode `{mode}` needs a non-zero `gain_db`")));
    }
    let result = transform(args, &mode, |source| {
        let nyquist = f64::from(source.rate) / 2.0;
        if frequency >= nyquist {
            return Err(invalid(format!(
                "`frequency` must be below half the sample rate ({nyquist} Hz)"
            )));
        }
        let coefficients = Coefficients::design(&mode, frequency, source.rate, q, gain_db);
        Ok(Plan::same(
            source,
            vec![Box::new(Biquad::new(coefficients, stages, source.channels))],
        ))
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json!({ "mode": mode, "frequency": frequency, "q": q, "gain_db": gain_db, "stages": stages }),
    ))
}
