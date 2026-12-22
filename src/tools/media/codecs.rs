use std::collections::VecDeque;

use super::h265_decoder::{NalUnit, NalUnitType, PixelData, parse_annex_b, parse_hvcc, parse_nal};
use anyhow::{Result, anyhow, bail};

use super::h264::Picture;
use super::wide_picture::{Depth, Image, Images, Subsampling, WidePicture};

pub enum Samples<'a> {
    Bytes(&'a [u8]),
    Wide(&'a [u16]),
    LittleEndian(&'a [u8]),
}

pub struct Plane<'a> {
    pub samples: Samples<'a>,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
}

impl Plane<'_> {
    fn at(&self, x: usize, y: usize) -> u32 {
        let index = y * self.stride + x;
        match &self.samples {
            Samples::Bytes(data) => data.get(index).map_or(0, |value| u32::from(*value)),
            Samples::Wide(data) => data.get(index).map_or(0, |value| u32::from(*value)),
            Samples::LittleEndian(data) => data
                .get(index * 2..index * 2 + 2)
                .map_or(0, |pair| u32::from(u16::from_le_bytes([pair[0], pair[1]]))),
        }
    }
}

fn narrow(value: u32, depth: u32) -> u8 {
    if depth <= 8 {
        return value.min(255) as u8;
    }
    let shift = depth - 8;
    ((value + (1 << (shift - 1))) >> shift).min(255) as u8
}

fn chroma_plane(plane: Option<&Plane<'_>>, target: (usize, usize), depth: u32) -> Vec<u8> {
    let Some(plane) = plane else {
        return vec![128; target.0 * target.1];
    };
    let mut out = Vec::with_capacity(target.0 * target.1);
    let (width, height) = (plane.width.max(1), plane.height.max(1));
    for cy in 0..target.1 {
        let y0 = (cy * height / target.1).min(height - 1);
        let y1 = ((cy + 1) * height / target.1).clamp(y0 + 1, height);
        for cx in 0..target.0 {
            let x0 = (cx * width / target.0).min(width - 1);
            let x1 = ((cx + 1) * width / target.0).clamp(x0 + 1, width);
            let mut total = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    total += plane.at(x, y);
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            out.push(narrow((total + count / 2) / count, depth));
        }
    }
    out
}

pub fn picture(
    width: usize,
    height: usize,
    depth: u32,
    luma: &Plane<'_>,
    chroma: Option<(&Plane<'_>, &Plane<'_>)>,
) -> Picture {
    let mut y = Vec::with_capacity(width * height);
    for row in 0..height {
        for column in 0..width {
            y.push(narrow(luma.at(column, row), depth));
        }
    }
    let target = (width.div_ceil(2), height.div_ceil(2));
    Picture {
        width,
        height,
        y,
        u: chroma_plane(chroma.map(|pair| pair.0), target, depth),
        v: chroma_plane(chroma.map(|pair| pair.1), target, depth),
    }
}

fn widen(plane: &Plane<'_>, (width, height): (usize, usize)) -> Vec<u16> {
    let mut out = Vec::with_capacity(width * height);
    for row in 0..height {
        for column in 0..width {
            out.push(plane.at(column, row) as u16);
        }
    }
    out
}

fn wide_picture(
    (width, height): (usize, usize),
    depth: u8,
    subsampling: Subsampling,
    luma: &Plane<'_>,
    (u, v): (&Plane<'_>, &Plane<'_>),
) -> Result<WidePicture> {
    let chroma = subsampling.chroma(width, height);
    WidePicture::new(
        (width, height),
        depth,
        subsampling,
        [
            widen(luma, (width, height)),
            widen(u, chroma),
            widen(v, chroma),
        ],
    )
}

#[derive(Clone)]
pub struct HevcConfig {
    pub length_size: u8,
    pub nals: Vec<Vec<u8>>,
    pub profile: u8,
    pub chroma: u8,
    pub depth: u8,
}

pub fn hevc_config(record: &[u8]) -> Option<HevcConfig> {
    if record.len() < 23 {
        return None;
    }
    let mut nals = Vec::new();
    let mut at = 23;
    for _ in 0..record[22] {
        let count = u16::from_be_bytes([*record.get(at + 1)?, *record.get(at + 2)?]);
        at += 3;
        for _ in 0..count {
            let length = usize::from(u16::from_be_bytes([*record.get(at)?, *record.get(at + 1)?]));
            nals.push(record.get(at + 2..at + 2 + length)?.to_vec());
            at += 2 + length;
        }
    }
    Some(HevcConfig {
        length_size: (record[21] & 3) + 1,
        nals,
        profile: record[1] & 0x1f,
        chroma: record[16] & 3,
        depth: (record[17] & 7) + 8,
    })
}

pub fn hevc_profile(profile: u8) -> &'static str {
    match profile {
        1 => "Main",
        2 => "Main 10",
        3 => "Main Still Picture",
        4 => "Range Extensions",
        5 => "High Throughput",
        9 => "Screen Content",
        _ => "unknown profile",
    }
}

pub const ANNEX_B: u8 = 0;

fn hevc_units(sample: &[u8], length_size: u8) -> Vec<NalUnit<'_>> {
    if length_size == ANNEX_B {
        parse_annex_b(sample)
    } else {
        parse_hvcc(sample, length_size)
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = self.data.get(self.at / 8)?;
        let value = (byte >> (7 - self.at % 8)) & 1;
        self.at += 1;
        Some(u32::from(value))
    }

    fn skip(&mut self, count: usize) {
        self.at += count;
    }

    fn golomb(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let mut value = 1u32;
        for _ in 0..zeros {
            value = (value << 1) | self.bit()?;
        }
        Some(value - 1)
    }
}

struct HevcSps {
    profile: u8,
    chroma: u8,
    width: u32,
    height: u32,
    luma_depth: u8,
    chroma_depth: u8,
}

