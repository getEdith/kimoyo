use std::path::Path;

use super::h264_encoder::{Encoder, EncoderConfig, Preset};
use anyhow::{Context, Result};
use rusty_h264_common::YuvPlanes;

use super::h264::{Picture, annexb_nals, avcc_record, bt709_colr, encoded_size, video_trak};
use super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use super::picture_format::HdrMetadata;
use super::soundtrack::aac_track;

const TICK: u32 = 600;

pub(super) struct FrameEncoder {
    encoder: Encoder,
    width: usize,
    height: usize,
    rate: (u32, u32),
    data: Vec<u8>,
    samples: Vec<Sample>,
    sps: Vec<u8>,
    pps: Vec<u8>,
}

impl FrameEncoder {
    pub(super) fn new(width: usize, height: usize, fps: u32) -> Result<Self> {
        Self::with_rate(width, height, (fps, 1), 22)
    }

    pub(super) fn with_rate(width: usize, height: usize, rate: (u32, u32), qp: u8) -> Result<Self> {
        if rate.0 == 0 || rate.1 == 0 {
            anyhow::bail!("the frame rate {}/{} is not usable", rate.0, rate.1);
        }
        let (num, den) = super::timeline::reduced(rate);
        let (width, height) = encoded_size(width, height);
        let mut config = EncoderConfig::new(width, height);
        config.qp = qp;
        config.bframes = 0;
        config.mbtree = false;
        config.preset = Preset::Fast;
        config.framerate = (f64::from(num) / f64::from(den)) as _;
        config.gop_size = (num.div_ceil(den) * 10) as _;
        config.tune_rd_skip = true;
        config.tune_rd_skip_min_free = Some(0);
        config.tune_intra_penalty = super::h264::INTRA_PENALTY;
        Ok(Self {
            encoder: Encoder::new(config).context("failed to start the H.264 encoder")?,
            width,
            height,
            rate: (num, den),
            data: Vec::new(),
            samples: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
        })
    }

    fn tick(&self) -> u32 {
        if self.rate.1 == 1 { TICK } else { 1 }
    }

    pub(super) fn frames(&self) -> usize {
        self.samples.len()
    }

    pub(super) fn push(&mut self, picture: &Picture) -> Result<()> {
        let resized;
        let picture = if (picture.width, picture.height) == (self.width, self.height) {
            picture
        } else {
            resized = picture.clone().scaled(self.width, self.height)?;
            &resized
        };
        let planes = YuvPlanes::new(
            self.width,
            self.height,
            &picture.y,
            &picture.u,
            &picture.v,
            self.width,
            self.width.div_ceil(2),
        )
        .context("the frame has an unusable size")?;
        let unit = self
            .encoder
            .encode_planes(&planes)
            .context("the H.264 encoder failed")?;
        let mut size = 0u32;
        let mut sync = false;
        for nal in annexb_nals(&unit) {
            match nal.first().map(|byte| byte & 0x1f) {
                Some(7) if self.sps.is_empty() => self.sps = nal.to_vec(),
                Some(8) if self.pps.is_empty() => self.pps = nal.to_vec(),
                Some(kind @ (1 | 5)) => {
                    sync |= kind == 5;
                    self.data
                        .extend_from_slice(&(nal.len() as u32).to_be_bytes());
                    self.data.extend_from_slice(nal);
                    size += 4 + nal.len() as u32;
                }
                _ => {}
            }
        }
        self.samples.push(Sample {
            offset: GENERATED,
            size,
            duration: self.tick() * self.rate.1,
            cts: 0,
            sync,
        });
        Ok(())
    }

    pub(super) fn finish(self, seconds: f64) -> Result<(OutTrack, Vec<u8>)> {
        let timescale = self.tick() * self.rate.0;
        let track = OutTrack {
            node: video_trak(
                1,
                timescale,
                self.width,
                self.height,
                (
                    super::out_codec::Codec::H264,
                    avcc_record(&self.sps, &self.pps)?,
                ),
                (bt709_colr(), HdrMetadata::default()),
                false,
            ),
            samples: self.samples,
            timescale,
            pcm_frame: None,
            edits: vec![((seconds * 1000.0).round() as u64, 0)],
            ctts_signed: false,
        };
        Ok((track, self.data))
    }
}

pub(super) fn write_mp4(
    path: &Path,
    video: OutTrack,
    data: &[u8],
    audio: Option<&Path>,
) -> Result<()> {
    let layout = Layout {
        ftyp: mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"]),
        moov: Node::parent(*b"moov", vec![super::lossy::mvhd(1000, 3)]),
        timescale: 1000,
        duration: None,
    };
    match audio {
        Some(audio) => {
            let sound = aac_track(audio, 0, 2, 1000)?;
            mp4::write(&[audio], path, &layout, &[video, sound], &[data, &[]])?;
        }
        None => {
            mp4::write(&[], path, &layout, &[video], &[data])?;
        }
    }
    Ok(())
}
