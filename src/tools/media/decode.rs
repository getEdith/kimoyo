use std::fs::File;
use std::io::{BufReader, Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, anyhow};
use heck::ToSnakeCase as _;
use serde_json::{Map, Value};
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_AC3, CODEC_ID_AC4, CODEC_ID_ADPCM_IMA_QT, CODEC_ID_ALAC, CODEC_ID_APTX,
    CODEC_ID_APTX_HD, CODEC_ID_ATRAC1, CODEC_ID_ATRAC3, CODEC_ID_ATRAC3PLUS, CODEC_ID_ATRAC9,
    CODEC_ID_COOK, CODEC_ID_DCA, CODEC_ID_EAC3, CODEC_ID_FLAC, CODEC_ID_LDAC,
    CODEC_ID_MONKEYS_AUDIO, CODEC_ID_MP1, CODEC_ID_MP2, CODEC_ID_MP3, CODEC_ID_MUSEPACK,
    CODEC_ID_OPUS, CODEC_ID_PCM_ALAW, CODEC_ID_PCM_F32BE, CODEC_ID_PCM_F32BE_PLANAR,
    CODEC_ID_PCM_F32LE, CODEC_ID_PCM_F32LE_PLANAR, CODEC_ID_PCM_F64BE, CODEC_ID_PCM_F64BE_PLANAR,
    CODEC_ID_PCM_F64LE, CODEC_ID_PCM_F64LE_PLANAR, CODEC_ID_PCM_MULAW, CODEC_ID_PCM_S8,
    CODEC_ID_PCM_S16BE, CODEC_ID_PCM_S16LE, CODEC_ID_PCM_S24BE, CODEC_ID_PCM_S24LE,
    CODEC_ID_PCM_S32BE, CODEC_ID_PCM_S32LE, CODEC_ID_PCM_U8, CODEC_ID_RA10, CODEC_ID_RA20,
    CODEC_ID_RALF, CODEC_ID_SBC, CODEC_ID_SIPR, CODEC_ID_SPEEX, CODEC_ID_TRUEHD, CODEC_ID_TTA,
    CODEC_ID_VORBIS, CODEC_ID_WAVPACK, CODEC_ID_WMA,
};
use symphonia::core::codecs::audio::{
    AudioCodecId, AudioCodecParameters, AudioDecoder, AudioDecoderOptions,
};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::{MetadataOptions, MetadataRevision, RawValue};
use symphonia::core::packet::Packet;
use symphonia::core::units::{Duration, Timestamp};

use super::ape::ApeFrames;
use super::channel_order::Surround;
use super::elementary::{self, Frames};
use super::media_reader::MediaReader;
use super::{avi, mp4, mpeg_movie, mpegps, mpegts};
use crate::progress::Tracker;
use crate::spec::unsupported;

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder::<symphonia_opus::OpusDecoder>();
    registry.register_audio_decoder::<super::ima4::Ima4Decoder>();
    registry.register_audio_decoder::<super::ac3::Ac3Decoder>();
    registry.register_audio_decoder::<super::dts::DtsDecoder>();
    registry.register_audio_decoder::<super::aac::AacDecoder>();
    registry.register_audio_decoder::<super::amr::AmrNbDecoder>();
    registry
});

const MEMORY_LIMIT: u64 = 1 << 30;
const MEMORY_BLOCK: usize = 4096;

struct MemoryPcm {
    samples: Vec<f32>,
    position: usize,
}

struct Mp4Packets {
    file: MediaReader,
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
    Frames(Box<Frames>),
    Ape(Box<ApeFrames>),
    Memory(MemoryPcm),
}

pub struct Source {
    format: Demuxer,
    decoder: Option<Box<dyn AudioDecoder>>,
    track_id: u32,
    pub rate: u32,
    pub channels: usize,
    pub surround: Surround,
    pub frames_hint: Option<u64>,
    pub container: String,
    pub codec: String,
    pub bits: Option<u32>,
    pub float: bool,
    audio_codec: Option<AudioCodecId>,
    primed: bool,
    buffer: Vec<f32>,
    raw: Vec<f32>,
    pub skipped_packets: u64,
    skip: u64,
    remaining: Option<u64>,
    tracker: Tracker,
    trim_packets: bool,
}

fn wave_order(codec: Option<AudioCodecId>, channels: usize) -> Option<&'static [usize]> {
    match codec? {
        CODEC_ID_OPUS => super::channel_order::wave_from_vorbis(channels),
        CODEC_ID_ALAC => super::channel_order::wave_from_symphonia_alac(channels),
        _ => None,
    }
}

fn invalid(path: &Path, error: impl std::fmt::Display) -> anyhow::Error {
    unsupported(format!("cannot read {} as audio: {error}", path.display()))
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn container_label(short_name: &str, path: &Path) -> &'static str {
    let ext = extension(path);
    match short_name {
        "matroska" | "mkv" if ext == "webm" => "WebM",
        "matroska" | "mkv" => "MKV",
        "ogg" if ext == "opus" => "Ogg Opus",
        "ogg" => "Ogg",
        "isomp4" => match ext.as_str() {
            "mov" | "qt" => "MOV",
            "m4a" => "M4A",
            "m4v" => "M4V",
            "3gp" | "3g2" => "3GP",
            _ => "MP4",
        },
        "wave" => "WAV",
        "aiff" => "AIFF",
        "caf" => "CAF",
        "flac" => "FLAC",
        "mp1" | "mp2" | "mp3" => "MPEG audio",
        "aac" => "ADTS AAC",
        _ => "this container",
    }
}

