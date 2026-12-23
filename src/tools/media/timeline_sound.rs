use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};

use super::common::invalid;
use super::decode::Source;
use super::dsp::{Chain, Channels, Resample, Stage};
use super::encode::{Container, Depth, Spec, Writer};
use super::lossy::Codec;
use super::mp4::{self, OutTrack, Sample};
use super::soundtrack::{Temp, aac_track};
use super::speed_audio::{self, Stretched};
use super::timeline::{RATE, Sound, Timeline, VolumePoint, aligned};
use super::video::{SoundEntry, sound_trak};
use crate::spec::Args;

const BLOCK: u64 = 4_800;
const ROUNDING: f64 = 1e-6;
pub(super) const MILLISECONDS: u32 = 1_000;
const PCM_BYTES: u32 = 3;
const PCM_FULL: f64 = 8_388_608.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Format {
    pub(super) rate: u32,
    pub(super) channels: usize,
}

pub(super) const PREVIEW: Format = Format {
    rate: RATE,
    channels: 2,
};

impl Format {
    pub(super) fn from_args(args: &Args) -> Result<Self> {
        Ok(Self {
            rate: args.str("sample_rate")?.parse()?,
            channels: if args.str("channels")? == "mono" {
                1
            } else {
                2
            },
        })
    }
}

pub(super) fn decoder(
    path: &Path,
    format: Format,
    tail: Vec<Box<dyn Stage>>,
) -> Result<(Source, Chain)> {
    let source = Source::open(path)
        .with_context(|| format!("cannot read the sound in {}", path.display()))?;
    let mut stages: Vec<Box<dyn Stage>> = vec![Box::new(Channels::full_level(
        source.channels.max(1),
        format.channels,
        source.surround,
    ))];
    if source.rate != format.rate {
        stages.push(Box::new(Resample::aligned(
            format.channels,
            source.rate,
            format.rate,
        )?));
    }
    stages.extend(tail);
    Ok((source, Chain::new(stages)))
}

enum Voice {
    Decoded(Box<Decoded>),
    Stretched { audio: Arc<Stretched>, at: u64 },
    Looped(Looped),
}

struct Looped {
    audio: Arc<Stretched>,
    pass: f64,
    at: u64,
}

impl Looped {
    fn open(path: &Path, sound: &Sound, into: u64, format: Format) -> Result<Self> {
        let audio = speed_audio::stretched(path, sound.speed, format)?;
        let rate = f64::from(format.rate);
        let from = if audio.seconds > 0.0 {
            (sound.from / sound.speed) % audio.seconds
        } else {
            0.0
        };
        Ok(Self {
            pass: audio.seconds * rate,
            at: sample_at(from, rate) + into,
            audio,
        })
    }

    fn take(&mut self, frames: usize, width: usize, out: &mut Vec<f32>) -> Result<()> {
        out.clear();
        if self.audio.frames() == 0 || self.pass < 1.0 {
            out.resize(frames * width, 0.0);
            return Ok(());
        }
        let starts = |pass: f64| (pass * self.pass).round() as u64;
        let mut part = Vec::new();
        let mut left = frames as u64;
        while left > 0 {
            let mut pass = (self.at as f64 / self.pass).floor();
            if starts(pass + 1.0) <= self.at {
                pass += 1.0;
            } else if starts(pass) > self.at {
                pass -= 1.0;
            }
            let within = (self.at - starts(pass)).min(self.audio.frames() - 1);
            let kept = (self.audio.frames() - within).min(left);
            let count = kept.min(starts(pass + 1.0) - self.at);
            self.audio.read(within, count as usize, &mut part)?;
            out.extend_from_slice(&part);
            self.at += count;
            left -= count;
        }
        Ok(())
    }
}

impl Voice {
    fn open(path: &Path, sound: &Sound, into: u64, format: Format) -> Result<Self> {
        if sound.looped {
            return Ok(Self::Looped(Looped::open(path, sound, into, format)?));
        }
        let speed = sound.speed;
        let skip_seconds = sound.from + into as f64 / f64::from(format.rate) * speed;
        if speed == 1.0 {
            return Ok(Self::Decoded(Box::new(Decoded::open(
                path,
                skip_seconds,
                format,
            )?)));
        }
        Ok(Self::Stretched {
            audio: speed_audio::stretched(path, speed, format)?,
            at: (skip_seconds / speed * f64::from(format.rate))
                .round()
                .max(0.0) as u64,
        })
    }

    fn take(&mut self, frames: usize, width: usize, out: &mut Vec<f32>) -> Result<()> {
        match self {
            Self::Looped(looped) => looped.take(frames, width, out),
            Self::Decoded(decoded) => decoded.take(frames, out),
            Self::Stretched { audio, at } => {
                audio.read(*at, frames, out)?;
                *at += frames as u64;
                Ok(())
            }
        }
    }
}

struct Decoded {
    width: usize,
    source: Source,
    chain: Chain,
    pending: Vec<f32>,
    read: usize,
    done: bool,
}

