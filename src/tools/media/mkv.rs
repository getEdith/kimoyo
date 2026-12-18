use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read as _, Seek as _, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};

use super::mp4::{self, Edit, Movie, Track};
use super::picture_format::{Chroma, ContentLight, HdrMetadata, MasteringDisplay, PictureFormat};
use super::synth::{self, Entry, Spec, Timed};

const EBML: u32 = 0x1A45_DFA3;
const DOC_TYPE: u32 = 0x4282;
const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const TIMESTAMP_SCALE: u32 = 0x2A_D7B1;
const DURATION: u32 = 0x4489;
const DATE_UTC: u32 = 0x4461;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TRACK_TYPE: u32 = 0x83;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const DEFAULT_DURATION: u32 = 0x23_E383;
const LANGUAGE: u32 = 0x22_B59C;
const VIDEO: u32 = 0xE0;
const PIXEL_WIDTH: u32 = 0xB0;
const PIXEL_HEIGHT: u32 = 0xBA;
const COLOUR_SPACE: u32 = 0x2E_B524;
const COLOUR: u32 = 0x55B0;
const MATRIX_COEFFICIENTS: u32 = 0x55B1;
const BITS_PER_CHANNEL: u32 = 0x55B2;
const CHROMA_SUBSAMPLING_HORZ: u32 = 0x55B3;
const CHROMA_SUBSAMPLING_VERT: u32 = 0x55B4;
const RANGE: u32 = 0x55B9;
const TRANSFER_CHARACTERISTICS: u32 = 0x55BA;
const PRIMARIES: u32 = 0x55BB;
const MAX_CLL: u32 = 0x55BC;
const MAX_FALL: u32 = 0x55BD;
const MASTERING_METADATA: u32 = 0x55D0;
const PRIMARY_R_CHROMATICITY_X: u32 = 0x55D1;
const LUMINANCE_MIN: u32 = 0x55DA;
const AUDIO: u32 = 0xE1;
const SAMPLING_FREQUENCY: u32 = 0xB5;
const CHANNELS: u32 = 0x9F;
const BIT_DEPTH: u32 = 0x6264;
const CONTENT_ENCODINGS: u32 = 0x6D80;
const CLUSTER: u32 = 0x1F43_B675;
const CLUSTER_TIMESTAMP: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const BLOCK_DURATION: u32 = 0x9B;
const REFERENCE_BLOCK: u32 = 0xFB;
const DISCARD_PADDING: u32 = 0x75A2;
const OPUS_RATE: u64 = 48_000;
const TOP_LEVEL: [u32; 8] = [
    CLUSTER,
    0x1C53_BB6B,
    0x1254_C367,
    0x1043_A770,
    0x1941_A469,
    0x114D_9B74,
    INFO,
    TRACKS,
];
const LEAF_MAX: u64 = 64 << 20;
const UNKNOWN: u64 = u64::MAX;

pub fn is_matroska(head: &[u8]) -> bool {
    head.starts_with(&EBML.to_be_bytes())
}

fn bad(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

struct Reader {
    file: BufReader<File>,
    position: u64,
    size: u64,
}

impl Reader {
    fn seek(&mut self, target: u64) -> Result<()> {
        let delta = target as i64 - self.position as i64;
        if delta != 0 {
            if (0..=1 << 16).contains(&delta) {
                self.file.seek_relative(delta)?;
            } else {
                self.file.seek(SeekFrom::Start(target))?;
            }
        }
        self.position = target;
        Ok(())
    }

    fn byte(&mut self) -> Result<u8> {
        let mut one = [0u8; 1];
        self.file
            .read_exact(&mut one)
            .map_err(|_| bad("the Matroska file is truncated"))?;
        self.position += 1;
        Ok(one[0])
    }

    fn bytes(&mut self, count: u64) -> Result<Vec<u8>> {
        if count > LEAF_MAX || self.position + count > self.size {
            return Err(bad("the Matroska file is truncated or damaged"));
        }
        let mut out = vec![0u8; count as usize];
        self.file
            .read_exact(&mut out)
            .map_err(|_| bad("the Matroska file is truncated"))?;
        self.position += count;
        Ok(out)
    }

    fn id(&mut self) -> Result<u32> {
        let first = self.byte()?;
        let length = first.leading_zeros() + 1;
        if length > 4 {
            return Err(bad("the Matroska file has a damaged element ID"));
        }
        let mut value = u32::from(first);
        for _ in 1..length {
            value = (value << 8) | u32::from(self.byte()?);
        }
        Ok(value)
    }

    fn size(&mut self) -> Result<u64> {
        let first = self.byte()?;
        let length = first.leading_zeros() + 1;
        if length > 8 {
            return Err(bad("the Matroska file has a damaged element size"));
        }
        let mask = if length == 8 { 0 } else { 0xffu8 >> length };
        let mut value = u64::from(first & mask);
        let mut all_ones = first & mask == mask;
        for _ in 1..length {
            let byte = self.byte()?;
            all_ones &= byte == 0xff;
            value = (value << 8) | u64::from(byte);
        }
        Ok(if all_ones { UNKNOWN } else { value })
    }

    fn header(&mut self) -> Result<(u32, u64, u64)> {
        let id = self.id()?;
        let size = self.size()?;
        Ok((id, size, self.position))
    }
}

fn uint(data: &[u8]) -> u64 {
    data.iter()
        .take(8)
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte))
}

