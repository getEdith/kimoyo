use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};

use super::mp4::{Edit, Movie, Track};
use super::synth::{self, Entry, Spec, Timed};

const VIDEO_TAG: u8 = 9;
const AUDIO_TAG: u8 = 8;
const AVC: u8 = 7;
const AAC: u8 = 10;
const MP3: u8 = 2;
const MP3_8K: u8 = 14;
const VIDEO_TIMESCALE: u32 = 1000;
const AAC_FRAME: u32 = 1024;

pub fn is_flv(head: &[u8]) -> bool {
    head.len() >= 9 && head.starts_with(b"FLV") && head[3] == 1
}

fn bad(path: &Path, message: impl std::fmt::Display) -> anyhow::Error {
    crate::spec::unsupported(format!(
        "{} is not an FLV Kimoyo can read: {message}",
        path.display()
    ))
}

#[derive(Default)]
struct Video {
    config: Option<Vec<u8>>,
    other: Option<u8>,
    frames: Vec<Timed>,
}

#[derive(Default)]
struct Audio {
    format: Option<u8>,
    config: Option<Vec<u8>>,
    first: Option<Vec<u8>>,
    frames: Vec<(i64, u64, u32)>,
}

fn u24(bytes: &[u8]) -> u32 {
    u32::from(bytes[0]) << 16 | u32::from(bytes[1]) << 8 | u32::from(bytes[2])
}

fn signed24(bytes: &[u8]) -> i64 {
    let value = i64::from(u24(bytes));
    if value & 0x80_0000 != 0 {
        value - 0x100_0000
    } else {
        value
    }
}

fn aac_layout(config: &[u8]) -> Option<(u32, u16)> {
    const RATES: [u32; 13] = [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ];
    let bits = u32::from(*config.first()?) << 8 | u32::from(*config.get(1)?);
    let index = (bits >> 7) & 0x0f;
    let channels = (bits >> 3) & 0x0f;
    let rate = *RATES.get(index as usize)?;
    Some((rate, (channels as u16).max(1)))
}

fn mp3_layout(frame: &[u8]) -> Option<(u32, u16, u32)> {
    if frame.len() < 4 || frame[0] != 0xff || frame[1] & 0xe0 != 0xe0 {
        return None;
    }
    let version = (frame[1] >> 3) & 0x03;
    let index = usize::from((frame[2] >> 2) & 0x03);
    let base = [44_100, 48_000, 32_000].get(index)?;
    let (rate, samples) = match version {
        3 => (*base, 1152),
        2 => (base / 2, 576),
        0 => (base / 4, 576),
        _ => return None,
    };
    let channels = if frame[3] >> 6 == 3 { 1 } else { 2 };
    Some((rate, channels, samples))
}

fn avc_size(config: &[u8]) -> Option<(u16, u16)> {
    let count = usize::from(*config.get(5)? & 0x1f);
    if count == 0 {
        return None;
    }
    let length = usize::from(u16::from_be_bytes([*config.get(6)?, *config.get(7)?]));
    let mut annex = vec![0, 0, 0, 1];
    annex.extend_from_slice(config.get(8..8 + length)?);
    let (width, height) = super::h264::annex_b_size(&annex)?;
    Some((
        u16::try_from(width).unwrap_or(u16::MAX),
        u16::try_from(height).unwrap_or(u16::MAX),
    ))
}

fn video_track(path: &Path, video: Video, id: u32) -> Result<Option<Track>> {
    if let Some(codec) = video.other {
        return Err(bad(
            path,
            format!(
                "its video codec ({}) is not decoded; Kimoyo reads H.264 video in FLV",
                match codec {
                    2 => "Sorenson H.263",
                    3 | 6 => "Screen Video",
                    4 | 5 => "On2 VP6",
                    _ => "an extended codec",
                }
            ),
        ));
    }
    if video.frames.is_empty() {
        return Ok(None);
    }
    let Some(config) = video.config else {
        return Err(bad(path, "the H.264 video has no decoder configuration"));
    };
    let (width, height) = avc_size(&config)
        .ok_or_else(|| bad(path, "the H.264 configuration has no readable SPS"))?;
    let (samples, first, delay) = synth::samples(&video.frames, 1);
    Ok(Some(synth::track(Spec {
        id,
        timescale: VIDEO_TIMESCALE,
        entry: Entry::Video {
            codec: *b"avc1",
            width,
            height,
            config: Some((*b"avcC", config)),
        },
        samples,
        edit: Edit {
            empty: u64::try_from(first).unwrap_or(0),
            media_time: delay,
            duration: None,
        },
        language: String::new(),
        source_codec: "H.264".to_owned(),
        copyable: true,
        pcm_frame: None,
    })))
}

