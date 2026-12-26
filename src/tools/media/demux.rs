use std::fs::File;
use std::io::Read as _;
use std::path::Path;

use anyhow::{Context, Result};

use super::mp4::{self, Movie};
use super::{
    avi_movie, dv_movie, flv_movie, gif_movie, mkv, mpeg_movie, mpegps, mpegts, ogg_movie,
};

pub const CONTAINERS: &str = "MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG-TS (.ts, .m2ts, .mts), MPEG-PS (.mpg, .vob), Ogg (.ogv), raw DV (.dv) and animated GIF";
const HEAD: u64 = 2048;

pub fn open(path: &Path) -> Result<Movie> {
    let movie = read(path)?;
    mp4::ensure_complete(path, &movie)?;
    Ok(movie)
}

pub fn has_video(path: &Path) -> Result<bool> {
    Ok(open(path)?.tracks.iter().any(mp4::Track::is_video))
}

fn read(path: &Path) -> Result<Movie> {
    let mut head = Vec::with_capacity(HEAD as usize);
    File::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .take(HEAD)
        .read_to_end(&mut head)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if mkv::is_matroska(&head) {
        mkv::read(path)
    } else if avi_movie::is_avi(&head) {
        avi_movie::read(path)
    } else if mp4::is_mp4(path) {
        mp4::read(path)
    } else if mpegps::is_program_stream(&head) {
        mpeg_movie::read_ps(path)
    } else if mpegts::framing(&head).is_some() {
        mpeg_movie::read_ts(path)
    } else if ogg_movie::is_ogg(&head) {
        ogg_movie::read(path)
    } else if dv_movie::is_dv(&head) {
        dv_movie::read(path)
    } else if gif_movie::is_gif(&head) {
        gif_movie::read(path)
    } else if flv_movie::is_flv(&head) {
        flv_movie::read(path)
    } else {
        Err(crate::spec::unsupported(format!(
            "{} is not a video container Kimoyo can read; {CONTAINERS} are supported",
            path.display()
        )))
    }
}
