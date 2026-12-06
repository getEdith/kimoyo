use std::fs::File;
use std::io::{BufReader, Read as _, Seek as _, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use heck::ToSnakeCase as _;
use serde_json::{Map, Value};
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_PCM_F32BE, CODEC_ID_PCM_F32BE_PLANAR, CODEC_ID_PCM_F32LE,
    CODEC_ID_PCM_F32LE_PLANAR, CODEC_ID_PCM_F64BE, CODEC_ID_PCM_F64BE_PLANAR, CODEC_ID_PCM_F64LE,
    CODEC_ID_PCM_F64LE_PLANAR,
};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::{MetadataOptions, MetadataRevision, RawValue};
use symphonia::core::packet::Packet;
use symphonia::core::units::{Duration, Timestamp};

use super::mp4;
use crate::spec::Invalid;

struct Mp4Packets {
    file: BufReader<File>,
    samples: Vec<mp4::Sample>,
    next: usize,
    dts: u64,
}

impl Mp4Packets {
    fn next(&mut self, track_id: u32) -> Result<Option<Packet>> {
        let Some(sample) = self.samples.get(self.next).copied() else {
            return Ok(None);
        };
        self.next += 1;
        let mut data = vec![0u8; sample.size as usize];
        self.file.seek(SeekFrom::Start(sample.offset))?;
        if self.file.read_exact(&mut data).is_err() {
            return Ok(None);
        }
        let pts = Timestamp::new(self.dts as i64);
        self.dts += u64::from(sample.duration);
        Ok(Some(Packet::new(
            track_id,
            pts,
            Duration::new(u64::from(sample.duration)),
            data,
        )))
    }
}

enum Demuxer {
    Symphonia(Box<dyn FormatReader>),
    Mp4(Box<Mp4Packets>),
}

pub struct Source {
    format: Demuxer,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    pub rate: u32,
    pub channels: usize,
    pub frames_hint: Option<u64>,
    pub container: String,
    pub codec: String,
    pub bits: Option<u32>,
    pub float: bool,
    primed: bool,
    buffer: Vec<f32>,
    raw: Vec<f32>,
    pub skipped_packets: u64,
    skip: u64,
    remaining: Option<u64>,
}

fn invalid(path: &Path, error: impl std::fmt::Display) -> anyhow::Error {
    anyhow::Error::new(crate::spec::Unsupported(format!(
        "cannot read {} as audio: {error}",
        path.display()
    )))
}

struct Opened {
    format: Demuxer,
    params: AudioCodecParameters,
    track_id: u32,
    frames_hint: Option<u64>,
    container: String,
}

fn open_symphonia(path: &Path) -> Result<Opened> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let stream = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }
    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| invalid(path, error))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| invalid(path, "it has no audio track"))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| invalid(path, "the audio track has no codec parameters"))?
        .clone();
    let track_id = track.id;
    let frames_hint = track.num_frames;
    let container = format.format_info().long_name.to_owned();
    Ok(Opened {
        format: Demuxer::Symphonia(format),
        params,
        track_id,
        frames_hint,
        container,
    })
}

