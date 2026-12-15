use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use anyhow::{Context, Result};

use super::mp4::{Edit, Movie, Sample, Track};
use super::mpeg_movie::Source;
use super::mpegps::Piece;
use super::mpegts::Times;
use super::synth::{self, Entry, Spec};

const CAPTURE: &[u8; 4] = b"OggS";
const HEADER: usize = 27;
const RESYNC_WINDOW: usize = 1 << 16;
const HEADERS_KEPT: usize = 3;
const LEAD: usize = 2;

static CRC: LazyLock<[u32; 256]> = LazyLock::new(|| {
    let mut table = [0u32; 256];
    for (index, entry) in table.iter_mut().enumerate() {
        let mut value = (index as u32) << 24;
        for _ in 0..8 {
            value = if value & 0x8000_0000 == 0 {
                value << 1
            } else {
                (value << 1) ^ 0x04c1_1db7
            };
        }
        *entry = value;
    }
    table
});

pub fn is_ogg(head: &[u8]) -> bool {
    head.starts_with(CAPTURE)
}

fn checksum(header: &[u8], body: &[u8]) -> u32 {
    header
        .iter()
        .enumerate()
        .map(|(index, byte)| if (22..26).contains(&index) { 0 } else { *byte })
        .chain(body.iter().copied())
        .fold(0u32, |crc, byte| {
            (crc << 8) ^ CRC[usize::from((crc >> 24) as u8 ^ byte)]
        })
}

struct Page {
    serial: u32,
    sequence: u32,
    granule: i64,
    continued: bool,
    first: bool,
    lacing: Vec<u8>,
    body: u64,
    data: Vec<u8>,
}

struct Packet {
    pieces: Vec<(u64, u32)>,
    size: u32,
    granule: Option<i64>,
    lead: Vec<u8>,
    bytes: Option<Vec<u8>>,
}

#[derive(Default)]
struct Stream {
    packets: Vec<Packet>,
    partial: Option<Packet>,
    sequence: Option<u32>,
    headers: Vec<Vec<u8>>,
}

pub struct Scan {
    streams: HashMap<u32, Stream>,
    order: Vec<u32>,
    pub damaged: usize,
}

fn read_page(file: &mut BufReader<File>, at: u64, size: u64) -> Option<Page> {
    let mut header = [0u8; HEADER];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut header).ok()?;
    if &header[..4] != CAPTURE || header[4] != 0 {
        return None;
    }
    let mut lacing = vec![0u8; usize::from(header[26])];
    file.read_exact(&mut lacing).ok()?;
    let length: u64 = lacing.iter().map(|value| u64::from(*value)).sum();
    let body = at + (HEADER + lacing.len()) as u64;
    if body + length > size {
        return None;
    }
    let mut data = vec![0u8; length as usize];
    file.read_exact(&mut data).ok()?;
    let mut whole = header.to_vec();
    whole.extend_from_slice(&lacing);
    let stored = u32::from_le_bytes([header[22], header[23], header[24], header[25]]);
    if checksum(&whole, &data) != stored {
        return None;
    }
    Some(Page {
        serial: u32::from_le_bytes([header[14], header[15], header[16], header[17]]),
        sequence: u32::from_le_bytes([header[18], header[19], header[20], header[21]]),
        granule: i64::from_le_bytes(header[6..14].try_into().ok()?),
        continued: header[5] & 1 != 0,
        first: header[5] & 2 != 0,
        lacing,
        body,
        data,
    })
}

fn resync(file: &mut BufReader<File>, from: u64, size: u64) -> Option<u64> {
    let mut at = from;
    let mut window = vec![0u8; RESYNC_WINDOW + 3];
    while at < size {
        file.seek(SeekFrom::Start(at)).ok()?;
        let count = file
            .by_ref()
            .take(window.len() as u64)
            .read(&mut window)
            .ok()?;
        if count < 4 {
            return None;
        }
        if let Some(found) = window[..count].windows(4).position(|code| code == CAPTURE) {
            return Some(at + found as u64);
        }
        at += (count - 3) as u64;
    }
    None
}

fn add_page(stream: &mut Stream, page: &Page) {
    if stream
        .sequence
        .is_some_and(|last| page.sequence != last.wrapping_add(1))
    {
        stream.partial = None;
    }
    stream.sequence = Some(page.sequence);
    let mut skip_continuation = page.continued && stream.partial.is_none();
    if !page.continued {
        stream.partial = None;
    }
    let mut within = 0usize;
    let mut last_finished = None;
    let keep = stream.packets.len() < HEADERS_KEPT;
    for value in &page.lacing {
        let length = usize::from(*value);
        let segment = &page.data[within..within + length];
        let at = page.body + within as u64;
        within += length;
        if skip_continuation {
            if length < 255 {
                skip_continuation = false;
            }
            continue;
        }
        let packet = stream.partial.get_or_insert_with(|| Packet {
            pieces: Vec::new(),
            size: 0,
            granule: None,
            lead: Vec::new(),
            bytes: keep.then(Vec::new),
        });
        if length > 0 {
            packet.pieces.push((at, length as u32));
            packet.size += length as u32;
            let wanted = LEAD.saturating_sub(packet.lead.len()).min(segment.len());
            packet.lead.extend_from_slice(&segment[..wanted]);
            if let Some(bytes) = packet.bytes.as_mut() {
                bytes.extend_from_slice(segment);
            }
        }
        if length < 255 {
            if let Some(mut done) = stream.partial.take() {
                if let Some(bytes) = done.bytes.take() {
                    if stream.headers.len() < HEADERS_KEPT {
                        stream.headers.push(bytes);
                    }
                }
                stream.packets.push(done);
                last_finished = Some(stream.packets.len() - 1);
            }
        }
    }
    if page.granule >= 0 {
        if let Some(index) = last_finished {
            stream.packets[index].granule = Some(page.granule);
        }
    }
}