fn audio_track(path: &Path, audio: Audio, id: u32) -> Result<Option<Track>> {
    if audio.frames.is_empty() {
        return Ok(None);
    }
    let format = audio.format.unwrap_or_default();
    let (codec, rate, channels, frame, config, label) = match format {
        AAC => {
            let config = audio
                .config
                .ok_or_else(|| bad(path, "the AAC audio has no decoder configuration"))?;
            let (rate, channels) =
                aac_layout(&config).ok_or_else(|| bad(path, "the AAC configuration is damaged"))?;
            let esds = synth::esds(0x40, 5, &config);
            (
                *b"mp4a",
                rate,
                channels,
                AAC_FRAME,
                Some((*b"esds", esds)),
                "AAC",
            )
        }
        MP3 | MP3_8K => {
            let (rate, channels, frame) = audio
                .first
                .as_deref()
                .and_then(mp3_layout)
                .ok_or_else(|| bad(path, "the MP3 audio has no readable frame header"))?;
            (*b".mp3", rate, channels, frame, None, "MP3")
        }
        other => {
            return Err(bad(
                path,
                format!(
                    "its audio format ({}) is not decoded; Kimoyo reads AAC and MP3 audio in FLV",
                    match other {
                        0 | 3 => "PCM",
                        1 => "ADPCM",
                        4..=6 => "Nellymoser",
                        7 | 8 => "G.711",
                        11 => "Speex",
                        _ => "unknown",
                    }
                ),
            ));
        }
    };
    let first = audio.frames.first().map_or(0, |(ms, _, _)| *ms);
    let samples = audio
        .frames
        .iter()
        .map(|(_, offset, size)| super::mp4::Sample {
            offset: *offset,
            size: *size,
            duration: frame,
            cts: 0,
            sync: true,
        })
        .collect();
    Ok(Some(synth::track(Spec {
        id,
        timescale: rate,
        entry: Entry::Audio {
            codec,
            channels,
            rate,
            bits: 16,
            config,
        },
        samples,
        edit: Edit {
            empty: u64::try_from(first).unwrap_or(0),
            media_time: 0,
            duration: None,
        },
        language: String::new(),
        source_codec: label.to_owned(),
        copyable: true,
        pcm_frame: None,
    })))
}

pub fn read(path: &Path) -> Result<Movie> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let mut reader = BufReader::new(file);
    let mut header = [0u8; 9];
    reader
        .read_exact(&mut header)
        .map_err(|_| bad(path, "the header is cut short"))?;
    let offset = u64::from(u32::from_be_bytes([
        header[5], header[6], header[7], header[8],
    ]));
    let mut at = offset + 4;
    let mut video = Video::default();
    let mut audio = Audio::default();
    let mut tag = [0u8; 11];
    let mut head = [0u8; 5];
    while at + 11 <= size {
        reader.seek(SeekFrom::Start(at))?;
        if reader.read_exact(&mut tag).is_err() {
            break;
        }
        let kind = tag[0] & 0x1f;
        let length = u64::from(u24(&tag[1..4]));
        let millis = i64::from(u24(&tag[4..7]) | u32::from(tag[7]) << 24);
        let body = at + 11;
        if body + length > size {
            break;
        }
        at = body + length + 4;
        if length == 0 || tag[0] & 0x20 != 0 {
            continue;
        }
        let take = usize::try_from(length.min(5)).unwrap_or(5);
        reader.read_exact(&mut head[..take])?;
        match kind {
            VIDEO_TAG => {
                let codec = head[0] & 0x0f;
                if head[0] & 0x80 != 0 || codec != AVC {
                    video
                        .other
                        .get_or_insert(if head[0] & 0x80 != 0 { 0 } else { codec });
                    continue;
                }
                if take < 5 {
                    continue;
                }
                let payload = length - 5;
                match head[1] {
                    0 => {
                        let mut config = vec![0u8; usize::try_from(payload)?];
                        reader.read_exact(&mut config)?;
                        video.config.get_or_insert(config);
                    }
                    1 if payload > 0 => video.frames.push(Timed {
                        pts: millis + signed24(&head[2..5]),
                        offset: body + 5,
                        size: u32::try_from(payload)?,
                        sync: head[0] >> 4 == 1,
                        duration: None,
                    }),
                    _ => {}
                }
            }
            AUDIO_TAG => {
                let format = head[0] >> 4;
                audio.format.get_or_insert(format);
                if format == AAC {
                    if take < 2 {
                        continue;
                    }
                    let payload = length - 2;
                    if head[1] == 0 {
                        reader.seek(SeekFrom::Start(body + 2))?;
                        let mut config = vec![0u8; usize::try_from(payload)?];
                        reader.read_exact(&mut config)?;
                        audio.config.get_or_insert(config);
                    } else if payload > 0 {
                        audio
                            .frames
                            .push((millis, body + 2, u32::try_from(payload)?));
                    }
                } else {
                    let payload = length - 1;
                    if payload == 0 {
                        continue;
                    }
                    if audio.first.is_none() {
                        reader.seek(SeekFrom::Start(body + 1))?;
                        let mut frame = vec![0u8; usize::try_from(payload.min(4))?];
                        reader.read_exact(&mut frame)?;
                        audio.first = Some(frame);
                    }
                    audio
                        .frames
                        .push((millis, body + 1, u32::try_from(payload)?));
                }
            }
            _ => {}
        }
    }
    let mut tracks = Vec::new();
    tracks.extend(video_track(path, video, 1)?);
    let id = tracks.len() as u32 + 1;
    tracks.extend(audio_track(path, audio, id)?);
    if tracks.is_empty() {
        return Err(bad(path, "it holds no audio or video"));
    }
    let duration = tracks
        .iter()
        .map(|track| {
            let total: u64 = track
                .samples
                .iter()
                .map(|sample| u64::from(sample.duration))
                .sum();
            total as f64 / f64::from(track.timescale.max(1))
        })
        .fold(0.0, f64::max);
    Ok(synth::movie(
        "FLV",
        tracks,
        1000,
        (duration * 1000.0).round() as u64,
        0,
        size,
    ))
}

#[cfg(test)]
#[path = "flv_movie_tests.rs"]
mod tests;
