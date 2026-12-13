use anyhow::{Result, anyhow};
use ebur128::{EbuR128, Mode};

use super::decode::Source;
use super::dsp::Stage;

const RING: usize = 30;
const TAPS: usize = 21;
const SILENCE: f64 = -70.0;
const RISE: f64 = 1.0058;

pub fn frame_size(rate: u32, milliseconds: u32) -> usize {
    let size = (f64::from(rate) * f64::from(milliseconds) / 1000.0).round() as usize;
    size + size % 2
}

fn weights() -> [f64; TAPS] {
    let sigma: f64 = 3.5;
    let mut out = [0.0; TAPS];
    for (index, weight) in out.iter_mut().enumerate() {
        let x = index as f64 - (TAPS / 2) as f64;
        *weight = (-(x * x) / (2.0 * sigma * sigma)).exp();
    }
    let total: f64 = out.iter().sum();
    for weight in &mut out {
        *weight /= total;
    }
    out
}

pub enum Plan {
    Linear { gain: f64 },
    Dynamic(Box<Gains>),
}

pub struct Gains {
    first: f64,
    deltas: Vec<f64>,
    frame: usize,
    prefill: usize,
    weights: [f64; TAPS],
}

impl Gains {
    fn delta(&self, step: isize) -> f64 {
        usize::try_from(step)
            .ok()
            .and_then(|step| self.deltas.get(step))
            .copied()
            .unwrap_or(self.first)
    }

    fn smoothed(&self, step: usize) -> f64 {
        self.weights
            .iter()
            .enumerate()
            .map(|(tap, weight)| weight * self.delta(step as isize + tap as isize - RING as isize))
            .sum()
    }

    pub fn at(&self, sample: usize) -> f64 {
        if sample < self.prefill {
            return self.first;
        }
        let step = (sample - self.prefill) / self.frame;
        if step >= self.deltas.len() {
            return self.smoothed(self.deltas.len());
        }
        let within = (sample - self.prefill) % self.frame;
        let now = self.smoothed(step);
        let next = self.smoothed(step + 1);
        now + (next - now) * within as f64 / self.frame as f64
    }
}

struct Gate {
    energy: f64,
    blocks: u64,
}

impl Gate {
    fn add(&mut self, momentary: f64) {
        if momentary.is_finite() && momentary > SILENCE {
            self.energy += 10f64.powf((momentary + 0.691) / 10.0);
            self.blocks += 1;
        }
    }

    fn relative(&self) -> f64 {
        if self.blocks == 0 {
            return SILENCE;
        }
        10.0 * (self.energy / self.blocks as f64).log10() - 0.691 - 10.0
    }
}

fn engine(channels: usize, rate: u32, mode: Mode) -> Result<EbuR128> {
    EbuR128::new(channels as u32, rate, mode)
        .map_err(|error| anyhow!("cannot measure loudness: {error}"))
}

fn add(meter: &mut EbuR128, samples: &[f32]) -> Result<()> {
    meter
        .add_frames_f32(samples)
        .map_err(|error| anyhow!("cannot measure loudness: {error}"))
}

pub fn plan(source: &mut Source, target: f64, range: f64) -> Result<(Plan, Option<f64>)> {
    let channels = source.channels;
    let rate = source.rate;
    let mut input = engine(channels, rate, Mode::I | Mode::S)?;
    let mut output = engine(channels, rate, Mode::S)?;
    let frame = frame_size(rate, 100);
    let first_frames = frame_size(rate, 3000);
    let mut gains = Gains {
        first: 1.0,
        deltas: Vec::new(),
        frame,
        prefill: frame_size(rate, 210),
        weights: weights(),
    };
    let mut history: Vec<f32> = Vec::new();
    let mut history_start = 0usize;
    let mut pending: Vec<f32> = Vec::new();
    let mut seen = 0usize;
    let mut gate = Gate {
        energy: 0.0,
        blocks: 0,
    };
    let mut started = false;
    let mut above = true;
    let mut previous = 1.0;
    let mut emitted = Vec::with_capacity(frame * channels);
    while let Some(block) = source.next_block()? {
        pending.extend_from_slice(block);
        while pending.len() >= frame * channels {
            let chunk: Vec<f32> = pending.drain(..frame * channels).collect();
            add(&mut input, &chunk)?;
            gate.add(input.loudness_momentary().unwrap_or(f64::NEG_INFINITY));
            history.extend_from_slice(&chunk);
            seen += frame;
            if seen < first_frames {
                continue;
            }
            let shortterm = input.loudness_shortterm().unwrap_or(f64::NEG_INFINITY);
            let global = input.loudness_global().unwrap_or(f64::NEG_INFINITY);
            let step = gains.deltas.len();
            let out_frame = if started { step + 1 } else { 0 };
            if !started {
                above = shortterm >= SILENCE;
                gains.first = if shortterm <= SILENCE {
                    1.0
                } else {
                    10f64.powf((target - shortterm) / 20.0)
                };
                previous = gains.first;
            }
            emitted.clear();
            for sample in out_frame * frame..(out_frame + 1) * frame {
                let gain = gains.at(sample) as f32;
                let at = (sample - history_start) * channels;
                emitted.extend(history[at..at + channels].iter().map(|value| value * gain));
            }
            add(&mut output, &emitted)?;
            let keep_from = (out_frame + 1) * frame;
            if keep_from > history_start {
                drop(history.drain(..(keep_from - history_start) * channels));
                history_start = keep_from;
            }
            if !started {
                started = true;
                continue;
            }
            if !above {
                if shortterm > SILENCE {
                    previous *= RISE;
                }
                if output.loudness_shortterm().unwrap_or(f64::NEG_INFINITY) >= target {
                    above = true;
                }
            }
            let delta = if shortterm < gate.relative() || shortterm <= SILENCE || !above {
                previous
            } else {
                let half = range / 2.0;
                let envelope = (shortterm - global).clamp(-half, half);
                10f64.powf((envelope + target - shortterm) / 20.0)
            };
            previous = delta;
            gains.deltas.push(delta);
        }
    }
    if !pending.is_empty() {
        add(&mut input, &pending)?;
    }
    let global = input
        .loudness_global()
        .ok()
        .filter(|value| value.is_finite());
    if started {
        return Ok((Plan::Dynamic(Box::new(gains)), global));
    }
    let global =
        global.ok_or_else(|| anyhow!("the audio is too quiet or short to measure its loudness"))?;
    Ok((
        Plan::Linear {
            gain: 10f64.powf((target - global) / 20.0),
        },
        global.into(),
    ))
}

pub struct DynamicGain {
    plan: Plan,
    channels: usize,
    position: usize,
}

impl DynamicGain {
    pub fn new(plan: Plan, channels: usize) -> Self {
        Self {
            plan,
            channels,
            position: 0,
        }
    }
}

impl Stage for DynamicGain {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        for frame in input.chunks_exact(self.channels) {
            let gain = match &self.plan {
                Plan::Linear { gain } => *gain,
                Plan::Dynamic(gains) => gains.at(self.position),
            } as f32;
            out.extend(frame.iter().map(|sample| sample * gain));
            self.position += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "dynamic_tests.rs"]
mod tests;