pub fn codec_label(codec: AudioCodecId) -> Option<&'static str> {
    let known: [(AudioCodecId, &str); 33] = [
        (super::amr::CODEC_ID_AMR_NB, "AMR-NB"),
        (CODEC_ID_OPUS, "Opus"),
        (CODEC_ID_VORBIS, "Vorbis"),
        (CODEC_ID_SPEEX, "Speex"),
        (CODEC_ID_MUSEPACK, "Musepack"),
        (CODEC_ID_MP1, "MP1"),
        (CODEC_ID_MP2, "MP2"),
        (CODEC_ID_MP3, "MP3"),
        (CODEC_ID_AAC, "AAC"),
        (CODEC_ID_AC3, "AC-3"),
        (CODEC_ID_EAC3, "E-AC-3"),
        (CODEC_ID_AC4, "AC-4"),
        (CODEC_ID_DCA, "DTS"),
        (CODEC_ID_ATRAC1, "ATRAC"),
        (CODEC_ID_ATRAC3, "ATRAC3"),
        (CODEC_ID_ATRAC3PLUS, "ATRAC3plus"),
        (CODEC_ID_ATRAC9, "ATRAC9"),
        (CODEC_ID_WMA, "WMA"),
        (CODEC_ID_RA10, "RealAudio 1.0"),
        (CODEC_ID_RA20, "RealAudio 2.0"),
        (CODEC_ID_SIPR, "RealAudio Sipro"),
        (CODEC_ID_COOK, "RealAudio Cook"),
        (CODEC_ID_SBC, "SBC"),
        (CODEC_ID_APTX, "aptX"),
        (CODEC_ID_APTX_HD, "aptX HD"),
        (CODEC_ID_LDAC, "LDAC"),
        (CODEC_ID_FLAC, "FLAC"),
        (CODEC_ID_WAVPACK, "WavPack"),
        (CODEC_ID_MONKEYS_AUDIO, "Monkey's Audio"),
        (CODEC_ID_ALAC, "ALAC"),
        (CODEC_ID_TTA, "TTA"),
        (CODEC_ID_RALF, "RealAudio Lossless"),
        (CODEC_ID_TRUEHD, "Dolby TrueHD"),
    ];
    known
        .iter()
        .find(|(id, _)| *id == codec)
        .map(|(_, name)| *name)
}

fn sniff(path: &Path) -> Option<&'static str> {
    let mut head = [0u8; 16];
    let mut file = File::open(path).ok()?;
    let read = file.read(&mut head).ok()?;
    let head = &head[..read];
    let signatures: [(&[u8], usize, &str); 13] = [
        (super::amr::MAGIC, 0, "AMR"),
        (super::amr::WIDEBAND_MAGIC, 0, "AMR-WB"),
        (b"wvpk", 0, "WavPack"),
        (b"MAC ", 0, "Monkey's Audio (APE)"),
        (b"TTA1", 0, "TTA"),
        (b"MPCK", 0, "Musepack"),
        (b"MP+", 0, "Musepack"),
        (
            &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11],
            0,
            "WMA (ASF)",
        ),
        (b"DSD ", 0, "DSF (DSD)"),
        (b"DSD ", 12, "DSDIFF (DSD)"),
        (b"MThd", 0, "MIDI"),
        (b".RMF", 0, "RealMedia"),
        (b"FLV", 0, "FLV"),
    ];
    signatures
        .iter()
        .find(|(magic, at, _)| head.get(*at..at + magic.len()) == Some(*magic))
        .map(|(_, _, name)| *name)
}

fn probe_error(path: &Path, error: &DecodeError) -> anyhow::Error {
    if let Some(name) = sniff(path) {
        return invalid(path, format!("{name} files are not supported"));
    }
    match error {
        DecodeError::IoError(io) if io.kind() == std::io::ErrorKind::UnexpectedEof => {
            invalid(path, "the file is empty or ends before its audio starts")
        }
        _ => invalid(
            path,
            "it is not a recognized audio or video format, or it is damaged",
        ),
    }
}

fn opus_pre_skip(head: Option<&[u8]>) -> u64 {
    head.filter(|head| head.starts_with(b"OpusHead"))
        .and_then(|head| head.get(10..12))
        .map_or(0, |bytes| {
            u64::from(u16::from_le_bytes([bytes[0], bytes[1]]))
        })
}

fn codec_error(path: &Path, container: &str, codec: AudioCodecId) -> anyhow::Error {
    match codec_label(codec) {
        Some(name) => invalid(
            path,
            format!("{container} with {name} audio is not supported"),
        ),
        None => invalid(
            path,
            format!("{container} with this audio codec is not supported"),
        ),
    }
}

fn caf_gapless(path: &Path) -> Option<(u64, u64)> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut header = [0u8; 8];
    file.read_exact(&mut header).ok()?;
    if &header[..4] != b"caff" {
        return None;
    }
    loop {
        let mut chunk = [0u8; 12];
        file.read_exact(&mut chunk).ok()?;
        let size = i64::from_be_bytes(chunk[4..12].try_into().ok()?);
        if &chunk[..4] == b"pakt" {
            let mut table = [0u8; 24];
            file.read_exact(&mut table).ok()?;
            let valid = i64::from_be_bytes(table[8..16].try_into().ok()?);
            let priming = i32::from_be_bytes(table[16..20].try_into().ok()?);
            let remainder = i32::from_be_bytes(table[20..24].try_into().ok()?);
            return (valid > 0 && (priming > 0 || remainder > 0))
                .then(|| (priming.max(0) as u64, valid as u64));
        }
        if size < 0 {
            return None;
        }
        file.seek_relative(size).ok()?;
    }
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
    probe(path, Box::new(file), &extension(path), None)
}

fn probe(
    path: &Path,
    source: Box<dyn MediaSource>,
    ext: &str,
    container: Option<&str>,
) -> Result<Opened> {
    let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if !ext.is_empty() {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| probe_error(path, &error))?;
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
    let container = container.map_or_else(
        || container_label(format.format_info().short_name, path).to_owned(),
        str::to_owned,
    );
    Ok(Opened {
        format: Demuxer::Symphonia(format),
        params,
        track_id,
        frames_hint,
        container,
    })
}

