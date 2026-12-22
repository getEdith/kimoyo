#![allow(unsafe_code)]

use std::path::Path;

use anyhow::{Context, Result, bail};
use image::RgbImage;
use objc2_core_foundation::{CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CFURL};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage,
    kCGColorSpaceCoreMedia709, kCGColorSpaceDisplayP3,
};
use objc2_image_io::{
    CGImageDestination, kCGImagePropertyGIFDelayTime, kCGImagePropertyGIFDictionary,
    kCGImagePropertyGIFLoopCount,
};

use super::timeline::ColorSpace;
use super::timeline_gif::Gif;

pub(super) struct Writer {
    destination: CFRetained<CGImageDestination>,
    space: CFRetained<CGColorSpace>,
    frame: CFRetained<CFDictionary<CFString, CFType>>,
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
        let destination = unsafe { CGImageDestination::with_url(&url, &kind, count, None) }
            .with_context(|| format!("ImageIO cannot write a GIF to {}", path.display()))?;
        let looping = gif_dictionary(
            unsafe { kCGImagePropertyGIFLoopCount },
            &CFNumber::new_i32(gif.loop_count() as i32),
        );
        unsafe { destination.set_properties(Some(looping.as_opaque())) };
        let name = match gif.color {
            ColorSpace::Rec709 => unsafe { kCGColorSpaceCoreMedia709 },
            ColorSpace::DisplayP3 => unsafe { kCGColorSpaceDisplayP3 },
        };
        let space = CGColorSpace::with_name(Some(name))
            .context("Core Graphics has no colour space for the GIF frames")?;
        let frame = gif_dictionary(
            unsafe { kCGImagePropertyGIFDelayTime },
            &CFNumber::new_f64(gif.delay()),
        );
        Ok(Self {
            destination,
            space,
            frame,
        })
    }

    pub(super) fn add(&mut self, image: &RgbImage) -> Result<()> {
        let data = CFData::from_bytes(image.as_raw());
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
