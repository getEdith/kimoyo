#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ptr::{self, NonNull};

use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_video::{
    CVAttachmentMode, CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferGetHeightOfPlane,
    CVPixelBufferGetWidthOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVImageBufferChromaLocation_Left,
    kCVImageBufferChromaLocationBottomFieldKey, kCVImageBufferChromaLocationTopFieldKey,
    kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferColorPrimaries_P3_D65,
    kCVImageBufferColorPrimariesKey, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferTransferFunction_sRGB, kCVImageBufferTransferFunctionKey,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2, kCVImageBufferYCbCrMatrixKey,
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_video_toolbox::{
    VTPixelTransferSession, VTSessionSetProperty,
    kVTPixelTransferPropertyKey_DestinationColorPrimaries,
    kVTPixelTransferPropertyKey_DestinationTransferFunction,
    kVTPixelTransferPropertyKey_DestinationYCbCrMatrix,
};

use super::h264::Picture;

struct Transfer {
    session: CFRetained<VTPixelTransferSession>,
}

impl Transfer {
    fn open() -> Option<Self> {
        let mut raw = ptr::null_mut();
        let status = unsafe { VTPixelTransferSession::create(None, NonNull::from(&mut raw)) };
        if status != 0 {
            return None;
        }
        let session = NonNull::new(raw).map(|raw| unsafe { CFRetained::from_raw(raw) })?;
        let properties: [(&CFString, &CFString); 3] = unsafe {
            [
                (
                    kVTPixelTransferPropertyKey_DestinationColorPrimaries,
                    kCVImageBufferColorPrimaries_P3_D65,
                ),
                (
                    kVTPixelTransferPropertyKey_DestinationTransferFunction,
                    kCVImageBufferTransferFunction_sRGB,
                ),
                (
                    kVTPixelTransferPropertyKey_DestinationYCbCrMatrix,
                    kCVImageBufferYCbCrMatrix_ITU_R_709_2,
                ),
            ]
        };
        for (key, value) in properties {
            let value: &CFType = value;
            let status = unsafe { VTSessionSetProperty(&session, key, Some(value)) };
            if status != 0 {
                return None;
            }
        }
        Some(Self { session })
    }

    fn run(&self, picture: &Picture) -> Option<Picture> {
        let source = buffer(picture.width, picture.height)?;
        if !write(&source, picture) {
            return None;
        }
        let tags: [(&CFString, &CFString); 5] = unsafe {
            [
                (
                    kCVImageBufferColorPrimariesKey,
                    kCVImageBufferColorPrimaries_ITU_R_709_2,
                ),
                (
                    kCVImageBufferTransferFunctionKey,
                    kCVImageBufferTransferFunction_ITU_R_709_2,
                ),
                (
                    kCVImageBufferYCbCrMatrixKey,
                    kCVImageBufferYCbCrMatrix_ITU_R_709_2,
                ),
                (
                    kCVImageBufferChromaLocationTopFieldKey,
                    kCVImageBufferChromaLocation_Left,
                ),
                (
                    kCVImageBufferChromaLocationBottomFieldKey,
                    kCVImageBufferChromaLocation_Left,
                ),
            ]
        };
        for (key, value) in tags {
            unsafe { source.set_attachment(key, value, CVAttachmentMode::ShouldPropagate) };
        }
        let target = buffer(picture.width, picture.height)?;
        let status = unsafe { self.session.transfer_image(&source, &target) };
        if status != 0 {
            return None;
        }
        read(&target, picture.width, picture.height)
    }
}

fn buffer(width: usize, height: usize) -> Option<CFRetained<CVPixelBuffer>> {
    let surface = CFDictionary::<CFString, CFType>::from_slices(&[], &[]);
    let surface: &CFType = &surface;
    let attributes = CFDictionary::<CFString, CFType>::from_slices(
        &[unsafe { kCVPixelBufferIOSurfacePropertiesKey }],
        &[surface],
    );
    let mut raw = ptr::null_mut();
    let status = unsafe {
        CVPixelBufferCreate(
            None,
            width,
            height,
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            Some(attributes.as_opaque()),
            NonNull::from(&mut raw),
        )
    };
    if status != 0 {
        return None;
    }
    NonNull::new(raw).map(|raw| unsafe { CFRetained::from_raw(raw) })
}

fn locked<R>(
    buffer: &CVPixelBuffer,
    flags: CVPixelBufferLockFlags,
    work: impl FnOnce() -> R,
) -> Option<R> {
    if unsafe { CVPixelBufferLockBaseAddress(buffer, flags) } != 0 {
        return None;
    }
    let result = work();
    unsafe { CVPixelBufferUnlockBaseAddress(buffer, flags) };
    Some(result)
}

fn plane(
    buffer: &CVPixelBuffer,
    index: usize,
    row_bytes: usize,
    rows: usize,
) -> Option<(*mut u8, usize)> {
    let base = CVPixelBufferGetBaseAddressOfPlane(buffer, index).cast::<u8>();
    let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, index);
    let fits = CVPixelBufferGetWidthOfPlane(buffer, index) * if index == 0 { 1 } else { 2 }
        >= row_bytes
        && CVPixelBufferGetHeightOfPlane(buffer, index) >= rows
        && stride >= row_bytes;
    (!base.is_null() && fits).then_some((base, stride))
}

