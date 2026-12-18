use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufWriter, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use super::mp4::{self, Layout, Node, OutTrack, Sample};
use crate::spec::invalid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Mp3,
    M4a,
    Adts,
    Opus,
    Vorbis,
}

const MP3_RATES: [u32; 9] = [
    8_000, 11_025, 12_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000,
];
const AAC_RATES: [u32; 13] = [
    7_350, 8_000, 11_025, 12_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 64_000, 88_200,
    96_000,
];
const OPUS_RATES: [u32; 5] = [8_000, 12_000, 16_000, 24_000, 48_000];
const VORBIS_MAX_RATE: u32 = 192_000;

fn supported_rate(rate: u32, allowed: &[u32]) -> u32 {
    if allowed.contains(&rate) {
        return rate;
    }
    let family = if rate.is_multiple_of(11_025) {
        11_025
    } else {
        8_000
    };
    allowed
        .iter()
        .copied()
        .filter(|candidate| candidate % family == 0 && *candidate >= rate)
        .min()
        .or_else(|| {
            allowed
                .iter()
                .copied()
                .filter(|candidate| candidate % family == 0)
                .max()
        })
        .or_else(|| allowed.iter().copied().max())
        .unwrap_or(rate)
}

impl Codec {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::M4a => "M4A AAC",
            Self::Adts => "AAC",
            Self::Opus => "Opus",
            Self::Vorbis => "Ogg Vorbis",
        }
    }

    pub fn rate(self, rate: u32) -> u32 {
        match self {
            Self::Mp3 => supported_rate(rate, &MP3_RATES),
            Self::M4a | Self::Adts => supported_rate(rate, &AAC_RATES),
            Self::Opus if OPUS_RATES.contains(&rate) => rate,
            Self::Opus => 48_000,
            Self::Vorbis => rate.min(VORBIS_MAX_RATE),
        }
    }

    pub fn default_kbps(self, channels: usize) -> u32 {
        let per_pair = match self {
            Self::Mp3 => 192,
            Self::M4a | Self::Adts | Self::Vorbis => 160,
            Self::Opus => 128,
        };
        let scaled = if channels <= 1 {
            per_pair / 2
        } else {
            per_pair * channels.div_ceil(2) as u32
        };
        match self {
            Self::Mp3 => scaled.min(320),
            _ => scaled.min(512),
        }
    }

    pub fn check_channels(self, channels: usize) -> Result<()> {
        let (limit, hint) = match self {
            Self::Mp3 => (2, "MP3 holds at most 2 channels"),
            Self::M4a | Self::Adts => (8, "AAC output holds at most 8 channels (7.1)"),
            Self::Opus => (8, "Opus output holds at most 8 channels"),
            Self::Vorbis => (255, "Vorbis holds at most 255 channels"),
        };
        if channels == 0 || channels > limit {
            return Err(invalid(format!(
                "{hint}; use `channels` mono or stereo, or audio-channels first"
            )));
        }
        Ok(())
    }
}

pub fn create(path: &Path) -> Result<BufWriter<File>> {
    Ok(BufWriter::new(File::create(path).with_context(|| {
        format!("failed to create {}", path.display())
    })?))
}

struct Mp3Sink {
    file: BufWriter<File>,
    encoder: rusty_mp3::Mp3Encoder,
    channels: u16,
    rate: u32,
    pushed: bool,
}

