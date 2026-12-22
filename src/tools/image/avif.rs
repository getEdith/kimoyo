use std::io::Read;

use av1oxide::avif::{AvifDecodeConfig, AvifPrepared};
use av1oxide::{BitDepth, Error};
use image::error::{DecodingError, ImageFormatHint, LimitError, LimitErrorKind};
use image::{ColorType, ImageDecoder, ImageError, ImageFormat, ImageResult, Limits};

use super::avif_color::{Planes, convert};

const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

pub struct AvifDecoder {
    prepared: AvifPrepared,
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
        let prepared =
            AvifPrepared::from_vec(bytes, &AvifDecodeConfig::default()).map_err(failed)?;
        Ok(Self {
            prepared,
            max_alloc: None,
        })
    }
}

impl ImageDecoder for AvifDecoder {
    fn dimensions(&self) -> (u32, u32) {
        let info = self.prepared.info();
        (info.width, info.height)
    }

    fn color_type(&self) -> ColorType {
        let info = self.prepared.info();
        match (info.bit_depth, info.has_alpha) {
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
        let held = self.prepared.held_bytes() as u64;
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
        let used = (self.prepared.raw_capacity() + buf.len()) as u64;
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
        let (chroma_width, chroma_height) = picture.chroma_dimensions();
        let planes = Planes {
            width: picture.width() as usize,
            height: picture.height() as usize,
            chroma_width: chroma_width as usize,
            chroma_height: chroma_height as usize,
            bits: match picture.bit_depth() {
                BitDepth::Eight => 8,
                BitDepth::Ten => 10,
                BitDepth::Twelve => 12,
            },
            layout: picture.chroma_format(),
            color: picture.color(),
            premultiplied: picture.premultiplied_alpha(),
            y: picture.y_plane(),
            u: picture.u_plane(),
            v: picture.v_plane(),
            alpha: picture.alpha_plane(),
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
        other => undecodable(other),
    }
}
