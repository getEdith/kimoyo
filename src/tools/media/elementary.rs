use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::Result;
use symphonia::core::codecs::audio::AudioCodecId;
use symphonia::core::codecs::audio::well_known::{CODEC_ID_AC3, CODEC_ID_DCA, CODEC_ID_EAC3};
use symphonia::core::packet::Packet;
use symphonia::core::units::{Duration, Timestamp};

use super::{ac3, dts};

const HEAD: usize = 64;
const SNIFF: u64 = 40_000;
const CHUNK: usize = 1 << 16;
const SEARCH_LIMIT: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ac3,
    Dts,
}

pub struct Stream {
    pub codec: AudioCodecId,
    pub rate: u32,
    pub label: &'static str,
}

fn is_sync(kind: Kind, data: &[u8]) -> bool {
    match kind {
        Kind::Ac3 => data.starts_with(&ac3::SYNC),
        Kind::Dts => dts::is_sync(data),
    }
}

fn frame_len(kind: Kind, data: &[u8]) -> Option<usize> {
    match kind {
        Kind::Ac3 => ac3::frame_len(data),
        Kind::Dts => dts::frame_len(data),
    }
}

pub fn identify(data: &[u8]) -> Option<(Kind, Stream)> {
    if let Some((rate, eac3)) = ac3::stream_info(data) {
        let (codec, label) = if eac3 {
            (CODEC_ID_EAC3, "E-AC-3")
        } else {
            (CODEC_ID_AC3, "AC-3")
        };
        return Some((Kind::Ac3, Stream { codec, rate, label }));
    }
    let rate = dts::sample_rate(data)?;
    Some((
        Kind::Dts,
        Stream {
            codec: CODEC_ID_DCA,
            rate,
            label: "DTS",
        },
    ))
}

pub fn sniff(path: &Path) -> Option<(Kind, Stream)> {
    let mut head = Vec::new();
    File::open(path)
        .ok()?
        .take(SNIFF)
        .read_to_end(&mut head)
        .ok()?;
    let found = identify(&head)?;
    let len = frame_len(found.0, &head)?;
    let next = head.get(len..)?;
    (next.len() < 16 || is_sync(found.0, next)).then_some(found)
}

pub struct Frames {
    reader: Box<dyn Read + Send + Sync>,
    kind: Kind,
    buffer: Vec<u8>,
    start: usize,
    eof: bool,
}

impl Frames {
    pub fn new(reader: Box<dyn Read + Send + Sync>, kind: Kind) -> Self {
        Self {
            reader,
            kind,
            buffer: Vec::new(),
            start: 0,
            eof: false,
        }
    }

    fn available(&self) -> usize {
        self.buffer.len() - self.start
    }

    fn fill(&mut self, want: usize) -> Result<()> {
        if self.start > CHUNK {
            drop(self.buffer.drain(..self.start));
            self.start = 0;
        }
        while !self.eof && self.available() < want {
            let len = self.buffer.len();
            self.buffer.resize(len + CHUNK.max(want), 0);
            let read = self.reader.read(&mut self.buffer[len..])?;
            self.buffer.truncate(len + read);
            self.eof = read == 0;
        }
        Ok(())
    }

    pub fn first(&mut self) -> Result<Option<Stream>> {
        self.fill(SEARCH_LIMIT)?;
        let window = &self.buffer[self.start..];
        let found = (0..window.len().saturating_sub(16)).find_map(|at| {
            let rest = &window[at..];
            if !is_sync(self.kind, rest) {
                return None;
            }
            let len = frame_len(self.kind, rest)?;
            let next = rest.get(len..)?;
            (next.len() < 16 || is_sync(self.kind, next))
                .then(|| identify(rest).map(|(_, stream)| (at, stream)))
                .flatten()
        });
        Ok(found.map(|(at, stream)| {
            self.start += at;
            stream
        }))
    }

    pub fn next(&mut self, track_id: u32) -> Result<Option<Packet>> {
        loop {
            self.fill(HEAD)?;
            if self.available() < 16 {
                return Ok(None);
            }
            let window = &self.buffer[self.start..];
            let Some(len) = is_sync(self.kind, window)
                .then(|| frame_len(self.kind, window))
                .flatten()
            else {
                self.start += 1;
                continue;
            };
            self.fill(len)?;
            if self.available() < len {
                return Ok(None);
            }
            let data = self.buffer[self.start..self.start + len].to_vec();
            self.start += len;
            return Ok(Some(Packet::new(
                track_id,
                Timestamp::new(0),
                Duration::new(0),
                data,
            )));
        }
    }
}