pub fn scan(path: &Path) -> Result<Scan> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut file = BufReader::with_capacity(1 << 16, file);
    let mut scan = Scan {
        streams: HashMap::new(),
        order: Vec::new(),
        damaged: 0,
    };
    let mut at = 0u64;
    while at < size {
        let Some(page) = read_page(&mut file, at, size) else {
            scan.damaged += 1;
            match resync(&mut file, at + 1, size) {
                Some(next) => {
                    at = next;
                    continue;
                }
                None => break,
            }
        };
        let length: u64 = page.lacing.iter().map(|value| u64::from(*value)).sum();
        at = page.body + length;
        if page.first && !scan.streams.contains_key(&page.serial) {
            scan.order.push(page.serial);
        }
        if let Some(stream) = scan.streams.get_mut(&page.serial) {
            add_page(stream, &page);
        } else if page.first {
            let mut stream = Stream::default();
            add_page(&mut stream, &page);
            scan.streams.insert(page.serial, stream);
        }
    }
    Ok(scan)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Theora,
    Vorbis,
    Opus,
}

fn kind(first: &[u8]) -> Option<Kind> {
    if first.starts_with(b"\x80theora") {
        Some(Kind::Theora)
    } else if first.starts_with(b"\x01vorbis") {
        Some(Kind::Vorbis)
    } else if first.starts_with(b"OpusHead") {
        Some(Kind::Opus)
    } else {
        None
    }
}

pub struct TheoraInfo {
    pub width: u32,
    pub height: u32,
    pub rate: (u32, u32),
    pub shift: u8,
    pub one_based: bool,
}

pub fn theora_info(ident: &[u8]) -> Option<TheoraInfo> {
    if ident.len() < 42 || !ident.starts_with(b"\x80theora") {
        return None;
    }
    let be = |range: std::ops::Range<usize>| {
        ident[range]
            .iter()
            .fold(0u32, |total, byte| (total << 8) | u32::from(*byte))
    };
    Some(TheoraInfo {
        width: be(14..17),
        height: be(17..20),
        rate: (be(22..26), be(26..30)),
        shift: ((ident[40] & 3) << 3) | (ident[41] >> 5),
        one_based: (ident[7], ident[8], ident[9]) >= (3, 2, 1),
    })
}

pub fn xiph_laced(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![(packets.len().saturating_sub(1)) as u8];
    for packet in &packets[..packets.len().saturating_sub(1)] {
        let mut length = packet.len();
        while length >= 255 {
            out.push(255);
            length -= 255;
        }
        out.push(length as u8);
    }
    for packet in packets {
        out.extend_from_slice(packet);
    }
    out
}

pub fn xiph_unlaced(data: &[u8]) -> Option<Vec<Vec<u8>>> {
    let count = usize::from(*data.first()?) + 1;
    let mut at = 1;
    let mut lengths = Vec::with_capacity(count);
    for _ in 1..count {
        let mut length = 0usize;
        loop {
            let byte = *data.get(at)?;
            at += 1;
            length += usize::from(byte);
            if byte < 255 {
                break;
            }
        }
        lengths.push(length);
    }
    let mut out = Vec::with_capacity(count);
    for length in lengths {
        out.push(data.get(at..at + length)?.to_vec());
        at += length;
    }
    out.push(data.get(at..)?.to_vec());
    Some(out)
}

fn scattered(packets: &[Packet]) -> (Arc<Source>, Vec<(u64, u32)>) {
    let mut pieces = Vec::new();
    let mut spans = Vec::with_capacity(packets.len());
    let mut vpos = 0u64;
    for packet in packets {
        spans.push((vpos, packet.size));
        for (fpos, length) in &packet.pieces {
            pieces.push(Piece {
                vpos,
                fpos: *fpos,
                length: *length,
                times: Times::default(),
            });
            vpos += u64::from(*length);
        }
    }
    (
        Arc::new(Source::Ogg {
            pieces: pieces.into(),
            length: vpos,
        }),
        spans,
    )
}

