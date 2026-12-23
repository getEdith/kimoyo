use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow};
use num_traits::FromPrimitive as _;
use rav1e::color::{
    ColorDescription, ColorPrimaries, MatrixCoefficients, PixelRange, TransferCharacteristics,
};
use rav1e::config::SpeedSettings;
use rav1e::prelude::{Config, Context, EncoderConfig, EncoderStatus, FrameType, Rational};

use super::h264::{Picture, Signal, encoded_size};

const TILE_PIXELS: usize = 960 * 540;
const TILES_MAX: usize = 16;

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub width: usize,
    pub height: usize,
    pub quantizer: usize,
    pub speed: u8,
    pub fps: f64,
    pub signal: Signal,
    pub tiles: usize,
    pub threads: usize,
}

pub struct Segment {
    pub part: PathBuf,
    pub samples: Vec<(u32, bool, usize)>,
    pub config: Vec<u8>,
}

pub fn quantizer(quality: &str) -> usize {
    match quality {
        "best" => 70,
        "high" => 100,
        "medium" => 130,
        _ => 160,
    }
}

pub fn speed(name: &str) -> u8 {
    match name {
        "fast" => 10,
        "quality" => 7,
        _ => 9,
    }
}

pub fn tiles(width: usize, height: usize) -> usize {
    (width * height).div_ceil(TILE_PIXELS).clamp(1, TILES_MAX)
}

fn colour(signal: Signal) -> Option<ColorDescription> {
    if signal.matrix == 2 && signal.primaries == 2 && signal.transfer == 2 {
        return None;
    }
    let pick = |value: u8| if value == 2 { 1 } else { value };
    Some(ColorDescription {
        color_primaries: ColorPrimaries::from_u8(pick(signal.primaries))?,
        transfer_characteristics: TransferCharacteristics::from_u8(pick(signal.transfer))?,
        matrix_coefficients: MatrixCoefficients::from_u8(pick(signal.matrix))?,
    })
}

pub fn colour_triple(signal: Signal) -> Option<(u8, u8, u8)> {
    colour(signal).map(|description| {
        (
            description.color_primaries as u8,
            description.transfer_characteristics as u8,
            description.matrix_coefficients as u8,
        )
    })
}

fn context(settings: &Settings, width: usize, height: usize) -> Result<Context<u8>> {
    let fps = (settings.fps * 1000.0).round().clamp(1.0, 1_000_000.0) as u64;
    let keyint = (settings.fps * 5.0).round().clamp(1.0, 600.0) as u64;
    let config = EncoderConfig {
        width,
        height,
        time_base: Rational::new(1000, fps),
        pixel_range: PixelRange::Limited,
        color_description: colour(settings.signal),
        min_key_frame_interval: keyint.min(12),
        max_key_frame_interval: keyint,
        quantizer: settings.quantizer,
        min_quantizer: settings.quantizer.saturating_sub(40).min(255) as u8,
        speed_settings: SpeedSettings::from_preset(settings.speed),
        tiles: settings.tiles,
        ..EncoderConfig::default()
    };
    Config::new()
        .with_encoder_config(config)
        .with_threads(settings.threads)
        .new_context()
        .map_err(|error| anyhow!("the AV1 encoder rejected the settings: {error}"))
}

fn strip_temporal_delimiters(data: &[u8], out: &mut Vec<u8>) -> Result<()> {
    let mut at = 0;
    while at < data.len() {
        let header = data[at];
        let kind = (header >> 3) & 0x0f;
        let extended = header & 0x04 != 0;
        if header & 0x02 == 0 {
            return Err(anyhow!(
                "internal error: the AV1 encoder wrote an OBU without a size"
            ));
        }
        let mut cursor = at + 1 + usize::from(extended);
        let mut size = 0usize;
        for shift in 0..8 {
            let byte = *data
                .get(cursor)
                .ok_or_else(|| anyhow!("internal error: a truncated AV1 OBU"))?;
            cursor += 1;
            size |= usize::from(byte & 0x7f) << (7 * shift);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let end = cursor
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| anyhow!("internal error: a truncated AV1 OBU"))?;
        if kind != 2 {
            out.extend_from_slice(&data[at..end]);
        }
        at = end;
    }
    Ok(())
}

