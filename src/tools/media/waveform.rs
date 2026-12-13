use std::collections::VecDeque;

use anyhow::Result;
use image::{Rgb, RgbImage};

use super::frame_encoder::FrameEncoder;
use super::h264::Picture;
use super::soundtrack::planes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wave {
    Bars,
    Line,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Style {
    pub wave: Wave,
    pub color: Rgb<u8>,
    pub background: Rgb<u8>,
}

pub(super) struct Waveform {
    width: usize,
    height: usize,
    band_top: usize,
    band: usize,
    rate: f64,
    fps: f64,
    channels: usize,
    per_column: usize,
    wave: Wave,
    background: [f32; 3],
    color: [f32; 3],
    template: Picture,
    frame: Picture,
    cover: Vec<f32>,
    counts: Vec<i32>,
    buffer: VecDeque<f32>,
    buffered_from: u64,
    next: u64,
}

fn yuv(color: Rgb<u8>) -> [f32; 3] {
    let picture = planes(&RgbImage::from_pixel(2, 2, color));
    [
        f32::from(picture.y[0]),
        f32::from(picture.u[0]),
        f32::from(picture.v[0]),
    ]
}

pub(super) fn samples_per_column(rate: u32, fps: u32, width: usize) -> usize {
    (f64::from(rate) / (f64::from(fps) * width as f64))
        .round()
        .max(1.0) as usize
}

impl Waveform {
    pub(super) fn new(
        width: usize,
        height: usize,
        rate: u32,
        fps: u32,
        channels: usize,
        style: Style,
    ) -> Self {
        let band = (height / 2).max(1);
        let background = yuv(style.background);
        let color = yuv(style.color);
        let wave = style.wave;
        let (chroma_w, chroma_h) = (width.div_ceil(2), height.div_ceil(2));
        let template = Picture {
            width,
            height,
            y: vec![background[0].round() as u8; width * height],
            u: vec![background[1].round() as u8; chroma_w * chroma_h],
            v: vec![background[2].round() as u8; chroma_w * chroma_h],
        };
        let frame = Picture {
            width,
            height,
            y: template.y.clone(),
            u: template.u.clone(),
            v: template.v.clone(),
        };
        Self {
            width,
            height,
            band_top: (height - band) / 2,
            band,
            rate: f64::from(rate),
            fps: f64::from(fps),
            channels: channels.max(1),
            per_column: samples_per_column(rate, fps, width),
            wave,
            background,
            color,
            template,
            frame,
            cover: vec![0.0; width * band],
            counts: vec![0; band + 1],
            buffer: VecDeque::new(),
            buffered_from: 0,
            next: 0,
        }
    }

    fn window_start(&self, index: u64) -> u64 {
        (index as f64 * self.rate / self.fps).round() as u64
    }

    fn window(&self) -> u64 {
        (self.width * self.per_column) as u64
    }

    fn buffered_to(&self) -> u64 {
        self.buffered_from + (self.buffer.len() / self.channels) as u64
    }

    fn sample(&self, frame: u64, channel: usize) -> f32 {
        if frame < self.buffered_from {
            return 0.0;
        }
        let index = (frame - self.buffered_from) as usize * self.channels + channel;
        self.buffer.get(index).copied().unwrap_or(0.0)
    }

    pub(super) fn feed(&mut self, block: &[f32], encoder: &mut FrameEncoder) -> Result<()> {
        self.buffer.extend(block);
        while self.buffered_to() >= self.window_start(self.next) + self.window() {
            self.emit(encoder)?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, frames: u64, encoder: &mut FrameEncoder) -> Result<()> {
        let needed = ((frames as f64 / self.rate * self.fps).ceil() as u64).max(1);
        while self.next < needed {
            self.emit(encoder)?;
        }
        Ok(())
    }

    fn emit(&mut self, encoder: &mut FrameEncoder) -> Result<()> {
        let start = self.window_start(self.next);
        match self.wave {
            Wave::Bars => self.bars(start),
            Wave::Line => self.line(start),
        }
        self.paint();
        encoder.push(&self.frame)?;
        self.next += 1;
        let keep_from = self.window_start(self.next);
        if keep_from > self.buffered_from {
            let drop =
                ((keep_from - self.buffered_from) as usize * self.channels).min(self.buffer.len());
            self.buffer.drain(..drop);
            self.buffered_from += (drop / self.channels) as u64;
        }
        Ok(())
    }

    fn bars(&mut self, start: u64) {
        let band = self.band as i64;
        let total = (self.per_column * self.channels) as f32;
        for column in 0..self.width {
            self.counts.fill(0);
            let first = start + (column * self.per_column) as u64;
            for frame in first..first + self.per_column as u64 {
                for channel in 0..self.channels {
                    let value = self.sample(frame, channel).clamp(-1.0, 1.0);
                    let level = i64::from((value * 32_767.0).round().abs() as i32);
                    let length = ((level * band + 16_383) / 32_767).min(band);
                    let top = ((band - length) / 2) as usize;
                    self.counts[top] += 1;
                    self.counts[top + length as usize] -= 1;
                }
            }
            let mut running = 0i32;
            for row in 0..self.band {
                running += self.counts[row];
                self.cover[row * self.width + column] = running as f32 / total;
            }
        }
    }

    fn line(&mut self, start: u64) {
        self.cover.fill(0.0);
        let middle = self.band as f32 / 2.0;
        let limit = self.band as f32 - 1.0;
        let level = |waveform: &Self, frame: u64| {
            let sum: f32 = (0..waveform.channels)
                .map(|channel| waveform.sample(frame, channel))
                .sum();
            (middle - (sum / waveform.channels as f32).clamp(-1.0, 1.0) * middle).clamp(0.0, limit)
        };
        let mut previous = level(self, start.saturating_sub(1));
        for column in 0..self.width {
            let first = start + (column * self.per_column) as u64;
            let (mut low, mut high) = (previous, previous);
            for frame in first..first + self.per_column as u64 {
                let row = level(self, frame);
                low = low.min(row);
                high = high.max(row);
                previous = row;
            }
            for row in low.floor() as usize..=high.ceil() as usize {
                self.cover[row * self.width + column] = 1.0;
            }
        }
    }

    fn paint(&mut self) {
        self.frame.y.copy_from_slice(&self.template.y);
        self.frame.u.copy_from_slice(&self.template.u);
        self.frame.v.copy_from_slice(&self.template.v);
        let mix = |background: f32, color: f32, amount: f32| {
            (background + (color - background) * amount)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        for row in 0..self.band {
            let y = self.band_top + row;
            for column in 0..self.width {
                let amount = self.cover[row * self.width + column];
                if amount > 0.0 {
                    self.frame.y[y * self.width + column] =
                        mix(self.background[0], self.color[0], amount);
                }
            }
        }
        let chroma_w = self.width.div_ceil(2);
        let first = self.band_top / 2;
        let last = (self.band_top + self.band)
            .div_ceil(2)
            .min(self.height.div_ceil(2));
        for chroma_row in first..last {
            for chroma_column in 0..chroma_w {
                let mut sum = 0.0;
                let mut count = 0.0;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let (x, y) = (chroma_column * 2 + dx, chroma_row * 2 + dy);
                        if x < self.width && y < self.height {
                            count += 1.0;
                            if y >= self.band_top && y < self.band_top + self.band {
                                sum += self.cover[(y - self.band_top) * self.width + x];
                            }
                        }
                    }
                }
                let amount = sum / count;
                if amount > 0.0 {
                    let at = chroma_row * chroma_w + chroma_column;
                    self.frame.u[at] = mix(self.background[1], self.color[1], amount);
                    self.frame.v[at] = mix(self.background[2], self.color[2], amount);
                }
            }
        }
    }
}