fn write(buffer: &CVPixelBuffer, picture: &Picture) -> bool {
    let (width, height) = (picture.width, picture.height);
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    locked(buffer, CVPixelBufferLockFlags::empty(), || {
        let Some((luma, luma_stride)) = plane(buffer, 0, width, height) else {
            return false;
        };
        let Some((chroma, chroma_stride)) = plane(buffer, 1, chroma_width * 2, chroma_height)
        else {
            return false;
        };
        for row in 0..height {
            let target =
                unsafe { std::slice::from_raw_parts_mut(luma.add(row * luma_stride), width) };
            target.copy_from_slice(&picture.y[row * width..(row + 1) * width]);
        }
        for row in 0..chroma_height {
            let target = unsafe {
                std::slice::from_raw_parts_mut(chroma.add(row * chroma_stride), chroma_width * 2)
            };
            let start = row * chroma_width;
            for (column, pair) in target.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                *pair = [picture.u[start + column], picture.v[start + column]];
            }
        }
        true
    })
    .unwrap_or(false)
}

fn read(buffer: &CVPixelBuffer, width: usize, height: usize) -> Option<Picture> {
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    locked(buffer, CVPixelBufferLockFlags::ReadOnly, || {
        let (luma, luma_stride) = plane(buffer, 0, width, height)?;
        let (chroma, chroma_stride) = plane(buffer, 1, chroma_width * 2, chroma_height)?;
        let mut y = Vec::with_capacity(width * height);
        for row in 0..height {
            y.extend_from_slice(unsafe {
                std::slice::from_raw_parts(luma.add(row * luma_stride), width)
            });
        }
        let mut u = Vec::with_capacity(chroma_width * chroma_height);
        let mut v = Vec::with_capacity(chroma_width * chroma_height);
        for row in 0..chroma_height {
            let line = unsafe {
                std::slice::from_raw_parts(chroma.add(row * chroma_stride), chroma_width * 2)
            };
            for pair in line.as_chunks::<2>().0 {
                u.push(pair[0]);
                v.push(pair[1]);
            }
        }
        Some(Picture {
            width,
            height,
            y,
            u,
            v,
        })
    })
    .flatten()
}

pub fn to_display_p3(picture: &Picture) -> Option<Picture> {
    thread_local! {
        static TRANSFER: RefCell<Option<Transfer>> = const { RefCell::new(None) };
    }
    TRANSFER.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Transfer::open();
        }
        slot.as_ref().and_then(|transfer| transfer.run(picture))
    })
}
