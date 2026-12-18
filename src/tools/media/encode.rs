use std::fs::{self, File};
use std::io::{BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use flacenc::bitsink::ByteSink;
use flacenc::component::{BitRepr as _, Frame, Stream};
use flacenc::config::Encoder;
use flacenc::error::{Verified, Verify as _};
use flacenc::source::{Context as FlacContext, Fill as _, FrameBuf};
use serde_json::{Value, json};

use super::dsp::{Resample, Stage as _};
use super::lossy::{Codec, LossySink};
use crate::spec::{Args, Invalid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Wav,
    Flac,
    Aiff,
    Alac,
    Lossy(Codec),
}

impl Container {
    fn from_ext(ext: &str) -> Option<Self> {
        match ext {
            "wav" => Some(Self::Wav),
            "flac" => Some(Self::Flac),
            "aiff" | "aif" => Some(Self::Aiff),
            "mp3" => Some(Self::Lossy(Codec::Mp3)),
            "m4a" => Some(Self::Lossy(Codec::M4a)),
            "aac" => Some(Self::Lossy(Codec::Adts)),
            "opus" => Some(Self::Lossy(Codec::Opus)),
            "ogg" | "oga" => Some(Self::Lossy(Codec::Vorbis)),
            _ => None,
        }
    }

    fn from_format(name: &str) -> Option<Self> {
        match name {
            "aac" | "m4a" => Some(Self::Lossy(Codec::M4a)),
            "alac" => Some(Self::Alac),
            "vorbis" => Some(Self::Lossy(Codec::Vorbis)),
            other => Self::from_ext(other),
        }
    }

    fn resolve(format: &str, ext: &str) -> Option<Self> {
        let chosen = Self::from_format(format)?;
        let Some(by_ext) = Self::from_ext(ext) else {
            return Some(chosen);
        };
        match (format, chosen, by_ext) {
            (_, chosen, by_ext) if chosen == by_ext => Some(chosen),
            ("aac", _, Self::Lossy(Codec::Adts)) => Some(by_ext),
            (_, Self::Alac, Self::Lossy(Codec::M4a))
            | (_, Self::Lossy(Codec::Opus), Self::Lossy(Codec::Vorbis)) => Some(chosen),
            _ => None,
        }
    }

    pub const fn lossy(self) -> Option<Codec> {
        match self {
            Self::Lossy(codec) => Some(codec),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    I16,
    I24,
    F32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    pub container: Container,
    pub depth: Depth,
    pub kbps: Option<u32>,
}

impl Spec {
    pub const fn ext(self) -> &'static str {
        match self.container {
            Container::Wav => "wav",
            Container::Flac => "flac",
            Container::Aiff => "aiff",
            Container::Alac | Container::Lossy(Codec::M4a) => "m4a",
            Container::Lossy(Codec::Mp3) => "mp3",
            Container::Lossy(Codec::Adts) => "aac",
            Container::Lossy(Codec::Opus) => "opus",
            Container::Lossy(Codec::Vorbis) => "ogg",
        }
    }

    pub fn label(self) -> String {
        if let Container::Lossy(codec) = self.container {
            return match self.kbps {
                Some(kbps) => format!("{} {kbps} kbps", codec.name()),
                None => codec.name().to_owned(),
            };
        }
        if self.container == Container::Alac {
            return "ALAC 16-bit".to_owned();
        }
        let depth = match self.depth {
            Depth::I16 => "16-bit",
            Depth::I24 => "24-bit",
            Depth::F32 => "32-bit float",
        };
        format!("{} {depth}", self.ext().to_uppercase())
    }

    pub fn from_args(args: &Args, source_bits: Option<u32>, source_float: bool) -> Result<Self> {
        let ext = args
            .opt_path("output")
            .filter(|path| !path.is_dir())
            .and_then(|path| {
                path.extension()
                    .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            });
        let container = match (args.opt_str("format"), ext.as_deref()) {
            (Some(format), Some(ext)) => Container::resolve(format, ext).ok_or_else(|| {
                anyhow::Error::new(Invalid(
                    "`format` contradicts the output file extension".to_owned(),
                ))
            })?,
            (Some(format), None) => Container::from_format(format).unwrap_or(Container::Wav),
            (None, Some(ext)) => Container::from_ext(ext).unwrap_or(Container::Wav),
            (None, None) => Container::Wav,
        };
        let bits = args.opt_str("bits").filter(|bits| *bits != "auto");
        let kbps = args.opt_int("bitrate").map(|kbps| kbps as u32);
        if container.lossy().is_some() {
            if bits.is_some() {
                return Err(anyhow::Error::new(Invalid(
                    "`bits` applies to WAV, FLAC and AIFF output; use `bitrate` for lossy formats"
                        .to_owned(),
                )));
            }
            return Ok(Self {
                container,
                depth: Depth::F32,
                kbps,
            });
        }
        if kbps.is_some() {
            return Err(anyhow::Error::new(Invalid(
                "`bitrate` applies to MP3, AAC, Opus and Vorbis output".to_owned(),
            )));
        }
        let depth = match bits.unwrap_or("auto") {
            "16" => Depth::I16,
            "24" => Depth::I24,
            "32f" => Depth::F32,
            _ if source_float => Depth::F32,
            _ if source_bits.is_some_and(|bits| bits > 16) => Depth::I24,
            _ => Depth::I16,
        };
        let depth = match (container, depth, bits) {
            (Container::Flac | Container::Aiff, Depth::F32, Some("32f")) => {
                return Err(anyhow::Error::new(Invalid(
                    "FLAC and AIFF store integer samples; use `bits` 16 or 24".to_owned(),
                )));
            }
            (Container::Flac | Container::Aiff, Depth::F32, _) => Depth::I24,
            (Container::Alac, _, Some("24" | "32f")) => {
                return Err(anyhow::Error::new(Invalid(
                    "ALAC output is 16-bit; use `bits` 16 or auto".to_owned(),
                )));
            }
            (Container::Alac, _, _) => Depth::I16,
            (_, depth, _) => depth,
        };
        Ok(Self {
            container,
            depth,
            kbps: None,
        })
    }
}

const FLAC_BATCH: usize = 8;

type Encoded = (Frame, Vec<u8>);

struct FlacSink {
    file: BufWriter<File>,
    stream: Stream,
    config: Verified<Encoder>,
    context: FlacContext,
    buffers: Vec<FrameBuf>,
    numbers: Vec<usize>,
    pending: Vec<i32>,
    block: usize,
    channels: usize,
    workers: usize,
}

impl FlacSink {
    fn create(path: &Path, rate: u32, channels: usize, bits: usize) -> Result<Self> {
        let config = Encoder::default()
            .into_verified()
            .map_err(|(_, error)| anyhow!("invalid FLAC encoder settings: {error:?}"))?;
        let block = config.block_size;
        let mut stream = Stream::new(rate as usize, channels, bits)
            .map_err(|error| anyhow!("cannot encode this audio as FLAC: {error}"))?;
        stream
            .stream_info_mut()
            .set_block_sizes(block, block)
            .map_err(|error| anyhow!("invalid FLAC block size: {error}"))?;
        let workers = crate::cpu::threads();
        let mut buffers = Vec::with_capacity(workers * FLAC_BATCH);
        for _ in 0..workers * FLAC_BATCH {
            buffers.push(
                FrameBuf::with_size(channels, block)
                    .map_err(|error| anyhow!("cannot encode this audio as FLAC: {error}"))?,
            );
        }
        let mut file = BufWriter::new(
            File::create(path).with_context(|| format!("failed to create {}", path.display()))?,
        );
        file.write_all(&header(&stream)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(Self {
            file,
            stream,
            config,
            context: FlacContext::new(bits, channels),
            buffers,
            numbers: Vec::with_capacity(workers * FLAC_BATCH),
            pending: Vec::with_capacity(block * channels * workers * FLAC_BATCH),
            block,
            channels,
            workers,
        })
    }

    fn batch_len(&self) -> usize {
        self.block * self.channels * self.buffers.len()
    }

    fn push(&mut self, samples: &[i32]) -> Result<()> {
        let mut rest = samples;
        while !rest.is_empty() {
            let room = self.batch_len() - self.pending.len();
            let take = room.min(rest.len());
            self.pending.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.pending.len() == self.batch_len() {
                self.flush_batch()?;
            }
        }
        Ok(())
    }

    fn flush_batch(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let size = self.block * self.channels;
        self.numbers.clear();
        for (chunk, buffer) in self.pending.chunks(size).zip(self.buffers.iter_mut()) {
            self.context
                .fill_interleaved(chunk)
                .map_err(|error| anyhow!("FLAC encoding failed: {error}"))?;
            buffer
                .fill_interleaved(chunk)
                .map_err(|error| anyhow!("FLAC encoding failed: {error}"))?;
            let number = self
                .context
                .current_frame_number()
                .ok_or_else(|| anyhow!("FLAC encoding failed: no frame number"))?;
            self.numbers.push(number);
        }
        self.pending.clear();
        let count = self.numbers.len();
        let config = &self.config;
        let info = self.stream.stream_info();
        let jobs: Vec<(&FrameBuf, usize)> = self
            .buffers
            .iter()
            .zip(self.numbers.iter().copied())
            .take(count)
            .collect();
        let per_worker = count.div_ceil(self.workers.min(count).max(1));
        let encoded: Vec<Result<Vec<Encoded>>> = std::thread::scope(|scope| {
            let handles: Vec<_> =
                jobs.chunks(per_worker)
                    .map(|group| {
                        scope.spawn(move || {
                            group
                                .iter()
                                .map(|&(buffer, number)| {
                                    let frame = flacenc::encode_fixed_size_frame(
                                        config, buffer, number, info,
                                    )
                                    .map_err(|error| anyhow!("FLAC encoding failed: {error}"))?;
                                    let mut sink = ByteSink::new();
                                    frame.write(&mut sink).map_err(|error| {
                                        anyhow!("FLAC encoding failed: {error:?}")
                                    })?;
                                    Ok((frame, sink.as_slice().to_vec()))
                                })
                                .collect::<Result<Vec<_>>>()
                        })
                    })
                    .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err(anyhow!("FLAC encoding failed: a worker stopped")))
                })
                .collect()
        });
        for group in encoded {
            for (frame, bytes) in group? {
                self.stream.stream_info_mut().update_frame_info(&frame);
                self.file
                    .write_all(&bytes)
                    .context("failed to write FLAC data")?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        self.flush_batch()?;
        let digest = self.context.md5_digest();
        let info = self.stream.stream_info_mut();
        info.set_md5_digest(&digest);
        info.set_block_sizes(self.block, self.block)
            .map_err(|error| anyhow!("invalid FLAC block size: {error}"))?;
        let head = header(&self.stream)?;
        self.file.flush().context("failed to write FLAC data")?;
        let mut file = self
            .file
            .into_inner()
            .map_err(|error| anyhow!("failed to write FLAC data: {error}"))?;
        file.seek(SeekFrom::Start(0))
            .context("failed to update the FLAC header")?;
        file.write_all(&head)
            .context("failed to update the FLAC header")?;
        file.flush().context("failed to write FLAC data")
    }
}

fn header(stream: &Stream) -> Result<Vec<u8>> {
    let mut sink = ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|error| anyhow!("failed to build the FLAC header: {error:?}"))?;
    Ok(sink.as_slice().to_vec())
}

struct AiffSink {
    file: BufWriter<File>,
    channels: usize,
    bytes_per_sample: usize,
    rate: u32,
    frames: u64,
    data: u64,
}

fn extended(rate: u32) -> [u8; 10] {
    let mut out = [0u8; 10];
    if rate == 0 {
        return out;
    }
    let value = u64::from(rate);
    let log2 = value.ilog2();
    let exponent = 16_383 + log2 as u16;
    let mantissa = value << (63 - log2);
    out[..2].copy_from_slice(&exponent.to_be_bytes());
    out[2..].copy_from_slice(&mantissa.to_be_bytes());
    out
}

impl AiffSink {
    fn create(path: &Path, rate: u32, channels: usize, bits: usize) -> Result<Self> {
        let file =
            File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
        let mut sink = Self {
            file: BufWriter::new(file),
            channels,
            bytes_per_sample: bits / 8,
            rate,
            frames: 0,
            data: 0,
        };
        let head = sink.header()?;
        sink.file
            .write_all(&head)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(sink)
    }

    fn header(&self) -> Result<Vec<u8>> {
        let frames = u32::try_from(self.frames).context("the audio is too long for AIFF")?;
        let pad = self.data % 2;
        let form = u32::try_from(4 + 26 + 16 + self.data + pad)
            .context("the audio is too long for AIFF")?;
        let mut head = Vec::with_capacity(54);
        head.extend_from_slice(b"FORM");
        head.extend_from_slice(&form.to_be_bytes());
        head.extend_from_slice(b"AIFFCOMM");
        head.extend_from_slice(&18u32.to_be_bytes());
        head.extend_from_slice(&(self.channels as u16).to_be_bytes());
        head.extend_from_slice(&frames.to_be_bytes());
        head.extend_from_slice(&((self.bytes_per_sample * 8) as u16).to_be_bytes());
        head.extend_from_slice(&extended(self.rate));
        head.extend_from_slice(b"SSND");
        head.extend_from_slice(&((8 + self.data) as u32).to_be_bytes());
        head.extend_from_slice(&[0; 8]);
        Ok(head)
    }

    fn push(&mut self, samples: &[i32]) -> Result<()> {
        let width = self.bytes_per_sample;
        for &sample in samples {
            let bytes = sample.to_be_bytes();
            self.file
                .write_all(&bytes[4 - width..])
                .context("failed to write AIFF data")?;
        }
        self.data += (samples.len() * width) as u64;
        self.frames += (samples.len() / self.channels.max(1)) as u64;
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        if self.data % 2 == 1 {
            self.file
                .write_all(&[0])
                .context("failed to write AIFF data")?;
        }
        let head = self.header()?;
        self.file.flush().context("failed to write AIFF data")?;
        let mut file = self
            .file
            .into_inner()
            .map_err(|error| anyhow!("failed to write AIFF data: {error}"))?;
        file.seek(SeekFrom::Start(0))
            .context("failed to update the AIFF header")?;
        file.write_all(&head)
            .context("failed to update the AIFF header")?;
        file.flush().context("failed to write AIFF data")
    }
}

fn set_channel_mask(path: &Path, channels: usize) -> Result<()> {
    let Some(mask) = super::channel_order::wave_mask(channels) else {
        return Ok(());
    };
    let failed = || format!("failed to write the channel layout of {}", path.display());
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(failed)?;
    let mut header = [0u8; 40];
    if file.read_exact(&mut header).is_err()
        || &header[12..16] != b"fmt "
        || header[20..22] != [0xFE, 0xFF]
    {
        return Ok(());
    }
    file.seek(SeekFrom::Start(40)).with_context(failed)?;
    file.write_all(&mask.to_le_bytes()).with_context(failed)
}

enum Sink {
    Wav(hound::WavWriter<BufWriter<File>>),
    Flac(Box<FlacSink>),
    Aiff(AiffSink),
    Alac(Box<super::alac::AlacSink>),
    Lossy(Box<LossySink>),
}

pub struct Writer {
    sink: Option<Sink>,
    path: PathBuf,
    spec: Spec,
    pub rate: u32,
    pub channels: usize,
    pub frames: u64,
    peak: f32,
    clipped: u64,
    scratch: Vec<i32>,
    resampler: Option<Resample>,
    resampled: Vec<f32>,
    encoded_rate: u32,
    encoded_frames: u64,
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub path: PathBuf,
    pub spec: Spec,
    pub rate: u32,
    pub channels: usize,
    pub frames: u64,
    pub peak: f32,
    pub clipped: u64,
}

pub fn db(value: f64) -> f64 {
    if value <= 0.0 {
        f64::NEG_INFINITY
    } else {
        20.0 * value.log10()
    }
}

pub fn round(value: f64, places: i32) -> Value {
    if !value.is_finite() {
        return Value::Null;
    }
    let scale = 10f64.powi(places);
    json!((value * scale).round() / scale)
}

impl Summary {
    pub fn duration(&self) -> f64 {
        self.frames as f64 / f64::from(self.rate)
    }

    pub fn facts(&self) -> Value {
        let mut facts = json!({
            "duration": round(self.duration(), 3),
            "sample_rate": self.rate,
            "channels": self.channels,
            "frames": self.frames,
            "format": self.spec.label(),
            "peak_dbfs": round(db(f64::from(self.peak)), 2),
        });
        if self.clipped > 0 {
            if let Some(map) = facts.as_object_mut() {
                drop(map.insert("clipped_samples".to_owned(), json!(self.clipped)));
            }
        }
        facts
    }
}

pub fn extend(base: &mut Value, extra: Value) {
    if let (Some(target), Value::Object(source)) = (base.as_object_mut(), extra) {
        for (key, value) in source {
            drop(target.insert(key, value));
        }
    }
}

impl Writer {
    pub fn create(path: &Path, spec: Spec, rate: u32, channels: usize) -> Result<Self> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let channels_u16 = u16::try_from(channels).context("too many channels")?;
        let mut spec = spec;
        let mut encoded_rate = rate;
        let mut resampler = None;
        let sink = match spec.container {
            Container::Lossy(codec) => {
                codec.check_channels(channels)?;
                encoded_rate = codec.rate(rate);
                if encoded_rate != rate {
                    resampler = Some(Resample::new(
                        channels,
                        f64::from(encoded_rate) / f64::from(rate),
                    )?);
                }
                let kbps = spec.kbps.unwrap_or_else(|| codec.default_kbps(channels));
                spec.kbps = Some(kbps);
                Sink::Lossy(Box::new(LossySink::create(
                    path,
                    codec,
                    encoded_rate,
                    rate,
                    channels,
                    kbps,
                )?))
            }
            Container::Wav => {
                let (bits_per_sample, sample_format) = match spec.depth {
                    Depth::I16 => (16, hound::SampleFormat::Int),
                    Depth::I24 => (24, hound::SampleFormat::Int),
                    Depth::F32 => (32, hound::SampleFormat::Float),
                };
                let wav = hound::WavSpec {
                    channels: channels_u16,
                    sample_rate: rate,
                    bits_per_sample,
                    sample_format,
                };
                Sink::Wav(
                    hound::WavWriter::create(path, wav)
                        .with_context(|| format!("failed to create {}", path.display()))?,
                )
            }
            Container::Flac => {
                if channels > 8 {
                    return Err(anyhow::Error::new(Invalid(
                        "FLAC holds at most 8 channels".to_owned(),
                    )));
                }
                let bits = if spec.depth == Depth::I16 { 16 } else { 24 };
                Sink::Flac(Box::new(FlacSink::create(path, rate, channels, bits)?))
            }
            Container::Aiff => {
                let bits = if spec.depth == Depth::I16 { 16 } else { 24 };
                Sink::Aiff(AiffSink::create(path, rate, channels, bits)?)
            }
            Container::Alac => {
                if channels > 8 {
                    return Err(anyhow::Error::new(Invalid(
                        "ALAC holds at most 8 channels".to_owned(),
                    )));
                }
                Sink::Alac(Box::new(super::alac::AlacSink::create(
                    path, rate, channels,
                )?))
            }
        };
        Ok(Self {
            sink: Some(sink),
            path: path.to_path_buf(),
            spec,
            rate,
            channels,
            frames: 0,
            peak: 0.0,
            clipped: 0,
            scratch: Vec::new(),
            resampler,
            resampled: Vec::new(),
            encoded_rate,
            encoded_frames: 0,
        })
    }

    pub fn write(&mut self, samples: &[f32]) -> Result<()> {
        for &sample in samples {
            let magnitude = sample.abs();
            if magnitude > self.peak {
                self.peak = magnitude;
            }
            if magnitude > 1.0 {
                self.clipped += 1;
            }
        }
        self.frames += (samples.len() / self.channels.max(1)) as u64;
        let full = match self.spec.depth {
            Depth::I16 => 32_768.0,
            Depth::I24 => 8_388_608.0,
            Depth::F32 => 0.0,
        };
        let sink = self
            .sink
            .as_mut()
            .ok_or_else(|| anyhow!("the audio writer is closed"))?;
        if matches!(sink, Sink::Wav(_)) {
            let width = match self.spec.depth {
                Depth::I16 => 2,
                Depth::I24 => 3,
                Depth::F32 => 4,
            };
            if self.frames * self.channels as u64 * width + 44 > u64::from(u32::MAX) {
                return Err(anyhow::Error::new(Invalid(
                    "a WAV file holds at most 4 GiB of audio and this output is longer; write FLAC or ALAC instead, which have no such limit".to_owned(),
                )));
            }
        }
        if let Sink::Lossy(lossy) = sink {
            let channels = self.channels.max(1);
            if let Some(resampler) = self.resampler.as_mut() {
                self.resampled.clear();
                resampler.push(samples, &mut self.resampled)?;
                self.encoded_frames += (self.resampled.len() / channels) as u64;
                return lossy.push(&self.resampled);
            }
            self.encoded_frames += (samples.len() / channels) as u64;
            return lossy.push(samples);
        }
        if self.spec.depth == Depth::F32 {
            if let Sink::Wav(wav) = sink {
                for &sample in samples {
                    wav.write_sample(sample)
                        .context("failed to write WAV data")?;
                }
            }
            return Ok(());
        }
        self.scratch.clear();
        self.scratch.extend(
            samples
                .iter()
                .map(|&sample| (f64::from(sample) * full).round().clamp(-full, full - 1.0) as i32),
        );
        match sink {
            Sink::Wav(wav) => {
                for &sample in &self.scratch {
                    wav.write_sample(sample)
                        .context("failed to write WAV data")?;
                }
                Ok(())
            }
            Sink::Flac(flac) => flac.push(&self.scratch),
            Sink::Aiff(aiff) => aiff.push(&self.scratch),
            Sink::Alac(alac) => alac.push(&self.scratch),
            Sink::Lossy(_) => Ok(()),
        }
    }

    fn close(&mut self, sink: Option<Sink>) -> Result<(u32, u64)> {
        match sink {
            Some(Sink::Wav(wav)) => {
                wav.finalize()
                    .with_context(|| format!("failed to finish {}", self.path.display()))?;
                set_channel_mask(&self.path, self.channels)?;
            }
            Some(Sink::Flac(flac)) => flac.finish()?,
            Some(Sink::Aiff(aiff)) => aiff.finish()?,
            Some(Sink::Alac(alac)) => alac.finish()?,
            Some(Sink::Lossy(mut lossy)) => {
                if let Some(mut resampler) = self.resampler.take() {
                    self.resampled.clear();
                    resampler.finish(&mut self.resampled)?;
                    self.encoded_frames += (self.resampled.len() / self.channels.max(1)) as u64;
                    lossy.push(&self.resampled)?;
                }
                lossy.finish()?;
                return Ok((self.encoded_rate, self.encoded_frames));
            }
            None => {}
        }
        Ok((self.rate, self.frames))
    }

    pub fn finish(mut self) -> Result<Summary> {
        let sink = self.sink.take();
        let (rate, frames) = match self.close(sink) {
            Ok(done) => done,
            Err(error) => {
                drop(fs::remove_file(&self.path));
                return Err(error);
            }
        };
        Ok(Summary {
            path: self.path.clone(),
            spec: self.spec,
            rate,
            channels: self.channels,
            frames,
            peak: self.peak,
            clipped: self.clipped,
        })
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if self.sink.take().is_some() {
            drop(fs::remove_file(&self.path));
        }
    }
}
