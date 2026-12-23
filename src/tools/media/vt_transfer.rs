#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ptr::{self, NonNull};
use std::sync::OnceLock;

use anyhow::{Result, anyhow};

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

pub(super) fn session(
    primaries: &CFString,
    transfer: &CFString,
    matrix: &CFString,
) -> Result<CFRetained<VTPixelTransferSession>, String> {
    let mut raw = ptr::null_mut();
    let status = unsafe { VTPixelTransferSession::create(None, NonNull::from(&mut raw)) };
    let session = NonNull::new(raw)
        .filter(|_| status == 0)
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .ok_or_else(|| format!("VTPixelTransferSessionCreate returned {status}"))?;
    let properties: [(&CFString, &CFString); 3] = unsafe {
        [
            (
                kVTPixelTransferPropertyKey_DestinationColorPrimaries,
                primaries,
            ),
            (
                kVTPixelTransferPropertyKey_DestinationTransferFunction,
                transfer,
            ),
            (kVTPixelTransferPropertyKey_DestinationYCbCrMatrix, matrix),
        ]
    };
    for (key, value) in properties {
        let value: &CFType = value;
        let status = unsafe { VTSessionSetProperty(&session, key, Some(value)) };
        if status != 0 {
            return Err(format!("VTSessionSetProperty returned {status}"));
        }
    }
    Ok(session)
}

struct Transfer {
    session: CFRetained<VTPixelTransferSession>,
}

impl Transfer {
    fn open() -> Result<Self, String> {
        let session = unsafe {
            session(
                kCVImageBufferColorPrimaries_P3_D65,
                kCVImageBufferTransferFunction_sRGB,
                kCVImageBufferYCbCrMatrix_ITU_R_709_2,
            )
        }?;
        Ok(Self { session })
    }

    fn run(&self, picture: &Picture) -> Result<Result<Picture, String>> {
        let source = buffer(
            (picture.width, picture.height),
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        )?;
        if !write(&source, picture) {
            return Err(anyhow!("cannot fill the Display P3 source buffer"));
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
        let target = buffer(
            (picture.width, picture.height),
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        )?;
        let status = unsafe { self.session.transfer_image(&source, &target) };
        if status != 0 {
            return Ok(Err(format!(
                "VTPixelTransferSessionTransferImage returned {status}"
            )));
        }
        read(&target, picture.width, picture.height)
            .map(Ok)
            .ok_or_else(|| anyhow!("cannot read the Display P3 target buffer"))
    }
}

pub(super) fn buffer(
    (width, height): (usize, usize),
    format: u32,
) -> Result<CFRetained<CVPixelBuffer>> {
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
            format,
            Some(attributes.as_opaque()),
            NonNull::from(&mut raw),
        )
    };
    NonNull::new(raw)
        .filter(|_| status == 0)
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .ok_or_else(|| anyhow!("CVPixelBufferCreate returned {status} for {width}x{height}"))
}

pub(super) fn locked<R>(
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

static UNAVAILABLE: OnceLock<String> = OnceLock::new();

pub fn unavailable() -> Option<&'static str> {
    UNAVAILABLE.get().map(String::as_str)
}

pub fn to_display_p3(picture: &Picture) -> Result<Option<Picture>> {
    thread_local! {
        static TRANSFER: RefCell<Option<Transfer>> = const { RefCell::new(None) };
    }
    if unavailable().is_some() {
        return Ok(None);
    }
    TRANSFER.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            match Transfer::open() {
                Ok(transfer) => *slot = Some(transfer),
                Err(reason) => {
                    drop(UNAVAILABLE.set(reason));
                    return Ok(None);
                }
            }
        }
        let Some(transfer) = slot.as_ref() else {
            return Ok(None);
        };
        Ok(transfer.run(picture)?.map_or_else(
            |reason| {
                drop(UNAVAILABLE.set(reason));
                None
            },
            Some,
        ))
    })
}
