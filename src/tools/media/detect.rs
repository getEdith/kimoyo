use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Value, json};

use super::common::{INPUT, invalid, seconds};
use super::decode::Source;
use super::dsp::db_to_gain;
use super::encode::round;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, float};
use crate::{aliases, examples, params};

pub const THRESHOLD: Param = float(
    "threshold_db",
    "Level below which audio counts as silence, in dBFS",
    -90.0,
    -10.0,
)
.default("-45");
pub const MIN_SILENCE: Param = float(
    "min_silence",
    "Shortest pause that counts, in seconds",
    0.05,
    60.0,
)
.default("0.5");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-silence-detect",
            Category::Media,
            "Find the silent stretches of a recording and report where each starts and ends",
            params![INPUT, THRESHOLD, MIN_SILENCE],
            silence_detect,
        )
        .examples(examples![
            example(
                "Find pauses of half a second or more",
                r##"{"input":"{wav}"}"##
            )
            .expect("1.000 s to 1.600 s"),
            example(
                "Only report long pauses",
                r##"{"input":"{wav}","min_silence":2}"##
            )
            .expect("silent_ranges: 0"),
        ])
        .aliases(aliases![
            alias("silence-detector", "Find the pauses in a recording"),
            alias("detect-silence", "List silent stretches with timestamps"),
        ]),
        Tool::new(
            "audio-bpm",
            Category::Media,
            "Estimate the tempo of music in beats per minute",
            params![
                INPUT,
                float("min_bpm", "Slowest tempo to consider", 30.0, 300.0).default("70"),
                float("max_bpm", "Fastest tempo to consider", 30.0, 300.0).default("180"),
            ],
            audio_bpm,
        )
        .examples(examples![
            example(
                "Estimate the tempo of a click track",
                r##"{"input":"{beat}"}"##
            )
            .expect("bpm: 120.0"),
            example(
                "Search a narrow tempo range",
                r##"{"input":"{beat}","min_bpm":90,"max_bpm":150}"##
            )
            .expect("bpm: 120.0"),
        ])
        .aliases(aliases![
            alias("bpm-detector", "Find the tempo of a song"),
            alias("tempo-detector", "Estimate beats per minute"),
        ]),
    ]
}

pub struct Windows {
    channels: usize,
    size: usize,
    partial: Vec<f32>,
}

impl Windows {
    pub fn new(channels: usize, size: usize) -> Self {
        Self {
            channels,
            size: size.max(1),
            partial: Vec::new(),
        }
    }

    pub fn push(&mut self, block: &[f32], mut each: impl FnMut(&[f32])) {
        let size = self.size * self.channels;
        let mut rest = block;
        if !self.partial.is_empty() {
            let need = size - self.partial.len();
            let take = need.min(rest.len());
            self.partial.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.partial.len() < size {
                return;
            }
            each(&self.partial);
            self.partial.clear();
        }
        let mut chunks = rest.chunks_exact(size);
        for chunk in &mut chunks {
            each(chunk);
        }
        self.partial.extend_from_slice(chunks.remainder());
    }

    pub fn finish(&mut self, mut each: impl FnMut(&[f32])) {
        if !self.partial.is_empty() {
            each(&self.partial);
            self.partial.clear();
        }
    }
}

pub fn rms(block: &[f32]) -> f64 {
    let energy: f64 = block
        .iter()
        .map(|&sample| f64::from(sample) * f64::from(sample))
        .sum();
    (energy / block.len().max(1) as f64).sqrt()
}

fn silence_detect(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let threshold = db_to_gain(args.f64("threshold_db")?);
    let mut source = Source::open(&input)?;
    let channels = source.channels;
    let rate = f64::from(source.rate);
    let min_frames = (args.f64("min_silence")? * rate).round() as u64;
    let mut windows = Windows::new(channels, (source.rate / 100) as usize);
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let mut position = 0u64;
    let mut run_start: Option<u64> = None;
    let mut track = |block: &[f32], ranges: &mut Vec<(u64, u64)>| {
        let frames = (block.len() / channels) as u64;
        if rms(block) < threshold {
            run_start.get_or_insert(position);
        } else if let Some(start) = run_start.take() {
            if position - start >= min_frames {
                ranges.push((start, position));
            }
        }
        position += frames;
    };
    while let Some(block) = source.next_block()? {
        windows.push(block, |window| track(window, &mut ranges));
    }
    windows.finish(|window| track(window, &mut ranges));
    if let Some(start) = run_start {
        if position - start >= min_frames {
            ranges.push((start, position));
        }
    }
    if position == 0 {
        return Err(super::common::unsupported("the audio is empty"));
    }
    let total: u64 = ranges.iter().map(|(start, end)| end - start).sum();
    let mut text = format!(
        "silent_ranges: {}\nsilent_seconds: {:.3}\nduration: {:.3}",
        ranges.len(),
        total as f64 / rate,
        position as f64 / rate
    );
    let list: Vec<Value> = ranges
        .iter()
        .map(|&(start, end)| {
            let _ = write!(
                text,
                "\n{:.3} s to {:.3} s ({:.3} s)",
                start as f64 / rate,
                end as f64 / rate,
                (end - start) as f64 / rate
            );
            json!({
                "start": seconds(start as f64 / rate),
                "end": seconds(end as f64 / rate),
                "duration": seconds((end - start) as f64 / rate),
            })
        })
        .collect();
    Ok(Output::with(
        text,
        json!({
            "silent_ranges": ranges.len(),
            "silent_seconds": seconds(total as f64 / rate),
            "duration": seconds(position as f64 / rate),
            "ranges": list,
        }),
    ))
}

