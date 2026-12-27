use std::fs::File;
use std::io::{BufReader, BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use super::common::invalid;

pub type Kind = [u8; 4];

const CONTAINERS: [&Kind; 7] = [
    b"moov", b"trak", b"mdia", b"minf", b"stbl", b"edts", b"mvex",
];
const MOOV_MAX: u64 = 512 * 1024 * 1024;
pub const GENERATED: u64 = u64::MAX;

#[derive(Debug, Clone)]
pub struct Node {
    pub kind: Kind,
    pub start: usize,
    pub payload: Vec<u8>,
    pub children: Vec<Node>,
    pub container: bool,
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| anyhow!("truncated MP4 box"))?;
        let slice = &self.data[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        self.take(count).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    fn u64(&mut self) -> Result<u64> {
        let high = u64::from(self.u32()?);
        Ok((high << 32) | u64::from(self.u32()?))
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.at
    }
}

fn kind_of(bytes: &[u8]) -> Kind {
    let mut kind = [0u8; 4];
    kind.copy_from_slice(&bytes[..4]);
    kind
}

pub fn kind_text(kind: Kind) -> String {
    kind.iter()
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                byte as char
            } else {
                '?'
            }
        })
        .collect::<String>()
        .trim_end()
        .to_owned()
}

impl Node {
    pub fn leaf(kind: Kind, payload: Vec<u8>) -> Self {
        Self {
            kind,
            start: 0,
            payload,
            children: Vec::new(),
            container: false,
        }
    }

    pub fn parent(kind: Kind, children: Vec<Self>) -> Self {
        Self {
            kind,
            start: 0,
            payload: Vec::new(),
            children,
            container: true,
        }
    }

    fn parse_all(data: &[u8], base: usize) -> Result<Vec<Self>> {
        let mut nodes = Vec::new();
        let mut cursor = Cursor::new(data);
        while cursor.remaining() >= 8 {
            let size = u64::from(cursor.u32()?);
            let kind = kind_of(cursor.take(4)?);
            let (size, header) = match size {
                1 => (cursor.u64()?, 16),
                0 => ((cursor.remaining() + 8) as u64, 8),
                size => (size, 8),
            };
            let body = usize::try_from(size)
                .ok()
                .and_then(|size| size.checked_sub(header))
                .ok_or_else(|| anyhow!("bad MP4 box size"))?;
            let start = base + cursor.at;
            let payload = cursor.take(body)?;
            let mut node = if CONTAINERS.contains(&&kind) {
                Self::parent(kind, Self::parse_all(payload, start)?)
            } else {
                Self::leaf(kind, payload.to_vec())
            };
            node.start = start;
            nodes.push(node);
        }
        Ok(nodes)
    }

    pub fn child(&self, kind: Kind) -> Option<&Self> {
        self.children.iter().find(|node| node.kind == kind)
    }

    pub fn child_mut(&mut self, kind: Kind) -> Option<&mut Self> {
        self.children.iter_mut().find(|node| node.kind == kind)
    }

    pub fn find(&self, path: &[&Kind]) -> Option<&Self> {
        let mut node = self;
        for kind in path {
            node = node.child(**kind)?;
        }
        Some(node)
    }

    pub fn find_mut(&mut self, path: &[&Kind]) -> Option<&mut Self> {
        let mut node = self;
        for kind in path {
            node = node.child_mut(**kind)?;
        }
        Some(node)
    }

    fn body_len(&self) -> u64 {
        if self.container {
            self.children.iter().map(Self::len).sum()
        } else {
            self.payload.len() as u64
        }
    }