impl Mp3Sink {
    fn create(path: &Path, rate: u32, channels: usize, kbps: u32) -> Result<Self> {
        Ok(Self {
            file: create(path)?,
            encoder: rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig {
                bitrate_kbps: kbps,
                vbr_quality: None,
            }),
            channels: channels as u16,
            rate,
            pushed: false,
        })
    }

    fn drain(&mut self) -> Result<()> {
        while let Ok(packet) = self.encoder.next_packet() {
            self.file
                .write_all(&packet)
                .context("failed to write MP3 data")?;
        }
        Ok(())
    }

    fn push(&mut self, samples: &[f32]) -> Result<()> {
        self.pushed = true;
        self.encoder
            .push_pcm_f32(samples, self.channels, self.rate)
            .map_err(|error| anyhow!("MP3 encoding failed: {error}"))?;
        self.drain()
    }

    fn finish(mut self) -> Result<()> {
        if !self.pushed {
            self.push(&[])?;
        }
        self.encoder.finish();
        self.drain()?;
        self.file.flush().context("failed to write MP3 data")?;
        if let Some(tag) = self.encoder.lame_tag_frame() {
            let mut file = self
                .file
                .into_inner()
                .map_err(|error| anyhow!("failed to write MP3 data: {error}"))?;
            file.seek(SeekFrom::Start(0))
                .context("failed to update the MP3 header")?;
            file.write_all(tag)
                .context("failed to update the MP3 header")?;
            file.flush().context("failed to write MP3 data")?;
        }
        Ok(())
    }
}

const AAC_FRAME: usize = 1024;

struct Surround {
    encoder: oxideav_aac::encoder::StreamEncoder,
    order: &'static [usize],
    pending: Vec<f64>,
    packets: VecDeque<Vec<u8>>,
}

impl Surround {
    fn new(rate: u32, channels: usize, kbps: u32, adts: bool) -> Result<Self> {
        let failed = |error: oxideav_aac::Error| anyhow!("AAC encoding failed: {error}");
        let config = oxideav_aac::encoder::EncoderConfig::new(rate, channels as u8, kbps * 1000);
        let (mut encoder, order) = match channels {
            7 => (
                oxideav_aac::encoder::StreamEncoder::with_layout(
                    config,
                    super::channel_order::SIX_ONE_POSITIONS,
                )
                .map_err(failed)?,
                super::channel_order::identity(7),
            ),
            _ => (
                oxideav_aac::encoder::StreamEncoder::new(config).map_err(failed)?,
                super::channel_order::aac_seven_one_from_wave(),
            ),
        };
        encoder.set_raw(!adts);
        Ok(Self {
            encoder,
            order,
            pending: Vec::with_capacity(AAC_FRAME * channels * 2),
            packets: VecDeque::new(),
        })
    }

    fn encode(&mut self, length: usize) -> Result<()> {
        let frame = self
            .encoder
            .encode_frame_f64(&self.pending[..length])
            .map_err(|error| anyhow!("AAC encoding failed: {error}"))?;
        drop(self.pending.drain(..length));
        self.packets.push_back(frame);
        Ok(())
    }

