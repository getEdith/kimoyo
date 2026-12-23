#![allow(unsafe_code)]

use std::ptr;

use anyhow::{Context as _, Result, anyhow};
use image::{DynamicImage, RgbImage, RgbaImage};
use img_parts::ImageEXIF as _;
use img_parts::jpeg::Jpeg;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType,
    CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGContext,
    CGDataProvider, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageDestinationLossyCompressionQuality,
    kCGImagePropertyExifDictionary, kCGImagePropertyGPSDictionary, kCGImagePropertyIPTCDictionary,
    kCGImagePropertyOrientation, kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
    kCGImagePropertyTIFFDictionary, kCGImagePropertyTIFFOrientation,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
    kCGImageSourceThumbnailMaxPixelSize,
};

use crate::tools::MAX_DECODE_BYTES;

type Properties = CFDictionary<CFString, CFType>;

fn srgb() -> Result<CFRetained<CGColorSpace>> {
    CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).context("sRGB is unavailable")
}

fn source(bytes: &[u8]) -> Result<CFRetained<CGImageSource>> {
    let data = CFData::from_bytes(bytes);
    let source = unsafe { CGImageSource::with_data(&data, None) }
        .context("ImageIO does not recognize the file")?;
    if unsafe { source.count() } == 0 {
        return Err(anyhow!("ImageIO found no image in the file"));
    }
    Ok(source)
}

fn properties(source: &CGImageSource) -> Option<CFRetained<Properties>> {
    let raw = unsafe { source.properties_at_index(0, None) }?;
    Some(unsafe { CFRetained::cast_unchecked::<Properties>(raw) })
}

fn number(properties: &Properties, key: &CFString) -> Option<i64> {
    properties.get(key)?.downcast::<CFNumber>().ok()?.as_i64()
}

pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    autoreleasepool(|_| {
        let source = source(bytes)?;
        let known = properties(&source);
        let side = |key| {
            known
                .as_deref()
                .and_then(|properties| number(properties, key))
                .filter(|side| *side > 0)
        };
        let size = unsafe { side(kCGImagePropertyPixelWidth) }
            .zip(unsafe { side(kCGImagePropertyPixelHeight) });
        if let Some((width, height)) = size {
            within_budget(width as u64, height as u64)?;
        }
        let picture = size
            .and_then(|(width, height)| upright(&source, width.max(height)))
            .or_else(|| unsafe { source.image_at_index(0, None) })
            .context("ImageIO could not read the picture")?;
        pixels(&picture)
    })
}

fn within_budget(width: u64, height: u64) -> Result<()> {
    if width.saturating_mul(height).saturating_mul(4) > MAX_DECODE_BYTES {
        return Err(anyhow!("the picture is too large to decode"));
    }
    Ok(())
}

fn upright(source: &CGImageSource, longest: i64) -> Option<CFRetained<CGImage>> {
    let yes = CFBoolean::new(true);
    let limit = CFNumber::new_i64(longest);
    let options = CFDictionary::<CFString, CFType>::from_slices(
        &[
            unsafe { kCGImageSourceCreateThumbnailFromImageAlways },
            unsafe { kCGImageSourceCreateThumbnailWithTransform },
            unsafe { kCGImageSourceThumbnailMaxPixelSize },
        ],
        &[yes.as_ref(), yes.as_ref(), limit.as_ref()],
    );
    unsafe { source.thumbnail_at_index(0, Some(options.as_opaque())) }
}

fn pixels(picture: &CGImage) -> Result<DynamicImage> {
    let width = CGImage::width(Some(picture));
    let height = CGImage::height(Some(picture));
    within_budget(width as u64, height as u64)?;
    let mut data = vec![0u8; width * height * 4];
    let space = srgb()?;
    {
        let context = unsafe {
            CGBitmapContextCreate(
                data.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                Some(&space),
                CGImageAlphaInfo::PremultipliedLast.0,
            )
        }
        .context("not enough memory to read the picture")?;
        let bounds = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(width as f64, height as f64),
        );
        CGContext::draw_image(Some(&context), bounds, Some(picture));
    }
    let mut opaque = true;
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 255 {
            continue;
        }
        opaque = false;
        for channel in &mut pixel[..3] {
            let straight = (u32::from(*channel) * 255 + alpha / 2).checked_div(alpha);
            *channel = straight.unwrap_or(0).min(255) as u8;
        }
    }
    let image = RgbaImage::from_raw(width as u32, height as u32, data)
        .context("the picture has an unexpected size")?;
    let image = DynamicImage::ImageRgba8(image);
    Ok(if opaque {
        DynamicImage::ImageRgb8(image.into_rgb8())
    } else {
        image
    })
}

