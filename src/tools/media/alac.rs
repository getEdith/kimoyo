use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

use alac_encoder::{AlacEncoder, FormatDescription};
use anyhow::{Context, Result};

use super::lossy::{create, mux_audio};
use super::mp4::{self, Node, Sample};

const FRAMES: usize = alac_encoder::DEFAULT_FRAMES_PER_PACKET as usize;

pub struct AlacSink {
    encoder: AlacEncoder,
    input: FormatDescription,
    output: Vec<u8>,
    pending: Vec<u8>,
    data: BufWriter<File>,
    data_path: PathBuf,
    path: PathBuf,
    samples: Vec<Sample>,
    offset: u64,
    channels: usize,
    rate: u32,
}

impl AlacSink {
    pub fn create(path: &Path, rate: u32, channels: usize) -> Result<Self> {
        let format = FormatDescription::alac(f64::from(rate), FRAMES as u32, channels as u32);
        let data_path = path.with_extension("kimoyo-alac.tmp");
        Ok(Self {
            encoder: AlacEncoder::new(&format),
            input: FormatDescription::pcm::<i16>(f64::from(rate), channels as u32),
            output: vec![0; format.max_packet_size()],
            pending: Vec::with_capacity(FRAMES * channels * 2),
            data: create(&data_path)?,
            data_path,
            path: path.to_path_buf(),
            samples: Vec::new(),
            offset: 0,
            channels,
            rate,
        })
    }

    fn packet_bytes(&self) -> usize {
        FRAMES * self.channels * 2
    }

    fn encode(&mut self, length: usize) -> Result<()> {
        let frames = length / (self.channels * 2);
        let size = self
            .encoder
            .encode(&self.input, &self.pending[..length], &mut self.output);
        self.data
            .write_all(&self.output[..size])
            .context("failed to write ALAC data")?;
        self.samples.push(Sample {
            offset: mp4::from_source(0, self.offset),
            size: u32::try_from(size).context("an ALAC packet is too large")?,
            duration: frames as u32,
            cts: 0,
            sync: true,
        });
        self.offset += size as u64;
        drop(self.pending.drain(..length));
        Ok(())
    }

    pub fn push(&mut self, samples: &[i32]) -> Result<()> {
        let order = super::channel_order::alac_from_wave(self.channels);
        for frame in samples.chunks_exact(self.channels) {
            for index in 0..self.channels {
                let sample = frame[order.map_or(index, |order| order[index])];
                self.pending
                    .extend_from_slice(&(sample.clamp(-32_768, 32_767) as i16).to_le_bytes());
            }
            if self.pending.len() == self.packet_bytes() {
                self.encode(self.packet_bytes())?;
            }
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        if !self.pending.is_empty() {
            self.encode(self.pending.len())?;
        }
        self.data.flush().context("failed to write ALAC data")?;
        let cookie = self.encoder.magic_cookie();
        let entry = alac_entry(
            self.rate,
            self.channels as u16,
            &cookie[..cookie.len().min(24)],
        );
        let samples = std::mem::take(&mut self.samples);
        mux_audio(&self.data_path, &self.path, entry, self.rate, samples, None)
    }
}

impl Drop for AlacSink {
    fn drop(&mut self) {
        drop(fs::remove_file(&self.data_path));
    }
}

fn alac_entry(rate: u32, channels: u16, cookie: &[u8]) -> Node {
    let mut entry = vec![0; 6];
    entry.extend_from_slice(&1u16.to_be_bytes());
    entry.extend_from_slice(&[0; 8]);
    entry.extend_from_slice(&channels.to_be_bytes());
    entry.extend_from_slice(&16u16.to_be_bytes());
    entry.extend_from_slice(&[0; 4]);
    let fixed = if rate <= 0xFFFF { rate << 16 } else { 0 };
    entry.extend_from_slice(&fixed.to_be_bytes());
    let mut config = vec![0, 0, 0, 0];
    config.extend_from_slice(cookie);
    let mut child = Vec::new();
    Node::leaf(*b"alac", config).encode(&mut child);
    entry.extend_from_slice(&child);
    Node::leaf(*b"alac", entry)
}
