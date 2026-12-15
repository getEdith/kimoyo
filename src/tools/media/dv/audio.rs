use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use super::{BLOCK, Format, Hd, SEQUENCE};

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub file: u64,
    pub virtual_start: u64,
    pub samples: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    pub channels: u16,
    pub linear_48k: bool,
}

const SOURCE_PACK: u8 = 0x50;
const PACK_BLOCK: usize = 6 + 3 * 16;

fn source_pack(sequence: &[u8]) -> Option<&[u8]> {
    (0..9)
        .filter_map(|group| {
            sequence.get(BLOCK * (6 + group * 16) + 3..BLOCK * (6 + group * 16) + 8)
        })
        .find(|pack| pack[0] == SOURCE_PACK)
}

pub fn sound(frame: &[u8], format: &Format) -> Option<Sound> {
    let pack = source_pack(frame)?;
    let pairs = match format.hd {
        None => format.channels,
        Some(Hd::Progressive) => return None,
        Some(Hd::Interlaced) => (0..format.channels)
            .take_while(|channel| {
                frame
                    .get(channel * format.sequences * SEQUENCE..)
                    .and_then(source_pack)
                    .is_some()
            })
            .count(),
    };
    Some(Sound {
        channels: 2 * pairs as u16,
        linear_48k: pack[4].trailing_zeros() >= 6,
    })
}

pub fn pack_offset() -> u64 {
    (BLOCK * PACK_BLOCK) as u64
}

pub fn samples_in(pack: &[u8], format: &Format) -> u32 {
    let (base, capacity) = if format.sequences == 10 {
        (1580, 1620)
    } else {
        (1896, 1944)
    };
    if pack.first() != Some(&SOURCE_PACK) {
        return base;
    }
    (base + u32::from(pack[1] & 0x3f)).min(capacity)
}

pub fn decode(frame: &[u8], format: &Format, channels: usize, samples: usize) -> Vec<u8> {
    let half = format.sequences / 2;
    let per_byte_pair = 9 * half;
    let mut out = Vec::with_capacity(samples * channels * 2);
    for n in 0..samples {
        for channel in 0..channels {
            let sequence = (n / 3 + 2 * (n % 3)) % half + (channel % 2) * half;
            let block = 3 * (n % 3) + (n % per_byte_pair) / (3 * half);
            let at = ((channel / 2) * format.sequences + sequence) * SEQUENCE
                + BLOCK * (6 + block * 16)
                + 8
                + 2 * (n / per_byte_pair);
            match frame.get(at..at + 2) {
                Some([0x80, 0x00]) | None => out.extend_from_slice(&[0, 0]),
                Some(pair) => out.extend_from_slice(pair),
            }
        }
    }
    out
}

pub struct View {
    file: BufReader<File>,
    format: Format,
    channels: usize,
    frames: Arc<[Frame]>,
    length: u64,
    position: u64,
    cached: Option<(usize, Vec<u8>)>,
}

impl View {
    pub fn open(
        path: &Path,
        format: Format,
        channels: usize,
        frames: Arc<[Frame]>,
        length: u64,
    ) -> io::Result<Self> {
        Ok(Self {
            file: BufReader::new(File::open(path)?),
            format,
            channels,
            frames,
            length,
            position: 0,
            cached: None,
        })
    }

    fn load(&mut self, index: usize) -> io::Result<&[u8]> {
        if self.cached.as_ref().is_none_or(|(at, _)| *at != index) {
            let frame = self.frames[index];
            let mut bytes = vec![0u8; self.format.frame_size()];
            self.file.seek(SeekFrom::Start(frame.file))?;
            self.file.read_exact(&mut bytes)?;
            let pcm = decode(&bytes, &self.format, self.channels, frame.samples as usize);
            self.cached = Some((index, pcm));
        }
        Ok(self
            .cached
            .as_ref()
            .map(|(_, pcm)| pcm.as_slice())
            .unwrap_or_default())
    }
}

impl Read for View {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.length || buffer.is_empty() {
            return Ok(0);
        }
        let index = self
            .frames
            .partition_point(|frame| frame.virtual_start <= self.position)
            .saturating_sub(1);
        let start = self.frames[index].virtual_start;
        let skip = (self.position - start) as usize;
        let pcm = self.load(index)?;
        let available = pcm.len().saturating_sub(skip);
        let count = available.min(buffer.len());
        buffer[..count].copy_from_slice(&pcm[skip..skip + count]);
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for View {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let target = match position {
            SeekFrom::Start(at) => i128::from(at),
            SeekFrom::Current(delta) => i128::from(self.position) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.length) + i128::from(delta),
        };
        self.position = u64::try_from(target.max(0)).unwrap_or(u64::MAX);
        Ok(self.position)
    }
}