pub fn onset_envelope(source: &mut Source, hop: usize) -> Result<Vec<f32>> {
    let channels = source.channels;
    let mut windows = Windows::new(channels, hop);
    let mut levels: Vec<f32> = Vec::new();
    while let Some(block) = source.next_block()? {
        windows.push(block, |window| levels.push(rms(window) as f32));
    }
    windows.finish(|window| levels.push(rms(window) as f32));
    let mut onsets = Vec::with_capacity(levels.len());
    let mut previous = 0f32;
    for level in levels {
        let compressed = (1.0 + 100.0 * level).ln();
        onsets.push((compressed - previous).max(0.0));
        previous = compressed;
    }
    Ok(onsets)
}

const KERNEL: [f64; 5] = [0.25, 0.5, 1.0, 0.5, 0.25];

pub fn tempo(
    onsets: &[f32],
    frames_per_second: f64,
    min_bpm: f64,
    max_bpm: f64,
) -> Option<(f64, f64)> {
    let count = onsets.len();
    let mean = onsets.iter().map(|&value| f64::from(value)).sum::<f64>() / count.max(1) as f64;
    let centered: Vec<f64> = (0..count)
        .map(|index| {
            KERNEL
                .iter()
                .enumerate()
                .filter_map(|(tap, weight)| {
                    (index + tap)
                        .checked_sub(2)
                        .and_then(|at| onsets.get(at))
                        .map(|&value| (f64::from(value) - mean) * weight)
                })
                .sum::<f64>()
        })
        .collect();
    let energy: f64 = centered.iter().map(|value| value * value).sum::<f64>() / count.max(1) as f64;
    if energy <= 1e-12 {
        return None;
    }
    let shortest = (60.0 / max_bpm * frames_per_second).floor().max(1.0) as usize;
    let longest = (60.0 / min_bpm * frames_per_second).ceil() as usize + 1;
    if 2 * longest + 2 >= count {
        return None;
    }
    let correlation = |lag: usize| -> f64 {
        let sum: f64 = centered[..count - lag]
            .iter()
            .zip(&centered[lag..])
            .map(|(a, b)| a * b)
            .sum();
        sum / (count - lag) as f64
    };
    let scores: Vec<f64> = (shortest.saturating_sub(1)..=longest + 1)
        .map(correlation)
        .collect();
    let offset = shortest.saturating_sub(1);
    let best = (1..scores.len() - 1)
        .filter(|&index| {
            let lag = (index + offset) as f64;
            let bpm = 60.0 * frames_per_second / lag;
            bpm >= min_bpm - 0.5 && bpm <= max_bpm + 0.5
        })
        .max_by(|&a, &b| scores[a].total_cmp(&scores[b]))?;
    let mut best = best;
    loop {
        let half = ((best + offset) as f64 / 2.0).round() as usize;
        let Some(index) = half.checked_sub(offset).filter(|&index| index >= 1) else {
            break;
        };
        let candidate = (index.saturating_sub(1).max(1)..=(index + 1).min(scores.len() - 2))
            .max_by(|&a, &b| scores[a].total_cmp(&scores[b]));
        match candidate {
            Some(candidate)
                if candidate < best
                    && scores[candidate] >= 0.8 * scores[best]
                    && 60.0 * frames_per_second / (candidate + offset) as f64 <= max_bpm + 0.5 =>
            {
                best = candidate;
            }
            _ => break,
        }
    }
    let (a, b, c) = (scores[best - 1], scores[best], scores[best + 1]);
    let denominator = a - 2.0 * b + c;
    let delta = if denominator.abs() > 1e-15 {
        (0.5 * (a - c) / denominator).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let mut lag = (best + offset) as f64 + delta;
    let multiple = ((count * 3 / 4) as f64 / lag).floor() as usize;
    if multiple >= 2 {
        let center = lag * multiple as f64;
        let radius = multiple + 1;
        let low = (center.round() as usize).saturating_sub(radius).max(1);
        let high = (center.round() as usize + radius).min(count - 2);
        if let Some(peak) = (low..=high).max_by(|&a, &b| correlation(a).total_cmp(&correlation(b)))
        {
            let (a, b, c) = (
                correlation(peak - 1),
                correlation(peak),
                correlation(peak + 1),
            );
            let denominator = a - 2.0 * b + c;
            let delta = if denominator.abs() > 1e-15 {
                (0.5 * (a - c) / denominator).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            lag = (peak as f64 + delta) / multiple as f64;
        }
    }
    let bpm = 60.0 * frames_per_second / lag;
    let confidence = (b / energy).clamp(0.0, 1.0);
    (confidence >= 0.1).then_some((bpm, confidence))
}

fn audio_bpm(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let min_bpm = args.f64("min_bpm")?;
    let max_bpm = args.f64("max_bpm")?;
    if min_bpm >= max_bpm {
        return Err(invalid("`min_bpm` must be below `max_bpm`"));
    }
    let mut source = Source::open(&input)?;
    let hop = (source.rate / 200).max(1) as usize;
    let frames_per_second = f64::from(source.rate) / hop as f64;
    let onsets = onset_envelope(&mut source, hop)?;
    let duration = onsets.len() as f64 / frames_per_second;
    let (bpm, confidence) = tempo(&onsets, frames_per_second, min_bpm, max_bpm).ok_or_else(|| {
        anyhow::anyhow!(
            "no steady beat found in {duration:.1} s of audio; it may be too short, silent or free-tempo"
        )
    })?;
    let text = format!(
        "bpm: {:.1}\nconfidence: {:.2}\nbeat_interval: {:.3} s\nduration: {duration:.3}",
        bpm,
        confidence,
        60.0 / bpm
    );
    Ok(Output::with(
        text,
        json!({
            "bpm": round(bpm, 1),
            "confidence": round(confidence, 2),
            "beat_interval": seconds(60.0 / bpm),
            "duration": seconds(duration),
        }),
    ))
}
