use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use anyhow::{Context, Result, anyhow};

use super::picture_format::HdrMetadata;

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const SEEK_POSITION: u32 = 0x53AC;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
const CUES: u32 = 0x1C53_BB6B;
const SIMPLE_BLOCK: u32 = 0xA3;
const CLUSTER_SPAN_MS: u64 = 30_000;
const CLUSTER_BYTES: u64 = 32 << 20;

pub enum Kind {
    Video {
        width: usize,
        height: usize,
        colour: Option<(u8, u8, u8)>,
        hdr: HdrMetadata,
    },
    Audio {
        rate: u32,
        channels: usize,
    },
}

pub struct TrackSpec {
    pub kind: Kind,
    pub codec_id: &'static str,
    pub private: Vec<u8>,
    pub default_duration_ns: Option<u64>,
    pub codec_delay_ns: u64,
    pub seek_pre_roll_ns: u64,
}

pub enum Payload {
    File {
        source: usize,
        offset: u64,
        size: u32,
    },
    Bytes(Vec<u8>),
}

impl Payload {
    fn size(&self) -> u64 {
        match self {
            Self::File { size, .. } => u64::from(*size),
            Self::Bytes(bytes) => bytes.len() as u64,
        }
    }
}

pub struct Block {
    pub track: usize,
    pub time_ns: u64,
    pub key: bool,
    pub payload: Payload,
}

impl Block {
    const fn ms(&self) -> u64 {
        milliseconds(self.time_ns)
    }
}

const fn milliseconds(time_ns: u64) -> u64 {
    (time_ns + 500_000) / 1_000_000
}

fn id_bytes(id: u32) -> Vec<u8> {
    let bytes = id.to_be_bytes();
    let skip = bytes.iter().take_while(|byte| **byte == 0).count().min(3);
    bytes[skip..].to_vec()
}

fn size_bytes(size: u64) -> Vec<u8> {
    let mut length = 1;
    while length < 8 && size >= (1u64 << (7 * length)) - 1 {
        length += 1;
    }
    let marked = size | (1u64 << (7 * length));
    marked.to_be_bytes()[8 - length..].to_vec()
}

fn fixed_size(size: u64) -> [u8; 8] {
    let mut out = size.to_be_bytes();
    out[0] = 0x01;
    out
}

fn element(out: &mut Vec<u8>, id: u32, body: &[u8]) {
    out.extend_from_slice(&id_bytes(id));
    out.extend_from_slice(&size_bytes(body.len() as u64));
    out.extend_from_slice(body);
}

fn uint(out: &mut Vec<u8>, id: u32, value: u64) {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().take_while(|byte| **byte == 0).count().min(7);
    element(out, id, &bytes[skip..]);
}

fn float(out: &mut Vec<u8>, id: u32, value: f64) {
    element(out, id, &value.to_be_bytes());
}

fn nested(out: &mut Vec<u8>, id: u32, build: impl FnOnce(&mut Vec<u8>)) {
    let mut body = Vec::new();
    build(&mut body);
    element(out, id, &body);
}

fn ebml_header(doc_type: &str) -> Vec<u8> {
    let mut out = Vec::new();
    nested(&mut out, EBML, |body| {
        uint(body, 0x4286, 1);
        uint(body, 0x42F7, 1);
        uint(body, 0x42F2, 4);
        uint(body, 0x42F3, 8);
        element(body, 0x4282, doc_type.as_bytes());
        uint(body, 0x4287, 4);
        uint(body, 0x4285, 2);
    });
    out
}

fn seek_head(positions: [(u32, u64); 3]) -> Vec<u8> {
    let mut out = Vec::new();
    nested(&mut out, SEEK_HEAD, |body| {
        for (id, position) in positions {
            nested(body, SEEK, |seek| {
                element(seek, SEEK_ID, &id_bytes(id));
                element(seek, SEEK_POSITION, &position.to_be_bytes());
            });
        }
    });
    out
}

fn info(duration_ms: f64) -> Vec<u8> {
    let mut out = Vec::new();
    nested(&mut out, INFO, |body| {
        uint(body, 0x2A_D7B1, 1_000_000);
        element(body, 0x4D80, b"kimoyo");
        element(body, 0x5741, b"kimoyo");
        float(body, 0x4489, duration_ms);
    });
    out
}

