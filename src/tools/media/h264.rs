use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};

use super::h264_decoder::decoder::{ChromaFormat, Frame, OrderedDecoder};
use super::h264_decoder::nal::{
    NalUnit, NalUnitType, SpsInfo, parse_annex_b, parse_avcc, parse_avcc_config, parse_sps_info,
};
use super::h264_encoder::{Encoder, EncoderConfig, Preset};
use super::linear::Output;
use super::media_reader::MediaReader;
use super::picture_format::{HdrMetadata, PictureFormat};
use super::source_colors::SourceColors;
use super::tonemap::{Sdr, is_hdr};
use super::wide_ops::Component;
use super::wide_picture::{Delivered, Depth, Image, Images, Subsampling, WidePicture, eight};
use anyhow::{Context, Result, anyhow};
use image::imageops::{self, FilterType};
use image::{ImageBuffer, Luma, RgbImage};
use rusty_h264_common::YuvPlanes;

use super::common::invalid;
use super::mp4::{self, Layout, Movie, Node, OutTrack, Sample, Track};
use super::out_codec::Codec;

pub const SIDE_MAX: usize = 8192;
const PIXELS_MAX: usize = 8192 * 4352;
const SAMPLE_MAX: u32 = 64 << 20;
const MEMORY_BUDGET: usize = 1600 << 20;
const DECODE_FRAMES: usize = 17;
const DECODE_FRAMES_PER_REFERENCE: usize = 5;
const PROBED_REFERENCES: usize = 4;
const ENCODE_FRAMES: usize = 18;
const SEGMENTS_MAX: usize = 64;
const SHORT_SEGMENTS_MAX: usize = 16;
const SHORT_SEGMENT_SECONDS: f64 = 2.0;
const LOW_MEMORY: u64 = 768 << 20;
const SUPPORTED: &str =
    "Baseline, Main, High, High 10, High 4:2:2 and High 4:4:4, including lossless";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orient {
    a: i64,
    b: i64,
    c: i64,
    d: i64,
}

impl Orient {
    pub const IDENTITY: Self = Self {
        a: 1,
        b: 0,
        c: 0,
        d: 1,
    };

    pub fn from_matrix(matrix: &[i32; 9]) -> Self {
        let orient = Self {
            a: i64::from(matrix[0].signum()),
            b: i64::from(matrix[1].signum()),
            c: i64::from(matrix[3].signum()),
            d: i64::from(matrix[4].signum()),
        };
        let straight = orient.a != 0 && orient.d != 0 && orient.b == 0 && orient.c == 0;
        let turned = orient.a == 0 && orient.d == 0 && orient.b != 0 && orient.c != 0;
        if straight || turned {
            orient
        } else {
            Self::IDENTITY
        }
    }

    pub const fn size(self, width: usize, height: usize) -> (usize, usize) {
        if self.a == 0 {
            (height, width)
        } else {
            (width, height)
        }
    }

    pub const fn turns(self) -> bool {
        self.a == 0
    }