fn open_avi(path: &Path) -> Result<Opened> {
    let audio = avi::read(path)?;
    let named = |codec: &str| invalid(path, format!("AVI with {codec} audio is not supported"));
    let first = audio.parts.first().copied().unwrap_or_default();
    let (header, ext) = match audio.format_tag {
        0x0050 | 0x0055 => (Vec::new(), "mp3"),
        0x00FF | 0x1600 | 0x1601 | 0x1602 | 0x1610 | 0x706D | 0xA106 => {
            let mut sync = [0u8; 2];
            let mut file =
                File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
            file.seek(SeekFrom::Start(first.0))?;
            if file.read_exact(&mut sync).is_err() || sync[0] != 0xFF || sync[1] & 0xF0 != 0xF0 {
                return Err(named("raw AAC"));
            }
            (Vec::new(), "aac")
        }
        0x2000 | 0x2001 => {
            let file =
                File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
            let source = avi::Segments::new(file, Vec::new(), &audio.parts);
            let kind = if audio.format_tag == 0x2000 {
                elementary::Kind::Ac3
            } else {
                elementary::Kind::Dts
            };
            return frames_opened(Frames::new(Box::new(source), kind), "AVI").ok_or_else(|| {
                named(if kind == elementary::Kind::Ac3 {
                    "AC-3"
                } else {
                    "DTS"
                })
            });
        }
        0x0160..=0x0163 => return Err(named("WMA")),
        0x674F..=0x6771 => return Err(named("Vorbis")),
        _ => {
            let data_len = avi::Segments::data_len(&audio.parts);
            if data_len > u64::from(u32::MAX) - 64 {
                return Err(invalid(
                    path,
                    format!(
                        "this AVI has {} of uncompressed audio, more than the 4 GiB a PCM track can be read as",
                        crate::spec::size_text(data_len)
                    ),
                ));
            }
            (avi::wav_header(&audio.format, data_len), "wav")
        }
    };
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let source = avi::Segments::new(file, header, &audio.parts);
    probe(path, Box::new(source), ext, Some("AVI"))
}

fn frames_opened(mut frames: Frames, container: &str) -> Option<Opened> {
    let stream = frames.first().ok()??;
    let mut params = AudioCodecParameters::new();
    params.for_codec(stream.codec).with_sample_rate(stream.rate);
    Some(Opened {
        format: Demuxer::Frames(Box::new(frames)),
        params,
        track_id: 0,
        frames_hint: None,
        container: container.to_owned(),
    })
}

fn open_elementary(path: &Path, kind: elementary::Kind, label: &str) -> Result<Opened> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    frames_opened(Frames::new(Box::new(BufReader::new(file)), kind), label)
        .ok_or_else(|| invalid(path, format!("the {label} stream is damaged")))
}

fn mp4_mpeg_audio(path: &Path, track: &mp4::Track) -> Option<AudioCodecId> {
    let object = mp4::sound_entry(track)?.object_type()?;
    if &track.codec != b"mp4a" || !matches!(object, 0x69 | 0x6b) {
        return None;
    }
    let sample = track.samples.first()?;
    let mut head = [0u8; 4];
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(sample.offset)).ok()?;
    file.read_exact(&mut head).ok()?;
    Some(match super::mpeg_frames::mpeg_audio(&head)?.layer {
        1 => CODEC_ID_MP1,
        2 => CODEC_ID_MP2,
        _ => CODEC_ID_MP3,
    })
}

pub(super) fn quicktime_pcm(track: &mp4::Track) -> Option<(AudioCodecId, u32)> {
    let stsd = track.node.find(&[b"mdia", b"minf", b"stbl", b"stsd"])?;
    let bits = stsd
        .payload
        .get(8 + 26..8 + 28)
        .map(|pair| u32::from(u16::from_be_bytes([pair[0], pair[1]])))?;
    let codec = match (&track.codec, bits) {
        (b"raw ", 8) => CODEC_ID_PCM_U8,
        (b"twos" | b"sowt", 8) => CODEC_ID_PCM_S8,
        (b"twos", 16) => CODEC_ID_PCM_S16BE,
        (b"sowt", 16) => CODEC_ID_PCM_S16LE,
        (b"twos", 24) | (b"in24", _) => CODEC_ID_PCM_S24BE,
        (b"sowt", 24) => CODEC_ID_PCM_S24LE,
        (b"twos", 32) | (b"in32", _) => CODEC_ID_PCM_S32BE,
        (b"sowt", 32) => CODEC_ID_PCM_S32LE,
        (b"fl32", _) => CODEC_ID_PCM_F32BE,
        (b"fl64", _) => CODEC_ID_PCM_F64BE,
        (b"alaw", _) => CODEC_ID_PCM_ALAW,
        (b"ulaw", _) => CODEC_ID_PCM_MULAW,
        _ => return None,
    };
    let bits = match &track.codec {
        b"in24" => 24,
        b"in32" | b"fl32" => 32,
        b"fl64" => 64,
        b"alaw" | b"ulaw" => 16,
        _ => bits,
    };
    Some((codec, bits))
}

fn pcm_params(params: &mut AudioCodecParameters, track: &mp4::Track) -> bool {
    let Some((codec, bits)) = quicktime_pcm(track) else {
        return false;
    };
    params
        .for_codec(codec)
        .with_bits_per_sample(bits)
        .with_bits_per_coded_sample(bits)
        .with_channels(symphonia::core::audio::Channels::Discrete(
            track.channels.unwrap_or(1).max(1),
        ));
    true
}

fn mp4_audio_name(track: &mp4::Track) -> &'static str {
    match mp4::sound_entry(track).and_then(|entry| entry.object_type()) {
        Some(0xe1) if &track.codec == b"mp4a" => "QCELP",
        _ => mp4::codec_name(track.codec),
    }
}

fn mp4_needs_own_reader(path: &Path) -> bool {
    mp4::read(path).is_ok_and(|movie| {
        movie
            .tracks
            .iter()
            .find(|track| track.is_audio())
            .is_some_and(|track| {
                matches!(&track.codec, b"samr" | b"sawb")
                    || mp4_audio_name(track) == "QCELP"
                    || quicktime_decodable(track)
            })
    })
}

fn open_amr(path: &Path) -> Result<Opened> {
    let data = read_limited(path, "AMR-NB")?;
    let mut at = super::amr::MAGIC.len();
    let mut samples: Vec<mp4::Sample> = Vec::new();
    let mut frames = 0u64;
    while let Some(size) = data.get(at).copied().and_then(super::amr::frame_bytes) {
        if at + size > data.len() {
            break;
        }
        match samples.last_mut() {
            Some(last)
                if last.offset + u64::from(last.size) == at as u64
                    && last.duration < AMR_PACKET_SAMPLES =>
            {
                last.size += size as u32;
                last.duration += super::amr::FRAME as u32;
            }
            _ => samples.push(mp4::Sample {
                offset: at as u64,
                size: size as u32,
                duration: super::amr::FRAME as u32,
                cts: 0,
                sync: true,
            }),
        }
        frames += 1;
        at += size;
    }
    if samples.is_empty() {
        return Err(invalid(path, "the AMR file holds no frames"));
    }
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(super::amr::CODEC_ID_AMR_NB)
        .with_sample_rate(super::amr::RATE)
        .with_channels(symphonia::core::audio::Channels::Positioned(
            symphonia::core::audio::Position::FRONT_CENTER,
        ));
    Ok(Opened {
        format: Demuxer::Mp4(Box::new(Mp4Packets {
            file: MediaReader::open(path)
                .with_context(|| format!("failed to open {}", path.display()))?,
            samples,
            next: 0,
            dts: 0,
        })),
        params,
        track_id: 0,
        frames_hint: Some(frames * super::amr::FRAME as u64),
        container: "AMR".to_owned(),
    })
}

