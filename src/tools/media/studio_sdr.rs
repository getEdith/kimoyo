#![allow(unsafe_code)]

use std::sync::OnceLock;

use anyhow::Result;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_core_video::{
    CVAttachmentMode, CVColorPrimariesGetStringForIntegerCodePoint, CVPixelBuffer,
    CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockFlags,
    CVTransferFunctionGetStringForIntegerCodePoint, CVYCbCrMatrixGetStringForIntegerCodePoint,
    kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferColorPrimariesKey,
    kCVImageBufferContentLightLevelInfoKey, kCVImageBufferMasteringDisplayColorVolumeKey,
    kCVImageBufferTransferFunction_ITU_R_709_2, kCVImageBufferTransferFunctionKey,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2, kCVImageBufferYCbCrMatrixKey,
    kCVPixelFormatType_444YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
};
use objc2_video_toolbox::VTPixelTransferSession;

use super::h264::Signal;
use super::picture_format::HdrMetadata;
use super::vt_transfer::{buffer, locked, session};
use super::wide_picture::{Subsampling, WidePicture};

const DEPTH: u8 = 10;
const SHIFT: u32 = 16 - DEPTH as u32;

static UNAVAILABLE: OnceLock<String> = OnceLock::new();

pub(super) fn unavailable() -> Option<&'static str> {
    UNAVAILABLE.get().map(String::as_str)
}

pub(super) struct StudioSdr {
    session: CFRetained<VTPixelTransferSession>,
    tags: Vec<(&'static CFString, CFRetained<CFType>)>,
    source_format: u32,
}

fn source_tags(signal: Signal, hdr: HdrMetadata) -> Vec<(&'static CFString, CFRetained<CFType>)> {
    let mut tags: Vec<(&'static CFString, CFRetained<CFType>)> = Vec::new();
    if let Some(name) = CVColorPrimariesGetStringForIntegerCodePoint(i32::from(signal.primaries)) {
        tags.push((unsafe { kCVImageBufferColorPrimariesKey }, name.into()));
    }
    if let Some(name) = CVTransferFunctionGetStringForIntegerCodePoint(i32::from(signal.transfer)) {
        tags.push((unsafe { kCVImageBufferTransferFunctionKey }, name.into()));
    }
    if let Some(name) = CVYCbCrMatrixGetStringForIntegerCodePoint(i32::from(signal.matrix)) {
        tags.push((unsafe { kCVImageBufferYCbCrMatrixKey }, name.into()));
    }
    if let Some(mastering) = hdr.mastering {
        tags.push((
            unsafe { kCVImageBufferMasteringDisplayColorVolumeKey },
            CFData::from_bytes(&mastering.st2086()).into(),
        ));
    }
    if let Some(light) = hdr.light {
        tags.push((
            unsafe { kCVImageBufferContentLightLevelInfoKey },
            CFData::from_bytes(&light.bytes()).into(),
        ));
    }
    tags
}

fn plane(
    buffer: &CVPixelBuffer,
    index: usize,
    samples: usize,
) -> Result<(*mut u16, usize), String> {
    let base = CVPixelBufferGetBaseAddressOfPlane(buffer, index).cast::<u16>();
    let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, index) / 2;
    if base.is_null() || stride < samples {
        return Err("a 4:4:4 picture buffer had no usable memory".to_owned());
    }
    Ok((base, stride))
}

fn cosited(plane: &[u16], (width, height): (usize, usize), x: usize, y: usize) -> u16 {
    let column = x / 2;
    let next = (column + x % 2).min(width - 1);
    let near = (y / 2).min(height - 1);
    let far = if y.is_multiple_of(2) {
        near.saturating_sub(1)
    } else {
        (near + 1).min(height - 1)
    };
    let pair =
        |row: usize| u32::from(plane[row * width + column]) + u32::from(plane[row * width + next]);
    ((3 * pair(near) + pair(far) + 4) / 8) as u16
}

impl StudioSdr {
    pub(super) fn open(signal: Signal, hdr: HdrMetadata) -> Option<Self> {
        if unavailable().is_some() {
            return None;
        }
        let opened = unsafe {
            session(
                kCVImageBufferColorPrimaries_ITU_R_709_2,
                kCVImageBufferTransferFunction_ITU_R_709_2,
                kCVImageBufferYCbCrMatrix_ITU_R_709_2,
            )
        };
        match opened {
            Ok(session) => Some(Self {
                session,
                tags: source_tags(signal, hdr),
                source_format: if signal.full_range {
                    kCVPixelFormatType_444YpCbCr10BiPlanarFullRange
                } else {
                    kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange
                },
            }),
            Err(reason) => {
                drop(UNAVAILABLE.set(reason));
                None
            }
        }
    }