    pub fn plane<T: Copy + Default>(self, source: &[T], width: usize, height: usize) -> Vec<T> {
        if self == Self::IDENTITY || width == 0 || height == 0 {
            return source.to_vec();
        }
        let (out_width, _) = self.size(width, height);
        let (w, h) = ((width - 1) as i64, (height - 1) as i64);
        let x0 = (self.a * w).min(0) + (self.c * h).min(0);
        let y0 = (self.b * w).min(0) + (self.d * h).min(0);
        let mut out = vec![T::default(); source.len()];
        for (y, row) in source.chunks_exact(width).enumerate() {
            let y = y as i64;
            for (x, value) in row.iter().enumerate() {
                let x = x as i64;
                let tx = (self.a * x + self.c * y - x0) as usize;
                let ty = (self.b * x + self.d * y - y0) as usize;
                if let Some(slot) = out.get_mut(ty * out_width + tx) {
                    *slot = *value;
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Color {
    kr: f32,
    kb: f32,
    full: bool,
}

pub(super) const fn assumed_colors((width, height): (usize, usize)) -> (u8, u8) {
    if width <= 704 && height <= 576 {
        (6, 6)
    } else {
        (1, 1)
    }
}

const fn assumed_matrix(height: usize) -> u8 {
    if height >= 720 { 1 } else { 6 }
}

impl Color {
    pub const fn full(self) -> bool {
        self.full
    }

    pub(super) const fn new(matrix: u8, full: bool, height: usize) -> Self {
        let (kr, kb) = match matrix {
            1 => (0.2126, 0.0722),
            4 => (0.30, 0.11),
            5 | 6 => (0.299, 0.114),
            7 => (0.212, 0.087),
            9 | 10 => (0.2627, 0.0593),
            _ => return Self::new(assumed_matrix(height), full, height),
        };
        Self { kr, kb, full }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Signal {
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full_range: bool,
}

impl Signal {
    pub fn from_format(format: PictureFormat) -> Self {
        Self {
            primaries: format.primaries.unwrap_or(2),
            transfer: format.transfer.unwrap_or(2),
            matrix: format.matrix.unwrap_or(2),
            full_range: format.full_range.unwrap_or(false),
        }
    }

    fn or(self, fallback: Self) -> Self {
        let pick = |own: u8, other: u8| if own == 2 { other } else { own };
        Self {
            primaries: pick(self.primaries, fallback.primaries),
            transfer: pick(self.transfer, fallback.transfer),
            matrix: pick(self.matrix, fallback.matrix),
            full_range: self.full_range,
        }
    }

    const fn with_known_colors(self, size: (usize, usize)) -> Self {
        let (_, height) = size;
        let unlabelled = self.primaries == 2 && self.matrix == 2 && !self.hdr();
        Self {
            primaries: if unlabelled && assumed_colors(size).0 == 6 {
                6
            } else {
                self.primaries
            },
            matrix: if self.matrix == 2 {
                assumed_matrix(height)
            } else {
                self.matrix
            },
            ..self
        }
    }

    pub const fn limited(self) -> Self {
        Self {
            full_range: false,
            ..self
        }
    }

    pub const fn hdr(self) -> bool {
        matches!(self.transfer, 16 | 18) || self.primaries == 9
    }
}

#[derive(Clone)]
enum Stream {
    H264 {
        avcc: Vec<u8>,
        length_size: usize,
        accelerated: bool,
    },
    Hevc(super::codecs::HevcConfig),
    Av1,
    Vp8,
    Vp9,
    Mpeg2(Vec<u8>),
    Mpeg4(Vec<u8>, Option<u16>),
    ProRes([u8; 4]),
    Mjpeg,
    Dv,
    Uncompressed([u8; 4], (usize, usize)),
    Ffv1(Vec<u8>, (usize, usize)),
    Theora(Vec<u8>),
    Animation(u16, (usize, usize), Vec<[u8; 3]>),
    Png,
    UtVideo([u8; 4], Vec<u8>, (usize, usize)),
    Retro([u8; 4], (usize, usize), super::retro::Bitmap),
}

enum Engine {
    H264(Box<OrderedDecoder<usize>>, usize, Depth),
    Hevc(Box<super::codecs::Hevc>),
    Av1(Box<super::codecs::Av1>),
    Vp8(Box<super::codecs::Vp8>),
    Vp9(Box<super::codecs::Vp9>),
    Mpeg2(Box<super::codecs::Mpeg2>),
    Mpeg4(Box<super::codecs::Mpeg4>),
    ProRes(Depth),
    Mjpeg,
    Dv,
    Uncompressed([u8; 4], (usize, usize)),
    Ffv1(Box<super::codecs::Ffv1>),
    Theora(Box<super::codecs::Theora>),
    Animation(Box<super::lossless::Animation>),
    Png,
    UtVideo(Box<super::lossless::UtVideo>),
    Retro(Box<super::retro::Decoder>),
    #[cfg(target_os = "macos")]
    Hardware(Box<super::vt_decode::Decoder>),
}

#[cfg(target_os = "macos")]
const fn on_hardware(engine: &Engine) -> bool {
    matches!(engine, Engine::Hardware(_))
}

#[cfg(not(target_os = "macos"))]
const fn on_hardware(_engine: &Engine) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn accelerated(stream: &Stream, depth: Depth, force: bool) -> Option<Engine> {
    let decoder = match stream {
        Stream::H264 {
            avcc, length_size, ..
        } => super::vt_decode::Decoder::h264(avcc, *length_size, depth, force),
        Stream::Hevc(config) => super::vt_decode::Decoder::hevc(
            &config.nals,
            config.length_size,
            config.depth > 8,
            depth,
            force,
        ),
        _ => None,
    };
    decoder.map(|decoder| Engine::Hardware(Box::new(decoder)))
}

#[cfg(not(target_os = "macos"))]
const fn accelerated(_stream: &Stream, _depth: Depth, _force: bool) -> Option<Engine> {
    None
}

fn accelerable(stream: &Stream) -> bool {
    match stream {
        Stream::H264 { accelerated, .. } => *accelerated,
        Stream::Hevc(config) => config.chroma == 1 && (8..=10).contains(&config.depth),
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decoding {
    Software,
    Auto,
    Hardware,
}

impl Decoding {
    pub fn parse(setting: Option<&str>) -> Self {
        match setting.map(str::trim) {
            Some("0" | "off" | "false" | "no") => Self::Software,
            _ => Self::Auto,
        }
    }

    fn from_env() -> Self {
        Self::parse(std::env::var("KIMOYO_HW_DECODE").ok().as_deref())
    }

    const fn code(self) -> u8 {
        match self {
            Self::Software => 0,
            Self::Auto => 1,
            Self::Hardware => 2,
        }
    }

    const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Software,
            2 => Self::Hardware,
            _ => Self::Auto,
        }
    }
}

const RAN_HARDWARE: u8 = 1;
const RAN_SOFTWARE: u8 = 2;
const FELL_BACK: u8 = 4;

pub const DECODABLE: &str = super::codec_table::DECODED;

pub fn is_dv(codec: [u8; 4]) -> bool {
    matches!(
        &codec,
        b"dvsd" | b"dvc " | b"dvcp" | b"dvpp" | b"dv5n" | b"dv5p" | b"dv25" | b"dv50" | b"cdvc"
    )
}

pub fn is_dvcpro_hd(codec: [u8; 4]) -> bool {
    matches!(
        &codec,
        b"dvh1" | b"dvh2" | b"dvh3" | b"dvh5" | b"dvh6" | b"dvhp" | b"dvhq"
    )
}

pub fn is_uncompressed(codec: [u8; 4]) -> bool {
    matches!(&codec, b"v210" | b"2vuy")
}

pub fn is_h263(codec: [u8; 4]) -> bool {
    matches!(&codec, b"s263" | b"h263" | b"H263")
}

pub fn decodable(codec: [u8; 4]) -> bool {
    super::codec_table::decoder_of(codec).is_some()
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

pub(super) fn box_blur<T: Component>(
    plane: &mut [T],
    (width, height): (usize, usize),
    radius: usize,
    passes: usize,
) {
    let radius = radius.min(width.min(height) / 2);
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let mut line = Vec::new();
    for _ in 0..passes {
        for row in 0..height {
            line.clear();
            line.extend_from_slice(&plane[row * width..(row + 1) * width]);
            blur_line(&line, radius, |index, value| {
                plane[row * width + index] = value;
            });
        }
        for column in 0..width {
            line.clear();
            line.extend((0..height).map(|row| plane[row * width + column]));
            blur_line(&line, radius, |index, value| {
                plane[index * width + column] = value;
            });
        }
    }
}

fn blur_line<T: Component>(line: &[T], radius: usize, mut write: impl FnMut(usize, T)) {
    let last = line.len() - 1;
    let at = |index: isize| line[index.clamp(0, last as isize) as usize].value();
    let span = 2 * radius as u32 + 1;
    let radius = radius as isize;
    let mut sum: u32 = (-radius..=radius).map(at).sum();
    for index in 0..line.len() {
        write(index, T::narrow((sum + span / 2) / span));
        let position = index as isize;
        sum = sum + at(position + radius + 1) - at(position - radius);
    }
}

pub(super) fn paste_plane<T: Component>(
    canvas: &mut [T],
    stride: usize,
    source: &[T],
    width: usize,
    at: (usize, usize),
) {
    if width == 0 {
        return;
    }
    let room = stride.saturating_sub(at.0).min(width);
    for (row, line) in source.chunks(width).enumerate() {
        let start = (at.1 + row) * stride + at.0;
        if let Some(target) = canvas.get_mut(start..start + room) {
            target.copy_from_slice(&line[..room]);
        }
    }
}

pub(super) fn resize_plane<T: Component>(
    data: Vec<T>,
    size: (usize, usize),
    target: (usize, usize),
) -> Result<Vec<T>> {
    if size == target {
        return Ok(data);
    }
    let image = ImageBuffer::<Luma<T>, Vec<T>>::from_raw(size.0 as u32, size.1 as u32, data)
        .ok_or_else(|| anyhow!("internal error: a picture plane has the wrong size"))?;
    Ok(imageops::resize(
        &image,
        target.0 as u32,
        target.1 as u32,
        FilterType::CatmullRom,
    )
    .into_raw())
}

pub(super) fn crop_plane<T: Component>(
    data: &[T],
    stride: usize,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
) -> Vec<T> {
    let mut out = Vec::with_capacity(width * height);
    for row in data.chunks_exact(stride.max(1)).skip(y).take(height) {
        if let Some(part) = row.get(x..x + width) {
            out.extend_from_slice(part);
        }
    }
    out
}

impl Picture {
    pub const fn chroma(&self) -> (usize, usize) {
        (self.width.div_ceil(2), self.height.div_ceil(2))
    }

    fn from_frame(frame: Frame) -> Result<Self> {
        let width = frame.width as usize;
        let height = frame.height as usize;
        if frame.chroma_format == ChromaFormat::Yuv444 {
            fn plane(
                data: &[u8],
                wide: bool,
                width: usize,
                height: usize,
            ) -> super::codecs::Plane<'_> {
                super::codecs::Plane {
                    samples: if wide {
                        super::codecs::Samples::LittleEndian(data)
                    } else {
                        super::codecs::Samples::Bytes(data)
                    },
                    width,
                    height,
                    stride: width,
                }
            }
            let wide = frame.bit_depth > 8;
            return Ok(super::codecs::picture(
                width,
                height,
                u32::from(frame.bit_depth),
                &plane(&frame.y, wide, width, height),
                Some((
                    &plane(&frame.u, wide, width, height),
                    &plane(&frame.v, wide, width, height),
                )),
            ));
        }
        let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
        let decoded_chroma = (
            frame.chroma_width() as usize,
            frame.chroma_height() as usize,
        );
        let shift = u32::from(frame.bit_depth.saturating_sub(8));
        let narrow = |plane: &[u8], count: usize| -> Vec<u8> {
            (0..count)
                .map(|index| {
                    let value = u32::from(frame.sample(plane, index));
                    ((value + ((1 << shift) >> 1)) >> shift).min(255) as u8
                })
                .collect()
        };
        let chroma_format = frame.chroma_format;
        let (y, u, v) = if shift == 0 {
            (frame.y, frame.u, frame.v)
        } else {
            let chroma_count = decoded_chroma.0 * decoded_chroma.1;
            (
                narrow(&frame.y, width * height),
                narrow(&frame.u, chroma_count),
                narrow(&frame.v, chroma_count),
            )
        };
        let (u, v) = if chroma_format == ChromaFormat::Yuv422 {
            let halve = |plane: &[u8]| -> Vec<u8> {
                let mut out = Vec::with_capacity(chroma_width * chroma_height);
                for row in 0..chroma_height {
                    let top = row * 2;
                    let bottom = (top + 1).min(decoded_chroma.1.saturating_sub(1));
                    for column in 0..chroma_width {
                        let a = plane
                            .get(top * decoded_chroma.0 + column)
                            .copied()
                            .unwrap_or(128);
                        let b = plane
                            .get(bottom * decoded_chroma.0 + column)
                            .copied()
                            .unwrap_or(a);
                        out.push((u16::from(a) + u16::from(b)).div_ceil(2) as u8);
                    }
                }
                out
            };
            (halve(&u), halve(&v))
        } else {
            (u, v)
        };
        if y.len() != width * height
            || u.len() != chroma_width * chroma_height
            || v.len() != chroma_width * chroma_height
        {
            return Err(anyhow!(
                "internal error: the decoder returned a {width}x{height} picture with mismatched planes"
            ));
        }
        Ok(Self {
            width,
            height,
            y,
            u,
            v,
        })
    }

    fn image(frame: Frame, depth: Depth) -> Result<Image> {
        if depth == Depth::Eight || frame.bit_depth <= 8 {
            return Ok(Image::Eight(Self::from_frame(frame)?));
        }
        let width = frame.width as usize;
        let height = frame.height as usize;
        let subsampling = match frame.chroma_format {
            ChromaFormat::Yuv420 => Subsampling::Yuv420,
            ChromaFormat::Yuv422 => Subsampling::Yuv422,
            ChromaFormat::Yuv444 => Subsampling::Yuv444,
        };
        let widen = |plane: &[u8]| -> Vec<u16> {
            plane
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect()
        };
        Ok(Image::Wide(WidePicture::new(
            (width, height),
            frame.bit_depth,
            subsampling,
            [widen(&frame.y), widen(&frame.u), widen(&frame.v)],
        )?))
    }

    pub fn oriented(self, orient: Orient) -> Self {
        if orient == Orient::IDENTITY {
            return self;
        }
        let (chroma_width, chroma_height) = self.chroma();
        let (width, height) = orient.size(self.width, self.height);
        Self {
            width,
            height,
            y: orient.plane(&self.y, self.width, self.height),
            u: orient.plane(&self.u, chroma_width, chroma_height),
            v: orient.plane(&self.v, chroma_width, chroma_height),
        }
    }

    pub fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        let x = x & !1;
        let y = y & !1;
        let width = width.min(self.width.saturating_sub(x));
        let height = height.min(self.height.saturating_sub(y));
        let (chroma_stride, _) = self.chroma();
        let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
        Self {
            width,
            height,
            y: crop_plane(&self.y, self.width, x, y, width, height),
            u: crop_plane(
                &self.u,
                chroma_stride,
                x / 2,
                y / 2,
                chroma_width,
                chroma_height,
            ),
            v: crop_plane(
                &self.v,
                chroma_stride,
                x / 2,
                y / 2,
                chroma_width,
                chroma_height,
            ),
        }
    }

    pub fn padded(self, width: usize, height: usize) -> Self {
        let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
        let canvas = Self {
            width,
            height,
            y: vec![16; width * height],
            u: vec![128; chroma_width * chroma_height],
            v: vec![128; chroma_width * chroma_height],
        };
        self.placed_on(canvas)
    }

    pub fn placed_on(self, mut canvas: Self) -> Self {
        let (x, y) = (
            (canvas.width.saturating_sub(self.width) / 2) & !1,
            (canvas.height.saturating_sub(self.height) / 2) & !1,
        );
        let (chroma_width, _) = canvas.chroma();
        let (source_chroma, _) = self.chroma();
        paste_plane(&mut canvas.y, canvas.width, &self.y, self.width, (x, y));
        paste_plane(
            &mut canvas.u,
            chroma_width,
            &self.u,
            source_chroma,
            (x / 2, y / 2),
        );
        paste_plane(
            &mut canvas.v,
            chroma_width,
            &self.v,
            source_chroma,
            (x / 2, y / 2),
        );
        canvas
    }

    pub fn blurred(mut self, radius: usize, passes: usize) -> Self {
        let (chroma_width, chroma_height) = self.chroma();
        box_blur(&mut self.y, (self.width, self.height), radius, passes);
        box_blur(&mut self.u, (chroma_width, chroma_height), radius, passes);
        box_blur(&mut self.v, (chroma_width, chroma_height), radius, passes);
        self
    }

    pub fn brightened(mut self, offset: f64) -> Self {
        for value in &mut self.y {
            *value = (f64::from(*value) + offset).round().clamp(0.0, 255.0) as u8;
        }
        self
    }

    pub fn faded(mut self, gain: f64) -> Self {
        if gain >= 1.0 {
            return self;
        }
        for value in &mut self.y {
            *value = (16.0 + (f64::from(*value) - 16.0).max(0.0) * gain).round() as u8;
        }
        for value in self.u.iter_mut().chain(self.v.iter_mut()) {
            *value = (128.0 + (f64::from(*value) - 128.0) * gain).round() as u8;
        }
        self
    }

    pub fn scaled(self, width: usize, height: usize) -> Result<Self> {
        if (width, height) == (self.width, self.height) {
            return Ok(self);
        }
        let chroma = self.chroma();
        let target = (width.div_ceil(2), height.div_ceil(2));
        Ok(Self {
            width,
            height,
            y: resize_plane(self.y, (self.width, self.height), (width, height))?,
            u: resize_plane(self.u, chroma, target)?,
            v: resize_plane(self.v, chroma, target)?,
        })
    }

    pub fn limited(mut self, color: Color) -> Self {
        if !color.full {
            return self;
        }
        for value in &mut self.y {
            *value = (16 + (u32::from(*value) * 219 + 127) / 255) as u8;
        }
        for value in self.u.iter_mut().chain(self.v.iter_mut()) {
            *value = (128.0 + (f32::from(*value) - 128.0) * 224.0 / 255.0).round() as u8;
        }
        self
    }

    pub fn rgb(self, color: Color, width: usize, height: usize) -> Result<RgbImage> {
        let size = (self.width, self.height);
        let chroma = self.chroma();
        let y = resize_plane(self.y, size, (width, height))?;
        let u = resize_plane(self.u, chroma, (width, height))?;
        let v = resize_plane(self.v, chroma, (width, height))?;
        let kg = 1.0 - color.kr - color.kb;
        let (luma_scale, luma_offset, chroma_scale) = if color.full {
            (1.0, 0.0, 1.0)
        } else {
            (255.0 / 219.0, 16.0, 255.0 / 224.0)
        };
        let red_v = 2.0 * (1.0 - color.kr) * chroma_scale;
        let blue_u = 2.0 * (1.0 - color.kb) * chroma_scale;
        let green_u = blue_u * color.kb / kg;
        let green_v = red_v * color.kr / kg;
        let mut raw = Vec::with_capacity(width * height * 3);
        for ((&luma, &cb), &cr) in y.iter().zip(&u).zip(&v) {
            let l = (f32::from(luma) - luma_offset) * luma_scale;
            let cb = f32::from(cb) - 128.0;
            let cr = f32::from(cr) - 128.0;
            let clamp = |value: f32| value.round().clamp(0.0, 255.0) as u8;
            raw.push(clamp(l + red_v * cr));
            raw.push(clamp(l - green_u * cb - green_v * cr));
            raw.push(clamp(l + blue_u * cb));
        }
        RgbImage::from_raw(width as u32, height as u32, raw)
            .ok_or_else(|| anyhow!("internal error: RGB conversion produced the wrong size"))
    }
}

struct Reorder<P> {
    emit: Vec<usize>,
    wanted: HashMap<usize, usize>,
    next: usize,
    pending: HashMap<usize, P>,
}

impl<P> Reorder<P> {
    fn new(emit: &[usize]) -> Self {
        Self {
            emit: emit.to_vec(),
            wanted: emit
                .iter()
                .enumerate()
                .map(|(position, index)| (*index, position))
                .collect(),
            next: 0,
            pending: HashMap::new(),
        }
    }

    fn done(&self) -> bool {
        self.next >= self.emit.len()
    }

    fn remaining(&self) -> &[usize] {
        self.emit.get(self.next..).unwrap_or_default()
    }

    fn push(&mut self, index: usize, picture: P) -> Vec<(usize, P)> {
        let mut out = Vec::new();
        match self.wanted.get(&index) {
            Some(position) if *position >= self.next => {
                self.pending.insert(index, picture);
            }
            _ => return out,
        }
        while let Some(&index) = self.emit.get(self.next) {
            if let Some(picture) = self.pending.remove(&index) {
                out.push((index, picture));
                self.next += 1;
            } else if self.pending.len() > 32 {
                self.next += 1;
            } else {
                break;
            }
        }
        out
    }

    fn drain(&mut self) -> Vec<(usize, P)> {
        let mut out = Vec::new();
        while let Some(&index) = self.emit.get(self.next) {
            if let Some(picture) = self.pending.remove(&index) {
                out.push((index, picture));
            }
            self.next += 1;
        }
        out
    }
}

pub struct Job {
    pub first: usize,
    pub last: usize,
    pub emit: Vec<usize>,
    pub lead: usize,
}

pub struct Frames<'a, P = Picture> {
    rx: Receiver<Result<(usize, P)>>,
    tracker: &'a crate::progress::Tracker,
}

impl<P> Frames<'_, P> {
    pub fn next(&mut self) -> Result<Option<(usize, P)>> {
        match self.rx.recv() {
            Ok(Ok(item)) => {
                self.tracker.advance(1)?;
                Ok(Some(item))
            }
            Ok(Err(error)) => Err(error),
            Err(_) => Ok(None),
        }
    }
}

#[derive(Clone)]
pub struct Clip {
    pub path: PathBuf,
    pub movie: Movie,
    pub track: usize,
    stream: Stream,
    coded: (usize, usize),
    decode_bytes: usize,
    profile: String,
    pub signal: Signal,
    pub source_colors: Option<SourceColors>,
    pub hdr_metadata: HdrMetadata,
    pub pts: Vec<f64>,
    pub order: Vec<usize>,
    pub end: f64,
    orient: Orient,
    pub width: usize,
    pub height: usize,
    pub color: Color,
    sdr: Option<Arc<Sdr>>,
    idr: Arc<Mutex<HashMap<usize, bool>>>,
    decoding: Arc<AtomicU8>,
    ran: Arc<AtomicU8>,
    #[cfg(test)]
    pub(super) fail_hardware_at: Arc<AtomicUsize>,
}

fn profile_name(profile: u8) -> String {
    match profile {
        66 => "Baseline".to_owned(),
        77 => "Main".to_owned(),
        88 => "Extended".to_owned(),
        100 => "High".to_owned(),
        110 => "High 10".to_owned(),
        122 => "High 4:2:2".to_owned(),
        244 => "High 4:4:4 Predictive".to_owned(),
        44 => "CAVLC 4:4:4 Intra".to_owned(),
        118 => "Multiview High".to_owned(),
        128 => "Stereo High".to_owned(),
        83 | 86 => "Scalable (SVC)".to_owned(),
        other => format!("profile_idc {other}"),
    }
}

fn check_stream(info: &SpsInfo) -> Result<()> {
    if !matches!(info.profile, 44 | 66 | 77 | 100 | 110 | 122 | 244) {
        return Err(unsupported(format!(
            "the video uses the H.264 {} profile, which no pure-Rust decoder Kimoyo includes can decode; H.264 {SUPPORTED} are supported",
            profile_name(info.profile)
        )));
    }
    if info.bit_depth_luma > 10 || info.bit_depth_chroma > 10 {
        return Err(unsupported(format!(
            "the video uses {}-bit samples, which Kimoyo cannot decode; 8-bit and 10-bit are supported",
            info.bit_depth_luma.max(info.bit_depth_chroma)
        )));
    }
    check_size(info.width as usize, info.height as usize)
}

fn yuv_bytes((width, height): (usize, usize)) -> usize {
    width * height * 3 / 2
}

fn decode_bytes(frame: usize, references: usize) -> usize {
    frame * (DECODE_FRAMES + DECODE_FRAMES_PER_REFERENCE * references.min(16))
}

fn h264_frame_bytes(info: &SpsInfo) -> usize {
    let half_planes = match info.chroma_format {
        0 => 2,
        1 => 3,
        2 => 4,
        _ => 6,
    };
    let sample = if info.bit_depth_luma.max(info.bit_depth_chroma) > 8 {
        2
    } else {
        1
    };
    info.coded_width as usize * info.coded_height as usize * half_planes / 2 * sample
}

fn check_size(width: usize, height: usize) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(unsupported("the video reports a zero picture size"));
    }
    if width > SIDE_MAX || height > SIDE_MAX || width * height > PIXELS_MAX {
        return Err(unsupported(format!(
            "the video is {width}x{height}; at most 8192x4352 pixels can be decoded"
        )));
    }
    Ok(())
}

fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

struct Opened {
    stream: Stream,
    coded: (usize, usize),
    decode_bytes: usize,
    profile: String,
    signal: Signal,
}

const ANNEX_B: usize = 0;
const PARAMETER_PEEK: u32 = 1024;

fn h264_nals(data: &[u8], length_size: usize) -> Vec<NalUnit<'_>> {
    if length_size == ANNEX_B {
        parse_annex_b(data)
    } else {
        parse_avcc(data, length_size)
    }
}

fn has_sps(nals: &[NalUnit<'_>]) -> bool {
    nals.iter().any(|nal| nal.nal_unit_type == NalUnitType::Sps)
}

fn in_band_framing(first: &[u8]) -> Option<usize> {
    if first.starts_with(&[0, 0, 1]) || first.starts_with(&[0, 0, 0, 1]) {
        return has_sps(&parse_annex_b(first)).then_some(ANNEX_B);
    }
    [4, 2, 1]
        .into_iter()
        .find(|&size| has_sps(&parse_avcc(first, size)))
}

pub fn annex_b_size(data: &[u8]) -> Option<(usize, usize)> {
    sps_size(data, ANNEX_B)
}

fn sps_size(data: &[u8], length_size: usize) -> Option<(usize, usize)> {
    h264_nals(data, length_size)
        .iter()
        .find(|nal| nal.nal_unit_type == NalUnitType::Sps)
        .and_then(|nal| parse_sps_info(nal).ok())
        .map(|info| (info.width as usize, info.height as usize))
}

fn dominant_size(
    file: &mut MediaReader,
    video: &Track,
    length_size: usize,
    first: (usize, usize),
) -> Result<(usize, usize)> {
    let mut frames: HashMap<(usize, usize), usize> = HashMap::new();
    let mut current = first;
    let mut head = Vec::new();
    for sample in &video.samples {
        if sample.sync {
            let peek = sample.size.min(PARAMETER_PEEK) as usize;
            head.resize(peek, 0);
            file.seek(SeekFrom::Start(sample.offset))?;
            file.read_exact(&mut head).map_err(|_| {
                invalid("the video is truncated: a frame runs past the end of the file")
            })?;
            if let Some(size) = sps_size(&head, length_size) {
                check_size(size.0, size.1)?;
                current = size;
            }
        }
        *frames.entry(current).or_default() += 1;
    }
    Ok(frames
        .into_iter()
        .max_by_key(|&((width, height), count)| (count, width * height))
        .map_or(first, |(size, _)| size))
}

fn open_h264(path: &Path, video: &Track) -> Result<Opened> {
    let mut file = MediaReader::for_track(path, video)?;
    let mut first = Vec::new();
    read_sample(&mut file, &video.samples[0], &mut first)?;
    let stored = sample_entry(video)
        .and_then(|entry| entry.get(78..))
        .and_then(|children| child_box(children, *b"avcC"))
        .map(<[u8]>::to_vec);
    let (avcc, length_size, mut info) = if let Some(avcc) = stored {
        let config = parse_avcc_config(&avcc)
            .map_err(|error| unsupported(format!("the H.264 configuration is damaged: {error}")))?;
        let info = config
            .sps_nals
            .first()
            .map(parse_sps_info)
            .transpose()
            .map_err(|error| unsupported(format!("the H.264 parameters are damaged: {error}")))?;
        let length_size = config.length_size;
        (avcc, length_size, info)
    } else {
        let length_size = in_band_framing(&first).ok_or_else(|| {
            unsupported(
                "the H.264 track has no decoder configuration (avcC) and its first frame carries no sequence parameter set; the file is damaged",
            )
        })?;
        (Vec::new(), length_size, None)
    };
    let in_band = has_sps(&h264_nals(&first, length_size));
    if info.is_none() {
        info = h264_nals(&first, length_size)
            .iter()
            .find(|nal| nal.nal_unit_type == NalUnitType::Sps)
            .map(parse_sps_info)
            .transpose()
            .map_err(|error| unsupported(format!("the H.264 parameters are damaged: {error}")))?;
    }
    let info = info.ok_or_else(|| unsupported("the H.264 track has no sequence parameter set"))?;
    check_stream(&info)?;
    let first_size = (info.width as usize, info.height as usize);
    let coded = if in_band {
        dominant_size(&mut file, video, length_size, first_size)?
    } else {
        first_size
    };
    Ok(Opened {
        coded,
        decode_bytes: decode_bytes(h264_frame_bytes(&info), info.reference_frames as usize),
        profile: format!("H.264 {}", profile_name(info.profile)),
        signal: Signal {
            primaries: info.primaries,
            transfer: info.transfer,
            matrix: info.matrix,
            full_range: info.full_range,
        },
        stream: Stream::H264 {
            avcc,
            length_size,
            accelerated: info.chroma_format == 1
                && info.bit_depth_luma == 8
                && info.bit_depth_chroma == 8,
        },
    })
}

fn probe(path: &Path, video: &Track, stream: Stream) -> Result<Opened> {
    let mut file = MediaReader::for_track(path, video)?;
    let mut bytes = Vec::new();
    let mut engine = engine(&stream, Depth::Eight)?;
    let mut first = None;
    for (index, sample) in video.samples.iter().enumerate().take(64) {
        read_sample(&mut file, sample, &mut bytes)?;
        let (pictures, error) = feed(&mut engine, &bytes, index);
        if let Some((picture, _)) = pictures.into_iter().next() {
            first = Some(picture);
            break;
        }
        if let Some(error) = error {
            return Err(unsupported(format!(
                "the {} video could not be decoded: {error}",
                stream_name(&stream)
            )));
        }
        if index == 0 {
            if let Ok(rest) = finish(&mut engine) {
                if let Some((picture, _)) = rest.into_iter().next() {
                    first = Some(picture);
                    break;
                }
            }
            engine = self::engine(&stream, Depth::Eight)?;
            read_sample(&mut file, sample, &mut bytes)?;
            drop(feed(&mut engine, &bytes, index));
        }
    }
    let picture = first.ok_or_else(|| {
        unsupported(format!(
            "the {} video produced no picture; the file is damaged or uses a feature Kimoyo does not support",
            stream_name(&stream)
        ))
    })?;
    let (width, height) = picture.size();
    check_size(width, height)?;
    let (signal, profile) = match (&stream, &engine) {
        (Stream::Hevc(config), _) => (
            Signal::from_format(PictureFormat::of_track(path, video)),
            format!("HEVC {}", super::codecs::hevc_profile(config.profile)),
        ),
        (_, Engine::Av1(decoder)) => {
            let (primaries, transfer, matrix, full, profile) =
                decoder.sequence().unwrap_or((2, 2, 2, false, 0));
            let name = match profile {
                0 => "Main",
                1 => "High",
                _ => "Professional",
            };
            (
                Signal {
                    primaries,
                    transfer,
                    matrix,
                    full_range: full,
                },
                format!("AV1 {name}"),
            )
        }
        (Stream::Mpeg4(..), _) => {
            let level = match &engine {
                Engine::Mpeg4(decoder) => decoder.profile_level(),
                _ => None,
            };
            (
                Signal {
                    primaries: 2,
                    transfer: 2,
                    matrix: 2,
                    full_range: false,
                },
                match level {
                    _ if is_h263(video.codec) => "H.263".to_owned(),
                    Some(0xf0..=0xf7) => "MPEG-4 Part 2 Advanced Simple".to_owned(),
                    Some(0x01..=0x08) => "MPEG-4 Part 2 Simple".to_owned(),
                    _ => "MPEG-4 Part 2".to_owned(),
                },
            )
        }
        (Stream::Mpeg2(_), _) => {
            let sequence = match &engine {
                Engine::Mpeg2(decoder) => decoder.sequence(),
                _ => None,
            };
            let (primaries, transfer, matrix) = sequence.and_then(|info| info.colour).unwrap_or(
                if sequence.is_some_and(|info| !info.mpeg2) {
                    (2, 2, 6)
                } else {
                    (2, 2, 2)
                },
            );
            (
                Signal {
                    primaries,
                    transfer,
                    matrix,
                    full_range: false,
                },
                sequence.map_or_else(
                    || "MPEG-2 Video".to_owned(),
                    filmcraft_mpeg2v::SequenceInfo::codec_name,
                ),
            )
        }
        (Stream::Vp8, _) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 6,
                full_range: false,
            },
            "VP8".to_owned(),
        ),
        (Stream::Vp9, _) => {
            read_sample(&mut file, &video.samples[0], &mut bytes)?;
            let info = filmcraft_vp9::keyframe_info(&bytes);
            let matrix = info
                .as_ref()
                .map_or(2, |info| super::codecs::vp9_matrix(info.color.color_space));
            (
                Signal {
                    primaries: 2,
                    transfer: 2,
                    matrix,
                    full_range: info.as_ref().is_some_and(|info| info.color.full_range),
                },
                format!(
                    "VP9 Profile {}",
                    info.as_ref().map_or(0, |info| info.profile)
                ),
            )
        }
        (Stream::ProRes(codec), _) => {
            read_sample(&mut file, &video.samples[0], &mut bytes)?;
            let (primaries, transfer, matrix) =
                super::codecs::prores_signal(&bytes).unwrap_or((2, 2, 2));
            (
                Signal {
                    primaries,
                    transfer,
                    matrix,
                    full_range: false,
                },
                super::codecs::prores_name(*codec).to_owned(),
            )
        }
        (Stream::Mjpeg, _) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 6,
                full_range: true,
            },
            "Motion JPEG".to_owned(),
        ),
        (Stream::Uncompressed(codec, _), _) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 2,
                full_range: false,
            },
            if codec == b"v210" {
                "Uncompressed 10-bit 4:2:2 (v210)".to_owned()
            } else {
                "Uncompressed 8-bit 4:2:2 (2vuy)".to_owned()
            },
        ),
        (Stream::Ffv1(..), Engine::Ffv1(decoder)) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: if decoder.is_rgb() { 1 } else { 2 },
                full_range: decoder.is_full_range(),
            },
            decoder.layout(),
        ),
        (Stream::Animation(depth, _, _), _) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 1,
                full_range: true,
            },
            match *depth {
                32 => "32-bit with alpha".to_owned(),
                1 => "1-bit black and white".to_owned(),
                33..=40 => format!("{}-bit grayscale", depth - 32),
                2..=8 => format!("{depth}-bit paletted"),
                _ => format!("{depth}-bit"),
            },
        ),
        (Stream::Retro(..) | Stream::Png, _) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 1,
                full_range: true,
            },
            String::new(),
        ),
        (Stream::UtVideo(codec, ..), _) => {
            let rgb = matches!(codec, b"ULRG" | b"ULRA");
            (
                Signal {
                    primaries: 2,
                    transfer: 2,
                    matrix: if rgb { 1 } else { 6 },
                    full_range: rgb,
                },
                super::lossless::ut_video_layout(*codec).to_owned(),
            )
        }
        (Stream::Theora(_), Engine::Theora(decoder)) => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 6,
                full_range: false,
            },
            decoder.layout().to_owned(),
        ),
        (Stream::Dv, _) => {
            read_sample(&mut file, &video.samples[0], &mut bytes)?;
            let format =
                super::dv::format(&bytes).map_err(|error| unsupported(error.to_string()))?;
            (
                Signal {
                    primaries: 2,
                    transfer: 2,
                    matrix: 6,
                    full_range: false,
                },
                format.name().to_owned(),
            )
        }
        _ => (
            Signal {
                primaries: 2,
                transfer: 2,
                matrix: 2,
                full_range: false,
            },
            String::new(),
        ),
    };
    Ok(Opened {
        coded: (width, height),
        decode_bytes: decode_bytes(
            yuv_bytes((width.next_multiple_of(64), height.next_multiple_of(64))),
            PROBED_REFERENCES,
        ),
        profile,
        signal,
        stream,
    })
}

