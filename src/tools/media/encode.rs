use std::fs::{self, File};
use std::io::{BufWriter, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use flacenc::bitsink::ByteSink;
use flacenc::component::{BitRepr as _, Stream};
use flacenc::config::Encoder;
use flacenc::error::{Verified, Verify as _};
use flacenc::source::{Context as FlacContext, Fill as _, FrameBuf};
use serde_json::{Value, json};

use crate::spec::{Args, Invalid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Wav,
    Flac,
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
}

impl Spec {
    pub const fn ext(self) -> &'static str {
        match self.container {
            Container::Wav => "wav",
            Container::Flac => "flac",
        }
    }

    pub fn label(self) -> String {
        let depth = match self.depth {
            Depth::I16 => "16-bit",
            Depth::I24 => "24-bit",
            Depth::F32 => "32-bit float",
        };
        format!("{} {depth}", self.ext().to_uppercase())
    }

    pub fn from_args(args: &Args, source_bits: Option<u32>, source_float: bool) -> Result<Self> {
        let from_ext = args
            .opt_path("output")
            .filter(|path| !path.is_dir())
            .and_then(|path| {
                path.extension()
                    .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            });
        let container = match (args.opt_str("format"), from_ext.as_deref()) {
            (Some("flac"), Some("wav")) | (Some("wav"), Some("flac")) => {
                return Err(anyhow::Error::new(Invalid(
                    "`format` contradicts the output file extension".to_owned(),
                )));
            }
            (Some("flac"), _) | (None, Some("flac")) => Container::Flac,
            _ => Container::Wav,
        };
        let depth = match args.opt_str("bits").unwrap_or("auto") {
            "16" => Depth::I16,
            "24" => Depth::I24,
            "32f" => Depth::F32,
            _ if source_float => Depth::F32,
            _ if source_bits.is_some_and(|bits| bits > 16) => Depth::I24,
            _ => Depth::I16,
        };
        let depth = match (container, depth, args.opt_str("bits")) {
            (Container::Flac, Depth::F32, Some("32f")) => {
                return Err(anyhow::Error::new(Invalid(
                    "FLAC stores integer samples; use `bits` 16 or 24".to_owned(),
                )));
            }
            (Container::Flac, Depth::F32, _) => Depth::I24,
            (_, depth, _) => depth,
        };
        Ok(Self { container, depth })
    }
}

struct FlacSink {
    file: BufWriter<File>,
    stream: Stream,
    config: Verified<Encoder>,
    fill: (FrameBuf, FlacContext),
    pending: Vec<i32>,
    block: usize,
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
        let fill = (
            FrameBuf::with_size(channels, block)
                .map_err(|error| anyhow!("cannot encode this audio as FLAC: {error}"))?,
            FlacContext::new(bits, channels),
        );
        let mut file = BufWriter::new(
            File::create(path).with_context(|| format!("failed to create {}", path.display()))?,
        );
        file.write_all(&header(&stream)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(Self {
            file,
            stream,
            config,
            fill,
            pending: Vec::new(),
            block,
        })
    }

    fn push(&mut self, samples: &[i32], channels: usize) -> Result<()> {
        self.pending.extend_from_slice(samples);
        let size = self.block * channels;
        while self.pending.len() >= size {
            let rest = self.pending.split_off(size);
            let full = std::mem::replace(&mut self.pending, rest);
            self.encode(&full)?;
        }
        Ok(())
    }

    fn encode(&mut self, samples: &[i32]) -> Result<()> {
        self.fill
            .fill_interleaved(samples)
            .map_err(|error| anyhow!("FLAC encoding failed: {error}"))?;
        let number = self
            .fill
            .1
            .current_frame_number()
            .ok_or_else(|| anyhow!("FLAC encoding failed: no frame number"))?;
        let frame = flacenc::encode_fixed_size_frame(
            &self.config,
            &self.fill.0,
            number,
            self.stream.stream_info(),
        )
        .map_err(|error| anyhow!("FLAC encoding failed: {error}"))?;
        self.stream.stream_info_mut().update_frame_info(&frame);
        let mut sink = ByteSink::new();
        frame
            .write(&mut sink)
            .map_err(|error| anyhow!("FLAC encoding failed: {error:?}"))?;
        self.file
            .write_all(sink.as_slice())
            .context("failed to write FLAC data")
    }

    fn finish(mut self) -> Result<()> {
        if !self.pending.is_empty() {
            let rest = std::mem::take(&mut self.pending);
            self.encode(&rest)?;
        }
        let digest = self.fill.1.md5_digest();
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

enum Sink {
    Wav(hound::WavWriter<BufWriter<File>>),
    Flac(Box<FlacSink>),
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
        let sink = match spec.container {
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
            Sink::Flac(flac) => flac.push(&self.scratch, self.channels),
        }
    }

    pub fn finish(mut self) -> Result<Summary> {
        match self.sink.take() {
            Some(Sink::Wav(wav)) => wav
                .finalize()
                .with_context(|| format!("failed to finish {}", self.path.display()))?,
            Some(Sink::Flac(flac)) => flac.finish()?,
            None => {}
        }
        Ok(Summary {
            path: self.path.clone(),
            spec: self.spec,
            rate: self.rate,
            channels: self.channels,
            frames: self.frames,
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