    pub fn len(&self) -> u64 {
        let body = self.body_len();
        if body + 8 > u64::from(u32::MAX) {
            body + 16
        } else {
            body + 8
        }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        let total = self.len();
        if total > u64::from(u32::MAX) {
            out.extend_from_slice(&1u32.to_be_bytes());
            out.extend_from_slice(&self.kind);
            out.extend_from_slice(&total.to_be_bytes());
        } else {
            out.extend_from_slice(&(total as u32).to_be_bytes());
            out.extend_from_slice(&self.kind);
        }
        if self.container {
            for child in &self.children {
                child.encode(out);
            }
        } else {
            out.extend_from_slice(&self.payload);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub offset: u64,
    pub size: u32,
    pub duration: u32,
    pub cts: i32,
    pub sync: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edit {
    pub empty: u64,
    pub media_time: i64,
    pub duration: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Track {
    pub node: Node,
    pub id: u32,
    pub handler: Kind,
    pub timescale: u32,
    pub codec: Kind,
    pub width: f64,
    pub height: f64,
    pub matrix: [i32; 9],
    pub coded_size: Option<(u16, u16)>,
    pub channels: Option<u16>,
    pub sample_rate: Option<u32>,
    pub language: String,
    pub samples: Vec<Sample>,
    pub pcm_frame: Option<u32>,
    pub edit: Edit,
    pub ctts_signed: bool,
    pub source_codec: Option<String>,
    pub copyable: bool,
    pub scattered: Option<std::sync::Arc<super::mpeg_movie::Source>>,
    pub container_format: Option<super::picture_format::PictureFormat>,
}

#[derive(Debug, Clone)]
pub struct Movie {
    pub ftyp: Option<Vec<u8>>,
    pub brand: String,
    pub moov: Node,
    pub timescale: u32,
    pub duration: u64,
    pub created: u64,
    pub tracks: Vec<Track>,
    pub file_size: u64,
    pub moov_start: Option<u64>,
    pub container: Option<&'static str>,
    pub fragmented: bool,
    pub warnings: Vec<String>,
}

fn full_box(payload: &[u8]) -> Result<(u8, Cursor<'_>)> {
    let mut cursor = Cursor::new(payload);
    let version = cursor.u8()?;
    cursor.skip(3)?;
    Ok((version, cursor))
}

fn language(code: u16) -> String {
    if code == 0 || code == 0x7fff || code >= 0x8000 {
        return String::new();
    }
    let chars: String = [(code >> 10) & 31, (code >> 5) & 31, code & 31]
        .iter()
        .map(|&value| char::from(b'`' + value as u8))
        .collect();
    if chars == "und" { String::new() } else { chars }
}

impl Track {
    fn parse(node: &Node, fragmented: bool) -> Result<Self> {
        let tkhd = node
            .child(*b"tkhd")
            .ok_or_else(|| anyhow!("track without tkhd"))?;
        let (version, mut cursor) = full_box(&tkhd.payload)?;
        let id = if version == 1 {
            cursor.skip(16)?;
            let id = cursor.u32()?;
            cursor.skip(4 + 8)?;
            id
        } else {
            cursor.skip(8)?;
            let id = cursor.u32()?;
            cursor.skip(4 + 4)?;
            id
        };
        cursor.skip(8 + 2 + 2 + 2 + 2)?;
        let mut matrix = [0i32; 9];
        for slot in &mut matrix {
            *slot = cursor.i32()?;
        }
        let width = f64::from(cursor.u32()?) / 65_536.0;
        let height = f64::from(cursor.u32()?) / 65_536.0;
        let mdia = node
            .child(*b"mdia")
            .ok_or_else(|| anyhow!("track without mdia"))?;
        let mdhd = mdia
            .child(*b"mdhd")
            .ok_or_else(|| anyhow!("track without mdhd"))?;
        let (version, mut cursor) = full_box(&mdhd.payload)?;
        let timescale = if version == 1 {
            cursor.skip(16)?;
            let timescale = cursor.u32()?;
            cursor.skip(8)?;
            timescale
        } else {
            cursor.skip(8)?;
            let timescale = cursor.u32()?;
            cursor.skip(4)?;
            timescale
        };
        let language = language(cursor.u16()?);
        if timescale == 0 {
            bail!("track {id} has a zero timescale");
        }
        let handler = mdia
            .child(*b"hdlr")
            .and_then(|hdlr| hdlr.payload.get(8..12))
            .map_or(*b"    ", kind_of);
        let stbl = mdia
            .find(&[b"minf", b"stbl"])
            .ok_or_else(|| anyhow!("track {id} has no sample table"))?;
        let stsd = stbl
            .child(*b"stsd")
            .map(|node| node.payload.as_slice())
            .unwrap_or_default();
        let entry = stsd.get(8..).unwrap_or_default();
        let codec = entry.get(4..8).map_or(*b"    ", kind_of);
        let mut coded_size = None;
        let mut channels = None;
        let mut sample_rate = None;
        if &handler == b"vide" && entry.len() >= 36 {
            let mut cursor = Cursor::new(&entry[32..36]);
            coded_size = Some((cursor.u16()?, cursor.u16()?));
        }
        if &handler == b"soun" && entry.len() >= 36 {
            let mut cursor = Cursor::new(&entry[24..36]);
            channels = Some(cursor.u16()?);
            cursor.skip(6)?;
            sample_rate = Some(cursor.u32()? >> 16);
        }
        let (samples, pcm_frame, ctts_signed) = match expand(stbl, handler) {
            Ok(expanded) => expanded,
            Err(_) if fragmented => (Vec::new(), None, false),
            Err(error) => return Err(error),
        };
        let mut edit = node
            .find(&[b"edts", b"elst"])
            .map(|elst| parse_edit(&elst.payload))
            .transpose()?
            .unwrap_or_default();
        if fragmented && edit.duration == Some(0) {
            edit.duration = None;
        }
        Ok(Self {
            node: node.clone(),
            id,
            handler,
            timescale,
            codec,
            width,
            height,
            matrix,
            coded_size,
            channels,
            sample_rate,
            language,
            samples,
            pcm_frame,
            edit,
            ctts_signed,
            source_codec: None,
            copyable: true,
            scattered: None,
            container_format: None,
        })
    }

    pub fn is_video(&self) -> bool {
        &self.handler == b"vide"
    }

    pub fn is_audio(&self) -> bool {
        &self.handler == b"soun"
    }

    pub fn total_duration(&self) -> u64 {
        self.samples
            .iter()
            .map(|sample| u64::from(sample.duration))
            .sum()
    }

    pub fn bytes(&self) -> u64 {
        self.samples
            .iter()
            .map(|sample| u64::from(sample.size))
            .sum()
    }

    pub fn presented_seconds(&self, movie_timescale: u32) -> f64 {
        match self.edit.duration {
            Some(duration) if movie_timescale > 0 => duration as f64 / f64::from(movie_timescale),
            _ => {
                let start = self.edit.media_time.max(0) as u64;
                self.total_duration().saturating_sub(start) as f64 / f64::from(self.timescale)
            }
        }
    }

    pub fn presented_end(&self, movie_timescale: u32) -> f64 {
        let empty = self.edit.empty as f64 / f64::from(movie_timescale.max(1));
        if self.edit.duration.is_some() {
            return empty + self.presented_seconds(movie_timescale);
        }
        let mut dts = 0i64;
        let mut last = 0i64;
        for sample in &self.samples {
            last = last.max(dts + i64::from(sample.cts) + i64::from(sample.duration));
            dts += i64::from(sample.duration);
        }
        empty + last.max(dts) as f64 / f64::from(self.timescale.max(1))
    }

    pub fn rotation(&self) -> i64 {
        let sign = if self.mirrored() { -1.0 } else { 1.0 };
        let a = sign * f64::from(self.matrix[0]);
        let b = sign * f64::from(self.matrix[1]);
        let degrees = b.atan2(a).to_degrees().round() as i64;
        degrees.rem_euclid(360)
    }

    pub fn mirrored(&self) -> bool {
        let a = i64::from(self.matrix[0]);
        let b = i64::from(self.matrix[1]);
        let c = i64::from(self.matrix[3]);
        let d = i64::from(self.matrix[4]);
        a * d - b * c < 0
    }
}

fn parse_edit(payload: &[u8]) -> Result<Edit> {
    let (version, mut cursor) = full_box(payload)?;
    let count = cursor.u32()?;
    let mut edit = Edit::default();
    for _ in 0..count {
        let (duration, media_time) = if version == 1 {
            (cursor.u64()?, cursor.u64()? as i64)
        } else {
            (u64::from(cursor.u32()?), i64::from(cursor.i32()?))
        };
        cursor.skip(4)?;
        if media_time == -1 {
            if edit.duration.is_none() {
                edit.empty += duration;
            }
            continue;
        }
        if edit.duration.is_none() {
            edit.media_time = media_time;
            edit.duration = Some(duration);
        }
    }
    Ok(edit)
}

fn table(stbl: &Node, kind: Kind) -> Option<Cursor<'_>> {
    stbl.child(kind)
        .and_then(|node| full_box(&node.payload).ok())
        .map(|(_, cursor)| cursor)
}

fn expand(stbl: &Node, handler: Kind) -> Result<(Vec<Sample>, Option<u32>, bool)> {
    if stbl.child(*b"stz2").is_some() {
        bail!("compact sample size tables (stz2) are not supported");
    }
    let mut stsz = table(stbl, *b"stsz").ok_or_else(|| anyhow!("missing stsz"))?;
    let uniform = stsz.u32()?;
    let count = stsz.u32()? as usize;
    let mut sizes = Vec::with_capacity(if uniform == 0 {
        count.min(50_000_000)
    } else {
        0
    });
    if uniform == 0 {
        for _ in 0..count {
            sizes.push(stsz.u32()?);
        }
    }
    let mut durations: Vec<(u32, u32)> = Vec::new();
    if let Some(mut stts) = table(stbl, *b"stts") {
        for _ in 0..stts.u32()? {
            durations.push((stts.u32()?, stts.u32()?));
        }
    }
    let pcm = &handler[..] == b"soun"
        && uniform > 0
        && !durations.is_empty()
        && durations.iter().all(|&(_, delta)| delta == 1);
    let mut offsets = Vec::new();
    if let Some(mut stco) = table(stbl, *b"stco") {
        for _ in 0..stco.u32()? {
            offsets.push(u64::from(stco.u32()?));
        }
    } else if let Some(mut co64) = table(stbl, *b"co64") {
        for _ in 0..co64.u32()? {
            offsets.push(co64.u64()?);
        }
    } else {
        bail!("missing chunk offsets");
    }
    let mut stsc_entries = Vec::new();
    if let Some(mut stsc) = table(stbl, *b"stsc") {
        for _ in 0..stsc.u32()? {
            let first = stsc.u32()?;
            let per = stsc.u32()?;
            stsc.skip(4)?;
            stsc_entries.push((first, per));
        }
    }
    let mut ctts: Vec<(u32, i32)> = Vec::new();
    let mut ctts_signed = false;
    if let Some(node) = stbl.child(*b"ctts") {
        let (version, mut cursor) = full_box(&node.payload)?;
        ctts_signed = version == 1;
        for _ in 0..cursor.u32()? {
            let run = cursor.u32()?;
            let raw = cursor.u32()?;
            ctts.push((run, raw as i32));
        }
    }
    let sync: Option<Vec<u32>> = match table(stbl, *b"stss") {
        Some(mut stss) => {
            let mut list = Vec::new();
            for _ in 0..stss.u32()? {
                list.push(stss.u32()?);
            }
            Some(list)
        }
        None => None,
    };
    let mut per_chunk = Vec::with_capacity(offsets.len());
    for chunk in 0..offsets.len() {
        let number = chunk as u32 + 1;
        let per = stsc_entries
            .iter()
            .rev()
            .find(|(first, _)| *first <= number)
            .map_or(0, |(_, per)| *per);
        per_chunk.push(per);
    }
    if pcm {
        let mut samples = Vec::with_capacity(offsets.len());
        for (offset, per) in offsets.iter().zip(&per_chunk) {
            if *per == 0 {
                continue;
            }
            samples.push(Sample {
                offset: *offset,
                size: per.saturating_mul(uniform),
                duration: *per,
                cts: 0,
                sync: true,
            });
        }
        return Ok((samples, Some(uniform), false));
    }
    let mut samples = Vec::with_capacity(count.min(50_000_000));
    let mut durations_iter = durations
        .iter()
        .flat_map(|&(run, delta)| std::iter::repeat_n(delta, run as usize));
    let mut ctts_iter = ctts
        .iter()
        .flat_map(|&(run, offset)| std::iter::repeat_n(offset, run as usize));
    let mut sync_iter = sync.as_ref().map(|list| list.iter().peekable());
    let mut index = 0usize;
    'chunks: for (offset, per) in offsets.iter().zip(&per_chunk) {
        let mut position = *offset;
        for _ in 0..*per {
            if index >= count {
                break 'chunks;
            }
            let size = if uniform == 0 { sizes[index] } else { uniform };
            let number = index as u32 + 1;
            let is_sync = match sync_iter.as_mut() {
                None => true,
                Some(iter) => {
                    while iter.peek().is_some_and(|value| **value < number) {
                        let _ = iter.next();
                    }
                    iter.peek().is_some_and(|value| **value == number)
                }
            };
            samples.push(Sample {
                offset: position,
                size,
                duration: durations_iter.next().unwrap_or(0),
                cts: ctts_iter.next().unwrap_or(0),
                sync: is_sync,
            });
            position += u64::from(size);
            index += 1;
        }
    }
    if samples.len() != count {
        bail!(
            "the sample table is inconsistent ({} of {count} samples placed)",
            samples.len()
        );
    }
    Ok((samples, None, ctts_signed))
}

pub fn read(path: &Path) -> Result<Movie> {
    read_with(path, false).map(|(movie, _)| movie)
}

pub fn read_trimmed(path: &Path) -> Result<(Movie, usize)> {
    read_with(path, true)
}

fn inflated_moov(moov: &[u8]) -> Result<Option<Vec<u8>>> {
    let children = Node::parse_all(moov, 0)
        .map_err(|error| unsupported(format!("damaged MP4 index: {error}")))?;
    let Some(cmov) = children.iter().find(|node| &node.kind == b"cmov") else {
        return Ok(None);
    };
    let parts = Node::parse_all(&cmov.payload, 0)
        .map_err(|error| unsupported(format!("damaged compressed QuickTime index: {error}")))?;
    let method = parts
        .iter()
        .find(|node| &node.kind == b"dcom")
        .map(|node| node.payload.clone())
        .unwrap_or_default();
    if method != b"zlib" {
        return Err(unsupported(format!(
            "the QuickTime index is compressed with {:?}; only zlib-compressed indexes (cmov) are supported",
            String::from_utf8_lossy(&method)
        )));
    }
    let data = parts
        .iter()
        .find(|node| &node.kind == b"cmvd")
        .and_then(|node| node.payload.get(..4).map(|size| (size, &node.payload[4..])))
        .ok_or_else(|| unsupported("the compressed QuickTime index has no data (cmvd)"))?;
    let declared = u64::from(u32::from_be_bytes([
        data.0[0], data.0[1], data.0[2], data.0[3],
    ]));
    if declared > MOOV_MAX {
        return Err(invalid("the MP4 index (moov) is too large"));
    }
    let mut inflated = Vec::new();
    flate2::read::ZlibDecoder::new(data.1)
        .take(declared + 1)
        .read_to_end(&mut inflated)
        .map_err(|error| unsupported(format!("damaged compressed QuickTime index: {error}")))?;
    if inflated.len() as u64 != declared
        || inflated.len() < 8
        || &inflated[4..8] != b"moov"
        || u32::from_be_bytes([inflated[0], inflated[1], inflated[2], inflated[3]]) as usize
            != inflated.len()
    {
        return Err(unsupported(
            "damaged compressed QuickTime index: it does not inflate to one moov box",
        ));
    }
    inflated.drain(..8);
    Ok(Some(inflated))
}

fn read_with(path: &Path, tolerant: bool) -> Result<(Movie, usize)> {
    let mut file =
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let file_size = file.metadata()?.len();
    let mut position = 0u64;
    let mut ftyp = None;
    let mut moov_bytes = None;
    let mut moov_start = 0;
    let mut fragmented = false;
    let mut fragments = Vec::new();
    while position + 8 <= file_size {
        file.seek(SeekFrom::Start(position))?;
        let mut header = [0u8; 16];
        file.read_exact(&mut header[..8])?;
        let mut size = u64::from(u32::from_be_bytes([
            header[0], header[1], header[2], header[3],
        ]));
        let kind = kind_of(&header[4..8]);
        let mut head = 8;
        if size == 1 {
            file.read_exact(&mut header[8..16])?;
            size = u64::from_be_bytes([
                header[8], header[9], header[10], header[11], header[12], header[13], header[14],
                header[15],
            ]);
            head = 16;
        } else if size == 0 {
            size = file_size - position;
        }
        if size < head || position + size > file_size {
            if tolerant || &kind == b"mdat" || &kind == b"free" || &kind == b"skip" {
                break;
            }
            return Err(unsupported(format!(
                "{} is not a valid MP4/MOV file (bad box size at byte {position})",
                path.display()
            )));
        }
        match &kind {
            b"ftyp" if size < 4096 => {
                let mut bytes = vec![0u8; size as usize];
                file.seek(SeekFrom::Start(position))?;
                file.read_exact(&mut bytes)?;
                ftyp = Some(bytes);
            }
            b"moov" => {
                if size > MOOV_MAX {
                    return Err(invalid("the MP4 index (moov) is too large"));
                }
                let mut bytes = vec![0u8; (size - head) as usize];
                file.read_exact(&mut bytes)?;
                moov_bytes = Some(bytes);
                moov_start = position + head;
            }
            b"moof" => {
                if size > MOOV_MAX {
                    return Err(unsupported("an MP4 fragment index (moof) is too large"));
                }
                fragmented = true;
                fragments.push((position, size));
            }
            _ => {}
        }
        position += size;
    }
    if ftyp.is_none() && moov_bytes.is_none() {
        return Err(unsupported(format!(
            "{} is not an MP4 or MOV file",
            path.display()
        )));
    }
    let moov_bytes = moov_bytes.ok_or_else(|| {
        unsupported("the file has no moov box (index), so it cannot be played; it is probably truncated or still being recorded")
    })?;
    let (moov_bytes, moov_start) = match inflated_moov(&moov_bytes)? {
        Some(bytes) => (bytes, None),
        None => (moov_bytes, Some(moov_start)),
    };
    let mut moov = Node::parent(
        *b"moov",
        Node::parse_all(&moov_bytes, 0)
            .map_err(|error| unsupported(format!("damaged MP4 index: {error}")))?,
    );
    let mvhd = moov
        .child(*b"mvhd")
        .ok_or_else(|| unsupported("the MP4 index has no mvhd box"))?;
    let (version, mut cursor) = full_box(&mvhd.payload)?;
    let (created, timescale, duration) = if version == 1 {
        let created = cursor.u64()?;
        cursor.skip(8)?;
        (created, cursor.u32()?, cursor.u64()?)
    } else {
        let created = u64::from(cursor.u32()?);
        cursor.skip(4)?;
        (created, cursor.u32()?, u64::from(cursor.u32()?))
    };
    let mut tracks = Vec::new();
    for node in moov.children.iter().filter(|node| &node.kind == b"trak") {
        tracks.push(
            Track::parse(node, fragmented)
                .map_err(|error| unsupported(format!("damaged MP4 track: {error}")))?,
        );
    }
    let mut duration = duration;
    if fragmented {
        let defaults = trex_defaults(&moov);
        for (start, size) in fragments {
            let mut bytes = vec![0u8; size as usize];
            file.seek(SeekFrom::Start(start))?;
            file.read_exact(&mut bytes)?;
            let header = if u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 1 {
                16
            } else {
                8
            };
            let added = add_fragment(
                &mut tracks,
                &defaults,
                bytes.get(header..).unwrap_or_default(),
                start,
            );
            match added {
                Ok(()) => {}
                Err(_) if tolerant => break,
                Err(error) => return Err(unsupported(format!("damaged MP4 fragment: {error}"))),
            }
        }
        for track in &mut tracks {
            if track.edit.duration.is_none() && track.edit.media_time != 0 {
                let media = track
                    .total_duration()
                    .saturating_sub(track.edit.media_time.max(0) as u64);
                track.edit.duration = Some(scale(media, track.timescale, timescale.max(1)));
            }
        }
        moov.children.retain(|node| &node.kind != b"mvex");
        if duration == 0 {
            duration = tracks
                .iter()
                .map(|track| scale(track.total_duration(), track.timescale, timescale.max(1)))
                .max()
                .unwrap_or(0);
        }
    }
    let brand = ftyp
        .as_ref()
        .and_then(|bytes| bytes.get(8..12))
        .map(|bytes| kind_text(kind_of(bytes)))
        .unwrap_or_default();
    let mut dropped = 0;
    if tolerant {
        for track in &mut tracks {
            let kept = track
                .samples
                .iter()
                .position(|sample| sample.offset + u64::from(sample.size) > file_size)
                .unwrap_or(track.samples.len());
            if kept < track.samples.len() {
                dropped += track.samples.len() - kept;
                track.samples.truncate(kept);
                track.edit.duration = None;
            }
        }
    }
    let movie = Movie {
        ftyp,
        brand,
        moov,
        timescale: timescale.max(1),
        duration,
        created,
        tracks,
        file_size,
        moov_start,
        container: None,
        fragmented,
        warnings: Vec::new(),
    };
    if !tolerant {
        ensure_complete(path, &movie)?;
    }
    Ok((movie, dropped))
}

pub const TRUNCATED: &str = "is truncated:";

pub fn is_truncation(error: &anyhow::Error) -> bool {
    error.to_string().contains(TRUNCATED)
}

pub fn ensure_complete(path: &Path, movie: &Movie) -> Result<()> {
    for track in movie
        .tracks
        .iter()
        .filter(|track| track.scattered.is_none())
    {
        let past = |sample: &&Sample| {
            sample.offset.saturating_add(u64::from(sample.size)) > movie.file_size
        };
        let Some(first) = track.samples.iter().position(|sample| past(&sample)) else {
            continue;
        };
        let sample = track.samples[first];
        let incomplete = track.samples.iter().filter(past).count();
        let kind = match &track.handler {
            b"vide" => "video".to_owned(),
            b"soun" => "audio".to_owned(),
            other => kind_text(*other).trim().to_owned(),
        };
        let advice = if movie.container.is_none() {
            "; run video-repair to keep the complete frames"
        } else {
            ""
        };
        return Err(unsupported(format!(
            "{} {TRUNCATED} sample {} of track {} ({kind}) needs bytes {} to {}, but the file is {} bytes long ({incomplete} of {} samples in that track run past the end){advice}",
            path.display(),
            first + 1,
            track.id,
            sample.offset,
            sample.offset.saturating_add(u64::from(sample.size)),
            movie.file_size,
            track.samples.len(),
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
struct TrackDefaults {
    duration: u32,
    size: u32,
    flags: u32,
}

fn trex_defaults(moov: &Node) -> Vec<(u32, TrackDefaults)> {
    let Some(mvex) = moov.child(*b"mvex") else {
        return Vec::new();
    };
    mvex.children
        .iter()
        .filter(|node| &node.kind == b"trex")
        .filter_map(|node| {
            let (_, mut cursor) = full_box(&node.payload).ok()?;
            let id = cursor.u32().ok()?;
            cursor.skip(4).ok()?;
            Some((
                id,
                TrackDefaults {
                    duration: cursor.u32().ok()?,
                    size: cursor.u32().ok()?,
                    flags: cursor.u32().ok()?,
                },
            ))
        })
        .collect()
}

fn add_fragment(
    tracks: &mut [Track],
    defaults: &[(u32, TrackDefaults)],
    moof: &[u8],
    moof_start: u64,
) -> Result<()> {
    for traf in Node::parse_all(moof, 0)?
        .into_iter()
        .filter(|node| &node.kind == b"traf")
    {
        let children = Node::parse_all(&traf.payload, 0)?;
        let tfhd = children
            .iter()
            .find(|node| &node.kind == b"tfhd")
            .ok_or_else(|| anyhow!("track fragment without tfhd"))?;
        let (_, mut cursor) = full_box(&tfhd.payload)?;
        let flags = u32::from_be_bytes([0, tfhd.payload[1], tfhd.payload[2], tfhd.payload[3]]);
        let id = cursor.u32()?;
        let mut fallback = defaults
            .iter()
            .find(|(track, _)| *track == id)
            .map(|(_, values)| *values)
            .unwrap_or_default();
        let mut base = moof_start;
        if flags & 0x1 != 0 {
            base = cursor.u64()?;
        }
        if flags & 0x2 != 0 {
            cursor.skip(4)?;
        }
        if flags & 0x8 != 0 {
            fallback.duration = cursor.u32()?;
        }
        if flags & 0x10 != 0 {
            fallback.size = cursor.u32()?;
        }
        if flags & 0x20 != 0 {
            fallback.flags = cursor.u32()?;
        }
        let Some(track) = tracks.iter_mut().find(|track| track.id == id) else {
            continue;
        };
        let mut next_offset = base;
        for trun in children.iter().filter(|node| &node.kind == b"trun") {
            let (version, mut cursor) = full_box(&trun.payload)?;
            let run_flags =
                u32::from_be_bytes([0, trun.payload[1], trun.payload[2], trun.payload[3]]);
            let count = cursor.u32()?;
            let mut offset = if run_flags & 0x1 != 0 {
                base.checked_add_signed(i64::from(cursor.i32()?))
                    .ok_or_else(|| anyhow!("bad fragment data offset"))?
            } else {
                next_offset
            };
            let first_flags = if run_flags & 0x4 != 0 {
                Some(cursor.u32()?)
            } else {
                None
            };
            for index in 0..count {
                let duration = if run_flags & 0x100 != 0 {
                    cursor.u32()?
                } else {
                    fallback.duration
                };
                let size = if run_flags & 0x200 != 0 {
                    cursor.u32()?
                } else {
                    fallback.size
                };
                let sample_flags = if run_flags & 0x400 != 0 {
                    cursor.u32()?
                } else if index == 0 {
                    first_flags.unwrap_or(fallback.flags)
                } else {
                    fallback.flags
                };
                let cts = if run_flags & 0x800 != 0 {
                    let raw = cursor.u32()?;
                    if version == 0 && raw > i32::MAX as u32 {
                        i32::MAX
                    } else {
                        raw as i32
                    }
                } else {
                    0
                };
                if version == 1 && cts < 0 {
                    track.ctts_signed = true;
                }
                track.samples.push(Sample {
                    offset,
                    size,
                    duration,
                    cts,
                    sync: track.handler != *b"vide" || sample_flags & 0x0001_0000 == 0,
                });
                offset += u64::from(size);
            }
            next_offset = offset;
        }
    }
    Ok(())
}

fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn is_mp4(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 8];
    if file.read_exact(&mut header).is_err() {
        return false;
    }
    matches!(
        &header[4..8],
        b"ftyp" | b"moov" | b"wide" | b"mdat" | b"free" | b"skip"
    )
}

pub struct OutTrack {
    pub node: Node,
    pub samples: Vec<Sample>,
    pub timescale: u32,
    pub pcm_frame: Option<u32>,
    pub edits: Vec<(u64, i64)>,
    pub ctts_signed: bool,
}

impl OutTrack {
    pub fn from_track(track: &Track) -> Self {
        let mut edits = Vec::new();
        if track.edit.empty > 0 {
            edits.push((track.edit.empty, -1));
        }
        if let Some(duration) = track.edit.duration {
            edits.push((duration, track.edit.media_time));
        }
        Self {
            node: track.node.clone(),
            samples: track.samples.clone(),
            timescale: track.timescale,
            pcm_frame: track.pcm_frame,
            edits,
            ctts_signed: track.ctts_signed,
        }
    }

    fn media_duration(&self) -> u64 {
        self.samples
            .iter()
            .map(|sample| u64::from(sample.duration))
            .sum()
    }

    fn presented(&self, movie_timescale: u32) -> u64 {
        if self.edits.is_empty() {
            scale(self.media_duration(), self.timescale, movie_timescale)
        } else {
            self.edits.iter().map(|(duration, _)| duration).sum()
        }
    }
}

pub fn scale(value: u64, from: u32, to: u32) -> u64 {
    ((u128::from(value) * u128::from(to) + u128::from(from) / 2) / u128::from(from.max(1))) as u64
}

fn version_box(version: u8, body: &[u8]) -> Vec<u8> {
    let mut payload = vec![version, 0, 0, 0];
    payload.extend_from_slice(body);
    payload
}

fn patch_duration(node: &mut Node, field_v0: usize, field_v1: usize, value: u64) {
    let version = node.payload.first().copied().unwrap_or(0);
    if version == 1 {
        if let Some(slot) = node.payload.get_mut(field_v1..field_v1 + 8) {
            slot.copy_from_slice(&value.to_be_bytes());
        }
    } else if let Some(slot) = node.payload.get_mut(field_v0..field_v0 + 4) {
        slot.copy_from_slice(&(value.min(u64::from(u32::MAX)) as u32).to_be_bytes());
    }
}

pub fn set_mdhd_timescale(node: &mut Node, timescale: u32) {
    let version = node.payload.first().copied().unwrap_or(0);
    let at = if version == 1 { 20 } else { 12 };
    if let Some(slot) = node.payload.get_mut(at..at + 4) {
        slot.copy_from_slice(&timescale.to_be_bytes());
    }
}

pub fn set_track_id(trak: &mut Node, id: u32) {
    if let Some(tkhd) = trak.child_mut(*b"tkhd") {
        let at = if tkhd.payload.first() == Some(&1) {
            20
        } else {
            12
        };
        if let Some(slot) = tkhd.payload.get_mut(at..at + 4) {
            slot.copy_from_slice(&id.to_be_bytes());
        }
    }
}

pub fn matrix_offset(tkhd: &Node) -> usize {
    let version = tkhd.payload.first().copied().unwrap_or(0);
    if version == 1 {
        4 + 32 + 8 + 8
    } else {
        4 + 20 + 8 + 8
    }
}

pub fn matrix_bytes(matrix: &[i32; 9]) -> Vec<u8> {
    matrix
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn runs<T: PartialEq + Copy>(values: impl Iterator<Item = T>) -> Vec<(u32, T)> {
    let mut list: Vec<(u32, T)> = Vec::new();
    for value in values {
        match list.last_mut() {
            Some((count, last)) if *last == value => *count += 1,
            _ => list.push((1, value)),
        }
    }
    list
}

fn build_stbl(
    old: &Node,
    track: &OutTrack,
    chunks: &[(usize, usize)],
    offsets: &[u64],
    wide: bool,
) -> Node {
    let mut children = Vec::new();
    if let Some(stsd) = old.child(*b"stsd") {
        children.push(stsd.clone());
    }
    let mut stts = Vec::new();
    let mut stsz = Vec::new();
    if let Some(frame) = track.pcm_frame {
        let frames: u64 = track.media_duration();
        stts.extend_from_slice(&1u32.to_be_bytes());
        stts.extend_from_slice(&(frames as u32).to_be_bytes());
        stts.extend_from_slice(&1u32.to_be_bytes());
        stsz.extend_from_slice(&frame.to_be_bytes());
        stsz.extend_from_slice(&(frames as u32).to_be_bytes());
    } else {
        let list = runs(track.samples.iter().map(|sample| sample.duration));
        stts.extend_from_slice(&(list.len() as u32).to_be_bytes());
        for (count, delta) in list {
            stts.extend_from_slice(&count.to_be_bytes());
            stts.extend_from_slice(&delta.to_be_bytes());
        }
        let first = track.samples.first().map_or(0, |sample| sample.size);
        if track.samples.iter().all(|sample| sample.size == first) {
            stsz.extend_from_slice(&first.to_be_bytes());
            stsz.extend_from_slice(&(track.samples.len() as u32).to_be_bytes());
        } else {
            stsz.extend_from_slice(&0u32.to_be_bytes());
            stsz.extend_from_slice(&(track.samples.len() as u32).to_be_bytes());
            for sample in &track.samples {
                stsz.extend_from_slice(&sample.size.to_be_bytes());
            }
        }
    }
    children.push(Node::leaf(*b"stts", version_box(0, &stts)));
    if track.pcm_frame.is_none() && track.samples.iter().any(|sample| sample.cts != 0) {
        let list = runs(track.samples.iter().map(|sample| sample.cts));
        let signed = track.ctts_signed || list.iter().any(|(_, value)| *value < 0);
        let mut ctts = (list.len() as u32).to_be_bytes().to_vec();
        for (count, value) in list {
            ctts.extend_from_slice(&count.to_be_bytes());
            ctts.extend_from_slice(&value.to_be_bytes());
        }
        children.push(Node::leaf(*b"ctts", version_box(u8::from(signed), &ctts)));
    }
    if track.pcm_frame.is_none() && track.samples.iter().any(|sample| !sample.sync) {
        let numbers: Vec<u32> = track
            .samples
            .iter()
            .enumerate()
            .filter(|(_, sample)| sample.sync)
            .map(|(index, _)| index as u32 + 1)
            .collect();
        let mut stss = (numbers.len() as u32).to_be_bytes().to_vec();
        for number in numbers {
            stss.extend_from_slice(&number.to_be_bytes());
        }
        children.push(Node::leaf(*b"stss", version_box(0, &stss)));
    }
    let per_chunk: Vec<u32> = chunks
        .iter()
        .map(|&(first, last)| {
            if track.pcm_frame.is_some() {
                track.samples[first..last]
                    .iter()
                    .map(|sample| sample.duration)
                    .sum()
            } else {
                (last - first) as u32
            }
        })
        .collect();
    let mut stsc_entries: Vec<(u32, u32)> = Vec::new();
    for (index, per) in per_chunk.iter().enumerate() {
        if stsc_entries.last().is_none_or(|(_, last)| last != per) {
            stsc_entries.push((index as u32 + 1, *per));
        }
    }
    let mut stsc = (stsc_entries.len() as u32).to_be_bytes().to_vec();
    for (first, per) in stsc_entries {
        stsc.extend_from_slice(&first.to_be_bytes());
        stsc.extend_from_slice(&per.to_be_bytes());
        stsc.extend_from_slice(&1u32.to_be_bytes());
    }
    children.push(Node::leaf(*b"stsc", version_box(0, &stsc)));
    children.push(Node::leaf(*b"stsz", version_box(0, &stsz)));
    let mut table = (offsets.len() as u32).to_be_bytes().to_vec();
    for offset in offsets {
        if wide {
            table.extend_from_slice(&offset.to_be_bytes());
        } else {
            table.extend_from_slice(&(*offset as u32).to_be_bytes());
        }
    }
    children.push(Node::leaf(
        if wide { *b"co64" } else { *b"stco" },
        version_box(0, &table),
    ));
    let groups = sample_groups(old, track.samples.len());
    if groups.is_empty() && holds_aac(old) {
        children.extend(aac_roll(track.samples.len() as u32));
    } else {
        children.extend(groups);
    }
    Node::parent(*b"stbl", children)
}

fn sample_groups(old: &Node, samples: usize) -> Vec<Node> {
    let groups: Vec<&Node> = old
        .children
        .iter()
        .filter(|child| &child.kind == b"sbgp")
        .collect();
    if groups.is_empty()
        || groups
            .iter()
            .any(|sbgp| grouped_samples(sbgp) != Some(samples as u64))
    {
        return Vec::new();
    }
    old.children
        .iter()
        .filter(|child| &child.kind == b"sgpd" || &child.kind == b"sbgp")
        .cloned()
        .collect()
}

fn holds_aac(stbl: &Node) -> bool {
    let Some(stsd) = stbl.child(*b"stsd") else {
        return false;
    };
    if stsd.payload.get(12..16) != Some(b"mp4a".as_slice()) {
        return false;
    }
    let Some(at) = stsd.payload.windows(4).position(|kind| kind == b"esds") else {
        return false;
    };
    let entry = SoundEntry {
        version: 0,
        head: Vec::new(),
        channels: 0,
        rate: 0,
        children: vec![Node::leaf(*b"esds", stsd.payload[at + 4..].to_vec())],
    };
    matches!(entry.object_type(), Some(0x40 | 0x66 | 0x67 | 0x68))
}

fn aac_roll(samples: u32) -> [Node; 2] {
    let mut description = b"roll".to_vec();
    for value in [2, 1] {
        description.extend_from_slice(&u32::to_be_bytes(value));
    }
    description.extend_from_slice(&(-1i16).to_be_bytes());
    let mut group = b"roll".to_vec();
    for value in [1, samples, 1] {
        group.extend_from_slice(&u32::to_be_bytes(value));
    }
    [
        Node::leaf(*b"sgpd", version_box(1, &description)),
        Node::leaf(*b"sbgp", version_box(0, &group)),
    ]
}

fn grouped_samples(sbgp: &Node) -> Option<u64> {
    let body = &sbgp.payload;
    let start = if body.first() == Some(&1) { 12 } else { 8 };
    let count = u32::from_be_bytes(body.get(start..start + 4)?.try_into().ok()?) as usize;
    let mut total = 0u64;
    for entry in 0..count {
        let at = start + 4 + entry * 8;
        total += u64::from(u32::from_be_bytes(body.get(at..at + 4)?.try_into().ok()?));
    }
    Some(total)
}

fn quicktime_sound(node: &mut Node) {
    let Some(stsd) = node.find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"]) else {
        return;
    };
    let Some(converted) = stsd.payload.get(8..).and_then(quicktime_aac) else {
        return;
    };
    stsd.payload.truncate(8);
    stsd.payload.extend(converted);
}

fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

pub(super) fn quicktime_aac(entry: &[u8]) -> Option<Vec<u8>> {
    if entry.get(4..8)? != b"mp4a" || entry.get(16..18)? != [0, 0] {
        return None;
    }
    let fields = entry.get(8..36)?;
    let mut children = entry.get(36..)?;
    let mut esds = None;
    while children.len() >= 8 {
        let size = u32::from_be_bytes(children[..4].try_into().ok()?) as usize;
        if size < 8 || size > children.len() {
            return None;
        }
        if &children[4..8] == b"esds" {
            esds = Some(&children[..size]);
        }
        children = &children[size..];
    }
    let mut body = fields[..8].to_vec();
    body.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    body.extend_from_slice(&fields[16..20]);
    body.extend_from_slice(&[0xff, 0xfe, 0, 0]);
    body.extend_from_slice(&fields[24..28]);
    for value in [1024u32, 0, 0, 2] {
        body.extend_from_slice(&value.to_be_bytes());
    }
    let mut wave = boxed(*b"frma", b"mp4a");
    wave.extend(boxed(*b"mp4a", &[0; 4]));
    wave.extend_from_slice(esds?);
    wave.extend_from_slice(&[0, 0, 0, 8, 0, 0, 0, 0]);
    body.extend(boxed(*b"wave", &wave));
    Some(boxed(*b"mp4a", &body))
}

fn carry_h264_colour(trak: &mut Node) {
    let stsd = [b"mdia", b"minf", b"stbl", b"stsd"]
        .into_iter()
        .try_fold(trak, |node, kind| node.child_mut(*kind));
    if let Some(stsd) = stsd {
        if let Some(payload) = super::avc_colour::tagged_stsd(&stsd.payload) {
            stsd.payload = payload;
        }
    }
}

fn build_trak(
    track: &OutTrack,
    movie_timescale: u32,
    chunks: &[(usize, usize)],
    offsets: &[u64],
    wide: bool,
    quicktime: bool,
) -> Result<Node> {
    let mut node = track.node.clone();
    carry_h264_colour(&mut node);
    if quicktime {
        quicktime_sound(&mut node);
    }
    let presented = track.presented(movie_timescale);
    if let Some(tkhd) = node.child_mut(*b"tkhd") {
        patch_duration(tkhd, 4 + 16, 4 + 24, presented);
    }
    node.children
        .retain(|child| &child.kind != b"edts" && &child.kind != b"tref");
    if !track.edits.is_empty() {
        let wide_edit = track
            .edits
            .iter()
            .any(|(duration, time)| *duration > u64::from(u32::MAX) || *time > i64::from(i32::MAX));
        let mut body = (track.edits.len() as u32).to_be_bytes().to_vec();
        for (duration, time) in &track.edits {
            if wide_edit {
                body.extend_from_slice(&duration.to_be_bytes());
                body.extend_from_slice(&time.to_be_bytes());
            } else {
                body.extend_from_slice(&(*duration as u32).to_be_bytes());
                body.extend_from_slice(&(*time as i32).to_be_bytes());
            }
            body.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        }
        let edts = Node::parent(
            *b"edts",
            vec![Node::leaf(
                *b"elst",
                version_box(u8::from(wide_edit), &body),
            )],
        );
        let at = node
            .children
            .iter()
            .position(|child| &child.kind == b"tkhd")
            .map_or(0, |index| index + 1);
        node.children.insert(at, edts);
    }
    let mdia = node
        .child_mut(*b"mdia")
        .ok_or_else(|| anyhow!("track without mdia"))?;
    if let Some(mdhd) = mdia.child_mut(*b"mdhd") {
        set_mdhd_timescale(mdhd, track.timescale);
        patch_duration(mdhd, 4 + 12, 4 + 20, track.media_duration());
    }
    let minf = mdia
        .child_mut(*b"minf")
        .ok_or_else(|| anyhow!("track without minf"))?;
    let stbl_index = minf
        .children
        .iter()
        .position(|child| &child.kind == b"stbl")
        .ok_or_else(|| anyhow!("track without stbl"))?;
    let stbl = build_stbl(&minf.children[stbl_index], track, chunks, offsets, wide);
    minf.children[stbl_index] = stbl;
    Ok(node)
}

fn plan_chunks(tracks: &[OutTrack]) -> Vec<(usize, usize, usize)> {
    let mut chunks: Vec<(f64, usize, usize, usize)> = Vec::new();
    for (index, track) in tracks.iter().enumerate() {
        let limit = u64::from(track.timescale) / 2;
        let mut first = 0;
        let mut time = 0u64;
        let mut start_time = 0u64;
        for (position, sample) in track.samples.iter().enumerate() {
            let length = time - start_time;
            if position > first && (length >= limit || track.pcm_frame.is_some()) {
                chunks.push((
                    start_time as f64 / f64::from(track.timescale),
                    index,
                    first,
                    position,
                ));
                first = position;
                start_time = time;
            }
            time += u64::from(sample.duration);
        }
        if first < track.samples.len() {
            chunks.push((
                start_time as f64 / f64::from(track.timescale),
                index,
                first,
                track.samples.len(),
            ));
        }
    }
    chunks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    chunks
        .into_iter()
        .map(|(_, track, first, last)| (track, first, last))
        .collect()
}

pub struct Layout {
    pub ftyp: Vec<u8>,
    pub moov: Node,
    pub timescale: u32,
    pub duration: Option<u64>,
}

pub const SOURCE_SHIFT: u32 = 48;
const OFFSET_MASK: u64 = (1 << SOURCE_SHIFT) - 1;

pub fn from_source(index: usize, offset: u64) -> u64 {
    ((index as u64) << SOURCE_SHIFT) | (offset & OFFSET_MASK)
}

fn needs_wide_offsets(media_start: u64, data_len: u64) -> bool {
    media_start + data_len > u64::from(u32::MAX)
}

pub fn write(
    sources: &[&Path],
    target: &Path,
    layout: &Layout,
    tracks: &[OutTrack],
    generated: &[&[u8]],
) -> Result<u64> {
    let chunks = plan_chunks(tracks);
    let data_len: u64 = tracks
        .iter()
        .map(|track| {
            track
                .samples
                .iter()
                .map(|sample| u64::from(sample.size))
                .sum::<u64>()
        })
        .sum();
    let large_mdat = data_len + 16 > u64::from(u32::MAX);
    let mdat_header = if large_mdat { 16 } else { 8 };
    let build =
        |offsets: &[Vec<u64>], per_track: &[Vec<(usize, usize)>], wide: bool| -> Result<Node> {
            let mut moov = layout.moov.clone();
            let duration = layout.duration.unwrap_or_else(|| {
                tracks
                    .iter()
                    .map(|track| track.presented(layout.timescale))
                    .max()
                    .unwrap_or(0)
            });
            if let Some(mvhd) = moov.child_mut(*b"mvhd") {
                set_mdhd_timescale(mvhd, layout.timescale);
                patch_duration(mvhd, 4 + 12, 4 + 20, duration);
            }
            let first_trak = moov
                .children
                .iter()
                .position(|child| &child.kind == b"trak")
                .unwrap_or(moov.children.len().min(1));
            moov.children
                .retain(|child| &child.kind != b"trak" && &child.kind != b"iods");
            let mut traks = Vec::new();
            for (index, track) in tracks.iter().enumerate() {
                traks.push(build_trak(
                    track,
                    layout.timescale,
                    &per_track[index],
                    &offsets[index],
                    wide,
                    layout.ftyp.get(8..12) == Some(b"qt  ".as_slice()),
                )?);
            }
            let at = first_trak.min(moov.children.len());
            for (shift, trak) in traks.into_iter().enumerate() {
                moov.children.insert(at + shift, trak);
            }
            Ok(moov)
        };
    let mut per_track: Vec<Vec<(usize, usize)>> = vec![Vec::new(); tracks.len()];
    for &(track, first, last) in &chunks {
        per_track[track].push((first, last));
    }
    let placeholder: Vec<Vec<u64>> = per_track.iter().map(|list| vec![0; list.len()]).collect();
    let narrow_len = build(&placeholder, &per_track, false)?.len();
    let wide = needs_wide_offsets(
        layout.ftyp.len() as u64 + narrow_len + mdat_header,
        data_len,
    );
    let moov_len = if wide {
        build(&placeholder, &per_track, true)?.len()
    } else {
        narrow_len
    };
    let mut cursor = layout.ftyp.len() as u64 + moov_len + mdat_header;
    let mut offsets: Vec<Vec<u64>> = vec![Vec::new(); tracks.len()];
    for &(track, first, last) in &chunks {
        offsets[track].push(cursor);
        cursor += tracks[track].samples[first..last]
            .iter()
            .map(|sample| u64::from(sample.size))
            .sum::<u64>();
    }
    let moov = build(&offsets, &per_track, wide)?;
    let mut head = layout.ftyp.clone();
    moov.encode(&mut head);
    if head.len() as u64 != layout.ftyp.len() as u64 + moov_len {
        bail!("internal error: the MP4 index changed size");
    }
    let total_mdat = data_len + mdat_header;
    if large_mdat {
        head.extend_from_slice(&1u32.to_be_bytes());
        head.extend_from_slice(b"mdat");
        head.extend_from_slice(&total_mdat.to_be_bytes());
    } else {
        head.extend_from_slice(&(total_mdat as u32).to_be_bytes());
        head.extend_from_slice(b"mdat");
    }
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let result = (|| -> Result<u64> {
        let mut out = BufWriter::with_capacity(
            1 << 20,
            File::create(target)
                .with_context(|| format!("failed to create {}", target.display()))?,
        );
        out.write_all(&head)?;
        let mut input: Option<(usize, BufReader<File>)> = None;
        let mut buffer = Vec::new();
        let mut pending: Vec<&[u8]> = (0..tracks.len())
            .map(|index| generated.get(index).copied().unwrap_or_default())
            .collect();
        for &(track, first, last) in &chunks {
            let samples = &tracks[track].samples[first..last];
            let mut index = 0;
            while index < samples.len() {
                if samples[index].offset == GENERATED {
                    let length = samples[index].size as usize;
                    let data = pending[track];
                    if data.len() < length {
                        bail!("internal error: generated media data is short");
                    }
                    let (now, rest) = data.split_at(length);
                    out.write_all(now)?;
                    pending[track] = rest;
                    index += 1;
                    continue;
                }
                let start = samples[index].offset;
                let mut end = start + u64::from(samples[index].size);
                let mut next = index + 1;
                while next < samples.len() && samples[next].offset == end && end - start < (8 << 20)
                {
                    end += u64::from(samples[next].size);
                    next += 1;
                }
                buffer.resize((end - start) as usize, 0);
                let file_index = (start >> SOURCE_SHIFT) as usize;
                if input.as_ref().is_none_or(|(open, _)| *open != file_index) {
                    let source = sources
                        .get(file_index)
                        .ok_or_else(|| anyhow!("internal error: unknown media source"))?;
                    input = Some((
                        file_index,
                        BufReader::with_capacity(
                            1 << 20,
                            File::open(source)
                                .with_context(|| format!("failed to open {}", source.display()))?,
                        ),
                    ));
                }
                let (_, reader) = input
                    .as_mut()
                    .ok_or_else(|| anyhow!("the source file is not open"))?;
                reader.seek(SeekFrom::Start(start & OFFSET_MASK))?;
                reader
                    .read_exact(&mut buffer)
                    .context("the source file ends before its media data")?;
                out.write_all(&buffer)?;
                index = next;
            }
        }
        out.flush()?;
        Ok(cursor)
    })();
    if result.is_err() {
        drop(std::fs::remove_file(target));
    }
    result
}

pub fn ftyp_box(major: Kind, compatible: &[&Kind]) -> Vec<u8> {
    let mut body = major.to_vec();
    body.extend_from_slice(&0x200u32.to_be_bytes());
    for brand in compatible {
        body.extend_from_slice(*brand);
    }
    let mut out = Vec::new();
    Node::leaf(*b"ftyp", body).encode(&mut out);
    out
}

pub fn track_codec_name(track: &Track) -> &'static str {
    if &track.codec == b"mp4a"
        && sound_entry(track)
            .and_then(|entry| entry.object_type())
            .is_some_and(|object| matches!(object, 0x69 | 0x6b))
    {
        return "MPEG audio";
    }
    codec_name(track.codec)
}

pub fn codec_name(codec: Kind) -> &'static str {
    match &codec {
        b"avc1" | b"avc3" => "H.264 / AVC",
        b"hvc1" | b"hev1" => "H.265 / HEVC",
        b"av01" => "AV1",
        b"vp08" => "VP8",
        b"vp09" => "VP9",
        b"mp4v" => "MPEG-4 Part 2",
        b"mp1v" | b"m1v " | b"mpg1" => "MPEG-1 Video",
        kind if super::h264::is_mpeg12(*kind) => "MPEG-2 Video",
        b"apch" | b"apcn" | b"apcs" | b"apco" | b"ap4h" | b"ap4x" => "Apple ProRes",
        b"jpeg" | b"mjpa" | b"mjpb" => "Motion JPEG",
        kind if super::h264::is_dv(*kind) => "DV",
        b"v210" => "Uncompressed 10-bit 4:2:2",
        b"2vuy" => "Uncompressed 8-bit 4:2:2",
        b"FFV1" => "FFV1",
        b"s263" | b"h263" | b"H263" => "H.263",
        b"samr" => "AMR-NB",
        b"sawb" => "AMR-WB",
        b"theo" => "Theora",
        b"rle " => "Apple Animation",
        b"cvid" => "Cinepak",
        b"cram" => "Microsoft Video 1",
        b"mrle" => "Microsoft RLE",
        b"png " => "PNG",
        kind if super::lossless::is_ut_video(*kind)
            || super::lossless::is_other_ut_video(*kind) =>
        {
            "Ut Video"
        }
        kind if super::h264::is_dvcpro_hd(*kind) => "DVCPRO HD",
        b"mp4a" => "AAC",
        b"alac" => "Apple Lossless",
        b"ac-3" => "Dolby Digital (AC-3)",
        b"ec-3" => "Dolby Digital Plus (E-AC-3)",
        b"Opus" => "Opus",
        b"fLaC" => "FLAC",
        b".mp3" => "MP3",
        b"sowt" | b"twos" | b"lpcm" | b"ipcm" | b"fpcm" | b"in24" | b"in32" | b"fl32" | b"fl64"
        | b"raw " => "PCM",
        b"MAC3" => "MACE 3:1",
        b"MAC6" => "MACE 6:1",
        b"ima4" => "IMA ADPCM",
        b"Qclp" | b"sqcp" => "QCELP",
        b"alaw" => "A-law",
        b"ulaw" => "mu-law",
        b"tmcd" => "Timecode",
        b"tx3g" | b"text" | b"wvtt" | b"c608" => "Text",
        _ => super::codec_table::recognised_name(codec).unwrap_or("Unknown"),
    }
}

pub fn seconds_since_1904_to_iso(value: u64) -> Option<String> {
    if value == 0 {
        return None;
    }
    let unix = value as i64 - 2_082_844_800;
    jiff::Timestamp::from_second(unix)
        .ok()
        .map(|time| time.to_string())
}

pub fn now_1904() -> u64 {
    jiff::Timestamp::now().as_second().max(0) as u64 + 2_082_844_800
}

fn itunes_gapless(moov: &Node) -> Option<(u64, u64)> {
    let udta = moov.child(*b"udta")?;
    let mut bytes = Vec::new();
    udta.encode(&mut bytes);
    let name = bytes.windows(8).position(|window| window == b"iTunSMPB")?;
    let after = name + 8;
    let data = bytes
        .get(after..)?
        .windows(4)
        .position(|window| window == b"data")?
        + after;
    let text: String = bytes
        .get(data + 12..)?
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit() || **byte == b' ')
        .map(|byte| char::from(*byte))
        .collect();
    let fields: Vec<u64> = text
        .split_whitespace()
        .map(|field| u64::from_str_radix(field, 16))
        .collect::<Result<_, _>>()
        .ok()?;
    match fields.as_slice() {
        [_, priming, _, valid, ..] if *valid > 0 => Some((*priming, *valid)),
        _ => None,
    }
}

pub fn audio_edit(path: &Path) -> Option<(u32, Edit)> {
    let movie = read(path).ok()?;
    let track = movie.tracks.iter().find(|track| track.is_audio())?;
    if track.edit == Edit::default() {
        if let Some((priming, valid)) = itunes_gapless(&movie.moov) {
            let rate = track
                .sample_rate
                .filter(|rate| *rate > 0)
                .unwrap_or(track.timescale);
            let edit = Edit {
                empty: 0,
                media_time: scale(priming, rate, track.timescale) as i64,
                duration: Some(scale(valid, rate, track.timescale)),
            };
            return Some((track.timescale, edit));
        }
    }
    let edit = Edit {
        empty: 0,
        media_time: track.edit.media_time,
        duration: track
            .edit
            .duration
            .map(|duration| scale(duration, movie.timescale, track.timescale)),
    };
    Some((track.timescale, edit))
}

pub struct SoundEntry {
    pub version: u16,
    pub head: Vec<u8>,
    pub channels: u16,
    pub rate: u32,
    pub children: Vec<Node>,
}

fn descriptor(cursor: &mut Cursor<'_>) -> Result<(u8, usize)> {
    let tag = cursor.u8()?;
    let mut length = 0usize;
    for _ in 0..4 {
        let byte = cursor.u8()?;
        length = (length << 7) | usize::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            break;
        }
    }
    Ok((tag, length))
}

impl SoundEntry {
    pub fn object_type(&self) -> Option<u8> {
        let esds = self.children.iter().find(|node| &node.kind == b"esds")?;
        let (_, mut cursor) = full_box(&esds.payload).ok()?;
        let (tag, _) = descriptor(&mut cursor).ok()?;
        if tag != 3 {
            return None;
        }
        cursor.skip(2).ok()?;
        let flags = cursor.u8().ok()?;
        if flags & 0x80 != 0 {
            cursor.skip(2).ok()?;
        }
        if flags & 0x40 != 0 {
            let length = cursor.u8().ok()?;
            cursor.skip(usize::from(length)).ok()?;
        }
        if flags & 0x20 != 0 {
            cursor.skip(2).ok()?;
        }
        let (tag, _) = descriptor(&mut cursor).ok()?;
        (tag == 4).then(|| cursor.u8().ok()).flatten()
    }

    pub fn decoder_config(&self) -> Option<Vec<u8>> {
        let esds = self.children.iter().find(|node| &node.kind == b"esds")?;
        let (_, mut cursor) = full_box(&esds.payload).ok()?;
        let (tag, _) = descriptor(&mut cursor).ok()?;
        if tag != 3 {
            return None;
        }
        cursor.skip(2).ok()?;
        let flags = cursor.u8().ok()?;
        if flags & 0x80 != 0 {
            cursor.skip(2).ok()?;
        }
        if flags & 0x40 != 0 {
            let length = cursor.u8().ok()?;
            cursor.skip(usize::from(length)).ok()?;
        }
        if flags & 0x20 != 0 {
            cursor.skip(2).ok()?;
        }
        let (tag, _) = descriptor(&mut cursor).ok()?;
        if tag != 4 {
            return None;
        }
        cursor.skip(13).ok()?;
        let (tag, length) = descriptor(&mut cursor).ok()?;
        if tag != 5 || length < 2 {
            return None;
        }
        cursor.take(length).ok().map(<[u8]>::to_vec)
    }

    pub fn iso_stsd(&self, kind: Kind) -> Vec<u8> {
        let mut entry = self.head.clone();
        entry.extend_from_slice(&[0; 8]);
        entry.extend_from_slice(&self.channels.to_be_bytes());
        entry.extend_from_slice(&16u16.to_be_bytes());
        entry.extend_from_slice(&[0; 4]);
        entry.extend_from_slice(&(self.rate.min(65_535) << 16).to_be_bytes());
        for child in &self.children {
            if matches!(
                &child.kind,
                b"esds" | b"alac" | b"dOps" | b"dfLa" | b"dac3" | b"dec3"
            ) {
                child.encode(&mut entry);
            }
        }
        let mut stsd = vec![0, 0, 0, 0];
        stsd.extend_from_slice(&1u32.to_be_bytes());
        Node::leaf(kind, entry).encode(&mut stsd);
        stsd
    }
}

pub fn sound_entry(track: &Track) -> Option<SoundEntry> {
    let stsd = track.node.find(&[b"mdia", b"minf", b"stbl", b"stsd"])?;
    let mut cursor = Cursor::new(stsd.payload.get(8..)?);
    let size = cursor.u32().ok()? as usize;
    cursor.skip(4).ok()?;
    let payload = cursor.take(size.checked_sub(8)?).ok()?;
    let mut fields = Cursor::new(payload);
    let head = fields.take(8).ok()?.to_vec();
    let version = fields.u16().ok()?;
    fields.skip(6).ok()?;
    let channels = fields.u16().ok()?;
    fields.skip(6).ok()?;
    let rate = fields.u32().ok()? >> 16;
    let start = match version {
        0 => 28,
        1 => 44,
        2 => 64,
        _ => return None,
    };
    let mut children = Node::parse_all(payload.get(start..)?, 0).ok()?;
    let nested: Vec<Node> = children
        .iter()
        .filter(|node| &node.kind == b"wave")
        .filter_map(|node| Node::parse_all(&node.payload, 0).ok())
        .flatten()
        .collect();
    children.extend(nested);
    let rate = if version == 2 || rate == 0 {
        track
            .sample_rate
            .filter(|rate| *rate > 0)
            .unwrap_or(track.timescale)
    } else {
        rate
    };
    Some(SoundEntry {
        version,
        head,
        channels,
        rate,
        children,
    })
}

#[cfg(test)]
mod tests {
    use super::needs_wide_offsets;

    #[test]
    fn chunk_offsets_go_64_bit_exactly_when_media_ends_past_4_gib() {
        let limit = u64::from(u32::MAX);
        assert!(!needs_wide_offsets(40 + 8, limit - 48));
        assert!(needs_wide_offsets(40 + 8, limit - 47));
        assert!(needs_wide_offsets(80 << 20, limit - (70 << 20)));
        assert!(!needs_wide_offsets(1 << 20, 3 << 30));
    }
}
