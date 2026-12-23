#![allow(unsafe_code)]

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::RgbImage;
use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CFURL};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataConsumer, CGDataProvider, CGImage,
    kCGColorSpaceDisplayP3, kCGColorSpaceSRGB,
};
use objc2_image_io::{
    CGImageDestination, kCGImagePropertyGIFDelayTime, kCGImagePropertyGIFDictionary,
    kCGImagePropertyGIFLoopCount,
};

use super::gif_writer::to_srgb;
use super::timeline::ColorSpace;
use super::timeline_gif::Gif;

pub(super) struct Writer {
    destination: CFRetained<CGImageDestination>,
    space: CFRetained<CGColorSpace>,
    convert: Option<ColorSpace>,
    frame: CFRetained<CFDictionary<CFString, CFType>>,
}

#[cfg(test)]
thread_local! {
    pub(super) static WITHOUT_CORE_MEDIA_709: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

fn native_space(color: ColorSpace) -> Option<CFRetained<CGColorSpace>> {
    match color {
        ColorSpace::Rec709 => {
            #[cfg(test)]
            if WITHOUT_CORE_MEDIA_709.get() {
                return None;
            }
            CGColorSpace::with_name(Some(&CFString::from_static_str(
                "kCGColorSpaceCoreMedia709",
            )))
        }
        ColorSpace::DisplayP3 => CGColorSpace::with_name(Some(unsafe { kCGColorSpaceDisplayP3 })),
    }
}

fn gif_dictionary(key: &CFString, value: &CFType) -> CFRetained<CFDictionary<CFString, CFType>> {
    let inner = CFDictionary::<CFString, CFType>::from_slices(&[key], &[value]);
    let inner: &CFType = &inner;
    CFDictionary::<CFString, CFType>::from_slices(
        &[unsafe { kCGImagePropertyGIFDictionary }],
        &[inner],
    )
}

impl Writer {
    pub(super) fn create(path: &Path, gif: &Gif, count: usize) -> Result<Self> {
        let url = CFURL::from_file_path(path)
            .with_context(|| format!("{} is not a file path", path.display()))?;
        let kind = CFString::from_static_str("com.compuserve.gif");
        let consumer = CGDataConsumer::with_url(Some(&url))
            .with_context(|| format!("Core Graphics cannot write to {}", path.display()))?;
        let destination =
            unsafe { CGImageDestination::with_data_consumer(&consumer, &kind, count, None) }
                .with_context(|| format!("ImageIO cannot write a GIF to {}", path.display()))?;
        let looping = gif_dictionary(
            unsafe { kCGImagePropertyGIFLoopCount },
            &CFNumber::new_i32(gif.loop_count() as i32),
        );
        unsafe { destination.set_properties(Some(looping.as_opaque())) };
        let (space, convert) = match native_space(gif.color) {
            Some(space) => (space, None),
            None => (
                CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
                    .context("Core Graphics has no colour space for the GIF frames")?,
                Some(gif.color),
            ),
        };
        let frame = gif_dictionary(
            unsafe { kCGImagePropertyGIFDelayTime },
            &CFNumber::new_f64(gif.delay()),
        );
        Ok(Self {
            destination,
            space,
            convert,
            frame,
        })
    }

    pub(super) fn add(&mut self, image: &RgbImage) -> Result<()> {
        let data = match self.convert {
            Some(color) => CFData::from_bytes(&to_srgb(image, color)),
            None => CFData::from_bytes(image.as_raw()),
        };
        let provider = CGDataProvider::with_cf_data(Some(&data))
            .context("Core Graphics cannot hold a frame")?;
        let (width, height) = (image.width() as usize, image.height() as usize);
        let picture = unsafe {
            CGImage::new(
                width,
                height,
                8,
                24,
                width * 3,
                Some(&self.space),
                CGBitmapInfo(0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
        .context("Core Graphics cannot make a picture of a GIF frame")?;
        unsafe {
            self.destination
                .add_image(&picture, Some(self.frame.as_opaque()));
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<()> {
        if !unsafe { self.destination.finalize() } {
            bail!("ImageIO could not finish the GIF");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_converted_to_srgb_where_the_rec709_colour_space_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        let gif = Gif {
            fps: 10,
            size: (8, 8),
            looping: true,
            color: ColorSpace::Rec709,
        };
        let grey = RgbImage::from_pixel(8, 8, image::Rgb([128; 3]));
        WITHOUT_CORE_MEDIA_709.set(true);
        let path = folder.path().join("fallback.gif");
        let mut writer = Writer::create(&path, &gif, 1).unwrap();
        WITHOUT_CORE_MEDIA_709.set(false);
        assert!(writer.convert.is_some());
        writer.add(&grey).unwrap();
        writer.finish().unwrap();
        let shown = image::open(&path).unwrap().to_rgb8();
        assert!(
            shown.as_raw().iter().all(|value| value.abs_diff(139) <= 1),
            "{:?}",
            shown.get_pixel(0, 0)
        );
    }
}