fn theora_track(id: u32, stream: &Stream) -> Option<(Track, u32, u64)> {
    let info = theora_info(stream.headers.first()?)?;
    let (rate, ticks) = info.rate;
    if rate == 0 || ticks == 0 || stream.packets.len() < 3 {
        return None;
    }
    let data = &stream.packets[3..];
    let mask = (1i64 << info.shift) - 1;
    let frame_of =
        |granule: i64| (granule >> info.shift) + (granule & mask) - i64::from(info.one_based);
    let start = data
        .iter()
        .enumerate()
        .find_map(|(index, packet)| {
            packet
                .granule
                .map(|granule| frame_of(granule) - index as i64)
        })
        .unwrap_or(0)
        .max(0);
    let (source, spans) = scattered(data);
    let samples: Vec<Sample> = spans
        .iter()
        .zip(data)
        .map(|((offset, size), packet)| Sample {
            offset: *offset,
            size: *size,
            duration: ticks,
            cts: 0,
            sync: packet.lead.first().is_some_and(|byte| byte & 0xc0 == 0),
        })
        .collect();
    let empty = (start as u64) * u64::from(ticks);
    let total = samples.len() as u64 * u64::from(ticks);
    let mut track = synth::track(Spec {
        id,
        timescale: rate,
        entry: Entry::Video {
            codec: *b"theo",
            width: info.width.min(65_535) as u16,
            height: info.height.min(65_535) as u16,
            config: Some((*b"glbl", xiph_laced(&stream.headers))),
        },
        samples,
        edit: Edit {
            empty,
            media_time: 0,
            duration: (empty > 0).then_some(total),
        },
        language: String::new(),
        source_codec: "Theora".to_owned(),
        copyable: false,
        pcm_frame: None,
    });
    track.scattered = Some(source);
    Some((track, rate, empty + total))
}

fn audio_track(id: u32, kind: Kind, stream: &Stream) -> Option<Track> {
    let head = stream.headers.first()?;
    let (skip, codec, rate, channels, config) = match kind {
        Kind::Vorbis => {
            let channels = u16::from(*head.get(11)?);
            let rate = u32::from_le_bytes(head.get(12..16)?.try_into().ok()?);
            (3, *b"vorb", rate, channels, None)
        }
        Kind::Opus => {
            let channels = u16::from(*head.get(9)?);
            let config = synth::dops(head)?;
            (2, *b"Opus", 48_000, channels, Some((*b"dOps", config)))
        }
        Kind::Theora => return None,
    };
    if rate == 0 || stream.packets.len() <= skip {
        return None;
    }
    let data = &stream.packets[skip..];
    let durations: Vec<u32> = match kind {
        Kind::Opus => data
            .iter()
            .map(|packet| super::matroska_out::opus_samples(&packet.lead) as u32)
            .collect(),
        _ => granule_durations(data),
    };
    let (source, spans) = scattered(data);
    let samples = spans
        .iter()
        .zip(durations)
        .map(|((offset, size), duration)| Sample {
            offset: *offset,
            size: *size,
            duration,
            cts: 0,
            sync: true,
        })
        .collect();
    let mut track = synth::track(Spec {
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
        edit: Edit::default(),
        language: String::new(),
        source_codec: if kind == Kind::Opus { "Opus" } else { "Vorbis" }.to_owned(),
        copyable: false,
        pcm_frame: None,
    });
    track.scattered = Some(source);
    Some(track)
}

fn granule_durations(packets: &[Packet]) -> Vec<u32> {
    let mut out = vec![0u32; packets.len()];
    let mut last = 0i64;
    let mut since = 0usize;
    for (index, packet) in packets.iter().enumerate() {
        let Some(granule) = packet.granule else {
            continue;
        };
        let span = (granule - last).max(0);
        let count = (index + 1 - since) as i64;
        for (offset, slot) in out[since..=index].iter_mut().enumerate() {
            let share = span / count + i64::from((offset as i64) < span % count);
            *slot = share.clamp(0, i64::from(u32::MAX)) as u32;
        }
        last = granule;
        since = index + 1;
    }
    out
}

pub fn read(path: &Path) -> Result<Movie> {
    let scan = scan(path)?;
    let size = std::fs::metadata(path)?.len();
    let mut video = None;
    let mut audio = None;
    for serial in &scan.order {
        let stream = &scan.streams[serial];
        match stream.headers.first().and_then(|first| kind(first)) {
            Some(Kind::Theora) if video.is_none() => video = Some(stream),
            Some(found @ (Kind::Vorbis | Kind::Opus)) if audio.is_none() => {
                audio = Some((found, stream));
            }
            _ => {}
        }
    }
    let (track, rate, duration) = video
        .and_then(|stream| theora_track(1, stream))
        .ok_or_else(|| {
            crate::spec::unsupported(format!(
                "{} holds no Theora video Kimoyo can read",
                path.display()
            ))
        })?;
    let mut tracks = vec![track];
    tracks.extend(audio.and_then(|(kind, stream)| audio_track(2, kind, stream)));
    Ok(synth::movie("Ogg", tracks, rate, duration, 0, size))
}