    fn push(&mut self, samples: &[f32]) -> Result<()> {
        let channels = self.order.len();
        for frame in samples.chunks_exact(channels) {
            self.pending
                .extend(self.order.iter().map(|&index| f64::from(frame[index])));
            if self.pending.len() == AAC_FRAME * channels {
                self.encode(AAC_FRAME * channels)?;
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        if !self.pending.is_empty() {
            self.encode(self.pending.len())?;
        }
        let frame = self
            .encoder
            .finish()
            .map_err(|error| anyhow!("AAC encoding failed: {error}"))?;
        self.packets.push_back(frame);
        Ok(())
    }
}

enum AacEncoder {
    Standard(Box<rusty_aac::AacEncoder>),
    Surround(Box<Surround>),
}

impl AacEncoder {
    fn new(rate: u32, channels: u16, kbps: u32, adts: bool) -> Result<Self> {
        if channels > 6 {
            return Ok(Self::Surround(Box::new(Surround::new(
                rate,
                usize::from(channels),
                kbps,
                adts,
            )?)));
        }
        let mut encoder = rusty_aac::AacEncoder::new(rusty_aac::AacEncoderConfig {
            bitrate_bps: kbps * 1000,
            ..rusty_aac::AacEncoderConfig::default()
        });
        encoder.set_streaming(true);
        Ok(Self::Standard(Box::new(encoder)))
    }

    fn push(&mut self, samples: &[f32], channels: u16, rate: u32) -> Result<()> {
        match self {
            Self::Standard(encoder) => encoder
                .push_pcm(samples, channels, rate)
                .map_err(|error| anyhow!("AAC encoding failed: {error}")),
            Self::Surround(encoder) => encoder.push(samples),
        }
    }

    fn finish(&mut self) -> Result<()> {
        match self {
            Self::Standard(encoder) => {
                encoder.finish();
                Ok(())
            }
            Self::Surround(encoder) => encoder.finish(),
        }
    }

    fn next_packet(&mut self) -> Option<(Vec<u8>, u32)> {
        match self {
            Self::Standard(encoder) => encoder
                .next_packet()
                .ok()
                .map(|packet| (packet.data, packet.duration)),
            Self::Surround(encoder) => encoder
                .packets
                .pop_front()
                .map(|packet| (packet, AAC_FRAME as u32)),
        }
    }

    fn framed(&self) -> bool {
        matches!(self, Self::Surround(_))
    }

    fn priming(&self) -> u32 {
        match self {
            Self::Standard(encoder) => encoder.priming_samples(),
            Self::Surround(_) => AAC_FRAME as u32,
        }
    }

    fn config(&self, rate: u32, channels: u16) -> Result<Vec<u8>> {
        match self {
            Self::Standard(_) => Ok(rusty_aac::write_audio_specific_config(
                &rusty_aac::AudioSpecificConfig {
                    object_type: 2,
                    sample_rate: rate,
                    channels,
                },
            )),
            Self::Surround(encoder) => encoder
                .encoder
                .audio_specific_config()
                .map_err(|error| anyhow!("AAC encoding failed: {error}")),
        }
    }
}

struct AacSink {
    encoder: AacEncoder,
    data: BufWriter<File>,
    data_path: PathBuf,
    path: PathBuf,
    adts: bool,
    samples: Vec<Sample>,
    offset: u64,
    channels: u16,
    rate: u32,
    kbps: u32,
    frames: u64,
}

impl AacSink {
    fn create(path: &Path, rate: u32, channels: usize, kbps: u32, adts: bool) -> Result<Self> {
        let channels = u16::try_from(channels).context("too many channels")?;
        let encoder = AacEncoder::new(rate, channels, kbps, adts)?;
        let data_path = if adts {
            path.to_path_buf()
        } else {
            path.with_extension("kimoyo-aac.tmp")
        };
        Ok(Self {
            encoder,
            data: create(&data_path)?,
            data_path,
            path: path.to_path_buf(),
            adts,
            samples: Vec::new(),
            offset: 0,
            channels,
            rate,
            kbps,
            frames: 0,
        })
    }

    fn drain(&mut self) -> Result<()> {
        while let Some((data, duration)) = self.encoder.next_packet() {
            if self.adts && !self.encoder.framed() {
                let length = data.len() + 7;
                self.data
                    .write_all(&adts_header(self.rate, self.channels, length)?)
                    .context("failed to write AAC data")?;
            }
            self.data
                .write_all(&data)
                .context("failed to write AAC data")?;
            let size = u32::try_from(data.len()).context("an AAC frame is too large")?;
            self.samples.push(Sample {
                offset: mp4::from_source(0, self.offset),
                size,
                duration,
                cts: 0,
                sync: true,
            });
            self.offset += u64::from(size);
        }
        Ok(())
    }

    fn push(&mut self, samples: &[f32]) -> Result<()> {
        self.frames += (samples.len() / usize::from(self.channels.max(1))) as u64;
        self.encoder.push(samples, self.channels, self.rate)?;
        self.drain()
    }

    fn finish(mut self) -> Result<()> {
        if self.frames == 0 {
            self.encoder.push(&[], self.channels, self.rate)?;
        }
        self.encoder.finish()?;
        self.drain()?;
        self.data.flush().context("failed to write AAC data")?;
        if self.adts {
            return Ok(());
        }
        let config = self.encoder.config(self.rate, self.channels)?;
        let priming = i64::from(self.encoder.priming());
        mux_m4a(
            &self.data_path,
            &self.path,
            M4aTrack {
                samples: std::mem::take(&mut self.samples),
                rate: self.rate,
                channels: self.channels,
                kbps: self.kbps,
                config: &config,
                edit: Some((self.frames, priming)),
            },
        )
    }
}

impl Drop for AacSink {
    fn drop(&mut self) {
        if !self.adts {
            drop(fs::remove_file(&self.data_path));
        }
    }
}

pub struct M4aTrack<'a> {
    pub samples: Vec<Sample>,
    pub rate: u32,
    pub channels: u16,
    pub kbps: u32,
    pub config: &'a [u8],
    pub edit: Option<(u64, i64)>,
}

pub fn mux_m4a(data: &Path, target: &Path, track: M4aTrack<'_>) -> Result<()> {
    let entry = mp4a_entry(track.rate, track.channels, track.kbps, track.config);
    mux_audio(data, target, entry, track.rate, track.samples, track.edit)
}

pub fn mux_audio(
    data: &Path,
    target: &Path,
    entry: Node,
    rate: u32,
    samples: Vec<Sample>,
    edit: Option<(u64, i64)>,
) -> Result<()> {
    let out = OutTrack {
        node: sound_trak(1, rate, entry),
        samples,
        timescale: rate,
        pcm_frame: None,
        edits: edit.into_iter().collect(),
        ctts_signed: false,
    };
    let layout = Layout {
        ftyp: mp4::ftyp_box(*b"M4A ", &[b"M4A ", b"mp42", b"isom"]),
        moov: Node::parent(*b"moov", vec![mvhd(rate, 2)]),
        timescale: rate,
        duration: None,
    };
    mp4::write(&[data], target, &layout, &[out], &[])?;
    Ok(())
}

fn adts_header(rate: u32, channels: u16, length: usize) -> Result<[u8; 7]> {
    let index = AAC_RATES
        .iter()
        .rev()
        .position(|candidate| *candidate == rate)
        .ok_or_else(|| anyhow!("{rate} Hz is not an AAC sample rate"))? as u8;
    if length >= 1 << 13 {
        return Err(anyhow!("an AAC frame is too large for ADTS"));
    }
    let channels = (channels & 7) as u8;
    let length = length as u32;
    Ok([
        0xFF,
        0xF1,
        (1 << 6) | (index << 2) | (channels >> 2),
        ((channels & 3) << 6) | ((length >> 11) as u8 & 3),
        (length >> 3) as u8,
        (((length & 7) as u8) << 5) | 0x1F,
        0xFC,
    ])
}

fn descriptor(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let length = body.len();
    out.extend_from_slice(&[
        0x80 | ((length >> 21) & 0x7F) as u8,
        0x80 | ((length >> 14) & 0x7F) as u8,
        0x80 | ((length >> 7) & 0x7F) as u8,
        (length & 0x7F) as u8,
    ]);
    out.extend_from_slice(body);
    out
}

fn mp4a_entry(rate: u32, channels: u16, kbps: u32, config: &[u8]) -> Node {
    let mut decoder = vec![0x40, 0x15, 0, 0x18, 0];
    decoder.extend_from_slice(&(kbps * 1000).to_be_bytes());
    decoder.extend_from_slice(&(kbps * 1000).to_be_bytes());
    decoder.extend_from_slice(&descriptor(0x05, config));
    let mut es = vec![0, 0, 0];
    es.extend_from_slice(&descriptor(0x04, &decoder));
    es.extend_from_slice(&descriptor(0x06, &[0x02]));
    let mut esds = vec![0, 0, 0, 0];
    esds.extend_from_slice(&descriptor(0x03, &es));
    let mut entry = vec![0; 6];
    entry.extend_from_slice(&1u16.to_be_bytes());
    entry.extend_from_slice(&[0; 8]);
    entry.extend_from_slice(&channels.min(2).to_be_bytes());
    entry.extend_from_slice(&16u16.to_be_bytes());
    entry.extend_from_slice(&[0; 4]);
    let fixed = if rate <= 0xFFFF { rate << 16 } else { 0 };
    entry.extend_from_slice(&fixed.to_be_bytes());
    let mut esds_box = Vec::new();
    Node::leaf(*b"esds", esds).encode(&mut esds_box);
    entry.extend_from_slice(&esds_box);
    Node::leaf(*b"mp4a", entry)
}

pub(super) fn mvhd(timescale: u32, next_track: u32) -> Node {
    let now = mp4::now_1904() as u32;
    let mut body = vec![0, 0, 0, 0];
    body.extend_from_slice(&now.to_be_bytes());
    body.extend_from_slice(&now.to_be_bytes());
    body.extend_from_slice(&timescale.to_be_bytes());
    body.extend_from_slice(&0u32.to_be_bytes());
    body.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    body.extend_from_slice(&0x0100u16.to_be_bytes());
    body.extend_from_slice(&[0; 10]);
    body.extend_from_slice(&mp4::matrix_bytes(&IDENTITY));
    body.extend_from_slice(&[0; 24]);
    body.extend_from_slice(&next_track.to_be_bytes());
    Node::leaf(*b"mvhd", body)
}

const IDENTITY: [i32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

fn sound_trak(id: u32, rate: u32, entry: Node) -> Node {
    let now = mp4::now_1904() as u32;
    let mut tkhd = vec![0, 0, 0, 3];
    tkhd.extend_from_slice(&now.to_be_bytes());
    tkhd.extend_from_slice(&now.to_be_bytes());
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 4]);
    tkhd.extend_from_slice(&0u32.to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&1u16.to_be_bytes());
    tkhd.extend_from_slice(&0x0100u16.to_be_bytes());
    tkhd.extend_from_slice(&[0; 2]);
    tkhd.extend_from_slice(&mp4::matrix_bytes(&IDENTITY));
    tkhd.extend_from_slice(&[0; 8]);
    let mut mdhd = vec![0, 0, 0, 0];
    mdhd.extend_from_slice(&now.to_be_bytes());
    mdhd.extend_from_slice(&now.to_be_bytes());
    mdhd.extend_from_slice(&rate.to_be_bytes());
    mdhd.extend_from_slice(&0u32.to_be_bytes());
    mdhd.extend_from_slice(&0x55c4u16.to_be_bytes());
    mdhd.extend_from_slice(&[0; 2]);
    let mut hdlr = vec![0; 8];
    hdlr.extend_from_slice(b"soun");
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"SoundHandler\0");
    let mut dref = vec![0, 0, 0, 0];
    dref.extend_from_slice(&1u32.to_be_bytes());
    dref.extend_from_slice(&12u32.to_be_bytes());
    dref.extend_from_slice(b"url ");
    dref.extend_from_slice(&[0, 0, 0, 1]);
    let mut stsd = vec![0, 0, 0, 0];
    stsd.extend_from_slice(&1u32.to_be_bytes());
    entry.encode(&mut stsd);
    Node::parent(
        *b"trak",
        vec![
            Node::leaf(*b"tkhd", tkhd),
            Node::parent(
                *b"mdia",
                vec![
                    Node::leaf(*b"mdhd", mdhd),
                    Node::leaf(*b"hdlr", hdlr),
                    Node::parent(
                        *b"minf",
                        vec![
                            Node::leaf(*b"smhd", vec![0; 8]),
                            Node::parent(*b"dinf", vec![Node::leaf(*b"dref", dref)]),
                            Node::parent(*b"stbl", vec![Node::leaf(*b"stsd", stsd)]),
                        ],
                    ),
                ],
            ),
        ],
    )
}

