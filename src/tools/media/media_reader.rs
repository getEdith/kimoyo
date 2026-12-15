use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::mp4::Track;
use super::mpeg_movie::ReadSeek;

pub enum MediaReader {
    File(BufReader<File>),
    Scattered(Box<dyn ReadSeek>),
}

impl MediaReader {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self::File(BufReader::new(File::open(path)?)))
    }

    pub fn for_track(path: &Path, track: &Track) -> io::Result<Self> {
        match &track.scattered {
            Some(source) => Ok(Self::Scattered(source.open(path)?)),
            None => Self::open(path),
        }
    }
}

impl Read for MediaReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.read(buffer),
            Self::Scattered(view) => view.read(buffer),
        }
    }
}

impl Seek for MediaReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        match self {
            Self::File(file) => file.seek(position),
            Self::Scattered(view) => view.seek(position),
        }
    }
}
