use std::fs::File;
use std::io::{BufReader, Read as _, Seek as _, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};

use super::mp4::{Edit, Movie, Sample};
use super::synth::{self, Entry, Spec};

const LIST_MAX: u32 = 16 << 20;

pub fn is_avi(head: &[u8]) -> bool {
    head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"AVI "
}

fn bad(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

fn le16(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 2).map_or(0, |bytes| {
        u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
    })
}

fn le32(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |bytes| {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    })
}

fn chunks(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= data.len() {
        let mut kind = [0u8; 4];
        kind.copy_from_slice(&data[at..at + 4]);
        let size = le32(data, at + 4) as usize;
        let end = (at + 8).saturating_add(size).min(data.len());
        out.push((kind, &data[at + 8..end]));
        at = end + (size & 1);
    }
    out
}

#[derive(Default)]
struct Stream {
    kind: [u8; 4],
    handler: [u8; 4],
    scale: u32,
    rate: u32,
    sample_size: u32,
    format: Vec<u8>,
    frames: Vec<(u64, u32, u64)>,
    clock: u64,
}

fn stream_index(id: [u8; 4]) -> Option<usize> {
    let tens = (id[0] as char).to_digit(10)?;
    let ones = (id[1] as char).to_digit(10)?;
    Some((tens * 10 + ones) as usize)
}

fn scan_movi(
    file: &mut BufReader<File>,
    start: u64,
    end: u64,
    streams: &mut [Stream],
) -> Result<()> {
    let mut position = start;
    let mut header = [0u8; 12];
    while position + 8 <= end {
        file.seek(SeekFrom::Start(position))?;
        if file.read_exact(&mut header[..8]).is_err() {
            break;
        }
        let mut id = [0u8; 4];
        id.copy_from_slice(&header[..4]);
        let size = u64::from(le32(&header, 4));
        if &id == b"LIST" {
            file.read_exact(&mut header[8..12])?;
            scan_movi(file, position + 12, (position + 8 + size).min(end), streams)?;
        } else if position + 8 + size > end {
            break;
        } else if let Some(stream) = stream_index(id).and_then(|index| streams.get_mut(index)) {
            let duration = if stream.kind == *b"auds" && stream.sample_size > 0 {
                size / u64::from(stream.sample_size.max(1))
            } else {
                1
            };
            if size > 0 {
                stream
                    .frames
                    .push((position + 8, size as u32, stream.clock));
            }
            stream.clock += duration;
        }
        position += 8 + size + (size & 1);
    }
    Ok(())
}

fn keyframes(index: &[u8], movi: u64, streams: &[Stream]) -> Vec<Vec<u64>> {
    let mut keys = vec![Vec::new(); streams.len()];
    let entries = index.as_chunks::<16>().0;
    let absolute = entries
        .iter()
        .find(|entry| le32(entry.as_slice(), 12) > 0)
        .is_some_and(|entry| u64::from(le32(entry.as_slice(), 8)) >= movi);
    for entry in entries {
        let mut id = [0u8; 4];
        id.copy_from_slice(&entry[..4]);
        if le32(entry.as_slice(), 4) & 0x10 == 0 {
            continue;
        }
        if let Some(number) = stream_index(id).filter(|number| *number < streams.len()) {
            let offset = u64::from(le32(entry.as_slice(), 8));
            let data = if absolute {
                offset + 8
            } else {
                movi + offset + 8
            };
            keys[number].push(data);
        }
    }
    for list in &mut keys {
        list.sort_unstable();
    }
    keys
}

fn dv_lines(file: &mut BufReader<File>, offset: Option<u64>) -> u16 {
    let mut header = [0u8; 4];
    let read = offset.is_some_and(|offset| {
        file.seek(SeekFrom::Start(offset)).is_ok() && file.read_exact(&mut header).is_ok()
    });
    if read && header[3] & 0x80 != 0 {
        576
    } else {
        480
    }
}

pub(super) fn fourcc_codec(tag: [u8; 4]) -> [u8; 4] {
    let upper: [u8; 4] = tag.map(|byte| byte.to_ascii_uppercase());
    match &upper {
        b"H264" | b"X264" | b"AVC1" | b"DAVC" => *b"avc1",
        b"HEVC" | b"H265" | b"HVC1" => *b"hvc1",
        b"AV01" => *b"av01",
        b"XVID" | b"DIVX" | b"DX50" | b"FMP4" | b"MP4V" | b"M4S2" => *b"mp4v",
        b"MJPG" => *b"jpeg",
        b"VP80" => *b"vp08",
        b"VP90" => *b"vp09",
        b"DVSD" | b"DV25" | b"DV50" | b"CDVC" | b"DVCS" | b"DVSL" => *b"dvsd",
        b"DVHD" | b"DVH1" => *b"dvh1",
        b"V210" => *b"v210",
        b"UYVY" | b"2VUY" | b"HDYC" => *b"2vuy",
        b"FFV1" => *b"FFV1",
        b"MPNG" | b"PNG " => *b"png ",
        b"CVID" => *b"cvid",
        b"CRAM" | b"MSVC" | b"WHAM" => *b"cram",
        b"MRLE" | b"RLE " | [1 | 2, 0, 0, 0] => *b"mrle",
        code if super::lossless::is_ut_video(*code)
            || super::lossless::is_other_ut_video(*code) =>
        {
            upper
        }
        _ => upper.map(|byte| byte.to_ascii_lowercase()),
    }
}