fn convert(ready: Vec<(Frame, usize)>, depth: Depth, out: &mut Images) -> Result<()> {
    for (frame, index) in ready {
        if index != usize::MAX {
            out.push((Picture::image(frame, depth)?, index));
        }
    }
    Ok(())
}

fn stream_name(stream: &Stream) -> &'static str {
    match stream {
        Stream::H264 { .. } => "H.264",
        Stream::Hevc(_) => "HEVC",
        Stream::Av1 => "AV1",
        Stream::Vp8 => "VP8",
        Stream::Vp9 => "VP9",
        Stream::Mpeg2(_) => "MPEG-1/2",
        Stream::Mpeg4(..) => "MPEG-4 Part 2",
        Stream::ProRes(_) => "ProRes",
        Stream::Mjpeg => "Motion JPEG",
        Stream::Dv => "DV",
        Stream::Uncompressed(..) => "uncompressed 4:2:2",
        Stream::Ffv1(..) => "FFV1",
        Stream::Theora(_) => "Theora",
        Stream::Animation(..) => "Apple Animation",
        Stream::Png => "PNG",
        Stream::Retro(codec, ..) => super::retro::codec_name(*codec),
        Stream::UtVideo(..) => "Ut Video",
    }
}

fn engine(stream: &Stream, depth: Depth) -> Result<Engine> {
    Ok(match stream {
        Stream::H264 {
            avcc, length_size, ..
        } => {
            let mut decoder: OrderedDecoder<usize> = OrderedDecoder::with_max_depth(1);
            let config = if avcc.is_empty() {
                None
            } else {
                Some(parse_avcc_config(avcc).map_err(|error| {
                    unsupported(format!("the H.264 configuration is damaged: {error}"))
                })?)
            };
            for nal in config
                .iter()
                .flat_map(|config| config.sps_nals.iter().chain(&config.pps_nals))
            {
                drop(
                    decoder
                        .decode_nal_with_meta(nal, usize::MAX)
                        .map_err(|error| {
                            unsupported(format!("the H.264 parameters are damaged: {error}"))
                        })?,
                );
            }
            Engine::H264(Box::new(decoder), *length_size, depth)
        }
        Stream::Hevc(config) => {
            Engine::Hevc(Box::new(super::codecs::Hevc::new(config, depth).map_err(
                |error| unsupported(format!("the HEVC parameters are damaged: {error}")),
            )?))
        }
        Stream::Av1 => Engine::Av1(Box::new(super::codecs::Av1::new(depth).map_err(
            |error| {
                let reason = super::codecs::av1_trouble(&error);
                anyhow!("the AV1 decoder could not start: {reason}")
            },
        )?)),
        Stream::Vp8 => Engine::Vp8(Box::new(super::codecs::Vp8::new())),
        Stream::Vp9 => Engine::Vp9(Box::new(super::codecs::Vp9::new(depth))),
        Stream::Mpeg2(header) => Engine::Mpeg2(Box::new(super::codecs::Mpeg2::new(header))),
        Stream::Mpeg4(config, resolution) => {
            Engine::Mpeg4(Box::new(super::codecs::Mpeg4::new(config, *resolution)))
        }
        Stream::ProRes(_) => Engine::ProRes(depth),
        Stream::Mjpeg => Engine::Mjpeg,
        Stream::Dv => Engine::Dv,
        Stream::Uncompressed(codec, size) => Engine::Uncompressed(*codec, *size),
        Stream::Animation(depth, size, palette) => Engine::Animation(Box::new(
            super::lossless::Animation::new(*depth, *size, palette.clone())
                .map_err(|error| unsupported(error.to_string()))?,
        )),
        Stream::Png => Engine::Png,
        Stream::Retro(codec, size, bitmap) => Engine::Retro(Box::new(super::retro::Decoder::new(
            *codec,
            *size,
            bitmap.clone(),
        ))),
        Stream::UtVideo(codec, config, size) => Engine::UtVideo(Box::new(
            super::lossless::UtVideo::new(*codec, config, *size)
                .map_err(|error| unsupported(error.to_string()))?,
        )),
        Stream::Theora(config) => {
            Engine::Theora(Box::new(super::codecs::Theora::new(config).map_err(
                |error| unsupported(format!("the Theora video could not start: {error}")),
            )?))
        }
        Stream::Ffv1(config, size) => Engine::Ffv1(Box::new(
            super::codecs::Ffv1::new(config, *size)
                .map_err(|error| unsupported(format!("the FFV1 video could not start: {error}")))?,
        )),
    })
}