const AMR_PACKET_SAMPLES: u32 = 50 * 160;

fn mp4_has_mpeg_audio(path: &Path) -> bool {
    mp4::read(path).is_ok_and(|movie| {
        movie
            .tracks
            .iter()
            .find(|track| track.is_audio())
            .is_some_and(|track| mp4_mpeg_audio(path, track).is_some())
    })
}

pub(super) fn quicktime_decodable(track: &mp4::Track) -> bool {
    quicktime_pcm(track).is_some() || &track.codec == b"ima4"
}

fn quicktime_packets(track: &mp4::Track) -> Vec<mp4::Sample> {
    if &track.codec != b"ima4" || track.pcm_frame.is_none() {
        return track.samples.clone();
    }
    let bytes = 34 * u64::from(track.channels.unwrap_or(1).clamp(1, 2));
    let frames = super::ima4::FRAMES as u32;
    track
        .samples
        .iter()
        .flat_map(|chunk| {
            (0..u64::from(chunk.duration / frames)).map(move |packet| mp4::Sample {
                offset: chunk.offset + packet * bytes,
                size: bytes as u32,
                duration: frames,
                cts: 0,
                sync: true,
            })
        })
        .collect()
}

fn open_mp4(path: &Path) -> Result<Opened> {
    let movie = mp4::read(path)?;
    let track = movie
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .ok_or_else(|| invalid(path, "it has no audio track"))?;
    let mut params = AudioCodecParameters::new();
    if let Some(codec) = mp4_mpeg_audio(path, track) {
        params.for_codec(codec);
    } else if &track.codec == b"samr" {
        params.for_codec(super::amr::CODEC_ID_AMR_NB).with_channels(
            symphonia::core::audio::Channels::Positioned(
                symphonia::core::audio::Position::FRONT_CENTER,
            ),
        );
    } else if &track.codec == b"sawb" {
        return Err(invalid(path, super::amr::WIDEBAND_REFUSAL));
    } else if pcm_params(&mut params, track) {
    } else if &track.codec == b"ima4" {
        params
            .for_codec(CODEC_ID_ADPCM_IMA_QT)
            .with_channels(symphonia::core::audio::Channels::Discrete(
                track.channels.unwrap_or(1).clamp(1, 2),
            ))
            .with_frames_per_block(super::ima4::FRAMES as u64)
            .with_max_frames_per_packet(super::ima4::FRAMES as u64);
    } else if mp4_audio_name(track) == "QCELP" {
        return Err(invalid(
            path,
            format!(
                "{} with QCELP audio is not supported",
                container_label("isomp4", path)
            ),
        ));
    } else {
        let config = mp4::sound_entry(track)
            .and_then(|entry| entry.decoder_config())
            .filter(|_| &track.codec == b"mp4a")
            .ok_or_else(|| {
                invalid(
                    path,
                    format!(
                        "{} with {} audio is not supported",
                        container_label("isomp4", path),
                        mp4_audio_name(track)
                    ),
                )
            })?;
        params
            .for_codec(CODEC_ID_AAC)
            .with_extra_data(config.into_boxed_slice());
    }
    if &track.codec == b"samr" {
        params.with_sample_rate(super::amr::RATE);
    } else if let Some(rate) = track.sample_rate.filter(|rate| *rate > 0) {
        params.with_sample_rate(rate);
    }
    Ok(Opened {
        format: Demuxer::Mp4(Box::new(Mp4Packets {
            file: MediaReader::open(path)
                .with_context(|| format!("failed to open {}", path.display()))?,
            samples: quicktime_packets(track),
            next: 0,
            dts: 0,
        })),
        params,
        track_id: track.id,
        frames_hint: None,
        container: container_label("isomp4", path).to_owned(),
    })
}

fn mpeg_stream(path: &Path) -> Option<bool> {
    let mut head = Vec::with_capacity(2048);
    File::open(path)
        .ok()?
        .take(2048)
        .read_to_end(&mut head)
        .ok()?;
    if mpegps::is_program_stream(&head) {
        Some(true)
    } else {
        mpegts::framing(&head).map(|_| false)
    }
}

fn raw_dv(path: &Path) -> bool {
    let wanted = super::dv_movie::SNIFF_BYTES;
    let mut head = Vec::with_capacity(wanted);
    File::open(path)
        .and_then(|file| file.take(wanted as u64).read_to_end(&mut head))
        .is_ok_and(|_| super::dv_movie::is_dv(&head))
}

fn open_mpeg(path: &Path, program_stream: bool) -> Result<Opened> {
    let movie = if program_stream {
        mpeg_movie::read_ps(path)?
    } else {
        mpeg_movie::read_ts(path)?
    };
    let container = if program_stream { "MPEG-PS" } else { "MPEG-TS" };
    open_movie_audio(path, &movie, container)
}

fn open_movie_audio(path: &Path, movie: &mp4::Movie, container: &str) -> Result<Opened> {
    let track = movie
        .tracks
        .iter()
        .find(|track| track.is_audio() && !track.samples.is_empty())
        .ok_or_else(|| invalid(path, "it has no audio track Kimoyo can read"))?;
    let rate = track.sample_rate.filter(|rate| *rate > 0).unwrap_or(48_000);
    let mut params = AudioCodecParameters::new();
    match &track.codec {
        b"mp4a" => match mp4::sound_entry(track).and_then(|entry| entry.decoder_config()) {
            Some(config) => {
                params
                    .for_codec(CODEC_ID_AAC)
                    .with_extra_data(config.into_boxed_slice());
            }
            None => {
                params.for_codec(match track.source_codec.as_deref() {
                    Some("MP1") => CODEC_ID_MP1,
                    Some("MP3") => CODEC_ID_MP3,
                    _ => CODEC_ID_MP2,
                });
            }
        },
        b".mp3" => {
            params.for_codec(CODEC_ID_MP3);
        }
        b"ac-3" => {
            params.for_codec(CODEC_ID_AC3);
        }
        b"ec-3" => {
            params.for_codec(CODEC_ID_EAC3);
        }
        _ if pcm_params(&mut params, track) => {}
        _ => {
            return Err(invalid(
                path,
                format!(
                    "{container} audio in {} is not supported",
                    mp4::codec_name(track.codec)
                ),
            ));
        }
    }
    params.with_sample_rate(rate);
    let frames: u64 = track
        .samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum();
    Ok(Opened {
        format: Demuxer::Mp4(Box::new(Mp4Packets {
            file: MediaReader::for_track(path, track)
                .with_context(|| format!("failed to open {}", path.display()))?,
            samples: track.samples.clone(),
            next: 0,
            dts: 0,
        })),
        params,
        track_id: track.id,
        frames_hint: Some(frames),
        container: container.to_owned(),
    })
}

