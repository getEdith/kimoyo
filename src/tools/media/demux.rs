use std::fs::File;
use std::io::Read as _;
use std::path::Path;

use anyhow::{Context, Result};

use super::mp4::{self, Movie};
use super::{avi_movie, mkv};

pub const CONTAINERS: &str = "MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM and AVI";

pub fn open(path: &Path) -> Result<Movie> {
    let mut head = Vec::with_capacity(16);
    File::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .take(16)
        .read_to_end(&mut head)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if mkv::is_matroska(&head) {
        mkv::read(path)
    } else if avi_movie::is_avi(&head) {
        avi_movie::read(path)
    } else if mp4::is_mp4(path) {
        mp4::read(path)
    } else {
        Err(crate::spec::unsupported(format!(
            "{} is not a video container Kimoyo can read; {CONTAINERS} are supported",
            path.display()
        )))
    }
}