fn picture(image: &DynamicImage) -> Result<CFRetained<CGImage>> {
    let rgb: RgbImage;
    let rgba: RgbaImage;
    let (data, channels, alpha) = if image.color().has_alpha() {
        rgba = image.to_rgba8();
        (rgba.as_raw(), 4, CGImageAlphaInfo::Last)
    } else {
        rgb = image.to_rgb8();
        (rgb.as_raw(), 3, CGImageAlphaInfo::None)
    };
    let (width, height) = (image.width() as usize, image.height() as usize);
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(data)))
        .context("not enough memory to write the picture")?;
    let space = srgb()?;
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            8 * channels,
            width * channels,
            Some(&space),
            CGBitmapInfo(alpha.0),
            Some(&provider),
            ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
    .context("the picture could not be prepared for writing")
}

fn carried(bytes: &[u8]) -> Vec<(&'static CFString, CFRetained<CFType>)> {
    let Some(known) = source(bytes).ok().and_then(|source| properties(&source)) else {
        return Vec::new();
    };
    let one = CFNumber::new_i64(1);
    let tiff = unsafe { kCGImagePropertyTIFFDictionary };
    let mut kept: Vec<(&'static CFString, CFRetained<CFType>)> = unsafe {
        [
            kCGImagePropertyExifDictionary,
            kCGImagePropertyGPSDictionary,
            kCGImagePropertyIPTCDictionary,
        ]
    }
    .into_iter()
    .filter_map(|key| known.get(key).map(|value| (key, value)))
    .collect();
    if let Some(fields) = known
        .get(tiff)
        .and_then(|value| value.downcast::<CFDictionary>().ok())
    {
        let fields = unsafe { CFRetained::cast_unchecked::<Properties>(fields) };
        let (mut names, mut values) = fields.to_vecs();
        let orientation = unsafe { kCGImagePropertyTIFFOrientation };
        if let Some(at) = names.iter().position(|name| **name == *orientation) {
            drop(names.remove(at));
            drop(values.remove(at));
        }
        let names: Vec<&CFString> = names.iter().map(|name| &**name).collect();
        let values: Vec<&CFType> = values.iter().map(|value| &**value).collect();
        let upright = CFDictionary::<CFString, CFType>::from_slices(&names, &values);
        kept.push((tiff, unsafe {
            CFRetained::cast_unchecked::<CFType>(upright)
        }));
    }
    if !kept.is_empty() {
        kept.push((unsafe { kCGImagePropertyOrientation }, one.into()));
    }
    kept
}

pub fn encode(
    image: &DynamicImage,
    kind: &'static str,
    quality: u8,
    metadata: Option<&[u8]>,
) -> Result<Vec<u8>> {
    autoreleasepool(|_| {
        let picture = picture(image)?;
        let data = CFMutableData::new(None, 0).context("not enough memory to write the picture")?;
        let destination = unsafe {
            CGImageDestination::with_data(&data, &CFString::from_static_str(kind), 1, None)
        }
        .with_context(|| format!("this Mac cannot write {kind} files"))?;
        let quality = CFNumber::new_f64(f64::from(quality.clamp(1, 100)) / 100.0);
        let mut entries = metadata.map(carried).unwrap_or_default();
        entries.push((
            unsafe { kCGImageDestinationLossyCompressionQuality },
            quality.into(),
        ));
        let keys: Vec<&CFString> = entries.iter().map(|(key, _)| *key).collect();
        let values: Vec<&CFType> = entries.iter().map(|(_, value)| &**value).collect();
        let options = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
        unsafe { destination.add_image(&picture, Some(options.as_opaque())) };
        if unsafe { destination.finalize() } {
            Ok(data.to_vec())
        } else {
            Err(anyhow!("ImageIO could not write the picture"))
        }
    })
}

pub fn exif(bytes: &[u8]) -> Option<Vec<u8>> {
    let pixel = DynamicImage::ImageRgb8(RgbImage::new(8, 8));
    let holder = encode(&pixel, "public.jpeg", 90, Some(bytes)).ok()?;
    Jpeg::from_bytes(holder.into())
        .ok()?
        .exif()
        .map(|exif| exif.to_vec())
}