pub(super) fn bitmap_config(codec: [u8; 4], format: &[u8]) -> Option<([u8; 4], Vec<u8>)> {
    if super::retro::is_retro(codec) {
        return Some((*b"bmih", format.to_vec()));
    }
    let end = (le32(format, 0) as usize).clamp(40, format.len().max(40));
    let extra = format.get(40..end).filter(|extra| !extra.is_empty())?;
    match &codec {
        b"mp4v" if extra.starts_with(&[0, 0, 1]) => Some((*b"esds", synth::esds(0x20, 4, extra))),
        b"FFV1" => Some((*b"glbl", extra.to_vec())),
        code if super::lossless::is_ut_video(*code) => Some((*b"glbl", extra.to_vec())),
        _ => None,
    }
}

fn video_entry(stream: &Stream, dv_height: Option<u16>) -> (Entry, String) {
    if let Some(height) = dv_height {
        return (
            Entry::Video {
                codec: *b"dvsd",
                width: 720,
                height,
                config: None,
            },
            "DV".to_owned(),
        );
    }
    let width = le32(&stream.format, 4).min(65_535) as u16;
    let height = (le32(&stream.format, 8) as i32).unsigned_abs().min(65_535) as u16;
    let mut tag = [0u8; 4];
    if let Some(bytes) = stream.format.get(16..20) {
        tag.copy_from_slice(bytes);
    }
    if tag == [0; 4] {
        tag = stream.handler;
    }
    let codec = fourcc_codec(tag);
    let label = String::from_utf8_lossy(&tag).trim().to_owned();
    let config = bitmap_config(codec, &stream.format);
    (
        Entry::Video {
            codec,
            width,
            height,
            config,
        },
        label,
    )
}

fn audio_entry(stream: &Stream) -> (Entry, String, u32, Option<u32>) {
    let format = &stream.format;
    let tag = le16(format, 0);
    let channels = le16(format, 2).clamp(1, 255) as u16;
    let rate = le32(format, 4).max(1);
    let align = le16(format, 12);
    let bits = le16(format, 14);
    let (codec, name) = match tag {
        0x55 => (*b".mp3", "MP3"),
        0xFF | 0x1600 | 0x706D => (*b"mp4a", "AAC"),
        0x2000 => (*b"ac-3", "AC-3"),
        0x1 if bits == 16 => (*b"sowt", "PCM"),
        0x1 | 0x3 => (*b"lpcm", "PCM"),
        _ => (*b"    ", "unknown"),
    };
    let pcm = (codec == *b"sowt").then_some(align.max(1));
    (
        Entry::Audio {
            codec,
            channels,
            rate,
            bits: 16,
            config: None,
        },
        format!("{name} (format tag 0x{tag:04x})"),
        rate,
        pcm,
    )
}

