use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result};
use ape_decoder::{ApeDecoder, ApeError};

use crate::spec::unsupported;

pub struct ApeFrames {
    decoder: ApeDecoder<BufReader<File>>,
    next: u32,
    pub rate: u32,
    pub channels: usize,
    pub bits: u32,
    pub frames: u64,
}

fn describe(error: &ApeError) -> String {
    match error {
        ApeError::Io(_) => "the Monkey's Audio file is damaged or cut short".to_owned(),
        ApeError::InvalidFormat(reason) => format!("the Monkey's Audio file is damaged: {reason}"),
        ApeError::UnsupportedVersion(version) => {
            format!("Monkey's Audio version {version} is not supported")
        }
        _ => "the Monkey's Audio file is damaged".to_owned(),
    }
}

impl ApeFrames {
    pub fn open(path: &Path) -> Result<Self> {
        let file =
            File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
        let decoder = ApeDecoder::new(BufReader::new(file)).map_err(|error| {
            unsupported(format!(
                "cannot read {} as audio: {}",
                path.display(),
                describe(&error)
            ))
        })?;
        let info = decoder.info();
        Ok(Self {
            rate: info.sample_rate,
            channels: usize::from(info.channels),
            bits: u32::from(info.bits_per_sample),
            frames: info.total_samples,
            decoder,
            next: 0,
        })
    }

    pub fn next(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        if self.next >= self.decoder.total_frames() {
            return Ok(false);
        }
        let pcm = self.decoder.decode_frame(self.next).map_err(|error| {
            unsupported(format!(
                "the Monkey's Audio frame {} cannot be decoded: {}",
                self.next,
                describe(&error)
            ))
        })?;
        self.next += 1;
        out.clear();
        match self.bits {
            8 => out.extend(pcm.iter().map(|&byte| (f32::from(byte) - 128.0) / 128.0)),
            16 => out.extend(
                pcm.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|bytes| f32::from(i16::from_le_bytes(*bytes)) / 32_768.0),
            ),
            24 => out.extend(pcm.as_chunks::<3>().0.iter().map(|bytes| {
                (i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8) as f32 / 8_388_608.0
            })),
            _ => out.extend(
                pcm.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|bytes| (f64::from(i32::from_le_bytes(*bytes)) / 2_147_483_648.0) as f32),
            ),
        }
        Ok(true)
    }
}