fn hevc_sps(rbsp: &[u8]) -> Option<HevcSps> {
    let sub_layers = usize::from((rbsp.first()? >> 1) & 7);
    let profile = rbsp.get(1)? & 0x1f;
    let mut bits = Bits {
        data: rbsp,
        at: 8 + 96,
    };
    let mut present = Vec::with_capacity(sub_layers);
    for _ in 0..sub_layers {
        present.push((bits.bit()?, bits.bit()?));
    }
    if sub_layers > 0 {
        bits.skip(2 * (8 - sub_layers));
    }
    for (profile_present, level_present) in present {
        bits.skip(88 * profile_present as usize + 8 * level_present as usize);
    }
    bits.golomb()?;
    let chroma = u8::try_from(bits.golomb()?).ok()?;
    if chroma == 3 {
        bits.skip(1);
    }
    let mut width = bits.golomb()?;
    let mut height = bits.golomb()?;
    if bits.bit()? == 1 {
        let (sub_width, sub_height) = match chroma {
            1 => (2, 2),
            2 => (2, 1),
            _ => (1, 1),
        };
        let (left, right, top, bottom) = (
            bits.golomb()?,
            bits.golomb()?,
            bits.golomb()?,
            bits.golomb()?,
        );
        width = width.checked_sub(sub_width * (left + right))?;
        height = height.checked_sub(sub_height * (top + bottom))?;
    }
    let luma_depth = u8::try_from(bits.golomb()?).ok()?;
    let chroma_depth = u8::try_from(bits.golomb()?).ok()?;
    Some(HevcSps {
        profile,
        chroma,
        width,
        height,
        luma_depth,
        chroma_depth,
    })
}

fn hevc_annex_b_sps(sample: &[u8]) -> Option<HevcSps> {
    parse_annex_b(sample)
        .iter()
        .find(|unit| unit.nal_unit_type == NalUnitType::Sps)
        .and_then(|unit| hevc_sps(&unit.rbsp))
}

pub fn hevc_annex_b_size(sample: &[u8]) -> Option<(u32, u32)> {
    hevc_annex_b_sps(sample).map(|sps| (sps.width, sps.height))
}

pub fn hvcc_record(vps: &[u8], sps: &[u8], pps: &[u8]) -> Option<Vec<u8>> {
    let unit = parse_nal(sps)?;
    let info = hevc_sps(&unit.rbsp)?;
    let profile_tier_level = unit.rbsp.get(1..13)?;
    let mut out = vec![1];
    out.extend_from_slice(profile_tier_level);
    out.extend_from_slice(&[
        0xf0,
        0x00,
        0xfc,
        0xfc | info.chroma,
        0xf8 | info.luma_depth,
        0xf8 | info.chroma_depth,
        0,
        0,
        0x0f,
        3,
    ]);
    for (kind, nal) in [(32u8, vps), (33, sps), (34, pps)] {
        out.push(0x80 | kind);
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&u16::try_from(nal.len()).ok()?.to_be_bytes());
        out.extend_from_slice(nal);
    }
    Some(out)
}

pub fn hevc_annex_b_config(sample: &[u8]) -> Option<HevcConfig> {
    let sps = hevc_annex_b_sps(sample)?;
    Some(HevcConfig {
        length_size: ANNEX_B,
        nals: Vec::new(),
        profile: sps.profile,
        chroma: sps.chroma,
        depth: sps.luma_depth.saturating_add(8),
    })
}

pub fn hevc_kind(sample: &[u8], length_size: u8) -> Option<NalUnitType> {
    hevc_units(sample, length_size)
        .into_iter()
        .map(|nal| nal.nal_unit_type)
        .find(|kind| kind.is_vcl())
}

pub fn hevc_rasl(kind: NalUnitType) -> bool {
    matches!(kind, NalUnitType::RaslN | NalUnitType::RaslR)
}

pub type Decoded = Vec<(Picture, usize)>;

pub struct Hevc {
    decoder: super::h265_decoder::Decoder,
    depth: Depth,
    length_size: u8,
    queue: VecDeque<usize>,
    skipping: bool,
    started: bool,
}

fn pixel_plane(data: &PixelData, width: usize, height: usize) -> Option<Plane<'_>> {
    let samples = if let Some(bytes) = data.as_u8() {
        Samples::Bytes(bytes)
    } else {
        Samples::Wide(data.as_u16()?)
    };
    (data.len() >= width * height).then_some(Plane {
        samples,
        width,
        height,
        stride: width,
    })
}

fn hevc_picture(frame: &super::h265_decoder::Frame) -> Result<Picture> {
    let plane = pixel_plane;
    let (width, height) = (frame.width as usize, frame.height as usize);
    let (chroma_width, chroma_height) = match frame.chroma_format_idc {
        1 => (width.div_ceil(2), height.div_ceil(2)),
        2 => (width.div_ceil(2), height),
        3 => (width, height),
        _ => (0, 0),
    };
    let luma = plane(&frame.y, width, height)
        .ok_or_else(|| anyhow!("internal error: the HEVC decoder returned a short picture"))?;
    let chroma = if chroma_width == 0 {
        None
    } else {
        Some((
            plane(&frame.u, chroma_width, chroma_height).ok_or_else(|| {
                anyhow!("internal error: the HEVC decoder returned a short chroma plane")
            })?,
            plane(&frame.v, chroma_width, chroma_height).ok_or_else(|| {
                anyhow!("internal error: the HEVC decoder returned a short chroma plane")
            })?,
        ))
    };
    Ok(picture(
        width,
        height,
        u32::from(frame.bit_depth),
        &luma,
        chroma.as_ref().map(|(u, v)| (u, v)),
    ))
}

fn hevc_image(frame: super::h265_decoder::Frame, depth: Depth) -> Result<Image> {
    let subsampling = match frame.chroma_format_idc {
        1 => Some(Subsampling::Yuv420),
        2 => Some(Subsampling::Yuv422),
        3 => Some(Subsampling::Yuv444),
        _ => None,
    };
    match (depth, subsampling, frame.y, frame.u, frame.v) {
        (
            Depth::Full,
            Some(subsampling),
            PixelData::U16(y),
            PixelData::U16(u),
            PixelData::U16(v),
        ) if frame.bit_depth > 8 => Ok(Image::Wide(WidePicture::new(
            (frame.width as usize, frame.height as usize),
            frame.bit_depth,
            subsampling,
            [y, u, v],
        )?)),
        (_, _, y, u, v) => Ok(Image::Eight(hevc_picture(&super::h265_decoder::Frame {
            y,
            u,
            v,
            ..frame
        })?)),
    }
}

