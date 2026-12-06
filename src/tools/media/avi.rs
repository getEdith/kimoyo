use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result};
use symphonia::core::io::MediaSource;

use crate::spec::unsupported;

const LIST_DEPTH: usize = 4;

pub struct AviAudio {
    pub format_tag: u16,
    pub format: Vec<u8>,
    pub parts: Vec<(u64, u32)>,
}

pub fn is_avi(path: &Path) -> bool {
    let mut head = [0u8; 12];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok()
        && &head[..4] == b"RIFF"
        && &head[8..] == b"AVI "
}

struct Walker<'a> {
    file: &'a mut BufReader<File>,
    position: u64,
    wanted: Option<[u8; 4]>,
    audio_stream: Option<usize>,
    streams: usize,
    pending_audio: bool,
    format_tag: u16,
    format: Vec<u8>,
    parts: Vec<(u64, u32)>,
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at + 4).map_or(0, |raw| {
        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
    })
}

impl Walker<'_> {
    fn goto(&mut self, at: u64) -> io::Result<()> {
        if at != self.position {
            match i64::try_from(at)
                .ok()
                .zip(i64::try_from(self.position).ok())
            {
                Some((to, from)) => self.file.seek_relative(to - from)?,
                None => drop(self.file.seek(SeekFrom::Start(at))?),
            }
            self.position = at;
        }
        Ok(())
    }

    fn fill(&mut self, at: u64, buffer: &mut [u8]) -> io::Result<()> {
        self.goto(at)?;
        self.file.read_exact(buffer)?;
        self.position += buffer.len() as u64;
        Ok(())
    }

    fn chunk_header(&mut self, at: u64) -> io::Result<([u8; 4], u32)> {
        let mut header = [0u8; 8];
        self.fill(at, &mut header)?;
        Ok((
            [header[0], header[1], header[2], header[3]],
            u32_at(&header, 4),
        ))
    }

    fn payload(&mut self, at: u64, size: u32) -> io::Result<Vec<u8>> {
        let mut data = vec![0u8; size.min(1 << 16) as usize];
        self.fill(at, &mut data)?;
        Ok(data)
    }

    fn walk(&mut self, start: u64, end: u64, depth: usize, in_movi: bool) -> io::Result<()> {
        let mut at = start;
        while at + 8 <= end {
            let Ok((id, size)) = self.chunk_header(at) else {
                break;
            };
            let data = at + 8;
            let next = data + u64::from(size) + u64::from(size & 1);
            let available = end.saturating_sub(data);
            let size = size.min(u32::try_from(available).unwrap_or(u32::MAX));
            match &id {
                b"LIST" | b"RIFF" if depth < LIST_DEPTH && size >= 4 => {
                    let kind = self.payload(data, 4)?;
                    let movi = in_movi || kind == b"movi";
                    if kind == b"strl" {
                        self.pending_audio = false;
                        self.streams += 1;
                    }
                    self.walk(data + 4, data + u64::from(size), depth + 1, movi)?;
                }
                b"strh" => {
                    let header = self.payload(data, size)?;
                    if header.get(..4) == Some(b"auds") && self.audio_stream.is_none() {
                        let index = self.streams.saturating_sub(1);
                        self.audio_stream = Some(index);
                        let tag = format!("{:02}wb", index % 100);
                        let bytes = tag.as_bytes();
                        self.wanted = Some([bytes[0], bytes[1], bytes[2], bytes[3]]);
                        self.pending_audio = true;
                    }
                }
                b"strf" if self.pending_audio => {
                    self.format = self.payload(data, size)?;
                    self.format_tag = self
                        .format
                        .get(..2)
                        .map_or(0, |raw| u16::from_le_bytes([raw[0], raw[1]]));
                    self.pending_audio = false;
                }
                _ if in_movi && self.wanted == Some(id) && size > 0 => {
                    self.parts.push((data, size));
                }
                _ => {}
            }
            at = next;
        }
        Ok(())
    }
}

pub fn read(path: &Path) -> Result<AviAudio> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let length = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let mut reader = BufReader::new(file);
    let mut walker = Walker {
        file: &mut reader,
        position: 0,
        wanted: None,
        audio_stream: None,
        streams: 0,
        pending_audio: false,
        format_tag: 0,
        format: Vec::new(),
        parts: Vec::new(),
    };
    walker
        .walk(0, length, 0, false)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if walker.audio_stream.is_none() || walker.format.len() < 16 {
        return Err(unsupported(format!(
            "cannot read {} as audio: the AVI file has no audio track",
            path.display()
        )));
    }
    if walker.parts.is_empty() {
        return Err(unsupported(format!(
            "cannot read {} as audio: the AVI audio track holds no data",
            path.display()
        )));
    }
    Ok(AviAudio {
        format_tag: walker.format_tag,
        format: walker.format,
        parts: walker.parts,
    })
}

pub fn wav_header(format: &[u8], data_len: u64) -> Vec<u8> {
    let mut fmt = format.to_vec();
    if fmt.len() % 2 == 1 {
        fmt.push(0);
    }
    let data_len = u32::try_from(data_len).unwrap_or(u32::MAX);
    let riff = 4 + 8 + fmt.len() as u32 + 8;
    let mut header = Vec::with_capacity(fmt.len() + 28);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&riff.saturating_add(data_len).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    header.extend_from_slice(&fmt);
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_len.to_le_bytes());
    header
}

pub struct Segments {
    file: File,
    header: Vec<u8>,
    parts: Vec<(u64, u64, u32)>,
    total: u64,
    position: u64,
}

impl Segments {
    pub fn new(file: File, header: Vec<u8>, parts: &[(u64, u32)]) -> Self {
        let mut start = header.len() as u64;
        let mut mapped = Vec::with_capacity(parts.len());
        for &(offset, size) in parts {
            mapped.push((start, offset, size));
            start += u64::from(size);
        }
        Self {
            file,
            header,
            parts: mapped,
            total: start,
            position: 0,
        }
    }

    pub fn data_len(parts: &[(u64, u32)]) -> u64 {
        parts.iter().map(|(_, size)| u64::from(*size)).sum()
    }
}

impl Read for Segments {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.position >= self.total {
            return Ok(0);
        }
        let header_len = self.header.len() as u64;
        if self.position < header_len {
            let from = self.position as usize;
            let count = (self.header.len() - from).min(buffer.len());
            buffer[..count].copy_from_slice(&self.header[from..from + count]);
            self.position += count as u64;
            return Ok(count);
        }
        let index = self
            .parts
            .partition_point(|(start, _, _)| *start <= self.position)
            .saturating_sub(1);
        let Some(&(start, offset, size)) = self.parts.get(index) else {
            return Ok(0);
        };
        let within = self.position - start;
        let left = u64::from(size) - within;
        let count = (left.min(buffer.len() as u64)) as usize;
        self.file.seek(SeekFrom::Start(offset + within))?;
        let read = self.file.read(&mut buffer[..count])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for Segments {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(at) => i128::from(at),
            SeekFrom::End(delta) => i128::from(self.total) + i128::from(delta),
            SeekFrom::Current(delta) => i128::from(self.position) + i128::from(delta),
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before the start of the audio",
            ));
        }
        self.position = u64::try_from(target).unwrap_or(u64::MAX);
        Ok(self.position)
    }
}

impl MediaSource for Segments {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.total)
    }
}
