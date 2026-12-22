use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use image::codecs::gif::GifDecoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{AnimationDecoder as _, ExtendedColorType, ImageEncoder as _};

use super::mp4::{Edit, Movie, Sample};
use super::mpeg_movie::Source;
use super::synth::{self, Entry, Spec};

const TIMESCALE: u32 = 100;
const SHORTEST_DELAY: u32 = 2;
const DEFAULT_DELAY: u32 = 10;
const MAX_SIDE: u32 = 16_384;

pub fn is_gif(head: &[u8]) -> bool {
    head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a")
}

fn delay_of(frame: &image::Frame) -> u32 {
    let (numer, denom) = frame.delay().numer_denom_ms();
    let centiseconds = numer.checked_div(denom).unwrap_or(0) / 10;
    if centiseconds < SHORTEST_DELAY {
        DEFAULT_DELAY
    } else {
        centiseconds
    }
}

fn flattened(frame: &image::RgbaImage) -> Vec<u8> {
    frame
        .pixels()
        .flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.0;
            let over = |value: u8| ((u16::from(value) * u16::from(alpha) + 127) / 255) as u8;
            [over(red), over(green), over(blue)]
        })
        .collect()
}

fn png(rgb: &[u8], (width, height): (u32, u32)) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(rgb, width, height, ExtendedColorType::Rgb8)
        .context("failed to hold a GIF frame as PNG")?;
    Ok(out)
}

pub fn read(path: &Path) -> Result<Movie> {
    let unreadable = |error: image::ImageError| {
        crate::spec::unsupported(format!(
            "{} is not a GIF Kimoyo can read: {error}",
            path.display()
        ))
    };
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let decoder = GifDecoder::new(BufReader::new(file)).map_err(unreadable)?;
    let mut data = Vec::new();
    let mut samples = Vec::new();
    let mut dimensions = None;
    for (index, frame) in decoder.into_frames().enumerate() {
        let frame = frame.map_err(|error| {
            crate::spec::unsupported(format!(
                "cannot decode frame {} of {}: {error}",
                index + 1,
                path.display()
            ))
        })?;
        let duration = delay_of(&frame);
        let picture = frame.into_buffer();
        let (width, height) = picture.dimensions();
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(crate::spec::unsupported(format!(
                "{} is {width}x{height}; Kimoyo reads GIFs up to {MAX_SIDE} pixels on a side",
                path.display()
            )));
        }
        dimensions.get_or_insert((width, height));
        let encoded = png(&flattened(&picture), (width, height))?;
        if data.len() as u64 + encoded.len() as u64 > crate::tools::MAX_DECODE_BYTES {
            return Err(crate::spec::unsupported(format!(
                "{} has too many frames to read: they need more than {} MB",
                path.display(),
                crate::tools::MAX_DECODE_BYTES / 1024 / 1024
            )));
        }
        samples.push(Sample {
            offset: data.len() as u64,
            size: u32::try_from(encoded.len()).context("a GIF frame is too large")?,
            duration,
            cts: 0,
            sync: true,
        });
        data.extend_from_slice(&encoded);
    }
    let Some((width, height)) = dimensions else {
        return Err(crate::spec::unsupported(format!(
            "{} has no frames",
            path.display()
        )));
    };
    let total: u64 = samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum();
    let mut track = synth::track(Spec {
        id: 1,
        timescale: TIMESCALE,
        entry: Entry::Video {
            codec: *b"png ",
            width: u16::try_from(width).unwrap_or(u16::MAX),
            height: u16::try_from(height).unwrap_or(u16::MAX),
            config: None,
        },
        samples,
        edit: Edit::default(),
        language: String::new(),
        source_codec: "GIF".to_owned(),
        copyable: false,
        pcm_frame: None,
    });
    track.scattered = Some(Arc::new(Source::Memory(data.into())));
    Ok(synth::movie("GIF", vec![track], TIMESCALE, total, 0, size))
}

pub fn cursor(data: &Arc<[u8]>) -> Cursor<ArcBytes> {
    Cursor::new(ArcBytes(data.clone()))
}

pub struct ArcBytes(Arc<[u8]>);

impl AsRef<[u8]> for ArcBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(test)]
#[path = "gif_movie_tests.rs"]
mod tests;