pub fn read(path: &Path) -> Result<Movie> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut file = BufReader::with_capacity(1 << 16, file);
    let mut streams: Vec<Stream> = Vec::new();
    let mut movi = None;
    let mut index = Vec::new();
    let mut position = 12u64;
    let mut riff_end = {
        let mut head = [0u8; 12];
        file.read_exact(&mut head)
            .map_err(|_| bad(format!("{} is not an AVI file", path.display())))?;
        if !is_avi(&head) {
            return Err(bad(format!("{} is not an AVI file", path.display())));
        }
        (8 + u64::from(le32(&head, 4))).min(size)
    };
    let mut header = [0u8; 12];
    loop {
        if position + 8 > riff_end {
            if riff_end + 12 > size {
                break;
            }
            file.seek(SeekFrom::Start(riff_end))?;
            file.read_exact(&mut header)?;
            if &header[..4] != b"RIFF" || &header[8..12] != b"AVIX" {
                break;
            }
            position = riff_end + 12;
            riff_end = (riff_end + 8 + u64::from(le32(&header, 4))).min(size);
            continue;
        }
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut header[..8])?;
        let chunk_size = le32(&header, 4);
        let body = position + 8;
        if &header[..4] == b"LIST" {
            file.read_exact(&mut header[8..12])?;
            let list: [u8; 4] = [header[8], header[9], header[10], header[11]];
            if &list == b"movi" {
                let end = (body + u64::from(chunk_size)).min(size);
                if movi.is_none() {
                    movi = Some(body);
                }
                scan_movi(&mut file, body + 4, end, &mut streams)?;
            } else if &list == b"hdrl" && chunk_size <= LIST_MAX {
                let mut data = vec![0u8; chunk_size.saturating_sub(4) as usize];
                file.read_exact(&mut data)
                    .map_err(|_| bad("the AVI header is truncated"))?;
                for (kind, list) in chunks(&data) {
                    if &kind != b"LIST" || list.get(..4) != Some(b"strl".as_slice()) {
                        continue;
                    }
                    let mut stream = Stream::default();
                    for (kind, body) in chunks(&list[4..]) {
                        match &kind {
                            b"strh" => {
                                stream
                                    .kind
                                    .copy_from_slice(body.get(..4).unwrap_or(b"    "));
                                stream
                                    .handler
                                    .copy_from_slice(body.get(4..8).unwrap_or(b"    "));
                                stream.scale = le32(body, 20).max(1);
                                stream.rate = le32(body, 24).max(1);
                                stream.sample_size = le32(body, 44);
                            }
                            b"strf" => stream.format = body.to_vec(),
                            _ => {}
                        }
                    }
                    streams.push(stream);
                }
            }
        } else if &header[..4] == b"idx1" && chunk_size <= 256 << 20 {
            index = vec![0u8; chunk_size as usize];
            file.read_exact(&mut index)
                .map_err(|_| bad("the AVI index is truncated"))?;
        }
        position = body + u64::from(chunk_size) + u64::from(chunk_size & 1);
    }
    let movi = movi.ok_or_else(|| bad(format!("{} has no AVI media list", path.display())))?;
    if streams.is_empty() {
        return Err(bad(format!("{} has no AVI streams", path.display())));
    }
    let keys = keyframes(&index, movi, &streams);
    let mut tracks = Vec::new();
    let mut longest = 0f64;
    for (number, stream) in streams.iter().enumerate() {
        let interleaved_dv = stream.kind == *b"iavs";
        let video = stream.kind == *b"vids" || interleaved_dv;
        let audio = stream.kind == *b"auds";
        if !video && !audio {
            continue;
        }
        let dv_height = if interleaved_dv {
            Some(dv_lines(
                &mut file,
                stream.frames.first().map(|frame| frame.0),
            ))
        } else {
            None
        };
        let (entry, label, timescale, pcm) = if video {
            let (entry, label) = video_entry(stream, dv_height);
            (entry, label, stream.rate, None)
        } else {
            audio_entry(stream)
        };
        let known = &keys[number];
        let mut samples = Vec::with_capacity(stream.frames.len());
        for (position, &(offset, length, clock)) in stream.frames.iter().enumerate() {
            let next = stream
                .frames
                .get(position + 1)
                .map_or(clock + 1, |frame| frame.2);
            let ticks = next.saturating_sub(clock).max(1);
            let duration = if video {
                ticks * u64::from(stream.scale)
            } else if let Some(align) = pcm {
                u64::from(length / align.max(1))
            } else if stream.sample_size > 0 {
                ticks * u64::from(stream.scale) * u64::from(timescale) / u64::from(stream.rate)
            } else {
                u64::from(stream.scale) * u64::from(timescale) / u64::from(stream.rate)
            };
            samples.push(Sample {
                offset,
                size: length,
                duration: duration.clamp(1, u64::from(u32::MAX)) as u32,
                cts: 0,
                sync: !video || known.is_empty() || known.binary_search(&offset).is_ok(),
            });
        }
        let total: u64 = samples
            .iter()
            .map(|sample| u64::from(sample.duration))
            .sum();
        longest = longest.max(total as f64 / f64::from(timescale.max(1)));
        tracks.push(synth::track(Spec {
            id: number as u32 + 1,
            timescale: timescale.max(1),
            entry,
            samples,
            edit: Edit::default(),
            language: String::new(),
            source_codec: label,
            copyable: false,
            pcm_frame: pcm,
        }));
    }
    for stream in streams.iter().filter(|stream| stream.kind == *b"iavs") {
        let offsets: Vec<u64> = stream.frames.iter().map(|frame| frame.0).collect();
        let id = (streams.len() + tracks.len() + 1) as u32;
        tracks.extend(super::dv_movie::interleaved_audio(path, id, &offsets)?);
    }
    if tracks.iter().all(|track| track.samples.is_empty()) {
        return Err(bad(format!(
            "{} holds no media frames; it may be truncated",
            path.display()
        )));
    }
    Ok(synth::movie(
        "AVI",
        tracks,
        1000,
        (longest * 1000.0).round() as u64,
        0,
        size,
    ))
}