struct OpusSink {
    encoder: opus_pure::OpusMSEncoder,
    writer: opus_pure::OggOpusWriter<BufWriter<File>>,
    pending: Vec<f32>,
    packet: Vec<u8>,
    frame: usize,
    channels: usize,
    rate: u32,
    pre_skip: u64,
    frames: u64,
    order: Option<&'static [usize]>,
    reordered: Vec<f32>,
}

fn opus_error(error: opus_pure::Error) -> anyhow::Error {
    anyhow!("Opus encoding failed: {error}")
}

impl OpusSink {
    fn create(
        path: &Path,
        rate: u32,
        source_rate: u32,
        channels: usize,
        kbps: u32,
    ) -> Result<Self> {
        let family = u8::from(channels > 2);
        let mut encoder = opus_pure::OpusMSEncoder::new(
            rate as i32,
            channels,
            family,
            opus_pure::Application::Audio,
        )
        .map_err(opus_error)?;
        encoder.set_bitrate((kbps * 1000) as i32);
        let head = opus_pure::OpusHead::for_ms_encoder(&encoder, source_rate);
        let pre_skip = u64::from(head.pre_skip);
        let writer = opus_pure::OggOpusWriter::new(create(path)?, head).map_err(opus_error)?;
        let frame = rate as usize / 50;
        Ok(Self {
            encoder,
            writer,
            pending: Vec::with_capacity(frame * channels * 2),
            packet: vec![0; opus_pure::MAX_PACKET_BYTES * channels.div_ceil(2)],
            frame,
            channels,
            rate,
            pre_skip,
            frames: 0,
            order: super::channel_order::vorbis_from_wave(channels),
            reordered: Vec::new(),
        })
    }

