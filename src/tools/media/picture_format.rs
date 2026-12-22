use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

use serde_json::{Value, json};

use super::h264_decoder::nal::{
    NalUnitType as AvcUnitType, parse_annex_b, parse_avcc, parse_avcc_config,
};
use super::media_reader::MediaReader;
use super::mp4::Track;

const PEEK_LIMIT: u32 = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chroma {
    Monochrome,
    Yuv420,
    Yuv422,
    Yuv444,
}

impl Chroma {
    const fn subsampling(self) -> &'static str {
        match self {
            Self::Monochrome => "4:0:0",
            Self::Yuv420 => "4:2:0",
            Self::Yuv422 => "4:2:2",
            Self::Yuv444 => "4:4:4",
        }
    }

    const fn from_idc(idc: u32) -> Option<Self> {
        match idc {
            0 => Some(Self::Monochrome),
            1 => Some(Self::Yuv420),
            2 => Some(Self::Yuv422),
            3 => Some(Self::Yuv444),
            _ => None,
        }
    }
}

const CHROMATICITY_UNITS: f64 = 50_000.0;
const LUMINANCE_UNITS: f64 = 10_000.0;
const SEI_MASTERING_DISPLAY: usize = 137;
const SEI_CONTENT_LIGHT: usize = 144;
const OBU_METADATA: u8 = 5;
const METADATA_HDR_CLL: u64 = 1;
const METADATA_HDR_MDCV: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasteringDisplay {
    pub primaries: [[u16; 2]; 3],
    pub white_point: [u16; 2],
    pub max_luminance: u32,
    pub min_luminance: u32,
}

fn chromaticity(value: f64) -> Option<u16> {
    (0.0..=1.0)
        .contains(&value)
        .then(|| (value * CHROMATICITY_UNITS).round() as u16)
}