fn aiff_rate(extended: &[u8]) -> Option<u32> {
    let exponent = i32::from(u16::from_be_bytes([extended[0], extended[1]]) & 0x7fff);
    let mantissa = u64::from_be_bytes(extended.get(2..10)?.try_into().ok()?);
    let rate = mantissa as f64 * 2f64.powi(exponent - 16_383 - 63);
    (rate >= 1.0 && rate < f64::from(u32::MAX)).then(|| rate.round() as u32)
}

fn open_aiff_ima4(path: &Path) -> Result<Opened> {
    let mut file = BufReader::new(
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?,
    );
    let mut header = [0u8; 12];
    file.read_exact(&mut header)?;
    if &header[..4] != b"FORM" || &header[8..] != b"AIFC" {
        return Err(invalid(path, "it is not an AIFF-C file"));
    }
    let mut common = None;
    let mut sound = None;
    let mut position = 12u64;
    while common.is_none() || sound.is_none() {
        let mut chunk = [0u8; 8];
        if file.read_exact(&mut chunk).is_err() {
            break;
        }
        let size = u64::from(u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        let body = position + 8;
        match &chunk[..4] {
            b"COMM" => {
                let mut fields = [0u8; 22];
                file.read_exact(&mut fields)?;
                common = Some(fields);
            }
            b"SSND" => {
                let mut offset = [0u8; 4];
                file.read_exact(&mut offset)?;
                let skip = u64::from(u32::from_be_bytes(offset));
                sound = Some((body + 8 + skip, size.saturating_sub(8 + skip)));
            }
            _ => {}
        }
        position = body + size + (size & 1);
        file.seek(SeekFrom::Start(position))?;
    }
    let (Some(common), Some((start, length))) = (common, sound) else {
        return Err(invalid(path, "the AIFF-C file has no audio"));
    };
    if &common[18..22] != b"ima4" {
        return Err(invalid(
            path,
            "AIFF-C with this compression is not supported",
        ));
    }
    let channels = u16::from_be_bytes([common[0], common[1]]);
    let rate =
        aiff_rate(&common[8..18]).ok_or_else(|| invalid(path, "the sample rate is damaged"))?;
    if !(1..=2).contains(&channels) {
        return Err(invalid(
            path,
            "IMA4 audio with more than two channels is not supported",
        ));
    }
    let packet = 34 * u64::from(channels);
    let declared = u64::from(u32::from_be_bytes([
        common[2], common[3], common[4], common[5],
    ]));
    let count = (length / packet).min(declared.max(1));
    let samples = (0..count)
        .map(|index| mp4::Sample {
            offset: start + index * packet,
            size: packet as u32,
            duration: super::ima4::FRAMES as u32,
            cts: 0,
            sync: true,
        })
        .collect();
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_ADPCM_IMA_QT)
        .with_sample_rate(rate)
        .with_channels(symphonia::core::audio::Channels::Discrete(channels))
        .with_frames_per_block(super::ima4::FRAMES as u64)
        .with_max_frames_per_packet(super::ima4::FRAMES as u64);
    drop(file);
    Ok(Opened {
        format: Demuxer::Mp4(Box::new(Mp4Packets {
            file: MediaReader::open(path)
                .with_context(|| format!("failed to open {}", path.display()))?,
            samples,
            next: 0,
            dts: 0,
        })),
        params,
        track_id: 0,
        frames_hint: Some(count * super::ima4::FRAMES as u64),
        container: "AIFF-C".to_owned(),
    })
}

fn is_aifc(path: &Path) -> bool {
    let mut head = [0u8; 12];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok_and(|()| &head[..4] == b"FORM" && &head[8..] == b"AIFC")
}

fn wavpack_error(path: &Path, error: &wavicle::Error) -> anyhow::Error {
    let reason = match error {
        wavicle::Error::OutOfScope(wavicle::Scope::Hybrid | wavicle::Scope::CorrectionFile) => {
            "hybrid (lossy) WavPack is not supported".to_owned()
        }
        wavicle::Error::OutOfScope(wavicle::Scope::Dsd) => {
            "DSD WavPack is not supported".to_owned()
        }
        wavicle::Error::OutOfScope(_) => {
            "WavPack with more than two channels is not supported".to_owned()
        }
        wavicle::Error::UnsupportedVersion(version) => {
            format!("WavPack stream version {version:#x} is not supported")
        }
        wavicle::Error::NotYetImplemented(feature) => {
            format!("WavPack {feature} is not supported")
        }
        _ => "the WavPack file is damaged".to_owned(),
    };
    invalid(path, reason)
}

fn wavpack_blocks(bytes: &[u8]) -> &[u8] {
    let mut end = 0;
    while let Some(header) = bytes.get(end..end + 8) {
        if &header[..4] != b"wvpk" {
            break;
        }
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let next = end + 8 + size;
        if next > bytes.len() {
            break;
        }
        end = next;
    }
    &bytes[..end]
}

