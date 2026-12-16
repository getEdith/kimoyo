use std::fs::File;
use std::io::{BufReader, Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};

use super::dv::{self, Format, audio};
use super::mp4::{Edit, Movie, Sample, Track};
use super::mpeg_movie::Source;
use super::synth::{self, Entry, Spec};

const LARGEST_FRAME: u64 = 576_000 + 80;
const AUDIO_RATE: u32 = 48_000;

const SNIFFED_SECTIONS: [u8; 6] = [0, 1, 1, 2, 2, 2];
pub const SNIFF_BYTES: usize = SNIFFED_SECTIONS.len() * 80;

pub fn is_dv(head: &[u8]) -> bool {
    head.len() >= SNIFF_BYTES
        && head[1] >> 4 == 0
        && head[2] == 0
        && SNIFFED_SECTIONS
            .iter()
            .enumerate()
            .all(|(block, section)| head[block * 80] >> 5 == *section)
}

fn first_frame(file: &mut BufReader<File>, offset: u64) -> Result<(Vec<u8>, Format)> {
    let mut first = Vec::new();
    file.seek(SeekFrom::Start(offset))?;
    file.by_ref().take(LARGEST_FRAME).read_to_end(&mut first)?;
    let format = dv::format(&first).map_err(|error| crate::spec::unsupported(error.to_string()))?;
    Ok((first, format))
}

pub fn interleaved_audio(path: &Path, id: u32, offsets: &[u64]) -> Result<Option<Track>> {
    let Some(&start) = offsets.first() else {
        return Ok(None);
    };
    let mut file = BufReader::new(
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?,
    );
    let (first, format) = first_frame(&mut file, start)?;
    audio_track(&mut file, id, offsets, &format, &first)
}

fn audio_track(
    file: &mut BufReader<File>,
    id: u32,
    offsets: &[u64],
    format: &Format,
    first: &[u8],
) -> Result<Option<Track>> {
    let Some(sound) = audio::sound(first, format) else {
        return Ok(None);
    };
    let frame_size = format.frame_size() as u32;
    if !sound.linear_48k {
        let samples = offsets
            .iter()
            .map(|offset| Sample {
                offset: *offset,
                size: frame_size,
                duration: 1,
                cts: 0,
                sync: true,
            })
            .collect();
        return Ok(Some(synth::track(Spec {
            id,
            timescale: 1,
            entry: Entry::Audio {
                codec: *b"dvau",
                channels: sound.channels,
                rate: 32_000,
                bits: 12,
                config: None,
            },
            samples,
            edit: Edit::default(),
            language: String::new(),
            source_codec: "DV audio other than 48 kHz 16-bit".to_owned(),
            copyable: false,
            pcm_frame: None,
        })));
    }
    let block = u64::from(sound.channels) * 2;
    let mut frames = Vec::with_capacity(offsets.len());
    let mut samples = Vec::with_capacity(offsets.len());
    let mut virtual_start = 0u64;
    for offset in offsets {
        let mut pack = [0u8; 5];
        file.seek(SeekFrom::Start(offset + audio::pack_offset() + 3))?;
        file.read_exact(&mut pack)?;
        let count = audio::samples_in(&pack, format);
        let size = u64::from(count) * block;
        frames.push(audio::Frame {
            file: *offset,
            virtual_start,
            samples: count,
        });
        samples.push(Sample {
            offset: virtual_start,
            size: size as u32,
            duration: count,
            cts: 0,
            sync: true,
        });
        virtual_start += size;
    }
    let mut track = synth::track(Spec {
        id,
        timescale: AUDIO_RATE,
        entry: Entry::Audio {
            codec: *b"twos",
            channels: sound.channels,
            rate: AUDIO_RATE,
            bits: 16,
            config: None,
        },
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: "PCM".to_owned(),
        copyable: false,
        pcm_frame: Some(block as u32),
    });
    track.scattered = Some(Arc::new(Source::Dv {
        format: *format,
        channels: usize::from(sound.channels),
        frames: frames.into(),
        length: virtual_start,
    }));
    Ok(Some(track))
}

pub fn read(path: &Path) -> Result<Movie> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let (first, format) = first_frame(&mut file, 0)?;
    let frame = format.frame_size() as u64;
    let count = size / frame;
    if count == 0 {
        return Err(crate::spec::unsupported(format!(
            "{} holds no complete DV frame; it may be truncated",
            path.display()
        )));
    }
    let (timescale, ticks) = format.frame_rate();
    let offsets: Vec<u64> = (0..count).map(|index| index * frame).collect();
    let samples = offsets
        .iter()
        .map(|offset| Sample {
            offset: *offset,
            size: frame as u32,
            duration: ticks,
            cts: 0,
            sync: true,
        })
        .collect();
    let mut tracks = vec![synth::track(Spec {
        id: 1,
        timescale,
        entry: Entry::Video {
            codec: format.fourcc(),
            width: format.width as u16,
            height: format.height as u16,
            config: None,
        },
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: format.name().to_owned(),
        copyable: false,
        pcm_frame: None,
    })];
    tracks.extend(audio_track(&mut file, 2, &offsets, &format, &first)?);
    Ok(synth::movie(
        "DV",
        tracks,
        timescale,
        count * u64::from(ticks),
        0,
        size,
    ))
}