fn signed(data: &[u8]) -> i64 {
    let shift = 64 - 8 * data.len().clamp(1, 8) as u32;
    ((uint(data) << shift) as i64) >> shift
}

fn float(data: &[u8]) -> Option<f64> {
    match data.len() {
        4 => Some(f64::from(f32::from_be_bytes(data.try_into().ok()?))),
        8 => Some(f64::from_be_bytes(data.try_into().ok()?)),
        _ => None,
    }
}

fn vint(data: &[u8], at: &mut usize) -> Option<(u64, usize)> {
    let first = *data.get(*at)?;
    let length = first.leading_zeros() as usize + 1;
    if length > 8 {
        return None;
    }
    let mask = if length == 8 { 0 } else { 0xffu8 >> length };
    let mut value = u64::from(first & mask);
    for index in 1..length {
        value = (value << 8) | u64::from(*data.get(*at + index)?);
    }
    *at += length;
    Some((value, length))
}

fn children(data: &[u8]) -> Vec<(u32, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let first = data[at];
        let length = first.leading_zeros() as usize + 1;
        if length > 4 || at + length > data.len() {
            break;
        }
        let id = data[at..at + length]
            .iter()
            .fold(0u32, |value, byte| (value << 8) | u32::from(*byte));
        at += length;
        let Some((size, _)) = vint(data, &mut at) else {
            break;
        };
        let end = at.saturating_add(size as usize).min(data.len());
        out.push((id, &data[at..end]));
        at = end;
    }
    out
}

#[derive(Default)]
struct TrackInfo {
    number: u64,
    kind: u64,
    codec: String,
    private: Vec<u8>,
    default_duration: Option<u64>,
    language: Option<String>,
    width: u64,
    height: u64,
    colour_space: Option<[u8; 4]>,
    colour: Option<PictureFormat>,
    rate: f64,
    channels: u64,
    bits: u64,
    encoded: bool,
    vp9: Option<Vec<u8>>,
}

