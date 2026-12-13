use anyhow::{Result, anyhow};
use ebur128::{EbuR128, Mode};

use super::decode::Source;
use super::dsp::Stage;

const FRAME_MS: u32 = 100;
const WINDOW: usize = 30;
const WINDOW_AHEAD: usize = 9;
const BLOCK: usize = 4;
const RELATIVE_GATE_LU: f64 = 10.0;
const SPREAD: usize = 10;
const SIGMA: f64 = 4.0;
const FADE_STEP_DB: f64 = 0.05;
const FADE_LAG: usize = 22;
const TAIL: usize = 29;
const SILENCE_LUFS: f64 = -70.0;

pub struct Analysis {
    pub frame: usize,
    pub energy: Vec<f64>,
    pub integrated: Vec<Option<f64>>,
}

fn lufs(energy: f64) -> f64 {
    if energy > 0.0 {
        -0.691 + 10.0 * energy.log10()
    } else {
        f64::NEG_INFINITY
    }
}

fn energy(lufs: f64) -> f64 {
    if lufs.is_finite() {
        10f64.powf((lufs + 0.691) / 10.0)
    } else {
        0.0
    }
}

struct Frames {
    meter: EbuR128,
    frame: usize,
    channels: usize,
    filled: usize,
    analysis: Analysis,
}

impl Frames {
    fn new(channels: usize, rate: u32) -> Result<Self> {
        let meter = EbuR128::new(channels as u32, rate, Mode::M | Mode::I | Mode::HISTOGRAM)
            .map_err(|error| anyhow!("cannot measure loudness: {error}"))?;
        let frame = (rate as usize * FRAME_MS as usize / 1000).max(1);
        Ok(Self {
            meter,
            frame,
            channels,
            filled: 0,
            analysis: Analysis {
                frame,
                energy: Vec::new(),
                integrated: Vec::new(),
            },
        })
    }

    fn add(&mut self, mut block: &[f32]) -> Result<()> {
        while !block.is_empty() {
            let take = ((self.frame - self.filled) * self.channels).min(block.len());
            self.meter
                .add_frames_f32(&block[..take])
                .map_err(|error| anyhow!("cannot measure loudness: {error}"))?;
            self.filled += take / self.channels;
            block = &block[take..];
            if self.filled == self.frame {
                self.close();
            }
        }
        Ok(())
    }

    fn close(&mut self) {
        let window = self
            .meter
            .loudness_window(FRAME_MS)
            .unwrap_or(f64::NEG_INFINITY);
        let integrated = self
            .meter
            .loudness_global()
            .ok()
            .filter(|value| value.is_finite());
        self.analysis.energy.push(energy(window));
        self.analysis.integrated.push(integrated);
        self.filled = 0;
    }

    fn finish(mut self) -> Analysis {
        if self.filled > 0 {
            self.close();
        }
        self.analysis
    }
}

pub fn analyze(source: &mut Source) -> Result<Analysis> {
    let mut frames = Frames::new(source.channels, source.rate)?;
    while let Some(block) = source.next_block()? {
        frames.add(block)?;
    }
    Ok(frames.finish())
}

#[cfg(test)]
pub fn analyze_samples(samples: &[f32], channels: usize, rate: u32) -> Result<Analysis> {
    let mut frames = Frames::new(channels, rate)?;
    frames.add(samples)?;
    Ok(frames.finish())
}

struct Smoother {
    weights: Vec<f64>,
    total: f64,
}

impl Smoother {
    fn new() -> Self {
        let weights: Vec<f64> = (0..=2 * SPREAD)
            .map(|index| {
                let offset = index as f64 - SPREAD as f64;
                (-0.5 * (offset / SIGMA).powi(2)).exp()
            })
            .collect();
        let total = weights.iter().sum();
        Self { weights, total }
    }

    fn at(&self, raw: &[f64], frame: usize) -> f64 {
        let last = raw.len().saturating_sub(1) as isize;
        let sum: f64 = self
            .weights
            .iter()
            .enumerate()
            .map(|(index, weight)| {
                let at = (frame as isize + index as isize - SPREAD as isize).clamp(0, last);
                weight * raw[at as usize]
            })
            .sum();
        sum / self.total
    }
}

pub struct Settings {
    pub target: f64,
    pub range: f64,
}

