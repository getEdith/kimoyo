use std::collections::VecDeque;
use std::f64::consts::PI;

use anyhow::{Result, anyhow};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, FixedAsync, Indexing, Resampler as _, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};

pub trait Stage {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()>;
    fn finish(&mut self, _out: &mut Vec<f32>) -> Result<()> {
        Ok(())
    }
    fn done(&self) -> bool {
        false
    }
}

#[derive(Default)]
pub struct Chain {
    stages: Vec<Box<dyn Stage>>,
    front: Vec<f32>,
    back: Vec<f32>,
}

impl Chain {
    pub fn new(stages: Vec<Box<dyn Stage>>) -> Self {
        Self {
            stages,
            front: Vec::new(),
            back: Vec::new(),
        }
    }

    pub fn done(&self) -> bool {
        self.stages.iter().any(|stage| stage.done())
    }

    pub fn push(&mut self, input: &[f32]) -> Result<&[f32]> {
        self.front.clear();
        self.front.extend_from_slice(input);
        for stage in &mut self.stages {
            self.back.clear();
            stage.push(&self.front, &mut self.back)?;
            std::mem::swap(&mut self.front, &mut self.back);
        }
        Ok(&self.front)
    }

    pub fn finish(&mut self) -> Result<&[f32]> {
        self.front.clear();
        for stage in &mut self.stages {
            self.back.clear();
            stage.push(&self.front, &mut self.back)?;
            stage.finish(&mut self.back)?;
            std::mem::swap(&mut self.front, &mut self.back);
        }
        Ok(&self.front)
    }
}

pub struct Gain(pub f32);

impl Stage for Gain {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        out.extend(input.iter().map(|sample| sample * self.0));
        Ok(())
    }
}

pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

pub struct Trim {
    channels: usize,
    start: u64,
    end: Option<u64>,
    position: u64,
}

impl Trim {
    pub fn new(channels: usize, start: u64, end: Option<u64>) -> Self {
        Self {
            channels,
            start,
            end,
            position: 0,
        }
    }
}

impl Stage for Trim {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        let frames = (input.len() / self.channels) as u64;
        let first = self.start.saturating_sub(self.position).min(frames);
        let last = self
            .end
            .map_or(frames, |end| end.saturating_sub(self.position).min(frames));
        if last > first {
            out.extend_from_slice(
                &input[first as usize * self.channels..last as usize * self.channels],
            );
        }
        self.position += frames;
        Ok(())
    }

    fn done(&self) -> bool {
        self.end.is_some_and(|end| self.position >= end)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Linear,
    EqualPower,
    Exponential,
    Logarithmic,
}

impl Curve {
    pub fn parse(name: &str) -> Self {
        match name {
            "equal-power" => Self::EqualPower,
            "exponential" => Self::Exponential,
            "logarithmic" => Self::Logarithmic,
            _ => Self::Linear,
        }
    }

    pub fn gain(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EqualPower => (t * PI / 2.0).sin(),
            Self::Exponential => t * t,
            Self::Logarithmic => 1.0 - (1.0 - t) * (1.0 - t),
        }
    }
}

pub struct Fade {
    channels: usize,
    rise: u64,
    fall: usize,
    curve: Curve,
    position: u64,
    tail: VecDeque<f32>,
}

impl Fade {
    pub fn new(channels: usize, fade_in: u64, fade_out: u64, curve: Curve) -> Self {
        Self {
            channels,
            rise: fade_in,
            fall: fade_out as usize,
            curve,
            position: 0,
            tail: VecDeque::new(),
        }
    }
}