    fn encode(&mut self, block: &[f32], last: Option<u32>) -> Result<()> {
        let length = self
            .encoder
            .encode(block, self.frame, &mut self.packet)
            .map_err(opus_error)?;
        match last {
            Some(duration) => self
                .writer
                .write_packet_with_duration(&self.packet[..length], duration),
            None => self.writer.write_packet(&self.packet[..length]),
        }
        .map_err(opus_error)
    }

    fn push(&mut self, samples: &[f32]) -> Result<()> {
        let Some(order) = self.order else {
            return self.push_ordered(samples);
        };
        let mut reordered = std::mem::take(&mut self.reordered);
        reordered.clear();
        reordered.extend_from_slice(samples);
        super::channel_order::permute(&mut reordered, order);
        let pushed = self.push_ordered(&reordered);
        self.reordered = reordered;
        pushed
    }

    fn push_ordered(&mut self, samples: &[f32]) -> Result<()> {
        self.frames += (samples.len() / self.channels) as u64;
        let size = self.frame * self.channels;
        let mut rest = samples;
        if !self.pending.is_empty() {
            let take = (size - self.pending.len()).min(rest.len());
            self.pending.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.pending.len() < size {
                return Ok(());
            }
            let block = std::mem::take(&mut self.pending);
            self.encode(&block, None)?;
            self.pending = block;
            self.pending.clear();
        }
        let mut chunks = rest.chunks_exact(size);
        for block in chunks.by_ref() {
            self.encode(block, None)?;
        }
        self.pending.extend_from_slice(chunks.remainder());
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        let ticks = 48_000 / u64::from(self.rate);
        let size = self.frame * self.channels;
        let pad = self.pre_skip.div_ceil(ticks) as usize * self.channels;
        let mut tail = std::mem::take(&mut self.pending);
        tail.resize(tail.len() + pad, 0.0);
        let blocks = tail.len().div_ceil(size).max(1);
        tail.resize(blocks * size, 0.0);
        let final_granule = self.pre_skip + self.frames * ticks;
        for (index, block) in tail.chunks_exact(size).enumerate() {
            if index + 1 == blocks {
                let written = u64::try_from(self.writer.granule()).unwrap_or(0);
                let duration = final_granule.saturating_sub(written);
                self.encode(block, Some(duration as u32))?;
            } else {
                self.encode(block, None)?;
            }
        }
        let mut file = self.writer.finish().map_err(opus_error)?;
        file.flush().context("failed to write Opus data")
    }
}