fn open_wavpack(path: &Path) -> Result<Source> {
    let bytes = read_limited(path, "WavPack")?;
    let stream = wavicle::decode_stream(wavpack_blocks(&bytes))
        .map_err(|error| wavpack_error(path, &error))?;
    let channels = stream.channels as usize;
    if channels == 0 || stream.sample_rate == 0 {
        return Err(invalid(path, "the WavPack file is damaged"));
    }
    let scale = 1.0 / f64::from(1u32 << stream.bits_per_sample.clamp(1, 32).saturating_sub(1));
    let samples: Vec<f32> = if stream.is_float {
        stream
            .samples
            .iter()
            .map(|&sample| f32::from_bits(sample as u32))
            .collect()
    } else {
        stream
            .samples
            .iter()
            .map(|&sample| (f64::from(sample) * scale) as f32)
            .collect()
    };
    let frames = (samples.len() / channels) as u64;
    Ok(Source::pcm(
        Demuxer::Memory(MemoryPcm {
            samples,
            position: 0,
        }),
        Some(frames),
        (stream.sample_rate, channels),
        "WavPack",
        Some(stream.bits_per_sample),
        stream.is_float,
    ))
}

fn read_limited(path: &Path, label: &str) -> Result<Vec<u8>> {
    let size = std::fs::metadata(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .len();
    if size > MEMORY_LIMIT {
        return Err(invalid(
            path,
            format!("{label} files larger than 1 GB are not supported"),
        ));
    }
    std::fs::read(path).with_context(|| format!("failed to read {}", path.display()))
}

fn open_tta(path: &Path) -> Result<Source> {
    let bytes = read_limited(path, "TTA")?;
    let (info, pcm) = oxideav_tta::decode(&bytes)
        .map_err(|error| invalid(path, format!("the TTA file cannot be decoded: {error}")))?;
    let channels = usize::from(info.channels);
    if channels == 0 || info.sample_rate == 0 {
        return Err(invalid(path, "the TTA file is damaged"));
    }
    let bits = u32::from(info.bits_per_sample);
    let scale = 1.0 / f64::from(1u32 << bits.clamp(1, 32).saturating_sub(1));
    let samples: Vec<f32> = pcm
        .iter()
        .map(|&sample| (f64::from(sample) * scale) as f32)
        .collect();
    let frames = (samples.len() / channels) as u64;
    Ok(Source::pcm(
        Demuxer::Memory(MemoryPcm {
            samples,
            position: 0,
        }),
        Some(frames),
        (info.sample_rate, channels),
        "TTA",
        Some(bits),
        false,
    ))
}

fn open_ape(path: &Path) -> Result<Source> {
    let frames = ApeFrames::open(path)?;
    if frames.channels == 0 || frames.rate == 0 {
        return Err(invalid(path, "the Monkey's Audio file is damaged"));
    }
    let hint = Some(frames.frames);
    let format = (frames.rate, frames.channels);
    let bits = Some(frames.bits);
    Ok(Source::pcm(
        Demuxer::Ape(Box::new(frames)),
        hint,
        format,
        "Monkey's Audio",
        bits,
        false,
    ))
}

impl Source {
    fn pcm(
        format: Demuxer,
        frames_hint: Option<u64>,
        (rate, channels): (u32, usize),
        label: &str,
        bits: Option<u32>,
        float: bool,
    ) -> Self {
        Self {
            format,
            decoder: None,
            track_id: 0,
            rate,
            channels,
            surround: Surround::Side,
            frames_hint,
            container: label.to_owned(),
            codec: label.to_owned(),
            bits,
            float,
            audio_codec: None,
            primed: false,
            buffer: Vec::new(),
            raw: Vec::new(),
            skipped_packets: 0,
            skip: 0,
            remaining: None,
            tracker: Tracker::new(frames_hint.unwrap_or(0), "frames"),
            trim_packets: false,
        }
    }
}

pub struct Packets {
    format: Box<dyn FormatReader>,
    track_id: u32,
    time_base: Option<(u32, u32)>,
    pub delay: Option<u32>,
    pub padding: Option<u32>,
    pub params: AudioCodecParameters,
    pub container: String,
}

impl Packets {
    pub fn open(path: &Path) -> Result<Self> {
        if sniff(path) == Some("WavPack") {
            return Err(invalid(path, "WavPack audio cannot be copied"));
        }
        if let Some((_, stream)) = elementary::sniff(path) {
            return Err(invalid(
                path,
                format!("{} audio cannot be copied", stream.label),
            ));
        }
        let opened = if avi::is_avi(path) {
            open_avi(path)?
        } else {
            open_symphonia(path)?
        };
        let Demuxer::Symphonia(format) = opened.format else {
            return Err(invalid(path, "the audio cannot be copied"));
        };
        let track = format
            .tracks()
            .iter()
            .find(|track| track.id == opened.track_id);
        let time_base = track
            .and_then(|track| track.time_base)
            .map(|base| (base.numer.get(), base.denom.get()));
        let delay = track.and_then(|track| track.delay);
        let padding = track.and_then(|track| track.padding);
        Ok(Self {
            format,
            time_base,
            delay,
            padding,
            track_id: opened.track_id,
            params: opened.params,
            container: opened.container,
        })
    }

    pub fn codec(&self) -> Option<&'static str> {
        codec_label(self.params.codec)
    }

    pub fn seconds(&self, ticks: u64) -> f64 {
        match self.time_base {
            Some((numer, denom)) => ticks as f64 * f64::from(numer) / f64::from(denom),
            None => ticks as f64 / f64::from(self.params.sample_rate.unwrap_or(48_000).max(1)),
        }
    }

    pub fn next(&mut self) -> Result<Option<Packet>> {
        loop {
            match self.format.next_packet() {
                Ok(Some(packet)) if packet.track_id == self.track_id => return Ok(Some(packet)),
                Ok(Some(_)) => {}
                Ok(None) | Err(DecodeError::ResetRequired) => return Ok(None),
                Err(DecodeError::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None);
                }
                Err(DecodeError::DecodeError(_) | DecodeError::LimitError(_)) => {
                    return Err(unsupported(format!(
                        "the audio in this {} file is damaged",
                        self.container
                    )));
                }
                Err(error) => return Err(anyhow!("failed to read audio: {error}")),
            }
        }
    }
}