impl Stage for Fade {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        for frame in input.chunks_exact(self.channels) {
            let gain = if self.position < self.rise {
                self.curve.gain(self.position as f64 / self.rise as f64) as f32
            } else {
                1.0
            };
            self.position += 1;
            self.tail.extend(frame.iter().map(|sample| sample * gain));
        }
        let keep = self.fall * self.channels;
        if self.tail.len() > keep {
            let extra = self.tail.len() - keep;
            out.extend(self.tail.drain(..extra));
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let frames = self.tail.len() / self.channels;
        let length = self.fall.max(1) as f64;
        for (index, sample) in self.tail.drain(..).enumerate() {
            let frame = index / self.channels;
            let remaining = (frames - frame) as f64 - 1.0;
            out.push(sample * self.curve.gain(remaining / length) as f32);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapping {
    Mix,
    Pick(usize),
    Duplicate,
    Swap,
    Fit,
}

pub struct Channels {
    from: usize,
    to: usize,
    mapping: Mapping,
    downmix: Option<Vec<Vec<f32>>>,
}

impl Channels {
    pub fn new(from: usize, to: usize, mapping: Mapping) -> Self {
        let downmix = (to <= 2
            && matches!(mapping, Mapping::Mix | Mapping::Duplicate | Mapping::Fit))
        .then(|| super::channel_order::downmix(from, to))
        .flatten();
        Self {
            from,
            to,
            mapping,
            downmix,
        }
    }
}

impl Channels {
    pub fn full_level(from: usize, to: usize, surround: super::channel_order::Surround) -> Self {
        Self {
            from,
            to,
            mapping: Mapping::Mix,
            downmix: super::channel_order::full_level(from, to, surround),
        }
    }
}

impl Stage for Channels {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        let from = self.from;
        if let Some(rows) = &self.downmix {
            for frame in input.chunks_exact(from) {
                let mixed = rows.iter().map(|row| {
                    row.iter()
                        .zip(frame)
                        .map(|(gain, sample)| gain * sample)
                        .sum::<f32>()
                });
                if rows.len() == 1 {
                    let mono = mixed.sum::<f32>();
                    out.extend(std::iter::repeat_n(mono, self.to));
                } else {
                    out.extend(mixed);
                }
            }
            return Ok(());
        }
        for frame in input.chunks_exact(from) {
            match self.mapping {
                Mapping::Mix | Mapping::Duplicate => {
                    let mix = frame.iter().sum::<f32>() / from as f32;
                    out.extend(std::iter::repeat_n(mix, self.to));
                }
                Mapping::Pick(channel) => {
                    let value = frame.get(channel).copied().unwrap_or(0.0);
                    out.extend(std::iter::repeat_n(value, self.to));
                }
                Mapping::Swap => {
                    let start = out.len();
                    out.extend_from_slice(frame);
                    if frame.len() >= 2 {
                        out.swap(start, start + 1);
                    }
                }
                Mapping::Fit => {
                    if self.to == 1 {
                        out.push(frame.iter().sum::<f32>() / from as f32);
                    } else if from == 1 {
                        out.extend(std::iter::repeat_n(frame[0], self.to));
                    } else {
                        for channel in 0..self.to {
                            out.push(frame.get(channel).copied().unwrap_or(0.0));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

const ALIGNED_LENGTH: usize = 256;

fn greatest_common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}

pub struct Resample {
    inner: Async<f32>,
    channels: usize,
    ratio: f64,
    pending: Vec<f32>,
    scratch: Vec<f32>,
    taken: u64,
    emitted: u64,
    skip: usize,
}

impl Resample {
    pub fn new(channels: usize, ratio: f64) -> Result<Self> {
        Self::with_length(channels, ratio, 128)
    }

    pub fn aligned(channels: usize, from: u32, to: u32) -> Result<Self> {
        let mut resample =
            Self::with_length(channels, f64::from(to) / f64::from(from), ALIGNED_LENGTH)?;
        let common = greatest_common_divisor(from, to);
        let (step_in, step_out) = ((from / common) as usize, (to / common) as usize);
        let half = ALIGNED_LENGTH / 2;
        let steps = half.div_ceil(step_in);
        resample.pending = vec![0.0; (steps * step_in - half) * channels];
        resample.skip = steps * step_out - 1;
        Ok(resample)
    }

    fn with_length(channels: usize, ratio: f64, length: usize) -> Result<Self> {
        let params = SincInterpolationParameters::new(length, WindowFunction::BlackmanHarris2)
            .oversampling_factor(256)
            .interpolation(SincInterpolationType::Quadratic);
        let inner = Async::<f32>::new_sinc(ratio, 1.0, &params, 1024, channels, FixedAsync::Input)
            .map_err(|error| anyhow!("cannot set up the resampler: {error}"))?;
        let skip = inner.output_delay();
        Ok(Self {
            inner,
            channels,
            ratio,
            pending: Vec::new(),
            scratch: Vec::new(),
            taken: 0,
            emitted: 0,
            skip,
        })
    }

    fn run(&mut self, partial: Option<usize>, out: &mut Vec<f32>) -> Result<()> {
        let channels = self.channels;
        let need = self.inner.input_frames_next();
        let available = self.pending.len() / channels;
        let frames = available.max(need);
        self.pending.resize(frames * channels, 0.0);
        let capacity = self.inner.output_frames_max();
        self.scratch.resize(capacity * channels, 0.0);
        let input = InterleavedSlice::new(&self.pending[..], channels, frames)
            .map_err(|error| anyhow!("resampler buffer error: {error}"))?;
        let mut output = InterleavedSlice::new_mut(&mut self.scratch[..], channels, capacity)
            .map_err(|error| anyhow!("resampler buffer error: {error}"))?;
        let indexing = partial.map(|len| Indexing::new().partial_len(len));
        let (used, made) = self
            .inner
            .process_into_buffer(&input, &mut output, indexing.as_ref())
            .map_err(|error| anyhow!("resampling failed: {error}"))?;
        let consumed = partial.map_or(used, |len| len.min(available));
        self.pending.truncate(available * channels);
        drop(self.pending.drain(..consumed * channels));
        let skip = self.skip.min(made);
        self.skip -= skip;
        out.extend_from_slice(&self.scratch[skip * channels..made * channels]);
        self.emitted += (made - skip) as u64;
        Ok(())
    }
}

impl Stage for Resample {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        self.pending.extend_from_slice(input);
        self.taken += (input.len() / self.channels) as u64;
        while self.pending.len() / self.channels >= self.inner.input_frames_next() {
            self.run(None, out)?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let expected = (self.taken as f64 * self.ratio).round() as u64;
        let start = out.len();
        let before = self.emitted;
        let mut guard = 0;
        while self.emitted < expected && guard < 1_000 {
            let available = self.pending.len() / self.channels;
            self.run(Some(available), out)?;
            guard += 1;
        }
        let wanted = (expected.saturating_sub(before)) as usize * self.channels;
        out.truncate(start + wanted.min(out.len() - start));
        self.emitted = expected;
        Ok(())
    }
}

pub struct Stretch {
    channels: usize,
    tempo: f64,
    size: usize,
    hop: usize,
    tolerance: usize,
    window: Vec<f32>,
    input: Vec<f32>,
    mono: Vec<f32>,
    input_base: u64,
    output: Vec<f32>,
    output_base: u64,
    frame: u64,
    previous: Option<u64>,
    taken: u64,
    emitted: u64,
}

impl Stretch {
    pub fn new(channels: usize, rate: u32, tempo: f64) -> Self {
        let size = ((f64::from(rate) * 0.04) as usize).max(64) & !1;
        let hop = size / 2;
        let tolerance = ((f64::from(rate) * 0.012) as usize).max(8);
        let window = (0..size)
            .map(|index| (0.5 - 0.5 * (2.0 * PI * index as f64 / size as f64).cos()) as f32)
            .collect();
        let mut stretch = Self {
            channels,
            tempo,
            size,
            hop,
            tolerance,
            window,
            input: Vec::new(),
            mono: Vec::new(),
            input_base: 0,
            output: Vec::new(),
            output_base: 0,
            frame: 0,
            previous: None,
            taken: 0,
            emitted: 0,
        };
        stretch.input.resize(hop * channels, 0.0);
        stretch.mono.resize(hop, 0.0);
        stretch
    }

    fn append(&mut self, input: &[f32]) {
        self.input.extend_from_slice(input);
        let channels = self.channels;
        self.mono.extend(
            input
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32),
        );
    }

    fn nominal(&self, frame: u64) -> u64 {
        let padding = self.hop as f64;
        let position = padding + (frame as f64 * self.hop as f64 - padding) * self.tempo;
        position.max(0.0).round() as u64
    }

    fn available_end(&self) -> u64 {
        self.input_base + self.mono.len() as u64
    }

    fn correlation(&self, candidate: u64, target: u64, step: usize) -> f32 {
        let a = (candidate - self.input_base) as usize;
        let b = (target - self.input_base) as usize;
        let left = &self.mono[a..a + self.hop];
        let right = &self.mono[b..b + self.hop];
        left.iter()
            .step_by(step)
            .zip(right.iter().step_by(step))
            .map(|(x, y)| x * y)
            .sum()
    }

    fn choose(&self, nominal: u64) -> u64 {
        let Some(previous) = self.previous else {
            return nominal;
        };
        let target = previous + self.hop as u64;
        let low = nominal
            .saturating_sub(self.tolerance as u64)
            .max(self.input_base);
        let high = nominal + self.tolerance as u64;
        let coarse = 4;
        let mut best = nominal.max(low);
        let mut best_score = f32::NEG_INFINITY;
        let mut candidate = low;
        while candidate <= high {
            let score = self.correlation(candidate, target, 4);
            if score > best_score {
                best_score = score;
                best = candidate;
            }
            candidate += coarse;
        }
        let fine_low = best.saturating_sub(coarse).max(low);
        let fine_high = (best + coarse).min(high);
        let mut best_score = f32::NEG_INFINITY;
        let mut refined = best;
        for candidate in fine_low..=fine_high {
            let score = self.correlation(candidate, target, 1);
            if score > best_score {
                best_score = score;
                refined = candidate;
            }
        }
        refined
    }

    fn expected(&self) -> u64 {
        (self.taken as f64 / self.tempo).round() as u64
    }

    fn process(&mut self, out: &mut Vec<f32>, last: bool) {
        let channels = self.channels;
        loop {
            if last && self.emitted >= self.expected() {
                return;
            }
            let nominal = self.nominal(self.frame);
            let need_search = nominal + self.tolerance as u64 + self.size as u64;
            let need_target = self
                .previous
                .map_or(0, |previous| previous + self.hop as u64 + self.hop as u64);
            let need = need_search.max(need_target);
            if need > self.available_end() {
                if !last {
                    return;
                }
                let missing = (need - self.available_end()) as usize;
                self.input
                    .resize(self.input.len() + missing * channels, 0.0);
                self.mono.resize(self.mono.len() + missing, 0.0);
            }
            let chosen = self.choose(nominal);
            let start = self.frame * self.hop as u64;
            let offset = (start - self.output_base) as usize;
            let end = offset + self.size;
            if self.output.len() < end * channels {
                self.output.resize(end * channels, 0.0);
            }
            let source = (chosen - self.input_base) as usize;
            for index in 0..self.size {
                let weight = self.window[index];
                let from = (source + index) * channels;
                let to = (offset + index) * channels;
                for channel in 0..channels {
                    self.output[to + channel] += weight * self.input[from + channel];
                }
            }
            self.previous = Some(chosen);
            self.frame += 1;
            let ready = (self.frame * self.hop as u64 - self.output_base) as usize;
            let padding = self.hop as u64;
            let ready_start = self.output_base;
            self.output_base += ready as u64;
            let skip = if ready_start < padding {
                ((padding - ready_start) as usize).min(ready)
            } else {
                0
            };
            let mut count = (ready - skip) as u64;
            if last {
                let left = self.expected().saturating_sub(self.emitted);
                count = count.min(left);
            }
            out.extend_from_slice(
                &self.output[skip * channels..(skip + count as usize) * channels],
            );
            drop(self.output.drain(..ready * channels));
            self.emitted += count;
            let keep_from = self
                .nominal(self.frame)
                .saturating_sub(self.tolerance as u64)
                .min(chosen + self.hop as u64);
            if keep_from > self.input_base + 16_384 {
                let drop_frames = (keep_from - self.input_base) as usize;
                drop(self.input.drain(..drop_frames * channels));
                drop(self.mono.drain(..drop_frames));
                self.input_base += drop_frames as u64;
            }
        }
    }
}

impl Stage for Stretch {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        self.taken += (input.len() / self.channels) as u64;
        self.append(input);
        self.process(out, false);
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        self.process(out, true);
        Ok(())
    }
}

pub struct Silence {
    channels: usize,
    window: usize,
    threshold: f32,
    min_frames: u64,
    pad: usize,
    partial: Vec<f32>,
    run: Vec<f32>,
    run_frames: u64,
    long: bool,
    edge: bool,
    tail: VecDeque<f32>,
    started: bool,
    pub removed: u64,
    pub cuts: u64,
}

impl Silence {
    pub fn new(
        channels: usize,
        rate: u32,
        threshold_db: f64,
        min_seconds: f64,
        pad_seconds: f64,
    ) -> Self {
        Self {
            channels,
            window: (rate / 100).max(1) as usize,
            threshold: db_to_gain(threshold_db) as f32,
            min_frames: if min_seconds.is_finite() {
                (min_seconds * f64::from(rate)).round() as u64
            } else {
                u64::MAX
            },
            pad: (pad_seconds * f64::from(rate)).round() as usize,
            partial: Vec::new(),
            run: Vec::new(),
            run_frames: 0,
            long: false,
            edge: false,
            tail: VecDeque::new(),
            started: false,
            removed: 0,
            cuts: 0,
        }
    }

    fn silent(&self, block: &[f32]) -> bool {
        let energy: f64 = block
            .iter()
            .map(|&sample| f64::from(sample) * f64::from(sample))
            .sum();
        let rms = (energy / block.len().max(1) as f64).sqrt();
        rms < f64::from(self.threshold)
    }

    fn window_in(&mut self, block: &[f32], out: &mut Vec<f32>) {
        let channels = self.channels;
        let frames = (block.len() / channels) as u64;
        if self.silent(block) {
            self.run_frames += frames;
            if self.long {
                self.tail.extend(block.iter().copied());
                let excess = self.tail.len().saturating_sub(self.pad * channels);
                drop(self.tail.drain(..excess));
            } else {
                self.run.extend_from_slice(block);
                if self.run_frames >= self.min_frames || !self.started {
                    self.edge = self.run_frames < self.min_frames;
                    self.long = true;
                    if self.started {
                        let head = (self.pad * channels).min(self.run.len());
                        out.extend_from_slice(&self.run[..head]);
                    }
                    let keep = (self.pad * channels).min(self.run.len());
                    self.tail
                        .extend(self.run[self.run.len() - keep..].iter().copied());
                    self.run.clear();
                }
            }
        } else {
            self.close_run(out, false);
            out.extend_from_slice(block);
            self.started = true;
        }
    }

    fn close_run(&mut self, out: &mut Vec<f32>, end: bool) {
        if self.run_frames == 0 {
            return;
        }
        let channels = self.channels as u64;
        if self.long {
            let head = if self.started { self.pad as u64 } else { 0 };
            let tail = if end {
                0
            } else {
                out.extend(self.tail.iter().copied());
                (self.tail.len() as u64) / channels
            };
            self.removed += self.run_frames.saturating_sub(head + tail);
            if !(self.edge && self.run_frames < self.min_frames) {
                self.cuts += 1;
            }
        } else if end {
            let head = (self.pad * self.channels).min(self.run.len());
            out.extend_from_slice(&self.run[..head]);
            self.removed += self.run_frames.saturating_sub(head as u64 / channels);
        } else {
            out.extend_from_slice(&self.run);
        }
        self.run.clear();
        self.tail.clear();
        self.run_frames = 0;
        self.long = false;
        self.edge = false;
    }
}

impl Stage for Silence {
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        self.partial.extend_from_slice(input);
        let size = self.window * self.channels;
        let mut offset = 0;
        let partial = std::mem::take(&mut self.partial);
        while partial.len() - offset >= size {
            self.window_in(&partial[offset..offset + size], out);
            offset += size;
        }
        self.partial = partial;
        drop(self.partial.drain(..offset));
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        if !self.partial.is_empty() {
            let block = std::mem::take(&mut self.partial);
            self.window_in(&block, out);
        }
        self.close_run(out, true);
        Ok(())
    }
}
