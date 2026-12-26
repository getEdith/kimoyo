use std::io::Read;

use av1oxide::avif::{AvifDecodeConfig, AvifPlane, AvifPrepared, parse_info_with};
use av1oxide::{BitDepth, Error};
use image::error::{DecodingError, ImageFormatHint, LimitError, LimitErrorKind};
use image::{ColorType, ImageDecoder, ImageError, ImageFormat, ImageResult, Limits};

use super::avif_color::{Planes, convert};
use super::avif_meta::separate_alpha;
use crate::tools::media::av1_trouble;

const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

struct OtherDepthAlpha {
    prepared: AvifPrepared,
    premultiplied: bool,
}

enum Samples {
    Narrow(Vec<u8>),
    Wide(Vec<u16>),
}

impl Samples {
    fn plane(&self) -> AvifPlane<'_> {
        match self {
            Self::Narrow(samples) => AvifPlane::U8(samples),
            Self::Wide(samples) => AvifPlane::U16(samples),
        }
    }
}

pub struct AvifDecoder {
    prepared: AvifPrepared,
    alpha: Option<OtherDepthAlpha>,
    max_alloc: Option<u64>,
}

impl AvifDecoder {
    pub fn has_profile(&self) -> bool {
        self.prepared.info().icc_profile.is_some()
    }

    pub fn new(reader: impl Read) -> ImageResult<Self> {
        let mut bytes = Vec::new();
        reader.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(out_of_memory());
        }
        let config = AvifDecodeConfig::default();
        if matches!(parse_info_with(&bytes, &config), Err(Error::InvalidData(_)))
            && let Some(decoder) = Self::with_other_depth_alpha(&bytes, &config)
        {
            return Ok(decoder);
        }
        let prepared = AvifPrepared::from_vec(bytes, &config).map_err(failed)?;
        Ok(Self {
            prepared,
            alpha: None,
            max_alloc: None,
        })
    }

    fn with_other_depth_alpha(bytes: &[u8], config: &AvifDecodeConfig) -> Option<Self> {
        let parts = separate_alpha(bytes).ok()??;
        let color = AvifPrepared::from_vec(parts.color, config).ok()?;
        let alpha = AvifPrepared::from_vec(parts.alpha, config).ok()?;
        let (picture, mask) = (color.info(), alpha.info());
        let same_size = (picture.width, picture.height) == (mask.width, mask.height);
        if !same_size || picture.bit_depth == mask.bit_depth {
            return None;
        }
        Some(Self {
            prepared: color,
            alpha: Some(OtherDepthAlpha {
                prepared: alpha,
                premultiplied: parts.premultiplied,
            }),
            max_alloc: None,
        })
    }

    fn has_alpha(&self) -> bool {
        self.alpha.is_some() || self.prepared.info().has_alpha
    }
}

impl ImageDecoder for AvifDecoder {
    fn dimensions(&self) -> (u32, u32) {
        let info = self.prepared.info();
        (info.width, info.height)
    }

    fn color_type(&self) -> ColorType {
        let info = self.prepared.info();
        match (info.bit_depth, self.has_alpha()) {
            (BitDepth::Eight, false) => ColorType::Rgb8,
            (BitDepth::Eight, true) => ColorType::Rgba8,
            (_, false) => ColorType::Rgb16,
            (_, true) => ColorType::Rgba16,
        }
    }

    fn icc_profile(&mut self) -> ImageResult<Option<Vec<u8>>> {
        let info = self.prepared.info();
        Ok(info.icc_profile.clone().or_else(|| {
            super::profile::from_tags(
                info.color.color_primaries,
                info.color.transfer_characteristics,
            )
        }))
    }