impl Hevc {
    pub fn new(
        config: &HevcConfig,
        depth: Depth,
    ) -> Result<Self, super::h265_decoder::DecodeError> {
        let mut decoder = super::h265_decoder::Decoder::new();
        for nal in &config.nals {
            if let Some(unit) = parse_nal(nal) {
                drop(decoder.decode_nal(&unit)?);
            }
        }
        Ok(Self {
            decoder,
            depth,
            length_size: config.length_size,
            queue: VecDeque::new(),
            skipping: false,
            started: false,
        })
    }

    fn take(&mut self, frame: Option<super::h265_decoder::Frame>, out: &mut Images) -> Result<()> {
        if let Some(frame) = frame {
            if let Some(index) = self.queue.pop_front() {
                out.push((hevc_image(frame, self.depth)?, index));
            }
        }
        Ok(())
    }

    pub fn feed(
        &mut self,
        sample: &[u8],
        index: usize,
    ) -> Result<Images, (super::h265_decoder::DecodeError, Images)> {
        let mut out = Vec::new();
        let units = hevc_units(sample, self.length_size);
        if let Some(kind) = units
            .iter()
            .map(|nal| nal.nal_unit_type)
            .find(|kind| kind.is_vcl())
        {
            if kind.is_irap() {
                self.skipping = !self.started && kind.is_cra();
            } else if !self.started {
                return Ok(out);
            }
            self.started = true;
            if self.skipping && hevc_rasl(kind) {
                return Ok(out);
            }
            self.queue.push_back(index);
        }
        for unit in &units {
            match self.decoder.decode_nal(unit) {
                Ok(frame) => {
                    if self.take(frame, &mut out).is_err() {
                        return Err((
                            super::h265_decoder::DecodeError::InvalidSyntax("bad picture"),
                            out,
                        ));
                    }
                }
                Err(error) => return Err((error, out)),
            }
        }
        Ok(out)
    }

    pub fn flush(&mut self) -> Result<Images> {
        let mut out = Vec::new();
        while let Some(frame) = self.decoder.flush() {
            self.take(Some(frame), &mut out)?;
        }
        Ok(out)
    }
}

pub struct Av1 {
    decoder: av1oxide::Decoder,
    depth: Depth,
}

fn av1_picture(frame: &av1oxide::Frame, wanted: Depth) -> Result<Image> {
    use av1oxide::{BitDepth, PlaneType};
    let depth = match frame.bit_depth() {
        BitDepth::Eight => 8,
        BitDepth::Ten => 10,
        BitDepth::Twelve => 12,
    };
    let plane = |kind: PlaneType| -> Option<Plane<'_>> {
        let source = frame.plane(kind)?;
        let samples = if depth == 8 {
            Samples::Bytes(source.data())
        } else {
            Samples::LittleEndian(source.data())
        };
        let unit = if depth == 8 { 1 } else { 2 };
        Some(Plane {
            samples,
            width: source.width(),
            height: source.height(),
            stride: source.stride() / unit,
        })
    };
    let luma = plane(PlaneType::Y)
        .ok_or_else(|| anyhow!("internal error: the AV1 decoder returned no luma plane"))?;
    let chroma = match (plane(PlaneType::U), plane(PlaneType::V)) {
        (Some(u), Some(v)) => Some((u, v)),
        _ => None,
    };
    let size = (frame.width(), frame.height());
    let subsampling = chroma
        .as_ref()
        .and_then(|(u, _)| Subsampling::detect(size, (u.width, u.height)));
    if let (Depth::Full, Some(subsampling), Some((u, v))) = (wanted, subsampling, &chroma) {
        if depth > 8 {
            return Ok(Image::Wide(wide_picture(
                size,
                depth as u8,
                subsampling,
                &luma,
                (u, v),
            )?));
        }
    }
    Ok(Image::Eight(picture(
        size.0,
        size.1,
        depth,
        &luma,
        chroma.as_ref().map(|(u, v)| (u, v)),
    )))
}

pub(crate) const fn av1_trouble(error: &av1oxide::Error) -> &'static str {
    use av1oxide::Error;
    match error {
        Error::Unsupported(_) => "it uses an AV1 feature that is not supported",
        Error::InvalidData(_) | Error::Bitstream(_) => {
            "the AV1 data is damaged or breaks the rules of the format"
        }
        Error::SizeOverflow { .. } => "the picture is too large",
        Error::BudgetExceeded { .. } | Error::AllocationFailed { .. } => "not enough memory",
        _ => "the AV1 decoder stopped",
    }
}

impl Av1 {
    pub fn new(depth: Depth) -> Result<Self, av1oxide::Error> {
        let config = av1oxide::Config {
            n_threads: 1,
            max_frame_delay: 1,
            ..av1oxide::Config::default()
        };
        Ok(Self {
            decoder: av1oxide::Decoder::new(config)?,
            depth,
        })
    }