fn parse_track(data: &[u8]) -> TrackInfo {
    let mut info = TrackInfo {
        rate: 8000.0,
        channels: 1,
        ..TrackInfo::default()
    };
    for (id, body) in children(data) {
        match id {
            TRACK_NUMBER => info.number = uint(body),
            TRACK_TYPE => info.kind = uint(body),
            CODEC_ID => {
                String::from_utf8_lossy(body)
                    .trim_end_matches('\0')
                    .clone_into(&mut info.codec);
            }
            CODEC_PRIVATE => info.private = body.to_vec(),
            DEFAULT_DURATION => info.default_duration = Some(uint(body)),
            LANGUAGE => {
                info.language = Some(
                    String::from_utf8_lossy(body)
                        .trim_end_matches('\0')
                        .to_owned(),
                );
            }
            CONTENT_ENCODINGS => info.encoded = true,
            VIDEO => {
                for (id, body) in children(body) {
                    match id {
                        PIXEL_WIDTH => info.width = uint(body),
                        PIXEL_HEIGHT => info.height = uint(body),
                        COLOUR_SPACE => info.colour_space = <[u8; 4]>::try_from(body).ok(),
                        COLOUR => info.colour = Some(matroska_colour(body)),
                        _ => {}
                    }
                }
            }
            AUDIO => {
                for (id, body) in children(body) {
                    match id {
                        SAMPLING_FREQUENCY => info.rate = float(body).unwrap_or(8000.0),
                        CHANNELS => info.channels = uint(body),
                        BIT_DEPTH => info.bits = uint(body),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    info
}

pub(super) fn matroska_colour(body: &[u8]) -> PictureFormat {
    let mut codes = [2u8; 3];
    let mut range = None;
    let mut depth = None;
    let mut subsampling = (None, None);
    let mut light = (None, None);
    let mut mastering = None;
    for (id, value) in children(body) {
        let number = uint(value);
        let code = number.min(255) as u8;
        match id {
            PRIMARIES => codes[0] = code,
            TRANSFER_CHARACTERISTICS => codes[1] = code,
            MATRIX_COEFFICIENTS => codes[2] = code,
            RANGE => {
                range = [None, Some(false), Some(true)]
                    .get(number as usize)
                    .copied()
                    .flatten();
            }
            BITS_PER_CHANNEL => depth = Some(code).filter(|bits| *bits > 0),
            CHROMA_SUBSAMPLING_HORZ => subsampling.0 = Some(number),
            CHROMA_SUBSAMPLING_VERT => subsampling.1 = Some(number),
            MAX_CLL => light.0 = u16::try_from(number).ok(),
            MAX_FALL => light.1 = u16::try_from(number).ok(),
            MASTERING_METADATA => mastering = mastering_metadata(value),
            _ => {}
        }
    }
    let chroma = match subsampling {
        (Some(1), Some(1)) => Some(Chroma::Yuv420),
        (Some(1), Some(0)) => Some(Chroma::Yuv422),
        (Some(0), Some(0)) => Some(Chroma::Yuv444),
        _ => None,
    };
    PictureFormat {
        bit_depth: depth,
        chroma,
        hdr_metadata: HdrMetadata {
            mastering,
            light: match light {
                (Some(max_cll), Some(max_fall)) => Some(ContentLight { max_cll, max_fall }),
                _ => None,
            },
        },
        ..PictureFormat::with_codes(codes[0], codes[1], codes[2], range)
    }
}

fn mastering_metadata(body: &[u8]) -> Option<MasteringDisplay> {
    let mut values = [None; 10];
    for (id, value) in children(body) {
        if let Some(slot) = id
            .checked_sub(PRIMARY_R_CHROMATICITY_X)
            .filter(|_| id <= LUMINANCE_MIN)
            .and_then(|index| values.get_mut(index as usize))
        {
            *slot = float(value);
        }
    }
    if values.iter().any(Option::is_none) {
        return None;
    }
    let [rx, ry, gx, gy, bx, by, wx, wy, max, min] = values.map(Option::unwrap_or_default);
    MasteringDisplay::from_values([[rx, ry], [gx, gy], [bx, by]], [wx, wy], max, min)
}

struct Block {
    track: u64,
    pts: i64,
    offset: u64,
    size: u32,
    key: bool,
    duration: Option<u64>,
    discard_ns: u64,
}

fn lace_sizes(head: &[u8], at: &mut usize, lacing: u8, total: u64) -> Option<Vec<u64>> {
    let count = usize::from(*head.get(*at)?) + 1;
    *at += 1;
    let mut sizes = Vec::with_capacity(count);
    match lacing {
        1 => {
            for _ in 1..count {
                let mut size = 0u64;
                loop {
                    let byte = *head.get(*at)?;
                    *at += 1;
                    size += u64::from(byte);
                    if byte != 255 {
                        break;
                    }
                }
                sizes.push(size);
            }
        }
        3 => {
            let (first, _) = vint(head, at)?;
            sizes.push(first);
            let mut previous = first as i64;
            for _ in 2..count {
                let (raw, length) = vint(head, at)?;
                let bias = (1i64 << (7 * length - 1)) - 1;
                previous += raw as i64 - bias;
                if previous < 0 {
                    return None;
                }
                sizes.push(previous as u64);
            }
        }
        _ => {
            let each = total.checked_sub(*at as u64)? / count as u64;
            sizes.extend(std::iter::repeat_n(each, count - 1));
        }
    }
    let used: u64 = sizes.iter().sum::<u64>() + *at as u64;
    sizes.push(total.checked_sub(used)?);
    Some(sizes)
}

#[derive(Clone, Copy)]
struct Meta {
    cluster: i64,
    simple: bool,
    reference: bool,
    duration: Option<u64>,
    discard_ns: u64,
}

fn read_block(
    reader: &mut Reader,
    (start, size): (u64, u64),
    meta: &Meta,
    defaults: &BTreeMap<u64, u64>,
    out: &mut Vec<Block>,
) -> Result<()> {
    let Meta {
        cluster,
        simple,
        reference,
        duration,
        discard_ns,
    } = *meta;
    reader.seek(start)?;
    let head = reader.bytes(size.min(4096))?;
    let damaged = || bad("the Matroska file has a damaged block");
    let mut at = 0;
    let (track, _) = vint(&head, &mut at).ok_or_else(damaged)?;
    let relative = i16::from_be_bytes([
        *head.get(at).ok_or_else(damaged)?,
        *head.get(at + 1).ok_or_else(damaged)?,
    ]);
    let flags = *head.get(at + 2).ok_or_else(damaged)?;
    at += 3;
    let key = if simple {
        flags & 0x80 != 0
    } else {
        !reference
    };
    let pts = cluster + i64::from(relative);
    let lacing = (flags >> 1) & 3;
    if lacing == 0 {
        out.push(Block {
            track,
            pts,
            offset: start + at as u64,
            size: (size - at as u64) as u32,
            key,
            duration,
            discard_ns,
        });
        return Ok(());
    }
    let sizes = lace_sizes(&head, &mut at, lacing, size).ok_or_else(damaged)?;
    let step = defaults.get(&track).copied().unwrap_or(0) as i64;
    let mut offset = start + at as u64;
    let last = sizes.len() - 1;
    for (index, length) in sizes.into_iter().enumerate() {
        out.push(Block {
            track,
            pts: pts + step * index as i64,
            offset,
            size: length as u32,
            key,
            duration: None,
            discard_ns: if index == last { discard_ns } else { 0 },
        });
        offset += length;
    }
    Ok(())
}

fn scan_cluster(
    reader: &mut Reader,
    end: u64,
    defaults: &BTreeMap<u64, u64>,
    blocks: &mut Vec<Block>,
) -> Result<()> {
    let mut cluster = 0i64;
    while reader.position + 2 <= end.min(reader.size) {
        let at = reader.position;
        let (id, size, data) = reader.header()?;
        if end == UNKNOWN && TOP_LEVEL.contains(&id) {
            reader.seek(at)?;
            return Ok(());
        }
        if size == UNKNOWN || data + size > reader.size {
            return Err(bad("the Matroska file is truncated"));
        }
        match id {
            CLUSTER_TIMESTAMP => cluster = uint(&reader.bytes(size)?) as i64,
            SIMPLE_BLOCK => read_block(
                reader,
                (data, size),
                &Meta {
                    cluster,
                    simple: true,
                    reference: false,
                    duration: None,
                    discard_ns: 0,
                },
                defaults,
                blocks,
            )?,
            BLOCK_GROUP => {
                let body = reader.bytes(size)?;
                let mut block = None;
                let mut reference = false;
                let mut duration = None;
                let mut discard_ns = 0;
                let mut at = 0;
                while at < body.len() {
                    let mut cursor = at;
                    let first = body[cursor];
                    let length = first.leading_zeros() as usize + 1;
                    let id = body
                        .get(cursor..cursor + length)
                        .ok_or_else(|| bad("the Matroska file has a damaged block group"))?
                        .iter()
                        .fold(0u32, |value, byte| (value << 8) | u32::from(*byte));
                    cursor += length;
                    let (child, _) = vint(&body, &mut cursor)
                        .ok_or_else(|| bad("the Matroska file has a damaged block group"))?;
                    match id {
                        BLOCK => block = Some((data + cursor as u64, child)),
                        BLOCK_DURATION => {
                            duration = Some(uint(
                                body.get(cursor..cursor + child as usize)
                                    .unwrap_or_default(),
                            ));
                        }
                        REFERENCE_BLOCK => reference = true,
                        DISCARD_PADDING => {
                            discard_ns = signed(
                                body.get(cursor..cursor + child as usize)
                                    .unwrap_or_default(),
                            )
                            .max(0) as u64;
                        }
                        _ => {}
                    }
                    at = cursor + child as usize;
                }
                if let Some(found) = block {
                    let meta = Meta {
                        cluster,
                        simple: false,
                        reference,
                        duration,
                        discard_ns,
                    };
                    read_block(reader, found, &meta, defaults, blocks)?;
                }
            }
            _ => {}
        }
        reader.seek(data + size)?;
    }
    Ok(())
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = *self.data.get(self.at / 8)?;
            value = (value << 1) | u32::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        Some(value)
    }
}

const VP9_LEVELS: [(u8, u64, f64); 14] = [
    (10, 36_864, 829_440.0),
    (11, 73_728, 2_764_800.0),
    (20, 122_880, 4_608_000.0),
    (21, 245_760, 9_216_000.0),
    (30, 552_960, 20_736_000.0),
    (31, 983_040, 36_864_000.0),
    (40, 2_228_224, 83_558_400.0),
    (41, 2_228_224, 160_432_128.0),
    (50, 8_912_896, 311_951_360.0),
    (51, 8_912_896, 588_251_136.0),
    (52, 8_912_896, 1_176_502_272.0),
    (60, 35_651_584, 1_176_502_272.0),
    (61, 35_651_584, 2_353_004_544.0),
    (62, 35_651_584, 4_706_009_088.0),
];

fn vp9_config(frame: &[u8], picture: u64, rate: f64) -> Option<Vec<u8>> {
    let mut bits = Bits { data: frame, at: 0 };
    if bits.read(2)? != 2 {
        return None;
    }
    let low = bits.read(1)?;
    let profile = (bits.read(1)? << 1) | low;
    if profile == 3 {
        bits.read(1)?;
    }
    if bits.read(1)? == 1 || bits.read(1)? != 0 {
        return None;
    }
    bits.read(2)?;
    if bits.read(24)? != 0x49_8342 {
        return None;
    }
    let depth = match (profile >= 2, profile >= 2 && bits.read(1)? == 1) {
        (false, _) => 8,
        (true, false) => 10,
        (true, true) => 12,
    };
    let (range, chroma) = if bits.read(3)? == 7 {
        (1, 3)
    } else {
        let range = bits.read(1)?;
        let chroma = if profile % 2 == 1 {
            match (bits.read(1)?, bits.read(1)?) {
                (1, 1) => 1,
                (1, 0) => 2,
                _ => 3,
            }
        } else {
            1
        };
        (range, chroma)
    };
    let level = VP9_LEVELS
        .iter()
        .find(|(_, size, speed)| picture <= *size && picture as f64 * rate <= *speed)
        .map_or(62, |(level, _, _)| *level);
    Some(vec![
        1,
        0,
        0,
        0,
        profile as u8,
        level,
        (depth << 4) | ((chroma as u8) << 1) | range as u8,
        2,
        2,
        2,
        0,
        0,
    ])
}

fn pseudo(codec: &str) -> [u8; 4] {
    let tag = codec.as_bytes();
    let mut out = *b"    ";
    for (slot, byte) in out.iter_mut().zip(tag.iter().skip(2)) {
        *slot = byte.to_ascii_lowercase();
    }
    out
}

fn entry(info: &TrackInfo) -> (Entry, bool) {
    let private = (!info.private.is_empty()).then(|| info.private.clone());
    let (width, height) = (
        info.width.min(65_535) as u16,
        info.height.min(65_535) as u16,
    );
    let video = |codec: [u8; 4], config: Option<([u8; 4], Vec<u8>)>| Entry::Video {
        codec,
        width,
        height,
        config,
    };
    let rate = info.rate.round().max(1.0) as u32;
    let channels = info.channels.clamp(1, 255) as u16;
    let audio = |codec: [u8; 4], rate: u32, config: Option<([u8; 4], Vec<u8>)>| Entry::Audio {
        codec,
        channels,
        rate,
        bits: 16,
        config,
    };
    let codec = info.codec.as_str();
    match (info.kind, codec) {
        (1, "V_MPEG4/ISO/AVC") => {
            let ok = private.is_some();
            (video(*b"avc1", private.map(|data| (*b"avcC", data))), ok)
        }
        (1, "V_MPEGH/ISO/HEVC") => {
            let ok = private.is_some();
            (video(*b"hvc1", private.map(|data| (*b"hvcC", data))), ok)
        }
        (1, "V_AV1") => {
            let ok = private.is_some();
            (video(*b"av01", private.map(|data| (*b"av1C", data))), ok)
        }
        (1, "V_VP9") => {
            let config = info.vp9.clone();
            let ok = config.is_some();
            (video(*b"vp09", config.map(|data| (*b"vpcC", data))), ok)
        }
        (1, "V_VP8") => (video(*b"vp08", None), false),
        (1, id) if id.starts_with("V_MPEG4/ISO/") => (
            video(
                *b"mp4v",
                Some((
                    *b"esds",
                    synth::esds(0x20, 4, private.as_deref().unwrap_or_default()),
                )),
            ),
            true,
        ),
        (1, "V_PRORES") => {
            let codec = private
                .as_deref()
                .and_then(|data| <[u8; 4]>::try_from(data.get(..4)?).ok())
                .unwrap_or(*b"apcn");
            (video(codec, None), false)
        }
        (1, "V_MPEG2") => (video(*b"mp2v", None), false),
        (1, "V_MPEG1") => (video(*b"mp1v", None), false),
        (1, "V_MJPEG") => (video(*b"jpeg", None), false),
        (1, "V_UNCOMPRESSED") => {
            let codec = info
                .colour_space
                .map_or_else(|| pseudo("V_UNCOMPRESSED"), super::avi_movie::fourcc_codec);
            (video(codec, None), false)
        }
        (1, "V_MS/VFW/FOURCC") => {
            let codec = private
                .as_deref()
                .and_then(|data| <[u8; 4]>::try_from(data.get(16..20)?).ok())
                .map_or_else(|| pseudo("V_MS/VFW/FOURCC"), super::avi_movie::fourcc_codec);
            let config = private
                .as_deref()
                .and_then(|data| super::avi_movie::bitmap_config(codec, data));
            (video(codec, config), false)
        }
        (1, "V_FFV1") => (video(*b"FFV1", private.map(|data| (*b"glbl", data))), false),
        (1, "V_THEORA") => (video(*b"theo", private.map(|data| (*b"glbl", data))), false),
        (1, other) => (video(pseudo(other), None), false),
        (2, id) if id.starts_with("A_AAC") => {
            let ok = private.is_some();
            let config = private.map(|data| (*b"esds", synth::esds(0x40, 5, &data)));
            (audio(*b"mp4a", rate, config), ok)
        }
        (2, "A_OPUS") => {
            let config = private.as_deref().and_then(synth::dops);
            let ok = config.is_some();
            (
                audio(*b"Opus", 48_000, config.map(|data| (*b"dOps", data))),
                ok,
            )
        }
        (2, "A_FLAC") => {
            let config = private.as_deref().and_then(synth::dfla);
            let ok = config.is_some();
            (
                audio(*b"fLaC", rate, config.map(|data| (*b"dfLa", data))),
                ok,
            )
        }
        (2, "A_MPEG/L3") => (audio(*b".mp3", rate, None), true),
        (2, "A_AC3") => (audio(*b"ac-3", rate, None), false),
        (2, "A_EAC3") => (audio(*b"ec-3", rate, None), false),
        (2, "A_VORBIS") => (audio(*b"vorb", rate, None), false),
        (2, "A_PCM/INT/LIT") if info.bits == 16 => (audio(*b"sowt", rate, None), true),
        (2, id) if id.starts_with("A_PCM") => (audio(*b"lpcm", rate, None), false),
        (2, other) => (audio(pseudo(other), rate, None), false),
        (17, _) => (
            Entry::Other {
                handler: *b"text",
                codec: *b"text",
            },
            false,
        ),
        (_, other) => (
            Entry::Other {
                handler: *b"meta",
                codec: pseudo(other),
            },
            false,
        ),
    }
}

fn build_track(
    info: &TrackInfo,
    blocks: &[&Block],
    tick_ns: u64,
    movie_scale: u32,
) -> Option<Track> {
    let (entry, copyable) = entry(info);
    let audio = matches!(entry, Entry::Audio { .. });
    let rate = match &entry {
        Entry::Audio { rate, .. } => *rate,
        _ => 0,
    };
    let timescale = if audio && rate > 0 {
        rate
    } else {
        (1_000_000_000 / tick_ns.max(1)).clamp(1, 1_000_000_000) as u32
    };
    let to_track = |ticks: i64| -> i64 {
        (ticks as f64 * tick_ns as f64 * f64::from(timescale) / 1e9).round() as i64
    };
    let fallback = info
        .default_duration
        .map(|ns| (ns as f64 * f64::from(timescale) / 1e9).round() as u32)
        .unwrap_or(1)
        .max(1);
    let pcm_frame = (copyable && &info.codec == "A_PCM/INT/LIT")
        .then_some(u32::from(info.channels.clamp(1, 255) as u16) * 2);
    let frames: Vec<Timed> = blocks
        .iter()
        .map(|block| Timed {
            pts: to_track(block.pts),
            offset: block.offset,
            size: block.size,
            sync: block.key || audio,
            duration: block
                .duration
                .map(|ticks| to_track(ticks as i64).max(1) as u32),
        })
        .collect();
    let (mut samples, first, delay) = synth::samples(&frames, fallback);
    if let Some(frame) = pcm_frame {
        for sample in &mut samples {
            sample.duration = (sample.size / frame.max(1)).max(1);
            sample.cts = 0;
        }
    } else if info.codec.starts_with("A_AAC") {
        let tolerance = i64::from(rate / 500 + 2);
        for sample in &mut samples {
            if (i64::from(sample.duration) - 1024).abs() <= tolerance {
                sample.duration = 1024;
            }
        }
    }
    let total: u64 = samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum();
    let empty = if first > 0 {
        mp4::scale(first as u64, timescale, movie_scale)
    } else {
        0
    };
    let edit = if delay > 0 {
        Edit {
            empty,
            media_time: delay,
            duration: Some(mp4::scale(total, timescale, movie_scale)),
        }
    } else {
        Edit {
            empty,
            media_time: 0,
            duration: None,
        }
    };
    let language = info
        .language
        .clone()
        .filter(|code| code != "und")
        .unwrap_or_default();
    let mut track = synth::track(Spec {
        id: u32::try_from(info.number).ok()?,
        timescale,
        entry,
        samples,
        edit,
        language,
        source_codec: info.codec.clone(),
        copyable: copyable && !info.encoded,
        pcm_frame,
    });
    track.container_format = info.colour;
    Some(track)
}

fn tag_colour(path: &Path, track: &mut Track, colour: &PictureFormat) -> Option<String> {
    let (colr, conflict) = match colour.container_colr(&PictureFormat::coded(path, track)) {
        Ok(colr) => (colr, None),
        Err(conflict) => (None, Some(conflict)),
    };
    let boxes: Vec<_> = colr
        .map(|payload| (*b"colr", payload))
        .into_iter()
        .chain(colour.hdr_metadata.mp4_boxes())
        .collect();
    synth::add_entry_boxes(track, &boxes);
    conflict
}

struct Scan {
    reader: Reader,
    doc_type: String,
    tick_ns: u64,
    duration_ticks: Option<f64>,
    created: u64,
    infos: Vec<TrackInfo>,
    blocks: Vec<Block>,
}

fn scan(path: &Path) -> Result<Scan> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut reader = Reader {
        file: BufReader::with_capacity(1 << 16, file),
        position: 0,
        size,
    };
    let (id, header_size, data) = reader.header()?;
    if id != EBML || header_size == UNKNOWN {
        return Err(bad(format!("{} is not a Matroska file", path.display())));
    }
    let header = reader.bytes(header_size)?;
    let doc_type = children(&header)
        .into_iter()
        .find(|(id, _)| *id == DOC_TYPE)
        .map(|(_, body)| {
            String::from_utf8_lossy(body)
                .trim_end_matches('\0')
                .to_owned()
        })
        .unwrap_or_else(|| "matroska".to_owned());
    reader.seek(data + header_size)?;
    let (id, segment_size, segment_start) = reader.header()?;
    if id != SEGMENT {
        return Err(bad(format!(
            "{} has no Matroska segment; it is damaged",
            path.display()
        )));
    }
    let segment_end = if segment_size == UNKNOWN {
        size
    } else {
        (segment_start + segment_size).min(size)
    };
    let mut tick_ns = 1_000_000u64;
    let mut duration_ticks = None;
    let mut created = 0u64;
    let mut infos: Vec<TrackInfo> = Vec::new();
    let mut defaults = BTreeMap::new();
    let mut blocks = Vec::new();
    while reader.position + 2 <= segment_end {
        let (id, size, data) = match reader.header() {
            Ok(found) => found,
            Err(_) if !blocks.is_empty() => break,
            Err(error) => return Err(error),
        };
        match id {
            INFO | TRACKS => {
                if size == UNKNOWN {
                    return Err(bad("the Matroska file has a damaged header"));
                }
                let body = reader.bytes(size)?;
                if id == INFO {
                    for (child, value) in children(&body) {
                        match child {
                            TIMESTAMP_SCALE => tick_ns = uint(value).max(1),
                            DURATION => duration_ticks = float(value),
                            DATE_UTC => {
                                let nanos = uint(value) as i64;
                                created = (nanos / 1_000_000_000 + 978_307_200 + 2_082_844_800)
                                    .max(0) as u64;
                            }
                            _ => {}
                        }
                    }
                } else {
                    for (child, value) in children(&body) {
                        if child == TRACK_ENTRY {
                            let info = parse_track(value);
                            if let Some(step) = info.default_duration {
                                defaults.insert(info.number, step / tick_ns.max(1));
                            }
                            infos.push(info);
                        }
                    }
                }
            }
            CLUSTER => {
                let end = if size == UNKNOWN {
                    UNKNOWN
                } else {
                    data + size
                };
                match scan_cluster(&mut reader, end, &defaults, &mut blocks) {
                    Ok(()) => {}
                    Err(_) if !blocks.is_empty() => break,
                    Err(error) => return Err(error),
                }
                if end != UNKNOWN {
                    reader.seek(end)?;
                }
            }
            _ => {
                if size == UNKNOWN {
                    return Err(bad("the Matroska file has a damaged element"));
                }
                reader.seek(data + size)?;
            }
        }
    }
    if infos.is_empty() {
        return Err(bad(format!(
            "{} has no Matroska track list; it is damaged or truncated",
            path.display()
        )));
    }
    Ok(Scan {
        reader,
        doc_type,
        tick_ns,
        duration_ticks,
        created,
        infos,
        blocks,
    })
}

pub fn opus_playable(path: &Path, track: u64, pre_skip: u64) -> Option<u64> {
    let Scan {
        mut reader,
        infos,
        blocks,
        ..
    } = scan(path).ok()?;
    if !infos
        .iter()
        .any(|info| info.number == track && info.codec == "A_OPUS")
    {
        return None;
    }
    let mut decoded = 0u64;
    let mut discard_ns = 0u64;
    for block in blocks.iter().filter(|block| block.track == track) {
        reader.seek(block.offset).ok()?;
        let head = reader.bytes(u64::from(block.size.min(2))).ok()?;
        decoded += super::matroska_out::opus_samples(&head);
        discard_ns += block.discard_ns;
    }
    let discard = (discard_ns * OPUS_RATE + 500_000_000) / 1_000_000_000;
    Some(decoded.saturating_sub(pre_skip + discard)).filter(|frames| *frames > 0)
}

pub fn read(path: &Path) -> Result<Movie> {
    let Scan {
        mut reader,
        doc_type,
        tick_ns,
        duration_ticks,
        created,
        mut infos,
        blocks,
    } = scan(path)?;
    let size = reader.size;
    for info in infos.iter_mut().filter(|info| info.codec == "V_VP9") {
        let own: Vec<&Block> = blocks
            .iter()
            .filter(|block| block.track == info.number)
            .collect();
        let Some(first) = own.iter().find(|block| block.key) else {
            continue;
        };
        reader.seek(first.offset)?;
        let head = reader.bytes(u64::from(first.size.min(64)))?;
        let span = own.iter().map(|block| block.pts).max().unwrap_or(0)
            - own.iter().map(|block| block.pts).min().unwrap_or(0);
        let rate = match info.default_duration {
            Some(step) if step > 0 => 1e9 / step as f64,
            _ if span > 0 => (own.len() - 1) as f64 * 1e9 / (span as f64 * tick_ns as f64),
            _ => 30.0,
        };
        info.vp9 = vp9_config(&head, info.width * info.height, rate);
    }
    let movie_scale = (1_000_000_000 / tick_ns).clamp(1, 1_000_000_000) as u32;
    let mut tracks = Vec::new();
    let mut warnings = Vec::new();
    for info in &infos {
        let own: Vec<&Block> = blocks
            .iter()
            .filter(|block| block.track == info.number)
            .collect();
        if let Some(mut track) = build_track(info, &own, tick_ns, movie_scale) {
            if let Some(colour) = &info.colour {
                warnings.extend(tag_colour(path, &mut track, colour));
            }
            tracks.push(track);
        }
    }
    let duration = duration_ticks.map_or_else(
        || {
            tracks
                .iter()
                .map(|track| {
                    (track.edit.empty as f64
                        + track.presented_seconds(movie_scale) * f64::from(movie_scale))
                        as u64
                })
                .max()
                .unwrap_or(0)
        },
        |ticks| ticks.round().max(0.0) as u64,
    );
    let name = if doc_type == "webm" {
        "WebM"
    } else {
        "Matroska (MKV)"
    };
    if tracks.iter().all(|track| track.samples.is_empty()) {
        return Err(bad(format!(
            "{} holds no media frames; it may be truncated",
            path.display()
        )));
    }
    let mut movie = synth::movie(name, tracks, movie_scale, duration, created, size);
    movie.warnings = warnings;
    Ok(movie)
}
