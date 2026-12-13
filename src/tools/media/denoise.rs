use std::f32::consts::TAU;
use std::sync::Arc;

use anyhow::Result;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use serde_json::json;

use super::common::{BITRATE, BITS, FORMAT, INPUT, OUTPUT, Plan, empty_check, transform, written};
use super::dsp::Stage;
use super::filter::{Biquad, Coefficients};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, float};
use crate::{aliases, examples, params};

const SMOOTHING: f32 = 0.8;
const PRIOR: f32 = 0.98;
const MINIMUM_WINDOW_SECONDS: f32 = 1.5;
const SUBWINDOWS: usize = 8;
const MINIMUM_BIAS: f32 = 2.4;
const OVERSUBTRACTION: f32 = 1.4;
const FIXED_FLOOR_OFFSET_DB: f32 = -2.5;
const NEIGHBOURHOOD: usize = 24;
const PROFILE_EVERY: usize = 8;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-denoise",
            Category::Media,
            "Reduce steady background noise like hiss, hum and fan noise with a spectral noise gate that learns the noise floor",
            params![
                INPUT,
                float("reduction_db", "How far to lower the noise, in dB; speech and music above the noise floor are kept", 1.0, 60.0).default("20"),
                float("noise_floor_db", "Assume a fixed noise floor at this level in dBFS instead of measuring it from the quiet parts; levels follow FFmpeg afftdn's nf", -100.0, -10.0).optional(),
                float("highpass_hz", "Also cut rumble below this frequency in Hz; 0 keeps the low end", 0.0, 1000.0).default("0"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_denoise,
        )
        .writes()
        .examples(examples![
            example("Lower hiss by 20 dB", r##"{"input":"{wav}","output":"{out}/clean.wav"}"##).expect("reduction_db: 20"),
            example("Strong cleanup with a rumble cut", r##"{"input":"{wav2}","reduction_db":30,"highpass_hz":80,"output":"{out}/clean.flac"}"##).expect("highpass_hz: 80"),
        ])
        .aliases(aliases![
            alias("reduce-audio-noise", "Remove background noise from a recording"),
            alias("remove-background-noise", "Clean up hiss, hum and room noise"),
            alias("noise-reduction", "Spectral noise reduction for audio"),
            alias("denoise-audio", "Denoise a voice or music recording"),
        ]),
    ]
}

fn audio_denoise(args: &Args) -> Result<Output> {
    let reduction_db = args.f64("reduction_db")?;
    let noise_floor_db = args.opt_f64("noise_floor_db");
    let highpass_hz = args.f64("highpass_hz")?;
    let result = transform(args, "denoised", |source| {
        let mut stages: Vec<Box<dyn Stage>> = Vec::new();
        let nyquist = f64::from(source.rate) / 2.0;
        if highpass_hz > 0.0 && highpass_hz < nyquist {
            let coefficients =
                Coefficients::design("highpass", highpass_hz, source.rate, 0.707, 0.0);
            stages.push(Box::new(Biquad::new(coefficients, 1, source.channels)));
        }
        stages.push(Box::new(SpectralDenoise::new(
            source.channels,
            source.rate,
            reduction_db as f32,
            noise_floor_db.map(|db| db as f32),
        )));
        Ok(Plan::same(source, stages))
    })?;
    empty_check(&result.summary)?;
    Ok(written(
        &result.summary,
        json!({
            "reduction_db": reduction_db,
            "noise_floor": noise_floor_db.map_or_else(|| "estimated".to_owned(), |db| format!("{db} dBFS")),
            "highpass_hz": highpass_hz,
        }),
    ))
}

pub fn frame_size(rate: u32) -> usize {
    match rate {
        0..=24_000 => 1024,
        24_001..=50_000 => 2048,
        _ => 4096,
    }
}

struct Channel {
    input: Vec<f32>,
    accumulator: Vec<f32>,
    smoothed: Vec<f32>,
    current_minimum: Vec<f32>,
    minima: Vec<Vec<f32>>,
    tracked: Vec<f32>,
    noise: Vec<f32>,
    clean: Vec<f32>,
    spectrum: Vec<Complex32>,
}

pub struct SpectralDenoise {
    channels: usize,
    size: usize,
    hop: usize,
    window: Vec<f32>,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex32>,
    neighbours: Vec<f32>,
    floor_gain: f32,
    fixed_noise: Option<f32>,
    oversubtraction: f32,
    subwindow_frames: usize,
    frames: usize,
    skip: usize,
    received: u64,
    emitted: u64,
    state: Vec<Channel>,
}

impl SpectralDenoise {
    pub fn new(channels: usize, rate: u32, reduction_db: f32, noise_floor_db: Option<f32>) -> Self {
        let size = frame_size(rate);
        let hop = size / 4;
        let window: Vec<f32> = (0..size)
            .map(|n| (0.5 - 0.5 * (TAU * n as f32 / size as f32).cos()).sqrt())
            .collect();
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(size);
        let inverse = planner.plan_fft_inverse(size);
        let scratch_len = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        let bins = size / 2 + 1;
        let frames_per_second = rate as f32 / hop as f32;
        let subwindow_frames =
            ((MINIMUM_WINDOW_SECONDS * frames_per_second) / SUBWINDOWS as f32).ceil() as usize;
        let fixed_noise = noise_floor_db
            .map(|db| 10f32.powf((db + FIXED_FLOOR_OFFSET_DB) / 10.0) * size as f32 / 2.0);
        let oversubtraction = if fixed_noise.is_some() {
            1.0
        } else {
            OVERSUBTRACTION
        };
        let state = (0..channels)
            .map(|_| Channel {
                input: vec![0.0; size - hop],
                accumulator: vec![0.0; size],
                smoothed: vec![0.0; bins],
                current_minimum: vec![f32::MAX; bins],
                minima: Vec::new(),
                tracked: vec![0.0; bins],
                noise: vec![0.0; bins],
                clean: vec![0.0; bins],
                spectrum: vec![Complex32::default(); size],
            })
            .collect();
        Self {
            channels,
            size,
            hop,
            window,
            forward,
            inverse,
            scratch: vec![Complex32::default(); scratch_len],
            neighbours: Vec::with_capacity(2 * NEIGHBOURHOOD + 1),
            floor_gain: 10f32.powf(-reduction_db / 20.0),
            fixed_noise,
            oversubtraction,
            subwindow_frames: subwindow_frames.max(1),
            frames: 0,
            skip: size - hop,
            received: 0,
            emitted: 0,
            state,
        }
    }

    fn ready(&self) -> bool {
        self.state
            .first()
            .is_some_and(|channel| channel.input.len() >= self.size)
    }

    fn process_frame(&mut self, out: &mut Vec<f32>) {
        let size = self.size;
        let hop = self.hop;
        let bins = size / 2 + 1;
        let warm_frames = (size - hop) / hop;
        let warm = self.frames < warm_frames;
        let first = self.frames == warm_frames;
        let refresh_profile =
            !warm && (first || (self.frames - warm_frames).is_multiple_of(PROFILE_EVERY));
        let close_subwindow =
            !warm && (self.frames - warm_frames + 1).is_multiple_of(self.subwindow_frames);
        for channel in &mut self.state {
            for (index, value) in channel.spectrum.iter_mut().enumerate() {
                *value = Complex32::new(channel.input[index] * self.window[index], 0.0);
            }
            self.forward
                .process_with_scratch(&mut channel.spectrum, &mut self.scratch);
            for bin in 0..if warm { 0 } else { bins } {
                let power = channel.spectrum[bin].norm_sqr();
                channel.smoothed[bin] = if first {
                    power
                } else {
                    SMOOTHING * channel.smoothed[bin] + (1.0 - SMOOTHING) * power
                };
                channel.current_minimum[bin] =
                    channel.current_minimum[bin].min(channel.smoothed[bin]);
                channel.tracked[bin] = channel
                    .minima
                    .iter()
                    .map(|minima| minima[bin])
                    .fold(channel.current_minimum[bin], f32::min)
                    * MINIMUM_BIAS;
            }
            match self.fixed_noise {
                Some(noise) => channel.noise.fill(noise),
                None if !refresh_profile => {}
                None => {
                    smooth_noise_profile(
                        &channel.tracked,
                        &mut channel.noise,
                        &mut self.neighbours,
                    );
                }
            }
            for bin in 0..if warm { 0 } else { bins } {
                let power = channel.spectrum[bin].norm_sqr();
                let noise = channel.noise[bin].max(f32::MIN_POSITIVE) * self.oversubtraction;
                let posterior = power / noise;
                let prior = if first {
                    (posterior - 1.0).max(0.0)
                } else {
                    PRIOR * channel.clean[bin] / noise + (1.0 - PRIOR) * (posterior - 1.0).max(0.0)
                };
                let gain = (prior / (1.0 + prior)).max(self.floor_gain);
                channel.clean[bin] = gain * gain * power;
                channel.spectrum[bin] *= gain;
                if bin > 0 && bin < size - bin {
                    channel.spectrum[size - bin] *= gain;
                }
            }
            if close_subwindow {
                channel.minima.push(channel.current_minimum.clone());
                if channel.minima.len() > SUBWINDOWS {
                    channel.minima.remove(0);
                }
                channel.current_minimum.fill(f32::MAX);
            }
            self.inverse
                .process_with_scratch(&mut channel.spectrum, &mut self.scratch);
            let scale = 0.5 / size as f32;
            for (index, value) in channel.spectrum.iter().enumerate() {
                channel.accumulator[index] += value.re * scale * self.window[index];
            }
            channel.input.drain(..hop);
        }
        self.frames += 1;
        for index in 0..hop {
            if self.skip > 0 {
                self.skip -= 1;
                continue;
            }
            if self.emitted >= self.received {
                break;
            }
            for channel in &self.state {
                out.push(channel.accumulator[index]);
            }
            self.emitted += 1;
        }
        for channel in &mut self.state {
            channel.accumulator.copy_within(hop.., 0);
            let len = channel.accumulator.len();
            channel.accumulator[len - hop..].fill(0.0);
        }
    }
}

fn smooth_noise_profile(tracked: &[f32], noise: &mut [f32], neighbours: &mut Vec<f32>) {
    let bins = tracked.len();
    for (bin, slot) in noise.iter_mut().enumerate() {
        let low = bin.saturating_sub(NEIGHBOURHOOD);
        let high = (bin + NEIGHBOURHOOD + 1).min(bins);
        neighbours.clear();
        neighbours.extend_from_slice(&tracked[low..high]);
        let middle = neighbours.len() / 2;
        let (_, median, _) = neighbours.select_nth_unstable_by(middle, f32::total_cmp);
        *slot = *median;
    }
}

impl Stage for SpectralDenoise {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        for frame in input.chunks_exact(self.channels) {
            for (channel, &sample) in self.state.iter_mut().zip(frame) {
                channel.input.push(sample);
            }
            self.received += 1;
        }
        while self.ready() {
            self.process_frame(out);
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        while self.emitted < self.received {
            for channel in &mut self.state {
                channel.input.resize(channel.input.len() + self.hop, 0.0);
            }
            while self.ready() && self.emitted < self.received {
                self.process_frame(out);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "denoise_tests.rs"]
mod tests;