    fn drain(&mut self, out: &mut Images) -> Result<(), av1oxide::Error> {
        while let Some(frame) = self.decoder.receive_frame()? {
            if let Some(index) = frame.metadata().timestamp {
                if let Ok(picture) = av1_picture(&frame, self.depth) {
                    out.push((picture, index as usize));
                }
            }
        }
        Ok(())
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Images, av1oxide::Error> {
        let mut out = Vec::new();
        self.decoder
            .send_packet(&av1oxide::Packet::with_timestamp(sample, index as i64))?;
        self.drain(&mut out)?;
        Ok(out)
    }

    pub fn flush(&mut self) -> Result<Images, av1oxide::Error> {
        let mut out = Vec::new();
        self.decoder.flush();
        self.drain(&mut out)?;
        Ok(out)
    }

    pub fn sequence(&self) -> Option<(u8, u8, u8, bool, u8)> {
        self.decoder.sequence_header().map(|header| {
            (
                header.pri,
                header.trc,
                header.mtrx,
                header.color_range != 0,
                header.profile,
            )
        })
    }
}

pub struct Mpeg4 {
    decoder: oxideav_mpeg4video::decoder::Mpeg4VideoDecoder,
    config: Option<Vec<u8>>,
    resolution: Option<u16>,
}

pub fn esds_object_type(esds: &[u8]) -> Option<u8> {
    esds_descriptor(esds, false).and_then(|found| found.first().copied())
}

pub fn esds_specific(esds: &[u8]) -> Option<Vec<u8>> {
    esds_descriptor(esds, true)
}

fn esds_descriptor(esds: &[u8], specific: bool) -> Option<Vec<u8>> {
    let mut at = 4;
    let mut wanted = 3u8;
    while at < esds.len() {
        let tag = *esds.get(at)?;
        at += 1;
        let mut length = 0usize;
        for _ in 0..4 {
            let byte = *esds.get(at)?;
            at += 1;
            length = (length << 7) | usize::from(byte & 0x7f);
            if byte & 0x80 == 0 {
                break;
            }
        }
        match (tag, wanted) {
            (3, 3) => {
                let flags = *esds.get(at + 2)?;
                at += 3;
                if flags & 0x80 != 0 {
                    at += 2;
                }
                if flags & 0x40 != 0 {
                    at += 1 + usize::from(*esds.get(at)?);
                }
                if flags & 0x20 != 0 {
                    at += 2;
                }
                wanted = 4;
            }
            (4, 4) if !specific => return esds.get(at..at + 1).map(<[u8]>::to_vec),
            (4, 4) => {
                at += 13;
                wanted = 5;
            }
            (5, 5) => return esds.get(at..at + length).map(<[u8]>::to_vec),
            _ => at += length,
        }
    }
    None
}

fn mpeg4_picture(
    frame: &oxideav_mpeg4video::framestore::DecodedFrame,
    size: (usize, usize),
) -> Picture {
    let stride = frame.width();
    let (width, height) = (size.0.min(stride), size.1.min(frame.height()));
    let chroma_stride = stride / 2;
    let plane = |data, width, height, stride| Plane {
        samples: Samples::Bytes(data),
        width,
        height,
        stride,
    };
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    picture(
        width,
        height,
        8,
        &plane(frame.luma_samples(), width, height, stride),
        Some((
            &plane(
                frame.cb_samples(),
                chroma_width,
                chroma_height,
                chroma_stride,
            ),
            &plane(
                frame.cr_samples(),
                chroma_width,
                chroma_height,
                chroma_stride,
            ),
        )),
    )
}

impl Mpeg4 {
    pub fn new(config: &[u8], resolution: Option<u16>) -> Self {
        Self {
            decoder: oxideav_mpeg4video::decoder::Mpeg4VideoDecoder::new(),
            config: (!config.is_empty()).then(|| config.to_vec()),
            resolution,
        }
    }

    pub fn profile_level(&self) -> Option<u8> {
        self.decoder.vol().map(|vol| vol.profile_level)
    }

    fn size(&self) -> (usize, usize) {
        self.decoder.vol().map_or((usize::MAX, usize::MAX), |vol| {
            (usize::from(vol.width), usize::from(vol.height))
        })
    }