fn open_mp4(path: &Path) -> Result<Opened> {
    let movie = mp4::read(path)?;
    let track = movie
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .ok_or_else(|| invalid(path, "it has no audio track"))?;
    let config = mp4::sound_entry(track)
        .and_then(|entry| entry.decoder_config())
        .filter(|_| &track.codec == b"mp4a")
        .ok_or_else(|| {
            invalid(
                path,
                format!(
                    "its {} audio cannot be decoded",
                    mp4::codec_name(track.codec)
                ),
            )
        })?;
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_AAC)
        .with_extra_data(config.into_boxed_slice());
    if let Some(rate) = track.sample_rate.filter(|rate| *rate > 0) {
        params.with_sample_rate(rate);
    }
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    Ok(Opened {
        format: Demuxer::Mp4(Box::new(Mp4Packets {
            file: BufReader::new(file),
            samples: track.samples.clone(),
            next: 0,
            dts: 0,
        })),
        params,
        track_id: track.id,
        frames_hint: None,
        container: "ISO Base Media File Format".to_owned(),
    })
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        let opened = match open_symphonia(path) {
            Ok(opened) => opened,
            Err(error) if mp4::is_mp4(path) => open_mp4(path).map_err(|_| error)?,
            Err(error) => return Err(error),
        };
        let Opened {
            format,
            params,
            track_id,
            frames_hint,
            container,
        } = opened;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|error| invalid(path, error))?;
        let codec = decoder.codec_info().long_name.to_owned();
        let float = params
            .sample_format
            .is_some_and(|format| format!("{format:?}").starts_with('F'))
            || [
                CODEC_ID_PCM_F32LE,
                CODEC_ID_PCM_F32LE_PLANAR,
                CODEC_ID_PCM_F32BE,
                CODEC_ID_PCM_F32BE_PLANAR,
                CODEC_ID_PCM_F64LE,
                CODEC_ID_PCM_F64LE_PLANAR,
                CODEC_ID_PCM_F64BE,
                CODEC_ID_PCM_F64BE_PLANAR,
            ]
            .contains(&params.codec);
        let mut source = Self {
            format,
            decoder,
            track_id,
            rate: params.sample_rate.unwrap_or_default(),
            channels: params
                .channels
                .as_ref()
                .map(symphonia::core::audio::Channels::count)
                .unwrap_or_default(),
            frames_hint,
            container,
            codec,
            bits: params.bits_per_sample,
            float,
            primed: false,
            buffer: Vec::new(),
            raw: Vec::new(),
            skipped_packets: 0,
            skip: 0,
            remaining: None,
        };
        source.primed = source.decode_next()?;
        if source.rate == 0 || source.channels == 0 {
            return Err(invalid(
                path,
                "could not determine the sample rate or channels",
            ));
        }
        let is_mp4 = match &source.format {
            Demuxer::Symphonia(format) => format.format_info().short_name == "isomp4",
            Demuxer::Mp4(_) => true,
        };
        if is_mp4 {
            if let Some((timescale, edit)) = mp4::audio_edit(path) {
                let rate = source.rate;
                source.skip = mp4::scale(edit.media_time.max(0) as u64, timescale, rate);
                source.remaining = edit
                    .duration
                    .map(|duration| mp4::scale(duration, timescale, rate));
                if source.remaining.is_some() {
                    source.frames_hint = source.remaining;
                }
            }
        }
        Ok(source)
    }

    pub fn tags(&mut self) -> Map<String, Value> {
        let mut tags = Map::new();
        let Demuxer::Symphonia(format) = &mut self.format else {
            return tags;
        };
        let mut metadata = format.metadata();
        let revision: Option<&MetadataRevision> = metadata.skip_to_latest();
        if let Some(revision) = revision {
            for tag in &revision.media.tags {
                if matches!(tag.raw.value, RawValue::Binary(_)) {
                    continue;
                }
                let key = tag.std.as_ref().map_or_else(
                    || tag.raw.key.clone(),
                    |std| {
                        let name = format!("{std:?}");
                        name.split('(').next().unwrap_or(&name).to_snake_case()
                    },
                );
                let value = tag.raw.value.to_string();
                if !value.is_empty() && !tags.contains_key(&key) {
                    drop(tags.insert(key, Value::String(value)));
                }
            }
        }
        tags
    }

    fn decode_next(&mut self) -> Result<bool> {
        loop {
            let next = match &mut self.format {
                Demuxer::Symphonia(format) => format.next_packet(),
                Demuxer::Mp4(packets) => Ok(packets.next(self.track_id)?),
            };
            let packet = match next {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(DecodeError::ResetRequired) => return Ok(false),
                Err(DecodeError::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(
                    error @ (DecodeError::DecodeError(_)
                    | DecodeError::Unsupported(_)
                    | DecodeError::LimitError(_)),
                ) => {
                    return Err(anyhow::Error::new(Invalid(format!(
                        "the audio stream is damaged: {error}"
                    ))));
                }
                Err(error) => return Err(anyhow!("failed to read audio: {error}")),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(DecodeError::DecodeError(_) | DecodeError::IoError(_)) => {
                    self.skipped_packets += 1;
                    continue;
                }
                Err(error @ (DecodeError::Unsupported(_) | DecodeError::LimitError(_))) => {
                    return Err(anyhow::Error::new(Invalid(format!(
                        "the audio cannot be decoded: {error}"
                    ))));
                }
                Err(error) => return Err(anyhow!("failed to decode audio: {error}")),
            };
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }
            let spec = decoded.spec();
            let channels = spec.channels().count().max(1);
            if self.rate == 0 {
                self.rate = spec.rate();
            }
            if self.channels == 0 {
                self.channels = channels;
            }
            if spec.rate() != self.rate {
                return Err(anyhow!(
                    "the sample rate changes mid-stream from {} to {} Hz",
                    self.rate,
                    spec.rate()
                ));
            }
            if channels == self.channels {
                self.buffer.resize(frames * channels, 0.0);
                decoded.copy_to_slice_interleaved(&mut self.buffer);
            } else {
                self.raw.resize(frames * channels, 0.0);
                decoded.copy_to_slice_interleaved(&mut self.raw);
                self.buffer.clear();
                for frame in self.raw.chunks_exact(channels) {
                    for channel in 0..self.channels {
                        self.buffer
                            .push(frame.get(channel.min(channels - 1)).copied().unwrap_or(0.0));
                    }
                }
            }
            return Ok(true);
        }
    }

    pub fn next_block(&mut self) -> Result<Option<&[f32]>> {
        loop {
            if self.remaining == Some(0) {
                return Ok(None);
            }
            if self.primed {
                self.primed = false;
            } else if !self.decode_next()? {
                return Ok(None);
            }
            let frames = (self.buffer.len() / self.channels) as u64;
            if self.skip > 0 {
                let dropped = self.skip.min(frames);
                self.skip -= dropped;
                drop(self.buffer.drain(..dropped as usize * self.channels));
            }
            if let Some(remaining) = self.remaining.as_mut() {
                let frames = (self.buffer.len() / self.channels) as u64;
                let kept = frames.min(*remaining);
                *remaining -= kept;
                self.buffer.truncate(kept as usize * self.channels);
            }
            if !self.buffer.is_empty() {
                return Ok(Some(&self.buffer));
            }
        }
    }
}