fn track_entry(out: &mut Vec<u8>, number: usize, spec: &TrackSpec) {
    nested(out, 0xAE, |body| {
        uint(body, 0xD7, number as u64);
        uint(body, 0x73C5, number as u64);
        uint(
            body,
            0x83,
            match spec.kind {
                Kind::Video { .. } => 1,
                Kind::Audio { .. } => 2,
            },
        );
        uint(body, 0x9C, 0);
        element(body, 0x22_B59C, b"und");
        element(body, 0x86, spec.codec_id.as_bytes());
        if !spec.private.is_empty() {
            element(body, 0x63A2, &spec.private);
        }
        if let Some(duration) = spec.default_duration_ns {
            uint(body, 0x23_E383, duration);
        }
        if spec.codec_delay_ns > 0 {
            uint(body, 0x56AA, spec.codec_delay_ns);
        }
        if spec.seek_pre_roll_ns > 0 {
            uint(body, 0x56BB, spec.seek_pre_roll_ns);
        }
        match spec.kind {
            Kind::Video {
                width,
                height,
                colour,
                hdr,
            } => nested(body, 0xE0, |video| {
                uint(video, 0xB0, width as u64);
                uint(video, 0xBA, height as u64);
                if colour.is_some() || !hdr.is_empty() {
                    nested(video, 0x55B0, |body| colour_elements(body, colour, hdr));
                }
            }),
            Kind::Audio { rate, channels } => nested(body, 0xE1, |audio| {
                float(audio, 0xB5, f64::from(rate));
                uint(audio, 0x9F, channels as u64);
            }),
        }
    });
}

fn colour_elements(body: &mut Vec<u8>, colour: Option<(u8, u8, u8)>, hdr: HdrMetadata) {
    if let Some((primaries, transfer, matrix)) = colour {
        uint(body, 0x55B1, u64::from(matrix));
        uint(body, 0x55B9, 1);
        uint(body, 0x55BA, u64::from(transfer));
        uint(body, 0x55BB, u64::from(primaries));
    }
    if let Some(light) = hdr.light {
        uint(body, 0x55BC, u64::from(light.max_cll));
        uint(body, 0x55BD, u64::from(light.max_fall));
    }
    if let Some(display) = hdr.mastering {
        nested(body, 0x55D0, |mastering| {
            for (id, value) in (0x55D1..).zip(
                [
                    display.red(),
                    display.green(),
                    display.blue(),
                    display.white(),
                ]
                .into_iter()
                .flatten()
                .chain([display.max_nits(), display.min_nits()]),
            ) {
                float(mastering, id, value);
            }
        });
    }
}

fn tracks(specs: &[TrackSpec]) -> Vec<u8> {
    let mut out = Vec::new();
    nested(&mut out, TRACKS, |body| {
        for (index, spec) in specs.iter().enumerate() {
            track_entry(body, index + 1, spec);
        }
    });
    out
}

fn in_decode_order(blocks: &[Block]) -> Vec<(u64, &Block)> {
    let mut earliest_left = HashMap::new();
    let mut ordered: Vec<(u64, &Block)> = blocks
        .iter()
        .rev()
        .map(|block| {
            let due = earliest_left.entry(block.track).or_insert(block.time_ns);
            *due = block.time_ns.min(*due);
            (*due, block)
        })
        .collect();
    ordered.reverse();
    ordered.sort_by_key(|(due, block)| (*due, block.track));
    ordered
}

struct Cluster {
    start_ms: u64,
    blocks: Vec<usize>,
    key: bool,
}

fn clusters(blocks: &[(u64, &Block)], cue_track: usize) -> Vec<Cluster> {
    let mut list: Vec<Cluster> = Vec::new();
    let mut bytes = 0u64;
    for (index, (due, block)) in blocks.iter().enumerate() {
        let time = milliseconds(*due);
        let key = block.key && block.track == cue_track;
        let split = match list.last() {
            None => true,
            Some(cluster) => {
                key || time.saturating_sub(cluster.start_ms) >= CLUSTER_SPAN_MS
                    || bytes >= CLUSTER_BYTES
            }
        };
        if split {
            let first = list.is_empty();
            list.push(Cluster {
                start_ms: time,
                blocks: Vec::new(),
                key: key || first,
            });
            bytes = 0;
        }
        bytes += block.payload.size();
        if let Some(cluster) = list.last_mut() {
            cluster.blocks.push(index);
        }
    }
    list
}

fn block_head(block: &Block, cluster_ms: u64) -> Result<Vec<u8>> {
    let relative = i16::try_from(block.ms() - cluster_ms)
        .map_err(|_| anyhow!("internal error: a Matroska block is too far from its cluster"))?;
    let mut head = Vec::with_capacity(4);
    head.push(0x80 | block.track as u8);
    head.extend_from_slice(&relative.to_be_bytes());
    head.push(if block.key { 0x80 } else { 0 });
    Ok(head)
}

pub struct Summary {
    pub bytes: u64,
}