fn feed(engine: &mut Engine, bytes: &[u8], index: usize) -> (Images, Option<String>) {
    match engine {
        Engine::H264(decoder, length_size, depth) => {
            let mut out = Vec::new();
            for nal in h264_nals(bytes, *length_size) {
                match decoder.decode_nal_with_meta(&nal, index) {
                    Ok(ready) => {
                        if let Err(error) = convert(ready, *depth, &mut out) {
                            return (out, Some(error.to_string()));
                        }
                    }
                    Err(error) => return (out, Some(error.to_string())),
                }
            }
            (out, None)
        }
        Engine::Hevc(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (out, None),
            Err((error, out)) => (out, Some(error.to_string())),
        },
        Engine::Av1(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (out, None),
            Err(error) => (
                Vec::new(),
                Some(super::codecs::av1_trouble(&error).to_owned()),
            ),
        },
        Engine::Vp8(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Engine::Mpeg4(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        Engine::Mpeg2(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Engine::Vp9(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (out, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Engine::ProRes(depth) => match super::codecs::prores(bytes, index, *depth) {
            Ok(picture) => (vec![picture], None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Engine::Mjpeg => match super::codecs::mjpeg(bytes, index) {
            Ok(picture) => (eight(vec![picture]), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Engine::Uncompressed(codec, size) => {
            match super::codecs::uncompressed(*codec, bytes, *size, index) {
                Ok(picture) => (eight(vec![picture]), None),
                Err(error) => (Vec::new(), Some(error.to_string())),
            }
        }
        Engine::Dv => match super::codecs::dv(bytes, index) {
            Ok(picture) => (eight(vec![picture]), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Engine::Ffv1(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        Engine::Theora(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        Engine::Animation(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        Engine::Retro(decoder) => (eight(decoder.feed(bytes, index)), None),
        Engine::Png => match super::lossless::png(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        Engine::UtVideo(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (eight(out), None),
            Err(error) => (Vec::new(), Some(error)),
        },
        #[cfg(target_os = "macos")]
        Engine::Hardware(decoder) => match decoder.feed(bytes, index) {
            Ok(out) => (out, None),
            Err(error) => (Vec::new(), Some(error)),
        },
    }
}

fn finish(engine: &mut Engine) -> Result<Images> {
    match engine {
        Engine::H264(decoder, _, depth) => {
            let mut out = Vec::new();
            convert(decoder.flush_with_meta(), *depth, &mut out)?;
            Ok(out)
        }
        Engine::Hevc(decoder) => decoder.flush(),
        Engine::Av1(decoder) => decoder.flush().map_err(|error| {
            let reason = super::codecs::av1_trouble(&error);
            unsupported(format!("the AV1 video could not be decoded: {reason}"))
        }),
        Engine::Vp9(decoder) => Ok(decoder.flush()),
        Engine::Mpeg2(decoder) => Ok(eight(decoder.flush())),
        Engine::Mpeg4(decoder) => Ok(eight(decoder.flush())),
        #[cfg(target_os = "macos")]
        Engine::Hardware(decoder) => decoder.finish().map_err(|error| anyhow!(error)),
        Engine::Vp8(_)
        | Engine::ProRes(_)
        | Engine::Mjpeg
        | Engine::Dv
        | Engine::Uncompressed(..)
        | Engine::Ffv1(_)
        | Engine::Theora(_)
        | Engine::Animation(_)
        | Engine::Png
        | Engine::Retro(_)
        | Engine::UtVideo(_) => Ok(Vec::new()),
    }
}

pub(super) fn animation_depth(video: &Track) -> u16 {
    sample_entry(video)
        .and_then(|entry| entry.get(74..76))
        .map_or(24, |depth| u16::from_be_bytes([depth[0], depth[1]]))
}

pub(super) fn retro_bitmap(video: &Track) -> super::retro::Bitmap {
    if let Some(header) = sample_config(video, *b"bmih") {
        return super::retro::bitmap_info(&header);
    }
    let depth = animation_depth(video);
    super::retro::Bitmap {
        depth,
        palette: sample_entry(video)
            .filter(|_| depth <= 8)
            .map(super::lossless::animation_palette),
    }
}

pub(super) fn coded_or_display(video: &Track) -> (usize, usize) {
    video.coded_size.map_or(
        (video.width as usize, video.height as usize),
        |(width, height)| (usize::from(width), usize::from(height)),
    )
}

pub(super) fn sample_config(track: &Track, kind: [u8; 4]) -> Option<Vec<u8>> {
    sample_entry(track)
        .and_then(|entry| entry.get(78..))
        .and_then(|children| child_box(children, kind))
        .map(<[u8]>::to_vec)
}

pub(super) fn global_config(track: &Track) -> Vec<u8> {
    sample_entry(track)
        .and_then(|entry| entry.get(78..))
        .and_then(|children| child_box(children, *b"glbl"))
        .map(<[u8]>::to_vec)
        .unwrap_or_default()
}

pub(super) fn sample_entry(track: &Track) -> Option<&[u8]> {
    let stsd = track.node.find(&[b"mdia", b"minf", b"stbl", b"stsd"])?;
    let entry = stsd.payload.get(8..)?;
    let size = u32::from_be_bytes(entry.get(..4)?.try_into().ok()?) as usize;
    entry.get(8..size.min(entry.len()))
}

pub(super) fn child_box(mut data: &[u8], kind: [u8; 4]) -> Option<&[u8]> {
    while data.len() >= 8 {
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        if size < 8 || size > data.len() {
            return None;
        }
        if data.get(4..8)? == kind.as_slice() {
            return data.get(8..size);
        }
        data = data.get(size..)?;
    }
    None
}

pub(super) fn read_sample(
    file: &mut MediaReader,
    sample: &Sample,
    bytes: &mut Vec<u8>,
) -> Result<()> {
    if sample.size > SAMPLE_MAX {
        return Err(invalid(format!(
            "a video frame claims {} bytes; the file is damaged",
            sample.size
        )));
    }
    bytes.resize(sample.size as usize, 0);
    file.seek(SeekFrom::Start(sample.offset))?;
    file.read_exact(bytes)
        .map_err(|_| invalid("the video is truncated: a frame runs past the end of the file"))
}

pub fn is_mpeg12(codec: [u8; 4]) -> bool {
    matches!(
        &codec,
        b"mp1v"
            | b"mp2v"
            | b"m1v "
            | b"m2v1"
            | b"mpg1"
            | b"mpg2"
            | b"mpeg"
            | b"hdv1"
            | b"hdv2"
            | b"hdv3"
            | b"hdv4"
            | b"hdv5"
            | b"hdv6"
            | b"hdv7"
            | b"hdv8"
            | b"hdv9"
            | b"mx3p"
            | b"mx4p"
            | b"mx5p"
            | b"mx3n"
            | b"mx4n"
            | b"mx5n"
    ) || codec.starts_with(b"xd5")
        || codec.starts_with(b"xdv")
        || codec.starts_with(b"xdh")
}

fn first_sample(path: &Path, video: &Track) -> Result<Vec<u8>> {
    let mut file = MediaReader::for_track(path, video)?;
    let mut bytes = Vec::new();
    if let Some(sample) = video.samples.first() {
        read_sample(&mut file, sample, &mut bytes)?;
    }
    Ok(bytes)
}

pub(super) fn starts_with_mpeg12_sequence(path: &Path, video: &Track) -> bool {
    let object = sample_entry(video)
        .and_then(|entry| entry.get(78..))
        .and_then(|children| child_box(children, *b"esds"))
        .and_then(super::codecs::esds_object_type);
    match object {
        Some(object) => matches!(object, 0x60..=0x6a),
        None => first_sample(path, video).is_ok_and(|bytes| {
            bytes.starts_with(&[0, 0, 1, 0xb3])
                && !bytes.windows(4).any(|code| code == [0, 0, 1, 0xb6])
        }),
    }
}

fn open_mpeg2(path: &Path, video: &Track) -> Result<Opened> {
    let header = super::codecs::mpeg2_header(&first_sample(path, video)?).ok_or_else(|| {
        unsupported("the MPEG-1/2 video does not start with a sequence header; the file is damaged")
    })?;
    probe(path, video, Stream::Mpeg2(header))
}

fn open_h263(path: &Path, video: &Track) -> Result<Opened> {
    if super::mpeg4::h263_extended(&first_sample(path, video)?) {
        return Err(unsupported(
            "the video is H.263+ (H.263 version 2, with an extended picture header), which Kimoyo does not decode; baseline H.263, as phones recorded it in 3GP, is decoded",
        ));
    }
    open_mpeg4(path, video)
}

fn open_mpeg4(path: &Path, video: &Track) -> Result<Opened> {
    let mut config = sample_entry(video)
        .and_then(|entry| entry.get(78..))
        .and_then(|children| child_box(children, *b"esds"))
        .and_then(super::codecs::esds_specific)
        .unwrap_or_default();
    let mut file = MediaReader::for_track(path, video)?;
    let mut frames = Vec::new();
    for sample in video.samples.iter().take(MPEG4_TIMING_PEEK) {
        let mut bytes = Vec::new();
        read_sample(&mut file, sample, &mut bytes)?;
        frames.push(bytes);
    }
    let layer = if config.is_empty() {
        frames
            .first()
            .map(|first| super::mpeg4::config(first))
            .unwrap_or_default()
    } else {
        config.clone()
    };
    let resolution = super::mpeg4::consistent_resolution(&layer, &frames);
    if let Some(patched) =
        resolution.and_then(|resolution| super::mpeg4::with_resolution(&config, resolution))
    {
        config = patched;
    }
    probe(path, video, Stream::Mpeg4(config, resolution))
}

const MPEG4_TIMING_PEEK: usize = 12;

const PLACEHOLDER_MAX: u32 = 32;

fn mpeg4_increment(path: &Path, video: &Track) -> Result<usize> {
    let first = first_sample(path, video)?;
    let mut decoder = oxideav_mpeg4video::decoder::Mpeg4VideoDecoder::new();
    drop(decoder.decode(&super::mpeg4::config(&first)));
    Ok(decoder.vol().map_or(16, |vol| {
        super::mpeg4::increment_bits(vol.time_increment_resolution)
    }))
}

fn mpeg4_unpacked(path: &Path, video: &Track) -> Result<Option<Vec<Sample>>> {
    let samples = &video.samples;
    if samples.iter().any(|sample| sample.cts != 0)
        || !samples
            .windows(2)
            .any(|pair| pair[1].size <= PLACEHOLDER_MAX && pair[0].size > PLACEHOLDER_MAX)
    {
        return Ok(None);
    }
    let increment = mpeg4_increment(path, video)?;
    let mut file = MediaReader::for_track(path, video)?;
    let mut heads = Vec::with_capacity(samples.len());
    for (index, sample) in samples.iter().enumerate() {
        let wanted = sample.size <= PLACEHOLDER_MAX
            || samples
                .get(index + 1)
                .is_some_and(|next| next.size <= PLACEHOLDER_MAX);
        let mut bytes = Vec::new();
        if wanted {
            read_sample(&mut file, sample, &mut bytes)?;
        }
        heads.push(bytes);
    }
    Ok(super::mpeg4::unpack(samples, &heads, increment))
}

fn mpeg4_display_times(path: &Path, video: &Track, pts: &mut [f64]) -> Result<()> {
    let mut file = MediaReader::for_track(path, video)?;
    let mut head = Vec::new();
    let mut kinds = Vec::with_capacity(video.samples.len());
    for sample in &video.samples {
        file.seek(SeekFrom::Start(sample.offset))?;
        head.clear();
        (&mut file)
            .take(u64::from(sample.size).min(MPEG2_HEADER_PEEK))
            .read_to_end(&mut head)?;
        let mut kind = super::mpeg4::first_kind(&head);
        if kind.is_none() && u64::from(sample.size) > MPEG2_HEADER_PEEK {
            read_sample(&mut file, sample, &mut head)?;
            kind = super::mpeg4::first_kind(&head);
        }
        let Some(kind) = kind else {
            return Ok(());
        };
        kinds.push(kind);
    }
    let display = super::mpeg4::display_order(&kinds);
    let decoded: Vec<f64> = pts.to_vec();
    let last = decoded.len().saturating_sub(1);
    for (time, position) in pts.iter_mut().zip(display) {
        *time = decoded[position.min(last)];
    }
    Ok(())
}

const MPEG2_HEADER_PEEK: u64 = 4096;

fn mpeg2_display_times(path: &Path, video: &Track, pts: &mut [f64]) -> Result<()> {
    let mut file = MediaReader::for_track(path, video)?;
    let mut head = Vec::new();
    let mut display = Vec::with_capacity(video.samples.len());
    let (mut base, mut next, mut previous) = (0usize, 0usize, None::<u16>);
    for sample in &video.samples {
        file.seek(SeekFrom::Start(sample.offset))?;
        head.clear();
        (&mut file)
            .take(u64::from(sample.size).min(MPEG2_HEADER_PEEK))
            .read_to_end(&mut head)?;
        let mut unit = filmcraft_mpeg2v::scan_access_unit(&head);
        if unit.pictures.is_empty() && u64::from(sample.size) > MPEG2_HEADER_PEEK {
            read_sample(&mut file, sample, &mut head)?;
            unit = filmcraft_mpeg2v::scan_access_unit(&head);
        }
        let Some((picture, _)) = unit.pictures.first() else {
            return Ok(());
        };
        let order = picture.temporal_reference;
        if unit.gop.is_some() {
            base = next;
        } else if previous.is_some_and(|last| order + 512 < last) {
            base += 1024;
        }
        previous = Some(order);
        let position = base + usize::from(order);
        next = next.max(position + 1);
        display.push(position);
    }
    let decoded: Vec<f64> = pts.to_vec();
    let last = decoded.len().saturating_sub(1);
    for (time, position) in pts.iter_mut().zip(display) {
        *time = decoded[position.min(last)];
    }
    Ok(())
}

fn presentation(track: &Track, movie_timescale: u32) -> (Vec<f64>, f64, f64) {
    let empty = track.edit.empty as f64 / f64::from(movie_timescale.max(1));
    let media_time = if track.edit.duration.is_some() {
        track.edit.media_time
    } else {
        0
    };
    let end = track.presented_end(movie_timescale);
    let scale = f64::from(track.timescale);
    let mut dts = 0i64;
    let pts = track
        .samples
        .iter()
        .map(|sample| {
            let time = empty + (dts + i64::from(sample.cts) - media_time) as f64 / scale;
            dts += i64::from(sample.duration);
            time
        })
        .collect();
    (pts, empty, end)
}

fn memory() -> (Option<u64>, u64) {
    use sysinfo::{MemoryRefreshKind, RefreshKind, System};
    let system = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .ok();
    let available = system
        .as_ref()
        .map(System::available_memory)
        .filter(|bytes| *bytes > 0);
    (available, system.map_or(0, |system| system.total_memory()))
}

fn available_memory() -> Option<u64> {
    memory().0
}

pub(super) fn memory_budget(available: Option<u64>, total: u64) -> usize {
    let cap = usize::try_from(total / 4)
        .unwrap_or(usize::MAX)
        .max(MEMORY_BUDGET);
    available.map_or(cap, |bytes| {
        cap.min(usize::try_from(bytes / 4 * 3).unwrap_or(usize::MAX))
    })
}

pub(super) fn retire(active: &AtomicUsize) -> bool {
    active
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
            (count > 1).then(|| count - 1)
        })
        .is_ok()
}

pub fn workers_cap() -> usize {
    crate::cpu::threads()
}

pub fn segment_count(frames: usize, fps: f64) -> usize {
    let holding = |seconds: f64| frames / (fps * seconds).round().max(1.0) as usize;
    holding(SHORT_SEGMENT_SECONDS)
        .min(SHORT_SEGMENTS_MAX)
        .max(holding(GOP_SECONDS).min(SEGMENTS_MAX))
        .max(1)
}

impl Clip {
    pub fn open(path: &Path) -> Result<Self> {
        let mut movie = super::demux::open(path)?;
        let track = movie
            .tracks
            .iter()
            .position(|track| track.is_video() && !track.samples.is_empty())
            .ok_or_else(|| unsupported(format!("{} has no video track", path.display())))?;
        if &movie.tracks[track].codec == b"mp4v" {
            if let Some(samples) = mpeg4_unpacked(path, &movie.tracks[track])? {
                movie.tracks[track].samples = samples;
            }
        }
        let video = &movie.tracks[track];
        let opened = match &video.codec {
            b"avc1" | b"avc3" => open_h264(path, video)?,
            b"hvc1" | b"hev1" => {
                let in_band = if video.scattered.is_some() {
                    super::codecs::hevc_annex_b_config(&first_sample(path, video)?)
                } else {
                    None
                };
                let config = in_band
                    .or_else(|| {
                        sample_entry(video)
                            .and_then(|entry| entry.get(78..))
                            .and_then(|children| child_box(children, *b"hvcC"))
                            .and_then(super::codecs::hevc_config)
                    })
                    .ok_or_else(|| {
                        unsupported("the HEVC track has no usable decoder configuration (hvcC); the file is damaged")
                    })?;
                if config.chroma == 0 {
                    return Err(unsupported(
                        "the HEVC video uses monochrome chroma, which the pure-Rust HEVC decoder does not support; 4:2:0, 4:2:2 and 4:4:4 are supported",
                    ));
                }
                probe(path, video, Stream::Hevc(config))?
            }
            b"av01" => probe(path, video, Stream::Av1)?,
            b"vp08" => probe(path, video, Stream::Vp8)?,
            b"vp09" => probe(path, video, Stream::Vp9)?,
            codec @ (b"apco" | b"apcs" | b"apcn" | b"apch" | b"ap4h" | b"ap4x") => {
                probe(path, video, Stream::ProRes(*codec))?
            }
            b"jpeg" => probe(path, video, Stream::Mjpeg)?,
            codec if is_dv(*codec) || is_dvcpro_hd(*codec) => probe(path, video, Stream::Dv)?,
            codec if is_uncompressed(*codec) => {
                let size = video.coded_size.map_or(
                    (video.width as usize, video.height as usize),
                    |(width, height)| (usize::from(width), usize::from(height)),
                );
                probe(path, video, Stream::Uncompressed(*codec, size))?
            }
            b"theo" => probe(path, video, Stream::Theora(global_config(video)))?,
            b"rle " => {
                let depth = animation_depth(video);
                if !super::lossless::ANIMATION_DEPTHS.contains(&depth) {
                    return Err(unsupported(super::lossless::animation_refusal(depth)));
                }
                probe(
                    path,
                    video,
                    Stream::Animation(
                        depth,
                        coded_or_display(video),
                        sample_entry(video)
                            .map(super::lossless::animation_palette)
                            .unwrap_or_default(),
                    ),
                )?
            }
            b"png " => probe(path, video, Stream::Png)?,
            codec if super::retro::is_retro(*codec) => probe(
                path,
                video,
                Stream::Retro(*codec, coded_or_display(video), retro_bitmap(video)),
            )?,
            codec if super::lossless::is_ut_video(*codec) => probe(
                path,
                video,
                Stream::UtVideo(*codec, global_config(video), coded_or_display(video)),
            )?,
            codec if super::lossless::is_other_ut_video(*codec) => {
                return Err(unsupported(format!(
                    "the video is Ut Video {}, which Kimoyo does not decode; the classic 8-bit ULY0, ULY2, ULY4, ULRG and ULRA forms are decoded",
                    String::from_utf8_lossy(codec)
                )));
            }
            b"FFV1" => {
                let config = global_config(video);
                let size = video.coded_size.map_or(
                    (video.width as usize, video.height as usize),
                    |(width, height)| (usize::from(width), usize::from(height)),
                );
                probe(path, video, Stream::Ffv1(config, size))?
            }
            codec if is_mpeg12(*codec) => open_mpeg2(path, video)?,
            b"mp4v" if !starts_with_mpeg12_sequence(path, video) => open_mpeg4(path, video)?,
            codec if is_h263(*codec) => open_h263(path, video)?,
            b"mp4v" if starts_with_mpeg12_sequence(path, video) => open_mpeg2(path, video)?,
            other => {
                let label = video
                    .source_codec
                    .clone()
                    .unwrap_or_else(|| mp4::kind_text(*other));
                let message = match super::codec_table::recognised_name(*other) {
                    Some(name) => format!(
                        "the video is {name} ({label}), which Kimoyo does not decode; Kimoyo decodes {DECODABLE} video"
                    ),
                    None => format!(
                        "the video is {label} ({}); Kimoyo decodes {DECODABLE} video",
                        mp4::kind_text(*other)
                    ),
                };
                return Err(unsupported(message));
            }
        };
        let (mut pts, start, end) = presentation(video, movie.timescale);
        if video.samples.iter().all(|sample| sample.cts == 0) {
            match opened.stream {
                Stream::Mpeg2(_) => mpeg2_display_times(path, video, &mut pts)?,
                Stream::Mpeg4(..) => mpeg4_display_times(path, video, &mut pts)?,
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..pts.len())
            .filter(|&index| pts[index] >= start - 1e-6 && pts[index] < end - 1e-6)
            .collect();
        order.sort_by(|a, b| pts[*a].total_cmp(&pts[*b]));
        if order.is_empty() {
            return Err(unsupported("the video has no frames to show"));
        }
        let format = PictureFormat::of_track(path, video);
        let tagged = Signal::from_format(format);
        let labels = if matches!(opened.stream, Stream::H264 { .. }) {
            tagged.or(opened.signal)
        } else {
            opened.signal.or(tagged)
        };
        let signal = labels.with_known_colors(opened.coded);
        let orient = Orient::from_matrix(&video.matrix);
        let (width, height) = orient.size(opened.coded.0, opened.coded.1);
        Ok(Self {
            path: path.to_path_buf(),
            stream: opened.stream,
            coded: opened.coded,
            decode_bytes: opened.decode_bytes,
            profile: opened.profile,
            signal,
            source_colors: SourceColors::unless_bt709(labels, opened.coded),
            hdr_metadata: format.hdr_metadata,
            color: Color::new(signal.matrix, signal.full_range, opened.coded.1),
            pts,
            order,
            end,
            orient,
            width,
            height,
            track,
            movie,
            sdr: None,
            idr: Arc::default(),
            decoding: Arc::new(AtomicU8::new(Decoding::from_env().code())),
            ran: Arc::default(),
            #[cfg(test)]
            fail_hardware_at: Arc::new(AtomicUsize::new(usize::MAX)),
        })
    }

    pub fn in_space(&self, space: Output, threads: usize, picture: Picture) -> Picture {
        match self.source_colors {
            Some(colors) => colors.picture_in(space, threads, &picture),
            None => picture.limited(self.color),
        }
    }

    #[must_use]
    pub fn encoded_at(&self, depth: u8) -> Self {
        let mut clip = self.clone();
        if depth == 8 && is_hdr(self.signal.transfer) {
            clip.sdr = Some(Arc::new(Sdr::new(self)));
            clip.signal = BT709;
            clip.color = Sdr::COLOR;
            clip.hdr_metadata = HdrMetadata::default();
        }
        clip
    }

    pub fn video(&self) -> &Track {
        &self.movie.tracks[self.track]
    }

    pub fn first_pts(&self) -> f64 {
        self.order.first().map_or(0.0, |&index| self.pts[index])
    }

    pub fn duration(&self) -> f64 {
        (self.end - self.first_pts()).max(0.0)
    }

    pub fn fps(&self) -> f64 {
        let duration = self.duration();
        if duration > 0.0 {
            self.order.len() as f64 / duration
        } else {
            30.0
        }
    }

    pub fn profile(&self) -> String {
        self.profile.clone()
    }

    pub fn frame_at(&self, time: f64) -> usize {
        let position = self
            .order
            .partition_point(|&index| self.pts[index] <= time + 1e-6);
        self.order[position.saturating_sub(1)]
    }

    pub fn between(&self, start: f64, end: f64) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|&index| self.pts[index] >= start - 1e-6 && self.pts[index] < end - 1e-6)
            .collect()
    }

    pub fn bit_depth(&self) -> u8 {
        PictureFormat::of_track(&self.path, self.video())
            .bit_depth
            .unwrap_or(8)
    }

    pub fn wide(&self) -> bool {
        self.bit_depth() > 8 || self.signal.hdr()
    }

    pub fn sample_seconds(&self, index: usize) -> f64 {
        let track = self.video();
        f64::from(track.samples[index].duration) / f64::from(track.timescale)
    }

    fn is_idr(&self, file: &mut MediaReader, index: usize) -> Result<bool> {
        let sample = self.video().samples[index];
        if !sample.sync {
            return Ok(false);
        }
        if let Ok(cache) = self.idr.lock() {
            if let Some(known) = cache.get(&index) {
                return Ok(*known);
            }
        }
        let found = match &self.stream {
            Stream::H264 { length_size, .. } => Self::h264_idr(file, &sample, *length_size)?,
            Stream::Hevc(config) => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                super::codecs::hevc_kind(&bytes, config.length_size)
                    .is_some_and(super::h265_decoder::NalUnitType::is_irap)
            }
            Stream::Av1
            | Stream::ProRes(_)
            | Stream::Mjpeg
            | Stream::Dv
            | Stream::Uncompressed(..)
            | Stream::Png
            | Stream::UtVideo(..) => true,
            Stream::Vp8 => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                filmcraft_vp8::is_keyframe(&bytes)
            }
            Stream::Mpeg2(_) => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                filmcraft_mpeg2v::scan_access_unit(&bytes).is_intra()
            }
            Stream::Mpeg4(..) => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                super::mpeg4::first_kind(&bytes) == Some(super::mpeg4::Kind::Intra)
            }
            Stream::Vp9 => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                filmcraft_vp9::is_keyframe(&bytes)
            }
            Stream::Ffv1(..) => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                super::codecs::ffv1_keyframe(&bytes)
            }
            Stream::Theora(_) => {
                let mut bytes = Vec::new();
                read_sample(file, &sample, &mut bytes)?;
                super::codecs::theora_keyframe(&bytes)
            }
            Stream::Animation(..) | Stream::Retro(..) => sample.sync,
        };
        if let Ok(mut cache) = self.idr.lock() {
            cache.insert(index, found);
        }
        Ok(found)
    }

    fn h264_idr(file: &mut MediaReader, sample: &Sample, length_size: usize) -> Result<bool> {
        if length_size == ANNEX_B {
            let mut bytes = Vec::new();
            read_sample(file, sample, &mut bytes)?;
            return Ok(parse_annex_b(&bytes)
                .iter()
                .find_map(|nal| match nal.nal_unit_type {
                    NalUnitType::SliceIdr => Some(true),
                    NalUnitType::Slice => Some(false),
                    _ => None,
                })
                .unwrap_or(false));
        }
        let mut position = sample.offset;
        let end = sample.offset + u64::from(sample.size);
        let mut head = [0u8; 5];
        while position + (length_size as u64) < end {
            file.seek(SeekFrom::Start(position))?;
            let wanted = length_size + 1;
            file.read_exact(&mut head[..wanted]).map_err(|_| {
                unsupported("the video is truncated: a frame runs past the end of the file")
            })?;
            let length = head[..length_size]
                .iter()
                .fold(0u64, |total, byte| (total << 8) | u64::from(*byte));
            match head[length_size] & 0x1f {
                5 => return Ok(true),
                1 => return Ok(false),
                _ => {}
            }
            position += length_size as u64 + length;
        }
        Ok(false)
    }

    fn rasl(&self, file: &mut MediaReader, index: usize) -> Result<bool> {
        match &self.stream {
            Stream::Hevc(config) => {
                let mut bytes = Vec::new();
                read_sample(file, &self.video().samples[index], &mut bytes)?;
                Ok(super::codecs::hevc_kind(&bytes, config.length_size)
                    .is_some_and(super::codecs::hevc_rasl))
            }
            Stream::Mpeg2(_) => self.mpeg2_leading(file, index),
            Stream::Mpeg4(..) => self.mpeg4_leading(file, index),
            _ => Ok(false),
        }
    }

    fn mpeg4_leading(&self, file: &mut MediaReader, index: usize) -> Result<bool> {
        use super::mpeg4::{Kind, closed_group, first_kind};
        let samples = &self.video().samples;
        let mut bytes = Vec::new();
        read_sample(file, &samples[index], &mut bytes)?;
        if first_kind(&bytes) != Some(Kind::Bidirectional) {
            return Ok(false);
        }
        for earlier in (0..index).rev() {
            read_sample(file, &samples[earlier], &mut bytes)?;
            match first_kind(&bytes) {
                Some(Kind::Bidirectional) => {}
                Some(Kind::Intra) => return Ok(!closed_group(&bytes)),
                _ => return Ok(false),
            }
        }
        Ok(false)
    }

    fn mpeg2_leading(&self, file: &mut MediaReader, index: usize) -> Result<bool> {
        let samples = &self.video().samples;
        let mut bytes = Vec::new();
        read_sample(file, &samples[index], &mut bytes)?;
        if !filmcraft_mpeg2v::scan_access_unit(&bytes).is_disposable() {
            return Ok(false);
        }
        for earlier in (0..index).rev() {
            read_sample(file, &samples[earlier], &mut bytes)?;
            let unit = filmcraft_mpeg2v::scan_access_unit(&bytes);
            if !unit.is_disposable() {
                return Ok(unit.is_intra()
                    && !unit
                        .gop
                        .is_some_and(|gop| gop.closed_gop || gop.broken_link));
            }
        }
        Ok(false)
    }

    fn entry_point(&self, file: &mut MediaReader, index: usize) -> Result<usize> {
        let mut skip = self.rasl(file, index)?;
        for candidate in (0..=index).rev() {
            if self.is_idr(file, candidate)? {
                if skip && candidate > 0 {
                    skip = false;
                    continue;
                }
                return Ok(candidate);
            }
        }
        Ok(0)
    }

    fn job(&self, file: &mut MediaReader, emit: Vec<usize>) -> Result<Option<Job>> {
        let Some(&high) = emit.iter().max() else {
            return Ok(None);
        };
        let mut first = high;
        for &index in &emit {
            first = first.min(self.entry_point(file, index)?);
        }
        Ok(Some(Job {
            first,
            last: high,
            emit,
            lead: 0,
        }))
    }

    fn reader(&self) -> Result<MediaReader> {
        MediaReader::for_track(&self.path, self.video())
            .with_context(|| format!("failed to open {}", self.path.display()))
    }

    pub fn keyframe_at(&self, index: usize) -> Result<usize> {
        let mut file = self.reader()?;
        self.entry_point(&mut file, index)
    }

    pub fn sparse_jobs(&self, wanted: &[usize]) -> Result<Vec<Job>> {
        let mut file = self.reader()?;
        let mut by_decode: Vec<usize> = wanted.to_vec();
        by_decode.sort_unstable();
        by_decode.dedup();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut reach = None;
        for index in by_decode {
            let entry = self.entry_point(&mut file, index)?;
            match (groups.last_mut(), reach) {
                (Some(group), Some(last)) if entry <= last => group.push(index),
                _ => groups.push(vec![index]),
            }
            reach = Some(index);
        }
        let mut jobs = Vec::new();
        for mut group in groups {
            group.sort_by(|a, b| self.pts[*a].total_cmp(&self.pts[*b]));
            jobs.extend(self.job(&mut file, group)?);
        }
        Ok(jobs)
    }

    pub fn range_jobs(&self, frames: &[usize], parts: usize, anywhere: bool) -> Result<Vec<Job>> {
        self.range_jobs_with_lead(frames, parts, anywhere, 0)
    }

    pub fn range_jobs_with_lead(
        &self,
        frames: &[usize],
        parts: usize,
        anywhere: bool,
        lead: usize,
    ) -> Result<Vec<Job>> {
        let mut file = self.reader()?;
        let count = frames.len();
        let parts = parts.clamp(1, count.max(1));
        let mut cuts = vec![0usize];
        let window = count / parts / 2;
        for part in 1..parts {
            let target = part * count / parts;
            let mut chosen = None;
            for distance in 0..=window {
                for position in [target.checked_sub(distance), Some(target + distance)]
                    .into_iter()
                    .flatten()
                {
                    if position > 0
                        && position < count
                        && chosen.is_none()
                        && self.is_idr(&mut file, frames[position])?
                    {
                        chosen = Some(position);
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }
            if chosen.is_none() && anywhere {
                chosen = Some(target);
            }
            if let Some(position) = chosen {
                if cuts.last().is_some_and(|last| position > *last) {
                    cuts.push(position);
                }
            }
        }
        self.jobs_at(&mut file, frames, cuts, lead)
    }

    fn jobs_at(
        &self,
        file: &mut MediaReader,
        frames: &[usize],
        mut cuts: Vec<usize>,
        lead: usize,
    ) -> Result<Vec<Job>> {
        cuts.push(frames.len());
        let mut jobs = Vec::new();
        for pair in cuts.windows(2) {
            let start = pair[0].saturating_sub(lead);
            if let Some(mut job) = self.job(file, frames[start..pair[1]].to_vec())? {
                job.lead = pair[0] - start;
                jobs.push(job);
            }
        }
        Ok(jobs)
    }

    pub fn segment_starts(&self, keyint: usize) -> Result<Vec<usize>> {
        let count = self.order.len();
        let keyint = keyint.max(1);
        let mut file = self.reader()?;
        let mut starts = vec![0usize];
        let mut last = 0usize;
        while last + keyint + keyint / 2 < count {
            let target = last + keyint;
            let mut chosen = None;
            for distance in 0..=keyint / 2 {
                for position in [target.checked_sub(distance), Some(target + distance)]
                    .into_iter()
                    .flatten()
                {
                    if chosen.is_none()
                        && position > last
                        && position < count
                        && self.is_idr(&mut file, self.order[position])?
                    {
                        chosen = Some(position);
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }
            last = chosen.unwrap_or(target);
            starts.push(last);
        }
        Ok(starts)
    }

    pub fn workers(&self, jobs: usize, output: (usize, usize)) -> usize {
        let per_worker = self.decode_bytes + yuv_bytes(output) * ENCODE_FRAMES;
        let (available, total) = memory();
        let by_memory = (memory_budget(available, total) / per_worker.max(1)).max(1);
        workers_cap().min(by_memory).min(jobs).max(1)
    }

    pub fn segments(&self, lead: usize, output: (usize, usize)) -> Result<(Vec<Job>, usize)> {
        let keyint = (self.fps() * GOP_SECONDS).round().max(1.0) as usize;
        let mut starts = self.segment_starts(keyint)?;
        if starts.len() > SEGMENTS_MAX {
            starts = (0..SEGMENTS_MAX)
                .map(|index| starts[index * starts.len() / SEGMENTS_MAX])
                .collect();
        }
        let mut file = self.reader()?;
        let jobs = self.jobs_at(&mut file, &self.order, starts, lead)?;
        let workers = self.workers(jobs.len(), output);
        Ok((jobs, workers))
    }

    fn damaged(&self, error: &str, index: Option<usize>) -> anyhow::Error {
        let at = index
            .and_then(|index| self.pts.get(index))
            .map(|time| format!(" at {:.2} s", time.max(0.0)))
            .unwrap_or_default();
        unsupported(format!(
            "the {} video could not be decoded{at}: {error}; the file is damaged or uses a feature Kimoyo does not support",
            stream_name(&self.stream)
        ))
    }

    #[cfg(test)]
    pub(super) fn set_decoding(&self, decoding: Decoding) {
        self.decoding.store(decoding.code(), Ordering::SeqCst);
    }

    pub fn decoding(&self) -> Decoding {
        Decoding::from_code(self.decoding.load(Ordering::SeqCst))
    }

    pub fn decoder(&self) -> &'static str {
        let ran = self.ran.load(Ordering::SeqCst);
        match (ran & RAN_HARDWARE != 0, ran & RAN_SOFTWARE != 0) {
            (true, true) => "videotoolbox and software",
            (true, false) => "videotoolbox",
            (false, true) => "software",
            (false, false) => "none",
        }
    }

    #[cfg(test)]
    pub(super) fn fell_back(&self) -> bool {
        self.ran.load(Ordering::SeqCst) & FELL_BACK != 0
    }

    fn hardware_engine(&self, depth: Depth) -> Option<Engine> {
        let decoding = self.decoding();
        if decoding == Decoding::Software || !accelerable(&self.stream) {
            return None;
        }
        accelerated(&self.stream, depth, decoding == Decoding::Hardware)
    }

    fn resume_point<P>(
        &self,
        file: &mut MediaReader,
        job: &Job,
        queue: &Reorder<P>,
    ) -> Result<usize> {
        let mut first = job.last;
        for &index in queue.remaining() {
            first = first.min(self.entry_point(file, index)?);
        }
        Ok(first.max(job.first))
    }

    fn decode_job<P: Delivered>(
        &self,
        job: &Job,
        tx: &SyncSender<Result<(usize, P)>>,
    ) -> Result<()> {
        let mut file = self.reader()?;
        let mut engine = match self.hardware_engine(P::DEPTH) {
            Some(engine) => engine,
            None => engine(&self.stream, P::DEPTH)?,
        };
        let mut queue = Reorder::new(&job.emit);
        let mut first = job.first;
        loop {
            if !on_hardware(&engine) {
                self.ran.fetch_or(RAN_SOFTWARE, Ordering::SeqCst);
            }
            let Some((error, index)) =
                self.decode_span(&mut file, &mut engine, (first, job.last), &mut queue, tx)?
            else {
                return Ok(());
            };
            if !on_hardware(&engine) {
                return Err(self.damaged(&error, index));
            }
            self.ran.fetch_or(FELL_BACK, Ordering::SeqCst);
            engine = self::engine(&self.stream, P::DEPTH)?;
            first = self.resume_point(&mut file, job, &queue)?;
        }
    }

    fn decode_span<P: Delivered>(
        &self,
        file: &mut MediaReader,
        engine: &mut Engine,
        (first, last): (usize, usize),
        queue: &mut Reorder<P>,
        tx: &SyncSender<Result<(usize, P)>>,
    ) -> Result<Option<(String, Option<usize>)>> {
        let samples = &self.video().samples;
        let mut bytes = Vec::new();
        let last = last.min(samples.len().saturating_sub(1));
        for (index, sample) in samples.iter().enumerate().take(last + 1).skip(first) {
            #[cfg(test)]
            if on_hardware(engine) && index == self.fail_hardware_at.load(Ordering::SeqCst) {
                return Ok(Some(("injected failure".to_owned(), Some(index))));
            }
            read_sample(file, sample, &mut bytes)?;
            let (pictures, error) = feed(engine, &bytes, index);
            self.note_hardware_pictures(engine, &pictures);
            if !self.deliver(pictures, queue, tx)? {
                return Ok(None);
            }
            if let Some(error) = error {
                return Ok(Some((error, Some(index))));
            }
            if queue.done() {
                return Ok(None);
            }
        }
        let rest = match finish(engine) {
            Ok(rest) => rest,
            Err(error) if on_hardware(engine) => return Ok(Some((error.to_string(), None))),
            Err(error) => return Err(error),
        };
        self.note_hardware_pictures(engine, &rest);
        if self.deliver(rest, queue, tx)? {
            for (index, picture) in queue.drain() {
                if tx.send(Ok((index, picture))).is_err() {
                    break;
                }
            }
        }
        Ok(None)
    }

    fn note_hardware_pictures(&self, engine: &Engine, pictures: &Images) {
        if on_hardware(engine) && !pictures.is_empty() {
            self.ran.fetch_or(RAN_HARDWARE, Ordering::SeqCst);
        }
    }

    fn deliver<P: Delivered>(
        &self,
        ready: Images,
        queue: &mut Reorder<P>,
        tx: &SyncSender<Result<(usize, P)>>,
    ) -> Result<bool> {
        for (image, index) in ready {
            let picture = P::fit(image, self.coded)?;
            for (index, picture) in queue.push(index, picture) {
                let picture = picture.turn(self.orient);
                let picture = match &self.sdr {
                    Some(sdr) => picture.tone_mapped(sdr),
                    None => picture,
                };
                if tx.send(Ok((index, picture))).is_err() {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    pub fn run<R: Send>(
        &self,
        jobs: &[Job],
        workers: usize,
        work: &(dyn Fn(usize, &mut Frames<'_>) -> Result<R> + Sync),
    ) -> Result<Vec<R>> {
        self.run_with(jobs, workers, work, &available_memory)
    }

    pub fn run_full_depth<R: Send>(
        &self,
        jobs: &[Job],
        workers: usize,
        work: &(dyn Fn(usize, &mut Frames<'_, Image>) -> Result<R> + Sync),
    ) -> Result<Vec<R>> {
        self.run_with(jobs, workers, work, &available_memory)
    }

    pub(super) fn run_with<R: Send, P: Delivered>(
        &self,
        jobs: &[Job],
        workers: usize,
        work: &(dyn Fn(usize, &mut Frames<'_, P>) -> Result<R> + Sync),
        memory: &(dyn Fn() -> Option<u64> + Sync),
    ) -> Result<Vec<R>> {
        let next = AtomicUsize::new(0);
        let total: usize = jobs.iter().map(|job| job.emit.len()).sum();
        let tracker = crate::progress::Tracker::new(total as u64, "frames");
        let tracker = &tracker;
        let results: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());
        let failure: Mutex<Option<anyhow::Error>> = Mutex::new(None);
        let failed = || failure.lock().map_or(true, |slot| slot.is_some());
        let spawned = workers.clamp(1, jobs.len().max(1));
        let active = AtomicUsize::new(spawned);
        let pressed = || memory().is_some_and(|bytes| bytes < LOW_MEMORY);
        std::thread::scope(|scope| {
            for _ in 0..spawned {
                scope.spawn(|| {
                    while !failed() {
                        if active.load(Ordering::SeqCst) > 1 && pressed() && retire(&active) {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(index) else {
                            break;
                        };
                        let outcome = std::thread::scope(|inner| {
                            let (tx, rx) = sync_channel(2);
                            let decoder = inner.spawn(move || {
                                if let Err(error) = self.decode_job(job, &tx) {
                                    drop(tx.send(Err(error)));
                                }
                            });
                            let mut frames = Frames { rx, tracker };
                            let result = work(index, &mut frames);
                            drop(frames);
                            match decoder.join() {
                                Ok(()) => result,
                                Err(_) => Err(anyhow!("the video decoder stopped unexpectedly")),
                            }
                        });
                        match outcome {
                            Ok(value) => {
                                if let Ok(mut list) = results.lock() {
                                    list.push((index, value));
                                }
                            }
                            Err(error) => {
                                if let Ok(mut slot) = failure.lock() {
                                    slot.get_or_insert(error);
                                }
                            }
                        }
                    }
                });
            }
        });
        if let Some(error) = failure.into_inner().ok().flatten() {
            return Err(error);
        }
        let mut list = results
            .into_inner()
            .map_err(|_| anyhow!("a video worker failed"))?;
        list.sort_by_key(|(index, _)| *index);
        Ok(list.into_iter().map(|(_, value)| value).collect())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Pacing {
    pub keyframes: Option<u32>,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub reorder: bool,
    pub lowest_qp: Option<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub width: usize,
    pub height: usize,
    pub qp: u8,
    pub bitrate: u32,
    pub frames: Option<usize>,
    pub pacing: Pacing,
    pub preset: Preset,
    pub fps: f64,
    pub hardware: bool,
    pub codec: Codec,
    pub depth: u8,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub signal: Signal,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub hdr_metadata: HdrMetadata,
}

impl Settings {
    pub fn keyframe_interval(&self) -> u32 {
        self.pacing
            .keyframes
            .unwrap_or_else(|| (self.fps * GOP_SECONDS).round().clamp(1.0, 600.0) as u32)
    }
}

pub struct Segment {
    pub part: PathBuf,
    pub samples: Vec<(u32, bool, usize)>,
    pub codec: Codec,
    pub vps: Vec<u8>,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
}

pub fn annexb_nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        if data[index] == 0 && data[index + 1] == 0 && data[index + 2] == 1 {
            starts.push(index + 3);
            index += 3;
        } else {
            index += 1;
        }
    }
    let mut nals = Vec::new();
    for (position, &start) in starts.iter().enumerate() {
        let mut end = starts.get(position + 1).map_or(data.len(), |next| next - 3);
        while end > start && data[end - 1] == 0 {
            end -= 1;
        }
        if end > start {
            nals.push(&data[start..end]);
        }
    }
    nals
}

pub struct Parts {
    paths: Vec<PathBuf>,
}

impl Parts {
    pub fn new(target: &Path, count: usize) -> Self {
        let folder = target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let name = target.file_name().map_or_else(
            || "video".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let paths = (0..count)
            .map(|index| folder.join(format!(".{name}.{}-{index}.part", std::process::id())))
            .collect();
        Self { paths }
    }

    pub fn path(&self, index: usize) -> Result<&Path> {
        self.paths
            .get(index)
            .map(PathBuf::as_path)
            .ok_or_else(|| anyhow!("internal error: no temporary file for segment {index}"))
    }
}

impl Drop for Parts {
    fn drop(&mut self) {
        for path in &self.paths {
            drop(fs::remove_file(path));
        }
    }
}

pub fn encode_segment(
    frames: &mut Frames<'_>,
    settings: &Settings,
    part: &Path,
    shape: &(dyn Fn(Picture) -> Result<Picture> + Sync),
) -> Result<Segment> {
    encode_pictures(&mut || frames.next(), settings, part, shape)
}

pub(super) const GOP_SECONDS: f64 = 10.0;
pub(super) const INTRA_PENALTY: f64 = 400.0;

pub fn encoded_size(width: usize, height: usize) -> (usize, usize) {
    ((width & !1).max(2), (height & !1).max(2))
}

pub fn encode_wide(
    next: &mut dyn FnMut() -> Result<Option<(usize, WidePicture)>>,
    settings: &Settings,
    part: &Path,
) -> Result<Segment> {
    #[cfg(target_os = "macos")]
    {
        super::videotoolbox::encode_wide(next, settings, part)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (next, part);
        settings.codec.require(settings.width, settings.height)?;
        Err(invalid(format!(
            "{}-bit video is encoded only through Apple's VideoToolbox on macOS",
            settings.depth
        )))
    }
}

const REORDERED_FRAMES: u32 = 2;

pub fn encode_pictures(
    next: &mut dyn FnMut() -> Result<Option<(usize, Picture)>>,
    settings: &Settings,
    part: &Path,
    shape: &(dyn Fn(Picture) -> Result<Picture> + Sync),
) -> Result<Segment> {
    encode_reordered(next, settings, part, shape, REORDERED_FRAMES)
}

pub fn encode_in_display_order(
    next: &mut dyn FnMut() -> Result<Option<(usize, Picture)>>,
    settings: &Settings,
    part: &Path,
    shape: &(dyn Fn(Picture) -> Result<Picture> + Sync),
) -> Result<Segment> {
    encode_reordered(next, settings, part, shape, 0)
}

fn encode_reordered(
    next: &mut dyn FnMut() -> Result<Option<(usize, Picture)>>,
    settings: &Settings,
    part: &Path,
    shape: &(dyn Fn(Picture) -> Result<Picture> + Sync),
    bframes: u32,
) -> Result<Segment> {
    #[cfg(target_os = "macos")]
    if settings.hardware || settings.codec != Codec::H264 {
        return super::videotoolbox::encode_pictures(next, settings, part, shape);
    }
    #[cfg(not(target_os = "macos"))]
    settings.codec.require(settings.width, settings.height)?;
    let (width, height) = encoded_size(settings.width, settings.height);
    let mut config = EncoderConfig::new(width, height);
    config.preset = settings.preset;
    config.qp = settings.qp;
    config.bitrate = settings.bitrate;
    config.frames = settings.frames;
    config.lowest_qp = settings.pacing.lowest_qp.unwrap_or(config.lowest_qp);
    config.crf = (settings.bitrate == 0).then_some(f64::from(settings.qp));
    config.framerate = settings.fps as f32;
    config.gop_size = settings.keyframe_interval();
    config.min_keyint = config.min_keyint.min(config.gop_size);
    config.bframes = bframes;
    config.mbtree = false;
    config.tune_rd_skip = true;
    config.tune_rd_skip_min_free = Some(0);
    config.tune_intra_penalty = INTRA_PENALTY;
    let mut encoder = Encoder::new(config)
        .map_err(|error| anyhow!("the H.264 encoder rejected the settings: {error}"))?;
    if let Some(parent) = part
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let mut out = BufWriter::with_capacity(
        1 << 20,
        File::create(part).with_context(|| format!("failed to create {}", part.display()))?,
    );
    let mut segment = Segment {
        part: part.to_path_buf(),
        samples: Vec::new(),
        codec: Codec::H264,
        vps: Vec::new(),
        sps: Vec::new(),
        pps: Vec::new(),
    };
    let mut inputs: Vec<usize> = Vec::new();
    let mut written = 0usize;
    while let Some((index, picture)) = next()? {
        let picture = shape(picture)?.scaled(width, height)?;
        let planes = YuvPlanes::new(
            width,
            height,
            &picture.y,
            &picture.u,
            &picture.v,
            width,
            width / 2,
        )
        .ok_or_else(|| anyhow!("internal error: a frame does not match the encoder size"))?;
        inputs.push(index);
        let unit = encoder
            .encode_planes(&planes)
            .map_err(|error| anyhow!("the H.264 encoder failed: {error}"))?;
        let order = encoder.take_output_order();
        written += write_pictures(&unit, &order, &inputs, &mut segment, &mut out)?;
    }
    let tail = encoder
        .try_flush()
        .map_err(|error| anyhow!("the H.264 encoder failed: {error}"))?;
    let order = encoder.take_output_order();
    written += write_pictures(&tail, &order, &inputs, &mut segment, &mut out)?;
    if written != inputs.len() {
        return Err(anyhow!(
            "internal error: the H.264 encoder returned {written} picture(s) for {} frame(s)",
            inputs.len()
        ));
    }
    out.flush()?;
    Ok(segment)
}

fn write_pictures(
    unit: &[u8],
    order: &[u64],
    inputs: &[usize],
    segment: &mut Segment,
    out: &mut impl std::io::Write,
) -> Result<usize> {
    let mut order = order.iter();
    let mut written = 0usize;
    for nal in annexb_nals(unit) {
        match nal.first().map(|head| head & 0x1f) {
            Some(7) if segment.sps.is_empty() => segment.sps = nal.to_vec(),
            Some(8) if segment.pps.is_empty() => segment.pps = nal.to_vec(),
            Some(kind @ (1 | 5)) => {
                let index = order
                    .next()
                    .and_then(|&display| inputs.get(display as usize))
                    .copied()
                    .ok_or_else(|| {
                        anyhow!("internal error: the H.264 encoder returned an extra picture")
                    })?;
                written += 1;
                out.write_all(&(nal.len() as u32).to_be_bytes())?;
                out.write_all(nal)?;
                segment
                    .samples
                    .push((4 + nal.len() as u32, kind == 5, index));
            }
            _ => {}
        }
    }
    Ok(written)
}

pub fn avcc_record(sps: &[u8], pps: &[u8]) -> Result<Vec<u8>> {
    if sps.len() < 4 || pps.is_empty() {
        return Err(anyhow!(
            "internal error: the encoder wrote no parameter sets"
        ));
    }
    let mut out = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    out.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    out.extend_from_slice(sps);
    out.push(1);
    out.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    out.extend_from_slice(pps);
    if matches!(sps[1], 100 | 110 | 122 | 144) {
        out.extend_from_slice(&[0xfd, 0xf8, 0xf8, 0]);
    }
    Ok(out)
}

pub fn tagged_record(sps: &[u8], pps: &[u8], signal: Signal) -> Result<Vec<u8>> {
    let record = avcc_record(sps, pps)?;
    let tags = PictureFormat::with_codes(
        signal.primaries,
        signal.transfer,
        signal.matrix,
        Some(signal.full_range),
    );
    Ok(super::avc_colour::tagged_avcc(&record, &tags).unwrap_or(record))
}

fn leaf(kind: [u8; 4], payload: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    Node::leaf(kind, payload).encode(&mut out);
    out
}

pub fn video_trak(
    id: u32,
    timescale: u32,
    width: usize,
    height: usize,
    (codec, config): (Codec, Vec<u8>),
    (colr, hdr): (Option<Vec<u8>>, HdrMetadata),
    mov: bool,
) -> Node {
    let identity = mp4::matrix_bytes(&[0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000]);
    let now = (mp4::now_1904() as u32).to_be_bytes();
    let mut tkhd = vec![0, 0, 0, 3];
    tkhd.extend_from_slice(&now);
    tkhd.extend_from_slice(&now);
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 24]);
    tkhd.extend_from_slice(&identity);
    tkhd.extend_from_slice(&((width as u32) << 16).to_be_bytes());
    tkhd.extend_from_slice(&((height as u32) << 16).to_be_bytes());
    let mut mdhd = vec![0, 0, 0, 0];
    mdhd.extend_from_slice(&now);
    mdhd.extend_from_slice(&now);
    mdhd.extend_from_slice(&timescale.to_be_bytes());
    mdhd.extend_from_slice(&[0, 0, 0, 0, 0x55, 0xc4, 0, 0]);
    let mut hdlr = vec![0, 0, 0, 0];
    hdlr.extend_from_slice(if mov { b"mhlr" } else { &[0; 4] });
    hdlr.extend_from_slice(b"vide");
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"VideoHandler\0");
    let mut entry = vec![0, 0, 0, 0, 0, 0, 0, 1];
    entry.extend_from_slice(&[0; 16]);
    entry.extend_from_slice(&(width as u16).to_be_bytes());
    entry.extend_from_slice(&(height as u16).to_be_bytes());
    entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    entry.extend_from_slice(&[0; 4]);
    entry.extend_from_slice(&1u16.to_be_bytes());
    let mut name = [0u8; 32];
    let label = codec.label().as_bytes();
    name[0] = label.len() as u8;
    name[1..=label.len()].copy_from_slice(label);
    entry.extend_from_slice(&name);
    entry.extend_from_slice(&[0, 0x18, 0xff, 0xff]);
    match codec {
        Codec::H264 => entry.extend_from_slice(&leaf(*b"avcC", config)),
        Codec::Hevc => entry.extend_from_slice(&leaf(*b"hvcC", config)),
        Codec::ProRes(_) => entry.extend_from_slice(&leaf(*b"fiel", vec![1, 0])),
    }
    if let Some(colr) = colr {
        entry.extend_from_slice(&leaf(*b"colr", colr));
    }
    for (kind, payload) in hdr.mp4_boxes() {
        entry.extend_from_slice(&leaf(kind, payload));
    }
    entry.extend_from_slice(&leaf(
        *b"pasp",
        [1u32.to_be_bytes(), 1u32.to_be_bytes()].concat(),
    ));
    let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
    stsd.extend_from_slice(&leaf(codec.fourcc(), entry));
    let dref = leaf(
        *b"dref",
        vec![
            0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, b'u', b'r', b'l', b' ', 0, 0, 0, 1,
        ],
    );
    Node::parent(
        *b"trak",
        vec![
            Node::leaf(*b"tkhd", tkhd),
            Node::parent(
                *b"mdia",
                vec![
                    Node::leaf(*b"mdhd", mdhd),
                    Node::leaf(*b"hdlr", hdlr),
                    Node::parent(
                        *b"minf",
                        vec![
                            Node::leaf(*b"vmhd", vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]),
                            Node::leaf(*b"dinf", dref),
                            Node::parent(*b"stbl", vec![Node::leaf(*b"stsd", stsd)]),
                        ],
                    ),
                ],
            ),
        ],
    )
}

pub const BT709: Signal = Signal {
    primaries: 1,
    transfer: 1,
    matrix: 1,
    full_range: false,
};

pub fn bt709_colr() -> Option<Vec<u8>> {
    colr_box(BT709, false)
}

pub fn colr_box(info: Signal, mov: bool) -> Option<Vec<u8>> {
    if info.matrix == 2 && info.primaries == 2 && info.transfer == 2 {
        return None;
    }
    let pick = |value: u8, fallback: u16| {
        if value == 2 {
            fallback
        } else {
            u16::from(value)
        }
    };
    let nclx = !mov || info.full_range || info.hdr();
    let mut out = if nclx {
        b"nclx".to_vec()
    } else {
        b"nclc".to_vec()
    };
    out.extend_from_slice(&pick(info.primaries, 1).to_be_bytes());
    out.extend_from_slice(&pick(info.transfer, 1).to_be_bytes());
    out.extend_from_slice(&pick(info.matrix, 1).to_be_bytes());
    if nclx {
        out.push(u8::from(info.full_range) << 7);
    }
    Some(out)
}

pub fn mp4_audio(track: &Track) -> bool {
    matches!(
        &track.codec,
        b"mp4a" | b"alac" | b"ac-3" | b"ec-3" | b"Opus" | b"fLaC" | b".mp3"
    )
}

pub fn audio_tracks(clip: &Clip, mov: bool) -> Result<Vec<OutTrack>> {
    let mut tracks = Vec::new();
    for track in clip
        .movie
        .tracks
        .iter()
        .filter(|track| track.is_audio() && !track.samples.is_empty())
    {
        let mut out = OutTrack::from_track(track);
        if !mov {
            if !mp4_audio(track) {
                return Err(invalid(format!(
                    "the audio is {}, which an MP4 file cannot hold; write a .mov file or set `audio` to drop",
                    mp4::codec_name(track.codec)
                )));
            }
            if let Some(entry) = mp4::sound_entry(track).filter(|entry| entry.version != 0) {
                if &track.codec != b"mp4a" || entry.decoder_config().is_none() {
                    return Err(invalid(
                        "this QuickTime audio track cannot be copied into MP4; write a .mov file or set `audio` to drop",
                    ));
                }
                if let Some(node) = out.node.find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"]) {
                    node.payload = entry.iso_stsd(track.codec);
                }
            }
        }
        tracks.push(out);
    }
    Ok(tracks)
}

pub struct Written {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub duration: f64,
    pub bytes: u64,
}

pub fn write_movie(
    clip: &Clip,
    segments: &[Segment],
    size: (usize, usize),
    audio: Vec<OutTrack>,
    target: &Path,
    mov: bool,
) -> Result<Written> {
    write_timed(
        clip,
        segments,
        size,
        audio,
        target,
        mov,
        &Timing {
            timescale: None,
            at: &|index| (clip.pts[index], clip.sample_seconds(index)),
        },
    )
}

pub struct Timing<'a> {
    pub timescale: Option<u32>,
    pub at: &'a (dyn Fn(usize) -> (f64, f64) + Sync),
}

fn out_track_id(track: &OutTrack) -> Option<u32> {
    let tkhd = track.node.child(*b"tkhd")?;
    let at = if tkhd.payload.first() == Some(&1) {
        20
    } else {
        12
    };
    let bytes = tkhd.payload.get(at..at + 4)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn spool_scattered(
    clip: &Clip,
    tracks: &mut [OutTrack],
    first_source: usize,
    target: &Path,
) -> Result<Vec<super::soundtrack::Temp>> {
    let mut spools = Vec::new();
    for out in tracks.iter_mut() {
        let Some(id) = out_track_id(out) else {
            continue;
        };
        let Some(source) = clip
            .movie
            .tracks
            .iter()
            .find(|track| track.id == id && track.is_audio() && track.scattered.is_some())
        else {
            continue;
        };
        let spool = super::soundtrack::Temp::near(target);
        let mut reader = MediaReader::for_track(&clip.path, source)?;
        let mut writer = BufWriter::new(
            File::create(&spool.0)
                .with_context(|| format!("failed to create {}", spool.0.display()))?,
        );
        let index = first_source + spools.len();
        let mut bytes = Vec::new();
        let mut at = 0u64;
        for sample in &mut out.samples {
            read_sample(&mut reader, sample, &mut bytes)?;
            writer.write_all(&bytes)?;
            sample.offset = mp4::from_source(index, at);
            at += u64::from(sample.size);
        }
        writer.flush()?;
        spools.push(spool);
    }
    Ok(spools)
}

pub fn write_timed(
    clip: &Clip,
    segments: &[Segment],
    size: (usize, usize),
    audio: Vec<OutTrack>,
    target: &Path,
    mov: bool,
    timing: &Timing<'_>,
) -> Result<Written> {
    let timescale_override = timing.timescale;
    let timing = timing.at;
    let size = encoded_size(size.0, size.1);
    let first = segments
        .iter()
        .find(|segment| !segment.samples.is_empty())
        .ok_or_else(|| invalid("no frames were encoded"))?;
    if segments.iter().any(|segment| {
        !segment.samples.is_empty()
            && (segment.codec != first.codec
                || segment.vps != first.vps
                || segment.sps != first.sps
                || segment.pps != first.pps)
    }) {
        return Err(anyhow!(
            "internal error: encoded segments disagree on their parameters"
        ));
    }
    let config = match first.codec {
        Codec::H264 => avcc_record(&first.sps, &first.pps)?,
        Codec::Hevc => {
            super::codecs::hvcc_record(&first.vps, &first.sps, &first.pps).ok_or_else(|| {
                anyhow!("internal error: the HEVC encoder wrote no usable parameter sets")
            })?
        }
        Codec::ProRes(_) => Vec::new(),
    };
    let source = clip.video();
    let timescale =
        timescale_override.unwrap_or(if (600..=1_000_000).contains(&source.timescale) {
            source.timescale
        } else {
            90_000
        });
    let mut entries: Vec<(f64, u32, bool, u64)> = Vec::new();
    for (part, segment) in segments.iter().enumerate() {
        let mut offset = 0u64;
        for &(bytes, sync, index) in &segment.samples {
            entries.push((
                timing(index).0,
                bytes,
                sync,
                mp4::from_source(part + 1, offset),
            ));
            offset += u64::from(bytes);
        }
    }
    let base = entries
        .iter()
        .map(|entry| entry.0)
        .fold(f64::INFINITY, f64::min)
        .max(0.0);
    let base = if base.is_finite() { base } else { 0.0 };
    let ticks = |time: f64| ((time - base).max(0.0) * f64::from(timescale)).round() as u64;
    let last_index = segments
        .iter()
        .flat_map(|segment| segment.samples.iter())
        .map(|sample| sample.2)
        .max_by(|a, b| timing(*a).0.total_cmp(&timing(*b).0))
        .unwrap_or(0);
    let tail = ((timing(last_index).1 * f64::from(timescale)).round() as u64).max(1);
    let presented: Vec<u64> = entries.iter().map(|entry| ticks(entry.0)).collect();
    let mut decoded = presented.clone();
    decoded.sort_unstable();
    let shift = presented
        .iter()
        .zip(&decoded)
        .map(|(&shown, &decode)| decode.saturating_sub(shown))
        .max()
        .unwrap_or(0);
    let mut samples = Vec::with_capacity(entries.len());
    for (position, entry) in entries.iter().enumerate() {
        let decode = decoded[position];
        let duration = decoded
            .get(position + 1)
            .map_or(tail, |next| next.saturating_sub(decode))
            .max(1);
        let cts = presented[position] + shift - decode;
        samples.push(Sample {
            offset: entry.3,
            size: entry.1,
            duration: duration.min(u64::from(u32::MAX)) as u32,
            cts: cts.min(i32::MAX as u64) as i32,
            sync: entry.2,
        });
    }
    let media: u64 = samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum();
    let movie_scale = clip.movie.timescale.max(1);
    let mut edits = Vec::new();
    let lead = (base * f64::from(movie_scale)).round() as u64;
    if lead > 0 {
        edits.push((lead, -1));
    }
    edits.push((mp4::scale(media, timescale, movie_scale), shift as i64));
    let id = clip.video().id.max(1);
    let mut tracks = vec![OutTrack {
        node: video_trak(
            id,
            timescale,
            size.0,
            size.1,
            (first.codec, config),
            (
                colr_box(clip.signal.limited(), mov).or_else(|| {
                    first
                        .codec
                        .is_prores()
                        .then(|| colr_box(BT709, mov))
                        .flatten()
                }),
                clip.hdr_metadata,
            ),
            mov,
        ),
        samples,
        timescale,
        pcm_frame: None,
        edits,
        ctts_signed: false,
    }];
    let next_id = clip
        .movie
        .tracks
        .iter()
        .map(|track| track.id)
        .chain([id])
        .max()
        .unwrap_or(1)
        + 1;
    tracks.extend(audio);
    let mut kept = Vec::new();
    if let Some(mut mvhd) = clip.movie.moov.child(*b"mvhd").cloned() {
        let length = mvhd.payload.len();
        if length >= 4 {
            mvhd.payload[length - 4..].copy_from_slice(&next_id.to_be_bytes());
        }
        kept.push(mvhd);
    } else {
        return Err(invalid("the MP4 index has no mvhd box"));
    }
    kept.extend(clip.movie.moov.child(*b"udta").cloned());
    let ftyp = if mov {
        mp4::ftyp_box(*b"qt  ", &[b"qt  "])
    } else if first.codec == Codec::H264 {
        mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"])
    } else {
        mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"mp41"])
    };
    let layout = Layout {
        ftyp,
        moov: Node::parent(*b"moov", kept),
        timescale: movie_scale,
        duration: None,
    };
    let spools = spool_scattered(clip, &mut tracks, 1 + segments.len(), target)?;
    let mut sources: Vec<&Path> = vec![clip.path.as_path()];
    sources.extend(segments.iter().map(|segment| segment.part.as_path()));
    sources.extend(spools.iter().map(|spool| spool.0.as_path()));
    let bytes = mp4::write(&sources, target, &layout, &tracks, &[])?;
    Ok(Written {
        width: size.0,
        height: size.1,
        frames: tracks[0].samples.len(),
        duration: media as f64 / f64::from(timescale),
        bytes,
    })
}

pub fn hardware(speed: &str, width: usize, height: usize) -> bool {
    #[cfg(target_os = "macos")]
    {
        speed == "hardware" && super::videotoolbox::available(width, height)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (speed, width, height);
        false
    }
}

pub fn preset(name: &str) -> Preset {
    match name {
        "fast" => Preset::Fast,
        "quality" => Preset::Quality,
        _ => Preset::Balanced,
    }
}