    fn convert(&self, frames: Vec<oxideav_mpeg4video::framestore::DecodedFrame>) -> Decoded {
        let size = self.size();
        frames
            .iter()
            .filter_map(|frame| {
                let index = usize::try_from(frame.pts()?).ok()?;
                Some((mpeg4_picture(frame, size), index))
            })
            .collect()
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Decoded, String> {
        let mut data = self.config.take().unwrap_or_default();
        data.extend_from_slice(sample);
        if let Some(patched) = self
            .resolution
            .and_then(|resolution| super::mpeg4::with_resolution(&data, resolution))
        {
            data = patched;
        }
        match self.decoder.decode_with_pts(&data, Some(index as i64)) {
            Ok(frames) => Ok(self.convert(frames)),
            Err(oxideav_mpeg4video::decoder::StreamDecodeError::MissingAnchor) => Ok(Vec::new()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn flush(&mut self) -> Decoded {
        let frames = self.decoder.flush();
        self.convert(frames)
    }
}

pub struct Mpeg2 {
    decoder: filmcraft_mpeg2v::Decoder,
}

pub fn mpeg2_header(sample: &[u8]) -> Option<Vec<u8>> {
    let start = sample.windows(4).position(|code| code == [0, 0, 1, 0xb3])?;
    let end = sample[start + 4..]
        .windows(4)
        .position(|code| code[..3] == [0, 0, 1] && (code[3] == 0xb8 || code[3] == 0))
        .map_or(sample.len(), |offset| start + 4 + offset);
    Some(sample[start..end].to_vec())
}

fn mpeg2_plane(data: &[u8], width: u32, height: u32) -> Plane<'_> {
    Plane {
        samples: Samples::Bytes(data),
        width: width as usize,
        height: height as usize,
        stride: width as usize,
    }
}

fn mpeg2_picture(frame: &filmcraft_mpeg2v::Picture) -> Picture {
    let plane = mpeg2_plane;
    let (chroma_width, chroma_height) = (frame.chroma_width(), frame.chroma_height());
    picture(
        frame.width as usize,
        frame.height as usize,
        8,
        &plane(&frame.y, frame.width, frame.height),
        Some((
            &plane(&frame.cb, chroma_width, chroma_height),
            &plane(&frame.cr, chroma_width, chroma_height),
        )),
    )
}

impl Mpeg2 {
    pub fn new(header: &[u8]) -> Self {
        let mut decoder = filmcraft_mpeg2v::Decoder::new();
        if !header.is_empty() {
            drop(decoder.decode(header, -1));
        }
        Self { decoder }
    }

    pub fn sequence(&self) -> Option<&filmcraft_mpeg2v::SequenceInfo> {
        self.decoder.sequence()
    }

    fn convert(pictures: Vec<filmcraft_mpeg2v::Picture>) -> Decoded {
        pictures
            .iter()
            .filter_map(|frame| Some((mpeg2_picture(frame), usize::try_from(frame.pts).ok()?)))
            .collect()
    }

    pub fn feed(
        &mut self,
        sample: &[u8],
        index: usize,
    ) -> Result<Decoded, filmcraft_mpeg2v::Error> {
        Ok(Self::convert(self.decoder.decode(sample, index as i64)?))
    }

    pub fn flush(&mut self) -> Decoded {
        Self::convert(self.decoder.flush())
    }
}

pub struct Vp8 {
    decoder: filmcraft_vp8::Decoder,
}

impl Vp8 {
    pub fn new() -> Self {
        Self {
            decoder: filmcraft_vp8::Decoder::new(),
        }
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Decoded, filmcraft_vp8::Error> {
        let shown = self.decoder.decode(sample, index as i64)?;
        Ok(shown
            .map(|frame| {
                (
                    Picture {
                        width: frame.width as usize,
                        height: frame.height as usize,
                        y: frame.y,
                        u: frame.u,
                        v: frame.v,
                    },
                    index,
                )
            })
            .into_iter()
            .collect())
    }
}

pub struct Vp9 {
    decoder: filmcraft_vp9::Decoder,
    depth: Depth,
}

fn vp9_plane(
    data: &filmcraft_vp9::Plane,
    width: u32,
    height: u32,
    stride: usize,
) -> Option<Plane<'_>> {
    let samples = match (data.as_u8(), data.as_u16()) {
        (Some(bytes), _) => Samples::Bytes(bytes),
        (None, Some(wide)) => Samples::Wide(wide),
        _ => return None,
    };
    Some(Plane {
        samples,
        width: width as usize,
        height: height as usize,
        stride,
    })
}

fn vp9_picture(frame: &filmcraft_vp9::Picture, depth: Depth) -> Option<Image> {
    let plane = vp9_plane;
    let luma = plane(&frame.y, frame.width, frame.height, frame.y_stride)?;
    let u = plane(
        &frame.u,
        frame.chroma_width,
        frame.chroma_height,
        frame.uv_stride,
    )?;
    let v = plane(
        &frame.v,
        frame.chroma_width,
        frame.chroma_height,
        frame.uv_stride,
    )?;
    let size = (frame.width as usize, frame.height as usize);
    let subsampling = match (frame.subsampling_x, frame.subsampling_y) {
        (true, true) => Some(Subsampling::Yuv420),
        (true, false) => Some(Subsampling::Yuv422),
        (false, false) => Some(Subsampling::Yuv444),
        (false, true) => None,
    };
    if let (Depth::Full, Some(subsampling)) = (depth, subsampling) {
        if frame.bit_depth > 8 {
            return wide_picture(size, frame.bit_depth as u8, subsampling, &luma, (&u, &v))
                .ok()
                .map(Image::Wide);
        }
    }
    Some(Image::Eight(picture(
        size.0,
        size.1,
        frame.bit_depth,
        &luma,
        Some((&u, &v)),
    )))
}

pub fn vp9_matrix(color_space: u8) -> u8 {
    match color_space {
        1 | 3 => 6,
        2 => 1,
        4 => 7,
        5 => 9,
        _ => 2,
    }
}

impl Vp9 {
    pub fn new(depth: Depth) -> Self {
        Self {
            decoder: filmcraft_vp9::Decoder::with_threads(1),
            depth,
        }
    }

    fn convert(&self, pictures: Vec<filmcraft_vp9::Picture>) -> Images {
        pictures
            .iter()
            .filter_map(|frame| {
                Some((
                    vp9_picture(frame, self.depth)?,
                    usize::try_from(frame.pts).ok()?,
                ))
            })
            .collect()
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Images, filmcraft_vp9::Error> {
        let pictures = self.decoder.decode(sample, index as i64)?;
        Ok(self.convert(pictures))
    }

    pub fn flush(&mut self) -> Images {
        let pictures = self.decoder.flush();
        self.convert(pictures)
    }
}

fn wide_plane(data: &[u16], width: usize, height: usize) -> Plane<'_> {
    Plane {
        samples: Samples::Wide(data),
        width,
        height,
        stride: width,
    }
}

pub fn prores(sample: &[u8], index: usize, depth: Depth) -> Result<(Image, usize)> {
    let frame = filmcraft_prores::decode_frame(sample)?;
    let (width, height) = (frame.width as usize, frame.height as usize);
    let (chroma_width, subsampling) = match frame.chroma {
        filmcraft_prores::ChromaFormat::Yuv444 => (width, Subsampling::Yuv444),
        filmcraft_prores::ChromaFormat::Yuv422 => (width.div_ceil(2), Subsampling::Yuv422),
    };
    if depth == Depth::Full && frame.bit_depth > 8 {
        let wide = WidePicture::new(
            (width, height),
            frame.bit_depth,
            subsampling,
            [frame.y, frame.cb, frame.cr],
        )?;
        return Ok((Image::Wide(wide), index));
    }
    let luma = wide_plane(&frame.y, width, height);
    let u = wide_plane(&frame.cb, chroma_width, height);
    let v = wide_plane(&frame.cr, chroma_width, height);
    Ok((
        Image::Eight(picture(
            width,
            height,
            u32::from(frame.bit_depth),
            &luma,
            Some((&u, &v)),
        )),
        index,
    ))
}

pub fn prores_signal(sample: &[u8]) -> Option<(u8, u8, u8)> {
    let header = filmcraft_prores::probe(sample).ok()?;
    Some((
        header.color.primaries,
        header.color.transfer,
        header.color.matrix,
    ))
}

pub fn prores_name(codec: [u8; 4]) -> &'static str {
    match &codec {
        b"apco" => "ProRes 422 Proxy",
        b"apcs" => "ProRes 422 LT",
        b"apch" => "ProRes 422 HQ",
        b"ap4h" => "ProRes 4444",
        b"ap4x" => "ProRes 4444 XQ",
        _ => "ProRes 422",
    }
}

fn mjpeg_plane(plane: &super::mjpeg::Plane) -> Plane<'_> {
    Plane {
        samples: Samples::Bytes(&plane.data),
        width: plane.width,
        height: plane.height,
        stride: plane.stride,
    }
}

pub fn uncompressed_row_bytes(codec: [u8; 4], width: usize) -> usize {
    if &codec == b"v210" {
        width.div_ceil(48) * 128
    } else {
        width * 2
    }
}

pub fn unpack_uncompressed(
    codec: [u8; 4],
    sample: &[u8],
    (width, height): (usize, usize),
) -> Result<[Vec<u16>; 3]> {
    let row_bytes = uncompressed_row_bytes(codec, width);
    if width == 0 || width % 2 != 0 || sample.len() < row_bytes * height {
        bail!(
            "the frame holds {} bytes, but a {width}x{height} picture needs {}",
            sample.len(),
            row_bytes * height
        );
    }
    let chroma_width = width / 2;
    let mut y = vec![0u16; width * height];
    let mut cb = vec![0u16; chroma_width * height];
    let mut cr = vec![0u16; chroma_width * height];
    for (row, line) in sample.chunks_exact(row_bytes).take(height).enumerate() {
        let (luma, blue, red) = (
            &mut y[row * width..(row + 1) * width],
            &mut cb[row * chroma_width..(row + 1) * chroma_width],
            &mut cr[row * chroma_width..(row + 1) * chroma_width],
        );
        let components: Box<dyn Iterator<Item = u16>> = if &codec == b"v210" {
            Box::new(line.as_chunks::<4>().0.iter().flat_map(|word| {
                let word = u32::from_le_bytes(*word);
                [0, 10, 20].map(|shift| ((word >> shift) & 0x3ff) as u16)
            }))
        } else {
            Box::new(line.iter().map(|byte| u16::from(*byte)))
        };
        for (position, value) in components.take(width * 2).enumerate() {
            match position % 4 {
                0 => blue[position / 4] = value,
                2 => red[position / 4] = value,
                _ => luma[position / 2] = value,
            }
        }
    }
    Ok([y, cb, cr])
}

pub fn uncompressed(
    codec: [u8; 4],
    sample: &[u8],
    (width, height): (usize, usize),
    index: usize,
) -> Result<(Picture, usize)> {
    let [y, cb, cr] = unpack_uncompressed(codec, sample, (width, height))?;
    let chroma_width = width / 2;
    let depth = if &codec == b"v210" { 10 } else { 8 };
    let luma = wide_plane(&y, width, height);
    let u = wide_plane(&cb, chroma_width, height);
    let v = wide_plane(&cr, chroma_width, height);
    Ok((picture(width, height, depth, &luma, Some((&u, &v))), index))
}

pub fn ffv1_keyframe(sample: &[u8]) -> bool {
    let mut state = oxideav_ffv1::PARAMETERS_INITIAL_STATE;
    oxideav_ffv1::RangeDecoder::new(sample).is_ok_and(|mut coder| coder.get_rac(&mut state) == 1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ffv1Kind {
    Yuv,
    Gray,
    Rgb,
}

pub struct Ffv1Planes {
    kind: Ffv1Kind,
    pub depth: u32,
    pub planes: Vec<(Vec<u16>, usize, usize)>,
}

pub struct Ffv1 {
    decoder: Box<dyn oxideav_core::Decoder>,
    last: Option<Ffv1Shape>,
}

#[derive(Clone, Copy)]
struct Ffv1Shape {
    kind: Ffv1Kind,
    depth: u32,
    planes: usize,
    luma: (usize, usize),
    chroma: (usize, usize),
}

fn ffv1_surface(format: Option<oxideav_core::PixelFormat>) -> (bool, u32, bool) {
    use oxideav_core::PixelFormat as Format;
    match format {
        Some(Format::Gbrp8) => (true, 8, false),
        Some(Format::Gbrp10Le | Format::Gbrap10Le) => (true, 10, true),
        Some(Format::Gbrp12Le | Format::Gbrap12Le) => (true, 12, true),
        Some(Format::Gbrp14Le | Format::Gbrap14Le) => (true, 14, true),
        Some(Format::Gbrp16Le | Format::Gbrap16Le) => (true, 16, true),
        Some(
            Format::Gray10Le
            | Format::Yuv420P10Le
            | Format::Yuv422P10Le
            | Format::Yuv444P10Le
            | Format::Yuva420P10Le
            | Format::Yuva422P10Le
            | Format::Yuva444P10Le,
        ) => (false, 10, true),
        Some(
            Format::Gray12Le
            | Format::Yuv420P12Le
            | Format::Yuv422P12Le
            | Format::Yuv444P12Le
            | Format::Yuva420P12Le
            | Format::Yuva422P12Le
            | Format::Yuva444P12Le,
        ) => (false, 12, true),
        Some(
            Format::Gray16Le
            | Format::Yuv420P16Le
            | Format::Yuv422P16Le
            | Format::Yuv444P16Le
            | Format::Yuva420P16Le
            | Format::Yuva422P16Le
            | Format::Yuva444P16Le,
        ) => (false, 16, true),
        _ => (false, 8, false),
    }
}

pub fn rgb_to_yuv(red: &[u16], green: &[u16], blue: &[u16], depth: u32) -> [Vec<u16>; 3] {
    let max = f64::from((1u32 << depth) - 1);
    let half = f64::from(1u32 << (depth - 1));
    let (kr, kb) = (0.2126, 0.0722);
    let kg = 1.0 - kr - kb;
    let count = red.len().min(green.len()).min(blue.len());
    let mut out = [
        Vec::with_capacity(count),
        Vec::with_capacity(count),
        Vec::with_capacity(count),
    ];
    for at in 0..count {
        let (r, g, b) = (
            f64::from(red[at]),
            f64::from(green[at]),
            f64::from(blue[at]),
        );
        let y = kr * r + kg * g + kb * b;
        let cb = (b - y) / (2.0 * (1.0 - kb)) + half;
        let cr = (r - y) / (2.0 * (1.0 - kr)) + half;
        for (plane, value) in out.iter_mut().zip([y, cb, cr]) {
            plane.push(value.round().clamp(0.0, max) as u16);
        }
    }
    out
}

pub fn rgb_picture(
    [red, green, blue]: [&[u16]; 3],
    (width, height): (usize, usize),
    depth: u32,
) -> Picture {
    let [y, cb, cr] = rgb_to_yuv(red, green, blue, depth);
    let (luma, u, v) = (
        wide_plane(&y, width, height),
        wide_plane(&cb, width, height),
        wide_plane(&cr, width, height),
    );
    picture(width, height, depth, &luma, Some((&u, &v)))
}

impl Ffv1 {
    pub fn new(config: &[u8], (width, height): (usize, usize)) -> Result<Self> {
        let mut registry = oxideav_core::CodecRegistry::new();
        oxideav_ffv1::register_codecs(&mut registry);
        let mut params = oxideav_core::CodecParameters::video(oxideav_core::CodecId::new("ffv1"));
        params.width = u32::try_from(width).ok();
        params.height = u32::try_from(height).ok();
        params.extradata = config.to_vec();
        let decoder = registry
            .first_decoder(&params)
            .map_err(|error| anyhow!(ffv1_error(&error)))?;
        Ok(Self {
            decoder,
            last: None,
        })
    }

    pub fn is_rgb(&self) -> bool {
        self.last.is_some_and(|last| last.kind == Ffv1Kind::Rgb)
    }

    pub fn is_full_range(&self) -> bool {
        self.last.is_some_and(|last| last.kind != Ffv1Kind::Yuv)
    }

    pub fn layout(&self) -> String {
        let Some(Ffv1Shape {
            kind,
            depth,
            planes: count,
            luma,
            chroma,
        }) = self.last
        else {
            return String::new();
        };
        let shift = |full: usize, part: usize| (full.div_ceil(part.max(1))).trailing_zeros();
        let sampling = match kind {
            Ffv1Kind::Rgb => "RGB",
            Ffv1Kind::Gray => "grayscale",
            Ffv1Kind::Yuv => match (shift(luma.0, chroma.0), shift(luma.1, chroma.1)) {
                (1, 1) => "4:2:0",
                (1, 0) => "4:2:2",
                (0, 0) => "4:4:4",
                (2, 0) => "4:1:1",
                (2, 2) => "4:1:0",
                (0, 1) => "4:4:0",
                _ => "YCbCr",
            },
        };
        let alpha = match kind {
            Ffv1Kind::Gray => count > 1,
            _ => count > 3,
        };
        format!(
            "{sampling} {depth}-bit{}",
            if alpha { " with alpha" } else { "" }
        )
    }

    pub fn planes(&mut self, sample: &[u8]) -> Result<Option<Ffv1Planes>, String> {
        let packet =
            oxideav_core::Packet::new(0, oxideav_core::TimeBase::new(1, 1), sample.to_vec());
        self.decoder
            .send_packet(&packet)
            .map_err(|error| ffv1_error(&error))?;
        let frame = match self.decoder.receive_frame() {
            Ok(oxideav_core::Frame::Video(frame)) => frame,
            Ok(_) | Err(oxideav_core::Error::NeedMore | oxideav_core::Error::Eof) => {
                return Ok(None);
            }
            Err(error) => return Err(ffv1_error(&error)),
        };
        let (rgb, surface, wide) = ffv1_surface(self.decoder.output_pixel_format());
        let depth = frame
            .significant_bits()
            .and_then(|bits| bits.first().copied())
            .map_or(surface, u32::from);
        let bytes = if wide { 2 } else { 1 };
        let planes: Vec<(Vec<u16>, usize, usize)> = frame
            .image_planes()
            .iter()
            .map(|plane| {
                let width = plane.stride / bytes;
                let height = plane.data.len() / plane.stride.max(1);
                let values = if wide {
                    plane
                        .data
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_le_bytes(*pair))
                        .collect()
                } else {
                    plane.data.iter().map(|value| u16::from(*value)).collect()
                };
                (values, width, height)
            })
            .collect();
        let Some(luma) = planes.first() else {
            return Err("the frame has no planes".to_owned());
        };
        let kind = if rgb {
            Ffv1Kind::Rgb
        } else if planes.len() < 3 {
            Ffv1Kind::Gray
        } else {
            Ffv1Kind::Yuv
        };
        let chroma = planes
            .get(1)
            .map_or((luma.1, luma.2), |plane| (plane.1, plane.2));
        self.last = Some(Ffv1Shape {
            kind,
            depth,
            planes: planes.len(),
            luma: (luma.1, luma.2),
            chroma,
        });
        Ok(Some(Ffv1Planes {
            kind,
            depth,
            planes,
        }))
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Decoded, String> {
        let Some(frame) = self.planes(sample)? else {
            return Ok(Vec::new());
        };
        let planes = match frame.kind {
            Ffv1Kind::Rgb if frame.planes.len() >= 3 => {
                let (width, height) = (frame.planes[0].1, frame.planes[0].2);
                rgb_to_yuv(
                    &frame.planes[2].0,
                    &frame.planes[0].0,
                    &frame.planes[1].0,
                    frame.depth,
                )
                .into_iter()
                .map(|plane| (plane, width, height))
                .collect()
            }
            _ => frame.planes,
        };
        let wide: Vec<Plane<'_>> = planes
            .iter()
            .map(|(values, width, height)| wide_plane(values, *width, *height))
            .collect();
        let chroma =
            (frame.kind != Ffv1Kind::Gray && wide.len() >= 3).then(|| (&wide[1], &wide[2]));
        Ok(vec![(
            picture(wide[0].width, wide[0].height, frame.depth, &wide[0], chroma),
            index,
        )])
    }
}

pub struct Theora {
    decoder: oxideav_theora::FrameDecoder,
    picture: (usize, usize, usize, usize),
    shift: (u32, u32),
    coded_height: usize,
    last: Option<Picture>,
    layout: &'static str,
}

pub type TheoraPlanes = [(Vec<u8>, usize, usize); 3];

impl Theora {
    pub fn new(config: &[u8]) -> Result<Self> {
        let headers = super::ogg_movie::xiph_unlaced(config)
            .filter(|headers| headers.len() == 3)
            .ok_or_else(|| anyhow!("the Theora headers are missing or damaged"))?;
        let ident = oxideav_theora::decode_identification_header(&headers[0])
            .map_err(|error| anyhow!("the Theora identification header is damaged: {error}"))?;
        let setup = oxideav_theora::decode_setup_header(&headers[2])
            .map_err(|error| anyhow!("the Theora setup header is damaged: {error}"))?;
        let (shift, layout) = match ident.pf {
            oxideav_theora::PixelFormat::Yuv420 => ((1, 1), "4:2:0"),
            oxideav_theora::PixelFormat::Yuv422 => ((1, 0), "4:2:2"),
            oxideav_theora::PixelFormat::Yuv444 => ((0, 0), "4:4:4"),
        };
        let coded_height = ident.coded_height() as usize;
        let (width, height) = (ident.picw as usize, ident.pich as usize);
        let top = coded_height
            .checked_sub(height + usize::from(ident.picy))
            .ok_or_else(|| anyhow!("the Theora picture region lies outside the frame"))?;
        let picture = (usize::from(ident.picx), top, width, height);
        let decoder = oxideav_theora::FrameDecoder::new(ident, setup)
            .map_err(|error| anyhow!("the Theora decoder could not start: {error}"))?;
        Ok(Self {
            decoder,
            picture,
            shift,
            coded_height,
            last: None,
            layout,
        })
    }

    pub fn layout(&self) -> &'static str {
        self.layout
    }

    pub fn planes(&mut self, sample: &[u8]) -> Result<TheoraPlanes, String> {
        let decoded = self
            .decoder
            .decode_frame(sample)
            .map_err(|error| error.to_string())?;
        let frame = &decoded.frame;
        let (x, top, width, height) = self.picture;
        let (sx, sy) = self.shift;
        let crop = |data: &[u8],
                    stride: usize,
                    rows: usize,
                    x: usize,
                    top: usize,
                    width: usize,
                    height: usize| {
            let mut out = Vec::with_capacity(width * height);
            for row in top..top + height {
                let stored = rows - 1 - row;
                let start = stored * stride + x;
                out.extend_from_slice(data.get(start..start + width).unwrap_or(&[]));
            }
            out
        };
        let luma = crop(
            &frame.samples_y,
            frame.dims_y.width as usize,
            self.coded_height,
            x,
            top,
            width,
            height,
        );
        let (cx, ctop) = (x >> sx, top >> sy);
        let (cw, ch) = (width.div_ceil(1 << sx), height.div_ceil(1 << sy));
        let chroma_rows = frame.dims_cb.height as usize;
        let cb = crop(
            &frame.samples_cb,
            frame.dims_cb.width as usize,
            chroma_rows,
            cx,
            ctop,
            cw,
            ch,
        );
        let cr = crop(
            &frame.samples_cr,
            frame.dims_cr.width as usize,
            chroma_rows,
            cx,
            ctop,
            cw,
            ch,
        );
        if luma.len() != width * height || cb.len() != cw * ch || cr.len() != cw * ch {
            return Err("the decoded Theora frame is smaller than its picture region".to_owned());
        }
        Ok([(luma, width, height), (cb, cw, ch), (cr, cw, ch)])
    }

    pub fn feed(&mut self, sample: &[u8], index: usize) -> Result<Decoded, String> {
        if sample.is_empty() {
            return Ok(self
                .last
                .clone()
                .map(|picture| (picture, index))
                .into_iter()
                .collect());
        }
        let [luma, cb, cr] = self.planes(sample)?;
        let plane = byte_plane;
        let built = picture(
            luma.1,
            luma.2,
            8,
            &plane(&luma),
            Some((&plane(&cb), &plane(&cr))),
        );
        self.last = Some(built.clone());
        Ok(vec![(built, index)])
    }
}

fn byte_plane((data, width, height): &(Vec<u8>, usize, usize)) -> Plane<'_> {
    Plane {
        samples: Samples::Bytes(data),
        width: *width,
        height: *height,
        stride: *width,
    }
}

pub fn theora_keyframe(sample: &[u8]) -> bool {
    sample.first().is_some_and(|byte| byte & 0xc0 == 0)
}

fn ffv1_error(error: &oxideav_core::Error) -> String {
    error.to_string().replace("oxideav-ffv1: ", "")
}

pub fn dv(sample: &[u8], index: usize) -> Result<(Picture, usize)> {
    let image = super::dv::decode(sample)?;
    let planes: Vec<Plane<'_>> = image
        .planes
        .iter()
        .map(|plane| Plane {
            samples: Samples::Bytes(&plane.data),
            width: plane.width,
            height: plane.height,
            stride: plane.width,
        })
        .collect();
    Ok((
        picture(
            image.width,
            image.height,
            8,
            &planes[0],
            Some((&planes[1], &planes[2])),
        ),
        index,
    ))
}

pub fn mjpeg(sample: &[u8], index: usize) -> Result<(Picture, usize)> {
    let image = super::mjpeg::decode(sample)?;
    let planes: Vec<Plane<'_>> = image.planes.iter().map(mjpeg_plane).collect();
    let chroma = match planes.as_slice() {
        [_] => None,
        [_, u, v] => Some((u, v)),
        _ => {
            return Err(anyhow!(
                "the Motion JPEG video has {} color components; Kimoyo decodes grayscale and YCbCr",
                planes.len()
            ));
        }
    };
    Ok((
        picture(image.width, image.height, 8, &planes[0], chroma),
        index,
    ))
}
