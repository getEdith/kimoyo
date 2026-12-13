use std::collections::VecDeque;
use std::f64::consts::PI;

use anyhow::{Result, anyhow};
use ebur128::{EbuR128, Mode};

use super::dsp::Stage;

pub struct Loudness {
    pub integrated: Option<f64>,
    pub range: Option<f64>,
    pub true_peak: f64,
}

pub struct Meter {
    engine: EbuR128,
    channels: usize,
    sample_peak: f32,
}

impl Meter {
    pub fn new(channels: usize, rate: u32) -> Result<Self> {
        let meter = EbuR128::new(channels as u32, rate, Mode::I | Mode::LRA | Mode::TRUE_PEAK)
            .map_err(|error| anyhow!("cannot measure loudness: {error}"))?;
        Ok(Self {
            engine: meter,
            channels,
            sample_peak: 0.0,
        })
    }

    pub fn add(&mut self, block: &[f32]) -> Result<()> {
        for &sample in block {
            self.sample_peak = self.sample_peak.max(sample.abs());
        }
        self.engine
            .add_frames_f32(block)
            .map_err(|error| anyhow!("cannot measure loudness: {error}"))
    }

    pub fn finish(&self) -> Loudness {
        let finite =
            |value: Result<f64, ebur128::Error>| value.ok().filter(|value| value.is_finite());
        let sample_peak = f64::from(self.sample_peak);
        let true_peak = (0..self.channels as u32)
            .filter_map(|channel| self.engine.true_peak(channel).ok())
            .fold(sample_peak, f64::max);
        Loudness {
            integrated: finite(self.engine.loudness_global()),
            range: finite(self.engine.loudness_range()),
            true_peak,
        }
    }
}

const PHASES: usize = 4;
const TAPS: usize = 12;
const HALF: usize = TAPS / 2;

fn kernel() -> [[f64; TAPS]; PHASES - 1] {
    let mut table = [[0.0; TAPS]; PHASES - 1];
    for (phase, row) in table.iter_mut().enumerate() {
        let fraction = (phase + 1) as f64 / PHASES as f64;
        for (tap, weight) in row.iter_mut().enumerate() {
            let distance = tap as f64 - (HALF as f64 - 1.0) - fraction;
            let sinc = if distance.abs() < 1e-12 {
                1.0
            } else {
                (PI * distance).sin() / (PI * distance)
            };
            let window = 0.5 + 0.5 * (PI * distance / (HALF as f64 + 0.5)).cos();
            *weight = sinc * window;
        }
        let sum: f64 = row.iter().sum();
        for weight in row.iter_mut() {
            *weight /= sum;
        }
    }
    table
}

pub struct Limiter {
    channels: usize,
    ceiling: f64,
    attack: usize,
    release: f64,
    kernel: [[f64; TAPS]; PHASES - 1],
    input: VecDeque<f32>,
    seen: usize,
    required: VecDeque<(usize, f64)>,
    held: VecDeque<f64>,
    held_sum: f64,
    gain: f64,
    pending: usize,
    emitted: usize,
    lowest: f64,
}

impl Limiter {
    pub fn new(channels: usize, rate: u32, ceiling: f64) -> Self {
        Self::with_timing(channels, rate, ceiling, 0.005, 0.1)
    }

    pub fn with_timing(
        channels: usize,
        rate: u32,
        ceiling: f64,
        attack_seconds: f64,
        release_seconds: f64,
    ) -> Self {
        let attack = (f64::from(rate) * attack_seconds).round().max(1.0) as usize;
        let release = 1.0 - (-1.0 / (f64::from(rate) * release_seconds)).exp();
        let mut limiter = Self {
            channels,
            ceiling,
            attack,
            release,
            kernel: kernel(),
            input: VecDeque::new(),
            seen: 0,
            required: VecDeque::new(),
            held: VecDeque::new(),
            held_sum: 0.0,
            gain: 1.0,
            pending: 0,
            emitted: 0,
            lowest: 1.0,
        };
        let lead = vec![0.0; channels * limiter.lead()];
        limiter.feed(&lead, &mut Vec::new());
        limiter
    }

    pub fn lowest_gain(&self) -> f64 {
        self.lowest
    }

    fn lead(&self) -> usize {
        self.attack + HALF
    }

    fn delay(&self) -> usize {
        2 * self.attack + HALF
    }

    fn sample(&self, frame: usize, channel: usize) -> f32 {
        let first = self.seen - self.input.len() / self.channels;
        self.input[(frame - first) * self.channels + channel]
    }

    fn peak(&self, frame: usize) -> f64 {
        let mut peak = 0f64;
        for channel in 0..self.channels {
            peak = peak.max(f64::from(self.sample(frame, channel).abs()));
            for row in &self.kernel {
                let value: f64 = row
                    .iter()
                    .enumerate()
                    .map(|(tap, weight)| {
                        weight * f64::from(self.sample(frame + tap + 1 - HALF, channel))
                    })
                    .sum();
                peak = peak.max(value.abs());
            }
        }
        peak
    }

    fn feed(&mut self, block: &[f32], out: &mut Vec<f32>) {
        for frame in block.chunks_exact(self.channels) {
            self.input.extend(frame);
            self.seen += 1;
            if self.seen < TAPS {
                continue;
            }
            let measured = self.seen - 1 - HALF;
            let peak = self.peak(measured);
            let need = if peak > self.ceiling {
                self.ceiling / peak
            } else {
                1.0
            };
            while self
                .required
                .back()
                .is_some_and(|&(_, value)| value >= need)
            {
                self.required.pop_back();
            }
            self.required.push_back((measured, need));
            if measured < 2 * self.attack {
                continue;
            }
            let current = measured - 2 * self.attack;
            while self.required.front().is_some_and(|&(at, _)| at < current) {
                self.required.pop_front();
            }
            let hold = self.required.front().map_or(1.0, |&(_, value)| value);
            self.held.push_back(hold);
            self.held_sum += hold;
            if self.held.len() > self.attack + 1 {
                self.held_sum -= self.held.pop_front().unwrap_or(1.0);
            }
            let average = self.held_sum / self.held.len() as f64;
            self.gain = average.min(self.gain + (1.0 - self.gain) * self.release);
            if current >= self.lead() {
                self.lowest = self.lowest.min(self.gain);
                let gain = self.gain as f32;
                for channel in 0..self.channels {
                    out.push(self.sample(current, channel) * gain);
                }
                self.emitted += 1;
            }
            let keep = (self.seen - current - 1).max(TAPS) * self.channels;
            while self.input.len() > keep {
                self.input.pop_front();
            }
        }
    }
}

impl Stage for Limiter {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        self.pending += input.len() / self.channels;
        self.feed(input, out);
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let flush = vec![0.0; self.channels * self.delay()];
        self.feed(&flush, out);
        debug_assert_eq!(self.emitted, self.pending);
        Ok(())
    }
}

#[cfg(test)]
#[path = "loudness_tests.rs"]
mod tests;