struct VorbisSink {
    file: BufWriter<File>,
    encoder: oxivorbis::Encoder,
    channels: oxivorbis::Channels,
    scratch: Vec<f32>,
}

impl VorbisSink {
    fn create(path: &Path, rate: u32, channels: usize, kbps: u32) -> Result<Self> {
        let sample_rate = oxivorbis::SampleRate::new(rate)
            .ok_or_else(|| invalid(format!("Vorbis cannot store {rate} Hz audio")))?;
        let layout = oxivorbis::Channels::new(channels as u16)
            .ok_or_else(|| invalid("Vorbis holds 1 to 255 channels"))?;
        let bitrate = oxivorbis::Bitrate::new(oxivorbis::BitrateMode::Nominal { kbps });
        let encoder = oxivorbis::Encoder::with_bitrate(
            sample_rate,
            layout,
            &oxivorbis::Options::default(),
            &bitrate,
        )
        .map_err(|error| invalid(format!("Vorbis cannot encode at {kbps} kbps: {error}")))?;
        Ok(Self {
            file: create(path)?,
            encoder,
            channels: layout,
            scratch: Vec::new(),
        })
    }

    fn push(&mut self, samples: &[f32]) -> Result<()> {
        let bytes = if u16::from(self.channels) > 2 {
            self.scratch.clear();
            self.scratch.extend_from_slice(samples);
            oxivorbis::reorder_wav_to_vorbis(&mut self.scratch, self.channels);
            self.encoder.write_f32(&self.scratch)
        } else {
            self.encoder.write_f32(samples)
        };
        self.file
            .write_all(bytes)
            .context("failed to write Vorbis data")
    }

