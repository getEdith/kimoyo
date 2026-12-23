#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::OnceLock;

use anyhow::{Context, Result, ensure};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{ClassType, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_image::{
    CIColor, CIContext, CIContextOption, CIFilter, CIImage, CIVector, kCIContextCacheIntermediates,
    kCIContextWorkingColorSpace, kCIFormatRGBAf,
};
use objc2_foundation::{NSData, NSDictionary, NSNull, NSNumber, ns_string};

const BELOW_HALF_FLOAT: u32 = (1 << 13) - 1;
const SMALLEST_HALF_FLOAT: f32 = 1.0 / 16_777_216.0;

fn down_to_half_float(value: f32) -> f32 {
    let whole = (value / SMALLEST_HALF_FLOAT).floor() * SMALLEST_HALF_FLOAT;
    f32::from_bits(whole.to_bits() & !BELOW_HALF_FLOAT)
}

fn context() -> Option<&'static CIContext> {
    static CONTEXT: OnceLock<Option<Retained<CIContext>>> = OnceLock::new();
    CONTEXT
        .get_or_init(|| {
            let (unmatched, uncached) = (NSNull::null(), NSNumber::new_bool(false));
            let values: [&AnyObject; 2] = [&unmatched, &uncached];
            unsafe {
                let keys = [kCIContextWorkingColorSpace, kCIContextCacheIntermediates];
                let options: Retained<NSDictionary<CIContextOption, AnyObject>> =
                    NSDictionary::from_slices(&keys, &values);
                msg_send![CIContext::class(), contextWithOptions: &*options]
            }
        })
        .as_deref()
}

pub(super) fn blur(
    pixels: &mut [[f32; 4]],
    (width, height): (usize, usize),
    sigma: f64,
) -> Result<()> {
    ensure!(
        pixels.len() == width * height,
        "the picture to blur is not {width}x{height}"
    );
    let shown = area((width, height), 0.0);
    autoreleasepool(|_| {
        let blurred = unsafe {
            let data =
                NSData::dataWithBytes_length(pixels.as_ptr().cast::<c_void>(), size_of_val(pixels));
            CIImage::imageWithBitmapData_bytesPerRow_size_format_colorSpace(
                &data,
                width * size_of::<[f32; 4]>(),
                shown.size,
                kCIFormatRGBAf,
                None,
            )
            .imageByClampingToExtent()
            .imageByApplyingGaussianBlurWithSigma(sigma)
        };
        render(&blurred, shown, pixels)
    })
}

fn area((width, height): (usize, usize), below: f64) -> CGRect {
    CGRect::new(
        CGPoint::new(0.0, -below),
        CGSize::new(width as f64, height as f64),
    )
}

fn alpha(image: &CIImage, size: (usize, usize), below: f64) -> Result<Vec<f32>> {
    let mut out = vec![[0.0; 4]; size.0 * size.1];
    render(image, area(size, below), &mut out)?;
    Ok(out.iter().map(|pixel| pixel[3]).collect())
}

fn shape(rect: CGRect, radius: f64) -> Result<Retained<CIImage>> {
    unsafe {
        let (extent, radius) = (CIVector::vectorWithCGRect(rect), NSNumber::new_f64(radius));
        let white = CIColor::whiteColor();
        let keys = [
            ns_string!("inputExtent"),
            ns_string!("inputRadius"),
            ns_string!("inputColor"),
        ];
        let values: [&AnyObject; 3] = [&extent, &radius, &white];
        CIFilter::filterWithName_withInputParameters(
            ns_string!("CIRoundedRectangleGenerator"),
            Some(&NSDictionary::from_slices(&keys, &values)),
        )
        .and_then(|filter| filter.outputImage())
    }
    .context("Core Image cannot draw rounded rectangles")
}

pub(super) fn rounded(rect: CGRect, radius: f64, size: (usize, usize)) -> Result<Vec<f32>> {
    let mask = autoreleasepool(|_| alpha(&*shape(rect, radius)?, size, 0.0))?;
    Ok(mask.into_iter().map(down_to_half_float).collect())
}

