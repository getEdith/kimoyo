use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::common::{
    BITRATE, BITS, FORMAT, INPUT, OUTPUT, SECONDS_MAX, audio_target, empty_check, frames_at,
    invalid, same_file, seconds, written,
};
use super::decode::Source;
use super::detect::{MIN_SILENCE, THRESHOLD, Windows, rms};
use super::dsp::{Chain, Channels, Mapping, Resample, Stage, db_to_gain};
use super::encode::{Spec, Writer};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, files, float, int, list, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-split",
            Category::Media,
            "Split audio into parts of a fixed length, or at every pause",
            params![
                INPUT,
                choice("mode", "time cuts every `segment` seconds; silence cuts at each pause and drops it", &["time", "silence"]).default("time"),
                float("segment", "Length of each part in seconds (time mode)", 0.1, SECONDS_MAX).default("60"),
                THRESHOLD,
                MIN_SILENCE,
                FORMAT,
                BITS,
                BITRATE,
                out("Folder for the parts (default: a new folder beside the input)"),
            ],
            audio_split,
        )
        .writes()
        .examples(examples![
            example("Cut into one-second parts", r##"{"input":"{wav}","segment":1,"output":"{out}/parts"}"##).expect("Wrote 3 files"),
            example("Split at every pause", r##"{"input":"{wav}","mode":"silence","output":"{out}/phrases"}"##).expect("Wrote 2 files"),
            example("Split into FLAC parts", r##"{"input":"{wav2}","segment":0.25,"format":"flac","output":"{out}/flac-parts"}"##).expect("parts: 4"),
        ])
        .aliases(aliases![
            alias("audio-splitter", "Cut a long recording into parts"),
            alias("split-audio-by-silence", "Split audio at each pause").preset(&[("mode", "silence")]),
        ]),
        Tool::new(
            "audio-loop",
            Category::Media,
            "Repeat audio a number of times or until it fills a length, with optional gaps",
            params![
                INPUT,
                int("times", "How many times to play it in total", 2, 1_000).optional(),
                float("duration", "Fill this many seconds instead, cutting the last repeat", 0.01, SECONDS_MAX).optional(),
                float("gap", "Silence between repeats in seconds", 0.0, 60.0).default("0"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_loop,
        )
        .writes()
        .examples(examples![
            example("Play a clip three times", r##"{"input":"{wav2}","times":3,"output":"{out}/looped.wav"}"##).expect("duration: 3.0"),
            example("Fill ten seconds with half-second gaps", r##"{"input":"{wav2}","duration":10,"gap":0.5,"output":"{out}/bed.wav"}"##).expect("frames: 441000"),
        ])
        .aliases(aliases![
            alias("loop-audio", "Repeat a sound"),
            alias("audio-repeat", "Play audio several times in a row"),
        ]),
        Tool::new(
            "audio-mix",
            Category::Media,
            "Mix several audio files on top of each other, with a gain and start time for each",
            params![
                files("input", "Audio files to mix").len(2, 16).pos().streamed(),
                list("gains", "Gain in dB for each input, in order, like 0,-12").len(1, 16).item_len(12).optional(),
                list("offsets", "Start time in seconds for each input, in order, like 0,2.5").len(1, 16).item_len(16).optional(),
                choice("length", "End with the longest input, the shortest, or the first", &["longest", "shortest", "first"]).default("longest"),
                int("rate", "Output sample rate in Hz; defaults to the highest input rate", 8_000, 192_000).optional(),
                choice("channels", "Channel layout of the output; keep uses the most channels of any input", &["keep", "mono", "stereo"]).default("keep"),
                FORMAT,
                BITS,
                BITRATE,
                OUTPUT,
            ],
            audio_mix,
        )
        .writes()
        .examples(examples![
            example("Lay a voice over a quieter tone", r##"{"input":["{wav}","{wav2}"],"gains":["-6","0"],"output":"{out}/mix.wav"}"##).expect("channels: 2"),
            example("Start the second file after one second", r##"{"input":["{wav}","{wav2}"],"offsets":["0","1"],"output":"{out}/later.wav"}"##).expect("duration: 2.6"),
            example("Stop when the shortest input ends", r##"{"input":["{wav}","{wav2}"],"length":"shortest","channels":"mono","output":"{out}/short.flac"}"##).expect("duration: 1.0"),
        ])
        .aliases(aliases![
            alias("audio-overlay", "Overlay one recording on another"),
            alias("mix-audio", "Mix audio files together"),
            alias("add-background-music", "Mix a voice recording with background music"),
        ]),
    ]
}

pub(super) fn part_folder(args: &Args, input: &Path) -> PathBuf {
    if let Some(folder) = args.opt_path("output") {
        return folder;
    }
    let stem = input.file_stem().map_or_else(
        || "audio".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let parent = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let first = parent.join(format!("{stem}-parts"));
    if !first.exists() {
        return first;
    }
    (2..10_000)
        .map(|index| parent.join(format!("{stem}-parts-{index}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

struct Parts {
    folder: PathBuf,
    stem: String,
    spec: Spec,
    rate: u32,
    channels: usize,
    current: Option<Writer>,
    done: Vec<PathBuf>,
    starts: Vec<u64>,
    lengths: Vec<u64>,
}

impl Parts {
    fn open(&mut self, at: u64) -> Result<&mut Writer> {
        if self.current.is_none() {
            let index = self.done.len() + 1;
            let path = self
                .folder
                .join(format!("{}-{index:03}.{}", self.stem, self.spec.ext()));
            self.current = Some(Writer::create(&path, self.spec, self.rate, self.channels)?);
            self.starts.push(at);
        }
        self.current
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("internal error: no open part"))
    }

    fn close(&mut self) -> Result<()> {
        if let Some(writer) = self.current.take() {
            let summary = writer.finish()?;
            self.lengths.push(summary.frames);
            self.done.push(summary.path);
        }
        Ok(())
    }
}

fn audio_split(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mode = args.str("mode")?.to_owned();
    if args.opt_path("output").is_some_and(|path| path.is_file()) {
        return Err(invalid("`output` must be a folder for the parts"));
    }
    let mut source = Source::open(&input)?;
    let spec = Spec::from_args(args, source.bits, source.float)?;
    let folder = part_folder(args, &input);
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    let stem = input.file_stem().map_or_else(
        || "audio".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let channels = source.channels;
    let rate = source.rate;
    let mut parts = Parts {
        folder,
        stem,
        spec,
        rate,
        channels,
        current: None,
        done: Vec::new(),
        starts: Vec::new(),
        lengths: Vec::new(),
    };
    let mut position = 0u64;
    if mode == "time" {
        let segment = frames_at(args.f64("segment")?, rate).max(1);
        while let Some(block) = source.next_block()? {
            let mut rest = block;
            while !rest.is_empty() {
                let used = position % segment;
                let room = (segment - used) as usize;
                let take = room.min(rest.len() / channels);
                if take == 0 {
                    break;
                }
                parts.open(position)?.write(&rest[..take * channels])?;
                rest = &rest[take * channels..];
                position += take as u64;
                if position.is_multiple_of(segment) {
                    parts.close()?;
                }
            }
        }
    } else {
        let threshold = db_to_gain(args.f64("threshold_db")?);
        let min_frames = frames_at(args.f64("min_silence")?, rate);
        let mut windows = Windows::new(channels, (rate / 100) as usize);
        let mut run: Vec<f32> = Vec::new();
        let mut run_frames = 0u64;
        let mut failure: Option<anyhow::Error> = None;
        let mut step = |window: &[f32], parts: &mut Parts| -> Result<()> {
            let frames = (window.len() / channels) as u64;
            if rms(window) < threshold {
                if parts.current.is_some() {
                    run_frames += frames;
                    if run_frames >= min_frames {
                        run.clear();
                        parts.close()?;
                    } else {
                        run.extend_from_slice(window);
                    }
                }
            } else {
                if !run.is_empty() {
                    parts.open(position)?.write(&run)?;
                    run.clear();
                }
                run_frames = 0;
                parts.open(position)?.write(window)?;
            }
            position += frames;
            Ok(())
        };
        while let Some(block) = source.next_block()? {
            windows.push(block, |window| {
                if failure.is_none() {
                    if let Err(error) = step(window, &mut parts) {
                        failure = Some(error);
                    }
                }
            });
            if let Some(error) = failure.take() {
                return Err(error);
            }
        }
        windows.finish(|window| {
            if let Err(error) = step(window, &mut parts) {
                failure = Some(error);
            }
        });
        if let Some(error) = failure {
            return Err(error);
        }
        if !run.is_empty() {
            if let Some(writer) = parts.current.as_mut() {
                writer.write(&run)?;
            }
        }
    }
    parts.close()?;
    if parts.done.is_empty() {
        return Err(if mode == "time" {
            super::common::unsupported("the audio is empty")
        } else {
            anyhow::anyhow!("the audio is silent throughout, so there is nothing to split")
        });
    }
    let rate_f = f64::from(rate);
    let list: Vec<Value> = parts
        .starts
        .iter()
        .zip(&parts.lengths)
        .map(|(&start, &length)| {
            json!({
                "start": seconds(start as f64 / rate_f),
                "duration": seconds(length as f64 / rate_f),
            })
        })
        .collect();
    Ok(Output::written(
        &parts.done,
        json!({
            "parts": parts.done.len(),
            "mode": mode,
            "format": spec.label(),
            "sections": list,
        }),
    ))
}

fn audio_loop(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let times = args.opt_int("times");
    let duration = args.opt_f64("duration");
    if times.is_some() && duration.is_some() {
        return Err(invalid("pass either `times` or `duration`, not both"));
    }
    let gap = args.f64("gap")?;
    let mut source = Source::open(&input)?;
    let spec = Spec::from_args(args, source.bits, source.float)?;
    let path = audio_target(args, Some(&input), "audio", "loop", spec)?;
    let channels = source.channels;
    let rate = source.rate;
    let limit = duration.map(|seconds| frames_at(seconds, rate));
    let rounds = match (times, limit) {
        (Some(times), _) => times as u64,
        (None, Some(_)) => u64::MAX,
        (None, None) => 2,
    };
    let gap_frames = frames_at(gap, rate);
    let mut writer = Writer::create(&path, spec, rate, channels)?;
    let mut round = 0u64;
    let room = |writer: &Writer| limit.map_or(u64::MAX, |limit| limit - writer.frames.min(limit));
    while round < rounds && room(&writer) > 0 {
        if round > 0 {
            source = Source::open(&input)?;
            let silence = gap_frames.min(room(&writer)) as usize * channels;
            writer.write(&vec![0.0; silence])?;
        }
        let before = writer.frames;
        while let Some(block) = source.next_block()? {
            let left = room(&writer);
            if left == 0 {
                break;
            }
            let take = (block.len() / channels).min(left.min(usize::MAX as u64) as usize);
            writer.write(&block[..take * channels])?;
        }
        if writer.frames == before {
            break;
        }
        round += 1;
    }
    let summary = writer.finish()?;
    empty_check(&summary)?;
    Ok(written(
        &summary,
        json!({ "repeats": round, "gap": seconds(gap) }),
    ))
}

struct Track {
    source: Source,
    chain: Chain,
    queue: VecDeque<f32>,
    delay: u64,
    done: bool,
    gain: f32,
}

impl Track {
    fn fill(&mut self, frames: usize, channels: usize) -> Result<()> {
        while !self.done && self.queue.len() < frames * channels {
            if let Some(block) = self.source.next_block()? {
                let processed = self.chain.push(block)?;
                self.queue.extend(processed.iter().copied());
            } else {
                let tail = self.chain.finish()?;
                self.queue.extend(tail.iter().copied());
                self.done = true;
            }
        }
        Ok(())
    }

    fn available(&self, step: usize, channels: usize) -> usize {
        if self.done {
            let delay = self.delay.min(step as u64) as usize;
            step.min(delay + self.queue.len() / channels)
        } else {
            step
        }
    }
}

fn numbers(args: &Args, key: &str, count: usize, low: f64, high: f64) -> Result<Vec<f64>> {
    let raw: Vec<String> = args
        .strings(key)
        .iter()
        .flat_map(|item| item.split(','))
        .map(str::to_owned)
        .collect();
    if raw.is_empty() {
        return Ok(vec![0.0; count]);
    }
    if raw.len() != count {
        return Err(invalid(format!(
            "`{key}` needs one value per input ({count}), got {}",
            raw.len()
        )));
    }
    raw.iter()
        .map(|item| {
            item.trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && *value >= low && *value <= high)
                .ok_or_else(|| {
                    invalid(format!(
                        "`{key}`: {item} is not a number from {low} to {high}"
                    ))
                })
        })
        .collect()
}

fn audio_mix(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let gains = numbers(args, "gains", inputs.len(), -60.0, 24.0)?;
    let offsets = numbers(args, "offsets", inputs.len(), 0.0, SECONDS_MAX)?;
    let length = args.str("length")?.to_owned();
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
    let channels = match args.str("channels")? {
        "mono" => 1,
        "stereo" => 2,
        _ => most,
    };
    let bits = sources.iter().filter_map(|source| source.bits).max();
    let float = sources.iter().any(|source| source.float);
    let spec = Spec::from_args(args, bits, float)?;
    let first = inputs
        .first()
        .ok_or_else(|| invalid("give at least two inputs"))?;
    let path = audio_target(args, Some(first), "mix", "mix", spec)?;
    if inputs.iter().any(|input| same_file(input, &path)) {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let mut tracks = Vec::with_capacity(sources.len());
    for ((source, gain), offset) in sources.into_iter().zip(&gains).zip(&offsets) {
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
        tracks.push(Track {
            source,
            chain: Chain::new(stages),
            queue: VecDeque::new(),
            delay: frames_at(*offset, rate),
            done: false,
            gain: db_to_gain(*gain) as f32,
        });
    }
    let mut writer = Writer::create(&path, spec, rate, channels)?;
    let block = 4_096usize;
    let mut mixed = vec![0f32; block * channels];
    loop {
        for track in &mut tracks {
            let want = block.saturating_sub(track.delay.min(block as u64) as usize);
            track.fill(want, channels)?;
        }
        let available: Vec<usize> = tracks
            .iter()
            .map(|track| track.available(block, channels))
            .collect();
        let step = match length.as_str() {
            "shortest" => available.iter().copied().min().unwrap_or(0),
            "first" => available.first().copied().unwrap_or(0),
            _ => available.iter().copied().max().unwrap_or(0),
        };
        if step == 0 {
            break;
        }
        let out = &mut mixed[..step * channels];
        out.fill(0.0);
        for track in &mut tracks {
            let wait = track.delay.min(step as u64) as usize;
            track.delay -= wait as u64;
            let take = (step - wait).min(track.queue.len() / channels) * channels;
            for (slot, sample) in out[wait * channels..wait * channels + take]
                .iter_mut()
                .zip(track.queue.drain(..take))
            {
                *slot += sample * track.gain;
            }
        }
        writer.write(out)?;
    }
    let summary = writer.finish()?;
    empty_check(&summary)?;
    Ok(written(
        &summary,
        json!({ "input_count": inputs.len(), "length": length }),
    ))
}
