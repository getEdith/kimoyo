use std::fs::File;
use std::io::Read as _;
use std::path::Path;

use anyhow::{Context, Result};

use super::mp4::{Edit, Movie, Sample};
use super::synth::{self, Entry, Spec};

const LARGEST_FRAME: u64 = 288_000 + 80;

pub fn is_dv(head: &[u8]) -> bool {
    head.len() >= 160
        && head[0] >> 5 == 0
        && head[1] >> 4 == 0
        && head[2] == 0
        && head[80] >> 5 == 1
}

pub fn read(path: &Path) -> Result<Movie> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut first = Vec::new();
    file.take(LARGEST_FRAME)
        .read_to_end(&mut first)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let format =
        super::dv::format(&first).map_err(|error| crate::spec::unsupported(error.to_string()))?;
    let frame = format.frame_size() as u64;
    let count = size / frame;
    if count == 0 {
        return Err(crate::spec::unsupported(format!(
            "{} holds no complete DV frame; it may be truncated",
            path.display()
        )));
    }
    let (timescale, ticks) = if format.sequences == 10 {
        (30_000, 1001)
    } else {
        (25, 1)
    };
    let samples = (0..count)
        .map(|index| Sample {
            offset: index * frame,
            size: frame as u32,
            duration: ticks,
            cts: 0,
            sync: true,
        })
        .collect();
    let track = synth::track(Spec {
        id: 1,
        timescale,
        entry: Entry::Video {
            codec: *b"dvsd",
            width: super::dv::WIDTH as u16,
            height: format.height as u16,
            config: None,
        },
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: format.name().to_owned(),
        copyable: false,
        pcm_frame: None,
    });
    Ok(synth::movie(
        "DV",
        vec![track],
        timescale,
        count * u64::from(ticks),
        0,
        size,
    ))
}