    pub(super) fn convert(&self, picture: &WidePicture) -> Result<Option<WidePicture>> {
        let size = (picture.width, picture.height);
        let source = buffer(size, self.source_format)?;
        let target = buffer(size, kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange)?;
        let converted = write(&source, picture).and_then(|()| {
            for (key, value) in &self.tags {
                unsafe { source.set_attachment(key, value, CVAttachmentMode::ShouldPropagate) };
            }
            let status = unsafe { self.session.transfer_image(&source, &target) };
            if status != 0 {
                return Err(format!(
                    "VTPixelTransferSessionTransferImage returned {status}"
                ));
            }
            read(&target, size)
        });
        match converted {
            Ok(planes) => WidePicture::new(size, DEPTH, Subsampling::Yuv420, planes).map(Some),
            Err(reason) => {
                drop(UNAVAILABLE.set(reason));
                Ok(None)
            }
        }
    }
}

fn write(buffer: &CVPixelBuffer, picture: &WidePicture) -> Result<(), String> {
    let (width, height) = (picture.width, picture.height);
    let chroma = picture.chroma();
    locked(buffer, CVPixelBufferLockFlags::empty(), || {
        let (luma, luma_stride) = plane(buffer, 0, width)?;
        let (pairs, pair_stride) = plane(buffer, 1, width * 2)?;
        for y in 0..height {
            let row = unsafe { std::slice::from_raw_parts_mut(luma.add(y * luma_stride), width) };
            for (sample, value) in row.iter_mut().zip(&picture.y[y * width..]) {
                *sample = value << SHIFT;
            }
            let row =
                unsafe { std::slice::from_raw_parts_mut(pairs.add(y * pair_stride), width * 2) };
            for (x, pair) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                *pair = [&picture.u, &picture.v].map(|plane| cosited(plane, chroma, x, y) << SHIFT);
            }
        }
        Ok(())
    })
    .unwrap_or_else(|| Err("CVPixelBufferLockBaseAddress failed".to_owned()))
}

fn read(buffer: &CVPixelBuffer, (width, height): (usize, usize)) -> Result<[Vec<u16>; 3], String> {
    locked(buffer, CVPixelBufferLockFlags::ReadOnly, || {
        let (luma, luma_stride) = plane(buffer, 0, width)?;
        let (pairs, pair_stride) = plane(buffer, 1, width * 2)?;
        let mut planes = [Vec::new(), Vec::new(), Vec::new()];
        for y in 0..height {
            let row = unsafe { std::slice::from_raw_parts(luma.add(y * luma_stride), width) };
            planes[0].extend(row.iter().map(|sample| sample >> SHIFT));
            if y.is_multiple_of(2) {
                let row =
                    unsafe { std::slice::from_raw_parts(pairs.add(y * pair_stride), width * 2) };
                for pair in row.as_chunks::<2>().0.iter().step_by(2) {
                    planes[1].push(pair[0] >> SHIFT);
                    planes[2].push(pair[1] >> SHIFT);
                }
            }
        }
        Ok(planes)
    })
    .unwrap_or_else(|| Err("CVPixelBufferLockBaseAddress failed".to_owned()))
}
