use std::path::Path;

use anyhow::Result;

use super::animation;
use super::common::{Encoding, Format, detect, encode, invalid, load, resize_to_fit};

pub struct Fitted {
    pub bytes: u64,
    pub quality: Option<u8>,
    pub fits: bool,
    pub width: u32,
    pub height: u32,
    pub format: &'static str,
}

pub struct Budget<'a> {
    pub max_bytes: u64,
    pub min_quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub format: Option<&'a str>,
}

pub fn frame_count(path: &Path) -> Result<usize> {
    animation::frame_count(path, detect(path)?)
}

pub fn compress_to_size(input: &Path, output: &Path, budget: &Budget<'_>) -> Result<Fitted> {
    if budget.min_quality == 0 || budget.min_quality > 100 {
        return Err(invalid("`min_quality` must be between 1 and 100"));
    }
    let detected = detect(input)?;
    let format = match budget.format {
        Some(name) => Format::from_name(name)
            .filter(|format| {
                matches!(
                    format,
                    Format::Jpeg | Format::Png | Format::Webp | Format::Avif | Format::Heic
                )
            })
            .ok_or_else(|| {
                invalid(format!(
                    "cannot compress to `{name}`; use jpeg, png, webp, avif or heic"
                ))
            })?,
        None => match detected {
            Format::Jpeg | Format::Png | Format::Webp | Format::Avif | Format::Heic => detected,
            _ => Format::Png,
        },
    };
    let mut image = load(input)?;
    if budget.max_width.is_some() || budget.max_height.is_some() {
        image = resize_to_fit(
            &image,
            budget.max_width.unwrap_or(u32::MAX),
            budget.max_height.unwrap_or(u32::MAX),
        );
    }
    let at = |quality: Option<u8>| {
        encode(
            &image,
            format,
            Encoding {
                quality,
                best: true,
                ..Encoding::default()
            },
        )
    };
    let (bytes, quality) = if matches!(format, Format::Jpeg | Format::Avif | Format::Heic) {
        let (mut low, mut high) = (budget.min_quality, 100u8);
        let mut best = None;
        while low <= high {
            let middle = low + (high - low) / 2;
            let encoded = at(Some(middle))?;
            if encoded.len() as u64 <= budget.max_bytes {
                best = Some((encoded, middle));
                low = middle + 1;
            } else if middle == budget.min_quality {
                break;
            } else {
                high = middle - 1;
            }
        }
        match best {
            Some((encoded, quality)) => (encoded, Some(quality)),
            None => (at(Some(budget.min_quality))?, Some(budget.min_quality)),
        }
    } else {
        (at(None)?, None)
    };
    crate::output::write(output, &bytes)?;
    Ok(Fitted {
        bytes: bytes.len() as u64,
        quality,
        fits: bytes.len() as u64 <= budget.max_bytes,
        width: image.width(),
        height: image.height(),
        format: format.ext(),
    })
}
