use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow};

use super::dsp::Stage;
use super::timeline_sound::{Format, decoder};

const KEPT: usize = 4;
const BYTES: usize = 4;

type Key = (PathBuf, Option<SystemTime>, u64, u64, u32, usize);

static CACHE: Mutex<Vec<(Key, Arc<Stretched>)>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
struct Length {
    frames: u64,
    seconds: f64,
}

pub(super) struct Stretched {
    file: Mutex<File>,
    frames: u64,
    channels: usize,
    pub(super) seconds: f64,
}

impl Stretched {
    pub(super) const fn frames(&self) -> u64 {
        self.frames
    }

    pub(super) fn read(&self, at: u64, frames: usize, out: &mut Vec<f32>) -> Result<()> {
        out.clear();
        out.resize(frames * self.channels, 0.0);
        if at >= self.frames {
            return Ok(());
        }
        let count = (self.frames - at).min(frames as u64) as usize;
        let frame = self.channels * BYTES;
        let mut bytes = vec![0u8; count * frame];
        {
            let mut file = self
                .file
                .lock()
                .map_err(|_| anyhow!("the stretched sound is unavailable"))?;
            file.seek(SeekFrom::Start(at * frame as u64))?;
            file.read_exact(&mut bytes)
                .context("cannot read the stretched sound")?;
        }
        for (slot, sample) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *slot = f32::from_le_bytes(*sample);
        }
        Ok(())
    }
}

pub(super) fn stretched(path: &Path, speed: f64, format: Format) -> Result<Arc<Stretched>> {
    let metadata =
        std::fs::metadata(path).with_context(|| format!("cannot read {}", path.display()))?;
    let key = (
        path.to_path_buf(),
        metadata.modified().ok(),
        metadata.len(),
        speed.to_bits(),
        format.rate,
        format.channels,
    );
    {
        let mut cache = CACHE
            .lock()
            .map_err(|_| anyhow!("the stretched sound cache is unavailable"))?;
        if let Some(index) = cache.iter().position(|(known, _)| *known == key) {
            let entry = cache.remove(index);
            let audio = Arc::clone(&entry.1);
            cache.push(entry);
            return Ok(audio);
        }
    }
    let audio = Arc::new(render(path, speed, format)?);
    let mut cache = CACHE
        .lock()
        .map_err(|_| anyhow!("the stretched sound cache is unavailable"))?;
    cache.push((key, Arc::clone(&audio)));
    if cache.len() > KEPT {
        cache.remove(0);
    }
    Ok(audio)
}

fn render(path: &Path, speed: f64, format: Format) -> Result<Stretched> {
    let mut file =
        tempfile::tempfile().context("cannot create a temporary file for stretched sound")?;
    let length = if speed == 1.0 {
        write_to(&mut file, |sink| decode(path, format, Vec::new(), sink))?
    } else {
        stretch(path, speed, format, &mut file)?
    };
    Ok(Stretched {
        file: Mutex::new(file),
        frames: length.frames,
        channels: format.channels,
        seconds: length.seconds / speed,
    })
}

fn write_to(
    file: &mut File,
    fill: impl FnOnce(&mut dyn FnMut(&[f32]) -> Result<()>) -> Result<Length>,
) -> Result<Length> {
    file.set_len(0)?;
    file.rewind()?;
    let mut writer = BufWriter::new(file);
    let length = fill(&mut |block| {
        for sample in block {
            writer.write_all(&sample.to_le_bytes())?;
        }
        Ok(())
    })?;
    writer.flush()?;
    Ok(length)
}

fn decode(
    path: &Path,
    format: Format,
    tail: Vec<Box<dyn Stage>>,
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<Length> {
    let (mut source, mut chain) = decoder(path, format, tail)?;
    let (width, rate) = (source.channels.max(1), f64::from(source.rate));
    let mut frames = 0;
    let mut taken = 0;
    while let Some(block) = source.next_block()? {
        taken += block.len() / width;
        let made = chain.push(block)?;
        frames += (made.len() / format.channels) as u64;
        sink(made)?;
    }
    let made = chain.finish()?;
    frames += (made.len() / format.channels) as u64;
    sink(made)?;
    Ok(Length {
        frames,
        seconds: taken as f64 / rate,
    })
}

#[cfg(target_os = "macos")]
fn stretch(path: &Path, speed: f64, format: Format, file: &mut File) -> Result<Length> {
    let folder = tempfile::tempdir().context("cannot create a temporary folder for sound")?;
    let wav = folder.path().join("sound.wav");
    let spec = hound::WavSpec {
        channels: format.channels as u16,
        sample_rate: format.rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&wav, spec)
        .with_context(|| format!("cannot write {}", wav.display()))?;
    let length = decode(path, format, Vec::new(), &mut |block| {
        for sample in block {
            writer.write_sample(*sample)?;
        }
        Ok(())
    })?;
    if length.frames == 0 {
        writer.finalize()?;
        return Ok(length);
    }
    let padding = (f64::from(format.rate) * speed.max(1.0)).round() as u64;
    for _ in 0..padding * format.channels as u64 {
        writer.write_sample(0.0f32)?;
    }
    writer.finalize()?;
    let wanted = (length.frames as f64 / speed).round() as u64;
    write_to(file, |sink| {
        let mut left = wanted;
        super::time_pitch::stretch(&wav, speed, format, &mut |block| {
            let kept = (block.len() / format.channels).min(left as usize);
            left -= kept as u64;
            sink(&block[..kept * format.channels])
        })?;
        Ok(Length {
            frames: wanted - left,
            ..length
        })
    })
}

#[cfg(not(target_os = "macos"))]
fn stretch(path: &Path, speed: f64, format: Format, file: &mut File) -> Result<Length> {
    let stretcher = super::dsp::Stretch::new(format.channels, format.rate, speed);
    write_to(file, |sink| {
        decode(path, format, vec![Box::new(stretcher)], sink)
    })
}