pub struct Plan {
    pub gains_db: Vec<f64>,
    pub faded_in: bool,
}

fn window_loudness(energy: &[f64], frame: usize) -> f64 {
    let count = energy.len();
    let end = (frame + WINDOW_AHEAD).max(WINDOW - 1).min(count - 1);
    let start = (end + 1).saturating_sub(WINDOW);
    let sum: f64 = energy[start..=end].iter().sum();
    lufs(sum / (end + 1 - start) as f64)
}

fn relative_gates(energy: &[f64]) -> Vec<Option<f64>> {
    let mut sum = 0.0;
    let mut count = 0usize;
    let mut running = 0.0;
    energy
        .iter()
        .enumerate()
        .map(|(frame, value)| {
            running += value;
            if frame >= BLOCK {
                running -= energy[frame - BLOCK];
            }
            if frame + 1 >= BLOCK {
                let block = running / BLOCK as f64;
                if lufs(block) > SILENCE_LUFS {
                    sum += block;
                    count += 1;
                }
            }
            (count > 0).then(|| lufs(sum / count as f64) - RELATIVE_GATE_LU)
        })
        .collect()
}

pub fn plan(analysis: &Analysis, settings: &Settings) -> Plan {
    let energy = &analysis.energy;
    let count = energy.len();
    if count == 0 {
        return Plan {
            gains_db: Vec::new(),
            faded_in: false,
        };
    }
    let smoother = Smoother::new();
    let half = settings.range / 2.0;
    let mut fading = window_loudness(energy, 0) < SILENCE_LUFS;
    let faded_in = fading;
    let mut raw: Vec<f64> = Vec::with_capacity(count);
    let gates = relative_gates(energy);
    let mut previous = 0.0;
    for frame in 0..count {
        let short = window_loudness(energy, frame);
        let ahead = (frame + WINDOW_AHEAD).min(count - 1);
        let gated = !fading && gates[ahead].is_some_and(|gate| short < gate);
        if short < SILENCE_LUFS || gated {
            raw.push(previous);
            continue;
        }
        if fading && frame >= FADE_LAG + WINDOW {
            let end = frame - FADE_LAG;
            let sum: f64 = (end + 1 - WINDOW..=end)
                .map(|at| energy[at] * 10f64.powf(smoother.at(&raw, at) / 10.0))
                .sum();
            if lufs(sum / WINDOW as f64) >= settings.target {
                fading = false;
            }
        }
        let gain = if fading {
            previous + FADE_STEP_DB
        } else if frame + WINDOW_AHEAD < WINDOW {
            settings.target - short
        } else {
            let wanted = analysis.integrated[ahead]
                .map_or(previous, |integrated| settings.target - integrated);
            wanted.clamp(
                settings.target - half - short,
                settings.target + half - short,
            )
        };
        raw.push(gain);
        previous = gain;
    }
    let last = count.saturating_sub(TAIL);
    let smoothed: Vec<f64> = (0..=last).map(|frame| smoother.at(&raw, frame)).collect();
    let gains_db = (0..count).map(|frame| smoothed[frame.min(last)]).collect();
    Plan { gains_db, faded_in }
}

pub struct Leveler {
    gains: Vec<f64>,
    frame: usize,
    channels: usize,
    position: usize,
}

impl Leveler {
    pub fn new(gains_db: &[f64], frame: usize, channels: usize) -> Self {
        Self {
            gains: gains_db.to_vec(),
            frame,
            channels,
            position: 0,
        }
    }

    fn gain_at(&self, sample: usize) -> f32 {
        let Some(&last) = self.gains.last() else {
            return 1.0;
        };
        let place = (sample as f64 + 0.5) / self.frame as f64 - 0.5;
        let db = if place <= 0.0 {
            self.gains[0]
        } else {
            let index = place.floor() as usize;
            if index + 1 >= self.gains.len() {
                last
            } else {
                let fraction = place - index as f64;
                self.gains[index] + (self.gains[index + 1] - self.gains[index]) * fraction
            }
        };
        10f64.powf(db / 20.0) as f32
    }
}

impl Stage for Leveler {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        for frame in input.chunks_exact(self.channels) {
            let gain = self.gain_at(self.position);
            out.extend(frame.iter().map(|sample| sample * gain));
            self.position += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "leveler_tests.rs"]
mod tests;