pub(super) fn shadow(
    rect: CGRect,
    radius: f64,
    (opacity, sigma): (f64, f64),
    size: (usize, usize),
    below: f64,
) -> Result<Vec<f32>> {
    autoreleasepool(|_| {
        let shape = shape(rect, radius)?;
        let blurred = unsafe {
            let clear = CIVector::vectorWithX_Y_Z_W(0.0, 0.0, 0.0, 0.0);
            let faded = CIVector::vectorWithX_Y_Z_W(0.0, 0.0, 0.0, opacity);
            let keys = [
                ns_string!("inputRVector"),
                ns_string!("inputGVector"),
                ns_string!("inputBVector"),
                ns_string!("inputAVector"),
            ];
            let values: [&AnyObject; 4] = [&clear, &clear, &clear, &faded];
            shape
                .imageByInsertingIntermediate()
                .imageByApplyingFilter_withInputParameters(
                    ns_string!("CIColorMatrix"),
                    &NSDictionary::from_slices(&keys, &values),
                )
                .imageByApplyingGaussianBlurWithSigma(sigma)
        };
        alpha(&blurred, size, below)
    })
}

fn render(image: &CIImage, shown: CGRect, out: &mut [[f32; 4]]) -> Result<()> {
    let context = context().context("Core Image is not available")?;
    let stride = shown.size.width as usize * size_of::<[f32; 4]>();
    out.fill([f32::NAN; 4]);
    unsafe {
        context.render_toBitmap_rowBytes_bounds_format_colorSpace(
            image,
            NonNull::from(&mut *out).cast::<c_void>(),
            stride as isize,
            shown,
            kCIFormatRGBAf,
            None,
        );
    }
    ensure!(
        out.iter().all(|pixel| !pixel[3].is_nan()),
        "Core Image could not draw a {}x{} picture",
        shown.size.width,
        shown.size.height
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};

    use super::{blur, down_to_half_float, rounded};

    #[test]
    fn a_rounded_rectangle_is_solid_inside_and_cut_at_the_corners() {
        let rect = CGRect::new(CGPoint::new(4.0, 2.0), CGSize::new(40.0, 20.0));
        let mask = rounded(rect, 6.0, (48, 24)).unwrap();
        assert_eq!(mask[12 * 48 + 24], 1.0);
        assert_eq!(mask[2 * 48 + 4], 0.0);
        assert_eq!(mask[24], 0.0);
        assert!(mask[2 * 48 + 24] > 0.999);
    }

    #[test]
    fn a_blur_spreads_one_bright_line_evenly() {
        let size = (64, 32);
        let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; size.0 * size.1];
        for row in pixels.chunks_mut(size.0) {
            row[32] = [1.0; 4];
        }
        blur(&mut pixels, size, 1.0).unwrap();
        let row = &pixels[16 * size.0..17 * size.0];
        assert!((row[32][0] - 0.383).abs() < 0.002, "{:?}", row[32]);
        assert!((row[31][0] - row[33][0]).abs() < 1e-3);
        assert!(row[28][0] < 1e-3 && (row[28][3] - 1.0).abs() < 2e-3);
    }

    #[test]
    fn half_floats_round_toward_zero() {
        assert_eq!(down_to_half_float(1.0), 1.0);
        assert_eq!(down_to_half_float(0.999_99), 2047.0 / 2048.0);
        assert_eq!(down_to_half_float(0.0), 0.0);
        assert_eq!(down_to_half_float(2.95e-6), 49.0 / 16_777_216.0);
    }

    #[test]
    fn a_frame_of_the_wrong_size_is_refused() {
        let error = blur(&mut [[0.0; 4]; 6], (4, 2), 1.0).unwrap_err();
        assert!(error.to_string().contains("4x2"), "{error}");
    }
}