pub fn has_audio(path: &Path) -> bool {
    Source::open(path).is_ok()
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        match sniff(path) {
            Some("WavPack") => return open_wavpack(path),
            Some("TTA") => return open_tta(path),
            Some("AMR-WB") => return Err(invalid(path, super::amr::WIDEBAND_REFUSAL)),
            Some("Monkey's Audio (APE)") => return open_ape(path),
            _ => {}
        }
        let opened = match if let Some(program) = mpeg_stream(path) {
            open_mpeg(path, program)
        } else if raw_dv(path) {
            super::dv_movie::read(path).and_then(|movie| open_movie_audio(path, &movie, "DV"))
        } else if sniff(path) == Some("AMR") {
            open_amr(path)
        } else if sniff(path) == Some("FLV") {
            super::flv_movie::read(path).and_then(|movie| open_movie_audio(path, &movie, "FLV"))
        } else if mp4::is_mp4(path) && (mp4_has_mpeg_audio(path) || mp4_needs_own_reader(path)) {
            open_mp4(path)
        } else if let Some((kind, stream)) = elementary::sniff(path) {
            open_elementary(path, kind, stream.label)
        } else if avi::is_avi(path) {
            open_avi(path)
        } else {
            open_symphonia(path)
        } {
            Ok(opened) => opened,
            Err(error) if mp4::is_mp4(path) => open_mp4(path).map_err(|_| error)?,
            Err(error) if avi::is_avi(path) => match super::avi_movie::read(path) {
                Ok(movie)
                    if movie.tracks.iter().any(|track| {
                        track.is_audio()
                            && matches!(
                                track.scattered.as_deref(),
                                Some(mpeg_movie::Source::Dv { .. })
                            )
                    }) =>
                {
                    open_movie_audio(path, &movie, "AVI").map_err(|_| error)?
                }
                _ => return Err(error),
            },
            Err(error) if is_aifc(path) => open_aiff_ima4(path).map_err(|_| error)?,
            Err(error) => return Err(error),
        };
        let Opened {
            format,
            mut params,
            track_id,
            frames_hint,
            container,
        } = opened;
        if params.codec == CODEC_ID_OPUS
            && !params
                .extra_data
                .as_deref()
                .is_some_and(|head| head.starts_with(b"OpusHead"))
        {
            params.extra_data = None;
        }
        if [CODEC_ID_AC3, CODEC_ID_EAC3, CODEC_ID_DCA].contains(&params.codec) {
            params.channels = None;
        }
        let decoder = CODECS
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|_| codec_error(path, &container, params.codec))?;
        let codec = codec_label(params.codec)
            .map_or_else(|| decoder.codec_info().long_name.to_owned(), str::to_owned);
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
        let surround = match &params.channels {
            Some(symphonia::core::audio::Channels::Positioned(positions))
                if params.codec != CODEC_ID_AAC
                    && positions.contains(symphonia::core::audio::Position::REAR_LEFT) =>
            {
                Surround::Back
            }
            _ => Surround::Side,
        };
        let mut source = Self {
            format,
            decoder: Some(decoder),
            track_id,
            rate: params.sample_rate.unwrap_or_default(),
            channels: params
                .channels
                .as_ref()
                .map(symphonia::core::audio::Channels::count)
                .unwrap_or_default(),
            surround,
            frames_hint,
            container,
            codec,
            bits: params.bits_per_sample,
            float,
            audio_codec: Some(params.codec),
            primed: false,
            buffer: Vec::new(),
            raw: Vec::new(),
            skipped_packets: 0,
            skip: 0,
            remaining: None,
            tracker: Tracker::new(frames_hint.unwrap_or(0), "frames"),
            trim_packets: params.codec == CODEC_ID_OPUS,
        };
        if let Demuxer::Symphonia(format) = &source.format {
            let short_name = format.format_info().short_name;
            if params.codec == CODEC_ID_OPUS && matches!(short_name, "matroska" | "mkv" | "ogg") {
                source.skip = opus_pre_skip(params.extra_data.as_deref());
                if short_name != "ogg" {
                    if let Some(playable) =
                        super::mkv::opus_playable(path, u64::from(track_id), source.skip)
                    {
                        source.remaining = Some(playable);
                        source.frames_hint = Some(playable);
                    }
                }
            }
            if short_name == "caf" {
                if let Some((priming, valid)) = caf_gapless(path) {
                    source.skip = priming;
                    source.remaining = Some(valid);
                    source.frames_hint = Some(valid);
                }
            }
        }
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
            Demuxer::Frames(_) | Demuxer::Ape(_) | Demuxer::Memory(_) => false,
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
        source.tracker = Tracker::new(source.frames_hint.unwrap_or(0), "frames");
        Ok(source)
    }

    pub fn codec_id(&self) -> String {
        if let Some(decoder) = &self.decoder {
            return decoder.codec_info().short_name.to_owned();
        }
        match self.codec.as_str() {
            "Monkey's Audio" => "ape".to_owned(),
            other => other.to_ascii_lowercase(),
        }
    }

    pub fn playable_frames(&self) -> Option<u64> {
        let frames = self.frames_hint.filter(|frames| *frames > 0)?;
        let playable = if self.remaining.is_some() {
            frames
        } else {
            frames.saturating_sub(self.skip)
        };
        Some(playable).filter(|frames| *frames > 0)
    }

    pub fn stream_frames(&mut self) -> Option<u64> {
        if let Some(frames) = self.frames_hint.filter(|frames| *frames > 0) {
            return Some(frames);
        }
        let channels = self.channels.max(1);
        let first_packet = (self.buffer.len() / channels) as u64;
        let rate = u64::from(self.rate);
        let track_id = self.track_id;
        match &mut self.format {
            Demuxer::Frames(frames) => {
                let mut packets = 1u64;
                while matches!(frames.next(track_id), Ok(Some(_))) {
                    packets += 1;
                }
                Some(packets * first_packet).filter(|frames| *frames > 0)
            }
            Demuxer::Symphonia(format) => {
                let base = format
                    .tracks()
                    .iter()
                    .find(|track| track.id == track_id)
                    .and_then(|track| track.time_base)
                    .map(|base| (u64::from(base.numer.get()), u64::from(base.denom.get())));
                let mut end = 0u64;
                loop {
                    match format.next_packet() {
                        Ok(Some(packet)) if packet.track_id == track_id => {
                            let start = packet.pts.get().max(0) as u64;
                            end = end.max(start + packet.dur.get());
                        }
                        Ok(Some(_)) => {}
                        _ => break,
                    }
                }
                let frames = match base {
                    Some((numer, denom)) => {
                        (u128::from(end) * u128::from(numer) * u128::from(rate)
                            / u128::from(denom.max(1))) as u64
                    }
                    None => end,
                };
                Some(frames).filter(|frames| *frames > 0)
            }
            Demuxer::Mp4(packets) => {
                let first = packets.samples.first().map_or(0, |sample| sample.duration);
                let ticks: u64 = packets
                    .samples
                    .iter()
                    .map(|sample| u64::from(sample.duration))
                    .sum();
                (first > 0)
                    .then(|| ticks * first_packet / u64::from(first))
                    .filter(|frames| *frames > 0)
            }
            Demuxer::Ape(_) | Demuxer::Memory(_) => None,
        }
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

    fn damaged(&self) -> anyhow::Error {
        unsupported(format!(
            "the {} audio in this {} file is damaged and cannot be decoded",
            self.codec, self.container
        ))
    }

    fn unsupported_feature(&self) -> anyhow::Error {
        unsupported(format!(
            "{} with {} audio uses a feature that is not supported",
            self.container, self.codec
        ))
    }

    fn decode_next(&mut self) -> Result<bool> {
        loop {
            let next = match &mut self.format {
                Demuxer::Symphonia(format) => format.next_packet(),
                Demuxer::Mp4(packets) => Ok(packets.next(self.track_id)?),
                Demuxer::Frames(frames) => Ok(frames.next(self.track_id)?),
                Demuxer::Ape(frames) => return frames.next(&mut self.buffer),
                Demuxer::Memory(memory) => {
                    let start = memory.position;
                    let end = (start + MEMORY_BLOCK * self.channels).min(memory.samples.len());
                    memory.position = end;
                    self.buffer.clear();
                    self.buffer.extend_from_slice(&memory.samples[start..end]);
                    return Ok(end > start);
                }
            };
            let packet = match next {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(DecodeError::ResetRequired) => return Ok(false),
                Err(DecodeError::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(DecodeError::DecodeError(_) | DecodeError::LimitError(_)) => {
                    return Err(self.damaged());
                }
                Err(DecodeError::Unsupported(_)) => return Err(self.unsupported_feature()),
                Err(error) => return Err(anyhow!("failed to read audio: {error}")),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let Some(decoder) = self.decoder.as_mut() else {
                return Ok(false);
            };
            let decoded = match decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(DecodeError::DecodeError(_) | DecodeError::IoError(_)) => {
                    self.skipped_packets += 1;
                    continue;
                }
                Err(DecodeError::Unsupported(_)) => return Err(self.unsupported_feature()),
                Err(DecodeError::LimitError(_)) => return Err(self.damaged()),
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
            if let Some(order) = wave_order(self.audio_codec, self.channels) {
                super::channel_order::permute(&mut self.buffer, order);
            }
            if self.trim_packets {
                let total = self.buffer.len() / self.channels;
                let start = (packet.trim_start.get() as usize).min(total);
                self.skip = self.skip.saturating_sub(start as u64);
                let end = total
                    .saturating_sub(packet.trim_end.get() as usize)
                    .max(start);
                self.buffer.truncate(end * self.channels);
                drop(self.buffer.drain(..start * self.channels));
                if self.buffer.is_empty() {
                    continue;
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
                self.tracker
                    .advance((self.buffer.len() / self.channels) as u64)?;
                return Ok(Some(&self.buffer));
            }
        }
    }
}

pub struct AudioFormat {
    pub container: String,
    pub codec: String,
    pub codec_id: String,
    pub rate: u32,
    pub channels: usize,
    pub bits: Option<u32>,
    pub frames: Option<u64>,
    pub tags: Map<String, Value>,
}

impl AudioFormat {
    pub fn probe(path: &Path) -> Result<Self> {
        match sniff(path) {
            Some("WavPack") => return wavpack_format(path),
            Some("TTA") => return tta_format(path),
            _ => {}
        }
        let mut source = Source::open(path)?;
        let tags = source.tags();
        let frames = source.playable_frames().or_else(|| source.stream_frames());
        Ok(Self {
            container: source.container.clone(),
            codec: source.codec.clone(),
            codec_id: source.codec_id(),
            rate: source.rate,
            channels: source.channels,
            bits: source.bits,
            frames,
            tags,
        })
    }

    pub fn seconds(&self) -> Option<f64> {
        self.frames
            .filter(|_| self.rate > 0)
            .map(|frames| frames as f64 / f64::from(self.rate))
    }
}

const WAVPACK_BLOCK_MAX: usize = 16 << 20;

fn wavpack_format(path: &Path) -> Result<AudioFormat> {
    let damaged = || invalid(path, "the WavPack file is damaged");
    let mut file =
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut block = vec![0u8; wavicle::block::HEADER_LEN];
    file.read_exact(&mut block).map_err(|_| damaged())?;
    let header =
        wavicle::BlockHeader::parse(&block).map_err(|error| wavpack_error(path, &error))?;
    let length = header.block_len();
    if length < block.len() || length > WAVPACK_BLOCK_MAX {
        return Err(damaged());
    }
    block.resize(length, 0);
    file.read_exact(&mut block[wavicle::block::HEADER_LEN..])
        .map_err(|_| damaged())?;
    let info = wavicle::StreamInfo::scan(&block).map_err(|error| wavpack_error(path, &error))?;
    if info.channels == 0 || info.sample_rate == 0 {
        return Err(damaged());
    }
    Ok(AudioFormat {
        container: "WavPack".to_owned(),
        codec: "WavPack".to_owned(),
        codec_id: "wavpack".to_owned(),
        rate: info.sample_rate,
        channels: info.channels as usize,
        bits: Some(info.bits_per_sample),
        frames: info.total_samples,
        tags: Map::new(),
    })
}

fn tta_format(path: &Path) -> Result<AudioFormat> {
    let mut header = [0u8; 18];
    File::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .read_exact(&mut header)
        .map_err(|_| invalid(path, "the TTA file is damaged"))?;
    let half = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
    let word = |at: usize| {
        u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let (channels, bits, rate, frames) = (half(6), half(8), word(10), word(14));
    if &header[..4] != b"TTA1" || channels == 0 || rate == 0 {
        return Err(invalid(path, "the TTA file is damaged"));
    }
    Ok(AudioFormat {
        container: "TTA".to_owned(),
        codec: "TTA".to_owned(),
        codec_id: "tta".to_owned(),
        rate,
        channels: usize::from(channels),
        bits: Some(u32::from(bits)),
        frames: Some(u64::from(frames)).filter(|frames| *frames > 0),
        tags: Map::new(),
    })
}
