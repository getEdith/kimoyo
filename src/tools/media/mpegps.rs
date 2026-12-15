use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};

use super::mpegts::{Times, timestamp};

const PACK: u8 = 0xba;
const SYSTEM: u8 = 0xbb;
const END: u8 = 0xb9;
const PRIVATE_1: u8 = 0xbd;
const RESYNC_LIMIT: u64 = 1 << 20;

pub fn is_program_stream(head: &[u8]) -> bool {
    head.len() >= 5
        && head[..4] == [0, 0, 1, PACK]
        && (head[4] & 0xc0 == 0x40 || head[4] & 0xf0 == 0x20)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StreamKey {
    pub stream_id: u8,
    pub sub_id: Option<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub vpos: u64,
    pub fpos: u64,
    pub length: u32,
    pub times: Times,
}

#[derive(Default)]
pub struct StreamIndex {
    pub pieces: Vec<Piece>,
    pub length: u64,
    pub lpcm: Option<[u8; 3]>,
}

pub struct Scan {
    pub mpeg2: bool,
    pub order: Vec<StreamKey>,
    pub streams: HashMap<StreamKey, StreamIndex>,
}

fn mpeg1_header(body: &[u8]) -> Option<(usize, Times)> {
    let mut at = 0;
    while body.get(at) == Some(&0xff) {
        at += 1;
    }
    if body.get(at)? & 0xc0 == 0x40 {
        at += 2;
    }
    let flag = *body.get(at)?;
    match flag >> 4 {
        2 => Some((
            at + 5,
            Times {
                pts: timestamp(body.get(at..)?),
                dts: None,
            },
        )),
        3 => Some((
            at + 10,
            Times {
                pts: timestamp(body.get(at..)?),
                dts: timestamp(body.get(at + 5..)?),
            },
        )),
        _ if flag == 0x0f => Some((at + 1, Times::default())),
        _ => None,
    }
}

fn mpeg2_header(body: &[u8]) -> Option<(usize, Times)> {
    let flags = *body.get(1)?;
    let length = usize::from(*body.get(2)?);
    let times = match flags >> 6 {
        2 => Times {
            pts: timestamp(body.get(3..)?),
            dts: None,
        },
        3 => Times {
            pts: timestamp(body.get(3..)?),
            dts: timestamp(body.get(8..)?),
        },
        _ => Times::default(),
    };
    Some((3 + length, times))
}

fn payload_start(body: &[u8]) -> Option<(usize, Times)> {
    if body.first()? & 0xc0 == 0x80 {
        mpeg2_header(body)
    } else {
        mpeg1_header(body)
    }
}

fn wanted(stream_id: u8) -> bool {
    stream_id == PRIVATE_1 || (0xc0..=0xef).contains(&stream_id)
}

fn sub_header(sub_id: u8) -> Option<usize> {
    match sub_id {
        0x80..=0x8f => Some(4),
        0xa0..=0xa7 => Some(7),
        _ => None,
    }
}

pub fn scan(path: &Path) -> Result<Scan> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut file = BufReader::with_capacity(1 << 20, file);
    let mut streams: HashMap<StreamKey, StreamIndex> = HashMap::new();
    let mut order = Vec::new();
    let mut mpeg2 = false;
    let mut position = 0u64;
    let mut head = [0u8; 6];
    let mut body = Vec::new();
    let mut lost = 0u64;
    while position + 4 <= size {
        file.seek(SeekFrom::Start(position))?;
        let got = read_full(&mut file, &mut head)?;
        if got < 4 || head[..3] != [0, 0, 1] {
            position += 1;
            lost += 1;
            if lost > RESYNC_LIMIT {
                break;
            }
            continue;
        }
        let code = head[3];
        if code == END {
            position += 4;
            continue;
        }
        if code == PACK {
            let mut pack = [0u8; 14];
            file.seek(SeekFrom::Start(position))?;
            if read_full(&mut file, &mut pack)? < 12 {
                break;
            }
            if pack[4] & 0xc0 == 0x40 {
                mpeg2 = true;
                position += 14 + u64::from(pack[13] & 7);
            } else {
                position += 12;
            }
            lost = 0;
            continue;
        }
        if code < SYSTEM || got < 6 {
            position += 1;
            continue;
        }
        let length = u64::from(u16::from_be_bytes([head[4], head[5]]));
        let start = position + 6;
        position = start + length;
        lost = 0;
        if !wanted(code) || length == 0 {
            continue;
        }
        body.resize(length as usize, 0);
        file.seek(SeekFrom::Start(start))?;
        if read_full(&mut file, &mut body)? < body.len() {
            break;
        }
        let Some((mut skip, times)) = payload_start(&body) else {
            continue;
        };
        let mut key = StreamKey {
            stream_id: code,
            sub_id: None,
        };
        let mut lpcm = None;
        if code == PRIVATE_1 {
            let Some(&sub_id) = body.get(skip) else {
                continue;
            };
            let Some(extra) = sub_header(sub_id) else {
                continue;
            };
            if (0xa0..=0xa7).contains(&sub_id) {
                lpcm = body
                    .get(skip + 4..skip + 7)
                    .map(|info| [info[0], info[1], info[2]]);
            }
            key.sub_id = Some(sub_id);
            skip += extra;
        }
        if skip >= body.len() {
            continue;
        }
        let index = streams.entry(key).or_insert_with(|| {
            order.push(key);
            StreamIndex::default()
        });
        if index.lpcm.is_none() {
            index.lpcm = lpcm;
        }
        let piece_length = (body.len() - skip) as u32;
        index.pieces.push(Piece {
            vpos: index.length,
            fpos: start + skip as u64,
            length: piece_length,
            times,
        });
        index.length += u64::from(piece_length);
    }
    Ok(Scan {
        mpeg2,
        order,
        streams,
    })
}

fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..])? {
            0 => break,
            count => filled += count,
        }
    }
    Ok(filled)
}

pub struct View {
    file: BufReader<File>,
    pieces: Arc<[Piece]>,
    length: u64,
    vpos: u64,
    piece: usize,
    within: u64,
    at: Option<u64>,
}

impl View {
    pub fn open(path: &Path, pieces: Arc<[Piece]>, length: u64) -> io::Result<Self> {
        Ok(Self {
            file: BufReader::with_capacity(1 << 16, File::open(path)?),
            pieces,
            length,
            vpos: 0,
            piece: 0,
            within: 0,
            at: None,
        })
    }

    pub fn len(&self) -> u64 {
        self.length
    }
}

impl Read for View {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while let Some(piece) = self.pieces.get(self.piece) {
            let left = u64::from(piece.length) - self.within;
            if left == 0 {
                self.piece += 1;
                self.within = 0;
                continue;
            }
            let count = (buffer.len() as u64).min(left) as usize;
            let wanted = piece.fpos + self.within;
            if self.at != Some(wanted) {
                self.file.seek(SeekFrom::Start(wanted))?;
            }
            let got = self.file.read(&mut buffer[..count])?;
            if got == 0 {
                return Ok(0);
            }
            self.at = Some(wanted + got as u64);
            self.within += got as u64;
            self.vpos += got as u64;
            return Ok(got);
        }
        Ok(0)
    }
}

impl Seek for View {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let target = match position {
            SeekFrom::Start(target) => target,
            SeekFrom::End(delta) => self.length.saturating_add_signed(delta),
            SeekFrom::Current(delta) => self.vpos.saturating_add_signed(delta),
        }
        .min(self.length);
        let piece = self
            .pieces
            .partition_point(|piece| piece.vpos <= target)
            .saturating_sub(1);
        self.piece = piece;
        self.within = self
            .pieces
            .get(piece)
            .map_or(0, |found| target - found.vpos);
        self.vpos = target;
        Ok(target)
    }
}