struct Sink {
    out: BufWriter<File>,
    segment: Segment,
    indices: Vec<usize>,
    scratch: Vec<u8>,
}

impl Sink {
    fn drain(&mut self, encoder: &mut Context<u8>) -> Result<bool> {
        loop {
            match encoder.receive_packet() {
                Ok(packet) => {
                    let index = usize::try_from(packet.input_frameno)
                        .ok()
                        .and_then(|frame| self.indices.get(frame))
                        .copied()
                        .ok_or_else(|| {
                            anyhow!("internal error: the AV1 encoder returned an unknown frame")
                        })?;
                    self.scratch.clear();
                    strip_temporal_delimiters(&packet.data, &mut self.scratch)?;
                    self.out.write_all(&self.scratch)?;
                    let size =
                        u32::try_from(self.scratch.len()).context("an AV1 frame is too large")?;
                    self.segment
                        .samples
                        .push((size, packet.frame_type == FrameType::KEY, index));
                }
                Err(EncoderStatus::Encoded) => {}
                Err(EncoderStatus::NeedMoreData) => return Ok(false),
                Err(EncoderStatus::LimitReached) => return Ok(true),
                Err(error) => return Err(anyhow!("the AV1 encoder failed: {error}")),
            }
        }
    }
}

pub fn encode_pictures(
    next: &mut dyn FnMut() -> Result<Option<(usize, Picture)>>,
    settings: &Settings,
    part: &Path,
    shape: &(dyn Fn(Picture) -> Result<Picture> + Sync),
) -> Result<Segment> {
    let (width, height) = encoded_size(settings.width, settings.height);
    let mut encoder = context(settings, width, height)?;
    if let Some(parent) = part
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let file =
        File::create(part).with_context(|| format!("failed to create {}", part.display()))?;
    let mut sink = Sink {
        out: BufWriter::with_capacity(1 << 20, file),
        segment: Segment {
            part: part.to_path_buf(),
            samples: Vec::new(),
            config: encoder.container_sequence_header(),
        },
        indices: Vec::new(),
        scratch: Vec::new(),
    };
    let chroma = width.div_ceil(2);
    while let Some((index, picture)) = next()? {
        let picture = shape(picture)?.scaled(width, height)?;
        let mut frame = encoder.new_frame();
        frame.planes[0].copy_from_raw_u8(&picture.y, width, 1);
        frame.planes[1].copy_from_raw_u8(&picture.u, chroma, 1);
        frame.planes[2].copy_from_raw_u8(&picture.v, chroma, 1);
        sink.indices.push(index);
        encoder
            .send_frame(frame)
            .map_err(|error| anyhow!("the AV1 encoder failed: {error}"))?;
        sink.drain(&mut encoder)?;
    }
    encoder.flush();
    while !sink.drain(&mut encoder)? {}
    if sink.segment.samples.len() != sink.indices.len() {
        return Err(anyhow!(
            "internal error: the AV1 encoder returned {} of {} frames",
            sink.segment.samples.len(),
            sink.indices.len()
        ));
    }
    sink.out.flush()?;
    Ok(sink.segment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporal_delimiters_are_dropped() {
        let data = [0x12, 0x00, 0x0A, 0x02, 0xAA, 0xBB, 0x32, 0x01, 0xCC];
        let mut out = Vec::new();
        strip_temporal_delimiters(&data, &mut out).unwrap();
        assert_eq!(out, vec![0x0A, 0x02, 0xAA, 0xBB, 0x32, 0x01, 0xCC]);
    }
}
