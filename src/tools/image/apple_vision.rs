#![allow(unsafe_code)]

use std::ptr::{self, NonNull};
use std::sync::{Mutex, PoisonError};

use anyhow::{Result, anyhow};
use image::{GrayImage, Luma, RgbaImage};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol as _};
use objc2::{AnyThread as _, ClassType as _, sel};
use objc2_core_foundation::{CFRetained, CGRect};
use objc2_core_ml::MLCPUComputeDevice;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelFormatType_32BGRA, kCVPixelFormatType_OneComponent8,
    kCVPixelFormatType_OneComponent16Half, kCVPixelFormatType_OneComponent32Float,
};
use objc2_foundation::{NSArray, NSDictionary, NSString};
use objc2_vision::{
    VNDetectFaceRectanglesRequest, VNGenerateForegroundInstanceMaskRequest, VNImageOption,
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};

use super::vision::{Line, Rect};

static GATE: Mutex<()> = Mutex::new(());

fn serial<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    let _turn = GATE.lock().unwrap_or_else(PoisonError::into_inner);
    autoreleasepool(|_| work())
}

fn has_class(name: &std::ffi::CStr) -> bool {
    AnyClass::get(name).is_some()
}

pub fn require(feature: &str) -> Result<()> {
    if has_class(c"VNImageRequestHandler") {
        Ok(())
    } else {
        Err(crate::spec::unsupported(format!(
            "{feature} needs Apple's Vision framework, which this Mac does not provide"
        )))
    }
}

struct Locked<'a> {
    buffer: &'a CVPixelBuffer,
    flags: CVPixelBufferLockFlags,
}

impl<'a> Locked<'a> {
    fn new(buffer: &'a CVPixelBuffer, flags: CVPixelBufferLockFlags) -> Result<Self> {
        let status = unsafe { CVPixelBufferLockBaseAddress(buffer, flags) };
        if status != 0 {
            return Err(anyhow!("Vision could not lock an image buffer ({status})"));
        }
        Ok(Self { buffer, flags })
    }

    fn base(&self) -> Result<*mut u8> {
        let base = CVPixelBufferGetBaseAddress(self.buffer).cast::<u8>();
        if base.is_null() {
            Err(anyhow!("Vision returned an empty image buffer"))
        } else {
            Ok(base)
        }
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        unsafe {
            CVPixelBufferUnlockBaseAddress(self.buffer, self.flags);
        }
    }
}

fn pixel_buffer(image: &RgbaImage) -> Result<CFRetained<CVPixelBuffer>> {
    let (width, height) = image.dimensions();
    let mut raw = ptr::null_mut();
    let status = unsafe {
        CVPixelBufferCreate(
            None,
            width as usize,
            height as usize,
            kCVPixelFormatType_32BGRA,
            None,
            NonNull::from(&mut raw),
        )
    };
    if status != 0 {
        return Err(anyhow!(
            "could not allocate a {width}x{height} image for Vision ({status})"
        ));
    }
    let buffer = NonNull::new(raw)
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .ok_or_else(|| anyhow!("could not allocate a {width}x{height} image for Vision"))?;
    {
        let locked = Locked::new(&buffer, CVPixelBufferLockFlags::empty())?;
        let base = locked.base()?;
        let stride = CVPixelBufferGetBytesPerRow(&buffer);
        let row_bytes = width as usize * 4;
        if stride < row_bytes {
            return Err(anyhow!("Vision returned a malformed image buffer"));
        }
        for (y, source) in image.as_raw().chunks_exact(row_bytes).enumerate() {
            let row = unsafe { std::slice::from_raw_parts_mut(base.add(y * stride), row_bytes) };
            for (dst, src) in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(source.as_chunks::<4>().0)
            {
                *dst = [src[2], src[1], src[0], src[3]];
            }
        }
    }
    Ok(buffer)
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f32::from(bits & 0x03ff);
    match exponent {
        0 => sign * fraction * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
    }
}

fn unit_to_u8(value: f32) -> u8 {
    if value.is_nan() {
        0
    } else {
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    }
}

fn read_mask(buffer: &CVPixelBuffer) -> Result<GrayImage> {
    let width = CVPixelBufferGetWidth(buffer);
    let height = CVPixelBufferGetHeight(buffer);
    let format = CVPixelBufferGetPixelFormatType(buffer);
    let bytes_per_pixel = if format == kCVPixelFormatType_OneComponent8 {
        1
    } else if format == kCVPixelFormatType_OneComponent16Half {
        2
    } else if format == kCVPixelFormatType_OneComponent32Float {
        4
    } else {
        return Err(anyhow!(
            "Vision returned a subject mask in an unexpected pixel format ({format:#x})"
        ));
    };
    let locked = Locked::new(buffer, CVPixelBufferLockFlags::ReadOnly)?;
    let base = locked.base()?;
    let stride = CVPixelBufferGetBytesPerRow(buffer);
    if stride < width * bytes_per_pixel {
        return Err(anyhow!("Vision returned a malformed subject mask"));
    }
    let mut mask = GrayImage::new(width as u32, height as u32);
    for y in 0..height {
        let row =
            unsafe { std::slice::from_raw_parts(base.add(y * stride), width * bytes_per_pixel) };
        for (x, sample) in row.chunks_exact(bytes_per_pixel).enumerate() {
            let value = match sample {
                [byte] => *byte,
                [a, b] => unit_to_u8(half_to_f32(u16::from_ne_bytes([*a, *b]))),
                [a, b, c, d] => unit_to_u8(f32::from_ne_bytes([*a, *b, *c, *d])),
                _ => 0,
            };
            mask.put_pixel(x as u32, y as u32, Luma([value]));
        }
    }
    Ok(mask)
}