impl Decoded {
    fn open(path: &Path, skip_seconds: f64, format: Format) -> Result<Self> {
        let (mut source, mut chain) = decoder(path, format, Vec::new())?;
        let channels = source.channels.max(1);
        let mut skip = (skip_seconds * f64::from(source.rate)).round() as usize * channels;
        let mut pending = Vec::new();
        let mut done = false;
        while skip > 0 {
            let Some(block) = source.next_block()? else {
                done = true;
                break;
            };
            if block.len() <= skip {
                skip -= block.len();
                continue;
            }
            let rest = block[skip..].to_vec();
            skip = 0;
            pending.extend_from_slice(chain.push(&rest)?);
        }
        Ok(Self {
            width: format.channels,
            source,
            chain,
            pending,
            read: 0,
            done,
        })
    }

    fn take(&mut self, frames: usize, out: &mut Vec<f32>) -> Result<()> {
        out.clear();
        let wanted = frames * self.width;
        while self.pending.len() - self.read < wanted && !self.done {
            self.pending.drain(..self.read);
            self.read = 0;
            if let Some(block) = self.source.next_block()? {
                let block = block.to_vec();
                let processed = self.chain.push(&block)?.to_vec();
                self.pending.extend_from_slice(&processed);
            } else {
                let rest = self.chain.finish()?.to_vec();
                self.pending.extend_from_slice(&rest);
                self.done = true;
            }
        }
        let available = (self.pending.len() - self.read).min(wanted);
        out.extend_from_slice(&self.pending[self.read..self.read + available]);
        self.read += available;
        out.resize(wanted, 0.0);
        Ok(())
    }
}

fn sample_at(seconds: f64, rate: f64) -> u64 {
    seconds.mul_add(rate, ROUNDING).round().max(0.0) as u64
}

fn level_at(points: &[VolumePoint], local: f64) -> f64 {
    let next = points.partition_point(|point| point.time <= local);
    match (
        next.checked_sub(1).map(|index| points[index]),
        points.get(next),
    ) {
        (Some(before), Some(after)) => {
            let share = (local - before.time) / (after.time - before.time);
            (after.level - before.level).mul_add(share, before.level)
        }
        (Some(only), None) => only.level,
        (None, Some(only)) => only.level,
        (None, None) => 1.0,
    }
}

pub(super) fn envelope(sound: &Sound, local: f64, span: Option<f64>) -> f32 {
    let mut gain = sound.gain * level_at(&sound.volume, local) as f32;
    if sound.fade_in > 0.0 && local < sound.fade_in {
        gain *= (local / sound.fade_in).clamp(0.0, 1.0) as f32;
    }
    if let Some(span) = span
        && sound.fade_out > 0.0
        && local > span - sound.fade_out
    {
        gain *= ((span - local) / sound.fade_out).clamp(0.0, 1.0) as f32;
    }
    gain
}

pub(super) fn mix_blocks(
    timeline: &Timeline,
    (first, last): (u64, u64),
    format: Format,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<u64> {
    let (num, den) = timeline.rate;
    let rate = f64::from(format.rate);
    let width = format.channels;
    let at = |frame: u64| (frame as f64 * f64::from(den) / f64::from(num) * rate).round() as u64;
    let (begin, finish) = (at(first), at(last));
    let mut sounds: Vec<(Sound, u64, Option<u64>)> = Vec::new();
    for sound in &timeline.sounds {
        let Some(sound) = aligned(sound, &timeline.sources[sound.source].path) else {
            continue;
        };
        let start = sample_at(sound.start, rate);
        let stop = sound
            .duration
            .map(|duration| sample_at(sound.start + duration, rate));
        sounds.push((sound, start, stop));
    }
    let mut voices: Vec<Option<Voice>> = (0..sounds.len()).map(|_| None).collect();
    let mut mixed = Vec::new();
    let mut part = Vec::new();
    let mut position = begin;
    while position < finish {
        let length = (finish - position).min(BLOCK);
        mixed.clear();
        mixed.resize(length as usize * width, 0.0f32);
        for (index, (sound, start, stop)) in sounds.iter().enumerate() {
            let span = stop.map(|stop| (stop - start) as f64 / rate);
            let stop = stop.unwrap_or(u64::MAX);
            let (from, to) = (position.max(*start), (position + length).min(stop));
            if from >= to {
                if position >= stop {
                    voices[index] = None;
                }
                continue;
            }
            if voices[index].is_none() {
                voices[index] = Some(Voice::open(
                    &timeline.sources[sound.source].path,
                    sound,
                    from - start,
                    format,
                )?);
            }
            let Some(voice) = voices[index].as_mut() else {
                continue;
            };
            voice.take((to - from) as usize, width, &mut part)?;
            for (offset, frame) in part.chunks_exact(width).enumerate() {
                let local = (from - start + offset as u64) as f64 / rate;
                let gain = envelope(sound, local, span);
                let slot = ((from - position) as usize + offset) * width;
                for (mixed, sample) in mixed[slot..].iter_mut().zip(frame) {
                    *mixed += sample * gain;
                }
            }
        }
        sink(&mixed)?;
        position += length;
    }
    Ok(finish - begin)
}

pub(super) enum Track {
    Aac {
        data: Temp,
        format: Format,
        frames: u64,
    },
    Pcm {
        data: Temp,
        format: Format,
        frames: u64,
    },
}

impl Track {
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::Aac { data, .. } | Self::Pcm { data, .. } => &data.0,
        }
    }

    pub(super) fn out(&self, id: u32, timescale: u32) -> Result<OutTrack> {
        match self {
            Self::Aac { data, .. } => aac_track(&data.0, 0, id, timescale),
            Self::Pcm { format, frames, .. } => pcm_track(id, *format, *frames, timescale),
        }
    }

    pub(super) fn timescale(&self) -> u32 {
        let (Self::Aac { format, frames, .. } | Self::Pcm { format, frames, .. }) = self;
        if u32::try_from(*frames).is_ok() {
            format.rate
        } else {
            MILLISECONDS
        }
    }

    pub(super) fn codec(&self) -> &'static str {
        match self {
            Self::Aac { .. } => "aac",
            Self::Pcm { .. } => "pcm",
        }
    }
}