    fn exif_metadata(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self.prepared.info().exif.clone())
    }

    fn xmp_metadata(&mut self) -> ImageResult<Option<Vec<u8>>> {
        Ok(self.prepared.info().xmp.clone())
    }

    fn set_limits(&mut self, limits: Limits) -> ImageResult<()> {
        limits.check_support(&image::LimitSupport::default())?;
        let (width, height) = self.dimensions();
        limits.check_dimensions(width, height)?;
        let alpha_held = self
            .alpha
            .as_ref()
            .map_or(0, |alpha| alpha.prepared.held_bytes());
        let held = (self.prepared.held_bytes() + alpha_held) as u64;
        if limits
            .max_alloc
            .is_some_and(|most| self.total_bytes().saturating_add(held) > most)
        {
            return Err(out_of_memory());
        }
        self.max_alloc = limits.max_alloc;
        Ok(())
    }

    fn read_image(self, buf: &mut [u8]) -> ImageResult<()> {
        let color_type = self.color_type();
        let size = self.dimensions();
        let alpha_held = self
            .alpha
            .as_ref()
            .map_or(0, |alpha| alpha.prepared.raw_capacity());
        let used = (self.prepared.raw_capacity() + alpha_held + buf.len()) as u64;
        let allocation_limit = match self.max_alloc {
            Some(most) => {
                let left = most.checked_sub(used).ok_or_else(out_of_memory)?;
                Some(usize::try_from(left).unwrap_or(usize::MAX))
            }
            None => None,
        };
        let picture = self
            .prepared
            .decode_with(&AvifDecodeConfig {
                allocation_limit,
                ..AvifDecodeConfig::default()
            })
            .map_err(failed)?;
        let bits = bits_of(picture.bit_depth());
        let mut premultiplied = picture.premultiplied_alpha();
        let mut alpha = None;
        if let Some(other) = self.alpha {
            let wide = usize::from(bits > 8) + 1;
            let planes = [picture.y_plane(), picture.u_plane(), picture.v_plane()];
            let taken: usize = planes.iter().map(|plane| plane.len() * wide).sum();
            let mask = other
                .prepared
                .decode_with(&AvifDecodeConfig {
                    allocation_limit: allocation_limit.map(|left| left.saturating_sub(taken)),
                    ..AvifDecodeConfig::default()
                })
                .map_err(failed)?;
            if (mask.width(), mask.height()) != size {
                return Err(undecodable("the transparency has a different size"));
            }
            alpha = Some(rescale(mask.y_plane(), bits_of(mask.bit_depth()), bits));
            premultiplied = other.premultiplied;
        }
        let (chroma_width, chroma_height) = picture.chroma_dimensions();
        let planes = Planes {
            width: picture.width() as usize,
            height: picture.height() as usize,
            chroma_width: chroma_width as usize,
            chroma_height: chroma_height as usize,
            bits,
            layout: picture.chroma_format(),
            color: picture.color(),
            premultiplied,
            y: picture.y_plane(),
            u: picture.u_plane(),
            v: picture.v_plane(),
            alpha: alpha.as_ref().map(Samples::plane).or(picture.alpha_plane()),
        };
        if (picture.width(), picture.height()) != size
            || planes.channels() != usize::from(color_type.channel_count())
        {
            return Err(undecodable("the picture does not match its header"));
        }
        convert(&planes, buf).map_err(undecodable)
    }

    fn read_image_boxed(self: Box<Self>, buf: &mut [u8]) -> ImageResult<()> {
        (*self).read_image(buf)
    }
}

const fn bits_of(depth: BitDepth) -> u32 {
    match depth {
        BitDepth::Eight => 8,
        BitDepth::Ten => 10,
        BitDepth::Twelve => 12,
    }
}

fn rescale(plane: AvifPlane<'_>, from: u32, to: u32) -> Samples {
    let (old, new) = ((1u32 << from) - 1, (1u32 << to) - 1);
    let scaled = |value: u32| (value.min(old) * new + old / 2) / old;
    let values: Vec<u16> = match plane {
        AvifPlane::U8(samples) => samples.iter().map(|&v| scaled(v.into()) as u16).collect(),
        AvifPlane::U16(samples) => samples.iter().map(|&v| scaled(v.into()) as u16).collect(),
    };
    if to == 8 {
        Samples::Narrow(values.into_iter().map(|value| value as u8).collect())
    } else {
        Samples::Wide(values)
    }
}

fn out_of_memory() -> ImageError {
    ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
}

fn undecodable(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Exact(ImageFormat::Avif),
        error,
    ))
}

fn failed(error: Error) -> ImageError {
    match error {
        Error::BudgetExceeded { .. } | Error::AllocationFailed { .. } => out_of_memory(),
        Error::SizeOverflow { .. } => {
            ImageError::Limits(LimitError::from_kind(LimitErrorKind::DimensionError))
        }
        other => undecodable(av1_trouble(&other)),
    }
}