pub fn write(
    target: &Path,
    doc_type: &str,
    specs: &[TrackSpec],
    blocks: &[Block],
    sources: &[&Path],
    duration_ms: f64,
) -> Result<Summary> {
    if specs.is_empty() || specs.len() > 126 {
        return Err(anyhow!(
            "internal error: a Matroska file needs 1 to 126 tracks"
        ));
    }
    let blocks = in_decode_order(blocks);
    let cue_track = specs
        .iter()
        .position(|spec| matches!(spec.kind, Kind::Video { .. }))
        .map_or(1, |index| index + 1);
    let mut readers = sources
        .iter()
        .map(|path| {
            File::open(path)
                .map(BufReader::new)
                .with_context(|| format!("failed to open {}", path.display()))
        })
        .collect::<Result<Vec<_>>>()?;
    let file =
        File::create(target).with_context(|| format!("failed to create {}", target.display()))?;
    let mut out = BufWriter::with_capacity(1 << 20, file);
    let header = ebml_header(doc_type);
    out.write_all(&header)?;
    out.write_all(&id_bytes(SEGMENT))?;
    let size_at = header.len() as u64 + 4;
    out.write_all(&fixed_size(0))?;
    let segment_start = size_at + 8;
    let info = info(duration_ms);
    let tracks = tracks(specs);
    let placeholder = seek_head([(INFO, 0), (TRACKS, 0), (CUES, 0)]);
    let info_at = placeholder.len() as u64;
    let tracks_at = info_at + info.len() as u64;
    out.write_all(&placeholder)?;
    out.write_all(&info)?;
    out.write_all(&tracks)?;
    let mut position = tracks_at + tracks.len() as u64;
    let mut cues = Vec::new();
    let mut buffer = Vec::new();
    for cluster in clusters(&blocks, cue_track) {
        let mut head = Vec::new();
        uint(&mut head, 0xE7, cluster.start_ms);
        let mut heads = Vec::with_capacity(cluster.blocks.len());
        let mut body_size = head.len() as u64;
        for &index in &cluster.blocks {
            let block = blocks[index].1;
            let lead = block_head(block, cluster.start_ms)?;
            let length = lead.len() as u64 + block.payload.size();
            let mut prefix = id_bytes(SIMPLE_BLOCK);
            prefix.extend_from_slice(&size_bytes(length));
            prefix.extend_from_slice(&lead);
            body_size += prefix.len() as u64 + block.payload.size();
            heads.push(prefix);
        }
        if cluster.key {
            cues.push((cluster.start_ms, position));
        }
        let mut opening = id_bytes(CLUSTER);
        opening.extend_from_slice(&size_bytes(body_size));
        out.write_all(&opening)?;
        out.write_all(&head)?;
        for (&index, prefix) in cluster.blocks.iter().zip(&heads) {
            out.write_all(prefix)?;
            match &blocks[index].1.payload {
                Payload::Bytes(bytes) => out.write_all(bytes)?,
                Payload::File {
                    source,
                    offset,
                    size,
                } => {
                    let reader = readers
                        .get_mut(*source)
                        .ok_or_else(|| anyhow!("internal error: unknown block source"))?;
                    reader.seek(SeekFrom::Start(*offset))?;
                    buffer.resize(*size as usize, 0);
                    reader
                        .read_exact(&mut buffer)
                        .context("failed to read encoded media data")?;
                    out.write_all(&buffer)?;
                }
            }
        }
        position += opening.len() as u64 + body_size;
    }
    let cues_at = position;
    let mut cue_bytes = Vec::new();
    nested(&mut cue_bytes, CUES, |body| {
        for (time, cluster) in &cues {
            nested(body, 0xBB, |point| {
                uint(point, 0xB3, *time);
                nested(point, 0xB7, |positions| {
                    uint(positions, 0xF7, cue_track as u64);
                    uint(positions, 0xF1, *cluster);
                });
            });
        }
    });
    out.write_all(&cue_bytes)?;
    position += cue_bytes.len() as u64;
    out.seek(SeekFrom::Start(size_at))?;
    out.write_all(&fixed_size(position))?;
    out.seek(SeekFrom::Start(segment_start))?;
    out.write_all(&seek_head([
        (INFO, info_at),
        (TRACKS, tracks_at),
        (CUES, cues_at),
    ]))?;
    out.flush()?;
    Ok(Summary {
        bytes: segment_start + position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_the_shortest_vint() {
        assert_eq!(size_bytes(0), vec![0x80]);
        assert_eq!(size_bytes(126), vec![0xFE]);
        assert_eq!(size_bytes(127), vec![0x40, 0x7F]);
        assert_eq!(size_bytes(300), vec![0x41, 0x2C]);
        assert_eq!(id_bytes(0xA3), vec![0xA3]);
        assert_eq!(id_bytes(SEGMENT), vec![0x18, 0x53, 0x80, 0x67]);
    }
}