    fn finish(mut self) -> Result<()> {
        let tail = self.encoder.finish();
        self.file
            .write_all(&tail)
            .context("failed to write Vorbis data")?;
        self.file.flush().context("failed to write Vorbis data")
    }
}

enum Inner {
    Mp3(Box<Mp3Sink>),
    Aac(Box<AacSink>),
    Opus(Box<OpusSink>),
    Vorbis(Box<VorbisSink>),
}

pub struct LossySink {
    inner: Inner,
}

impl LossySink {
    pub fn create(
        path: &Path,
        codec: Codec,
        rate: u32,
        source_rate: u32,
        channels: usize,
        kbps: u32,
    ) -> Result<Self> {
        let inner = match codec {
            Codec::Mp3 => Inner::Mp3(Box::new(Mp3Sink::create(path, rate, channels, kbps)?)),
            Codec::M4a | Codec::Adts => Inner::Aac(Box::new(AacSink::create(
                path,
                rate,
                channels,
                kbps,
                codec == Codec::Adts,
            )?)),
            Codec::Opus => Inner::Opus(Box::new(OpusSink::create(
                path,
                rate,
                source_rate,
                channels,
                kbps,
            )?)),
            Codec::Vorbis => {
                Inner::Vorbis(Box::new(VorbisSink::create(path, rate, channels, kbps)?))
            }
        };
        Ok(Self { inner })
    }

    pub fn push(&mut self, samples: &[f32]) -> Result<()> {
        match &mut self.inner {
            Inner::Mp3(sink) => sink.push(samples),
            Inner::Aac(sink) => sink.push(samples),
            Inner::Opus(sink) => sink.push(samples),
            Inner::Vorbis(sink) => sink.push(samples),
        }
    }

    pub fn finish(self) -> Result<()> {
        match self.inner {
            Inner::Mp3(sink) => sink.finish(),
            Inner::Aac(sink) => sink.finish(),
            Inner::Opus(sink) => sink.finish(),
            Inner::Vorbis(sink) => sink.finish(),
        }
    }
}