fn pcm_track(id: u32, format: Format, frames: u64, timescale: u32) -> Result<OutTrack> {
    if u32::try_from(frames).is_err() {
        return Err(invalid(
            "the timeline is too long for PCM sound in a movie; use `audio_codec` aac",
        ));
    }
    let frame = PCM_BYTES * format.channels as u32;
    let chunk = u64::from(format.rate / 2);
    let mut samples = Vec::new();
    let mut done = 0;
    while done < frames {
        let count = chunk.min(frames - done);
        samples.push(Sample {
            offset: mp4::from_source(0, done * u64::from(frame)),
            size: count as u32 * frame,
            duration: count as u32,
            cts: 0,
            sync: true,
        });
        done += count;
    }
    Ok(OutTrack {
        node: sound_trak(
            id,
            format.rate,
            frames,
            timescale,
            &SoundEntry::Lpcm24 {
                channels: format.channels as u32,
            },
        ),
        samples,
        timescale: format.rate,
        pcm_frame: Some(frame),
        edits: vec![(mp4::scale(frames, format.rate, timescale), 0)],
        ctts_signed: false,
    })
}

fn pcm_bytes(samples: &[f32], out: &mut Vec<u8>) {
    out.clear();
    for &sample in samples {
        let value = (f64::from(sample) * PCM_FULL)
            .round()
            .clamp(-PCM_FULL, PCM_FULL - 1.0) as i32;
        out.extend_from_slice(&value.to_le_bytes()[..PCM_BYTES as usize]);
    }
}

pub(super) fn soundtrack(
    args: &Args,
    timeline: &Timeline,
    range: (u64, u64),
    near: &Path,
) -> Result<Option<Track>> {
    if timeline.sounds.is_empty() {
        return Ok(None);
    }
    let format = Format::from_args(args)?;
    let temp = Temp::near(near);
    if args.str("audio_codec")? == "aac" {
        let spec = Spec {
            container: Container::Lossy(Codec::M4a),
            depth: Depth::I16,
            kbps: Some(args.uint("bitrate")?),
        };
        let mut writer = Writer::create(&temp.0, spec, format.rate, format.channels)?;
        let frames = mix_blocks(timeline, range, format, &mut |block| writer.write(block))?;
        writer.finish()?;
        return Ok(Some(Track::Aac {
            data: temp,
            format,
            frames,
        }));
    }
    let mut file = BufWriter::new(
        File::create(&temp.0).with_context(|| format!("failed to create {}", temp.0.display()))?,
    );
    let mut bytes = Vec::new();
    let frames = mix_blocks(timeline, range, format, &mut |block| {
        pcm_bytes(block, &mut bytes);
        file.write_all(&bytes).context("failed to write the sound")
    })?;
    file.flush().context("failed to write the sound")?;
    Ok(Some(Track::Pcm {
        data: temp,
        format,
        frames,
    }))
}

pub(super) fn write_audio(
    args: &Args,
    timeline: &Timeline,
    range: (u64, u64),
    path: &Path,
    ext: &str,
) -> Result<(Format, u64)> {
    let format = Format::from_args(args)?;
    let spec = match ext {
        "m4a" => Spec {
            container: Container::Lossy(Codec::M4a),
            depth: Depth::I16,
            kbps: Some(args.uint("bitrate")?),
        },
        "aiff" | "aif" => Spec {
            container: Container::Aiff,
            depth: Depth::I24,
            kbps: None,
        },
        _ => Spec {
            container: Container::Wav,
            depth: Depth::I24,
            kbps: None,
        },
    };
    let mut writer = Writer::create(path, spec, format.rate, format.channels)?;
    let samples = mix_blocks(timeline, range, format, &mut |block| writer.write(block))?;
    writer.finish()?;
    Ok((format, samples))
}