fn handler(buffer: &CVPixelBuffer) -> Retained<VNImageRequestHandler> {
    let options = NSDictionary::<VNImageOption, AnyObject>::new();
    unsafe {
        VNImageRequestHandler::initWithCVPixelBuffer_options(
            VNImageRequestHandler::alloc(),
            buffer,
            &options,
        )
    }
}

fn perform(handler: &VNImageRequestHandler, request: &VNRequest, what: &str) -> Result<()> {
    let requests = NSArray::from_slice(&[request]);
    handler
        .performRequests_error(&requests)
        .map_err(|error| anyhow!("{what} failed: {}", error.localizedDescription()))
}

fn rect(bounds: CGRect) -> Rect {
    Rect::from_bottom_left(
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.width,
        bounds.size.height,
    )
}

fn pin_to_cpu(request: &VNRequest) {
    if !request.respondsToSelector(sel!(supportedComputeStageDevicesAndReturnError:))
        || !has_class(c"MLCPUComputeDevice")
    {
        return;
    }
    let Ok(stages) = (unsafe { request.supportedComputeStageDevicesAndReturnError() }) else {
        return;
    };
    let (keys, devices) = stages.to_vecs();
    for (stage, choices) in keys.iter().zip(devices) {
        if let Some(cpu) = choices
            .iter()
            .find(|device| device.isKindOfClass(MLCPUComputeDevice::class()))
        {
            unsafe { request.setComputeDevice_forComputeStage(Some(&cpu), stage) };
        }
    }
}

fn text_request(
    level: VNRequestTextRecognitionLevel,
    correction: bool,
) -> Retained<VNRecognizeTextRequest> {
    let request = VNRecognizeTextRequest::new();
    pin_to_cpu(&request);
    request.setRecognitionLevel(level);
    request.setUsesLanguageCorrection(correction);
    request
}

pub fn recognize_text(
    image: &RgbaImage,
    language: Option<&str>,
    accurate: bool,
) -> Result<Vec<Line>> {
    serial(|| {
        let buffer = pixel_buffer(image)?;
        let level = if accurate {
            VNRequestTextRecognitionLevel::Accurate
        } else {
            VNRequestTextRecognitionLevel::Fast
        };
        let request = text_request(level, accurate);
        match language {
            Some(code) => {
                let languages = NSArray::from_retained_slice(&[NSString::from_str(code)]);
                request.setRecognitionLanguages(&languages);
            }
            None => {
                if request.respondsToSelector(sel!(setAutomaticallyDetectsLanguage:)) {
                    request.setAutomaticallyDetectsLanguage(true);
                }
            }
        }
        perform(&handler(&buffer), &request, "Text recognition")?;
        let mut lines = Vec::new();
        for observation in &request.results().unwrap_or_default() {
            let Some(candidate) = observation.topCandidates(1).firstObject() else {
                continue;
            };
            let text = candidate.string().to_string().trim().to_owned();
            if text.is_empty() {
                continue;
            }
            lines.push(Line {
                text,
                rect: rect(unsafe { observation.boundingBox() }),
                confidence: candidate.confidence(),
            });
        }
        Ok(lines)
    })
}

pub fn faces(image: &RgbaImage) -> Result<Vec<Rect>> {
    serial(|| {
        let buffer = pixel_buffer(image)?;
        let request = unsafe { VNDetectFaceRectanglesRequest::new() };
        perform(&handler(&buffer), &request, "Face detection")?;
        Ok(unsafe { request.results() }
            .unwrap_or_default()
            .iter()
            .map(|observation| rect(unsafe { observation.boundingBox() }))
            .collect())
    })
}

pub fn text_regions(image: &RgbaImage) -> Result<Vec<Rect>> {
    serial(|| {
        let buffer = pixel_buffer(image)?;
        let request = text_request(VNRequestTextRecognitionLevel::Fast, false);
        perform(&handler(&buffer), &request, "Text detection")?;
        Ok(request
            .results()
            .unwrap_or_default()
            .iter()
            .map(|observation| rect(unsafe { observation.boundingBox() }))
            .collect())
    })
}

pub fn subject_mask(image: &RgbaImage) -> Result<Option<GrayImage>> {
    if !has_class(c"VNGenerateForegroundInstanceMaskRequest") {
        return Err(crate::spec::unsupported(
            "Subject detection needs macOS 14 or later",
        ));
    }
    serial(|| {
        let buffer = pixel_buffer(image)?;
        let handler = handler(&buffer);
        let request = unsafe { VNGenerateForegroundInstanceMaskRequest::new() };
        perform(&handler, &request, "Subject detection")?;
        let Some(observation) =
            unsafe { request.results() }.and_then(|results| results.firstObject())
        else {
            return Ok(None);
        };
        let instances = unsafe { observation.allInstances() };
        if instances.count() == 0 {
            return Ok(None);
        }
        let scaled = unsafe {
            observation.generateScaledMaskForImageForInstances_fromRequestHandler_error(
                &instances, &handler,
            )
        }
        .map_err(|error| anyhow!("Subject detection failed: {}", error.localizedDescription()))?;
        read_mask(&scaled).map(Some)
    })
}
