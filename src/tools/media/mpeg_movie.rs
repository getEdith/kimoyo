use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;

use super::mp4::{self, Edit, Movie, Sample, Track};
use super::mpeg_frames::{self, Frame};
use super::mpegps::{self, Piece};
use super::mpegts::{self, Framing, Unit};
use super::synth::{self, Entry, Spec, Timed};

const CLOCK: u32 = 90_000;
const PEEK: usize = 1 << 16;

pub trait ReadSeek: Read + Seek + Send {}

impl<T: Read + Seek + Send> ReadSeek for T {}

#[derive(Debug)]
pub enum Source {
    Ts {
        framing: Framing,
        pid: u16,
        units: Arc<[Unit]>,
        length: u64,
    },
    Ps {
        pieces: Arc<[Piece]>,
        length: u64,
    },
    Dv {
        format: super::dv::Format,
        channels: usize,
        frames: Arc<[super::dv::audio::Frame]>,
        length: u64,
    },
    Ogg {
        pieces: Arc<[Piece]>,
        length: u64,
    },
    Memory(Arc<[u8]>),
}

impl Source {
    pub fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        Ok(match self {
            Self::Ts {
                framing,
                pid,
                units,
                length,
            } => Box::new(mpegts::View::open(
                path,
                *framing,
                *pid,
                units.clone(),
                *length,
            )?),
            Self::Ps { pieces, length } | Self::Ogg { pieces, length } => {
                Box::new(mpegps::View::open(path, pieces.clone(), *length)?)
            }
            Self::Dv {
                format,
                channels,
                frames,
                length,
            } => Box::new(super::dv::audio::View::open(
                path,
                *format,
                *channels,
                frames.clone(),
                *length,
            )?),
            Self::Memory(data) => Box::new(super::gif_movie::cursor(data)),
        })
    }

    fn marks(&self) -> Vec<(u64, Option<u64>)> {
        match self {
            Self::Ts { units, .. } => units
                .iter()
                .map(|unit| (unit.vpos, unit.times.pts))
                .collect(),
            Self::Ps { pieces, .. } | Self::Ogg { pieces, .. } => pieces
                .iter()
                .map(|piece| (piece.vpos, piece.times.pts))
                .collect(),
            Self::Dv { frames, .. } => frames
                .iter()
                .map(|frame| (frame.virtual_start, None))
                .collect(),
            Self::Memory(_) => vec![(0, None)],
        }
    }

    fn random_access(&self) -> Vec<bool> {
        match self {
            Self::Ts { units, .. } => units.iter().map(|unit| unit.random_access).collect(),
            Self::Ps { pieces, .. } | Self::Ogg { pieces, .. } => vec![false; pieces.len()],
            Self::Dv { frames, .. } => vec![true; frames.len()],
            Self::Memory(_) => vec![true],
        }
    }

    fn length(&self) -> u64 {
        match self {
            Self::Ts { length, .. }
            | Self::Ps { length, .. }
            | Self::Dv { length, .. }
            | Self::Ogg { length, .. } => *length,
            Self::Memory(data) => data.len() as u64,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Codec {
    MpegVideo,
    H264,
    Hevc,
    MpegAudio,
    Aac,
    Ac3,
    Eac3,
    Lpcm([u8; 3]),
}

fn peek(path: &Path, source: &Source, offset: u64, length: usize) -> io::Result<Vec<u8>> {
    let mut reader = source.open(path)?;
    reader.seek(SeekFrom::Start(offset))?;
    let mut out = Vec::with_capacity(length);
    reader.take(length as u64).read_to_end(&mut out)?;
    Ok(out)
}

fn sniff_audio(head: &[u8]) -> Option<Codec> {
    for at in 0..head.len().saturating_sub(8) {
        let window = &head[at..];
        if window.starts_with(&super::ac3::SYNC) {
            return match super::ac3::stream_info(window) {
                Some((_, true)) => Some(Codec::Eac3),
                Some((_, false)) => Some(Codec::Ac3),
                None => continue,
            };
        }
        if mpeg_frames::adts(window).is_some() {
            return Some(Codec::Aac);
        }
        if let Some(frame) = mpeg_frames::mpeg_audio(window) {
            if window.len() < frame.length + 4
                || mpeg_frames::mpeg_audio(&window[frame.length..]).is_some()
            {
                return Some(Codec::MpegAudio);
            }
        }
    }
    None
}

fn ts_codec(stream: &mpegts::Elementary) -> Option<Codec> {
    let tagged = |tag: u8| stream.descriptors.iter().any(|(found, _)| *found == tag);
    let registered = |name: &[u8]| {
        stream
            .descriptors
            .iter()
            .any(|(tag, body)| *tag == 5 && body.as_slice() == name)
    };
    match stream.stream_type {
        0x01 | 0x02 => Some(Codec::MpegVideo),
        0x1b => Some(Codec::H264),
        0x24 => Some(Codec::Hevc),
        0x03 | 0x04 => Some(Codec::MpegAudio),
        0x0f => Some(Codec::Aac),
        0x81 => Some(Codec::Ac3),
        0x84 | 0x87 => Some(Codec::Eac3),
        0x06 if tagged(0x6a) || registered(b"AC-3") => Some(Codec::Ac3),
        0x06 if tagged(0x7a) || registered(b"EAC3") => Some(Codec::Eac3),
        _ => None,
    }
}

fn is_video(codec: Codec) -> bool {
    matches!(codec, Codec::MpegVideo | Codec::H264 | Codec::Hevc)
}

struct Input {
    source: Source,
    codec: Codec,
    id: u32,
    label: &'static str,
}

fn label(codec: Codec) -> &'static str {
    match codec {
        Codec::MpegVideo => "MPEG video",
        Codec::H264 => "H.264",
        Codec::Hevc => "HEVC",
        Codec::MpegAudio => "MPEG audio",
        Codec::Aac => "AAC",
        Codec::Ac3 => "AC-3",
        Codec::Eac3 => "E-AC-3",
        Codec::Lpcm(_) => "LPCM",
    }
}

struct Built {
    track: Track,
    first: Option<i64>,
}

fn times_for(marks: &[(u64, Option<u64>)], starts: &[u64]) -> Vec<Option<i64>> {
    mpeg_frames::unwrap(&mpeg_frames::assign(marks, starts))
}

fn edit_for(first: i64, start: i64, delay: i64, total: u64, timescale: u32) -> Edit {
    let empty = mp4::scale((first - start).max(0) as u64, timescale, 1000);
    Edit {
        empty,
        media_time: delay,
        duration: (delay > 0).then(|| mp4::scale(total, timescale, 1000)),
    }
}

fn video_track(path: &Path, input: Input) -> Result<Option<Built>> {
    let marks = input.source.marks();
    let mut frames: Vec<(u64, u32, u64, bool)> = Vec::new();
    if input.codec == Codec::MpegVideo {
        let mut reader = input.source.open(path)?;
        for picture in mpeg_frames::mpeg_video_units(&mut reader)? {
            frames.push((
                picture.offset,
                picture.size,
                picture.header_at,
                picture.intra,
            ));
        }
    } else {
        let length = input.source.length();
        let flags = input.source.random_access();
        let flagged = flags.iter().any(|flag| *flag);
        for (index, (vpos, _)) in marks.iter().enumerate() {
            let end = marks.get(index + 1).map_or(length, |next| next.0);
            if end > *vpos {
                frames.push((*vpos, (end - vpos) as u32, *vpos, flags[index] || !flagged));
            }
        }
    }
    let Some(&(first_offset, first_size, _, _)) = frames.first() else {
        return Ok(None);
    };
    let head = peek(
        path,
        &input.source,
        first_offset,
        (first_size as usize).max(PEEK),
    )?;
    let (codec, width, height, frame_rate) = match input.codec {
        Codec::MpegVideo => {
            let Some(info) = filmcraft_mpeg2v::probe(&head) else {
                return Ok(None);
            };
            (
                if info.mpeg2 { *b"mp2v" } else { *b"mp1v" },
                info.width,
                info.height,
                info.frame_rate,
            )
        }
        Codec::H264 => {
            let (width, height) = super::h264::annex_b_size(&head).unwrap_or((0, 0));
            (*b"avc1", width as u32, height as u32, None)
        }
        _ => {
            let (width, height) = super::codecs::hevc_annex_b_size(&head).unwrap_or((0, 0));
            (*b"hvc1", width, height, None)
        }
    };
    let fallback = frame_rate.filter(|(numerator, _)| *numerator > 0).map_or(
        3600,
        |(numerator, denominator)| {
            (u64::from(CLOCK) * u64::from(denominator) / u64::from(numerator)).max(1) as u32
        },
    );
    let starts: Vec<u64> = frames.iter().map(|frame| frame.2).collect();
    let times = times_for(&marks, &starts);
    let complete = times.iter().all(Option::is_some);
    let first = times.iter().flatten().copied().min();
    let timed: Vec<Timed> = frames
        .iter()
        .enumerate()
        .map(|(index, &(offset, size, _, intra))| Timed {
            pts: if complete {
                times[index].unwrap_or_default()
            } else {
                index as i64 * i64::from(fallback)
            },
            offset,
            size,
            sync: intra,
            duration: Some(fallback),
        })
        .collect();
    let (samples, sample_first, delay) = synth::samples(&timed, fallback);
    let total: u64 = samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum();
    let first = first.unwrap_or(sample_first);
    let mut track = synth::track(Spec {
        id: input.id,
        timescale: CLOCK,
        entry: Entry::Video {
            codec,
            width: width.min(65_535) as u16,
            height: height.min(65_535) as u16,
            config: None,
        },
        samples,
        edit: edit_for(first, first, delay, total, CLOCK),
        language: String::new(),
        source_codec: input.label.to_owned(),
        copyable: false,
        pcm_frame: None,
    });
    track.scattered = Some(Arc::new(input.source));
    Ok(Some(Built {
        track,
        first: Some(first),
    }))
}

fn dac3(frame: &[u8]) -> Option<Vec<u8>> {
    let fscod = frame.get(4)? >> 6;
    let frmsizecod = frame[4] & 0x3f;
    let bsid = frame.get(5)? >> 3;
    let bsmod = frame[5] & 7;
    let (acmod, lfeon) = ac3_layout(frame)?;
    let packed: u32 = u32::from(fscod) << 22
        | u32::from(bsid) << 17
        | u32::from(bsmod) << 14
        | u32::from(acmod) << 11
        | u32::from(lfeon) << 10
        | u32::from(frmsizecod >> 1) << 5;
    Some(packed.to_be_bytes()[1..].to_vec())
}

fn ac3_channels(acmod: u8, lfeon: u8) -> u16 {
    [2u16, 1, 2, 3, 3, 4, 4, 5][usize::from(acmod & 7)] + u16::from(lfeon)
}

fn ac3_layout(frame: &[u8]) -> Option<(u8, u8)> {
    let acmod = frame.get(6)? >> 5;
    let mut bit = 3u32;
    if acmod & 1 != 0 && acmod != 1 {
        bit += 2;
    }
    if acmod & 4 != 0 {
        bit += 2;
    }
    if acmod == 2 {
        bit += 2;
    }
    let word = u16::from_be_bytes([frame[6], *frame.get(7)?]);
    Some((acmod, ((word >> (15 - bit)) & 1) as u8))
}

fn eac3_layout(frame: &[u8]) -> Option<(u8, u8)> {
    let byte = *frame.get(4)?;
    Some(((byte >> 1) & 7, byte & 1))
}

fn dec3(frame: &[u8], frames_per_second: f64) -> Option<Vec<u8>> {
    let size = (usize::from(u16::from_be_bytes([*frame.get(2)?, *frame.get(3)?]) & 0x07ff) + 1) * 2;
    let fscod = frame.get(4)? >> 6;
    let (acmod, lfeon) = eac3_layout(frame)?;
    let bsid = frame.get(5)? >> 3;
    let data_rate = ((size as f64 * 8.0 * frames_per_second / 1000.0).round() as u16).min(0x1fff);
    let mut out = (data_rate << 3).to_be_bytes().to_vec();
    let substream: u32 = u32::from(fscod) << 22
        | u32::from(bsid) << 17
        | u32::from(acmod) << 9
        | u32::from(lfeon) << 8;
    out.extend_from_slice(&substream.to_be_bytes()[1..]);
    Some(out)
}

fn audio_track(path: &Path, input: Input) -> Result<Option<Built>> {
    let mut reader = input.source.open(path)?;
    let codec = input.codec;
    let frames: Vec<Frame> = match codec {
        Codec::Lpcm(_) => Vec::new(),
        _ => mpeg_frames::split(
            &mut reader,
            |data| match codec {
                Codec::MpegAudio => mpeg_frames::mpeg_audio(data).map(|frame| (frame.length, 0)),
                Codec::Aac => mpeg_frames::adts(data).map(|frame| (frame.length, frame.header)),
                _ => data
                    .starts_with(&super::ac3::SYNC)
                    .then(|| super::ac3::frame_len(data))
                    .flatten()
                    .map(|length| (length, 0)),
            },
            16,
        )?,
    };
    let marks = input.source.marks();
    let mut layer_label = input.label;
    let (entry, rate, pcm_frame, samples) = if let Codec::Lpcm(info) = codec {
        let bits = info[1] >> 6;
        if bits != 0 {
            return Ok(None);
        }
        let rate = if (info[1] >> 4) & 3 == 1 {
            96_000
        } else {
            48_000
        };
        let channels = u16::from(info[1] & 7) + 1;
        let frame = u32::from(channels) * 2;
        let length = input.source.length();
        let samples: Vec<Sample> = marks
            .iter()
            .enumerate()
            .filter_map(|(index, (vpos, _))| {
                let end = marks.get(index + 1).map_or(length, |next| next.0);
                let size = ((end - vpos) as u32 / frame) * frame;
                (size > 0).then_some(Sample {
                    offset: *vpos,
                    size,
                    duration: size / frame,
                    cts: 0,
                    sync: true,
                })
            })
            .collect();
        (
            Entry::Audio {
                codec: *b"twos",
                channels,
                rate,
                bits: 16,
                config: None,
            },
            rate,
            Some(frame),
            samples,
        )
    } else {
        let Some(first) = frames.first() else {
            return Ok(None);
        };
        let head = peek(path, &input.source, first.offset, first.size as usize)?;
        let (entry, per_frame, rate) = match codec {
            Codec::MpegAudio => {
                let Some(info) = mpeg_frames::mpeg_audio(&head) else {
                    return Ok(None);
                };
                let object = if info.mpeg1 { 0x6b } else { 0x69 };
                layer_label = ["MP1", "MP2", "MP3"][usize::from(info.layer - 1)];
                (
                    Entry::Audio {
                        codec: *b"mp4a",
                        channels: info.channels,
                        rate: info.rate,
                        bits: 16,
                        config: Some((*b"esds", synth::esds(object, 5, &[]))),
                    },
                    info.samples,
                    info.rate,
                )
            }
            Codec::Aac => {
                let Some(info) = mpeg_frames::adts(&head) else {
                    return Ok(None);
                };
                (
                    Entry::Audio {
                        codec: *b"mp4a",
                        channels: u16::from(info.channels.max(1)),
                        rate: info.rate(),
                        bits: 16,
                        config: Some((
                            *b"esds",
                            synth::esds(0x40, 5, &info.audio_specific_config()),
                        )),
                    },
                    1024,
                    info.rate(),
                )
            }
            _ => {
                let Some((rate, eac3)) = super::ac3::stream_info(&head) else {
                    return Ok(None);
                };
                let per_frame = if eac3 {
                    match (head.get(4).map_or(3, |byte| (byte >> 4) & 3), head[4] >> 6) {
                        (_, 3) => 1536,
                        (blocks, _) => [256, 512, 768, 1536][usize::from(blocks)],
                    }
                } else {
                    1536
                };
                let config = if eac3 {
                    dec3(&head, f64::from(rate) / f64::from(per_frame)).map(|body| (*b"dec3", body))
                } else {
                    dac3(&head).map(|body| (*b"dac3", body))
                };
                let (acmod, lfeon) = if eac3 {
                    eac3_layout(&head)
                } else {
                    ac3_layout(&head)
                }
                .unwrap_or((2, 0));
                (
                    Entry::Audio {
                        codec: if eac3 { *b"ec-3" } else { *b"ac-3" },
                        channels: ac3_channels(acmod, lfeon),
                        rate,
                        bits: 16,
                        config,
                    },
                    per_frame,
                    rate,
                )
            }
        };
        let samples = frames
            .iter()
            .map(|frame| Sample {
                offset: frame.offset + u64::from(frame.header),
                size: frame.size - frame.header,
                duration: per_frame,
                cts: 0,
                sync: true,
            })
            .collect();
        (entry, rate, None, samples)
    };
    let starts: Vec<u64> = samples
        .iter()
        .map(|sample: &Sample| sample.offset)
        .collect();
    let first = times_for(&marks, &starts).into_iter().flatten().next();
    let mut track = synth::track(Spec {
        id: input.id,
        timescale: rate.max(1),
        entry,
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: layer_label.to_owned(),
        copyable: false,
        pcm_frame,
    });
    track.scattered = Some(Arc::new(input.source));
    Ok(Some(Built { track, first }))
}

fn assemble(path: &Path, container: &'static str, inputs: Vec<Input>, size: u64) -> Result<Movie> {
    let mut built = Vec::new();
    for input in inputs {
        let video = is_video(input.codec);
        let result = if video {
            video_track(path, input)?
        } else {
            audio_track(path, input)?
        };
        built.extend(result);
    }
    let start = built
        .iter()
        .filter_map(|item| item.first)
        .min()
        .unwrap_or(0);
    let mut tracks = Vec::new();
    let mut longest = 0f64;
    for item in built {
        let mut track = item.track;
        let first = item.first.unwrap_or(start);
        let empty = mp4::scale((first - start).max(0) as u64, CLOCK, 1000);
        track.edit.empty = empty;
        let total: u64 = track
            .samples
            .iter()
            .map(|sample| u64::from(sample.duration))
            .sum();
        longest = longest.max(empty as f64 / 1000.0 + total as f64 / f64::from(track.timescale));
        tracks.push(track);
    }
    if tracks.iter().all(|track| track.samples.is_empty()) {
        return Err(crate::spec::unsupported(format!(
            "{} holds no video or audio Kimoyo can read",
            path.display()
        )));
    }
    Ok(synth::movie(
        container,
        tracks,
        1000,
        (longest * 1000.0).round() as u64,
        0,
        size,
    ))
}

pub fn read_ts(path: &Path) -> Result<Movie> {
    let scan = mpegts::scan(path)?;
    if scan.scrambled && scan.pids.values().all(|index| index.units.is_empty()) {
        return Err(crate::spec::unsupported(format!(
            "{} is scrambled (encrypted) and cannot be read",
            path.display()
        )));
    }
    let size = std::fs::metadata(path)?.len();
    let program = scan
        .programs
        .iter()
        .find(|program| {
            program
                .streams
                .iter()
                .any(|stream| ts_codec(stream).is_some_and(is_video))
        })
        .or_else(|| scan.programs.first())
        .ok_or_else(|| {
            crate::spec::unsupported(format!("{} has no program table (PAT/PMT)", path.display()))
        })?;
    let mut inputs = Vec::new();
    let mut video_taken = false;
    for stream in &program.streams {
        let Some(index) = scan
            .pids
            .get(&stream.pid)
            .filter(|index| !index.units.is_empty())
        else {
            continue;
        };
        let source = Source::Ts {
            framing: scan.framing,
            pid: stream.pid,
            units: index.units.clone().into(),
            length: index.length,
        };
        let codec = match ts_codec(stream) {
            Some(codec) => codec,
            None if index
                .stream_id
                .is_some_and(|id| (0xc0..=0xdf).contains(&id) || id == 0xbd) =>
            {
                let head = peek(path, &source, 0, 4096)?;
                let Some(codec) = sniff_audio(&head) else {
                    continue;
                };
                codec
            }
            None => continue,
        };
        if is_video(codec) {
            if video_taken {
                continue;
            }
            video_taken = true;
        }
        inputs.push(Input {
            source,
            codec,
            id: u32::from(stream.pid),
            label: label(codec),
        });
    }
    assemble(path, "MPEG-TS", inputs, size)
}

pub fn read_ps(path: &Path) -> Result<Movie> {
    let scan = mpegps::scan(path)?;
    let size = std::fs::metadata(path)?.len();
    let mut inputs = Vec::new();
    let mut video_taken = false;
    for key in &scan.order {
        let index = &scan.streams[key];
        let source = Source::Ps {
            pieces: index.pieces.clone().into(),
            length: index.length,
        };
        let codec = match (key.stream_id, key.sub_id) {
            (0xe0..=0xef, _) => {
                let head = peek(path, &source, 0, 4096)?;
                if !head.windows(4).any(|code| code == [0, 0, 1, 0xb3]) {
                    continue;
                }
                Codec::MpegVideo
            }
            (0xc0..=0xdf, _) => Codec::MpegAudio,
            (_, Some(0x80..=0x87)) => {
                let head = peek(path, &source, 0, 4096)?;
                sniff_audio(&head).unwrap_or(Codec::Ac3)
            }
            (_, Some(0xa0..=0xa7)) => match index.lpcm {
                Some(info) => Codec::Lpcm(info),
                None => continue,
            },
            _ => continue,
        };
        if is_video(codec) {
            if video_taken {
                continue;
            }
            video_taken = true;
        }
        let id = u32::from(key.stream_id) << 8 | u32::from(key.sub_id.unwrap_or(0));
        inputs.push(Input {
            source,
            codec,
            id,
            label: label(codec),
        });
    }
    assemble(path, "MPEG-PS", inputs, size)
}