fn luminance(value: f64) -> Option<u32> {
    let units = (value * LUMINANCE_UNITS).round();
    (value >= 0.0 && units <= f64::from(u32::MAX)).then_some(units as u32)
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

impl MasteringDisplay {
    pub fn from_st2086(payload: &[u8]) -> Option<Self> {
        let half = |at: usize| be16(payload, at);
        Some(Self {
            primaries: [
                [half(0)?, half(2)?],
                [half(4)?, half(6)?],
                [half(8)?, half(10)?],
            ],
            white_point: [half(12)?, half(14)?],
            max_luminance: be32(payload, 16)?,
            min_luminance: be32(payload, 20)?,
        })
    }

    pub fn st2086(&self) -> [u8; 24] {
        let mut out = [0u8; 24];
        let halves = self
            .primaries
            .iter()
            .flatten()
            .chain(&self.white_point)
            .flat_map(|value| value.to_be_bytes());
        let words = [self.max_luminance, self.min_luminance]
            .into_iter()
            .flat_map(u32::to_be_bytes);
        for (slot, byte) in out.iter_mut().zip(halves.chain(words)) {
            *slot = byte;
        }
        out
    }

    pub fn from_values(rgb: [[f64; 2]; 3], white: [f64; 2], max: f64, min: f64) -> Option<Self> {
        let point = |[x, y]: [f64; 2]| Some([chromaticity(x)?, chromaticity(y)?]);
        let [red, green, blue] = rgb;
        Some(Self {
            primaries: [point(green)?, point(blue)?, point(red)?],
            white_point: point(white)?,
            max_luminance: luminance(max)?,
            min_luminance: luminance(min)?,
        })
    }

    fn from_fixed_point(payload: &[u8]) -> Option<Self> {
        let point = |at: usize| {
            Some([
                f64::from(be16(payload, at)?) / 65_536.0,
                f64::from(be16(payload, at + 2)?) / 65_536.0,
            ])
        };
        Self::from_values(
            [point(0)?, point(4)?, point(8)?],
            point(12)?,
            f64::from(be32(payload, 16)?) / 256.0,
            f64::from(be32(payload, 20)?) / 16_384.0,
        )
    }

    pub fn red(&self) -> [f64; 2] {
        Self::point(self.primaries[2])
    }

    pub fn green(&self) -> [f64; 2] {
        Self::point(self.primaries[0])
    }

    pub fn blue(&self) -> [f64; 2] {
        Self::point(self.primaries[1])
    }

    pub fn white(&self) -> [f64; 2] {
        Self::point(self.white_point)
    }

    fn point([x, y]: [u16; 2]) -> [f64; 2] {
        [
            f64::from(x) / CHROMATICITY_UNITS,
            f64::from(y) / CHROMATICITY_UNITS,
        ]
    }

    pub fn max_nits(&self) -> f64 {
        f64::from(self.max_luminance) / LUMINANCE_UNITS
    }

    pub fn min_nits(&self) -> f64 {
        f64::from(self.min_luminance) / LUMINANCE_UNITS
    }

    fn json(&self) -> Value {
        json!({
            "primaries": {
                "red": self.red(),
                "green": self.green(),
                "blue": self.blue(),
            },
            "white_point": self.white(),
            "max_luminance": self.max_nits(),
            "min_luminance": self.min_nits(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentLight {
    pub max_cll: u16,
    pub max_fall: u16,
}

impl ContentLight {
    pub fn from_payload(payload: &[u8]) -> Option<Self> {
        Some(Self {
            max_cll: be16(payload, 0)?,
            max_fall: be16(payload, 2)?,
        })
    }

    pub const fn bytes(self) -> [u8; 4] {
        let [a, b] = self.max_cll.to_be_bytes();
        let [c, d] = self.max_fall.to_be_bytes();
        [a, b, c, d]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HdrMetadata {
    pub mastering: Option<MasteringDisplay>,
    pub light: Option<ContentLight>,
}

fn leb128(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in 0..8 {
        let byte = *data.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << (7 * shift);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn sei_number(rbsp: &[u8], at: &mut usize) -> Option<usize> {
    let mut value = 0usize;
    loop {
        let byte = *rbsp.get(*at)?;
        *at += 1;
        value += usize::from(byte);
        if byte != 0xff {
            return Some(value);
        }
    }
}

impl HdrMetadata {
    #[must_use]
    pub fn or(self, fallback: Self) -> Self {
        Self {
            mastering: self.mastering.or(fallback.mastering),
            light: self.light.or(fallback.light),
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.mastering.is_none() && self.light.is_none()
    }

    const fn is_complete(&self) -> bool {
        self.mastering.is_some() && self.light.is_some()
    }

    pub fn from_sample_entry(children: &[u8]) -> Self {
        let config = |kind: [u8; 4]| super::h264::child_box(children, kind);
        let full_box = |kind: [u8; 4]| {
            config(kind)
                .filter(|payload| payload.first() == Some(&0))
                .and_then(|payload| payload.get(4..))
        };
        Self {
            mastering: config(*b"mdcv")
                .and_then(MasteringDisplay::from_st2086)
                .or_else(|| full_box(*b"SmDm").and_then(MasteringDisplay::from_fixed_point)),
            light: config(*b"clli")
                .and_then(ContentLight::from_payload)
                .or_else(|| full_box(*b"CoLL").and_then(ContentLight::from_payload)),
        }
    }

    pub fn from_hevc_sei(rbsp: &[u8]) -> Self {
        let mut found = Self::default();
        let mut at = 0;
        while let (Some(kind), Some(size)) = (sei_number(rbsp, &mut at), sei_number(rbsp, &mut at))
        {
            let Some(payload) = rbsp.get(at..at + size) else {
                break;
            };
            at += size;
            match kind {
                SEI_MASTERING_DISPLAY => {
                    found.mastering = found
                        .mastering
                        .or_else(|| MasteringDisplay::from_st2086(payload));
                }
                SEI_CONTENT_LIGHT => {
                    found.light = found.light.or_else(|| ContentLight::from_payload(payload));
                }
                _ => {}
            }
        }
        found
    }

    fn from_hevc_units(units: &[super::h265_decoder::NalUnit<'_>]) -> Self {
        units
            .iter()
            .filter(|nal| nal.nal_unit_type == super::h265_decoder::NalUnitType::PrefixSei)
            .fold(Self::default(), |found, nal| {
                found.or(Self::from_hevc_sei(&nal.rbsp))
            })
    }

    pub fn from_av1_obus(data: &[u8]) -> Self {
        let mut found = Self::default();
        let mut at = 0;
        while let Some(&header) = data.get(at) {
            let kind = (header >> 3) & 0x0f;
            at += 1 + usize::from(header & 0x04 != 0);
            let size = if header & 0x02 != 0 {
                let Some(size) = leb128(data, &mut at).and_then(|size| usize::try_from(size).ok())
                else {
                    break;
                };
                size
            } else {
                data.len().saturating_sub(at)
            };
            let Some(body) = data.get(at..at.saturating_add(size)) else {
                break;
            };
            at += size;
            if kind != OBU_METADATA {
                continue;
            }
            let mut start = 0;
            let payload = |start: usize| body.get(start..).unwrap_or_default();
            match leb128(body, &mut start) {
                Some(METADATA_HDR_CLL) => {
                    found.light = found
                        .light
                        .or_else(|| ContentLight::from_payload(payload(start)));
                }
                Some(METADATA_HDR_MDCV) => {
                    found.mastering = found
                        .mastering
                        .or_else(|| MasteringDisplay::from_fixed_point(payload(start)));
                }
                _ => {}
            }
        }
        found
    }

    pub fn mp4_boxes(&self) -> Vec<([u8; 4], Vec<u8>)> {
        let mut boxes = Vec::new();
        if let Some(mastering) = self.mastering {
            boxes.push((*b"mdcv", mastering.st2086().to_vec()));
        }
        if let Some(light) = self.light {
            boxes.push((*b"clli", light.bytes().to_vec()));
        }
        boxes
    }

    pub fn fields(&self) -> [(&'static str, Value); 3] {
        [
            (
                "mastering_display",
                self.mastering.map_or(Value::Null, |display| display.json()),
            ),
            (
                "max_cll",
                self.light.map_or(Value::Null, |light| json!(light.max_cll)),
            ),
            (
                "max_fall",
                self.light
                    .map_or(Value::Null, |light| json!(light.max_fall)),
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PictureFormat {
    pub bit_depth: Option<u8>,
    pub chroma: Option<Chroma>,
    pub primaries: Option<u8>,
    pub transfer: Option<u8>,
    pub matrix: Option<u8>,
    pub full_range: Option<bool>,
    pub hdr_metadata: HdrMetadata,
}

pub fn primaries_name(code: u8) -> Option<&'static str> {
    Some(match code {
        1 => "bt709",
        4 => "bt470m",
        5 => "bt470bg",
        6 => "smpte170m",
        7 => "smpte240m",
        8 => "film",
        9 => "bt2020",
        10 => "smpte428",
        11 => "smpte431",
        12 => "smpte432",
        22 => "ebu3213",
        _ => return None,
    })
}

pub fn transfer_name(code: u8) -> Option<&'static str> {
    Some(match code {
        1 => "bt709",
        4 => "gamma22",
        5 => "gamma28",
        6 => "smpte170m",
        7 => "smpte240m",
        8 => "linear",
        9 => "log100",
        10 => "log316",
        11 => "iec61966-2-4",
        12 => "bt1361e",
        13 => "iec61966-2-1",
        14 => "bt2020-10",
        15 => "bt2020-12",
        16 => "smpte2084",
        17 => "smpte428",
        18 => "arib-std-b67",
        _ => return None,
    })
}

pub fn matrix_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0 => "gbr",
        1 => "bt709",
        4 => "fcc",
        5 => "bt470bg",
        6 => "smpte170m",
        7 => "smpte240m",
        8 => "ycgco",
        9 => "bt2020nc",
        10 => "bt2020c",
        11 => "smpte2085",
        12 => "chroma-derived-nc",
        13 => "chroma-derived-c",
        14 => "ictcp",
        _ => return None,
    })
}

impl PictureFormat {
    pub fn with_codes(primaries: u8, transfer: u8, matrix: u8, full_range: Option<bool>) -> Self {
        Self {
            primaries: primaries_name(primaries).map(|_| primaries),
            transfer: transfer_name(transfer).map(|_| transfer),
            matrix: matrix_name(matrix).map(|_| matrix),
            full_range,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn or(self, fallback: Self) -> Self {
        Self {
            bit_depth: self.bit_depth.or(fallback.bit_depth),
            chroma: self.chroma.or(fallback.chroma),
            primaries: self.primaries.or(fallback.primaries),
            transfer: self.transfer.or(fallback.transfer),
            matrix: self.matrix.or(fallback.matrix),
            full_range: self.full_range.or(fallback.full_range),
            hdr_metadata: self.hdr_metadata.or(fallback.hdr_metadata),
        }
    }

    pub fn from_colr(payload: &[u8]) -> Self {
        let code = |at: usize| {
            payload
                .get(at..at + 2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]).min(255) as u8)
        };
        let (Some(primaries), Some(transfer), Some(matrix)) = (code(4), code(6), code(8)) else {
            return Self::default();
        };
        match payload.get(..4) {
            Some(b"nclx") => Self::with_codes(
                primaries,
                transfer,
                matrix,
                payload.get(10).map(|flags| flags & 0x80 != 0),
            ),
            Some(b"nclc") => Self::with_codes(primaries, transfer, matrix, None),
            _ => Self::default(),
        }
    }

    pub fn from_h264_sps(rbsp: &[u8]) -> Self {
        let Ok(sps) = super::h264_decoder::sps::parse_sps(rbsp) else {
            return Self::default();
        };
        Self {
            bit_depth: u8::try_from(sps.bit_depth_luma_minus8 + 8).ok(),
            chroma: Chroma::from_idc(sps.chroma_format_idc),
            ..Self::with_codes(
                sps.colour_primaries,
                sps.transfer_characteristics,
                sps.matrix_coefficients,
                sps.video_signal_type_present_flag
                    .then_some(sps.video_full_range_flag),
            )
        }
    }

    pub fn from_avcc(record: &[u8]) -> Self {
        parse_avcc_config(record)
            .ok()
            .and_then(|config| {
                config
                    .sps_nals
                    .iter()
                    .find(|nal| nal.nal_unit_type == AvcUnitType::Sps)
                    .map(|nal| Self::from_h264_sps(&nal.rbsp))
            })
            .unwrap_or_default()
    }

    fn from_h264_sample(sample: &[u8]) -> Self {
        let annex_b = sample.starts_with(&[0, 0, 1]) || sample.starts_with(&[0, 0, 0, 1]);
        let units = if annex_b {
            parse_annex_b(sample)
        } else {
            parse_avcc(sample, 4)
        };
        units
            .iter()
            .find(|nal| nal.nal_unit_type == AvcUnitType::Sps)
            .map(|nal| Self::from_h264_sps(&nal.rbsp))
            .unwrap_or_default()
    }

    pub fn from_hevc_sps(rbsp: &[u8]) -> Self {
        let Ok(sps) = super::h265_decoder::parse_sps(rbsp) else {
            return Self::default();
        };
        let signal = sps.video_signal;
        Self {
            bit_depth: Some(sps.bit_depth_luma),
            chroma: Chroma::from_idc(sps.chroma_format_idc),
            ..signal.map_or_else(Self::default, |signal| {
                Self::with_codes(
                    signal.colour_primaries,
                    signal.transfer_characteristics,
                    signal.matrix_coefficients,
                    Some(signal.full_range),
                )
            })
        }
    }

    fn from_hevc_units(units: &[super::h265_decoder::NalUnit<'_>]) -> Self {
        Self {
            hdr_metadata: HdrMetadata::from_hevc_units(units),
            ..units
                .iter()
                .find(|nal| nal.nal_unit_type == super::h265_decoder::NalUnitType::Sps)
                .map(|nal| Self::from_hevc_sps(&nal.rbsp))
                .unwrap_or_default()
        }
    }

    pub fn from_hvcc(record: &[u8]) -> Self {
        let Some(config) = super::codecs::hevc_config(record) else {
            return Self::default();
        };
        let units: Vec<_> = config
            .nals
            .iter()
            .filter_map(|nal| super::h265_decoder::parse_nal(nal))
            .collect();
        let header = Self {
            bit_depth: record.get(17).map(|byte| (byte & 7) + 8),
            chroma: Chroma::from_idc(u32::from(config.chroma)),
            ..Self::default()
        };
        Self::from_hevc_units(&units).or(header)
    }

    fn from_hevc_sample(sample: &[u8]) -> Self {
        let annex_b = sample.starts_with(&[0, 0, 1]) || sample.starts_with(&[0, 0, 0, 1]);
        if annex_b {
            Self::from_hevc_units(&super::h265_decoder::parse_annex_b(sample))
        } else {
            Self::from_hevc_units(&super::h265_decoder::parse_hvcc(sample, 4))
        }
    }

    pub fn from_av1_obus(obus: &[u8]) -> Self {
        use av1oxide::bitstream::{PixelLayout, parse_sequence_header_obus};
        let Ok(Some(header)) = parse_sequence_header_obus(obus) else {
            return Self::default();
        };
        Self {
            bit_depth: Some(8 + 2 * header.hbd.min(2)),
            chroma: Some(match header.layout {
                PixelLayout::I400 => Chroma::Monochrome,
                PixelLayout::I420 => Chroma::Yuv420,
                PixelLayout::I422 => Chroma::Yuv422,
                PixelLayout::I444 => Chroma::Yuv444,
            }),
            ..Self::with_codes(
                header.pri,
                header.trc,
                header.mtrx,
                Some(header.color_range != 0),
            )
        }
    }

    pub fn from_av1c(record: &[u8]) -> Self {
        let Some(&flags) = record.get(2) else {
            return Self::default();
        };
        let header = Self {
            bit_depth: Some(match (flags & 0x40 != 0, flags & 0x20 != 0) {
                (true, true) => 12,
                (true, false) => 10,
                _ => 8,
            }),
            chroma: Some(
                match (flags & 0x10 != 0, flags & 0x08 != 0, flags & 0x04 != 0) {
                    (true, _, _) => Chroma::Monochrome,
                    (false, true, true) => Chroma::Yuv420,
                    (false, true, false) => Chroma::Yuv422,
                    (false, false, _) => Chroma::Yuv444,
                },
            ),
            ..Self::default()
        };
        let obus = record.get(4..).unwrap_or_default();
        Self {
            hdr_metadata: HdrMetadata::from_av1_obus(obus),
            ..Self::from_av1_obus(obus).or(header)
        }
    }

    pub fn from_vpcc(payload: &[u8]) -> Self {
        if payload.first() != Some(&1) {
            return Self::default();
        }
        let (Some(&packed), Some(&primaries), Some(&transfer), Some(&matrix)) = (
            payload.get(6),
            payload.get(7),
            payload.get(8),
            payload.get(9),
        ) else {
            return Self::default();
        };
        Self {
            bit_depth: Some(packed >> 4).filter(|depth| matches!(depth, 8 | 10 | 12)),
            chroma: match (packed >> 1) & 7 {
                0 | 1 => Some(Chroma::Yuv420),
                2 => Some(Chroma::Yuv422),
                3 => Some(Chroma::Yuv444),
                _ => None,
            },
            ..Self::with_codes(primaries, transfer, matrix, Some(packed & 1 != 0))
        }
    }

    fn from_mpeg_video(head: &[u8]) -> Self {
        let Some(info) = filmcraft_mpeg2v::probe(head) else {
            return Self::default();
        };
        let (primaries, transfer, matrix) = info.colour.unwrap_or((2, 2, 2));
        Self {
            bit_depth: Some(8),
            chroma: Some(match info.chroma {
                filmcraft_mpeg2v::ChromaFormat::Yuv420 => Chroma::Yuv420,
                filmcraft_mpeg2v::ChromaFormat::Yuv422 => Chroma::Yuv422,
                filmcraft_mpeg2v::ChromaFormat::Yuv444 => Chroma::Yuv444,
            }),
            ..Self::with_codes(primaries, transfer, matrix, Some(false))
        }
    }

    fn from_fourcc(codec: [u8; 4]) -> Self {
        let (bit_depth, chroma) = match &codec {
            b"apco" | b"apcs" | b"apcn" | b"apch" | b"v210" => (10, Chroma::Yuv422),
            b"ap4h" | b"ap4x" => (12, Chroma::Yuv444),
            b"vp08" => (8, Chroma::Yuv420),
            _ => return Self::default(),
        };
        Self {
            bit_depth: Some(bit_depth),
            chroma: Some(chroma),
            ..Self::default()
        }
    }

    pub fn of_track(path: &Path, track: &Track) -> Self {
        let children = super::h264::sample_entry(track)
            .and_then(|entry| entry.get(78..))
            .unwrap_or_default();
        let config = |kind: [u8; 4]| super::h264::child_box(children, kind);
        let coded = Self::coded(path, track);
        let declared = Self {
            hdr_metadata: HdrMetadata::from_sample_entry(children),
            ..config(*b"colr").map_or_else(Self::default, Self::from_colr)
        };
        let format = Self {
            full_range: coded.full_range.or(declared.full_range),
            ..declared.or(coded)
        }
        .or(track.container_format.unwrap_or_default());
        if format.hdr_metadata.is_complete() || format.hdr().is_none() {
            return format;
        }
        let sampled = match &track.codec {
            b"hvc1" | b"hev1" => Self::from_hevc_sample(&first_sample(path, track)).hdr_metadata,
            b"av01" => HdrMetadata::from_av1_obus(&first_sample(path, track)),
            _ => HdrMetadata::default(),
        };
        Self {
            hdr_metadata: format.hdr_metadata.or(sampled),
            ..format
        }
    }

    pub fn coded(path: &Path, track: &Track) -> Self {
        let children = super::h264::sample_entry(track)
            .and_then(|entry| entry.get(78..))
            .unwrap_or_default();
        let config = |kind: [u8; 4]| super::h264::child_box(children, kind);
        match &track.codec {
            b"avc1" | b"avc3" => config(*b"avcC")
                .map(Self::from_avcc)
                .filter(|format| *format != Self::default())
                .unwrap_or_else(|| Self::from_h264_sample(&first_sample(path, track))),
            b"hvc1" | b"hev1" => config(*b"hvcC")
                .map(Self::from_hvcc)
                .filter(|format| *format != Self::default())
                .unwrap_or_else(|| Self::from_hevc_sample(&first_sample(path, track))),
            b"av01" => {
                let stored = config(*b"av1C").map_or_else(Self::default, Self::from_av1c);
                if stored.primaries.is_some() || stored.full_range.is_some() {
                    stored
                } else {
                    Self::from_av1_obus(&first_sample(path, track)).or(stored)
                }
            }
            b"vp09" | b"vp08" => config(*b"vpcC")
                .map_or_else(Self::default, Self::from_vpcc)
                .or(Self::from_fourcc(track.codec)),
            b"mp4v"
                if config(*b"esds")
                    .and_then(super::codecs::esds_object_type)
                    .is_some_and(|object| matches!(object, 0x60..=0x6a)) =>
            {
                Self::from_mpeg_video(&first_sample(path, track))
            }
            codec if super::h264::is_mpeg12(*codec) => {
                Self::from_mpeg_video(&first_sample(path, track))
            }
            codec => Self::from_fourcc(*codec),
        }
    }

    fn signal(&self) -> [Option<u8>; 4] {
        [
            self.primaries,
            self.transfer,
            self.matrix,
            self.full_range.map(u8::from),
        ]
    }

    fn signal_text(&self) -> String {
        let name = |code: Option<u8>, names: fn(u8) -> Option<&'static str>| {
            code.and_then(names).unwrap_or("unspecified")
        };
        let range = match self.full_range {
            Some(true) => "pc",
            Some(false) => "tv",
            None => "unspecified",
        };
        format!(
            "primaries {}, transfer {}, matrix {}, range {}",
            name(self.primaries, primaries_name),
            name(self.transfer, transfer_name),
            name(self.matrix, matrix_name),
            range
        )
    }

    pub fn nclx(&self) -> Vec<u8> {
        let mut out = b"nclx".to_vec();
        for code in [self.primaries, self.transfer, self.matrix] {
            out.extend_from_slice(&u16::from(code.unwrap_or(2)).to_be_bytes());
        }
        out.push(u8::from(self.full_range.unwrap_or(false)) << 7);
        out
    }

    pub fn container_colr(&self, coded: &Self) -> Result<Option<Vec<u8>>, String> {
        if self.primaries.is_none() && self.transfer.is_none() && self.matrix.is_none() {
            return Ok(None);
        }
        let pairs: Vec<_> = self.signal().into_iter().zip(coded.signal()).collect();
        if pairs
            .iter()
            .any(|pair| matches!(pair, (Some(tagged), Some(stream)) if tagged != stream))
        {
            return Err(format!(
                "the video stream signals {} but the Matroska Colour element says {}; the copy keeps the stream's values",
                coded.signal_text(),
                self.signal_text()
            ));
        }
        if pairs
            .iter()
            .all(|(tagged, stream)| tagged.is_none() || stream.is_some())
        {
            return Ok(None);
        }
        Ok(Some(coded.or(*self).nclx()))
    }

    pub fn pixel_format(&self) -> Option<String> {
        let depth = self.bit_depth?;
        let base = match self.chroma? {
            Chroma::Monochrome => "gray",
            Chroma::Yuv420 => "yuv420p",
            Chroma::Yuv422 => "yuv422p",
            Chroma::Yuv444 if self.matrix == Some(0) => "gbrp",
            Chroma::Yuv444 => "yuv444p",
        };
        Some(if depth == 8 {
            base.to_owned()
        } else {
            format!("{base}{depth}le")
        })
    }

    pub fn hdr(&self) -> Option<&'static str> {
        match self.transfer? {
            16 => Some("pq"),
            18 => Some("hlg"),
            _ => None,
        }
    }

    pub fn fields(&self) -> Vec<(&'static str, Value)> {
        let named = |code: Option<u8>, names: fn(u8) -> Option<&'static str>| {
            code.and_then(names).map_or(Value::Null, |name| json!(name))
        };
        [
            (
                "pixel_format",
                self.pixel_format().map_or(Value::Null, Value::String),
            ),
            (
                "bit_depth",
                self.bit_depth.map_or(Value::Null, |depth| json!(depth)),
            ),
            (
                "chroma_subsampling",
                self.chroma
                    .map_or(Value::Null, |chroma| json!(chroma.subsampling())),
            ),
            ("color_primaries", named(self.primaries, primaries_name)),
            ("color_transfer", named(self.transfer, transfer_name)),
            ("color_matrix", named(self.matrix, matrix_name)),
            (
                "color_range",
                self.full_range
                    .map_or(Value::Null, |full| json!(if full { "pc" } else { "tv" })),
            ),
            ("hdr", self.hdr().map_or(Value::Null, |hdr| json!(hdr))),
        ]
        .into_iter()
        .chain(self.hdr_metadata.fields())
        .collect()
    }
}

fn first_sample(path: &Path, track: &Track) -> Vec<u8> {
    let Some(sample) = track
        .samples
        .iter()
        .find(|sample| sample.sync)
        .or_else(|| track.samples.first())
    else {
        return Vec::new();
    };
    let mut head = vec![0u8; sample.size.min(PEEK_LIMIT) as usize];
    let read = MediaReader::for_track(path, track).and_then(|mut file| {
        file.seek(SeekFrom::Start(sample.offset))?;
        file.read_exact(&mut head)
    });
    if read.is_err() {
        head.clear();
    }
    head
}
